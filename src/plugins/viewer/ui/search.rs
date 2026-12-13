//! Combined catalog and clip search. Labels ignore picking so the entire row is clickable.
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::{
    ButtonState,
    mouse::{AccumulatedMouseScroll, MouseScrollUnit},
};
use bevy::picking::{Pickable, hover::PickingInteraction};
use bevy::prelude::*;

use super::super::{
    ViewerMode, ViewerSet,
    catalog::{CatalogSelection, ModelCatalog, activate_external_model},
    controls::select_clip,
    stress_test::StressTestCharacter,
};
use super::SearchState;
use crate::{AnimationPlayer, AnimationSet, ClipTransition, assets::VoxelAnimationAsset};

const ROW_HEIGHT: f32 = 30.;
const ROW_GAP: f32 = 3.;

pub(super) fn register(app: &mut App) {
    app.add_systems(Startup, setup_search_picker).add_systems(
        Update,
        (
            read_search_input,
            update_row_colors,
            apply_selection,
            update_panel,
            update_results,
            scroll_results,
        )
            .chain()
            .in_set(ViewerSet::Search),
    );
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
            Text::new("Wheel or PgUp/PgDn to scroll | Click to select | Esc to close"),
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

fn read_search_input(mut keyboard: MessageReader<KeyboardInput>, mut search: ResMut<SearchState>) {
    if !search.open {
        for event in keyboard.read() {
            if event.state == ButtonState::Pressed && event.key_code == KeyCode::KeyF {
                search.open = true;
                search.query.clear();
            }
        }
    } else {
        for event in keyboard.read() {
            if event.state != ButtonState::Pressed {
                continue;
            }
            match &event.logical_key {
                Key::Escape => search.open = false,
                Key::Backspace => {
                    search.query.pop();
                }
                _ => {
                    if let Some(text) = &event.text
                        && !text.chars().any(char::is_control)
                    {
                        search.query.push_str(text);
                    }
                }
            }
        }
    }
}

type ChangedRow = (With<SearchResultEntry>, Changed<PickingInteraction>);

fn update_row_colors(
    mut row_backgrounds: Query<(&PickingInteraction, &mut BackgroundColor), ChangedRow>,
) {
    for (interaction, mut color) in &mut row_backgrounds {
        color.0 = match interaction {
            PickingInteraction::Pressed => Color::srgb(0.22, 0.34, 0.48),
            PickingInteraction::Hovered => Color::srgb(0.16, 0.21, 0.29),
            PickingInteraction::None => Color::srgb(0.09, 0.11, 0.15),
        };
    }
}

fn apply_selection(
    mut commands: Commands,
    mut search: ResMut<SearchState>,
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
    catalog: Option<&ModelCatalog>,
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
    mode: Res<ViewerMode>,
    catalog: Res<ModelCatalog>,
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

    let Some(handle) = catalog
        .animations
        .as_ref()
        .or_else(|| characters.iter().next().map(|set| &set.0))
    else {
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
    let Some(animation) = animations.get(handle) else {
        return;
    };
    *results.displayed = Some(handle.id());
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
    if search.is_changed() || keys.just_pressed(KeyCode::Home) {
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
    fn pressing_an_animation_row_starts_a_cross_fade_and_closes_search() {
        let mut app = App::new();
        app.init_resource::<ViewerMode>()
            .init_resource::<ModelCatalog>()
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
        let animation = crate::parsing::parse_animation_asset(include_str!(
            "../../../assets/soldier.animations"
        ))
        .unwrap();
        let catalog = ModelCatalog {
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
