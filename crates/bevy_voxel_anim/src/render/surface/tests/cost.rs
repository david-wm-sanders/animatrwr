//! Opt-in release fixture. Wall samples use the normal renderer. Collect GPU
//! spans separately so queries and the extra resolve control cannot affect them.
use super::{
    headless_with, ids,
    owners::{reference_camera, spawn, vanilla, wait_for_draws},
    surfaces, target, update_until,
};
use crate::{VoxelPath, VoxelRenderStatus, VoxelSurfaceOpacity};
use bevy::{
    core_pipeline::schedule::{Core3d, Core3dSystems},
    diagnostic::{DiagnosticPath, DiagnosticsStore},
    prelude::*,
    render::{
        RenderApp,
        diagnostic::{RecordDiagnostics, RenderDiagnosticsPlugin},
        render_resource::RenderPassDescriptor,
        renderer::{RenderAdapterInfo, RenderContext, ViewQuery},
        sync_world::RenderEntity,
        view::ViewTarget,
    },
};
use bevy_rwr_assets::{
    VoxelAnimationAsset, VoxelModelAsset, parse_animation_asset, parse_voxel_model,
};
use std::time::Instant;

const SIZES: [UVec2; 2] = [UVec2::splat(512), UVec2::new(1920, 1080)];
const MODES: [(&str, Option<f32>); 3] =
    [("disabled", None), ("full", Some(1.)), ("half", Some(0.5))];
const WARMUP: usize = 120;
const COUNT: usize = 360;

// Estimate the cost of repeating a resolve on the same attachment. An empty
// load/store pass includes pass overhead and can have different cache behaviour
// from the actual composite. Its time must not be added to the inclusive span.
fn resolve_control(view: ViewQuery<&ViewTarget>, mut ctx: RenderContext) {
    let recorder = ctx.diagnostic_recorder();
    let diagnostics = recorder.as_deref();
    let elapsed = diagnostics.time_span(ctx.command_encoder(), "surface_resolve_control");
    let colors = [Some(view.into_inner().get_color_attachment())];
    drop(ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("surface resolve control"),
        color_attachments: &colors,
        ..default()
    }));
    elapsed.end(ctx.command_encoder());
}

struct Fixture {
    app: App,
    camera: Entity,
    root: Entity,
    draw: Entity,
    view: Entity,
}

impl Fixture {
    fn new(profile: bool) -> Self {
        let mut app = headless_with(|app| {
            if profile {
                app.add_plugins(RenderDiagnosticsPlugin);
                app.sub_app_mut(RenderApp).add_systems(
                    Core3d,
                    resolve_control
                        .after(Core3dSystems::MainPass)
                        .before(Core3dSystems::EarlyPostProcess),
                );
            }
        });
        let adapter = app
            .sub_app(RenderApp)
            .world()
            .resource::<RenderAdapterInfo>();
        eprintln!(
            "Surface timing on {} {:?}, GPU diagnostics={profile}",
            adapter.name, adapter.backend
        );
        let camera = reference_camera(&mut app);
        let model = app
            .world_mut()
            .resource_mut::<Assets<VoxelModelAsset>>()
            .add(parse_voxel_model(&vanilla("soldier_cowboy_pink.xml")).unwrap());
        let clips = app
            .world_mut()
            .resource_mut::<Assets<VoxelAnimationAsset>>()
            .add(parse_animation_asset(&vanilla("soldier_animations.xml")).unwrap());
        let root = spawn(&mut app, model, clips, "running", 0.);
        wait_for_draws(&mut app, camera, 1);
        let draw = app.world().get::<Children>(root).unwrap()[0];
        let view = app.world().get::<RenderEntity>(camera).unwrap().id();
        Self {
            app,
            camera,
            root,
            draw,
            view,
        }
    }

    fn resize(&mut self, size: UVec2) {
        let image = target(&mut self.app, size.x, size.y);
        self.app.world_mut().entity_mut(self.camera).insert(image);
        update_until(&mut self.app, |a| {
            a.world()
                .get::<Camera>(self.camera)
                .unwrap()
                .physical_target_size()
                == Some(size)
        });
    }

    fn verify(&self, enabled: bool) {
        let report = self
            .app
            .world()
            .resource::<VoxelRenderStatus>()
            .view(self.camera)
            .unwrap();
        assert_eq!(report.active(), Some(VoxelPath::ComputeDirect));
        assert_eq!((report.submitted(), report.calls), (1, 1));
        let storage = surfaces(&self.app);
        assert_eq!(storage.views.len(), usize::from(enabled));
        if enabled {
            assert!(
                storage.diverts(
                    self.view,
                    self.app
                        .world()
                        .get::<RenderEntity>(self.draw)
                        .unwrap()
                        .id()
                )
            );
        }
    }

    fn warm(&mut self, opacity: Option<f32>) {
        let mut camera = self.app.world_mut().entity_mut(self.camera);
        if let Some(opacity) = opacity {
            camera.insert(VoxelSurfaceOpacity::uniform(self.root, opacity));
            let draw = self
                .app
                .world()
                .get::<RenderEntity>(self.draw)
                .unwrap()
                .id();
            update_until(&mut self.app, |a| surfaces(a).diverts(self.view, draw));
        } else {
            camera.remove::<VoxelSurfaceOpacity>();
        }
        for _ in 0..WARMUP {
            self.app.update();
        }
        self.verify(opacity.is_some());
    }
}

pub(super) fn summary(values: &mut [f64]) -> (f64, f64) {
    values.sort_unstable_by(f64::total_cmp);
    (
        values[(values.len() - 1) / 2],
        values[(values.len() * 95).div_ceil(100) - 1],
    )
}

#[test]
#[ignore = "release only, requires vanilla assets and an idle GPU"]
fn surface_frame_intervals() {
    let mut scene = Fixture::new(false);
    for size in SIZES {
        scene.resize(size);
        // Each mode appears twice in each position.
        for (round, order) in [
            [0, 1, 2],
            [2, 1, 0],
            [1, 2, 0],
            [0, 2, 1],
            [2, 0, 1],
            [1, 0, 2],
        ]
        .into_iter()
        .enumerate()
        {
            for mode in order {
                let (name, opacity) = MODES[mode];
                scene.warm(opacity);
                let first = opacity.map(|a| ids(&scene.app, scene.camera, scene.draw, a, size));
                let mut times = Vec::with_capacity(COUNT);
                for _ in 0..COUNT {
                    let start = Instant::now();
                    scene.app.update();
                    times.push(start.elapsed().as_secs_f64() * 1000.);
                    scene.verify(opacity.is_some());
                }
                let last = opacity.map(|a| ids(&scene.app, scene.camera, scene.draw, a, size));
                assert_eq!(first, last);
                let (median, p95) = summary(&mut times);
                eprintln!(
                    "frame,{},{},{round},{name},{median:.6},{p95:.6},{first:?}",
                    size.x, size.y
                );
            }
        }
    }
}

#[test]
#[ignore = "release only, requires vanilla assets and GPU timestamps"]
fn surface_gpu_spans() {
    let mut scene = Fixture::new(true);
    let paths = [
        "surface_ownership",
        "surface_composite",
        "surface_resolve_control",
    ]
    .map(|name| DiagnosticPath::new(format!("render/{name}/elapsed_gpu")));
    for size in SIZES {
        scene.resize(size);
        for (name, opacity) in MODES.into_iter().skip(1) {
            scene.warm(opacity);
            let mut spans = [const { Vec::new() }; 3];
            let mut previous = None;
            for _ in 0..COUNT * 3 {
                scene.app.update();
                scene.verify(true);
                let store = scene.app.world().resource::<DiagnosticsStore>();
                let measurements = paths.each_ref().map(|path| {
                    store
                        .get(path)
                        .and_then(|d| d.measurement())
                        .expect("GPU timestamps required")
                });
                let time = measurements[0].time;
                if previous == Some(time) || measurements.iter().any(|v| v.time != time) {
                    continue;
                }
                previous = Some(time);
                for (span, m) in spans.iter_mut().zip(measurements) {
                    span.push(m.value);
                }
                if spans[0].len() == COUNT {
                    break;
                }
            }
            for (values, path) in spans.iter_mut().zip(&paths) {
                assert_eq!(values.len(), COUNT);
                let (median, p95) = summary(values);
                eprintln!(
                    "gpu,{},{},{name},{},{median:.6},{p95:.6}",
                    size.x,
                    size.y,
                    path.as_str()
                );
            }
        }
    }
}
