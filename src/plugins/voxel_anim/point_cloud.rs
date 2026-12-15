//! Remove interiors in bind space, where all points on a bone share a rigid transform.
use super::components::VoxelPoint;
use bevy::math::IVec3;
use std::borrow::Cow;

/// Same-bone coverage required to omit a point from billboard geometry.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum VoxelHollowing {
    /// Keep all source points.
    #[default]
    Disabled,
    /// Require six occupied faces. Diagonal gaps may be visible up close.
    Faces,
    /// Require all 26 surrounding cells, including edges and corners.
    Neighbours,
}

/// Geometry variant for one pending or prepared character.
#[derive(bevy::prelude::Component, PartialEq)]
pub struct CharacterHollowing(pub VoxelHollowing);

pub(super) fn surface_points(
    points: &[VoxelPoint],
    filter: VoxelHollowing,
) -> Cow<'_, [VoxelPoint]> {
    let minimum = match filter {
        VoxelHollowing::Disabled => return Cow::Borrowed(points),
        VoxelHollowing::Faces => 7,
        VoxelHollowing::Neighbours => 27,
    };
    if points.len() < minimum {
        return Cow::Borrowed(points);
    }

    let mut min = IVec3::MAX;
    let mut max = IVec3::MIN;
    for point in points {
        let position = point.position;
        // Beyond the exact integer range of f32, adjacent grid cells can alias.
        if !position.is_finite()
            || position.abs().max_element() >= 16_777_216.0
            || position != position.trunc()
            || point.bone_index >= u32::BITS
        {
            return Cow::Borrowed(points);
        }
        let cell = position.as_ivec3();
        min = min.min(cell);
        max = max.max(cell);
    }

    // Pad each axis by one empty cell on both sides. Bound temporary memory
    // relative to input size even for very sparse, widely separated points.
    let [width, height, depth] = (max - min + IVec3::splat(3)).to_array().map(|n| n as usize);
    let Some(volume) = width
        .checked_mul(height)
        .and_then(|area| area.checked_mul(depth))
    else {
        return Cow::Borrowed(points);
    };
    if volume > points.len().saturating_mul(64) {
        return Cow::Borrowed(points);
    }
    let plane = width * height;
    let corner = |point: &VoxelPoint| {
        let cell = point.position.as_ivec3() - min;
        cell.x as usize + cell.y as usize * width + cell.z as usize * plane
    };

    // Each cell can hold multiple bones. The unpadded coordinate is the low
    // corner of the point's 3x3x3 neighbourhood in the padded grid.
    let mut occupied = vec![0u32; volume];
    for point in points {
        occupied[corner(point) + 1 + width + plane] |= 1 << point.bone_index;
    }

    let mut surface = Vec::with_capacity(points.len());
    for point in points {
        let start = corner(point);
        let bone = 1 << point.bone_index;
        let exposed = if filter == VoxelHollowing::Faces {
            let centre = start + 1 + width + plane;
            [1, width, plane]
                .into_iter()
                .any(|stride| occupied[centre - stride] & occupied[centre + stride] & bone == 0)
        } else {
            (0..3).any(|z| {
                (0..3).any(|y| {
                    let row = start + z * plane + y * width;
                    occupied[row] & occupied[row + 1] & occupied[row + 2] & bone == 0
                })
            })
        };
        if exposed {
            surface.push(*point);
        }
    }
    Cow::Owned(surface)
}

#[cfg(test)]
mod tests {
    use super::*;
    use VoxelHollowing::Neighbours;
    use bevy::prelude::*;

    fn point(cell: IVec3) -> VoxelPoint {
        VoxelPoint {
            position: cell.as_vec3(),
            color: LinearRgba::WHITE,
            bone_index: 1,
        }
    }

    fn cube(radius: i32) -> Vec<VoxelPoint> {
        let mut points = Vec::new();
        for x in -radius..=radius {
            for y in -radius..=radius {
                for z in -radius..=radius {
                    points.push(point(IVec3::new(x, y, z)));
                }
            }
        }
        points
    }

    #[test]
    fn solid_cube_keeps_one_layer_in_source_order() {
        let mut points = cube(2);
        points[0].color = LinearRgba::BLACK;
        let surface = surface_points(&points, Neighbours);
        assert_eq!(surface.len(), 125 - 27);
        let expected = points
            .iter()
            .filter(|p| p.position.abs().max_element() == 2.);
        for (actual, original) in surface.iter().zip(expected) {
            assert_eq!(actual.position, original.position);
            assert_eq!(actual.bone_index, original.bone_index);
            assert_eq!(actual.color, original.color);
        }
    }

    #[test]
    fn exposed_faces_survive_including_cavities_and_thin_surfaces() {
        let mut points = cube(2);
        points.retain(|p| p.position != Vec3::ZERO);
        assert_eq!(surface_points(&points, Neighbours).len(), points.len());
        points.retain(|p| p.position.abs().max_element() == 2.);
        assert_eq!(surface_points(&points, Neighbours).len(), points.len());
        points.retain(|p| p.position.x == 2.);
        points.push(point(IVec3::splat(-10)));
        assert_eq!(surface_points(&points, Neighbours).len(), points.len());
    }

    #[test]
    fn only_neighbours_on_the_same_bone_provide_cover() {
        let mut solid = cube(1);
        solid[0].bone_index = 2;
        assert_eq!(surface_points(&solid, Neighbours).len(), solid.len());
    }

    #[test]
    #[ignore = "requires installed RWR models"]
    fn measure_catalogue_interiors() {
        use crate::discovery::{discover_vanilla_models, find_rwr_install_path};
        let path = std::env::var_os("RWR_DIR").map(std::path::PathBuf::from);
        let root = find_rwr_install_path(path.as_deref()).unwrap();
        let clouds: Vec<_> = discover_vanilla_models(&root)
            .unwrap()
            .into_iter()
            .map(|path| {
                bevy_rwr_assets::parse_voxel_model(&std::fs::read_to_string(path).unwrap())
                    .unwrap()
                    .points
            })
            .collect();
        let source: usize = clouds.iter().map(Vec::len).sum();
        let start = std::time::Instant::now();
        let surfaces: Vec<_> = clouds
            .iter()
            .map(|points| surface_points(points, Neighbours))
            .collect();
        let elapsed = start.elapsed();
        let kept: usize = surfaces.iter().map(|points| points.len()).sum();
        println!(
            "{} models, {source} source, {kept} kept, {} removed in {elapsed:?}",
            clouds.len(),
            source - kept
        );

        let offsets: Vec<_> = cube(1).iter().map(|p| p.position.as_ivec3()).collect();
        for (points, surface) in clouds.iter().zip(surfaces) {
            let occupied: std::collections::HashSet<_> = points
                .iter()
                .map(|p| (p.bone_index, p.position.as_ivec3()))
                .collect();
            let expected = points.iter().filter(|p| {
                offsets.iter().any(|offset| {
                    !occupied.contains(&(p.bone_index, p.position.as_ivec3() + *offset))
                })
            });
            let key = |p: &VoxelPoint| (p.position, p.bone_index, p.color);
            assert!(surface.iter().map(key).eq(expected.map(key)));
        }
    }

    #[test]
    fn unsupported_positions_preserve_the_entire_cloud() {
        for x in [0.5, f32::NAN, f32::INFINITY, 16_777_216., 1_000_000.] {
            let mut points = cube(1);
            points[0].position.x = x;
            assert!(matches!(
                surface_points(&points, Neighbours),
                Cow::Borrowed(_)
            ));
        }
    }
}
