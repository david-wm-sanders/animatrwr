//! Read the evaluated character draw without exposing the geometry cache.
use super::{
    BillboardBuffers, BillboardDraw, BillboardError, SkinnedUniforms, SnapshotError,
    components::SkinnedBillboard,
};
use bevy::{
    camera::visibility::{NoAutoAabb, NoFrustumCulling, RenderLayers},
    mesh::MeshTag,
    prelude::*,
    render::storage::ShaderBuffer,
};
use std::sync::atomic::{AtomicBool, Ordering};

/// One render-world camera's record of a draw or composed surface in a single frame.
/// Attach a fresh value at extraction and read it at the next extraction.
/// A queued draw can still be skipped if its buffers or bindings are missing.
#[derive(Component)]
pub struct BillboardCapture {
    pub(crate) entity: Entity,
    submitted: AtomicBool,
    pub(crate) vertex_only: bool,
    pub(crate) outlines: Option<crate::VoxelOutlineSettings>,
    pub(crate) glow: Option<crate::VoxelSelectionGlow>,
}

impl BillboardCapture {
    /// Watch the main-world billboard entity on this camera.
    pub fn new(entity: Entity) -> Self {
        Self {
            entity,
            submitted: AtomicBool::new(false),
            vertex_only: false,
            outlines: None,
            glow: None,
        }
    }

    pub(super) fn record(&self, entity: Entity) {
        if self.glow.is_none() && self.entity == entity {
            self.submitted.store(true, Ordering::Relaxed);
        }
    }

    /// Pin a direct capture to vertex skinning even after compute warm-up.
    #[must_use]
    pub fn with_vertex_skinning(mut self) -> Self {
        self.vertex_only = true;
        self
    }

    /// Hold Standard's projected width settings constant while the live view changes.
    #[must_use]
    pub fn with_outlines(mut self, settings: crate::VoxelOutlineSettings) -> Self {
        self.outlines = Some(settings);
        self
    }

    /// Freeze the single subject's glow. A plain draw cannot acknowledge a
    /// requested effect while its compute or presentation pipeline warms up.
    #[must_use]
    pub fn with_glow(mut self, style: crate::VoxelSelectionGlow) -> Self {
        self.glow = style.is_active().then_some(style);
        self
    }

    /// Surface photographs have exactly one subject. A stale catalogue member
    /// or an unrelated camera must never acknowledge the next photograph.
    pub(crate) fn record_surface(
        &self,
        visible: &bevy::render::view::RenderVisibleEntities,
        glow: bool,
    ) {
        if let Some(draws) = visible.get::<BillboardDraw>()
            && let [(_, main)] = draws.entities_cpu_culling.as_slice()
            && draws.entities_gpu_culling.is_empty()
            && self.entity == main.id()
            && self.glow.is_some() == glow
        {
            self.submitted.store(true, Ordering::Relaxed);
        }
    }

    /// The requested entity was drawn or composed. Readback is separate.
    pub fn submitted(&self, entity: Entity) -> bool {
        self.entity == entity && self.submitted.load(Ordering::Relaxed)
    }
}

#[test]
fn capture_is_specific_to_the_camera_entity_and_frame() {
    let entity = Entity::from_bits(1);
    let other = Entity::from_bits(2);
    let live = BillboardCapture::new(entity);
    let photo = BillboardCapture::new(entity);
    live.record(entity);
    photo.record(other);
    assert!(!photo.submitted(entity));
    photo.record(entity);
    assert!(photo.submitted(entity));
    assert!(!photo.submitted(other));
    assert!(!BillboardCapture::new(entity).submitted(entity));
    let glowing = BillboardCapture::new(entity).with_glow(default());
    glowing.record(entity);
    assert!(!glowing.submitted(entity));
}

type LiveDraw = (
    super::render::DrawSource,
    &'static SkinnedUniforms,
    &'static GlobalTransform,
);

/// Query live billboard children after appearance updates and transform propagation.
#[derive(bevy::ecs::system::SystemParam)]
pub struct VoxelDraws<'w, 's> {
    buffers: Res<'w, Assets<ShaderBuffer>>,
    server: Res<'w, AssetServer>,
    draws: Query<'w, 's, LiveDraw, With<SkinnedBillboard>>,
    outlines: Option<Res<'w, crate::VoxelOutlineSettings>>,
    effects: Query<'w, 's, &'static crate::render::raster::PointEffect>,
}

/// A frozen pose with independent uniforms and strong handles to shared geometry.
pub struct VoxelSnapshot {
    draw: BillboardDraw,
    points: super::PointAllocation,
    entity: Entity,
    uniforms: SkinnedUniforms,
    transform: Transform,
    server: AssetServer,
    pose: super::poses::Pose,
    effect: Option<crate::render::raster::PointEffect>,
}

impl VoxelDraws<'_, '_> {
    /// Capture one live billboard, ignoring unrelated children.
    pub fn snapshot(&self, children: &Children) -> Result<VoxelSnapshot, SnapshotError> {
        let mut draws = children
            .iter()
            .filter_map(|child| self.draws.get(child).ok().map(|draw| (child, draw)));
        let (entity, ((draw, buffers, tag), appearance, world)) =
            draws.next().ok_or(SnapshotError::MissingDraw)?;
        if draws.next().is_some() {
            return Err(SnapshotError::DuplicateDraw);
        }
        if draw.point_count != buffers.points.point_count() {
            return Err(SnapshotError::PointCountMismatch {
                draw: draw.point_count,
                allocated: buffers.points.point_count(),
            });
        }
        let appearance = self
            .outlines
            .as_deref()
            .copied()
            .unwrap_or_default()
            .apply(*appearance);
        appearance.dimensions()?;
        let pose = *self
            .buffers
            .get(&buffers.poses)
            .and_then(ShaderBuffer::cast_slice::<super::poses::Pose>)
            .and_then(|poses| poses.get(tag.value as usize))
            .ok_or(SnapshotError::MissingPose(tag.value))?;
        Ok(VoxelSnapshot {
            draw: *draw,
            entity,
            uniforms: appearance,
            effect: self.effects.get(entity).ok().copied(),
            transform: world.compute_transform(),
            points: buffers.points.clone(),
            server: self.server.clone(),
            pose,
        })
    }
}

impl VoxelSnapshot {
    /// Live billboard entity that supplied this snapshot.
    pub fn entity(&self) -> Entity {
        self.entity
    }
    /// Number of quads drawn per instance.
    pub fn point_count(&self) -> usize {
        self.draw.point_count
    }
    /// Immutable range retained by the frozen draw.
    pub fn allocation(&self) -> &super::PointAllocation {
        &self.points
    }
    /// Storage page identifier. Multiple allocations can share this page.
    pub fn points(&self) -> AssetId<ShaderBuffer> {
        self.allocation().id()
    }
    /// Largest billboard half-width and outline depth bias in world units.
    pub fn billboard_extent(&self) -> Result<(f32, f32), BillboardError> {
        billboard_extent(&self.uniforms)
    }

    /// Spawn an independent frozen draw on the requested layers. Despawn after capture.
    pub fn spawn_frozen(self, commands: &mut Commands, layers: RenderLayers) -> Entity {
        // Keep the captured row independent of live playback and slot reuse.
        // Retain it for re-extraction after device recovery.
        let frozen = self.server.add(ShaderBuffer::from(vec![self.pose]));
        let mut frozen_draw = commands.spawn((
            MeshTag::new(0),
            self.draw,
            BillboardBuffers {
                points: self.points,
                poses: frozen,
            },
            self.uniforms,
            self.transform,
            layers,
            NoAutoAabb,
            NoFrustumCulling,
        ));
        if let Some(effect) = self.effect {
            frozen_draw.insert(effect);
        }
        frozen_draw.id()
    }
}

fn billboard_extent(settings: &SkinnedUniforms) -> Result<(f32, f32), BillboardError> {
    let dimensions = settings.dimensions()?;
    Ok((dimensions.max_width() * 0.5, dimensions.bias.to_f32()))
}

#[test]
fn framing_uses_larger_rounded_width_and_preserves_depth_allowance() {
    let mut settings = SkinnedUniforms::default();
    assert_eq!(billboard_extent(&settings).unwrap(), (0.95, 2.5));
    settings.point_size = 2.0001;
    settings.outline_depth_offset = 2.5001;
    assert_eq!(billboard_extent(&settings).unwrap(), (1.2, 2.5));
    settings.point_size = 4.;
    settings.outline_offset = -0.5;
    assert_eq!(billboard_extent(&settings).unwrap(), (2., 2.5));
    settings.outline_offset = -2.;
    assert!(billboard_extent(&settings).is_err());
    settings.outline_offset = f32::NAN;
    assert!(billboard_extent(&settings).is_err());
    settings.outline_offset = 1.;
    settings.point_size = 0.;
    assert!(billboard_extent(&settings).is_err());
}
