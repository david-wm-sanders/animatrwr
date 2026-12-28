//! Compare the same physical viewport on a full and a padded target.
//! One supervised process per size, colour format and origin.
use super::*;
use crate::point_pool::tests::read_range;
use crate::render::test_support::camera::Shot;

impl Shot {
    fn inspect(&self, app: &App, images: [&[u8]; 4]) {
        let world = app.sub_app(RenderApp).world();
        let gpu = &world.resource::<Host>().pipes.renderer.gpu;
        let state = &world.resource::<Views>().states[&render_id(app, self.cam)];
        assert_eq!(
            state.key.format == wgpu::TextureFormat::Rgba16Float,
            self.hdr
        );
        let stream = &state.runner.stream;
        let refs = stream.live.validate(gpu);
        eprintln!("refs={refs}");
        self.check_samples(
            images,
            &state.tier.case.fixture.packed,
            gpu.2.backend,
            |offset, bytes| {
                [stream.live.raw_winners(), &stream.saved]
                    .map(|buffer| read_range(gpu, buffer, offset, bytes))
            },
        );
    }
}

fn exercise(app: &mut App) {
    app.insert_resource(ClearColor(Color::BLACK));
    let root = actor(app, 0.);
    let shot = Shot::new(app);
    let cam = shot.cam;
    app.world_mut().entity_mut(cam).insert(Route::Before);
    update_until(app, |app| {
        app.world().get::<SkeletonData>(root).is_some() && route(app, cam) == Route::Before
    });
    let reference = read(app, cam, Route::Before, false);
    app.world_mut().entity_mut(cam).insert(Route::Resident);
    let clean = resident(app, cam);
    assert!(reference == clean, "early and late opaque routes differ");
    let clean = shot.crop(&clean, "clean");
    failures::inspect(app, cam, Route::Resident);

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
    let front = shot.crop(&read(app, cam, Route::Resident, false), "front");
    assert!(front != rear);
    failures::inspect(app, cam, Route::Resident);
    shot.inspect(app, [&clean, &green, &rear, &front]);
}

#[test]
#[ignore = "Supervise each RWR_VIEW_WIDTH, RWR_VIEW_HDR and RWR_VIEW_OFFSET case separately"]
fn verify_bevy_resolution() {
    resident_case(exercise);
}
