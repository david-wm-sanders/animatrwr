//! Independent checks outside the clock. A discarded rank must have
//! zero surviving samples. Every retained rank keeps its exact projected
//! record, so removing a draw cannot change a tie or expose its interior.
use super::*;

type Record = [u32; 6];
type Samples = [u32; 4];

fn hidden(test: [u32; 6], size: UVec2, depth: &[Samples], hierarchy: bool) -> bool {
    let [x, y, r, b, nearest, _] = test;
    if r <= x || b <= y {
        return false;
    }
    let edge = if hierarchy && (r - x).max(b - y) > 64 {
        32
    } else {
        8
    };
    // Scan the original samples over the union of all touched cells.
    let right = (r.div_ceil(edge) * edge).min(size.x);
    let bottom = (b.div_ceil(edge) * edge).min(size.y);
    (y / edge * edge..bottom).all(|row| {
        (x / edge * edge..right).all(|col| {
            depth[(row * size.x + col) as usize]
                .iter()
                .all(|&d| nearest < d)
        })
    })
}

#[test]
fn retain_holes_and_equal_depth_at_partial_cell_boundaries() {
    let size = UVec2::new(131, 67);
    let mut depth = vec![[123; 4]; 131 * 67];
    let mut q = [13, 7, 130, 65, 122, 0];
    for coarse in [true, false] {
        assert!(hidden(q, size, &depth, coarse));
        depth[131 * 66 + 130][3] = 0;
        assert!(!hidden(q, size, &depth, coarse));
        depth[131 * 66 + 130][3] = 123;
    }
    q[4] = 123;
    assert!(!hidden(q, size, &depth, true));
    assert!(!hidden([0; 6], size, &depth, false));
}

struct Reference {
    records: Vec<Record>,
    counts: Vec<u32>,
    visible: Vec<u32>,
}

// The grid needs one owner at a time. Touch only occupied sample slots
// between draws. The small ghost case also retains its centre sample.
impl Reference {
    fn new(name: &str, v: usize, trial: &Trial, depth: &[Samples]) -> Self {
        let gpu = &trial.pipes.renderer.gpu;
        let records = read::<Record>(gpu, &trial.scratch.records[v]);
        let mut counts = vec![0; records.len()];
        let mut visible = counts.clone();
        let size = trial.scene.views[v].camera.size;
        let centre = ((size.y / 2) * size.x + size.x / 2) as usize * 4;
        let mut surface = vec![[0u32; 2]; depth.len() * 4];
        let mut touched = Vec::new();
        let mut contributing = vec![false; records.len()];
        let mut winners = [0usize; 2];
        let mut samples = [0usize; 2];
        let mut ghosts = Vec::new();
        let mut offset = 0;
        for draw in trial.scene.draws {
            let n = draw.points.len();
            for i in offset..offset + 2 * n {
                let [x0, y0, x1, y1, z, _] = records[i];
                for y in y0 / 256..y1.div_ceil(256) {
                    for x in x0 / 256..x1.div_ceil(256) {
                        let pixel = (y * size.x + x) as usize;
                        for (lane, (dx, dy)) in [(96, 32), (224, 96), (32, 160), (160, 224)]
                            .into_iter()
                            .enumerate()
                        {
                            if !(x0..x1).contains(&(x * 256 + dx))
                                || !(y0..y1).contains(&(y * 256 + dy))
                            {
                                continue;
                            }
                            counts[i] += 1;
                            if z < depth[pixel][lane] {
                                continue;
                            }
                            visible[i] += 1;
                            let s = pixel * 4 + lane;
                            if surface[s][1] == 0 {
                                touched.push(s);
                            }
                            surface[s] = surface[s].max([z, count(i + 1)]);
                        }
                    }
                }
            }
            if name == "ghosts" {
                let [z, id] = surface[centre];
                assert_ne!(id, 0);
                ghosts.push((z, records[id as usize - 1][5]));
            }
            for s in touched.drain(..) {
                let id = surface[s][1] as usize - 1;
                let layer = usize::from(id >= offset + n);
                samples[layer] += 1;
                if !contributing[id] {
                    contributing[id] = true;
                    winners[layer] += 1;
                }
                surface[s] = [0; 2];
            }
            offset += 2 * n;
        }
        if name == "ghosts" {
            check_ghosts(&ghosts);
        }
        let total = |a: &[u32]| a.iter().copied().map(u64::from).sum::<u64>();
        eprintln!(
            "hits,{name},{v},{},{},{},{},{},{}",
            total(&counts),
            total(&visible),
            winners[0],
            winners[1],
            samples[0],
            samples[1]
        );
        match name {
            "gap" => assert_eq!(total(&visible), 2),
            "door" => {
                assert_eq!(samples[0], 0);
                assert!(samples[1] > 0 && total(&visible) < total(&counts));
            }
            "tie" => assert!(samples[0] > 0),
            "full-wall" | "partial-wall" | "solid" | "closed" => assert_eq!(total(&visible), 0),
            "reveal" => assert_eq!(total(&visible) > 0, v == 1),
            _ => {}
        }
        Self {
            records,
            counts,
            visible,
        }
    }

    fn verify(&self, trial: &Trial, page: &Page, v: usize, path: Path, mask: &Masks) {
        let gpu = &trial.pipes.renderer.gpu;
        let expected = if path == Path::Frustum {
            &self.counts
        } else {
            &self.visible
        };
        let got = words(gpu, &page.counts);
        let actual = read::<Record>(gpu, &trial.scratch.records[v]);
        assert_eq!(actual.len(), self.records.len());
        assert_eq!(got.len(), expected.len());
        let mut start = 0;
        for (slot, d) in trial.scene.draws.iter().enumerate() {
            let keep = mask.has(v + 1, slot);
            for j in start..start + 2 * d.points.len() {
                assert_eq!(got[j], expected[j], "view {v} rank {j}");
                assert_eq!(
                    actual[j],
                    if keep { self.records[j] } else { [0; 6] },
                    "view {v} rank {j}"
                );
            }
            start += 2 * d.points.len();
        }
    }
}

// Resolve independently before applying opacity. A red surface with a
// green interior crosses a blue one. Zero opacity only reveals blue.
fn check_ghosts(hits: &[(u32, u32)]) {
    let &[(front, red), (back, blue)] = hits else {
        panic!("two owners expected")
    };
    assert!(front > back);
    assert_eq!(red & 0x00ff_ffff, 255);
    assert_eq!(blue & 0x00ff_ffff, 255 << 16);
    let rgba = |color: u32, opacity: f32| {
        Vec4::from_array(color.to_le_bytes().map(|b| f32::from(b) / 255.)) * opacity
    };
    let over = |a: f32| rgba(red, a) + rgba(blue, 0.5) * (1. - a);
    assert_eq!(over(0.5), Vec4::new(0.5, 0., 0.25, 0.75));
    assert_eq!(over(0.), Vec4::new(0., 0., 0.5, 0.5));
}

impl Trial<'_> {
    fn expected(&self, depth: &[Vec<Samples>], path: Path) -> Masks {
        let scene = &self.scene;
        let mut mask = Masks::empty(scene.views.len(), scene.draws.len());
        for (v, data) in depth.iter().enumerate() {
            for q in queries(scene, v) {
                if !path.early()
                    || !hidden(q, scene.views[v].camera.size, data, path == Path::Hierarchy)
                {
                    mask.retain(v, q[5] as usize);
                }
            }
        }
        mask
    }

    pub(super) fn run(&self, app: &mut App, name: &str, depth: &[Vec<Samples>], timed: bool) {
        let gpu = &self.pipes.renderer.gpu;
        let s = &self.scene;
        let data = &self.scratch;
        let control = s.replay(self.pipes, data, Selection::All);
        control.check(gpu);
        let centres = read::<Vec4>(gpu, &data.centres);
        let refs: Vec<_> = depth
            .iter()
            .enumerate()
            .map(|(v, z)| Reference::new(name, v, self, z))
            .collect();
        let pages: Vec<_> = depth
            .iter()
            .enumerate()
            .map(|(v, z)| Page::new(&self.pipes.renderer, s, data, v, z))
            .collect();
        let build = if timed {
            nanos(&|| {
                for v in 0..s.views.len() {
                    std::hint::black_box(queries(s, v));
                }
            })
        } else {
            0
        };
        let mut runs = Vec::new();
        for (label, path) in [
            ("frustum", Path::Frustum),
            ("post", Path::Samples),
            ("fine", Path::Fine),
            ("hier", Path::Hierarchy),
            ("copy", Path::CopyFine),
        ] {
            let expected = self.expected(depth, path);
            let replay = self.replay(&pages, path);
            let mut e = gpu.0.create_command_encoder(&default());
            e.clear_buffer(&data.centres, 0, None);
            gpu.1.submit([e.finish()]);
            replay.check(gpu);
            if path.early() {
                assert_eq!(words(gpu, &data.masks), expected.bits, "{name} {label}");
            }
            let got = read::<Vec4>(gpu, &data.centres);
            for (i, d) in s.draws.iter().enumerate() {
                let start = data.starts[i] as usize;
                for j in start..start + d.points.len() {
                    assert_eq!(
                        got[j],
                        if expected.has(0, i) {
                            centres[j]
                        } else {
                            Vec4::ZERO
                        }
                    );
                }
            }
            let (actors, skin) = s.count_with(&expected, 0);
            for (v, page) in pages.iter().enumerate() {
                refs[v].verify(self, page, v, path, &expected);
                let (draws, points) = s.count_with(&expected, v + 1);
                eprintln!("depth_work,{name},{label},{v},{actors},{skin},{draws},{points},{build}");
            }
            app.update();
            runs.push(replay);
        }
        if timed {
            let case = |i| std::slice::from_ref(&runs[i]);
            measure(
                app,
                gpu,
                name,
                &[
                    ("post", case(1)),
                    ("repeat", case(1)),
                    ("frustum", case(0)),
                    ("fine", case(2)),
                    ("hier", case(3)),
                    ("copy", case(4)),
                ],
            );
        }
    }
}
