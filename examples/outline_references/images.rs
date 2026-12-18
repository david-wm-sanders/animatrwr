//! Exact decoded 8-bit RGB comparisons, independent of PNG compression.
use super::{SHOTS, SIZE};
use bevy::prelude::Image;
use std::{
    fs::{self, File},
    io::BufReader,
    path::Path,
};

pub(super) type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const WIDTH: usize = SIZE.x as usize;
const BYTES: usize = WIDTH * SIZE.y as usize * 3;

fn validate(rgb: &[u8]) -> Result<()> {
    if rgb.len() != BYTES {
        return Err("expected 800x600 RGB".into());
    }
    if rgb.chunks_exact(3).all(|pixel| pixel == &rgb[..3]) {
        return Err("blank image".into());
    }
    Ok(())
}

pub(super) fn capture(image: &Image, path: &Path, previous: &[u8]) -> Result<Vec<u8>> {
    if image.size() != SIZE || !image.texture_descriptor.format.is_srgb() {
        return Err("expected an 800x600 sRGB screenshot".into());
    }
    let data = image.clone().try_into_dynamic()?.to_rgb8().into_raw();
    validate(&data)?;
    if data == previous {
        return Err("duplicate of the previous scene".into());
    }
    write(path, &data)?;
    Ok(data)
}

fn write(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut encoder = png::Encoder::new(File::create_new(path)?, SIZE.x, SIZE.y);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(data)?;
    writer.finish()?;
    Ok(())
}

pub(super) fn read(path: &Path) -> Result<Vec<u8>> {
    let mut reader = png::Decoder::new(BufReader::new(
        File::open(path).map_err(|e| format!("{}: {e}", path.display()))?,
    ))
    .read_info()?;
    let info = reader.info();
    if info.width != SIZE.x
        || info.height != SIZE.y
        || info.color_type != png::ColorType::Rgb
        || info.bit_depth != png::BitDepth::Eight
        || info.animation_control.is_some()
    {
        return Err(format!("{}: expected one 800x600 RGB8 image", path.display()).into());
    }
    let mut data = vec![0; BYTES];
    reader.next_frame(&mut data)?;
    reader.finish()?;
    validate(&data).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(data)
}

#[derive(Debug, PartialEq)]
struct Difference {
    changed: usize,
    maximum: u8,
    min: [usize; 2],
    max: [usize; 2],
}

fn difference(control: &[u8], candidate: &[u8]) -> (Difference, Vec<u8>) {
    let pixels: Vec<_> = control
        .iter()
        .zip(candidate)
        .map(|(a, b)| a.abs_diff(*b))
        .collect();
    let mut diff = Difference {
        changed: 0,
        maximum: 0,
        min: [usize::MAX; 2],
        max: [0; 2],
    };
    for (i, rgb) in pixels.chunks_exact(3).enumerate() {
        let delta = rgb[0].max(rgb[1]).max(rgb[2]);
        if delta == 0 {
            continue;
        }
        diff.changed += 1;
        diff.maximum = diff.maximum.max(delta);
        for (axis, n) in [i % WIDTH, i / WIDTH].into_iter().enumerate() {
            diff.min[axis] = diff.min[axis].min(n);
            diff.max[axis] = diff.max[axis].max(n);
        }
    }
    (diff, pixels)
}

fn check(name: &str, a: &Path, b: &Path, output: &Path) -> Result<bool> {
    let control = read(a)?;
    let candidate = read(b)?;
    let (diff, pixels) = difference(&control, &candidate);
    if diff.changed == 0 {
        eprintln!("{name}: changed=0 max_delta=0 bounds=none");
        return Ok(true);
    }
    eprintln!(
        "{name}: changed={} max_delta={} bounds={:?}..={:?}",
        diff.changed, diff.maximum, diff.min, diff.max
    );
    let dir = output.join(name);
    fs::create_dir_all(output)?;
    fs::create_dir(&dir)?;
    for (file, data) in [
        ("control", &control),
        ("candidate", &candidate),
        ("difference", &pixels),
    ] {
        write(&dir.join(format!("{file}.png")), data)?;
    }
    Ok(false)
}

pub(super) fn compare(control: &Path, candidate: &Path, output: &Path) -> Result<()> {
    let mut same = true;
    if control.is_dir() && candidate.is_dir() {
        for name in SHOTS {
            let file = format!("{name}.png");
            same &= check(name, &control.join(&file), &candidate.join(&file), output)?;
        }
    } else {
        same = check("image", control, candidate, output)?;
    }
    if !same {
        return Err(format!("pixel mismatch, see {}", output.display()).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_pixels_and_inclusive_bounds() {
        let base = vec![0; BYTES];
        let mut candidate = base.clone();
        candidate[3 * 799] = 1;
        candidate[3 * 799 + 2] = 9;
        candidate[3 * WIDTH + 1] = 27;
        let (stats, pixels) = difference(&base, &candidate);
        assert_eq!(
            stats,
            Difference {
                changed: 2,
                maximum: 27,
                min: [0, 0],
                max: [799, 1]
            }
        );
        assert_eq!(pixels, candidate);
        assert_eq!(difference(&candidate, &candidate).0.changed, 0);
    }

    #[test]
    fn rejects_blank_missing_and_existing_images() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.png");
        assert!(read(&file).is_err());
        let mut data = vec![0; BYTES];
        write(&file, &data).unwrap();
        assert!(read(&file).is_err());
        data[0] = 1;
        assert!(write(&file, &data).is_err());
        let different = dir.path().join("rgb.png");
        write(&different, &data).unwrap();
        assert_eq!(read(&different).unwrap(), data);
        assert!(compare(dir.path(), dir.path(), dir.path()).is_err());
    }

    #[test]
    fn rejects_wrong_dimensions_and_stale_readbacks_before_writing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("frame.png");
        let mut image = Image::default();
        assert!(capture(&image, &path, &[]).is_err());
        image.resize(bevy::render::render_resource::Extent3d {
            width: SIZE.x,
            height: SIZE.y,
            depth_or_array_layers: 1,
        });
        image.data.as_mut().unwrap()[0] = 0;
        let first = capture(&image, &path, &[]).unwrap();
        let next = dir.path().join("next.png");
        assert!(capture(&image, &next, &first).is_err());
        assert!(!next.exists());
    }

    #[test]
    fn mismatch_preserves_both_inputs_and_the_absolute_difference() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.png");
        let b = dir.path().join("b.png");
        let mut data = vec![0; BYTES];
        data[0] = 5;
        write(&a, &data).unwrap();
        data[0] = 3;
        write(&b, &data).unwrap();
        assert!(compare(&a, &b, dir.path()).is_err());
        let evidence = dir.path().join("image");
        assert_eq!(
            read(&evidence.join("control.png")).unwrap(),
            read(&a).unwrap()
        );
        assert_eq!(
            read(&evidence.join("candidate.png")).unwrap(),
            read(&b).unwrap()
        );
        data[0] = 2;
        assert_eq!(read(&evidence.join("difference.png")).unwrap(), data);
    }
}
