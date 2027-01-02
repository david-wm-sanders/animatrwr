//! Read only the trial's saved surfaces. Independently sort and composite
//! each sample over the black camera clear, including a known mesh plane.
mod capacity;
pub(super) mod profile;
use super::*;
use crate::{
    VoxelCameraFade, VoxelCameraFadeRange, VoxelRasterBudget, VoxelRasterCamera,
    VoxelRenderPreferences, VoxelRenderStatus, VoxelStandardCamera,
    components::{AnimationPlayer, AnimationSet, VoxelModelRef},
    render::test_support::{
        camera::{camera_on, render_id, viewport},
        scene::{panel, running_cowboy, spawn_actor},
        screenshot, supervised_device, update_until,
    },
};
use bevy::{camera::Hdr, core_pipeline::tonemapping::DebandDither, render::RenderApp};
use bevy_msaa_oit::{MsaaOit, MsaaOitDiagnostics, MsaaOitParticipant, MsaaOitPlugin};

// Keep the old full-view row copies as an independent addressing reference.
// Full-width rows are contiguous, so their copy can use one command.
#[derive(Debug)]
pub(super) struct CopyRows {
    source: u64,
    offset: u64,
    row_bytes: u64,
    stride: u64,
    rows: u32,
}

impl CopyRows {
    pub(super) fn new(width: u32, first: UVec2, tiles: UVec2, offset: u64) -> Self {
        let stride = u64::from(width.div_ceil(8)) * 2048;
        let row_bytes = u64::from(tiles.x) * 2048;
        let contiguous = row_bytes == stride;
        Self {
            source: u64::from(first.y) * stride + u64::from(first.x) * 2048,
            offset,
            stride,
            row_bytes: if contiguous {
                row_bytes * u64::from(tiles.y)
            } else {
                row_bytes
            },
            rows: if contiguous { 1 } else { tiles.y },
        }
    }
}

impl Pages {
    pub(in crate::render) fn copy_if_requested(
        &self,
        encoder: &mut CommandEncoder,
        index: usize,
        output: &Buffer,
    ) {
        if !self.copy_reference {
            return;
        }
        let s = &self.strips[index].reference;
        let start = self.trace.as_ref().map(|t| t.begin_copy(encoder));
        for row in 0..u64::from(s.rows) {
            encoder.copy_buffer_to_buffer(
                output,
                s.source + row * s.stride,
                &self.hits,
                s.offset + row * s.row_bytes,
                s.row_bytes,
            );
        }
        if let (Some(trace), Some(start)) = (&self.trace, start) {
            trace.end_copy(encoder, start);
        }
    }
}

#[test]
fn compact_page_must_fit_both_tile_dimensions() {
    let actor = Entity::PLACEHOLDER;
    let limit = u32::from(u16::MAX) * 8;
    for (w, h) in [(0, 8), (limit + 1, 8), (8, limit + 1)] {
        let mut plan = Plan::default();
        assert!(matches!(
            plan.push(actor, 0.5, URect::new(0, 0, w, h), w),
            Err(Issue::Binding)
        ));
        assert!(plan.strips.is_empty());
    }
}

#[test]
fn rectangles_preserve_partial_tiles_and_actor_order() {
    let mut plan = Plan::default();
    let mut world = World::new();
    let [a, b] = [(); 2].map(|()| world.spawn_empty().id());
    plan.push(a, 0.25, URect::new(2, 11, 16, 19), 17).unwrap();
    plan.push(b, 0.75, URect::new(0, 2, 17, 8), 17).unwrap();
    assert_eq!(plan.strips[0].page, UVec4::new(0, 1, 2 | (2 << 16), 0));
    assert_eq!(plan.strips[1].page, UVec4::new(0, 0, 3 | (1 << 16), 1024));
    assert_eq!(plan.strips[0].reference.source, 3 * 2048);
    assert_eq!(plan.strips[1].reference.offset, 4 * 2048);
    assert_eq!(plan.rows[1], [0, 2, 17, 8, 4 * 256, 0.75f32.to_bits()]);
    assert_eq!(plan.bytes, 7 * 2048);
    assert_eq!(plan.strips[0].reference.rows, 2);
    assert_eq!(plan.strips[0].reference.row_bytes, 4096);
    assert_eq!(plan.strips[0].reference.stride, 6144);
}

#[test]
fn scissors_cover_the_union_exactly_once() {
    let rects = [
        URect::new(1, 3, 6, 8),
        URect::new(4, 4, 9, 10),
        URect::new(11, 0, 13, 5),
    ];
    let bands = disjoint(&rects, true);
    for band in &bands {
        for (i, r) in rects.iter().enumerate() {
            assert_eq!(
                band.mask & (1 << i) != 0,
                !band.rect.intersect(*r).is_empty()
            );
        }
    }
    for x in 0..15 {
        for y in 0..12 {
            let covers =
                |r: &URect| (r.min.x..r.max.x).contains(&x) && (r.min.y..r.max.y).contains(&y);
            assert_eq!(
                bands.iter().map(|s| s.rect).filter(covers).count(),
                usize::from(rects.iter().any(covers))
            );
        }
    }
}

#[test]
fn region_mask_preserves_global_rank_or_requests_a_complete_scan() {
    let mut actors = [URect::new(2, 0, 4, 2); 33];
    actors[31] = URect::new(10, 0, 11, 2);
    let bands = disjoint(&actors[..32], true);
    assert_eq!(bands[0].mask, (1 << 31) - 1u32);
    assert_eq!(bands[1].mask, 1 << 31);
    for (bounds, standalone) in [
        (&actors[..2], true),
        (&actors[..32], false),
        (&actors[..], true),
    ] {
        assert!(disjoint(bounds, standalone).iter().all(|s| s.mask == 0));
    }
    actors[31] = actors[0];
    assert_eq!(disjoint(&actors[..32], true)[0].mask, 0);
}

const SIDE: usize = 256;
const SIZE: u32 = 256;

fn pages(app: &App, cam: Entity) -> Option<&Pages> {
    app.sub_app(RenderApp)
        .world()
        .get::<Pages>(render_id(app, cam))
}

fn wait(app: &mut App, cam: Entity, count: usize, mixed: bool) {
    app.update();
    update_until(app, |a| {
        let status = a.world().resource::<VoxelRenderStatus>();
        let native = status.raster(cam).map_or_else(
            || {
                status.standard(cam)
                    && status
                        .view(cam)
                        .is_some_and(|r| r.compute as usize == count)
            },
            |r| r.matches_request() && r.partial == count,
        );
        let ready = pages(a, cam).map_or(count <= 1 && !mixed, |p| {
            p.strips.len() == count && p.published.load(Relaxed)
        });
        native
            && ready
            && (!mixed || a.world().resource::<MsaaOitDiagnostics>().rendered(cam) == Some(Ok(())))
    });
}

fn saved_slot(strip: &Strip, slot: usize) -> Option<usize> {
    let strip = &strip.reference;
    let local = (slot * 8).checked_sub(usize::try_from(strip.source).unwrap())?;
    let stride = usize::try_from(strip.stride).unwrap();
    let width = usize::try_from(strip.row_bytes).unwrap();
    let packed = if strip.rows == 1 {
        local
    } else {
        if local % stride >= width {
            return None;
        }
        local / stride * width + local % stride
    };
    (packed < width * strip.rows as usize)
        .then(|| usize::try_from(strip.offset / 8).unwrap() + packed / 8)
}

fn read_hits(app: &App, pages: &Pages) -> Vec<[u32; 2]> {
    let render = app.sub_app(RenderApp).world();
    assert!(
        pages
            .strips
            .iter()
            .map(|s| {
                *render
                    .get::<bevy::render::sync_world::MainEntity>(s.draw)
                    .unwrap()
            })
            .is_sorted()
    );
    let bytes = crate::point_pool::tests::read_range_on(
        render.resource(),
        render.resource(),
        &pages.hits,
        0,
        pages.hits.size(),
    );
    bytemuck::pod_collect_to_vec(&bytes)
}

pub(in crate::render::raster) fn compare(
    app: &mut App,
    cam: Entity,
    count: usize,
    plane: Option<f32>,
) -> Vec<u8> {
    wait(app, cam, count, plane.is_some());
    let image = screenshot(app, cam);
    let pages = pages(app, cam).unwrap();
    let outputs = bevy_msaa_oit::experimental::retained_outputs(app.sub_app(RenderApp).world());
    assert_eq!(outputs.count(), usize::from(plane.is_some()));
    let hits = read_hits(app, pages);
    let clip = app.world().get::<Camera>(cam).unwrap().clip_from_view();
    // The front-facing stack and mixed-layout fixtures use different eye distances.
    let eye_z = app.world().get::<Transform>(cam).unwrap().translation.z;
    let glass = plane.map(|z| clip.project_point3(Vec3::Z * (z - eye_z)).z);
    let mut stack = Vec::new();
    let mut replay = 0;
    let mut between = 0;
    let (mut ties, mut crossings, mut maximum, mut error) = (0, 0, 0, 0);
    for (pixel, actual) in image.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (pixel % SIDE, pixel / SIDE);
        let mut sum = Vec3::ZERO;
        let mut order = 0;
        for lane in 0..4 {
            stack.clear();
            let slot = ((y / 8 * (SIDE / 8) + x / 8) * 64 + y % 8 * 8 + x % 8) * 4 + lane;
            for (rank, strip) in pages.strips.iter().enumerate() {
                let Some(index) = saved_slot(strip, slot) else {
                    continue;
                };
                let [depth, colour] = hits[index];
                if colour == 0 {
                    continue;
                }
                let rgba = Vec4::from_array(colour.to_le_bytes().map(f32::from)) / 255.;
                stack.push((depth, rank, rgba.truncate(), strip.alpha * rgba.w));
            }
            if stack.len() >= 2 {
                let (a, b) = (stack[0].0, stack[1].0);
                if count == 2 && a != b {
                    order |= if a < b { 1 } else { 2 };
                }
            }
            maximum = maximum.max(stack.len());
            ties += usize::from(
                stack
                    .iter()
                    .enumerate()
                    .any(|(i, hit)| stack[..i].iter().any(|prior| prior.0 == hit.0)),
            );
            if let Some(depth) = glass {
                if stack.iter().any(|k| k.0 < depth.to_bits())
                    && stack.iter().any(|k| k.0 > depth.to_bits())
                {
                    between += 1;
                }
                stack.push((depth.to_bits(), count, Vec3::X, 0.5));
            }
            replay += usize::from(stack.len() > 8);
            stack.sort_unstable_by_key(|v| (v.0, v.1));
            sum += stack
                .iter()
                .fold(Vec3::ZERO, |rgb, &(_, _, c, alpha)| rgb.lerp(c, alpha));
        }
        crossings += usize::from(order == 3);
        let rgb = sum * 0.25;
        let expected = Srgba::from(LinearRgba::new(rgb.x, rgb.y, rgb.z, 1.)).to_u8_array();
        let delta = actual
            .iter()
            .zip(expected)
            .map(|(a, b)| a.abs_diff(b))
            .max()
            .unwrap();
        assert!(
            delta <= 2,
            "pixel {pixel} got {actual:?}, expected {expected:?}"
        );
        error = error.max(delta);
    }
    eprintln!(
        "stack={count} pane={plane:?} max={maximum} ties={ties} crossing_pixels={crossings} error={error} replay={replay} between={between} winners={} bytes",
        pages.hits.size()
    );
    assert_eq!(maximum, count);
    assert_eq!(replay > 0, count + usize::from(plane.is_some()) > 8);
    if plane.is_some() && count >= 4 {
        assert!(between > 0);
    }
    if count == 2 && plane.is_none() {
        assert!(crossings > 0);
    }
    if count >= 3 {
        assert!(ties > 0);
    }
    image
}

fn trial(app: &mut App) {
    let high = app
        .world()
        .resource::<VoxelRenderPreferences>()
        .compacts_voxels();
    let cam = camera_on(
        app,
        0,
        viewport(0, 0, SIZE, SIZE),
        Vec3::Z * 100.,
        UVec2::splat(SIZE),
    );
    let mut camera = app.world_mut().entity_mut(cam);
    camera.insert((
        Hdr,
        DebandDither::Disabled,
        MsaaOit::default(),
        VoxelCameraFade,
        VoxelCameraFadeRange::new(0., 200.).unwrap(),
    ));
    if high {
        camera.insert(VoxelStandardCamera);
    } else {
        camera.insert(VoxelRasterCamera);
    }
    let (model, clip) = running_cowboy();
    let base = Transform::from_translation(-model.rest_pose_center);
    let mut blue = model.clone();
    for point in &mut blue.points {
        point.color = LinearRgba::BLUE;
    }
    let a = spawn_actor(app, model, clip.clone(), 0.2);
    let b = spawn_actor(app, blue, clip, 0.1);
    app.world_mut().flush();
    let mut left = base;
    left.translation.x -= 2.;
    let mut right = base;
    right.translation.x += 2.;
    for (root, transform) in [(a, left), (b, right)] {
        app.world_mut()
            .get_mut::<crate::components::PendingVoxelCharacter>(root)
            .unwrap()
            .transform = transform;
    }
    let pair = compare(app, cam, 2, None);
    // Only the tiled mesh route creates Work and retains its output.
    // A cloud-only view must stay on the standalone provider.
    assert_eq!(
        bevy_msaa_oit::experimental::retained_outputs(app.sub_app(RenderApp).world()).count(),
        0
    );
    transitions(app, cam, b, &pair);
    repeated_instances(app, cam, [a, b], [left, right], &pair);
    reverse_order(app, cam, [a, b], [left, right]);
    let id = render_id(app, cam);
    app.world_mut().despawn(cam);
    app.update();
    app.update();
    assert!(app.sub_app(RenderApp).world().get::<Pages>(id).is_none());
}

fn transitions(app: &mut App, cam: Entity, b: Entity, pair: &[u8]) {
    // Reject the entire request before either producer claims a partial
    // draw. Returning to a valid request must restore the same pixels.
    app.world_mut().entity_mut(cam).insert(MsaaOit {
        fragment_pool_bytes: 1,
    });
    update_until(app, |a| {
        let status = a.world().resource::<VoxelRenderStatus>();
        a.world()
            .resource::<MsaaOitDiagnostics>()
            .camera(cam)
            .is_some_and(|r| r.is_err())
            && pages(a, cam).is_none()
            && !status.standard(cam)
            && status.view(cam).is_some_and(|r| r.compute == 2)
    });
    app.world_mut().entity_mut(cam).insert(MsaaOit::default());
    assert!(compare(app, cam, 2, None) == pair);
    let pane = panel(
        app,
        Vec3::Z * 0.37,
        Color::linear_rgba(1., 0., 0., 0.5),
        true,
    );
    // Keep an unmarked pane in Bevy's transparent phase. This corner is
    // outside the actors. Drawing twice would give 75% rather than 50% red.
    let ordinary =
        crate::render::test_support::scene::ready(app, cam, |bytes| bytes[0].abs_diff(188) <= 1);
    assert!(ordinary[0].abs_diff(188) <= 1);
    assert_eq!(
        app.world().resource::<MsaaOitDiagnostics>().rendered(cam),
        None
    );
    app.world_mut().entity_mut(pane).insert(MsaaOitParticipant);
    compare(app, cam, 2, Some(0.37));
    assert_eq!(
        bevy_msaa_oit::experimental::retained_outputs(app.sub_app(RenderApp).world()).count(),
        1
    );
    app.world_mut().entity_mut(b).insert(Visibility::Hidden);
    compare(app, cam, 1, Some(0.37));
    app.world_mut().despawn(pane);
    wait(app, cam, 1, false);
    assert!(pages(app, cam).is_none());
    app.world_mut().entity_mut(b).insert(Visibility::Inherited);
    assert!(compare(app, cam, 2, None) == pair);
}

fn repeated_instances(
    app: &mut App,
    cam: Entity,
    [a, b]: [Entity; 2],
    [left, right]: [Transform; 2],
    pair: &[u8],
) {
    // Coincident copies share one model, pose and depth, but keep individual opacity.
    let handle = app.world().get::<VoxelModelRef>(a).unwrap().0.clone();
    let anim = app.world().get::<AnimationSet>(a).unwrap().0.clone();
    let mut copies = vec![];
    for i in 0..7 {
        let root = crate::spawn_voxel_character_with_playback(
            &mut app.world_mut().commands(),
            handle.clone(),
            anim.clone(),
            left,
            AnimationPlayer {
                clip_name: "running".into(),
                time: 0.2,
                playing: false,
                speed: 1.,
            },
        );
        copies.push(root);
        let count = copies.len() + 2;
        if (6..=8).contains(&count) {
            compare(app, cam, count, None);
            let glass = panel(
                app,
                Vec3::Z * 0.37,
                Color::linear_rgba(1., 0., 0., 0.5),
                true,
            );
            app.world_mut().entity_mut(glass).insert(MsaaOitParticipant);
            compare(app, cam, count, Some(0.37));
            app.world_mut().despawn(glass);
        }
        if i == 0 {
            let baseline = compare(app, cam, 3, None);
            // Make all three depths coincide with a differently coloured
            // surface among them. The tie rank now changes visible colour.
            app.world_mut().entity_mut(b).insert(left);
            app.world_mut().get_mut::<AnimationPlayer>(b).unwrap().time = 0.2;
            compare(app, cam, 3, None);
            app.world_mut().entity_mut(b).insert(right);
            app.world_mut().get_mut::<AnimationPlayer>(b).unwrap().time = 0.1;
            for id in [a, b] {
                app.world_mut()
                    .entity_mut(id)
                    .insert(crate::VoxelSelectionGlow::default());
            }
            wait(app, cam, 3, false);
            let lit =
                crate::render::test_support::scene::ready(app, cam, |image| image != baseline);
            assert!(lit != baseline);
            assert_eq!(pages(app, cam).unwrap().strips.len(), 3);
            for id in [a, b] {
                app.world_mut()
                    .entity_mut(id)
                    .remove::<crate::VoxelSelectionGlow>();
            }
            assert!(compare(app, cam, 3, None) == baseline);
        }
    }
    compare(app, cam, 9, None);
    let glass = panel(
        app,
        Vec3::Z * 0.37,
        Color::linear_rgba(1., 0., 0., 0.5),
        true,
    );
    app.world_mut().entity_mut(glass).insert(MsaaOitParticipant);
    let reference = compare(app, cam, 9, Some(0.37));
    // A valid one-layer pool cannot hold two full panes in one tile.
    let second = panel(app, Vec3::Z, Color::linear_rgba(0., 1., 0., 0.5), true);
    app.world_mut()
        .entity_mut(second)
        .insert(MsaaOitParticipant);
    app.world_mut().entity_mut(cam).insert(MsaaOit {
        fragment_pool_bytes: MsaaOit::MIN_FRAGMENT_POOL_BYTES,
    });
    update_until(app, |a| {
        a.world().resource::<MsaaOitDiagnostics>().rendered(cam)
            == Some(Err(bevy_msaa_oit::MsaaOitError::Overflow))
    });
    assert!(
        screenshot(app, cam)
            .as_chunks::<4>()
            .0
            .iter()
            .all(|c| c[..3] == [0; 3])
    );
    app.world_mut().despawn(second);
    app.world_mut().entity_mut(cam).insert(MsaaOit::default());
    assert!(compare(app, cam, 9, Some(0.37)) == reference);
    app.world_mut().despawn(glass);
    for id in copies {
        app.world_mut().despawn(id);
    }
    assert!(compare(app, cam, 2, None) == pair);
}

fn reverse_order(app: &mut App, cam: Entity, [a, b]: [Entity; 2], [left, right]: [Transform; 2]) {
    let (model, clip) = running_cowboy();
    let mut blue = model.clone();
    for point in &mut blue.points {
        point.color = LinearRgba::BLUE;
    }
    // A different stable rank can change exact ties. Check each ordering
    // against its own CPU sort rather than requiring equal tie colours.
    app.world_mut().despawn(a);
    app.world_mut().despawn(b);
    app.update();
    let b = spawn_actor(app, blue, clip.clone(), 0.1);
    let a = spawn_actor(app, model, clip, 0.2);
    app.world_mut().flush();
    for (root, transform) in [(a, left), (b, right)] {
        app.world_mut()
            .get_mut::<crate::components::PendingVoxelCharacter>(root)
            .unwrap()
            .transform = transform;
    }
    compare(app, cam, 2, None);
}

#[test]
#[ignore = "Supervised High or Ultra per-sample comparison with vanilla assets"]
fn verify_fade_stack() {
    supervised_device(|app, _| configure(app), trial);
}

fn configure(app: &mut App) {
    if std::env::var("RWR_VIEW_PROFILE").unwrap() == "high" {
        app.insert_resource(VoxelRenderPreferences::compacted());
    } else {
        app.insert_resource(VoxelRenderPreferences::new(
            crate::VoxelPath::ComputeDirect,
            default(),
        ));
        app.insert_resource(VoxelRasterBudget(3 << 30));
    }
    app.add_plugins((MsaaOitPlugin, crate::VoxelAnimPlugin));
}
