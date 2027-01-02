//! Ordered point remaps and indexed indirect commands for both billboard layers.
use bevy::prelude::default;
use bevy::render::{
    render_resource::{
        BindGroupEntries, BindGroupLayout, Buffer, BufferDescriptor, BufferInitDescriptor,
        BufferUsages, CommandEncoder, ComputePipeline, DrawIndexedIndirectArgs,
        RawComputePipelineDescriptor, ShaderModuleDescriptor, ShaderSource,
    },
    renderer::RenderDevice,
};

pub(super) const COMMAND_WORDS: usize = size_of::<DrawIndexedIndirectArgs>() / size_of::<u32>();

/// Mirrors job.wgsl. Both compute passes read the same immutable job table.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Job {
    pub slot: u32,
    pub count: u32,
    pub centre_start: u32,
    pub coverage_start: u32,
    pub mask_start: u32,
}

pub(crate) fn layer_pipeline(device: &RenderDevice, layers: u32) -> ComputePipeline {
    let source = concat!(include_str!("job.wgsl"), "\n", include_str!("compact.wgsl"));
    let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("Compact visible points"),
        source: ShaderSource::Wgsl(source.into()),
    });
    device.create_compute_pipeline(&RawComputePipelineDescriptor {
        label: Some("Compact visible points"),
        layout: None,
        module: &module,
        entry_point: Some("compact"),
        compilation_options: bevy::render::render_resource::PipelineCompilationOptions {
            constants: &[("LAYERS", f64::from(layers))],
            ..default()
        },
        cache: None,
    })
}

pub struct Compaction {
    pub jobs: Buffer,
    pub remap: Buffer,
    pub commands: Buffer,
    draws: u32,
}

impl Compaction {
    pub fn new(device: &RenderDevice, jobs: &[Job], capacity: usize) -> Self {
        let output = |label, words: usize, usage| {
            device.create_buffer(&BufferDescriptor {
                label: Some(label),
                size: words as u64 * 4,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | usage,
                mapped_at_creation: false,
            })
        };
        assert!(!jobs.is_empty() && jobs.len() <= super::MAX_DRAWS as usize);
        Self {
            jobs: device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("Visibility and compaction jobs"),
                contents: bytemuck::cast_slice(jobs),
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            }),
            remap: output("Local point indices", capacity, BufferUsages::empty()),
            commands: output(
                "Compacted voxel draw commands",
                jobs.len() * COMMAND_WORDS,
                BufferUsages::INDIRECT,
            ),
            draws: u32::try_from(jobs.len()).unwrap_or_default(),
        }
    }

    /// Reuse all three allocations while the current prefix fits. The
    /// shader rewrites every live command, including zero-index entries.
    pub fn refresh(
        &mut self,
        device: &RenderDevice,
        queue: &bevy::render::renderer::RenderQueue,
        jobs: &[Job],
        capacity: usize,
    ) {
        let bytes = bytemuck::cast_slice(jobs);
        if bytes.len() as u64 > self.jobs.size() || capacity as u64 * 4 > self.remap.size() {
            *self = Self::new(device, jobs, capacity);
        } else {
            self.draws = u32::try_from(jobs.len()).unwrap_or_default();
            queue.write_buffer(&self.jobs, 0, bytes);
        }
    }

    pub fn dispatch(
        &self,
        device: &RenderDevice,
        enc: &mut CommandEncoder,
        pipeline: &ComputePipeline,
        masks: &Buffer,
    ) {
        let layout = BindGroupLayout::from(pipeline.get_bind_group_layout(0));
        let group = device.create_bind_group(
            "Compact points and emit commands",
            &layout,
            &BindGroupEntries::sequential((
                self.jobs.as_entire_binding(),
                masks.as_entire_binding(),
                self.remap.as_entire_binding(),
                self.commands.as_entire_binding(),
            )),
        );
        let mut pass = enc.begin_compute_pass(&default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &*group, &[]);
        pass.dispatch_workgroups(self.draws, 1, 1);
    }
}

// Audit in original local point order. The tenth candidate bit is margin
// 1/256 px (second group of six) and 4 ULPs (fourth depth allowance).
#[cfg(feature = "visibility-probe")]
pub(super) fn verify(
    slot: u32,
    candidates: &[u32],
    bits: &[u32],
    remap: &[u32],
    command: &[u32],
) -> u32 {
    if let Some(&last) = bits.last() {
        let used = candidates.len() % 32;
        assert!(
            used == 0 || last >> used == 0,
            "non-zero mask padding for slot {slot}"
        );
    }
    let mut count = 0u32;
    for (point, &mask) in candidates.iter().enumerate() {
        let visible = mask & (1 << 9) != 0;
        assert_eq!(
            bits[point / 32] & (1 << (point % 32)) != 0,
            visible,
            "wrong visibility for slot {slot} point {point}"
        );
        if visible {
            assert_eq!(
                remap[count as usize] as usize, point,
                "wrong remap for slot {slot}"
            );
            count += 1;
        }
    }
    assert_eq!(
        command,
        [6 * count, 2, 0, 0, 2 * slot],
        "wrong command for slot {slot}"
    );
    // These diagnostic remaps are fresh for each view. Even a partial
    // final batch must leave all words beyond the live prefix untouched.
    assert!(remap[count as usize..].iter().all(|&word| word == 0));
    count
}

#[cfg(test)]
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/render/diagnostics/compaction/fixtures.rs"
));
