# animatrwr — Point-cloud render strategies and a reusable Bevy pipeline

**Status** — Profile and distribution policy approved · Stages 1 and 2 follow Plan 18, 7B.3

Can the same animated character run on a device with vertex storage, take advantage of compute on another, and eventually use a full compute rasteriser without changing the host's playback code? Can a static point cloud use that renderer without importing RWR assets or allocating a skeleton?

**Recommendation** — Choose the rendering strategy at runtime from the paths built into the application. Treat multi-draw as a separate submission choice. Use Rust types to describe compatible data layouts, then specialise the GPU pipelines for the layouts actually in use. Prove the boundary inside `bevy_voxel_anim` before extracting a crate.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Define the strategy contract](#stage-1--define-the-strategy-contract) | After [7B.3](plan_00018_voxel_rendering.md#7b3--measure-and-review) · A |
| 2 | [Select and verify billboard paths](#stage-2--select-and-verify-billboard-paths) | Before [7A](plan_00018_voxel_rendering.md#stage-7a--gpu-built-indirect-commands-and-counts) · B |
| 3 | [Prove typed point and pose formats](#stage-3--prove-typed-point-and-pose-formats) | Proposed · C |
| 4 | [Integrate compute rasterisation](#stage-4--integrate-compute-rasterisation) | Conditional · D |
| 5 | [Decide whether to extract a crate](#stage-5--decide-whether-to-extract-a-crate) | Conditional · E |

Pause at each checkpoint. [Plan 18, 7B.3](plan_00018_voxel_rendering.md#7b3--measure-and-review) measures skinning first. Define the contract here, prove it with the three existing paths, then return to Plan 18 for 7A. Typed formats, compute rasterisation and crate extraction remain separate research.

**What 6D.5 established.** [The matched runs](plan_00018_voxel_rendering.md#6d5--compare-direct-and-indirect-submission) reduced 266 draw calls to one with exact image parity. Only the paused headless median improved beyond measured variation. Both builds used compute skinning. Keep indirect submission opt-in until broader measurements justify a change.

## Approved graphics profiles

Aim for the same image on every path. Use descriptive strategy and submission names in code and logs. Offer only verified profiles in the CLI. High and Ultra are future targets.

| Profile | Strategy | How a point reaches the screen | Main trade-off |
| --- | --- | --- | --- |
| Auto | Resolve at startup | Start with the Low path. | Change policy only after reviewing performance, memory and fallback evidence by workload and device. |
| Low | `VertexBillboards` | The vertex shader skins each corner of the surface and outline. The GPU rasterises indexed triangles. | Current default and reference. Repeats transforms, avoids compute dispatch and posed-centre storage. |
| Medium | `ComputeBillboards` | Compute skins the visible union once. Both layers and multiple views read those centres and use the same indexed billboards. | Direct by default. Offer CPU-built indirect separately. Reuses work at a cost of 16 bytes per allocated centre plus mapping and dispatch. |
| High | `ComputeBillboards` with GPU-built commands | Compute culls characters, skins the visible union and builds per-view draw counts. | Candidate after [7A](plan_00018_voxel_rendering.md#stage-7a--gpu-built-indirect-commands-and-counts). Extra dispatches and storage may outweigh culling savings. |
| Ultra | `ComputeRaster` | Compute skins, projects and resolves winning samples per view. A composition pass integrates colour and depth with Bevy. | Future target for [Plan 25](plan_00025_compute_rasterisation.md). Compare staged and fused skinning. May avoid triangle expansion and intermediate centres. Adds per-view storage, contention and composition costs. |

The [current renderer](../../crates/bevy_voxel_anim/docs/render-architecture.md) evaluates animation and bone matrices on the CPU. All strategies can consume that pose. Moving [keyframe sampling and pose evaluation](plan_00018_voxel_rendering.md#parallel-cpu-and-gpu-pose-evaluation) to compute is a separate experiment. A static cloud can skip pose evaluation and skinning entirely.

### Where multi-draw fits

| Submission | Intended use | If unavailable |
| --- | --- | --- |
| Direct indexed | Baseline for both billboard strategies. One draw per visible character per view with two instances. | Report unsupported if the baseline's own bindings or device limits fail. |
| CPU-built multi-draw indirect | Optional [6D](plan_00018_voxel_rendering.md#stage-6d--cpu-built-multi-draw-indirect) submission for Medium. Consider vertex billboards separately if justified. | Keep the same skinning and submit direct draws. |
| GPU-built commands and counts | [7A](plan_00018_voxel_rendering.md#stage-7a--gpu-built-indirect-commands-and-counts) if visibility and submission savings justify it. | Use a verified CPU path with equivalent visibility. |
| Compute dispatch and composition | The full rasteriser has no indexed draw per character. | Multi-draw eligibility has no bearing on this path. |

### Planned startup interface

The following examples describe Stage 2. Current comparisons still use the [Cargo features](../../crates/bevy_voxel_anim/Cargo.toml).

```powershell
animatrwr view --graphics low
animatrwr view --graphics medium
animatrwr benchmark --headless --graphics medium --submission indirect
animatrwr render shot costume_panda --graphics medium --submission direct -o panda.png
```

- Share `--graphics auto|low|medium` and `--submission auto|direct|indirect` across the viewer, LAB BENCH and Photographrwr render commands. Keep discovery commands independent.
- Omitted options mean Auto. Initially Auto selects vertex/direct. Medium with automatic submission selects compute/direct. Explicit CPU-built indirect requires Medium for the first release. Reject incompatible requests with a valid alternative.
- Defer High, Ultra and GPU-built submission until their own reviews. A renderer compiled into the application should incur no compute dispatch, scratch allocation or argument upload cost while Low is active.

## Stage 1 — Define the strategy contract

- [ ] Keep existing `VoxelAnimPlugin` hosts working. Sketch a separate `VoxelRenderPreferences` resource with independent strategy and submission choices. Preserve [`VoxelRenderSettings`](../../crates/bevy_voxel_anim/src/appearance.rs) for skinning bypass and bone colours. Map CLI profiles in animatrwr. Keep Clap, profile labels and UI out of the plugin.
- [ ] Specify how to compile all three verified paths into a standard animatrwr build. Preserve a minimal vertex-only plugin build for standalone hosts. Document how existing experimental features migrate, including callers that currently rely on enabling a feature to activate a path.
- [ ] Compare a device-wide preference with optional view overrides for diagnostics and offscreen captures. Start with one host preference, resolve view constraints separately and keep the strategy stable during a sequence. Defer live switching and automatic workload heuristics.
- [ ] Separate **requested**, **available** and **active** paths. Report the effective strategy, submission mode and fallback reason on changes and in benchmark metadata. For strict comparisons, wait for warm-up with a timeout and fail clearly if the requested path cannot run. Exclude fallback frames from claims about that path.
- [ ] Define which guarantees every path must honour. Include animation time, frozen F12 poses, visibility, point colours, outlines, depth, MSAA and transparent PNG edges. If an effect only exists on one path, make unsupported behaviour explicit.

```mermaid
flowchart TD
    A[Host preference and compiled strategies] --> B{Device, format and view supported?}
    B -->|No| C[Try a compatible fallback or report a strict failure]
    B -->|Yes| D{Resources ready for this frame?}
    D -->|No| E[Wait for strict capture or use a complete fallback]
    D -->|Yes| F{Rendering strategy}
    F -->|Billboards| G[Vertex or compute skinning]
    G --> H[Choose eligible direct or indirect submission]
    F -->|Compute raster| I[Resolve samples and compose this view]
    H --> J[Record the actual path]
    I --> J
```

**Checkpoint A** — Review the API design, migration and 7B.3 evidence against the approved policies before implementation.

| Decision | Approved policy |
| --- | --- |
| What ships? | One application binary with vertex/direct, compute/direct and compute/CPU-indirect. Retain an optional minimal vertex-only build for standalone plugin users. |
| What starts? | Auto selects vertex/direct. Keep indirect opt-in. Collect evidence before promoting either optimisation automatically. |
| When can users select a path? | Choose the profile and independent `--submission` setting at startup. Defer live switching. |
| What happens when a path is unavailable? | In the viewer, fall back from indirect to direct, then from compute to vertex if supported. Show one notification explaining the fallback. For explicit benchmark and CLI export requests, wait through bounded warmup, then fail on unavailable or mixed paths. |
| How are captures handled? | Keep the selected strategy stable across a sequence. F12 follows the live pose and effective strategy, with submission resolved for the capture view. |

## Stage 2 — Select and verify billboard paths

- [ ] Extract a small, testable selection function from the existing [compute limits](../../crates/bevy_voxel_anim/src/render/skinning.rs) and [dispatch checks](../../crates/bevy_voxel_anim/src/render/skinning/dispatch.rs). Test synthetic capabilities as well as available adapters. Vertex billboards still need vertex-stage storage and sufficient binding sizes. Avoid promising universal low-end support.
- [ ] Exercise each path from one binary, plus a minimal standalone plugin build. Verify that unselected paths allocate no optional buffers or issue work. Check missing compute, workgroup and storage limits, oversized visible unions, delayed pipeline readiness, missing bindings and device recreation. Never consume a partially prepared or stale set of centres.
- [ ] Apply the [6D eligibility rules](plan_00018_voxel_rendering.md#6d1--check-indirect-draw-eligibility) per view. Distinguish direct-only, possible emulation and guaranteed native support. Honour `NoIndirectDrawing`. Keep direct compute billboards available when batching fails.
- [ ] Preserve the mapping from character slot to point range and pose, independently of command order. Test sparse slots, multiple pages, two characters sharing a model at different times, simultaneous cameras and live plus frozen poses. Check each visible character contributes exactly once per view.
- [ ] Wire the agreed startup flags into all three hosts. Test defaults, incompatible combinations and fallback reasons. Confirm that the viewer still works without arguments and package commands need no renderer.
- [ ] Extend [benchmark reports](../../scripts/benchmark/Report.ps1) and [comparison controls](../../scripts/Compare-LabBench.ps1) for same-binary A/B runs. Record requested and actual paths, allow only the declared difference, and reject unexpected fallback during sampling. Retain the current two-binary workflow and test rejection cases.
- [ ] Reuse [LAB BENCH](../skills/benchmark-lab-bench/SKILL.md) and [Photographrwr](../skills/photographrwr/SKILL.md) checks. Compare each path with its pre-migration counterpart. Check the eight outline scenes, F12 and transparent exports. Record playing and paused timings, peak storage, submissions, build cost and real versus simulated hardware coverage.

**Checkpoint B** — Verify that one application build provides all three paths and that Auto starts with vertex/direct. Confirm compatibility, visual parity and the overhead of disabled paths. Keep vertex/direct as the fallback where supported. Hand the verified submission contract back to [Plan 18, 7A](plan_00018_voxel_rendering.md#stage-7a--gpu-built-indirect-commands-and-counts) before continuing the remaining research.

## Stage 3 — Prove typed point and pose formats

**Design question** — What should `BevyVoxelPointCloudPipeline<(Point, Pose)>` promise? A host should be able to choose a wider position or a larger rig without paying for it in every vanilla character. A point with a five-bit bone index cannot address 64 bones even if its pose type stores 64 matrices.

### Candidate Rust interface

Use a tuple as a convenient name for an explicitly supported pair. A shorter `PointCloudPipeline` name also suits clouds without voxels or bones. Give the pair responsibility for the GPU contract. Keep runtime choices such as direct versus indirect out of the type parameters. The following is a design sketch with placeholder types.

```rust
use std::marker::PhantomData;

trait CloudLayout: Send + Sync + 'static {
    type Point: PointFormat;
    type Pose: PoseFormat;
    const DESCRIPTOR: LayoutDescriptor;
}

struct PointCloudPipeline<L: CloudLayout>(PhantomData<L>);

impl CloudLayout for (PackedVoxel8, MatrixPose<17>) {
    type Point = PackedVoxel8;
    type Pose = MatrixPose<17>;
    const DESCRIPTOR: LayoutDescriptor = PACKED_17;
}

type Vanilla = PointCloudPipeline<(PackedVoxel8, MatrixPose<17>)>;
type Extended = PointCloudPipeline<(PackedVoxel8, MatrixPose<32>)>;
type StaticCloud = PointCloudPipeline<(PositionColour, NoPose)>;
```

The last two aliases need their own implementations. Avoid an unrestricted blanket implementation for every pair. A downstream crate cannot implement a foreign trait for a tuple of its own types under Rust's orphan rules. Let it define a local marker such as `struct SurveyCloud;` and implement `CloudLayout` for that marker. The associated types then describe its point and pose representations.

| Option | Benefit | Cost |
| --- | --- | --- |
| One fixed GPU format with runtime tags | Few pipelines and simple pooling | Wastes space on small records or adds branching and decoding. |
| Generic pipeline and Bevy systems for every combination | Strong typing throughout | More compiled code, duplicated scheduling and awkward mixed-format views. |
| Typed registration with a shared runtime renderer | Validate approved pairs at registration and batch compatible draws across the scene | Requires an explicit layout registry, binding checks and shader tests. |

**Preferred trial** — Register each layout once and return a typed handle such as `CloudHandle<L>`. Require matching `L::Point` and `L::Pose` inputs before converting to GPU buffers. At extraction, retain a compact layout ID with validated ranges. One render schedule can then process mixed clouds. Specialise pipelines by layout, strategy and relevant view state. Group work by actual bound resources. Keep entity identity and individual pose slots out of the pipeline key.

### Fixtures and checks

| Fixture | What it proves |
| --- | --- |
| Packed voxel + 17 matrices | Preserve the [8-byte record](../../crates/bevy_voxel_anim/src/point_buffer.rs), 1,088-byte pose row, existing images and plugin API. |
| Same point + 32 matrices | Follow [Plan 00020](plan_00020_extended_voxel_rigs.md#pose-table-design). Separate 2,048-byte rows and shader strides. Both tables can own slot zero. |
| Static floating-point positions and colour + `NoPose` | Render a non-RWR cloud without allocating a dummy skeleton, pose buffer or skinning dispatch. |
| Wider point + larger pose | Try a synthetic 64-bone rig with at least six index bits. Compare chunk-local origins with wider positions independently of bone count. |

- [ ] Specify point stride, alignment, packing, colour space, pose addressing, optional bindings and shader decoding in the descriptor. Share decode logic across strategies. Check actual rig indices, buffer lengths and offsets at upload. Rust type bounds alone cannot verify shader layout or input values.
- [ ] Test boundary values, malformed pairs and a CPU/GPU decode round trip. Reject a packed 64-bone pairing. Confirm a wider format never silently truncates or widens the vanilla pages.
- [ ] Render mixed formats in one view. Exercise buffer growth, reload across layouts, eviction, snapshot lifetime and incompatible shader variants. Measure pipeline count, compile time and memory before expanding the supported combinations.

**Checkpoint C** — Compare the typed design with a simpler internal enum. Retain generics only where the fixtures demonstrate safer or easier extension. Decide whether external layouts need custom shaders in the first release.

## Stage 4 — Integrate compute rasterisation

- [ ] Use [Plan 00025](plan_00025_compute_rasterisation.md) for the rasteriser experiments. Compare [separate and fused skinning](plan_00025_compute_rasterisation.md#stage-6--fuse-skinning-and-rasterisation) under the same strategy. Fusing can save the centre buffer. Separate centres can be reused across cameras and paused frames.
- [ ] Verify [Bevy composition](plan_00025_compute_rasterisation.md#stage-9--integrate-with-bevy) per view. Test readable opaque depth, the alternative final depth test, MSAA, outline ties, winning-surface opacity and capture completion. Budget winner and depth storage by viewport and sample count.
- [ ] Select one owner for each view's voxel output before submission. If the rasteriser cannot handle all visible formats or required effects together, prefer a complete compatible billboard view or an explicit error. Defer mixing different rasterisers within one view until depth and overlap are proven.
- [ ] Compare single models, the full grid, dense clouds, heavy occlusion and multiple cameras. Include composition and scratch allocations in the results. Record which cases justify exposing Ultra.

**Checkpoint D** — Decide whether compute rasterisation remains experimental, becomes opt-in or qualifies for an automatic preference. Preserve the lower-cost paths where they remain useful.

## Stage 5 — Decide whether to extract a crate

Coordinate with [Plan 00025, Stage 10](plan_00025_compute_rasterisation.md#stage-10--evaluate-a-reusable-renderer). Start with a private module. Extract only after a second consumer works without RWR dependencies.

| Owner | Responsibilities |
| --- | --- |
| `bevy_voxel_anim` | RWR assets, playback and blending, pose evaluation, animated bounds, model cache, bone colours, snapshots and compatibility with existing hosts. |
| Proposed `bevy_point_cloud_render` | Layout registration, GPU pages and pose storage, instance data, visibility inputs, strategy selection, pipeline specialisation, drawing, rasterisation and composition. |
| Host application | Camera, device preferences, user controls, diagnostics, benchmark policy and export requests. |

- [ ] Define a minimal handoff of validated point ranges, optional poses, transforms, conservative bounds, appearance and lifetimes. Keep animation clocks, RWR stick conventions and discovery out of the renderer. Avoid a per-frame copy of immutable model points.
- [ ] Test the dependency direction with a standalone Bevy example using only the renderer. Show a static cloud and an independently animated non-RWR fixture. Ensure a shared renderer installs its systems once when multiple layout providers register.
- [ ] Audit [public plugin exports](../../crates/bevy_voxel_anim/src/lib.rs), shader asset paths, scheduling sets, resource ownership and capture acknowledgements. Compare an internal module, a private workspace crate and a published API. Document migration and discuss breaking changes separately.

**Checkpoint E** — Choose the smallest boundary that supports the proven use cases. A reusable renderer can remain internal if extraction adds more maintenance than value.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| Planning · Graphics profiles | [6D.5](plan_00018_voxel_rendering.md#6d5--compare-direct-and-indirect-submission) · `5ed8f5a` | User approved the profiles, initial defaults, independent submission, build options, fallback policy and startup-only selection. Implementation and verification remain pending. |
| A · Strategy contract | | |
| B · Billboard selection | | |
| C · Typed layouts | | |
| D · Compute rasterisation | | |
| E · Crate boundary | | |
