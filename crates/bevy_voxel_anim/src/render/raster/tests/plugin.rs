//! Only the ordinary plugin is installed. There is no Host, research
//! adapter, bench-only render system or readback in the production path.
mod composition;
mod demand;
mod dispatch;
mod lifetime;
mod occlusion;
mod playback;
mod qualification;
mod recovery;
mod resident;
mod routing;
mod view;
use crate::{
    VoxelPath, VoxelRasterBudget, VoxelRasterCamera, VoxelRasterIssue, VoxelRenderPreferences,
};
use crate::{
    VoxelRenderStatus,
    render::test_support::{
        camera::Shot,
        scene::{self, running_cowboy, spawn_actor},
        screenshot, supervised_device, update_until,
    },
};
use bevy::prelude::*;

const LIMIT: u64 = 4 << 30;

fn selected(app: &App, cam: Entity) -> bool {
    app.world()
        .resource::<VoxelRenderStatus>()
        .raster(cam)
        .is_some_and(crate::VoxelRasterReport::matches_request)
}

fn activate(app: &mut App, cam: Entity) {
    app.world_mut().entity_mut(cam).insert(VoxelRasterCamera);
    let mut last = None;
    for _ in 0..300 {
        app.update();
        let status = app.world().resource::<VoxelRenderStatus>();
        let report = status.raster(cam);
        let issue = report.map(|r| r.issue);
        if last != issue {
            eprintln!("raster,{report:?}");
            last = issue;
        }
        if selected(app, cam) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("No raster composite");
}

fn run(path: VoxelPath, exercise: fn(&mut App)) {
    supervised_device(
        |app, _| {
            app.insert_resource(VoxelRenderPreferences::new(path, default()))
                .insert_resource(VoxelRasterBudget(LIMIT))
                .add_plugins(crate::VoxelAnimPlugin);
        },
        exercise,
    );
}

#[test]
#[ignore = "Supervised standalone plugin, embedded arm and cached indirect handoff"]
fn verify_bevy_plugin() {
    run(VoxelPath::ComputeIndirect, |app| {
        crate::plugin_tests::spawn_paused_arm(app.world_mut());
        let cam = Shot::new(app).cam;
        let ordinary = |a: &App| {
            a.world()
                .resource::<VoxelRenderStatus>()
                .view(cam)
                .is_some_and(|r| r.active() == Some(VoxelPath::ComputeIndirect))
        };
        update_until(app, ordinary);
        let reference = screenshot(app, cam);
        activate(app, cam);
        let clean = screenshot(app, cam);
        assert!(selected(app, cam));
        assert!(clean.as_chunks::<4>().0.iter().any(|p| p[2] > 100));
        app.insert_resource(VoxelRasterBudget(1));
        update_until(app, |a| {
            ordinary(a)
                && a.world()
                    .resource::<VoxelRenderStatus>()
                    .raster(cam)
                    .is_some_and(|r| {
                        r.issue == Some(VoxelRasterIssue::Budget)
                            && r.fallback == Some(VoxelPath::ComputeIndirect)
                    })
        });
        assert!(reference == screenshot(app, cam));
        app.insert_resource(VoxelRasterBudget(LIMIT));
        activate(app, cam);
        let repeat = screenshot(app, cam);
        assert!(
            clean == repeat,
            "restored image differs at {} bytes",
            clean.iter().zip(&repeat).filter(|(a, b)| a != b).count()
        );
        // At z=100 the 180 px viewport and narrow FOV produce >64 tiles per point.
        app.world_mut()
            .entity_mut(cam)
            .insert(Projection::Perspective(PerspectiveProjection {
                fov: 0.02,
                ..default()
            }));
        let zoom = screenshot(app, cam);
        assert!(selected(app, cam));
        assert!(zoom != clean && zoom.as_chunks::<4>().0.iter().any(|p| p[2] > 100));
        app.world_mut()
            .entity_mut(cam)
            .remove::<VoxelRasterCamera>();
        update_until(app, ordinary);
        assert!(
            app.world()
                .resource::<VoxelRenderStatus>()
                .raster(cam)
                .is_none()
        );
    });
}

#[test]
#[ignore = "Supervised camera hashes compared with the 3C fixture"]
fn verify_bevy_plugin_camera() {
    run(VoxelPath::VertexDirect, |app| {
        app.insert_resource(ClearColor(Color::BLACK));
        let (model, clip) = running_cowboy();
        let points = crate::point_buffer::pack_points(&model.points);
        spawn_actor(app, model, clip, 0.);
        let shot = Shot::new(app);
        let cam = shot.cam;
        activate(app, cam);
        let clean = shot.crop(&screenshot(app, cam), "clean");
        let first = shot.first();
        scene::panel(app, Vec3::NEG_Z * 42., Color::srgb(0., 1., 0.), false);
        let green = shot.crop(&scene::ready(app, cam, |p| p[first + 1] > 230), "opaque");
        let pane = scene::panel(
            app,
            Vec3::NEG_Z * 30.,
            Color::linear_rgba(1., 0., 0., 0.5),
            true,
        );
        let rear = shot.crop(
            &scene::ready(app, cam, |p| p[first] > 100 && p[first + 1] < 220),
            "rear",
        );
        app.world_mut()
            .get_mut::<Transform>(pane)
            .unwrap()
            .translation
            .z = 40.;
        let front = shot.crop(&screenshot(app, cam), "front");
        assert!(front != rear);

        assert!(selected(app, cam));
        assert!(clean != green && rear != green);
        resident::check_samples(app, &shot, &points, [&clean, &green, &rear, &front]);
    });
}

#[test]
#[ignore = "Supervise with either packed atomics or subgroup features withheld"]
fn verify_bevy_plugin_fallback() {
    run(VoxelPath::VertexDirect, |app| {
        crate::plugin_tests::spawn_paused_arm(app.world_mut());
        let cam = Shot::new(app).cam;
        app.world_mut().entity_mut(cam).insert(VoxelRasterCamera);
        update_until(app, |a| {
            a.world()
                .resource::<VoxelRenderStatus>()
                .raster(cam)
                .is_some_and(|r| {
                    r.issue == Some(VoxelRasterIssue::Device)
                        && r.fallback == Some(VoxelPath::VertexDirect)
                        && !r.matches_request()
                        && r.composed == 0
                        && r.billboards == 1
                })
        });
        let fallback = screenshot(app, cam);
        let views = app
            .sub_app(bevy::render::RenderApp)
            .world()
            .resource::<super::Views>();
        assert!(views.pipes.is_empty() && views.states.is_empty());
        app.world_mut()
            .entity_mut(cam)
            .remove::<VoxelRasterCamera>();
        assert!(fallback == screenshot(app, cam));
    });
}
