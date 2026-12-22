//! Per-view routing. Bevy retains Transparent3d items across frames. Take
//! them out after sorting, before batching, then put them back after drawing.
use crate::{
    MsaaOit, MsaaOitDiagnostics, MsaaOitError as Error, MsaaOitParticipant,
    experimental::{CpuProfile, ProviderView, Standalone, TileBatching},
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

#[derive(Resource, Default)]
struct Scene {
    requests: EntityHashMap<(MsaaOit, Report)>,
    meshes: EntityHashMap<Option<Vec<Triangle>>>,
}
enum Route {
    Tiles(Box<Active>),
    Standalone(Standalone),
}

struct Active {
    pipelines: Arc<Pipelines>,
    work: Work,
    view: RetainedViewEntity,
    held: Vec<Transparent3d>,
}
#[derive(Resource, Default)]
struct Routes {
    pipelines: HashMap<Option<TypeId>, Arc<Pipelines>>,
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
    let Some(entities) = visible.get::<Mesh3d>() else {
        return Ok(None);
    };
    let mut ids: Vec<_> = entities
        .iter_visible()
        .filter_map(|(_, id)| scene.meshes.contains_key(&id.id()).then_some(id.id()))
        .collect();
    if ids.is_empty() {
        return Ok(None);
    }
    ids.sort_unstable();
    let started = profile.map(|_| std::time::Instant::now());
    let matrix = view
        .clip_from_world
        .unwrap_or_else(|| view.clip_from_view * view.world_from_view.to_matrix().inverse());
    let mut bins = Bins::default();
    for &id in &ids {
        bins.project(
            scene.meshes[&id]
                .as_deref()
                .ok_or(Error::UnsupportedMesh(id))?,
            matrix,
            size,
        )?;
    }
    if let (Some(profile), Some(start)) = (profile, started) {
        profile.record("cpu_project_bins", start);
    }
    if bins.tiles.is_empty() {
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
    if let Some(source) = mixed {
        // Contributions may exist outside all mesh triangles.
        bins.include(
            source
                .bounds
                .unwrap_or_else(|| URect::from_corners(UVec2::ZERO, size)),
            size,
        );
    }
    // None identifies the built-in mesh traversal. No per-view resources
    // or bounds participate in the pipeline key.
    let registration = mixed.map(|source| source.input);
    let pipelines = Arc::clone(
        routes
            .pipelines
            .entry(registration.map(|input| input.key))
            .or_insert_with(|| Arc::new(Pipelines::new(device, registration))),
    );
    // Reject a resize before allocating its replacement. All uses are on
    // one ordered queue and each frame clears the entire buffer before use.
    let output = routes
        .outputs
        .remove(&view.retained_view_entity)
        .filter(|(extent, _)| *extent == size)
        .map(|(_, buffer)| buffer);
    let work = Work::new(
        device,
        &pipelines,
        depth,
        bins,
        (budget, report.clone(), batching),
        output,
        profile,
    );
    let held = keys
        .iter()
        .filter_map(|key| phase.items.shift_remove(key))
        .collect();
    Ok(Some(Active {
        pipelines,
        work,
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
