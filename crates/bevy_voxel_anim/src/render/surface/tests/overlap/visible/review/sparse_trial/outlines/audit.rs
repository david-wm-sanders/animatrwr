//! Byte colours and device-depth bits from an ordinary full-viewport draw
//! provide an independent check on atlas placement and sparse decoding.
use super::*;
use compact::DepthOwner;
use std::collections::HashSet;

type Native = [u32; 4];

impl Reference {
    pub(super) fn samples(&self, world: &World, size: UVec2, only: Option<usize>) -> Vec<Native> {
        let device = world.resource::<RenderDevice>();
        let mut encoder = device.create_command_encoder(&default());
        self.draw(world, &mut encoder, only);
        self.read_lanes(world, size, encoder)
    }

    pub(super) fn read_lanes(
        &self,
        world: &World,
        size: UVec2,
        mut encoder: CommandEncoder,
    ) -> Vec<Native> {
        let device = world.resource::<RenderDevice>();
        let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("outline reference lanes"),
            source: ShaderSource::Wgsl(include_str!("reference.wgsl").into()),
        });
        let pipeline = device.create_compute_pipeline(&RawComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some("read_reference"),
            compilation_options: default(),
            cache: None,
        });
        let scene = world
            .get::<ViewDepthStencilTexture>(world.resource::<Route>().view)
            .unwrap()
            .texture()
            .create_view(&default());
        let buffer = device.create_buffer(&BufferDescriptor {
            label: Some("reference lanes"),
            size: u64::from(size.x * size.y) * 64,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(
            "reference lanes",
            &pipeline.get_bind_group_layout(0).into(),
            &BindGroupEntries::sequential((
                &self.colour,
                &self.depth,
                &scene,
                buffer.as_entire_binding(),
            )),
        );
        {
            let mut pass = encoder.begin_compute_pass(&default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &*group, &[]);
            pass.dispatch_workgroups(size.x.div_ceil(8), size.y.div_ceil(8), 1);
        }
        world.resource::<RenderQueue>().submit([encoder.finish()]);
        read(world, &buffer, buffer.size())
    }
}

// The slot reservation order can change with every replay. Compare the
// same draw, screen position and lane, never a raw index between runs.
pub(super) struct Snapshot {
    slots: Vec<u32>,
    hits: Vec<DepthOwner>,
    pub(super) overlay: Vec<[u16; 4]>,
}

impl Snapshot {
    pub(super) fn new(world: &World, surface: &Surface) -> Self {
        let mut encoder = world
            .resource::<RenderDevice>()
            .create_command_encoder(&default());
        surface.gather(world, &mut encoder);
        surface.order(world, &mut encoder);
        world.resource::<RenderQueue>().submit([encoder.finish()]);
        let pool = surface.scratch.pool.as_ref().unwrap();
        let slots = read::<u32>(world, &pool.slots, pool.slots.size());
        assert!((1..=pool.capacity).contains(&slots[0]));
        let mut used = slots[1..]
            .iter()
            .copied()
            .filter(|s| *s != u32::MAX)
            .collect::<Vec<_>>();
        used.sort_unstable();
        assert!(used.into_iter().eq(0..slots[0]));
        Self {
            hits: read(
                world,
                &surface.scratch.winners,
                u64::from(slots[0])
                    * u64::from(TILE * TILE * 4)
                    * WinnerFormat::DepthOwner.stride(),
            ),
            slots,
            overlay: read(world, &surface.output, surface.output.size()),
        }
    }

    fn index(&self, rect: [u32; 8], x: u32, y: u32, lane: u32) -> Option<usize> {
        let [left, top, right, _, _, _, _, base] = rect;
        let columns = right.div_ceil(TILE) - left / TILE;
        let entry = base + (y / TILE - top / TILE) * columns + x / TILE - left / TILE;
        let slot = self.slots[entry as usize];
        if slot == u32::MAX {
            return None;
        }
        let index = ((slot * TILE + y % TILE) * TILE + x % TILE) * 4 + lane;
        Some(index as usize)
    }
    pub(super) fn at(&self, rect: [u32; 8], x: u32, y: u32, lane: u32) -> Option<DepthOwner> {
        let hit = self.hits[self.index(rect, x, y, lane)?];
        if hit.depth < 0. {
            return None;
        }
        assert!(hit.owner != 0 && hit.depth <= 1.);
        Some(hit)
    }
}

pub(super) fn rgba(sample: [u16; 4]) -> [f32; 4] {
    sample.map(|value| half::f16::from_bits(value).to_f32())
}

// Reconstruct all lanes, including empty tiles and clipped viewport borders.
// Every compared point is local to its own cloud, even on a shared page.
fn coverage(
    world: &World,
    surface: &Surface,
    reference: &Reference,
    both: &Snapshot,
    main: &Snapshot,
) {
    let size = surface.layout.size;
    let route = world.resource::<Route>();
    let mut nearest = vec![0u32; main.overlay.len()];
    let mut map = vec![0_u8; main.overlay.len() / 4];
    let mut active = HashSet::new();
    let mut outlines = HashSet::new();
    let (mut exposed, mut gaps, mut covered, mut unchanged) = (0, 0, 0, 0);
    for (i, &rect) in surface.layout.words.iter().enumerate() {
        let count = world
            .get::<BillboardBuffers>(route.draws[i].0)
            .unwrap()
            .points
            .point_count();
        let [left, top, right, bottom, ..] = rect;
        let isolated = (route.draws.len() == 2).then(|| reference.samples(world, size, Some(i)));
        let mut occupied = 0;
        for y in top..bottom {
            for x in left..right {
                for lane in 0..4 {
                    let index = ((y * size.x + x) * 4 + lane) as usize;
                    let hit = main.at(rect, x, y, lane);
                    if let Some(h) = hit {
                        assert_eq!((h.owner - 1) & 1, 0);
                        assert!(((h.owner - 1) >> 1) < u32::try_from(count).unwrap());
                        active.insert((i, (h.owner - 1) >> 1));
                        nearest[index] = nearest[index].max(h.depth.to_bits());
                        occupied += 1;
                        covered += 1;
                    }
                    if let Some(h) = both.at(rect, x, y, lane) {
                        if h.owner & 1 == 0 {
                            outlines.insert((i, (h.owner - 1) >> 1));
                            if hit.is_some() {
                                exposed += 1;
                                map[index / 4] |= 2;
                            } else {
                                gaps += 1;
                                map[index / 4] |= 4;
                            }
                        } else {
                            let current = hit.unwrap();
                            assert_eq!(
                                (h.owner, h.depth.to_bits()),
                                (current.owner, current.depth.to_bits())
                            );
                            unchanged += 1;
                            map[index / 4] |= 1;
                        }
                    } else {
                        assert!(hit.is_none());
                    }
                    if let Some(samples) = &isolated {
                        assert_eq!(samples[index][1], hit.map_or(0, |h| h.depth.to_bits()));
                    }
                }
            }
        }
        if let Some(samples) = isolated {
            assert_eq!(occupied, samples.iter().filter(|s| s[0] != 0).count());
        }
    }
    let native = reference.samples(world, size, None);
    let mut blocked = 0;
    for (i, &[pixel, depth, wall, _]) in native.iter().enumerate() {
        assert_eq!(depth, nearest[i], "depth lane {i}");
        let visible = pixel != 0 && depth >= wall;
        let colour = rgba(main.overlay[i]);
        if visible {
            let expected = pixel.to_le_bytes().map(|b| f32::from(b) / 255.);
            for (actual, target) in colour.into_iter().zip(expected) {
                assert!(
                    (actual - target).abs() <= 0.0005,
                    "colour lane {i}: {colour:?} vs {expected:?}"
                );
            }
        } else {
            if pixel != 0 {
                blocked += 1;
            }
            assert_eq!(colour, [0.; 4]);
        }
    }
    if native.iter().any(|s| s[2] > 0) {
        assert!(blocked > 0 && blocked < covered);
    }
    eprintln!(
        "coverage,{covered},{unchanged},{exposed},{gaps},{},{},{blocked},{}",
        active.len(),
        outlines.difference(&active).count(),
        main.slots.len() - 1 - main.slots[0] as usize
    );
    assert!(covered > 0 && unchanged > 0);
    assert_eq!(covered, unchanged + exposed);
    if let Some(path) = std::env::var_os("RWR_OUTLINE_MAP") {
        use std::io::Write;
        std::fs::File::create_new(path)
            .unwrap()
            .write_all(&map)
            .unwrap();
    }
}

fn transparency(world: &World, surface: &mut Surface, reference: &Reference, scene: &str) {
    let size = surface.layout.size;
    let samples = [0, 1].map(|i| reference.samples(world, size, Some(i)));
    for alpha in [[0.5, 0.5], [0., 1.], [1., 0.]] {
        surface.fades = alpha.map(SurfaceFade::Uniform).to_vec();
        let snapshot = Snapshot::new(world, surface);
        let (mut shared, mut ties, mut rejected) = (0, 0, 0);
        for (i, &pixel) in snapshot.overlay.iter().enumerate() {
            let mut expected = [0.; 4];
            let mut seen = 0;
            let a = samples[0][i];
            let b = samples[1][i];
            // Hardware GreaterEqual makes the later cloud win equal depths.
            let order = if a[1] <= b[1] { [0, 1] } else { [1, 0] };
            for j in order {
                let [colour, depth, wall, _] = samples[j][i];
                if colour == 0 {
                    continue;
                }
                if depth < wall {
                    rejected += 1;
                    continue;
                }
                let source = colour.to_le_bytes().map(|v| f32::from(v) / 255.);
                for k in 0..4 {
                    expected[k] = source[k] * alpha[j] + expected[k] * (1. - alpha[j]);
                }
                seen += 1;
            }
            let actual = rgba(pixel);
            if seen == 2 {
                shared += 1;
                if a[1] == b[1] {
                    ties += 1;
                }
            }
            assert!(
                actual
                    .into_iter()
                    .zip(expected)
                    .all(|(x, y)| (x - y).abs() <= 0.0005),
                "blend lane {i}: {actual:?} vs {expected:?}"
            );
        }
        eprintln!("opacity,{alpha:?},{shared},{ties},{rejected}");
        match scene {
            "tie" => assert!(shared > 0 && ties == shared),
            "pair" => assert!(shared > 0),
            "touch" => assert_eq!(shared, 0),
            "wall" => assert!(rejected > 0 && shared > 0),
            _ => unreachable!(),
        }
    }
}

pub(super) fn check(app: &mut App, surface: &mut Surface, reference: &Reference, scene: &str) {
    select(app, false);
    let both = Snapshot::new(app.sub_app(RenderApp).world(), surface);
    select(app, true);
    let world = app.sub_app(RenderApp).world();
    let main = Snapshot::new(world, surface);
    coverage(world, surface, reference, &both, &main);
    check_reads(world, surface, &main);
    if surface.fades.len() == 2 {
        transparency(world, surface, reference, scene);
    }
}

// Validate the read-cost kernel against the CPU directory walk. Test the
// four cardinal neighbours in the same lane, including across tile edges.
fn check_reads(world: &World, surface: &Surface, snapshot: &Snapshot) {
    let probe = profile::Probe::new(world, surface);
    let mut encoder = world
        .resource::<RenderDevice>()
        .create_command_encoder(&default());
    probe.dispatch(&mut encoder, true);
    world.resource::<RenderQueue>().submit([encoder.finish()]);
    let sums = read::<u32>(world, &probe.output, probe.output.size());
    let mut crossed = 0_u64;
    for &rect in &surface.layout.words {
        let [left, top, right, bottom, ..] = rect;
        for y in top..bottom {
            for x in left..right {
                for lane in 0..4 {
                    let Some(index) = snapshot.index(rect, x, y, lane) else {
                        continue;
                    };
                    let mut checksum = 0;
                    for (col, row) in [
                        (x, y),
                        (x.wrapping_sub(1), y),
                        (x + 1, y),
                        (x, y.wrapping_sub(1)),
                        (x, y + 1),
                    ] {
                        if (left..right).contains(&col)
                            && (top..bottom).contains(&row)
                            && let Some(hit) = snapshot.at(rect, col, row, lane)
                        {
                            checksum ^= hit.depth.to_bits() ^ hit.owner;
                            crossed += u64::from(col / TILE != x / TILE || row / TILE != y / TILE);
                        }
                    }
                    assert_eq!(sums[index], checksum);
                }
            }
        }
    }
    assert!(crossed > 0);
    eprintln!("cross_tile_reads,{crossed}");
}
