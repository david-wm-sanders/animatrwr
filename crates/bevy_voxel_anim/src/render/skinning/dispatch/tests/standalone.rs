//! Compile the real skinning entry point without Bevy's asset server or pipeline cache.
use super::*;
use bevy::render::render_resource::{
    BindGroupLayout, RawComputePipelineDescriptor, ShaderModuleDescriptor, ShaderSource,
};
use wesl::{CompileOptions, resolver::VirtualResolver};

const MODULE: &str = "bevy_voxel_anim::shaders::formats::voxel8";

fn compile(masked: bool, decoder: Option<&str>) -> Result<String, String> {
    let mut resolver = VirtualResolver::new();
    let root: wesl::syntax::ModulePath = "bevy_voxel_anim::skin_centres".parse().unwrap();
    resolver.add_module(root.clone(), SKIN_CENTRES.into());
    if let Some(source) = decoder {
        resolver.add_module(MODULE.parse().unwrap(), source.into());
    }
    // Match Bevy's package imports and conditional compilation rules.
    let mut options = CompileOptions {
        visibility: false,
        ..default()
    };
    if masked {
        options
            .features
            .flags
            .insert("MASKED_SKINNING".into(), true.into());
    }
    wesl::compile(&root, &options, &resolver)
        .map(|module| module.syntax.to_string())
        .map_err(|err| err.diagnostic().render_plain())
}

#[test]
fn missing_decoder_names_the_module() {
    let error = compile(false, None).unwrap_err();
    assert!(error.contains(MODULE), "{error}");
}

#[test]
fn standalone_skinning_validates_both_binding_layouts() {
    for masked in [false, true] {
        let source = compile(masked, Some(DECODER)).unwrap();
        let module = naga::front::wgsl::parse_str(&source).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap();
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
    use crate::point_buffer::pack_points;
    use bevy_rwr_assets::VoxelPosition;

    let source = compile(false, Some(DECODER)).unwrap();
    let gpu = new_device();
    let device = &gpu.0;
    let shader = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("Standalone WESL skinning"),
        source: ShaderSource::Wgsl(source.into()),
    });
    let kernel = device.create_compute_pipeline(&RawComputePipelineDescriptor {
        label: Some("Standalone WESL skinning"),
        layout: None,
        module: &shader,
        entry_point: Some("skin_centres"),
        compilation_options: default(),
        cache: None,
    });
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
    let jobs = storage(bytemuck::bytes_of(&[0u32, 0, 1, 0]));
    let centres = storage(bytemuck::bytes_of(&Vec4::ZERO));
    let bindings = device.create_bind_group(
        "Standalone skinning",
        &BindGroupLayout::from(kernel.get_bind_group_layout(0)),
        &BindGroupEntries::sequential((
            points.as_entire_binding(),
            poses.as_entire_binding(),
            jobs.as_entire_binding(),
            centres.as_entire_binding(),
        )),
    );
    let mut encoder = device.create_command_encoder(&default());
    {
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(&kernel);
        pass.set_bind_group(0, &*bindings, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    gpu.1.submit([encoder.finish()]);
    let result: Vec4 = bytemuck::pod_read_unaligned(&read_buffer(&gpu, &centres));
    assert_eq!(result, Vec4::new(-253., 251., 4., 1.));
}
