//! 9.4F.3. Freeze the output of scatter once, before resolving a held pose.
//! No projection, scan, scatter or winner page participates in cursor replay.
mod cases;
pub(in super::super) use cases::compare;
mod groups;
mod inputs;
#[path = "paired/mod.rs"]
mod matched;
mod measure;
mod producer;
use super::*;
use crate::render::test_support::admission::Lease;
use shaders::{CACHE_BYTES, audit_source, standalone};

#[derive(Resource)]
pub(super) struct Probe {
    cached: bool,
    compare: ComputePipeline,
    pair: RenderPipeline,
}

impl bevy::prelude::FromWorld for Probe {
    fn from_world(world: &mut World) -> Self {
        let device = world.resource::<RenderDevice>();
        let cached = match std::env::var("RWR_DEMAND_CACHE").as_deref() {
            Err(std::env::VarError::NotPresent) | Ok("0") => false,
            Ok("1") => true,
            _ => panic!("RWR_DEMAND_CACHE must be 0 or 1"),
        };
        let limit = device.limits().max_compute_workgroup_storage_size;
        assert!(!cached || limit >= CACHE_BYTES);
        eprintln!("demand_cache,{cached},{CACHE_BYTES},{limit}");
        let module = device.create_and_validate_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Raw owner and Standard parity"),
            source: wgpu::ShaderSource::Wgsl(audit_source(cached).into()),
        });
        let compare = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Compare regenerated samples"),
            layout: None,
            module: &module,
            entry_point: Some("compare_samples"),
            compilation_options: default(),
            cache: None,
        });
        Self {
            cached,
            compare,
            pair: surface_pipeline(device, standalone().into()),
        }
    }
}

#[derive(Component)]
struct Demand {
    offsets: Buffer,
    regions: Buffer,
    inputs: Buffer,
    trace: Option<Buffer>,
    _inputs: Lease,
    _directory: Lease,
    mixed: AtomicBool,
}

impl FragmentProvider for Demand {
    const BINDINGS: Bindings = Bindings {
        last: 3,
        storage: 4,
    };
    const CPU_REPLAY: QueueReplay = shaders::REPLAY;
    const GATHER: Gather = gather;
    const STANDALONE: Standalone = draw;

    fn shader() -> String {
        shaders::traced(false)
    }
}

// The provider type also keys Bevy's pipeline cache. Both variants read
// the same frozen Demand component and use direct reads when drawn alone.
#[derive(Component)]
struct Cached;

impl FragmentProvider for Cached {
    const BINDINGS: Bindings = Demand::BINDINGS;
    const CPU_REPLAY: QueueReplay = Demand::CPU_REPLAY;
    const GATHER: Gather = gather;
    const STANDALONE: Standalone = draw;

    fn shader() -> String {
        shaders::traced(true)
    }
}

fn gather(world: &World, id: Entity, encoder: &mut CommandEncoder, layout: &Layout) -> Group {
    let frozen = world.get::<Demand>(id).unwrap();
    frozen.mixed.store(true, Ordering::Relaxed);
    let trace = frozen.trace.as_ref().unwrap();
    encoder.clear_buffer(trace, 0, None);
    world.resource::<RenderDevice>().create_bind_group(
        "On-demand mixed",
        layout,
        &BindGroupEntries::sequential((
            frozen.offsets.as_entire_binding(),
            frozen.regions.as_entire_binding(),
            frozen.inputs.as_entire_binding(),
            trace.as_entire_binding(),
        )),
    )
}

fn draw(world: &World, id: Entity, encoder: &mut CommandEncoder) {
    let frozen = world.get::<Demand>(id).unwrap();
    frozen.mixed.store(false, Ordering::Relaxed);
    draw_surfaces(
        world,
        id,
        encoder,
        &world.resource::<Probe>().pair,
        |layout| {
            world.resource::<RenderDevice>().create_bind_group(
                "On-demand standalone",
                layout,
                &BindGroupEntries::sequential((
                    frozen.offsets.as_entire_binding(),
                    frozen.regions.as_entire_binding(),
                    frozen.inputs.as_entire_binding(),
                )),
            )
        },
    );
}
