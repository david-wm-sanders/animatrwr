//! Flatten participating meshes in stable entity and triangle order. Only the
//! projected bounds are conservative. Hardware clips the original triangles.
use super::MsaaOitError as Error;
use bevy::{
    mesh::VertexAttributeValues,
    prelude::*,
    render::render_resource::{Face, PrimitiveTopology},
};
use std::collections::BTreeMap;

pub(crate) const SIDE: u32 = 16;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Triangle {
    clip: [[f32; 4]; 3],
    colour: [f32; 4],
    cull: [f32; 4],
}

pub(crate) fn triangles(
    mesh: &Mesh,
    m: &StandardMaterial,
    transform: &GlobalTransform,
) -> Option<Vec<Triangle>> {
    if !m.unlit
        || m.alpha_mode != AlphaMode::Blend
        || m.specular_transmission != 0.
        || m.diffuse_transmission != 0.
        || m.depth_bias != 0.
        || m.base_color_texture.is_some()
        || m.emissive_texture.is_some()
        || m.normal_map_texture.is_some()
        || m.metallic_roughness_texture.is_some()
        || m.occlusion_texture.is_some()
        || m.depth_map.is_some()
        || mesh.primitive_topology() != PrimitiveTopology::TriangleList
        || mesh.contains_attribute(Mesh::ATTRIBUTE_COLOR)
        || mesh.contains_attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
        || mesh.contains_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
        || mesh.has_morph_targets()
    {
        return None;
    }
    let VertexAttributeValues::Float32x3(positions) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)?
    else {
        return None;
    };
    let indices = mesh.indices().map_or_else(
        || (0..positions.len()).collect::<Vec<_>>(),
        |i| i.iter().collect(),
    );
    let (faces, rest) = indices.as_chunks::<3>();
    if !rest.is_empty() || faces.is_empty() {
        return None;
    }
    let cull = match m.cull_mode {
        Some(Face::Back) => -1.,
        Some(Face::Front) => 1.,
        None => 0.,
    };
    let colour = m.base_color.to_linear().to_f32_array();
    if !Vec4::from(colour).is_finite() {
        return None;
    }
    let vertex = |i| {
        Some(
            transform
                .transform_point(Vec3::from(*positions.get(i)?))
                .extend(1.)
                .to_array(),
        )
    };
    faces
        .iter()
        .map(|&[a, b, c]| {
            Some(Triangle {
                clip: [vertex(a)?, vertex(b)?, vertex(c)?],
                colour,
                cull: [cull, 0., 0., 0.],
            })
        })
        .collect()
}

// One bit per physical tile. A missing mask means capture every tile.
// Conservative mesh rectangles are already clipped to this view by project().
#[derive(Default)]
pub(crate) struct CaptureMask(Option<Vec<u64>>);

impl CaptureMask {
    pub fn from_mesh(grid: UVec2, mesh: &[URect]) -> Self {
        let Some(tiles) = grid.x.checked_mul(grid.y) else {
            return Self::default();
        };
        let mut words = vec![0u64; tiles.div_ceil(64) as usize];
        for rect in mesh {
            if !rect.max.cmple(grid).all() {
                return Self::default();
            }
            for y in rect.min.y..rect.max.y {
                let row = y * grid.x;
                let mut start = row + rect.min.x;
                let end = row + rect.max.x;
                while start < end {
                    let bit = start % 64;
                    let len = (end - start).min(64 - bit);
                    words[(start / 64) as usize] |= (u64::MAX >> (64 - len)) << bit;
                    start += len;
                }
            }
        }
        Self(Some(words))
    }

    pub fn includes(&self, tile: u32) -> bool {
        self.0
            .as_ref()
            .is_none_or(|words| words[(tile / 64) as usize] & (1u64 << (tile % 64)) != 0)
    }
}

#[derive(Default)]
pub(crate) struct Bins {
    pub capture_mask: CaptureMask,
    pub triangles: Vec<Triangle>,
    pub deferred: bool,
    pub tiles: BTreeMap<(u32, u32), Vec<u32>>,
}

impl Bins {
    // Test before the cloud reservation is appended to the mesh spans.
    pub fn has_visible_mesh(&self, spans: Option<&[URect]>) -> bool {
        if self.deferred {
            spans.is_some_and(|rects| rects.iter().any(|r| r.width() > 0 && r.height() > 0))
        } else {
            !self.tiles.is_empty()
        }
    }

    pub fn include(&mut self, bounds: URect, size: UVec2) -> URect {
        let first = bounds.min.min(size) / SIDE;
        let end = bounds.max.min(size).map(|v| v.div_ceil(SIDE));
        let cloud = URect {
            min: first,
            max: end,
        };
        if !self.deferred {
            self.insert(cloud, None);
        }
        cloud
    }

    fn insert(&mut self, rect: URect, triangle: Option<u32>) {
        for y in rect.min.y..rect.max.y {
            for x in rect.min.x..rect.max.x {
                let list = self.tiles.entry((y * SIDE, x * SIDE)).or_default();
                if let Some(key) = triangle {
                    list.push(key);
                }
            }
        }
    }

    // The last span is the cloud. Empty rectangles still consume a mesh rank.
    pub fn populate(&mut self, spans: &[URect]) -> Result<usize, Error> {
        let (cloud, mesh) = spans.split_last().ok_or(Error::Capacity)?;
        for (rank, &rect) in mesh.iter().enumerate() {
            self.insert(
                rect,
                Some(u32::try_from(rank).map_err(|_| Error::Capacity)?),
            );
        }
        let occupied = self.tiles.len();
        self.insert(*cloud, None);
        self.deferred = false;
        Ok(occupied)
    }

    pub fn project(
        &mut self,
        source: &[Triangle],
        matrix: Mat4,
        size: UVec2,
        mut spans: Option<&mut Vec<URect>>,
    ) -> Result<(), Error> {
        for &triangle in source {
            let clip = triangle.clip.map(|p| matrix * Vec4::from(p));
            if !clip.iter().all(|p| p.is_finite()) {
                return Err(Error::InvalidProjection);
            }
            let mut min = size.as_vec2();
            let mut max = Vec2::ZERO;
            for p in clip {
                if p.w <= 0. {
                    min = Vec2::ZERO;
                    max = size.as_vec2();
                    break;
                }
                let screen = (p.xy() / p.w * Vec2::new(1., -1.) + Vec2::ONE) * 0.5 * size.as_vec2();
                min = min.min(screen);
                max = max.max(screen);
            }
            let first = min.max(Vec2::ZERO).floor().as_uvec2() / SIDE;
            let end = max
                .min(size.as_vec2())
                .ceil()
                .as_uvec2()
                .map(|x| x.div_ceil(SIDE));
            let rect = URect {
                min: first.min(end),
                max: end,
            };
            if let Some(rects) = &mut spans {
                rects.push(rect);
            }
            let key = u32::try_from(self.triangles.len()).map_err(|_| Error::Capacity)?;
            self.triangles.push(Triangle {
                clip: clip.map(Into::into),
                ..triangle
            });
            if !self.deferred {
                self.insert(rect, Some(key));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bins_keep_order_across_partial_edge_tiles() {
        let triangle = Triangle {
            clip: [[-1., 1., 0., 1.], [1., 1., 0., 1.], [1., -1., 0., 1.]],
            colour: [1.; 4],
            cull: [0.; 4],
        };
        let mut bins = Bins::default();
        bins.project(&[triangle; 2], Mat4::IDENTITY, UVec2::new(17, 33), None)
            .unwrap();
        assert_eq!(bins.tiles.len(), 6);
        assert_eq!(bins.tiles[&(32, 16)], [0, 1]);
    }

    #[test]
    fn trial_spans_keep_clipped_ranks_and_partial_edges() {
        let mut bins = Bins::default();
        let mut spans = Vec::new();
        let size = UVec2::new(17, 33);
        let clipped = Triangle {
            clip: [[-3., 0., 0., 1.]; 3],
            colour: [1.; 4],
            cull: [0.; 4],
        };
        let crossing = Triangle {
            clip: [[0., 0., 0., -1.]; 3],
            ..clipped
        };
        bins.project(&[clipped, crossing], Mat4::IDENTITY, size, Some(&mut spans))
            .unwrap();
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].width(), 0);
        assert_eq!(spans[1], URect::new(0, 0, 2, 3));
        assert_eq!(bins.tiles.len(), 6);
        assert!(bins.tiles.values().all(|ids| ids == &[1]));
        assert_eq!(
            bins.include(URect::new(16, 32, 48, 48), size),
            URect::new(1, 2, 2, 3)
        );
    }

    #[test]
    fn mesh_mask_unions_rows_across_words_and_preserves_tile_indices() {
        let grid = UVec2::new(67, 5);
        let mesh = [
            URect::new(61, 0, 67, 2),
            URect::new(0, 1, 64, 2),
            URect::new(0, 2, 0, 4),
            URect::new(65, 4, 67, 5),
        ];
        let mask = CaptureMask::from_mesh(grid, &mesh);
        let marked = |i: &u32| mask.includes(*i);
        assert_eq!(
            (0..128).filter(marked).collect::<Vec<_>>(),
            (61..128).collect::<Vec<_>>()
        );
        assert_eq!(
            (128..256).filter(marked).collect::<Vec<_>>(),
            (128..134).collect::<Vec<_>>()
        );
        assert!(!(256..320).any(|i| mask.includes(i)));
        assert_eq!((320..335).filter(marked).collect::<Vec<_>>(), [333, 334]);
    }

    #[test]
    fn mesh_mask_resets_and_falls_back_on_uncertain_coverage() {
        let grid = UVec2::splat(16);
        let full = CaptureMask::from_mesh(grid, &[URect::new(0, 0, 16, 16)]);
        let empty = CaptureMask::from_mesh(grid, &[]);
        let invalid = CaptureMask::from_mesh(grid, &[URect::new(0, 0, 17, 1)]);
        assert_eq!(full.0.as_deref(), Some([u64::MAX; 4].as_slice()));
        assert!((0..256).all(|i| !empty.includes(i) && invalid.includes(i)));
    }

    #[test]
    fn deferred_fallback_preserves_clipped_ranks_and_cloud_only_tiles() {
        let mut bins = Bins {
            deferred: true,
            ..default()
        };
        let mut spans = Vec::new();
        let size = UVec2::new(33, 33);
        let clipped = Triangle {
            clip: [[-3., 0., 0., 1.]; 3],
            colour: [1.; 4],
            cull: [0.; 4],
        };
        let pane = Triangle {
            clip: [[-1., 1., 0., 1.], [-0.5, 1., 0., 1.], [-1., 0.5, 0., 1.]],
            ..clipped
        };
        bins.project(
            &[clipped, pane, pane],
            Mat4::IDENTITY,
            size,
            Some(&mut spans),
        )
        .unwrap();
        assert!(!bins.has_visible_mesh(Some(&spans[..1])));
        assert!(bins.has_visible_mesh(Some(&spans)));
        spans.push(bins.include(URect::new(32, 32, 33, 33), size));
        assert!(bins.tiles.is_empty());
        assert_eq!(bins.populate(&spans).unwrap(), 1);
        assert_eq!(bins.tiles.len(), 2);
        assert_eq!(bins.tiles[&(0, 0)], [1, 2]);
        assert_eq!(bins.tiles[&(32, 32)], [] as [u32; 0]);
    }

    #[test]
    fn mixed_view_adds_empty_edge_tiles_without_losing_mesh_draws() {
        let mut bins = Bins::default();
        bins.tiles.insert((0, 16), vec![4, 7]);
        bins.include(URect::new(0, 0, 17, 33), UVec2::new(17, 33));
        assert_eq!(bins.tiles.len(), 6);
        assert_eq!(bins.tiles[&(0, 16)], [4, 7]);
        assert_eq!(bins.tiles[&(32, 16)], [0_u32; 0]);
    }

    #[test]
    fn projected_bounds_round_outwards_and_clip_to_the_view() {
        let mut bins = Bins::default();
        bins.include(URect::new(31, 16, 33, 64), UVec2::new(40, 32));
        assert_eq!(
            bins.tiles.keys().copied().collect::<Vec<_>>(),
            [(16, 16), (16, 32)]
        );
    }

    #[test]
    fn reject_additive_transmissive_and_biased_materials() {
        let mesh = Mesh::from(Rectangle::default());
        let blend = StandardMaterial {
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            ..default()
        };
        for material in [
            StandardMaterial {
                alpha_mode: AlphaMode::Add,
                ..blend.clone()
            },
            StandardMaterial {
                specular_transmission: 0.25,
                ..blend.clone()
            },
            StandardMaterial {
                diffuse_transmission: 0.25,
                ..blend.clone()
            },
            StandardMaterial {
                depth_bias: 1.,
                ..blend
            },
        ] {
            assert!(triangles(&mesh, &material, &GlobalTransform::IDENTITY).is_none());
        }
    }

    #[test]
    fn reject_textured_material_even_when_unlit() {
        let m = StandardMaterial {
            base_color_texture: Some(Handle::default()),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            ..default()
        };
        assert!(
            triangles(
                &Mesh::from(Rectangle::default()),
                &m,
                &GlobalTransform::IDENTITY
            )
            .is_none()
        );
    }

    #[test]
    fn reject_skinned_vertices_even_with_a_plain_material() {
        let m = StandardMaterial {
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            ..default()
        };
        let mut mesh = Mesh::from(Rectangle::default());
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            bevy::mesh::VertexAttributeValues::Uint16x4(vec![[0; 4]; 4]),
        );
        assert!(triangles(&mesh, &m, &GlobalTransform::IDENTITY).is_none());
        mesh.remove_attribute(Mesh::ATTRIBUTE_JOINT_INDEX);
        mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, vec![[1., 0., 0., 0.]; 4]);
        assert!(triangles(&mesh, &m, &GlobalTransform::IDENTITY).is_none());
    }

    #[test]
    fn reject_lighting_and_invalid_geometry() {
        let mut mesh = Mesh::from(Rectangle::default());
        let mut m = StandardMaterial {
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            ..default()
        };
        let t = GlobalTransform::IDENTITY;
        assert_eq!(triangles(&mesh, &m, &t).unwrap().len(), 2);
        m.unlit = false;
        assert!(triangles(&mesh, &m, &t).is_none());
        m.unlit = true;
        mesh.insert_indices(bevy::mesh::Indices::U32(vec![0, 1, 99]));
        assert!(triangles(&mesh, &m, &t).is_none());
    }
}
