//! Compile standalone WESL compute kernels without Bevy's asset server or pipeline cache.
mod raster;

use super::*;
use bevy::render::render_resource::{
    BindGroupLayout, ComputePipeline, RawComputePipelineDescriptor, ShaderModuleDescriptor,
    ShaderSource,
};
use wesl::{CompileOptions, resolver::VirtualResolver};

const MODULE: &str = "bevy_voxel_anim::shaders::formats::voxel8";

fn compile(entry: &str, feature: Option<&str>, decoder: Option<&str>) -> Result<String, String> {
    let mut resolver = VirtualResolver::new();
    let root: wesl::syntax::ModulePath = "bevy_voxel_anim::skin_centres".parse().unwrap();
    resolver.add_module(root.clone(), entry.into());
    resolver.add_module(
        "bevy_voxel_anim::shaders::animation::skinning"
            .parse()
            .unwrap(),
        SKINNING.into(),
    );
    resolver.add_module(
        "bevy_voxel_anim::shaders::common::colour".parse().unwrap(),
        include_str!("../../../../shaders/common/colour.wesl").into(),
    );
    resolver.add_module(
        "bevy_voxel_anim::shaders::raster::footprint"
            .parse()
            .unwrap(),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/shaders/raster/footprint.wesl"
        ))
        .into(),
    );
    resolver.add_module(
        "bevy_voxel_anim::shaders::raster::candidate"
            .parse()
            .unwrap(),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/shaders/raster/candidate.wesl"
        ))
        .into(),
    );
    resolver.add_module(
        "bevy_voxel_anim::shaders::raster::compact".parse().unwrap(),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/shaders/raster/compact.wesl"
        ))
        .into(),
    );
    resolver.add_module(
        "bevy_voxel_anim::shaders::raster::atlas".parse().unwrap(),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/shaders/raster/atlas.wesl"
        ))
        .into(),
    );
    resolver.add_module(
        "bevy_voxel_anim::trial::effects".parse().unwrap(),
        include_str!("standalone/raster/tiles/compact/surface/effects.wesl").into(),
    );
    if let Some(source) = decoder {
        resolver.add_module(MODULE.parse().unwrap(), source.into());
    }
    // Match Bevy's package imports and conditional compilation rules.
    let mut options = CompileOptions {
        visibility: false,
        ..default()
    };
    for flag in feature.into_iter().flat_map(|flags| flags.split(',')) {
        options.features.flags.insert(flag.into(), true.into());
    }
    wesl::compile(&root, &options, &resolver)
        .map(|module| module.syntax.to_string())
        .map_err(|err| err.diagnostic().render_plain())
}

#[test]
fn missing_decoder_names_the_module() {
    let error = compile(SKIN_CENTRES, None, None).unwrap_err();
    assert!(error.contains(MODULE), "{error}");
}

fn validate(entry: &str, feature: Option<&str>) -> Result<naga::Module, String> {
    let source = compile(entry, feature, Some(DECODER))?;
    let module = naga::front::wgsl::parse_str(&source).map_err(|e| e.emit_to_string(&source))?;
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .map_err(|e| e.emit_to_string(&source))?;
    Ok(module)
}

#[test]
fn pose_slots_cannot_address_the_character_visibility_mask() {
    let swapped = SKIN_CENTRES.replace("is_visible(job.slot)", "is_visible(job.pose_slot)");
    assert_ne!(swapped, SKIN_CENTRES);
    assert!(validate(&swapped, Some("MASKED_SKINNING")).is_err());
}

#[test]
fn standalone_skinning_validates_both_binding_layouts() {
    for masked in [false, true] {
        let module = validate(SKIN_CENTRES, masked.then_some("MASKED_SKINNING")).unwrap();
        for (binding, expected_stride) in [(0, 8), (2, if masked { 20 } else { 16 })] {
            let (_, buffer) = module
                .global_variables
                .iter()
                .find(|(_, var)| {
                    var.binding
                        .as_ref()
                        .is_some_and(|b| b.group == 0 && b.binding == binding)
                })
                .unwrap();
            let naga::TypeInner::Array { base, stride, .. } = module.types[buffer.ty].inner else {
                panic!("expected storage array at binding {binding}");
            };
            assert_eq!(stride, expected_stride);
            let naga::TypeInner::Struct { ref members, .. } = module.types[base].inner else {
                panic!("expected structured buffer records");
            };
            assert!(
                members
                    .iter()
                    .map(|member| member.offset)
                    .eq((0..stride).step_by(4))
            );
        }
        assert_eq!(module.entry_points[0].name, "skin_centres");
        let bindings = module
            .global_variables
            .iter()
            .filter_map(|(_, var)| var.binding.as_ref())
            .count();
        assert_eq!(bindings, if masked { 5 } else { 4 });
    }
}

#[test]
#[ignore = "requires a compute-capable graphics adapter"]
fn standalone_skinning_decodes_a_packed_point() {
    let gpu = new_device();
    for masked in [false, true] {
        dispatch(&gpu, masked);
    }
}

fn kernel(
    gpu: &RenderResources,
    entry: &str,
    name: &str,
    feature: Option<&str>,
) -> ComputePipeline {
    let source = compile(entry, feature, Some(DECODER)).unwrap();
    let shader = gpu
        .0
        .create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some(name),
            source: ShaderSource::Wgsl(source.into()),
        });
    gpu.0
        .create_compute_pipeline(&RawComputePipelineDescriptor {
            label: Some(name),
            layout: None,
            module: &shader,
            entry_point: Some(name),
            compilation_options: default(),
            cache: None,
        })
}

fn dispatch(gpu: &RenderResources, masked: bool) {
    use crate::point_buffer::pack_points;
    use bevy_rwr_assets::VoxelPosition;

    let kernel = kernel(
        gpu,
        SKIN_CENTRES,
        "skin_centres",
        masked.then_some("MASKED_SKINNING"),
    );
    let device = &gpu.0;
    let storage = |contents: &[u8]| {
        device.create_buffer_with_data(&BufferInitDescriptor {
            label: None,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            contents,
        })
    };
    let mut voxel = point(0);
    voxel.position = VoxelPosition::new(-256, 255, -1).unwrap();
    voxel.bone_index = 16;
    let mut pose = [Mat4::IDENTITY; MAX_BONES];
    pose[16] = Mat4::from_translation(Vec3::new(3., -4., 5.));
    let points = storage(bytemuck::cast_slice(&pack_points(&[voxel])));
    let poses = storage(bytemuck::bytes_of(&pose));
    // Pose zero must not select bit zero. Only character 33 is visible.
    let jobs: &[u32] = if masked {
        &[0, 0, 1, 0, 32, 0, 1, 1, 0, 33]
    } else {
        &[0, 1, 1, 0]
    };
    let jobs = storage(bytemuck::cast_slice(jobs));
    let centres = storage(bytemuck::bytes_of(&[Vec4::ZERO; 2]));
    let mut entries = DynamicBindGroupEntries::sequential((
        points.as_entire_binding(),
        poses.as_entire_binding(),
        jobs.as_entire_binding(),
        centres.as_entire_binding(),
    ));
    let visible;
    if masked {
        visible = storage(bytemuck::bytes_of(&[0u32, 2]));
        entries = entries.extend_sequential((visible.as_entire_binding(),));
    }
    let bindings = device.create_bind_group(
        "Standalone skinning",
        &BindGroupLayout::from(kernel.get_bind_group_layout(0)),
        &entries,
    );
    let mut encoder = device.create_command_encoder(&default());
    {
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(&kernel);
        pass.set_bind_group(0, &*bindings, &[]);
        pass.dispatch_workgroups(if masked { 2 } else { 1 }, 1, 1);
    }
    gpu.1.submit([encoder.finish()]);
    let result: [Vec4; 2] = bytemuck::pod_read_unaligned(&read_buffer(gpu, &centres));
    assert_eq!(result, [Vec4::ZERO, Vec4::new(-253., 251., 4., 1.)]);
}
