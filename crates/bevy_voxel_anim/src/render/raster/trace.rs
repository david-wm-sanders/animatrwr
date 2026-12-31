//! Interactive Ultra investigation only. Pair extraction with the following
//! completed report. GPU callbacks can arrive out of order, so every record
//! also carries the extraction number and render camera.
#[cfg(feature = "ultra-fade-trace")]
mod readback;

use super::{Views, VoxelRasterCamera};
use crate::{
    VoxelCameraFade, VoxelCameraFadeRange, VoxelRenderStatus,
    components::{AnimationPlayer, SkinnedBillboard},
    diagnostics::UltraFadeTraceLabels,
    proximity::CameraCapsule,
};
use bevy::{
    ecs::entity::EntityHashMap,
    prelude::*,
    render::{Extract, renderer::RenderAdapterInfo, sync_world::RenderEntity},
};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Trace {
    pub samples: EntityHashMap<Sample>,
    sequence: u64,
    last: EntityHashMap<(Focus, Instant)>,
    // The mapping callback holds the only additional reference.
    #[cfg(feature = "ultra-fade-trace")]
    pending: std::sync::Arc<()>,
}

pub(super) struct Sample {
    camera: Entity,
    pub draw: Entity,
    label: String,
    route: Option<Route>,
}

struct Route {
    factor: f32,
    pose: u32,
    offset: u32,
    first: u32,
    count: u32,
}

impl Sample {
    pub fn route(
        &mut self,
        request: Option<f32>,
        counts: &[u32],
        pose: u32,
        offset: u32,
        count: u32,
    ) {
        let factor = request.unwrap_or(1.);
        // Private projection starts a new dense rank space, independent
        // of the model's original point offset in the shared input page.
        let first = if factor < 1. { 0 } else { counts.iter().sum() };
        self.route = Some(Route {
            factor,
            pose,
            offset,
            first,
            count,
        });
    }
}

#[derive(PartialEq)]
struct Focus {
    draw: Entity,
    enabled: bool,
    phase: &'static str,
}

fn phase(factor: f32) -> &'static str {
    if factor == 0. {
        "hidden"
    } else if factor < 1. {
        "private"
    } else {
        "opaque"
    }
}

type CameraFilter = (With<VoxelRasterCamera>, Without<crate::BillboardCapture>);
type Camera = (
    Entity,
    RenderEntity,
    &'static GlobalTransform,
    Has<VoxelCameraFade>,
    Option<&'static VoxelCameraFadeRange>,
);
type Actor = (
    Entity,
    RenderEntity,
    &'static GlobalTransform,
    &'static CameraCapsule,
    &'static SkinnedBillboard,
    &'static InheritedVisibility,
);

pub(super) fn extract(
    views: Option<ResMut<Views>>,
    status: Extract<Res<VoxelRenderStatus>>,
    cameras: Extract<Query<Camera, CameraFilter>>,
    actors: Extract<Query<Actor>>,
    roots: Extract<Query<&AnimationPlayer>>,
    labels: Extract<Option<Res<UltraFadeTraceLabels>>>,
    adapter: Res<RenderAdapterInfo>,
) {
    let Some(mut views) = views else { return };
    let trace = &mut views.trace;
    for (id, sample) in trace.samples.drain() {
        let report = status.raster(sample.camera);
        let route = sample.route.map_or_else(
            || "unpartitioned".to_owned(),
            |r| {
                format!(
                    "{} alpha={:.4} pose={} offset={} first={} points={}",
                    phase(r.factor),
                    r.factor,
                    r.pose,
                    r.offset,
                    r.first,
                    r.count
                )
            },
        );
        info!(
            "ultra-fade sample={} view={id} backend={:?} {} partition={route} report={report:?}",
            trace.sequence, adapter.backend, sample.label
        );
    }
    trace.sequence += 1;
    trace
        .last
        .retain(|id, _| cameras.iter().any(|(_, camera, ..)| camera == *id));
    for (camera, id, eye, enabled, range) in &cameras {
        let pos = eye.translation();
        let range = range.copied().unwrap_or_default();
        // Skip explicitly hidden fixtures, including co-located actors.
        // Keep frustum-culled and proximity-hidden actors for diagnosis.
        let Some((distance, (main, draw, world, capsule, actor, _))) = actors
            .iter()
            .filter(|a| a.5.get())
            .map(|a| (a.3.distance(a.2, pos), a))
            .filter(|(d, _)| *d <= range.distances()[1].max(60.))
            .min_by(|a, b| a.0.total_cmp(&b.0))
        else {
            trace.last.remove(&id);
            continue;
        };
        // Always record entry to or exit from the fade band. Periodic
        // samples alone can miss an entire pass at normal travel speed.
        let expected = if enabled { range.opacity(distance) } else { 1. };
        let focus = Focus {
            draw,
            enabled,
            phase: phase(expected),
        };
        if let Some((old, when)) = trace.last.get(&id)
            && *old == focus
            && when.elapsed() < Duration::from_millis(250)
        {
            continue;
        }
        trace.last.insert(id, (focus, Instant::now()));
        let root = actor.skeleton;
        let mut model = labels
            .as_ref()
            .and_then(|labels| labels.0.get(&root))
            .cloned()
            .unwrap_or_else(|| format!("{:?}", actor.model.id()));
        if let Ok(player) = roots.get(root) {
            use std::fmt::Write;
            let _ = write!(
                model,
                " clip={:?} time={:.4} playing={}",
                player.clip_name, player.time, player.playing
            );
        }
        let label = format!(
            "model={model} root={root} main={main} draw={draw} eye={pos:?} forward={:?} axis={:?} distance={distance:.3} enabled={enabled} range={:?} expected_alpha={expected:.4}",
            eye.forward(),
            capsule.axis(world),
            range.distances(),
        );
        trace.samples.insert(
            id,
            Sample {
                camera,
                draw,
                label,
                route: None,
            },
        );
    }
}
