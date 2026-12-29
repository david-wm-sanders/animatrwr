//! Four-sample perspective camera with a physical viewport inside a padded target.
mod samples;
use super::target;
use bevy::{
    camera::Viewport, core_pipeline::tonemapping::Tonemapping, prelude::*,
    render::sync_world::RenderEntity,
};

pub(in crate::render) fn viewport(x: u32, y: u32, w: u32, h: u32) -> Viewport {
    Viewport {
        physical_position: UVec2::new(x, y),
        physical_size: UVec2::new(w, h),
        ..default()
    }
}

pub(in crate::render) fn camera_on(
    app: &mut App,
    order: isize,
    rect: Viewport,
    position: Vec3,
    size: UVec2,
) -> Entity {
    let image = target(app, size.x, size.y);
    app.world_mut()
        .spawn((
            Camera3d {
                depth_texture_usages: (wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING)
                    .into(),
                ..default()
            },
            Camera {
                order,
                viewport: Some(rect),
                clear_color: Color::BLACK.into(),
                ..default()
            },
            image,
            Msaa::Sample4,
            Tonemapping::None,
            Transform::from_translation(position).looking_at(Vec3::ZERO, Vec3::Y),
        ))
        .id()
}

pub(in crate::render) fn render_id(app: &App, cam: Entity) -> Entity {
    app.world().get::<RenderEntity>(cam).unwrap().id()
}

pub(in crate::render) struct Shot {
    pub(in crate::render) cam: Entity,
    pub(in crate::render) size: UVec2,
    origin: UVec2,
    stride: usize,
    pub(in crate::render) hdr: bool,
}

impl Shot {
    pub(in crate::render) fn new(app: &mut App) -> Self {
        let width: u32 = std::env::var("RWR_VIEW_WIDTH").unwrap().parse().unwrap();
        assert!(matches!(width, 320 | 1920 | 2560 | 3840));
        let size = UVec2::new(width, width * 9 / 16);
        let offset = std::env::var_os("RWR_VIEW_OFFSET").is_some();
        let origin = if offset {
            UVec2::new(16, 8)
        } else {
            UVec2::ZERO
        };
        // Keep the SDR readback row aligned to 256 bytes.
        let backing = if offset {
            size + UVec2::new(64, 16)
        } else {
            size
        };
        let cam = camera_on(
            app,
            0,
            viewport(origin.x, origin.y, width, size.y),
            Vec3::Z * 100.,
            backing,
        );
        let hdr = std::env::var_os("RWR_VIEW_HDR").is_some();
        if hdr {
            app.world_mut().entity_mut(cam).insert((
                bevy::camera::Hdr,
                bevy::core_pipeline::tonemapping::DebandDither::Disabled,
            ));
        }
        Self {
            cam,
            size,
            origin,
            stride: backing.x as usize,
            hdr,
        }
    }

    pub(in crate::render) fn first(&self) -> usize {
        (self.origin.y as usize * self.stride + self.origin.x as usize) * 4
    }

    pub(in crate::render) fn crop(&self, pixels: &[u8], label: &str) -> Vec<u8> {
        let mut crop = Vec::with_capacity(self.size.element_product() as usize * 4);
        for y in 0..self.size.y as usize {
            let start = self.first() + y * self.stride * 4;
            crop.extend_from_slice(&pixels[start..start + self.size.x as usize * 4]);
        }
        eprintln!(
            "viewport,{},{},{},{label},{}",
            self.size.x,
            self.hdr,
            self.origin.x,
            blake3::hash(&crop)
        );
        crop
    }
}
