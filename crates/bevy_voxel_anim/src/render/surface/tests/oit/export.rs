//! Compare resolved RGBA16F pixels against all four samples before conversion.
//! The supervised scene fixture supplies the readback. Photographrwr consumes
//! the resulting premultiplied bytes via `RWR_MIXED_RGBA`.
use super::capture::Pane;
use bevy::prelude::*;

pub fn opaque_patch() -> Pane {
    // Add an opaque patch so the export includes untouched, fractional and
    // fully opaque pixels. Half-pixel edges force different sample coverage.
    Pane::new(
        Rect::new(10.5, 14.5, 30., 29.),
        [0.02; 2],
        Vec4::new(0., 1., 0., 1.),
    )
}

pub fn check_resolve(pixels: &[[u16; 4]], lanes: &[[u16; 4]], name: &str) {
    assert_eq!(pixels.len() * 4, lanes.len());
    let unpack = |v: &[u16; 4]| Vec4::from_array(v.map(|x| half::f16::from_bits(x).to_f32()));
    for (index, (pixel, samples)) in pixels.iter().zip(lanes.as_chunks::<4>().0).enumerate() {
        let mean = samples.iter().map(unpack).sum::<Vec4>() * 0.25;
        assert!(
            unpack(pixel).abs_diff_eq(mean, 0.0005),
            "{name} resolve at {index}"
        );
    }
}

pub fn check_export(raw: &[u8], rgba: &[u8], name: &str, opaque: bool) {
    eprintln!(
        "resolved,{name},linear={},srgba={}",
        blake3::hash(raw),
        blake3::hash(rgba)
    );
    if opaque {
        assert!(rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    } else {
        // Pass the same premultiplied sRGBA bytes as screenshot readback
        // to the app's PNG test without a plugin dependency on the app.
        let dir = std::path::PathBuf::from(std::env::var_os("RWR_GPU_GUARD").unwrap());
        std::fs::write(dir.join("mixed.rgba"), rgba).unwrap();
    }
}
