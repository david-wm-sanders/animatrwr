//! CPU-only fringe test. Replay a partial grid pan against the actual
//! transformed points of an always-evaluated reference at every step.
use super::*;
use crate::{rotation::pose_controls::Roster, spawn_voxel_character_with_playback};

fn scene(roster: &Roster) -> (App, Entity, Vec<Entity>) {
    let mut app = plugin_tests::full_host();
    app.add_plugins(TransformPlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1. / 60.,
        )));
    let cam = camera(&mut app, Transform::IDENTITY);
    let world = app.world_mut();
    let clips = world
        .resource_mut::<Assets<_>>()
        .add(roster.library.clone());
    let mut roots = Vec::new();
    for (i, model) in (0_u16..).zip(&roster.models) {
        let model = world.resource_mut::<Assets<_>>().add(model.clone());
        let position = Vec3::new(f32::from(i % 17) - 8., 0., f32::from(i / 17) - 8.) * 65.;
        let id = spawn_voxel_character_with_playback(
            &mut world.commands(),
            model,
            clips.clone(),
            Transform::from_translation(position),
            AnimationPlayer {
                clip_name: "running".into(),
                time: 0.,
                speed: 1.,
                playing: true,
            },
        );
        roots.push(id);
    }
    world.flush();
    for _ in 0..3 {
        app.update();
    }
    (app, cam, roots)
}

fn pan(frame: u16) -> Transform {
    // Move 10 units per step with a deliberate 12-unit edge wobble.
    let x = 10. * (f32::from(frame) - 48.) + if frame.is_multiple_of(2) { 12. } else { -12. };
    let target = Vec3::new(x, 27.5, 0.);
    Transform::from_translation(target + Vec3::new(0.65, 0.8, 0.65) * (1933.75 * 0.3))
        .looking_at(target, Vec3::Y)
}

fn reference(roster: &Roster) -> Vec<Vec<Option<crate::poses::Pose>>> {
    let (mut app, cam, roots) = scene(roster);
    let projection = app.world().get::<Camera>(cam).unwrap().clip_from_view();
    let half = SkinnedUniforms::default().dimensions().unwrap().max_width() * 0.5;
    let extent = Vec2::new(projection.x_axis.x, projection.y_axis.y) * half;
    let pad = Vec2::ONE + 10. / Vec2::new(1920., 1080.);
    (0..97)
        .map(|frame| {
            let transform = pan(frame);
            app.world_mut().entity_mut(cam).insert(transform);
            app.update();
            let camera = projection * transform.to_matrix().inverse();
            roots
                .iter()
                .zip(&roster.models)
                .map(|(&id, model)| {
                    let pose = app.world().get::<SkeletonData>(id).unwrap();
                    let clip = camera * app.world().get::<Transform>(id).unwrap().to_matrix();
                    model
                        .points
                        .iter()
                        .any(|point| {
                            let skin = pose.skin_matrices[point.bone_index as usize];
                            let p =
                                clip * skin.transform_point3(point.position.as_vec3()).extend(1.);
                            p.w >= p.z && p.xy().abs().cmple(pad * p.w + extent).all()
                        })
                        .then_some(pose.skin_matrices)
                })
                .collect()
        })
        .collect()
}

#[test]
#[ignore = "CPU margin replay with the checked 274-model vanilla roster"]
fn margins() {
    let roster = Roster::load();
    assert_eq!(roster.models.len(), 274);
    let expected = reference(&roster);
    let visible = expected.iter().flatten().flatten().count();
    assert!(visible > 0);
    for margins in [[0.05, 0.05], [0.15, 0.15], [0.10, 0.10], [0.05, 0.10]] {
        let (mut app, cam, roots) = scene(&roster);
        app.world_mut().resource_mut::<ClipBounds>().margins = Some(margins);
        for &root in &roots {
            app.world_mut()
                .entity_mut(root)
                .insert(PoseEvaluationPolicy::WhenVisible);
        }
        let mut last = vec![false; roots.len()];
        let mut switches = 0;
        let mut skipped = 0;
        for (frame, required) in (0_u16..).zip(&expected) {
            app.world_mut().entity_mut(cam).insert(pan(frame));
            app.update();
            for (i, &root) in roots.iter().enumerate() {
                let deferred = pending(&app, root);
                if let Some(matrices) = required[i] {
                    assert!(!deferred, "missed {i} at {frame} with {margins:?}");
                    assert_eq!(
                        app.world().get::<SkeletonData>(root).unwrap().skin_matrices,
                        matrices
                    );
                }
                skipped += usize::from(deferred);
                switches += usize::from(frame > 1 && deferred != last[i]);
                last[i] = deferred;
            }
        }
        let cache = app.world().resource::<ClipBounds>();
        assert_eq!(cache.stats.builds, roots.len());
        assert_eq!(cache.stats.hits, roots.len() * (expected.len() - 1));
        assert!(skipped > 0);
        let bytes = cache.radii.capacity() * size_of::<(Key, Option<f32>)>();
        eprintln!(
            "margin={margins:?} visible={visible} skipped={skipped} switches={switches} builds={} hits={} cold={:?} capacity={} payload={bytes}",
            cache.stats.builds,
            cache.stats.hits,
            cache.stats.time,
            cache.radii.capacity()
        );
    }
}
