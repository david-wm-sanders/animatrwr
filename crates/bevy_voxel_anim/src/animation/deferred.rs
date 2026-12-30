//! Feed one update of conservative exclusion at a time. This exercises the
//! real serial system independently of the camera and frustum calculations.
use super::{
    paused::{paused_arm, tick, tip},
    *,
};
use crate::plugin_tests;

fn exclude(app: &mut App, root: Entity, distance: f32) {
    app.world_mut()
        .get_mut::<PoseState>(root)
        .unwrap()
        .outside_distance = Some(distance);
}

fn pair() -> (App, Entity, Entity) {
    let (mut app, reference) = paused_arm();
    let root = plugin_tests::spawn_paused_arm(app.world_mut());
    app.world_mut()
        .entity_mut(root)
        .insert(PoseEvaluationPolicy::WhenVisible);
    app.update();
    app.update();
    (app, reference, root)
}

fn compare(app: &App, reference: Entity, root: Entity, fresh: bool) {
    let world = app.world();
    let clocks = |e| {
        let player = world.get::<AnimationPlayer>(e).unwrap();
        let blend = world.get::<ClipTransition>(e).unwrap().outgoing.as_ref();
        (
            player.time,
            player.playing,
            blend.map(|c| (c.time, c.elapsed, c.playing)),
        )
    };
    assert_eq!(clocks(reference), clocks(root));
    assert_eq!(world.get::<PoseState>(root).unwrap().pending, !fresh);
    if fresh {
        let expected = world.get::<SkeletonData>(reference).unwrap();
        let actual = world.get::<SkeletonData>(root).unwrap();
        assert_eq!(expected.particle_positions, actual.particle_positions);
        assert_eq!(expected.bone_matrices, actual.bone_matrices);
        assert_eq!(expected.skin_matrices, actual.skin_matrices);
    }
}

#[test]
fn reverse_loop_and_moving_blend_resume_at_the_current_sample() {
    let (mut app, reference, root) = pair();
    let start = tick(&app, root);
    for e in [reference, root] {
        app.world_mut()
            .get_mut::<AnimationPlayer>(e)
            .unwrap()
            .playing = true;
    }
    for _ in 0..3 {
        exclude(&mut app, root, 50.);
        app.update();
        compare(&app, reference, root, false);
        assert_eq!(tick(&app, root), start);
    }
    let world = app.world_mut();
    let mut actors = world.query::<(&mut AnimationPlayer, &mut ClipTransition)>();
    for (mut player, mut transition) in actors.iter_mut(world) {
        assert_eq!(player.time, 1.75);
        player.play_clip(&mut transition, "once", 0.5);
        player.speed = 1.;
    }
    // Re-enter halfway through the blend. Leave again as it finishes.
    for fresh in [false, true, false, false, true] {
        let last = tick(&app, root);
        if !fresh {
            exclude(&mut app, root, 50.);
        }
        app.update();
        compare(&app, reference, root, fresh);
        assert_eq!(tick(&app, root) != last, fresh);
    }
    assert!(
        app.world()
            .get::<ClipTransition>(root)
            .unwrap()
            .outgoing
            .is_none()
    );
}

#[test]
fn off_camera_finishes_keep_query_order_and_never_repeat_on_return() {
    let (mut app, reference) = paused_arm();
    // Mirror playback's query history. A fresh query made after both tables
    // exist can discover them in a different order from the running system.
    let mut actors = app.world_mut().query::<PlaybackActor>();
    let [root, other] = std::array::from_fn(|_| {
        let root = plugin_tests::spawn_paused_arm(app.world_mut());
        app.world_mut()
            .entity_mut(root)
            .insert(PoseEvaluationPolicy::WhenVisible);
        root
    });
    app.update();
    let mut order = Vec::new();
    for ((id, _, mut player, ..), ..) in actors.iter_mut(app.world_mut()) {
        order.push(id);
        player.clip_name = "once".into();
        player.playing = true;
        if id != other {
            player.time = 0.875;
            player.speed = 1.;
        }
    }
    let start = tick(&app, root);
    for step in 0..4 {
        if step < 2 {
            exclude(&mut app, root, 10.);
            exclude(&mut app, other, 10.);
        }
        app.update();
        let messages = app.world().resource::<Messages<AnimationFinished>>();
        let finished: Vec<_> = messages
            .iter_current_update_messages()
            .map(|event| {
                assert_eq!(event.clip_name, "once");
                event.entity
            })
            .collect();
        assert_eq!(finished, if step == 0 { order.as_slice() } else { &[] });
        compare(&app, reference, root, step >= 2);
        assert_eq!(tick(&app, root) == start, step < 2);
    }
    assert_eq!(tip(&app, root).x, 2.);
    assert_eq!(tip(&app, other).x, 0.);
}

#[test]
fn paused_seek_catches_up_on_policy_change_removal_or_nearby_camera() {
    let (mut app, _, root) = pair();
    let nearby = PoseEvaluationPolicy::WhenVisibleOrNearby { radius: 5. };
    for (time, policy) in [
        (0.25, Some(nearby)),
        (0.5, None),
        (0.75, Some(PoseEvaluationPolicy::Always)),
    ] {
        app.world_mut()
            .entity_mut(root)
            .insert(PoseEvaluationPolicy::WhenVisible);
        app.update();
        let before = tick(&app, root);
        app.world_mut()
            .get_mut::<AnimationPlayer>(root)
            .unwrap()
            .time = time;
        exclude(&mut app, root, 20.);
        app.update();
        assert_eq!(tick(&app, root), before);
        if let Some(policy) = policy {
            app.world_mut().entity_mut(root).insert(policy);
        } else {
            app.world_mut()
                .entity_mut(root)
                .remove::<PoseEvaluationPolicy>();
        }
        exclude(&mut app, root, 20.);
        app.update();
        assert_eq!(tip(&app, root).x, 2. * time);
    }
    app.world_mut().entity_mut(root).insert(nearby);
    app.update();
    app.world_mut()
        .get_mut::<AnimationPlayer>(root)
        .unwrap()
        .time = 1.;
    exclude(&mut app, root, 5.25);
    app.update();
    assert_eq!(tip(&app, root).x, 1.5);
    exclude(&mut app, root, 5.);
    app.update();
    assert_eq!(tip(&app, root).x, 2.);
}

#[test]
fn uncertain_visibility_and_invalid_radii_keep_poses_current() {
    use PoseEvaluationPolicy::{Always, WhenVisible, WhenVisibleOrNearby};

    let (mut app, reference, root) = pair();
    for (policy, distance) in [
        (Always, Some(10.)),
        (WhenVisible, None),
        (WhenVisible, Some(f32::NAN)),
        (WhenVisibleOrNearby { radius: -1. }, Some(10.)),
        (WhenVisibleOrNearby { radius: f32::NAN }, Some(10.)),
    ] {
        app.world_mut().entity_mut(root).insert(policy);
        app.update();
        for e in [reference, root] {
            app.world_mut()
                .get_mut::<AnimationPlayer>(e)
                .unwrap()
                .playing = true;
        }
        if let Some(distance) = distance {
            exclude(&mut app, root, distance);
        }
        app.update();
        compare(&app, reference, root, true);
    }
}

#[test]
fn unavailable_and_invalid_samples_keep_a_paused_pose_pending() {
    let (mut app, _, root) = pair();
    app.world_mut()
        .get_mut::<AnimationPlayer>(root)
        .unwrap()
        .time = 0.5;
    exclude(&mut app, root, 20.);
    app.update();
    let id = app.world().get::<AnimationSet>(root).unwrap().0.id();
    let mut library = app
        .world_mut()
        .resource_mut::<Assets<VoxelAnimationAsset>>()
        .remove(id)
        .unwrap();
    app.update();
    assert!(app.world().get::<PoseState>(root).unwrap().pending);
    library.clips[0].keyframes[1].positions.clear();
    app.world_mut()
        .resource_mut::<Assets<_>>()
        .insert(id, library)
        .unwrap();
    app.update();
    assert!(app.world().get::<PoseState>(root).unwrap().pending);
    assert_eq!(tip(&app, root).x, 0.25);
    app.world_mut()
        .resource_mut::<Assets<_>>()
        .insert(id, plugin_tests::clips())
        .unwrap();
    app.update();
    assert!(!app.world().get::<PoseState>(root).unwrap().pending);
    assert_eq!(tip(&app, root).x, 1.);
}
