//! Independent CPU checks for linked and depth-peeled MSAA samples.
use super::super::{
    overlap::SIZE,
    transparency::{Hit, Source},
};
use bevy::prelude::*;

pub const X: u32 = 96;
pub const Y: u32 = 124;
pub const WIDTH: u32 = 64;
pub const HEIGHT: u32 = 8;
pub const LANES: usize = (WIDTH * HEIGHT * 4) as usize;
pub const LIMIT: usize = 8;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Pane {
    pub corners: [[f32; 4]; 4],
    pub colour: [f32; 4],
}

impl Pane {
    // The projected depth of a planar rectangle is affine in screen x.
    // Restrict the analytical tilted wall to the original probe region.
    pub fn new(bounds: Rect, depths: [f32; 2], colour: Vec4) -> Self {
        let corners = [
            bounds.min,
            Vec2::new(bounds.max.x, bounds.min.y),
            Vec2::new(bounds.min.x, bounds.max.y),
            bounds.max,
        ];
        let corners = std::array::from_fn(|i| {
            let xy =
                (corners[i] / UVec2::splat(SIZE).as_vec2() * 2. - Vec2::ONE) * Vec2::new(1., -1.);
            [xy.x, xy.y, depths[i % 2], 1.]
        });
        Self {
            corners,
            colour: colour.to_array(),
        }
    }

    pub fn full(depths: [f32; 2], rgb: Vec3) -> Self {
        let origin = UVec2::new(X, Y).as_vec2();
        Self::new(
            Rect::from_corners(origin, origin + UVec2::new(WIDTH, HEIGHT).as_vec2()),
            depths,
            rgb.extend(0.5),
        )
    }

    pub fn hit(self, draw: u32, xy: Vec2, opaque: f32) -> Option<Hit> {
        let screen =
            |p: [f32; 4]| (Vec2::new(p[0], -p[1]) + Vec2::ONE) * UVec2::splat(SIZE).as_vec2() * 0.5;
        let uv =
            (xy - screen(self.corners[0])) / (screen(self.corners[3]) - screen(self.corners[0]));
        let colour = Vec4::from_array(self.colour);
        if uv.min_element() < 0. || uv.max_element() >= 1. || colour.w == 0. {
            return None;
        }
        // Keep equal-depth panes exactly constant, including on primitive seams.
        let depth = self.corners[0][2] + (self.corners[1][2] - self.corners[0][2]) * uv.x;
        // The upper-left triangle excludes its bottom-right diagonal.
        let source = Source::Mesh(draw, u32::from(uv.x + uv.y >= 1.));
        (depth >= opaque).then(|| Hit::new(source, depth, colour.truncate(), colour.w))
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Node {
    pub rgba: [f32; 4],
    pub depth: f32,
    pub key: u32,
    pub next: u32,
    pub pad: u32,
}

impl Node {
    pub fn hit(self) -> Hit {
        let id = self.key.checked_sub(1).unwrap();
        Hit {
            source: Source::Mesh(id / 2, id % 2),
            depth: self.depth,
            rgba: Vec4::from_array(self.rgba),
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Reject {
    Pool,
    Link,
    Truncated,
    ExtraPeel,
}

pub type Stacks = Vec<Vec<Hit>>;

pub fn decode(heads: &[u32], nodes: &[Node]) -> Result<Stacks, Reject> {
    let (&count, heads) = heads.split_first().unwrap();
    if count as usize > nodes.len() {
        return Err(Reject::Pool);
    }
    let mut seen = vec![false; count as usize];
    let mut stacks = Vec::with_capacity(heads.len());
    for &head in heads {
        let mut link = head;
        let mut stack = Vec::new();
        while link != 0 {
            let index = (link - 1) as usize;
            if index >= seen.len() || std::mem::replace(&mut seen[index], true) {
                return Err(Reject::Link);
            }
            if stack.len() == LIMIT {
                return Err(Reject::Truncated);
            }
            let node = nodes[index];
            stack.push(node.hit());
            link = node.next;
        }
        stacks.push(stack);
    }
    if seen.contains(&false) {
        return Err(Reject::Link);
    }
    Ok(stacks)
}

pub fn unfold(layers: &[Vec<Node>]) -> Result<Stacks, Reject> {
    let (extra, layers) = layers.split_last().unwrap();
    if extra.iter().any(|n| n.key != 0) {
        return Err(Reject::ExtraPeel);
    }
    let mut stacks = vec![Vec::new(); LANES];
    for layer in layers {
        for (stack, node) in stacks.iter_mut().zip(layer) {
            if node.key != 0 {
                assert!(
                    stack
                        .last()
                        .is_none_or(|last: &Hit| last.depth > node.depth)
                );
                stack.push(node.hit());
            }
        }
    }
    Ok(stacks)
}

#[test]
pub fn reject_corrupt_or_incomplete_capture() {
    let one = Node {
        key: 1,
        ..default()
    };
    assert_eq!(decode(&[1, 2], &[one]).unwrap_err(), Reject::Link);
    assert_eq!(decode(&[1, 1, 1], &[one]).unwrap_err(), Reject::Link);
    assert_eq!(decode(&[1, 0], &[one]).unwrap_err(), Reject::Link);
    assert_eq!(
        decode(&[1, 1], &[Node { next: 1, ..one }]).unwrap_err(),
        Reject::Link
    );
    assert_eq!(decode(&[2, 1], &[one]).unwrap_err(), Reject::Pool);
}

#[test]
fn linked_and_peeled_samples_agree_at_the_depth_limit() {
    let nodes = std::array::from_fn::<_, LIMIT, _>(|i| Node {
        key: u32::try_from(i + 1).unwrap(),
        depth: 1.0 / f32::from(u16::try_from(i + 1).unwrap()),
        next: if i + 1 == LIMIT {
            0
        } else {
            u32::try_from(i + 2).unwrap()
        },
        ..default()
    });
    let mut heads = vec![0; LANES + 1];
    heads[0] = u32::try_from(LIMIT).unwrap();
    heads[1] = 1;
    let mut layers = vec![vec![Node::default(); LANES]; LIMIT + 1];
    for (layer, node) in layers.iter_mut().zip(nodes) {
        layer[0] = node;
    }
    let linked = decode(&heads, &nodes).unwrap();
    let peeled = unfold(&layers).unwrap();
    assert_eq!(linked[0].len(), LIMIT);
    let values = |hit: &Hit| (hit.source, hit.depth, hit.rgba);
    for (left, right) in linked.iter().zip(&peeled) {
        assert!(left.iter().map(values).eq(right.iter().map(values)));
    }
    layers[LIMIT][0] = nodes[0];
    assert_eq!(unfold(&layers).unwrap_err(), Reject::ExtraPeel);
    let mut overflow = nodes.to_vec();
    overflow[LIMIT - 1].next = heads[0] + 1;
    overflow.push(Node::default());
    heads[0] += 1;
    assert_eq!(decode(&heads, &overflow).unwrap_err(), Reject::Truncated);
}
