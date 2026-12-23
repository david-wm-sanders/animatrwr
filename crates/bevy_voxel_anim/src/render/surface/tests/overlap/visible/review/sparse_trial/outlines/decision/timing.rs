//! Independent serial and GPU runs. One submission per measured chain.
//! Keep the renderer frozen while rotating direction across repeats.
use super::*;
use std::time::Instant;

const FRAMES: u32 = 24;
const MARKS: u32 = 4;
const BYTES: u64 = (FRAMES * MARKS) as u64 * 8;

struct Stamps {
    set: wgpu::QuerySet,
    out: Buffer,
}

impl Stamps {
    fn new(device: &RenderDevice) -> Self {
        let gpu = device.wgpu_device();
        assert!(gpu.features().contains(
            WgpuFeatures::TIMESTAMP_QUERY | WgpuFeatures::TIMESTAMP_QUERY_INSIDE_ENCODERS
        ));
        Self {
            set: gpu.create_query_set(&wgpu::QuerySetDescriptor {
                label: None,
                ty: wgpu::QueryType::Timestamp,
                count: FRAMES * MARKS,
            }),
            out: device.create_buffer(&BufferDescriptor {
                label: None,
                size: BYTES,
                usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
        }
    }

    fn results(&self, world: &World, label: &str, hardware: bool) {
        let queue = world.resource::<RenderQueue>();
        let mut encoder = world
            .resource::<RenderDevice>()
            .create_command_encoder(&default());
        encoder.resolve_query_set(&self.set, 0..FRAMES * MARKS, &self.out, 0);
        queue.submit([encoder.finish()]);
        let ticks = read::<u64>(world, &self.out, BYTES);
        let scale = f64::from(queue.get_timestamp_period()) / 1e6;
        for (kind, start, end) in [
            ("total", 0, 3),
            ("gather", 0, 1),
            ("filter", 1, 2),
            ("deliver", 2, 3),
        ] {
            if hardware && kind != "total" {
                continue;
            }
            let mut ms = ticks
                .as_chunks::<4>()
                .0
                .iter()
                .map(|v| f64::from(u32::try_from(v[end] - v[start]).unwrap()) * scale)
                .collect::<Vec<_>>();
            report(kind, label, &mut ms);
        }
    }
}

pub(super) fn measure(
    app: &mut App,
    surface: &Surface,
    target: &Reference,
    chain: &Chain,
    gpu: bool,
) {
    let stamps = gpu.then(|| Stamps::new(app.sub_app(RenderApp).world().resource()));
    for (block, order) in [[0, 1, 2, 3, 4], [4, 3, 2, 1, 0]].into_iter().enumerate() {
        for mode in order {
            select(app, mode != 0);
            let world = app.sub_app(RenderApp).world();
            let device = world.resource::<RenderDevice>();
            let queue = world.resource::<RenderQueue>();
            let mut elapsed = Vec::with_capacity(FRAMES as usize);
            let mut dispatches = 0;
            let hardware = mode < 2;
            for frame in 0..12 + FRAMES {
                let start = Instant::now();
                let mut encoder = device.create_command_encoder(&default());
                let mark = |encoder: &mut CommandEncoder, i: u32| {
                    if let Some(s) = &stamps
                        && frame >= 12
                    {
                        encoder.write_timestamp(&s.set, (frame - 12) * MARKS + i);
                    }
                };
                mark(&mut encoder, 0);
                if hardware {
                    target.draw(world, &mut encoder, None);
                    mark(&mut encoder, 1);
                    mark(&mut encoder, 2);
                } else {
                    let stats = surface.frame(world).gather_with(
                        &mut encoder,
                        &surface.kernels.gather,
                        Gather::Batched,
                        None,
                        None,
                    );
                    dispatches = stats.dispatches + 1;
                    mark(&mut encoder, 1);
                    chain.filter(&mut encoder, mode - 2);
                    mark(&mut encoder, 2);
                    chain.draw(&mut encoder, target);
                }
                mark(&mut encoder, 3);
                queue.submit([encoder.finish()]);
                device.poll(driver::readback_wait()).unwrap();
                if frame >= 12 {
                    elapsed.push(start.elapsed().as_secs_f64() * 1e3);
                }
            }
            if !hardware {
                let pool = surface.scratch.pool.as_ref().unwrap();
                assert!((1..=pool.capacity).contains(&count(world, pool)));
            }
            let label = format!("{block},{},{dispatches}", NAMES[mode]);
            if let Some(s) = &stamps {
                s.results(world, &label, hardware);
            } else {
                report("serial", &label, &mut elapsed);
            }
        }
    }
}
