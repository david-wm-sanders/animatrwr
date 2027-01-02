use bevy::prelude::*;
use bevy_animated_pointclouds::{
    PointCloud, PointCloud3d, PositionColour, SkinnedUniforms, StaticCloud,
};
use std::f32::consts::TAU;
fn point(p: Vec3, rgb: [u8; 3]) -> PositionColour {
    PositionColour {
        position: p.to_array(),
        colour: u32::from_le_bytes([rgb[0], rgb[1], rgb[2], 255]),
    }
}

// Both angles wrap. Keep the hue continuous around the ring and vary
// brightness smoothly around the tube, including its outer silhouette.
fn gradient(a: f32, b: f32) -> [u8; 3] {
    let hue = a - TAU / 12.;
    let brightness = 0.8 + 0.2 * b.cos();
    let channel = |phase: f32| brightness * (0.5 + 0.48 * phase.cos());
    let [r, g, b, _] = LinearRgba::new(
        channel(hue),
        channel(hue + TAU / 3.),
        channel(hue - TAU / 3.),
        1.,
    )
    .to_u8_array();
    [r, g, b]
}

fn torus(colour: fn(f32, f32) -> [u8; 3]) -> Vec<PositionColour> {
    let mut points = Vec::new();
    for i in 0..112_u16 {
        let a = TAU * f32::from(i) / 112.;
        for j in 0..32_u16 {
            let b = TAU * f32::from(j) / 32.;
            let r = 4.3 + 1.4 * b.cos();
            let p = Quat::from_rotation_x(0.72)
                * Vec3::new(r * a.cos(), r * a.sin(), 1.4 * b.sin())
                - Vec3::Z * 2.;
            points.push(point(p, colour(a, b)));
        }
    }
    points
}

pub fn spawn(world: &mut World) -> super::common::Result<Entity> {
    let cloud = PointCloud::<StaticCloud>::try_new(torus(gradient).into_boxed_slice())?;
    let handle = world.resource_mut::<Assets<_>>().add(cloud);
    Ok(world
        .spawn((
            PointCloud3d(handle),
            SkinnedUniforms {
                point_size: 0.375,
                ..default()
            },
        ))
        .id())
}
