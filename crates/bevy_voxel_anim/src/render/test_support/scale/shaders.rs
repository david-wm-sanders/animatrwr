//! Shared kernel sources and feature selections for the historical atlas passes.
use super::atlas::Style;

pub const ATLAS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../bevy_animated_pointclouds/src/shaders/raster/atlas.wesl"
));
pub const DISTRIBUTE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../bevy_animated_pointclouds/src/shaders/raster/distribute.wesl"
));
pub const RESOLVE: &str = include_str!("resolve.wesl");

pub const DIRECT: &str = "MAIN_ONLY,LOCAL_OFFSETS";
pub const GROUP: &str = "MAIN_ONLY,GROUPED_COUNT,ROUNDS_2,GROUPED_SCATTER,LOCAL_OFFSETS";
pub const PACK: &str = "PACKED,LOCAL_OFFSETS";
pub const EMPTY_ABS: &str = "PACKED,SKIP_EMPTY";
pub const EMPTY_REL: &str = "PACKED,LOCAL_OFFSETS,SKIP_EMPTY";
pub const STORE_FEATURES: [&str; 3] = ["RAW_STORE", "BODY_ONLY", "STAGED_BODY"];

pub fn count_rounds(request: Option<&str>, features: wgpu::Features) -> u32 {
    let rounds = match request {
        None | Some("direct") => 0,
        Some("first") => 1,
        Some("2" | "2+scatter") => 2,
        Some("3") => 3,
        Some("4") => 4,
        Some(other) => panic!("unknown RWR_WAVE_COUNT {other}"),
    };
    if features.contains(wgpu::Features::SUBGROUP) {
        rounds
    } else {
        0
    }
}

pub fn count_flags(rounds: u32, style: Style) -> String {
    let layers = if style == Style::Classic {
        ""
    } else {
        ",MAIN_ONLY"
    };
    format!("GROUPED_COUNT,ROUNDS_{rounds}{layers}")
}
