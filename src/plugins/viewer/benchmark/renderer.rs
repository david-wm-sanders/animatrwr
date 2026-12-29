//! Match each rendered frame to the benchmark state that was extracted with it.
use super::{BenchmarkPreset, Run, Stage, TRANSITION};
use crate::plugins::viewer::camera::ViewerCamera;
use bevy::{
    prelude::*,
    render::{ExtractSchedule, MainWorld, RenderApp},
};
use bevy_voxel_anim::{
    VoxelIndirectSupport, VoxelPath, VoxelRasterBudget, VoxelRasterIssue, VoxelRasterReport,
    VoxelRenderStatus, VoxelSkinningWork, VoxelStatusPublished, VoxelViewReport,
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
    ultra: bool,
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
        let preferences = main.resource::<bevy_voxel_anim::VoxelRenderPreferences>();
        let compact = preferences.compacts_voxels();
        let ultra = main.contains_resource::<VoxelRasterBudget>();
        let status = main
            .get_resource::<VoxelRenderStatus>()
            .filter(|s| !compact || s.standard(tag.camera));
        let report = status.and_then(|s| s.view(tag.camera)).copied();
        let raster = status.and_then(|s| s.raster(tag.camera)).copied();
        let mut run = main.resource_mut::<Run>();
        run.audit.compact = compact;
        let result = if ultra {
            run.audit.observe_raster(tag, report, raster, preset)
        } else {
            run.audit.observe(tag, report, preset)
        };
        if let Err(reason) = result {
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

impl Sample {
    fn measured(self, preset: BenchmarkPreset) -> bool {
        matches!(self.stage, Stage::Playing | Stage::Paused) && self.frame >= preset.warmup()
    }

    fn transition(self) -> bool {
        matches!(self.stage, Stage::Enter | Stage::Exit | Stage::Playing) && self.frame < TRANSITION
    }
}

impl Audit {
    fn check_frame(&mut self, tag: Sample, r: VoxelViewReport) -> Result<(), String> {
        if r.camera != tag.camera
            || self.last.is_some_and(|(generation, frame)| {
                generation != r.generation || frame + 1 != r.frame
            })
        {
            return Err("device changed or render report missing during benchmark".into());
        }
        self.last = Some((r.generation, r.frame));
        Ok(())
    }

    // A successful Ultra view suppresses the ordinary draw. Its membership
    // lives in the matching raster report, never in the billboard counters.
    fn observe_raster(
        &mut self,
        tag: Sample,
        view: Option<VoxelViewReport>,
        raster: Option<VoxelRasterReport>,
        preset: BenchmarkPreset,
    ) -> Result<(), String> {
        if matches!(tag.stage, Stage::Loading) {
            return Ok(());
        }
        self.ready = false;
        let strict = tag.measured(preset) || tag.transition();
        let Some(view) = view else {
            return if strict {
                Err("missing Ultra camera report".into())
            } else {
                Ok(())
            };
        };
        self.check_frame(tag, view)?;
        let Some(r) = raster else {
            return Err("missing Ultra raster report".into());
        };
        if (r.camera, r.generation, r.frame) != (tag.camera, view.generation, view.frame) {
            return Err("stale Ultra raster report".into());
        }
        if !r.matches_request()
            || r.partial != 0
            || r.hidden != 0
            || view.submitted() != 0
            || view.calls != 0
            || view.expected != 0
        {
            if !strict
                && matches!(
                    r.issue,
                    Some(
                        VoxelRasterIssue::Pending
                            | VoxelRasterIssue::Incomplete
                            | VoxelRasterIssue::Subject
                    )
                )
            {
                return Ok(());
            }
            return Err(format!(
                "Ultra requires complete opaque composition without billboards: {r:?}"
            ));
        }
        self.ready = true;
        self.ultra = true;
        self.record(tag, preset, view, u64::from(r.composed))
    }

    fn observe(
        &mut self,
        tag: Sample,
        report: Option<VoxelViewReport>,
        preset: BenchmarkPreset,
    ) -> Result<(), String> {
        if matches!(tag.stage, Stage::Loading) {
            return Ok(());
        }
        let measured = tag.measured(preset);
        let transition = tag.transition();
        self.ready = report
            .is_some_and(|r| r.matches_request() && (!self.compact || r.compacted == r.indirect));
        let Some(r) = report else {
            return if measured || transition {
                Err("missing camera submission report".into())
            } else {
                Ok(())
            };
        };
        self.check_frame(tag, r)?;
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
        self.record(tag, preset, r, r.submitted() as u64)
    }

    fn record(
        &mut self,
        tag: Sample,
        preset: BenchmarkPreset,
        r: VoxelViewReport,
        members: u64,
    ) -> Result<(), String> {
        if tag.transition() {
            self.transitions += 1;
        }
        if tag.measured(preset) {
            let path = (r.requested, r.indirect_support);
            if self.path.replace(path).is_some_and(|before| before != path) {
                return Err("render path or view support changed".into());
            }
            self.samples[usize::from(matches!(tag.stage, Stage::Paused))] += 1;
            self.calls += u64::from(r.calls);
            self.members += members;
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
            return Err("no observed voxel frames");
        };
        if self.ultra {
            println!(
                "LAB BENCH active=compute-raster support={support:?} playing={} paused={} transitions={} fallback=0 missing=0 billboards=0 composed={} partial=0 hidden=0",
                self.samples[0], self.samples[1], self.transitions, self.members
            );
            return Ok(());
        }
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
    fn ultra_requires_the_current_complete_composite_even_during_transitions() {
        let (tag, mut view) = sample();
        view.expected = 0;
        view.calls = 0;
        view.indirect = 0;
        view.requested = VoxelPath::ComputeDirect;
        view.available = Some(view.requested);
        let raster = VoxelRasterReport {
            camera: tag.camera,
            generation: view.generation,
            frame: view.frame,
            expected: 2,
            composed: 2,
            hidden: 0,
            partial: 0,
            billboards: 0,
            fallback: None,
            issue: None,
        };
        let preset = BenchmarkPreset::Quick;
        for sample in [
            tag,
            Sample {
                stage: Stage::Paused,
                ..tag
            },
            Sample {
                stage: Stage::Enter,
                frame: 0,
                ..tag
            },
        ] {
            for bad in [
                None,
                Some(VoxelRasterReport { frame: 9, ..raster }),
                Some(VoxelRasterReport {
                    generation: 2,
                    ..raster
                }),
                Some(VoxelRasterReport {
                    composed: 1,
                    ..raster
                }),
                Some(VoxelRasterReport {
                    billboards: 1,
                    ..raster
                }),
                Some(VoxelRasterReport {
                    fallback: Some(VoxelPath::ComputeDirect),
                    ..raster
                }),
                Some(VoxelRasterReport {
                    issue: Some(VoxelRasterIssue::Pending),
                    ..raster
                }),
                Some(VoxelRasterReport {
                    partial: 1,
                    ..raster
                }),
                Some(VoxelRasterReport {
                    hidden: 1,
                    ..raster
                }),
            ] {
                assert!(
                    Audit::default()
                        .observe_raster(sample, Some(view), bad, preset)
                        .is_err()
                );
            }
            let mut audit = Audit::default();
            audit
                .observe_raster(sample, Some(view), Some(raster), preset)
                .unwrap();
            assert!(audit.ready);
            assert_eq!(audit.members, if sample.transition() { 0 } else { 2 });
            assert!(
                audit
                    .observe_raster(sample, Some(view), Some(raster), preset)
                    .is_err()
            );
        }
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
