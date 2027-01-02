mod admission;
mod coverage;
mod culling;
mod effects;
mod ghosts;
mod plugin;
mod scale;
mod subgroups;
use super::*;

#[test]
fn packed_and_subgroup_requirements_are_independent() {
    let required = WgpuFeatures::SHADER_INT64
        | WgpuFeatures::SHADER_INT64_ATOMIC_ALL_OPS
        | WgpuFeatures::SHADER_INT64_ATOMIC_MIN_MAX
        | WgpuFeatures::SUBGROUP;
    let limits = WgpuLimits::default();
    assert_eq!(check_device(required, &limits, 8), Ok(()));
    for feature in required.iter() {
        assert_eq!(
            check_device(required - feature, &limits, 8),
            Err(Issue::Device),
            "{feature:?}"
        );
    }
}

#[test]
fn ultra_selects_capacity_before_checking_shader_bindings() {
    use capacity::Policy;
    let routing = pipelines::REGIONAL_64;
    for (buffers, expected) in [
        (7, Err(Issue::Device)),
        (8, Ok(Policy::Fixed)),
        (9, Ok(Policy::Adaptive)),
        (16, Ok(Policy::Adaptive)),
    ] {
        let limits = WgpuLimits {
            max_storage_buffers_per_shader_stage: buffers,
            ..default()
        };
        let policy = Policy::for_device(buffers, routing);
        let required = pipelines::required_storage_buffers(policy != Policy::Fixed, routing);
        assert_eq!(
            check_device(WgpuFeatures::all(), &limits, required).map(|()| policy),
            expected
        );
        let layout = layout::Layout::new(UVec2::new(1920, 1080), &[577_013], &limits).unwrap();
        if let Ok(policy) = expected {
            assert_eq!(
                policy.choose(&layout, None).unwrap(),
                if buffers == 8 { 36_928_832 } else { 2_308_052 }
            );
        }
    }
}

#[test]
fn regional_recovery_alone_needs_a_ninth_storage_buffer() {
    let mut limits = WgpuLimits {
        max_storage_buffers_per_shader_stage: 8,
        ..default()
    };
    let check = |limits: &WgpuLimits, adaptive, routing: &[&str]| {
        check_device(
            WgpuFeatures::all(),
            limits,
            pipelines::required_storage_buffers(adaptive, routing),
        )
    };
    assert_eq!(check(&limits, false, pipelines::REGIONAL_64), Ok(()));
    assert_eq!(check(&limits, true, &[]), Ok(()));
    assert_eq!(
        check(&limits, true, pipelines::REGIONAL_64),
        Err(Issue::Device)
    );
    limits.max_storage_buffers_per_shader_stage = 9;
    assert_eq!(check(&limits, true, pipelines::REGIONAL_64), Ok(()));
}

#[test]
fn strict_report_requires_every_member_and_no_fallback() {
    let good = VoxelRasterReport {
        camera: Entity::PLACEHOLDER,
        generation: 1,
        frame: 1,
        expected: 3,
        hidden: 0,
        partial: 0,
        composed: 3,
        billboards: 0,
        fallback: None,
        issue: None,
    };
    assert!(good.matches_request());
    let fallback = VoxelRasterReport {
        expected: 1,
        composed: 0,
        billboards: 1,
        fallback: Some(VoxelPath::VertexDirect),
        issue: Some(Issue::Pending),
        ..good
    };
    assert!(!fallback.matches_request());
    assert!(
        !VoxelRasterReport {
            composed: 1,
            ..fallback
        }
        .matches_request()
    );
    for bad in [
        VoxelRasterReport {
            composed: 2,
            ..good
        },
        VoxelRasterReport {
            composed: 4,
            ..good
        },
        VoxelRasterReport {
            expected: 0,
            composed: 0,
            ..good
        },
        VoxelRasterReport {
            billboards: 1,
            ..good
        },
        VoxelRasterReport {
            fallback: Some(VoxelPath::ComputeDirect),
            ..good
        },
        VoxelRasterReport {
            issue: Some(Issue::Pending),
            ..good
        },
    ] {
        assert!(!bad.matches_request());
    }
}
