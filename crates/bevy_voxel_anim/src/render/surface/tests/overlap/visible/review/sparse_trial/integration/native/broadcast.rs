//! Optional C. Snapshot the native centre node before Bevy clears the list.
//! Broadcasting it to all four cloud samples loses both edge and depth detail.
use super::*;
use crate::render::surface::tests::transparency::{Hit, SAMPLES, Source, composite};
use bevy::core_pipeline::{core_3d::main_transparent_pass_3d, oit::resolve::node::oit_resolve};

#[derive(Resource)]
struct Probe {
    pipeline: ComputePipeline,
    result: Buffer,
}

// Native nodes lack COPY_SRC. Read through their existing storage binding
// in the same command stream as the transparent draw and resolve.
fn snapshot(world: &World, mut ctx: RenderContext) {
    let probe = world.resource::<Probe>();
    let buffers = world.resource::<OitBuffers>();
    let device = world.resource::<RenderDevice>();
    let group = device.create_bind_group(
        "native OIT centre node",
        &probe.pipeline.get_bind_group_layout(0).into(),
        &BindGroupEntries::sequential((
            buffers.heads.buffer().unwrap().as_entire_binding(),
            buffers.nodes.buffer().unwrap().as_entire_binding(),
            probe.result.as_entire_binding(),
        )),
    );
    let mut pass = ctx.command_encoder().begin_compute_pass(&default());
    pass.set_pipeline(&probe.pipeline);
    pass.set_bind_group(0, &*group, &[]);
    pass.dispatch_workgroups(1, 1, 1);
}

fn install(app: &mut App) {
    let render = app.sub_app_mut(RenderApp);
    let device = render.world().resource::<RenderDevice>();
    let shader = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("native OIT centre node"),
        source: ShaderSource::Wgsl(
            r"
            struct Node { colour:u32, depth_alpha:u32, next:u32 }
            @group(0) @binding(0) var<storage,read> heads:array<u32>;
            @group(0) @binding(1) var<storage,read> nodes:array<Node>;
            @group(0) @binding(2) var<storage,read_write> result:Node;
            @compute @workgroup_size(1)
            fn snapshot() {
                let head = heads[128u * 256u + 128u];
                result = Node(0u,0u,0u);
                if head > 0u { result = nodes[head-1u]; }
            }
        "
            .into(),
        ),
    });
    let pipeline = device.create_compute_pipeline(&RawComputePipelineDescriptor {
        label: Some("native OIT read"),
        layout: None,
        module: &shader,
        entry_point: Some("snapshot"),
        compilation_options: default(),
        cache: None,
    });
    let result = device.create_buffer(&BufferDescriptor {
        label: Some("native OIT centre"),
        size: 12,
        usage: BufferUsages::COPY_SRC | BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    render.insert_resource(Probe { pipeline, result });
    render.add_systems(
        Core3d,
        snapshot.after(main_transparent_pass_3d).before(oit_resolve),
    );
}

fn centre(world: &World) -> Hit {
    let words = read::<u32>(world, &world.resource::<Probe>().result, 12);
    let [rgb, packed, next] = words[..] else {
        unreachable!()
    };
    assert_eq!(next, u32::MAX);
    // Exactly 50% premultiplied red in Bevy's RGB9E5 packing.
    assert_eq!(rgb, (15 << 27) | 256);
    let [alpha, lo, mid, hi] = packed.to_le_bytes();
    let depth = (f32::from(u16::from_le_bytes([mid, hi])) * 256. + f32::from(lo)) / 16_777_215.;
    let alpha = f32::from(alpha) / 255.;
    Hit {
        source: Source::Mesh(0, 0),
        depth,
        rgba: Vec4::new(0.5, 0., 0., alpha),
    }
}

#[test]
#[ignore = "requires a supervised headless GPU"]
fn broadcast() {
    let label = supervised_case();
    assert_eq!(label, "broadcast");
    assert_eq!(SIZE, 256);
    let mut app = setup(Path::Medium, false);
    install(&mut app);
    let eye = Transform::from_xyz(0., 1., 12.);
    let view = camera(&mut app, eye);
    app.world_mut()
        .entity_mut(view)
        .insert((bevy::camera::Hdr, Msaa::Off, Oit::default()));
    supervision::admit(&mut app, &label).unwrap();
    let mesh = app
        .world_mut()
        .resource_mut::<Assets<Mesh>>()
        .add(Rectangle::new(100., 100.));
    let material = app
        .world_mut()
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: Color::linear_rgba(1., 0., 0., 0.5),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            cull_mode: None,
            ..default()
        });
    let pane = app
        .world_mut()
        .spawn((Mesh3d(mesh), MeshMaterial3d(material), wall_transform()))
        .id();
    let offset = 4 * (128 * 256 + 128);
    assert!((0..30).any(|_| matches_colour(
        &screenshot(&mut app, view)[offset..offset + 4],
        Vec3::new(0.5, 0.5, 0.)
    )));
    let clip = app.world().get::<Camera>(view).unwrap().clip_from_view();
    let pixel = Vec2::splat(128.);
    let depth = |xy| reference::wall_depth(clip, eye, pixel + xy);
    let scene = Vec3::Y.extend(1.);
    for edge in [false, true] {
        if edge {
            // Bottom of the pane at y=128.55. The pixel centre is covered,
            // but only the top two 4x samples are inside.
            let scale = 2. * clip.w_axis.z / (256. * clip.y_axis.y * depth(Vec2::splat(0.5)));
            app.world_mut()
                .get_mut::<Transform>(pane)
                .unwrap()
                .translation
                .y = 51. - 0.55 * scale;
            app.update();
            app.update();
        }
        let single = centre(app.sub_app(RenderApp).world());
        assert!((single.depth - depth(Vec2::splat(0.5))).abs() < 1e-6);
        // One synthetic cloud surface crosses the pane just left of centre.
        let z = if edge {
            0.001
        } else {
            depth(Vec2::splat(0.45))
        };
        let cloud = Hit::new(Source::Cloud(0), z, Vec3::Z, 0.5);
        let approx = composite(scene, 0., &mut [cloud, single]);
        let mut exact = Vec4::ZERO;
        let mut wrong = 0;
        for xy in SAMPLES {
            let mut hits = vec![cloud];
            if !edge || xy.y < 0.55 {
                hits.push(Hit::new(Source::Mesh(0, 0), depth(xy), Vec3::X, 0.5));
            }
            let sample = composite(scene, 0., &mut hits);
            wrong += usize::from(!approx.abs_diff_eq(sample, 0.003));
            exact += sample * 0.25;
        }
        eprintln!("broadcast,edge={edge},wrong={wrong},approx={approx:?},exact={exact:?}");
        assert_eq!(wrong, 2);
    }
    driver::summary(&mut app, &label).unwrap();
}
