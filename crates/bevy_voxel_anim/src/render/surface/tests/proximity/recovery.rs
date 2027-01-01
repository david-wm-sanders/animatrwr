//! Plan 39C. Compare each path to controls rendered by that same path.
mod cost;

use super::*;
use crate::{VoxelRasterBudget, VoxelRasterCamera, VoxelRasterIssue, VoxelStandardCamera};
use bevy::render::render_resource::TextureUsages;
use bevy_msaa_oit::{MsaaOit, MsaaOitPlugin};

const BUDGET: u64 = 2 << 30;

struct Scene {
    app: App,
    view: Entity,
    other: Entity,
    front: Entity,
    rear: Entity,
    path: VoxelPath,
    high: bool,
    ultra: bool,
}

impl Scene {
    fn start(case: &str) -> Self {
        let prefs = match case {
            "fade-low" => VoxelRenderPreferences::new(VoxelPath::VertexDirect, default()),
            "fade-gpu" => VoxelRenderPreferences::gpu_indirect(default()),
            "fade-medium" | "fade-ultra" => {
                VoxelRenderPreferences::new(VoxelPath::ComputeDirect, default())
            }
            "fade-indirect" => VoxelRenderPreferences::new(VoxelPath::ComputeIndirect, default()),
            "fade-high" => VoxelRenderPreferences::compacted(),
            _ => panic!("unknown fixture {case}"),
        };
        let high = prefs.compacts_voxels();
        let ultra = case == "fade-ultra";
        let mut app = headless_path(prefs, |app| {
            if high || ultra {
                app.add_plugins(MsaaOitPlugin);
            }
            gpu_benchmark::install(app, false);
        });
        supervision::admit(&mut app, "startup").unwrap();
        app.update();
        let (front, rear) = pair(&mut app);
        let view = camera(&mut app, MIDPOINT_Z);
        let other = camera(&mut app, 55.5);
        app.world_mut().get_mut::<Camera>(other).unwrap().is_active = false;
        app.world_mut()
            .get_mut::<Camera3d>(view)
            .unwrap()
            .depth_texture_usages =
            (TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT).into();
        if high {
            app.world_mut().entity_mut(view).insert(VoxelStandardCamera);
        }
        if ultra {
            app.insert_resource(VoxelRasterBudget(BUDGET));
            app.world_mut().entity_mut(view).insert(VoxelRasterCamera);
        }
        let path = prefs.path();
        update_until(&mut app, |app| {
            let status = app.world().resource::<VoxelRenderStatus>();
            let Some(report) = status.view(view) else {
                return false;
            };
            if ultra {
                return status
                    .raster(view)
                    .is_some_and(|r| r.matches_request() && r.partial == 1);
            }
            if matches!(path, VoxelPath::VertexDirect | VoxelPath::GpuIndirect) {
                let id = app.world().get::<RenderEntity>(view).unwrap().id();
                return report.active() == Some(path)
                    && app
                        .sub_app(RenderApp)
                        .world()
                        .resource::<crate::render::dither::Views>()
                        .get(id)
                        .is_some_and(|v| v.ready(path));
            }
            report.submitted() == 2 && routes(app, view) == (0, 1) && status.standard(view) == high
        });
        Self {
            app,
            view,
            other,
            front,
            rear,
            path,
            high,
            ultra,
        }
    }

    fn dither(&self) -> bool {
        matches!(self.path, VoxelPath::VertexDirect | VoxelPath::GpuIndirect)
    }

    fn eye(&mut self, x: f32, z: f32) {
        self.app
            .world_mut()
            .entity_mut(self.view)
            .insert(Transform::from_xyz(x + 0.5, 27.5, z + 0.5));
    }

    fn check(&self, actors: usize, hidden: usize, partial: usize) {
        let status = self.app.world().resource::<VoxelRenderStatus>();
        if self.ultra {
            let r = status.raster(self.view).unwrap();
            assert!(r.matches_request(), "{r:?}");
            assert_eq!(
                (r.expected, r.hidden, r.partial),
                (actors - hidden, hidden, partial)
            );
            return;
        }
        let r = status.view(self.view).unwrap();
        let expected = if self.dither() {
            actors
        } else {
            actors - hidden
        };
        assert_eq!((r.submitted(), r.expected), (expected, expected), "{r:?}");
        if self.dither() {
            assert_eq!(r.active(), Some(self.path), "{r:?}");
        } else {
            assert_eq!(routes(&self.app, self.view), (hidden, partial));
            if expected > 0 {
                assert_eq!(status.standard(self.view), self.high, "{r:?}");
                assert_eq!(r.vertex, 0);
                if self.path == VoxelPath::ComputeIndirect {
                    assert_eq!(r.indirect as usize, expected - partial, "{r:?}");
                }
            }
        }
    }

    fn replay(&mut self, path: &[(f32, f32)], fade: bool, rear_only: bool) -> Vec<Vec<u8>> {
        let world = self.app.world_mut();
        world.entity_mut(self.front).insert(if rear_only {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
        if fade {
            world.entity_mut(self.view).insert(VoxelCameraFade);
        } else {
            world.entity_mut(self.view).remove::<VoxelCameraFade>();
        }
        self.eye(0., 32.);
        for _ in 0..6 {
            self.app.update();
        }
        let mut frames = Vec::new();
        for &(x, z) in path {
            self.eye(x, z);
            // Request the image on the first update after each camera change.
            frames.push(screenshot(&mut self.app, self.view));
            let d = x.hypot(z);
            self.check(
                if rear_only { 1 } else { 2 },
                usize::from(fade && d <= 15.),
                usize::from(fade && d > 15. && d < 30.),
            );
        }
        frames
    }

    fn sweep(&mut self) -> blake3::Hash {
        let path = [
            (0., 32.),
            (0., 27.),
            (0., 22.5),
            (0., 17.),
            (0., 14.),
            (-9., 18.),
            (-4., 18.),
            (0., 18.),
            (4., 18.),
            (9., 18.),
            (0., 14.),
            (0., 17.),
            (0., 22.5),
            (0., 27.),
            (0., 32.),
        ];
        let rear = self.replay(&path, false, true);
        let opaque = self.replay(&path, false, false);
        let faded = self.replay(&path, true, false);
        let mut peak = 0_f32;
        for (i, (x, z)) in path.into_iter().enumerate() {
            // Independent reference for the default 15–30 smoothstep.
            let distance = x.hypot(z);
            let t = ((distance - 15.) / 15.).clamp(0., 1.);
            let alpha = t * t * (3. - 2. * t);
            assert!(rear[i] != opaque[i], "no foreground at {i}");
            if distance <= 15. {
                assert!(faded[i] == rear[i], "hidden endpoint {i}");
            } else if distance >= 30. {
                assert!(faded[i] == opaque[i], "opaque endpoint {i}");
            } else if self.dither() {
                check_mask(alpha, &opaque[i], &rear[i], &faded[i]);
            } else {
                peak = peak.max(blend_error(alpha, &opaque[i], &rear[i], &faded[i]));
                assert!(peak <= 0.015, "sample {i} linear error {peak}");
            }
        }
        for i in 0..5 {
            assert!(
                faded[i] == faded[path.len() - 1 - i],
                "retreat differs at {i}"
            );
        }
        let mut hash = blake3::Hasher::new();
        for frame in faded {
            hash.update(&frame);
        }
        let digest = hash.finalize();
        eprintln!(
            "sweep {} positions, peak linear error {peak}, hash {digest}",
            path.len()
        );
        digest
    }

    fn visibility(&mut self, actor: Entity, visible: bool) {
        self.app.world_mut().entity_mut(actor).insert(if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }

    fn two_views(&mut self) {
        self.visibility(self.rear, false);
        self.app
            .world_mut()
            .get_mut::<Camera>(self.other)
            .unwrap()
            .is_active = true;
        self.eye(0., 32.);
        for _ in 0..10 {
            self.app.update();
        }
        let near = screenshot(&mut self.app, self.view);
        let distant = screenshot(&mut self.app, self.other);
        self.eye(0., 14.);
        let hidden = screenshot(&mut self.app, self.view);
        self.check(1, 1, 0);
        assert!(hidden != near);
        assert!(distant == screenshot(&mut self.app, self.other));
        let status = self.app.world().resource::<VoxelRenderStatus>();
        let second = status.view(self.other).unwrap();
        assert_eq!((second.expected, second.submitted()), (1, 1));
        self.visibility(self.front, false);
        assert!(
            hidden == screenshot(&mut self.app, self.view),
            "stale pixels"
        );
        assert!(distant != screenshot(&mut self.app, self.other));
        self.visibility(self.front, true);
        self.eye(0., 32.);
        assert!(near == screenshot(&mut self.app, self.view));
        assert!(distant == screenshot(&mut self.app, self.other));
        self.app
            .world_mut()
            .get_mut::<Camera>(self.other)
            .unwrap()
            .is_active = false;
        self.visibility(self.rear, true);
        eprintln!("all-hidden, independent camera and restored pair passed");
    }

    fn manual_opacity(&mut self) {
        // F8 at 50% and a camera at the midpoint must match F8 at 25% alone.
        self.eye(0., 22.5);
        self.app
            .world_mut()
            .entity_mut(self.view)
            .insert(VoxelSurfaceOpacity::uniform(self.front, 0.5));
        let combined = screenshot(&mut self.app, self.view);
        self.check(2, 0, 1);
        self.app
            .world_mut()
            .entity_mut(self.view)
            .remove::<VoxelCameraFade>()
            .insert(VoxelSurfaceOpacity::uniform(self.front, 0.25));
        assert!(combined == screenshot(&mut self.app, self.view));
        self.app
            .world_mut()
            .entity_mut(self.view)
            .insert(VoxelSurfaceOpacity::uniform(self.front, 0.5));
        assert!(combined != screenshot(&mut self.app, self.view));
        // The boots-to-hat effect varies by point. Compare half of its
        // contribution above the rear-only control rather than halving RGB.
        self.app
            .world_mut()
            .entity_mut(self.view)
            .insert(VoxelSurfaceOpacity {
                character: self.front,
                fade: SurfaceFade::Sweep {
                    progress: 0.5,
                    bottom: 0.,
                    top: 55.,
                    width: 165.,
                    padding: 6.,
                },
            });
        let sweep = screenshot(&mut self.app, self.view);
        assert!(sweep != combined);
        self.app
            .world_mut()
            .entity_mut(self.view)
            .insert(VoxelCameraFade);
        let half = screenshot(&mut self.app, self.view);
        self.check(2, 0, 1);
        self.visibility(self.front, false);
        let rear = screenshot(&mut self.app, self.view);
        self.visibility(self.front, true);
        let error = blend_error(0.5, &sweep, &rear, &half);
        assert!(error < 0.015, "sweep error {error}");
        self.app
            .world_mut()
            .entity_mut(self.view)
            .remove::<VoxelSurfaceOpacity>();
        eprintln!("F8 half times half matched quarter, boots-to-hat error {error}");
    }

    fn fallback(&self, issue: VoxelRasterIssue, partial: usize) {
        let status = self.app.world().resource::<VoxelRenderStatus>();
        let report = status.view(self.view).unwrap();
        assert!(!status.standard(self.view));
        assert_eq!((report.expected, report.submitted()), (2, 2), "{report:?}");
        assert_eq!(routes(&self.app, self.view), (0, partial));
        if self.ultra {
            let r = status.raster(self.view).unwrap();
            assert_eq!(r.issue, Some(issue), "{r:?}");
            assert_eq!(
                (r.composed, r.billboards, r.fallback),
                (0, 2, Some(VoxelPath::ComputeDirect))
            );
        }
    }

    fn overlap(&mut self) {
        self.eye(0., 22.5);
        for _ in 0..8 {
            self.app.update();
        }
        let baseline = screenshot(&mut self.app, self.view);
        self.check(2, 0, 1);
        if self.ultra {
            crate::render::raster::audit::inspect(&self.app, "one-fade");
            self.app.insert_resource(VoxelRasterBudget(0));
            let refused = screenshot(&mut self.app, self.view);
            self.fallback(VoxelRasterIssue::Budget, 1);
            self.app
                .world_mut()
                .entity_mut(self.view)
                .remove::<VoxelRasterCamera>();
            assert!(refused == screenshot(&mut self.app, self.view));
            self.app.insert_resource(VoxelRasterBudget(BUDGET));
            self.app
                .world_mut()
                .entity_mut(self.view)
                .insert(VoxelRasterCamera);
            assert!(baseline == screenshot(&mut self.app, self.view));
            self.check(2, 0, 1);
            eprintln!("budget refusal matched ordinary path and recovered");
        }
        let original = *self.app.world().get::<Transform>(self.rear).unwrap();
        self.app
            .world_mut()
            .entity_mut(self.rear)
            .insert(Transform::from_xyz(8., 0., -4.));
        // Keep the unmarked camera as an explicit fallback control. The
        // same view must recover native ordering when the provider returns.
        if self.high || self.ultra {
            let _ = screenshot(&mut self.app, self.view);
            self.fallback(VoxelRasterIssue::Subject, 2);
            self.app
                .world_mut()
                .entity_mut(self.view)
                .insert(MsaaOit::default());
        }
        let both = screenshot(&mut self.app, self.view);
        if self.high || self.ultra || self.dither() {
            self.check(2, 0, 2);
        } else {
            self.fallback(VoxelRasterIssue::Subject, 2);
        }
        // Both actors must contribute. The independent two-ghost oracle
        // checks the per-sample order separately.
        for actor in [self.front, self.rear] {
            self.visibility(actor, false);
            assert!(both != screenshot(&mut self.app, self.view));
            self.visibility(actor, true);
            assert!(both == screenshot(&mut self.app, self.view));
            if self.high || self.ultra {
                self.check(2, 0, 2);
            }
        }
        self.app.world_mut().entity_mut(self.rear).insert(original);
        assert!(baseline == screenshot(&mut self.app, self.view));
        self.check(2, 0, 1);
        self.app
            .world_mut()
            .entity_mut(self.view)
            .remove::<MsaaOit>();
        eprintln!("two partial actors and single-fade recovery passed");
    }
}

fn check_mask(alpha: f32, opaque: &[u8], rear: &[u8], faded: &[u8]) {
    let ranks = [0_u8, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
    for (i, pixel) in faded.as_chunks::<4>().0.iter().enumerate() {
        let rank = ranks[i % 4 + 4 * (i / 192 % 4)];
        let control = if alpha * 16. >= f32::from(rank) + 0.5 {
            opaque
        } else {
            rear
        };
        assert_eq!(
            *pixel,
            control.as_chunks::<4>().0[i],
            "pixel {i}, opacity {alpha}"
        );
    }
}

fn blend_error(alpha: f32, opaque: &[u8], rear: &[u8], faded: &[u8]) -> f32 {
    let linear = |b: u8| Srgba::gamma_function(f32::from(b) / 255.);
    opaque
        .iter()
        .zip(rear)
        .zip(faded)
        .enumerate()
        .filter(|(i, _)| i % 4 != 3)
        .map(|(_, ((&a, &b), &c))| (linear(b).lerp(linear(a), alpha) - linear(c)).abs())
        .fold(0., f32::max)
}

#[test]
#[ignore = "requires GPU supervision and the vanilla cowboy and panda"]
fn camera_fade_recovery() {
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let mut scene = Scene::start(&std::env::var("RWR_GPU_CASE").unwrap());
    eprintln!(
        "backend {:?}",
        scene
            .app
            .world()
            .resource::<bevy::render::renderer::RenderAdapterInfo>()
            .backend
    );
    supervision::admit_timing(&mut scene.app, "recovery").unwrap();
    supervision::boundary(&mut scene.app, "before").unwrap();
    scene.sweep();
    scene.overlap();
    if scene.path == VoxelPath::ComputeDirect && !scene.ultra {
        scene.manual_opacity();
    }
    scene.two_views();
    if !scene.ultra {
        crate::render::raster::audit::assert_unused(&scene.app);
    }
    supervision::boundary(&mut scene.app, "after").unwrap();
}
