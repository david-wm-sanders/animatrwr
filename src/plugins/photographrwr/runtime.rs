use super::capture::{self, CaptureStage, PhotoDraws};
use super::catalogue::{self, Catalogue};
use super::sampling::Frames;
use super::sticks;
use super::{
    PendingSelection, Selection, SelectionLoader, Subject,
    shutdown::{Preparation, PreparationError},
};
use bevy::render::storage::ShaderBuffer;
use bevy::{app::ScheduleRunnerPlugin, prelude::*};
use bevy_rwr_assets::{VoxelAnimationAsset, VoxelModelAsset};
use bevy_voxel_anim::{
    BoneBounds, VoxelAnimSet, VoxelCount, VoxelDraws,
    components::{AnimationPlayer, SkeletonData, VoxelSpawnFailed},
    spawn_voxel_character_with_playback,
};
use std::{path::PathBuf, time::Duration};

/// Playback sampling requested for an export.
#[derive(Debug, PartialEq)]
pub enum Sampling {
    /// Single pose at the given playback time in seconds.
    Pose(f32),
    /// Complete sequence, using authored keyframes when no rate is given.
    Sequence {
        /// Frames per second of playback.
        fps: Option<f32>,
    },
}

/// Geometry visible in a headless photograph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SkeletonMode {
    /// Voxel model alone.
    #[default]
    Disabled,
    /// Draw the complete skeleton over the character.
    Overlay,
    /// Only the skeleton contributes to the image.
    Only,
}

/// Validated export settings, independent of the command-line parser.
#[derive(Resource, Debug)]
pub struct PhotoRequest {
    /// Apply a steady default selection glow at every sampled pose.
    pub glow: bool,
    /// Whether to photograph the model, skeleton or both.
    pub skeleton: SkeletonMode,
    /// Draw spheres at all particles when the skeleton is visible.
    pub joint_markers: bool,
    /// Model stem, or None for the whole catalogue.
    pub model: Option<String>,
    /// Clip name or numeric alias.
    pub animation: String,
    /// Pose or sequence timing.
    pub sampling: Sampling,
    /// PNG file or export directory.
    pub output: PathBuf,
    /// Allow replacing existing files.
    pub overwrite: bool,
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Horizontal orbit in degrees.
    pub yaw: f32,
    /// Vertical orbit in degrees.
    pub pitch: f32,
    /// Camera roll in degrees.
    pub roll: f32,
    /// Magnification relative to fitted framing.
    pub zoom: f32,
    /// Vertical field of view in degrees.
    pub fov: f32,
    /// Explicit camera distance in world units.
    pub distance: Option<f32>,
    /// Explicit world-space orbit centre.
    pub target: Option<[f32; 3]>,
    /// Automatic fit margin per side in percent.
    pub padding: f32,
}

/// Main-world preparation is complete. GPU extraction and capture follow separately.
#[derive(Resource)]
pub enum PreparedPhoto {
    /// Paused character with full-detail geometry for both layers.
    Character(Entity),
    /// Shared animation validated, with model paths retained in the selection.
    Catalogue,
}

#[derive(Resource)]
pub(super) struct PreparingCharacter(pub Entity);

/// Installs the complete windowless application, including Bevy's renderer.
/// Register the RWR source and insert a [`PhotoRequest`] before running.
pub struct PhotographrwrPlugin;

impl Plugin for PhotographrwrPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Preparation>();
        crate::plugins::windowless::install(
            app,
            ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(1.0 / 60.0)),
        );
        app.add_systems(Startup, start_loading)
            .add_systems(
                Update,
                (
                    wait_for_assets
                        .before(VoxelAnimSet::Spawn)
                        .run_if(resource_exists::<PendingSelection>),
                    catalogue::load_next
                        .after(wait_for_assets)
                        .run_if(not(resource_exists::<PreparingCharacter>))
                        .run_if(not(resource_exists::<PreparedPhoto>))
                        .before(VoxelAnimSet::Spawn)
                        .run_if(resource_exists::<Catalogue>),
                ),
            )
            .add_systems(
                PostUpdate,
                (
                    check_character
                        .after(TransformSystems::Propagate)
                        .run_if(resource_exists::<PreparingCharacter>),
                    sticks::prepare
                        .after(check_character)
                        .run_if(resource_exists::<PhotoDraws>),
                    catalogue::finish_model
                        .after(sticks::prepare)
                        .run_if(resource_exists::<Catalogue>),
                    finish_preparation
                        .run_if(not(resource_exists::<Catalogue>))
                        .after(sticks::prepare)
                        .run_if(resource_exists::<Preparation>),
                ),
            );
        capture::register(app);
        capture::supervise(app);
    }
}

#[expect(
    clippy::print_stdout,
    reason = "The CLI reports the selected package, progress and saved images"
)]
fn start_loading(
    device: Res<bevy::render::renderer::RenderDevice>,
    request: Res<PhotoRequest>,
    rotation: Res<bevy_voxel_anim::RotationSettings>,
    (renderer, raster): (
        Res<bevy_voxel_anim::VoxelRenderPreferences>,
        Option<Res<bevy_voxel_anim::VoxelRasterBudget>>,
    ),
    loader: SelectionLoader,
    mut commands: Commands,
    mut preparation: ResMut<Preparation>,
) {
    let limit = device.limits().max_texture_dimension_2d;
    if request.width.max(request.height) > limit {
        preparation.fail(format!(
            "Requested image {} x {} exceeds the GPU limit of {limit} pixels per side",
            request.width, request.height
        ));
        return;
    }

    println!("Photographrwr rotation={}", *rotation);
    if request.skeleton == SkeletonMode::Only {
        println!("Photographrwr voxel_path=n/a");
    } else if raster.is_some() {
        println!("Photographrwr requested_voxel_path=compute-raster outline=Standard");
    } else if renderer.compacts_voxels()
        && renderer.fallback() == bevy_voxel_anim::VoxelFallback::Allow
    {
        println!("Photographrwr graphics=auto preferred=high");
    } else if renderer.compacts_voxels() {
        println!("Photographrwr requested_voxel_path=compute-direct outline=Standard");
    } else {
        println!("Photographrwr requested_voxel_path={}", renderer.path());
    }
    preparation.advance("loading model and animation XML");
    if let Some(package) = loader.assets.package.as_deref() {
        println!("Photographrwr {package} clip={}", request.animation);
    }
    if preparation.stopped() {
        return;
    }
    match loader.request(request.model.as_deref(), &request.animation) {
        Ok(pending) => commands.insert_resource(pending),
        Err(error) => preparation.fail(error),
    }
}

fn wait_for_assets(
    request: Res<PhotoRequest>,
    pending: Res<PendingSelection>,
    mut loader: SelectionLoader,
    mut commands: Commands,
    mut preparation: ResMut<Preparation>,
) {
    if preparation.stopped() {
        return;
    }
    let result = match loader.ready(&pending) {
        Ok(false) => return,
        Ok(true) => loader.resolve(pending.clone()),
        Err(error) => Err(error),
    };
    commands.remove_resource::<PendingSelection>();
    match result {
        Ok(selection) => {
            if matches!(selection.subject, Subject::Model(_)) {
                preparation.advance("preparing the skeleton and billboard draw");
            }
            if preparation.stopped() {
                return;
            }
            let Some(animation) = loader.assets.animations.get(&selection.animations) else {
                return preparation.fail("Missing animation while planning samples");
            };
            let clip = &animation.clips[animation.name_to_index[&selection.clip]];
            let frames = match Frames::new(clip, &request) {
                Ok(frames) => frames,
                Err(error) => return preparation.fail(error),
            };
            if let Subject::Catalogue(paths) = &selection.subject {
                let batch = match Catalogue::new(paths, &request, clip.keyframes[0].positions.len())
                {
                    Ok(batch) => batch,
                    Err(error) => return preparation.fail(error),
                };
                commands.insert_resource(batch);
            } else {
                prepare_subject(&mut commands, &selection, frames.times[0]);
            }
            commands.insert_resource(frames);
            commands.insert_resource(selection);
        }
        Err(error) => preparation.fail(error),
    }
}

pub(super) fn prepare_subject(commands: &mut Commands, selection: &Selection, time: f32) {
    let Subject::Model(model) = &selection.subject else {
        commands.insert_resource(PreparedPhoto::Catalogue);
        return;
    };
    let entity = spawn_voxel_character_with_playback(
        commands,
        model.clone(),
        selection.animations.clone(),
        Transform::IDENTITY,
        AnimationPlayer {
            clip_name: selection.clip.clone(),
            time,
            playing: false,
            speed: 1.0,
        },
    );
    commands.insert_resource(PreparingCharacter(entity));
}

#[derive(bevy::ecs::system::SystemParam)]
struct CharacterAssets<'w, 's> {
    rotation: Res<'w, bevy_voxel_anim::RotationSettings>,
    frames: Res<'w, Frames>,
    selection: Res<'w, Selection>,
    models: Res<'w, Assets<VoxelModelAsset>>,
    animations: Res<'w, Assets<VoxelAnimationAsset>>,
    request: Res<'w, PhotoRequest>,
    bounds: Query<'w, 's, (&'static BoneBounds, &'static GlobalTransform)>,
    characters: Query<
        'w,
        's,
        (
            &'static SkeletonData,
            &'static VoxelCount,
            &'static Children,
        ),
    >,
    failures: Query<'w, 's, &'static VoxelSpawnFailed>,
    draws: VoxelDraws<'w, 's>,
    buffers: Res<'w, Assets<ShaderBuffer>>,
}

impl CharacterAssets<'_, '_> {
    fn prepared_draws(&self, entity: Entity) -> Result<Option<PhotoDraws>, PreparationError> {
        if let Ok(failure) = self.failures.get(entity) {
            return Err(failure.reason.clone().into());
        }
        let Ok((skeleton, &VoxelCount(count), children)) = self.characters.get(entity) else {
            return Ok(None);
        };
        if skeleton.particle_positions.is_empty() {
            return Err("Selected clip produced no pose".into());
        }
        // Validate render-only assets on the spawn frame, before extraction.
        let snapshot = self.draws.snapshot(children)?;
        let points = snapshot.points();
        if count == 0 || snapshot.point_count() != count || !self.buffers.contains(points) {
            return Err("Missing or inconsistent billboard geometry or point buffer".into());
        }
        let (bounds, world) = self
            .bounds
            .get(entity)
            .map_err(|_| "Missing character voxel bounds or world transform")?;
        let framing = super::camera::Framing::from(&*self.request);
        let (width, bias) = snapshot.billboard_extent()?;
        let mut poses = framing.start_model()?;
        let mut include_pose = |pose: &SkeletonData| -> Result<(), PreparationError> {
            let corners = bounds.world_corners(&pose.skin_matrices, world)?;
            poses.include(&corners, width, bias)?;
            if self.request.skeleton != SkeletonMode::Disabled {
                let radius = if self.request.joint_markers {
                    sticks::JOINT_RADIUS
                } else {
                    sticks::RADIUS
                };
                poses.include_joints(&pose.particle_positions, world, radius)?;
            }
            Ok(())
        };
        include_pose(skeleton)?;
        if self.frames.times.len() > 1 {
            let Subject::Model(handle) = &self.selection.subject else {
                return Err("Expected a selected model".into());
            };
            let model = self
                .models
                .get(handle)
                .ok_or("Missing model during framing")?;
            let animation = self
                .animations
                .get(&self.selection.animations)
                .ok_or("Missing animation during framing")?;
            let clip = &animation.clips[animation.name_to_index[&self.selection.clip]];
            let mut sampler = bevy_voxel_anim::PoseSampler::new(*self.rotation);
            let mut sample = skeleton.clone();
            for &time in &self.frames.times[1..] {
                sampler.sample_paused_pose(&mut sample, model, clip, time);
                include_pose(&sample)?;
            }
        }
        let (transform, projection) = poses.finish()?;
        Ok(Some(PhotoDraws {
            point_count: count,
            glow: self
                .request
                .glow
                .then(bevy_voxel_anim::VoxelSelectionGlow::default),
            frozen: None,
            transform,
            projection: Projection::Perspective(projection),
            size: UVec2::new(self.request.width, self.request.height),
            msaa: Msaa::Sample4,
            billboard: snapshot.entity(),
            points,
        }))
    }
}

fn check_character(
    preparing: Res<PreparingCharacter>,
    assets: CharacterAssets,
    mut commands: Commands,
    mut preparation: ResMut<Preparation>,
) {
    if preparation.stopped() {
        return;
    }
    match assets.prepared_draws(preparing.0) {
        Ok(None) => return,
        Ok(Some(draws)) => {
            if assets.request.skeleton != SkeletonMode::Only {
                commands
                    .entity(draws.billboard)
                    .insert(capture::CAPTURE_LAYER);
            }
            commands.insert_resource(draws);
            commands.insert_resource(PreparedPhoto::Character(preparing.0));
        }
        Err(error) => preparation.fail(error),
    }
    if !preparation.stopped() {
        commands.remove_resource::<PreparingCharacter>();
    }
}

pub(super) fn save_capture(
    request: &PhotoRequest,
    path: &std::path::Path,
    captured: Option<ResMut<super::CapturedPhoto>>,
) -> std::io::Result<()> {
    let mut photo = captured.ok_or_else(|| std::io::Error::other("Missing screenshot"))?;
    let pixels = photo
        .0
        .data
        .as_deref_mut()
        .ok_or_else(|| std::io::Error::other("Missing screenshot pixels"))?;
    super::output::save(
        path,
        request.overwrite,
        request.width,
        request.height,
        pixels,
    )
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct CaptureCompletion<'w, 's> {
    pub package: Option<Res<'w, rwr_catalog::integration::ActivePackage>>,
    pub preparation: ResMut<'w, Preparation>,
    pub commands: Commands<'w, 's>,
    pub request: Res<'w, PhotoRequest>,
    pub prepared: Option<Res<'w, PreparedPhoto>>,
    pub captured: Option<ResMut<'w, super::CapturedPhoto>>,
    pub exit: MessageWriter<'w, AppExit>,
}

#[expect(
    clippy::print_stdout,
    reason = "The CLI reports the selected package, progress and saved images"
)]
fn finish_preparation(
    mut frames: Option<ResMut<Frames>>,
    mut players: Query<&mut AnimationPlayer>,
    selection: Option<Res<Selection>>,
    counts: Query<&VoxelCount>,
    completion: CaptureCompletion,
) {
    let CaptureCompletion {
        package,
        mut preparation,
        mut commands,
        request,
        prepared,
        captured,
        mut exit,
    } = completion;
    if !preparation.stopped() && captured.is_none() {
        return;
    }
    if !preparation.stopped() && frames.is_none() {
        preparation.fail("Missing frame schedule during capture");
    }
    if !preparation.stopped()
        && let Some(frames) = frames.as_deref_mut()
    {
        let path = super::sampling::output_path(&request, frames.index);
        let result = save_capture(&request, &path, captured);
        if let Err(source) = result {
            preparation.fail(PreparationError::Save { path, source });
        } else if matches!(request.sampling, Sampling::Sequence { .. }) {
            frames.index += 1;
            println!(
                "Frame {}/{} saved to {}",
                frames.index,
                frames.times.len(),
                path.display()
            );
            if let Some(&time) = frames.times.get(frames.index) {
                if let Some(PreparedPhoto::Character(entity)) = prepared.as_deref()
                    && let Ok(mut player) = players.get_mut(*entity)
                {
                    player.time = time;
                    commands.remove_resource::<super::CapturedPhoto>();
                    commands.insert_resource(CaptureStage::default());
                    preparation.renew("rendering the next sequence frame");
                    return;
                }
                preparation.fail("Lost the animation player during sequence capture");
            }
        }
    }
    commands.remove_resource::<Preparation>();
    if let Err(error) = preparation.finish() {
        if let Some(package) = package.as_deref() {
            eprintln!("Photographrwr {package}: {error}");
        } else {
            eprintln!("Photographrwr: {error}");
        }
        exit.write(AppExit::error());
        return;
    }
    if let (Some(selection), Some(PreparedPhoto::Character(entity))) =
        (selection, prepared.as_deref())
    {
        println!("Photographrwr");
        println!("Model: {}", request.model.as_deref().unwrap_or_default());
        println!("Animation: {}", selection.clip);
        if let Ok(VoxelCount(count)) = counts.get(*entity) {
            println!("Voxels: {count}");
        }
    }
    if let (Sampling::Sequence { .. }, Some(frames)) = (&request.sampling, frames) {
        println!(
            "Saved {} frames to {}",
            frames.index,
            request.output.display()
        );
    } else {
        println!(
            "Saved {} x {} PNG to {}",
            request.width,
            request.height,
            request.output.display()
        );
    }
    exit.write(AppExit::Success);
}
