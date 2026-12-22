//! Encode a validated capture and publish only a complete PNG.
use bevy::color::{ColorToPacked, LinearRgba, Srgba};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};
use tempfile::NamedTempFile;

// MSAA averages opaque samples with transparent black in linear light. PNG
// stores straight RGB, so undo that coverage weighting before encoding.
fn straighten_alpha(rgba: &mut [u8]) {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        match pixel[3] {
            0 => pixel.fill(0),
            255 => {}
            _ => {
                let mut color = LinearRgba::from(Srgba::from_u8_array(*pixel));
                color.red /= color.alpha;
                color.green /= color.alpha;
                color.blue /= color.alpha;
                // Bevy clamps and rounds when packing the sRGB channels.
                *pixel = Srgba::from(color).to_u8_array();
            }
        }
    }
}

fn encode(out: impl Write, width: u32, height: u32, rgba: &mut [u8]) -> io::Result<()> {
    straighten_alpha(rgba);
    let mut encoder = png::Encoder::new(out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut writer = encoder.write_header().map_err(io::Error::other)?;
    writer.write_image_data(rgba).map_err(io::Error::other)?;
    writer.finish().map_err(io::Error::other)
}

pub(in crate::plugins) fn save(
    path: &Path,
    overwrite: bool,
    width: u32,
    height: u32,
    rgba: &mut [u8],
) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let mut file = NamedTempFile::new_in(parent)?;
    encode(&mut file, width, height, rgba)?;
    file.flush()?;
    // Enforce the policy at publication even if another process created the
    // destination after CLI validation.
    if overwrite {
        file.persist(path)?;
    } else {
        file.persist_noclobber(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn rgba_round_trip_preserves_partial_alpha_and_clears_hidden_colour() {
        let mut bytes = Vec::new();
        let mut pixels = [12, 34, 56, 255, 40, 50, 60, 128, 77, 88, 99, 0];
        encode(&mut bytes, 3, 1, &mut pixels).unwrap();
        let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
        assert_eq!(
            reader.info().srgb,
            Some(png::SrgbRenderingIntent::Perceptual)
        );
        let mut result = [0; 12];
        let info = reader.next_frame(&mut result).unwrap();
        assert_eq!((info.width, info.height), (3, 1));
        assert_eq!(info.color_type, png::ColorType::Rgba);
        assert_eq!(info.bit_depth, png::BitDepth::Eight);
        assert_eq!(result, [12, 34, 56, 255, 58, 71, 85, 128, 0, 0, 0, 0]);
    }

    // The render plugin supplies premultiplied sRGBA without depending on
    // this application. Keep all PNG conversion in the real encoder.
    #[test]
    #[ignore = "set RWR_MIXED_RGBA to the scene_and_export fixture readback"]
    fn mixed_transparency_png() {
        mixed_round_trip(&[128]);
    }

    #[test]
    #[ignore = "set RWR_MIXED_RGBA to camera.rgba from the supervised oit-live fixture"]
    fn mixed_camera_png() {
        // Half opacity lies between two bytes. The camera can round down
        // where the CPU conversion of the same linear samples rounds up.
        mixed_round_trip(&[127, 128]);
    }

    fn mixed_round_trip(half: &[usize]) {
        let path = std::path::PathBuf::from(std::env::var_os("RWR_MIXED_RGBA").unwrap());
        let source = fs::read(&path).unwrap();
        assert_eq!(source.len(), 256 * 256 * 4);
        let mut png = Vec::new();
        encode(&mut png, 256, 256, &mut source.clone()).unwrap();
        let mut reader = png::Decoder::new(Cursor::new(&png)).read_info().unwrap();
        assert_eq!(
            reader.info().srgb,
            Some(png::SrgbRenderingIntent::Perceptual)
        );
        let mut decoded = vec![0; source.len()];
        let info = reader.next_frame(&mut decoded).unwrap();
        assert_eq!((info.width, info.height), (256, 256));
        assert_eq!(info.color_type, png::ColorType::Rgba);
        assert_eq!(info.bit_depth, png::BitDepth::Eight);

        let linear = |pixel| LinearRgba::from(Srgba::from_u8_array(pixel));
        let mut histogram = [0_u32; 256];
        let mut worst = 0.0_f32;
        for (&before, &after) in source
            .as_chunks::<4>()
            .0
            .iter()
            .zip(decoded.as_chunks::<4>().0)
        {
            assert_eq!(before[3], after[3]);
            histogram[usize::from(after[3])] += 1;
            if after[3] == 0 {
                assert_eq!(after, [0; 4]);
            }
            // Equal alpha means the background term cancels on any backdrop.
            // Compare the linear contribution after 8-bit straight RGB rounding.
            let src = linear(before);
            let dst = linear(after);
            for (original, straight) in [
                (src.red, dst.red),
                (src.green, dst.green),
                (src.blue, dst.blue),
            ] {
                worst = worst.max((original - straight * dst.alpha).abs());
            }
        }
        assert!(worst <= 0.005, "linear round trip error {worst}");
        // Empty, partially covered, half-opacity, two layers and opaque.
        assert!(
            half.iter().any(|&a| histogram[a] > 0),
            "missing half opacity"
        );
        for alpha in [0, 64, 191, 255] {
            assert!(histogram[alpha] > 0, "missing alpha {alpha}");
        }
        eprintln!(
            "mixed PNG: max linear error {worst}, clear {}, fractional {}, opaque {}",
            histogram[0],
            histogram[1..255].iter().sum::<u32>(),
            histogram[255]
        );
        if let Some(output) = std::env::var_os("RWR_MIXED_PNG") {
            fs::File::create_new(output)
                .unwrap()
                .write_all(&png)
                .unwrap();
        }
    }

    #[test]
    fn resolved_red_edges_recover_full_colour_without_changing_coverage() {
        let mut pixels = [137, 0, 0, 64, 225, 0, 0, 191, 0, 0, 0, 127, 255, 0, 0, 1];
        straighten_alpha(&mut pixels);
        assert_eq!(
            pixels,
            [255, 0, 0, 64, 255, 0, 0, 191, 0, 0, 0, 127, 255, 0, 0, 1]
        );
    }

    #[test]
    fn publication_protects_existing_files_and_cleans_up_on_failure() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join("nested");
        let path = parent.join("image.png");
        save(&path, false, 1, 1, &mut [255; 4]).unwrap();
        let original = fs::read(&path).unwrap();
        assert!(save(&path, false, 1, 1, &mut [0; 4]).is_err());
        assert!(save(&path, true, 1, 1, &mut [0; 3]).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(fs::read_dir(&parent).unwrap().count(), 1);
        save(&path, true, 1, 1, &mut [0; 4]).unwrap();
        assert_ne!(fs::read(&path).unwrap(), original);
        assert!(save(&path.join("invalid.png"), false, 1, 1, &mut [0; 4]).is_err());
        assert!(save(&parent, true, 1, 1, &mut [0; 4]).is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn encoder_propagates_write_errors() {
        let mut short = [0; 16];
        assert!(encode(&mut short[..], 1, 1, &mut [255; 4]).is_err());
    }
}
