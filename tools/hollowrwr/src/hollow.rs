use rwr_data::Model;
use std::collections::HashSet;

/// Both keep masks address the original voxel table, including skipped records.
pub struct Analysis {
    pub eligible: usize,
    pub conflicting: usize,
    pub non_opaque: usize,
    pub faces: Vec<bool>,
    pub neighbours: Vec<bool>,
}

// Widen before adding offsets so both i32 coordinate limits have a valid halo.
#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct Cell {
    stick: u32,
    xyz: [i64; 3],
}

impl Cell {
    fn covered(self, occupied: &HashSet<Self>, [dx, dy, dz]: [i64; 3]) -> bool {
        let [x, y, z] = self.xyz;
        occupied.contains(&Self {
            stick: self.stick,
            xyz: [x + dx, y + dy, z + dz],
        })
    }
}

const FACES: [[i64; 3]; 6] = [
    [-1, 0, 0],
    [1, 0, 0],
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
];

pub fn analyse(model: &Model) -> Analysis {
    // Repeating the same stick is harmless. A different stick makes both the
    // removal and the use of this voxel as cover uncertain.
    let count = model.voxels.len();
    let mut conflicts = vec![false; count];
    for group in &model.groups {
        for binding in &group.voxel_refs {
            if model.first_bindings[binding.index] != Some(group.constraint_index) {
                conflicts[binding.index] = true;
            }
        }
    }

    let mut analysis = Analysis {
        eligible: 0,
        conflicting: conflicts.iter().filter(|&&conflict| conflict).count(),
        non_opaque: 0,
        faces: vec![true; count],
        neighbours: vec![true; count],
    };
    let mut candidates = Vec::with_capacity(count);
    let mut occupied = HashSet::with_capacity(count);
    for (index, voxel) in model.voxels.iter().enumerate() {
        let Some(stick) = model.first_bindings[index] else {
            continue;
        };
        if conflicts[index] {
            continue;
        }
        // Even the closest representable alpha below one is not opaque.
        if voxel.a.to_bits() != 1.0_f32.to_bits() {
            analysis.non_opaque += 1;
            continue;
        }
        let cell = Cell {
            stick,
            xyz: [voxel.x, voxel.y, voxel.z].map(i64::from),
        };
        occupied.insert(cell);
        candidates.push((index, cell));
    }

    // Always test against the original occupancy, even for adjacent interiors.
    analysis.eligible = candidates.len();
    for (index, cell) in candidates {
        if !FACES.iter().all(|&offset| cell.covered(&occupied, offset)) {
            continue;
        }
        analysis.faces[index] = false;
        analysis.neighbours[index] = !edges_and_corners_covered(cell, &occupied);
    }
    analysis
}

fn edges_and_corners_covered(cell: Cell, occupied: &HashSet<Cell>) -> bool {
    for dx in -1_i64..=1 {
        for dy in -1_i64..=1 {
            for dz in -1_i64..=1 {
                if dx.abs() + dy.abs() + dz.abs() >= 2 && !cell.covered(occupied, [dx, dy, dz]) {
                    return false;
                }
            }
        }
    }
    true
}

#[cfg(test)]
mod tests;
