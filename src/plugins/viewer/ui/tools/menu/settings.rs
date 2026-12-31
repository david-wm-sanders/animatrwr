//! Settings keep a draft, the live preview and the saved document separate.
#[cfg(test)]
mod tests;
mod widgets;

use super::{Controls, Dialog};
use crate::plugins::viewer::{
    ViewerSet,
    camera::ViewerCamera,
    i18n,
    input::WindowedSize,
    settings::autosave::Pending,
    settings::{
        Appearance, CameraSpeed, Edit, Feedback, GlowRange, GraphicsProfile, InterfaceSlider,
        MAX_OPAQUE, OutlineSlider, Playback, PlaybackSlider, SaveError, SelectionGlow,
        SettingsEdits, SettingsSource, ViewerOverrides, ViewerPreferences, ViewerSettings, hex,
    },
    ui::tools::popup::SettingsSaved,
};
use bevy::{
    ecs::system::SystemParam,
    input_focus::{FocusCause, InputFocus},
    prelude::*,
    window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode, WindowPosition},
};
use bevy_voxel_anim::{
    VoxelCameraFade, VoxelCameraFadeRange, VoxelOutlineSettings, VoxelRenderStatus,
    components::AnimationPlayer,
};

pub(super) fn register(app: &mut App) {
    app.init_resource::<ViewerOverrides>()
        .add_message::<Action>()
        .add_systems(
            Update,
            update
                .after(ViewerSet::Shortcuts)
                .before(i18n::publish_language)
                .run_if(resource_exists::<ViewerSettings>),
        );
    widgets::register(app);
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Category {
    Display,
    Camera,
    Interface,
    Playback,
    Appearance,
}

#[derive(Clone, Copy, PartialEq, Eq, Component)]
enum Swatch {
    Background,
    Ink,
}

impl Swatch {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "RGB controls use integer steps and a clamped byte range"
    )]
    fn adjust(self, current: Appearance, channel: usize, value: f32, edits: &mut SettingsEdits) {
        if value.is_finite() {
            let mut rgb = self.rgb(current);
            rgb[channel] = value.round().clamp(0., 255.) as u8;
            match self {
                Self::Background => edits.background = Edit::Set(Some(rgb)),
                Self::Ink => edits.ink = Edit::Set(rgb),
            }
        }
    }

    fn rgb(self, appearance: Appearance) -> [u8; 3] {
        match self {
            Self::Background => {
                let [r, g, b, _] = appearance.clear().to_srgba().to_u8_array();
                [r, g, b]
            }
            Self::Ink => appearance.ink,
        }
    }
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Field {
    Sync,
    Fullscreen,
    WindowSize,
    Graphics,
    Speed(CameraSpeed),
    InvertDrag,
    Fade,
    Range,
    Interface(InterfaceSlider),
    Statistics,
    Playback(PlaybackSlider),
    Looping,
    StartPaused,
    Outlines,
    Glow,
    GlowRange,
    Colour(Swatch),
    Width(OutlineSlider),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Distance {
    Hidden,
    Opaque,
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum SliderField {
    GlowMinimum,
    GlowMaximum,
    Channel(Swatch, usize),
    Width(OutlineSlider),
    Distance(Distance),
    Speed(CameraSpeed),
    Interface(InterfaceSlider),
    Playback(PlaybackSlider),
}

#[derive(Message, Component, Clone, Copy, PartialEq)]
enum Action {
    Tab(Category),
    ToggleFullscreen,
    CycleSize,
    CycleGraphics,
    ResetDisplay,
    ToggleSync,
    ToggleInvertDrag,
    ToggleFade,
    ToggleStatistics,
    ToggleLooping,
    ToggleStartPaused,
    ToggleOutlines,
    CycleGlow,
    Adjust(SliderField, f32),
    Reset(Field),
    ResetCamera,
    ResetInterface,
    ResetPlayback,
    ResetAppearance,
    ResetAll,
    Apply,
    Cancel,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Problem {
    Disabled,
    Blocked,
    Changed,
    Invalid,
    Write,
}

struct Snapshot {
    clear: Color,
    outlines: VoxelOutlineSettings,
    glow: SelectionGlow,
    glow_range: GlowRange,
    feedback: Feedback,
    window_mode: WindowMode,
    size: UVec2,
    position: WindowPosition,
    focus: Option<Entity>,
    mode: PresentMode,
    enabled: bool,
    range: Option<VoxelCameraFadeRange>,
}

#[derive(Resource)]
struct Draft {
    category: Category,
    root: Entity,
    before: Snapshot,
    edits: SettingsEdits,
    original: ViewerPreferences,
    defaults: ViewerPreferences,
    pinned: SettingsEdits,
    problem: Option<Problem>,
}

impl Draft {
    fn values(&self) -> ViewerPreferences {
        let saved = self.original;
        let defaults = self.defaults;
        let mut feedback = saved.feedback;
        for slider in InterfaceSlider::ALL {
            *feedback.field(slider) = resolve(
                self.edits.interface[slider as usize],
                saved.feedback.value(slider),
                defaults.feedback.value(slider),
            );
        }
        feedback.show_statistics = resolve(
            self.edits.show_statistics,
            saved.feedback.show_statistics,
            defaults.feedback.show_statistics,
        );
        let mut movement = saved.movement;
        for speed in CameraSpeed::ALL {
            *movement.field(speed) = resolve(
                self.edits.speeds[speed as usize],
                saved.movement.value(speed),
                defaults.movement.value(speed),
            );
        }
        movement.invert_drag_y = resolve(
            self.edits.invert_drag_y,
            saved.movement.invert_drag_y,
            defaults.movement.invert_drag_y,
        );
        ViewerPreferences {
            appearance: self.appearance(),
            playback: self.playback(),
            movement,
            feedback,
            fullscreen: resolve(self.edits.fullscreen, saved.fullscreen, defaults.fullscreen),
            window_size: resolve(
                self.edits.window_size,
                saved.window_size,
                defaults.window_size,
            ),
            graphics: resolve(self.edits.graphics, saved.graphics, defaults.graphics),
            vsync: resolve(self.edits.vsync, saved.vsync, defaults.vsync),
            near_camera_fade: resolve(
                self.edits.near_camera_fade,
                saved.near_camera_fade,
                defaults.near_camera_fade,
            ),
            fade_range: resolve(self.edits.fade_range, saved.fade_range, defaults.fade_range),
            ..saved
        }
    }

    fn playback(&self) -> Playback {
        let saved = self.original.playback;
        let defaults = self.defaults.playback;
        let mut result = Playback {
            looping: resolve(self.edits.looping, saved.looping, defaults.looping),
            start_paused: resolve(
                self.edits.start_paused,
                saved.start_paused,
                defaults.start_paused,
            ),
            ..saved
        };
        for slider in PlaybackSlider::ALL {
            *result.field(slider) = resolve(
                self.edits.playback[slider as usize],
                saved.value(slider),
                defaults.value(slider),
            );
        }
        result
    }

    fn appearance(&self) -> Appearance {
        let saved = self.original.appearance;
        let defaults = self.defaults.appearance;
        let mut result = Appearance {
            background: resolve(self.edits.background, saved.background, defaults.background),
            ink: resolve(self.edits.ink, saved.ink, defaults.ink),
            enabled: resolve(self.edits.outlines, saved.enabled, defaults.enabled),
            selection_glow: resolve(
                self.edits.selection_glow,
                saved.selection_glow,
                defaults.selection_glow,
            ),
            glow_range: resolve(self.edits.glow_range, saved.glow_range, defaults.glow_range),
            ..saved
        };
        for slider in OutlineSlider::ALL {
            *result.field(slider) = resolve(
                self.edits.widths[slider as usize],
                saved.value(slider),
                defaults.value(slider),
            );
        }
        result
    }

    fn can_apply(&self) -> bool {
        matches!(self.problem, None | Some(Problem::Write))
    }

    fn edit(&mut self, action: Action) {
        let current = self.values();
        let edits = &mut self.edits;
        match action {
            Action::Tab(tab) => self.category = tab,
            Action::ToggleFullscreen => edits.fullscreen = Edit::Set(!current.fullscreen),
            Action::CycleSize => {
                // Hand-edited resolutions remain selectable alongside the presets.
                let sizes = [
                    [800, 600],
                    [1280, 720],
                    [1600, 900],
                    [1920, 1080],
                    [2560, 1440],
                    [3840, 2160],
                ];
                let custom = (!sizes.contains(&self.original.window_size))
                    .then_some(self.original.window_size);
                let mut options = sizes.into_iter().chain(custom);
                options.find(|size| *size == current.window_size);
                edits.window_size = Edit::Set(options.next().unwrap_or(sizes[0]));
            }
            Action::CycleGraphics => {
                use GraphicsProfile::{Auto, High, Low, Medium, Ultra};
                edits.graphics = Edit::Set(match current.graphics {
                    Auto => Low,
                    Low => Medium,
                    Medium => High,
                    High => Ultra,
                    Ultra => Auto,
                });
            }
            Action::ToggleSync => edits.vsync = Edit::Set(!current.vsync),
            Action::ToggleLooping => edits.looping = Edit::Set(!current.playback.looping),
            Action::ToggleStartPaused => {
                edits.start_paused = Edit::Set(!current.playback.start_paused);
            }
            Action::Adjust(SliderField::Playback(slider), value) => {
                adjust_rate(&mut edits.playback[slider as usize], value, slider.limits());
            }
            Action::ToggleOutlines => edits.outlines = Edit::Set(!current.appearance.enabled),
            Action::CycleGlow => {
                edits.selection_glow = Edit::Set(current.appearance.selection_glow.next());
            }
            Action::Adjust(
                which @ (SliderField::GlowMinimum | SliderField::GlowMaximum),
                value,
            ) => {
                if let Some(range) = adjust_glow(current.appearance.glow_range, which, value) {
                    edits.glow_range = Edit::Set(range);
                }
            }
            Action::Adjust(SliderField::Channel(swatch, channel), value) => {
                swatch.adjust(current.appearance, channel, value, edits);
            }
            Action::Adjust(SliderField::Width(slider), value) => {
                if value.is_finite() {
                    edits.widths[slider as usize] = Edit::Set(slider.snap(value));
                }
            }
            Action::ToggleFade => edits.near_camera_fade = Edit::Set(!current.near_camera_fade),
            Action::ToggleStatistics => {
                edits.show_statistics = Edit::Set(!current.feedback.show_statistics);
            }
            Action::ToggleInvertDrag => {
                edits.invert_drag_y = Edit::Set(!current.movement.invert_drag_y);
            }
            Action::Adjust(SliderField::Speed(speed), value) => {
                adjust_rate(&mut edits.speeds[speed as usize], value, speed.limits());
            }
            Action::Adjust(SliderField::Interface(slider), value) => {
                adjust_rate(
                    &mut edits.interface[slider as usize],
                    value,
                    slider.limits(),
                );
            }
            Action::Adjust(SliderField::Distance(which), value) => {
                if let Some(range) = adjust(current.fade_range, which, value) {
                    edits.fade_range = Edit::Set(range);
                }
            }
            Action::Reset(field) => reset_field(edits, field),
            Action::ResetPlayback => edits.reset_playback(),
            Action::ResetDisplay => edits.reset_display(),
            Action::ResetCamera => edits.reset_camera(),
            Action::ResetInterface => edits.reset_interface(),
            Action::ResetAppearance => edits.reset_appearance(),
            Action::ResetAll => *edits = SettingsEdits::reset_tabs(),
            Action::Apply | Action::Cancel => {}
        }
    }
}

fn reset_field(edits: &mut SettingsEdits, field: Field) {
    match field {
        Field::Sync => edits.vsync = Edit::Reset,
        Field::Playback(slider) => edits.playback[slider as usize] = Edit::Reset,
        Field::Looping => edits.looping = Edit::Reset,
        Field::StartPaused => edits.start_paused = Edit::Reset,
        Field::Fullscreen => edits.fullscreen = Edit::Reset,
        Field::WindowSize => edits.window_size = Edit::Reset,
        Field::Graphics => edits.graphics = Edit::Reset,
        Field::Speed(speed) => edits.speeds[speed as usize] = Edit::Reset,
        Field::InvertDrag => edits.invert_drag_y = Edit::Reset,
        Field::Fade => edits.near_camera_fade = Edit::Reset,
        Field::Range => edits.fade_range = Edit::Reset,
        Field::Interface(slider) => {
            edits.interface[slider as usize] = Edit::Reset;
        }
        Field::Statistics => edits.show_statistics = Edit::Reset,
        Field::Colour(Swatch::Background) => edits.background = Edit::Reset,
        Field::Colour(Swatch::Ink) => edits.ink = Edit::Reset,
        Field::Outlines => edits.outlines = Edit::Reset,
        Field::Glow => edits.selection_glow = Edit::Reset,
        Field::GlowRange => edits.glow_range = Edit::Reset,
        Field::Width(slider) => edits.widths[slider as usize] = Edit::Reset,
    }
}

fn pinned<T>(edit: &Edit<T>, initial: &Edit<T>) -> bool {
    matches!(edit, Edit::Set(_)) || (matches!(edit, Edit::Keep) && matches!(initial, Edit::Set(_)))
}

fn resolve<T>(edit: Edit<T>, saved: T, default: T) -> T {
    match edit {
        Edit::Keep => saved,
        Edit::Set(value) => value,
        Edit::Reset => default,
    }
}

fn adjust_rate(edit: &mut Edit<f32>, value: f32, (min, max): (f32, f32)) {
    if value.is_finite() {
        *edit = Edit::Set(value.clamp(min, max));
    }
}

fn adjust_glow(range: GlowRange, which: SliderField, value: f32) -> Option<GlowRange> {
    if !value.is_finite() {
        return None;
    }
    let [far, near] = range.radii();
    let value = (value * 2.).round() * 0.5;
    match which {
        SliderField::GlowMinimum => GlowRange::new(value.clamp(GlowRange::MIN, near), near),
        SliderField::GlowMaximum => GlowRange::new(far, value.clamp(far, GlowRange::MAX)),
        _ => None,
    }
}

fn adjust(
    range: VoxelCameraFadeRange,
    which: Distance,
    value: f32,
) -> Option<VoxelCameraFadeRange> {
    if !value.is_finite() {
        return None;
    }
    let [lo, hi] = range.distances();
    // Hand-written ranges may be narrower than one slider step.
    match which {
        Distance::Hidden => VoxelCameraFadeRange::new(value.clamp(0., (hi - 0.5).max(0.)), hi),
        Distance::Opaque => {
            VoxelCameraFadeRange::new(lo, value.clamp((lo + 0.5).min(MAX_OPAQUE), MAX_OPAQUE))
        }
    }
}

type CameraState = (
    Entity,
    Has<VoxelCameraFade>,
    Option<&'static VoxelCameraFadeRange>,
);

#[derive(SystemParam)]
struct Live<'w, 's> {
    players: Query<'w, 's, &'static mut AnimationPlayer>,
    clear: ResMut<'w, ClearColor>,
    outlines: ResMut<'w, VoxelOutlineSettings>,
    glow: ResMut<'w, SelectionGlow>,
    glow_range: ResMut<'w, GlowRange>,
    last_size: ResMut<'w, WindowedSize>,
    window: Single<'w, 's, &'static mut Window, With<PrimaryWindow>>,
    camera: Single<'w, 's, CameraState, With<ViewerCamera>>,
    focus: ResMut<'w, InputFocus>,
    pending: ResMut<'w, Pending>,
    feedback: ResMut<'w, Feedback>,
    launch: Res<'w, ViewerOverrides>,
}

impl Live<'_, '_> {
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            clear: self.clear.0,
            outlines: *self.outlines,
            glow: *self.glow,
            glow_range: *self.glow_range,
            feedback: *self.feedback,
            window_mode: self.window.mode,
            position: self.window.position,
            size: self.window.physical_size(),
            focus: self.focus.get(),
            mode: self.window.present_mode,
            enabled: self.camera.1,
            range: self.camera.2.copied(),
        }
    }

    fn camera(&self, commands: &mut Commands, enabled: bool, range: Option<VoxelCameraFadeRange>) {
        let mut camera = commands.entity(self.camera.0);
        if enabled {
            camera.insert(VoxelCameraFade);
        } else {
            camera.remove::<VoxelCameraFade>();
        }
        if let Some(range) = range {
            camera.insert(range);
        } else {
            camera.remove::<VoxelCameraFadeRange>();
        }
    }

    fn preview(&mut self, commands: &mut Commands, draft: &Draft, action: Action) {
        let values = draft.values();
        self.feedback.set_if_neq(values.feedback);
        if matches!(
            action,
            Action::ResetAll
                | Action::ResetAppearance
                | Action::ToggleOutlines
                | Action::CycleGlow
                | Action::Adjust(
                    SliderField::Channel(..)
                        | SliderField::Width(_)
                        | SliderField::GlowMinimum
                        | SliderField::GlowMaximum,
                    _
                )
                | Action::Reset(
                    Field::Colour(_)
                        | Field::Outlines
                        | Field::Glow
                        | Field::GlowRange
                        | Field::Width(_)
                )
        ) {
            self.clear.0 = values.appearance.clear();
            self.outlines.set_if_neq(values.appearance.outlines());
            self.glow.set_if_neq(values.appearance.selection_glow);
            self.glow_range.set_if_neq(values.appearance.glow_range);
        }
        if self.launch.window_size.is_none() {
            let mode_changed = matches!(
                action,
                Action::ToggleFullscreen
                    | Action::Reset(Field::Fullscreen)
                    | Action::ResetDisplay
                    | Action::ResetAll
            );
            let size_changed =
                matches!(action, Action::CycleSize | Action::Reset(Field::WindowSize));
            if mode_changed {
                self.window.mode = if values.fullscreen {
                    WindowMode::BorderlessFullscreen(MonitorSelection::Current)
                } else {
                    WindowMode::Windowed
                };
            }
            if (mode_changed || size_changed) && self.window.mode == WindowMode::Windowed {
                let [width, height] = values.window_size;
                self.window
                    .resolution
                    .set_physical_resolution(width, height);
            }
        }
        if self.launch.vsync.is_none()
            && matches!(
                action,
                Action::ToggleSync
                    | Action::Reset(Field::Sync)
                    | Action::ResetDisplay
                    | Action::ResetAll
            )
        {
            self.window.present_mode = if values.vsync {
                PresentMode::Fifo
            } else {
                PresentMode::AutoNoVsync
            };
        }
        if matches!(
            action,
            Action::ToggleFade
                | Action::Adjust(SliderField::Distance(_), _)
                | Action::Reset(Field::Fade | Field::Range)
                | Action::ResetCamera
                | Action::ResetAll
        ) {
            let enabled = self.launch.resolve_session(values).near_camera_fade;
            let fixed = pinned(&draft.edits.fade_range, &draft.pinned.fade_range);
            self.camera(
                commands,
                enabled,
                (enabled && fixed).then_some(values.fade_range),
            );
        }
    }

    fn cancel(&mut self, commands: &mut Commands, before: &Snapshot) {
        self.feedback.set_if_neq(before.feedback);
        self.clear.0 = before.clear;
        self.outlines.set_if_neq(before.outlines);
        self.glow.set_if_neq(before.glow);
        self.glow_range.set_if_neq(before.glow_range);
        self.window.mode = before.window_mode;
        self.window.position = before.position;
        self.window
            .resolution
            .set_physical_resolution(before.size.x, before.size.y);
        self.window.present_mode = before.mode;
        self.camera(commands, before.enabled, before.range);
    }
}

fn update(
    mut commands: Commands,
    mut dialog: ResMut<Dialog>,
    draft: Option<ResMut<Draft>>,
    (mut settings, mut session): (ResMut<ViewerSettings>, ResMut<ViewerPreferences>),
    mut live: Live,
    mut actions: MessageReader<Action>,
    mut saved: MessageWriter<SettingsSaved>,
) {
    let Some(mut draft) = draft else {
        actions.clear();
        if *dialog == Dialog::Settings {
            let before = live.snapshot();
            let root = widgets::open(&mut commands, &mut live.focus);
            let problem = match settings.source {
                SettingsSource::Disabled => Some(Problem::Disabled),
                SettingsSource::Blocked(_) => Some(Problem::Blocked),
                SettingsSource::File { .. } => None,
            };
            commands.insert_resource(Draft {
                category: Category::Display,
                root,
                before,
                edits: default(),
                original: settings.saved,
                defaults: settings.defaults,
                pinned: settings.pinned(),
                problem,
            });
        }
        return;
    };
    // Dismissal via Enhanced Input wins over widget messages on the same frame.
    let mut cancel = *dialog != Dialog::Settings;
    let mut apply = false;
    for &action in actions.read() {
        match action {
            Action::Cancel => cancel = true,
            Action::Apply => apply = true,
            _ if !cancel => {
                draft.edit(action);
                live.preview(&mut commands, &draft, action);
            }
            _ => {}
        }
    }
    if cancel {
        live.cancel(&mut commands, &draft.before);
    } else if apply && draft.can_apply() {
        match live.pending.save(&mut settings, draft.edits) {
            Ok(written) => {
                if written {
                    saved.write(SettingsSaved);
                }
                // Previewing speed could advance a one-shot past its end before Cancel.
                // Apply only changes its rate, leaving playhead and paused state intact.
                let speed = settings.saved.playback.speed_percent;
                if speed.to_bits() != session.playback.speed_percent.to_bits() {
                    for mut player in &mut live.players {
                        player.speed = speed / 100.;
                    }
                }
                // Graphics changes only take effect when the renderer is created.
                let (graphics, language) = (session.graphics, session.language);
                *session = live.launch.resolve_session(settings.saved);
                session.graphics = graphics;
                session.language = language;
                if live.launch.window_size.is_none() && draft.edits.window_size != Edit::Keep {
                    live.last_size.0 = Some(UVec2::from_array(session.window_size));
                }
            }
            Err(error) => {
                warn!("{error}");
                draft.problem = Some(match error {
                    SaveError::Disabled => Problem::Disabled,
                    SaveError::Blocked => Problem::Blocked,
                    SaveError::Changed(_) => Problem::Changed,
                    SaveError::Invalid(_) => Problem::Invalid,
                    SaveError::Write { .. } => Problem::Write,
                });
                return;
            }
        }
    } else {
        return;
    }
    commands.entity(draft.root).despawn();
    commands.remove_resource::<Draft>();
    *dialog = Dialog::Closed;
    live.focus.clear();
    if let Some(previous) = draft
        .before
        .focus
        .filter(|&e| commands.get_entity(e).is_ok())
    {
        live.focus.set(previous, FocusCause::Auto);
    }
}
