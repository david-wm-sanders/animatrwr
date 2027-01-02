//! Matched hardware replays for the opt-in probe. Keep the original
//! vertex-skinned audit independent of this posed-centre comparison.
use super::{
    Draw, GpuCloudInstance, Replay,
    compaction::{COMMAND_WORDS, Compaction},
};
use bevy::{
    prelude::*,
    render::{
        render_resource::{
            BindGroupEntries, BindGroupLayout, BindGroupLayoutDescriptor, BindGroupLayoutEntries,
            Buffer, CachedRenderPipelineId, CommandEncoder, ComputePipeline, Extent3d, LoadOp,
            Operations, PipelineCache, RawComputePipelineDescriptor, RenderPassColorAttachment,
            RenderPassDepthStencilAttachment, RenderPassDescriptor, RenderPipeline,
            ShaderModuleDescriptor, ShaderSource, ShaderStages, StoreOp, TextureDescriptor,
            TextureDimension, TextureFormat, TextureUsages, TextureView,
            binding_types::storage_buffer_read_only,
        },
        renderer::{RenderAdapter, RenderDevice},
    },
};

const COLOR: TextureFormat = TextureFormat::Rgba8UnormSrgb;
const ID: TextureFormat = TextureFormat::R32Uint;
const DEPTH: TextureFormat = bevy::core_pipeline::core_3d::CORE_3D_DEPTH_FORMAT;

pub(super) struct Pipelines {
    layout: BindGroupLayout,
    draws: [CachedRenderPipelineId; 2],
    compare: ComputePipeline,
    // Reuse attachments across the populated, empty and restored views.
    targets: std::sync::OnceLock<[Targets; 2]>,
}

pub(super) struct Ready<'a> {
    pipelines: &'a Pipelines,
    draws: [&'a RenderPipeline; 2],
}

impl Pipelines {
    pub fn new(
        base: CachedRenderPipelineId,
        device: &RenderDevice,
        adapter: &RenderAdapter,
        cache: &PipelineCache,
        shader: &Handle<Shader>,
    ) -> Self {
        let support = crate::VoxelIndirectSupport::detect(
            adapter.get_downlevel_capabilities().flags,
            device.features(),
        );
        assert_ne!(
            support,
            crate::VoxelIndirectSupport::DirectOnly,
            "redraw requires indirect execution with first-instance support"
        );
        info!("Visibility probe indirect redraw support={support:?}");
        let layout = BindGroupLayoutDescriptor::new(
            "Probe characters and compacted point indices",
            &BindGroupLayoutEntries::with_indices(
                ShaderStages::VERTEX,
                (
                    (0, storage_buffer_read_only::<GpuCloudInstance>(false)),
                    (3, storage_buffer_read_only::<u32>(false)),
                ),
            ),
        );
        let draws = [false, true].map(|compacted| {
            let mut desc = cache.get_render_pipeline_descriptor(base).clone();
            desc.layout[2] = layout.clone();
            desc.vertex.shader_defs.push("VISIBILITY_PROBE".into());
            if compacted {
                desc.vertex.shader_defs.push("COMPACTED_POINTS".into());
            }
            let Some(fs) = &mut desc.fragment else {
                unreachable!("posed billboards require a fragment stage")
            };
            fs.shader = shader.clone();
            fs.entry_point = Some("redraw".into());
            fs.targets = vec![Some(ID.into()), Some(COLOR.into())];
            cache.queue_render_pipeline(desc)
        });
        let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("Compare direct and compacted draws"),
            source: ShaderSource::Wgsl(include_str!("redraw.wgsl").into()),
        });
        let compare = device.create_compute_pipeline(&RawComputePipelineDescriptor {
            label: Some("Compare unresolved samples"),
            layout: None,
            module: &module,
            entry_point: Some("compare"),
            compilation_options: default(),
            cache: None,
        });
        Self {
            layout: cache.get_bind_group_layout(&layout),
            draws,
            compare,
            targets: default(),
        }
    }

    pub fn ready<'a>(&'a self, cache: &'a PipelineCache) -> Option<Ready<'a>> {
        let [full, compact] = self.draws;
        Some(Ready {
            pipelines: self,
            draws: [
                cache.get_render_pipeline(full)?,
                cache.get_render_pipeline(compact)?,
            ],
        })
    }
}

// Preserve the original bin boundaries and draw order. Each member takes
// one command record even when it has zero surviving points.
fn binding_runs<T, K: Eq>(items: &[T], key: impl Fn(&T) -> K) -> impl Iterator<Item = (u64, &[T])> {
    items
        .chunk_by(move |a, b| key(a) == key(b))
        .scan(0u64, |offset, run| {
            let start = *offset;
            *offset += run.len() as u64 * (COMMAND_WORDS * 4) as u64;
            Some((start, run))
        })
}

// The view, posed pipeline and character table are fixed for this replay.
pub(super) fn runs<'a>(draws: &'a [Draw<'a>]) -> impl Iterator<Item = (u64, &'a [Draw<'a>])> {
    binding_runs(draws, |d| (d.bin, d.posed.id(), d.index.id(), d.format))
}

struct Targets {
    samples: [TextureView; 3],
    resolved: TextureView,
}

fn targets(device: &RenderDevice, size: UVec2) -> Targets {
    let texture = |format, sample_count| {
        device
            .create_texture(&TextureDescriptor {
                label: Some("Visibility redraw"),
                size: Extent3d {
                    width: size.x,
                    height: size.y,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count,
                dimension: TextureDimension::D2,
                format,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&default())
    };
    Targets {
        samples: [ID, DEPTH, COLOR].map(|format| texture(format, 4)),
        resolved: texture(COLOR, 1),
    }
}

fn attachment<'a>(
    view: &'a TextureView,
    resolve_target: Option<&'a TextureView>,
) -> RenderPassColorAttachment<'a> {
    RenderPassColorAttachment {
        view,
        resolve_target: resolve_target.map(|view| &**view),
        depth_slice: None,
        ops: Operations {
            load: LoadOp::Clear(default()),
            store: StoreOp::Store,
        },
    }
}

impl Ready<'_> {
    pub fn encode(
        &self,
        device: &RenderDevice,
        enc: &mut CommandEncoder,
        scene: Option<(&Replay, &Compaction)>,
        ledger: &Buffer,
        size: UVec2,
    ) {
        let rows = scene.map(|(replay, compact)| {
            device.create_bind_group(
                "Redraw per-view remap",
                &self.pipelines.layout,
                &BindGroupEntries::with_indices((
                    (0, replay.rows.as_entire_binding()),
                    (3, compact.remap.as_entire_binding()),
                )),
            )
        });
        let [full, reduced] = self
            .pipelines
            .targets
            .get_or_init(|| [targets(device, size), targets(device, size)]);
        for (pipeline, target, indirect) in
            [(self.draws[0], full, false), (self.draws[1], reduced, true)]
        {
            let [ids, depth, color] = &target.samples;
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[
                    Some(attachment(ids, None)),
                    Some(attachment(color, Some(&target.resolved))),
                ],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(0.),
                        store: StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..default()
            });
            // An empty view still clears and resolves both previous images.
            let (Some((replay, compact)), Some(rows)) = (scene, &rows) else {
                continue;
            };
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &*replay.group.main, &replay.group.main_offsets);
            pass.set_bind_group(1, &*replay.group.binding_array, &[]);
            pass.set_bind_group(2, &**rows, &[]);
            if indirect {
                for (offset, run) in runs(replay.draws) {
                    let first = &run[0];
                    pass.set_bind_group(3, &**first.posed, &[]);
                    pass.set_index_buffer(*first.index.slice(..), first.format);
                    let Ok(count) = u32::try_from(run.len()) else {
                        unreachable!("probe draw count exceeds u32")
                    };
                    pass.multi_draw_indexed_indirect(&compact.commands, offset, count);
                }
            } else {
                // Bind each draw independently so a bad run boundary cannot
                // break both the control and the candidate in the same way.
                for d in replay.draws {
                    pass.set_bind_group(3, &**d.posed, &[]);
                    pass.set_index_buffer(*d.index.slice(..), d.format);
                    pass.draw_indexed(0..d.count, 0, d.instances.clone());
                }
            }
        }
        let compare = &self.pipelines.compare;
        let layout = BindGroupLayout::from(compare.get_bind_group_layout(0));
        let group = device.create_bind_group(
            "Compare redraw",
            &layout,
            &BindGroupEntries::sequential((
                &full.samples[0],
                &full.samples[1],
                &full.samples[2],
                &reduced.samples[0],
                &reduced.samples[1],
                &reduced.samples[2],
                ledger.as_entire_binding(),
                &full.resolved,
                &reduced.resolved,
            )),
        );
        let mut pass = enc.begin_compute_pass(&default());
        pass.set_pipeline(compare);
        pass.set_bind_group(0, &*group, &[]);
        pass.dispatch_workgroups(size.x.div_ceil(8), size.y.div_ceil(8), 1);
    }
}

#[test]
fn command_offsets_include_empty_draws_and_preserve_separated_runs() {
    // (bin, page, index buffer, index width), then survivor count.
    let a = (0, 1, 2, 16);
    let draws = [
        (a, 30),
        (a, 0),
        ((0, 3, 2, 16), 2),
        (a, 1),
        ((0, 1, 4, 16), 1),
        ((0, 1, 4, 32), 5),
        ((1, 1, 4, 32), 1),
    ];
    let offsets: Vec<_> = binding_runs(&draws, |d| d.0)
        .map(|(offset, run)| (offset, run.len()))
        .collect();
    assert_eq!(
        offsets,
        [(0, 2), (40, 1), (60, 1), (80, 1), (100, 1), (120, 1)]
    );
}
