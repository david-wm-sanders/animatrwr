//! Per-view mesh inputs. The supervised fixture drains each frame before
//! reusing the three bindings. GPU-written list heads and nodes are separate.
use super::*;

#[derive(Default)]
pub(in super::super) struct Uploads {
    pub geometry: Slot,
    pub headers: Slot,
    pub directory: Slot,
}

#[derive(Default)]
pub(in super::super) struct Slot {
    saved: Option<(Buffer, Vec<u8>)>,
    pub(super) allocations: u32,
    pub(super) writes: u32,
    pub(super) skipped: u32,
}

// Header size depends on occupied bins. Geometry can grow or shrink after
// asset edits. Keep bindings exact and release the previous size on change.
pub(in super::super) fn upload(
    world: &World,
    slot: Option<&mut Slot>,
    mut desc: BufferInitDescriptor<'_>,
) -> Buffer {
    let device = world.resource::<RenderDevice>();
    let Some(slot) = slot else {
        return device.create_buffer_with_data(&desc);
    };
    if let Some((buffer, bytes)) = &mut slot.saved
        && bytes.len() == desc.contents.len()
    {
        if bytes == desc.contents {
            slot.skipped += 1;
        } else {
            world
                .resource::<RenderQueue>()
                .write_buffer(buffer, 0, desc.contents);
            bytes.copy_from_slice(desc.contents);
            slot.writes += 1;
        }
        return buffer.clone();
    }
    desc.usage |= BufferUsages::COPY_DST;
    let buffer = device.create_buffer_with_data(&desc);
    slot.saved = Some((buffer.clone(), desc.contents.to_vec()));
    slot.allocations += 1;
    buffer
}
