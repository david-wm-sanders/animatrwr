//! Stage 9D. One retained geometric field per frozen view and reference
//! field rebuilt on demand. Only the optional effect uses candidate lists.
use super::*;
use std::cell::Cell;
mod jumps;
pub(super) use jumps::profile_jumps;

const SHADE: &str = include_str!("reuse.wgsl");
const REACH: u32 = 16;

// These revisions are supplied by the fixture, not inferred by reading
// GPU data or from "paused". A live view must track each dependency or
// conservatively rebuild. A new view/size allocates its own replay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Revisions {
    pose: u32,
    projection: u32,
    viewport: u32,
    depth: u32,
    sample_layout: u32,
    coverage: u32,
    ownership: u32,
}

#[derive(Clone, Copy)]
struct Style {
    tint: [f32; 3],
    opacity: f32,
    intensity: f32,
    width: u32,
}

const BASE: Style = Style {
    tint: [1., 0.1, 0.1],
    opacity: 1.,
    intensity: 1.,
    width: 2,
};
const FLASH: Style = Style {
    tint: [0.2, 1., 0.3],
    opacity: 0.6,
    intensity: 0.75,
    width: 12,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
    revisions: Revisions,
    eligible: bool,
    weight: Option<u32>,
}

impl Key {
    fn new(revisions: Revisions, style: Style, weighted: bool) -> Option<Self> {
        // Owner zero is the only changing row. The other owners and the
        // candidate budget stay fixed for the lifetime of this trial.
        (style.width <= REACH).then_some(Self {
            revisions,
            eligible: style.opacity > 0.,
            weight: weighted.then_some(style.width),
        })
    }
}

struct Field {
    seeds: [Buffer; 2],
    valid: Cell<Option<Key>>,
}

impl Field {
    fn new(device: &RenderDevice, bytes: u64) -> Self {
        let seeds = std::array::from_fn(|_| {
            device.create_buffer(&BufferDescriptor {
                label: Some("dense relative field"),
                size: bytes,
                mapped_at_creation: false,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            })
        });
        Self {
            seeds,
            valid: Cell::new(None),
        }
    }

    fn encode(&self, encoder: &mut CommandEncoder, frame: &Frame, force: bool) -> bool {
        self.encode_with(encoder, frame, force, |e| frame.build.dispatch(e))
    }

    fn encode_with(
        &self,
        encoder: &mut CommandEncoder,
        frame: &Frame,
        force: bool,
        build: impl FnOnce(&mut CommandEncoder),
    ) -> bool {
        let rebuild = force || self.valid.get() != Some(frame.key);
        if rebuild {
            build(encoder);
            self.valid.set(Some(frame.key));
        }
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(frame.shader);
        pass.set_bind_group(0, &*frame.paint, &[]);
        pass.dispatch_workgroups(frame.build.groups.x, frame.build.groups.y, 4);
        rebuild
    }
}

struct Frame<'a> {
    key: Key,
    build: Propagation,
    shader: &'a ComputePipeline,
    paint: BindGroup,
}

struct Trial<'a> {
    world: &'a World,
    size: UVec2,
    mode: usize,
    module: wgpu::ShaderModule,
    shader: ComputePipeline,
    input: Buffer,
    depths: Buffer,
    result: Buffer,
    cached: Field,
    fresh: Field,
}

impl<'a> Trial<'a> {
    fn new(world: &'a World, scene: &Scene, mode: usize) -> Self {
        assert!(relative::fits(&STEPS));
        assert!(scene.layers.len() <= 5);
        let device = world.resource::<RenderDevice>();
        let module = |source: &'static str| {
            device.create_and_validate_shader_module(ShaderModuleDescriptor {
                label: Some("field reuse"),
                source: ShaderSource::Wgsl(source.into()),
            })
        };
        let shader = device.create_compute_pipeline(&RawComputePipelineDescriptor {
            label: Some("shade retained candidates"),
            layout: None,
            module: &module(SHADE),
            entry_point: Some("shade"),
            compilation_options: default(),
            cache: None,
        });
        let plane = u64::try_from(scene.wall.len()).unwrap() * 4;
        let bytes = plane * u64::from(COUNTS[mode]);
        let buffer = |size, usage| {
            assert!(size <= device.limits().max_storage_buffer_binding_size);
            device.create_buffer(&BufferDescriptor {
                label: None,
                size,
                mapped_at_creation: false,
                usage: BufferUsages::STORAGE | usage,
            })
        };
        Self {
            world,
            size: scene.size,
            mode,
            module: module(SHADER),
            shader,
            input: buffer(plane, BufferUsages::COPY_DST),
            depths: buffer(
                plane * (1 + u64::try_from(scene.layers.len()).unwrap()),
                BufferUsages::COPY_DST,
            ),
            result: buffer(bytes, BufferUsages::COPY_SRC),
            cached: Field::new(device, bytes),
            fresh: Field::new(device, bytes),
        }
    }

    fn upload(&self, scene: &Scene, eligible: bool) {
        let mut masks = scene.boundaries();
        if !eligible {
            for m in &mut masks {
                *m &= !1;
            }
        }
        let mut depths = scene.wall.clone();
        for layer in &scene.layers {
            depths.extend(layer.iter().map(|hit| hit[0]));
        }
        let queue = self.world.resource::<RenderQueue>();
        queue.write_buffer(&self.input, 0, bytemuck::cast_slice(&masks));
        queue.write_buffer(&self.depths, 0, bytemuck::cast_slice(&depths));
    }

    fn frame(&self, field: &Field, rev: Revisions, style: Style) -> Frame<'_> {
        let key = Key::new(rev, style, self.mode == 1).expect("outside reserved effect reach");
        let device = self.world.resource::<RenderDevice>();
        let build = Propagation::new(
            device,
            &self.module,
            &self.input,
            &field.seeds,
            self.size,
            (self.mode, style.width),
            SeedPath::Relative,
        );
        let [r, g, b] = style.tint.map(f32::to_bits);
        let params = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("appearance row"),
            usage: BufferUsages::UNIFORM,
            contents: bytemuck::cast_slice(&[
                self.size.x,
                self.size.y,
                COUNTS[self.mode],
                style.width,
                r,
                g,
                b,
                style.opacity.to_bits(),
                style.intensity.to_bits(),
                0,
                0,
                0,
            ]),
        });
        let paint = device.create_bind_group(
            "shade field",
            &self.shader.get_bind_group_layout(0).into(),
            &BindGroupEntries::sequential((
                params.as_entire_binding(),
                field.seeds[1].as_entire_binding(),
                self.depths.as_entire_binding(),
                self.result.as_entire_binding(),
            )),
        );
        Frame {
            key,
            build,
            shader: &self.shader,
            paint,
        }
    }

    fn capture(&self, field: &Field, frame: &Frame, force: bool) -> (bool, Vec<u32>, Vec<u32>) {
        let mut encoder = self
            .world
            .resource::<RenderDevice>()
            .create_command_encoder(&default());
        let rebuilt = field.encode(&mut encoder, frame, force);
        self.world
            .resource::<RenderQueue>()
            .submit([encoder.finish()]);
        let fetch = |b: &Buffer| read::<u32>(self.world, b, b.size());
        (rebuilt, fetch(&field.seeds[1]), fetch(&self.result))
    }

    fn verify(&self, rev: Revisions, style: Style, miss: bool) -> (Vec<u32>, Vec<u32>) {
        let (rebuilt, seeds, paint) =
            self.capture(&self.cached, &self.frame(&self.cached, rev, style), false);
        assert_eq!(rebuilt, miss, "unexpected cache decision at {rev:?}");
        let (_, control, expected) =
            self.capture(&self.fresh, &self.frame(&self.fresh, rev, style), true);
        for (label, a, b) in [("seeds", &seeds, &control), ("paint", &paint, &expected)] {
            assert!(a == b, "reused {label} differ at {rev:?}");
        }
        (seeds, paint)
    }

    fn save(&self, words: &[u32], width: u32) {
        let mut decoded = words.to_vec();
        for (i, word) in decoded.iter_mut().enumerate() {
            let p = u32::try_from(i).unwrap() / (4 * COUNTS[self.mode]);
            *word = relative::decode(
                *word,
                UVec2::new(p % self.size.x, p / self.size.x),
                self.size,
            );
        }
        combined::save(
            &format!("{}-{width}", NAMES[self.mode]),
            bytemuck::cast_slice(&decoded),
        );
    }

    fn profile(&self) {
        // Alternate two prebound appearance rows. A genuine cache hit
        // still shades every slot and writes the same full output.
        let rev = Revisions::default();
        let (_, base) = self.verify(rev, BASE, true);
        let (_, flash) = self.verify(rev, FLASH, false);
        assert!(base.iter().ne(&flash));
        let frames = [BASE, FLASH]
            .map(|style| [&self.fresh, &self.cached].map(|f| self.frame(f, rev, style)));
        contours::dilation::measure(
            self.world,
            ["fresh", "hit", "fresh-flash", "hit-flash"],
            16,
            8,
            |encoder, i| {
                let field = [&self.fresh, &self.cached][i % 2];
                let force = i.is_multiple_of(2);
                assert_eq!(field.encode(encoder, &frames[i / 2][i % 2], force), force);
            },
        );
    }
}

fn check_paused(t: &Trial, scene: &mut Scene) {
    let mut rev = Revisions::default();
    let (start, base) = t.verify(rev, BASE, true);
    assert!(base.iter().any(|&v| v != 0));
    t.save(&start, 12);
    let styles = [
        BASE,
        Style {
            tint: FLASH.tint,
            ..BASE
        },
        Style {
            opacity: 0.5,
            ..BASE
        },
        Style {
            intensity: 0.4,
            ..BASE
        },
        Style { width: 16, ..BASE },
        FLASH,
    ];
    for (i, style) in styles.into_iter().enumerate() {
        let (seeds, paint) = t.verify(rev, style, false);
        assert!(seeds.iter().eq(&start));
        assert_eq!(paint == base, i == 0, "paused style {i}");
    }
    // Opacity zero removes an owner before the candidate cap. A zero
    // alpha contribution left in the field could displace a visible one.
    t.upload(scene, false);
    let (hidden, _) = t.verify(
        rev,
        Style {
            opacity: 0.,
            ..BASE
        },
        true,
    );
    assert!(hidden != start && hidden.iter().all(|&s| s == u32::MAX || s >> 12 != 0));
    t.upload(scene, true);
    let (restored, paint) = t.verify(rev, BASE, true);
    assert!(restored == start && paint == base);

    // Translate an opaque wall between halves of the captured view.
    // A hit immediately after each change must retain the new result.
    let wall = scene.wall.clone();
    let mut previous = restored;
    for side in [0, 1, 2] {
        rev.depth += 1;
        for (i, z) in scene.wall.iter_mut().enumerate() {
            let x = u32::try_from(i / 4).unwrap() % scene.size.x;
            *z = if (2 * x) / scene.size.x == side {
                1f32.to_bits()
            } else {
                wall[i]
            };
        }
        t.upload(scene, true);
        let (seeds, paint) = t.verify(rev, BASE, true);
        let changes = seeds.iter().zip(&previous).filter(|(a, b)| a != b).count();
        assert!(changes > 0);
        let (same, paused) = t.verify(rev, BASE, false);
        assert!(same == seeds && paused == paint);
        assert_eq!(paint == base, side == 2);
        eprintln!("occluder,{side},{changes}");
        previous = seeds;
    }
    assert!(previous.iter().eq(&start));
}

pub(super) fn run(world: &World, mut scene: Scene, timing: bool) {
    let mode = if scene.layers.len() == 1 { 0 } else { 2 };
    let trial = Trial::new(world, &scene, mode);
    eprintln!(
        "reuse,{},{},{},{}",
        scene.size.x,
        scene.size.y,
        COUNTS[mode],
        trial.cached.seeds[1].size()
    );
    trial.upload(&scene, true);
    if timing {
        trial.profile();
        return;
    }
    check_paused(&trial, &mut scene);
    drop(trial);
    let weighted = Trial::new(world, &scene, 1);
    weighted.upload(&scene, true);
    let mut last: Option<Vec<u32>> = None;
    let mut changed = 0;
    for width in [2, 4, 6, 8, 10, 12] {
        let rev = Revisions::default();
        let (seeds, _) = weighted.verify(rev, Style { width, ..BASE }, true);
        weighted.save(&seeds, width);
        let (same, _) = weighted.verify(rev, Style { width, ..FLASH }, false);
        assert!(same.iter().eq(&seeds));
        if let Some(prev) = last {
            changed += seeds.iter().zip(prev).filter(|(a, b)| *a != b).count();
        }
        last = Some(seeds);
    }
    if scene.layers.len() > 1 {
        assert!(changed > 0);
    }
    eprintln!("weighted_changes,{changed}");
}

#[test]
fn field_key_separates_appearance_from_geometry() {
    let rev = Revisions::default();
    let base = Key::new(rev, BASE, false);
    assert_eq!(base, Key::new(rev, FLASH, false));
    assert_ne!(
        base,
        Key::new(
            rev,
            Style {
                opacity: 0.,
                ..BASE
            },
            false
        )
    );
    assert_ne!(base, Key::new(rev, BASE, true));
    assert_ne!(Key::new(rev, BASE, true), Key::new(rev, FLASH, true));
    assert!(
        Key::new(
            rev,
            Style {
                width: REACH + 1,
                ..BASE
            },
            false
        )
        .is_none()
    );
    for change in [
        Revisions { pose: 1, ..rev },
        Revisions {
            projection: 1,
            ..rev
        },
        Revisions { viewport: 1, ..rev },
        Revisions { depth: 1, ..rev },
        Revisions {
            sample_layout: 1,
            ..rev
        },
        Revisions { coverage: 1, ..rev },
        Revisions {
            ownership: 1,
            ..rev
        },
    ] {
        assert_ne!(base, Key::new(change, BASE, false));
    }
}

#[test]
fn candidate_paint_shader_validates() {
    let module = naga::front::wgsl::parse_str(SHADE).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
}
