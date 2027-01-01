//! Per-view routing. Bevy retains Transparent3d items across frames. Take
//! them out after sorting, before batching, then put them back after drawing.
use crate::{
    MsaaOit, MsaaOitDiagnostics, MsaaOitError as Error, MsaaOitParticipant,
    experimental::{
        CpuProfile, ProviderView, QueueCapture, QueueRecorder, Standalone, TileBatching, TileQueue,
    },
    geometry::{self, Bins, Triangle},
    gpu::{self, Pipelines, Work},
};
use bevy::{
    core_pipeline::{
        core_3d::Transparent3d,
        schedule::{Core3d, Core3dSystems},
    },
    ecs::{archetype::Archetype, component::Components, entity::EntityHashMap},
    prelude::*,
    render::{
        Extract, ExtractSchedule, GpuResourceAppExt, Render, RenderApp, RenderSystems,
        render_phase::{SortedRenderPhase, ViewSortedRenderPhases},
        render_resource::{Buffer, BufferId, TextureFormat, TextureUsages},
        renderer::{CurrentView, RenderContext, RenderDevice},
        view::{
            ExtractedView, RenderVisibleEntities, RetainedViewEntity, ViewDepthStencilTexture,
            ViewTarget,
        },
    },
};
use std::{
    any::TypeId,
    collections::HashMap,
    sync::{Arc, Mutex},
};

type Outcome = Result<(), Error>;
#[derive(Clone, Default)]
pub(crate) struct Mailbox(Arc<Mutex<Option<(u64, Outcome)>>>);

impl Mailbox {
    pub fn latest(&self) -> Option<Outcome> {
        self.0.lock().ok()?.as_ref().map(|(_, result)| *result)
    }
}
#[derive(Clone)]
pub(crate) struct Report {
    frame: u64,
    mailbox: Mailbox,
}

impl Report {
    pub fn finish(&self, result: Outcome) {
        if let Ok(mut stored) = self.mailbox.0.lock()
            && stored.is_none_or(|(frame, _)| frame <= self.frame)
        {
            *stored = Some((self.frame, result));
        }
    }
}

/// Current extracted requests and mesh participation, read before phase ownership changes.
#[derive(Resource, Default)]
pub struct Scene {
    requests: EntityHashMap<(MsaaOit, Report)>,
    meshes: EntityHashMap<Option<Vec<Triangle>>>,
}
impl Scene {
    /// None for an unrequested or invalid camera. Otherwise report whether
    /// any visible mesh opted in, using the same predicate as capture.
    pub fn mixed(&self, view: &ExtractedView, visible: &RenderVisibleEntities) -> Option<bool> {
        self.requests
            .get(&view.retained_view_entity.main_entity.id())?;
        Some(self.participants(visible).next().is_some())
    }

    fn participants<'a>(
        &'a self,
        visible: &'a RenderVisibleEntities,
    ) -> impl Iterator<Item = Entity> + 'a {
        visible
            .get::<Mesh3d>()
            .into_iter()
            .flat_map(bevy::render::view::RenderVisibleEntitiesClass::iter_visible)
            .filter_map(|(_, id)| self.meshes.contains_key(&id.id()).then_some(id.id()))
    }
}

enum Route {
    Tiles(Box<Active>),
    Standalone(Standalone),
}

struct Active {
    pipelines: Arc<Pipelines>,
    work: Work,
    record_queue: Option<QueueRecorder>,
    view: RetainedViewEntity,
    held: Vec<Transparent3d>,
}
#[derive(Resource, Default)]
struct Routes {
    pipelines: HashMap<(Option<TypeId>, Option<gpu::QueueLayout>), Arc<Pipelines>>,
    active: EntityHashMap<Route>,
    // Between frames only. RenderStartup replaces Routes on device recovery.
    outputs: HashMap<RetainedViewEntity, (UVec2, Buffer)>,
}

/// Last completed prepare/restore cycle. Expose identities for supervision
/// without lending the caller a handle that could keep a retired buffer alive.
pub fn retained_outputs(
    world: &World,
) -> impl Iterator<Item = (RetainedViewEntity, BufferId)> + '_ {
    world
        .resource::<Routes>()
        .outputs
        .iter()
        .map(|(&key, (_, buffer))| (key, buffer.id()))
}

pub fn install(app: &mut App) {
    let Some(render) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render
        .init_resource::<Scene>()
        .init_gpu_resource::<Routes>()
        .add_systems(ExtractSchedule, extract)
        .add_systems(
            Render,
            (
                depth_usage.in_set(RenderSystems::Queue),
                prepare
                    .after(RenderSystems::PrepareResources)
                    .before(RenderSystems::PrepareResourcesBatchPhases),
                restore
                    .after(RenderSystems::Render)
                    .before(RenderSystems::Cleanup),
            ),
        )
        .add_systems(
            Core3d,
            record
                .after(Core3dSystems::MainPass)
                .before(Core3dSystems::EarlyPostProcess),
        );
}

type MeshInput<'a> = (
    Entity,
    &'a Mesh3d,
    Option<&'a MeshMaterial3d<StandardMaterial>>,
    &'a GlobalTransform,
);
fn extract(
    mut scene: ResMut<Scene>,
    mut frame: Local<u64>,
    diagnostics: Extract<Res<MsaaOitDiagnostics>>,
    cameras: Extract<Query<(Entity, &MsaaOit, &Camera)>>,
    participants: Extract<Query<MeshInput, With<MsaaOitParticipant>>>,
    meshes: Extract<Res<Assets<Mesh>>>,
    materials: Extract<Res<Assets<StandardMaterial>>>,
) {
    *frame += 1;
    scene.requests.clear();
    scene.meshes.clear();
    for (entity, settings, camera) in &cameras {
        if camera.is_active
            && let Some(mailbox) = diagnostics.reports.get(&entity)
        {
            scene.requests.insert(
                entity,
                (
                    *settings,
                    Report {
                        frame: *frame,
                        mailbox: mailbox.clone(),
                    },
                ),
            );
        }
    }
    if scene.requests.is_empty() {
        return;
    }
    for (id, mesh, material, transform) in &participants {
        let triangles = material.and_then(|m| {
            geometry::triangles(meshes.get(&mesh.0)?, materials.get(&m.0)?, transform)
        });
        scene.meshes.insert(id, triangles);
    }
}

// Change only the render-world copy before Bevy allocates the attachments.
fn depth_usage(scene: Res<Scene>, mut cameras: Query<(&ExtractedView, &mut Camera3d)>) {
    for (view, mut camera) in &mut cameras {
        if scene
            .requests
            .contains_key(&view.retained_view_entity.main_entity.id())
        {
            let usage = TextureUsages::from(camera.depth_texture_usages);
            camera.depth_texture_usages = (usage | TextureUsages::TEXTURE_BINDING).into();
        }
    }
}

type View<'a> = (
    Entity,
    &'a ExtractedView,
    &'a RenderVisibleEntities,
    &'a ViewTarget,
    &'a ViewDepthStencilTexture,
    Option<&'a ProviderView>,
    Option<&'a TileBatching>,
);

fn prepare(
    scene: Res<Scene>,
    device: Res<RenderDevice>,
    profile: Option<Res<CpuProfile>>,
    components: &Components,
    views: Query<(View, &Archetype)>,
    mut routes: ResMut<Routes>,
    mut phases: ResMut<ViewSortedRenderPhases<Transparent3d>>,
) {
    for (input, archetype) in &views {
        let (entity, view, _, _, _, source, _) = input;
        let Some(request) = scene
            .requests
            .get(&view.retained_view_entity.main_entity.id())
        else {
            continue;
        };
        let report = &request.1;
        if let Some(provider) = source
            && components
                .get_id(provider.input.key)
                .is_none_or(|id| !archetype.contains(id))
        {
            report.finish(Err(Error::MissingProvider));
            continue;
        }
        let standalone = source.map(|provider| provider.input.standalone);
        let phase = phases.get_mut(&view.retained_view_entity);
        match route(
            input,
            &scene,
            &device,
            &mut routes,
            phase,
            request,
            profile.as_deref(),
        ) {
            Ok(Some(active)) => {
                routes.active.insert(entity, Route::Tiles(Box::new(active)));
            }
            outcome => {
                // No phase item has been taken on either early exit. Keep
                // Bevy's mesh pass and, on usable attachments, let the host
                // draw its surfaces once. Their order relative to the meshes
                // is degraded until the next successful mixed frame.
                if let Err(error) = outcome {
                    report.finish(Err(error));
                    if error == Error::Attachments {
                        continue;
                    }
                }
                if let Some(record) = standalone {
                    routes.active.insert(entity, Route::Standalone(record));
                }
            }
        }
    }
    // Each active tiled view has taken its previous output. Release the rest,
    // including inactive cameras, rejected views and standalone providers.
    routes.outputs.clear();
}

// The provider can contribute to tiles with no mesh triangles. Count
// those reservations separately from triangle references.
struct Prepared {
    queue: (u32, TileQueue),
    record: Option<QueueRecorder>,
}

fn include_provider(
    bins: &mut Bins,
    mixed: Option<&ProviderView>,
    size: UVec2,
    profile: Option<&CpuProfile>,
    spans: Option<Vec<URect>>,
) -> Result<Option<Prepared>, Error> {
    let mut queued = None;
    let mut mesh_tiles = bins.tiles.len();
    if let Some(source) = mixed {
        let started = profile.map(|_| std::time::Instant::now());
        // Only mesh spans need hardware draws. The final cloud span can
        // cover additional tiles with no geometry, even entire batches.
        if source.capture == QueueCapture::Masked
            && source.queue.is_some()
            && let Some(mesh) = spans.as_deref()
        {
            bins.capture_mask =
                geometry::CaptureMask::from_mesh(size.map(|n| n.div_ceil(geometry::SIDE)), mesh);
        }
        let cloud = if source.bounds.is_none() && !source.regions.is_empty() {
            for &rect in &source.regions {
                bins.include(rect, size);
            }
            None
        } else {
            Some(
                bins.include(
                    source
                        .bounds
                        .unwrap_or_else(|| URect::from_corners(UVec2::ZERO, size)),
                    size,
                ),
            )
        };
        if let (Some(cpu), Some(start)) = (profile, started) {
            cpu.record("cpu_include_clouds", start);
        }
        if let Some(mut spans) = spans {
            spans.extend(cloud);
            let grid = size.map(|n| n.div_ceil(geometry::SIDE));
            if let Some((width, builder)) = &source.queue {
                // Capacity rejection precedes phase ownership. Deferred views
                // still have the exact projected rectangles for CPU recovery.
                let started = profile.map(|_| std::time::Instant::now());
                queued = match builder(grid, &spans) {
                    Ok((queue, record)) => Some(Prepared {
                        queue: (*width, queue),
                        record,
                    }),
                    Err(Error::Capacity) => None,
                    Err(error) => return Err(error),
                };
                if let (Some(cpu), Some(start)) = (profile, started) {
                    cpu.record("cpu_build_queue", start);
                }
                if bins.deferred {
                    if queued.is_some() {
                        if let Some(cpu) = profile {
                            cpu.record_spans(spans);
                        }
                        return Ok(queued);
                    }
                    mesh_tiles = bins.populate(&spans)?;
                }
            } else if let Some(trial) = &source.trial {
                let lists = trial(grid, &spans)?;
                // The verification route checks every draw ID before taking
                // ownership of Bevy's transparent items or issuing any draws.
                if lists != bins.tiles {
                    return Err(Error::Readback);
                }
                bins.tiles = lists;
            }
        }
    }
    if let Some(cpu) = profile {
        // Count outside both timed intervals. Cloud-only tiles have no IDs.
        cpu.record_bins(crate::experimental::BinCounts {
            references: bins.tiles.values().map(Vec::len).sum(),
            mesh: mesh_tiles,
            scheduled: bins.tiles.len(),
        });
    }
    Ok(queued)
}

impl Routes {
    // Reject stale dimensions before allocating a replacement. Each frame
    // clears the entire output on the same ordered command stream.
    fn take_output(&mut self, id: RetainedViewEntity, size: UVec2) -> Option<Buffer> {
        self.outputs
            .remove(&id)
            .filter(|(extent, _)| *extent == size)
            .map(|(_, buffer)| buffer)
    }

    fn pipelines_for(
        &mut self,
        device: &RenderDevice,
        mixed: Option<&ProviderView>,
        width: Option<u32>,
    ) -> Arc<Pipelines> {
        // Direct and indirect resolve use the same pipeline.
        let registration = mixed.map(|source| source.input);
        let capacity = width.map(|w| gpu::QueueLayout {
            slots: gpu::origin_capacity(w),
            cooperative: mixed
                .and_then(|m| m.deep.as_ref())
                .is_some_and(|d| d.cooperative),
            split: mixed.is_some_and(|m| gpu::supports_deep(device, m, w)),
            replay: mixed.map_or_else(Default::default, |m| m.replay),
            rectangular: mixed.is_some_and(|m| m.capture == QueueCapture::Rectangles),
        });
        let key = (registration.map(|input| input.key), capacity);
        Arc::clone(
            self.pipelines
                .entry(key)
                .or_insert_with(|| Arc::new(Pipelines::new(device, registration, capacity))),
        )
    }
}

fn route(
    (_, view, visible, target, depth, mixed, batching): View,
    scene: &Scene,
    device: &RenderDevice,
    routes: &mut Routes,
    phase: Option<&mut SortedRenderPhase<Transparent3d>>,
    (settings, report): &(MsaaOit, Report),
    profile: Option<&CpuProfile>,
) -> Result<Option<Active>, Error> {
    let size = view.viewport.zw();
    let z = depth.texture();
    if view.viewport.xy() != UVec2::ZERO
        || size != UVec2::new(z.width(), z.height())
        || target.main_texture_format() != TextureFormat::Rgba16Float
        || target
            .sampled_main_texture()
            .is_none_or(|t| t.sample_count() != 4)
        || z.sample_count() != 4
        || z.format() != TextureFormat::Depth32Float
        || !z.usage().contains(TextureUsages::TEXTURE_BINDING)
    {
        return Err(Error::Attachments);
    }
    let mut ids: Vec<_> = scene.participants(visible).collect();
    if ids.is_empty() {
        return Ok(None);
    }
    ids.sort_unstable();
    let started = profile.map(|_| std::time::Instant::now());
    let matrix = view
        .clip_from_world
        .unwrap_or_else(|| view.clip_from_view * view.world_from_view.to_matrix().inverse());
    let mut bins = Bins::default();
    let mut spans = mixed
        .is_some_and(|source| {
            source.bounds.is_some()
                && (source.trial.is_some()
                    || source.queue.as_ref().is_some_and(|(width, _)| {
                        gpu::supports_queue(device, settings.fragment_pool_bytes, *width)
                    }))
        })
        .then(Vec::new);
    bins.deferred = spans.is_some() && mixed.is_some_and(|source| source.defer_bins);
    for &id in &ids {
        bins.project(
            scene.meshes[&id]
                .as_deref()
                .ok_or(Error::UnsupportedMesh(id))?,
            matrix,
            size,
            spans.as_mut(),
        )?;
    }
    if let (Some(profile), Some(start)) = (profile, started) {
        profile.record("cpu_project_bins", start);
    }
    if !bins.has_visible_mesh(spans.as_deref()) {
        return Ok(None);
    }
    let phase = phase.ok_or(Error::Pending)?;
    let keys: Vec<_> = phase
        .items
        .keys()
        .filter(|(_, id)| ids.binary_search(&id.id()).is_ok())
        .copied()
        .collect();
    if keys.len() != ids.len() {
        return Err(Error::Pending);
    }
    let budget = settings.fragment_pool_bytes;
    gpu::validate(device, size, &bins, budget, batching.is_some())?;
    let (queue, record_queue) = match include_provider(&mut bins, mixed, size, profile, spans)? {
        Some(prepared) => (Some(prepared.queue), prepared.record),
        None => (None, None),
    };
    let pipelines = routes.pipelines_for(device, mixed, queue.as_ref().map(|q| q.0));
    let output = routes.take_output(view.retained_view_entity, size);
    let work = Work::new(
        device,
        &pipelines,
        depth,
        bins,
        gpu::WorkSettings {
            budget,
            report: report.clone(),
            batching,
            queue,
            deep: mixed.and_then(|m| m.deep.as_ref()),
            previous: output,
            profile,
        },
    );
    let held = keys
        .iter()
        .filter_map(|key| phase.items.shift_remove(key))
        .collect();
    Ok(Some(Active {
        pipelines,
        work,
        record_queue,
        view: view.retained_view_entity,
        held,
    }))
}

fn record(world: &World, mut ctx: RenderContext) {
    let routes = world.resource::<Routes>();
    let entity = world.resource::<CurrentView>().0;
    match routes.active.get(&entity) {
        Some(Route::Standalone(record)) => record(world, entity, ctx.command_encoder()),
        Some(Route::Tiles(active)) => {
            if let Some(depth) = world.get::<ViewDepthStencilTexture>(entity)
                && let Some(target) = world.get::<ViewTarget>(entity)
            {
                if let Some(build) = &active.record_queue {
                    let profile = world.get_resource::<CpuProfile>();
                    let start = profile.map(|_| std::time::Instant::now());
                    build(ctx.command_encoder());
                    if let (Some(cpu), Some(start)) = (profile, start) {
                        cpu.record("cpu_record_queue", start);
                    }
                }
                active.work.record(
                    world,
                    ctx.command_encoder(),
                    &active.pipelines,
                    depth,
                    target,
                );
            }
        }
        None => {}
    }
}

fn restore(mut routes: ResMut<Routes>, mut phases: ResMut<ViewSortedRenderPhases<Transparent3d>>) {
    let Routes {
        active, outputs, ..
    } = &mut *routes;
    for (_, route) in active.drain() {
        if let Route::Tiles(active) = route
            && let Some(phase) = phases.get_mut(&active.view)
        {
            outputs.insert(active.view, active.work.into_output());
            for item in active.held {
                phase.add_retained(item);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::RenderStartup;

    #[test]
    fn render_startup_replaces_device_owned_state() {
        let mut render = SubApp::new();
        render.init_gpu_resource::<Routes>();
        let world = render.world_mut();
        world.run_schedule(RenderStartup);
        let view = world.spawn_empty().id();
        world
            .resource_mut::<Routes>()
            .active
            .insert(view, Route::Standalone(|_, _, _| {}));
        world.run_schedule(RenderStartup);
        let routes = world.resource::<Routes>();
        assert!(routes.active.is_empty());
        assert!(routes.outputs.is_empty());
        assert!(routes.pipelines.is_empty());
    }
}
