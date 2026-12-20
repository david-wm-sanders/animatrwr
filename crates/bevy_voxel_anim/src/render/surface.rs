//! Private, per-camera surface storage for one fading compute/direct draw.
//! Freeze the route after preparation so the opaque and private passes agree.
mod composite;
mod ownership;
#[cfg(test)]
mod tests;

use super::{BillboardBuffers, BillboardDraw};
use crate::{SurfaceFade, VoxelSurfaceOpacity};
use bevy::{
    camera::MainPassResolutionOverride,
    core_pipeline::schedule::Core3d,
    ecs::{entity::EntityHashMap, schedule::ScheduleLabel},
    prelude::*,
    render::{
        Extract, ExtractSchedule, GpuResourceAppExt, Render, RenderSystems,
        camera::ExtractedCamera,
        render_resource::{
            DownlevelFlags, Extent3d, TextureDescriptor, TextureDimension, TextureFormat,
            TextureFormatFeatures, TextureUsages, WgpuFeatures,
        },
        renderer::{RenderAdapter, RenderDevice},
        sync_world::{MainEntity, RenderEntity},
        texture::CachedTexture,
        view::{ExtractedView, RenderVisibleEntities, ViewDepthStencilTexture, ViewTarget},
    },
};

const SAMPLES: u32 = 4;
const OWNER: TextureFormat = TextureFormat::R32Uint;
const DEPTH: TextureFormat = TextureFormat::Depth32Float;
const USAGE: TextureUsages = TextureUsages::RENDER_ATTACHMENT.union(TextureUsages::TEXTURE_BINDING);

/// A zero width selects uniform opacity. Zero alpha still needs a surface so
/// that interior voxels cannot show through the winner.
struct SurfaceRequest {
    draw: Entity,
    opacity: f32,
    edge: f32,
    width: f32,
}

impl SurfaceRequest {
    fn new(draw: Entity, fade: SurfaceFade) -> Option<Self> {
        let uniform = |opacity| Self {
            draw,
            opacity,
            edge: 0.,
            width: 0.,
        };
        match fade {
            SurfaceFade::Uniform(opacity) => {
                (0.0..=1.0).contains(&opacity).then(|| uniform(opacity))
            }
            SurfaceFade::Sweep {
                progress,
                bottom,
                top,
                width,
                padding,
            } => {
                let start = bottom - padding;
                let end = top + padding + width;
                let valid = (0.0..=1.0).contains(&progress)
                    && bottom < top
                    && width > 0.
                    && padding >= 0.
                    && start.is_finite()
                    && end.is_finite();
                if !valid {
                    return None;
                }
                // Guarantee exact endpoints even for poses outside the nominated limits.
                if progress <= 0. || progress >= 1. {
                    return Some(uniform(progress));
                }
                let edge = start.lerp(end, progress);
                edge.is_finite().then_some(Self {
                    draw,
                    opacity: 1.,
                    edge,
                    width,
                })
            }
        }
    }
}

/// Both camera keys and draw IDs refer to render entities after extraction.
#[derive(Resource, Default)]
struct Requests(EntityHashMap<SurfaceRequest>);

fn extract(
    cameras: Extract<Query<(RenderEntity, &VoxelSurfaceOpacity), With<Camera3d>>>,
    characters: Extract<Query<&Children, With<crate::components::SkeletonData>>>,
    draws: Extract<Query<RenderEntity, With<BillboardDraw>>>,
    mut requests: ResMut<Requests>,
) {
    requests.0.clear();
    for (camera, effect) in &cameras {
        if let Ok(children) = characters.get(effect.character)
            && let Some(draw) = children.iter().find_map(|child| draws.get(child).ok())
            && let Some(request) = SurfaceRequest::new(draw, effect.fade)
        {
            requests.0.insert(camera, request);
        }
    }
}

fn supported(features: TextureFormatFeatures) -> bool {
    features.allowed_usages.contains(USAGE) && features.flags.sample_count_supported(SAMPLES)
}

/// Logical payload, excluding driver alignment and metadata. Each of the two
/// attachments stores one 32-bit word per sample.
fn payload_bytes(size: UVec2) -> Option<u64> {
    u64::from(size.x)
        .checked_mul(u64::from(size.y))?
        .checked_mul(2 * 4 * u64::from(SAMPLES))
}

fn eligible(size: UVec2, viewport: UVec4, samples: u32, limit: u32) -> bool {
    samples == SAMPLES
        && size.min_element() > 0
        && size.max_element() <= limit
        && viewport.xy() == UVec2::ZERO
        && viewport.zw() == size
        && payload_bytes(size).is_some()
}

struct Attachments {
    owner: CachedTexture,
    depth: CachedTexture,
    bindings: Option<composite::Bindings>,
    ready: Option<ownership::Ready>,
}

impl Attachments {
    fn new(device: &RenderDevice, size: Extent3d) -> Self {
        let allocate = |label, format| {
            let texture = device.create_texture(&TextureDescriptor {
                label: Some(label),
                size,
                mip_level_count: 1,
                sample_count: SAMPLES,
                dimension: TextureDimension::D2,
                format,
                usage: USAGE,
                view_formats: &[],
            });
            CachedTexture {
                default_view: texture.create_view(&default()),
                texture,
            }
        };
        Self {
            owner: allocate("Voxel surface owner", OWNER),
            depth: allocate("Voxel surface depth", DEPTH),
            bindings: None,
            ready: None,
        }
    }
}

#[derive(Resource)]
pub(super) struct Surfaces {
    limit: u32,
    views: EntityHashMap<Attachments>,
}

impl Surfaces {
    pub(super) fn diverts(&self, camera: Entity, draw: Entity) -> bool {
        self.views
            .get(&camera)
            .and_then(|pair| pair.ready.as_ref())
            .is_some_and(|ready| ready.draw == draw)
    }
}

impl FromWorld for Surfaces {
    fn from_world(world: &mut World) -> Self {
        let device = world.resource::<RenderDevice>();
        let adapter = world.resource::<RenderAdapter>();
        // Adapter-specific MSAA modes are usable only if enabled on the device.
        let available = super::skinning::device_limit(world) > 0
            && adapter
                .get_downlevel_capabilities()
                .flags
                .contains(DownlevelFlags::FRAGMENT_STORAGE | DownlevelFlags::MULTISAMPLED_SHADING)
            && [OWNER, DEPTH].into_iter().all(|format| {
                let features = device.features();
                supported(
                    if features.contains(WgpuFeatures::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES) {
                        adapter.get_texture_format_features(format)
                    } else {
                        format.guaranteed_format_features(features)
                    },
                )
            });
        Self {
            limit: if available {
                device.limits().max_texture_dimension_2d
            } else {
                0
            },
            views: default(),
        }
    }
}

type SurfaceView = (
    &'static ExtractedCamera,
    &'static ExtractedView,
    &'static Msaa,
    &'static ViewTarget,
    &'static ViewDepthStencilTexture,
    &'static RenderVisibleEntities,
);

fn prepare(
    device: Res<RenderDevice>,
    mut requests: ResMut<Requests>,
    mut surfaces: ResMut<Surfaces>,
    views: Query<
        SurfaceView,
        (
            Without<MainPassResolutionOverride>,
            Without<crate::BillboardCapture>,
        ),
    >,
    draws: Query<&MainEntity, With<BillboardBuffers>>,
) {
    requests.0.retain(|&camera, request| {
        let Ok((camera_data, view, msaa, target, depth, visible)) = views.get(camera) else {
            return false;
        };
        let (Some(size), Some(colour)) = (
            camera_data.physical_target_size,
            target.sampled_main_texture(),
        ) else {
            return false;
        };
        let Ok(&main) = draws.get(request.draw) else {
            return false;
        };
        let extent = Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        };
        if camera_data.schedule != Core3d.intern()
            || !eligible(size, view.viewport, msaa.samples(), surfaces.limit)
            || depth.texture().format() != DEPTH
            || [colour, depth.texture()]
                .iter()
                .any(|t| t.sample_count() != SAMPLES || t.size() != extent)
            || !visible
                .get::<BillboardDraw>()
                .is_some_and(|class| class.entity_pair_is_visible(request.draw, main))
        {
            return false;
        }
        if !surfaces.views.get(&camera).is_some_and(|pair| {
            pair.owner.texture.size() == extent && pair.depth.texture.size() == extent
        }) {
            surfaces
                .views
                .insert(camera, Attachments::new(&device, extent));
        }
        true
    });
    surfaces
        .views
        .retain(|camera, _| requests.0.contains_key(camera));
}

pub(super) fn register(render: &mut SubApp) {
    // RenderStartup rebuilds both the capability check and the empty allocation
    // map on device replacement, even when the viewport dimensions stay the same.
    render
        .init_resource::<Requests>()
        .init_gpu_resource::<Surfaces>()
        .add_systems(ExtractSchedule, extract)
        .add_systems(Render, prepare.in_set(RenderSystems::PrepareBindGroups));
    ownership::register(render);
}
