//! All stage layouts live beside their slot mappings. Only create pipelines
//! after a camera requests the feature on a supported device.
use super::{Issue, PipelineCache, TextureFormat, layout};
use bevy::prelude::*;
use bevy::render::render_resource::{
    BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingType, BufferBindingType,
    CachedComputePipelineId, CachedPipelineState, CachedRenderPipelineId, ColorTargetState,
    CompareFunction, ComputePipeline, ComputePipelineDescriptor, DepthStencilState, FragmentState,
    MultisampleState, RenderPipeline, RenderPipelineDescriptor, ShaderStages, TextureSampleType,
    TextureViewDimension, VertexState,
};
use bevy::shader::ShaderCacheError;

#[derive(Clone, Copy, Eq, PartialEq, Hash)]
pub(super) enum Slot {
    Rect,
    DrawSize,
    Table,
    Ranges,
    Sources,
    Depth,
    Scene,
    Draw,
    Points,
    Poses,
    Jobs,
    Centres,
    Records,
    Cursors,
    Headers,
    Sums,
    Status,
    Ids,
    Raw,
    Region,
    Paint,
    Output,
}

use Slot::{
    Centres, Cursors, Depth, Draw, DrawSize, Headers, Ids, Jobs, Output, Paint, Points, Poses,
    Ranges, Raw, Records, Rect, Region, Scene, Sources, Status, Sums, Table,
};

#[derive(Clone, Copy)]
pub(super) enum Access {
    Uniform,
    Read,
    Write,
    Texture,
}
use Access::{Read, Texture, Uniform, Write};

pub(super) type Entry = (u32, Slot, Access);
pub(super) struct Stage {
    pub bindings: &'static [Entry],
    pub groups: fn(&layout::Layout) -> UVec3,
    id: CachedComputePipelineId,
}

const PRESENT: &[Entry] = &[(0, Rect, Uniform), (3, Output, Read)];

fn layout(
    label: &'static str,
    visibility: ShaderStages,
    fields: &[Entry],
) -> BindGroupLayoutDescriptor {
    let entries = fields
        .iter()
        .map(|&(binding, _, access)| {
            let ty = match access {
                Texture => BindingType::Texture {
                    sample_type: TextureSampleType::Depth,
                    view_dimension: TextureViewDimension::D2,
                    multisampled: true,
                },
                _ => BindingType::Buffer {
                    ty: match access {
                        Uniform => BufferBindingType::Uniform,
                        _ => BufferBindingType::Storage {
                            read_only: matches!(access, Read),
                        },
                    },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            };
            BindGroupLayoutEntry {
                binding,
                visibility,
                ty,
                count: None,
            }
        })
        .collect::<Vec<_>>();
    BindGroupLayoutDescriptor::new(label, &entries)
}

pub(super) struct Pipelines {
    stages: Vec<Stage>,
    present: CachedRenderPipelineId,
}

pub(super) struct Ready {
    pub stages: Vec<(ComputePipeline, &'static [Entry], UVec3)>,
    pub present: RenderPipeline,
    pub bindings: &'static [Entry],
}

const SHADE: &[Entry] = &[
    (0, Draw, Uniform),
    (3, Records, Write),
    (5, Headers, Write),
    (6, Sums, Write),
    (8, Ids, Write),
    (9, Raw, Write),
    (11, Status, Read),
    (16, Region, Read),
    (17, Scene, Read),
];
const CONTOUR: &[Entry] = &[
    (0, DrawSize, Uniform),
    (1, Sources, Read),
    (3, Paint, Read),
    (4, Raw, Read),
    (5, Output, Write),
    (6, Headers, Read),
    (16, Region, Read),
    (17, Scene, Read),
];
const BIN: &[Entry] = &[
    (3, Records, Write),
    (4, Cursors, Write),
    (5, Headers, Write),
    (6, Sums, Write),
    (7, Status, Write),
    (8, Ids, Write),
    (16, Region, Read),
];
const FLAGS: &[&str] = &["MAIN_ONLY", "LOCAL_OFFSETS", "SINGLE_VIEW"];

impl Pipelines {
    pub fn queue(cache: &PipelineCache, server: &AssetServer) -> Self {
        let mut stages = Vec::new();
        let mut stage = |shader: Handle<Shader>,
                         name: &'static str,
                         flags: &[&'static str],
                         bindings: &'static [Entry],
                         groups: fn(&layout::Layout) -> UVec3| {
            let id = cache.queue_compute_pipeline(ComputePipelineDescriptor {
                // The scan claims lane ranges from zero and packed depth
                // arbitration starts with no winner in each sample.
                zero_initialize_workgroup_memory: true,
                label: Some(name.into()),
                layout: vec![layout(name, ShaderStages::COMPUTE, bindings)],
                shader,
                entry_point: Some(name.into()),
                shader_defs: flags.iter().map(|&f| f.into()).collect(),
                ..default()
            });
            stages.push(Stage {
                bindings,
                groups,
                id,
            });
        };
        let camera = Self::kernels(server, &mut stage);
        Self {
            stages,
            present: Self::present(cache, camera),
        }
    }

    fn kernels(
        server: &AssetServer,
        mut stage: impl FnMut(
            Handle<Shader>,
            &'static str,
            &[&'static str],
            &'static [Entry],
            fn(&layout::Layout) -> UVec3,
        ),
    ) -> Handle<Shader> {
        let module = |name: &str| {
            server.load::<Shader>(format!(
                "embedded://bevy_voxel_anim/shaders/raster/{name}.wesl"
            ))
        };
        let camera = module("camera");
        let bins = module("compact");
        let atlas = module("atlas");
        // Separate skinning and projection keep the staged arithmetic and pose stride.
        stage(
            camera.clone(),
            "snapshot",
            &[],
            &[(0, Rect, Uniform), (1, Depth, Texture), (2, Scene, Write)],
            |l| l.tiles.extend(1),
        );
        stage(
            server.load("embedded://bevy_voxel_anim/skin_centres.wesl"),
            "skin_centres",
            &[],
            &[
                (0, Points, Read),
                (1, Poses, Read),
                (2, Jobs, Read),
                (3, Centres, Write),
            ],
            |l| UVec3::new(l.jobs, 1, 1),
        );
        stage(
            bins.clone(),
            "project",
            &["DRAW_TABLE", "POINT_RANGES", "VIEW_BATCH"],
            &[
                (0, Table, Read),
                (19, Ranges, Read),
                (20, Sources, Write),
                (1, Centres, Read),
                (2, Points, Read),
                (3, Records, Write),
            ],
            |l| UVec3::new(l.ranges, 1, 1),
        );
        stage(
            atlas.clone(),
            "count_actor_tiles",
            FLAGS,
            BIN,
            layout::Layout::project,
        );
        stage(
            bins.clone(),
            "wave_scan",
            &["WAVE_SCAN"],
            &[
                (4, Cursors, Write),
                (5, Headers, Write),
                (6, Sums, Write),
                (7, Status, Write),
            ],
            |l| UVec3::new(l.blocks, 1, 1),
        );
        stage(
            bins,
            "wave_totals",
            &["WAVE_SCAN"],
            &[(6, Sums, Write), (7, Status, Write), (8, Ids, Write)],
            |_| UVec3::ONE,
        );
        stage(
            atlas,
            "fill_actor_tiles",
            FLAGS,
            BIN,
            layout::Layout::project,
        );
        stage(
            module("distribute"),
            "shade_candidates",
            &["PACKED", "LOCAL_OFFSETS", "SKIP_EMPTY", "SINGLE_VIEW"],
            SHADE,
            |l| l.tiles.extend(1),
        );
        stage(
            module("contours"),
            "contours",
            &["RINGS", "REJECT_EMPTY", "SINGLE_VIEW", "VIEW_BATCH"],
            CONTOUR,
            |l| l.tiles.map(|n| n.div_ceil(2)).extend(4),
        );
        camera
    }

    fn present(cache: &PipelineCache, camera: Handle<Shader>) -> CachedRenderPipelineId {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("Present Standard samples".into()),
            layout: vec![layout("Standard samples", ShaderStages::FRAGMENT, PRESENT)],
            vertex: VertexState {
                shader: camera.clone(),
                entry_point: Some("triangle".into()),
                ..default()
            },
            fragment: Some(FragmentState {
                shader: camera,
                entry_point: Some("surface".into()),
                targets: vec![Some(ColorTargetState {
                    format: TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: default(),
                })],
                ..default()
            }),
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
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

    // Imports can arrive several frames after the root shader. Distinguish
    // those transient states from actual compilation failures.
    pub fn unavailable(&self, cache: &PipelineCache) -> Issue {
        let mut states = std::iter::once(cache.get_render_pipeline_state(self.present)).chain(
            self.stages
                .iter()
                .map(|s| cache.get_compute_pipeline_state(s.id)),
        );
        if states.any(|s| {
            matches!(
                s,
                CachedPipelineState::Err(
                    ShaderCacheError::ProcessShaderError(_)
                        | ShaderCacheError::CreateShaderModule(_)
                )
            )
        }) {
            Issue::Pipeline
        } else {
            Issue::Pending
        }
    }

    pub fn ready(&self, cache: &PipelineCache, layout: &layout::Layout) -> Option<Ready> {
        Some(Ready {
            present: cache.get_render_pipeline(self.present)?.clone(),
            bindings: PRESENT,
            stages: self
                .stages
                .iter()
                .map(|s| {
                    Some((
                        cache.get_compute_pipeline(s.id)?.clone(),
                        s.bindings,
                        (s.groups)(layout),
                    ))
                })
                .collect::<Option<_>>()?,
        })
    }
}
