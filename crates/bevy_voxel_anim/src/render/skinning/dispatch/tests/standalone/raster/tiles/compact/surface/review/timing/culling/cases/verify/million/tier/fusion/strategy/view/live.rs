//! One explicitly selected character. Other actors remain ordinary opaque
//! draws in this pilot, so their colour and depth survive a foreground fade.
use super::*;
use crate::{VoxelCameraFade, VoxelSurfaceOpacity, proximity::CameraCapsule};
use bevy::{
    core_pipeline::core_3d::{Transparent3d, TransparentSortingInfo3d},
    ecs::system::lifetimeless::Read,
    render::{
        render_phase::{
            AddRenderCommand, DrawFunctions, PhaseItemExtraIndex, RenderCommand,
            RenderCommandResult, TrackedRenderPass, ViewSortedRenderPhases,
        },
        render_resource::CachedRenderPipelineId,
        sync_world::MainEntity,
    },
};

#[derive(Component, Clone, Copy)]
pub(super) struct Subject {
    pub character: Entity,
    pub bounded: bool,
}

#[derive(Resource, Default)]
pub(super) struct Subjects(pub EntityHashMap<Selection>);
pub(super) struct Selection {
    pub draw: Entity,
    pub bounded: bool,
    pub effect: Vec4,
}

type FadeCameras<'w, 's> = Query<
    'w,
    's,
    (
        &'static RenderEntity,
        &'static Subject,
        &'static GlobalTransform,
        Option<&'static VoxelSurfaceOpacity>,
        Has<VoxelCameraFade>,
    ),
>;

fn extract(
    mut subjects: ResMut<Subjects>,
    cameras: Extract<FadeCameras>,
    roots: Extract<Query<&Children, With<SkeletonData>>>,
    draws: Extract<Query<(&GlobalTransform, &CameraCapsule), With<BillboardDraw>>>,
) {
    subjects.0.clear();
    for (entity, subject, eye, manual, proximity) in &cameras {
        let Ok(children) = roots.get(subject.character) else {
            continue;
        };
        let Some((draw, (world, capsule))) = children
            .iter()
            .find_map(|e| draws.get(e).ok().map(|item| (e, item)))
        else {
            continue;
        };
        let mut effect = manual
            .filter(|fx| fx.character == subject.character)
            .and_then(|fx| crate::render::surface::tests::fade_parameters(fx.fade))
            .unwrap_or(Vec4::X);
        if proximity {
            effect.x *= CameraCapsule::opacity(capsule.distance(world, eye.translation()));
        }
        subjects.0.insert(
            entity.id(),
            Selection {
                draw,
                bounded: subject.bounded,
                effect,
            },
        );
    }
}

// Reserve conservative tiles using the same padded posed bounds as Stage 8.
// Near-plane intersections need the whole viewport. Round outwards so the
// allocation survives small changes in pose and never clips the 4 px shell.
pub(super) fn region(
    host: &Host,
    world: Mat4,
    pose: &crate::poses::Pose,
    camera: &Camera,
) -> URect {
    let world = GlobalTransform::from(world);
    let bounds = crate::bounds::padded(
        host.bounds.posed(pose),
        &world,
        crate::SkinnedUniforms::default()
            .dimensions()
            .unwrap()
            .max_width(),
    );
    let [x, y, right, bottom, _] = depth::query(&Character { world, bounds }, camera);
    if x >= right || y >= bottom {
        return URect::from_corners(UVec2::ZERO, camera.size);
    }
    let pad = UVec2::splat(4);
    let lo = UVec2::new(x, y).saturating_sub(pad) / 32 * 32;
    let hi = ((UVec2::new(right, bottom) + pad + UVec2::splat(31)) / 32 * 32).min(camera.size);
    URect::from_corners(lo, hi)
}

pub(super) struct Item {
    pub draw: (Entity, MainEntity),
    pub centre: Vec3,
    pub region: URect,
    pub rect: UVec4,
}

fn queue(
    mut phases: ResMut<ViewSortedRenderPhases<Transparent3d>>,
    draws: Res<DrawFunctions<Transparent3d>>,
    views: Query<(&ExtractedView, &Frame)>,
) {
    for (view, frame) in &views {
        let Some(item) = &frame.fade else { continue };
        let phase = phases
            .get_mut(&view.retained_view_entity)
            .expect("3D transparent phase");
        phase.add_transient(Transparent3d {
            sorting_info: TransparentSortingInfo3d::Sorted {
                mesh_center: item.centre,
                depth_bias: 0.,
            },
            distance: 0.,
            entity: item.draw,
            draw_function: draws.read().id::<DrawFade>(),
            // The custom command binds the prebuilt pipeline directly.
            pipeline: CachedRenderPipelineId::INVALID,
            batch_range: 0..1,
            extra_index: PhaseItemExtraIndex::None,
            indexed: false,
        });
    }
}

struct DrawFade;
impl RenderCommand<Transparent3d> for DrawFade {
    type Param = ();
    type ViewQuery = Read<Frame>;
    type ItemQuery = ();
    fn render<'w>(
        _: &Transparent3d,
        frame: &'w Frame,
        _: Option<()>,
        (): (),
        pass: &mut TrackedRenderPass<'w>,
    ) -> RenderCommandResult {
        let item = frame.fade.as_ref().unwrap();
        let layer = frame.surface.layer.as_ref().unwrap();
        let [x, y, width, height] = item.rect.to_array();
        let region = item.region;
        pass.set_scissor_rect(
            x + region.min.x,
            y + region.min.y,
            region.width(),
            region.height(),
        );
        pass.set_render_pipeline(&layer.pipeline);
        pass.set_bind_group(0, &layer.group, &[]);
        pass.draw(0..3, 0..1);
        pass.set_scissor_rect(x, y, width, height);
        RenderCommandResult::Success
    }
}

pub(super) fn register(app: &mut App) {
    app.sub_app_mut(RenderApp)
        .init_resource::<Subjects>()
        .add_render_command::<Transparent3d, DrawFade>()
        .add_systems(ExtractSchedule, extract)
        .add_systems(
            Render,
            queue.in_set(RenderSystems::Queue).after(super::prepare),
        );
}
