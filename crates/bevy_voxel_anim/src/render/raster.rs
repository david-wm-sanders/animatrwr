//! Opt-in opaque compute rasterisation in the host's Core3d pass.
//! Decide ownership once per view, before either opaque submission path queues.
#[cfg(test)]
pub(in crate::render) mod audit;
mod layout;
mod pass;
mod pipelines;

use super::{BillboardBuffers, BillboardDraw, Character, characters::CharacterTable};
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
        render_resource::{PipelineCache, TextureFormat, TextureUsages, WgpuFeatures},
        renderer::{RenderDevice, RenderQueue},
        storage::GpuShaderBuffer,
        sync_world::RenderEntity,
        view::{ExtractedView, RenderVisibleEntities},
    },
};
use std::sync::atomic::Ordering::Relaxed;

/// Request the experimental Standard rasteriser on this perspective HDR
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
    /// Requires a non-empty opaque batch on common point and pose pages.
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
            && self.expected > 0
            && self.composed as usize == self.expected
            && self.billboards == 0
    }
}

#[derive(Resource, Default)]
struct Requests {
    cameras: EntityHashMap<Option<PerspectiveProjection>>,
    budget: u64,
}

type Request = (
    RenderEntity,
    &'static Projection,
    Has<crate::VoxelCameraFade>,
    Has<crate::VoxelSurfaceOpacity>,
    Has<crate::BillboardCapture>,
    Has<MainPassResolutionOverride>,
);

fn extract(
    mut requests: ResMut<Requests>,
    cameras: Extract<Query<Request, With<VoxelRasterCamera>>>,
    budget: Extract<Option<Res<VoxelRasterBudget>>>,
) {
    requests.budget = budget.as_deref().map_or(0, |b| b.0);
    requests.cameras.clear();
    for (id, projection, fade, surface, capture, scaled) in &cameras {
        let projection = match projection {
            Projection::Perspective(p) if !(fade || surface || capture || scaled) => {
                Some(p.clone())
            }
            _ => None,
        };
        requests.cameras.insert(id, projection);
    }
}

#[derive(Resource, Default)]
pub(super) struct Views {
    pipes: Option<pipelines::Pipelines>,
    states: EntityHashMap<pass::CameraPass>,
    routes: EntityHashMap<Result<(), Issue>>,
}

impl Views {
    pub(super) fn owns(&self, id: Entity) -> bool {
        self.active(id).is_some()
    }

    fn active(&self, id: Entity) -> Option<&pass::CameraPass> {
        self.routes.get(&id)?.as_ref().ok()?;
        self.states.get(&id)
    }

    pub(super) fn report(&self, id: Entity, view: &VoxelViewReport) -> Option<VoxelRasterReport> {
        let issue = self.routes.get(&id)?.err();
        let composed = self
            .active(id)
            .map_or(0, |pass| pass.composed.load(Relaxed));
        let mut report = VoxelRasterReport {
            camera: view.camera,
            generation: view.generation,
            frame: view.frame,
            expected: view.expected,
            composed,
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
    device: Res<'w, RenderDevice>,
    queue: Res<'w, RenderQueue>,
    server: Res<'w, AssetServer>,
    cache: Res<'w, PipelineCache>,
    table: Res<'w, CharacterTable>,
    draws: Query<'w, 's, &'static BillboardBuffers>,
    pages: Res<'w, RenderAssets<GpuShaderBuffer>>,
    uploads: Res<'w, Uploads>,
}
type CameraInput = (
    Entity,
    &'static ExtractedView,
    &'static ExtractedCamera,
    &'static Camera3d,
    &'static Msaa,
    &'static RenderVisibleEntities,
);

fn prepare(
    requests: Res<Requests>,
    inputs: Inputs,
    mut views: ResMut<Views>,
    mut reserved: Local<Vec<layout::Reservation>>,
    cameras: Query<CameraInput>,
) {
    let views = &mut *views;
    views.routes.clear();
    // Keep *all* outgoing resources charged through the last admission,
    // even if a previous camera already replaced or dropped its pass.
    reserved.clear();
    reserved.extend(views.states.values().map(|pass| pass.reservation));
    for (&id, p) in &requests.cameras {
        let Ok(camera) = cameras.get(id) else {
            continue;
        };
        let result = p.as_ref().ok_or(Issue::Camera).and_then(|projection| {
            views.select(&inputs, camera, projection, requests.budget, &mut reserved)
        });
        views.routes.insert(id, result);
    }
    views
        .states
        .retain(|id, _| views.routes.get(id) == Some(&Ok(())));
}

fn check_device(device: &RenderDevice) -> Result<(), Issue> {
    let limits = device.limits();
    let required = WgpuFeatures::SHADER_INT64
        | WgpuFeatures::SHADER_INT64_ATOMIC_ALL_OPS
        | WgpuFeatures::SHADER_INT64_ATOMIC_MIN_MAX
        | WgpuFeatures::SUBGROUP;
    if !device.features().contains(required)
        || limits.max_storage_buffers_per_shader_stage < 8
        || limits.max_compute_invocations_per_workgroup < 256
        || limits.max_compute_workgroup_size_x < 256
        || limits.max_compute_workgroup_size_y < 16
        || limits.max_compute_workgroup_storage_size < 8192
    {
        return Err(Issue::Device);
    }
    Ok(())
}

impl Views {
    fn select(
        &mut self,
        inputs: &Inputs,
        (id, view, camera, settings, msaa, visible): bevy::ecs::query::QueryItem<
            '_,
            '_,
            CameraInput,
        >,
        projection: &PerspectiveProjection,
        budget: u64,
        reserved: &mut Vec<layout::Reservation>,
    ) -> Result<(), Issue> {
        if camera.schedule != Core3d.intern()
            || msaa.samples() != 4
            || view.target_format != TextureFormat::Rgba16Float
            || !TextureUsages::from(settings.depth_texture_usages)
                .contains(TextureUsages::TEXTURE_BINDING)
        {
            return Err(Issue::Camera);
        }
        let device = &inputs.device;
        let limits = device.limits();
        check_device(device)?;
        let members = visible.get::<BillboardDraw>().ok_or(Issue::Subject)?;
        let Some(&(draw, _)) = members.entities_cpu_culling.first() else {
            return Err(Issue::Subject);
        };
        if !members.entities_gpu_culling.is_empty() {
            return Err(Issue::Subject);
        }
        let buffers = inputs.draws.get(draw).map_err(|_| Issue::Pending)?;
        let points = &inputs
            .pages
            .get(buffers.points.id())
            .ok_or(Issue::Pending)?
            .buffer;
        let poses = &inputs
            .pages
            .get(&buffers.poses)
            .ok_or(Issue::Pending)?
            .buffer;
        // A depth tie goes to the larger packed rank. Visibility iteration
        // order can change as the camera moves, so rank by main entity.
        let mut members = members.entities_cpu_culling.clone();
        members.sort_unstable_by_key(|&(_, main)| main);
        let mut rows = Vec::with_capacity(members.len());
        let mut counts = Vec::with_capacity(members.len());
        for (entity, _) in members {
            let b = inputs.draws.get(entity).map_err(|_| Issue::Pending)?;
            if !b.points.opaque()
                || b.points.id() != buffers.points.id()
                || b.poses != buffers.poses
            {
                return Err(Issue::Subject);
            }
            inputs
                .uploads
                .ready_page(&b.points, &inputs.pages)
                .ok_or(Issue::Pending)?;
            let row = inputs.table.extracted(entity).ok_or(Issue::Pending)?;
            let slot = row.packed_pose_palette_bias & super::POSE_SLOT_MASK;
            if row.point_offset != b.points.point_offset()
                || u64::from(slot) >= poses.size() / size_of::<crate::poses::Pose>() as u64
            {
                return Err(Issue::Pending);
            }
            counts.push(u32::try_from(b.points.point_count()).map_err(|_| Issue::Extent)?);
            rows.push(row);
        }
        let reservation = layout::Reservation::estimate(
            view.viewport,
            camera.physical_target_size.ok_or(Issue::Extent)?,
            &counts,
            [points, poses].map(|b| (b.id(), b.size())),
            &limits,
        )?;
        let replace = self
            .states
            .get(&id)
            .is_none_or(|old| old.reservation != reservation);
        let charged = layout::charge(
            reserved
                .iter()
                .copied()
                .chain(replace.then_some(reservation)),
            budget,
        )?;
        let pipes = self
            .pipes
            .get_or_insert_with(|| pipelines::Pipelines::queue(&inputs.cache, &inputs.server));
        let ready = pipes
            .ready(&inputs.cache, &reservation.layout)
            .ok_or_else(|| pipes.unavailable(&inputs.cache))?;
        if replace {
            debug!(
                "Standard raster camera {id:?}: {} actors, {} points, {charged} bytes including shared pages and replacements",
                reservation.layout.actors, reservation.layout.points
            );
            reserved.push(reservation);
            self.states.insert(
                id,
                pass::CameraPass::new(device, reservation, [points.clone(), poses.clone()], ready),
            );
        } else if let Some(pass) = self.states.get_mut(&id) {
            pass.ready = ready;
        }
        let pass = self.states.get_mut(&id).ok_or(Issue::Pending)?;
        pass.composed.store(0, Relaxed);
        pass.update(&inputs.queue, view, projection, &rows, &counts);
        Ok(())
    }
}

pub(super) fn register(app: &mut App) {
    app.sub_app_mut(RenderApp)
        .init_resource::<Requests>()
        .init_gpu_resource::<Views>()
        .add_systems(ExtractSchedule, extract)
        .add_systems(
            Render,
            prepare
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
    use super::*;

    #[test]
    fn strict_report_requires_every_member_and_no_fallback() {
        let good = VoxelRasterReport {
            camera: Entity::PLACEHOLDER,
            generation: 1,
            frame: 1,
            expected: 3,
            composed: 3,
            billboards: 0,
            fallback: None,
            issue: None,
        };
        assert!(good.matches_request());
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
