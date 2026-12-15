//! Solid geometry for a paused photograph. The interactive viewer keeps using gizmos.
use super::{
    PhotoRequest, PreparedPhoto, SkeletonMode,
    capture::{CaptureStage, PhotoDraws},
    sampling::Frames,
    shutdown::Preparation,
};
use crate::plugins::skeleton::WorldPose;
use bevy::{
    camera::visibility::{NoFrustumCulling, RenderLayers},
    prelude::*,
};
use bevy_rwr_assets::{MAX_BONES, VoxelModelAsset};
use bevy_voxel_anim::components::{SkeletonData, VoxelModelRef};

pub(super) const LAYER: RenderLayers = RenderLayers::layer(2);
pub(super) const RADIUS: f32 = 0.15;
pub(super) const JOINT_RADIUS: f32 = 0.45;

// Linear RGBA, matching constraint_color in skinned_billboard.wesl.
const COLOURS: [[f32; 4]; MAX_BONES] = [
    [1.0, 0.2, 0.2, 1.0],
    [1.0, 0.55, 0.1, 1.0],
    [1.0, 0.9, 0.1, 1.0],
    [0.55, 1.0, 0.15, 1.0],
    [0.1, 1.0, 0.4, 1.0],
    [0.1, 1.0, 0.9, 1.0],
    [0.1, 0.65, 1.0, 1.0],
    [0.25, 0.3, 1.0, 1.0],
    [0.6, 0.25, 1.0, 1.0],
    [1.0, 0.2, 0.85, 1.0],
    [0.9, 0.5, 0.6, 1.0],
    [0.65, 0.75, 0.85, 1.0],
    [0.7, 0.45, 0.2, 1.0],
    [0.45, 0.8, 0.25, 1.0],
    [0.2, 0.7, 0.75, 1.0],
    [0.35, 0.45, 0.85, 1.0],
    [1.0, 1.0, 1.0, 1.0],
];

#[derive(Resource)]
pub(super) struct SkeletonDraw {
    pub entity: Entity,
    pub mesh: AssetId<Mesh>,
    pub only: bool,
    frame: usize,
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Geometry<'w, 's> {
    models: Res<'w, Assets<VoxelModelAsset>>,
    characters: Query<
        'w,
        's,
        (
            &'static VoxelModelRef,
            &'static SkeletonData,
            &'static GlobalTransform,
        ),
    >,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    draw: Option<Res<'w, SkeletonDraw>>,
    pose: Local<'s, WorldPose>,
}

// Only rebuild on a new sample. Keep its mesh alive and immutable through readback.
pub(super) fn prepare(
    mut commands: Commands,
    mut geometry: Geometry,
    request: Res<PhotoRequest>,
    prepared: Res<PreparedPhoto>,
    frames: Res<Frames>,
    draws: Res<PhotoDraws>,
    mut preparation: ResMut<Preparation>,
) {
    if request.skeleton == SkeletonMode::Disabled
        || preparation.stopped()
        || geometry
            .draw
            .as_ref()
            .is_some_and(|d| d.frame == frames.index)
    {
        return;
    }
    let PreparedPhoto::Character(character) = *prepared else {
        return;
    };
    let Ok((reference, skeleton, world)) = geometry.characters.get(character) else {
        return preparation.fail("Missing character during skeleton capture".into());
    };
    let Some(model) = geometry.models.get(&reference.0) else {
        return preparation.fail("Missing model during skeleton capture".into());
    };
    // The mesh is a child of the character. Its parent applies the world transform.
    geometry
        .pose
        .update(model, skeleton, &GlobalTransform::IDENTITY, false);
    let camera = world
        .affine()
        .inverse()
        .transform_point3(draws.transform.translation);
    let mesh = match build_mesh(&geometry.pose, model, camera, request.joint_markers) {
        Ok(mesh) => geometry.meshes.add(mesh),
        Err(reason) => return preparation.fail(reason),
    };
    let id = mesh.id();
    let entity = if let Some(draw) = &geometry.draw {
        commands.entity(draw.entity).insert(Mesh3d(mesh));
        commands.insert_resource(CaptureStage::default());
        draw.entity
    } else {
        let material = geometry.materials.add(StandardMaterial {
            unlit: true,
            ..default()
        });
        commands
            .spawn((
                Mesh3d(mesh),
                MeshMaterial3d(material),
                LAYER,
                // A manual crop may put every joint outside the view. Still
                // prepare the pipeline so blank-image validation can run.
                NoFrustumCulling,
                ChildOf(character),
            ))
            .id()
    };
    commands.insert_resource(SkeletonDraw {
        entity,
        mesh: id,
        only: request.skeleton == SkeletonMode::Only,
        frame: frames.index,
    });
}

fn append(combined: &mut Option<Mesh>, part: Mesh) -> Result<(), String> {
    if let Some(mesh) = combined {
        mesh.merge(&part)
            .map_err(|e| format!("Cannot combine skeleton geometry: {e}"))?;
    } else {
        *combined = Some(part);
    }
    Ok(())
}

fn build_mesh(
    pose: &WorldPose,
    model: &VoxelModelAsset,
    camera: Vec3,
    markers: bool,
) -> Result<Mesh, String> {
    if pose.joints.len() != model.particle_count || pose.joints.iter().any(|p| !p.is_finite()) {
        return Err("Invalid skeleton particle positions".into());
    }
    let mut mesh = None;
    for stick in pose.sticks(model) {
        let (bone, from, to) = stick.ok_or("Missing skeleton stick endpoint")?;
        let colour = COLOURS.get(bone).ok_or("Unsupported skeleton bone index")?;
        let delta = to - from;
        let Some(direction) = delta.try_normalize() else {
            continue;
        };
        let mut part = Cylinder::new(RADIUS, delta.length())
            .mesh()
            .resolution(12)
            .build();
        part.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![*colour; part.count_vertices()]);
        part.transform_by(
            Transform::from_translation(from.midpoint(to))
                .with_rotation(Quat::from_rotation_arc(Vec3::Y, direction)),
        );
        append(&mut mesh, part)?;
    }
    if markers {
        // One sphere per particle, including shared joints. Bake a soft highlight
        // and a dark silhouette into the vertex colours without adding scene lights.
        let sphere = Sphere::new(JOINT_RADIUS).mesh().uv(32, 24);
        let normals = sphere
            .attribute(Mesh::ATTRIBUTE_NORMAL)
            .and_then(bevy::mesh::VertexAttributeValues::as_float3)
            .ok_or("Missing sphere normals")?;
        let light = Vec3::new(-0.4, 0.6, 0.7).normalize();
        for &centre in &pose.joints {
            let view = (camera - centre).normalize_or_zero();
            let colours: Vec<_> = normals
                .iter()
                .map(|&n| {
                    let n = Vec3::from_array(n);
                    let rim = ((n.dot(view) - 0.25) * 6.).clamp(0., 1.);
                    let shade = 0.025 + rim * (0.48 + 0.495 * n.dot(light).max(0.));
                    [shade, shade, shade, 1.]
                })
                .collect();
            let mut part = sphere.clone();
            part.insert_attribute(Mesh::ATTRIBUTE_COLOR, colours);
            part.transform_by(Transform::from_translation(centre));
            append(&mut mesh, part)?;
        }
    }
    mesh.ok_or_else(|| "Skeleton contains no drawable geometry".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (VoxelModelAsset, WorldPose) {
        let mut model = bevy_rwr_assets::parse_voxel_model(include_str!(
            "../../assets/soldier_agent_female_xmas.model"
        ))
        .unwrap();
        model.stick_particle_indices = vec![(0, 1), (1, 2)];
        model.particle_count = 4;
        let pose = WorldPose {
            joints: vec![Vec3::ZERO, Vec3::Y, Vec3::X, Vec3::Z],
        };
        (model, pose)
    }

    #[test]
    fn every_particle_including_shared_and_unconnected_ones_gets_one_marker() {
        let (model, pose) = sample();
        let sticks = build_mesh(&pose, &model, Vec3::Z * 5., false).unwrap();
        let marked = build_mesh(&pose, &model, Vec3::Z * 5., true).unwrap();
        let positions = marked
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        let spheres = &positions[sticks.count_vertices()..];
        assert_eq!(spheres.len() % pose.joints.len(), 0);
        for (&centre, sphere) in pose
            .joints
            .iter()
            .zip(spheres.chunks(spheres.len() / pose.joints.len()))
        {
            for &point in sphere {
                assert!((Vec3::from_array(point).distance(centre) - JOINT_RADIUS).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn collapsed_sticks_do_not_reassign_bone_colours_or_create_invalid_geometry() {
        let (mut model, mut pose) = sample();
        pose.joints[1] = pose.joints[0];
        let mesh = build_mesh(&pose, &model, Vec3::Z, false).unwrap();
        let Some(bevy::mesh::VertexAttributeValues::Float32x4(colours)) =
            mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("Missing colours")
        };
        assert_eq!(colours, &vec![COLOURS[1]; mesh.count_vertices()]);
        pose.joints[2] = pose.joints[1];
        assert!(build_mesh(&pose, &model, Vec3::Z, false).is_err());
        assert!(build_mesh(&pose, &model, Vec3::Z, true).is_ok());
        model.stick_particle_indices.push((0, 4));
        assert!(build_mesh(&pose, &model, Vec3::Z, true).is_err());
        pose.joints[0] = Vec3::NAN;
        assert!(
            build_mesh(&pose, &model, Vec3::Z, false)
                .unwrap_err()
                .contains("positions")
        );
    }

    #[test]
    fn palette_matches_billboard_bone_indices() {
        let shader = include_str!("../../../crates/bevy_voxel_anim/src/skinned_billboard.wesl");
        let function = shader
            .split_once("fn constraint_color")
            .unwrap()
            .1
            .split_once("\n}")
            .unwrap()
            .0;
        for (bone, [r, g, b, a]) in COLOURS.iter().enumerate() {
            let case = if bone + 1 == MAX_BONES {
                "default".to_owned()
            } else {
                format!("case {bone}u")
            };
            assert!(
                function.contains(&format!(
                    "{case}: {{ return vec4<f32>({r:?}, {g:?}, {b:?}, {a:?}); }}"
                )),
                "{case}"
            );
        }
    }
}
