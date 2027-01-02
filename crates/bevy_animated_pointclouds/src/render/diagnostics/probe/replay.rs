//! Private targets and synchronous readback for one requested comparison.
use super::{
    CharacterDraw, Frame, HEADER, MSAA, Replay, VisibilityProbe,
    compaction::{self, COMMAND_WORDS, Compaction, Job},
};
use bevy::render::renderer::RenderDevice;
use bevy::{
    prelude::default,
    render::render_resource::{
        BindGroup, BindGroupEntries, BindGroupLayout, Buffer, BufferDescriptor,
        BufferInitDescriptor, BufferUsages, Extent3d, LoadOp, MapMode, Operations, PollType,
        RenderPassColorAttachment, RenderPassDepthStencilAttachment, RenderPassDescriptor, StoreOp,
        TextureDescriptor, TextureDimension, TextureFormat, TextureUsages,
    },
};

fn word_buffer(device: &RenderDevice, words: usize, usage: BufferUsages) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: None,
        size: words as u64 * 4,
        usage,
        mapped_at_creation: false,
    })
}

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
        jobs_buf: &Buffer,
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
        let raster = &p.visibility.raster;
        let layout = BindGroupLayout::from(raster.get_bind_group_layout(0));
        [0u32, 1].map(|id| {
            let camera = super::visibility::camera(view, req.size, tile, id);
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
    fn jobs(&self, tile: u32, first_mask: usize) -> (Vec<Job>, Buffer, usize) {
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
        let Ok(mut mask_start) = u32::try_from(first_mask) else {
            unreachable!("diagnostic mask address exceeds u32")
        };
        let jobs: Vec<Job> = draws
            .iter()
            .map(|d| {
                let range = &ranges[d.slot as usize];
                assert_eq!(range.len(), d.count as usize / 6);
                header[d.slot as usize] = size;
                let job = Job {
                    slot: d.slot,
                    count: d.count / 6,
                    centre_start: range.start,
                    coverage_start: size,
                    mask_start,
                };
                mask_start += job.count.div_ceil(32);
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

        let scratch = mask_start as usize;
        assert!(
            u64::from(mask_start) * 4
                <= limits
                    .max_storage_buffer_binding_size
                    .min(limits.max_buffer_size),
            "conservative probe exceeds storage binding capacity"
        );
        (jobs, ledger, scratch)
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
                let mut instances = d.instances.clone();
                if matches!(
                    req.pending,
                    Some(super::Request::Hardware {
                        main_only: true,
                        ..
                    })
                ) {
                    instances.end = instances.start + 1;
                }
                pass.draw_indexed(0..d.count, 0, instances);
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

    // Read counts and the two original sample planes only. A zero tile side
    // selects counters in owners.wesl instead of the comparison bit ledger.
    pub(super) fn hardware(&self, req: &VisibilityProbe) -> super::HardwareFrame {
        let mut header = [0u32; HEADER];
        let mut words = HEADER;
        for draw in self.draws {
            let Ok(start) = u32::try_from(words) else {
                unreachable!("hardware counter offset exceeds u32")
            };
            header[draw.slot as usize] = start;
            words += draw.count as usize / 3;
        }
        let samples = (req.size.x * req.size.y) as usize * MSAA;
        let alloc = |n| {
            word_buffer(
                self.device,
                n,
                BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
            )
        };
        let ledger = alloc(words);
        self.queue
            .write_buffer(&ledger, 0, bytemuck::cast_slice(&header));
        let unused = alloc(1);
        let winners = alloc(super::MAX_DRAWS as usize * 1024);
        let ids = alloc(samples);
        let depths = alloc(samples);
        let rows = self.device.create_bind_group(
            "hardware footprint counters",
            &self.pipelines.layout,
            &BindGroupEntries::sequential((
                self.rows.as_entire_binding(),
                unused.as_entire_binding(),
                ledger.as_entire_binding(),
            )),
        );
        let results = word_buffer(
            self.device,
            words + 2 * samples,
            BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        );
        let mut enc = self.device.create_command_encoder(&default());
        self.reference(req, &mut enc, &rows, &winners, &ids, &depths);
        let mut offset = 0;
        for buffer in [&ledger, &ids, &depths] {
            enc.copy_buffer_to_buffer(buffer, 0, &results, offset, buffer.size());
            offset += buffer.size();
        }
        self.queue.submit([enc.finish()]);
        wait_for_readback(self.device, &results);
        let Ok(raw) = results.slice(..).get_mapped_range() else {
            unreachable!("hardware readback failed")
        };
        let data: &[u32] = bytemuck::cast_slice(&raw);
        let (counts, planes) = data.split_at(words);
        let (owners, depths) = planes.split_at(samples);
        let draws = self
            .draws
            .iter()
            .map(|draw| {
                let start = header[draw.slot as usize] as usize;
                let end = start + draw.count as usize / 3;
                super::HardwareDraw {
                    entity: draw.entity,
                    slot: draw.slot,
                    hits: bytemuck::cast_slice(&counts[start..end]).to_vec(),
                }
            })
            .collect();
        super::HardwareFrame {
            draws,
            owners: owners.to_vec(),
            depths: depths.to_vec(),
        }
    }

    fn rasterize(
        &self,
        enc: &mut bevy::render::render_resource::CommandEncoder,
        groups: &[BindGroup; 2],
        jobs: &[Job],
        output: &Output,
    ) {
        let Self {
            device,
            pipelines: p,
            ..
        } = *self;
        let raster = &p.visibility.raster;
        for g in groups {
            let mut pass = enc.begin_compute_pass(&default());
            pass.set_pipeline(raster);
            pass.set_bind_group(0, &**g, &[]);
            pass.dispatch_workgroups(
                jobs.iter()
                    .map(|job| job.count)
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
    }

    fn benchmark_mask(
        &self,
        enc: &mut bevy::render::render_resource::CommandEncoder,
        jobs: &[Job],
        output: &Output,
        compact: &Compaction,
        pixels: usize,
        capacity: usize,
    ) {
        let planes = 3 * pixels * MSAA;
        if self.redraw.is_some() {
            // Recompute only the selected bitset with the benchmark kernel.
            // Leave the 24-setting audit intact as an independent oracle.
            let masks = (planes + capacity) as u64 * 4;
            enc.clear_buffer(&output.conservative, 0, Some((pixels * MSAA) as u64 * 4));
            enc.clear_buffer(&output.conservative, masks, None);
            super::visibility::Dispatch {
                device: self.device,
                view: self.view,
                rows: self.rows,
                centres: self.centres,
                scratch: &output.conservative,
                compact,
            }
            .record(enc, &self.pipelines.visibility.classic, jobs, None);
        }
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
        let buf = |words, usage| word_buffer(device, words, usage);
        let alloc = |size| buf(size, BufferUsages::STORAGE | BufferUsages::COPY_SRC);
        let covered = alloc(words);
        let winners = alloc(words);
        let samples = alloc(pixels * 4);

        // Keep depth planes on device. Read back the original candidates
        // followed by the independent bitsets, local indices and commands.
        let planes = 3 * pixels * MSAA;
        let capacity = self
            .draws
            .iter()
            .map(|d| self.ranges[d.slot as usize].end as usize)
            .max()
            .unwrap_or_default();
        let (jobs, ledger, scratch) = self.jobs(req.tile, planes + capacity);
        let compact = Compaction::new(device, &jobs, capacity);
        let output = Output {
            conservative: buf(
                scratch,
                BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
            ),
            summary: ledger,
            depth: alloc(pixels * 4),
            ranks: alloc(pixels * 4),
            zref: alloc(pixels * 4),
        };
        let results = buf(
            words * 2
                + pixels * 16
                + HEADER
                + (scratch - planes)
                + capacity
                + jobs.len() * COMMAND_WORDS,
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

        let groups = self.prepare(req, &output, &compact.jobs, &samples);
        let mut enc = device.create_command_encoder(&default());
        self.reference(req, &mut enc, &rows, &winners, &samples, &output.zref);
        enc.clear_buffer(&output.conservative, 0, None);
        self.rasterize(&mut enc, &groups, &jobs, &output);
        self.benchmark_mask(&mut enc, &jobs, &output, &compact, pixels, capacity);
        compact.dispatch(
            device,
            &mut enc,
            &p.visibility.classic.scan,
            &output.conservative,
        );
        if let Some(redraw) = &self.redraw {
            redraw.encode(
                device,
                &mut enc,
                Some((self, &compact)),
                &output.summary,
                req.size,
            );
        }
        let mut offset = 0;
        for buffer in [&covered, &winners, &samples] {
            enc.copy_buffer_to_buffer(buffer, 0, &results, offset, buffer.size());
            offset += buffer.size();
        }
        enc.copy_buffer_to_buffer(&output.summary, 0, &results, offset, 528 * 4);
        offset += 528 * 4;
        for buffer in [&output.depth, &output.ranks, &output.zref] {
            enc.copy_buffer_to_buffer(buffer, 0, &results, offset, buffer.size());
            offset += buffer.size();
        }
        let tail = (scratch - planes) as u64 * 4;
        enc.copy_buffer_to_buffer(
            &output.conservative,
            planes as u64 * 4,
            &results,
            offset,
            tail,
        );
        offset += tail;
        for buffer in [&compact.remap, &compact.commands] {
            enc.copy_buffer_to_buffer(buffer, 0, &results, offset, buffer.size());
            offset += buffer.size();
        }
        assert_eq!(offset, results.size());
        queue.submit([enc.finish()]);
        self.readback(&results, words, pixels, capacity)
    }

    fn verified_draws(&self, tail: &[u32], capacity: usize) -> Vec<CharacterDraw> {
        let (candidates, rest) = tail.split_at(capacity);
        let (mut bits, rest) =
            rest.split_at(rest.len() - capacity - self.draws.len() * COMMAND_WORDS);
        let (remap, commands) = rest.split_at(capacity);
        let mut draws = Vec::with_capacity(self.draws.len());
        let (commands, _) = commands.as_chunks::<COMMAND_WORDS>();
        for (draw, command) in self.draws.iter().zip(commands) {
            let range = &self.ranges[draw.slot as usize];
            let span = range.start as usize..range.end as usize;
            let (local_bits, remaining) = bits.split_at(span.len().div_ceil(32));
            bits = remaining;
            let local = &candidates[span.clone()];
            let survivors = compaction::verify(draw.slot, local, local_bits, &remap[span], command);
            draws.push(CharacterDraw {
                slot: draw.slot,
                entity: draw.entity,
                points: draw.count / 6,
                candidates: local.to_vec(),
                survivors,
                remap_start: range.start,
            });
        }
        assert_eq!(bits, &[] as &[u32]);
        draws
    }

    fn readback(&self, results: &Buffer, words: usize, pixels: usize, capacity: usize) -> Frame {
        wait_for_readback(self.device, results);
        let Ok(raw) = results.slice(..).get_mapped_range() else {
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
            draws: self.verified_draws(masks, capacity),
            redraw: self
                .redraw
                .as_ref()
                .map(|_| redraw_stats(header, self.draws)),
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

fn wait_for_readback(device: &RenderDevice, results: &Buffer) {
    results.slice(..).map_async(MapMode::Read, |r| {
        assert!(r.is_ok(), "probe map failed: {r:?}");
    });
    assert!(
        device
            .poll(PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(10)),
            })
            .is_ok_and(|status| status.wait_finished()),
        "probe poll failed"
    );
}

fn redraw_stats(header: &[u32], draws: &[super::Draw]) -> super::RedrawStats {
    super::RedrawStats {
        runs: super::redraw::runs(draws).count(),
        occupied: header[522],
        differences: [header[523], header[524], header[525]],
        occupied_pixels: header[526],
        pixel_differences: header[527],
    }
}

// Reuse the preceding frame's targets, but skip all geometry and compute skinning.
pub(super) fn empty(
    inputs: &super::Inputs,
    redraw: &super::redraw::Ready,
    size: bevy::prelude::UVec2,
) -> Frame {
    let device = &inputs.device;
    let buffer = |usage| word_buffer(device, HEADER, usage);
    let ledger = buffer(BufferUsages::STORAGE | BufferUsages::COPY_SRC);
    let results = buffer(BufferUsages::MAP_READ | BufferUsages::COPY_DST);
    let mut enc = device.create_command_encoder(&default());
    redraw.encode(device, &mut enc, None, &ledger, size);
    enc.copy_buffer_to_buffer(&ledger, 0, &results, 0, results.size());
    inputs.queue.submit([enc.finish()]);
    wait_for_readback(device, &results);
    let Ok(raw) = results.slice(..).get_mapped_range() else {
        unreachable!("empty view readback failed")
    };
    Frame {
        redraw: Some(redraw_stats(bytemuck::cast_slice(&raw), &[])),
        ..default()
    }
}
