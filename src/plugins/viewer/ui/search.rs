//! Combined catalog and clip search. Labels ignore picking so the entire row is clickable.
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::{
    ButtonState,
    mouse::{AccumulatedMouseScroll, MouseScrollUnit},
};
use bevy::picking::{Pickable, hover::PickingInteraction};
use bevy::prelude::*;
use bevy::ui::{UiGlobalTransform, UiSystems};

use super::super::{
    ViewerMode, ViewerSet,
    catalog::{CatalogSelection, activate_external_model},
    controls::select_clip,
    stress_test::StressTestCharacter,
};
use super::SearchState;
use bevy_rwr_assets::VoxelAnimationAsset;
use bevy_voxel_anim::components::{AnimationPlayer, AnimationSet, ClipTransition};
use rwr_catalog::integration::LoadedCatalog;

const ROW_HEIGHT: f32 = 30.;
const ROW_GAP: f32 = 3.;

#[derive(Resource, Default)]
struct SearchNavigation {
    keys: Vec<NavigationKey>,
    focused: Option<Entity>,
    confirmed: Option<Entity>,
    reset_scroll: bool,
    reveal_focused: bool,
}

#[derive(Clone, Copy)]
enum NavigationKey {
    Up,
    Down,
    Confirm,
}

pub(super) fn register(app: &mut App) {
    app.init_resource::<SearchNavigation>()
        .add_systems(Startup, setup_search_picker)
        .add_systems(
            Update,
            (
                read_search_input,
                update_results,
                navigate_results,
                apply_selection,
                update_panel,
                update_row_colors,
                scroll_results,
            )
                .chain()
                .in_set(ViewerSet::Search),
        )
        .add_systems(PostUpdate, reveal_focused_row.after(UiSystems::Layout));
}

#[derive(Component)]
struct SearchPanel;

#[derive(Component)]
struct SearchTitle;

#[derive(Component)]
struct SearchQueryLabel;

#[derive(Component)]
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
}

fn setup_search_picker(mut commands: Commands) {
    let panel = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: percent(10),
                top: percent(8),
                width: percent(80),
                height: percent(84),
                padding: UiRect::all(px(12)),
                flex_direction: FlexDirection::Column,
                row_gap: px(8),
                ..default()
            },
            GlobalZIndex(100),
            BackgroundColor(Color::srgba(0.055, 0.065, 0.085, 0.98)),
            Visibility::Hidden,
            SearchPanel,
        ))
        .id();

    commands.entity(panel).with_children(|parent| {
        parent.spawn((
            Text::new("Find a model or animation"),
            SearchTitle,
            TextFont {
                font_size: FontSize::Px(18.0),
                ..default()
            },
            TextColor(Color::srgb(0.95, 0.96, 1.0)),
        ));
        parent.spawn((
            Node {
                width: percent(100),
                min_height: px(36),
                padding: UiRect::axes(px(10), px(7)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.12, 0.14, 0.18)),
            Text::new("Type to search models and animations"),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(Color::srgb(0.86, 0.89, 0.94)),
            SearchQueryLabel,
        ));
        parent.spawn((
            Text::new("Up/Down to highlight | Enter or click to select | Wheel or PgUp/PgDn to scroll | Esc to close"),
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
            TextColor(Color::srgb(0.62, 0.67, 0.75)),
        ));
        parent.spawn((
            Node {
                width: percent(100),
                flex_grow: 1.0,
                min_height: px(0),
                flex_direction: FlexDirection::Column,
                row_gap: px(ROW_GAP),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ScrollPosition::default(),
            SearchResultsContainer,
        ));
    });
}

fn read_search_input(
    mut keyboard: MessageReader<KeyboardInput>,
    mut search: ResMut<SearchState>,
    mut navigation: ResMut<SearchNavigation>,
) {
    navigation.keys.clear();
    navigation.confirmed = None;
    navigation.reset_scroll = false;
    navigation.reveal_focused = false;
    let mut cancelled = false;
    for event in keyboard.read() {
        if cancelled || event.state != ButtonState::Pressed {
            continue;
        }
        if !search.open {
            if event.key_code == KeyCode::KeyF && !event.repeat {
                search.open = true;
                search.query.clear();
            }
            continue;
        }
        match event.key_code {
            KeyCode::ArrowUp => navigation.keys.push(NavigationKey::Up),
            KeyCode::ArrowDown => navigation.keys.push(NavigationKey::Down),
            KeyCode::Enter | KeyCode::NumpadEnter => {
                if !event.repeat {
                    navigation.keys.push(NavigationKey::Confirm);
                }
            }
            _ => {
                read_query_key(event, &mut search);
                cancelled = !search.open;
            }
        }
    }
}

fn read_query_key(event: &KeyboardInput, search: &mut ResMut<SearchState>) {
    match &event.logical_key {
        Key::Escape => search.open = false,
        Key::Backspace if !search.query.is_empty() => {
            search.query.pop();
        }
        _ => {
            if let Some(text) = &event.text
                && !text.is_empty()
                && !text.chars().any(char::is_control)
            {
                search.query.push_str(text);
            }
        }
    }
}

fn navigate_results(
    search: Res<SearchState>,
    mut navigation: ResMut<SearchNavigation>,
    containers: Query<&Children, With<SearchResultsContainer>>,
    rows: Query<&Node, With<SearchResultEntry>>,
) {
    if !search.open {
        navigation.focused = None;
        return;
    }
    navigation.reset_scroll |= search.is_changed();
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
                .is_ok_and(|node| node.display != Display::None)
        })
        .collect();
    let mut index = if navigation.reset_scroll {
        (!search.query.is_empty() && !visible.is_empty()).then_some(0)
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
            Some(PickingInteraction::Pressed) => Color::srgb(0.22, 0.34, 0.48),
            _ if navigation.focused == Some(row) => Color::srgb(0.25, 0.37, 0.54),
            Some(PickingInteraction::Hovered) => Color::srgb(0.16, 0.21, 0.29),
            _ => Color::srgb(0.09, 0.11, 0.15),
        };
        color.set_if_neq(BackgroundColor(background));
    }
}

fn apply_selection(
    mut commands: Commands,
    mut search: ResMut<SearchState>,
    navigation: Res<SearchNavigation>,
    data: CatalogSelection,
    mode: Res<ViewerMode>,
    mut characters: Query<
        (
            Entity,
            Has<StressTestCharacter>,
            &mut AnimationPlayer,
            &mut ClipTransition,
        ),
        With<AnimationSet>,
    >,
    clicked_rows: Query<
        (&PickingInteraction, &SearchResultEntry, &Node),
        Changed<PickingInteraction>,
    >,
    entries: Query<&SearchResultEntry>,
) {
    let CatalogSelection {
        catalog,
        mut selection,
        animations,
    } = data;
    let mut selected = None;
    for (interaction, entry, node) in &clicked_rows {
        if node.display != Display::None && *interaction == PickingInteraction::Pressed {
            selected = Some(entry.0.clone());
            break;
        }
    }

    let selected = selected.or_else(|| {
        navigation
            .confirmed
            .and_then(|row| entries.get(row).ok())
            .map(|entry| entry.0.clone())
    });
    if search.open
        && let Some(choice) = selected
    {
        if *mode == ViewerMode::StressTest {
            if let SearchChoice::Animation(name) = choice {
                for (_, in_grid, mut player, mut transition) in &mut characters {
                    if in_grid {
                        select_clip(&mut player, &mut transition, name.clone());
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
        match choice {
            SearchChoice::Model(index) => {
                let selected_clip = character.and_then(|entity| {
                    characters
                        .get(entity)
                        .ok()
                        .map(|(_, _, player, _)| player.clip_name.clone())
                });
                activate_external_model(
                    &mut commands,
                    &catalog,
                    &mut selection,
                    &animations,
                    index,
                    selected_clip.as_deref(),
                );
            }
            SearchChoice::Animation(name) => {
                if let Some(entity) = character
                    && let Ok((_, _, mut player, mut transition)) = characters.get_mut(entity)
                {
                    select_clip(&mut player, &mut transition, name);
                }
            }
        }
        search.open = false;
    }
}

fn update_panel(
    search: Res<SearchState>,
    mode: Res<ViewerMode>,
    mut panels: Query<&mut Visibility, With<SearchPanel>>,
    mut titles: Query<&mut Text, (With<SearchTitle>, Without<SearchQueryLabel>)>,
    mut query_text: Query<&mut Text, With<SearchQueryLabel>>,
) {
    if !search.is_changed() && !mode.is_changed() {
        return;
    }
    let grid = *mode == ViewerMode::StressTest;
    if mode.is_changed() {
        for mut title in &mut titles {
            **title = if grid {
                "Find an animation"
            } else {
                "Find a model or animation"
            }
            .into();
        }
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
            "Type to search animations".to_owned()
        } else if search.query.is_empty() {
            "Type to search models and animations".to_owned()
        } else {
            format!("> {}", search.query)
        };
        if **text != content {
            **text = content;
        }
    }
}

fn sorted_results(
    catalog: Option<&LoadedCatalog>,
    animation: &VoxelAnimationAsset,
) -> Vec<(String, String, SearchChoice)> {
    let mut matches = catalog
        .into_iter()
        .flat_map(|catalog| &catalog.models)
        .enumerate()
        .map(|(index, (name, _))| {
            (
                name.to_lowercase(),
                format!("MODEL  -  {name}"),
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
                        format!("ANIMATION  -  {name}"),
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
    animations: Res<Assets<VoxelAnimationAsset>>,
    characters: Query<&AnimationSet>,
    mut results: ResultRows,
) {
    let mut invalidate = catalog.is_changed() || mode.is_changed();
    for event in results.events.read() {
        if let AssetEvent::Modified { id } | AssetEvent::Removed { id } = event {
            invalidate |= Some(*id) == *results.displayed;
        }
    }
    if invalidate {
        *results.displayed = None;
    }
    if !search.open {
        return;
    }

    let handle = catalog
        .animations
        .as_ref()
        .or_else(|| characters.iter().next().map(|set| &set.0));
    let Some((handle, animation)) =
        handle.and_then(|handle| animations.get(handle).map(|animation| (handle, animation)))
    else {
        if results.rows.iter().any(|(_, row, _)| row.name.is_some()) {
            *results.displayed = None;
            navigation.reset_scroll = true;
            replace_rows(&mut commands, &results, Vec::new(), "");
        }
        return;
    };
    if *results.displayed == Some(handle.id()) {
        if search.is_changed() {
            let query = search.query.to_lowercase();
            let mut any = false;
            let mut empty = None;
            for (entity, row, node) in &mut results.rows {
                if let Some(name) = &row.name {
                    let visible = name.contains(&query);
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
    );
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
    wheel: Res<AccumulatedMouseScroll>,
    keys: Res<ButtonInput<KeyCode>>,
    mut results: Query<(&ComputedNode, &mut ScrollPosition), With<SearchResultsContainer>>,
) {
    if !search.open {
        return;
    }
    let Ok((node, mut scroll)) = results.single_mut() else {
        return;
    };
    if navigation.reset_scroll || keys.just_pressed(KeyCode::Home) {
        scroll.y = 0.;
        return;
    }
    let scale = node.inverse_scale_factor();
    let max = ((node.content_size().y - node.size().y) * scale).max(0.);
    let row = ROW_HEIGHT + ROW_GAP;
    let page = (node.size().y * scale - row).max(row);
    let delta = match wheel.unit {
        MouseScrollUnit::Line => wheel.delta.y * row,
        MouseScrollUnit::Pixel => wheel.delta.y,
    };
    let mut y = scroll.y - delta;
    if keys.just_pressed(KeyCode::PageDown) {
        y += page;
    }
    if keys.just_pressed(KeyCode::PageUp) {
        y -= page;
    }
    if keys.just_pressed(KeyCode::End) {
        y = max;
    }
    let y = y.clamp(0., max);
    if scroll.y != y {
        scroll.y = y;
    }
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
    let Ok((viewport, viewport_transform, mut scroll)) = results.single_mut() else {
        return;
    };
    let center = row_transform.affine().translation.y - viewport_transform.affine().translation.y;
    // Use the current layout, including the filter and any scroll offset applied this frame.
    let y = scroll_to_reveal_row(viewport, row, center);
    if scroll.y != y {
        scroll.y = y;
    }
}

fn scroll_to_reveal_row(viewport: &ComputedNode, row: &ComputedNode, center: f32) -> f32 {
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

fn replace_rows(
    commands: &mut Commands,
    results: &ResultRows,
    matches: Vec<(String, String, SearchChoice)>,
    query: &str,
) {
    for (row, ..) in &results.rows {
        commands.entity(row).despawn();
    }
    let Some(container) = results.container.iter().next() else {
        return;
    };
    commands.entity(container).with_children(|parent| {
        let empty = !matches.iter().any(|(name, ..)| name.contains(query));
        parent.spawn((
            Node {
                display: row_display(empty),
                ..default()
            },
            Text::new("No matches"),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(Color::srgb(0.7, 0.73, 0.8)),
            SearchResultContent { name: None },
        ));
        for (name, label, choice) in matches {
            parent
                .spawn((
                    Node {
                        display: row_display(name.contains(query)),
                        width: percent(100),
                        min_width: percent(100),
                        min_height: px(ROW_HEIGHT),
                        align_items: AlignItems::Center,
                        padding: UiRect::horizontal(px(8)),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.09, 0.11, 0.15)),
                    Pickable::default(),
                    SearchResultContent { name: Some(name) },
                    SearchResultEntry(choice),
                ))
                .with_children(|row| {
                    row.spawn((
                        Text::new(label),
                        TextFont {
                            font_size: FontSize::Px(14.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.9, 0.92, 0.97)),
                        Pickable::IGNORE,
                    ));
                });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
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
    fn pressing_an_animation_row_starts_a_cross_fade_and_closes_search() {
        let mut app = App::new();
        app.init_resource::<ViewerMode>()
            .init_resource::<SearchNavigation>()
            .init_resource::<LoadedCatalog>()
            .init_resource::<crate::plugins::viewer::catalog::ViewerSelection>()
            .init_resource::<Assets<VoxelAnimationAsset>>()
            .insert_resource(SearchState {
                open: true,
                query: "walk".into(),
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
        app.world_mut().spawn((
            SearchResultEntry(SearchChoice::Animation("walking".into())),
            Node::default(),
            PickingInteraction::Pressed,
        ));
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
