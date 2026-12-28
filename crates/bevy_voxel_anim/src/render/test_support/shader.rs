//! CPU-only WESL compilation and per-entry-point reflection for renderer tests.
use bevy::render::{
    render_resource::{
        ComputePipeline, RawComputePipelineDescriptor, ShaderModuleDescriptor, ShaderSource,
    },
    settings::RenderResources,
};
use wesl::{CompileOptions, resolver::VirtualResolver};

pub(in crate::render) const DECODER_MODULE: &str = "bevy_voxel_anim::shaders::formats::voxel8";
pub(in crate::render) const DECODER: &str = include_str!("../../shaders/formats/voxel8.wesl");
pub(in crate::render) const SKIN_CENTRES: &str = include_str!("../../skin_centres.wesl");
pub(in crate::render) const SKINNING: &str = include_str!("../../shaders/animation/skinning.wesl");
pub(in crate::render) const CONTOURS: &str = include_str!("../../shaders/raster/contours.wesl");
pub(in crate::render) const ULTRA_CONTOURS: &str = "RINGS,REJECT_EMPTY,SINGLE_VIEW,VIEW_BATCH";

// Keep the original trial sources beside their callers. The paged comparison
// also imports Hit from trial::effects, so it still needs the resolver entry.
pub(in crate::render) mod trial {
    pub(in crate::render) const EFFECTS: &str = include_str!(
        "../skinning/dispatch/tests/standalone/raster/tiles/compact/surface/effects.wesl"
    );

    pub(in crate::render) fn contour_shader() -> String {
        let body = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/decision/lines.wgsl"
        ));
        let header = include_str!(
            "../skinning/dispatch/tests/standalone/raster/tiles/compact/surface/adapter.wgsl"
        );
        format!(
            "{header}\n{}",
            body.replace("textureDimensions(scene)", "extent")
        )
    }
}

pub(in crate::render) fn compile(
    entry: &str,
    feature: Option<&str>,
    decoder: Option<&str>,
) -> Result<String, String> {
    let mut resolver = VirtualResolver::new();
    let root: wesl::syntax::ModulePath = "bevy_voxel_anim::skin_centres".parse().unwrap();
    resolver.add_module(root.clone(), entry.into());
    for (path, source) in [
        ("bevy_voxel_anim::shaders::animation::skinning", SKINNING),
        (
            "bevy_voxel_anim::shaders::common::colour",
            include_str!("../../shaders/common/colour.wesl"),
        ),
        (
            "bevy_voxel_anim::shaders::raster::footprint",
            include_str!("../../shaders/raster/footprint.wesl"),
        ),
        (
            "bevy_voxel_anim::shaders::raster::candidate",
            include_str!("../../shaders/raster/candidate.wesl"),
        ),
        (
            "bevy_voxel_anim::shaders::raster::compact",
            include_str!("../../shaders/raster/compact.wesl"),
        ),
        (
            "bevy_voxel_anim::shaders::raster::atlas",
            include_str!("../../shaders/raster/atlas.wesl"),
        ),
        ("bevy_voxel_anim::trial::effects", trial::EFFECTS),
    ] {
        resolver.add_module(path.parse().unwrap(), source.into());
    }
    if let Some(source) = decoder {
        resolver.add_module(DECODER_MODULE.parse().unwrap(), source.into());
    }
    // Match Bevy's package imports and conditional compilation rules.
    let mut options = CompileOptions {
        visibility: false,
        ..Default::default()
    };
    for flag in feature.into_iter().flat_map(|flags| flags.split(',')) {
        options.features.flags.insert(flag.into(), true.into());
    }
    wesl::compile(&root, &options, &resolver)
        .map(|module| module.syntax.to_string())
        .map_err(|err| err.diagnostic().render_plain())
}

pub(in crate::render) fn validate(
    entry: &str,
    feature: Option<&str>,
) -> Result<naga::Module, String> {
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

// WESL can keep globals for other entry points (notably the hardware
// reference). Inspect the actual entry point rather than the whole module.
pub(in crate::render) fn kernel_bindings(module: &naga::Module, name: &str) -> Vec<u32> {
    let entry = module
        .entry_points
        .iter()
        .position(|e| e.name == name)
        .unwrap();
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(module)
    .unwrap();
    let mut bindings: Vec<_> = module
        .global_variables
        .iter()
        .filter(|(id, _)| !info.get_entry_point(entry)[*id].is_empty())
        .filter_map(|(_, var)| var.binding.as_ref().map(|b| b.binding))
        .collect();
    bindings.sort_unstable();
    bindings
}

pub(in crate::render) fn kernel(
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
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        })
}
