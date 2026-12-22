//! Keep all status words and check them after the supervised window.
//! Never infer success from a warm-up diagnostic.
use super::*;
use bevy_msaa_oit::experimental::StatusBatch;

pub(crate) fn begin(app: &mut App) -> u32 {
    let world = app.sub_app_mut(RenderApp).world_mut();
    assert!(!world.contains_resource::<StatusBatch>());
    world.insert_resource(StatusBatch::new(world.resource()));
    driver::completed(app)
}

pub(crate) fn finish(app: &mut App, first: u32) -> Vec<u32> {
    let count = driver::completed(app) - first;
    assert!(count > 0);
    let world = app.sub_app_mut(RenderApp).world_mut();
    let batch = world.remove_resource::<StatusBatch>().unwrap();
    let start = std::time::Instant::now();
    let flags = batch
        .finish(|source, bytes| read(world, source, bytes))
        .unwrap();
    let ms = start.elapsed().as_secs_f64() * 1000.;
    assert_eq!(flags.len(), count as usize);
    let failures = flags.iter().sum::<u32>();
    eprintln!("status_batch,{count},{failures},{ms:.6}");
    flags
}
