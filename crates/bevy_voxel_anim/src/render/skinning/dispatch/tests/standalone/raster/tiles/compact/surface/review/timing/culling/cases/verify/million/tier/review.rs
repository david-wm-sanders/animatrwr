//! Optional 1080p review scenes. Reuse the signed-off grid draw order and
//! posed matrices, or play four independent phases of the vanilla cowboy.
use super::*;

pub(super) enum Review {
    Scale,
    Offscreen {
        view: Transform,
        projection: PerspectiveProjection,
        region: URect,
    },
    Cowboy {
        distance: f32,
        action: bool,
        sweep: bool,
    },
    Grid {
        view: Transform,
        poses: Vec<Vec<[Mat4; MAX_BONES]>>,
    },
}

impl Review {
    pub(super) fn load(name: &str) -> Tier {
        let (model, clip) = running_cowboy();
        let (review, mut fixture) = match name {
            "mixed-motion" => Self::mixed_motion(),
            "foreground" => signals::grid_variant(None),
            "switch-pages" => signals::switch_pages(),
            _ if name.starts_with("roster-") => {
                signals::grid_variant(Some(name[7..].parse().unwrap()))
            }
            "full-main" | "partial-main" => grid::visit(|id, view, _, points, draws| {
                (name == id).then(|| {
                    (
                        Self::Grid {
                            view,
                            poses: vec![draws.iter().map(|d| d.pose).collect()],
                        },
                        Fixture::from_instances(points, draws),
                    )
                })
            })
            .into_iter()
            .flatten()
            .next()
            .unwrap(),
            _ => {
                let (distance, spacing, n) = match name {
                    "near" => (132., 0., 1),
                    "crowd" => (180., 0., 18),
                    "sweep" => (250., 0., 18),
                    "far" => (850., 0., 1),
                    "group" => (260., 49., 5),
                    "cross" | "cross-pages" => (168., 4., 2),
                    _ => panic!("unknown outline review scene"),
                };
                let single = Fixture::vanilla(&model);
                let mut draws = single.draws(&[[Mat4::IDENTITY; MAX_BONES]], false);
                draws.resize(n, draws[0].clone());
                for (d, x) in draws.iter_mut().zip([-1., 1., -2., 2., 0.]) {
                    d.world.w_axis.x += x * spacing;
                    if n == 2 {
                        d.world.w_axis.z += x * 5.;
                    }
                }
                if matches!(name, "crowd" | "sweep") {
                    // Three overlapping rows. Keep even the closest row within
                    // the oracle's seven-tile-width limit.
                    let depth_step = if name == "sweep" { 60. } else { 20. };
                    for (slot, d) in (0u16..).zip(&mut draws) {
                        d.world.w_axis.x += (f32::from(slot % 6) - 2.5) * 24.;
                        d.world.w_axis.z += (f32::from(slot / 6) - 1.) * depth_step;
                    }
                }
                (
                    Self::Cowboy {
                        distance,
                        action: n == 2,
                        sweep: name == "sweep",
                    },
                    Fixture::from_instances(&single.points, &draws),
                )
            }
        };
        if name == "cross-pages" {
            // One actor per page. Keep source and pose indices global, but
            // skin the second actor into the same page-local scratch range.
            assert_eq!(fixture.jobs.len(), 2);
            fixture.jobs[1][1] = 0;
        }
        let case = Case {
            // Persistent slots always project every draw. Use one dispatch
            // per eligible row as the changing-selection control.
            mode: if matches!(name, "mixed-motion" | "switch-pages") {
                Mode::Table
            } else {
                Mode::Persistent
            },
            motion: Motion::Fixed,
            name: name.into(),
            model,
            clip,
            fixture,
            overlap: false,
        };
        eprintln!(
            "review,{name},{},{}",
            case.fixture.jobs.len(),
            case.fixture.jobs.iter().map(|row| row[2]).sum::<u32>()
        );
        let mut trials = Trial::sequence();
        if matches!(review, Self::Grid { .. }) {
            let projection = std::env::var("RWR_TIER_PROJECTION").ok();
            for trial in &mut trials {
                trial.select_grid_projection(projection.as_deref());
            }
        }
        Tier {
            resident: None,
            raster: RasterTiles::Eight,
            style: Style::Classic,
            case,
            pages: usize::from(matches!(name, "switch-pages" | "cross-pages")) + 1,
            size: HD,
            expansion: 1.,
            trials,
            review,
        }
    }

    // Replay distinct rig-correct poses. Sampling happens once outside
    // the clock so this comparison isolates batch preparation and rendering.
    fn mixed_motion() -> (Self, Fixture) {
        let mut by_start = std::collections::HashMap::new();
        let (view, fixture, starts) = grid::visit_with(
            |start, model, clip| {
                let offset = f32::from(u16::try_from(by_start.len() % 17).unwrap()) * 0.03;
                let phases = [0., 0.05, 0.10, 0.15].map(|time| {
                    let mut skeleton = crate::components::SkeletonData::default();
                    crate::sample_paused_pose(&mut skeleton, model, clip, offset + time);
                    skeleton.skin_matrices
                });
                by_start.insert(start, phases);
            },
            |id, view, _, points, draws| {
                (id == "full-main").then(|| {
                    (
                        view,
                        Fixture::from_instances(points, draws),
                        draws.iter().map(|d| d.points.start).collect::<Vec<_>>(),
                    )
                })
            },
        )
        .into_iter()
        .flatten()
        .next()
        .unwrap();
        let poses = (0..PHASE_COUNT)
            .map(|phase| starts.iter().map(|start| by_start[start][phase]).collect())
            .collect();
        (Self::Grid { view, poses }, fixture)
    }

    pub(super) fn eligibility(&self, actors: usize, step: usize) -> Vec<bool> {
        if let Self::Grid { poses, .. } = self
            && poses.len() > 1
        {
            // Turn over a scattered ninth of the roster between phases.
            return (0..actors).map(|i| i % 9 != step % PHASE_COUNT).collect();
        }
        vec![true; actors]
    }

    pub(super) fn camera(&self, phase: usize) -> Camera {
        match self {
            Self::Scale => preflight::camera(),
            Self::Offscreen {
                view, projection, ..
            } => Camera {
                size: HD,
                view: *view,
                projection: projection.clone(),
            },
            Self::Grid { view, .. } => grid_view(*view, 1).camera,
            Self::Cowboy {
                distance, sweep, ..
            } => {
                let step = phase % PHASE_COUNT;
                let x = [-0.16, -0.08, 0., 0.08][step];
                // Cross the 8 px threshold in both directions with near
                // and far actors still present in the same dispatch.
                let range = if *sweep {
                    [270., 235., 215., 255.][step]
                } else {
                    *distance
                };
                Camera::new(HD, Vec3::ZERO, Vec3::new(x, 0.08, 1.) * range)
            }
        }
    }

    pub(super) fn opacity(&self, phase: usize) -> [f32; 2] {
        match self {
            Self::Cowboy { action: true, .. } => {
                [[0.9, 0.2], [0.7, 0.4], [0.4, 0.7], [0.2, 0.9]][phase % PHASE_COUNT]
            }
            Self::Cowboy { .. } => [1.; 2],
            _ => [0.6, 0.8],
        }
    }
}

pub(super) fn report_selection(step: usize, scene: &Scene) {
    let (visible, points) = scene.counts(0);
    let widths = scene
        .draws
        .iter()
        .enumerate()
        .filter(|(i, _)| scene.visible.has(1, *i))
        .map(|(_, d)| count(d.points.len()).div_ceil(THREADS));
    let padded = widths.clone().max().unwrap_or(0) * count(visible);
    let ranges = widths.sum::<u32>();
    eprintln!("selection,{step},{visible},{points},{padded},{ranges}");
}

// Convert a bounded diagnostic readback to straight sRGB for the reviewer.
// Keep the original linear floating-point hash as the comparison reference.
pub(super) fn capture(gpu: &RenderResources, live: &Live, label: &str, step: usize) {
    use crate::point_pool::tests::read_range;
    use std::io::{BufWriter, Write};
    let Some(root) = std::env::var_os("RWR_REVIEW_OUT") else {
        return;
    };
    let file = std::path::PathBuf::from(root).join(format!("{label}-{step}.rgba"));
    let mut output = BufWriter::new(std::fs::File::create_new(file).unwrap());
    let pixels = read_range(gpu, &live.output, 0, live.output.size());
    for pixel in pixels.as_chunks::<16>().0 {
        let c = bytemuck::pod_read_unaligned::<Vec4>(pixel);
        assert!(c.is_finite() && (0.0..=1.00001).contains(&c.w));
        let rgb = if c.w > 0. {
            c.truncate() / c.w
        } else {
            Vec3::ZERO
        };
        let colour =
            bevy::color::Srgba::from(bevy::color::LinearRgba::new(rgb.x, rgb.y, rgb.z, c.w));
        output.write_all(&colour.to_u8_array()).unwrap();
    }
    output.flush().unwrap();
}
