//! Resolve the initial request once, before any user-driven selection changes.
use super::DemoCharacter;
use crate::plugins::playback::{PoseError, pose_time};
use bevy::prelude::*;
use bevy_rwr_assets::VoxelAnimationAsset;
use bevy_voxel_anim::{
    VoxelAnimSet, VoxelSpawnSet,
    components::{AnimationPlayer, AnimationSet},
};
use rwr_catalog::{
    SelectionError, clip_key,
    integration::{CatalogAssets, CatalogLoading, DiscoveredRwrFiles, ModelError},
};

/// Optional initial selection for the interactive viewer. Consumed when the
/// external catalogue is published or the embedded demo becomes permanent.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct ViewerStartup {
    /// Model stem or exact XML path relative to the package's models folder.
    pub model: Option<String>,
    /// Clip name or numeric alias.
    pub animation: Option<String>,
    /// Non-negative playback seconds, before the authored speed multiplier.
    pub time: f32,
    /// Keep the first pose until the user resumes playback.
    pub paused: bool,
}

#[derive(Debug, thiserror::Error)]
pub(super) enum StartupError<'a> {
    #[error(transparent)]
    Selection(#[from] SelectionError),
    #[error("Cannot start with model '{name}': {reason}")]
    Rejected {
        name: String,
        reason: &'a ModelError,
    },
    #[error("Cannot start animation '{name}': {source}")]
    Pose { name: String, source: PoseError },
}

pub(super) fn model_index<'a>(
    name: &str,
    files: &DiscoveredRwrFiles,
    assets: &CatalogAssets,
    loading: &'a CatalogLoading,
) -> Result<usize, StartupError<'a>> {
    let path = assets.model_path(files.model_path(name)?);
    if let Some(&index) = loading.model_paths.get(&path) {
        return Ok(index);
    }
    if let Some(rejected) = loading
        .rejection_details
        .iter()
        .find(|r| r.path.as_ref() == Some(&path))
    {
        return Err(StartupError::Rejected {
            name: name.into(),
            reason: &rejected.error,
        });
    }
    Err(SelectionError::ModelNotFound(name.into()).into())
}

pub(super) fn fail(commands: &mut Commands, error: impl std::fmt::Display) {
    error!("Cannot open viewer selection: {error}");
    commands.remove_resource::<ViewerStartup>();
    commands.write_message(AppExit::error());
}

impl ViewerStartup {
    pub(super) fn playback(
        &self,
        library: &VoxelAnimationAsset,
        preferred: impl FnOnce() -> String,
    ) -> Result<AnimationPlayer, StartupError<'static>> {
        let name = match &self.animation {
            Some(name) => clip_key(&library.name_to_index, name)?,
            None => preferred(),
        };
        let clip = library
            .name_to_index
            .get(&name)
            .and_then(|&i| library.clips.get(i))
            .ok_or_else(|| SelectionError::ClipNotFound(name.clone()))?;
        let time = pose_time(clip, self.time).map_err(|source| StartupError::Pose {
            name: name.clone(),
            source,
        })?;
        Ok(AnimationPlayer {
            clip_name: name,
            time,
            playing: false,
            speed: 1.,
        })
    }

    pub(super) fn finish(&self, commands: &mut Commands, entity: Entity) {
        if !self.paused {
            commands.entity(entity).insert(ResumeAfterPose);
        }
        commands.remove_resource::<ViewerStartup>();
    }
}

// The animator advances before sampling. Hold the requested timestamp for
// exactly one evaluation so the loading frame's delta never skips the pose.
#[derive(Component)]
struct ResumeAfterPose;

pub(super) fn register(app: &mut App) {
    app.add_systems(
        Update,
        (
            apply_embedded_startup
                .after(VoxelSpawnSet::Prepare)
                .before(VoxelAnimSet::Animate)
                .run_if(resource_exists::<ViewerStartup>),
            resume
                .after(VoxelAnimSet::Animate)
                .before(VoxelAnimSet::UploadMaterials),
        ),
    );
}

fn apply_embedded_startup(
    mut commands: Commands,
    loading: Res<CatalogLoading>,
    startup: Res<ViewerStartup>,
    animations: Res<Assets<VoxelAnimationAsset>>,
    mut demo: Query<(Entity, &AnimationSet, &mut AnimationPlayer), With<DemoCharacter>>,
) {
    if !loading.finished {
        return;
    }
    let Ok((entity, set, mut player)) = demo.single_mut() else {
        return;
    };
    if let Some(name) = &startup.model
        && !name.eq_ignore_ascii_case("soldier_agent_female_xmas")
    {
        return fail(&mut commands, SelectionError::ModelNotFound(name.clone()));
    }
    let Some(library) = animations.get(&set.0) else {
        return;
    };
    match startup.playback(library, || player.clip_name.clone()) {
        Ok(playback) => {
            // The demo can already have the viewer's speed when discovery finishes.
            *player = AnimationPlayer {
                speed: player.speed,
                ..playback
            };
            startup.finish(&mut commands, entity);
        }
        Err(error) => fail(&mut commands, error),
    }
}

fn resume(
    mut commands: Commands,
    animations: Res<Assets<VoxelAnimationAsset>>,
    mut ready: Query<(Entity, &AnimationSet, &mut AnimationPlayer), With<ResumeAfterPose>>,
) {
    for (entity, set, mut player) in &mut ready {
        commands.entity(entity).remove::<ResumeAfterPose>();
        if let Some(library) = animations.get(&set.0)
            && let Some(&index) = library.name_to_index.get(&player.clip_name)
        {
            player.playing = player
                .finished_clip_restart_time(&library.clips[index])
                .is_none();
        }
    }
}
