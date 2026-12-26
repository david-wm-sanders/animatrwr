# animatrwr — Compute rasterisation for animated point clouds

**Status** — [Stage 0 verified](#0c--verify-parity) · [Stage 1 measured](#stage-1-results) · Checkpoint A approved · [Stage 2 verified](#stage-2-results) · [Stage 3 verified](#stage-3-results) · [Stage 3.5B measured](#35b-results) · [Windows release verified](#windows-release-verification) · [Stage 4C measured](#4c-results) · [4D approved](#4d2-results) · [Stage 5 complete · Checkpoint B approved](#stage-5-results) · [6A verified](#6a-results) · [6B verified](#6b-results) · [6B.5 A retained](#6b5-results) · [6C verified](#6c-results) · [6D measured](#6d-results) · [Checkpoint C approved](#checkpoint-c-decision) · [7A measured](#7a-results) · [7A.5 reviewed](#7a5-results) · [7B reviewed](#7b-results) · [7C reviewed](#7c-results) · [Stage 7 verified](#stage-7-verification-and-handover) · [Plan 33 · Checkpoint E approved](archive/plan_00033_screen_space_outlines.md#stage-10-results)

Use **10 million animated points at 60 FPS** as a stress test to expose bottlenecks. Choose production behaviour for typical gameplay, where we expect substantially fewer visible points. Weigh readability, effects, frame-time stability and memory on representative scenes. An outline style can justify a higher cost there even if it misses the stress target.

**Next · [Plan 18 · Parallel CPU poses](plan_00018_voxel_rendering.md#establish-the-cpu-reference)** — Keep the [8D rasteriser](#8d-review-setup) fixed while testing Bevy `par_iter_mut()`. Cap stress tests at 10 million points. Retain [unsorted packed B](#8d6b-results) and [ordinary block-relative headers without an empty-list branch](#empty-list-check). Defer shared candidate caching. Keep Enhanced for selective effects and Classic as the fallback and sharpness reference.

## Progress

| Stage | Deliverable | Review |
| --- | --- | --- |
| 0 | [Modular shader foundations](#stage-0--modular-shader-foundations) | [0A verified](#0a-results) · [0B verified](#0b-results) · [0C approved](#0c--verify-parity) |
| 1 | [Measure visibility and define the workload](#stage-1--measure-visibility-and-define-the-workload) | [Measured](#stage-1-results) · [Outline handover](archive/plan_00033_screen_space_outlines.md#handover-to-compute-rasterisation) · A approved |
| 2 | [Build a minimal compute rasteriser](#stage-2--build-a-minimal-compute-rasteriser) | [Verified on Vulkan and DX12](#stage-2-results) |
| 3 | [Resolve depth and contention](#stage-3--resolve-depth-and-contention) | [Packed 64-bit selection approved](#stage-3-results) |
| 3.5 | [Test static DXC and repeat the GPU profile](#stage-35--test-static-dxc-and-repeat-the-gpu-profile) | [3.5A verified](#35a-results) · [3.5B measured](#35b-results) · [Windows release verified](#windows-release-verification) |
| 4 | [Match billboard coverage and MSAA](#stage-4--match-billboard-coverage-and-msaa) | [4A and 4B verified](#4a-and-4b-results) · [4C measured](#4c-results) |
| 4D | [Compact tile lists](#stage-4d--compact-tile-lists) | [A · Flat lists](#4d1--a--flat-compact-lists) · [A accepted](#4d1-results) · [E · Two levels](#4d2--e--two-level-spatial-binning) · [E approved](#4d2-results) |
| 4E | [Analytical coverage](#stage-4e--analytical-coverage-for-screen-aligned-billboards) | Deferred · Future research |
| 5 | [Restore outlines and surface opacity](#stage-5--restore-outlines-and-surface-opacity) | [Baseline verified](#stage-5-results) · [Capsule verified](#stage-5-follow-up--capsule-fade) · B approved |
| 6 | [Fuse skinning and rasterisation](#stage-6--fuse-skinning-and-rasterisation) | [Checkpoint C approved](#checkpoint-c-decision) |
| 6A | [Audit allocations and establish the staged baseline](#6a--audit-allocations-and-establish-the-staged-baseline) | [Verified](#6a-results) |
| 6B | [Remove the posed centre buffer](#6b--remove-the-posed-centre-buffer) | [Verified](#6b-results) |
| 6B.5 | [Evaluate per-point effects during projection](#6b5--evaluate-per-point-effects-during-projection) | [A retained](#6b5-results) · B deferred |
| 6C | [Verify surface and image parity](#6c--verify-surface-and-image-parity) | [Verified](#6c-results) |
| 6D | [Benchmark staged and fused rendering](#6d--benchmark-staged-and-fused-rendering) | [Measured](#6d-results) |
| 6E | [Test local sharing and selective caching](#6e--test-local-sharing-and-selective-caching) | Deferred after 6D |
| 6F | [Select the architecture](#6f--select-the-architecture) | [Approved](#checkpoint-c-decision) |
| 7 | [Cull and cluster points](#stage-7--cull-and-cluster-points) | [Verified](#stage-7-verification-results) · [Stage 8 handover](#stage-8-handover) |
| 7A | [Cull whole characters](#7a--cull-whole-characters) | [Measured](#7a-results) |
| 7A.5 | [Coarse CPU culling and GPU refinement](#7a5--coarse-cpu-culling-and-gpu-refinement) | [Reviewed · Retain posed boxes](#7a5-results) |
| 7B | [Cull individual bones](#7b--cull-individual-bones) | [Reviewed · Keep 7A](#7b-results) |
| 7C | [Group nearby points within each bone](#7c--group-nearby-points-within-each-bone) | [Reviewed · Keep 7A](#7c-results) |
| 7D | [Test hierarchical depth rejection](#7d--test-hierarchical-depth-rejection) | [Reviewed · Keep 7A and exact sample tests](#7d-results) |
| 7E | [Explore distance-based reduction](#7e--explore-distance-based-reduction) | Deferred · Reduced detail |
| 8 | [Scale to millions of points](#stage-8--scale-to-millions-of-points) | In progress · D |
| 8A | [Budget memory and define workloads](#8a--budget-memory-and-define-workloads) | [Reviewed](#8a-results) · Pilot approved |
| 8B | [Compare workloads at one million points](#8b--compare-workloads-at-one-million-points) | Complete |
| 8B.1 | [Store independent tiled winners](#8b1--store-independent-tiled-winners) | [Verified](#8b1-results) |
| 8B.2 | [Verify composition across pages](#8b2--verify-composition-across-pages) | [Verified](#8b2-results) |
| 8B.3 | [Generate and animate matched workloads](#8b3--generate-and-animate-matched-workloads) | [Verified on CPU](#8b3-results) |
| 8B.4 | [Measure one million points](#8b4--measure-one-million-points) | [Measured](#8b4-results) |
| 8B.5 | [Review before scaling](#8b5--review-before-scaling) | [Reviewed](#8b5-results) |
| 8B.6 | [Isolate projection overhead](#8b6--isolate-projection-overhead) | [8B.6a](#8b6a-results) · [8B.6b](#8b6b-results) · [8B.6c approved](#8b6c-results) |
| 8C | [Scale through ten million points](#8c--scale-through-ten-million-points) | [Measured through ten million](#8c-results) |
| 8D | [Investigate measured bottlenecks](#8d--investigate-measured-bottlenecks) | [Strategy approved](#8d-review-results) |
| 8D.1 | [Measure wasted work](#8d1--measure-wasted-work) | [Measured](#8d1-results) |
| 8D.2 | [A · Traverse once per pixel](#8d2--a--traverse-once-per-pixel) | [Measured](#8d2-results) |
| 8D.3 | [B · Distribute candidates across threads](#8d3--b--distribute-candidates-across-threads) | [Packed B approved](#8d3-results) |
| 8D.3.5 | [Profile binning and CPU poses](#8d35--profile-binning-and-cpu-poses) | [Measured](#8d35-results) |
| 8D.3.5B | [Improve skinning work distribution](#8d35b--improve-skinning-work-distribution) | [2,048 approved](#8d35b-results) |
| 8D.3.6 | [Measure main-only rasterisation and outlines](#8d36--measure-main-only-rasterisation-and-outlines) | [Standard approved](#8d36-results) |
| 8D.3.7 | [Restrict contour dispatch](#8d37--restrict-contour-dispatch) | [A approved](#8d37a-results) · [B approved](#8d37b-results) |
| 8D · Binning | [Binning experiments](#binning-experiments) | [Wave strategy approved for research](archive/plan_00038_subgroup_and_wave_research.md#checkpoint-c-recommendation) · Alternatives conditional |
| 8D.4 | [E · Reduce tile size](#8d4--e--reduce-tile-size) | [Measured](#8d4a-results) · [Global measured](#8d4b-results) · [Local measured](#8d4c-results) · [Adaptive measured](#8d4d-results) |
| 8D.5 | [C · Visit nearer depths first](#8d5--c--visit-nearer-depths-first) | [Measured](#8d5-results) · recommend unsorted |
| 8D.6 | [D · Reject hidden regions within a character](#8d6--d--reject-hidden-regions-within-a-character) | [Portable measured](#8d6a-results) · [Waves measured](#8d6b-results) |
| 8D.7 | [F · Cache candidate batches](#8d7--f--cache-candidate-batches) | Deferred |
| 8D review | [DX12 partial-grid shading](#dx12-partial-grid-shading) and [bottleneck review](#8d-review) | [DX12 measured](#dx12-offset-results) · [Header decision approved](#empty-list-check) · [Measured](#8d-review-results) |
| 8E | [Probe higher tiers where safe](#8e--probe-higher-tiers-where-safe) | Deferred above 10 million points |
| 8F | [Verify and review](#8f--verify-and-review) | After CPU pose review · D |
| 9 | [Integrate with Bevy](#stage-9--integrate-with-bevy) | Conditional |
| 10 | [Evaluate a reusable renderer](#stage-10--evaluate-a-reusable-renderer) | Conditional · E |

Pause at each lettered checkpoint. Record the evidence and adjust the remaining experiments together. Keep prototypes under `experiments/` and rebuildable results under `target/compute-rasterisation/<revision>/`. Keep the existing renderer available throughout.

## Relationship to Plan 00018

- [Plan 33](archive/plan_00033_screen_space_outlines.md#stage-10-results) retained Classic as the default and fallback. Use its two layers as the hardware baseline. Revisit Standard and Enhanced once the compute path can supply per-character surfaces. Keep the same shading and composition when comparing rasterisers.
- Reuse [compute skinning](plan_00018_voxel_rendering.md#7b3--measure-and-review), [runtime selection](plan_00027_point_cloud_render_strategies.md#stage-1--define-the-strategy-contract) and [submission research](plan_00018_voxel_rendering.md#stage-7a--gpu-built-indirect-commands-and-counts). Preserve [conventional rendering on less capable hardware](plan_00018_voxel_rendering.md#hardware-coverage-and-fallback). The compute prototype can start with CPU-visible characters and needs no multi-draw support.

- Share one [7C.1 visibility audit](plan_00018_voxel_rendering.md#7c1--measure-which-voxels-contribute) with Stage 1. Use [7C.2](plan_00018_voxel_rendering.md#7c2--compare-compute-visibility-paths) for the hybrid alternative that draws surviving billboards. This plan develops the path that colours winning samples directly. Link results across plans instead of repeating runs.
- Keep [6C direct billboards](plan_00018_voxel_rendering.md#6c4d--compare-and-decide) as the production image and timing control. Use [7B.2](plan_00018_voxel_rendering.md#7b2--skin-once-and-reuse-both-layers) to isolate the cost of replacing billboard expansion with compute. [High](plan_00027_point_cloud_render_strategies.md#opt-in-high) keeps possible contributors for hardware rasterisation. Ultra must resolve the actual winning samples in compute. Compare at matched camera distances and record whether High compacted, reused or bypassed. Evaluate Ultra independently of indirect submission.

## Two ways to reach the same image

```mermaid
flowchart TD
    A[Packed points and CPU-evaluated pose tables] --> B[Eligible character slots]
    B --> C[Skin once across views]
    C --> D[Store posed centres]
    D --> E[Project and rasterise per view]
    B --> F[Skin, project and rasterise per view in one shader]
    E --> G[Per-sample depth and winning ID]
    F --> G
    G --> H[Look up colour and apply surface effects]
    H --> I[Composite colour and depth into the camera view]
```

The branches are alternatives. Both retain the [8-byte source record](../../crates/bevy_voxel_anim/src/point_buffer.rs), pooled model data, character transforms and pose slots. The fused path can still require separate passes to clear buffers, resolve ties, shade winners and composite with Bevy.

**Recommendation** — Start with separate skinning and rasterisation dispatches for a reference that exposes the intermediate positions. Share shader functions for unpacking, single-bone skinning, projection, footprint coverage and depth competition. Test fusion by changing where those functions run and how they exchange data. Keep the same animation inputs and shading rules in both variants.

## Stage 0 — Modular shader foundations

Use WESL imports to share the maths between the Classic hardware renderer, standalone compute trials and the [fused experiment](#stage-6--fuse-skinning-and-rasterisation). Keep the existing two-layer output as the control. Changing where a calculation runs should leave its inputs and arithmetic easy to compare.

### 0A — Prove imports on both paths

- [x] Record the current shader entry points, Rust layouts, feature flags and reference hashes before moving any code. Trace the [Bevy skinning pipeline](../../crates/bevy_voxel_anim/src/render/skinning/dispatch.rs) and the [raw wgpu visibility trial](../../crates/bevy_voxel_anim/src/render/diagnostics/visibility.rs).
- [x] Start with one shared packed-point decoder under `crates/bevy_voxel_anim/src/shaders/`. Register it with Bevy’s `load_shader_library!` in [render setup](../../crates/bevy_voxel_anim/src/render.rs). Verify imports through the native shader cache, including tests that install shaders manually and the embedded asset path without a render world.
- [x] Compile a standalone compute entry point importing that same file. Prefer a small test helper using the workspace’s resolved WESL version to emit WGSL for raw wgpu. Consider build-time compilation for fixed variants if runtime resolution proves awkward. Confirm missing imports identify the offending module. Keep compilation outside measured dispatches.

#### 0A baseline · `96844b7`

- [Point upload](../../crates/bevy_voxel_anim/src/point_buffer.rs) packs biased XYZ (9 bits each, −256…255) and a 5-bit bone index into word zero. Word one holds linear RGBA8. [Classic](../../crates/bevy_voxel_anim/src/skinned_billboard.wesl) uses `vertex` with `fragment` or `surface_fragment`. The unposed variant decodes the word in `skin`. `POSED_CENTRES` selects stored centres and `COMPACTED_POINTS` adds the remap.
- [Bevy dispatch](../../crates/bevy_voxel_anim/src/render/skinning/dispatch.rs) queues `skin_centres` through the shader cache. Group 0 binds 8-byte points, 17-matrix pose rows (1,088 bytes), 16-byte jobs and 16-byte posed centres. `MASKED_SKINNING` adds a slot to each job (20 bytes) and binding 4 for visibility words. Each 128-lane group processes one job.
- [Visibility](../../crates/bevy_voxel_anim/src/render/diagnostics/visibility.rs) concatenates `job.wgsl`, `projection.wgsl` and `visible.wgsl` into a raw `visible` pipeline. Group 0 binds a 144-byte camera, 64-byte character rows, centres, separate 20-byte visibility jobs and atomic scratch. Two dispatches use `VISIBILITY_CUTOFF_PX` and `COUNT_WORK` overrides. The `visibility-probe` feature enables offline probes. Leave this independent control intact for 0A.

SHA-256 of committed bytes (LF) before extraction, checked against the normalised working files. The manifests retain individual capture hashes.

| Input | SHA-256 |
| --- | --- |
| `skin_centres.wesl` | `0745841550bfe8cf4a3dbaf1797850af22d5edc7d0f6cd6896d1c3b9023fe3ab` |
| `skinned_billboard.wesl` | `ab176be21f2b200b3aa9ff31822144ca4eac3ec071f68e991124adc56f216fa9` |
| [Classic and main-only pairs](ref/plan_00033_1c.csv) | `3ae15983b9172bce1c224534df1292a866ec852d211f8f505031db900b48e308` |
| [Hardware ownership maps](ref/plan_00033_2c.csv) | `e0215e67bba7e2bc4afd89686e1a18a80ca002d61e245b99da2b83ac4d9ca828` |

#### 0A results

**Approved.** Keep Bevy’s shader cache for the renderer and a test-only WESL virtual resolver for raw wgpu trials. Both compiled the same [skinning entry point](../../crates/bevy_voxel_anim/src/skin_centres.wesl) and [position and bone decoder](../../crates/bevy_voxel_anim/src/shaders/formats/voxel8.wesl). No build script or generated shader files were needed. Before sharing the decoder with Classic in 0B, register the library for vertex-only renderers too.

- Compute paths use `load_shader_library!`. [Asset-only hosts](../../crates/bevy_voxel_anim/tests/playback.rs) embed both files without requesting a shader before its loader exists. [Manual cache tests](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests.rs) register separate handles for the library and entry point.
- The [standalone test](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone.rs) uses the existing WESL 0.6.0 as a dev dependency. It validates both layouts with Naga and checks that a missing import names `bevy_voxel_anim::shaders::formats::voxel8`. Its unmasked GPU dispatch decoded (−256, 255, −1) with bone 16 and returned (−253, 251, 4, 1) after translation. Bevy dispatched both masked and unmasked jobs.
- Base `96844b7` plus 0A. `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe --test playback --lib` passed 189 library and 14 playback tests with 107 ignored. Run the release library executable with `--ignored --test-threads=1 render::skinning::dispatch::tests:: startup_only_installs_requested_render_resources` and `WGPU_BACKEND` set to `vulkan` then `dx12`. Four tests passed per backend. Formatting and the default release library check passed. Focused release Clippy completed with the same 44 existing warnings as Plan 33.
- [Plan 33 audit procedure](archive/plan_00033_screen_space_outlines.md#stage-2-reproduction), Vulkan, RTX 5070 Ti 617.42, 4× MSAA, `near`, heights 387 then 600. Both supervised runs recovered with peak growth of 221 and 214 MiB. The 800 × 600 coverage map matched the approved SHA-256 `a1036ddc1eb05e980604405274c0c8db9ba6951a0506b217ad92265a3cd50324`. Local evidence is under `target/compute-rasterisation/96844b7/wesl-near-*/`. The broader two-backend image comparison remains in 0C.

### 0B — Share the calculations

**Approved type strategy.** Use named records for GPU data and single-field structs selectively for IDs or offsets that are easy to confuse. Keep ordinary arithmetic in primitive types.

- [x] Move the two-word record into `formats/voxel8.wesl`. Import it in billboard, centre skinning and surface composition. Give the decoders the typed point and use named fields. Check whether skinning still reads only the position and bone word.
- [x] Use `VoxelPoint8` for the packed Rust and WESL records, with the suffix explicitly denoting bytes per point. Keep the public [asset-level VoxelPoint](../../crates/bevy_rwr_assets/src/lib.rs) unchanged. Keep the same name in the layout sketch in [Plan 27](plan_00027_point_cloud_render_strategies.md#candidate-rust-interface).
- [x] Evaluate deriving `ShaderType` for the packed Rust record in place of `UVec2` binding declarations. Verify field offsets 0 and 4, alignment and 8-byte storage array stride against the shader.
- [x] Trial a distinct character slot and pose slot where both appear in a masked skinning job. Verify that swapping them fails shader validation and that the 20-byte job layout survives. Extend the pattern to local point indices and pooled offsets only where it prevents a concrete mix-up.

Introduce modules as a second caller needs them. Keep buffer bindings, address calculations, job formats and entry points with their pipelines. Pass values explicitly to shared functions so a standalone shader can use them without Bevy’s view bindings.

| Proposed module | Responsibility | First comparison |
| --- | --- | --- |
| `formats/voxel8.wesl` | Decode biased 9-bit XYZ, the 5-bit bone index and linear RGBA | [Vertex skinning](../../crates/bevy_voxel_anim/src/skinned_billboard.wesl) and [compute skinning](../../crates/bevy_voxel_anim/src/skin_centres.wesl) |
| `animation/skinning.wesl` | Transform a decoded position with the selected bone matrix | Vertex versus staged centres, then fused skinning in Stage 6 |
| `common/colour.wesl` | Share the bone palette and colour selection | [Surface composite](../../crates/bevy_voxel_anim/src/surface_composite.wesl) and [standalone winner decoding](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/compact.rs) |
| `common/projection.wesl`, `coverage.wesl`, `depth.wesl` | Project corners, evaluate sample coverage and compare reverse depths | [Visibility maths](../../crates/bevy_voxel_anim/src/render/diagnostics/projection.wgsl) and the Stage 1 audit |

- [x] Move the shared calculations incrementally. Replace the palette source slicing in `compact.rs` and shader concatenation on the pilot path with imports. Preserve historical experiments outside the pilot.
- [x] Keep Classic’s point stride, pose slots, layer numbering, sample positions and depth bias unchanged. Keep the independent hardware comparison and CPU expectations separate from the helpers under test.
- [x] Prefer explicit imports and small entry points. Reserve `@if` for meaningful pipeline variants such as masked skinning. Document module paths, registration, binding ownership and how to add a variant in the [renderer guide](../../crates/bevy_voxel_anim/docs/render-architecture.md). Defer generic Rust layout registration to [Plan 27 · Stage 3](plan_00027_point_cloud_render_strategies.md#stage-3--prove-typed-point-and-pose-formats).

#### 0B results

Base `d209fe0` plus working changes. [Rust](../../crates/bevy_voxel_anim/src/point_buffer.rs) and [WESL](../../crates/bevy_voxel_anim/src/shaders/formats/voxel8.wesl) use `VoxelPoint8` for the packed record. The public asset type stays `VoxelPoint`. The two words are at offsets 0 and 4, with 4-byte alignment and 8-byte array stride. The job stride remains 16 bytes unmasked and 20 bytes masked. The [standalone test](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone.rs) checks the generated layouts and rejects a pose slot passed to the character visibility lookup. No further index wrappers were needed.

- The [compute kernel](../../crates/bevy_voxel_anim/src/skin_centres.wesl) reads only `position_and_bone` in source and supplies zero for the unused colour. Actual memory transactions depend on the driver. Vertex and compute skinning import the same rigid transform. Billboard and surface composition share the palette and keep their original RGBA rounding.
- The Bevy and raw skinning pilots resolve WESL imports. The older WGSL compositor trials still join their own entry points to the complete [colour module](../../crates/bevy_voxel_anim/src/shaders/common/colour.wesl). They no longer extract text from the billboard shader. Keep the hardware projection and CPU expectations independent. Introduce shared projection, coverage and depth modules when the Stage 1 audit supplies another caller.
- `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe --lib --test playback` passed 190 library and 14 playback tests, 107 ignored. The 0A GPU filters plus `render::surface::tests::composite::` passed seven tests per backend on Vulkan and DX12. The compositor tests ran directly as unit tests. The supervisor rejected an initial Vulkan invocation for a missing benchmark handshake after the tests passed and memory recovered.
- Both supervised Vulkan coverage runs recovered, with peak growth of 223 MiB each. The 513 × 387 and 800 × 600 hashes matched 0A, including the approved Plan 33 map at 600. Evidence is under `target/compute-rasterisation/d209fe0/wesl-near-*/`. Formatting and the default release library check passed. Focused release Clippy reported the same 44 existing warnings. The full backend and image matrix remains in 0C.

### 0C — Verify parity

- [x] Parse and validate the generated WGSL with Naga. Exercise the actual Bevy pipelines and raw wgpu bindings for each affected variant. Cover masked and unmasked jobs, vertex and posed centres, normal and bone colours, and main and outline layers.
- [x] Check packed coordinate limits, bone extraction, palette values, transformed centres, projected corners and depth ties against independent fixtures. Include the [DX12 threshold case](archive/plan_00033_screen_space_outlines.md#matched-opaque-controls).
- [x] Use the [hash-first workflow](../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) with matched [Plan 33 controls](archive/plan_00033_screen_space_outlines.md#handover-to-compute-rasterisation). Compare representative Vulkan and DX12 captures under the [GPU harness](archive/plan_00036_gpu_benchmark_harness.md#review-log). Record the revision, variants, commands and any differences before changing a baseline.

#### 0C comparisons · `09708fa`

RTX 5070 Ti, driver 617.42, 4× MSAA, 274 vanilla characters. Used the release `--features visibility-probe` library test executables for `animatrwr` and `bevy_voxel_anim`. The [Plan 33 image](ref/plan_00033_1c.csv) and [coverage](ref/plan_00033_2c.csv) reference hashes matched the 0A inventory. No baseline changed. All 26 supervised runs recovered. Evidence is under `target/compute-rasterisation/09708fa/`.

| Check per backend | Vulkan | DX12 |
| --- | --- | --- |
| [Classic and main-only](archive/plan_00033_screen_space_outlines.md#stage-1-reproduction) · 36 views × 2 layer modes × 2 sizes | 144/144 exact | 144/144 exact |
| [Coverage](archive/plan_00033_screen_space_outlines.md#stage-2-reproduction) · near, tie, wall, pair at 600 and full, partial at 1080 | 6/6 exact | 6/6 exact |
| [Full-grid threshold](archive/plan_00033_screen_space_outlines.md#matched-opaque-controls) · 1080p, three methods × 8,294,400 lanes | 0 rejected | 0 rejected |

Run `hardware_outlines` with `RWR_CAMERA_PASS=visual`, `RWR_OUTLINE_MODE=reference|main` and `RWR_OUTLINE_HEIGHT=600|1080`. Compare raw RGBA by view name against the two columns in 1C. For `outline_surface_trial` use `RWR_CAMERA_HDR=1` and `RWR_OUTLINE_PASS=audit|decision`. Start each pass with a 513 × 387 near pilot. Both pilot maps matched 0B. The full-grid decision check includes draw 44 at (952, 832), lane 0. Both backends reproduced 71,344 internal, 148,202 external and 219,546 combined samples with maximum error 0.5 byte. Keep the original 1.1-byte limit.

#### 0C independent checks

- [Raw wgpu](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone.rs) dispatched both Naga-validated layouts. The masked fixture uses pose 0 for characters 32 and 33. Only bit 33 is set. The first output stayed zero and the second matched the expected bone-16 translation of (−256, 255, −1). The unmasked job wrote the same second centre.
- [Bevy projection and colour](../../crates/bevy_voxel_anim/src/render/surface/tests/composite.rs) checked every pixel of a 256 × 256 image against two projected squares, 12 px inside 16 px. The tip moved from (128, 96) to (144, 112). Vertex and compute skinning preserved the authored and bone colours, black outline and empty exterior. Surface composition also passed the bone-colour check. The first fixture expected 188 for the model’s green channel. The [loader](../../crates/bevy_rwr_assets/src/model.rs) reads sRGB, so 0.5 should round to 128. Only the fixture changed. All 17 palette entries and the mode bit matched the source at `96844b7`. The installed animation XML hash matched [1A](ref/plan_00033_1a.json).
- Repeated the 0B release suite with the new tests. 190 library and 14 playback tests passed, 108 ignored by default. Run the plugin test executable with `--ignored --test-threads=1 render::skinning::dispatch::tests:: startup_only_installs_requested_render_resources render::surface::tests::composite:: selected_instance_owns_samples_even_at_zero_alpha`. Nine passed on Vulkan and nine on DX12, including depth ties. `cargo fmt --all --check` passed. `cargo clippy --release --locked -p bevy_voxel_anim --features visibility-probe --lib --tests --no-deps` reported the existing 44 warnings.
- Recommend retaining Bevy’s shader cache and the test-only virtual resolver. No production changes were needed in 0C. These are correctness checks on one adapter. They do not establish performance or portability to other devices.

**Stage 0 review** — Confirm that both compilation paths consume the same source and preserve the reference output. Resolve unexplained changes before measuring visibility. Review the module boundaries and compilation approach together. Checkpoint A remains the workload review after Stage 1.

## Stage 1 — Measure visibility and define the workload

- [x] Import the [Plan 33 references](archive/plan_00033_screen_space_outlines.md#handover-to-compute-rasterisation). Check the revision, scene, pose, projection, backend, sample layout and hashes before reusing results. Repeat only missing or changed controls. Keep the original two-layer images and main-only hardware winners separately.
- [x] Capture the full vanilla grid, a partial grid and a close-up character. Record the installed roster before comparing runs. [Plan 33](archive/plan_00033_screen_space_outlines.md#integration-checks-and-limits) measured 274 characters and 577,013 points. The earlier 266-character grid had 562,442 bound points. Fix clip, time, camera, resolution, sample count and device. Include overlapping limbs, identical models in different poses and an empty view.
- [x] Record final sample ownership with integer IDs in the reference renderer. Distinguish character, local point and main or outline layer. Count fully hidden points separately from clipped points and those covering no samples. Measure footprint sizes, overdraw and changes between frames.
- [x] Define the scale target before tuning. Start with 1920 × 1080, 4× MSAA, both layers, all character bounds in view, independent playback and no point reduction. Retain 800 × 600 for historical LAB BENCH comparisons. Record actual point coverage in both.

**Controls.** Reuse the [verified 0C captures](#0c--verify-parity) for the Plan 33 cameras and poses. Their RGBA images and classification maps cannot recover every individual sample ID. Capture that missing evidence separately, retaining both layers and main only. [Plan 18 · 7C.1](plan_00018_voxel_rendering.md#7c1--measure-which-voxels-contribute) used the older 266-character roster. Compare its method only. The scale target is 1920 × 1080 at 4× MSAA, with 800 × 600 as a historical size, all points, independent animation clocks and the entire current grid visible.

**Pilot correction.** The first 800 × 600 attempt confirmed 274 models and 577,013 points. The supervisor rejected a timing-only memory boundary before readback and reported successful recovery. Use ordinary admission for each untimed capture.

### Stage 1 results

**The partial grid covers 6.90× as many samples before depth testing as the full grid at 1080p.** The full grid tests point throughput and subpixel coverage. The partial grid tests footprint cost and overlapping characters. A single near agent also generates 3.21× the full grid’s hits. These are counts of covered lanes, not shader invocation counts or predicted speedups.

[All counts and hashes](ref/plan_00025_workload.csv) · [Capture and analysis commands](../../tools/voxel-visibility/README.md#measure-plan-25-hardware-coverage) · [Fixture](../../src/plugins/viewer/tests/offscreen/colour/outlines/workload.rs)

| Height · scene | Points submitted | Winners | Fully hidden | Clipped | No sample | Main width p10 / p50 / p90 (px) | Hits before depth | Overdraw |
| --- | ---: | ---: | ---: | ---: | ---: | --- | ---: | ---: |
| 600 · near | 2,009 | 776 (38.63%) | 1,233 | 0 | 0 | 12.47 / 14.26 / 15.30 | 4.23 M | 19.62× |
| 600 · full | 577,013 | 50,436 (8.74%) | 493,277 | 0 | 33,300 | 0.41 / 0.46 / 0.53 | 1.32 M | 24.81× |
| 600 · partial | 369,437 | 89,000 (24.09%) | 241,973 | 38,366 | 98 | 1.04 / 1.30 / 1.95 | 7.18 M | 22.24× |
| 1080 · near | 2,009 | 786 (39.12%) | 1,223 | 0 | 0 | 22.45 / 25.67 / 27.55 | 13.71 M | 19.63× |
| 1080 · full | 577,013 | 109,310 (18.94%) | 467,703 | 0 | 0 | 0.74 / 0.83 / 0.96 | 4.28 M | 24.81× |
| 1080 · partial | 436,478 | 124,927 (28.62%) | 275,040 | 36,465 | 46 | 1.90 / 2.45 / 3.55 | 29.52 M | 21.90× |

**What counts.** Each point appears in one category. A winner owns any sample on either layer. Hidden points touched at least one sample and lost them all. CPU projection separates points whose entire outline lies outside the viewport from those inside but missing all four sample positions. Every submitted centre was within the depth interval. Widths include all points intersecting the viewport. Overdraw divides both layers’ pre-depth hits by occupied lanes. At 1080p, 96.48% of full-grid main widths were below 1 px. The full grid occupied only 2.08% of the viewport’s lanes, versus 16.25% for partial.

**Independent playback.** Keep 274 characters in view. Give each a distinct phase by catalogue index in the 0.9 s running loop, then advance by 1/30 s of playback at authored speed 1.6. Compare exact owner IDs with slots held fixed, including background transitions.

| Height | Winners before → after | Points gained / lost | Changed lanes |
| --- | --- | --- | --- |
| 600 | 50,919 → 51,177 | 28,346 / 28,088 | 53,333 |
| 1080 | 111,400 → 111,918 | 26,903 / 26,385 | 173,119 |

A nearly stable total hides substantial turnover. At 1080p, 23.68% of the first frame’s winning points lost all ownership in one step. Keep both instants. The paused near repeat reproduced the IDs, depth bits, point counts and draw table exactly. Both copies of `soldier_agent_female` won samples at 0.1 and 0.35 s in the overlapping pair. The empty control submitted zero draws and produced one uniform clear colour at both sizes.

**Cross-check with Plan 33.** Reconstruct the [three classification bits](archive/plan_00033_screen_space_outlines.md#stage-2-reproduction) from the Classic and main-only planes. Near and full matched the archived hashes at both sizes. Partial differed as expected for overlapping characters. [Plan 33](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/audit.rs) counted main coverage independently per character. One global opaque winner per lane removes 829 duplicate main hits at 600 and 6,767 at 1080. Preserve both references. The global result alone cannot validate transparency. In the 1080p full grid, 8,175 points won exclusively on the outline layer. Removing outlines lost 7,786 distinct points and exposed 5,215 others.

**Reproduction.** Base `4323330` plus diagnostic changes, RTX 5070 Ti, Vulkan 617.42, 4× MSAA. The [probe](../../crates/bevy_voxel_anim/src/render/diagnostics/probe/replay.rs) replays the original direct indexed draws without compute visibility or compaction. A coverage pass counts hardware samples per point and layer. Reverse-Z `GreaterEqual` chooses the final IDs and depths. The actor table disambiguates repeated models. Retain the Plan 33 running pose at clip time 0.35 s, 45° vertical FOV, target (0, 27.5, 0), near distance 82, grid offset (0.65, 0.8, 0.65) × 1933.75 and partial at 30% of that offset. The crossed-limb view uses Plan 33’s 0.1 s pose. The installed vanilla catalogue held 560 clips, 274 characters and 577,013 points. Partial submitted 181 and 211 characters respectively.

The two serial runs under `target/compute-rasterisation/4323330/workload-run2-{600,1080}/` recovered after peak growth of 488 and 490 MiB. Budget 4,096 MiB, resize allowance 512 MiB, reserve 2,048 MiB. The [summary](../../tools/voxel-visibility/workload.py) checks every non-empty owner against hardware coverage and verifies depths, repeats, independent phases and the two-layer comparison. The first pilot interruption is recorded above. No frame timing or 4K results are claimed.

**Verification.** The release `visibility-probe` tests passed 167 application library, 190 plugin library and 14 playback checks. The application suite exposed a stale [Photographrwr palette test](../../src/plugins/photographrwr/sticks.rs) referencing the pre-0B billboard source. It now checks the shared colour module. No rendering code changed for that fix. Formatting, the default plugin release check and focused release Clippy completed. Existing warnings remain. Checked all 22 CSV rows for point conservation and rejected a synthetic main-only hit outside Classic coverage.

**Approved suite.** Start Stage 2 with an empty image and a single hand-checked sample, then the near agent. Use the same-model pair for instance addressing and retain the crossed pose for depth ordering. For later coverage checks, retain full and partial at both sizes, the two independent frames, and the Plan 33 wall, tie and DX12 threshold cases. Use independent 1080p full as the scale target and partial as a separate stress case.

**Checkpoint A** — Review the visible fraction and footprint distribution. Choose representative scenes for a reference image suite. A high hidden fraction alone cannot predict a speedup.

## Stage 2 — Build a minimal compute rasteriser

- [x] Start offscreen with one camera, one posed character and one sample per pixel. Read [7B.2 centres](../../crates/bevy_voxel_anim/src/render/skinning/dispatch.rs), apply the world and camera transforms and project a single sample per point. Reject invalid, behind-camera and out-of-viewport projections before addressing memory.
- [x] Write a winning ID and depth, then fetch the source colour in a separate pass. Reserve an empty value. Verify repeated models, multiple point pages, bone colours and independent character transforms on small deterministic fixtures.
- [x] Compare against a hand-checked single-pixel fixture first. Expand to real footprints in Stage 4 before judging visual quality or production performance.

### Stage 2 results

**Method.** Base `57d9b94` plus the Stage 2 test code. The [standalone rasteriser](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster.wesl) consumes the GPU buffer written by the existing [skinning kernel](../../crates/bevy_voxel_anim/src/skin_centres.wesl). Each draw supplies a page slice, pose and world transform. All draws finish reverse-Z depth selection before the ID pass. Only matching depths can claim a pixel. The third pass uses the winner’s page and point to write linear RGBA8 or the bone palette colour. Only the finished 12-byte pixels return to the CPU.

The ID is one plus the posed centre index, unique across these instances even if two use the same source points. Zero means empty. Later centres provisionally win exact depth ties. Stage 3 must check this against hardware ordering and measure contention. Each point contributes at most one pixel. The viewer and hardware control are unchanged.

**Checks.** The [offscreen tests](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster.rs) ran on an RTX 5070 Ti with both Vulkan and DX12. An empty 8 × 6 image stayed clear. Skinning (−1, 0, 0) to (0, 0, 0.5) lit only column 4, row 3 with ID 1, depth 0.5 and white. The boundary fixture included the top-left corner and rejected invalid, behind-camera, clipped and right/bottom edge points. A shared model at two transforms and a second page produced the three expected colours. A later, farther point lost to the nearer one.

The near agent used Stage 1’s `soldier_agent_female`, `running` at 0.35 s, 2,009 points, distance 82 and vertical FOV 45°. Both backends matched the serial CPU depth buffer on every ID and colour, including the background. The hashes cover each pixel’s little-endian ID and packed colour in row order. Depth is compared separately in floating-point steps (ULP).

| Size | Occupied pixels | Maximum depth difference | BLAKE3 on both backends |
| --- | ---: | ---: | --- |
| 800 × 600 | 1,916 | 2 ULP | `20f1afd94215296281506d667c579702e492e612d2c6c5727a7f65ef72107ccb` |
| 1920 × 1080 | 1,966 | 2 ULP | `c5a4d5682bae8314b8df9227f375b8a330623891feed3b96d9ba5a641204caf3` |

**Reproduce.** Set `RWR_DIR` to the game installation and `WGPU_BACKEND` to `vulkan` or `dx12`. Run each backend separately. The four GPU checks are opt-in. The WESL layout check runs without a device.

```powershell
cargo test --release --locked -p bevy_voxel_anim --features visibility-probe --lib standalone::raster:: -- --ignored --nocapture --test-threads=1 --skip profile_
```

The release suite passed 191 plugin and 14 playback checks. All four raster tests and the existing standalone skinning check passed on each backend. Formatting passed. Focused release Clippy reported existing warnings only. Billboard coverage and performance remain open.

## Stage 3 — Resolve depth and contention

- [x] Match reverse-Z and the [current depth comparison](../../crates/bevy_voxel_anim/src/render.rs). Define a deterministic priority for equal depths that follows reference draw order, including the two layers. Test coincident points, near and far planes, background clearing and repeated frames.
- [x] Start with separate 32-bit atomic depth and winner passes. Allow only candidates matching the final depth to compete for the ID. Test a packed 64-bit depth and priority operation only where the adapter, shader compiler and Bevy device support it. Check bit budgets and any precision loss at scale.
- [x] Compare sparse points, dense overlap and an extreme single-pixel hotspot. Measure clears, repeated projections, atomic contention and resolve time. Consider tile-local reduction if contention dominates. Verify overflow handling before trusting a result.

**Hardware baseline.** [Plan 33 · Stage 10](archive/plan_00033_screen_space_outlines.md#stage-10-results) measured 0.391 / 0.385 ms for Classic and 0.667 / 1.183 ms for Standard on the frozen 1080p full grid (Vulkan / DX12). Separate the cost of obtaining surfaces from that of filtering and delivery when a compute rasteriser already has per-owner winners. Include the near-threshold reverse-depth case in parity checks. Subtracting rounded camera distances changed a contour on DX12.

**Outline experiments to revisit during projection.** [Plan 33, Stage 9](archive/plan_00033_screen_space_outlines.md#stage-9--reduce-bandwidth-and-reuse-work) tested neighbouring reads and distinct output slots. Scatter to contended depth and owner addresses needs its own measurements.

- Compare dense 16 × 16 workgroups with 8 × 8 tile lists. Include classification and list building. The outline results depended on occupancy and the cost of the dense control.
- Account for halo overlap, redundant work, barriers and shared memory per workgroup. [Fusing three jumps](archive/plan_00033_screen_space_outlines.md#stage-9c-results) cut logical global traffic by 80–85% yet slowed two-owner propagation. Check actual contention before adopting tile-local reduction.
- Where resource usage allows it, [compare one compute pass with multiple passes](archive/plan_00033_screen_space_outlines.md#stage-9f-results) while keeping dependent dispatches and queue submissions fixed. Time CPU recording and GPU execution separately. The roughly 23 µs outline saving on Vulkan is specific to that workload.

### Stage 3 results

**Correctness.** Base `b2316ef` plus the [depth fixtures](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster.rs). The [hardware probe](../../crates/bevy_voxel_anim/src/render/diagnostics/probe/project.wgsl) uses submission order for equal depths under `GreaterEqual`. The [compute shader](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster.wesl) assigns `1 + preceding candidate count + layer × points in this draw + local point index`. The last main point wins a main-only tie. A tied outline wins over that main layer, then a later draw wins over both. The shader applies the outline’s depth shift without moving the centre. Ownership is independent of scheduling, page offsets and pose sharing.

- Verified coincident points, main followed by outline, positive outline bias, a later draw one float step farther away, near and far plane hits, repeated submissions and an empty frame reusing populated buffers. ID zero distinguishes background from a valid depth-zero hit.
- A synthetic pair reproduced the [Plan 33 threshold](archive/plan_00033_screen_space_outlines.md#stage-9--reduce-bandwidth-and-reuse-work). The higher-precision gap of approximately 2.499938 rounds to 2.5 when subtracting two single-precision camera distances. Both reverse depths survived bit for bit. Compare reverse depths directly. Full sample coverage and contour classification remain for Stages 4 and 5.
- Reproduced both Stage 2 ID and colour hashes on Vulkan and DX12. The portable path uses two 32-bit atomic maxima with a whole-scene pass boundary. Only exact depth matches compete for priority. Vulkan also ran one 64-bit atomic maximum with the original positive float bits in the upper word and the priority in the lower word. Both paths use the same 8-byte winner, 4-byte colour and 32-bit resolve. Winner, depth and colour agreed exactly between paths. In the original FXC run the DX12 adapter and device exposed neither `SHADER_INT64` nor `SHADER_INT64_ATOMIC_MIN_MAX` through wgpu.
- Ten million points in two layers need 20 million non-zero priorities (25 bits). The full 32-bit word allows 4,294,967,295 candidates, or 2,147,483,647 two-layer points. This is an encoding limit. Buffer sizes and dispatch dimensions impose separate limits. Checked rank addition and multiplication reject overflow before allocation. No depth rounding is required.

**GPU profile.** The [supervised trial](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/profile.rs) reuses the same 1024 × 1024 target size and 262,144 skinned points per case. One layer, one sample, equal depth. Sparse hits 262,144 different pixels. Dense hits 4,096 pixels with 64 contenders each. Hotspot sends every point to one pixel. We checked every expected winner before timing. The projection control includes a sequential store and runs separately from each clear-to-resolve interval. Each selection pass and resolve recomputes projection.

GPU timestamps in µs, first run. Each cell is a median except p95. Packed selection combines depth and priority. Totals come from paired timestamps, so the individual medians need not sum to the total.

| Backend | Method | Case | Project control | Clear | Depth or packed | ID | Resolve | Total | p95 | Repeat total |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan | Split | Sparse | 7.82 | 9.82 | 9.95 | 10.26 | 9.98 | 39.97 | 45.18 | 39.95 |
| Vulkan | Packed | Sparse | 7.74 | 9.82 | 11.01 | — | 8.66 | 30.72 | 33.15 | 30.74 |
| Vulkan | Split | Dense | 7.90 | 9.87 | 9.86 | 10.27 | 7.95 | 37.95 | 42.02 | 37.92 |
| Vulkan | Packed | Dense | 7.68 | 9.89 | 10.88 | — | 6.66 | 28.70 | 30.78 | 28.69 |
| Vulkan | Split | Hotspot | 7.89 | 9.79 | 122.56 | 131.28 | 12.16 | 275.84 | 724.26 | 275.50 |
| Vulkan | Packed | Hotspot | 7.78 | 9.84 | 121.54 | — | 10.51 | 143.25 | 144.38 | 143.34 |
| DX12 | Split | Sparse | 4.05 | 21.86 | 6.19 | 9.23 | 7.76 | 45.17 | 46.50 | 45.18 |
| DX12 | Split | Dense | 4.00 | 21.89 | 6.32 | 9.26 | 7.39 | 44.90 | 46.98 | 44.88 |
| DX12 | Split | Hotspot | 3.97 | 21.89 | 8.19 | 130.10 | 8.46 | 168.48 | 171.01 | 168.43 |

**Approved decision.** Carry packed 64-bit selection into Stage 4 as the preferred compute path wherever the adapter, compiler and Bevy device support it. Keep split 32-bit selection as the fallback and correctness reference, including on DX12 with FXC. Compare both at full billboard coverage before making a production decision.

**Interpretation.** Packed saved 23–24% on sparse and dense cases and 48% at the hotspot. The DX12 hotspot cost concentrated in the ID pass. The first Vulkan split hotspot p95 fell to 277.82 µs on repeat. Factorio was running and whole-board utilisation was around 10% before profiling, so treat timings as exploratory. These figures exclude skinning, application updates, readback and presentation. They do not predict viewer FPS. Defer workgroup reduction unless realistic footprints show similar contention. First compare a local maximum per distinct pixel against the cost of grouping and synchronisation.

**Reproduction.** RTX 5070 Ti, driver 617.42. The release suite passed 192 plugin and 14 playback checks. Six opt-in GPU tests passed per backend including standalone skinning. Both WESL layouts passed Naga validation. Formatting passed and focused Clippy reported existing warnings only.

Run the Stage 2 command with the Stage 3 build. For profiling, supply the release plugin test executable as `$exe`. First set `RWR_RASTER_PILOT=1` for 16,384 points, then unset it. Choose a fresh output directory per backend and run. Use 12 warm-ups and 48 samples per case, rotating scenes and alternating methods. Repeat in reverse backend order.

```powershell
python -B tools/gpu-benchmark/supervise.py --case raster-profile --backend vulkan `
    --peak-mib 2048 --resize-mib 0 --reserve-mib 2048 --deadline 120 --output $out -- `
    $exe --ignored --nocapture --test-threads=1 profile_raster_contention
```

Local evidence under `target/compute-rasterisation/b2316ef/` includes timestamps in `stderr.log` and telemetry in `result.json`. The first Vulkan pilot stopped during Bevy setup and recovered. Matching the existing offscreen PBR and gizmo setup fixed startup. Both `pilot2` runs and all four `profile` and `repeat` runs completed both boundaries and recovered. Maximum observed growth was 228 MiB. The three resident cases require 54 MiB for points, centres, winners and colour before readbacks and renderer overhead.

## Stage 3.5 — Test static DXC and repeat the GPU profile

Can we ship the DX12 compiler with animatrwr, enable packed selection on capable devices and reproduce the [Stage 3 results](#stage-3-results) without a Windows SDK on the user’s machine?

**Evidence at `3170873`.** Stage 3 used FXC on DX12. With the same release executable and RTX 5070 Ti, changing `WGPU_DX12_COMPILER` from `fxc` to `dxc` and adding the installed Windows SDK’s x64 directory to the process PATH exposed both required features. All six standalone GPU checks passed with dynamic DXC, including packed selection and both Stage 2 hashes. This established the dynamic DXC control for the static trial.

### 3.5A — Link and verify the compiler

- [x] Preserve the release baseline under `target/compute-rasterisation/dbb18c5/baseline/` with SHA-256 hashes.
- [x] Trial Bevy’s `statically-linked-dxc` on Windows x64 MSVC for both [animatrwr](../../Cargo.toml) and the [standalone plugin tests](../../crates/bevy_voxel_anim/Cargo.toml). Verify each package’s resolved features independently. Keep compiler policy out of the plugin’s normal dependencies. Check the lockfile, build prerequisites, distribution terms, executable size and build cost.
- [x] Verify the default selects `StaticDxc` without a compiler override, adjacent DXC DLLs or the SDK on PATH. Log the compiler and actual adapter/device features. Require `SHADER_INT64` and `SHADER_INT64_ATOMIC_MIN_MAX` for packed selection. Retain the split fallback and Vulkan preference.
- [x] Run the six standalone checks on DX12 with FXC and static DXC, then Vulkan. Verify the expected path actually ran, ties and clipping agree, and the two near-agent hashes match Stage 2. Stop on incorrect output or unexpected fallback.

### 3.5A results

**Verified on Windows x64 MSVC, base `dbb18c5` plus the trial.** The application opts in with `static-dxc`. The standalone suite enables the Bevy feature directly. Independent `cargo tree --locked` checks found the compiler only in the two opt-in graphs. The lockfile adds `mach-dxcompiler-rs 0.1.8+2026.10.26-141dd7f.1` and `lhash 1.2.0`. Backend preference and the plugin’s ordinary dependencies are unchanged.

| RTX 5070 Ti · driver 617.42 | Compiler override | Packed selection | Standalone checks |
| --- | --- | --- | --- |
| DX12 | `WGPU_DX12_COMPILER=fxc` | No, both required features absent | 6/6 split |
| DX12 | Unset, confirmed `StaticDxc` | Yes | 6/6 |
| Vulkan | Unset | Yes | 6/6 |

The release plugin suite passed 192 tests. Formatting passed. Focused Clippy completed with existing warnings. One test executable ran all three configurations with only Windows system directories on PATH. Both Stage 2 hashes matched in every run, with a maximum depth difference of 2 ULP. The application log confirmed static DXC on DX12. Its 512 × 512 Photographrwr shot matched the FXC PNG byte for byte. Neither static executable imported `dxcompiler.dll` or `dxil.dll`. Executables, SHA-256 manifests, feature trees and logs are local to `target/compute-rasterisation/dbb18c5/`.

```powershell
cargo build --release --locked --bin animatrwr --features static-dxc
# Set WGPU_BACKEND per row above and set or clear WGPU_DX12_COMPILER before each run.
cargo test --release --locked -p bevy_voxel_anim --features visibility-probe,bevy/statically-linked-dxc --lib standalone:: -- --ignored --nocapture --test-threads=1 --skip profile_
# Compare the two DX12 builds with no compiler override and a fresh output path each time.
./target/release/animatrwr.exe render shot soldier_agent_female -p game/vanilla -a running -t 0.35 -s 512x512 --graphics medium -o shot.png
```

**Build cost.** The release application grew from 89.70 to 111.22 MiB (+24%). The test executable grew by 21.49 MiB. Cached release application builds took 127 s for the baseline and 123 s for static DXC. Different cache states and an initial link failure preclude a cold-build comparison.

**Build prerequisites.** The compiler build downloads a 24.91 MiB native archive using `curl.exe` and `tar.exe`. Its SHA-256 matched the crate’s pinned digest. The MSVC 14.44 linker initially failed with `LNK1104` for `atls.lib`. Install the matching **C++ ATL for v143 (x86 & x64)** component for repeatable builds. This trial used the library and matching PDB from a Microsoft package verified against the local Visual Studio catalogue, with `LIB` pointing to the trial’s `atl/` directory for build processes only. To reuse those inputs in a fresh PowerShell build session, run `$env:LIB = (Resolve-Path "target/compute-rasterisation/dbb18c5/atl").Path + ";" + $env:LIB`.

**Before shipping.** Preserve applicable [wrapper](https://github.com/DouglasDwyer/mach-dxcompiler-rs), [native build](https://github.com/DouglasDwyer/mach-dxcompiler/blob/141dd7f/LICENSE), [DXC](https://github.com/hexops-graveyard/DirectXShaderCompiler/blob/4190bb0c90d374c6b4d0b0f2c7b45b604eda24b6/LICENSE.TXT) and [third-party notices](https://github.com/hexops-graveyard/DirectXShaderCompiler/blob/4190bb0c90d374c6b4d0b0f2c7b45b604eda24b6/ThirdPartyNotices.txt). Check [MSVC redistribution terms](https://learn.microsoft.com/en-us/visualstudio/releases/2022/redistribution). See the [approved release workflow](#windows-release-verification) below.

### 3.5B — Repeat the Stage 3 benchmark

Use the same release test binary with process-local compiler selection where possible. Record the executable hash, overrides, adapter, driver and actual method. Keep the GPU idle between trials and remeasure FXC because the original run shared the GPU with Factorio.

| Comparison | Question |
| --- | --- |
| DX12 FXC split vs DX12 static DXC split | Does the compiler alone change clears, projection, selection or resolve? |
| DX12 static DXC split vs packed | What does removing the second selection pass save? |
| Vulkan split and packed | Do the controls reproduce, and how do the same methods compare across backends? |

- [x] Follow the [supervised workflow](../skills/benchmark-lab-bench/SKILL.md#register-a-new-workload) and the [Stage 3 profile](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/profile.rs). Qualify each configuration at 16,384 points.
- [x] Repeat at 262,144 points on 1024 × 1024 with sparse, dense and hotspot cases, 12 warm-ups and 48 samples per method. Repeat in reverse order with fresh evidence directories and the same memory guards.
- [x] Report per-pass medians, clear-to-resolve median and p95, repeat variation, peak growth and recovery. Separate compiler changes from packed selection. Check whether the expensive DX12 hotspot ID pass persists. Keep application FPS claims out of this microbenchmark.

### 3.5B results

**Qualification at `70daebc`.** The three 16,384-point pilots passed on the RTX 5070 Ti, driver 617.42. DX12 with FXC ran split only. DX12 with static DXC and Vulkan each ran split and packed. All three verified the winners, crossed both timing boundaries and recovered. Maximum sampled growth was 214 MiB. Factorio was active with 10% whole-board utilisation before each pilot. Exclude pilot timings from the comparison.

**Exploratory profile.** Factorio remained open, with 10–11% whole-board utilisation before each run. The DXC split hotspot took 277.47 and 277.63 µs against 168.64 and 168.48 µs for FXC. Packed DXC saved 11–12% against FXC across all three cases. All six full runs passed winner verification, timing boundaries and recovery. Sampled growth was 171–228 MiB. Final readings were between 14 MiB below and 40 MiB above baseline.

Use the [Stage 3 command](#stage-3-results) with `target/compute-rasterisation/dbb18c5/static/plugin-tests.exe` (SHA-256 `469A0166477CD0C9F9E5CCB4D7D89AB4FE03971A34AA71785B08F83BFAD1A242`). Set `WGPU_DX12_COMPILER=fxc` for DX12 FXC only, then unset it for DX12 static DXC and Vulkan. Repeat in reverse order. The compiler log and actual method counts agreed in all runs. The supervisor allowed 2,048 MiB growth, zero resize overlap and a 2,048 MiB reserve. Local inputs, timings and telemetry are under `target/compute-rasterisation/70daebc/{pilot,profile,repeat}-{fxc,static,vulkan}/`.

**Desktop repeat at `70daebc`.** Factorio was closed. The GPU entered each trial in P8 at 847–960 MHz. Whole-board activity was 13–17% with the desktop running. Baseline memory fell from about 5.8 GiB to 1.6 GiB. All six processes verified the winners, reported the expected compiler and methods, crossed both timing boundaries and recovered to within 5 MiB of baseline. Sampled growth was 182–224 MiB. Use `70daebc/desktop/{profile,repeat}-{fxc,static,vulkan}/` under the same evidence root for this series.

GPU timestamps in µs for the desktop repeat with 262,144 points. First-run medians per pass and clear-to-resolve totals, with nearest-rank p95 and reverse-order totals. The separate projection control is excluded from totals. Each row has 48 samples per run after 12 warm-ups.

| Backend | Method | Case | Project control | Clear | Depth or packed | ID | Resolve | Total | p95 | Repeat total | Repeat p95 |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| DX12 FXC | Split | Sparse | 3.95 | 21.94 | 6.14 | 9.30 | 7.71 | 45.22 | 45.89 | 45.25 | 46.02 |
| DX12 FXC | Split | Dense | 3.97 | 21.84 | 6.24 | 9.20 | 7.38 | 44.96 | 46.98 | 44.99 | 47.26 |
| DX12 FXC | Split | Hotspot | 3.97 | 21.97 | 8.16 | 129.84 | 8.43 | 168.48 | 170.46 | 168.56 | 315.71 |
| DX12 DXC | Split | Sparse | 3.81 | 21.98 | 6.19 | 9.38 | 7.68 | 45.34 | 46.18 | 45.33 | 45.86 |
| DX12 DXC | Packed | Sparse | 3.82 | 21.82 | 5.73 | — | 9.09 | 39.23 | 40.38 | 39.04 | 40.16 |
| DX12 DXC | Split | Dense | 3.81 | 21.92 | 6.32 | 9.38 | 8.13 | 45.09 | 47.20 | 46.06 | 47.46 |
| DX12 DXC | Packed | Dense | 3.84 | 21.94 | 6.54 | — | 8.83 | 39.02 | 39.62 | 39.46 | 39.90 |
| DX12 DXC | Split | Hotspot | 3.81 | 22.03 | 117.50 | 129.86 | 8.78 | 278.02 | 280.19 | 278.62 | 280.22 |
| DX12 DXC | Packed | Hotspot | 3.81 | 21.94 | 117.25 | — | 9.47 | 150.69 | 150.85 | 150.72 | 151.26 |
| Vulkan | Split | Sparse | 7.65 | 9.84 | 9.86 | 10.27 | 9.92 | 39.90 | 40.90 | 39.94 | 40.13 |
| Vulkan | Packed | Sparse | 7.73 | 9.79 | 10.85 | — | 8.58 | 30.70 | 31.01 | 30.72 | 30.91 |
| Vulkan | Split | Dense | 7.79 | 9.89 | 9.90 | 10.27 | 7.90 | 37.89 | 41.09 | 37.97 | 40.00 |
| Vulkan | Packed | Dense | 7.92 | 9.89 | 10.90 | — | 6.64 | 28.69 | 30.85 | 28.75 | 30.82 |
| Vulkan | Split | Hotspot | 7.81 | 9.79 | 122.46 | 131.17 | 12.13 | 275.58 | 277.89 | 274.86 | 277.86 |
| Vulkan | Packed | Hotspot | 7.78 | 9.82 | 121.58 | — | 10.53 | 143.28 | 143.55 | 143.33 | 143.52 |

- **Compiler alone.** DXC split took 65% longer than FXC split when all points hit one pixel. This persisted with Factorio closed. The [depth maximum](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster.wesl) took 117.2–117.5 µs against 8.2–8.5 µs. Both ID passes still cost about 130 µs. Sparse and dense split medians differed by at most 2.4%. The measurements isolate the pass, but the compiler or driver cause remains unknown.
- **Packed selection.** Removing the separate ID pass saved 13–14% on sparse and dense scenes and 46% at the hotspot against DXC split. Against FXC split, DXC packed saved 12–14% on sparse and dense scenes and 10.6% at the hotspot. Vulkan packed was fastest throughout. Its clear took about 10 µs compared with 22 µs on DX12.
- **Repeatability.** Reversing order changed median totals by at most 2.2%. Every median was within 2.4% of its earlier exploratory counterpart. DXC split hotspot p95 held near 280 µs. FXC split hotspot p95 rose from 170.46 to 315.71 µs on repeat. Three of 48 samples spiked, two in resolve and one in depth. Neither packed hotspot p95 shifted by more than 0.5 µs. These single-sample, equal-depth timings do not predict viewer FPS or performance on other hardware.

- [x] Rerun the forward and reverse profiles on an idle desktop with Factorio closed. Check the split hotspot depth regression and p95.

**Release review approved.** Ship static DXC in the standard Windows x64 MSVC executable. Accept the extra 21.52 MiB and build prerequisites. Prefer Vulkan and choose packed selection when both required features are available. Preserve the split fallback and `WGPU_DX12_COMPILER=fxc` override. Test realistic contention with full billboard footprints in Stage 4 before considering a workaround for the one-pixel case.

- [x] Update the [portable Windows build](../../README.md#portable-windows-build) to use `cargo build --release --locked --bin animatrwr --features static-dxc`. Keep `cargo dev` and standalone plugin builds free of the ATL requirement.
- [x] Include the applicable compiler notices and smoke-test the distributed executable without the SDK on PATH.

### Windows release verification

Built the documented release at `7696937` with the verified Stage 3.5A ATL inputs. Staged only `animatrwr.exe` and [static-dxc.txt](../../docs/notices/static-dxc.txt) under `target/portable-windows-x64/`. The executable was 111.22 MiB. Its imports include the Microsoft Visual C++ v14 runtime and omit DXC and DXIL DLLs. The notices cover the pinned wrapper, native build and compiler sources.

Ran the 3.5A Photographrwr shot from that directory with just the Windows system directories on PATH. Default selection used Vulkan. With `WGPU_BACKEND=dx12`, the log confirmed static DXC, then FXC with the explicit override. All three PNGs matched the baseline SHA-256 `CC556E91066FABBE5456191BF1BD078AD741BF3A113620F8D8E59D5359E2D5DB`. Logs and captures are under `target/compute-rasterisation/7696937/portable/`. This was a local smoke test on the development machine, which has the runtime installed. A clean Windows installation remains untested.

### Later experiment — Vulkan subgroups and DX12 waves

**Local evidence at `452bb0a`.** On the RTX 5070 Ti, `vulkaninfo` reported 32 lanes per [Vulkan subgroup](https://docs.vulkan.org/guide/latest/subgroups.html), compute and fragment support, and 11 operation categories including arithmetic, ballot, shuffle, vote and partitioned operations. It also reported `shaderSubgroupExtendedTypes = true`. Treat 32 as a measurement on this device. Use the actual subgroup size in the shader.

[Plan 38](archive/plan_00038_subgroup_and_wave_research.md#qualification-results--01063a1-plus-stage-1) verified 32-lane execution on Vulkan and DX12. See its [research handover](archive/plan_00038_subgroup_and_wave_research.md#research-handover) for deferred experiments and [8D.6b](#8d6b--test-wave-cooperation) for winner reduction. Keep these separate from Stage 3.5 timings and the 7D baseline.

## Stage 4 — Match billboard coverage and MSAA

- [x] **4A · Direct traversal.** Reproduce the [billboard shader](../../crates/bevy_voxel_anim/src/skinned_billboard.wesl) in screen space. Derive bounds from the camera-facing square, projection and viewport. Cover the full footprint, including partially clipped squares and centres just outside the viewport.
- [x] **4B · Hardware comparison.** Compare coverage masks at one and four samples per pixel. Check sample placement and edge rules on each backend. Preserve individual owners until shading and resolve. Inspect slow camera motion for holes, shimmer and unstable ties.
- [x] **4C · Close-up cost.** Compare direct per-point footprint traversal with tiled processing for large close-ups. Include binning, temporary storage and worst-case overlap in the cost.

### 4C — Compare direct and tiled close-ups

- [x] Build 8 × 8 GPU tile bins and retain the original priority of each point and layer. Bound scratch space before allocation and include empty tiles.
- [x] Check depth, owner and colour against direct traversal before timing. Include screen edges, equal-depth stacks across word boundaries and the posed agent.
- [x] Qualify small guarded cases. Compare the full cost of clearing, binning, selection and shading at 4× MSAA. Include a spread and a coincident stack with identical point counts and footprints. Repeat in reverse order and record the scratch budget, recovery and limits.

### 4A and 4B results

**Direct traversal.** Base `fd3c31d` plus test changes. The [standalone shader](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster.wesl) keeps the Stage 3 centre entry point. Its new billboard entry point projects the opposite corners of a view-aligned square, clips them to the viewport and rounds to a 1/256 px grid. The top and left edges are inclusive. Each covered sample has its own reverse depth, owner and colour. The packed and split paths use the same sample addresses and draw priorities. No production renderer changed.

**Hardware comparison.** The [test](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/coverage.rs) uses the same GPU-skinned centres and draw inputs for compute and hardware. Hardware expands two triangles per point and uses `GreaterEqual` depth testing. [Read back every owner](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/hardware.wesl) from the `R32Uint` attachment before colour resolve. Compare all lanes, including background, to detect holes and changes in ownership at shared edges.

- All 36 synthetic views per sample count matched hardware. These include a side-on orthographic camera moving in 1/32 px increments, shared edges, tied and farther points, offscreen centres on all four sides, depth clipping, a perspective outline with depth bias and a 192 px square covering the entire 32 × 16 viewport.
- The vanilla `soldier_agent_female` at `running` 0.35 s used 2,009 points, main layer only. Nine positions span one pixel of camera motion at the character origin at 800 × 600. Each configuration checked 21,600,000 sample locations across both sample counts.

| RTX 5070 Ti · driver 617.42 | Methods | Occupied at 1× | Occupied at 4× | Coverage differences | Owner differences |
| --- | --- | ---: | ---: | ---: | ---: |
| Vulkan | Split and packed | 450,750 | 1,802,542 | 0 | 0 |
| DX12 static DXC | Split and packed | 450,750 | 1,802,542 | 0 | 0 |
| DX12 FXC | Split | 450,750 | 1,802,542 | 0 | 0 |

**Verification.** Use the [3.5A commands](#35a-results) with `RWR_DIR` set to the game installation. All eight standalone tests passed per configuration. Both Stage 2 centre fingerprints were unchanged. The release plugin suite passed 193 tests, formatting passed and focused release Clippy returned to the previous 44 warnings. Logs are under `target/compute-rasterisation/fd3c31d/`.

**Scope.** These are numerical checks against a hardware reference on one GPU. The pan revealed no additional sample changes relative to hardware. Shimmer shared by both paths, arbitrary camera rotations and final composited motion still need visual review. No close-up timing claim follows from the 192 px coverage check. In 4C keep direct traversal as the reference, verify identical owners before profiling and include the work to build tile lists.

### 4C results

**Method.** Base `820f5ea` plus [the tiled control](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles.wesl). Both paths use the [same square and sample positions](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/footprint.wesl). One thread per point and layer projects each square once and atomically sets its priority bit in every touched 8 × 8 tile. A workgroup per tile and sample walks set bits in ascending priority. Each lane keeps the nearest winner locally and writes one depth, owner and colour, even on empty tiles. The only clear is the tile mask. Direct traversal clears both outputs, selects winners and visits the footprints again to colour them.

**Checks.** Read every sample after overwriting prior results with a sentinel. Compare all three fields against split selection and packed where supported. Include clipped squares, a 35 × 19 viewport, tied depths, two point buffers and an outline across three 32-bit mask boundaries at 1× and 4×. Recheck the six timed scenes before each run.

**Measurements.** [Supervised test](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/profile.rs) on the RTX 5070 Ti. At 512 × 512, 4× MSAA, the spread, stack and giant scenes each attempt 1,048,576 samples. The stack puts all 64 squares at the same depth and position. The giant scene leaves just four direct threads walking a quarter of the viewport each. The two perspective views use the same 2,009-point agent and pose as 4B, main only, vertical FOV 45°, camera at (0, 27.5, 82) or (0, 27.5, 32).

GPU time in µs, median per run in forward / reverse backend order. Each method and scene has 12 warm-ups and 36 timed submissions per run. Rotate scene and method order. Include clears, binning or direct selection, and shading. Exclude shared skinning, validation, readback, CPU submission and presentation. These are isolated kernel timings.

| Scene · square width | Vulkan split | Vulkan packed | Vulkan tiles | DX12 DXC split | DX12 DXC packed | DX12 DXC tiles | DX12 FXC split | DX12 FXC tiles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 × 4 px | 72.0 / 72.6 | 46.6 / 46.7 | 57.2 / 57.4 | 101.9 / 101.9 | 67.4 / 67.4 | 40.4 / 40.0 | 96.5 / 96.8 | 41.3 / 41.2 |
| 64 × 64 px spread | 10,694 / 10,648 | 5,972 / 5,941 | 60.6 / 60.5 | 17,983 / 18,273 | 9,489 / 9,499 | 44.3 / 44.6 | 15,917 / 16,476 | 43.9 / 44.1 |
| 64 × 64 px stacked | 9,811 / 9,805 | 5,457 / 5,456 | 66.4 / 66.4 | 16,377 / 16,336 | 8,942 / 9,013 | 51.8 / 51.2 | 14,770 / 14,805 | 49.8 / 49.9 |
| 4 × 256 px | 158,835 / 158,931 | 90,179 / 91,289 | 121.3 / 121.1 | 219,790 / 219,709 | 120,733 / 124,220 | 109.2 / 109.3 | 195,485 / 196,250 | 96.9 / 96.8 |
| Agent | 875.6 / 873.6 | 508.0 / 505.0 | 87.8 / 87.5 | 1,298 / 1,304 | 728.5 / 731.2 | 100.6 / 101.2 | 1,172 / 1,176 | 91.6 / 91.5 |
| Close agent | 90,040 / 89,972 | 51,652 / 51,672 | 132.5 / 132.5 | 117,929 / 118,202 | 65,781 / 66,279 | 149.9 / 150.1 | 103,658 / 103,695 | 131.4 / 131.8 |

**What changed the cost?** The coincident stack was slightly faster than spread for direct traversal. The giant case was much slower despite equal sample attempts. This points to long serial walks with few active threads as the first close-up issue to address. Grouping atomic updates alone cannot remove those walks. For the close agent on Vulkan, the packed path spent 12.00 ms selecting and 39.57 ms revisiting squares for colour. Tiles spent 49.9 µs clearing and binning and 82.5 µs shading, with 134.8 µs p95 overall across 72 samples. The tiny Vulkan case still favoured direct packed selection.

**Memory limit.** Add `24 × ranks + 4 × tiles × ceil(ranks / 32)` bytes to the common 12.58 MB of 4× outputs at 512 × 512. One rank means one point in one layer. The agent uses 1.08 MB extra, with 12,422 and 26,197 set bits in the two views. Every sample still scans 63 words. At 4K the Stage 1 full grid of 577,013 points would need 9.35 GB of masks alone for one layer. This is an extrapolation. The [allocation guard](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles.rs) rejects oversized bindings.

**Reproduction.** Use the [3.5A build and backend settings](#35a-results) and set `RWR_DIR` to the game root. Follow the [Stage 3 supervisor command](#stage-3-results) with the filter `profile_billboard_tiles`, a fresh directory per run and the same 2,048 MiB peak and reserve guards. Run 128 × 128 pilots with `RWR_RASTER_PILOT=1`, unset it and run FXC, static DXC, Vulkan, then reverse. Driver 617.42. No depth, owner or colour mismatches. All nine supervised runs recovered. Whole-board usage rose 181–226 MiB and ended within 10 MiB of idle. The 195 release tests and nine standalone checks per configuration passed. Formatting passed and focused release Clippy reported the existing 44 warnings. Local evidence under `target/compute-rasterisation/820f5ea/verified-*`.

**Recommendation for review.** Use tiles for the isolated Stage 5 close-ups. Retain the direct paths as correctness controls and keep the small-footprint Vulkan case. Before testing large grids, try compact tile lists with checked counts, offsets and a bounded overflow path. Revisit subgroup aggregation if atomics become the measured bottleneck. The production hardware renderer remains unchanged.

### Coarse visibility and atomic contention

Use the [Plan 18 footprint measurements and cache experiments](plan_00018_voxel_rendering.md#visibility-reuse-and-projected-footprint) to guide Stages 3–4. The following are research options. A hybrid draw can keep extra points for hardware to resolve. A compute rasteriser that supplies final colour must still resolve the actual winning samples at full resolution.

**Can we test visibility at half width and height?** Try 400 × 300 for an 800 × 600 output. That gives a quarter as many cells. Sampling just the centre can hide a visible outline or fill a gap. Compare two conservative designs.

| Method | Safe rejection rule | Cost to measure |
| --- | --- | --- |
| Reduce existing full-resolution depth | Store the farthest of the nearest depths across all 16 samples in a 2 × 2 block at 4× MSAA. With reverse-Z this is the minimum, including zero for uncovered samples. | Can accelerate later queries. Building full depth still costs the same, plus reduction. Reuse [scene depth](#95--cull-whole-characters-and-clusters-before-skinning) where available. |
| Build coarse depth directly | Let an opaque billboard contribute only where its inset footprint covers every sample of the cell. Use its farthest guaranteed depth there. Keep the nearest such guarantee with reverse-Z max. | Avoids full depth construction. Tiny distant billboards may cover no complete cells, leaving very little culling. |

For both, test every cell touched by the expanded candidate. Reject only if the candidate's nearest possible depth is strictly behind each guarantee after the depth tolerance. Keep ties, holes and uncertain cases or refine them at full resolution. Retain a point if either layer might contribute. Include odd dimensions, partially covered border cells, a one-sample gap, thin internal outlines and moving occluders. Do not use translucent layers as opaque blockers. See [Hierarchical Depth Buffers](https://miketuritzin.com/post/hierarchical-depth-buffers/) for conservative reductions and footprint mapping.

**How much contention is there?** Compare identical projected footprints spread across the viewport and stacked on the same samples. Hold work and clipping fixed. Separately count depth attempts, distinct sample addresses, updates per address and mask writes per word. These measure potential contention. Use separate timings and hardware counters where available to identify actual stalls.

| Experiment | Mechanism | Trade-off |
| --- | --- | --- |
| Skip redundant depth updates | Read atomically before attempting a max. Skip a depth-only update already beaten by the stored value. Preserve tie arbitration for winner IDs. | Extra loads can lose on sparse views. A stale lower value can cause an extra max. |
| [Combine matching destinations](#later-experiment--vulkan-subgroups-and-dx12-waves) | Within a supported subgroup, reduce depths by identical pixel **and sample** address before issuing one max per address. Separately OR mask bits by destination word. | Grouping has overhead and depends on locality and device support. Compare with portable workgroup code. |
| Give each tile one owner | Bin projected bounds into 8 × 8 or 16 × 16 tiles. Let one workgroup own each tile and lanes own pixels or samples. Test the tile's list locally, then write each result once. | Removes competing global depth writes. Count binning atomics, list memory, duplicated large footprints, load imbalance and overflow fallback. Shared atomics alone can still contend. |

Keep the original draw priority for equal depths regardless of bin order. Check that the hybrid retains all possible winners and that the full rasteriser returns the correct ID for each sample. [NVIDIA's same-key aggregation example](https://developer.nvidia.com/blog/voting-and-shuffling-optimize-atomic-operations/) illustrates the locality trade-off. Verify portability and cost in WGSL before adopting it.

## Stage 4D — Compact tile lists

Can we keep [4C’s close-up performance](#4c-results) while scaling storage with actual square–tile intersections? Start with **A**, review it, then compare **E** against the same 8 × 8 tiles. Keep direct traversal and the dense masks as controls where they fit. Leave the production renderer unchanged.

### 4D.1 — A · Flat compact lists

- [x] Project each point and layer once using the shared footprint code. Count every touched tile, run an exclusive prefix sum to obtain offsets, then scatter the original 32-bit ranks into one shared list. Store an offset and count per tile. Empty tiles still write background samples.
- [x] Check counts, offsets, total capacity and device limits before scatter. Force an undersized buffer and an overflowing scan. Reject the whole trial safely and report the cause. Never drop candidates or publish partial output.
- [x] Reuse the 4C sample test and compare winners by reverse depth, then original rank. Atomic insertion order can vary. Verify exact depth, owner and colour at 1× and 4× across repeated runs, clipped tiles, zero candidates, tied layers and a stack concentrated in one tile.
- [x] Measure actual intersections, nonempty tiles and median, p95 and maximum list lengths. Compare list payload `8 × tiles + 4 × intersections` with dense masks. Report projected records, scan scratch, cursors, spare capacity and peak allocation separately. The 4C normal and close agent counts predict 82.5 kB and 137.6 kB of list payload at 512 × 512.

### 4D.1 results

**Flat lists reduced grid memory and time. Dense masks still won close-ups.** Base `32adda3` plus the [4D.1 test harness](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact.rs). The [shader](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact.wesl) scans 256 tiles per block, scans the block totals on one invocation, then adds the block offsets. Counts double as scatter cursors. Each sample compares reverse depth and original rank explicitly. Production rendering is unchanged.

[All 24 comparisons](ref/plan_00025_compact_lists.csv) include forward and reverse medians, combined p95, phase medians and byte counts. The table shows **control → flat** median GPU time in µs. The six 512 × 512 cases use dense masks as the control. Both 1080p grids use direct traversal with packed selection on Vulkan and static DXC, split on FXC. Dense masks alone would need 2.34 GB for the full grid and 1.77 GB for the partial grid. Neither was allocated.

| 4× MSAA · main only | Vulkan | DX12 static DXC | DX12 FXC |
| --- | ---: | ---: | ---: |
| 64 small squares | 56 → 88 | 39 → 61 | 40 → 60 |
| Agent | 85 → 95 | 101 → 72 | 91 → 70 |
| Close agent | 130 → 254 | 147 → 243 | 129 → 231 |
| Full grid | 2,890 → 1,688 | 3,250 → 2,309 | 4,777 → 2,228 |
| Partial grid | 5,482 → 1,999 | 7,530 → 1,908 | 12,186 → 1,910 |

| Scene | Intersections | Nonempty tiles | List lengths · median / p95 / max among nonempty tiles | Payload | Peak list allocation |
| --- | ---: | ---: | ---: | ---: | ---: |
| Agent | 12,422 | 675 / 4,096 | 17 / 43 / 54 | 82.5 kB | 229 kB |
| Close agent | 26,197 | 2,521 / 4,096 | 10 / 24 / 33 | 138 kB | 229 kB |
| Full grid | 702,868 | 2,234 / 32,400 | 152 / 1,191 / 2,324 | 3.07 MB | 18.43 MB |
| Partial grid | 701,671 | 8,612 / 32,400 | 46 / 282 / 759 | 3.07 MB | 15.06 MB |

Peak per view includes projected records, cursors, scan scratch, status and spare IDs. The full grid adds 13.85 MB of records, 129.6 kB of cursors, 512 bytes for scan and status, and 1.38 MB of spare IDs to its payload. The 1080p outputs common to both methods cost another 99.53 MB. The fixed trial capacities were 32,768 IDs for small cases and 1,048,576 for grids. For a 4K pilot, provisionally budget four times the measured full-grid intersections at double linear resolution, about 12.28 MB for IDs and headers and 398 MB for outputs. Check actual counts and binding limits before admission. This estimate is neither a capacity guarantee nor a measured 4K result.

**Correctness.** The 512 × 512 cases matched every dense tile’s membership. All cases matched direct depth, owner and colour exactly within each configuration. Forced failures left both the list and output sentinels untouched. The [grid replay](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/grid.rs) used the Stage 1 main-only draw CSVs verified against the [original hashes](ref/plan_00025_workload.csv). Relative to Stage 1 hardware, occupied sample totals differed by 0 full and +3 partial on Vulkan and DXC, −1 full and +1 partial on FXC. These are net counts. Exact hardware parity on the grids remains open. The discrepancy was already present in direct traversal.

**Verification.** Use the [4C procedure](#4c-results) with filter `profile_flat_lists`. Leave `RWR_GRID_FRAMES` unset for pilots and 512 × 512. For 1080p point it at the Stage 1 frames directory containing `full-main/draws.csv` and `partial-main/draws.csv`. Local input was `target/compute-rasterisation/4323330/workload-run2-1080/frames/`. The [profiler](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/profile.rs) rotates the control, flat and separate phase replay. Each has 12 warm-ups and 36 samples per run, repeated in reverse backend order. Combined p95 uses nearest rank over 72 samples. All 15 guarded trials recovered, with 182–695 MiB peak growth and final usage within 4 MiB of idle. The release suite passed 196 tests and all ten standalone GPU checks passed on each configuration. Formatting passed and focused Clippy retained the existing 44 warnings. Local logs under `target/compute-rasterisation/32adda3/`.

**Review A approved.** Retain flat lists as the grid baseline. On Vulkan, close-up scatter alone took 135 µs and shading took 47 µs. Four giant squares spent 221 µs scattering. Try 64 × 64 px regions first so one coarse entry can distribute up to 64 fine-tile references across a workgroup. Preserve A as a control. Grid scatter took only 32–39 µs on Vulkan, while shading took 0.97–1.44 ms. Check whether the extra level earns its cost on those views. Retain dense masks for bounded comparisons and the small Vulkan packed control. Proceed with 4D.2.

### 4D.2 — E · Two-level spatial binning

- [x] Bin projected squares into coarse screen regions first. Start with 64 × 64 px as a candidate. Assign each region’s candidates to its 8 × 8 px tiles, retaining A’s final list format and sample shader. Keep projection, clipping, rank and sample positions fixed.
- [x] Compare each fine tile’s membership with A independent of list order. Include squares straddling region corners, full-screen squares, dense stacks and partial edge regions. Check capacity at both levels and repeat the winner comparisons.
- [x] Measure coarse references, duplicate work, region imbalance, extra synchronisation and peak live storage. Determine whether distributing large footprints across regions offsets the second binning pass.

### Comparison and handover

Repeat the [4C supervised runs](#4c-results) for both steps. Time clears, projection, counts, scans, scatter and shading separately and end to end. Compare medians and p95 on Vulkan and DX12 with both supported compilers. After guarded pilots, use the [Stage 1 full and partial grids](#stage-1-results) at 1080p. Estimate memory from measured counts before attempting 4K. Skip any reference allocation that exceeds the guard.

### 4D.2 results

**Use flat lists for grids. Keep two-level binning for large close-ups.** Both backend orders agreed on the faster method in all 24 comparisons. Base `32adda3` plus the 4D trials. No production changes.

The [region pass](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/regions.rs) uses A’s checked scan again for 64 × 64 px regions. Within each region, 64 workgroups take interleaved slices of its list. Each group has one lane per 8 × 8 px tile. The [shader](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact.wesl) tests each coarse reference against up to 64 tiles in both count and scatter. A and E share projected records, status, fine list buffers and sample shading. Each method includes its own clear and projection in the timing.

[All paired measurements](ref/plan_00025_two_level.csv) include forward and reverse medians, combined p95, phase medians, occupancy and peak list storage. Times below are **flat → two-level** median GPU µs for 4× MSAA. The first four scenes use 512 × 512. The grids use 1920 × 1080.

| Scene | Vulkan | DX12 static DXC | DX12 FXC |
| --- | ---: | ---: | ---: |
| 64 small squares | 88 → 119 | 58 → 83 | 58 → 82 |
| Four giant squares | 357 → 119 | 365 → 87 | 345 → 87 |
| Agent | 95 → 130 | 69 → 93 | 68 → 92 |
| Close agent | 252 → 125 | 241 → 92 | 229 → 90 |
| Full grid | 1,779 → 2,131 | 2,334 → 2,834 | 2,273 → 2,750 |
| Partial grid | 2,027 → 2,304 | 1,926 → 2,251 | 1,934 → 2,255 |

**Where the time went.** The close agent had 2,236 region references for 26,197 fine entries. The two scatter passes together took 20.4 µs on Vulkan, down from 135 µs in 4D.1. The four giant squares needed only 64 coarse references for 4,096 entries. By contrast, the full grid needed 591,402 coarse references for just 702,868 fine entries. Its second count and scatter took 172 and 193 µs. These passes did little to distribute work that already ran in parallel. The extra level adds five dispatches and pass boundaries, including a second three-dispatch scan.

| Scene | Occupied regions | Coarse references | Median / p95 / max per occupied region | Peak flat → two-level |
| --- | ---: | ---: | ---: | ---: |
| Agent | 19 / 64 | 2,818 | 138 / 373 / 373 | 229 → 360 kB |
| Close agent | 49 / 64 | 2,236 | 41 / 115 / 122 | 229 → 360 kB |
| Full grid | 77 / 510 | 591,402 | 8,018 / 14,338 / 15,984 | 18.43 → 22.63 MB |
| Partial grid | 384 / 510 | 431,921 | 1,052 / 3,004 / 5,250 | 15.06 → 19.26 MB |

Peak includes spare capacity and counts shared buffers once. The second level reserves the same ID capacity as A, adding 132 kB or 4.20 MB per view. Coarse payloads used 9.46 kB for the close agent and 2.37 MB for the full grid. No 4K run. Recheck both capacities before scaling beyond 1080p.

**Verification.** Every fine tile matched A after sorting IDs on readback. Depth, owner and colour matched exactly within each configuration. The 4D.1 hardware count discrepancy remains unchanged. At 1× and 4×, repeated 139 × 131 tests covered 257 tied points and their outlines straddling a region corner, a full-screen square and partial edge regions. Exactly 2,065 region and 2,362 tile references fit. Reducing either capacity by one rejected the draw without changing final IDs or samples.

**Reproduction.** Use the [4D.1 procedure](#4d1-results) with `profile_two_levels`. The same release build ran 15 supervised trials with 181–707 MiB growth and recovery within 5 MiB of idle. The 196 release tests and 11 standalone GPU checks per configuration passed. Formatting passed and focused Clippy retained 44 existing warnings. Local evidence under `target/compute-rasterisation/32adda3/two-level/`.

**Stage 4D approved.** Retain A for grids and normal views and E for close-ups and giant footprints. Keep selection explicit until a camera sweep identifies a stable crossover. Character count alone cannot predict the cost. Carry the shared 4× sample test into Stage 5. [Analytical coverage](#stage-4e--analytical-coverage-for-screen-aligned-billboards) remains a separate research option.

**Future exploration**

- **C · Hierarchical masks.** Index nonempty mask words so sparse tiles can skip empty rank ranges. Measure index storage and traversal cost.
- **D · Hybrid lists and masks.** Use lists for sparse tiles and masks for dense tiles. Derive a crossover from measured occupancy and include the cost of choosing and building each representation.

## Stage 4E — Analytical coverage for screen-aligned billboards

**Deferred for future research.** Stage 5 proceeds with the shared 4× sample test. Either 4D list builder can supply candidates to a future coverage experiment.

| Option | Question |
| --- | --- |
| A · Isolated squares | Does exact area improve subpixel motion against the 4× reference? |
| B · Sampled fallback | Can simple pixels use area coverage while ambiguous overlaps retain per-sample ownership? |
| C · Exact visible subregions | Can partitioning overlaps by depth preserve visibility at acceptable cost? |

For an isolated axis-aligned square, intersect its projected bounds with the unit pixel. The horizontal overlap length multiplied by the vertical overlap length gives the exact fraction of the pixel covered. Test whether this improves moving edges or reduces storage at comparable quality.

- [ ] Start with isolated squares, subpixel motion, corners and clipped edges. Compare against a densely supersampled reference and reuse [Plan 18’s 2× and 4× comparisons](plan_00018_voxel_rendering.md#compare-2x-and-4x-msaa). Check the projected footprint before assuming axis alignment.
- [ ] Test adjacent and overlapping points, biased outlines and opaque blockers. Two half-covered squares may cover the same half of a pixel or opposite halves. A scalar coverage fraction alone cannot distinguish those cases. Compare exact visible subregions with a fallback to sampled ownership in ambiguous pixels.
- [ ] Keep geometric coverage separate from authored opacity. Preserve [independent cloud winners](../../crates/bevy_voxel_anim/docs/render-architecture.md#surface-opacity-contract) and verify composition against scene depth. Measure edge stability, GPU time, scratch storage and the fraction of pixels needing fallback before considering integration.

## Stage 5 — Restore outlines and surface opacity

Use [Plan 33](archive/plan_00033_screen_space_outlines.md) as a separate comparison. Feed the same surface IDs, coverage and depth from hardware and compute rasterisation into its outline stages. First compare the producers at matching main-only sample ownership and depth, then feed both through the same accepted contour passes. Use Classic as the two-layer visual target and keep main-only comparisons diagnostic. Test mixed meshes separately using the [Plan 37 provider](archive/plan_00037_unified_transparency.md#5e-results).

- [x] Match both precomputed widths and the outline's depth adjustment without shrinking its projected square. Keep outline-only contributors. Compare [reference contours](../../docs/outline-baseline/README.md) at wrists, shoulders and overlapping characters. Report this compatibility comparison separately from the cost of screen-space effects.
- [x] Reuse [7C.3’s opacity references](plan_00018_voxel_rendering.md#7c3--fade-the-winning-surface) and [7C.7’s viewer cases](plan_00018_voxel_rendering.md#7c7--preview-surface-opacity-in-the-viewer). Resolve the frontmost surface per character and sample, then apply opacity once. Preserve the background behind a fading character. A single scene-wide winner loses that information. Check an isolated character layer first.
- [x] Sweep a soft height mask from boots to hat and back. Fade the owning outline too. Compare thin and thick regions at 50%, verify both endpoints and inspect transparent PNGs over light and dark backgrounds.
- [x] Test the original per-voxel baseline for [Plan 18’s near-camera surface fade](plan_00018_voxel_rendering.md#7c7e--near-camera-surface-fade). Keep the winning point’s unbiased view depth available or reconstruct it from its posed centre. Verify the same opacity with separate and fused skinning. Resolve self-occlusion before fading so deeper voxels never fill a transparent surface.

### Stage 5 results

**Scope · `e28de2d` plus the [surface comparison](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface.rs).** This is an isolated test of the rasteriser. The viewer and exports are unchanged. Use one dense 4× surface per character and retain both IDs and hardware depth before composition. Use the accepted 4D.1 flat lists for ordinary shots and 4D.2 regions for the close shot and the approaching foreground. No analytical area coverage, performance claims or live renderer integration.

**Still images.** Use the seven individual and paired [reference views](../../docs/outline-baseline/README.md) at 800 × 600 with `running` paused at 0.1 s. Compare hardware and compute on the same current rig and camera. The historical two-camera images guide visual inspection. The separate 267-character grid is outside this comparison.

| Comparison per backend | Result |
| --- | --- |
| Classic · 1.5 and 1.9 world units, 2.5 units of outline depth bias | One of 17,280,000 samples differed across nine character draws. At side pixel (203, 216) hardware covered two samples in black and compute covered three. Straight RGBA8 alpha was 128 versus 191, or 64 versus 96 at half opacity. The remaining six views matched exactly. |
| Main-only inputs to Plan 33 | All 17,280,000 sample IDs and coverage decisions matched. Record depth drift separately from ownership. |
| [Plan 33 contours](archive/plan_00033_screen_space_outlines.md#stage-10-results) | Both producers fed the same contour kernel with a dense input adapter. All seven output pairs matched within each backend. Cross-backend differences reached one 8-bit code value in both producers. |
| Independent layers | A half-opacity surface contributed 50% at full coverage even with points behind it. Two half-opacity characters gave 75% in fully overlapping pixels. The agent-front and panda-front shots had 27,212 and 24,487 overlapping samples respectively. |
| [Plan 37](archive/plan_00037_unified_transparency.md#5e-results) controls | `oit-native` and `oit-wall` passed separately on both APIs. They use the existing hardware provider. Feeding compute winners into a mixed mesh scene remains [Stage 9](#stage-9--integrate-with-bevy). |

**Motion.** Apply opacity once to each character’s winning sample, blend front to back in premultiplied linear colour and average four samples before straight sRGB conversion. The GPU result agreed with the CPU blend of the same hits within 0.000002 per channel. Inspect the transparent PNGs on white and dark grey, especially the forearm, cap, overlap and boots. The Classic outline fades with its owning point. The opaque screen-space pass is a separate comparison.

- [Height sweep](../../target/compute-rasterisation/e28de2d/review/sweep.webp) · 324 frames at 30 FPS. The running pink cowboy appears from boots to hat over 5 s, holds for 0.8 s and fades back down over 5 s. The 165-unit band crosses a fixed 55-unit height with six units of padding and 250 ms easing at each end. Verified transparent and fully opaque endpoints.
- [Near-camera flight](../../target/compute-rasterisation/e28de2d/review/approach.webp) · 90 frames at 30 FPS. A foreground cowboy and a rear panda had 711,400 overlapping samples fully faded in front and 533,724 partially faded. The two APIs returned identical RGBA8 frames. A controlled stack of one and two points verified 0%, 50% and 100% at 2, 5 and 8 units for the main point and biased outline. The blue point behind the red one never filled a faded winner.
- **Fusion check only.** The alternate entry point skins directly from points and matrices during projection and reconstructs the winning centre for opacity. It matched separate skinning at six sweep frames, 18 flight frames and the controlled depths. The reference harness still prepares centres. Stage 6 owns allocation removal and timings.

**Differences for Checkpoint B.** All frame numbers below start at zero. Review the [split view and close-ups](../../target/compute-rasterisation/e28de2d/review/index.html) locally.

| Sweep measurement · 132,710,400 samples per API | Vulkan | DX12 · static DXC |
| --- | ---: | ---: |
| Coverage differences against native 4× | 0 | 0 |
| Different winning IDs | 47 in 6 frames | 4 in 1 frame |
| Changed RGBA8 pixels from resolving those IDs with the same CPU fade | 37 | 4 |
| Largest depth difference with the same owner | 4 ULP | 4 ULP |

- On frames 91 and 226 the APIs disagreed at x = 166–169, y = 105. Hardware and compute agreed **within** each API on those samples. Vulkan selected more black outline samples (ID 3295) where DX12 selected pink (ID 1310). The discrepancy already exists before the fade. Those eight pixels were the only RGBA8 changes between the two compute sweeps.
- **Original per-voxel issue · resolved by the [capsule trial](#stage-5-follow-up--capsule-fade).** In [frames 44–51](../../target/compute-rasterisation/e28de2d/review/inside.png), a large pink patch briefly appears again over the panda. At frame 47 zero foreground samples had a winning centre beyond two units. At frame 48 there were 55,739. The nearest eligible surface can change abruptly. The capsule removes this dependence on the winning centre. Keep [7C.7E](plan_00018_voxel_rendering.md#7c7e--near-camera-surface-fade) experimental.

**Reproduction.** Build with `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe,bevy/statically-linked-dxc --lib`. Set `RWR_DIR` to the installation, `RWR_SURFACE_OUTPUT` to a fresh empty directory and `$exe` to the emitted test binary. Run once per API, setting `$api` to `vulkan` or `dx12` and `$run` to a fresh guard path.

```powershell
python -B tools/gpu-benchmark/supervise.py --case "surface-$api" --backend $api --peak-mib 2048 --resize-mib 0 --reserve-mib 2048 --deadline 120 --output $run -- $exe --ignored --nocapture --test-threads=1 profile_surface_review
```

Read straight RGBA8 with FFmpeg using `-f rawvideo -pixel_format rgba -video_size 800x600` for stills. Use 320 × 320 for `motion-*` and `sweep.rgba`, 192 × 192 for `approach.rgba` and `-framerate 30` for both sequences. Encode with `-c:v libwebp_anim -lossless 1 -loop 0`.

**Verification.** On the RTX 5070 Ti with driver 617.42 both final guards recovered. Whole-board peaks rose 445 MiB on Vulkan and 443 MiB on DX12. All 50 raw file hashes per backend matched the first full run. The [cleaning skill](../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) confirmed byte equality for both full repeats per API. Local SHA-256 manifests are under `experiments/compute-rasterisation/e28de2d/` as `vulkan.json` and `dx12.json`. Keep the run settings and guard logs under `target/compute-rasterisation/e28de2d/`. The release library passed 199 tests with 123 ignored by default. Eleven standalone controls passed with the earlier hashes on each of Vulkan, DX12 static DXC and DX12 FXC. The new motion trial used Vulkan and static DXC. Workspace formatting passed. Focused release Clippy reported the same 44 warnings as the previous baseline and none in the standalone tests.

### Stage 5 follow-up — Capsule fade

**Approved direction · [Plan 18, 7C.7E](plan_00018_voxel_rendering.md#7c7e--near-camera-surface-fade).** Replace the per-voxel proximity curve with one uniform factor per character per camera. Keep the measured Stage 5 flight as the control. Use the existing uniform opacity path. Camera proximity alone should require no per-winner centre reconstruction or additional sample storage.

- [x] Replay the same 90 frames at 192 × 192, 30 FPS and 4× MSAA with the same poses, paths and draw order on Vulkan and DX12. Compare the original flight and capsule side by side. Start with the 8–20 unit centre-line range. Record the local endpoints, camera distance and factor for each character per frame.
- [x] Inspect frames 44–51 and the full approach and exit. While the cowboy is inside the invisible radius, require the image to match a panda-only control at the same pose and camera. Check the reveal on exit, including outline-only samples. Outside the outer radius require the original no-proximity-fade image.
- [x] Check the midpoint against a uniform 50% reference. Repeat with a manual fade and height sweep to catch double multiplication. Compare staged and fused projection with the same factors. Leave the original 2/5/8-unit per-voxel checks as historical controls.

**Original 8–20 unit capsule results · `a308fa7` plus the [flight test](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/capsule.rs).** Both bind segments run from (0.5, 4.5, 0.5) to (0.5, 51.5, 0.5). All 36 inner frames matched the panda alone, including frames 44–51. Outside the transition the normal image matched. The uniform and sweep controls halved exactly at 14 units. Staged and fused results matched on each backend. Across the 90 frames only ten blue channels differed by one code value between Vulkan and DX12, all on frame 14. Both guards recovered.

[Side-by-side flight](../../target/compute-rasterisation/a308fa7/flight.webp) and [frames 44–51](../../target/compute-rasterisation/a308fa7/inside.png) show the original on the left and the capsule on the right. Repeat the Stage 5 command with `profile_capsule_flight` and a fresh output directory. Logs under `target/compute-rasterisation/a308fa7/capsule-{vulkan,dx12}/` include each distance and opacity. Both original 50-file manifests matched before comparison.

**12.5–25 unit trial.** On both APIs 56 of 90 frames matched the panda-only control inside the capsule, up from 36. The flight reaches only 20.56 units, so the [viewer camera checks](plan_00018_voxel_rendering.md#7c7e--near-camera-surface-fade) cover the new 25-unit boundary. Compare [both ranges](../../target/compute-rasterisation/a308fa7/fade-ranges.webp) at the same speed, with the new trial on the right.

**Checkpoint B approved · 23 December 2026.** Retain 4× MSAA and per-character composition for Stage 6. Accept the following [Stage 5 results](#stage-5-results) as regression baselines for these fixtures.

- **Classic outline.** Accept the single additional covered sample at side pixel (203, 216) out of 17,280,000 samples per backend.
- **Moving surfaces.** Coverage matched throughout the sweep. Accept the 47 differing winning IDs on Vulkan and four on DX12, affecting 37 and four resolved pixels respectively. Keep the separate eight-pixel difference between APIs on frames 91 and 226 distinct from each backend’s comparison against hardware.

Keep the 12.5–25 unit capsule fade opt-in. Reopen the [deferred investigations](#future-possibilities) if discrepancies increase materially or visible flicker appears.

## Stage 6 — Fuse skinning and rasterisation

Can we remove the posed centre buffer without losing the [approved Stage 5 appearance](#stage-5-results), and when is it faster to recompute a centre than to reuse one?

Keep CPU-evaluated matrices, the 8-byte source points, Classic outlines, 4× MSAA and independent character surfaces fixed. [Plan 18’s GPU pose experiment](plan_00018_voxel_rendering.md#compare-gpu-pose-evaluation-and-fusion) covers constructing matrices on the GPU. Measure the combination separately if both approaches prove useful.

### 6A — Audit allocations and establish the staged baseline

The [current compute shader](../../crates/bevy_voxel_anim/src/skin_centres.wesl) writes a `vec4<f32>` for each posed point. The [scratch allocator](../../crates/bevy_voxel_anim/src/render/skinning.rs) retains capacity after a large frame. Compare against staged compute. The production vertex path already avoids this allocation.

- [x] Trace allocation, upload and reuse in the renderer and [Stage 5 harness](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface.rs). Identify every consumer of posed centres, including projection, shading and verification.
- [x] Use [Plan 35’s memory accounting](archive/plan_00035_surface_storage.md#6c1--bound-verification-memory) to record live and reserved bytes for source points, poses, centres, projected records, tile lists, winners, ordering scratch and readbacks. Separate shared, per-character and per-view costs. Sample startup, steady state, peak and retention after returning to a smaller scene.
- [x] Record the staged control’s revision, adapter, backend, build flags, cameras, effects, point counts, dispatches and capture hashes. Match the [Checkpoint B fixtures](#stage-5-results) and identify which buffers only exist for verification.

#### 6A allocation trace · `1b49a41`

- **Live compute.** [Range mapping](../../crates/bevy_voxel_anim/src/render/skinning.rs) packs the visible union by character slot. Masked submission reserves candidate ranges. A shared pose does not merge two character ranges. The first allocation fits exactly, later growth uses at least 1.5× the old capacity (rounded down, subject to device limits), and returning to a smaller scene retains capacity.
- **Dispatch and reuse.** [Preparation](../../crates/bevy_voxel_anim/src/render/skinning/dispatch.rs) builds 16-byte jobs and a 4-byte start offset per addressed slot, including gaps. A changed output, mask binding or input list rebuilds bindings. Unchanged poses, mask contents and kernel permit reuse. [Billboard vertices](../../crates/bevy_voxel_anim/src/skinned_billboard.wesl), High visibility and diagnostic projection read the same centres. [Surface composition](../../crates/bevy_voxel_anim/src/surface_composite.wesl) reads posed Y only for the sweep.
- **Standalone control.** [Frame preparation](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster.rs) uploads each source page once per frame and a pose and skinning job per draw. It always skins, including in Stage 5’s fused comparison. Direct and packed raster bindings, hardware reference, tile projection and the staged [collector](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/effects.wesl) consume centres. The motion oracle also reads them back on differing samples. Keep references separate in 6B so none forces a centre allocation in the fused process.

**Deliverable** — A repeatable staged control and a byte budget for each phase. Distinguish allocations we expect to remove from those both paths still need.

One 16-byte write and one 16-byte read per updated point imply 32 bytes of logical centre traffic. The last column assumes one view, every point updated and read once per frame at 60 FPS. Caches, repeated passes and paused reuse change actual device traffic. These estimates cannot predict an FPS gain.

| Posed point instances | Source if all unique at 8 B | Centre payload avoided at 16 B | Logical traffic avoided at 60 FPS |
| ---: | ---: | ---: | ---: |
| 562,442 | 4.29 MiB | 8.58 MiB | 1.08 GB/s |
| 1 million | 7.63 MiB | 15.26 MiB | 1.92 GB/s |
| 5 million | 38.15 MiB | 76.29 MiB | 9.60 GB/s |
| 10 million | 76.29 MiB | 152.59 MiB | 19.20 GB/s |
| 100 million | 762.94 MiB | 1,525.88 MiB | 192.00 GB/s |

Repeated characters can share source bytes. Each independently posed instance currently needs its own centre range. Screen buffers scale with resolution, samples and concurrent views. For example, one 32-bit depth and one 32-bit ID per sample cost **63.28 MiB** at 1920 × 1080 with 4× MSAA before colour, extra layers and temporary storage.

#### 6A results

The [staged audit](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/budget.rs) ran on `1b49a41` with the 6A test changes, RTX 5070 Ti, driver 617.42, Vulkan and DX12 with static DXC. Both backends reported identical buffer sizes.

**Retention.** The production scratch allocator started empty. Feeding it 1,923 points allocated 30,768 bytes and repeating that demand reused the buffer. At 2,009 points it used 32,144 bytes of 46,144 reserved. At 562,442 points it allocated 8,999,072 bytes (8.58 MiB). The same allocation survived a return to 1,923 and then zero active points. The grid count was a synthetic capacity request. The separate standalone control allocates each frame afresh.

**Standalone peaks.** The table estimates concurrent GPU buffer payloads from allocation sizes and lifetimes. It excludes driver overhead, CPU mirrors and the hardware comparison path. The last column includes one blocking verification copy at a time. The largest copy holds the independent hits for one character.

| Classic fixture at 4× MSAA | Points | Compute dispatches including resolve | Rendering | With verification |
| --- | ---: | ---: | ---: | ---: |
| 320 × 320 cowboy, initial, repeat and return | 1,923 | 10 | 15.09 MiB | 21.34 MiB |
| 800 × 600 agent, flat bins | 2,009 | 10 | 55.50 MiB | 84.79 MiB |
| 800 × 600 close agent, two levels | 2,009 | 15 | 56.50 MiB | 84.79 MiB |
| 800 × 600 agent and panda, either depth order | 2,009 + 2,914 | 19 | 84.85 MiB | 114.15 MiB |

- Each character uses 8 bytes per source point, 16 per centre, a 1,088-byte pose, a 16-byte job and 832 bytes of draw parameters. Classic projects two 24-byte records per point. **Those 48 bytes remain in the tiled comparison** even if 6B removes centres.
- At 800 × 600 the fine list used 48,344–172,892 bytes of 4 MiB, plus 90,120 bytes of metadata and a 4-byte status. Close range added 24,604 bytes of IDs in 1 MiB and 1,564 bytes of metadata. Both levels share projected records and status.
- Each gather holds 8 bytes of winner, 4 of colour and 16 of independent hit per sample. The first character’s 29.30 MiB of hits stays live through the second gather. Resolve compares both depths directly and adds 32 bytes of effects and a 7.32 MiB output (16 bytes per pixel). There is no separate sorting buffer.

**Reproduction.** Build with `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe,bevy/statically-linked-dxc --lib`. Run the test executable with `--ignored --nocapture --test-threads=1 profile_staged_budget` through `tools/gpu-benchmark/supervise.py` once per backend. Set `RWR_DIR` and a fresh `RWR_SURFACE_OUTPUT`. Use the 320 × 320 pilot (`RWR_RASTER_PILOT=1`) first, then unset it. The supervisor used a 2,048 MiB peak allowance, 128 MiB resize allowance, 2,048 MiB reserve and 120 s deadline. Both runs recovered. Sampled whole-board growth was 219 MiB on Vulkan and 182 MiB on DX12. These observations cannot establish frame time or per-process VRAM.

**Parity.** The seven solid [Stage 5 stills](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review.rs) use the same cameras and `running` pose at 0.1 s. Frame 75 uses the cowboy’s height sweep at 2.5 s, target `(0, 27.5, 0)` and camera offset `(14, 9, 88)`. All eight RGBA8 hashes per backend matched the corresponding `e28de2d` captures. This checks selected outputs only. Keep the full motion and capsule checks for 6C. Logs live under `target/compute-rasterisation/1b49a41/final-{vulkan,dx12}/` and the input and capture hashes under `experiments/compute-rasterisation/1b49a41/staged-{vulkan,dx12}.json`.

### 6B — Remove the posed centre buffer

Stage 5’s [`project_fused`](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/effects.wesl) proved that projection can read source points and matrices directly. That probe still prepared centres and re-skinned every occupied sample. Keep it for Stage 5 comparisons and isolate the new path before timing.

- [x] Split frame setup so the fused path can run in a fresh process without creating, binding or populating a centre buffer. Omit the centre offsets and standalone skinning dispatch. Retain the staged path as the control.
- [x] Decode XYZ and the bone index, apply the pose, character and camera transforms, then project both footprints from the local centre. For direct rasterisation, compete for samples in that invocation. For tiled rasterisation, retain the matching list passes and account for projected records. Keep binning identical within each comparison.
- [x] Keep reverse-Z depth, outline bias and deterministic tie order. Reuse packed 64-bit selection where supported and the split depth and ID passes otherwise. Count any repeated transforms in the second pass.
- [x] Fetch winning colours and bind-space heights from the packed point. Uniform opacity and the capsule factor need no further skinning. For a posed-height sweep, re-skin the winning point to recover unbiased Y. A reconstructed sample position can differ from the original centre, especially on an outline.
- [x] Prove zero centre allocation, uploads and dispatches with fresh-process counters. Report any replacement storage, including projected-point caches, against 6A.

**Acceptance** — An isolated fused run produces a complete frame without a staged preparation pass. Record gross centre bytes avoided and net allocation change separately.

#### 6B results

**Verified in the standalone experiment** on `adc472f` with the 6B working tree. The [fused frame](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster.rs) creates no centre buffer, centre bindings, skinning job uploads or standalone skinning dispatches. The draw uniform uses the former offset word for the layer count. The production renderer is unchanged.

- [Direct traversal](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster.wesl) uses one transform per point for packed selection. The split fallback transforms each point again for owner selection. Both resolve colour by rank without another transform. Direct packed, direct split and tiled results agreed on owner, depth and colour at every tested sample on both backends.
- [Tiled projection](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/effects.wesl) shares one local centre across both footprints. The flat and two-level lists kept identical used and reserved sizes. Classic still needs 48 bytes of projected records per point. The tiled path drops from 10 to 9 dispatches for a flat view, 15 to 14 for close range and 19 to 17 for a pair, excluding verification.
- Solid frames required zero winner transforms. The pose-free collector reads colour and bind height from the point page. A uniform capsule factor uses the same route. The cowboy sweep at frame 75 required **50,184 additional transforms** for occupied samples after projecting 1,923 points. These are logical counts from dispatch sizes and occupied samples. Measure the cost in 6D.

| Fixture | Gross centre bytes avoided across gathers | Fused render peak | Peak reduction |
| --- | ---: | ---: | ---: |
| Cowboy | 30,768 | 15.06 MiB | 30,784 B |
| Agent, flat | 32,144 | 55.46 MiB | 32,160 B |
| Agent, two levels | 32,144 | 56.47 MiB | 32,160 B |
| Agent and panda, either order | 78,768 | 84.81 MiB | 46,640 B |

The peak estimate includes the removed 16-byte job. The pair gathers sequentially, so only the panda’s 46,624 centre bytes overlap the first character’s retained hits. No replacement buffer was needed. Whole-board sampling could not distinguish these small savings.

**Checks.** Used the [6A release build and supervision settings](#6a-results) on the same adapter. Ran `profile_fused_budget` in fresh processes, first the small pilot, then all fixtures. Rechecked `profile_staged_budget` after refactoring the shared bindings. All runs recovered. Each path matched all eight 6A capture hashes and declared settings on each backend. The staged byte budgets reproduced exactly. Logs are under `target/compute-rasterisation/adc472f/` and `compare-captures` reports under `experiments/compute-rasterisation/adc472f/`. Release library tests passed (201 active, 127 ignored), formatting passed and focused release Clippy reported the existing 45 warnings outside the standalone harness. Full motion, capsule and hardware comparisons remain in 6C. No timing conclusion yet.

### 6B.5 — Evaluate per-point effects during projection

**Decision** — Start with A on the fused tiled path. Compile a separate WESL variant for characters without active effects. Keep B available for direct traversal or if early RGBA8 rounding visibly harms fades. Keep [6B](#6b-results) as the full-precision sweep reference.

At frame 75, the 1,923-point cowboy needed 50,184 additional position evaluations because many winning MSAA samples referred to the same point. The projection invocation already knows that point’s posed height. Aim for **1,923 position evaluations and zero additional winner transforms** for this tiled fixture. A evaluates hidden points too. Measure the trade-off in 6D.

#### A · Reuse the tiled candidate colour

- [x] Introduce a small [per-point WESL function](plan_00027_point_cloud_render_strategies.md#per-point-effects) after skinning and before projecting the two Classic footprints. Start with the existing boots-to-hat curve using unbiased, posed model-space Y. Keep bind-space height as a distinct visual experiment.
- [x] Compute the fade factor once in floating point. Apply it to the main and outline colours, preserving their respective RGB and source alpha. Pack each result once into the existing 24-byte [candidate](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/candidate.wesl). Keep source points immutable.
- [x] Carry the winning colour from [tile shading](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact.wesl) through [collection and resolve](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/effects.wesl). Bypass the source-colour reload in `collect_static` and the second sweep in `shade`. Apply uniform opacity and the camera capsule factor once at composition. Premultiply once in linear space.
- [x] Preserve depth, ownership and tie order even at zero alpha. Only the nearest sample of each character contributes. A fading foreground character must still reveal an independently resolved character behind it.

#### WESL specialisation

- [x] Compile effects-off and effects-on projection variants using WESL conditional compilation. The off variant must omit effect evaluation and effect-only bindings. Check the compiled entry points and preserve the current no-effect captures.
- [x] Select the variant per compatible draw or batch. Keep effect values in character data. Exercise mixed characters and toggling mid-animation without changing draw priority, recompiling for each value or losing a pending effect. Record pipeline count and batch splits.

#### B · Optional full-precision storage

[Direct rasterisation](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster.wesl) projects a point and immediately competes for each covered sample. The footprint stays local. Only depth and rank survive selection, so the later colour pass has no candidate from which to fetch a baked fade. Keep the current direct reference initially.

- [ ] If direct effects or precision require it, try one `f32` fade factor per affected point, shared by both layers. Write it during projection and look it up by winning point ID. For split selection, write only in the first pass. Budget 4 bytes per point and invalidate on pose or effect changes. Compare with A and the 6B reference before adoption.

**Review before 6C** — Check frame 75, a mid-fade edge and an overlap on Vulkan and DX12. Require matching coverage, IDs and depth. Compare linear colour and final alpha against the reference, including quantisation, banding and outline edges. Record additional storage, dispatches and logical transforms. Decide whether A advances alone or B needs a trial.

#### 6B.5 results

**Review approved** — Retain A for tiled rendering. Keep the 6B reference for direct traversal and reserve B for a demonstrated precision or direct rendering need. The source point stays at 8 bytes, each projected candidate at 24 bytes and each independent hit at 16 bytes.

On `15cc861` with the 6B.5 working tree, [projection](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/effects.wesl) evaluates the posed height curve once per point. It rounds only the resulting alpha byte for each layer. Tile shading keeps the winning colour even at zero opacity. Collection reads depth and colour alone. The compositor still receives character-wide opacity, with the height curve disabled.

- **Work.** Cowboy frame 75 covered 44,798 main and 5,386 outline samples. The tiled sweep now needs 1,923 logical position evaluations and zero winner transforms, down from 52,107. This is a work count derived from coverage and shader paths. Timings remain in 6D.
- **Storage and pipelines.** Two precompiled fused projection variants share the list passes and one projected-colour collector. Only an active draw binds the 8-byte edge and width uniform. No new per-point buffer or dispatch. The standalone harness already gathers one character per draw, so switching variants added zero batch splits. Production batching remains untested.
- **Ownership.** The [comparison](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/projection.rs) found identical coverage, owner IDs, depth bits and sample RGB across flat and two-level bins. A half fade preserved distinct source and outline alphas. A fully faded red winner hid a deeper blue point in the same cloud and revealed the separate green cloud.
- **Rounding.** All seven unaffected stills matched their 6A hashes on each backend. Switching the sweep on, off and on again at frames 75–77 preserved the exact inactive image. In frame 75 the RGBA8 result changed 1,085 of 102,400 pixels, including 927 alpha changes. Every channel differed by at most one byte value. Maximum absolute premultiplied linear channel error was 0.001961 across the sweep checks. No obvious new banding or outline change in the inspected frame. Close and overlapping views in both depth orders combined a sweep with 0.625 uniform opacity. Final alpha differed by at most one step. Full motion review remains in 6C.

**Reproduction.** Use the [6A release flags and supervisor limits](#6a-results) with `profile_projected_effects` on the RTX 5070 Ti, Vulkan and DX12 with static DXC. Both pilots and full runs recovered. Verification holds the reference and candidate surfaces concurrently. Logs and images are under `target/compute-rasterisation/15cc861/verified-{vulkan,dx12}` and the corresponding `-images` directories. The verified runs sampled 475 MiB of whole-board growth on Vulkan and 437 MiB on DX12. These include verification overhead. Local capture manifests and hash comparisons under `experiments/compute-rasterisation/15cc861/` identify only `motion-75.rgba` as changed. Release library tests passed (201 active, 128 ignored), formatting passed and focused release Clippy reported the existing 45 warnings outside this harness.

<a id="62--preserve-depth-and-transparency-without-stored-centres"></a>

### 6C — Verify surface and image parity

- [x] Reuse [Plan 35’s compact depth and owner record](archive/plan_00035_surface_storage.md#7a--layout-and-decode) on both paths. Keep the 16-byte control. Verify that each winning ID resolves to the correct character, point and layer.
- [x] Check the selected 6B.5 variant against the full-precision sweep throughout the reveal and return. Isolate early alpha rounding from visibility differences. Verify unaffected characters remain identical with both variants active in one view.
- [x] Compare staged and fused coverage, winner IDs, depth for matching owners and resolved RGBA on Vulkan and DX12. Check the seven reference views, motion, skinning bypass, CPU rotation methods and frozen captures. Use the [capture hash workflow](../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) before regenerating historical evidence.
- [x] Replay the full boots-to-hat reveal and return, uniform half opacity, the [12.5–25 unit capsule](#stage-5-follow-up--capsule-fade) and overlapping characters in both orders. Apply opacity once per character’s winning sample before blending independent surfaces as in [Stage 9.4](#94--investigate-overlapping-transparency).
- [x] Compare any new differences with the staged result on the same backend. Keep the accepted hardware discrepancies separate from changes introduced by fusion. Investigate new flicker, missing outlines, lost background surfaces or unexpected ties before timing.

**Acceptance** — Explain all new mismatches and retain matched evidence for both paths. The Stage 5 exceptions apply only to the measured cases.

#### 6C results

**Verified on `ef554fb` plus the [6C harness](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/parity.rs).** Each backend completed 442 paired image comparisons covering 538 character surfaces per path. Both paths used one device per run. The harness kept each character’s winners separate, converted the selected rank into Plan 35’s 8-byte depth and point/layer owner, then decoded the winning candidate for the compositor. Every decoded hit matched its path’s original 16-byte control. These conversion passes and readbacks are for verification only. Exclude them from 6D.

- **Selection.** Staged and fused coverage, owner IDs, depth bits and sample RGB matched exactly on each backend, including fully faded winners. Source colours and black outlines matched the owning model and layer. The seven solid and seven half-opacity Classic stills matched their Stage 5 hashes, including both overlap orders. The 90-frame capsule flight matched its tuned reference. When the cowboy vanished the panda alone produced the same image.
- **Motion.** The staged 324-frame reveal and return matched Stage 5. Fused frame 75 matched 6B.5 A. Across 33,177,600 resolved pixels, early RGBA8 rounding changed 287,269 on Vulkan and 287,270 on DX12 across 264 frames. Maximum alpha difference was one byte step. Maximum premultiplied linear channel difference was 0.001961. In both mixed views the solid panda retained identical sample colours while the agent faded. Resolved bytes differed by at most one step there.
- **Near transparency.** Unpremultiplication amplifies tiny errors. On frame 292, a sample of the resolved image went from straight RGBA (175, 103, 0, 1) to (0, 0, 0, 1). At zero byte alpha even the full RGB range can differ invisibly. Where both alpha bytes were at least 128, straight RGB differed by at most one step. Keep premultiplied colour and separate alpha checks for fades.
- **Backend differences.** Of 23 capture files per path only the sweep differed between APIs. Exactly the [same eight pixels as Stage 5](#stage-5-results) differed on both paths at x = 166–169, y = 105 on frames 91 and 226. No new locations appeared. These comparisons used retained hardware evidence and fresh compute runs. No hardware exception was applied to staged versus fused selection.
- **Playback.** Identity skinning bypass, shortest arc, local transport and corrected SLERP matched on both paths. Reusing each frozen pose after another draw reproduced its original image. This exercised standalone snapshots. Interactive F12 and performance remain outside this check.

**Reproduction.** First checked the Stage 5 and capsule manifests with `compare-captures` (51/51 per backend). Used the [6A release flags](#6a-results) and `profile_surface_parity` under `tools/gpu-benchmark/supervise.py` with a 300 s deadline. Both pilots and full runs recovered on the RTX 5070 Ti, driver 617.42. Sampled whole-board growth was 475 MiB on Vulkan and 437 MiB on DX12 with static DXC. Logs and matched images are under `target/compute-rasterisation/ef554fb/full-{vulkan,dx12}` and sibling `-images` directories. Four local SHA-256 manifests are under `experiments/compute-rasterisation/ef554fb/`. Release library tests passed (202 active, 129 ignored). Formatting passed. Focused release Clippy reported the existing 45 warnings outside the harness.

### 6D — Benchmark staged and fused rendering

Use the [GPU benchmark harness](archive/plan_00036_gpu_benchmark_harness.md#review-log) with supervised release runs. Keep captures and diagnostic counters outside timed passes.

| Workload | What to isolate |
| --- | --- |
| One moving camera with animated characters | Saving the centre write, read and pass boundary |
| Paused pose with camera motion | Reuse of unchanged staged centres |
| Overlapping cameras and a frozen F12-equivalent view | Repeated transforms per view and reuse for identical source and pose inputs |
| Full grid, partial grid and close-up | Point count, projected area and repeated shading of a large winner |

- [x] Establish run-to-run variation with staged repeats, then alternate staged and fused runs at matching resolution, quality, binning and winner format. Compare 8-byte and 16-byte winner storage separately at equal capacity and equal byte budgets.
- [x] Compare 6B with 6B.5 at zero, partial and full effect participation. Record pipeline switches, point evaluations, winner transforms, memory traffic and timing. Include mostly occluded characters and close-ups.
- [x] Count dispatches and transforms by view and pass. Record distinct winning points, point-page reads, samples requiring posed Y and repeated transforms per winner. Use uniform opacity as the zero-extra-transform control against the [staged sweep](archive/plan_00035_surface_storage.md#7c-matched-slots).
- [x] Report per-pass GPU time, frame median and p95, peak and retained allocation bytes and device-reported VRAM. Record bandwidth, register pressure, occupancy and spills where tools permit. Label estimated traffic separately.

**Decision** — Proceed to 6E only if the measurements identify repeated work worth sharing or caching. Otherwise record why and proceed to 6F.

#### 6D results

**Fusion helped animated individual views. Staging won grid projection.** The [release replay](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing.rs) used `20c82bb` plus 6D on the RTX 5070 Ti, driver 617.42. [All timings and allocation counts](ref/plan_00025_fusion.csv) include both submission orders. No production renderer changed.

**Warmed GPU median in µs.** Columns show staged / fused with late effects (6B) / fused with baked RGBA8 (6B.5 A). The last two columns show serial p95 in µs for staged → A, including CPU encoding, submission and the synchronous app update. Each row uses the same 4× sample pattern, Classic layers, binning and 16-byte hits. The two grid rows isolate the front of the pipeline.

| Workload | Vulkan GPU | DX12 GPU | Vulkan serial p95 | DX12 serial p95 |
| --- | ---: | ---: | ---: | ---: |
| Moving cowboy | 133.8 / 123.4 / 125.8 | 137.2 / 128.8 / 129.2 | 514 → 536 | 633 → 602 |
| Paused, moving camera | 113.4 / 113.5 / 115.3 | 121.4 / 121.6 / 120.9 | 492 → 427 | 675 → 721 |
| Two views sharing the pose | 247.1 / 239.4 / 242.9 | 253.1 / 246.5 / 248.5 | 658 → 643 | 754 → 724 |
| Live and frozen views | 255.4 / 248.2 / 251.4 | 258.8 / 252.1 / 254.2 | 605 → 560 | 708 → 706 |
| Cowboy sweep | 135.2 / 126.7 / 124.6 | 142.4 / 133.9 / 130.1 | 358 → 502 | 594 → 615 |
| Close sweep | 204.9 / 196.2 / 195.6 | 183.9 / 196.1 / 172.8 | 519 → 487 | 638 → 673 |
| Overlap, neither swept | 278.8 / 259.3 / 264.3 | 291.5 / 267.5 / 267.5 | 653 → 617 | 740 → 705 |
| Overlap, front swept | 280.2 / 262.2 / 262.4 | 296.2 / 274.3 / 269.2 | 745 → 677 | 832 → 742 |
| Overlap, both swept | 286.0 / 265.6 / 266.5 | 303.4 / 278.7 / 268.7 | 832 → 748 | 689 → 709 |
| Full grid, projection only | 494.3 / — / 563.4 | 411.5 / — / 506.7 | 1,074 → 1,192 | 996 → 1,149 |
| Partial grid, projection only | 369.1 / — / 437.5 | 318.7 / — / 389.3 | 860 → 1,046 | 959 → 788 |

**What the replay measures**

- The small scenes alternate two prepared cameras and two CPU-evaluated poses from vanilla `running`. Paused playback fixes the pose. The second view either shares the first view’s staged centres or retains a different frozen pose. The GPU repeats skinning inside each moving staged frame. CPU sampling, asset uploads, interactive F12 and presentation are outside the measurements. The flattened list uses 320 × 320. The close sweep uses two-level bins at 512 × 512.
- Each character independently projects both layers, builds lists, shades and gathers. One flat animated view takes 10 staged dispatches or 9 fused. Close takes 15 or 14. Two views take 19 or 18 with one live pose. Two independently staged actors take 19 or 17. A paused staged view takes 9. Only the mixed pair changes between the two projection specialisations within a frame, once. Every pair resolves the two surfaces together.
- Of the rear agent’s 39,626 and 40,418 occupied samples, 36,913 and 37,457 lay behind the panda. Late shading still has to process them when swept. At frame one, sweeping neither, the front, then both required 0, 69,713 and 109,339 extra transforms respectively. A stayed at 4,923 transforms. The two independently rounded alphas produced a maximum observed premultiplied difference of 0.002545 on DX12, within the combined two-surface bound. Inactive outputs stayed exact.
- The 1,923-point cowboy sweep had 50,184 / 49,783 occupied samples from 708 / 716 distinct points. Close had 354,434 / 339,252 from 507 / 480 points, about 700 uses per winning point. A removed all extra transforms. Late and baked close timings were within the Vulkan noise floor. DX12 saved 23.3 µs in warmed blocks. The size of that gain varied under alternating submissions.
- Grids reuse Stage 1’s 1080p orders and add Classic outlines. Both paths produced byte-identical candidate arrays. A single batched skinning dispatch served 274 or 211 staged projection calls. Fusion removed that dispatch but lengthened projection by more than it saved. The earlier grid shader selects one global winner, so this test stops before binning to preserve separate character surfaces. These are **front-end costs only**. Full grid compositing and its memory cost remain unmeasured here.

**Memory and traffic**

- One moving view saves 30,784 bytes of live payload by dropping centres and a job. An active A sweep adds 8 bytes. The shared pair saves 29,696 bytes, the frozen pair 60,464 bytes. Full and partial grid projection save 8.81 and 6.66 MiB respectively. The CSV counts active bindings per replay, including reserved lists. It excludes unrelated direct-draw buffers, queued fixture copies, verification and timestamp scratch. Allocation retention across frames is deliberate. The production allocator’s high-water behaviour remains as measured in 6A.
- Logical traffic estimate for N points and V views of a shared pose, before caches and compiler optimisation. Staging reads N position words on update, writes 16N centre bytes and reads 32NV centre bytes for two layers. A reads NV packed positions and writes no centres. Both write 48NV candidate bytes and read up to two colour words per point per view for valid footprints. Late shading adds one position and bone lookup per swept winning sample. At close range that is 354,434 extra point accesses on the first pose. Inactive 6B reloads source colour and bind height per winner. A reads the winning colour from tile output. Hardware bandwidth, register usage, occupancy and spills were unavailable.
- The [direct storage test](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/slots.rs) isolates one baked cowboy sweep. Both variants write their final surface during tile shading. The 8-byte variant resolves colour through the winning candidate. The 16-byte hit carries colour. Both match the reference resolve. At 320 × 320 the compact surface saves 3.13 MiB. At 800 × 600 it saves 14.65 MiB. Reserving double the compact capacity spends the same bytes as wide while touching the same active samples. Unused headroom alone is no reason to allocate more.

| GPU median µs, wide → compact → compact at equal byte budget | Vulkan | DX12 |
| --- | ---: | ---: |
| 320 × 320 | 108.4 → 106.0 → 105.2 | 102.1 → 95.8 → 95.4 |
| 800 × 600 | 144.4 → 138.6 → 132.8 | 143.4 → 124.7 → 124.7 |

**Reproduction and controls.** Use the [6A release features](#6a-results), filter `profile_surface_timing`, the [Stage 4D grid CSVs](#4d2-results) in `RWR_GRID_FRAMES` and the single-process supervisor with `--peak-mib 2048 --resize-mib 512 --reserve-mib 2048 --deadline 300`. Run a small `RWR_RASTER_PILOT=1` first, then unset it. Run Vulkan, DX12, then DX12 and Vulkan with `RWR_REVERSE=1`. Static DXC on DX12. Use fresh processes and unset optional switches when disabled. Local logs live under `target/compute-rasterisation/20c82bb/`.

- Each scene starts with two identical controls. Each variant has 12 warm-ups, 36 endpoint samples and a separate 36-sample phase replay per order. The CSV combines 72 samples for medians and nearest-rank p95. Paired deltas are median differences by matching input and step. The A/A estimate is the largest absolute median paired difference across control pairs and orders. Projection includes clears. Bin time includes counts, scans and scatter. Phase medians need not sum to total time.
- The initial alternating run (`RWR_INTERLEAVE=1`, binary SHA-256 prefix `09132937`) exposed a first-frame order effect. In the forward DX12 full grid, a duplicate staged control measured about 412 µs after staged and 542 µs after fused. The warmed follow-up (`block-*`, prefix `44FA24F7`) runs each method consecutively. Both orders confirmed the grid slowdown even after warm-up. The warmed full-grid A/A estimate fell below 1 µs on both APIs. Avoid per-frame switching based on this evidence.
- All pilots and eight full trials recovered. Whole-board growth peaked at 477 MiB on Vulkan and 694 MiB on DX12. After dropping replay resources, the warmed end boundary was within 2 MiB of the pre-suite reading. Release plugin tests passed (203 active, 130 ignored). Formatting passed and focused release Clippy retained the existing 45 warnings outside the harness.

### 6E — Test local sharing and selective caching

**Deferred after 6D.** A already eliminates repeated winner transforms without sharing or a height cache. Recomputing a second view still beat staging in both two-view tests. The grid penalty appeared with a single projection per point and no winner shading. Chunks cannot remove a repeated transform there. Reopen if a later workload shows a reuse bottleneck. The tasks below remain unrun.

- [ ] If neighbouring lanes reuse a transform, test a workgroup-local batch against the per-invocation variant. A batch of 128 four-component centres needs 2 KiB before other scratch. Keep all lanes participating in required barriers.
- [ ] If repeated winner shading still dominates, reuse the [6B.5 option B](#b--optional-full-precision-storage) measurements or trial that buffer before adding a separate height cache. If reuse spans views or passes, test bounded chunks of centres. Define cache invalidation for changes to pose, source or effect inputs.
- [ ] Repeat the affected 6C and 6D controls. Include scratch, synchronisation and uneven workgroup costs. Retain a variant only if its benefit survives those costs and run-to-run variation.

### 6F — Select the architecture

- [x] Summarise image parity, transforms, dispatches, GPU time, frame p95 and net memory by workload. Record the limitations of each backend and any skipped experiments.
- [x] Recommend staged, fused or workload-specific rendering. For a mixed strategy, identify the measured crossover, selection cost and fallback. Keep the existing renderer available throughout research.

#### Checkpoint C decision

Use **staged skinning as the general research baseline** for Stage 7. Retain fused A for individual animated views and comparison runs. Keep compact 8-byte winners. Preserve the existing viewer and export paths.

- **Quality.** [6C](#6c-results) preserved IDs and depth. A’s early alpha rounding remains bounded per character. Keep the full-precision control for regression checks and leave B reserved.
- **Frame time.** Fusion saved about 8 µs on the moving cowboy and 9–11 µs on the close sweep. Paused results were flat or slightly slower. Saving GPU time did not consistently lower serial p95. The 274-character and 211-character grids favoured staging by 65–95 µs in projection, even with the skinning pass included. That is the stage affected by fusion. Whole-grid frame time remains open.
- **Memory.** Prefer compact winners at equal sample capacity. Their 14.65 MiB saving for a single 800 × 600 surface exceeds the entire full-grid centre saving. Keep these choices independent.
- **Selection.** The measurements bracket a change in preference between the small scenes and the large grids. They do not establish a point-count threshold. Keep selection explicit per fixture, fall back to staged and avoid a dynamic selector. Before revisiting this at Stage 8, vary character count at fixed total points, compare batched projection against one dispatch per character, and include the first frame after changing paths.

**Checkpoint C approved · 23 December 2026.** Defer 6E caching experiments and proceed to Stage 7 with the choices above. Recheck memory and frame time separately in Stage 8 as point counts grow.

## Stage 7 — Cull and cluster points

How much work can we skip **before skinning** while preserving every visible sample? Start with [Checkpoint C’s staged baseline](#checkpoint-c-decision), compact 8-byte winners, Classic outlines and 4× MSAA. Keep fused A as a separate comparison. Use the standalone harness through Stage 7. Live Bevy depth and scheduling belong to [Stage 9.5](#95--cull-whole-characters-and-clusters-before-skinning).

```mermaid
flowchart TD
    A[Eligible characters per view] --> B{7A posed or 7A.5 coarse CPU bound}
    B -->|Outside| X[Skip for this view]
    B -->|Fully inside| E
    B -->|Intersecting planes| C[7B · GPU bone bounds]
    C --> D[7C · Spatial clusters]
    D --> E[7D · Optional opaque depth test]
    E --> F[Union of required points per pose]
    F --> G[Skin once for all consuming views]
    G --> H[Project each view's survivors]
    E --> H
    H --> I[Bin and resolve independent character surfaces]
```

Start with 7A alone. Enable one additional test at a time and keep a switch to bypass each. A rejected group drops out of that view only. Uncertain bounds, missing data or a failed work list must leave a safe full-detail path.

### 7A — Cull whole characters

- [x] Reuse [Plan 18’s visibility masks](plan_00018_voxel_rendering.md#stage-7a--gpu-built-indirect-commands-and-counts), [frustum tests](../../crates/bevy_voxel_anim/src/voxel_visibility.wesl) and [masked skinning](../../crates/bevy_voxel_anim/src/skin_centres.wesl). Trace eligibility, the four side planes and near plane, outline padding, per-view bits and the shared union. Keep the uncullable fallback.
- [x] Build the unculled control from the **full eligible roster** for both grid cameras. The [6D partial replay](#6d-results) already submits 211 of 274 characters. Use that list to cross-check the fixed reference pose, never as the input to the culler. Preserve original draw order and include empty and fully visible views.
- [x] Compare unculled, existing CPU selection and GPU masks. Skip projection per view. Skip staged skinning only when no consuming view needs the same source and pose. A frozen capture with a different pose needs its own centres.
- [x] Pan a paused grid across a frustum edge. Test rapid turns, disjoint cameras, a changed pose, slot reuse and an outline alone entering the frame. On the first visible frame, initialise any previously skipped centres before reading them.

**Review** — Reconcile candidates, per-view survivors and union counts. Show the cost of the all-visible case alongside the partial-grid saving. Record which work is still issued for rejected characters.

#### 7A results

**Use CPU selection as the baseline for [7A.5](#7a5--coarse-cpu-culling-and-gpu-refinement).** It matched the control and skipped 63 projection dispatches on the partial grid. GPU masks saved the same point transforms but kept every eligible projection dispatch. Retain that path for a later comparison with a batched work list. Keep the unculled replay as the correctness control.

The [standalone trial](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling.rs) uses staged skinning, Classic main and outline layers, 4× sampling and 1920 × 1080 per grid view. The production renderer and public API are unchanged.

- [Extraction](../../crates/bevy_voxel_anim/src/render/visibility.rs) checks active views, inherited visibility, layers and range before testing bounds. The trial supplies eligibility explicitly. Both grid cameras start with the same **274 characters and 577,013 points** from the full Stage 1 roster, running at 0.35 s. The partial CSV only checks the survivors in original order.
- Bevy’s CPU sphere and oriented box tests and the existing GPU kernel use four sides and the near plane. The posed boxes include the larger billboard’s half diagonal and safety margin. Classic’s depth bias leaves XY unchanged. Missing bounds stay visible. The production skip flags bypass the frustum test.
- Each view selects projection independently. The union selects one skin job per draw across cameras. Two poses of the same source have separate centre ranges. CPU selection omits rejected work. GPU selection still launches one skin workgroup per eligible slot and one guarded projection dispatch per eligible draw and view. Both preserve original ranks. Partially written outputs need clearing before reuse. The GPU variant also pays that cost on a fully visible frame.

**Correctness.** Both backends matched every GPU mask word to the CPU oracle, every visible centre to the unculled control and every projected record byte for byte, including rejected ranges. These records fix coverage, original rank, layer, depth bits and RGBA. The [sample counter](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases.rs) replayed depth and rank ties once on the matching input. Counts below use a single opaque view and show main / outline separately. This comparison ends before GPU binning and composition. It does not measure independent transparent surfaces or final frame time.

| View | Visible characters | Points projected | Nonempty footprints | Distinct winning points | Winning samples |
| --- | ---: | ---: | ---: | ---: | ---: |
| Full and first reveal | 274 | 577,013 | 577,013 / 577,013 | 101,136 / 20,042 | 150,720 / 21,654 |
| Partial | 211 | 436,478 | 399,864 / 400,012 | 121,841 / 51,764 | 1,192,166 / 155,927 |
| Paused pan | 211 | 437,274 | 399,897 / 399,979 | 122,206 / 51,799 | 1,205,833 / 155,175 |
| Turn away | 0 | 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Disjoint left | 44 | 75,476 | 60,700 / 60,830 | 9,908 / 4,601 | 1,992,786 / 224,879 |
| Disjoint right | 44 | 97,013 | 84,911 / 84,983 | 10,381 / 4,837 | 1,936,040 / 231,458 |

The two disjoint views skinned 88 characters and 172,489 points once. Single-view skin counts equal projected points. The 65-unit pan changed membership at constant count. Empty-view buffers stayed cleared and the first frame back rebuilt every centre. First-reveal serial checks took 0.95–1.15 ms for CPU selection and 1.10–1.26 ms for GPU masks across four runs. These isolated observations include first-use effects. The 128 × 128 fixture retained 147 outline samples with zero main coverage and checked a frozen pose, hidden pose change, slot reuse and missing bounds.

**GPU median and serial p95 in µs.** Each cell gives unculled / CPU selection / GPU masks, averaged across forward and reverse runs. [Per-run timings, allocation and dispatch counts](ref/plan_00025_frustum.csv) include A/A, repeat controls and separate mask, skin and projection timings. Serial measurements include encoding, submission and synchronous app update.

| Workload | Vulkan GPU | DX12 GPU | Vulkan serial p95 | DX12 serial p95 |
| --- | ---: | ---: | ---: | ---: |
| Full | 471 / 472 / 549 | 412 / 412 / 518 | 959 / 1,052 / 1,198 | 1,077 / 1,039 / 1,197 |
| Partial | 465 / 377 / 496 | 407 / 364 / 467 | 1,058 / 837 / 1,095 | 918 / 964 / 1,064 |
| Empty | 411 / 17 / 335 | 354 / 45 / 312 | 955 / 385 / 850 | 763 / 556 / 928 |
| Disjoint pair | 838 / 199 / 937 | 981 / 293 / 853 | 1,810 / 547 / 1,849 | 1,750 / 690 / 1,728 |

- Partial culling skipped 140,535 transforms (24.4%). CPU selection saved 19% of GPU time on Vulkan and 11% on DX12. DX12 serial p95 rose on this workload. All-visible CPU selection was within the observed A/A spread (up to 4 µs). GPU masks cost an extra 78 / 106 µs when all were visible. The mask pass itself took about 11 / 5 µs. Projection including clears dominated. A GPU work list that omits rejected dispatches is worth comparing before choosing a live path.
- One view used nine 32-bit words per mask, 72 bytes with the union or 108 bytes for two views. No compact draw list was built. All paths reserved 26.4 MiB of candidate records per view and 8.8 MiB of shared centres. GPU masks added 18,828 bytes to the single-view control. Peak board memory above idle reached 479 MiB Vulkan and 437 MiB DX12 with all three variants resident. All guards recovered.
- Inputs, jobs and bind groups were prepared before timing. Rebuilding posed bounds separately took 13–15 µs for the roster and CPU selection 0.6–3.8 µs for a single view. Charge changing uploads, list construction and any extra barriers when comparing dynamic scheduling. These measurements do not establish a crossover for switching at runtime.

**Reproduction · `93147c9` plus 7A.** RTX 5070 Ti, driver 617.42. Run `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe,bevy/statically-linked-dxc --lib` (205 passed, 131 ignored). Workspace formatting passed. Focused release Clippy reported 45 existing warnings outside the trial. Historical staged hashes matched 23/23 retained files per backend by bytes only. Fresh controls above establish parity.

Use the [guarded harness](archive/plan_00036_gpu_benchmark_harness.md#review-log) with `RWR_DIR` and `RWR_GRID_FRAMES=target/compute-rasterisation/4323330/workload-run2-1080/frames`. Run the release test executable with `--ignored --nocapture --test-threads=1 profile_character_culling`. Qualify `RWR_RASTER_PILOT=1` on both APIs first. Unset it for forward Vulkan then DX12, then set `RWR_REVERSE=1` for DX12 then Vulkan. Each variant uses 12 warm-ups, 36 endpoint samples and 36 separate phase samples. Guard limits were 2,048 MiB growth, 512 MiB resize allowance, 2,048 MiB reserve and 300 s deadline. Local logs are under `target/compute-rasterisation/93147c9/`.

### 7A.5 — Coarse CPU culling and GPU refinement

Can a conservative character bound save more CPU time than the extra GPU work it admits? In [7A](#7a-results), rebuilding posed boxes took 13–15 µs for 274 characters. Testing them took only 0.6–3.8 µs per view. Measure the cost of the extra survivors before replacing the posed boxes.

- [x] **Bound the motion.** Precompute a model-space sphere per model for a documented range of poses. Bound joint travel and the reach of attached voxels through rotations, interpolation and blends. Include the bind pose, conservative world scale and the widest active billboard’s half diagonal in world units. Sampled keyframes alone cannot guarantee containment. Fall back to 7A’s posed bounds for unsupported clips, custom poses or invalidated data. Keep the draw if neither bound is reliable.
- [x] **Classify each eligible draw per view.** Test the four sides and near plane. Keep a small tolerance at the boundary. Preserve slot identity, draw order and the union of required poses across views.
- [x] **Pass on the remaining planes.** Give each survivor a five-bit mask in the existing frustum plane order. Check it against an all-planes reference in the standalone harness. Verify that a missing bound cannot accidentally grant a fully inside classification. Leave the GPU bone tests to [7B](#7b--cull-individual-bones).
- [x] **Check correctness.** Replay 7A’s full, partial, empty, pan, reveal and disjoint views. Add a near-plane crossing, an extended limb, a blend and an outline-only edge. Require exact same-backend parity with the unculled control. Count additional survivors relative to 7A separately from draws that contribute no visible samples.
- [x] **Measure the trade-off.** Compare against 7A CPU selection on Vulkan and DX12. Record precomputation costs, per-frame bounds and selection time, classification counts, mask uploads, extra skinning and projection work, GPU time and serial p95. Include the all-visible case and first reveal.

| Classification | CPU action | GPU frustum work |
| --- | --- | --- |
| Outside any plane | Omit the draw for this view | None |
| Fully inside all five planes | Submit with zero mask | Skip finer frustum tests |
| Intersecting or touching | Submit with the relevant bits set | Test only those planes in 7B and 7C |

**Review before 7B** — Choose the coarse sphere or 7A’s posed boxes as the CPU baseline. Retain 7A if savings fall within run-to-run variation or extra GPU work outweighs them. Either bound can provide the plane mask. A zero mask skips frustum checks only. Depth testing and [7D](#7d--test-hierarchical-depth-rejection) remain independent.

#### 7A.5 results

**Review decision · Retain 7A’s posed boxes for 7B.** The sphere cut CPU work but admitted enough extra draws to lose the saving on the partial grid and regress both disjoint runs. In 7B, try deriving the same five bits from the posed boxes and compare with all five planes enabled. Keep the sphere as a scaling experiment.

**Method.** The [sphere](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/coarse.rs) is centred on the model’s rest centre. For each occupied bone, take the greatest distance from that centre to the first joint across covered keys and add the farthest attached voxel’s distance from that joint in bind space. Take the maximum over bones and bind-pose points. Linear interpolation and blends keep the pivot inside the convex hull of the keys. Rigid rotation preserves the offset length even between keys. The grid covers `running` plus bind pose. The trial rebuilds the cache with its immutable inputs. Unknown poses fall back to 7A, retaining all five bits for survivors.

The largest absolute row sum of `AᵀA` bounds squared stretch under the world transform. Add the widest billboard’s half diagonal in world units after scaling. Keep a 0.001-unit margin at contact. A survivor’s five bits travel in the existing draw uniform’s spare `phase` word, with no extra buffer or upload bytes per draw. The harness compares reduced and all-plane decisions on the CPU using actual GPU centres. GPU bone tests begin in 7B.

**Near-plane finding.** Bevy 0.20.1’s `ViewFrustum::from_clip_from_world_no_far` uses `w + z` for plane five. The [standalone rasteriser](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/footprint.wesl) requires `z ≤ w`. The trial uses normalised `w − z` for bit 4, preserving Bevy’s side planes and the original 7A control. A 0.01-unit sphere at 0.11 units from the camera touches only the 0.1-unit near plane. At 0.05 units it is outside. Carry this correction into finer tests. Production culling is unchanged.

**Correctness.** The [edge cases and replay](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases.rs) matched the unculled control on Vulkan and DX12 for every submitted centre and all projected record bytes. This fixes original ranks, layers, sample coverage, depth bits and colour inputs to the downstream resolver. Full GPU composition was outside this comparison. No reduced-plane decision differed from testing all five. The silhouette-only fixture retained 147 outline samples and zero main samples. The extended limb, interpolated arc, production cross-fade, near-plane crossing, unsupported motion fallback, paused pan and first reveal passed. Historical staged hashes matched 23/23 retained files per backend by bytes only.

| View | Posed → sphere draws | Fully inside | Intersecting | Active plane bits | Extra draws | Sphere draws winning no samples |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Full and reveal | 274 → 274 | 274 | 0 | 0 | 0 | 0 |
| Partial | 211 → 217 | 177 | 40 | 45 | 6 | 16 |
| Paused pan | 211 → 216 | 177 | 39 | 44 | 5 | 16 |
| Empty | 0 → 0 | 0 | 0 | 0 | 0 | 0 |
| Disjoint left | 44 → 47 | 30 | 17 | 30 | 3 | 8 |
| Disjoint right | 44 → 48 | 30 | 18 | 35 | 4 | 12 |

The sphere dropped no 7A survivors. The partial view required 13,930 extra transforms and six extra projection dispatches. Only 45 of 1,085 possible character-plane pairs remained active. The disjoint union grew from 88 to 95 characters and from 172,489 to 186,789 transforms. These are [work counts](ref/plan_00025_coarse_work.csv). The benefits of skipping finer tests remain unmeasured.

**Time in µs, posed → sphere.** Average of forward and reverse results. CPU is the separately measured cost of rebuilding bounds and selecting draws. GPU is the warmed median through projection. Serial p95 covers encoding, submission and synchronous app update with resident inputs. It excludes preparing jobs, bind groups and uniforms. Compare the columns separately. [Timing CSV](ref/plan_00025_coarse_timing.csv) includes controls and phase costs.

| View | API | CPU | GPU | Serial p95 |
| --- | --- | ---: | ---: | ---: |
| Full | Vulkan | 17.0 → 5.7 | 469.9 → 469.5 | 941 → 1,152 |
| Full | DX12 | 17.1 → 5.6 | 411.5 → 412.5 | 1,003 → 1,016 |
| Partial | Vulkan | 17.8 → 6.1 | 377.4 → 389.2 | 860 → 1,033 |
| Partial | DX12 | 16.9 → 5.5 | 363.8 → 373.6 | 900 → 1,036 |
| Empty | Vulkan | 15.9 → 5.2 | 16.6 → 16.6 | 422 → 394 |
| Empty | DX12 | 15.1 → 4.8 | 45.5 → 45.5 | 605 → 541 |
| Disjoint pair | Vulkan | 17.2 → 5.4 | 197.8 → 294.8 | 530 → 670 |
| Disjoint pair | DX12 | 16.2 → 5.4 | 293.5 → 306.4 | 707 → 723 |

The largest GPU A/A median difference was 4.3 µs. The Vulkan pair regressed by 95.8 and 98.3 µs across the two orders. Projection including clears rose from 183.3 to 274.4 µs on average. The extra draws are verified. The disproportionate Vulkan cost remains unexplained. Investigate by sweeping the dispatch count at fixed point count before attributing it to a particular driver behaviour. First-reveal serial checks took 0.93–1.06 ms posed and 0.96–1.03 ms coarse.

**Reproduction · `87bb07c` plus 7A.5.** Follow [7A’s release and guard settings](#7a-results) with `profile_coarse_culling`. Both pilots and all four measured runs recovered. See `target/compute-rasterisation/87bb07c/final-*`. Computing 274 spheres took 1.65–1.83 ms once, with 5,480 bytes of optional sphere records and no grid fallbacks. Peak board memory above idle was 480 MiB Vulkan and 441 MiB DX12. Release library tests passed (207 passed, 132 ignored). Workspace formatting passed. Focused Clippy retained the 45 existing warnings.

### 7B — Cull individual bones

- [x] Start with the [7A.5 review choice](#7a5--coarse-cpu-culling-and-gpu-refinement). Compare GPU bone tests using all five planes with testing only the indicated planes. Skip fully inside draws when building frustum masks. A bone needed by any consuming view still needs skinning.
- [x] Reuse the bind-space boxes in [BoneBounds](../../crates/bevy_voxel_anim/src/bounds.rs). Transform each occupied bone’s box by its current skin and world matrices. Cover the wider billboard footprint and the outline depth shift. Check skinning bypass, non-uniform scale and invalid transforms.
- [x] Start with a per-bone visibility mask and stable point indices. Distinguish reading a point to identify its bone from actually transforming it. Compare skipping lanes with scheduling only the visible bone ranges if the masked pass still does substantial work.
- [x] Zoom the running pink cowboy until only the torso fills the frame. Check a raised hand, crossed limbs, the hat, boots, edge-only outlines and animation blends. Repeat with a second camera that still sees the hidden limbs.

**Review** — Compare with the chosen CPU baseline alone and retain 7A as a reference. Count bounds tested, point records read, transformations skipped and the cost of building and uploading masks. Keep the simpler path if whole-character rejection already captures the benefit.

#### 7B results

**Review decision · Keep 7A’s posed character boxes as the baseline for 7C.** Bone masks preserved the projected records, but even the boots close-up took roughly twice as long after skipping 66% of transforms. Keep the bone tests in the standalone harness. In 7C, measure the cost of grouping and remapping points with rejection disabled first.

**Method.** The [replay](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/bones.rs) starts from 7A’s surviving draws. The [GPU test](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/bones.wesl) assigns one 32-lane group per draw and view. Each occupied lane transforms a bind box by the current skin and world matrices, projects its half axes onto each plane normal and includes billboard and outline margins. Keep tangencies and uncertain cases. Use 7A.5’s corrected near plane. Skin the union of all views and project each view’s own mask.

| Variant | Work after CPU selection |
| --- | --- |
| Posed | Run 7A unchanged. Repeat the same path for A/A and the in-series control. |
| Five | Test five planes for every bounded survivor. Read each point’s bone before deciding whether to skin or project it. |
| Reduced | Seed fully inside draws directly. Test only remaining planes on intersecting draws. Keep all occupied bones when bounds are missing. With no jobs, replay 7A unchanged. |
| Ranges | Use reduced masks. Launch a group per bone slot for skinning and per slot and layer for projection. Hidden groups exit before point reads. Retained groups read a local ID per point to preserve rank. Static tables cost 4 bytes per point plus 136 bytes per draw. Empty groups still launch. |
| Refresh | Run reduced with four queue writes per active frame for mask seeds, jobs, planes and world matrices, even when unchanged. |

**Correctness.** All four variants agreed on the per-view masks and their union across 17 [scenes](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/bones/fixtures.rs) on both backends. Retained centres matched the unculled control and skipped centres stayed cleared. Each view’s 24-byte projection records matched the unculled control byte for byte, including ranks, coverage, depth and colour. The edge fixture kept 854 outline samples with zero main samples. These checks cover the input to rasterisation. They exclude final compositing.

| Scene | Occupied boxes tested, five → reduced | Plane test ceiling, five → reduced | Skin points, posed → retained | Saved |
| --- | ---: | ---: | ---: | ---: |
| Torso | 17 → 17 | 85 → 85 | 1,923 → 1,377 | 28.4% |
| Torso and wide camera | 34 → 17 | 170 → 85 | 1,923 → 1,923 | 0% |
| Boots | 17 → 17 | 85 → 51 | 1,923 → 654 | 66.0% |
| Full grid | 4,652 → 0 | 23,260 → 0 | 577,013 → 577,013 | 0% |
| Partial grid | 3,581 → 527 | 17,905 → 595 | 436,478 → 407,909 | 6.5% |
| Disjoint views | 1,490 → 408 | 7,450 → 578 | 172,489 → 156,508 | 9.3% |

The raised hand kept 774 points, the hat 1,050 and crossed limbs all 1,923. Adding a wide camera to either the raised hand or torso restored all 1,923 transforms while preserving the cropped view’s mask. The blend, skinning bypass, non-uniform scale, singular fallback and empty selection also passed. See [per-view counts](ref/plan_00025_bones_views.csv) and [work records](ref/plan_00025_bones_work.csv).

**GPU time through projection, µs.** Each cell averages the forward and reverse medians. The first number is Vulkan and the second DX12. Includes mask reset and testing when active, skinning, clears and both Classic projection layers. See [both orders, controls, phase medians, serial latency and p95](ref/plan_00025_bones_timing.csv).

| Scene | Posed | Five | Reduced | Ranges |
| --- | ---: | ---: | ---: | ---: |
| Torso | 15.0 / 8.2 | 29.0 / 17.7 | 29.1 / 18.1 | 27.4 / 15.1 |
| Torso and wide camera | 15.4 / 8.3 | 29.1 / 18.2 | 29.3 / 18.2 | 29.2 / 15.3 |
| Boots | 15.0 / 8.1 | 29.1 / 16.8 | 29.0 / 16.2 | 27.3 / 15.1 |
| Partial grid | 401.6 / 363.8 | 412.5 / 389.0 | 427.3 / 386.9 | 717.4 / 693.8 |
| Disjoint views | 184.0 / 294.6 | 203.9 / 290.7 | 204.2 / 291.3 | 316.0 / 483.7 |

- **Partial grid.** The reduced pass issued 31 jobs for 211 surviving draws. It still inspected 436,478 point records for skinning and the same count per projection layer. Ranges visited 407,909 per pass or layer, plus the ID lookups. These counts describe logical accesses. Physical memory traffic was not measured. Vulkan skinning saved about 1.7 µs, while masking took 12.1 µs and projection grew by about 18 µs. The slowdown held in both orders on both APIs.
- **Disjoint views.** Reduced saved 3.3 µs on DX12, but serial latency increased from 577 to 591 µs. Vulkan took 20.2 µs longer on the GPU. Neither close-up nor grid measurements justify adopting an extra pass.
- **Controls.** Whole character and full grid bypass reduced testing. Full-grid A/A medians differed by 254 µs on Vulkan and 314 µs on DX12 in forward order. Exclude those runs from performance conclusions. The [timing CSV](ref/plan_00025_bones_timing.csv) retains them.
- **Changing inputs.** Reduced job construction took about 2.6 µs on the partial grid, measured separately. Refresh wrote 20,800 bytes, compared with 26,560 bytes of inputs for five. Partial-grid serial latency changed from 741 to 795 µs on DX12 and 848 to 783 µs on Vulkan. Queue writes precede GPU timestamps. The serial comparison includes encode, submit and synchronisation noise, so it cannot isolate transfer time.

**Reproduction · `6e6c6f3` plus 7B.** Follow [7A’s release and guard settings](#7a-results) with `profile_bone_culling` on the RTX 5070 Ti, driver 617.42. Both final pilots and all four measured runs recovered. Peak board memory above idle during measurement was 222 MiB on Vulkan and 455 MiB on DX12. See `target/compute-rasterisation/6e6c6f3/{pilot2,forward,reverse}-{vulkan,dx12}/`. Historical staged captures matched 23/23 retained hashes per backend by bytes only. Release library tests passed (208 passed, 133 ignored), workspace formatting passed and focused release Clippy retained the 45 existing warnings.

### 7C — Group nearby points within each bone

- [x] Build immutable clusters within one rigid bone. Start with 64 points, then compare 32 and 128 at the same point count. Record partially filled groups, bound sizes and metadata bytes per model. Share static data across instances.
- [x] Compare original order with a spatial order such as Morton order. Time reordering alone with rejection disabled, then enable cluster tests. Preserve the original point ID, character, layer and tie priority through an explicit remap. Keep the source model unchanged.
- [x] Compare a visibility bit per cluster with a compact list of surviving jobs. Try one workgroup per cluster first. Consider GPU-written dispatch counts only if empty workgroups are costly. Exercise empty lists, tails, page boundaries and capacity overflow.
- [x] Test a dense torso, thin limbs, scattered points, repeated models with independent poses and equal-depth points in different clusters. Include a fully visible grid where every cluster survives.

**Review before 7D** — Select the simplest full-detail strategy supported by the timings. Record the point distribution, survivor fraction, list traffic and worst regression. Carry the unculled control forward even if no cluster size wins.

#### 7C results

**Review decision · Carry 7A’s posed character boxes into 7D.** Keep the unculled control. None of the cluster sizes earned back its projection cost on the partial grid or disjoint cameras. Keep clusters available for the opaque wall experiment where one occluder could hide much more of a model. Defer GPU-written dispatch counts. Even the compact list with zero empty groups and its preparation excluded was slower on the grids. [Plan 38](archive/plan_00038_subgroup_and_wave_research.md#stage-2--revisit-projection-and-culling) records the deferred trial with contiguous projection and wave operations.

**Method.** The [layout](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/clusters/layout.rs) partitions each rigid bone in source order or in stable Morton order using nine bits per axis. Instances sharing a source range reuse its immutable boxes, spans and local IDs. Poses and skin destinations stay independent. The [replay](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/clusters.rs) tests 64, 32 and 128 points per group. For each width and order, run all groups first. Then test boxes against the remaining planes on the CPU with 7B’s near plane, outline shift and padding. Compare a packed visibility bit per job with a compact CPU list that launches only survivors. The [shader](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/clusters.wesl) skins the union and writes both projection layers at their original point ranks.

**Static cost for 274 models and 577,013 points.** Includes 4 bytes per local ID, 8 per span and 32 per CPU box. Excludes allocator overhead and per-instance work. Diagonals are means in model units. See [layout data](ref/plan_00025_clusters_layout.csv).

| Width | Clusters | Short groups | Mean diagonal, source → Morton | Static MB | Per model, bytes |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 11,271 | 4,591 | 11.18 → 10.41 | 2.76 | 2,172–28,016 |
| 32 | 20,300 | 4,524 | 10.08 → 8.53 | 3.12 | 2,292–31,696 |
| 128 | 7,013 | 4,608 | 11.79 → 11.40 | 2.59 | 2,148–26,176 |

**GPU time through projection, µs.** Source order with 64-point groups. Each cell gives Vulkan / DX12. Average of forward and reverse medians except for the full grid, where the forward A/A controls differed by 813 µs on Vulkan and 307 µs on DX12. Use the reverse run alone for that row. [Timing data](ref/plan_00025_clusters_timing.csv) retains both directions, serial latency, phase timings and every size and ordering.

| Scene | Points retained | 7A | Grouped, no rejection | Mask | Compact |
| --- | ---: | ---: | ---: | ---: | ---: |
| Torso | 1,149 / 1,923 (59.8%) | 15.0 / 8.5 | 13.5 / 6.5 | 18.2 / 8.3 | 17.8 / 8.2 |
| Boots | 335 / 1,923 (17.4%) | 14.7 / 8.3 | 13.3 / 6.4 | 18.0 / 8.4 | 17.6 / 8.2 |
| Full grid | 577,013 / 577,013 (100.0%) | 473.1 / 411.5 | 587.3 / 521.1 | 647.9 / 612.1 | 603.1 / 567.2 |
| Partial grid | 405,531 / 436,478 (92.9%) | 379.2 / 363.7 | 474.5 / 447.6 | 500.5 / 458.4 | 458.8 / 430.0 |
| Disjoint views | 154,472 / 172,489 (89.6%) | 184.2 / 292.7 | 216.3 / 346.7 | 222.4 / 358.5 | 213.2 / 335.7 |

- **Partial grid.** The compact list kept 7,961 of 8,558 clusters. Morton kept 7,958, saving just 62 more points. With source order, Vulkan skinning fell from 18.2 to 15.8 µs while projection rose from 360.4 to 445.3 µs. DX12 skinning fell from 13.2 to 10.3 µs while projection rose from 350.0 to 419.7 µs. The no-rejection control shows the overhead was already present with grouping, extra lookups and changed workgroup scheduling.
- **List costs.** For that view the skin and projection lists together occupied 127,376 bytes compact or 139,068 bytes masked, with one projection job shared by both layers. Median CPU construction across runs took 51.6 and 59.6 µs respectively (200 builds per run). Inputs were resident during GPU and serial timings. Live uploads and rebuilding bind groups would cost extra. See [work counts and preparation time](ref/plan_00025_clusters_work.csv).
- **Close views.** Grouping alone improved the small GPU intervals. With rejection enabled, skipped ranks require cleared projection records. Even skipping 82.6% of boots transforms did not produce a consistent benefit across both backends.
- **Worst regressions.** Excluding the unstable 64-point full-grid pair, the largest increases over the matching 7A medians were 37.8% on Vulkan (partial, 128-point Morton mask) and 55.1% on DX12 (full, 128-point source mask). The full grid kept every cluster at every width.

**Correctness.** All [fixtures](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/clusters/fixtures.rs) matched the same-backend unculled projection records byte for byte, including rank, depth, coverage, colour and layer. Checked retained and cleared centres separately. The synthetic fixture crosses index 65,535, puts equal-depth colours in separate source groups, exercises tails and a thin limb, and reuses one model with independent poses and two cameras. An empty view issued no skin jobs. The capacity test accepts the exact limit and rejects one group beyond it, selecting the posed fallback in the harness. Final raster and composition remain outside these timings.

**Reproduction · `f99d999` plus 7C.** Follow [7A’s release and guard settings](#7a-results) with `profile_cluster_culling`. Both pilots and all four measured runs recovered on the RTX 5070 Ti. Peak measured growth above idle was 325 MiB on Vulkan and 567 MiB on DX12. Logs live under `target/compute-rasterisation/f99d999/`. The historical 6C staged captures matched all 23 manifest cases per backend with declared settings and four source hashes (`experiments/compute-rasterisation/f99d999/hash-*.json`). Fresh projection checks establish 7C parity separately. Release library tests passed (210 active, 134 ignored), workspace formatting passed and focused release Clippy retained 45 existing warnings.

### 7D — Test hierarchical depth rejection

- [x] Use a controlled, current-frame opaque depth fixture. Compare frustum tests alone, rejection after projection per sample, then rejection before skinning by character, bone or cluster. Use the [coarse visibility rules](#coarse-visibility-and-atomic-contention) and charge pyramid construction and synchronisation to the method.
- [x] For reverse-Z, reduce with the minimum across all four samples and child cells, including uncovered samples. Test every cell touched by the expanded bound. Reject only if its nearest possible depth is strictly behind the conservative limit everywhere. Keep ties, near-plane crossings, gaps and uncertain bounds.
- [x] Exclude fading and transparent surfaces from opaque occluders. Resolve each character independently so a foreground ghost can reveal a second ghost. A zero-alpha winner still hides deeper points of its own character.
- [x] Test solid walls, corners, a one-sample gap, an outline peeking through a doorway, a moving blocker and a paused character revealed in only one view. Check the first exposed frame and compare with an unobstructed grid.

**Review** — Separate savings from early rejection and the cost of acquiring depth. Record which level, if any, justifies a live integration trial in Stage 9.5.

#### 7D results

**Review decision · Retain 7A and the exact per-sample depth test.** Keep the two-level character test as an opt-in [Stage 9.5](#95--cull-whole-characters-and-clusters-before-skinning) trial for scenes with substantial opaque cover and directly readable scene depth. Skip pyramid construction for the normal clear background. Defer finer rejection by bone or cluster. There is no measured threshold yet for switching paths dynamically.

**Method.** Use the [standalone 7D harness](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/depth.rs) after 7A’s CPU frustum selection. Each selected character supplies one 24-byte query per view. Project all eight corners of its padded posed box, extend the screen rectangle by one pixel and move its nearest reverse depth eight float steps towards the camera as a safety margin. Keep uncertain and near-plane-crossing boxes. The Classic outline can only move depth farther away.

The [compute shader](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/depth.wesl) takes four opaque samples per pixel from the current frame. A cell’s guarantee is the minimum of every in-view sample, including zero for holes. Each query requires a strictly greater guarantee in **every** touched cell before rejection. Clear the masks each frame. Skin the union and project each camera’s survivors separately. The same 7A draw list is still submitted, so a completely hidden grid retains dispatch and clearing costs.

| Variant | Measured work |
| --- | --- |
| Frustum | 7A plus coverage counting without reading scene depth. Useful only as a cost control behind blockers. |
| Post | Same work with an exact depth test per covered sample. This is the reference for early rejection. |
| Fine | Reduce 8 × 8 pixel cells, test whole characters before skinning, then apply Post to survivors. |
| Hierarchy | Also reduce 4 × 4 child cells. Use 32 × 32 pixel cells for bounds wider or taller than 64 px and 8 × 8 cells otherwise. Keep ambiguous draws. |
| Copy | Fine preceded by a device-local copy of the full four-sample depth buffer. This isolates a possible staging cost. |

**1080p GPU time in µs, Vulkan / DX12.** Average of forward and reverse medians through per-rank coverage counting. Includes reductions, mask reset, queries, dependent passes, skinning and projection. The final column counts characters surviving the hierarchy relative to 7A. [All timings](ref/plan_00025_depth_timing.csv) include separate phase samples, serial latency, p95, repeated controls, dispatch counts and resident payloads.

| Grid and blocker | Frustum | Post | Fine | Hierarchy | Copy | Retained |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Full, open | 512.0 / 546.2 | 517.1 / 577.6 | 614.2 / 702.7 | 632.0 / 709.3 | 693.8 / 768.4 | 274 / 274 |
| Full, corner | 511.9 / 546.3 | 512.3 / 572.9 | 510.0 / 589.3 | 516.2 / 589.9 | 586.7 / 648.9 | 151 / 274 |
| Full, wall | 514.5 / 546.0 | 513.0 / 568.0 | 385.3 / 456.8 | 391.6 / 458.4 | 455.0 / 521.5 | 0 / 274 |
| Partial, open | 477.5 / 462.8 | 505.6 / 602.8 | 558.5 / 666.3 | 576.7 / 673.6 | 705.8 / 729.8 | 211 / 211 |
| Partial, corner | 440.7 / 463.3 | 463.2 / 592.5 | 499.7 / 760.6 | 433.6 / 522.4 | 577.5 / 824.3 | 102 / 211 |
| Partial, wall | 456.2 / 463.1 | 461.9 / 581.9 | 386.4 / 624.7 | 316.7 / 385.3 | 463.7 / 688.9 | 0 / 211 |

- **Partial grid, corner.** An L-shaped blocker covers the left half and bottom quarter. The hierarchy saved 30.1 / 69.7 µs forward and 28.9 / 70.7 µs in reverse against Post. It kept 199,921 of 436,478 transforms. Fine kept 192,058 but spent 92.8 / 262.0 µs on mask reset and queries. Coarser cells reduced that to 15.2 / 10.7 µs, at an extra 6.7 / 5.7 µs for reduction. Confirming that a large rectangle is fully hidden requires visiting every touched cell.
- **Open scenes.** The hierarchy cost an extra 115 / 132 µs on the full grid and 71 / 71 µs on the partial grid. Even rejecting 123 of 274 characters at the full-grid corner left no clear gain. The largest absolute A/A GPU difference was 8.4 µs. A solid wall favoured early rejection on both APIs in both orders.
- **CPU and transfers.** Additional screen rectangle construction took about 11–16 µs for 211–274 characters, measured separately over 200 builds. Serial timings include the 5,064–6,576 byte query upload. On the partial corner the hierarchy saved 35 µs in forward serial time on Vulkan but lost 8 µs in reverse. DX12 saved 53 and 30 µs. A consistent Vulkan frame-time win remains unproven.
- **Storage and acquisition.** The 8 × 8 level uses 129,600 bytes and the 32 × 32 level adds 8,160 bytes per view. Copying the 33.18 MB input page alone took 64–78 µs across the measured cases. The controlled input is already GPU resident. Creating or converting a real Bevy depth attachment, scene rendering, independent surface rasterisation and final blending are outside this clock. Measure those costs before adoption.

**Correctness.** The [CPU audit](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/depth/audit.rs) scans original samples over the expanded cells independently. Every camera mask, shared union, retained centre, retained projection record and per-rank passing sample count matched the same-backend control. Every skipped rank had zero passing samples. [Work counts](ref/plan_00025_depth_work.csv) report the union and individual views. [Sample counts](ref/plan_00025_depth_samples.csv) include separate main and outline winners per character.

The [fixtures](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/depth/fixtures.rs) preserved 1,600 equal-depth main samples and 100 outline-only doorway samples. A single clear sample let both layers compete. On two successive close/reveal cycles the paused character reappeared immediately in just the second camera using the same allocations. Odd edges, the near plane and missing bounds were also checked. Only opaque fixture data enters the pyramid. A CPU check of two overlapping character surfaces at the centre sample verified that a zero-alpha front winner exposes the second character while hiding its own interior. This is a focused composition check. The [Stage 7 handover](#stage-7-verification-results) adds full-image GPU comparisons.

**Reproduction · `d9fad86` plus 7D.** Follow [7A’s release and guard settings](#7a-results) with `profile_depth_rejection`. Both final pilots and all four measured runs recovered on the RTX 5070 Ti. Peak measured growth was 221 MiB on Vulkan and 437 MiB on DX12. See `target/compute-rasterisation/d9fad86/{pilot,forward,reverse}-{vulkan,dx12}/`. The 6C staged archives matched all 23 historical cases per backend with declared settings and source hashes (`experiments/compute-rasterisation/d9fad86/hash-*.json`). Fresh checks above cover 7D separately. Release library tests passed (213 active, 135 ignored), workspace formatting passed and focused release Clippy retained 45 existing warnings.

### 7E — Explore distance-based reduction

**Deferred, reduced detail.** Keep this branch outside full-quality acceptance and the [Stage 8 scale target](#stage-8--scale-to-millions-of-points).

- [ ] Only pursue if distant points remain expensive after exact culling. Compare full detail with a deterministic subset or cluster representatives chosen from projected footprint. Keep source IDs stable across frames.
- [ ] Sweep distance in both directions. Inspect silhouette loss, internal outlines, thin limbs, fades, popping and shimmer. Try hysteresis only if transitions require it.
- [ ] Report quality loss, retained points, frame time and memory separately. Preserve the full-detail control for close views, captures and regressions.

### Stage 7 verification and handover

- [x] **Correctness.** Follow the [capture hash workflow](../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) and [6C comparisons](#6c-results) on Vulkan and DX12. For 7A–7D require identical visible coverage, original winner IDs, layers, depth bits and resolved RGBA against the same-backend control. For 7D compare after applying the same opaque depth to both sides. Investigate any mismatch before timing.
- [x] **Work.** Count eligible, tested, rejected, actually skinned, projected, rasterised and contributing points. Separate unique winning points from winning samples, per-view counts from shared work and main from outline. Record dispatches, mask and list bytes, retained capacity and peak VRAM.
- [x] **Cost.** Use [supervised release runs](../skills/benchmark-lab-bench/SKILL.md) with staged repeats, warmed forward and reverse comparisons and separate first-frame reveals. Report GPU pass times, frame median and p95, variability and total cost including bounds, scans, uploads and barriers. Keep counters outside timings. Report grid projection separately until full composition is measured.
- [x] **Stage 8 handover.** Record the selected levels, fallback, measured crossover where supported, and worst all-visible overhead. Carry an unculled full-detail baseline into scaling. Recheck with a few dense models and many independently posed characters.

#### Stage 7 verification results

**Reference integrity.** The 6C staged manifests matched 23/23 saved cases on each backend by bytes, declared settings and input hashes. See `experiments/compute-rasterisation/8866870/hash-{vulkan,dx12}.json`. These are checks on the historical inputs. The comparisons below used fresh controls.

**Full-image check.** The [standalone verification](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify.rs) plays two independent poses of `soldier_cowboy_pink` running, one source of 1,923 points with two separate centre ranges. At 320 × 320, Classic 4× MSAA, compare each 8-byte winner on **both** character surfaces before blending. A zero owner means uncovered. Other owners encode the original point and layer. Depth is compared bit for bit. Then compare all four linear premultiplied float channels per pixel at 60% and 80% character opacity.

- Each backend passed all **36 comparisons** against its own unculled staged control. Compare posed CPU boxes, the clip sphere, GPU character masks, reduced-plane bone lanes, 64-point Morton lists and the 8/32-pixel depth hierarchy. Cover overlap, a cropped actor, an off-screen actor, an opaque wall, a doorway with one clear sample per pixel and a changed pose on reveal.
- The depth input is identical for all paths. Reject the closest winner if strictly behind opaque reverse Z. Every deeper point of that same character would fail too. Equal depth survives. Only the hierarchy can also reject a whole occluded character before skinning.
- These checks extend the [7A](#7a-results)–[7D](#7d-results) projection and coverage audits with a bounded pair of complete surfaces. The 274-character results still stop at projection or sample counting. They cannot predict the cost of composing an entire grid.

**Work and capacity.** [Work counts](ref/plan_00025_verification_work.csv) matched across backends and run orders, so each row appears once. Layer 0 is main and 1 is outline. `total_skinned_points` counts written centres across both poses after a clear. Each selected point projects once per layer in this single view. Nonempty records enter the raster bins. Count slot totals once across layers, since one point can win on both.

| Case | Observed work |
| --- | --- |
| Overlap | 3,846 eligible points, 1,485 unique surface points across the two poses. Main won 94,419 samples and outline won 10,481 across independent surfaces. |
| Cropped | Both posed boxes passed. Bone lanes and Morton lists each avoided 100 transforms. |
| Outside | Posed boxes rejected one of two actors before skinning. The coarse sphere kept both. |
| Wall | Only the hierarchy skipped the 1,923 hidden transforms. The post-test alone removed all their winners. |
| Door | Both actors survived. The exposed sample lane on the left saved 6,690 main and 577 outline samples from the first actor. |

The CPU selection mask used 8 bytes including its union. Each surface reserved 1 MiB of tile IDs and used at most 60,572 bytes. The open posed replay used 20 dispatches and 35.35 MB of counted payload. The hierarchy added three dispatches and 6,880 bytes. The payload counts the opaque input once. The harness also holds a second identical depth input for the hierarchy, diagnostic storage and prepared control resources. Peak **whole-board growth over idle** during measured runs was 222 MiB on Vulkan and 183 MiB on DX12.

**Timings in µs.** Each cell averages the forward and reverse GPU median / p95. All three paths include the exact sample test. The unculled control always skins both characters.

| View | Vulkan unculled | Vulkan posed | Vulkan hierarchy | DX12 unculled | DX12 posed | DX12 hierarchy |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Overlap | 246 / 254 | 246 / 253 | 270 / 279 | 245 / 252 | 245 / 253 | 262 / 271 |
| Cropped | 254 / 263 | 255 / 263 | 278 / 284 | 243 / 253 | 241 / 249 | 261 / 283 |
| Outside | 216 / 224 | 220 / 228 | 240 / 245 | 199 / 205 | 199 / 210 | 215 / 223 |
| Wall | 246 / 253 | 246 / 252 | 245 / 250 | 247 / 256 | 247 / 262 | 218 / 235 |
| Door | 247 / 252 | 247 / 255 | 271 / 276 | 248 / 258 | 247 / 263 | 265 / 278 |

- [Per-run timings](ref/plan_00025_verification_timing.csv) include GPU phases, encoding through synchronous app update, serial p95, dispatch counts and resident payload. Maximum A/A GPU median gaps were 1.0 / 1.8 µs (Vulkan / DX12). The hierarchy saved 1.5–1.9 / 27.0–30.5 µs of GPU time behind the wall. Serial medians changed from 425 to 443 / 554 to 580 µs averaged across orders. There was no consistent serial win. The open overlap cost an extra 24 / 17 µs on the GPU.
- The clock includes record copies into per-character bins, clears, scans, scatter, barriers, shading, packing, gathering and resolve. Both surfaces run even after rejection. The reduction shares the bin clock and mask work shares the gather clock. Serial latency includes the live rectangle upload. [CPU posed bounds and selection](ref/plan_00025_verification_bounds.csv) took 0.16–0.24 µs separately. Pose generation, resource setup, static job uploads, readbacks and actual Bevy scene depth acquisition are outside the replay.
- [First reveal](ref/plan_00025_verification_reveal.csv) after the doorway changed the first pose and restored full coverage. Posed selection took 0.48–0.67 / 0.72–0.78 ms serially. These are individual validation submissions with cleared centres and reused projection records, separate from the warmed statistics.

**Reproduction · `8866870` plus verification.** Use [7A’s release command and guard settings](#7a-results) with `profile_verify_culling` on the RTX 5070 Ti. Both final pilots and all four forward/reverse runs recovered. See `target/compute-rasterisation/8866870/{final-pilot,forward,reverse}-{vulkan,dx12}/`. Release library tests passed (214 active, 136 ignored). Workspace formatting passed. Focused release Clippy reported the existing 45 warnings.

#### Stage 8 handover

Carry **staged, full-detail skinning with CPU posed boxes** and the **unculled staged control**. Preserve separate surface winners and exact per-sample opaque depth where available. Keep fused A as the individual-view comparison. Keep uncertain bounds visible and fall back to full work when the selection data is unavailable. Defer 7E so distance-based quality changes cannot affect the scale comparison.

- On the [274-character grid](ref/plan_00025_frustum.csv), 7A’s largest all-visible GPU median penalty in either order was 3.5 µs, within A/A variation. Include 13–15 µs for posed bounds and 0.6–3.8 µs for single-view selection when budgeting CPU time. Skipping 24.4% of points saved 19% / 11% through projection on Vulkan / DX12. Two disjoint cameras skinned their 172,489-point union once.
- Keep the hierarchy conditional for [Stage 9.5](#95--cull-whole-characters-and-clusters-before-skinning). It cost 115 / 132 µs on the open full grid and saved about 30 / 70 µs on the partial corner. Even rejecting 123 of 274 actors at the full-grid corner gave no clear win. There is no measured universal rejection threshold.
- Start Stage 8 by holding point count and projected density steady while trading a few dense models for many independent poses. Include changing job uploads and the cost of constructing views. Keep the production renderer unchanged.

## Stage 8 — Scale to millions of points

Follow the [Stage 7 handover](#stage-8-handover). Keep the standalone staged control, CPU posed boxes, original point IDs, independent character surfaces, exact opaque depth, Classic outlines as the reference and 4× MSAA. Keep all detail and report both submitted and visible work. Leave production integration to Stage 9.

### 8A — Budget memory and define workloads

- [x] **Inventory.** Trace the existing buffers, lifetimes, index ranges and dispatch shapes. Query enabled device limits on Vulkan and DX12. Distinguish shared source geometry, point instances, per-pose costs, per-view storage, tile references, per-character winners and verification scratch.
- [x] **Generate.** Define deterministic workload descriptors for all six tiers without materialising millions of points. At equal point counts, vary the number of independent poses. Separate shared geometry with different clip times, synchronised playback and unique geometry. Preserve complete source ranges and record any difference from the target.
- [x] **Preflight.** Estimate residency with checked arithmetic. Show which buffers need paging, how capacity depends on projected footprint, and how dense independent surfaces compare with bounded alternatives. Test boundary cases, impossible budgets and index, binding and dispatch limits. Fail closed before an unsafe allocation.
- [x] **Proposal.** Record per-tier estimates, the first unsupported configuration and a bounded pilot proposal.
- [x] **Review.** Agree on resolution, overlap, pose distribution, memory reserve and page strategy before 8B. An estimate alone cannot qualify a tier.

#### 8A results

**Scope · `09fff42` plus 8A.** The [planner](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale.rs) creates descriptors and estimates payloads. The [tests](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/tests.rs) query the enabled device and exercise the limits. No million-point buffers were allocated or rendered. No performance tier is qualified.

**Matched inputs.** A dense patch is 100 × 200 × 10 points. Split the same footprint into 10 × 10 smaller cells, each 10 × 20 × 10 points, to vary pose count by 100×. Lay the patches out for a 16:9 view and leave the same tail vacant. Every tier divides exactly. The smaller actors occupy the same patch cells in aggregate. Check actual projected coverage after deformation in 8B.

| Case | Source addresses | Pose and centre addresses |
| --- | --- | --- |
| Shared | One complete patch or small cell reused | Separate pose and centre ranges per actor |
| Synchronised | Same source reuse | One pose, separate centres, as a control |
| Unique | Separate source range per actor | Independent poses and centres |

These are synthetic stress cases. Unique addresses alone do not prove unique content. Generate distinct point data in 8B and keep a vanilla control with real motion. A pose slot alone also does not prove playback independence.

**Memory model.** Use one camera and one live page of staged work. Recycle centres and candidate lists only after that page has generated its winners. Retain original source pages, pose data and every character’s independent compact winners until composition. A later page must never overwrite the visible surface of an earlier actor.

| Resource | Estimate and lifetime |
| --- | --- |
| Source, poses and jobs | 8 bytes per source point, 17 × 64 bytes per pose, one 16-byte skin job and one 208-byte draw payload per actor |
| Page scratch | 16 bytes per centre plus two 24-byte rank records per instance. Start with at most one million points, halve whole actor counts until the page fits. |
| Flat bins | For maximum projected width `w` in pixels including the outline, allow up to `(ceil(w / 8) + 1)²` 4-byte tile IDs per rank, capped by the actor rectangle. Include cursor, header, scan sums and overflow status using [the existing layout](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact.rs). |
| Surface storage | Each independent 8 × 8 tile costs 2,048 bytes at 4× MSAA with 8-byte winners. Allow a 16-byte directory entry per actor tile. Round a nominal cell outwards for arbitrary alignment and add the billboard radius on both sides. Clip to the viewport. |
| View and transfers | Four opaque depth samples and one linear RGBA32F output total 32 bytes per pixel. Include one 32 MiB upload and one 32 MiB validation chunk. |

This estimates a **proposed** tiled implementation. Stage 7’s pair harness additionally holds copied records, diagnostic keys, colours and expanded hits. Reusing it unchanged would exceed the estimate. Device allocation granularity, staging overlap beyond the two chunks, driver, pipelines, scene rendering and general multi-surface sorting are outside the payload. Variable overlap and limb movement can exceed the nominal cell. Preflight actual padded rectangles and list occupancy before use. Repage or reject an oversized case without dropping points.

**Device limits.** Both enabled devices on the RTX 5070 Ti reported a 2,147,483,644-byte storage binding and 65,535 workgroups per dimension. The maximum buffer size was 1 TiB on Vulkan and 2 GiB minus one byte on DX12. Both enabled 1,024 invocations per workgroup, enough for the 256-lane scan. The shader uses 1 KiB of scan scratch against 48 / 32 KiB available.

- A single flat count or scatter dispatch at 128 lanes covers at most 8,388,480 ranks, **4,194,240 two-layer points**. The 5 million tier already needs paging if all ranks share a single dispatch. Per-character projection uses a separate dispatch for each actor. Skinning uses one workgroup per actor. Even 100 million points in the small layout need only 50,000 jobs.
- A global 32-bit owner can encode all six tiers. At 100 million points there are 200 million ranks, but one 4.8 GB candidate binding would fail. Keep page-local indices and stable global actor and source IDs. Retaining winners across pages requires access to the correct source colour after bins are reused.
- Stage 7’s sample-linear pack/unpack would launch 64,800 groups at 1080p and 259,200 at 4K. Use direct compact writes as in [the narrow variant](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact.wesl) and 2D or chunked sample traversal. The 4K **pixel** resolve alone fits at 64,800 groups.

**Estimated payload in MiB.** The [108 scenarios](ref/plan_00025_scale_estimates.csv) agreed on both backends. These rows use unique source data, independent poses, one 1080p view and footprints up to 8 px. The last column uses 4K and 16 px. Cells in the layout are padded independently, so smaller actors pay more for boundary tiles.

| Instances | Dense / small actors | Dense total | Small winners only | Small total | Small total at 4K |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 million | 5 / 500 | 295 | 133 | 362 | 841 |
| 5 million | 25 / 2,500 | 321 | 234 | 497 | 961 |
| 10 million | 50 / 5,000 | 372 | 342 | 646 | 1,219 |
| 25 million | 125 / 12,500 | 499 | 732 | 1,164 | 1,835 |
| 50 million | 250 / 25,000 | 698 | 977 | 1,616 | 2,336 |
| 100 million | 500 / 50,000 | 1,115 | 1,953 | 3,013 | 4,225 |

**First limits.** At 1080p a full viewport of compact winners already costs 63.28 MiB per actor, or 30.9 GiB for 500. With tiled winners and a provisional 2,048 MiB payload ceiling, the first over-budget row is 50 million points in the small layout at 4K with unique geometry. At 1080p the first over-budget small layout is 100 million, including shared sources. The dense estimates fit all six tiers under the nominal footprints. A camera close-up or coincident actors could invalidate those assumptions at any tier. No allocation or frame-time claim follows from a fit.

**Verification.** Follow [7A’s release build](#7a-results). Run `profile_scale_limits` under the supervisor with `--peak-mib 2048 --resize-mib 0 --reserve-mib 2048 --deadline 300` once per backend. Both guards recovered. Whole-board growth was 220 / 186 MiB for device setup and querying only. Logs are under `target/compute-rasterisation/09fff42/limits-{vulkan,dx12}/`. Release library tests passed (216 active, 137 ignored), workspace formatting passed and focused release Clippy retained 45 existing warnings. Boundary tests cover overflow, exact capacity, a one-byte deficit, page splitting and smaller binding limits. Verifying the final partial page on the GPU belongs to 8B. Under a synthetic 128 MiB cap, 500 actors already require two winner pages. Test list overflow independently of winner capacity.

#### 8A review proposal

**Approved · 24 December 2026.** Proceed in this order.

1. Start with a two-character overlap at 320 × 320. Compare direct tiled winners against the [Stage 7 pair](#stage-7-verification-results), forcing a page boundary between the characters. Exercise exact ties, opaque depth, distinct colours and an undersized page. Keep overlap on screen across page changes.
2. For the first throughput fixture, use 1080p 4× MSAA, a fixed camera and up to 8 px billboards including outlines. Start with the five dense actors and 500 small actors at one million points. Distribute independent clip phases evenly over one loop. Include a synchronised control. Measure nominal coverage and one deliberately overlapping pair separately. Keep 4K for later qualification.
3. Use whole-actor pages capped at one million points. Charge actual projected bounds, every active page, upload overlap, validation and composition before admission. Keep at least 2 GiB free after the peak estimate. Run one variant per process. Keep the 2 GiB payload ceiling provisional and stop for review if measured overhead or scratch requirements exceed the estimate.

### 8B — Compare workloads at one million points

Follow the [approved 8A settings](#8a-review-proposal). Work in the standalone compute harness. Keep the dense Stage 7 pair available as an independent reference. Review each step before increasing scope.

#### 8B.1 — Store independent tiled winners

- [x] Plan whole-actor pages from conservative pixel rectangles. Round out to 8 × 8 tiles and assign disjoint storage even where characters overlap. Preserve the original actor, local point and layer. Check buffer, dispatch, arithmetic and page limits before allocating.
- [x] Bin projected main and outline candidates into those ranges. Retain the checked flat scan. Write a compact depth and owner pair for each of four samples directly into each actor’s tiles. Preserve exact opaque depth tests, equal-depth ties and empty samples.
- [x] Check partial edge tiles, overlapping rectangles, shared source IDs, unexpected footprints and insufficient capacity. Run small guarded storage checks on Vulkan and DX12. Record actual storage and defer final colour comparison to 8B.2.

##### 8B.1 results

**Storage verified · `d38e53c` plus 8B.1.** The [standalone page](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas.rs) takes a clipped half-open rectangle and a stable slot for each actor. The directory uses **32 bytes per actor**. One rectangle describes a contiguous run of tiles, including any empty tiles inside it. The 8A forecast allowed 16 bytes per tile. Charge the actual directory size in 8B.2, especially for single-tile actors.

- The [shader](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas.wesl) counts and scatters main and outline ranks separately for each actor. One checked scan spans the page. Each 8 × 8 tile holds 256 samples at 8 bytes each. Four samples are adjacent per pixel. The directory identifies the actor, while the owner encodes its local point and layer. Owner zero and depth −1 mark empty samples.
- Count and scatter use one dispatch row per actor. Shading uses four Z slices per actor. The largest rectangle and point count in a page determine the dispatch extent. Smaller actors return early. The 65,535 group limit allows at most 16,383 actors per page before other limits. The planned one-million-point page contains at most 500 actors under the current fixtures. Track wasted lanes for mixed sizes.
- The [GPU checks](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/tests.rs) used synthetic projected candidates in a 319 × 317 view. The overlapping pair occupied **eight tiles, 16 KiB of winners and 64 bytes of directory**. Both actors retained independent owners at pixel (16, 16). Exact opaque depth ties survived, a closer blocker won, and equal-depth candidates kept the later original rank. The bottom-right partial tile retained exactly the two covered samples. Repeated work reproduced the same winners.
- Eight list entries fit exactly. Seven returned capacity status 2. A footprint leaving its allocated tiles returned status 3. Both failures invalidated the page and wrote empty winners. Reusing the allocation with no coverage cleared status and retained no stale samples. The caller must check status before publishing.
- **Reproduce** with [7A’s release build](#7a-results) and `verify_actor_tiles` under the supervisor on Vulkan and DX12 with `--peak-mib 2048 --resize-mib 0 --reserve-mib 2048 --deadline 300`. Both guards recovered on the RTX 5070 Ti. Whole-board growth including device setup was 219 / 182 MiB. Logs are in `target/compute-rasterisation/d38e53c/storage-{vulkan,dx12}/`. Release library tests passed (218 active, 138 ignored), workspace formatting passed and focused Clippy retained 45 existing warnings.

**Review before 8B.2.** This check starts at projected records and ends at depth and owner. Next derive conservative rectangles from posed actors, force overlapping actors onto different pages, and compare full sample surfaces and final colours with the Stage 7 pair. Keep the dense control and production renderer unchanged.

#### 8B.2 — Verify composition across pages

- [x] Connect the staged projection and the tiled winners to the [Stage 7 verification pair](#stage-7-verification-results) at 320 × 320. Compare a single page and a forced page split. Retain the first actor’s surface while reusing scratch for the second.
- [x] Compare original point and layer, sample coverage, exact depth and resolved linear RGBA against the unpaged same-backend control. Include mixed opacity, exact ties, distinct colours, opaque blockers, edge crops and reveal.
- [x] Exercise a partial final page and insufficient capacity. Verify clean rejection or retry before publishing results. Follow the [capture hash workflow](../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) before regenerating references.

##### 8B.2 results

**Verified · `8148abe` plus 8B.2.** The [pair test](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/paged.rs) reuses Stage 7’s six running cowboy scenes and adds three coincident, differently coloured points across two actors. Both layouts matched the unculled dense control on Vulkan and DX12. All **28 comparisons** matched every sample’s coverage, original point, layer and reverse-Z bits, plus every resolved linear RGBA byte at 320 × 320, 4× MSAA. The outside case omits actor zero and preserves the second slot.

- **Reuse.** The overlapping pair kept 2,840,640 bytes across either layout, including two 32-byte directory rows. Splitting reduced projected scratch from 184,608 to 92,304 bytes. The test clears both centres and records before gathering colours from the original points. Forcing one list entry on the second page returned status 2. Retrying with the first page retained restored the exact result.
- **Ties.** Two coincident points in the first actor left the later green point visible. The short final page took one point from a non-zero source offset. Blue over green produced premultiplied (0, 0.12, 0.8, 0.92) at the centre with opacities 0.6 and 0.8. The crops, opaque wall, partially covered doorway and reveal all matched.
- **DX12 finding.** An initial shader that also blended inline matched the control on Vulkan. On DX12 both page layouts agreed with each other, but differed from the control by up to 0.000000179 in a linear channel. The [verification shader](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/paged.wesl) now gathers hits from tiles for the unchanged Stage 7 blend. No tolerance was added. Recheck rounding if fusing these steps. The dense hit and audit buffers (18.75 MiB combined) and synchronous page checks are verification costs. Keep them out of throughput runs.
- **Evidence.** All 23 retained 6C hashes matched on each backend before testing. Stage 7 had no saved pair captures. Both variants matched all seven fresh controls on each backend. The controls also matched the original diagnostic runs. Manifests and settings are in `experiments/compute-rasterisation/8148abe/`. Use [7A’s release build](#7a-results), set `RWR_PAIR_DIR` to a fresh capture directory and supervise `verify_paged_pair` with the [8B.1 limits](#8b1-results). Whole-board growth including setup was 221 MiB on Vulkan and 183 MiB on DX12. Both guards recovered on the RTX 5070 Ti. Logs are in `target/compute-rasterisation/8148abe/verified-{vulkan,dx12}/`. Release library tests passed (219 active, 139 ignored), formatting passed and focused Clippy retained 45 existing warnings.

**Review before 8B.3.** Decide whether to carry the tiled layout into matched workload generation. No million-point timing or production change here.

#### 8B.3 — Generate and animate matched workloads

- [x] Populate the [8A descriptors](#8a-results) with complete point data. Compare five dense actors and 500 smaller actors at equal point count and comparable coverage. Include unique geometry, repeated geometry with independent clip phases, synchronised playback and a vanilla reference.
- [x] Use [Plan 18’s pose workloads](plan_00018_voxel_rendering.md#establish-the-cpu-reference). Record the evaluator, actual projected widths, changing bounds, retained tile counts and overlap. Preflight measured capacities and transient allocations before admitting the next case.

##### 8B.3 results

**CPU preflight · `8af21a0` plus 8B.3.** The [fixture generator](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/fixture.rs) materialises the 8A ranges, packs the source points and builds one skin job per actor. All 52 [measurement rows](ref/plan_00025_scale_workloads.csv) reproduced exactly. Each synthetic view retained **1,000,000 point instances**. The separate vanilla control retained the pink cowboy’s 1,923 original points.

- **Motion.** The serial CPU `PoseSampler` uses default local transport (150°–175°) and reuses guides. Sample four quarter cycles of vanilla `running` (0.9 clip seconds at 1.6×). Independent clocks are evenly spaced over the loop. All 5 or 500 pose tables were distinct at every sample. Synchronised jobs share one pose. Keep a single clip and speed here to isolate pose count. The broader mixed-clip and speed study stays in Plan 18.
- **Geometry.** The cowboy uses unmodified skin matrices. Synthetic horizontal bands follow the same 17 bones with 1% of each rotation and 1.5% of its translation to keep the lattice inside its cells. Account for this extra remapping separately when timing. Unique sources shift selected depth columns by one unit and vary colours. Shared and synchronised cases reuse one source.
- **Matching.** The first 45° camera produced about 51% versus 57% coverage with unintended overlap over 16% of the small-actor viewport. Both layouts now use identical rest XY centres with four vacant coordinates between cells. Use a fixed 4.5° vertical field of view at Z = 5,500 looking at the origin, 1920 × 1080, Classic 4× MSAA. The [CPU checks](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/preflight.rs) project both layers at 1/256 px precision and count the union of the outer footprints at the four sample positions.

| Nominal layout | View samples covered | Retained 8 × 8 tiles | Estimated GPU payload |
| --- | ---: | ---: | ---: |
| 5 × 200,000 | 35.36–35.43% | 16,725–16,875 | 253.2–259.6 MiB |
| 500 × 2,000 | 35.15–35.66% | 21,152–21,280 | 260.6–268.91 MiB |

No nominal sample belonged to multiple actors. Paired coverage differences stayed below 0.0524 percentage points for shared sources, 0.0295 for unique and 0.2331 for synchronised playback. All five dense pixel rectangles changed during the sampled loop. In the small layout 483 shared, 408 unique and all 500 synchronised rectangles changed. Pixel rounding can leave a moving actor’s rectangle unchanged.

**Overlap control.** Move the second actor 60% towards the first and 2 units forwards. The area covered by multiple actors was 4.18–4.22% of all samples for dense actors and about 0.038% for small actors. Compare this change **within each layout**. Overlapping one pair affects very different fractions of the two populations.

**Capacity.** Synthetic widths spanned 3.74–4.76 px, including outlines. Both layers used 4.65–4.69 million of the 8 million reserved tile references. Each sampled configuration fit one page with 128 MiB per binding. The [page estimate](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas.rs) charges actual directories and padded tiles, source, poses, jobs, draw parameters, centres, candidates, scan scratch, full list capacity, depth, linear output and two 32 MiB transfer allowances. A one-byte budget deficit fails. These are payload estimates. Driver allocations, extra staging, compositor scratch and observed VRAM still need the GPU pilot.

**Reproduce** with [7A’s release build](#7a-results), set `RWR_DIR` and run the library test executable with `--ignored --nocapture --test-threads=1 verify_scale_workloads`. Logs are under `target/compute-rasterisation/8af21a0/{initial,matched,repeat}.log`. Release library tests passed (222 active, 140 ignored), workspace formatting passed and focused Clippy retained 45 existing warnings.

**Review before 8B.4.** Carry the matched camera and nominal fixtures forward. Recheck changing bounds, GPU list counts, widths and available memory before timing. Keep the 8B.2 dense verification bridge outside the throughput path. No GPU allocation or performance qualification in 8B.3.

#### 8B.4 — Measure one million points

- [x] Qualify a small supervised pilot on Vulkan and DX12. Check the four workload phases against projected records before timing.
- [x] Run matched Vulkan and DX12 release comparisons at 1080p with 4× MSAA. Keep all point data at full detail. Vary overlap separately and report any case outside the intended 8 px footprint.
- [x] Include changing job uploads, pose evaluation, view construction, selection, scans, barriers, rasterisation and composition. Separate CPU, GPU and end-to-end intervals. Use the [8F controls](#8f--verify-and-review) for repeats, verification and memory recovery.

##### 8B.4 results

**Scope · `3e21faf` plus 8B.4.** [Standalone release harness](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million.rs) on the RTX 5070 Ti, driver 617.42. Use the [8B.3 camera and poses](#8b3-results) at 1080p, 4× MSAA with Classic outlines and an empty opaque depth buffer. Each process runs one workload. All one million points survive CPU posed-box selection. The four quarter-cycle poses repeat in order. Bones and job addresses update every frame. Source data and the largest of the four page allocations stay resident.

- **Composition.** The CPU links actor tiles covering each screen tile. The [compute resolve](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live.wesl) traverses the independent surfaces at each sample in reverse-Z order. Later actors win ties. Alternating 60% and 80% opacity exposes incorrect ordering. Extra layers require another list traversal. There is no full-screen hit buffer per actor. This is a single-page benchmark with shallow overlaps.
- **Verification.** The vanilla pilot and the dense shared and overlapping small unique trials ran on both backends first. During four warm-up frames the [independent check](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/check.rs) reads projected records in chunks of at most 24 MB, checks every footprint and tile reference count, then resolves all four samples of one pixel per tile from those records. Compare 32,400 pixels per frame with an absolute linear tolerance of 0.000001. Check every frame's page status after timing. Compare first-frame RGBA32F hashes within the same case and backend. This checks repeatability and sampled composition. Full-image parity with hardware rasterisation remains open.
- **Timing.** Per backend, three A/A pairs on the 500-actor shared workload, then three pairs per geometry and overlap setting in 5/500, 500/5, 5/500 order. Each child runs 12 warm-up, 36 total and 36 detailed frames with serial completion. GPU timestamps span skinning through resolve. Wall time starts before sampling and ends after the frame drains. CPU setup includes view construction, posed bounds, selection, list construction, upload calls, per-actor bindings and command encoding. It excludes the separately timed pose sampling and synthetic remapping. Phase medians are from the detailed replay and need not sum to the total.

**Results.** Pooled median / nearest-rank p95 in milliseconds across 108 total frames per row and backend. The [84 individual runs](ref/plan_00025_million_points.csv) also record GPU phases, CPU intervals, VRAM and first-frame hashes. A/A is separate.

| Geometry | Actors | Vulkan GPU | Vulkan wall | DX12 GPU | DX12 wall |
| --- | ---: | ---: | ---: | ---: | ---: |
| Shared, independent | 5 | 3.72 / 5.17 | 4.47 / 6.29 | 4.13 / 6.18 | 5.19 / 6.80 |
| Shared, independent | 500 | 4.61 / 6.16 | 9.10 / 10.35 | 4.90 / 6.41 | 13.94 / 15.82 |
| Synchronised | 5 | 3.74 / 6.86 | 4.65 / 7.31 | 4.10 / 6.70 | 4.67 / 7.26 |
| Synchronised | 500 | 4.55 / 8.04 | 8.72 / 11.38 | 4.78 / 7.51 | 13.02 / 15.68 |
| Unique | 5 | 3.76 / 6.52 | 4.58 / 6.91 | 4.00 / 5.39 | 4.60 / 6.03 |
| Unique | 500 | 4.63 / 7.46 | 9.25 / 11.46 | 4.68 / 6.48 | 12.85 / 14.80 |
| Shared, overlapping pair | 500 | 4.51 / 7.70 | 8.81 / 11.78 | 5.89 / 7.44 | **15.27 / 16.97** |
| Unique, overlapping pair | 500 | 4.68 / 6.37 | 8.57 / 10.25 | 5.96 / 7.30 | **14.24 / 16.80** |

- **Variation.** Maximum paired A/A median differences were 0.10 / 0.18 ms GPU and 0.39 / 1.79 ms wall on Vulkan / DX12. Two overlapping DX12 cases exceeded 16.67 ms wall p95. The overlap-only cost is uncertain given the noise, unequal overlap area and almost unchanged resolve medians (0.06–0.08 ms).
- **Where time went.** For shared independent geometry, moving from 5 to 500 actors reduced skinning from 0.57 to 0.02 ms Vulkan and 0.53 to 0.01 ms DX12. One workgroup per actor leaves very little parallelism with five large actors. Projection rose from 0.06 to 1.07 / 0.90 ms. CPU setup increased from 0.19 to 2.34 ms Vulkan and 0.34 to 6.06 ms DX12. The 500 poses cost another 0.50 / 0.59 ms. Tile shading dominated GPU phases at 2.63–3.19 ms in these cases. Separate binding creation and encoding before attributing the CPU difference to any single operation.
- **Capacity and checks.** Maximum width 4.758 px, 4.65–4.69 million references of 8 million reserved. Estimated payload 255–270 MiB. Whole-board growth including device setup ranged from 474–683 MiB Vulkan and 380–501 MiB DX12. The largest growth included a 426 MiB rise before workload allocation. Peak board use was 2,799 MiB. All guards recovered. All 24 backend/workload combinations repeated their own hashes. The original [8B.2](#8b2-results) manifests matched all 42 control, joined and split images on the final build. Release library tests passed (223 active, 141 ignored), formatting passed and focused Clippy retained 45 existing warnings.

**Reproduce.** Use [7A’s release build](#7a-results), set `RWR_DIR`, then set `RWR_SCALE` to `Vanilla` for the pilot or the exact CSV workload such as `Many-Shared-overlap`. Optionally set `RWR_SCALE_CAPTURE` to a fresh path for frame zero. Run one child per case with `tools/gpu-benchmark/supervise.py --case scale --backend vulkan --peak-mib 2048 --resize-mib 0 --reserve-mib 2048 --deadline 300 --output <fresh-dir> -- <test-exe> --ignored --nocapture --test-threads=1 profile_million_points`. Repeat with `dx12`. Logs and images are under `target/compute-rasterisation/3e21faf/`, local manifests and regression reports under `experiments/compute-rasterisation/3e21faf/`.

**Review before scaling.** Investigate CPU projection preparation and batched dispatch first. The single-page harness has no Bevy scene or UI, no deep-stack qualification and no multi-page timing. Review these limits at 8B.5 before allocating a higher tier.

#### 8B.5 — Review before scaling

- [x] Compare actual peak memory with the forecast, explain differences and identify the limiting stage for each workload. Record correctness, median, p95 and variation. Agree whether to advance to 5 million, change the page budget or investigate a bottleneck first.

##### 8B.5 results

**Decision · `882d943`.** Keep one million points per whole-actor page, the provisional 2 GiB payload ceiling and 2 GiB free reserve. Investigate projection before increasing the workload. The two overlapping DX12 cases above the 16.67 ms wall p95 target already show why the 500-actor case matters.

**Memory review.** Rechecked all 84 [individual results](ref/plan_00025_million_points.csv) against the saved `matched-*/{result.json,check.json,stderr.log}` under `target/compute-rasterisation/3e21faf/`. The [grouped review](ref/plan_00025_scale_review.csv) includes A/A controls separately. For memory, the table includes both series. The [before reading](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling.rs#L467) follows device and pipeline setup and precedes workload preparation. Subtract it from each process's sampled whole-board peak to estimate additional pressure.

| Backend | Actors | Runs | Charged payload (MiB) | Before minus idle, median (MiB) | Peak minus before, median (range) in MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 5 | 18 | 254.8–260.9 | 220 | 256 (256–256) |
| Vulkan | 500 | 24 | 262.0–270.2 | 219.5 | 258 (257–266) |
| DX12 | 5 | 18 | 254.8–260.9 | 182 | 256 (256–263) |
| DX12 | 500 | 24 | 262.0–270.2 | 182 | 256 (187–320) |

- The [8A forecast](ref/plan_00025_scale_estimates.csv) charged 67.2 / 132.8 MiB of winners for 5 / 500 actors at 8 px. The actual projected rectangles at up to 4.758 px required 33.0 / 41.5–41.6 MiB. This accounts for most of the drop from 288.5–294.6 / 353.6–361.7 MiB. Every charged payload matched the maximum [8B.3 estimate](ref/plan_00025_scale_workloads.csv) over four phases plus 32,400 four-byte screen tile heads, eight bytes per retained tile and 1 MiB for commands and audit.
- These deltas include driver allocations and other board activity. The estimate includes transfer and validation allowances that may never be resident together. In DX12 runs 43, 50 and 68 the peak deltas were 320, 319 and 187 MiB. The board still differed from the before reading by +64, +61 and −70 MiB after the workload. The cause is unresolved. Budget for startup and transient overhead separately. All runs recovered under supervision.

**Timing review.** The grouped CSV gives median and nearest-rank p95 for every workload, including all overlap controls. Pool the 36 total frames per run within each backend, series and workload. Phase timings use the detailed replay. Median span is the largest minus smallest run median within that group. The ranges below cover the six A/B workloads per row, in milliseconds.

| Backend | Actors | CPU setup median | GPU projection median | GPU tile shading median | Wall p95 | Largest wall median span |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 5 | 0.18–0.20 | 0.063–0.064 | 2.62–2.68 | 5.86–7.31 | 0.68 |
| Vulkan | 500 | 2.32–2.38 | 0.97–1.13 | 2.79–3.01 | 10.25–11.78 | 2.71 |
| DX12 | 5 | 0.28–0.34 | 0.057–0.060 | 2.90–3.09 | 5.99–7.54 | 0.73 |
| DX12 | 500 | 5.74–6.13 | 0.90–0.95 | 2.98–3.21 | 14.80–16.97 | 2.79 |

Tile shading was the largest GPU phase throughout. With five actors, skinning was second at 0.53–0.59 ms. With 500 actors, projection took second place and CPU setup grew even for synchronised poses. The [projection loop](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling.rs#L335) creates a uniform and bind group per visible actor and dispatches each separately. Both Classic layers together require 15,630 versus 16,000 workgroups of 128 threads, just 2.4% more. The shared independent projection medians rose about 17× on Vulkan and 16× on DX12. This makes per-actor work worth isolating. The existing timings cannot separate binding creation, encoding and execution overhead.

**Correctness boundary.** All 24 backend/workload combinations repeated frame-zero hashes. The four-phase sample checks and 42 image comparisons in [8B.4](#8b4-results) stand. This review reused the logs. Full hardware image parity, deeper overlaps, multi-page timings and interactive performance remain open.

#### 8B.6 — Isolate projection overhead

Bring the projection comparison from [8D](#8d--investigate-measured-bottlenecks) forward. Keep the standalone baseline, animation, view, selection, tile shading and resolve fixed.

- [x] **8B.6a · Attribute CPU cost.** Split setup into view and selection, page and list updates, uploads, projection preparation and command encoding in a diagnostic replay. Count uniform allocations, bind groups and dispatches. Keep extra timers out of the comparison runs.
- [x] **8B.6b · Reuse bindings.** Compare the original per-actor path with persistent buffers and bind groups. Keep one dispatch per actor.
  - [x] Share draw construction and encoding between variants. Add aligned persistent slots, write adjacent changed rows together and test unchanged, partial and full updates.
  - [x] Verify rotating pose slots, a moving camera and a single moving actor. Check all four images, dispatch counts and upload spans on both backends.
  - [x] Measure uninstrumented A/A and alternating A/B pairs with 5 and 500 actors. Review CPU setup, GPU projection, end-to-end timing and memory before batching.
- [x] **8B.6c · Batch projection.** Test one packed draw table upload per view and page. Compare individual dispatches against a single dispatch over equal-sized actors using the same table. Map X to blocks of 128 points, Y to the two Classic layers and Z to visible actor rows. Preserve original actor IDs, offsets, tie order and cleared records for rejected actors. Check device limits, empty selections and the last partial group. Keep unequal sizes on the reference path initially.
  - [x] Verify shader layout and page limits. Keep fresh projection as the fallback for unequal point counts or unsupported dimensions.
  - [x] Check full, disjoint, empty and restored selections against raw reference records. Verify the final partial workgroup, four image hashes and actual dispatch counts on both backends.
  - [x] Compare persistent uniforms, individual table dispatches and batched table dispatches under the same static and moving cameras. Keep the table format and upload policy identical between the two table variants.
- [x] **Review before 8C.** Start with shared independent 5 / 500 controls. Check recorded hashes and sampled composition before comparing uninstrumented release timings on both backends. Repeat A/A and alternating A/B under the [8F controls](#8f--verify-and-review), then verify the candidate across unique, synchronised and overlapping cases. Retain only repeatable wall-time gains with bounded memory and no material dense regression. Review the result before admitting five million points.

##### 8B.6a results

**Finding · `a3031ab` plus instrumentation.** Creating projection uniforms accounted for most of the CPU setup difference between backends at 500 actors. Every measured frame created one uniform and one bind group and scheduled one projection dispatch per actor, even though both Classic layers share the dispatch. With 500 actors the median per-frame share of CPU setup spent preparing projection was 66% on Vulkan and 83% on DX12. At five actors command encoding was the largest individual cost.

| CPU time in ms | Vulkan · 5 | Vulkan · 500 | DX12 · 5 | DX12 · 500 |
| --- | ---: | ---: | ---: | ---: |
| Build draws, pose bounds and select | 0.003 | 0.067 | 0.003 | 0.176 |
| Plan page and build tile lists | 0.025 | 0.089 | 0.028 | 0.155 |
| Remap jobs and poses | <0.001 | 0.013 | <0.001 | 0.023 |
| Upload lists, directory, poses and jobs | 0.028 | 0.051 | 0.067 | 0.100 |
| Prepare projection and queue skinning | 0.027 | 1.640 | 0.063 | 4.954 |
| ↳ Create and initialise uniforms | 0.012 | 0.883 | 0.041 | 3.937 |
| ↳ Create bind groups | 0.013 | 0.641 | 0.019 | 0.885 |
| Encode and finish commands | 0.074 | 0.618 | 0.143 | 0.537 |
| **Total setup · median / p95** | **0.159 / 0.230** | **2.505 / 3.104** | **0.313 / 0.466** | **6.001 / 6.519** |

[Individual runs](ref/plan_00025_projection_setup.csv) cover three alternating shared independent pairs per backend, in 5/500, 500/5, 5/500 order. Each column pools 108 detailed frames. Times are medians unless marked p95 (nearest rank). The indented rows are inside projection. Each frame's six intervals sum exactly to setup. The 500-actor run medians ranged from 2.46–2.54 ms Vulkan and 5.96–6.03 ms DX12. The timers include CPU calls through encoder finish, excluding pose sampling, queue submission, GPU completion and later resource release. Per-call timers add overhead. Use these measurements to choose an experiment, then measure gains without tracing.

**Reproduce.** Follow [8B.4](#8b4-results) with the same release flags, RTX 5070 Ti, 1080p and 4× MSAA. Substitute [`profile_projection_setup`](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million.rs) for `profile_million_points`. Read the `setup_columns` and `setup` records after the run. The [projection timers](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling.rs) compile out of the ordinary comparison. Use `RWR_SCALE=Vanilla` for pilots, then `Dense-Shared` and `Many-Shared`. Raw logs are under `target/compute-rasterisation/a3031ab/`.

**Checks.** Both vanilla pilots, two ordinary 500-actor controls and all 12 diagnostic runs recovered under the 2,048 MiB peak and free-reserve guards. Peak board growth over idle reached 479 MiB Vulkan and 495 MiB DX12. All 16 frame-zero hashes, capacity records and four-phase verification counts matched 8B.4. Ordinary controls emitted no setup rows. The release library suite passed 223 tests with 142 ignored. Formatting passed and release Clippy retained the existing 45 warnings. The build used the [local ATL library](#35b-results).

**Next · 8B.6b.** Start with persistent, aligned uniform slots in one buffer and reusable bind groups pointing to each slot. Keep the shader and one dispatch per actor. Coalesce consecutive changed slots into uploads. Include a moving-camera case that rewrites all slots to expose upload costs. Compare against the original path before changing the shader layout or dispatch count.

##### 8B.6b results

**Approach · `14bff59` plus [persistent bindings](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/bindings.rs).** Keep the original shader, one view, one resident page and one dispatch per actor covering both layers. Both variants share draw construction and command encoding. The candidate gives each actor a fixed binding to its 208-byte uniform at a device-aligned offset. It compares the bytes on the CPU and uploads adjacent changed slots together. Bind groups and the buffer live for the run. Initial allocation and first upload occur before steady-state timing.

Both backends used 256-byte slots. The 500-actor buffer and its CPU copy each occupy 125 KiB. With rotating pose addresses and a fixed camera, projection needed just one initial write. Then moving one actor required 256 bytes per frame and translating the camera required 125 KiB per frame, each in one write. The separate pose, job and page uploads continue. The diagnostic confirmed zero new projection buffers and bind groups during the measured replay, with all 500 dispatches intact.

**Comparison.** [Individual results](ref/plan_00025_projection_bindings.csv) on the RTX 5070 Ti at 1080p, 4× MSAA, shared geometry and independent poses. A creates fresh uniforms and bindings. B reuses both. Each entry shows A → B in ms. Pool 108 uninstrumented comparison frames per variant and case for medians and nearest-rank p95. The table covers the first series. The last column counts pairs with lower median wall time for B.

| Backend | Actors | Camera | CPU setup | GPU total | Wall median | Wall p95 | Wins |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 5 | Fixed | 0.17 → 0.15 | 3.51 → 3.64 | 3.99 → 4.06 | 5.38 → 5.64 | 2/3 |
| Vulkan | 5 | Moving | 0.16 → 0.14 | 3.51 → 3.51 | 3.93 → 3.86 | 5.32 → 5.30 | 2/3 |
| Vulkan | 500 | Fixed | 2.42 → 0.69 | 4.41 → 4.60 | 8.28 → 6.04 | 9.70 → 7.42 | 3/3 |
| Vulkan | 500 | Moving | 2.42 → 0.68 | 4.30 → 4.51 | 8.21 → 5.95 | 9.63 → 7.44 | 3/3 |
| DX12 | 5 | Fixed | 0.35 → 0.29 | 4.13 → 4.13 | 5.23 → 5.33 | 6.44 → 6.55 | 1/3 |
| DX12 | 5 | Moving | 0.34 → 0.27 | 4.13 → 4.12 | 5.08 → 5.24 | 7.02 → 6.64 | 0/3 |
| DX12 | 500 | Fixed | 6.02 → 0.85 | 5.61 → 4.86 | 14.78 → 7.03 | 16.20 → 8.95 | 3/3 |
| DX12 | 500 | Moving | 5.92 → 0.82 | 5.72 → 4.88 | 13.87 → 7.18 | 15.82 → 8.08 | 3/3 |

**Approved.** Carry persistent bindings into 8B.6c as the comparison path. All 12 pairs at 500 actors improved wall time. The median paired reduction was 27.4% fixed and 28.3% moving on Vulkan, 49.5% fixed and 48.4% moving on DX12. The smallest savings (2.14 / 6.30 ms) exceeded the largest fixed 500-actor A/A differences (0.39 / 1.77 ms). The CPU savings survived rewriting every uniform each frame.

Keep GPU projection separate. At 500 actors Vulkan GPU totals rose in all six pairs by 0.04–0.25 ms, within the 0.37 ms maximum A/A difference. DX12 GPU totals fell, with A/A differences up to 1.59 ms. Projection itself still cost about 1.02–1.07 ms Vulkan and 0.90 ms DX12 with persistent bindings. Test the table layout and batching separately against this baseline.

**Five-actor cross-check.** The first DX12 moving-camera series was slower by 0.08–0.14 ms in all three pairs. Repeat A/A on that exact case (`dense-aa`, differences up to 0.34 ms), then reverse the order to BA, AB, BA (`dense-ba`). All three repeats favoured persistent by 0.34–0.36 ms. Across six pairs median wall time was 5.35 → 5.16 ms, but direction changed between series. No consistent dense gain or regression established. Keep both five-actor controls.

**Verification.** In each process, compare all four warm-up RGBA32F images by BLAKE3 with the fresh path for that backend and motion. Phase zero also matches the earlier SHA-256 baseline. Retain the sampled composition checks and validate capacity, tile counts and page status. All 16 diagnostic pilots and 72 untraced runs passed and recovered. Peak whole-board growth was 484 MiB Vulkan and 490 MiB DX12 under the existing 2,048 MiB guards. Release library tests passed (224 active, 142 ignored), formatting passed and release Clippy retained 45 existing warnings.

**Reproduce.** Use the [8B.4 supervised command](#8b4-results) and the [local ATL library](#35b-results). Set `RWR_SCALE_BINDINGS=fresh` (default) or `persistent` and `RWR_SCALE_MOTION=fixed` (default), `camera` or `actor`. The latter two move the camera or the middle actor along X by 0, 0.5, −0.5 and 0.25 world units over four poses. Per backend run `profile_projection_setup` for both variants on static Vanilla and all three Many-Shared motions. Use `profile_million_points` for timings, starting with three fixed Many-Shared A/A pairs, then AB, BA, AB on Dense-Shared and Many-Shared for each camera. Logs under `target/compute-rasterisation/14bff59/`. This standalone trial assumes stable geometry, actor order and full visibility. A changing roster or a reallocated page would need binding invalidation.

##### 8B.6c results

**Experiment · `1a03b35` plus [draw table](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/table.rs).** Compare three modes of the standalone one-page harness. The viewer and production renderer are unchanged.

| Mode | Draw data | Dispatches for 500 actors |
| --- | --- | ---: |
| P · `persistent` | [8B.6b](#8b6b-results) aligned uniforms, changed ranges only | 500 |
| T · `table` | Upload 500 contiguous 208-byte rows once per frame. Bind a constant first-row index for each dispatch | 500 |
| B · `batched` | Same 104,000-byte upload and [projection shader](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact.wesl). Bind the first row once and index by Z | 1 |

For the 500 × 2,000 case B dispatches **16 × 2 × 500** workgroups. For 5 × 200,000 it dispatches **1,563 × 2 × 5**. The X guard excludes spare lanes. Y selects main or outline. Each row carries its original source, centre and rank offsets so removing an actor leaves the remaining ownership and ties intact. Clear records when an actor drops out. An empty selection clears without dispatching. Unequal point counts and unsupported table dimensions fall back to fresh projection.

**Measurements.** [Individual runs](ref/plan_00025_projection_batch.csv) in ms, shown as **P / T / B**. Each cell pools 108 samples per variant, using medians except for nearest-rank wall p95. GPU projection comes from the detailed replay. End-to-end wall time includes CPU work, submission and waiting for completion.

| Backend | Actors | Camera | CPU setup | GPU projection | GPU total | Wall median | Wall p95 |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| DX12 | 5 | Moving | 0.26 / 0.27 / 0.26 | 0.06 / 0.07 / 0.06 | 4.13 / 4.15 / 4.14 | 5.24 / 5.18 / 5.13 | 6.89 / 6.80 / 6.90 |
| DX12 | 5 | Fixed | 0.22 / 0.22 / 0.22 | 0.06 / 0.07 / 0.06 | 3.94 / 3.94 / 3.94 | 4.44 / 4.50 / 4.42 | 6.17 / 5.93 / 6.21 |
| DX12 | 500 | Moving | 0.77 / 0.83 / 0.42 | 0.90 / 1.18 / 0.07 | 4.57 / 5.15 / 3.78 | 6.28 / 7.39 / 5.25 | 8.15 / 8.62 / 7.25 |
| DX12 | 500 | Fixed | 0.70 / 0.75 / 0.39 | 0.90 / 1.18 / 0.07 | 4.43 / 4.70 / 3.59 | 6.08 / 6.36 / 4.85 | 7.50 / 8.19 / 6.10 |
| Vulkan | 5 | Moving | 0.17 / 0.16 / 0.16 | 0.06 / 0.07 / 0.06 | 3.65 / 3.73 / 3.70 | 4.77 / 4.63 / 4.67 | 7.63 / 6.77 / 6.63 |
| Vulkan | 5 | Fixed | 0.17 / 0.17 / 0.17 | 0.06 / 0.07 / 0.06 | 3.73 / 3.74 / 3.70 | 4.66 / 4.51 / 4.80 | 6.87 / 6.87 / 7.39 |
| Vulkan | 500 | Moving | 0.74 / 0.79 / 0.33 | 1.02 / 1.31 / 0.07 | 4.86 / 5.47 / 3.61 | 7.39 / 7.84 / 5.09 | 9.53 / 9.96 / 7.39 |
| Vulkan | 500 | Fixed | 0.74 / 0.78 / 0.36 | 1.08 / 1.31 / 0.07 | 5.73 / 5.37 / 3.62 | 7.46 / 7.89 / 5.21 | 9.49 / 9.79 / 7.52 |

**Approved.** Retain batched projection (B) for pages of many equally sized actors. Keep persistent uniforms (P) for the five large actors and as the control. T isolates the layout change and offers no measured reason to replace P on its own. Keep mixed sizes on the existing fallback. Two actor counts cannot establish a crossover threshold.

- **500 actors.** B improved wall time against P in all 12 matched comparisons. Median paired reductions were 32.5% fixed and 32.9% moving on Vulkan, 19.9% fixed and 17.5% moving on DX12. In the same order GPU projection dropped from 1.077 / 1.024 ms to 0.069 / 0.070 ms on Vulkan and from 0.902 / 0.903 ms to 0.068 / 0.066 ms on DX12. T alone lost all 12 wall comparisons against P. The gain comes from eliminating per-row dispatches and binding changes. The experiment does not separate those two effects.
- **Variation.** Maximum P/P median differences were 0.10 / 1.17 ms wall and 0.79 / 0.27 ms GPU on Vulkan / DX12. The 500-actor wall savings spanned 1.99–2.66 ms Vulkan and 0.88–1.80 ms DX12. Several individual DX12 gains are within that variation. Recheck at the next tier. GPU tile shading now dominates.
- **Five actors.** B took 0.06–0.28 ms longer than P in all three Vulkan fixed-camera pairs. The follow-up P/P control on that same case differed by up to 0.11 ms. Reversing order to B/P, P/B, B/P gave one loss of 0.16 ms and two wins of 0.08 and 0.13 ms. The CSV separates these runs as `dense-aa` and `dense-ba`. There was no reliable five-actor advantage.

**Correctness.** On each backend run `verify_projection_table` on three 129-point actors. The first Vulkan fixture passed a mask row where a zero-based view index was required. The supervisor stopped the failed process and recovered. After correcting the fixture both backends reproduced the original candidate records byte for byte across empty, full, disjoint, empty, middle-only and restored selections for T and B. One live lane per actor in the final workgroup tests the X guard. The release suite passed 225 active tests with 143 ignored. Workspace formatting passed and release Clippy retained 45 existing warnings.

All 122 final processes passed and recovered (96 timed runs, 24 diagnostics and two selection checks). Whole-board growth peaked at 479 MiB Vulkan and 503 MiB DX12 with the same 2,048 MiB peak and reserve guards. The 120 image runs matched the reference over four phases by BLAKE3, including the earlier 8B.6b manifests where available. For additional Many-Synchronised, Many-Shared-overlap and Many-Unique-overlap cases, verify phase zero against 8B.4 SHA-256 and compare all four phases between P and B on each backend. The sampled composition and capacity checks also passed. Diagnostic counters confirmed one projection dispatch with 500 rows, including when the camera or just one actor moved.

**Handover to 8C.** Keep the one-million-point page limit and preflight multi-page capacity, overlap and composition before increasing the total to five million.

**Reproduce.** Follow the [8B.6b commands](#8b6b-results) with `RWR_SCALE_BINDINGS` set to each mode above. Use `profile_projection_setup` for diagnostics and `profile_million_points` for timings. Run three fixed Many-Shared P/P pairs per backend first. Alternate P/T/B, B/T/P, P/T/B in separate supervised processes per case. Use the same RTX 5070 Ti, 1080p, 4× MSAA, Classic layers and independent animation with fixed or translating camera. Logs and hash comparisons are under `target/compute-rasterisation/1a03b35/`.

### 8C — Scale through ten million points

- [x] Progress through 1, 5 and 10 million point instances on both backends. Reuse the qualified 8B run where comparable. Preflight each increase, admit a supervised pilot and verify recovery before timing. Stop at the first unsupported tier.
- [x] Test fixed resolution and fixed projected density separately. Report character and pose counts, projected sizes, overlap, sample coverage, main and outline work, retained capacity and actual VRAM growth. Keep subpixel and heavily occluded cases distinct from the target workload.
- [x] Repeat the full-detail control with and without posed culling. Report the first reveal and steady playback separately. Track the most expensive phase as scale changes.

#### 8C results

Based on `ec6b493`. The [scale harness](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier.rs) streams whole actors through one million points of scratch. Each page reuses centres, projected ranks, cursors, headers and tile lists. Copy its live 8-byte winners into the view-wide buffer before reuse. Resolve once with global actor indices, including ties across page boundaries.

- [x] Verify the four one-million-point pilots against the 8B.6c fixed-view hashes. All four animation phases matched per backend and layout.
- [x] Preflight five million points, then run both layouts at 1080p and 4K on Vulkan and DX12. All eight pilots recovered. Peak estimated payload was 676 MiB.
- [x] Check sample coverage and deliberate cross-page overlap separately from throughput.
- [x] Verify the five-million-point series before admitting ten million.

**Validation.** Count the union of all four sample lanes from the projected outline rectangles, which contain their mains. Count an overlap once per sample with two or more distinct actors. Independently check the footprint bounds of every main and outline and compare total tile references with the GPU scan. At the centre pixel of each 8 × 8 tile, reconstruct the four sample winners from the projected records and check the resolved pixel within 0.000001 per channel. Hash the complete RGBA32F output for all four phases. This tests the resolver independently of its bins and winners, but still relies on GPU projection.

In a separate five-million-point 1080p pilot, translate the first actor on page two over actor zero with an offset of (4, 0, 2). Both APIs passed the cross-page colour checks. The Vulkan poses shared 129,274–130,277 samples. Exclude this deliberate overlap from timings.

**Method.** Shared source with independent animation phases, 200,000 points per dense patch or 2,000 per small actor. Use persistent projection for dense actors and batched projection for many actors. Keep the 8B long lens at one million. Multiply the tangent of half the field of view by 2 and 2.8 as the patch grid grows to 10 and 14 columns. At 1920 × 1080 the points shrink. Scaling both viewport dimensions by the same factor instead preserves point size. The vacant tail changes, so constant projected width does not imply constant total coverage.

One process per API, layout and resolution. Use 12 warm-up, 36 wall and 36 phase frames per run. Start with three posed/posed pairs to measure variation. Alternate posed/all, all/posed and posed/all on the same resident buffers. Both paths still compute posed boxes for the tile directory. Only the frustum test changes and every actor must survive. Record the first frame after allocation separately from the first frame of each replay. The serial wall interval starts before pose sampling and ends after GPU completion. The detailed GPU replay times skinning, projection, binning, sample shading, saving winners and the final resolve. Inspect all four frame hashes during warm-up and every page status after each run.

**Results.** The RTX 5070 Ti verified ten million point instances on Vulkan and DX12. **One million was the largest tested tier below 16.67 ms p95.** Every five- and ten-million-point case missed that target. This standalone staged renderer uses 4× MSAA, Classic main and outline layers and an empty opaque background. It does not include viewer integration, presentation or unrelated scene work.

Wall time in ms, **median / nearest-rank p95** across 108 measured frames per column and row. Posed applies the CPU frustum test. All bypasses that test. Each actor has an independent pose. See the [scale measurements](ref/plan_00025_scale.csv) for all 40 results including per-pair medians, timings by phase, allocations, measured growth and four image hashes per case.

| Million points | Width (px) | Actors | Vulkan posed | Vulkan all | DX12 posed | DX12 all |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 1920 | 5 | 4.17 / 5.69 | 4.19 / 5.59 | 4.82 / 7.22 | 4.87 / 7.19 |
| 1 | 1920 | 500 | 5.28 / 7.55 | 5.23 / 6.54 | 5.38 / 6.77 | 5.42 / 6.75 |
| 5 | 1920 | 25 | 16.99 / 18.92 | 17.23 / 24.49 | 19.11 / 20.93 | 18.97 / 20.68 |
| 5 | 1920 | 2500 | 22.31 / 24.41 | 22.38 / 24.43 | 22.19 / 24.16 | 21.86 / 23.99 |
| 5 | 3840 | 25 | 21.26 / 22.55 | 21.25 / 22.60 | 24.07 / 25.31 | 23.88 / 25.44 |
| 5 | 3840 | 2500 | 26.81 / 28.28 | 26.70 / 27.98 | 31.14 / 34.29 | 31.22 / 35.06 |
| 10 | 1920 | 50 | 41.20 / 44.93 | 41.17 / 44.37 | 38.35 / 40.38 | 38.11 / 40.11 |
| 10 | 1920 | 5000 | 51.04 / 56.38 | 47.02 / 49.42 | 43.99 / 47.52 | 48.17 / 52.51 |
| 10 | 5376 | 50 | 41.73 / 43.82 | 41.84 / 43.10 | 48.02 / 49.68 | 48.13 / 49.35 |
| 10 | 5376 | 5000 | 57.69 / 61.03 | 57.68 / 61.12 | 58.68 / 61.88 | 58.78 / 61.95 |

- **Work.** Each point contributes one main and one outline, so ten million points project 20 million candidates. At 1080p the main / outline widths decrease from approximately 3.75 / 4.75 px to 1.88 / 2.37 px and 1.34 / 1.70 px. No subpixel case entered the comparison. The constant-density views preserve 3.75 / 4.75 px. At ten million, tile references rise from 28.2–28.4 million to 46.8–46.9 million. Coverage progresses from about 35% to 46% to 48%. No nominal sample contained multiple actors. Each patch has ten points in depth, so this measures substantial self-occlusion. It does not qualify arbitrary transparent stacks.
- **First reveal.** At ten million the first posed frame after allocation took 37.78–74.29 ms, with pipeline creation and preflight excluded. First-frame medians on resident paired replays were 37.62–58.67 ms across both modes. Only the initial posed trial has a cold first frame.
- **Bottleneck.** Sample shading dominated every measured case. At ten million with posed culling it took 23.85–36.54 ms on its own, against 32.11–45.64 ms total GPU time. Projection took 0.60–1.10 ms, saving winners 0.12–1.20 ms and the final resolve 0.09–1.05 ms. Separate timestamp replays mean phase medians need not sum to total GPU time. CPU sampling including synthetic pose remapping reached 8.59 ms and CPU setup reached 6.10 ms.
- **Culling.** The median of the per-case A/A median differences was 0.24 ms. The largest individual A/A difference was 8.21 ms. At ten million and 5,000 actors in HD the posed median was 4.03 ms slower on Vulkan and 4.17 ms faster on DX12. Both comparisons changed sign within the three pairs. GPU shading varied by several milliseconds despite identical visible work. These data do not establish a selection benefit or penalty. Keep both controls.
- **Capacity.** At ten million, retained winners used 46–102 MiB at 1080p and 332–436 MiB at fixed density. In the largest case the live winner scratch added 47 MiB. Depth and output each occupied about 248 MiB. The largest forecast was 1,155 MiB. The highest observed whole-board increase was 1,462 MiB over idle, including driver and other board activity. Every supervised child exited and recovered. No unsupported tier through ten million.
- **Parity.** All 960 warm-up hashes matched their own backend's four-phase pilot. The one-million-point hashes also match 8B.6c. Coverage counts matched across backends in all 40 nominal phases, but raw RGBA32F hashes differed across APIs. The independent colour checks passed on both. Cross-API pixel equivalence remains unverified.

**Reproduce.** Use the [8B.4 supervisor setup](#8b4-results) and the same release features with `RWR_DIR` pointing at vanilla's installation. Select `RWR_PAGES=1|5|10`, `RWR_SCALE=Dense|Many`. Leave `RWR_FIXED_DENSITY` unset for 1080p or set it to 1 for 3840 × 2160 at five million and 5376 × 3024 at ten million. Run the ignored CPU test `preflight_tier` first. Run `profile_tier` under the supervisor with `RWR_TIER_PILOT=1` and check recovery. Only the separate five-page dense HD overlap pilot also sets `RWR_CROSS_PAGE=1`. Unset both flags before timing with `RWR_TIER_ORDER=PPPPPPPAAPPA`. Use 2,048 MiB each for peak and reserve, zero resize and a 300 s deadline. Local logs live under `target/compute-rasterisation/ec6b493/verified/`.

**Checks.** `cargo fmt --all --check` and `git diff --check` passed. With the [local ATL setup](#35b-results), `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe,bevy/statically-linked-dxc --lib` passed 225 tests with 145 ignored. Release Clippy with the same package and features and `--lib --tests` completed with 45 existing warnings. After timing, inline one redundant test fixture binding and repeat the release tests. The measured code lives entirely in the standalone test harness.

**Recommendation for 8D.** Start with the sample shading loop. Count candidate visits per sample and how many pass coverage and depth. Compare exact ways to reject covered work earlier before spending time on faster projection or a cheaper final resolve. Retain the current full-detail baseline and test one change at a time.

### 8D — Investigate measured bottlenecks

**Question.** How much work can we avoid before selecting the visible surface of each character? In [8C](#8c-results) at `5e75113`, sample shading alone took 23.85–36.54 ms at ten million points with posed culling. Start with [`shade_actor_tiles`](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas.wesl#L66).

At 1080p with 50 actors, 28,220,004 mean tile references × 64 pixels × 4 samples imply **7.22 billion candidate visits per frame**. About 3.96 million samples were covered, with no overlap between actors. At most that many distinct points could win in this view. A point can win multiple samples. Count distinct winners to measure actual self-occlusion. Measure speedups separately.

**Keep the comparison exact.** Preserve both layers for Classic. Compare other styles with their own references in [8D.3.6](#8d36--measure-main-only-rasterisation-and-outlines). Keep four fixed sample positions, half-open footprints, reverse Z including equality with opaque depth, and the original rank tie-break regardless of scatter order. Select a surface per actor per sample before compositing. A fading actor must leave the actor behind it available, including across page boundaries.

#### 8D.1 — Measure wasted work

- [x] In a diagnostic replay, count list lengths, candidate visits, footprint misses, covered samples rejected by opaque depth, losses to the current actor winner and winner updates. Split main and outline. Record the median, p95 and maximum list length, plus contention at busy samples.
- [x] Count distinct projected points, points covering any sample and final winning points using actor and original point ID across both layers. Separate zero coverage, opaque occlusion and self-occlusion by testing whether a point survives opaque depth anywhere before counting its final wins. An intermediate winner may lose later. Reconcile the final counts with the [8C coverage data](ref/plan_00025_scale.csv).
- [x] Accumulate per tile or page and sum with 64-bit counters on the host. Keep instrumentation and readbacks outside timing. Compare dense and many-actor layouts at fixed resolution and fixed density. Include a sparse view, close-up, depth stack and cross-page overlap as separate controls.

##### 8D.1 results

**Method · `547ab36` plus diagnostics.** The [untimed replay](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/work.rs) reads the GPU’s actual tile headers, scattered IDs and winners while the 8C pilot still has the projected records for that page. For each actor tile, charge every list entry for all 256 sample visits. Enumerate just the covered lanes with the shader’s half-open fixed-point bounds, replay the original scatter order and compare every depth and owner against the GPU, including empty lanes. Sum on the CPU with 64-bit counters. These counts describe logical visits. Hardware loads and GPU time need separate measurements.

- [x] Verify sparse, close-up, stacked and opaque controls on both backends. All 256 isolated points survived. The 112 px main with a 114 px outline won through both layers. The 256-deep stack left one point. Opaque depth hid exactly 128 of 256 points.
- [x] Match the 8C one-million-point hashes and sample counts. In both layouts every point reached a sample, but only about 13% won.
- [x] Verify all larger tiers, fixed-density cases and the cross-page overlap.

**Distinct points per frame.** Each row averages four phases on both backends. Count each actor and point index once even if the source is shared, both layers win or the point covers many samples. The nominal grids have no actor overlap and an empty opaque buffer. Every point covered at least one sample, so every non-winner was hidden within its own actor. The synthetic patches are ten points deep. Other clouds can have different ratios.

| Points | Actors | View (px) | Winners | Outline only | Self-occluded | Visits covering the sample | Tile list p95 |
| ---: | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 1M | 5 | 1920 × 1080 | 131,314 | 23,989 | 868,686 | 12.22% | 500 |
| 1M | 500 | 1920 × 1080 | 126,549 | 21,293 | 873,451 | 12.22% | 500 |
| 5M | 25 | 1920 × 1080 | 661,837 | 61,032 | 4,338,163 | 4.48% | 1,297 |
| 5M | 2,500 | 1920 × 1080 | 635,518 | 50,981 | 4,364,482 | 4.50% | 1,251 |
| 5M | 25 | 3840 × 2160 | 815,844 | 124,711 | 4,184,156 | 12.18% | 495 |
| 5M | 2,500 | 3840 × 2160 | 792,678 | 121,121 | 4,207,322 | 12.20% | 496 |
| 10M | 50 | 1920 × 1080 | 1,342,898 | 123,934 | 8,657,102 | 2.58% | 2,002 |
| 10M | 5,000 | 1920 × 1080 | 1,274,547 | 114,913 | 8,725,453 | 2.58% | 1,800 |
| 10M | 50 | 5376 × 3024 | 1,767,361 | 209,003 | 8,232,639 | 12.20% | 492 |
| 10M | 5,000 | 5376 × 3024 | 1,721,194 | 205,437 | 8,278,806 | 12.20% | 495 |

**Where the work goes.** With 50 actors at ten million points and 1080p, the mean 7.224 billion visits break down into 7.038 billion footprint misses and 186.6 million covered tests. Of those covered tests, 157.9 million lost immediately to an existing actor winner and 28.7 million updated the winner. About 24.8 million updates were subsequently displaced. The final 3.96 million winning samples came from 1.34 million distinct points. About 124,000 of those points won only through their outlines. Scatter order can change the update count without changing the final result.

**Contention.** At ten million and 1080p the median covered actor sample had 52 candidates in both layouts. The busiest samples had 159 with 50 actors and 120 with 5,000 actors. In the isolated stack, 512 candidates competed at a single sample. These counts measure geometric overlap. They indicate potential contention if 8D.3 uses atomic updates. The current shader gives each sample a single writer.

**Evidence.** The [96 diagnostic rows](ref/plan_00025_sample_work.csv) separate main and outline, frame and backend. List percentiles include empty tiles in the actor rectangles. Contender percentiles exclude untouched samples. The table above averages per-frame list p95. For the cross-page pair the two independent surfaces both win in the shared area. Summed actor wins matched the screen union plus the doubly covered samples. This checks per-actor ownership before blending.

**Checks.** All 80 nominal images matched their own backend’s [8C hashes](ref/plan_00025_scale.csv). The eight cross-page images matched the corresponding local 8C pilots. The replay agreed with every GPU depth and owner. Between APIs the total distinct winner counts differed by up to 51 points for the same case and phase. This does not bound the number of individual IDs that changed. All 24 supervised children recovered, with peak board usage 1,425 MiB above idle. The release suite passed 227 tests with 146 ignored. Formatting passed and release Clippy reported the existing 45 warnings.

**Reproduce.** Follow the [8C pilot setup](#8c-results) with `RWR_TIER_PILOT=1` and `RWR_SAMPLE_WORK=1` for `profile_tier`. Include the separate five-page overlap case. Run `verify_sample_work` under the same supervisor for the four isolated controls. Logs are under `target/compute-rasterisation/547ab36/`. The shader and timed path are unchanged.

**Next.** Try A first, then compare B independently. At 1080p, only about 2.6% of ten-million-point visits reached a covered sample. A can share candidate loads across four samples. B can avoid enumerating many misses but must handle busy samples efficiently. The close-up control covered 88.3% of its visits. Keep it as a counterexample before choosing either traversal. No timing gain is inferred from these counts.

#### 8D.2 — A · Traverse once per pixel

- [x] Assign one 8 × 8 workgroup per actor tile. Each thread loads each candidate once, computes an exact four-bit coverage mask and maintains four independent depth and priority pairs. Skip empty masks and preserve empty sample writes.
- [x] Compare with 8C. The 1080p example implies 1.81 billion list visits. Measure the cost of the extra live state, including register pressure or spills where observable. Retain four-sample output throughout.

##### 8D.2 results

**Method · `16d784a` plus A.** [One thread per pixel](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas.wesl#L99) visits the actor list once and tests all four fixed sample locations against each footprint. It skips empty masks and compares covered lanes against their own depth and rank. The Z dispatch count falls to a quarter. The 50-actor 1080p example goes from 7.22 to 1.81 billion logical visits per frame. Sample positions, winner storage, both Classic layers and the final resolve stay unchanged. Neither traversal changes the viewer.

- [x] On Vulkan and DX12, compare `verify_actor_tiles` and `verify_sample_work` for both traversals. Check ties, opaque depth, partial tiles, stale slots, independent actors, close-ups and deep stacks.
- [x] Verify one and five million points against the [8C hashes](ref/plan_00025_scale.csv) and 8D.1 replay, including separate five-page overlap pilots.
- [x] Verify ten million points at 1080p and fixed density on both backends.
- [x] Compare paired wall, GPU and shading times against control repeats for every tier.

**Parity.** The 80 nominal pilot frames and eight overlap frames matched their respective 8C backend hashes. The CPU replay agreed with every GPU owner and depth. The same pages retain four independent winners per pixel. There are no additional winner buffers. Hardware register counts and spills were unavailable, so the timings include their net cost without attributing a cause.

**Reproduce.** Use the [8C setup](#8c-results) and the release test binary with `visibility-probe,bevy/statically-linked-dxc`. Supervise `profile_tier` with `RWR_TIER_PILOT=1`, `RWR_SAMPLE_WORK=1` and `RWR_TIER_ORDER=p` for untimed verification. Unset the first two variables for timing and use `RWR_TIER_ORDER=PPppPPPPpAAaaAAAAa`. Uppercase selects 8C and lowercase selects A. P/p applies posed frustum culling and A/a submits all actors. Each triplet runs the control twice and the candidate once, reversing the order in the middle triplet. Compare the middle run with the candidate and with the other control separately. Logs are under `target/compute-rasterisation/16d784a/`.

**Results.** A reduced median wall time in all 40 configurations on the RTX 5070 Ti. At ten million point instances, median shading fell by 46–62% and wall time by 30–38%. Each figure below is a median in ms with posed culling, **8C → A**, over 108 measured frames per variant. These are standalone serial timings through GPU completion. They exclude the viewer and presentation.

| Points | Actors | Resolution | Vulkan wall | DX12 wall | Vulkan shading | DX12 shading |
| ---: | ---: | --- | ---: | ---: | ---: | ---: |
| 1 M | 5 | 1920 × 1080 | 4.67 → 2.81 | 5.34 → 3.12 | 2.63 → 1.02 | 3.09 → 1.28 |
| 1 M | 500 | 1920 × 1080 | 5.91 → 2.91 | 5.61 → 3.32 | 2.99 → 1.05 | 3.19 → 1.30 |
| 5 M | 25 | 1920 × 1080 | 19.36 → 13.10 | 21.20 → 14.38 | 11.37 → 4.74 | 13.28 → 5.51 |
| 5 M | 2,500 | 1920 × 1080 | 24.61 → 15.42 | 23.77 → 16.35 | 15.27 → 6.52 | 14.97 → 6.61 |
| 5 M | 25 | 3840 × 2160 | 27.62 → 14.89 | 26.72 → 16.72 | 14.70 → 6.25 | 17.18 → 7.17 |
| 5 M | 2,500 | 3840 × 2160 | 27.60 → 16.62 | 28.71 → 18.36 | 16.64 → 5.76 | 17.58 → 6.69 |
| 10 M | 50 | 1920 × 1080 | 31.69 → 22.15 | 35.86 → 25.16 | 19.35 → 9.89 | 23.11 → 12.20 |
| 10 M | 5,000 | 1920 × 1080 | 40.96 → 26.62 | 39.90 → 28.09 | 25.14 → 10.62 | 24.99 → 12.92 |
| 10 M | 50 | 5376 × 3024 | 39.91 → 25.65 | 45.52 → 28.31 | 24.89 → 10.56 | 30.35 → 13.22 |
| 10 M | 5,000 | 5376 × 3024 | 47.19 → 30.51 | 53.35 → 36.01 | 27.98 → 10.55 | 31.44 → 13.71 |

**Variation.** The [paired measurements](ref/plan_00025_sample_traversal.csv) include both selection modes. For each metric, `base` is 8C, `pixel` is A and `noise` is the largest difference between repeated control medians in that configuration. `wins` counts faster paired medians and `above` counts gains exceeding that noise. Gains are percentages. Each metric improved in 119 of 120 pairs and cleared its own noise threshold in 117. The one slower pair was Vulkan with 500 actors and no frustum test. For five and ten million points, all 96 wall comparisons exceeded noise.

**Frame budget.** A improved nearest-rank p95 in 37 of 40 wall comparisons, 36 GPU comparisons and 35 shading comparisons. The three wall regressions were on Vulkan. At 1080p, 25 actors with culling rose from 21.94 to 32.26 ms and 2,500 without culling rose from 26.77 to 34.15 ms. At 5376 × 3024, 5,000 without culling rose from 51.79 to 52.47 ms. Shading p95 fell in all three separate phase replays. The cause of the spikes remains open. All eight one-million-point configurations met 16.67 ms wall p95, three of 16 at five million met it and none at ten million did.

**Checks.** All 1,440 warm-up hashes matched the backend-specific reference across 360 timed runs. All 46 supervised children recovered. Peak board growth above idle was 1,470 MiB. The release library suite passed 227 tests with 146 ignored. Formatting passed and release Clippy reported 45 existing warnings.

**Recommendation.** Carry A into the comparison with B. At ten million and 1080p with posed culling, shading still takes 9.89–12.92 ms. With 5,000 actors, CPU pose evaluation and setup also take about 9.7 ms combined. Keep those costs visible when assessing further GPU gains.

#### 8D.3 — B · Distribute candidates across threads

- [x] Start independently from 8C. Let one workgroup own the tile and distribute candidates across lanes. Clip each footprint to the tile, visit only touched pixels and test the exact samples. Publish winners once after synchronisation.
- [x] Budget 2 KiB for 256 eight-byte winners before any other workgroup storage. Test separate 32-bit depth and priority passes with a workgroup barrier between them. Probe packed 64-bit atomic maximum separately where supported in workgroup memory. [Stage 3.5](#35b-results) tested storage atomics. Check hot samples, partial tiles, ties and empty outputs.
- [x] Compare A, B and 8C on identical inputs. Include list building, initialisation, synchronisation and writeback. Report whether the preferred traversal changes with projected width or overlap.

##### 8D.3 results

**Method · `a233ac7` plus B.** [Candidate traversal](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/distribute.wesl) distributes consecutive list entries over 64 lanes. Each lane clips its rectangle to the tile and viewport and checks the four fixed sample offsets only in the touched pixels. After a barrier each lane writes four samples, including empty slots. Opaque depth can be checked once at writeback because a nearer opaque sample hides every candidate behind the nearest one.

- **Split** uses two arrays of 256 atomic 32-bit words. Find the maximum depth, synchronise, then revisit the candidates and maximise the rank only for matching depths.
- **Packed** places depth in the high word and rank plus one in the low word. A single 64-bit atomic maximum per covered sample settles both. The final atomic load needs `SHADER_INT64_ATOMIC_ALL_OPS` alongside `SHADER_INT64`. Check both adapter and device. Both Vulkan and DX12 with static DXC supported this on the RTX 5070 Ti.

Both variants use 2,048 bytes of workgroup storage, verified from the compiled module. The normal and rejected pages share the same barriers. Both APIs passed partial tiles, clear and reuse, ties, outline-only hits, opaque depth, sparse points, a close-up and a 256-deep stack.

**Reproduce.** Build the [8D.2 release tests](#8d2-results) and supervise `verify_actor_tiles`, `verify_sample_work` and `profile_tier` in separate children on each API. Use the same 8C workloads and budgets. For pilot verification use `RWR_TIER_PILOT=1`, `RWR_SAMPLE_WORK=1` and `RWR_TIER_ORDER=BK`. The two new paths matched all 160 nominal and 16 cross-page reference images against their own backend. The independent CPU replay agreed on every sample depth and owner, including the empty slots.

For timing, unset both diagnostic flags. Use `RWR_TIER_ORDER=PppBKKBppPpBPKpAaabkkbaaAabAka`. Each block of five runs contains one 8C control, two A controls, one split B and one packed B on the same buffers. The first 15 runs use posed culling (`P p B K`), the last 15 submit all actors (`A a b k`). For the additional five-page overlap comparison set `RWR_CROSS_PAGE=1` and use the first 15 runs only. Retain list building, workgroup initialisation, barriers, publication and resolve in the total. As in 8C, hash four warm-up frames, measure 36 serial frames, then replay 36 for detailed GPU timings.

**Results.** Median serial wall time in ms, **8C / A / split B / packed B**. Each entry pools 108 frames with posed frustum culling. Use these same-session controls when comparing traversals. This standalone test excludes viewer work and presentation.

| Points | Actors | Resolution | Vulkan | DX12 |
| ---: | ---: | ---: | ---: | ---: |
| 1 M | 5 | 1920 × 1080 | 4.09 / 2.53 / 2.82 / 2.45 | 4.57 / 2.84 / 3.63 / 2.75 |
| 1 M | 500 | 1920 × 1080 | 4.70 / 2.85 / 2.99 / 2.69 | 5.10 / 3.10 / 3.90 / 3.03 |
| 5 M | 25 | 1920 × 1080 | 16.00 / 10.84 / 8.67 / 8.04 | 18.21 / 11.99 / 10.35 / 8.61 |
| 5 M | 2,500 | 1920 × 1080 | 20.77 / 13.18 / 10.62 / 9.97 | 20.17 / 13.46 / 12.05 / 10.34 |
| 5 M | 25 | 3840 × 2160 | 19.98 / 12.59 / 14.17 / 12.25 | 22.88 / 14.12 / 18.52 / 13.74 |
| 5 M | 2,500 | 3840 × 2160 | 24.22 / 14.86 / 16.42 / 14.71 | 25.23 / 16.22 / 21.23 / 16.38 |
| 10 M | 50 | 1920 × 1080 | 31.37 / 21.68 / 15.52 / 14.57 | 35.63 / 24.94 / 18.83 / 16.34 |
| 10 M | 5,000 | 1920 × 1080 | 40.93 / 26.45 / 19.86 / 18.29 | 39.77 / 27.86 / 21.93 / 18.99 |
| 10 M | 50 | 5376 × 3024 | 39.65 / 24.77 / 28.20 / 24.88 | 45.46 / 28.31 / 37.77 / 27.81 |
| 10 M | 5,000 | 5376 × 3024 | 47.42 / 30.10 / 33.71 / 29.76 | 49.91 / 32.14 / 42.17 / 32.24 |

**Footprint size.** All 16 nominal configurations at 1.34–1.88 px main width (five and ten million at 1080p) favoured packed B over A. It reduced median shading by 54–74% and wall time by 23–35%. All 48 paired wall medians improved, 46 beyond the largest corresponding A/A difference. Split B also beat A in all 16 cases. At about 3.75 px (the other 24 configurations), packed B ranged from 2% slower to 6% faster than A. Only 20 of 72 paired gains cleared noise and six losses cleared it. Split B lost all 24 median comparisons by 5–33%. Wider footprints give each candidate more samples to update. The tests also change resolution and tile occupancy, so they do not establish a switching threshold.

**Overlap.** In the separate five-million-point overlap case, packed B still won. With 25 actors at 1080p, A → packed B was 10.98 → 8.08 ms on Vulkan and 12.06 → 8.61 ms on DX12. Actors keep separate tile lists. This is one overlapping pair across pages. The close-up and 256-deep stack are correctness controls only.

**Ten million at 1080p.** For 50 actors with culling, packed B reached **14.57 ms median / 15.24 ms p95** on Vulkan. DX12 narrowly missed the 16.67 ms budget at 16.34 / 16.90 ms. With 5,000 actors the two wall medians were 18.29 and 18.99 ms. Pose and setup together cost about 9.2 ms, while median GPU time was 8.45 and 9.11 ms. Binning now costs about 4 ms, comparable to or more than shading at 2.86 and 4.11 ms. With 50 actors, skinning alone cost 5.55 and 5.82 ms. Consider these limits when reviewing smaller tiles.

**Evidence.** The [paired timings](ref/plan_00025_candidate_traversal.csv) give wall, GPU and shading medians, nearest-rank p95 and three run medians. Compare each traversal to `pixel` (A). `repeat` is the second A measurement, `sample` is 8C. Noise is the largest absolute paired difference between A runs. Wins count lower medians and the two `above` counts require differences larger than noise. Across 40 nominal configurations packed B lowered median wall time in 33 and p95 in 32. All 2,520 warm-up hashes matched alongside the 176 pilot checks. All 48 supervised children recovered. Peak board growth was 1,480 MiB. Local evidence is in `target/compute-rasterisation/a233ac7/`. The release suite passed 228 tests with 146 ignored. Formatting passed and release Clippy reported 45 existing warnings.

**Decision · Packed B approved.** Use packed B as the small-footprint baseline on devices with 64-bit workgroup atomics. This decision applies to the standalone experiments. The viewer remains unchanged.

**Other recommendations.** Retain A as the portable and wider-footprint comparison and split B as a research control. Defer automatic switching until a camera sweep demonstrates a repeatable crossover.

#### 8D.3.5 — Profile binning and CPU poses

**Why now?** At `e0d501f`, [packed B](ref/plan_00025_candidate_traversal.csv) made shading cheaper than binning on Vulkan in both ten-million-point 1080p layouts. The [fixture](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/fixture.rs) also does extra work for every synthetic pose. Separate these costs before choosing an optimisation.

| Actors | CPU pose | CPU setup | GPU skinning | GPU binning | GPU shading | Serial wall |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 50 | 0.05 ms | 1.03 ms | 5.55 ms | 3.96 ms | 2.55 ms | 14.57 ms |
| 5,000 | 5.30 ms | 3.94 ms | 0.23 ms | 4.18 ms | 2.86 ms | 18.29 ms |

Medians with posed culling. The layout also changes projection strategy. Compare each layout with itself. Keep the 50-actor skinning cost visible when prioritising work.

- [x] **CPU** — Split clip sampling and matrix construction from the fixture’s decomposition, SLERP and reconstruction. At 5,000 poses × 17 bones that is 85,000 extra conversions per frame. Time batches to limit instrumentation overhead. Separate draw preparation, bounds and selection, page planning, pose and job updates, uploads and encoding. Cross-check with real rigs.
- [x] **GPU** — Split the [binning interval](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas.rs) into clears, count, local scan, block totals, offset propagation and scatter. Sum across pages. Separately record references per layer, tile occupancy, repeated destinations and scratch bytes. Check that profiling does not perturb the ordinary wall replay.
- [x] **Compare** — Follow [8F](#8f--verify-and-review) on Vulkan and DX12. Reuse 8D.3’s small and wide footprints, both actor counts and the cross-page control. Report median and p95, including A/A variation, cold costs and memory. Preserve per-backend hashes, sample owners, depth, ties and overflow behaviour.

**CPU verification · `1d7524a` plus profiling changes.** The release test `verify_pose_batches` found byte-identical matrices for the pink cowboy and female agent running at four phases. For each rig it compared one unmodified pose and a 5,000-pose synthetic batch against the original interleaved loop.

**Review the profile.** If independent poses dominate CPU work, investigate [Bevy worker batches](plan_00018_voxel_rendering.md#establish-the-cpu-reference) separately. Freeze the CPU path for the outline comparison. Even if count or scatter dominates binning, run 8D.3.6 before optimising shared Classic references. Smaller tiles can increase binning cost even when shading gets cheaper.

##### 8D.3.5 results

**Scope.** Packed B with posed culling, two Classic layers, four samples and staged skinning on the RTX 5070 Ti. These are serial standalone stress tests. They exclude presentation, viewer systems and screen-space effects. Compare each layout with itself. Dense uses persistent projection and Many uses batched projection.

**Reproduce.** From `1d7524a` with these profiling changes, run `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe,bevy/statically-linked-dxc --lib`. Set `RWR_DIR` to the game root. Use the resulting test executable with `--ignored --nocapture --test-threads=1`. Run `verify_pose_batches` on the CPU and supervise each `profile_tier` child as in [8D.3](#8d3-results) with 2,048 MiB peak allowance and 2,048 MiB reserve.

- Use `RWR_SCALE=Dense` or `Many`, `RWR_PAGES=1`, `5` or `10`. Repeat the larger tiers with `RWR_FIXED_DENSITY=1` for 3840 × 2160 and 5376 × 3024. Also run `RWR_CROSS_PAGE=1` on five Dense pages at 1080p.
- Pilot each case with `RWR_TIER_PILOT=1`, `RWR_SAMPLE_WORK=1` and `RWR_TIER_ORDER=D`. Then unset the two diagnostic flags and time `RWR_TIER_ORDER=KKDDKKKKD` as repeat/K/D, D/K/repeat, repeat/K/D. Both K and D start with 12 warm-ups and 36 serial frames using the interleaved pose loop. Only D’s subsequent 36-frame breakdown separates the CPU batches and adds eight GPU timestamps per page. Read back outside timing.
- The [22 comparisons](ref/plan_00025_binning_profile.csv) report medians and nearest-rank p95 across 108 frames per arm. K supplies ordinary wall, CPU and GPU totals. D supplies the substeps. Sum each interval across pages per frame before aggregating. `delta` is the median paired D minus K difference. `aa_max` is the largest absolute repeat versus K difference. `first` and `repeat_first` measure the first frame of the first trial and median first frame of subsequent trials, excluding device and pipeline setup.

**Ten million points at 1080p.** Times in ms. The only 60 FPS p95 pass here was Vulkan with 50 actors.

| API | Actors | Wall median / p95 | GPU median / p95 | CPU pose / setup | Skin | Bin | Count / scatter in D | Shade |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 50 | 15.27 / 16.09 | 13.54 / 14.11 | 0.09 / 1.28 | 5.72 | 4.09 | 1.82 / 2.06 | 2.50 |
| DX12 | 50 | 16.72 / 17.28 | 14.75 / 15.26 | 0.09 / 1.36 | 5.83 | 3.88 | 1.73 / 2.00 | 3.82 |
| Vulkan | 5,000 | 22.04 / 22.72 | 8.43 / 9.28 | 8.40 / 4.36 | 0.23 | 4.36 | 1.79 / 2.20 | 2.87 |
| DX12 | 5,000 | 22.96 / 23.98 | 9.28 / 9.94 | 8.40 / 4.54 | 0.17 | 4.07 | 1.77 / 2.09 | 4.12 |

**CPU work.** At 5,000 actors both APIs spent about 3.87 ms sampling the clip and constructing matrices, including the output allocation. The synthetic patches alone needed another 4.55 ms for 85,000 decompositions, SLERPs and reconstructions. In D, preparing draws took 0.79–0.80 ms, bounds 0.51–0.52 ms, selection about 0.09 ms and page plans 0.59 ms. Preparing links, rotating poses and remapping jobs cost about 0.59 ms together. CPU uploads include directory, link, bone and job writes. Projection setup includes its own writes. Encoding includes the extra timestamps. D’s CPU intervals describe a different replay and need not sum to K’s median.

**GPU work.** Count and scatter consumed 89.6–95.8% of the interval between D’s first and last bin stamps. The three scan stages together took about 0.14–0.25 ms at ten million points and 1080p. At 5376 × 3024, shading again dominated the GPU at 9.81–13.72 ms against 4.11–5.05 ms for binning.

**Destinations.** Across the four pilot phases, 74.6–98.0% of allocated actor tiles had references. For each actor tile, count the distinct 128-rank source workgroups represented in the scattered IDs. The remaining 96.1–98.3% of references repeated a destination within their source group. That suggests trying local aggregation if binning still dominates after 8D.3.6. This measures address reuse. It gives no direct measurement of atomic stalls or achievable speedup. At ten million points and 50 actors at 1080p, main and outline averaged 13.56 M and 14.66 M references. Reusable bin scratch occupied 32.03–32.29 MB across all cases, including the 32 MB ID allocation and excluding records, directories and winners.

**Instrumentation.** In 18 of 22 cases the median paired wall difference fell within the largest repeat versus K difference. Three exceeded it in the slower direction and one in the faster direction (range −0.29 to +0.54 ms). The wall loop has no extra GPU stamps. D’s detailed bin interval exceeded repeat noise in 13 cases, with a median paired increase of 0.030 ms across all 22. Use K for totals and D for attribution. Tiny changes need independent confirmation.

**Checks.** All 44 supervised Vulkan and DX12 children recovered. Maximum observed board growth was 1,545 MiB. All 88 pilot images and 792 warm-up images matched the existing per-backend hashes. The pilot replay verified depth and rank per sample, including empty slots. Coverage, point classifications, list statistics and cross-page overlap matched 8D.3. Every page status stayed clear. No capacity or overflow policy changed. Local evidence is under `target/compute-rasterisation/1d7524a/`. Formatting passed, 228 release library tests passed, 147 were ignored by default and release Clippy reported 45 existing warnings. The installed-rig test ran separately.

**Why poses rose from 5.30 to 8.40 ms.** A CPU-only check compiled the original `1d7524a` loop alongside the refactored loop. For 2,500 and 5,000 poses, median paired differences were +0.011 and −0.036 ms, within repeat differences of 0.036 and 0.120 ms. Both gave byte-identical matrices. One additional unrestricted Vulkan run moved between 5.34 and 8.49 ms for 5,000 poses within the same process.

On the Core Ultra 7 265KF, restricting the benchmark processes to one Windows CPU efficiency class at a time reproduced both timings. The six supervised Vulkan runs used the same rebuilt executable, ten Many pages at 1080p, in P/E, E/P, P/E order. Each ran the same nine trials. The table pools all 972 serial frames per class and 324 D breakdown frames per class. Values are median / p95 in ms, except the two CPU breakdown columns which give medians.

| Allowed cores | CPU pose | Sampling | Fixture adaptation | GPU | Wall |
| --- | ---: | ---: | ---: | ---: | ---: |
| 8 performance (class 1) | 5.38 / 5.77 | 3.12 | 2.26 | 8.68 / 9.65 | 18.90 / 20.07 |
| 12 efficiency (class 0) | 8.40 / 8.48 | 3.88 | 4.56 | 8.81 / 9.64 | 22.42 / 23.68 |

All three paired pose differences were 3.01–3.03 ms. Within either class the three run medians spanned at most 0.02 ms. These results make scheduling a plausible explanation for the historical difference. Earlier runs did not record core placement. All seven additional children recovered and matched 252 warm-up hashes. Their results are separate from the unrestricted CSV. No affinity settings persist.

**Recommendation for review.** Freeze the interleaved CPU path for [8D.3.6](#8d36--measure-main-only-rasterisation-and-outlines). On hybrid CPUs, record the allowed core class and use the same class for matched timings. Repeat any comparison that changes CPU timing bands. Measure the saving from removing Classic’s second candidate before optimising list construction. Consider Bevy worker batches separately using real rig sampling costs, with the synthetic adaptation reported apart.

#### 8D.3.5B — Improve skinning work distribution

**Question.** Can we make skinning large actors cheaper by giving the GPU more independent workgroups, while keeping small actors cheap? The [skinning shader](../../crates/bevy_voxel_anim/src/skin_centres.wesl) assigns 128 threads to each job. The [tier harness](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier.rs) currently submits one job per actor on each million-point page.

| Layout | Actors per page | Points per actor | Current groups per page | Groups at 2,048 points per job | Current Vulkan skinning across ten pages |
| --- | ---: | ---: | ---: | ---: | ---: |
| Dense | 5 | 200,000 | 5 | 490 | 5.72 ms |
| Many | 500 | 2,000 | 500 | 500 | 0.23 ms |

The times are [8D.3.5 baseline medians](#8d35-results) at 1080p. The proposed group counts are calculated. Measure each layout against its own control before attributing the gap to parallelism.

- [x] **A · Start with 2,048 points per job.** In the standalone harness, split CPU-generated skinning jobs into contiguous chunks. Advance both source and posed-centre offsets, preserve the pose slot and clamp the final count. Keep one dispatch per page, the existing shader and the original actor rows for projection, culling and ownership. Leave the viewer unchanged.
- [x] **Verify exact coverage.** Test empty ranges, partial groups, exact multiples, chunk boundaries, non-zero offsets, shared sources and remapped poses. Check that every destination is written exactly once and that job buffers and dispatches fit device limits. Compare posed-centre bytes with the unsplit control before checking sample owners, depth, ties, overflow and per-backend image hashes, including cross-page overlap.
- [x] **Sweep chunk sizes.** Compare 2,048 with the unsplit control first, then bracket with 128 and 4,096 and test 512 and 1,024. Screen both layouts at one million points. Confirm promising sizes at ten million on Vulkan and DX12. Hold packed B, both Classic layers, camera, actor order and CPU pose evaluation fixed.
- [x] **Measure the full cost.** Follow [8F](#8f--verify-and-review) with matched CPU core classes, A/A noise and at least three alternating pairs. Record median and p95 skinning, total GPU and serial wall times, CPU job preparation and uploads, job counts, uploaded bytes and peak memory. Keep validation readbacks outside timings.
- **B · Conditional 2D dispatch (deferred).** If CPU preparation or upload costs materially offset GPU gains, compare one actor row per character with a second dispatch dimension for chunks. Include mixed actor sizes and count idle workgroups. Reserve flat point dispatch and GPU-generated jobs for later research.

**Review before 8D.3.6.** Retain a chunk size only if dense workloads improve beyond repeat noise, smaller actors avoid a material regression and parity holds. Otherwise keep the unsplit control. Freeze the chosen skinning path across all outline comparisons. Review any production change separately.

##### 8D.3.5B results

**Method · `b659f12` with the standalone changes.** The [CPU job builder](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/chunks.rs) advances both offsets and preserves the remapped pose slot. Each page reuses a buffer sized for the largest job list in its comparison. One dispatch still skins a whole page. The actor rows, 128-thread production shader, posed culling, packed B traversal, two Classic layers and four samples stay fixed.

**Reproduce.** Follow the [8D.3.5 release and supervision instructions](#8d35-results) at 1920 × 1080. Restrict the benchmark processes to performance cores for all arms (Windows class 1 on this Core Ultra 7 265KF). Use the same Vulkan and DX12 pilots, flags, memory guards and timing phases. `K` is unsplit. Digits `1` through `5` mean 128, 512, 1,024, 2,048 and 4,096 points respectively.

| Points | Layout | Pilot order | Timed block |
| --- | --- | --- | --- |
| 1 M | Dense and Many | `K4` | `KK4` |
| 1 M | Dense and Many | `K1523` | `KK1523` |
| 5 M | Dense with cross-page overlap | `K4253` | Verification only |
| 10 M | Dense and Many | `K4253` | `KK4253` |

For the small-actor order check repeat ten Vulkan Many pages with `K54` and `KK54`. After enabling row reuse, repeat both ten-page layouts on both APIs with `K4` and `KK4`.

Set `RWR_TIER_ORDER` to the pilot order for parity. For timing, concatenate the timed block, its reverse and the forward block. The first K in the forward block measures repeat noise. Compare candidates to the other K in that block, reversing roles with the sequence. The [measurements](ref/plan_00025_skinning_chunks.csv) give medians and nearest-rank p95 over 108 frames per arm. Gains are median paired control minus candidate times. Wins and losses count pairs outside the largest absolute K/K difference. CPU job preparation and queue writes are measured in the separate phase replay. The per-frame byte counts cover the active job rows, while both arms share the same buffer capacity.

**Screening.** Every dense wall pair improved beyond repeat noise (30/30 at one million, 24/24 at ten million). At one million, 512-point chunks gave the fastest dense GPU skinning. Drop 128 from the larger comparison because it was slower than 512 for dense skinning and required about four times as many job rows. At ten million the best size depended on the backend and metric.

| Limit | Jobs per dense page | Job upload per dense frame | Vulkan skin / wall | DX12 skin / wall |
| ---: | ---: | ---: | ---: | ---: |
| Unsplit | 5 | 800 B | 5.963 / 14.76 | 5.810 / 16.29 |
| 512 | 1,955 | 312.8 kB | 0.259 / 10.04 | 0.159 / 10.36 |
| 1,024 | 980 | 156.8 kB | 0.241 / 9.28 | 0.192 / 10.34 |
| 2,048 | 490 | 78.4 kB | 0.249 / 9.32 | 0.157 / 10.27 |
| 4,096 | 245 | 39.2 kB | 0.286 / 9.72 | 0.210 / 10.30 |

Medians in ms for 50 actors. The 0.04 ms Vulkan wall difference between 1,024 and 2,048 is well inside the 0.92 ms repeat difference. A 1,024 limit also splits each 2,000-point actor into two jobs. At 2,048 both layouts submit approximately 500 groups per page and the smaller actors can keep one job each.

**Small actors.** The first implementation copied even the rows that needed no split. At 5,000 actors, CPU job preparation and writes rose by about 0.009 ms. In the first Vulkan comparison the 2,048 wall p95 rose from 19.16 to 19.84 ms. Reversing the two larger candidates reduced that gap to 0.17 ms and moved the larger slowdown to 4,096. Both upload identical rows. The fixture has fixed actor sizes, so check once per page per trial and reuse the original remapped rows whenever all actors fit. A mixed page still partitions oversized actors.

**Final comparison · 2,048 with row reuse.** Ten million points at 1080p. Times in ms, unsplit → candidate. The CSV separates the initial sweep (`screen`), the reversed large-candidate check (`order-check`) and this final build (`reuse`).

| Actors | API | Skin median | GPU median | Wall median | Wall p95 | Largest A/A wall difference |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 50 | Vulkan | 5.912 → 0.227 | 13.69 → 7.82 | 15.33 → 9.48 | 16.23 → 10.35 | 0.39 |
| 50 | DX12 | 5.808 → 0.157 | 15.03 → 8.99 | 16.52 → 10.54 | 17.03 → 11.22 | 0.19 |
| 5,000 | Vulkan | 0.231 → 0.230 | 8.62 → 8.68 | 18.83 → 19.19 | 19.80 → 21.09 | 1.43 |
| 5,000 | DX12 | 0.165 → 0.165 | 9.33 → 9.29 | 19.58 → 19.79 | 20.42 → 20.52 | 0.43 |

All six dense paired wall gains exceeded A/A variation. Preparing and uploading the jobs cost an additional 0.009 ms on Vulkan and 0.005 ms on DX12. The 5,000-actor case uploaded the same 80 kB and dispatched the same 500 groups per page in both arms. All six paired wall median differences stayed within repeat variation. Vulkan p95 still rose by 1.29 ms in this run. The A/A threshold applies to medians only. Neither backend meets the 16.67 ms wall p95 stress goal with 5,000 actors.

**Checks.** All 36 supervised children recovered. Peak observed board growth was 605 MiB. All 1,040 candidate page hashes of posed-centre bytes matched the unsplit controls. All 276 pilot and 912 warm-up images matched their existing backend references. Pilot owner, depth, tie, status, coverage and cross-page checks passed. The 231 release tests passed with 147 ignored. Formatting and diff checks passed. Release Clippy retained the 45 existing warnings. Local evidence is under `target/compute-rasterisation/b659f12/`, including the `reuse/` confirmation.

**Approved.** Carry A with a 2,048-point cap and row reuse into both arms of [8D.3.6](#8d36--measure-main-only-rasterisation-and-outlines). Keep K as a reproducible unsplit control. The extra CPU cost was under 0.01 ms in the dense confirmation, so defer B. Recheck small-actor tail latency when comparing complete outline paths. The choice applies to the standalone experiments. No production behaviour changed.

**Future tuning.** Test lower limits on the vanilla roster, where a few thousand points per character can leave a single view with very few workgroups. Consider a configurable cap if the best size varies substantially between devices or workloads. Include single actors and mixed crowds before changing the default.

#### 8D.3.6 — Measure main-only rasterisation and outlines

[Plan 33](archive/plan_00033_screen_space_outlines.md#stage-10-results) kept Classic because capturing, filtering and delivering contours cost more than removing the second hardware instance saved. [Stage 5](#stage-5-results) showed that compute-produced surfaces could feed the same contours. Measure the complete path now that per-character winners already exist. Keep this in the standalone experiment.

| Comparison order | Projected footprints per point | What it establishes |
| --- | ---: | --- |
| Classic | 2 | Existing fill and wider depth-biased outline compete for one winner per actor and sample. Keep the sharp-edge reference and fallback. |
| Main only | 1 | Diagnostic lower bound for this pipeline. No outlines or filter. |
| Standard | 1 | Depth-aware square internal lines and distance-scaled Euclidean silhouettes from the main surface. |
| Enhanced | 1 | Standard plus separately timed effects such as the half-resolution blurred glow or selection halo. |

- [x] **Freeze Classic.** Recheck the approved hashes on the chosen traversal. Hold camera, poses, 8 × 8 tiles, sample locations, actor order and opacity fixed. Record projection, count, scan, scatter, shading, winner storage, composition and peak memory.
- [x] **Remove the second candidate at source.** Project, allocate, bin and shade only the main footprint. Check dispatch sizes, page offsets, list capacity, overflow handling and original IDs. Verify one candidate per point before rejection. Compare with independent main-only winners, including depth, ties, clipped edges and empty lanes. Dropping outline winners after selection can leave holes where another main should win.
- [x] **Measure the available budget.** Compare Classic with bare main only. Report actual bytes, references, median and p95 GPU and wall times. The [8D.1 counts](ref/plan_00025_sample_work.csv) suggest 28.22 million → 13.56 million references at 1080p with 50 actors and ten million points. Check that estimate. Four independent sample winners per covered actor pixel are still required.
- [x] **Restore outlines from main winners.** Reuse [Plan 33’s contour settings](archive/plan_00033_screen_space_outlines.md#distance-scaling-results) for Standard, including 1.25–4 px exterior scaling. Then add Enhanced effects. Charge any surface conversion, neighbourhood padding across tiles and pages, filtering, scratch and delivery. Respect opaque scene depth and keep each contour with its owner through fades, overlap and composition before MSAA resolve. Check outline-only pixels outside the main coverage.
- [x] **Review matched images and motion.** Start with one character near and far, a small group at gameplay distance, crossed limbs, camera motion, mixed occlusion and two overlapping fades. Include changing widths, colours, selection and damage effects. Check internal separation, edge stability and transparent output. Use style-specific references for correctness and side-by-side comparisons for visual preference.
- [x] **Scale separately.** Record actual actor count, visible points, coverage, resolution and MSAA. Use full and partial LAB BENCH grids for repeatability and the 8C tiers for stress. Follow [8F](#8f--verify-and-review) on both backends. Report complete frame costs and the extra cost of each effect alongside the savings from removing the second footprint.

**Baseline measurements · `327b782` plus the standalone trial.** Both APIs matched the four approved Classic phases on the 1080p scale tiers and cross-page overlap. The unfiltered single layer matched an independent CPU comparison of all four sample winners in every actor tile. Both APIs passed the clipped, tie, empty and overflow controls. The one-million-point page dropped from 48 MB of records and 32 MB of list capacity to 24 MB and 16 MB. Winner storage was unchanged. With 50 actors and ten million points, four phases averaged 28,220,004 → 13,559,070 references. The unfiltered median wall interval fell from 9.25 to 5.61 ms on Vulkan and 10.17 to 6.01 ms on DX12.

**Actor-local contours.** Standard reads one MSAA lane at a time in 16 × 16 workgroups with a four-pixel border. It follows Plan 33’s square internal shells, 2.5-unit depth gap and Euclidean exterior shells. The outer width is a quarter of projected point width clamped to 1.25–4 px. Enhanced adds a half-resolution separable five-tap coverage blur. Each filter writes reverse depth and straight linear RGBA8 into the existing eight-byte saved slot. The subsequent per-sample resolve orders these by actor and depth, applies the actor fade and finally averages the four lanes. The filter replaces the page copy. Padded tiles and the extra 20 bytes per actor still count.

#### 8D.3.6 results

[Per-style timings, capacities and phase hashes](ref/plan_00025_contour_trials.csv) cover the RTX 5070 Ti at 1920 × 1080, 4× MSAA, 8 × 8 tiles, posed bounds, packed B and 2,048-point jobs. These are standalone render intervals, including host setup, submission and drain. They exclude viewer presentation and UI. CPU setup includes pose time. The named GPU costs come from separate timestamp replays and their medians need not sum to the endpoint median.

| Scene | API | Classic | Main only | Standard | Enhanced |
| --- | --- | ---: | ---: | ---: | ---: |
| Near | Vulkan | 0.38 / 0.49 | 0.36 / 0.41 | 0.45 / 0.53 | 0.45 / 0.48 |
| Near | DX12 | 0.51 / 0.61 | 0.48 / 0.54 | 0.59 / 0.68 | 0.60 / 0.71 |
| Far | Vulkan | 0.33 / 0.46 | 0.32 / 0.45 | 0.32 / 0.40 | 0.32 / 0.40 |
| Far | DX12 | 0.47 / 0.65 | 0.48 / 0.61 | 0.48 / 0.59 | 0.50 / 0.70 |
| Five cowboys | Vulkan | 0.43 / 0.58 | 0.38 / 0.45 | 0.51 / 0.70 | 0.52 / 0.63 |
| Five cowboys | DX12 | 0.55 / 0.71 | 0.50 / 0.70 | 0.69 / 0.78 | 0.71 / 0.87 |
| Overlapping fades | Vulkan | 0.40 / 0.59 | 0.40 / 0.50 | 0.48 / 0.57 | 0.50 / 0.65 |
| Overlapping fades | DX12 | 0.49 / 0.66 | 0.49 / 0.58 | 0.64 / 0.75 | 0.64 / 0.76 |
| Full grid | Vulkan | 1.77 / 1.90 | 1.44 / 1.67 | 1.79 / 2.01 | 1.87 / 2.12 |
| Full grid | DX12 | 1.75 / 1.96 | 1.48 / 1.74 | 1.96 / 2.12 | 1.97 / 2.13 |
| Partial grid | Vulkan | 2.00 / 2.27 | 1.74 / 1.94 | 2.98 / 3.42 | 3.12 / 3.58 |
| Partial grid | DX12 | 2.28 / 2.48 | 2.01 / 2.25 | 4.03 / 4.33 | 4.24 / 4.60 |
| 10 M · 50 actors | Vulkan | 9.09 / 9.98 | 5.73 / 6.16 | 6.78 / 7.21 | 6.93 / 7.45 |
| 10 M · 50 actors | DX12 | 10.11 / 10.64 | 5.94 / 6.51 | 7.23 / 7.75 | 7.29 / 7.66 |
| 10 M · 5,000 actors | Vulkan | 18.91 / 20.04 | 14.45 / 15.03 | 17.64 / 19.22 | 17.60 / 18.48 |
| 10 M · 5,000 actors | DX12 | 19.33 / 20.08 | 14.34 / 14.90 | 18.58 / 19.32 | 18.99 / 19.80 |

Each entry is **wall median / p95 in ms**. The full and partial rows replay the approved LAB BENCH selection at 0.35 s with 274 actors / 577,013 points and 211 actors / 436,478 points respectively. Pose time there covers copying frozen skin matrices. The cowboy, group and stress tiers animate independently. The four positions in the reviewer are sampled poses, so judge continuity separately from real-time playback.

**Where the cost moved.** At 50 actors, Standard still saves 2.31 ms on Vulkan and 2.88 ms on DX12 after filtering. At 5,000 actors the four-pixel halo grows the saved tiles from 107.14 MB to 181.50 MB and raises the conservative allocation estimate from 366.03 MB to 408.12 MB. Standard delivery takes 2.73 / 3.63 ms on Vulkan / DX12. Neither outlined variant reaches the 16.67 ms p95 stress goal there. The bare diagnostic cannot count as an outlined pass.

The partial grid has fewer points than the full grid but covers 1,246,263 main samples versus 158,260. It reserves 104.22 MB of padded actor tiles against 23.13 MB. Compared with Classic, Standard saves 0.08 / 0.08 ms in binning but adds 1.21 / 1.86 ms to delivery on Vulkan / DX12. The full-grid Vulkan wall difference of 0.014 ms is small. Reserve performance conclusions for larger, repeatable changes.

**Verification.** Each API reproduced its own four Classic baseline hashes for the stress series. Compare hashes within an API. The two backends already differ in their floating-point results. The pilot checks every main winner against the original point ranks and replays composition on the CPU at all four lanes of one pixel per tile. For filtered styles this second check uses the saved filter output, so it tests ordering and fade application independently of the GPU resolve. Dedicated controls check internal and exterior colour and depth across a workgroup boundary, a wall blocking just one lane and glow beyond the ink. A failed first pilot exposed a CPU checker assumption that the current actor was last in an overlap list. Matching by actor ID fixed it and the rerun passed. The failed pilot is excluded.

**Reproduction.** At `327b782` plus the trial, build `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe,bevy/statically-linked-dxc --lib`. Use the supervised release executable with `--ignored --nocapture --test-threads=1` and `verify_actor_tiles` or `profile_tier`. Keep the same performance cores, `RWR_DIR`, 2,048 MiB peak and reserve, zero resize and 300 s deadline. Evidence is local under `target/compute-rasterisation/327b782/`.

- Set `RWR_SCALE=Dense` or `Many` and `RWR_PAGES=1`, `5` or `10`. Also check five Dense pages with `RWR_CROSS_PAGE=1`. For gameplay instead set `RWR_CONTOUR_SCENE=near|far|group|cross|full-main|partial-main`. The grids use `RWR_GRID_FRAMES=target/compute-rasterisation/4323330/workload-run2-1080/frames`.
- Pilot with `RWR_TIER_ORDER=4MSE`, `RWR_TIER_PILOT=1` and `RWR_SAMPLE_WORK=1`. Set `RWR_REVIEW_OUT` to a fresh directory for optional 1920 × 1080 straight sRGB RGBA8 frames. Unset the three pilot options before timing.
- Time `RWR_TIER_ORDER=44MSEESM4444MSE` with `RWR_BIN_DETAIL=1`. Each block has 12 warm-ups, 36 endpoint frames and 36 phase frames. Compare three alternating blocks, each with a repeated Classic control. The CSV gives per-case peak board growth across all styles, estimated allocation by style, mean references and covered samples, pass medians, endpoint distributions, between-block median ranges, maximum paired A/A differences and BLAKE3 of linear output. The coverage count precedes the filter. The delivery column includes filtering and writing saved tiles or the baseline copy.

**Visual review.** Open [the local comparison](../../target/compute-rasterisation/327b782/review/index.html) beside its six folders. Each has four transparent frames per style. Compare the hat brim, cuff and legs near the camera, then the far silhouette against dark and light backgrounds. Standard holds a clearer edge at range. Classic retains a sharp close silhouette. Enhanced is conspicuous on the full grid, so reserve the blue glow for selected actors. The first pair was too far apart to exercise the overlap path. The corrected poses share 38,607–71,522 main samples. The two bodies remain distinguishable as opacity crosses over, with the red width pulse on one and selection on the other. No obvious tile break appeared in the inspected crops. These four phases cannot establish smoothness throughout playback.

**Limits and handover.** The half-resolution blur uses the nearest contributing depth for the halo. Treat mixed-depth glow edges as an approximation. These are isolated tests with no viewer or production changes. Release verification passed 232 tests with 147 ignored, formatting and the two supervised tile controls. Release Clippy completed with 45 existing warnings. Peak measured board growth in the timing series was 595 MiB. Scale, grid and cowboy runs used successive builds as the scene controls were added. The final build repeated the one-million-point Dense hashes for all four styles on both backends.

**Approved.** Use Standard as the primary one-footprint research path. Reserve Enhanced for selective effects and retain Classic as the fallback and sharpness reference. Defer shared Classic binning while investigating contour cost. The production renderer stays unchanged. A possible [stencil-assisted approximation](plan_00018_voxel_rendering.md#other-rendering-experiments) requires separate evidence.

#### 8D.3.7 — Restrict contour dispatch

The [current dispatch](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/contours.rs) uses the page’s maximum width and height for every actor and all four samples. Groups outside an actor’s rectangle return early. Inside that rectangle the [filter](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/contours.wesl) loads a 24 × 24 neighbourhood to produce a 16 × 16 block, including where the actor has no visible surface.

The partial-grid Vulkan Standard pilot logged 8,832 of 50,888 allocated 8 × 8 actor tiles with at least one candidate in phase zero (`tiles` and `lists` in `real-pilot-vulkan-partial-main/stderr.log`). That is 17.4% occupancy **before** testing winners or accounting for neighbouring ink. Four tiles share an output block. Measure the skippable fraction over the full replay.

##### 8D.3.7A — Measure and reject empty blocks

- [x] Count issued groups, out-of-bounds returns, in-bounds groups with no nearby candidates, groups supporting only exterior effects and groups with main winners. Separate each actor and sample. Start with the partial grid and 5,000 actors. Keep the full grid, close cowboy and dense clouds as controls.
- [x] Try a conservative early return using existing tile-list counts. For each aligned 16 × 16 block check its 2 × 2 tiles plus a one-tile ring, clipped to that actor. Skip the filter only if every list is empty. All lanes must agree before any workgroup barrier. Clear skipped output or prevent the resolver from reading it. Charge the clearing or bookkeeping.
- [x] Match each style’s own hashes, including movement, fades, cross-page overlap, a single blocked sample and disappearing contours. Compare complete frame median and p95 on both APIs, including list construction, filtering, delivery and resolve.

**Implementation.** The pilot [classifies each group](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/blocks.rs) from existing header, winner and filtered readbacks. For each actor and MSAA lane, split the groups into five disjoint sets. The reported totals sum all actors and lanes across all pages.

| Category | Meaning |
| --- | --- |
| Outside | The page-wide dispatch exceeds this actor’s rectangle. Both variants already return here. |
| Skip | No candidates in the clipped 4 × 4 ring and interior. Assert no main winner or saved opacity. |
| Empty | Nearby candidates keep the group active, but the final block has no body or effect. |
| Effects only | No main winner in this lane of the block, but ink or glow reached it. |
| Body | At least one main winner, possibly with accompanying ink or glow. |

The [shader](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/contours.wesl) checks up to 16 headers using four threads. A uniform workgroup decision protects the depth barriers. Skipped groups zero their own valid output lanes in place, so a re-used buffer cannot retain the previous frame’s outline. The check, synchronisation and writes are included in delivery time. This bounds the current four-pixel border. Revisit the ring before widening the kernel beyond one tile.

##### 8D.3.7A results

[Workgroup counts and timings](ref/plan_00025_contour_dispatch.csv) · base `3a64a9f` plus the standalone trial. The dense and early-return variants use the same actor rectangles, eight-byte saved samples, list capacity, launch dimensions and 2,048-point skinning cap. The trial reuses existing GPU buffers. It still launches every group but can skip the neighbourhood filter.

**Findings.** The partial grid benefited most. Standard saved 0.679 ms on Vulkan and 0.829 ms on DX12 across the paired frame medians, comfortably above the maximum control differences of 0.018 and 0.048 ms. Both styles won all three pairs on both APIs. Enhanced saved 24.0% and 22.2% respectively. The effect border protected 3,799 Enhanced groups with visible ink or glow and no body.

The close cowboy, five-character group and fading pair gained 7–12% in Standard. The DX12 fading pair’s p95 still rose from 0.736 to 0.790 ms. The full grid gained less and the far cowboy had no clear win. Neither ten-million-point case nor the five-page overlap skipped an in-bounds block. On 5,000 actors the Standard filter cost rose 4.1% on Vulkan and 4.8% on DX12. The frame changes in that case were within A/A variation.

**Work avoided.** Counts below are per frame across all actors, pages and four MSAA lanes, averaged over four phases and rounded. The skip rate excludes groups already returning outside the actor rectangle. Effects-only groups show why the border matters.

| Scene | Issued | Outside | Skipped | Skip rate | Standard effects only | Enhanced effects only |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Partial grid | 243,072 | 188,724 | 33,752 | 62.1% | 1,469 | 3,799 |
| Full grid | 21,920 | 8,932 | 2,412 | 18.6% | 1,122 | 3,159 |
| Near | 3,238 | 0 | 1,846 | 57.0% | 111 | 121 |
| Far | 112 | 0 | 15 | 13.4% | 9 | 24 |
| Group | 5,870 | 1,109 | 2,377 | 49.9% | 142 | 309 |
| Fading pair | 4,058 | 245 | 1,945 | 51.0% | 126 | 148 |
| 50 actors · 10 M | 26,640 | 144 | 0 | 0.0% | 505 | 715 |
| 5,000 actors · 10 M | 120,000 | 12,700 | 0 | 0.0% | 9,793 | 19,083 |
| Overlap · 5 M | 25,900 | 1,520 | 0 | 0.0% | 350 | 350 |

**Standard timings in ms.** The filter column includes delivery and clearing skipped destinations. The frame columns show median / p95 serial wall intervals. The CSV includes Enhanced, GPU endpoints, binning, resolve, host setup, paired changes, A/A noise and win counts. GPU stages use separate timestamp replays.

| Scene | API | Filter dense → early | Frame dense | Frame early | Paired wall change |
| --- | --- | ---: | ---: | ---: | ---: |
| Partial grid | Vulkan | 1.397 → 0.716 | 2.996 / 3.348 | 2.332 / 2.546 | -22.5% |
| Partial grid | DX12 | 2.087 → 1.257 | 3.969 / 4.336 | 3.137 / 3.449 | -20.9% |
| Full grid | Vulkan | 0.321 → 0.287 | 1.877 / 2.071 | 1.787 / 1.960 | -5.1% |
| Full grid | DX12 | 0.440 → 0.402 | 1.924 / 2.121 | 1.890 / 2.036 | -1.6% |
| Near | Vulkan | 0.083 → 0.045 | 0.440 / 0.501 | 0.397 / 0.486 | -10.1% |
| Near | DX12 | 0.109 → 0.061 | 0.579 / 0.721 | 0.526 / 0.598 | -9.0% |
| Far | Vulkan | 0.014 → 0.014 | 0.320 / 0.405 | 0.317 / 0.359 | -0.4% |
| Far | DX12 | 0.014 → 0.015 | 0.545 / 0.713 | 0.540 / 0.705 | -1.4% |
| Group | Vulkan | 0.123 → 0.074 | 0.506 / 0.644 | 0.452 / 0.502 | -11.0% |
| Group | DX12 | 0.164 → 0.103 | 0.677 / 0.802 | 0.593 / 0.690 | -12.0% |
| Fading pair | Vulkan | 0.094 → 0.057 | 0.483 / 0.584 | 0.441 / 0.548 | -9.2% |
| Fading pair | DX12 | 0.124 → 0.078 | 0.605 / 0.736 | 0.559 / 0.790 | -7.7% |
| 50 actors · 10 M | Vulkan | 0.831 → 0.843 | 6.335 / 6.774 | 6.433 / 6.964 | +0.4% |
| 50 actors · 10 M | DX12 | 1.083 → 1.117 | 7.221 / 7.710 | 7.302 / 7.702 | +1.2% |
| 5,000 actors · 10 M | Vulkan | 2.720 → 2.831 | 16.545 / 17.277 | 16.892 / 17.519 | +1.4% |
| 5,000 actors · 10 M | DX12 | 3.620 → 3.793 | 18.342 / 18.994 | 18.457 / 19.068 | +0.7% |
| Overlap · 5 M | Vulkan | 0.716 → 0.726 | 3.857 / 4.208 | 3.907 / 4.176 | +1.0% |
| Overlap · 5 M | DX12 | 0.956 → 0.984 | 4.124 / 4.529 | 4.188 / 4.559 | +1.6% |

**Checks and reproducibility.** Use the [8D.3.6 workload](#8d36-results) and [approved phase hashes](ref/plan_00025_contour_trials.csv). Keep the same 1080p view, four samples, posed selection, packed B, P cores, release flags and serial supervisor limits on Vulkan and DX12. The `profile_tier` pilots use `RWR_TIER_ORDER=SsEe` with `RWR_TIER_PILOT=1` and `RWR_SAMPLE_WORK=1`. Uppercase is dense and lowercase enables the header check. Remove both pilot flags and time `SSsEEeeEEsSSSSsEEe` with `RWR_BIN_DETAIL=1`. Each of three blocks contains two dense controls and one trial per style. Compare the trial median against the mean of both control medians within that block and report the median paired change. A/A is the maximum absolute difference between control medians. Frame p95 pools 216 dense or 108 trial frames per style. Treat the grid replays and standalone serial timings as research evidence, independent of live viewer FPS.

The first ten-page pilot stopped on a host indexing error. The previous review fixture passed page zero’s draw slice to the global paint table. The harness now passes all draws alongside the shared camera and checks that the table covers every job. The supervisor confirmed recovery. All reported runs used the corrected executable. Logs under `target/compute-rasterisation/3a64a9f/run-*` and `test-wall-*`. Binary SHA-256 `1e2368d1f22fc6110b532c374ada3076615d5bacd59191751b053f8e747ed07e`.

**Verification.** All 1,584 comparisons matched the 144 reference entries by API, scene, style and phase. Both APIs agreed on the counts. The supervised `verify_actor_tiles` checks passed across a block boundary, with one blocked MSAA lane and after clearing every list while leaving stale winners and output in place. All 38 verification and comparison processes recovered. Peak observed board growth was 505 MiB. Release library tests passed 233 with 147 ignored. Formatting passed and release Clippy completed with 45 existing warnings.

**Approved before B** — Retain A as the comparison for sparse views and dense filtering for packed scenes. No automatic threshold yet. The partial grid only filters 20,596 of 243,072 issued groups (8.5%) after both early returns. Try B there first, then check the close cowboy and dense controls. Compare against both paths including list construction, indirect dispatch and stale-output handling. The 188,724 outside groups already return cheaply, so removing 77.6% of launches alone does not predict the saving.

##### 8D.3.7B — Compact dispatch if warranted

- [x] Build a compact list of active actor blocks from the same clipped neighbourhood as A. Generate indirect dispatch arguments on the GPU. Preserve all four samples, page offsets and existing winner and output allocation.
- [x] Check the GPU list against the CPU replay, including zero work, odd edges, disappearing contours, opaque walls, cross-page overlap and both styles’ phase hashes.
- [x] Compare dense, A and B on Vulkan and DX12. Include argument reset, list construction, clearing, filtering and resolve. Review the timing and extra scratch storage.

**Implementation.** The [builder](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/contours.wesl) assigns one thread to each 16 × 16 block in the padded launch and checks the same actor-local ring as A. One atomic append stores the page-local actor index and two 16-bit block coordinates. The counter is also the indirect X dimension. Y supplies the four MSAA lanes. No CPU count readback is needed for dispatch.

The [page list](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/contours/active.rs) reserves eight bytes per tile of the largest page plus 12 argument bytes. One-tile actors bound the worst case. Check the sum of each actor’s rounded block count against the device dispatch limit before recording commands. Clear only this page’s saved range, including any blocks that disappeared, and reset the counter. Previous pages must survive for final composition.

Consider winner masks only if many nonempty lists produce no winners. Consider sparse storage separately if padded winner memory remains a concern.

##### 8D.3.7B results

**Follow-up.** [Plan 38, Checkpoint E](archive/plan_00038_subgroup_and_wave_research.md#7c-whole-view-results) approved nearest-first Standard contours for standalone research. With that search, early rejection beat the compact queue on both grids. Keep the queue as a comparison. The results below describe the original search.

[Plan 38, 4A](archive/plan_00038_subgroup_and_wave_research.md#4a-results--outline-queue) reproduced the partial-grid gain with one renderer resident. Reserving slots once per wave changed contour time by less than 2 µs across the five Standard scenes. Keep the individual append as the compact control.

[Full comparison](ref/plan_00025_contour_compact.csv) · base `b710ca4` plus the standalone experiment. Dense launches the padded rectangle per actor and sample. A launches the same rectangle and skips filtering empty neighbourhoods. B builds the list once for four samples and launches only those contour groups that pass A’s test. B still dispatches the smaller list-building kernel over padded rectangles.

**Approved.** Keep A for ordinary sparse scenes and dense filtering for packed scenes. Retain B as a specialised comparison for large, uneven actor rectangles. The partial grid was the only scene where B beat A on delivery time, across both styles and APIs. A large percentage alone is misleading. The five cowboys dropped 59.4% of launches but saved only 3,486 groups against 222,476 in the partial grid. The extra pass and clear cost more than they saved for the cowboys. Avoid an automatic threshold from one winning scene. If revisiting selection, test absolute padded group waste and bytes cleared using existing rectangle sizes before considering GPU feedback.

**Stress controls.** On the 50-actor ten-million-point workload B removed only 0.5% of groups and increased Standard delivery time by 15.7% on Vulkan and 25.9% on DX12. The apparent Vulkan frame improvement was within the 0.885 ms control spread. With 5,000 actors B again increased delivery time. No in-bounds blocks were skippable in either case.

**Work and storage.** Groups per frame summed across all pages and samples, averaged over four phases and rounded. The reduction counts contour workgroups only. B reuses one list across pages. Scratch includes the indirect argument buffer and excludes the unchanged winners and saved output.

| Scene | Dense or A groups | B groups | Removed | Extra bytes |
| --- | ---: | ---: | ---: | ---: |
| Partial grid | 243,072 | 20,596 | 91.5% | 407,116 |
| Full grid | 21,920 | 10,576 | 51.8% | 90,372 |
| Near | 3,238 | 1,392 | 57.0% | 26,844 |
| Far | 112 | 97 | 13.4% | 908 |
| Group | 5,870 | 2,384 | 59.4% | 37,244 |
| Fading pair | 4,058 | 1,868 | 54.0% | 32,540 |
| 50 actors · 10 M | 26,640 | 26,496 | 0.5% | 20,892 |
| 5,000 actors · 10 M | 120,000 | 107,300 | 10.6% | 72,820 |
| Overlap · 5 M | 25,900 | 24,380 | 5.9% | 38,732 |

**Standard timings in ms.** The delivery interval includes filtering and all B overhead, including clearing the saved page and resetting the counter. The frame columns report standalone serial wall median / p95, including host setup, binning, delivery and final resolve. Dense shows the median only. Paired changes use the per-block controls, so they can differ from ratios of pooled medians.

| Scene | API | Delivery A → B | Dense | A | B | B vs A | B wins |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Partial grid | Vulkan | 0.707 → 0.607 | 3.062 | 2.337 / 2.608 | 2.231 / 2.507 | -4.4% | 3/3 |
| Partial grid | DX12 | 1.256 → 1.037 | 4.073 | 3.248 / 3.736 | 3.129 / 3.593 | -3.2% | 3/3 |
| Full grid | Vulkan | 0.287 → 0.295 | 1.843 | 1.822 / 2.091 | 1.842 / 2.062 | -0.7% | 2/3 |
| Full grid | DX12 | 0.401 → 0.430 | 1.944 | 1.895 / 2.189 | 1.945 / 2.188 | +2.3% | 0/3 |
| Near | Vulkan | 0.045 → 0.055 | 0.506 | 0.458 / 0.567 | 0.486 / 0.585 | +9.5% | 0/3 |
| Near | DX12 | 0.062 → 0.087 | 0.621 | 0.572 / 0.747 | 0.601 / 0.745 | +5.2% | 0/3 |
| Far | Vulkan | 0.014 → 0.026 | 0.329 | 0.320 / 0.390 | 0.345 / 0.457 | +5.8% | 0/3 |
| Far | DX12 | 0.015 → 0.040 | 0.489 | 0.483 / 0.591 | 0.514 / 0.679 | +7.7% | 0/3 |
| Group | Vulkan | 0.072 → 0.084 | 0.562 | 0.536 / 0.709 | 0.545 / 0.710 | +2.1% | 0/3 |
| Group | DX12 | 0.103 → 0.129 | 0.706 | 0.634 / 0.848 | 0.671 / 0.859 | +5.3% | 0/3 |
| Fading pair | Vulkan | 0.056 → 0.068 | 0.541 | 0.513 / 0.699 | 0.526 / 0.672 | +0.3% | 1/3 |
| Fading pair | DX12 | 0.078 → 0.105 | 0.630 | 0.576 / 0.668 | 0.628 / 0.779 | +10.0% | 0/3 |
| 50 actors · 10 M | Vulkan | 0.838 → 0.965 | 6.453 | 6.730 / 7.844 | 6.705 / 7.237 | -3.9% | 2/3 |
| 50 actors · 10 M | DX12 | 1.116 → 1.406 | 7.242 | 7.227 / 7.593 | 7.691 / 8.068 | +6.5% | 0/3 |
| 5,000 actors · 10 M | Vulkan | 2.839 → 2.987 | 17.241 | 17.251 / 18.663 | 17.393 / 18.113 | +0.8% | 1/3 |
| 5,000 actors · 10 M | DX12 | 3.800 → 4.165 | 18.613 | 18.908 / 19.628 | 19.262 / 20.017 | +1.3% | 0/3 |
| Overlap · 5 M | Vulkan | 0.725 → 0.800 | 3.804 | 3.798 / 4.440 | 4.058 / 4.747 | +4.7% | 0/3 |
| Overlap · 5 M | DX12 | 0.983 → 1.152 | 4.219 | 4.200 / 4.591 | 4.609 / 5.126 | +9.3% | 0/3 |

**Partial-grid repeat.** The initial Standard frame differences of −0.097 ms and −0.105 ms were smaller than the largest control differences (0.147 ms and 0.192 ms). Repeat with A on either side of B. B won all five repeats per style and API. Standard saved 4.3% on Vulkan and 3.7% on DX12. The latter narrowly exceeded control variation and DX12 p95 rose 0.025 ms. Enhanced saved 3.7% and 8.4% respectively. The result supports a specialised comparison, with no guarantee of improved tail latency.

| Style | API | Delivery change | A median / p95 ms | B median / p95 ms | Paired ms | Max A/A ms | B wins |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Standard | Vulkan | -14.5% | 2.301 / 2.445 | 2.205 / 2.333 | -0.098 | 0.065 | 5/5 |
| Standard | DX12 | -17.8% | 3.183 / 3.675 | 3.078 / 3.700 | -0.118 | 0.113 | 5/5 |
| Enhanced | Vulkan | -12.4% | 2.351 / 2.506 | 2.264 / 2.428 | -0.085 | 0.037 | 5/5 |
| Enhanced | DX12 | -25.4% | 3.325 / 3.813 | 3.063 / 3.629 | -0.281 | 0.103 | 5/5 |

**Verification.** All 2,400 phase comparisons matched the approved hashes for their backend and style. The pilot verified the indirect dimensions and sorted GPU list against the CPU replay on every page before reuse. Counts matched A, including effects-only blocks and overlapping pages. The blocked-lane and stale-output fixtures passed on both APIs, including zero active blocks. All 40 supervised processes recovered. Peak board growth was 838 MiB within the 2,048 MiB budget. Release library tests passed 234 with 147 ignored. Formatting passed and release Clippy completed with 45 existing warnings.

**Reproduction.** Repeat [8D.3.7A](#8d37a-results) on the RTX 5070 Ti using the [8D.3.6 build and supervision settings](#8d36-results). For each backend use `verify_actor_tiles` then `profile_tier`. Set `RWR_TIER_ORDER=SsCEeG` in the pilots with `RWR_TIER_PILOT=1` and `RWR_SAMPLE_WORK=1`. C and G select compact Standard and Enhanced. Time with the pilot flags unset and `RWR_BIN_DETAIL=1`. Use `sSCseEGe`, its reverse and the original concatenated. Within each block compare B’s median to the mean of both A medians. The maximum absolute difference of paired A controls estimates noise. Each style has 216 A frames and 108 each for dense and B, with separate GPU pass replays. For the repeat use `sCseGe` five times consecutively on the same partial-grid inputs. Keep the repeat separate from the main comparison.

Evidence under `target/compute-rasterisation/b710ca4/` (`test-wall-*`, `run-*`, `repeat-*`). Binary SHA-256 `76440c38d29092ec7658d0590ad8dbc1551218eceae8958f1d47fa67670cf7a6`. These are offscreen trials. No changes to viewer or production rendering.

##### Binning experiments

Start from the checked [flat lists](#4d2-results). Change one decision per comparison. Keep two-level binning as a close-up control.

- [ ] **Deferred · Share Classic references if the fallback needs further work.** One list entry can still represent two coverage tests. Bin each point once per tile touched by either layer. In [8D.1](ref/plan_00025_sample_work.csv), 50 actors at 1080p on Vulkan averaged 13.56 million main and 14.66 million outline references. If the outline contains the main, 28.22 million entries could fall to 14.66 million (48% fewer). Verify containment and handle absent, clipped or non-nested layers. Test both footprints with their original depths, colours and ranks. Charge extra shading work. Measure elapsed time separately from the reference count.
- [x] **Fuse projection and counting.** Count touched tiles while projected bounds are live. Keep a separate scatter after the checked scan. Measure saved reads and dispatches against occupancy, extra registers and contention.
  - [x] Compose the projection and actor tile routines in WESL for both persistent and batched inputs. Keep the split control.
  - [x] Check page resets, projected records, per-tile counts, sample winners and approved image hashes on both APIs.
  - [x] Compare projection plus binning and whole frames in supervised release runs.
  - [x] Recheck the one-million-point fixtures with both projection modes on identical data. Review before changing the baseline.
- [x] [Revisit fusion with point ranges and wave counting](archive/plan_00038_subgroup_and_wave_research.md#4c-results--range-fusion). With direct scatter and wave totals fixed, fused cap 2 beat the fastest split path in all 24 moving-roster GPU pairs. Direct fusion was faster for close-ups. Use fused cap 2 for multi-actor experiments and fused direct for close-ups. Retain the split controls and portable fallback.
- [x] [Test automatic selection between fused counters](archive/plan_00038_subgroup_and_wave_research.md#automatic-selection-with-fusion). Point-only won 64/64 GPU pairs against forced direct on the moving roster, grids and 1-Many, and 32/32 against forced grouping on the close-up. Approved the 32,768 visible-point threshold per page for fused experiments. Keep density-4 optional.
- [x] [Test adaptive grouped scatter with fusion](archive/plan_00038_subgroup_and_wave_research.md#4d-results--fused-scatter). Following the counter beat direct scatter in 69/72 whole-GPU pairs on the moving roster, full grid and 1-Many. The nearby crowd favoured direct scatter. Approved adaptive scatter for the offset experiment.
- [x] **Reduce competing writes.** Adopt [Plan 38, Stage 3B](archive/plan_00038_subgroup_and_wave_research.md#3b--first-writer-and-bounded-multi-round-grouping) for tile counters.
  - [x] [Measure wave agreement](archive/plan_00038_subgroup_and_wave_research.md#3a-results--actual-wave-membership). First-writer grouping could avoid 51.35% of increments on a changing roster and 2.05% close up.
  - [x] [Replay caps 1–4](archive/plan_00038_subgroup_and_wave_research.md#3b1-results--bounded-grouping-replay). Two rounds could avoid 74.96% of changing-roster increments, 36.74% on the partial grid and 3.69% near the cowboy. Measure GPU cost next.
  - [x] [Verify first-writer counting](archive/plan_00038_subgroup_and_wave_research.md#3b2-results--first-writer-counting) in the standalone harness. All 112 page headers and 80 images matched direct counting on Vulkan and DX12.
  - [x] [Verify bounded counting](archive/plan_00038_subgroup_and_wave_research.md#3b3-results--bounded-counting) with caps 2–4 and recheck cap 1. All 448 page comparisons and 320 images matched. Direct scatter remains in place.
  - [x] [Compare count kernels](archive/plan_00038_subgroup_and_wave_research.md#3b4-results--count-timings) against direct writes on Vulkan and DX12. Two rounds helped the changing roster and full grid but cost more close up.
  - [x] Review whole-frame results before trying grouped scatter. Approved cap 2 with the portable fallback retained.
  - [x] [Compare two-round scatter](archive/plan_00038_subgroup_and_wave_research.md#3b5-results--two-round-scatter) with direct scatter holding cap 2 counting fixed. Whole GPU time improved by 1.1–1.8% on the changing roster and full grid but rose 3.6–6.8% close up. Approved cap 2 for both passes in multi-actor research.
  - [x] [Investigate an inexpensive selector](archive/plan_00038_subgroup_and_wave_research.md#3b6--choose-direct-or-grouped-writes-automatically) per view and page. Test projected width first, then points per allocated tile. The [forced comparisons](archive/plan_00038_subgroup_and_wave_research.md#3b6a-results--visible-point-count) favour using visible point count directly.
  - [x] [Test the 32,768-point selector](archive/plan_00038_subgroup_and_wave_research.md#3b6c-results--combined-selector) across camera changes and adjacent pages. Retain forced controls. [Review the four-point density check](archive/plan_00038_subgroup_and_wave_research.md#3b6d--secondary-tile-density-check) for nearby crowds. Preserve the point-only control.
- [ ] **If contention persists**, test portable workgroup histograms independently. Combine them with wave grouping only if both help. Measure spatial agreement before considering point reordering.
- [x] [Compare on-demand offsets and leader broadcasts](archive/plan_00038_subgroup_and_wave_research.md#4e-results--block-relative-offsets) with the 4D adaptive scatter policy. A won 178/216 whole-GPU pairs against the separate pass. Approved A for packed research. The [Stage 5 comparison](archive/plan_00038_subgroup_and_wave_research.md#stage-5-results--complete-strategies) reproduced a 4.62 µs DX12 partial-grid cost against absolute headers. The combined strategy saved 50.82 µs against portable on that scene. Checkpoint C approved A for standalone research only.
- [ ] **Improve scans if material.** The [256-lane scan](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact.wesl) uses eight rounds with two barriers each. [Plan 38, Stage 4B](archive/plan_00038_subgroup_and_wave_research.md#4b-results--checked-prefix-scan) retained the portable local prefix and adopted wave block totals for research with serial totals as fallback. Consider a work-efficient Blelloch scan or hierarchical block sums if timings justify them. Reserve single-pass decoupled look-back for a separate investigation of forward progress and portability.
  - [x] [Compare wave prefixes and block totals independently](archive/plan_00038_subgroup_and_wave_research.md#4b-results--checked-prefix-scan). Wave totals won 75 of 80 whole GPU pairs. Replacing the local scan gave no consistent benefit.
  - [x] Test the portable local scan and wave block totals with cap 2 writes. On the partial grid wave totals saved 29 µs on Vulkan and 45 µs on DX12 with grouping held fixed. Keep serial totals as the fallback.
- [ ] **Alternative list builders if still limited.** Compare fixed-capacity tiles with overflow handling, dynamically allocated chunks, radix sorting tile/reference pairs or persistent workgroups claiming regions. Account for temporary storage, contention, fragmentation and worst-case load. Require bounded allocation and complete fallback on overflow.

###### Projection and tile counting results

[Paired measurements](ref/plan_00025_projection_count.csv) · base `84ca14d` plus this standalone experiment. **Decision.** Keep split projection and counting as the research baseline. Retain the fused variant for comparisons. On both grids fusion lost all three frame pairs on both APIs, beyond repeat noise. The largest Vulkan gain on an individual cowboy was under 0.008 ms in the combined GPU interval.

**WESL composition.** [Project and count](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/project_count.wesl) calls the existing [candidate projector](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/candidate.wesl) and the [shared actor tile visitor](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas.wesl). `COUNT_ONLY` removes scatter bindings. `DRAW_TABLE` selects batched inputs. The original page slot travels in the spare phase word, independently of visible row order. Install each directory and reset the padded cursors and status before the fused pass. Keep the checked scan and separate scatter.

This removes one count dispatch per page and one logical bounds read per rank. Ten million single-layer points have 160 MB of bounds in 240 MB of candidate records. The allocation and writes remain necessary for scatter and shading. Cache traffic, hardware occupancy, register pressure and atomic stalls were not measured. The extra counter writes inside projection may affect scheduling.

**Standard at 1920 × 1080 with 4× MSAA.** Compare projection plus binning per frame. Fusion moves directory and reset work into projection and the detailed count interval includes projection, so summing both clocks would double count. Serial wall columns report median / p95 including host setup and drain. Negative paired changes favour fusion. The CSV includes all 11 scenes per backend.

| Scene | API | Projection + bins ms | Paired GPU interval | Split frame ms | Fused frame ms | Paired frame |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Partial grid | Vulkan | 0.550 → 0.710 | +29.1% | 2.202 / 2.913 | 2.454 / 3.058 | +9.5% |
| Partial grid | DX12 | 0.526 → 0.640 | +21.6% | 3.169 / 3.914 | 3.353 / 4.072 | +4.9% |
| Full grid | Vulkan | 0.672 → 0.872 | +29.7% | 1.687 / 1.988 | 1.983 / 2.398 | +16.9% |
| Full grid | DX12 | 0.633 → 0.758 | +19.8% | 1.902 / 2.424 | 2.096 / 2.524 | +9.7% |
| 50 actors · 10 M | Vulkan | 2.692 → 3.018 | +12.0% | 6.740 / 7.646 | 6.784 / 7.567 | +1.0% |
| 50 actors · 10 M | DX12 | 2.450 → 2.785 | +13.8% | 7.263 / 7.891 | 7.616 / 8.388 | +4.8% |
| 5,000 actors · 10 M | Vulkan | 1.753 → 1.763 | +0.1% | 16.815 / 17.802 | 17.391 / 18.248 | +3.8% |
| 5,000 actors · 10 M | DX12 | 1.634 → 1.573 | -3.8% | 18.845 / 19.821 | 18.789 / 19.656 | -0.5% |

**Matched control.** Hold the one-million-point input fixed while changing projection from individual uniform dispatches to one table dispatch per page. Each row compares split against fused within its own mode.

| Scene | API | Mode | Projection + bins ms | Paired change | Max A/A ms | Frame change ms | Frame A/A ms |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| 5 actors · 1 M | Vulkan | persistent | 0.246 → 0.276 | +12.7% | 0.0011 | +0.060 | 0.018 |
| 5 actors · 1 M | Vulkan | batched | 0.239 → 0.248 | +3.7% | 0.0010 | +0.011 | 0.011 |
| 5 actors · 1 M | DX12 | persistent | 0.232 → 0.263 | +13.2% | 0.0009 | +0.030 | 0.026 |
| 5 actors · 1 M | DX12 | batched | 0.230 → 0.223 | -2.9% | 0.0005 | -0.014 | 0.008 |
| 500 actors · 1 M | Vulkan | persistent | 1.172 → 1.659 | +41.2% | 0.3296 | +0.380 | 0.697 |
| 500 actors · 1 M | Vulkan | batched | 0.210 → 0.215 | +2.1% | 0.0005 | -0.010 | 0.019 |
| 500 actors · 1 M | DX12 | persistent | 1.048 → 1.479 | +41.2% | 0.0014 | +0.544 | 0.112 |
| 500 actors · 1 M | DX12 | batched | 0.204 → 0.198 | -3.2% | 0.0002 | +0.018 | 0.048 |

**What changed with batching.** With 500 equal-size actors, fusion cost 41.2% more projection plus binning time on both APIs with persistent uniforms. Batched fusion cost 2.1% more on Vulkan and saved 3.2% on DX12. Both batched frame changes were inside control variation. In the split control, batching alone took this interval from 1.172 to 0.210 ms on Vulkan and 1.048 to 0.204 ms on DX12. The mode changes both bindings and dispatch count. It does not isolate the hardware cause.

**Follow-up.** The original table required identical point counts. The [mixed-size trial](#mixed-size-projection-results) tested range-based dispatch on actual grids while preserving actor IDs, rank offsets and the checked binning path. Separately, the full and partial grid pilots found 97.0% and 91.9% of references repeated a destination within their source group. This supports testing local reservations but does not establish atomic stalls.

**Checks.** All 1,560 image checks matched the [approved backend and style hashes](ref/plan_00025_contour_trials.csv). Across 1,184 pilot page evaluations the projected records and header hashes agreed between variants. Scatter cursors matched every header count, including padded tiles. The existing CPU replay checked winners, coverage and composition. All 62 supervised processes recovered. Peak observed board growth was 665 MiB against the 2,048 MiB allowance and equal reserve. Release library tests passed 235 with 147 ignored. Formatting passed. Release Clippy completed with the same 45 warnings.

**Reproduce.** Follow the [8D.3.6 release and supervision settings](#8d36-results). Use 2,048-point skinning jobs and packed B. Main series uses the six review scenes, one and ten Dense and Many pages, and the five-page Dense overlap. Set `RWR_TIER_PROJECTION=control` on the full and partial grids to reproduce the pre-batching baseline. For the matched series set `RWR_TIER_PROJECTION=persistent` or `batched` on one Dense or Many page. Keep other inputs fixed.

- Pilot `profile_tier` with `RWR_TIER_PILOT=1`, `RWR_SAMPLE_WORK=1` and `RWR_TIER_ORDER=SFeH` for synthetic scenes or `sfeH` for gameplay. S/F use dense Standard, s/f use Standard with early returns, e/H use Enhanced with early returns. Each pair is split then fused.
- Remove the pilot flags and set `RWR_BIN_DETAIL=1`. Time `SSFFSSSSF` or `ssffssssf`. In each of three blocks compare the fused median against the mean of two split medians. Report the median paired change and largest absolute split repeat difference. Each trial uses 12 warm-ups, 36 endpoint frames and 36 separate timestamp replays. Keep raw logs under `target/compute-rasterisation/84ca14d/`. The CSV records each executable hash.

##### Mixed-size batch projection

Prioritise gameplay with differently sized models, independent poses and changing visibility. Keep projection and counting separate. Use equal-sized synthetic workloads as controls.

Compare the existing persistent per-actor bindings with two standalone WESL variants. Both batch visible draws per page, update each packed row with the source, posed centre and original rank offsets, and retain the same per-point projection and separate tile counter.

- **Padded rectangle** launches one Z slice per visible actor, sized for the widest visible row. Surplus lanes return early.
- **Point ranges** assign each 128-lane workgroup a packed row and local point start. Reuse this 8-byte mapping while the ordered list of rounded widths is unchanged. Refresh draw data independently, even when the actor identities change. Bound workgroups by device limits and both tables together by the existing 512 KiB page allowance.

- [x] Batch mixed actors while preserving source, centre and rank offsets. Bound workgroup and buffer sizes.
- [x] Verify changing selections and partial groups with unequal lengths, then match per-backend records, tile lists, winners and approved image hashes.
- [x] Measure the full and partial grid first, including CPU setup, projection, binning and complete frames. Check small scenes and homogeneous controls before review.

##### Mixed-size projection results

**Accepted** — Use point ranges by default for gameplay, including the full grid, partial grid and changing roster. Keep one projection dispatch per visible page and count tiles separately. Retain padded dispatch for homogeneous batches. The large win comes from batching. Ranges consistently spent less GPU time projecting mixed actors, but neither layout consistently won whole frames against the other. If simplicity takes priority, padding alone captured most of the gain on these models. This is a standalone experiment. Viewer and export paths are unchanged.

Based on `1fe3aa6`, RTX 5070 Ti, Vulkan and DX12 static DXC, 1,920 × 1,080 at 4× MSAA. [Timing and verification CSV](ref/plan_00025_mixed_projection.csv) includes phase medians, p95, paired changes, maximum A/A spread, group counts and binary hashes. Values below are pooled medians in ms, ordered **individual → padded → ranges**. Percentages use the median paired change against the mean of the two control medians in each block.

| Workload | API | GPU projection | Complete frame | Ranges vs individual |
| --- | --- | --- | --- | ---: |
| Full | Vulkan | 0.547 → 0.039 → 0.026 | 1.672 → 0.959 → 0.975 | −43.4% |
| Full | DX12 | 0.521 → 0.040 → 0.026 | 1.885 → 1.215 → 1.195 | −36.7% |
| Partial | Vulkan | 0.422 → 0.030 → 0.022 | 2.224 → 1.643 → 1.653 | −24.8% |
| Partial | DX12 | 0.399 → 0.033 → 0.021 | 3.159 → 2.628 → 2.610 | −17.9% |
| Changing roster | Vulkan | 0.617 → 0.044 → 0.036 | 1.707 → 0.932 → 0.937 | −45.1% |
| Changing roster | DX12 | 0.583 → 0.060 → 0.045 | 1.937 → 1.224 → 1.217 | −37.2% |

- **Actual sizes.** The saved full grid has 274 actors, 182 different lengths and 577,013 points. The partial grid has 211 actors, 148 lengths and 436,478 points. Both span 367–5,984 points. Full-grid ranges launch 4,647 groups instead of 12,878 with padding and store 36.3 KiB of jobs. Partial uses 3,511 instead of 9,917. Each layout beat persistent bindings in all three blocks on both APIs. CPU time through command encoding fell by 0.14–0.19 ms. Binning changed by less than 0.002 ms.
- **Changing roster.** The new `mixed-motion` fixture samples running on each model's own rig, with 17 start offsets and four phases 50 ms apart. A rotating eligibility mask swaps 31 of 274 actors per phase, leaving 243 visible and 508,392–515,140 projected points. All models still skin. The control uses one exact-size dispatch per eligible table row because persistent slots assume all actors are visible. All variants clear hidden ranks. Compared with padding, rebuilding 4,095–4,146 jobs cost an extra 4.2 µs Vulkan and 6.8 µs DX12 in CPU projection setup. GPU projection saved 8.1 and 14.7 µs respectively. This isolates rendering with pre-sampled poses. It does not measure live animation sampling, streaming or arbitrary movement.
- **Controls.** A single actor, overlapping pair, five actors, one million points split across five or 500 actors, and five overlapping pages showed no consistent large whole-frame benefit. The 500 equal-size actor control already batches. Ranges took 5–7 µs more GPU projection time there with no reduction in group count. Keep the rectangular path for homogeneous batches. No threshold for switching between slightly different widths was established.

**Verification.** All 1,224 existing image checks matched [approved hashes](ref/plan_00025_contour_trials.csv). Another 136 matched the new same-backend individual control across four distinct phases. All 560 pilot page evaluations agreed on posed centres, projected records and header hashes. Checked scatter counts, sample winners, coverage and composition with the existing replay. `verify_projection_table` compared both layers byte for byte with 127, 128, 129 and 257 points, including empty selections, swapped identities with unchanged rounded widths and non-contiguous ranks. All 42 supervised processes recovered, with peak observed growth 481 MiB. After extracting the pilot reporting helper, four confirmation runs repeated the mask checks and all 40 moving-roster hashes on both APIs. All recovered, with peak growth 489 MiB. Release library tests passed 236 with 147 ignored. Formatting passed and release Clippy completed with 45 existing warnings.

**Reproduce.** Use the [8D.3.6 release and supervision settings](#8d36-results), P cores, 2,048-point skinning jobs and packed B. Run `profile_tier` with `RWR_CONTOUR_SCENE` set to `full-main`, `partial-main`, `mixed-motion`, `near`, `far`, `group` or `cross`. To reproduce the original comparisons, set `RWR_TIER_PROJECTION=control` for the three grids. Leave it unset for other scenes. For scale controls use one Dense or Many page, then five Dense pages with cross-page overlap. Preserve the original draw CSVs.

**Gameplay selection.** With `RWR_TIER_PROJECTION` unset or set to `ranges`, ordinary split grid trials use ranges. Set `batched` for padding or `control` for the original per-actor path. Explicit trial letters override this default (`t/T` padded, `r/R/u` ranges). Fused trials keep their original bindings. The `projection_layout` log identifies each selected batch variant. Synthetic scale and single-model fixtures retain their previous defaults.

**Default verification.** All 237 release library tests passed, with 147 ignored. Formatting passed and release Clippy reported the same 45 warnings. Eight supervised Vulkan and DX12 pilots checked the three grid defaults plus the changing-roster control. The layout logs confirmed ranges by default and preserved explicit padding. All 160 image hashes matched the saved references. Posed centres and projected records agreed across the five variants in each run. Peak growth was 480 MiB and all processes recovered.

- Pilot with `RWR_TIER_PILOT=1`, `RWR_SAMPLE_WORK=1` and `RWR_TIER_ORDER=streu`. The first three use Standard with early rejection, followed by Enhanced control and ranges. Use `STReu` for dense Standard on scale controls.
- Time separately with both pilot flags unset, `RWR_BIN_DETAIL=1` and `RWR_TIER_ORDER=sstrrtsssstr` or its uppercase equivalent. Three blocks alternate forward, reverse and forward with two controls per block. Each trial measures 36 serial frames and a separate 36-frame breakdown. Raw logs are local under `target/compute-rasterisation/1fe3aa6/`.

#### 8D.4 — E · Reduce tile size

**Question.** Does finer spatial grouping save enough shading work to cover more binning and scheduling? [8D.1](#8d1-results) counted 7.038 billion footprint misses at ten million points with the original sample traversal. [Packed B](#8d3-results) already clips each candidate to touched pixels. Measure the remaining cost with that shader. Changing the tile grid alone leaves the same samples competing for the same winners.

**Control.** Use the baseline from `866a508` with 8 × 8 actor tiles, 64 lanes, 4× MSAA and 256 packed winners per tile. Keep [Plan 38’s binning choices](archive/plan_00038_subgroup_and_wave_research.md#checkpoint-c-recommendation) and [nearest-first Standard contours](archive/plan_00038_subgroup_and_wave_research.md#7c-whole-view-results) fixed. Retain split and absolute-header controls. Keep contour dispatch dimensions independent of raster tile size. Follow the [8D comparison rules](#8d--investigate-measured-bottlenecks) throughout.

##### 8D.4a — Measure tile costs

- [x] Replay projected half-open bounds outside timing. Validate the 8 × 8 replay against actual per-actor headers and memberships. Estimate 4 × 4 references, duplicated boundary entries, empty tiles, list length median/p95/max and padded workgroups. Separate viewport coverage from the sum of all actor regions.
- [x] Report projected widths, touched pixels and covered samples, candidate rounds per workgroup and idle lanes in the last round. Include a moving mixed roster, full and partial grids, a close-up, nearby crowd and the Dense and Many layouts. Start at 1080p and check resolution sensitivity at 4K.
- [x] Budget headers, cursors, scan blocks, list capacity, output padding and peak scratch before allocating. A full aligned region has four times as many 4 × 4 headers. At eight bytes per sample, winner scratch falls from 2 KiB to 512 B per tile. Total winner bytes for the same covered pixels stay constant. Check overflow and page boundaries.
- [x] Capture current phase timings separately. Record which scenes might benefit and which risk regressions before changing the shader.

###### 8D.4a results

**Method · `eb56b97` plus test diagnostics.** The [pilot](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy.rs) uses the retained Standard path with 8 × 8 raster tiles. After the [existing oracle](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/work.rs) checks the GPU headers, cursors and sorted per-actor membership, the [CPU replay](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/work/tiles.rs) splits each allocated tile into four. Keep the original actor rectangles and contour alignment. This estimates global subdivision with the same padding. No 4 × 4 shader was timed.

- Count a reference for each tile touched by a nonempty half-open projected box. Widths include viewport clipping. Count pixel visits with multiplicity and test the four fixed sample positions independently. The same candidate covers the same samples at either tile size.
- A round holds up to 64 candidate IDs in one nonempty tile. Sum `ceil(count / 64)` across tiles. Idle percentage uses the last round of each nonempty list only. This models candidate distribution, without predicting the time each lane spends on pixel coverage.
- Separate empty lists inside each actor rectangle from padded workgroups outside it. The dispatch spans the largest width × largest height × actor count. Each allocated tile has a 4-byte cursor and an 8-byte header. One 4-byte sum covers up to 256 tiles.
- For the 4 × 4 capacity bound, each existing reference reservation can touch at most four children. Multiply ID capacity by four, recompute scan blocks, retain the existing status word, records, view buffers, contour directory and both winner allocations. Each 2 KiB winner tile becomes four 512 B tiles. Recheck binding and dispatch limits with the actual implementation in 8D.4b.

**Results.** The [phase records](ref/plan_00025_tile_phases.csv) include 112 audited frames and the [cost summary](ref/plan_00025_tile_costs.csv) includes 28 timing runs. Both APIs agreed on the aggregate work counts. The tables average four phases per view. A static grid repeats the same pose. List p95 includes empty tiles inside actor rectangles. Percentages compare sums over the four phases.

| Scene | 1080p list p95, 8 → 4 | Extra refs | Extra rounds | 4K list p95, 8 → 4 | Extra refs | Extra rounds |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Moving roster | 379 → 90 | 19% | 34% | 166 → 53 | 38% | 73% |
| Full grid | 443 → 108 | 20% | 35% | 184 → 61 | 38% | 75% |
| Partial grid | 94 → 37 | 56% | 116% | 44 → 22 | 96% | 187% |
| Close-up | 27.5 → 19.25 | 174% | 273% | 19.25 → 15.5 | 221% | 286% |
| Nearby crowd | 32 → 20 | 151% | 266% | 21 → 16 | 201% | 282% |
| 1 M Dense | 250 → 106 | 74% | 105% | 107 → 68 | 120% | 150% |
| 1 M Many | 237 → 105 | 73% | 104% | 111 → 68 | 120% | 161% |

**Where the extra work comes from.** At 1080p the moving roster has a mean p95 projected width of 0.99 px. Its long lists split relatively cleanly. At 4K the close-up reaches 32.72 px. Most children still encounter the same large billboards, and 85% of the final candidate round's lanes are idle at 4 × 4. Across all 112 phases, 137,098,176 verified parent references became 263,170,290 child references in the replay. The independent coverage count agreed with the existing sample replay on all 5,826,931,124 covered sample visits.

**Dispatch padding.** The 4K partial grid has 129,600 viewport tiles at 8 × 8. The 211 actor rectangles total 175,563 tiles, including 147,618 empty lists. The rectangular dispatch also launches 658,520 out-of-rectangle groups (79% of 834,083). Subdivision alone raises that padding to 2,634,080 groups. These groups exit without visiting candidates. Their share of elapsed time is unknown. If scheduling dominates, compare a flat dispatch over allocated actor tiles separately from changing tile size. Charge the lookup from dispatch index to actor and tile.

**Capacity.** The largest estimated total was the 4K partial grid, 1,034.7 → 1,060.7 MiB including two unchanged 342.9 MiB sample buffers. The largest bin scratch excluding projected records was 4K Many, 16.21 → 64.83 MiB. All 14 preflights fit the 2,048 MiB ceiling under the conservative reservation. Actual 8 × 8 board growth peaked at 1,490 MiB above idle. The 4 × 4 estimate excludes any new remapping or queue storage.

**Measured 8 × 8 baseline.** Median shading time in ms, Vulkan / DX12. The summary records all six GPU phases plus separate GPU and serial timings. Diagnostic phases come from a separate replay and need not sum to the measured frame time.

| Scene | 1080p shade | 4K shade | 4K whole GPU |
| --- | ---: | ---: | ---: |
| Moving roster | 0.124 / 0.165 | 0.227 / 0.294 | 0.799 / 1.077 |
| Full grid | 0.123 / 0.165 | 0.225 / 0.307 | 0.802 / 1.095 |
| Partial grid | 0.317 / 0.543 | 1.067 / 1.918 | 3.221 / 6.110 |
| Close-up | 0.093 / 0.135 | 0.215 / 0.283 | 0.532 / 0.660 |
| Nearby crowd | 0.379 / 0.502 | 1.482 / 1.877 | 3.344 / 3.844 |
| 1 M Dense | 0.531 / 0.618 | 2.501 / 2.787 | 6.422 / 6.729 |
| 1 M Many | 0.548 / 0.646 | 2.385 / 2.637 | 3.823 / 4.190 |

**Recommendation for 8D.4b.** Start with the 1080p moving roster and full grid, where the shorter lists could reduce the cost of the busiest tiles. Use the partial grid and close-up as regression controls. Hold 64 lanes fixed. Every scene needed more candidate rounds in the replay, so require a measured whole-frame gain before expanding the global trial. Keep local subdivision for 8D.4c, especially with later depth rejection. Repeat timing controls in the same session. Median absolute GPU A/A differences reached 0.653 ms on Vulkan 4K Dense and 0.268 ms on DX12.

**Reproduction and checks.** RTX 5070 Ti, driver 617.42, Vulkan and static DXC DX12, 4× MSAA. Release test executable SHA-256 prefix `c707f9ee`. Logs under `target/compute-rasterisation/eb56b97/tile-costs/`.

1. Use the [7C build and scene setup](archive/plan_00038_subgroup_and_wave_research.md#7c-qualification), including `RWR_SAMPLE_WORK=1`, `RWR_BIN_DETAIL=1` and `RWR_CONTOUR_COMPARE=search`. Set `RWR_TILE_COSTS=1`. Include `mixed-motion` and `crowd` at its default distance of 180 with `RWR_TIER_ORDER=r`. Keep the original grid frames. Run `preflight_contour_search` at both sizes before GPU allocation.
2. Run `profile_tile_costs --ignored --nocapture --test-threads=1` through the [supervisor](archive/plan_00036_gpu_benchmark_harness.md#review-log) with peak 2,048 MiB at 1080p or 4,096 MiB at 4K, resize 0, reserve 2,048 MiB and deadline 300 s. The pilot emits `tile_footprints` (widths in 1/256 px) and `tile_lists` for each size. Six identical trials follow, each with 12 warm-ups, 36 serial frames and 36 timestamp replays. Take the median of trial medians and of trial p95s. A/A is the median absolute change between consecutive paired medians.
3. Matched 96 winner and colour pairs to the [7C](ref/plan_00038_contour_qualification.csv) and [Stage 5](ref/plan_00038_strategy_review.csv) manifests on their respective APIs. For the 16 new 4K crowd and moving-roster phases, omit `RWR_TILE_COSTS` and cross-check with `profile_contour_compare`, `RWR_FUSION_PILOT=1` and `RWR_STRATEGY_DISABLE=all`. Both portable searches matched. All 672 checked warm-up image hashes matched their pilots. All 32 supervised processes completed both boundaries and recovered.
4. `cargo fmt --all --check` passed. The locked release plugin suite passed 259 tests with 165 ignored. Release Clippy reported the existing 45 warnings and none in the changed files. No production code or shaders changed.

##### 8D.4b — Global 4 × 4 tiles

- [x] Change counting, scan, scatter, shading and output addressing together. Keep 64 lanes for the first comparison, with independent strides for candidate visits and sample publication. Then vary workgroup size separately. A 16-thread group would leave half a 32-lane wave idle on the test GPU.
- [x] Compare with 8 × 8 including duplicated references, scan and dispatch overhead, barriers and end-to-end cost. Check partial edge tiles, empty and rejected pages, equal depths and exact sample ownership before timing.

###### 8D.4b results

**Recommendation · Keep global 8 × 8 and try local subdivision next.** The close-up was the only consistent GPU win for global 4 × 4. The moving roster and full grid gained shading time but lost it elsewhere. The partial grid regressed on both APIs. Stop the global trial at 1080p.

Paired change in microseconds at 1920 × 1080, Standard, 4× MSAA. Each cell gives Vulkan / DX12. Negative is faster. The first three timing columns change 8 × 8 to 4 × 4 at 64 lanes. The last changes **only** 4 × 4 from 64 to 32 lanes. These are separate pairs, so do not add their deltas.

| Scene | Extra references | Shading Δ | Whole GPU Δ | Serial frame Δ | 32 lanes · whole GPU Δ |
| --- | ---: | ---: | ---: | ---: | ---: |
| Moving roster | 19% | −26 / −13 | +15 / +3 | +15 / −1 | +59 / +37 |
| Full grid | 20% | −23 / −15 | +22 / 0 | +10 / +9 | +63 / +42 |
| Partial grid | 56% | +197 / +309 | +341 / +344 | +372 / +439 | +80 / −209 |
| Close-up | 174% | −29 / −56 | −20 / −50 | −18 / +6 | −5 / −9 |

- **Global costs.** Four bins per original tile quadruple the shading workgroups and the number of workgroup barriers, with one barrier per group. Scratch falls from 2 KiB to 512 B per group. The original 8 px actor directory, winners and composition stay fixed. Standard checks four child counts for occupancy. The trial measures these costs together. On Vulkan the moving roster and full grid spent 14–16 µs more on contours and storage alone. On DX12 the full-grid result was a tie with six wins in 12 pairs.
- **Partial grid.** The scan grew from 199 to 796 blocks. Count plus scan/scatter added about 22 / 28 µs. Shading accounted for most of the slowdown, with 116% more candidate rounds at 64 lanes despite shorter lists. All 12 GPU pairs lost on each API. The DX12 paired GPU p95 penalty varied from 0.90 to 2.97 ms across repeats. Revisit it in the [DX12 investigation](#dx12-partial-grid-shading). The 32-lane variant recovered some DX12 time but slowed Vulkan and lost every moving-roster and full-grid GPU pair on both APIs.
- **Close-up.** About 16,000 references became 44,000. Smaller quadrants limit the area a lane visits for one large billboard. GPU time improved in all 12 pairs on each API, but serial time on DX12 changed sign between repeats. Keep this as a positive control for 8D.4c.

**Evidence and reproduction · `fe20dc8` plus standalone test changes.** See [per-run summaries](ref/plan_00025_global_tile_summary.csv), [all paired measurements](ref/plan_00025_global_tile_pairs.csv) and [reference counts](ref/plan_00025_tile_costs.csv). Timings use release binary SHA-256 prefix `7463e6bf` on the 8D.4a machine. Local logs are under `target/compute-rasterisation/fe20dc8/global/`.

1. Follow [8D.4a](#8d4a-results) at 1080p without `RWR_TILE_COSTS`. Use `RWR_TIER_ORDER=r`, `RWR_CONTOUR_SCENE=mixed-motion|full-main|partial-main|near` and `RWR_TILE_PAIR=size|lanes` one choice at a time. Run `preflight_tile_pair` before allocating. Both resident layouts matched all eight estimates, from 286 to 754 MiB combined.
2. Supervise `profile_tile_pair --ignored --nocapture --test-threads=1` with the same 1080p guard. First set `RWR_FUSION_PILOT=1`, then unset for timings. Repeat with `RWR_TILE_REVERSE=1` and swap API order. Each timed process runs four A/A pairs then six balanced A/B pairs. Take the median of the 12 paired differences between trial medians across both orders. Each trial has 12 warm-ups, 36 serial frames and 36 timestamp replays. The CSV records p95 separately. Diagnostic stage medians need not sum to the whole GPU time.
3. Check each child list against projected bounds before merging duplicate ranks for the independent 8 px replay. All 384 audited frames matched the [8D.4a manifest](ref/plan_00025_tile_phases.csv) for reference totals, sample winners and images. All 2,560 checked warm-up images matched. All 48 supervised jobs recovered. Peak observed board usage above idle was 1,018 MiB.
4. The final build `c9eb09ef` shares the layout calculation with additional `verify_actor_tiles` controls. Both APIs passed the 319 × 317 edge, empty quadrants, per-sample occlusion, equal-depth rank and rejected-page checks at both lane counts. Repeated preflights and all 16 pilots matched, adding 128 audited frames. No timing rerun after the test refactor. Formatting passed and the locked release plugin suite passed 260 tests with 167 ignored. Release Clippy reported 45 existing warnings, none in changed files. No production rendering changes.

##### 8D.4c — Local 4 × 4 subdivision

- [x] Retain the global 8 × 8 lists. Classify candidates into the four quadrants they touch inside the workgroup. Preserve rank across quadrants and write each sample once.
- [x] Compare against the unsplit control and 8D.4b.
- [x] Charge classification, repeated visits, local storage and synchronisation. Distinguish simultaneous quadrants from sequential scratch reuse. Check whether quadrant depth bounds could pay for this work in [8D.6](#8d6--d--reject-hidden-regions-within-a-character).

###### 8D.4c results

**Recommendation · Keep unsplit 8 × 8 by default. Carry simultaneous quadrants into 8D.4d for large projected footprints.** Sequential reuse lost every GPU pair across the original four scenes. The smaller scratch allocation did not pay for the additional rounds and barriers. Leave that variant as a research control.

Median paired change from unsplit 8 × 8 at 1080p in µs, Vulkan / DX12. Negative is faster. The crowd was a follow-up test of the simultaneous variant only. The last column is the separate [8D.4b comparison](#8d4b-results) against its own 8 × 8 control.

| Scene | Simultaneous GPU Δ | Simultaneous serial Δ | Sequential GPU Δ | Global 4 × 4 GPU Δ |
| --- | ---: | ---: | ---: | ---: |
| Moving roster | +159 / +201 | +175 / +230 | +123 / +155 | +15 / +3 |
| Full grid | +163 / +204 | +183 / +228 | +124 / +155 | +22 / 0 |
| Partial grid | +273 / +194 | +310 / +231 | +303 / +200 | +341 / +344 |
| Close-up | −29 / −62 | −8 / +7 | +9 / +17 | −20 / −50 |
| Nearby crowd | −105 / −184 | −91 / −174 | — | — |

- **Large footprints.** Simultaneous quadrants won 12/12 GPU pairs per API on both the close-up and nearby crowd. The crowd fell from 787 to 682 µs on Vulkan and 1,004 to 821 µs on DX12. Its paired GPU p95 improved by 136 / 195 µs. The single close-up gave no reliable DX12 serial gain. These are standalone renderer results.
- **Small footprints.** The simultaneous variant lost all 12 GPU pairs per API on each remaining scene. It keeps the 8 px scan and scatter, but each parent reference incurs four logical visits. On the moving roster about 2.50 million checks produced 745,000 intersections. Shading alone added 136 / 204 µs. The measurements include clipping, repeated visits and barriers together. They do not measure physical memory transactions.
- **Selector lead.** The [8D.4a medians](ref/plan_00025_tile_costs.csv) put projected widths at 10.95–15.11 px in the two winning scenes and 0.83–2.45 px in the losing scenes. Test an inexpensive per-actor width estimate against list length before choosing a threshold. Include mixed distances, camera motion and the cost of selecting a path. The gap between these fixtures does not establish a crossover.

**Reproduction.** Use the [8D.4b setup and guard](#8d4b-results) with `RWR_TILE_PAIR=local` or `reuse`. Set `RWR_TILE_DEPTH=1` only for the untimed pilots. Repeat `local` with `RWR_CONTOUR_SCENE=crowd` at the default distance. See [paired measurements](ref/plan_00025_local_tile_pairs.csv) and [run summaries](ref/plan_00025_local_tile_summary.csv). Local logs are under `target/compute-rasterisation/795301c/local/`.

- Release build SHA-256 prefix `9559d645`, RTX 5070 Ti, Vulkan and static DXC DX12, Standard, 4× MSAA. All nine paired preflights matched two 8 px allocations, 284–710 MiB combined. All 54 scene processes recovered. Peak observed board use above idle was 748 MiB.
- Both supervised `verify_actor_tiles` controls passed before timings, including partial edges, equal-depth ties, opaque samples, empty quadrants and overflow rejection. All 432 audited frames matched the [8D.4a manifest](ref/plan_00025_tile_phases.csv) for reference totals, winners and images. All 2,880 checked warm-up hashes matched. The depth replay also matched the 4 px reference totals and touched pixel counts.
- The locked release plugin suite passed 262 tests with 167 ignored. After a variable rename in the CPU diagnostic, formatting passed and release Clippy returned to the 45 existing warnings. No production changes.

**Trial layout · `795301c` plus standalone changes.** Both variants run one 64-lane workgroup per 8 px parent and clip each reference against all four quadrants. No intermediate lists or extra global dispatches. Each surviving intersection keeps its original rank and writes only its own samples.

| Packed variant | Lanes per quadrant | Workgroup winners | Barriers per group |
| --- | ---: | ---: | ---: |
| Unsplit 8 × 8 control | 64 per parent | 2 KiB | 1 |
| `local` · Simultaneous | 16 | 2 KiB across four quadrants | 1 |
| `reuse` · Sequential | 64 | 512 B reused four times | 7 including three clears |

**[Depth opportunity](ref/plan_00025_quadrant_depth.csv) for 8D.6.** In the CPU replay, find the minimum winning reverse-Z depth only where all 64 samples have an owner in the same actor. Count the four coverage tests per touched pixel as avoidable only if the candidate is strictly behind that minimum. Using final winners gives an optimistic ceiling for this rule. A running bound may be incomplete or weaker when the candidate arrives.

| Scene | Quadrant checks that overlap | Coverage tests per frame | At most avoidable |
| --- | ---: | ---: | ---: |
| Moving roster | 29.8% | 6.91 million | 10.1% |
| Full grid | 29.9% | 7.80 million | 9.9% |
| Partial grid | 38.9% | 21.16 million | 53.8% |
| Close-up | 68.5% | 1.99 million | 79.8% |
| Nearby crowd | 62.7% | 20.31 million | 76.8% |

Both APIs matched the same four phases for every tested layout. The overlap counts match the [global 4 px reference totals](ref/plan_00025_tile_phases.csv). About seven in ten checks miss for the moving roster and full grid. Prioritise the partial grid, nearby crowd and close-up for depth rejection, with the simpler unsplit control on ordinary scenes. The percentage of tests skipped cannot predict frame time.

##### 8D.4d — Adaptive subdivision

- [x] Implement the projected-width and list-length controls with the same parent lists, winners and dispatch as 8 × 8. Verify mixed distances and crossings against fixed shading.
- [x] Compare fixed and adaptive variants on moving cameras, including selector cost and frame-time tails.
- [x] Keep 8 × 8 if the alternatives do not improve the whole frame beyond noise. Reserve 2 × 2 for evidence of substantial residual waste. Record the chosen layout before testing depth order.

**Controls.** The [four-way comparison](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy.rs) prebuilds four shading kernels and shares one runner. Every group has 64 lanes, 2 KiB of workgroup winners and one barrier. Both selectors keep the current frame independent of earlier choices.

| Path | Where the decision happens | Extra work |
| --- | --- | --- |
| `Eight` | Always unsplit | Reference |
| `Local` | Always four simultaneous quadrants | Each team clips the parent list |
| `ByWidth` | Split actors at ≥8 px projected main voxel width, estimated at the posed bounds centre | CPU projection and 4 bytes uploaded per actor per frame, one additional read-only storage binding. Missing or invalid estimates use 8 × 8. |
| `ByLength` | Split tiles with 1–32 references inclusive | GPU count check after scatter. No readback. |

Both thresholds are hypotheses. One tile width falls in the gap between the 8D.4c workloads. The 32-reference cutoff covers the nearby crowd’s p95 list length. Do not assume these values are optimal.

###### 8D.4d results

**Retain unsplit 8 × 8 for 8D.5. Keep `ByLength` as the adaptive challenger.** It preserved most of the nearby crowd gain with less overhead on ordinary scenes. Neither selector improved the whole frame consistently on the moving roster or grids. Leave 2 × 2 deferred. Compare near-first ordering with the layout held fixed before combining optimisations.

Changes from unsplit 8 × 8, median of 12 within-block differences at 1080p. Each cell shows Vulkan / DX12 in µs. Negative is faster. Use this run’s fixed controls for comparisons because the earlier trials ran in separate processes.

| Scene | Fixed local GPU Δ | Width GPU Δ | Length GPU Δ | Length serial Δ |
| --- | ---: | ---: | ---: | ---: |
| Moving roster | +137 / +203 | +7 / +4 | +2 / −1 | +2 / +35 |
| Full grid | +141 / +205 | +7 / +5 | +3 / 0 | −4 / −6 |
| Partial grid | +187 / +202 | +42 / +37 | +6 / +5 | −25 / +12 |
| Close-up | −32 / −62 | −31 / −60 | −13 / −52 | −32 / −7 |
| Nearby crowd | −140 / −186 | −138 / −175 | −122 / −152 | −139 / −137 |
| Mixed-distance sweep | −86 / −93 | −64 / −79 | −56 / −73 | −31 / −67 |

- **Selection cost.** On the roster and grids, `ByWidth` chose unsplit throughout, yet GPU time rose by 4–42 µs. The diagnostic CPU planning interval including width flags and upload rose by 11–12 µs on Vulkan and 28–34 µs on DX12. `ByLength` used no extra binding or CPU upload. It split lists containing about 1% of references on the roster and full grid, 6.7% on the partial grid and 65% on the crowd. The partial-grid GPU loss exceeded the median absolute A/A difference of 2.5 / 0.9 µs.
- **Nearby crowd.** Fixed local was fastest. The length selector won all 12 whole GPU and all 12 serial pairs per API. Its GPU p95 improved by 158 / 169 µs. Serial p95 changes were smaller than the A/A variation. On the close-up, both adaptive GPU improvements were repeatable but the DX12 serial change was within noise.
- **[Camera sweep](ref/plan_00025_adaptive_sweep.csv).** Six actors per row at three depths, spaced 60 units apart. Camera distance factors of 270, 235, 215 and 255 moved the middle row across the width cutoff in both directions. The width path split 6, 12, 12 and 6 actors. Both selectors improved GPU medians at every phase. Length improved GPU p95 by 74 / 98 µs but serial median gains were within the 42 / 67 µs A/A spread. Fixed local won this sweep overall. The four phases do not establish a universal crossover or rule out stutter over longer moves.

**Reproduction · `795301c` plus 8D.4c and 8D.4d changes.** Release SHA-256 prefix `b7ee70c8`. Same RTX 5070 Ti, Vulkan and static DXC DX12, Standard, 4× MSAA. See [trials](ref/plan_00025_adaptive_trials.csv), [summaries](ref/plan_00025_adaptive_summary.csv) and [selector counts and hashes](ref/plan_00025_adaptive_checks.csv). Logs under `target/compute-rasterisation/795301c/adaptive/`.

1. Follow the [8D.4b setup](#8d4b-results) without `RWR_TILE_PAIR`. Add `crowd` and `sweep`. Run `preflight_adaptive_tiles` and charge both the width buffer and its upload. The six cases required 142–355 MiB each. Use the same 2,048 MiB peak, 2,048 MiB reserve and zero resize guard. Both `verify_actor_tiles` controls and all 24 scene processes recovered. Peak scene usage above idle was 553 MiB.
2. Supervise `profile_adaptive_tiles --ignored --nocapture --test-threads=1` first with `RWR_FUSION_PILOT=1` and `RWR_TILE_LENGTHS=1`, then with both unset. The first four trials check the four paths. Timings use four A/A pairs then 12 balanced blocks of four paths. Each takes each position three times. Record 36 serial frames separately from the 36 diagnostic replays after 12 warm-ups. Compare trial medians and nearest-rank p95s.
3. All 384 audited frames matched reference counts, winners and images. Use the [8D.4a manifest](ref/plan_00025_tile_phases.csv) for five scenes. The new sweep uses the CPU-checked unsplit pilot on each backend, also matched to the earlier `acfbb3db` pilot. All 2,688 checked warm-up images matched. Formatting passed, 262 locked release plugin tests passed with 169 ignored and release Clippy reported 45 existing warnings outside the edited files. No production changes.

#### 8D.5 — C · Visit nearer depths first

- [x] Verify all four paths against the [8D.4d hashes](ref/plan_00025_adaptive_checks.csv) before timing. The 192 pilot frames matched tile reference counts, exact winners and final images across both backends.
- [x] Compare unsorted lists with coarse near-to-far depth buckets on the retained layout. Keep exact depth and original rank within each bucket. Measure construction, scatter locality and changes in winner updates separately.
- [x] Count how often a conservative bound on unseen candidates would allow skipping work. A first hit alone cannot settle a sample. Keep equal depths eligible for the rank tie-break. Compare cheaper per-batch bounds if sorting dominates.

##### 8D.5 results

**Recommendation · Keep unsorted lists.** Carry four depth buckets into [8D.6a](#8d6a--establish-portable-rejection) as a comparison on large footprints. Start with the nearby crowd and close-up, keeping the partial and full grids as controls. Test whether rejection can repay ordering and synchronisation together. Drop the separate unsorted batch pass from the next trial.

Paired median changes for `Near` versus `Original` in µs, Vulkan / DX12. Negative is faster. The last two columns pool the two replay runs and both APIs across four poses. An exit means a nonempty tile could stop before its last bucket. The timed shaders did **no early rejection**.

| Scene | Build buckets Δ | Shading alone Δ | Whole GPU Δ | Serial frame Δ | Lists with exit | Sample tests avoidable |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Moving roster | +48.5 / +64.4 | −1.2 / −1.4 | +46.0 / +61.8 | +41 / +96 | 0.01% | 0.02% |
| Full grid | +50.2 / +66.4 | −2.4 / −1.2 | +47.5 / +64.1 | +79 / +77 | 0% | 0% |
| Partial grid | +40.4 / +83.0 | −2.4 / −4.8 | +37.1 / +77.2 | +63 / +151 | 14.1% | 18.0% |
| Close-up | +6.8 / +10.5 | −10.9 / −8.5 | −6.1 / +0.9 | +7 / +21 | 69.3% | 57.6% |
| Nearby crowd | +23.1 / +53.1 | −14.8 / −10.9 | +6.7 / +38.6 | +17 / +55 | 62.7% | 52.4% |
| Mixed-distance sweep | +19.0 / +42.5 | −9.1 / −27.2 | +15.1 / +37.7 | +43 / +30 | 56.9% | 47.9% |

- **Ordering cost.** The roster and full grid lost all 12 GPU pairs on both APIs. Even copying IDs unchanged cost 15–16 µs there. The close-up won 9/12 Vulkan GPU pairs, with a 1.4 µs A/A difference. The DX12 change was within 1.5 µs A/A. Neither serial median improved. Vulkan crowd and sweep changes fell within 34 and 17 µs A/A variation. The sweep has variable phase timings even on the copy control. Avoid attributing the entire estimated shading difference to ordering.
- **Locality and winners.** Original scatter changed by less than 0.1 µs in every `Near` comparison. Use adjacent IDs from the same actor-local 128-rank group as a locality proxy. This fell from 88% to 78% on the full grid and rose from 67% to 74% on the close-up. The unsorted comparison uses the independent `Bounds` scatter. Replaying each `Near` list against its own original order reduced logical winner improvements by 29–37%. Every covered sample still issues an atomic maximum. List order cannot measure how those atomics interleave on the GPU.
- **Batch alternative.** The unsorted batch pass added 7–32 µs to whole GPU medians. At most 0.09% of sample tests could be skipped across any scene. A list of 64 or fewer references has no second batch. Many useful bucket boundaries occur inside that first workgroup round, so 8D.6a should explicitly measure the cost of splitting it.

**How the comparison works.** All four paths keep the same unsplit 8 × 8 character tiles, the original scatter, packed B and nearest-first Standard contours. One extra ID buffer serves all three experiments. Only the ID list changes for shading. Every candidate retains its exact reverse-Z bits and original rank, including across ties.

- `Original` shades the scattered IDs. `Copy` writes them out in the same order, isolating the extra dispatch and list traffic.
- `Near` finds the maximum and minimum unsigned depth keys in each list, divides that interval into four buckets and scatters ranks from nearest to farthest. Within a bucket the order can vary. The shader still tests every candidate.
- `Bounds` keeps the original order and records one maximum per consecutive batch of `max(64, ceil(count / 4))` entries. The replay validates those values and takes their suffix maximum.
- **Skip test.** In the untimed replay, all 256 samples of the actor tile must have owners. Each winning depth must strictly exceed the upper bound of the next bucket or remaining batches. A hole or possible tie keeps the suffix eligible. Finish the list anyway and assert that every skipped candidate would leave the winners unchanged. Count four sample tests per pixel of the clipped footprint. These are theoretical savings at group boundaries. A real implementation must pay for communicating those boundaries, updating bounds and synchronising lanes.

**Reproduction · `8355087` plus standalone tests.** Release SHA-256 prefix `c50e3be3` on the RTX 5070 Ti, driver 617.42, Vulkan and static DXC DX12, 1920 × 1080 at 4× MSAA. See [timing trials](ref/plan_00025_depth_trials.csv), [paired summaries](ref/plan_00025_depth_summary.csv) and [replay counts](ref/plan_00025_depth_checks.csv). Logs under `target/compute-rasterisation/8355087/depth/`.

1. Use the [8D.4d scenes and setup](#8d4d-results) without `RWR_TILE_LENGTHS`. Run `preflight_contour_search` and add the ID capacity from `scratch` once for the reusable buffer. Check one page and at most 65,535 headers for this one-dimensional dispatch. Total estimates were 143–362 MiB, including 0.47–8.81 MiB extra.
2. Supervise `profile_depth_order --ignored --nocapture --test-threads=1` with the same 2,048 MiB peak and reserve, zero resize and 300 s deadline. Run with `RWR_FUSION_PILOT=1` first, then unset it for four fresh pilot paths, four A/A pairs and 12 balanced blocks. Each trial has 12 warm-ups and 36 serial frames followed by a separate 36-frame timestamp replay. Subtract the extra dispatch interval from the inclusive shade interval per frame to estimate shading alone. Use the median paired change in trial medians. Independent medians need not add up.
3. Across the pilots and timed processes, all 384 audited frames matched the [8D.4d reference](ref/plan_00025_adaptive_checks.csv) for counts, winners and images. All 2,688 checked warm-up images matched. Each GPU list passed the independent membership or copy check. Every batch maximum and proposed suffix exit passed replay. All 24 processes recovered, peaking at 545 MiB over idle.
4. Formatting passed. The locked release plugin suite passed 264 tests with 170 ignored. Release Clippy with `visibility-probe,bevy/statically-linked-dxc` reported 45 existing warnings outside the changed files. Production rendering is unchanged.

#### 8D.6 — D · Reject hidden regions within a character

##### 8D.6a — Establish portable rejection

- [x] Check conservative 4 × 4 bounds on synthetic fixtures. Both APIs preserved the 81-candidate tie and half-pixel hole case, the viewport edge, opaque depth, empty samples and rejected pages.
- [x] Track complete coverage of each 4 × 4 region for one actor. With reverse Z, reject a candidate only when its nearest possible depth is strictly behind the minimum winning depth across every relevant sample. Test holes, partial footprints, ties and independent fading actors across pages. Keep [opaque scene rejection](#7d-results) separate.
- [x] Compare with and without 8D.5 buckets. Charge reductions, synchronisation and updates against avoided sample tests. Try 2 × 2 bounds only if finer rejection could repay the overhead.

###### 8D.6a results

**Recommendation · Retain unsorted packed B without rejection.** Keep this implementation as the portable reduction control for [8D.6b](#8d6b--test-wave-cooperation). Start wave work on the close-up and nearby crowd with a full-grid control. Require an improvement over the original path, including any ordering cost. Defer 2 × 2 bounds. They would quadruple the number of bounds and make the footprint test more expensive when even large reductions in coverage work failed to pay here.

Whole GPU changes in µs, Vulkan / DX12. The first two timing columns use the original unsorted path without rejection as baseline. The final column isolates rejection by pairing with the same near-first ordering. Positive means slower. The test percentages pool the actual GPU counters from both backends and both pilot sets.

| Scene | Tests saved unsorted | Tests saved near-first | Unsorted + rejection Δ | Near-first + rejection Δ | Rejection Δ vs near-first alone |
| --- | ---: | ---: | ---: | ---: | ---: |
| Moving roster | 0% | 0% | +8 / +36 | +55 / +97 | +9 / +35 |
| Full grid | 0% | 0% | +9 / +34 | +56 / +97 | +9 / +33 |
| Partial grid | 0.10% | 0.28% | +41 / +232 | +75 / +306 | +45 / +229 |
| Close-up | 7.74% | 47.05% | +20 / +74 | +8 / +35 | +14 / +33 |
| Nearby crowd | 3.00% | 38.87% | +144 / +244 | +52 / +166 | +69 / +128 |
| Mixed-distance sweep | 2.20% | 27.65% | +123 / +181 | +60 / +156 | +80 / +117 |

- **Work versus time.** On the close-up, 48% of near-first references were rejected. The combined GPU frame still cost 4% / 16% more than the original. Splitting after eight references leaves most lanes idle initially, and every dispatched group pays for two extra barriers and a reduction. The later lanes must still read their candidate to test it. The measurements include these costs together and do not isolate which dominates.
- **Consistency.** Near-first rejection won just 3 of 144 GPU pairs against the original, all on Vulkan. Even the largest Vulkan A/A spreads of 39 µs on the crowd and 37 µs on the sweep were below the paired penalties. Serial medians rose on both APIs in every scene, with some changes inside A/A noise. On the partial grid DX12 paid another 229 µs over near-first alone. Keep this separate from the [offset investigation](#dx12-partial-grid-shading).
- **Where the estimate differed.** The partial grid went from an 18% opportunity at ideal bucket boundaries to 0.28% at this fixed split. The first eight references rarely established enough coverage there. Test whether a later or workload-dependent reduction can improve that before assuming cheaper wave operations will solve it.

**Method.** Keep the original 8 × 8 tile list. Shade its first eight references, synchronise, and have each pixel contribute the minimum of its four winning reverse-Z depths. Four workgroup atomics reduce these values across 4 × 4 regions. After a second barrier, lanes test the rest of the list against this frozen snapshot. The four additional words cost 16 B per workgroup. The reduction needs no subgroup operations. These trials still use packed B for winner selection.

- An uncovered sample contributes zero and prevents rejection in that region. Skip a clipped footprint only if its depth is strictly behind the bound in **every** quadrant it touches. Use the inclusive last pixel of the half-open box. Later winners can only strengthen the bound. Opaque scene depth remains a separate check at publication.
- The GPU pilot counts references, sample coverage tests, rejected references and avoided tests. Each count resets per actor page. The timed shader omits the counters and their binding. References count tile entries, so a voxel touching several tiles can appear several times.
- This uses one fixed split inside the first 64-lane round. The [8D.5 estimates](#8d5-results) used variable bucket boundaries and required complete 8 × 8 coverage. Neither set of percentages predicts frame time directly.

**Reproduction · `8355087` plus 8D.5 and 8D.6a test changes.** Release binary SHA-256 prefix `007c133e`. See [trials](ref/plan_00025_reject_trials.csv), [paired summaries](ref/plan_00025_reject_summary.csv), [GPU counters](ref/plan_00025_reject_checks.csv) and [crossing hashes](ref/plan_00025_reject_cross.csv). Local logs under `target/compute-rasterisation/8355087/rejection/`.

1. Repeat the [8D.5 setup](#8d5-results) at 1080p with the same device, backends, capacity checks and supervisor budgets. Add 16 B for pilot counters. Run `verify_actor_tiles` and then `profile_quadrant_rejection --ignored --nocapture --test-threads=1`. Use `RWR_FUSION_PILOT=1` before timings. Unset it for four pilot paths, four A/A pairs and 12 balanced four-path blocks per scene and API. Each trial runs 12 warm-ups, 36 serial frames and a separate 36-frame diagnostic replay. The summaries use paired differences of trial medians. The `_vs_near_us` columns compare the two ordered paths.
2. Pilot `RWR_CONTOUR_SCENE=cross` and `cross-pages` separately. Fade two overlapping cowboys in opposite directions over four phases. Keep global pose and source indices, reusing page-local scratch. All 64 images agreed between one and two pages within each API and phase. All four paths preserved each page's exact winners. The CPU reference checked overlapping samples and composition.
3. All 384 audited scene frames matched the [8D.4d manifest](ref/plan_00025_adaptive_checks.csv) for reference counts, exact winners and images. All 2,688 checked warm-up images matched with counters disabled. All 30 final supervised processes recovered. Peak board usage above idle was 494 MiB.
4. Exclude two interrupted development attempts. An ambiguous test filter launched an older test and the supervisor stopped the second admission. The two-page control then exposed a global scratch offset in the new fixture. Both recovered. The unique test name and local offset fix preceded all reported timings.
5. After simplifying the fixture page-count expression for Clippy, release build `7890d45f` repeated both synthetic controls, crossing layouts and close-up pilots. All repeated counts and hashes matched the timed build. Timings were not repeated after this cleanup. Formatting passed, the locked release plugin suite passed 264 tests with 171 ignored, and release Clippy reported 45 pre-existing warnings outside the changed files. Production rendering is unchanged.

##### 8D.6b — Test wave cooperation

- [x] **Depth reduction.** Reduce coverage and conservative minimum depth within each wave, then combine across the workgroup. Verify inactive lanes, incomplete waves and uncovered samples against 8D.6a.
- [x] **Early termination.** Vote on whether all remaining candidates are provably hidden. Require agreement across waves before ending work for a whole tile. Keep barriers uniform and preserve possible ties.
- [x] **Cooperative winners.** Measure how often lanes target the same actor, pixel and MSAA sample in the same round. Where collisions are common, combine those writes by maximum depth then rank before one elected lane issues the atomic update. Compare independently against packed B, including mixed destinations and subgroup overhead.
- [x] Use [Plan 38’s capability checks](archive/plan_00038_subgroup_and_wave_research.md#stage-1--qualify-the-shader-path). Keep the portable path and check operation support separately from packed atomic support. Do not assume 32 lanes or native 64-bit wave reductions.

###### 8D.6b results

**Decision · Keep unsorted packed B.** The GPU had opportunities to skip tests and combine writes, especially at close range. None of the three strategies consistently reduced frame time. Keep these variants in standalone research. The ordinary [shading loop](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/distribute.wesl) already loads each candidate once per tile reference per lane and reuses it across samples. Check for actual reuse before spending 1.5 KiB and barriers on [8D.7](#8d7--f--cache-candidate-batches). Neighbouring workgroups cannot share that scratch. Prioritise [DX12 partial-grid shading](#dx12-partial-grid-shading) if there is no evidence for staging.

**Paired whole GPU frame differences in µs, Vulkan / DX12.** Negative is faster. A/A is the median absolute difference between identical runs. The second comparison isolates the reduction itself. All other changes include any ordering cost relative to unsorted packed B.

| Scene | A/A | Wave vs portable | Wave at 8 | Later at 16 | Vote | Lockstep | Combine |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Close-up | +1.7 / +1.0 | −0.3 / +2.0 | +8.4 / +35.4 | −0.3 / +16.4 | +5.7 / +36.9 | −7.1 / +0.1 | +36.9 / +14.5 |
| Full grid | +0.4 / +1.0 | +1.4 / −0.4 | +57.8 / +97.4 | +57.6 / +96.5 | +68.0 / +113.9 | −0.7 / −0.6 | +68.4 / +39.2 |
| Mixed motion | +0.9 / +0.7 | +1.5 / −1.6 | +56.7 / +94.0 | +56.9 / +94.4 | +64.7 / +110.7 | −1.3 / −0.3 | +70.8 / +37.1 |
| Partial grid | +1.0 / +1.1 | +15.8 / −3.4 | +110.5 / +302.2 | +105.6 / +296.6 | +119.9 / +355.7 | +9.4 / +15.8 | +152.2 / +68.1 |
| Nearby crowd | +2.6 / +3.2 | +8.1 / +13.6 | +60.6 / +178.4 | −5.2 / +97.4 | +54.5 / +191.1 | −25.3 / +38.5 | +261.4 / +125.6 |
| Distance sweep | +26.4 / +56.2 | +7.7 / +9.6 | +106.2 / +167.8 | +53.8 / +115.2 | +100.9 / +176.7 | +6.4 / +21.8 | +173.1 / +93.1 |

- Wave won 29/96 pairs against portable and 2/96 against Original. Later beat Wave in 80/96 but beat Original in just 9/96. On the Vulkan crowd its 5.2 µs saving had only five wins in eight pairs and the paired p95 rose 9.9 µs.
- Vote ended 71% of eligible close-up tiles early. It still had to read the entire suffix to prove safety. It beat Wave in 30/96 pairs and Original in one. The partial grid paid 356 µs on DX12 over Original. This experiment does not isolate the separate offset issue.
- Combine lost all 96 GPU pairs against both Lockstep and Original. Lockstep alone won 48/96 against Original. It won all eight Vulkan close-up pairs with a median saving of 7.1 µs, but the corresponding DX12 result was within A/A variation. On the nearby crowd it saved 25.3 µs on Vulkan and cost 38.5 µs on DX12. The sweep had particularly noisy A/A timings. Serial medians increased in every scene on both APIs for Wave, Vote and Combine.

**Audited work, pooled across both APIs and pilot runs.** The first two columns measure coverage tests avoided. Exits count only tiles with more than eight references. A nonempty wave round handles one sample index. A collision means some lanes shared a destination. A mixed round contains several destinations and may also have collisions. Ideal assumes one atomic per distinct destination in that round at zero grouping cost. Combine actually merges one destination.

| Scene | Wave | Later | Vote exits | Collision | Mixed | Ideal write reduction | Actual reduction |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Close-up | 47.14% | 27.46% | 70.57% | 80.54% | 70.75% | 49.00% | 38.07% |
| Full grid | 0.00% | 0.00% | 0.00% | 61.46% | 83.99% | 34.48% | 6.54% |
| Mixed motion | 0.00% | 0.00% | 0.00% | 61.02% | 84.13% | 33.82% | 6.42% |
| Partial grid | 0.28% | 1.81% | 0.00% | 63.98% | 87.09% | 25.88% | 4.72% |
| Nearby crowd | 38.86% | 33.24% | 42.81% | 71.59% | 74.44% | 38.27% | 25.03% |
| Distance sweep | 27.71% | 33.39% | 24.56% | 64.74% | 75.74% | 33.19% | 18.34% |

**Implementation.** Release build `444f7c23` uses `e0e4cf4` plus these standalone changes. Check [Plan 38](archive/plan_00038_subgroup_and_wave_research.md#stage-1--qualify-the-shader-path) hardware prerequisites on the RTX 5070 Ti. These runs used `7890d45f` with native and force-disabled features. Both APIs reported 32 active lanes in full waves and one remaining lane in a 33-thread group. The shaders use 32-bit wave operations, ordinary workgroup barriers and packed 64-bit winner atomics. The feature check requires subgroup and packed atomic support independently. The portable comparison here still uses packed B.

- **Wave** keeps the [portable](#8d6a-results) eight-reference split. Each wave reduces the farthest sample depth per pixel into four quadrant minima. The elected lane publishes only represented quadrants. A missing sample contributes zero. The audit compares every bound to the portable reduction on the same list. **Later** moves the split to 16 references.
- **Vote** also reads the maximum depth of the remaining references while processing the first eight. Every pixel in every wave must have all four winners strictly nearer for a tile to stop. Holes and ties veto the exit. Only the audit replays skipped references to verify the bound before taking the same exit.
- **Lockstep** walks clipped pixels and sample numbers together on the unsorted list. **Combine** selects one destination per round, reduces maximum depth then maximum rank among those tied at that depth and issues one atomic there. Other destinations still compete directly. Two 32-bit pixel masks count all distinct destinations for an ideal upper bound. Shorter footprints and unused lanes participate with neutral values.

**Reproduce.** Use the [8D.6a setup](#8d6a-results) with `profile_shading_waves --ignored --nocapture --test-threads=1`. Use the same six 1080p scenes, Standard contours, 8 × 8 tiles, 4× MSAA and local offsets. Preflight the extra list and 136 B of counters. All eight paths share a process. Run `verify_actor_tiles` first, then `RWR_FUSION_PILOT=1` with the two crossing layouts and each scene. Unset it for timings. The timed process repeats the audit, then runs four A/A pairs and eight balanced blocks. Every path occupies every position once and follows each other path once within blocks. Each trial has 12 warm-ups, 36 serial frames and a separate 36-frame diagnostic replay. No counters in timed shaders.

- [Trials](ref/plan_00025_wave_shading_trials.csv) and [paired results](ref/plan_00025_wave_shading_summary.csv) use µs. `build` measures ordering and `kernel` estimates shading after subtracting ordering per diagnostic frame. `_vs_control_us` uses the named control and `_delta_us` uses Original. Treat the 36-frame p95 as descriptive.
- [Depth checks](ref/plan_00025_wave_shading_checks.csv) and [write counts](ref/plan_00025_wave_shading_writes.csv) record four phases twice per API. Only Vote collects exit counts. Lockstep and Combine use original scatter order. Wave, Later, Vote and Portable all include the near-first ordering cost. Scatter order can vary within a bucket, so the portable bounds check runs inside each wave audit on the very same list.
- All 768 audited scene images, winners and reference counts agreed with the [8D.4d manifest](ref/plan_00025_adaptive_checks.csv) on their respective APIs. All 3,456 checked warm-up images matched with counters disabled. The 128 overlapping-actor images and individual page winners matched the [8D.6a crossing controls](ref/plan_00025_reject_cross.csv) across one and two pages. The synthetic `verify_actor_tiles` cases passed on both APIs.
- All 30 final supervised jobs recovered. Maximum board usage above idle was 505 MiB. Local logs are under `target/compute-rasterisation/e0e4cf4/waves/`. The locked release library suite passed 265 tests with 172 ignored using `visibility-probe,bevy/statically-linked-dxc`. Formatting passed. Release Clippy reported 45 existing warnings outside the changed files. No production path changed.

#### 8D.7 — F · Cache candidate batches

**Deferred by agreement.** Revisit if a new traversal reuses records between lanes of the same workgroup or profiling identifies repeated loads.

- [ ] If repeated reads remain significant, cooperatively stage batches of projected records in workgroup memory. Start with 64 × 24 bytes = 1.5 KiB. Compare against ordinary cached reads, including synchronisation, short lists and occupancy. Recheck the record stride before sizing scratch.

#### DX12 partial-grid shading

[Plan 38, Checkpoint C](archive/plan_00038_subgroup_and_wave_research.md#checkpoint-c-recommendation) found that block-relative headers lost 12/12 DX12 partial-grid pairs against absolute headers. Across two runs they saved 1.97–2.20 µs through scatter, added 9.10–9.30 µs in shading and cost 4.26–4.98 µs across the GPU frame. The complete strategy still saved 50.82 µs against portable. The cause remains unknown.

- [x] After tile selection, reproduce the original 8 × 8 case and compare the retained layout at 1080p. Hold Standard contours and traversal fixed. Alternate absolute and block-relative offsets on the partial grid, with the full grid and Vulkan as controls.
- [x] Isolate the [block-base read](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact.wesl#L105) from the saved offset dispatch. Inspect generated DXIL where available. Compare ordinary reads with a single load broadcast per wave if the compiler has not already shared the work.
- [x] Report shading, scatter and whole-frame deltas against A/A variation before choosing any runtime policy. Keep this separate from [Plan 18’s GPU-counted submission issue](plan_00018_voxel_rendering.md#d2--verify-coverage-and-image-parity).

##### DX12 offset results

**Decision · Retain ordinary block-relative headers for standalone research.** On DX12 the extra shader work to reconstruct a list address explains the partial-grid shading regression. The relative path cost 4.10–5.28 µs per GPU frame here, about 0.24–0.31% of the 1.68 ms absolute control. The other three controls favoured relative headers. Keep the absolute control and portable fallback. Avoid a backend or camera-dependent switch on this evidence.

**Reproduction.** The original Plan 38 comparison on the current checkout reproduced the loss in 12/12 DX12 partial-grid pairs. Relative headers added 9.10 and 8.94 µs in shading against A/A differences of 0.48 and 0.58 µs. The GPU frame added 5.10 and 8.05 µs, with a noisy 35.60 µs A/A difference in the first run. Relative won 11/12 Vulkan partial-grid pairs. We then held the retained 8 × 8 traversal, unsorted packed B and nearest-first Standard contours fixed.

**Retained layout.** Median paired change in µs for relative minus absolute. Each cell gives the first and rotated runs. Parentheses show the median absolute difference of four identical control pairs. Lower is faster. Frame timestamps and diagnostic replays are independent, so the columns do not sum.

| Grid and API | Scatter | Shading | GPU frame | GPU wins | Serial frame |
| --- | ---: | ---: | ---: | ---: | ---: |
| Partial DX12 | +1.14 / +1.16 (0.06 / 0.04) | +8.70 / +9.12 (0.94 / 0.58) | +5.28 / +4.10 (0.33 / 2.24) | 0/16 | −2.45 / −16.15 (23.45 / 33.00) |
| Full DX12 | +1.49 / +1.46 (0.05 / 0.05) | +0.69 / +0.54 (0.62 / 0.34) | −2.26 / −4.13 (0.59 / 0.66) | 16/16 | −15.05 / +3.85 (38.85 / 46.00) |
| Partial Vulkan | +1.14 / −0.16 (0.14 / 0.08) | −4.36 / −1.34 (0.42 / 0.67) | −5.63 / −6.59 (2.63 / 7.82) | 12/16 | +4.67 / −5.25 (70.45 / 97.38) |
| Full Vulkan | −0.24 / −0.08 (0.14 / 0.18) | −0.69 / −1.68 (0.26 / 1.12) | −4.50 / −4.46 (0.52 / 1.17) | 14/16 | −11.97 / −5.53 (32.48 / 32.40) |

**Isolation on DX12 partial.**

1. **Abs** writes absolute headers in a global dispatch. **Rel** skips that dispatch and adds the base of each 256-tile block in scatter and shading. The offset interval fell by 2.23 / 2.18 µs.
2. **Zero** keeps the absolute scan and scatter and binds a separate zero-filled base table to the exact Rel shading pipeline. It produced the same addresses but added 8.95 / 9.06 µs of shading against Abs. Rel differed from Zero by only −0.45 / −0.30 µs. The extra shader dependency is sufficient to reproduce the cost even with no change in the upstream dispatches. This does not identify the precise hardware stall.
3. **Cast** keeps Rel scatter and loads the base in one active lane per wave. All lanes receive the base by broadcast. This added another 2.11 / 2.03 µs to shading and 2.53 / 2.93 µs to the GPU frame against Rel, losing all 16 pairs on both measures.
4. **Limits.** Changes in serial medians were within A/A differences for Rel against Abs. The two DX12 partial GPU p95 differences (+214 / +16 µs) were also within A/A variation (995 / 841 µs). Treat these as standalone GPU results on one adapter.

**Shader inspection.** Enable `RWR_DUMP_HLSL=1` and `RUST_LOG=wgpu_hal::dx12::device=debug` only in the untimed DX12 pilot. Recompile the logged Naga `shade_candidates` sources with Windows SDK DXC 1.9.2602.17 using `-E shade_candidates -T cs_6_7 -HV 2018 -Ges -enable-16bit-types -Fc <listing>`. The packed relative DXIL adds one static raw buffer load and an integer addition before the candidate loop. There is no explicit wave operation there. Cast adds two `WaveReadLaneFirst` operations around a conditional load. This is an offline inspection of the actual generated HLSL. The static DXC binary and driver machine instructions may differ. Instruction counts cannot establish memory transactions or latency.

**Follow-up · [Check empty lists](#empty-list-check).** The [8D.4a counts](ref/plan_00025_tile_costs.csv) show 50,888 in-bounds actor tiles on the partial grid and 11,295 on the full grid, even though both traverse about 702,000 references. Of these tiles 42,056 and 9,037 respectively have empty lists. The SDK listing loads the base before checking the candidate loop. Try checking the count before reading the base, keeping workgroup barriers and publication of empty winners intact. Check the resulting DXIL and both APIs. Empty tiles are a hypothesis. Tile padding, occupancy and projected coverage also differ.

**Evidence.** [Trial medians and p95](ref/plan_00025_offsets_trials.csv) and [paired summaries](ref/plan_00025_offsets_summary.csv) use µs. The original Leader variant broadcasts during grouped scatter only. Cast changes shading only. Keep the two experiments separate.

- Start at `5b01083`. Repeat [Plan 38 4E](archive/plan_00038_subgroup_and_wave_research.md#4e-results--block-relative-offsets) using `profile_tile_offsets` (release SHA-256 prefix `444f7c23`). For the retained layout use the standalone changes here (`ecac5723`), `RWR_CONTOUR_COMPARE=search` and `profile_base_reads --ignored --nocapture --test-threads=1`. Use `partial-main` and `full-main` with the same `game/vanilla` inputs, 1080p, 4× MSAA, RTX 5070 Ti driver 617.42, Vulkan and static DXC DX12. Preflight the additional 796 / 180 B zero tables.
- Run pilots before timing. Each timing process repeats the pilots, then four A/A pairs and six original or eight retained-layout blocks. Repeat with `RWR_ROTATE_OFFSETS=1` and reversed backend order. Each trial uses 12 warm-ups, 36 serial frames and 36 diagnostic frames. The original hashes matched [Plan 38](ref/plan_00038_tile_offsets.csv) and the retained hashes matched [8D.4d](ref/plan_00025_adaptive_checks.csv). All 2,448 checked images, 336 winner hashes and 336 reference counts matched their backend controls.
- All 24 supervised jobs recovered under the 2,048 MiB estimate, zero resize overlap and 2,048 MiB reserve. Peak growth was 496 MiB above idle. Logs and offline listings are under `target/compute-rasterisation/5b01083/offsets/`. Locked release tests passed 265 with 173 ignored. Release Clippy reported the same 45 existing warnings. No production changes.

##### Empty-list check

- [x] Test a count check before reading the block base in the relative shading path. Give absolute headers the same check to isolate the cost of the branch. Preserve workgroup barriers and publish empty winners.
- [x] Confirm the compiler keeps the base read behind the check. Compare the images, sample winners and reference counts on each API.
- [x] Repeat the paired 1080p partial and full grids and report the effect on shading and whole frames against A/A variation.

**Decision · Keep ordinary block-relative headers without an empty-list branch on both APIs.** The guard recovered 2.29–2.82 µs per DX12 partial-grid GPU frame (0.14–0.17%). It left most of the shading penalty intact and slowed Vulkan shading in all 32 pairs across both grids. Keep it as a standalone comparison. There is little reason to introduce a backend switch for this gain.

**Relative headers with the check minus ordinary relative headers**, in µs. Each cell shows the first and rotated runs. Parentheses show the median absolute difference of four identical absolute-header pairs per run. Negative is faster. Wins count the checked variant across both runs.

| Grid and API | Shading (A/A) | Shading wins | GPU frame (A/A) | GPU wins | Serial frame (A/A) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Partial DX12 | −1.29 / −2.32 (0.77 / 0.23) | 16/16 | −2.82 / −2.29 (0.60 / 1.50) | 14/16 | +4.10 / +8.35 (62.12 / 14.70) |
| Full DX12 | −0.35 / −0.46 (0.38 / 0.83) | 14/16 | −0.31 / −0.84 (1.68 / 0.62) | 11/16 | +21.65 / +4.97 (88.97 / 82.20) |
| Partial Vulkan | +1.85 / +1.94 (0.36 / 0.63) | 0/16 | +1.98 / +0.92 (3.34 / 33.35) | 1/16 | +15.70 / −26.75 (76.67 / 142.00) |
| Full Vulkan | +1.33 / +0.90 (0.16 / 0.07) | 0/16 | +0.96 / +2.19 (3.16 / 0.57) | 3/16 | −84.08 / −1.38 (29.80 / 23.38) |

- **What the guard explains.** On the DX12 partial grid the unchecked relative shading penalty against absolute was 8.69 / 8.76 µs. Checking both layouts left 7.82 / 7.34 µs. Even absolute shading saved 0.62 / 0.58 µs with the check. Empty lists account for only part of the difference. The exact remaining hardware cost is unresolved.
- **Compiler check.** In the [candidate walk](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/distribute.wesl), `SKIP_EMPTY` returns from the helper only. The offline DXIL for relative headers reads the count first and branches past both the header offset and the block-base load on zero. Both paths rejoin at the barrier before publication. In the absolute control the compiler keeps both header loads before the branch. The compiler can schedule independent loads differently once an address depends on a branch. These listings cannot establish driver scheduling or cache behaviour.
- **Limits.** The DX12 partial-grid serial changes and GPU p95 changes (+22.22 / +3.26 µs) were within A/A variation. The Vulkan partial-grid frame changes were noisy despite consistent shading losses. The first Vulkan full-grid serial saving did not repeat. Treat these as single-adapter standalone timings.

**Reproduce.** Use the [retained layout setup](#dx12-offset-results) on `5b01083` plus the standalone offset and empty-list changes, release build `2693dff2`. Set `RWR_CHECK_EMPTY=1` for `profile_base_reads`. The four paths are Abs, AbsSkip, Rel and RelSkip. Keep the same warm-ups, 36-frame samples, independent diagnostic replay, two backend orders and four A/A pairs followed by eight balanced blocks per process. Repeat the offline DXIL inspection on the untimed partial-grid pilot.

- [320 trials](ref/plan_00025_empty_lists_trials.csv) and [40 paired summaries](ref/plan_00025_empty_lists_summary.csv) include median and p95 timings. Local logs and SDK listings are under `target/compute-rasterisation/5b01083/empty/`.
- All 1,504 checked images, 224 winner hashes and 224 reference counts matched the [per-backend manifest](ref/plan_00025_adaptive_checks.csv). This includes untimed `mixed-motion` pilots with four distinct winner hashes per API. All 14 supervised jobs recovered, peaking at 483 MiB above idle. The check adds no GPU scratch buffers. The locked release library suite passed 265 tests with 173 ignored. Clippy reported the same 45 existing warnings. Production shaders are unchanged.

#### 8D review

- [x] Record the retained layout, depth and wave decisions, including negative results and the [DX12 offset check](#dx12-partial-grid-shading). Carry the portable fallback into any integration proposal.
- [x] Follow [8F](#8f--verify-and-review) for guarded release comparisons on Vulkan and DX12. Start small, then repeat the [8C workloads](#8c-results) for promising variants with posed and all-visible controls. Change one factor at a time. Compare per-backend hashes and sample winners, including equal-depth, outline-only and overlapping transparent cases.
- [x] Rank CPU posing and selection, submission, bandwidth, binning, shading and composition again. Retain changes only with parity, repeatable gains beyond A/A variation and bounded peak memory. Record GPU and wall median and p95 separately, including regressions.
- [x] If CPU selection becomes significant, compare a moving character hierarchy with [per-character bounds](#7a5--coarse-cpu-culling-and-gpu-refinement). Revisit projection dispatch if it dominates. Keep fused skinning as a separate trial. Review the remaining limit before [8E](#8e--probe-higher-tiers-where-safe).

##### 8D review setup

**Keep the following as the standalone reference.** Use 2,048-point skinning jobs, projection ranges and the [Plan 38 strategy](archive/plan_00038_subgroup_and_wave_research.md#checkpoint-c-recommendation) with fused projection and counting, two rounds of grouping on sufficiently large pages, matching scatter and wave scan totals. Keep ordinary block-relative headers, unsplit 8 × 8 tiles, unsorted packed B and 4× MSAA. Skip empty contour blocks on the gameplay grids. Use direct nearest-first Standard contours on the synthetic scale cases. Enhanced remains selective and Classic retains its second layer.

- Global and local 4 × 4 subdivision, adaptive splitting, near-first lists, depth rejection, wave exits, cooperative writes and [empty-list branches](#empty-list-check) did not earn a general switch. Defer shared staging. Keep skinning separate from projection and counting.
- Keep the portable scan, direct scatter, absolute addressing and split depth/ID fallback for integration. Validate packed atomics independently of wave support. Preserve independent actor surfaces and the existing transparent ordering contract. The stress series measures the capable-device path only.

##### 8D review results

Based on `8dea61b` with the [standalone scale replay](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy.rs) added. RTX 5070 Ti, driver 617.42, Vulkan and DX12 with static DXC. No viewer or production shader changes.

**Method.** Repeat the [8C scenes](#8c-results) with the retained Standard path. Each actor samples its own animation time on shared geometry. Dense actors have 200,000 points each and small actors have 2,000. All remain visible. Both controls build posed bounds for the tile directory. Only the frustum test changes. Keep a fixed 1,920 × 1,080 viewport first, then preserve projected point width at 3,840 × 2,160 and 5,376 × 3,024 as the grid grows.

- Build with `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe,bevy/statically-linked-dxc --lib -- --quiet`. Use the resulting test binary with `--ignored --nocapture --test-threads=1`. Set `RWR_DIR`, `RWR_SCALE=Dense|Many`, `RWR_PAGES=1|5|10`, `RWR_TIER_ORDER=R`, `RWR_CONTOUR_COMPARE=search`, `RWR_BIN_DETAIL=1` and `RWR_SAMPLE_WORK=1`. Set `RWR_FIXED_DENSITY=1` only for the enlarged views.
- Run `preflight_contour_search` first. Use [supervision](../../tools/gpu-benchmark/supervise.py) for `profile_retained_scale` with a 2,048 MiB growth guard, 2,048 MiB reserve, no resize and a 300 s deadline. Validate with `RWR_FUSION_PILOT=1` before unsetting it for timing. Local logs live under `target/compute-rasterisation/8dea61b/review/` (build `2d3b135d`).
- On resident buffers, take three posed/posed pairs for A/A variation, then posed/all, all/posed and posed/all. Each trial warms 12 frames, measures 36 serial frames and replays 36 for diagnostics. Pool the last three trials per control (108 frames). Report median and nearest-rank p95 in ms. The serial clock covers animation through GPU completion. The GPU interval excludes CPU work. Phase and queue submission timings come from the separate replay. Exclude validation readback. This standalone test has an empty opaque background and excludes Bevy presentation.

**Scale results.** Each column gives median / p95 for posed selection except the last, which gives all-visible wall p95 by API. See the [scale summary](ref/plan_00025_review_scale.csv), [individual runs](ref/plan_00025_review_runs.csv) and [phase and page hashes](ref/plan_00025_review_hashes.csv).

| Points | Actors | View | Vulkan wall | DX12 wall | Vulkan GPU | DX12 GPU | All wall p95 VK / DX |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1M | 5 | 1080p | 1.18 / 1.33 | 1.41 / 1.63 | 0.94 / 0.94 | 1.05 / 1.05 | 1.39 / 1.60 |
| 1M | 500 | 1080p | 2.09 / 2.61 | 2.28 / 2.66 | 1.06 / 1.07 | 1.22 / 1.36 | 2.53 / 2.77 |
| 5M | 25 | 1080p | 2.57 / 2.82 | 2.76 / 3.03 | 1.88 / 1.90 | 2.06 / 2.41 | 2.94 / 3.06 |
| 5M | 2,500 | 1080p | 7.45 / 8.41 | 7.90 / 8.63 | 2.49 / 2.78 | 2.87 / 3.14 | 8.47 / 8.75 |
| 5M | 25 | 2160p | 5.64 / 6.09 | 6.38 / 6.73 | 4.61 / 4.99 | 5.18 / 5.48 | 6.51 / 6.73 |
| 5M | 2,500 | 2160p | 11.25 / 12.12 | 12.20 / 14.05 | 5.44 / 5.78 | 6.20 / 6.60 | 13.17 / 13.84 |
| 10M | 50 | 1080p | 4.48 / 5.35 | 4.89 / 5.65 | 3.14 / 4.01 | 3.65 / 4.44 | 5.44 / 5.66 |
| 10M | 5,000 | 1080p | 15.32 / 16.11 | 15.44 / 19.36 | 4.24 / 5.05 | 4.82 / 5.53 | 15.46 / 19.47 |
| 10M | 50 | 3024p | 12.10 / 13.20 | 13.31 / 14.00 | 9.60 / 10.20 | 10.98 / 11.53 | 12.34 / 13.89 |
| 10M | 5,000 | 3024p | 23.07 / 23.90 | 25.24 / 26.47 | 11.40 / 11.73 | 13.13 / 13.65 | 23.90 / 26.35 |

**10 million points.** The 50-actor scenes meet 16.67 ms on both APIs at both sizes. At 5,000 actors Vulkan clears the 1080p target by just 0.56 ms. DX12 misses at 1080p and both miss at 3,024p. Every GPU-only p95 is below the target. Keep the [original Classic comparison](ref/plan_00025_scale.csv) separate. Its 1080p wall p95 spanned 40.38–56.38 ms across these layouts. Multiple pipeline changes since 8C prevent attributing the difference to outlines alone.

| Median at 5,000 actors (ms) | Vulkan 1080p | DX12 1080p | Vulkan 3024p | DX12 3024p |
| --- | ---: | ---: | ---: | ---: |
| CPU posing | 5.61 | 5.51 | 5.58 | 5.59 |
| Remaining CPU preparation | 4.50 | 4.27 | 5.74 | 5.85 |
| Queue submission call | 0.12 | 0.17 | 0.11 | 0.18 |
| GPU skinning | 0.22 | 0.17 | 0.23 | 0.17 |
| Projection and binning combined | 1.17 | 1.10 | 1.37 | 1.32 |
| Sample shading | 1.58 | 2.21 | 5.03 | 6.52 |
| Contour delivery and final resolve | 1.27 | 1.38 | 4.18 | 4.83 |

- **CPU.** In the diagnostic replay, sampling takes 3.09–3.13 ms and adapting the poses to synthetic geometry takes 2.58–2.61 ms. The serial pose loop interleaves these operations. Draw preparation alone costs about 1.3 ms at 1080p. Bounds take 0.47–0.56 ms and selection under 0.08 ms. Keep per-character bounds and defer a moving hierarchy. Test parallel pose evaluation and draw preparation on real rigs before changing gameplay code.
- **Slow frames.** DX12 missed 16.67 ms in 16 of 108 posed 1080p frames and 15 of 108 all-visible frames at 5,000 actors. In the missed posed frames, median CPU preparation including posing rose from 9.84 to 13.35 ms, of which posing rose from 5.51 to 8.27 ms. Median GPU time stayed at 4.82 ms. The trace locates the delay before submission. Its cause remains open.
- **Variation.** At 1080p and 5,000 actors, posed minus all-visible wall medians across paired trials were +0.85 ms on Vulkan and +0.08 ms on DX12, against median absolute A/A differences of 0.20 and 0.06 ms. Only two of three pairs favoured all-visible on each API. The Vulkan difference exceeds the measured selection cost by an order of magnitude. At 3,024p the differences were +0.05 and −0.03 ms, within 0.82 and 0.24 ms A/A variation. No consistent reason to drop frustum selection.
- **GPU and storage.** Shading leads at both sizes. Contours and resolve approach it at 3,024p. The fused projection and count interval including directory preparation stays below 0.66 ms. Keep the current projection dispatch and separate skinning. At 5,000 actors the mean list grows from 13.62 to 21.45 million references (52 to 82 MiB of 32-bit IDs per full traversal), and retained winners grow from 173 to 579 MiB. These are logical volumes. Without hardware counters we cannot rank physical bandwidth as a separate cause.

**Gameplay context.** Reuse the [Plan 38 gameplay controls](ref/plan_00038_contour_view_summary.csv) with Standard early rejection. Historical 1080p serial p95 was 1.12 / 1.43 ms near the character, 1.80 / 2.02 ms on the full grid and 2.95 / 3.78 ms on the partial grid (Vulkan / DX12). Corresponding GPU p95 was 0.21 / 0.24, 0.48 / 0.73 and 1.38 / 2.61 ms. These are separate standalone measurements. The partial-grid DX12 cost remains worth tracking.

**Checks.** All 44 supervised processes recovered. Peak board growth was 1,535 MiB above idle during the DX12 3,024p many-actor timing run. The largest payload estimate was 1,274 MiB. Allow headroom for allocations outside that estimate.

- All 496 page and phase combinations agreed across full-neighbourhood reference, nearest-first posed and nearest-first all-visible pilots, including exact winner depths, IDs and reference counts. All 960 timed-series warm-up image checks matched the pilots. The 1080p images also matched [historical Standard](ref/plan_00025_contour_trials.csv) per API and all 16 one-million-point winner hashes matched [Plan 38](ref/plan_00038_contour_parity.csv).
- Both APIs passed `verify_actor_tiles` including ties and outline-only coverage. Separate `profile_shading_waves` pilots with `RWR_TIER_ORDER=r` and `RWR_CONTOUR_SCENE=cross-pages` matched [overlapping fading actors](ref/plan_00025_reject_cross.csv) across 64 images and 128 winner hashes. The locked release library suite passed 265 tests with 174 ignored. Clippy reported 45 existing warnings.

**Decision.** Retain the [8D compute rasterisation strategy](#8d-review-setup). Investigate [parallel CPU pose evaluation](plan_00018_voxel_rendering.md#establish-the-cpu-reference) next, keeping the renderer and the 10 million point stress target fixed. Return to [8F](#8f--verify-and-review) for Checkpoint D without requiring higher tiers.

### 8E — Probe higher tiers where safe

**Deferred.** Reopen only if a workload calls for more than 10 million points. Start with CPU capacity checks and split the diagnostic timestamp batches before any larger GPU run. At 25 pages the [phase clock](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/clock.rs) would request 4,644 queries and the [bin breakdown](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/breakdown.rs) 8,100, each above the 4,096 limit. The current harness admits only 1, 5 and 10 pages. Higher tiers remain untested.

- [ ] Attempt 25, 50 and 100 million points in order only if capacity, device limits and the preceding run permit. Check transient overlap, validation copies and available memory again before each increase.
- [ ] Report the highest safe allocation, highest correctly rendered tier and highest tier meeting the frame target separately. Record the limiting resource for any skipped tier.

### 8F — Verify and review

- [ ] Follow [LAB BENCH](../skills/benchmark-lab-bench/SKILL.md) for supervised release runs. Measure A/A variation and alternate at least three matched pairs. Report median and p95 frame intervals, CPU pose time, GPU pass timings, peak memory and variability. Keep readbacks outside timing.
- [ ] Follow the [capture hash workflow](../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) for image regressions. Use [headless measurements](archive/plan_00014_headless_benchmarking.md) for performance claims only after calibration. Identify any incomplete rendering stages.

**Checkpoint D** — Report representative gameplay quality and cost separately from the stress target of playing p95 ≤ 16.67 ms at 10 million independently animated point instances. Preserve the agreed full-quality Classic comparison and identify each other style explicitly. A bare main-only measurement cannot satisfy an outlined target. Missing the stress target alone does not disqualify a style for gameplay. Report the largest verified tier and the limiting stage even if the target is missed. Record GPU-only throughput separately from end-to-end playback.

## Stage 9 — Integrate with Bevy

- [ ] Follow the host’s [camera colour policy](plan_00027_point_cloud_render_strategies.md#camera-colour-policy). Test native linear blending into `Rgba16Float` alongside the 8-bit sRGB path. Reuse [Plan 35’s transparent panel check](archive/plan_00035_surface_storage.md#sampleable-camera-colour) after voxel composition and verify the final SDR conversion. Account for the camera attachments separately from compute scratch when comparing staged and fused skinning.

**Preferred architecture** — Run the voxel rasteriser between Bevy’s opaque and transparent passes. Read the current view’s completed opaque depth so walls and other solid meshes can reject hidden work. Composite opaque voxel colour and depth into the same view before Bevy draws transparent objects. Keep the [Stage 5 fade](#stage-5--restore-outlines-and-surface-opacity) in the transparent phase.

**Control and fallback** — Keep a simpler route that computes winners without reading scene depth and queues opaque composition in `Opaque3d`. Use it for comparisons, devices without suitable depth access and isolated Photographrwr views with no external occluders. Both routes depth-test the final composition.

The [billboard renderer](../../crates/bevy_voxel_anim/src/render.rs) currently queues `DrawBillboard` in `Opaque3d`. In Bevy 0.20.1, `main_opaque_pass_3d` runs before `main_transparent_pass_3d` in `Core3dSystems::MainPass`. These passes consume separate render phases. Queueing an item in `Transparent3d` gives it a place in the sort order. The pipeline still needs explicit blend and depth settings.

```mermaid
flowchart TD
    A[Bevy opaque pass] --> B[Current view depth]
    B --> C[Conservative character and cluster tests]
    C --> D[Skin and project surviving points]
    B --> E[Reject hidden samples before resolving winners]
    D --> E
    E --> F[Composite opaque voxel colour and depth]
    A -->|Load existing scene attachments| F
    E --> G[Separate surfaces for fading characters]
    F --> H[Bevy transparent pass]
    G -->|Sorted with other transparent objects| H
    H --> I[Post-processing and camera output]
```

| Composition | Preferred route | Scene depth | Colour |
| --- | --- | --- | --- |
| Opaque | One fullscreen triangle per view in a dedicated graphics pass after compute | Test `GreaterEqual` and write the winning sample’s depth | Replace covered samples |
| Fading | One bounded draw per character in `Transparent3d` | Test `GreaterEqual` against opaque depth, disable writes | Blend premultiplied colour once per covered sample |

### 9.1 — Establish per-view ownership and scheduling

- [ ] Connect the Stage 8 candidate to one offscreen camera first. Prepare point, pose and character inputs. Schedule depth access, voxel compute and opaque composition in order after `main_opaque_pass_3d` and before `main_transparent_pass_3d`. Keep compute outside active graphics passes.
- [ ] Verify depth texture usage, format and sample access. Prefer a read-only view of the completed depth attachment. Evaluate a compatible copy if necessary. End compute reads before loading the colour and depth attachments for writing. Check which earlier depth consumers cannot see the later voxel depth.
- [ ] Establish a matched control by dispatching before the opaque pass and composing in `Opaque3d`. Choose the route before queueing draws. Record the active route and any fallback reason per view.
- [ ] Key visibility, depth and optional colour resources by view. Respect render layers, physical viewport origin, dimensions, target format and sample count. Test two cameras with different poses and viewport offsets, an empty view, resize and camera removal.
- [ ] Select exactly one renderer per view and frame. Keep billboards available while pipelines compile or resources are unavailable. Never composite stale winners or submit both paths for the same character.

### 9.2 — Reject hidden samples and compose opaque surfaces

- [ ] Start with sample rejection alone. Compare each projected main or outline sample against the matching opaque scene sample before competing for voxel ownership. With reverse-Z and `GreaterEqual`, reject only strictly smaller depth values. Apply the outline bias first. Keep uncovered samples and ties eligible.
- [ ] Use the same external occluders for fading characters. Keep the opaque voxel result available behind them and test their final composition against the updated scene depth. Resolve voxel self-occlusion separately from scene rejection.

- [ ] Read the winning ID, colour and reverse-Z depth for each covered sample. Output the voxel depth through `@builtin(frag_depth)`. Discard uncovered samples so the fullscreen triangle cannot obscure the background. Preserve the winning outline’s adjusted depth.
- [ ] At 4× MSAA, match each winner to its corresponding scene sample before resolve. Compare with single-sample rendering. Test an opaque wall crossing a character, a mesh behind it and transparent geometry passing in front and behind. Check silhouettes, internal contours, skybox and equal-depth ties.
- [ ] Compare direct colour lookup from the winning ID with a pre-shaded texture if point pages complicate composition. Measure fullscreen cost in sparse and empty views. Skip composition when there are no candidates.

### 9.3 — Blend one fading character

- [ ] Route the whole fading character, including outlines, into its own surface layer. Leave it out of the opaque winner buffer so a character behind it remains visible. Resolve self-occlusion before applying the effect. Start with a separate target, then restrict storage and drawing to conservative screen bounds.
- [ ] Apply the [capsule factor](#stage-5-follow-up--capsule-fade) independently per view. Verify that a fully hidden character leaves no colour, depth or outline behind and a second camera retains its own visibility.
- [ ] Sort the composition item using the character’s position. Apply authored alpha and the height mask once in linear colour space. Test boots-to-hat reveal and reverse fade at 0%, 50% and 100%, including a hand crossing the torso. Check the transition back to opaque rendering for popping and leftover depth.
- [ ] Verify that a foreground wall still hides the fading character and a rear character shows through it. Compare thin and thick regions against the isolated Stage 5 result. Confirm fully transparent samples leave scene colour and depth untouched.

### 9.4 — Investigate overlapping transparency

**Shared ordering.** [Plan 37](archive/plan_00037_unified_transparency.md) owns mesh fragment capture and mixed ordering. Start with the existing hardware cloud producer. Later substitute tiled compute while retaining the same sample contract and references. Keep the single-character sorted draw in 9.3 as a control. Opaque compute experiments and cloud-only overlap can proceed independently. Qualify mixed intersections separately at 4× MSAA.

**Future work for the unified compute rasteriser.** Use the [Plan 37 CPU controls](archive/plan_00037_unified_transparency.md#4h--cpu-binning-and-persistent-uploads) for correctness and cost comparisons.

- [ ] **C · GPU binning.** Build per-view tile lists from projected cloud and mesh bounds in compute. Compare count, prefix sum and scatter with bounded atomic append. Preserve deterministic tie keys and independent cloud winners. Check clipping, empty lists, large footprints, capacity and whole-view rejection. Measure temporary storage, contention and CPU work saved.
- [ ] **D · GPU-driven dispatch.** Compact occupied tiles and emit indirect dispatch arguments for the unified compute resolve. Compare against direct dispatch with identical lists and sample coverage. Handle zero work, device limits and overflow without reading counts back to the CPU. Keep a direct fallback. Measure CPU encoding and GPU synchronisation separately. Hardware mesh capture may still require raster passes.

**Mixed cost.** [Plan 37 · 4G](archive/plan_00037_unified_transparency.md#4g-results--3f921cf-plus-trial) measured 3.297 ms Vulkan and 2.563 ms DX12 for the named 4K GPU passes with one narrow crossing pane. The corresponding mixed batch spans were 2.982 and 2.263 ms. Preserve the 4× sample addresses and hardware mesh depth when substituting compute cloud winners. Compare matched bin counts and stack depths. Time serial updates separately. The 1,208 MiB projected view and passing two-level image tolerance apply to static, unlit, untextured alpha triangles. Full-screen glass and moving bounds still need qualification.

- [ ] Use [E · Sparse tiled composition](archive/plan_00037_unified_transparency.md#stage-3--merge-by-sample) as the integration target. Freeze mesh inputs when comparing hardware and compute cloud winners. Check mesh-only tiles, cloud-only tiles, shared samples and depth ties before timing.
- [ ] Compare against [hardware depth peeling and per-sample lists](archive/plan_00037_unified_transparency.md#22--hardware-depth-peeling) within their verified limits. Follow [Plan 37’s approved mask policy](archive/plan_00037_unified_transparency.md#4d--coverage-masks-and-depth-reconstruction). Keep 20-byte masks for constant depth and sample-invariant shading where half colour suffices. Preserve hardware per-sample depth for general meshes.
- [ ] After tile batching, consider [one colour with four exact depths](archive/plan_00037_unified_transparency.md#optional-follow-up--four-exact-depths) for tilted primitives with shared shading. Compare grouping hardware samples with emitting the four depths directly in a compute tile. Verify sample and tie ordering against hardware before claiming equivalence.

- [ ] Apply [Plan 35’s admission checks](archive/plan_00035_surface_storage.md#stage-6--resolution-aware-winner-budgets) to both rasterisers. Share a device budget across views and account for mesh fragment storage separately from cloud winners. Verify that a failed admission never results in a partially composed frame.

**[Plan 35 · 5C](archive/plan_00035_surface_storage.md#5c-results) provides a hardware comparison.** A tilted opaque mesh correctly blocked two fading arms from both camera directions. The same mesh with ordinary alpha blending appeared behind both arms everywhere. Reuse the front, middle and rear probes when evaluating compute composition. Require the correct linear colour at all three positions in both directions before claiming support for intersecting transparent meshes.

**[D.6 cost reference](plan_00018_voxel_rendering.md#7c7d6-results).** The full-grid hardware trial spends more GPU time gathering winners and scanning rectangles than drawing owners on both backends. Time the tile directory, batched gather and rasteriser independently. A faster compositor could benefit both approaches. Compare rasterisers with the same candidate lists, sample order and composition rules so changes in those costs stay visible.

**A → C handover.** Use [High's hardware atlas and compute compositor](archive/plan_00035_surface_storage.md#stage-2a--pack-hardware-surfaces-into-an-atlas) as the comparison for fully tiled compute. Replace hardware winner selection first, keeping the same composition rules. Compare per-sample owners, depths and colours before considering fusion inside a workgroup.

- [ ] Start with the [two-ghost reference](archive/plan_00035_surface_storage.md#stage-2--establish-the-overlap-reference), then test [sparse tiled independent surfaces](archive/plan_00035_surface_storage.md#stage-3--prototype-sparse-tiled-independent-surfaces). Bin by cloud instance and tile. Preserve the nearest point or outline per cloud at each sample before sorting. A tile may have one workgroup and many independent surfaces.
- [ ] Reverse the camera around two fading characters and intersect them with a transparent Bevy mesh. Record where back-to-front item sorting fails because the nearest surface changes across the image. A single fullscreen transparent item has only one sort position.
- [ ] Use fixed layer counts and Bevy’s order-independent transparency as controls. Exact ordinary transparency must handle deeper stacks without truncation. Compare [local sorting with exact overflow and iterative front-to-back traversal](plan_00027_point_cloud_render_strategies.md#resolving-deep-transparent-stacks) using identical winners, mesh inputs and tie order.
- [ ] Test [bounded tile batches](archive/plan_00037_unified_transparency.md#deep-mesh-stacks) with compute-generated surfaces. Compare storing winners with revisiting tile candidates on demand. Include the cost of regenerating a cloud’s nearest surface, preserving zero-alpha winners and reading hardware mesh fragments. Report whether the combined path actually reduces peak storage.
- [ ] Document the supported overlap cases and fallback before extending the experiment beyond a single fading character.

### 9.5 — Cull whole characters and clusters before skinning

Follow the [7D decision](#7d-results). Use 7A’s posed character bounds and exact per-sample depth testing as the baseline. Trial the two-level character test (8 × 8 and 32 × 32 cells) only as an opt-in comparison for views with substantial opaque cover and directly readable scene depth. Skip the pyramid for clear backgrounds. Repeat the standalone fixtures with the actual opaque pass and include the cost of accessing its depth.

| Level | Test | Work potentially avoided |
| --- | --- | --- |
| Character | Entire animated bound hidden by opaque geometry | All voxel transforms and rasterisation for that character in this view |
| Bone or spatial cluster (deferred) | Conservative posed bound hidden, including outline expansion | Transforms and rasterisation for a hidden limb or group of points |
| Sample | Projected depth behind the corresponding opaque sample | Contention and winner updates for that sample |

- [ ] Build a conservative depth pyramid from the current opaque pass. For reverse-Z take the minimum across samples and child texels, including clear values. Cull only when the nearest possible bound depth is strictly behind every covered region. Keep uncertain, near-plane-crossing and partially exposed bounds.
- [ ] For fused skinning, reject work per view before dispatching or processing a group. For shared staged centres, skip skinning only when every consuming view rejects the group. Include capture cameras. Measure whether waiting for multiple views’ depths costs more than sharing centres saves.
- [ ] Build a repeatable scene with solid walls, building corners, narrow doorways and moving characters. Include full concealment, a hand or outline peeking out, camera motion revealing a paused character and different visibility in two cameras. Compare colour and depth against the control at 1× and 4× MSAA.
- [ ] Compare the baseline with early whole-character rejection enabled and disabled. Record rejected samples, points actually skinned, pyramid construction, copies, synchronisation, composition, peak VRAM and frame p95. Repeat on unobstructed LAB BENCH to quantify overhead. Use the results to decide when to enable each level.

### 9.6 — Verify integration and fallback

- [ ] Verify the viewer, LAB BENCH, embedded fallback and standalone plugin. Check gizmos, UI, simultaneous cameras, resource replacement, unsupported adapters and capture during pipeline warm-up. Release per-view allocations on removal and record peak and retained VRAM.
- [ ] Compare [Photographrwr](../skills/photographrwr/SKILL.md) and frozen [F12 captures](../../src/plugins/viewer/photo.rs) with matched reference poses. Acknowledge capture only after the intended frame has been composed. Verify transparent clearing, excluded overlays and [straight-alpha export](../../src/plugins/photographrwr/output.rs) without applying coverage twice.
- [ ] Repeat Stage 8 comparisons with composition included. Report opaque-only cost separately from fades. Run workspace formatting, locked checks, tests and strict Clippy with the prototype enabled and disabled. Leave interactive `cargo dev` review to the user.

**Stage 9 outcome** — Record the selected scheduling route, image and depth comparisons, transparency limits, fallback behaviour and end-to-end costs for Checkpoint E. Keep any unresolved overlap or MSAA differences visible in the recommendation.

## Stage 10 — Evaluate a reusable renderer

- [ ] Identify the smallest reusable contract for point pages, optional poses, character transforms, per-view settings and output textures. Try a static cloud and an independently animated non-RWR fixture without installation discovery or viewer dependencies.
- [ ] Review coordinate limits, bone IDs and [17- and 32-matrix pose tables](plan_00020_extended_voxel_rigs.md). Consider chunk-local origins before widening every point. Document compatibility, portability, maintenance and migration costs.

**Checkpoint E** — Decide whether to keep a research prototype, offer an optional renderer or propose a production migration. Agree on any public API or crate changes separately.

## Research references

- [Rendering Point Clouds with Compute Shaders](https://arxiv.org/abs/1908.02681) and [reference implementation](https://github.com/m-schuetz/compute_rasterizer) — depth arbitration and point splatting.
- [Software Rasterization of 2 Billion Points in Real Time](https://arxiv.org/abs/2204.01287) — batching, visibility and coordinate precision. Recheck assumptions for animated points, variable footprints and outlines.

## Review log

| Checkpoint | Revision, hardware, commands and evidence | Decision and next steps |
| --- | --- | --- |
| 0 · Shader parity | [0A import proof](#0a-results) · `96844b7` plus working changes | 0A approved. [0B layout and GPU checks](#0b-results) passed on `d209fe0` plus working changes. [0C comparisons](#0c--verify-parity) passed at `09708fa` plus test changes. Stage 0 signed off. Retain the Bevy shader cache and test-only WESL resolver. Proceed to Stage 1. |
| A · Visibility and workloads | [Stage 1 measurements](#stage-1-results) · `4323330` plus diagnostics | Approved the reference suite, independent 1080p scale target and separate partial-grid stress case. Proceed to Stage 2. |
| B · Coverage and appearance | [Stage 5 results](#stage-5-results) · `e28de2d` plus test harness | Approved the Classic edge and moving winner exceptions. Retain the [opt-in capsule fade](#stage-5-follow-up--capsule-fade) at 12.5–25 units (`5421dd9`). Proceed to Stage 6. |
| C · Fusion and VRAM | `20c82bb` plus [6D timings](ref/plan_00025_fusion.csv) | [Approved 23 December 2026](#checkpoint-c-decision) · staged baseline, fused A for individual views, compact winners, 6E deferred |
| 8D.3 · Traversal | [Vulkan and DX12 comparisons](#8d3-results) · `e0d501f` | Packed B approved for small footprints on supported devices. [Profiling](#8d35--profile-binning-and-cpu-poses) is next. |
| 8D.4a · Tile costs | [Measured](#8d4a-results) on `eb56b97` plus diagnostics · 32 supervised processes | Compare global 4 × 4 on the moving roster and full grid with negative controls. No tile change adopted. |
| 8D.4b · Global tiles | [Measured](#8d4b-results) on `fe20dc8` plus test changes · 1080p on Vulkan and DX12 | Recommend keeping global 8 × 8. Test local subdivision next. |
| 8D.4c · Local subdivision | [Measured](#8d4c-results) on `795301c` plus test changes · 1080p on Vulkan and DX12 | Recommend unsplit 8 × 8 as control and simultaneous quadrants for the adaptive trial. |
| 8D.4d · Adaptive tiles | [Measured](#8d4d-results) on `795301c` plus 8D.4c–d · six scenes on two APIs | Retain unsplit 8 × 8 for depth ordering. Recommend length for further adaptive trials. |
| 8D.5 · Depth order | [Measured](#8d5-results) on `8355087` plus standalone tests · six scenes on two APIs | Recommend unsorted by default. Compare buckets with actual rejection on large footprints. |
| 8D.6a · Portable rejection | [Measured](#8d6a-results) on `8355087` plus standalone changes · six scenes and two crossing layouts on both APIs | Recommend unsorted packed B without rejection. Keep portable bounds as the wave control. |
| 8D.6b · Wave cooperation | [Measured](#8d6b-results) on `e0e4cf4` plus standalone changes · six scenes, two APIs, eight paths | Retain unsorted packed B. Defer shared candidate caching and investigate DX12 partial-grid shading. |
| 8D · DX12 offsets | [Measured](#dx12-offset-results) on `5b01083` plus standalone controls · 528 trials | Retain ordinary block-relative headers. A zero table reproduced the DX12 partial-grid penalty. Explicit wave sharing cost more. |
| 8D · Empty lists | [Measured](#empty-list-check) on `5b01083` plus standalone changes · 320 trials | Approved. Keep the empty-list check as a standalone comparison only. The small DX12 savings did not justify the Vulkan shading cost. |
| 8D · Bottleneck review | [Standard scale](#8d-review-results) on `8dea61b` plus the test harness · 44 supervised processes | Strategy approved. Defer 8E and investigate [parallel CPU poses](plan_00018_voxel_rendering.md#establish-the-cpu-reference). Keep posed selection. CPU preparation limits the 5,000-actor 1080p case. Review query and storage limits before larger runs. |
| D · Scale and frame time | | |
| E · Integration and reuse | | |

## Future possibilities

- **RGBA16F candidates.** Four half floats preserve finer fades and permit RGB above 1.0. The current two `vec2<u32>` bounds require 8-byte alignment. With 4 bytes of depth and 8 of colour the 28-byte payload rounds to a 32-byte array stride, up from 24. Classic stores two records, so this adds 16 bytes per point, about 152.59 MiB at 10 million points. That equals the centre payload removed in 6B. Compare a separate colour plane if the padding matters. Check the shader and host layouts, capacity limits and bandwidth. Preserve precision through winner colour, hit storage and linear composition before output conversion. An RGBA16F camera target alone cannot recover an earlier RGBA8 quantisation.
- **Hardware subpixel rounding.** Replay the Classic side-view pixel (203, 216). Compare projected edge coordinates and sample inclusion on hardware and compute while shifting the camera by fractions of a pixel. Check whether rounding or an edge inclusion rule explains the extra black sample before changing coverage.
- **Near-depth ties.** If moving winner differences warrant investigation, capture the competing point IDs, layers and depths at the affected samples. Start with frame 52, where both backends recorded differences against their own hardware. The measured four-ULP maximum covers matching winners only. Establish whether the competing depths are actually close before considering quantisation or a tolerance.
