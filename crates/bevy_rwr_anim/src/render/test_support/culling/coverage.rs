//! Per-actor masks distinguish self-overlap from intersections across actors.
use bevy::prelude::UVec2;

pub const SUB: u32 = 256;
// Keep an independent mask per actor until both union and multi-actor
// overlap have been counted. A point behind its own actor counts once.
pub struct Coverage {
    words: usize,
    planes: usize,
    current: Vec<u64>,
    seen: Vec<u64>,
    multiple: Vec<u64>,
}

impl Coverage {
    pub fn new(size: UVec2) -> Self {
        let words = size.x.div_ceil(64) as usize;
        let planes = words * size.y as usize;
        Self {
            words,
            planes,
            current: vec![0; 4 * planes],
            seen: vec![0; 4 * planes],
            multiple: vec![0; 4 * planes],
        }
    }

    // Outer squares contain their mains. A half-open span below 64 px
    // wide touches at most two adjacent words per sample row.
    pub fn square(&mut self, lo: UVec2, hi: UVec2) {
        for (lane, (x, y)) in [(96, 32), (224, 96), (32, 160), (160, 224)]
            .into_iter()
            .enumerate()
        {
            let pixel = |p: UVec2| (p + UVec2::new(255 - x, 255 - y)) / SUB;
            let first = pixel(lo);
            let end = pixel(hi);
            if first.x == end.x {
                continue;
            }
            let bits = (1u64 << (end.x - first.x)) - 1;
            let shift = first.x % 64;
            for row in first.y..end.y {
                let word = lane * self.planes + row as usize * self.words + first.x as usize / 64;
                self.current[word] |= bits << shift;
                if shift + end.x - first.x > 64 {
                    self.current[word + 1] |= bits >> (64 - shift);
                }
            }
        }
    }

    pub fn finish_actor(&mut self, rect: bevy::math::URect) {
        for lane in 0..4 {
            for row in rect.min.y..rect.max.y {
                let base = lane * self.planes + row as usize * self.words;
                for word in rect.min.x / 64..rect.max.x.div_ceil(64) {
                    let i = base + word as usize;
                    self.multiple[i] |= self.seen[i] & self.current[i];
                    self.seen[i] |= self.current[i];
                    self.current[i] = 0;
                }
            }
        }
    }

    pub fn totals(&self) -> [u32; 2] {
        [&self.seen, &self.multiple].map(|mask| mask.iter().map(|bits| bits.count_ones()).sum())
    }
}
