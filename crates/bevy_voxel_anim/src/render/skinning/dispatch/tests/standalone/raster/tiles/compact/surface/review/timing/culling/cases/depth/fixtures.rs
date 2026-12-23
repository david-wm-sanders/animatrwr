use super::*;

const WALL: u32 = 1.0_f32.to_bits();

fn camera(size: UVec2, n: usize) -> View {
    View::new(Camera::new(size, Vec3::ZERO, Vec3::Z * 12.), vec![true; n])
}

fn pixels(size: UVec2, mut f: impl FnMut(u32, u32) -> bool) -> Vec<[u32; 4]> {
    (0..size.x * size.y)
        .map(|i| [if f(i % size.x, i / size.x) { WALL } else { 0 }; 4])
        .collect()
}

fn scene<'a>(points: &[VoxelPoint], draws: &'a [Instance], views: Vec<View>) -> Scene<'a> {
    let actors = draws
        .iter()
        .map(|d| Character::posed(d, &BoneBounds::new(&points[d.points.clone()])))
        .collect();
    Scene::new(draws, actors, views)
}

fn point(z: i32, color: LinearRgba) -> VoxelPoint {
    VoxelPoint {
        position: VoxelPosition::new(0, 0, z).unwrap(),
        bone_index: 0,
        color,
    }
}

#[test]
fn uncertain_queries_never_prove_occlusion() {
    let p = [point(0, LinearRgba::RED)];
    let view = camera(UVec2::new(129, 131), 1);
    let mut actor = Character::posed(&Instance::new(0..1), &BoneBounds::new(&p));
    let [left, top, right, bottom, z] = query(&actor, &view.camera);
    assert!(left < 64 && right > 64 && top < 65 && bottom > 65 && z > 0);
    actor.world = GlobalTransform::from_translation(Vec3::Z * 11.89);
    assert_eq!(query(&actor, &view.camera), [0; 5]);
    actor.bounds = None;
    assert_eq!(query(&actor, &view.camera), [0; 5]);
}

struct Fixtures<'a> {
    pipes: &'a Pipelines,
    kernels: &'a DepthPipes,
}

impl Fixtures<'_> {
    fn trial<'a>(
        &'a self,
        points: &[VoxelPoint],
        draws: &'a [Instance],
        views: Vec<View>,
    ) -> Trial<'a> {
        let scratch = Scratch::new(&self.pipes.renderer, points, draws, views.len());
        Trial {
            pipes: self.pipes,
            kernels: self.kernels,
            scene: scene(points, draws, views),
            scratch,
        }
    }

    fn small(&self, app: &mut App) {
        let size = UVec2::new(129, 131);
        let points = [
            point(0, LinearRgba::RED),
            point(-1, LinearRgba::GREEN),
            point(-2, LinearRgba::BLUE),
        ];
        let draws = [Instance::new(0..1)];
        let trial = self.trial(&points, &draws, vec![camera(size, 1)]);
        let wall = pixels(size, |_, _| true);
        let open = pixels(size, |_, _| false);
        trial.run(app, "solid", std::slice::from_ref(&wall), false);
        let mut gap = wall.clone();
        gap[((size.y / 2) * size.x + size.x / 2) as usize][2] = 0;
        trial.run(app, "gap", std::slice::from_ref(&gap), false);
        let tie = (0.1_f32 / 12.).to_bits();
        trial.run(app, "tie", &[vec![[tie; 4]; open.len()]], false);
        trial.run(app, "door", &[pixels(size, |x, _| x < 76)], false);
        let close = [Instance {
            world: Mat4::from_translation(Vec3::Z * 11.7),
            ..draws[0].clone()
        }];
        self.trial(&points, &close, vec![camera(size, 1)]).run(
            app,
            "near",
            std::slice::from_ref(&wall),
            false,
        );
        let ghost = [Instance::new(0..2), Instance::new(2..3)];
        self.trial(&points, &ghost, vec![camera(size, 2)])
            .run(app, "ghosts", &[open], false);
        let pair = self.trial(&points, &draws, vec![camera(size, 1), camera(size, 1)]);
        pair.run(app, "closed", &[wall.clone(), wall.clone()], false);
        pair.run(app, "reveal", &[wall.clone(), gap.clone()], false);
        // Move the blocker on just the second camera. Reuse the same
        // pipelines, depth storage, masks, centres and outputs across turns.
        let r = &self.pipes.renderer;
        let make = |v| Page::new(r, &pair.scene, &pair.scratch, v, &wall);
        let pages = [make(0), make(1).staged(&r.gpu)];
        let opening = r.storage(bytemuck::cast_slice(&gap));
        let replay = pair.replay(&pages, Path::Hierarchy);
        for open in [false, true, false, true] {
            let mut e = r.gpu.0.create_command_encoder(&default());
            let src = if open { &opening } else { &pages[0].depth };
            e.copy_buffer_to_buffer(src, 0, &pages[1].depth, 0, src.size());
            replay.run(&mut e, &mut |_| {});
            r.gpu.1.submit([e.finish()]);
            let bit = u32::from(open);
            assert_eq!(words(&r.gpu, &pair.scratch.masks), [bit, 0, bit]);
            assert_eq!(words(&r.gpu, &pages[1].counts), [bit, bit]);
            assert_eq!(words(&r.gpu, &pages[0].counts), [0, 0]);
            app.update();
        }
    }

    fn grids(&self, app: &mut App) {
        grid::visit(|name, _, _, points, draws| {
            if name != "full-main" {
                return;
            }
            for (prefix, scale) in [("full", 1.), ("partial", 0.3)] {
                let view = grid_view(grid::camera(scale), draws.len());
                let size = view.camera.size;
                let trial = self.trial(points, draws, vec![view]);
                for shape in ["open", "corner", "wall"] {
                    let z = pixels(size, |x, y| match shape {
                        "open" => false,
                        "corner" => x < size.x / 2 || y >= size.y * 3 / 4,
                        _ => true,
                    });
                    trial.run(app, &format!("{prefix}-{shape}"), &[z], true);
                }
            }
        });
    }
}

#[test]
#[ignore = "supervised 7D GPU replay with vanilla assets and Stage 1 draw CSVs"]
fn profile_depth_rejection() {
    profile(|app, pipes| {
        let kernels = DepthPipes::new(&pipes.renderer.gpu);
        let fixtures = Fixtures {
            pipes,
            kernels: &kernels,
        };
        fixtures.small(app);
        if std::env::var_os("RWR_RASTER_PILOT").is_none() {
            fixtures.grids(app);
        }
    });
}
