//! Two independent rectangles in one hardware owner/depth pass. Plan the
//! layout from animated bounds alone, before inspecting any raster samples.
use super::{Frame, Pair};
use crate::{
    bounds::BoneBounds,
    components::SkeletonData,
    render::surface::{Attachments, Surfaces},
};
use bevy::{
    pbr::MeshViewBindGroup,
    prelude::*,
    render::{
        RenderApp, render_phase::TrackedRenderPass, render_resource::*, renderer::RenderDevice,
        view::ExtractedView,
    },
};

#[derive(Clone, Copy, Debug)]
pub(super) struct Region {
    pub screen: URect,
    pub origin: UVec2,
}

impl Region {
    pub fn words(self) -> [u32; 8] {
        let URect { min, max } = self.screen;
        [
            min.x,
            min.y,
            max.x,
            max.y,
            self.origin.x,
            self.origin.y,
            0,
            0,
        ]
    }
}

// Both possible arrangements are cheap to evaluate for this two-instance
// experiment. Reject an overfull page as a unit and keep the dense pair.
fn pack(rects: [URect; 2], limit: u32) -> Option<(UVec2, [Region; 2])> {
    let [a, b] = rects.map(|r| r.size());
    if a.min_element() == 0 || b.min_element() == 0 {
        return None;
    }
    [UVec2::new(a.x, 0), UVec2::new(0, a.y)]
        .into_iter()
        .filter_map(|offset| {
            let size = a.max(offset.checked_add(b)?);
            (size.max_element() <= limit).then_some((size, offset))
        })
        .min_by_key(|(size, _)| u64::from(size.x) * u64::from(size.y))
        .map(|(size, offset)| {
            (
                size,
                [
                    Region {
                        screen: rects[0],
                        origin: UVec2::ZERO,
                    },
                    Region {
                        screen: rects[1],
                        origin: offset,
                    },
                ],
            )
        })
}

#[test]
fn layout_checks_both_axes_and_refuses_partial_overflow() {
    let wide = URect::new(4, 3, 15, 8);
    let tall = URect::new(0, 0, 5, 11);
    assert_eq!(pack([wide; 2], 11).unwrap().0, UVec2::new(11, 10));
    assert_eq!(pack([tall; 2], 11).unwrap().0, UVec2::new(10, 11));
    assert!(pack([wide, tall], 15).is_none());
    assert!(pack([URect::default(), tall], 16).is_none());
    assert!(pack([URect::new(0, 0, u32::MAX, u32::MAX); 2], u32::MAX).is_none());
}

// The atlas uses the same clip matrix and camera basis as the dense draw.
pub(super) struct CameraData {
    clip: Mat4,
    basis: Mat4,
}

impl CameraData {
    pub fn new(view: &ExtractedView) -> Self {
        let basis = view.world_from_view.to_matrix();
        let clip = view
            .clip_from_world
            .unwrap_or_else(|| view.clip_from_view * basis.inverse());
        Self { clip, basis }
    }

    pub fn bounds(&self, world: &World, actor: Entity, size: UVec2) -> URect {
        let draw = world.get::<Children>(actor).unwrap()[0];
        let half = world
            .get::<crate::SkinnedUniforms>(draw)
            .unwrap()
            .dimensions()
            .unwrap()
            .max_width()
            * 0.5;
        let skeleton = world.get::<SkeletonData>(actor).unwrap();
        let corners = world
            .get::<BoneBounds>(actor)
            .unwrap()
            .world_corners(
                &skeleton.skin_matrices,
                world.get::<GlobalTransform>(draw).unwrap(),
            )
            .unwrap();
        let extent = size.as_vec2();
        let mut lo = extent;
        let mut hi = Vec2::ZERO;
        for corner in corners {
            // The outline bias moves depth only. Expand in the camera plane.
            for x in [-half, half] {
                for y in [-half, half] {
                    let p = self.clip
                        * (corner.extend(1.) + self.basis.x_axis * x + self.basis.y_axis * y);
                    // Near-plane intersections need conservative coverage.
                    if !p.is_finite() || p.w <= 0. || p.z >= p.w {
                        return URect::from_corners(UVec2::ZERO, size);
                    }
                    let screen = (p.xy() / p.w * Vec2::new(0.5, -0.5) + Vec2::splat(0.5)) * extent;
                    lo = lo.min(screen);
                    hi = hi.max(screen);
                }
            }
        }
        // Guard against projection roundoff while retaining an integer grid.
        URect::from_corners(
            (lo.floor() - 1.).clamp(Vec2::ZERO, extent).as_uvec2(),
            (hi.ceil() + 1.).clamp(Vec2::ZERO, extent).as_uvec2(),
        )
    }
}

pub(super) struct Atlas {
    pub regions: [Region; 2],
    pub pair: Attachments,
}

impl Atlas {
    pub fn report(&self, frame: &Frame) {
        let packed = self.pair.owner.texture.size();
        let area: u32 = self
            .regions
            .iter()
            .map(|r| r.screen.size().element_product())
            .sum();
        let mut occupied = 0;
        let mut overlap = 0;
        for (a, b) in frame.layers[0]
            .iter()
            .flatten()
            .zip(frame.layers[1].iter().flatten())
        {
            occupied += u32::from(a.owner != 0) + u32::from(b.owner != 0);
            overlap += u32::from(a.owner != 0 && b.owner != 0);
        }
        eprintln!(
            "{}x{} atlas, {area} rectangle pixels, {occupied} occupied samples, {overlap} overlaps",
            packed.width, packed.height
        );
    }

    pub fn draw(
        pair: &Pair,
        views: [Entity; 2],
        encoder: &mut CommandEncoder,
        limit: u32,
    ) -> Option<Self> {
        let world = pair.app.sub_app(RenderApp).world();
        let device = world.resource::<RenderDevice>();
        let view = world.get::<ExtractedView>(views[0]).unwrap();
        let camera = CameraData::new(view);
        let size = view.viewport.zw();
        let rects = pair
            .actors
            .map(|actor| camera.bounds(pair.app.world(), actor, size));
        let (extent, regions) = pack(rects, limit.min(device.limits().max_texture_dimension_2d))?;
        let atlas = Attachments::new(
            device,
            Extent3d {
                width: extent.x,
                height: extent.y,
                depth_or_array_layers: 1,
            },
        );
        draw_page(
            device,
            encoder,
            &atlas,
            size,
            true,
            None,
            regions.into_iter().zip(views).map(|(region, id)| {
                let ready = world.resource::<Surfaces>().views[&id]
                    .ready
                    .as_ref()
                    .unwrap();
                (
                    region,
                    &ready.raster,
                    world.get::<MeshViewBindGroup>(id).unwrap(),
                )
            }),
        );
        Some(Self {
            regions,
            pair: atlas,
        })
    }
}

pub(super) fn draw_page<'a>(
    device: &RenderDevice,
    encoder: &mut CommandEncoder,
    atlas: &Attachments,
    size: UVec2,
    clear: bool,
    compact: Option<&'a crate::render::indirect::hybrid::Ready>,
    draws: impl Iterator<
        Item = (
            Region,
            &'a crate::render::surface::ownership::Raster,
            &'a MeshViewBindGroup,
        ),
    >,
) {
    let pass = encoder.begin_render_pass(&RenderPassDescriptor {
        label: Some("scissored surface draws"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: &atlas.owner.default_view,
            resolve_target: None,
            depth_slice: None,
            ops: Operations {
                load: if clear {
                    LoadOp::Clear(default())
                } else {
                    LoadOp::Load
                },
                store: StoreOp::Store,
            },
        })],
        depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
            view: &atlas.depth.default_view,
            stencil_ops: None,
            depth_ops: Some(Operations {
                load: if clear {
                    LoadOp::Clear(0.)
                } else {
                    LoadOp::Load
                },
                store: StoreOp::Store,
            }),
        }),
        ..default()
    });
    let mut pass = TrackedRenderPass::new(device, pass);
    for (i, (region, raster, group)) in draws.enumerate() {
        // Translate the viewport by whole pixels, even when the source
        // begins outside the atlas. Keep the original projection and
        // clip coordinates, then restrict writes to the allocation.
        let shift = region.origin.as_vec2() - region.screen.min.as_vec2();
        let rect = region.screen.size();
        pass.set_viewport(shift.x, shift.y, size.as_vec2().x, size.as_vec2().y, 0., 1.);
        pass.set_scissor_rect(region.origin.x, region.origin.y, rect.x, rect.y);
        if let Some(commands) = compact {
            raster.draw_compact(&mut pass, group, commands, i);
        } else {
            raster.draw_into(&mut pass, group);
        }
    }
}
