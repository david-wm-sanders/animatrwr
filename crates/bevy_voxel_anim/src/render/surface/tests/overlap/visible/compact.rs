//! 7A. Winner addresses are in samples. Only byte counts depend on the format.
use super::*;
mod order;
pub(super) use crate::render::test_support::surface::DepthOwner;
pub(super) use order::Kernels;
pub(super) use visibility::{
    WinnerFormat,
    gather::fits as order_fits,
    shaders::{self as oit, shader_source},
};

pub(super) fn supported(limits: &WgpuLimits) -> bool {
    // Points, centres, jobs, compact input, slots, shaded audit output.
    limits.max_storage_buffers_per_shader_stage >= 6 && limits.max_bindings_per_bind_group >= 14
}

impl Frame<'_> {
    // Freeze extraction across both passes. Rebuild jobs from original draw
    // indices and group by point page again, even after atlas reuse. A slot
    // or point offset alone cannot identify the correct pose or point buffer.
    pub(super) fn compact_audit(&self, encoder: &mut CommandEncoder, output: &Buffer) {
        assert_eq!(self.scratch.format, WinnerFormat::DepthOwner);
        let device = self.world.resource::<RenderDevice>();
        assert!(supported(&device.limits()));
        let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("7A winner decode"),
            source: ShaderSource::Wgsl(shader_source().into()),
        });
        let side = self.scratch.pool.as_ref().map_or(1, |p| p.side);
        let pipeline = |entry| {
            device.create_compute_pipeline(&RawComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: PipelineCompilationOptions {
                    constants: &[("STORAGE_SIDE", f64::from(side))],
                    ..default()
                },
                cache: None,
            })
        };
        let gather = pipeline(if side == 1 {
            "gather_compact"
        } else {
            "gather_compact_tiles"
        });
        self.gather_with(encoder, &gather, Gather::Batched, None, None);
        let decode = pipeline("decode_compact");
        let indices = (0..self.layout.words.len()).collect::<Vec<_>>();
        self.dispatch_page(
            encoder,
            &decode,
            &decode.get_bind_group_layout(0).into(),
            gather::Operation::Decode(output),
            &indices,
            &mut GatherStats::default(),
        );
    }
}
