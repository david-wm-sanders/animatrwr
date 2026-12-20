use super::*;
use crate::plugins::viewer::{
    ViewerMode,
    camera::ViewerCamera,
    i18n,
    input::{Control, Dialog, registered_controls},
    tests::{embedded_viewer_with, type_key, with_catalog},
    ui::tools::{Tool, tests::enable_tools},
};
use bevy::time::TimeUpdateStrategy;
use bevy_voxel_anim::{SurfaceFade, VoxelPath, VoxelRenderPreferences, VoxelSurfaceOpacity};

fn viewer(path: VoxelPath) -> App {
    let mut app = App::new();
    app.insert_resource(VoxelRenderPreferences::new(path, default()));
    let mut app = embedded_viewer_with(app, |app| {
        enable_tools(app);
        app.add_plugins(bevy::ui_widgets::SliderPlugin);
    });
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    app.update();
    app
}

fn setting(world: &mut World, id: Setting) -> Entity {
    world
        .query::<(Entity, &Setting)>()
        .iter(world)
        .find(|(_, s)| **s == id)
        .unwrap()
        .0
}

fn adjust_slider(app: &mut App, id: Setting, value: f32) {
    let source = setting(app.world_mut(), id);
    app.world_mut().trigger(ValueChange {
        source,
        value,
        is_final: true,
    });
    app.update();
}

fn press(app: &mut App, matches: impl Fn(OpacityAction) -> bool) {
    let world = app.world_mut();
    let entity = world
        .query::<(Entity, &Command)>()
        .iter(world)
        .find(|(_, c)| matches(c.0))
        .unwrap()
        .0;
    world.trigger(Activate { entity });
    app.update();
}

#[test]
fn f8_and_special_share_the_panel_and_only_the_viewer_camera_fades() {
    let mut app = viewer(VoxelPath::ComputeDirect);
    type_key(&mut app, KeyCode::F8, "");
    let world = app.world_mut();
    assert!(*world.resource::<Dialog>() == Dialog::Opacity);
    let camera = world
        .query_filtered::<Entity, With<ViewerCamera>>()
        .single(world)
        .unwrap();
    let reveal = setting(world, Setting::Reveal);
    assert_eq!(world.resource::<InputFocus>().get(), Some(reveal));
    assert!(world.get::<VoxelSurfaceOpacity>(camera).is_none());
    type_key(&mut app, KeyCode::ArrowLeft, "");
    assert_eq!(
        app.world().get::<SliderValue>(reveal),
        Some(&SliderValue(99.))
    );
    press(&mut app, |action| {
        matches!(action, OpacityAction::Mode(OpacityMode::Uniform))
    });
    let width = setting(app.world_mut(), Setting::Width);
    assert!(app.world().get::<InteractionDisabled>(width).is_some());
    adjust_slider(&mut app, Setting::Reveal, 35.);
    assert_eq!(
        app.world().get::<VoxelSurfaceOpacity>(camera).unwrap().fade,
        SurfaceFade::Uniform(0.35)
    );
    type_key(&mut app, KeyCode::F8, "");
    let world = app.world_mut();
    assert!(*world.resource::<Dialog>() == Dialog::Closed);
    assert!(world.get_entity(reveal).is_err());
    assert!(world.get::<VoxelSurfaceOpacity>(camera).is_some());
    let entity = world
        .query_filtered::<(Entity, &Control), With<Tool>>()
        .iter(world)
        .find(|(_, c)| **c == Control::Opacity)
        .unwrap()
        .0;
    world.trigger(Activate { entity });
    app.update();
    let reveal = setting(app.world_mut(), Setting::Reveal);
    assert_eq!(
        app.world().get::<SliderValue>(reveal),
        Some(&SliderValue(35.))
    );
    press(&mut app, |action| matches!(action, OpacityAction::Off));
    assert!(app.world().get::<VoxelSurfaceOpacity>(camera).is_none());
    assert_eq!(
        app.world().get::<SliderValue>(reveal),
        Some(&SliderValue(100.))
    );
    type_key(&mut app, KeyCode::Escape, "");
    assert!(*app.world().resource::<Dialog>() == Dialog::Closed);
}

#[test]
fn sweep_controls_follow_the_clock_without_scrubbing_back() {
    let mut app = viewer(VoxelPath::ComputeDirect);
    type_key(&mut app, KeyCode::F8, "");
    adjust_slider(&mut app, Setting::Duration, 2.);
    adjust_slider(&mut app, Setting::Easing, 0.);
    adjust_slider(&mut app, Setting::Width, 1.5);
    adjust_slider(&mut app, Setting::Padding, 4.);
    press(&mut app, |action| matches!(action, OpacityAction::FadeIn));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        500,
    )));
    app.update();
    let reveal = setting(app.world_mut(), Setting::Reveal);
    assert_eq!(
        app.world().get::<SliderValue>(reveal),
        Some(&SliderValue(25.))
    );
    app.update();
    assert_eq!(
        app.world().get::<SliderValue>(reveal),
        Some(&SliderValue(50.))
    );
    let world = app.world_mut();
    assert_eq!(
        world
            .query::<&VoxelSurfaceOpacity>()
            .single(world)
            .unwrap()
            .fade,
        SurfaceFade::Sweep {
            progress: 0.5,
            bottom: 0.,
            top: 55.,
            width: 82.5,
            padding: 4.
        }
    );
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    press(&mut app, |action| matches!(action, OpacityAction::FadeOut));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        500,
    )));
    app.update();
    assert_eq!(
        app.world().get::<SliderValue>(reveal),
        Some(&SliderValue(25.))
    );
}

#[test]
fn model_switch_resets_settings_even_before_the_first_fade() {
    let mut app = with_catalog(viewer(VoxelPath::ComputeDirect));
    type_key(&mut app, KeyCode::F8, "");
    adjust_slider(&mut app, Setting::Duration, 2.);
    press(&mut app, |action| {
        matches!(action, OpacityAction::Mode(OpacityMode::Uniform))
    });
    type_key(&mut app, KeyCode::Escape, "");
    let preview = app.world().resource::<Preview>();
    assert!(preview.motion == Motion::Off);
    assert_eq!(preview.duration, Duration::from_secs(2));
    type_key(&mut app, KeyCode::KeyM, "m");
    type_key(&mut app, KeyCode::F8, "");
    let duration = setting(app.world_mut(), Setting::Duration);
    assert_eq!(
        app.world().get::<SliderValue>(duration),
        Some(&SliderValue(5.))
    );
    assert_eq!(app.world().resource::<Preview>().mode, OpacityMode::Sweep);
}

#[test]
fn model_and_grid_switches_clear_a_held_fade_but_pause_preserves_it() {
    let mut app = with_catalog(viewer(VoxelPath::ComputeDirect));
    let world = app.world_mut();
    let camera = world
        .query_filtered::<Entity, With<ViewerCamera>>()
        .single(world)
        .unwrap();
    for key in [KeyCode::KeyK, KeyCode::KeyX] {
        type_key(&mut app, KeyCode::F8, "");
        adjust_slider(&mut app, Setting::Reveal, 25.);
        type_key(&mut app, KeyCode::Escape, "");
        let held = *app.world().get::<VoxelSurfaceOpacity>(camera).unwrap();
        type_key(&mut app, KeyCode::Space, " ");
        assert_eq!(app.world().get::<VoxelSurfaceOpacity>(camera), Some(&held));

        type_key(&mut app, key, if key == KeyCode::KeyK { "k" } else { "x" });
        assert!(app.world().get_entity(held.character).is_err());
        assert!(app.world().get::<VoxelSurfaceOpacity>(camera).is_none());
        assert!(app.world().resource::<Preview>().motion == Motion::Off);
    }
    assert!(*app.world().resource::<ViewerMode>() == ViewerMode::StressTest);
    type_key(&mut app, KeyCode::KeyX, "x");
    assert!(*app.world().resource::<ViewerMode>() == ViewerMode::SingleModel);
    assert!(app.world().get::<VoxelSurfaceOpacity>(camera).is_none());
    type_key(&mut app, KeyCode::F8, "");
    let reveal = setting(app.world_mut(), Setting::Reveal);
    assert_eq!(
        app.world().get::<SliderValue>(reveal),
        Some(&SliderValue(100.))
    );
}

#[test]
#[ignore = "requires a graphics adapter with 4x MSAA"]
fn open_opacity_panel_survives_resize_and_zero_sized_target() {
    use crate::ViewerPlugin;
    use bevy::{camera::RenderTarget, render::render_resource::TextureFormat};
    use bevy_voxel_anim::VoxelRenderStatus;

    let initial = UVec2::new(800, 600);
    let mut sizes = [UVec2::new(960, 540), UVec2::ZERO, initial].into_iter();
    let mut expected = initial;
    let mut held_slider = None;
    let mut app = App::new();
    app.insert_resource(VoxelRenderPreferences::new(
        VoxelPath::ComputeDirect,
        default(),
    ));
    ViewerPlugin::install_offscreen(&mut app, initial, default());
    let start = std::time::Instant::now();
    app.add_systems(Last, move |world: &mut World| {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "preview stalled at {expected}"
        );
        let (camera, view) = world
            .query_filtered::<(Entity, &Camera), With<ViewerCamera>>()
            .single(world)
            .unwrap();
        if view.physical_target_size() != Some(expected) {
            return;
        }
        if expected != UVec2::ZERO
            && !world
                .resource::<VoxelRenderStatus>()
                .view(camera)
                .is_some_and(|report| report.active() == Some(VoxelPath::ComputeDirect))
        {
            return;
        }
        let Some(reveal) = held_slider else {
            if *world.resource::<Dialog>() == Dialog::Closed {
                world.write_message(Control::Opacity);
                return;
            }
            let reveal = setting(world, Setting::Reveal);
            world.trigger(ValueChange::<f32> {
                source: reveal,
                value: 35.,
                is_final: true,
            });
            held_slider = Some(reveal);
            return;
        };
        assert!(*world.resource::<Dialog>() == Dialog::Opacity);
        assert_eq!(world.get::<SliderValue>(reveal), Some(&SliderValue(35.)));
        assert!(matches!(
            world.get::<VoxelSurfaceOpacity>(camera).unwrap().fade,
            SurfaceFade::Sweep { progress: 0.35, .. }
        ));
        if expected != UVec2::ZERO {
            assert!(
                world
                    .get::<ComputedNode>(reveal)
                    .unwrap()
                    .size()
                    .min_element()
                    > 0.
            );
        }
        let Some(next) = sizes.next() else {
            world.write_message(AppExit::Success);
            return;
        };
        expected = next;
        // A new image delivers Bevy's resize event on restoration.
        let target = if next == UVec2::ZERO {
            RenderTarget::None { size: next }
        } else {
            let image =
                Image::new_target_texture(next.x, next.y, TextureFormat::Rgba8UnormSrgb, None);
            RenderTarget::Image(world.resource_mut::<Assets<Image>>().add(image).into())
        };
        world.entity_mut(camera).insert(target);
    });
    assert_eq!(app.run(), AppExit::Success);
}

#[test]
fn single_view_medium_only_and_localised_in_both_catalogues() {
    for path in [
        VoxelPath::VertexDirect,
        VoxelPath::ComputeIndirect,
        VoxelPath::GpuIndirect,
    ] {
        let mut app = viewer(path);
        assert!(!registered_controls(app.world()).any(|c| c == Control::Opacity));
        type_key(&mut app, KeyCode::F8, "");
        assert!(*app.world().resource::<Dialog>() == Dialog::Closed);
    }
    let mut app = viewer(VoxelPath::ComputeDirect);
    for expanded in [false, true] {
        if expanded {
            i18n::show_expanded_text(&mut app);
        }
        type_key(&mut app, KeyCode::F1, "");
        let world = app.world_mut();
        let title = world.resource::<Controls>().msg_opacity_title();
        assert!(
            world
                .query::<&Text>()
                .iter(world)
                .any(|t| t.contains("F8") && t.contains(&title))
        );
        type_key(&mut app, KeyCode::Escape, "");
        type_key(&mut app, KeyCode::F8, "");
        let world = app.world_mut();
        assert!(
            world
                .query::<&Text>()
                .iter(world)
                .any(|t| t.as_str() == title)
        );
        type_key(&mut app, KeyCode::Escape, "");
    }
    app.insert_resource(ViewerMode::StressTest);
    app.update();
    type_key(&mut app, KeyCode::F8, "");
    assert!(*app.world().resource::<Dialog>() == Dialog::Closed);
}
