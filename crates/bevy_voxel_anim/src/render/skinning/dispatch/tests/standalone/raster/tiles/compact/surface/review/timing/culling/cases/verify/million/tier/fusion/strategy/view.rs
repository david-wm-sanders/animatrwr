//! 9.1: a deliberately single-actor bridge from a live Bevy camera to Stage 8.
//! The view owns its buffers. Only the immutable pipeline bundle is shared.
mod admission;
mod composite;
mod live;
mod tests;
use super::*;
use crate::{BillboardDraw, components::SkeletonData, render::draw::TrialSurface};
use bevy::{
    camera::{Camera3d, Projection},
    core_pipeline::{
        core_3d::{main_opaque_pass_3d, main_transparent_pass_3d},
        schedule::{Core3d, Core3dSystems},
    },
    ecs::entity::EntityHashMap,
    pbr::main_transmissive_pass_3d,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems,
        camera::ExtractedCamera,
        sync_world::RenderEntity,
        view::{ExtractedView, RenderVisibleEntities},
    },
};
use composite::{Frame, Surface};

#[derive(Resource)]
struct Host {
    bounds: BoneBounds,
    translucent: bool,
    pipes: Pipelines,
    model: VoxelModelAsset,
    clip: AnimationClip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Component)]
enum Route {
    Billboards(&'static str),
    Before,
    After,
    Resident,
    /// Repeat the depth read after composition for per-sample verification.
    Audit,
    Live,
    Hidden,
}

#[derive(Resource, Default)]
struct Inputs {
    actors: EntityHashMap<(Mat4, crate::poses::Pose)>,
    cameras: EntityHashMap<(Route, PerspectiveProjection)>,
}

fn extract(
    mut inputs: ResMut<Inputs>,
    roots: Extract<Query<(&SkeletonData, &Children)>>,
    draws: Extract<Query<&GlobalTransform, With<BillboardDraw>>>,
    cameras: Extract<Query<(&RenderEntity, &Route, &Projection)>>,
) {
    inputs.actors.clear();
    inputs.cameras.clear();
    for (skeleton, children) in &roots {
        for child in children.iter() {
            if let Ok(world) = draws.get(child) {
                inputs
                    .actors
                    .insert(child, (world.to_matrix(), skeleton.skin_matrices));
            }
        }
    }
    for (entity, route, projection) in &cameras {
        if let Projection::Perspective(p) = projection {
            inputs.cameras.insert(entity.id(), (*route, p.clone()));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Key {
    live: bool,
    extent: UVec2,
    audit: bool,
    single: bool,
    rect: UVec4,
    format: wgpu::TextureFormat,
}

struct State {
    reservation: Option<admission::Reservation>,
    key: Key,
    tier: Tier,
    runner: Runner,
    surface: Surface,
}

impl State {
    fn new(host: &Host, key: Key, review: Review) -> Self {
        Self::for_model(host, key, review, host.model.clone(), host.clip.clone())
    }

    fn for_model(
        host: &Host,
        key: Key,
        review: Review,
        model: VoxelModelAsset,
        clip: AnimationClip,
    ) -> Self {
        let tier = Self::model_tier(key, review, model, clip);
        Self::from_tier(host, key, tier)
    }

    fn model_tier(key: Key, review: Review, model: VoxelModelAsset, clip: AnimationClip) -> Tier {
        let trial = Trial::parse('r');
        Tier {
            resident: None,
            size: key.rect.zw(),
            review,
            raster: RasterTiles::Eight,
            style: trial.style,
            pages: 1,
            expansion: 1.,
            trials: vec![trial],
            case: Case {
                name: "offscreen".into(),
                fixture: Fixture::vanilla(&model),
                model,
                clip,
                mode: Mode::Persistent,
                motion: Motion::Fixed,
                overlap: false,
            },
        }
    }

    fn from_tier(host: &Host, key: Key, tier: Tier) -> Self {
        let trial = tier.trials[0];
        // The mixed replay fixture can disable subgroups to check scalar
        // recovery. Use the portable bins before creating any wave pipelines.
        let gpu = &host.pipes.renderer.gpu;
        let mut runner = if gpu.0.features().contains(Features::SUBGROUP) {
            strategy_a(&host.pipes, &tier, trial)
        } else {
            let mut portable = Runner::new(&tier, &host.pipes, trial);
            portable.configure_bins(&host.pipes, selector::Mode::Portable);
            portable
        };
        runner.select_jobs(&tier, trial);
        runner.stream.live.select_traversal(trial.traversal);
        runner.stream.live.select_contour(true);
        if key.audit {
            scale::atlas::live::stream::offsets::PackedShade::select_scene(
                gpu,
                &mut runner.stream.live,
                &runner.scratch.records[0],
                key.single,
            );
        }
        let surface = Surface::new(gpu, &runner, key);
        Self {
            reservation: None,
            key,
            tier,
            runner,
            surface,
        }
    }

    // Recording in Queue does not submit work. Core3d consumes it once,
    // either before opaque or after that view's depth snapshot.
    fn record(
        &mut self,
        pipes: &Pipelines,
        world: Mat4,
        pose: &crate::poses::Pose,
    ) -> wgpu::CommandBuffer {
        self.record_with_scene(pipes, world, pose, |_| {})
    }

    // Let the mixed compositor reuse the same posed bounds as the rasteriser.
    fn record_with_scene(
        &mut self,
        pipes: &Pipelines,
        world: Mat4,
        pose: &crate::poses::Pose,
        inspect: impl FnOnce(&Scene),
    ) -> wgpu::CommandBuffer {
        let gpu = &pipes.renderer.gpu;
        let mut cpu = Cpu::default();
        let tier = &self.tier;
        let runner = &mut self.runner;
        let mut draws = tier.draws(std::slice::from_ref(pose));
        draws[0].world = world;
        if let Some(source) = &tier.resident {
            draws[0].widths = source.row.packed_widths;
            draws[0].flags = source.row.packed_pose_palette_bias & crate::render::FLAG_BONE_COLOR;
        }
        let scenes = tier.scenes(0, &draws, true, &mut cpu);
        inspect(&scenes[0]);
        let plans = tier.plans(&scenes, &gpu.0.limits(), runner.bins.as_ref());
        runner.stream.update(gpu, &plans, || {});
        tier.paint(
            &runner.stream,
            gpu,
            &plans,
            &scenes[0].views[0].camera,
            &draws,
            0,
        );
        let jobs = if let Some(source) = &tier.resident {
            // CPU pose zero is only for bounds. Skin from the actual GPU row,
            // including a frozen snapshot's independent pose allocation.
            let mut jobs = tier.case.fixture.jobs.clone();
            jobs[0][3] = source.row.packed_pose_palette_bias & crate::render::POSE_SLOT_MASK;
            jobs
        } else {
            runner.upload_poses(gpu, tier, &mut [*pose], 0, &mut cpu)
        };
        let inputs = PageInputs {
            scenes: &scenes,
            plans,
            jobs: &jobs,
            step: 0,
            bins: None,
            sample: 0,
        };
        runner
            .encode_pages(
                pipes,
                inputs,
                gpu.0.create_command_encoder(&default()),
                |_| {},
                &mut cpu,
                &mut None,
            )
            .finish()
    }
}

#[derive(Resource, Default)]
struct Views {
    budget: Option<u64>,
    states: EntityHashMap<State>,
    routes: EntityHashMap<Route>,
}

fn subject(
    visible: &RenderVisibleEntities,
    selected: Option<&live::Selection>,
    live: bool,
) -> Result<(Entity, bevy::render::sync_world::MainEntity), Route> {
    let Some(draws) = visible.get::<BillboardDraw>() else {
        return Err(Route::Billboards("empty"));
    };
    if draws.entities_cpu_culling.is_empty() && draws.entities_gpu_culling.is_empty() {
        return Err(Route::Billboards("empty"));
    }
    let (draw, main) = if live {
        let Some(subject) = selected else {
            return Err(Route::Billboards("missing subject"));
        };
        let Some(pair) = draws
            .entities_cpu_culling
            .iter()
            .find(|(_, m)| m.id() == subject.draw)
        else {
            return Err(Route::Billboards("subject outside view"));
        };
        pair
    } else {
        let [pair] = draws.entities_cpu_culling.as_slice() else {
            return Err(Route::Billboards("requires one visible actor"));
        };
        pair
    };
    if !draws.entities_gpu_culling.is_empty() {
        return Err(Route::Billboards("unexpected additional actors"));
    }
    Ok((*draw, *main))
}

struct ActorFrame<'a> {
    host: &'a Host,
    selected: Option<&'a live::Selection>,
    target: UVec2,
    world: &'a Mat4,
    pose: &'a crate::poses::Pose,
    pair: (Entity, bevy::render::sync_world::MainEntity),
}

impl ActorFrame<'_> {
    fn record(
        self,
        views: &mut Views,
        id: Entity,
        view: &ExtractedView,
        p: &PerspectiveProjection,
        key: &mut Key,
        control: bool,
    ) -> Result<Frame, Route> {
        let Self {
            host,
            selected,
            target,
            world,
            pose,
            pair,
        } = self;
        let camera = Camera {
            size: key.rect.zw(),
            view: view.world_from_view.compute_transform(),
            projection: p.clone(),
        };
        let region = if selected.is_some_and(|s| s.bounded) {
            live::region(host, *world, pose, &camera)
        } else {
            URect::from_corners(UVec2::ZERO, camera.size)
        };
        key.extent = region.size();
        let review = || Review::Offscreen {
            view: camera.view,
            projection: camera.projection.clone(),
            region,
        };
        let reservation = admission::Reservation::estimate(
            *key,
            target,
            host.model.points.len(),
            None,
            &host.pipes.renderer.gpu.0.limits(),
        )?;
        let reuse = views.states.get(&id).is_some_and(|state| {
            state.key == *key
                && state.tier.resident.is_none()
                && state.reservation.is_some_and(|r| r.size == target)
        });
        views.admit(id, reservation, reuse)?;
        if !reuse {
            let mut state = State::new(host, *key, review());
            state.reservation = Some(reservation);
            views.states.insert(id, state);
            // The live pilot builds ready pipelines synchronously. A single
            // opaque fallback frame during a resize would interrupt a fade.
            if !key.live {
                return Err(Route::Billboards("warming view"));
            }
        }
        let state = views.states.get_mut(&id).unwrap();
        state.tier.review = review();

        let cmd = state.record(&host.pipes, *world, pose);
        let surface = state.surface.clone();
        let fade = selected
            .filter(|s| s.effect.x < 1. || s.effect.z > 0. || host.translucent)
            .map(|s| {
                let layer = surface.layer.as_ref().unwrap();
                host.pipes.renderer.gpu.1.write_buffer(
                    &layer.params,
                    0,
                    bytemuck::bytes_of(&s.effect),
                );
                live::Item {
                    draw: pair,
                    centre: world.transform_point3(host.model.rest_pose_center),
                    region,
                    rect: key.rect,
                }
            });
        Ok(Frame {
            fade,
            commands: std::sync::Mutex::new(Some(cmd)),
            surface,
            control,
        })
    }
}

fn check_features(features: Features) -> Result<(), Route> {
    if !features.contains(
        Features::SHADER_INT64
            | Features::SHADER_INT64_ATOMIC_ALL_OPS
            | Features::SHADER_INT64_ATOMIC_MIN_MAX,
    ) {
        return Err(Route::Billboards("requires packed traversal"));
    }
    if !features.contains(Features::SUBGROUP) {
        return Err(Route::Billboards("requires subgroups"));
    }
    Ok(())
}

fn eligible(
    features: Features,
    camera: &ExtractedCamera,
    camera3d: &Camera3d,
    msaa: Msaa,
    key: Key,
    sample_depth: bool,
) -> Result<(), Route> {
    let rect = key.rect;
    check_features(features)?;
    if msaa.samples() != 4 && !(key.audit && key.single) {
        return Err(Route::Billboards("requires 4x MSAA"));
    }
    if camera.physical_target_size.is_none() || rect.z == 0 || rect.w == 0 {
        return Err(Route::Billboards("invalid target or viewport"));
    }
    if sample_depth
        && !wgpu::TextureUsages::from(camera3d.depth_texture_usages)
            .contains(wgpu::TextureUsages::TEXTURE_BINDING)
    {
        return Err(Route::Billboards("depth is not sampleable"));
    }
    Ok(())
}

fn prepare(
    mut commands: Commands,
    host: Option<Res<Host>>,
    inputs: Res<Inputs>,
    subjects: Res<live::Subjects>,
    mut views: ResMut<Views>,
    cameras: Query<(
        Entity,
        &ExtractedView,
        &ExtractedCamera,
        &Camera3d,
        &Msaa,
        &RenderVisibleEntities,
    )>,
) {
    views
        .states
        .retain(|id, _| inputs.cameras.contains_key(id) && cameras.contains(*id));
    views
        .routes
        .retain(|id, _| inputs.cameras.contains_key(id) && cameras.contains(*id));
    for (id, view, camera, camera3d, msaa, visible) in &cameras {
        let mut entity = commands.entity(id);
        entity.remove::<(TrialSurface, Frame)>();
        let Some((desired, p)) = inputs.cameras.get(&id) else {
            continue;
        };
        // The direct-only resident trial waits for the validated table and page
        // uploads. Keep the fallback phase item queued until then.
        if *desired == Route::Resident {
            continue;
        }
        let rect = view.viewport;
        let mut key = Key {
            live: *desired == Route::Live,
            extent: rect.zw(),
            audit: *desired == Route::Audit,
            single: *msaa == Msaa::Off,
            rect,
            format: view.target_format,
        };
        let mut select = || {
            if matches!(desired, Route::Billboards(_)) {
                return *desired;
            }
            let Some(host) = host.as_deref() else {
                return Route::Billboards("host unavailable");
            };
            if let Err(route) = eligible(
                host.pipes.renderer.gpu.0.features(),
                camera,
                camera3d,
                *msaa,
                key,
                !matches!(desired, Route::Before),
            ) {
                return route;
            }
            let selected = subjects.0.get(&id).filter(|_| key.live);
            let (draw, main) = match subject(visible, selected, key.live) {
                Ok(pair) => pair,
                Err(route) => return route,
            };
            if selected.is_some_and(|s| s.effect.x == 0.) {
                entity.insert(TrialSurface {
                    entity: draw,
                    control: None,
                });
                return Route::Hidden;
            }
            let Some((world, pose)) = inputs.actors.get(&main.id()) else {
                return Route::Billboards("missing pose");
            };
            let actor = ActorFrame {
                host,
                selected,
                target: camera.physical_target_size.unwrap(),
                world,
                pose,
                pair: (draw, main),
            };
            let control = *desired == Route::Before;
            let frame = match actor.record(&mut views, id, view, p, &mut key, control) {
                Ok(frame) => frame,
                Err(route) => return route,
            };
            entity.insert((
                TrialSurface {
                    entity: draw,
                    control: control
                        .then(|| (frame.surface.pipeline.clone(), frame.surface.group.clone())),
                },
                frame,
            ));
            *desired
        };
        let route = select();
        if views.routes.insert(id, route) != Some(route) {
            eprintln!("route,{id:?},{key:?},{route:?}");
        }
    }
}

fn install_inputs(app: &mut App) {
    app.add_plugins(crate::VoxelAnimPlugin);
    live::register(app);
    // Keep route cleanup and explicit billboard selection active even
    // when the device could not initialise the optional rasteriser.
    app.sub_app_mut(RenderApp)
        .init_resource::<Inputs>()
        .init_resource::<Views>()
        .add_systems(ExtractSchedule, extract)
        .add_systems(
            Render,
            prepare
                .in_set(RenderSystems::Queue)
                .after(RenderSystems::QueueMeshes)
                .before(crate::render::queue::queue_billboards),
        );
}

fn install(app: &mut App, host: Host) {
    install_inputs(app);
    app.sub_app_mut(RenderApp)
        .insert_resource(host)
        .add_systems(
            Core3d,
            (
                composite::before.before(main_opaque_pass_3d),
                composite::observe_live.after(main_transparent_pass_3d),
                composite::after
                    .after(main_opaque_pass_3d)
                    .before(main_transmissive_pass_3d)
                    .before(main_transparent_pass_3d),
            )
                .in_set(Core3dSystems::MainPass),
        );
}
