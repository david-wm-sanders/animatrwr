//! Decode relative jump seeds and predict the tiles reached by each owner.
use bevy::prelude::*;

pub const STEPS: [u32; 6] = [0, 16, 8, 4, 2, 1];
pub const TILE_EDGE: u32 = 8;
const REACH: u32 = 16 + 8 + 4 + 2 + 1;
const HALO: u32 = REACH.div_ceil(TILE_EDGE);
const BIAS: u32 = 31;
pub const EMPTY: u32 = u32::MAX;

pub fn fits(steps: &[u32]) -> bool {
    steps
        .iter()
        .try_fold(BIAS, |left, step| left.checked_sub(*step))
        .is_some()
}

// Reconstruct an absolute point independently of the shader's packed add.
// The comparison fixtures fit the original 24-bit pixel and 8-bit owner.
pub fn decode(word: u32, at: UVec2, size: UVec2) -> u32 {
    if word == EMPTY {
        return EMPTY;
    }
    let packed = UVec2::new(word & 63, (word >> 6) & 63);
    assert!(packed.max_element() <= 2 * BIAS);
    assert!((at + packed).min_element() >= BIAS);
    let q = at + packed - UVec2::splat(BIAS);
    assert!(q.cmplt(size).all());
    let owner = word >> 12;
    assert!(owner < 32);
    (owner << 24) | (q.y * size.x + q.x)
}

pub fn expanded(size: UVec2, layers: &[Vec<[u32; 3]>]) -> Vec<u32> {
    let stride = size.x as usize;
    let w = stride.div_ceil(TILE_EDGE as usize);
    let h = (size.y as usize).div_ceil(TILE_EDGE as usize);
    let mut masks = vec![0; w * h];
    let pad = HALO as usize;
    for (owner, layer) in layers.iter().enumerate() {
        let mut marked = vec![false; w * h];
        for (i, hit) in layer.iter().enumerate() {
            if hit[0] == 0 {
                continue;
            }
            let x = i / 4 % stride / TILE_EDGE as usize;
            let y = i / 4 / stride / TILE_EDGE as usize;
            if std::mem::replace(&mut marked[y * w + x], true) {
                continue;
            }
            for row in y.saturating_sub(pad)..=(y + pad).min(h - 1) {
                for col in x.saturating_sub(pad)..=(x + pad).min(w - 1) {
                    masks[row * w + col] |= 1 << owner;
                }
            }
        }
    }
    masks
}

#[test]
fn relative_chain_has_a_checked_reach() {
    assert!(fits(&STEPS));
    assert!(fits(&[0, 31]));
    assert!(!fits(&[0, 32]));
    assert!(!fits(&[0, 16, 8, 4, 2, 1, 1]));
    assert!(!fits(&[1, u32::MAX]));
}

#[test]
fn biased_offsets_preserve_raster_order_and_empty() {
    let size = UVec2::splat(63);
    let centre = UVec2::splat(BIAS);
    assert_eq!(decode(EMPTY, centre, size), EMPTY);
    assert_eq!(decode(0, centre, size), 0);
    for y in 0..63 {
        for x in 0..63 {
            let seed = (7 << 12) | (y << 6) | x;
            assert_eq!(decode(seed, centre, size), (7 << 24) | (y * 63 + x));
            assert!((0xffff_f000 | seed) < EMPTY);
        }
    }
}

#[test]
fn classifier_covers_last_jump_and_partial_tiles() {
    assert_eq!(REACH, STEPS.iter().sum::<u32>());
    let mut layers = vec![vec![[0; 3]; 41 * 4]; 3];
    layers[0][7 * 4 + 3][0] = 1;
    layers[1][40 * 4][0] = 1;
    layers[2][40 * 4 + 1][0] = 1;
    assert_eq!(expanded(UVec2::new(41, 1), &layers), [1, 7, 7, 7, 7, 6]);
}
