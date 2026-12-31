//! One steady highlight follows the interactive selection across view changes.
use super::{
    BenchmarkPreset, DemoCharacter,
    camera::ViewerCamera,
    catalog::ViewerSelection,
    settings::{GlowRange, SelectionGlow},
    stress_test::StressTestState,
};
use bevy::{camera::CameraUpdateSystems, ecs::system::SystemParam, prelude::*};
use bevy_rwr_assets::VoxelModelAsset;
use bevy_voxel_anim::{
    VoxelRasterCamera, VoxelSelectionGlow, VoxelStandardCamera, components::VoxelModelRef,
};

pub(super) fn register(app: &mut App) {
    app.add_systems(
        PostUpdate,
        follow_selection
            .after(TransformSystems::Propagate)
            .after(CameraUpdateSystems)
            .run_if(not(resource_exists::<BenchmarkPreset>)),
    );
}

// Use the same rest centre as the orbit controller. Animated bounds would
// make the radius pulse as the character runs, even with a fixed camera.
fn radius(range: GlowRange, pixels_per_unit: f32) -> f32 {
    const FAR: f32 = 1.;
    const NEAR: f32 = 6.;
    let [far, near] = range.radii();
    let t = ((pixels_per_unit - FAR) / (NEAR - FAR)).clamp(0., 1.);
    far + (near - far) * t * t * (3. - 2. * t)
}

type GlowCamera = (
    With<ViewerCamera>,
    Or<(With<VoxelStandardCamera>, With<VoxelRasterCamera>)>,
);

#[derive(SystemParam)]
struct Scene<'w, 's> {
    range: Res<'w, GlowRange>,
    selection: Res<'w, ViewerSelection>,
    grid: Res<'w, StressTestState>,
    demo: Query<'w, 's, Entity, With<DemoCharacter>>,
    cameras: Query<'w, 's, (&'static Camera, &'static GlobalTransform), GlowCamera>,
    models: Res<'w, Assets<VoxelModelAsset>>,
    actors: Query<'w, 's, (&'static VoxelModelRef, &'static GlobalTransform)>,
}

impl Scene<'_, '_> {
    fn highlight(&self, mode: SelectionGlow) -> Option<(Entity, VoxelSelectionGlow)> {
        if mode == SelectionGlow::Off {
            return None;
        }
        let (camera, view) = self.cameras.single().ok()?;
        let entity = self
            .selection
            .character
            .or_else(|| self.grid.character(self.selection.active))
            .or_else(|| self.demo.single().ok())?;
        let (model, transform) = self.actors.get(entity).ok()?;
        let centre = transform.transform_point(self.models.get(&model.0)?.rest_pose_center);
        let projection = camera.clip_from_view();
        let clip = projection * view.affine().inverse().transform_point3(centre).extend(1.);
        let height = camera.physical_viewport_size()?.as_vec2().y;
        let scale = 0.5 * height * projection.y_axis.y.abs() / clip.w.max(f32::EPSILON);
        let mut style = VoxelSelectionGlow {
            radius: radius(*self.range, scale),
            ..default()
        };
        if mode == SelectionGlow::Dark {
            style.colour = LinearRgba::new(0., 0., 0., style.colour.alpha);
        }
        Some((entity, style))
    }
}

fn follow_selection(
    mut commands: Commands,
    mode: Res<SelectionGlow>,
    scene: Scene,
    mut glows: Query<&mut VoxelSelectionGlow>,
    mut owned: Local<Option<(Entity, VoxelSelectionGlow)>>,
) {
    let desired = scene.highlight(*mode);

    // Only edit or remove the exact style we last installed. A host may
    // already own a glow or replace ours with a per-actor override.
    if let Some((old, last)) = owned.take()
        && let Ok(mut current) = glows.get_mut(old)
        && same_style(*current, last)
    {
        if let Some((id, style)) = desired
            && id == old
        {
            if !same_style(*current, style) {
                *current = style;
            }
            *owned = desired;
            return;
        }
        commands.entity(old).remove::<VoxelSelectionGlow>();
    }
    if let Some((id, style)) = desired
        && !glows.contains(id)
    {
        commands.entity(id).insert(style);
        *owned = desired;
    }
}

fn same_style(a: VoxelSelectionGlow, b: VoxelSelectionGlow) -> bool {
    a.radius.to_bits() == b.radius.to_bits() && a.colour == b.colour && a.blur == b.blur
}

#[test]
fn radius_eases_between_the_distant_and_near_limits() {
    for (scale, expected) in [
        (0.3, 4.),
        (1., 4.),
        (2.25, 5.875),
        (3.5, 10.),
        (4.75, 14.125),
        (6., 16.),
        (100., 16.),
    ] {
        assert!((radius(GlowRange::default(), scale) - expected).abs() < f32::EPSILON);
        assert!((radius(GlowRange::new(8., 8.).unwrap(), scale) - 8.).abs() < f32::EPSILON);
    }
}
