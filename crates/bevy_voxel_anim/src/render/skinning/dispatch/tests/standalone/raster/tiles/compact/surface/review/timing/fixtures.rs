//! Replay identical prepared inputs for the three implementations. Two
//! camera/clip samples alternate, independent of the A/B submission order.
use super::*;

struct Scene<'a> {
    views: Vec<Camera>,
    actors: Vec<(&'a VoxelModelAsset, Instance)>,
    effects: [Effect; 2],
    paused: bool,
    regions: bool,
    frozen: Option<Instance>,
}

impl Scene<'_> {
    fn replay<'a>(&self, trial: &'a Trial, mode: Mode) -> Replay<'a> {
        let mut replay = Replay::default();
        let mut renderer = trial.renderer.clone();
        let mut shared = [None, None];
        for (view, cam) in self.views.iter().enumerate() {
            let mut fx = self.effects;
            let mut hits = Vec::new();
            for (i, (model, draw)) in self.actors.iter().enumerate() {
                let draw = if view > 0 {
                    self.frozen.as_ref().unwrap_or(draw)
                } else {
                    draw
                };
                let mut frame = cam.frame(&mut renderer, &model.points, draw, true);
                if mode == Mode::Staged {
                    if view == 0 || self.frozen.is_some() {
                        replay.bytes += frame.staged_centres().size();
                        if !self.paused && view == 0 {
                            replay.skin(&trial.renderer, &frame, std::slice::from_ref(draw));
                        }
                        shared[i] = frame.centres.clone();
                    } else {
                        frame.centres = shared[i].clone();
                    }
                }
                hits.push(replay.gather(trial, frame, mode, &mut fx[i], self.regions));
            }
            replay.resolve(trial, &hits, fx, cam.size);
        }
        replay
    }

    fn inventory(&self, trial: &Trial, name: &str) {
        let mut renderer = trial.renderer.clone();
        let mut front = Vec::new();
        for (view, cam) in self.views.iter().enumerate() {
            for (i, (model, draw)) in self.actors.iter().enumerate() {
                let draw = if view > 0 {
                    self.frozen.as_ref().unwrap_or(draw)
                } else {
                    draw
                };
                let frame = cam.frame(&mut renderer, &model.points, draw, true);
                let path = if self.regions {
                    Pathway::Regions
                } else {
                    Pathway::Flat
                };
                let (cloud, _) = trial.projected_surface(&frame, path, self.effects[i]);
                let count = frame.batches[0].count;
                let mut seen = vec![false; model.points.len()];
                let mut samples = 0;
                if self.actors.len() == 2 {
                    if i == 0 {
                        front = cloud.pixels.iter().map(|p| p.depth).collect();
                    } else {
                        let behind = cloud
                            .pixels
                            .iter()
                            .zip(&front)
                            .filter(|(p, z)| p.owner != 0 && p.depth < **z)
                            .count();
                        eprintln!("occluded,{name},{behind}");
                    }
                }
                for pixel in cloud.pixels {
                    if pixel.owner != 0 {
                        seen[((pixel.owner - 1) % count) as usize] = true;
                        samples += 1;
                    }
                }
                let distinct = seen.iter().filter(|&&x| x).count();
                let swept = self.effects[i][2] > 0.;
                eprintln!("work,{name},{view},{i},{count},{samples},{distinct},{swept}");
                assert!(distinct > 0);
            }
        }
    }
}

fn series(app: &mut App, pair: [&Trial; 2], name: &str, scenes: [Scene; 2]) {
    let [staged, fused] = pair;
    let gpu = &staged.renderer.gpu;
    let build = |trial, mode| scenes.each_ref().map(|s| s.replay(trial, mode));
    let a = build(staged, Mode::Staged);
    let b = build(fused, Mode::Late);
    let c = build(fused, Mode::Baked);
    for (j, scene) in scenes.iter().enumerate() {
        app.update();
        scene.inventory(fused, name);
        let original = a[j].check(gpu);
        let late = b[j].check(gpu);
        let baked = c[j].check(gpu);
        let swept = scene
            .effects
            .map(|fx| u8::from(fx[2] > 0.))
            .into_iter()
            .sum();
        for (k, x) in original.iter().enumerate() {
            assert!(x.iter().eq(&late[k]));
            projection::compare_sweeps(name, x, &baked[k], swept);
        }
    }
    measure(
        app,
        gpu,
        name,
        &[("staged", &a), ("repeat", &a), ("late", &b), ("baked", &c)],
    );
}

pub(super) fn scenes(
    app: &mut App,
    pair: [&Trial; 2],
    [agent, panda, cowboy]: [&VoxelModelAsset; 3],
    clip: &AnimationClip,
    pilot: bool,
) {
    let sweep = motion::sweep(2.5);
    for name in [
        "moving", "paused", "shared", "frozen", "sweep", "close", "overlap0", "overlap1",
        "overlap2",
    ] {
        let scenes = [0., 1.].map(|step| {
            let paused = name == "paused";
            let frozen = name == "frozen";
            let close = name == "close";
            let t = if paused {
                0.1
            } else {
                ((2.5 + step / 30.) * clip.speed).rem_euclid(clip.end_time)
            };
            let cam = |x| {
                Camera::new(
                    UVec2::splat(if close { 512 } else { 320 }),
                    TARGET,
                    Vec3::new(x, 9., if close { 47. } else { 88. }),
                )
            };
            let mut views = vec![cam(14. + step * 3.)];
            if name == "shared" || frozen {
                views.push(cam(-14.));
            }
            let (actors, effects) = if name.starts_with("overlap") {
                let fx = match name {
                    "overlap0" => [HALF, HALF],
                    "overlap1" => [sweep, HALF],
                    _ => [sweep, sweep],
                };
                (
                    vec![
                        (panda, pose(panda, clip, t, *views[0].view.back() * 10.)),
                        (agent, pose(agent, clip, t, *views[0].view.forward() * 10.)),
                    ],
                    fx,
                )
            } else {
                let fx = if matches!(name, "sweep" | "close") {
                    sweep
                } else {
                    HALF
                };
                (vec![(cowboy, pose(cowboy, clip, t, Vec3::ZERO))], [fx, OFF])
            };
            let frozen = frozen.then(|| pose(cowboy, clip, 0.1, Vec3::ZERO));
            Scene {
                actors,
                effects,
                views,
                paused,
                regions: close,
                frozen,
            }
        });
        series(app, pair, name, scenes);
        if pilot {
            return;
        }
    }
}

// Keep Stage 1's actual 1080p draw orders. Stop at projected Classic
// candidates. A global grid depth test would merge independent surfaces.
fn grid_front<'a>(trial: &'a Trial, frame: Frame, draws: &[Instance]) -> (Replay<'a>, Buffer) {
    let mut replay = Replay::default();
    let n = frame
        .batches
        .iter()
        .map(|b| u64::from(b.count))
        .sum::<u64>();
    let records = storage(&trial.renderer.gpu, n * 2 * RECORD);
    let (kernel, groups) = PointProjection::Default.bindings(
        &trial.renderer.gpu,
        &frame,
        &records,
        &trial.flat.0[PROJECT],
    );
    if frame.centres.is_some() {
        replay.skin(&trial.renderer, &frame, draws);
        replay.bytes += n * 16;
    } else {
        replay.bytes += frame.batches.iter().map(|b| b.poses.size()).sum::<u64>();
    }
    replay.bytes += records.size()
        + frame.batches[0].points.size()
        + frame.batches.iter().map(|b| b.params.size()).sum::<u64>();
    replay.calls += u32::try_from(draws.len()).unwrap();
    replay.labels.push(PROJECT_VIEW);
    replay.steps.push(Box::new(move |e, stamp| {
        let mut pass = e.begin_compute_pass(&default());
        pass.set_pipeline(&kernel);
        for (group, b) in groups.iter().zip(&frame.batches) {
            pass.set_bind_group(0, &**group, &[]);
            pass.dispatch_workgroups(
                b.count.div_ceil(THREADS),
                if frame.centres.is_some() { 2 } else { 1 },
                1,
            );
        }
        drop(pass);
        stamp(e);
    }));
    (replay, records)
}

pub(super) fn grids(app: &mut App, [staged, fused]: [&Trial; 2]) {
    let gpu = &staged.renderer.gpu;
    grid::visit(|name, view, clip, points, draws| {
        let mut draws = draws.to_vec();
        for draw in &mut draws {
            draw.outline = Some((*view.forward() * 2.5, 0xff00_0000));
        }
        let prepare = |trial: &Trial| {
            let mut r = trial.renderer.clone();
            r.coverage = Coverage::Billboards {
                samples: 4,
                right: *view.right(),
                up: *view.up(),
            };
            r.prepare(UVec2::new(1920, 1080), clip, &[points], &draws)
        };
        let (a, ra) = grid_front(staged, prepare(staged), &draws);
        let (b, rb) = grid_front(fused, prepare(fused), &draws);
        a.check(gpu);
        b.check(gpu);
        let expected = read_buffer(gpu, &ra);
        assert!(expected.iter().any(|&v| v != 0));
        assert!(expected == read_buffer(gpu, &rb));
        let a = std::slice::from_ref(&a);
        measure(
            app,
            gpu,
            name,
            &[
                ("staged", a),
                ("repeat", a),
                ("baked", std::slice::from_ref(&b)),
            ],
        );
    });
}
