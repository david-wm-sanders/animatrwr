//! Stage 8B.2. Verify whole-actor pages against the unculled Stage 7
//! control. Dense output is solely for checking all four sample lanes.
use super::*;
use bevy::math::URect;
use scale::atlas::{Kernels, Request, Saved};

const SIZE: UVec2 = UVec2::splat(320);
const SOURCE_PAIR: &str = include_str!("paged.wesl");

#[test]
fn tiled_pair_bindings() {
    let module = validate(SOURCE_PAIR, None).unwrap();
    assert_eq!(
        kernel_bindings(&module, "gather_tiles"),
        [2, 8, 9, 18, 19, 20, 21, 22, 23]
    );
}

struct Probe<'a> {
    pipes: &'a Pipelines,
    control: Verification,
    tiles: Kernels,
    gather: ComputePipeline,
}

pub(super) fn request(scene: &Scene, slot: usize) -> Request {
    let [x, y, right, bottom, _] = depth::query(&scene.actors[slot], &scene.views[0].camera);
    let pixels = if x < right && y < bottom {
        URect::new(x, y, right, bottom)
    } else {
        // The posed box can cross the near plane. Stay conservative.
        let size = scene.views[0].camera.size;
        URect::new(0, 0, size.x, size.y)
    };
    Request {
        actor: count(slot),
        points: count(scene.draws[slot].points.len()),
        pixels,
    }
}

impl Probe<'_> {
    fn tiled(
        &self,
        name: &str,
        scene: &Scene,
        points: &[VoxelPoint],
        depth: &Buffer,
        split: bool,
    ) -> Vec<Vec<u8>> {
        let r = &self.pipes.renderer;
        let gpu = &r.gpu;
        let slots: Vec<_> = (0..2).filter(|&i| scene.visible.has(1, i)).collect();
        assert_eq!(slots.len(), if name == "outside" { 1 } else { 2 });
        let chunks = slots.chunks(if split { 1 } else { 2 });
        let draws = |part: &[usize]| {
            part.iter()
                .map(|&i| scene.draws[i].clone())
                .collect::<Vec<_>>()
        };
        let largest = chunks
            .clone()
            .max_by_key(|part| {
                part.iter()
                    .map(|&i| scene.draws[i].points.len())
                    .sum::<usize>()
            })
            .unwrap();
        let scratch = Scratch::new(r, points, &draws(largest), 1);
        let mut pages = Vec::new();
        for part in chunks {
            let subset = draws(part);
            let bounds: Vec<_> = subset
                .iter()
                .map(|d| BoneBounds::new(&points[d.points.clone()]))
                .collect();
            let page = make_scene(&subset, &bounds, SIZE);
            page.replay(self.pipes, &scratch, Selection::All).check(gpu);
            let requests: Vec<_> = part.iter().map(|&slot| request(scene, slot)).collect();
            let store = |ids| {
                self.tiles
                    .store(r, SIZE, &requests, &scratch.records[0], depth, ids)
            };
            if name == "overlap" && pages.len() == 1 {
                // Fail the second page deliberately. Publish neither half
                // until retry succeeds with the same retained first page.
                assert_eq!(store(1).err(), Some(2));
            }
            pages.push(store(count(part.len()) << 18).unwrap());
        }
        // Even the final page must survive complete reuse of these buffers.
        let mut e = gpu.0.create_command_encoder(&default());
        e.clear_buffer(&scratch.centres, 0, None);
        e.clear_buffer(&scratch.records[0], 0, None);
        gpu.1.submit([e.finish()]);
        let bytes = pages
            .iter()
            .map(|p| p.directory.size() + p.winners.size())
            .sum::<u64>();
        eprintln!(
            "pages,{name},{split},{},{bytes},{}",
            pages.len(),
            scratch.records[0].size()
        );
        self.compose(scene, &pages, &scratch.points)
    }

    fn compose(&self, scene: &Scene, pages: &[Saved], points: &Buffer) -> Vec<Vec<u8>> {
        let gpu = &self.pipes.renderer.gpu;
        let [(left, left_row), (right, right_row)] = [0, 1].map(|slot| {
            pages
                .iter()
                .find_map(|p| p.row(slot).map(|row| (p, row)))
                // Culled actors still require valid bindings. The sentinel
                // prevents the shader from reading another actor's directory.
                .unwrap_or((&pages[0], u32::MAX))
        });
        let [left_start, right_start] = [0, 1].map(|slot| {
            let draw = &scene.draws[slot];
            assert_eq!(draw.flags, 0);
            count(draw.points.start)
        });
        let params = uniform(
            gpu,
            &[
                SIZE.x,
                SIZE.y,
                left_row,
                right_row,
                left_start,
                right_start,
                0xff00_0000,
                0,
            ],
        );
        let pixels = u64::from(SIZE.element_product());
        let hits = [0, 1].map(|_| storage(gpu, pixels * 4 * 16));
        let audit = storage(gpu, pixels * 4 * 8 * 2);
        let group = bind(
            gpu,
            &self.gather,
            &[
                (2, points),
                (8, &hits[0]),
                (9, &hits[1]),
                (18, &params),
                (19, &left.directory),
                (20, &left.winners),
                (21, &right.directory),
                (22, &right.winners),
                (23, &audit),
            ],
        );
        let mut e = gpu.0.create_command_encoder(&default());
        dispatch(
            &mut e,
            &self.gather,
            &group,
            SIZE.map(|n| n.div_ceil(8)).extend(1),
        );
        // Keep blending and its floating-point evaluation identical to
        // the dense control. Only the source of the hits differs.
        let mut replay = Replay::default();
        replay.resolve(&self.control.trial, &hits, PAIR_EFFECTS, SIZE);
        replay.run(&mut e, &mut |_| {});
        gpu.1.submit([e.finish()]);
        let mut first = read_buffer(gpu, &audit);
        let second = first.split_off(first.len() / 2);
        vec![first, second, read_buffer(gpu, &replay.outputs[0])]
    }

    fn verify(
        &self,
        app: &mut App,
        name: &str,
        draws: &[Instance; 2],
        points: &[VoxelPoint],
        wall: u32,
    ) {
        let r = &self.pipes.renderer;
        let bounds = draws
            .each_ref()
            .map(|d| BoneBounds::new(&points[d.points.clone()]));
        let scene = make_scene(draws, &bounds, SIZE);
        let opaque = opaque_page(SIZE, name, wall);
        let expected = {
            let scratch = Scratch::new(r, points, draws, 1);
            let (tail, surfaces) = self.control.finish(&scene, points, &scratch, &opaque);
            let all = attach(scene.replay(self.pipes, &scratch, Selection::All), &tail);
            check(app, &r.gpu, name, "all", &all, &scratch, &surfaces)
        };
        if name == "ties" {
            verify_tie(&expected);
        }
        save(name, "control", &expected[2]);
        let depth = r.storage(bytemuck::cast_slice(&opaque));
        for (label, split) in [("joined", false), ("split", true)] {
            let actual = self.tiled(name, &scene, points, &depth, split);
            for (index, (a, b)) in actual.iter().zip(&expected).enumerate() {
                assert_eq!(a.len(), b.len());
                if let Some(byte) = a.iter().zip(b).position(|(x, y)| x != y) {
                    panic!("{name}/{label} output {index} differs at byte {byte}");
                }
            }
            save(name, label, &actual[2]);
            app.update();
        }
    }
}

fn save(name: &str, label: &str, rgba: &[u8]) {
    if let Some(dir) = std::env::var_os("RWR_PAIR_DIR") {
        let root = PathBuf::from(dir).join(label);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(format!("{name}.rgba")), rgba).unwrap();
    }
}

fn verify_tie(expected: &[Vec<u8>]) {
    let pixel = ((SIZE.y / 2) * SIZE.x + SIZE.x / 2) as usize;
    let key = |slot: usize| {
        bytemuck::pod_read_unaligned::<[u32; 2]>(&expected[slot][pixel * 32..pixel * 32 + 8])
    };
    assert_eq!(key(0)[1], 3); // Second point in the main layer.
    assert_eq!(key(1), [key(0)[0], 1]);
    let result = bytemuck::pod_read_unaligned::<Vec4>(&expected[2][pixel * 16..pixel * 16 + 16]);
    assert!(
        result.abs_diff_eq(Vec4::new(0., 0.12, 0.8, 0.92), 1e-6),
        "{result:?}"
    );
}

#[test]
#[ignore = "supervised release Stage 8B.2 tiled composition with vanilla assets"]
fn verify_paged_pair() {
    profile(|app, pipes| {
        let gpu = &pipes.renderer.gpu;
        let probe = Probe {
            pipes,
            control: Verification::new(pipes),
            tiles: Kernels::new(gpu),
            gather: kernel(gpu, SOURCE_PAIR, "gather_tiles", None),
        };
        let (model, clip) = running_cowboy();
        for (name, draws, wall) in pairs(&model, &clip) {
            probe.verify(app, name, &draws, &model.points, wall);
        }
        // Both actors share a depth. The later green point beats red,
        // then blue blends over green from a short second page.
        let points =
            [LinearRgba::RED, LinearRgba::GREEN, LinearRgba::BLUE].map(|color| VoxelPoint {
                position: VoxelPosition::new(0, 28, 0).unwrap(),
                color,
                bone_index: 0,
            });
        probe.verify(
            app,
            "ties",
            &[Instance::new(0..2), Instance::new(2..3)],
            &points,
            0,
        );
    });
}
