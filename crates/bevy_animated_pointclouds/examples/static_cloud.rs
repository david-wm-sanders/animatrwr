//! A static torus. Pass low, medium, high or ultra and an output directory.
mod common;
#[path = "common/torus.rs"]
mod torus;
fn main() -> common::Result {
    let mut scene = common::Scene::new(false, false)?;
    torus::spawn(scene.app.world_mut())?;
    scene.capture("torus", 1, 0)?;
    scene.finish()
}
