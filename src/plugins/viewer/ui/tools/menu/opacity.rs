//! Keep the model visible to the left of the panel while adjusting the preview.
use super::{Choice, Controls, MenuRoot, button, panel, row};
use crate::plugins::viewer::{
    OpacityAction, OpacityMode,
    opacity::{Motion, Preview, UpdatePreview},
};
use bevy::{
    a11y::AccessibilityNode,
    feathers::{
        controls::{ButtonVariant, FeathersButton, FeathersSlider},
        display::label,
        theme::ThemeTextColor,
        tokens,
    },
    input_focus::{FocusCause, InputFocus, tab_navigation::TabGroup},
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{Activate, SliderPrecision, SliderStep, SliderValue, ValueChange},
};
use std::time::Duration;

#[derive(Component, Clone, Copy)]
struct Command(OpacityAction);

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Setting {
    Reveal,
    Duration,
    Easing,
    Width,
    Padding,
}

impl Setting {
    fn value(self, preview: &Preview) -> f32 {
        match self {
            Self::Reveal => preview.fraction() * 100.,
            Self::Duration => preview.duration.as_secs_f32(),
            Self::Easing => preview.easing.as_secs_f32() * 1000.,
            Self::Width => preview.width,
            Self::Padding => preview.padding,
        }
    }

    fn action(self, value: f32) -> OpacityAction {
        match self {
            Self::Reveal => OpacityAction::Scrub(value / 100.),
            Self::Duration => OpacityAction::Duration(Duration::from_secs_f32(value)),
            Self::Easing => OpacityAction::Easing(Duration::from_secs_f32(value / 1000.)),
            Self::Width => OpacityAction::Width(value),
            Self::Padding => OpacityAction::Padding(value),
        }
    }
}

pub(super) fn register(app: &mut App) {
    app.add_systems(
        PostUpdate,
        sync.after(UpdatePreview)
            .run_if(any_with_component::<Setting>),
    );
}

pub(super) fn open(commands: &mut Commands, c: &Controls, focus: &mut InputFocus) {
    let title = c.msg_opacity_title();
    let root = commands
        .spawn_scene(bsn! {
            MenuRoot
            TabGroup::modal()
            GlobalZIndex(10)
            Node {position_type:PositionType::Absolute,right:px(12),top:px(0),bottom:px(0),
                max_width:percent(95),align_items:AlignItems::Center}
            Pickable::IGNORE
        })
        .id();
    let body = commands
        .spawn_scene(bsn! {
            ChildOf(root)
            @panel()
            Pickable::default()
            BackgroundColor(Color::srgba(0.08,0.10,0.14,0.96))
            Node {width:px(320),max_width:percent(100),padding:UiRect::all(px(14)),row_gap:px(10)}
            Children [
                @label(title)
                ThemeTextColor(tokens::TEXT_DIM)
                TextFont {font_size:FontSize::Px(19.)}
                --
                @row() Children [
                    @action(OpacityAction::Mode(OpacityMode::Uniform), c.msg_opacity_uniform())
                    --
                    @action(OpacityAction::Mode(OpacityMode::Sweep), c.msg_opacity_sweep())
                ]
            ]
        })
        .id();

    let reveal = slider(commands, body, Setting::Reveal, c.msg_opacity_reveal());
    focus.set(reveal, FocusCause::Auto);
    commands.spawn_scene(bsn! {
        ChildOf(body)
        @row() Children [
            @action(OpacityAction::FadeIn, c.msg_opacity_fade_in())
            --
            @action(OpacityAction::FadeOut, c.msg_opacity_fade_out())
        ]
    });
    slider(commands, body, Setting::Duration, c.msg_opacity_duration());
    slider(commands, body, Setting::Easing, c.msg_opacity_easing());
    slider(commands, body, Setting::Width, c.msg_opacity_width());
    slider(commands, body, Setting::Padding, c.msg_opacity_padding());
    let close = c.msg_shortcut_label(c.msg_dialog_close(), "Esc");
    commands.spawn_scene(bsn! {
        ChildOf(body)
        @row() Children [
            @action(OpacityAction::Off, c.msg_opacity_reset())
            --
            @button(Choice::Close, close)
            Node {min_width:px(112)}
        ]
    });
}

fn action(request: OpacityAction, caption: String) -> impl Scene {
    let command = Command(request);
    bsn! {
        @FeathersButton { @caption:bsn! { @label(caption) Pickable::IGNORE } }
        Node {min_width:px(112),min_height:px(36)}
        command
        on(activate_action)
    }
}

fn activate_action(
    event: On<Activate>,
    buttons: Query<&Command>,
    mut actions: MessageWriter<OpacityAction>,
) {
    if let Ok(command) = buttons.get(event.entity) {
        actions.write(command.0);
    }
}

fn slider(commands: &mut Commands, parent: Entity, setting: Setting, caption: String) -> Entity {
    let (min, max, step, precision): (f32, f32, f32, i32) = match setting {
        Setting::Reveal => (0., 100., 1., 0),
        Setting::Duration => (1., 10., 0.5, 1),
        Setting::Easing => (0., 500., 25., 0),
        Setting::Width => (0.5, 5., 0.1, 1),
        Setting::Padding => (0., 20., 1., 0),
    };
    let name = caption.clone();
    let row = commands
        .spawn_scene(bsn! {
            ChildOf(parent)
            Node {width:percent(100),align_items:AlignItems::Center,column_gap:px(8)}
            Children [@label(caption) Node {width:percent(49)}]
        })
        .id();
    let mut slider = commands.spawn_scene(bsn! {
        ChildOf(row)
        @FeathersSlider { @min:min, @max:max }
        SliderStep(step)
        SliderPrecision(precision)
        setting
        on(adjust)
    });
    slider
        .entry::<AccessibilityNode>()
        .and_modify(move |mut node| node.set_label(name));
    slider.id()
}

fn adjust(
    event: On<ValueChange<f32>>,
    settings: Query<(&Setting, &bevy::ui_widgets::SliderRange), Without<InteractionDisabled>>,
    mut actions: MessageWriter<OpacityAction>,
) {
    if event.value.is_finite()
        && let Ok((setting, range)) = settings.get(event.source)
    {
        actions.write(setting.action(range.clamp(event.value)));
    }
}

// Read back the same state used for the camera, including automatic progress
// and changes made while the panel was closed. Never feed updates back as input.
fn sync(
    mut commands: Commands,
    preview: Res<Preview>,
    sliders: Query<(Entity, &Setting, &SliderValue, Has<InteractionDisabled>)>,
    mut buttons: Query<(&Command, &mut ButtonVariant)>,
) {
    for (entity, &setting, value, disabled) in &sliders {
        let next = SliderValue(setting.value(&preview));
        if *value != next {
            commands.entity(entity).insert(next);
        }
        let unavailable = matches!(setting, Setting::Width | Setting::Padding)
            && preview.mode == OpacityMode::Uniform;
        if disabled != unavailable {
            if unavailable {
                commands.entity(entity).insert(InteractionDisabled);
            } else {
                commands.entity(entity).remove::<InteractionDisabled>();
            }
        }
    }
    for (command, mut variant) in &mut buttons {
        let selected = match command.0 {
            OpacityAction::Mode(mode) => preview.mode == mode,
            OpacityAction::FadeIn => preview.motion == Motion::In,
            OpacityAction::FadeOut => preview.motion == Motion::Out,
            OpacityAction::Off => preview.motion == Motion::Off,
            _ => false,
        };
        variant.set_if_neq(ButtonVariant::selected(selected));
    }
}

#[cfg(test)]
mod tests;
