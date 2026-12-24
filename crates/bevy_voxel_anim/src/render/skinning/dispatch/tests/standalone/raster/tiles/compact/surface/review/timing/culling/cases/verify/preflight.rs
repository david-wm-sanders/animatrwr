//! Stage 8B.3. CPU-only rehearsal. No device allocation or timing.
//! Replay both layers against the 4x sample pattern in footprint.wesl.
use super::*;
use scale::{
    Geometry, Shape,
    atlas::{Request, single_page_bytes},
    fixture::Fixture,
};

pub(super) const HD: UVec2 = UVec2::new(1920, 1080);
pub(super) const CEILING: u64 = 2 << 30;
const SUB: u32 = 256;
// Keep an independent mask per actor until both union and multi-actor
// overlap have been counted. A point behind its own actor counts once.
pub(super) struct Coverage {
    words: usize,
    planes: usize,
    current: Vec<u64>,
    seen: Vec<u64>,
    multiple: Vec<u64>,
}

impl Coverage {
    pub(super) fn new(size: UVec2) -> Self {
        let words = size.x.div_ceil(64) as usize;
        let planes = words * size.y as usize;
        Self {
            words,
            planes,
            current: vec![0; 4 * planes],
            seen: vec![0; 4 * planes],
            multiple: vec![0; 4 * planes],
        }
    }

    // Outer squares contain their mains. A half-open span below 64 px
    // wide touches at most two adjacent words per sample row.
    pub(super) fn square(&mut self, lo: UVec2, hi: UVec2) {
        for (lane, (x, y)) in [(96, 32), (224, 96), (32, 160), (160, 224)]
            .into_iter()
            .enumerate()
        {
            let pixel = |p: UVec2| (p + UVec2::new(255 - x, 255 - y)) / SUB;
            let first = pixel(lo);
            let end = pixel(hi);
            if first.x == end.x {
                continue;
            }
            let bits = (1u64 << (end.x - first.x)) - 1;
            let shift = first.x % 64;
            for row in first.y..end.y {
                let word = lane * self.planes + row as usize * self.words + first.x as usize / 64;
                self.current[word] |= bits << shift;
                if shift + end.x - first.x > 64 {
                    self.current[word + 1] |= bits >> (64 - shift);
                }
            }
        }
    }

    pub(super) fn finish_actor(&mut self, rect: bevy::math::URect) {
        for lane in 0..4 {
            for row in rect.min.y..rect.max.y {
                let base = lane * self.planes + row as usize * self.words;
                for word in rect.min.x / 64..rect.max.x.div_ceil(64) {
                    let i = base + word as usize;
                    self.multiple[i] |= self.seen[i] & self.current[i];
                    self.seen[i] |= self.current[i];
                    self.current[i] = 0;
                }
            }
        }
    }

    pub(super) fn totals(&self) -> [u32; 2] {
        [&self.seen, &self.multiple].map(|mask| mask.iter().map(|bits| bits.count_ones()).sum())
    }
}

#[derive(Default)]
struct Measure {
    references: u32,
    low: u32,
    high: u32,
}

impl Measure {
    fn actor(
        &mut self,
        view: &Camera,
        draw: &Instance,
        request: &Request,
        points: &[VoxelPoint],
        coverage: &mut Coverage,
    ) {
        let clip = view.projection.get_clip_from_view() * view.view.to_matrix().inverse();
        let half = view.size.as_vec2() * 0.5;
        let screen = |world: Vec3| {
            let projected = clip.project_point3(world);
            let xy = projected
                .truncate()
                .mul_add(half * Vec2::new(1., -1.), half);
            assert!(
                projected.z > 0.
                    && projected.z <= 1.
                    && xy.cmpge(Vec2::ZERO).all()
                    && xy.cmple(half * 2.).all()
            );
            (xy * 256.).round().as_uvec2()
        };
        let widths = [draw.widths & 65535, draw.widths >> 16]
            .map(|bits| half::f16::from_bits(u16::try_from(bits).unwrap()).to_f32() * 0.1);
        assert!(widths[0] <= widths[1]);
        let corners = widths.map(|w| (*view.view.up() - *view.view.right()) * (0.5 * w));
        for p in &points[draw.points.clone()] {
            let local = draw.pose[p.bone_index as usize].transform_point3(p.position.as_vec3());
            let world = draw.world.transform_point3(local);
            for (layer, delta) in corners.iter().enumerate() {
                let lo = screen(world + *delta);
                let hi = screen(world - *delta);
                let span = hi - lo;
                assert!(span.min_element() > 0 && span.max_element() <= SIDE * SUB);
                self.low = self.low.min(span.min_element());
                self.high = self.high.max(span.max_element());
                let tiles = (hi - UVec2::ONE) / (SIDE * SUB) - lo / (SIDE * SUB) + UVec2::ONE;
                self.references += tiles.element_product();
                if layer == 1 {
                    assert!(
                        lo.cmpge(request.pixels.min * SUB).all()
                            && hi.cmple(request.pixels.max * SUB).all()
                    );
                    coverage.square(lo, hi);
                }
            }
        }
        coverage.finish_actor(request.pixels);
    }
}

pub(super) fn camera() -> Camera {
    // Long lens keeps the front and back of each stack inside one
    // cell at the edges of the viewport. Same camera for every case.
    let mut camera = Camera::new(HD, Vec3::ZERO, Vec3::Z * 5500.);
    camera.projection.fov = 4.5f32.to_radians();
    camera
}

fn audit(
    fixture: &Fixture,
    poses: &[[Mat4; MAX_BONES]],
    name: &str,
    frame: u32,
    overlap: bool,
) -> Vec<bevy::math::URect> {
    let draws = fixture.draws(poses, overlap);
    let camera = camera();
    let scene = Scene::new(
        &draws,
        posed_bounds(&draws, &fixture.bounds),
        vec![View::new(camera, vec![true; draws.len()])],
    );
    let requests: Vec<_> = (0..draws.len())
        .map(|slot| paged::request(&scene, slot))
        .collect();
    let mut next = 0;
    for job in &fixture.jobs {
        assert_eq!(job[1], next);
        next += job[2];
    }
    assert_eq!(scene.counts(0), (draws.len(), next as usize));
    let (tiles, bytes) = single_page_bytes(
        HD,
        &requests,
        size_of_val(&*fixture.packed) as u64,
        size_of_val(poses) as u64,
        CEILING,
    )
    .unwrap();
    let mut coverage = Coverage::new(HD);
    let mut widths = Measure {
        low: u32::MAX,
        ..default()
    };
    for (draw, req) in draws.iter().zip(&requests) {
        widths.actor(
            &scene.views[0].camera,
            draw,
            req,
            &fixture.points,
            &mut coverage,
        );
    }
    assert!(widths.references <= 8 * next);
    let [covered, shared] = coverage.totals();
    assert!(covered > 0);
    assert_eq!(shared > 0, overlap, "{name} {frame} {shared}");
    eprintln!(
        "fixture,{name},{frame},{overlap},{next},{},{},{},{},{},{tiles},{},{covered},{shared},{bytes}",
        draws.len(),
        fixture.packed.len(),
        poses.len(),
        widths.low,
        widths.high,
        widths.references
    );
    requests.iter().map(|r| r.pixels).collect()
}

fn run(
    fixture: &Fixture,
    model: &VoxelModelAsset,
    clip: &AnimationClip,
    name: &str,
    synthetic: bool,
) {
    let mut sampler = crate::PoseSampler::default();
    let mut previous = None;
    let mut changed = vec![false; fixture.jobs.len()];
    for frame in 0..4u16 {
        let time = f32::from(frame) * 0.25 * clip.end_time / clip.speed;
        let poses = fixture.animate(&mut sampler, model, clip, time);
        let mut unique = std::collections::HashSet::new();
        for pose in &poses {
            assert!(pose.iter().all(Mat4::is_finite));
            assert!(unique.insert(bytemuck::bytes_of(pose)));
        }
        let rects = audit(fixture, &poses, name, u32::from(frame), false);
        if let Some(old) = previous.replace(rects.clone()) {
            for (i, r) in rects.iter().enumerate() {
                changed[i] |= old[i] != *r;
            }
        }
        if synthetic {
            audit(fixture, &poses, name, u32::from(frame), true);
        }
    }
    let moving = changed.into_iter().filter(|v| *v).count();
    assert!(moving > 0);
    eprintln!("bounds,{name},{moving}");
}

#[test]
#[ignore = "CPU scale preflight with vanilla RWR_DIR assets, no GPU"]
fn verify_scale_workloads() {
    let (model, clip) = running_cowboy();
    assert!(clip.looped && clip.speed > 0. && clip.end_time > 0.);
    run(&Fixture::vanilla(&model), &model, &clip, "Vanilla", false);
    for shape in [Shape::Dense, Shape::Many] {
        for geometry in [Geometry::Shared, Geometry::Synchronised, Geometry::Unique] {
            let fixture = Fixture::million(shape, geometry);
            run(
                &fixture,
                &model,
                &clip,
                &format!("{shape:?}-{geometry:?}"),
                true,
            );
        }
    }
}

#[test]
fn sample_masks_distinguish_self_and_actor_overlap() {
    let mut c = Coverage::new(HD);
    let rect = bevy::math::URect::new(63, 0, 65, 1);
    let lo = UVec2::new(63 * SUB + 128, 0);
    let hi = UVec2::new(64 * SUB + 128, SUB);
    c.square(lo, hi);
    c.square(lo, hi);
    c.finish_actor(rect);
    assert_eq!(c.totals(), [4, 0]);
    c.square(lo, hi);
    c.finish_actor(rect);
    assert_eq!(c.totals(), [4, 4]);
}

#[test]
fn measured_page_rejects_insufficient_budget() {
    let requests = [Request {
        actor: 0,
        points: 2000,
        pixels: bevy::math::URect::new(0, 0, 8, 8),
    }];
    let fit = |limit| single_page_bytes(HD, &requests, 16000, 1088, limit);
    let (tiles, bytes) = fit(CEILING).unwrap();
    assert_eq!(tiles, 1);
    assert_eq!(fit(bytes - 1), Err(scale::Stop::Budget));
}
