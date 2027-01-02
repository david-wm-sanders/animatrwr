//! 7B. Compare independent winners before composition, the final packed
//! samples and the original compact records after both ordering variants.
mod overlap;
use super::*;

#[test]
#[ignore = "requires supervision, High, vanilla assets and a linear camera"]
fn compact_winner_parity() {
    let label = supervised_case();
    let subject = match label.as_str() {
        "decode,single" => Scene::Single,
        "decode,full" => Scene::Full,
        _ => panic!("expected decode,single or decode,full"),
    };
    let (mut app, _, _) = scene(Path::Trial, false, subject);
    supervision::admit(&mut app, &label).unwrap();
    let world = app.sub_app(RenderApp).world();
    // Frozen scenes do not spawn the moving fixture's Effect components.
    compare(&app, &fades(world.resource::<Route>().draws.len()), false);
    driver::summary(&mut app, &label).unwrap();
}

pub(super) fn fades(count: usize) -> Vec<SurfaceFade> {
    (0..count)
        .map(|i| match i % 4 {
            0 => SurfaceFade::Sweep {
                progress: 0.5,
                bottom: 0.,
                top: 55.,
                width: 165.,
                padding: 6.,
            },
            1 => SurfaceFade::Uniform(0.),
            2 => SurfaceFade::Uniform(1.),
            _ => SurfaceFade::Uniform(f32::from_bits(1f32.to_bits() - 1)),
        })
        .collect()
}

fn bytes_hash(reader: &readback::Reader, world: &World, buffer: &Buffer) -> blake3::Hash {
    let mut hash = blake3::Hasher::new();
    reader.chunks(world, buffer, buffer.size(), |_, bytes| {
        hash.update(bytes);
    });
    hash.finalize()
}

fn compare(app: &App, fades: &[SurfaceFade], stacked: bool) -> blake3::Hash {
    let mut view = ViewPool::new(app, 8);
    let world = app.sub_app(RenderApp).world();
    let device = world.resource::<RenderDevice>();
    assert!(compact::supported(&device.limits()));
    let size = world.get::<ExtractedView>(view.view).unwrap().viewport.zw();
    let pipes = Pipelines::new(app, size, view.side);
    let reader = pipes.reader(world);
    let (reference, expected, overlay) = {
        let (layout, scratch, _grant) = view
            .prepare_storage(app, Attempt::DenseControl, Work::Readback(Scan::Full))
            .unwrap();
        assert_eq!(
            pipes.gather(&Frame {
                world,
                layout: &layout,
                scratch: &scratch,
                fades,
                audit: None,
            }),
            None
        );
        let check_tie = stacked && fades.len() == 2;
        let (winners, overlay) = pipes.inspect(world, &layout, &scratch, Scan::Full, check_tie);
        if stacked {
            overlap::check_stack(&winners, fades.len());
        }
        if fades.iter().any(|f| matches!(f, SurfaceFade::Uniform(0.))) {
            assert!(winners.transparent);
        }
        assert!(winners.occupied(4) > 0);
        (layout, winners, overlay)
    };
    view.format = WinnerFormat::DepthOwner;
    // Dense recovery and both tile sizes must produce identical per-instance
    // winners even where the order of reservations differs across pages.
    for (tile, dense) in [(8, true), (4, false), (8, false)] {
        view.side = tile;
        // Force both sparse tile sizes through the same recovery path.
        view.requested = 1;
        view.retained = None;
        view.history = default();
        let retries = view.retries;
        view.recover(|view, attempt| {
            let attempt = if dense {
                Attempt::DenseControl
            } else {
                attempt
            };
            let (layout, scratch, grant) = view.prepare_storage(app, attempt, Work::DecodeAudit)?;
            assert_eq!(layout.bytes * 2, reference.bytes);
            assert_eq!(scratch.pool.is_none(), dense);
            let output = device.create_buffer(&BufferDescriptor {
                label: Some("7A expanded audit only"),
                size: reference.bytes,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let mut encoder = device.create_command_encoder(&default());
            let frame = Frame {
                world,
                layout: &layout,
                scratch: &scratch,
                fades,
                audit: None,
            };
            frame.compact_audit(&mut encoder, &output);
            world.resource::<RenderQueue>().submit([encoder.finish()]);
            if let Some(pool) = &scratch.pool {
                let count = reader.values::<u32>(world, &pool.slots, 4)[0];
                view.accept(attempt, pool, &scratch.winners, count, &grant)?;
                assert_eq!(count, expected.occupied(tile));
            }
            let actual = stream::Samples::dense(reader, world, &layout, &output, false);
            assert_eq!(expected.digest(&reference), actual.digest(&layout));
            eprintln!("decoded,{tile},{dense},{}", actual.digest(&layout));
            drop(output);
            verify_order(&frame, reader, pipes.output(), overlay);
            Ok(())
        })
        .unwrap();
        assert_eq!(
            view.retries - retries,
            usize::from(!dense && expected.occupied(tile) > 1)
        );
    }
    overlay
}

fn verify_order(frame: &Frame, reader: &readback::Reader, output: &Buffer, expected: blake3::Hash) {
    let world = frame.world;
    let before = bytes_hash(reader, world, &frame.scratch.winners);
    for local in [false, true] {
        let mut encoder = world
            .resource::<RenderDevice>()
            .create_command_encoder(&default());
        let side = frame.scratch.pool.as_ref().map_or(1, |p| p.side);
        let kernels = compact::Kernels::new(world.resource(), side, Scan::Full, local);
        frame.order_compact(&mut encoder, output, &kernels, None);
        world.resource::<RenderQueue>().submit([encoder.finish()]);
        let actual = stream::overlay(reader, world, output, frame.layout.size, None, None);
        assert_eq!(actual, expected, "packed samples, local={local}");
        assert_eq!(
            before,
            bytes_hash(reader, world, &frame.scratch.winners),
            "winner mutation"
        );
        eprintln!(
            "order,local={local},draws={},overlay={actual}",
            frame.layout.words.len()
        );
    }
}
