// Plan 46 · 3C.4. Replay wide C2 with both palettes, retaining the original
// source-over and unmasked depth-weighted renders as independent controls.
fn review_samples(scene: &str, red: &[GlowSample], panda: &[GlowSample], pair: &[GlowSample]) {
    let mut hand = 0;
    let mut over_rear = 0;
    let mut mixed = 0;
    for (i, ((r, b), both)) in red.iter().zip(panda).zip(pair).enumerate() {
        assert_eq!((r.depth, r.ink != 0), (both.depth, both.ink != 0));
        assert_eq!((b.depth, b.ink != 0), (both.depth, both.ink != 0));
        assert_eq!((r.cyan, b.red), (0., 0.));
        if both.ink != 0 {
            // With one selection, tag 2 identifies that owner's final ink.
            assert!(matches!((r.ink, b.ink), (1, 2) | (2, 1)));
            assert!(matches!(both.ink, 2 | 3));
            if r.ink == 2 {
                assert_eq!((r.red, both.red), (0., 0.));
            } else {
                assert_eq!((b.cyan, both.cyan), (0., 0.));
            }
            if scene != "level" {
                let behind = if scene == "panda" {
                    both.red
                } else {
                    both.cyan
                };
                assert_eq!(behind, 0., "rear halo on foreground ink");
            }
            if both.red + both.cyan > 0. {
                over_rear += 1;
                if scene == "cross-0"
                    && (412..440).contains(&(i / 4 % 800))
                    && (242..280).contains(&(i / 3200))
                {
                    assert!(both.red > 0. && b.ink == 2);
                    hand += 1;
                }
            }
        }
        if r.red > 0. && b.cyan > 0. {
            mixed += 1;
            assert!(both.red >= 0. && both.cyan >= 0.);
            assert!(both.red + both.cyan <= r.red + b.cyan - r.red * b.cyan + 0.001);
        } else {
            // Any lane with one eligible source must keep its isolated colour.
            assert!((both.red - r.red).abs() < 0.001 && (both.cyan - b.cyan).abs() < 0.001);
        }
    }
    if scene == "cross-0" {
        assert!(hand > 0);
    }
    if scene == "panda" {
        assert!(over_rear > 0);
    }
    if scene == "edge" {
        let touches = |x| {
            pair.chunks_exact(3200)
                .filter(|row| row[x * 4..x * 4 + 4].iter().any(|s| s.red + s.cyan > 0.))
                .count()
        };
        assert!(touches(0usize) > 0 && touches(799usize) == 0);
    }
    eprintln!("review {scene} hand={hand} over_rear={over_rear} mixed={mixed}");
}

fn selection_review(app: &mut App, cam: Entity, cowboy: Entity, panda: Entity) {
    use bevy_voxel_anim::{GLOW_TRIAL, VoxelSelectionGlow};
    let red = VoxelSelectionGlow {
        colour: LinearRgba::new(1., 0., 0., 0.75),
        radius: 12.,
        ..default()
    };
    let method = |id| GLOW_TRIAL.store(id, std::sync::atomic::Ordering::Relaxed);
    let mut first = true;
    for (name, x, z, u, w) in [
        ("cross-0", -9., 0., 9., -50.),
        ("cross-1", 0., 0., 0., -50.),
        ("cross-2", 9., 0., -9., -50.),
        ("panda", -11., -50., 9., 0.),
        ("edge", -52., 0., -46., -50.),
        ("level", -11., 0., 11., 0.),
    ] {
        app.world_mut()
            .entity_mut(cowboy)
            .insert(Transform::from_xyz(x, 0., z));
        app.world_mut()
            .entity_mut(panda)
            .insert(Transform::from_xyz(u, 0., w));
        let mut clear: Option<Vec<GlowSample>> = None;
        for blocked in [false, true] {
            if blocked && !name.starts_with("cross-") {
                break;
            }
            let scene = if blocked {
                name.replace("cross", "wall")
            } else {
                name.to_owned()
            };
            let centre = (300 * 800 + 400) * 4;
            let wall = blocked.then(|| {
                let entity = panel(app, cam, false);
                app.world_mut()
                    .get_mut::<Transform>(entity)
                    .unwrap()
                    .rotate_local_z(0.23);
                assert!((0..12).any(|attempt| {
                    let shot = frame(app, cam, &format!("warm-{scene}-{attempt}"), 2);
                    shot[centre..centre + 4] == [0, 255, 0, 255]
                }));
                entity
            });
            let shot = |app: &mut App, label: &str| frame(app, cam, &format!("{scene}-{label}"), 2);
            let warm = |app: &mut App, label: &str, previous: &[u8]| {
                (0..12)
                    .map(|attempt| frame(app, cam, &format!("warm-{label}-{attempt}"), 2))
                    .find(|image| image != previous)
                    .unwrap_or_else(|| panic!("no visible change for {label}"))
            };
            method(9);
            let off = shot(app, "off");
            app.world_mut().entity_mut(cowboy).insert(red);
            let mut reference = first.then(|| warm(app, "single", &off));
            let single = (!blocked).then(|| glow_samples(app, cam, &format!("{scene}-red")));
            if blocked {
                shot(app, "red");
            }
            for (colour, green) in [("cyan", 1.), ("blue", 0.)] {
                app.world_mut()
                    .entity_mut(panda)
                    .insert(VoxelSelectionGlow {
                        colour: LinearRgba::new(0., green, 1., 0.75),
                        radius: 8.,
                        ..default()
                    });
                if let Some(prev) = reference.take() {
                    warm(app, "pair", &prev);
                    first = false;
                }
                method(0);
                shot(app, &format!("{colour}-over"));
                method(2);
                shot(app, &format!("{colour}-weighted"));
                method(9);
                let pair = glow_samples(app, cam, &format!("{scene}-{colour}-wide-combined"));
                app.world_mut()
                    .entity_mut(cowboy)
                    .remove::<VoxelSelectionGlow>();
                if let Some(r) = &single {
                    let b = glow_samples(app, cam, &format!("{scene}-{colour}"));
                    review_samples(&scene, r, &b, &pair);
                } else {
                    shot(app, colour);
                    check_wall(&scene, clear.as_deref().unwrap(), &pair, centre);
                }
                if colour == "cyan" && !blocked {
                    clear = Some(pair);
                }
                app.world_mut()
                    .entity_mut(panda)
                    .remove::<VoxelSelectionGlow>();
                if colour == "cyan" {
                    app.world_mut().entity_mut(cowboy).insert(red);
                }
            }
            assert!(
                shot(app, "restored") == off,
                "Standard changed after removal in {scene}"
            );
            let report = app
                .world()
                .resource::<RenderDevice>()
                .wgpu_device()
                .generate_allocator_report()
                .unwrap();
            assert!(!report.allocations.iter().any(|a| matches!(
                a.name.as_str(),
                "Half-resolution selection pages" | "Selection parameters"
            )));
            if let Some(entity) = wall {
                app.world_mut().despawn(entity);
            }
        }
        if env::var_os("RWR_46_PILOT").is_some() {
            break;
        }
    }
}
