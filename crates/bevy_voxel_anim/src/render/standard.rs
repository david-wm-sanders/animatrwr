//! Both producers present the nearest surface once per MSAA sample.
//! Private surfaces blend without writing depth so opaque rear geometry survives.
use bevy::{
    prelude::*,
    render::{
        render_resource::{
            BindGroupLayoutDescriptor, BindGroupLayoutEntries, BlendState, CachedRenderPipelineId,
            ColorTargetState, CompareFunction, DepthStencilState, FragmentState, MultisampleState,
            PipelineCache, RenderPipelineDescriptor, ShaderStages, TextureFormat, VertexState,
            binding_types::{storage_buffer_read_only, uniform_buffer},
        },
        view::ExtractedView,
    },
};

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
    row: &crate::render::Character,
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
