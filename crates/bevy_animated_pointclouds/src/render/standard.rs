//! Both producers present the nearest surface once per MSAA sample.
//! Private surfaces blend without writing depth so opaque rear geometry survives.
use bevy::{
    prelude::*,
    render::{
        render_resource::{
            BindGroupLayoutDescriptor, BindGroupLayoutEntries, BlendState, CachedRenderPipelineId,
            ColorTargetState, CompareFunction, DepthStencilState, FragmentState, MultisampleState,
            PipelineCache, RenderPassColorAttachment, RenderPipelineDescriptor, ShaderStages,
            TextureFormat, VertexState,
            binding_types::{storage_buffer_read_only, uniform_buffer},
        },
        view::{ExtractedView, ViewTarget},
    },
};

/// Private ink may be read by both glow owners before the next surface
/// overwrites the shared output. Keep all coordinates local to the view.
pub(super) fn private_contours(
    view: &ExtractedView,
    draw: Entity,
    fades: &super::surface::Requests,
    glow: Option<&super::glow::Pass>,
) -> URect {
    let rect = fades.projected(draw, view);
    let rect = glow.map_or(rect, |g| g.ink_region(draw, rect, view.viewport.xy()));
    aligned(rect, view.viewport.zw())
}

// Outward rounding covers every 8 px tile in the OIT pages.
// Clip only the final group to the viewport for hardware presentation.
fn aligned(rect: URect, size: UVec2) -> URect {
    URect {
        min: rect.min / 16 * 16,
        max: rect.max.map(|n| n.div_ceil(16) * 16).min(size),
    }
}

pub(super) fn contour_params(rect: URect, size: UVec2) -> UVec4 {
    UVec4::new(rect.min.x / 16, rect.min.y / 16, size.x, size.y)
}

/// Keep a block's four MSAA samples adjacent along X for dense Standard
/// windows. The shader recognises the original planar layout by its four
/// Z slices when the wider dispatch would exceed the device limit.
pub(super) fn contour_groups(pixels: UVec2, limit: u32) -> UVec3 {
    let blocks = pixels.map(|n| n.div_ceil(16));
    if blocks.x * 4 <= limit {
        UVec3::new(blocks.x * 4, blocks.y, 1)
    } else {
        blocks.extend(4)
    }
}

#[test]
fn contour_dispatch_uses_the_window_width_and_respects_the_device_limit() {
    let groups = |width| contour_groups(UVec2::new(width, 17), 12);
    assert_eq!(groups(1), UVec3::new(4, 2, 1));
    assert_eq!(groups(47), UVec3::new(12, 2, 1));
    assert_eq!(groups(48), UVec3::new(12, 2, 1));
    assert_eq!(groups(49), UVec3::new(4, 2, 4));
}

#[test]
fn private_windows_cover_complete_tiles_up_to_the_view_edge() {
    let size = UVec2::new(333, 195);
    for (input, expected) in [
        (URect::new(31, 17, 65, 48), URect::new(16, 16, 80, 48)),
        (
            URect::new(322, 177, 331, 194),
            URect::new(320, 176, 333, 195),
        ),
        (URect::new(0, 0, 333, 195), URect::new(0, 0, 333, 195)),
    ] {
        assert_eq!(aligned(input, size), expected);
    }
}

/// Standard, glow and the single private fade share this view's stored MSAA
/// samples. Only the last prepared writer needs to resolve them for Bevy.
pub(super) struct ViewColour<'a> {
    target: &'a ViewTarget,
    last: ColourPass,
}

#[derive(Debug, PartialEq, Eq)]
enum ColourPass {
    Opaque,
    Glow,
    Private,
}

impl ColourPass {
    fn last(glow_ready: bool, has_private: bool) -> Self {
        if has_private {
            Self::Private
        } else if glow_ready {
            Self::Glow
        } else {
            Self::Opaque
        }
    }
}

impl<'a> ViewColour<'a> {
    pub fn new(
        target: &'a ViewTarget,
        glow: Option<&super::glow::Pass>,
        has_private: bool,
    ) -> Self {
        Self {
            target,
            last: ColourPass::last(glow.is_some(), has_private),
        }
    }

    pub fn surface(&self, private: bool) -> RenderPassColorAttachment<'a> {
        self.attachment(if private {
            ColourPass::Private
        } else {
            ColourPass::Opaque
        })
    }

    pub fn glow(&self) -> RenderPassColorAttachment<'a> {
        self.attachment(ColourPass::Glow)
    }

    fn attachment(&self, pass: ColourPass) -> RenderPassColorAttachment<'a> {
        // Request each attachment only when recording its pass. Bevy tracks
        // first use to choose between clearing and loading the colour.
        let mut colour = self.target.get_color_attachment();
        if pass != self.last {
            colour.resolve_target = None;
        }
        colour
    }
}

#[test]
fn only_prepared_writers_can_take_over_the_standard_resolve() {
    assert_eq!(ColourPass::last(false, false), ColourPass::Opaque);
    assert_eq!(ColourPass::last(true, false), ColourPass::Glow);
    for glow_ready in [false, true] {
        assert_eq!(ColourPass::last(glow_ready, true), ColourPass::Private);
    }
}

pub(super) fn present(
    cache: &PipelineCache,
    shader: &Handle<Shader>,
    fade: bool,
) -> CachedRenderPipelineId {
    let mut entries = BindGroupLayoutEntries::with_indices(
        ShaderStages::FRAGMENT,
        (
            (0, uniform_buffer::<UVec4>(false)),
            (3, storage_buffer_read_only::<UVec2>(false)),
        ),
    )
    .to_vec();
    if fade {
        entries.extend_from_slice(&BindGroupLayoutEntries::with_indices(
            ShaderStages::FRAGMENT,
            ((4, uniform_buffer::<f32>(false)),),
        ));
    }
    cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("Present Standard".into()),
        layout: vec![BindGroupLayoutDescriptor::new("Present Standard", &entries)],
        vertex: VertexState {
            shader: shader.clone(),
            entry_point: Some("triangle".into()),
            ..default()
        },
        fragment: Some(FragmentState {
            shader: shader.clone(),
            entry_point: Some("surface".into()),
            shader_defs: if fade { vec!["FADE".into()] } else { vec![] },
            targets: vec![Some(ColorTargetState {
                format: TextureFormat::Rgba16Float,
                blend: fade.then_some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: default(),
            })],
            ..default()
        }),
        depth_stencil: Some(DepthStencilState {
            format: TextureFormat::Depth32Float,
            depth_write_enabled: Some(!fade),
            depth_compare: Some(CompareFunction::GreaterEqual),
            stencil: default(),
            bias: default(),
        }),
        multisample: MultisampleState {
            count: 4,
            ..default()
        },
        ..default()
    })
}

/// Exterior width in screen pixels. The contour shader halves it for creases
/// and searches at most four pixels out from the silhouette.
#[cfg(test)]
pub(super) fn outline_width(projected_point_width: f32) -> f32 {
    crate::VoxelOutlineSettings::default().width(projected_point_width)
}

// Fade only the contrast of depth creases. Projected size still distinguishes
// distant characters after the exterior has reached its one-pixel floor.
fn crease_strength(projected: f32) -> f32 {
    let t = ((projected - 1.) / 3.).clamp(0., 1.);
    0.4 + 0.6 * t * t * (3. - 2. * t)
}

pub(super) fn style(
    view: &ExtractedView,
    row: &crate::render::GpuCloudInstance,
    outlines: crate::VoxelOutlineSettings,
) -> [u32; 5] {
    let camera = &view.world_from_view;
    let centre = Vec3::from_array(row.world_from_local.map(|r| r.w));
    let depth = (centre - camera.translation()).dot(*camera.forward());
    let near = view.clip_from_view.w_axis.z;
    let focal = f32::from(u16::try_from(view.viewport.w).unwrap_or(u16::MAX))
        * 0.5
        * view.clip_from_view.y_axis.y;
    let point = half::f16::from_bits((row.packed_widths & 0xffff) as u16).to_f32() * 0.1;
    let projected = point * focal / depth.max(near);
    [
        outlines.width(projected).to_bits(),
        near.to_bits(),
        row.packed_outline_color,
        crease_strength(projected).to_bits(),
        0,
    ]
}

#[test]
fn distant_creases_soften_while_the_silhouette_stays_one_pixel() {
    for (projected, expected) in [(0.5, 0.4), (1., 0.4), (2.5, 0.7), (4., 1.)] {
        assert!((crease_strength(projected) - expected).abs() < f32::EPSILON);
        assert!((outline_width(projected) - 1.).abs() < f32::EPSILON);
    }
    assert!((crease_strength(16.) - 1.).abs() < f32::EPSILON);
}

#[test]
fn standard_outline_scales_between_one_and_four_pixels() {
    for (projected, expected) in [
        (0.5, 1.),
        (4., 1.),
        (5., 1.25),
        (8., 2.),
        (16., 4.),
        (32., 4.),
    ] {
        assert!((outline_width(projected) - expected).abs() < f32::EPSILON);
    }
}
