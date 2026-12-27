//! One scheduler per render view. Cache allocations and bindings, never the
//! previous frame's rectangles, draw arguments or visibility decisions.
use super::*;
use bevy_msaa_oit::experimental::QueueRecorder;

#[derive(Default)]
pub(super) struct Cache {
    resident: Option<Storage>,
    pub(super) allocations: usize,
    pub(super) groups: usize,
    pub(super) uploads: usize,
    pub(super) clears: usize,
    pub(super) submissions: usize,
    pub(super) peak: u64,
}

impl Cache {
    pub(super) fn resident_bytes(&self) -> u64 {
        self.resident.as_ref().map_or(0, |s| s.bytes)
    }
}

struct Storage {
    grid: UVec2,
    slots: u32,
    inputs: Vec<Buffer>,
    queue: TileQueue,
    record: QueueRecorder,
    bytes: u64,
    allocations: usize,
    groups: usize,
}

impl Storage {
    fn fits(&self, grid: UVec2, slots: u32, jobs: u32, capacity: u32) -> bool {
        // arrayLength identifies the last cloud rectangle and bounds the tile
        // shader. Only the compact retry ID array may have spare capacity.
        self.grid == grid
            && self.slots == slots
            && self.inputs[0].size() == 16 * (u64::from(jobs) + 1)
            && self.queue.ids[1].size() >= 4 * u64::from(capacity)
    }
}

impl Scheduler {
    pub(super) fn prepare(
        &self,
        grid: UVec2,
        spans: &[URect],
        slots: u32,
        indirect: bool,
    ) -> Result<(TileQueue, Option<QueueRecorder>), MsaaOitError> {
        let jobs = count(spans.len());
        let capacity = if jobs > slots && self.route != qualify::Route::Occupancy {
            references(spans)?.max(1)
        } else {
            0
        };
        let gpu = &self.append.compact.renderer.gpu;
        let mut cache = self.cache.lock().unwrap();
        if cache
            .resident
            .as_ref()
            .is_none_or(|s| !s.fits(grid, slots, jobs, capacity))
        {
            let storage = self.allocate_queue(grid, slots, jobs, capacity)?;
            let old = cache.resident.as_ref().map_or(0, |s| s.bytes);
            cache.peak = cache.peak.max(old + storage.bytes);
            cache.allocations += storage.allocations;
            cache.groups += storage.groups;
            cache.resident = Some(storage);
        }
        let storage = cache.resident.as_ref().unwrap();
        // A view is prepared once per frame. Queue writes precede its next
        // submit and follow the previous frame's consumers on the same device.
        let input = span_input(grid, spans, slots);
        for buffer in &storage.inputs {
            gpu.1.write_buffer(buffer, 0, bytemuck::cast_slice(&input));
        }
        let mut queue = storage.queue.clone();
        queue.indirect = indirect;
        let record = storage.record.clone();
        let uploads = storage.inputs.len();
        cache.uploads += uploads;
        if self.route != qualify::Route::Occupancy {
            cache.clears += 2 * uploads;
        }
        if !self.persistent {
            cache.resident = None;
        }
        if self.inline {
            return Ok((queue, Some(record)));
        }
        let mut encoder = gpu.0.create_command_encoder(&default());
        record(&mut encoder);
        gpu.1.submit([encoder.finish()]);
        cache.submissions += 1;
        Ok((queue, None))
    }

    fn allocate_packing(&self, grid: UVec2) -> Result<(u32, [Buffer; 3]), MsaaOitError> {
        let gpu = &self.append.compact.renderer.gpu;
        let limits = gpu.0.limits();
        let limit = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        let (batches, mut sizes) = packing_layout(
            grid,
            self.width,
            limits.max_compute_workgroups_per_dimension,
            limit,
            self.route.rectangular(),
        )?;
        if limits.max_storage_buffers_per_shader_stage < 8 {
            return Err(MsaaOitError::Capacity);
        }
        if self.route == qualify::Route::Occupancy {
            // Only resolve dispatches remain. Geometry uses direct draws.
            sizes[1] = u64::from(batches) * 16;
        }
        Ok((batches, sizes.map(|size| Self::command_buffer(gpu, size))))
    }

    fn command_buffer(gpu: &RenderResources, size: u64) -> Buffer {
        gpu.0.create_buffer(&BufferDescriptor {
            label: Some("Mixed tile queue"),
            size,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::INDIRECT,
            mapped_at_creation: false,
        })
    }

    fn allocate_occupancy(
        &self,
        grid: UVec2,
        slots: u32,
        jobs: u32,
    ) -> Result<Storage, MsaaOitError> {
        let gpu = &self.append.compact.renderer.gpu;
        let limits = gpu.0.limits();
        let size = 16 * (u64::from(jobs) + 1);
        if size
            > limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size)
        {
            return Err(MsaaOitError::Capacity);
        }
        let (batches, packing) = self.allocate_packing(grid)?;
        let bytes = size + 4 + packing.iter().map(|b| b.size()).sum::<u64>();
        let [headers, commands, mapping] = packing;
        let rects = gpu.0.create_buffer(&BufferDescriptor {
            label: Some("Mesh and cloud spans"),
            size,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let pack = self.pack.clone();
        let group = bind(
            gpu,
            &pack,
            &[(5, &commands), (6, &headers), (7, &mapping), (8, &rects)],
        );
        let clock = self.clock.clone();
        let records = self.records.clone();
        let record = Arc::new(move |e: &mut CommandEncoder| {
            let interval = clock.as_ref().and_then(|clock| clock.begin(e));
            flat::dispatch(e, &pack, &group, UVec3::new(batches, 1, 1));
            if let Some((queries, end)) = interval {
                e.write_timestamp(queries, end);
            }
            records.fetch_add(1, Ordering::Relaxed);
        });
        // Occupancy cannot overflow a list. Seed capture with an immutable
        // zero word. The rectangular capture layout never binds ID buffers.
        let failed = Self::command_buffer(gpu, 4);
        Ok(Storage {
            grid,
            slots,
            inputs: vec![rects],
            bytes,
            allocations: 5,
            groups: 1,
            record,
            queue: TileQueue {
                headers,
                commands,
                mapping,
                ids: [failed.clone(), failed.clone()],
                failed,
                indirect: false,
            },
        })
    }

    fn allocate_queue(
        &self,
        grid: UVec2,
        slots: u32,
        jobs: u32,
        capacity: u32,
    ) -> Result<Storage, MsaaOitError> {
        if self.route == qualify::Route::Occupancy {
            return self.allocate_occupancy(grid, slots, jobs);
        }
        let renderer = &self.append.compact.renderer;
        let gpu = &renderer.gpu;
        let (batches, packing) = self.allocate_packing(grid)?;
        let (buffers, append_group) = self.append.allocate(grid, jobs, slots)?;
        let mut bytes = buffers
            .iter()
            .chain(&packing)
            .map(|b| b.size())
            .sum::<u64>()
            + 16;
        let mut allocations = buffers.len() + packing.len() + 1;
        let mut groups = 2; // append and pack
        let [rects, counts, overflow, ids] = buffers;
        let mut inputs = vec![rects];
        let [headers, commands, mapping] = packing;
        let tiles = grid.x * grid.y;
        let config = renderer.storage(bytemuck::cast_slice(&[
            grid.x,
            slots,
            jobs,
            tiles.div_ceil(flat::BLOCK),
        ]));
        let mut retry = None;
        let (exact, retry_ids, failed) = if capacity > 0 {
            let gate = Self::command_buffer(gpu, 5 * 16);
            let bindings = bind(gpu, &self.gate, &[(0, &config), (1, &overflow), (5, &gate)]);
            let (scan, passes) = self.append.compact.allocate_scan(grid, jobs, capacity)?;
            allocations += 1 + scan.len();
            groups += 1 + passes.len();
            bytes += gate.size() + scan.iter().map(|b| b.size()).sum::<u64>();
            let [rects, cursors, exact, _, status, retry_ids] = scan;
            inputs.push(rects);
            retry = Some(Retry {
                gate,
                bindings,
                pipeline: self.gate.clone(),
                cursors,
                status: status.clone(),
                passes: passes
                    .into_iter()
                    .map(|(p, _, group)| (p.clone(), group))
                    .collect(),
            });
            (exact, retry_ids, status)
        } else {
            (config.clone(), ids.clone(), overflow.clone())
        };
        let pack_group = bind(
            gpu,
            &self.pack,
            &[
                (0, &config),
                (1, &overflow),
                (2, &counts),
                (3, &exact),
                (4, &failed),
                (5, &commands),
                (6, &headers),
                (7, &mapping),
            ],
        );
        let append = self.append.pipeline.clone();
        let pack = self.pack.clone();
        let clock = self.clock.clone();
        let records = self.records.clone();
        let record = Arc::new(move |e: &mut CommandEncoder| {
            let interval = clock.as_ref().and_then(|clock| clock.begin(e));
            e.clear_buffer(&counts, 0, None);
            e.clear_buffer(&overflow, 0, None);
            flat::dispatch(e, &append, &append_group, UVec3::new(jobs, 1, 1));
            if let Some(retry) = &retry {
                retry.record(e);
            }
            flat::dispatch(e, &pack, &pack_group, UVec3::new(batches, 1, 1));
            if let Some((queries, end)) = interval {
                e.write_timestamp(queries, end);
            }
            records.fetch_add(1, Ordering::Relaxed);
        });
        Ok(Storage {
            grid,
            slots,
            inputs,
            bytes,
            allocations,
            groups,
            record,
            queue: TileQueue {
                headers,
                commands,
                mapping,
                ids: [ids, retry_ids],
                failed,
                indirect: false,
            },
        })
    }
}

struct Retry {
    gate: Buffer,
    bindings: BindGroup,
    pipeline: ComputePipeline,
    cursors: Buffer,
    status: Buffer,
    passes: Vec<(ComputePipeline, BindGroup)>,
}

impl Retry {
    fn record(&self, e: &mut CommandEncoder) {
        flat::dispatch(e, &self.pipeline, &self.bindings, UVec3::ONE);
        e.clear_buffer(&self.cursors, 0, None);
        e.clear_buffer(&self.status, 0, None);
        for (i, (pipeline, group)) in self.passes.iter().enumerate() {
            let mut pass = e.begin_compute_pass(&default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &**group, &[]);
            pass.dispatch_workgroups_indirect(&self.gate, i as u64 * 16);
        }
    }
}

// Verify the actual GPU mapping against CPU scissors on both sides of
// the width limit. Reuse buffers from full to empty and back through retry.
pub(super) fn check_rectangles(scheduler: &Scheduler) {
    let gpu = &scheduler.append.compact.renderer.gpu;
    let width = scheduler.width;
    for grid in [UVec2::splat(17), UVec2::new(width + 1, 3)] {
        let size = grid * 16 - UVec2::new(7, 11);
        let rectangles = CaptureGrid::new(grid, width).unwrap();
        let full = URect {
            min: UVec2::ZERO,
            max: grid,
        };
        let mut spans = [full; 33];
        for n in [33, 0, 1, 33] {
            spans.fill(URect::default());
            spans[..n].fill(full);
            let queue = scheduler.build(grid, &spans, 32, true).unwrap();
            assert_eq!(flat::words(gpu, &queue.failed), [0]);
            let mapping = words::<[u32; 4]>(gpu, &queue.mapping);
            let headers = flat::words(gpu, &queue.headers);
            let stride = (1 + 2 * width) as usize;
            let mut visits = vec![0u32; rectangles.batches() as usize];
            for (i, &[slot, _, retry, tag]) in mapping.iter().enumerate() {
                if n == 0 {
                    assert_eq!(tag, 0);
                    continue;
                }
                assert!(tag > 0 && tag <= rectangles.batches() && slot < width);
                assert_eq!(
                    retry,
                    if n > 32 && scheduler.route != qualify::Route::Occupancy {
                        2
                    } else {
                        0
                    }
                );
                let pixel = UVec2::new(count(i) % grid.x, count(i) / grid.x) * 16;
                let rect = rectangles.scissor(tag - 1, size);
                assert!(pixel.cmpge(rect.min).all() && pixel.cmplt(rect.max).all());
                let batch = (tag - 1) as usize;
                let start = batch * stride + 1 + 2 * slot as usize;
                assert_eq!(headers[start..start + 2], pixel.to_array());
                visits[batch] += 1;
            }
            for (batch, tiles) in visits.into_iter().enumerate() {
                assert_eq!(headers[batch * stride], 1024 * tiles);
            }
        }
        eprintln!("rectangles,{size:?},batches={}", rectangles.batches());
    }
}

// Two independent views share a submission. Capture their commands before
// the next update can overwrite them, then inspect all frames after the run.
pub(super) fn check_views(renderer: &Rasteriser) {
    let gpu = &renderer.gpu;
    let views = [(); 2].map(|()| {
        let mut scheduler = Scheduler::new(renderer);
        qualify::Route::Both.configure(&mut scheduler);
        scheduler
    });
    let mut snapshots = Vec::new();
    let mut previous = None;
    let mut owner = None;
    for (side, visible) in [
        (16, true),
        (16, false),
        (16, true),
        (17, true),
        (3, false),
        (3, true),
    ] {
        let grid = UVec2::splat(side);
        let mut encoder = gpu.0.create_command_encoder(&default());
        let mut ids = Vec::new();
        for (i, view) in views.iter().enumerate() {
            let full = visible == (i == 0);
            let rect = URect {
                min: UVec2::ZERO,
                max: if full { grid } else { UVec2::ZERO },
            };
            let (queue, record) = view.prepare(grid, &[rect], 32, false).unwrap();
            let record = record.unwrap();
            owner = Some(Arc::downgrade(&record));
            record(&mut encoder);
            ids.push(queue.commands.id());
            let copy = gpu.0.create_buffer(&BufferDescriptor {
                label: Some("D.7 per-view commands"),
                size: queue.commands.size(),
                usage: BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            encoder.copy_buffer_to_buffer(&queue.commands, 0, &copy, 0, copy.size());
            snapshots.push((copy, full, side * side, view.width));
        }
        assert_ne!(ids[0], ids[1]);
        if let Some((last, old)) = previous {
            assert_eq!(old == ids, last == side);
        }
        previous = Some((side, ids));
        gpu.1.submit([encoder.finish()]);
    }
    drop(views);
    assert!(owner.unwrap().upgrade().is_none());
    for (copy, full, n, width) in snapshots {
        let commands = words::<[u32; 4]>(gpu, &copy);
        let draws = &commands[n.div_ceil(width) as usize..];
        assert_eq!(count(draws.len()), n);
        for (i, draw) in draws.iter().enumerate() {
            assert_eq!(*draw, [3, u32::from(full), 3 * count(i), 0]);
        }
    }
    eprintln!("independent_views,2,frames,6,resize,16-17-3");
}
