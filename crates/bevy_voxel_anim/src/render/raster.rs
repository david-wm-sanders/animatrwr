//! Opt-in opaque compute rasterisation in the host's Core3d pass.
//! Decide ownership once per view, before either opaque submission path queues.
mod appearance;
#[cfg(test)]
pub(in crate::render) mod audit;
mod capacity;
pub(crate) use appearance::PointEffect;
use appearance::StyledRow;
pub(super) mod fades;
mod groups;
#[cfg(test)]
mod independent;
#[cfg(test)]
#[cfg(feature = "static-cloud")]
mod mixed;
use groups::{Groups, Source};
mod layout;
mod pass;
mod pipelines;
use super::registry;
#[cfg(feature = "static-cloud")]
pub(super) mod static_cloud;
#[cfg(feature = "static-cloud")]
use super::static_cloud as fixed;

use super::{BillboardBuffers, BillboardDraw, GpuCloudInstance, instances::CloudInstanceTable};
use crate::{VoxelPath, VoxelViewReport, point_pool::Uploads};
use VoxelRasterIssue as Issue;
use bevy::{
    camera::MainPassResolutionOverride,
    core_pipeline::{
        core_3d::{main_opaque_pass_3d, main_transparent_pass_3d},
        schedule::{Core3d, Core3dSystems},
    },
    ecs::{entity::EntityHashMap, schedule::ScheduleLabel, system::SystemParam},
    pbr::main_transmissive_pass_3d,
    prelude::*,
    render::{
        Extract, ExtractSchedule, GpuResourceAppExt, Render, RenderApp, RenderSystems,
        camera::ExtractedCamera,
        render_asset::RenderAssets,
        render_resource::{PipelineCache, TextureFormat, TextureUsages, WgpuFeatures, WgpuLimits},
        renderer::{RenderDevice, RenderQueue},
        storage::GpuShaderBuffer,
        sync_world::RenderEntity,
        view::{ExtractedView, RenderVisibleEntities},
    },
};
use registry::{LayoutId, MatrixPose, Registry, Vanilla};
use std::sync::atomic::Ordering::Relaxed;

/// Request the Standard compute rasteriser on this perspective HDR
/// camera. Requires 4× MSAA, sampleable depth and a [`VoxelRasterBudget`].
#[derive(Component, Default)]
pub struct VoxelRasterCamera;

/// Aggregate byte allowance for requested views, including shared input
/// pages, target estimates and overlapping replacements. No implicit budget.
#[derive(Resource, Clone, Copy)]
pub struct VoxelRasterBudget(pub u64);

/// Reason a camera request could not produce a complete Standard frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoxelRasterIssue {
    /// Unsupported view, format, projection or surface effect.
    Camera,
    /// Missing GPU capabilities.
    Device,
    /// Requires supported geometry and a compatible deformation for every visible draw.
    Subject,
    /// Invalid viewport or point range.
    Extent,
    /// A binding exceeds the device's limit.
    Binding,
    /// A dispatch exceeds the device's limit.
    Dispatch,
    /// Host allowance missing or exceeded.
    Budget,
    /// Waiting for shaders or resident inputs.
    Pending,
    /// Bevy reported a shader processing or creation error.
    Pipeline,
    /// Submission did not match the selected route.
    Incomplete,
}

/// One explicit camera request. A queued pipeline alone cannot satisfy it.
#[derive(Clone, Copy, Debug)]
pub struct VoxelRasterReport {
    /// Main-world camera.
    pub camera: Entity,
    /// Render device generation.
    pub generation: u64,
    /// Frame within this generation.
    pub frame: u64,
    /// Visible members before route selection.
    pub expected: usize,
    /// Members recorded by the late composite.
    pub composed: u32,
    /// Visible actors excluded by proximity before binning.
    pub hidden: usize,
    /// Actors submitted as independent surfaces, included in composed.
    pub partial: usize,
    /// Members submitted by ordinary draws.
    pub billboards: usize,
    /// Completed ordinary path when the request fell back.
    pub fallback: Option<VoxelPath>,
    /// Reason for fallback or incomplete composition.
    pub issue: Option<Issue>,
}
impl VoxelRasterReport {
    /// Strict samples require one composite and no duplicate geometry.
    pub fn matches_request(&self) -> bool {
        self.issue.is_none()
            && self.fallback.is_none()
            && (self.expected > 0 || self.hidden > 0)
            && self.partial <= self.expected
            && self.composed as usize == self.expected
            && self.billboards == 0
    }
}

#[derive(Resource, Default)]
struct Requests {
    effects: EntityHashMap<PointEffect>,
    cameras: EntityHashMap<bool>,
    budget: u64,
}

type Request = (
    RenderEntity,
    &'static Projection,
    Has<crate::VoxelSurfaceOpacity>,
    Has<crate::BillboardCapture>,
    Has<MainPassResolutionOverride>,
);

fn extract(
    mut requests: ResMut<Requests>,
    cameras: Extract<Query<Request, With<VoxelRasterCamera>>>,
    effects: Extract<Query<(RenderEntity, &PointEffect), With<BillboardDraw>>>,
    budget: Extract<Option<Res<VoxelRasterBudget>>>,
) {
    requests.budget = budget.as_deref().map_or(0, |b| b.0);
    requests.cameras.clear();
    requests.effects.clear();
    requests
        .effects
        .extend(effects.iter().map(|(e, fx)| (e, *fx)));
    for (id, projection, surface, capture, scaled) in &cameras {
        let projection =
            matches!(projection, Projection::Perspective(_)) && !(surface || capture || scaled);
        requests.cameras.insert(id, projection);
    }
}

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
struct PipelineKey {
    effects: bool,
    layout: LayoutId,
    adaptive: bool,
    routing: &'static [&'static str],
}

#[derive(Resource, Default)]
pub(super) struct Views {
    #[cfg(test)]
    full_private: bool,
    #[cfg(test)]
    reverse_groups: bool,
    #[cfg(test)]
    test_group_limit: Option<u32>,
    #[cfg(test)]
    test_routing: Option<&'static [&'static str]>,
    #[cfg(test)]
    test_flat: Option<pipelines::Pipelines>,
    #[cfg(any(test, feature = "visibility-probe"))]
    capacity_override: Option<capacity::Policy>,
    pipes: bevy::platform::collections::HashMap<PipelineKey, pipelines::Pipelines>,
    shared: pipelines::SharedStages,
    states: EntityHashMap<Layers>,
    routes: EntityHashMap<Result<(), Issue>>,
}

#[derive(Default)]
struct Layers {
    glow: Option<super::glow::Pass>,
    private_ids: Vec<Entity>,
    passes: Vec<pass::CameraPass>,
    hidden: usize,
    partial: usize,
}

/// Require adaptive lists in a supervised comparison, even if the device
/// would normally select fixed capacity. Unsupported requests report Device.
#[cfg(feature = "visibility-probe")]
pub fn enable_adaptive_tile_trial(render_app: &mut bevy::app::SubApp) {
    use bevy::render::{RenderStartup, init_gpu_resource};
    render_app.add_systems(
        RenderStartup,
        (|mut views: ResMut<Views>| views.capacity_override = Some(capacity::Policy::Adaptive))
            .after(init_gpu_resource::<Views>),
    );
}

/// Require completed, in-capacity feedback for every pass after a serial drain.
#[cfg(feature = "visibility-probe")]
pub fn adaptive_tiles_fit(render_world: &World, view: Entity) -> bool {
    render_world
        .resource::<Views>()
        .active(view)
        .is_some_and(|layers| {
            !layers.passes.is_empty()
                && layers.passes.iter().all(|pass| {
                    pass.feedback
                        .as_ref()
                        .and_then(capacity::Feedback::completed)
                        .is_some_and(|demand| demand <= pass.reservation.layout.ids)
                })
        })
}

impl Views {
    pub(super) fn owns(&self, id: Entity) -> bool {
        self.active(id).is_some()
    }

    fn active(&self, id: Entity) -> Option<&Layers> {
        self.routes.get(&id)?.as_ref().ok()?;
        self.states.get(&id)
    }

    pub(super) fn report(&self, id: Entity, view: &VoxelViewReport) -> Option<VoxelRasterReport> {
        let issue = self.routes.get(&id)?.err();
        let layers = self.active(id);
        let composed = layers
            .into_iter()
            .flat_map(|l| &l.passes)
            .map(|pass| pass.composed.load(Relaxed))
            .sum();
        let hidden = layers.map_or(0, |l| l.hidden);
        let partial = layers.map_or(0, |l| l.partial);
        let mut report = VoxelRasterReport {
            camera: view.camera,
            generation: view.generation,
            frame: view.frame,
            expected: view.expected,
            composed,
            hidden,
            partial,
            billboards: view.submitted(),
            fallback: view.active(),
            issue,
        };
        if issue.is_none() && !report.matches_request() {
            report.issue = Some(Issue::Incomplete);
        }
        Some(report)
    }
}

#[derive(SystemParam)]
struct Inputs<'w, 's> {
    requests: Res<'w, Requests>,
    providers: Query<'w, 's, &'static fades::Pages>,
    pool: Res<'w, fades::Pool>,
    selection: Res<'w, super::glow::Selection>,
    outlines: Res<'w, crate::VoxelOutlineSettings>,
    device: Res<'w, RenderDevice>,
    queue: Res<'w, RenderQueue>,
    server: Res<'w, AssetServer>,
    cache: Res<'w, PipelineCache>,
    table: Res<'w, CloudInstanceTable>,
    draws: Query<'w, 's, &'static BillboardBuffers>,
    pages: Res<'w, RenderAssets<GpuShaderBuffer>>,
    uploads: Res<'w, Uploads>,
    registry: Res<'w, Registry>,
    #[cfg(test)]
    independent: Option<Res<'w, independent::Arms>>,
    #[cfg(all(test, feature = "static-cloud"))]
    fixture: Option<Res<'w, mixed::Fixture>>,
    #[cfg(feature = "static-cloud")]
    statics: Option<Res<'w, fixed::Clouds>>,
    #[cfg(feature = "static-cloud")]
    static_uploads: Option<Res<'w, fixed::Uploads>>,
    fades: Option<Res<'w, super::surface::Requests>>,
}
struct Subject<'a> {
    source: Source<'a>,
    row: GpuCloudInstance,
    count: u32,
}
struct Partition<'a> {
    sources: Vec<Source<'a>>,
    selection: super::glow::Owners,
    rows: Vec<StyledRow>,
    counts: Vec<u32>,
    private: Vec<(Entity, Subject<'a>, f32, PointEffect)>,
    hidden: usize,
}
impl Inputs<'_, '_> {
    fn subject(
        &self,
        member: (Entity, bevy::render::sync_world::MainEntity),
    ) -> Result<Subject<'_>, Issue> {
        let entity = member.0;
        #[cfg(test)]
        let main = member.1.id();
        #[cfg(all(test, feature = "static-cloud"))]
        if let Some(fixture) = &self.fixture
            && let Some(subject) = fixture.subject(main)
        {
            return Ok(subject);
        }
        #[cfg(feature = "static-cloud")]
        if let Some(clouds) = self
            .statics
            .as_ref()
            .filter(|c| c.members.contains(&entity))
        {
            return self.static_subject(clouds.ready.get(&entity).ok_or(Issue::Subject)?);
        }
        #[cfg(test)]
        if let Some(arms) = &self.independent {
            return arms.subject(self, main);
        }
        let b = self.draws.get(entity).map_err(|_| Issue::Pending)?;
        if !b.points.opaque() {
            return Err(Issue::Subject);
        }
        self.uploads
            .ready_page(&b.points, &self.pages)
            .ok_or(Issue::Pending)?;
        let points = &self.pages.get(b.points.id()).ok_or(Issue::Pending)?.buffer;
        let poses = &self.pages.get(&b.poses).ok_or(Issue::Pending)?.buffer;
        let row = self.table.extracted(entity).ok_or(Issue::Pending)?;
        if row.point_offset != b.points.point_offset() {
            return Err(Issue::Pending);
        }
        let slot = row.packed_pose_palette_bias & super::POSE_SLOT_MASK;
        let layout = self.registry.get::<Vanilla>().ok_or(Issue::Pipeline)?;
        let id = layout
            .bind(
                &b.points,
                MatrixPose {
                    slot: u16::try_from(slot).map_err(|_| Issue::Subject)?,
                    active: bevy_rwr_assets::MAX_BONES,
                    bytes: poses.size(),
                },
            )
            .map_err(|_| Issue::Pending)?;
        Ok(Subject {
            source: Source {
                id,
                pages: [points, poses].into(),
            },
            row,
            count: u32::try_from(b.points.point_count()).map_err(|_| Issue::Extent)?,
        })
    }

    fn batch(&self, id: Entity, visible: &RenderVisibleEntities) -> Result<Partition<'_>, Issue> {
        let members = visible.get::<BillboardDraw>().ok_or(Issue::Subject)?;
        if members.entities_cpu_culling.is_empty() || !members.entities_gpu_culling.is_empty() {
            return Err(Issue::Subject);
        }
        // A depth tie goes to the larger packed rank. Visibility iteration
        // order can change as the camera moves, so rank by main entity.
        let mut members = members.entities_cpu_culling.clone();
        members.sort_unstable_by_key(|&(_, main)| main);
        let factors: EntityHashMap<f32> = self
            .fades
            .as_ref()
            .into_iter()
            .flat_map(|f| f.factors(id))
            .collect();
        let mut sources = Vec::with_capacity(members.len());
        let mut hidden = 0;
        let mut private = Vec::new();
        let mut selection = default();
        let mut rows = Vec::with_capacity(members.len());
        let mut counts = Vec::with_capacity(members.len());
        for member in members {
            let entity = member.0;
            let subject = self.subject(member)?;
            let effect = self
                .requests
                .effects
                .get(&entity)
                .copied()
                .unwrap_or_default();
            effect.validate(&subject.row, subject.source.pages.poses.is_some())?;
            match factors.get(&entity).copied().unwrap_or(1.) {
                0. => hidden += 1,
                alpha if alpha < 1. || effect.band.is_some() => {
                    private.push((entity, subject, alpha, effect));
                    self.selection.consider(
                        &mut selection,
                        entity,
                        super::glow::Surface::Fading(alpha),
                    );
                }
                _ => {
                    let slot = u32::try_from(rows.len()).map_err(|_| Issue::Extent)?;
                    self.selection.consider(
                        &mut selection,
                        entity,
                        super::glow::Surface::Opaque(slot),
                    );
                    sources.push(subject.source);
                    counts.push(subject.count);
                    rows.push((subject.row, effect));
                }
            }
        }

        if let Some(&issue) = self.pool.rejected.get(&id) {
            return Err(issue);
        }
        match self.providers.get(id) {
            Ok(pages) if !pages.matches(private.iter().map(|(draw, _, a, _)| (*draw, *a))) => {
                return Err(Issue::Incomplete);
            }
            Err(_) if private.len() > 1 => return Err(Issue::Subject),
            _ => {}
        }
        Ok(Partition {
            sources,
            selection,
            rows,
            counts,
            private,
            hidden,
        })
    }
}
type CameraInput = (
    Entity,
    &'static ExtractedView,
    &'static ExtractedCamera,
    &'static Camera3d,
    &'static Msaa,
    &'static RenderVisibleEntities,
    Option<&'static crate::BillboardCapture>,
);

fn prepare(
    inputs: Inputs,
    mut views: ResMut<Views>,
    mut reserved: Local<Vec<layout::Reservation>>,
    cameras: Query<CameraInput>,
) {
    let requests = &inputs.requests;
    let views = &mut *views;
    views.routes.clear();
    if requests.cameras.is_empty() && views.states.is_empty() {
        return;
    }
    // Keep *all* outgoing resources charged through the last admission,
    // even if a previous camera already replaced or dropped its pass.
    reserved.clear();
    reserved.extend(
        views
            .states
            .values()
            .flat_map(|l| &l.passes)
            .flat_map(pass::CameraPass::reservations),
    );
    let limits = inputs.device.limits();
    #[cfg(test)]
    let limits = WgpuLimits {
        max_compute_workgroups_per_dimension: views
            .test_group_limit
            .unwrap_or(u32::MAX)
            .min(limits.max_compute_workgroups_per_dimension),
        ..limits
    };
    for (&id, p) in &requests.cameras {
        let Ok(camera) = cameras.get(id) else {
            continue;
        };
        let result = if *p {
            views.select(
                &inputs,
                camera,
                &limits,
                requests.budget.saturating_sub(inputs.pool.charged),
                &mut reserved,
            )
        } else {
            Err(Issue::Camera)
        };
        views.routes.insert(id, result);
    }
    views
        .states
        .retain(|id, _| views.routes.get(id) == Some(&Ok(())));
}

fn check_device(
    features: WgpuFeatures,
    limits: &WgpuLimits,
    storage_buffers: u32,
) -> Result<(), Issue> {
    let required = WgpuFeatures::SHADER_INT64
        | WgpuFeatures::SHADER_INT64_ATOMIC_ALL_OPS
        | WgpuFeatures::SHADER_INT64_ATOMIC_MIN_MAX
        | WgpuFeatures::SUBGROUP;
    if !features.contains(required)
        || limits.max_storage_buffers_per_shader_stage < storage_buffers
        || limits.max_compute_invocations_per_workgroup < 256
        || limits.max_compute_workgroup_size_x < 256
        || limits.max_compute_workgroup_size_y < 16
        || limits.max_compute_workgroup_storage_size < 8192
    {
        return Err(Issue::Device);
    }
    Ok(())
}

fn check_camera(
    camera: &ExtractedCamera,
    view: &ExtractedView,
    settings: &Camera3d,
    msaa: Msaa,
) -> Result<(), Issue> {
    if camera.schedule != Core3d.intern()
        || msaa.samples() != 4
        || view.target_format != TextureFormat::Rgba16Float
        || !TextureUsages::from(settings.depth_texture_usages)
            .contains(TextureUsages::TEXTURE_BINDING)
    {
        return Err(Issue::Camera);
    }
    Ok(())
}

impl Views {
    #[cfg(test)]
    fn install_route(&mut self, id: LayoutId, pipes: pipelines::Pipelines) {
        self.pipes.insert(
            PipelineKey {
                layout: id,
                effects: false,
                adaptive: true,
                routing: self.test_routing.unwrap(),
            },
            pipes,
        );
    }

    fn select(
        &mut self,
        inputs: &Inputs,
        (id, view, camera, settings, msaa, visible, capture): bevy::ecs::query::QueryItem<
            '_,
            '_,
            CameraInput,
        >,
        limits: &WgpuLimits,
        budget: u64,
        reserved: &mut Vec<layout::Reservation>,
    ) -> Result<(), Issue> {
        check_camera(camera, view, settings, *msaa)?;
        let device = &inputs.device;
        let routing = pipelines::REGIONAL_64;
        #[cfg(test)]
        let routing = self.test_routing.unwrap_or(routing);
        let policy =
            capacity::Policy::for_device(limits.max_storage_buffers_per_shader_stage, routing);
        #[cfg(any(test, feature = "visibility-probe"))]
        let policy = self.capacity_override.unwrap_or(policy);
        let adaptive = policy != capacity::Policy::Fixed;
        check_device(
            device.features(),
            limits,
            pipelines::required_storage_buffers(adaptive, routing),
        )?;
        let batch = inputs.batch(id, visible)?;
        let selection = batch.owners(capture);
        // Admit the complete view before suppressing ordinary draws. Reuse
        // each allocation when dimensions, pages and work counts are stable.
        let layers = self.states.entry(id).or_default();
        layers.begin(&batch, adaptive);
        let mut used = 0;
        for (i, (rows, counts, sources, alpha)) in batch.passes().enumerate() {
            let fade = alpha.is_some();
            let mut layout =
                layout::Layout::for_route(view.viewport.zw(), &counts, limits, routing)?;
            let mut groups = Groups::plan(&sources, &counts, &mut layout, limits)?;
            let source = sources[0].pages;
            let key = PipelineKey {
                layout: sources[0].id,
                effects: rows.iter().any(|(_, e)| *e != PointEffect::default()),
                adaptive,
                routing,
            };
            let role = adaptive.then_some(fade);
            let previous = layers.matching(i, role);
            let old = previous.as_ref().map(|p| p.reservation);
            layout.ids = policy.choose(&layout, previous)?;
            #[cfg(test)]
            let selector = self.test_flat.as_ref().map(|_| layers.selector(i, role));
            let target = camera.physical_target_size.ok_or(Issue::Extent)?;
            let pages = source.map(|b| (b.id(), b.size()));
            let estimate = |l| {
                let r = layout::Reservation::with_layout(view.viewport, target, l, pages, limits)?;
                Ok(if i == 0 { r } else { r.follower() })
            };
            groups.reserve_inputs(|| estimate(layout), limits, reserved)?;
            let (reservation, extra) =
                capacity::admit(layout, old, adaptive, reserved, budget, estimate)?;
            let pipes = Self::pipeline(&mut self.pipes, &mut self.shared, key, inputs);
            // Both routes scan the full reservation. Flat uses the first
            // non-fine header as its global bin and leaves the rest empty.
            #[cfg(test)]
            let pipes = match (&self.test_flat, selector) {
                (Some(flat), Some(s)) if !s.regional => flat,
                _ => pipes,
            };
            let mut ready = pipes
                .ready(&inputs.cache, &reservation.layout, fade)
                .ok_or_else(|| pipes.unavailable(&inputs.cache))?;
            groups.producers(
                &mut ready,
                &reservation.layout,
                #[cfg(test)]
                self.reverse_groups,
                |id, part| {
                    let p = Self::pipeline(
                        &mut self.pipes,
                        &mut self.shared,
                        PipelineKey { layout: id, ..key },
                        inputs,
                    );
                    p.ready(&inputs.cache, part, false)
                        .ok_or_else(|| p.unavailable(&inputs.cache))
                },
            )?;
            if old != Some(reservation) {
                debug!(
                    "Standard raster camera {id:?}: {} actors, {} points, {} tile IDs, {} new private bytes",
                    layout.actors, layout.points, reservation.layout.ids, extra.private
                );
                reserved.push(extra);
            }
            layers.install(i, device, source, ready, reservation, role);
            let pass = &mut layers.passes[i];
            pass.groups = groups;
            #[cfg(test)]
            if let Some(feedback) = &mut pass.feedback {
                feedback.selector = selector.map(|s| (s, layout.tiles.element_product()));
            }
            let outlines = capture.and_then(|c| c.outlines).unwrap_or(*inputs.outlines);
            pass.prepare_opacity(&inputs.queue, alpha);
            let owners = (!fade).then_some(selection);
            pass.update(&inputs.queue, view, &rows, &counts, outlines, owners);
            used += 1;
        }
        layers.passes.truncate(used);
        let bounds = inputs.fades.as_deref();
        #[cfg(test)]
        let bounds = bounds.filter(|_| !self.full_private);
        let pages = inputs.providers.get(id).ok();
        layers.prepare_contours(inputs, view, selection, bounds, pages);
        Ok(())
    }
}

type PassInputs<'a> = (Vec<StyledRow>, Vec<u32>, Vec<Source<'a>>, Option<f32>);
impl<'a> Partition<'a> {
    fn owners(&self, capture: Option<&crate::BillboardCapture>) -> super::glow::Owners {
        capture.map_or(self.selection, |photo| match self.private.as_slice() {
            [(draw, _, alpha, _)] if self.rows.is_empty() => {
                super::glow::Owners::private_photograph(photo, *draw, *alpha)
            }
            _ => super::glow::Owners::photograph(photo, 0),
        })
    }

    fn passes(self) -> impl Iterator<Item = PassInputs<'a>> {
        let opaque =
            (!self.rows.is_empty()).then_some((self.rows, self.counts, self.sources, None));
        let fading = self.private.into_iter().map(|(_, subject, alpha, effect)| {
            (
                vec![(subject.row, effect)],
                vec![subject.count],
                vec![subject.source],
                Some(alpha),
            )
        });
        opaque.into_iter().chain(fading)
    }
}

impl Layers {
    fn begin(&mut self, batch: &Partition, adaptive: bool) {
        // Keep the private scratch at the front when the opaque batch disappears.
        if adaptive
            && batch.rows.is_empty()
            && !batch.private.is_empty()
            && self.passes.len() >= 2
            && self.passes[0].feedback.as_ref().is_some_and(|f| !f.fade)
        {
            self.passes.rotate_left(1);
        }
        self.hidden = batch.hidden;
        self.partial = batch.private.len();
        self.private_ids.clear();
        self.private_ids.extend(batch.private.iter().map(|p| p.0));
    }

    fn prepare_contours(
        &mut self,
        inputs: &Inputs,
        view: &ExtractedView,
        selection: super::glow::Owners,
        bounds: Option<&super::surface::Requests>,
        pages: Option<&fades::Pages>,
    ) {
        self.glow = inputs.selection.prepare(
            self.glow.take(),
            view,
            selection,
            false,
            pages,
            (&inputs.device, &inputs.queue, &inputs.server, &inputs.cache),
        );
        if let Some(glow) = &mut self.glow {
            glow.order(self.private_ids.iter().copied());
        }
        let full = URect::from_corners(UVec2::ZERO, view.viewport.zw());
        let first_private = self.passes.len() - self.partial;
        let (opaque, private) = self.passes.split_at_mut(first_private);
        for pass in opaque {
            pass.prepare_contours(&inputs.queue, view.viewport, full, UVec4::ZERO);
        }
        for (i, (pass, &draw)) in private.iter_mut().zip(&self.private_ids).enumerate() {
            let rect = bounds.map_or(full, |fades| {
                super::standard::private_contours(view, draw, fades, self.glow.as_ref())
            });
            pass.prepare_contours(
                &inputs.queue,
                view.viewport,
                rect,
                pages.map_or_default(|p| p.page(i)),
            );
        }
    }

    #[cfg(test)]
    fn selector(&mut self, i: usize, role: Option<bool>) -> capacity::Selector {
        self.matching(i, role)
            .and_then(|p| p.feedback.as_ref()?.selector)
            .map_or_default(|(s, _)| s)
    }

    fn matching(&mut self, i: usize, role: Option<bool>) -> Option<&mut pass::CameraPass> {
        self.passes
            .get_mut(i)
            .filter(|p| p.feedback.as_ref().map(|f| f.fade) == role)
    }

    fn install(
        &mut self,
        i: usize,
        device: &RenderDevice,
        pages: layout::Pages<&bevy::render::render_resource::Buffer>,
        ready: pipelines::Ready,
        reservation: layout::Reservation,
        role: Option<bool>,
    ) {
        let old = self.matching(i, role).map(|p| p.reservation);
        let layout = reservation.layout;
        if old.is_none_or(|r| !reservation.same_scratch(r)) {
            let reuse = role.is_some() && old.is_some_and(|r| r.layout.ids == layout.ids);
            let ids = reuse.then(|| self.passes[i].buffers[&pipelines::Slot::Ids].clone());
            let feedback = if reuse {
                self.passes[i].feedback.take()
            } else {
                role.map(|fade| capacity::Feedback::new(device, fade))
            };
            let pass = pass::CameraPass::new(
                device,
                reservation,
                pages.map(Clone::clone),
                ready,
                ids,
                feedback,
                // Rebuilding pass zero can leave later passes in place. Keep
                // their common planes across different source pages.
                self.passes
                    .first()
                    .filter(|p| p.reservation.size == reservation.size),
            );
            if let Some(old) = self.passes.get_mut(i) {
                *old = pass;
            } else {
                self.passes.push(pass);
            }
        } else {
            let pass = &mut self.passes[i];
            if pass.reservation.layout.ids != reservation.layout.ids {
                pass.buffers.insert(
                    pipelines::Slot::Ids,
                    pass::CameraPass::allocate_ids(device, layout.ids),
                );
                pass.feedback = role.map(|fade| capacity::Feedback::new(device, fade));
            }
            // Rotation can transfer the shared charge without changing any buffers.
            pass.reservation = reservation;
            pass.ready = ready;
        }
    }
}

pub(super) fn register(app: &mut App) {
    app.sub_app_mut(RenderApp)
        .init_resource::<Requests>()
        .init_gpu_resource::<Views>()
        .init_gpu_resource::<fades::Pool>()
        .add_systems(ExtractSchedule, extract)
        .add_systems(
            Render,
            (fades::prepare, prepare)
                .chain()
                .in_set(RenderSystems::Queue)
                .after(RenderSystems::QueueMeshes)
                .before(super::queue::queue_billboards),
        )
        .add_systems(
            Core3d,
            pass::compose
                .after(main_opaque_pass_3d)
                .before(main_transmissive_pass_3d)
                .before(main_transparent_pass_3d)
                .in_set(Core3dSystems::MainPass),
        );
}

#[cfg(test)]
mod tests {
    mod admission;
    mod coverage;
    mod culling;
    mod effects;
    mod ghosts;
    mod plugin;
    mod scale;
    mod subgroups;
    use super::*;

    #[test]
    fn packed_and_subgroup_requirements_are_independent() {
        let required = WgpuFeatures::SHADER_INT64
            | WgpuFeatures::SHADER_INT64_ATOMIC_ALL_OPS
            | WgpuFeatures::SHADER_INT64_ATOMIC_MIN_MAX
            | WgpuFeatures::SUBGROUP;
        let limits = WgpuLimits::default();
        assert_eq!(check_device(required, &limits, 8), Ok(()));
        for feature in required.iter() {
            assert_eq!(
                check_device(required - feature, &limits, 8),
                Err(Issue::Device),
                "{feature:?}"
            );
        }
    }

    #[test]
    fn ultra_selects_capacity_before_checking_shader_bindings() {
        use capacity::Policy;
        let routing = pipelines::REGIONAL_64;
        for (buffers, expected) in [
            (7, Err(Issue::Device)),
            (8, Ok(Policy::Fixed)),
            (9, Ok(Policy::Adaptive)),
            (16, Ok(Policy::Adaptive)),
        ] {
            let limits = WgpuLimits {
                max_storage_buffers_per_shader_stage: buffers,
                ..default()
            };
            let policy = Policy::for_device(buffers, routing);
            let required = pipelines::required_storage_buffers(policy != Policy::Fixed, routing);
            assert_eq!(
                check_device(WgpuFeatures::all(), &limits, required).map(|()| policy),
                expected
            );
            let layout = layout::Layout::new(UVec2::new(1920, 1080), &[577_013], &limits).unwrap();
            if let Ok(policy) = expected {
                assert_eq!(
                    policy.choose(&layout, None).unwrap(),
                    if buffers == 8 { 36_928_832 } else { 2_308_052 }
                );
            }
        }
    }

    #[test]
    fn regional_recovery_alone_needs_a_ninth_storage_buffer() {
        let mut limits = WgpuLimits {
            max_storage_buffers_per_shader_stage: 8,
            ..default()
        };
        let check = |limits: &WgpuLimits, adaptive, routing: &[&str]| {
            check_device(
                WgpuFeatures::all(),
                limits,
                pipelines::required_storage_buffers(adaptive, routing),
            )
        };
        assert_eq!(check(&limits, false, pipelines::REGIONAL_64), Ok(()));
        assert_eq!(check(&limits, true, &[]), Ok(()));
        assert_eq!(
            check(&limits, true, pipelines::REGIONAL_64),
            Err(Issue::Device)
        );
        limits.max_storage_buffers_per_shader_stage = 9;
        assert_eq!(check(&limits, true, pipelines::REGIONAL_64), Ok(()));
    }

    #[test]
    fn strict_report_requires_every_member_and_no_fallback() {
        let good = VoxelRasterReport {
            camera: Entity::PLACEHOLDER,
            generation: 1,
            frame: 1,
            expected: 3,
            hidden: 0,
            partial: 0,
            composed: 3,
            billboards: 0,
            fallback: None,
            issue: None,
        };
        assert!(good.matches_request());
        let fallback = VoxelRasterReport {
            expected: 1,
            composed: 0,
            billboards: 1,
            fallback: Some(VoxelPath::VertexDirect),
            issue: Some(Issue::Pending),
            ..good
        };
        assert!(!fallback.matches_request());
        assert!(
            !VoxelRasterReport {
                composed: 1,
                ..fallback
            }
            .matches_request()
        );
        for bad in [
            VoxelRasterReport {
                composed: 2,
                ..good
            },
            VoxelRasterReport {
                composed: 4,
                ..good
            },
            VoxelRasterReport {
                expected: 0,
                composed: 0,
                ..good
            },
            VoxelRasterReport {
                billboards: 1,
                ..good
            },
            VoxelRasterReport {
                fallback: Some(VoxelPath::ComputeDirect),
                ..good
            },
            VoxelRasterReport {
                issue: Some(Issue::Pending),
                ..good
            },
        ] {
            assert!(!bad.matches_request());
        }
    }
}
