//! Plan 27, 3D. A host supplies final skin matrices, independent of RWR playback.
//! The fixture owns its buffers and only substitutes input admission. Ultra
//! builds the jobs, skins, projects and composites the ordinary opaque batch.
use super::registry::{CloudLayout, LayoutId, MatrixPose, Registry};
use super::{
    BillboardDraw, GpuCloudInstance, Inputs, Issue, Partition, Views, layout::Pages,
    pipelines::Slot,
};
use crate::point_buffer::VoxelPoint8;
use crate::{
    PointAllocation, SkinnedUniforms, VoxelGeometryCache, VoxelPoint, VoxelPosition,
    VoxelRasterCamera, VoxelRenderStatus,
    point_pool::tests::read_range_on,
    render::test_support::{
        camera::{camera_on, render_id, viewport},
        screenshot, supervised_device, update_until,
    },
};
use bevy::{
    camera::{Hdr, primitives::Aabb},
    prelude::*,
    render::{
        RenderApp,
        render_resource::{Buffer, BufferDescriptor, BufferUsages},
        renderer::{RenderDevice, RenderQueue},
        storage::ShaderBuffer,
        view::RenderVisibleEntities,
    },
};

const ACTORS: usize = 4;
const SIZE: UVec2 = UVec2::new(512, 192);
type Row<const N: usize> = [Mat4; N];

// Each page has its own local 16-bit address space. An empty page, including
// the extended page in a vanilla scene, allocates no GPU storage.
#[derive(Default)]
struct Page<const N: usize> {
    rows: Vec<Option<Row<N>>>,
    gpu: Option<Buffer>,
}

impl<const N: usize> Page<N> {
    fn limit(max_bytes: u64) -> usize {
        usize::try_from((max_bytes / size_of::<Row<N>>() as u64).min(1 << 16)).unwrap()
    }

    fn insert(&mut self, device: &RenderDevice, queue: &RenderQueue, pose: Row<N>) -> u16 {
        let limits = device.limits();
        let limit = Self::limit(
            limits
                .max_buffer_size
                .min(limits.max_storage_buffer_binding_size),
        );
        let index = self
            .rows
            .iter()
            .position(Option::is_none)
            .unwrap_or(self.rows.len());
        assert!(index < limit);
        if index == self.rows.len() {
            self.rows.push(None);
        }
        let stride = size_of::<Row<N>>() as u64;
        if self
            .gpu
            .as_ref()
            .is_none_or(|b| b.size() < self.rows.len() as u64 * stride)
        {
            let buffer = device.create_buffer(&BufferDescriptor {
                label: Some("independent poses"),
                size: self.rows.len().next_power_of_two().min(limit) as u64 * stride,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            for (i, row) in self.rows.iter().enumerate() {
                if let Some(row) = row {
                    queue.write_buffer(&buffer, i as u64 * stride, bytemuck::cast_slice(row));
                }
            }
            self.gpu = Some(buffer);
        }
        let slot = u16::try_from(index).unwrap();
        self.write(queue, slot, pose);
        slot
    }

    fn write(&mut self, queue: &RenderQueue, slot: u16, pose: Row<N>) -> usize {
        let row = &mut self.rows[usize::from(slot)];
        if row.as_ref() == Some(&pose) {
            return 0;
        }
        let bytes = bytemuck::cast_slice(&pose);
        queue.write_buffer(
            self.gpu.as_ref().unwrap(),
            u64::from(slot) * bytes.len() as u64,
            bytes,
        );
        *row = Some(pose);
        bytes.len()
    }

    fn verify(&self, device: &RenderDevice, queue: &RenderQueue) {
        let gpu = self.gpu.as_ref().unwrap();
        let data = read_range_on(device, queue, gpu, 0, gpu.size());
        for (row, bytes) in self.rows.iter().zip(data.chunks_exact(size_of::<Row<N>>())) {
            if let Some(row) = row {
                assert_eq!(bytemuck::cast_slice::<_, u8>(row), bytes);
            }
        }
    }
}

#[derive(Resource)]
pub(super) struct Arms {
    points: PointAllocation,
    poses: Buffer,
    source: LayoutId,
    actors: [(Entity, GpuCloudInstance); ACTORS],
}

impl Arms {
    pub(super) fn batch<'a>(
        &'a self,
        inputs: &'a Inputs,
        visible: &RenderVisibleEntities,
    ) -> Result<(Pages<&'a Buffer>, Partition), Issue> {
        let members = &visible
            .get::<BillboardDraw>()
            .ok_or(Issue::Subject)?
            .entities_cpu_culling;
        if members.len() != ACTORS
            || !self
                .actors
                .iter()
                .all(|(id, _)| members.iter().any(|(_, main)| main.id() == *id))
        {
            return Err(Issue::Subject);
        }
        inputs
            .uploads
            .ready_page(&self.points, &inputs.pages)
            .ok_or(Issue::Pending)?;
        let points = &inputs
            .pages
            .get(self.points.id())
            .ok_or(Issue::Pending)?
            .buffer;
        let batch = Partition {
            source: self.source,
            rows: self.actors.iter().map(|(_, row)| *row).collect(),
            counts: vec![u32::try_from(self.points.point_count()).unwrap(); ACTORS],
            selection: default(),
            private: vec![],
            hidden: 0,
        };
        Ok(([points, &self.poses].into(), batch))
    }
}

fn segments(bones: [u32; 4]) -> Vec<VoxelPoint> {
    let mut points = vec![];
    for (segment, bone_index) in bones.into_iter().enumerate() {
        let rgb = [
            [255, 48, 24],
            [255, 171, 20],
            [22, 173, 245],
            [100, 55, 240],
        ][segment];
        for y in 0..6 {
            for x in -1..=1 {
                points.push(VoxelPoint {
                    position: VoxelPosition::new(
                        x,
                        i32::try_from(segment).unwrap() * 6 + y - 12,
                        0,
                    )
                    .unwrap(),
                    color: LinearRgba::from_u8_array([rgb[0], rgb[1], rgb[2], 255]),
                    bone_index,
                });
            }
        }
    }
    points
}

fn pose<const N: usize>(bones: [u32; 4], angle: f32) -> Row<N> {
    let mut row = [Mat4::IDENTITY; N];
    let mut parent = Mat4::IDENTITY;
    for (segment, bone) in bones.into_iter().enumerate() {
        let pivot = Vec3::Y * [-12., -6., 0., 6.][segment];
        parent = parent
            * Mat4::from_translation(pivot)
            * Mat4::from_rotation_z(angle * [0.25, -1., 1.5, 0.75][segment])
            * Mat4::from_translation(-pivot);
        row[bone as usize] = parent;
    }
    row
}

fn check<const N: usize>(
    app: &mut App,
    cam: Entity,
    page: &Page<N>,
    points: &[VoxelPoint],
    label: &str,
) -> Vec<u8> {
    let image = screenshot(app, cam);
    assert!(
        app.world()
            .resource::<VoxelRenderStatus>()
            .raster(cam)
            .unwrap()
            .matches_request()
    );
    let render = app.sub_app(RenderApp).world();
    let pass = &render.resource::<Views>().states[&render_id(app, cam)].passes[0];
    let data = read_range_on(
        render.resource::<RenderDevice>(),
        render.resource::<RenderQueue>(),
        &pass.buffers[&Slot::Centres],
        0,
        (ACTORS * points.len() * 16) as u64,
    );
    for (actor, chunk) in data.chunks_exact(points.len() * 16).enumerate() {
        let matrices = page.rows[actor].unwrap();
        for (p, bytes) in points.iter().zip(chunk.as_chunks::<16>().0) {
            let got: Vec4 = bytemuck::pod_read_unaligned(bytes);
            let expected = matrices[p.bone_index as usize]
                .transform_point3(p.position.as_ivec3().as_vec3())
                .extend(1.);
            assert!(
                got.abs_diff_eq(expected, 0.00001),
                "{actor} {got:?} != {expected:?}"
            );
        }
    }
    if let Some(dir) = std::env::var_os("RWR_ARM_DIR") {
        std::fs::write(
            std::path::PathBuf::from(dir).join(format!("arm-{N}-{label}.rgba")),
            &image,
        )
        .unwrap();
    }
    image
}

fn valid<const N: usize>(active: usize, points: &[VoxelPoint]) -> bool {
    (1..=N).contains(&active) && points.iter().all(|p| (p.bone_index as usize) < active)
}

fn exercise<const N: usize>(app: &mut App, bones: [u32; 4])
where
    (VoxelPoint8, MatrixPose<N>): CloudLayout<Point = VoxelPoint8, Pose = MatrixPose<N>>,
{
    let layout = app
        .sub_app(RenderApp)
        .world()
        .resource::<Registry>()
        .get::<(VoxelPoint8, MatrixPose<N>)>()
        .unwrap();
    let device = app.world().resource::<RenderDevice>().clone();
    let queue = app.world().resource::<RenderQueue>().clone();
    let mut page = Page::<N>::default();
    let points = segments(bones);
    assert!(valid::<N>(N, &points));
    let range = app
        .world_mut()
        .resource_scope(|world, mut cache: Mut<VoxelGeometryCache>| {
            cache
                .pool
                .allocate(&points, &mut world.resource_mut::<Assets<ShaderBuffer>>())
                .unwrap()
        });
    let mut angles = [0., 0.7, -0.45, -0.9];
    let actors = std::array::from_fn(|i| {
        let slot = page.insert(&device, &queue, pose(bones, angles[i]));
        assert_eq!(usize::from(slot), i);
        layout
            .bind(
                &range,
                MatrixPose::<N> {
                    slot,
                    active: N,
                    bytes: page.gpu.as_ref().unwrap().size(),
                },
            )
            .unwrap();
        let transform = Transform::from_xyz([-36., -12., 12., 36.][i], 0., 0.);
        let id = app
            .world_mut()
            .spawn((
                BillboardDraw {
                    point_count: points.len(),
                },
                transform,
                Aabb::from_min_max(Vec3::splat(-18.), Vec3::splat(18.)),
            ))
            .id();
        let row = GpuCloudInstance::new(
            &transform.into(),
            slot.into(),
            range.point_offset(),
            &SkinnedUniforms::default(),
        )
        .unwrap();
        (id, row)
    });
    app.sub_app_mut(RenderApp).insert_resource(Arms {
        points: range,
        poses: page.gpu.clone().unwrap(),
        source: layout.id(),
        actors,
    });
    let cam = camera_on(app, 0, viewport(0, 0, SIZE.x, SIZE.y), Vec3::Z * 48., SIZE);
    app.world_mut()
        .entity_mut(cam)
        .insert((Hdr, VoxelRasterCamera));
    update_until(app, |a| {
        a.world()
            .resource::<VoxelRenderStatus>()
            .raster(cam)
            .is_some_and(crate::VoxelRasterReport::matches_request)
    });
    let mut last = check(app, cam, &page, &points, "initial");
    for (changed, angle, label) in [(1, -0.75, "moving"), (3, 0.35, "independent")] {
        angles[changed] = angle;
        for (i, a) in angles.into_iter().enumerate() {
            let written = page.write(&queue, u16::try_from(i).unwrap(), pose(bones, a));
            assert_eq!(written, if changed == i { size_of::<Row<N>>() } else { 0 });
        }
        let next = check(app, cam, &page, &points, label);
        let mut affected = [false; ACTORS];
        for (index, (a, b)) in last
            .as_chunks::<4>()
            .0
            .iter()
            .zip(next.as_chunks::<4>().0)
            .enumerate()
        {
            if a != b {
                affected[(index % SIZE.x as usize) / (SIZE.x as usize / ACTORS)] = true;
            }
        }
        assert_eq!(affected, std::array::from_fn(|i| i == changed));
        last = next;
    }
}

fn run(trial: fn(&mut App)) {
    supervised_device(
        |app, _| {
            app.insert_resource(crate::VoxelRasterBudget(256 << 20))
                .add_plugins(crate::VoxelAnimPlugin);
        },
        trial,
    );
}

#[test]
#[ignore = "supervised independent arm on Ultra"]
fn arm17() {
    run(|app| exercise::<17>(app, [0, 5, 11, 16]));
}

#[test]
#[ignore = "supervised extended arm on Ultra"]
fn arm32() {
    run(|app| exercise::<32>(app, [0, 16, 17, 31]));
}

// Time host comparison and enqueue only. Drain outside the measurement
// to keep staging allocations bounded and exclude GPU wait time.
fn upload_cost<const N: usize>(page: &mut Page<N>, device: &RenderDevice, queue: &RenderQueue) {
    let mut pose = page.rows[0].unwrap();
    let mut times = [0; 101];
    for time in &mut times {
        pose[0].w_axis.x += 1.;
        let start = std::time::Instant::now();
        let bytes = page.write(queue, 0, pose);
        *time = start.elapsed().as_nanos();
        assert_eq!(bytes, size_of::<Row<N>>());
        assert_eq!(page.write(queue, 0, pose), 0);
        queue.submit([]);
        device.poll(gpu_benchmark::readback_wait()).unwrap();
    }
    times.sort_unstable();
    eprintln!(
        "matrices={N} page_bytes={} row_bytes={} median_enqueue_ns={}",
        page.gpu.as_ref().unwrap().size(),
        size_of::<Row<N>>(),
        times[50]
    );
    page.verify(device, queue);
}

#[test]
#[ignore = "supervised growth, frozen pose and per-page writes"]
fn switch_pages() {
    run(|app| {
        let device = app.world().resource::<RenderDevice>();
        let queue = app.world().resource::<RenderQueue>();
        let mut vanilla = Page::<17>::default();
        let mut extended = Page::<32>::default();
        let mut frozen = Page::<17>::default();
        let original = pose([0, 5, 11, 16], 0.5);
        let old = vanilla.insert(device, queue, original);
        assert_eq!(old, 0);
        assert!(extended.gpu.is_none());

        // Freeze only the selected row before switching the live actor
        // to an 18-bone rig. Both pages can now issue local slot zero.
        let snapshot = vanilla.rows[usize::from(old)].take().unwrap();
        frozen.insert(device, queue, snapshot);
        let bones = [0, 5, 11, 17];
        assert!(valid::<32>(18, &segments(bones)));
        assert!(!valid::<17>(17, &segments(bones)));
        assert_eq!(extended.insert(device, queue, pose(bones, -0.7)), 0);
        assert_eq!(vanilla.insert(device, queue, [Mat4::IDENTITY; 17]), old);
        for i in 1..4_u16 {
            let angle = f32::from(i) * 0.2;
            assert_eq!(
                vanilla.insert(device, queue, pose([0, 5, 11, 16], angle)),
                i
            );
            assert_eq!(extended.insert(device, queue, pose(bones, -angle)), i);
        }
        vanilla.verify(device, queue);
        extended.verify(device, queue);
        upload_cost(&mut vanilla, device, queue);
        upload_cost(&mut extended, device, queue);
        assert_eq!(
            extended.rows[0].take().unwrap()[17],
            pose::<32>(bones, -0.7)[17]
        );
        assert_eq!(extended.insert(device, queue, [Mat4::IDENTITY; 32]), 0);
        extended.verify(device, queue);
        assert_eq!(frozen.rows[0], Some(original));
        frozen.verify(device, queue);
        // Complete the supervised frame after the direct queue reads.
        app.update();
    });
}

#[test]
fn validate_before_packing() {
    let extended = segments([0, 16, 17, 31]);
    assert!(valid::<32>(32, &extended));
    assert!(!valid::<32>(31, &extended));
    assert!(!valid::<32>(32, &segments([0, 16, 17, 32])));
    assert!(!valid::<17>(18, &segments([0, 5, 11, 17])));
    assert_eq!(Page::<17>::limit(u64::MAX), 65536);
    assert_eq!(Page::<32>::limit(6143), 2);
    assert_eq!(Page::<17>::limit(6143), 5);
}
