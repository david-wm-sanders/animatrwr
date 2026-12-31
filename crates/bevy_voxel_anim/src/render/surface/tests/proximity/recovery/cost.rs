//! Plan 39E. Paired, GPU-drained updates on a fixed offscreen target.
//! Compare the 39C sweep hash from the same backend and route before timing.
use super::*;
use std::time::Instant;

const SIZE: UVec2 = UVec2::new(800, 600);
const STOPS: [(&str, f32); 8] = [
    ("far", 32.),
    ("enter", 29.5),
    ("mid", 22.5),
    ("near", 15.5),
    ("hidden", 15.),
    ("return", 15.5),
    ("leave", 29.5),
    ("restored", 30.),
];
const HOLDS: usize = 25;

impl Scene {
    fn set_fade(&mut self, on: bool) {
        let mut view = self.app.world_mut().entity_mut(self.view);
        if on {
            view.insert(VoxelCameraFade);
        } else {
            view.remove::<VoxelCameraFade>();
        }
    }

    fn check_stop(&self, pair: bool, enabled: bool, z: f32) {
        self.check(
            1 + usize::from(pair),
            usize::from(enabled && z <= 15.),
            usize::from(enabled && z > 15. && z < 30.),
        );
    }

    // Inspect real allocations while the GPU is drained. Do not retain handles
    // across frames or include shared pages and the normal camera targets.
    fn allocations(&self, pair: bool, label: &str) {
        let id = self
            .app
            .world()
            .get::<RenderEntity>(self.view)
            .unwrap()
            .id();
        let world = self.app.sub_app(RenderApp).world();
        let dither = world
            .get_resource::<crate::render::dither::Views>()
            .and_then(|views| views.get(id))
            .map_or(0, crate::render::dither::CameraFade::instance_bytes);
        let surfaces = world
            .get_resource::<Surfaces>()
            .and_then(|views| views.views.get(&id));
        let textures = surfaces.map(|a| (a.owner.texture.id(), a.depth.texture.id()));
        let attachments = surfaces.map_or(0, |_| payload_bytes(SIZE).unwrap());
        let scratch = if self.ultra {
            crate::render::raster::audit::scratch_bytes(&self.app, id)
        } else {
            Vec::new()
        };
        eprintln!("alloc,{pair},{label},{dither},{attachments},{scratch:?},{textures:?}");
    }

    fn verify_stops(&mut self, pair: bool) {
        self.visibility(self.rear, pair);
        self.eye(0., 32.);
        for _ in 0..12 {
            self.app.update();
        }
        if self.high && !pair {
            self.check_first_solo_fade();
        }
        // Compare both fully opaque positions and exercise both thresholds
        // twice. A hidden foreground must reproduce the rear-only/empty image.
        let mut hashes = Vec::new();
        for enabled in [false, true, true] {
            self.set_fade(enabled);
            let mut row = Vec::new();
            for (label, z) in STOPS {
                self.eye(0., z);
                let pixels = screenshot(&mut self.app, self.view);
                assert_eq!(pixels.len(), SIZE.element_product() as usize * 4);
                self.check_stop(pair, enabled, z);
                if hashes.len() == 1 {
                    self.allocations(pair, label);
                }
                row.push(blake3::hash(&pixels));
            }
            hashes.push(row);
        }
        assert_eq!(hashes[1], hashes[2]);
        for i in [0, 7] {
            assert_eq!(hashes[0][i], hashes[1][i]);
        }
        assert_ne!(hashes[0][2], hashes[1][2]);
        self.visibility(self.front, false);
        self.eye(0., 15.);
        assert_eq!(
            hashes[1][4],
            blake3::hash(&screenshot(&mut self.app, self.view))
        );
        self.visibility(self.front, true);
        eprintln!("verified,{pair},{:?}", hashes[1]);
    }

    // The first private-only frame must keep the opaque view's Standard owners.
    fn check_first_solo_fade(&mut self) {
        self.check_stop(false, true, 32.);
        self.eye(0., 22.5);
        self.app.update(); // Extract publishes the preceding opaque frame.
        self.app.update(); // Publish the first solo fade without waiting for recovery.
        self.check_stop(false, true, 22.5);
        eprintln!("High kept Standard on the first solo fade frame");
    }

    fn sample(&mut self, pair: bool, enabled: bool, round: usize, rows: &mut Vec<String>) {
        self.visibility(self.rear, pair);
        self.set_fade(enabled);
        self.eye(0., 32.);
        for _ in 0..10 {
            self.app.update();
        }
        let start = gpu_benchmark::completed(&self.app);
        for (label, z) in STOPS {
            self.eye(0., z);
            let mut times = [0.; HOLDS + 1];
            for (index, ms) in times.iter_mut().enumerate() {
                let clock = Instant::now();
                self.app.update();
                *ms = clock.elapsed().as_secs_f64() * 1000.;
                // Status is published on the next extraction. Only then does
                // it describe the same stop as the current render-world routes.
                if index > 0 {
                    self.check_stop(pair, enabled, z);
                }
            }
            // The first update includes any transition work, kept separate
            // from the following stationary frames.
            rows.push(format!("sample,{round},{pair},{enabled},{label},{times:?}"));
        }
        assert_eq!(
            gpu_benchmark::completed(&self.app) - start,
            u32::try_from(STOPS.len() * (HOLDS + 1)).unwrap()
        );
    }
}

fn verify_resized(scene: &mut Scene) {
    let image = target(&mut scene.app, SIZE.x, SIZE.y);
    scene.app.world_mut().entity_mut(scene.view).insert(image);
    for pair in [true, false] {
        scene.verify_stops(pair);
    }
}

#[test]
#[ignore = "supervised fixed camera opacity comparison with vanilla assets"]
fn camera_fade_levels() {
    use crate::VoxelCameraFadeRange;
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let mut scene = Scene::start(&std::env::var("RWR_GPU_CASE").unwrap());
    scene.sweep();
    // Keep the same projected points and winners. Only slide the smoothstep
    // interval, using its inverse at quarter, half and three-quarter opacity.
    let path = [(0., 22.5)];
    let rear = scene.replay(&path, false, true).pop().unwrap();
    let opaque = scene.replay(&path, false, false).pop().unwrap();
    assert!(opaque != rear);
    for (alpha, t) in [(0.25, 0.326_351_82), (0.5, 0.5), (0.75, 0.673_648_2)] {
        let lo = 22.5 - t * 12.;
        let range = VoxelCameraFadeRange::new(lo, lo + 12.).unwrap();
        assert!((range.opacity(22.5) - alpha).abs() < 1e-6);
        scene.app.world_mut().entity_mut(scene.view).insert(range);
        let frame = scene.replay(&path, true, false).pop().unwrap();
        let error = blend_error(alpha, &opaque, &rear, &frame);
        if scene.dither() {
            check_mask(alpha, &opaque, &rear, &frame);
        } else {
            assert!(error < 0.015, "linear error {error} at {alpha}");
        }
        eprintln!(
            "level {:?} alpha={alpha} peak={error} hash={}",
            scene.path,
            blake3::hash(&frame)
        );
    }
    scene
        .app
        .world_mut()
        .entity_mut(scene.view)
        .remove::<VoxelCameraFadeRange>();
    supervision::admit_timing(&mut scene.app, "resize").unwrap();
    supervision::boundary(&mut scene.app, "before").unwrap();
    verify_resized(&mut scene);
    supervision::boundary(&mut scene.app, "after").unwrap();
}

#[test]
#[ignore = "release only, requires GPU supervision, vanilla assets and the 39C sweep hash"]
fn camera_fade_cost() {
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let expected = std::env::var("RWR_FADE_SWEEP_HASH").unwrap();
    let mut scene = Scene::start(&std::env::var("RWR_GPU_CASE").unwrap());
    assert_eq!(scene.sweep().to_hex().as_str(), expected);
    supervision::admit(&mut scene.app, "resize").unwrap();
    verify_resized(&mut scene);
    supervision::admit_timing(&mut scene.app, "thresholds").unwrap();
    let mut rows = Vec::new();
    supervision::boundary(&mut scene.app, "before").unwrap();
    for round in 0..4 {
        for pair in [round % 2 == 0, round % 2 != 0] {
            for enabled in [false, true, true, false] {
                scene.sample(pair, enabled, round, &mut rows);
            }
        }
    }
    supervision::boundary(&mut scene.app, "after").unwrap();
    for row in rows {
        eprintln!("{row}");
    }
}
