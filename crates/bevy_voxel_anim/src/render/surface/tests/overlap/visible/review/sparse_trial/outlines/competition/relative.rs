//! Plan 33, Stage 9B. Replay the dense jump chain with both coordinate
//! encodings and compare every decoded seed, including its slot and lane.
use super::*;

const BIAS: u32 = 31;
const EMPTY: u32 = u32::MAX;

pub(super) fn fits(steps: &[u32]) -> bool {
    steps
        .iter()
        .try_fold(BIAS, |left, step| left.checked_sub(*step))
        .is_some()
}

// Reconstruct an absolute point independently of the shader's packed add.
// The comparison fixtures fit the original 24-bit pixel and 8-bit owner.
pub(super) fn decode(word: u32, at: UVec2, size: UVec2) -> u32 {
    if word == EMPTY {
        return EMPTY;
    }
    let packed = UVec2::new(word & 63, (word >> 6) & 63);
    assert!(packed.max_element() <= 2 * BIAS);
    assert!((at + packed).min_element() >= BIAS);
    let q = at + packed - UVec2::splat(BIAS);
    assert!(q.cmplt(size).all());
    let owner = word >> 12;
    assert!(owner < 32);
    (owner << 24) | (q.y * size.x + q.x)
}

fn compare(world: &World, size: UVec2, masks: &[u32], mode: usize, timing: bool) -> Vec<u32> {
    let device = world.resource::<RenderDevice>();
    let queue = world.resource::<RenderQueue>();
    assert!(size.x * size.y < 1 << 24);
    let slots = COUNTS[mode] as usize;
    let bytes = u64::try_from(masks.len() * slots * 4).unwrap();
    assert!(bytes <= device.limits().max_storage_buffer_binding_size);
    let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("dense outline seed comparison"),
        source: ShaderSource::Wgsl(SHADER.into()),
    });
    let input = device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("exposed styles by lane"),
        contents: bytemuck::cast_slice(masks),
        usage: BufferUsages::STORAGE,
    });
    let scratch = std::array::from_fn(|_| {
        device.create_buffer(&BufferDescriptor {
            label: Some("dense seed scratch"),
            size: bytes,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        })
    });
    let [absolute, relative] = [SeedPath::Dense, SeedPath::Relative]
        .map(|path| Propagation::new(device, &module, &input, &scratch, size, (mode, 12), path));
    let capture = |path: &Propagation| {
        let mut encoder = device.create_command_encoder(&default());
        path.dispatch(&mut encoder);
        queue.submit([encoder.finish()]);
        read::<u32>(world, &scratch[(STEPS.len() - 1) % 2], bytes)
    };
    let expected = capture(&absolute);
    let mut decoded = capture(&relative);
    assert_eq!(decoded.len(), expected.len());
    for (i, word) in decoded.iter_mut().enumerate() {
        let pixel = u32::try_from(i / slots / 4).unwrap();
        let at = UVec2::new(pixel % size.x, pixel / size.x);
        *word = decode(*word, at, size);
        assert_eq!(
            *word,
            expected[i],
            "seed at {at}, lane {}, slot {}",
            i / slots % 4,
            i % slots
        );
    }
    eprintln!("relative,{},{},{},{}", size.x, size.y, slots, decoded.len());
    if timing {
        // Every path takes each position once per four-block rotation.
        // Repeats expose within-method variation using the same scratch.
        contours::dilation::measure(
            world,
            ["absolute", "relative", "absolute-repeat", "relative-repeat"],
            16,
            8,
            |encoder, i| {
                if i.is_multiple_of(2) {
                    absolute.dispatch(encoder);
                } else {
                    relative.dispatch(encoder);
                }
            },
        );
    }
    decoded
}

pub(super) fn run(world: &World, scene: &Scene, timing: bool) {
    // A wider chain would run absolute on both sides. Do not report that
    // as a successful comparison of two different layouts.
    assert!(fits(&STEPS));
    let masks = scene.boundaries();
    if timing {
        let mode = if scene.layers.len() == 1 { 0 } else { 2 };
        compare(world, scene.size, &masks, mode, true);
        return;
    }
    for (mode, name) in NAMES.iter().enumerate() {
        let result = compare(world, scene.size, &masks, mode, false);
        combined::save(&format!("{name}-12"), bytemuck::cast_slice(&result));
    }

    // Single central source reaches all four corners of the 63x63
    // square. Ring 32 must stay empty. Exercise a different sample lane
    // at the origin, plus an equal-distance pair either side of zero.
    let size = UVec2::splat(65);
    let index = |x: usize, y: usize| (65 * y + x) * 4;
    let mut test = vec![0u32; 65 * 65 * 4];
    test[index(32, 32)] = 1 << 31;
    test[1] = 1;
    test[index(31, 32) + 2] = 1;
    test[index(33, 32) + 2] = 1;
    let result = compare(world, size, &test, 0, false);
    for x in [1, 63] {
        for y in [1, 63] {
            assert_eq!(result[index(x, y)], (31 << 24) | (32 * 65 + 32));
        }
    }
    assert_eq!(result[index(0, 32)], EMPTY);
    assert_eq!(result[index(64, 32)], EMPTY);
    assert_eq!(result[1], 0);
    assert_eq!(result[index(32, 32) + 2], 32 * 65 + 31);
    assert_eq!(result[index(32, 32) + 3], EMPTY);
}

#[test]
fn relative_chain_has_a_checked_reach() {
    assert!(fits(&STEPS));
    assert!(fits(&[0, 31]));
    assert!(!fits(&[0, 32]));
    assert!(!fits(&[0, 16, 8, 4, 2, 1, 1]));
    assert!(!fits(&[1, u32::MAX]));
}

#[test]
fn biased_offsets_preserve_raster_order_and_empty() {
    let size = UVec2::splat(63);
    let centre = UVec2::splat(BIAS);
    assert_eq!(decode(EMPTY, centre, size), EMPTY);
    assert_eq!(decode(0, centre, size), 0);
    for y in 0..63 {
        for x in 0..63 {
            let seed = (7 << 12) | (y << 6) | x;
            assert_eq!(decode(seed, centre, size), (7 << 24) | (y * 63 + x));
            assert!((0xffff_f000 | seed) < EMPTY);
        }
    }
}
