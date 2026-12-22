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

#[derive(Default)]
pub(crate) struct Bins {
    pub triangles: Vec<Triangle>,
    pub tiles: BTreeMap<(u32, u32), Vec<u32>>,
}

impl Bins {
    pub fn include(&mut self, bounds: URect, size: UVec2) {
        let first = bounds.min / SIDE;
        let end = bounds.max.min(size).map(|v| v.div_ceil(SIDE));
        for y in first.y..end.y {
            for x in first.x..end.x {
                self.tiles.entry((y * SIDE, x * SIDE)).or_default();
            }
        }
    }

    pub fn project(&mut self, source: &[Triangle], matrix: Mat4, size: UVec2) -> Result<(), Error> {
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
            let key = u32::try_from(self.triangles.len()).map_err(|_| Error::Capacity)?;
            self.triangles.push(Triangle {
                clip: clip.map(Into::into),
                ..triangle
            });
            for y in first.y..end.y {
                for x in first.x..end.x {
                    self.tiles
                        .entry((y * SIDE, x * SIDE))
                        .or_default()
                        .push(key);
                }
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
        bins.project(&[triangle; 2], Mat4::IDENTITY, UVec2::new(17, 33))
            .unwrap();
        assert_eq!(bins.tiles.len(), 6);
        assert_eq!(bins.tiles[&(32, 16)], [0, 1]);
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
