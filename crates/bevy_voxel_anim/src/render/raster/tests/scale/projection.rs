//! Compare the experimental one-page dispatches with the live opaque batch.
use crate::render::{
    raster::layout::{CHUNK, Layout},
    test_support::{
        raster::{Draw, Instance},
        scale::{
            chunks,
            projection::{Dispatch, Jobs, dimensions},
        },
        shader::{kernel_bindings, validate},
        tiling::compact::{SOURCE, THREADS},
    },
};
use bevy::prelude::UVec2;

#[test]
fn draw_table_matches_shader_and_dispatch_limits() {
    let module = validate(SOURCE, Some("DRAW_TABLE")).unwrap();
    assert_eq!(kernel_bindings(&module, "project"), [0, 1, 2, 3, 16]);
    let (_, binding) = module
        .global_variables
        .iter()
        .find(|(_, v)| v.binding.as_ref().is_some_and(|b| b.binding == 0))
        .unwrap();
    let naga::TypeInner::Array { stride, .. } = module.types[binding.ty].inner else {
        panic!("projection needs a draw array")
    };
    assert_eq!(stride as usize, size_of::<Draw>());
    let flat = validate(SOURCE, Some("DRAW_TABLE,POINT_RANGES")).unwrap();
    assert_eq!(kernel_bindings(&flat, "project"), [0, 1, 2, 3, 19]);
    let mut limits = wgpu::Limits::default();
    let mut draws = vec![Instance::new(0..129); 3];
    let bytes = 3 * u64::from(stride);
    assert_eq!(dimensions(&[], &limits, Dispatch::Padded), None);
    draws[1].points.end = 128;
    assert_eq!(
        dimensions(&draws, &limits, Dispatch::Padded),
        Some((2, bytes))
    );
    assert_eq!(
        dimensions(&draws, &limits, Dispatch::Ranges),
        Some((5, bytes))
    );
    limits.max_compute_workgroups_per_dimension = 2;
    assert_eq!(dimensions(&draws, &limits, Dispatch::Padded), None);
    limits.max_compute_workgroups_per_dimension = 3;
    assert_eq!(dimensions(&draws, &limits, Dispatch::Ranges), None);
    limits.max_compute_workgroups_per_dimension = 5;
    limits.max_storage_buffer_binding_size = bytes + 40;
    assert_eq!(
        dimensions(&draws, &limits, Dispatch::Ranges),
        Some((5, bytes))
    );
    limits.max_storage_buffer_binding_size -= 1;
    assert_eq!(dimensions(&draws, &limits, Dispatch::Ranges), None);
    limits.max_storage_buffer_binding_size = bytes - 1;
    assert_eq!(dimensions(&draws, &limits, Dispatch::Padded), None);
    draws[1].points.end = 0;
    assert_eq!(
        dimensions(&draws, &wgpu::Limits::default(), Dispatch::Ranges),
        None
    );
}

#[test]
fn reuse_depends_on_packed_widths_only() {
    let mut jobs = Jobs::default();
    assert!(jobs.update([1, 2].into_iter()));
    assert_eq!(jobs.entries, [[0, 0], [1, 0], [1, THREADS]]);
    assert!(!jobs.update([1, 2].into_iter()));
    assert!(jobs.update([2, 1].into_iter()));
    assert_eq!(jobs.entries, [[0, 0], [0, THREADS], [1, 0]]);
    assert!(jobs.update([2].into_iter()));
    assert_eq!(jobs.entries.len(), 2);
    assert!(jobs.update(std::iter::empty()));
    assert_eq!(jobs.entries.len(), 0);
}

#[test]
fn million_point_jobs_match_the_renderer() {
    let limits = wgpu::Limits::default();
    for (actors, points) in [(5, 200_000_u32), (500, 2_000)] {
        let counts = vec![points; actors];
        let layout = Layout::new(UVec2::new(1920, 1080), &counts, &limits).unwrap();
        let mut fixture = chunks::Jobs::new(layout.jobs);
        let rows: Vec<_> = (0..layout.actors)
            .map(|i| [0, i * points, points, i])
            .collect();
        fixture.select(&rows, CHUNK);
        assert_eq!(fixture.prepare(&rows).len(), layout.jobs as usize);

        let draws = vec![Instance::new(0..points as usize); actors];
        let (groups, _) = dimensions(&draws, &limits, Dispatch::Ranges).unwrap();
        assert_eq!(groups, layout.ranges);
        assert_eq!(layout.points, 1_000_000);
    }
}
