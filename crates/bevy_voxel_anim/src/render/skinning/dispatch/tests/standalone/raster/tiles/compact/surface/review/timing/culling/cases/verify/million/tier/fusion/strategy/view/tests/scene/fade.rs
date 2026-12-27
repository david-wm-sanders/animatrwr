//! Stage 9.3: one independently sorted cloud and ordinary Bevy draws.
use super::*;
use crate::{SurfaceFade, VoxelCameraFade, VoxelSurfaceOpacity};
use bevy::core_pipeline::tonemapping::DebandDither;
use live::Subject;

fn camera_for(app: &mut App, character: Entity, order: isize, distance: f32) -> Entity {
    let id = camera(
        app,
        order,
        viewport(0, 0, SIZE.x, SIZE.y),
        Vec3::Z * distance,
    );
    app.world_mut().entity_mut(id).insert((
        Route::Live,
        Subject {
            character,
            bounded: false,
        },
        Hdr,
        DebandDither::Disabled,
    ));
    app.world_mut()
        .get_mut::<BevyCamera>(id)
        .unwrap()
        .clear_color = Color::linear_rgb(0.25, 0.25, 0.25).into();
    id
}

fn picture(app: &mut App, cam: Entity, fx: SurfaceFade) -> Vec<u8> {
    let character = app.world().get::<Subject>(cam).unwrap().character;
    app.world_mut().entity_mut(cam).insert(VoxelSurfaceOpacity {
        character,
        fade: fx,
    });
    app.update();
    let image = screenshot(app, cam);
    let id = render_id(app, cam);
    let world = app.sub_app(RenderApp).world();
    let frame = world.get::<Frame>(id);
    match route(app, cam) {
        Route::Hidden => assert!(frame.is_none()),
        Route::Live => {
            let (gpu, view) = state(app, cam);
            if frame.unwrap().fade.is_some() {
                let before = read_buffer(gpu, &view.runner.stream.live.opaque_depth);
                let after = read_buffer(gpu, view.surface.observed.as_ref().unwrap());
                assert!(before == after, "transparent item changed depth");
            }
        }
        other => panic!("unexpected route {other:?}"),
    }
    image
}

fn uniform(app: &mut App, cam: Entity, value: f32) -> Vec<u8> {
    picture(app, cam, SurfaceFade::Uniform(value))
}

fn sweep(app: &mut App, cam: Entity, progress: f32) -> Vec<u8> {
    picture(
        app,
        cam,
        SurfaceFade::Sweep {
            progress,
            bottom: 0.,
            top: 55.,
            width: 165.,
            padding: 6.,
        },
    )
}

fn rgb(pixel: &[u8]) -> Vec3 {
    let linear = |byte: u8| {
        let x = f32::from(byte) / 255.;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    Vec3::new(linear(pixel[0]), linear(pixel[1]), linear(pixel[2]))
}

fn halves(background: &[u8], solid: &[u8], half: &[u8]) {
    let mut error = 0f32;
    let mut changed = 0;
    for i in (0..background.len()).step_by(4) {
        let a = rgb(&background[i..]);
        let b = rgb(&solid[i..]);
        let result = rgb(&half[i..]);
        error = error.max((result - a.midpoint(b)).abs().max_element());
        changed += usize::from(a != b);
    }
    eprintln!("linear_half,{changed},{error}");
    assert!(changed > 100 && error < 0.012);
}

// Move the subject and its camera together across fixed glass so the
// projected pose stays the same while the depth order reverses.
fn glass_order(app: &mut App, cam: Entity) {
    let subject = app.world().get::<Subject>(cam).unwrap().character;
    let glass = panel(app, Vec3::ZERO, Color::srgba(0., 0., 1., 0.5), true);
    ready(app, cam, |image| image[2] > 180);
    let mut images = Vec::new();
    for z in [30., -30.] {
        for entity in [subject, cam] {
            app.world_mut()
                .get_mut::<Transform>(entity)
                .unwrap()
                .translation
                .z += z;
        }
        let clear = uniform(app, cam, 0.);
        let solid = uniform(app, cam, 1.);
        let half = uniform(app, cam, 0.5);
        distances(app, cam);
        halves(&clear, &solid, &half);
        images.push(half);
        for entity in [subject, cam] {
            app.world_mut()
                .get_mut::<Transform>(entity)
                .unwrap()
                .translation
                .z -= z;
        }
    }
    assert!(
        images[0] != images[1],
        "sorting did not follow the moving subject"
    );
    // Report the retained mesh sort key after changing its transform alone.
    app.world_mut()
        .get_mut::<Transform>(glass)
        .unwrap()
        .translation
        .z = 40.;
    uniform(app, cam, 0.5);
    distances(app, cam);
    app.world_mut().despawn(glass);
}

fn distances(app: &App, cam: Entity) {
    use bevy::{
        core_pipeline::core_3d::Transparent3d, render::render_phase::ViewSortedRenderPhases,
    };
    let world = app.sub_app(RenderApp).world();
    let view = world.get::<ExtractedView>(render_id(app, cam)).unwrap();
    let phases = world.resource::<ViewSortedRenderPhases<Transparent3d>>();
    let phase = phases.get(&view.retained_view_entity).unwrap();
    for draw in phase.items.values() {
        eprintln!("sorted,{:?},{}", draw.entity.1, draw.distance);
    }
}

fn authored_alpha(app: &mut App, cam: Entity, clear: &[u8]) {
    let alpha = 128. / 255.;
    let full = uniform(app, cam, alpha);
    let combined = uniform(app, cam, alpha * 0.5);
    // Rebuild only the pilot's in-memory point buffer. The installed
    // model and the ordinary billboard assets stay unchanged.
    for value in [alpha, 0.] {
        let world = app.sub_app_mut(RenderApp).world_mut();
        world.resource_mut::<Views>().states.clear();
        let mut host = world.resource_mut::<Host>();
        host.translucent = true;
        for point in &mut host.model.points {
            point.color.alpha = value;
        }
        if value == 0. {
            assert!(uniform(app, cam, 1.) == clear);
        } else {
            assert!(uniform(app, cam, 1.) == full);
            assert!(uniform(app, cam, 0.5) == combined);
        }
    }
}

// A CPU check independent of the fade shader. Count *all* projected
// billboards but blend only the winner, even for many layers of sleeve.
fn reference(app: &App, cam: Entity, reveal: &[u8]) -> usize {
    let (gpu, view) = state(app, cam);
    let model = &app.sub_app(RenderApp).world().resource::<Host>().model;
    let runner = &view.runner;
    let records = words::<[u32; 6]>(gpu, &runner.scratch.records[0]);
    let centres = words::<[f32; 4]>(gpu, &runner.scratch.centres);
    let owners = words::<Pair>(gpu, runner.stream.live.raw_winners());
    let saved = words::<Pair>(gpu, &runner.stream.saved);
    let mut layers = vec![0u32; PIXELS * 4];
    let mut torso = vec![false; PIXELS * 4];
    for (point, &[left, top, right, bottom, ..]) in model.points.iter().zip(&records) {
        for y in top / 256..bottom.div_ceil(256) {
            for x in left / 256..right.div_ceil(256) {
                for (lane, (dx, dy)) in [(96, 32), (224, 96), (32, 160), (160, 224)]
                    .into_iter()
                    .enumerate()
                {
                    if (left..right).contains(&(x * 256 + dx))
                        && (top..bottom).contains(&(y * 256 + dy))
                    {
                        let index = slot((y * SIZE.x + x) as usize, lane);
                        layers[index] += 1;
                        torso[index] |= matches!(point.bone_index, 5 | 6 | 8 | 9);
                    }
                }
            }
        }
    }
    let mut error = 0f32;
    let (mut thin, mut thick, mut crossing) = (0, 0, 0);
    'pixel: for pixel in 0..PIXELS {
        let grey = Vec3::splat(0.25);
        let mut mixed = Vec3::ZERO;
        for lane in 0..4 {
            let index = slot(pixel, lane);
            let [depth, id] = owners[index];
            let colour = saved[index][1];
            assert_eq!(layers[index] == 0, id == 0);
            if id == 0 {
                // Exterior ink is covered by the whole-image midpoint test.
                if colour != 0 {
                    continue 'pixel;
                }
                mixed += grey;
                continue;
            }
            let source = ((id - 1) / 2) as usize;
            assert_eq!(depth, records[source][4]);
            let point = &model.points[source];
            thin += usize::from(layers[index] == 1);
            thick += usize::from(layers[index] >= 8);
            if torso[index] && matches!(point.bone_index, 11 | 13) {
                let wrist = if point.bone_index == 13 { 6 } else { 7 };
                let distance = point
                    .position
                    .as_vec3()
                    .distance(model.rest_particle_positions[wrist]);
                crossing += usize::from(distance < 3.);
            }
            let height = centres[source][1];
            let k = ((110. - height) / 165.).clamp(0., 1.);
            let body = Vec4::from_array(colour.to_le_bytes().map(f32::from)).truncate() / 255.;
            mixed += grey.lerp(body, k * k * (3. - 2. * k));
        }
        error = error.max(
            (mixed * 0.25 - rgb(&reveal[4 * pixel..]))
                .abs()
                .max_element(),
        );
    }
    eprintln!("reference,{thin},{thick},{crossing},{error}");
    assert!(thin > 0 && thick > 0 && error < 0.012);
    crossing
}

fn crossing(app: &mut App, front: Entity, cam: Entity, clear: &[u8]) {
    let mut hand = 0;
    for time in [0., 0.2, 0.1] {
        app.world_mut()
            .get_mut::<crate::components::AnimationPlayer>(front)
            .unwrap()
            .time = time;
        let solid = uniform(app, cam, 1.);
        halves(clear, &solid, &uniform(app, cam, 0.5));
        let reveal = sweep(app, cam, 0.5);
        hand += reference(app, cam, &reveal);
    }
    assert!(hand > 0, "no hand in front of torso");
}

fn exercise_fade(app: &mut App) {
    let front = actor(app, 0.1);
    let cam = camera_for(app, front, 0, 100.);
    update_until(app, |app| {
        app.world().get::<SkeletonData>(front).is_some() && route(app, cam) == Route::Live
    });
    let clear = uniform(app, cam, 0.);
    let solid = uniform(app, cam, 1.);
    let half = uniform(app, cam, 0.5);
    halves(&clear, &solid, &half);
    let reveal = sweep(app, cam, 0.5);
    assert!(reveal != half);
    crossing(app, front, cam, &clear);
    let transition = uniform(app, cam, 0.99999);
    let delta = transition
        .iter()
        .zip(&solid)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap();
    eprintln!("transition,{delta}");
    assert!(sweep(app, cam, 1.) == solid);
    assert!(sweep(app, cam, 0.5) == reveal);
    assert!(sweep(app, cam, 0.) == clear);
    app.world_mut().get_mut::<Subject>(cam).unwrap().bounded = true;
    assert!(uniform(app, cam, 0.5) == half);
    assert!(sweep(app, cam, 0.5) == reveal);
    let (_, view) = state(app, cam);
    eprintln!(
        "bounded,{:?},{}",
        view.key.extent,
        view.runner.stream.saved.size()
    );
    assert!(view.key.extent.x < SIZE.x);
    assert!(uniform(app, cam, 1.) == solid);
    glass_order(app, cam);
    let rear = actor(app, 0.25);
    update_until(app, |app| app.world().get::<SkeletonData>(rear).is_some());
    app.world_mut()
        .get_mut::<Transform>(rear)
        .unwrap()
        .translation
        .z -= 40.;
    update_until(app, |app| {
        app.world()
            .resource::<VoxelRenderStatus>()
            .view(cam)
            .is_some_and(|r| r.submitted() == 1)
    });
    let background = uniform(app, cam, 0.);
    let both = uniform(app, cam, 0.5);
    assert!(background != clear && both != half);
    halves(&background, &uniform(app, cam, 1.), &both);
    let wall = panel(app, Vec3::Z * 40., Color::srgb(1., 0., 0.), false);
    ready(app, cam, |x| x[0] > 230 && x[1] < 20);
    let blocked = uniform(app, cam, 0.);
    assert!(uniform(app, cam, 0.5) == blocked);
    app.world_mut().despawn(wall);
    app.world_mut().despawn(rear);
    assert!(uniform(app, cam, 1.) == solid);
    check_capsule(app, front, cam, &clear, &solid);
    authored_alpha(app, cam, &clear);
    assert!(delta <= 1);
}

fn check_capsule(app: &mut App, front: Entity, cam: Entity, clear: &[u8], solid: &[u8]) {
    // The camera follows the bind skeleton axis, not the point cloud AABB.
    let axis = app
        .world()
        .get::<GlobalTransform>(front)
        .unwrap()
        .transform_point(Vec3::new(0.5, 28., 0.5));
    let midpoint_distance = crate::proximity::CameraCapsule::MIDPOINT;
    let near = camera_for(app, front, 1, midpoint_distance);
    app.world_mut()
        .get_mut::<Transform>(near)
        .unwrap()
        .translation = axis + Vec3::Z * midpoint_distance;
    let close = uniform(app, near, 0.5);
    app.world_mut().entity_mut(near).insert(VoxelCameraFade);
    let midpoint = uniform(app, near, 1.);
    let factor = app
        .sub_app(RenderApp)
        .world()
        .resource::<live::Subjects>()
        .0[&render_id(app, near)]
        .effect
        .x;
    eprintln!("capsule,{axis:?},{factor}");
    assert!((factor - 0.5).abs() < 1e-6);
    assert!(midpoint == close);
    app.world_mut()
        .get_mut::<Transform>(near)
        .unwrap()
        .translation = axis + Vec3::Z * 12.;
    assert!(uniform(app, near, 1.) == clear);
    assert_eq!(route(app, near), Route::Hidden);
    assert!(uniform(app, cam, 1.) == solid);
}

#[test]
#[ignore = "Requires supervised GPU and installed vanilla cowboy"]
fn verify_bevy_fade() {
    supervised_case(exercise_fade);
}
