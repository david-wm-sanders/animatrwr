//! Persistent resources for one view. The depth attachment belongs to Bevy
//! and may change independently of the point and pose pages.
use super::appearance::EffectValidation;
use super::{
    ExtractedView, RenderDevice, RenderQueue, StyledRow, Views,
    capacity::Feedback,
    layout::{CHUNK, Reservation},
    pipelines::{Entry, Ready, Slot},
};
use crate::render::standard::{ViewColour, contour_groups};
use bevy::{
    platform::collections::HashMap,
    prelude::*,
    render::{
        render_resource::{
            BindGroup, BindGroupEntry, BindGroupLayout, BindingResource, Buffer, BufferDescriptor,
            BufferUsages, ComputePassDescriptor, RenderPassDescriptor, StoreOp,
        },
        renderer::{RenderContext, ViewQuery},
        view::{ViewDepthStencilTexture, ViewTarget},
    },
};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

// Match shaders/raster/footprint.wesl. Unused fields in the staged,
// one-layer variant are zero, including the outline shift.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Draw {
    clip_from_world: Mat4,
    world_from_local: Mat4,
    size: UVec2,
    point_start: u32,
    centre_start: u32,
    count: u32,
    flags: u32,
    phase: u32,
    rank_start: u32,
    outline_shift: [f32; 3],
    outline_color: u32,
    right: [f32; 3],
    widths: u32,
    up: [f32; 3],
    samples: u32,
}
const _: () = assert!(size_of::<Draw>() == 208);

pub(super) struct CameraPass {
    #[cfg(test)]
    pub stamps: Option<(wgpu::QuerySet, u32)>,
    #[cfg(test)]
    pub frozen_records: bool,
    pub groups: super::groups::Groups,
    pub reservation: Reservation,
    pub composed: AtomicU32,
    scissor: URect,
    pub(super) buffers: HashMap<Slot, Buffer>,
    pub(super) ready: Ready,
    pub(super) feedback: Option<Feedback>,
}

// Contours read a four-pixel border around each 16 px block. Include the
// neighbouring 8 px tiles even when the workgroup origin is exactly aligned.
fn shading_tiles(rect: URect, size: UVec2) -> URect {
    let border = UVec2::splat(4);
    URect {
        min: rect.min.saturating_sub(border) / 8,
        max: (rect.max + border).min(size).map(|n| n.div_ceil(8)),
    }
}

impl CameraPass {
    pub fn reservations(&self) -> impl Iterator<Item = Reservation> + '_ {
        std::iter::once(self.reservation).chain(
            self.groups
                .extra_inputs()
                .map(|g| g.input(self.reservation)),
        )
    }

    pub fn allocate_ids(device: &RenderDevice, ids: u32) -> Buffer {
        device.create_buffer(&BufferDescriptor {
            label: Some("Standard camera scratch"),
            size: u64::from(ids) * 4,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    pub fn new(
        device: &RenderDevice,
        reservation: Reservation,
        inputs: impl Into<super::layout::Pages<Buffer>>,
        ready: Ready,
        ids: Option<Buffer>,
        feedback: Option<Feedback>,
        planes: Option<&Self>,
    ) -> Self {
        use Slot::{ContourRect, Points, Poses, Rect, ShadeRect};
        let super::layout::Pages { points, poses } = inputs.into();
        let mut buffers = HashMap::new();
        buffers.insert(Points, points);
        if let Some(poses) = poses {
            buffers.insert(Poses, poses);
        }
        let ids = ids.unwrap_or_else(|| Self::allocate_ids(device, reservation.layout.ids));
        buffers.insert(Slot::Ids, ids);
        for (slot, size) in reservation.layout.buffers(reservation.size) {
            if slot == Slot::Ids || size == 0 {
                continue;
            }
            // Queue-written inputs and per-pass feedback must remain unique.
            // Each pass refreshes the pixels its consumers read before
            // these planes are reused for the next surface.
            if slot.shared_plane()
                && let Some(owner) = planes
            {
                let buffer = &owner.buffers[&slot];
                assert_eq!(buffer.size(), size);
                buffers.insert(slot, buffer.clone());
                continue;
            }
            let usage = if matches!(slot, ShadeRect | Rect | ContourRect | Slot::Opacity) {
                BufferUsages::UNIFORM
            } else {
                BufferUsages::STORAGE
            };
            let usage = if slot == Slot::Output
                || (cfg!(test) && slot == Slot::Centres)
                || (feedback.is_some() && matches!(slot, Slot::Headers | Slot::Sums | Slot::Status))
            {
                usage | BufferUsages::COPY_SRC
            } else {
                usage
            };
            // Fixed-capacity controls also read back intermediate results.
            #[cfg(test)]
            let usage = if matches!(
                slot,
                Slot::Jobs
                    | Slot::Records
                    | Slot::Cursors
                    | Slot::Sources
                    | Slot::Scene
                    | Slot::Raw
                    | Slot::Headers
                    | Slot::Sums
                    | Slot::Status
            ) {
                usage | BufferUsages::COPY_SRC
            } else {
                usage
            };
            let buffer = device.create_buffer(&BufferDescriptor {
                label: Some("Standard camera scratch"),
                size,
                usage: usage | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            buffers.insert(slot, buffer);
        }
        Self {
            #[cfg(test)]
            stamps: None,
            #[cfg(test)]
            frozen_records: false,
            groups: default(),
            reservation,
            feedback,
            buffers,
            ready,
            scissor: URect::default(),
            composed: default(),
        }
    }

    pub fn prepare_contours(
        &mut self,
        queue: &RenderQueue,
        viewport: UVec4,
        rect: URect,
        page: UVec4,
    ) {
        let params = [
            crate::render::standard::contour_params(rect, viewport.zw()),
            page,
        ];
        queue.write_buffer(
            &self.buffers[&Slot::ContourRect],
            0,
            bytemuck::bytes_of(&params),
        );
        let tiles = shading_tiles(rect, viewport.zw());
        let shade = UVec4::new(tiles.min.x, tiles.min.y, viewport.z, viewport.w);
        queue.write_buffer(
            &self.buffers[&Slot::ShadeRect],
            0,
            bytemuck::bytes_of(&shade),
        );
        self.ready.set_surface_extents(
            tiles.size(),
            contour_groups(rect.size(), self.reservation.layout.group_limit),
        );
        // Snapshot and presentation uniforms still describe the full viewport.
        // Exclude stale pixels left by earlier surfaces from the solo blend.
        self.scissor = URect {
            min: viewport.xy() + rect.min,
            max: viewport.xy() + rect.max,
        };
    }

    pub fn prepare_opacity(&self, queue: &RenderQueue, alpha: Option<f32>) {
        self.composed.store(0, Relaxed);
        if let Some(alpha) = alpha {
            queue.write_buffer(&self.buffers[&Slot::Opacity], 0, bytemuck::bytes_of(&alpha));
        }
    }

    pub fn update(
        &mut self,
        queue: &RenderQueue,
        view: &ExtractedView,
        rows: &[StyledRow],
        counts: &[u32],
        outlines: crate::VoxelOutlineSettings,
        selection: Option<crate::render::glow::Owners>,
    ) {
        let layout = self.reservation.layout;
        let camera = view.world_from_view.compute_transform();
        let mut table = Vec::with_capacity(rows.len());
        let mut paints = Vec::with_capacity(rows.len());
        let mut ranges = Vec::with_capacity(layout.ranges as usize);
        let mut jobs = Vec::with_capacity(layout.jobs as usize);
        let mixed = !self.groups.offsets.is_empty();
        if mixed {
            ranges.resize(layout.ranges as usize, [0; 2]);
            jobs.resize(layout.jobs as usize, [0; 4]);
        }
        let mut first = 0;
        for ((&(row, effect), &count), actor) in rows.iter().zip(counts).zip(0_u32..) {
            let world = Mat4::from_cols(
                row.world_from_local[0],
                row.world_from_local[1],
                row.world_from_local[2],
                Vec4::W,
            )
            .transpose();
            let draw = Draw {
                clip_from_world: view.clip_from_view * camera.to_matrix().inverse(),
                world_from_local: world,
                size: view.viewport.zw(),
                point_start: row.point_offset,
                centre_start: first,
                count,
                flags: row.packed_pose_palette_bias & super::super::FLAG_BONE_COLOR,
                // Main-only projection needs neither the legacy visibility phase
                // nor the Classic depth shift. Reuse those words without growing Draw.
                phase: effect.tint_word(),
                rank_start: first,
                outline_shift: effect.band.unwrap_or_default().extend(0.).to_array(),
                outline_color: row.packed_outline_color,
                right: camera.right().to_array(),
                widths: row.packed_widths,
                up: camera.up().to_array(),
                samples: 4,
            };
            let style = super::super::standard::style(view, &row, outlines);
            table.push(draw);
            paints.push(style);
            let (skin, project) = if mixed {
                self.groups.offsets[actor as usize]
            } else {
                ((layout.jobs > 0).then_some(jobs.len()), ranges.len())
            };
            for i in 0..count.div_ceil(128) {
                let range = [actor, i * 128];
                if mixed {
                    ranges[project + i as usize] = range;
                } else {
                    ranges.push(range);
                }
            }
            if let Some(offset) = skin {
                for i in 0..count.div_ceil(CHUNK) {
                    let start = i * CHUNK;
                    let job = [
                        row.point_offset + start,
                        first + start,
                        (count - start).min(CHUNK),
                        row.packed_pose_palette_bias & super::super::POSE_SLOT_MASK,
                    ];
                    if mixed {
                        jobs[offset + i as usize] = job;
                    } else {
                        jobs.push(job);
                    }
                }
            }
            first += count;
        }
        let region = [0, 0, layout.tiles.x, layout.tiles.y, 0, 0, layout.points, 0];
        let write = |slot, bytes| queue.write_buffer(&self.buffers[&slot], 0, bytes);
        write(Slot::Rect, bytemuck::bytes_of(&view.viewport));
        // Projection uses the entire table and one range per 128-point workgroup.
        write(Slot::Table, bytemuck::cast_slice(&table));
        write(Slot::Ranges, bytemuck::cast_slice(&ranges));
        if let Some(owners) = selection {
            owners.mark(&mut paints);
        }
        write(Slot::Paint, bytemuck::cast_slice(&paints));
        write(Slot::Region, bytemuck::bytes_of(&region));
        if !jobs.is_empty() {
            write(Slot::Jobs, bytemuck::cast_slice(&jobs));
        }
    }

    fn bind(
        &self,
        device: &RenderDevice,
        layout: &BindGroupLayout,
        entries: &[Entry],
        producer: Option<&super::groups::Group>,
        ink: &Buffer,
        depth: &ViewDepthStencilTexture,
    ) -> BindGroup {
        let entries = entries
            .iter()
            .map(|&(binding, slot, _)| {
                let resource = if slot == Slot::Depth {
                    BindingResource::TextureView(&depth.attachment.texture.default_view)
                } else if slot == Slot::Output {
                    ink.as_entire_binding()
                } else if let Some(group) = producer {
                    group.binding(slot, &self.buffers)
                } else {
                    self.buffers[&slot].as_entire_binding()
                };
                BindGroupEntry { binding, resource }
            })
            .collect::<Vec<_>>();
        device.create_bind_group("Standard raster", layout, &entries)
    }

    // Keep winner generation independent of presentation. An OIT provider can
    // consume the same per-sample output without first drawing it as opaque.
    pub(super) fn rasterise(
        &self,
        device: &RenderDevice,
        depth: &ViewDepthStencilTexture,
        ctx: &mut RenderContext,
        snapshot: bool,
        ink: &Buffer,
    ) {
        let encoder = ctx.command_encoder();
        for slot in [Slot::Cursors, Slot::Status] {
            encoder.clear_buffer(&self.buffers[&slot], 0, None);
        }
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some("Rasterise Standard voxels"),
            ..default()
        });
        for (stage, (pipeline, bindings, groups)) in self.ready.stages.iter().enumerate() {
            #[cfg(test)]
            {
                if self.frozen_records && stage == 2 {
                    continue;
                }
                // Snapshot, skin, project, binning (including recovery),
                // shade and contours. The middle dispatch count varies.
                let end = self.ready.stages.len();
                if let Some((queries, first)) = &self.stamps
                    && let Some(i) = [0, 1, 2, 3, end - 2, end - 1]
                        .iter()
                        .position(|&s| s == stage)
                {
                    pass.write_timestamp(queries, first + u32::try_from(i).unwrap());
                }
            }
            if stage == 0 && !snapshot {
                debug_assert!(bindings.iter().any(|entry| entry.1 == Slot::Depth));
                continue;
            }
            let group = self.bind(
                device,
                &pipeline.get_bind_group_layout(0).into(),
                bindings,
                self.groups.producer(stage),
                ink,
                depth,
            );
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &*group, &[]);
            pass.dispatch_workgroups(groups.x, groups.y, groups.z);
        }
        #[cfg(test)]
        if let Some((queries, first)) = &self.stamps {
            pass.write_timestamp(queries, first + 6);
        }
        drop(pass);
        if let Some(feedback) = &self.feedback {
            feedback.sample(encoder, &self.buffers);
        }
    }
}

type Presentation = (
    Entity,
    &'static ViewDepthStencilTexture,
    &'static ViewTarget,
    &'static bevy::render::view::RenderVisibleEntities,
    Option<&'static crate::BillboardCapture>,
    Option<&'static super::fades::Pages>,
);

pub(super) fn compose(
    view: ViewQuery<Presentation>,
    views: Res<Views>,
    device: Res<RenderDevice>,
    mut ctx: RenderContext,
) {
    let (id, depth, target, visible, capture, pages) = view.into_inner();
    let Some(layers) = views.active(id) else {
        return;
    };
    let colour = ViewColour::new(target, layers.glow.as_ref(), layers.partial != 0);
    let first_private = layers.passes.len() - layers.partial;
    for (index, camera) in layers.passes.iter().enumerate() {
        // Opaque presentation can write depth. The first private pass always
        // snapshots it, even in an all-private view. Neither private surfaces
        // nor glow change depth before the remaining passes consume it.
        let snapshot = index <= first_private;
        #[cfg(test)]
        let snapshot = snapshot || views.full_private;
        debug_assert!(
            snapshot
                || camera.buffers[&Slot::Scene].id()
                    == layers.passes[first_private].buffers[&Slot::Scene].id()
        );
        let private = index >= first_private;
        let scratch = &camera.buffers[&Slot::Output];
        let provider = pages.filter(|_| private);
        let ink = provider.map_or(scratch, |p| p.output(scratch));
        camera.rasterise(&device, depth, &mut ctx, snapshot, ink);
        let halos = |ctx: &mut RenderContext| {
            if let Some(glow) = &layers.glow {
                let source = crate::render::glow::Source::Raster(&camera.buffers[&Slot::Raw]);
                glow.record(
                    ctx,
                    &device,
                    &colour,
                    depth,
                    (ink, source),
                    private.then(|| layers.private_ids[index - first_private]),
                );
            }
        };
        if private {
            halos(&mut ctx);
            if let Some(pages) = provider {
                #[cfg(test)]
                pages.copy_if_requested(ctx.command_encoder(), index - first_private, scratch);
                pages.finish(index - first_private);
                continue;
            }
        }
        let pipeline = &camera.ready.present;
        let group = camera.bind(
            &device,
            &pipeline.get_bind_group_layout(0).into(),
            camera.ready.bindings,
            None,
            ink,
            depth,
        );
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("Composite opaque Standard samples"),
            color_attachments: &[Some(colour.surface(private))],
            depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
            ..default()
        });
        let rect = camera.scissor;
        pass.set_scissor_rect(rect.min.x, rect.min.y, rect.width(), rect.height());
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        if !private {
            halos(&mut ctx);
        }
        camera
            .composed
            .fetch_add(camera.reservation.layout.actors, Relaxed);
    }
    if let Some(capture) = capture
        && !layers.passes.is_empty()
    {
        capture.record_surface(visible, layers.glow.is_some());
    }
}

#[test]
fn shading_tiles_cover_contour_reads_at_partial_view_edges() {
    let size = UVec2::new(91, 73);
    for (rect, tiles) in [
        (URect::new(16, 16, 48, 64), URect::new(1, 1, 7, 9)),
        (URect::new(80, 64, 91, 73), URect::new(9, 7, 12, 10)),
        (URect::new(0, 0, 91, 73), URect::new(0, 0, 12, 10)),
    ] {
        assert_eq!(shading_tiles(rect, size), tiles);
    }
}
