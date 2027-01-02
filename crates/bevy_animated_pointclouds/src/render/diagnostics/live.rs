//! Sample High's active indirect commands without a device poll or depth copy.
use crate::{VoxelRenderStatus, render::indirect::Member};
use bevy::{
    prelude::*,
    render::{
        render_resource::{Buffer, BufferDescriptor, BufferUsages, CommandEncoder, MapMode},
        renderer::RenderDevice,
        view::ExtractedView,
    },
};
use std::{
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

/// Live compacted camera only. Direct captures keep their colours.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibilityMode {
    /// Disable sampling.
    #[default]
    Off,
    /// Sample while preserving normal colours.
    Counts,
    /// Stable colours by original point index.
    Points,
    /// Compressed camera distance, bright near and dark far.
    Depth,
}

/// A retained point can still fail the hardware depth test.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibilityReading {
    /// Awaiting the first valid sample for this view.
    #[default]
    Pending,
    /// No visible members.
    Empty,
    /// No compacted commands, including views containing only fading surfaces.
    Bypassed,
    /// A different path drew the view or readback failed.
    Unavailable,
    /// Count original points once regardless of the number of draw layers.
    Sample {
        /// Opaque points submitted to compaction after character culling.
        submitted: u32,
        /// Points retained by compaction for the same frame.
        retained: u32,
    },
}

/// Main-world controls for interactive High. Sampling is off by default.
#[derive(Resource, Default)]
pub struct VisibilityDiagnostics {
    /// Requested preview.
    pub mode: VisibilityMode,
    /// Latest completed sample or current availability.
    pub reading: VisibilityReading,
}

#[derive(Default)]
pub(in crate::render) struct Live {
    pub(in crate::render) mode: VisibilityMode,
    camera: Option<(Entity, UVec4, Mat4)>,
    previous_transform: Option<GlobalTransform>,
    sampled_transform: Option<GlobalTransform>,
    sampled_draw: Option<Entity>,
    fading: bool,
    last: Option<Instant>,
    pending: Option<Arc<OnceLock<VisibilityReading>>>,
    discard: bool,
    reading: VisibilityReading,
}

impl Live {
    pub(in crate::render) fn invalidate(&mut self) {
        self.camera = None;
        self.sampled_transform = None;
        self.sampled_draw = None;
        self.discard = self.pending.is_some();
        self.reading = VisibilityReading::Pending;
    }

    // Called after publication of the previous frame's actual draws.
    // Late callbacks can only fill their own slot, never a newer view's.
    pub(in crate::render) fn exchange(&mut self, main: &mut World) {
        let Some(settings) = main.get_resource::<VisibilityDiagnostics>() else {
            return;
        };
        // A scene replacement despawns the old draws. Frustum culling only
        // removes them from the current list, even as animated bounds move.
        if self.mode != settings.mode
            || self
                .sampled_draw
                .is_some_and(|id| main.get_entity(id).is_err())
        {
            self.mode = settings.mode;
            self.invalidate();
        }
        if let Some(&ready) = self.pending.as_ref().and_then(|p| p.get()) {
            if !self.discard {
                self.reading = ready;
            }
            self.pending = None;
        }
        if self.mode == VisibilityMode::Off {
            return;
        }
        let reports = main.resource::<VoxelRenderStatus>();
        let report = self
            .camera
            .and_then(|(id, ..)| reports.view(id))
            .or_else(|| reports.views().iter().find(|r| r.indirect > 0))
            .or_else(|| reports.views().first());
        // Never relabel an all-opaque sample as excluding a fading character
        // (or vice versa). Ordinary frustum changes can still reuse a sample.
        let fading = report.is_some_and(crate::VoxelViewReport::has_indirect_fade);
        if self.fading != fading {
            self.fading = fading;
            self.invalidate();
            self.last = None;
        }
        let reading = match report {
            None => VisibilityReading::Pending,
            Some(r) if r.expected == 0 => VisibilityReading::Empty,
            Some(r) if !r.matches_request() && !fading => VisibilityReading::Unavailable,
            Some(r) if r.compacted == 0 => VisibilityReading::Bypassed,
            // Validate the current path, not the size of a different frame's snapshot.
            Some(r) if r.compacted == r.indirect => self.reading,
            Some(_) => VisibilityReading::Unavailable,
        };
        if !matches!(
            reading,
            VisibilityReading::Sample { .. } | VisibilityReading::Pending
        ) {
            self.invalidate();
        }
        main.resource_mut::<VisibilityDiagnostics>().reading = reading;
    }

    pub(in crate::render) fn sample(
        &mut self,
        view: &ExtractedView,
        members: &[Member],
        expected_layers: u32,
        device: &RenderDevice,
        encoder: &mut CommandEncoder,
        commands: &Buffer,
    ) {
        if self.mode == VisibilityMode::Off {
            return;
        }
        let key = (
            view.retained_view_entity.main_entity.id(),
            view.viewport,
            view.clip_from_view,
        );
        // Keep sampling while the camera moves. Once it settles, never leave
        // a count from the previous position on a new stationary view.
        let transform = view.world_from_view;
        let stopped = self.previous_transform.replace(transform) == Some(transform);
        let stale = stopped && self.sampled_transform.is_some_and(|old| old != transform);
        if self.camera != Some(key) || stale {
            self.invalidate();
            self.camera = Some(key);
        }
        if self.pending.is_some()
            || self
                .last
                .is_some_and(|t| t.elapsed() < Duration::from_millis(250))
        {
            return;
        }
        self.last = Some(Instant::now());
        self.sampled_transform = Some(transform);
        self.sampled_draw = members.first().map(|member| member.main.id());
        self.discard = false;
        let pending = Arc::new(OnceLock::new());
        self.pending = Some(pending.clone());
        let size = (members.len() * size_of::<Command>()) as u64;
        let staging = device.create_buffer(&BufferDescriptor {
            label: Some("Live visibility commands"),
            size,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_buffer_to_buffer(commands, 0, &staging, 0, size);
        let read = staging.clone();
        // Both totals belong to this command prefix. Later frames may submit
        // different members in a different order before the copy completes.
        let jobs = members.to_vec();
        encoder.map_buffer_on_submit(&staging, MapMode::Read, .., move |result| {
            let reading = if result.is_ok() {
                let counts = read
                    .slice(..)
                    .get_mapped_range()
                    .map_or(VisibilityReading::Unavailable, |bytes| {
                        decode(&jobs, &bytes, expected_layers)
                    });
                read.unmap();
                counts
            } else {
                VisibilityReading::Unavailable
            };
            let _ = pending.set(reading);
        });
    }
}

type Command = [u32; super::compaction::COMMAND_WORDS];

fn decode(members: &[Member], bytes: &[u8], expected_layers: u32) -> VisibilityReading {
    let Ok(commands) = bytemuck::try_cast_slice::<_, Command>(bytes) else {
        return VisibilityReading::Unavailable;
    };
    if commands.len() != members.len() {
        return VisibilityReading::Unavailable;
    }
    let (mut submitted, mut retained) = (0, 0);
    for (job, &[indices, layers, first, base, instance]) in members.iter().zip(commands) {
        if indices > job.index_count
            || !indices.is_multiple_of(6)
            || (layers, first, base, instance) != (expected_layers, 0, 0, job.slot * 2)
        {
            return VisibilityReading::Unavailable;
        }
        submitted += job.index_count / 6;
        retained += indices / 6;
    }
    VisibilityReading::Sample {
        submitted,
        retained,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_each_point_once_and_keep_empty_commands_in_order() {
        let member = |slot, index_count| Member {
            main: Entity::from_bits(1).into(),
            slot,
            index_count,
        };
        let jobs = [member(2, 60), member(0, 24), member(1, 12)];
        let mut commands: [Command; 3] = [[18, 1, 0, 0, 4], [0, 1, 0, 0, 0], [12, 1, 0, 0, 2]];
        let read = |cmds: &[Command]| decode(&jobs, bytemuck::cast_slice(cmds), 1);
        let expected = VisibilityReading::Sample {
            submitted: 16,
            retained: 5,
        };
        assert_eq!(read(&commands), expected);
        let classic = commands.map(|[n, _, first, base, slot]| [n, 2, first, base, slot]);
        assert_eq!(decode(&jobs, bytemuck::cast_slice(&classic), 2), expected);
        assert_eq!(read(&classic), VisibilityReading::Unavailable);
        assert_eq!(
            decode(&jobs, bytemuck::cast_slice(&commands), 2),
            VisibilityReading::Unavailable
        );
        assert_eq!(read(&commands[..2]), VisibilityReading::Unavailable);
        commands[1][0] = 30;
        assert_eq!(read(&commands), VisibilityReading::Unavailable);
        commands[1][0] = 1;
        assert_eq!(read(&commands), VisibilityReading::Unavailable);
        commands.swap(0, 2);
        assert_eq!(read(&commands), VisibilityReading::Unavailable);
    }

    #[test]
    fn a_late_completion_cannot_repopulate_a_replaced_scene() {
        let mut world = World::new();
        world.init_resource::<VoxelRenderStatus>();
        world.insert_resource(VisibilityDiagnostics {
            mode: VisibilityMode::Counts,
            ..default()
        });
        let slot = Arc::new(OnceLock::new());
        let draw = world.spawn_empty().id();
        let mut live = Live {
            mode: VisibilityMode::Counts,
            sampled_draw: Some(draw),
            pending: Some(slot.clone()),
            ..default()
        };
        world.despawn(draw);
        live.exchange(&mut world);
        assert!(live.discard);
        assert!(live.pending.is_some());
        slot.set(VisibilityReading::Sample {
            submitted: 1,
            retained: 1,
        })
        .unwrap();
        live.exchange(&mut world);
        assert!(live.pending.is_none());
        assert_eq!(live.reading, VisibilityReading::Pending);
    }
}
