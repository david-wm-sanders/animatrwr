//! Plan 37 4E. Replay scissored mesh bins over a frozen cloud gather.
//! One scratch allocation is reused only after the tile's compute pass.
use super::*;
use overdraw::masks;
mod live;
mod timing;
mod verify;

// One reserved slot per head. Overflow can use the rest of the tile pool.
const BASE: u32 = 1;

fn layers(mid: f32, tilted: bool) -> Vec<Pane> {
    let mut panes: Vec<_> = (0..4)
        .map(|i| {
            Pane::new(
                Rect::new(96., 112., 160., 144.),
                [mid; 2],
                [Vec3::X, Vec3::Y, Vec3::Z, Vec3::ONE][i].extend(0.5),
            )
        })
        .collect();
    panes.push(Pane::new(
        Rect::new(103.25, 115.5, 146.75, 139.25),
        if tilted {
            [mid * 0.5, mid * 1.5]
        } else {
            [mid; 2]
        },
        Vec4::new(1., 1., 0., 0.5),
    ));
    panes.push(Pane::new(
        Rect::new(144., 129., 159., 143.),
        [mid; 2],
        Vec4::new(0., 1., 1., 0.5),
    ));
    panes
}

const TOP: u32 = 112;
const ROWS: u32 = 32;
const HEADER: u64 = 20;
const BUDGET: u64 = 256 * 1024;

#[derive(Clone, Copy, Debug)]
enum Layout {
    Samples,
    Masks,
}

impl Layout {
    const fn lanes(self) -> u32 {
        match self {
            Self::Samples => 4,
            Self::Masks => 1,
        }
    }

    const fn stride(self) -> u32 {
        match self {
            Self::Samples => 32,
            Self::Masks => 20,
        }
    }

    fn writer(self, side: u32) -> String {
        let (source, codec) = match self {
            Self::Samples => (
                include_str!("../../capture.wgsl").to_owned(),
                masks::Format::Full.source(),
            ),
            Self::Masks => (masks::centre_shader(), masks::Format::Compact.source()),
        };
        let count = side * side * self.lanes();
        format!(
            "{source}\n{codec}\nconst BATCH_SIDE = {side}u;\nconst HEAD_COUNT = {count}u;\n{}",
            include_str!("../../batch_capture.wgsl")
        )
    }

    fn reader(self, side: u32) -> String {
        let reader = match self {
            Self::Samples => FLOAT_READER.to_owned(),
            Self::Masks => masks::Format::Compact.reader(),
        };
        format!(
            "{reader}\nconst BATCH_SIDE = {side}u;\n{}",
            include_str!("../../batch_resolve.wgsl")
        )
    }
}

#[test]
fn validate_batch_shaders() {
    for layout in [Layout::Samples, Layout::Masks] {
        for source in [layout.writer(8), shader_with_records(&layout.reader(8))] {
            let module = naga::front::wgsl::parse_str(&source).unwrap();
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .unwrap();
        }
    }
}

struct Tile {
    x: u32,
    y: u32,
    clouds: u32,
    draws: Vec<u32>,
}

// Projected bounds conservatively include both triangles of a pane.
// Scissoring preserves the viewport's subpixel sample positions.
fn bins(side: u32, panes: &[Pane], order: &[u32], clouds: &[[u32; 8]]) -> Vec<Tile> {
    assert!(matches!(side, 8 | 16));
    let screen = UVec2::splat(SIZE).as_vec2() * 0.5;
    let bounds: Vec<_> = panes
        .iter()
        .map(|p| {
            let mut r = Rect {
                min: Vec2::splat(f32::INFINITY),
                max: Vec2::splat(f32::NEG_INFINITY),
            };
            for [x, y, _, w] in p.corners {
                assert!(w > 0.);
                let xy = (Vec2::new(x, -y) / w + Vec2::ONE) * screen;
                r.min = r.min.min(xy);
                r.max = r.max.max(xy);
            }
            r
        })
        .collect();
    let mut tiles = Vec::new();
    for y in (TOP..TOP + ROWS).step_by(side as usize) {
        for x in (X..X + WIDTH).step_by(side as usize) {
            let area = Rect::from_corners(
                UVec2::new(x, y).as_vec2(),
                UVec2::new(x + side, y + side).as_vec2(),
            );
            let draws = order
                .iter()
                .copied()
                .filter(|&id| !area.intersect(bounds[id as usize]).is_empty())
                .collect();
            let mut mask = 0;
            for (i, &[x0, y0, x1, y1, ..]) in clouds.iter().enumerate() {
                if x < x1 && y < y1 && x + side > x0 && y + side > y0 {
                    mask |= 1 << i;
                }
            }
            tiles.push(Tile {
                x,
                y,
                clouds: mask,
                draws,
            });
        }
    }
    tiles
}

enum GeometrySource {
    Panes(Layout),
    Triangles,
}

struct Batch {
    vertices: u32,
    side: u32,
    layout: Layout,
    capture: RenderPipeline,
    resolve: ComputePipeline,
    validate: ComputePipeline,
    clouds: ComputePipeline,
    blend: RenderPipeline,
    heads: Buffer,
    nodes: Buffer,
    output: Buffer,
}

impl Batch {
    fn new(trial: &Tiled, side: u32, layout: Layout) -> Self {
        Self::allocate(
            trial.view.world.resource(),
            trial.grid,
            side,
            GeometrySource::Panes(layout),
        )
    }

    fn allocate(device: &RenderDevice, grid: Grid, side: u32, source: GeometrySource) -> Self {
        let storage = |size| {
            device.create_buffer(&BufferDescriptor {
                label: Some("tile scratch"),
                size,
                mapped_at_creation: false,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
            })
        };
        let (layout, vertex, entry, vertices, source) = match source {
            GeometrySource::Triangles => (
                Layout::Samples,
                "mesh_vertex",
                "capture_mesh",
                3,
                live::shader(side),
            ),
            GeometrySource::Panes(layout) => {
                let entry = match layout {
                    Layout::Samples => "capture_samples",
                    Layout::Masks => "capture_masks",
                };
                (layout, "vertex", entry, 6, layout.writer(side))
            }
        };
        let shader = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("tile capture"),
            source: ShaderSource::Wgsl(source.into()),
        });
        let reader = layout.reader(side);
        let kernel = |name| sort_records(device, name, SampleSort::NetworkEight, &reader);
        let count = side * side * layout.lanes();
        Self {
            side,
            layout,
            vertices,
            capture: gpu::mesh_pipeline_with_vertex(device, &shader, vertex, entry, true),
            resolve: kernel("resolve_batch"),
            validate: kernel("validate_frame"),
            clouds: kernel("finish_clouds"),
            blend: blend::Blend::render(device, "blend_batch"),
            heads: storage(HEADER + u64::from(2 * count + 2) * 4),
            nodes: storage(BUDGET),
            output: storage(grid.bytes),
        }
    }

    fn prepare(&self, trial: &Tiled, panes: &[Pane], inputs: &Inputs, primary: u32) -> Plan {
        let view = &trial.view;
        let tiles = bins(self.side, panes, &inputs.order, &view.layout.words);
        self.bind(
            &trial.frame(),
            &view.mesh.opaque,
            &inputs.panes,
            tiles,
            primary,
            None,
        )
    }

    fn active_tiles(&self, frame: &Frame, tiles: &[Tile]) -> Vec<u32> {
        let size = frame.layout.size;
        let grid = Grid::new(size.x, size.y);
        let mut active = vec![0_u32; grid.count];
        for (draw, &[x0, y0, x1, y1, ..]) in frame.layout.words.iter().enumerate() {
            for y in y0 / SIDE..y1.div_ceil(SIDE) {
                for x in x0 / SIDE..x1.div_ceil(SIDE) {
                    active[(y * grid.groups + x) as usize] |= 1 << draw;
                }
            }
        }
        for t in tiles {
            if t.clouds == 0 && t.draws.is_empty() {
                continue;
            }
            for y in t.y / SIDE..(t.y + self.side).min(size.y) / SIDE {
                for x in t.x / SIDE..(t.x + self.side).min(size.x) / SIDE {
                    active[(y * grid.groups + x) as usize] |= MESH;
                }
            }
        }
        active
    }

    fn bind(
        &self,
        frame: &Frame,
        depth: &TextureView,
        geometry: &Buffer,
        tiles: Vec<Tile>,
        primary: u32,
        mut uploads: Option<&mut live::uploads::Uploads>,
    ) -> Plan {
        let device = frame.world.resource::<RenderDevice>();
        let size = frame.layout.size;
        assert_eq!(size % SIDE, UVec2::ZERO);
        let view = MixedInputs {
            depth,
            region: [0, 0, size.x, size.y],
        };
        let capacity = u32::try_from(self.nodes.size()).unwrap() / self.layout.stride();
        assert!(primary <= capacity / (self.side * self.side * self.layout.lanes()));
        let data: Vec<_> = tiles
            .iter()
            .map(|t| [capacity, t.x, t.y, t.clouds, primary])
            .collect();
        let headers = live::uploads::upload(
            frame.world,
            uploads.as_deref_mut().map(|u| &mut u.headers),
            BufferInitDescriptor {
                label: Some("tile origins and draw masks"),
                contents: bytemuck::cast_slice(&data),
                usage: BufferUsages::COPY_SRC,
            },
        );
        let active = self.active_tiles(frame, &tiles);
        let directory = live::uploads::upload(
            frame.world,
            uploads.map(|u| &mut u.directory),
            BufferInitDescriptor {
                label: Some("batch blend tiles"),
                contents: bytemuck::cast_slice(&active),
                usage: BufferUsages::STORAGE,
            },
        );
        let capture = device.create_bind_group(
            "tile capture",
            &self.capture.get_bind_group_layout(0).into(),
            &DynamicBindGroupEntries::new_with_indices((
                (0, geometry.as_entire_binding()),
                (1, depth),
                (3, self.heads.as_entire_binding()),
                (7, self.nodes.as_entire_binding()),
            )),
        );
        let resolve = view.bind(
            frame,
            &self.heads,
            &self.nodes,
            &self.output,
            Vec4::ZERO,
            &self.resolve,
        );
        let clouds = view.bind(
            frame,
            &directory,
            &self.nodes,
            &self.output,
            Vec4::ZERO,
            &self.clouds,
        );
        let validate = device.create_bind_group(
            "tile overflow",
            &self.validate.get_bind_group_layout(0).into(),
            &DynamicBindGroupEntries::new_with_indices((
                (7, self.nodes.as_entire_binding()),
                (8, self.output.as_entire_binding()),
                (10, self.heads.as_entire_binding()),
                (
                    11,
                    frame
                        .scratch
                        .pool
                        .as_ref()
                        .unwrap()
                        .slots
                        .as_entire_binding(),
                ),
                (13, frame.scratch.winners.as_entire_binding()),
            )),
        );
        Plan {
            clouds,
            directory,
            tiles,
            headers,
            capture,
            resolve,
            validate,
        }
    }

    fn record(
        &self,
        trial: &Tiled,
        encoder: &mut CommandEncoder,
        plan: &Plan,
        audit: Option<&Buffer>,
    ) {
        self.encode(
            encoder,
            plan,
            &trial.view.mesh.list_depth,
            trial.grid,
            audit,
        );
        trial.blend.record(
            encoder,
            &trial.view,
            &self.output,
            Some((&plan.directory, Some(&self.blend))),
            Vec4::ZERO,
        );
    }

    fn encode(
        &self,
        encoder: &mut CommandEncoder,
        plan: &Plan,
        depth: &TextureView,
        grid: Grid,
        audit: Option<&Buffer>,
    ) {
        encoder.clear_buffer(&self.output, 0, None);
        let status = self.heads.size() - 4;
        encoder.clear_buffer(&self.heads, status, None);
        for (i, tile) in plan.tiles.iter().enumerate() {
            encoder.copy_buffer_to_buffer(&plan.headers, i as u64 * HEADER, &self.heads, 0, HEADER);
            encoder.clear_buffer(&self.heads, HEADER, Some(status - HEADER));
            if !tile.draws.is_empty() {
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    depth_stencil_attachment: Some(gpu::depth_target(depth, 0.)),
                    ..default()
                });
                pass.set_pipeline(&self.capture);
                pass.set_bind_group(0, &*plan.capture, &[]);
                pass.set_scissor_rect(
                    tile.x,
                    tile.y,
                    self.side.min(grid.width - tile.x),
                    self.side.min(grid.height - tile.y),
                );
                for &id in &tile.draws {
                    pass.draw(0..self.vertices, id..id + 1);
                }
            }
            if tile.clouds != 0 || !tile.draws.is_empty() {
                let mut pass = encoder.begin_compute_pass(&default());
                pass.set_pipeline(&self.resolve);
                pass.set_bind_group(0, &*plan.resolve, &[]);
                pass.dispatch_workgroups(self.side / 8, self.side / 8, 4);
            }
            if let Some(log) = audit {
                let start = i as u64 * (self.heads.size() + self.nodes.size());
                encoder.copy_buffer_to_buffer(&self.heads, 0, log, start, self.heads.size());
                encoder.copy_buffer_to_buffer(
                    &self.nodes,
                    0,
                    log,
                    start + self.heads.size(),
                    self.nodes.size(),
                );
            }
        }
        {
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(&self.clouds);
            pass.set_bind_group(0, &*plan.clouds, &[]);
            let [x, y] = grid.workgroups();
            pass.dispatch_workgroups(x, y, 4);
        }
        {
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(&self.validate);
            pass.set_bind_group(0, &*plan.validate, &[]);
            let [x, y] = grid.workgroups();
            pass.dispatch_workgroups(x, y, 4);
        }
    }
}

struct Plan {
    clouds: BindGroup,
    directory: Buffer,
    tiles: Vec<Tile>,
    headers: Buffer,
    capture: BindGroup,
    resolve: BindGroup,
    validate: BindGroup,
}

fn scene(panes: &[Pane]) -> Case<'_> {
    Case {
        name: "batch",
        panes,
        background: Vec4::ZERO,
        opaque: 0.,
    }
}

#[test]
#[ignore = "supervised 4x tile spill and scratch reuse"]
fn tile_batches() {
    let label = supervised_case();
    let (dispatch, case) = Dispatch::comparison(&label);
    let grid = Grid::new(SIZE, SIZE);
    let (mut app, camera) = fixture_app(&label, grid);
    let control = correctness::compare_half_opacity(&mut app, camera);
    // Bevy stops updating here. Continue the supervisor's frame sequence
    // only after each manual submission has completed its GPU readback.
    driver::summary(&mut app, &label).unwrap();
    let mut frame = driver::completed(&app);
    let mut guard = app
        .sub_app_mut(RenderApp)
        .world_mut()
        .remove_resource::<supervision::Guard>()
        .unwrap();
    let mut completed = || {
        frame += 1;
        guard.progress(frame, false).unwrap();
    };
    let mut trial = Tiled::new(&app, grid, dispatch);
    trial.direct = sort_pipeline(
        trial.view.world.resource(),
        "resolve_direct",
        SampleSort::NetworkEight,
    );
    trial.blend.scene = Some(scene::Scene::new(trial.view.world.resource(), false));
    let depths = clouds(&control, UVec2::splat(128), 0);
    assert_eq!(depths.len(), 2);
    let mid = f32::midpoint(depths[0].depth, depths[1].depth);
    assert_ne!(mid, depths[0].depth);
    match case {
        "batch,256" => verify::run(&trial, mid, &mut completed),
        "batch-cost,256" | "batch-desc-cost,256" => {
            timing::run(&trial, mid, case.contains("desc"), &mut completed);
        }
        _ => panic!("unsupported tile batch case"),
    }
    guard.progress(frame, true).unwrap();
}
