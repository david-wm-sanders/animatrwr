//! Compact ordering for 7B and 6D. Two individually bound pages avoid requiring
//! descriptor indexing. Larger page sets must keep the shaded control.
use super::*;

pub(in super::super) fn fits(limits: &WgpuLimits, pages: usize, draws: usize) -> bool {
    (1..=2).contains(&pages)
        && draws > 0
        && limits.max_storage_buffers_per_shader_stage >= 8
        && limits.max_bindings_per_bind_group >= 15
        && (draws as u64)
            .checked_mul(size_of::<gather::Job>() as u64)
            .is_some_and(|bytes| {
                bytes
                    <= limits
                        .max_buffer_size
                        .min(limits.max_storage_buffer_binding_size)
            })
}

pub(in super::super) struct Kernels {
    pub gather: ComputePipeline,
    order: ComputePipeline,
    side: u32,
    scan: Scan,
}

impl Kernels {
    pub fn new(device: &RenderDevice, side: u32, scan: Scan, local_four: bool) -> Self {
        assert!(matches!(scan, Scan::Full | Scan::Tile16));
        assert!(fits(&device.limits(), 1, 1));
        let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("compact surface trial"),
            source: ShaderSource::Wgsl(shader_source().into()),
        });
        let pipeline = |entry| {
            device.create_compute_pipeline(&RawComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: PipelineCompilationOptions {
                    constants: &[
                        ("STORAGE_SIDE", f64::from(side)),
                        ("TILE_SIDE", f64::from(scan.side())),
                        ("LOCAL_FOUR", f64::from(local_four)),
                    ],
                    ..default()
                },
                cache: None,
            })
        };
        Self {
            gather: pipeline(if side == 1 {
                "gather_compact"
            } else {
                "gather_compact_tiles"
            }),
            order: pipeline("compose_compact"),
            side,
            scan,
        }
    }
}

impl Frame<'_> {
    pub(in super::super) fn order_compact(
        &self,
        encoder: &mut CommandEncoder,
        output: &Buffer,
        kernels: &Kernels,
        bins: Option<&tiles::Uploaded>,
    ) {
        assert_eq!(
            kernels.side,
            self.scratch.pool.as_ref().map_or(1, |p| p.side)
        );
        assert_eq!(kernels.scan == Scan::Tile16, bins.is_some());
        let kernel = &kernels.order;
        let group = self.order_bindings(kernel, output, bins);
        let groups = dispatch::groups(self.layout.size);
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(kernel);
        pass.set_bind_group(0, &*group, &[]);
        pass.dispatch_workgroups(groups.x, groups.y, 4);
    }

    pub(in super::super) fn order_bindings(
        &self,
        kernel: &ComputePipeline,
        output: &Buffer,
        bins: Option<&tiles::Uploaded>,
    ) -> BindGroup {
        assert_eq!(self.layout.format, WinnerFormat::DepthOwner);
        let world = self.world;
        let device = world.resource::<RenderDevice>();
        let route = world.resource::<Route>();
        let pages = world.resource::<RenderAssets<GpuShaderBuffer>>();
        let mut ids = Vec::new();
        let job = self.jobs();
        let jobs: Vec<_> = route
            .draws
            .iter()
            .enumerate()
            .map(|(i, &(draw, _))| {
                let key = gather::point_page(world, draw);
                if !ids.contains(&key) {
                    ids.push(key);
                }
                let mut words = job(i);
                words[1][7] = u32::from(key != ids[0]);
                words
            })
            .collect();
        assert!(
            fits(&device.limits(), ids.len(), jobs.len()),
            "compact order needs at most two point pages, eight storage bindings and one complete job table"
        );
        let points = |i: usize| &pages.get(ids[i]).unwrap().buffer;
        let (centres, _) = world.resource::<SkinningScratch>().posed_centres().unwrap();
        let depth = world
            .get::<ViewDepthStencilTexture>(route.view)
            .unwrap()
            .texture()
            .create_view(&default());
        let params = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("compact jobs in original draw order"),
            contents: bytemuck::cast_slice(&jobs),
            usage: BufferUsages::STORAGE,
        });
        let slots = self
            .scratch
            .pool
            .as_ref()
            .map_or(&self.scratch.rects, |p| &p.slots);
        let entries = DynamicBindGroupEntries::new_with_indices((
            (2, points(0).as_entire_binding()),
            (3, centres.as_entire_binding()),
            (6, &depth),
            (8, output.as_entire_binding()),
            (9, params.as_entire_binding()),
            (
                10,
                bins.map_or(&self.scratch.rects, |d| &d.buffer)
                    .as_entire_binding(),
            ),
            (11, slots.as_entire_binding()),
            (13, self.scratch.winners.as_entire_binding()),
            (14, points(ids.len() - 1).as_entire_binding()),
        ));
        device.create_bind_group(
            "compact sample ordering",
            &kernel.get_bind_group_layout(0).into(),
            &entries,
        )
    }
}

#[test]
fn require_complete_point_page_and_job_bindings() {
    let mut limits = WgpuLimits {
        max_storage_buffers_per_shader_stage: 8,
        max_bindings_per_bind_group: 15,
        max_storage_buffer_binding_size: 128,
        ..default()
    };
    assert!(fits(&limits, 2, 2));
    assert!(!fits(&limits, 3, 2));
    assert!(!fits(&limits, 1, 3));
    limits.max_storage_buffers_per_shader_stage = 7;
    assert!(!fits(&limits, 1, 1));
    limits.max_storage_buffers_per_shader_stage = 8;
    limits.max_bindings_per_bind_group = 14;
    assert!(!fits(&limits, 1, 1));
}
