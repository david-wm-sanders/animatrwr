//! Only completed user actions enter this queue. Never infer intent from
//! resource changes, which also happen during startup and capture.
use super::{
    Edit, SaveError, SettingsEdits, SettingsSource, ViewerLanguage, ViewerPreferences,
    ViewerSettings,
};
use crate::plugins::viewer::AnimationViewer;
use bevy::{prelude::*, window::ExitSystems};
use bevy_voxel_anim::VoxelRenderSettings;
use std::time::Duration;

pub(crate) fn register(app: &mut App) {
    app.add_message::<Remember>()
        .add_message::<SaveFailure>()
        .init_resource::<Pending>()
        .add_systems(Startup, restore.run_if(resource_exists::<ViewerSettings>))
        // WindowPlugin emits AppExit in Last. This also sees confirmed quits
        // from the viewer's input and button systems earlier in the frame.
        .add_systems(
            Last,
            flush
                .after(ExitSystems)
                .run_if(resource_exists::<ViewerSettings>),
        );
}

fn restore(
    settings: Res<ViewerSettings>,
    mut viewer: ResMut<AnimationViewer>,
    mut render: ResMut<VoxelRenderSettings>,
) {
    viewer.show_sticks = settings.saved.inspection.show_skeleton;
    render.bone_colors = settings.saved.inspection.bone_colours;
}

#[derive(Message, Clone, Copy)]
pub(crate) enum Remember {
    BoneColours(bool),
    Skeleton(bool),
    Language(Option<ViewerLanguage>),
}

#[derive(Message, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SaveFailure {
    Blocked,
    Changed,
    Write,
}

#[derive(Resource, Default)]
pub(crate) struct Pending {
    bone_colours: Edit<bool>,
    show_skeleton: Edit<bool>,
    language: Edit<Option<ViewerLanguage>>,
    deadline: Option<Duration>,
}

impl Pending {
    fn empty(&self) -> bool {
        self.bone_colours == Edit::Keep
            && self.show_skeleton == Edit::Keep
            && self.language == Edit::Keep
    }

    /// Apply can absorb the pending choices. An automatic flush always passes
    /// an empty draft, even if the settings dialog is open during shutdown.
    pub(crate) fn save(
        &mut self,
        settings: &mut ViewerSettings,
        tabs: SettingsEdits,
    ) -> Result<bool, SaveError> {
        self.deadline = None;
        let written = settings.apply(SettingsEdits {
            bone_colours: self.bone_colours,
            show_skeleton: self.show_skeleton,
            language: self.language,
            ..tabs
        })?;
        *self = Self::default();
        Ok(written)
    }
}

fn flush(
    time: Res<Time<Real>>,
    mut changes: MessageReader<Remember>,
    mut exits: MessageReader<AppExit>,
    mut pending: ResMut<Pending>,
    mut settings: ResMut<ViewerSettings>,
    mut session: ResMut<ViewerPreferences>,
    mut failures: MessageWriter<SaveFailure>,
) {
    let exiting = exits.read().any(AppExit::is_success);
    for &change in changes.read() {
        let toggle = |value, saved| {
            if value == saved {
                Edit::Keep
            } else {
                Edit::Set(value)
            }
        };
        match change {
            Remember::BoneColours(value) => {
                session.inspection.bone_colours = value;
                pending.bone_colours = toggle(value, settings.saved.inspection.bone_colours);
            }
            Remember::Skeleton(value) => {
                session.inspection.show_skeleton = value;
                pending.show_skeleton = toggle(value, settings.saved.inspection.show_skeleton);
            }
            Remember::Language(choice) => {
                session.language = choice;
                // Choosing System explicitly pins "system" even when the
                // detected language already matches the displayed locale.
                pending.language = Edit::Set(choice);
            }
        }
        pending.deadline = Some(time.elapsed() + Duration::from_secs(1));
    }
    if matches!(settings.source, SettingsSource::Disabled)
        || pending.empty()
        || (!exiting && pending.deadline.is_none_or(|due| time.elapsed() < due))
    {
        return;
    }
    if let Err(error) = pending.save(&mut settings, SettingsEdits::default()) {
        // Leave edits queued for a fresh action, explicit Apply or exit.
        warn!("Could not save viewer choices: {error}");
        failures.write(match error {
            SaveError::Changed(_) => SaveFailure::Changed,
            SaveError::Blocked => SaveFailure::Blocked,
            _ => SaveFailure::Write,
        });
    }
}
