//! Plan 38, 4C. All paths use one resident draw table and range buffer.
//! The additional split control repeats the fused dispatch shape but
//! reloads each projected candidate instead of computing it again.
use super::*;
use scale::atlas::live::stream::Stream;

const SHADER: &str = include_str!("../../../../../../../../scale/atlas/range_count.wesl");
type Pass = (ComputePipeline, BindGroup);

fn flags(reload: bool, grouped: bool) -> String {
    let mut flags = String::from("COUNT_ONLY,DRAW_TABLE,POINT_RANGES,MAIN_ONLY");
    if reload {
        flags.push_str(",RELOAD");
    }
    if grouped {
        flags.push_str(",GROUPED_COUNT,ROUNDS_2");
    }
    flags
}

#[test]
fn range_counter_bindings() {
    for grouped in [false, true] {
        for reload in [false, true] {
            let module = validate(SHADER, Some(&flags(reload, grouped))).unwrap();
            let expected: &[u32] = if reload {
                &[0, 3, 4, 7, 16, 19]
            } else {
                &[0, 1, 2, 3, 4, 7, 16, 19]
            };
            assert_eq!(kernel_bindings(&module, "range_count"), expected);
        }
    }
}

pub(crate) struct Variants {
    split: Pass,
    fused: [Pass; 2],
    matched: [Pass; 2],
}

impl Variants {
    pub(crate) fn new(
        gpu: &RenderResources,
        stream: &Stream,
        scratch: &Scratch,
        table: &Table,
    ) -> Self {
        assert_eq!(scratch.layers, 1);
        let ranges = table.ranges.as_ref().unwrap();
        let passes = |reload| {
            [false, true].map(|grouped| {
                let options = stream.live.raster_flags(&flags(reload, grouped));
                let pipeline = kernel(gpu, SHADER, "range_count", Some(&options));
                let mut inputs = vec![
                    (0, &table.buffer),
                    (3, &scratch.records[0]),
                    (19, &ranges.buffer),
                ];
                if !reload {
                    inputs.extend([(1, &scratch.centres), (2, &scratch.points)]);
                }
                inputs.extend(stream.count_inputs());
                let group = bind(gpu, &pipeline, &inputs);
                (pipeline, group)
            })
        };
        Self {
            split: (table.pipeline.clone(), table.groups[0].0.clone()),
            fused: passes(false),
            matched: passes(true),
        }
    }

    // Each page keeps its own binding to the visible rows and ranges.
    // Only replace the two handles on a transition between C and D.
    pub(crate) fn select_fused(&self, table: &mut Table, grouped: bool) {
        let pass = &self.fused[usize::from(grouped)];
        if table.pipeline.id() != pass.0.id() {
            (table.pipeline, table.groups[0].0) = pass.clone();
        }
    }

    pub(crate) fn fused_grouped(&self, table: &Table) -> bool {
        assert!(table.range_count.is_none());
        let index = self
            .fused
            .iter()
            .position(|(pipeline, group)| {
                table.pipeline.id() == pipeline.id() && table.groups[0].0.id() == group.id()
            })
            .expect("expected a matching fused projector and page binding");
        index == 1
    }

    pub(crate) fn select(&self, table: &mut Table, fused: bool, matched: bool, grouped: bool) {
        assert!(!(fused && matched));
        let i = usize::from(grouped);
        (table.pipeline, table.groups[0].0) = if fused {
            self.fused[i].clone()
        } else {
            self.split.clone()
        };
        table.range_count = matched.then(|| self.matched[i].clone());
    }
}

impl Table {
    pub(crate) fn count_bins(&self, stream: &Stream, e: &mut wgpu::CommandEncoder) {
        if let Some((pipeline, group)) = &self.range_count {
            let n = self.groups[0].1;
            if n > 0 {
                dispatch(e, pipeline, group, UVec3::new(n, 1, 1));
            }
        } else {
            stream.count(e);
        }
    }

    pub(crate) fn report_groups(&self, step: usize, page: usize, actor: u32) {
        if self.ranges.is_some() {
            let jobs = self.groups[0].1;
            let points: u32 = self.rows.iter().map(|r| r.count).sum();
            let idle = |n: u32| n * THREADS - points;
            eprintln!(
                "range_jobs,{step},{page},{points},{jobs},{},{actor},{}",
                idle(jobs),
                idle(actor)
            );
        }
    }
}
