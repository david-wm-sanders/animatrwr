//! One private attachment pair per camera, reused by its fading draws.
//! Freeze the route after preparation so the opaque and private passes agree.
mod composite;
mod ownership;
#[cfg(test)]
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/render/surface/fixtures.rs"
));

use super::{BillboardBuffers, BillboardDraw};
use crate::{
    CameraCapsule, PrewarmVoxelCameraFade, SurfaceFade, VoxelCameraFade, VoxelSurfaceOpacity,
};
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
    distance: f32,
    hidden: bool,
}

impl SurfaceRequest {
    fn new(draw: Entity, fade: SurfaceFade) -> Option<Self> {
        let uniform = |opacity| Self {
            draw,
            opacity,
            edge: 0.,
            width: 0.,
            distance: 0.,
            hidden: false,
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
                    edge,
                    width,
                    ..uniform(1.)
                })
            }
        }
    }
}

/// Both camera keys and draw IDs refer to render entities after extraction.
#[derive(Resource, Default)]
pub(super) struct Requests {
    cameras: EntityHashMap<Vec<SurfaceRequest>>,
    bounds: EntityHashMap<(Mat4, bevy::camera::primitives::Aabb)>,
    // Pipeline-only cameras stay out of the active fade and OIT requests.
    prewarm: Vec<Entity>,
}
impl Requests {
    // Extraction keeps an empty entry for an enabled camera outside the fade band.
    pub(super) fn requested(&self, camera: Entity) -> bool {
        self.cameras.contains_key(&camera)
    }

    pub(super) fn projected(&self, draw: Entity, view: &ExtractedView) -> URect {
        let size = view.viewport.zw();
        let full = URect::from_corners(UVec2::ZERO, size);
        let Some(&(world, bounds)) = self.bounds.get(&draw) else {
            return full;
        };
        let clip = view
            .clip_from_world
            .unwrap_or_else(|| view.clip_from_view * view.world_from_view.to_matrix().inverse());
        // Reuse the glow projection with conservative padding for Standard ink.
        super::glow::region(size, clip * world, Some(bounds), 0.).unwrap_or(full)
    }
    pub(super) fn factors(&self, camera: Entity) -> impl Iterator<Item = (Entity, f32)> + '_ {
        self.cameras
            .get(&camera)
            .into_iter()
            .flatten()
            .map(|s| (s.draw, s.opacity))
    }
}

type FadeCamera = (
    RenderEntity,
    &'static GlobalTransform,
    Option<&'static VoxelSurfaceOpacity>,
    Has<VoxelCameraFade>,
    Option<&'static crate::VoxelCameraFadeRange>,
);
type FadeFilter = (
    With<Camera3d>,
    Or<(With<VoxelSurfaceOpacity>, With<VoxelCameraFade>)>,
    Without<crate::BillboardCapture>,
);
type PrewarmFilter = (
    With<Camera3d>,
    With<PrewarmVoxelCameraFade>,
    Without<VoxelCameraFade>,
    Without<crate::BillboardCapture>,
);
type CapsuleDraw = (
    RenderEntity,
    &'static CameraCapsule,
    &'static GlobalTransform,
    Option<&'static bevy::camera::primitives::Aabb>,
);

fn extract(
    cameras: Extract<Query<FadeCamera, FadeFilter>>,
    prewarm: Extract<Query<RenderEntity, PrewarmFilter>>,
    characters: Extract<Query<&Children>>,
    draws: Extract<Query<RenderEntity, With<BillboardDraw>>>,
    capsules: Extract<Query<CapsuleDraw, With<BillboardDraw>>>,
    mut requests: ResMut<Requests>,
) {
    requests.cameras.clear();
    requests.bounds.clear();
    requests.prewarm.clear();
    requests.prewarm.extend(prewarm.iter());
    for (camera, eye, effect, enabled, range) in &cameras {
        let mut manual = effect.and_then(|fx| {
            let draw = draws.get(fx.character).ok().or_else(|| {
                characters
                    .get(fx.character)
                    .ok()?
                    .iter()
                    .find_map(|child| draws.get(child).ok())
            })?;
            SurfaceRequest::new(draw, fx.fade)
        });
        let mut pending = Vec::new();
        if enabled {
            for (draw, capsule, world, bounds) in &capsules {
                let distance = capsule.distance(world, eye.translation());
                if !distance.is_finite() {
                    continue;
                }
                let factor = capsule.range(world, range).opacity(distance);
                if factor > 0.
                    && factor < 1.
                    && let Some(bounds) = bounds
                {
                    requests.bounds.insert(draw, (world.to_matrix(), *bounds));
                }
                if let Some(request) = manual.as_mut().filter(|m| m.draw == draw) {
                    request.opacity *= factor;
                    request.distance = distance;
                    request.hidden = factor == 0.;
                } else if factor < 1. {
                    pending.push(SurfaceRequest {
                        draw,
                        opacity: factor,
                        edge: 0.,
                        width: 0.,
                        distance,
                        hidden: factor == 0.,
                    });
                }
            }
        }
        pending.extend(manual);
        if enabled || !pending.is_empty() {
            // Order independent actors far first.
            pending.sort_by(|a, b| b.distance.total_cmp(&a.distance).then(a.draw.cmp(&b.draw)));
            requests.cameras.insert(camera, pending);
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
    bindings: EntityHashMap<composite::Bindings>,
    ready: Vec<ownership::Ready>,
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
            bindings: default(),
            ready: default(),
        }
    }
}

#[derive(Resource)]
pub(super) struct Surfaces {
    limit: u32,
    views: EntityHashMap<Attachments>,
    hidden: EntityHashMap<bevy::ecs::entity::EntityHashSet>,
}

impl Surfaces {
    pub(super) fn standard_fade(
        &self,
        camera: Entity,
        draw: Entity,
    ) -> Option<(usize, Option<f32>)> {
        self.views
            .get(&camera)?
            .ready
            .iter()
            .enumerate()
            .find(|(_, s)| s.draw == draw)
            .map(|(i, s)| (i, s.opacity))
    }
    pub(super) fn routes(&self, camera: Entity) -> (usize, usize) {
        (
            self.hidden.get(&camera).map_or(0, |draws| draws.len()),
            self.views.get(&camera).map_or(0, |pair| pair.ready.len()),
        )
    }

    pub(super) fn diverts(&self, camera: Entity, draw: Entity) -> bool {
        self.hidden
            .get(&camera)
            .is_some_and(|draws| draws.contains(&draw))
            || self
                .views
                .get(&camera)
                .is_some_and(|pair| pair.ready.iter().any(|ready| ready.draw == draw))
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
            hidden: default(),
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
    #[cfg(feature = "static-cloud")] statics: Option<Res<super::static_draw::Bindings>>,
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
    surfaces.hidden.clear();
    requests.cameras.retain(|&camera, pending| {
        #[cfg(feature = "static-cloud")]
        if statics
            .as_ref()
            .is_some_and(|s| s.blocked.contains_key(&camera))
        {
            return false;
        }
        let Ok((camera_data, view, msaa, target, depth, visible)) = views.get(camera) else {
            return false;
        };
        let (Some(size), Some(colour)) = (
            camera_data.physical_target_size,
            target.sampled_main_texture(),
        ) else {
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
        {
            return false;
        }
        let Some(class) = visible.get::<BillboardDraw>() else {
            return false;
        };
        pending.retain(|request| {
            let Ok(&main) = draws.get(request.draw) else {
                return false;
            };
            if !class.entity_pair_is_visible(request.draw, main) {
                return false;
            }
            if request.hidden {
                surfaces
                    .hidden
                    .entry(camera)
                    .or_default()
                    .insert(request.draw);
                return false;
            }
            true
        });
        if pending.is_empty() {
            // Warm the camera pipelines without allocating surface textures.
            surfaces.views.remove(&camera);
            return true;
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
        .retain(|camera, _| requests.cameras.contains_key(camera));
}

pub(super) fn register(render: &mut SubApp) {
    // RenderStartup rebuilds both the capability check and the empty allocation
    // map on device replacement, even when the viewport dimensions stay the same.
    render
        .init_resource::<Requests>()
        .init_gpu_resource::<Surfaces>()
        .add_systems(ExtractSchedule, extract)
        .add_systems(Render, {
            let system = prepare.in_set(RenderSystems::PrepareBindGroups);
            #[cfg(feature = "static-cloud")]
            let system = system.after(super::static_draw::admit);
            system
        });
    ownership::register(render);
}
