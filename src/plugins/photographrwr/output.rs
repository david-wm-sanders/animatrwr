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
