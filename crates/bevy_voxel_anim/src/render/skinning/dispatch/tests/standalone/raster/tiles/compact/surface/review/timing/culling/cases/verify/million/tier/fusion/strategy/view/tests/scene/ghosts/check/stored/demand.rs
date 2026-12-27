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

use crate::render::surface::tests::admission::Lease;

fn audit_source(cached: bool) -> String {
    let reads = if cached { CACHED } else { DIRECT };
    format!(
        "{reads}const TRACE_WORK = false;\n{}{}",
        include_str!("demand/lookup.wgsl"),
        include_str!("demand/audit.wgsl")
    )
}

const SOURCE: &str = concat!(
    include_str!("surfaces.wgsl"),
    include_str!("demand/lookup.wgsl"),
    include_str!("demand/cloud.wgsl")
);

const DIRECT: &str = include_str!("demand/direct.wgsl");
const CACHED: &str = include_str!("demand/cache.wgsl");
const TRACE: &str = include_str!("demand/trace.wgsl");
const CACHE_BYTES: u32 = 16 * 16 * 4;

fn standalone() -> String {
    let input = format!(
        "{DIRECT}{SOURCE}const TRACE_WORK = false;\n{}",
        include_str!("standalone.wgsl")
    );
    ResolveShader::mixed_source(&input, 128, QueueReplay::Eight)
}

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
    const CPU_REPLAY: QueueReplay = QueueReplay::Eight;
    const GATHER: Gather = gather;
    const STANDALONE: Standalone = draw;

    fn shader() -> String {
        format!("{DIRECT}{SOURCE}{TRACE}")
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
        format!("{CACHED}{SOURCE}{TRACE}")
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

#[test]
fn validate_demand_shaders() {
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    let mixed = ResolveShader::mixed_source(&Demand::shader(), 128, Demand::CPU_REPLAY);
    let cached = ResolveShader::mixed_source(&Cached::shader(), 128, Cached::CPU_REPLAY);
    let entry = cached.split_once("fn resolve(").unwrap().1;
    let init = entry.find("prepare_workgroup(vec3u(p, lane));").unwrap();
    assert!(
        init < entry
            .find("if any(p >= textureDimensions(opaque))")
            .unwrap()
    );
    assert!(!mixed.contains("workgroupBarrier()"));
    for source in [
        audit_source(false),
        audit_source(true),
        mixed,
        cached,
        standalone(),
        measure::shader_source::<false>(),
        measure::shader_source::<true>(),
    ] {
        let module = naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        Validator::new(ValidationFlags::all(), Capabilities::all())
            .validate(&module)
            .unwrap();
    }
}

#[test]
fn cache_fill_owns_every_depth_once() {
    let mut writes = [0_u8; 256];
    for y in 4..12 {
        for x in 4..12 {
            for q in 0..4 {
                let i = x ^ ((q & 1) * 8);
                let j = y ^ ((q >> 1) * 8);
                assert_eq!(q == 0, (4..12).contains(&i) && (4..12).contains(&j));
                writes[j * 16 + i] += 1;
            }
        }
    }
    assert_eq!(writes, [1; 256]);
}
