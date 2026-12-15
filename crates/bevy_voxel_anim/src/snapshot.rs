//! Read the evaluated pair of draws without exposing the geometry cache.
use super::{SkinnedBillboardMaterial, SkinnedUniforms, components::SkinnedMeshInstance};
use bevy::{
    camera::visibility::{NoAutoAabb, NoFrustumCulling, RenderLayers},
    prelude::*,
    render::storage::ShaderBuffer,
};

/// Query the active render children after material upload and transform propagation.
#[derive(bevy::ecs::system::SystemParam)]
pub struct VoxelDraws<'w, 's> {
    passes: Query<
        'w,
        's,
        (
            &'static Mesh3d,
            &'static MeshMaterial3d<SkinnedBillboardMaterial>,
            &'static GlobalTransform,
        ),
        With<SkinnedMeshInstance>,
    >,
}

struct Pass {
    entity: Entity,
    material: SkinnedBillboardMaterial,
    transform: Transform,
}

/// A frozen pose with independent uniforms and strong handles to shared geometry.
pub struct VoxelSnapshot {
    mesh: Handle<Mesh>,
    passes: [Pass; 2],
}

impl VoxelDraws<'_, '_> {
    /// Capture the main and outline passes of one character, ignoring unrelated children.
    pub fn snapshot(
        &self,
        children: &Children,
        materials: &Assets<SkinnedBillboardMaterial>,
    ) -> Result<VoxelSnapshot, &'static str> {
        let mut passes = [None, None];
        let mut geometry: Option<&Handle<Mesh>> = None;
        for child in children.iter() {
            let Ok((mesh, handle, world)) = self.passes.get(child) else {
                continue;
            };
            let material = materials
                .get(&handle.0)
                .ok_or("Missing billboard material")?;
            let slot = passes
                .get_mut(material.uniforms.outline_mode as usize)
                .ok_or("Invalid billboard pass")?;
            if slot.is_some() {
                return Err("Duplicate billboard pass");
            }
            if geometry.is_some_and(|other| other != &mesh.0) {
                return Err("Inconsistent billboard meshes");
            }
            geometry = Some(&mesh.0);
            *slot = Some(Pass {
                entity: child,
                material: material.clone(),
                transform: world.compute_transform(),
            });
        }
        let [Some(main), Some(outline)] = passes else {
            return Err("Missing main or outline pass");
        };
        if main.material.points != outline.material.points {
            return Err("Inconsistent billboard point buffers");
        }
        Ok(VoxelSnapshot {
            mesh: geometry.ok_or("Missing billboard mesh")?.clone(),
            passes: [main, outline],
        })
    }
}

impl VoxelSnapshot {
    /// Live render children in main, outline order.
    pub fn entities(&self) -> [Entity; 2] {
        self.passes.each_ref().map(|p| p.entity)
    }
    /// Shared billboard mesh identifier.
    pub fn mesh(&self) -> AssetId<Mesh> {
        self.mesh.id()
    }
    /// Shared point buffer identifier.
    pub fn points(&self) -> AssetId<ShaderBuffer> {
        self.passes[0].material.points.id()
    }
    /// Largest billboard half-width and outline depth bias in world units.
    pub fn billboard_extent(&self) -> Result<(f32, f32), String> {
        let [main, outline] = self.passes.each_ref().map(|pass| &pass.material.uniforms);
        Ok((
            billboard_half_width(main, outline)?,
            outline.outline_depth_offset,
        ))
    }

    /// Spawn independent frozen draws on the requested layers. Despawn both after capture.
    pub fn spawn_frozen(
        self,
        commands: &mut Commands,
        materials: &mut Assets<SkinnedBillboardMaterial>,
        layers: RenderLayers,
    ) -> [Entity; 2] {
        self.passes.map(|pass| {
            commands
                .spawn((
                    Mesh3d(self.mesh.clone()),
                    MeshMaterial3d(materials.add(pass.material)),
                    pass.transform,
                    layers.clone(),
                    NoAutoAabb,
                    NoFrustumCulling,
                ))
                .id()
        })
    }
}

fn billboard_half_width(main: &SkinnedUniforms, outline: &SkinnedUniforms) -> Result<f32, String> {
    let mut largest = 0.0_f32;
    for (pass, uniforms) in [("main", main), ("outline", outline)] {
        let width = uniforms.billboard_width();
        if !width.is_finite() || width <= 0.0 {
            return Err(format!("Invalid {pass} billboard width: {width}"));
        }
        largest = largest.max(width);
    }
    if !outline.outline_depth_offset.is_finite() {
        return Err("Non-finite outline depth offset".into());
    }
    Ok(largest * 0.5)
}

#[test]
#[expect(
    clippy::float_cmp,
    reason = "The fixture uses exactly representable half widths"
)]
fn framing_uses_largest_actual_billboard_and_rejects_invalid_sizes() {
    let mut main = SkinnedUniforms {
        point_size: 4.,
        ..default()
    };
    let mut outline = SkinnedUniforms {
        outline_mode: 1,
        point_size: 2.,
        outline_offset: 0.5,
        ..default()
    };
    assert_eq!(billboard_half_width(&main, &outline).unwrap(), 2.);
    outline.outline_offset = 1.5;
    assert_eq!(billboard_half_width(&main, &outline).unwrap(), 2.5);
    outline.outline_offset = f32::NAN;
    assert!(billboard_half_width(&main, &outline).is_err());
    outline.outline_offset = 0.;
    main.point_size = 0.;
    assert!(billboard_half_width(&main, &outline).is_err());
}
