//! Plan 33. Compare coordinate encodings (9B) or two-owner selection
//! kernels (9E) or pass schedules (9F) on the same dense jump chain.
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

#[derive(Clone, Copy)]
pub(super) enum Trial {
    Encoding,
    Pair,
    Schedule,
}

fn compare(
    world: &World,
    size: UVec2,
    masks: &[u32],
    mode: usize,
    timing: bool,
    trial: Trial,
) -> Vec<u32> {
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
    let (control, alternative, names) = match trial {
        Trial::Encoding => (
            SeedPath::Dense,
            Some(SeedPath::Relative),
            ["absolute", "relative", "absolute-repeat", "relative-repeat"],
        ),
        Trial::Pair => (
            SeedPath::Relative,
            Some(SeedPath::ExplicitPair),
            ["loop", "pair", "loop-repeat", "pair-repeat"],
        ),
        Trial::Schedule => (
            SeedPath::ExplicitPair,
            None,
            ["six", "single", "six-repeat", "single-repeat"],
        ),
    };
    let make = |path| Propagation::new(device, &module, &input, &scratch, size, (mode, 12), path);
    let control = make(control);
    let alternative = alternative.map(make);
    let dispatch = |encoder: &mut CommandEncoder, index: usize, last: usize| {
        if index == 0 {
            control.dispatch_groups(encoder, &control.passes[..=last]);
        } else if let Some(path) = &alternative {
            path.dispatch_groups(encoder, &path.passes[..=last]);
        } else {
            control.dispatch_single_pass(encoder, &control.passes[..=last]);
        }
    };
    let capture = |index, last: usize| {
        let mut encoder = device.create_command_encoder(&default());
        dispatch(&mut encoder, index, last);
        queue.submit([encoder.finish()]);
        read::<u32>(world, &scratch[last % 2], bytes)
    };
    // For 9E and 9F replay each prefix from the original masks. A later jump
    // can discard an earlier difference, even if the final hashes agree.
    let last = STEPS.len() - 1;
    let pair = !matches!(trial, Trial::Encoding);
    if pair && !timing {
        for (i, step) in STEPS[..last].iter().enumerate() {
            let a = capture(0, i);
            let b = capture(1, i);
            assert!(a == b, "candidate slots diverged at step {step}");
        }
    }
    let expected = capture(0, last);
    let mut decoded = capture(1, last);
    assert_eq!(decoded.len(), expected.len());
    for (i, word) in decoded.iter_mut().enumerate() {
        let pixel = u32::try_from(i / slots / 4).unwrap();
        let at = UVec2::new(pixel % size.x, pixel / size.x);
        let packed = *word;
        *word = decode(packed, at, size);
        assert_eq!(
            if pair { packed } else { *word },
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
        let schedule = matches!(trial, Trial::Schedule);
        let frames = if schedule { 32 } else { 8 };
        contours::dilation::measure_replay(world, names, 16, frames, schedule, |encoder, i| {
            dispatch(encoder, i % 2, last);
        });
    }
    decoded
}

pub(super) fn run_pair(world: &World, scene: &Scene, timing: bool, trial: Trial) {
    assert!(fits(&STEPS));
    let result = compare(world, scene.size, &scene.boundaries(), 2, timing, trial);
    if timing {
        return;
    }
    combined::save("two-12", bytemuck::cast_slice(&result));

    // At the centre of lane 0 three owners are equidistant. Owner 7
    // appears twice, so keep its left seed and evict owner 9 for 1.
    let at = |x: usize, y: usize| (5 * y + x) * 4;
    let mut masks = [0u32; 5 * 3 * 4];
    masks[at(2, 0)] = 1 << 9;
    masks[at(1, 1)] = 1 << 7;
    masks[at(3, 1)] = 1 << 7;
    masks[at(2, 2)] = 1 << 1;
    masks[at(2, 1) + 1] = (1 << 31) | (1 << 16) | 1;
    masks[at(0, 0) + 3] = 1 << 31;
    let data = compare(world, UVec2::new(5, 3), &masks, 2, false, trial);
    let centre = at(2, 1) * 2;
    let mut winners = [data[centre], data[centre + 1]];
    winners.sort_unstable();
    let absolute = |owner: u32, pixel: u32| (owner << 24) | pixel;
    assert_eq!(winners, [absolute(1, 12), absolute(7, 6)]);
    assert_eq!(
        &data[centre + 2..centre + 8],
        &[7, absolute(16, 7), EMPTY, EMPTY, absolute(31, 0), EMPTY]
    );
}

pub(super) fn run(world: &World, scene: &Scene, timing: bool) {
    // A wider chain would run absolute on both sides. Do not report that
    // as a successful comparison of two different layouts.
    assert!(fits(&STEPS));
    let masks = scene.boundaries();
    if timing {
        let mode = if scene.layers.len() == 1 { 0 } else { 2 };
        compare(world, scene.size, &masks, mode, true, Trial::Encoding);
        return;
    }
    for (mode, name) in NAMES.iter().enumerate() {
        let result = compare(world, scene.size, &masks, mode, false, Trial::Encoding);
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
    let result = compare(world, size, &test, 0, false, Trial::Encoding);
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
