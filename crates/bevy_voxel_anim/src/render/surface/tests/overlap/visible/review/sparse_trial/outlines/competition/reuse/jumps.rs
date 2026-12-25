//! Replay the explicit two-owner kernel with the retained-field paint pass.
//! A one-pixel screen-space pan changes the input masks and depths.
use super::*;
mod exchange;

const PHASES: [&str; 7] = [
    "seed", "jump16", "jump8", "jump4", "jump2", "jump1", "paint",
];

// The same dispatch order and timestamps for controls and candidates.
// Prefix captures stop at `steps` before the ping-pong buffers are reused.
fn dispatch(
    encoder: &mut CommandEncoder,
    build: &Propagation,
    steps: usize,
    last: Option<&exchange::LastJump>,
    marks: Option<wave_review::Marks<'_>>,
) {
    let mut pass = encoder.begin_compute_pass(&default());
    pass.set_pipeline(&build.kernel);
    for (i, group) in build.passes[..steps].iter().enumerate() {
        if i > 0
            && let Some(m) = marks
        {
            pass.write_timestamp(m.set, m.start + u32::try_from(i).unwrap());
        }
        let binding = if i + 1 == STEPS.len()
            && let Some(jump) = last
        {
            pass.set_pipeline(&jump.pipeline);
            &jump.group
        } else {
            group
        };
        pass.set_bind_group(0, &**binding, &[]);
        pass.dispatch_workgroups(build.groups.x, build.groups.y, 4);
    }
}

fn encode(
    e: &mut CommandEncoder,
    field: &Field,
    frame: &Frame,
    force: bool,
    marks: Option<wave_review::Marks<'_>>,
    last: Option<&exchange::LastJump>,
) -> bool {
    field.encode_with(e, frame, force, |encoder| {
        dispatch(encoder, &frame.build, STEPS.len(), last, marks);
        if let Some(m) = marks {
            encoder.write_timestamp(m.set, m.start + u32::try_from(STEPS.len()).unwrap());
        }
    })
}

fn pan<T: Default>(pixels: &mut [T], width: u32) {
    for row in pixels.chunks_exact_mut(width as usize * 4) {
        row.rotate_right(4);
        row[..4].fill_with(T::default);
    }
}

fn verify_outputs(
    world: &World,
    trials: [&Trial; 2],
    field: &Field,
    frames: &[Frame; 2],
    last: Option<&exchange::LastJump>,
) {
    let device = world.resource::<RenderDevice>();
    let queue = world.resource::<RenderQueue>();
    let mut outputs = Vec::new();
    for i in [0, 1, 0] {
        let trial = trials[i];
        let (_, seeds, paint) = trial.capture(
            &trial.fresh,
            &trial.frame(&trial.fresh, frames[i].key.revisions, BASE),
            true,
        );
        let mut e = device.create_command_encoder(&default());
        assert!(encode(&mut e, field, &frames[i], false, None, last));
        queue.submit([e.finish()]);
        assert!(
            seeds
                .iter()
                .eq(&read::<u32>(world, &field.seeds[1], field.seeds[1].size())),
            "seeds mismatch at pan {i}"
        );
        assert!(
            paint
                .iter()
                .eq(&read::<u32>(world, &trial.result, trial.result.size())),
            "paint mismatch at pan {i}"
        );
        let hash = blake3::hash(bytemuck::cast_slice(&seeds));
        let colour = blake3::hash(bytemuck::cast_slice(&paint));
        eprintln!("jump_hash,{i},{hash},{colour}");
        outputs.push((hash, colour));
        if outputs.len() == 1 && std::env::var_os("RWR_OUTLINE_HASH_ONLY").is_none() {
            trial.save(&seeds, 12);
        }
    }
    assert_ne!(outputs[0].0, outputs[1].0);
    eprintln!("jump_window,{},{}", trials[0].size.x, trials[0].size.y);
    assert_eq!(outputs[0], outputs[2]);
    if let Ok(expected) = std::env::var("RWR_JUMP_HASHES") {
        let [(a, b), (c, d)] = [outputs[0], outputs[1]];
        assert_eq!(format!("{a},{b},{c},{d}"), expected);
    }
}

pub(in super::super) fn profile_jumps(world: &World, mut scene: Scene, share: bool) {
    let device = world.resource::<RenderDevice>();
    assert!(
        device
            .wgpu_device()
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_PASSES)
    );
    wave_review::neighbours(world);
    if share {
        exchange::fixtures(world);
    }
    let original = Trial::new(world, &scene, 2);
    original.upload(&scene, true);
    let field = &original.cached;
    let shifted = Trial::new(world, &scene, 2);
    for layer in &mut scene.layers {
        pan(layer, scene.size.x);
    }
    pan(&mut scene.wall, scene.size.x);
    shifted.upload(&scene, true);

    // Both inputs alternate through one cache. The independent control
    // uses the 9D loop, separate passes and its own scratch.
    let frames = [(0, &original), (1, &shifted)].map(|(projection, trial)| {
        let rev = Revisions {
            projection,
            ..default()
        };
        let mut frame = trial.frame(field, rev, BASE);
        frame.build = Propagation::new(
            device,
            &trial.module,
            &trial.input,
            &field.seeds,
            trial.size,
            (2, BASE.width),
            SeedPath::ExplicitPair,
        );
        frame
    });
    let last = share.then(|| exchange::LastJump::new(&original, field));
    if let Some(jump) = &last {
        for (trial, frame) in [&original, &shifted].into_iter().zip(&frames) {
            exchange::verify_prefixes(trial, field, &frame.build, jump);
        }
    }
    verify_outputs(world, [&original, &shifted], field, &frames, last.as_ref());
    if std::env::var_os("RWR_OUTLINE_PORTABLE").is_some() {
        return;
    }
    if let Some(jump) = last {
        exchange::compare(world, field, &frames, &jump);
        return;
    }
    wave_review::measure(world, "hit", &["paint"], |e, _, marks| {
        assert!(!encode(e, field, &frames[0], false, marks, None));
    });
    wave_review::measure(world, "forced", &PHASES, |e, _, marks| {
        assert!(encode(e, field, &frames[0], true, marks, None));
    });
    wave_review::measure(world, "pan", &PHASES, |e, n, marks| {
        assert!(encode(e, field, &frames[1 - n % 2], false, marks, None));
    });
}
