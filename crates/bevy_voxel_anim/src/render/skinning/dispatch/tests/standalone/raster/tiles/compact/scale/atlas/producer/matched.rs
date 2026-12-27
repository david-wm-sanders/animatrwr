//! Persistent, main-only bins for the matched consumer test. Both
//! consumers see the very same scatter, including its relative offsets.
use super::*;

struct Pass(ComputePipeline, BindGroup, UVec3);
impl Pass {
    fn run(&self, e: &mut wgpu::CommandEncoder) {
        dispatch(e, &self.0, &self.1, self.2);
    }
}

pub(crate) struct Prepared {
    cursors: Buffer,
    pub(crate) status: Buffer,
    pub(crate) data: [Buffer; 5],
    directory: Buffer,
    passes: [Pass; 4],
}

impl Prepared {
    pub(crate) fn new(
        gpu: &RenderResources,
        kernels: &Bins,
        size: UVec2,
        records: &Buffer,
    ) -> Self {
        let points = u32::try_from(records.size() / RECORD).unwrap();
        let [
            input,
            cursor_bytes,
            header_bytes,
            bases,
            status_bytes,
            id_bytes,
        ] = Bins::sizes(size, points, &gpu.0.limits()).unwrap();
        assert_eq!((input, status_bytes), (records.size(), 4));
        let [cursors, heads, sums, status, ids, paint] = [
            cursor_bytes,
            header_bytes,
            bases,
            status_bytes,
            id_bytes,
            20,
        ]
        .map(|bytes| storage(gpu, bytes));
        let region = Region {
            origin: UVec2::ZERO,
            extent: size.map(|n| n.div_ceil(SIDE)),
            base: 0,
            first: 0,
            count: points,
            actor: 0,
        };
        let directory = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("Matched bin bounds"),
            contents: bytemuck::bytes_of(&region),
            usage: BufferUsages::STORAGE,
        });
        let groups = UVec3::new(points.div_ceil(THREADS), 1, 1);
        let mut inputs = counter_inputs(records, &cursors, &status, &directory).to_vec();
        inputs.extend([(5, &heads), (8, &ids)]);
        let pass = |p: &ComputePipeline, bindings: &[(u32, &Buffer)], dims| {
            Pass(p.clone(), bind(gpu, p, bindings), dims)
        };
        let count = pass(&kernels.count, &inputs, groups);
        inputs.push((6, &sums));
        let passes = [
            count,
            pass(
                &kernels.local,
                &[(4, &cursors), (5, &heads), (6, &sums), (7, &status)],
                UVec3::new(u32::try_from(bases / 4).unwrap(), 1, 1),
            ),
            pass(
                &kernels.totals,
                &[(6, &sums), (7, &status), (8, &ids)],
                UVec3::ONE,
            ),
            pass(&kernels.scatter, &inputs, groups),
        ];
        Self {
            cursors,
            status,
            data: [records.clone(), heads, sums, ids, paint],
            directory,
            passes,
        }
    }

    pub(crate) fn run(&self, e: &mut wgpu::CommandEncoder) {
        e.clear_buffer(&self.cursors, 0, None);
        e.clear_buffer(&self.status, 0, None);
        for pass in &self.passes {
            pass.run(e);
        }
    }
}

fn storage(gpu: &RenderResources, size: u64) -> Buffer {
    gpu.0.create_buffer(&BufferDescriptor {
        label: Some("Matched producer"),
        size,
        usage: BufferUsages::COPY_DST | BufferUsages::STORAGE | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}

/// The stored control needs two dense scratch surfaces. Reuse this pair
/// across actors, copying the covered rows out before the next actor.
pub(crate) struct Dense {
    shade: ComputePipeline,
    contour: ComputePipeline,
    view: Buffer,
    raw: Buffer,
    pub(crate) saved: Buffer,
    depth: Buffer,
    dims: UVec3,
}

impl Dense {
    pub(crate) fn new(gpu: &RenderResources, size: UVec2) -> Self {
        let pixels = u64::from(size.element_product());
        assert_eq!(size % 8, UVec2::ZERO);
        Self {
            shade: kernel(
                gpu,
                DISTRIBUTE,
                "shade_candidates",
                Some("PACKED,LOCAL_OFFSETS,EARLY_SCENE"),
            ),
            contour: kernel(
                gpu,
                live::contours::SOURCE,
                "contours",
                Some("REJECT_EMPTY,RINGS"),
            ),
            view: Page::view(gpu, size),
            raw: storage(gpu, pixels * 32),
            saved: storage(gpu, pixels * 32),
            // Fixtures contain transparent panes only. Reverse-Z clear is zero.
            depth: storage(gpu, pixels * 16),
            dims: (size / 8).extend(1),
        }
    }

    pub(crate) fn actor(
        &self,
        gpu: &RenderResources,
        bins: &Prepared,
        jobs: &Buffer,
        points: &Buffer,
    ) -> Surface {
        let [records, heads, sums, ids, paint] = &bins.data;
        let shade = bind(
            gpu,
            &self.shade,
            &[
                (0, &self.view),
                (3, records),
                (5, heads),
                (6, sums),
                (8, ids),
                (9, &self.raw),
                (11, &bins.status),
                (16, &bins.directory),
                (17, &self.depth),
            ],
        );
        // The contour kernel expects the dimensions at byte zero. The
        // winner kernel reads them after the two matrices in Draw.
        let size = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("Contour dimensions"),
            contents: bytemuck::bytes_of(&[self.dims.x * 8, self.dims.y * 8, 0, 0]),
            usage: BufferUsages::UNIFORM,
        });
        let outline = bind(
            gpu,
            &self.contour,
            &[
                (0, &size),
                (1, jobs),
                (2, points),
                (3, paint),
                (4, &self.raw),
                (5, &self.saved),
                (6, heads),
                (16, &bins.directory),
                (17, &self.depth),
            ],
        );
        Surface {
            body: Pass(self.shade.clone(), shade, self.dims),
            contours: Pass(
                self.contour.clone(),
                outline,
                UVec3::new(self.dims.x.div_ceil(2), self.dims.y.div_ceil(2), 4),
            ),
        }
    }
}

pub(crate) struct Surface {
    body: Pass,
    contours: Pass,
}
impl Surface {
    pub(crate) fn shade(&self, e: &mut wgpu::CommandEncoder) {
        self.body.run(e);
    }
    pub(crate) fn outline(&self, e: &mut wgpu::CommandEncoder) {
        self.contours.run(e);
    }
}

/// Same dispatches and sizes, with four outputs bound into a single
/// replay buffer. The status and atomic cursors remain scratch.
pub(crate) struct Redirect([BindGroup; 4]);

impl Prepared {
    pub(crate) fn redirect(
        &self,
        gpu: &RenderResources,
        target: &Buffer,
        row: &[(u64, u64); 5],
    ) -> Redirect {
        let groups = std::array::from_fn(|i| {
            let slots: &[u32] = match i {
                0 => &[3, 4, 5, 7, 8, 16],
                1 => &[4, 5, 6, 7],
                2 => &[6, 7, 8],
                3 => &[3, 4, 5, 6, 7, 8, 16],
                _ => unreachable!(),
            };
            let entries: Vec<_> = slots
                .iter()
                .map(|&binding| {
                    let resource = match binding {
                        4 => self.cursors.as_entire_binding(),
                        7 => self.status.as_entire_binding(),
                        16 => self.directory.as_entire_binding(),
                        _ => {
                            let index = match binding {
                                3 => 0,
                                5 => 1,
                                6 => 2,
                                8 => 3,
                                _ => unreachable!(),
                            };
                            let (offset, len) = row[index];
                            assert_eq!(len, self.data[index].size());
                            wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                buffer: target,
                                offset,
                                size: std::num::NonZeroU64::new(len),
                            })
                        }
                    };
                    wgpu::BindGroupEntry { binding, resource }
                })
                .collect();
            gpu.0.create_bind_group(
                "Direct replay bins",
                &BindGroupLayout::from(self.passes[i].0.get_bind_group_layout(0)),
                &entries,
            )
        });
        Redirect(groups)
    }
    pub(crate) fn swap_target(&mut self, groups: &mut Redirect) {
        for (pass, group) in self.passes.iter_mut().zip(&mut groups.0) {
            std::mem::swap(&mut pass.1, group);
        }
    }
}
