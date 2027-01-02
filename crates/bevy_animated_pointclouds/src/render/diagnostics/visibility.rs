//! Live and benchmark views store masks immediately after the depth plane.
//! The offline redraw uses the same kernel with extra diagnostic planes.
use super::compaction::{Compaction, Job};
use bevy::{
    prelude::*,
    render::{
        diagnostic::{DiagnosticsRecorder, RecordDiagnostics},
        render_resource::{
            BindGroupEntries, BindGroupLayout, Buffer, BufferInitDescriptor, BufferUsages,
            CommandEncoder, ComputePipeline, PipelineCompilationOptions,
            RawComputePipelineDescriptor, ShaderModuleDescriptor, ShaderSource,
        },
        renderer::RenderDevice,
        view::ExtractedView,
    },
};

// Only the offline feature exposes this resource to the host.
/// Optional render-world settings for the headless camera sweep. Insert
/// before GPU initialisation. Leave absent for the viewer and normal timings.
#[derive(Resource, Clone, Copy)]
pub struct VisibilitySweep {
    /// Maximum tested billboard width or height in physical pixels.
    pub cutoff_px: u8,
    /// Adds atomic counters and readback. Never time this variant.
    pub count_work: bool,
}

// The dispatch, shader row decoding, indirect instance count and delayed
// readback must all describe the same layers for this view.
pub struct Kernels {
    visible: ComputePipeline,
    pub scan: ComputePipeline,
    pub layers: u32,
}

impl Kernels {
    pub fn new(device: &RenderDevice, cutoff_px: f64, count_work: bool, layers: u32) -> Self {
        assert!(matches!(layers, 1 | 2));
        Self {
            visible: pipeline(device, cutoff_px, count_work, layers),
            scan: super::compaction::layer_pipeline(device, layers),
            layers,
        }
    }
}

fn pipeline(
    device: &RenderDevice,
    cutoff_px: f64,
    count_work: bool,
    layers: u32,
) -> ComputePipeline {
    let source = concat!(
        include_str!("job.wgsl"),
        "\n",
        include_str!("projection.wgsl"),
        "\n",
        include_str!("visible.wgsl")
    );
    let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("Conservative voxel visibility"),
        source: ShaderSource::Wgsl(source.into()),
    });
    device.create_compute_pipeline(&RawComputePipelineDescriptor {
        label: Some("Conservative voxel visibility"),
        layout: None,
        module: &module,
        entry_point: Some("visible"),
        compilation_options: PipelineCompilationOptions {
            constants: &[
                ("VISIBILITY_CUTOFF_PX", cutoff_px),
                ("COUNT_WORK", f64::from(count_work)),
                ("LAYERS", f64::from(layers)),
            ],
            ..default()
        },
        cache: None,
    })
}

pub(in crate::render) fn camera(
    view: &ExtractedView,
    size: UVec2,
    tile: u32,
    id: u32,
) -> [u32; 36] {
    let world = view.world_from_view.to_matrix();
    let clip = view
        .clip_from_world
        .unwrap_or_else(|| view.clip_from_view * world.inverse());
    let mut camera = [0u32; 36];
    camera[..32].copy_from_slice(bytemuck::cast_slice(&[
        clip.to_cols_array(),
        world.to_cols_array(),
    ]));
    camera[32..].copy_from_slice(&[size.x, size.y, tile, id]);
    camera
}

pub struct Dispatch<'a> {
    pub device: &'a RenderDevice,
    pub view: &'a ExtractedView,
    pub rows: &'a Buffer,
    pub centres: &'a Buffer,
    pub scratch: &'a Buffer,
    pub compact: &'a Compaction,
}

impl Dispatch<'_> {
    pub fn record_compacted(
        &self,
        kernels: &Kernels,
        jobs: &[Job],
        recorder: Option<&DiagnosticsRecorder>,
    ) -> CommandEncoder {
        let mut enc = self.device.create_command_encoder(&default());
        let clear = recorder.time_span(&mut enc, "voxel_clear");
        enc.clear_buffer(self.scratch, 0, None);
        clear.end(&mut enc);
        self.record(&mut enc, kernels, jobs, recorder);
        let scan_time = recorder.time_span(&mut enc, "voxel_scan");
        self.compact
            .dispatch(self.device, &mut enc, &kernels.scan, self.scratch);
        scan_time.end(&mut enc);
        enc
    }

    pub fn record(
        &self,
        enc: &mut CommandEncoder,
        kernels: &Kernels,
        jobs: &[Job],
        recorder: Option<&DiagnosticsRecorder>,
    ) {
        let layout = BindGroupLayout::from(kernels.visible.get_bind_group_layout(0));
        let groups = [0, 1].map(|id| {
            let params = self.device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("Voxel visibility camera"),
                contents: bytemuck::cast_slice(&camera(self.view, self.view.viewport.zw(), 0, id)),
                usage: BufferUsages::UNIFORM,
            });
            self.device.create_bind_group(
                "Voxel visibility",
                &layout,
                &BindGroupEntries::sequential((
                    params.as_entire_binding(),
                    self.rows.as_entire_binding(),
                    self.centres.as_entire_binding(),
                    self.compact.jobs.as_entire_binding(),
                    self.scratch.as_entire_binding(),
                )),
            )
        });
        let width = jobs
            .iter()
            .map(|job| job.count)
            .max()
            .unwrap_or_default()
            .div_ceil(128);
        let height = u32::try_from(jobs.len()).unwrap_or_default() * kernels.layers;
        let mut pass = enc.begin_compute_pass(&default());
        pass.set_pipeline(&kernels.visible);
        for (group, label) in groups.iter().zip(["voxel_depth", "voxel_mask"]) {
            let span = recorder.time_span(&mut pass, label);
            pass.set_bind_group(0, &**group, &[]);
            pass.dispatch_workgroups(width, height, 1);
            span.end(&mut pass);
        }
    }
}
