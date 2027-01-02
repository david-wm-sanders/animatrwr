// Three local f32 coordinates followed immediately by linear RGBA8.
// The fourth word fills the vec3 alignment gap, giving a 16-byte stride.
struct PositionColour {
    position: vec3<f32>,
    colour: u32,
}

fn local_position(point: PositionColour) -> vec4<f32> {
    return vec4<f32>(point.position, 1.0);
}
