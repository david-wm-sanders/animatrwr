// Plan 46 Stage 6B. Used only in the instrumented archive.
#[test]
#[ignore = "supervised active selection costs"]
fn selection_active_cost() {
    use crate::plugins::viewer::{glow::radius, settings::GlowRange};
    use bevy_voxel_anim::{GLOW_COUNT, VoxelSelectionGlow};
    use std::sync::atomic::Ordering;
    let size = match env::var("RWR_46_SIZE").unwrap().as_str() {
        "hd" => HD,
        "uhd" => UVec2::new(3840, 2160),
        _ => panic!(),
    };
    let gpu = env::var_os("RWR_46_GPU").is_some();
    let images = env::var_os("RWR_46_IMAGES").is_some();
    let ordered = env::var_os("RWR_46_ORDERED").is_some();
    let reverse = env::var_os("RWR_46_REVERSE").is_some();
    let samples = if env::var_os("RWR_46_PILOT").is_some() {
        10
    } else {
        120
    };
    let (mut app, cam) = start_sized(true, true, size);
    app.world_mut().resource_mut::<AnimationViewer>().show_ui = false;
    app.world_mut().write_message(ToggleGrid);
    for _ in 0..24 {
        app.update();
    }
    let world = app.world_mut();
    let full = *world.get::<Transform>(cam).unwrap();
    let models = &world.resource::<LoadedCatalog>().models;
    assert_eq!(models.len(), 274);
    let ids = ["soldier_cowboy_pink", "costume_panda"]
        .map(|key| models.iter().find(|m| m.0 == key).unwrap().1.id());
    let mut actors = Vec::new();
    for (root, model, transform, mut player) in world
        .query::<(Entity, &VoxelModelRef, &Transform, &mut AnimationPlayer)>()
        .iter_mut(world)
    {
        player.clip_name = "running".into();
        player.time = 0.2;
        player.playing = false;
        actors.push((root, model.0.id(), *transform));
    }
    assert_eq!(actors.len(), 274);
    let selected = ids.map(|id| actors.iter().find(|(_, m, _)| *m == id).unwrap().0);
    for scene in ["close", "full", "partial"] {
        let target = Vec3::new(0., 27.5, 0.);
        let mut camera = full;
        let expected = match scene {
            "close" => {
                camera = Transform::from_xyz(0., 27.5, 102.);
                2..=2
            }
            "full" => 274..=274,
            _ => {
                camera.translation = target + (full.translation - target) * 0.3;
                camera.look_at(target, Vec3::Y);
                2..=273
            }
        };
        app.world_mut().entity_mut(cam).insert(camera);
        for &(root, _, original) in &actors {
            let mut actor = app.world_mut().entity_mut(root);
            actor.remove::<VoxelSelectionGlow>();
            let Some(i) = selected.iter().position(|id| *id == root) else {
                actor.insert(if scene == "close" {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                });
                continue;
            };
            // Centre the same two actors in front of the grid, 50 units apart along the view.
            let z = if scene == "close" { 0. } else { 160. };
            let offset = if i == 0 {
                Vec3::new(-9., 0., z)
            } else {
                Vec3::new(9., 0., z - 50.)
            };
            actor.insert((
                Visibility::Inherited,
                Transform {
                    translation: camera.rotation * offset,
                    ..original
                },
            ));
        }
        let n = settle(&mut app, cam, expected).expected;
        let view = app.world().get::<Camera>(cam).unwrap();
        let radii = selected.map(|id| {
            let w = app.world();
            let model = &w.get::<VoxelModelRef>(id).unwrap().0;
            let centre = w
                .resource::<Assets<bevy_rwr_assets::VoxelModelAsset>>()
                .get(model)
                .unwrap()
                .rest_pose_center;
            let pos = w
                .get::<GlobalTransform>(id)
                .unwrap()
                .transform_point(centre);
            let scale = 0.5 * size.y as f32 * view.clip_from_view().y_axis.y.abs()
                / -(camera.compute_affine().inverse().transform_point3(pos).z);
            radius(GlowRange::default(), scale)
        });
        let mut modes = if images {
            vec!["off", "one", "rear", "pair", "stress"]
        } else if ordered {
            vec!["pair", "stress"]
        } else if gpu {
            vec!["one", "pair", "stress"]
        } else {
            vec!["off", "one", "pair", "stress"]
        };
        if reverse {
            modes.reverse();
        }
        let mut controls = Vec::new();
        for mode in modes {
            let owners = match mode {
                "off" => 0,
                "one" | "rear" => 1,
                _ => 2,
            };
            // Start each case without a high-water allocation from a larger effect.
            for id in selected {
                app.world_mut()
                    .entity_mut(id)
                    .remove::<VoxelSelectionGlow>();
            }
            settle(&mut app, cam, n..=n);
            for (i, id) in selected.into_iter().enumerate() {
                if !match mode {
                    "off" => false,
                    "one" => i == 0,
                    "rear" => i == 1,
                    _ => true,
                } {
                    continue;
                }
                app.world_mut().entity_mut(id).insert(VoxelSelectionGlow {
                    radius: if mode == "stress" { 16. } else { radii[i] },
                    colour: if i == 0 {
                        LinearRgba::new(1., 0., 0., 0.75)
                    } else {
                        LinearRgba::new(0., 1., 1., 0.75)
                    },
                    ..default()
                });
            }
            let label = format!("{scene},{mode}");
            let mut last = settle(&mut app, cam, n..=n);
            let mut warm = 0;
            for _ in 0..240 {
                GLOW_COUNT.store(0, Ordering::Relaxed);
                app.update();
                last = report(&app, cam).unwrap();
                if last.complete && GLOW_COUNT.load(Ordering::Relaxed) == owners {
                    warm += 1;
                } else {
                    warm = 0;
                }
                if warm == 16 {
                    break;
                }
            }
            assert_eq!(warm, 16, "missing {label}");
            let memory = app
                .world()
                .resource::<RenderDevice>()
                .wgpu_device()
                .generate_allocator_report()
                .unwrap();
            let scratch = memory
                .allocations
                .iter()
                .filter(|a| {
                    matches!(
                        a.name.as_str(),
                        "Selection parameters" | "Half-resolution selection pages"
                    )
                })
                .collect::<Vec<_>>();
            assert_eq!(scratch.len(), owners as usize * 2);
            let bytes = scratch.iter().map(|a| a.size).sum::<u64>();
            eprintln!("setup,{label},{n},{:.3},{:.3},{bytes}", radii[0], radii[1]);
            if images {
                capture(&mut app, cam, &format!("{scene}-{mode}"));
                let bytes = std::fs::read(
                    PathBuf::from(env::var_os("RWR_CAMERA_OUTPUT").unwrap())
                        .join(format!("{scene}-{mode}.rgba")),
                )
                .unwrap();
                assert_eq!(bytes.len(), size.x as usize * size.y as usize * 4);
                controls.push(bytes);
                continue;
            }
            let mut rows = Vec::new();
            let mut batch = gpu.then(|| {
                let paths = (0..owners)
                    .flat_map(|owner| {
                        (0..7).map(move |i| {
                            DiagnosticPath::new(format!("render/glow{owner}_{i}/elapsed_gpu"))
                        })
                    })
                    .chain([DiagnosticPath::new("render/glow_present/elapsed_gpu")])
                    .collect();
                gpu_benchmark::timestamps::Samples::next(&app, samples, paths)
            });
            for _ in 0..samples + gpu_benchmark::timestamps::DRAIN {
                GLOW_COUNT.store(0, Ordering::Relaxed);
                let now = Instant::now();
                app.update();
                let ms = now.elapsed().as_secs_f64() * 1000.;
                assert_eq!(GLOW_COUNT.load(Ordering::Relaxed), owners);
                let next = report(&app, cam).unwrap();
                assert!(
                    next.complete
                        && next.frame == last.frame + 1
                        && next.generation == last.generation
                        && next.expected == n,
                    "{label} {next:?}"
                );
                last = next;
                if let Some(b) = &mut batch {
                    if let Some(times) = b.read(&app) {
                        let mut row = vec![0.; 6];
                        for field in times[..times.len() - 1].chunks_exact(7) {
                            row[0] += field[0];
                            row[1] += field[1..5].iter().sum::<f64>();
                            row[2] += field[5];
                            row[3] += field[6];
                        }
                        row[4] = *times.last().unwrap();
                        row[5] = times.iter().sum();
                        rows.push(row);
                    }
                } else {
                    rows.push(vec![ms]);
                }
                if rows.len() == samples {
                    break;
                }
            }
            if let Some(b) = batch {
                b.verify(&label);
            }
            assert_eq!(rows.len(), samples);
            for column in 0..rows[0].len() {
                let mut values = rows.iter().map(|r| r[column]).collect::<Vec<_>>();
                values.sort_by(f64::total_cmp);
                let median = values[samples / 2 - 1].midpoint(values[samples / 2]);
                eprintln!(
                    "active,{label},{column},{median:.7},{:.7}",
                    values[(95 * samples).div_ceil(100) - 1]
                );
            }
        }
        if images {
            let count = (0..controls[0].len())
                .step_by(4)
                .filter(|&i| {
                    let base = &controls[0][i..i + 3];
                    [&controls[1], &controls[2]]
                        .iter()
                        .all(|img| &img[i..i + 3] != base)
                })
                .count();
            assert!(count > 0, "no shared influence {scene}");
            eprintln!("overlap,{scene},{count}");
        }
    }
    gpu_benchmark::supervision::boundary(&mut app, "after").unwrap();
}
