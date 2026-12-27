//! Bin a full-view, main-only projection for replay. Use the atlas kernels
//! and relative headers without constructing a shading page or a Stream.
use super::*;
pub(crate) mod matched;

pub(crate) struct Bins {
    count: ComputePipeline,
    local: ComputePipeline,
    totals: ComputePipeline,
    scatter: ComputePipeline,
}

impl Bins {
    pub(crate) fn new(gpu: &RenderResources) -> Self {
        Self {
            count: kernel(gpu, ATLAS, "count_actor_tiles", Some("MAIN_ONLY")),
            local: kernel(gpu, SOURCE, ENTRIES[SCAN], None),
            totals: kernel(gpu, SOURCE, ENTRIES[TOTALS], None),
            scatter: kernel(
                gpu,
                ATLAS,
                "fill_actor_tiles",
                Some("MAIN_ONLY,LOCAL_OFFSETS"),
            ),
        }
    }

    // Same capacity as Plan::reserve_close_up. A failed prefix sum invalidates
    // the whole view before the compositor can read incomplete indices.
    pub(crate) fn sizes(size: UVec2, points: u32, limits: &wgpu::Limits) -> Option<[u64; 6]> {
        let span = size.map(|n| n.div_ceil(SIDE));
        let tiles = span.x.checked_mul(span.y)?;
        let groups = limits.max_compute_workgroups_per_dimension;
        if tiles.div_ceil(BLOCK).max(points.div_ceil(THREADS)) > groups {
            return None;
        }
        budget(
            tiles,
            points,
            points.checked_mul(64)?,
            limits
                .max_buffer_size
                .min(limits.max_storage_buffer_binding_size),
        )
    }

    pub(crate) fn encode(
        &self,
        gpu: &RenderResources,
        encoder: &mut wgpu::CommandEncoder,
        size: UVec2,
        records: &Buffer,
        status: &Buffer,
    ) -> [Buffer; 3] {
        let points = u32::try_from(records.size() / RECORD).unwrap();
        let [
            record_bytes,
            cursor_bytes,
            header_bytes,
            sum_bytes,
            status_bytes,
            id_bytes,
        ] = Self::sizes(size, points, &gpu.0.limits()).unwrap();
        assert_eq!(
            (records.size(), status.size()),
            (record_bytes, status_bytes)
        );
        let [cursors, heads, sums, ids] =
            [cursor_bytes, header_bytes, sum_bytes, id_bytes].map(|bytes| {
                gpu.0.create_buffer(&BufferDescriptor {
                    label: Some("On-demand bins"),
                    size: bytes,
                    usage: BufferUsages::COPY_SRC | BufferUsages::STORAGE,
                    mapped_at_creation: false,
                })
            });
        let region = Region {
            origin: UVec2::ZERO,
            extent: size.map(|n| n.div_ceil(SIDE)),
            base: 0,
            first: 0,
            count: points,
            actor: 0,
        };
        let directory = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("On-demand bin bounds"),
            contents: bytemuck::bytes_of(&region),
            usage: BufferUsages::STORAGE,
        });
        // Fresh buffers start at zero. The local scan resets cursors for scatter.
        let groups = UVec3::new(points.div_ceil(THREADS), 1, 1);
        let mut bindings = counter_inputs(records, &cursors, status, &directory).to_vec();
        bindings.extend([(5, &heads), (8, &ids)]);
        let pass =
            |e: &mut wgpu::CommandEncoder,
             pipeline: &ComputePipeline,
             inputs: &[(u32, &Buffer)],
             grid| dispatch(e, pipeline, &bind(gpu, pipeline, inputs), grid);
        pass(encoder, &self.count, &bindings, groups);
        pass(
            encoder,
            &self.local,
            &[(4, &cursors), (5, &heads), (6, &sums), (7, status)],
            UVec3::new(u32::try_from(sum_bytes / 4).unwrap(), 1, 1),
        );
        pass(
            encoder,
            &self.totals,
            &[(6, &sums), (7, status), (8, &ids)],
            UVec3::ONE,
        );
        bindings.push((6, &sums));
        pass(encoder, &self.scatter, &bindings, groups);
        [heads, sums, ids]
    }
}

#[test]
fn admission_checks_bin_allocations_independently_of_surface_size() {
    let limits = wgpu::Limits::default();
    let size = UVec2::new(3840, 2160);
    let [_, _, headers, bases, _, _] = Bins::sizes(size, 1923, &limits).unwrap();
    assert_eq!(headers, 480 * 270 * 8);
    assert_eq!(bases, (480_u64 * 270).div_ceil(256) * 4);
    assert!(Bins::sizes(size, u32::MAX, &limits).is_none());
    assert!(Bins::sizes(UVec2::ZERO, 1, &limits).is_none());
}
