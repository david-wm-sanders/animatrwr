//! Readable stills and a fixed-rate clip. Raw RGBA8 files are straight sRGB.
//! Keep the hardware samples, raw compute samples and final images distinct.
mod budget;
mod capsule;
mod motion;
mod parity;
mod projection;
mod timing;
use super::super::super::super::profile::{supervised, supervised_with};
use super::*;
use bevy_rwr_assets::{AnimationClip, VoxelModelAsset, parse_animation_asset, parse_voxel_model};
use gpu_benchmark::supervision;
use motion::{approach, motion, near};
use std::{fs::File, io::Write, path::PathBuf};

const STILLS: UVec2 = UVec2::new(800, 600);
const TARGET: Vec3 = Vec3::new(0., 27.5, 0.);

fn rgba(pixel: Vec4) -> [u8; 4] {
    if pixel.w <= 0. {
        return [0; 4];
    }
    let rgb = (pixel.truncate() / pixel.w).map(|v| {
        if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        }
    });
    crate::point_buffer::pack_color(rgb.extend(pixel.w).to_array()).to_le_bytes()
}

fn write(file: &mut File, image: &[Vec4]) {
    let bytes: Vec<_> = image.iter().copied().map(rgba).collect();
    file.write_all(bytemuck::cast_slice(&bytes)).unwrap();
}

fn output(name: &str) -> File {
    let path = PathBuf::from(std::env::var_os("RWR_SURFACE_OUTPUT").unwrap());
    File::create_new(path.join(format!("{name}.rgba"))).unwrap()
}

fn compare(name: &str, actual: &[Vec4], expected: &[Vec4]) {
    assert_eq!(actual.len(), expected.len());
    assert_eq!(actual.len(), STILLS.element_product() as usize);
    let mut changed = 0;
    for (i, (&a, &b)) in actual.iter().zip(expected).enumerate() {
        if rgba(a) != rgba(b) {
            if changed == 0 {
                eprintln!(
                    "first_delta,{name},pixel={i},compute={:?},hardware={:?}",
                    rgba(a),
                    rgba(b)
                );
            }
            changed += 1;
        }
    }
    eprintln!("pixels,{name},{changed},{}", actual.len());
    write(&mut output(&format!("{name}-compute")), actual);
    write(&mut output(&format!("{name}-hardware")), expected);
}

// Reconstruct the hardware colour directly from the model and its draw ID.
// No compute sample (including a potentially incorrect ID) supplies a colour.
fn native(frame: &Frame, points: &[VoxelPoint], surface: &Surface, raw: &[[u32; 2]]) -> Vec<Hit> {
    let colours: Vec<_> = points
        .iter()
        .map(|p| crate::point_buffer::pack_color(p.color.to_f32_array()))
        .collect();
    let n = frame.batches[0].count;
    let mut owners = 0;
    let mut coverage = 0;
    let mut max_ulp = 0;
    let mut outlines = 0;
    assert_eq!(surface.pixels.len(), raw.len());
    let hits = raw
        .iter()
        .zip(&surface.pixels)
        .map(|(&[id, z], pixel)| {
            let rgba = if id == 0 {
                0
            } else if id > n {
                outlines += 1;
                0xff00_0000
            } else {
                colours[(id - 1) as usize]
            };
            if id == pixel.owner {
                assert_eq!(rgba, pixel.color);
                max_ulp = max_ulp.max(z.abs_diff(pixel.depth.to_bits()));
            } else {
                owners += 1;
                coverage += usize::from((id == 0) != (pixel.owner == 0));
            }
            Hit {
                depth: f32::from_bits(z),
                rgba,
                height: 0.,
                distance: 0.,
            }
        })
        .collect();
    eprintln!("samples,{n},{outlines},{owners},{coverage},{max_ulp}");
    // A changed sample is evidence to review, never silently blend it away.
    if frame.batches[0].layers == 2 {
        assert!(outlines > 0);
    }
    hits
}

fn pose(model: &VoxelModelAsset, clip: &AnimationClip, t: f32, offset: Vec3) -> Instance {
    let mut skeleton = crate::components::SkeletonData::default();
    crate::sample_paused_pose(&mut skeleton, model, clip, t);
    let mut draw = Instance::new(0..model.points.len());
    draw.pose = skeleton.skin_matrices;
    draw.world = Mat4::from_translation(offset);
    draw
}

struct Review {
    hardware: Hardware,
    lines: contours::Contours,
    trial: Trial,
}

impl Review {
    fn still(
        &mut self,
        name: &str,
        cam: &Camera,
        actors: &[(&VoxelModelAsset, Instance)],
        path: Pathway,
    ) {
        for classic in [true, false] {
            let label = format!("{name}-{}", if classic { "classic" } else { "contours" });
            eprintln!("case,{label}");
            let mut clouds = Vec::new();
            let mut reference = Vec::new();
            let mut widths = Vec::new();
            for (model, draw) in actors {
                let frame = cam.frame(&mut self.trial.renderer, &model.points, draw, classic);
                let raw = self.hardware.samples(&self.trial.renderer.gpu, &frame);
                let surface = self.trial.surface(&frame, path);
                reference.push(native(&frame, &model.points, &surface, &raw));
                clouds.push(surface);
                let z = (draw.world.transform_point3(TARGET) - cam.view.translation)
                    .dot(*cam.view.forward());
                let focal = 0.5 * cam.size.as_vec2().y / (cam.projection.fov * 0.5).tan();
                let width = half::f16::from_bits(u16::try_from(draw.widths & 0xffff).unwrap())
                    .to_f32()
                    * 0.1;
                widths.push(crate::render::standard::outline_width(width * focal / z));
            }
            if classic {
                let (a, b) = (&clouds[0], clouds.last().unwrap());
                let second = if actors.len() == 1 { OFF } else { SOLID };
                for (suffix, fx) in [
                    ("", [SOLID, second]),
                    ("-half", [HALF, second.map(|x| x * 0.5)]),
                ] {
                    let computed = self.trial.resolve(a, b, fx);
                    let expected = compose(&reference[0], reference.last().unwrap(), fx);
                    compare(&format!("{label}{suffix}"), &computed, &expected);
                    if fx[0] == HALF {
                        let overlap = a
                            .hits
                            .iter()
                            .zip(&b.hits)
                            .filter(|(x, y)| x.depth > 0. && y.depth > 0.)
                            .count();
                        assert!(overlap > 0);
                        let alpha = if actors.len() == 1 { 0.5 } else { 0.75 };
                        assert!(computed.iter().any(|p| (p.w - alpha).abs() < 1e-6));
                        eprintln!("covered,{name},{overlap},{alpha}");
                    }
                }
            } else {
                let render = |inputs: &[&[Hit]]| {
                    self.lines
                        .render(&self.trial.renderer, cam, inputs, &widths)
                };
                let a = render(&clouds.iter().map(|s| s.hits.as_slice()).collect::<Vec<_>>());
                let b = render(&reference.iter().map(Vec::as_slice).collect::<Vec<_>>());
                compare(&label, &a, &b);
            }
        }
    }
}

#[test]
#[ignore = "supervised 4x surface comparison with vanilla installation"]
fn profile_surface_review() {
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let models =
        PathBuf::from(std::env::var_os("RWR_DIR").unwrap()).join("media/packages/vanilla/models");
    let xml = |name| std::fs::read_to_string(models.join(format!("{name}.xml"))).unwrap();
    let [agent, panda, cowboy] = [
        "soldier_agent_female",
        "costume_panda",
        "soldier_cowboy_pink",
    ]
    .map(|name| parse_voxel_model(&xml(name)).unwrap());
    let animations = parse_animation_asset(&xml("soldier_animations")).unwrap();
    let clip = &animations.clips[animations.name_to_index["running"]];
    let renderer = Rasteriser::with_coverage(Coverage::Billboards {
        samples: 4,
        right: Vec3::X,
        up: Vec3::Y,
    });
    let mut app = supervised(&renderer.gpu);
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    let mut review = Review {
        hardware: Hardware::new(&renderer, STILLS),
        lines: contours::Contours::new(&renderer.gpu),
        trial: Trial::new(renderer),
    };
    supervision::admit_timing(&mut app, "surface-correctness").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    near(&mut review.trial);
    stills(&agent, &panda, clip, |name, cam, actors, path| {
        app.update();
        review.still(name, cam, actors, path);
    });
    approach(&mut app, &mut review.trial, &cowboy, &panda, clip);
    motion(&mut app, &mut review.trial, &cowboy, clip);
    supervision::boundary(&mut app, "after").unwrap();
}

fn stills(
    agent: &VoxelModelAsset,
    panda: &VoxelModelAsset,
    clip: &AnimationClip,
    mut run: impl FnMut(&str, &Camera, &[(&VoxelModelAsset, Instance)], Pathway),
) {
    let camera = |v| Camera::new(STILLS, Vec3::Y * 26., v);
    for (scene, offset) in [
        ("close", Vec3::Z * 82.),
        ("distant", Vec3::Z * 215.),
        ("oblique", Vec3::new(57., 30., 58.)),
        ("side", Vec3::new(84., 0., 7.)),
        ("crossed", Vec3::new(-72., 0., 40.)),
    ] {
        let path = if scene == "close" {
            Pathway::Regions
        } else {
            Pathway::Flat
        };
        run(
            scene,
            &camera(offset),
            &[(agent, pose(agent, clip, 0.1, Vec3::ZERO))],
            path,
        );
    }
    for (scene, z) in [("agent-front", 14.), ("panda-front", -14.)] {
        let offset = Vec3::new(-6., 0., z);
        run(
            scene,
            &camera(Vec3::Z * 106.),
            &[
                (agent, pose(agent, clip, 0.1, offset)),
                (panda, pose(panda, clip, 0.1, -offset)),
            ],
            Pathway::Flat,
        );
    }
}
