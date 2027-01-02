//! Compare identical geometry supplied through three layouts and through one.
//! Only the packed test inputs are injected. Static extraction, view ordering,
//! camera fades, private surfaces and OIT use the plugin's normal systems.
use super::{
    capacity::Policy,
    fixed::{Geometry, PositionColour},
    groups::Source,
    pipelines::Slot,
    *,
};
use crate::{
    SkinnedUniforms, VoxelCameraFade, VoxelCameraFadeRange, VoxelPoint, VoxelPosition,
    VoxelRenderStatus,
    point_buffer::pack_points,
    point_pool::tests::read_range_on,
    render::test_support::{
        camera::{camera_on, render_id, viewport},
        scene::panel,
        screenshot, supervised_device, update_until,
    },
};
use bevy::{
    camera::{Hdr, primitives::Aabb},
    core_pipeline::tonemapping::DebandDither,
    render::{
        render_resource::{Buffer, BufferInitDescriptor, BufferUsages},
        storage::ShaderBuffer,
    },
};
use bevy_msaa_oit::{MsaaOit, MsaaOitPlugin};

mod admission;
mod workloads;

const SIDE: u32 = 256;
const N: u32 = 169;
const NUM: usize = 4;

#[derive(Resource)]
pub(super) struct Fixture {
    actors: [(Entity, GpuCloudInstance); NUM],
    vanilla: LayoutId,
    extended: LayoutId,
    points: Buffer,
    reference: Buffer,
    short: Buffer,
    long: Buffer,
    mixed: bool,
}
impl Fixture {
    pub fn subject(&self, main: Entity) -> Option<Subject<'_>> {
        let i = self.actors.iter().position(|(id, _)| *id == main)?;
        if self.mixed && i == 0 {
            return None;
        }
        let (id, points, poses) = if self.mixed && i == 2 {
            (self.extended, &self.points, &self.long)
        } else {
            (
                self.vanilla,
                if self.mixed {
                    &self.points
                } else {
                    &self.reference
                },
                &self.short,
            )
        };
        let mut row = self.actors[i].1;
        if self.mixed {
            row.point_offset = 3 * N - row.point_offset;
        }
        Some(Subject {
            source: Source {
                id,
                pages: [points, poses].into(),
            },
            row,
            count: N,
        })
    }
}
fn upload<T: bytemuck::Pod>(device: &RenderDevice, items: &[T]) -> Buffer {
    device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("Mixed cloud control"),
        contents: bytemuck::cast_slice(items),
        usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
    })
}
fn setup(app: &mut App) -> (Entity, [Entity; NUM]) {
    let device = app.world().resource::<RenderDevice>().clone();
    let cam = camera_on(
        app,
        0,
        viewport(0, 0, SIDE, SIDE),
        Vec3::Z * 48.,
        UVec2::splat(SIDE),
    );
    app.world_mut().entity_mut(cam).insert((
        Hdr,
        DebandDither::Disabled,
        VoxelRasterCamera,
        MsaaOit::default(),
        VoxelCameraFade,
        VoxelCameraFadeRange::new(0., 96.).unwrap(),
    ));
    let mut packed = Vec::new();
    let actors = std::array::from_fn(|i| {
        let transform = Transform::from_xyz([-3., 2., 0., 3.][i], 0., 0.);
        let colour = [0xff00_00ff_u32, 0xff00_ff00, 0xffff_0000, 0xff00_ffff][i];
        let mut fixed = vec![];
        for x in -6..=6 {
            for y in -6..=6 {
                let position = VoxelPosition::new(x, y, 0).unwrap();
                packed.push(VoxelPoint {
                    position,
                    color: LinearRgba::from_u8_array(colour.to_le_bytes()),
                    bone_index: if i == 2 { 31 } else { 0 },
                });
                fixed.push(PositionColour {
                    position: position.as_ivec3().as_vec3().to_array(),
                    colour,
                });
            }
        }
        let geometry = app
            .world_mut()
            .resource_scope(|world, mut pool: Mut<Geometry>| {
                pool.allocate(
                    &device,
                    &mut world.resource_mut::<Assets<ShaderBuffer>>(),
                    fixed.into_boxed_slice(),
                )
                .unwrap()
            });
        let id = app
            .world_mut()
            .spawn((
                geometry,
                transform,
                SkinnedUniforms::default(),
                Aabb::from_min_max(Vec3::splat(-15.), Vec3::splat(15.)),
            ))
            .id();
        let row = GpuCloudInstance::new(
            &transform.into(),
            0,
            u32::try_from(i).unwrap() * N,
            &SkinnedUniforms::default(),
        )
        .unwrap();
        (id, row)
    });
    // The mixed upload runs backwards relative to the homogeneous control.
    let reversed: Vec<_> = packed
        .as_chunks::<{ N as usize }>()
        .0
        .iter()
        .rev()
        .flatten()
        .copied()
        .collect();
    let points = upload(&device, &pack_points(&reversed));
    for p in &mut packed {
        if p.bone_index == 31 {
            p.bone_index = 16;
        }
    }
    let reference = upload(&device, &pack_points(&packed));
    let registry = app.sub_app(RenderApp).world().resource::<Registry>();
    let fixture = Fixture {
        actors,
        vanilla: registry.get::<Vanilla>().unwrap().id(),
        extended: registry.get::<registry::Extended>().unwrap().id(),
        points,
        reference,
        short: upload(&device, &[Mat4::IDENTITY; 17]),
        long: upload(&device, &[Mat4::IDENTITY; 32]),
        mixed: true,
    };
    app.sub_app_mut(RenderApp).insert_resource(fixture);
    (cam, actors.map(|a| a.0))
}

fn view(app: &App, cam: Entity) -> &Layers {
    &app.sub_app(RenderApp).world().resource::<Views>().states[&render_id(app, cam)]
}
fn read(app: &App, cam: Entity, slot: Slot) -> Vec<u8> {
    let w = app.sub_app(RenderApp).world();
    let buffer = &view(app, cam).passes[0].buffers[&slot];
    read_range_on(w.resource(), w.resource(), buffer, 0, buffer.size())
}
fn capture(app: &mut App, cam: Entity, mixed: bool, policy: Policy, partial: usize) -> Vec<u8> {
    let render = app.sub_app_mut(RenderApp).world_mut();
    render.resource_mut::<Fixture>().mixed = mixed;
    render.resource_mut::<Views>().capacity_override = Some(policy);
    app.update();
    update_until(app, |a| {
        a.world()
            .resource::<VoxelRenderStatus>()
            .raster(cam)
            .is_some_and(|r| r.matches_request() && r.partial == partial)
    });
    let image = screenshot(app, cam);
    let layers = view(app, cam);
    assert_eq!(layers.passes.len(), partial + usize::from(partial < NUM));
    let p = &layers.passes[0];
    if partial == 0 {
        assert_eq!(p.groups.extra_inputs().count(), if mixed { 2 } else { 0 });
        assert_eq!(p.reservation.layout.points, 4 * N);
    }
    if matches!(policy, Policy::Forced(_)) {
        assert_ne!(read(app, cam, Slot::Status), [0; 4]);
    }
    image
}

fn compare(app: &mut App, cam: Entity, n: usize) -> Vec<u8> {
    eprintln!("checking {n} fades");
    let reference = capture(app, cam, false, Policy::Fixed, n);
    let raw = (n == 0).then(|| read(app, cam, Slot::Raw));
    let mixed = capture(app, cam, true, Policy::Adaptive, n);
    assert!(mixed == reference, "mixed pixels differed for {n} fades");
    if let Some(raw) = raw {
        assert!(
            read(app, cam, Slot::Raw) == raw,
            "per-sample depth or rank changed"
        );
    }
    mixed
}

// Brute-force each rectangle against the four sample positions and compare
// the raw depth and winning rank before outlines or colour conversion.
fn verify_samples(app: &App, cam: Entity) {
    let records = read(app, cam, Slot::Records);
    let raw = read(app, cam, Slot::Raw);
    let samples: &[[u32; 2]] = bytemuck::cast_slice(&raw);
    let mut ranks = vec![(0u32, 0u32); samples.len()];
    let mut ties = 0;
    for (rank, &[x0, y0, x1, y1, z, _]) in
        (0u32..).zip(bytemuck::cast_slice::<_, [u32; 6]>(&records))
    {
        for y in y0 / 256..y1.div_ceil(256) {
            for x in x0 / 256..x1.div_ceil(256) {
                let index = ((y / 8 * (SIDE / 8) + x / 8) * 64 + y % 8 * 8 + x % 8) * 4;
                for (lane, (dx, dy)) in [(96, 32), (224, 96), (32, 160), (160, 224)]
                    .into_iter()
                    .enumerate()
                {
                    if (x0..x1).contains(&(x * 256 + dx)) && (y0..y1).contains(&(y * 256 + dy)) {
                        let best = &mut ranks[index as usize + lane];
                        ties += usize::from(best.0 == z && best.1 / N != rank / N);
                        *best = (*best).max((z, rank));
                    }
                }
            }
        }
    }
    assert!(ties > 0);
    assert!(ranks.as_chunks::<4>().0.iter().any(|p| p[0] != p[1]));
    for (&[depth, key], (z, rank)) in samples.iter().zip(ranks) {
        if z == 0 {
            assert_eq!(key, 0);
        } else {
            assert_eq!((depth, key), (z, rank * 2 + 1));
        }
    }
}

fn measure(app: &mut App, cam: Entity, mixed: bool, fades: usize) {
    capture(app, cam, mixed, Policy::Fixed, fades);
    let d = app.world().resource::<RenderDevice>().clone();
    let mut elapsed = vec![];
    for i in 0..35 {
        let start = std::time::Instant::now();
        app.update();
        d.poll(gpu_benchmark::readback_wait()).unwrap();
        if i >= 4 {
            elapsed.push(start.elapsed().as_micros());
        }
    }
    elapsed.sort_unstable();
    let passes = &view(app, cam).passes;
    let stages =
        passes.iter().map(|p| p.ready.stages.len()).sum::<usize>() - fades.saturating_sub(1);
    let records = passes
        .iter()
        .map(|p| p.buffers[&Slot::Records].size())
        .sum::<u64>();
    let private = passes.iter().map(|p| p.reservation.private).sum::<u64>();
    eprintln!(
        "mixed={mixed} fades={fades} stages={stages} records={records} private={private} median_us={}",
        elapsed[15]
    );
}

// Move the same cluster behind, across and in front of the static surface.
// Only the reference uses matrix 16. The extended page uses matrix 31.
fn move_blue(app: &App, matrix: Mat4) {
    let w = app.sub_app(RenderApp).world();
    let fixture = w.resource::<Fixture>();
    let queue = w.resource::<RenderQueue>();
    for (page, bone) in [(&fixture.short, 16_u64), (&fixture.long, 31)] {
        queue.write_buffer(page, 64 * bone, bytemuck::bytes_of(&matrix));
    }
}
fn cross(app: &mut App, cam: Entity, fades: usize) {
    let mut pictures = vec![];
    for z in [-2., 2., 0.] {
        let matrix = Mat4::from_translation(Vec3::Z * z);
        move_blue(app, matrix);
        pictures.push(compare(app, cam, fades));
        if fades == 0 {
            verify_samples(app, cam);
        } else {
            super::fades::tests::compare(app, cam, fades, None);
        }
    }
    assert!(pictures[0] != pictures[1]);
}

// Cross a participating mesh while all four private surfaces are active.
// Compare the final pixels both to the homogeneous control and to independently
// sorted per-sample winners. A cloud-only image could otherwise pass parity.
fn cross_glass(app: &mut App, cam: Entity) {
    let pane = panel(
        app,
        Vec3::Z * 0.37,
        Color::linear_rgba(1., 0., 0., 0.5),
        true,
    );
    app.world_mut()
        .entity_mut(pane)
        .insert(bevy_msaa_oit::MsaaOitParticipant);
    for (z, plane) in [(-2., -0.37), (2., 0.37)] {
        app.world_mut()
            .get_mut::<Transform>(pane)
            .unwrap()
            .translation
            .z = plane;
        move_blue(app, Mat4::from_translation(Vec3::Z * z));
        let expected = super::fades::tests::compare(app, cam, NUM, Some(plane));
        assert!(compare(app, cam, NUM) == expected);
    }
    app.world_mut().despawn(pane);
    move_blue(app, Mat4::IDENTITY);
}

fn check_fades(app: &mut App, cam: Entity, actors: [Entity; NUM]) {
    for (i, actor) in actors.into_iter().enumerate() {
        app.world_mut()
            .entity_mut(actor)
            .insert(crate::proximity::CameraCapsule::default());
        compare(app, cam, i + 1);
    }
    cross(app, cam, NUM);
    let plain = super::fades::tests::compare(app, cam, NUM, None);
    cross_glass(app, cam);
    assert!(super::fades::tests::compare(app, cam, NUM, None) == plain);
    for mixed in [true, false, false, true] {
        measure(app, cam, mixed, NUM);
    }
    let parent = app
        .world_mut()
        .spawn((
            Transform::default(),
            Visibility::Visible,
            crate::VoxelSelectionGlow::default(),
        ))
        .add_child(actors[0])
        .id();
    update_until(app, |a| view(a, cam).glow.is_some());
    assert!(compare(app, cam, NUM) != plain);
    app.world_mut()
        .entity_mut(parent)
        .remove::<crate::VoxelSelectionGlow>();
    for actor in actors {
        app.world_mut()
            .entity_mut(actor)
            .remove::<crate::proximity::CameraCapsule>();
    }
}
fn trial(app: &mut App) {
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Registry>()
        .reverse_for_trial();
    let (cam, actors) = setup(app);
    let wall = panel(app, Vec3::NEG_Z * 6., Color::BLACK, false);
    let first = compare(app, cam, 0);
    verify_samples(app, cam);
    cross(app, cam, 0);
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Views>()
        .reverse_groups = true;
    assert!(compare(app, cam, 0) == first);
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Views>()
        .reverse_groups = false;
    assert!(first.as_chunks::<4>().0.iter().any(|p| p[0] > 128));
    for policy in [Policy::Fixed, Policy::Forced(1)] {
        assert!(capture(app, cam, true, policy, 0) == first);
    }
    // Change the extended pose page without disturbing its neighbours.
    let device = app.world().resource::<RenderDevice>().clone();
    let mut matrices = [Mat4::IDENTITY; 32];
    matrices[31] = Mat4::from_translation(Vec3::new(-2., 2., 2.));
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Fixture>()
        .long = upload(&device, &matrices);
    let moved = capture(app, cam, true, Policy::Fixed, 0);
    assert!(moved != first);
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Fixture>()
        .long = upload(&device, &[Mat4::IDENTITY; 32]);
    assert!(capture(app, cam, true, Policy::Fixed, 0) == first);
    app.world_mut()
        .get_mut::<Transform>(cam)
        .unwrap()
        .translation
        .x = 0.625;
    assert!(compare(app, cam, 0) != first);
    app.world_mut()
        .get_mut::<Transform>(wall)
        .unwrap()
        .translation
        .z = 6.;
    assert!(
        compare(app, cam, 0)
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[..3] == [0; 3])
    );
    app.world_mut().despawn(wall);
    app.world_mut()
        .get_mut::<Transform>(cam)
        .unwrap()
        .translation
        .x = 0.;
    check_fades(app, cam, actors);
    for mixed in [false, true, true, false] {
        measure(app, cam, mixed, 0);
    }
    app.world_mut().insert_resource(VoxelRasterBudget(1));
    update_until(app, |a| {
        a.world()
            .resource::<VoxelRenderStatus>()
            .raster(cam)
            .is_some_and(|r| r.issue == Some(Issue::Budget))
    });
    assert!(
        !app.sub_app(RenderApp)
            .world()
            .resource::<Views>()
            .owns(render_id(app, cam))
    );
}
#[test]
#[ignore = "supervised three-layout Ultra comparison"]
fn three_layouts() {
    run(trial);
}
fn run(test: fn(&mut App)) {
    run_with(
        crate::VoxelRenderPreferences::new(VoxelPath::ComputeDirect, default()),
        test,
    );
}
fn run_with(request: crate::VoxelRenderPreferences, test: fn(&mut App)) {
    supervised_device(
        |app, _| {
            app.insert_resource(request)
                .insert_resource(VoxelRasterBudget(256 << 20))
                .add_plugins((
                    MsaaOitPlugin,
                    crate::VoxelAnimPlugin,
                    fixed::StaticCloudPlugin,
                ));
        },
        test,
    );
}

#[test]
#[ignore = "supervised mixed point effects"]
fn point_appearance() {
    run(|app| {
        let (cam, actors) = setup(app);
        let base = compare(app, cam, 0);
        let raw = read(app, cam, Slot::Raw);
        let mut effect = PointEffect {
            tint: Vec3::splat(0.5),
            band: None,
        };
        for actor in actors {
            app.world_mut().entity_mut(actor).insert(effect);
        }
        let tinted = compare(app, cam, 0);
        assert!(tinted != base);
        assert!(raw == read(app, cam, Slot::Raw));
        assert!(capture(app, cam, true, Policy::Forced(1), 0) == tinted);
        for pair in read(app, cam, Slot::Sources).as_chunks::<8>().0 {
            assert!(pair[4..7].contains(&128));
            assert_eq!(pair[7], 255);
        }
        effect.band = Some(Vec2::new(-6., 6.));
        for (n, i) in [0, 2, 1, 3].into_iter().enumerate() {
            app.world_mut().entity_mut(actors[i]).insert(effect);
            assert!(compare(app, cam, n + 1) != tinted);
        }
        super::fades::tests::compare(app, cam, NUM, None);
        let w = app.sub_app(RenderApp).world();
        for p in &view(app, cam).passes {
            let b = &p.buffers[&Slot::Sources];
            let data = read_range_on(w.resource(), w.resource(), b, 0, b.size());
            for col in data.as_chunks::<{ 8 * 13 }>().0 {
                assert_eq!(col[7], 255);
                assert!((127..=128).contains(&col[6 * 8 + 7]));
                assert_eq!(col[12 * 8 + 7], 0);
            }
        }
        let pipelines = w.resource::<Views>().pipes.len();
        // Only the blue panel moves. Its centre row now has posed Y=2,
        // so (1 - smoothstep(-6, 6, 2)) * 255 rounds to 66.
        move_blue(app, Mat4::from_translation(Vec3::Y * 2.));
        app.world_mut()
            .entity_mut(actors[0])
            .insert(crate::proximity::CameraCapsule::default());
        compare(app, cam, NUM);
        super::fades::tests::compare(app, cam, NUM, None);
        let world = app.sub_app(RenderApp).world();
        let mut mids: Vec<_> = view(app, cam)
            .passes
            .iter()
            .map(|p| {
                let b = &p.buffers[&Slot::Sources];
                read_range_on(world.resource(), world.resource(), b, 0, b.size())[6 * 8 + 7]
            })
            .collect();
        mids.sort_unstable();
        assert_eq!(mids[0], 66);
        assert!(mids[1..].iter().all(|a| (127..=128).contains(a)));
        app.world_mut()
            .entity_mut(actors[0])
            .remove::<crate::proximity::CameraCapsule>();
        move_blue(app, Mat4::IDENTITY);
        effect.band = Some(Vec2::new(-10., -8.));
        for actor in actors {
            app.world_mut().entity_mut(actor).insert(effect);
        }
        assert!(
            compare(app, cam, NUM)
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[..3] == [0; 3])
        );
        for actor in actors {
            app.world_mut().entity_mut(actor).remove::<PointEffect>();
        }
        assert!(compare(app, cam, 0) == base);
        assert_eq!(
            app.sub_app(RenderApp)
                .world()
                .resource::<Views>()
                .pipes
                .len(),
            pipelines
        );
    });
}

#[test]
#[ignore = "supervised frozen point appearance and source alpha admission"]
fn frozen_appearance() {
    run(check_frozen);
}
fn check_frozen(app: &mut App) {
    use crate::render::test_support::scene::{child, running_cowboy, spawn_actor};
    use bevy::{camera::visibility::RenderLayers, ecs::system::RunSystemOnce};
    let cam = camera_on(
        app,
        0,
        viewport(0, 0, SIDE, SIDE),
        Vec3::Z * 100.,
        UVec2::splat(SIDE),
    );
    app.world_mut()
        .entity_mut(cam)
        .insert((Hdr, DebandDither::Disabled, VoxelRasterCamera));
    app.world_mut().get_mut::<Camera>(cam).unwrap().clear_color = Color::NONE.into();
    let (mut model, clip) = running_cowboy();
    let y = model.rest_pose_center.y;
    let actor = spawn_actor(app, model.clone(), clip.clone(), 0.2);
    let ready = |a: &App, n| {
        a.world()
            .resource::<VoxelRenderStatus>()
            .raster(cam)
            .is_some_and(|r| r.matches_request() && r.partial == n)
    };
    update_until(app, |a| ready(a, 0));
    let draw = child(app, actor);
    app.world_mut().entity_mut(draw).insert(PointEffect {
        tint: Vec3::splat(0.75),
        band: Some(Vec2::new(y - 20., y + 20.)),
    });
    update_until(app, |a| ready(a, 1));
    let live = screenshot(app, cam);
    assert!(live.as_chunks::<4>().0.iter().any(|p| p[3] == 0));
    assert!(
        live.as_chunks::<4>()
            .0
            .iter()
            .any(|p| (32..100).contains(&p[3]))
    );
    let style = crate::VoxelSelectionGlow::default();
    app.world_mut().entity_mut(actor).insert(style);
    update_until(app, |a| view(a, cam).glow.is_some());
    let glowing = screenshot(app, cam);
    assert!(glowing != live);
    app.world_mut()
        .entity_mut(actor)
        .remove::<crate::VoxelSelectionGlow>();
    let snap = app
        .world_mut()
        .run_system_once(move |draws: crate::VoxelDraws, roots: Query<&Children>| {
            draws.snapshot(roots.get(actor).unwrap()).unwrap()
        })
        .unwrap();
    let frozen = snap.spawn_frozen(&mut app.world_mut().commands(), RenderLayers::layer(2));
    app.world_mut().flush();
    app.world_mut().entity_mut(draw).remove::<PointEffect>();
    update_until(app, |a| ready(a, 0));
    assert!(live != screenshot(app, cam));
    app.world_mut()
        .entity_mut(cam)
        .insert(RenderLayers::layer(2));
    let id = render_id(app, cam);
    app.sub_app_mut(RenderApp)
        .world_mut()
        .entity_mut(id)
        .insert(crate::BillboardCapture::new(frozen));
    update_until(app, |a| {
        ready(a, 1)
            && a.sub_app(RenderApp)
                .world()
                .get::<crate::BillboardCapture>(id)
                .unwrap()
                .submitted(frozen)
    });
    assert!(live == screenshot(app, cam));
    app.sub_app_mut(RenderApp)
        .world_mut()
        .entity_mut(id)
        .insert(crate::BillboardCapture::new(frozen).with_glow(style));
    update_until(app, |a| view(a, cam).glow.is_some());
    assert!(
        glowing == screenshot(app, cam),
        "private frozen halo differed from live"
    );

    app.sub_app_mut(RenderApp)
        .world_mut()
        .entity_mut(id)
        .remove::<crate::BillboardCapture>();
    app.world_mut().entity_mut(cam).remove::<RenderLayers>();
    app.world_mut().despawn(actor);
    model.points[0].color.alpha = 0.999;
    spawn_actor(app, model, clip, 0.2);
    update_until(app, |a| {
        a.world()
            .resource::<VoxelRenderStatus>()
            .raster(cam)
            .is_some_and(|r| r.issue == Some(Issue::Subject))
    });
}

#[test]
#[ignore = "supervised static and animated billboard neighbours"]
fn low_neighbours() {
    run_with(
        crate::VoxelRenderPreferences::new(VoxelPath::VertexDirect, default()),
        neighbours,
    );
}

#[test]
#[ignore = "supervised static and animated billboard neighbours"]
fn medium_neighbours() {
    run(neighbours);
}

#[test]
#[ignore = "supervised static and animated billboard neighbours"]
fn high_neighbours() {
    run_with(crate::VoxelRenderPreferences::compacted(), neighbours);
}

fn neighbours(app: &mut App) {
    use crate::render::test_support::scene::{running_cowboy, spawn_actor};
    let high = app
        .world()
        .resource::<crate::VoxelRenderPreferences>()
        .compacts_voxels();
    let cam = camera_on(
        app,
        0,
        viewport(0, 0, SIDE, SIDE),
        Vec3::Z * 100.,
        UVec2::splat(SIDE),
    );
    app.world_mut()
        .entity_mut(cam)
        .insert((Hdr, DebandDither::Disabled));
    if high {
        app.world_mut()
            .entity_mut(cam)
            .insert(crate::VoxelStandardCamera);
    }
    let (model, clip) = running_cowboy();
    let actor = spawn_actor(app, model, clip, 0.2);
    let device = app.world().resource::<RenderDevice>().clone();
    let panel = app
        .world_mut()
        .resource_scope(|world, mut pool: Mut<Geometry>| {
            pool.allocate(
                &device,
                &mut world.resource_mut::<Assets<ShaderBuffer>>(),
                vec![PositionColour {
                    position: [0.; 3],
                    colour: 0xff00_ff00,
                }]
                .into_boxed_slice(),
            )
            .unwrap()
        });
    let fixed = app
        .world_mut()
        .spawn((
            panel,
            Transform::from_xyz(0., 0., 35.),
            SkinnedUniforms {
                point_size: 16.,
                ..default()
            },
            Aabb::from_min_max(Vec3::splat(-8.), Vec3::splat(8.)),
        ))
        .id();
    let wait = |app: &mut App| {
        update_until(app, |a| {
            let status = a.world().resource::<VoxelRenderStatus>();
            status.view(cam).is_some_and(|v| {
                v.matches_request()
                    && v.expected == 2
                    && (!high || v.compacted == 2 && status.standard(cam))
            })
        });
        screenshot(app, cam)
    };
    let green = |image: &[u8]| {
        image
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[..3] == [0, 255, 0])
            .count()
    };
    let front = wait(app);
    assert!(green(&front) > 500);
    app.world_mut()
        .get_mut::<Transform>(fixed)
        .unwrap()
        .translation
        .z = -35.;
    let behind = wait(app);
    // Move the probe clear of the changing limb silhouette before comparing poses.
    assert!(green(&behind) < green(&front) / 4);
    app.world_mut()
        .get_mut::<Transform>(fixed)
        .unwrap()
        .translation
        .x = 40.;
    let beside = wait(app);
    assert!(green(&beside) > green(&behind));
    app.world_mut()
        .get_mut::<crate::components::AnimationPlayer>(actor)
        .unwrap()
        .time = 0.4;
    let changed = wait(app);
    assert!(changed != beside);
    assert_eq!(green(&changed), green(&beside));
    app.world_mut()
        .get_mut::<Transform>(cam)
        .unwrap()
        .translation
        .x += 8.;
    let moved = wait(app);
    assert!(moved != changed);
    admission::recover(app, cam, fixed, &moved);
}
