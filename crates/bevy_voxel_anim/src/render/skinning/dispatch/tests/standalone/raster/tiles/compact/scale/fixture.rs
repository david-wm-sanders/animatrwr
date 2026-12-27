//! Materialise the one-million-point descriptors. Each job uses the staged
//! skinning layout [source, centre, count, pose]. Independent clocks can share source
//! data. Synchronised playback also shares the evaluated pose.
use super::*;
use crate::{PoseSampler, bounds::BoneBounds, components::SkeletonData, point_buffer::VoxelPoint8};
use bevy_rwr_assets::{AnimationClip, VoxelModelAsset, VoxelPosition};

pub(crate) struct Fixture {
    pub(crate) points: Vec<VoxelPoint>,
    pub(crate) packed: Box<[VoxelPoint8]>,
    pub(crate) jobs: Vec<[u32; 4]>,
    pub(crate) bounds: Vec<BoneBounds>,
    origins: Vec<Vec3>,
    poses: u32,
    synthetic: bool,
}

// Each dense patch contains the same 10 x 10 cells as the small-actor
// layout. Leave four unoccupied coordinates between cells in both layouts.
// This keeps the same set of XY centres before deformation.
const GAP: u32 = 4;

fn spacing(extent: UVec3) -> UVec2 {
    let cells = extent.truncate() / Shape::Many.extent().truncate();
    extent.truncate() + cells * GAP
}

fn patch(points: &mut Vec<VoxelPoint>, extent: UVec3, id: u32) {
    // A bit pattern across the columns shifts whole depth stacks by
    // one lattice unit. Different sources have different occupancy,
    // even with colour stripped. Leave the projected XY grid intact.
    let cell = Shape::Many.extent().truncate();
    let half = (spacing(extent) - UVec2::splat(GAP)).extend(extent.z) / 2;
    for y in 0..extent.y {
        let bone_index = y * u32::try_from(MAX_BONES).unwrap() / extent.y;
        for x in 0..extent.x {
            let shift = (id >> ((y * extent.x + x) % 16)) & 1;
            let rgb = UVec3::new(x * 11 + id, y * 7 + id, 80 + bone_index * 9) % 256;
            let rgb = rgb.as_vec3() / 255.;
            let color = LinearRgba::new(rgb.x, rgb.y, rgb.z, 1.);
            let xy = UVec2::new(x, y);
            let column = xy + (xy / cell) * GAP;
            for z in 0..extent.z {
                let pos = column.extend(z + shift).as_ivec3() - half.as_ivec3();
                points.push(VoxelPoint {
                    position: VoxelPosition::new(pos.x, pos.y, pos.z).unwrap(),
                    color,
                    bone_index,
                });
            }
        }
    }
}

impl Fixture {
    pub(crate) fn million(shape: Shape, geometry: Geometry) -> Self {
        Self::scaled(PAGE_POINTS, shape, geometry)
    }

    pub(crate) fn scaled(points: u32, shape: Shape, geometry: Geometry) -> Self {
        let w = Workload::new(points, shape, geometry).unwrap();
        let last = w.actor(w.actors - 1).unwrap();
        let extent = shape.extent();
        let mut points = Vec::with_capacity(last.source.end as usize);
        let mut jobs = Vec::new();
        let mut bounds = Vec::new();
        let mut origins = Vec::new();
        let centre = UVec2::new(w.columns - 1, w.rows - 1).as_vec2() * 0.5;
        for slot in 0..w.actors {
            let actor = w.actor(slot).unwrap();
            if actor.source.start as usize == points.len() {
                patch(&mut points, extent, slot);
                bounds.push(BoneBounds::new(&points[actor.source.start as usize..]));
            } else {
                bounds.push(bounds[0].clone());
            }
            let offset = (actor.cell.as_vec2() - centre) * spacing(extent).as_vec2();
            origins.push(offset.extend(0.));
            jobs.push([
                actor.source.start,
                actor.centres.start,
                w.per_actor,
                actor.pose,
            ]);
        }
        assert_eq!(points.len(), last.source.end as usize);
        Self {
            packed: pack_points(&points),
            points,
            jobs,
            bounds,
            origins,
            poses: last.pose + 1,
            synthetic: true,
        }
    }

    // Repack the selected draws in render order. Partial grid frames skip
    // hidden actors and may address non-contiguous slices of the full roster.
    pub(crate) fn from_instances(points: &[VoxelPoint], draws: &[Instance]) -> Self {
        let mut selected = Vec::new();
        let mut jobs = Vec::new();
        let mut origins = Vec::new();
        let mut bounds = Vec::new();
        for draw in draws {
            let start = u32::try_from(selected.len()).unwrap();
            let slice = &points[draw.points.clone()];
            bounds.push(BoneBounds::new(slice));
            origins.push(draw.world.w_axis.truncate());
            jobs.push([
                start,
                start,
                u32::try_from(slice.len()).unwrap(),
                u32::try_from(jobs.len()).unwrap(),
            ]);
            selected.extend_from_slice(slice);
        }
        Self {
            packed: pack_points(&selected),
            points: selected,
            jobs,
            origins,
            bounds,
            poses: u32::try_from(draws.len()).unwrap(),
            synthetic: false,
        }
    }

    pub(crate) fn vanilla(model: &VoxelModelAsset) -> Self {
        let points = model.points.clone();
        let count = u32::try_from(points.len()).unwrap();
        Self {
            packed: pack_points(&points),
            bounds: vec![BoneBounds::new(&points)],
            points,
            jobs: vec![[0, 0, count, 0]],
            origins: vec![-model.rest_pose_center],
            poses: 1,
            synthetic: false,
        }
    }

    // Reuse transport guides across samples. A single running cycle drives
    // all cases. Synthetic horizontal bands take a small rigid motion from
    // each corresponding bone so a 200-unit slab stays near its own cell.
    // The vanilla reference uses the original skin matrices unchanged.
    pub(crate) fn animate(
        &self,
        sampler: &mut PoseSampler,
        model: &VoxelModelAsset,
        clip: &AnimationClip,
        seconds: f32,
    ) -> Vec<[Mat4; MAX_BONES]> {
        self.sample_poses(sampler, model, clip, seconds)
            .map(|row| self.adapt(&row))
            .collect()
    }

    // Keep the control interleaved. Only the profiling replay collects
    // all raw rig matrices before adapting the synthetic patches.
    pub(crate) fn sample_poses<'a>(
        &'a self,
        sampler: &'a mut PoseSampler,
        model: &'a VoxelModelAsset,
        clip: &'a AnimationClip,
        seconds: f32,
    ) -> impl Iterator<Item = [Mat4; MAX_BONES]> + 'a {
        self.sample_range(sampler, model, clip, seconds, 0..self.poses)
    }

    pub(crate) fn sample_range<'a>(
        &'a self,
        sampler: &'a mut PoseSampler,
        model: &'a VoxelModelAsset,
        clip: &'a AnimationClip,
        seconds: f32,
        range: std::ops::Range<u32>,
    ) -> impl Iterator<Item = [Mat4; MAX_BONES]> + 'a {
        let mut skeleton = SkeletonData::default();
        let phase = seconds * clip.speed / clip.end_time;
        range.map(move |slot| {
            let cycle = phase
                + f32::from(u16::try_from(slot).unwrap())
                    / f32::from(u16::try_from(self.poses).unwrap());
            sampler.sample_paused_pose(&mut skeleton, model, clip, cycle.fract() * clip.end_time);
            skeleton.skin_matrices
        })
    }

    pub(crate) fn adapt(&self, row: &[Mat4; MAX_BONES]) -> [Mat4; MAX_BONES] {
        if !self.synthetic {
            return *row;
        }
        row.map(|skin| {
            let (_, rotation, shift) = skin.to_scale_rotation_translation();
            Mat4::from_rotation_translation(Quat::IDENTITY.slerp(rotation, 0.01), shift * 0.015)
        })
    }

    pub(crate) fn draws(&self, poses: &[[Mat4; MAX_BONES]], overlap: bool) -> Vec<Instance> {
        self.jobs
            .iter()
            .enumerate()
            .map(|(slot, &[start, _, count, pose])| {
                let mut origin = self.origins[slot];
                if overlap && slot == 1 {
                    origin = origin.lerp(self.origins[0], 0.6);
                    origin.z += 2.;
                }
                let mut draw = Instance::new(start as usize..(start + count) as usize);
                draw.pose = poses[pose as usize];
                draw.world = Mat4::from_translation(origin);
                draw
            })
            .collect()
    }
}

#[test]
fn matched_sources_and_clocks_are_independent() {
    let mut points = Vec::new();
    let extent = Shape::Many.extent();
    let mut signatures = std::collections::HashSet::new();
    for slot in 0..500 {
        points.clear();
        patch(&mut points, extent, slot);
        assert_eq!(points.len(), 2000);
        // First point of the first sixteen columns identifies the stack shifts.
        let offsets = std::array::from_fn::<_, 16, _>(|i| points[i * 10].position.as_ivec3().z);
        assert!(signatures.insert(offsets));
    }
    let shared = Fixture::million(Shape::Many, Geometry::Shared);
    let sync = Fixture::million(Shape::Many, Geometry::Synchronised);
    assert_eq!(shared.packed.len(), 2000);
    assert_eq!(shared.jobs[499], [0, 998_000, 2000, 499]);
    assert_eq!(sync.jobs[499], [0, 998_000, 2000, 0]);
}
