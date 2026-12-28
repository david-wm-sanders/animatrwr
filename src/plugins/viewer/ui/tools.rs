//! Interactive display tools. The input controller outlives the scenes it drives.
mod icons;
mod layout;
mod menu;
mod placement;
mod popup;
mod presentation;
#[cfg(test)]
pub(super) mod tests;
use bevy::ui::Pressed;
use bevy_fluent_typed::Localized;
#[cfg(test)]
use icons::Icon;
use icons::Icons;
use presentation::{Presentation, ToolState};

use super::super::{
    AnimationViewer, ViewerMode, benchmark::BenchmarkProgress, i18n::Controls, input::Control,
    input::Dialog, ui::SearchState,
};
use bevy::{
    a11y::AccessibilityNode,
    feathers::{
        FeathersCorePlugin,
        controls::{ButtonVariant, FeathersToolButton},
        dark_theme::create_dark_theme,
        display::label,
        theme::{ThemeTextColor, UiTheme},
        tokens::{self, semantic},
    },
    input_focus::{
        FocusedInput, InputFocus, InputFocusVisible,
        tab_navigation::{
            TabGroup, TabNavigation, TabNavigationPlugin, acquire_focus_tab_index,
            handle_tab_navigation,
        },
    },
    picking::hover::Hovered,
    prelude::*,
    ui::{InteractionDisabled, UiSystems},
    ui_widgets::Activate,
    window::PrimaryWindow,
};

const GAP: f32 = 8.;
const PANEL: Color = Color::srgba_u8(28, 31, 40, 153); // 60% opacity
const EDGE: Color = Color::srgb_u8(75, 83, 101);
pub(super) const ACCENT: Color = Color::srgb_u8(112, 238, 213);

const ICON_SCALE: u32 = 2;

#[derive(Component, Clone, Default)]
struct Tool {
    state: Option<ToolState>,
    title: String,
    detail: String,
}

#[derive(Component, Clone, Default)]
pub(in crate::plugins::viewer) struct ToolPanel;

#[derive(Component, Clone, Default)]
struct Description;

#[derive(Component, Clone, Default)]
struct Detail;

pub(super) fn register(app: &mut App) {
    if !app.is_plugin_added::<FeathersCorePlugin>() {
        app.add_plugins(FeathersCorePlugin);
    }
    let mut theme = create_dark_theme();
    theme.semantic_base.extend([
        (semantic::TEXT_DEFAULT, Color::srgb_u8(237, 241, 250)),
        (semantic::TEXT_DIM, ACCENT),
        (semantic::FOCUS_RING, Color::srgb_u8(255, 211, 110)),
        (semantic::FILL_ACCENT_DEFAULT, Color::srgb_u8(26, 81, 95)),
        (semantic::FILL_ACCENT_HOVER, Color::srgb_u8(33, 103, 118)),
        (semantic::FILL_ACCENT_PRESSED, Color::srgb_u8(12, 51, 64)),
    ]);
    theme.token_assignments.extend([
        (tokens::SCROLLBAR_THUMB, semantic::TEXT_DIM),
        (tokens::SCROLLBAR_THUMB_HOVER, semantic::TEXT_DEFAULT),
    ]);
    app.insert_resource(UiTheme(theme));
    install_tools(app);
}

fn install_tools(app: &mut App) {
    app.add_systems(PostUpdate, update_panel_opacity);
    app.add_message::<popup::SettingsSaved>();
    menu::register(app);
    if !app.is_plugin_added::<TabNavigationPlugin>() {
        app.add_observer(acquire_focus_tab_index).add_systems(
            Startup,
            toolbar_navigation.run_if(not(resource_exists::<BenchmarkProgress>)),
        );
    }
    app.add_systems(
        Startup,
        (spawn_tools, popup::setup).run_if(not(resource_exists::<BenchmarkProgress>)),
    )
    .add_systems(
        Update,
        (layout::arrange, refresh_tools, sync_tools, popup::update)
            .chain()
            .run_if(any_with_component::<ToolPanel>)
            .after(bevy_voxel_anim::VoxelAnimSet::Animate),
    )
    .add_systems(
        PostUpdate,
        placement::position_help
            .after(UiSystems::Layout)
            .before(UiSystems::PostLayout)
            .run_if(any_with_component::<popup::Popup>),
    );
}

// Keep Tab with the picker while the toolbar is hidden. The primary window
// receives keyboard events by default, but isn't itself a navigable widget.
fn toolbar_navigation(mut commands: Commands, window: Single<Entity, With<PrimaryWindow>>) {
    commands.entity(*window).observe(
        |event: On<FocusedInput<bevy::input::keyboard::KeyboardInput>>,
         nav: TabNavigation,
         mut focus: ResMut<InputFocus>,
         visible: ResMut<InputFocusVisible>,
         keys: Res<ButtonInput<KeyCode>>,
         panel: Single<&Visibility, With<ToolPanel>>,
         dialog: Res<Dialog>| {
            if *dialog != Dialog::ConfirmQuit
                && event.input.key_code == KeyCode::Tab
                && (**panel != Visibility::Hidden || *dialog != Dialog::Closed)
            {
                if focus.get() == Some(event.focused_entity) {
                    focus.clear();
                }
                handle_tab_navigation(event, nav, focus, visible, keys);
            }
        },
    );
}

fn spawn_tools(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    cached: Option<Res<Icons>>,
    optional: super::super::input::OptionalControls,
) {
    let rotation = optional.enabled(Control::Rotation);
    let opacity = optional.enabled(Control::Opacity);
    let settings = optional.enabled(Control::Settings);
    if let Some(icons) = cached {
        commands.spawn_scene(layout::display_tools(&icons, rotation, opacity, settings));
    } else {
        let icons = Icons::new(&mut images);
        commands.spawn_scene(layout::display_tools(&icons, rotation, opacity, settings));
        commands.insert_resource(icons);
    }
}

// Only the HUD and tool groups sit directly over the scene. Dialogs and
// fading notifications keep their own backgrounds for readability.
type HudPanel = Or<(With<super::Status>, With<placement::TooltipPlacement>)>;

fn update_panel_opacity(
    feedback: Res<super::super::settings::Feedback>,
    mut panels: Query<&mut BackgroundColor, HudPanel>,
) {
    for mut fill in &mut panels {
        if feedback.is_changed() || fill.is_added() {
            fill.set_if_neq(BackgroundColor(
                PANEL.with_alpha(feedback.panel_opacity_percent / 100.),
            ));
        }
    }
}

pub(super) fn panel() -> impl Scene {
    bsn! {
        Node {
            padding: UiRect::all(px(GAP)),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(10)),
            align_items: AlignItems::Center,
            flex_direction: FlexDirection::Column,
            row_gap: px(4),
        }
        BorderColor::all(EDGE)
        BackgroundColor(PANEL)
        Pickable::IGNORE
    }
}

fn row() -> impl Scene {
    bsn! {
        Node { column_gap: px(GAP) }
        Pickable::IGNORE
    }
}

fn tool_button(icons: &Icons, id: Control) -> impl Scene {
    let icon = icons.get(presentation::icon(id, false));

    let size = px(icons::SIZE * ICON_SCALE);
    let button = layout::Part::Button(id);
    let caption = layout::Part::Caption(id);
    let image = layout::Part::Image(id);
    bsn! {
        @FeathersToolButton {
            @caption: bsn! {
                caption
                Node {
                    column_gap:px(3),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(3),
                }
                Pickable::IGNORE
                Children [
                    ImageNode { image: icon }
                    image
                    Node { width: size, height: size }
                    Pickable::IGNORE
                    --
                    @badge(id)
                ]
            }
        }
        Node {
            width: px(66),
            height: px(64),
            border_radius: BorderRadius::all(px(6)),
            border: UiRect::all(px(2)),
        }
        BorderColor::all(Color::NONE)
        id
        button
        Tool
        on(activate)
        on(clear_pointer_focus)
    }
}

fn badge(id: Control) -> impl Scene {
    bsn! {
        Node {
            padding: UiRect::horizontal(px(6)),
            border_radius: BorderRadius::all(px(3)),
        }
        BackgroundColor(Color::srgb_u8(13, 16, 23))
        Pickable::IGNORE
        Children [
            @label("")
            Localized::<Text,Controls>::new(move |c| if id==Control::Language {c.msg_language_name()}else{id.badge()})
            TextFont { font_size: FontSize::Px(13.) }
            TextColor(Color::WHITE)
            Pickable::IGNORE
        ]
    }
}

fn activate(
    event: On<Activate>,
    tools: Query<&Control, (With<Tool>, Without<InteractionDisabled>)>,
    mut actions: MessageWriter<Control>,
) {
    if let Ok(&id) = tools.get(event.entity) {
        actions.write(id);
    }
}

fn clear_pointer_focus(event: On<PointerClick>, mut focus: ResMut<InputFocus>) {
    if focus.get() == Some(event.entity) {
        focus.clear();
    }
}

fn sync_tools(
    viewer: Res<AnimationViewer>,
    (search, dialog, mode): (Res<SearchState>, Res<Dialog>, Res<ViewerMode>),
    mut focus: ResMut<InputFocus>,
    mut panel: Single<&mut Visibility, With<ToolPanel>>,
    buttons: Query<(), With<Tool>>,
) {
    let show = viewer.show_ui && !search.open && *dialog == Dialog::Closed;
    if (!show || mode.is_changed()) && focus.get().is_some_and(|entity| buttons.contains(entity)) {
        focus.clear();
    }
    panel.set_if_neq(if show {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
}

type ButtonData<'a> = (
    Entity,
    &'a Control,
    &'a mut Tool,
    &'a mut ButtonVariant,
    &'a mut BorderColor,
    &'a mut AccessibilityNode,
    Has<Pressed>,
    Has<InteractionDisabled>,
);

#[derive(bevy::ecs::system::SystemParam)]
struct ToolVisibility<'w, 's> {
    viewer: Res<'w, AnimationViewer>,
    search: Res<'w, SearchState>,
    dialog: Res<'w, Dialog>,
    mode: Res<'w, ViewerMode>,
    window: Option<Single<'w, 's, &'static Window, With<PrimaryWindow>>>,
}

fn refresh_tools(
    mut commands: Commands,
    controls: Res<Controls>,
    presentation: Presentation,
    icons: Option<Res<Icons>>,
    visibility: ToolVisibility,
    mut buttons: Query<ButtonData>,
    (children, mut images): (Query<&Children>, Query<&mut ImageNode>),
) {
    let Some(icons) = icons else { return };
    let ToolVisibility {
        viewer,
        search,
        dialog,
        mode,
        window,
    } = visibility;
    for (entity, &id, mut tool, mut variant, mut border, mut accessible, pressed, disabled) in
        &mut buttons
    {
        // A direction can change meaning at X. A hold begun in one view
        // must end before the new camera gets a chance to sample it.
        if mode.is_changed() && pressed {
            commands.entity(entity).remove::<Pressed>();
        }
        let state = presentation.state(id, pressed && !mode.is_changed());
        let unavailable = state.disabled.is_some()
            || !viewer.show_ui
            || search.open
            || *dialog != Dialog::Closed
            || window.as_ref().is_some_and(|window| !window.focused);
        if unavailable != disabled {
            if unavailable {
                commands
                    .entity(entity)
                    .insert(InteractionDisabled)
                    .remove::<Pressed>();
            } else {
                commands.entity(entity).remove::<InteractionDisabled>();
            }
        }
        if tool.state == Some(state) && !controls.is_changed() {
            continue;
        }
        let selected = state.selected();
        variant.set_if_neq(ButtonVariant::selected(selected));
        border.set_if_neq(BorderColor::all(if selected {
            ACCENT
        } else {
            Color::NONE
        }));
        if tool
            .state
            .is_none_or(|old| old.icon() != state.icon() || old.disabled != state.disabled)
        {
            for child in children.iter_descendants(entity) {
                if let Ok(mut image) = images.get_mut(child) {
                    image.image = icons.get(state.icon());
                    image.color =
                        Color::WHITE.with_alpha(if state.disabled.is_some() { 0.38 } else { 1. });
                }
            }
        }
        let (title, detail) = state.labels(&controls);
        accessible.set_label(format!(
            "{} — {detail}",
            controls.msg_shortcut_label(&title, id.shortcut())
        ));
        *tool = Tool {
            state: Some(state),
            title,
            detail,
        };
    }
}
