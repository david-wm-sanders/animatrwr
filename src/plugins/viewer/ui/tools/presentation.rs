use super::icons::Icon;
use crate::plugins::viewer::{
    AnimationViewer, ViewerMode,
    i18n::Controls,
    input::{Availability, Control, Unavailable},
};
use bevy::prelude::*;
use bevy_rwr_assets::VoxelAnimationAsset;
use bevy_voxel_anim::{
    RotationMethod, RotationSettings, VoxelRenderSettings,
    components::{AnimationPlayer, AnimationSet},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Playback {
    Play,
    Pause,
    Replay,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Display {
    Colours(bool),
    Rotation(RotationSettings),
    Playback(Playback),
    Photo,
    Command(Control, bool, bool),
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Presentation<'w, 's> {
    viewer: Res<'w, AnimationViewer>,
    mode: Res<'w, ViewerMode>,
    loop_mode: Res<'w, bevy_voxel_anim::LoopMode>,
    window: Option<Single<'w, 's, &'static Window, With<bevy::window::PrimaryWindow>>>,
    pointer: Query<'w, 's, &'static crate::plugins::viewer::camera::PointerLock>,
    availability: Availability<'w, 's>,
    settings: Res<'w, VoxelRenderSettings>,
    rotation: Res<'w, RotationSettings>,
    players: Query<'w, 's, (&'static AnimationPlayer, &'static AnimationSet)>,
    clips: Res<'w, Assets<VoxelAnimationAsset>>,
}

impl Presentation<'_, '_> {
    pub fn state(&self, id: Control, pressed: bool) -> ToolState {
        let display = match id {
            Control::Colours => Display::Colours(self.settings.bone_colors),
            Control::Rotation => Display::Rotation(*self.rotation),
            Control::Play => Display::Playback(self.playback()),
            Control::Photo => Display::Photo,
            _ => Display::Command(
                id,
                *self.mode == ViewerMode::StressTest,
                match id {
                    Control::Skeleton => self.viewer.show_sticks,
                    Control::BindPose => self.settings.bypass_skinning,
                    Control::Loop => self.loop_mode.0,
                    Control::Sync => self
                        .window
                        .as_ref()
                        .is_some_and(|w| w.present_mode != bevy::window::PresentMode::AutoNoVsync),
                    Control::Fullscreen => self
                        .window
                        .as_ref()
                        .is_some_and(|w| w.mode != bevy::window::WindowMode::Windowed),
                    Control::Capture => self.pointer.iter().any(|lock| lock.active),
                    Control::Grid => *self.mode == ViewerMode::StressTest,
                    _ => false,
                },
            ),
        };
        ToolState {
            display,
            pressed,
            disabled: self.availability.reason(id),
        }
    }

    fn playback(&self) -> Playback {
        let Some((player, set)) = self.players.iter().next() else {
            return Playback::Play;
        };
        if player.playing {
            return Playback::Pause;
        }
        let finished = self
            .clips
            .get(&set.0)
            .and_then(|asset| {
                asset
                    .name_to_index
                    .get(&player.clip_name)
                    .and_then(|&index| asset.clips.get(index))
            })
            .is_some_and(|clip| player.finished_clip_restart_time(clip).is_some());
        if finished {
            Playback::Replay
        } else {
            Playback::Play
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ToolState {
    display: Display,
    pub disabled: Option<Unavailable>,
    pressed: bool,
}

impl ToolState {
    pub fn icon(self) -> Icon {
        match self.display {
            Display::Colours(_) => Icon::Bone,
            Display::Rotation(_) => Icon::Rotation,
            Display::Playback(Playback::Play) => Icon::Play,
            Display::Playback(Playback::Pause) => Icon::Pause,
            Display::Playback(Playback::Replay) => Icon::Replay,
            Display::Photo => Icon::Camera,
            Display::Command(id, grid, _) => icon(id, grid),
        }
    }

    pub fn selected(self) -> bool {
        matches!(
            self.display,
            Display::Command(_, _, true) | Display::Colours(true)
        )
    }

    pub fn labels(self, c: &Controls) -> (String, String) {
        let (action, state) = match self.display {
            Display::Colours(bones) => (
                c.msg_display_toggle_colours(),
                if bones {
                    c.msg_display_bone_colours()
                } else {
                    c.msg_display_model_colours()
                },
            ),
            Display::Rotation(settings) => (c.msg_rotation_cycle(), rotation_label(c, settings)),
            Display::Playback(playback) => (
                c.msg_playback_toggle(),
                match playback {
                    Playback::Pause => c.msg_playback_pause(),
                    Playback::Play => c.msg_playback_play(),
                    Playback::Replay => c.msg_playback_replay(),
                },
            ),
            Display::Photo => (c.msg_photo_save(), c.msg_photo_ready()),
            Display::Command(id, grid, enabled) => (
                title(id, grid, c),
                match id {
                    Control::Left
                    | Control::Right
                    | Control::Up
                    | Control::Down
                    | Control::Forward
                    | Control::Backward
                    | Control::Fast => c.msg_button_tap_or_hold(),
                    Control::Skeleton
                    | Control::BindPose
                    | Control::Loop
                    | Control::Sync
                    | Control::Fullscreen
                    | Control::Capture => {
                        if enabled {
                            c.msg_toggle_enabled()
                        } else {
                            c.msg_toggle_disabled()
                        }
                    }
                    Control::Language => c.msg_language_choice_hint(),
                    _ => id.shortcut(),
                },
            ),
        };
        let state = match self.disabled {
            Some(Unavailable::NoAlternatives) => c.msg_model_no_alternatives(),
            Some(Unavailable::Loading) => c.msg_button_character_loading(),
            Some(Unavailable::SingleOnly) => c.msg_button_single_view_only(),
            Some(Unavailable::Busy) => c.msg_photo_saving(),
            None if self.pressed => c.msg_button_pressed(),
            None => state,
        };
        (action, state)
    }
}

pub(super) fn rotation_label(c: &Controls, settings: RotationSettings) -> String {
    match settings.method {
        RotationMethod::ShortestArc => c.msg_rotation_shortest_arc(),
        RotationMethod::CorrectedSlerp => c.msg_rotation_corrected_slerp(),
        RotationMethod::LocalTransport => {
            let (low, high) = settings.range.degrees();
            c.msg_rotation_local_transport(low.to_string(), high.to_string())
        }
    }
}

pub(super) fn icon(id: Control, grid: bool) -> Icon {
    match id {
        Control::Photo => Icon::Camera,
        Control::Opacity => Icon::Opacity,
        Control::Settings => Icon::Settings,
        Control::Play => Icon::Pause,
        Control::Colours => Icon::Bone,
        Control::Rotation => Icon::Rotation,
        Control::Back => Icon::Back,
        Control::Step => Icon::Step,
        Control::Previous => Icon::Prev,
        Control::Next => Icon::Next,
        Control::Grid if grid => Icon::Single,
        Control::Grid => Icon::Grid,
        Control::Forward if !grid => Icon::ZoomIn,
        Control::Backward if !grid => Icon::ZoomOut,
        Control::Up if grid => Icon::Down,
        Control::Down if grid => Icon::Up,
        Control::Up | Control::Top => Icon::Up,
        Control::Forward => Icon::Forward,
        Control::Down => Icon::Down,
        Control::Backward => Icon::Backward,
        Control::Faster => Icon::Plus,
        Control::Slower => Icon::Minus,
        Control::Front => Icon::Single,
        Control::Skeleton => Icon::Skeleton,
        Control::BindPose => Icon::Bind,
        Control::Loop => Icon::Loop,
        Control::Sync => Icon::Sync,
        Control::Capture => Icon::Capture,
        Control::PrevModel => Icon::PrevModel,
        Control::NextModel => Icon::NextModel,
        Control::Left => Icon::Left,
        Control::Side | Control::Right => Icon::Right,
        Control::Language => Icon::Language,
        Control::Help => Icon::Help,
        Control::Search => Icon::Search,
        Control::Hud | Control::Diagnostics => Icon::Hud,
        Control::Fullscreen => Icon::Fullscreen,
        Control::Fast => Icon::Fast,
    }
}

pub(super) fn title(id: Control, grid: bool, c: &Controls) -> String {
    match id {
        Control::Search if grid => c.msg_search_open_clip_picker(),
        Control::Grid if grid => c.msg_view_exit_grid(),
        Control::Left if grid => c.msg_camera_strafe_left(),
        Control::Right if grid => c.msg_camera_strafe_right(),
        Control::Up if grid => c.msg_camera_move_down(),
        Control::Down if grid => c.msg_camera_move_up(),
        Control::Forward if grid => c.msg_camera_move_forward(),
        Control::Backward if grid => c.msg_camera_move_backward(),
        Control::Search => c.msg_search_open_picker(),
        Control::Grid => c.msg_view_enter_grid(),
        Control::Left => c.msg_camera_orbit_left(),
        Control::Right => c.msg_camera_orbit_right(),
        Control::Up => c.msg_camera_orbit_up(),
        Control::Down => c.msg_camera_orbit_down(),
        Control::Forward => c.msg_camera_zoom_in(),
        Control::Backward => c.msg_camera_zoom_out(),
        Control::Fullscreen => c.msg_window_fullscreen(),
        Control::Colours => c.msg_display_toggle_colours(),
        Control::Rotation => c.msg_rotation_cycle(),
        Control::Diagnostics => c.msg_display_visibility_cycle(),
        Control::Play => c.msg_playback_toggle_help(),
        Control::Previous => c.msg_playback_previous_clip(),
        Control::Next => c.msg_playback_next_clip(),
        Control::Photo => c.msg_photo_save(),
        Control::Opacity => c.msg_opacity_title(),
        Control::Settings => c.msg_settings_title(),
        Control::Help => c.msg_help_keyboard_shortcuts(),
        Control::Hud => c.msg_view_toggle_controls(),
        Control::Skeleton => c.msg_display_show_skeleton(),
        Control::BindPose => c.msg_display_bypass_skinning(),
        Control::Sync => c.msg_display_vsync(),
        Control::Loop => c.msg_playback_loop_one_shots(),
        Control::Back => c.msg_playback_step_back(),
        Control::Step => c.msg_playback_step_forward(),
        Control::PrevModel => c.msg_model_previous(),
        Control::NextModel => c.msg_model_next(),
        Control::Capture => c.msg_camera_capture_pointer(),
        Control::Fast if !grid => c.msg_camera_boost_orbit_zoom(),
        Control::Fast => c.msg_camera_move_faster(),
        Control::Faster => c.msg_camera_increase_speed(),
        Control::Slower => c.msg_camera_decrease_speed(),
        Control::Language => c.msg_language_picker(),
        Control::Front | Control::Top | Control::Side => c.msg_camera_snap_views(),
    }
}
