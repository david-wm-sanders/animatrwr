//! Optional 1080p review scenes. Reuse the signed-off grid draw order and
//! posed matrices, or play four independent phases of the vanilla cowboy.
use super::*;

pub(super) enum Review {
    Scale,
    Cowboy {
        distance: f32,
        action: bool,
    },
    Grid {
        view: Transform,
        poses: Vec<[Mat4; MAX_BONES]>,
    },
}

impl Review {
    pub(super) fn load(name: &str) -> Tier {
        let (model, clip) = running_cowboy();
        let (review, fixture) = match name {
            "full-main" | "partial-main" => grid::visit(|id, view, _, points, draws| {
                (name == id).then(|| {
                    (
                        Self::Grid {
                            view,
                            poses: draws.iter().map(|d| d.pose).collect(),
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
                    "far" => (850., 0., 1),
                    "group" => (260., 49., 5),
                    "cross" => (168., 4., 2),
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
                (
                    Self::Cowboy {
                        distance,
                        action: n == 2,
                    },
                    Fixture::from_instances(&single.points, &draws),
                )
            }
        };
        let case = Case {
            mode: Mode::Persistent,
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
        Tier {
            style: Style::Classic,
            case,
            pages: 1,
            size: HD,
            expansion: 1.,
            trials: Trial::sequence(),
            review,
        }
    }

    pub(super) fn camera(&self, phase: usize) -> Camera {
        match self {
            Self::Scale => preflight::camera(),
            Self::Grid { view, .. } => grid_view(*view, 1).camera,
            Self::Cowboy { distance, .. } => {
                let x = [-0.16, -0.08, 0., 0.08][phase % PHASE_COUNT];
                Camera::new(HD, Vec3::ZERO, Vec3::new(x, 0.08, 1.) * *distance)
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
