//! 7C.7D.4. One High view, with its whole opaque voxel phase redirected
//! before compaction. Keep the run order even when an atlas page fills up.
mod audit;
mod compact;
use compact::WinnerFormat;
mod dispatch;
use dispatch::Dispatch;
mod gather;
mod reuse;
mod review;
pub(crate) use review::admission;
mod sparse;
mod tiles;
use super::{
    SIZE,
    atlas::{self, CameraData, Region},
    compute::{Lane, OutputLayout, Trial},
    owners, target, update_until,
};
use crate::{
    SurfaceFade, VoxelRenderPreferences,
    render::{
        BillboardBuffers,
        characters::CharacterTable,
        indirect::{DrawGroups, Member, hybrid},
        skinning::SkinningScratch,
        surface::{
            Attachments, SurfaceRequest,
            composite::parameters,
            ownership::{Inputs, Raster},
        },
    },
};
use bevy::{
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    pbr::MeshViewBindGroup,
    prelude::*,
    render::{
        RenderApp,
        diagnostic::{DiagnosticsRecorder, RecordDiagnostics},
        render_asset::RenderAssets,
        render_resource::*,
        renderer::RenderDevice,
        storage::GpuShaderBuffer,
        sync_world::{MainEntity, RenderEntity},
        view::{ExtractedView, ViewDepthStencilTexture},
    },
};
use bevy_rwr_assets::VoxelModelAsset;
use gather::{Gather, GatherStats};
use std::sync::Arc;
use tiles::Scan;

// Profiling only. Splitting attachment operations introduces extra pass
// boundaries, so never use these runs to rank the actual implementations.
#[derive(Resource)]
struct SplitPasses;

#[derive(Resource)]
struct Route {
    view: Entity,
    runs: usize,
    members: Vec<Member>,
    compact: Option<RenderPipeline>,
    draws: Vec<(Entity, Raster)>,
}

fn redirect(
    route: Option<ResMut<Route>>,
    mut groups: ResMut<DrawGroups>,
    inputs: Inputs,
    mut pipeline: Local<Option<CachedRenderPipelineId>>,
    mut variant: Local<Option<CachedRenderPipelineId>>,
    hybrid: Res<hybrid::Hybrid>,
    cache: Res<PipelineCache>,
) {
    let Some(mut route) = route else { return };
    route.draws.clear();
    let Some(runs) = groups.atlas_runs(route.view) else {
        return;
    };
    if let Some(draws) = inputs.trial_rasters(route.view, &mut pipeline, &runs) {
        let id = *variant.get_or_insert_with(|| hybrid.surface_variant(&cache, pipeline.unwrap()));
        let Some(compact) = cache.get_render_pipeline(id) else {
            return;
        };
        route.compact = Some(compact.clone());
        route.members = runs.iter().flat_map(|run| run.iter().cloned()).collect();
        route.runs = runs.len();
        route.draws = draws;
        groups.divert_to_atlas(route.view);
    }
}

#[derive(Component)]
struct Effect(SurfaceFade);

fn high() -> App {
    super::super::headless_path(VoxelRenderPreferences::compacted(), |app| {
        hybrid::before_compaction(app.sub_app_mut(RenderApp), redirect);
    })
}

// Even an integer viewport shift changed sample coverage on the distant grid.
// Share one screen-aligned page between disjoint rectangles. The original
// draw index determines the scratch address and tie order on every page.
struct Layout {
    format: WinnerFormat,
    size: UVec2,
    pages: Vec<Vec<usize>>,
    regions: Vec<Region>,
    words: Vec<[u32; 8]>,
    bytes: u64,
}

impl Layout {
    // Both storage paths need every rectangle, at least one batched job,
    // and a full-screen 8x8 dispatch with one Z group per sample. A failed
    // candidate bin can use a full scan, but that still reads all rectangles.
    fn fits(&self, limits: &WgpuLimits) -> bool {
        let binding = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        let groups = self.size.max_element().div_ceil(8).max(4);
        self.size.max_element() <= limits.max_texture_dimension_2d
            && groups <= limits.max_compute_workgroups_per_dimension
            && limits.max_compute_workgroup_size_x >= 8
            && limits.max_compute_workgroup_size_y >= 8
            && limits.max_compute_invocations_per_workgroup >= 64
            && size_of::<gather::Job>() as u64 <= binding
            && size_of_val(self.words.as_slice()) as u64 <= binding
    }
}

fn pack(rects: impl Iterator<Item = URect>, size: UVec2, max_bytes: u64) -> Option<Layout> {
    pack_for(rects, size, max_bytes, WinnerFormat::Shaded)
}

fn pack_for(
    rects: impl Iterator<Item = URect>,
    size: UVec2,
    max_bytes: u64,
    format: WinnerFormat,
) -> Option<Layout> {
    let mut samples = 0u32;
    let mut pages: Vec<Vec<usize>> = Vec::new();
    let mut regions: Vec<Region> = Vec::new();
    let mut words = Vec::new();
    for (i, screen) in rects.enumerate() {
        let extent = screen.size();
        if screen.max.cmpgt(size).any() || extent.min_element() == 0 {
            return None;
        }
        if let Some(page) = pages.iter_mut().find(|page| {
            page.iter()
                .all(|&j| screen.intersect(regions[j].screen).is_empty())
        }) {
            page.push(i);
        } else {
            pages.push(vec![i]);
        }
        let region = Region {
            screen,
            origin: screen.min,
        };
        let mut data = region.words();
        data[6] = samples;
        samples = samples.checked_add(extent.x.checked_mul(extent.y)?.checked_mul(4)?)?;
        words.push(data);
        regions.push(region);
    }
    let bytes = u64::from(samples) * format.stride();
    if bytes == 0 || bytes > max_bytes {
        return None;
    }
    Some(Layout {
        format,
        size,
        pages,
        regions,
        words,
        bytes,
    })
}

#[test]
fn pages_keep_the_original_order_and_check_total_storage() {
    let a = URect::new(0, 0, 8, 8);
    let b = URect::new(8, 0, 16, 8);
    let layout = |limit, bytes| pack([a, a, b, b, a].into_iter(), UVec2::splat(limit), bytes);
    let packed = layout(16, 20480).unwrap();
    assert_eq!(packed.pages, [vec![0, 2], vec![1, 3], vec![4]]);
    assert_eq!(packed.words[4][6], 1024);
    assert!(layout(16, 20479).is_none());
    assert!(layout(7, u64::MAX).is_none());
    assert!(
        pack(
            [URect::new(0, 0, 65536, 65536)].into_iter(),
            UVec2::splat(65536),
            u64::MAX
        )
        .is_none()
    );
}

fn root(main: &World, world: &World, draw: Entity) -> Entity {
    let entity = world.get::<MainEntity>(draw).unwrap().id();
    main.get::<ChildOf>(entity).unwrap().parent()
}

impl Route {
    fn layout(&self, main: &World, world: &World, view: &ExtractedView) -> Layout {
        let limits = world.resource::<RenderDevice>().limits();
        self.try_layout(
            main,
            world,
            view,
            WinnerFormat::Shaded,
            limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size),
        )
        .expect("complete visible set must fit the trial budget")
    }

    fn try_layout(
        &self,
        main: &World,
        world: &World,
        view: &ExtractedView,
        format: WinnerFormat,
        max_bytes: u64,
    ) -> Option<Layout> {
        let size = view.viewport.zw();
        let projection = CameraData::new(view);
        pack_for(
            self.draws.iter().map(|(draw, _)| {
                let rect = projection.bounds(main, root(main, world, *draw), size);
                // An intersecting culling box can still project outside the viewport.
                if rect.size().min_element() == 0 {
                    URect::from_corners(UVec2::ZERO, size)
                } else {
                    rect
                }
            }),
            size,
            max_bytes,
            format,
        )
        .filter(|layout| layout.fits(&world.resource::<RenderDevice>().limits()))
    }
}

struct Compositor {
    trial: Arc<Trial>,
    gather: ComputePipeline,
    batched: ComputePipeline,
    compose: [ComputePipeline; 2],
    tiled: [ComputePipeline; 2],
    regional: Option<[ComputePipeline; 3]>,
    listed: Option<ComputePipeline>,
}

struct Scratch {
    format: WinnerFormat,
    atlas: Attachments,
    winners: Buffer,
    rects: Buffer,
    dispatch: Option<Dispatch>,
    pool: Option<sparse::Pool>,
}

impl Compositor {
    fn new(app: &App) -> Self {
        Self::build(app, None, OutputLayout::Audit, 1)
    }

    fn build(app: &App, timed: Option<UVec2>, output: OutputLayout, side: u32) -> Self {
        let world = app.sub_app(RenderApp).world();
        let device = world.resource::<RenderDevice>();
        let view = world
            .get::<ExtractedView>(world.resource::<Route>().view)
            .unwrap();
        let trial = Arc::new(Trial::with_output(
            device,
            timed,
            view.target_format,
            output,
        ));
        Self::with_trial(device, trial, output, side)
    }

    fn with_trial(
        device: &RenderDevice,
        trial: Arc<Trial>,
        output: OutputLayout,
        side: u32,
    ) -> Self {
        let shader = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("all visible instances"),
            source: ShaderSource::Wgsl(compact::shader_source().into()),
        });
        let pipeline = |name, shortcuts: bool, scan: Scan| {
            device.create_compute_pipeline(&RawComputePipelineDescriptor {
                label: Some(name),
                layout: None,
                module: &shader,
                entry_point: Some(name),
                compilation_options: PipelineCompilationOptions {
                    constants: &[
                        ("SHORTCUTS", f64::from(shortcuts)),
                        ("AUDIT", f64::from(output == OutputLayout::Audit)),
                        (
                            "VECTORS_PER_SAMPLE",
                            f64::from(output.full_precision_vectors()),
                        ),
                        ("TILE_SIDE", f64::from(scan.side())),
                        ("STORAGE_SIDE", f64::from(side)),
                    ],
                    ..default()
                },
                cache: None,
            })
        };
        let compose = if output == OutputLayout::Packed {
            "compose_packed"
        } else {
            "compose"
        };
        Self {
            trial,
            gather: pipeline("gather", false, Scan::Full),
            batched: pipeline(
                if side == 1 {
                    "gather_batch"
                } else {
                    "gather_tiles"
                },
                false,
                Scan::Full,
            ),
            compose: [false, true].map(|fast| pipeline(compose, fast, Scan::Full)),
            tiled: Scan::TILED.map(|scan| pipeline(compose, true, scan)),
            listed: (side > 1 && output == OutputLayout::Packed)
                .then(|| pipeline("compose_listed", true, Scan::Listed16)),
            regional: (side > 1 && output == OutputLayout::Packed).then(|| {
                [Scan::Full, Scan::Tile8, Scan::Tile16]
                    .map(|scan| pipeline("compose_region", true, scan))
            }),
        }
    }

    fn render(&self, app: &App, reverse_pages: bool, check: impl FnOnce(&[[Lane; 4]])) -> Vec<u8> {
        self.inspect(app, reverse_pages, |_, _, _| {}, check)
    }

    fn inspect(
        &self,
        app: &App,
        reverse_pages: bool,
        winners: impl FnMut(Entity, &[[u32; 4]], u32),
        check: impl FnOnce(&[[Lane; 4]]),
    ) -> Vec<u8> {
        let main = app.world();
        let world = app.sub_app(RenderApp).world();
        let route = world.resource::<Route>();
        let camera = route.view;
        assert_eq!(world.resource::<DrawGroups>().atlas_view, Some(camera));
        let view = world.get::<ExtractedView>(camera).unwrap();
        let size = view.viewport.zw();
        assert_eq!(size, UVec2::splat(SIZE));
        let device = world.resource::<RenderDevice>();
        let mut layout = route.layout(main, world, view);
        if reverse_pages {
            layout.pages.reverse();
        }

        let scratch = Scratch::new(world, &layout, None, None);
        let visibility = Scratch::compaction_buffer(world, &layout);
        let audit = audit::Audit::new(device, &layout);
        let fades = route
            .draws
            .iter()
            .map(|(draw, _)| {
                main.get::<Effect>(root(main, world, *draw))
                    .map_or(SurfaceFade::Uniform(1.), |e| e.0)
            })
            .collect::<Vec<_>>();
        let frame = Frame {
            fades: &fades,
            world,
            layout: &layout,
            scratch: &scratch,
            audit: Some(&audit),
        };
        let mut encoder = device.create_command_encoder(&default());
        // Compare both routes on the same frame. Save the original owners
        // before composition borrows their storage for the sorted links.
        for fast in [false, true] {
            // Compare the original unfiltered D.6 route with compacted,
            // batched jobs before either route reuses the owner word.
            let mode = if fast {
                Gather::Batched
            } else {
                Gather::Individual
            };
            frame.gather(&mut encoder, self, mode, fast.then_some(&visibility), None);
            audit.winners(&mut encoder, fast, &scratch.winners);
            self.compose(world, &mut encoder, &scratch, fast, None, None);
            if !fast {
                audit.reference(&mut encoder, &self.trial.output);
            }
        }
        // Composition reconstructs its own links from depth. Winner colour,
        // alpha and depth survive all three scans unchanged.
        for (index, scan) in Scan::TILED.into_iter().enumerate() {
            audit.before_tile(&mut encoder, index, &self.trial.output);
            let directory = scan.directory(device, &layout).unwrap().upload(device);
            self.compose(
                world,
                &mut encoder,
                &scratch,
                true,
                Some((scan, &directory)),
                None,
            );
        }
        self.trial.finish(world, camera, encoder, |lanes, image, _| {
            let hits: u32 = lanes.iter().flatten().map(|l| l.owners[0]).sum();
            let peak = lanes.iter().flatten().map(|l| l.owners[1]).max().unwrap();
            eprintln!("{} draws in {} runs, {} pages, {} rectangle pixels, {hits} hits, peak {peak} layers",
                route.draws.len(), route.runs, layout.pages.len(), layout.bytes / 64);
            audit.verify(device, &layout, route, lanes, winners);
            check(lanes);
            bytemuck::cast_slice(image).to_vec()
        })
    }
}

impl Scratch {
    // Only the compacted control needs the per-sample depth plane and
    // point mask. Reuse the largest page allocation across its draws.
    fn compaction_buffer(world: &World, layout: &Layout) -> Buffer {
        let device = world.resource::<RenderDevice>();
        let size = layout.size;
        let route = world.resource::<Route>();
        let (_, ranges) = world.resource::<SkinningScratch>().posed_centres().unwrap();
        let (bytes, compaction) = hybrid::surface_budget(
            size,
            &route.members,
            &layout.pages,
            ranges,
            &device.limits(),
        )
        .expect("unsupported surface visibility budget");
        let visibility = device.create_buffer(&BufferDescriptor {
            label: Some("Shared atlas page visibility"),
            size: bytes,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        eprintln!(
            "scratch,visibility_bytes={bytes},compaction_bytes_per_frame={compaction},pages={}",
            layout.pages.len()
        );
        visibility
    }

    fn new(
        world: &World,
        layout: &Layout,
        pool: Option<sparse::Pool>,
        reuse: Option<Buffer>,
    ) -> Self {
        Self::with_atlas(world, layout, pool, reuse, None)
    }

    fn with_atlas(
        world: &World,
        layout: &Layout,
        pool: Option<sparse::Pool>,
        reuse: Option<Buffer>,
        retained: Option<&Attachments>,
    ) -> Self {
        let device = world.resource::<RenderDevice>();
        let extent = Extent3d {
            width: layout.size.x,
            height: layout.size.y,
            depth_or_array_layers: 1,
        };
        let atlas = if let Some(previous) = retained {
            assert_eq!(previous.owner.texture.size(), extent);
            assert_eq!(previous.depth.texture.size(), extent);
            Attachments {
                owner: previous.owner.clone(),
                depth: previous.depth.clone(),
                bindings: default(),
                ready: default(),
            }
        } else {
            Attachments::new(device, extent)
        };
        let winner_bytes = pool.as_ref().map_or(layout.bytes, |p| p.bytes);
        let winners = reuse.unwrap_or_else(|| {
            device.create_buffer(&BufferDescriptor {
                label: Some("all page winners"),
                size: winner_bytes,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        });
        assert_eq!(winners.size(), winner_bytes);
        let rects = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("Surface bounds in draw order"),
            contents: bytemuck::cast_slice(&layout.words),
            usage: BufferUsages::STORAGE,
        });
        Self {
            format: layout.format,
            atlas,
            winners,
            rects,
            dispatch: None,
            pool,
        }
    }
}

impl Compositor {
    fn compose(
        &self,
        world: &World,
        encoder: &mut CommandEncoder,
        scratch: &Scratch,
        fast: bool,
        directory: Option<(Scan, &tiles::Uploaded)>,
        diag: Option<&DiagnosticsRecorder>,
    ) {
        // The reference sort overwrites the owner word. Compact winners
        // require the separate owner-preserving order path in Stage 7B.
        assert_eq!(scratch.format, WinnerFormat::Shaded);
        let camera = world.resource::<Route>().view;
        let listed = directory.and_then(|(_, bins)| bins.listed);
        if matches!(directory, Some((Scan::Listed16, _))) {
            // Gaps inside the scissor are read by the blend. Charge the
            // entire clear to B, including samples outside the scissor.
            let clear = diag.time_span(encoder, "output_clear");
            encoder.clear_buffer(&self.trial.output, 0, None);
            clear.end(encoder);
        }
        let span = diag.time_span(encoder, "rectangle_scan");
        // Fall back as a whole if the view cannot fit. The full pipeline
        // shares the layout but never dereferences binding 10.
        let (pipeline, candidates) = match directory {
            Some((Scan::Tile8, data)) => (&self.tiled[0], &data.buffer),
            Some((Scan::Tile16 | Scan::Listed16 | Scan::Masked16, data)) => {
                (&self.tiled[1], &data.buffer)
            }
            _ => (&self.compose[usize::from(fast)], &scratch.rects),
        };
        let device = world.resource::<RenderDevice>();
        let size = world.get::<ExtractedView>(camera).unwrap().viewport.zw();
        let depth = world
            .get::<ViewDepthStencilTexture>(camera)
            .unwrap()
            .texture()
            .create_view(&default());
        let mut entries = DynamicBindGroupEntries::new_with_indices((
            (5, scratch.winners.as_entire_binding()),
            (6, &depth),
            (7, scratch.rects.as_entire_binding()),
            (8, self.trial.output.as_entire_binding()),
            (10, candidates.as_entire_binding()),
            // Dense variants never index this binding.
            (
                11,
                scratch
                    .pool
                    .as_ref()
                    .map_or(&scratch.rects, |p| &p.slots)
                    .as_entire_binding(),
            ),
        ));
        let (pipeline, groups) = if let Some(count) = listed {
            assert!(fast && scratch.pool.is_some() && scratch.dispatch.is_none());
            (self.listed.as_ref().unwrap(), UVec2::new(count, 4))
        } else if let Some(region) = &scratch.dispatch {
            assert!(fast && scratch.pool.is_some());
            let index = match directory {
                Some((Scan::Tile8, _)) => 1,
                Some((Scan::Tile16, _)) => 2,
                _ => 0,
            };
            entries = entries.extend_with_indices(((12, region.origin.as_entire_binding()),));
            (&self.regional.as_ref().unwrap()[index], region.groups)
        } else {
            (pipeline, dispatch::groups(size))
        };
        let group = device.create_bind_group(
            "all independent winners",
            &pipeline.get_bind_group_layout(0).into(),
            &entries,
        );
        {
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &*group, &[]);
            pass.dispatch_workgroups(groups.x, groups.y, 4);
        }
        span.end(encoder);
    }
}

struct Frame<'a> {
    fades: &'a [SurfaceFade],
    world: &'a World,
    layout: &'a Layout,
    scratch: &'a Scratch,
    audit: Option<&'a audit::Audit>,
}

impl Frame<'_> {
    fn gather(
        &self,
        encoder: &mut CommandEncoder,
        compositor: &Compositor,
        mode: Gather,
        visibility: Option<&Buffer>,
        recorder: Option<&DiagnosticsRecorder>,
    ) -> GatherStats {
        assert_eq!(self.layout.format, WinnerFormat::Shaded);
        let kernel = match mode {
            Gather::Individual => &compositor.gather,
            Gather::Batched => &compositor.batched,
        };
        self.gather_with(encoder, kernel, mode, visibility, recorder)
    }

    fn gather_with(
        &self,
        encoder: &mut CommandEncoder,
        kernel: &ComputePipeline,
        mode: Gather,
        visibility: Option<&Buffer>,
        recorder: Option<&DiagnosticsRecorder>,
    ) -> GatherStats {
        let (world, layout) = (self.world, self.layout);
        let device = world.resource::<RenderDevice>();
        let route = world.resource::<Route>();
        let camera = route.view;
        let view = world.get::<ExtractedView>(camera).unwrap();
        let size = view.viewport.zw();
        let mesh = world.get::<MeshViewBindGroup>(camera).unwrap();

        let mut stats = GatherStats::default();
        let gather_layout = kernel.get_bind_group_layout(0).into();
        let mut offset = 0;
        for (index, page) in layout.pages.iter().enumerate() {
            let span = |encoder: &mut CommandEncoder, name: &str| {
                recorder.time_span(encoder, format!("page{index}_{name}"))
            };
            let compact = if let Some(visibility) = visibility {
                let compact_time = span(encoder, "compact");
                let members = page
                    .iter()
                    .map(|&i| route.members[i].clone())
                    .collect::<Vec<_>>();
                let batch = world.resource::<hybrid::Hybrid>().surface_page(
                    world,
                    view,
                    route.compact.as_ref().unwrap(),
                    &members,
                    visibility,
                    encoder,
                );
                if let Some(audit) = self.audit {
                    audit.commands(encoder, offset, &batch.commands);
                }
                offset += batch.commands.size();
                compact_time.end(encoder);
                Some(batch)
            } else {
                None
            };
            let split = world.contains_resource::<SplitPasses>();
            if split {
                let clear = span(encoder, "clear");
                atlas::draw_page(
                    device,
                    encoder,
                    &self.scratch.atlas,
                    size,
                    true,
                    None,
                    std::iter::empty(),
                );
                clear.end(encoder);
            }
            let raster = span(encoder, "raster");
            atlas::draw_page(
                device,
                encoder,
                &self.scratch.atlas,
                size,
                !split,
                compact.as_ref(),
                page.iter()
                    .copied()
                    .map(|i| (layout.regions[i], &route.draws[i].1, mesh)),
            );
            raster.end(encoder);
            let gather = span(encoder, "gather");
            if index == 0
                && let Some(pool) = &self.scratch.pool
            {
                // Every candidate entry is overwritten. Only the shared
                // reservation counter must be cleared between frames.
                encoder.clear_buffer(&pool.slots, 0, Some(4));
            }
            self.dispatch_page(
                encoder,
                kernel,
                &gather_layout,
                gather::Operation::Gather(mode),
                page,
                &mut stats,
            );
            gather.end(encoder);
        }
        stats
    }
}

fn camera(app: &mut App, transform: Transform) -> Entity {
    let image = target(app, SIZE, SIZE);
    app.world_mut()
        .spawn((
            Camera3d {
                depth_texture_usages: (TextureUsages::RENDER_ATTACHMENT
                    | TextureUsages::TEXTURE_BINDING)
                    .into(),
                ..default()
            },
            Camera {
                clear_color: ClearColorConfig::Custom(Color::linear_rgb(0., 1., 0.)),
                ..default()
            },
            image,
            Msaa::Sample4,
            Tonemapping::None,
            DebandDither::Disabled,
            transform,
        ))
        .id()
}

fn begin(app: &mut App, camera: Entity, count: usize) -> Vec<u8> {
    update_until(app, |a| {
        a.world()
            .resource::<crate::VoxelRenderStatus>()
            .view(camera)
            .is_some_and(|r| r.compacted as usize == count && r.submitted() == count)
    });
    let view = app.world().get::<RenderEntity>(camera).unwrap().id();
    let world = app.sub_app_mut(RenderApp).world_mut();
    // Empty staging output blends zero over ordinary High. Use the same
    // render target and resolve path as the atlas to compare final bytes.
    let device = world.resource::<RenderDevice>();
    let baseline = Trial::for_view(world, view).finish(
        world,
        view,
        device.create_command_encoder(&default()),
        |_, image, _| bytemuck::cast_slice(image).to_vec(),
    );
    world.insert_resource(Route {
        view,
        runs: 0,
        members: Vec::new(),
        compact: None,
        draws: Vec::new(),
    });
    wait(app, count);
    baseline
}

fn wait(app: &mut App, count: usize) {
    update_until(app, |a| {
        a.sub_app(RenderApp).world().resource::<Route>().draws.len() == count
    });
}

#[track_caller]
fn identical(a: &[u8], b: &[u8]) {
    assert_eq!(a.len(), b.len());
    assert_eq!(
        a.iter().zip(b).position(|(a, b)| a != b),
        None,
        "first changed byte"
    );
}

#[test]
#[ignore = "requires High with 4x MSAA"]
fn every_visible_draw_including_shared_poses() {
    let mut app = high();
    let camera = camera(&mut app, Transform::from_xyz(0., 1., 12.));
    app.update();
    // A separate pooled point page for each colour guarantees several runs.
    app.world_mut()
        .resource_mut::<crate::VoxelGeometryCache>()
        .pool
        .configure_renderer(256, 256);
    let models = [LinearRgba::RED, LinearRgba::GREEN, LinearRgba::BLUE].map(|colour| {
        let mut model = crate::plugin_tests::arm();
        for point in &mut model.points {
            point.color = colour;
        }
        app.world_mut()
            .resource_mut::<Assets<VoxelModelAsset>>()
            .add(model)
    });
    let clips = app
        .world_mut()
        .resource_mut::<Assets<bevy_rwr_assets::VoxelAnimationAsset>>()
        .add(crate::plugin_tests::clips());
    let actors = [(0, 3.), (1, -3.), (2, 0.), (0, -1.), (1, 0.)].map(|(i, z)| {
        let actor = owners::spawn(&mut app, models[i].clone(), clips.clone(), "swing", 0.);
        app.world_mut()
            .get_mut::<crate::components::PendingVoxelCharacter>(actor)
            .unwrap()
            .transform
            .translation
            .z = z;
        actor
    });
    app.world_mut()
        .get_mut::<crate::components::PendingVoxelCharacter>(actors[4])
        .unwrap()
        .transform
        .translation
        .x = 999.;
    app.update();
    let draws = actors.map(|a| app.world().get::<Children>(a).unwrap()[0]);
    let tag = app
        .world()
        .get::<bevy::mesh::MeshTag>(draws[0])
        .unwrap()
        .clone();
    app.world_mut().entity_mut(draws[3]).insert(tag);
    let opaque = begin(&mut app, camera, 4);
    let route = app.sub_app(RenderApp).world().resource::<Route>();
    assert!(route.runs >= 3);
    let compositor = Compositor::new(&app);
    let check = |lanes: &[[Lane; 4]], expected: Vec4| {
        for lane in lanes[super::CENTRE] {
            assert_eq!(lane.owners, [4, 4]);
            assert_eq!(Vec4::from_array(lane.overlay), expected);
        }
    };
    let actual = compositor.render(&app, false, |lanes| check(lanes, Vec4::new(1., 0., 0., 1.)));
    identical(&opaque, &actual);
    for (entity, alpha) in actors.into_iter().zip([0.5, 0.5, 0.5, 0.]) {
        app.world_mut()
            .entity_mut(entity)
            .insert(Effect(SurfaceFade::Uniform(alpha)));
    }
    let mixed = |lanes: &[[Lane; 4]]| check(lanes, Vec4::new(0.5, 0.125, 0.25, 0.875));
    app.update();
    let forward = compositor.render(&app, false, mixed);
    app.update();
    identical(&forward, &compositor.render(&app, true, mixed));
    assert_ne!(opaque, forward);
    check_distant_overlap(&mut app, &compositor, camera, actors[2]);
    // At equal depth a later run must still win when its page goes first.
    app.world_mut()
        .get_mut::<Transform>(actors[1])
        .unwrap()
        .translation
        .z = 0.;
    app.update();
    let tied = compositor.render(&app, false, |_| {});
    app.update();
    identical(&tied, &compositor.render(&app, true, |_| {}));
    app.world_mut()
        .get_mut::<Transform>(actors[1])
        .unwrap()
        .translation
        .z = -3.;
    app.world_mut()
        .get_mut::<Transform>(actors[0])
        .unwrap()
        .translation
        .x = 999.;
    wait(&mut app, 3);
    compositor.render(&app, false, |lanes| {
        for lane in lanes[super::CENTRE] {
            assert_eq!(lane.owners, [3, 3]);
            assert_eq!(
                Vec4::from_array(lane.overlay),
                Vec4::new(0., 0.25, 0.5, 0.75)
            );
        }
    });
    check_disjoint_buffers(&mut app, &compositor, camera, &actors);
}

// The overlapping scene used one draw per page. Spread the same characters
// across one page to exercise three point buffers and a shared red model.
fn check_disjoint_buffers(
    app: &mut App,
    compositor: &Compositor,
    camera: Entity,
    actors: &[Entity],
) {
    app.world_mut()
        .get_mut::<Transform>(camera)
        .unwrap()
        .translation
        .z = 60.;
    for (&actor, x) in actors.iter().zip([-18., -6., 6., 18.]) {
        app.world_mut()
            .get_mut::<Transform>(actor)
            .unwrap()
            .translation
            .x = x;
    }
    wait(app, 4);
    let world = app.sub_app(RenderApp).world();
    let route = world.resource::<Route>();
    let layout = route.layout(
        app.world(),
        world,
        world.get::<ExtractedView>(route.view).unwrap(),
    );
    assert_eq!(layout.pages.len(), 1);
    let mut inspected = 0;
    compositor.inspect(
        app,
        false,
        |_, samples, _| {
            assert!(samples.iter().any(|s| s[0] != (-1f32).to_bits()));
            inspected += 1;
        },
        |lanes| assert!(lanes.iter().flatten().all(|lane| lane.owners[0] <= 1)),
    );
    assert_eq!(inspected, 4);
}

// The close-up arms exceed High's 16 px cutoff. Move back so the same
// four overlapping clouds actually exercise per-page point removal.
fn check_distant_overlap(app: &mut App, compositor: &Compositor, camera: Entity, middle: Entity) {
    app.world_mut()
        .get_mut::<Transform>(camera)
        .unwrap()
        .translation
        .z = 60.;
    // The opaque middle hides two layers. Red in front still contributes.
    // A single float step below one must let the green rear layer through.
    for (alpha, skipped) in [(1.0, 2), (1.0_f32.next_down(), 0)] {
        app.world_mut()
            .entity_mut(middle)
            .insert(Effect(SurfaceFade::Uniform(alpha)));
        app.update();
        compositor.render(app, false, |lanes| {
            for lane in lanes[super::CENTRE] {
                assert_eq!(lane.owners, [4, 4]);
                assert_eq!(audit::skipped(&lane), skipped);
                assert_eq!(lane.overlay[1] > 0., skipped == 0);
                if skipped == 2 {
                    assert_eq!(Vec4::from_array(lane.overlay), Vec4::new(0.5, 0., 0.5, 1.));
                }
            }
        });
    }
    app.world_mut()
        .get_mut::<Transform>(camera)
        .unwrap()
        .translation
        .z = 12.;
    app.world_mut()
        .entity_mut(middle)
        .insert(Effect(SurfaceFade::Uniform(0.5)));
}

#[test]
#[ignore = "requires High with 4x MSAA and the vanilla models under RWR_DIR"]
fn vanilla_grid() {
    let mut app = high();
    let camera = camera(&mut app, Transform::from_xyz(0., 28., 1250.));
    let actors = spawn_grid(&mut app);
    check_grid(&mut app, camera, &actors);
}

fn spawn_grid(app: &mut App) -> Vec<Entity> {
    let actors = installed_grid(app);
    assert_eq!(actors.len(), 266);
    actors
}

fn installed_grid(app: &mut App) -> Vec<Entity> {
    use bevy_rwr_assets::{parse_animation_asset, parse_voxel_model};
    let clips = parse_animation_asset(&owners::vanilla("soldier_animations.xml")).unwrap();
    let clips = app.world_mut().resource_mut::<Assets<_>>().add(clips);
    let dir = std::path::PathBuf::from(std::env::var_os("RWR_DIR").unwrap())
        .join("media/packages/vanilla/models");
    let mut files = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect::<Vec<_>>();
    files.sort();
    let mut actors = Vec::new();
    for path in files {
        if path.extension().is_none_or(|e| e != "xml") || path.ends_with("soldier_invisible.xml") {
            continue;
        }
        let xml = std::fs::read_to_string(path).unwrap();
        if !xml.contains("<stick") {
            continue;
        }
        let model = app
            .world_mut()
            .resource_mut::<Assets<VoxelModelAsset>>()
            .add(parse_voxel_model(&xml).unwrap());
        let i = u16::try_from(actors.len()).unwrap();
        let x = (f32::from(i % 19) - 9.) * 46.;
        let actor = owners::spawn(app, model, clips.clone(), "running", x);
        app.world_mut()
            .get_mut::<crate::components::PendingVoxelCharacter>(actor)
            .unwrap()
            .transform
            .translation
            .y = (f32::from(i / 19) - 6.5) * 66.;
        actors.push(actor);
    }
    actors
}

fn check_grid(app: &mut App, camera: Entity, actors: &[Entity]) {
    let baseline = begin(app, camera, actors.len());
    let compositor = Compositor::new(app);
    let opaque = compositor.render(app, false, |lanes| {
        assert!(lanes.iter().flatten().any(|s| s.overlay[3] > 0.));
    });
    identical(&baseline, &opaque);
    for actor in actors.iter().step_by(2) {
        app.world_mut()
            .entity_mut(*actor)
            .insert(Effect(SurfaceFade::Uniform(0.5)));
    }
    app.update();
    let mixed = compositor.render(app, false, |lanes| {
        assert!(
            lanes
                .iter()
                .flatten()
                .any(|s| (s.overlay[3] - 0.5).abs() < f32::EPSILON)
        );
    });
    assert_ne!(mixed, opaque);
    app.update();
    identical(&mixed, &compositor.render(app, true, |_| {}));
}
