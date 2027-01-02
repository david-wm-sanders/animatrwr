//! Inspect only after the supervised host drains submitted work. Keep
//! identifiers and byte counts, never handles that would extend lifetimes.
use super::{Views, layout, pipelines::Slot};
use bevy::{
    prelude::*,
    render::{RenderApp, init_gpu_resource, render_resource::BufferId, renderer::RenderDevice},
};
use std::collections::{HashMap, HashSet};

/// An unmarked host must never queue raster pipelines or own a dispatch.
pub fn assert_unused(app: &App) {
    let views = app.sub_app(RenderApp).world().resource::<Views>();
    assert!(views.pipes.is_empty());
    assert!(views.routes.is_empty());
    assert!(views.states.is_empty());
}

/// Per-pass scratch, counting shared planes once and excluding inputs and camera targets.
pub fn scratch_bytes(app: &App, camera: Entity) -> Vec<u64> {
    let views = app.sub_app(RenderApp).world().resource::<Views>();
    let mut seen = HashSet::new();
    views
        .active(camera)
        .unwrap()
        .passes
        .iter()
        .map(|pass| {
            pass.buffers
                .iter()
                .filter(|(slot, _)| !matches!(slot, Slot::Points | Slot::Poses))
                .filter(|(_, buffer)| seen.insert(buffer.id()))
                .map(|(_, buffer)| buffer.size())
                .sum()
        })
        .collect()
}

#[derive(Debug, Clone, Copy)]
pub struct Allocation {
    pub pages: [BufferId; 2],
    pub output: BufferId,
    /// Adaptive pass zero retains these allocations on a same-capacity resize.
    pub reusable_ids: u64,
    pub scratch: u64,
    pub attachments: u64,
}

pub struct Inventory {
    pub cameras: HashMap<Entity, Allocation>,
    pub estimate: u64,
    pub shared: u64,
}

pub fn inspect(app: &App, label: &str) -> Inventory {
    let world = app.sub_app(RenderApp).world();
    let device = world.resource::<RenderDevice>();
    device.poll(gpu_benchmark::readback_wait()).unwrap();
    let views = world.resource::<Views>();
    let mut inputs = HashMap::new();
    let mut outputs = HashSet::new();
    let mut cameras = HashMap::new();
    let mut scratch = 0;
    let mut attachments = 0;
    for (&id, layers) in &views.states {
        let mut seen = HashSet::new();
        for (i, pass) in layers.passes.iter().enumerate() {
            assert!(views.owns(id));
            let r = pass.reservation;
            for page in pass.reservations().map(|r| r.inputs) {
                inputs.insert(page.points.0, page.points.1);
                if let Some((id, bytes)) = page.poses {
                    inputs.insert(id, bytes);
                }
            }
            let pages = [
                r.inputs.points.0,
                r.inputs.poses.unwrap_or(r.inputs.points).0,
            ];
            let output = pass.buffers[&Slot::Output].id();
            let owner = i == 0;
            if owner {
                assert!(outputs.insert(output));
            } else {
                for slot in [Slot::Scene, Slot::Raw, Slot::Output] {
                    assert_eq!(
                        pass.buffers[&slot].id(),
                        layers.passes[0].buffers[&slot].id()
                    );
                }
            }
            let private = u64::from(pass.feedback.is_some()) * super::capacity::FEEDBACK_BYTES
                + pass
                    .buffers
                    .values()
                    .filter(|b| !pages.contains(&b.id()) && seen.insert(b.id()))
                    .map(|b| b.size())
                    .sum::<u64>();
            let target = if owner {
                u64::from(r.target.x) * u64::from(r.target.y) * 68
            } else {
                0
            };
            cameras
                .entry(id)
                .or_insert_with(|| Allocation {
                    pages,
                    output,
                    reusable_ids: if pass.feedback.is_some() {
                        pass.buffers[&Slot::Ids].size() + super::capacity::FEEDBACK_BYTES
                    } else {
                        0
                    },
                    scratch: 0,
                    attachments: target,
                })
                .scratch += private;
            scratch += private;
            attachments += target;
        }
    }
    let shared = inputs.values().sum::<u64>();
    let estimate = layout::charge(
        views
            .states
            .values()
            .flat_map(|l| &l.passes)
            .flat_map(super::pass::CameraPass::reservations),
        u64::MAX,
    )
    .unwrap();
    assert_eq!(estimate, shared + scratch + attachments);
    let report = device.wgpu_device().generate_allocator_report();
    let (allocated, reserved, tagged) = report.as_ref().map_or((0, 0, 0), |r| {
        (
            r.total_allocated_bytes,
            r.total_reserved_bytes,
            r.allocations
                .iter()
                .filter(|a| a.name.contains("Standard camera scratch"))
                .map(|a| a.size)
                .sum::<u64>(),
        )
    });
    eprintln!(
        "memory,{label},{},{estimate},{shared},{scratch},{attachments},{allocated},{reserved},{tagged},{}",
        cameras.len(),
        !views.pipes.is_empty()
    );
    Inventory {
        cameras,
        estimate,
        shared,
    }
}

// Repeat the exact init_gpu_resource hooks registered at RenderStartup.
// The host retains its healthy device, shaders, cameras and main-world assets.
pub fn recreate(app: &mut App) {
    let world = app.sub_app_mut(RenderApp).world_mut();
    init_gpu_resource::<Views>(world);
    init_gpu_resource::<super::super::status::Audit>(world);
    init_gpu_resource::<crate::point_pool::Uploads>(world);
    let views = world.resource::<Views>();
    assert!(views.states.is_empty() && views.pipes.is_empty() && views.routes.is_empty());
}
