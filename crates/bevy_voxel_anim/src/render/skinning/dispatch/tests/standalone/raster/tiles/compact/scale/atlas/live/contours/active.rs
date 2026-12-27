//! Build one GPU work list for the current page and all four MSAA lanes.
use super::*;

pub(in super::super) struct List {
    pub(super) blocks: Buffer,
    pub(super) args: Buffer,
    pub(in super::super) pipeline: ComputePipeline,
    pub(in super::super) group: BindGroup,
}

impl List {
    pub(super) fn new(gpu: &RenderResources, page: &Page) -> Self {
        let pipeline = kernel(gpu, SOURCE, "list_blocks", Some("BUILD_LIST"));
        let blocks = gpu.0.create_buffer(&BufferDescriptor {
            label: Some("Active actor contour blocks"),
            size: scratch(&page.layout) - 12,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let args = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("Contour dispatch dimensions"),
            contents: bytemuck::bytes_of(&[0u32, 4, 1]),
            usage: BufferUsages::STORAGE
                | BufferUsages::INDIRECT
                | BufferUsages::COPY_DST
                | BufferUsages::COPY_SRC,
        });
        let group = Self::bindings(gpu, &pipeline, page, &blocks, &args);
        Self {
            blocks,
            args,
            pipeline,
            group,
        }
    }

    fn bindings(
        gpu: &RenderResources,
        pipeline: &ComputePipeline,
        page: &Page,
        blocks: &Buffer,
        args: &Buffer,
    ) -> BindGroup {
        bind(
            gpu,
            pipeline,
            &[
                (6, &page.headers),
                (7, blocks),
                (8, args),
                (16, &page.directory),
            ],
        )
    }

    pub(in super::super) fn grouped(
        &self,
        gpu: &RenderResources,
        page: &Page,
    ) -> (ComputePipeline, BindGroup) {
        let pipeline = kernel(gpu, SOURCE, "list_blocks", Some("BUILD_LIST,WAVE_LIST"));
        let group = Self::bindings(gpu, &pipeline, page, &self.blocks, &self.args);
        (pipeline, group)
    }

    pub(super) fn build(&self, e: &mut wgpu::CommandEncoder, dims: UVec3) {
        e.clear_buffer(&self.args, 0, Some(4));
        // One 8 x 8 group searches 16 x 16 tiles for one actor.
        dispatch(
            e,
            &self.pipeline,
            &self.group,
            UVec3::new(dims.x.div_ceil(16), dims.y.div_ceil(16), dims.z / 4),
        );
    }

    // Pilot only. Append order can vary between runs.
    pub(in super::super) fn verify(&self, gpu: &RenderResources, mut expected: Vec<[u32; 2]>) {
        assert_eq!(
            words(gpu, &self.args),
            [u32::try_from(expected.len()).unwrap(), 4, 1]
        );
        let data = words(gpu, &self.blocks);
        let mut actual = data.as_chunks::<2>().0[..expected.len()].to_vec();
        actual.sort_unstable();
        expected.sort_unstable();
        assert_eq!(actual, expected);
    }
}
