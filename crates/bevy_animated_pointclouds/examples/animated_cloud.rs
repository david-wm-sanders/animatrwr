//! Move only the last joint of a host-driven 32-matrix pose.
mod common;
#[path = "common/robot.rs"]
mod robot;
use bevy::prelude::*;
fn main() -> common::Result {
    let mut scene = common::Scene::new(true, false)?;
    let world = scene.app.world_mut();
    let geometry = robot::geometry(world)?;
    let actor = robot::spawn(world, geometry, Vec3::ZERO)?;
    let down = scene.capture("robot-down", 1, 0)?;
    scene
        .app
        .world_mut()
        .entity_mut(actor)
        .insert(robot::pose(2.1)?);
    let up = scene.capture("robot-up", 1, 0)?;
    assert!(down != up);
    scene
        .app
        .world_mut()
        .entity_mut(actor)
        .insert(robot::pose(0.)?);
    assert!(down == scene.capture("robot-restored", 1, 0)?);
    scene.finish()
}
