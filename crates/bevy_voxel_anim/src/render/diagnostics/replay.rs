//! Private targets and synchronous readback for one requested comparison.
use super::{CharacterDraw, Frame, HEADER, MSAA, Replay, VisibilityProbe};
use bevy::{
    prelude::default,
    render::render_resource::{
        BindGroup, BindGroupEntries, BindGroupLayout, Buffer, BufferDescriptor,
        BufferInitDescriptor, BufferUsages, Extent3d, LoadOp, MapMode, Operations, PollType,
        RenderPassColorAttachment, RenderPassDepthStencilAttachment, RenderPassDescriptor, StoreOp,
        TextureDescriptor, TextureDimension, TextureFormat, TextureUsages,
    },
};

struct Output {
    summary: Buffer,
    depth: Buffer,
    ranks: Buffer,
    zref: Buffer,
    conservative: Buffer,
}

impl Replay<'_> {
    fn prepare(
        &self,
        req: &VisibilityProbe,
        output: &Output,
        jobs: &[[u32; 4]],
        samples: &Buffer,
    ) -> [BindGroup; 2] {
        let Self {
            view,
            device,
            pipelines: p,
            rows,
            centres,
            ..
        } = *self;
        let tile = req.tile;
        let world = view.world_from_view.to_matrix();
        let clip = view
            .clip_from_world
            .unwrap_or_else(|| view.clip_from_view * world.inverse());
        let jobs_buf = device.create_buffer_with_data(&BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(jobs),
            usage: BufferUsages::STORAGE,
        });
        let raster = &p.visibility.raster;
        let layout = BindGroupLayout::from(raster.get_bind_group_layout(0));
        [0u32, 1].map(|id| {
            let mut camera = [0u32; 36];
            camera[..32].copy_from_slice(bytemuck::cast_slice(&[
                clip.to_cols_array(),
                world.to_cols_array(),
            ]));
            camera[32..].copy_from_slice(&[req.size.x, req.size.y, tile, id]);
            let params = device.create_buffer_with_data(&BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(&camera),
                usage: BufferUsages::UNIFORM,
            });
            device.create_bind_group(
                "visibility",
                &layout,
                &BindGroupEntries::sequential((
                    params.as_entire_binding(),
                    rows.as_entire_binding(),
                    centres.as_entire_binding(),
                    jobs_buf.as_entire_binding(),
                    output.summary.as_entire_binding(),
                    output.depth.as_entire_binding(),
                    output.ranks.as_entire_binding(),
                    samples.as_entire_binding(),
                    output.conservative.as_entire_binding(),
                )),
            )
        })
    }
    // The first 512 words are per-slot offsets. The counters and tile settings
    // occupy the next 16 words. Each point has one tile per layer thereafter.
    fn jobs(&self, tile: u32) -> (Vec<[u32; 4]>, Buffer) {
        let Self {
            ranges,
            draws,
            device,
            queue,
            ..
        } = *self;
        let mut header = [0u32; HEADER];
        header[512] = tile;
        header[519] = tile * tile / 8;
        let mut size = 528u32;
        let jobs: Vec<[u32; 4]> = draws
            .iter()
            .map(|d| {
                let range = &ranges[d.slot as usize];
                assert_eq!(range.len(), d.count as usize / 6);
                header[d.slot as usize] = size;
                let job = [d.slot, d.count / 6, range.start, size];
                let Some(end) = size.checked_add(header[519] * 2 * (d.count / 6)) else {
                    unreachable!("diagnostic storage capacity exceeded")
                };
                size = end;
                job
            })
            .collect();
        let bytes = u64::from(size) * 4;
        let limits = device.limits();
        assert!(
            bytes
                <= limits
                    .max_buffer_size
                    .min(limits.max_storage_buffer_binding_size),
            "coverage ledger needs {bytes} bytes"
        );
        let ledger = device.create_buffer(&BufferDescriptor {
            label: Some("Per-sample coverage"),
            size: bytes,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        queue.write_buffer(&ledger, 0, bytemuck::cast_slice(&header));

        (jobs, ledger)
    }
    fn reference(
        &self,
        req: &VisibilityProbe,
        enc: &mut bevy::render::render_resource::CommandEncoder,
        rows: &BindGroup,
        winners: &Buffer,
        samples: &Buffer,
        zref: &Buffer,
    ) {
        let Self {
            device,
            pipelines: p,
            coverage,
            owners,
            draws,
            group,
            ..
        } = *self;
        let texture = |format| {
            device
                .create_texture(&TextureDescriptor {
                    label: None,
                    size: Extent3d {
                        width: req.size.x,
                        height: req.size.y,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 4,
                    dimension: TextureDimension::D2,
                    format,
                    usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&default())
        };
        let ids = texture(TextureFormat::R32Uint);
        let depth = texture(bevy::core_pipeline::core_3d::CORE_3D_DEPTH_FORMAT);

        for (pipe, test) in [(coverage, false), (owners, true)] {
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &ids,
                    resolve_target: None,
                    depth_slice: None,
                    ops: Operations {
                        load: LoadOp::Clear(default()),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: test.then_some(RenderPassDepthStencilAttachment {
                    view: &depth,
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(0.),
                        store: StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..default()
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &*group.main, &group.main_offsets);
            pass.set_bind_group(1, &*group.binding_array, &[]);
            pass.set_bind_group(2, &**rows, &[]);
            for d in draws {
                pass.set_bind_group(3, &**d.group, &[]);
                pass.set_index_buffer(*d.index.slice(..), d.format);
                pass.draw_indexed(0..d.count, 0, d.instances.clone());
            }
        }
        let scan_layout = BindGroupLayout::from(p.scan.get_bind_group_layout(0));
        let scan_group = device.create_bind_group(
            "scan",
            &scan_layout,
            &BindGroupEntries::sequential((
                &ids,
                winners.as_entire_binding(),
                samples.as_entire_binding(),
                &depth,
                zref.as_entire_binding(),
            )),
        );
        {
            let mut pass = enc.begin_compute_pass(&default());
            pass.set_pipeline(&p.scan);
            pass.set_bind_group(0, &*scan_group, &[]);
            pass.dispatch_workgroups(req.size.x.div_ceil(8), req.size.y.div_ceil(8), 1);
        }
    }

    fn mask_layout(&self, pixels: usize, jobs: &[[u32; 4]]) -> (usize, usize) {
        // The three inset depth planes stay on the GPU. Only the point
        // masks after them need to cross back for the per-character audit.
        let planes = 3 * pixels * MSAA;
        let points = jobs
            .iter()
            .map(|&[_, count, start, _]| (start + count) as usize)
            .max()
            .unwrap_or_default();
        let limits = self.device.limits();
        assert!(
            (planes + points) as u64 * 4
                <= limits
                    .max_storage_buffer_binding_size
                    .min(limits.max_buffer_size),
            "conservative probe exceeds storage binding capacity"
        );
        (planes, points)
    }

    pub(super) fn capture(&self, req: &VisibilityProbe) -> Frame {
        let Self {
            draws,
            device,
            queue,
            rows,
            pipelines: p,
            ..
        } = *self;
        let pixels = (req.size.x * req.size.y) as usize;
        let words = (draws.iter().map(|d| d.slot).max().unwrap_or_default() as usize + 1) * 1024;
        let buf = |size: usize, usage| {
            device.create_buffer(&BufferDescriptor {
                label: None,
                size: size as u64 * 4,
                usage,
                mapped_at_creation: false,
            })
        };
        let alloc = |size| buf(size, BufferUsages::STORAGE | BufferUsages::COPY_SRC);
        let covered = alloc(words);
        let winners = alloc(words);
        let samples = alloc(pixels * 4);

        let (jobs, ledger) = self.jobs(req.tile);
        let (planes, points) = self.mask_layout(pixels, &jobs);
        let output = Output {
            conservative: alloc(planes + points),
            summary: ledger,
            depth: alloc(pixels * 4),
            ranks: alloc(pixels * 4),
            zref: alloc(pixels * 4),
        };
        let results = buf(
            words * 2 + pixels * 16 + HEADER + points,
            BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        );
        let rows = device.create_bind_group(
            "audit rows",
            &p.layout,
            &BindGroupEntries::sequential((
                rows.as_entire_binding(),
                covered.as_entire_binding(),
                output.summary.as_entire_binding(),
            )),
        );

        let groups = self.prepare(req, &output, &jobs, &samples);
        let mut enc = device.create_command_encoder(&default());
        self.reference(req, &mut enc, &rows, &winners, &samples, &output.zref);
        let raster = &p.visibility.raster;
        let mut offset = 0;
        for buffer in [&covered, &winners, &samples] {
            enc.copy_buffer_to_buffer(buffer, 0, &results, offset, buffer.size());
            offset += buffer.size();
        }
        for g in &groups {
            let mut pass = enc.begin_compute_pass(&default());
            pass.set_pipeline(raster);
            pass.set_bind_group(0, &**g, &[]);
            pass.dispatch_workgroups(
                jobs.iter()
                    .map(|job| job[1])
                    .max()
                    .unwrap_or_default()
                    .div_ceil(128),
                u32::try_from(jobs.len()).unwrap_or_default() * 2,
                1,
            );
        }
        {
            let reduce = &p.visibility.reduce;
            let layout = BindGroupLayout::from(reduce.get_bind_group_layout(0));
            let g = device.create_bind_group(
                "remaining",
                &layout,
                &BindGroupEntries::with_indices(((4, output.summary.as_entire_binding()),)),
            );
            let mut pass = enc.begin_compute_pass(&default());
            pass.set_pipeline(reduce);
            pass.set_bind_group(0, &*g, &[]);
            pass.dispatch_workgroups(1024, 1, 1);
        }
        enc.copy_buffer_to_buffer(&output.summary, 0, &results, offset, 528 * 4);
        offset += 528 * 4;
        for buffer in [&output.depth, &output.ranks, &output.zref] {
            enc.copy_buffer_to_buffer(buffer, 0, &results, offset, buffer.size());
            offset += buffer.size();
        }
        enc.copy_buffer_to_buffer(
            &output.conservative,
            planes as u64 * 4,
            &results,
            offset,
            points as u64 * 4,
        );
        queue.submit([enc.finish()]);
        self.readback(&results, words, pixels)
    }

    fn readback(&self, results: &Buffer, words: usize, pixels: usize) -> Frame {
        let Self { device, draws, .. } = *self;
        let slice = results.slice(..);
        slice.map_async(MapMode::Read, |r| {
            assert!(r.is_ok(), "probe map failed: {r:?}");
        });
        assert!(
            device.poll(PollType::wait_indefinitely()).is_ok(),
            "probe poll failed"
        );
        let Ok(raw) = slice.get_mapped_range() else {
            unreachable!("probe readback failed")
        };
        let data: &[u32] = bytemuck::cast_slice(&raw);
        let (cov, rest) = data.split_at(words);
        let (wins, rest) = rest.split_at(words);
        let (owners, extra) = rest.split_at(pixels * 4);

        let (header, rest) = extra.split_at(HEADER);
        assert_eq!(header[513], 0, "reference address aliasing");
        assert_eq!(header[514], 0, "footprint larger than diagnostic tile");
        let (depths, rest) = rest.split_at(pixels * MSAA);
        let (ranks, rest) = rest.split_at(pixels * MSAA);
        let (reference_depths, masks) = rest.split_at(pixels * MSAA);
        Frame {
            draws: draws
                .iter()
                .map(|d| CharacterDraw {
                    slot: d.slot,
                    entity: d.entity,
                    points: d.count / 6,
                    candidates: {
                        let range = &self.ranges[d.slot as usize];
                        masks[range.start as usize..range.end as usize].to_vec()
                    },
                })
                .collect(),
            coverage: cov.to_vec(),
            winners: wins.to_vec(),
            reference: owners.to_vec(),
            hits: [header[520], header[521]],
            extra: [header[515], header[516]],
            missed: [header[517], header[518]],
            depths: depths.to_vec(),
            ranks: ranks.to_vec(),
            reference_depths: reference_depths.to_vec(),
        }
    }
}
