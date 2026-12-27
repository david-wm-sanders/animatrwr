//! Match each rendered frame to the benchmark state that was extracted with it.
use super::{BenchmarkPreset, Run, Stage, TRANSITION};
use crate::plugins::viewer::camera::ViewerCamera;
use bevy::{
    prelude::*,
    render::{ExtractSchedule, MainWorld, RenderApp},
};
use bevy_voxel_anim::{
    VoxelIndirectSupport, VoxelPath, VoxelRenderStatus, VoxelSkinningWork, VoxelStatusPublished,
    VoxelViewReport,
};

#[derive(Default)]
pub(super) struct Audit {
    pub(super) failure: Option<String>,
    pub(super) ready: bool,
    last: Option<(u64, u64)>,
    path: Option<(VoxelPath, VoxelIndirectSupport)>,
    samples: [usize; 2],
    transitions: usize,
    dispatches: usize,
    reuse: usize,
    calls: u64,
    members: u64,
    compact: bool,
}

pub(super) fn register(app: &mut App) {
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(ExtractSchedule, observe.after(VoxelStatusPublished));
    }
}

#[derive(Clone, Copy)]
struct Sample {
    stage: Stage,
    frame: usize,
    camera: Entity,
}

fn observe(mut main: ResMut<MainWorld>, mut previous: Local<Option<Sample>>) {
    let preset = *main.resource::<BenchmarkPreset>();
    let camera = main
        .query_filtered::<Entity, With<ViewerCamera>>()
        .single(&main)
        .ok();
    if let Some(tag) = previous.take() {
        let report = main
            .get_resource::<VoxelRenderStatus>()
            .filter(|s| {
                main.get::<bevy_voxel_anim::VoxelStandardCamera>(tag.camera)
                    .is_none()
                    || s.standard(tag.camera)
            })
            .and_then(|s| s.view(tag.camera))
            .copied();
        let compact = main
            .resource::<bevy_voxel_anim::VoxelRenderPreferences>()
            .compacts_voxels();
        let mut run = main.resource_mut::<Run>();
        run.audit.compact = compact;
        if let Err(reason) = run.audit.observe(tag, report, preset) {
            run.audit.failure = Some(reason);
        }
    }
    let run = main.resource::<Run>();
    if let Some(camera) = camera {
        *previous = Some(Sample {
            stage: run.stage,
            frame: run.frame,
            camera,
        });
    }
}

impl Audit {
    fn observe(
        &mut self,
        tag: Sample,
        report: Option<VoxelViewReport>,
        preset: BenchmarkPreset,
    ) -> Result<(), String> {
        if matches!(tag.stage, Stage::Loading) {
            return Ok(());
        }
        let measured =
            matches!(tag.stage, Stage::Playing | Stage::Paused) && tag.frame >= preset.warmup();
        let transition = matches!(tag.stage, Stage::Enter | Stage::Exit | Stage::Playing)
            && tag.frame < TRANSITION;
        self.ready = report
            .is_some_and(|r| r.matches_request() && (!self.compact || r.compacted == r.indirect));
        let Some(r) = report else {
            return if measured || transition {
                Err("missing camera submission report".into())
            } else {
                Ok(())
            };
        };
        if self
            .last
            .is_some_and(|(generation, frame)| generation != r.generation || frame + 1 != r.frame)
        {
            return Err("device changed or render report missing during benchmark".into());
        }
        self.last = Some((r.generation, r.frame));
        if !r.matches_request()
            && (measured
                || transition
                || r.available != Some(r.requested)
                || r.issue == Some(bevy_voxel_anim::VoxelRenderIssue::Capacity))
        {
            return Err(format!(
                "requested {}, observed {:?} ({:?}, {} of {} billboards)",
                r.requested,
                r.active(),
                r.issue,
                r.submitted(),
                r.expected
            ));
        }
        if (transition || measured) && r.compacted != if self.compact { r.indirect } else { 0 } {
            return Err(format!(
                "unexpected point compaction coverage ({} of {} members)",
                r.compacted, r.indirect
            ));
        }
        if transition {
            self.transitions += 1;
        }
        if measured {
            let path = (r.requested, r.indirect_support);
            if self.path.replace(path).is_some_and(|before| before != path) {
                return Err("render path or view support changed".into());
            }
            self.samples[usize::from(matches!(tag.stage, Stage::Paused))] += 1;
            self.calls += u64::from(r.calls);
            self.members += r.submitted() as u64;
            match r.work {
                VoxelSkinningWork::None => {}
                VoxelSkinningWork::Dispatched(count) => self.dispatches += count,
                VoxelSkinningWork::Reused => self.reuse += 1,
            }
        }
        Ok(())
    }

    #[expect(
        clippy::print_stdout,
        reason = "Verified path metadata precedes benchmark CSV"
    )]
    pub(super) fn report(&self, preset: BenchmarkPreset) -> Result<(), &'static str> {
        if self.samples != [preset.frames(); 2]
            || self.transitions != (1 + 2 * preset.cycles()) * TRANSITION
        {
            return Err("missing render reports for measured frames or transitions");
        }
        let Some((active, support)) = self.path else {
            return Err("no observed voxel draws");
        };
        if self.compact {
            println!("LAB BENCH compacted_members={}", self.members);
        }
        println!(
            "LAB BENCH active={active} support={support:?} playing={} paused={} transitions={} fallback=0 missing=0 calls={} members={} dispatches={} reuse={}",
            self.samples[0],
            self.samples[1],
            self.transitions,
            self.calls,
            self.members,
            self.dispatches,
            self.reuse
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Sample, VoxelViewReport) {
        let camera = Entity::PLACEHOLDER;
        let path = VoxelPath::ComputeIndirect;
        (
            Sample {
                camera,
                stage: Stage::Playing,
                frame: BenchmarkPreset::Quick.warmup(),
            },
            VoxelViewReport {
                camera,
                generation: 1,
                frame: 10,
                requested: path,
                available: Some(path),
                indirect_support: VoxelIndirectSupport::Native,
                expected: 2,
                vertex: 0,
                compute: 0,
                indirect: 2,
                compacted: 0,
                calls: 1,
                work: VoxelSkinningWork::Dispatched(1),
                issue: None,
            },
        )
    }

    #[test]
    fn strict_compaction_waits_during_warmup_and_rejects_bypass_during_sampling() {
        let (tag, report) = sample();
        let mut audit = Audit {
            compact: true,
            ..default()
        };
        audit
            .observe(
                Sample {
                    frame: tag.frame - 1,
                    ..tag
                },
                Some(report),
                BenchmarkPreset::Quick,
            )
            .unwrap();
        assert!(!audit.ready);
        for stage in [Stage::Playing, Stage::Paused, Stage::Enter, Stage::Exit] {
            let frame = if matches!(stage, Stage::Enter | Stage::Exit) {
                0
            } else {
                tag.frame
            };
            let mut audit = Audit {
                compact: true,
                ..default()
            };
            let error = audit
                .observe(
                    Sample {
                        stage,
                        frame,
                        ..tag
                    },
                    Some(report),
                    BenchmarkPreset::Quick,
                )
                .unwrap_err();
            assert!(error.contains("compaction coverage"));
            assert_eq!(audit.samples, [0, 0]);
            assert_eq!(audit.transitions, 0);
        }
    }

    #[test]
    fn reject_a_partial_or_unrequested_compact_run() {
        let (tag, mut report) = sample();
        report.compacted = 1;
        let mut audit = Audit {
            compact: true,
            ..default()
        };
        assert!(
            audit
                .observe(tag, Some(report), BenchmarkPreset::Quick)
                .is_err()
        );
        report.compacted = report.indirect;
        assert!(
            Audit::default()
                .observe(tag, Some(report), BenchmarkPreset::Quick)
                .is_err()
        );
        let mut audit = Audit {
            compact: true,
            ..default()
        };
        assert!(
            audit
                .observe(tag, Some(report), BenchmarkPreset::Quick)
                .is_ok()
        );
    }

    #[test]
    fn reject_missing_mixed_incomplete_or_fallback_draws_during_sampling() {
        let (tag, r) = sample();
        for invalid in [
            None,
            Some(VoxelViewReport {
                compute: 1,
                indirect: 1,
                ..r
            }),
            Some(VoxelViewReport { indirect: 1, ..r }),
            Some(VoxelViewReport {
                compute: 2,
                indirect: 0,
                ..r
            }),
            Some(VoxelViewReport {
                expected: 0,
                indirect: 0,
                ..r
            }),
        ] {
            assert!(
                Audit::default()
                    .observe(tag, invalid, BenchmarkPreset::Quick)
                    .is_err()
            );
        }
    }

    #[test]
    fn pending_warmup_cannot_credit_a_skipped_frame_or_another_device() {
        let (tag, r) = sample();
        let warmup = Sample {
            frame: tag.frame - 1,
            ..tag
        };
        for (generation, frame, valid) in [(1, 11, true), (1, 12, false), (2, 11, false)] {
            let mut audit = Audit::default();
            audit
                .observe(
                    warmup,
                    Some(VoxelViewReport { indirect: 0, ..r }),
                    BenchmarkPreset::Quick,
                )
                .unwrap();
            assert!(!audit.ready);
            let next = VoxelViewReport {
                generation,
                frame,
                ..r
            };
            assert_eq!(
                audit
                    .observe(tag, Some(next), BenchmarkPreset::Quick)
                    .is_ok(),
                valid
            );
            assert_eq!(audit.samples, [usize::from(valid), 0]);
        }
    }
}
