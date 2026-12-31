//! Keep widget entities alive across preview updates and Fluent publications.
use super::*;
use crate::plugins::viewer::ui::{
    search::scroll_to_reveal_row,
    tools::{panel, popup::fade_alpha},
};
use bevy::{
    a11y::AccessibilityNode,
    feathers::{
        controls::{
            ButtonVariant, FeathersButton, FeathersScrollbar, FeathersSlider, ScrollbarGutter,
        },
        display::label,
        theme::ThemeTextColor,
        tokens,
    },
    input::mouse::{AccumulatedMouseScroll, MouseScrollUnit},
    input_focus::tab_navigation::TabGroup,
    ui::{InteractionDisabled, UiSystems},
    ui_widgets::{
        Activate, ControlOrientation, Scrollbar, SliderPrecision, SliderStep, SliderValue,
        ValueChange,
    },
};

#[derive(Component, Clone, Copy)]
enum Caption {
    Colour(Swatch),
    Standard,
    GlowHint,
    Title,
    ActiveGraphics,
    Button(Action),
    Slider(SliderField),
    Info(Field),
    Feedback,
    PlaybackHint,
    Sample(InterfaceSlider),
}

#[derive(Component, Clone, Default)]
struct Body;

#[derive(Component, Clone)]
struct Page {
    category: Category,
    last_focus: Option<Entity>,
}

pub(super) fn register(app: &mut App) {
    app.add_systems(PostUpdate, preview_timing.run_if(resource_exists::<Draft>));
    app.add_systems(
        Update,
        refresh
            .after(i18n::publish_language)
            .run_if(resource_exists::<Draft>),
    )
    .add_systems(
        PostUpdate,
        scroll
            .after(UiSystems::Layout)
            .before(UiSystems::PostLayout)
            .run_if(resource_exists::<Draft>),
    );
}

// The modal hides the real toolbar. Replay both hold times together
// without activating a tool or publishing a fake save notification.
fn preview_timing(
    draft: Res<Draft>,
    feedback: Res<Feedback>,
    time: Res<Time<Real>>,
    mut start: Local<Option<std::time::Duration>>,
    mut samples: Query<(&Caption, &mut TextColor), With<TimingSample>>,
) {
    if draft.category != Category::Interface {
        *start = None;
        return;
    }
    let now = time.elapsed();
    if feedback.is_changed() || draft.is_added() {
        *start = Some(now);
    }
    let elapsed = now.saturating_sub(*start.get_or_insert(now)).as_secs_f32();
    for (caption, mut colour) in &mut samples {
        if let Caption::Sample(slider) = *caption {
            let alpha = fade_alpha(elapsed, feedback.value(slider));
            colour.set_if_neq(TextColor(Color::WHITE.with_alpha(alpha)));
        }
    }
}

#[derive(Component, Clone, Default)]
pub(super) struct TimingSample;

fn button(action: Action) -> impl Scene {
    let caption = Caption::Button(action);
    let variant = if action == Action::Apply {
        ButtonVariant::Primary
    } else {
        ButtonVariant::Normal
    };
    bsn! {
        @FeathersButton { @variant:variant, @caption:bsn! { @label("") caption Pickable::IGNORE } }
        Node {min_height:px(32),min_width:px(80),flex_shrink:0.}
        action
        on(activate)
    }
}

fn row(action: Action, field: Field) -> impl Scene {
    bsn! {
        Node {column_gap:px(10),align_items:AlignItems::Center,flex_shrink:0.}
        Children [
            @button(action) Node {flex_grow:1.}
            --
            @button(Action::Reset(field))
        ]
    }
}

fn info(field: Field) -> impl Scene {
    let caption = Caption::Info(field);
    bsn! {
        @label("") caption TextFont {font_size:FontSize::Px(13.)}
        Node {flex_shrink:0.,margin:UiRect::bottom(px(4))}
    }
}

fn slider(field: SliderField) -> impl Scene {
    let caption = Caption::Slider(field);
    let (min, max, step, precision): (f32, f32, f32, i32) = match field {
        SliderField::Channel(..) => (0., 255., 1., 0),
        SliderField::Width(slider) => {
            let (min, max) = slider.limits();
            let precision = if slider == OutlineSlider::Thickness {
                0
            } else {
                2
            };
            (min, max, slider.step(), precision)
        }
        SliderField::Distance(_) => (0., MAX_OPAQUE, 0.5, 1),
        SliderField::GlowMinimum | SliderField::GlowMaximum => {
            (GlowRange::MIN, GlowRange::MAX, 0.5, 1)
        }
        SliderField::Playback(slider) => {
            let (min, max) = slider.limits();
            match slider {
                PlaybackSlider::Speed => (min, max, 5., 0),
                PlaybackSlider::Transition => (min, max, 0.05, 2),
            }
        }
        SliderField::Interface(slider) => {
            let (min, max) = slider.limits();
            if slider == InterfaceSlider::Opacity {
                (min, max, 1., 0)
            } else {
                (min, max, 0.5, 1)
            }
        }
        SliderField::Speed(speed) => {
            let (min, max) = speed.limits();
            if speed == CameraSpeed::Shift {
                (min, max, 0.25, 2)
            } else {
                (min, max, 1., 0)
            }
        }
    };
    let reset = match field {
        SliderField::Channel(..)
        | SliderField::Distance(_)
        | SliderField::GlowMinimum
        | SliderField::GlowMaximum => None,
        SliderField::Playback(slider) => {
            Some(bsn_list! { @button(Action::Reset(Field::Playback(slider))) })
        }
        SliderField::Width(slider) => {
            Some(bsn_list! { @button(Action::Reset(Field::Width(slider))) })
        }
        SliderField::Speed(speed) => {
            Some(bsn_list! { @button(Action::Reset(Field::Speed(speed))) })
        }
        SliderField::Interface(slider) => {
            Some(bsn_list! { @button(Action::Reset(Field::Interface(slider))) })
        }
    };
    bsn! {
        Node {column_gap:px(10),align_items:AlignItems::Center,flex_shrink:0.}
        Children [
            @label("") caption Node {width:percent(43)}
            --
            @FeathersSlider { @min:min, @max:max }
            field SliderStep(step) SliderPrecision(precision)
            on(adjust_slider)
            --
            {reset}
        ]
    }
}

fn rate(speed: CameraSpeed) -> impl Scene {
    bsn! {
        Node {flex_direction:FlexDirection::Column, flex_shrink:0.,row_gap:px(2)}
        Children [
            @slider(SliderField::Speed(speed))
            --
            @info(Field::Speed(speed))
        ]
    }
}

fn playback_controls() -> impl Scene {
    let hint = Caption::PlaybackHint;
    bsn! {
        Node {flex_direction:FlexDirection::Column,flex_shrink:0.,row_gap:px(6)}
        Children [
            @slider(SliderField::Playback(PlaybackSlider::Speed))
            --
            @info(Field::Playback(PlaybackSlider::Speed))
            --
            @slider(SliderField::Playback(PlaybackSlider::Transition))
            --
            @info(Field::Playback(PlaybackSlider::Transition))
            --
            @row(Action::ToggleLooping, Field::Looping)
            --
            @info(Field::Looping)
            --
            @row(Action::ToggleStartPaused, Field::StartPaused)
            --
            @info(Field::StartPaused)
            --
            @label("") hint
            --
            @button(Action::ResetPlayback)
        ]
    }
}

fn interface_controls() -> impl Scene {
    let help = Caption::Sample(InterfaceSlider::Help);
    let notice = Caption::Sample(InterfaceSlider::Notice);
    bsn! {
        Node {flex_direction:FlexDirection::Column,flex_shrink:0.,row_gap:px(6)}
        Children [
            @slider(SliderField::Interface(InterfaceSlider::Opacity))
            --
            @info(Field::Interface(InterfaceSlider::Opacity))
            --
            @slider(SliderField::Interface(InterfaceSlider::Help))
            --
            @info(Field::Interface(InterfaceSlider::Help))
            --
            @slider(SliderField::Interface(InterfaceSlider::Notice))
            --
            @info(Field::Interface(InterfaceSlider::Notice))
            --
            @row(Action::ToggleStatistics, Field::Statistics)
            --
            @info(Field::Statistics)
            --
            @button(Action::ResetInterface)
            --
            @label("") TimingSample help
            --
            @label("") TimingSample notice
        ]
    }
}

#[derive(Component, Clone, Default)]
pub(super) struct StandardLimits;

fn colour(swatch: Swatch) -> impl Scene {
    let caption = Caption::Colour(swatch);
    bsn! {
        Node {flex_direction:FlexDirection::Column,flex_shrink:0.,row_gap:px(4)}
        Children [
            Node {column_gap:px(10),align_items:AlignItems::Center,flex_shrink:0.}
            Children [
                swatch BackgroundColor(Color::BLACK) BorderColor::all(Color::WHITE)
                Node {width:px(24),height:px(24),border:UiRect::all(px(1)),flex_shrink:0.}
                --
                @label("") caption Node {flex_grow:1.}
                --
                @button(Action::Reset(Field::Colour(swatch)))
            ]
            --
            @slider(SliderField::Channel(swatch,0))
            --
            @slider(SliderField::Channel(swatch,1))
            --
            @slider(SliderField::Channel(swatch,2))
            --
            @info(Field::Colour(swatch))
        ]
    }
}

fn appearance_controls() -> impl Scene {
    let caption = Caption::Standard;
    let glow_hint = Caption::GlowHint;
    bsn! {
        Node {flex_direction:FlexDirection::Column,flex_shrink:0.,row_gap:px(6)}
        Children [
            @colour(Swatch::Background)
            --
            @row(Action::ToggleOutlines, Field::Outlines)
            --
            @info(Field::Outlines)
            --
            @row(Action::CycleGlow, Field::Glow)
            --
            @info(Field::Glow)
            --
            @label("") glow_hint ThemeTextColor(tokens::TEXT_DIM) Node {flex_shrink:0.}
            --
            @slider(SliderField::GlowMinimum)
            --
            @slider(SliderField::GlowMaximum)
            --
            @info(Field::GlowRange)
            --
            @button(Action::Reset(Field::GlowRange))
            --
            @colour(Swatch::Ink)
            --
            @slider(SliderField::Width(OutlineSlider::Thickness))
            --
            @info(Field::Width(OutlineSlider::Thickness))
            --
            StandardLimits
            Node {flex_direction:FlexDirection::Column,flex_shrink:0.,row_gap:px(6)}
            Children [
                @label("") caption ThemeTextColor(tokens::TEXT_DIM) Node {flex_shrink:0.}
                --
                @slider(SliderField::Width(OutlineSlider::Minimum))
                --
                @info(Field::Width(OutlineSlider::Minimum))
                --
                @slider(SliderField::Width(OutlineSlider::Maximum))
                --
                @info(Field::Width(OutlineSlider::Maximum))
            ]
            --
            @button(Action::ResetAppearance)
        ]
    }
}

fn page(category: Category) -> impl Scene {
    let active = Caption::ActiveGraphics;
    let page = Page {
        category,
        last_focus: None,
    };
    let display = (category == Category::Display).then(|| {
        bsn_list! {
            @row(Action::ToggleSync, Field::Sync)
            --
            @info(Field::Sync)
            --
            @row(Action::ToggleFullscreen, Field::Fullscreen)
            --
            @info(Field::Fullscreen)
            --
            @row(Action::CycleSize, Field::WindowSize)
            --
            @info(Field::WindowSize)
            --
            @row(Action::CycleGraphics, Field::Graphics)
            --
            @info(Field::Graphics)
            --
            @label("") active ThemeTextColor(tokens::TEXT_DIM)
            Node {flex_shrink:0.}
            --
            @button(Action::ResetDisplay)
        }
    });
    let camera = (category == Category::Camera).then(|| {
        bsn_list! {
            @rate(CameraSpeed::Orbit)
            --
            @rate(CameraSpeed::Zoom)
            --
            @rate(CameraSpeed::Wheel)
            --
            @rate(CameraSpeed::Drag)
            --
            @row(Action::ToggleInvertDrag, Field::InvertDrag)
            --
            @info(Field::InvertDrag)
            --
            @rate(CameraSpeed::Walk)
            --
            @rate(CameraSpeed::Shift)
            --
            @row(Action::ToggleFade, Field::Fade)
            --
            @info(Field::Fade)
            --
            @slider(SliderField::Distance(Distance::Hidden))
            --
            @slider(SliderField::Distance(Distance::Opaque))
            --
            @info(Field::Range)
            --
            Node {column_gap:px(8),flex_shrink:0.,flex_wrap:FlexWrap::Wrap}
            Children [
                @button(Action::Reset(Field::Range))
                --
                @button(Action::ResetCamera)
            ]
        }
    });
    let interface = (category == Category::Interface).then(|| bsn_list! { @interface_controls() });
    let playback = (category == Category::Playback).then(|| bsn_list! { @playback_controls() });
    let appearance =
        (category == Category::Appearance).then(|| bsn_list! { @appearance_controls() });
    let body = Body;
    bsn! {
        page ScrollbarGutter(px(14))
        Node {flex_grow:1.,min_height:px(0),flex_direction:FlexDirection::Column,padding:UiRect::right(px(14))}
        Children [
            #fields
            body ScrollPosition::default()
            Node {flex_grow:1.,min_height:px(0),flex_direction:FlexDirection::Column,
                padding:UiRect::all(px(4)),row_gap:px(6),overflow:Overflow::scroll_y()}
            Children [
                {display}
                --
                {camera}
                --
                {interface}
                --
                {playback}
                --
                {appearance}
            ]
            --
            @FeathersScrollbar { @target:#fields, @orientation:{ControlOrientation::Vertical}, @auto_hide:true }
            Scrollbar {min_thumb_length:24.}
            Node {position_type:PositionType::Absolute,right:px(0),top:px(0),bottom:px(0),width:px(10)}
        ]
    }
}

pub(super) fn open(commands: &mut Commands, focus: &mut InputFocus) -> Entity {
    let title = Caption::Title;
    let feedback = Caption::Feedback;
    let root = commands.spawn_scene(bsn! {
        TabGroup::modal()
        GlobalZIndex(10)
        Node {position_type:PositionType::Absolute,width:percent(100),height:percent(100),
            padding:UiRect::all(px(12)),align_items:AlignItems::Center,justify_content:JustifyContent::FlexEnd}
        BackgroundColor(Color::srgba(0.01,0.02,0.04,0.32))
        Children [
            @panel()
            Pickable::default()
            BackgroundColor(Color::srgba(0.08,0.1,0.14,0.98))
            Node {width:px(530),height:px(628),max_width:percent(100),max_height:percent(100),
                align_items:AlignItems::Stretch,padding:UiRect::all(px(16)),row_gap:px(8)}
            Children [
                @label("") title ThemeTextColor(tokens::TEXT_DIM)
                TextFont {font_size:FontSize::Px(21.)}
                Node {flex_shrink:0.}
                --
                Node {column_gap:px(6),row_gap:px(4),flex_wrap:FlexWrap::Wrap,flex_shrink:0.}
                Children [
                    @button(Action::Tab(Category::Display)) Node {flex_grow:1.}
                    --
                    @button(Action::Tab(Category::Camera)) Node {flex_grow:1.}
                    --
                    @button(Action::Tab(Category::Interface)) Node {flex_grow:1.}
                    --
                    @button(Action::Tab(Category::Playback)) Node {flex_grow:1.}
                    --
                    @button(Action::Tab(Category::Appearance)) Node {flex_grow:1.}
                ]
                --
                @page(Category::Display)
                --
                @page(Category::Camera)
                --
                @page(Category::Interface)
                --
                @page(Category::Playback)
                --
                @page(Category::Appearance)
                --
                @label("") feedback TextColor(Color::srgb_u8(255,207,126))
                Node {flex_shrink:0.}
                --
                Node {flex_shrink:0.,column_gap:px(8),row_gap:px(4),flex_wrap:FlexWrap::Wrap,justify_content:JustifyContent::FlexEnd}
                Children [
                    @button(Action::ResetAll)
                    --
                    @button(Action::Cancel)
                    --
                    @button(Action::Apply)
                ]
            ]
        ]
    }).id();
    // Descendants are available after the scene command has been applied.
    focus.clear();
    root
}

fn activate(
    event: On<Activate>,
    buttons: Query<&Action, Without<InteractionDisabled>>,
    mut actions: MessageWriter<Action>,
) {
    if let Ok(action) = buttons.get(event.entity) {
        actions.write(*action);
    }
}

fn adjust_slider(
    event: On<ValueChange<f32>>,
    sliders: Query<&SliderField>,
    mut actions: MessageWriter<Action>,
) {
    if let Ok(&field) = sliders.get(event.source) {
        actions.write(Action::Adjust(field, event.value));
    }
}

fn toggle(c: &Controls, on: bool) -> String {
    if on {
        c.msg_toggle_enabled()
    } else {
        c.msg_toggle_disabled()
    }
}

fn glow_label(c: &Controls, glow: SelectionGlow) -> String {
    match glow {
        SelectionGlow::Off => c.msg_toggle_disabled(),
        SelectionGlow::Cyan => c.msg_settings_glow_cyan(),
        SelectionGlow::Dark => c.msg_settings_glow_dark(),
    }
}

fn size_label([width, height]: [u32; 2]) -> String {
    format!("{width} × {height}")
}

fn profile_label(c: &Controls, profile: GraphicsProfile) -> String {
    match profile {
        GraphicsProfile::Auto => c.msg_settings_graphics_auto(),
        GraphicsProfile::Low => c.msg_settings_graphics_low(),
        GraphicsProfile::Medium => c.msg_settings_graphics_medium(),
        GraphicsProfile::High => c.msg_settings_graphics_high(),
        GraphicsProfile::Ultra => c.msg_settings_graphics_ultra(),
    }
}

fn active_profile(
    path: Option<bevy_voxel_anim::VoxelPath>,
    standard: bool,
    raster: Option<&bevy_voxel_anim::VoxelRasterReport>,
) -> Option<GraphicsProfile> {
    use bevy_voxel_anim::VoxelPath;
    if raster.is_some_and(bevy_voxel_anim::VoxelRasterReport::matches_request) {
        return Some(GraphicsProfile::Ultra);
    }
    // High can mix indirect geometry with a direct private fade, or draw only the fade.
    if standard {
        return Some(GraphicsProfile::High);
    }
    match path? {
        VoxelPath::VertexDirect => Some(GraphicsProfile::Low),
        _ => Some(GraphicsProfile::Medium),
    }
}

#[test]
fn completed_frames_distinguish_ultra_recovery_from_hardware_standard() {
    use crate::plugins::viewer::camera::raster_issue;
    use bevy_voxel_anim::{VoxelPath, VoxelRasterIssue, VoxelRasterReport};
    let mut report = VoxelRasterReport {
        camera: Entity::PLACEHOLDER,
        generation: 1,
        frame: 1,
        expected: 1,
        composed: 0,
        hidden: 0,
        partial: 0,
        billboards: 1,
        fallback: Some(VoxelPath::ComputeDirect),
        issue: Some(VoxelRasterIssue::Budget),
    };
    assert_eq!(raster_issue(true, Some(&report)), report.issue);
    assert_eq!(
        active_profile(report.fallback, false, Some(&report)),
        Some(GraphicsProfile::Medium)
    );
    report.issue = None;
    report.fallback = None;
    report.billboards = 0;
    assert_eq!(
        raster_issue(true, Some(&report)),
        Some(VoxelRasterIssue::Incomplete)
    );
    assert_eq!(active_profile(None, false, Some(&report)), None);
    report.composed = 1;
    assert_eq!(raster_issue(true, Some(&report)), None);
    assert_eq!(
        active_profile(None, false, Some(&report)),
        Some(GraphicsProfile::Ultra)
    );
    for path in [
        Some(VoxelPath::ComputeDirect),
        Some(VoxelPath::ComputeIndirect),
        None,
    ] {
        assert_eq!(
            active_profile(path, true, None),
            Some(GraphicsProfile::High)
        );
    }
}

fn pinned<T>(edit: &Edit<T>, initial: &Edit<T>) -> bool {
    matches!(edit, Edit::Set(_)) || (matches!(edit, Edit::Keep) && matches!(initial, Edit::Set(_)))
}

impl Draft {
    fn colour_default(&self, swatch: Swatch) -> (bool, String, bool) {
        let explicit = match swatch {
            Swatch::Background => pinned(&self.edits.background, &self.pinned.background),
            Swatch::Ink => pinned(&self.edits.ink, &self.pinned.ink),
        };
        (explicit, hex(swatch.rgb(self.defaults.appearance)), false)
    }

    fn field_default(
        &self,
        c: &Controls,
        field: Field,
        launch: ViewerOverrides,
    ) -> (bool, String, bool) {
        let d = self.defaults;
        let e = &self.edits;
        let p = &self.pinned;
        let flag = |edit, pin, default| (pinned(edit, pin), toggle(c, default), false);
        match field {
            Field::Colour(swatch) => self.colour_default(swatch),
            Field::Outlines => flag(&e.outlines, &p.outlines, d.appearance.enabled),
            Field::Glow => (
                pinned(&e.selection_glow, &p.selection_glow),
                glow_label(c, d.appearance.selection_glow),
                false,
            ),
            Field::Width(slider) => {
                let index = slider as usize;
                let unit = slider.unit();
                (
                    pinned(&e.widths[index], &p.widths[index]),
                    format!("{}{unit}", d.appearance.value(slider)),
                    false,
                )
            }
            Field::Fullscreen => (
                pinned(&e.fullscreen, &p.fullscreen),
                toggle(c, d.fullscreen),
                launch.window_size.is_some(),
            ),
            Field::WindowSize => (
                pinned(&e.window_size, &p.window_size),
                size_label(d.window_size),
                launch.window_size.is_some(),
            ),
            Field::Graphics => (
                pinned(&e.graphics, &p.graphics),
                profile_label(c, d.graphics),
                launch.graphics.is_some(),
            ),
            Field::Sync => (
                pinned(&e.vsync, &p.vsync),
                toggle(c, d.vsync),
                launch.vsync.is_some(),
            ),
            Field::Interface(slider) => {
                let index = slider as usize;
                let unit = if slider == InterfaceSlider::Opacity {
                    "%"
                } else {
                    " s"
                };
                (
                    pinned(&e.interface[index], &p.interface[index]),
                    format!("{}{unit}", d.feedback.value(slider)),
                    false,
                )
            }
            Field::Playback(slider) => {
                let index = slider as usize;
                let unit = slider.unit();
                (
                    pinned(&e.playback[index], &p.playback[index]),
                    format!("{}{unit}", d.playback.value(slider)),
                    false,
                )
            }
            Field::Looping => flag(&e.looping, &p.looping, d.playback.looping),
            Field::StartPaused => flag(&e.start_paused, &p.start_paused, d.playback.start_paused),
            Field::Statistics => flag(
                &e.show_statistics,
                &p.show_statistics,
                d.feedback.show_statistics,
            ),
            Field::Speed(speed) => {
                let index = speed as usize;
                let unit = if speed == CameraSpeed::Shift {
                    "×"
                } else {
                    "%"
                };
                (
                    pinned(&e.speeds[index], &p.speeds[index]),
                    format!("{}{unit}", d.movement.value(speed)),
                    false,
                )
            }
            Field::InvertDrag => flag(&e.invert_drag_y, &p.invert_drag_y, d.movement.invert_drag_y),
            Field::Fade => (
                pinned(&e.near_camera_fade, &p.near_camera_fade),
                toggle(c, d.near_camera_fade),
                launch.near_camera_fade.is_some(),
            ),
            Field::Range => range_default(
                pinned(&e.fade_range, &p.fade_range),
                d.fade_range.distances(),
                "",
            ),
            Field::GlowRange => range_default(
                pinned(&e.glow_range, &p.glow_range),
                d.appearance.glow_range.radii(),
                " px",
            ),
        }
    }

    fn info(&self, c: &Controls, field: Field, launch: ViewerOverrides) -> String {
        let (explicit, default, forced) = self.field_default(c, field, launch);
        let source = if explicit {
            c.msg_settings_pinned()
        } else {
            c.msg_settings_inherited()
        };
        let mut parts = vec![source, c.msg_settings_default(&default)];
        if forced {
            parts.push(c.msg_settings_launch());
        }
        parts.join("  ·  ")
    }

    fn button_text(&self, c: &Controls, action: Action) -> String {
        let values = self.values();
        match action {
            Action::Tab(Category::Display) => c.msg_display_heading(),
            Action::Tab(Category::Camera) => c.msg_camera_heading(),
            Action::Tab(Category::Interface) => c.msg_settings_interface(),
            Action::Tab(Category::Playback) => c.msg_settings_playback(),
            Action::ResetPlayback => c.msg_settings_reset_playback(),
            Action::ToggleLooping => format!(
                "{}  ·  {}",
                c.msg_settings_looping(),
                toggle(c, values.playback.looping)
            ),
            Action::ToggleStartPaused => format!(
                "{}  ·  {}",
                c.msg_settings_start_paused(),
                toggle(c, values.playback.start_paused)
            ),
            Action::Tab(Category::Appearance) => c.msg_settings_appearance(),
            Action::ToggleOutlines => format!(
                "{}  ·  {}",
                c.msg_settings_outlines(),
                toggle(c, values.appearance.enabled)
            ),
            Action::CycleGlow => format!(
                "{}  ·  {}",
                c.msg_settings_selection_glow(),
                glow_label(c, values.appearance.selection_glow)
            ),
            Action::ResetAppearance => c.msg_settings_reset_appearance(),
            Action::ToggleStatistics => format!(
                "{}  ·  {}",
                c.msg_settings_statistics(),
                toggle(c, values.feedback.show_statistics)
            ),
            Action::ResetInterface => c.msg_settings_reset_interface(),
            Action::ToggleFullscreen => format!(
                "{}  ·  {}",
                c.msg_window_fullscreen(),
                toggle(c, values.fullscreen)
            ),
            Action::CycleSize => format!(
                "{}  ·  {}",
                c.msg_settings_window_size(),
                size_label(values.window_size)
            ),
            Action::CycleGraphics => format!(
                "{}  ·  {}",
                c.msg_settings_graphics(),
                profile_label(c, values.graphics)
            ),
            Action::ResetDisplay => c.msg_settings_reset_display(),
            Action::ToggleSync => {
                format!("{}  ·  {}", c.msg_display_vsync(), toggle(c, values.vsync))
            }
            Action::ToggleInvertDrag => format!(
                "{}  ·  {}",
                c.msg_settings_invert_drag(),
                toggle(c, values.movement.invert_drag_y)
            ),
            Action::ToggleFade => format!(
                "{}  ·  {}",
                c.msg_settings_fade(),
                toggle(c, values.near_camera_fade)
            ),
            Action::Reset(Field::Range) => c.msg_settings_reset_range(),
            Action::Reset(Field::GlowRange) => c.msg_settings_reset_glow_range(),
            Action::Reset(_) => c.msg_settings_reset(),
            Action::ResetAll => c.msg_settings_reset_all(),
            Action::ResetCamera => c.msg_settings_reset_camera(),
            Action::Apply if self.problem == Some(Problem::Write) => c.msg_settings_retry(),
            Action::Apply => c.msg_settings_apply(),
            Action::Cancel => c.msg_shortcut_label(c.msg_settings_cancel(), "Esc"),
            Action::Adjust(..) => String::new(),
        }
    }

    fn feedback(&self, c: &Controls) -> String {
        match self.problem {
            Some(Problem::Blocked) => c.msg_settings_blocked(),
            Some(Problem::Disabled) => c.msg_settings_disabled(),
            Some(Problem::Changed) => c.msg_settings_changed(),
            Some(Problem::Invalid) => c.msg_settings_invalid(),
            Some(Problem::Write) => c.msg_settings_write_failed(),
            None => String::new(),
        }
    }
}

fn reset_target(c: &Controls, field: Field) -> String {
    match field {
        Field::Colour(Swatch::Background) => c.msg_settings_background(),
        Field::Colour(Swatch::Ink) => c.msg_settings_ink(),
        Field::Outlines => c.msg_settings_outlines(),
        Field::Glow => c.msg_settings_selection_glow(),
        Field::Width(slider) => slider_name(c, SliderField::Width(slider)),
        Field::Fullscreen => c.msg_window_fullscreen(),
        Field::WindowSize => c.msg_settings_window_size(),
        Field::Graphics => c.msg_settings_graphics(),
        Field::Sync => c.msg_display_vsync(),
        Field::Interface(slider) => slider_name(c, SliderField::Interface(slider)),
        Field::Statistics => c.msg_settings_statistics(),
        Field::Playback(slider) => slider_name(c, SliderField::Playback(slider)),
        Field::Looping => c.msg_settings_looping(),
        Field::StartPaused => c.msg_settings_start_paused(),
        Field::Fade => c.msg_settings_fade(),
        Field::Speed(speed) => slider_name(c, SliderField::Speed(speed)),
        Field::InvertDrag => c.msg_settings_invert_drag(),
        Field::Range | Field::GlowRange => String::new(),
    }
}

fn range_default(pinned: bool, [start, end]: [f32; 2], unit: &str) -> (bool, String, bool) {
    (pinned, format!("{start}–{end}{unit}"), false)
}

fn slider_name(c: &Controls, which: SliderField) -> String {
    match which {
        SliderField::Channel(swatch, i) => {
            let channel = match i {
                0 => c.msg_settings_red(),
                1 => c.msg_settings_green(),
                _ => c.msg_settings_blue(),
            };
            format!("{} · {channel}", reset_target(c, Field::Colour(swatch)))
        }
        SliderField::Width(OutlineSlider::Thickness) => c.msg_settings_thickness(),
        SliderField::Width(OutlineSlider::Minimum) => c.msg_settings_minimum_width(),
        SliderField::Width(OutlineSlider::Maximum) => c.msg_settings_maximum_width(),
        SliderField::Interface(InterfaceSlider::Opacity) => c.msg_settings_panel_opacity(),
        SliderField::Interface(InterfaceSlider::Help) => c.msg_settings_help_seconds(),
        SliderField::Interface(InterfaceSlider::Notice) => c.msg_settings_notice_seconds(),
        SliderField::Playback(PlaybackSlider::Speed) => c.msg_settings_playback_speed(),
        SliderField::Playback(PlaybackSlider::Transition) => c.msg_settings_transition_seconds(),
        SliderField::Distance(Distance::Hidden) => c.msg_settings_hidden(),
        SliderField::GlowMinimum => c.msg_settings_glow_minimum(),
        SliderField::GlowMaximum => c.msg_settings_glow_maximum(),
        SliderField::Distance(Distance::Opaque) => c.msg_settings_opaque(),
        SliderField::Speed(CameraSpeed::Orbit) => c.msg_settings_orbit_speed(),
        SliderField::Speed(CameraSpeed::Zoom) => c.msg_settings_zoom_speed(),
        SliderField::Speed(CameraSpeed::Wheel) => c.msg_settings_wheel_speed(),
        SliderField::Speed(CameraSpeed::Drag) => c.msg_settings_drag_speed(),
        SliderField::Speed(CameraSpeed::Walk) => c.msg_settings_walk_speed(),
        SliderField::Speed(CameraSpeed::Shift) => c.msg_settings_shift_speed(),
    }
}

type LimitsFilter = (With<StandardLimits>, Without<Page>);

#[derive(SystemParam)]
struct Widgets<'w, 's> {
    limits: Query<'w, 's, (&'static mut Node, &'static mut Visibility), LimitsFilter>,
    swatches: Query<'w, 's, (&'static Swatch, &'static mut BackgroundColor)>,
    pages: Query<'w, 's, (&'static Page, &'static mut Node, &'static mut Visibility)>,
    tabs: Query<'w, 's, (&'static Action, &'static mut ButtonVariant)>,
    labels: Query<'w, 's, (&'static Caption, &'static mut Text)>,
    buttons: Query<
        'w,
        's,
        (
            Entity,
            &'static Action,
            Has<InteractionDisabled>,
            &'static mut AccessibilityNode,
        ),
    >,
    sliders: Query<
        'w,
        's,
        (
            Entity,
            &'static SliderField,
            &'static SliderValue,
            &'static mut AccessibilityNode,
        ),
        Without<Action>,
    >,
}

fn show_appearance(widgets: &mut Widgets, active: Option<GraphicsProfile>, appearance: Appearance) {
    let standard = matches!(active, Some(GraphicsProfile::High | GraphicsProfile::Ultra));
    for (mut node, mut visibility) in &mut widgets.limits {
        node.display = if standard {
            Display::Flex
        } else {
            Display::None
        };
        visibility.set_if_neq(if standard {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (swatch, mut colour) in &mut widgets.swatches {
        let [r, g, b] = swatch.rgb(appearance);
        colour.set_if_neq(BackgroundColor(Color::srgb_u8(r, g, b)));
    }
}

fn select_page(widgets: &mut Widgets, category: Category, focus: &mut InputFocus) {
    for (page, mut node, mut visibility) in &mut widgets.pages {
        let selected = page.category == category;
        let show = if selected {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != show {
            node.display = show;
            if selected && let Some(previous) = page.last_focus {
                focus.set(previous, FocusCause::Auto);
            }
        }
        visibility.set_if_neq(if selected {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (action, mut variant) in &mut widgets.tabs {
        if let Action::Tab(tab) = action {
            variant.set_if_neq(ButtonVariant::selected(*tab == category));
        }
    }
}

fn refresh(
    mut commands: Commands,
    (draft, c, launch, session): (
        Res<Draft>,
        Res<Controls>,
        Res<ViewerOverrides>,
        Res<ViewerPreferences>,
    ),
    mut focus: ResMut<InputFocus>,
    status: Option<Res<VoxelRenderStatus>>,
    camera: Single<Entity, With<ViewerCamera>>,
    mut widgets: Widgets,
    mut last_profile: Local<Option<GraphicsProfile>>,
) {
    let active = status.as_deref().and_then(|status| {
        active_profile(
            status.view(*camera)?.active(),
            status.standard(*camera),
            status.raster(*camera),
        )
    });
    if !draft.is_changed() && !c.is_changed() && *last_profile == active {
        return;
    }
    *last_profile = active;
    let values = draft.values();
    show_appearance(&mut widgets, active, values.appearance);
    select_page(&mut widgets, draft.category, &mut focus);
    for (caption, mut label) in &mut widgets.labels {
        let text = match *caption {
            Caption::Title => c.msg_settings_title(),
            Caption::Standard => c.msg_settings_standard_widths(),
            Caption::GlowHint => c.msg_settings_glow_hint(),
            Caption::Colour(swatch) => format!(
                "{}  ·  {}",
                reset_target(&c, Field::Colour(swatch)),
                hex(swatch.rgb(values.appearance))
            ),
            Caption::ActiveGraphics => {
                let name =
                    active.map_or_else(|| c.msg_settings_graphics_wait(), |p| profile_label(&c, p));
                format!(
                    "{}  ·  {}     {}  ·  {name}     {}  ·  {}\n{}",
                    c.msg_settings_graphics_requested(),
                    profile_label(&c, session.graphics),
                    c.msg_settings_graphics_active(),
                    c.msg_settings_graphics_saved(),
                    profile_label(&c, draft.original.graphics),
                    c.msg_settings_graphics_restart()
                )
            }
            Caption::Button(action) => draft.button_text(&c, action),
            Caption::Info(field) => draft.info(&c, field, *launch),
            Caption::Feedback => draft.feedback(&c),
            Caption::PlaybackHint => c.msg_settings_playback_hint(),
            Caption::Sample(InterfaceSlider::Help) => c.msg_settings_help_sample(),
            Caption::Sample(_) => c.msg_settings_notice_sample(),
            Caption::Slider(which) => slider_name(&c, which),
        };
        label.set_if_neq(Text::new(text));
    }
    for (entity, &action, disabled, mut node) in &mut widgets.buttons {
        if draft.is_added() && action == Action::ToggleSync {
            focus.set(entity, FocusCause::Auto);
        }
        let disable = action == Action::Apply && !draft.can_apply();
        if disable != disabled {
            if disable {
                commands.entity(entity).insert(InteractionDisabled);
            } else {
                commands.entity(entity).remove::<InteractionDisabled>();
            }
        }
        let mut name = draft.button_text(&c, action);
        if let Action::Reset(field) = action {
            name.push(' ');
            name.push_str(&reset_target(&c, field));
        }
        node.set_label(name);
    }
    let [hidden, opaque] = values.fade_range.distances();
    let [far, near] = values.appearance.glow_range.radii();
    for (entity, &which, value, mut node) in &mut widgets.sliders {
        node.set_label(slider_name(&c, which));
        let next = SliderValue(match which {
            SliderField::Width(slider) => values.appearance.value(slider),
            SliderField::Channel(swatch, index) => f32::from(swatch.rgb(values.appearance)[index]),
            SliderField::Distance(Distance::Hidden) => hidden,
            SliderField::GlowMinimum => far,
            SliderField::GlowMaximum => near,
            SliderField::Distance(Distance::Opaque) => opaque,
            SliderField::Speed(speed) => values.movement.value(speed),
            SliderField::Interface(slider) => values.feedback.value(slider),
            SliderField::Playback(slider) => values.playback.value(slider),
        });
        if *value != next {
            commands.entity(entity).insert(next);
        }
    }
}

type Focusable = Or<(With<Action>, With<SliderField>)>;

fn scroll(
    draft: Res<Draft>,
    wheel: Res<AccumulatedMouseScroll>,
    focus: Res<InputFocus>,
    mut pages: Query<&mut Page>,
    mut viewports: Query<
        (
            Entity,
            &ChildOf,
            &ComputedNode,
            &UiGlobalTransform,
            &mut ScrollPosition,
        ),
        With<Body>,
    >,
    controls: Query<(&ComputedNode, &UiGlobalTransform), Focusable>,
    parents: Query<&ChildOf>,
) {
    let Some((body, parent, node, transform, mut position)) =
        viewports.iter_mut().find(|(_, parent, ..)| {
            pages
                .get(parent.parent())
                .is_ok_and(|page| page.category == draft.category)
        })
    else {
        return;
    };
    let scale = node.inverse_scale_factor();
    let max = ((node.content_size().y - node.size().y) * scale).max(0.);
    let step = if wheel.unit == MouseScrollUnit::Line {
        36.
    } else {
        1.
    };
    let mut y = (position.y - wheel.delta.y * step).clamp(0., max);
    if focus.is_changed()
        && let Some(id) = focus.get()
        && parents.iter_ancestors(id).any(|e| e == body)
        && let Ok((child, t)) = controls.get(id)
    {
        if let Ok(mut page) = pages.get_mut(parent.parent()) {
            page.last_focus = Some(id);
        }
        y = scroll_to_reveal_row(
            node,
            child,
            t.affine().translation.y - transform.affine().translation.y,
        );
    }
    position
        .reborrow()
        .map_unchanged(|p| &mut p.y)
        .set_if_neq(y);
}
