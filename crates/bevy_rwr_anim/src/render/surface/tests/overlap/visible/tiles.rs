//! Upload the same tile directory exercised by the CPU checks.
use super::Layout;
pub(super) use super::visibility::tiles::{Directory, Scan};
use bevy::render::{render_resource::*, renderer::RenderDevice};

impl Scan {
    pub(super) fn directory(self, device: &RenderDevice, layout: &Layout) -> Option<Directory> {
        self.for_limits(&device.limits(), layout)
    }
}

pub(super) struct Uploaded {
    pub buffer: Buffer,
    pub listed: Option<u32>,
}

impl Directory {
    pub(super) fn upload(&self, device: &RenderDevice) -> Uploaded {
        let buffer = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("surface tile candidates"),
            contents: bytemuck::cast_slice(self.words()),
            usage: BufferUsages::STORAGE,
        });
        Uploaded {
            buffer,
            listed: self.listed(),
        }
    }
}
