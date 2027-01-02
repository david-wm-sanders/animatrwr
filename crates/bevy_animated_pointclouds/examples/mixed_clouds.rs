//! Two poses of one shared geometry cross a static torus on an Ultra camera.
mod common;
#[path = "common/robot.rs"]
mod robot;
#[path = "common/torus.rs"]
mod torus;
use bevy::prelude::*;
use bevy_animated_pointclouds::{CameraCapsule, VoxelSelectionGlow};

fn main() -> common::Result {
    let mut scene = common::Scene::new(true, true)?;
    let world = scene.app.world_mut();
    torus::spawn(world)?;
    let geometry = robot::geometry(world)?;
    let left = robot::spawn(world, geometry.clone(), Vec3::new(-1.2, 0., 1.))?;
    let right = robot::spawn(world, geometry, Vec3::new(1.2, 0., -3.))?;
    world.entity_mut(right).insert(robot::pose(1.4)?);
    let first = scene.capture("crossing", 3, 0)?;
    for actor in [left, right] {
        scene
            .app
            .world_mut()
            .entity_mut(actor)
            .insert(CameraCapsule::default());
    }
    let faded = scene.capture("fades", 3, 2)?;
    assert!(first != faded);
    scene
        .app
        .world_mut()
        .entity_mut(left)
        .insert(VoxelSelectionGlow::default());
    assert!(faded != scene.capture("glow", 3, 2)?);
    for (actor, z, angle) in [(left, -3., 2.3), (right, 1., 0.4)] {
        let mut entity = scene.app.world_mut().entity_mut(actor);
        entity.insert(robot::pose(angle)?);
        entity
            .get_mut::<Transform>()
            .ok_or("missing robot transform")?
            .translation
            .z = z;
    }
    scene.capture("reversed", 3, 2)?;
    scene.finish()
}
