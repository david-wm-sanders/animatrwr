//! Specialise the existing vertex path for coverage and ID replays.
use super::Character;
use bevy::{
    prelude::*,
    render::{
        render_resource::{
            BindGroupLayout, BindGroupLayoutDescriptor, BindGroupLayoutEntries,
            CachedRenderPipelineId, CompareFunction, ComputePipeline, PipelineCache,
            RawComputePipelineDescriptor, ShaderModuleDescriptor, ShaderSource, ShaderStages,
            TextureFormat, binding_types,
        },
        renderer::{RenderAdapter, RenderDevice},
    },
};

// Two visibility passes with independent storage for depth and ordered IDs.
pub(super) struct Visibility {
    pub(super) raster: ComputePipeline,
    pub(super) reduce: ComputePipeline,
    pub(super) compact: ComputePipeline,
    pub(super) visible: ComputePipeline,
}

impl Visibility {
    fn new(device: &RenderDevice) -> Self {
        let source = concat!(
            include_str!("../job.wgsl"),
            "\n",
            include_str!("../projection.wgsl"),
            "\n",
            include_str!("project.wgsl")
        );
        let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("7C.2"),
            source: ShaderSource::Wgsl(source.into()),
        });
        let build = |name: &str| {
            device.create_compute_pipeline(&RawComputePipelineDescriptor {
                label: Some(name),
                layout: None,
                module: &module,
                entry_point: Some(name),
                compilation_options: default(),
                cache: None,
            })
        };
        Self {
            raster: build("raster"),
            reduce: build("leftovers"),
            compact: super::compaction::pipeline(device),
            // Exact bitset comparisons require the original coverage rules.
            // A lower cutoff deliberately keeps extra points in the viewer.
            visible: super::visibility::pipeline(device, 127.0, false),
        }
    }
}

pub(super) struct Pipelines {
    pub(super) visibility: Visibility,
    pub(super) ids: [CachedRenderPipelineId; 2],
    pub(super) layout: BindGroupLayout,
    pub(super) scan: ComputePipeline,
    pub(super) redraw: Option<super::redraw::Pipelines>,
    _shader: Handle<Shader>,
}
impl Pipelines {
    pub(super) fn new(
        base: CachedRenderPipelineId,
        posed: Option<CachedRenderPipelineId>,
        device: &RenderDevice,
        adapter: &RenderAdapter,
        cache: &PipelineCache,
        server: &AssetServer,
    ) -> Self {
        let format = TextureFormat::R32Uint;
        let flags = adapter.get_texture_format_features(format);
        info!("Visibility probe adapter {:?}", adapter.get_info());
        assert!(
            flags.flags.sample_count_supported(4),
            "4× R32Uint required for the reference"
        );
        assert!(
            device.limits().max_storage_buffers_per_shader_stage >= 8,
            "probe requires eight compute storage bindings"
        );
        let layout = BindGroupLayoutDescriptor::new(
            "audit table",
            &BindGroupLayoutEntries::with_indices(
                ShaderStages::VERTEX,
                (
                    (
                        0,
                        binding_types::storage_buffer_read_only::<Character>(false),
                    ),
                    (
                        1,
                        binding_types::storage_buffer::<u32>(false)
                            .visibility(ShaderStages::FRAGMENT),
                    ),
                    (
                        2,
                        binding_types::storage_buffer::<u32>(false)
                            .visibility(ShaderStages::FRAGMENT),
                    ),
                ),
            ),
        );
        let shader: Handle<Shader> =
            server.load("embedded://bevy_voxel_anim/render/diagnostics/probe/owners.wesl");
        let ids = [true, false].map(|coverage| {
            let mut desc = cache.get_render_pipeline_descriptor(base).clone();
            assert_eq!(desc.multisample.count, 4);
            assert_eq!(
                desc.depth_stencil.as_ref().and_then(|s| s.depth_compare),
                Some(CompareFunction::GreaterEqual)
            );
            desc.layout[2] = layout.clone();
            desc.vertex.shader_defs.push("VISIBILITY_PROBE".into());
            let Some(fs) = &mut desc.fragment else {
                unreachable!("opaque billboards require a fragment stage")
            };
            fs.shader = shader.clone();
            fs.entry_point = Some("fragment".into());
            fs.targets = vec![Some(format.into())];
            if coverage {
                desc.depth_stencil = None;
                fs.shader_defs.push("COVERAGE".into());
            }
            cache.queue_render_pipeline(desc)
        });
        let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("scan owners"),
            source: ShaderSource::Wgsl(include_str!("scan.wgsl").into()),
        });
        let scan = device.create_compute_pipeline(&RawComputePipelineDescriptor {
            label: Some("scan all four samples"),
            layout: None,
            module: &module,
            entry_point: Some("scan"),
            compilation_options: default(),
            cache: None,
        });
        Self {
            visibility: Visibility::new(device),
            ids,
            layout: cache.get_bind_group_layout(&layout),
            scan,
            redraw: posed
                .map(|id| super::redraw::Pipelines::new(id, device, adapter, cache, &shader)),
            _shader: shader,
        }
    }
}
