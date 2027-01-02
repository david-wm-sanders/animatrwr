//! Hold the scene fixed while varying mesh submission, cloud page order
//! and cloud rasterisation. Reverse the camera and rebuild the oracle.
use super::*;
use crate::render::diagnostics::visibility;

pub(super) struct Variant {
    pub(super) compute: Option<ComputePipeline>,
    pub(super) order: [u32; 3],
}

// Inspect the actual candidate list after GPU resolve. Restrict the heads
// to the same central strip used by the independent Stage 2 fragment oracle.
// Its decoder rejects orphan nodes, shared links and incomplete captures.
pub(super) fn check_fragments(world: &World, case: &Case, direct: &Work) {
    let (heads, nodes) = &direct.lists;
    let words = read::<u32>(world, heads, heads.size());
    let mut strip = vec![words[0]];
    for y in Y..Y + HEIGHT {
        let first = 1 + ((y * SIZE + X) * 4) as usize;
        strip.extend_from_slice(&words[first..first + WIDTH as usize * 4]);
    }
    assert_eq!(words[0] as usize, 3 * LANES);
    let nodes = read::<Node>(world, nodes, u64::from(words[0]) * size_of::<Node>() as u64);
    check(
        case.name,
        case.panes,
        case.opaque,
        decode(&strip, &nodes).unwrap(),
    );
}

const SHADER: &str = concat!(
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../bevy_animated_pointclouds/src/render/diagnostics/projection.wgsl"
    )),
    "\n",
    include_str!("crossing.wgsl")
);

#[test]
fn validate_cloud_raster() {
    let module = naga::front::wgsl::parse_str(SHADER).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
}

fn pipeline(device: &RenderDevice) -> ComputePipeline {
    let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("small cloud producer"),
        source: ShaderSource::Wgsl(SHADER.into()),
    });
    device.create_compute_pipeline(&RawComputePipelineDescriptor {
        label: Some("rasterise independent cloud samples"),
        layout: None,
        module: &module,
        entry_point: Some("raster_cloud"),
        compilation_options: default(),
        cache: None,
    })
}

pub(super) fn raster(frame: &Frame, encoder: &mut CommandEncoder, kernel: &ComputePipeline) {
    let world = frame.world;
    let device = world.resource::<RenderDevice>();
    let route = world.resource::<Route>();
    let view = world.get::<ExtractedView>(route.view).unwrap();
    let camera = visibility::camera(view, frame.layout.size, SIDE, 0);
    let (centres, ranges) = world.resource::<SkinningScratch>().posed_centres().unwrap();
    let characters = world.resource::<CloudInstanceTable>();
    let mut rows = Vec::new();
    let mut jobs = Vec::new();
    let mut groups = UVec2::ZERO;
    for &i in frame.layout.pages.iter().flatten() {
        let (slot, row, _) = characters.ready_row(route.draws[i].0).unwrap();
        let range = &ranges[slot as usize];
        assert!((1..=256).contains(&range.len()), "small arm fixture only");
        let rect = frame.layout.words[i];
        groups = groups.max(sparse::extent(rect, SIDE));
        jobs.push([
            rect[0],
            rect[1],
            rect[2],
            rect[3],
            rect[7],
            u32::try_from(rows.len()).unwrap(),
            range.start,
            range.end - range.start,
        ]);
        rows.push(*row);
    }
    assert_eq!(jobs.len(), 2);
    let pool = frame.scratch.pool.as_ref().unwrap();
    let upload = |label, contents, usage| {
        device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some(label),
            contents,
            usage,
        })
    };
    let camera = upload(
        "camera",
        bytemuck::cast_slice(&camera),
        BufferUsages::UNIFORM,
    );
    let rows = upload(
        "cloud rows",
        bytemuck::cast_slice(&rows),
        BufferUsages::STORAGE,
    );
    let jobs = upload(
        "cloud jobs",
        bytemuck::cast_slice(&jobs),
        BufferUsages::STORAGE,
    );
    let bindings = device.create_bind_group(
        "cloud raster",
        &kernel.get_bind_group_layout(0).into(),
        &BindGroupEntries::sequential((
            camera.as_entire_binding(),
            rows.as_entire_binding(),
            centres.as_entire_binding(),
            jobs.as_entire_binding(),
            pool.slots.as_entire_binding(),
            frame.scratch.winners.as_entire_binding(),
        )),
    );
    encoder.clear_buffer(&pool.slots, 0, Some(4));
    let mut pass = encoder.begin_compute_pass(&default());
    pass.set_pipeline(kernel);
    pass.set_bind_group(0, &*bindings, &[]);
    pass.dispatch_workgroups(groups.x, groups.y, 2);
}

// Compare before shading and sorting can hide a wrong owner. Storage order
// can vary, so decode each sparse address using its original draw rectangle.
fn inspect(frame: &Frame, reference: &Evidence) {
    let pool = frame.scratch.pool.as_ref().unwrap();
    let slots = read::<u32>(frame.world, &pool.slots, pool.slots.size());
    assert!(slots[0] <= pool.capacity);
    let winners = read::<[u32; 2]>(frame.world, &frame.scratch.winners, pool.bytes);
    let mut occupied = 0;
    for (draw, &r) in frame.layout.words.iter().enumerate() {
        let [x0, y0, right, bottom, _, _, base, first] = r;
        assert_eq!(r[..7], reference.layout.words[draw][..7]);
        let columns = sparse::extent(r, SIDE).x;
        for y in y0..bottom {
            for x in x0..right {
                let tile = first + (y / SIDE - y0 / SIDE) * columns + x / SIDE - x0 / SIDE;
                let slot = slots[tile as usize];
                let start = base + ((y - y0) * (right - x0) + x - x0) * 4;
                for lane in 0..4 {
                    let [depth, _, _, owner] = reference.winners[(start + lane) as usize];
                    let actual = if slot == u32::MAX {
                        [(-1_f32).to_bits(), 0]
                    } else {
                        let index = ((slot * SIDE + y % SIDE) * SIDE + x % SIDE) * 4 + lane;
                        winners[index as usize]
                    };
                    let context = (draw, x, y, lane);
                    assert_eq!(actual[0], depth, "depth {context:?}");
                    if depth != (-1_f32).to_bits() {
                        occupied += 1;
                        assert_eq!(actual[1], owner, "owner {context:?}");
                    }
                }
            }
        }
    }
    assert!(occupied > 0);
    eprintln!("cloud_samples,{occupied},tiles={}", slots[0]);
}

// The black wall crosses both arms. Two coincident coloured panes at
// the central cloud depth exercise both mesh/mesh and cloud/mesh ties.
fn panes_for(app: &App, camera: Entity, control: &Evidence) -> [Pane; 3] {
    let clip = app.world().get::<Camera>(camera).unwrap().clip_from_view();
    let eye = *app.world().get::<Transform>(camera).unwrap();
    let wall = |x: f32| reference::wall_depth(clip, eye, Vec2::new(x, 128.));
    let depths = [wall(96.), wall(160.)];
    let centre = clouds(control, UVec2::splat(128), 0);
    assert_eq!(centre.len(), 2);
    let nearest = centre
        .iter()
        .max_by(|a, b| a.depth.total_cmp(&b.depth))
        .unwrap();
    let colour = if eye.translation.z > 0. {
        Vec3::X
    } else {
        Vec3::Z
    };
    assert_eq!(nearest.rgba.truncate(), colour * 0.5);
    for (index, x) in [102, 128, 154].into_iter().enumerate() {
        for (lane, offset) in SAMPLES.into_iter().enumerate() {
            let hits = clouds(control, UVec2::new(x, 128), u32::try_from(lane).unwrap());
            let depth = wall(UVec2::new(x, 128).as_vec2().x + offset.x);
            assert_eq!(hits.len(), 2);
            assert_eq!(hits.iter().filter(|hit| hit.depth > depth).count(), index);
        }
    }
    [
        Pane::full(depths, Vec3::ZERO),
        Pane::full([nearest.depth; 2], Vec3::Y),
        Pane::full([nearest.depth; 2], Vec3::ONE),
    ]
}

fn check_view(
    app: &mut App,
    camera: Entity,
    grid: Grid,
    dispatch: Dispatch,
    z: f32,
) -> blake3::Hash {
    *app.world_mut().get_mut::<Transform>(camera).unwrap() =
        Transform::from_xyz(0., 1., z).looking_at(Vec3::Y, Vec3::Y);
    app.update();
    let control = correctness::compare_half_opacity(app, camera);
    let panes = panes_for(app, camera, &control);
    let mut trial = Tiled::new(app, grid, dispatch);
    let device = trial.view.world.resource::<RenderDevice>();
    trial.direct = sort_pipeline(device, "resolve_direct", SampleSort::NetworkEight);
    trial.blend.scene = Some(scene::Scene::new(device, true));
    assert_eq!(trial.view.layout.pages.len(), 2);
    let mut baseline = None;
    // Change one variable at a time and check all combinations. Reversing
    // page order preserves row numbers, point addresses and tie ordinals.
    for compute in [false, true] {
        let kernel = compute.then(|| pipeline(device));
        for reverse_cloud in [false, true] {
            if reverse_cloud {
                trial.view.layout.pages.reverse();
            }
            for order in [
                [0, 1, 2],
                [0, 2, 1],
                [1, 0, 2],
                [1, 2, 0],
                [2, 0, 1],
                [2, 1, 0],
            ] {
                let [a, b, c] = order;
                trial.crossing = Some(Variant {
                    compute: kernel.clone(),
                    order,
                });
                let name = format!("cross-{z}-compute{compute}-pages{reverse_cloud}-mesh{a}{b}{c}");
                let case = Case {
                    name: &name,
                    panes: &panes,
                    background: Vec4::W,
                    opaque: 0.,
                };
                let (_, hash, attempts) = trial.verify_frame(Some(&control), &case);
                assert_eq!(attempts, 3 * LANES);
                inspect(&trial.frame(), &control);
                assert_eq!(hash, *baseline.get_or_insert(hash));
            }
        }
        trial.view.layout.pages.reverse();
    }
    baseline.unwrap()
}

#[test]
#[ignore = "requires supervised 4x HDR GPU trial"]
fn cloud_and_mesh_order() {
    let label = supervised_case();
    let (candidate, case) = Dispatch::comparison(&label);
    let grid = Grid::parse(case, "crossing").unwrap();
    assert_eq!(grid.width, SIZE);
    let (mut app, camera) = fixture_app(&label, grid);
    let front = check_view(&mut app, camera, grid, candidate, 12.);
    let back = check_view(&mut app, camera, grid, candidate, -12.);
    assert_ne!(front, back);
    driver::summary(&mut app, &label).unwrap();
}
