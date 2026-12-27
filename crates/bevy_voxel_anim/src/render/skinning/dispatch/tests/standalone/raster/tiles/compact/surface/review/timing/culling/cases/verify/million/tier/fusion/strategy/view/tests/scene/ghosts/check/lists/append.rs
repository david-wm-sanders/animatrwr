//! 9.4D.4. One fixed run per tile. Consume a whole view or retry it
//! through the approved compact builder. Never expose a partial list.
use super::*;
mod profile;

const SLOTS: [u32; 5] = [4, 8, 16, 32, 64];

pub(super) struct Append {
    pub(super) pipeline: ComputePipeline,
    pub(super) compact: Builder,
}

pub(super) fn references(spans: &[URect]) -> Result<u32, MsaaOitError> {
    spans.iter().try_fold(0u32, |total, span| {
        span.width()
            .checked_mul(span.height())
            .and_then(|n| total.checked_add(n))
            .ok_or(MsaaOitError::Capacity)
    })
}

fn sizes(grid: UVec2, jobs: u32, slots: u32, limit: u64) -> Result<[u64; 4], MsaaOitError> {
    let tiles = grid.x.checked_mul(grid.y).ok_or(MsaaOitError::Capacity)?;
    let entries = tiles.checked_mul(slots).ok_or(MsaaOitError::Capacity)?;
    let bytes = [
        (u64::from(jobs) + 1) * 16,
        u64::from(tiles) * 4,
        4,
        u64::from(entries) * 4,
    ];
    if jobs == 0 || bytes.iter().any(|&n| n == 0 || n > limit) {
        return Err(MsaaOitError::Capacity);
    }
    Ok(bytes)
}

#[test]
fn append_layout_and_limits() {
    let module = validate(SPANS, Some("APPEND")).unwrap();
    assert_eq!(kernel_bindings(&module, "append_spans"), [0, 4, 7, 8]);
    assert_eq!(module.entry_points[0].workgroup_size, [128, 1, 1]);
    let grid = UVec2::new(240, 135);
    assert_eq!(
        sizes(grid, 3, 64, 8_294_400).unwrap(),
        [64, 129_600, 4, 8_294_400]
    );
    for (size, slots, limit) in [
        (grid, 64, 8_294_399),
        (grid, 0, u64::MAX),
        (UVec2::splat(32768), 4, u64::MAX),
    ] {
        assert_eq!(sizes(size, 3, slots, limit), Err(MsaaOitError::Capacity));
    }
}

impl Append {
    pub(super) fn new(renderer: &Rasteriser) -> Self {
        let gpu = &renderer.gpu;
        let waves = gpu.0.features().contains(wgpu::Features::SUBGROUP);
        Self {
            pipeline: kernel(gpu, SPANS, "append_spans", Some("APPEND")),
            compact: Builder::new(renderer, waves),
        }
    }

    pub(super) fn allocate(
        &self,
        grid: UVec2,
        jobs: u32,
        slots: u32,
    ) -> Result<([Buffer; 4], BindGroup), MsaaOitError> {
        let gpu = &self.compact.renderer.gpu;
        let limits = gpu.0.limits();

        if jobs > limits.max_compute_workgroups_per_dimension {
            return Err(MsaaOitError::Capacity);
        }
        let bytes = sizes(
            grid,
            jobs,
            slots,
            limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size),
        )?;
        let [rects, counts, status, ids] = bytes.map(|size| {
            gpu.0.create_buffer(&BufferDescriptor {
                label: Some("Bounded tile lists"),
                size,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let group = bind(
            gpu,
            &self.pipeline,
            &[(0, &rects), (4, &counts), (7, &status), (8, &ids)],
        );
        Ok(([rects, counts, status, ids], group))
    }

    pub(super) fn prepare(
        &self,
        grid: UVec2,
        spans: &[URect],
        slots: u32,
    ) -> Result<timing::Replay<'_>, MsaaOitError> {
        let jobs = count(spans.len());
        let (buffers, group) = self.allocate(grid, jobs, slots)?;
        let bytes = buffers.each_ref().map(|b| b.size());
        let [rects, counts, status, ids] = buffers;
        self.compact.renderer.gpu.1.write_buffer(
            &rects,
            0,
            bytemuck::cast_slice(&span_input(grid, spans, slots)),
        );
        let mut replay = timing::Replay {
            bytes: bytes.iter().sum(),
            ..default()
        };
        let clear = [counts.clone(), status.clone()];
        replay.steps.push(Box::new(move |e, _| {
            for buffer in &clear {
                e.clear_buffer(buffer, 0, None);
            }
        }));
        replay.pass(timing::BIN, &self.pipeline, group, jobs);
        replay.outputs = vec![counts, ids];
        replay.status.push(status);
        Ok(replay)
    }

    fn build(
        &self,
        grid: UVec2,
        spans: &[URect],
        slots: u32,
    ) -> Result<(TileLists, bool), MsaaOitError> {
        let gpu = &self.compact.renderer.gpu;
        let replay = self.prepare(grid, spans, slots)?;
        let mut e = gpu.0.create_command_encoder(&default());
        replay.run(&mut e, &mut |_| {});
        gpu.1.submit([e.finish()]);
        if let Some(lists) = read_append(&replay, gpu, grid.x, slots) {
            return Ok((lists, false));
        }
        // D.3 needs one entry per visit, including each cloud reservation.
        // Allocate an exact retry only after rejecting the bounded result.
        drop(replay);
        let lists = self.compact.build(grid, spans, references(spans)?)?;
        Ok((lists, true))
    }
}

fn read_append(
    replay: &timing::Replay,
    gpu: &RenderResources,
    columns: u32,
    slots: u32,
) -> Option<TileLists> {
    match flat::words(gpu, &replay.status[0]).as_slice() {
        [2] => return None,
        [0] => {}
        other => panic!("unexpected append status {other:?}"),
    }
    let counts = flat::words(gpu, &replay.outputs[0]);
    let ids = flat::words(gpu, &replay.outputs[1]);
    let ranges = counts.into_iter().enumerate().map(|(tile, n)| {
        assert!(n <= slots);
        (count(tile) * slots, n)
    });
    Some(tile_lists(columns, ranges, &ids))
}

fn stress(append: &Append) {
    let grid = UVec2::new(17, 17);
    let last = URect::new(16, 16, 17, 17);
    let empty = URect::default();
    for slots in SLOTS {
        let (none, retry) = append.build(grid, &[empty], slots).unwrap();
        assert!(none.is_empty() && !retry);
        // The first triangle is clipped. The final reservation overlaps
        // the last tile and occupies a slot without adding a draw.
        for extra in [0, 1] {
            let mut spans = vec![empty];
            spans.extend(std::iter::repeat_n(last, (slots + extra) as usize));
            let (tiles, retried) = append.build(grid, &spans, slots).unwrap();
            assert_eq!(retried, extra == 1);
            assert_eq!(tiles.len(), 1);
            assert_eq!(tiles[&(256, 256)], (1..slots + extra).collect::<Vec<_>>());
        }
    }
    let spans = [URect::new(0, 0, 17, 17); 258];
    let (deep, retried) = append.build(grid, &spans, 64).unwrap();
    assert!(retried);
    assert_eq!(deep.len(), 289);
    let expected: Vec<_> = (0..257).collect();
    assert!(deep.values().all(|draws| *draws == expected));
}

#[test]
#[ignore = "Requires the supervised GPU harness and vanilla assets"]
fn verify_bevy_append() {
    configured_case(setup, |app| {
        let cam = camera_pair(app);
        let id = render_id(app, cam);
        let w = app.sub_app_mut(RenderApp).world_mut();
        let append = Append::new(&w.resource::<Host>().pipes.renderer);
        stress(&append);
        let retries = Arc::new(AtomicUsize::new(0));
        let counter = retries.clone();
        w.get_mut::<ProviderView>(id)
            .unwrap()
            .set_tile_trial(Box::new(move |grid, spans| {
                let (lists, overflow) = append.build(grid, spans, 4)?;
                if overflow {
                    counter.fetch_add(1, Ordering::Relaxed);
                }
                Ok(lists)
            }));
        bins::check_cases(app, cam, false);
        controls(app, cam);
        moving(app, cam);
        slope(app, cam);
        assert_eq!(retries.load(Ordering::Relaxed), 0);
        // Two panes contribute four conservatively binned triangles.
        // Only tiles shared with the cloud require the fifth slot.
        app.world_mut().entity_mut(cam).insert(eye(12.));
        let glass = [-1., 1.].map(|z| pane(app, Transform::from_xyz(0., 1., z), AlphaMode::Blend));
        wait_mixed(app, cam);
        let before = retries.load(Ordering::Relaxed);
        let image = shot(app, cam, true);
        assert!(retries.load(Ordering::Relaxed) > before);
        for id in glass {
            app.world_mut().despawn(id);
        }
        assert!(image != shot(app, cam, false));
        characters(app, cam);
        eprintln!("append_retries,{}", retries.load(Ordering::Relaxed));
    });
}
