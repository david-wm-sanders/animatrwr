//! Read both cameras after exactly one update per scripted input.
use super::{super::recovery, activate, demand, install};
use crate::{
    PoseEvaluationPolicy, VoxelPlaybackExecution, VoxelPlaybackStatus,
    animation::PoseState,
    components::{AnimationFinished, AnimationPlayer, ClipTransition, SkeletonData},
    plugin_tests::spawn_paused_arm,
    render::test_support::camera::Shot,
};
use bevy::{camera::primitives::Aabb, prelude::*};
use gpu_benchmark::supervision;

#[derive(Debug, PartialEq)]
struct Frame {
    images: [blake3::Hash; 2],
    clock: (String, f32, bool),
    blend: Option<(String, f32, f32)>,
    finishes: Vec<(Entity, String)>,
    pose: Option<blake3::Hash>,
}

fn pose(world: &World, root: Entity) -> blake3::Hash {
    let skeleton = world.get::<SkeletonData>(root).unwrap();
    let child = world.get::<Children>(root).unwrap()[0];
    let bounds = world.get::<Aabb>(child).unwrap();
    let mut hash = blake3::Hasher::new();
    for position in &skeleton.particle_positions {
        hash.update(bytemuck::bytes_of(&position.to_array()));
    }
    for matrix in skeleton.bone_matrices.iter().chain(&skeleton.skin_matrices) {
        hash.update(bytemuck::bytes_of(&matrix.to_cols_array()));
    }
    for v in [bounds.center, bounds.half_extents] {
        hash.update(bytemuck::bytes_of(&v.to_array()));
    }
    hash.finalize()
}

fn trace(
    app: &mut App,
    cameras: [Entity; 2],
    root: Entity,
    policy: PoseEvaluationPolicy,
) -> Vec<Frame> {
    let [first, second] = cameras;
    app.world_mut().entity_mut(root).insert((
        policy,
        Transform::from_xyz(-40., 0., 0.),
        AnimationPlayer {
            clip_name: "swing".into(),
            time: 0.,
            speed: 1.,
            playing: true,
        },
        ClipTransition::default(),
    ));
    for _ in 0..4 {
        app.update();
    }
    let mut frames = Vec::new();
    let mut events = app
        .world()
        .resource::<Messages<AnimationFinished>>()
        .get_cursor_current();
    // Both cameras keep a stationary reference in view. At the left
    // edge the extended tip arrives before the base of the arm.
    for (case, x, camera_x, outside) in [
        ("away", -40., 0., true),
        ("seek", -40., 0., true),
        ("guard", -10.2, 0., false),
        ("limb", -9.98, 0., false),
        ("resume", -9.98, 40., true),
        ("pan", -9.98, -2., false),
        ("away", -40., 0., true),
        ("switch", -40., 0., true),
        ("blend", 40., 0., false),
        ("finish", -40., 0., true),
        ("return", 0., 0., false),
    ] {
        let world = app.world_mut();
        world.get_mut::<Transform>(first).unwrap().translation.x = camera_x;
        world.get_mut::<Transform>(root).unwrap().translation.x = x;
        let (mut player, mut blend) = world
            .query::<(&mut AnimationPlayer, &mut ClipTransition)>()
            .get_mut(world, root)
            .unwrap();
        match case {
            "seek" => {
                player.playing = false;
                player.time = 1.;
            }
            "resume" => player.playing = true,
            "switch" => player.play_clip(&mut blend, "once", 0.5),
            "finish" => player.time = 0.999,
            _ => {}
        }
        let images = [
            recovery::frame(app, first, case)[0].samples,
            recovery::snapshot(app, second, case, std::time::Duration::ZERO)[0].samples,
        ];
        let world = app.world();
        let player = world.get::<AnimationPlayer>(root).unwrap();
        let transition = world.get::<ClipTransition>(root).unwrap();
        let pending = world.get::<PoseState>(root).unwrap().pending();
        assert_eq!(
            pending,
            outside && policy == PoseEvaluationPolicy::WhenVisible,
            "{case}"
        );
        let finishes: Vec<_> = events
            .read(world.resource())
            .map(|e| (e.entity, e.clip_name.clone()))
            .collect();
        assert_eq!(finishes.len(), usize::from(case == "finish"));
        if case == "blend" {
            assert!(transition.outgoing.is_some());
        }
        frames.push(Frame {
            images,
            clock: (player.clip_name.clone(), player.time, player.playing),
            blend: transition
                .outgoing
                .as_ref()
                .map(|b| (b.clip_name.clone(), b.time, b.elapsed)),
            finishes,
            pose: (!outside).then(|| pose(world, root)),
        });
    }
    assert_ne!(frames[0].images[0], frames[3].images[0]);
    assert_ne!(frames[0].images[1], frames[8].images[1]);
    frames
}

#[test]
#[ignore = "Supervised Ultra first-frame parity with two disjoint views"]
fn reentry() {
    let variants = super::batches::variants();
    let (mut app, first) = demand::host();
    super::batches::register(&mut app);
    compare(app, first, &variants);
}

#[test]
#[ignore = "Supervised Ultra public serial playback with two disjoint views"]
fn public_serial() {
    public_reentry(VoxelPlaybackExecution::Serial);
}

#[cfg(feature = "parallel-playback")]
#[test]
#[ignore = "Supervised Ultra public parallel playback with two disjoint views"]
fn public_parallel() {
    public_reentry(VoxelPlaybackExecution::Parallel);
}

fn public_reentry(execution: VoxelPlaybackExecution) {
    use crate::animation::parallel::{PLAYBACK_BATCH_SIZE, trial};
    assert_eq!(trial(), Some(PLAYBACK_BATCH_SIZE));
    let (app, first) = demand::host_with_playback(execution);
    let status = app.world().resource::<VoxelPlaybackStatus>();
    assert_eq!(status.effective, execution);
    assert_eq!(status.fallback, None);
    // No trial systems or resource swaps in the public plugin runs.
    compare(app, first, &[]);
}

fn compare(mut app: App, first: Entity, variants: &[String]) {
    install(&mut app);
    let second = Shot::new(&mut app).cam;
    app.world_mut().get_mut::<Camera>(second).unwrap().order = 1;
    supervision::admit(&mut app, "actors").unwrap();
    for (camera, x) in [(first, 0.), (second, 40.)] {
        app.world_mut()
            .entity_mut(camera)
            .insert(Transform::from_xyz(x, 2., 10.));
        let anchor = spawn_paused_arm(app.world_mut());
        app.world_mut()
            .get_mut::<crate::components::PendingVoxelCharacter>(anchor)
            .unwrap()
            .transform = Transform::from_xyz(x + 3., 0., -5.);
    }
    let root = spawn_paused_arm(app.world_mut());
    let cameras = [first, second];
    for camera in cameras {
        activate(&mut app, camera);
    }
    supervision::admit_timing(&mut app, "reentry").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    let reference = trace(&mut app, cameras, root, PoseEvaluationPolicy::Always);
    if variants.is_empty() {
        let candidate = trace(&mut app, cameras, root, PoseEvaluationPolicy::WhenVisible);
        assert_eq!(reference, candidate);
    }
    for variant in variants {
        super::batches::configure(app.world_mut(), variant);
        for policy in [
            PoseEvaluationPolicy::Always,
            PoseEvaluationPolicy::WhenVisible,
        ] {
            let candidate = trace(&mut app, cameras, root, policy);
            assert_eq!(reference.len(), candidate.len());
            for (i, (a, b)) in reference.iter().zip(&candidate).enumerate() {
                assert_eq!(a, b, "{variant} {policy:?} frame {i}");
            }
            eprintln!("matched,{variant},{policy:?}");
        }
    }
    for (i, a) in reference.iter().enumerate() {
        eprintln!("parity,{i},{},{}", a.images[0], a.images[1]);
    }
    supervision::boundary(&mut app, "after").unwrap();
}
