//! All stage layouts live beside their slot mappings. Only create pipelines
//! after a camera requests the feature on a supported device.
use super::{Issue, PipelineCache, layout};
use bevy::prelude::*;
use bevy::render::render_resource::{
    BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingType, BufferBindingType,
    CachedComputePipelineId, CachedPipelineState, CachedRenderPipelineId, ComputePipeline,
    ComputePipelineDescriptor, RenderPipeline, ShaderStages, TextureSampleType,
    TextureViewDimension,
};
use bevy::shader::ShaderCacheError;

use super::registry::Descriptor;

#[derive(Clone, Copy, Eq, PartialEq, Hash)]
pub(super) enum Slot {
    Rect,
    Opacity,
    ContourRect,
    Table,
    Ranges,
    Sources,
    Depth,
    Scene,
    ShadeRect,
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

impl Slot {
    pub(super) fn shared_plane(self) -> bool {
        matches!(self, Self::Scene | Self::Raw | Self::Output)
    }
}

use Slot::{
    Centres, ContourRect, Cursors, Depth, Headers, Ids, Jobs, Output, Paint, Points, Poses, Ranges,
    Raw, Records, Rect, Region, Scene, ShadeRect, Sources, Status, Sums, Table,
};

#[derive(Clone, Copy, Eq, PartialEq, Hash)]
pub(super) enum Access {
    Uniform,
    Read,
    Write,
    Texture,
}
use Access::{Read, Texture, Uniform, Write};

pub(super) type Entry = (u32, Slot, Access);
#[cfg_attr(test, derive(Clone))]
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

#[cfg_attr(test, derive(Clone))]
pub(super) struct Pipelines {
    stages: Vec<Stage>,
    present: CachedRenderPipelineId,
    fade: CachedRenderPipelineId,
}

// Bevy queues a fresh ID on every queue_* call. On a layout cache miss,
// reuse the exact same kernels and camera presentation across layouts.
#[derive(Default)]
pub(super) struct SharedStages {
    compute: bevy::platform::collections::HashMap<KernelKey, CachedComputePipelineId>,
    presentation: Option<(CachedRenderPipelineId, CachedRenderPipelineId)>,
}

#[derive(Hash, Eq, PartialEq)]
struct KernelKey {
    shader: AssetId<Shader>,
    name: &'static str,
    flags: &'static [&'static str],
    routing: &'static [&'static str],
    bindings: &'static [Entry],
}

pub(super) struct Ready {
    pub stages: Vec<(ComputePipeline, &'static [Entry], UVec3)>,
    pub present: RenderPipeline,
    pub bindings: &'static [Entry],
}

impl Ready {
    pub fn set_surface_extents(&mut self, tiles: UVec2, contour_groups: UVec3) {
        let [.., (_, shade, shade_groups), (_, ink, ink_groups)] = self.stages.as_mut_slice()
        else {
            unreachable!("Ultra finishes with shading and contours");
        };
        debug_assert!(shade[0].1 == Slot::ShadeRect && ink[0].1 == Slot::ContourRect);
        *shade_groups = tiles.extend(1);
        *ink_groups = contour_groups;
    }
}

const STATIC_PROJECT: &[Entry] = &[
    (0, Table, Read),
    (19, Ranges, Read),
    (20, Sources, Write),
    (2, Points, Read),
    (3, Records, Write),
];
const PROJECT: &[Entry] = &[
    (0, Table, Read),
    (19, Ranges, Read),
    (20, Sources, Write),
    (1, Centres, Read),
    (2, Points, Read),
    (3, Records, Write),
];
const SHADE: &[Entry] = &[
    (0, ShadeRect, Uniform),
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
    (0, ContourRect, Uniform),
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
fn animated_flags(effects: bool) -> &'static [&'static str] {
    if effects {
        &["DRAW_TABLE", "POINT_RANGES", "VIEW_BATCH", "POINT_EFFECTS"]
    } else {
        &["DRAW_TABLE", "POINT_RANGES", "VIEW_BATCH"]
    }
}
fn static_flags(effects: bool) -> &'static [&'static str] {
    if effects {
        &["DRAW_TABLE", "POINT_EFFECTS"]
    } else {
        &["DRAW_TABLE"]
    }
}
fn contour_flags(effects: bool) -> &'static [&'static str] {
    if effects {
        &[
            "RINGS",
            "REJECT_EMPTY",
            "SINGLE_VIEW",
            "VIEW_BATCH",
            "POINT_EFFECTS",
        ]
    } else {
        &["RINGS", "REJECT_EMPTY", "SINGLE_VIEW", "VIEW_BATCH"]
    }
}
fn shade_flags(adaptive: bool) -> &'static [&'static str] {
    if adaptive {
        &[
            "WINDOWED",
            "PACKED",
            "LOCAL_OFFSETS",
            "SKIP_EMPTY",
            "SINGLE_VIEW",
            "RECOVER",
        ]
    } else {
        &[
            "WINDOWED",
            "PACKED",
            "LOCAL_OFFSETS",
            "SKIP_EMPTY",
            "SINGLE_VIEW",
        ]
    }
}

// Capacity changes how many IDs we reserve, never which bins own them.
pub(super) const REGIONAL_64: &[&str] = &["REGIONAL"];

// When recovery collapses all regions into one list, shading reads the
// final global cursor to find the actual number of scattered IDs.
fn shade_bindings(adaptive: bool, routing: &[&str]) -> &'static [Entry] {
    const RECOVERY_SHADE: &[Entry] = &{
        let mut entries = [(4, Cursors, Write); SHADE.len() + 1];
        entries.split_at_mut(SHADE.len()).0.copy_from_slice(SHADE);
        entries
    };
    if adaptive && routing.contains(&"REGIONAL") {
        RECOVERY_SHADE
    } else {
        SHADE
    }
}

pub(super) fn required_storage_buffers(adaptive: bool, routing: &[&str]) -> u32 {
    // Shading is the widest stage. Only ShadeRect is a uniform.
    u32::try_from(shade_bindings(adaptive, routing).len() - 1).unwrap_or(u32::MAX)
}

const RECOVERY_BIN: &[Entry] = &[
    (3, Records, Write),
    (4, Cursors, Write),
    (5, Headers, Write),
    (6, Sums, Write),
    (7, Status, Write),
    (8, Ids, Write),
    (16, Region, Read),
    (21, Raw, Write),
];

impl Pipelines {
    #[cfg(test)]
    pub fn queue(cache: &PipelineCache, server: &AssetServer, adaptive: bool) -> Self {
        Self::queue_with(cache, server, adaptive, REGIONAL_64)
    }

    #[cfg(test)]
    pub(super) fn queue_with(
        cache: &PipelineCache,
        server: &AssetServer,
        adaptive: bool,
        routing: &'static [&'static str],
    ) -> Self {
        Self::queue_source(
            cache,
            server,
            adaptive,
            false,
            routing,
            Descriptor::PACKED17,
            &mut SharedStages::default(),
        )
    }

    pub(super) fn queue_source(
        cache: &PipelineCache,
        server: &AssetServer,
        adaptive: bool,
        effects: bool,
        routing: &'static [&'static str],
        source: Descriptor,
        shared: &mut SharedStages,
    ) -> Self {
        let mut stages = Vec::new();
        let mut stage = |shader: Handle<Shader>,
                         name: &'static str,
                         flags: &'static [&'static str],
                         bindings: &'static [Entry],
                         groups: fn(&layout::Layout) -> UVec3| {
            let extra = if flags.contains(&"SINGLE_VIEW") {
                routing
            } else {
                &[]
            };
            let key = KernelKey {
                shader: shader.id(),
                name,
                flags,
                routing: extra,
                bindings,
            };
            let id = *shared.compute.entry(key).or_insert_with(|| {
                cache.queue_compute_pipeline(ComputePipelineDescriptor {
                    // The scan claims lane ranges from zero and packed depth
                    // arbitration starts with no winner in each sample.
                    zero_initialize_workgroup_memory: true,
                    label: Some(name.into()),
                    layout: vec![layout(name, ShaderStages::COMPUTE, bindings)],
                    shader,
                    entry_point: Some(name.into()),
                    shader_defs: flags.iter().chain(extra).map(|&f| f.into()).collect(),
                    ..default()
                })
            });
            stages.push(Stage {
                bindings,
                groups,
                id,
            });
        };
        let camera = Self::kernels(server, adaptive, effects, routing, source, &mut stage);
        let (present, fade) = *shared.presentation.get_or_insert_with(|| {
            (
                super::super::standard::present(cache, &camera, false),
                super::super::standard::present(cache, &camera, true),
            )
        });
        Self {
            stages,
            present,
            fade,
        }
    }

    fn kernels(
        server: &AssetServer,
        adaptive: bool,
        effects: bool,
        routing: &[&str],
        source: Descriptor,
        mut stage: impl FnMut(
            Handle<Shader>,
            &'static str,
            &'static [&'static str],
            &'static [Entry],
            fn(&layout::Layout) -> UVec3,
        ),
    ) -> Handle<Shader> {
        let module = |name: &str| {
            server.load::<Shader>(format!(
                "embedded://bevy_animated_pointclouds/shaders/raster/{name}.wesl"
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
        if let Some((shader, flags)) = source.skin {
            stage(
                server.load(super::registry::shader_path(shader)),
                "skin_centres",
                flags,
                &[
                    (0, Points, Read),
                    (1, Poses, Read),
                    (2, Jobs, Read),
                    (3, Centres, Write),
                ],
                |l| l.skin_groups,
            );
            stage(
                server.load(super::registry::shader_path(source.project)),
                "project",
                animated_flags(effects),
                PROJECT,
                |l| l.projection_groups,
            );
        } else {
            stage(
                server.load(super::registry::shader_path(source.project)),
                "project",
                static_flags(effects),
                STATIC_PROJECT,
                |l| l.projection_groups,
            );
        }
        stage(atlas.clone(), "count_actor_tiles", FLAGS, BIN, |l| {
            l.bin_groups
        });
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
        if adaptive {
            stage(
                atlas.clone(),
                "clear_recovery",
                &["RECOVER"],
                &[(9, Raw, Write), (11, Status, Read)],
                |l| l.tiles.extend(1),
            );
            stage(
                atlas,
                "fill_actor_tiles",
                &["MAIN_ONLY", "LOCAL_OFFSETS", "SINGLE_VIEW", "RECOVER"],
                RECOVERY_BIN,
                |l| l.bin_groups,
            );
        } else {
            stage(atlas, "fill_actor_tiles", FLAGS, BIN, |l| l.bin_groups);
        }
        stage(
            module("distribute"),
            "shade_candidates",
            shade_flags(adaptive),
            shade_bindings(adaptive, routing),
            |l| l.tiles.extend(1),
        );
        stage(
            module("contours"),
            "contours",
            contour_flags(effects),
            CONTOUR,
            |l| crate::render::standard::contour_groups(l.tiles * 8, l.group_limit),
        );
        camera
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

    pub fn ready(
        &self,
        cache: &PipelineCache,
        layout: &layout::Layout,
        fade: bool,
    ) -> Option<Ready> {
        Some(Ready {
            present: cache
                .get_render_pipeline(if fade { self.fade } else { self.present })?
                .clone(),
            bindings: if fade {
                &[
                    (0, Rect, Uniform),
                    (3, Output, Read),
                    (4, Slot::Opacity, Uniform),
                ]
            } else {
                PRESENT
            },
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

#[cfg(test)]
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/render/raster/pipelines/checks.rs"
));
