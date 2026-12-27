// Keep this leaf module valid WGSL for the historical raw compositor trials.
const FLAG_BONE_COLOR: u32 = 1u << 16u;

fn constraint_color(index: u32) -> vec4<f32> {
    switch index {
        case 0u: { return vec4<f32>(1.0, 0.2, 0.2, 1.0); }
        case 1u: { return vec4<f32>(1.0, 0.55, 0.1, 1.0); }
        case 2u: { return vec4<f32>(1.0, 0.9, 0.1, 1.0); }
        case 3u: { return vec4<f32>(0.55, 1.0, 0.15, 1.0); }
        case 4u: { return vec4<f32>(0.1, 1.0, 0.4, 1.0); }
        case 5u: { return vec4<f32>(0.1, 1.0, 0.9, 1.0); }
        case 6u: { return vec4<f32>(0.1, 0.65, 1.0, 1.0); }
        case 7u: { return vec4<f32>(0.25, 0.3, 1.0, 1.0); }
        case 8u: { return vec4<f32>(0.6, 0.25, 1.0, 1.0); }
        case 9u: { return vec4<f32>(1.0, 0.2, 0.85, 1.0); }
        case 10u: { return vec4<f32>(0.9, 0.5, 0.6, 1.0); }
        case 11u: { return vec4<f32>(0.65, 0.75, 0.85, 1.0); }
        case 12u: { return vec4<f32>(0.7, 0.45, 0.2, 1.0); }
        case 13u: { return vec4<f32>(0.45, 0.8, 0.25, 1.0); }
        case 14u: { return vec4<f32>(0.2, 0.7, 0.75, 1.0); }
        case 15u: { return vec4<f32>(0.35, 0.45, 0.85, 1.0); }
        default: { return vec4<f32>(1.0, 1.0, 1.0, 1.0); }
    }
}

fn use_bone_color(flags: u32) -> bool {
    return (flags & FLAG_BONE_COLOR) != 0u;
}

// Keep Classic's division and rounding order for both packed colours.
fn linear_rgba8(packed: u32) -> vec4<f32> {
    return vec4<f32>(
        f32(packed & 0xffu),
        f32((packed >> 8u) & 0xffu),
        f32((packed >> 16u) & 0xffu),
        f32((packed >> 24u) & 0xffu),
    ) / 255.0;
}
