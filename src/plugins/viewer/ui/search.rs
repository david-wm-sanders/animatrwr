//! Modal catalogue search. Labels ignore picking so the entire row is clickable.
mod layout;
mod packages;
#[cfg(test)]
mod picker_tests;

use super::super::input::picker::{Command as PickerCommand, PickerInput};
use bevy::picking::{Pickable, hover::PickingInteraction};
use bevy::prelude::*;
use bevy::ui::{UiGlobalTransform, UiSystems};
use bevy::{
    clipboard::Clipboard,
    feathers::controls::{FeathersTextInput, FeathersTextInputContainer},
    input_focus::{FocusCause, InputFocus},
    text::{EditableText, FontCx, LayoutCx, TextEdit},
};

use super::super::{
    ViewerMode, ViewerSet,
    benchmark::BenchmarkProgress,
    catalog::{CatalogSelection, activate_external_model},
    controls::ClipChange,
    i18n::{Controls, Hud, Picker},
    photo::{Saving, Snapshot},
    stress_test::StressTestCharacter,
    switch::{Request, SwitchFailure},
};
use bevy_rwr_assets::VoxelAnimationAsset;
use bevy_voxel_anim::{
    VoxelSpawnError,
    components::{AnimationPlayer, AnimationSet, ClipTransition, VoxelSpawnFailed},
};
use packages::{Inventory, Pairings};
use rwr_catalog::{
    PackageKey, SelectionError,
    integration::{CatalogLoadError, LoadedCatalog, RegisteredRoots},
};

#[derive(Component, Clone, Copy, Default, PartialEq, Eq, Debug)]
enum SearchTab {
    #[default]
    Models,
    Packages,
    Libraries,
}

impl SearchTab {
    fn cycle(self, back: bool) -> Self {
        use SearchTab::{Libraries, Models, Packages};
        match (self, back) {
            (Models, false) | (Libraries, true) => Packages,
            (Packages, false) | (Models, true) => Libraries,
            _ => Models,
        }
    }
}

#[derive(Resource, Default)]
pub(in crate::plugins::viewer) struct SearchState {
    pub open: bool,
    query: String,
    tab: SearchTab,
    pending: Option<PackageKey>,
    pub(in crate::plugins::viewer) request: Option<Request>,
    pub(in crate::plugins::viewer) error: Option<SwitchFailure>,
}

impl SearchState {
    fn switch(&mut self, tab: SearchTab) {
        *self = Self {
            open: true,
            tab,
            ..default()
        };
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct SearchInput<'w, 's> {
    picker: Res<'w, PickerInput>,
    mode: Res<'w, ViewerMode>,
    timed: Option<Res<'w, BenchmarkProgress>>,
    snapshot: Option<Res<'w, Snapshot>>,
    saving: Option<Res<'w, Saving>>,
    clicks: MessageReader<'w, 's, layout::Click>,
}

const ROW_HEIGHT: f32 = 30.;
const ROW_GAP: f32 = 3.;

#[derive(Resource, Default)]
struct SearchNavigation {
    keys: Vec<NavigationKey>,
    focused: Option<Entity>,
    confirmed: Option<Entity>,
    reset_scroll: bool,
    reveal_focused: bool,
    blocked: bool,
}

#[derive(Clone, Copy)]
enum NavigationKey {
    Up,
    Down,
    Confirm,
}

pub(super) fn register(app: &mut App) {
    app.init_resource::<SearchNavigation>()
        .init_resource::<Pairings>()
        .add_message::<layout::Click>()
        // The timed HUD has no picker. Avoid building a hidden editor or
        // scheduling its layout and navigation systems on grid transitions.
        .add_systems(
            Startup,
            layout::setup.run_if(not(resource_exists::<BenchmarkProgress>)),
        )
        .add_systems(
            Update,
            (
                packages::track_catalog,
                read_search_input,
                update_results,
                interleave_matches,
                refresh_captions,
                navigate_results,
                apply_selection,
                update_panel,
                sync_editor,
                layout::update_tabs,
                update_row_colors,
                scroll_results,
            )
                .chain()
                .in_set(ViewerSet::Search)
                .run_if(any_with_component::<SearchPanel>),
        )
        .add_systems(
            PostUpdate,
            reveal_focused_row
                .after(UiSystems::Layout)
                .run_if(any_with_component::<SearchPanel>),
        );
}

#[derive(Component, Clone, Default)]
struct SearchPanel;

#[derive(Component, Clone, Default)]
struct SearchTitle;

#[derive(Component, Clone, Default)]
struct SearchQueryLabel;

#[derive(Component, Clone, Default)]
struct SearchResultsContainer;

#[derive(Component)]
struct SearchResultEntry(SearchChoice);

#[derive(Component)]
struct SearchResultContent {
    // None identifies the empty-results message.
    name: Option<String>,
}

#[derive(Clone)]
enum SearchChoice {
    Model(usize),
    Animation(String),
    Package(PackageKey, bool),
    Library(PackageKey),
}

fn editor() -> impl Scene {
    bsn! {
        @FeathersTextInputContainer
        Node {width:percent(100),height:px(38),flex_grow:0.,flex_shrink:0.,padding:UiRect::horizontal(px(10))}
        Children [
            @FeathersTextInput
            SearchEditor
            bevy::input_focus::tab_navigation::TabIndex(-1)
            Node { min_width:px(0), overflow:Overflow::clip() }
            --
            @bevy::feathers::display::label("") SearchQueryLabel Pickable::IGNORE
            TextFont {font_size:FontSize::Px(14.)}
            TextColor(Color::srgb_u8(151,166,192))
            Node { position_type:PositionType::Absolute, left:px(12) }
        ]
    }
}

#[derive(Component, Clone, Default)]
struct SearchEditor;

#[derive(bevy::ecs::system::SystemParam)]
struct Editor<'w, 's> {
    field: Single<'w, 's, &'static mut EditableText, With<SearchEditor>>,
    fonts: ResMut<'w, FontCx>,
    layout: ResMut<'w, LayoutCx>,
    clipboard: ResMut<'w, Clipboard>,
}

impl Editor<'_, '_> {
    // Bevy normally drains the edit queue in PostUpdate. Apply just this
    // field now so Enter observes edits that arrived in the same frame.
    fn apply(&mut self, search: &mut ResMut<SearchState>) -> bool {
        let field = &mut self.field;
        if field.pending_edits.is_empty() && field.pending_paste.is_none() {
            return field.is_composing();
        }
        let composing = field.is_composing()
            || field.pending_edits.iter().any(|edit| {
                matches!(
                    edit,
                    TextEdit::ImeSetCompose { .. } | TextEdit::ImeCommit { .. }
                )
            });
        field.pending_edits.retain(|edit| {
            !matches!(
                edit,
                TextEdit::Up(_) | TextEdit::Down(_) | TextEdit::LineStart(_) | TextEdit::LineEnd(_)
            )
        });
        field.apply_pending_edits(
            &mut self.fonts,
            &mut self.layout.0,
            &mut self.clipboard,
            |c| !c.is_control(),
        );
        if !field.is_composing() {
            let value = field.value().to_string();
            if search.query != value {
                search.error = None;
                search.query = value;
            }
        }
        composing || field.pending_paste.is_some()
    }
}

fn sync_editor(
    search: Res<SearchState>,
    mut focus: ResMut<InputFocus>,
    mut editor: Single<(Entity, &mut EditableText), With<SearchEditor>>,
    mut hint: Single<&mut Visibility, With<SearchQueryLabel>>,
) {
    let (id, field) = &mut *editor;
    if search.open && search.request.is_none() {
        hint.set_if_neq(if field.is_composing() {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
        if search.is_changed() && search.query.is_empty() && !field.is_composing() {
            field.clear();
        }
        if focus.get() != Some(*id) {
            focus.set(*id, FocusCause::Auto);
        }
    } else if focus.get() == Some(*id) {
        focus.clear();
    }
}

fn read_search_input(
    frame: Res<super::super::input::Frame>,
    mut input: SearchInput,
    mut editor: Editor,
    mut search: ResMut<SearchState>,
    mut navigation: ResMut<SearchNavigation>,
) {
    navigation.keys.clear();
    navigation.blocked = true;
    navigation.confirmed = None;
    let clicked = input.clicks.read().last().copied();
    navigation.reset_scroll = false;
    navigation.reveal_focused = false;
    if input.timed.is_some() || input.snapshot.is_some() || input.saving.is_some() {
        if search.open {
            *search = default();
        }
        return;
    }
    if !search.open {
        if frame.has(super::super::input::Control::Search) {
            search.switch(SearchTab::Models);
        }
        return;
    }
    if !input.picker.active {
        return;
    }
    let cancel = input.picker.commands.contains(&PickerCommand::Cancel)
        || matches!(clicked, Some(layout::Click::Close));
    if search.request.is_some() {
        if cancel {
            *search = default();
        }
        return;
    }
    if editor.apply(&mut search) {
        return;
    }
    navigation.blocked = false;
    if cancel {
        *search = default();
        return;
    }
    let single = *input.mode == ViewerMode::SingleModel;
    if !single && search.tab != SearchTab::Models {
        search.switch(SearchTab::Models);
    } else if let Some(layout::Click::Tab(tab)) = clicked
        && single
        && tab != search.tab
    {
        search.switch(tab);
    } else if let Some(layout::Click::Row(id)) = clicked {
        navigation.confirmed = Some(id);
    }
    for command in &input.picker.commands {
        match command {
            PickerCommand::Cycle if single => {
                let next = search.tab.cycle(input.picker.backwards);
                search.switch(next);
                navigation.keys.clear();
            }
            PickerCommand::Up => navigation.keys.push(NavigationKey::Up),
            PickerCommand::Down => navigation.keys.push(NavigationKey::Down),
            PickerCommand::Confirm => navigation.keys.push(NavigationKey::Confirm),
            _ => {}
        }
    }
}

fn navigate_results(
    search: Res<SearchState>,
    mut navigation: ResMut<SearchNavigation>,
    containers: Query<&Children, With<SearchResultsContainer>>,
    rows: Query<(&Node, &SearchResultEntry)>,
    pairs: Res<Pairings>,
) {
    if !search.open {
        navigation.focused = None;
        return;
    }
    navigation.reset_scroll |=
        search.is_changed() && search.error.is_none() && search.request.is_none();
    if !navigation.reset_scroll && navigation.keys.is_empty() {
        return;
    }
    let navigation = &mut *navigation;

    let visible: Vec<_> = containers
        .iter()
        .flatten()
        .copied()
        .filter(|&row| {
            rows.get(row)
                .is_ok_and(|(node, _)| node.display != Display::None)
        })
        .collect();
    let mut index = if navigation.reset_scroll {
        if !search.query.is_empty() {
            (!visible.is_empty()).then_some(0)
        } else if let Some(previous) = search.pending.as_ref().and_then(|p| pairs.history.get(p)) {
            navigation.reveal_focused = true;
            visible.iter().position(|row| matches!(rows.get(*row),Ok((_,SearchResultEntry(SearchChoice::Library(key)))) if key==previous))
        } else {
            None
        }
    } else {
        navigation
            .focused
            .and_then(|focused| visible.iter().position(|&row| row == focused))
    };
    if !visible.is_empty() {
        for key in navigation.keys.iter().copied() {
            index = match key {
                NavigationKey::Up => Some(index.map_or(visible.len() - 1, |i| i.saturating_sub(1))),
                NavigationKey::Down => Some(index.map_or(0, |i| (i + 1).min(visible.len() - 1))),
                NavigationKey::Confirm if index.is_some() => {
                    navigation.confirmed = index.map(|i| visible[i]);
                    break;
                }
                NavigationKey::Confirm => continue,
            };
            navigation.reveal_focused = true;
        }
    }
    navigation.focused = index.map(|i| visible[i]);
}

fn update_row_colors(
    search: Res<SearchState>,
    navigation: Res<SearchNavigation>,
    mut row_backgrounds: Query<
        (Entity, Option<&PickingInteraction>, &mut BackgroundColor),
        With<SearchResultEntry>,
    >,
) {
    if !search.open {
        return;
    }
    for (row, interaction, mut color) in &mut row_backgrounds {
        let background = match interaction {
            Some(PickingInteraction::Pressed) => Color::srgb_u8(12, 51, 64),
            _ if navigation.focused == Some(row) => Color::srgb_u8(26, 81, 95),
            Some(PickingInteraction::Hovered) => Color::srgb_u8(49, 62, 81),
            _ => Color::srgb_u8(34, 39, 50),
        };
        color.set_if_neq(BackgroundColor(background));
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct SelectionInput<'w, 's> {
    navigation: Res<'w, SearchNavigation>,
    failures: Query<'w, 's, &'static VoxelSpawnFailed>,
    mode: Res<'w, ViewerMode>,
    pairs: Res<'w, Pairings>,
    entries: Query<
        'w,
        's,
        (&'static SearchResultEntry, &'static Node),
        Without<bevy::ui::InteractionDisabled>,
    >,
}

fn apply_selection(
    mut commands: Commands,
    change: ClipChange,
    mut search: ResMut<SearchState>,
    input: SelectionInput,
    data: CatalogSelection,
    mut characters: Query<
        (
            Entity,
            Has<StressTestCharacter>,
            &mut AnimationPlayer,
            &mut ClipTransition,
        ),
        With<AnimationSet>,
    >,
) {
    if !search.open || search.request.is_some() {
        return;
    }
    let CatalogSelection {
        catalog,
        mut selection,
        animations,
    } = data;
    let selected = input
        .navigation
        .confirmed
        .and_then(|row| input.entries.get(row).ok())
        .filter(|(_, node)| node.display != Display::None)
        .map(|(entry, _)| entry.0.clone());
    if let Some(choice) = selected {
        if *input.mode == ViewerMode::StressTest {
            if let SearchChoice::Animation(name) = choice {
                for (_, in_grid, mut player, mut transition) in &mut characters {
                    if in_grid {
                        change.select(&mut player, &mut transition, name.clone());
                    }
                }
                search.open = false;
            }
            return;
        }
        let character = selection
            .character
            .filter(|entity| characters.get(*entity).is_ok())
            .or_else(|| characters.iter().next().map(|(entity, ..)| entity));
        let (index, selected_clip) = match choice {
            SearchChoice::Package(key, local) => {
                if local {
                    search.request = Some(Request {
                        package: key,
                        library: None,
                    });
                } else {
                    search.switch(SearchTab::Libraries);
                    search.pending = Some(key);
                }
                return;
            }
            SearchChoice::Library(library) => {
                if let Some(package) = search
                    .pending
                    .clone()
                    .or_else(|| input.pairs.active.as_ref().map(|p| p.package.clone()))
                {
                    search.request = Some(Request {
                        package,
                        library: Some(library),
                    });
                }
                return;
            }
            SearchChoice::Model(index) => {
                let selected_clip = character.and_then(|entity| {
                    characters
                        .get(entity)
                        .ok()
                        .map(|(_, _, player, _)| player.clip_name.clone())
                });
                (index, selected_clip)
            }
            SearchChoice::Animation(name) => {
                // A missing clip prevents the player from being created. Retry only
                // when the user explicitly chooses a replacement for that character.
                if let Some(id) = selection.character
                    && let Ok(failed) = input.failures.get(id)
                    && matches!(failed.reason, VoxelSpawnError::ClipNotFound(_))
                    && selection.active < catalog.models.len()
                {
                    (selection.active, Some(name))
                } else {
                    if let Some(entity) = character
                        && let Ok((_, _, mut player, mut transition)) = characters.get_mut(entity)
                    {
                        change.select(&mut player, &mut transition, name);
                    }
                    search.open = false;
                    return;
                }
            }
        };
        activate_external_model(
            &mut commands,
            &catalog,
            &mut selection,
            &animations,
            index,
            selected_clip.as_deref(),
        );
        search.open = false;
    }
}

fn selection_failure(hud: &Hud, error: &SelectionError) -> String {
    match error {
        SelectionError::AmbiguousPackage {
            selector,
            candidates,
        } => {
            // Two Workshop roots can even share a fully qualified key.
            let unique = candidates
                .iter()
                .flat_map(|c| &c.keys)
                .find(|key| candidates.iter().filter(|c| c.keys.contains(key)).count() == 1);
            match unique {
                Some(key) => hud.msg_package_ambiguous(selector, key.as_str()),
                None => hud.msg_package_key_conflict(selector),
            }
        }
        SelectionError::MissingLibrary(package) => {
            hud.msg_package_missing_library(package.as_str())
        }
        SelectionError::ClipNotFound(clip) => hud.msg_clip_not_found(clip),
        _ => hud.msg_error_check_log(),
    }
}

pub(super) fn switch_failure(hud: &Hud, error: &SwitchFailure) -> (String, String) {
    let reason = match error {
        SwitchFailure::Discovery(error) => {
            return (
                hud.msg_package_discovery_failed(),
                selection_failure(hud, error),
            );
        }
        SwitchFailure::NoRoots => {
            return (
                hud.msg_package_discovery_failed(),
                hud.msg_error_check_log(),
            );
        }
        SwitchFailure::Loading(CatalogLoadError::Selection(error)) => selection_failure(hud, error),
        SwitchFailure::Loading(_) => hud.msg_error_check_log(),
        SwitchFailure::Rejected {
            mismatch: Some(mismatch),
            ..
        } => hud.msg_package_particle_mismatch(&mismatch.model, mismatch.actual, mismatch.required),
        SwitchFailure::Rejected { counts, .. } => {
            let summary = super::hud::rejection_summary(hud, counts);
            if counts.incompatible > 0 {
                hud.msg_package_incompatible_models(summary)
            } else {
                summary
            }
        }
    };
    (hud.msg_package_switch_failed(), reason)
}

fn update_panel(
    (hud, picker): (Res<Hud>, Res<Picker>),
    pairs: Res<Pairings>,
    search: Res<SearchState>,
    mode: Res<ViewerMode>,
    mut panels: Query<&mut Visibility, With<SearchPanel>>,
    mut titles: Query<&mut Text, (With<SearchTitle>, Without<SearchQueryLabel>)>,
    mut query_text: Query<&mut Text, With<SearchQueryLabel>>,
) {
    if !search.is_changed()
        && !mode.is_changed()
        && !pairs.is_changed()
        && !hud.is_changed()
        && !picker.is_changed()
    {
        return;
    }
    let grid = *mode == ViewerMode::StressTest;
    for mut title in &mut titles {
        **title = if grid {
            picker.msg_clip_search_title()
        } else {
            let context = match search.tab {
                SearchTab::Libraries => search
                    .pending
                    .as_ref()
                    .or_else(|| pairs.active.as_ref().map(|p| &p.package))
                    .map_or_else(
                        || picker.msg_library_choose_package_first(),
                        |key| picker.msg_library_choose_for_package(key.as_str()),
                    ),
                _ => pairs.active.as_ref().map_or_else(
                    || hud.msg_character_embedded(),
                    |p| picker.msg_package_active_pair(p.package.as_str(), p.library.as_str()),
                ),
            };
            format!("{context}   |   {}", picker.msg_tab_switch_hint())
        };
    }
    for mut visibility in &mut panels {
        visibility.set_if_neq(if search.open {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
    }
    for mut text in &mut query_text {
        let content = if search.query.is_empty() && grid {
            picker.msg_search_clips_hint()
        } else if search.query.is_empty() {
            match search.tab {
                SearchTab::Models => picker.msg_search_models_and_clips_hint(),
                SearchTab::Packages => picker.msg_search_packages_hint(),
                SearchTab::Libraries => picker.msg_search_libraries_hint(),
            }
        } else {
            String::new()
        };
        if **text != content {
            **text = content;
        }
    }
}

// Only presentation changes on a locale switch. Search keys, order, scroll
// position and the selected entity remain independent of display text.
#[derive(Component, Clone)]
enum Caption {
    Tab(SearchTab),
    Close,
    Guide,
    Empty,
    Model(String),
    Clip(String),
}

fn refresh_captions(
    picker: Res<Picker>,
    controls: Res<Controls>,
    navigation: Res<SearchNavigation>,
    mut labels: Query<(Ref<Caption>, &mut Text)>,
) {
    let translated = picker.is_changed() || controls.is_changed();
    if !translated && !navigation.reset_scroll {
        return;
    }
    for (caption, mut text) in &mut labels {
        if !caption.is_added() && !translated {
            continue;
        }
        **text = match &*caption {
            Caption::Tab(SearchTab::Models) => picker.msg_tab_models_and_clips(),
            Caption::Tab(SearchTab::Packages) => picker.msg_tab_packages(),
            Caption::Tab(SearchTab::Libraries) => picker.msg_tab_libraries(),
            Caption::Guide => picker.msg_results_navigation_hint(),
            Caption::Close => controls.msg_shortcut_label(controls.msg_dialog_close(), "Esc"),
            Caption::Empty => picker.msg_results_no_matches(),
            Caption::Model(name) => format!("{}  -  {name}", picker.msg_result_model_label()),
            Caption::Clip(name) => format!("{}  -  {name}", picker.msg_result_clip_label()),
        };
    }
}

fn sorted_results(
    catalog: Option<&LoadedCatalog>,
    animation: &VoxelAnimationAsset,
) -> Vec<(String, Caption, SearchChoice)> {
    let mut matches = catalog
        .into_iter()
        .flat_map(|catalog| &catalog.models)
        .enumerate()
        .map(|(index, (name, _))| {
            (
                name.to_lowercase(),
                Caption::Model(name.clone()),
                SearchChoice::Model(index),
            )
        })
        .chain(
            animation
                .name_to_index
                .iter()
                .filter(|(name, index)| {
                    **index < animation.clips.len() && name.parse::<usize>().is_err()
                })
                .map(|(name, _)| {
                    (
                        name.to_lowercase(),
                        Caption::Clip(name.clone()),
                        SearchChoice::Animation(name.clone()),
                    )
                }),
        )
        .collect::<Vec<_>>();
    matches.sort_by(|a, b| {
        let model = |choice: &SearchChoice| matches!(choice, SearchChoice::Model(_));
        model(&a.2).cmp(&model(&b.2)).then_with(|| a.0.cmp(&b.0))
    });

    matches
}

#[derive(bevy::ecs::system::SystemParam)]
struct ResultRows<'w, 's> {
    roots: Option<Res<'w, RegisteredRoots>>,
    inventory: Local<'s, Option<Inventory>>,
    tab: Local<'s, SearchTab>,
    pairs: Res<'w, Pairings>,
    animations: Res<'w, Assets<VoxelAnimationAsset>>,
    characters: Query<'w, 's, &'static AnimationSet>,
    displayed: Local<'s, Option<AssetId<VoxelAnimationAsset>>>,
    events: MessageReader<'w, 's, AssetEvent<VoxelAnimationAsset>>,
    container: Query<'w, 's, Entity, With<SearchResultsContainer>>,
    rows: Query<'w, 's, (Entity, &'static SearchResultContent, &'static mut Node)>,
}

fn update_results(
    mut commands: Commands,
    search: Res<SearchState>,
    mut navigation: ResMut<SearchNavigation>,
    mode: Res<ViewerMode>,
    catalog: Res<LoadedCatalog>,
    mut results: ResultRows,
) {
    let changed_tab = *results.tab != search.tab;
    let mut invalidate = catalog.is_changed() || mode.is_changed() || changed_tab;
    for event in results.events.read() {
        if let AssetEvent::Modified { id } | AssetEvent::Removed { id } = event {
            invalidate |= Some(*id) == *results.displayed;
        }
    }
    if invalidate {
        *results.displayed = None;
    }
    if !search.open {
        *results.inventory = None;
        if catalog.is_changed() {
            for (row, ..) in &results.rows {
                commands.entity(row).despawn();
            }
        }
        return;
    }

    *results.tab = search.tab;
    if search.tab != SearchTab::Models {
        if changed_tab || results.inventory.is_none() || results.pairs.is_changed() {
            let inventory = results
                .inventory
                .get_or_insert_with(|| Inventory::read(results.roots.as_deref()));
            let matches = inventory.rows(search.tab, &results.pairs, search.pending.as_ref());
            navigation.reset_scroll = true;
            replace_rows(
                &mut commands,
                &results,
                matches,
                &search.query.to_lowercase(),
                packages::row,
            );
        } else if search.is_changed() {
            filter_rows(&mut results, &search.query.to_lowercase());
        }
        return;
    }

    let handle = catalog
        .animations
        .as_ref()
        .or_else(|| results.characters.iter().next().map(|set| &set.0));
    let Some((handle, animation)) = handle.and_then(|handle| {
        results
            .animations
            .get(handle)
            .map(|animation| (handle, animation))
    }) else {
        if results.rows.iter().any(|(_, row, _)| row.name.is_some()) {
            *results.displayed = None;
            navigation.reset_scroll = true;
            replace_rows(&mut commands, &results, Vec::new(), "", layout::row);
        }
        return;
    };
    if *results.displayed == Some(handle.id()) {
        if search.is_changed() {
            let query = search.query.to_lowercase();
            filter_rows(&mut results, &query);
        }
        return;
    }
    *results.displayed = Some(handle.id());
    navigation.reset_scroll = true;
    let models = (*mode == ViewerMode::SingleModel).then_some(&*catalog);
    let matches = sorted_results(models, animation);
    replace_rows(
        &mut commands,
        &results,
        matches,
        &search.query.to_lowercase(),
        layout::row,
    );
}

fn filter_rows(results: &mut ResultRows, query: &str) {
    let mut any = false;
    let mut empty = None;
    for (entity, row, node) in &mut results.rows {
        if let Some(name) = &row.name {
            let visible = name.contains(query);
            any |= visible;
            node.map_unchanged(|n| &mut n.display)
                .set_if_neq(row_display(visible));
        } else {
            empty = Some(entity);
        }
    }
    if let Some(entity) = empty
        && let Ok((_, _, node)) = results.rows.get_mut(entity)
    {
        node.map_unchanged(|n| &mut n.display)
            .set_if_neq(row_display(!any));
    }
}

// Rank the visible matches in each group afresh on every query edit. Hidden
// rows keep their place within the group so clearing a filter restores the
// alphabetical order without rebuilding widgets or changing their identities.
fn interleave_matches(
    search: Res<SearchState>,
    navigation: Res<SearchNavigation>,
    mode: Res<ViewerMode>,
    mut containers: Query<&mut Children, With<SearchResultsContainer>>,
    rows: Query<(&Node, &SearchResultEntry)>,
) {
    if !search.open
        || search.tab != SearchTab::Models
        || *mode != ViewerMode::SingleModel
        || !(search.is_changed() || navigation.reset_scroll)
    {
        return;
    }
    let Ok(mut children) = containers.single_mut() else {
        return;
    };
    let mut ranks = bevy::ecs::entity::EntityHashMap::default();
    let mut next = [0, 0];
    for &entity in &*children {
        if let Ok((node, entry)) = rows.get(entity) {
            let group = usize::from(matches!(entry.0, SearchChoice::Animation(_)));
            ranks.insert(entity, (next[group], group));
            if node.display != Display::None {
                next[group] += 1;
            }
        }
    }
    children.sort_by_cached_key(|entity| ranks.get(entity).copied());
}

fn row_display(visible: bool) -> Display {
    if visible {
        Display::Flex
    } else {
        Display::None
    }
}

fn scroll_results(
    search: Res<SearchState>,
    navigation: Res<SearchNavigation>,
    input: Res<PickerInput>,
    mut results: Query<(&ComputedNode, &mut ScrollPosition), With<SearchResultsContainer>>,
) {
    if !search.open {
        return;
    }
    let Ok((node, mut scroll)) = results.single_mut() else {
        return;
    };
    if navigation.reset_scroll {
        scroll.y = 0.;
        return;
    }
    if navigation.blocked || (input.wheel == 0. && input.commands.is_empty()) {
        return;
    }
    let scale = node.inverse_scale_factor();
    let max = ((node.content_size().y - node.size().y) * scale).max(0.);
    let row = ROW_HEIGHT + ROW_GAP;
    let page = (node.size().y * scale - row).max(row);
    let mut y = scroll.y - input.wheel * row;
    for command in &input.commands {
        match command {
            PickerCommand::PageDown => y += page,
            PickerCommand::PageUp => y -= page,
            PickerCommand::First => y = 0.,
            PickerCommand::Last => y = max,
            _ => {}
        }
    }
    let y = y.clamp(0., max);
    scroll
        .map_unchanged(|position| &mut position.y)
        .set_if_neq(y);
}

fn reveal_focused_row(
    search: Res<SearchState>,
    navigation: Res<SearchNavigation>,
    mut results: Query<
        (&ComputedNode, &UiGlobalTransform, &mut ScrollPosition),
        With<SearchResultsContainer>,
    >,
    rows: Query<(&ComputedNode, &UiGlobalTransform), With<SearchResultEntry>>,
) {
    if !search.open || !navigation.reveal_focused {
        return;
    }
    let Some((row, row_transform)) = navigation.focused.and_then(|entity| rows.get(entity).ok())
    else {
        return;
    };
    let Ok((viewport, viewport_transform, scroll)) = results.single_mut() else {
        return;
    };
    let center = row_transform.affine().translation.y - viewport_transform.affine().translation.y;
    // Use the current layout, including the filter and any scroll offset applied this frame.
    let y = scroll_to_reveal_row(viewport, row, center);
    scroll
        .map_unchanged(|position| &mut position.y)
        .set_if_neq(y);
}

pub(super) fn scroll_to_reveal_row(
    viewport: &ComputedNode,
    row: &ComputedNode,
    center: f32,
) -> f32 {
    let half_viewport = viewport.size().y / 2.;
    let half_row = row.size().y / 2.;
    let top = center - half_row;
    let bottom = center + half_row;
    let offset = if top < -half_viewport {
        top + half_viewport
    } else {
        (bottom - half_viewport).max(0.)
    };
    let max = (viewport.content_size().y - viewport.size().y).max(0.);
    (viewport.scroll_position.y + offset).clamp(0., max) * viewport.inverse_scale_factor()
}

fn replace_rows<L, S: Scene>(
    commands: &mut Commands,
    results: &ResultRows,
    matches: Vec<(String, L, SearchChoice)>,
    query: &str,
    row: impl Fn(L, Display) -> S,
) {
    for (row, ..) in &results.rows {
        commands.entity(row).despawn();
    }
    let Some(container) = results.container.iter().next() else {
        return;
    };
    let empty = !matches.iter().any(|(name, ..)| name.contains(query));
    let display = row_display(empty);
    commands
        .spawn_scene(bsn! {
            ChildOf(container)
            @bevy::feathers::display::label("")
            Node {display:display}
            TextFont {font_size:FontSize::Px(14.)}
            Pickable::IGNORE
        })
        .insert((Caption::Empty, SearchResultContent { name: None }));
    for (name, label, choice) in matches {
        commands
            .spawn_scene(row(label, row_display(name.contains(query))))
            .insert((
                ChildOf(container),
                SearchResultContent { name: Some(name) },
                SearchResultEntry(choice),
            ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[expect(
        clippy::float_cmp,
        reason = "The layout fixture uses integral pixel offsets"
    )]
    fn keyboard_scroll_reveals_rows_at_both_edges_in_logical_pixels() {
        let viewport = ComputedNode {
            size: Vec2::splat(100.),
            content_size: Vec2::new(100., 300.),
            scroll_position: Vec2::new(0., 60.),
            inverse_scale_factor: 0.5,
            ..ComputedNode::DEFAULT
        };
        let row = ComputedNode {
            size: Vec2::new(100., 30.),
            ..ComputedNode::DEFAULT
        };
        assert_eq!(scroll_to_reveal_row(&viewport, &row, 0.), 30.);
        assert_eq!(scroll_to_reveal_row(&viewport, &row, 45.), 35.);
        assert_eq!(scroll_to_reveal_row(&viewport, &row, -45.), 25.);
        assert_eq!(scroll_to_reveal_row(&viewport, &row, -200.), 0.);
        assert_eq!(scroll_to_reveal_row(&viewport, &row, 200.), 100.);
    }

    #[test]
    fn timed_startup_keeps_progress_without_constructing_the_picker() {
        use crate::plugins::viewer::tests::embedded_viewer_with;
        let mut app = embedded_viewer_with(App::new(), |app| {
            app.init_resource::<BenchmarkProgress>();
        });
        // The embedded model and the translations load independently.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !app.world().contains_resource::<Hud>() {
            app.update();
            assert!(std::time::Instant::now() < deadline);
        }
        app.update();
        let world = app.world_mut();
        assert!(world.query::<&SearchPanel>().iter(world).next().is_none());
        assert!(world.query::<&SearchEditor>().iter(world).next().is_none());
        let label = world.resource::<Hud>().msg_benchmark_phase_catalogue();
        let lines = world.query::<&Text>().iter(world).collect::<Vec<_>>();
        assert!(lines.iter().any(|text| text.contains(&label)), "{lines:?}");
    }

    #[test]
    fn pressing_an_animation_row_starts_a_cross_fade_and_closes_search() {
        let mut app = App::new();
        app.init_resource::<ViewerMode>()
            .init_resource::<SearchNavigation>()
            .init_resource::<Pairings>()
            .init_resource::<LoadedCatalog>()
            .init_resource::<crate::plugins::viewer::catalog::ViewerSelection>()
            .init_resource::<Assets<VoxelAnimationAsset>>()
            .insert_resource(SearchState {
                open: true,
                query: "walk".into(),
                ..default()
            })
            .add_systems(Update, apply_selection);
        let character = app
            .world_mut()
            .spawn((
                AnimationSet(Handle::default()),
                AnimationPlayer {
                    clip_name: "still".into(),
                    time: 0.,
                    speed: 1.,
                    playing: false,
                },
                ClipTransition::default(),
            ))
            .id();
        let row = app
            .world_mut()
            .spawn((
                SearchResultEntry(SearchChoice::Animation("walking".into())),
                Node::default(),
            ))
            .id();
        app.world_mut().resource_mut::<SearchNavigation>().confirmed = Some(row);
        app.update();
        let world = app.world();
        assert!(!world.resource::<SearchState>().open);
        let player = world.get::<AnimationPlayer>(character).unwrap();
        assert_eq!(player.clip_name, "walking");
        assert!(player.playing);
        let transition = world.get::<ClipTransition>(character).unwrap();
        let outgoing = transition.outgoing.as_ref().unwrap();
        assert_eq!(
            (outgoing.clip_name.as_str(), outgoing.duration),
            ("still", 0.2)
        );
    }

    #[test]
    fn search_sorts_case_insensitively_and_keeps_catalog_indices() {
        let animation = bevy_rwr_assets::parse_animation_asset(include_str!(
            "../../../assets/soldier.animations"
        ))
        .unwrap();
        let catalog = LoadedCatalog {
            models: ["Z_Dance", "a_dance"]
                .map(|name| (name.to_owned(), Handle::default()))
                .into(),
            ..default()
        };
        let results = sorted_results(Some(&catalog), &animation);
        assert_eq!(results.len(), 3);
        assert!(matches!(results[0].2, SearchChoice::Animation(_)));
        assert!(matches!(results[1].2, SearchChoice::Model(1)));
        assert!(matches!(results[2].2, SearchChoice::Model(0)));
        assert!(results.iter().all(|(name, ..)| name.contains("danc")));
    }
}
