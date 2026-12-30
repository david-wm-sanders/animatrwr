// Include beside plan_00046_capture.rs in viewer/tests/offscreen/colour/raster.rs.
// Each capture is followed by one instrumented update of the frozen scene.
#[derive(Clone, Copy, Debug)]
struct GlowSample {
    red: f32,
    cyan: f32,
    depth: f32,
    ink: u32,
}

fn glow_samples(app: &mut App, cam: Entity, name: &str) -> Vec<GlowSample> {
    use bevy::render::render_resource::MapMode;
    use bevy_voxel_anim::sample46;
    frame(app, cam, name, 2);
    sample46::REQUEST.store(true, std::sync::atomic::Ordering::Relaxed);
    app.update();
    assert!(report(app, cam).unwrap().complete);
    let buffer = sample46::RESULT
        .lock()
        .unwrap()
        .take()
        .expect("missing replay");
    buffer.slice(..).map_async(MapMode::Read, |r| r.unwrap());
    app.world()
        .resource::<RenderDevice>()
        .poll(gpu_benchmark::readback_wait())
        .unwrap();
    let bytes = buffer.slice(..).get_mapped_range().unwrap();
    let samples: Vec<_> = bytes
        .chunks_exact(16)
        .map(|v| {
            let word = |i: usize| v[i..i + 4].try_into().unwrap();
            GlowSample {
                red: f32::from_le_bytes(word(0)),
                cyan: f32::from_le_bytes(word(4)),
                depth: f32::from_le_bytes(word(8)),
                ink: u32::from_le_bytes(word(12)),
            }
        })
        .collect();
    assert_eq!(samples.len(), 800 * 600 * 4);
    let lit = samples.iter().filter(|s| s.red > 0. || s.cyan > 0.).count();
    let protected = samples.iter().filter(|s| s.ink != 0).count();
    eprintln!("3C {name} lit={lit} ink={protected}");
    assert!(lit > 0 && protected > 0);
    assert!(samples.iter().all(|s| s.ink < 4), "depth mismatch {name}");
    samples
}

// A single selected root always has tag 1 (code 2 in this replay).
// Identify each body independently of the pair's entity order.
fn check_pair(red: &[GlowSample], cyan: &[GlowSample], pair: &[GlowSample], red_front: bool) {
    let mut mixed = 0;
    let mut over_rear = 0;
    let mut hand = 0;
    let mut max_error = 0_f32;
    for (i, ((r, c), p)) in red.iter().zip(cyan).zip(pair).enumerate() {
        assert_eq!((r.depth, r.ink != 0), (p.depth, p.ink != 0));
        assert_eq!((c.depth, c.ink != 0), (p.depth, p.ink != 0));
        assert_eq!((r.cyan, c.red), (0., 0.));
        if p.ink != 0 {
            assert!(matches!((r.ink, c.ink), (2, 1) | (1, 2)));
            assert!(matches!(p.ink, 2 | 3));
            if r.ink == 2 {
                assert_eq!((r.red, p.red), (0., 0.));
            }
            if c.ink == 2 {
                assert_eq!((c.cyan, p.cyan), (0., 0.));
            }
            if red_front {
                assert_eq!((c.cyan, p.cyan), (0., 0.));
            } else {
                assert_eq!((r.red, p.red), (0., 0.));
            }
            if p.red + p.cyan > 0. {
                over_rear += 1;
                let (x, y) = (i / 4 % 800, i / 3200);
                if red_front && (412..440).contains(&x) && (242..280).contains(&y) {
                    assert_eq!(c.ink, 2);
                    hand += 1;
                }
            }
        }
        if r.red > 0. && c.cyan > 0. {
            mixed += 1;
        }
        let (a, b) = if red_front {
            (r.red, c.cyan * (1. - r.red))
        } else {
            (r.red * (1. - c.cyan), c.cyan)
        };
        max_error = max_error.max((p.red - a).abs()).max((p.cyan - b).abs());
    }
    eprintln!(
        "3C mixed={mixed} max_error={max_error} red_front={red_front} over_rear={over_rear} hand={hand}"
    );
    assert!(mixed > 0 && max_error < 0.001 && over_rear > 0);
    assert!(!red_front || hand > 0);
}

fn selection_depth(app: &mut App, cam: Entity, cowboy: Entity, panda: Entity) {
    use bevy_voxel_anim::VoxelSelectionGlow;
    let red = VoxelSelectionGlow {
        colour: LinearRgba::new(1., 0., 0., 0.75),
        radius: 12.,
        ..default()
    };
    let cyan = VoxelSelectionGlow {
        colour: LinearRgba::new(0., 1., 1., 0.75),
        radius: 8.,
        ..default()
    };
    let pose = |app: &mut App, x, z, u, w| {
        app.world_mut()
            .entity_mut(cowboy)
            .insert(Transform::from_xyz(x, 0., z));
        app.world_mut()
            .entity_mut(panda)
            .insert(Transform::from_xyz(u, 0., w));
    };
    pose(app, -11., -50., 9., 0.);
    app.world_mut().entity_mut(cowboy).insert(red);
    let a = glow_samples(app, cam, "panda-red");
    app.world_mut().entity_mut(panda).insert(cyan);
    let pair = glow_samples(app, cam, "panda-both");
    app.world_mut()
        .entity_mut(cowboy)
        .remove::<VoxelSelectionGlow>();
    let b = glow_samples(app, cam, "panda-cyan");
    let index = (282 * 800 + 389) * 4;
    for (label, data) in [("red", &a), ("cyan", &b), ("both", &pair)] {
        eprintln!("3C pixel {label} {:?}", &data[index..index + 4]);
    }
    let pixel = &pair[index..index + 4];
    assert_eq!(pixel.iter().filter(|s| s.ink != 0).count(), 3);
    assert!(
        pixel
            .iter()
            .any(|s| s.depth == 0. && s.red > 0. && s.cyan > 0.)
    );
    check_pair(&a, &b, &pair, false);
    drop((a, b, pair));
    if env::var_os("RWR_46_PILOT").is_some() {
        return;
    }
    app.world_mut().entity_mut(cowboy).insert(red);
    pose(app, -52., 0., -46., -50.);
    let edge = glow_samples(app, cam, "edge-both");
    let touches = |x| {
        edge.chunks_exact(800 * 4)
            .filter(|row| row[x * 4..x * 4 + 4].iter().any(|s| s.red + s.cyan > 0.))
            .count()
    };
    assert!(touches(0usize) > 0 && touches(799usize) == 0);
    drop(edge);
    for (i, x) in [-9., 0., 9.].into_iter().enumerate() {
        pose(app, x, 0., -x, -50.);
        let clear = glow_samples(app, cam, &format!("cross-{i}"));
        if i == 0 {
            app.world_mut()
                .entity_mut(panda)
                .remove::<VoxelSelectionGlow>();
            let only_red = glow_samples(app, cam, "hand-red");
            app.world_mut()
                .entity_mut(cowboy)
                .remove::<VoxelSelectionGlow>();
            app.world_mut().entity_mut(panda).insert(cyan);
            let only_cyan = glow_samples(app, cam, "hand-cyan");
            check_pair(&only_red, &only_cyan, &clear, true);
            app.world_mut().entity_mut(cowboy).insert(red);
        }
        let wall = panel(app, cam, false);
        app.world_mut()
            .get_mut::<Transform>(wall)
            .unwrap()
            .rotate_local_z(0.23);
        app.world_mut()
            .entity_mut(cowboy)
            .remove::<VoxelSelectionGlow>();
        app.world_mut()
            .entity_mut(panda)
            .remove::<VoxelSelectionGlow>();
        // A complete voxel frame doesn't imply Bevy's first unlit mesh
        // pipeline has finished compiling. Require actual wall coverage.
        let centre = (300 * 800 + 400) * 4;
        if i == 0 {
            assert!(
                (0..12).any(|attempt| {
                    let shot = frame(app, cam, &format!("warm-{attempt}"), 2);
                    shot[centre..centre + 4] == [0, 255, 0, 255]
                }),
                "opaque wall never appeared"
            );
        }
        let base = frame(app, cam, &format!("wall-{i}-off"), 2);
        assert_eq!(&base[centre..centre + 4], &[0, 255, 0, 255]);
        app.world_mut().entity_mut(cowboy).insert(red);
        app.world_mut().entity_mut(panda).insert(cyan);
        let blocked = glow_samples(app, cam, &format!("wall-{i}-both"));
        check_wall(&i.to_string(), &clear, &blocked, centre);
        app.world_mut().despawn(wall);
    }
}

fn check_wall(i: &str, clear: &[GlowSample], blocked: &[GlowSample], centre: usize) {
    let mut hidden = 0;
    let mut split = 0;
    let mut exposed = 0;
    let wall_z = blocked[centre].depth;
    assert!(wall_z > 0. && clear.iter().all(|s| s.depth < wall_z * 0.99));
    for (before, after) in clear.chunks_exact(4).zip(blocked.chunks_exact(4)) {
        let mut mask = 0;
        for (s, t) in before.iter().zip(after) {
            if t.depth >= wall_z * 0.99 {
                mask += 1;
                assert_eq!((t.red, t.cyan), (0., 0.));
                if s.red + s.cyan > 0. {
                    hidden += 1;
                }
            } else if t.red + t.cyan > 0. {
                exposed += 1;
            }
        }
        if (1..4).contains(&mask) && after.iter().any(|s| s.red + s.cyan > 0.) {
            split += 1;
        }
    }
    eprintln!("3C wall {i} rejected={hidden} split={split} exposed={exposed} z={wall_z}");
    assert!(hidden > 0 && split > 0 && exposed > 0);
}
