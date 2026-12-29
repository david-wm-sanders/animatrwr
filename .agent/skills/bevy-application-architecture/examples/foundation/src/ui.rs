//! Keep the controls mounted so a translation change preserves keyboard focus.
use super::{
    Rotor,
    input::{Control, Dialog},
    language::{self, Controls, Locale, Switch},
};
use bevy::{
    a11y::AccessibilityNode,
    feathers::{controls::FeathersButton, display::label},
    input_focus::{InputFocus, tab_navigation::TabGroup},
    picking::hover::Hovered,
    prelude::*,
    ui::InteractionDisabled,
};
use pause_host::{PauseSet, Playback};

#[derive(Component, Default, Clone)]
struct Overlay;

#[derive(Component, Clone)]
enum CopyFor {
    Caption(Control),
    Badge,
    Help,
    Count,
    Status,
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Startup, layout).add_systems(
        Update,
        (availability, present)
            .chain()
            .after(PauseSet::Apply)
            .run_if(resource_exists::<Controls>),
    );
}

fn text(part: CopyFor) -> impl Scene {
    bsn! { @label("") part Pickable::IGNORE }
}

fn button(control: Control) -> impl Scene {
    let badge = (control == Control::Pause).then(|| bsn_list! { @text(CopyFor::Badge) });
    bsn! {
        @FeathersButton {
            @caption: bsn_list! {
                @text(CopyFor::Caption(control))
                --
                {badge}
            }
        }
        control
        Node { min_height: px(36), column_gap: px(8) }
    }
}

fn layout(mut commands: Commands) {
    commands.spawn_scene(bsn! {
        TabGroup
        Node {
            position_type: PositionType::Absolute, bottom: px(20), width: percent(100),
            flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: px(6)
        }
        Children [
            @text(CopyFor::Count)
            --
            Node {column_gap: px(8)}
            Children [
                @button(Control::Pause)
                --
                @button(Control::Open)
            ]
            --
            @text(CopyFor::Help)
        ]
    });
    let panel = commands
        .spawn_scene(bsn! {
            Overlay
            TabGroup::modal()
            Visibility::Hidden
            GlobalZIndex(10)
            Pickable::default()
            BackgroundColor(Color::srgba(0.02,0.03,0.06,0.9))
            Node {
                position_type: PositionType::Absolute, width: percent(100), height: percent(100),
                flex_direction: FlexDirection::Column, align_items: AlignItems::Center,
                justify_content: JustifyContent::Center, row_gap: px(10)
            }
        })
        .id();
    for locale in language::choices() {
        commands.spawn_scene(bsn! { ChildOf(panel) @button(Control::Choose(locale)) });
    }
    commands.spawn_scene(bsn! { ChildOf(panel) @button(Control::Close) });
    commands.spawn_scene(bsn! { ChildOf(panel) @text(CopyFor::Status) });
}

fn availability(
    mut commands: Commands,
    dialog: Res<Dialog>,
    change: Res<Switch>,
    mut overlay: Single<&mut Visibility, With<Overlay>>,
    buttons: Query<(Entity, &Control, Has<InteractionDisabled>)>,
) {
    if !dialog.is_changed() && !change.is_changed() && !overlay.is_added() {
        return;
    }
    overlay.set_if_neq(if dialog.open {
        Visibility::Visible
    } else {
        Visibility::Hidden
    });
    for (entity, control, disabled) in &buttons {
        let blocked = match control {
            Control::Pause | Control::Open => dialog.open,
            Control::Choose(_) => !dialog.open || change.busy(),
            Control::Close => !dialog.open,
        };
        if blocked != disabled {
            if blocked {
                commands.entity(entity).insert(InteractionDisabled);
            } else {
                commands.entity(entity).remove::<InteractionDisabled>();
            }
        }
    }
}

fn caption(control: Control, c: &Controls, paused: bool) -> String {
    match control {
        Control::Pause if paused => c.msg_playback_resume(),
        Control::Pause => c.msg_playback_pause(),
        Control::Open => c.msg_language_open(),
        Control::Close => c.msg_language_close(),
        Control::Choose(Locale::EnGb) => "English (UK)".into(),
        Control::Choose(Locale::EnXa) => "Expanded English (test)".into(),
    }
}

type ButtonState = (
    Entity,
    &'static Control,
    &'static Hovered,
    &'static mut AccessibilityNode,
    Has<InteractionDisabled>,
);

fn present(
    c: Res<Controls>,
    playback: Res<Playback>,
    change: Res<Switch>,
    focus: Res<InputFocus>,
    cubes: Query<(), With<Rotor>>,
    mut buttons: Query<ButtonState>,
    mut labels: Query<(&CopyFor, &mut Text)>,
) {
    let paused = playback.paused();
    let mut hovered = None;
    let mut focused = None;
    for (entity, &control, hover, mut node, disabled) in &mut buttons {
        if c.is_changed() || playback.is_changed() || node.label().is_none() {
            node.set_label(caption(control, &c, paused));
        }
        // The dialog disables the toolbar, but its accessible names must still refresh.
        if disabled {
            continue;
        }
        if hover.0 {
            hovered = Some(control);
        }
        if focus.get() == Some(entity) {
            focused = Some(control);
        }
    }
    for (part, mut text) in &mut labels {
        let value = match part {
            CopyFor::Caption(control) => caption(*control, &c, paused),
            CopyFor::Badge => c.msg_shortcut_space(),
            CopyFor::Count => c.msg_playback_cubes(cubes.iter().len()),
            CopyFor::Help => match hovered.or(focused) {
                Some(Control::Pause) if paused => {
                    c.msg_playback_resume_help(c.msg_shortcut_space())
                }
                Some(Control::Pause) => c.msg_playback_pause_help(c.msg_shortcut_space()),
                Some(Control::Open) => c.msg_language_help(),
                _ => String::new(),
            },
            CopyFor::Status if change.failed => c.msg_language_failed(),
            CopyFor::Status if change.busy() => c.msg_language_loading(),
            CopyFor::Status => String::new(),
        };
        text.set_if_neq(Text::new(value));
    }
}
