//! 9.6B.1: the direct billboard item stays queued until its actual GPU
//! ranges are ready. Only this test installs the late replacement system.
mod failures;
mod resolution;
use super::*;
use crate::{
    BillboardBuffers, VoxelDraws, components::VoxelModelRef, render::characters::CharacterTable,
};
use bevy::{ecs::system::RunSystemOnce, mesh::MeshTag, render::storage::ShaderBuffer};
use std::collections::HashMap;

// Geometry metadata is needed to build the trial's bounds and capacity.
// Retain it while *any* draw references that allocation, including frozen
// snapshots without a parent. A recycled page offset is not an identity.
#[derive(Resource, Default)]
struct Metadata {
    models: HashMap<u64, VoxelModelAsset>,
    poses: EntityHashMap<crate::poses::Pose>,
}

fn collect(
    mut data: ResMut<Metadata>,
    models: Extract<Res<Assets<VoxelModelAsset>>>,
    buffers: Extract<Res<Assets<ShaderBuffer>>>,
    roots: Extract<Query<(&VoxelModelRef, &Children)>>,
    draws: Extract<Query<(Entity, &BillboardBuffers, &MeshTag)>>,
) {
    data.poses.clear();
    let mut held = std::collections::HashSet::new();
    for (draw, source, tag) in &draws {
        held.insert(source.points.revision());
        if let Some(pose) = buffers
            .get(&source.poses)
            .and_then(ShaderBuffer::cast_slice::<crate::poses::Pose>)
            .and_then(|rows| rows.get(tag.value as usize))
        {
            data.poses.insert(draw, *pose);
        }
    }
    data.models.retain(|id, _| held.contains(id));
    for (model, children) in &roots {
        for child in children.iter() {
            if let Ok((_, source, _)) = draws.get(child)
                && let Some(asset) = models.get(&model.0)
            {
                data.models
                    .entry(source.points.revision())
                    .or_insert_with(|| asset.clone());
            }
        }
    }
}

#[derive(SystemParam)]
struct Ready<'w, 's> {
    data: Res<'w, Metadata>,
    table: Res<'w, CharacterTable>,
    draws: Query<'w, 's, &'static BillboardBuffers>,
    pages: Res<'w, RenderAssets<GpuShaderBuffer>>,
    uploads: Res<'w, Uploads>,
}

impl Ready<'_, '_> {
    fn source(&self, draw: Entity) -> Option<Resident> {
        let buffers = self.draws.get(draw).ok()?;
        let (_, row, _) = self.table.ready_row(draw)?;
        self.uploads.ready_page(&buffers.points, &self.pages)?;
        let points = &self.pages.get(buffers.points.id())?.buffer;
        let poses = &self.pages.get(&buffers.poses)?.buffer;
        let slot = row.packed_pose_palette_bias & crate::render::POSE_SLOT_MASK;
        if row.point_offset != buffers.points.point_offset()
            || u64::from(slot) >= poses.size() / size_of::<crate::poses::Pose>() as u64
        {
            return None;
        }
        Some(Resident {
            points: points.clone(),
            poses: poses.clone(),
            row: *row,
            revision: buffers.points.revision(),
        })
    }
}

fn prepare_resident(
    mut commands: Commands,
    device: Res<bevy::render::renderer::RenderDevice>,
    host: Option<Res<Host>>,
    inputs: Res<Inputs>,
    ready: Ready,
    mut views: ResMut<Views>,
    cameras: Query<(
        Entity,
        &ExtractedView,
        &ExtractedCamera,
        &Camera3d,
        &Msaa,
        &RenderVisibleEntities,
    )>,
) {
    for (id, view, camera, camera3d, msaa, visible) in &cameras {
        let Some((Route::Resident, projection)) = inputs.cameras.get(&id) else {
            continue;
        };
        let mut select = || -> Result<Route, Route> {
            let rect = view.viewport;
            let key = Key {
                live: false,
                extent: rect.zw(),
                audit: false,
                single: false,
                rect,
                format: view.target_format,
            };
            eligible(device.features(), camera, camera3d, *msaa, key, true)?;
            let host = host
                .as_deref()
                .ok_or(Route::Billboards("host unavailable"))?;
            if host.pipes.renderer.gpu.0.wgpu_device() != device.wgpu_device() {
                return Err(Route::Billboards("device changed"));
            }
            let (draw, main) = subject(visible, None, false)?;
            let source = ready
                .source(draw)
                .ok_or(Route::Billboards("input pending"))?;
            let pose = ready
                .data
                .poses
                .get(&main.id())
                .ok_or(Route::Billboards("missing pose"))?;
            let review = Review::Offscreen {
                view: view.world_from_view.compute_transform(),
                projection: projection.clone(),
                region: URect::from_corners(UVec2::ZERO, rect.zw()),
            };
            let world = Mat4::from_cols(
                source.row.world_from_local[0],
                source.row.world_from_local[1],
                source.row.world_from_local[2],
                Vec4::W,
            )
            .transpose();
            let model = ready
                .data
                .models
                .get(&source.revision)
                .ok_or(Route::Billboards("missing geometry"))?;
            let target = camera.physical_target_size.unwrap();
            let reservation = admission::Reservation::estimate(
                key,
                target,
                model.points.len(),
                Some(&source),
                &device.limits(),
            )?;
            let reuse = views.states.get(&id).is_some_and(|s| {
                s.key == key
                    && s.reservation.is_some_and(|r| r.size == target)
                    && s.tier.resident.as_ref().is_some_and(|old| {
                        old.revision == source.revision
                            && old.points.id() == source.points.id()
                            && old.poses.id() == source.poses.id()
                    })
            });
            views.admit(id, reservation, reuse)?;
            if !reuse {
                let mut tier = State::model_tier(key, review, model.clone(), host.clip.clone());
                tier.case.fixture.jobs[0][0] = source.row.point_offset;
                tier.resident = Some(source);
                let mut state = State::from_tier(host, key, tier);
                state.reservation = Some(reservation);
                views.states.insert(id, state);
                return Err(Route::Billboards("warming view"));
            }
            let state = views.states.get_mut(&id).unwrap();
            state.tier.review = review;
            state.tier.resident = Some(source);
            let cmd = state.record(&host.pipes, world, pose);
            commands.entity(id).insert((
                TrialSurface {
                    entity: draw,
                    control: None,
                },
                Frame {
                    commands: std::sync::Mutex::new(Some(cmd)),
                    surface: state.surface.clone(),
                    control: false,
                    fade: None,
                },
            ));
            Ok(Route::Resident)
        };
        let route = select().unwrap_or_else(|fallback| fallback);
        if views.routes.insert(id, route) != Some(route) {
            eprintln!("resident,{id:?},{route:?}");
        }
    }
}

fn resident(app: &mut App, cam: Entity) -> Vec<u8> {
    update_until(app, |app| route(app, cam) == Route::Resident);
    let image = read(app, cam, Route::Resident, false);
    let state = &app.sub_app(RenderApp).world().resource::<Views>().states[&render_id(app, cam)];
    let src = state.tier.resident.as_ref().unwrap();
    assert_eq!(state.runner.scratch.points.id(), src.points.id());
    assert_eq!(state.runner.bones.id(), src.poses.id());
    eprintln!(
        "resident_image,{},{},{},{}",
        src.row.point_offset,
        src.row.packed_pose_palette_bias & crate::render::POSE_SLOT_MASK,
        state.tier.case.model.points.len(),
        blake3::hash(&image)
    );
    image
}

fn child(app: &App, root: Entity) -> Entity {
    app.world()
        .get::<Children>(root)
        .unwrap()
        .iter()
        .find(|id| app.world().get::<BillboardDraw>(*id).is_some())
        .unwrap()
}

fn exercise_resident(app: &mut App) {
    app.insert_resource(ClearColor(Color::BLACK));
    let first = actor(app, 0.);
    let cam = camera(app, 0, viewport(16, 8, 320, 180), Vec3::Z * 100.);
    let off = Route::Billboards("disabled");
    app.world_mut().entity_mut(cam).insert(off);
    update_until(app, |app| {
        app.world()
            .resource::<VoxelRenderStatus>()
            .view(cam)
            .is_some_and(|r| r.submitted() == 1)
    });
    let hardware = read(app, cam, off, false);
    app.world_mut().entity_mut(cam).insert(Route::After);
    app.update();
    assert_eq!(route(app, cam), Route::Billboards("warming view"));
    let baseline = read(app, cam, Route::After, false);
    app.world_mut().entity_mut(cam).insert(Route::Resident);
    app.update();
    assert_eq!(route(app, cam), Route::Billboards("warming view"));
    // Extraction publishes the preceding render schedule. Check the warm-up
    // submission on the first resident frame and the replacement after that.
    app.update();
    assert_eq!(route(app, cam), Route::Resident);
    assert_eq!(
        app.world()
            .resource::<VoxelRenderStatus>()
            .view(cam)
            .unwrap()
            .submitted(),
        1
    );
    assert!(resident(app, cam) == baseline);
    assert!(baseline != hardware);

    // Retain the original range and pose slot while selecting another body.
    let original = child(app, first);
    app.world_mut()
        .entity_mut(original)
        .insert(RenderLayers::layer(1));
    let root = PathBuf::from(std::env::var_os("RWR_DIR").unwrap());
    let xml = std::fs::read_to_string(root.join("media/packages/vanilla/models/costume_panda.xml"))
        .unwrap();
    let second = actor_with(app, bevy_rwr_assets::parse_voxel_model(&xml).unwrap(), 0.2);
    update_until(app, |app| app.world().get::<SkeletonData>(second).is_some());
    let other = resident(app, cam);
    assert!(other != baseline);
    let draw = child(app, second);
    assert!(
        app.world()
            .get::<BillboardBuffers>(draw)
            .unwrap()
            .points
            .point_offset()
            > 0
    );
    assert!(app.world().get::<MeshTag>(draw).unwrap().value > 0);
    let snap = app
        .world_mut()
        .run_system_once(move |draws: VoxelDraws, roots: Query<&Children>| {
            draws.snapshot(roots.get(second).unwrap()).unwrap()
        })
        .unwrap();
    let frozen = snap.spawn_frozen(&mut app.world_mut().commands(), RenderLayers::layer(2));
    app.world_mut()
        .get_mut::<crate::components::AnimationPlayer>(second)
        .unwrap()
        .time = 0.05;
    let moved = resident(app, cam);
    assert!(moved != other);
    app.world_mut()
        .entity_mut(draw)
        .insert(crate::BoneColorOverride(true));
    let palette = resident(app, cam);
    assert!(palette != moved);
    // Capture raw bytes only when investigating cross-backend differences.
    if let Some(path) = std::env::var_os("RWR_RESIDENT_PALETTE") {
        use std::io::Write;
        std::fs::File::create_new(path)
            .unwrap()
            .write_all(&palette)
            .unwrap();
    }
    app.world_mut()
        .entity_mut(draw)
        .remove::<crate::BoneColorOverride>();
    assert!(resident(app, cam) == moved);
    app.world_mut()
        .entity_mut(cam)
        .insert(RenderLayers::layer(2));
    assert!(resident(app, cam) == other);
    app.world_mut().despawn(second);
    assert!(resident(app, cam) == other);
    app.world_mut().despawn(frozen);
    app.world_mut()
        .entity_mut(cam)
        .insert(RenderLayers::layer(1));
    assert!(resident(app, cam) == baseline);
    app.world_mut().entity_mut(cam).insert(off);
    app.update();
    assert!(read(app, cam, off, false) == hardware);
    app.world_mut().entity_mut(cam).insert(Route::Resident);
    assert!(resident(app, cam) == baseline);
}

#[test]
#[ignore = "Requires supervised Vulkan or DX12 and the vanilla cowboy and panda"]
fn verify_bevy_resident() {
    resident_case(exercise_resident);
}

fn resident_case(run: fn(&mut App)) {
    supervised_device(
        |app, gpu| {
            // The ordinary direct renderer must work without creating any
            // optional raster pipelines on a feature-limited device.
            if check_features(gpu.0.features()).is_ok() {
                install_host(app, gpu);
            } else {
                install_inputs(app);
            }
            app.sub_app_mut(RenderApp)
                .init_resource::<Metadata>()
                .add_systems(ExtractSchedule, collect)
                .add_systems(
                    Render,
                    prepare_resident
                        .in_set(RenderSystems::PrepareBindGroups)
                        .after(characters::prepare),
                );
        },
        run,
    );
}
