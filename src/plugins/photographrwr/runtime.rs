use super::capture::{self, CaptureStage, PhotoDraws};
use super::catalogue::{self, Catalogue};
use super::sampling::Frames;
use super::{PendingSelection, Selection, SelectionLoader, Subject, shutdown::Preparation};
use crate::assets::{VoxelAnimationAsset, VoxelModelAsset};
use crate::{
    AnimationPlayer, VoxelAnimPlugin, VoxelAnimSet, VoxelSpawnFailed,
    components::SkeletonData,
    plugins::voxel_anim::{
        BoneBounds, SkinnedBillboardMaterial, SkinnedUniforms, VoxelCounts,
        spawn_voxel_character_with_playback,
    },
};
use bevy::render::{ExtractSchedule, RenderApp, storage::ShaderBuffer};
use bevy::{app::ScheduleRunnerPlugin, prelude::*, window::ExitCondition, winit::WinitPlugin};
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

/// Validated export settings, independent of the command-line parser.
#[derive(Resource, Debug)]
pub struct PhotoRequest {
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
    /// Paused character with full-detail geometry for both passes.
    Character(Entity),
    /// Shared animation validated, with model paths retained in the selection.
    Catalogue,
}

#[derive(Resource)]
pub(super) struct PreparingCharacter(pub Entity);

/// Installs the complete windowless application, including Bevy's renderer.
/// Register the RWR source and insert a [PhotoRequest] before running.
pub struct PhotographrwrPlugin;

impl Plugin for PhotographrwrPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Preparation>()
            .add_plugins((
                DefaultPlugins
                    .set(WindowPlugin {
                        primary_window: None,
                        exit_condition: ExitCondition::DontExit,
                        ..default()
                    })
                    .disable::<WinitPlugin>(),
                ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(1.0 / 60.0)),
                VoxelAnimPlugin,
            ))
            .add_systems(Startup, start_loading)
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
                    // Spawn the fitted camera on the next update so it gets a full
                    // transform and visibility pass before its first extraction.
                    capture::setup.run_if(resource_added::<PhotoDraws>),
                    capture::request_screenshot
                        .after(capture::setup)
                        .run_if(resource_exists::<CaptureStage>),
                ),
            )
            .add_systems(
                PostUpdate,
                (
                    check_character
                        .after(TransformSystems::Propagate)
                        .run_if(resource_exists::<PreparingCharacter>),
                    catalogue::finish_model
                        .after(check_character)
                        .run_if(resource_exists::<Catalogue>),
                    finish_preparation
                        .run_if(not(resource_exists::<Catalogue>))
                        .after(check_character)
                        .run_if(resource_exists::<Preparation>),
                ),
            );
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.add_systems(ExtractSchedule, capture::observe_frame);
        }
    }
}

fn start_loading(
    device: Res<bevy::render::renderer::RenderDevice>,
    request: Res<PhotoRequest>,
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

    preparation.advance("loading model and animation XML");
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
                preparation.advance("preparing the skeleton and billboard passes");
            }
            if preparation.stopped() {
                return;
            }
            let Some(animation) = loader.assets.animations.get(&selection.animations) else {
                return preparation.fail("Missing animation while planning samples".into());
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
    // The standalone spawn path defaults to disabled hollowing.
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
            &'static VoxelCounts,
            &'static Children,
        ),
    >,
    failures: Query<'w, 's, &'static VoxelSpawnFailed>,
    draws: Query<
        'w,
        's,
        (
            &'static Mesh3d,
            &'static MeshMaterial3d<SkinnedBillboardMaterial>,
        ),
    >,
    materials: Res<'w, Assets<SkinnedBillboardMaterial>>,
    meshes: Res<'w, Assets<Mesh>>,
    buffers: Res<'w, Assets<ShaderBuffer>>,
}

fn billboard_half_width(main: &SkinnedUniforms, outline: &SkinnedUniforms) -> Result<f32, String> {
    let mut largest = 0.0_f32;
    for (pass, uniforms) in [("main", main), ("outline", outline)] {
        let width = uniforms.billboard_width();
        if !width.is_finite() || width <= 0.0 {
            return Err(format!("Invalid {pass} billboard width: {width}"));
        }
        largest = largest.max(width);
    }
    if !outline.outline_depth_offset.is_finite() {
        return Err("Non-finite outline depth offset".into());
    }
    Ok(largest * 0.5)
}

impl CharacterAssets<'_, '_> {
    fn prepared_draws(&self, entity: Entity) -> Result<Option<PhotoDraws>, String> {
        if let Ok(failure) = self.failures.get(entity) {
            return Err(failure.reason.clone());
        }
        let Ok((skeleton, counts, children)) = self.characters.get(entity) else {
            return Ok(None);
        };
        if skeleton.particle_positions.is_empty() {
            return Err("Selected clip produced no pose".into());
        }
        if counts.gpu == 0 || counts.gpu != counts.source {
            return Err(format!(
                "Expected {} full-detail voxels, got {}",
                counts.source, counts.gpu
            ));
        }
        // Validate render-only assets on the spawn frame, before extraction.
        let mut passes = [None; 2];
        for child in children.iter() {
            let Ok((mesh, handle)) = self.draws.get(child) else {
                continue;
            };
            let material = self
                .materials
                .get(&handle.0)
                .ok_or("Missing billboard material")?;
            let pass = passes
                .get_mut(material.uniforms.outline_mode as usize)
                .ok_or("Unexpected billboard pass")?;
            if !self.meshes.contains(&mesh.0) || !self.buffers.contains(&material.points) {
                return Err("Missing billboard mesh or point buffer".into());
            }
            *pass = Some((child, mesh.0.id(), material.points.id(), &material.uniforms));
        }
        let [
            Some((main, mesh, points, main_uniforms)),
            Some((outline, outline_mesh, outline_points, outline_uniforms)),
        ] = passes
        else {
            return Err("Missing main or outline pass".into());
        };
        if mesh != outline_mesh || points != outline_points {
            return Err("Main and outline passes require matching geometry".into());
        }
        let (bounds, world) = self
            .bounds
            .get(entity)
            .map_err(|_| "Missing character voxel bounds or world transform")?;
        let corners = bounds.world_corners(&skeleton.skin_matrices, world)?;
        let framing = super::camera::Framing::from(&*self.request);
        let width = billboard_half_width(main_uniforms, outline_uniforms)?;
        let bias = outline_uniforms.outline_depth_offset;
        let (transform, projection) = if self.frames.times.len() == 1 {
            framing.fit(&corners, width, bias)?
        } else {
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
            let mut poses = framing.start_model()?;
            poses.include(&corners, width, bias)?;
            let mut sample = skeleton.clone();
            for &time in &self.frames.times[1..] {
                crate::plugins::voxel_anim::sample_paused_pose(&mut sample, model, clip, time);
                poses.include(
                    &bounds.world_corners(&sample.skin_matrices, world)?,
                    width,
                    bias,
                )?;
            }
            poses.finish()?
        };
        Ok(Some(PhotoDraws {
            transform,
            projection,
            entities: [main, outline],
            mesh,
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
            for draw in draws.entities {
                commands.entity(draw).insert(capture::CAPTURE_LAYER);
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
) -> Result<(), String> {
    let mut photo = captured.ok_or("Missing screenshot")?;
    let pixels = photo
        .0
        .data
        .as_deref_mut()
        .ok_or("Missing screenshot pixels")?;
    super::output::save(
        path,
        request.overwrite,
        request.width,
        request.height,
        pixels,
    )
    .map_err(|error| format!("Cannot save '{}': {error}", path.display()))
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct CaptureCompletion<'w, 's> {
    pub preparation: ResMut<'w, Preparation>,
    pub commands: Commands<'w, 's>,
    pub request: Res<'w, PhotoRequest>,
    pub prepared: Option<Res<'w, PreparedPhoto>>,
    pub captured: Option<ResMut<'w, super::CapturedPhoto>>,
    pub exit: MessageWriter<'w, AppExit>,
}

fn finish_preparation(
    mut frames: Option<ResMut<Frames>>,
    mut players: Query<&mut AnimationPlayer>,
    selection: Option<Res<Selection>>,
    counts: Query<&VoxelCounts>,
    completion: CaptureCompletion,
) {
    let CaptureCompletion {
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
    if !preparation.stopped()
        && let Some(frames) = frames.as_deref_mut()
    {
        let path = super::sampling::output_path(&request, frames.index);
        let result = save_capture(&request, &path, captured);
        if let Err(error) = result {
            preparation.fail(error);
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
                preparation.fail("Lost the animation player during sequence capture".into());
            }
        }
    }
    commands.remove_resource::<Preparation>();
    if let Err(error) = preparation.finish() {
        eprintln!("Photographrwr: {error}");
        exit.write(AppExit::error());
        return;
    }
    if let (Some(selection), Some(PreparedPhoto::Character(entity))) =
        (selection, prepared.as_deref())
    {
        println!("Photographrwr");
        println!("Model: {}", request.model.as_deref().unwrap_or_default());
        println!("Animation: {}", selection.clip);
        if let Ok(counts) = counts.get(*entity) {
            println!("Voxels: {}", counts.gpu);
        }
    }
    if matches!(request.sampling, Sampling::Sequence { .. }) {
        println!(
            "Saved {} frames to {}",
            frames.unwrap().index,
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

#[test]
fn framing_uses_largest_actual_billboard_and_rejects_invalid_sizes() {
    let mut main = SkinnedUniforms {
        point_size: 4.,
        ..default()
    };
    let mut outline = SkinnedUniforms {
        outline_mode: 1,
        point_size: 2.,
        outline_offset: 0.5,
        ..default()
    };
    assert_eq!(billboard_half_width(&main, &outline).unwrap(), 2.);
    outline.outline_offset = 1.5;
    assert_eq!(billboard_half_width(&main, &outline).unwrap(), 2.5);
    outline.outline_offset = f32::NAN;
    assert!(billboard_half_width(&main, &outline).is_err());
    outline.outline_offset = 0.;
    main.point_size = 0.;
    assert!(billboard_half_width(&main, &outline).is_err());
}
