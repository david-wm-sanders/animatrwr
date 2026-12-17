//! Read the evaluated pair of draws without exposing the geometry cache.
use super::{
    BillboardBuffers, BillboardDraw, SkinnedBillboardMaterial, SkinnedUniforms,
    components::SkinnedBillboard,
};
use bevy::{
    camera::visibility::{NoAutoAabb, NoFrustumCulling, RenderLayers},
    mesh::MeshTag,
    prelude::*,
    render::storage::ShaderBuffer,
};
use std::sync::atomic::{AtomicU8, Ordering};

/// One render-world camera's record of direct draws issued in a single frame.
/// Attach a fresh value at extraction and read it at the next extraction.
/// A queued pass can still be skipped if its material or buffers are missing.
#[derive(Component)]
pub struct BillboardCapture {
    entities: [Entity; 2],
    submitted: AtomicU8,
}

impl BillboardCapture {
    /// Watch the main-world entities of the main and outline passes.
    pub fn new(entities: [Entity; 2]) -> Self {
        Self {
            entities,
            submitted: AtomicU8::new(0),
        }
    }

    pub(super) fn record(&self, entity: Entity) {
        if let Some(index) = self.entities.iter().position(|&id| id == entity) {
            self.submitted.fetch_or(1 << index, Ordering::Relaxed);
        }
    }

    /// Both requested passes issued draws on this camera. Readback is separate.
    pub fn submitted(&self, entities: [Entity; 2]) -> bool {
        self.entities == entities && self.submitted.load(Ordering::Relaxed) == 0b11
    }
}

#[test]
fn capture_requires_both_distinct_passes_for_the_requested_pair() {
    let pair = [Entity::from_bits(1), Entity::from_bits(2)];
    let other = Entity::from_bits(3);
    let capture = BillboardCapture::new(pair);
    capture.record(other);
    capture.record(pair[1]);
    capture.record(pair[1]);
    assert!(!capture.submitted(pair));
    capture.record(pair[0]);
    assert!(capture.submitted(pair));
    assert!(!capture.submitted([other, pair[1]]));
    assert!(!BillboardCapture::new(pair).submitted(pair));
}

type DrawPass = (
    super::render::DrawSource,
    &'static SkinnedUniforms,
    &'static MeshMaterial3d<SkinnedBillboardMaterial>,
    &'static GlobalTransform,
);

/// Query the active render children after appearance updates and transform propagation.
#[derive(bevy::ecs::system::SystemParam)]
pub struct VoxelDraws<'w, 's> {
    buffers: Res<'w, Assets<ShaderBuffer>>,
    server: Res<'w, AssetServer>,
    passes: Query<'w, 's, DrawPass, With<SkinnedBillboard>>,
}

struct Pass {
    entity: Entity,
    uniforms: SkinnedUniforms,
    transform: Transform,
}

/// A frozen pose with independent uniforms and strong handles to shared geometry.
pub struct VoxelSnapshot {
    draw: BillboardDraw,
    points: super::PointAllocation,
    passes: [Pass; 2],
    server: AssetServer,
    pose: super::poses::Pose,
}

impl VoxelDraws<'_, '_> {
    /// Capture the main and outline passes of one character, ignoring unrelated children.
    pub fn snapshot(
        &self,
        children: &Children,
        materials: &Assets<SkinnedBillboardMaterial>,
    ) -> Result<VoxelSnapshot, &'static str> {
        let mut passes = [None, None];
        let mut source = None;
        for child in children.iter() {
            let Ok((current, appearance, handle, world)) = self.passes.get(child) else {
                continue;
            };
            let (draw, buffers, _) = current;
            if source
                .replace(current)
                .is_some_and(|other| other != current)
            {
                return Err("Inconsistent billboard point range, count, pose buffer or slot");
            }
            let material = materials
                .get(&handle.0)
                .ok_or("Missing billboard material")?;
            if !buffers.matches(material) {
                return Err("Billboard material does not match draw buffers");
            }
            let slot = passes
                .get_mut(appearance.outline_mode as usize)
                .ok_or("Invalid billboard pass")?;
            if slot.is_some() {
                return Err("Duplicate billboard pass");
            }
            if draw.point_count != buffers.points.point_count() {
                return Err("Inconsistent billboard point counts");
            }
            appearance.dimensions()?;
            *slot = Some(Pass {
                entity: child,
                uniforms: *appearance,
                transform: world.compute_transform(),
            });
        }
        let [Some(main), Some(outline)] = passes else {
            return Err("Missing main or outline pass");
        };
        let (draw, buffers, tag) = source.ok_or("Missing billboard draw")?;
        let pose = *self
            .buffers
            .get(&buffers.poses)
            .and_then(ShaderBuffer::cast_slice::<super::poses::Pose>)
            .and_then(|poses| poses.get(tag.value as usize))
            .ok_or("Missing billboard pose")?;
        Ok(VoxelSnapshot {
            draw: *draw,
            passes: [main, outline],
            points: buffers.points.clone(),
            server: self.server.clone(),
            pose,
        })
    }
}

impl VoxelSnapshot {
    /// Live render children in main, outline order.
    pub fn entities(&self) -> [Entity; 2] {
        self.passes.each_ref().map(|p| p.entity)
    }
    /// Number of quads each pass draws from the shared index buffer.
    pub fn point_count(&self) -> usize {
        self.draw.point_count
    }
    /// Immutable range retained by both frozen passes.
    pub fn allocation(&self) -> &super::PointAllocation {
        &self.points
    }
    /// Storage page identifier. Multiple allocations can share this page.
    pub fn points(&self) -> AssetId<ShaderBuffer> {
        self.allocation().id()
    }
    /// Largest billboard half-width and outline depth bias in world units.
    pub fn billboard_extent(&self) -> Result<(f32, f32), String> {
        let [main, outline] = self.passes.each_ref().map(|pass| &pass.uniforms);
        billboard_extent(main, outline).map_err(String::from)
    }

    /// Spawn independent frozen draws on the requested layers. Despawn both after capture.
    pub fn spawn_frozen(
        self,
        commands: &mut Commands,
        materials: &mut Assets<SkinnedBillboardMaterial>,
        layers: RenderLayers,
    ) -> [Entity; 2] {
        // Keep the captured row independent of live playback and slot reuse.
        let frozen = self.server.add(ShaderBuffer::new(
            vec![self.pose],
            bevy::asset::RenderAssetUsages::RENDER_WORLD,
        ));
        let buffers = BillboardBuffers {
            points: self.points,
            poses: frozen,
        };
        let material = buffers.acquire_material(materials);
        let entities = self.passes.map(|pass| {
            commands
                .spawn((
                    MeshTag::new(0),
                    self.draw,
                    buffers.clone(),
                    pass.uniforms,
                    MeshMaterial3d(material.clone()),
                    pass.transform,
                    layers.clone(),
                    NoAutoAabb,
                    NoFrustumCulling,
                ))
                .id()
        });
        super::render::link_passes(commands, entities);
        entities
    }
}

fn billboard_extent(
    main: &SkinnedUniforms,
    outline: &SkinnedUniforms,
) -> Result<(f32, f32), &'static str> {
    let main = main.dimensions()?;
    let outline = outline.dimensions()?;
    let width = main.width().max(outline.width());
    Ok((width * 0.5, outline.bias.to_f32()))
}

#[test]
#[expect(
    clippy::float_cmp,
    reason = "Compare the exact values decoded by the shader"
)]
fn framing_matches_packed_defaults_and_rounded_custom_dimensions() {
    let main = SkinnedUniforms::default();
    let mut outline = SkinnedUniforms {
        outline_mode: 1,
        ..default()
    };
    assert_eq!(main.dimensions().unwrap().width(), 1.5);
    assert_eq!(billboard_extent(&main, &outline).unwrap(), (0.95, 2.5));
    outline.point_size = 2.0001;
    outline.outline_depth_offset = 2.5001;
    assert_eq!(billboard_extent(&main, &outline).unwrap(), (1.2, 2.5));
}

#[test]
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
    assert_eq!(billboard_extent(&main, &outline).unwrap(), (2., 2.5));
    outline.outline_offset = 1.5;
    assert_eq!(billboard_extent(&main, &outline).unwrap(), (2.5, 2.5));
    outline.outline_offset = f32::NAN;
    assert!(billboard_extent(&main, &outline).is_err());
    outline.outline_offset = 0.;
    main.point_size = 0.;
    assert!(billboard_extent(&main, &outline).is_err());
}
