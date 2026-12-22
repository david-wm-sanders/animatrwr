//! Probe depth errors before spending production storage on gradients.
use super::*;

pub(super) fn source() -> String {
    centre_shader() + "\n" + include_str!("../../../mask_depth.wgsl")
}

type Hits = Vec<Vec<(u32, u32)>>;

fn capture(
    trial: &Tiled,
    control: &Work,
    inputs: &Inputs,
    shader: Option<&RenderPipeline>,
) -> Hits {
    let world = trial.view.world;
    let mesh = &trial.view.mesh;
    let mut encoder = world
        .resource::<RenderDevice>()
        .create_command_encoder(&default());
    mesh.capture(
        &mut encoder,
        &inputs.panes,
        &inputs.order,
        &control.lists,
        shader.map_or(gpu::Capture::Lists, gpu::Capture::Packed),
    );
    world.resource::<RenderQueue>().submit([encoder.finish()]);
    let lanes = if shader.is_some() { 1 } else { 4 };
    let words = 1 + trial.grid.samples / 4 * lanes;
    let heads = read::<u32>(world, &control.lists.0, words as u64 * 4);
    let n = heads[0] as usize;
    assert!((1..=trial.grid.nodes).contains(&n));
    let nodes = read::<Node>(world, &control.lists.1, (n * size_of::<Node>()) as u64);
    let mut hits = vec![Vec::new(); trial.grid.samples];
    let mut seen = vec![false; n];
    for (head, &first) in heads[1..].iter().enumerate() {
        let mut link = first;
        while link != 0 {
            let i = (link - 1) as usize;
            assert!(!std::mem::replace(&mut seen[i], true));
            let node = nodes[i];
            if shader.is_some() {
                for lane in 0..4 {
                    if node.pad & (1 << lane) != 0 {
                        hits[4 * head + lane].push((node.rgba[lane].to_bits(), node.key));
                    }
                }
            } else {
                hits[head].push((node.depth.to_bits(), node.key));
            }
            link = node.next;
        }
    }
    assert!(seen.into_iter().all(|v| v));
    // Positive reverse-Z bits are ordered, then stable draw/triangle key.
    for row in &mut hits {
        row.sort_unstable();
    }
    hits
}

fn compare(name: &str, mode: &str, reference: &Hits, actual: &Hits) -> usize {
    let (mut changed, mut order, mut coverage, mut worst) = (0, 0, 0, 0);
    for (a, b) in reference.iter().zip(actual) {
        if a == b {
            continue;
        }
        changed += 1;
        if a.len() != b.len() {
            coverage += 1;
            continue;
        }
        if a.iter().map(|p| p.1).ne(b.iter().map(|p| p.1)) {
            order += 1;
        }
        for &(z, k) in a {
            if let Some(&(other, _)) = b.iter().find(|p| p.1 == k) {
                worst = worst.max(z.abs_diff(other));
            }
        }
    }
    eprintln!("depth,{name},{mode},{changed},{coverage},{order},{worst}");
    changed
}

pub(super) fn probe(trial: &Tiled, control: &Work) {
    let device = trial.view.world.resource::<RenderDevice>();
    let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("gradient reconstruction"),
        source: ShaderSource::Wgsl(source().into()),
    });
    let pipelines = ["probe_float", "probe_half"]
        .map(|name| (name, gpu::mesh_pipeline(device, &module, name, true)));
    let x = Pane::full([0.25, 0.75], Vec3::X);
    let mut y = x;
    for (i, c) in y.corners.iter_mut().enumerate() {
        c[2] = if i < 2 { 0.125 } else { 0.875 };
    }
    let steep = Pane::full([0.03, 0.92], Vec3::X);
    let mut close = steep;
    for c in &mut close.corners {
        c[2] = f32::from_bits(c[2].to_bits() + 1);
    }
    let mut clipped = Pane::full([-0.1, 1.1], Vec3::Y);
    clipped.corners[0][0] = -1.2;
    clipped.corners[2][0] = -1.2;
    for (name, panes, opaque) in [
        ("x", &[x][..], 0.),
        ("y", &[y][..], 0.),
        ("opaque", &[x][..], 0.502),
        ("steep", &[steep][..], 0.),
        ("clipped", &[clipped][..], 0.),
        ("near", &[close, steep][..], 0.),
        ("tie", &[x, x][..], 0.),
    ] {
        let inputs = trial.prepare(
            &Case {
                name,
                panes,
                opaque,
                background: Vec4::ZERO,
            },
            true,
        );
        let reference = capture(trial, control, &inputs, None);
        for (mode, pipe) in &pipelines {
            let actual = capture(trial, control, &inputs, Some(pipe));
            let changed = compare(name, mode, &reference, &actual);
            if matches!(name, "x" | "y" | "opaque" | "tie") {
                assert_eq!(changed, 0);
            }
        }
    }
}
