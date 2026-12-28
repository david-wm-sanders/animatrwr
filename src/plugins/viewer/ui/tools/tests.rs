use super::*;
use crate::plugins::viewer::input::ToggleColours;
use crate::plugins::viewer::{
    ShowRotationCycle, i18n,
    tests::{embedded_viewer_with, type_key, with_catalog},
};
use bevy::{ecs::system::RunSystemOnce, input_focus::InputDispatchPlugin};
use bevy_enhanced_input::prelude::{Action, Bindings};
use bevy_voxel_anim::{VoxelRenderSettings, components::AnimationPlayer};

fn viewer() -> App {
    viewer_with_cycle(false)
}

#[test]
fn toolbar_uses_the_window_size_then_the_logical_image_size() {
    use crate::plugins::viewer::camera::ViewerCamera;
    use bevy::{camera::RenderTarget, render::render_resource::TextureFormat};

    fn dock_right(world: &mut World) -> Val {
        world
            .query::<(&layout::Part, &Node)>()
            .iter(world)
            .find(|(part, _)| matches!(part, layout::Part::Dock))
            .unwrap()
            .1
            .right
    }

    let mut app = viewer();
    let world = app.world_mut();
    let window = world
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(world)
        .unwrap();
    world
        .get_mut::<Window>(window)
        .unwrap()
        .resolution
        .set(1280., 720.);
    let image = world
        .resource_mut::<Assets<Image>>()
        .add(Image::new_target_texture(
            1600,
            1200,
            TextureFormat::Rgba8UnormSrgb,
            None,
        ));
    let camera = world
        .query_filtered::<Entity, With<ViewerCamera>>()
        .single(world)
        .unwrap();
    world
        .entity_mut(camera)
        .insert(RenderTarget::Image(bevy::camera::ImageRenderTarget {
            handle: image,
            scale_factor: 2.,
        }));
    app.update();
    assert_eq!(dock_right(app.world_mut()), px(0));

    app.world_mut().despawn(window);
    app.update();
    assert_eq!(dock_right(app.world_mut()), px(240));
}

fn viewer_with_cycle(enabled: bool) -> App {
    let mut app = embedded_viewer_with(App::new(), |app| {
        if enabled {
            app.insert_resource(ShowRotationCycle);
        }
        enable_tools(app);
    });
    app.update();
    app
}

pub(in crate::plugins::viewer::ui) fn enable_tools(app: &mut App) {
    app.init_asset::<Image>()
        .add_plugins((InputDispatchPlugin, bevy::ui_widgets::ButtonPlugin));
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    install_tools(app);
}

pub(in crate::plugins::viewer::ui) fn popup_text(app: &mut App) -> Option<String> {
    popup_alpha(app)?;
    let world = app.world_mut();
    let root = world
        .query_filtered::<&ChildOf, With<popup::Popup>>()
        .single(world)
        .unwrap()
        .parent();
    assert_eq!(world.get::<Node>(root).unwrap().top, percent(20));
    assert!(world.get::<GlobalZIndex>(root).unwrap().0 > 100);
    assert!(world.get::<ChildOf>(root).is_none());
    Some(
        format!("{}\n{}", text::<Description>(world), text::<Detail>(world))
            .replace(['\u{2068}', '\u{2069}'], ""),
    )
}

fn tool_entity(world: &mut World, id: Control) -> Entity {
    world
        .query_filtered::<(Entity, &Control), With<Tool>>()
        .iter(world)
        .find(|(_, control)| **control == id)
        .unwrap()
        .0
}

fn button(world: &mut World) -> Entity {
    tool_entity(world, Control::Colours)
}

fn playing(world: &mut World) -> bool {
    world
        .query::<&AnimationPlayer>()
        .single(world)
        .unwrap()
        .playing
}

fn text<T: Component>(world: &mut World) -> String {
    world
        .query_filtered::<&Text, With<T>>()
        .single(world)
        .unwrap()
        .to_string()
}

#[test]
fn focused_activation_does_not_pause_and_hiding_releases_focus() {
    let mut app = viewer();
    let entity = button(app.world_mut());
    let initial = playing(app.world_mut());
    app.world_mut()
        .insert_resource(InputFocus::from_entity(entity));
    app.world_mut().resource_mut::<InputFocusVisible>().0 = true;
    type_key(&mut app, KeyCode::Space, " ");
    assert_eq!(text::<Detail>(app.world_mut()), "Bone colours");
    assert_eq!(playing(app.world_mut()), initial);
    type_key(&mut app, KeyCode::Enter, "");
    assert_eq!(text::<Detail>(app.world_mut()), "Model colours");
    type_key(&mut app, KeyCode::KeyH, "h");
    assert!(app.world().get::<InteractionDisabled>(entity).is_some());
    assert_ne!(app.world().resource::<InputFocus>().get(), Some(entity));
    type_key(&mut app, KeyCode::Space, " ");
    assert_ne!(playing(app.world_mut()), initial);
}

#[test]
fn locale_switch_and_rebuild_preserve_icon_action_and_selected_state() {
    let mut app = viewer();
    let entity = button(app.world_mut());
    let icon = app.world().resource::<Icons>().get(Icon::Bone).id();
    let action = |world: &mut World| {
        let (entity, bindings) = world
            .query_filtered::<(Entity, &Bindings), With<Action<ToggleColours>>>()
            .single(world)
            .unwrap();
        assert_eq!(bindings.len(), 2);
        entity
    };
    let original = action(app.world_mut());
    app.world_mut()
        .insert_resource(InputFocus::from_entity(entity));
    app.world_mut().trigger(Activate { entity });
    app.update();
    assert_eq!(text::<Detail>(app.world_mut()), "Bone colours");
    assert_eq!(
        text::<Description>(app.world_mut()),
        "Switch between model and bone colours"
    );
    i18n::request_expanded_text(app.world_mut());
    for _ in 0..100 {
        app.update();
        if text::<Description>(app.world_mut()).starts_with('[') {
            break;
        }
        std::thread::yield_now();
    }
    assert_eq!(button(app.world_mut()), entity);
    assert!(text::<Description>(app.world_mut()).starts_with('['));
    assert!(text::<Detail>(app.world_mut()).starts_with('['));

    let world = app.world_mut();
    let panel = world
        .query_filtered::<Entity, With<ToolPanel>>()
        .single(world)
        .unwrap();
    world.despawn(panel);
    world.run_system_once(spawn_tools).unwrap();
    app.update();
    app.update();
    let world = app.world_mut();
    let replacement = button(world);
    assert_ne!(replacement, entity);
    assert_ne!(world.resource::<InputFocus>().get(), Some(entity));
    assert_eq!(action(world), original);
    assert_eq!(
        world.get::<ButtonVariant>(replacement),
        Some(&ButtonVariant::Primary)
    );
    assert!(world.resource::<VoxelRenderSettings>().bone_colors);
    assert!(world.query::<&Text>().iter(world).any(|text| **text == "C"));
    assert!(
        world
            .query::<&ImageNode>()
            .iter(world)
            .any(|node| node.image.id() == icon)
    );
    world.trigger(Activate {
        entity: replacement,
    });
    app.update();
    assert!(!app.world().resource::<VoxelRenderSettings>().bone_colors);
}

fn motion(app: &App) -> f32 {
    app.world()
        .resource::<crate::plugins::viewer::input::Frame>()
        .horizontal
}

#[test]
fn orbit_taps_hold_and_cancel_without_a_second_nudge() {
    use crate::plugins::viewer::{input::Frame, tests::send_world_key};
    use bevy::input::ButtonState;
    use bevy::time::TimeUpdateStrategy;
    let mut app = viewer();
    let dt = 1.0 / 60.;
    app.insert_resource(TimeUpdateStrategy::ManualDuration(
        std::time::Duration::from_secs_f32(dt),
    ));
    app.update();
    let entity = tool_entity(app.world_mut(), Control::Right);
    app.world_mut().trigger(Activate { entity });
    app.update();
    assert!(
        (motion(&app) - 1. / 12.).abs() < 0.00001,
        "tap {}",
        motion(&app)
    );
    app.update();
    assert!(motion(&app).abs() < f32::EPSILON);

    app.world_mut()
        .entity_mut(entity)
        .insert((Pressed, Hovered(true)));
    for tick in 0..8 {
        if tick == 2 || tick == 6 {
            let state = if tick == 2 {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            };
            send_world_key(app.world_mut(), KeyCode::ShiftLeft, "", state, false);
        }
        app.update();
        assert_eq!(
            app.world().resource::<Frame>().modifiers.fast,
            (2..6).contains(&tick)
        );
        assert!((motion(&app) - dt).abs() < 0.00001);
        assert_eq!(text::<Detail>(app.world_mut()), "Pressed");
    }
    app.world_mut().entity_mut(entity).remove::<Pressed>();
    app.world_mut().trigger(Activate { entity });
    app.update();
    assert!(motion(&app).abs() < f32::EPSILON);

    app.world_mut().entity_mut(entity).insert(Pressed);
    app.update();
    app.world_mut().entity_mut(entity).remove::<Pressed>();
    app.update();
    assert!(motion(&app).abs() < f32::EPSILON);
    app.world_mut().entity_mut(entity).insert(Pressed);
    app.update();
    let world = app.world_mut();
    world
        .query::<&mut Window>()
        .single_mut(world)
        .unwrap()
        .focused = false;
    app.update();
    assert!(motion(&app).abs() < f32::EPSILON);
    assert!(app.world().get::<Pressed>(entity).is_none());
    let world = app.world_mut();
    world
        .query::<&mut Window>()
        .single_mut(world)
        .unwrap()
        .focused = true;
    app.update();
    assert!(motion(&app).abs() < f32::EPSILON);
}

#[test]
fn idle_labels_are_stable_and_playback_offers_replay_at_the_end() {
    use bevy_rwr_assets::VoxelAnimationAsset;
    use bevy_voxel_anim::components::AnimationSet;
    let mut app = viewer();
    let entity = tool_entity(app.world_mut(), Control::Play);
    app.world_mut()
        .insert_resource(InputFocus::from_entity(entity));
    app.update();
    let changed = |app: &App| {
        app.world()
            .entity(entity)
            .get_ref::<Tool>()
            .unwrap()
            .last_changed()
    };
    let tick = changed(&app);
    app.update();
    assert_eq!(changed(&app), tick);
    assert_eq!(text::<Detail>(app.world_mut()), "Pause");
    let world = app.world_mut();
    let (set, player) = world
        .query::<(&AnimationSet, &AnimationPlayer)>()
        .single(world)
        .unwrap();
    let (handle, name) = (set.0.clone(), player.clip_name.clone());
    let end = {
        let mut clips = world.resource_mut::<Assets<VoxelAnimationAsset>>();
        let mut asset = clips.get_mut(&handle).unwrap();
        let index = asset.name_to_index[&name];
        let clip = &mut asset.clips[index];
        clip.looped = false;
        clip.end_time
    };
    world
        .query::<&mut AnimationPlayer>()
        .single_mut(world)
        .unwrap()
        .time = end;
    app.update();
    app.update();
    assert_eq!(text::<Detail>(app.world_mut()), "Replay");
    assert_eq!(
        app.world()
            .get::<Tool>(entity)
            .unwrap()
            .state
            .unwrap()
            .icon(),
        Icon::Replay
    );
    type_key(&mut app, KeyCode::Space, " ");
    assert!(playing(app.world_mut()));
    assert_eq!(text::<Detail>(app.world_mut()), "Pause");
}

#[test]
fn tab_traversal_reverses_and_cancelled_quit_returns_space_to_playback() {
    use crate::plugins::viewer::tests::send_world_key;
    use bevy::input::ButtonState;
    let mut app = viewer();
    // MinimalPlugins omits the render visibility propagation schedule.
    let world = app.world_mut();
    for mut visibility in world
        .query_filtered::<&mut InheritedVisibility, With<Node>>()
        .iter_mut(world)
    {
        *visibility = InheritedVisibility::VISIBLE;
    }
    let first = tool_entity(app.world_mut(), Control::Search);
    let second = tool_entity(app.world_mut(), Control::Help);
    let focus = |app: &App| app.world().resource::<InputFocus>().get();
    type_key(&mut app, KeyCode::Tab, "");
    assert_eq!(focus(&app), Some(first));
    type_key(&mut app, KeyCode::Tab, "");
    assert_eq!(focus(&app), Some(second));
    send_world_key(
        app.world_mut(),
        KeyCode::ShiftLeft,
        "",
        ButtonState::Pressed,
        false,
    );
    type_key(&mut app, KeyCode::Tab, "");
    assert_eq!(focus(&app), Some(first));
    type_key(&mut app, KeyCode::Escape, "");
    assert_ne!(focus(&app), Some(first));
    assert!(*app.world().resource::<Dialog>() == Dialog::ConfirmQuit);
    type_key(&mut app, KeyCode::Enter, "");
    assert!(focus(&app).is_none());
    let initial = playing(app.world_mut());
    type_key(&mut app, KeyCode::Space, " ");
    assert_ne!(playing(app.world_mut()), initial);
}

#[test]
fn high_shortcut_cycles_visibility_only_in_the_interactive_context() {
    use crate::plugins::viewer::input::registered_controls;
    use bevy_voxel_anim::diagnostics::{VisibilityDiagnostics, VisibilityMode};
    assert!(!registered_controls(viewer().world()).any(|id| id == Control::Diagnostics));
    let mut app = embedded_viewer_with(App::new(), |app| {
        app.init_resource::<VisibilityDiagnostics>();
        enable_tools(app);
    });
    app.update();
    let mode = |app: &App| app.world().resource::<VisibilityDiagnostics>().mode;
    let bottom = |app: &mut App| {
        let world = app.world_mut();
        world
            .query::<(&layout::Part, &Node)>()
            .iter(world)
            .find(|(part, _)| matches!(part, layout::Part::Dock))
            .unwrap()
            .1
            .bottom
    };
    let original = bottom(&mut app);
    assert_eq!(mode(&app), VisibilityMode::Off);
    type_key(&mut app, KeyCode::F1, "");
    assert!(
        app.world_mut()
            .query::<&Text>()
            .iter(app.world())
            .any(|t| t.contains("F7"))
    );
    type_key(&mut app, KeyCode::F7, "");
    assert_eq!(mode(&app), VisibilityMode::Off);
    type_key(&mut app, KeyCode::Escape, "");
    for expected in [
        VisibilityMode::Counts,
        VisibilityMode::Points,
        VisibilityMode::Depth,
        VisibilityMode::Off,
    ] {
        type_key(&mut app, KeyCode::F7, "");
        assert_eq!(mode(&app), expected);
        assert_eq!(
            bottom(&mut app) == original,
            expected == VisibilityMode::Off
        );
    }
}

#[test]
fn rotation_controls_are_absent_without_opt_in() {
    use crate::plugins::viewer::input::registered_controls;
    use bevy_voxel_anim::{RotationMethod, RotationSettings};
    let mut app = viewer();
    let world = app.world_mut();
    assert!(!registered_controls(world).any(|c| c == Control::Rotation));
    assert!(
        !world
            .query::<&Control>()
            .iter(world)
            .any(|&c| c == Control::Rotation)
    );
    for grid in [false, true] {
        let (left, right) = menu::reference(world.resource::<Controls>(), grid, |_| false);
        assert!(!left.contains("F6") && !right.contains("F6"));
    }
    type_key(&mut app, KeyCode::F6, "");
    assert_eq!(
        app.world().resource::<RotationSettings>().method,
        RotationMethod::LocalTransport
    );
}

#[test]
fn rotation_cycles_while_paused_without_losing_the_startup_range() {
    use bevy_voxel_anim::{RotationMethod, RotationSettings, TransportRange};
    let mut app = viewer_with_cycle(true);
    let range = TransportRange::new(145., 171.).unwrap();
    app.insert_resource(crate::plugins::viewer::photo::Notice {
        result: Ok("screenshots/previous.png".into()),
    });
    app.insert_resource(RotationSettings {
        range,
        method: RotationMethod::ShortestArc,
    });
    type_key(&mut app, KeyCode::Space, " ");
    assert!(!playing(app.world_mut()));
    type_key(&mut app, KeyCode::F6, "");
    assert_eq!(text::<Description>(app.world_mut()), "Bone rotation");
    assert_eq!(
        text::<Detail>(app.world_mut()).replace(['\u{2068}', '\u{2069}'], ""),
        "Local transport (145°–171°)"
    );
    let entity = tool_entity(app.world_mut(), Control::Rotation);
    app.world_mut().trigger(Activate { entity });
    app.update();
    assert_eq!(
        app.world().resource::<RotationSettings>().method,
        RotationMethod::CorrectedSlerp
    );
    type_key(&mut app, KeyCode::F6, "");
    assert_eq!(
        *app.world().resource::<RotationSettings>(),
        RotationSettings {
            range,
            method: RotationMethod::ShortestArc
        }
    );
    assert!(!playing(app.world_mut()));
    advance(&mut app, 1750);
    assert_eq!(popup_alpha(&mut app), None);
    type_key(&mut app, KeyCode::KeyF, "f");
    type_key(&mut app, KeyCode::F6, "");
    assert_eq!(
        app.world().resource::<RotationSettings>().method,
        RotationMethod::ShortestArc
    );
}

#[test]
fn loop_key_and_button_share_the_selected_state() {
    let mut app = viewer();
    let entity = tool_entity(app.world_mut(), Control::Loop);
    for enabled in [true, false] {
        if enabled {
            type_key(&mut app, KeyCode::KeyL, "l");
        } else {
            app.world_mut().trigger(Activate { entity });
            app.update();
        }
        assert_eq!(
            app.world().get::<ButtonVariant>(entity),
            Some(&ButtonVariant::selected(enabled))
        );
        assert_eq!(
            app.world().resource::<bevy_voxel_anim::LoopMode>().0,
            enabled
        );
    }
}

#[test]
fn session_language_switch_preserves_paused_viewer_and_refreshes_hidden_hud() {
    use crate::plugins::viewer::camera::ViewerCamera;
    use crate::plugins::viewer::i18n::{LanguageSwitch, Languages, Locale};
    let mut app = viewer();
    type_key(&mut app, KeyCode::KeyL, "l");
    type_key(&mut app, KeyCode::KeyC, "c");
    type_key(&mut app, KeyCode::Space, " ");
    let state = |world: &mut World| {
        let (entity, player) = world
            .query::<(Entity, &AnimationPlayer)>()
            .single(world)
            .unwrap();
        let playback = (
            entity,
            player.time.to_bits(),
            player.playing,
            player.clip_name.clone(),
        );
        let (camera, transform) = world
            .query_filtered::<(Entity, &Transform), With<ViewerCamera>>()
            .single(world)
            .unwrap();
        (
            playback,
            camera,
            *transform,
            world.resource::<Icons>().get(Icon::Bone).id(),
            world.resource::<bevy_voxel_anim::LoopMode>().0,
            world.resource::<VoxelRenderSettings>().bone_colors,
        )
    };
    let before = state(app.world_mut());
    for (locale, hidden) in [(Locale::EnXa, false), (Locale::EnGb, true)] {
        if hidden {
            type_key(&mut app, KeyCode::KeyH, "h");
            app.insert_resource(Dialog::Languages);
        } else {
            let entity = tool_entity(app.world_mut(), Control::Language);
            app.world_mut().trigger(Activate { entity });
            app.update();
            assert!(*app.world().resource::<Dialog>() == Dialog::Languages);
        }
        app.world_mut()
            .resource_scope(|world, mut change: Mut<LanguageSwitch>| {
                let mut languages = world.resource_mut::<Languages>();
                change.request(Some(locale), &mut languages);
            });
        for _ in 0..200 {
            app.update();
            if *app.world().resource::<Dialog>() == Dialog::Closed {
                break;
            }
            std::thread::yield_now();
        }
        assert_eq!(app.world().resource::<Languages>().locale(), locale);
        if hidden {
            type_key(&mut app, KeyCode::KeyH, "h");
        }
        app.update();
        let world = app.world_mut();
        assert!(
            world
                .query::<&Text>()
                .iter(world)
                .any(|t| t.contains(if hidden { "Voxels:" } else { "Vöxëls:" }))
        );
        assert_eq!(state(world), before);
    }
}

#[test]
fn help_opens_by_widget_and_only_owns_input_while_visible() {
    let mut app = viewer();
    let entity = tool_entity(app.world_mut(), Control::Help);
    app.world_mut().trigger(Activate { entity });
    app.update();
    let world = app.world_mut();
    assert!(*world.resource::<Dialog>() == Dialog::Help);
    assert!(
        world
            .query::<&Text>()
            .iter(world)
            .any(|text| text.contains("ArrowLeft") && text.contains("F12"))
    );
    assert!(
        world
            .query::<&Text>()
            .iter(world)
            .any(|text| text.contains("Shift") && text.contains("Triple orbit and zoom speed"))
    );
    type_key(&mut app, KeyCode::KeyC, "c");
    assert!(!app.world().resource::<VoxelRenderSettings>().bone_colors);
    type_key(&mut app, KeyCode::Escape, "");
    type_key(&mut app, KeyCode::KeyC, "c");
    assert!(app.world().resource::<VoxelRenderSettings>().bone_colors);
}

#[test]
fn camera_help_matches_the_active_view_in_both_locales() {
    for expanded in [false, true] {
        let mut app = with_catalog(viewer());
        if expanded {
            i18n::show_expanded_text(&mut app);
        }
        for grid in [false, true] {
            if grid {
                type_key(&mut app, KeyCode::KeyX, "x");
                app.update();
            }
            let entity = tool_entity(app.world_mut(), Control::Help);
            app.world_mut().trigger(Activate { entity });
            app.update();

            let world = app.world_mut();
            let mut texts = world.query::<&Text>();
            let c = world.resource::<Controls>();
            let heading = c.msg_camera_heading();
            let help = texts
                .iter(world)
                .find(|text| text.lines().next() == Some(&heading) && text.contains("RMB"))
                .unwrap();
            let wheel = c.msg_camera_wheel_label();
            for (key, single, bench) in [
                ("A", c.msg_camera_orbit_left(), c.msg_camera_strafe_left()),
                ("RMB", c.msg_camera_drag_orbit(), c.msg_camera_mouse_look()),
                (
                    "Shift",
                    c.msg_camera_boost_orbit_zoom(),
                    c.msg_camera_move_faster(),
                ),
                (
                    &wheel,
                    c.msg_camera_wheel_zoom(),
                    c.msg_camera_wheel_speed(),
                ),
            ] {
                for (label, expected) in [(single, !grid), (bench, grid)] {
                    let shortcut = c.msg_shortcut_label(label, key);
                    assert_eq!(
                        help.lines().any(|line| line == shortcut),
                        expected,
                        "{shortcut}"
                    );
                }
            }
            type_key(&mut app, KeyCode::Escape, "");
        }
    }
}

#[test]
fn physical_and_widget_bindings_agree_across_modes() {
    use crate::plugins::viewer::{input::Frame, tests::send_world_key};
    use bevy::input::ButtonState::{Pressed, Released};
    use bevy_voxel_anim::components::{AnimationSet, VoxelModelRef};
    use rwr_catalog::integration::LoadedCatalog;
    let mut app = viewer_with_cycle(true);
    let world = app.world_mut();
    let (model, set) = world
        .query::<(&VoxelModelRef, &AnimationSet)>()
        .single(world)
        .unwrap();
    let models = vec![
        ("one".into(), model.0.clone()),
        ("two".into(), model.0.clone()),
    ];
    let animations = Some(set.0.clone());
    world.insert_resource(LoadedCatalog { models, animations });
    app.update();
    let bone = app.world().resource::<Icons>().get(Icon::Bone);
    for grid in [false, true] {
        if grid {
            type_key(&mut app, KeyCode::KeyX, "x");
            app.update();
        }
        let world = app.world_mut();
        assert_eq!(world.resource::<Icons>().get(Icon::Bone), bone);
        let mut active = vec![
            Control::Help,
            Control::Search,
            Control::Colours,
            Control::BindPose,
            Control::Skeleton,
            Control::Rotation,
            Control::Hud,
            Control::Loop,
            Control::Play,
            Control::Sync,
            Control::Fullscreen,
            Control::Previous,
            Control::Next,
            Control::Back,
            Control::Step,
        ];
        if grid {
            active.extend([Control::Capture, Control::Slower, Control::Faster]);
        } else {
            active.extend([Control::Photo, Control::PrevModel, Control::NextModel]);
        }
        for id in active {
            let entity = tool_entity(world, id);
            let tool = world.get::<Tool>(entity).unwrap();
            assert!(!tool.title.is_empty(), "{id:?}");
            assert!(world.get::<InteractionDisabled>(entity).is_none(), "{id:?}");
            world.trigger(Activate { entity });
            world.run_schedule(PreUpdate);
            assert!(world.resource::<Frame>().has(id), "widget {id:?}");
            world.run_schedule(PreUpdate);
            for &key in id.keys() {
                send_world_key(world, key, "", Pressed, false);
                world.run_schedule(PreUpdate);
                assert!(world.resource::<Frame>().has(id), "key {key:?}");
                send_world_key(world, key, "", Released, false);
                world.run_schedule(PreUpdate);
            }
        }
        for (id, index, sign) in [
            (Control::Up, 1, 1.),
            (Control::Down, 1, -1.),
            (Control::Left, 0, -1.),
            (Control::Right, 0, 1.),
            (Control::Forward, 2, 1.),
            (Control::Backward, 2, -1.),
        ] {
            let entity = tool_entity(world, id);
            let key = id.keys()[0];
            for widget in [true, false] {
                if widget {
                    world.trigger(Activate { entity });
                } else {
                    send_world_key(world, key, "", Pressed, false);
                }
                world.run_schedule(PreUpdate);
                let frame = world.resource::<Frame>();
                assert!(
                    [frame.horizontal, frame.vertical, frame.forward][index] * sign > 0.,
                    "{id:?}"
                );
                send_world_key(world, key, "", Released, false);
                world.run_schedule(PreUpdate);
            }
        }
    }
}

#[test]
fn switching_views_releases_hidden_focus_and_cancels_a_camera_hold() {
    use bevy_voxel_anim::components::{AnimationSet, VoxelModelRef};
    use rwr_catalog::integration::LoadedCatalog;
    let mut app = viewer();
    let world = app.world_mut();
    let (model, set) = world
        .query::<(&VoxelModelRef, &AnimationSet)>()
        .single(world)
        .unwrap();
    let models = vec![("test".into(), model.0.clone())];
    let animations = Some(set.0.clone());
    world.insert_resource(LoadedCatalog { models, animations });
    let left = tool_entity(world, Control::Left);
    let photo = tool_entity(world, Control::Photo);
    world.entity_mut(left).insert((Pressed, Hovered(true)));
    world.insert_resource(InputFocus::from_entity(photo));
    app.update();
    assert!(motion(&app) < 0.);
    type_key(&mut app, KeyCode::KeyX, "x");
    app.update();
    assert!(*app.world().resource::<ViewerMode>() == ViewerMode::StressTest);
    assert!(app.world().get::<Pressed>(left).is_none());
    assert_ne!(app.world().resource::<InputFocus>().get(), Some(photo));
    // F12 is single-view only and rotation controls are opt-in.
    let world = app.world_mut();
    let special = world
        .query::<(&layout::Part, &Node)>()
        .iter(world)
        .filter(|(part, _)| matches!(part, layout::Part::Special { .. }))
        .map(|(_, node)| node.display)
        .collect::<Vec<_>>();
    assert_eq!(special, [Display::None; 2]);
    assert!(motion(&app).abs() < f32::EPSILON);
    let mut players = app.world_mut().query::<(Entity, &AnimationPlayer)>();
    let prior: Vec<_> = players
        .iter(app.world())
        .map(|(id, player)| (id, player.playing))
        .collect();
    assert!(!prior.is_empty());
    type_key(&mut app, KeyCode::Space, " ");
    for (id, was_playing) in prior {
        assert_ne!(
            app.world().get::<AnimationPlayer>(id).unwrap().playing,
            was_playing
        );
    }
}

#[test]
fn quit_focus_defaults_to_no_and_keyboard_activation_cannot_confirm_yes() {
    let mut app = viewer();
    let initial = playing(app.world_mut());
    for key in [KeyCode::Enter, KeyCode::Space] {
        type_key(&mut app, KeyCode::Escape, "");
        let world = app.world_mut();
        let find = |world: &mut World, label: &str| {
            world
                .query::<(&Text, &ChildOf)>()
                .iter(world)
                .find(|(text, _)| text.as_str() == label)
                .unwrap()
                .1
                .parent()
        };
        let no = find(world, "No");
        let yes = find(world, "[Y]es");
        assert_eq!(world.resource::<InputFocus>().get(), Some(no));
        assert!(world.get::<bevy::ui_widgets::Button>(yes).is_some());
        world.insert_resource(InputFocus::from_entity(yes));
        type_key(&mut app, key, "");
        assert_eq!(app.should_exit(), None);
        assert!(*app.world().resource::<Dialog>() == Dialog::Closed);
        assert_eq!(playing(app.world_mut()), initial);
    }
}

fn advance(app: &mut App, millis: u64) {
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        std::time::Duration::from_millis(millis),
    ));
    app.update();
}

fn popup_alpha(app: &mut App) -> Option<f32> {
    let world = app.world_mut();
    let (visibility, fill) = world
        .query_filtered::<(&Visibility, &BackgroundColor), With<popup::Popup>>()
        .single(world)
        .unwrap();
    (*visibility != Visibility::Hidden).then(|| fill.0.alpha())
}

fn popup_offset(app: &mut App) -> Val2 {
    let world = app.world_mut();
    world
        .query_filtered::<&UiTransform, With<popup::Popup>>()
        .single(world)
        .unwrap()
        .translation
}

#[test]
fn help_slides_away_from_each_panel_once_per_visit() {
    let mut app = viewer();
    let search = tool_entity(app.world_mut(), Control::Search);
    let help = tool_entity(app.world_mut(), Control::Help);
    let play = tool_entity(app.world_mut(), Control::Play);
    let step = tool_entity(app.world_mut(), Control::Step);
    app.world_mut().entity_mut(search).insert(Hovered(true));
    advance(&mut app, 0);
    let opaque = popup_alpha(&mut app).unwrap();
    assert_eq!(popup_offset(&mut app), Val2::px(6., 0.));
    advance(&mut app, 60);
    assert_eq!(popup_offset(&mut app), Val2::px(0.75, 0.));
    advance(&mut app, 60);
    assert_eq!(popup_offset(&mut app), Val2::px(0., 0.));

    // Crossing the padding briefly starts the fade. The next button gets
    // its own full reading time without replaying the entrance.
    app.world_mut().entity_mut(search).insert(Hovered(false));
    advance(&mut app, 16);
    app.world_mut().entity_mut(help).insert(Hovered(true));
    advance(&mut app, 16);
    assert_eq!(popup_offset(&mut app), Val2::px(0., 0.));
    advance(&mut app, 3000);
    assert_eq!(popup_alpha(&mut app), Some(opaque));

    app.insert_resource(InputFocus::from_entity(play));
    advance(&mut app, 0);
    assert_eq!(popup_offset(&mut app), Val2::px(0., 6.));
    app.insert_resource(InputFocus::from_entity(step));
    advance(&mut app, 30);
    assert_eq!(popup_offset(&mut app), Val2::px(0., 0.));
    advance(&mut app, 3250);
    assert_eq!(popup_alpha(&mut app), None);
    app.insert_resource(InputFocus::from_entity(play));
    advance(&mut app, 0);
    assert_eq!(popup_offset(&mut app), Val2::px(0., 6.));
}

#[test]
fn help_uses_the_active_button_and_group_at_double_scale() {
    // The headless fixture has no layout plugin. Supply physical pixel bounds
    // for the actual toolbar hierarchy just before placing each tooltip.
    let mut app = viewer();
    let world = app.world_mut();
    let toolbar = world
        .query_filtered::<Entity, With<ToolPanel>>()
        .single(world)
        .unwrap();
    let (popup, parent) = world
        .query_filtered::<(Entity, &ChildOf), With<popup::Popup>>()
        .single(world)
        .unwrap();
    let root = parent.parent();
    let title = world
        .query_filtered::<Entity, With<Description>>()
        .single(world)
        .unwrap();
    let set = |world: &mut World, id: Entity, centre: Vec2, size: Vec2| {
        world.entity_mut(id).insert((
            ComputedNode {
                size: size * 2.,
                inverse_scale_factor: 0.5,
                ..default()
            },
            UiGlobalTransform::from_translation(centre * 2.),
        ));
    };
    let search = tool_entity(world, Control::Search);
    world.entity_mut(search).insert(Hovered(true));
    let wide = Vec2::new(1600., 900.);
    for (screen, control, panel, button, expected) in [
        // Keep Search hovered while the top panel moves with the viewport.
        (
            Vec2::new(800., 600.),
            Control::Search,
            Rect::new(536., 12., 788., 82.),
            Vec2::new(576., 47.),
            Vec2::new(404., 47.),
        ),
        (
            wide,
            Control::Search,
            Rect::new(1320., 12., 1588., 92.),
            Vec2::new(1360., 52.),
            Vec2::new(1188., 52.),
        ),
        (
            wide,
            Control::Colours,
            Rect::new(1360., 210., 1588., 690.),
            Vec2::new(1430., 540.),
            Vec2::new(1228., 540.),
        ),
        (
            wide,
            Control::Play,
            Rect::new(490., 786., 1110., 868.),
            Vec2::new(830., 827.),
            Vec2::new(830., 744.),
        ),
        (
            wide,
            Control::Grid,
            Rect::new(1360., 806., 1588., 888.),
            Vec2::new(1400., 847.),
            Vec2::new(1468., 764.),
        ),
    ] {
        let world = app.world_mut();
        let origin = screen * Vec2::new(0.5, 0.2);
        set(world, toolbar, screen * 0.5, screen);
        set(world, root, origin, Vec2::new(screen.x, 0.));
        let target = tool_entity(world, control);
        let group = std::iter::successors(Some(target), |&id| {
            world.get::<ChildOf>(id).map(ChildOf::parent)
        })
        .find(|&id| world.get::<placement::TooltipPlacement>(id).is_some())
        .unwrap();
        set(world, group, panel.center(), panel.size());
        set(world, target, button, Vec2::splat(60.));
        set(world, popup, origin, Vec2::new(240., 60.));
        set(world, title, origin + Vec2::Y, Vec2::new(110., 20.));
        if target != search {
            world.insert_resource(InputFocus::from_entity(target));
        }
        app.update();
        let centre = |id| {
            app.world()
                .get::<UiGlobalTransform>(id)
                .unwrap()
                .translation
                * 0.5
        };
        assert_eq!(centre(popup), expected);
        assert_eq!(centre(title), expected + Vec2::Y);
    }
}

#[test]
fn expanded_hover_help_tracks_the_view_and_keeps_its_deadline() {
    let mut app = with_catalog(viewer());
    i18n::show_expanded_text(&mut app);
    let search = tool_entity(app.world_mut(), Control::Search);
    let controls = app.world().resource::<Controls>();
    let single = controls.msg_search_open_picker();
    let grid = controls.msg_search_open_clip_picker();
    app.world_mut().entity_mut(search).insert(Hovered(true));
    advance(&mut app, 0);
    assert!(popup_text(&mut app).unwrap().contains(&single));

    // Keep half a second per update through the view switch.
    advance(&mut app, 500);
    type_key(&mut app, KeyCode::KeyX, "x");
    app.update();
    assert!(popup_text(&mut app).unwrap().contains(&grid));
    assert_eq!(popup_offset(&mut app), Val2::px(0., 0.));
    advance(&mut app, 1750);
    assert_eq!(popup_alpha(&mut app), None);
}

#[test]
fn camera_drag_crosses_controls_without_showing_hover_help() {
    use crate::plugins::viewer::input::Frame;
    use bevy::input::{ButtonState, mouse::MouseButtonInput};

    let mut app = viewer();
    let world = app.world_mut();
    let window = world
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(world)
        .unwrap();
    let panel = world
        .query_filtered::<Entity, With<ToolPanel>>()
        .single(world)
        .unwrap();
    let colours = button(world);
    let right = |app: &mut App, state| {
        app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Right,
            state,
            window,
        });
        app.update();
    };

    right(&mut app, ButtonState::Pressed);
    assert!(app.world().resource::<Frame>().drag);
    for entity in [panel, colours] {
        app.world_mut().entity_mut(entity).insert(Hovered(true));
    }
    for _ in 0..3 {
        app.update();
        assert!(app.world().resource::<Frame>().drag);
        assert!(popup_alpha(&mut app).is_none());
    }
    right(&mut app, ButtonState::Released);
    assert!(!app.world().resource::<Frame>().drag);
    assert!(popup_alpha(&mut app).is_some());
    assert_eq!(text::<Detail>(app.world_mut()), "Model colours");

    // A fresh press on the toolbar must not start another camera drag.
    right(&mut app, ButtonState::Pressed);
    assert!(!app.world().resource::<Frame>().drag);
}

#[test]
fn help_fades_once_per_target_and_tab_can_replace_a_hover() {
    let mut app = viewer();
    let colours = button(app.world_mut());
    let play = tool_entity(app.world_mut(), Control::Play);
    app.world_mut().entity_mut(colours).insert(Hovered(true));
    app.update();
    assert_eq!(text::<Detail>(app.world_mut()), "Model colours");
    let opaque = popup_alpha(&mut app).unwrap();
    advance(&mut app, 3000);
    assert_eq!(popup_alpha(&mut app), Some(opaque));
    advance(&mut app, 125);
    assert!((popup_alpha(&mut app).unwrap() - opaque / 2.).abs() < 0.001);
    advance(&mut app, 125);
    assert_eq!(popup_alpha(&mut app), None);
    app.update();
    assert_eq!(popup_alpha(&mut app), None);
    app.insert_resource(InputFocus::from_entity(play));
    app.world_mut().resource_mut::<InputFocusVisible>().0 = true;
    app.update();
    assert_eq!(text::<Description>(app.world_mut()), "Toggle playback");
    assert_eq!(popup_alpha(&mut app), Some(opaque));
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(play));
    app.world_mut().entity_mut(colours).insert(Hovered(false));
    app.update();
    app.world_mut().entity_mut(colours).insert(Hovered(true));
    app.update();
    assert_eq!(text::<Detail>(app.world_mut()), "Model colours");
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(play));
    type_key(&mut app, KeyCode::F1, "");
    assert_eq!(popup_alpha(&mut app), None);
}

#[test]
fn help_and_success_use_independent_hold_times() {
    use crate::plugins::viewer::{photo::Notice, settings::Feedback};
    let mut app = viewer();
    app.insert_resource(Feedback {
        help_seconds: 1.,
        notice_seconds: 4.,
        ..default()
    });
    let colours = button(app.world_mut());
    app.world_mut().entity_mut(colours).insert(Hovered(true));
    app.update();
    assert!(popup_alpha(&mut app).is_some());
    advance(&mut app, 1251);
    assert_eq!(popup_alpha(&mut app), None);
    app.insert_resource(Notice {
        result: Ok("example.png".into()),
    });
    app.update();
    advance(&mut app, 3900);
    assert!(popup_alpha(&mut app).is_some());
    advance(&mut app, 351);
    assert_eq!(popup_alpha(&mut app), None);
}

#[test]
fn capture_feedback_replaces_help_and_restarts_for_each_result() {
    use crate::plugins::viewer::photo::{Failure, Notice};
    let mut app = viewer();
    let photo = tool_entity(app.world_mut(), Control::Photo);
    app.world_mut().entity_mut(photo).insert(Hovered(true));
    app.update();
    assert_eq!(text::<Description>(app.world_mut()), "Save photograph");
    let path = format!("screenshots/{}_0001.png", "workshop".repeat(20));
    app.insert_resource(Notice {
        result: Ok(path.clone().into()),
    });
    app.update();
    assert_eq!(text::<Description>(app.world_mut()), "Screenshot saved");
    assert_eq!(popup_offset(&mut app), Val2::px(0., 7.));
    assert!(matches!(
        app.world_mut()
            .query::<&popup::Popup>()
            .single(app.world())
            .unwrap(),
        popup::Popup::Notice
    ));
    assert_eq!(text::<Detail>(app.world_mut()), path);
    let opaque = popup_alpha(&mut app).unwrap();
    advance(&mut app, 1500);
    assert_eq!(popup_alpha(&mut app), Some(opaque));
    advance(&mut app, 125);
    assert!((popup_alpha(&mut app).unwrap() - opaque / 2.).abs() < 0.001);
    app.insert_resource(Notice {
        result: Err(Failure::Technical("Disk full".into())),
    });
    app.update();
    assert_eq!(text::<Description>(app.world_mut()), "Photograph failed");
    assert_eq!(text::<Detail>(app.world_mut()), "Disk full");
    assert_eq!(popup_alpha(&mut app), Some(opaque));
    advance(&mut app, 1750);
    assert_eq!(popup_alpha(&mut app), Some(opaque));
    advance(&mut app, 3500);
    assert!(!app.world().contains_resource::<Notice>());
    app.update();
    assert_eq!(popup_alpha(&mut app), None);
}

#[test]
fn translated_help_distinguishes_shared_keys_and_disabled_controls() {
    let mut app = viewer();
    for expanded in [false, true] {
        if expanded {
            i18n::show_expanded_text(&mut app);
        }
        let model = tool_entity(app.world_mut(), Control::NextModel);
        assert!(app.world().get::<InteractionDisabled>(model).is_some());
        app.world_mut().entity_mut(model).insert(Hovered(true));
        app.update();
        let help = popup_text(&mut app).unwrap();
        let world = app.world();
        let messages = world.resource::<Controls>();
        assert!(help.contains(&messages.msg_model_no_alternatives()));
        for grid in [false, true] {
            let (left, right) = menu::reference(messages, grid, |id| {
                id == Control::Rotation && world.contains_resource::<ShowRotationCycle>()
            });
            let help = format!("{left}\n{right}");
            let (m, q, e) = if grid {
                (
                    messages.msg_camera_capture_help(),
                    messages.msg_camera_move_down(),
                    messages.msg_camera_move_up(),
                )
            } else {
                (
                    messages.msg_model_next(),
                    messages.msg_camera_orbit_up(),
                    messages.msg_camera_orbit_down(),
                )
            };
            for (key, label) in [
                ("M", m),
                ("Q", q),
                ("E", e),
                ("P / ArrowLeft", messages.msg_playback_previous_clip()),
                ("N / ArrowRight", messages.msg_playback_next_clip()),
            ] {
                assert!(
                    help.contains(&messages.msg_shortcut_label(label, key)),
                    "{help}"
                );
            }
            assert_eq!(help.contains("Num 1 / 3 / 7"), grid);
            assert_eq!(help.contains("F12"), !grid);
        }
    }
}

#[test]
fn language_changes_retranslate_capture_feedback_without_resetting_the_fade() {
    use crate::plugins::viewer::{
        i18n::{LanguageSwitch, Languages, Locale},
        photo::{Failure, Notice},
    };
    let mut app = viewer();
    let path = format!("screenshots/{}_étoile_0001.png", "workshop_".repeat(20));
    for (locale, result, hold_ms, title, detail) in [
        (
            Locale::EnXa,
            Ok(path.clone().into()),
            1500,
            "[Scréénshöt·· såvéd·]",
            path.as_str(),
        ),
        (
            Locale::EnGb,
            Err(Failure::Viewport),
            5000,
            "Photograph failed",
            "No visible viewport",
        ),
    ] {
        app.insert_resource(Notice { result });
        advance(&mut app, 0);
        let opaque = popup_alpha(&mut app).unwrap();
        let original = text::<Description>(app.world_mut());
        app.insert_resource(Dialog::Languages);
        advance(&mut app, 500);
        assert_eq!(popup_alpha(&mut app), None);
        app.world_mut()
            .resource_scope(|world, mut change: Mut<LanguageSwitch>| {
                change.request(Some(locale), &mut world.resource_mut::<Languages>());
            });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while *app.world().resource::<Dialog>() != Dialog::Closed {
            advance(&mut app, 0);
            assert!(std::time::Instant::now() < deadline);
        }
        advance(&mut app, 0);
        assert_ne!(original, title);
        assert_eq!(text::<Description>(app.world_mut()), title);
        assert_eq!(text::<Detail>(app.world_mut()), detail);
        assert_eq!(popup_alpha(&mut app), Some(opaque));
        // The picker already consumed 500 ms. Sample halfway through the fade.
        advance(&mut app, hold_ms - 500 + 125);
        assert!((popup_alpha(&mut app).unwrap() - opaque / 2.).abs() < 0.001);
        advance(&mut app, 125);
        assert_eq!(popup_alpha(&mut app), None);
    }
}

#[test]
fn every_registered_control_has_translated_help_in_its_view() {
    use crate::plugins::viewer::input::registered_controls;
    let mut app = viewer_with_cycle(true);
    for expanded in [false, true] {
        if expanded {
            i18n::show_expanded_text(&mut app);
        }
        let world = app.world();
        let messages = world.resource::<Controls>();
        for grid in [false, true] {
            let (left, right) = menu::reference(messages, grid, |id| {
                id == Control::Rotation && world.contains_resource::<ShowRotationCycle>()
            });
            let help = format!("{left}\n{right}");
            for id in registered_controls(world) {
                let title = presentation::title(id, grid, messages);
                assert!(!title.trim().is_empty(), "{id:?}");
                // Some buttons share one help entry. The language selector
                // shows its native name and has no keyboard shortcut.
                let line = match id {
                    Control::Language => continue,
                    Control::PrevModel | Control::NextModel | Control::Photo if grid => continue,
                    Control::Front
                    | Control::Side
                    | Control::Top
                    | Control::Capture
                    | Control::Faster
                    | Control::Slower
                        if !grid =>
                    {
                        continue;
                    }
                    Control::Front | Control::Side | Control::Top => {
                        messages.msg_shortcut_label(title, "Num 1 / 3 / 7")
                    }
                    Control::Faster | Control::Slower => messages.msg_shortcut_label(
                        messages.msg_camera_wheel_speed(),
                        messages.msg_camera_wheel_label(),
                    ),
                    Control::Capture => messages
                        .msg_shortcut_label(messages.msg_camera_capture_help(), id.shortcut()),
                    _ => messages.msg_shortcut_label(title, id.shortcut()),
                };
                assert!(help.lines().any(|row| row == line), "{id:?} missing {line}");
            }
        }
    }
}
