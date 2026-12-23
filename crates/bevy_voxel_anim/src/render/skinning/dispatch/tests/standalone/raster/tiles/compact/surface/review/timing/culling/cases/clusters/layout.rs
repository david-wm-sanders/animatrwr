//! Static bind-space geometry is keyed by source range. Two instances
//! sharing those points still use different matrices and visibility bits.
use super::*;
use std::{collections::HashMap, ops::Range};

fn morton(p: VoxelPosition) -> u32 {
    let mut key = 0;
    for (axis, value) in p.as_ivec3().to_array().into_iter().enumerate() {
        let n = u32::try_from(value - VoxelPosition::MIN).unwrap();
        for bit in 0..9 {
            key |= ((n >> bit) & 1) << (3 * bit + axis);
        }
    }
    key
}

struct Bound {
    bone: usize,
    centre: Vec3,
    half: Vec3,
}

#[derive(Default)]
pub(super) struct Layout {
    pub spans: Vec<[u32; 2]>,
    pub ids: Vec<u32>,
    boxes: Vec<Bound>,
    models: Vec<Range<usize>>,
}

impl Layout {
    pub fn new(points: &[VoxelPoint], draws: &[Instance], width: usize, spatial: bool) -> Self {
        let mut data = Self::default();
        let mut pages = HashMap::new();
        for draw in draws {
            let range = pages.entry(draw.points.clone()).or_insert_with(|| {
                let first = data.spans.len();
                let source = &points[draw.points.clone()];
                let mut bones: [Vec<usize>; MAX_BONES] = std::array::from_fn(|_| Vec::new());
                for (i, p) in source.iter().enumerate() {
                    bones[p.bone_index as usize].push(i);
                }
                for (bone, mut local) in bones.into_iter().enumerate() {
                    if spatial {
                        local.sort_by_cached_key(|&id| morton(source[id].position));
                    }
                    for chunk in local.chunks(width) {
                        data.spans.push([count(data.ids.len()), count(chunk.len())]);
                        let mut lo = Vec3::INFINITY;
                        let mut hi = Vec3::NEG_INFINITY;
                        for &id in chunk {
                            data.ids.push(count(id));
                            let p = source[id].position.as_vec3();
                            lo = lo.min(p);
                            hi = hi.max(p);
                        }
                        data.boxes.push(Bound {
                            bone,
                            centre: (lo + hi) * 0.5,
                            half: (hi - lo) * 0.5,
                        });
                    }
                }
                first..data.spans.len()
            });
            data.models.push(range.clone());
        }
        data
    }

    pub fn report(&self, name: &str, order: &str, width: usize) {
        let tails = self.spans.iter().filter(|s| s[1] < count(width)).count();
        let bytes = self.ids.len() * 4 + self.spans.len() * (8 + size_of::<Bound>());
        let diagonal: f64 = self
            .boxes
            .iter()
            .map(|b| f64::from(b.half.length()) * 2.)
            .sum();
        let per_model = self
            .models
            .iter()
            .map(|r| {
                self.spans[r.clone()]
                    .iter()
                    .map(|s| 4 * s[1] as usize + 8 + size_of::<Bound>())
                    .sum::<usize>()
            })
            .collect::<Vec<_>>();
        eprintln!(
            "layout,{name},{order},{width},{},{},{tails},{diagonal},{bytes},{},{}",
            self.ids.len(),
            self.spans.len(),
            per_model.iter().min().unwrap(),
            per_model.iter().max().unwrap()
        );
    }
}

fn intersects(b: &Bound, d: &Instance, view: &View, mut planes: u32) -> bool {
    if planes == 0 {
        return true;
    }
    let m = d.world * d.pose[b.bone];
    let centre = m * b.centre.extend(1.);
    let axes = Mat3::from_mat4(m).transpose();
    let shift = *view.camera.view.forward() * 2.5;
    let radius = coarse::padding(d);
    while planes != 0 {
        let plane = view.raster_planes[planes.trailing_zeros() as usize];
        planes &= planes - 1;
        let normal = plane.truncate();
        let reach = (axes * normal).abs().dot(b.half) + radius + normal.dot(shift).max(0.);
        if plane.dot(centre) + reach < -0.001 {
            return false;
        }
    }
    true
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Method {
    All,
    Mask,
    List,
}

// Row zero skins the union. Subsequent rows project only that view.
// The same flat job number addresses the optional packed visibility bit.
#[derive(Default)]
pub(super) struct Work {
    pub jobs: Vec<[u32; 2]>,
    pub mask: Vec<u32>,
    pub ranges: Vec<[u32; 2]>,
    pub skin: u32,
    pub active: [usize; 2],
    pub points: [usize; 2],
}

impl Work {
    fn append(
        &mut self,
        slot: usize,
        cluster: usize,
        n: u32,
        keep: bool,
        method: Method,
        row: usize,
    ) {
        if keep {
            self.active[row] += 1;
            self.points[row] += n as usize;
        } else if method == Method::List {
            return;
        }
        if method == Method::Mask {
            let i = self.jobs.len();
            if i.is_multiple_of(32) {
                self.mask.push(0);
            }
            if keep {
                self.mask[i / 32] |= 1 << (i % 32);
            }
        }
        self.jobs.push([count(cluster), count(slot)]);
    }

    pub fn new(scene: &Scene, data: &Layout, method: Method, limit: usize) -> Option<Self> {
        let mut work = Self::default();
        // Reserve a separate bit for every instance even if geometry is shared.
        let total: usize = data.models.iter().map(Range::len).sum();
        let mut rows = vec![vec![false; total]; scene.views.len() + 1];
        let (union, by_view) = rows.split_first_mut().unwrap();
        for (v, view) in scene.views.iter().enumerate() {
            let mut base = 0;
            for (slot, range) in data.models.iter().enumerate() {
                if scene.visible.has(v + 1, slot) {
                    let actor = &scene.actors[slot];
                    let planes = if method == Method::All || actor.bounds.is_none() {
                        0
                    } else {
                        bones::remaining(actor, view)
                    };
                    for (j, k) in range.clone().enumerate() {
                        let keep = intersects(&data.boxes[k], &scene.draws[slot], view, planes);
                        by_view[v][base + j] = keep;
                        union[base + j] |= keep;
                    }
                }
                base += range.len();
            }
        }
        for (row, bits) in rows.iter().enumerate() {
            let mut base = 0;
            for (slot, range) in data.models.iter().enumerate() {
                let start = work.jobs.len();
                if scene.visible.has(row, slot) {
                    for (j, k) in range.clone().enumerate() {
                        work.append(
                            slot,
                            k,
                            data.spans[k][1],
                            bits[base + j],
                            method,
                            usize::from(row > 0),
                        );
                    }
                }
                base += range.len();
                let n = work.jobs.len() - start;
                if n > limit {
                    return None;
                }
                if row > 0 {
                    work.ranges.push([count(start), count(n)]);
                }
            }
            if row == 0 {
                if work.jobs.len() > limit {
                    return None;
                }
                work.skin = count(work.jobs.len());
            }
        }
        Some(work)
    }
}
