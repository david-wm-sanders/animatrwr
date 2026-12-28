//! Source assembly for both sides of the mixed-scene winner comparison.
//! Validate the same WGSL used by the providers, including their uninstrumented variants.
use bevy_msaa_oit::experimental::{QueueReplay, ResolveShader};

pub(in crate::render) const REPLAY: QueueReplay = QueueReplay::Eight;
const MIXED: &str = include_str!("shaders/mixed.wgsl");
const STANDALONE: &str = include_str!("shaders/standalone.wgsl");
const STORED: &str = concat!(
    include_str!("shaders/surfaces.wgsl"),
    include_str!("shaders/page.wgsl")
);

pub(in crate::render) fn stored() -> String {
    format!("{STORED}{MIXED}")
}

pub(in crate::render) fn stored_standalone() -> String {
    resolve(&format!("{STORED}{STANDALONE}"))
}

fn resolve(source: &str) -> String {
    ResolveShader::mixed_source(source, 128, REPLAY)
}

const SOURCE: &str = concat!(
    include_str!("shaders/surfaces.wgsl"),
    include_str!("shaders/lookup.wgsl"),
    include_str!("shaders/cloud.wgsl")
);

const DIRECT: &str = include_str!("shaders/direct.wgsl");
const CACHED: &str = include_str!("shaders/cache.wgsl");
const TRACE: &str = include_str!("shaders/trace.wgsl");
pub(in crate::render) const CACHE_BYTES: u32 = 16 * 16 * 4;

fn reads(cached: bool) -> &'static str {
    if cached { CACHED } else { DIRECT }
}

pub(in crate::render) fn audit_source(cached: bool) -> String {
    format!(
        "{}const TRACE_WORK = false;\n{}{}",
        reads(cached),
        include_str!("shaders/lookup.wgsl"),
        include_str!("shaders/audit.wgsl")
    )
}

pub(in crate::render) fn traced(cached: bool) -> String {
    format!("{}{SOURCE}{TRACE}", reads(cached))
}

pub(in crate::render) fn timed(cached: bool) -> String {
    format!(
        "{}{SOURCE}const TRACE_WORK = false;\n{MIXED}",
        reads(cached)
    )
}

pub(in crate::render) fn standalone() -> String {
    resolve(&format!(
        "{DIRECT}{SOURCE}const TRACE_WORK = false;\n{STANDALONE}"
    ))
}

fn validate(source: &str) {
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    let module = naga::front::wgsl::parse_str(source)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    Validator::new(ValidationFlags::all(), Capabilities::all())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
}

#[test]
fn validate_stored_shaders() {
    validate(&resolve(&stored()));
    validate(&stored_standalone());
}

#[test]
fn validate_demand_shaders() {
    for cached in [false, true] {
        validate(&audit_source(cached));
        let traced = resolve(&traced(cached));
        let timed = resolve(&timed(cached));
        assert!(!timed.contains("var<storage,read_write> trace"));
        for source in [&traced, &timed] {
            validate(source);
            assert_eq!(source.contains("workgroupBarrier()"), cached);
            if cached {
                // Even out-of-bounds lanes must participate before returning.
                let entry = source.split_once("fn resolve(").unwrap().1;
                let init = entry.find("prepare_workgroup(vec3u(p, lane));").unwrap();
                assert!(
                    init < entry
                        .find("if any(p >= textureDimensions(opaque))")
                        .unwrap()
                );
            }
        }
    }
    validate(&standalone());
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
