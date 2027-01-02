# animatrwr — Compute rasterisation for animated point clouds

**Handover** — Archived after [Checkpoint E](#checkpoint-e--integration-and-reuse) approval on `main` at `4177740`. Ultra ships in the ordinary build. [9.7G](#97g4--production-verification) and [9.7H.6](#97h6e--qualify-and-review) are complete. Next up is [Enhanced outlines](plan_00046_enhanced_outlines.md#stage-1--recover-the-visual-reference).

> **Historical commands.** Use revision `62f9a5c` for the retired contention, culling, wave shading and `diagnose_bevy_*` timing filters. See [Plan 42’s filter inventory](../ref/plan_00042_renderer_inventory.md#exceptions-to-the-family-defaults). Use `8a0f4b2` for the standalone raster, culling, scale, mixed queue and winner experiments. See the [4B inventory](../ref/plan_00042_renderer_inventory.md#stage-4b-retirements). Use `2123fd6` for the extracted queue and winner fixtures retired in [4C.1](../ref/plan_00042_renderer_inventory.md#stage-4c1-review).

**Status** — Checkpoints A–E approved. Stage 9 integrated. Stage 10 design reviewed. Non-RWR fixtures and extraction remain open in [Plan 27](../plan_00027_point_cloud_render_strategies.md#stage-10-findings).

Use **10 million animated points at 60 FPS** as a stress test to expose bottlenecks. Choose production behaviour for typical gameplay, where we expect substantially fewer visible points. Weigh readability, effects, frame-time stability and memory on representative scenes. An outline style can justify a higher cost there even if it misses the stress target.

**Approved · [9.5 results](#95-results)** — Keep character depth rejection opt-in for heavily occluded views. Retain [stored winners for deep stacks and on-demand replay for memory pressure](#94f4-results) as research references. Defer direct replay writes. Use [bounded CPU lists with 128-tile batching](#94d6-results) as the baseline. Compare against [rectangular capture with occupancy](#d8d-results). Keep [32 slots and exact D.3 recovery](#94d4-results). Keep the shared per-sample resolver and the [9.3 sorted fade](#93-results) as controls. Cap stress tests at 10 million points. Retain [unsorted packed B](#8d6b-results) and [ordinary block-relative headers without an empty-list branch](#empty-list-check). Defer shared candidate caching. Keep Enhanced for selective effects and Classic as the fallback and sharpness reference.

## Progress

| Stage | Deliverable | Review |
| --- | --- | --- |
| 0 | [Modular shader foundations](#stage-0--modular-shader-foundations) | [0A verified](#0a-results) · [0B verified](#0b-results) · [0C approved](#0c--verify-parity) |
| 1 | [Measure visibility and define the workload](#stage-1--measure-visibility-and-define-the-workload) | [Measured](#stage-1-results) · [Outline handover](plan_00033_screen_space_outlines.md#handover-to-compute-rasterisation) · A approved |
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
| 8 | [Scale to millions of points](#stage-8--scale-to-millions-of-points) | [Checkpoint D approved](#8f-results) |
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
| 8D · Binning | [Binning experiments](#binning-experiments) | [Wave strategy approved for research](plan_00038_subgroup_and_wave_research.md#checkpoint-c-recommendation) · Alternatives conditional |
| 8D.4 | [E · Reduce tile size](#8d4--e--reduce-tile-size) | [Measured](#8d4a-results) · [Global measured](#8d4b-results) · [Local measured](#8d4c-results) · [Adaptive measured](#8d4d-results) |
| 8D.5 | [C · Visit nearer depths first](#8d5--c--visit-nearer-depths-first) | [Measured](#8d5-results) · recommend unsorted |
| 8D.6 | [D · Reject hidden regions within a character](#8d6--d--reject-hidden-regions-within-a-character) | [Portable measured](#8d6a-results) · [Waves measured](#8d6b-results) |
| 8D.7 | [F · Cache candidate batches](#8d7--f--cache-candidate-batches) | Deferred |
| 8D review | [DX12 partial-grid shading](#dx12-partial-grid-shading) and [bottleneck review](#8d-review) | [DX12 measured](#dx12-offset-results) · [Header decision approved](#empty-list-check) · [Measured](#8d-review-results) |
| 8E | [Probe higher tiers where safe](#8e--probe-higher-tiers-where-safe) | Deferred above 10 million points |
| 8F | [Verify and review](#8f--verify-and-review) | [Results](#8f-results) · D approved |
| 9 | [Integrate with Bevy](#stage-9--integrate-with-bevy) | [9.1 verified](#91-results) · [9.2 approved](#92-results) · [9.3 verified](#93-results) · [9.4A–C approved](#94ac-results) · [9.4D.1–2 measured](#94d12-results) · [9.4D.3 approved](#94d3-results) · [9.4D.4 approved](#94d4-results) · [9.4D.5A–C approved](#94d5-results) · [D.5D approved](#94d5d-results) · [D.6 approved](#94d6-results) · [D.7 measured](#94d7-results) · [D.8A measured](#d8a-results) · [D.8D approved](#d8d-results) · [9.4E approved](#94e-results) · [9.4E.1 approved](#94e1-results) · [9.4E.2 approved](#94e2-results) · [9.4E.3 approved](#94e3-results) · [9.4F.1 verified](#94f1-results) · [9.4F.2 verified](#94f2-results) · [9.4F.3 approved](#94f3-results) · [9.4F.3A implemented](#94f3a-results) · [9.4F.3B verified](#94f3b-results) · [9.4F.3C approved](#94f3c-results) · [9.4F.4 measured · Review](#94f4-results) · [9.5 approved](#95-results) · [9.5C approved](#95c-results) · [9.6A approved](#96a--integration-readiness-audit) · [9.6B.1 verified](#96b1-results) · [9.6B.2 verified](#96b2-results) · [B.3A–B verified](#96b3a--calculate-resource-requirements) · [B.3C approved](#96b3c--qualify-resolution-and-camera-colour) · [B.3D verified](#96b3d--connect-the-standalone-plugin) · [B.3E verified](#96b3e--verify-camera-and-resource-lifetimes) · [B.3F outlines approved](#96b3f--verify-the-viewer-and-lab-bench) · [B.3 host checks](#96b3--host-checks) · [9.6C approved](#96c--verify-capture-and-export) · [9.6D measurements](#96d--measure-the-integrated-route) |
| 9.7 | [Scale the integrated renderer](#97--scale-the-integrated-renderer) | [A · 2D dispatch verified](#97a-results) · [B · Capacity approved](#97b-results) · [C · Direct recovery](#97c-results) · [D · Qualification verified](#97d-results) · [E · Regional trial verified](#97e-results) · [F · Selector reviewed](#97f-results) · [Regional 64](#regional-64-promotion) |
| 9.7G | [Combine Regional 64 with adaptive capacity](#97g--combine-regional-64-with-adaptive-capacity) | [G.1 · Pilots passed](#97g1-results) · [G.2 · Gameplay verified](#97g2-results) · [G.3 · Scale verified](#97g3-results) · [G.4 · Approved and verified](#97g4--production-verification) |
| 9.7H | [Revisit parallel CPU pose evaluation](#97h--revisit-parallel-cpu-pose-evaluation) | [Baseline](#97h1-results) complete · [H.1A](#97h1a--reuse-unchanged-paused-poses) verified · [H.1B](#97h1b--reuse-bounds-and-pose-rows) verified · [H.1C](#97h1c--separate-playback-from-pose-evaluation) verified · [H.1D](#97h1d--cull-animation-with-conservative-bounds) CPU trial complete · [H.1E review](#97h1e--verify-and-review-before-h2) approved · [H.2](#97h2--compare-bevy-batches-under-both-policies) measured · [H.3](#97h3--contiguous-batches-on-bevys-compute-pool) accepted · [H.3E](#97h3e--skip-unchanged-staging-rows) approved · [H.5 measured](#97h5--when-to-use-workers) · SIMD deferred |
| 9.7H.6 | [Production integration](#97h6--production-integration) | [A approved](#97h6a--host-contract) · [B verified](#97h6b--integrate-playback) · [C verified](#97h6c--integrate-rendered-bounds-and-uploads) · [D verified](#97h6d--verify-the-public-path) · [E measured](#97h6e--qualify-and-review) · Opt-in retained · Threading experiments deferred |
| 10 | [Evaluate a reusable renderer](#stage-10--evaluate-a-reusable-renderer) | [Design audit](../plan_00027_point_cloud_render_strategies.md#stage-10-findings) complete · [Checkpoint E](#checkpoint-e--integration-and-reuse) approved |

Pause at each lettered checkpoint. Record the evidence and adjust the remaining experiments together. Keep prototypes under `experiments/` and rebuildable results under `target/compute-rasterisation/<revision>/`. Keep the existing renderer available throughout.

## Relationship to Plan 00018

- [Plan 33](plan_00033_screen_space_outlines.md#stage-10-results) retained Classic as the default and fallback. Use its two layers as the hardware baseline. Revisit Standard and Enhanced once the compute path can supply per-character surfaces. Keep the same shading and composition when comparing rasterisers.
- Reuse [compute skinning](plan_00018_voxel_rendering.md#7b3--measure-and-review), [runtime selection](../plan_00027_point_cloud_render_strategies.md#stage-1--define-the-strategy-contract) and [submission research](plan_00018_voxel_rendering.md#stage-7a--gpu-built-indirect-commands-and-counts). Preserve [conventional rendering on less capable hardware](../plan_00043_voxel_renderer_follow_ups.md#stage-1--qualify-billboard-rendering). The compute prototype can start with CPU-visible characters and needs no multi-draw support.

- Share one [7C.1 visibility audit](plan_00018_voxel_rendering.md#7c1--measure-which-voxels-contribute) with Stage 1. Use [7C.2](plan_00018_voxel_rendering.md#7c2--compare-compute-visibility-paths) for the hybrid alternative that draws surviving billboards. This plan develops the path that colours winning samples directly. Link results across plans instead of repeating runs.
- Keep [6C direct billboards](plan_00018_voxel_rendering.md#6c4d--compare-and-decide) as the production image and timing control. Use [7B.2](plan_00018_voxel_rendering.md#7b2--skin-once-and-reuse-both-layers) to isolate the cost of replacing billboard expansion with compute. [High](../plan_00027_point_cloud_render_strategies.md#opt-in-high) keeps possible contributors for hardware rasterisation. Ultra must resolve the actual winning samples in compute. Compare at matched camera distances and record whether High compacted, reused or bypassed. Evaluate Ultra independently of indirect submission.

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

The branches are alternatives. Both retain the [8-byte source record](../../../crates/bevy_voxel_anim/src/point_buffer.rs), pooled model data, character transforms and pose slots. The fused path can still require separate passes to clear buffers, resolve ties, shade winners and composite with Bevy.

**Recommendation** — Start with separate skinning and rasterisation dispatches for a reference that exposes the intermediate positions. Share shader functions for unpacking, single-bone skinning, projection, footprint coverage and depth competition. Test fusion by changing where those functions run and how they exchange data. Keep the same animation inputs and shading rules in both variants.

## Stage 0 — Modular shader foundations

Use WESL imports to share the maths between the Classic hardware renderer, standalone compute trials and the [fused experiment](#stage-6--fuse-skinning-and-rasterisation). Keep the existing two-layer output as the control. Changing where a calculation runs should leave its inputs and arithmetic easy to compare.

### 0A — Prove imports on both paths

- [x] Record the current shader entry points, Rust layouts, feature flags and reference hashes before moving any code. Trace the [Bevy skinning pipeline](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs) and the [raw wgpu visibility trial](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/visibility.rs).
- [x] Start with one shared packed-point decoder under `crates/bevy_voxel_anim/src/shaders/`. Register it with Bevy’s `load_shader_library!` in [render setup](../../../crates/bevy_animated_pointclouds/src/render/mod.rs). Verify imports through the native shader cache, including tests that install shaders manually and the embedded asset path without a render world.
- [x] Compile a standalone compute entry point importing that same file. Prefer a small test helper using the workspace’s resolved WESL version to emit WGSL for raw wgpu. Consider build-time compilation for fixed variants if runtime resolution proves awkward. Confirm missing imports identify the offending module. Keep compilation outside measured dispatches.

#### 0A baseline · `96844b7`

- [Point upload](../../../crates/bevy_voxel_anim/src/point_buffer.rs) packs biased XYZ (9 bits each, −256…255) and a 5-bit bone index into word zero. Word one holds linear RGBA8. [Classic](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl) uses `vertex` with `fragment` or `surface_fragment`. The unposed variant decodes the word in `skin`. `POSED_CENTRES` selects stored centres and `COMPACTED_POINTS` adds the remap.
- [Bevy dispatch](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs) queues `skin_centres` through the shader cache. Group 0 binds 8-byte points, 17-matrix pose rows (1,088 bytes), 16-byte jobs and 16-byte posed centres. `MASKED_SKINNING` adds a slot to each job (20 bytes) and binding 4 for visibility words. Each 128-lane group processes one job.
- [Visibility](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/visibility.rs) concatenates `job.wgsl`, `projection.wgsl` and `visible.wgsl` into a raw `visible` pipeline. Group 0 binds a 144-byte camera, 64-byte character rows, centres, separate 20-byte visibility jobs and atomic scratch. Two dispatches use `VISIBILITY_CUTOFF_PX` and `COUNT_WORK` overrides. The `visibility-probe` feature enables offline probes. Leave this independent control intact for 0A.

SHA-256 of committed bytes (LF) before extraction, checked against the normalised working files. The manifests retain individual capture hashes.

| Input | SHA-256 |
| --- | --- |
| `skin_centres.wesl` | `0745841550bfe8cf4a3dbaf1797850af22d5edc7d0f6cd6896d1c3b9023fe3ab` |
| `skinned_billboard.wesl` | `ab176be21f2b200b3aa9ff31822144ca4eac3ec071f68e991124adc56f216fa9` |
| [Classic and main-only pairs](../ref/plan_00033_1c.csv) | `3ae15983b9172bce1c224534df1292a866ec852d211f8f505031db900b48e308` |
| [Hardware ownership maps](../ref/plan_00033_2c.csv) | `e0215e67bba7e2bc4afd89686e1a18a80ca002d61e245b99da2b83ac4d9ca828` |

#### 0A results

**Approved.** Keep Bevy’s shader cache for the renderer and a test-only WESL virtual resolver for raw wgpu trials. Both compiled the same [skinning entry point](../../../crates/bevy_animated_pointclouds/src/skin_centres.wesl) and [position and bone decoder](../../../crates/bevy_animated_pointclouds/src/shaders/formats/voxel8.wesl). No build script or generated shader files were needed. Before sharing the decoder with Classic in 0B, register the library for vertex-only renderers too.

- Compute paths use `load_shader_library!`. [Asset-only hosts](../../../crates/bevy_voxel_anim/tests/playback.rs) embed both files without requesting a shader before its loader exists. [Manual cache tests](../../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests.rs) register separate handles for the library and entry point.
- The [standalone test](../../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone.rs) uses the existing WESL 0.6.0 as a dev dependency. It validates both layouts with Naga and checks that a missing import names `bevy_voxel_anim::shaders::formats::voxel8`. Its unmasked GPU dispatch decoded (−256, 255, −1) with bone 16 and returned (−253, 251, 4, 1) after translation. Bevy dispatched both masked and unmasked jobs.
- Base `96844b7` plus 0A. `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe --test playback --lib` passed 189 library and 14 playback tests with 107 ignored. Run the release library executable with `--ignored --test-threads=1 render::skinning::dispatch::tests:: startup_only_installs_requested_render_resources` and `WGPU_BACKEND` set to `vulkan` then `dx12`. Four tests passed per backend. Formatting and the default release library check passed. Focused release Clippy completed with the same 44 existing warnings as Plan 33.
- [Plan 33 audit procedure](plan_00033_screen_space_outlines.md#stage-2-reproduction), Vulkan, RTX 5070 Ti 617.42, 4× MSAA, `near`, heights 387 then 600. Both supervised runs recovered with peak growth of 221 and 214 MiB. The 800 × 600 coverage map matched the approved SHA-256 `a1036ddc1eb05e980604405274c0c8db9ba6951a0506b217ad92265a3cd50324`. Local evidence is under `target/compute-rasterisation/96844b7/wesl-near-*/`. The broader two-backend image comparison remains in 0C.

### 0B — Share the calculations

**Approved type strategy.** Use named records for GPU data and single-field structs selectively for IDs or offsets that are easy to confuse. Keep ordinary arithmetic in primitive types.

- [x] Move the two-word record into `formats/voxel8.wesl`. Import it in billboard, centre skinning and surface composition. Give the decoders the typed point and use named fields. Check whether skinning still reads only the position and bone word.
- [x] Use `VoxelPoint8` for the packed Rust and WESL records, with the suffix explicitly denoting bytes per point. Keep the public [asset-level VoxelPoint](../../../crates/bevy_rwr_assets/src/lib.rs) unchanged. Keep the same name in the layout sketch in [Plan 27](../plan_00027_point_cloud_render_strategies.md#candidate-rust-interface).
- [x] Evaluate deriving `ShaderType` for the packed Rust record in place of `UVec2` binding declarations. Verify field offsets 0 and 4, alignment and 8-byte storage array stride against the shader.
- [x] Trial a distinct character slot and pose slot where both appear in a masked skinning job. Verify that swapping them fails shader validation and that the 20-byte job layout survives. Extend the pattern to local point indices and pooled offsets only where it prevents a concrete mix-up.

Introduce modules as a second caller needs them. Keep buffer bindings, address calculations, job formats and entry points with their pipelines. Pass values explicitly to shared functions so a standalone shader can use them without Bevy’s view bindings.

| Proposed module | Responsibility | First comparison |
| --- | --- | --- |
| `formats/voxel8.wesl` | Decode biased 9-bit XYZ, the 5-bit bone index and linear RGBA | [Vertex skinning](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl) and [compute skinning](../../../crates/bevy_animated_pointclouds/src/skin_centres.wesl) |
| `animation/skinning.wesl` | Transform a decoded position with the selected bone matrix | Vertex versus staged centres, then fused skinning in Stage 6 |
| `common/colour.wesl` | Share the bone palette and colour selection | [Surface composite](../../../crates/bevy_animated_pointclouds/src/surface_composite.wesl) and [standalone winner decoding](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/compact.rs) |
| `common/projection.wesl`, `coverage.wesl`, `depth.wesl` | Project corners, evaluate sample coverage and compare reverse depths | [Visibility maths](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/projection.wgsl) and the Stage 1 audit |

- [x] Move the shared calculations incrementally. Replace the palette source slicing in `compact.rs` and shader concatenation on the pilot path with imports. Preserve historical experiments outside the pilot.
- [x] Keep Classic’s point stride, pose slots, layer numbering, sample positions and depth bias unchanged. Keep the independent hardware comparison and CPU expectations separate from the helpers under test.
- [x] Prefer explicit imports and small entry points. Reserve `@if` for meaningful pipeline variants such as masked skinning. Document module paths, registration, binding ownership and how to add a variant in the [renderer guide](../../../crates/bevy_voxel_anim/docs/render-architecture.md). Defer generic Rust layout registration to [Plan 27 · Stage 3](../plan_00027_point_cloud_render_strategies.md#stage-3--prove-typed-point-and-pose-formats).

#### 0B results

Base `d209fe0` plus working changes. [Rust](../../../crates/bevy_voxel_anim/src/point_buffer.rs) and [WESL](../../../crates/bevy_animated_pointclouds/src/shaders/formats/voxel8.wesl) use `VoxelPoint8` for the packed record. The public asset type stays `VoxelPoint`. The two words are at offsets 0 and 4, with 4-byte alignment and 8-byte array stride. The job stride remains 16 bytes unmasked and 20 bytes masked. The [standalone test](../../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone.rs) checks the generated layouts and rejects a pose slot passed to the character visibility lookup. No further index wrappers were needed.

- The [compute kernel](../../../crates/bevy_animated_pointclouds/src/skin_centres.wesl) reads only `position_and_bone` in source and supplies zero for the unused colour. Actual memory transactions depend on the driver. Vertex and compute skinning import the same rigid transform. Billboard and surface composition share the palette and keep their original RGBA rounding.
- The Bevy and raw skinning pilots resolve WESL imports. The older WGSL compositor trials still join their own entry points to the complete [colour module](../../../crates/bevy_animated_pointclouds/src/shaders/common/colour.wesl). They no longer extract text from the billboard shader. Keep the hardware projection and CPU expectations independent. Introduce shared projection, coverage and depth modules when the Stage 1 audit supplies another caller.
- `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe --lib --test playback` passed 190 library and 14 playback tests, 107 ignored. The 0A GPU filters plus `render::surface::tests::composite::` passed seven tests per backend on Vulkan and DX12. The compositor tests ran directly as unit tests. The supervisor rejected an initial Vulkan invocation for a missing benchmark handshake after the tests passed and memory recovered.
- Both supervised Vulkan coverage runs recovered, with peak growth of 223 MiB each. The 513 × 387 and 800 × 600 hashes matched 0A, including the approved Plan 33 map at 600. Evidence is under `target/compute-rasterisation/d209fe0/wesl-near-*/`. Formatting and the default release library check passed. Focused release Clippy reported the same 44 existing warnings. The full backend and image matrix remains in 0C.

### 0C — Verify parity

- [x] Parse and validate the generated WGSL with Naga. Exercise the actual Bevy pipelines and raw wgpu bindings for each affected variant. Cover masked and unmasked jobs, vertex and posed centres, normal and bone colours, and main and outline layers.
- [x] Check packed coordinate limits, bone extraction, palette values, transformed centres, projected corners and depth ties against independent fixtures. Include the [DX12 threshold case](plan_00033_screen_space_outlines.md#matched-opaque-controls).
- [x] Use the [hash-first workflow](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) with matched [Plan 33 controls](plan_00033_screen_space_outlines.md#handover-to-compute-rasterisation). Compare representative Vulkan and DX12 captures under the [GPU harness](plan_00036_gpu_benchmark_harness.md#review-log). Record the revision, variants, commands and any differences before changing a baseline.

#### 0C comparisons · `09708fa`

RTX 5070 Ti, driver 617.42, 4× MSAA, 274 vanilla characters. Used the release `--features visibility-probe` library test executables for `animatrwr` and `bevy_voxel_anim`. The [Plan 33 image](../ref/plan_00033_1c.csv) and [coverage](../ref/plan_00033_2c.csv) reference hashes matched the 0A inventory. No baseline changed. All 26 supervised runs recovered. Evidence is under `target/compute-rasterisation/09708fa/`.

| Check per backend | Vulkan | DX12 |
| --- | --- | --- |
| [Classic and main-only](plan_00033_screen_space_outlines.md#stage-1-reproduction) · 36 views × 2 layer modes × 2 sizes | 144/144 exact | 144/144 exact |
| [Coverage](plan_00033_screen_space_outlines.md#stage-2-reproduction) · near, tie, wall, pair at 600 and full, partial at 1080 | 6/6 exact | 6/6 exact |
| [Full-grid threshold](plan_00033_screen_space_outlines.md#matched-opaque-controls) · 1080p, three methods × 8,294,400 lanes | 0 rejected | 0 rejected |

Run `hardware_outlines` with `RWR_CAMERA_PASS=visual`, `RWR_OUTLINE_MODE=reference|main` and `RWR_OUTLINE_HEIGHT=600|1080`. Compare raw RGBA by view name against the two columns in 1C. For `outline_surface_trial` use `RWR_CAMERA_HDR=1` and `RWR_OUTLINE_PASS=audit|decision`. Start each pass with a 513 × 387 near pilot. Both pilot maps matched 0B. The full-grid decision check includes draw 44 at (952, 832), lane 0. Both backends reproduced 71,344 internal, 148,202 external and 219,546 combined samples with maximum error 0.5 byte. Keep the original 1.1-byte limit.

#### 0C independent checks

- [Raw wgpu](../../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone.rs) dispatched both Naga-validated layouts. The masked fixture uses pose 0 for characters 32 and 33. Only bit 33 is set. The first output stayed zero and the second matched the expected bone-16 translation of (−256, 255, −1). The unmasked job wrote the same second centre.
- [Bevy projection and colour](../../../crates/bevy_voxel_anim/src/render/surface/tests/composite.rs) checked every pixel of a 256 × 256 image against two projected squares, 12 px inside 16 px. The tip moved from (128, 96) to (144, 112). Vertex and compute skinning preserved the authored and bone colours, black outline and empty exterior. Surface composition also passed the bone-colour check. The first fixture expected 188 for the model’s green channel. The [loader](../../../crates/bevy_rwr_assets/src/model.rs) reads sRGB, so 0.5 should round to 128. Only the fixture changed. All 17 palette entries and the mode bit matched the source at `96844b7`. The installed animation XML hash matched [1A](../ref/plan_00033_1a.json).
- Repeated the 0B release suite with the new tests. 190 library and 14 playback tests passed, 108 ignored by default. Run the plugin test executable with `--ignored --test-threads=1 render::skinning::dispatch::tests:: startup_only_installs_requested_render_resources render::surface::tests::composite:: selected_instance_owns_samples_even_at_zero_alpha`. Nine passed on Vulkan and nine on DX12, including depth ties. `cargo fmt --all --check` passed. `cargo clippy --release --locked -p bevy_voxel_anim --features visibility-probe --lib --tests --no-deps` reported the existing 44 warnings.
- Recommend retaining Bevy’s shader cache and the test-only virtual resolver. No production changes were needed in 0C. These are correctness checks on one adapter. They do not establish performance or portability to other devices.

**Stage 0 review** — Confirm that both compilation paths consume the same source and preserve the reference output. Resolve unexplained changes before measuring visibility. Review the module boundaries and compilation approach together. Checkpoint A remains the workload review after Stage 1.

## Stage 1 — Measure visibility and define the workload

- [x] Import the [Plan 33 references](plan_00033_screen_space_outlines.md#handover-to-compute-rasterisation). Check the revision, scene, pose, projection, backend, sample layout and hashes before reusing results. Repeat only missing or changed controls. Keep the original two-layer images and main-only hardware winners separately.
- [x] Capture the full vanilla grid, a partial grid and a close-up character. Record the installed roster before comparing runs. [Plan 33](plan_00033_screen_space_outlines.md#integration-checks-and-limits) measured 274 characters and 577,013 points. The earlier 266-character grid had 562,442 bound points. Fix clip, time, camera, resolution, sample count and device. Include overlapping limbs, identical models in different poses and an empty view.
- [x] Record final sample ownership with integer IDs in the reference renderer. Distinguish character, local point and main or outline layer. Count fully hidden points separately from clipped points and those covering no samples. Measure footprint sizes, overdraw and changes between frames.
- [x] Define the scale target before tuning. Start with 1920 × 1080, 4× MSAA, both layers, all character bounds in view, independent playback and no point reduction. Retain 800 × 600 for historical LAB BENCH comparisons. Record actual point coverage in both.

**Controls.** Reuse the [verified 0C captures](#0c--verify-parity) for the Plan 33 cameras and poses. Their RGBA images and classification maps cannot recover every individual sample ID. Capture that missing evidence separately, retaining both layers and main only. [Plan 18 · 7C.1](plan_00018_voxel_rendering.md#7c1--measure-which-voxels-contribute) used the older 266-character roster. Compare its method only. The scale target is 1920 × 1080 at 4× MSAA, with 800 × 600 as a historical size, all points, independent animation clocks and the entire current grid visible.

**Pilot correction.** The first 800 × 600 attempt confirmed 274 models and 577,013 points. The supervisor rejected a timing-only memory boundary before readback and reported successful recovery. Use ordinary admission for each untimed capture.

### Stage 1 results

**The partial grid covers 6.90× as many samples before depth testing as the full grid at 1080p.** The full grid tests point throughput and subpixel coverage. The partial grid tests footprint cost and overlapping characters. A single near agent also generates 3.21× the full grid’s hits. These are counts of covered lanes, not shader invocation counts or predicted speedups.

[All counts and hashes](../ref/plan_00025_workload.csv) · [Capture and analysis commands](../../../tools/voxel-visibility/README.md#measure-plan-25-hardware-coverage) · [Fixture](../../../src/plugins/viewer/tests/offscreen/colour/outlines/workload.rs)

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

**Cross-check with Plan 33.** Reconstruct the [three classification bits](plan_00033_screen_space_outlines.md#stage-2-reproduction) from the Classic and main-only planes. Near and full matched the archived hashes at both sizes. Partial differed as expected for overlapping characters. [Plan 33](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/audit.rs) counted main coverage independently per character. One global opaque winner per lane removes 829 duplicate main hits at 600 and 6,767 at 1080. Preserve both references. The global result alone cannot validate transparency. In the 1080p full grid, 8,175 points won exclusively on the outline layer. Removing outlines lost 7,786 distinct points and exposed 5,215 others.

**Reproduction.** Base `4323330` plus diagnostic changes, RTX 5070 Ti, Vulkan 617.42, 4× MSAA. The [probe](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/probe/replay.rs) replays the original direct indexed draws without compute visibility or compaction. A coverage pass counts hardware samples per point and layer. Reverse-Z `GreaterEqual` chooses the final IDs and depths. The actor table disambiguates repeated models. Retain the Plan 33 running pose at clip time 0.35 s, 45° vertical FOV, target (0, 27.5, 0), near distance 82, grid offset (0.65, 0.8, 0.65) × 1933.75 and partial at 30% of that offset. The crossed-limb view uses Plan 33’s 0.1 s pose. The installed vanilla catalogue held 560 clips, 274 characters and 577,013 points. Partial submitted 181 and 211 characters respectively.

The two serial runs under `target/compute-rasterisation/4323330/workload-run2-{600,1080}/` recovered after peak growth of 488 and 490 MiB. Budget 4,096 MiB, resize allowance 512 MiB, reserve 2,048 MiB. The [summary](../../../tools/voxel-visibility/workload.py) checks every non-empty owner against hardware coverage and verifies depths, repeats, independent phases and the two-layer comparison. The first pilot interruption is recorded above. No frame timing or 4K results are claimed.

**Verification.** The release `visibility-probe` tests passed 167 application library, 190 plugin library and 14 playback checks. The application suite exposed a stale [Photographrwr palette test](../../../src/plugins/photographrwr/sticks.rs) referencing the pre-0B billboard source. It now checks the shared colour module. No rendering code changed for that fix. Formatting, the default plugin release check and focused release Clippy completed. Existing warnings remain. Checked all 22 CSV rows for point conservation and rejected a synthetic main-only hit outside Classic coverage.

**Approved suite.** Start Stage 2 with an empty image and a single hand-checked sample, then the near agent. Use the same-model pair for instance addressing and retain the crossed pose for depth ordering. For later coverage checks, retain full and partial at both sizes, the two independent frames, and the Plan 33 wall, tie and DX12 threshold cases. Use independent 1080p full as the scale target and partial as a separate stress case.

**Checkpoint A** — Review the visible fraction and footprint distribution. Choose representative scenes for a reference image suite. A high hidden fraction alone cannot predict a speedup.

## Stage 2 — Build a minimal compute rasteriser

- [x] Start offscreen with one camera, one posed character and one sample per pixel. Read [7B.2 centres](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs), apply the world and camera transforms and project a single sample per point. Reject invalid, behind-camera and out-of-viewport projections before addressing memory.
- [x] Write a winning ID and depth, then fetch the source colour in a separate pass. Reserve an empty value. Verify repeated models, multiple point pages, bone colours and independent character transforms on small deterministic fixtures.
- [x] Compare against a hand-checked single-pixel fixture first. Expand to real footprints in Stage 4 before judging visual quality or production performance.

### Stage 2 results

**Method.** Base `57d9b94` plus the Stage 2 test code. The [standalone rasteriser](../../../crates/bevy_voxel_anim/src/render/test_support/raster/raster.wesl) consumes the GPU buffer written by the existing [skinning kernel](../../../crates/bevy_animated_pointclouds/src/skin_centres.wesl). Each draw supplies a page slice, pose and world transform. All draws finish reverse-Z depth selection before the ID pass. Only matching depths can claim a pixel. The third pass uses the winner’s page and point to write linear RGBA8 or the bone palette colour. Only the finished 12-byte pixels return to the CPU.

The ID is one plus the posed centre index, unique across these instances even if two use the same source points. Zero means empty. Later centres provisionally win exact depth ties. Stage 3 must check this against hardware ordering and measure contention. Each point contributes at most one pixel. The viewer and hardware control are unchanged.

**Checks.** The [offscreen tests](../../../crates/bevy_voxel_anim/src/render/raster/tests/coverage.rs) ran on an RTX 5070 Ti with both Vulkan and DX12. An empty 8 × 6 image stayed clear. Skinning (−1, 0, 0) to (0, 0, 0.5) lit only column 4, row 3 with ID 1, depth 0.5 and white. The boundary fixture included the top-left corner and rejected invalid, behind-camera, clipped and right/bottom edge points. A shared model at two transforms and a second page produced the three expected colours. A later, farther point lost to the nearer one.

The near agent used Stage 1’s `soldier_agent_female`, `running` at 0.35 s, 2,009 points, distance 82 and vertical FOV 45°. Both backends matched the serial CPU depth buffer on every ID and colour, including the background. The hashes cover each pixel’s little-endian ID and packed colour in row order. Depth is compared separately in floating-point steps (ULP).

| Size | Occupied pixels | Maximum depth difference | BLAKE3 on both backends |
| --- | ---: | ---: | --- |
| 800 × 600 | 1,916 | 2 ULP | `20f1afd94215296281506d667c579702e492e612d2c6c5727a7f65ef72107ccb` |
| 1920 × 1080 | 1,966 | 2 ULP | `c5a4d5682bae8314b8df9227f375b8a330623891feed3b96d9ba5a641204caf3` |

**Reproduce.** Set `RWR_DIR` to the game installation. Build the test binary below and run the [Plan 42 coverage checks](plan_00042_renderer_research_cleanup.md#stage-3d--raster-coverage-and-depth-priority) individually through the supervisor on Vulkan and DX12. The WESL layout check runs without a device.

```powershell
cargo test --release --locked -p bevy_voxel_anim --features bevy/statically-linked-dxc --lib --no-run
```

The release suite passed 191 plugin and 14 playback checks. All four raster tests and the existing standalone skinning check passed on each backend. Formatting passed. Focused release Clippy reported existing warnings only. Billboard coverage and performance remain open.

## Stage 3 — Resolve depth and contention

- [x] Match reverse-Z and the [current depth comparison](../../../crates/bevy_animated_pointclouds/src/render/mod.rs). Define a deterministic priority for equal depths that follows reference draw order, including the two layers. Test coincident points, near and far planes, background clearing and repeated frames.
- [x] Start with separate 32-bit atomic depth and winner passes. Allow only candidates matching the final depth to compete for the ID. Test a packed 64-bit depth and priority operation only where the adapter, shader compiler and Bevy device support it. Check bit budgets and any precision loss at scale.
- [x] Compare sparse points, dense overlap and an extreme single-pixel hotspot. Measure clears, repeated projections, atomic contention and resolve time. Consider tile-local reduction if contention dominates. Verify overflow handling before trusting a result.

**Hardware baseline.** [Plan 33 · Stage 10](plan_00033_screen_space_outlines.md#stage-10-results) measured 0.391 / 0.385 ms for Classic and 0.667 / 1.183 ms for Standard on the frozen 1080p full grid (Vulkan / DX12). Separate the cost of obtaining surfaces from that of filtering and delivery when a compute rasteriser already has per-owner winners. Include the near-threshold reverse-depth case in parity checks. Subtracting rounded camera distances changed a contour on DX12.

**Outline experiments to revisit during projection.** [Plan 33, Stage 9](plan_00033_screen_space_outlines.md#stage-9--reduce-bandwidth-and-reuse-work) tested neighbouring reads and distinct output slots. Scatter to contended depth and owner addresses needs its own measurements.

- Compare dense 16 × 16 workgroups with 8 × 8 tile lists. Include classification and list building. The outline results depended on occupancy and the cost of the dense control.
- Account for halo overlap, redundant work, barriers and shared memory per workgroup. [Fusing three jumps](plan_00033_screen_space_outlines.md#stage-9c-results) cut logical global traffic by 80–85% yet slowed two-owner propagation. Check actual contention before adopting tile-local reduction.
- Where resource usage allows it, [compare one compute pass with multiple passes](plan_00033_screen_space_outlines.md#stage-9f-results) while keeping dependent dispatches and queue submissions fixed. Time CPU recording and GPU execution separately. The roughly 23 µs outline saving on Vulkan is specific to that workload.

### Stage 3 results

**Correctness.** Base `b2316ef` plus the [depth fixtures](../../../crates/bevy_voxel_anim/src/render/raster/tests/coverage.rs). The [hardware probe](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/probe/project.wgsl) uses submission order for equal depths under `GreaterEqual`. The [compute shader](../../../crates/bevy_voxel_anim/src/render/test_support/raster/raster.wesl) assigns `1 + preceding candidate count + layer × points in this draw + local point index`. The last main point wins a main-only tie. A tied outline wins over that main layer, then a later draw wins over both. The shader applies the outline’s depth shift without moving the centre. Ownership is independent of scheduling, page offsets and pose sharing.

- Verified coincident points, main followed by outline, positive outline bias, a later draw one float step farther away, near and far plane hits, repeated submissions and an empty frame reusing populated buffers. ID zero distinguishes background from a valid depth-zero hit.
- A synthetic pair reproduced the [Plan 33 threshold](plan_00033_screen_space_outlines.md#stage-9--reduce-bandwidth-and-reuse-work). The higher-precision gap of approximately 2.499938 rounds to 2.5 when subtracting two single-precision camera distances. Both reverse depths survived bit for bit. Compare reverse depths directly. Full sample coverage and contour classification remain for Stages 4 and 5.
- Reproduced both Stage 2 ID and colour hashes on Vulkan and DX12. The portable path uses two 32-bit atomic maxima with a whole-scene pass boundary. Only exact depth matches compete for priority. Vulkan also ran one 64-bit atomic maximum with the original positive float bits in the upper word and the priority in the lower word. Both paths use the same 8-byte winner, 4-byte colour and 32-bit resolve. Winner, depth and colour agreed exactly between paths. In the original FXC run the DX12 adapter and device exposed neither `SHADER_INT64` nor `SHADER_INT64_ATOMIC_MIN_MAX` through wgpu.
- Ten million points in two layers need 20 million non-zero priorities (25 bits). The full 32-bit word allows 4,294,967,295 candidates, or 2,147,483,647 two-layer points. This is an encoding limit. Buffer sizes and dispatch dimensions impose separate limits. Checked rank addition and multiplication reject overflow before allocation. No depth rounding is required.

**GPU profile.** The [supervised trial](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/profile.rs) reuses the same 1024 × 1024 target size and 262,144 skinned points per case. One layer, one sample, equal depth. Sparse hits 262,144 different pixels. Dense hits 4,096 pixels with 64 contenders each. Hotspot sends every point to one pixel. We checked every expected winner before timing. The projection control includes a sequential store and runs separately from each clear-to-resolve interval. Each selection pass and resolve recomputes projection.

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
- [x] Trial Bevy’s `statically-linked-dxc` on Windows x64 MSVC for both [animatrwr](../../../Cargo.toml) and the [standalone plugin tests](../../../crates/bevy_voxel_anim/Cargo.toml). Verify each package’s resolved features independently. Keep compiler policy out of the plugin’s normal dependencies. Check the lockfile, build prerequisites, distribution terms, executable size and build cost.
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

- [x] Follow the [supervised workflow](../../skills/benchmark-lab-bench/SKILL.md#register-a-new-workload) and the [Stage 3 profile](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/profile.rs). Qualify each configuration at 16,384 points.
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

- **Compiler alone.** DXC split took 65% longer than FXC split when all points hit one pixel. This persisted with Factorio closed. The [depth maximum](../../../crates/bevy_voxel_anim/src/render/test_support/raster/raster.wesl) took 117.2–117.5 µs against 8.2–8.5 µs. Both ID passes still cost about 130 µs. Sparse and dense split medians differed by at most 2.4%. The measurements isolate the pass, but the compiler or driver cause remains unknown.
- **Packed selection.** Removing the separate ID pass saved 13–14% on sparse and dense scenes and 46% at the hotspot against DXC split. Against FXC split, DXC packed saved 12–14% on sparse and dense scenes and 10.6% at the hotspot. Vulkan packed was fastest throughout. Its clear took about 10 µs compared with 22 µs on DX12.
- **Repeatability.** Reversing order changed median totals by at most 2.2%. Every median was within 2.4% of its earlier exploratory counterpart. DXC split hotspot p95 held near 280 µs. FXC split hotspot p95 rose from 170.46 to 315.71 µs on repeat. Three of 48 samples spiked, two in resolve and one in depth. Neither packed hotspot p95 shifted by more than 0.5 µs. These single-sample, equal-depth timings do not predict viewer FPS or performance on other hardware.

- [x] Rerun the forward and reverse profiles on an idle desktop with Factorio closed. Check the split hotspot depth regression and p95.

**Release review approved.** Ship static DXC in the standard Windows x64 MSVC executable. Accept the extra 21.52 MiB and build prerequisites. Prefer Vulkan and choose packed selection when both required features are available. Preserve the split fallback and `WGPU_DX12_COMPILER=fxc` override. Test realistic contention with full billboard footprints in Stage 4 before considering a workaround for the one-pixel case.

- [x] Update the [portable Windows build](../../../README.md#portable-windows-build) to use `cargo build --release --locked --bin animatrwr --features static-dxc`. Keep `cargo dev` and standalone plugin builds free of the ATL requirement.
- [x] Include the applicable compiler notices and smoke-test the distributed executable without the SDK on PATH.

### Windows release verification

Built the documented release at `7696937` with the verified Stage 3.5A ATL inputs. Staged only `animatrwr.exe` and [static-dxc.txt](../../../docs/notices/static-dxc.txt) under `target/portable-windows-x64/`. The executable was 111.22 MiB. Its imports include the Microsoft Visual C++ v14 runtime and omit DXC and DXIL DLLs. The notices cover the pinned wrapper, native build and compiler sources.

Ran the 3.5A Photographrwr shot from that directory with just the Windows system directories on PATH. Default selection used Vulkan. With `WGPU_BACKEND=dx12`, the log confirmed static DXC, then FXC with the explicit override. All three PNGs matched the baseline SHA-256 `CC556E91066FABBE5456191BF1BD078AD741BF3A113620F8D8E59D5359E2D5DB`. Logs and captures are under `target/compute-rasterisation/7696937/portable/`. This was a local smoke test on the development machine, which has the runtime installed. A clean Windows installation remains untested.

### Later experiment — Vulkan subgroups and DX12 waves

**Local evidence at `452bb0a`.** On the RTX 5070 Ti, `vulkaninfo` reported 32 lanes per [Vulkan subgroup](https://docs.vulkan.org/guide/latest/subgroups.html), compute and fragment support, and 11 operation categories including arithmetic, ballot, shuffle, vote and partitioned operations. It also reported `shaderSubgroupExtendedTypes = true`. Treat 32 as a measurement on this device. Use the actual subgroup size in the shader.

[Plan 38](plan_00038_subgroup_and_wave_research.md#qualification-results--01063a1-plus-stage-1) verified 32-lane execution on Vulkan and DX12. See its [research handover](plan_00038_subgroup_and_wave_research.md#research-handover) for deferred experiments and [8D.6b](#8d6b--test-wave-cooperation) for winner reduction. Keep these separate from Stage 3.5 timings and the 7D baseline.

## Stage 4 — Match billboard coverage and MSAA

- [x] **4A · Direct traversal.** Reproduce the [billboard shader](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl) in screen space. Derive bounds from the camera-facing square, projection and viewport. Cover the full footprint, including partially clipped squares and centres just outside the viewport.
- [x] **4B · Hardware comparison.** Compare coverage masks at one and four samples per pixel. Check sample placement and edge rules on each backend. Preserve individual owners until shading and resolve. Inspect slow camera motion for holes, shimmer and unstable ties.
- [x] **4C · Close-up cost.** Compare direct per-point footprint traversal with tiled processing for large close-ups. Include binning, temporary storage and worst-case overlap in the cost.

### 4C — Compare direct and tiled close-ups

- [x] Build 8 × 8 GPU tile bins and retain the original priority of each point and layer. Bound scratch space before allocation and include empty tiles.
- [x] Check depth, owner and colour against direct traversal before timing. Include screen edges, equal-depth stacks across word boundaries and the posed agent.
- [x] Qualify small guarded cases. Compare the full cost of clearing, binning, selection and shading at 4× MSAA. Include a spread and a coincident stack with identical point counts and footprints. Repeat in reverse order and record the scratch budget, recovery and limits.

### 4A and 4B results

**Direct traversal.** Base `fd3c31d` plus test changes. The [standalone shader](../../../crates/bevy_voxel_anim/src/render/test_support/raster/raster.wesl) keeps the Stage 3 centre entry point. Its new billboard entry point projects the opposite corners of a view-aligned square, clips them to the viewport and rounds to a 1/256 px grid. The top and left edges are inclusive. Each covered sample has its own reverse depth, owner and colour. The packed and split paths use the same sample addresses and draw priorities. No production renderer changed.

**Hardware comparison.** The [test](../../../crates/bevy_voxel_anim/src/render/raster/tests/coverage/billboards.rs) uses the same GPU-skinned centres and draw inputs for compute and hardware. Hardware expands two triangles per point and uses `GreaterEqual` depth testing. [Read back every owner](../../../crates/bevy_voxel_anim/src/render/test_support/raster/hardware.wesl) from the `R32Uint` attachment before colour resolve. Compare all lanes, including background, to detect holes and changes in ownership at shared edges.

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

**Method.** Base `820f5ea` plus [the tiled control](../../../crates/bevy_voxel_anim/src/render/test_support/tiles.wesl). Both paths use the [same square and sample positions](../../../crates/bevy_animated_pointclouds/src/shaders/raster/footprint.wesl). One thread per point and layer projects each square once and atomically sets its priority bit in every touched 8 × 8 tile. A workgroup per tile and sample walks set bits in ascending priority. Each lane keeps the nearest winner locally and writes one depth, owner and colour, even on empty tiles. The only clear is the tile mask. Direct traversal clears both outputs, selects winners and visits the footprints again to colour them.

**Checks.** Read every sample after overwriting prior results with a sentinel. Compare all three fields against split selection and packed where supported. Include clipped squares, a 35 × 19 viewport, tied depths, two point buffers and an outline across three 32-bit mask boundaries at 1× and 4×. Recheck the six timed scenes before each run.

**Measurements.** [Supervised test](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/profile.rs) on the RTX 5070 Ti. At 512 × 512, 4× MSAA, the spread, stack and giant scenes each attempt 1,048,576 samples. The stack puts all 64 squares at the same depth and position. The giant scene leaves just four direct threads walking a quarter of the viewport each. The two perspective views use the same 2,009-point agent and pose as 4B, main only, vertical FOV 45°, camera at (0, 27.5, 82) or (0, 27.5, 32).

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

**Memory limit.** Add `24 × ranks + 4 × tiles × ceil(ranks / 32)` bytes to the common 12.58 MB of 4× outputs at 512 × 512. One rank means one point in one layer. The agent uses 1.08 MB extra, with 12,422 and 26,197 set bits in the two views. Every sample still scans 63 words. At 4K the Stage 1 full grid of 577,013 points would need 9.35 GB of masks alone for one layer. This is an extrapolation. The [allocation guard](../../../crates/bevy_voxel_anim/src/render/test_support/tiling.rs) rejects oversized bindings.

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

**Flat lists reduced grid memory and time. Dense masks still won close-ups.** Base `32adda3` plus the [4D.1 test harness](../../../crates/bevy_voxel_anim/src/render/test_support/tiling/compact.rs). The [shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/compact.wesl) scans 256 tiles per block, scans the block totals on one invocation, then adds the block offsets. Counts double as scatter cursors. Each sample compares reverse depth and original rank explicitly. Production rendering is unchanged.

[All 24 comparisons](../ref/plan_00025_compact_lists.csv) include forward and reverse medians, combined p95, phase medians and byte counts. The table shows **control → flat** median GPU time in µs. The six 512 × 512 cases use dense masks as the control. Both 1080p grids use direct traversal with packed selection on Vulkan and static DXC, split on FXC. Dense masks alone would need 2.34 GB for the full grid and 1.77 GB for the partial grid. Neither was allocated.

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

**Correctness.** The 512 × 512 cases matched every dense tile’s membership. All cases matched direct depth, owner and colour exactly within each configuration. Forced failures left both the list and output sentinels untouched. The [grid replay](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/grid.rs) used the Stage 1 main-only draw CSVs verified against the [original hashes](../ref/plan_00025_workload.csv). Relative to Stage 1 hardware, occupied sample totals differed by 0 full and +3 partial on Vulkan and DXC, −1 full and +1 partial on FXC. These are net counts. Exact hardware parity on the grids remains open. The discrepancy was already present in direct traversal.

**Verification.** Use the [4C procedure](#4c-results) with filter `profile_flat_lists`. Leave `RWR_GRID_FRAMES` unset for pilots and 512 × 512. For 1080p point it at the Stage 1 frames directory containing `full-main/draws.csv` and `partial-main/draws.csv`. Local input was `target/compute-rasterisation/4323330/workload-run2-1080/frames/`. The [profiler](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/profile.rs) rotates the control, flat and separate phase replay. Each has 12 warm-ups and 36 samples per run, repeated in reverse backend order. Combined p95 uses nearest rank over 72 samples. All 15 guarded trials recovered, with 182–695 MiB peak growth and final usage within 4 MiB of idle. The release suite passed 196 tests and all ten standalone GPU checks passed on each configuration. Formatting passed and focused Clippy retained the existing 44 warnings. Local logs under `target/compute-rasterisation/32adda3/`.

**Review A approved.** Retain flat lists as the grid baseline. On Vulkan, close-up scatter alone took 135 µs and shading took 47 µs. Four giant squares spent 221 µs scattering. Try 64 × 64 px regions first so one coarse entry can distribute up to 64 fine-tile references across a workgroup. Preserve A as a control. Grid scatter took only 32–39 µs on Vulkan, while shading took 0.97–1.44 ms. Check whether the extra level earns its cost on those views. Retain dense masks for bounded comparisons and the small Vulkan packed control. Proceed with 4D.2.

### 4D.2 — E · Two-level spatial binning

- [x] Bin projected squares into coarse screen regions first. Start with 64 × 64 px as a candidate. Assign each region’s candidates to its 8 × 8 px tiles, retaining A’s final list format and sample shader. Keep projection, clipping, rank and sample positions fixed.
- [x] Compare each fine tile’s membership with A independent of list order. Include squares straddling region corners, full-screen squares, dense stacks and partial edge regions. Check capacity at both levels and repeat the winner comparisons.
- [x] Measure coarse references, duplicate work, region imbalance, extra synchronisation and peak live storage. Determine whether distributing large footprints across regions offsets the second binning pass.

### Comparison and handover

Repeat the [4C supervised runs](#4c-results) for both steps. Time clears, projection, counts, scans, scatter and shading separately and end to end. Compare medians and p95 on Vulkan and DX12 with both supported compilers. After guarded pilots, use the [Stage 1 full and partial grids](#stage-1-results) at 1080p. Estimate memory from measured counts before attempting 4K. Skip any reference allocation that exceeds the guard.

### 4D.2 results

**Use flat lists for grids. Keep two-level binning for large close-ups.** Both backend orders agreed on the faster method in all 24 comparisons. Base `32adda3` plus the 4D trials. No production changes.

The [region pass](../../../crates/bevy_voxel_anim/src/render/test_support/tiling/compact/regions.rs) uses A’s checked scan again for 64 × 64 px regions. Within each region, 64 workgroups take interleaved slices of its list. Each group has one lane per 8 × 8 px tile. The [shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/compact.wesl) tests each coarse reference against up to 64 tiles in both count and scatter. A and E share projected records, status, fine list buffers and sample shading. Each method includes its own clear and projection in the timing.

[All paired measurements](../ref/plan_00025_two_level.csv) include forward and reverse medians, combined p95, phase medians, occupancy and peak list storage. Times below are **flat → two-level** median GPU µs for 4× MSAA. The first four scenes use 512 × 512. The grids use 1920 × 1080.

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

- [ ] Start with isolated squares, subpixel motion, corners and clipped edges. Compare against a densely supersampled reference and reuse [Plan 43’s 2× and 4× comparisons](../plan_00043_voxel_renderer_follow_ups.md#stage-5--check-visibility-and-sample-costs). Check the projected footprint before assuming axis alignment.
- [ ] Test adjacent and overlapping points, biased outlines and opaque blockers. Two half-covered squares may cover the same half of a pixel or opposite halves. A scalar coverage fraction alone cannot distinguish those cases. Compare exact visible subregions with a fallback to sampled ownership in ambiguous pixels.
- [ ] Keep geometric coverage separate from authored opacity. Preserve [independent cloud winners](../../../crates/bevy_voxel_anim/docs/render-architecture.md#surface-opacity-contract) and verify composition against scene depth. Measure edge stability, GPU time, scratch storage and the fraction of pixels needing fallback before considering integration.

## Stage 5 — Restore outlines and surface opacity

Use [Plan 33](plan_00033_screen_space_outlines.md) as a separate comparison. Feed the same surface IDs, coverage and depth from hardware and compute rasterisation into its outline stages. First compare the producers at matching main-only sample ownership and depth, then feed both through the same accepted contour passes. Use Classic as the two-layer visual target and keep main-only comparisons diagnostic. Test mixed meshes separately using the [Plan 37 provider](plan_00037_unified_transparency.md#5e-results).

- [x] Match both precomputed widths and the outline's depth adjustment without shrinking its projected square. Keep outline-only contributors. Compare [reference contours](../../../docs/outline-baseline/README.md) at wrists, shoulders and overlapping characters. Report this compatibility comparison separately from the cost of screen-space effects.
- [x] Reuse [7C.3’s opacity references](plan_00018_voxel_rendering.md#7c3--fade-the-winning-surface) and [7C.7’s viewer cases](plan_00018_voxel_rendering.md#7c7--preview-surface-opacity-in-the-viewer). Resolve the frontmost surface per character and sample, then apply opacity once. Preserve the background behind a fading character. A single scene-wide winner loses that information. Check an isolated character layer first.
- [x] Sweep a soft height mask from boots to hat and back. Fade the owning outline too. Compare thin and thick regions at 50%, verify both endpoints and inspect transparent PNGs over light and dark backgrounds.
- [x] Test the original per-voxel baseline for [Plan 18’s near-camera surface fade](plan_00018_voxel_rendering.md#7c7e--near-camera-surface-fade). Keep the winning point’s unbiased view depth available or reconstruct it from its posed centre. Verify the same opacity with separate and fused skinning. Resolve self-occlusion before fading so deeper voxels never fill a transparent surface.

### Stage 5 results

**Scope · `e28de2d` plus the [surface comparison](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface.rs).** This is an isolated test of the rasteriser. The viewer and exports are unchanged. Use one dense 4× surface per character and retain both IDs and hardware depth before composition. Use the accepted 4D.1 flat lists for ordinary shots and 4D.2 regions for the close shot and the approaching foreground. No analytical area coverage, performance claims or live renderer integration.

**Still images.** Use the seven individual and paired [reference views](../../../docs/outline-baseline/README.md) at 800 × 600 with `running` paused at 0.1 s. Compare hardware and compute on the same current rig and camera. The historical two-camera images guide visual inspection. The separate 267-character grid is outside this comparison.

| Comparison per backend | Result |
| --- | --- |
| Classic · 1.5 and 1.9 world units, 2.5 units of outline depth bias | One of 17,280,000 samples differed across nine character draws. At side pixel (203, 216) hardware covered two samples in black and compute covered three. Straight RGBA8 alpha was 128 versus 191, or 64 versus 96 at half opacity. The remaining six views matched exactly. |
| Main-only inputs to Plan 33 | All 17,280,000 sample IDs and coverage decisions matched. Record depth drift separately from ownership. |
| [Plan 33 contours](plan_00033_screen_space_outlines.md#stage-10-results) | Both producers fed the same contour kernel with a dense input adapter. All seven output pairs matched within each backend. Cross-backend differences reached one 8-bit code value in both producers. |
| Independent layers | A half-opacity surface contributed 50% at full coverage even with points behind it. Two half-opacity characters gave 75% in fully overlapping pixels. The agent-front and panda-front shots had 27,212 and 24,487 overlapping samples respectively. |
| [Plan 37](plan_00037_unified_transparency.md#5e-results) controls | `oit-native` and `oit-wall` passed separately on both APIs. They use the existing hardware provider. Feeding compute winners into a mixed mesh scene remains [Stage 9](#stage-9--integrate-with-bevy). |

**Motion.** Apply opacity once to each character’s winning sample, blend front to back in premultiplied linear colour and average four samples before straight sRGB conversion. The GPU result agreed with the CPU blend of the same hits within 0.000002 per channel. Inspect the transparent PNGs on white and dark grey, especially the forearm, cap, overlap and boots. The Classic outline fades with its owning point. The opaque screen-space pass is a separate comparison.

- [Height sweep](../../../target/compute-rasterisation/e28de2d/review/sweep.webp) · 324 frames at 30 FPS. The running pink cowboy appears from boots to hat over 5 s, holds for 0.8 s and fades back down over 5 s. The 165-unit band crosses a fixed 55-unit height with six units of padding and 250 ms easing at each end. Verified transparent and fully opaque endpoints.
- [Near-camera flight](../../../target/compute-rasterisation/e28de2d/review/approach.webp) · 90 frames at 30 FPS. A foreground cowboy and a rear panda had 711,400 overlapping samples fully faded in front and 533,724 partially faded. The two APIs returned identical RGBA8 frames. A controlled stack of one and two points verified 0%, 50% and 100% at 2, 5 and 8 units for the main point and biased outline. The blue point behind the red one never filled a faded winner.
- **Fusion check only.** The alternate entry point skins directly from points and matrices during projection and reconstructs the winning centre for opacity. It matched separate skinning at six sweep frames, 18 flight frames and the controlled depths. The reference harness still prepares centres. Stage 6 owns allocation removal and timings.

**Differences for Checkpoint B.** All frame numbers below start at zero. Review the [split view and close-ups](../../../target/compute-rasterisation/e28de2d/review/index.html) locally.

| Sweep measurement · 132,710,400 samples per API | Vulkan | DX12 · static DXC |
| --- | ---: | ---: |
| Coverage differences against native 4× | 0 | 0 |
| Different winning IDs | 47 in 6 frames | 4 in 1 frame |
| Changed RGBA8 pixels from resolving those IDs with the same CPU fade | 37 | 4 |
| Largest depth difference with the same owner | 4 ULP | 4 ULP |

- On frames 91 and 226 the APIs disagreed at x = 166–169, y = 105. Hardware and compute agreed **within** each API on those samples. Vulkan selected more black outline samples (ID 3295) where DX12 selected pink (ID 1310). The discrepancy already exists before the fade. Those eight pixels were the only RGBA8 changes between the two compute sweeps.
- **Original per-voxel issue · resolved by the [capsule trial](#stage-5-follow-up--capsule-fade).** In [frames 44–51](../../../target/compute-rasterisation/e28de2d/review/inside.png), a large pink patch briefly appears again over the panda. At frame 47 zero foreground samples had a winning centre beyond two units. At frame 48 there were 55,739. The nearest eligible surface can change abruptly. The capsule removes this dependence on the winning centre. Keep [7C.7E](plan_00018_voxel_rendering.md#7c7e--near-camera-surface-fade) experimental.

**Reproduction.** Build with `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe,bevy/statically-linked-dxc --lib`. Set `RWR_DIR` to the installation, `RWR_SURFACE_OUTPUT` to a fresh empty directory and `$exe` to the emitted test binary. Run once per API, setting `$api` to `vulkan` or `dx12` and `$run` to a fresh guard path.

```powershell
python -B tools/gpu-benchmark/supervise.py --case "surface-$api" --backend $api --peak-mib 2048 --resize-mib 0 --reserve-mib 2048 --deadline 120 --output $run -- $exe --ignored --nocapture --test-threads=1 profile_surface_review
```

Read straight RGBA8 with FFmpeg using `-f rawvideo -pixel_format rgba -video_size 800x600` for stills. Use 320 × 320 for `motion-*` and `sweep.rgba`, 192 × 192 for `approach.rgba` and `-framerate 30` for both sequences. Encode with `-c:v libwebp_anim -lossless 1 -loop 0`.

**Verification.** On the RTX 5070 Ti with driver 617.42 both final guards recovered. Whole-board peaks rose 445 MiB on Vulkan and 443 MiB on DX12. All 50 raw file hashes per backend matched the first full run. The [cleaning skill](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) confirmed byte equality for both full repeats per API. Local SHA-256 manifests are under `experiments/compute-rasterisation/e28de2d/` as `vulkan.json` and `dx12.json`. Keep the run settings and guard logs under `target/compute-rasterisation/e28de2d/`. The release library passed 199 tests with 123 ignored by default. Eleven standalone controls passed with the earlier hashes on each of Vulkan, DX12 static DXC and DX12 FXC. The new motion trial used Vulkan and static DXC. Workspace formatting passed. Focused release Clippy reported the same 44 warnings as the previous baseline and none in the standalone tests.

### Stage 5 follow-up — Capsule fade

**Approved direction · [Plan 18, 7C.7E](plan_00018_voxel_rendering.md#7c7e--near-camera-surface-fade).** Replace the per-voxel proximity curve with one uniform factor per character per camera. Keep the measured Stage 5 flight as the control. Use the existing uniform opacity path. Camera proximity alone should require no per-winner centre reconstruction or additional sample storage.

- [x] Replay the same 90 frames at 192 × 192, 30 FPS and 4× MSAA with the same poses, paths and draw order on Vulkan and DX12. Compare the original flight and capsule side by side. Start with the 8–20 unit centre-line range. Record the local endpoints, camera distance and factor for each character per frame.
- [x] Inspect frames 44–51 and the full approach and exit. While the cowboy is inside the invisible radius, require the image to match a panda-only control at the same pose and camera. Check the reveal on exit, including outline-only samples. Outside the outer radius require the original no-proximity-fade image.
- [x] Check the midpoint against a uniform 50% reference. Repeat with a manual fade and height sweep to catch double multiplication. Compare staged and fused projection with the same factors. Leave the original 2/5/8-unit per-voxel checks as historical controls.

**Original 8–20 unit capsule results · `a308fa7` plus the [flight test](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/capsule.rs).** Both bind segments run from (0.5, 4.5, 0.5) to (0.5, 51.5, 0.5). All 36 inner frames matched the panda alone, including frames 44–51. Outside the transition the normal image matched. The uniform and sweep controls halved exactly at 14 units. Staged and fused results matched on each backend. Across the 90 frames only ten blue channels differed by one code value between Vulkan and DX12, all on frame 14. Both guards recovered.

[Side-by-side flight](../../../target/compute-rasterisation/a308fa7/flight.webp) and [frames 44–51](../../../target/compute-rasterisation/a308fa7/inside.png) show the original on the left and the capsule on the right. Repeat the Stage 5 command with `profile_capsule_flight` and a fresh output directory. Logs under `target/compute-rasterisation/a308fa7/capsule-{vulkan,dx12}/` include each distance and opacity. Both original 50-file manifests matched before comparison.

**12.5–25 unit trial.** On both APIs 56 of 90 frames matched the panda-only control inside the capsule, up from 36. The flight reaches only 20.56 units, so the [viewer camera checks](plan_00018_voxel_rendering.md#7c7e--near-camera-surface-fade) cover the new 25-unit boundary. Compare [both ranges](../../../target/compute-rasterisation/a308fa7/fade-ranges.webp) at the same speed, with the new trial on the right.

**Checkpoint B approved · 23 December 2026.** Retain 4× MSAA and per-character composition for Stage 6. Accept the following [Stage 5 results](#stage-5-results) as regression baselines for these fixtures.

- **Classic outline.** Accept the single additional covered sample at side pixel (203, 216) out of 17,280,000 samples per backend.
- **Moving surfaces.** Coverage matched throughout the sweep. Accept the 47 differing winning IDs on Vulkan and four on DX12, affecting 37 and four resolved pixels respectively. Keep the separate eight-pixel difference between APIs on frames 91 and 226 distinct from each backend’s comparison against hardware.

Keep the 12.5–25 unit capsule fade opt-in. Reopen the [deferred investigations](#future-possibilities) if discrepancies increase materially or visible flicker appears.

## Stage 6 — Fuse skinning and rasterisation

Can we remove the posed centre buffer without losing the [approved Stage 5 appearance](#stage-5-results), and when is it faster to recompute a centre than to reuse one?

Keep CPU-evaluated matrices, the 8-byte source points, Classic outlines, 4× MSAA and independent character surfaces fixed. [Plan 43’s GPU pose experiment](../plan_00043_voxel_renderer_follow_ups.md#stage-4--evaluate-poses-on-the-gpu) covers constructing matrices on the GPU. Measure the combination separately if both approaches prove useful.

### 6A — Audit allocations and establish the staged baseline

The [current compute shader](../../../crates/bevy_animated_pointclouds/src/skin_centres.wesl) writes a `vec4<f32>` for each posed point. The [scratch allocator](../../../crates/bevy_animated_pointclouds/src/render/skinning.rs) retains capacity after a large frame. Compare against staged compute. The production vertex path already avoids this allocation.

- [x] Trace allocation, upload and reuse in the renderer and [Stage 5 harness](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface.rs). Identify every consumer of posed centres, including projection, shading and verification.
- [x] Use [Plan 35’s memory accounting](plan_00035_surface_storage.md#6c1--bound-verification-memory) to record live and reserved bytes for source points, poses, centres, projected records, tile lists, winners, ordering scratch and readbacks. Separate shared, per-character and per-view costs. Sample startup, steady state, peak and retention after returning to a smaller scene.
- [x] Record the staged control’s revision, adapter, backend, build flags, cameras, effects, point counts, dispatches and capture hashes. Match the [Checkpoint B fixtures](#stage-5-results) and identify which buffers only exist for verification.

#### 6A allocation trace · `1b49a41`

- **Live compute.** [Range mapping](../../../crates/bevy_animated_pointclouds/src/render/skinning.rs) packs the visible union by character slot. Masked submission reserves candidate ranges. A shared pose does not merge two character ranges. The first allocation fits exactly, later growth uses at least 1.5× the old capacity (rounded down, subject to device limits), and returning to a smaller scene retains capacity.
- **Dispatch and reuse.** [Preparation](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs) builds 16-byte jobs and a 4-byte start offset per addressed slot, including gaps. A changed output, mask binding or input list rebuilds bindings. Unchanged poses, mask contents and kernel permit reuse. [Billboard vertices](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl), High visibility and diagnostic projection read the same centres. [Surface composition](../../../crates/bevy_animated_pointclouds/src/surface_composite.wesl) reads posed Y only for the sweep.
- **Standalone control.** [Frame preparation](../../../crates/bevy_voxel_anim/src/render/test_support/raster.rs) uploads each source page once per frame and a pose and skinning job per draw. It always skins, including in Stage 5’s fused comparison. Direct and packed raster bindings, hardware reference, tile projection and the staged [collector](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/effects.wesl) consume centres. The motion oracle also reads them back on differing samples. Keep references separate in 6B so none forces a centre allocation in the fused process.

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

The [staged audit](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/budget.rs) ran on `1b49a41` with the 6A test changes, RTX 5070 Ti, driver 617.42, Vulkan and DX12 with static DXC. Both backends reported identical buffer sizes.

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

**Parity.** The seven solid [Stage 5 stills](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review.rs) use the same cameras and `running` pose at 0.1 s. Frame 75 uses the cowboy’s height sweep at 2.5 s, target `(0, 27.5, 0)` and camera offset `(14, 9, 88)`. All eight RGBA8 hashes per backend matched the corresponding `e28de2d` captures. This checks selected outputs only. Keep the full motion and capsule checks for 6C. Logs live under `target/compute-rasterisation/1b49a41/final-{vulkan,dx12}/` and the input and capture hashes under `experiments/compute-rasterisation/1b49a41/staged-{vulkan,dx12}.json`.

### 6B — Remove the posed centre buffer

Stage 5’s [`project_fused`](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/effects.wesl) proved that projection can read source points and matrices directly. That probe still prepared centres and re-skinned every occupied sample. Keep it for Stage 5 comparisons and isolate the new path before timing.

- [x] Split frame setup so the fused path can run in a fresh process without creating, binding or populating a centre buffer. Omit the centre offsets and standalone skinning dispatch. Retain the staged path as the control.
- [x] Decode XYZ and the bone index, apply the pose, character and camera transforms, then project both footprints from the local centre. For direct rasterisation, compete for samples in that invocation. For tiled rasterisation, retain the matching list passes and account for projected records. Keep binning identical within each comparison.
- [x] Keep reverse-Z depth, outline bias and deterministic tie order. Reuse packed 64-bit selection where supported and the split depth and ID passes otherwise. Count any repeated transforms in the second pass.
- [x] Fetch winning colours and bind-space heights from the packed point. Uniform opacity and the capsule factor need no further skinning. For a posed-height sweep, re-skin the winning point to recover unbiased Y. A reconstructed sample position can differ from the original centre, especially on an outline.
- [x] Prove zero centre allocation, uploads and dispatches with fresh-process counters. Report any replacement storage, including projected-point caches, against 6A.

**Acceptance** — An isolated fused run produces a complete frame without a staged preparation pass. Record gross centre bytes avoided and net allocation change separately.

#### 6B results

**Verified in the standalone experiment** on `adc472f` with the 6B working tree. The [fused frame](../../../crates/bevy_voxel_anim/src/render/test_support/raster.rs) creates no centre buffer, centre bindings, skinning job uploads or standalone skinning dispatches. The draw uniform uses the former offset word for the layer count. The production renderer is unchanged.

- [Direct traversal](../../../crates/bevy_voxel_anim/src/render/test_support/raster/raster.wesl) uses one transform per point for packed selection. The split fallback transforms each point again for owner selection. Both resolve colour by rank without another transform. Direct packed, direct split and tiled results agreed on owner, depth and colour at every tested sample on both backends.
- [Tiled projection](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/effects.wesl) shares one local centre across both footprints. The flat and two-level lists kept identical used and reserved sizes. Classic still needs 48 bytes of projected records per point. The tiled path drops from 10 to 9 dispatches for a flat view, 15 to 14 for close range and 19 to 17 for a pair, excluding verification.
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

- [x] Introduce a small [per-point WESL function](../plan_00027_point_cloud_render_strategies.md#per-point-effects) after skinning and before projecting the two Classic footprints. Start with the existing boots-to-hat curve using unbiased, posed model-space Y. Keep bind-space height as a distinct visual experiment.
- [x] Compute the fade factor once in floating point. Apply it to the main and outline colours, preserving their respective RGB and source alpha. Pack each result once into the existing 24-byte [candidate](../../../crates/bevy_animated_pointclouds/src/shaders/raster/candidate.wesl). Keep source points immutable.
- [x] Carry the winning colour from [tile shading](../../../crates/bevy_animated_pointclouds/src/shaders/raster/compact.wesl) through [collection and resolve](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/effects.wesl). Bypass the source-colour reload in `collect_static` and the second sweep in `shade`. Apply uniform opacity and the camera capsule factor once at composition. Premultiply once in linear space.
- [x] Preserve depth, ownership and tie order even at zero alpha. Only the nearest sample of each character contributes. A fading foreground character must still reveal an independently resolved character behind it.

#### WESL specialisation

- [x] Compile effects-off and effects-on projection variants using WESL conditional compilation. The off variant must omit effect evaluation and effect-only bindings. Check the compiled entry points and preserve the current no-effect captures.
- [x] Select the variant per compatible draw or batch. Keep effect values in character data. Exercise mixed characters and toggling mid-animation without changing draw priority, recompiling for each value or losing a pending effect. Record pipeline count and batch splits.

#### B · Optional full-precision storage

[Direct rasterisation](../../../crates/bevy_voxel_anim/src/render/test_support/raster/raster.wesl) projects a point and immediately competes for each covered sample. The footprint stays local. Only depth and rank survive selection, so the later colour pass has no candidate from which to fetch a baked fade. Keep the current direct reference initially.

- [ ] If direct effects or precision require it, try one `f32` fade factor per affected point, shared by both layers. Write it during projection and look it up by winning point ID. For split selection, write only in the first pass. Budget 4 bytes per point and invalidate on pose or effect changes. Compare with A and the 6B reference before adoption.

**Review before 6C** — Check frame 75, a mid-fade edge and an overlap on Vulkan and DX12. Require matching coverage, IDs and depth. Compare linear colour and final alpha against the reference, including quantisation, banding and outline edges. Record additional storage, dispatches and logical transforms. Decide whether A advances alone or B needs a trial.

#### 6B.5 results

**Review approved** — Retain A for tiled rendering. Keep the 6B reference for direct traversal and reserve B for a demonstrated precision or direct rendering need. The source point stays at 8 bytes, each projected candidate at 24 bytes and each independent hit at 16 bytes.

On `15cc861` with the 6B.5 working tree, [projection](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/effects.wesl) evaluates the posed height curve once per point. It rounds only the resulting alpha byte for each layer. Tile shading keeps the winning colour even at zero opacity. Collection reads depth and colour alone. The compositor still receives character-wide opacity, with the height curve disabled.

- **Work.** Cowboy frame 75 covered 44,798 main and 5,386 outline samples. The tiled sweep now needs 1,923 logical position evaluations and zero winner transforms, down from 52,107. This is a work count derived from coverage and shader paths. Timings remain in 6D.
- **Storage and pipelines.** Two precompiled fused projection variants share the list passes and one projected-colour collector. Only an active draw binds the 8-byte edge and width uniform. No new per-point buffer or dispatch. The standalone harness already gathers one character per draw, so switching variants added zero batch splits. Production batching remains untested.
- **Ownership.** The [comparison](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/projection.rs) found identical coverage, owner IDs, depth bits and sample RGB across flat and two-level bins. A half fade preserved distinct source and outline alphas. A fully faded red winner hid a deeper blue point in the same cloud and revealed the separate green cloud.
- **Rounding.** All seven unaffected stills matched their 6A hashes on each backend. Switching the sweep on, off and on again at frames 75–77 preserved the exact inactive image. In frame 75 the RGBA8 result changed 1,085 of 102,400 pixels, including 927 alpha changes. Every channel differed by at most one byte value. Maximum absolute premultiplied linear channel error was 0.001961 across the sweep checks. No obvious new banding or outline change in the inspected frame. Close and overlapping views in both depth orders combined a sweep with 0.625 uniform opacity. Final alpha differed by at most one step. Full motion review remains in 6C.

**Reproduction.** Use the [6A release flags and supervisor limits](#6a-results) with `profile_projected_effects` on the RTX 5070 Ti, Vulkan and DX12 with static DXC. Both pilots and full runs recovered. Verification holds the reference and candidate surfaces concurrently. Logs and images are under `target/compute-rasterisation/15cc861/verified-{vulkan,dx12}` and the corresponding `-images` directories. The verified runs sampled 475 MiB of whole-board growth on Vulkan and 437 MiB on DX12. These include verification overhead. Local capture manifests and hash comparisons under `experiments/compute-rasterisation/15cc861/` identify only `motion-75.rgba` as changed. Release library tests passed (201 active, 128 ignored), formatting passed and focused release Clippy reported the existing 45 warnings outside this harness.

<a id="62--preserve-depth-and-transparency-without-stored-centres"></a>

### 6C — Verify surface and image parity

- [x] Reuse [Plan 35’s compact depth and owner record](plan_00035_surface_storage.md#7a--layout-and-decode) on both paths. Keep the 16-byte control. Verify that each winning ID resolves to the correct character, point and layer.
- [x] Check the selected 6B.5 variant against the full-precision sweep throughout the reveal and return. Isolate early alpha rounding from visibility differences. Verify unaffected characters remain identical with both variants active in one view.
- [x] Compare staged and fused coverage, winner IDs, depth for matching owners and resolved RGBA on Vulkan and DX12. Check the seven reference views, motion, skinning bypass, CPU rotation methods and frozen captures. Use the [capture hash workflow](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) before regenerating historical evidence.
- [x] Replay the full boots-to-hat reveal and return, uniform half opacity, the [12.5–25 unit capsule](#stage-5-follow-up--capsule-fade) and overlapping characters in both orders. Apply opacity once per character’s winning sample before blending independent surfaces as in [Stage 9.4](#94--investigate-overlapping-transparency).
- [x] Compare any new differences with the staged result on the same backend. Keep the accepted hardware discrepancies separate from changes introduced by fusion. Investigate new flicker, missing outlines, lost background surfaces or unexpected ties before timing.

**Acceptance** — Explain all new mismatches and retain matched evidence for both paths. The Stage 5 exceptions apply only to the measured cases.

#### 6C results

**Verified on `ef554fb` plus the [6C harness](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/parity.rs).** Each backend completed 442 paired image comparisons covering 538 character surfaces per path. Both paths used one device per run. The harness kept each character’s winners separate, converted the selected rank into Plan 35’s 8-byte depth and point/layer owner, then decoded the winning candidate for the compositor. Every decoded hit matched its path’s original 16-byte control. These conversion passes and readbacks are for verification only. Exclude them from 6D.

- **Selection.** Staged and fused coverage, owner IDs, depth bits and sample RGB matched exactly on each backend, including fully faded winners. Source colours and black outlines matched the owning model and layer. The seven solid and seven half-opacity Classic stills matched their Stage 5 hashes, including both overlap orders. The 90-frame capsule flight matched its tuned reference. When the cowboy vanished the panda alone produced the same image.
- **Motion.** The staged 324-frame reveal and return matched Stage 5. Fused frame 75 matched 6B.5 A. Across 33,177,600 resolved pixels, early RGBA8 rounding changed 287,269 on Vulkan and 287,270 on DX12 across 264 frames. Maximum alpha difference was one byte step. Maximum premultiplied linear channel difference was 0.001961. In both mixed views the solid panda retained identical sample colours while the agent faded. Resolved bytes differed by at most one step there.
- **Near transparency.** Unpremultiplication amplifies tiny errors. On frame 292, a sample of the resolved image went from straight RGBA (175, 103, 0, 1) to (0, 0, 0, 1). At zero byte alpha even the full RGB range can differ invisibly. Where both alpha bytes were at least 128, straight RGB differed by at most one step. Keep premultiplied colour and separate alpha checks for fades.
- **Backend differences.** Of 23 capture files per path only the sweep differed between APIs. Exactly the [same eight pixels as Stage 5](#stage-5-results) differed on both paths at x = 166–169, y = 105 on frames 91 and 226. No new locations appeared. These comparisons used retained hardware evidence and fresh compute runs. No hardware exception was applied to staged versus fused selection.
- **Playback.** Identity skinning bypass, shortest arc, local transport and corrected SLERP matched on both paths. Reusing each frozen pose after another draw reproduced its original image. This exercised standalone snapshots. Interactive F12 and performance remain outside this check.

**Reproduction.** First checked the Stage 5 and capsule manifests with `compare-captures` (51/51 per backend). Used the [6A release flags](#6a-results) and `profile_surface_parity` under `tools/gpu-benchmark/supervise.py` with a 300 s deadline. Both pilots and full runs recovered on the RTX 5070 Ti, driver 617.42. Sampled whole-board growth was 475 MiB on Vulkan and 437 MiB on DX12 with static DXC. Logs and matched images are under `target/compute-rasterisation/ef554fb/full-{vulkan,dx12}` and sibling `-images` directories. Four local SHA-256 manifests are under `experiments/compute-rasterisation/ef554fb/`. Release library tests passed (202 active, 129 ignored). Formatting passed. Focused release Clippy reported the existing 45 warnings outside the harness.

### 6D — Benchmark staged and fused rendering

Use the [GPU benchmark harness](plan_00036_gpu_benchmark_harness.md#review-log) with supervised release runs. Keep captures and diagnostic counters outside timed passes.

| Workload | What to isolate |
| --- | --- |
| One moving camera with animated characters | Saving the centre write, read and pass boundary |
| Paused pose with camera motion | Reuse of unchanged staged centres |
| Overlapping cameras and a frozen F12-equivalent view | Repeated transforms per view and reuse for identical source and pose inputs |
| Full grid, partial grid and close-up | Point count, projected area and repeated shading of a large winner |

- [x] Establish run-to-run variation with staged repeats, then alternate staged and fused runs at matching resolution, quality, binning and winner format. Compare 8-byte and 16-byte winner storage separately at equal capacity and equal byte budgets.
- [x] Compare 6B with 6B.5 at zero, partial and full effect participation. Record pipeline switches, point evaluations, winner transforms, memory traffic and timing. Include mostly occluded characters and close-ups.
- [x] Count dispatches and transforms by view and pass. Record distinct winning points, point-page reads, samples requiring posed Y and repeated transforms per winner. Use uniform opacity as the zero-extra-transform control against the [staged sweep](plan_00035_surface_storage.md#7c-matched-slots).
- [x] Report per-pass GPU time, frame median and p95, peak and retained allocation bytes and device-reported VRAM. Record bandwidth, register pressure, occupancy and spills where tools permit. Label estimated traffic separately.

**Decision** — Proceed to 6E only if the measurements identify repeated work worth sharing or caching. Otherwise record why and proceed to 6F.

#### 6D results

**Fusion helped animated individual views. Staging won grid projection.** The [release replay](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing.rs) used `20c82bb` plus 6D on the RTX 5070 Ti, driver 617.42. [All timings and allocation counts](../ref/plan_00025_fusion.csv) include both submission orders. No production renderer changed.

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
- The [direct storage test](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/slots.rs) isolates one baked cowboy sweep. Both variants write their final surface during tile shading. The 8-byte variant resolves colour through the winning candidate. The 16-byte hit carries colour. Both match the reference resolve. At 320 × 320 the compact surface saves 3.13 MiB. At 800 × 600 it saves 14.65 MiB. Reserving double the compact capacity spends the same bytes as wide while touching the same active samples. Unused headroom alone is no reason to allocate more.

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

- [x] Reuse [Plan 18’s visibility masks](plan_00018_voxel_rendering.md#stage-7a--gpu-built-indirect-commands-and-counts), [frustum tests](../../../crates/bevy_animated_pointclouds/src/voxel_visibility.wesl) and [masked skinning](../../../crates/bevy_animated_pointclouds/src/skin_centres.wesl). Trace eligibility, the four side planes and near plane, outline padding, per-view bits and the shared union. Keep the uncullable fallback.
- [x] Build the unculled control from the **full eligible roster** for both grid cameras. The [6D partial replay](#6d-results) already submits 211 of 274 characters. Use that list to cross-check the fixed reference pose, never as the input to the culler. Preserve original draw order and include empty and fully visible views.
- [x] Compare unculled, existing CPU selection and GPU masks. Skip projection per view. Skip staged skinning only when no consuming view needs the same source and pose. A frozen capture with a different pose needs its own centres.
- [x] Pan a paused grid across a frustum edge. Test rapid turns, disjoint cameras, a changed pose, slot reuse and an outline alone entering the frame. On the first visible frame, initialise any previously skipped centres before reading them.

**Review** — Reconcile candidates, per-view survivors and union counts. Show the cost of the all-visible case alongside the partial-grid saving. Record which work is still issued for rejected characters.

#### 7A results

**Use CPU selection as the baseline for [7A.5](#7a5--coarse-cpu-culling-and-gpu-refinement).** It matched the control and skipped 63 projection dispatches on the partial grid. GPU masks saved the same point transforms but kept every eligible projection dispatch. Retain that path for a later comparison with a batched work list. Keep the unculled replay as the correctness control.

The [standalone trial](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling.rs) uses staged skinning, Classic main and outline layers, 4× sampling and 1920 × 1080 per grid view. The production renderer and public API are unchanged.

- [Extraction](../../../crates/bevy_animated_pointclouds/src/render/visibility.rs) checks active views, inherited visibility, layers and range before testing bounds. The trial supplies eligibility explicitly. Both grid cameras start with the same **274 characters and 577,013 points** from the full Stage 1 roster, running at 0.35 s. The partial CSV only checks the survivors in original order.
- Bevy’s CPU sphere and oriented box tests and the existing GPU kernel use four sides and the near plane. The posed boxes include the larger billboard’s half diagonal and safety margin. Classic’s depth bias leaves XY unchanged. Missing bounds stay visible. The production skip flags bypass the frustum test.
- Each view selects projection independently. The union selects one skin job per draw across cameras. Two poses of the same source have separate centre ranges. CPU selection omits rejected work. GPU selection still launches one skin workgroup per eligible slot and one guarded projection dispatch per eligible draw and view. Both preserve original ranks. Partially written outputs need clearing before reuse. The GPU variant also pays that cost on a fully visible frame.

**Correctness.** Both backends matched every GPU mask word to the CPU oracle, every visible centre to the unculled control and every projected record byte for byte, including rejected ranges. These records fix coverage, original rank, layer, depth bits and RGBA. The [sample counter](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases.rs) replayed depth and rank ties once on the matching input. Counts below use a single opaque view and show main / outline separately. This comparison ends before GPU binning and composition. It does not measure independent transparent surfaces or final frame time.

| View | Visible characters | Points projected | Nonempty footprints | Distinct winning points | Winning samples |
| --- | ---: | ---: | ---: | ---: | ---: |
| Full and first reveal | 274 | 577,013 | 577,013 / 577,013 | 101,136 / 20,042 | 150,720 / 21,654 |
| Partial | 211 | 436,478 | 399,864 / 400,012 | 121,841 / 51,764 | 1,192,166 / 155,927 |
| Paused pan | 211 | 437,274 | 399,897 / 399,979 | 122,206 / 51,799 | 1,205,833 / 155,175 |
| Turn away | 0 | 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Disjoint left | 44 | 75,476 | 60,700 / 60,830 | 9,908 / 4,601 | 1,992,786 / 224,879 |
| Disjoint right | 44 | 97,013 | 84,911 / 84,983 | 10,381 / 4,837 | 1,936,040 / 231,458 |

The two disjoint views skinned 88 characters and 172,489 points once. Single-view skin counts equal projected points. The 65-unit pan changed membership at constant count. Empty-view buffers stayed cleared and the first frame back rebuilt every centre. First-reveal serial checks took 0.95–1.15 ms for CPU selection and 1.10–1.26 ms for GPU masks across four runs. These isolated observations include first-use effects. The 128 × 128 fixture retained 147 outline samples with zero main coverage and checked a frozen pose, hidden pose change, slot reuse and missing bounds.

**GPU median and serial p95 in µs.** Each cell gives unculled / CPU selection / GPU masks, averaged across forward and reverse runs. [Per-run timings, allocation and dispatch counts](../ref/plan_00025_frustum.csv) include A/A, repeat controls and separate mask, skin and projection timings. Serial measurements include encoding, submission and synchronous app update.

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

Use the [guarded harness](plan_00036_gpu_benchmark_harness.md#review-log) with `RWR_DIR` and `RWR_GRID_FRAMES=target/compute-rasterisation/4323330/workload-run2-1080/frames`. Run the release test executable with `--ignored --nocapture --test-threads=1 profile_character_culling`. Qualify `RWR_RASTER_PILOT=1` on both APIs first. Unset it for forward Vulkan then DX12, then set `RWR_REVERSE=1` for DX12 then Vulkan. Each variant uses 12 warm-ups, 36 endpoint samples and 36 separate phase samples. Guard limits were 2,048 MiB growth, 512 MiB resize allowance, 2,048 MiB reserve and 300 s deadline. Local logs are under `target/compute-rasterisation/93147c9/`.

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

**Method.** The [sphere](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/coarse.rs) is centred on the model’s rest centre. For each occupied bone, take the greatest distance from that centre to the first joint across covered keys and add the farthest attached voxel’s distance from that joint in bind space. Take the maximum over bones and bind-pose points. Linear interpolation and blends keep the pivot inside the convex hull of the keys. Rigid rotation preserves the offset length even between keys. The grid covers `running` plus bind pose. The trial rebuilds the cache with its immutable inputs. Unknown poses fall back to 7A, retaining all five bits for survivors.

The largest absolute row sum of `AᵀA` bounds squared stretch under the world transform. Add the widest billboard’s half diagonal in world units after scaling. Keep a 0.001-unit margin at contact. A survivor’s five bits travel in the existing draw uniform’s spare `phase` word, with no extra buffer or upload bytes per draw. The harness compares reduced and all-plane decisions on the CPU using actual GPU centres. GPU bone tests begin in 7B.

**Near-plane finding.** Bevy 0.20.1’s `ViewFrustum::from_clip_from_world_no_far` uses `w + z` for plane five. The [standalone rasteriser](../../../crates/bevy_animated_pointclouds/src/shaders/raster/footprint.wesl) requires `z ≤ w`. The trial uses normalised `w − z` for bit 4, preserving Bevy’s side planes and the original 7A control. A 0.01-unit sphere at 0.11 units from the camera touches only the 0.1-unit near plane. At 0.05 units it is outside. Carry this correction into finer tests. Production culling is unchanged.

**Correctness.** The [edge cases and replay](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases.rs) matched the unculled control on Vulkan and DX12 for every submitted centre and all projected record bytes. This fixes original ranks, layers, sample coverage, depth bits and colour inputs to the downstream resolver. Full GPU composition was outside this comparison. No reduced-plane decision differed from testing all five. The silhouette-only fixture retained 147 outline samples and zero main samples. The extended limb, interpolated arc, production cross-fade, near-plane crossing, unsupported motion fallback, paused pan and first reveal passed. Historical staged hashes matched 23/23 retained files per backend by bytes only.

| View | Posed → sphere draws | Fully inside | Intersecting | Active plane bits | Extra draws | Sphere draws winning no samples |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Full and reveal | 274 → 274 | 274 | 0 | 0 | 0 | 0 |
| Partial | 211 → 217 | 177 | 40 | 45 | 6 | 16 |
| Paused pan | 211 → 216 | 177 | 39 | 44 | 5 | 16 |
| Empty | 0 → 0 | 0 | 0 | 0 | 0 | 0 |
| Disjoint left | 44 → 47 | 30 | 17 | 30 | 3 | 8 |
| Disjoint right | 44 → 48 | 30 | 18 | 35 | 4 | 12 |

The sphere dropped no 7A survivors. The partial view required 13,930 extra transforms and six extra projection dispatches. Only 45 of 1,085 possible character-plane pairs remained active. The disjoint union grew from 88 to 95 characters and from 172,489 to 186,789 transforms. These are [work counts](../ref/plan_00025_coarse_work.csv). The benefits of skipping finer tests remain unmeasured.

**Time in µs, posed → sphere.** Average of forward and reverse results. CPU is the separately measured cost of rebuilding bounds and selecting draws. GPU is the warmed median through projection. Serial p95 covers encoding, submission and synchronous app update with resident inputs. It excludes preparing jobs, bind groups and uniforms. Compare the columns separately. [Timing CSV](../ref/plan_00025_coarse_timing.csv) includes controls and phase costs.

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
- [x] Reuse the bind-space boxes in [BoneBounds](../../../crates/bevy_voxel_anim/src/bounds.rs). Transform each occupied bone’s box by its current skin and world matrices. Cover the wider billboard footprint and the outline depth shift. Check skinning bypass, non-uniform scale and invalid transforms.
- [x] Start with a per-bone visibility mask and stable point indices. Distinguish reading a point to identify its bone from actually transforming it. Compare skipping lanes with scheduling only the visible bone ranges if the masked pass still does substantial work.
- [x] Zoom the running pink cowboy until only the torso fills the frame. Check a raised hand, crossed limbs, the hat, boots, edge-only outlines and animation blends. Repeat with a second camera that still sees the hidden limbs.

**Review** — Compare with the chosen CPU baseline alone and retain 7A as a reference. Count bounds tested, point records read, transformations skipped and the cost of building and uploading masks. Keep the simpler path if whole-character rejection already captures the benefit.

#### 7B results

**Review decision · Keep 7A’s posed character boxes as the baseline for 7C.** Bone masks preserved the projected records, but even the boots close-up took roughly twice as long after skipping 66% of transforms. Keep the bone tests in the standalone harness. In 7C, measure the cost of grouping and remapping points with rejection disabled first.

**Method.** The [replay](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/bones.rs) starts from 7A’s surviving draws. The [GPU test](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/bones.wesl) assigns one 32-lane group per draw and view. Each occupied lane transforms a bind box by the current skin and world matrices, projects its half axes onto each plane normal and includes billboard and outline margins. Keep tangencies and uncertain cases. Use 7A.5’s corrected near plane. Skin the union of all views and project each view’s own mask.

| Variant | Work after CPU selection |
| --- | --- |
| Posed | Run 7A unchanged. Repeat the same path for A/A and the in-series control. |
| Five | Test five planes for every bounded survivor. Read each point’s bone before deciding whether to skin or project it. |
| Reduced | Seed fully inside draws directly. Test only remaining planes on intersecting draws. Keep all occupied bones when bounds are missing. With no jobs, replay 7A unchanged. |
| Ranges | Use reduced masks. Launch a group per bone slot for skinning and per slot and layer for projection. Hidden groups exit before point reads. Retained groups read a local ID per point to preserve rank. Static tables cost 4 bytes per point plus 136 bytes per draw. Empty groups still launch. |
| Refresh | Run reduced with four queue writes per active frame for mask seeds, jobs, planes and world matrices, even when unchanged. |

**Correctness.** All four variants agreed on the per-view masks and their union across 17 [scenes](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/bones/fixtures.rs) on both backends. Retained centres matched the unculled control and skipped centres stayed cleared. Each view’s 24-byte projection records matched the unculled control byte for byte, including ranks, coverage, depth and colour. The edge fixture kept 854 outline samples with zero main samples. These checks cover the input to rasterisation. They exclude final compositing.

| Scene | Occupied boxes tested, five → reduced | Plane test ceiling, five → reduced | Skin points, posed → retained | Saved |
| --- | ---: | ---: | ---: | ---: |
| Torso | 17 → 17 | 85 → 85 | 1,923 → 1,377 | 28.4% |
| Torso and wide camera | 34 → 17 | 170 → 85 | 1,923 → 1,923 | 0% |
| Boots | 17 → 17 | 85 → 51 | 1,923 → 654 | 66.0% |
| Full grid | 4,652 → 0 | 23,260 → 0 | 577,013 → 577,013 | 0% |
| Partial grid | 3,581 → 527 | 17,905 → 595 | 436,478 → 407,909 | 6.5% |
| Disjoint views | 1,490 → 408 | 7,450 → 578 | 172,489 → 156,508 | 9.3% |

The raised hand kept 774 points, the hat 1,050 and crossed limbs all 1,923. Adding a wide camera to either the raised hand or torso restored all 1,923 transforms while preserving the cropped view’s mask. The blend, skinning bypass, non-uniform scale, singular fallback and empty selection also passed. See [per-view counts](../ref/plan_00025_bones_views.csv) and [work records](../ref/plan_00025_bones_work.csv).

**GPU time through projection, µs.** Each cell averages the forward and reverse medians. The first number is Vulkan and the second DX12. Includes mask reset and testing when active, skinning, clears and both Classic projection layers. See [both orders, controls, phase medians, serial latency and p95](../ref/plan_00025_bones_timing.csv).

| Scene | Posed | Five | Reduced | Ranges |
| --- | ---: | ---: | ---: | ---: |
| Torso | 15.0 / 8.2 | 29.0 / 17.7 | 29.1 / 18.1 | 27.4 / 15.1 |
| Torso and wide camera | 15.4 / 8.3 | 29.1 / 18.2 | 29.3 / 18.2 | 29.2 / 15.3 |
| Boots | 15.0 / 8.1 | 29.1 / 16.8 | 29.0 / 16.2 | 27.3 / 15.1 |
| Partial grid | 401.6 / 363.8 | 412.5 / 389.0 | 427.3 / 386.9 | 717.4 / 693.8 |
| Disjoint views | 184.0 / 294.6 | 203.9 / 290.7 | 204.2 / 291.3 | 316.0 / 483.7 |

- **Partial grid.** The reduced pass issued 31 jobs for 211 surviving draws. It still inspected 436,478 point records for skinning and the same count per projection layer. Ranges visited 407,909 per pass or layer, plus the ID lookups. These counts describe logical accesses. Physical memory traffic was not measured. Vulkan skinning saved about 1.7 µs, while masking took 12.1 µs and projection grew by about 18 µs. The slowdown held in both orders on both APIs.
- **Disjoint views.** Reduced saved 3.3 µs on DX12, but serial latency increased from 577 to 591 µs. Vulkan took 20.2 µs longer on the GPU. Neither close-up nor grid measurements justify adopting an extra pass.
- **Controls.** Whole character and full grid bypass reduced testing. Full-grid A/A medians differed by 254 µs on Vulkan and 314 µs on DX12 in forward order. Exclude those runs from performance conclusions. The [timing CSV](../ref/plan_00025_bones_timing.csv) retains them.
- **Changing inputs.** Reduced job construction took about 2.6 µs on the partial grid, measured separately. Refresh wrote 20,800 bytes, compared with 26,560 bytes of inputs for five. Partial-grid serial latency changed from 741 to 795 µs on DX12 and 848 to 783 µs on Vulkan. Queue writes precede GPU timestamps. The serial comparison includes encode, submit and synchronisation noise, so it cannot isolate transfer time.

**Reproduction · `6e6c6f3` plus 7B.** Follow [7A’s release and guard settings](#7a-results) with `profile_bone_culling` on the RTX 5070 Ti, driver 617.42. Both final pilots and all four measured runs recovered. Peak board memory above idle during measurement was 222 MiB on Vulkan and 455 MiB on DX12. See `target/compute-rasterisation/6e6c6f3/{pilot2,forward,reverse}-{vulkan,dx12}/`. Historical staged captures matched 23/23 retained hashes per backend by bytes only. Release library tests passed (208 passed, 133 ignored), workspace formatting passed and focused release Clippy retained the 45 existing warnings.

### 7C — Group nearby points within each bone

- [x] Build immutable clusters within one rigid bone. Start with 64 points, then compare 32 and 128 at the same point count. Record partially filled groups, bound sizes and metadata bytes per model. Share static data across instances.
- [x] Compare original order with a spatial order such as Morton order. Time reordering alone with rejection disabled, then enable cluster tests. Preserve the original point ID, character, layer and tie priority through an explicit remap. Keep the source model unchanged.
- [x] Compare a visibility bit per cluster with a compact list of surviving jobs. Try one workgroup per cluster first. Consider GPU-written dispatch counts only if empty workgroups are costly. Exercise empty lists, tails, page boundaries and capacity overflow.
- [x] Test a dense torso, thin limbs, scattered points, repeated models with independent poses and equal-depth points in different clusters. Include a fully visible grid where every cluster survives.

**Review before 7D** — Select the simplest full-detail strategy supported by the timings. Record the point distribution, survivor fraction, list traffic and worst regression. Carry the unculled control forward even if no cluster size wins.

#### 7C results

**Review decision · Carry 7A’s posed character boxes into 7D.** Keep the unculled control. None of the cluster sizes earned back its projection cost on the partial grid or disjoint cameras. Keep clusters available for the opaque wall experiment where one occluder could hide much more of a model. Defer GPU-written dispatch counts. Even the compact list with zero empty groups and its preparation excluded was slower on the grids. [Plan 38](plan_00038_subgroup_and_wave_research.md#stage-2--revisit-projection-and-culling) records the deferred trial with contiguous projection and wave operations.

**Method.** The [layout](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/clusters/layout.rs) partitions each rigid bone in source order or in stable Morton order using nine bits per axis. Instances sharing a source range reuse its immutable boxes, spans and local IDs. Poses and skin destinations stay independent. The [replay](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/clusters.rs) tests 64, 32 and 128 points per group. For each width and order, run all groups first. Then test boxes against the remaining planes on the CPU with 7B’s near plane, outline shift and padding. Compare a packed visibility bit per job with a compact CPU list that launches only survivors. The [shader](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/clusters.wesl) skins the union and writes both projection layers at their original point ranks.

**Static cost for 274 models and 577,013 points.** Includes 4 bytes per local ID, 8 per span and 32 per CPU box. Excludes allocator overhead and per-instance work. Diagonals are means in model units. See [layout data](../ref/plan_00025_clusters_layout.csv).

| Width | Clusters | Short groups | Mean diagonal, source → Morton | Static MB | Per model, bytes |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 11,271 | 4,591 | 11.18 → 10.41 | 2.76 | 2,172–28,016 |
| 32 | 20,300 | 4,524 | 10.08 → 8.53 | 3.12 | 2,292–31,696 |
| 128 | 7,013 | 4,608 | 11.79 → 11.40 | 2.59 | 2,148–26,176 |

**GPU time through projection, µs.** Source order with 64-point groups. Each cell gives Vulkan / DX12. Average of forward and reverse medians except for the full grid, where the forward A/A controls differed by 813 µs on Vulkan and 307 µs on DX12. Use the reverse run alone for that row. [Timing data](../ref/plan_00025_clusters_timing.csv) retains both directions, serial latency, phase timings and every size and ordering.

| Scene | Points retained | 7A | Grouped, no rejection | Mask | Compact |
| --- | ---: | ---: | ---: | ---: | ---: |
| Torso | 1,149 / 1,923 (59.8%) | 15.0 / 8.5 | 13.5 / 6.5 | 18.2 / 8.3 | 17.8 / 8.2 |
| Boots | 335 / 1,923 (17.4%) | 14.7 / 8.3 | 13.3 / 6.4 | 18.0 / 8.4 | 17.6 / 8.2 |
| Full grid | 577,013 / 577,013 (100.0%) | 473.1 / 411.5 | 587.3 / 521.1 | 647.9 / 612.1 | 603.1 / 567.2 |
| Partial grid | 405,531 / 436,478 (92.9%) | 379.2 / 363.7 | 474.5 / 447.6 | 500.5 / 458.4 | 458.8 / 430.0 |
| Disjoint views | 154,472 / 172,489 (89.6%) | 184.2 / 292.7 | 216.3 / 346.7 | 222.4 / 358.5 | 213.2 / 335.7 |

- **Partial grid.** The compact list kept 7,961 of 8,558 clusters. Morton kept 7,958, saving just 62 more points. With source order, Vulkan skinning fell from 18.2 to 15.8 µs while projection rose from 360.4 to 445.3 µs. DX12 skinning fell from 13.2 to 10.3 µs while projection rose from 350.0 to 419.7 µs. The no-rejection control shows the overhead was already present with grouping, extra lookups and changed workgroup scheduling.
- **List costs.** For that view the skin and projection lists together occupied 127,376 bytes compact or 139,068 bytes masked, with one projection job shared by both layers. Median CPU construction across runs took 51.6 and 59.6 µs respectively (200 builds per run). Inputs were resident during GPU and serial timings. Live uploads and rebuilding bind groups would cost extra. See [work counts and preparation time](../ref/plan_00025_clusters_work.csv).
- **Close views.** Grouping alone improved the small GPU intervals. With rejection enabled, skipped ranks require cleared projection records. Even skipping 82.6% of boots transforms did not produce a consistent benefit across both backends.
- **Worst regressions.** Excluding the unstable 64-point full-grid pair, the largest increases over the matching 7A medians were 37.8% on Vulkan (partial, 128-point Morton mask) and 55.1% on DX12 (full, 128-point source mask). The full grid kept every cluster at every width.

**Correctness.** All [fixtures](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/clusters/fixtures.rs) matched the same-backend unculled projection records byte for byte, including rank, depth, coverage, colour and layer. Checked retained and cleared centres separately. The synthetic fixture crosses index 65,535, puts equal-depth colours in separate source groups, exercises tails and a thin limb, and reuses one model with independent poses and two cameras. An empty view issued no skin jobs. The capacity test accepts the exact limit and rejects one group beyond it, selecting the posed fallback in the harness. Final raster and composition remain outside these timings.

**Reproduction · `f99d999` plus 7C.** Follow [7A’s release and guard settings](#7a-results) with `profile_cluster_culling`. Both pilots and all four measured runs recovered on the RTX 5070 Ti. Peak measured growth above idle was 325 MiB on Vulkan and 567 MiB on DX12. Logs live under `target/compute-rasterisation/f99d999/`. The historical 6C staged captures matched all 23 manifest cases per backend with declared settings and four source hashes (`experiments/compute-rasterisation/f99d999/hash-*.json`). Fresh projection checks establish 7C parity separately. Release library tests passed (210 active, 134 ignored), workspace formatting passed and focused release Clippy retained 45 existing warnings.

### 7D — Test hierarchical depth rejection

- [x] Use a controlled, current-frame opaque depth fixture. Compare frustum tests alone, rejection after projection per sample, then rejection before skinning by character, bone or cluster. Use the [coarse visibility rules](#coarse-visibility-and-atomic-contention) and charge pyramid construction and synchronisation to the method.
- [x] For reverse-Z, reduce with the minimum across all four samples and child cells, including uncovered samples. Test every cell touched by the expanded bound. Reject only if its nearest possible depth is strictly behind the conservative limit everywhere. Keep ties, near-plane crossings, gaps and uncertain bounds.
- [x] Exclude fading and transparent surfaces from opaque occluders. Resolve each character independently so a foreground ghost can reveal a second ghost. A zero-alpha winner still hides deeper points of its own character.
- [x] Test solid walls, corners, a one-sample gap, an outline peeking through a doorway, a moving blocker and a paused character revealed in only one view. Check the first exposed frame and compare with an unobstructed grid.

**Review** — Separate savings from early rejection and the cost of acquiring depth. Record which level, if any, justifies a live integration trial in Stage 9.5.

#### 7D results

**Review decision · Retain 7A and the exact per-sample depth test.** Keep the two-level character test as an opt-in [Stage 9.5](#95--cull-whole-characters-and-clusters-before-skinning) trial for scenes with substantial opaque cover and directly readable scene depth. Skip pyramid construction for the normal clear background. Defer finer rejection by bone or cluster. There is no measured threshold yet for switching paths dynamically.

**Method.** Use the [standalone 7D harness](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/depth.rs) after 7A’s CPU frustum selection. Each selected character supplies one 24-byte query per view. Project all eight corners of its padded posed box, extend the screen rectangle by one pixel and move its nearest reverse depth eight float steps towards the camera as a safety margin. Keep uncertain and near-plane-crossing boxes. The Classic outline can only move depth farther away.

The [compute shader](../../../crates/bevy_voxel_anim/src/render/test_support/culling/depth.wesl) takes four opaque samples per pixel from the current frame. A cell’s guarantee is the minimum of every in-view sample, including zero for holes. Each query requires a strictly greater guarantee in **every** touched cell before rejection. Clear the masks each frame. Skin the union and project each camera’s survivors separately. The same 7A draw list is still submitted, so a completely hidden grid retains dispatch and clearing costs.

| Variant | Measured work |
| --- | --- |
| Frustum | 7A plus coverage counting without reading scene depth. Useful only as a cost control behind blockers. |
| Post | Same work with an exact depth test per covered sample. This is the reference for early rejection. |
| Fine | Reduce 8 × 8 pixel cells, test whole characters before skinning, then apply Post to survivors. |
| Hierarchy | Also reduce 4 × 4 child cells. Use 32 × 32 pixel cells for bounds wider or taller than 64 px and 8 × 8 cells otherwise. Keep ambiguous draws. |
| Copy | Fine preceded by a device-local copy of the full four-sample depth buffer. This isolates a possible staging cost. |

**1080p GPU time in µs, Vulkan / DX12.** Average of forward and reverse medians through per-rank coverage counting. Includes reductions, mask reset, queries, dependent passes, skinning and projection. The final column counts characters surviving the hierarchy relative to 7A. [All timings](../ref/plan_00025_depth_timing.csv) include separate phase samples, serial latency, p95, repeated controls, dispatch counts and resident payloads.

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

**Correctness.** The [CPU audit](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/depth/audit.rs) scans original samples over the expanded cells independently. Every camera mask, shared union, retained centre, retained projection record and per-rank passing sample count matched the same-backend control. Every skipped rank had zero passing samples. [Work counts](../ref/plan_00025_depth_work.csv) report the union and individual views. [Sample counts](../ref/plan_00025_depth_samples.csv) include separate main and outline winners per character.

The [fixtures](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/depth/fixtures.rs) preserved 1,600 equal-depth main samples and 100 outline-only doorway samples. A single clear sample let both layers compete. On two successive close/reveal cycles the paused character reappeared immediately in just the second camera using the same allocations. Odd edges, the near plane and missing bounds were also checked. Only opaque fixture data enters the pyramid. A CPU check of two overlapping character surfaces at the centre sample verified that a zero-alpha front winner exposes the second character while hiding its own interior. This is a focused composition check. The [Stage 7 handover](#stage-7-verification-results) adds full-image GPU comparisons.

**Reproduction · `d9fad86` plus 7D.** Follow [7A’s release and guard settings](#7a-results) with `profile_depth_rejection`. Both final pilots and all four measured runs recovered on the RTX 5070 Ti. Peak measured growth was 221 MiB on Vulkan and 437 MiB on DX12. See `target/compute-rasterisation/d9fad86/{pilot,forward,reverse}-{vulkan,dx12}/`. The 6C staged archives matched all 23 historical cases per backend with declared settings and source hashes (`experiments/compute-rasterisation/d9fad86/hash-*.json`). Fresh checks above cover 7D separately. Release library tests passed (213 active, 135 ignored), workspace formatting passed and focused release Clippy retained 45 existing warnings.

### 7E — Explore distance-based reduction

**Deferred, reduced detail.** Keep this branch outside full-quality acceptance and the [Stage 8 scale target](#stage-8--scale-to-millions-of-points).

- [ ] Only pursue if distant points remain expensive after exact culling. Compare full detail with a deterministic subset or cluster representatives chosen from projected footprint. Keep source IDs stable across frames.
- [ ] Sweep distance in both directions. Inspect silhouette loss, internal outlines, thin limbs, fades, popping and shimmer. Try hysteresis only if transitions require it.
- [ ] Report quality loss, retained points, frame time and memory separately. Preserve the full-detail control for close views, captures and regressions.

### Stage 7 verification and handover

- [x] **Correctness.** Follow the [capture hash workflow](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) and [6C comparisons](#6c-results) on Vulkan and DX12. For 7A–7D require identical visible coverage, original winner IDs, layers, depth bits and resolved RGBA against the same-backend control. For 7D compare after applying the same opaque depth to both sides. Investigate any mismatch before timing.
- [x] **Work.** Count eligible, tested, rejected, actually skinned, projected, rasterised and contributing points. Separate unique winning points from winning samples, per-view counts from shared work and main from outline. Record dispatches, mask and list bytes, retained capacity and peak VRAM.
- [x] **Cost.** Use [supervised release runs](../../skills/benchmark-lab-bench/SKILL.md) with staged repeats, warmed forward and reverse comparisons and separate first-frame reveals. Report GPU pass times, frame median and p95, variability and total cost including bounds, scans, uploads and barriers. Keep counters outside timings. Report grid projection separately until full composition is measured.
- [x] **Stage 8 handover.** Record the selected levels, fallback, measured crossover where supported, and worst all-visible overhead. Carry an unculled full-detail baseline into scaling. Recheck with a few dense models and many independently posed characters.

#### Stage 7 verification results

**Reference integrity.** The 6C staged manifests matched 23/23 saved cases on each backend by bytes, declared settings and input hashes. See `experiments/compute-rasterisation/8866870/hash-{vulkan,dx12}.json`. These are checks on the historical inputs. The comparisons below used fresh controls.

**Full-image check.** The [standalone verification](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify.rs) plays two independent poses of `soldier_cowboy_pink` running, one source of 1,923 points with two separate centre ranges. At 320 × 320, Classic 4× MSAA, compare each 8-byte winner on **both** character surfaces before blending. A zero owner means uncovered. Other owners encode the original point and layer. Depth is compared bit for bit. Then compare all four linear premultiplied float channels per pixel at 60% and 80% character opacity.

- Each backend passed all **36 comparisons** against its own unculled staged control. Compare posed CPU boxes, the clip sphere, GPU character masks, reduced-plane bone lanes, 64-point Morton lists and the 8/32-pixel depth hierarchy. Cover overlap, a cropped actor, an off-screen actor, an opaque wall, a doorway with one clear sample per pixel and a changed pose on reveal.
- The depth input is identical for all paths. Reject the closest winner if strictly behind opaque reverse Z. Every deeper point of that same character would fail too. Equal depth survives. Only the hierarchy can also reject a whole occluded character before skinning.
- These checks extend the [7A](#7a-results)–[7D](#7d-results) projection and coverage audits with a bounded pair of complete surfaces. The 274-character results still stop at projection or sample counting. They cannot predict the cost of composing an entire grid.

**Work and capacity.** [Work counts](../ref/plan_00025_verification_work.csv) matched across backends and run orders, so each row appears once. Layer 0 is main and 1 is outline. `total_skinned_points` counts written centres across both poses after a clear. Each selected point projects once per layer in this single view. Nonempty records enter the raster bins. Count slot totals once across layers, since one point can win on both.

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

- [Per-run timings](../ref/plan_00025_verification_timing.csv) include GPU phases, encoding through synchronous app update, serial p95, dispatch counts and resident payload. Maximum A/A GPU median gaps were 1.0 / 1.8 µs (Vulkan / DX12). The hierarchy saved 1.5–1.9 / 27.0–30.5 µs of GPU time behind the wall. Serial medians changed from 425 to 443 / 554 to 580 µs averaged across orders. There was no consistent serial win. The open overlap cost an extra 24 / 17 µs on the GPU.
- The clock includes record copies into per-character bins, clears, scans, scatter, barriers, shading, packing, gathering and resolve. Both surfaces run even after rejection. The reduction shares the bin clock and mask work shares the gather clock. Serial latency includes the live rectangle upload. [CPU posed bounds and selection](../ref/plan_00025_verification_bounds.csv) took 0.16–0.24 µs separately. Pose generation, resource setup, static job uploads, readbacks and actual Bevy scene depth acquisition are outside the replay.
- [First reveal](../ref/plan_00025_verification_reveal.csv) after the doorway changed the first pose and restored full coverage. Posed selection took 0.48–0.67 / 0.72–0.78 ms serially. These are individual validation submissions with cleared centres and reused projection records, separate from the warmed statistics.

**Reproduction · `8866870` plus verification.** Use [7A’s release command and guard settings](#7a-results) with `profile_verify_culling` on the RTX 5070 Ti. Both final pilots and all four forward/reverse runs recovered. See `target/compute-rasterisation/8866870/{final-pilot,forward,reverse}-{vulkan,dx12}/`. Release library tests passed (214 active, 136 ignored). Workspace formatting passed. Focused release Clippy reported the existing 45 warnings.

#### Stage 8 handover

Carry **staged, full-detail skinning with CPU posed boxes** and the **unculled staged control**. Preserve separate surface winners and exact per-sample opaque depth where available. Keep fused A as the individual-view comparison. Keep uncertain bounds visible and fall back to full work when the selection data is unavailable. Defer 7E so distance-based quality changes cannot affect the scale comparison.

- On the [274-character grid](../ref/plan_00025_frustum.csv), 7A’s largest all-visible GPU median penalty in either order was 3.5 µs, within A/A variation. Include 13–15 µs for posed bounds and 0.6–3.8 µs for single-view selection when budgeting CPU time. Skipping 24.4% of points saved 19% / 11% through projection on Vulkan / DX12. Two disjoint cameras skinned their 172,489-point union once.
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

**Scope · `09fff42` plus 8A.** The [planner](../../../crates/bevy_voxel_anim/src/render/test_support/scale.rs) creates descriptors and estimates payloads. The [tests](../../../crates/bevy_voxel_anim/src/render/raster/tests/scale.rs) query the enabled device and exercise the limits. No million-point buffers were allocated or rendered. No performance tier is qualified.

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
| Flat bins | For maximum projected width `w` in pixels including the outline, allow up to `(ceil(w / 8) + 1)²` 4-byte tile IDs per rank, capped by the actor rectangle. Include cursor, header, scan sums and overflow status using [the existing layout](../../../crates/bevy_voxel_anim/src/render/test_support/tiling/compact.rs). |
| Surface storage | Each independent 8 × 8 tile costs 2,048 bytes at 4× MSAA with 8-byte winners. Allow a 16-byte directory entry per actor tile. Round a nominal cell outwards for arbitrary alignment and add the billboard radius on both sides. Clip to the viewport. |
| View and transfers | Four opaque depth samples and one linear RGBA32F output total 32 bytes per pixel. Include one 32 MiB upload and one 32 MiB validation chunk. |

This estimates a **proposed** tiled implementation. Stage 7’s pair harness additionally holds copied records, diagnostic keys, colours and expanded hits. Reusing it unchanged would exceed the estimate. Device allocation granularity, staging overlap beyond the two chunks, driver, pipelines, scene rendering and general multi-surface sorting are outside the payload. Variable overlap and limb movement can exceed the nominal cell. Preflight actual padded rectangles and list occupancy before use. Repage or reject an oversized case without dropping points.

**Device limits.** Both enabled devices on the RTX 5070 Ti reported a 2,147,483,644-byte storage binding and 65,535 workgroups per dimension. The maximum buffer size was 1 TiB on Vulkan and 2 GiB minus one byte on DX12. Both enabled 1,024 invocations per workgroup, enough for the 256-lane scan. The shader uses 1 KiB of scan scratch against 48 / 32 KiB available.

- A single flat count or scatter dispatch at 128 lanes covers at most 8,388,480 ranks, **4,194,240 two-layer points**. The 5 million tier already needs paging if all ranks share a single dispatch. Per-character projection uses a separate dispatch for each actor. Skinning uses one workgroup per actor. Even 100 million points in the small layout need only 50,000 jobs.
- A global 32-bit owner can encode all six tiers. At 100 million points there are 200 million ranks, but one 4.8 GB candidate binding would fail. Keep page-local indices and stable global actor and source IDs. Retaining winners across pages requires access to the correct source colour after bins are reused.
- Stage 7’s sample-linear pack/unpack would launch 64,800 groups at 1080p and 259,200 at 4K. Use direct compact writes as in [the narrow variant](../../../crates/bevy_animated_pointclouds/src/shaders/raster/compact.wesl) and 2D or chunked sample traversal. The 4K **pixel** resolve alone fits at 64,800 groups.

**Estimated payload in MiB.** The [108 scenarios](../ref/plan_00025_scale_estimates.csv) agreed on both backends. These rows use unique source data, independent poses, one 1080p view and footprints up to 8 px. The last column uses 4K and 16 px. Cells in the layout are padded independently, so smaller actors pay more for boundary tiles.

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

**Storage verified · `d38e53c` plus 8B.1.** The [standalone page](../../../crates/bevy_voxel_anim/src/render/test_support/scale/atlas.rs) takes a clipped half-open rectangle and a stable slot for each actor. The directory uses **32 bytes per actor**. One rectangle describes a contiguous run of tiles, including any empty tiles inside it. The 8A forecast allowed 16 bytes per tile. Charge the actual directory size in 8B.2, especially for single-tile actors.

- The [shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/atlas.wesl) counts and scatters main and outline ranks separately for each actor. One checked scan spans the page. Each 8 × 8 tile holds 256 samples at 8 bytes each. Four samples are adjacent per pixel. The directory identifies the actor, while the owner encodes its local point and layer. Owner zero and depth −1 mark empty samples.
- Count and scatter use one dispatch row per actor. Shading uses four Z slices per actor. The largest rectangle and point count in a page determine the dispatch extent. Smaller actors return early. The 65,535 group limit allows at most 16,383 actors per page before other limits. The planned one-million-point page contains at most 500 actors under the current fixtures. Track wasted lanes for mixed sizes.
- The [GPU checks](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/tests.rs) used synthetic projected candidates in a 319 × 317 view. The overlapping pair occupied **eight tiles, 16 KiB of winners and 64 bytes of directory**. Both actors retained independent owners at pixel (16, 16). Exact opaque depth ties survived, a closer blocker won, and equal-depth candidates kept the later original rank. The bottom-right partial tile retained exactly the two covered samples. Repeated work reproduced the same winners.
- Eight list entries fit exactly. Seven returned capacity status 2. A footprint leaving its allocated tiles returned status 3. Both failures invalidated the page and wrote empty winners. Reusing the allocation with no coverage cleared status and retained no stale samples. The caller must check status before publishing.
- **Reproduce** with [7A’s release build](#7a-results) and `verify_actor_tiles` under the supervisor on Vulkan and DX12 with `--peak-mib 2048 --resize-mib 0 --reserve-mib 2048 --deadline 300`. Both guards recovered on the RTX 5070 Ti. Whole-board growth including device setup was 219 / 182 MiB. Logs are in `target/compute-rasterisation/d38e53c/storage-{vulkan,dx12}/`. Release library tests passed (218 active, 138 ignored), workspace formatting passed and focused Clippy retained 45 existing warnings.

**Review before 8B.2.** This check starts at projected records and ends at depth and owner. Next derive conservative rectangles from posed actors, force overlapping actors onto different pages, and compare full sample surfaces and final colours with the Stage 7 pair. Keep the dense control and production renderer unchanged.

#### 8B.2 — Verify composition across pages

- [x] Connect the staged projection and the tiled winners to the [Stage 7 verification pair](#stage-7-verification-results) at 320 × 320. Compare a single page and a forced page split. Retain the first actor’s surface while reusing scratch for the second.
- [x] Compare original point and layer, sample coverage, exact depth and resolved linear RGBA against the unpaged same-backend control. Include mixed opacity, exact ties, distinct colours, opaque blockers, edge crops and reveal.
- [x] Exercise a partial final page and insufficient capacity. Verify clean rejection or retry before publishing results. Follow the [capture hash workflow](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) before regenerating references.

##### 8B.2 results

**Verified · `8148abe` plus 8B.2.** The [pair test](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/paged.rs) reuses Stage 7’s six running cowboy scenes and adds three coincident, differently coloured points across two actors. Both layouts matched the unculled dense control on Vulkan and DX12. All **28 comparisons** matched every sample’s coverage, original point, layer and reverse-Z bits, plus every resolved linear RGBA byte at 320 × 320, 4× MSAA. The outside case omits actor zero and preserves the second slot.

- **Reuse.** The overlapping pair kept 2,840,640 bytes across either layout, including two 32-byte directory rows. Splitting reduced projected scratch from 184,608 to 92,304 bytes. The test clears both centres and records before gathering colours from the original points. Forcing one list entry on the second page returned status 2. Retrying with the first page retained restored the exact result.
- **Ties.** Two coincident points in the first actor left the later green point visible. The short final page took one point from a non-zero source offset. Blue over green produced premultiplied (0, 0.12, 0.8, 0.92) at the centre with opacities 0.6 and 0.8. The crops, opaque wall, partially covered doorway and reveal all matched.
- **DX12 finding.** An initial shader that also blended inline matched the control on Vulkan. On DX12 both page layouts agreed with each other, but differed from the control by up to 0.000000179 in a linear channel. The [verification shader](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/test_support/culling/paged.wesl) now gathers hits from tiles for the unchanged Stage 7 blend. No tolerance was added. Recheck rounding if fusing these steps. The dense hit and audit buffers (18.75 MiB combined) and synchronous page checks are verification costs. Keep them out of throughput runs.
- **Evidence.** All 23 retained 6C hashes matched on each backend before testing. Stage 7 had no saved pair captures. Both variants matched all seven fresh controls on each backend. The controls also matched the original diagnostic runs. Manifests and settings are in `experiments/compute-rasterisation/8148abe/`. Use [7A’s release build](#7a-results), set `RWR_PAIR_DIR` to a fresh capture directory and supervise `verify_paged_pair` with the [8B.1 limits](#8b1-results). Whole-board growth including setup was 221 MiB on Vulkan and 183 MiB on DX12. Both guards recovered on the RTX 5070 Ti. Logs are in `target/compute-rasterisation/8148abe/verified-{vulkan,dx12}/`. Release library tests passed (219 active, 139 ignored), formatting passed and focused Clippy retained 45 existing warnings.

**Review before 8B.3.** Decide whether to carry the tiled layout into matched workload generation. No million-point timing or production change here.

#### 8B.3 — Generate and animate matched workloads

- [x] Populate the [8A descriptors](#8a-results) with complete point data. Compare five dense actors and 500 smaller actors at equal point count and comparable coverage. Include unique geometry, repeated geometry with independent clip phases, synchronised playback and a vanilla reference.
- [x] Use [Plan 18’s pose workloads](plan_00018_voxel_rendering.md#establish-the-cpu-reference). Record the evaluator, actual projected widths, changing bounds, retained tile counts and overlap. Preflight measured capacities and transient allocations before admitting the next case.

##### 8B.3 results

**CPU preflight · `8af21a0` plus 8B.3.** The [fixture generator](../../../crates/bevy_voxel_anim/src/render/test_support/scale/fixture.rs) materialises the 8A ranges, packs the source points and builds one skin job per actor. All 52 [measurement rows](../ref/plan_00025_scale_workloads.csv) reproduced exactly. Each synthetic view retained **1,000,000 point instances**. The separate vanilla control retained the pink cowboy’s 1,923 original points.

- **Motion.** The serial CPU `PoseSampler` uses default local transport (150°–175°) and reuses guides. Sample four quarter cycles of vanilla `running` (0.9 clip seconds at 1.6×). Independent clocks are evenly spaced over the loop. All 5 or 500 pose tables were distinct at every sample. Synchronised jobs share one pose. Keep a single clip and speed here to isolate pose count. The broader mixed-clip and speed study stays in Plan 18.
- **Geometry.** The cowboy uses unmodified skin matrices. Synthetic horizontal bands follow the same 17 bones with 1% of each rotation and 1.5% of its translation to keep the lattice inside its cells. Account for this extra remapping separately when timing. Unique sources shift selected depth columns by one unit and vary colours. Shared and synchronised cases reuse one source.
- **Matching.** The first 45° camera produced about 51% versus 57% coverage with unintended overlap over 16% of the small-actor viewport. Both layouts now use identical rest XY centres with four vacant coordinates between cells. Use a fixed 4.5° vertical field of view at Z = 5,500 looking at the origin, 1920 × 1080, Classic 4× MSAA. The [CPU checks](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/preflight.rs) project both layers at 1/256 px precision and count the union of the outer footprints at the four sample positions.

| Nominal layout | View samples covered | Retained 8 × 8 tiles | Estimated GPU payload |
| --- | ---: | ---: | ---: |
| 5 × 200,000 | 35.36–35.43% | 16,725–16,875 | 253.2–259.6 MiB |
| 500 × 2,000 | 35.15–35.66% | 21,152–21,280 | 260.6–268.91 MiB |

No nominal sample belonged to multiple actors. Paired coverage differences stayed below 0.0524 percentage points for shared sources, 0.0295 for unique and 0.2331 for synchronised playback. All five dense pixel rectangles changed during the sampled loop. In the small layout 483 shared, 408 unique and all 500 synchronised rectangles changed. Pixel rounding can leave a moving actor’s rectangle unchanged.

**Overlap control.** Move the second actor 60% towards the first and 2 units forwards. The area covered by multiple actors was 4.18–4.22% of all samples for dense actors and about 0.038% for small actors. Compare this change **within each layout**. Overlapping one pair affects very different fractions of the two populations.

**Capacity.** Synthetic widths spanned 3.74–4.76 px, including outlines. Both layers used 4.65–4.69 million of the 8 million reserved tile references. Each sampled configuration fit one page with 128 MiB per binding. The [page estimate](../../../crates/bevy_voxel_anim/src/render/test_support/scale/atlas.rs) charges actual directories and padded tiles, source, poses, jobs, draw parameters, centres, candidates, scan scratch, full list capacity, depth, linear output and two 32 MiB transfer allowances. A one-byte budget deficit fails. These are payload estimates. Driver allocations, extra staging, compositor scratch and observed VRAM still need the GPU pilot.

**Reproduce** with [7A’s release build](#7a-results), set `RWR_DIR` and run the library test executable with `--ignored --nocapture --test-threads=1 verify_scale_workloads`. Logs are under `target/compute-rasterisation/8af21a0/{initial,matched,repeat}.log`. Release library tests passed (222 active, 140 ignored), workspace formatting passed and focused Clippy retained 45 existing warnings.

**Review before 8B.4.** Carry the matched camera and nominal fixtures forward. Recheck changing bounds, GPU list counts, widths and available memory before timing. Keep the 8B.2 dense verification bridge outside the throughput path. No GPU allocation or performance qualification in 8B.3.

#### 8B.4 — Measure one million points

- [x] Qualify a small supervised pilot on Vulkan and DX12. Check the four workload phases against projected records before timing.
- [x] Run matched Vulkan and DX12 release comparisons at 1080p with 4× MSAA. Keep all point data at full detail. Vary overlap separately and report any case outside the intended 8 px footprint.
- [x] Include changing job uploads, pose evaluation, view construction, selection, scans, barriers, rasterisation and composition. Separate CPU, GPU and end-to-end intervals. Use the [8F controls](#8f--verify-and-review) for repeats, verification and memory recovery.

##### 8B.4 results

**Scope · `3e21faf` plus 8B.4.** [Standalone release harness](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million.rs) on the RTX 5070 Ti, driver 617.42. Use the [8B.3 camera and poses](#8b3-results) at 1080p, 4× MSAA with Classic outlines and an empty opaque depth buffer. Each process runs one workload. All one million points survive CPU posed-box selection. The four quarter-cycle poses repeat in order. Bones and job addresses update every frame. Source data and the largest of the four page allocations stay resident.

- **Composition.** The CPU links actor tiles covering each screen tile. The [compute resolve](../../../crates/bevy_voxel_anim/src/render/test_support/scale/resolve.wesl) traverses the independent surfaces at each sample in reverse-Z order. Later actors win ties. Alternating 60% and 80% opacity exposes incorrect ordering. Extra layers require another list traversal. There is no full-screen hit buffer per actor. This is a single-page benchmark with shallow overlaps.
- **Verification.** The vanilla pilot and the dense shared and overlapping small unique trials ran on both backends first. During four warm-up frames the [independent check](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/check.rs) reads projected records in chunks of at most 24 MB, checks every footprint and tile reference count, then resolves all four samples of one pixel per tile from those records. Compare 32,400 pixels per frame with an absolute linear tolerance of 0.000001. Check every frame's page status after timing. Compare first-frame RGBA32F hashes within the same case and backend. This checks repeatability and sampled composition. Full-image parity with hardware rasterisation remains open.
- **Timing.** Per backend, three A/A pairs on the 500-actor shared workload, then three pairs per geometry and overlap setting in 5/500, 500/5, 5/500 order. Each child runs 12 warm-up, 36 total and 36 detailed frames with serial completion. GPU timestamps span skinning through resolve. Wall time starts before sampling and ends after the frame drains. CPU setup includes view construction, posed bounds, selection, list construction, upload calls, per-actor bindings and command encoding. It excludes the separately timed pose sampling and synthetic remapping. Phase medians are from the detailed replay and need not sum to the total.

**Results.** Pooled median / nearest-rank p95 in milliseconds across 108 total frames per row and backend. The [84 individual runs](../ref/plan_00025_million_points.csv) also record GPU phases, CPU intervals, VRAM and first-frame hashes. A/A is separate.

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

**Memory review.** Rechecked all 84 [individual results](../ref/plan_00025_million_points.csv) against the saved `matched-*/{result.json,check.json,stderr.log}` under `target/compute-rasterisation/3e21faf/`. The [grouped review](../ref/plan_00025_scale_review.csv) includes A/A controls separately. For memory, the table includes both series. The [before reading](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling.rs#L444) follows device and pipeline setup and precedes workload preparation. Subtract it from each process's sampled whole-board peak to estimate additional pressure.

| Backend | Actors | Runs | Charged payload (MiB) | Before minus idle, median (MiB) | Peak minus before, median (range) in MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 5 | 18 | 254.8–260.9 | 220 | 256 (256–256) |
| Vulkan | 500 | 24 | 262.0–270.2 | 219.5 | 258 (257–266) |
| DX12 | 5 | 18 | 254.8–260.9 | 182 | 256 (256–263) |
| DX12 | 500 | 24 | 262.0–270.2 | 182 | 256 (187–320) |

- The [8A forecast](../ref/plan_00025_scale_estimates.csv) charged 67.2 / 132.8 MiB of winners for 5 / 500 actors at 8 px. The actual projected rectangles at up to 4.758 px required 33.0 / 41.5–41.6 MiB. This accounts for most of the drop from 288.5–294.6 / 353.6–361.7 MiB. Every charged payload matched the maximum [8B.3 estimate](../ref/plan_00025_scale_workloads.csv) over four phases plus 32,400 four-byte screen tile heads, eight bytes per retained tile and 1 MiB for commands and audit.
- These deltas include driver allocations and other board activity. The estimate includes transfer and validation allowances that may never be resident together. In DX12 runs 43, 50 and 68 the peak deltas were 320, 319 and 187 MiB. The board still differed from the before reading by +64, +61 and −70 MiB after the workload. The cause is unresolved. Budget for startup and transient overhead separately. All runs recovered under supervision.

**Timing review.** The grouped CSV gives median and nearest-rank p95 for every workload, including all overlap controls. Pool the 36 total frames per run within each backend, series and workload. Phase timings use the detailed replay. Median span is the largest minus smallest run median within that group. The ranges below cover the six A/B workloads per row, in milliseconds.

| Backend | Actors | CPU setup median | GPU projection median | GPU tile shading median | Wall p95 | Largest wall median span |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 5 | 0.18–0.20 | 0.063–0.064 | 2.62–2.68 | 5.86–7.31 | 0.68 |
| Vulkan | 500 | 2.32–2.38 | 0.97–1.13 | 2.79–3.01 | 10.25–11.78 | 2.71 |
| DX12 | 5 | 0.28–0.34 | 0.057–0.060 | 2.90–3.09 | 5.99–7.54 | 0.73 |
| DX12 | 500 | 5.74–6.13 | 0.90–0.95 | 2.98–3.21 | 14.80–16.97 | 2.79 |

Tile shading was the largest GPU phase throughout. With five actors, skinning was second at 0.53–0.59 ms. With 500 actors, projection took second place and CPU setup grew even for synchronised poses. The [projection loop](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling.rs#L335) creates a uniform and bind group per visible actor and dispatches each separately. Both Classic layers together require 15,630 versus 16,000 workgroups of 128 threads, just 2.4% more. The shared independent projection medians rose about 17× on Vulkan and 16× on DX12. This makes per-actor work worth isolating. The existing timings cannot separate binding creation, encoding and execution overhead.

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

[Individual runs](../ref/plan_00025_projection_setup.csv) cover three alternating shared independent pairs per backend, in 5/500, 500/5, 5/500 order. Each column pools 108 detailed frames. Times are medians unless marked p95 (nearest rank). The indented rows are inside projection. Each frame's six intervals sum exactly to setup. The 500-actor run medians ranged from 2.46–2.54 ms Vulkan and 5.96–6.03 ms DX12. The timers include CPU calls through encoder finish, excluding pose sampling, queue submission, GPU completion and later resource release. Per-call timers add overhead. Use these measurements to choose an experiment, then measure gains without tracing.

**Reproduce.** Follow [8B.4](#8b4-results) with the same release flags, RTX 5070 Ti, 1080p and 4× MSAA. Substitute [`profile_projection_setup`](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million.rs) for `profile_million_points`. Read the `setup_columns` and `setup` records after the run. The [projection timers](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling.rs) compile out of the ordinary comparison. Use `RWR_SCALE=Vanilla` for pilots, then `Dense-Shared` and `Many-Shared`. Raw logs are under `target/compute-rasterisation/a3031ab/`.

**Checks.** Both vanilla pilots, two ordinary 500-actor controls and all 12 diagnostic runs recovered under the 2,048 MiB peak and free-reserve guards. Peak board growth over idle reached 479 MiB Vulkan and 495 MiB DX12. All 16 frame-zero hashes, capacity records and four-phase verification counts matched 8B.4. Ordinary controls emitted no setup rows. The release library suite passed 223 tests with 142 ignored. Formatting passed and release Clippy retained the existing 45 warnings. The build used the [local ATL library](#35b-results).

**Next · 8B.6b.** Start with persistent, aligned uniform slots in one buffer and reusable bind groups pointing to each slot. Keep the shader and one dispatch per actor. Coalesce consecutive changed slots into uploads. Include a moving-camera case that rewrites all slots to expose upload costs. Compare against the original path before changing the shader layout or dispatch count.

##### 8B.6b results

**Approach · `14bff59` plus [persistent bindings](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/bindings.rs).** Keep the original shader, one view, one resident page and one dispatch per actor covering both layers. Both variants share draw construction and command encoding. The candidate gives each actor a fixed binding to its 208-byte uniform at a device-aligned offset. It compares the bytes on the CPU and uploads adjacent changed slots together. Bind groups and the buffer live for the run. Initial allocation and first upload occur before steady-state timing.

Both backends used 256-byte slots. The 500-actor buffer and its CPU copy each occupy 125 KiB. With rotating pose addresses and a fixed camera, projection needed just one initial write. Then moving one actor required 256 bytes per frame and translating the camera required 125 KiB per frame, each in one write. The separate pose, job and page uploads continue. The diagnostic confirmed zero new projection buffers and bind groups during the measured replay, with all 500 dispatches intact.

**Comparison.** [Individual results](../ref/plan_00025_projection_bindings.csv) on the RTX 5070 Ti at 1080p, 4× MSAA, shared geometry and independent poses. A creates fresh uniforms and bindings. B reuses both. Each entry shows A → B in ms. Pool 108 uninstrumented comparison frames per variant and case for medians and nearest-rank p95. The table covers the first series. The last column counts pairs with lower median wall time for B.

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

**Experiment · `1a03b35` plus [draw table](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/table.rs).** Compare three modes of the standalone one-page harness. The viewer and production renderer are unchanged.

| Mode | Draw data | Dispatches for 500 actors |
| --- | --- | ---: |
| P · `persistent` | [8B.6b](#8b6b-results) aligned uniforms, changed ranges only | 500 |
| T · `table` | Upload 500 contiguous 208-byte rows once per frame. Bind a constant first-row index for each dispatch | 500 |
| B · `batched` | Same 104,000-byte upload and [projection shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/compact.wesl). Bind the first row once and index by Z | 1 |

For the 500 × 2,000 case B dispatches **16 × 2 × 500** workgroups. For 5 × 200,000 it dispatches **1,563 × 2 × 5**. The X guard excludes spare lanes. Y selects main or outline. Each row carries its original source, centre and rank offsets so removing an actor leaves the remaining ownership and ties intact. Clear records when an actor drops out. An empty selection clears without dispatching. Unequal point counts and unsupported table dimensions fall back to fresh projection.

**Measurements.** [Individual runs](../ref/plan_00025_projection_batch.csv) in ms, shown as **P / T / B**. Each cell pools 108 samples per variant, using medians except for nearest-rank wall p95. GPU projection comes from the detailed replay. End-to-end wall time includes CPU work, submission and waiting for completion.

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

Based on `ec6b493`. The [scale harness](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier.rs) streams whole actors through one million points of scratch. Each page reuses centres, projected ranks, cursors, headers and tile lists. Copy its live 8-byte winners into the view-wide buffer before reuse. Resolve once with global actor indices, including ties across page boundaries.

- [x] Verify the four one-million-point pilots against the 8B.6c fixed-view hashes. All four animation phases matched per backend and layout.
- [x] Preflight five million points, then run both layouts at 1080p and 4K on Vulkan and DX12. All eight pilots recovered. Peak estimated payload was 676 MiB.
- [x] Check sample coverage and deliberate cross-page overlap separately from throughput.
- [x] Verify the five-million-point series before admitting ten million.

**Validation.** Count the union of all four sample lanes from the projected outline rectangles, which contain their mains. Count an overlap once per sample with two or more distinct actors. Independently check the footprint bounds of every main and outline and compare total tile references with the GPU scan. At the centre pixel of each 8 × 8 tile, reconstruct the four sample winners from the projected records and check the resolved pixel within 0.000001 per channel. Hash the complete RGBA32F output for all four phases. This tests the resolver independently of its bins and winners, but still relies on GPU projection.

In a separate five-million-point 1080p pilot, translate the first actor on page two over actor zero with an offset of (4, 0, 2). Both APIs passed the cross-page colour checks. The Vulkan poses shared 129,274–130,277 samples. Exclude this deliberate overlap from timings.

**Method.** Shared source with independent animation phases, 200,000 points per dense patch or 2,000 per small actor. Use persistent projection for dense actors and batched projection for many actors. Keep the 8B long lens at one million. Multiply the tangent of half the field of view by 2 and 2.8 as the patch grid grows to 10 and 14 columns. At 1920 × 1080 the points shrink. Scaling both viewport dimensions by the same factor instead preserves point size. The vacant tail changes, so constant projected width does not imply constant total coverage.

One process per API, layout and resolution. Use 12 warm-up, 36 wall and 36 phase frames per run. Start with three posed/posed pairs to measure variation. Alternate posed/all, all/posed and posed/all on the same resident buffers. Both paths still compute posed boxes for the tile directory. Only the frustum test changes and every actor must survive. Record the first frame after allocation separately from the first frame of each replay. The serial wall interval starts before pose sampling and ends after GPU completion. The detailed GPU replay times skinning, projection, binning, sample shading, saving winners and the final resolve. Inspect all four frame hashes during warm-up and every page status after each run.

**Results.** The RTX 5070 Ti verified ten million point instances on Vulkan and DX12. **One million was the largest tested tier below 16.67 ms p95.** Every five- and ten-million-point case missed that target. This standalone staged renderer uses 4× MSAA, Classic main and outline layers and an empty opaque background. It does not include viewer integration, presentation or unrelated scene work.

Wall time in ms, **median / nearest-rank p95** across 108 measured frames per column and row. Posed applies the CPU frustum test. All bypasses that test. Each actor has an independent pose. See the [scale measurements](../ref/plan_00025_scale.csv) for all 40 results including per-pair medians, timings by phase, allocations, measured growth and four image hashes per case.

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

**Question.** How much work can we avoid before selecting the visible surface of each character? In [8C](#8c-results) at `5e75113`, sample shading alone took 23.85–36.54 ms at ten million points with posed culling. Start with [`shade_actor_tiles`](../../../crates/bevy_animated_pointclouds/src/shaders/raster/atlas.wesl#L252).

At 1080p with 50 actors, 28,220,004 mean tile references × 64 pixels × 4 samples imply **7.22 billion candidate visits per frame**. About 3.96 million samples were covered, with no overlap between actors. At most that many distinct points could win in this view. A point can win multiple samples. Count distinct winners to measure actual self-occlusion. Measure speedups separately.

**Keep the comparison exact.** Preserve both layers for Classic. Compare other styles with their own references in [8D.3.6](#8d36--measure-main-only-rasterisation-and-outlines). Keep four fixed sample positions, half-open footprints, reverse Z including equality with opaque depth, and the original rank tie-break regardless of scatter order. Select a surface per actor per sample before compositing. A fading actor must leave the actor behind it available, including across page boundaries.

#### 8D.1 — Measure wasted work

- [x] In a diagnostic replay, count list lengths, candidate visits, footprint misses, covered samples rejected by opaque depth, losses to the current actor winner and winner updates. Split main and outline. Record the median, p95 and maximum list length, plus contention at busy samples.
- [x] Count distinct projected points, points covering any sample and final winning points using actor and original point ID across both layers. Separate zero coverage, opaque occlusion and self-occlusion by testing whether a point survives opaque depth anywhere before counting its final wins. An intermediate winner may lose later. Reconcile the final counts with the [8C coverage data](../ref/plan_00025_scale.csv).
- [x] Accumulate per tile or page and sum with 64-bit counters on the host. Keep instrumentation and readbacks outside timing. Compare dense and many-actor layouts at fixed resolution and fixed density. Include a sparse view, close-up, depth stack and cross-page overlap as separate controls.

##### 8D.1 results

**Method · `547ab36` plus diagnostics.** The [untimed replay](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/work.rs) reads the GPU’s actual tile headers, scattered IDs and winners while the 8C pilot still has the projected records for that page. For each actor tile, charge every list entry for all 256 sample visits. Enumerate just the covered lanes with the shader’s half-open fixed-point bounds, replay the original scatter order and compare every depth and owner against the GPU, including empty lanes. Sum on the CPU with 64-bit counters. These counts describe logical visits. Hardware loads and GPU time need separate measurements.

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

**Evidence.** The [96 diagnostic rows](../ref/plan_00025_sample_work.csv) separate main and outline, frame and backend. List percentiles include empty tiles in the actor rectangles. Contender percentiles exclude untouched samples. The table above averages per-frame list p95. For the cross-page pair the two independent surfaces both win in the shared area. Summed actor wins matched the screen union plus the doubly covered samples. This checks per-actor ownership before blending.

**Checks.** All 80 nominal images matched their own backend’s [8C hashes](../ref/plan_00025_scale.csv). The eight cross-page images matched the corresponding local 8C pilots. The replay agreed with every GPU depth and owner. Between APIs the total distinct winner counts differed by up to 51 points for the same case and phase. This does not bound the number of individual IDs that changed. All 24 supervised children recovered, with peak board usage 1,425 MiB above idle. The release suite passed 227 tests with 146 ignored. Formatting passed and release Clippy reported the existing 45 warnings.

**Reproduce.** Follow the [8C pilot setup](#8c-results) with `RWR_TIER_PILOT=1` and `RWR_SAMPLE_WORK=1` for `profile_tier`. Include the separate five-page overlap case. Run `verify_sample_work` under the same supervisor for the four isolated controls. Logs are under `target/compute-rasterisation/547ab36/`. The shader and timed path are unchanged.

**Next.** Try A first, then compare B independently. At 1080p, only about 2.6% of ten-million-point visits reached a covered sample. A can share candidate loads across four samples. B can avoid enumerating many misses but must handle busy samples efficiently. The close-up control covered 88.3% of its visits. Keep it as a counterexample before choosing either traversal. No timing gain is inferred from these counts.

#### 8D.2 — A · Traverse once per pixel

- [x] Assign one 8 × 8 workgroup per actor tile. Each thread loads each candidate once, computes an exact four-bit coverage mask and maintains four independent depth and priority pairs. Skip empty masks and preserve empty sample writes.
- [x] Compare with 8C. The 1080p example implies 1.81 billion list visits. Measure the cost of the extra live state, including register pressure or spills where observable. Retain four-sample output throughout.

##### 8D.2 results

**Method · `16d784a` plus A.** [One thread per pixel](../../../crates/bevy_animated_pointclouds/src/shaders/raster/atlas.wesl#L252) visits the actor list once and tests all four fixed sample locations against each footprint. It skips empty masks and compares covered lanes against their own depth and rank. The Z dispatch count falls to a quarter. The 50-actor 1080p example goes from 7.22 to 1.81 billion logical visits per frame. Sample positions, winner storage, both Classic layers and the final resolve stay unchanged. Neither traversal changes the viewer.

- [x] On Vulkan and DX12, compare `verify_actor_tiles` and `verify_sample_work` for both traversals. Check ties, opaque depth, partial tiles, stale slots, independent actors, close-ups and deep stacks.
- [x] Verify one and five million points against the [8C hashes](../ref/plan_00025_scale.csv) and 8D.1 replay, including separate five-page overlap pilots.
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

**Variation.** The [paired measurements](../ref/plan_00025_sample_traversal.csv) include both selection modes. For each metric, `base` is 8C, `pixel` is A and `noise` is the largest difference between repeated control medians in that configuration. `wins` counts faster paired medians and `above` counts gains exceeding that noise. Gains are percentages. Each metric improved in 119 of 120 pairs and cleared its own noise threshold in 117. The one slower pair was Vulkan with 500 actors and no frustum test. For five and ten million points, all 96 wall comparisons exceeded noise.

**Frame budget.** A improved nearest-rank p95 in 37 of 40 wall comparisons, 36 GPU comparisons and 35 shading comparisons. The three wall regressions were on Vulkan. At 1080p, 25 actors with culling rose from 21.94 to 32.26 ms and 2,500 without culling rose from 26.77 to 34.15 ms. At 5376 × 3024, 5,000 without culling rose from 51.79 to 52.47 ms. Shading p95 fell in all three separate phase replays. The cause of the spikes remains open. All eight one-million-point configurations met 16.67 ms wall p95, three of 16 at five million met it and none at ten million did.

**Checks.** All 1,440 warm-up hashes matched the backend-specific reference across 360 timed runs. All 46 supervised children recovered. Peak board growth above idle was 1,470 MiB. The release library suite passed 227 tests with 146 ignored. Formatting passed and release Clippy reported 45 existing warnings.

**Recommendation.** Carry A into the comparison with B. At ten million and 1080p with posed culling, shading still takes 9.89–12.92 ms. With 5,000 actors, CPU pose evaluation and setup also take about 9.7 ms combined. Keep those costs visible when assessing further GPU gains.

#### 8D.3 — B · Distribute candidates across threads

- [x] Start independently from 8C. Let one workgroup own the tile and distribute candidates across lanes. Clip each footprint to the tile, visit only touched pixels and test the exact samples. Publish winners once after synchronisation.
- [x] Budget 2 KiB for 256 eight-byte winners before any other workgroup storage. Test separate 32-bit depth and priority passes with a workgroup barrier between them. Probe packed 64-bit atomic maximum separately where supported in workgroup memory. [Stage 3.5](#35b-results) tested storage atomics. Check hot samples, partial tiles, ties and empty outputs.
- [x] Compare A, B and 8C on identical inputs. Include list building, initialisation, synchronisation and writeback. Report whether the preferred traversal changes with projected width or overlap.

##### 8D.3 results

**Method · `a233ac7` plus B.** [Candidate traversal](../../../crates/bevy_animated_pointclouds/src/shaders/raster/distribute.wesl) distributes consecutive list entries over 64 lanes. Each lane clips its rectangle to the tile and viewport and checks the four fixed sample offsets only in the touched pixels. After a barrier each lane writes four samples, including empty slots. Opaque depth can be checked once at writeback because a nearer opaque sample hides every candidate behind the nearest one.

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

**Evidence.** The [paired timings](../ref/plan_00025_candidate_traversal.csv) give wall, GPU and shading medians, nearest-rank p95 and three run medians. Compare each traversal to `pixel` (A). `repeat` is the second A measurement, `sample` is 8C. Noise is the largest absolute paired difference between A runs. Wins count lower medians and the two `above` counts require differences larger than noise. Across 40 nominal configurations packed B lowered median wall time in 33 and p95 in 32. All 2,520 warm-up hashes matched alongside the 176 pilot checks. All 48 supervised children recovered. Peak board growth was 1,480 MiB. Local evidence is in `target/compute-rasterisation/a233ac7/`. The release suite passed 228 tests with 146 ignored. Formatting passed and release Clippy reported 45 existing warnings.

**Decision · Packed B approved.** Use packed B as the small-footprint baseline on devices with 64-bit workgroup atomics. This decision applies to the standalone experiments. The viewer remains unchanged.

**Other recommendations.** Retain A as the portable and wider-footprint comparison and split B as a research control. Defer automatic switching until a camera sweep demonstrates a repeatable crossover.

#### 8D.3.5 — Profile binning and CPU poses

**Why now?** At `e0d501f`, [packed B](../ref/plan_00025_candidate_traversal.csv) made shading cheaper than binning on Vulkan in both ten-million-point 1080p layouts. The [fixture](../../../crates/bevy_voxel_anim/src/render/test_support/scale/fixture.rs) also does extra work for every synthetic pose. Separate these costs before choosing an optimisation.

| Actors | CPU pose | CPU setup | GPU skinning | GPU binning | GPU shading | Serial wall |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 50 | 0.05 ms | 1.03 ms | 5.55 ms | 3.96 ms | 2.55 ms | 14.57 ms |
| 5,000 | 5.30 ms | 3.94 ms | 0.23 ms | 4.18 ms | 2.86 ms | 18.29 ms |

Medians with posed culling. The layout also changes projection strategy. Compare each layout with itself. Keep the 50-actor skinning cost visible when prioritising work.

- [x] **CPU** — Split clip sampling and matrix construction from the fixture’s decomposition, SLERP and reconstruction. At 5,000 poses × 17 bones that is 85,000 extra conversions per frame. Time batches to limit instrumentation overhead. Separate draw preparation, bounds and selection, page planning, pose and job updates, uploads and encoding. Cross-check with real rigs.
- [x] **GPU** — Split the [binning interval](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas.rs) into clears, count, local scan, block totals, offset propagation and scatter. Sum across pages. Separately record references per layer, tile occupancy, repeated destinations and scratch bytes. Check that profiling does not perturb the ordinary wall replay.
- [x] **Compare** — Follow [8F](#8f--verify-and-review) on Vulkan and DX12. Reuse 8D.3’s small and wide footprints, both actor counts and the cross-page control. Report median and p95, including A/A variation, cold costs and memory. Preserve per-backend hashes, sample owners, depth, ties and overflow behaviour.

**CPU verification · `1d7524a` plus profiling changes.** The release test `verify_pose_batches` found byte-identical matrices for the pink cowboy and female agent running at four phases. For each rig it compared one unmodified pose and a 5,000-pose synthetic batch against the original interleaved loop.

**Review the profile.** If independent poses dominate CPU work, investigate [Bevy worker batches](plan_00018_voxel_rendering.md#establish-the-cpu-reference) separately. Freeze the CPU path for the outline comparison. Even if count or scatter dominates binning, run 8D.3.6 before optimising shared Classic references. Smaller tiles can increase binning cost even when shading gets cheaper.

##### 8D.3.5 results

**Scope.** Packed B with posed culling, two Classic layers, four samples and staged skinning on the RTX 5070 Ti. These are serial standalone stress tests. They exclude presentation, viewer systems and screen-space effects. Compare each layout with itself. Dense uses persistent projection and Many uses batched projection.

**Reproduce.** From `1d7524a` with these profiling changes, run `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe,bevy/statically-linked-dxc --lib`. Set `RWR_DIR` to the game root. Use the resulting test executable with `--ignored --nocapture --test-threads=1`. Run `verify_pose_batches` on the CPU and supervise each `profile_tier` child as in [8D.3](#8d3-results) with 2,048 MiB peak allowance and 2,048 MiB reserve.

- Use `RWR_SCALE=Dense` or `Many`, `RWR_PAGES=1`, `5` or `10`. Repeat the larger tiers with `RWR_FIXED_DENSITY=1` for 3840 × 2160 and 5376 × 3024. Also run `RWR_CROSS_PAGE=1` on five Dense pages at 1080p.
- Pilot each case with `RWR_TIER_PILOT=1`, `RWR_SAMPLE_WORK=1` and `RWR_TIER_ORDER=D`. Then unset the two diagnostic flags and time `RWR_TIER_ORDER=KKDDKKKKD` as repeat/K/D, D/K/repeat, repeat/K/D. Both K and D start with 12 warm-ups and 36 serial frames using the interleaved pose loop. Only D’s subsequent 36-frame breakdown separates the CPU batches and adds eight GPU timestamps per page. Read back outside timing.
- The [22 comparisons](../ref/plan_00025_binning_profile.csv) report medians and nearest-rank p95 across 108 frames per arm. K supplies ordinary wall, CPU and GPU totals. D supplies the substeps. Sum each interval across pages per frame before aggregating. `delta` is the median paired D minus K difference. `aa_max` is the largest absolute repeat versus K difference. `first` and `repeat_first` measure the first frame of the first trial and median first frame of subsequent trials, excluding device and pipeline setup.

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

**Question.** Can we make skinning large actors cheaper by giving the GPU more independent workgroups, while keeping small actors cheap? The [skinning shader](../../../crates/bevy_animated_pointclouds/src/skin_centres.wesl) assigns 128 threads to each job. The [tier harness](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier.rs) currently submits one job per actor on each million-point page.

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

**Method · `b659f12` with the standalone changes.** The [CPU job builder](../../../crates/bevy_voxel_anim/src/render/test_support/scale/chunks.rs) advances both offsets and preserves the remapped pose slot. Each page reuses a buffer sized for the largest job list in its comparison. One dispatch still skins a whole page. The actor rows, 128-thread production shader, posed culling, packed B traversal, two Classic layers and four samples stay fixed.

**Reproduce.** Follow the [8D.3.5 release and supervision instructions](#8d35-results) at 1920 × 1080. Restrict the benchmark processes to performance cores for all arms (Windows class 1 on this Core Ultra 7 265KF). Use the same Vulkan and DX12 pilots, flags, memory guards and timing phases. `K` is unsplit. Digits `1` through `5` mean 128, 512, 1,024, 2,048 and 4,096 points respectively.

| Points | Layout | Pilot order | Timed block |
| --- | --- | --- | --- |
| 1 M | Dense and Many | `K4` | `KK4` |
| 1 M | Dense and Many | `K1523` | `KK1523` |
| 5 M | Dense with cross-page overlap | `K4253` | Verification only |
| 10 M | Dense and Many | `K4253` | `KK4253` |

For the small-actor order check repeat ten Vulkan Many pages with `K54` and `KK54`. After enabling row reuse, repeat both ten-page layouts on both APIs with `K4` and `KK4`.

Set `RWR_TIER_ORDER` to the pilot order for parity. For timing, concatenate the timed block, its reverse and the forward block. The first K in the forward block measures repeat noise. Compare candidates to the other K in that block, reversing roles with the sequence. The [measurements](../ref/plan_00025_skinning_chunks.csv) give medians and nearest-rank p95 over 108 frames per arm. Gains are median paired control minus candidate times. Wins and losses count pairs outside the largest absolute K/K difference. CPU job preparation and queue writes are measured in the separate phase replay. The per-frame byte counts cover the active job rows, while both arms share the same buffer capacity.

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

[Plan 33](plan_00033_screen_space_outlines.md#stage-10-results) kept Classic because capturing, filtering and delivering contours cost more than removing the second hardware instance saved. [Stage 5](#stage-5-results) showed that compute-produced surfaces could feed the same contours. Measure the complete path now that per-character winners already exist. Keep this in the standalone experiment.

| Comparison order | Projected footprints per point | What it establishes |
| --- | ---: | --- |
| Classic | 2 | Existing fill and wider depth-biased outline compete for one winner per actor and sample. Keep the sharp-edge reference and fallback. |
| Main only | 1 | Diagnostic lower bound for this pipeline. No outlines or filter. |
| Standard | 1 | Depth-aware square internal lines and distance-scaled Euclidean silhouettes from the main surface. |
| Enhanced | 1 | Standard plus separately timed effects such as the half-resolution blurred glow or selection halo. |

- [x] **Freeze Classic.** Recheck the approved hashes on the chosen traversal. Hold camera, poses, 8 × 8 tiles, sample locations, actor order and opacity fixed. Record projection, count, scan, scatter, shading, winner storage, composition and peak memory.
- [x] **Remove the second candidate at source.** Project, allocate, bin and shade only the main footprint. Check dispatch sizes, page offsets, list capacity, overflow handling and original IDs. Verify one candidate per point before rejection. Compare with independent main-only winners, including depth, ties, clipped edges and empty lanes. Dropping outline winners after selection can leave holes where another main should win.
- [x] **Measure the available budget.** Compare Classic with bare main only. Report actual bytes, references, median and p95 GPU and wall times. The [8D.1 counts](../ref/plan_00025_sample_work.csv) suggest 28.22 million → 13.56 million references at 1080p with 50 actors and ten million points. Check that estimate. Four independent sample winners per covered actor pixel are still required.
- [x] **Restore outlines from main winners.** Reuse [Plan 33’s contour settings](plan_00033_screen_space_outlines.md#distance-scaling-results) for Standard, including 1.25–4 px exterior scaling. Then add Enhanced effects. Charge any surface conversion, neighbourhood padding across tiles and pages, filtering, scratch and delivery. Respect opaque scene depth and keep each contour with its owner through fades, overlap and composition before MSAA resolve. Check outline-only pixels outside the main coverage.
- [x] **Review matched images and motion.** Start with one character near and far, a small group at gameplay distance, crossed limbs, camera motion, mixed occlusion and two overlapping fades. Include changing widths, colours, selection and damage effects. Check internal separation, edge stability and transparent output. Use style-specific references for correctness and side-by-side comparisons for visual preference.
- [x] **Scale separately.** Record actual actor count, visible points, coverage, resolution and MSAA. Use full and partial LAB BENCH grids for repeatability and the 8C tiers for stress. Follow [8F](#8f--verify-and-review) on both backends. Report complete frame costs and the extra cost of each effect alongside the savings from removing the second footprint.

**Baseline measurements · `327b782` plus the standalone trial.** Both APIs matched the four approved Classic phases on the 1080p scale tiers and cross-page overlap. The unfiltered single layer matched an independent CPU comparison of all four sample winners in every actor tile. Both APIs passed the clipped, tie, empty and overflow controls. The one-million-point page dropped from 48 MB of records and 32 MB of list capacity to 24 MB and 16 MB. Winner storage was unchanged. With 50 actors and ten million points, four phases averaged 28,220,004 → 13,559,070 references. The unfiltered median wall interval fell from 9.25 to 5.61 ms on Vulkan and 10.17 to 6.01 ms on DX12.

**Actor-local contours.** Standard reads one MSAA lane at a time in 16 × 16 workgroups with a four-pixel border. It follows Plan 33’s square internal shells, 2.5-unit depth gap and Euclidean exterior shells. The outer width is a quarter of projected point width clamped to 1.25–4 px. Enhanced adds a half-resolution separable five-tap coverage blur. Each filter writes reverse depth and straight linear RGBA8 into the existing eight-byte saved slot. The subsequent per-sample resolve orders these by actor and depth, applies the actor fade and finally averages the four lanes. The filter replaces the page copy. Padded tiles and the extra 20 bytes per actor still count.

#### 8D.3.6 results

[Per-style timings, capacities and phase hashes](../ref/plan_00025_contour_trials.csv) cover the RTX 5070 Ti at 1920 × 1080, 4× MSAA, 8 × 8 tiles, posed bounds, packed B and 2,048-point jobs. These are standalone render intervals, including host setup, submission and drain. They exclude viewer presentation and UI. CPU setup includes pose time. The named GPU costs come from separate timestamp replays and their medians need not sum to the endpoint median.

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

**Visual review.** Open [the local comparison](../../../target/compute-rasterisation/327b782/review/index.html) beside its six folders. Each has four transparent frames per style. Compare the hat brim, cuff and legs near the camera, then the far silhouette against dark and light backgrounds. Standard holds a clearer edge at range. Classic retains a sharp close silhouette. Enhanced is conspicuous on the full grid, so reserve the blue glow for selected actors. The first pair was too far apart to exercise the overlap path. The corrected poses share 38,607–71,522 main samples. The two bodies remain distinguishable as opacity crosses over, with the red width pulse on one and selection on the other. No obvious tile break appeared in the inspected crops. These four phases cannot establish smoothness throughout playback.

**Limits and handover.** The half-resolution blur uses the nearest contributing depth for the halo. Treat mixed-depth glow edges as an approximation. These are isolated tests with no viewer or production changes. Release verification passed 232 tests with 147 ignored, formatting and the two supervised tile controls. Release Clippy completed with 45 existing warnings. Peak measured board growth in the timing series was 595 MiB. Scale, grid and cowboy runs used successive builds as the scene controls were added. The final build repeated the one-million-point Dense hashes for all four styles on both backends.

**Approved.** Use Standard as the primary one-footprint research path. Reserve Enhanced for selective effects and retain Classic as the fallback and sharpness reference. Defer shared Classic binning while investigating contour cost. The production renderer stays unchanged. A possible [stencil-assisted approximation](plan_00018_voxel_rendering.md#other-rendering-experiments) requires separate evidence.

#### 8D.3.7 — Restrict contour dispatch

The [current dispatch](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/contours.rs) uses the page’s maximum width and height for every actor and all four samples. Groups outside an actor’s rectangle return early. Inside that rectangle the [filter](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) loads a 24 × 24 neighbourhood to produce a 16 × 16 block, including where the actor has no visible surface.

The partial-grid Vulkan Standard pilot logged 8,832 of 50,888 allocated 8 × 8 actor tiles with at least one candidate in phase zero (`tiles` and `lists` in `real-pilot-vulkan-partial-main/stderr.log`). That is 17.4% occupancy **before** testing winners or accounting for neighbouring ink. Four tiles share an output block. Measure the skippable fraction over the full replay.

##### 8D.3.7A — Measure and reject empty blocks

- [x] Count issued groups, out-of-bounds returns, in-bounds groups with no nearby candidates, groups supporting only exterior effects and groups with main winners. Separate each actor and sample. Start with the partial grid and 5,000 actors. Keep the full grid, close cowboy and dense clouds as controls.
- [x] Try a conservative early return using existing tile-list counts. For each aligned 16 × 16 block check its 2 × 2 tiles plus a one-tile ring, clipped to that actor. Skip the filter only if every list is empty. All lanes must agree before any workgroup barrier. Clear skipped output or prevent the resolver from reading it. Charge the clearing or bookkeeping.
- [x] Match each style’s own hashes, including movement, fades, cross-page overlap, a single blocked sample and disappearing contours. Compare complete frame median and p95 on both APIs, including list construction, filtering, delivery and resolve.

**Implementation.** The pilot [classifies each group](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/blocks.rs) from existing header, winner and filtered readbacks. For each actor and MSAA lane, split the groups into five disjoint sets. The reported totals sum all actors and lanes across all pages.

| Category | Meaning |
| --- | --- |
| Outside | The page-wide dispatch exceeds this actor’s rectangle. Both variants already return here. |
| Skip | No candidates in the clipped 4 × 4 ring and interior. Assert no main winner or saved opacity. |
| Empty | Nearby candidates keep the group active, but the final block has no body or effect. |
| Effects only | No main winner in this lane of the block, but ink or glow reached it. |
| Body | At least one main winner, possibly with accompanying ink or glow. |

The [shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) checks up to 16 headers using four threads. A uniform workgroup decision protects the depth barriers. Skipped groups zero their own valid output lanes in place, so a re-used buffer cannot retain the previous frame’s outline. The check, synchronisation and writes are included in delivery time. This bounds the current four-pixel border. Revisit the ring before widening the kernel beyond one tile.

##### 8D.3.7A results

[Workgroup counts and timings](../ref/plan_00025_contour_dispatch.csv) · base `3a64a9f` plus the standalone trial. The dense and early-return variants use the same actor rectangles, eight-byte saved samples, list capacity, launch dimensions and 2,048-point skinning cap. The trial reuses existing GPU buffers. It still launches every group but can skip the neighbourhood filter.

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

**Checks and reproducibility.** Use the [8D.3.6 workload](#8d36-results) and [approved phase hashes](../ref/plan_00025_contour_trials.csv). Keep the same 1080p view, four samples, posed selection, packed B, P cores, release flags and serial supervisor limits on Vulkan and DX12. The `profile_tier` pilots use `RWR_TIER_ORDER=SsEe` with `RWR_TIER_PILOT=1` and `RWR_SAMPLE_WORK=1`. Uppercase is dense and lowercase enables the header check. Remove both pilot flags and time `SSsEEeeEEsSSSSsEEe` with `RWR_BIN_DETAIL=1`. Each of three blocks contains two dense controls and one trial per style. Compare the trial median against the mean of both control medians within that block and report the median paired change. A/A is the maximum absolute difference between control medians. Frame p95 pools 216 dense or 108 trial frames per style. Treat the grid replays and standalone serial timings as research evidence, independent of live viewer FPS.

The first ten-page pilot stopped on a host indexing error. The previous review fixture passed page zero’s draw slice to the global paint table. The harness now passes all draws alongside the shared camera and checks that the table covers every job. The supervisor confirmed recovery. All reported runs used the corrected executable. Logs under `target/compute-rasterisation/3a64a9f/run-*` and `test-wall-*`. Binary SHA-256 `1e2368d1f22fc6110b532c374ada3076615d5bacd59191751b053f8e747ed07e`.

**Verification.** All 1,584 comparisons matched the 144 reference entries by API, scene, style and phase. Both APIs agreed on the counts. The supervised `verify_actor_tiles` checks passed across a block boundary, with one blocked MSAA lane and after clearing every list while leaving stale winners and output in place. All 38 verification and comparison processes recovered. Peak observed board growth was 505 MiB. Release library tests passed 233 with 147 ignored. Formatting passed and release Clippy completed with 45 existing warnings.

**Approved before B** — Retain A as the comparison for sparse views and dense filtering for packed scenes. No automatic threshold yet. The partial grid only filters 20,596 of 243,072 issued groups (8.5%) after both early returns. Try B there first, then check the close cowboy and dense controls. Compare against both paths including list construction, indirect dispatch and stale-output handling. The 188,724 outside groups already return cheaply, so removing 77.6% of launches alone does not predict the saving.

##### 8D.3.7B — Compact dispatch if warranted

- [x] Build a compact list of active actor blocks from the same clipped neighbourhood as A. Generate indirect dispatch arguments on the GPU. Preserve all four samples, page offsets and existing winner and output allocation.
- [x] Check the GPU list against the CPU replay, including zero work, odd edges, disappearing contours, opaque walls, cross-page overlap and both styles’ phase hashes.
- [x] Compare dense, A and B on Vulkan and DX12. Include argument reset, list construction, clearing, filtering and resolve. Review the timing and extra scratch storage.

**Implementation.** The [builder](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) assigns one thread to each 16 × 16 block in the padded launch and checks the same actor-local ring as A. One atomic append stores the page-local actor index and two 16-bit block coordinates. The counter is also the indirect X dimension. Y supplies the four MSAA lanes. No CPU count readback is needed for dispatch.

The [page list](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/contours/active.rs) reserves eight bytes per tile of the largest page plus 12 argument bytes. One-tile actors bound the worst case. Check the sum of each actor’s rounded block count against the device dispatch limit before recording commands. Clear only this page’s saved range, including any blocks that disappeared, and reset the counter. Previous pages must survive for final composition.

Consider winner masks only if many nonempty lists produce no winners. Consider sparse storage separately if padded winner memory remains a concern.

##### 8D.3.7B results

**Follow-up.** [Plan 38, Checkpoint E](plan_00038_subgroup_and_wave_research.md#7c-whole-view-results) approved nearest-first Standard contours for standalone research. With that search, early rejection beat the compact queue on both grids. Keep the queue as a comparison. The results below describe the original search.

[Plan 38, 4A](plan_00038_subgroup_and_wave_research.md#4a-results--outline-queue) reproduced the partial-grid gain with one renderer resident. Reserving slots once per wave changed contour time by less than 2 µs across the five Standard scenes. Keep the individual append as the compact control.

[Full comparison](../ref/plan_00025_contour_compact.csv) · base `b710ca4` plus the standalone experiment. Dense launches the padded rectangle per actor and sample. A launches the same rectangle and skips filtering empty neighbourhoods. B builds the list once for four samples and launches only those contour groups that pass A’s test. B still dispatches the smaller list-building kernel over padded rectangles.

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

- [ ] **Deferred · Share Classic references if the fallback needs further work.** One list entry can still represent two coverage tests. Bin each point once per tile touched by either layer. In [8D.1](../ref/plan_00025_sample_work.csv), 50 actors at 1080p on Vulkan averaged 13.56 million main and 14.66 million outline references. If the outline contains the main, 28.22 million entries could fall to 14.66 million (48% fewer). Verify containment and handle absent, clipped or non-nested layers. Test both footprints with their original depths, colours and ranks. Charge extra shading work. Measure elapsed time separately from the reference count.
- [x] **Fuse projection and counting.** Count touched tiles while projected bounds are live. Keep a separate scatter after the checked scan. Measure saved reads and dispatches against occupancy, extra registers and contention.
  - [x] Compose the projection and actor tile routines in WESL for both persistent and batched inputs. Keep the split control.
  - [x] Check page resets, projected records, per-tile counts, sample winners and approved image hashes on both APIs.
  - [x] Compare projection plus binning and whole frames in supervised release runs.
  - [x] Recheck the one-million-point fixtures with both projection modes on identical data. Review before changing the baseline.
- [x] [Revisit fusion with point ranges and wave counting](plan_00038_subgroup_and_wave_research.md#4c-results--range-fusion). With direct scatter and wave totals fixed, fused cap 2 beat the fastest split path in all 24 moving-roster GPU pairs. Direct fusion was faster for close-ups. Use fused cap 2 for multi-actor experiments and fused direct for close-ups. Retain the split controls and portable fallback.
- [x] [Test automatic selection between fused counters](plan_00038_subgroup_and_wave_research.md#automatic-selection-with-fusion). Point-only won 64/64 GPU pairs against forced direct on the moving roster, grids and 1-Many, and 32/32 against forced grouping on the close-up. Approved the 32,768 visible-point threshold per page for fused experiments. Keep density-4 optional.
- [x] [Test adaptive grouped scatter with fusion](plan_00038_subgroup_and_wave_research.md#4d-results--fused-scatter). Following the counter beat direct scatter in 69/72 whole-GPU pairs on the moving roster, full grid and 1-Many. The nearby crowd favoured direct scatter. Approved adaptive scatter for the offset experiment.
- [x] **Reduce competing writes.** Adopt [Plan 38, Stage 3B](plan_00038_subgroup_and_wave_research.md#3b--first-writer-and-bounded-multi-round-grouping) for tile counters.
  - [x] [Measure wave agreement](plan_00038_subgroup_and_wave_research.md#3a-results--actual-wave-membership). First-writer grouping could avoid 51.35% of increments on a changing roster and 2.05% close up.
  - [x] [Replay caps 1–4](plan_00038_subgroup_and_wave_research.md#3b1-results--bounded-grouping-replay). Two rounds could avoid 74.96% of changing-roster increments, 36.74% on the partial grid and 3.69% near the cowboy. Measure GPU cost next.
  - [x] [Verify first-writer counting](plan_00038_subgroup_and_wave_research.md#3b2-results--first-writer-counting) in the standalone harness. All 112 page headers and 80 images matched direct counting on Vulkan and DX12.
  - [x] [Verify bounded counting](plan_00038_subgroup_and_wave_research.md#3b3-results--bounded-counting) with caps 2–4 and recheck cap 1. All 448 page comparisons and 320 images matched. Direct scatter remains in place.
  - [x] [Compare count kernels](plan_00038_subgroup_and_wave_research.md#3b4-results--count-timings) against direct writes on Vulkan and DX12. Two rounds helped the changing roster and full grid but cost more close up.
  - [x] Review whole-frame results before trying grouped scatter. Approved cap 2 with the portable fallback retained.
  - [x] [Compare two-round scatter](plan_00038_subgroup_and_wave_research.md#3b5-results--two-round-scatter) with direct scatter holding cap 2 counting fixed. Whole GPU time improved by 1.1–1.8% on the changing roster and full grid but rose 3.6–6.8% close up. Approved cap 2 for both passes in multi-actor research.
  - [x] [Investigate an inexpensive selector](plan_00038_subgroup_and_wave_research.md#3b6--choose-direct-or-grouped-writes-automatically) per view and page. Test projected width first, then points per allocated tile. The [forced comparisons](plan_00038_subgroup_and_wave_research.md#3b6a-results--visible-point-count) favour using visible point count directly.
  - [x] [Test the 32,768-point selector](plan_00038_subgroup_and_wave_research.md#3b6c-results--combined-selector) across camera changes and adjacent pages. Retain forced controls. [Review the four-point density check](plan_00038_subgroup_and_wave_research.md#3b6d--secondary-tile-density-check) for nearby crowds. Preserve the point-only control.
- [ ] **If contention persists**, test portable workgroup histograms independently. Combine them with wave grouping only if both help. Measure spatial agreement before considering point reordering.
- [x] [Compare on-demand offsets and leader broadcasts](plan_00038_subgroup_and_wave_research.md#4e-results--block-relative-offsets) with the 4D adaptive scatter policy. A won 178/216 whole-GPU pairs against the separate pass. Approved A for packed research. The [Stage 5 comparison](plan_00038_subgroup_and_wave_research.md#stage-5-results--complete-strategies) reproduced a 4.62 µs DX12 partial-grid cost against absolute headers. The combined strategy saved 50.82 µs against portable on that scene. Checkpoint C approved A for standalone research only.
- [ ] **Improve scans if material.** The [256-lane scan](../../../crates/bevy_animated_pointclouds/src/shaders/raster/compact.wesl) uses eight rounds with two barriers each. [Plan 38, Stage 4B](plan_00038_subgroup_and_wave_research.md#4b-results--checked-prefix-scan) retained the portable local prefix and adopted wave block totals for research with serial totals as fallback. Consider a work-efficient Blelloch scan or hierarchical block sums if timings justify them. Reserve single-pass decoupled look-back for a separate investigation of forward progress and portability.
  - [x] [Compare wave prefixes and block totals independently](plan_00038_subgroup_and_wave_research.md#4b-results--checked-prefix-scan). Wave totals won 75 of 80 whole GPU pairs. Replacing the local scan gave no consistent benefit.
  - [x] Test the portable local scan and wave block totals with cap 2 writes. On the partial grid wave totals saved 29 µs on Vulkan and 45 µs on DX12 with grouping held fixed. Keep serial totals as the fallback.
- [ ] **Alternative list builders if still limited.** Compare fixed-capacity tiles with overflow handling, dynamically allocated chunks, radix sorting tile/reference pairs or persistent workgroups claiming regions. Account for temporary storage, contention, fragmentation and worst-case load. Require bounded allocation and complete fallback on overflow.

###### Projection and tile counting results

[Paired measurements](../ref/plan_00025_projection_count.csv) · base `84ca14d` plus this standalone experiment. **Decision.** Keep split projection and counting as the research baseline. Retain the fused variant for comparisons. On both grids fusion lost all three frame pairs on both APIs, beyond repeat noise. The largest Vulkan gain on an individual cowboy was under 0.008 ms in the combined GPU interval.

**WESL composition.** [Project and count](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/project_count.wesl) calls the existing [candidate projector](../../../crates/bevy_animated_pointclouds/src/shaders/raster/candidate.wesl) and the [shared actor tile visitor](../../../crates/bevy_animated_pointclouds/src/shaders/raster/atlas.wesl). `COUNT_ONLY` removes scatter bindings. `DRAW_TABLE` selects batched inputs. The original page slot travels in the spare phase word, independently of visible row order. Install each directory and reset the padded cursors and status before the fused pass. Keep the checked scan and separate scatter.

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

**Checks.** All 1,560 image checks matched the [approved backend and style hashes](../ref/plan_00025_contour_trials.csv). Across 1,184 pilot page evaluations the projected records and header hashes agreed between variants. Scatter cursors matched every header count, including padded tiles. The existing CPU replay checked winners, coverage and composition. All 62 supervised processes recovered. Peak observed board growth was 665 MiB against the 2,048 MiB allowance and equal reserve. Release library tests passed 235 with 147 ignored. Formatting passed. Release Clippy completed with the same 45 warnings.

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

Based on `1fe3aa6`, RTX 5070 Ti, Vulkan and DX12 static DXC, 1,920 × 1,080 at 4× MSAA. [Timing and verification CSV](../ref/plan_00025_mixed_projection.csv) includes phase medians, p95, paired changes, maximum A/A spread, group counts and binary hashes. Values below are pooled medians in ms, ordered **individual → padded → ranges**. Percentages use the median paired change against the mean of the two control medians in each block.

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

**Verification.** All 1,224 existing image checks matched [approved hashes](../ref/plan_00025_contour_trials.csv). Another 136 matched the new same-backend individual control across four distinct phases. All 560 pilot page evaluations agreed on posed centres, projected records and header hashes. Checked scatter counts, sample winners, coverage and composition with the existing replay. `verify_projection_table` compared both layers byte for byte with 127, 128, 129 and 257 points, including empty selections, swapped identities with unchanged rounded widths and non-contiguous ranks. All 42 supervised processes recovered, with peak observed growth 481 MiB. After extracting the pilot reporting helper, four confirmation runs repeated the mask checks and all 40 moving-roster hashes on both APIs. All recovered, with peak growth 489 MiB. Release library tests passed 236 with 147 ignored. Formatting passed and release Clippy completed with 45 existing warnings.

**Reproduce.** Use the [8D.3.6 release and supervision settings](#8d36-results), P cores, 2,048-point skinning jobs and packed B. Run `profile_tier` with `RWR_CONTOUR_SCENE` set to `full-main`, `partial-main`, `mixed-motion`, `near`, `far`, `group` or `cross`. To reproduce the original comparisons, set `RWR_TIER_PROJECTION=control` for the three grids. Leave it unset for other scenes. For scale controls use one Dense or Many page, then five Dense pages with cross-page overlap. Preserve the original draw CSVs.

**Gameplay selection.** With `RWR_TIER_PROJECTION` unset or set to `ranges`, ordinary split grid trials use ranges. Set `batched` for padding or `control` for the original per-actor path. Explicit trial letters override this default (`t/T` padded, `r/R/u` ranges). Fused trials keep their original bindings. The `projection_layout` log identifies each selected batch variant. Synthetic scale and single-model fixtures retain their previous defaults.

**Default verification.** All 237 release library tests passed, with 147 ignored. Formatting passed and release Clippy reported the same 45 warnings. Eight supervised Vulkan and DX12 pilots checked the three grid defaults plus the changing-roster control. The layout logs confirmed ranges by default and preserved explicit padding. All 160 image hashes matched the saved references. Posed centres and projected records agreed across the five variants in each run. Peak growth was 480 MiB and all processes recovered.

- Pilot with `RWR_TIER_PILOT=1`, `RWR_SAMPLE_WORK=1` and `RWR_TIER_ORDER=streu`. The first three use Standard with early rejection, followed by Enhanced control and ranges. Use `STReu` for dense Standard on scale controls.
- Time separately with both pilot flags unset, `RWR_BIN_DETAIL=1` and `RWR_TIER_ORDER=sstrrtsssstr` or its uppercase equivalent. Three blocks alternate forward, reverse and forward with two controls per block. Each trial measures 36 serial frames and a separate 36-frame breakdown. Raw logs are local under `target/compute-rasterisation/1fe3aa6/`.

#### 8D.4 — E · Reduce tile size

**Question.** Does finer spatial grouping save enough shading work to cover more binning and scheduling? [8D.1](#8d1-results) counted 7.038 billion footprint misses at ten million points with the original sample traversal. [Packed B](#8d3-results) already clips each candidate to touched pixels. Measure the remaining cost with that shader. Changing the tile grid alone leaves the same samples competing for the same winners.

**Control.** Use the baseline from `866a508` with 8 × 8 actor tiles, 64 lanes, 4× MSAA and 256 packed winners per tile. Keep [Plan 38’s binning choices](plan_00038_subgroup_and_wave_research.md#checkpoint-c-recommendation) and [nearest-first Standard contours](plan_00038_subgroup_and_wave_research.md#7c-whole-view-results) fixed. Retain split and absolute-header controls. Keep contour dispatch dimensions independent of raster tile size. Follow the [8D comparison rules](#8d--investigate-measured-bottlenecks) throughout.

##### 8D.4a — Measure tile costs

- [x] Replay projected half-open bounds outside timing. Validate the 8 × 8 replay against actual per-actor headers and memberships. Estimate 4 × 4 references, duplicated boundary entries, empty tiles, list length median/p95/max and padded workgroups. Separate viewport coverage from the sum of all actor regions.
- [x] Report projected widths, touched pixels and covered samples, candidate rounds per workgroup and idle lanes in the last round. Include a moving mixed roster, full and partial grids, a close-up, nearby crowd and the Dense and Many layouts. Start at 1080p and check resolution sensitivity at 4K.
- [x] Budget headers, cursors, scan blocks, list capacity, output padding and peak scratch before allocating. A full aligned region has four times as many 4 × 4 headers. At eight bytes per sample, winner scratch falls from 2 KiB to 512 B per tile. Total winner bytes for the same covered pixels stay constant. Check overflow and page boundaries.
- [x] Capture current phase timings separately. Record which scenes might benefit and which risk regressions before changing the shader.

###### 8D.4a results

**Method · `eb56b97` plus test diagnostics.** The [pilot](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy.rs) uses the retained Standard path with 8 × 8 raster tiles. After the [existing oracle](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/work.rs) checks the GPU headers, cursors and sorted per-actor membership, the [CPU replay](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/work/tiles.rs) splits each allocated tile into four. Keep the original actor rectangles and contour alignment. This estimates global subdivision with the same padding. No 4 × 4 shader was timed.

- Count a reference for each tile touched by a nonempty half-open projected box. Widths include viewport clipping. Count pixel visits with multiplicity and test the four fixed sample positions independently. The same candidate covers the same samples at either tile size.
- A round holds up to 64 candidate IDs in one nonempty tile. Sum `ceil(count / 64)` across tiles. Idle percentage uses the last round of each nonempty list only. This models candidate distribution, without predicting the time each lane spends on pixel coverage.
- Separate empty lists inside each actor rectangle from padded workgroups outside it. The dispatch spans the largest width × largest height × actor count. Each allocated tile has a 4-byte cursor and an 8-byte header. One 4-byte sum covers up to 256 tiles.
- For the 4 × 4 capacity bound, each existing reference reservation can touch at most four children. Multiply ID capacity by four, recompute scan blocks, retain the existing status word, records, view buffers, contour directory and both winner allocations. Each 2 KiB winner tile becomes four 512 B tiles. Recheck binding and dispatch limits with the actual implementation in 8D.4b.

**Results.** The [phase records](../ref/plan_00025_tile_phases.csv) include 112 audited frames and the [cost summary](../ref/plan_00025_tile_costs.csv) includes 28 timing runs. Both APIs agreed on the aggregate work counts. The tables average four phases per view. A static grid repeats the same pose. List p95 includes empty tiles inside actor rectangles. Percentages compare sums over the four phases.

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

1. Use the [7C build and scene setup](plan_00038_subgroup_and_wave_research.md#7c-qualification), including `RWR_SAMPLE_WORK=1`, `RWR_BIN_DETAIL=1` and `RWR_CONTOUR_COMPARE=search`. Set `RWR_TILE_COSTS=1`. Include `mixed-motion` and `crowd` at its default distance of 180 with `RWR_TIER_ORDER=r`. Keep the original grid frames. Run `preflight_contour_search` at both sizes before GPU allocation.
2. Run `profile_tile_costs --ignored --nocapture --test-threads=1` through the [supervisor](plan_00036_gpu_benchmark_harness.md#review-log) with peak 2,048 MiB at 1080p or 4,096 MiB at 4K, resize 0, reserve 2,048 MiB and deadline 300 s. The pilot emits `tile_footprints` (widths in 1/256 px) and `tile_lists` for each size. Six identical trials follow, each with 12 warm-ups, 36 serial frames and 36 timestamp replays. Take the median of trial medians and of trial p95s. A/A is the median absolute change between consecutive paired medians.
3. Matched 96 winner and colour pairs to the [7C](../ref/plan_00038_contour_qualification.csv) and [Stage 5](../ref/plan_00038_strategy_review.csv) manifests on their respective APIs. For the 16 new 4K crowd and moving-roster phases, omit `RWR_TILE_COSTS` and cross-check with `profile_contour_compare`, `RWR_FUSION_PILOT=1` and `RWR_STRATEGY_DISABLE=all`. Both portable searches matched. All 672 checked warm-up image hashes matched their pilots. All 32 supervised processes completed both boundaries and recovered.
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

**Evidence and reproduction · `fe20dc8` plus standalone test changes.** See [per-run summaries](../ref/plan_00025_global_tile_summary.csv), [all paired measurements](../ref/plan_00025_global_tile_pairs.csv) and [reference counts](../ref/plan_00025_tile_costs.csv). Timings use release binary SHA-256 prefix `7463e6bf` on the 8D.4a machine. Local logs are under `target/compute-rasterisation/fe20dc8/global/`.

1. Follow [8D.4a](#8d4a-results) at 1080p without `RWR_TILE_COSTS`. Use `RWR_TIER_ORDER=r`, `RWR_CONTOUR_SCENE=mixed-motion|full-main|partial-main|near` and `RWR_TILE_PAIR=size|lanes` one choice at a time. Run `preflight_tile_pair` before allocating. Both resident layouts matched all eight estimates, from 286 to 754 MiB combined.
2. Supervise `profile_tile_pair --ignored --nocapture --test-threads=1` with the same 1080p guard. First set `RWR_FUSION_PILOT=1`, then unset for timings. Repeat with `RWR_TILE_REVERSE=1` and swap API order. Each timed process runs four A/A pairs then six balanced A/B pairs. Take the median of the 12 paired differences between trial medians across both orders. Each trial has 12 warm-ups, 36 serial frames and 36 timestamp replays. The CSV records p95 separately. Diagnostic stage medians need not sum to the whole GPU time.
3. Check each child list against projected bounds before merging duplicate ranks for the independent 8 px replay. All 384 audited frames matched the [8D.4a manifest](../ref/plan_00025_tile_phases.csv) for reference totals, sample winners and images. All 2,560 checked warm-up images matched. All 48 supervised jobs recovered. Peak observed board usage above idle was 1,018 MiB.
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
- **Selector lead.** The [8D.4a medians](../ref/plan_00025_tile_costs.csv) put projected widths at 10.95–15.11 px in the two winning scenes and 0.83–2.45 px in the losing scenes. Test an inexpensive per-actor width estimate against list length before choosing a threshold. Include mixed distances, camera motion and the cost of selecting a path. The gap between these fixtures does not establish a crossover.

**Reproduction.** Use the [8D.4b setup and guard](#8d4b-results) with `RWR_TILE_PAIR=local` or `reuse`. Set `RWR_TILE_DEPTH=1` only for the untimed pilots. Repeat `local` with `RWR_CONTOUR_SCENE=crowd` at the default distance. See [paired measurements](../ref/plan_00025_local_tile_pairs.csv) and [run summaries](../ref/plan_00025_local_tile_summary.csv). Local logs are under `target/compute-rasterisation/795301c/local/`.

- Release build SHA-256 prefix `9559d645`, RTX 5070 Ti, Vulkan and static DXC DX12, Standard, 4× MSAA. All nine paired preflights matched two 8 px allocations, 284–710 MiB combined. All 54 scene processes recovered. Peak observed board use above idle was 748 MiB.
- Both supervised `verify_actor_tiles` controls passed before timings, including partial edges, equal-depth ties, opaque samples, empty quadrants and overflow rejection. All 432 audited frames matched the [8D.4a manifest](../ref/plan_00025_tile_phases.csv) for reference totals, winners and images. All 2,880 checked warm-up hashes matched. The depth replay also matched the 4 px reference totals and touched pixel counts.
- The locked release plugin suite passed 262 tests with 167 ignored. After a variable rename in the CPU diagnostic, formatting passed and release Clippy returned to the 45 existing warnings. No production changes.

**Trial layout · `795301c` plus standalone changes.** Both variants run one 64-lane workgroup per 8 px parent and clip each reference against all four quadrants. No intermediate lists or extra global dispatches. Each surviving intersection keeps its original rank and writes only its own samples.

| Packed variant | Lanes per quadrant | Workgroup winners | Barriers per group |
| --- | ---: | ---: | ---: |
| Unsplit 8 × 8 control | 64 per parent | 2 KiB | 1 |
| `local` · Simultaneous | 16 | 2 KiB across four quadrants | 1 |
| `reuse` · Sequential | 64 | 512 B reused four times | 7 including three clears |

**[Depth opportunity](../ref/plan_00025_quadrant_depth.csv) for 8D.6.** In the CPU replay, find the minimum winning reverse-Z depth only where all 64 samples have an owner in the same actor. Count the four coverage tests per touched pixel as avoidable only if the candidate is strictly behind that minimum. Using final winners gives an optimistic ceiling for this rule. A running bound may be incomplete or weaker when the candidate arrives.

| Scene | Quadrant checks that overlap | Coverage tests per frame | At most avoidable |
| --- | ---: | ---: | ---: |
| Moving roster | 29.8% | 6.91 million | 10.1% |
| Full grid | 29.9% | 7.80 million | 9.9% |
| Partial grid | 38.9% | 21.16 million | 53.8% |
| Close-up | 68.5% | 1.99 million | 79.8% |
| Nearby crowd | 62.7% | 20.31 million | 76.8% |

Both APIs matched the same four phases for every tested layout. The overlap counts match the [global 4 px reference totals](../ref/plan_00025_tile_phases.csv). About seven in ten checks miss for the moving roster and full grid. Prioritise the partial grid, nearby crowd and close-up for depth rejection, with the simpler unsplit control on ordinary scenes. The percentage of tests skipped cannot predict frame time.

##### 8D.4d — Adaptive subdivision

- [x] Implement the projected-width and list-length controls with the same parent lists, winners and dispatch as 8 × 8. Verify mixed distances and crossings against fixed shading.
- [x] Compare fixed and adaptive variants on moving cameras, including selector cost and frame-time tails.
- [x] Keep 8 × 8 if the alternatives do not improve the whole frame beyond noise. Reserve 2 × 2 for evidence of substantial residual waste. Record the chosen layout before testing depth order.

**Controls.** The [four-way comparison](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy.rs) prebuilds four shading kernels and shares one runner. Every group has 64 lanes, 2 KiB of workgroup winners and one barrier. Both selectors keep the current frame independent of earlier choices.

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
- **[Camera sweep](../ref/plan_00025_adaptive_sweep.csv).** Six actors per row at three depths, spaced 60 units apart. Camera distance factors of 270, 235, 215 and 255 moved the middle row across the width cutoff in both directions. The width path split 6, 12, 12 and 6 actors. Both selectors improved GPU medians at every phase. Length improved GPU p95 by 74 / 98 µs but serial median gains were within the 42 / 67 µs A/A spread. Fixed local won this sweep overall. The four phases do not establish a universal crossover or rule out stutter over longer moves.

**Reproduction · `795301c` plus 8D.4c and 8D.4d changes.** Release SHA-256 prefix `b7ee70c8`. Same RTX 5070 Ti, Vulkan and static DXC DX12, Standard, 4× MSAA. See [trials](../ref/plan_00025_adaptive_trials.csv), [summaries](../ref/plan_00025_adaptive_summary.csv) and [selector counts and hashes](../ref/plan_00025_adaptive_checks.csv). Logs under `target/compute-rasterisation/795301c/adaptive/`.

1. Follow the [8D.4b setup](#8d4b-results) without `RWR_TILE_PAIR`. Add `crowd` and `sweep`. Run `preflight_adaptive_tiles` and charge both the width buffer and its upload. The six cases required 142–355 MiB each. Use the same 2,048 MiB peak, 2,048 MiB reserve and zero resize guard. Both `verify_actor_tiles` controls and all 24 scene processes recovered. Peak scene usage above idle was 553 MiB.
2. Supervise `profile_adaptive_tiles --ignored --nocapture --test-threads=1` first with `RWR_FUSION_PILOT=1` and `RWR_TILE_LENGTHS=1`, then with both unset. The first four trials check the four paths. Timings use four A/A pairs then 12 balanced blocks of four paths. Each takes each position three times. Record 36 serial frames separately from the 36 diagnostic replays after 12 warm-ups. Compare trial medians and nearest-rank p95s.
3. All 384 audited frames matched reference counts, winners and images. Use the [8D.4a manifest](../ref/plan_00025_tile_phases.csv) for five scenes. The new sweep uses the CPU-checked unsplit pilot on each backend, also matched to the earlier `acfbb3db` pilot. All 2,688 checked warm-up images matched. Formatting passed, 262 locked release plugin tests passed with 169 ignored and release Clippy reported 45 existing warnings outside the edited files. No production changes.

#### 8D.5 — C · Visit nearer depths first

- [x] Verify all four paths against the [8D.4d hashes](../ref/plan_00025_adaptive_checks.csv) before timing. The 192 pilot frames matched tile reference counts, exact winners and final images across both backends.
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

**Reproduction · `8355087` plus standalone tests.** Release SHA-256 prefix `c50e3be3` on the RTX 5070 Ti, driver 617.42, Vulkan and static DXC DX12, 1920 × 1080 at 4× MSAA. See [timing trials](../ref/plan_00025_depth_trials.csv), [paired summaries](../ref/plan_00025_depth_summary.csv) and [replay counts](../ref/plan_00025_depth_checks.csv). Logs under `target/compute-rasterisation/8355087/depth/`.

1. Use the [8D.4d scenes and setup](#8d4d-results) without `RWR_TILE_LENGTHS`. Run `preflight_contour_search` and add the ID capacity from `scratch` once for the reusable buffer. Check one page and at most 65,535 headers for this one-dimensional dispatch. Total estimates were 143–362 MiB, including 0.47–8.81 MiB extra.
2. Supervise `profile_depth_order --ignored --nocapture --test-threads=1` with the same 2,048 MiB peak and reserve, zero resize and 300 s deadline. Run with `RWR_FUSION_PILOT=1` first, then unset it for four fresh pilot paths, four A/A pairs and 12 balanced blocks. Each trial has 12 warm-ups and 36 serial frames followed by a separate 36-frame timestamp replay. Subtract the extra dispatch interval from the inclusive shade interval per frame to estimate shading alone. Use the median paired change in trial medians. Independent medians need not add up.
3. Across the pilots and timed processes, all 384 audited frames matched the [8D.4d reference](../ref/plan_00025_adaptive_checks.csv) for counts, winners and images. All 2,688 checked warm-up images matched. Each GPU list passed the independent membership or copy check. Every batch maximum and proposed suffix exit passed replay. All 24 processes recovered, peaking at 545 MiB over idle.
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

**Reproduction · `8355087` plus 8D.5 and 8D.6a test changes.** Release binary SHA-256 prefix `007c133e`. See [trials](../ref/plan_00025_reject_trials.csv), [paired summaries](../ref/plan_00025_reject_summary.csv), [GPU counters](../ref/plan_00025_reject_checks.csv) and [crossing hashes](../ref/plan_00025_reject_cross.csv). Local logs under `target/compute-rasterisation/8355087/rejection/`.

1. Repeat the [8D.5 setup](#8d5-results) at 1080p with the same device, backends, capacity checks and supervisor budgets. Add 16 B for pilot counters. Run `verify_actor_tiles` and then `profile_quadrant_rejection --ignored --nocapture --test-threads=1`. Use `RWR_FUSION_PILOT=1` before timings. Unset it for four pilot paths, four A/A pairs and 12 balanced four-path blocks per scene and API. Each trial runs 12 warm-ups, 36 serial frames and a separate 36-frame diagnostic replay. The summaries use paired differences of trial medians. The `_vs_near_us` columns compare the two ordered paths.
2. Pilot `RWR_CONTOUR_SCENE=cross` and `cross-pages` separately. Fade two overlapping cowboys in opposite directions over four phases. Keep global pose and source indices, reusing page-local scratch. All 64 images agreed between one and two pages within each API and phase. All four paths preserved each page's exact winners. The CPU reference checked overlapping samples and composition.
3. All 384 audited scene frames matched the [8D.4d manifest](../ref/plan_00025_adaptive_checks.csv) for reference counts, exact winners and images. All 2,688 checked warm-up images matched with counters disabled. All 30 final supervised processes recovered. Peak board usage above idle was 494 MiB.
4. Exclude two interrupted development attempts. An ambiguous test filter launched an older test and the supervisor stopped the second admission. The two-page control then exposed a global scratch offset in the new fixture. Both recovered. The unique test name and local offset fix preceded all reported timings.
5. After simplifying the fixture page-count expression for Clippy, release build `7890d45f` repeated both synthetic controls, crossing layouts and close-up pilots. All repeated counts and hashes matched the timed build. Timings were not repeated after this cleanup. Formatting passed, the locked release plugin suite passed 264 tests with 171 ignored, and release Clippy reported 45 pre-existing warnings outside the changed files. Production rendering is unchanged.

##### 8D.6b — Test wave cooperation

- [x] **Depth reduction.** Reduce coverage and conservative minimum depth within each wave, then combine across the workgroup. Verify inactive lanes, incomplete waves and uncovered samples against 8D.6a.
- [x] **Early termination.** Vote on whether all remaining candidates are provably hidden. Require agreement across waves before ending work for a whole tile. Keep barriers uniform and preserve possible ties.
- [x] **Cooperative winners.** Measure how often lanes target the same actor, pixel and MSAA sample in the same round. Where collisions are common, combine those writes by maximum depth then rank before one elected lane issues the atomic update. Compare independently against packed B, including mixed destinations and subgroup overhead.
- [x] Use [Plan 38’s capability checks](plan_00038_subgroup_and_wave_research.md#stage-1--qualify-the-shader-path). Keep the portable path and check operation support separately from packed atomic support. Do not assume 32 lanes or native 64-bit wave reductions.

###### 8D.6b results

**Decision · Keep unsorted packed B.** The GPU had opportunities to skip tests and combine writes, especially at close range. None of the three strategies consistently reduced frame time. Keep these variants in standalone research. The ordinary [shading loop](../../../crates/bevy_animated_pointclouds/src/shaders/raster/distribute.wesl) already loads each candidate once per tile reference per lane and reuses it across samples. Check for actual reuse before spending 1.5 KiB and barriers on [8D.7](#8d7--f--cache-candidate-batches). Neighbouring workgroups cannot share that scratch. Prioritise [DX12 partial-grid shading](#dx12-partial-grid-shading) if there is no evidence for staging.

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

**Implementation.** Release build `444f7c23` uses `e0e4cf4` plus these standalone changes. Check [Plan 38](plan_00038_subgroup_and_wave_research.md#stage-1--qualify-the-shader-path) hardware prerequisites on the RTX 5070 Ti. These runs used `7890d45f` with native and force-disabled features. Both APIs reported 32 active lanes in full waves and one remaining lane in a 33-thread group. The shaders use 32-bit wave operations, ordinary workgroup barriers and packed 64-bit winner atomics. The feature check requires subgroup and packed atomic support independently. The portable comparison here still uses packed B.

- **Wave** keeps the [portable](#8d6a-results) eight-reference split. Each wave reduces the farthest sample depth per pixel into four quadrant minima. The elected lane publishes only represented quadrants. A missing sample contributes zero. The audit compares every bound to the portable reduction on the same list. **Later** moves the split to 16 references.
- **Vote** also reads the maximum depth of the remaining references while processing the first eight. Every pixel in every wave must have all four winners strictly nearer for a tile to stop. Holes and ties veto the exit. Only the audit replays skipped references to verify the bound before taking the same exit.
- **Lockstep** walks clipped pixels and sample numbers together on the unsorted list. **Combine** selects one destination per round, reduces maximum depth then maximum rank among those tied at that depth and issues one atomic there. Other destinations still compete directly. Two 32-bit pixel masks count all distinct destinations for an ideal upper bound. Shorter footprints and unused lanes participate with neutral values.

**Reproduce.** Use the [8D.6a setup](#8d6a-results) with `profile_shading_waves --ignored --nocapture --test-threads=1`. Use the same six 1080p scenes, Standard contours, 8 × 8 tiles, 4× MSAA and local offsets. Preflight the extra list and 136 B of counters. All eight paths share a process. Run `verify_actor_tiles` first, then `RWR_FUSION_PILOT=1` with the two crossing layouts and each scene. Unset it for timings. The timed process repeats the audit, then runs four A/A pairs and eight balanced blocks. Every path occupies every position once and follows each other path once within blocks. Each trial has 12 warm-ups, 36 serial frames and a separate 36-frame diagnostic replay. No counters in timed shaders.

- [Trials](../ref/plan_00025_wave_shading_trials.csv) and [paired results](../ref/plan_00025_wave_shading_summary.csv) use µs. `build` measures ordering and `kernel` estimates shading after subtracting ordering per diagnostic frame. `_vs_control_us` uses the named control and `_delta_us` uses Original. Treat the 36-frame p95 as descriptive.
- [Depth checks](../ref/plan_00025_wave_shading_checks.csv) and [write counts](../ref/plan_00025_wave_shading_writes.csv) record four phases twice per API. Only Vote collects exit counts. Lockstep and Combine use original scatter order. Wave, Later, Vote and Portable all include the near-first ordering cost. Scatter order can vary within a bucket, so the portable bounds check runs inside each wave audit on the very same list.
- All 768 audited scene images, winners and reference counts agreed with the [8D.4d manifest](../ref/plan_00025_adaptive_checks.csv) on their respective APIs. All 3,456 checked warm-up images matched with counters disabled. The 128 overlapping-actor images and individual page winners matched the [8D.6a crossing controls](../ref/plan_00025_reject_cross.csv) across one and two pages. The synthetic `verify_actor_tiles` cases passed on both APIs.
- All 30 final supervised jobs recovered. Maximum board usage above idle was 505 MiB. Local logs are under `target/compute-rasterisation/e0e4cf4/waves/`. The locked release library suite passed 265 tests with 172 ignored using `visibility-probe,bevy/statically-linked-dxc`. Formatting passed. Release Clippy reported 45 existing warnings outside the changed files. No production path changed.

#### 8D.7 — F · Cache candidate batches

**Deferred by agreement.** Revisit if a new traversal reuses records between lanes of the same workgroup or profiling identifies repeated loads.

- [ ] If repeated reads remain significant, cooperatively stage batches of projected records in workgroup memory. Start with 64 × 24 bytes = 1.5 KiB. Compare against ordinary cached reads, including synchronisation, short lists and occupancy. Recheck the record stride before sizing scratch.

#### DX12 partial-grid shading

[Plan 38, Checkpoint C](plan_00038_subgroup_and_wave_research.md#checkpoint-c-recommendation) found that block-relative headers lost 12/12 DX12 partial-grid pairs against absolute headers. Across two runs they saved 1.97–2.20 µs through scatter, added 9.10–9.30 µs in shading and cost 4.26–4.98 µs across the GPU frame. The complete strategy still saved 50.82 µs against portable. The cause remains unknown.

- [x] After tile selection, reproduce the original 8 × 8 case and compare the retained layout at 1080p. Hold Standard contours and traversal fixed. Alternate absolute and block-relative offsets on the partial grid, with the full grid and Vulkan as controls.
- [x] Isolate the [block-base read](../../../crates/bevy_animated_pointclouds/src/shaders/raster/compact.wesl#L105) from the saved offset dispatch. Inspect generated DXIL where available. Compare ordinary reads with a single load broadcast per wave if the compiler has not already shared the work.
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

**Follow-up · [Check empty lists](#empty-list-check).** The [8D.4a counts](../ref/plan_00025_tile_costs.csv) show 50,888 in-bounds actor tiles on the partial grid and 11,295 on the full grid, even though both traverse about 702,000 references. Of these tiles 42,056 and 9,037 respectively have empty lists. The SDK listing loads the base before checking the candidate loop. Try checking the count before reading the base, keeping workgroup barriers and publication of empty winners intact. Check the resulting DXIL and both APIs. Empty tiles are a hypothesis. Tile padding, occupancy and projected coverage also differ.

**Evidence.** [Trial medians and p95](../ref/plan_00025_offsets_trials.csv) and [paired summaries](../ref/plan_00025_offsets_summary.csv) use µs. The original Leader variant broadcasts during grouped scatter only. Cast changes shading only. Keep the two experiments separate.

- Start at `5b01083`. Repeat [Plan 38 4E](plan_00038_subgroup_and_wave_research.md#4e-results--block-relative-offsets) using `profile_tile_offsets` (release SHA-256 prefix `444f7c23`). For the retained layout use the standalone changes here (`ecac5723`), `RWR_CONTOUR_COMPARE=search` and `profile_base_reads --ignored --nocapture --test-threads=1`. Use `partial-main` and `full-main` with the same `game/vanilla` inputs, 1080p, 4× MSAA, RTX 5070 Ti driver 617.42, Vulkan and static DXC DX12. Preflight the additional 796 / 180 B zero tables.
- Run pilots before timing. Each timing process repeats the pilots, then four A/A pairs and six original or eight retained-layout blocks. Repeat with `RWR_ROTATE_OFFSETS=1` and reversed backend order. Each trial uses 12 warm-ups, 36 serial frames and 36 diagnostic frames. The original hashes matched [Plan 38](../ref/plan_00038_tile_offsets.csv) and the retained hashes matched [8D.4d](../ref/plan_00025_adaptive_checks.csv). All 2,448 checked images, 336 winner hashes and 336 reference counts matched their backend controls.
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
- **Compiler check.** In the [candidate walk](../../../crates/bevy_animated_pointclouds/src/shaders/raster/distribute.wesl), `SKIP_EMPTY` returns from the helper only. The offline DXIL for relative headers reads the count first and branches past both the header offset and the block-base load on zero. Both paths rejoin at the barrier before publication. In the absolute control the compiler keeps both header loads before the branch. The compiler can schedule independent loads differently once an address depends on a branch. These listings cannot establish driver scheduling or cache behaviour.
- **Limits.** The DX12 partial-grid serial changes and GPU p95 changes (+22.22 / +3.26 µs) were within A/A variation. The Vulkan partial-grid frame changes were noisy despite consistent shading losses. The first Vulkan full-grid serial saving did not repeat. Treat these as single-adapter standalone timings.

**Reproduce.** Use the [retained layout setup](#dx12-offset-results) on `5b01083` plus the standalone offset and empty-list changes, release build `2693dff2`. Set `RWR_CHECK_EMPTY=1` for `profile_base_reads`. The four paths are Abs, AbsSkip, Rel and RelSkip. Keep the same warm-ups, 36-frame samples, independent diagnostic replay, two backend orders and four A/A pairs followed by eight balanced blocks per process. Repeat the offline DXIL inspection on the untimed partial-grid pilot.

- [320 trials](../ref/plan_00025_empty_lists_trials.csv) and [40 paired summaries](../ref/plan_00025_empty_lists_summary.csv) include median and p95 timings. Local logs and SDK listings are under `target/compute-rasterisation/5b01083/empty/`.
- All 1,504 checked images, 224 winner hashes and 224 reference counts matched the [per-backend manifest](../ref/plan_00025_adaptive_checks.csv). This includes untimed `mixed-motion` pilots with four distinct winner hashes per API. All 14 supervised jobs recovered, peaking at 483 MiB above idle. The check adds no GPU scratch buffers. The locked release library suite passed 265 tests with 173 ignored. Clippy reported the same 45 existing warnings. Production shaders are unchanged.

#### 8D review

- [x] Record the retained layout, depth and wave decisions, including negative results and the [DX12 offset check](#dx12-partial-grid-shading). Carry the portable fallback into any integration proposal.
- [x] Follow [8F](#8f--verify-and-review) for guarded release comparisons on Vulkan and DX12. Start small, then repeat the [8C workloads](#8c-results) for promising variants with posed and all-visible controls. Change one factor at a time. Compare per-backend hashes and sample winners, including equal-depth, outline-only and overlapping transparent cases.
- [x] Rank CPU posing and selection, submission, bandwidth, binning, shading and composition again. Retain changes only with parity, repeatable gains beyond A/A variation and bounded peak memory. Record GPU and wall median and p95 separately, including regressions.
- [x] If CPU selection becomes significant, compare a moving character hierarchy with [per-character bounds](#7a5--coarse-cpu-culling-and-gpu-refinement). Revisit projection dispatch if it dominates. Keep fused skinning as a separate trial. Review the remaining limit before [8E](#8e--probe-higher-tiers-where-safe).

##### 8D review setup

**Keep the following as the standalone reference.** Use 2,048-point skinning jobs, projection ranges and the [Plan 38 strategy](plan_00038_subgroup_and_wave_research.md#checkpoint-c-recommendation) with fused projection and counting, two rounds of grouping on sufficiently large pages, matching scatter and wave scan totals. Keep ordinary block-relative headers, unsplit 8 × 8 tiles, unsorted packed B and 4× MSAA. Skip empty contour blocks on the gameplay grids. Use direct nearest-first Standard contours on the synthetic scale cases. Enhanced remains selective and Classic retains its second layer.

- Global and local 4 × 4 subdivision, adaptive splitting, near-first lists, depth rejection, wave exits, cooperative writes and [empty-list branches](#empty-list-check) did not earn a general switch. Defer shared staging. Keep skinning separate from projection and counting.
- Keep the portable scan, direct scatter, absolute addressing and split depth/ID fallback for integration. Validate packed atomics independently of wave support. Preserve independent actor surfaces and the existing transparent ordering contract. The stress series measures the capable-device path only.

##### 8D review results

Based on `8dea61b` with the [standalone scale replay](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy.rs) added. RTX 5070 Ti, driver 617.42, Vulkan and DX12 with static DXC. No viewer or production shader changes.

**Method.** Repeat the [8C scenes](#8c-results) with the retained Standard path. Each actor samples its own animation time on shared geometry. Dense actors have 200,000 points each and small actors have 2,000. All remain visible. Both controls build posed bounds for the tile directory. Only the frustum test changes. Keep a fixed 1,920 × 1,080 viewport first, then preserve projected point width at 3,840 × 2,160 and 5,376 × 3,024 as the grid grows.

- Build with `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe,bevy/statically-linked-dxc --lib -- --quiet`. Use the resulting test binary with `--ignored --nocapture --test-threads=1`. Set `RWR_DIR`, `RWR_SCALE=Dense|Many`, `RWR_PAGES=1|5|10`, `RWR_TIER_ORDER=R`, `RWR_CONTOUR_COMPARE=search`, `RWR_BIN_DETAIL=1` and `RWR_SAMPLE_WORK=1`. Set `RWR_FIXED_DENSITY=1` only for the enlarged views.
- Run `preflight_contour_search` first. Use [supervision](../../../tools/gpu-benchmark/supervise.py) for `profile_retained_scale` with a 2,048 MiB growth guard, 2,048 MiB reserve, no resize and a 300 s deadline. Validate with `RWR_FUSION_PILOT=1` before unsetting it for timing. Local logs live under `target/compute-rasterisation/8dea61b/review/` (build `2d3b135d`).
- On resident buffers, take three posed/posed pairs for A/A variation, then posed/all, all/posed and posed/all. Each trial warms 12 frames, measures 36 serial frames and replays 36 for diagnostics. Pool the last three trials per control (108 frames). Report median and nearest-rank p95 in ms. The serial clock covers animation through GPU completion. The GPU interval excludes CPU work. Phase and queue submission timings come from the separate replay. Exclude validation readback. This standalone test has an empty opaque background and excludes Bevy presentation.

**Scale results.** Each column gives median / p95 for posed selection except the last, which gives all-visible wall p95 by API. See the [scale summary](../ref/plan_00025_review_scale.csv), [individual runs](../ref/plan_00025_review_runs.csv) and [phase and page hashes](../ref/plan_00025_review_hashes.csv).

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

**10 million points.** The 50-actor scenes meet 16.67 ms on both APIs at both sizes. At 5,000 actors Vulkan clears the 1080p target by just 0.56 ms. DX12 misses at 1080p and both miss at 3,024p. Every GPU-only p95 is below the target. Keep the [original Classic comparison](../ref/plan_00025_scale.csv) separate. Its 1080p wall p95 spanned 40.38–56.38 ms across these layouts. Multiple pipeline changes since 8C prevent attributing the difference to outlines alone.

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

**Gameplay context.** Reuse the [Plan 38 gameplay controls](../ref/plan_00038_contour_view_summary.csv) with Standard early rejection. Historical 1080p serial p95 was 1.12 / 1.43 ms near the character, 1.80 / 2.02 ms on the full grid and 2.95 / 3.78 ms on the partial grid (Vulkan / DX12). Corresponding GPU p95 was 0.21 / 0.24, 0.48 / 0.73 and 1.38 / 2.61 ms. These are separate standalone measurements. The partial-grid DX12 cost remains worth tracking.

**Checks.** All 44 supervised processes recovered. Peak board growth was 1,535 MiB above idle during the DX12 3,024p many-actor timing run. The largest payload estimate was 1,274 MiB. Allow headroom for allocations outside that estimate.

- All 496 page and phase combinations agreed across full-neighbourhood reference, nearest-first posed and nearest-first all-visible pilots, including exact winner depths, IDs and reference counts. All 960 timed-series warm-up image checks matched the pilots. The 1080p images also matched [historical Standard](../ref/plan_00025_contour_trials.csv) per API and all 16 one-million-point winner hashes matched [Plan 38](../ref/plan_00038_contour_parity.csv).
- Both APIs passed `verify_actor_tiles` including ties and outline-only coverage. Separate `profile_shading_waves` pilots with `RWR_TIER_ORDER=r` and `RWR_CONTOUR_SCENE=cross-pages` matched [overlapping fading actors](../ref/plan_00025_reject_cross.csv) across 64 images and 128 winner hashes. The locked release library suite passed 265 tests with 174 ignored. Clippy reported 45 existing warnings.

**Decision.** Retain the [8D compute rasterisation strategy](#8d-review-setup). [Stage C](plan_00018_voxel_rendering.md#lab-bench-and-stage-c-recommendation) retained serial ECS playback and parallel evaluation for large standalone fixtures. Return to [8F](#8f--verify-and-review) for Checkpoint D without requiring higher tiers.

### 8E — Probe higher tiers where safe

**Deferred.** Reopen only if a workload calls for more than 10 million points. Start with CPU capacity checks and split the diagnostic timestamp batches before any larger GPU run. At 25 pages the [phase clock](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/clock.rs) would request 4,644 queries and the [bin breakdown](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/breakdown.rs) 8,100, each above the 4,096 limit. The current harness admits only 1, 5 and 10 pages. Higher tiers remain untested.

- [ ] Attempt 25, 50 and 100 million points in order only if capacity, device limits and the preceding run permit. Check transient overlap, validation copies and available memory again before each increase.
- [ ] Report the highest safe allocation, highest correctly rendered tier and highest tier meeting the frame target separately. Record the limiting resource for any skipped tier.

### 8F — Verify and review

[Plan 18 Stage C](plan_00018_voxel_rendering.md#playback-and-renderer-results) compares the same 8D Standard renderer with serial and parallel host preparation. With 10 million points on 5,000 actors, 1080p parallel wall p95 was 12.63 ms on Vulkan and 13.37 ms on DX12. At 5,376 × 3,024 both APIs missed the target. These are synthetic results with fixture adaptation and no presentation. Keep Checkpoint D separate from the CPU review.

- [x] Follow [LAB BENCH](../../skills/benchmark-lab-bench/SKILL.md) for supervised release runs. Measure A/A variation and alternate at least three matched pairs. Report median and p95 frame intervals, CPU pose time, GPU pass timings, peak memory and variability. Keep readbacks outside timing.
- [x] Follow the [capture hash workflow](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) for image regressions. Use [headless measurements](plan_00014_headless_benchmarking.md) for performance claims only after calibration. Identify any incomplete rendering stages.

**Checkpoint D** — Report representative gameplay quality and cost separately from the stress target of playing p95 ≤ 16.67 ms at 10 million independently animated point instances. Preserve the agreed full-quality Classic comparison and identify each other style explicitly. A bare main-only measurement cannot satisfy an outlined target. Missing the stress target alone does not disqualify a style for gameplay. Report the largest verified tier and the limiting stage even if the target is missed. Record GPU-only throughput separately from end-to-end playback.

#### 8F results

**Checkpoint D approved · `acd40fd`.** Proceed to [9.1](#91--establish-per-view-ownership-and-scheduling) with [8D Standard](#8d-review-setup) as the primary research path. Keep production ECS serial and the current renderer available throughout integration. Keep Enhanced for selective effects, Classic for fallback and sharpness comparisons. The 10 million point goal is met at 1080p in the standalone harness with the [reviewed pose policy](plan_00018_voxel_rendering.md#lab-bench-and-stage-c-recommendation). No production setting changes or Stage 9 work are included.

**[Matched results](../ref/plan_00025_checkpoint_d.csv).** RTX 5070 Ti, driver 617.42, 1,920 × 1,080, 4× MSAA, Standard outlines, packed B and strategy A. Each cell below gives median / nearest-rank p95 in ms on the retained variant. Wall time runs from host pose preparation through synchronous GPU completion. GPU time covers only the staged GPU work. This is an offscreen research harness with empty scene depth. It excludes Bevy presentation, UI and scene integration.

| Workload | Vulkan wall | DX12 wall | Vulkan GPU | DX12 GPU |
| --- | ---: | ---: | ---: | ---: |
| Near cowboy | 0.80 / 1.04 | 0.96 / 1.28 | 0.20 / 0.21 | 0.23 / 0.24 |
| Full grid · 274 actors | 0.97 / 1.22 | 1.09 / 1.51 | 0.40 / 0.40 | 0.48 / 0.49 |
| Partial grid · 211 actors | 1.32 / 1.86 | 2.21 / 3.16 | 0.93 / 1.09 | 1.68 / 2.53 |
| 10M · 50 actors · serial | 5.02 / 5.94 | 4.94 / 5.81 | 3.19 / 4.20 | 3.65 / 4.62 |
| 10M · 5,000 actors · parallel | 12.16 / 13.41 | 12.79 / 13.86 | 4.24 / 5.24 | 4.82 / 5.84 |

**Gameplay views.** All previous Standard image and winner hashes matched. The near scene plays the cowboy. The grid harness copies captured matrices, so the 7–10 µs grid pose medians measure replay. Use the separate [calibrated LAB BENCH comparison](plan_00018_voxel_rendering.md#lab-bench-and-stage-c-recommendation) for actual ECS playback. No new viewer quality judgement or displayed FPS claim.

- A surface point wins at least one sample within its own actor, before cross-actor composition. The near view had 770 of 1,923 such points. The partial grid submitted fewer points than the full grid (436,478 vs 577,013) but produced more surface points (129,999 vs 106,740). Both built about 702,000 tile references.
- In the partial grid the largest measured GPU intervals were contour delivery (0.42 / 0.89 ms Vulkan / DX12) and shading (0.31 / 0.54 ms). Nearest-first search saved 0.32 / 0.42 ms paired wall time against the original search, beyond 0.16 / 0.15 ms maximum A/A variation. All four pairs on each API improved. Near and full-grid wall changes stayed within noise.

**Stress target.** Ten million was the largest allocated and verified tier. The 50 / 5,000 actor layouts averaged 1.30 / 1.24 million surface points across four phases. Effective GPU throughput at the median was 3.14 / 2.74 billion submitted points per second for 50 actors and 2.36 / 2.08 billion for 5,000 (Vulkan / DX12). These rates count point instances, including occluded ones.

- All four retained cases had zero frames over 16.67 ms in 108 measured frames each. With 5,000 actors the serial control reached 15.95 / 16.76 ms wall p95 with 0 / 8 misses. Parallel preparation saved 2.58 / 3.30 ms paired, beyond 0.77 / 0.42 ms A/A variation. CPU pose medians fell from 5.62 / 5.57 to 2.07 / 2.09 ms including synthetic adaptation. Remaining CPU setup took 5.27 / 5.03 ms. GPU differences stayed within A/A variation. Keep serial for the 50-actor fixture.
- At 5,376 × 3,024, [Stage C](../ref/plan_00018_pose_scale.csv) met the target with 50 actors. In the many-actor series the largest tier meeting it at enlarged resolution was 5M at 3,840 × 2,160 with 2,500 actors (10.82 / 12.02 ms wall p95). At 10M and 5,000 actors every enlarged frame missed (20.88 / 23.27 ms p95). Shading and contour delivery grow with resolution and CPU preparation adds to the serial interval. [8E](#8e--probe-higher-tiers-where-safe) stays deferred.
- Preserve the [full-quality Classic control](../ref/plan_00025_scale.csv). At 10M and 1080p, posed wall p95 was 44.93 / 40.38 ms for 50 actors and 56.38 / 47.52 ms for 5,000. These historical runs include the second billboard layer and predate several optimisations. They cannot isolate the cost of outline style. Enhanced was outside this sweep.

#### 8F verification record

- Use the [Stage C release build](plan_00018_voxel_rendering.md#playback-and-renderer-results) (`5eb4dab2`, confirmed by locked Cargo build and SHA-256). Local evidence lives under `target/compute-rasterisation/acd40fd/review/`. Preflight with `preflight_contour_search`. Run [supervised](../../../tools/gpu-benchmark/supervise.py) with 2,048 MiB peak growth, zero resize overlap, 2,048 MiB reserve and 300 s deadline. All 24 qualifying processes recovered. Peak sampled growth was 491 MiB, compared with 1,531 MiB in the broader Stage C sweep.
- Repeat [Plan 38 gameplay controls](plan_00038_subgroup_and_wave_research.md#7c-whole-view-results) with the [7A scene variables](plan_00038_subgroup_and_wave_research.md#7a-results--standard-contours), omitting `RWR_CONTOUR_COST`. Run `profile_contour_compare` with `RWR_CONTOUR_COMPARE=search`, `RWR_TIER_ORDER=r`, `near`, `full-main` and `partial-main`. Use four A/A pairs then AB, BA, BA, AB (original / nearest-first). For [8D scale](#8d-review-results) set `RWR_PAGES=10`, `RWR_TIER_ORDER=R`, `RWR_POSE_WORKERS=12`, `RWR_POSE_BATCH=16` and run `profile_pose_scale` with Dense and Many. Use three A/A pairs then AB, BA, AB (serial / parallel). Each trial warms 12 frames, measures 36 and profiles passes on 36 separate frames. The CSV retains both sides, maximum absolute A/A median differences, trial median ranges and paired deltas.
- Use `RWR_FUSION_PILOT=1` before timing, then unset it. Check warm-up images outside the clock. [Gameplay](../ref/plan_00038_contour_qualification.csv), [scale](../ref/plan_00025_review_hashes.csv) and [overlapping fading actors](../ref/plan_00025_reject_cross.csv) matched 784 image and 704 winner hash comparisons including repeats, separately per backend. Repeated `verify_actor_tiles` and `profile_shading_waves` with the [8D cross-page settings](#8d-review-results). Four misdirected one-million-point runs were excluded and the dedicated tests rerun.
- Rechecked 80 earlier supervision records and all 496 page/phase references on each 8D and Stage C scale series. Recomputed all 20 Stage C timing rows from raw logs. These hashes verify repeatability against compute references. The [Classic edge exceptions](#stage-5-results) remain. Live scene occlusion, hardware coverage parity, mixed transparency, camera targets, scheduling, fallback and presentation still need integration checks.

## Stage 9 — Integrate with Bevy

- [x] Follow the host’s [camera colour policy](../plan_00027_point_cloud_render_strategies.md#camera-colour-policy). Test native linear blending into `Rgba16Float` alongside the 8-bit sRGB path. Reuse [Plan 35’s transparent panel check](plan_00035_surface_storage.md#sampleable-camera-colour) after voxel composition and verify the final SDR conversion. See [9.6B.3C](#96b3c--qualify-resolution-and-camera-colour) for the staged results and DX12 sRGB limitation.
- [ ] Account for the camera attachments separately from compute scratch when comparing staged and fused skinning.

**Preferred architecture** — Run the voxel rasteriser between Bevy’s opaque and transparent passes. Read the current view’s completed opaque depth so walls and other solid meshes can reject hidden work. Composite opaque voxel colour and depth into the same view before Bevy draws transparent objects. Keep the [Stage 5 fade](#stage-5--restore-outlines-and-surface-opacity) in the transparent phase.

**Control and fallback** — Keep a simpler route that computes winners without reading scene depth and queues opaque composition in `Opaque3d`. Use it for comparisons, devices without suitable depth access and isolated Photographrwr views with no external occluders. Both routes depth-test the final composition.

The [billboard renderer](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) currently queues `DrawBillboard` in `Opaque3d`. In Bevy 0.20.1, `main_opaque_pass_3d` runs before `main_transparent_pass_3d` in `Core3dSystems::MainPass`. These passes consume separate render phases. Queueing an item in `Transparent3d` gives it a place in the sort order. The pipeline still needs explicit blend and depth settings.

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

- [x] Connect the Stage 8 candidate to one offscreen camera first. Prepare point, pose and character inputs. Schedule depth access, voxel compute and opaque composition in order after `main_opaque_pass_3d` and before `main_transparent_pass_3d`. Keep compute outside active graphics passes.
- [x] Verify depth texture usage, format and sample access. Prefer a read-only view of the completed depth attachment. Evaluate a compatible copy if necessary. End compute reads before loading the colour and depth attachments for writing. Check which earlier depth consumers cannot see the later voxel depth.
- [x] Establish a matched control by dispatching before the opaque pass and composing in `Opaque3d`. Choose the route before queueing draws. Record the active route and any fallback reason per view.
- [x] Key visibility, depth and optional colour resources by view. Respect render layers, physical viewport origin, dimensions, target format and sample count. Test two cameras with different poses and viewport offsets, an empty view, resize and camera removal.
- [x] Select exactly one renderer per view and frame. Keep billboards available while pipelines compile or resources are unavailable. Never composite stale winners or submit both paths for the same character.

#### 9.1 results

**Offscreen pilot based on `73b4bac`.** The [test-only adapter](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view.rs) uses the original pink cowboy and Bevy's live skin matrices, world transform, perspective projection and CPU-visible draw. Each render camera owns a Stage 8 Standard runner, its winner page and its depth buffer. For this single-actor pilot, reserve the full viewport up to 640 × 480. Share the device and Stage 8 pipeline bundle. Production settings and normal draws are unchanged.

- Select the route in `RenderSystems::Queue` before `queue_billboards`. Keep the existing phase item available. A per-view marker replaces that actor's billboard draw with the control triangle or skips it for late composition. Warm-up, disabled, unsupported and out-of-scope views use the ordinary path. The pilot builds pipelines synchronously, with one warm-up frame per new allocation.
- Record the voxel commands without submitting them. The late route samples the existing `Depth32Float` attachment after `main_opaque_pass_3d`. It reads all four samples at the physical viewport offset, writes viewport-local depth into the Stage 8 buffer, then ends the compute pass. No texture copy is needed. Bevy submits the rasteriser commands before the triangle reloads colour and depth, writes reverse-Z depth and discards uncovered samples. The control clears the depth input, runs before opaque and draws the same triangle in `Opaque3d`.
- Both routes precede transmission and transparency. Earlier depth and deferred prepasses, their copies and consumers such as prepass-based ambient occlusion cannot see these voxel writes. The late route also cannot occlude work already drawn in the opaque pass. Test actual mesh intersections and depth ties in 9.2.

**Checks on the RTX 5070 Ti.** The supervised Vulkan and DX12 cases passed independently. Both pass orders produced byte-identical final images within each backend. The two cameras used separate 384 × 224 image targets, different render layers and different paused times of `running`. Every coloured pixel stayed inside the viewport.

| Physical viewport | Camera colour | Non-black pixels on both backends |
| --- | --- | ---: |
| 320 × 180 at (16, 8) | 8-bit sRGB | 3,116 |
| 240 × 172 at (60, 24) | Linear RGBA16F | 2,811 at 0.2 s, then 3,223 at 0.05 s |
| Empty layer on camera two | Linear RGBA16F | 0 |
| Camera one resized to 281 × 157 at (32, 20) | 8-bit sRGB | 2,395 |

Camera one stayed byte-identical through the other pose change. Removing camera two released its state. Each compute frame consumed one command buffer and reported zero ordinary billboard submissions. Removing depth sampling switched the late route to the same image as explicitly disabling compute. The control still rendered correctly. Single-sample mode drew billboards and restoring 4× restored the exact resized compute image. This checks routing and final colours on clear backgrounds. It does not establish cross-backend byte equality or verify non-empty scene depth.

**Reproduction.** Build `cargo test --release --locked -p bevy_voxel_anim --lib --no-run --features visibility-probe,bevy/statically-linked-dxc,bevy/multi_threaded`. Set `RWR_DIR` to the game installation, `RWR_CONTOUR_COMPARE=search`, `RWR_TIER_ORDER=r`, `RWR_SAMPLE_WORK=1` and `RWR_BIN_DETAIL=1`. Use `tools/gpu-benchmark/supervise.py` once per backend with a fresh case name and output directory, `--peak-mib 3072 --resize-mib 256 --reserve-mib 2048 --deadline 300` and `-- <test-exe> --ignored --nocapture --test-threads=1 verify_bevy_view`. Local evidence under `target/compute-rasterisation/73b4bac/view/` includes `bevy-203042-vulkan` and `bevy-203044-dx12`. This is a correctness check with synchronous setup and a redundant standalone resolve. Do not use its duration for performance comparisons.

Release plugin tests passed (268 passed, 183 ignored before the two supervised runs). Formatting and the default-feature release check of all plugin targets passed. Release Clippy reported the existing 45 warnings and none in the new adapter.

### 9.2 — Reject hidden samples and compose opaque surfaces

- [x] Start with sample rejection alone. Compare each projected main or outline sample against the matching opaque scene sample before competing for voxel ownership. With reverse-Z and `GreaterEqual`, reject only strictly smaller depth values. Apply the outline bias first. Keep uncovered samples and ties eligible.
- [x] Use the same external occluders for fading characters. Keep the opaque voxel result available behind them and test their final composition against the updated scene depth. Resolve voxel self-occlusion separately from scene rejection.

- [x] Read the winning ID, colour and reverse-Z depth for each covered sample. Output the voxel depth through `@builtin(frag_depth)`. Discard uncovered samples so the fullscreen triangle cannot obscure the background. Preserve the winning outline’s adjusted depth.
- [x] At 4× MSAA, match each winner to its corresponding scene sample before resolve. Compare with single-sample rendering. Test an opaque wall crossing a character, a mesh behind it and transparent geometry passing in front and behind. Check silhouettes, internal contours, skybox and equal-depth ties.
- [x] Compare direct colour lookup from the winning ID with a pre-shaded texture if point pages complicate composition. Measure fullscreen cost in sparse and empty views. Skip composition when there are no candidates.

#### 9.2 results

**Offscreen pilot based on `ab942b6`.** [Scene test](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene.rs) and [isolated replay](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene/replay.rs). Both Vulkan and DX12 passed on the RTX 5070 Ti. The camera looks along −Z from 100 units away. Internal colour is RGBA16F at 384 × 224. Check every sample against the original scene depth, raw ID and depth, shaded surface and hardware depth after composition.

| Fixture | Result on both backends |
| --- | --- |
| Skybox and opaque rear panel | A mesh 42 units behind the origin left the saved character unchanged. The clear reference had 18,251 body samples including 1,152 darkened internal contours, plus 4,128 external outline samples. |
| Slanted wall at Z = 35 | Of 18,251 body samples, 8,268 disappeared and 9,983 kept their exact owner and depth. 50 pixels had both wall and exposed character samples. Uncovered samples preserved the attachment depth. |
| Transparent blue panel | Drawing behind the character preserved all fully covered pixels. Moving it in front tinted 5,386 of them. |
| Single sample | Real single-sample attachments, with the centre repeated in the four internal lanes to isolate coverage. 2,013 pixels differed from 4× in at least one shaded sample. This is a test control only. |
| Depth ties | Feeding the original winners’ depths back as scene depth preserved all raw winners. Moving the scene one representable depth step closer removed every raw winner. |
| Half-opacity overlap | Replayed two independently wall-tested poses at 0 and 0.2 s. The GPU blended 5,116 overlapping samples in front and rejected 3,960 behind the opaque pose. Maximum absolute linear RGB error against the CPU calculation was 0.000636. |

**Keep the post-opaque route.** The normal packed path rejects the nearest result before publishing it. The audit kernel additionally rejects each hidden candidate before its atomic update. Both produced identical raw winners, shaded records and final image bytes within each backend for the second pose. The final 0.2 s wall image on both APIs had BLAKE3 `27e8d417112d001e7b532c519264bd42539eceae235256e8f5ec76ec7dcfdf56`. Retain publication-time rejection pending evidence that the extra depth reads pay for themselves. Standard uses the visible source depth for external ink and the body depth for internal ink. There is no separate Classic billboard bias in this path. Check the destination wall before choosing a contour source. The existing saved tile already holds straight RGBA8 and depth, so the fragment shader needs no point-page lookup or extra pre-shaded texture.

**Isolated GPU cost.** Rotate pass order over 12 warm-ups and 36 measured rounds. Median pass timestamps include clearing and resolving the attachments. The no-draw control measures that overhead alone. The empty triangle uses zero tile heads. The sparse triangle presents the wall-tested cowboy. The live empty view skips composition entirely.

| Backend | No draw | Empty triangle | Sparse triangle |
| --- | ---: | ---: | ---: |
| Vulkan | 4.29 µs | 6.40 µs | 7.04 µs |
| DX12 | 5.25 µs | 6.59 µs | 7.46 µs |

These small-view costs do not predict full-screen performance. The overlap replay uses two frozen pages on a black background with premultiplied blending and depth writes disabled for the second draw. See [9.3](#93-results) for live fading and sorting in Bevy.

**Reproduction.** Use the [9.1 build, environment and guard](#91-results). Run `verify_bevy_scene` and `verify_bevy_view` in separate supervised processes per backend. Evidence under `target/compute-rasterisation/ab942b6/scene/` includes `audit-210550-vulkan`, `audit-210553-dx12`, `bevy-210556-vulkan` and `bevy-210559-dx12`. Formatting, the default-feature plugin check and 268 ordinary release tests passed. Clippy retained 45 existing warnings. Both test cases are opt-in and leave the production renderer unchanged.

### 9.3 — Blend one fading character

- [x] Route the whole fading character, including outlines, into its own surface layer. Leave it out of the opaque winner buffer so a character behind it remains visible. Resolve self-occlusion before applying the effect. Start with a separate target, then restrict storage and drawing to conservative screen bounds.
- [x] Apply the [capsule factor](#stage-5-follow-up--capsule-fade) independently per view. Verify that a fully hidden character leaves no colour, depth or outline behind and a second camera retains its own visibility.
- [x] Sort the composition item using the character’s position. Apply authored alpha and the height mask once in linear colour space. Test boots-to-hat reveal and reverse fade at 0%, 50% and 100%, including a hand crossing the torso. Check the transition back to opaque rendering for popping and leftover depth.
- [x] Verify that a foreground wall still hides the fading character and a rear character shows through it. Compare thin and thick regions against the isolated Stage 5 result. Confirm fully transparent samples leave scene colour and depth untouched.

#### 9.3 results

**Scope.** Based on `28c6595`. The [live adapter](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/live.rs) selects one character per camera. Its ordinary draw is suppressed. A fully hidden actor skips surface work. An opaque actor writes scene depth, while a fading actor resolves its own surface and Standard outlines first. Bevy sorts its single `Transparent3d` item by transformed character centre. Premultiplied linear RGBA16F blends against the 4× scene with reverse-Z depth testing and depth writes disabled. Other actors still draw ordinary opaque billboards.

**Bounds.** At 384 × 224 the padded posed bounds plus the four-pixel shell rounded out to 128 × 224. The saved surface alone fell from 2,752,512 to 917,504 bytes (two thirds less). A matching scissor limits the composite. Solid, half and midpoint sweep images matched the full-view version byte for byte. Near-plane ambiguity allows the full viewport. This pilot rebuilds resources synchronously when the extent changes. Measure reuse and resizing separately before considering production.

**Checks.** The vanilla pink cowboy ran at three paused times (0, 0.1 and 0.2 s). At each sample the CPU reference counted projected billboards and applied the Stage 5 single-surface rule to the winning colour and posed height. It excluded exterior-only ink from the height comparison. The separate whole-image uniform check includes that ink. This compares opacity semantics across different outline styles.

- For 50% sweep progress the CPU reference uses the winning joint-transformed Y, an edge at 110 units and width 165. Across three poses it checked single-voxel coverage and at least eight overlapping layers, including winners within three model units of either hand over torso voxels. Per pose, 1,028–1,198 samples had one point, 7,323–7,582 had at least eight and 707–794 had a hand over the torso. Maximum absolute linear RGB error was 0.00453 on Vulkan and 0.00440 on DX12.
- A uniform half fade matched the linear midpoint between the hidden and solid pictures. Forward and reverse sweeps reproduced the same midpoint and endpoints. An initial opaque transition exposed fractional output alpha on depth-writing exterior ink. Matching opaque alpha to the covered sample fixes the transition. At 99.999% versus solid the biggest difference was one 8-bit step. A temporary in-memory point alpha of 128/255 alone and multiplied by 0.5 matched equivalent uniform fades exactly. Zero authored alpha gave the clear image.
- An opaque wall hid the entire fade. A rear character showed through. Across all midpoint cases maximum linear RGB error was 0.00693 or less against a 0.012 tolerance. Depth before and after the transparent pass matched byte for byte.
- Moving the character and camera past a fixed glass pane reversed the sorted order correctly. **Known limitation.** In a separate test moving the pane alone broke the midpoint check (Vulkan error 0.251). Both backends logged the retained pane at −100 after moving it to −60 in camera space. The character regenerated its sort key. Bevy 0.20.1 queues retained mesh centres during material specialisation. Keep this transform-only case as a diagnostic for 9.4. Do not rely on the retained pane’s order as a reference.
- The proximity check placed a second camera relative to the transformed bind capsule axis. At 18.75 units its factor was 0.5 and the pixels matched manual half opacity. At 12 units no draw or residual image remained. The first camera kept the same opaque image.

**Reproduction.** Use the [9.1 environment and supervisor](#91-results) with `verify_bevy_fade`, `verify_bevy_scene` and `verify_bevy_view` separately per backend. The six supervised cases passed on the RTX 5070 Ti. Evidence under `target/compute-rasterisation/28c6595/fade/` uses Vulkan and DX12 respectively, `fade-214032` and `fade-214036`, `scene-214059` and `scene-214101`, `views-214105` and `views-214107`. The 268 ordinary plugin tests, default-feature release check and workspace formatting passed. Feature-enabled release Clippy retained 45 existing warnings.

**Recommendation.** Keep the sorted draw as the control for disjoint transparent objects. A single centre cannot order intersecting surfaces per sample. Carry the depth and alpha fixtures into [9.4](#94--investigate-overlapping-transparency) before comparing performance. No change to viewer or export behaviour.

### 9.4 — Investigate overlapping transparency

- [x] **9.4A · Independent ghosts.** Reuse the red and blue arms at half opacity. Verify separate Standard winners, equal depths, order reversal and the linear contribution of each cloud.
- [x] **9.4B · Mixed composition.** Feed those GPU pages to Plan 37's shared mesh compositor. Keep the hardware intersection fixture as the control. Check mesh-only, cloud-only and shared coverage.
- [x] **9.4C · Intersections and motion.** Reverse the camera, move the pane independently, check sloped transparent and opaque glass at all twelve probes and exercise moving characters and outlines. Record any limits before optimising.
Continue with [9.4D · Tile binning and dispatch](#94d--tile-binning-and-dispatch), then [9.4E–F · Deep stacks, memory and matched performance](#94ef--deep-stacks-memory-and-matched-performance).

**Shared ordering.** [Plan 37](plan_00037_unified_transparency.md) owns mesh fragment capture and mixed ordering. The compute provider now uses the same sample contract and reference probes as the hardware producer. Keep the single-character sorted draw in 9.3 as a control. Opaque compute experiments and cloud-only overlap can proceed independently. Qualify mixed intersections separately at 4× MSAA.

#### 9.4D — Tile binning and dispatch

Use the [9.4A–C resolver](#94ac-results), [Plan 37 CPU controls](plan_00037_unified_transparency.md#4h--cpu-binning-and-persistent-uploads) and 4× MSAA throughout. Hold the mesh, posed points, sample order and blend rules fixed when comparing paths. Separate correctness captures from timings.

- [x] **9.4D.1 · Measure the existing CPU path.** Record mesh projection and binning time, triangle references, mesh tiles, extra cloud tiles and total scheduled tiles with full-view cloud bounds. Include sparse, intersecting and full-cover cases. Distinguish conservative occupancy from actual sample coverage.
- [x] **9.4D.2 · Tighten the CPU baseline.** Project conservative posed bounds for each cloud, include the Standard outline margin and refresh the provider bounds per view and frame. Preserve all mesh tiles and fall back to the full view when bounds are uncertain. Compare tile counts and CPU costs with D.1. Require identical images on each backend, including motion, camera reversal and screen edges. Keep surface allocation separate from dispatch coverage.

**D.2 review approved · `2419661`.** D.2 is the CPU baseline. D.1 remains the correctness reference and full-view fallback.

- [x] **9.4D.3 · Count, scan and scatter.** Use composable WESL to build per-view GPU lists. Reuse the portable scan and compare the [Plan 38 subgroup strategy](plan_00038_subgroup_and_wave_research.md#checkpoint-c-recommendation) where supported. Check clipped and empty lists, large footprints, deterministic ties, independent cloud winners and capacity. Keep mesh capture on hardware.
- [x] **9.4D.4 · Bounded atomic append.** Compare a single pass against D.3 at matched coverage. Measure contention, unused capacity and temporary storage. Force overflow and verify exact retry or whole-view fallback. Never truncate a transparent stack.
  - [x] **D.4A** — Share D.3’s 128-lane rectangle traversal. Compare four, eight, 16, 32 and 64 slots per tile, including the cloud reservation.
  - [x] **D.4B** — Reject partial output, retry the complete view with D.3 and verify D.2 lists and D.1 images. Force overflow at each capacity.
  - [x] **D.4C** — Compare GPU time, occupancy and storage with sparse, crossing, full and concentrated coverage on Vulkan and DX12. Include retry cost.
- [x] **9.4D.5 · GPU-driven dispatch.** Compact occupied tiles and emit indirect arguments without reading counts back to the CPU. Compare direct and indirect dispatch with identical lists. Handle zero work, limits and overflow. Retain the direct fallback.
  - [x] **D.5A** — Encode capture and resolve on the device. Keep D.1 and D.2 available and gate D.3 recovery with D.4’s overflow flag.
  - [x] **D.5B** — Verify empty, partial and crowded batches, exact retry, image parity and dispatch limits on both backends.
  - [x] **D.5C** — Compare direct and indirect resolve with the same resident lists, hardware commands and fragment budget.
- [x] **[9.4D.5D · Fewer resolve dispatches](#94d5d--fewer-resolve-dispatches).** Test larger batches against the approved eight-batch control before qualification.
- [x] **9.4D.6 · Qualify the alternatives.** Verify parity on Vulkan and DX12. Measure CPU preparation, encoding, GPU passes, synchronisation, total frame cost and peak memory separately. Compare against the accepted CPU baseline and record the decision before 9.4E.
  - [x] Compare the bounded CPU baseline, a CPU batching control and fresh 256-tile GPU queues against D.1 with the same 16 MiB fragment pool.
  - [x] Measure complete serial updates and device waits separately from diagnostic replays. Include queue preparation and submission, capture, resolve and final blend.
  - [x] Check peak use in separate processes, count fixed draws and retry reservations, and recommend a path for review.
- [x] **[9.4D.7 · Reduce GPU queue overhead](#94d7--reduce-gpu-queue-overhead).** Isolate buffer reuse and submission costs before testing on-demand CPU fallback bins.
- [x] **[9.4D.8 · Eliminate redundant hardware capture draws](#94d8--eliminate-redundant-hardware-capture-draws).** Skip tiles without meshes, then test drawing each triangle once per batch.

##### 9.4D.1–2 results

Based on `80f4cc9` · RTX 5070 Ti · 256 × 256 HDR · 4× MSAA · 16 × 16 pixel tiles · one tile per job. The two triangles in each pane can appear in several lists. A tile counts once if any mesh or cloud could contribute, even when every sample ends up empty.

**D.1** reserved all 256 tiles for the mixed view. **D.2** reused each cloud’s posed box, projected it for the current camera, added 4 px for Standard contours and clipped the union to the view. Mesh tiles always survive. Uncertain bounds restore full coverage. The pilot changes dispatch coverage only. Winner storage and surface allocation stay fixed.

| Scene | Triangle references | Mesh tiles | Extra cloud tiles, full → bounded | Total tiles, full → bounded |
| --- | ---: | ---: | ---: | ---: |
| Sparse | 16 | 8 | 248 → 20 | 256 → 28 |
| Crossing | 64 | 32 | 224 → 180 | 256 → 212 |
| Screen edge | 64 | 32 | 224 → 50 | 256 → 82 |
| Tilted | 512 | 256 | 0 → 0 | 256 → 256 |
| Full pane | 512 | 256 | 0 → 0 | 256 → 256 |

**CPU medians in µs.** Alternate full, bounded, bounded, full with six warm-up and 32 measured frames per block, 64 samples per route per backend. Preparation sums mesh projection and binning, cloud projection where used, cloud inclusion and batch planning per frame. Command encoding is separate. Captures were outside the timing windows.

| Scene | Vulkan prep | DX12 prep | Vulkan encoding | DX12 encoding |
| --- | ---: | ---: | ---: | ---: |
| Sparse | 20.8 → 6.4 | 23.3 → 6.1 | 134.8 → 27.8 | 138.2 → 30.3 |
| Crossing | 26.2 → 23.8 | 27.0 → 25.9 | 148.7 → 127.0 | 150.3 → 129.9 |
| Screen edge | 26.7 → 12.6 | 26.9 → 12.2 | 151.4 → 65.1 | 147.7 → 68.4 |
| Tilted | 41.8 → 41.0 | 48.7 → 43.5 | 250.8 → 243.7 | 264.5 → 255.8 |
| Full pane | 41.5 → 40.1 | 43.1 → 45.1 | 249.9 → 250.1 | 252.4 → 247.6 |

Projecting both clouds cost 0.7–1.3 µs at the median. D.1 mesh projection and binning ranged from 2.3 to 28.8 µs on Vulkan and 2.6 to 33.5 µs on DX12. In the sparse case, cloud inclusion alone fell from 13.1 to 2.0 µs and 14.9 to 1.8 µs respectively. Encoding fewer tile jobs saved about 107–108 µs there. Full coverage kept all jobs. Treat small timing differences there as inconclusive. These measurements cover CPU work only.

**Verification.** On each backend the bounded and full images matched byte for byte across the five cases, the near-plane fallback, moving and tilted panes, animated characters and camera reversal. All twelve intersection probes matched the hardware control and coverage metrics matched 9.4A–C. The near-plane case forced all 256 tiles with a small mesh. No changes to production rendering.

**Reproduction.** Use the [9.1 supervisor setup](#91-results) with `RWR_CAMERA_HDR=1`. Run `verify_bevy_bins`, `verify_bevy_ghosts`, `verify_bevy_view`, `verify_bevy_scene` and `verify_bevy_fade` separately on each backend. All ten release runs passed. Local evidence in `target/compute-rasterisation/80f4cc9/bins/` includes the original `full-*` runs, final paired `clean-222927-vulkan` and `clean-222940-dx12` and `match-*` parity logs. Workspace formatting, default voxel release check, 268 voxel and 14 compositor library tests and strict compositor Clippy passed. Feature-enabled voxel Clippy retained 45 existing warnings.

**Approved.** Carry D.2 into D.3 as the CPU comparison and keep D.1 as the fallback and image reference. A single union can still schedule empty space between separated clouds. Hold coverage fixed for the first GPU comparison.

##### 9.4D.3 results

Based on `2419661` · RTX 5070 Ti · Vulkan and DX12 · supervised release probes. The [list builder](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene/ghosts/check/lists.rs) consumes the same clipped tile rectangles as D.2. The CPU still projects the triangles. Each triangle keeps its original rank. The final rectangle reserves the cloud union with a marker that never becomes a mesh draw. Both ghost surfaces remain independent.

1. Count the references to each tile. Reuse the portable 256-lane local scan, check the block totals with either serial or subgroup arithmetic, then apply the block offsets.
2. Scatter into contiguous ranges only if the scan succeeded. A capacity failure suppresses the entire scatter.
3. For verification, read back the headers and IDs, restore stable draw order and check every list against D.2 before hardware capture. D.1 bypasses the trial for full-view image comparison. There is no readback between compute passes.

**Checks.** The bounded scenes scheduled 28, 212, 82, 256 and 256 tiles, exactly matching D.2. D.1 images matched byte for byte within each backend. The twelve intersection probes, depth ties, independent winners, moving pane, animation and camera reversal retained the earlier results. An 8,385-tile grid exercised 33 scan blocks, including a partial tail. Empty and cloud-only lists, a clipped rank, 257 overlapping triangles, exact capacity and one missing entry passed. The last case reported capacity failure with no scattered IDs.

**Isolated GPU time.** Use resident tile rectangles for two triangles covering a two-column pane and one central cloud rectangle. Run two serial controls followed by serial, wave, wave, serial. Each timing block has 12 warm-ups, 36 whole-chain timestamps and a separate 36 detailed samples. The medians below pool the two whole-chain series per variant and include clears, count, scan, offsets and scatter. Larger grids simulate list work only. Projection, CPU validation, readback, capture and resolve are outside the GPU interval.

The first shader assigned one invocation per rectangle. On the 4K grid a single cloud rectangle occupied 8,160 tiles, making one lane traverse them all twice. Serial block totals cost 2,669 µs on Vulkan and 2,478 µs on DX12 for the whole chain. Subgroup totals changed those to 2,659 µs and 2,470 µs. The follow-up gives each rectangle a 128-lane workgroup and distributes consecutive tiles across lanes.

| Grid | Scan blocks | Vulkan serial → wave | DX12 serial → wave | Resident bytes per builder |
| --- | ---: | ---: | ---: | ---: |
| 256 × 256 | 1 | 32.46 → 32.54 µs | 20.16 → 20.22 µs | 3,656 |
| 1920 × 1080 | 32 | 43.22 → 39.06 µs | 32.13 → 26.02 µs | 107,364 |
| 3840 × 2160 | 127 | 74.03 → 55.68 µs | 70.03 → 42.64 µs | 424,176 |

With workgroup traversal, subgroup totals saved 25% on Vulkan and 39% on DX12 at 4K. The single-block difference was under 0.1 µs. These synthetic grids have few large rectangles. Many small triangles could waste lanes. The trial rejects spans beyond the device’s dispatch limit and uses a 4,096-entry budget for the live pilot. The synthetic timing inputs use exact capacity. Neither is a production limit.

**Reproduction.** Follow the [9.1 supervisor setup](#91-results) with `RWR_CAMERA_HDR=1`. Run `verify_bevy_lists`, `verify_bevy_wave_lists`, `profile_bevy_lists` and `verify_bevy_ghosts` separately on each backend. All eight passed. The four GPU routes checked 317 lists of tiles across view updates. Local evidence in `target/compute-rasterisation/2419661/lists/` includes `clock-*` for the initial single-lane traversal, `group-*` and `groupwave-*` for parity, `timed-224916-vulkan` and `timed-224919-dx12` for workgroup timings and `control-*` for CPU regression. All 269 ordinary voxel tests, 15 compositor tests, workspace formatting, default voxel release checks and strict compositor Clippy passed. Feature-enabled voxel Clippy retained 45 existing warnings.

**D.3 approved.** Use 128-lane rectangle traversal for both builders. Keep Plan 38’s portable local prefix with subgroup block totals as the D.3 baseline and serial totals as its portable fallback. Match coverage, capacity checks and ordering in the bounded append experiment. D.5 still needs GPU-driven dispatch. The verification route deliberately rebuilds the CPU lists, reads GPU IDs back and sorts them for the existing hardware encoder. Defer end-to-end comparisons with D.2 to D.6.

##### 9.4D.4 results

Based on `9ad5dd3` · RTX 5070 Ti · supervised release probes. [Bounded append](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene/ghosts/check/lists/append.rs) uses the same projected rectangles, 128-lane workgroups, triangle ranks and cloud marker as D.3. One atomic increment per tile visit reserves a slot. Counters and status clear before the single compute dispatch. The fixed runs replace the count, scan and scatter passes.

**Recovery.** Never consume partial output. A single overflow rejects the entire view. The verification host checks the flag, computes the exact reference count from the input rectangles and retries D.3. The tile budget counts triangle references and the cloud marker. Overflow therefore does not discard transparent layers. The compact retry remains subject to device limits. Empty lists, exact fills and one extra reference passed at all five capacities. A 257-triangle stack survived a retry across 289 tiles. With four slots, two glass panes plus the cloud marker forced a retry on both backends and matched D.1 byte for byte. All five original scenes retained D.2 lists and all twelve intersection probes matched on each backend.

**Measurement.** Compare identical resident inputs with D.3 subgroup totals at 1080p and 4K grid sizes. Run two D.3 controls, then D.3 and 4, 8, 16, 32 and 64 slots in forward and reverse order. Each block has 12 warm-ups, 36 whole-chain GPU timestamps and 36 separate detailed samples. Repeat the sweep and pool 144 whole-chain samples per variant. Values below are medians in µs. Exclude projection, validation, allocation, readback and rendering. For a known overflow, time the failed dispatch and D.3 rebuild back to back. This excludes the host decision and synchronisation, so real recovery can cost more.

| Grid | Scene | API | D.3 | 4 | 8 | 16 | 32 | 64 |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1080p | Sparse | Vulkan | 33.1 | 10.1 | 9.9 | 10.1 | 10.1 | 10.0 |
| 1080p | Sparse | DX12 | 22.2 | 5.7 | 5.6 | 5.6 | 5.7 | 5.7 |
| 1080p | Crossing | Vulkan | 38.5 | 15.0 | 14.4 | 14.7 | 14.3 | 14.5 |
| 1080p | Crossing | DX12 | 26.0 | 9.9 | 9.9 | 9.9 | 10.1 | 10.4 |
| 1080p | Full | Vulkan | 58.5 | 28.1 | 28.3 | 28.4 | 28.4 | 28.6 |
| 1080p | Full | DX12 | 43.0 | 23.8 | 23.8 | 23.8 | 24.1 | 25.2 |
| 1080p | Spread | Vulkan | 31.2 | 10.5 | 10.8 | 10.5 | 10.9 | 12.5 |
| 1080p | Spread | DX12 | 22.0 | 5.7 | 5.7 | 5.7 | 5.7 | 5.7 |
| 1080p | Hot | Vulkan | 31.4 | 41.7† | 42.0† | 41.9† | 10.7 | 10.7 |
| 1080p | Hot | DX12 | 22.2 | 28.1† | 28.1† | 28.1† | 5.8 | 5.7 |
| 4K | Sparse | Vulkan | 33.3 | 10.9 | 10.9 | 10.7 | 11.7 | 13.5 |
| 4K | Sparse | DX12 | 22.2 | 5.7 | 5.7 | 5.7 | 5.7 | 5.7 |
| 4K | Crossing | Vulkan | 55.7 | 28.1 | 28.4 | 28.3 | 28.4 | 28.9 |
| 4K | Crossing | DX12 | 43.3 | 23.7 | 23.6 | 23.6 | 24.3 | 25.3 |
| 4K | Full | Vulkan | 130.3 | 78.4 | 78.3 | 77.9 | 80.9 | 80.7 |
| 4K | Full | DX12 | 110.7 | 78.6 | 78.6 | 78.5 | 79.9 | 84.5 |
| 4K | Spread | Vulkan | 33.2 | 10.8 | 10.9 | 10.5 | 10.8 | 10.7 |
| 4K | Spread | DX12 | 22.2 | 5.8 | 5.7 | 5.7 | 5.7 | 5.9 |
| 4K | Hot | Vulkan | 33.4 | 44.0† | 44.2† | 43.9† | 10.9 | 10.8 |
| 4K | Hot | DX12 | 22.3 | 28.4† | 28.4† | 28.4† | 5.7 | 5.7 |

† Includes the failed append and compact retry. Spread uses 32 disjoint 8 × 8 tile rectangles. Hot stacks all 32 on the same 64 tiles. Both add the same separate cloud rectangle and make 2,112 visits. With 32 slots their medians differ by at most 0.2 µs after rounding. Overflow dominated the difference at smaller capacities. Do not extrapolate to arbitrary contention or rank near-ties. The largest gap between repeated D.3 controls was 5.17 µs on Vulkan and 0.91 µs on DX12.

**Storage.** Each tile needs a four-byte counter and four bytes per slot. The three-rectangle cases add 64 bytes for input and four for status. The 4K crossing fixture used 8,700 slots. GPU buffer payloads exclude allocator overhead, validation copies, the separate retry and surface storage.

| Slots | 1080p payload | 4K payload | Unused 4K crossing slots |
| ---: | ---: | ---: | ---: |
| 4 | 0.16 MB | 0.65 MB | 93.29% |
| 8 | 0.29 MB | 1.17 MB | 96.64% |
| 16 | 0.55 MB | 2.20 MB | 98.32% |
| 32 | 1.08 MB | 4.28 MB | 99.16% |
| 64 | 2.12 MB | 8.42 MB | 99.58% |

D.3 used 0.11 MB at 1080p and 0.42 MB at 4K for crossing. The 32-slot trial also left 92.96% of slots unused for the full 4K pane. Its advantage is avoiding the extra passes and retries. Small scenes with little overlap could use fewer slots if memory becomes important.

**Reproduction.** Use [9.1 supervision](#91-results), HDR, a 3,136 MiB peak estimate, 256 MiB resize margin and 2,048 MiB reserve. Run `verify_bevy_append`, `profile_bevy_append` twice, `verify_bevy_lists` and `verify_bevy_wave_lists` separately on each backend. All ten passed. Evidence in `target/compute-rasterisation/9ad5dd3/append/` includes `parity-*`, `profile-*`, `repeat-*`, `portable-*` and `wave-*`. All 270 ordinary voxel and 15 compositor tests passed, along with workspace formatting, default voxel release checks and strict compositor Clippy. Feature-enabled voxel Clippy retained 45 existing warnings.

**D.4 approved.** Use 32 slots per tile for research. This was the smallest capacity that avoided retry throughout the timing sweep. Revisit 16 slots on representative game scenes. They could be sufficient at half the ID storage cost, but the concentration of references in real play is still unknown. Retain D.3 for exact recovery and as a comparison. Keep D.2 and D.1 for verification. D.5 must prevent partial draws on overflow before removing the host check. Qualify the end-to-end cost and memory before production use.

##### 9.4D.5 results

Based on `8777617` · RTX 5070 Ti · 256 × 256 HDR · 4× MSAA. The [queue builder](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/test_support/tile_queue.wesl) assigns compact slots **within each batch of 32 physical tiles**. This batch size is independent of the 32 references per tile in D.4. Every occupied tile gets four sample slices. An empty batch emits zero Z groups. The direct control dispatches all 128 slices and rejects padded origins outside the viewport.

[Hardware capture](../../../crates/bevy_msaa_oit/src/gpu/queued.rs) keeps one fixed scissor and indirect draw per physical tile. Empty tiles have zero instances. The [vertex shader](../../../crates/bevy_msaa_oit/src/gpu/queued.wgsl) looks up the original triangle rank for depth ties and gives cloud reservations zero area. Both modes use a 4 MiB fragment pool, the same hardware sample depths and the existing per-sample resolve. The normal D.2 path also handles an inadequate fragment budget or a queue capacity rejection. Both cases matched D.1 on both backends.

**Recovery.** A rectangle visits each tile at most once. Up to 32 spans, including the cloud reservation, cannot overflow. Above that bound, reserve D.3 capacity from the rectangle areas. The GPU emits five indirect dispatches with zero work on success or a complete rebuild on overflow. All tiles switch together. An exact-list failure suppresses capture and resolve and rejects the overlay. No list or count crosses back to the CPU before use. The existing final status report remains.

**Checks.** Vulkan and DX12 matched D.1 byte for byte on the bounded fixtures. They included near-plane coverage, sparse, edge, crossing, tilted and full panes, a forced four-slot retry through two panes, moving glass, sloped depth and animated characters. Standalone checks inspected the finished commands, dense slot assignments, origins and all IDs on a 17 × 17 grid. They covered zero visits, the last partial batch, 32 and 33 references, single-tile and whole-view overflow and unnecessary retries. Host checks covered buffer size, dispatch limits and integer overflow.

**Matched dispatch comparison.** Each 256 × 256 view has eight batches. Freeze the queue per fixture, confirm byte equality against D.1 and between modes, then sample direct → indirect → indirect → direct. Each block has six warm-up frames and 32 frame-tagged samples. The table reports medians of the GPU `mesh_batches` span in µs across three supervised runs per backend, 192 samples per cell. This includes scratch resets, hardware capture and resolve. It excludes queue preparation, the final blend and CPU work.

| Case | Occupied / 256 | Vulkan direct | Vulkan indirect | DX12 direct | DX12 indirect |
| --- | ---: | ---: | ---: | ---: | ---: |
| Sparse | 28 | 124.42 | 123.14 | 110.59 | 253.44 |
| Edge | 82 | 138.24 | 138.75 | 135.17 | 282.75 |
| Crossing | 212 | 143.10 | 143.36 | 143.49 | 286.72 |
| Full | 256 | 172.29 | 170.11 | 159.74 | 306.69 |

**D.5A–C approved · `298d8fe`.** Retain padded direct resolve on the GPU queue as the baseline. Keep indirect as an experimental comparison. Vulkan moved by at most 2.18 µs across the four medians. DX12 added 143–148 µs even though sparse dispatch eliminated 89% of the sample groups. The full case launched equal work and still slowed down. This points to a cost associated with indirect submission, validation or synchronisation. The measurements cannot isolate its cause.

Keep D.2 as the CPU baseline. The D.5 pilot still constructs CPU bins for verification and fallback, submits list building separately and encodes one scissor and draw per physical tile. It removes the mid-frame list readback, but cannot establish an end-to-end win. In D.6 include these costs, exact-retry reservations, the larger pool and the cost of empty draws. Check scaling before taking this command pattern to larger views.

**Reproduction.** Follow [9.1 supervision](#91-results) with HDR, a 3,200 MiB peak estimate, 256 MiB resize margin and 2,048 MiB reserve. Select each test separately with the full name from `--list` and `--exact`. Run `verify_bevy_queue`, `verify_bevy_queue_fallback` and `profile_bevy_queue` on each backend. Rechecked `verify_bevy_append` and `verify_bevy_ghosts` too. Under `target/compute-rasterisation/8777617/dispatch/`, see `checked-*`, `budget-*` and the three timestamp series `profile-*`, `repeat-*` and `paired-*`. The first two series preceded the capacity fallback check. The third confirmed the result with it enabled. Exclude `fallback-233145-vulkan`. Its substring filter selected two tests and the supervisor rejected the second admission. Recovery passed and individual reruns succeeded.

All 271 ordinary voxel tests and 15 compositor tests passed. Workspace formatting, the default voxel release check for all targets and strict compositor Clippy passed. The feature-enabled voxel lint run retained 45 existing warnings. No viewer defaults changed.

##### 9.4D.5D — Fewer resolve dispatches

Can larger batches recover the DX12 penalty while retaining the benefit of skipping empty tiles? Test both dispatch modes at every batch size. The [current loop](../../../crates/bevy_msaa_oit/src/gpu/queued.rs) reuses the same heads, origins and fragment pool after each resolve. Capture a larger group of tiles into distinct slots before resolving it. Simply delaying the existing resolves would overwrite live fragments.

**Lead from D.5.** At eight resolves, the DX12 difference averaged roughly 18 µs per dispatch if distributed evenly. Check that assumption. In a follow-up Vulkan sparse run, enabling `WGPU_VALIDATION_INDIRECT_CALL=1` changed direct / indirect medians from 124.29 / 122.37 µs to 173.31 / 194.43 µs. Both modes use indirect hardware draws. The experiment implicates validation overhead but leaves the DX12 cause open. Keep DX12 validation enabled for correct shader built-ins. See `control-233755-vulkan` and `validation-233759-vulkan` under the D.5 evidence directory.

| Tiles per batch | Resolves at 256 × 256 | Primary fragments at full coverage | Scope |
| ---: | ---: | ---: | --- |
| 32 | 8 | 1 MiB | Approved direct control and indirect comparison |
| 64 | 4 | 2 MiB | First wider batch |
| 128 | 2 | 4 MiB | Current [origin table](../../../crates/bevy_msaa_oit/src/mesh.wgsl) limit |
| 256 | 1 | 8 MiB | Optional separate layout if two resolves show promise |

- [x] **Batch layout.** Vary physical tiles per batch independently of D.4’s 32 references per tile. Keep 16 × 16 tiles, four samples, one hardware scissor and draw per physical tile, and the same per-sample ordering. Update compact slot allocation, headers, head offsets, indirect arguments and bounds together. Check workgroup and storage limits before allocating.
- [x] **Memory and parity.** Each fully occupied tile reserves 1,024 primary nodes of 32 bytes each. At 128 tiles the original 4 MiB pool leaves no spill space at full coverage. Repeat the 32-tile baseline with the same larger pool as each challenger and report peak cost separately. Match D.1 images on both backends, including overlapping panes, empty and partial batches, moving clouds, exact D.3 retry and CPU fallback. Never truncate a stack to fit.
- [x] **Paired measurements.** Reuse D.5 supervision, fixtures and frame-tagged direct → indirect → indirect → direct blocks. Freeze identical lists and commands within each pair. Report capture plus resolve medians, tail times, occupied slots and dispatch counts. Compare the indirect penalty at each width and the absolute cost against eight direct resolves. Fewer batches also reduce clears and pass transitions. If attribution remains unclear, isolate dispatch count with fixed total compute work and no mesh capture.
- [x] **Review before D.6.** Qualify [256-tile direct resolve](#94d5d-results) with the measured 16 MiB pool. Retain 128 tiles for smaller budgets, 32 tiles as the control and D.2 as the CPU baseline.

##### 9.4D.5D results

Based on `ba1d33c` · RTX 5070 Ti · 256 × 256 HDR · 4× MSAA · two independent ghost winners and one glass pane. All widths use 32 references per tile and the **same 16 MiB fragment pool**, including the new measurement of the 32-tile control. The earlier D.5 comparison used 4 MiB. The experimental [queue](../../../crates/bevy_msaa_oit/src/gpu/queued.rs) assigns a scissor and indirect draw to every physical tile. A wider batch shares one pool reset, hardware capture pass and compute resolve across more tiles. The total draw count stays at 256. The 32, 64 and 128 variants use the original 128-origin header. The 256 variant uses a separate shader layout and matching head offset.

**Correctness and cost.** All four widths matched D.1 byte for byte on both backends, including a near-plane view, overlapping panes, tilted depth and moving clouds. The 17 × 17 grids passed empty, partial and overflow checks. Both backends also passed the image checks for exact D.3 retry and CPU fallback. At full coverage the primary nodes consume 1, 2, 4 or 8 MiB of the fixed pool, leaving 15, 14, 12 or 8 MiB to absorb additional fragments. The corresponding per-sample head arrays require 128, 256, 512 or 1,024 KiB. These are allocation sizes, independent of whole-board telemetry.

**GPU capture and resolve.** Each cell reports median / nearest-rank p95 in µs for the `mesh_batches` span. Compare the same resident queue and commands in direct → indirect → indirect → direct order, with six warm-up updates per block and 32 tagged samples per block. This excludes list building, CPU encoding, final blend and presentation.

The final runs swept 32 → 256 → 64 → 128 tiles and then reversed the order. Each cell combines 128 samples. Column headings give occupied tile counts. Peak growth is the larger whole-board increase over idle across the two profiling processes for each width and backend. Each process measured both modes.

| Backend | Tiles | Resolves | Sparse (28) | Edge (82) | Crossing (212) | Full (256) | Peak growth |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| DX12 direct | 32 | 8 | 112.4 / 118.8 | 137.2 / 145.9 | 145.2 / 153.3 | 165.4 / 177.9 | 193 MiB |
| DX12 indirect | 32 | 8 | 252.2 / 257.3 | 279.0 / 295.4 | 280.3 / 294.1 | 303.4 / 318.5 | shared |
| DX12 direct | 64 | 4 | 65.0 / 69.4 | 75.0 / 81.2 | 81.9 / 87.6 | 97.0 / 101.6 | 190 MiB |
| DX12 indirect | 64 | 4 | 134.9 / 139.3 | 146.2 / 151.3 | 155.4 / 164.4 | 167.4 / 174.6 | shared |
| DX12 direct | 128 | 2 | 42.0 / 44.0 | 46.8 / 49.2 | 51.8 / 55.3 | 62.2 / 66.3 | 190 MiB |
| DX12 indirect | 128 | 2 | 77.8 / 80.4 | 80.4 / 83.7 | 91.1 / 96.5 | 100.9 / 105.7 | shared |
| DX12 direct | 256 | 1 | 26.4 / 29.2 | 30.7 / 31.5 | 34.6 / 39.7 | 44.5 / 48.9 | 194 MiB |
| DX12 indirect | 256 | 1 | 44.0 / 46.6 | 48.4 / 50.7 | 54.0 / 60.9 | 64.5 / 70.4 | shared |
| Vulkan direct | 32 | 8 | 123.9 / 128.5 | 138.8 / 142.1 | 143.1 / 147.2 | 172.5 / 180.2 | 240 MiB |
| Vulkan indirect | 32 | 8 | 123.1 / 126.5 | 138.6 / 142.1 | 143.4 / 148.5 | 169.7 / 182.8 | shared |
| Vulkan direct | 64 | 4 | 67.6 / 70.7 | 70.7 / 72.4 | 78.8 / 80.1 | 105.7 / 109.3 | 241 MiB |
| Vulkan indirect | 64 | 4 | 64.8 / 67.3 | 70.7 / 71.7 | 77.8 / 80.9 | 105.7 / 109.3 | shared |
| Vulkan direct | 128 | 2 | 39.7 / 41.7 | 39.9 / 43.0 | 46.1 / 48.9 | 75.8 / 79.6 | 242 MiB |
| Vulkan indirect | 128 | 2 | 38.7 / 41.0 | 39.9 / 42.8 | 45.8 / 49.2 | 75.5 / 79.9 | shared |
| Vulkan direct | 256 | 1 | 24.3 / 24.6 | 25.6 / 26.6 | 31.5 / 32.0 | 59.4 / 61.4 | 243 MiB |
| Vulkan indirect | 256 | 1 | 22.3 / 24.6 | 25.6 / 26.6 | 31.5 / 32.0 | 59.4 / 61.2 | shared |

**Dispatch-only control.** A separate compute test wrote and verified 262,144 words in disjoint slices with 4,096 workgroups in total. Each dispatch had its own pass. There were no mesh draws, list construction or fragment clears. Times below are GPU medians in µs across 72 samples per mode. The largest gap between repeated direct controls was 0.78 µs. The validation run explicitly set `WGPU_VALIDATION_INDIRECT_CALL=1` on Vulkan. DX12 retained its normal validation throughout.

| Dispatches | DX12 direct / indirect | DX12 extra per dispatch | Vulkan direct / indirect | Vulkan with validation, direct / indirect |
| ---: | ---: | ---: | ---: | ---: |
| 8 | 29.92 / 165.76 | 16.98 | 48.80 / 41.70 | 48.86 / 73.89 |
| 4 | 13.98 / 84.32 | 17.58 | 24.38 / 21.31 | 24.35 / 37.86 |
| 2 | 7.15 / 45.01 | 18.93 | 14.05 / 13.31 | 14.13 / 19.62 |
| 1 | 3.30 / 23.04 | 19.74 | 7.65 / 7.50 | 7.70 / 10.18 |

The DX12 penalty persists without hardware capture and falls roughly in proportion to the dispatch count. The isolated test supports a per-dispatch cost. It cannot separate wgpu validation, resource transitions and driver execution. The mixed test also benefits from reducing repeated resets and switches between capture and compute.

**D.5D approved · 27 December 2026.** Carry **256 tiles with padded direct resolve** into D.6 on both backends. Compared with 32 tiles, direct medians fell 66–82% on Vulkan and 73–78% on DX12. All eight backend and fixture pairs improved in both run orders, including p95 on the pooled samples. With 256 tiles, indirect saved about 2 µs on sparse Vulkan and added 18–20 µs on DX12. Keep it experimental. Retain 128 for smaller budgets and the existing layout, 32 as the approved control, and D.2 for CPU fallback.

One resolve covers this 256 × 256 fixture. A dense 1080p view would still need 32 batches and 4K would need 127, with one draw per physical tile. Qualify CPU preparation, queue construction, encoding, memory and complete frames against D.2 before changing defaults. Check how often real overlaps consume the remaining spill capacity and how to reduce batch width safely when budgets are smaller.

**Reproduction.** Use the [9.1 supervised release setup](#91-results), HDR, 3,264 MiB peak allowance, 256 MiB resize margin and 2,048 MiB reserve. Set `RWR_RESOLVE_TILES` to 32, 64, 128 or 256 in the test process. Run `verify_bevy_queue`, `verify_bevy_queue_fallback` and `profile_bevy_queue` separately with `--exact` as in D.5. Use `profile_queue_dispatches` for the standalone control. Evidence lives under `target/compute-rasterisation/ba1d33c/widths/`. The initial `a-*` runs justified the 256-tile extension. Keep those measurements separate from the final comparison. Use `b-*` for the final verification and first sweep, `c-*` for the reverse sweep, `iso-alone-*` for the standalone comparison and `validation-alone-*` for the validation check. All supervised runs recovered. The final release checks passed 272 ordinary voxel tests and 15 compositor tests, workspace formatting, all-target voxel checks and strict compositor Clippy. Feature-enabled voxel Clippy retained its existing 45 warnings.

##### 9.4D.6 results

**D.6 approved · 27 December 2026.** Carry **bounded CPU lists with 128-tile batching** into 9.4E as the practical baseline. Retain D.2 unbatched and D.1 as controls. Keep the GPU queue with 256-tile direct resolve for research. Test reusing queue buffers and recording list construction into the existing submission before scaling one indirect draw per physical tile to larger views. Leave viewer and export defaults unchanged.

**What changed.** On `fa4d1aa` plus the [qualification fixture](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene/ghosts/check/lists/queue/qualify.rs), every frame rebuilds its lists. All paths use two independent arm surfaces, one glass pane, 256 × 256 HDR, 4× MSAA, 16 × 16 tiles and the same 16 MiB mesh pool. D.2 resolves each occupied tile separately. The extra CPU control uses the existing `TileBatching::default()` without merging runs or instancing triangles. It isolates the benefit of grouping work while keeping the CPU lists. The GPU candidate still builds CPU fallback bins, then allocates, encodes and submits its queue separately.

**Complete serial frames in ms.** Each cell gives median / nearest-rank p95 / median final device wait. The wait includes completion callbacks and is part of the frame. It excludes any earlier stalls. Each route has four fresh processes with eight warm-ups then 64 measured updates per scene, 256 samples per cell. Noise is the largest absolute difference in three pairs of D.2 control medians. The last column compares paired process medians for the two batched routes. Positive means the GPU queue took longer. Parentheses count GPU wins.

| API · case | D.2 | CPU batched | GPU queue | D.2 noise | GPU minus CPU batched |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan · Sparse | 2.878 / 3.384 / 0.898 | 2.084 / 2.593 / 0.536 | 2.253 / 2.720 / 0.472 | 0.084 | +0.184 (1/4) |
| Vulkan · Edge | 4.498 / 5.283 / 1.706 | 2.275 / 2.700 / 0.596 | 2.402 / 2.816 / 0.525 | 0.347 | +0.134 (0/4) |
| Vulkan · Crossing | 7.608 / 8.519 / 3.322 | 2.329 / 2.703 / 0.715 | 2.402 / 2.867 / 0.602 | 0.421 | +0.052 (2/4) |
| Vulkan · Tilted | 15.319 / 18.630 / 5.113 | 2.542 / 3.214 / 0.766 | 2.453 / 2.936 / 0.667 | 1.421 | -0.052 (4/4) |
| Vulkan · Full | 16.743 / 18.006 / 5.503 | 2.470 / 2.904 / 0.798 | 2.553 / 3.035 / 0.717 | 0.261 | +0.150 (1/4) |
| DX12 · Sparse | 3.294 / 4.003 / 0.577 | 2.504 / 3.025 / 0.432 | 2.830 / 3.503 / 0.341 | 0.087 | +0.292 (0/4) |
| DX12 · Edge | 5.090 / 5.856 / 0.912 | 2.604 / 3.227 / 0.454 | 2.845 / 3.976 / 0.367 | 0.408 | +0.137 (1/4) |
| DX12 · Crossing | 7.806 / 9.854 / 1.470 | 2.625 / 3.163 / 0.558 | 2.979 / 3.979 / 0.460 | 0.495 | +0.273 (0/4) |
| DX12 · Tilted | 11.746 / 16.604 / 2.144 | 2.819 / 3.479 / 0.576 | 2.885 / 3.555 / 0.463 | 0.535 | +0.105 (1/4) |
| DX12 · Full | 12.024 / 15.249 / 2.304 | 2.694 / 3.252 / 0.576 | 3.089 / 3.849 / 0.471 | 0.254 | +0.389 (0/4) |

Both batched routes beat D.2 in all 40 paired comparisons apiece, beyond the measured D.2 variation in every pair. CPU batching had the lower pooled median and p95 in nine of ten cases. The GPU queue won all four tilted Vulkan comparisons. Its advantage there was small and the D.2 noise estimate does not establish significance between the batched paths. Treat close rankings as provisional. These are offscreen Bevy updates on an RTX 5070 Ti with driver 617.42, not viewer frame rates.

**Separate diagnostic replay in µs.** Triples follow the same D.2 / CPU batched / GPU queue order. Only the GPU queue has builder columns. Each median covers 32 updates. Prep sums projected bounds, bins, cloud inclusion, headers including planning, geometry upload preparation and scratch bindings. Encoding covers tile commands. The host builder includes allocation, encoding and submission of the extra command buffer. Its GPU interval covers append and queue packing. Measure capture and resolve together, then final blend. CPU and GPU work overlap, so these columns cannot be added to reconstruct wall time.

| API · case | Host prep | Host builder | Host encoding | GPU builder | GPU capture + resolve | GPU blend |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan · Sparse | 28.4 / 28.0 / 22.1 | 122.3 | 28.1 / 10.0 / 19.9 | 13.3 | 306.4 / 19.8 / 24.3 | 7.2 / 6.9 / 6.9 |
| Vulkan · Edge | 34.9 / 32.0 / 25.7 | 132.2 | 65.2 / 10.6 / 20.0 | 13.2 | 958.2 / 22.5 / 25.3 | 7.2 / 7.2 / 7.2 |
| Vulkan · Crossing | 45.5 / 38.7 / 35.0 | 107.3 | 127.7 / 13.0 / 21.4 | 13.4 | 2306.0 / 46.1 / 31.5 | 7.6 / 7.2 / 7.2 |
| Vulkan · Tilted | 63.2 / 54.4 / 47.4 | 122.5 | 243.7 / 19.3 / 19.4 | 13.8 | 3466.6 / 64.4 / 47.1 | 8.4 / 7.9 / 7.9 |
| Vulkan · Full | 65.9 / 55.3 / 49.8 | 130.7 | 249.1 / 18.9 / 19.2 | 13.9 | 3605.4 / 73.6 / 58.1 | 9.0 / 8.4 / 8.4 |
| DX12 · Sparse | 62.5 / 59.2 / 40.5 | 168.9 | 27.9 / 9.9 / 19.3 | 8.5 | 155.8 / 13.3 / 25.3 | 10.2 / 11.3 / 11.5 |
| DX12 · Edge | 70.3 / 60.6 / 46.5 | 179.4 | 67.2 / 11.6 / 20.6 | 8.3 | 506.0 / 19.2 / 31.0 | 11.3 / 11.5 / 11.0 |
| DX12 · Crossing | 80.7 / 72.0 / 53.2 | 177.8 | 129.8 / 14.2 / 19.9 | 8.4 | 1105.7 / 34.0 / 33.5 | 19.2 / 11.0 / 11.5 |
| DX12 · Tilted | 98.2 / 82.5 / 68.7 | 176.3 | 278.3 / 19.1 / 19.3 | 8.9 | 2074.1 / 46.5 / 40.2 | 12.8 / 11.3 / 11.6 |
| DX12 · Full | 96.1 / 84.2 / 72.1 | 179.9 | 254.7 / 21.4 / 20.8 | 9.1 | 2229.4 / 51.6 / 45.2 | 12.9 / 11.3 / 11.5 |

On the full pane the GPU queue saved about 16 µs Vulkan and 6 µs DX12 in capture and resolve relative to CPU batching. Its host builder alone took about 131 and 180 µs respectively. The shorter final wait did not consistently offset that cost. These timings do not separate allocation from driver submission.

**Work and storage.** Sparse, edge, crossing, tilted and full scheduled 28, 82, 212, 256 and 256 tiles. CPU batching issued 1, 1, 2, 2 and 2 resolves and 16, 64, 64, 512 and 512 direct draws. The GPU queue always issued one padded resolve and 256 indirect draws, including 228, 174, 44, 0 and 0 empty draws. The two triangles and cloud reservation fit 32 slots. No exact retry storage was needed in the timed scenes.

- The largest head arrays were 4 KiB for D.2, 512 KiB for CPU batching and 1 MiB for the GPU queue. A full GPU batch leaves 8 MiB of spill space. A single pane cannot establish deep-stack capacity.
- The three-span GPU queue also requested 44,136 bytes for inputs, configuration, append buffers, headers, commands and mapping. Above 32 spans reserve another 80 bytes for the retry gate plus the D.3 buffers even if the GPU ultimately skips recovery. At this grid size that adds 3,080 bytes for counts, headers, one scan sum and status, 16 bytes per input including its header, and four bytes per exact reference (minimum one). This list recovery is separate from mesh fragment pool overflow.
- Across the four measured processes per route, sampled whole-board peak growth above idle was 209–468 / 230–295 / 219–343 MiB Vulkan and 179–431 / 170–235 / 182–313 MiB DX12. These peaks include setup, reference captures, other applications and allocator variation. They cannot distinguish the sub-MiB differences between head arrays.

**Checks and reproduction.** All routes matched the D.1 image bytes for every scene on their own backend. The queue built once per measured update. Separate reruns of `verify_bevy_queue` and `verify_bevy_queue_fallback` passed on both APIs, including forced exact retry, budget fallback, animation and camera reversal.

Use the [D.5D release setup](#94d5d-results) with `RWR_RESOLVE_TILES=256` and one of `RWR_QUALIFY=cpu`, `batched` or `queued`. Run `qualify_bevy_queue` with its exact test name. Run three CPU A/A pairs then CPU → queued → batched, its reverse, queued → batched → CPU and its reverse. Use `diagnose_bevy_queue` separately for CPU samples, frame-tagged GPU spans and delayed queue query readback. The supervised budget was 3,264 MiB plus 256 MiB for resize with 2,048 MiB reserve. Evidence under `target/compute-rasterisation/fa4d1aa/qualification/` uses `a*` for A/A, `r0–r3` for wall measurements and `diag-*` for profiles (binary SHA-256 prefix `D5BDC0D1`). Exclude pilots and verification from the timings. Both final GPU diagnostic reruns passed after tightening timestamp-pair validation (`938F3021`). All 50 supervised processes recovered. Release tests passed for the voxel plugin (272), compositor (15) and harness (12). Workspace formatting and strict compositor and harness Clippy passed. Feature-enabled voxel Clippy retained its existing 45 warnings.

##### 9.4D.7 — Reduce GPU queue overhead

Can a fresh GPU queue beat the [approved 128-tile CPU baseline](#94d6-results) once we reuse storage, avoid a separate submission and skip redundant CPU binning? In D.6 the host builder took 107–132 µs on Vulkan and 169–180 µs on DX12. The GPU spent 8–14 µs building lists. The host interval includes allocation, encoding and submission, so measure their contributions before attributing the gap.

Keep D.1 as the image reference and D.6 at `43ebfeb` as the starting point. Hold the GPU path at 256 tiles per padded direct resolve, 32 slots per tile, exact D.3 retry and a 16 MiB fragment pool. Rebuild lists every frame. Keep the viewer and exports unchanged.

| Trial | Queue buffers | Submission | CPU fallback bins |
| --- | --- | --- | --- |
| D.6 GPU control | Fresh | Separate | Always |
| D.7A | Persistent | Separate | Always |
| D.7B | Fresh | Bevy | Always |
| D.7C | Persistent | Bevy | Always |
| D.7D | Best verified variant | As selected | On demand |

- [x] **D.7A · Reuse buffers and bind groups.** Give each view its own queue storage for span inputs, configuration, counts, IDs, overflow status, headers, commands and mapping. Budget retry storage separately. Start with exact sizes. Reuse compatible bindings, grow safely and release stale views or device resources. Count allocations, bind group rebuilds, uploads, clears and retained bytes.
  - [x] Reset counters and failure flags each frame. Overwrite every active command, including empty draws. Test full → sparse → empty → full, overflow → normal, resize, two views and view removal.
  - [x] Check logical lengths before reusing larger allocations. [List construction](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/test_support/tile_lists.wesl) identifies the cloud by the final rectangle and [queue packing](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/test_support/tile_queue.wesl) tests the count array length. Bind active ranges or pass explicit lengths so spare capacity cannot become work.
- [x] **D.7B · Share Bevy’s submission.** Isolate submission cost with fresh buffers. Separate preparation from recording in the [queue builder](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene/ghosts/check/lists/queue.rs). Record append, gated retry and packing before the first queue consumer in the [view encoder](../../../crates/bevy_msaa_oit/src/render.rs). Remove the builder’s explicit submit. Check ordering, submission counts and any lost CPU/GPU overlap. Keep list counts on the device.
- [x] **D.7C · Combine A and B.** Compare all four combinations above against the same CPU control. Check that no view or in-flight update overwrites another’s inputs. Measure how much each change saves alone and together before choosing the D.7D candidate.
- [x] **D.7D · Build fallback bins on demand.** Preserve projection, triangle rank, conservative cloud bounds and admission checks. Produce spans directly on eligible views. Build CPU lists only when the GPU route is unavailable or rejected before capture. Force unsupported limits, insufficient budgets and overflow. Preserve exact GPU retry and whole-view failure on unrecoverable errors. Never present partial output or introduce a synchronous count readback.
- [x] **D.7E · Qualify end to end.** Repeat the [D.6 fixtures and supervision](#94d6-results) on Vulkan and DX12. Require byte parity per backend, moving and reversed views, and recovery checks before timing. Measure A/A noise on the batched CPU baseline, then use balanced run orders. Report serial median, p95, device wait, host preparation and encoding, GPU passes, retained memory and peak growth including resize overlap. Keep profiling separate from wall timings.

**D.7A–C selection · `43ebfeb` plus trial changes.** Pre-qualification profiles on the five D.6 scenes measured host queue preparation, including recording on either encoder. Per-scene medians in µs follow. These isolate builder overhead. Complete-frame qualification follows in D.7E.

| Backend | Fresh, separate | A · Reuse | B · Shared submit | C · Both |
| --- | ---: | ---: | ---: | ---: |
| Vulkan | 108–118 | 79–84 | 27–30 | 5–6 |
| DX12 | 176–198 | 112–118 | 66–74 | 12–14 |

Carry C into D.7D. On each API, 230 queue builds in the diagnostic process used eight buffers and two bind groups with reuse, versus 1,840 and 460 fresh. Each route uploaded 230 span arrays and cleared 460 counter and failure buffers. Recording on Bevy’s encoder removed all 230 explicit builder submissions. All four combinations passed the moving, reversed and exact-retry checks. Two independent schedulers fed one encoder over six updates without intermediate CPU waits. Their commands matched after resizing from 16 × 16 to 17 × 17 and 3 × 3 tiles. The retained recording was released with its owner.

**Review before [9.4E](#94ef--deep-stacks-memory-and-matched-performance).** Retain 128-tile CPU batching unless a candidate delivers a repeatable complete-frame benefit beyond noise with acceptable memory and fallback behaviour. Record backend differences and remaining limits, including one indirect draw per physical tile. The 256 × 256 pilot alone cannot establish scaling at larger resolutions.

##### 9.4D.7 results

**Recommendation for review · Keep 128-tile CPU batching for [9.4E](#94ef--deep-stacks-memory-and-matched-performance).** Use D.7D as the GPU comparison. Persistent buffers, recording on Bevy’s encoder and building CPU bins only on rejection removed most of the host queue cost. D.7D won 14 of 40 paired frame comparisons against the CPU baseline. No scene showed a repeatable GPU advantage beyond the baseline variation. Viewer and export defaults remain unchanged.

**Serial updates in ms.** Each route has 256 samples per scene and backend. Columns show pooled medians. A/A is the largest absolute difference in three pairs of CPU baseline medians. The last column shows the median of four paired process differences, D minus CPU, and D’s win count. Negative favours D. The [complete results](../ref/plan_00025_queue_overhead.csv) include nearest-rank p95, final device wait, individual run medians, diagnostic pass medians and board memory growth for all six paths.

| API · scene | CPU | D.6 GPU | A | B | C | D | A/A | D minus CPU |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan · Sparse | 2.080 | 2.123 | 2.127 | 2.220 | 2.100 | 2.170 | 0.160 | +0.124 (0/4) |
| Vulkan · Edge | 2.128 | 2.091 | 2.157 | 2.220 | 2.200 | 2.158 | 0.125 | +0.095 (1/4) |
| Vulkan · Crossing | 2.301 | 2.313 | 2.326 | 2.428 | 2.354 | 2.354 | 0.274 | +0.031 (2/4) |
| Vulkan · Tilted | 2.426 | 2.336 | 2.404 | 2.505 | 2.380 | 2.391 | 0.182 | -0.043 (3/4) |
| Vulkan · Full | 2.511 | 2.556 | 2.468 | 2.551 | 2.364 | 2.445 | 0.326 | -0.093 (3/4) |
| DX12 · Sparse | 2.312 | 2.667 | 2.608 | 2.712 | 2.658 | 2.568 | 0.184 | +0.307 (0/4) |
| DX12 · Edge | 2.445 | 2.672 | 2.653 | 2.711 | 2.580 | 2.639 | 0.109 | +0.228 (0/4) |
| DX12 · Crossing | 2.658 | 2.796 | 2.724 | 2.825 | 2.675 | 2.731 | 0.210 | +0.109 (1/4) |
| DX12 · Tilted | 2.689 | 2.737 | 2.760 | 2.756 | 2.611 | 2.645 | 0.069 | -0.033 (2/4) |
| DX12 · Full | 2.719 | 2.833 | 2.615 | 2.819 | 2.801 | 2.716 | 0.274 | +0.016 (2/4) |

**Where time went.** Diagnostic replays measured 32 updates per scene. The host builder includes preparation and recording on either encoder. Allocation and submission savings overlap with other frame work.

- Vulkan host builder medians fell from 126–134 µs to 5–6 µs. DX12 fell from 176–188 µs to 11–12 µs. Deferring bins reduced full-pane host preparation from C’s 51.8 to 23.5 µs on Vulkan and 69.0 to 39.7 µs on DX12.
- D still issued 256 indirect draws. Sparse coverage left 228 empty. On DX12, sparse capture and resolve took 30.5 µs versus 13.3 µs for CPU batching, plus 8.3 µs for GPU queue construction. Sparse p95 rose from 2.895 to 3.070 ms and median final wait from 0.427 to 0.455 ms. These intervals explain only part of the frame difference.
- Full coverage on Vulkan saved 14.3 µs in capture and resolve, close to the 14.9 µs GPU builder cost. Full p95 improved from 2.979 to 2.845 ms. D’s paired median advantage of 0.093 ms was inside the 0.326 ms A/A range. Larger views and deeper stacks remain unqualified.

**Storage and recovery.** Each timed GPU queue requested 44,136 bytes for three spans, excluding the unchanged 16 MiB fragment pool, head array and driver overhead. Persistent routes allocated eight buffers and two bind groups over 380 builds per wall process. Only the exact retry ID buffer may retain spare capacity. Each update refreshes the spans, clears counts and status and overwrites all commands. The [D.6 retry reservation](#94d6-results) still applies above 32 spans.

- During the one-span resize test, old and new requests summed to 44,104 + 51,584 = 95,688 bytes per view at the 16 × 16 → 17 × 17 transition. This counts the two allocations overlapping during replacement. In-flight commands can extend device lifetimes. Two independent schedulers shared one submission per update. Device loss and two live viewer cameras remain untested.
- Across all six routes, sampled whole-board peak growth during wall trials was 200–289 MiB Vulkan and 181–192 MiB DX12. These readings include startup, other applications and allocator variation.
- Every timed scene matched D.1 byte for byte on its own backend. Forced small pools and unsupported widths bypassed queue preparation. Simulated allocation rejection rebuilt CPU lists from the same spans, preserving clipped triangle ranks and cloud-only tiles. A four-slot queue exercised exact GPU retry. Three full panes exhausted the separate fragment pool, reported overflow and left only the clear colour.

**Reproduce · `43ebfeb` plus D.7 changes.** Use the [D.6 setup](#94d6-results) with `RWR_RESOLVE_TILES=256`, an RTX 5070 Ti and driver 617.42. Run `verify_bevy_queue` and `verify_bevy_queue_fallback` with `RWR_QUALIFY=demand`. Use fresh supervised release processes with 3,328 MiB peak, 320 MiB resize and 2,048 MiB reserve. Local evidence lives under `target/compute-rasterisation/43ebfeb/overhead/`.

- Run `qualify_bevy_queue` with three `batched` A/A pairs per backend. Then run `batched → queued → reuse → inline → both → demand`, its reverse, `inline → demand → queued → both → batched → reuse` and its reverse. Each process warms up eight updates per scene and measures 64. Run `diagnose_bevy_queue` separately for each route. All 72 timing and profiling processes recovered. Timing binary SHA-256 prefix `A8BD59F2`.
- After extracting helpers and strengthening assertions for Clippy, binary `6BBBC862` passed ten supervised reruns. Both backends passed D.7D verification, fallback, diagnostic replay, `verify_bevy_lists` and `verify_bevy_append`. Keep these checks separate from the timing series. No interactive viewer test was run.
- Release library tests passed for the voxel plugin (272), compositor (16) and harness (12). Workspace formatting, the regular voxel all-targets check and strict compositor and harness Clippy passed. Feature-enabled voxel Clippy reported the existing 45 warnings. No new warnings remained in the changed files.

##### 9.4D.8 — Eliminate redundant hardware capture draws

**Order · A → D.** Keep [128-tile CPU batching](#94d6-results) as the practical baseline and [D.7D](#94d7-results) at `8dd9caf` as the GPU control. Test capture independently of resolve. Keep 4× MSAA, the 16 MiB fragment pool, 256-tile padded direct resolve and existing per-sample ordering fixed for the GPU comparisons. Leave the viewer and exports unchanged.

The [sparse fixture](#94d12-results) has 8 mesh tiles, 20 additional cloud-only tiles and 228 empty tiles. All 28 occupied tiles need resolve. Only the eight mesh tiles need hardware capture. The [D.7D loop](../../../crates/bevy_msaa_oit/src/gpu/queued.rs) records 256 scissor changes and indirect draws. Empty draws have zero instances. [Cloud reservations](../../../crates/bevy_msaa_oit/src/gpu/queued.wgsl) emit degenerate triangles. Measure how much skipping each kind of work saves.

###### D.8A — Skip capture using a CPU mesh mask

- [x] Union conservative projected mesh spans into a per-view bitset before appending the cloud reservation. A 16 × 16 tile grid needs 32 bytes. Avoid CPU triangle lists and GPU count readback. Reset on every update and use the current path if coverage is uncertain.
- [x] Iterate marked tiles within each batch, preserving physical command offsets and per-tile hardware scissors. Keep cloud-only slots, clears and resolve intact even when a batch has no capture draws. Leave GPU command generation unchanged to isolate recording and execution costs.
- [x] Verify 8, 32, 32, 256 and 256 capture draws for sparse, edge, crossing, tilted and full coverage. Compare with D.7D, charging mask generation and iteration to the CPU. Measure the dense-case penalty as well as sparse savings.

###### D.8A results

**Implementation · `545b328` plus D.8A changes.** The opt-in `masked` route starts from D.7D. For each view update the [CPU mask](../../../crates/bevy_msaa_oit/src/geometry.rs) combines projected triangle spans before adding cloud bounds. The [encoder](../../../crates/bevy_msaa_oit/src/gpu/queued.rs) tests physical tile indices and skips the render pass when the whole batch has no mesh coverage. The 32-byte mask for this view lives on the CPU. GPU buffers, argument generation, 4× sample coverage, hardware scissors, head clears and padded direct resolve are unchanged.

**Checks.** Both APIs encoded 8, 32, 32, 256 and 256 indirect draws respectively. Sparse coverage eliminated 248 of 256 draws (96.9%) and kept all 28 occupied resolve slots, including 20 cloud-only tiles. Edge and crossing each skipped 224 draws. Tilted and full panes isolate the cost when the mask removes nothing. D.1 images matched per backend. The 32-tile verification also exercised multiple batches. Checks covered camera motion and reversal, direct and indirect resolve, clipped geometry, exact retry, allocation fallback and whole-overlay rejection on pool exhaustion.

**Serial update medians in ms.** Each route has 384 samples per scene and backend. The last two columns give the median of six paired process differences and the number of D.8A wins. Negative favours D.8A. A/A is the largest absolute difference from three CPU baseline pairs, a guide to run variation.

| API · scene | CPU batched | D.7D | D.8A | A/A | Mask minus D.7D | Mask minus CPU |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan · Sparse | 2.075 | 2.245 | 2.158 | 0.184 | -0.034 (3/6) | +0.165 (1/6) |
| Vulkan · Edge | 2.198 | 2.219 | 2.247 | 0.186 | +0.041 (3/6) | +0.015 (2/6) |
| Vulkan · Crossing | 2.372 | 2.325 | 2.317 | 0.236 | -0.015 (3/6) | -0.050 (6/6) |
| Vulkan · Tilted | 2.463 | 2.352 | 2.407 | 0.283 | -0.012 (4/6) | -0.047 (4/6) |
| Vulkan · Full | 2.506 | 2.555 | 2.481 | 0.128 | -0.090 (4/6) | -0.041 (4/6) |
| DX12 · Sparse | 2.329 | 2.611 | 2.564 | 0.055 | -0.055 (5/6) | +0.231 (0/6) |
| DX12 · Edge | 2.371 | 2.669 | 2.564 | 0.246 | -0.106 (5/6) | +0.159 (0/6) |
| DX12 · Crossing | 2.601 | 2.739 | 2.671 | 0.201 | -0.029 (4/6) | +0.093 (1/6) |
| DX12 · Tilted | 2.522 | 2.612 | 2.711 | 0.190 | +0.048 (0/6) | +0.168 (0/6) |
| DX12 · Full | 2.626 | 2.660 | 2.688 | 0.210 | +0.008 (3/6) | +0.103 (0/6) |

**Recommendation for review · Use D.8A as a sparse comparison for D.8D.** Keep 128-tile CPU batching as the practical baseline and D.7D as the unmasked GPU control. D.8A won 34/60 pairs against D.7D and 18/60 against CPU batching, including only 1/30 against CPU on DX12. The mask cuts encoding work. The whole-frame data do not justify switching defaults.

- Sparse encoding fell from 19.6 to 9.0 µs on Vulkan and 19.5 to 10.4 µs on DX12. GPU capture plus resolve fell from 26.1 to 24.3 µs and 30.3 to 26.9 µs respectively. Sparse p95 rose from 2.655 to 2.734 ms on Vulkan and fell from 3.136 to 3.092 ms on DX12.
- Host preparation includes mask allocation and generation. Sparse prep moved from 22.4 to 21.8 µs on Vulkan and 38.5 to 44.1 µs on DX12. These separate diagnostic replays cannot attribute the whole difference to the mask. Encoding includes iteration over every physical tile.
- Full-pane prep and encoding rose by 1.8 and 0.5 µs on Vulkan and 1.6 and 0.7 µs on DX12. Both paths still submit 512 triangle references for the two triangles. That duplication is the next target for D.8D.
- All 60 supervised processes recovered. Across wall trials, whole-board peak growth ranged from 208–392 MiB on Vulkan and 175–195 MiB on DX12. The peak includes process setup and other activity. This small fixture cannot establish performance at larger resolutions.

**Reproduction.** Use the [D.7 setup](#94d7-results) and supervision budget on the RTX 5070 Ti, driver 617.42. Release test SHA-256 prefix `567FA245`. Run `verify_bevy_queue` at widths 256 and 32 and `verify_bevy_queue_fallback` at 256 with `RWR_QUALIFY=masked`. For timing keep `RWR_RESOLVE_TILES=256`. Run `qualify_bevy_queue` with three CPU A/A pairs, then all six orders of CPU (`batched`), D.7D (`demand`) and D.8A (`masked`). Run `diagnose_bevy_queue` separately for 32 samples per scene and route. See [measurements](../ref/plan_00025_capture_mask.csv) and local logs in `target/compute-rasterisation/545b328/capture-mask/`.

Release tests passed for the plugin (272), compositor (18) and harness (12), along with formatting, the normal plugin all-targets check and strict compositor and harness Clippy. Feature-enabled plugin Clippy retained 45 existing warnings. Viewer and export defaults are unchanged.

###### D.8D — Rasterise each triangle once per batch

- [x] Start with one 256 × 256 view. Keep the existing GPU-built slot mapping and resolve. Draw the original mesh triangles once in one instanced draw, preserving triangle ranks. The full pane should submit two triangles instead of 512 tile references. Leave the list builder in place for this first comparison.
- [x] In [mesh capture](../../../crates/bevy_msaa_oit/src/mesh.wgsl), derive the physical tile from the fragment pixel, look up its batch-local slot and address the local pixel and MSAA sample. Validate ownership before any atomic write. Clear or invalidate unused mappings on reuse. Preserve hardware sample coverage, depth tests, tie order and whole-view overflow rejection.
- [x] Then test multiple batches with disjoint rectangular hardware scissors. Start with whole tile rows where they fit. Split wider rows into bounded rectangles and handle partial edge tiles. A linear batch can wrap across rows, so match the mapping to the actual rectangles. Resolve each batch before reusing its storage. Verify each covered sample contributes exactly once across seams.
- [x] If D pays off, measure replacing per-tile triangle lists with occupancy and slot mapping alone. Account for triangle work repeated across batches, fragment lookups, memory and any extra passes separately.

###### D.8D results

**One instanced draw per rectangle · `545b328` plus D.8A and D.8D.** The experimental `rectangles` route keeps the D.7D list builder. The [batch grid](../../../crates/bevy_msaa_oit/src/experimental/rectangles.rs) partitions the view into disjoint scissors. The vertex index encodes the batch and the instance preserves the triangle rank. Each [fragment](../../../crates/bevy_msaa_oit/src/gpu/queued.wgsl) looks up its physical tile and checks its batch tag, slot and origin before writing the hardware sample. Rebuilding the mapping invalidates empty tiles. The same resolver drains each batch before reuse.

**Correctness.** On Vulkan and DX12, the 256 × 256 fixture matched D.1 byte for byte at 256 and 32 tiles per batch, including motion, camera reversal, clipping, cloud-only tiles, ties and both resolve modes. The full pane went from 256 draws and 512 triangle references to one draw of two triangles. At width 32, eight scissors submitted 16 instances without seams. The list builder still wrote the original references. The fragment lookup replaces the vertex list lookup. Its cost is included in capture and resolve.

- Verified exact list retry, fallback, 16 MiB pool exhaustion and whole-overlay rejection at 256. The two-view resize control ran independently. GPU mapping checks exercised 17 × 17 tiles and a row one tile wider than the batch, from full to empty and back. CPU tests checked every pixel on partial edges. The odd sizes tested addressing, not full image throughput.
- Use the [D.7 setup](#94d7-results) on the RTX 5070 Ti, driver 617.42. Run `verify_bevy_queue` and `diagnose_bevy_queue` at 256 and 32 and `verify_bevy_queue_fallback` at 256 with `RWR_QUALIFY=rectangles`. Release binary SHA-256 prefix `6E7AB387`. Logs under `target/compute-rasterisation/545b328/batch-capture/`.
- At 256, run three CPU A/A pairs and four balanced orders of `batched`, `demand`, `masked` and `rectangles`. Each `qualify_bevy_queue` process warmed up for eight frames then measured 64 serial updates per scene including the final wait. Diagnose host and GPU stages separately with 32 samples. All 60 processes passed supervision and recovered. Whole-board peak growth across timing runs was 192–379 MiB on Vulkan and 162–314 MiB on DX12.

**Serial medians in ms.** The [40 measurement rows](../ref/plan_00025_batch_capture.csv) include p95, final wait, stage timings and all four process medians. The last column shows the median paired difference against CPU batching and the number of wins. A/A shows the largest difference between three pairs of identical CPU runs.

| API · scene | CPU batched | D.7D | D.8A | D.8D | A/A | D.8D minus CPU |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan · Sparse | 2.063 | 2.038 | 1.996 | 2.039 | 0.031 | −0.018 (2/4) |
| Vulkan · Edge | 2.116 | 2.153 | 2.085 | 2.188 | 0.114 | +0.063 (1/4) |
| Vulkan · Crossing | 2.296 | 2.211 | 2.192 | 2.147 | 0.066 | −0.166 (4/4) |
| Vulkan · Tilted | 2.405 | 2.288 | 2.306 | 2.321 | 0.086 | −0.125 (4/4) |
| Vulkan · Full | 2.401 | 2.356 | 2.367 | 2.350 | 0.038 | −0.071 (4/4) |
| DX12 · Sparse | 2.461 | 2.512 | 2.617 | 2.514 | 0.169 | +0.085 (1/4) |
| DX12 · Edge | 2.467 | 2.622 | 2.519 | 2.489 | 0.086 | +0.057 (1/4) |
| DX12 · Crossing | 2.639 | 2.722 | 2.640 | 2.564 | 0.072 | −0.042 (2/4) |
| DX12 · Tilted | 2.648 | 2.724 | 2.757 | 2.540 | 0.114 | −0.133 (3/4) |
| DX12 · Full | 2.714 | 2.683 | 2.840 | 2.570 | 0.101 | −0.155 (4/4) |

D.8D won 26/40 pairs against CPU batching, 30/40 against D.7D and 26/40 against D.8A. Full panes won all eight CPU pairs, enough to try dropping the unused lists. Against D.7D, full-pane encoding fell from 19.5 to 7.9 µs on Vulkan and 20.6 to 8.1 µs on DX12. GPU capture plus resolve changed from 59.5 to 59.1 µs and 48.6 to 44.5 µs respectively. Sparse DX12 capture plus resolve still cost 19.6 µs against 13.1 µs on CPU batching.

**Occupancy follow-up.** With `RWR_QUALIFY=occupancy`, the [packing shader](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/test_support/tile_queue.wesl) checks the mesh and cloud spans until it finds a hit for each tile. It writes the same slot mapping, resolve commands and headers in one dispatch. Each rectangle still submits every triangle. There are no per-tile triangle IDs, append counters, list retries or per-tile draw commands. The fragment pool and its overflow checks are unchanged.

- Repeated image, mapping, fallback and exhaustion checks with release binary `AAA093ED`. Compared `rectangles` with `occupancy` in four paired orders (AB, BA, BA, AB) at width 256, with the same warm-up and sample counts. All 28 supervised processes recovered. See [paired measurements](../ref/plan_00025_batch_occupancy.csv) and the `occupancy/` subdirectory of the D.8D logs.
- At width 256, queue buffers fell from 44,136 to 6,232 bytes (−86%), allocations from eight to five, bind groups from two to one and per-update builder clears from two to zero. This saves 37 KiB per view here. The separate 16 MiB fragment pool dominates. Whole-board peak growth was 220–240 MiB on Vulkan and 181–191 MiB on DX12 during wall runs.
- Across the five scenes median GPU builder time fell from 13.3–15.2 to 7.7–7.8 µs on Vulkan and 8.5–8.7 to 3.8–4.3 µs on DX12. Serial updates won 11/20 pairs on Vulkan and 12/20 on DX12. DX12 sparse lost all four pairs. The reduction in builder cost is more consistent than the effect on complete frames.
- Release tests passed for the plugin (272), compositor (19) and harness (12). Formatting, the standard plugin all-targets check and strict compositor and harness Clippy passed. Feature-enabled plugin Clippy retained the 45 existing warnings. Viewer and export defaults are unchanged.

**D.8D approved · 27 December 2026.** Carry rectangular capture with occupancy as the GPU candidate for small pane counts. Keep the 128-tile CPU baseline and retain list-based rectangles as a control. Before considering a default change, check deep stacks and larger views in [9.4E](#94ef--deep-stacks-memory-and-matched-performance). The occupancy search can check every span for each tile and each additional rectangle repeats the geometry. The 32-tile run tested correctness and submission counts only. Neither the single-batch timings nor the queue memory reduction establish a win at 4K.

**Reserve B and C.** B compacts mesh draws into GPU-counted multi-draw. C flattens triangle–tile references into one instanced draw. Both share one scissor across their draws or instances. With per-tile copies of a large triangle, fragment rejection can repeat substantial raster work. Prefer A’s hardware scissors or D’s batch scissors first. Revisit B or C if command overhead still dominates and a cheap way to bound coverage emerges.

**Review before [9.4E](#94ef--deep-stacks-memory-and-matched-performance).** Require D.1 image parity on each backend, including motion, camera reversal, clipped triangles, cloud-only tiles, ties, resize, exact retry where applicable and pool exhaustion. Repeat [D.7 supervision and balanced comparisons](#94d7-results) on Vulkan and DX12. Record draws, triangle instances, CPU preparation and encoding, GPU capture and resolve, serial median, p95, final wait and peak memory. Keep CPU batching unless complete-frame gains repeat beyond A/A variation. Review the single-batch result separately from scaling.

#### 9.4E–F — Deep stacks, memory and matched performance

##### 9.4E — Deep mixed stacks

Hold the 256 × 256 view, two compute surfaces, 4× hardware mesh samples and 16 MiB mesh pool fixed. Compare [D.8D](#d8d-results) with CPU batching before extending the viewport and memory model in F.

- [x] Check the hardware peel and per-sample list controls within their verified limits. Use the actual shared resolver for compute-cloud intersections.
- [x] Exercise the eight-key boundary and stacks beyond 32 triangle references. Check against independent linear composition and a fixed-layer control. Include both camera directions, ties and failure recovery.
- [x] Compare CPU batches, rectangular lists and occupancy. Compare exact replay with nearest-first traversal on the same inputs. Separate serial updates and GPU timings. Confirm partial frames cannot escape after pool exhaustion.
- [x] Record costs, memory, supported cases and trade-offs before 9.4F.

###### 9.4E results

**Depth and colour · `9f145f1` plus trial changes.** At 256 × 256 with 4× MSAA, [the fixture](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene/ghosts/check/lists/queue/stacks.rs) projects 1, 6, 7, 8, 9, 17 or 33 hardware panes onto the same central 32 × 32 pixels. Three colours repeat at 1/16 opacity over the two half-opacity compute arms. The CPU projects each pane analytically and blends it with the actual independent cloud winners in stable reverse-Z order. Check all 4,096 covered samples via their resolved pixels from both directions. The reverse seven-pane case ties the arms across all 4,096 samples.

- Six panes plus the two arms fit all eight local keys. At seven panes all 4,096 shared samples require exact replay. Keeping only the nearest eight keys instead produced up to 0.223 absolute error in one linear channel. This is a simulated truncation control.
- In separate hardware controls, `mesh_fragments` verified depth peeling and per-sample lists at 1, 2, 4 and 8 distinct planes. Eight required 72 peel draws including detection versus eight list draws. The ninth plane rejected the bounded peel. Equal-depth meshes use list ordering because strict depth peeling cannot separate them. `mesh_in_deep_stack` verified 32 hardware clouds and glass on both backends (same image hash). These controls used the D.8D release binary `AAA093ED`.
- The [Bevy OIT control](plan_00037_unified_transparency.md#21--native-bevy-oit) passed its crossing probes and detected losses with an undersized node pool on both backends. It runs at one sample. Keep it separate from the matched 4× measurements. Per-sample hardware mesh depths and 32-byte nodes remain in use. No change to Plan 37’s restrictions on 20-byte masks.
- Repeated `verify_bevy_queue` on both backends with rectangles and occupancy. Three full panes exhausted the 16 MiB pool, leaving only the green background. Subsequent mixed captures passed. The central stack fits because 33 panes produce 135,168 real fragments. Even a full 256-tile allocation of primary slots plus 32 additional layers on the 4,096 shared samples fits in 12 MiB.

**Method.** Release binary `1F9B6CC0`, RTX 5070 Ti, driver 617.42. Use the [D.7 supervisor settings](#94d7-results), `RWR_RESOLVE_TILES=256` and `RWR_QUALIFY=batched|rectangles|occupancy`. For the fourth route set `RWR_FRONT_REPLAY=1` with occupancy. Leave it unset otherwise. The opt-in [nearest-first shader](../../../crates/bevy_msaa_oit/src/mesh.wgsl) changes replay only on the ninth key, reverses depth and tie order together and accumulates premultiplied colour until the stack ends or transmission reaches zero. Both replay methods revisit the complete list for each selected key. Neither truncates at eight.

- `qualify_bevy_stacks` ran three CPU A/A pairs per backend and four balanced orders of all four routes. At each depth eight warm-up frames preceded 64 serial updates facing the front. Reverse views, reference captures and readback stayed outside timing. The [timings](../ref/plan_00025_deep_timings.csv) include pooled median, p95, final device wait, four process medians and paired differences. A/A is the largest difference in the three CPU pairs for that depth.
- `diagnose_bevy_stacks` recorded 32 separate updates per depth in each of three processes per route and backend. Report the median of process medians. All timing scenes scheduled 210 tiles including four mesh tiles. The CPU covered them in two batches. The 256-tile GPU routes used one rectangular draw and padded resolve. The GPU batch interval includes capture and resolve but excludes queue construction and final blend.
- At 33 panes the list builder held 51,304 bytes and reached 101,072 bytes during replacement. Occupancy held 7,256 and peaked at 14,000 bytes. These are logical queue allocations only. Both paths retain the mesh pool and two independent cloud surfaces. The small queue saving does not establish lower overall VRAM usage.

**Correctness across routes.** [28 baseline hashes and oracle errors](../ref/plan_00025_deep_hashes.csv) cover seven depths, two directions and both backends. Each backend reproduced all its D.1 images byte for byte across all four routes. Vulkan and DX12 agreed on 13 of 14 images. Only the reverse nine-pane image differed. In the checked square Vulkan matched the CPU result and DX12 differed by at most one 8-bit step. The hashes do not identify the cause. No claim of bitwise agreement between devices.

**Median GPU times in µs.** Builder columns exclude capture. Both capture columns include the shared resolve and use occupancy. The local sort fits through six panes. At 17 panes each covered tile has 34 triangle references and the bounded list path retries.

| Backend | Panes | List builder | Occupancy builder | Capture + exact replay | Capture + nearest first |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 6 | 15.2 | 7.9 | 30.2 | 30.3 |
| Vulkan | 7 | 15.4 | 9.3 | 48.6 | 48.6 |
| Vulkan | 17 | 55.3 | 12.0 | 124.4 | 124.7 |
| Vulkan | 33 | 54.4 | 16.0 | 349.3 | 348.7 |
| DX12 | 6 | 8.7 | 4.9 | 28.7 | 28.9 |
| DX12 | 7 | 8.7 | 6.1 | 51.8 | 51.1 |
| DX12 | 17 | 133.8 | 7.4 | 129.8 | 126.1 |
| DX12 | 33 | 133.9 | 10.4 | 346.9 | 330.1 |

At 33 panes, median serial updates for CPU / rectangular lists / occupancy / occupancy with nearest-first replay were **3.052 / 3.070 / 3.084 / 2.990 ms** on Vulkan and **3.109 / 3.386 / 3.174 / 3.123 ms** on DX12. The CPU A/A differences reached 0.098 and 0.129 ms respectively. Across all depths occupancy beat CPU batching in 32/56 pairs but only seven gains exceeded the corresponding A/A spread. On DX12 the six-pane CPU batch GPU measurement was 217.6 µs on the first run and 32.3 µs on both repeats. Keep the outlier in the data.

**9.4E approved · 27 December 2026.** Retain CPU batching as the baseline and occupancy as the GPU candidate. Keep exact far-to-near replay as the default. Nearest-first saved 16.8 µs on the DX12 33-pane GPU interval, with little change on Vulkan. It did not deliver a consistent serial win. Keep it available for stacks with genuinely opaque foreground coverage. In this fixture every pane transmits light. Neither traversal avoids repeated scans. At 35 contributions, replay examines 35 keys on each of 36 scans including the final unsuccessful search, in addition to the initial nine keys. Explore reducing replay work before optimising queue storage further.

All 78 supervised controls, comparisons and diagnostics recovered. After the test-helper cleanup, two further nearest-first runs (binary `32CEB7DD`) reproduced all 28 hashes and recovered. The 303 focused release tests, formatting, plugin all-targets check and strict compositor and harness Clippy passed. Feature-enabled plugin Clippy retained the 45 existing warnings. Whole-board peak growth over idle ranged from 142 to 442 MiB including setup. Evidence under `target/compute-rasterisation/9f145f1/deep/`. No change to viewer or export defaults. This establishes correctness and cost for a small region of deep glass, not a full-screen stack or a shared device budget.

##### 9.4E follow-up — Reduce repeated traversal

**Order approved · A → C → D, then [9.4F](#94f--scale-coverage-and-compare-memory).** Start from `a4ae114`. Keep [the eight-key sort and exact far-to-near replay](../../../crates/bevy_msaa_oit/src/mesh.wgsl) as the reference. Change one decision at a time. In particular, benchmark the queue with a single invocation per deep sample before assigning a subgroup to each queued sample.

| Step | Question | State |
| --- | --- | --- |
| [9.4E.1 · A](#94e1--select-several-keys-per-scan) | Can fewer list scans pay for extra comparisons? | [Eight keys approved](#94e1-results) |
| [9.4E.2 · C](#94e2--queue-only-deep-samples) | Does moving deep work out of the common shader help? | [Approved · Keep as control](#94e2-results) |
| [9.4E.3 · D](#94e3--resolve-queued-samples-cooperatively) | Can one subgroup per queued sample reduce the cost further? | [Approved · Keep inline](#94e3-results) |

###### 9.4E.1 — Select several keys per scan

- [x] Leave one to eight contributions on the current path. On the ninth, restart from the original cursor. In each scan keep the next four keys in far-to-near order, then try eight separately. Compare the full depth and stable draw rank so a tie crossing a group boundary cannot drop or repeat a contributor.
- [x] Blend the selected group in reference order, resume strictly after its last key and stop when the scan found no additional eligible keys. Test partial groups and exact multiples. Count eligible keys during the scan so the final full group needs no empty scan.
- [x] Measure key visits, comparison cost, register pressure and spills where available. Check whether extra private storage penalises the common path even when replay never runs.

For 35 contributions, the reference examines 1,260 keys in 36 complete scans. Four per scan would examine 315 in nine scans and eight would examine 175 in five. Each path also reads the initial nine keys. These are predicted visits. Fewer visits can still take longer if maintaining the ordered group is expensive.

**Review A.** Choose the best portable replay for C. Keep the existing replay if neither width gives a repeatable benefit.

###### 9.4E.1 results

**Portable replay · `b571fd3` plus trial changes.** [The shader](../../../crates/bevy_msaa_oit/src/mesh.wgsl) still sorts up to eight contributions locally. At nine it restarts the cursor and keeps the next four or eight keys in named slots. It blends in the original order and resumes strictly after the last depth and draw rank. Counting eligible keys during selection avoids an empty final scan even for exact multiples. The width controls work per scan. It places no limit on stack depth. Single-key replay remains the default.

**Work per sample.** [The untimed probe](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene/ghosts/check/lists/queue/replay.rs) ran the same shader with synthetic keys in both directions, tying five ranks at a time. The ordered signatures, contributor counts, visits and comparator calls matched on both backends for lengths 0–65 at all three widths (396 cases per backend). Visits include the first nine keys on overflow. A comparator call tests depth and, on a tie, rank. It does not measure GPU instructions.

| Contributions | Key visits · 1 / 4 / 8 | Comparisons · 1 / 4 / 8 |
| ---: | ---: | ---: |
| 8 | 8 / 8 / 8 | 19 / 19 / 19 |
| 9 | 99 / 36 / 27 | 126 / 87 / 98 |
| 16 | 281 / 73 / 41 | 392 / 224 / 224 |
| 35 | 1,269 / 324 / 184 | 1,855 / 999 / 935 |

**Images.** The [36 hashes and oracle errors](../ref/plan_00025_replay_hashes.csv) extend [9.4E](#94e-results) with 10 and 14 panes, giving 12 and 16 contributions. In the reverse 14-pane view the two cloud surfaces tied across positions eight and nine at all 4,096 shared samples. All widths matched D.1 byte for byte on each backend, including the 28 previous hashes. Vulkan and DX12 matched on 16 of 18 views. Reverse nine and forward 14 differed even with one key. Each backend stayed within one 8-bit step of the CPU oracle in the checked region. Both new widths rejected the entire overlay on pool exhaustion and recovered on each backend.

**Method.** Release `C051A974`, RTX 5070 Ti, driver 617.42. Use [D.7 supervision](#94d7-results) with `RWR_RESOLVE_TILES=256`, `RWR_QUALIFY=occupancy` and `RWR_REPLAY_WIDTH=1|4|8`. Leave `RWR_FRONT_REPLAY` unset. Run `verify_bevy_replay`, `verify_bevy_queue`, `qualify_bevy_stacks` and `diagnose_bevy_stacks` separately. Keep the 256 × 256 view, 4× MSAA and central 32 × 32 px overlap fixed.

- [Timings](../ref/plan_00025_replay_timings.csv) cover all six width orders per backend, eight warm-ups followed by 64 serial updates per depth and process. Compare pooled median and p95, paired process medians and the largest absolute gap in three single-key A/A pairs per depth.
- GPU capture plus resolve excludes the queue builder and blend. Report the median of three separate process medians, each from 32 updates per depth. No register or spill counters were available. The shallow controls measure the effect on time directly.

**Median GPU capture plus resolve in µs.** Contributions include both compute surfaces. Each triplet compares one, four and eight keys per scan.

| Contributions | Vulkan · 1 / 4 / 8 | DX12 · 1 / 4 / 8 |
| ---: | ---: | ---: |
| 3 | 26.6 / 27.1 / 27.1 | 25.3 / 25.3 / 25.1 |
| 8 | 30.2 / 30.2 / 28.3 | 28.7 / 28.8 / 28.7 |
| 9 | 48.3 / 36.6 / 34.6 | 51.1 / 37.4 / 36.1 |
| 16 | 97.4 / 53.8 / 44.8 | 104.2 / 53.0 / 47.9 |
| 19 | 124.7 / 64.0 / 54.8 | 131.3 / 62.8 / 56.3 |
| 35 | 352.9 / 132.6 / 100.9 | 350.3 / 131.5 / 107.0 |

At nine contributions, eight-key selection uses 11 more comparisons than four but saves one traversal. Eight had the lowest median GPU interval at all seven deep settings on both backends. The two shallow controls showed no consistent GPU cost. The first DX12 single-key measurement at three contributions took 276.9 µs. Its repeats took 25.3 and 24.6 µs. Keep the outlier in the CSV.

**Serial updates at 35 contributions in ms.** Each cell gives median / p95. The A/A column reports the single-key spread.

| Backend | Single | Four | Eight | A/A |
| --- | ---: | ---: | ---: | ---: |
| Vulkan | 3.124 / 4.023 | 2.793 / 3.477 | 2.753 / 3.296 | 0.451 |
| DX12 | 3.110 / 3.664 | 2.831 / 3.407 | 2.826 / 3.315 | 0.550 |

Eight beat single in 12/12 paired process medians at 35 contributions. Only 2/12 gains exceeded the largest corresponding A/A gap. Serial results were mixed at lower depths. The small overlap and noisy host times limit the conclusion about full frames. All 72 supervised processes recovered. Peak growth over idle across the whole board ranged from 163 to 373 MiB.

**Final verification.** After extracting the pane counts into a fixture helper, release `69AFA492` reproduced all 36 eight-key hashes in two more supervised runs. Both recovered. With `visibility-probe,bevy/statically-linked-dxc,bevy/multi_threaded` enabled, 272 voxel tests passed. Another 19 compositor and 12 harness tests passed. Workspace formatting, the release voxel all-targets check and strict compositor and harness Clippy passed. Feature-enabled voxel test Clippy retained 45 existing warnings.

**Review A approved.** Use eight-key replay for both the inline control and the single-invocation queue in [9.4E.2](#94e2--queue-only-deep-samples). Keep single-key replay as the correctness reference and four as a comparison. Hold capture, scheduling and overlap fixed for the first queue comparison. Leave production defaults unchanged.

###### 9.4E.2 — Queue only deep samples

- [x] Have the ordinary resolver finish shallow samples and append one job on the ninth contribution. Retain the batch-local mesh head and the viewport pixel and MSAA lane needed to reconstruct both cloud cursors and the output address. Write each sample exactly once.
- [x] Reset the queue per batch. Generate indirect dispatch arguments on the GPU, including the zero-job case. Run eight-key replay with one invocation per job. Finish before recycling heads, mesh pool, tile origins or cloud pages and before blending. Avoid CPU count readback.
- [x] Bound storage by the batch sample count. If a smaller queue fills, resolve excess jobs inline or retry exactly before presentation. Test empty, full and deliberately undersized queues, multiple batches and alternating deep and shallow frames. Distinguish queue capacity from fragment pool exhaustion.
- [x] Compare inline and queued versions of the same replay. Measure append contention, argument generation, the extra dispatch, scratch bytes and total time. Vary the fraction of deep samples independently of layer count.

**Review C.** Keep the single-invocation queue as D’s control even if queue overhead alone outweighs the saving.

###### 9.4E.2 results

**Single-invocation queue · `b8a301b` plus trial changes.** [The ordinary resolver](../../../crates/bevy_msaa_oit/src/mesh.wgsl) finishes up to eight contributions as before. On the ninth, it reserves one job and skips that output write. The 8-byte job holds the original mesh head and the one-based viewport sample index. [The consumer](../../../crates/bevy_msaa_oit/src/gpu/deep.wgsl) decodes the pixel and MSAA lane, reopens both cloud cursors and runs the same eight-key replay as the inline control. Each sample has one writer.

[Batch lifetime](../../../crates/bevy_msaa_oit/src/gpu/deep.rs) stays on one encoder. Clear the attempt counter, resolve and append, write the indirect arguments, then drain accepted jobs before reusing any mesh lists. The second pipeline rebinds the same cloud pages without rerunning the producer. Queue capacity is bounded by the batch size. Excess reservations finish inline. The timed 256-tile trial reserved 262,144 jobs plus an aligned counter and a separate indirect buffer, **2 MiB + 24 bytes** per active view, shared across its batches. This measures fresh allocation per update. No CPU count readback or extra queue submission is needed.

**Verification.** Run `qualify_bevy_stacks` with `RWR_DEEP_VERIFY=1` outside timing. Read the four argument words per batch after the frame. Alternate 6, 7, 1, 14, 6, 33 and 1 panes from both camera directions. At six panes or fewer the workgroup count was zero even immediately after a deep frame. Both backends matched D.1, including the tie across keys eight and nine.

| Tiles per batch | Job limit | Behaviour for 4,096 deep samples |
| ---: | ---: | --- |
| 256 | 4,096 | Full queue, 64 workgroups and no inline recovery |
| 256 | 37 | One partial workgroup, 4,059 samples completed inline |
| 32 | 37 | Eight batches, two with 2,048 deep samples each. Accepted 37 jobs in each occupied batch and finished 4,022 inline |

Separately, `verify_bevy_queue` rejected the whole overlay when three full panes exhausted the 16 MiB fragment pool. The next captures recovered. [Image checks](../ref/plan_00025_deep_queue_hashes.csv) cover both backends, two overlap sizes, nine pane counts and both camera directions. The original 32 × 32 px cases retain all 36 [A hashes](../ref/plan_00025_replay_hashes.csv). The smaller square uses the inline reference for each backend.

**Method.** Release `4966AF1C`, RTX 5070 Ti, driver 617.42. Repeat [A](#94e1-results) with `RWR_REPLAY_WIDTH=8`, `RWR_QUALIFY=occupancy`, `RWR_RESOLVE_TILES=256` and `RWR_STACK_SIDE=8|32`. Unset `RWR_DEEP_VERIFY`. Leave `RWR_DEEP_JOBS` unset for inline or set it to `262144` for queued. Both sizes cover four mesh tiles and schedule 210 tiles. When deep, 256 or 4,096 samples need replay, respectively 0.10% or 1.56% of the 4× MSAA viewport.

[Timings](../ref/plan_00025_deep_queue_timings.csv) use three inline A/A pairs and four alternating inline/queued pairs per backend and size. Pool 64 serial updates per process after eight warm-ups at each depth. Run `diagnose_bevy_stacks` separately for three process medians of 32 frames. The GPU total includes capture, reset, ordinary resolve, argument generation and indirect replay as applicable. Nested timestamps include pass transitions and need not sum to the outer interval. The occupancy builder and final blend are separate.

**GPU medians in µs.** The ordinary column includes appends in the queued variant. Arguments and consumer refer to the queued variant only. Total covers capture and resolve. Eight contributions use no jobs.

| Backend | Square | Contributions | Ordinary inline / queued | Arguments | Consumer | Total inline / queued |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 32 px | 8 | 14.0 / 14.5 | 7.7 | 7.4 | 29.7 / 48.1 |
| Vulkan | 32 px | 9 | 19.2 / 13.6 | 7.7 | 13.8 | 35.8 / 54.3 |
| Vulkan | 32 px | 35 | 72.3 / 13.6 | 7.7 | 60.9 | 102.1 / 114.7 |
| Vulkan | 8 px | 35 | 64.5 / 13.6 | 7.7 | 63.0 | 80.1 / 102.4 |
| DX12 | 32 px | 8 | 13.8 / 15.6 | 4.1 | 23.3 | 30.7 / 65.5 |
| DX12 | 32 px | 9 | 20.7 / 14.2 | 4.1 | 31.7 | 38.9 / 73.7 |
| DX12 | 32 px | 35 | 77.7 / 14.0 | 4.1 | 83.7 | 104.4 / 135.2 |
| DX12 | 8 px | 35 | 59.3 / 13.3 | 4.1 | 87.0 | 75.8 / 126.7 |

- **Append pressure.** Increasing reservations on one atomic from 256 to 4,096 at 35 contributions changed the ordinary pass by 0.0 µs on Vulkan and 0.7 µs on DX12. No strong contention signal here. This comparison includes the coverage change and cannot isolate the atomic instruction. Neither overlap represents a full screen of deep samples.
- **Dispatch cost.** Even zero jobs cost 7.4 µs on Vulkan and 23.3 µs on DX12 in the indirect interval at eight contributions. With zero workgroups this measures dispatch and synchronisation overhead, with no shader work to explain the difference. These timestamps cannot identify the driver cause. On the host, median preparation across depths for 32 px rose from 23.4 to 30.6 µs on Vulkan and 41.2 to 57.4 µs on DX12.
- **Whole updates.** At 35 contributions and 32 px, median / p95 went from 2.635 / 3.024 to 2.792 / 3.241 ms on Vulkan and 2.699 / 3.205 to 2.815 / 3.316 ms on DX12. Queued won 46/144 paired serial comparisons. Only 18 gains and 42 losses exceeded the corresponding maximum A/A gap. All 88 supervised processes recovered with 181–300 MiB peak board growth over idle. The same two views as A differed between backends at each size. Each checked region stayed within one 8-bit step of the oracle.

**Final checks.** Limit nested pass timestamps to a single batch. After the diagnostic cleanup, release `552B41D4` repeated the eight-batch 37-job audit and 32 px queued diagnostics on Vulkan and DX12. All four extra runs recovered and all 36 image hashes matched. The focused release tests passed (272 voxel, 20 compositor, 12 harness), along with workspace formatting, the release voxel all-targets check and strict compositor and harness Clippy. Feature-enabled voxel test Clippy retained the 45 existing warnings.

**Review C approved.** Inline eight-key replay had the lower median GPU total in all 36 comparisons. Keep it as the performance baseline. Retain this queue as the control for [cooperative replay](#94e3--resolve-queued-samples-cooperatively) only. With 4,096 jobs at 35 contributions, D must recover about 12.6 µs on Vulkan and 30.8 µs on DX12 to beat inline if other costs hold. A faster consumer alone cannot recover the empty-queue penalty. Keep production defaults unchanged.

###### 9.4E.3 — Resolve queued samples cooperatively

**Combined C + D trial.** Reuse C’s queue, batch lifetime and output addresses. Replace only the deep consumer. Shallow samples stay on the eight-key path.

- [x] Assign a Vulkan subgroup or DX12 wave to one queued MSAA sample. Stage a bounded group of keys, distribute comparisons across lanes and merge in stable order. Preserve reference blend order initially. Test incomplete groups, ties across groups, multiple groups per stack and stacks deeper than the hardware lane count.
- [x] Measure gathering separately from sorting. A linked list exposes its next address only after the previous load. Start with one lane walking the cursor and broadcasting or staging keys. Carry partial selections across chunks so unsorted chunks are never blended independently. Keep exact replay for unsupported devices and oversized work.
- [x] Follow [Plan 38](plan_00038_subgroup_and_wave_research.md) for capability checks, uniform participation and lane-width controls. Compare C + D with C alone and the best inline path on both backends. Include queue construction and synchronisation in the comparison.

###### 9.4E.3 results

**One wave per queued sample · `c65f568` plus trial changes.** Keep C’s ordinary resolve, 8-byte jobs, counter, reuse rules and exact queue overflow. The [cooperative consumer](../../../crates/bevy_msaa_oit/src/gpu/wave.wgsl) dispatches one workgroup per accepted job. Rows of up to 1,024 groups keep the 262,144-job case within dispatch limits. Padded groups return together.

1. One invocation follows the dependent links into workgroup memory. Each lane takes up to two keys, padding missing positions with a depth outside the valid range.
2. Subgroup shuffles form two oppositely ordered halves. Each lane compares its pair and merges both halves in parallel with the other lanes. All comparisons include draw rank. No half is blended on its own.
3. One invocation blends the merged keys in reference order. When a further key exists beyond two wave widths, restart exact eight-key replay from the original head before writing anything. This bounds scratch without limiting transparency depth.

**Capability and parity.** The [selector](../../../crates/bevy_msaa_oit/src/experimental.rs) requires enabled compute subgroups, a fixed reported width of 16, 32 or 64 and sufficient shared memory and dispatch limits. C handles an unsupported width. The shader checks actual width and active lane count as well. Naga validated all three sizes. The RTX 5070 Ti reported and executed 32 lanes on Vulkan and static-DXC DX12. No second native width was available.

- On each backend `verify_bevy_waves` checked 140 ordered signatures at lengths 0–69, in both directions with groups of five equal-depth keys. Another 76 checks used a 16-thread group on 32-lane hardware to exercise scalar recovery. Visit counts distinguish the fallback from an actual cooperative sort.
- Repeated C’s untimed checks with `RWR_DEEP_WAVE=1`. A full 4,096-job queue, a 1,025-job queue with a partially occupied second row and eight batches with 37 slots all preserved the D.1 image. Three full panes still rejected the entire overlay on mesh pool exhaustion. The [additional hashes](../ref/plan_00025_wave_replay_hashes.csv) cover 32, 33, 64 and 65 contributions on both backends in both directions. Keep [C’s 72 hashes](../ref/plan_00025_deep_queue_hashes.csv) for the remaining views.

**Gather and sort.** The [isolated probes](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene/ghosts/check/lists/queue/waves.rs) alternate 4,096 dependent walks with 4,096 parallel loads and wave sorts over the same interleaved mesh nodes. Eight warm-up pairs precede 32 timed pairs. Both write two ranks per lane. These [measurements](../ref/plan_00025_wave_replay_phases.csv) include different load patterns and omit blending. They do not add up to consumer time.

| Keys | Vulkan gather / sort (µs) | DX12 gather / sort (µs) |
| ---: | ---: | ---: |
| 9 | 11.9 / 13.7 | 9.6 / 12.4 |
| 35 | 25.3 / 15.7 | 21.7 / 13.4 |
| 64 | 38.8 / 15.6 | 35.5 / 14.4 |

**Matched runs.** Release `A6D5339F`, driver 617.42. Repeat [C’s fixtures and pacing](#94e2-results) on the same binary. Leave `RWR_DEEP_WAVE` unset for inline and C. Set it to `1` alongside `RWR_DEEP_JOBS=262144` for D. Use three inline A/A pairs and all six orders of inline, C and D for each backend and overlap. The [timings](../ref/plan_00025_wave_replay_timings.csv) pool 64 serial updates per process after eight warm-ups. GPU columns give the median of three separate 32-frame process medians. GPU totals include capture, ordinary resolve, argument construction and indirect replay where used. Builder and final blend stay separate.


| Backend | Deep samples | Contributions | GPU inline / scalar / wave (µs) | Consumer scalar / wave (µs) |
| --- | ---: | ---: | ---: | ---: |
| Vulkan | 0 | 8 | 29.7 / 48.1 / 48.1 | 7.4 / 7.7 |
| Vulkan | 4,096 | 9 | 35.6 / 54.3 / 66.6 | 13.8 / 26.1 |
| Vulkan | 4,096 | 35 | 102.4 / 114.7 / 111.1 | 60.9 / 56.8 |
| Vulkan | 256 | 35 | 80.0 / 104.4 / 63.7 | 64.8 / 23.8 |
| DX12 | 0 | 8 | 30.7 / 65.5 / 65.5 | 23.3 / 23.6 |
| DX12 | 4,096 | 9 | 38.9 / 73.7 / 85.9 | 32.0 / 44.0 |
| DX12 | 4,096 | 35 | 105.5 / 135.2 / 122.9 | 83.7 / 71.2 |
| DX12 | 256 | 35 | 75.8 / 127.0 / 79.9 | 87.3 / 40.7 |

**Where waves helped.** With 35 contributions, waves cut consumer time on both backends at both sizes. Only the 256-job Vulkan case beat inline on the complete GPU interval, by 16.3 µs across the three process medians. Its serial median / p95 still rose from 2.700 / 3.146 to 2.746 / 3.172 ms. At nine contributions the 4,096-job wave consumer added about 12 µs to scalar on both backends. Empty queues still pay for the indirect dispatch. The isolated sort cost changed little with depth, while dependent gathering took longer. The Vulkan 35-key sort had a 176.6 µs p95, so treat its median as indicative.

**Whole updates.** At 4,096 deep samples and 35 contributions the serial median / p95 in ms for inline, scalar and wave was 2.711 / 3.145, 2.715 / 3.184 and 2.683 / 3.248 on Vulkan. DX12 measured 2.759 / 3.256, 2.884 / 3.392 and 2.797 / 3.311. Waves won 63 of 216 paired comparisons against inline. Only 10 gains and 49 losses exceeded the respective maximum inline A/A gap. All 142 supervised runs recovered with 180–314 MiB peak board growth over idle. Each backend matched its own references. For the original 72 hashes, the same two views at each size differed across backends as in C. The checked colours stayed within one 8-bit step of the CPU oracle.

**Portable recovery.** The first two Vulkan runs with `RWR_STRATEGY_DISABLE=waves` stopped before replay. The fixture assumed a wave scan, then assumed block-relative headers even with the portable scan. Both processes released memory. Match the test scene’s depth shader to the scan’s addressing. Repeat the 1,025-job audit with subgroups disabled and enabled on both backends. Release `1DDCD1A3` verified the scalar dispatch when disabled and the cooperative dispatch when enabled. These four audits and two 32 px diagnostic repeats all recovered and matched all 124 image checks against the recorded hashes. The additional boundary set had one cross-backend difference at 31 panes with camera Z = +12, within the same one-step oracle tolerance.

**Checks.** Release tests passed (272 voxel, 21 compositor, 12 harness), along with workspace formatting, voxel release all-targets check and strict compositor and harness Clippy. Feature-enabled voxel test Clippy reported the existing 45 warnings. Experimental `DeepQueue` literals now require `cooperative: false` to request C explicitly.

**Review D approved.** Keep inline eight-key replay for 9.4F and leave both queue consumers experimental. The wave variant won one of 36 GPU comparisons and showed no consistent whole-update advantage. Consider contiguous fragment ranges only if larger deep regions justify changing how we capture fragments. Production behaviour stays unchanged.

**Verification protocol.** Reuse [9.4E’s fixtures and supervision](#94e-results), [image hashes](../ref/plan_00025_deep_hashes.csv) and [timing controls](../ref/plan_00025_deep_timings.csv). At each step check the CPU colour oracle, camera reversal, depth ties, hardware coverage and whole-view failure. Include shallow-only and mixed scenes. Compare balanced serial median and p95 against A/A variation, separate GPU passes and peak memory. Keep CPU batching and occupancy available. Select a new baseline only after reviewing complete-frame benefits and shallow-case costs.

**Future investigations**

- **B · Wider local sorts.** Try 16 or 32 local keys only if the measured depth distribution justifies the register cost. Preserve exact overflow at every width.
- **E · Contiguous fragment ranges.** If dependent linked reads dominate D, revisit count, prefix sum and scatter. Compare a second hardware capture pass with direct emission from compute tiles. Charge construction, allocation and synchronisation to any gain from parallel reads.

##### 9.4F — Scale coverage and compare memory

**Target B · Regenerate winners on demand.** Can we keep the projected voxel candidates and reconstruct each cloud’s nearest surface inside the compositor, saving enough memory to justify repeated reads? Use **A · Stored winners** as the correctness and cost control. These letters name storage strategies within 9.4F. Both use the [approved inline eight-key replay](#94e3-results). Neither needs the experimental deep queue.

| Step | Question | Status |
| --- | --- | --- |
| [9.4F.1](#94f1--index-independent-clouds-by-tile) | Can one sparse directory describe many independent clouds? | [Verified](#94f1-results) |
| [9.4F.2](#94f2--bound-the-working-set) | What actually stays resident across batches and views? | [Verified](#94f2-results) |
| [9.4F.3](#94f3--regenerate-winners-on-demand) | Does B reproduce A, including outlines and deep replay? | [Approved](#94f3-results) |
| [9.4F.3A](#94f3a--bound-the-standard-neighbourhood-cache) | Can one workgroup reuse its Standard depths across pixels and replay? | [Implemented](#94f3a-results) |
| [9.4F.3B](#94f3b--verify-cache-hits-and-misses) | Do cached and direct lookups agree at boundaries and on deep stacks? | [Verified](#94f3b-results) |
| [9.4F.3C](#94f3c--measure-and-review-before-scaling) | Does reuse pay for the cooperative fill? | [Approved](#94f3c-results) |
| [9.4F.4](#94f4--scale-coverage-and-measure-cost) | Where does B save peak memory and what does it cost per frame? | [Measured · Review](#94f4-results) |
| [9.4F.5](#94f5--consider-compact-mesh-fragments) | Is mesh storage now the limiting factor? | Conditional |

```mermaid
flowchart TD
    P[Skin, project and bin points once per view] --> T[Screen tile to cloud instances and candidate ranges]
    T --> A[A · Read stored independent winners after rasterisation]
    T --> B[B · Select each cloud winner at the requested sample]
    Z[Opaque sample depth] --> A
    Z --> B
    A --> R[Shared ordered resolve]
    B --> R
    M[Hardware mesh fragments with per-sample depths] --> R
    R -->|More than eight contributions| S[Restart the same input stream for each eight-key group]
    S -->|A reads saved winners| A
    S -->|B revisits candidates| B
    R -->|Complete| O[Blend once over the scene before MSAA resolve]
```

**Fixed contract.** Follow the [surface opacity rules](../../../crates/bevy_voxel_anim/docs/render-architecture.md#surface-opacity-contract) at 4× MSAA with linear RGBA16F and Standard contours. Resolve each instance independently, including when two instances share geometry. A zero-alpha surface still hides that character’s interior. Apply opacity once, preserve the other clouds behind it and interleave participating mesh fragments in stable depth and draw order. Keep this work in the supervised research fixture. Leave production rendering and exports unchanged.

###### 9.4F.1 — Index independent clouds by tile

- [x] Generalise the [two-ghost fixture](#94ac-results) on A first. Replace two fixed directory and winner bindings with shared buffers indexed by screen tile and instance. Map each 16 × 16 composition tile to its 8 × 8 raster tiles, including viewport offsets, partial edges and neighbouring coverage needed by Standard. Keep candidate ranges addressable until the last consuming batch.
- [x] Give each instance a stable draw rank independent of tile insertion, batch order and model handle. Replace the provider’s fixed two-cloud cursor and mesh rank offset. Support cloud-only tiles and views without relying on the two-character shortcut or adding dummy glass.
- [x] Verify zero, one, two, three and nine overlapping instances, disjoint groups and repeated model handles at 256 × 256. Reverse the camera, move one instance and force ties. Retain the [two-ghost probes](#94ac-results) and compare larger stacks with an independent CPU blend of per-instance reference captures. Check uncovered samples and outline-only tiles.

###### 9.4F.1 results

**Stored control · `6e76802` plus trial changes.** The new [test provider](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene/ghosts/check/stored.rs) shares three storage bindings across every instance. A 16 × 16 composition tile indexes a range of overlapping instances. Each [region](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/test_support/winners/directory.rs) records the instance rank and a rectangle of 8 × 8 tiles in a shared buffer. Projected bounds include four pixels for Standard ink. The GPU copies rows from the isolated rasterisers before the first batch. These ranges remain valid through the last batch and every replay scan.

- The [cursor](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/test_support/winners/shaders/surfaces.wgsl) looks up one independently selected sample per instance. Ranks follow instance order and all mesh IDs follow the complete instance range. Reversing bin insertion and storage order preserved every resolved byte. Views without glass use the same lookup and sort, with no mesh pool. The experimental provider requests eight-key replay for CPU batches. Existing providers retain their previous defaults.
- The [fixture](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene/ghosts/check/stored/verify.rs) reuses two model handles for up to nine instances. Its CPU oracle reads each original Standard page independently and blends in stable depth order without consulting the new directory. It checks all 65,536 resolved pixels per scene. Nine coincident arms plus glass reached ten contributions per sample. Full glass covered 256 tiles in two CPU batches of 128 with a 16 MiB mesh pool. Half glass left cloud-only tiles in both camera directions.
- [Frame hashes and coverage](../ref/plan_00025_stored_hashes.csv) include empty and cleared views, disjoint groups, one moving instance, camera reversal and a silhouette moving across a tile edge. The sweep exposed 0–11 outline-only tiles, with at least one in six of eight positions. All 24 resolved images matched between backends. The largest sRGB channel difference against the CPU was one 8-bit step. The original `verify_bevy_ghosts` control also passed all 15 CPU comparisons and 12 analytical intersection probes per backend.

**Reproduce.** Use the [9.1 release build and supervisor](#91-results) with `RWR_CAMERA_HDR=1`, `RWR_CONTOUR_COMPARE=search`, `RWR_TIER_ORDER=r`, `RWR_SAMPLE_WORK=1` and `RWR_BIN_DETAIL=1`. Run `verify_bevy_stored` and `verify_bevy_ghosts` separately with `--ignored --nocapture --test-threads=1` on Vulkan and static-DXC DX12. RTX 5070 Ti, driver 617.42, 256 × 256, 4× MSAA, linear RGBA16F. Under `target/compute-rasterisation/6e76802/stored/`, `stored-*` and `pair-*` used release `C8EF7114`. The eight-position sweep ran on `995D33E1` under `edges-*`. The final `checked-*` runs on `CC7CDB6C` repeated those 23 scenes byte for byte and added the three-way tie. All eight processes recovered. Peak whole-board growth over idle was 191–483 MiB across the series. The supervisor allowed 4,096 MiB growth, 512 MiB resize overlap and a 2,048 MiB reserve.

**Limits.** CPU tests cover partial tile edges and coordinates relative to an offset viewport. The Bevy mixed route still requires a full viewport at the origin. This fixture uses opaque source colours at half opacity. It retains the dense producer pages alongside the sparse copy for verification and creates new directory buffers each frame. No frame-time or memory saving is claimed. Charge both sets of buffers and any replacement overlap in 9.4F.2.

**Automated checks.** The directory tests cover disjoint tiles, viewport-local coordinates and partial edges. Naga validated the standalone and mixed shaders. The focused release suite passed (275 voxel, 21 compositor and 12 harness tests). Workspace formatting, the release voxel all-targets check and strict compositor and harness Clippy passed. Feature-enabled voxel test Clippy reported the existing 45 warnings.

###### 9.4F.2 — Bound the working set

- [x] Start with [128-tile CPU batches](#94d6-results), the existing [32-slot append and exact recovery](#94d4-results) where applicable, and fixed mesh inputs. Track the lifetimes of projected points, bin references, directories, stored cloud samples, contour scratch, mesh nodes, output and retries. Distinguish view-resident data from scratch reused after each batch. A batch limit alone does not bound total view memory.
- [x] Apply [Plan 35’s admission checks](plan_00035_surface_storage.md#stage-6--resolution-aware-winner-budgets) to hardware and compute under one device budget shared across views. Count shared allocations once. Account for mesh storage independently. Check device binding limits, a crowded single tile, a partially filled final batch, resize and two simultaneous views.
- [x] Force capacity failure late in a view. Verify exact retry or explicit rejection of the whole overlay before presentation. Check the next frame for stale output and confirm that removing a view releases its reservations.

###### 9.4F.2 results

**Stored control · `9ace0af` plus trial.** The [compute fixture](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/test_support/winners/budget.rs) uses the [hardware admission account](../../../crates/bevy_voxel_anim/src/render/test_support/admission.rs) in the render world. The mixed trial allows 1,536 MiB for winners and directories and 3,072 MiB in total. The per-view winner limits remain 256, 512 and 1,024 MiB by physical area. The fixture checks binding sizes separately. These are logical GPU reservations. The supervisor measures whole-board usage independently.

| Allocation for nine coincident arms at 256 × 256 | Reserved | Lifetime |
| --- | ---: | --- |
| Transfer and validation allowance | 64 MiB | Once per device in the serial harness |
| Raw and saved Standard samples | 36 MiB | Two dense 2 MiB buffers per arm while the view exists. Standard writes filtered samples directly into the saved buffer |
| Other producer allocations | 36.30 MiB | Nine independent sets of projected records, centres, bin references, scan scratch, depth, output, audit copies, uploads and padding. The selected Standard path needs no compact contour queue |
| Sparse winners and directory | 10.48 MiB | 5,346 child tiles, 1,512 references and 259 offset words. Charge the replacement before releasing the old copy |
| Camera and mixed output | 7.50 MiB | One camera estimate and one packed sample buffer including its status word per view |
| Mesh allowance | 16.50 MiB | Reserve for two panes, origins and status. Reuse the 16 MiB node pool and up to 128 tiles of heads across batches, including the short last batch |

**Admission checks.** In a CPU test we held a Plan 35 hardware pair while admitting a compute view. Reducing either device ceiling by one byte rejected the second view and preserved the first. A simulated resize kept a 256 × 256 allocation live while admitting 300 MiB of winners at 1440p. The same request exceeded the smaller view’s cap. Failed replacements left the previous lease intact. Tests also cover zero and overflowing dimensions, individual buffer and storage binding limits, dispatch limits and release. Live GPU captures remain fixed at 256 × 256. CPU lists are exact here. The separate GPU route keeps its 32-slot append and D.3 recovery. This trial uses whole-overlay rejection for mesh overflow.

**Two simultaneous cameras.** Each added 106.78 MiB, including 46.48 MiB of winners and directory. The shared account rose from 64 to 170.78 to 277.56 MiB. Replacing one directory brought the peak to 288.04 MiB. Removing each camera returned its reservation and retired its output. Only the shared 64 MiB allowance remained.

**Last-tile rejection.** Full glass used two batches of 128 tiles. Half glass used 128 then 105 tiles in either direction. A second pane affected only 36 pixels in the last tile. We reduced one camera’s pool to 32 KiB. The first 255 single-tile batches fit. The last tile exhausted the pool. All 65,536 pixels showed the untouched green scene, the other camera kept the correct crowded image, and removing the small pane restored the original bytes on the next capture with the same output buffer and tiny pool. The test checked the buffer ID through failure and recovery.

**Reproduce.** Use the [9.4F.1 release settings](#94f1-results) and supervise `verify_bevy_stored` and `verify_bevy_stored_budget` separately on Vulkan and static-DXC DX12 with `--ignored --nocapture --test-threads=1`. Allow 4,608 MiB peak growth, 640 MiB resize overlap and a 2,048 MiB reserve. Final binary `037132DA` ran under `target/compute-rasterisation/9ace0af/budget/final-*`. All four processes recovered with 361–602 MiB peak whole-board growth over idle. All [48 reference hashes and coverage records](../ref/plan_00025_stored_hashes.csv) matched. Both backends returned BLAKE3 `45b1903c2db746a1915cec2b88babd1a5d18942d009c9338ac6680a90bff6430` for the crowded image and the existing nine-arm full-glass hash after recovery.

**Checks.** Release suites passed for the voxel plugin (278), compositor (21) and harness (12). Workspace formatting, the release voxel all-targets check and strict compositor and harness Clippy passed. Feature-enabled voxel test Clippy still reported 45 warnings. No production path changed. This is a capacity and correctness check. No timings were taken.

**Implication for B.** The 10.48 MiB sparse copy includes about 36 KiB of directory data that B still needs. Keep projected records and bin references resident during replay. Exclude the verification-only dense copies from any claim about savings in a real renderer. Include the cost of B’s Standard neighbourhood and any replacement overlap before comparing working sets.

###### 9.4F.3 — Regenerate winners on demand

- [x] Implement B behind the same sample cursor as A. Use a tile’s instance list to find each cloud’s projected candidates. Reuse the rasteriser’s coverage, opaque-depth, nearest-point and tie rules. Return one key for each covered cloud. Carry the selected colour or point reference through sorting so reading the colour need not repeat the search. Leave hardware mesh capture unchanged.
- [x] Start with body coverage to isolate selection errors. Then regenerate the neighbourhood required by Standard, including internal edges and exterior ink across tile and batch boundaries. Test limbs crossing, moving silhouettes, coincident depths and a zero-alpha front voxel above a solid interior. Include any temporary neighbourhood storage in B’s cost.
- [x] Instrument [inline replay](../../../crates/bevy_msaa_oit/src/mesh.wgsl) outside timing. The ninth key restarts traversal. At 35 contributions the resolver reads the first nine keys, then makes five complete scans. Count candidate tests, cloud selections, neighbour reads and mesh visits separately. Vary cloud count and pane count independently at the same total depth. Never repeat skinning, projection or binning during replay.
- [x] Compare A and B per sample for coverage, owner, depth, tie order and linear colour before comparing resolved images. Repeat the [intersection probes](#94ac-results), [deep stacks](#94e-results) and [queue-era reference hashes](../ref/plan_00025_deep_queue_hashes.csv) on their matching fixtures. Use the CPU oracle for new scenes. Release A-only winner allocations for B’s measured runs.

**Review before scaling.** Require exact sample ownership and ordering, explain any numerical differences and preserve the existing image tolerances. Confirm B can run without view-wide per-cloud winner pages. If repeated neighbourhood or replay work dominates, review a bounded tile-local cache separately before changing B.

###### 9.4F.3 results

**Review · Based on `09a1e45`.** B regenerates the body and Standard outline from the same 8 px bins that fed A. Each 16 px composition tile lists cloud instances. The cursor looks up projected records at the exact 4× MSAA location, resolves opaque depth and local ties, then carries the winning RGBA8 colour through the shared sort. The mesh capture and inline eight-key resolver are unchanged. The comparison uses the existing half fade after selection. No production path changed.

**Correctness.** Each backend passed 113 A/B comparisons at 256 × 256, including 12 intersection probes. All 73,924,608 cloud samples per backend agreed, including uncovered locations. Resolved bytes matched A in every case, preserving all [48 stored captures](../ref/plan_00025_stored_hashes.csv) and [72 deep-stack hashes](../ref/plan_00025_deep_queue_hashes.csv). The separate GPU check compared raw owner and reverse-Z bits, filtered depth and packed linear colour before composition. The centre trace checked sorted depth and draw order, including ties across a replay boundary. The CPU oracle independently projected the glass and composited it with the stored cloud samples over the whole pane footprint. The maximum channel error was one sRGB code value against a tolerance of two. Keep [the new mixed-stack hashes](../ref/plan_00025_demand_hashes.csv) per backend. For five clouds plus 30 panes, the positive camera differed from the CPU by one level on DX12 and zero on Vulkan. The negative camera reversed that pattern. Both providers produced the same backend-specific differences. The zero-alpha front surface still won 38,808 samples and hid the solid interior. Turning the camera around revealed the solid side.

**Replay work.** These are counts at pixel (128, 128), sample 0, with 35 contributions. The ninth key triggers five full scans. All mixes visit 184 keys, but each regenerated cloud can require multiple bin walks. Candidate counts include neighbours and entries rejected by depth.

| Clouds | Panes | Cloud selections | Neighbour lookups | Candidate visits | Mesh visits |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 2 | 33 | 12 | 288 | 3,150 | 172 |
| 5 | 30 | 30 | 720 | 9,000 | 154 |
| 9 | 26 | 54 | 1,296 | 16,200 | 130 |

**Residency.** The nine-cloud reverse view released A before B rendered. Only the 37,324-byte directory remained charged to the winner budget. The frozen projection, bins and paint used 147,312 bytes, with a 1 KiB trace and 52 bytes reserved for audit counters and ranks. B used private shader variables and no shared neighbourhood cache. This is a held-pose test. It copies the post-scatter data once from the reference producer. A live comparison must charge the actual producer allocations, avoid duplicate copies and separate verification from timing.

**Reproduce.** Build the release voxel library tests from the [F.1 settings](#94f1-results) with `--features visibility-probe,bevy/statically-linked-dxc,bevy/multi_threaded`. Supervise `verify_bevy_demand`, `verify_bevy_demand_alpha`, `verify_bevy_demand_crossing` and `verify_bevy_demand_stacks` (both `RWR_STACK_SIDE=8` and `32`) as separate processes on Vulkan and DX12. Keep `RWR_QUALIFY=batched` and `--ignored --nocapture --test-threads=1`. Allow 4,864 MiB growth, 640 MiB resize overlap and a 2,048 MiB reserve. All ten runs of `CAF8BF5D` recovered, with 188–492 MiB peak whole-board growth. See `target/compute-rasterisation/09a1e45/regenerate/{parity,alpha,cross,stack8,stack32}-<backend>-batched/`.

**Checks.** The release suites passed (279 voxel, 21 compositor and 12 harness tests), along with workspace formatting, the release voxel all-targets check and strict compositor and harness Clippy. Voxel test Clippy with probe features still reported 45 warnings.

**Review approved.** Keep uncached B as the on-demand correctness reference. Investigate sharing Standard’s depth lookups before scaling. The counts above establish repeated work. Only timings can establish whether sharing it pays off.

###### 9.4F.3A — Bound the Standard neighbourhood cache

**Question.** Can nearby pixels share the raw depth of one cloud without forcing their eight-key scans to restart together? Limit the experiment to the [mixed compute resolve](../../../crates/bevy_msaa_oit/src/mesh.wgsl). Keep A, uncached B and the standalone fragment path available. Leave the hardware mesh capture, sort, sample order and public API unchanged.

The 16 × 16 composition tile is split across four 8 × 8 workgroups **per MSAA sample**. Workgroup memory is private to each group. Standard needs up to 2 px of internal neighbours and 4 px for exterior ink. Include a 4 px border on every side.

| Layout | Raw reverse-Z depths per cloud and sample | Trade-off |
| --- | ---: | --- |
| Current 8 × 8 group | 16 × 16 × 4 B = 1 KiB | Start here. Four groups can regenerate 1,024 depths per tile, including overlapping borders |
| One 16 × 16 group | 24 × 24 × 4 B = 2.25 KiB | Reserve for later if border duplication dominates. Requires a different dispatch and 256 invocations per group |

- [x] Start with one fixed slot per workgroup. Select the first cloud in stable directory order intersecting the 8 × 8 child, independent of the first pixel’s coverage. Skip the fill uniformly for mesh-only groups. Never allocate per view or grow with stack depth.
- [x] Cooperatively fill the 256 depths once, four per invocation. Use each location’s own bin, opaque depth and sample index, even across tile and batch edges. Use the empty depth outside the viewport. Preserve zero-alpha winners. Synchronise before any out-of-view invocation returns.
- [x] Retain the centre hit’s exact owner, colour and depth privately where practical. Use shared depths only for the matching cloud’s Standard neighbour queries. On a miss, run the exact uncached lookup. Keep the slot immutable across replays. No barriers inside divergent cloud visits, sort or replay loops.
- [x] Validate the mixed shader and check workgroup storage and invocation limits. Record actual shared and private storage where available. Keep the uncached path selectable on both backends.

###### 9.4F.3A results

**Based on `6039fcb`.** The mixed trial selects the first cloud whose bounds intersect the 8 × 8 child. Each invocation writes its own centre and three border depths, then keeps the exact centre hit privately. Toggling bit 3 of each coordinate maps the 64 centres to the remaining 192 positions without duplicate writes. The group synchronises once before the viewport guard. An empty directory skips the fill. Every other cloud follows the direct path. The cache stays immutable through replay.

**Storage.** The shader declares one 1 KiB workgroup array against device limits of 48 KiB on Vulkan and 32 KiB on DX12. Each invocation also retains a three-word hit and one record offset in private variables. Compiled register use and spills remain unmeasured. There is no additional view-sized allocation. Only the experimental mixed shader requests the preparation hook. Standalone draws and the independent raw audit use direct reads.

**Smoke checks.** Repeat the [F.3 release run](#94f3-results) with `RWR_DEMAND_CACHE=1` for `verify_bevy_demand` and `verify_bevy_demand_stacks` at `RWR_STACK_SIDE=32`. Repeat the stacks with `RWR_DEMAND_CACHE=0` (also the default). All six supervised runs of `A46D977F` recovered, with 439–494 MiB peak growth over idle. See `target/compute-rasterisation/6039fcb/cache/{cached,mixed,direct}-<backend>-batched/`. Both backends matched their 24 stored images and 22 stack hashes. The largest pane error against the CPU was one sRGB level.

| Clouds + panes | Direct candidate visits | Cached candidate visits |
| --- | ---: | ---: |
| 2 + 33 | 3,150 | 1,398 |
| 5 + 30 | 9,000 | 7,248 |
| 9 + 26 | 16,200 | 14,448 |

The centre invocation saved 1,752 visits in each mix on both backends. Its count includes its own four fill locations. The other 63 invocations contribute separate work. Neighbour queries, cloud selections and mesh visits were unchanged. Check whole-group costs in 3B before interpreting these counts. No timings were taken.

**Checks.** Release tests passed for the voxel plugin (280), compositor (21) and harness (12), including Naga validation and cache write coverage. Workspace formatting, the release voxel all-targets check and strict compositor and harness Clippy passed. Voxel test Clippy with probe features still reported 45 warnings.

###### 9.4F.3B — Verify cache hits and misses

- [x] Compare with [uncached B and stored A](#94f3-results) at 256 × 256 on Vulkan and static-DXC DX12. Verify raw ownership, coverage, depth, filtered linear colour, tie order and final bytes. Reuse the [stored](../ref/plan_00025_stored_hashes.csv), [deep](../ref/plan_00025_deep_queue_hashes.csv) and [mixed](../ref/plan_00025_demand_hashes.csv) hashes and CPU oracle at their existing tolerances.
- [x] Exercise empty groups, clipped borders, outline-only children, opaque intersections, zero alpha and coincident clouds. Include a group whose pixels see different clouds and straddle the eight-key replay threshold. Force both hits and fallback. Verify no stale data across samples, camera changes or the 128-tile batch boundary.
- [x] Separately count work across entire groups, including border fills, unused entries, hits, misses, direct candidate visits and replay scans. Repeat the 2/5/9-cloud mixes at 35 contributions. Keep the centre trace for continuity. A single pixel cannot account for the cooperative fill.

###### 9.4F.3B results

**Based on `459710e`.** Direct and cached B each ran against stored A. The audit now forces each cloud through the same cooperative fill used in mixed resolve. It checks every 4× MSAA location, including uncovered samples, against the independent raw owner, reverse-Z depth and filtered linear RGBA8 buffers. The mixed draw selects one slot from the real directory. Its other cloud visits use direct reads.

**Parity.** Each backend passed 147 matched comparisons per lookup strategy, covering 130,023,424 cloud samples per strategy. No mismatches in either audit or the resolved bytes. Both runs preserved all [48 stored](../ref/plan_00025_stored_hashes.csv), [72 deep](../ref/plan_00025_deep_queue_hashes.csv) and [16 mixed](../ref/plan_00025_demand_hashes.csv) reference records across the two backends. The pane oracle differed by at most one sRGB level. All 12 intersection probes passed per backend and strategy. For each mixed draw, compare the four groups at pixels [128, 136) on both axes. The BLAKE3 input includes each invocation’s visit count, replay count and ordered keys with depth bits, draw rank and linear half colours. It excludes cache counters. All 106 order hashes per backend matched between cached and direct reads.

**Boundary cases.** Seven stationary arms and full-screen glass fill eight keys. The moving eighth arm pushes only some pixels into replay. Across 26 poses, 20 groups contained both short and replayed pixels, including eight groups split 32/32. The 8 px pane covers the upper-left 4 × 4 pixels of the observed group. The first run incorrectly expected all 64 pixels to see it. The supervisor stopped after the assertion and recovered. Added a per-pixel regression test and repeated both strategies from scratch. Both directions exercised outline-only tiles, clipped border hits and a subsequent glass-only draw with zero fills. Repeated the opaque intersections, coincident ties, zero-alpha front surface and full and partial second batches. The trace is 161 KiB per frozen view for verification only.

**Work per group.** Counts below cover all 64 invocations at sample 0 of the 32 px pane, looking from Z = +12. Each invocation receives 35 contributions. All four sample groups agreed here. Candidate visits include the fill. The cached centre hits and direct centre misses are separate from shared neighbour reads.

| Clouds + panes | Direct visits | Cached visits | Reduction | Centre hits / misses | Neighbour hits / misses | Mesh visits |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 2 + 33 | 203,094 | 90,966 | 55.2% | 384 / 384 | 9,216 / 9,216 | 11,008 |
| 5 + 30 | 576,000 | 463,872 | 19.5% | 384 / 1,536 | 9,216 / 36,864 | 9,856 |
| 9 + 26 | 1,036,800 | 924,672 | 10.8% | 384 / 3,072 | 9,216 / 73,728 | 8,320 |

**Interpretation.** One slot saved 112,128 visits in each row. Each fill tested 3,072 candidates and wrote 256 depths including 192 border entries. Neighbours used 144 distinct depths, leaving 112 unread. Each group still completed 320 replay scans. At Z = −12, two clouds plus 33 panes took 117,648 cached visits (42.1% fewer). The first cloud’s cost changes with viewpoint. For the moving edge, 32–119 entries went unread in populated groups and 40 of 112 groups saved no visits, including the eight glass-only groups. Counters matched across Vulkan and DX12.

**Next.** Compare one slot with direct reads in 3C, including the sparse case. Remove the trace, audit and readback overhead from both timed paths. Keep one slot until timings show whether misses justify more storage. These counts alone cannot establish a frame-time improvement.

**Reproduce.** Use the [3A settings](#94f3a-results) with `RWR_DEMAND_CACHE=0` and `1`. Supervise `verify_bevy_demand`, its `_edges`, `_alpha` and `_crossing` variants and `_stacks` with `RWR_STACK_SIDE=8` and `32` on each backend. Compare the ordered `group_order` hashes within each backend. The `group_work` columns are sample index, total visits, fill visits, filled entries, unused entries, centre hits and misses, neighbour hits and misses, mesh visits, replay scans, short pixels and replayed pixels. All 24 final processes from `B5F652BA` recovered with 182–493 MiB peak growth. Local evidence is under `target/compute-rasterisation/459710e/cache-check/matched/`. Release tests passed (281 voxel, 21 compositor, 12 harness), along with workspace formatting, the release voxel all-targets check and strict harness and compositor Clippy. Feature-enabled voxel test Clippy retained the same 45 warnings.

###### 9.4F.3C — Measure and review before scaling

- [x] Use the [release supervisor](#91-results) for balanced serial cached/uncached pairs and repeat uncached controls on both backends. Disable verification, trace writes and readback during timing. Match inputs and scheduling. Include ordinary single-cloud overlap with glass, sparse edges, mesh-only groups and deep stacks. Compare GPU resolve, whole-update median and p95 against run-to-run variation.
- [x] Assess whether misses justify a separate two-slot trial or border duplication warrants a larger workgroup. Keep separate controls for each and account for barriers, storage and lost parallelism.

**Review before 9.4F.4.** Require exact parity with B on each backend. Carry a cache forward only if representative timings improve beyond noise without a material regression elsewhere. Retain direct reads if the evidence is inconclusive. Record the choice and any backend differences before starting the resolution sweep.

###### 9.4F.3C results

**Based on `2992f64` · RTX 5070 Ti.** The [timing fixture](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene/ghosts/check/stored/demand/measure.rs) freezes each 256 × 256 projection once. Both lookup shaders must match stored A byte for byte and retain the same batch and capture counts before warm-up. Release A’s pages before timing. Use 4× MSAA, RGBA16F, eight-key replay and up to 128 tiles per batch. The six views cover the running pink cowboy at time zero with a glass pane, a clipped arm and narrow pane, glass alone, then two, five or nine arms with enough 32 × 32 panes for 35 contributions at the centre.

**Method.** Alternate `01DC CD10 DC01 10CD` twice per process and scene. Each letter starts a new window with 12 warm-up updates. The 0 and 1 windows both use direct reads to measure variation. D uses direct reads and C uses one slot. Disable trace writes, image checks and sample readback inside the window. Check the accumulated overflow flags afterwards. Separate GPU profiling from serial wall time. Sum both batch spans when present, collecting 32 fresh GPU samples per window. Measure 64 whole updates per serial window including hardware capture and blend. The frozen inputs exclude pose evaluation, projection and bin construction. Use the results to compare these fixtures only.

**Results.** The [timings and BLAKE3 hashes](../ref/plan_00025_contour_cache_timings.csv) cover eight GPU pairs and 16 serial pairs per scene and backend. For each window take the median and nearest-rank p95. Report the median of paired changes, with negative values favouring the cache. Noise is the median absolute difference between paired direct controls. The CSV also gives separate medians for each strategy, which can differ from the paired changes.

| Scene | Vulkan resolve | DX12 resolve | Vulkan update | DX12 update | Vulkan update p95 | DX12 update p95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Cowboy and pane | −82.3% | −86.6% | −30.5% | −34.7% | −793 µs | −1,069 µs |
| Clipped edge | −64.7% | −70.6% | −3.1% | −4.1% | −40 µs | −75 µs |
| Glass alone | +7.3% | +15.5% | +0.7% | +0.7% | −32 µs | −15 µs |
| 2 clouds + 33 panes | −34.6% | −39.6% | −9.9% | −13.9% | −277 µs | −454 µs |
| 5 clouds + 30 panes | −10.5% | −14.7% | −5.1% | −8.4% | −168 µs | −387 µs |
| 9 clouds + 26 panes | −3.4% | −8.3% | −1.2% | −4.5% | +483 µs | −635 µs |

**Ordinary overlap.** Cowboy resolve fell from 826 to 146 µs on Vulkan and 1,176 to 158 µs on DX12. Whole updates improved in all 16 pairs on each backend. For the clipped edge the Vulkan update saving of 50 µs was within 54 µs control variation. Glass alone paid 1.9 and 3.5 µs respectively for the cached shader with no possible reuse. The whole-update differences for glass were within noise on both backends.

**Nine-cloud exception.** Repeated both serial series after the first Vulkan p95 increase. Vulkan p95 worsened in 15 of 16 pairs. The two runs added 483 and 448 µs against 257 and 181 µs control variation. The combined median update saving was only 67 µs against 64 µs noise. The separately profiled GPU resolve improved in every pair, even at p95 on aggregate. These separate runs cannot locate the source of the wall-time spikes. DX12 saved 349 µs per update against 106 µs noise and improved median update time in all 16 pairs.

**Approved.** Carry one slot into the ordinary coverage comparison. Keep direct reads for mesh-only controls and as the conservative reference for deep overlap. Do not make caching unconditional or infer a switching threshold from six fixtures. The [3B counters](#94f3b-results) show that eight of nine cloud lookups miss in the deepest case, but the Vulkan tail penalty has not been isolated to the lookup. Reserve a separate two-slot trial for frequent multi-cloud overlap. A larger group is lower priority given the single-cloud speedup despite the unused border. Both variants are deferred.

**Reproduce.** Use the [F.1 release settings](#94f1-results) with `RWR_QUALIFY=batched` and `RWR_STACK_SIDE=32`. Supervise `diagnose_bevy_cache` once and `qualify_bevy_cache` twice per backend in separate processes. Then repeat `verify_bevy_demand_stacks` with `RWR_DEMAND_CACHE=1`. All eight processes of `8C29F0BF` recovered with 439–549 MiB growth over idle. Logs are under `target/compute-rasterisation/2992f64/cache-cost/`. Both strategies matched the stored images before timing. All three deep hashes matched the earlier references on each backend and all 154 traced ordering, work and stack rows per backend matched 3B. All 192 GPU windows per backend returned 32 fresh timestamps each. Release tests passed (281 voxel, 21 compositor, 12 harness), along with workspace formatting, the release voxel all-targets check and strict compositor and harness Clippy. Feature-enabled voxel test Clippy retained 45 warnings.

###### 9.4F.4 — Scale coverage and measure cost

**Producer separation**

- [x] Build B directly from posed geometry, projected points, tile bins and paint. Keep stored A and the sample audit separate. Admit B without reserving A’s raw or filtered winners.
- [x] Check both B shaders against the six [3C hashes](../ref/plan_00025_contour_cache_timings.csv) per backend. Verify the producer can run with a budget below A’s minimum and retires its allocations.
- [x] Check non-square view bounds and row strides at larger sizes under supervision. Separate this feasibility check from matched timing.

**Producer separation results · `2d38dda` plus trial**

The [independent producer](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene/ghosts/check/stored/demand/producer.rs) uses the existing 2,048-point skinning jobs, range projection, [atlas binning kernels](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/producer.rs) and Standard paint. It stops at scatter and packages the projected records, relative headers, block bases, point IDs and paint for replay. It constructs no stored renderer, winner surfaces, depth copies or sample audit. Both lookup shaders use the actual view size for tile stride and contour boundaries.

**Parity.** Both B lookups matched all six approved 256 × 256 hashes per backend, including glass alone and nine clouds. At each larger size the running cowboy and pane matched stored A in a separate process on the same backend, including tile, batch and capture counts. Vulkan and DX12 matched each other at 1080p. Their hashes differed at 256 × 256, 1440p and 4K for A and both variants of B. No cross-backend tolerance was inferred. The cached stack audit retained all 154 ordering and work rows per backend from 3B. The last-tile rejection and recovery test passed on both backends.

| Cowboy and pane | A winners and directory | B directory | B replay inputs | Peak logical A → B | Peak board growth Vulkan A → B | DX12 A → B |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1080p | 138.30 MiB | 68 KiB | 0.76 MiB | 565 → 321 MiB | 740 → 481 MiB | 694 → 438 MiB |
| 1440p | 245.17 MiB | 118 KiB | 0.95 MiB | 940 → 506 MiB | 993 → 739 MiB | 1,206 → 694 MiB |
| 4K | 551.12 MiB | 261 KiB | 1.50 MiB | 2,010 → 1,035 MiB | 2,019 → 995 MiB | 1,974 → 948 MiB |

**Interpretation.** B ran with a 1 MiB ceiling on winner and directory reservations. Only the directory used that allowance. The shared 3,072 MiB total budget still covers camera targets, mesh capture, output and producer scratch. Each view returned to its starting reservation after teardown. The [hash and memory records](../ref/plan_00025_independent_producer.csv) report current and peak reservations separately from sampled whole-board growth above idle. The small B process also exercises the other five fixtures after the cowboy. Its board peak covers all six.

The 4K fixture saved about 1 GiB of observed board growth. A includes two full-resolution verification surfaces, a sparse copy and extra depth and output buffers. The two dense winner buffers alone cost 506.25 MiB at 4K. Do not attribute the whole difference to avoiding sparse storage or project it onto a production renderer.

**Reproduce.** Use the [F.1 settings](#94f1-results) with `RWR_QUALIFY=batched` and `RWR_STACK_SIDE=32`. Supervise `verify_bevy_independent` and `verify_bevy_stored_scale` separately per backend. Leave `RWR_DEMAND_HEIGHT` unset for 256 × 256, then set it to `1080`, `1440` and `2160` in turn. Compare the last hash and the scheduling counts in `independent` and `stored_scale`. Use `RWR_DEMAND_CACHE=1` for the separate `verify_bevy_demand_stacks` and `verify_bevy_stored_budget` regressions. All 20 supervised processes of `B6F1C75F` recovered, with a 4,864 MiB peak allowance, 640 MiB resize allowance and 2,048 MiB reserve. Logs are under `target/compute-rasterisation/2d38dda/paired/`. Release checks passed for 282 voxel, 21 compositor and 12 harness tests, workspace formatting, voxel all-targets checking and strict compositor and harness Clippy. Feature-enabled voxel test Clippy retained the 45 existing warnings.

**Next.** B currently freezes the projection once, checks scatter status on the CPU and uses separate portable count and scatter. A rebuilds its inputs each update and may fuse projection and counting. Match producer work, remove the synchronous status check from timed windows and charge B’s packing cost before measuring frame times. No default changed.

**Match producer workloads**

- [x] Use the same poses, camera, 4× MSAA, mesh capture, tile schedule and blend rules for A and B. Match skinning, projection, counting, scan and scatter, including whether projection and counting are fused. Record any unavoidable differences.
- [x] Reuse allocated GPU buffers on both paths. Check images outside timing and collect overflow status after each window. Reject windows with failed or missing frames.
- [x] **9.4F.4A · Frozen bins.** Freeze both paths immediately after scatter. Time A’s winner rasterisation, Standard contours and page gathering against B’s input packing, GPU copies and on-demand reconstruction. Include mixed resolve and final blend on both sides. This isolates the cost of consuming identical bins.
- [x] **9.4F.4B · Fixed-pose rebuild (primary).** Repeat the same pose and camera every frame, forcing both paths through pose evaluation, skinning, projection and binning. Include all downstream work from 4A. Verify that paused-state shortcuts cannot skip work. Use this comparison for the reproducible whole-update baseline.
- [x] **9.4F.4C · Animated rebuild.** Replay the same sequence of poses and camera transforms at fixed sample times. Confirm the 4B findings under changing coverage and overlap. Keep any future experiment reusing fully prepared, unchanged frames separate.

**Coverage and reporting**

- [x] Run matched A/B pairs with the [approved B lookup strategy](#94f3c-results) on Vulkan and DX12 using the [release supervisor](#91-results). Progress from the small fixture through 1080p, 1440p and 4K as memory admission permits. Start with ordinary gameplay and vary screen coverage independently of stack depth. Include disjoint groups, dense overlap, moving bounds, partial and full grids, narrow panes and full-screen glass.
- [x] Hold the scheduler fixed first. Then cross-check [rectangular capture with occupancy](#d8d-results) for sparse glass. Compare against the hardware producer where inputs match. Keep bins, sample order, mesh depths and blend rules equivalent. Separate timing from readback and compare hashes before regenerating historical captures.
- [x] Record balanced serial median and p95 against A/A variation, host preparation and GPU times for binning, rasterisation, contours, capture, resolve and final blend. Charge work moved into resolve to B. Report peak and retained bytes by resource, observed board growth, retries and rejected scenes. Record where only one strategy fits.

**Storage decision.** Prefer B if it reduces total peak storage with acceptable frame times on representative scenes. Report where A wins, including deep stacks and repeated contour searches. Review the trade-off before adopting a default or adding a hybrid.

**9.4F.4D · Investigate eliminating B’s intermediate packing copy**

- [x] After establishing the baseline, compare the current `Demand::pack` path with writing projected records, tile headers, block bases and point IDs directly into reserved ranges of the final replay buffer. Preserve the reader’s word offsets, paint and instance ranks. Check alignment, binding limits, non-overlapping writes and overflow handling before dispatch.
- [x] Change only B’s buffer layout and writes. Verify matching hashes and scheduling, then repeat the fixed-pose and animated comparisons against the original B. Record bytes copied, peak and retained memory, producer and resolve GPU time, and whole-update median and p95. Account for padding, setup and any remaining copies. Keep the simpler path if gains fall within A/A variation.

###### 9.4F.4 results

**Revision** — `85fa547` plus trial.

**Review recommendation.** Keep A as the reference and for deep overlaps. Carry B with the one-slot lookup as a memory-saving option for ordinary scenes. Keep CPU tile batching for these comparisons. B can win at high resolution, but repeated searches through a stack and the Vulkan motion tails rule out a universal switch. No renderer default, automatic selector or hybrid is proposed here.

**Matched work.** The [supervised trial](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene/ghosts/check/stored/paired/mod.rs) shares a range projector, 2,048-point skinning jobs, unfused portable count, relative block scan and scatter. Both receive the same ordered cloud directory, 4× samples, panes, 128-tile CPU batches, eight-key mixed replay and final blend. Ordinary overlap uses the approved one-slot cache, mesh-only and deep cases use direct lookup. A runs packed rasterisation and nearest-first Standard contours over full-view bins for each actor. It reuses a single dense raw/filtered pair and copies only covered rows before the next actor. B copies projected points, headers, bases, IDs and paint into one read-only replay input. Reconstruction is charged to its resolve.

- **Frozen** primes the pose at zero, then dispatches neither projection nor bin construction during sampling. Both consumers still prepare their own inputs each update.
- **Fixed** evaluates the same pose each update. **Motion** repeats 12 samples at 40 Hz with lateral movement. The camera stays fixed and each actor's directory covers its swept bounds, so changing coverage cannot silently change the scheduler. These are small controlled grids of 4 × 3 characters, including a shifted edge, not the entire LAB BENCH catalogue.
- Each mode checks dispatch counts, completed frames, per-rank scatter flags and whole-view overflow after each window. Image hashes are taken separately. The serial order is `01AB BA10 AB01 10BA`, with four warm-ups and 24 measured updates per window. 0 and 1 repeat the left path. Use the median of four within-pair differences and compare it with the median absolute control difference. Tail figures use nearest-rank p95 per window. Independent medians need not subtract to the paired delta.
- [Timings](../ref/plan_00025_matched_timings.csv) include host pose and encoding time and a separate GPU profile. GPU producer spans skinning through scatter. Capture includes header setup and work between resolves. The first downstream interval also includes the status copy. Each batch contributes to resolve. Blend is measured once per view. The timestamp limit allows 12 samples per profile except six at 4K. Serial windows always cover two motion cycles.

**Fixed-pose cowboy and pane.** Values are serial milliseconds. Negative deltas favour B.

| View | Vulkan A → B | Paired Δ / control | DX12 A → B | Paired Δ / control |
| --- | ---: | ---: | ---: | ---: |
| 256 × 256 | 1.59 → 1.73 | +0.10 / 0.05 | 2.08 → 2.11 | −0.01 / 0.05 |
| 1080p | 7.12 → 7.21 | +0.11 / 0.06 | 7.22 → 6.82 | −0.40 / 0.16 |
| 1440p | 11.84 → 12.60 | +0.61 / 0.87 | 11.14 → 10.25 | −0.87 / 0.06 |
| 4K | 30.11 → 27.93 | −2.05 / 0.40 | 23.03 → 21.10 | −2.02 / 0.43 |

At 4K B won all four fixed pairs on each backend. Frozen savings were 2.59 ms Vulkan and 1.87 ms DX12. Motion saved 2.10 ms on DX12. Vulkan motion favoured B in three pairs (paired median −1.43 ms), but median p95 rose from 26.12 to 30.69 ms. Two runs had sizeable spikes. At 1080p Vulkan motion cost an extra 0.88 ms. Retest pacing before treating B as a reliable latency improvement.

**Depth and coverage.** At 256 × 256 the two-cloud, 33-pane stress case added 0.60 / 1.24 ms (Vulkan / DX12) to B. Nine clouds and 26 panes added 2.40 / 5.51 ms. Each extra replay can reconstruct the same surface. The narrow pane instead saved 0.16 / 0.18 ms. Switching that pane to D.8D's eight 32-tile rectangles cut hardware draws from 64 to eight but brought the A/B difference inside noise on both backends. This changes both grouping and queue construction. Do not infer a general scissor cost from this comparison.

**Storage.** The [resource ledger](../ref/plan_00025_matched_storage.csv) records logical bytes and sampled process peaks separately. The common charge includes the camera, output, 16 MiB mesh pool, shared transfer reserve and producer buffers with conservative allowances. Add the dense pair, clear depth and A pages for A, or the B directory and replay input for B. Persistent reservations are retained through the window and released on teardown. These are estimates of single-path requirements. Each paired process actually keeps both sides resident. Board growth is a process maximum shared by every case in that process.

| View | A estimate | B estimate | Reduction | Paired board growth Vulkan / DX12 |
| --- | ---: | ---: | ---: | ---: |
| 1080p | 494 MiB | 322 MiB | 172 MiB | 778 / 695 MiB |
| 1440p | 813 MiB | 507 MiB | 306 MiB | 1,030 / 954 MiB |
| 4K | 1,725 MiB | 1,036 MiB | 689 MiB | 1,809 / 1,720 MiB |

At 4K, 506 MiB of the difference comes from two full-size winner surfaces and 127 MiB from the test's zero-depth buffer. A's sparse pages and directory cost 58.2 MiB against B's 1.8 MiB extra. Most of the saving depends on this implementation of A. All paired cases fit and no measured window required a retry. The earlier 1 MiB winner ceiling remains the independent B-only admission check.

**4D · Direct replay writes.** The [layout test](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/test_support/winners/replay.rs) reserves disjoint aligned ranges for records, relative headers, block bases, IDs and paint. Bind group swaps occur outside timing. Both readers use word offsets and identical ranks. Direct mode writes the table once and the normal pose, job and paint uploads remain. It removes all five per-actor GPU packing copies. Its residual pack span includes the status copy and timestamp spacing. The experiment requires visible ranks, since the existing rejected-actor clear targets a whole scratch buffer. A shipping allocator would need a range clear or a validity flag.

- Repeat the four orders with B as its own control and D as the alternate. At 4K D avoided copying 1,577,288 bytes per frame for 56 bytes of extra alignment. The GPU packing interval fell from 24.50 to 3.07 µs on Vulkan and 5.58 to 2.19 µs on DX12. Neither fixed nor moving whole-update deltas cleared the control spread there.
- The 12-character grid avoided 6,560,016 bytes for 628 bytes of extra padding. Vulkan's packing interval fell from 125 to 8 µs. Fixed and moving medians improved by 169 and 148 µs against control differences of 125 and 91 µs. DX12 changed by +7 and +16 µs within noise. Single-cowboy results at intermediate resolutions varied by backend and mode.
- **Keep the copy path as the simpler baseline.** Preserve direct writes as a candidate for larger actor counts. In isolation the duplicated payload that could be released is the copied bytes less padding, about 1.50 MiB at 4K or 6.26 MiB on the small grid. Both binding sets remain allocated for this experiment. The direct comparison's combined peak includes the extra target and reached 2,022 / 1,813 MiB of sampled board growth at 4K. No independent D high-water reduction was measured.

**Verification and reproduction.** [Frame hashes](../ref/plan_00025_matched_hashes.csv) cover all 12 steps per scene and backend. A/B, rectangular occupancy and B/D agreed over 480 paired image comparisons. Matching first frames reproduced the earlier cowboy and 3C hashes. The separate `intersections` (`oit-wall`) and `verify_bevy_ghosts` controls agreed on all 12 RGBA probes per backend. These check common tilted-pane inputs only. They provide no comparable hardware timing for the wider fixtures.

Use the 9.1 release supervisor and F.4 producer settings above with `verify_bevy_matched`. The measured builds were `B4FFC1AC` for baseline and `4F9EC182` for the extensions. Run each set on Vulkan and DX12 in separate processes. Leave `RWR_F4_PILOT` unset for measurements.

| Series | RWR_F4 at 256 × 256 | Extra settings | Larger views |
| --- | --- | --- | --- |
| Baseline | `cowboy,edge,glass,pair,deep,near,far,apart,full,partial` | None | `cowboy` at 1080, 1440 and 2160 |
| Occupancy | `edge` | `RWR_F4_OCCUPANCY=1`, `RWR_RESOLVE_TILES=32` | None |
| Packing | `cowboy,full,deep` | `RWR_F4_DIRECT=1` | `cowboy` at 1080, 1440 and 2160 |

The initial Vulkan pilot failed parity before timing. The stored contour kernel needed a size-only uniform and four sample planes. Corrected both, then restarted qualification. All 29 guarded processes recovered, including the rejected pilot. Logs are under `target/compute-rasterisation/85fa547/matched/`. Passed 283 voxel, 21 compositor and 12 harness release tests, formatting, voxel all-target checks and strict compositor and harness Clippy. Feature-enabled voxel test Clippy returned to its 45 existing warnings after a checked-cast cleanup.

**Review before F.5.** Decide whether to keep A for deep scenes and B for memory pressure as research baselines. The 16 MiB mesh pool admitted every measured case. There is no evidence here that compacting mesh fragments is the next priority.

###### 9.4F.5 — Consider compact mesh fragments

- [x] **Deferred at [9.4F.4](#94f4-results).** The 16 MiB mesh pool admitted every measured case. Revisit [one colour with four exact depths](plan_00037_unified_transparency.md#optional-follow-up--four-exact-depths) only if mesh storage limits admission. The compact format was not tested here.

**Existing evidence and controls**

**Mixed cost.** [Plan 37 · 4G](plan_00037_unified_transparency.md#4g-results--3f921cf-plus-trial) measured 3.297 ms Vulkan and 2.563 ms DX12 for the named 4K GPU passes with one narrow crossing pane. The corresponding mixed batch spans were 2.982 and 2.263 ms. Preserve the 4× sample addresses and hardware mesh depth when substituting compute cloud winners. Compare matched bin counts and stack depths. Time serial updates separately. The 1,208 MiB projected view and passing two-level image tolerance apply to static, unlit, untextured alpha triangles. Full-screen glass and moving bounds still need qualification.

- [x] Use [E · Sparse tiled composition](plan_00037_unified_transparency.md#stage-3--merge-by-sample) as the integration target. Freeze mesh inputs when comparing hardware and compute cloud winners. Check mesh-only tiles, cloud-only tiles, shared samples and depth ties before timing.

- [x] Compare against [hardware depth peeling and per-sample lists](plan_00037_unified_transparency.md#22--hardware-depth-peeling) within their verified limits. Follow [Plan 37’s approved mask policy](plan_00037_unified_transparency.md#4d--coverage-masks-and-depth-reconstruction). Keep 20-byte masks for constant depth and sample-invariant shading where half colour suffices. Preserve hardware per-sample depth for general meshes.

**[Plan 35 · 5C](plan_00035_surface_storage.md#5c-results) provides a hardware comparison.** A tilted opaque mesh correctly blocked two fading arms from both camera directions. The same mesh with ordinary alpha blending appeared behind both arms everywhere. Reuse the front, middle and rear probes when evaluating compute composition. Require the correct linear colour at all three positions in both directions before claiming support for intersecting transparent meshes.

**[D.6 cost reference](plan_00018_voxel_rendering.md#7c7d6-results).** The full-grid hardware trial spends more GPU time gathering winners and scanning rectangles than drawing owners on both backends. Time the tile directory, batched gather and rasteriser independently. A faster compositor could benefit both approaches. Compare rasterisers with the same candidate lists, sample order and composition rules so changes in those costs stay visible.

**Hardware reference.** Use [High's hardware atlas and compute compositor](plan_00035_surface_storage.md#stage-2a--pack-hardware-surfaces-into-an-atlas) as the comparison for fully tiled compute. Replace hardware winner selection first, keeping the same composition rules. Compare per-sample owners, depths and colours before considering fusion inside a workgroup.

- [x] Reproduce the [two-ghost reference](plan_00035_surface_storage.md#stage-2--establish-the-overlap-reference) with independent compute surfaces.

- [x] Reverse the camera around two fading characters and intersect them with a transparent Bevy mesh. Record where back-to-front item sorting fails because the nearest surface changes across the image. A single fullscreen transparent item has only one sort position.

- [x] Use fixed layer counts and Bevy’s order-independent transparency as controls. Exact ordinary transparency must handle deeper stacks without truncation. Compare [local sorting with exact overflow and iterative front-to-back traversal](../plan_00027_point_cloud_render_strategies.md#resolving-deep-transparent-stacks) using identical winners, mesh inputs and tie order.

- [x] Document the supported overlap cases and fallback for the two-character experiment.

#### 9.4A–C results

**Scope.** Based on `9075cf3`, RTX 5070 Ti, 256 × 256, linear RGBA16F, 4× MSAA. The [test provider](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene/ghosts.rs) computes a separate Standard surface for each of two models. Each uses its own 8 × 8 tile directory and saved colour/depth buffer. The [shader](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/scene/ghosts/provider.wgsl) contributes at most one covered sample per model to the existing Plan 37 resolver. Four storage bindings carry both directories and both winner buffers. The frame stays on the GPU until the test reads it for verification.

**9.4A · Two independent surfaces.** With no selected mesh a single fullscreen draw blends the pair over opaque colour. The red and blue arms each contribute half opacity, leaving 25% of the green background where both overlap. Each camera direction had 39,697 shared samples. Reversing the camera swapped the front arm at the centre. Coincident arms produced 53,965 exact depth ties. At a tie blue follows red, then mesh primitives follow both. The CPU checks recompute the blend from the saved winners, so they test ordering and composition. The analytical probes below check expected surface colours independently.

**9.4B · Shared ordering.** A participating mesh switches the same cloud pages to the [Plan 37 compositor](../../../crates/bevy_msaa_oit/src/mesh.wgsl). It captures actual hardware mesh depths for each sample, merges them with the two streams and blends once. Hardware and compute used the same pane, cameras and probe positions. No mesh sort centre enters the calculation.

**9.4C · Intersections and motion.**

- The 80° pane cuts across two arms. From both directions the left, centre and right probes see the pane in front of both, between them and behind both. All 12 RGBA8 pixels per backend (two directions × three positions × transparent or opaque) matched the hardware control exactly. Sorting the entire pane between the arms would give the correct answer at the centre only.
- Moving the parallel pane alone through Z = −5, 0, +5 and back to −5 preserved correct ordering. This bypasses the stale retained sort position seen in 9.3 for participating meshes. Ordinary Bevy transparency remains unchanged.
- The pink cowboy and female agent used `running` at 0.1 and 0.2 s. A half-width pane covered opposite halves on camera reversal. Of the 256 logical 16 × 16 tiles, 97–102 had only glass, 16–23 only characters and 26–31 both. All four frames needed both character orders. In the first frame the cowboy led 11,612 samples, the agent led 10,808 and 778 tied.
- Across the 15 full-frame CPU comparisons per backend, the maximum deviation was one 8-bit channel step (tolerance two). Those comparisons cover the unoccluded pair, moving parallel glass, coincident clouds, arm motion and animated characters with Standard ink. The tilted pane uses the twelve separate analytical probes, not a full-frame depth reference.

**Limits and fallback.** This is a supervised test with two fixed full-view reservations, opaque point colours, half-opacity surfaces and Standard outlines. It exercises the tiled mesh resolver with conservative full-view cloud bounds. The viewer and exports are unchanged. Without a participating mesh the provider draws the pair itself. On recoverable preparation failure the plugin leaves ordinary meshes in place and can use the pair draw with degraded mesh ordering. Unsupported attachments skip the overlay. Pool overflow rejects the whole overlay. Only normal mesh and no-mesh routing were exercised here. Retest rejection, moving sparse allocations and deeper stacks separately. No performance claim.

**Reproduction.** Use the [9.1 build and GPU guard](#91-results) with `RWR_CAMERA_HDR=1`. Run `oit::live::intersections` with case `oit-wall` for the hardware control and `verify_bevy_ghosts` for compute, each in its own process per backend. Under `target/compute-rasterisation/9075cf3/overlap/` compare `intersection` RGBA arrays in `stderr.log` for hardware `215703` / `215706` and ghosts `220817` / `220820` (Vulkan / DX12). The 9.1–9.3 regression cases `verify_bevy_view`, `verify_bevy_scene` and `verify_bevy_fade` passed on both. The 268 ordinary release tests, formatting and default plugin check passed. Clippy retained the existing 45 warnings.

**Decision approved.** Keep the Plan 37 shared resolver as the correctness baseline and compare GPU tile binning with the existing CPU tile lists in 9.4D. Measure dispatch changes separately.

### 9.5 — Cull whole characters and clusters before skinning

Follow the [7D decision](#7d-results). Use 7A’s posed character bounds and exact per-sample depth testing as the baseline. Trial the two-level character test (8 × 8 and 32 × 32 cells) only as an opt-in comparison for views with substantial opaque cover and directly readable scene depth. Skip the pyramid for clear backgrounds. Repeat the standalone fixtures with the actual opaque pass and include the cost of accessing its depth.

| Level | Test | Work potentially avoided |
| --- | --- | --- |
| Character | Entire animated bound hidden by opaque geometry | All voxel transforms and rasterisation for that character in this view |
| Bone or spatial cluster (deferred) | Conservative posed bound hidden, including outline expansion | Transforms and rasterisation for a hidden limb or group of points |
| Sample | Projected depth behind the corresponding opaque sample | Contention and winner updates for that sample |

- [x] Build a conservative depth pyramid from the current opaque pass. For reverse-Z take the minimum across samples and child texels, including clear values. Cull only when the nearest possible bound depth is strictly behind every covered region. Keep uncertain, near-plane-crossing and partially exposed bounds.
- [x] For fused skinning, reject work per view before dispatching or processing a group. For shared staged centres, skip skinning only when every consuming view rejects the group. Include capture cameras. Measure whether waiting for multiple views’ depths costs more than sharing centres saves.
- [x] Build a repeatable scene with solid walls, building corners, narrow doorways and moving characters. Include full concealment, a hand or outline peeking out, camera motion revealing a paused character and different visibility in two cameras. Compare colour and depth against the control at 1× and 4× MSAA.
- [x] Compare the baseline with early whole-character rejection enabled and disabled. Record rejected samples, points actually skinned, pyramid construction, copies, synchronisation, composition, peak VRAM and frame p95. Repeat on unobstructed LAB BENCH to quantify overhead. Use the results to decide when to enable each level.

#### 9.5 experiment

The [supervised offscreen fixture](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/occlusion.rs) reads Bevy’s current depth attachment between the opaque and transmissive passes. Both routes copy the same depth samples and perform the same final hardware depth test. Only the trial builds the hierarchy. Force it on clear frames to measure wasted work.

The first view skins its own survivors. The second computes the missing set by removing the first view’s survivors from its skinning mask. It retains its own projection mask. This tests sharing without a CPU fence or waiting for the capture camera’s opaque pass before drawing the first view. Reuse requires identical ordered actors, point ranges and poses in both views.

#### 9.5 results

**Decision approved.** Keep 7A plus exact sample tests as the default. Reserve the two-level test for opt-in use with substantial opaque cover. Skip it for clear viewer, LAB BENCH and isolated capture backgrounds. Keep bone and cluster culling deferred. A strong GPU saving behind a solid wall did not translate into a consistent frame saving on the more distant full grid.

**What changed.** The test reuses the [7D shader](../../../crates/bevy_voxel_anim/src/render/test_support/culling/depth.wesl). It keeps the smallest reverse-Z depth across every sample in each 8 × 8 cell, then reduces those cells to 32 × 32. Bounds wider or taller than 64 pixels query the coarse level. Every intersecting cell must be strictly nearer. A hole, equality, missing bound or near-plane crossing keeps the character. The CPU query expands the padded posed box by another four pixels for Standard outlines.

The 7A mask and the hierarchical mask feed the same kernels. Each 2,048-point skin job and each 128-point projection job checks its actor bit before transforming points. Rejected jobs still launch. Both routes clear stale records, reserve the same tile ranges, perform exact sample tests and composite into Bevy’s colour and depth attachments. Fixed work remains even behind a solid wall. The fused single-character path gates the combined transform and projection. The grid uses staged centres.

**Storage and synchronisation.** At 1,920 × 1,080 both routes read 4× depth into the same 31.64 MiB buffer per view. The two levels add 137,760 bytes and each query adds 24 bytes. Snapshot time includes the texture read and buffer write. No second depth copy, CPU visibility readback, cross-view fence or extra submission sits on the hot path. The fixture reserves both paths together. Board growth therefore measures the entire process and concurrent desktop activity. It cannot isolate a route’s incremental VRAM.

**Image and depth checks.** At `3c67d66` plus this test, all 58 same-backend comparisons per API matched the control’s resolved image, incoming depth and final sample depth exactly. The [parity records](../ref/plan_00025_95_parity.csv) include the control hashes and actual mask populations. Skinned point counts sum the scheduled range lengths selected by those masks. Candidate sample counts come from replaying coverage on the CPU against the copied depth, before winner selection.

- At 384 × 224, both 1× and 4× kept a six-pixel strip at the edge of the cowboy, a corner and four running phases in a narrow doorway. The 4× strip retained 537 visible samples even though 75,220 of 76,168 candidate samples failed depth. A full wall skipped all 1,923 transforms. The paused camera reveal, hide and second reveal used the current frame’s mask.
- With the first camera behind the wall, the offscreen capture still skinned all 1,923 points. After the first camera moved into the clear, the second camera projected all 1,923 with zero additional transforms. On identical full-grid cameras the second view reused all 577,013 centres.
- Cross-backend equality is a separate question. Sixteen of 106 records differed between Vulkan and DX12, all on grid scenes and already different in the controls. The partial corner and wall also differed in the incoming opaque depth hashes. Sample counts agreed. No cross-backend pixel tolerance is inferred from a hash.

**1,920 × 1,080, 4× MSAA · RTX 5070 Ti.** The [timing table](../ref/plan_00025_95_timings.csv) gives serial whole-update median and p95, both orders and separate GPU medians. Two runs per backend, each with 12 warm-ups before each 36-frame block in both orders, give 144 uninstrumented updates per variant. Another 72 frames per variant use GPU timestamps. The two builds used the same rendering logic. Their untimed pilots matched on every common case. Times below are median / p95 in milliseconds. The last column gives the change in GPU time for the voxel work in microseconds, including depth access and composition.

| View | Characters kept | Points skinned | Vulkan exact → early | DX12 exact → early | GPU Δ Vulkan / DX12 |
| --- | ---: | ---: | --- | --- | ---: |
| Full, open | 274 | 577,013 | 2.17 / 2.44 → 2.21 / 2.54 | 2.68 / 3.03 → 2.78 / 3.18 | +45 / +43 |
| Full, corner | 62 | 135,073 | 2.35 / 3.07 → 2.31 / 2.64 | 2.83 / 3.25 → 2.88 / 3.34 | −24 / −62 |
| Full, wall | 0 | 0 | 2.34 / 2.81 → 2.34 / 2.68 | 2.77 / 3.24 → 2.74 / 3.25 | −110 / −173 |
| Partial, open | 211 | 436,478 | 2.89 / 3.16 → 3.05 / 3.50 | 3.91 / 4.40 → 4.13 / 4.56 | +45 / +42 |
| Partial, corner | 86 | 178,477 | 3.08 / 3.58 → 3.12 / 3.76 | 4.03 / 4.53 → 4.01 / 4.59 | −48 / −81 |
| Partial, wall | 0 | 0 | 3.17 / 3.58 → 3.00 / 3.46 | 4.01 / 4.51 → 3.81 / 4.30 | −164 / −198 |

The closer partial grid generated 11,336,437 candidate samples against 1,642,071 on the full grid. Behind the partial wall both runs improved on both APIs. Open frames consistently lost time. Corner results varied by backend and run, so the percentage of actors rejected is insufficient to choose the route. Single-view GPU medians were 25–95 µs for depth access, 36–42 µs for the pyramid, 5–16 µs for early masks and 69–95 µs for composition. Timed board growth peaked at 1,039 MiB on Vulkan and 954 MiB on DX12. The two final parity children peaked at 1,144 and 960 MiB. All recovered.

**Two offscreen views.** Ordered reuse changed whole-update median / p95 from 4.06 / 4.68 to 3.99 / 4.39 ms on Vulkan and 4.58 / 5.16 to 4.51 / 4.93 ms on DX12. The extra mask work cost roughly 5–6 µs and the skin interval fell by 11–16 µs. Vulkan’s combined depth snapshot interval rose from 71 to 224 µs in the timestamp run. The two-view GPU total therefore worsened on Vulkan and barely moved on DX12. Retain independent views as the reference. Ordered reuse avoids an all-view wait, so these figures do not measure a hypothetical barrier that collects every depth attachment up front.

**Reproduction.** Start from `3c67d66` plus this fixture. Use the [9.1 build and GPU guard](#91-results) with `visibility-probe,bevy/statically-linked-dxc,bevy/multi_threaded`. Run `verify_bevy_occlusion` in separate Vulkan and DX12 children, one at a time. Use `RWR_GRID_FRAMES=target/compute-rasterisation/4323330/workload-run2-1080/frames`, `RWR_TIER_ORDER=r`, `RWR_CONTOUR_COMPARE=search`, `RWR_CAMERA_HDR=1`, `RWR_SAMPLE_WORK=1` and `RWR_BIN_DETAIL=1`. Set `RWR_RASTER_PILOT=1` for parity and unset it for timings. Under `target/compute-rasterisation/3c67d66/occlusion/`, inspect `occlusion_check` and `occlusion_us` in each child’s `stderr.log` and recovery in `result.json`. The process guard requests 4,864 MiB growth, 640 MiB resize headroom, 2,048 MiB reserve and a 300 s deadline.

**Verification.** Discarded the first Vulkan pilot when the mesh pipeline warmed up between captures. The fixture now checks panel coverage before comparing. Use `pilot3` for parity and `timed` plus `repeat` for timings. The six supervised reruns of `verify_bevy_view`, `verify_bevy_scene` and `verify_bevy_fade` passed. Release library tests passed for the voxel plugin (284), compositor (21) and harness (12). Workspace formatting, default-feature plugin check and strict compositor and harness Clippy passed. Feature-enabled voxel test Clippy retained 45 existing warnings. Production rendering, interactive controls and exports are unchanged.

#### 9.5 follow-up — Reduce hierarchy overhead

Keep the 9.5 hierarchy as the control. Run each trial against its predecessor with the same camera, projected queries, opaque meshes and Standard composition. Check the [approved hashes](../ref/plan_00025_95_parity.csv) separately for each backend. Time the combined snapshot and reduction interval as well as serial frame time.

- [x] **A · Fuse snapshot and fine reduction.** Preserve every depth sample for exact shading while writing one conservative minimum per 8 × 8 workgroup. Keep padded lanes active at barriers.
- [x] **B · Use subgroup minima.** Compare against A with identical coverage. Preserve a portable fallback and avoid assuming a fixed wave width.
- [x] **C · Skip unused coarse cells.** Omit the 32 × 32 dispatch only when no valid projected bound needs it. Check both branches, including a distant grid with small projected bounds.
- [x] Review order-balanced timings, noise, memory recovery and parity on Vulkan and DX12. Keep the opt-in policy and production paths unchanged.

#### 9.5 pyramid results

**Revision.** `80d6a47` plus the [snapshot trial](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/occlusion/pyramid.wesl). No changes to normal viewer rendering, exports, or the clear-background policy.

**Method.** Use the [9.5 fixture](#95-experiment) on the same 1080p grids and add a distant 274-character view at 2.75 times the full-grid camera distance. Its corner crosses the centre because the original edge hides the entire distant roster. Force the hierarchy even in open views for comparison. Keep the same buffer sizes, per-sample depth copy and exact shading. The clear-background policy remains unchanged.

- A uses each 8 × 8 snapshot workgroup to reduce all in-view samples to one minimum. Padding contributes the maximum unsigned value. Clear samples still contribute zero. This removes a second read of 31.64 MiB per 4× view and one dispatch. The buffer remains allocated for shading.
- B uses `subgroupMin`. One lane per subgroup contributes its complemented minimum to a workgroup atomic maximum. A single workgroup barrier precedes the final read. This works without assuming which lanes form each subgroup. A is the portable control.
- C checks the CPU queries after padding and clipping. If every valid extent is at most 64 px on both axes, skip `reduce32` and select the fine-only kernel. That kernel cannot read the now stale coarse buffer. A single larger bound restores the two-level path for that view.

**Correctness.** Each of A, B and C matched all 106 approved records per backend, including the three hashes and work counts. Each also produced the same six [distant-grid records per backend](../ref/plan_00025_95_pyramid_distant.csv). Independently recomputed every generated minimum from the raw snapshot in 61 early-rejection checks per variant per API. On both APIs C skipped the coarse level in the three distant cases only. The distant corner retained 166 of 274 actors. The first Vulkan pilot was discarded because the original corner concealed all 274. No historical frames were regenerated.

**Initial exploratory timings.** [Paired measurements](../ref/plan_00025_95_pyramid_exploratory.csv) and [supervisor results](../ref/plan_00025_95_pyramid_initial_runs.csv). An additional GPU application was running throughout. Whole-frame medians and p95 varied substantially. These measurements cannot establish an interactive performance gain.

| Combined snapshot and reduction | Vulkan | DX12 |
| --- | ---: | ---: |
| A against separate, median saving across nine scenes | 62.2 µs | 88.2 µs |
| A faster, per order | 36/36 | 36/36 |
| B against A, partial grid savings across open, corner and wall | 6.1–6.8 µs | 8.2–9.2 µs |
| B faster across all scenes, per order | 22/36 | 36/36 |

A also replaces the four scalar stores in the original multisample snapshot loop with a vector store. The savings cover both changes. Isolate the store layout before attributing them entirely to dispatch fusion. B was effectively tied on Vulkan's full and distant views. The largest pooled A/A depth differences were 35.73 µs on Vulkan (full wall) and 0.27 µs on DX12.

**Recovery stop.** The first Vulkan C timing child returned zero, but board use ended at 4,606 MiB against 2,642 MiB idle after the 10 s recovery window. Exclude that child and stop the series. Liftoff was active, but whole-board telemetry cannot attribute the increase to one application. All six final parity children and all ten A/A and A/B timing children passed the guard.

**Reproduction.** Use the [9.5 build and supervision settings](#95-results) with `verify_bevy_occlusion`. Set `RWR_PYRAMID_BASE` and `RWR_PYRAMID` respectively to `separate` / `separate` for noise, `separate` / `fused` for A, `fused` / `waves` for B and `waves` / `waves-auto` for C. A portable `fused-auto` variant is also available. Verify the candidate with `RWR_RASTER_PILOT=1` first. Unset it for measurements. Each process uses both orders with 12 warm-up and 36 measured updates per side per order. GPU timestamps use separate blocks with the same schedule. The initial A and B series repeated in reverse backend order. Report the median of the four within-order differences per scene. See `target/compute-rasterisation/80d6a47/pyramid/` for local logs.

**Checks.** Release library tests passed for the plugin (286), compositor (21) and supervisor (12). Formatting, the default plugin check and strict compositor and harness Clippy passed. The feature-enabled plugin tests retained 45 existing Clippy warnings.

##### 9.5C results

**27 December 2026 · `cb5ed05`** — Reused the verified release executable on the RTX 5070 Ti after Liftoff closed. Repeated the C pilot, B/B noise control and B/C comparison using the settings above. Each backend ran both timing series twice, reversing backend order on the second run. The [paired measurements](../ref/plan_00025_95_pyramid_idle_c.csv) exclude the failed child and all earlier exploratory timings. A and B's earlier comparisons remain exploratory.

**Parity and recovery.** Both pilots matched all 106 approved records and the six distant records per backend. C used the fine level alone in exactly three of 61 checks per backend. All ten [supervised runs](../ref/plan_00025_95_pyramid_idle_c_runs.csv) exited successfully with both memory boundaries and passed the unchanged recovery guard. The four B/C runs began at 1,905 MiB and 2–3% GPU utilisation, peaked 696–750 MiB above baseline and returned to 1,905 MiB.

**Time saved by C over B.** Each entry is the median of four paired differences at 1080p. The last two columns include mask selection as well as the snapshot and reductions.

| Distant view | Vulkan depth | DX12 depth | Vulkan through mask | DX12 through mask |
| --- | ---: | ---: | ---: | ---: |
| Open | 7.12 µs | 5.46 µs | 8.23 µs | 5.34 µs |
| Corner | 7.21 µs | 5.63 µs | 9.94 µs | 5.10 µs |
| Wall | 7.29 µs | 5.22 µs | 9.70 µs | 4.27 µs |

C was faster through mask selection in all 12 distant pairs on each backend. The largest absolute per-scene median difference through that stage in B/B was 0.224 µs on Vulkan and 0.088 µs on DX12. Full and partial grids kept both levels, with median differences no larger than 0.30 µs and 0.12 µs respectively. Serial frame medians differed by up to 68 µs and 54 µs even in B/B. The measurements support a small GPU saving on distant views. They do not establish a viewer FPS gain.

**Approved.** Retain C for the opt-in opaque depth hierarchy. Use `waves-auto` with subgroup support and `fused-auto` for the portable path. Skip the coarse dispatch when every valid padded, clipped query fits within 64 × 64 px. Keep both levels for larger queries and continue bypassing the hierarchy on clear backgrounds. Preserve the portable fallback and leave production rendering unchanged.

### 9.6 — Verify integration and fallback

#### 9.6A — Integration readiness audit

**Reviewed at `6197354`.** The offscreen tests prove that Bevy can schedule the rasteriser. The application cannot select it yet. High still compacts billboards. A successful viewer, LAB BENCH or PNG run on High would not verify compute rasterisation.

- [x] Trace plugin registration, shader loading and the existing graphics settings.
- [x] Compare the live camera pilot with the grid and transparency experiments. Identify which inputs come from the application.
- [x] Trace draw ownership, fallback reporting and capture readiness. Identify a first integration test and the remaining verification work.

| Boundary | Evidence | What remains |
| --- | --- | --- |
| Plugin and shaders | [Dispatch](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs) gates the [standalone WESL loader](../../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone.rs) and the whole rasteriser behind `cfg(test)`. [Cargo](../../../crates/bevy_voxel_anim/Cargo.toml) lists WESL, the benchmark harness and the mixed compositor as dev dependencies. `visibility-probe` only enables diagnostics. | Separate the required kernels and view state from benchmark fixtures, environment switches, timestamps and readback. Use the host device. Check support before constructing optional pipelines. Keep asset-only hosts working. |
| Single view and embedded fallback | The [9.1 adapter](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view.rs) takes a live transform and skin matrices. Its [test host](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests.rs) supplies one cowboy model and clip. The original opaque pilot accepted one CPU-visible draw, perspective, 4× MSAA and up to 640 × 480. [B.3B](#96b3b--replace-the-pilot-cap) replaces the size cap with resource checks. | Resolve the actual draw’s point range, pose buffer and slot, transform and appearance from [validated extraction](../../../crates/bevy_animated_pointclouds/src/render/extract.rs). Switch models without stale geometry. Include the [embedded character](../../../src/plugins/viewer/catalog.rs) without installation discovery. |
| LAB BENCH | The [9.5 grid](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/occlusion.rs) reads real Bevy depth. `Pass::upload` constructs its own poses, draw list and camera from the fixture. | Consume live per-view membership, independent pose slots and stable draw order. Keep 7A and exact samples on clear backgrounds. Reserve [9.5C](#95c-results) for opaque cover. |
| Scheduling and capability | [9.1](#91-results) exercised offset viewports, resize, removal and fallback. [9.2](#92-results) checked opaque depth and a transparent panel. The adapter builds pipelines synchronously and requires subgroups and 64-bit atomics. The portable pyramid does not remove those requirements. | Check asynchronous readiness, resource limits and device replacement before suppressing billboards. Verify actual SDR output, UI and gizmos. Earlier prepass consumers still cannot see late voxel depth. |
| Ownership and reporting | [TrialSurface](../../../crates/bevy_animated_pointclouds/src/render/draw.rs) intercepts one draw. The pilot explicitly expects zero billboard submissions on a compute frame. [View reports](../../../crates/bevy_animated_pointclouds/src/render/status.rs) count billboard members and [LAB BENCH](../../../src/plugins/viewer/benchmark/renderer.rs) requires a complete matching report. | Choose one owner per view before [queueing](../../../crates/bevy_animated_pointclouds/src/render/queue.rs), including cached indirect runs. Record actual composition, member count and fallback reason for the same camera, frame and device generation. A skipped draw alone cannot signal success. |
| Photographrwr and F12 | [F12](../../../src/plugins/viewer/photo.rs) creates a [frozen draw](../../../crates/bevy_voxel_anim/src/snapshot.rs) with its own pose buffer and no skeleton parent. The pilot walks skeleton children. [Capture readiness](../../../src/plugins/photographrwr/capture.rs) checks `BillboardCapture` and the active path. | Read the frozen row through the same input path as live draws. Acknowledge the intended draw and target only after composition. Keep skeleton-only and layered captures distinct. Preserve the [current CLI restrictions](../../../src/cli/graphics.rs) until qualified. |

**Approved first step.** Keep this experimental. Start 9.6B with a plugin test using one opt-in camera and one opaque actor. Use Standard contours, 4× MSAA and the late pass between opaque and transmission. At a small fixed viewport, swap between two models with different geometry, then draw a frozen pose while the live pose advances. Require exactly one submitted result or an explicit fallback. Keep [9.3 fades](#93-results) and [9.4 mixed transparency](#94ac-results) separate until the opaque route works. Leave presets, public API and production defaults unchanged pending review.

**Verification.** Ran `cargo metadata --offline --locked --no-deps --format-version 1` and traced source at `6197354`. Reused the unchanged [9.5C](#95c-results) release test executable from `cb5ed05` with filters `strategy::tests::`, `render::status::tests::`, `snapshot::`, `render::extract::tests::` and `::strategy::view::`, using `--test-threads=1`. 22 passed, 34 ignored. No new GPU runs or interactive checks. Earlier GPU results apply only to their fixtures.

#### 9.6B — Verify view ownership and fallback

- [x] **B.1 · One opaque actor.** Bind live point and pose buffers, select a different model, freeze its pose and advance live playback. Check warm-up, fallback and recovery on the same camera.
- [x] Compare the bone-colour override on both APIs after explicit byte rounding.
- [x] **B.2 · Failure handling.** Exercise unsupported capabilities, capacity limits and strict rejection before extending the test to application hosts.
  - [x] Check the packed traversal and subgroup requirements before constructing the resident rasteriser. Exercise devices with each feature family disabled.
  - [x] Exercise the viewport boundary, sample count, depth access and same-camera recovery.
  - [x] Reject fallback, warm-up and incomplete or duplicate submissions when requiring compute. Check the B.1 image manifest on both APIs.
- [x] **[B.3 · Host checks](#96b3--host-checks).** Replace the fixed viewport cap, qualify resolution and colour, then verify standalone and application hosts.

##### 9.6B.1 results

**Scope.** Based on `6197354`. The [new test](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/resident.rs) opts one camera into late opaque composition. It keeps the direct phase item available, waits for the plugin’s validated character row and point upload, then binds the existing GPU point page and pose table. Skinning uses the actual pose slot. The trial still keeps CPU geometry and pose metadata for sizing and bounds. Geometry follows allocation revision so a parentless snapshot can survive removal of the live actor.

**Pilot findings.** The first Vulkan assertion compared a warm-up report with a later frame. Check the previous submission at the following extraction. The second run exposed a missing palette override. Standard contours look up the winning point’s colour again, so [filtered shading](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) now selects the same palette as projection. The 20-byte paint record stores the flag in bit 31 of the saved tile offset. Each tile has 256 samples, leaving only 24 bits needed for the offset. Both failed children recovered. With the override fixed, eight of nine captures matched across APIs. Only the palette differed.

**Final results.** Explicit half-up byte rounding in [candidate.wesl](../../../crates/bevy_animated_pointclouds/src/shaders/raster/candidate.wesl) changed only the Vulkan palette image. All nine [raw image hashes](../ref/plan_00025_96b_resident.csv) now match between Vulkan and DX12. Both raw palette captures also matched byte for byte (344,064 bytes each). The camera used a 320 × 180 viewport at (16, 8) on a 384 × 224 sRGB target with 4× MSAA and Standard contours.

| Test | Observed on both backends |
| --- | --- |
| Cowboy | 1,923 points at offset 0, pose slot 0. Warm-up submitted one billboard draw. The replacement consumed the compute commands with zero billboard submissions and matched the 9.1 reference exactly. |
| Panda | 2,914 points at offset 1,923, slot 1. Seeking `running` from 0.20 s to 0.05 s changed the image. Enabling and removing bone colours restored the second pose exactly. |
| Frozen panda | Same point range and independent slot 0. Matched the first panda pose after seeking and again after removing the live panda. |
| Return | Reselecting the cowboy, disabling compute and re-enabling it restored the respective compute and billboard images exactly. |

**Reproduction.** Use the [9.1 release build and supervisor](#91-results) with `RWR_CAMERA_HDR=1` for the wider suite, `RWR_CONTOUR_COMPARE=search`, `RWR_TIER_ORDER=r`, `RWR_SAMPLE_WORK=1`, `RWR_BIN_DETAIL=1` and `RWR_QUALIFY=batched`. Run `verify_bevy_resident` with an optional fresh `RWR_RESIDENT_PALETTE` file per API. Run `verify_bevy_view`, `verify_bevy_scene`, `verify_bevy_fade` and the [9.5C pilot](#95-pyramid-results) separately. All ten final processes passed and recovered under the 4,864 MiB growth, 640 MiB resize and 2,048 MiB reserve guard. The resident runs peaked 221 MiB (Vulkan) and 183 MiB (DX12) above board idle. The occlusion pilot matched all 112 approved records per API. See `target/compute-rasterisation/6197354/resident/` (release `8E00CACD`, cases `rounded`, `final-*`, `pilot-parity`). Formatting and 286 ordinary release tests passed. Feature-enabled plugin test Clippy reported the existing 45 warnings.

**Limits.** The test switches between two allocated characters using render layers and seeks paused playback. It still uses the supervised host, synchronous pipeline setup and a direct billboard fallback. The frozen draw test exercises F12 snapshot data. Export acknowledgement remains unverified. See [B.2](#96b2-results) for failure handling.

##### 9.6B.2 results

**Test boundary.** Based on `983cd0e`. The [resident fixture](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/resident/failures.rs) checks device features before constructing the optional rasteriser. The [view adapter](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view.rs) still clears old routes and reports explicit billboard selection when the rasteriser is absent. The initial pilot checked fallback pixels but left the previous reason in place on disabled devices. The final runs check the route on the control frame too.

**Strict acceptance.** Record the camera's selected route, replacement marker and consumption of its late command buffer, then read the matching submission counts at the next extraction. Require the same generation and the next frame number. Accept compute only for one expected actor, a consumed replacement and zero billboard submissions. The permissive check also accepts one complete billboard draw without a replacement. The strict check returns the fallback reason even when that image is valid. Unit tests cover missing, duplicate, empty and incomplete delivery.

| Case | Result on Vulkan and DX12 |
| --- | --- |
| Disable subgroups or packed 64-bit operations separately | Each device reported the corresponding missing capability. No rasteriser host or per-view state was allocated. |
| 641 × 480 before allocation, 640 × 481 after use | Both returned to billboards. The first request allocated no compute view. |
| 640 × 480 at (16, 8) on a 672 × 512 target | Strict rejected the single warm-up frame. The following frame used compute. |
| Remove depth sampling or disable 4× MSAA | Each fell back to a single direct draw. All six persistent fallback cases matched their explicit billboard control byte for byte. |
| Restore the original viewport, depth usage and 4× MSAA in turn | All four compute captures per API matched across recoveries and backends, with 21,240 coloured pixels and raw BLAKE3 prefix `39a3807b`. |

**Reproduction.** Follow the [B.1 build and supervision setup](#96b1-results). Run `verify_bevy_resident_failures` separately with `RWR_STRATEGY_DISABLE` unset, `waves` and `packed`. Select the full test path from `--list` with `--exact` for each run. With all features restored, repeat `verify_bevy_resident`, `verify_bevy_view`, `verify_bevy_scene` and `verify_bevy_fade`. Both sets of nine B.1 captures matched the [approved manifest](../ref/plan_00025_96b_resident.csv) in order, including geometry and pose slots.

**Checks.** All 14 final processes passed both supervision boundaries and recovered under the 4,864 MiB growth, 640 MiB resize and 2,048 MiB reserve guard. Maximum observed growth above board idle was 227 MiB on Vulkan and 183 MiB on DX12. See `target/compute-rasterisation/983cd0e/failures-final/` (release SHA-256 prefix `ACAF8943`). Formatting and 288 ordinary release tests passed. Feature-enabled plugin test Clippy reported the existing 45 warnings, none in the changed files.

**Limits.** These are test-host acceptance checks on one RTX 5070 Ti with features withheld at device creation. This B.2 result used the original viewport cap. [B.3B](#96b3b--replace-the-pilot-cap) now forces refusal with a smaller test budget. Device loss, allocator exhaustion, asynchronous pipeline readiness and application integration remain outside this result. Production graphics settings and capture behaviour are unchanged.

##### 9.6B.3 — Host checks

First establish which views can safely run compute. Then verify that the application can request it, report what actually rendered and recover when resources change. Keep Standard contours, 4× MSAA and the late opaque pass as the reference. Keep the ordinary public API, CLI and graphics presets unchanged during qualification. Gate the 3D camera API behind the plugin’s opt-in feature.

| Step | Question | Status |
| --- | --- | --- |
| [3A](#96b3a--calculate-resource-requirements) | Will the work fit before we allocate? | Verified |
| [3B](#96b3b--replace-the-pilot-cap) | Can the same camera recover from a refused request? | Verified |
| [3C](#96b3c--qualify-resolution-and-camera-colour) | Do 1080p, 1440p and 4K produce the intended image? | RGBA16F verified · Approved |
| [3D](#96b3d--connect-the-standalone-plugin) | Can a host use the rasteriser without the research harness? | Verified |
| [3E](#96b3e--verify-camera-and-resource-lifetimes) | Do simultaneous views stay independent through replacement and removal? | Verified |
| [3F](#96b3f--verify-the-viewer-and-lab-bench) | Do live characters, overlays and the grid use the intended renderer? | Automated checks passed · Overlap fix approved |

###### 9.6B.3A — Calculate resource requirements

- [x] Start with a CPU-only estimate for the B.1 single actor. Trace [tier sizing](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier.rs), [stream capacity](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/stream.rs) and the live view allocations. Distinguish the physical viewport from its backing target. Count shared point and pose pages once, then itemise per-view winners, bins, depth, output, contour scratch, camera attachments and transient resize overlap.
- [x] Use checked arithmetic and return a specific refusal before GPU allocation. Validate texture dimensions, individual buffer and binding sizes, packed offsets, dispatch dimensions and the aggregate budget for concurrent views. Separate hardware limits from the fixture’s 2 GiB ceiling, 32 MiB upload allowance and validation overhead. A device limit alone cannot predict free VRAM.
- [x] Test exact boundaries, one over each limit, arithmetic overflow, zero extent and a second camera or resize that exceeds the combined allowance. Record estimated steady and peak MiB for the resolution ladder before running it.

**3A preflight · `983cd0e` plus local changes.** Three [admission tests](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/admission.rs) passed before GPU qualification. Rebuild as in [B.1](#96b1-results) and filter on `::admission::tests:: --nocapture --test-threads=1`. Estimates in MiB cover one 1,923-point cowboy. Pairs list sRGB then float. Peak includes overlap with a replacement on a target 64 px wider and 16 px taller.

| View | Both winners | Bins | Depth or output, each | Private total | Camera | Steady | Replacement peak |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 320 × 180 | 3.6 | 0.5 | 0.9 | 6.9 | 2.4 / 3.7 | 73.3 / 74.7 | 83.4 / 86.5 |
| 1920 × 1080 | 126.6 | 0.8 | 31.6 | 192.1 | 87.0 / 134.5 | 343.2 / 390.6 | 626.5 / 723.8 |
| 2560 × 1440 | 225.0 | 1.1 | 56.3 | 340.4 | 154.7 / 239.1 | 559.1 / 643.4 | 1,059.8 / 1,231.6 |
| 3840 × 2160 | 506.3 | 2.0 | 126.6 | 763.9 | 348.0 / 537.9 | 1,175.9 / 1,365.8 | 2,296.3 / 2,680.6 |

Standard writes filtered colours into the second winner page with 20 bytes of actor paint and no separate contour queue. Private bytes include both winner pages, both planes, bins, records, centres, lists and a 1 MiB allowance. Steady includes nominal standalone inputs and a shared 64 MiB validation reserve. Live admission substitutes bound page sizes and counts each buffer ID once. The trial uses a provisional 4 GiB aggregate allowance alongside the existing per-fixture and upload limits. Camera estimates include two resolved colours, multisampled colour and depth, and SDR output. Supervisor headroom also covers Bevy, driver and capture allocations.

###### 9.6B.3B — Replace the pilot cap

- [x] Replace the [adapter’s 640 × 480 check](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view.rs) with the accepted resource checks. Validate before creating or growing view state and before suppressing billboards. Recheck when viewport, target, geometry, membership or device changes.
- [x] Update [B.2](#96b2-results) so 641 × 480 and 640 × 481 can succeed with sufficient resources. Inject smaller budgets to reproduce refusal deterministically before first allocation and after a successful frame. Avoid deliberate GPU exhaustion.
- [x] Require one complete billboard fallback with a useful reason, strict rejection and exact compute recovery on the same camera. Keep missing-feature, MSAA, depth and warm-up coverage. Recheck the [B.1 hashes](../ref/plan_00025_96b_resident.csv).

**3B results.** Both APIs admitted 641 × 480 and 640 × 481. A 64 MiB allowance forced refusal before creating state. Limiting the next request to the cost of the existing view forced a resize refusal. Both returned one direct billboard draw and strict rejection. Restoring the old dimensions recovered the original image and winner buffer ID. All 14 supervised [B.2 cases](#96b2-results) passed and recovered. All 18 [B.1 records](../ref/plan_00025_96b_resident.csv) matched. Maximum sampled growth above idle was 291 MiB on Vulkan and 440 MiB on DX12. See `target/compute-rasterisation/983cd0e/resolution/` (release SHA-256 prefix `61821C29`).

###### 9.6B.3C — Qualify resolution and camera colour

- [x] Use the [GPU supervisor](plan_00036_gpu_benchmark_harness.md#review-log) on Vulkan and DX12. Start small, then qualify 1920 × 1080, 2560 × 1440 and 3840 × 2160 in order. Admit each increase using 3A’s peak and replacement estimates. Stop on guard failure. Record refused cases separately from verified compute renders.
- [x] Hold pose, framing and sample count fixed. Test full targets and offset viewports. Check edge clipping, depth, Standard contours and non-empty output against a matched reference at each size. Save backend-specific hashes and investigate differences before accepting a baseline.
- [x] Complete the [Stage 9 camera comparison](#stage-9--integrate-with-bevy) using [Plan 27’s colour policy](../plan_00027_point_cloud_render_strategies.md#camera-colour-policy). Compare 8-bit sRGB and linear `Rgba16Float` through the transparent panel and final SDR conversion. Record attachment costs separately from compute scratch.

**3C method · `983cd0e` plus local changes.** Use the [B.1 release setup](#96b1-results) and run [`verify_bevy_resolution`](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/resident/resolution.rs) once per API and combination. Set `RWR_VIEW_WIDTH` to 320, 1920, 2560 or 3840. Set `RWR_VIEW_HDR=1` for linear RGBA16F and leave it unset for 8-bit sRGB. Set `RWR_VIEW_OFFSET=1` for origin (16, 8) on a target enlarged by 64 × 16 px and leave it unset for a full target. Keep 4× MSAA, Standard contours and tone mapping off. Use a 4,864 MiB growth guard, 2,048 MiB reserve, 300 s deadline and 640 MiB resize margin, increasing the margin to 768 MiB at 1440p and 1,536 MiB at 4K.

The camera looks from (0, 0, 100) towards the pink cowboy paused at the start of `running`. Compare the clean early and resident late draws byte for byte. Check the opaque green background, then place a half-opacity red pane behind and in front. Read the raw and outlined winners in 128-row strips (15 MiB per staging buffer at 4K). Reconstruct all four images on the CPU, including fractional exterior alpha, depth ordering, linear blending, four-sample resolve and final SDR conversion. Count pixels where any channel differs by more than two byte values. This checks composition against the GPU winners. The early and late draws share rasterisation code.

**3C results.** All 32 final cases admitted compute on the RTX 5070 Ti (driver 617.42), completed strict resident checks with zero billboard submissions and recovered under supervision. Clean early and late output agreed exactly in each case. Every offset check kept colour inside the viewport. The [case manifest](../ref/plan_00025_96b3_camera.csv) records BLAKE3 hashes, maximum absolute channel differences and counts over tolerance. Peaks below are maximum sampled **whole-board growth above idle** across both formats and origins. The 3A table estimates allocations separately.

| View | Vulkan peak | DX12 peak | DX12 sRGB front pixels over tolerance, full / offset |
| --- | ---: | ---: | ---: |
| 320 × 180 | 221 MiB | 183 MiB | 1,163 / 1,147 |
| 1920 × 1080 | 830 MiB | 756 MiB | 7,994 / 7,994 |
| 2560 × 1440 | 1,245 MiB | 1,208 MiB | 11,080 / 11,080 |
| 3840 × 2160 | 2,028 MiB | 2,336 MiB | 16,133 / 16,133 |

- **Geometry and contours.** At each size all eight runs produced the same raw depth and owner bytes and the same outlined depth and colour bytes. At 4K the actor used 70,495 tile references out of 123,072 reserved. This framing fits the test allocation. Arbitrary close-ups still need a reference capacity check.
- **Linear RGBA16F.** All 64 images were within one byte per channel of the CPU calculation. Final hashes matched across APIs and origins through 1080p. At 1440p and 4K they differed downstream of the identical winner pages. The exact conversion step remains unisolated. Compare hashes by API, format and viewport. For a changed hash check the winners and full-image error before accepting it.
- **8-bit sRGB.** Vulkan stayed within one byte throughout. DX12 did too except with glass in front, where the maximum error reached 52 at every size. At 4K pixel (1926, 293) expected green 165 and returned 141. Keep these foreground hashes as diagnostics only. This reproduces [Plan 35’s colour issue](plan_00035_surface_storage.md#sampleable-camera-colour).
- **Verification.** Local logs are under `target/compute-rasterisation/983cd0e/full/` (release SHA-256 prefix `4830BC7A`). The first pilots exposed two reference errors, fractional edge alpha and indexing rows of tiles. Both were corrected before this full sweep. The 96 SDR hashes through 1440p repeated the earlier successful strip runs. Formatting and 291 ordinary release tests passed. Feature-enabled plugin Clippy reported the existing 45 warnings. This is a correctness sweep on one device.

**Approved for 3D.** Qualify one opaque actor with Standard, 4× MSAA and linear RGBA16F through the tested 4K case, subject to admission. At 4K each winner binding requires 253.125 MiB. Retain the explicit fallback on smaller devices. Let the host set the aggregate allowance and the plugin account for shared pages, per-view storage and replacement overlap. Keep 4 GiB provisional for the fixture. Start 3D behind an opt-in Cargo feature and per-camera request, leaving the defaults unchanged.

**Review complete.** No binding or dispatch limit blocked the tested cases. Defer paging and split dispatches until a target device needs them.

###### 9.6B.3D — Connect the standalone plugin

For current builds use [Plan 42’s plugin filters and feature selection](plan_00042_renderer_research_cleanup.md#stage-3a--plugin-regressions) for 3D and 3E. The original commands below describe the feature-gated builds.

- [x] Extract the minimum approved kernels and view state from the test-only adapter. Use the host device, shader registration and pipeline readiness. Keep fixture assets, environment switches, readback and benchmark dependencies outside the runtime path. Verify standalone rendering and asset-only startup without game discovery.
- [x] Decide ownership before queueing direct or cached indirect work. Report requested and completed routes, member counts, fallback reason, camera, frame and device generation. Require proof of composition before accepting a strict sample. Preserve the ordinary build and existing billboard paths.

**3D results · based on `b191840`.** The [standalone plugin](../../../crates/bevy_animated_pointclouds/src/render/raster.rs) uses Bevy’s device, embedded [shared WESL modules](../../../crates/bevy_animated_pointclouds/src/shaders/raster/), pipeline cache and the character’s resident point and pose pages. At this revision the host needed the `compute-rasterisation` feature. See the [current host guide](../../../crates/bevy_voxel_anim/docs/render-architecture.md#experimental-ultra-camera) for `VoxelRasterBudget` and `VoxelRasterCamera`.

- **Admission.** One opaque character, perspective Core3d, sampleable depth, linear RGBA16F, 4× MSAA and Standard contours. Charge actual buffers, estimated camera targets and replacement overlap against the host allowance. Count shared GPU pages once. The shader bins a footprint spanning more than 64 tiles once in an extra list visited by every tile. This bounds list writes without reading counters back to the CPU. Close-up cost remains unmeasured.
- **Ownership.** Select before the billboard queue. Remove the ordinary phase entry and GPU indirect eligibility for that view. On fallback, requeue even a stationary actor. `VoxelRenderStatus::raster(camera)` reports the previous frame and device generation. Strict acceptance requires one expected member, one recorded composite, no billboard members and no issue. This proves command recording. The images independently verify the result.
- **Pilot correction.** The first Vulkan run reported composition but the paused arm changed pixels after budget recovery. Bevy’s compute descriptor defaults to uninitialised workgroup memory. Explicit zero initialisation restored deterministic scan counters and packed sample winners. The test now checks identical images on both sides of the switch.
- **Verification.** 22 supervised processes on one RTX 5070 Ti, Vulkan and DX12 with static DXC. All exited cleanly and recovered. On each API the [plugin fixture](https://github.com/david-wm-sanders/animatrwr/blob/9e86b55ce2653f40ca9294b9837e5b61434ce2e7/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/resident/resolution/plugin.rs) used the bundled arm with `RWR_DIR` unset. It exercised cached compute-indirect → Standard → one-byte budget refusal → Standard, close-up projection and marker removal. With packed atomics or subgroups withheld separately, the vertex-direct fallback matched the unmarked camera and failed strict acceptance.
- **Image parity.** The other 16 runs used the paused cowboy and a 4 GiB fixture allowance. All **64/64** [3C RGBA16F hashes](../ref/plan_00025_96b3_camera.csv) matched for clean, opaque background, rear glass and foreground glass at 320 × 180, 1080p, 1440p and 4K, both full and offset. Highest sampled whole-board increase was 1,765 MiB on Vulkan and 1,724 MiB on DX12, both at 4K offset. These are correctness checks. The harness and readback remain test-only.
- **Reproduction.** Build with `cargo test --release --locked -p bevy_voxel_anim --lib --no-run --features compute-rasterisation,visibility-probe,bevy/statically-linked-dxc,bevy/multi_threaded`. Run the ignored `verify_bevy_plugin`, `verify_bevy_plugin_fallback` (`RWR_STRATEGY_DISABLE=packed` or `waves`) and `verify_bevy_plugin_camera` tests individually through `tools/gpu-benchmark/supervise.py`. Set `RWR_VIEW_HDR=1` and `RWR_VIEW_WIDTH`, adding `RWR_VIEW_OFFSET=1` for padded targets. Local logs are in `target/compute-rasterisation/b191840/plugin3/`, executable SHA-256 prefix `CE4219EF`.
- **Checks.** 292 ordinary release tests passed, including asset-only startup. Formatting, ordinary library and test compilation, and library compilation with just `compute-rasterisation` passed. Feature-enabled Clippy retained the existing 45 warnings. Multi-camera lifetimes and live application integration remain for 3E and 3F.

###### 9.6B.3E — Verify camera and resource lifetimes

**Method · base `cf99f51`.** Use two instances of the bundled arm paused at 0.125 and 0.875 seconds. Keep separate layers and offscreen targets. Compare the same view before and after each change using identical camera settings. Inspect GPU buffer identities and byte counts after completion without retaining any handles. Request new supervisor admission before target changes. Keep allocator readings separate from sampled whole-board memory.

**Vulkan pilot.** Switching only the second view to SDR restored compute-indirect on that camera while the first camera retained its exact output and buffer identity. Recreating the raster resources cleared the report and winners, but the first waiting frame emitted no fallback draw. Keep the CPU record of suppressed phase entries across GPU resource initialisation and require a billboard submission on that frame. The first dual resize also motivated a stricter test with the combined allowance one byte below the replacement peak.

- [x] Exercise two cameras with distinct layers, poses, targets and viewport offsets. Force one to fall back while the other continues. Resize, replace point and pose buffers, remove and recreate cameras, then check that old commands and winners cannot be reused.
- [x] Exercise asynchronous warm-up and device resource recreation. Request capture during warm-up and verify it waits or reports unavailability without accepting a stale frame. Leave exported pixels and file handling to [9.6C](#96c--verify-capture-and-export).
- [x] Repeat growth and teardown. Compare estimated bytes, peak allocations, retained caches and post-removal usage after GPU completion. Report sampled whole-board VRAM separately. Confirm per-view allocations are released and shared resources survive while another camera needs them.

**3E results · based on `cf99f51`.** All ten final supervised cases passed and recovered on one RTX 5070 Ti with Vulkan and DX12. The [lifetime fixture](https://github.com/david-wm-sanders/animatrwr/blob/9e86b55ce2653f40ca9294b9837e5b61434ce2e7/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy/view/tests/resident/resolution/plugin/lifetime.rs) used the ordinary opt-in plugin with no installed content.

- **Independence.** The 320 × 180 and 257 × 173 viewports used offsets (16, 8) and (31, 13). Adding the second arm replaced both GPU input pages. Both views then shared the new pages and kept distinct outputs. Pose and layer switches changed the intended image. Restoring the inputs, switching from SDR fallback back to HDR, shrinking, and recreating cameras reproduced the original bytes. Removing one camera left its neighbour’s output usable.
- **Simultaneous growth.** Charge all outgoing reservations through the final admission, including a camera already replaced in the same frame. Set the budget one byte below the estimate for both small and both 1080p views together. One camera composed Standard and the other drew compute-indirect. The next frame admitted both with exactly the same allowance. The test allows either camera to go first.
- **Warm-up and recovery.** Keep suppressed phase membership in the [billboard queue](../../../crates/bevy_animated_pointclouds/src/render/queue.rs) across GPU resource initialisation. The first waiting frame now submits one vertex-direct fallback on both APIs. The capture test waits for a newer successful composite. Reinitialising the raster state, submission audit and point uploads cleared the prior report, advanced the device generation and produced a new output buffer with identical pixels. This exercises Bevy’s resource initialisers on a healthy device. Actual driver loss, complete device replacement and export file handling remain untested here.

[Memory observations](../../../crates/bevy_voxel_anim/src/render/raster/audit.rs) in MiB after GPU completion. The two-view estimate includes 317.17 MiB of scratch, 286.14 MiB for padded targets and one shared pair of input pages (2,640 bytes).

| Measurement | Vulkan | DX12 |
| --- | ---: | ---: |
| Two 1080p views, estimated payload | 603.31 | 603.31 |
| Peak sampled live wgpu allocations including host | 661.35 | 684.25 |
| Tagged scratch at that sample | 317.17 | 318.75 |
| One surviving view, live allocations after each of three cycles | 58.13 | 75.19 |
| After final removal, live allocations including host | 47.52 | 56.19 |
| After final removal, tagged camera scratch | 0 | 0 |
| Peak whole-board increase above idle during lifetime test | 991 | 952 |

The device kept cached pipelines. Both allocators reserved 1,024 MiB at peak and retained 512 MiB of block capacity after removal. Reserved capacity includes free space. The whole-board reading also includes driver activity and other applications. These checks do not establish a frame-time improvement.

**Reproduction.** Use the 3D release command above and supervise `verify_bevy_plugin_recovery` and `verify_bevy_plugin_lifetimes` separately on each backend with `--peak-mib 4864 --resize-mib 1024 --reserve-mib 2048`. Final logs are under `target/compute-rasterisation/cf99f51/requeue/`, executable SHA-256 prefix `655299B8`. The 3D arm regression passed on both APIs and all 16 offset cowboy hashes matched 3C at 320 × 180 and 1080p. Formatting and 292 release tests passed. Feature-enabled Clippy reported the existing 45 warnings.

###### 9.6B.3F — Verify the viewer and LAB BENCH

- [x] Check a discovered character and the embedded fallback. Switch model, animation and render mode. Verify gizmos, UI, opaque depth and transparent overlays. Provide a short interactive `cargo dev` checklist for the user.
- [x] Expand from one actor to a small mixed group, then full and partial LAB BENCH grids. Use live membership, stable draw order and independent pose slots. Recheck 3A’s budget for each workload. Cover clear backgrounds and [9.5C opaque occlusion](#95c-results). Reject incomplete, mixed or fallback frames in strict runs.
- [x] Record the revision, commands, actual paths, image comparisons, memory and outstanding limits. Keep performance comparisons in [9.6D](#96d--measure-the-integrated-route).

**3F method · based on `7ac8fea`.** Enable `compute-rasterisation` for interactive Medium with direct submission. Keep Auto, Low, High, indirect submission, timed benchmarks and capture cameras unchanged. Use [the offscreen viewer fixture](../../../src/plugins/viewer/tests/offscreen/colour/raster.rs) to exercise the same camera with a 2 GiB allowance. The [camera pass](../../../crates/bevy_animated_pointclouds/src/render/raster/pass.rs) batches visible opaque actors by stable main entity order, with independent poses and one depth competition per view. Refuse the entire batch on unsupported inputs. Extend 3A’s estimate by 8 bytes per point for style ownership and projected colour, 8 bytes per 128-point range and per-actor draw, style and partial skinning jobs.

All ten plugin controls passed on Vulkan and DX12, including 16 matching hashes from 3E. The embedded viewer pilot completed its image checks and recovered, but lacked the supervisor’s synchronised memory readings. Exclude the pilot and use explicit boundaries for the manual update loop. A second pilot caught the old single-character report immediately after a model switch. Wait for four consecutive fresh reports of stable membership before accepting a sample, then require complete submission throughout readback. A pilot using the first three catalogue entries exercised three chicken variants. Use named humanoid models for the final comparison.

**3F results · based on `7ac8fea`.** The final 14 supervised processes passed and recovered on one RTX 5070 Ti. Both Vulkan and DX12 used the interactive viewer systems on an 800 × 600 offscreen target with RGBA16F, 4× MSAA and Standard contours. Every accepted frame composed all expected actors with zero ordinary submissions. The first frame can use billboards during warm-up. The strict fixture excludes that interval.

| Workload | Actors | Points | Peak sampled live wgpu MiB, Vulkan / DX12 |
| --- | ---: | ---: | ---: |
| Embedded demo, HUD, sticks and palette | 1 | 2,009 | 129.51 / 146.69 |
| Discovered cowboy and scene panels | 1 | 1,923 | 129.51 / 149.88 |
| Switch to panda and salute | 1 | 2,914 | 129.84 / 150.06 |
| Three independent running poses | 3 | 6,846 | 145.27 / 165.31 |
| Full grid including wall control | 274 | 577,013 | 310.67 / 331.00 |
| Partial grid | 180 | 368,023 | 250.04 / 270.00 |

- **Images.** Reviewed the HUD, stick overlay, cowboy, opaque green wall, translucent red pane, three-person group and both grid views. Three separate captures of the cowboy, panda and agent reconstructed the disjoint group byte for byte. Changing only the panda’s clock changed the centre and left both outer quarters unchanged. Each backend restored the original images after toggling appearance, removing panels, restoring the pose and restoring full membership.
- **Cross-backend comparison.** 16 of 20 RGBA pairs matched exactly. Of 480,000 pixels, 599 differed on the full grid and its repeat, 219 with the wall and 1,328 on the partial grid. Maximum absolute channel difference was 4/255. Keep separate backend hashes. The cause of these differences remains unverified.
- **Admission.** The largest charge was 415.35 MiB when replacing full and partial grids, including outgoing resources and shared inputs. The table samples live allocations during each capture. Peak whole-board growth above idle in the catalogue processes was 737 MiB on Vulkan and 671 MiB on DX12. Changing membership can replace scratch buffers. Reserve performance conclusions for 9.6D.
- **Reproduction.** Use the 3D plugin build and controls, then `cargo test --release --locked -p animatrwr --lib --no-run --features compute-rasterisation,static-dxc` with the [local ATL setup](#35a-results) if needed. Set `RWR_DIR` to the installation and `RWR_CAMERA_OUTPUT` to a fresh directory per process. Run `tools/gpu-benchmark/supervise.py` with `--peak-mib 4864 --resize-mib 1024 --reserve-mib 2048 --deadline 300`, one backend and case at a time. Use `-- <test-exe> --ignored --nocapture --test-threads=1` followed by `raster_embedded` or `raster_catalogue`. Logs, images and `viewer-hashes.csv` are under `target/compute-rasterisation/7ac8fea/final/`. Executable SHA-256 prefixes are `1798F607` for the plugin and `DE011604` for the viewer.
- **Checks.** 294 plugin and 167 application release library tests passed. Ordinary and opt-in compilation, formatting and diff checks passed. Feature-enabled Clippy still reports unrelated warnings. The viewer run covers opaque actors with transparent scene geometry. Keep intersecting translucent actors and capture on the established paths. See the interactive findings below.

**Viewer checklist for joint review.** From the workspace root run `cargo dev --features compute-rasterisation -- view soldier_cowboy_pink -a running --graphics medium --window-size 1280x720`. Optionally set `RUST_LOG=info,bevy_voxel_anim::render::raster=debug` for admission logs.

1. Check the cowboy, switch model and clip, then toggle sticks and bone colours. Look for stale characters, missing frames or UI drawn behind the model.
2. Press X, move into the grid and return to single view. Check distant contours, overlapping silhouettes and intact HUD controls.
3. Use F8 to trigger a manual fade, then return to opaque viewing. Check the handoff to billboards and back. The command above leaves proximity fading off. At `4c76419`, adding `--near-camera-fade` excludes the entire camera from compute for the session. See the completed rollout in [Plan 39](plan_00039_compute_camera_fade.md).

**Interactive findings · `4c76419`.** The user reported abrupt clipping near the camera and thinner exterior ink against other characters. The original three-actor control separated the characters. The user approved the corrected overlapping silhouettes. Native proximity was verified in [Plan 39](plan_00039_compute_camera_fade.md).

- [x] Reproduce with [`raster_overlap`](../../../src/plugins/viewer/tests/offscreen/colour/raster.rs). Draw the cowboy with green ink, the panda behind it and both together. Compare fully green cowboy pixels over non-background panda pixels. Mixed MSAA edges are excluded. On Vulkan, 2,258 of 4,462 changed with the old shader. Separating the two-pixel crease search from the four-pixel exterior search still left 842 mismatches where rear ink could win in empty space.
- [x] Keep interior creases within one draw. In the [Standard batch shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl), test another actor’s exterior against the body or ink already present and the scene wall. Check coverage at that actor’s width before accepting its depth. **Zero of 4,462 changed on either backend**, with both actors on compute and no billboard draws.
- [x] Repeat the supervised procedure above with `raster_overlap`, `raster_embedded` and `raster_catalogue` on Vulkan and DX12. Local evidence and 46 hashes are under `target/compute-rasterisation/4c76419/` in the `review-*` cases and `viewer-hashes.csv`. Compared with the earlier 40 hashes, 32 matched. Each backend changed 9 pixels on the full grid and its repeat, 8 in the wall control and 404 on the partial grid. The 167 release library tests, formatting, release check and Clippy passed with existing warnings.
- [x] User approved the LAB BENCH outline fix. Measure the extra neighbourhood search in 9.6D before drawing performance conclusions.

**Review before 9.6C.** Confirm which hosts and configurations passed, including the user’s interactive observations. Record any unsupported cases or remaining capture blockers before signing off B.3.

#### 9.6C — Verify capture and export

**Profile qualification.** [Plan 27 · 2.5](../plan_00027_point_cloud_render_strategies.md#25-results--based-on-1504829) reproduced the 46 historical Ultra hashes, exercised resize and zero-budget recovery, and compared offscreen costs. It also added [a single independent proximity surface](plan_00039_compute_camera_fade.md#plan-27-integration). Keep F12 file verification and a timed Ultra CLI decision in 9.6C–D.

**Profile handoff.** After [Plan 27 · 2.6](../plan_00027_point_cloud_render_strategies.md#stage-26--build-ultra-into-every-release), use `--graphics ultra` without a feature flag. Keep Medium direct as the hardware reference. [High](plan_00018_voxel_rendering.md#7c7f--standard-outlines-for-high) supplies hardware winners to the same Standard filter. Ultra selects winners directly from projected tiles and skips High compaction.

- [x] **C.1 · Baseline.** At `c07ffbb`, F12 freezes Classic ink and waits for a billboard command. Photographrwr rejects High and Ultra. Hardware Standard owns one indirect camera. Ultra reports composition independently of billboard submission. On Vulkan the supervised `raster_overlap` control for each profile preserved all 3,382 fully green foreground pixels over the panda at 800 × 600. See `target/capture-96c/baseline-{high,ultra}/`.
- [x] **C.2 · Frozen views.** Preserve the pose, camera and Standard width limits at keypress. Keep F7, proximity, UI and debug geometry out of the photograph. Isolate the secondary camera from live submission and require proof of composition for the right subject.
- [x] **C.3 · Headless.** Qualify explicit High and Ultra on a transparent target. Keep skeleton-only independent. Exercise overlays, sequences and changes of subject. Fail unsupported explicit requests without publishing a fallback frame.
- [x] **C.4 · File comparison.** Compare [Photographrwr](../../skills/photographrwr/SKILL.md) with frozen [F12 captures](../../../src/plugins/viewer/photo.rs). Check overlap separately, confirm the live camera keeps drawing and verify [straight-alpha export](../../../src/plugins/photographrwr/output.rs).
- [x] **Interactive review.** User signed off on 9.6C on 29 December 2026. To repeat, run `cargo dev -- view soldier_cowboy_pink -a running --graphics ultra` and repeat with High. Press F12 mid-stride, change outline settings and capture again. Check transparent edges, the absence of UI and F7 tint, and that live playback continues.

##### Enhanced glow follow-up

Track the visual target, capture policy and per-camera cost in [Plan 46](plan_00046_enhanced_outlines.md). [Plan 33](plan_00033_screen_space_outlines.md#stage-10-results) retains the original research.

##### 9.6C results

High uses private hardware attachments per camera. The first compacted CLI shot differed from direct F12 at 36 opaque pixels. Drawing every point in High photographs eliminated all 36 differences while leaving live compaction unchanged. High supports up to 65,536 points per photographed character. Ultra uses the compute rasteriser within the shared budget. Both require 4× MSAA and linear RGBA16F. The capture checks the intended subject and the camera’s completed presentation through readback.

Use `render shot`, `render sequence` or `render catalogue` with `--graphics high` or `--graphics ultra` and automatic submission. Explicit voxel exports require the requested path. At `b31247b`, omitting graphics flags preserved Classic. Use `--graphics low` to reproduce those Classic references after the default change. F12 follows the viewer profile, including the Classic compatibility path. Skeleton-only exports bypass voxel composition.

**Evidence on `c07ffbb` plus branch changes.** Supervised debug runs on an RTX 5070 Ti used Vulkan and DX12 with SDK DXC. Local evidence is under `target/capture-96c/`. Repeat with `render shot soldier_cowboy_pink -a running -t 0.2 --size 320x240 --target 0,28,0 --distance 100 --graphics ultra -o cowboy.png` and the ignored `f12_standard_reference` test with `RWR_DIR`, `RWR_CAMERA_OUTPUT` and `RWR_VIEW_PROFILE` set. Use a fresh output directory per case.

| Check | Result |
| --- | --- |
| F12, shot and two-model catalogue, High and Ultra on both APIs | All 12 cowboy images had identical decoded RGBA bytes. SHA-256 `787e28e80f277468784e08a9591251cb2f6b2e35926e73ae147bba9728789636`. All 414 partially covered pixels matched. All 70,780 clear pixels had zero RGB. |
| Panda catalogue entry and cowboy skeleton overlay | Each image matched across all four combinations. The separate overlap test preserved all 3,382 foreground ink pixels over a second actor in each case. |
| Moving F12 with green ink | Both profiles on both APIs saved identical frozen files as the live pose and width changed and the live actor despawned. The fixed-pose test also checked uninterrupted live composition. |
| Additional Vulkan checks | High and Ultra matched at 1,024 × 1,024 and on all four frames at 6 FPS. Ultra skeleton-only passed. Five existing F12 and five Photographrwr checks passed individually, including model switching and catalogue recovery. |

`cargo fmt --all --check`, `cargo check --locked -p animatrwr --all-targets` and strict all-target Clippy for `bevy_voxel_anim` passed. Locked library and binary tests passed 254 in animatrwr and 249 in the renderer. The ordinary suites ignored 34 and 115 respectively, with selected GPU checks run separately above. Strict application Clippy remains blocked by existing `map_unwrap_or` findings in `rwr_catalog`. The application-only lint run also reports existing warnings. Other adapters remain unverified. The user subsequently signed off on the viewer review.

##### Photographrwr default after 9.6C

- [x] Prefer High with Standard outlines for omitted graphics options and `--graphics auto` on shots, sequences and catalogues. Report a fallback to Low with Classic ink when a device, image size or subject fails the capability checks. Preserve strict explicit profiles, F12 and viewer defaults. Keep Ultra explicit.
- [x] Hold the route throughout a sequence. Check each new catalogue member before reusing its camera. Fail an incomplete capture instead of silently publishing a different style after rendering starts.

**Checks based on `b31247b`.** Supervised RTX 5070 Ti runs on Vulkan and DX12 used the 320 × 240 cowboy pose above. Default PNGs matched explicit High byte for byte. Both APIs reproduced all four High frames at 6 FPS. A disposable 65,537-point XML fixture crossed the hardware limit by one point. Its four automatic frames matched explicit Low on each API. A mixed catalogue progressed from Standard to Classic and back to Standard, reproducing the original cowboy hash after the oversized model. Evidence is under `target/capture-96c/auto-*`. The CPU tests simulate missing 4× MSAA. Physical low-end hardware remains untested.

After extracting camera reuse into a helper, one Vulkan rerun stopped before capture when supervisor telemetry stalled during a concurrent build. Adapter memory recovered to idle. After compilation finished, fresh supervised catalogues with and without skeleton overlays passed on both APIs. Both cowboy files around the fallback matched their explicit High reference in every case. See `target/capture-96c/verify-auto-*`. Formatting, all-target application checks and strict renderer Clippy passed. The locked unit suites passed 256 application and 249 renderer tests, with 34 and 115 ignored respectively. Existing application lint warnings remain.

#### 9.6D — Measure the integrated route

- [x] **D.1** Enable strict Ultra in timed LAB BENCH and validate its reports in the comparison harness.
- [x] **D.2** Qualify the ordinary build on Vulkan and DX12. Compare full and partial grids, playing and paused.
- [x] **D.3** Repeat the integrated profile controls with a hardware main-only reference, single-character fades and scale checks. Distinguish unsupported workloads from valid timings.
- [x] **D.4** Verify the workspace and record the evidence and outstanding limits for Checkpoint E.

- [x] Add a strict Ultra benchmark request for the [profile comparison](../plan_00027_point_cloud_render_strategies.md#25d--review-promotion) after viewer admission works. Check the raster report for each measured frame. Compare Medium Classic, High Standard and Ultra Standard in one build. Include a hardware main-only control to separate the price of Standard from the cost of finding winners. Record fallback and exclude mixed frames.

- [x] Repeat Stage 8 comparisons with composition included. Report opaque-only cost separately from fades. Run workspace formatting, locked checks, tests and strict Clippy. Verify the ordinary build separately from the opt-in prototype. Leave interactive `cargo dev` review to the user.

**D.1 · First entry.** The first supervised Vulkan Quick run aborted at frame 32. All 274 actors fell back to ComputeDirect on grid entry. The page upload ran in PrepareResources, after raster admission in Queue. Schedule it in QueueMeshes after GPU shader buffer preparation. The same pilot then composed 137,000 actor samples over 250 playing and 250 paused frames, with all 35 transition frames verified separately. The audit requires matching camera, generation and consecutive frame numbers, complete opaque composition and zero ordinary submissions. Initial pipeline warmup is outside the timing windows. Keep the audit enabled for first entry.

**D.2 · Ordinary release.** Based on `89acd83`, Windows, RTX 5070 Ti, driver 617.42, vanilla `running`, 274 models and 577,013 source points. Build with `cargo build --locked --release --bin animatrwr`. SHA-256 starts with `DA605ACE51B4`. Run the following once per backend and grid with fresh output paths. The [supervisor](../../../tools/gpu-benchmark/) drained the GPU after each update. All 32 processes recovered. Local results are under `target/gpu-benchmark/96d-{vk,dx}-{full,partial}`.

```powershell
.\scripts\Compare-LabBench.ps1 -Supervised -Baseline .\target\release\animatrwr.exe `
    -BaselinePath compact-indirect -CandidatePath compute-raster -Pairs 2 -Preset quick `
    -Grid full -Backend vulkan -PeakMiB 4864 -ResizeMiB 1024 -ReserveMiB 2048 `
    -Output target/gpu-benchmark/96d-vk-full
```

800 × 600, 4× MSAA, opaque, headless. Average of the AB and BA run medians / p95s in ms. Noise is the larger absolute High A/A median difference across two pairs. The Quick series checks admission and direction. It is too small to establish a speedup.

| Backend and grid | State | High Standard | Ultra Standard | A/A noise (ms) |
| --- | --- | ---: | ---: | ---: |
| Vulkan full | Playing | 1.998 / 2.438 | 1.906 / 2.333 | 0.186 |
| Vulkan full | Paused | 1.920 / 2.434 | 1.859 / 2.345 | 0.027 |
| DX12 full | Playing | 2.525 / 3.158 | 2.352 / 2.938 | 0.296 |
| DX12 full | Paused | 2.331 / 2.911 | 2.241 / 2.833 | 0.078 |
| Vulkan partial | Playing | 2.136 / 2.634 | 1.966 / 2.485 | 0.161 |
| Vulkan partial | Paused | 2.074 / 2.636 | 1.876 / 2.368 | 0.123 |
| DX12 partial | Playing | 2.694 / 3.250 | 2.421 / 3.010 | 0.071 |
| DX12 partial | Paused | 2.551 / 3.132 | 2.303 / 2.862 | 0.094 |

Full coverage was 137,000 per run. Moving partial membership varied between 90,593 and 90,646 submissions across 500 samples. Partial medians favoured Ultra by 8–10% in these two pairs. Maximum whole-board growth above each process's idle reading (High / Ultra) was 478 / 477 MiB Vulkan full, 441 / 440 MiB DX12 full, 477 / 733 MiB Vulkan partial and 439 / 693 MiB DX12 partial. Changing membership can require simultaneous old and replacement scratch. These are board readings, not isolated resource sizes.

**D.3 · Integrated controls.** [Raw run summaries](../ref/plan_00025_integrated_profiles.csv) retain both medians, p95s, final visible counts and peak allocations. Build `cargo test --release --locked -p animatrwr --lib --no-run --features visibility-probe` (SHA-256 prefix `A13E9AB8A4D1`). Only the hardware main-only switch needs the feature. Use the [offscreen tests](../../../src/plugins/viewer/tests/offscreen/colour/raster.rs) with `RWR_DIR` set, `RUST_LOG=warn`, and DXC available for DX12. For each backend run the following with fresh labels and directories. The two timing series use forward and reverse profile order.

```powershell
$env:RWR_VIEW_PROFILE = 'ultra'
python -B tools/gpu-benchmark/supervise.py --case $label --backend $backend `
    --peak-mib 4864 --resize-mib 1024 --reserve-mib 2048 --deadline 240 `
    --output "target/gpu-benchmark/96d-controls/$label/guard" `
    -- $testExe --ignored --nocapture --test-threads=1 raster_intervals
```

Use `main`, `medium`, `high`, `rings`, `ultra` for `raster_intervals`. These 1,920 × 1,080 views include Bevy composition, the camera target conversion and the GPU completion wait. UI hidden, 4× MSAA, 16 settling updates followed by 120 checked host intervals per state. Values are the means of two playing medians in ms. Paused intervals are in the CSV. The live grid evaluates ECS animation. [8F](#8f-results) replayed grid poses and used empty scene depth, so subtracting those timings would misstate compositor cost.

| Backend and scene | Hardware main | Medium Classic | High Standard | Ultra without foreground search | Ultra Standard |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan near cowboy | 1.341 | 1.240 | 2.465 | 2.612 | 2.615 |
| Vulkan full · 274 | 1.737 | 1.989 | 3.124 | 3.112 | 3.156 |
| Vulkan partial · 211 at last sample | 1.763 | 2.155 | 4.410 | 3.651 | 3.696 |
| DX12 near cowboy | 1.448 | 1.497 | 3.022 | 2.924 | 3.013 |
| DX12 full · 274 | 2.065 | 2.292 | 3.682 | 3.489 | 3.490 |
| DX12 partial · 211 at last sample | 2.086 | 2.451 | 5.080 | 3.926 | 3.959 |

- Hardware main skips the second Medium instance. Classic added 0.23–0.39 ms on the moving grids. High changes both submission and contours, so High minus main includes compaction too. Ultra's partial view was 0.71 ms faster than High on Vulkan and 1.12 ms faster on DX12. Full-grid Ultra peaked at 533 / 548 MiB allocated on the device against High's 400 / 420 MiB. Peak board growth across the HD and fade processes was 1,246 / 1,208 MiB. Board readings cover each whole process, including scene changes.
- The test-only `rings` control removes just the call to `foreground_ink` in the embedded shader. The playing grids differed by at most 0.05 ms on average across the two runs per profile. Signs varied across individual runs. Both APIs changed 211 pixels in the partial capture when that search was removed. Keep the overlap fix.
- For `raster_pair_intervals` use `medium`, `high`, `ultra`. At 800 × 600 keep the paused cowboy and panda fixed, camera 22.5 units away, then enable proximity on the same view. Check a single private draw on High or one partial composite on Ultra throughout the fade samples. The table reports mean median ms for opaque → one partial actor. Proximity remains disabled in the CLI benchmark.

| Backend | Medium | High | Ultra |
| --- | ---: | ---: | ---: |
| Vulkan | 1.396 → 1.488 | 2.387 → 2.531 | 2.078 → 2.360 |
| DX12 | 1.613 → 1.768 | 2.924 → 3.233 | 2.407 → 2.763 |

**Scale limit.** The [layout test](../../../crates/bevy_animated_pointclouds/src/render/raster/layout.rs) checks both 8F actor distributions before allocating. The one-million-point layouts pass dispatch sizing. At 10 million points, 50 × 200,000 and 5,000 × 2,000 need 78,150 and 80,000 ranges against 65,535 per dimension. Even after splitting dispatches, the worst-case reference list alone is 2.56 GB, above the 2 GiB view allowance. No integrated 10-million timing or 60 FPS claim. Revisit dispatch splitting with adaptive tile capacity before another stress run.

**D.4 · Verification and Checkpoint E proposal.** Retain explicit Ultra and the existing Auto policy. Use the compute pass after opaque geometry and before transmissive and transparent geometry. Keep the hardware routes for compatibility. Review memory and frame tails before changing defaults.

- Both backends passed `raster_catalogue` and `raster_overlap` with fresh `RWR_CAMERA_OUTPUT` directories. All 18 corresponding RGBA pairs matched byte for byte. The opaque wall blocked the character, the transparent pane blended, and all 3,382 tested foreground ink pixels survived overlap on each API. The earlier 9.6B differences on other fixtures, subpixel coverage, depth ties and transparent intersections remain open. A second partial actor still requires whole-view fallback. All 38 supervised control and image processes recovered.
- `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked`, `cargo test --workspace --locked` (652 passed, 161 ignored), the opt-in release library suite (215 passed, 32 ignored), and `scripts/benchmark/Test-Report.ps1` passed. Ignored GPU filters above ran separately. Strict `cargo clippy --locked -p bevy_voxel_anim --all-targets --no-deps -- -D warnings` passed with and without `visibility-probe`.
- `cargo clippy --workspace --all-targets --locked -- -D warnings` failed on existing empty-assert diagnostics and unfulfilled lint expectations in `hollowrwr`, `rwr_data` and `bevy_rwr_assets`. The focused application check also reported existing warnings outside the changed lines. Leave interactive `cargo dev` review to the user.



### 9.7 — Scale the integrated renderer

Can Ultra reproduce the [8F stress test](#8f-results) with Bevy composition inside the existing 2 GiB aggregate budget? [9.6D](#96d--measure-the-integrated-route) found two independent limits. Projection exceeds 65,535 workgroups along X. Reserving 64 four-byte references per point requires 2.56 GB for IDs alone at ten million points, exceeding both the measured binding limit and our budget. Keep normal gameplay as the primary performance target.

#### 9.7A — Dispatch across two dimensions

- [x] Use the device limit in [layout sizing](../../../crates/bevy_animated_pointclouds/src/render/raster/layout.rs) and [pipeline dispatch](../../../crates/bevy_animated_pointclouds/src/render/raster/pipelines.rs). Keep one row for small jobs. Split larger jobs across X and Y with one dispatch per kernel. Check skinning jobs, projection ranges and tile count and scatter separately.
- [x] Flatten workgroup coordinates in WESL with `group.y * num_workgroups.x + group.x`. Preserve per-actor rounding in [projection](../../../crates/bevy_animated_pointclouds/src/shaders/raster/compact.wesl) and global point order in [count and scatter](../../../crates/bevy_animated_pointclouds/src/shaders/raster/atlas.wesl). Guard padded groups before indexing, respecting barriers and subgroup operations.
- [x] Test one below, at and above the row limit. Force short rows on a small scene and compare ranks, winners and colours with one row. Check 78,150 and 80,000 projection ranges without allocating the historical worst-case buffers. Keep binding and budget checks active.

##### 9.7A results

Based on `a6e1139`. Choose the fewest rows allowed by the device and balance the width across them. Each stage still dispatches once. The skinning and projection kernels check padded workgroups against their respective buffer lengths. Count and fill use the same dense point index and reject lanes past the region's point count. Screen tiles, scan blocks and other renderer paths keep their existing limits.

| Input | Skinning groups | Projection groups | Count and fill groups |
| --- | ---: | ---: | ---: |
| 35 × 1,923, forced limit 32 | 18 × 2 | 32 × 18 | 31 × 17 |
| 50 × 200,000, limit 65,535 | 4,900 × 1 | 39,075 × 2 | 39,063 × 2 |
| 5,000 × 2,000, limit 65,535 | 5,000 × 1 | 40,000 × 2 | 39,063 × 2 |

The last two rows are host-only layout checks. Both pass dispatch sizing and still reject the 2.56 GB ID list at a 2 GiB binding limit. Simulating a wider binding still fails the aggregate 2 GiB budget. Actual ten-million-point rendering remains pending [9.7B–D](#97b--measure-demand-and-reuse-tile-lists).

**GPU parity.** The [split dispatch regression](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/dispatch.rs) renders 35 paused pink cowboys at 256 × 256 with 4× MSAA. It first uses the device limit, then caps it at 32 to force padding in all three layouts. All 67,305 source ranks retained their owners. BLAKE3 prefixes for the source table (`45a6cacadd71`), raw winners (`b512f6814cb4`), outlined samples (`86c899374c4a`) and final image (`03971d32eb9b`) matched within and across Vulkan and DX12 in debug and release on the RTX 5070 Ti.

**Reproduction.** Build with `cargo test --locked -p bevy_voxel_anim --release --lib --no-run`. Use the [9.6D supervisor](#96d--measure-the-integrated-route), installed vanilla `RWR_DIR`, `RWR_VIEW_HDR=1` and `RWR_VIEW_WIDTH=320`. Run each ignored test in a separate process with `--exact` and prefix `render::raster::tests::plugin::`. Both backends passed `dispatch::verify_split_dispatch`, `verify_bevy_plugin` (budget fallback and recovery) and `composition::verify_scene_composition` (depth and fade). All six release processes recovered. Local logs are under `target/gpu-benchmark/97a/`. The first debug fixture tried to position actors before spawning completed. Set the pending transform instead. The initial Vulkan fallback run lacked the required width and was repeated with the settings above.

**Checks.** `cargo test --locked -p bevy_voxel_anim` passed 270 tests including doctests, with 116 ignored by default. Formatting, locked workspace all-target checking and strict renderer Clippy with and without `visibility-probe` passed. No frame-time claim from these correctness checks.

#### 9.7B — Measure demand and reuse tile lists

- [x] Instrument the prefix totals separately from timings. Include the shared bin for footprints spanning more than 64 tiles. Record typical, p95 and peak references per point for still and moving full and partial grids, zoom sweeps and a private fade. The vanilla grid reserves 140.9 MiB for IDs. Verify the earlier estimate of roughly 702,000 references for 577,013 points on the integrated path.
- [x] Compare fixed capacity with a reusable per-pass allocation. Choose initial capacity, growth headroom and delayed shrink from observed demand. Account for shared inputs, concurrent views, private passes and overlapping old and replacement buffers. Check each binding independently.

**Review after B** — Compare occupancy and projected savings. Keep smaller allocations experimental until C proves complete recovery.

##### 9.7B results

Based on `1f789ef`. The [test-only probe](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/demand.rs) reads the last scan block's base, the shared header's local offset and count, and the status word after composition. Their first three values sum to the total IDs, including one for each footprint over 64 tiles. Keep these synchronous reads outside timings. Production still reserves 64 IDs per point.

The 274-model vanilla grid at 0.35 s submitted 577,013 points. The 1080p full and partial grids used 702,875 and 701,672 IDs, respectively, against the earlier standalone counts of 702,868 and 701,671. The historical estimate holds. The small differences remain unattributed. Four repeats of each fixed pose gave identical totals. The partial view submitted 436,478 points at rest and 433,533–438,495 across motion.

| Case | 1080p median / p95 / max IDs per point | 1440p median / p95 / max | Peak IDs at 1080p / 1440p | Peak shared IDs at 1080p / 1440p |
| --- | --- | --- | --- | --- |
| Full still | 1.218 / 1.218 / 1.218 | 1.300 / 1.300 / 1.300 | 702,875 / 749,875 | 0 / 0 |
| Full moving | 1.220 / 1.222 / 1.223 | 1.298 / 1.302 / 1.302 | 705,591 / 751,266 | 0 / 0 |
| Partial still | 1.608 / 1.608 / 1.608 | 1.883 / 1.883 / 1.883 | 701,672 / 821,760 | 0 / 0 |
| Partial moving | 1.607 / 1.615 / 1.617 | 1.883 / 1.895 / 1.899 | 704,579 / 824,551 | 0 / 0 |
| Cowboy zoom | 7.801 / 35.725 / 39.393 | 7.698 / 40.767 / 42.617 | 75,753 / 81,952 | 1,033 / 1,520 |
| Cowboy private fade | 2.931 / 8.531 / 9.218 | 1.055 / 3.309 / 4.561 | 17,727 / 8,771 | 1,021 / 1,169 |

Each ratio divides that frame's ID total by its submitted point count, including clipped points. Use nearest-rank p95. Sample 44 evenly spaced `running` phases per moving grid, then 64 phases each for the 320→16 unit logarithmic zoom and 29→16 unit linear fade measured from the skeleton capsule. The 1,923-point cowboy uses the 15–30 fade range only in the private sweep. Shared entries can reduce storage at close range while increasing shading work. These counts give no timing result.

**Reuse.** The [448 paired measurements](../ref/plan_00025_tile_demand.csv) matched exactly between Vulkan and DX12. On each API and resolution the grid test held one 1,731,039-ID buffer across both views in succession. It replayed each frozen pose, including ten changes of submitted point count during partial motion. All 384 replays matched the fixed total and shared count with zero status. Outlined sample BLAKE3 hashes matched on frames 0, 25 and 47 in both grids, 24 comparisons in all. The CSV records each matched pair once. A blank hash means counts only.

The full grid's fixed list uses 140.87 MiB. The trial uses 6.60 MiB, **95.3% less ID capacity**. The largest grid demand used 47.6% of that pool. The test keeps both buffers charged and restores the original after each replay. This verifies the smaller binding and its reuse, without claiming measured VRAM or frame-time savings.

**Review decision.** The replay and estimates below used 3×. Carry [4× and a 1 MiB floor](#97c--recover-overflow-in-the-same-frame) into C to allow more room for mixed distances and camera changes. The 42.617 peak is a whole-pass average for one close character. Measure the mixed case explicitly in D.

**Admission estimates in MiB.** Apply [layout sizing](../../../crates/bevy_animated_pointclouds/src/render/raster/layout.rs) with 5,227,200 shared input bytes charged once. Conservatively round jobs and ranges up by at most one per additional actor. Include each pass's scratch and camera charge even for the private cowboy. Check each buffer against both device limits. These are logical projections with no device allocation at 4K.

| Size | Full fixed | Full trial | Two trial views or full pass replacement | Trial plus private fade | Trial while replacing only IDs at 1.5× capacity |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1080p | 465.4 | 331.2 | 657.3 | 624.8 | 341.1 |
| 1440p | 693.4 | 559.1 | 1,113.2 | 1,080.6 | 569.0 |
| 2160p | 1,344.6 | 1,210.3 | 2,415.6 | 2,383.0 | 1,220.2 |

At 4K two whole passes exceed 2 GiB even with smaller lists. Keep the admission fallback. Prefer replacing the ID binding independently, accounting for both buffers until safe release. At ten million points the 3× trial would reserve 120 MB for IDs. Neither that workload nor sudden overflow has been qualified here.

**Reproduction.** Use the 9.7A release test build and [supervisor](../../../tools/gpu-benchmark/supervise.py) with `--peak-mib 4864 --resize-mib 1536 --reserve-mib 2048 --deadline 240`. Set `RWR_DIR`, `RWR_VIEW_HDR=1`, `RWR_VIEW_WIDTH` to 320 for pilots then 1920 and 2560, and `WGPU_DX12_COMPILER=dxc` with the x64 Windows SDK DXC on PATH. Run one process per API, size and test with `--ignored --nocapture --test-threads=1 --exact render::raster::tests::plugin::demand::grid` or the sibling `zoom` test. Under `target/gpu-benchmark/97b/`, the eight measurement and four grid replay processes passed both supervisor boundaries and recovered. Peak adapter growth was 1,511 MiB. Two earlier 320 px pilots correctly failed the private-pass assertion. Align the camera to the bind capsule and use ComputeDirect for fallback so the host installs fade extraction. Both pilots recovered.

`cargo fmt --all --check`, locked workspace all-target checks and strict renderer Clippy with and without `visibility-probe` passed. `cargo test --locked -p bevy_voxel_anim` passed 270 tests including doctests, with 118 ignored by default. No interactive review or production change.

#### 9.7C — Recover overflow in the same frame

**C.1 · Size and reuse each pass independently**

- [x] Start with `min(64 × points, max(262144, 4 × points))` four-byte IDs per nonempty pass. The 1 MiB minimum stops at the worst case, so passes up to 4,096 points have guaranteed space. Four is a pool average. Each projected voxel still enters up to 64 local lists or one shared list. Skip empty passes.
- [x] Reuse capacity across visible roster changes. Keep opaque, private fade and simultaneous camera allocations independent. Check each binding and charge shared pages once, including both outgoing and incoming buffers against the 2 GiB budget. Prefer replacing only the ID buffer.
- [x] Use asynchronous completed samples from the same pass and device generation. Above 80% utilisation, target `ceil(1.5 × demand)` for 50% headroom. Cap growth at the current worst case. After 120 consecutive samples below one third, shrink to the larger of the current initial allowance and 1.5× the window peak, bounded by that worst case. Reset the window on a higher sample or resize. Skip changes that would not grow or shrink in the intended direction.
- [x] Test empty input, 4,095–4,097 points, the 1 MiB crossover at 65,536 points, checked arithmetic, stale feedback, threshold oscillation and denied replacements. Treat 80%, one third and 120 samples as tuning values to verify.

**C.2 · Guarantee complete output on a capacity miss**

- [x] Use the current frame's GPU prefix total to guard scatter and shading. Distinguish arithmetic overflow from insufficient capacity. Previous totals may guide future allocations. Avoid synchronous CPU readback.
- [x] Compare bounded rebins that preserve winners across batches with a complete same-frame fallback. Verify how the fallback can run after ordinary draws have been suppressed. Reject unsupported views before admission if recovery cannot be guaranteed. Never truncate IDs or present partial lists.
- [x] Force exact fit, one reference over, repeated overflow, sudden zoom, grid switches and a fading foreground actor. Compare per-sample winners, depth and colour with fixed capacity on Vulkan and DX12. Report recovery frequency, cost and subsequent capacity. Exclude fallback and mixed frames from strict Ultra timings.

**Review after C** — Require correct output and bounded memory before enabling adaptive allocation for qualification.

##### 9.7C results

**Allocation.** Only the supervised tests in [`raster/tests/plugin`](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/) select adaptive lists. Each pass has its own pool and 16-byte asynchronous sample in [`raster`](../../../crates/bevy_voxel_anim/src/render/raster/)`/capacity.rs`. The last scan block and shared header give the complete demand even on overflow. A late callback can only update its original pool. A denied resize can keep the previous allocation if it still fits one shared ID per point. Otherwise admission fails before Ultra takes ownership. The 2 GiB check includes overlapping allocations and counts shared input pages once.

**Same-frame recovery.** The GPU already knows the prefix total when scatter starts. If it exceeds capacity, [scatter](../../../crates/bevy_animated_pointclouds/src/shaders/raster/atlas.wesl) clears the existing winner buffer and competes directly for the four samples of each covered pixel using packed reverse depth and original rank. Squares covering more than 64 tiles still use one shared ID each. [Shading](../../../crates/bevy_animated_pointclouds/src/shaders/raster/distribute.wesl) merges those winners before scene depth and contours. This works after the billboard queue has been suppressed and requires no extra full-screen buffer. The clear dispatch checks status even on normal frames. Measure its overhead in D. Arithmetic overflow is a separate error prevented by the 64 × point limit.

**Alternative considered.** With 262,144 IDs, a guaranteed batch fits 4,096 points at 64 references each. The 17,307-point zoom would take five rounds of counting, scanning, scattering and shading. Each round would need to keep the global winner ranks and the union of occupied tiles for contours. At ten million points with a 4× pool that becomes 16 rounds. This is a work bound. We implemented and timed only direct recovery, which reuses the original counts and projection.

**Results on Vulkan and DX12.** At 320 × 180 and 1,920 × 1,080 the per-pass BLAKE3 comparisons matched each backend’s fixed-capacity control byte for byte, including all four samples of winner identity, depth and outlined colour. Checked the first frame after each cut, three consecutive forced misses, another after nine more short frames, a private fade and a second camera removed and restored with outstanding feedback.

| 1080p case | Demand in IDs | Adaptive capacity | Result per API |
| --- | ---: | ---: | --- |
| Full → partial → full grid, 274 → 211 → 274 actors | 702,875 → 701,672 → 702,875 | 2,308,052 throughout | Same pool, zero misses in three checked frames |
| Nine overlapping cowboys, distance 250 → 48 | 68,921 → 546,988 | 262,144 → 820,482 after feedback | One miss in three checked frames including the repeat. Retained the output buffer on growth. |
| Exact fit versus one ID short, same zoom | 546,988 including 1,144 shared | 546,988 or 546,987 | Exact fit stayed on lists. Every checked short frame recovered. |
| Eight opaque actors and one private fade | 190,202 and 37,196 | Forced 37,195 each | Both recovered together. Next frame used 285,303 and 123,072 independently. |

The full grid reserved **8.8 MiB** for IDs against **140.9 MiB** fixed. This saving applies to the ID buffer alone. The smaller pilot needed no automatic recovery. The zoom repeat grew immediately because verification drained the previous frame. Live callbacks can take longer.

| 1080p zoom, nine-frame median | Exact fit | One short | Extra time |
| --- | ---: | ---: | ---: |
| Vulkan | 4.10 ms | 6.73 ms | 2.63 ms |
| DX12 | 5.79 ms | 6.65 ms | 0.86 ms |

These are short, serial CPU + GPU wall measurements with a device wait and hashing outside the sample. Keep them separate from strict Ultra timing. Carry direct recovery into D for review of ordinary overhead and exposure to long runs of misses.

**Reproduce from the 9.7C working tree on `ed90b45`.** Build with `cargo test --locked -p bevy_voxel_anim --release --lib --no-run`. Use the [9.7B supervisor settings](#97b-results) at widths 320 then 1920 with exact filters `render::raster::tests::plugin::recovery::grid` and `render::raster::tests::plugin::recovery::recovery`. All eight final processes under `target/gpu-benchmark/97c/*-final` passed both boundaries and recovered. Maximum sampled board growth was 1,247 MiB. An earlier debug pilot rejected a forced limit below one ID per opaque point and recovered. The fixture now enforces that minimum separately for each pass.

`cargo fmt --all --check`, `cargo check --locked --workspace --all-targets` and strict all-target Clippy for `bevy_voxel_anim` with and without `visibility-probe` passed. `cargo test --locked -p bevy_voxel_anim` passed 273 tests including doctests, with 120 ignored by default. No interactive run or ten-million-point qualification in C.

#### 9.7D — Retest ten million points

- [x] Qualify normal gameplay first. Keep the 64-tile cutoff fixed. Compare worst-case capacity with C at 1080p and 1440p against the [9.7B traces and sample hashes](#97b-results). Include full and partial motion, solo zoom, private fade, abrupt camera cuts and one close actor among 20 and 100 characters. Measure actual submitted points, peak demand, resizes and same-frame recoveries.
- [x] Recalculate admission with the approved 4× pool. The 577,013-point grid starts at 8.80 MiB for IDs and ten million points at 160 MB. Include an overlapping replacement, concurrent capture and a private pass. Check 4K admission before allocation and record any whole-view fallback separately.
- [x] Preflight both 8F distributions, 50 × 200,000 and 5,000 × 2,000. Check model and page limits, dispatch dimensions, binding sizes and peak reservations before allocation. Ramp from one million to ten million visible input points. Record any blocked tier and the last verified size.
- [x] Follow the [LAB BENCH skill](../../skills/benchmark-lab-bench/SKILL.md) on Vulkan and DX12 at 1,920 × 1,080, 4× MSAA, Standard outlines. Verify hashes and complete composition before timing. Report median, p95, frames over 16.67 ms, peak allocations, board growth and recovery. Keep standalone 8F timings separate.
- [x] Repeat the matched 9.6D cowboy, grid and fade controls against `7952a67`. Separate reserved ID bytes from measured memory growth. Record the stable 64-tile control for E.

**Review after D** — Check ordinary frame times, peak memory and recovery behaviour before changing how oversized footprints are binned. Treat ten million points as a stress target.

##### 9.7D results

Working tree on `8123583`, RTX 5070 Ti, 4× MSAA, Standard outlines. **Both layouts composed ten million submitted points on both APIs.** Keep the 4× trial and 64-tile cutoff as E’s control. The 5,000-actor case missed 60 Hz even with no oversized entries. Investigate per-actor work separately before attributing that gap to binning. Ordinary Ultra and strict LAB BENCH still use fixed capacity.

**Gameplay first.** In the [adaptive replays](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/demand.rs), all 896 actor, point and ID counts matched the [B traces](../ref/plan_00025_tile_demand.csv) across 1080p and 1440p on both APIs. All 24 recorded outlined hashes matched. Full and partial grid motion, solo zoom and private fade stayed within capacity. [Abrupt cuts](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/recovery.rs) reused the full-grid pool through partial and back. One close cowboy moved through distances 100, 48, 35, 26, 16 and 100 among distant actors. All 48 crowd comparisons matched fixed raw and outlined samples. No pool resize during either crowd sweep or recovery in these checks.

| Submitted workload | Peak IDs at 1080p / 1440p | Initial adaptive IDs |
| --- | ---: | ---: |
| 274 models, 577,013 points | 705,591 / 751,266 | 2,308,052 |
| 20 cowboys, 38,460 points | 127,172 / 121,291 | 262,144 |
| 100 cowboys, 192,300 points | 373,330 / 400,145 | 769,200 |

**Admission.** Conservative grid reservations in MiB below include shared pages once. Replacement grows the ID pool by 50% while the old pool is live. Capture assumes another grid at the same resolution. The private pass has one cowboy. At 4K the three combinations above 2 GiB fail admission in the CPU test. No 4K GPU allocation or observed fallback is claimed here.

| Size | Grid | During replacement | With private pass | With capture | With both |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1080p | 333 | 347 | 627 | 662 | 955 |
| 1440p | 561 | 574 | 1,083 | 1,118 | 1,639 |
| 2160p | 1,212 | 1,226 | 2,385 | 2,420 | 3,593 |

**Integrated scale.** The [qualification fixture](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/qualification.rs) checks poses, dispatch, buffers, bindings and the view budget against device limits before spawning. It shares one synthetic model per workload, advances independent running phases through serial ECS playback and applies the 8F motion adjustment. The timed interval includes that setup per frame, Bevy composition and a GPU wait. The standalone 8F numbers use a different host. At 1080p, one, five and ten million points all passed. The [per-run CSV](../ref/plan_00025_97d_scale.csv) includes four BLAKE3 hashes over raw and outlined samples, identical at the device dispatch limit and a forced 2,048-group limit and across APIs.

| Ten million points | Median range (ms) | Worst p95 (ms) | Over 16.67 ms / 72 | Peak allocated (MiB) | Peak board growth (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan, 50 × 200,000 | 5.65–5.66 | 6.38 | 0 | 1,115 | 1,766 |
| DX12, 50 × 200,000 | 6.08–6.19 | 7.04 | 0 | 1,121 | 1,780 |
| Vulkan, 5,000 × 2,000 | 19.03–19.17 | 23.35 | 72 | 1,117 | 1,757 |
| DX12, 5,000 × 2,000 | 19.64–19.82 | 23.39 | 71 | 1,124 | 1,727 |

The 40 million ID pool costs **160 MB** against the fixed 2.56 GB. Peak demand was 13,576,212 and 13,652,136 IDs respectively. Logical view estimates were 906 and 914 MiB, reaching 1,657 and 1,666 MiB with overlapping dispatch layouts and a reused ID pool. Peak allocations come from wgpu during timing. Board growth covers the whole supervised process including verification. Every scale phase used zero shared IDs. No measured frame required direct recovery or lost composition.

**Viewer controls.** Matched the [9.6D setup](#96d--measure-the-integrated-route) against the original `7952a67` release test binary. All 15 catalogue and six fade frames per backend matched byte for byte. The [viewer CSV](../ref/plan_00025_97d_viewer.csv) records two runs per side including paused controls. Values below are the mean of the two medians in ms. The pair uses 800 × 600, the playing cases 1080p.

| Scene | Vulkan fixed → adaptive | DX12 fixed → adaptive |
| --- | ---: | ---: |
| Running cowboy | 2.673 → 2.753 | 3.146 → 3.275 |
| Full grid | 3.398 → 3.494 | 3.717 → 3.824 |
| Partial grid | 4.160 → 4.284 | 4.324 → 4.226 |
| Paused opaque pair | 2.178 → 2.211 | 2.658 → 2.695 |
| Paused private fade | 2.516 → 2.456 | 3.068 → 3.118 |

Full-grid peak allocations fell by about **132 MiB** on both backends, consistent with 140.87 → 8.80 MiB reserved for IDs. The moving full grid cost roughly 0.1 ms more on each API. These short runs compare complete builds and cannot isolate feedback cost. None of the 3,840 adaptive intervals exceeded 16.67 ms or required recovery. The original executable did not emit over-budget counts. Board growth in the CSV is per process and repeats across its scenes.

**Implication for E.** On a capacity miss, [recovery](../../../crates/bevy_animated_pointclouds/src/shaders/raster/atlas.wesl) bypasses the local lists for footprints touching up to 64 tiles. Larger footprints still take one shared ID each. [Shading](../../../crates/bevy_animated_pointclouds/src/shaders/raster/distribute.wesl) merges the two sets of winners. Regional bins could reduce shared traversal during recovery if their storage is guaranteed to fit. Keep the one-ID shared route as a fallback when regional references would exceed capacity. Retest forced misses separately and measure their frequency as well as their cost.

**Reproduce.** Use the [9.6D supervisor](#96d--measure-the-integrated-route) with 4,864 MiB peak, 1,536 MiB resize, 2,048 MiB reserve and a 300 s deadline. Set `RWR_VIEW_HDR=1`, `RWR_VIEW_PROFILE=ultra`, installed vanilla `RWR_DIR` and DXC for DX12. Use a fresh directory under `target/gpu-benchmark/97d/` per process. Run exact ignored names with one test thread.

- Build `cargo test --locked -p bevy_voxel_anim --lib --no-run`. Use prefix `render::raster::tests::plugin::` and run `demand::adaptive_grid`, `demand::adaptive_zoom`, `recovery::grid` and `recovery::crowd` with `RWR_VIEW_WIDTH` 1920 and 2560. Run `qualification::preflight` separately without a GPU.
- After 320 px pilots, build with `--release` (SHA-256 prefix `ACF8F9B83B9A`). Run `qualification::scale_dense` and `qualification::scale_many` at 1920 with `RWR_SCALE` 1, 5 and 10. Repeat 10 in reverse backend and workload order. Each run verifies four phases twice, warms 12 frames and times 36.
- Build `cargo test --release --locked -p animatrwr --lib --no-run --features visibility-probe` (`03F015DF7064`). Set `RWR_ADAPTIVE_TILES=1` only for the candidate. Use prefix `plugins::viewer::tests::offscreen::colour::raster::`, compare `raster_catalogue` and `raster_fade` with `RWR_CAMERA_OUTPUT` set, then run `raster_intervals` and `raster_pair_intervals` in fixed, adaptive, adaptive, fixed order. Exclude setup failures from evidence. The corrected host installs the trial during render startup. Use exact filters because `raster_fade_visibility` requires High.

**Checks.** `cargo fmt --all --check`, `cargo check --locked --workspace --all-targets` and strict all-target renderer Clippy with and without `visibility-probe` passed. The default renderer suite passed 274 tests including doctests, with 125 ignored. The viewer library passed 215 with 30 ignored. Supervised GPU tests above ran separately. Additional strict viewer Clippy remains blocked by two existing catalogue findings and 18 application findings outside the changed files. No interactive `cargo dev` run.

#### 9.7E — Bin oversized voxels by region

At 1440p, frame 45 of the [9.7B zoom sweep](#97b-results) stored only 5,162 IDs, including 1,520 shared entries. The [current shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/distribute.wesl) visits those entries from all 57,600 tiles. That implies 87,552,000 candidate visits before local clipping. Measure the time separately. [4D.2](#4d2-results) favoured flat lists for grids and two levels for large close-ups.

- [x] **E.1 · Establish the cost.** Use D's 64-tile control. Compare experimental cutoffs 16, 32, 64 and 128 on identical poses. Isolate routing from allocation changes with sufficient capacity and checked prefix bounds for each variant. Keep 64 as the shipping cutoff.
- [x] **E.2 · Route selectively.** Keep ordinary footprints in 8 × 8 px tile lists. For footprints over 64 tiles, test one ID per touched 64 × 64 px region. Reserve the global list for exceptionally broad footprints. Choose that crossover from measured region counts and traversal cost. Route each candidate through exactly one tier. Preserve the per-point reservation bound or revise admission and recovery before testing.
- [x] Have each tile read its own list, its enclosing region's list and the global list directly. Avoid expanding regional IDs back into fine lists. Check clipped edge regions, exact boundaries, empty local lists with regional hits, identical count and scatter decisions, ties, MSAA coverage and overflow across all three tiers.
- [x] **E.3 · Compare.** Repeat D's mixed-distance scenes, extreme zoom, fading and distant controls on Vulkan and DX12. Compare winners, depth and outlined hashes first. Separately collect per-tier IDs, candidate visits, rejected bounds, atomic operations, prefix and header storage, binning and shading times, median and p95 frame times. Include the overhead when no regional entries exist.

**Review after E** — Retain selective regions only if close-ups improve without compromising common grid workloads, memory bounds or same-frame correctness. Keep the flat 64-tile route as the reference pending review.

##### 9.7E results

**Routing.** The [supervised experiment](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/routing.rs) on `e03dabc` leaves the ordinary renderer on flat 64. [Count and scatter](../../../crates/bevy_animated_pointclouds/src/shaders/raster/atlas.wesl) share a half-open footprint test. Up to 64 touched 8 × 8 px tiles use fine IDs. Larger footprints enter one list per touched 64 × 64 px region up to the experimental limit, then one global list instead. Each tile reads its own, its region’s and the global list. [Contours](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) include the neighbouring regions when rejecting empty blocks.

The existing checked scan covers the extra headers. The per-point bound stays 64 for the regional designs. Only the flat 128 comparison tightens the point limit for u32 prefix safety. Headers, cursors and block prefixes together cost 6,128 extra bytes at 1080p and 11,052 at 1440p. The ID pool was held at 16 MiB across routes outside forced misses. ID demand still matters. At 1440p zoom the total grew from 5,162 to 10,692 even as visits fell by 99.5%. Both fit the cowboy’s initial adaptive reservation of 123,072 IDs.

**Overflow.** The GPU still resolves fine footprints directly on a miss. It subtracts the fine prefix to fit the remaining lists at the front of the same pool. If those lists alone exceed capacity, every oversized point instead gets one global ID. [Shading](../../../crates/bevy_animated_pointclouds/src/shaders/raster/distribute.wesl) reads the actual scatter count in that case. No additional winner surface or CPU decision. Measure miss frequency separately from the cost of deliberately short allocations.

**Parity and memory.** All seven routes matched the control’s combined BLAKE3 of raw winners, depth and outlined samples in [36 frozen runs](../ref/plan_00025_97e_checks.csv). The two APIs also matched each other. All 120 forced misses returned status 2 and matched the same frame. Two additional boundary runs exercised clipped final regions, an exact 64 px edge and its 1/256 px extension, sample positions, ties, and both overflow branches down to a pool of one ID per point. The largest board increase during the sweep was 1,010 MiB. Applying [D’s initial capacity](../../../crates/bevy_animated_pointclouds/src/render/raster/capacity.rs) to the captured demand predicts the same misses for both designs, only the nine-character overlap at each resolution. Frozen frames cannot establish moving miss frequency.

**Work.** The [per-tier counts](../ref/plan_00025_97e_routes.csv) reconstruct visits, bounds rejections and atomic operations from the GPU’s projected rectangles and four sample locations. The test checks every header, block-local offset and scatter cursor against that reconstruction. These describe shader operations. Hardware counters may differ. At 1440p zoom the regional route replaced 1,520 global IDs with 7,050 regional IDs, alongside 3,642 fine IDs. Rejections fell from 87,393,148 to 290,300. Count and scatter increments rose from 10,324 to 21,384 while covered sample updates stayed at 33,850,733.

| 1440p zoom, frame 45 | Tile visits to candidates | Vulkan shade (ms) | DX12 shade (ms) |
| --- | ---: | ---: | ---: |
| Flat 16 | 91,872,092 | 1.005 | 1.085 |
| Flat 32 | 90,778,162 | 1.006 | 1.093 |
| Flat 64 | 87,555,642 | 0.999 | 1.097 |
| Flat 128 | 11,534,971 | 0.744 | 0.777 |
| Regional 4 | 23,096,442 | 0.834 | 0.877 |
| Regional 16 | 452,794 | 0.678 | 0.721 |
| Regional 64 | 452,794 | 0.674 | 0.720 |

[GPU timings](../ref/plan_00025_97e_times.csv) average two medians in opposite order. At 1440p the count through scatter interval for zoom rose by 0.002 ms on each API. With the pool one ID short the same interval includes direct recovery and rose from 0.616 to 0.661 ms on Vulkan and 0.763 to 0.766 ms on DX12. The corresponding shade times fell from 0.988 to 0.670 and 1.150 to 0.690 ms. Recovery still pays for direct sample writes.

The 64-region cap was strongest on the 1440p overlap, cutting visits from 378.71 million to 2.34 million and shading from 4.316 to 2.019 ms on Vulkan and 4.457 to 2.124 ms on DX12. Two exceptions matter. On the deliberately narrow 0.19 rad camera, regional 16 beat 64 on both APIs despite more visits. At 1080p zoom, regional 64 reduced visits from 11.60 million to 160,018 but shading rose from 0.459 to 0.505 ms and 0.517 to 0.533 ms. Removing the global list also lets contours skip empty blocks. We did not time that contribution separately.

**Warmed frames.** The first sweep block sometimes ran slowly, including on distant grids. [Repeat measurements](../ref/plan_00025_97e_pairs.csv) use three flat/flat pairs followed by flat/regional, regional/flat, regional/flat and flat/regional. Each cell gives the median change in drained frame time across the four pairs, followed by the largest absolute difference in the three control pairs. Negative means regional 64 was faster. The control differences give a rough indication of noise.

| Frozen view | Vulkan change / control (ms) | DX12 change / control (ms) |
| --- | ---: | ---: |
| 1080p zoom | −0.241 / 0.083 | −0.277 / 0.075 |
| 1080p zoom, forced miss | −0.375 / 0.056 | −0.279 / 0.063 |
| 1080p full grid | +0.003 / 0.138 | −0.047 / 0.714 |
| 1080p partial grid | −0.061 / 0.248 | −0.003 / 0.084 |
| 1440p zoom | −0.810 / 0.075 | −0.896 / 0.020 |
| 1440p zoom, forced miss | −0.999 / 0.254 | −0.880 / 0.096 |
| 1440p one close among 100 | −0.463 / 0.102 | −0.641 / 0.070 |
| 1440p full grid | +0.063 / 0.077 | +0.163 / 0.092 |
| 1440p partial grid | −0.057 / 0.404 | +0.052 / 0.089 |

The 1440p zoom p95 improved by 0.857 ms on Vulkan and 0.834 ms on DX12. Neither grid had oversized IDs. DX12 full grid at 1440p slowed in all four pairs, with a median increase of 0.163 ms and p95 increase of 0.269 ms. Shading alone changed by just −0.001 ms there. The frame regression is worth investigating. Its source is unresolved.

**Recommendation for review.** Keep flat 64 as the default and retain regional 64 for close-ups and mixed distances. Before promotion, test a cheap per-view choice that keeps the flat shaders on distant grids. Try the previous completed oversized count with hysteresis and a flat first frame. Both routes must remain correct on camera cuts, stale feedback and overflow. Measure moving miss frequency and time contours separately before attributing the DX12 grid cost.

**Reproduce.** On the RTX 5070 Ti, use the [D supervisor settings](#97d-results), HDR Ultra with Standard contours and 4× MSAA. Build `cargo test --locked --release -p bevy_voxel_anim --lib --no-run`. Run the resulting binary under the supervisor with `--ignored --test-threads=1 --nocapture --exact render::raster::tests::plugin::routing::<test>`. Give each process a fresh directory under `target/gpu-benchmark/97e/`. Repeat on Vulkan and DX12 with DXC.

- Run `boundaries` at `RWR_VIEW_WIDTH=1920`. Run `compare_routes` with widths 1920 and 2560, one `RWR_SCENE` per process. Use `zoom`, `near`, `fade`, `giant`, `ties`, `crowd20`, `crowd100`, `full` and `partial`. The sweep (SHA-256 prefix `E7EDBD79DF7A`) warms eight updates, records 36 drained frame intervals, then samples 12 GPU intervals separately per route. Repeat in reverse order. Forced timing legs use one ID less than each route needs.
- Run `confirm_routes` at both widths for zoom and both grids, plus 2560 for crowd100. This build (`F1A0A9532CC9`) restores the original flat contour header lookup and adds paired checks. It warms 96 updates, then 24 per leg before measuring 36. No GPU timestamps in these legs. The raw and outlined hashes matched the sweep.
- Exclude the 320 px pilots. The first pilot read a stale status during shader changes. The corrected test waits an update before checking readiness. Formatting, locked all-target workspace check and strict renderer Clippy with and without `visibility-probe` passed. The default renderer suite passed 274 including doctests, 128 ignored. GPU checks ran separately. No interactive viewer check.

#### 9.7F — Choose flat or regional bins per view

Decide whether switching buys enough to justify a second set of pipelines. Compare always flat 64, always regional 64 and adaptive routing. Keep ordinary Ultra unchanged during the trial.

- [x] **F.1 · Select without waiting.** Start flat. Reuse completed GPU feedback to detect oversized footprints, distinguishing the regional lists from the last global bin. Add hysteresis, keep the last choice while feedback is pending, and avoid reallocating on switches. Keep capacity decisions independent. Test transitions and limits.
- [x] **F.2 · Check moving views.** Compare raw winners, depth and outlined samples against flat 64 on both APIs. Include zoom in and out, camera cuts, a fading surface, and overflow. Record transitions, feedback delay and the frequency of capacity misses.
- [x] **F.3 · Measure and decide.** Use supervised Vulkan and DX12 runs at 1080p and 1440p. Compare E’s grids, close-up, mixed crowd and motion with matched warm-ups, control pairs and reversed order. Measure contours separately from shading. Report median, p95, noise, switching overhead, memory and remaining limits.

**Review after F** — Prefer always regional if its common-case cost is negligible or switching adds more cost than it saves. Prefer adaptive only if it reliably preserves the close-up wins and protects distant grids. Keep flat if neither qualifies. Decide together before production changes.

##### 9.7F results

**Design.** The [supervised selector trial](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/routing/selector.rs) starts each camera pass on flat 64. A single oversized point makes the flat contour pass consider every block, so one completed non-zero sample enables regional 64. Two consecutive completed zero samples restore flat. Pending feedback holds the choice. The opaque batch and a private fade each have their own history. Both shaders are warmed before measuring a switch.

The [feedback callback](../../../crates/bevy_animated_pointclouds/src/render/raster/capacity.rs) already has total demand. Two additional 4-byte copies give the block base and local prefix of the first non-fine header. Subtraction gives the number of oversized **IDs**, which can exceed the number of oversized points. Only zero versus non-zero matters here. The selector reuses the same asynchronous map. It reads the original prefix even during overflow. The test reserves 24 bytes for staging, including the extra eight bytes. Both fixed controls omit the extra copies. All routes use D’s adaptive capacity policy independently of the routing decision.

**Switching.** Adaptive reserves E’s regional header space throughout. The flat shader uses the first header after the fine bins for its global list, leaving the remaining headers empty. The full scan therefore still reports the correct total. Switching reuses the same ID, header and output buffers. There is no readback wait for routing and no unbounded retry. The serial harness drains GPU work for measurement. Feedback can arrive later in interactive use.

**Correctness.** The [motion trace](../ref/plan_00025_97f_trace.csv) holds the running cowboy at E’s frame 45 pose. Move the camera from 320 to 16 units and back over 32 frames, cut to distance 24 for eight frames, then back to 320 for eight. All three routes matched the raw winner, depth and outlined hash at 12 checkpoints per run, including the frames either side of the cuts. The two APIs matched each other. The 48-frame trace used regional bins on 22 frames at 1080p and 24 at 1440p. With zero-based numbering, the cut on frame 32 switched to regional on 33 and the return on 40 switched back on 42. Each timed replay made exactly four switches. The zoom test held slot capacities and buffer identities steady.

There were no natural misses in 4,608 measured moving frames across the three modes, including flat controls. Peak demand on the adaptive trace reached 74,495 IDs at 1080p and 86,230 at 1440p against 123,072 reserved. The [fixed-scene checks](../ref/plan_00025_97f_checks.csv) compare the same poses and cameras against E’s hashes. The fade case checks a separate private pass. The one-ID-per-point stress test forces recovery on zoom and fade, three frames each per API and resolution.

**Timing.** Three flat/flat controls precede all six permutations of the three modes. Each [leg](../ref/plan_00025_97f_legs.csv) warms 48 frames and measures 48. The table gives paired changes from flat in milliseconds. Negative favours the candidate. Columns show **always regional / adaptive**. Median columns also give the largest absolute flat/flat difference as a noise reference. The p95 uses the 46th sorted frame per leg. These are medians of paired differences across the six orders.

| Resolution | Camera | Vulkan median / control | Vulkan p95 | DX12 median / control | DX12 p95 |
| --- | --- | ---: | ---: | ---: | ---: |
| 1080p | Full | +0.766 / +0.789 / 0.058 | +0.786 / +0.800 | −0.043 / −0.009 / 0.092 | −0.126 / −0.051 |
| 1080p | Partial | +0.796 / +0.758 / 0.179 | +0.836 / +0.911 | +0.617 / +0.688 / 0.396 | +0.725 / +0.726 |
| 1080p | Zoom | +0.340 / +0.359 / 0.171 | +0.243 / −0.049 | +0.270 / +0.400 / 0.608 | +0.071 / +0.297 |
| 1080p | Fade | −0.048 / −0.042 / 0.191 | +0.085 / +0.069 | −0.310 / −0.241 / 0.105 | −0.292 / −0.313 |
| 1080p | Mixed 100 | +0.542 / +0.599 / 0.134 | +0.650 / +0.625 | +0.324 / +0.259 / 0.018 | +0.334 / +0.063 |
| 1080p | Motion | +0.582 / +0.614 / 0.116 | +0.116 / +0.103 | +0.749 / +0.688 / 0.192 | +0.314 / +0.401 |
| 1440p | Full | −0.007 / +0.078 / 0.085 | +0.107 / +0.144 | −0.027 / −0.033 / 0.104 | +0.030 / +0.109 |
| 1440p | Partial | +0.043 / −0.061 / 0.172 | +0.113 / −0.139 | −0.038 / −0.026 / 0.080 | −0.166 / −0.091 |
| 1440p | Zoom | −0.819 / −0.814 / 0.368 | −0.698 / −0.876 | −0.899 / −0.812 / 0.087 | −0.700 / −0.732 |
| 1440p | Fade | −1.375 / −1.460 / 0.321 | −1.425 / −1.434 | −1.603 / −1.640 / 0.509 | −1.556 / −1.697 |
| 1440p | Mixed 100 | −0.600 / −0.490 / 0.017 | −0.710 / −0.666 | −0.618 / −0.597 / 0.151 | −0.601 / −0.452 |
| 1440p | Motion | −0.142 / −0.089 / 0.236 | −0.537 / −0.469 | −0.097 / −0.033 / 0.280 | −0.541 / −0.680 |

**Where E’s results held.** The 1440p regional route saved 0.819 ms on Vulkan and 0.899 ms on DX12 at the original zoom, and 0.600 and 0.618 ms when one of 100 characters was close. All six orders favoured regional over flat in each case. [GPU intervals](../ref/plan_00025_97f_passes.csv) average two medians of 12 separately profiled frames in opposite order. Zoom contour time fell from 2.145 to 1.674 ms and 2.139 to 1.674 ms respectively. The private fade’s Vulkan shading interval actually rose from 1.129 to 1.384 ms, but its contour interval fell from 2.153 to 0.973 ms.

**DX12 full grid.** At 1440p E’s +0.163 ms slowdown did not repeat. The original two-route test rerun with this binary returned −0.043 ms against 0.337 ms control variation. A fresh three-way repeat returned +0.004 ms against 0.132 ms, with regional faster in three of six orders. That leaves the original observation unresolved. No reliable win for the selector here.

**1080p discrepancy.** On the Vulkan full grid the first comparison measured 0.236 ms for flat contours and 0.855 ms with adaptive, even though the latter also ran flat shaders in all timed frames. The first run compared native sizes. Changing the header reservation also replaces the per-view scratch buffers between legs. These replacements are outside the timed intervals, but the resulting buffers persist throughout the measurement.

**Hold allocation constant.** In a second build (`2C3614A845A6`), set `RWR_SHARED_SCRATCH=1` and keep one regional-sized directory throughout. The fixed flat shader now has the same empty tail as adaptive on distant frames. Check the IDs of the headers, pooled IDs, scene depth, raw samples and output after every comparison leg. All measured modes must use the same physical buffers. Repeat every 1080p case and the 1440p full grid and motion, using [the same wall-time protocol](../ref/plan_00025_97f_shared_legs.csv) and [separate timestamps](../ref/plan_00025_97f_shared_passes.csv).

On Vulkan at 1080p the full-grid contour medians now agree to within 0.004 ms (flat 0.785, regional 0.789, adaptive 0.787). The previous flat result was faster than **all three** of these. Matching allocations isolates shader choice but does not establish why the native layouts differed. Buffer placement, order and driver state remain possible explanations. The selector itself always reserves the larger directory, so it cannot recover a benefit that depends on the smaller allocation.

| Resolution | Camera | Vulkan median / control | Vulkan p95 | DX12 median / control | DX12 p95 |
| --- | --- | ---: | ---: | ---: | ---: |
| 1080p | Full | −0.002 / +0.045 / 0.098 | −0.021 / +0.008 | +0.009 / +0.040 / 0.034 | −0.050 / −0.002 |
| 1080p | Partial | −0.058 / −0.044 / 0.055 | −0.135 / −0.001 | +0.031 / −0.010 / 0.244 | −0.064 / −0.089 |
| 1080p | Zoom | −0.046 / −0.059 / 0.067 | +0.031 / −0.026 | −0.280 / −0.271 / 0.064 | −0.284 / −0.380 |
| 1080p | Fade | −0.113 / −0.183 / 0.102 | −0.128 / −0.060 | −0.340 / −0.330 / 0.105 | −0.353 / −0.345 |
| 1080p | Mixed 100 | −0.048 / −0.032 / 0.053 | +0.010 / +0.018 | −0.092 / −0.096 / 0.115 | −0.089 / −0.111 |
| 1080p | Motion | +0.006 / +0.026 / 0.089 | −0.046 / −0.179 | −0.022 / −0.035 / 0.226 | −0.205 / −0.270 |
| 1440p | Full | −0.037 / +0.000 / 0.186 | −0.057 / +0.098 | +0.041 / +0.009 / 0.315 | +0.065 / −0.011 |
| 1440p | Motion | −0.084 / −0.088 / 0.154 | −0.369 / −0.262 | −0.047 / −0.009 / 0.258 | −0.473 / −0.463 |

The [shared-buffer checks](../ref/plan_00025_97f_shared_checks.csv) reproduced all corresponding hashes and all 192 rows of the adaptive motion trace. Both series together had zero capacity misses in 9,216 measured moving frames and 36 successful deliberately forced recoveries. All supervisor guards passed. Peak board growth was 1,504 MiB for native layouts and 991 MiB for the shared series. The case sets differ, so these process-level peaks cannot establish per-route memory savings.

[Switch-frame intervals](../ref/plan_00025_97f_shared_switches.csv) compare the same camera positions on all three routes. Average the four transitions within each leg, then take the median over six orders. At 1440p the fixed regional and adaptive times were 3.765 and 3.968 ms on Vulkan, 4.088 and 4.099 ms on DX12. At 1080p they were 2.024 and 1.940 ms on Vulkan, 2.928 and 2.952 ms on DX12. These include rendering the scene. No consistent benefit from switching emerged.

**Recommendation for review.** Carry regional 64 forward as the production candidate. It preserves the existing 64-reference ceiling. Both candidates remove most global traversal on close-ups and neither needs extra ID capacity for the sampled grids. Adaptive adds two copies, delayed decisions, a second pipeline set and state per camera pass without a consistent grid win. Keep the shipping route flat until review. Before promotion compare isolated flat and regional starts at 1080p, one layout per process, including the first allocation and after resizing. Record contour times and buffer reuse. Separate that question from any decision about D’s adaptive ID allocation.

**Reproduce.** Based on `1a86de6` with the F working changes, use E’s release build command and D’s supervisor budgets on the RTX 5070 Ti with 4× MSAA, HDR Ultra, Standard contours and the installed vanilla catalogue. Use exact ignored test `render::raster::tests::plugin::routing::selector::compare` on both Vulkan and DX12 (DXC). The native layout build preceded the added shared-buffer assertions and eight settling updates. Its test executable SHA-256 starts with `25DBBC3AA746`. Set `RWR_VIEW_WIDTH` to 2560 then 1920 and `RWR_SCENE` to `motion`, `fade`, `zoom`, `full`, `partial` or `crowd100`. Give each process a fresh directory under `target/gpu-benchmark/97f/`. Exclude the 320 px pilots. Repeat DX12 full at 2560 separately with E’s `confirm_routes` and F’s `compare`. All wall intervals are supervised, serial and headless. They do not predict displayed FPS.

Formatting, locked workspace all-target check, and strict all-target renderer Clippy with and without `visibility-probe` passed. The default renderer suite passed 275 including doctests, with 129 ignored. GPU tests ran separately. No interactive `cargo dev` check or public API change.

##### Regional 64 promotion

- [x] Make regional 64 the ordinary Ultra layout for both opaque and private fade passes. Keep the 64-ID bound and existing storage binding requirements. Keep adaptive routing and allocation as experiments.
- [x] Verify isolated starts and restored viewports on Vulkan and DX12. Compare raw samples, contours and timings with flat 64. Check the GPU buffer identities during each measurement.
- [x] Confirm the production path against close-ups, depth ties and fades. Record limits and remaining work.

The user approved regional 64 after the F comparison. The [camera layout](../../../crates/bevy_animated_pointclouds/src/render/raster/layout.rs) budgets the extra headers, cursors and block prefixes. Count, scatter, shading and contours use the same directory. Ordinary Ultra keeps its existing fixed allocation and eight storage buffers at shading. Only the supervised recovery variant reads a ninth storage binding. The adaptive capacity trial keeps its historical flat control. No changes to Auto graphics selection, the camera budget or exports.

**Isolated check.** Use the E release build command and D supervisor settings. Run `render::raster::tests::plugin::routing::production` in a fresh process per case, with the ordinary fixed-capacity path. Set `RWR_FLAT_CONTROL=1` for the previous flat shader and directory. With `RWR_RESIZE=1` change the viewport to 160 × 90 and back before timing, leaving the target intact. Check the raw and outlined hash before and after the excursion. Warm 60 frames after startup or restoration, measure 96 serial updates and take separate GPU timestamps over 12 further frames. Verify the same five buffer handles survive each timing interval. This measures steady use following allocation, excluding allocation time itself.

[Production runs](../ref/plan_00025_97_production.csv) used the same GPU, backends, catalogue and camera settings as F. The release test executable SHA-256 was `48AAAF3861B503F0938F166A3924C52EA3502FAC5CF50ACBAE302A6ED0BC0508`. All 30 comparisons matched the earlier raw and outlined hashes. Each backend ran the 1080p full grid eight times, plus partial, zoom, fade and crowd100 at 1080p and zoom, giant and ties at 1440p. Both 320 px resize pilots are excluded. All 32 supervised processes passed recovery checks. Peak board usage rose by at most 1,002 MiB above idle.

Each cell below averages two run medians. The 1080p full grid ran flat, regional, regional, flat on initial allocation and in reverse order by strategy with viewport restoration.

| API | 1080p full grid | Frame ms flat → regional | Contour ms flat → regional |
| --- | --- | ---: | ---: |
| Vulkan | Initial | 2.572 → 2.589 | 0.834 → 0.834 |
| Vulkan | Restored | 2.619 → 2.639 | 0.839 → 0.838 |
| DX12 | Initial | 2.972 → 2.877 | 0.843 → 0.845 |
| DX12 | Restored | 2.881 → 3.027 | 0.841 → 0.842 |

**Decision.** Keep regional 64. The original 0.236 ms flat contour time remains unexplained. The isolated runs show no repeatable contour penalty, even when each strategy gets its own allocation. Buffer IDs verify object reuse within a run and cannot establish physical placement in GPU memory. Whole-frame differences varied, particularly on DX12 where regional was 0.095 ms quicker initially and 0.146 ms slower after restoration. These are headless results on one card.

Formatting, locked workspace all-target check and strict renderer Clippy with and without `visibility-probe` passed. The default renderer suite passed 276 tests including doctests, with 130 ignored. The supervised runs above were separate. Interactive `cargo dev` remains with the user.

#### 9.7G — Combine Regional 64 with adaptive capacity

[9.7D](#97d-results) rendered ten million points with adaptive **flat** lists. [Production Ultra](#regional-64-promotion) routes large footprints regionally but still reserves 64 IDs per point. At ten million points this costs 2.56 GB for IDs alone. Starting with four IDs per point costs 160 MB. Can we keep regional routing throughout, recover a miss in the same frame and stay within the 2 GiB aggregate budget?

- [x] **G.1 · Integrate under supervision.** Reuse the [capacity policy](../../../crates/bevy_animated_pointclouds/src/render/raster/capacity.rs) with Regional 64 for opaque and private fade passes. Keep fixed Regional 64 as the gameplay control and D’s adaptive flat route as the scale control. Leave the F routing selector off. Match layout, shader and binding checks, including the ninth storage binding for recovery. Keep the eight-binding fixed path available on devices that require it.
- [x] **G.2 · Prove recovery and gameplay parity.** Replay [production hashes](../ref/plan_00025_97_production.csv), full and partial grid motion, abrupt cuts, close zoom, fading crowds, overlaps and resizes on Vulkan and DX12. Force misses down to one ID per point. Check regional recovery and the global fallback against fixed winners, depth and outlined samples on the affected frame. Delay or drop feedback, test camera recreation and refused growth. Record recovery frequency, cost, peak allocation and any whole-view fallback separately.
- [x] **G.3 · Repeat integrated scale.** Extend the [qualification fixture](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/qualification.rs) to preflight the actual route, device limits and overlapping reservations before allocation. Repeat D’s 1M, 5M and 10M tiers at 1080p on both APIs with serial ECS, independent clocks, Standard contours and 4× MSAA. At 10M compare 50 × 200,000 with 5,000 × 2,000. Verify submitted counts, composition and hashes against [D](../ref/plan_00025_97d_scale.csv). Measure fresh paired controls, including forced dispatch splitting for parity. Report CPU preparation, GPU stages, frame median and p95, frames above 16.67 ms, ID demand, allocation and board growth. Do not count a fallback as an Ultra pass.
- [x] **G.4 · Review production readiness.** Compare gameplay and stress results separately. Check simultaneous views, F12 and export admission, including old and replacement buffers. Report unsupported configurations and strict benchmark behaviour. Review whether to promote adaptive capacity, restrict it to qualifying devices or retain fixed allocation. After approval, verify the selected ordinary build and strict reporting without trial overrides.

**Allocation contract.** Keep [C’s policy](#97c-results) per pass. Start at four IDs per point with a 1 MiB floor capped at 64 IDs per point. Above 80% utilisation target 1.5× demand. Shrink only after 120 consecutive completed samples below one third, retaining headroom over the window peak. Feedback sizes future buffers. Current-frame correctness must survive a late sample or a failed allocation.

**Review G.** Stop before changing production defaults. Require image parity, bounded memory and reliable recovery. Keep Auto unchanged. A missed 60 Hz stress target warrants a breakdown of costs. It need not block a gameplay improvement.

##### 9.7G.1 results

Base `512494e` plus working changes. Both camera passes now use the [Regional 64 directory](../../../crates/bevy_animated_pointclouds/src/render/raster/layout.rs) with the existing adaptive policy when the supervised trial is enabled. Ordinary Ultra and strict LAB BENCH still reserve fixed capacity. The F selector remains off. The [scale fixture](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/qualification.rs) accepts `RWR_FLAT_CONTROL=1` for D’s adaptive flat comparison. Its preflight now sizes the selected directory and checks the actual layout on activation.

The [shading pipeline](../../../crates/bevy_animated_pointclouds/src/render/raster/pipelines.rs) needs the global scatter cursor when recovery collapses regions. The host checks that ninth storage binding before queueing. An eight-buffer device still admits fixed Regional 64 and the flat control. Explicit adaptive Regional 64 reports a device limitation there. CPU tests checked both limits and reflected all four fixed/adaptive and flat/regional WESL variants. The scale preflight checked both directories for 1M, 5M and 10M points in both distributions without GPU allocations.

**Pilot.** Run `cargo test --locked -p bevy_voxel_anim --lib --no-run` and supervise the resulting test binary with D’s budgets and `--ignored --nocapture --test-threads=1 --exact render::raster::tests::plugin::recovery::recovery`. Use installed vanilla `RWR_DIR`, `RWR_VIEW_PROFILE=ultra`, `RWR_VIEW_HDR=1`, `RWR_VIEW_WIDTH=320` and `WGPU_DX12_COMPILER=dxc`. On the RTX 5070 Ti the 320 × 180 Vulkan and DX12 pilots matched each backend’s fixed raw and outlined samples. With 51,561 slots for 51,562 IDs, recovery preserved the zoom frame. Both passes also recovered together with eight opaque actors and one fading actor. A second camera kept independent pools. Both accepted runs passed the guard boundaries and recovered, with peak board growth of 230 MiB and 182 MiB respectively. The first DX12 process failed before adapter selection and recovered. Adding the Windows SDK 10.0.26100.0 x64 bin directory to the child PATH enabled dynamic DXC on retry. Logs under `target/gpu-benchmark/97g1/` are local.

**Checks.** `cargo test --locked -p bevy_voxel_anim -q` passed 278 including doctests, 130 ignored. The pilot above ran separately. Workspace formatting, locked all-target checks, the application check with `visibility-probe` and strict all-target renderer Clippy with and without that feature passed. No interactive or scale timing runs. Continue with G.2 at gameplay resolutions, including explicit regional and collapsed-global overflow cases.

##### 9.7G.2 results

Base `e3054a8` with G.2 verification changes. Use the [supervisor](../../skills/benchmark-lab-bench/SKILL.md) and G.1 environment with the release library test binary. Run one exact ignored filter per process under `render::raster::tests::plugin::`. Keep allocations and readbacks outside timing. Synthetic feedback delays operate on completed samples after a GPU drain.

- [x] Check 320 px pilots, first-frame recovery, dropped and delayed samples, denied growth and camera recreation.
- [x] Replay the fixed Regional 64 hashes, change viewport size and check both oversized scatter paths down to one ID per point.
- [x] Check moving grids, cuts, crowds, zoom and fading. Record the limits of the evidence before G.3.

**Outcome.** [36 gameplay runs](../ref/plan_00025_97g2.csv) and two 320 × 180 zoom pilots passed both supervisor boundaries and recovered. Keep adaptive Regional 64 under supervision for G.3. Ordinary Ultra stays fixed.

- **Frozen views.** [Adaptive replay](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/routing.rs) matched all 16 distinct Regional 64 production cases by backend, resolution and scene. Each combined BLAKE3 covers the four samples of packed depth and winner rank plus outlined output. All ID demands matched. The 1080p full grid and fade each reproduced the same hash after a 160 × 90 viewport excursion on both APIs.
- **Scatter.** Across ten close or overlapping cases, limiting capacity to demand minus one kept regional lists. At one ID per point, two 1080p zooms still fit their oversized references and eight cases collapsed to a global list. GPU cursors confirmed the path. All 20 affected frames and the returns to adaptive allocation matched. Global collapse still composes in Ultra.
- **Motion.** All 384 full and partial grid samples matched [B’s actor, point and ID traces](../ref/plan_00025_tile_demand.csv) and all 24 sampled outline hashes matched. The pool stayed at 2,308,052 IDs. The 512 solo zoom and private fade samples matched the actor and point counts. Regional routing changes ID demand for oversized footprints. None of these 896 samples overflowed. These traces check counts throughout and images at selected poses.
- **Cuts and fades.** All 12 full → partial → full snapshots and 72 crowd pass snapshots matched fixed controls with no misses. Each 20- or 100-actor crowd includes one foreground actor entering and leaving the private fade pass. Cutting from far to nine overlapping actors caused one initial miss in each of four runs. The same pool recovered the identical frame through pending, dropped, delayed and budget-denied updates. Once growth was allowed the output buffer survived and the next update fit. Both passes also recovered simultaneous forced misses. Removing and restoring the second camera’s raster request produced a fresh pool.
- **Fallback and memory.** No checked gameplay or recovery frame lost Ultra ownership. During activation the test logs recorded 32 pending vertex-direct and 16 pending compute-direct reports across the 36 runs. These report changes are not frame counts. The largest sampled wgpu allocation was 1,535 MiB. The largest logical estimate was 1,568 MiB with two cameras and a private pass at 1440p. Peak sampled board growth was 2,024 MiB above idle. Board usage includes memory outside the 2 GiB camera budget. Brief allocation peaks between readings can escape sampling.

**Nine overlapping characters.** Serial drained update medians in ms over nine updates at each capacity, excluding readbacks. The exact-fit and one-short measurements use the same frozen pose. They illustrate the cost of remaining in recovery. They do not isolate the allocation cost or establish a frame-time distribution.

| Size | Initial IDs → demand → grown IDs | Vulkan exact → short | DX12 exact → short |
| --- | --- | ---: | ---: |
| 1080p | 262,144 → 551,428 → 827,142 | 3.81 → 5.92 | 5.61 → 6.47 |
| 1440p | 262,144 → 483,306 → 724,959 | 5.45 → 8.69 | 8.46 → 11.88 |

For the separate 1440p ties replay, reducing the pool to 17,307 IDs forced global collapse. Median update times rose from 5.59 to 10.73 ms on Vulkan and 5.91 to 11.53 ms on DX12. Avoid sustained recovery when testing larger populations. Report the frequency alongside timing.

**Reproduce.** Build `cargo test --release --locked -p bevy_voxel_anim --lib --no-run` (SHA-256 `36482E69EC20EC1FB821864CCFD5E1185FB82D25F667BC70042A19ABA24FB0ED`). Use the RTX 5070 Ti, Vulkan and DX12 with SDK DXC, HDR Ultra, Standard contours, 4× MSAA, vanilla and D’s supervisor budgets. Use `RWR_VIEW_WIDTH` 1920 and 2560. Local logs are under `target/gpu-benchmark/97g2/`.

- Run `routing::adaptive` with `RWR_SCENE=zoom` at 320 first. Replay full, partial, zoom, fade and crowd100 at 1920, then zoom, giant and ties at 2560. Compare with [production](../ref/plan_00025_97_production.csv) by backend, width and scene, ignoring repeated controls.
- At both gameplay sizes run `recovery::recovery`, `recovery::grid`, `recovery::crowd`, `demand::adaptive_grid` and `demand::adaptive_zoom`. The CSV calls the last two motion and sweep. The fit column uses exact capacity for recovery and steady adaptive capacity for frozen cases. Minimum means one ID per point. Allocation snapshots come from held and settled checks.
- Workspace formatting and locked all-target check passed. Strict renderer Clippy passed with and without `visibility-probe`. The default renderer suite passed 278 including doctests, with 131 ignored. The supervised cases above ran separately. No interactive review or G.3 scale timing in this step.

##### 9.7G.3 results

Base `49de1a0` with G.3 test instrumentation. Compare adaptive flat and adaptive Regional 64 in the same release binary.

- [x] Verify preflight and actual normal and split layouts against device limits. The release preflight and both 1M-point API pilots passed. Require the exact predicted layout on every checked frame.
- [x] Check 1M and 5M points against D on Vulkan and DX12. Both distributions and dispatch limits matched all four motion phases.
- [x] Repeat at 10M with 50 and 5,000 actors.
- [x] Compare fresh paired timings, split CPU and GPU costs, and report memory and 60 Hz misses.

**Reproduction.** Build with `cargo test --release --locked -p bevy_voxel_anim --lib --no-run`. The measured executable’s SHA-256 was `3BED531DB28189479B31ABD1FB0398F5EE5AB198D0C6FC255F3BC7032C9B7037`. Run the exact `render::raster::tests::plugin::qualification::preflight` test first. For each GPU case use G.1’s environment with `RWR_VIEW_WIDTH=1920`, Windows SDK 10.0.26100.0 x64 DXC on PATH and `RWR_SCALE=1`, `5` or `10`. Set `RWR_FLAT_CONTROL=1` for the control and **unset** it for Regional 64. Run one process at a time. Use a fresh label for each run.

```powershell
# $exe is the release test executable. Choose vulkan or dx12 and dense or many.
python -B tools/gpu-benchmark/supervise.py --case "97g3-$label" --backend $api `
    --peak-mib 4864 --resize-mib 1536 --reserve-mib 2048 --deadline 300 `
    --output "target/gpu-benchmark/97g3/$label" -- $exe --ignored --nocapture `
    --test-threads=1 --exact "render::raster::tests::plugin::qualification::scale_$shape"
```

**Timing.** Use D’s synthetic geometry, serial ECS, independent clocks, Standard contours and 4× MSAA. Hash raw and outlined samples together at the normal and forced 2,048-group limits. Restore normal dispatch, warm up for 12 frames and time 36 serial updates including composition and the GPU wait. Then profile 12 separate updates. CPU preparation spans update start through Bevy render preparation, including the synthetic motion adjustment, extraction and uploads scheduled by then. GPU timestamps span scene snapshot, skinning, projection, binning, shading and contours. They exclude composition and the final drain. The CPU and GPU medians do not sum to the frame median.

**Outcome.** On the RTX 5070 Ti (driver 617.42), [60 supervised processes](../ref/plan_00025_97g3.csv) passed both boundaries and recovered. Each first reported pending vertex-direct during activation. All checks after activation confirmed Ultra, the predicted layout and composition of every submitted actor. All 480 phase hashes and every run’s peak ID demand matched [D](../ref/plan_00025_97d_scale.csv). The eight verification frames per run used zero shared IDs and reported no overflow. This workload exercises the extra regional directory without needing its oversized-point path. Use [G.2](#97g2-results) for that case.

**1080p results.** Flat → Regional 64, in ms except for miss counts. Report the median of run medians and worst run p95. Alternate order across two pairs at 1M and 5M (72 frames per route), three at 10M (108 frames per route), starting with flat for dense and regional for many actors. The last two columns show Regional 64 only.

| Points · actors | API | Median | Worst p95 | Above 16.67 ms | CPU prep | GPU compute |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 1M · 5 | Vulkan | 3.48 → 3.49 | 4.13 → 4.04 | 0 → 0 | 0.54 | 1.91 |
| 1M · 5 | DX12 | 4.23 → 4.97 | 5.71 → 5.73 | 0 → 0 | 0.88 | 2.82 |
| 1M · 500 | Vulkan | 3.93 → 3.93 | 4.59 → 4.55 | 0 → 0 | 1.36 | 1.91 |
| 1M · 500 | DX12 | 5.44 → 5.21 | 6.65 → 6.40 | 0 → 0 | 1.91 | 1.78 |
| 5M · 25 | Vulkan | 4.55 → 4.58 | 5.07 → 5.13 | 0 → 0 | 0.76 | 2.76 |
| 5M · 25 | DX12 | 4.70 → 4.82 | 5.22 → 5.66 | 0 → 0 | 1.05 | 2.78 |
| 5M · 2,500 | Vulkan | 9.05 → 9.18 | 11.31 → 11.39 | 0 → 0 | 5.76 | 2.75 |
| 5M · 2,500 | DX12 | 9.89 → 9.98 | 12.62 → 12.58 | 0 → 0 | 6.00 | 2.79 |
| 10M · 50 | Vulkan | 5.66 → 5.53 | 6.19 → 6.15 | 0 → 0 | 0.84 | 3.68 |
| 10M · 50 | DX12 | 5.87 → 5.86 | 6.88 → 6.46 | 0 → 0 | 0.97 | 3.76 |
| 10M · 5,000 | Vulkan | 15.39 → 15.25 | 16.84 → 19.19 | 4 → 6 | 10.74 | 3.74 |
| 10M · 5,000 | DX12 | 16.18 → 16.59 | 21.37 → 20.51 | 29 → 42 | 11.18 | 3.83 |

**Interpretation.** At 10M, increasing actor count from 50 to 5,000 added roughly 10 ms of CPU preparation on both APIs. Median GPU compute increased by only 0.06–0.07 ms. The six stage timings in the CSV put binning at 0.85–0.92 ms and contours at 1.17–1.30 ms across the four regional cases (medians across runs). [H.1](#97h--revisit-parallel-cpu-pose-evaluation) should separate pose work from other per-actor costs. Both routes improved over D at 5,000 actors, so the historical difference cannot be attributed to Regional 64.

**Variation.** Exclude the four preliminary flat 1M dense A/A runs (`aa`, `ab`) from the table. Vulkan medians were 3.53 ms twice. DX12 medians were 4.99 and 3.68 ms with contour medians of 1.96 and 1.03 ms. At 5,000 actors on DX12 the regional median differed from its paired flat control by +0.36, −0.01 and +0.70 ms. Record the additional misses without claiming a consistent speed change. Neither route reliably meets 60 Hz there.

**Capacity.** At 10M, 13,576,212 and 13,652,136 IDs fit in 40 million slots (160 MB) for 50 and 5,000 actors respectively. Regional 64 added 6,128 bytes to each live estimate. The two regional views tested individually cost 906 and 914 MiB, peaking at 1,657 and 1,666 MiB with overlapping split layouts and the shared ID pool. Peak sampled wgpu allocation during timing was 1,124 MiB. Peak board growth above idle over the whole process was 1,766 MiB. Board readings include other processes and can miss short peaks.

**Checks.** Workspace formatting and locked all-target check passed. Strict renderer Clippy passed with and without `visibility-probe`. The default renderer suite passed 278 including doctests, with 131 ignored. The two supervised scale tests ran separately. No interactive review or production change. Continue to G.4 with adaptive Regional 64 as the candidate.

##### 9.7G.4 readiness review

Base `95c22a7`. Keep the candidate behind the supervised trial until Review G.

- [x] Check fixed and adaptive binding limits and the 2 GiB aggregate budget with simultaneous views, frozen captures and outgoing scratch.
- [x] Check supervised F12 and explicit Ultra exports against the fixed renderer on Vulkan and DX12.
- [x] Compare gameplay with fixed Regional 64 separately from G.3’s synthetic scale controls. Verify strict report requirements and identify unsupported cases.
- [x] Review the recommendation together before changing the default. The user approved adaptive Regional 64 at nine or more bindings and fixed capacity at eight.

**Admission.** Run `cargo test --locked -p bevy_voxel_anim --lib render::raster::tests::plugin::qualification -- --test-threads=1 --nocapture`. Three CPU tests passed. The two ignored stress cases ran separately in G.3. The [fixture](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/qualification.rs) uses the renderer’s admission functions and checks exact-fit and one-byte-short budgets. These are logical reservations in MiB, not board readings.

| Adaptive Regional 64 | Standalone cowboy | Live + frozen F12 | Resize from previous row | Resize + F12 | Grid + second grid | Grid + private fade |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1080p | 294 | 587 | — | — | 662 | 627 |
| 1440p | 522 | 1,043 | 815 | 1,336 | 1,118 | 1,083 |
| 2160p | 1,173 | **2,346** | 1,694 | **2,867** | **2,420** | **2,385** |

The 1,923-point cowboy already reaches the 64× cap below the 1 MiB floor. Fixed and adaptive therefore give the same rounded single and F12 costs. F12 shares the point buffer and owns a frozen pose. The resize columns charge outgoing scratch and reuse the adaptive pool when its size is unchanged. The two grid columns are independent camera stress cases. F12 is available in single view. Bold totals exceeded the original 2 GiB allowance. All listed totals fit the [revised 3 GiB allowance](#97g4--3-gib-ultra-budget). A standalone export does not have that live camera.

**Device limits.** A 128 MiB storage binding cannot fit the fixed grid’s 147,715,328-byte ID list. Adaptive starts at 9,232,208 bytes, admitting 1080p and 1440p at that binding limit. Each 4K raw or outlined buffer alone needs 265,420,800 bytes. A 256 MiB binding fits those buffers. A larger total budget cannot bypass a binding or dispatch limit. [Device checks](../../../crates/bevy_animated_pointclouds/src/render/raster.rs) still require packed 64-bit atomics, subgroups and adequate workgroup limits. Adaptive regional recovery requires nine storage bindings per stage. Fixed Regional 64 needs eight. These limit checks simulate devices. Both live APIs use the same GPU.

**Transparent captures.** Run the [9.6C controls](#96c--verify-capture-and-export) with explicit Ultra, in fixed then adaptive order for each API. The [supervised capture hook](../../../src/plugins/photographrwr/capture.rs) uses the same `visibility-probe` trial as the offscreen viewer. Require its marker on adaptive captures only. Use `f12_standard_reference`, `f12_preserves_moving_pose_during_compute_rasterisation` and two `render shot` sizes. The fixed F12 test requires concurrent composition of the live and frozen cameras. The moving test changes the live pose and ink, then despawns the live character. Both passed on each route and API.

- All eight 320 × 240 cowboy F12 and shot files reproduced [9.6C’s decoded RGBA hash](#96c--verify-capture-and-export). Run `ffmpeg -v error -i $png -pix_fmt rgba -f hash -hash sha256 -` outside timing.
- Repeat the shot with `--size 3840x2160`. Each backend matched its own control. Vulkan SHA-256 `75912b2c11b9425d924aa35673980c26736d62ba104b2ebdca2ca05046f229eb`, DX12 `1c933d6e35b0ac9eafc93565fe242d8c89dd4afa6f831398866065fb0b14a79f`. Across APIs 409 of 8,294,400 pixels differed by at most one byte value per channel on **both** policies. Peak sampled board growth was 1,508 MiB. No 4K F12 GPU request was made.
- `raster_recovery` resized the viewer, set its budget to zero and observed `Budget`, one billboard and zero raster actors. Restoring the budget restored Ultra on both policies and APIs. The adaptive selection requires a supervised instrumented build. Ordinary capture defaults are unchanged.

**Gameplay.** [Per-run CSV](../ref/plan_00025_97g4_viewer.csv). Compare fixed → adaptive Regional 64 in one binary. Mean of two run medians, worst run p95 and peak sampled wgpu allocation. Single, full and partial are playing at 1080p. Opaque and fade use the paused 800 × 600 pair. These serial offscreen controls include composition and the GPU drain. Two pairs indicate direction only.

| Scene | API | Median (ms) | Worst p95 (ms) | Allocated (MiB) |
| --- | --- | ---: | ---: | ---: |
| single | Vulkan | 2.64 → 2.66 | 3.30 → 3.22 | 352 → 352 |
| single | DX12 | 2.92 → 3.04 | 3.70 → 3.95 | 367 → 367 |
| full | Vulkan | 3.15 → 3.29 | 3.84 → 4.07 | 533 → 401 |
| full | DX12 | 3.48 → 3.63 | 4.24 → 4.65 | 548 → 416 |
| partial | Vulkan | 4.09 → 3.76 | 5.28 → 4.61 | 493 → 395 |
| partial | DX12 | 4.06 → 4.35 | 5.25 → 6.15 | 508 → 410 |
| opaque | Vulkan | 2.04 → 2.05 | 2.73 → 2.69 | 141 → 148 |
| opaque | DX12 | 2.43 → 2.41 | 3.05 → 3.34 | 157 → 165 |
| fade | Vulkan | 2.33 → 2.35 | 3.12 → 2.98 | 193 → 193 |
| fade | DX12 | 3.00 → 2.73 | 4.35 → 3.56 | 212 → 212 |

All 3,840 adaptive updates reported complete composition and in-capacity demand. No adaptive update exceeded 16.67 ms. One of 3,840 fixed updates did, on Vulkan’s paused full grid. The full grid saved about 132 MiB for 0.14–0.15 ms more per playing frame. Partial timings moved in opposite directions across APIs. There is no general speedup claim. Peak board growth in the full viewer series fell from 1,248 to 995 MiB on Vulkan and 1,208 to 963 MiB on DX12. These readings cover the entire process including view changes.

**Strict LAB BENCH.** On each API run `benchmark --headless --graphics ultra --preset quick` under the same supervisor with the trial variable unset. These are fixed-capacity controls. Each reported native compute rasterisation, 137,000 compositions over 250 playing and 250 paused frames plus 35 transitions, zero missing reports, fallback, billboards, partial or hidden actors. The [audit](../../../src/plugins/viewer/benchmark/renderer.rs) rejects stale or incomplete reports and mixed paths during measurement and transitions. A successful recovery still composes in Ultra. The ordinary report cannot distinguish that cost from a frame that fit the pool. Keep recovery diagnostics separate from the path audit.

**Reproduction.** Use G.3’s supervisor settings and hardware. Build `cargo test --release --locked -p animatrwr --lib --no-run --features visibility-probe` and `cargo build --release --locked --bin animatrwr --features visibility-probe` (SHA-256 prefixes `881E8FBCBD51` and `05F89B33CE5B`). Set `RWR_DIR`, `RWR_VIEW_HDR=1`, `RWR_VIEW_PROFILE=ultra`, `RUST_LOG=warn` and a fresh `RWR_CAMERA_OUTPUT` per run. Set `RWR_ADAPTIVE_TILES=1` only for the candidate. Use exact ignored test names under `plugins::viewer::photo::tests::` for F12 and `plugins::viewer::tests::offscreen::colour::raster::` for recovery and intervals. Run `raster_intervals` and `raster_pair_intervals` in fixed, adaptive, adaptive, fixed order per API. All 38 processes passed both boundaries and recovered. Local logs under `target/gpu-benchmark/97g4/`.

**Verification.** Formatting, workspace all-target check and strict renderer Clippy with and without `visibility-probe` passed. Renderer tests passed 280 including doctests, 131 ignored. Viewer library passed 215, 30 ignored. Supervised tests above ran separately. Strict app library Clippy with `visibility-probe` still reports existing `map_unwrap_or` findings in `rwr_catalog` (roots.rs:95 and lib.rs:106) and Photographrwr (mod.rs:99). A separate check allowing only that lint passed. No interactive review.

**Review G approved.** Enable adaptive allocation for Ultra when the device meets all requirements including nine storage bindings. Select fixed Regional 64 on eight-binding devices before queuing shaders. Keep Auto, capture selection and strict path checks. Allow optional growth to wait when old and new allocations cannot coexist. Retain whole-view fallback or explicit failure for unsupported requests. The memory saving and G.3’s scale headroom justify the measured full-grid overhead. Fixed alone needs 2.56 GB for ten million points’ IDs. Adaptive reserves 160 MB initially. The additional 0.14–0.15 ms at 1080p is acceptable to the user. Neither policy solves the CPU preparation cost at 5,000 actors.

- [x] After approval, verify the selected device policy without `visibility-probe` or trial overrides. Repeat strict full and partial Ultra checks, capture parity and device-limit tests. Leave interactive viewer review to the user.

##### 9.7G.4 — 3 GiB Ultra budget

The user approved raising [animatrwr’s aggregate allowance](../../../src/plugins/mod.rs) from 2 to 3 GiB. The viewer, LAB BENCH and Photographrwr share one value. Allocation remains on demand. Independent plugin hosts still choose their own budget. Device limits and the supervisor’s memory guards are unchanged.

- [x] Keep both limits in the CPU checks. Live plus frozen 4K costs about 2,346 MiB. A 1440p → 4K replacement overlapping F12 also fits at 2,867 MiB. Two 4K grids plus a private pass still exceed 3 GiB at 3,593 MiB. A 128 MiB storage binding still excludes this 4K layout.
- [x] Verify ordinary fixed Regional 64 on Vulkan and DX12 with no trial overrides. Build `cargo test --locked -p animatrwr --lib --no-run` and `cargo build --locked --bin animatrwr` (SHA-256 prefixes `75B8AAF5E483`, `D55A78CDE4A4`). Repeat the G.4 supervised 320 × 240 pilot, then `plugins::viewer::photo::tests::f12_ultra_4k_reference` and the standalone 4K shot. Keep the G.3 supervisor limits. All six processes passed both boundaries and recovered.

**Result.** The live camera kept composing while the frozen camera produced a 3840 × 2160 transparent screenshot. Each decoded F12 image matched the standalone shot and the backend’s G.4 reference hash. Sampled board growth during F12 reached 2,788 MiB on Vulkan and 1,722 MiB on DX12. Those process-interval readings can miss transient peaks and differ from the logical admission estimate. Logs under `target/gpu-benchmark/97g4-3gib/`.

##### 9.7G.4 — Production verification

The [capacity policy](../../../crates/bevy_animated_pointclouds/src/render/raster/capacity.rs) follows the device’s storage buffers per shader stage before queueing pipelines. The ordinary viewer, LAB BENCH and captures all use this decision. Keep the fixed route for eight bindings. Older research comparisons explicitly start with a fixed control. G.4’s fixed and adaptive A/B numbers above describe the pre-promotion build.

Repeat the 3 GiB build commands after promotion (test SHA-256 prefix `7F9FAC8D48D2`, binary `84B6C64AE309`). Use the same supervisor limits, no features, no `RWR_ADAPTIVE_TILES` or other trial overrides, and `RUST_LOG=warn,bevy_voxel_anim::render::raster=debug`. All 16 processes under `target/gpu-benchmark/97g4-promoted/` recorded adaptive capacity, passed both boundaries and recovered. These debug builds verify the path. Use the release A/B above for timings.

- **Strict Ultra.** Run `benchmark --headless --graphics ultra --preset quick` on both APIs and repeat with `--grid partial`. Each checked 250 playing, 250 paused and 35 transition frames with zero fallback, missing reports, billboards, hidden or partially faded actors. Full grids recorded 137,000 compositions each. Partial grids recorded 90,633 on Vulkan and 90,602 on DX12. Moving partial membership varies.
- **Capture.** Both APIs repeated the 320 × 240 F12 pilot, live 4K F12 and standalone 4K export. All decoded hashes matched their respective controls. Moving F12, budget rejection and restoration, and the opaque and near-fade pair passed on both APIs.
- **Limits.** The RTX 5070 Ti tested adaptive selection on both backends. CPU tests cover rejection at seven bindings, fixed at eight, adaptive at nine and sixteen, and the grid’s initial ID counts. No physical eight-binding device or interactive viewer was tested.

**Checks after promotion.** Workspace formatting and locked all-target check passed. Strict renderer Clippy passed with and without `visibility-probe`. Renderer tests passed 281 including doctests (131 ignored), application library 215 (31 ignored), binary 42 (5 ignored). The supervised GPU runs above are separate. Application Clippy passed with only `clippy::map_unwrap_or` relaxed for the existing findings recorded above.

#### 9.7H — Revisit parallel CPU pose evaluation

[D’s serial ECS runs](#97d-results) reached 6.38–7.04 ms worst p95 for 50 actors and 23.35–23.39 ms for 5,000 at the same ten million points. Actor count also changes rendering and upload costs. Measure how much of this gap comes from pose evaluation before choosing a parallel implementation.

Use the renderer selected at G review throughout. This stage owns the integrated results for [Plan 43 Stage 2](../plan_00043_voxel_renderer_follow_ups.md#stage-2--find-the-ecs-crossover) and its batching and SIMD comparisons. [Earlier results](plan_00018_voxel_rendering.md#lab-bench-and-stage-c-recommendation) favour serial playback on the synchronised grid and parallel ranges in large standalone fixtures. They establish no production threshold.

- [x] **H.1 · Profile serial playback.** Separate clock and clip sampling, transport guides, bone matrices, bounds, pose uploads, extraction and GPU waits. Account for synthetic fixture work separately. Measure actors actually evaluated, including off-camera actors. Compare synchronised and independent clocks at matched populations of 274, 512 and 1,024, with 50 and 5,000 as controls. Include mixed rigs, pause, clip changes, blends and cold guides. Stop if the potential frame saving is negligible.
- [x] **H.1A–E · Reduce redundant serial work.** [Reuse paused poses](#97h1a--reuse-unchanged-paused-poses), reuse bounds and staging, separate clocks from sampling and trial visibility policies. [Review the remaining workload](#97h1e--verify-and-review-before-h2) before testing workers.
- [x] **[H.2 · Tune Bevy batches](#97h2--compare-bevy-batches-under-both-policies).** Compare serial and parallel playback under both policies before deciding whether to restore `Always` for LAB BENCH.
- [x] **[H.3 · Contiguous Bevy batches](#97h3--contiguous-batches-on-bevys-compute-pool).** Combine evaluation, model-space bounds and GPU-ready matrix staging on the existing compute pool. Defer Rayon.
- [x] **[H.3E · Skip unchanged staging rows](#97h3e--skip-unchanged-staging-rows).** Review the clean-table guard and dirty-row masks.
- **H.4 (deferred) · Test SIMD where arithmetic dominates.** Inspect compiler and glam vectorisation first. Batch the same joint across compatible actors, starting with interpolation and normalisation. Compare scalar, SIMD, workers and both together. Include packing, incomplete batches, mixed clips and divergent transport. Retain a portable scalar path. Check numerical differences around rotation thresholds before extending to matrix construction.
- [x] **[H.5 · Decide when to switch](#97h5--when-to-use-workers).** Use repeated A/A controls and alternating A/B runs to distinguish gains from noise. Check median and p95 at gameplay and stress sizes on both APIs. If a crossover repeats, narrow it around the measured population and test separate entry and exit thresholds as counts rise and fall. Check poses, bounds, event order, reverse playback, seeking, fades and final images against serial. Report the largest tier meeting 16.67 ms p95.

- [x] **[H.6 · Production integration](#97h6--production-integration).** Agree the opt-in contract, integrate the fixed worker path and qualify it against serial playback.

**Review H.** Keep production serial until a repeatable whole-frame gain justifies a change and small scenes remain responsive. Review scheduling, dependencies and any new CPU requirements separately. Leave GPU pose evaluation to [Plan 43 Stage 4](../plan_00043_voxel_renderer_follow_ups.md#stage-4--evaluate-poses-on-the-gpu).

For both stages follow the [supervised benchmark workflow](../../skills/benchmark-lab-bench/SKILL.md). Record revision, commands, hardware, worker counts and raw summaries. Compare approved hashes first. Keep correctness captures separate from timing and report headless results separately from interactive observations.

##### 9.7H.1 results

Base `e8a2148` with [test-only counters](../../../crates/bevy_voxel_anim/src/animation/profile.rs) and a [supervised serial fixture](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/playback.rs). Production playback is unchanged.

- [x] Qualify a 50-actor Vulkan pilot and a 274-actor DX12 pilot. Confirm the selected route and count evaluated actors independently of the camera.
- [x] Compare the two clocks on both APIs. Measure paused, blended, cold and off-camera work.
- [x] Isolate the synthetic 10M-point workload and decide if playback justifies a worker trial.

**Reproduction.** Build the G.3 release test executable with `cargo test --release --locked -p bevy_voxel_anim --lib --no-run`. SHA-256 `6E329AEC344B411279324CF29B551F325DFDAD57FC920576F1F9DD3F6211B4EF`. Use the installed vanilla `RWR_DIR`, `RWR_VIEW_HDR=1`, `RWR_VIEW_PROFILE=ultra`, `RWR_VIEW_WIDTH=1920`, `WGPU_DX12_COMPILER=dxc` and Windows SDK 10.0.26100.0 x64 DXC on PATH. Set `RWR_POSE_CASE` to `50`, `274`, `512`, `1024`, `5000`, `dense` or `many`. Use a fresh label for each backend, case and repetition.

```powershell
python -B tools/gpu-benchmark/supervise.py --case "97h1-$label" --backend $api `
    --peak-mib 4864 --resize-mib 1536 --reserve-mib 2048 --deadline 300 `
    --output "target/gpu-benchmark/97h1/$label" -- $exe --ignored --nocapture `
    --test-threads=1 --exact render::raster::tests::plugin::playback::serial
```

**Method.** Core Ultra 7 265KF, one Bevy compute worker in the default test build, RTX 5070 Ti (617.42), 1080p HDR, 4× MSAA, Standard contours, 3 GiB Ultra budget and adaptive Regional 64. Use 60 Hz manual time. Cycle through the sorted vanilla models with a shared animation asset. Keep the same rigs, camera and `running` clip within each population. Start every clock at zero at speed 1, then spread start times evenly across the clip with speeds 0.75–1.25. At 274, 512 and 1,024 actors also pause the spread poses, blend into `walking` over one second and repeat independent playback at 30% camera distance. Change settings and assign clips outside the clock.

Warm up 12 updates, measure 48 serial updates, then repeat with nested timers and counters. The second pass counts actual bone loops, guide requests, builds and changed pose rows. Time from update start through render preparation includes main-world systems and extraction. The final GPU wait includes poll callbacks. Pose staging measures the CPU compare and copy in `poses::upload`. Bevy queues the initialised buffer prefix when modified. Device transfer time is not isolated. Extraction wraps the whole render sub-app extraction function. Separate medians need not add up.

**Evidence.** [Per-process summaries](../ref/plan_00025_97h1.csv) cover two pilots and 28 measured processes. Run A alternated backend order by population. B reversed the process order. All 30 passed both boundaries and process recovery. Peak board growth was 1,512 MiB. All 9,048 sampled updates including pilots and detailed replays completed on Ultra. No image changes were proposed or compared. Keep the [G.3 hashes](../ref/plan_00025_97g3.csv) for H.2 parity checks on the synthetic cases.

**Vanilla playback in ms.** Each cell gives Vulkan / DX12. Use the midpoint of two run medians and the worse nearest-rank p95, excluding pilots and detailed replays. The five bind configurations share the same 15-particle, 17-stick topology. At 5,000 actors the repeated roster contains 10,515,204 points.

| Evaluated | Sync playback | Independent playback | Independent frame | Independent frame p95 |
| ---: | ---: | ---: | ---: | ---: |
| 50 | 0.027 / 0.028 | 0.030 / 0.030 | 2.30 / 2.46 | 2.79 / 2.96 |
| 274 | 0.147 / 0.152 | 0.154 / 0.194 | 2.63 / 3.20 | 3.19 / 3.76 |
| 512 | 0.273 / 0.280 | 0.276 / 0.286 | 3.01 / 3.28 | 3.54 / 3.77 |
| 1,024 | 0.527 / 0.549 | 0.558 / 0.560 | 4.25 / 4.61 | 4.70 / 5.43 |
| 5,000 | 2.643 / 2.642 | 2.739 / 2.766 | 12.24 / 12.79 | 14.07 / 15.07 |

- **Where CPU time goes.** At 5,000 independent actors, preparation took 8.12 / 8.48 ms including playback, bounds 0.72 / 0.78 ms, pose staging 0.35 / 0.37 ms and extraction 1.78 / 1.79 ms. Median changed rows reached 5,000, a 5.44 MB initialised prefix. The final wait took 3.49 ms on both. The remainder includes other ECS and render preparation work.
- **Inside playback.** Per-actor clocks raise the measured playback time to 3.07 / 3.04 ms in the detailed replay. Subtract nested durations per frame before taking medians. The residual for iteration, clock advancement, clip lookup and particle interpolation was 0.57 / 0.56 ms. Bone direction, rotation and matrices took 2.38 / 2.36 ms excluding the guide path. Guide lookup and evaluation took 0.11 / 0.11 ms with 731 median requests and zero builds. The timers include their own overhead. Use the coarse pass for the potential saving.
- **Culling and pause.** Partial views composed 210–212, 377–379 and 724–729 actors while evaluating 274, 512 and 1,024 respectively. At 1,024 actors the paused replay wrote no rows but still spent 0.54 ms evaluating poses on both APIs. Extraction dropped from about 0.37 to 0.11 ms. Skipping repeated paused poses would require invalidation on seeks, clip or rig edits, rotation changes and ongoing blends.
- **Transitions.** Blending 1,024 actors took 0.96 / 0.98 ms, including work for both clips. Separately alternate a shortest-arc reset frame with local transport, switch to the first reversal (`walking`, clip 0 at 0 s), and repeat the same paused pose. Each of 12 cold frames per run built two guides. Warm repeats built none. The cold guide span at 1,024 actors was 0.33 / 0.28 ms against 0.11 / 0.10 ms warm. This is a shared cold miss, not a cache eviction stress test.

**10M-point synthetic control.** Use the unchanged four-phase G.3 sequence. Its clock setter and [synthetic conversion](../../../crates/bevy_voxel_anim/src/render/test_support/scale/fixture.rs) run separately from playback. The latter decomposes all 17 skin matrices per actor, interpolates each rotation towards identity and rebuilds the matrix with reduced translation.

| Actors | CPU prep | Playback | Clock override | Synthetic conversion | Extraction | Frame p95 |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 50 | 0.72 / 0.93 | 0.029 / 0.030 | <0.001 / <0.001 | 0.027 / 0.027 | 0.063 / 0.069 | 6.07 / 9.26 |
| 5,000 | 10.84 / 10.88 | 2.73 / 2.66 | 0.013 / 0.012 | 2.90 / 2.85 | 1.83 / 1.84 | 20.04 / 19.26 |

**Decision.** Reduce redundant serial work in H.1A–E before testing workers on large populations. Playback accounts for about 27% of the synthetic CPU preparation gap. The fixture conversion alone costs more. Prioritise the mixed roster for gameplay and preserve both synthetic controls. The real 5,000-actor runs met 16.67 ms p95 on this machine, the synthetic many-actor runs did not. These are short, headless serial observations. Sync always ran first, and frame timings include GPU work that changes with the poses. No crossover or parallel speedup has been established. Use a fresh serial reference with the same Bevy worker count as each candidate before comparing whole frames.

**Checks.** `cargo fmt --all --check`, `cargo check --locked --workspace --all-targets` and strict all-target renderer Clippy with and without `visibility-probe` passed. `cargo test --locked -p bevy_voxel_anim` passed 281 including doctests, with 132 ignored. The supervised release runs above exercised the new ignored test separately.

##### 9.7H.1A — Reuse unchanged paused poses

At 1,024 paused actors H.1 measured 0.54 ms of playback on both APIs and zero changed pose rows. Start with [serial playback](../../../crates/bevy_voxel_anim/src/animation.rs). Keep the playing path and the original H.1 fixture available as controls.

- [x] Evaluate the first valid pose, including a character spawned paused. Reuse it only while paused with no active transition and unchanged pose inputs. A paused player may still be blending or stepping through a clip.
- [x] Invalidate on time or clip changes, model or animation replacement and reload under the same handle, looping or rotation changes, and transition changes. Retry unavailable assets. Preserve the last sample on completion and the existing loop restart behaviour.
- [x] Check inputs before taking mutable component references that mark them changed. Verify idle updates leave `SkeletonData` untouched. Test pause, single-frame steps both ways, seek, reverse, resume, forced loops and blends against the serial reference. Count actual bone evaluations.

**H.1A implementation · based on `25b131a`.** [Serial playback](../../../crates/bevy_voxel_anim/src/animation.rs) reuses the existing skeleton before mutable access. Playing actors, active blends, changed components and uninitialised skeletons still enter the evaluator. Compare the effective rotation and loop settings, including removal of optional overrides. Keep the original completion and restart logic.

**Invalidation limit.** Bevy publishes asset events after playback. Observe tracked writes to either asset collection so a same-handle edit takes effect in the current update. This can refresh other paused characters too. The first idle test caught an extra sample after spawning because draining queued events in `PostUpdate` also marks the collection changed. [Idle checks](../../../crates/bevy_voxel_anim/src/animation/paused.rs) start after that drain. Swapping already resident handles without asset writes refreshes only the changed actor. Check asset churn separately if it becomes common.

**Verification method.** [Playback parity](../../../crates/bevy_voxel_anim/src/plugin_tests.rs) forces the reference host through the serial evaluator on every update. Compare particles, bone and skin matrices and expected completion messages. The supervised [H.1 fixture](#97h1-results) requires zero bone loops, guide lookups and changed pose rows during settled pause and the repeated paused reversal. The first cold sample must still build guides. A Vulkan 274-actor pilot passed with a 0.0026 ms median paused playback time.

**[Focused results](../ref/plan_00025_97h1a.csv).** Reuse the H.1 commands, 1080p settings, 12 warm-up and 48 measured frames per steady phase with output under `target/gpu-benchmark/97h1a/`. A is the hash-verified H.1 binary from `1c44a1a`. B is the release test build with H.1A applied, SHA-256 `3C6483C88D8ABDF77D0950A56132655CE1F9A15D228A60B2CDAF6FB220D667E6`. All 13 supervised processes passed both boundaries and recovered. Peak board growth was 999 MiB.

Use cases A0 and A1 as the A/A control. Run A2/B2 then B3/A3 on Vulkan, reversing the order on DX12. Below are midpoints of the two paired run medians in ms, with the worse run p95. The final column is the absolute A/A difference between paused frame medians.

| 1,024 actors | Paused playback A → B | Paused frame A → B | Paused p95 A → B | A/A |
| --- | ---: | ---: | ---: | ---: |
| Vulkan | 0.536 → 0.010 | 3.816 → 3.269 | 4.573 → 3.806 | 0.075 |
| DX12 | 0.554 → 0.011 | 4.226 → 3.480 | 5.209 → 4.248 | 0.021 |

Settled pause dropped from 1,024 evaluations to zero on every detailed frame. Both variants wrote zero pose rows. All playing, blending, cold and partial-view samples still evaluated every actor. Independent playing playback took 0.549 → 0.557 ms on Vulkan and 0.570 → 0.570 ms on DX12. The short series supports carrying paused pose reuse into H.1B, with the wider review reserved for H.1E. Do not attribute the entire DX12 frame difference to playback.

**Checks.** Workspace formatting and locked all-target check passed. Strict renderer Clippy passed with and without `visibility-probe`. `cargo test --locked -p bevy_voxel_anim` passed 286 including integration tests and doctests (132 ignored). `cargo test --locked -p animatrwr --lib` passed 215 (31 ignored). The supervised release runs are separate. Interactive playback remains a user check.

##### 9.7H.1B — Reuse bounds and pose rows

- [x] Cache [posed bounds](../../../crates/bevy_voxel_anim/src/bounds.rs) in model space while the skeleton and bone boxes stay valid. Refresh padding independently on transform, point size, outline or child changes. Preserve the uncullable fallback for unsafe transforms.
- [x] Skip clean rows in [pose staging](../../../crates/bevy_voxel_anim/src/poses.rs). Initialise new and recycled slots and handle table recreation, direct skeleton edits and skinning bypass toggles. Keep the existing uploader. One changed row can still cause Bevy to upload the initialised prefix.
- [x] Compare A alone and A+B for fully paused, mixed and fully playing populations. Count bounds rebuilds, rows compared, rows written and bytes submitted. Check that moving a paused character still moves its bounds and rendered image.

**H.1B results · based on `75f86c6`.** Each rendered root caches its unpadded model-space box. Bone box changes, effective skin matrices and bypass switches invalidate it. Each child independently refreshes its padding after propagation. A singular or sheared transform still removes the culling box. Pose staging checks the slot lease and skeleton change ticks, initialises missing rows and rechecks all rows when bypass changes. Both systems still scan the population.

**[Matched runs](../ref/plan_00025_97h1b.csv).** Reuse the H.1 supervised release commands under `target/gpu-benchmark/97h1b/`. Both builds include the new counters, alternating mixed workload and untimed movement check. A is H.1A alone (`reference.exe`, SHA-256 `728712E449C95B921E49821891CA04564E81C6C121979506298D673913A76548`). B includes H.1B (`66C5BCCF2C5CE5F8B9FBFDA86ED26D0792CB4EAE61A37259855A8E24E33D18A2`). The 274-actor Vulkan pilot and all 12 comparisons passed both boundaries and recovered. Peak board growth was 1,207 MiB.

1,024 actors, 2,142,516 points, 1080p Ultra, one worker. Times below sum the bounds and staging medians, averaged over runs 2 and 3 (ABBA on Vulkan, BAAB on DX12). Runs 0 and 1 are A/A controls. Each steady phase has 12 warm-up frames, 48 timed frames and a separate instrumented replay.

| Population | Bounds rebuilds and row comparisons, each A → B | Rows written, both | Vulkan A → B | DX12 A → B |
| --- | ---: | ---: | ---: | ---: |
| Paused | 1,024 → 0 | 0 | 0.135 → 0.011 ms | 0.147 → 0.011 ms |
| Half paused | 1,024 → 512 | 512 | 0.140 → 0.069 ms | 0.145 → 0.070 ms |
| Independent playback | 1,024 → 1,024 | 1,024 | 0.112 → 0.118 ms | 0.116 → 0.120 ms |

The existing uploader submits zero bytes on settled pause. Both moving workloads dirty the same initialised prefix of 1,114,112 bytes per frame (1,024 × 17 matrices × 64 bytes). This is derived from row writes and the fixed roster, not measured bus traffic. Moving one paused root by 24 units changed the hash of the raw and outlined Ultra samples. Restoring it recovered the original hash. Both positions matched across A and B within each backend.

**Recommendation.** Retain reuse for H.1C. The measured cost for fully active actors was small. Whole-frame medians for independent playback moved from 4.125 to 4.209 ms on Vulkan and 4.569 to 4.554 ms on DX12. Vulkan A/A was 4.208 ms both times. Repeat the broader comparison at H.1E before deciding on parallel work.

**Checks.** Workspace formatting, locked all-target check and strict all-target renderer Clippy with and without `visibility-probe` passed. `cargo test --locked -p bevy_voxel_anim` passed 288 including integration tests and doctests, with 132 ignored. `cargo test --locked -p animatrwr --lib` passed 215, with 31 ignored. Supervised runs are separate from these counts.

##### 9.7H.1C — Separate playback from pose evaluation

- [x] Advance logical clocks, loops, outgoing clips, blend progress and ordered `AnimationFinished` messages once per update, even off camera. Decide separately whether to sample joints and build matrices. Preserve the [public ordering](../../../crates/bevy_voxel_anim/src/schedule.rs) for consumers reading the current pose after `VoxelAnimSet::Animate`.
- [x] Introduce per-character `PoseEvaluationPolicy` with the semantics below. Document when `SkeletonData` can be stale and how a consumer can request a fresh pose. Missing policy and standalone playback preserve current pose availability.
- [x] Track deferred work until a successful sample. On re-entry or policy change, sample the current time and blend directly, including actors that paused or finished off camera. Never replay missed frames or duplicate completion events.

| Policy | When a fresh pose is required |
| --- | --- |
| `Always` (default) | Every pose change, including off camera. Use for gameplay attachments, collisions, debug skeletons, camera fitting and deterministic captures. A valid unchanged paused pose already satisfies this contract. |
| `WhenVisible` | Any relevant camera could see the character inside its padded frustum. Trial this explicitly in the viewer and LAB BENCH. |
| `WhenVisibleOrNearby` | The same camera test or a host-configured proximity radius, including behind the camera. Test separately from the frustum margin. |

**H.1C implementation · based on `81cabb3`.** [Serial playback](../../../crates/bevy_voxel_anim/src/animation.rs) advances the incoming player and outgoing blend before optional sampling. It publishes completions in query order in the same `Animate` set. A deferred or unsuccessful sample remains pending even if the player stops. The first required update samples the current time and blend once. The existing paused fast path still reuses a valid pose.

Use [`PoseEvaluationPolicy`](../../../crates/bevy_voxel_anim/src/components.rs) on the character root. `WhenVisibleOrNearby { radius }` takes world units and includes the boundary. An absent policy, first pose, policy change, invalid radius or uncertain distance keeps evaluation enabled. Set `Always` before `Animate` when a reader needs a fresh pose, including on the completion frame.

**Boundary for H.1D.** The [regressions](../../../crates/bevy_voxel_anim/src/animation/deferred.rs) supply a one-update exclusion and nearest-camera distance directly. The production viewer and standalone playback have no such source yet and retain current poses. H.1D must establish current camera and actor transforms, conservative bounds and layer membership before supplying any exclusion. No camera culling or performance gain is claimed here.

**Checks.** Five new tests cover reverse looping, re-entry during a cross-fade, off-camera completion order in both directions, paused seeks, policy changes, the proximity boundary, uncertain inputs and recovery from missing or invalid assets. `cargo test --locked -p bevy_voxel_anim` passed 293 including integration tests and doctests, with 132 ignored. `cargo test --locked -p animatrwr --lib` passed 215, with 31 ignored. Workspace formatting and locked all-target checks, strict renderer Clippy with and without `visibility-probe`, and `cargo doc --locked --no-deps -p bevy_voxel_anim` passed. Camera and GPU comparisons remain for H.1D–E.

##### 9.7H.1D — Cull animation with conservative bounds

- [x] Reuse the [7A.5 sphere construction](#7a5-results) for early rejection only. For each occupied bone, bound pivot travel across the active clip’s keys and add its largest attached voxel offset. Cover both clips during blends, the bind pose, scale, billboard extent and outline reach. Cache by rig and clip revision. Measure build cost, reuse and memory.
- [x] Test against the union of relevant active cameras, respecting render layers. Keep the precise posed boxes for final render culling. Never reject solely from the actor centre, the previous pose or last frame’s visibility. If bounds, transforms or camera data are uncertain, evaluate.
- [x] Compare 5%, 10% and 15% extra viewport extent per side. Try a wider exit margin to prevent repeated switching at the edge. Consider velocity padding only if needed. A safety margin cannot guarantee correctness after a teleport.
- [x] Resolve scheduling before enabling culling. Animation runs in `Update`, ahead of transform propagation and visibility in `PostUpdate`. Use current actor and camera transforms or force evaluation when freshness cannot be guaranteed. Cover new cameras, abrupt movement, projection changes and view switches on the first affected frame.

**H.1D CPU trial · based on `4bb0f69`.** [Selection](../../../crates/bevy_voxel_anim/src/animation/culling.rs) runs inside `Animate` before playback. The [viewer grid](../../../src/plugins/viewer/stress_test.rs) opts into `WhenVisible` for interactive and timed LAB BENCH. Stick overlays use `Always`. Single view keeps the default for camera fitting and F12. Standalone playback has no camera selector.

The cache uses model and animation IDs plus clip index, so aliases share a radius. Tracked writes to either asset collection clear it. Draws retaining older geometry after hot reload keep evaluating. Include bind points, both clips during a blend and the previous uploaded pose so stale geometry cannot reappear at the edge. Add the actual billboard half diagonal after scaling and five physical pixels for contour reach and sampling.

The [camera test](../../../crates/bevy_voxel_anim/src/animation/culling/views.rs) uses the current root and child transforms and the current camera transform. All matching active 3D cameras must exclude the sphere. Parent hierarchies above the root or camera, multiple children, unknown targets, unsupported projections and uncertain resize frames keep evaluating. Opt-in hosts must finish moving cameras and characters before `Animate`. The viewer orders its orbit retargeting accordingly. Keep final posed-box culling in `PostUpdate`.

**[Margin replay](../../../crates/bevy_voxel_anim/src/animation/culling/tests/sweep.rs).** With `RWR_DIR` pointing to the game and `RWR_POSE_ROSTER` to the checked list of 274 vanilla model filenames (locally `target/cpu-poses/e694bb8/roster.txt`), run `cargo test --release --locked -p bevy_voxel_anim --lib animation::culling::tests::sweep::margins -- --ignored --exact --nocapture --test-threads=1`. The CPU fixture pans a 1080p partial grid over 97 updates at 60 Hz with a 12-unit alternating wobble. The independent reference projects each always-evaluated point with billboard and contour padding. All four policies matched the reference skin matrices for all 18,490 potentially visible character-frames in three release repeats.

| Re-entry / exit margin per side | Deferred out of 26,578 | State changes after initial selection |
| --- | ---: | ---: |
| 5% / 5% | 5,804 | 436 |
| 15% / 15% | 4,411 | 340 |
| 10% / 10% | 5,014 | 379 |
| **5% / 10%** | **5,369** | **157** |

**H.1D margin selection approved for H.1E.** Resume sampling within 5% of the viewport and stop beyond 10%. This deferred 20.2% of samples while reducing switching by 64% against fixed 5%. Leave velocity padding for evidence of missed entries. Each run built 274 radii and reused them 26,304 times. The sum of cold builds ranged from 2.49 to 3.34 ms across the 12 trials. The map had capacity for 448 entries, about 24.5 KiB of key and value payload at capacity excluding hashing and allocator overhead. Watch first-use cost when changing clips. These are CPU checks. H.1E must establish actual frame savings and image parity.

**Verification.** Formatting, workspace all-target check, renderer Rustdoc and strict renderer Clippy with and without `visibility-probe` passed. Locked renderer tests passed 297 including integration tests and doctests, with 133 ignored. The margin test ran separately. App library tests passed 216 with 31 ignored. Strict app Clippy still flags existing code in catalogue discovery, Photographrwr, viewer tests, examples and submission checks, including `map_unwrap_or`, empty assertions, midpoint arithmetic, constant chunks and unfulfilled expectations. No lint settings changed. Interactive review remains open.

##### 9.7H.1E — Verify and review before H.2

- [x] Compare with always-evaluated serial playback at matched times. Exercise limb-only and outline-only entry, fast pans, teleports, disjoint cameras, F12, paused scrubbing, clip switches, off-camera finishes and re-entry during a blend. Require correct first-visible-frame poses, bounds and images, plus identical clock state and event order throughout.
- [x] Repeat the [H.1 matrix](#97h1-results) under supervision on Vulkan and DX12. Add a mostly off-camera case and alternate baseline and candidate order. Record total, logically advanced, evaluated, reused, culled and drawn actors separately. Include selection cost, cache misses, extraction, GPU waits, whole-frame median and p95. Keep fixture conversion separate.
- [x] Review correctness, repeated baseline variation and all-visible regressions. Defer the LAB BENCH policy decision to H.2. Document the selected policies, margins and any fallback costs.

**Review H.1E — Approved.** Keep paused pose, bounds and upload reuse. Retain conservative visibility selection as an opt-in plugin policy. Proceed to H.2.

**H.1E verification on `923e8bd` with test instrumentation.**

- [x] Check F12 independently. Build `cargo test --release --locked -p animatrwr --lib --no-run`. Run [the two photo tests](../../../src/plugins/viewer/photo.rs) under the [G.4 capture protocol](#97g4--production-verification) using ordinary Ultra defaults. On Vulkan and DX12, `f12_standard_reference` matched the [approved 320 × 240 decoded RGBA hash](#96c--verify-capture-and-export) and `f12_preserves_moving_pose_during_compute_rasterisation` passed. All four processes passed both memory boundaries and recovery. F12 freezes a single-view pose and does not opt into grid deferral.

- [x] Run [the re-entry test](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/playback/parity.rs) as in H.1 with `RWR_VIEW_WIDTH=320` and test suffix `playback::parity::reentry`. All 44 comparisons matched within backend across 11 updates, two cameras and two APIs. Hash raw and outlined samples before advancing another frame. Compare particles, matrices and the child box whenever a fresh pose is required. Check both clocks and finish messages even outside the view. The [serial event tests](../../../crates/bevy_voxel_anim/src/animation/deferred.rs) also check simultaneous finish order.
- The tip approaches from the left after an off-camera paused seek. At x = −10.2 the main square is just outside. At −9.98 the extended tip enters ahead of the base. Standard contours need an on-screen seed. The [plane test](../../../crates/bevy_voxel_anim/src/animation/culling/tests.rs) checks the outline-only guard separately with hysteresis disabled. Earlier Vulkan pilots caught a pending spawn overwriting the second anchor position and an incorrect expectation that translating an unchanged paused actor would dirty its pose. Both recovered. The corrected replay resumes the clock during the pan.

**Paired protocol.** Repeat the [H.1 command](#97h1-results) under `target/gpu-benchmark/97h1e/` with `RWR_POSE_PAIRS=1`. Renderer test binary SHA-256 `865D3F339DD5AEA680C7E2CD3F1D6A9FC91FE0F8F6956728A59340158EE3E60F`. Each vanilla process rewinds the same roster in place. Run Always twice for A/A variation, then four A/B pairs in AB, BA, AB, BA order. Both arms include paused pose and bounds reuse. A sets `Always` explicitly to preserve query order. B changes only the value to `WhenVisible`. Neither arm changes scheduler or worker count. Repeat full, partial and off-centre views at 274, 512 and 1,024. The off-centre camera uses 18% distance and shifts by `(430, 0, -430) × grid scale`. Synthetic adapters overwrite poses after playback, so keep those as separate controls.

Use uninstrumented per-actor loops for timings and replay each sequence with counters. Frame time measures `app.update()` as in H.1, with the final GPU drain reported separately. Count a running player or live transition as a logical advance. Each actor either evaluates, reuses an unchanged pause or defers evaluation. Submitted actors come independently from the Ultra pass. A padded guard can admit a pose without drawing it.

**Results.** All 14 timing processes passed both boundaries and recovery. Peak board growth reached 1,553 MiB. The 49,824 sampled updates include detailed replays and cold/warm pairs. The first Vulkan 274 log had 6,960 rows, as expected for seven 96-row phases plus 24 switch rows per repetition. The initial external count check omitted one phase. Correcting the check required no rerun. Paused, moved and restored hashes matched across APIs at all three middle sizes and matched [H.1B](../ref/plan_00025_97h1b.csv) wherever a corresponding control existed. Logs stay local. The only fixture change after timing named the cold miss counters instead of indexing them by number.

**Frame time in ms, Always → WhenVisible.** Median of four run medians. Parentheses give the absolute A/A difference and the number of pairs favouring B. Report the worst of four nearest-rank p95s per arm. Counts are B’s median advanced / evaluated / reused / deferred. A evaluated every advancing actor. Both policies had the same draw ranges. Fringe denotes the off-centre view.

| Actors and phase | Counts | Drawn | Vulkan | DX12 | p95 Vulkan / DX12 |
| --- | --- | ---: | --- | --- | --- |
| 50 independent | 50/50/0/0 | 50 | 2.41 → 2.41 (0.05, 2/4) | 2.45 → 2.51 (0.07, 1/4) | 2.88 → 2.88 / 2.95 → 3.03 |
| 274 independent | 274/274/0/0 | 274 | 2.73 → 2.53 (0.51, 2/4) | 2.65 → 3.06 (0.13, 0/4) | 3.28 → 3.45 / 3.61 → 3.81 |
| 274 partial | 274/240/0/34 | 210-212 | 3.07 → 3.15 (0.43, 2/4) | 3.12 → 3.30 (0.55, 0/4) | 4.28 → 3.85 / 4.77 → 4.98 |
| 274 fringe | 274/103/0/171 | 72-76 | 2.89 → 2.87 (0.10, 2/4) | 3.23 → 3.19 (0.07, 2/4) | 3.61 → 3.53 / 4.18 → 4.35 |
| 512 independent | 512/512/0/0 | 512 | 3.17 → 3.38 (0.20, 0/4) | 3.53 → 3.45 (0.31, 2/4) | 4.10 → 3.89 / 4.82 → 4.22 |
| 512 partial | 512/439/0/73 | 377-379 | 3.60 → 3.45 (0.10, 3/4) | 3.67 → 3.59 (0.05, 4/4) | 4.29 → 5.73 / 4.63 → 5.89 |
| 512 fringe | 512/186/0/326 | 123-131 | 3.45 → 2.98 (0.31, 4/4) | 3.61 → 3.45 (0.11, 4/4) | 4.35 → 3.75 / 4.80 → 4.78 |
| 1024 sync | 1024/1024/0/0 | 1024 | 3.93 → 4.22 (0.62, 0/4) | 4.50 → 4.69 (0.29, 1/4) | 5.20 → 5.35 / 5.43 → 5.43 |
| 1024 independent | 1024/1024/0/0 | 1024 | 4.13 → 4.13 (0.55, 1/4) | 4.59 → 4.73 (0.10, 1/4) | 5.34 → 5.48 / 5.36 → 5.44 |
| 1024 pause | 0/0/1024/0 | 1024 | 2.74 → 2.97 (0.62, 0/4) | 3.23 → 3.44 (0.03, 1/4) | 3.93 → 4.02 / 3.84 → 4.36 |
| 1024 mixed | 512/512/512/0 | 1024 | 3.59 → 3.85 (0.61, 0/4) | 4.16 → 4.30 (0.09, 1/4) | 4.71 → 4.83 / 4.75 → 5.14 |
| 1024 blend | 1024/1024/0/0 | 1024 | 4.45 → 4.64 (0.72, 0/4) | 4.94 → 5.20 (0.08, 1/4) | 5.42 → 5.87 / 5.58 → 5.99 |
| 1024 partial | 1024/840/0/184 | 724-729 | 4.66 → 4.60 (0.29, 3/4) | 5.28 → 5.31 (0.05, 3/4) | 5.64 → 5.46 / 6.62 → 6.25 |
| 1024 fringe | 1024/345/0/679 | 238-243 | 4.35 → 4.05 (0.17, 4/4) | 4.82 → 4.48 (0.06, 4/4) | 5.53 → 4.85 / 6.27 → 5.34 |
| 5000 independent | 5000/5000/0/0 | 5000 | 12.44 → 13.04 (0.15, 1/4) | 12.68 → 13.55 (0.03, 0/4) | 14.98 → 15.45 / 14.81 → 15.82 |

**Cost breakdown in ms.** CPU here sums selection, playback, bounds and pose staging per frame. Selection, extraction and final wait show B on Vulkan / DX12. The 5% entry and 10% exit margins explain some of the gap between evaluated and drawn actors. Clip-wide spheres also cover poses other than the current one.

| Actors and phase | Selection | CPU Vulkan | CPU DX12 | Extraction | Final wait |
| --- | --- | --- | --- | --- | --- |
| 50 independent | 0.010 / 0.010 | 0.039 → 0.046 | 0.039 → 0.046 | 0.053 / 0.055 | 1.421 / 1.295 |
| 274 independent | 0.041 / 0.041 | 0.193 → 0.229 | 0.193 → 0.234 | 0.083 / 0.087 | 1.189 / 1.515 |
| 274 partial | 0.043 / 0.043 | 0.197 → 0.215 | 0.197 → 0.217 | 0.084 / 0.089 | 1.806 / 1.730 |
| 274 fringe | 0.041 / 0.042 | 0.195 → 0.125 | 0.197 → 0.126 | 0.080 / 0.081 | 1.594 / 1.657 |
| 512 independent | 0.074 / 0.071 | 0.351 → 0.421 | 0.373 → 0.418 | 0.117 / 0.117 | 1.656 / 1.611 |
| 512 partial | 0.074 / 0.072 | 0.361 → 0.377 | 0.359 → 0.376 | 0.111 / 0.111 | 1.842 / 1.818 |
| 512 fringe | 0.074 / 0.072 | 0.362 → 0.224 | 0.357 → 0.223 | 0.109 / 0.108 | 1.634 / 1.586 |
| 1024 sync | 0.140 / 0.138 | 0.678 → 0.812 | 0.683 → 0.811 | 0.372 / 0.386 | 1.564 / 1.852 |
| 1024 independent | 0.134 / 0.135 | 0.709 → 0.827 | 0.709 → 0.832 | 0.364 / 0.381 | 1.557 / 1.844 |
| 1024 pause | 0.127 / 0.128 | 0.026 → 0.149 | 0.027 → 0.150 | 0.116 / 0.121 | 1.649 / 1.906 |
| 1024 mixed | 0.134 / 0.134 | 0.382 → 0.510 | 0.385 → 0.507 | 0.369 / 0.387 | 1.559 / 1.844 |
| 1024 blend | 0.183 / 0.185 | 1.116 → 1.280 | 1.123 → 1.288 | 0.371 / 0.390 | 1.564 / 1.845 |
| 1024 partial | 0.139 / 0.140 | 0.704 → 0.720 | 0.712 → 0.723 | 0.362 / 0.382 | 2.156 / 2.392 |
| 1024 fringe | 0.140 / 0.137 | 0.709 → 0.431 | 0.712 → 0.423 | 0.367 / 0.371 | 1.912 / 1.966 |
| 5000 independent | 0.583 / 0.597 | 3.958 → 4.535 | 3.994 → 4.652 | 1.869 / 1.867 | 3.496 / 3.487 |

- **Reuse.** At 1,024 actors both policies reused 1,024 settled pauses and 512 mixed pauses. A cold rotation change sampled all actors, built two transport guides and advanced zero clocks. The warm repeat sampled none. B still spent about 0.13 ms selecting paused actors. First use of each distinct clip cost 2.32–2.99 ms summed across 274 rig bounds during warm-up. Repeating the roster reused the same cache. No measured steady-state radius misses occurred.
- **Sparse views.** B won every off-centre pair at 512 and 1,024 on both APIs. At 274 the CPU saving was real but frame differences were within variation. The partial views saved too few samples to pay for selection reliably. At 512 both partial-view median times improved while the worst p95 rose by more than 1 ms.
- **Full views.** Every full grid paid for selection. At 5,000 independent actors the median penalty exceeded A/A variation on both APIs. Both arms stayed under 16.67 ms p95 for the full 10,515,204-point vanilla roster. Always playback itself took 2.82 / 2.81 ms, enough to justify testing workers.
- **Synthetic controls.** At 10M points spread over 50 actors the frame medians were 5.64 / 5.86 ms and p95s 6.09 / 9.46 ms. At 5,000 they were 14.99 / 15.87 ms and 17.86 / 22.92 ms. Conversion alone took 2.60 / 2.67 ms alongside playback at 2.74 / 2.78 ms. Treat these single runs as diagnostics.

**LAB BENCH decision.** Keep `WhenVisible` with 5% entry and 10% exit margins while testing parallel evaluation. Stick overlays, single view and F12 retain `Always`. Reconsider restoring `Always` for the grid after measuring whether parallel playback changes the benefit of skipping off-camera poses.

**Verification.** All 49,440 vanilla sample rows agreed on submitted counts at matched steps. Detailed rows also matched expected clock advances and rebuilt bounds exactly once per evaluated pose. The remaining 384 rows cover synthetic controls. `cargo fmt --all --check`, locked workspace all-target checks, strict all-target renderer Clippy with and without `visibility-probe`, and renderer Rustdoc passed. Locked tests passed 298 in the renderer including integration tests and doctests, with 134 ignored, and 216 in the app library, with 31 ignored. Supervised cases above ran separately. No interactive viewer run. No production defaults changed.

##### 9.7H.2 — Compare Bevy batches under both policies

**Trial on `9404cf0`.** Use the [threaded fixture](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/playback/batches.rs) only in tests. The serial and worker loops share pause invalidation, visibility deferral, pending-pose recovery and event generation. Start with serial selection and preserve the existing LAB BENCH policy. Compare per-actor work in a separate replay to avoid timing contended counters.

- [x] Verify query-order completions, the installed-roster replay and both cameras before accepting any timings.
- [x] Screen automatic and fixed batches at 1,024 and 5,000 actors. Check neighbouring sizes before choosing the paired candidate.
- [x] Run serial and [Bevy worker playback](../../../crates/bevy_voxel_anim/src/animation/parallel.rs) with both `Always` and `WhenVisible` in the same threaded build. Keep worker count, camera traces, renderer and uploader fixed. Start with serial visibility selection so the first comparison isolates parallel evaluation of the selected poses.
- [x] Compare `par_iter_mut()` automatic batching and fixed chunks starting at 16 actors, with worker-local scratch and ordered completion. Bracket smaller and larger sizes, then narrow around the best range. Isolate shared guides, worker-computed bounds and 64-row upload staging in separate comparisons.
- [x] Repeat full, partial and off-centre grids, including paused and mixed playback. Count evaluated poses separately from clocks advanced and actors drawn. Time selection, evaluation and whole-frame median and p95. Repeat the [H.1E parity checks](#97h1e--verify-and-review-before-h2) and alternate paired runs against A/A variation.
- [x] Compare the worker gain within each policy, then compare the policies at matched worker settings. Review the LAB BENCH default before changing it. If selection dominates, measure parallel selection separately.

**Reproduce H.2.** Build `cargo test --release --locked -p bevy_voxel_anim --features bevy/multi_threaded --lib --no-run`. Use [H.1’s device, environment and supervisor](#97h1-results) with fresh output under `target/gpu-benchmark/97h2/`. Set `RWR_POSE_WORKERS=12`, `RWR_POSE_BATCH=16` for pool initialisation and `RWR_POSE_ROSTER=.agent/plans/ref/plan_00018_pose_roster.txt`. The case-specific variant list controls actual batch size. First executable SHA-256 `BAA03C135122A3144B3F3952C55A03DE2C6C92F3B7171AB51D2AF1B74C46D31A`.

**Correctness.** The threaded `completions_follow_query_order` test and ignored `verify_parallel_playback` passed. The latter matched serial pose, bounds, staging and event traces over 40 updates at 274, 1,000 and 5,000 actors with 69, 250 and 1,250 completions. Repeat H.1E’s `playback::parity::reentry` with `RWR_POSE_VARIANTS=serial,16,auto,8,32,64,128,256,16+guides,16+bounds,16+rows`. All 22 combinations per API matched both cameras at all 11 updates.

**Batch screen.** Use `playback::batches::compare` with `RWR_POSE_CASE=1024` or `5000`, `RWR_POSE_PHASES=independent`, `RWR_POSE_STEPS=24` and the H.1 supervisor. Set `RWR_POSE_VARIANTS` to `serial,16,8,32,64,128,256,auto` followed by its reverse. Narrow with `8,12,16,24,32,48,64` and its reverse after replaying 12, 24 and 48 in both cameras. Both policies run for every variant in alternating order. Warm 12 frames and sample the requested steps. Replay the first four measured updates with counters after another 12 warm-ups. Timings exclude that replay. Compare playback spans across variants. A short screen cannot establish an end-to-end win.

| Independent `WhenVisible`, playback ms | Serial | Auto | 8 | 16 | 32 | 64 | 128 | 256 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1,024 Vulkan | 0.610 | 0.156 | 0.144 | 0.156 | 0.168 | 0.161 | 0.198 | 0.188 |
| 1,024 DX12 | 0.633 | 0.178 | 0.154 | 0.152 | 0.174 | 0.185 | 0.171 | 0.207 |
| 5,000 Vulkan | 2.830 | 0.607 | 0.521 | 0.463 | 0.460 | 0.463 | 0.476 | 0.531 |
| 5,000 DX12 | 2.865 | 0.611 | 0.504 | 0.463 | 0.462 | 0.468 | 0.482 | 0.525 |

Carry **16** forward. In the narrower screen it took 0.139 / 0.156 ms at 1,024 and 0.451 / 0.457 ms at 5,000 on Vulkan / DX12. At 5,000, 8 cost 0.504 / 0.499 ms and 32 took 0.452 / 0.445 ms. No single size won everywhere. Selection alone took 0.597 / 0.606 ms with 5,000 actors in the first screen, so measure parallel selection independently.

**Paired protocol.** The second build adds a test-only parallel selector. SHA-256 `49D6C19B1527DBC1A804188D052B67836F0A9397F68C411F2271AC22E2A07157`. The CPU replay repeated all three digests. Both APIs repeated the two-camera replay with `serial,16,16+guides,16+bounds,16+rows,16+select`. Use the same executable within each paired series. The guide counter correction below applies to the auxiliary and sparse stress runs.

| Trial | Variants and order | Phases and steps |
| --- | --- | --- |
| Main | `serial,serial,serial,16,16,serial,serial,16,16,serial` | `independent` at all counts, plus `partial,fringe,pause,mixed` at 274, 512 and 1,024. Add `blend,sync` at 1,024. Use 36 steps at 1,024 and 5,000, otherwise 32. |
| Other work | `16,16+guides,16+bounds,16+rows` and its reverse | `independent,pause,switch` at 1,024 and `independent` at 5,000. Use 24 steps. Switch uses H.1’s 12 cold/warm pairs. |
| Selection | Main order with `16` as the control and `16+select` as the candidate | `independent,fringe` at 274 and 1,024, `independent` at 5,000. Use 32 steps. |

Set the phase list in `RWR_POSE_PHASES`. Run each row on both APIs. `+guides` shares a live guide directory. `+bounds` computes posed centres in workers and pads each child after propagation. `+rows` uses 64-row parallel staging with the same GPU buffer. `+select` also runs conservative selection in 16-actor batches. Workers only read the clip cache. On any missing key, rerun selection serially that frame to populate the cache before advancing playback. Compare steady-state timings separately from that extra cold pass.

**Matched frames.** All 10 main processes completed 28,640 steps including counter replays. Within each policy, serial and worker runs matched every submitted count and the four replayed counts for clock advances, evaluations, deferrals and reuse. For the independent, partial and fringe phases all clocks advanced and the draw ranges matched [H.1E](#97h1e--verify-and-review-before-h2). Mixed playback advanced half, while paused playback reused every pose. Both still submitted the full grid.

**Frame time in ms with serial selection.** Each row shows `WhenVisible` serial → batch 16. Parentheses give the A/A median difference and pairs favouring workers. The p95 column gives worst serial/worker p95 per API. The final column compares worker medians under `Always`. Read API pairs Vulkan then DX12. A small median change within A/A variation is inconclusive.

| Actors and phase | Evaluated | Vulkan | DX12 | p95 Vulkan · DX12 | Always workers |
| --- | ---: | ---: | ---: | --- | --- |
| 50 independent | 50 | 2.89 → 3.04 (0.34, 0/4) | 3.02 → 3.19 (0.01, 2/4) | 3.54/3.51 · 3.75/4.34 | 3.10 / 3.35 |
| 274 independent | 274 | 3.21 → 2.88 (0.34, 3/4) | 3.50 → 3.50 (0.11, 2/4) | 4.49/3.99 · 4.44/4.38 | 3.13 / 3.28 |
| 274 fringe | 103 | 2.98 → 3.17 (0.98, 2/4) | 3.60 → 3.73 (0.34, 1/4) | 4.17/3.82 · 4.62/4.72 | 3.25 / 3.76 |
| 274 partial | 240 | 3.68 → 3.41 (0.63, 4/4) | 3.88 → 3.79 (0.20, 3/4) | 5.58/4.24 · 5.75/5.00 | 3.48 / 3.77 |
| 274 pause | 0 | 2.60 → 3.24 (0.64, 1/4) | 3.25 → 3.18 (0.02, 2/4) | 3.33/3.82 · 4.01/3.90 | 3.09 / 3.22 |
| 274 mixed | 137 | 2.86 → 3.07 (0.39, 1/4) | 3.39 → 3.27 (0.21, 3/4) | 3.57/3.72 · 4.27/4.53 | 3.30 / 3.30 |
| 512 independent | 512 | 3.82 → 3.57 (0.27, 4/4) | 4.15 → 3.79 (0.09, 4/4) | 4.60/4.33 · 4.96/4.53 | 3.63 / 3.87 |
| 512 fringe | 186 | 3.37 → 3.23 (0.07, 3/4) | 4.19 → 4.07 (0.08, 4/4) | 4.62/4.01 · 5.27/5.21 | 3.63 / 4.12 |
| 512 partial | 439 | 4.00 → 3.80 (0.17, 3/4) | 4.16 → 4.08 (0.52, 3/4) | 4.83/4.56 · 5.33/5.84 | 3.79 / 4.14 |
| 512 pause | 0 | 3.37 → 3.26 (0.23, 3/4) | 3.41 → 3.52 (0.25, 1/4) | 4.24/4.15 · 4.17/4.21 | 3.50 / 3.40 |
| 512 mixed | 256 | 3.64 → 3.50 (0.11, 4/4) | 3.80 → 3.69 (0.23, 3/4) | 4.57/4.10 · 4.56/4.48 | 3.50 / 3.64 |
| 1024 independent | 1024 | 4.48 → 3.91 (0.05, 4/4) | 5.25 → 5.04 (0.51, 4/4) | 5.45/5.01 · 6.81/6.58 | 4.30 / 4.65 |
| 1024 fringe | 345 | 4.57 → 4.36 (0.43, 3/4) | 4.98 → 4.87 (0.28, 3/4) | 5.50/5.56 · 6.21/5.85 | 4.47 / 5.02 |
| 1024 partial | 840 | 5.24 → 4.90 (0.17, 4/4) | 6.07 → 5.98 (0.20, 4/4) | 6.31/6.06 · 7.94/7.23 | 4.84 / 5.65 |
| 1024 sync | 1024 | 4.33 → 4.26 (0.21, 2/4) | 5.36 → 4.80 (0.20, 4/4) | 5.33/5.22 · 6.50/6.09 | 4.04 / 4.76 |
| 1024 pause | 0 | 3.29 → 3.19 (0.26, 3/4) | 3.93 → 3.88 (0.20, 4/4) | 4.07/4.42 · 4.71/4.67 | 3.12 / 3.74 |
| 1024 mixed | 512 | 4.08 → 3.85 (0.10, 3/4) | 4.84 → 4.77 (0.03, 2/4) | 5.67/4.86 · 5.54/5.66 | 3.75 / 4.45 |
| 1024 blend | 1024 | 4.79 → 4.39 (0.07, 3/4) | 5.52 → 4.97 (0.08, 4/4) | 6.02/5.81 · 6.89/6.01 | 4.13 / 4.80 |
| 5000 independent | 5000 | 13.80 → 11.63 (0.34, 4/4) | 14.17 → 12.27 (0.20, 4/4) | 15.45/12.90 · 15.98/13.20 | 10.98 / 11.30 |

**What moved.** With 5,000 independent actors and `WhenVisible`, playback fell from 2.854 / 2.845 ms to 0.458 / 0.462 ms, but serial staging rose from 0.413 / 0.443 ms to 1.132 / 1.130 ms. At 512, playback fell from 0.300 / 0.304 ms to 0.082 / 0.085 ms. At 50, both implementations spent about 0.03 ms in playback. Under `Always`, 5,000 independent actors improved from 13.24 / 13.59 ms to 10.98 / 11.30 ms per frame, winning all eight pairs. No single crossover follows from these points.

**Parallel selection.** Keep pose batches at 16 and change only the selector. Compare under `WhenVisible`. With 5,000 independent actors, selection fell from 0.601 / 0.602 ms to 0.189 / 0.196 ms. Frames improved in all eight pairs from 11.90 / 12.33 ms to 11.11 / 11.46 ms, beyond A/A differences of 0.20 / 0.05 ms. Worst p95 fell from 13.52 / 14.06 ms to 12.25 / 12.76 ms. At 1,024 selection roughly halved, but the frame results varied. At 274 the saving was about 0.01 ms. Even a trivial `Always` check costs worker dispatch, so avoid parallelising it.

**Other work, one variable at a time.** The initial DX12 1,024 trial stopped at the cold-guide assertion. The shared guide prototype built guides without incrementing the profiler’s build counter. Memory recovered and the failed series was discarded. We added the same lookup and build instrumentation as the local path, kept the assertion, repeated both camera checks and reran both APIs. Executable SHA-256 `F26BECB48D45F25239E53D5E2776B09EDCD47710EB3C951B7693B22F7ECB1880`. These are exploratory, two repetitions per arm. Do not add the savings together.

| Batch 16, WhenVisible | Vulkan | DX12 |
| --- | ---: | ---: |
| 1,024 cold guide builds per switch, local → shared | 15 → 2 | 14.25 → 2 |
| 1,024 cold playback, detailed ms | 0.428 → 0.267 | 0.386 → 0.274 |
| 5,000 frame, local → shared guides, ms | 11.68 → 11.59 | 12.08 → 12.16 |
| 5,000 frame, serial → worker centres, ms | 11.68 → 11.08 | 12.08 → 11.58 |
| 5,000 staging, serial → 64-row chunks, ms | 1.097 → 0.156 | 1.103 → 0.167 |
| 5,000 frame, serial → 64-row staging, ms | 11.68 → 11.26 | 12.08 → 11.53 |

The fractional build count summarises the two run medians. Sharing reduced duplicate cold work but showed no consistent steady-state gain. With 1,024 paused actors, staging rose from 0.002 ms to 0.038 / 0.040 ms because the trial still visits the rows. The worker bounds trial also repads stationary children. Preserve the clean-pose fast paths before adopting either. Keep changes to guide lifetime separate.

**Sparse stress case.** Recheck 5,000 actors with `RWR_POSE_PHASES=fringe`, 24 steps and `RWR_POSE_VARIANTS=serial,serial,serial,16,16+select,16+select,16,serial,16,serial,16+select,16+select,serial,16`. All 5,000 clocks advanced. About 1,100 actors reached the draw and 1,624 needed fresh poses with `WhenVisible`. Each comparison used the same four repetitions per arm after the serial A/A pair.

| 5,000 off-centre, median ms (worst p95) | Vulkan | DX12 |
| --- | ---: | ---: |
| Always, serial | 11.52 (13.73) | 12.49 (14.45) |
| Always, worker playback | 8.76 (9.96) | 9.85 (11.51) |
| WhenVisible, serial | 8.91 (11.45) | 9.96 (11.73) |
| WhenVisible, worker playback | 8.21 (11.41) | 9.55 (10.93) |
| WhenVisible, worker selection and playback | 7.53 (10.01) | 9.11 (10.26) |

**Verification.** All 30 accepted timing processes completed 47,584 logged steps including counter replays. Maximum measured growth was 1,527 MiB. Eight supervised camera replays and four F12 checks passed. On Vulkan and DX12, Standard F12 matched the [H.1E reference](#97h1e--verify-and-review-before-h2) and the moving capture preserved its pose. These F12 checks use the ordinary app build. The threaded fixture checks both cameras separately.

`cargo fmt --all --check`, locked all-target workspace check, strict all-target renderer Clippy (default, `visibility-probe` and `bevy/multi_threaded`) and renderer documentation passed. Default renderer tests passed 299 with 135 ignored. App library tests passed 216 with 31 ignored. The threaded release renderer repeated 280 unit tests with 135 ignored. The supervised cases above ran separately. No interactive viewer runs.

**Review H.2 proposal.** Keep serial playback for the current 274-actor LAB BENCH. Retain its `WhenVisible` policy through review. The large sparse case supports keeping the plugin option, but offers no proof of a gain on the ordinary grid. Carry 16-actor playback batches forward as the Bevy reference for H.3. Compare parallel selection separately on large opt-in populations. Recheck combined worker bounds and staging before promotion. Keep the crossover open for H.5, bracketing 512 evaluated poses and testing both directions. No worker path is active in production.

##### 9.7H.3 — Contiguous batches on Bevy’s compute pool

Use `05c026d` as the H.2 reference. Defer Rayon and keep one Bevy pool with 12 compute workers. Determine whether keeping the freshly sampled matrix data local saves enough to cover gathering and scheduling. Keep the experiments test-only.

- [x] **A · Gather.** Compare 16-actor ECS batches with contiguous batches of borrowed actor records. Include gathering, dispatch, writes through the component borrows and ordered completion. Measure the gather separately.
- [x] **B · Combine.** Build model-space bounds and write the assigned GPU pose row in the playback task. Keep child padding after transform propagation. Compare against worker bounds followed by separate parallel staging in 64-row chunks.
- [x] **C · Verify.** Compare serial poses, completions, bounds and matrix bytes across mixed rigs, control changes and both cameras. Check paused rows, changed leases and bypass. Keep the normal upload path available for edits after playback.
- [x] **D · Review.** Alternate matched runs under both policies on Vulkan and DX12. Check whole-frame median and p95 against A/A variation, including sparse and paused work. Review before any production scheduling change.

**Protocol.** Rebuild [H.2’s supervised fixture](#97h2--compare-bevy-batches-under-both-policies) with the same feature, worker, camera and budget settings. Use fresh output under `target/gpu-benchmark/97h3/`. Keep visibility selection serial in both policies. A frame ends after the GPU wait. Compare the same executable within each series. Keep per-actor counters in the separate four-step replay.

| `RWR_POSE_VARIANTS` entry | Playback | Model-space bounds | Pose table |
| --- | --- | --- | --- |
| `16` | H.2 ECS query workers | Serial | Serial |
| `16+gather` | [Contiguous descriptors](../../../crates/bevy_voxel_anim/src/animation/parallel/contiguous.rs) | Serial | Serial |
| `16+split` | ECS query workers | Same worker as playback | Separate 64-row parallel pass |
| `16+fused` | Contiguous descriptors | Same worker as playback | Directly in the same worker |

Gathering collects borrowed ECS records each update. Only the descriptors are contiguous. Each job updates its original character through exclusive component borrows. The fused trial also takes the character’s leased destination from a list of disjoint mutable matrix rows. Empty slots stay untouched. Worker tasks join before the main thread marks the asset modified and emits completion events in query order. Padding still uses propagated child transforms and the active outline settings. Both worker bounds variants skip clean children.

The gather timer includes table preparation and lease mapping where applicable. The commit timer includes freeing the descriptors, marking the asset and publishing events. Pose writes happen inside the worker span. A zero separate upload span means staging is included in playback. Device transfers still occur on modified frames. This trial requires rendered actors with slots and no later pose edits. Any adoption would need to handle slotless actors and consumers changing poses between Animate and UploadMaterials.

**Parity.** SHA-256 `663CD7255F329F6B81D8F0D9AB882135E0B894FEC271EB103A51D9CC4095D993`. The threaded release suite passed 281 tests with 135 ignored, including a new slot-recycling, bypass and asset-change test. Run the ignored `rotation::pose_controls::bounds_trial::parity::verify_parallel_playback` separately. At 274, 1,000 and 5,000 actors all 40 frames matched serial poses, clocks, transitions, bounds, staged matrix bytes and ordered events, with 69, 250 and 1,250 completions.

Run `playback::parity::reentry` with `RWR_POSE_VARIANTS=serial,16,16+gather,16+split,16+fused,64+fused,128+fused`. The first Vulkan run matched its serial control but I set the timing width of 1,920 px, so its image hashes differed from H.2. After clean recovery, repeating at H.1E’s reference width of **320 px** matched all 11 saved hash pairs on Vulkan and DX12. All 14 variant and policy combinations per API matched the two-camera replay.

**5,000-actor screen.** Use `playback::batches::compare` at 1,920 × 1,080 with `RWR_POSE_CASE=5000`, `RWR_POSE_PHASES=independent`, `RWR_POSE_STEPS=24` and variants `16,16+gather,16+split,16+fused,64+fused,128+fused` followed by their reverse. Two runs per arm, both policies, 12 workers. Times below are medians in ms for `WhenVisible`, Vulkan / DX12.

| Variant | Gather | Finalise | Separate staging | Frame |
| --- | ---: | ---: | ---: | ---: |
| 16 | — | Included | 0.906 / 0.764 | 11.10 / 11.46 |
| 16+gather | 0.266 / 0.267 | 0.068 / 0.071 | 0.829 / 0.754 | 11.42 / 11.92 |
| 16+split | — | Included | 0.215 / 0.203 | 9.95 / 10.21 |
| 16+fused | 0.276 / 0.280 | 0.072 / 0.075 | In worker | 10.18 / 10.48 |
| 64+fused | 0.277 / 0.285 | 0.068 / 0.075 | In worker | 10.12 / 10.48 |
| 128+fused | 0.274 / 0.278 | 0.068 / 0.074 | In worker | 10.10 / 10.76 |

At 16, gathering by itself added work. The fused pass avoided separate staging, but gathering alone already cost more than the parallel staging span. Larger chunks did little to change that cost. Keep 16 for the matched comparison to isolate the layout change.

**Paired protocol.** Use `RWR_POSE_VARIANTS=16+split,16+split,16,16+split,16+fused,16+fused,16+split,16,16+split,16,16+fused,16+fused,16,16+split` under both policies. The first two split runs measure A/A variation. Reverse the order within each successive pair of three-arm runs. Use `independent,fringe,pause,mixed` with 32 steps each at 274 and 1,024 actors. Use `independent,fringe,pause` with 28 steps each at 5,000. Compare frames within this build and session, since even the same baseline varies between sessions.

**Paired results.** Selected headless frame medians in ms with the worst of four p95s in parentheses. A/A is the absolute difference between the two initial split runs. The last columns show median paired savings from using split instead of the named arm, with wins out of four. A positive value favours split. Differences inside A/A variation are inconclusive.

| Actors, workload, policy, API | H.2 workers | Split | Fused | A/A | vs H.2 | vs fused |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 274 Full · WhenVisible · Vulkan | 2.46 (3.08) | 2.53 (3.07) | 2.45 (3.08) | 0.13 | -0.086 (1) | -0.092 (1) |
| 274 Full · WhenVisible · DX12 | 3.46 (4.06) | 3.41 (4.36) | 3.48 (4.67) | 0.11 | +0.062 (2) | +0.027 (3) |
| 1,024 Full · WhenVisible · Vulkan | 4.65 (5.35) | 3.93 (4.44) | 3.94 (5.00) | 1.42 | +0.746 (4) | +0.066 (2) |
| 1,024 Full · WhenVisible · DX12 | 4.97 (6.02) | 4.79 (5.30) | 4.92 (5.73) | 0.03 | +0.137 (4) | +0.083 (3) |
| 5,000 Full · WhenVisible · Vulkan | 11.25 (12.07) | 10.20 (11.19) | 10.31 (11.40) | 0.09 | +1.047 (4) | +0.018 (2) |
| 5,000 Full · WhenVisible · DX12 | 11.64 (12.49) | 10.36 (11.50) | 10.51 (11.58) | 0.06 | +1.264 (4) | +0.134 (4) |
| 5,000 Off-centre · WhenVisible · Vulkan | 7.54 (8.34) | 7.60 (10.13) | 7.62 (10.15) | 0.39 | -0.061 (1) | +0.010 (2) |
| 5,000 Off-centre · WhenVisible · DX12 | 8.96 (9.76) | 8.90 (10.05) | 8.90 (9.90) | 0.11 | +0.089 (3) | -0.029 (2) |
| 5,000 Paused · WhenVisible · Vulkan | 7.68 (8.46) | 8.22 (8.91) | 8.10 (8.78) | 0.13 | -0.441 (0) | -0.118 (2) |
| 5,000 Paused · WhenVisible · DX12 | 8.09 (8.77) | 8.23 (8.83) | 8.31 (9.02) | 0.02 | -0.128 (0) | +0.084 (4) |
| 5,000 Full · Always · Vulkan | 10.33 (11.53) | 9.35 (10.51) | 9.35 (10.15) | 0.27 | +0.877 (4) | +0.002 (2) |
| 5,000 Full · Always · DX12 | 10.83 (11.47) | 9.47 (10.35) | 9.61 (10.35) | 0.40 | +1.356 (4) | +0.113 (4) |
| 5,000 Off-centre · Always · Vulkan | 8.17 (9.42) | 7.25 (8.56) | 7.51 (9.05) | 0.28 | +1.011 (4) | +0.100 (3) |
| 5,000 Off-centre · Always · DX12 | 9.76 (11.61) | 8.52 (9.32) | 8.64 (9.56) | 0.26 | +1.206 (4) | +0.120 (4) |

**Interpretation.** The clearest win is computing model-space bounds during playback, then staging in a separate task pass for a large, actively changing population. With 5,000 independent `WhenVisible` actors, split reduced the sum of playback, selection, padding and staging spans from 3.03 / 3.09 ms to 1.76 / 1.75 ms. Fused took 1.97 / 1.98 ms. It spent 0.291 / 0.280 ms gathering and 0.070 / 0.080 ms finalising, versus 0.218 / 0.199 ms for the separate staging pass. Vulkan's paired whole-frame difference between split and fused was within A/A variation. DX12 favoured split in every full-grid pair at 5,000.

At 274 actors no approach consistently won. At 1,024 the full Vulkan A/A spread exceeded either gain. Mixed playback also varied by API. At 5,000 off-centre, `WhenVisible` evaluated 1,624 poses and left 3,376 deferred. Frame medians barely changed and the worst p95 rose. When paused, all variants wrote zero matrices. Split still compared all 5,000 rows, taking 0.205 ms on each API, and lost all eight pairs against H.2. Fused still gathered the roster.

**Verification.** Eight supervised timing processes completed 22,848 logged steps including counter replays. Both boundaries and recovery passed. Peak board growth was 2,247 MiB. Within each workload and policy, drawn counts matched at every step. The instrumented replays agreed on clock advances, evaluations, deferrals, reuse and row writes. No interactive or presentation timing.

Formatting, the locked all-target workspace check and strict renderer Clippy passed (default, `visibility-probe` and `bevy/multi_threaded` separately). The default renderer suite passed 281 unit, 15 integration and four doc tests with 135 ignored. The release suite and selected ignored runs are reported separately above.

**H.3 decision.** Take split forward as the large moving workload reference. Keep the ordinary serial LAB BENCH schedule. Defer Rayon and full fusion. Before any adoption, test a cheap clean-row bypass and preserve same-frame edits by systems running after playback. Revisit fusion only with a cheaper way to supply jobs, such as persistent slot-ordered inputs. Keep the crossover decision open for H.5.

##### 9.7H.3E — Skip unchanged staging rows

Use the accepted [split worker approach](#97h3--contiguous-batches-on-bevys-compute-pool) from `3665bb3`. Keep the trial in tests, with no changes to the GPU buffer format or production scheduling.

- [x] **Guard.** Check for changed leases, pose data, buffer growth or recreation and skinning bypass changes at upload time. Skip worker dispatch when the entire table is clean.
- [x] **Mask.** Compare a 64-bit dirty mask per 64-row chunk. Dispatch only affected chunks and compare only marked rows. Check sparse changes as well as fully moving and paused scenes.
- [x] **Correctness.** Verify holes, recycled leases, late edits between playback and upload, unchanged matrix bytes, bypass toggles, buffer recreation, mixed-rig replay and both cameras.
- [x] **Timing.** Use the split pass as the control with A/A and alternating trials. Check actual comparisons and writes outside the timed samples. Review frame medians and p95 on both APIs before recommending a policy.

**Implementation.** Compare `16+split` against `16+guard` and `16+mask` in [the test-only uploader](../../../crates/bevy_voxel_anim/src/poses/staging.rs). All three retain worker-computed bounds and a separate upload system. A changed lease always updates the owner map. A new or grown table, bypass toggle or change of trial mode requires a complete pass. A missing buffer invalidates the previous state.

- Guard stops if no leases changed and either skinning is bypassed or Bevy finds no changed skeletons. One edit is sufficient to trigger the original staging pass.
- Mask walks the changed leases and skeletons, setting a bit for each affected slot. Tasks receive disjoint slices for nonempty groups of 64 and only visit the set bits. The mask payload is 632 bytes at 5,000 allocated rows and at most 8 KiB for 65,536 slots.
- Both approaches still inspect Bevy change ticks. A flagged row can compare equal and cause no write. Modifying one row still marks the whole initialised shader buffer prefix for upload. This experiment measures CPU staging, with GPU transfer policy held fixed.

**Correctness.** Repeat [H.3’s test build, supervised runs and hardware](#97h3--contiguous-batches-on-bevys-compute-pool) in `target/gpu-benchmark/97h3e/`. SHA-256 `7410499600DA302F0961B0D3448398A06A9F0D385C3850B044DE0E406CCAEA0A`. Formatting, all-target workspace check and strict renderer Clippy passed with default features, `visibility-probe` and `bevy/multi_threaded` checked separately for Clippy. The default renderer passed 283 unit, 15 integration and four doc tests with 135 ignored. Threaded release repeated the 283 unit tests with 135 ignored.

Both filters restored a recreated pose buffer, handled a slot reassigned to an unchanged skeleton, and caught same-frame edits to rows 63, 64 and 129 after Animate. The separate ignored 40-update mixed-rig replay matched the H.3 digests at 274, 1,000 and 5,000 actors. With `RWR_POSE_VARIANTS=16+split,16+guard,16+mask`, all six policy and variant combinations matched the two-camera check on Vulkan and DX12 at width 320. All 11 pairs of sample hashes matched the H.2 references.

**Reproduce timings.** Set `RWR_VIEW_WIDTH=1920`, `RWR_POSE_VARIANTS=16+split,16+split,16+split,16+guard,16+mask,16+mask,16+guard,16+split,16+guard,16+split,16+mask,16+mask,16+split,16+guard`, `RWR_POSE_PHASES=independent,pause,sparse,mixed,fringe`. Run H.3’s `playback::batches::compare` at 274 actors with 32 steps and 5,000 actors with 24. Keep the same 12 workers, 16-actor batches, 64-row staging pass, 12 warmups, two initial split runs for A/A and four alternating three-way trials per policy. Sparse plays every 256th actor. Keep the four-step instrumented replay out of the timings.

**Measured results.** The four timing processes completed 17,920 logged steps including counter replays. Both timing boundaries and recovery passed in every process, with at most 2,184 MiB of adapter growth. All arms matched the drawn count per frame and the instrumented counts for clock advances, evaluations, deferrals, reuse and writes under each policy. The two camera runs were separate. No interactive measurements.

Selected `WhenVisible` results below. The two grouped columns are in split / guard / mask order. CPU staging is in µs. Headless frame medians are in ms with the worst of four p95s in parentheses. A/A is the absolute difference between the first two split medians in ms.

| Actors, phase and API | Rows compared | Staging µs | Split ms | Guard ms | Mask ms | A/A ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 274 Full · Vulkan | 274 / 274 / 274 | 13.5 / 13.2 / 13.7 | 2.39 (2.83) | 2.40 (3.18) | 2.35 (2.81) | 0.14 |
| 274 Full · DX12 | 274 / 274 / 274 | 15.2 / 15.2 / 14.4 | 3.63 (4.23) | 3.54 (4.63) | 3.43 (4.13) | 0.25 |
| 274 Paused · Vulkan | 274 / 0/0 | 16.2 / 0.7 / 0.8 | 2.32 (2.74) | 2.38 (2.85) | 2.34 (2.89) | 0.11 |
| 274 Paused · DX12 | 274 / 0/0 | 22.7 / 1.0 / 0.8 | 3.36 (4.20) | 3.50 (4.42) | 3.23 (3.94) | 0.12 |
| 274 Sparse · Vulkan | 274 / 274 / 2 | 17.4 / 16.2 / 5.7 | 2.37 (2.97) | 2.36 (3.22) | 2.30 (2.69) | 0.09 |
| 274 Sparse · DX12 | 274 / 274 / 2 | 22.6 / 23.2 / 5.8 | 3.47 (4.24) | 3.47 (4.39) | 3.21 (4.53) | 0.14 |
| 5,000 Full · Vulkan | 5,000 / 5,000 / 5,000 | 214.9 / 199.6 / 221.0 | 10.07 (11.17) | 10.01 (10.60) | 9.93 (10.80) | 0.24 |
| 5,000 Full · DX12 | 5,000 / 5,000 / 5,000 | 193.9 / 194.1 / 194.1 | 10.08 (10.91) | 10.18 (10.84) | 10.05 (10.73) | 0.09 |
| 5,000 Paused · Vulkan | 5,000 / 0/0 | 194.8 / 4.8 / 5.4 | 7.90 (8.31) | 7.49 (8.12) | 7.56 (8.13) | 0.08 |
| 5,000 Paused · DX12 | 5,000 / 0/0 | 182.6 / 4.9 / 5.1 | 7.98 (8.61) | 7.85 (8.53) | 7.65 (8.22) | 0.13 |
| 5,000 Sparse · Vulkan | 5,000 / 5,000 / 20 | 181.8 / 161.7 / 18.6 | 9.05 (9.95) | 8.94 (9.63) | 8.78 (9.25) | 0.09 |
| 5,000 Sparse · DX12 | 5,000 / 5,000 / 20 | 182.8 / 192.6 / 17.6 | 9.26 (10.00) | 9.52 (10.28) | 8.87 (9.65) | 0.29 |
| 5,000 Mixed · Vulkan | 5,000 / 5,000 / 2,500 | 191.1 / 188.3 / 128.1 | 9.61 (10.24) | 9.48 (10.32) | 9.40 (10.20) | 0.61 |
| 5,000 Mixed · DX12 | 5,000 / 5,000 / 2,500 | 187.5 / 188.5 / 106.5 | 9.69 (10.60) | 9.82 (10.71) | 9.61 (10.35) | 0.86 |
| 5,000 Off-centre · Vulkan | 5,000 / 5,000 / 1,624 | 196.4 / 174.2 / 92.1 | 7.95 (10.13) | 7.44 (8.31) | 7.51 (9.21) | 0.45 |
| 5,000 Off-centre · DX12 | 5,000 / 5,000 / 1,624 | 182.9 / 184.2 / 66.1 | 8.53 (9.77) | 8.54 (9.52) | 8.16 (9.62) | 0.24 |

**Interpretation.** At 5,000 actors the mask beat split in all eight `WhenVisible` pairs when paused and all eight with 20 playing. Median paired savings were 0.363 / 0.335 ms paused and 0.252 / 0.344 ms sparse on Vulkan / DX12. The guard also won all eight paused pairs but one edit triggered 5,000 comparisons. In the off-centre view the mask compared just 1,624 rows. The frame change there exceeded A/A only on DX12. The mixed grid saved staging work but whole-frame differences were within A/A. At 274 actors the absolute staging savings were small and frame results varied.

**Dense trade-off.** The fully moving `WhenVisible` frame changes were inside A/A. Under `Always`, however, the fully moving 5,000-actor Vulkan mask lost three of four pairs. Median paired cost rose 0.169 ms against 0.10 ms A/A and the worst p95 rose from 9.82 to 10.24 ms. Staging alone increased from 209 to 225 µs, too little to explain the entire difference. On DX12 the paired difference of 0.107 ms was within 0.24 ms A/A. The mask still won all eight sparse `Always` pairs. Do not extrapolate one timing series to every workload.

**H.3E decision.** Carry the mask forward for large, partially changing populations. Keep the guard as a simpler dense control and repeat the Vulkan `Always` case before choosing a dense shortcut. Avoid a hard-coded switching threshold from these samples. Production remains serial and no renderer dependency or GPU format changed.

##### 9.7H.5 — When to use workers

**H.4 deferred by agreement.** H.3E playback including model-space bounds took 63–69 µs at 274 independent actors and 0.546–0.569 ms at 5,000 under `WhenVisible`. Reconsider explicit cross-character SIMD if arithmetic dominates again. Keep Rayon deferred.

- [x] **A** Compare production serial and `16+mask` in the same threaded release build. Repeat dense Vulkan `Always` with the guard control.
- [x] **B** Bracket a repeatable crossover at 50, 274, 512, 1,024 and 5,000 actors on both APIs. Check actual evaluations against roster size across full, mixed, sparse, paused and off-centre work.
- [x] **C** Where justified, vary demand up and down. Compare switching on evaluated poses with population-based switching and check hysteresis. Include switching costs.
- [x] **D** Check pose, bounds, staging, event and image parity. Report worst p95 and stop at Review H before promotion.

**Protocol.** Base `1d1757b`. Reuse the H.3E executable and supervisor settings under `target/gpu-benchmark/97h5/`. Two-camera parity at 320 px matched all 11 H.3E hash pairs on Vulkan and DX12 for serial, guard and mask under both policies. At 1,920 × 1,080 use 12 warmups, 24 timed updates, then four counter updates after a fresh warmup. Run `independent,sync,mixed,pause,sparse,fringe` for each arm. Two serial A/A pairs precede four pairs alternating serial and mask (AB BA AB BA). Keep policy order alternating within the process.

**A · Serial against fixed workers.** Median of four run medians in ms with the worst paired-run p95 in parentheses. A/A is the larger absolute difference between the two serial control pairs. Δ is the median of paired differences, so it can differ from subtracting the displayed medians. Wins count faster worker medians out of four. Independent clocks, `WhenVisible`.

| Actors | API | Serial | Workers | A/A | Δ (wins) |
| ---: | --- | ---: | ---: | ---: | ---: |
| 50 | Vulkan | 2.37 (3.54) | 2.49 (3.45) | 0.89 | +0.12 (2) |
| 50 | DX12 | 3.13 (3.86) | 3.03 (3.71) | 0.18 | −0.14 (3) |
| 274 | Vulkan | 3.02 (3.90) | 3.20 (3.81) | 0.95 | +0.11 (2) |
| 274 | DX12 | 3.53 (4.10) | 3.33 (3.97) | 0.30 | −0.19 (4) |
| 512 | Vulkan | 3.68 (4.49) | 3.47 (4.20) | 0.12 | −0.18 (3) |
| 512 | DX12 | 3.98 (4.68) | 3.68 (4.37) | 0.21 | −0.34 (4) |
| 1,024 | Vulkan | 4.28 (4.82) | 4.40 (5.18) | 0.46 | +0.18 (1) |
| 1,024 | DX12 | 5.29 (6.25) | 4.57 (5.42) | 0.55 | −0.72 (4) |
| 5,000 | Vulkan | 13.54 (14.86) | 10.15 (11.20) | 0.84 | −3.43 (4) |
| 5,000 | DX12 | 14.04 (15.41) | 10.53 (11.85) | 0.37 | −3.53 (4) |

All 34,560 timed rows matched submitted counts across arms and all 5,760 detail rows agreed on evaluations, writes, advancing clocks, deferrals and reuse. Both serial and fixed workers met 16.67 ms worst p95 across all six phases at the largest tested tier of 5,000 actors (10,515,204 points). These are supervised headless samples.

At 5,000 under `WhenVisible`, 2,500 moving actors saved 1.81 ms per frame on both APIs. Off-centre, 1,624 evaluated poses saved 1.06 / 1.10 ms even though every clock ran. With just 20 moving, paired costs rose 0.01 / 0.04 ms within noise. The worker CPU spans (playback, selection, bounds and staging) cost 59 / 47 µs extra there. Paused frames cost 84 / 69 µs extra in those spans.

At 5,000 under `Always`, independent clocks improved from 13.20 / 13.24 to 9.45 / 9.85 ms. Even off-centre, fixed workers took 7.66 / 8.59 ms with `Always` against 7.99 / 8.80 ms with `WhenVisible`. Selection can cost more than the evaluations it saves once playback is parallel. At 274 synchronised actors, `WhenVisible` paired changes of +0.36 / −0.20 ms were within 0.80 / 0.31 ms A/A. No case for changing the viewer policy here.

**Dense check.** In the H.5 build use `independent`, 5,000 actors and 32 steps. Repeat the A/A and paired order above with `16+guard` as A and `16+mask` as B. On Vulkan `Always` the mask again lost three pairs. The paired penalty was 0.040 ms within 0.067 ms A/A, with worst p95 up from 10.51 to 10.65 ms. DX12 lost all four with +0.119 ms within 0.362 ms A/A. Under `WhenVisible` the mask lost three pairs on each API, +0.064 / +0.182 ms against 0.012 / 0.043 ms A/A. Staging alone is only part of this. Keep a dense control. H.3E used unfiltered split as its baseline.

Repeating the same dense Vulkan order with `16+split` as A gave +0.086 ms under `Always` (two mask wins, 0.562 ms A/A) and −0.129 ms under `WhenVisible` (three wins, 0.522 ms A/A). The original +0.169 ms penalty did not reproduce beyond variation. This leaves a small dense cost plausible.

**B · Narrow the range.** Repeat A’s order with the H.5 build and 40 timed `independent` updates. Each cell gives the paired worker change in ms, largest A/A gap and wins out of four. Keep each comparison within one build and process.

| Actors | Always · Vulkan | Always · DX12 | WhenVisible · Vulkan | WhenVisible · DX12 |
| ---: | ---: | ---: | ---: | ---: |
| 384 | −0.22 / 0.08 / 3 | −0.25 / 0.08 / 4 | −0.21 / 0.22 / 4 | −0.28 / 0.06 / 4 |
| 512 | −0.30 / 0.30 / 4 | −0.24 / 1.21 / 3 | −0.44 / 0.19 / 4 | −0.10 / 0.05 / 2 |
| 768 | −0.35 / 0.12 / 4 | −0.45 / 0.16 / 4 | −0.44 / 0.16 / 4 | −0.48 / 0.23 / 4 |
| 1,024 | −0.47 / 0.32 / 4 | −0.74 / 0.07 / 4 | −0.64 / 0.18 / 4 | −0.58 / 0.23 / 4 |

The 512 DX12 `WhenVisible` worst p95 rose from 4.64 to 4.95 ms in the repeat. The first series at 1,024 on Vulkan saved 0.50 ms in CPU spans with `WhenVisible` despite a slower median frame. The focused repeat improved both, with worst p95 falling from 5.83 to 5.39 ms. At 768 and 1,024 all 32 focused pairs favoured workers with lower worst p95 in all eight comparisons. **768 is a conservative starting point for sustained moving rosters on this host.** The data do not establish a universal crossover.

**What the trial switches.** The [test system](../../../crates/bevy_voxel_anim/src/animation/parallel.rs) counts changed skeletons per worker. The next update uses their sum as a demand estimate. Newly paused players can need one final sample. External edits can count too. Keeping the same query and change ticks lets either executor update all clocks and preserve event order. Keep bounds beside sampling and use the same [masked staging](../../../crates/bevy_voxel_anim/src/poses/staging.rs) in both modes. A clean mask exits immediately. A full refresh still uses the existing parallel fill. The low-demand arm of this experiment therefore differs from production serial.

**Switching test.** The [ramp](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/playback/batches.rs) holds 1,024 actors in view. Change the number playing every four updates, from zero to 1,024 and back, including 512 → 480 → 544. The 64 updates include the cost of changing executors. Replay all 64 with counters separately. Compare serial, fixed workers (what a 512-actor roster rule selects throughout), a single 512 threshold and entry at 512 with exit below 384. These are test values. H.5A suggested gains at 512 moving actors and inconsistent gains for 274. See the focused middle sizes above.

**C · Demand ramp.** Run `ramp` in the H.5 build. After two serial A/A pairs use S = serial, M = `16+mask`, T = `16+demand512-512`, H = `16+demand512-384`. Order SMTH, HTMS, TSHM, MHST. All four arms match on counts and the schedule repeats exactly. Median (worst p95) in ms.

| Policy and API | Serial | Fixed workers | Single threshold | Two thresholds | A/A |
| --- | ---: | ---: | ---: | ---: | ---: |
| Always · Vulkan | 4.42 (5.21) | 4.03 (4.58) | 4.22 (5.06) | 4.23 (4.96) | 0.31 |
| Always · DX12 | 4.87 (5.88) | 4.32 (5.34) | 4.56 (5.57) | 4.33 (5.66) | 0.19 |
| WhenVisible · Vulkan | 4.51 (5.37) | 4.38 (5.12) | 4.40 (5.46) | 4.26 (4.98) | 0.18 |
| WhenVisible · DX12 | 4.91 (5.82) | 4.52 (5.21) | 4.59 (5.29) | 4.54 (5.40) | 0.26 |

The single threshold switched at zero-based updates 17, 22, 25 and 54. Hysteresis switched at 17 and 58 only. It spent 41 updates on workers against 34. Neither rule established a frame advantage over fixed workers. For example, with 384 changing poses among 1,024, the four CPU spans under `WhenVisible` took 132 / 182 µs with fixed workers against 320 / 335 µs with hysteresis. Fixed workers also avoid running the first sudden burst on one thread.

**Quiet control.** Repeat A’s order at 5,000 actors with `16+mask` against `16+demand512-384` and `pause,sparse`. Serial execution of the masked path saved 30–46 µs across the four CPU spans when paused and 5–18 µs with 20 moving. Only paused DX12 `Always` improved beyond A/A (−0.310 ms against 0.053 ms). Paused Vulkan `WhenVisible` cost 0.188 ms against 0.194 ms A/A. No sparse result cleared A/A.

**D · Correctness.** Rebuild the H.2 release tests with the H.5 fixture. SHA-256 `A4D1CA3D2DDEF47B1A38F673DE3F137ADAC24B701CE25FCA48F68FF6734A5F16`. The threaded renderer suite passed 284 unit tests with 135 ignored. Run the ignored [mixed-rig replay](../../../crates/bevy_voxel_anim/src/rotation/pose_controls/bounds_trial/parity.rs) separately with H.2’s environment. All 40 updates at 274, 1,000 and 5,000 actors matched serial, including 69, 250 and 1,250 ordered completions. Checked transitions, seeks, reverse playback, hot replacements, pose and staged bytes, bounds and guide invalidation on idle workers. The two larger rosters entered, left and re-entered worker mode. The ordinary grid stayed serial.

Repeat `playback::parity::reentry` with `serial,16+mask,16+guard,16+demand1-1,16+demand512-384`. The one-pose threshold exercises the branch in the small scene. Both policies on both APIs agreed with the serial trace and all 11 two-camera sample pairs matched the H.3E hashes, including off-screen completion and re-entry.

**Verification.** `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked` and `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings` passed. Repeat Clippy separately with `--features bevy/multi_threaded` and `--features visibility-probe`. Both passed. `cargo test --locked -p bevy_voxel_anim` passed 284 unit, 15 integration and four doc tests, with 135 ignored. The selected ignored trials above ran separately.

**Evidence.** 29 supervised processes on the H.1 host (RTX 5070 Ti, driver 617.42), 12 Bevy compute workers, 4× MSAA and Ultra HDR. Both builds used the same 4,864 MiB peak, 1,536 MiB overlap and 2,048 MiB reserve. All process recovery checks passed. Maximum sampled board use 3,588 MiB, maximum growth 2,029 MiB. Across the series 51,968 timed and 12,320 counter rows agreed on matched submissions and replay counts. See the per-case `stderr.log` and `result.json` under the local evidence directory. Headless results apply to this hardware and workload. No interactive run.

**Batch sizes approved.** Keep `PLAYBACK_BATCH_SIZE` at 16 actors per worker job and `STAGING_ROWS` at 64 matrix rows per dirty mask. In the [H.2 narrow screen](#97h2--compare-bevy-batches-under-both-policies) 32 saved 12 µs over 16 at 5,000 on DX12 but cost 17 µs at 1,024. H.5 retained 16 throughout. These values are independent. Keep batch sizing fixed and consider a plugin override only if future hosts need one.

**H.5 recommendation.** Keep production serial and LAB BENCH on `WhenVisible`. Offer the 16-actor worker path as an opt-in for hosts with sustained large moving rosters if approved separately. Use 768 as a starting point for validation on another host. Keep the 64-row mask for mixed populations and the guard as a dense control. Defer automatic switching, explicit SIMD and Rayon. This trial changed test code only. A production implementation must preserve standalone playback, change tracking, post-playback edits and ordering, and discuss threaded feature requirements.

##### 9.7H.6 — Production integration

Give hosts with sustained large moving populations an explicit way to use Bevy workers. Keep serial playback as the default for both public plugins. Build animatrwr with Bevy threading by default. Preserve serial pose execution in the viewer, LAB BENCH, F12 and Photographrwr. Keep LAB BENCH’s `WhenVisible` policy. [H.5](#97h5--when-to-use-workers) supports testing at 768 moving actors on this machine. No actor count should automatically change execution.

- [x] **[A · Investigate the host contract](#97h6a--host-contract).** Compare a startup resource such as `VoxelPlaybackExecution::{Serial, Parallel}` with a plugin builder. Prefer one startup choice shared by [both plugins](../../../crates/bevy_voxel_anim/src/lib.rs), preserving existing unit-plugin calls. Keep execution separate from per-character `PoseEvaluationPolicy`. Check the resolved Bevy features in a standalone consumer and the workspace. Propose how hosts enable `bevy/multi_threaded`, how they see the effective mode and how a single-threaded build or pool falls back to serial. Keep Bevy’s pool size under host control.

  **Review H / [Plan 43 Review B](../plan_00043_voxel_renderer_follow_ups.md#stage-2--find-the-ecs-crossover).** Approved the startup resource, optional plugin feature and observable serial fallback. Keep adaptive switching, configurable batch sizes, Rayon and explicit SIMD deferred.

- [x] **[B · Integrate playback](#97h6b--integrate-playback).** Share the serial rules with [16-actor workers](../../../crates/bevy_voxel_anim/src/animation/workers.rs). Register exactly one executor in [`Animate`](../../../crates/bevy_voxel_anim/src/schedule.rs) after visibility selection where present. Join before publishing completions in ECS query order. Preserve paused invalidation, deferred sampling and re-entry, all visibility policies, transitions and guide invalidation on idle workers. Standalone playback must work without cameras, render children or pose slots. Keep counters and experimental variants test-only.
- [x] **[C · Integrate rendered bounds and uploads](#97h6c--integrate-rendered-bounds-and-uploads).** Compute model-space centres alongside sampling. Keep child padding after transform propagation and before visibility checks. Stage changed poses in independent [64-row masks](../../../crates/bevy_voxel_anim/src/poses/staging.rs) at `UploadMaterials`. Verify that a host edit between `Animate` and upload reaches both matrices and [bounds](../../../crates/bevy_voxel_anim/src/bounds.rs) that frame. Cover slot reuse, clean rows, buffer recreation, bypass, new children and edited transforms. Retain the dense guard as a comparison.
- [x] **[D · Verify the public path](#97h6d--verify-the-public-path).** Extend [standalone and rendered tests](../../../crates/bevy_voxel_anim/tests/playback.rs) and the [mixed-rig replay](../../../crates/bevy_voxel_anim/src/rotation/pose_controls/bounds_trial/parity.rs). Check serial defaults, opt-in, single-worker fallback, reverse, seek, pause, fades, asset replacement and ordered events. Use the public plugins in the fixture. Compare H.5’s two-camera hashes on both APIs outside timing. Document setup in Rustdoc and the [playback example](../../../crates/bevy_voxel_anim/examples/playback.rs). Run formatting, locked workspace checks, crate tests, examples, docs and strict Clippy with default, threaded and visibility-probe builds.
- [x] **[E · Qualify and review](#97h6e--qualify-and-review).** Follow the [supervised workflow](../../skills/benchmark-lab-bench/SKILL.md). At 50 and 274 actors compare serial playback against `f903535` with Bevy threading off, then measure the new threaded build with serial playback. Keep the renderer schedule and Bevy features matched when comparing pose executors. Compare serial and opt-in playback at 512, 768, 1,024 and 5,000 with matched H.5 settings. Include both policies, dense motion, partial visibility, mixed, paused and sparse cases. Record median, p95, A/A variation, worker count and memory recovery for Vulkan and DX12. Separate hardware-specific results from portability claims.

**Integration review.** [H.6E](#97h6e--qualify-and-review) met the parity and large-roster goals. The user accepted the measured small-roster regression as a trade-off for scalability. Keep Checkpoint E separate.

###### 9.7H.6A — Host contract

**Review H approved · investigated on `c3ee13c`.** Keep [both unit plugins](../../../crates/bevy_voxel_anim/src/lib.rs). Use one startup resource, following [`VoxelRenderPreferences`](../../../crates/bevy_voxel_anim/src/strategy.rs). A builder makes the choice visible at the call site, but preserving existing unit-plugin calls would require a configured wrapper or parallel entry points. A resource works with either plugin and leaves per-character `PoseEvaluationPolicy` independent.

Usage for H.6B in a host that wants parallel poses.

```toml
[dependencies]
bevy_voxel_anim = { path = "crates/bevy_voxel_anim", features = ["parallel-playback"] }
```

```rust
// After DefaultPlugins. For CPU-only hosts use MinimalPlugins, AssetPlugin
// and the same request before adding VoxelPlaybackPlugin instead.
app.insert_resource(VoxelPlaybackExecution::Parallel)
    .add_plugins(VoxelAnimPlugin);
let status = app.world().resource::<VoxelPlaybackStatus>();
```

- **Build.** Use a non-default `parallel-playback = ["bevy/multi_threaded"]` feature on the plugin crate. It guarantees the ECS query and pool features together on native targets. Enabling it also affects Bevy assets, rendering and transforms in the shared dependency graph. Enable `bevy/multi_threaded` by default on the root application only. Keep an opt-out via `--no-default-features`. Standalone consumers choose their own build features. Keep request and status types available in every build. A host enabling only Bevy threading still needs the plugin feature to include this path.
- **Request.** Use `VoxelPlaybackExecution::{Serial, Parallel}` once per app. Absence means serial even if another dependency enables the feature. Read the request before either plugin registers systems. Later edits have no effect. Keep batch sizes private at 16 actors and 64 staging rows.
- **Resolution.** Use `ComputeTaskPool::try_get()` during plugin setup. The host installs its task pools first. Never create or resize a pool from the plugin. Honour an explicit parallel request only on a supported threaded build with at least two compute workers. Otherwise install ordinary serial playback, bounds and uploads. Expose the original request, effective mode, observed pool size if available and a typed fallback reason through `VoxelPlaybackStatus` after registration. Distinguish a disabled plugin feature, unsupported target, absent pool and single worker. No fallback reason for an intentional serial choice. No per-frame warnings.
- **Registration.** The [render plugin registers first](../../../crates/bevy_voxel_anim/src/lib.rs). Resolve once and share the decision with both [registration functions](../../../crates/bevy_voxel_anim/src/schedule.rs), including rendered hosts without a RenderApp. Order selection before the chosen playback executor. Currently it targets only `animate_skeletons`. CPU-only hosts should never require render storage. Test late requests and feature unification explicitly.

**Before the default change · `c3ee13c` · Windows x64, Bevy 0.20.1, Cargo 1.100.1.** Inspected normal dependency edges with `cargo tree --locked --offline -e normal --prefix none -f "{p} {f}"`. Run for `-p bevy_voxel_anim`, `-p animatrwr`, the app with `--features bevy/dynamic_linking`, and `--workspace`. None enabled `multi_threaded` on Bevy, ECS or tasks. Repeating both package checks with `--features bevy/multi_threaded` enabled all three plus assets, rendering and transforms. An isolated Cargo workspace with a path dependency on this checkout and Bevy defaults off confirmed the same default and threaded feature sets. Enabling only `bevy_tasks/multi_threaded` left ECS serial.

**CPU check.** In a separate minimal Bevy host, configure `TaskPoolPlugin` through `MinimalPlugins` before accessing the pool. In fresh processes set compute minimum and maximum to the requested size, run `QueryState::par_iter_mut` in fixed batches of 16 and check all 4,096 rows increment exactly once. Count distinct executing thread IDs including the caller. The pool was absent before setup. Local probe in ignored `experiments/97h6a/`, using `cargo run --offline --locked --manifest-path experiments/97h6a/Cargo.toml --target-dir target/97h6a --features <features> -- <count>`.

| Probe features | Requested | Pool | Observed query threads |
| --- | ---: | ---: | ---: |
| `runtime` (std and async executor) | 4 | 1 | 1 |
| `runtime,tasks-only` | 4 | 4 | 1 |
| `runtime,threaded` (Bevy multi_threaded) | 1 | 1 | 1 |
| `runtime,threaded` | 4 | 4 | 5 including the caller |

Thread participation varies with scheduling. Pool size alone cannot prove ECS support. The pinned `bevy_ecs/src/query/par_iter.rs` takes the serial branch without ECS threading, on wasm32 or with one worker. `bevy_tasks/src/usages.rs` provides the non-initialising lookup. The CPU probe tested Bevy directly. Public plugin integration, fallback tests and performance checks remain in B–E.

**Application default after `d7c0f60`.** The [root feature](../../../Cargo.toml) enables `bevy/multi_threaded`. Repeating the tree check above confirmed Bevy, ECS and task threading in the app, the dynamic-linking build and the workspace. Both app builds opt out with `--no-default-features`. The standalone plugin and path consumer retain their original defaults. The interactive viewer uses Bevy’s pipelined renderer. [Windowless hosts](../../../src/plugins/windowless.rs) and [timed windowed benchmarks](../../../src/main.rs) keep synchronous rendering so the host retains access to `RenderApp` after cleanup. No playback executor changed.

**Verification.** `cargo fmt --all --check`, `cargo check --workspace --locked --all-targets` and the app checks with `--no-default-features` or `--features bevy/dynamic_linking` passed. `cargo test --locked -p animatrwr --lib --bins` passed 259 tests with 36 ignored in each of the default and opt-out builds. `cargo test --locked -p animatrwr -p bevy_voxel_anim --test playback` passed all 15. Strict Clippy stopped on two existing `rwr_catalog` findings. With `--no-deps`, both app builds reported the same 18 findings in unchanged files. The user approved `cargo dev` on `2e8a2fe`. No GPU timings or separate F12 result recorded.

###### 9.7H.6B — Integrate playback

- [x] Add the optional `parallel-playback` feature and [startup request, status and fallback reasons](../../../crates/bevy_voxel_anim/src/execution.rs). Resolve once for either plugin without initialising a pool.
- [x] Register one [playback executor](../../../crates/bevy_voxel_anim/src/schedule.rs) after rendered selection. Use the serial step for each [16-actor batch](../../../crates/bevy_voxel_anim/src/animation/workers.rs), refresh idle samplers on settings changes and merge completion messages in query order. Keep the [research variants](../../../crates/bevy_voxel_anim/src/animation/parallel.rs) test-only.
- [x] Verify the defaults, explicit requests, fallback, playback order and visibility re-entry.

**Results · Windows x64, based on `2e8a2fe`.** The [isolated host](../../../crates/bevy_voxel_anim/tests/playback_execution.rs) supplied two compute workers. With the feature enabled it selected parallel execution, advanced 129 actors once and reported 86 completions in query order without repeats. Bevy threading alone returned `FeatureDisabled`. Missing and single-worker pools were tested through the resolver. No wasm run. Both plugins matched the [serial trace](../../../crates/bevy_voxel_anim/src/plugin_tests.rs) through reverse play, transitions, pause, completion and loop restart. [Rendered re-entry](../../../crates/bevy_voxel_anim/src/animation/culling/tests.rs) caught up in the first visible update. Standalone playback needed no pose slots, draw children or cameras.

An existing [deferred completion test](../../../crates/bevy_voxel_anim/src/animation/deferred.rs) compared a newly constructed query with a system that had already encountered the first table. The expected query now observes both tables in the same sequence as playback. Both that test and the isolated host passed 12 fresh processes each with exact event order.

**Checks.** `cargo test --locked -p bevy_voxel_anim` with and without `--features parallel-playback` passed 288 unit, 16 integration and four doc tests per build, with 135 ignored. Also passed `--features bevy/multi_threaded --test playback_execution`, formatting, locked workspace and all-feature plugin checks, and strict all-target plugin Clippy in both builds. `cargo test --locked -p animatrwr --lib --bins` passed 259 with 36 ignored. Keep the app on serial playback. Bounds and uploads stay on their existing systems until H.6C. Image parity and timing remain in D–E.

###### 9.7H.6C — Integrate rendered bounds and uploads

- [x] Evaluate model-space centres alongside [parallel playback](../../../crates/bevy_voxel_anim/src/animation/workers.rs) for roots with render bounds. Recheck geometry and pose change ticks plus skinning bypass in [PostUpdate](../../../crates/bevy_voxel_anim/src/bounds.rs). Keep per-child padding after transform propagation and before visibility.
- [x] Select [64-row mask staging](../../../crates/bevy_voxel_anim/src/poses/staging.rs) at `UploadMaterials` only for effective parallel playback. Record leases before skipping clean frames. Keep serial uploads for serial and fallback hosts, and the dense guard for research comparisons.
- [x] Verify late edits against both the pose buffer and the child bounds. Check clean rows, mask boundaries, slot reuse, recreated buffers, bypass, new children and edited transforms.

**Evidence · Windows x64, based on `7c6266e`.** The [late-edit check](../../../crates/bevy_voxel_anim/src/bounds.rs) compares the pose and bounds change ticks after ordinary parallel sampling. They match, so padding did not recompute the model-space box. A host then overrides all 17 skin matrices after `Animate` and before `UploadMaterials`. The staged row, cached box and child centre all reflect the override that update. Child scale, appearance and new children still affect padding independently.

The [rendered plugin tests](../../../crates/bevy_voxel_anim/tests/playback.rs) exercise serial and parallel requests through table growth, slot reuse, last-owner release, settled pauses, palette edits, bypass and cross-fades. The [staging fixture](../../../crates/bevy_voxel_anim/src/poses/staging.rs) checks rows 63, 64 and 129, replacing an empty buffer under the same handle and reassigning a populated slot. The masks limit CPU comparisons and writes. Bevy still receives a single modified buffer when any row changes. No reduction in GPU transfer size or frame time is claimed.

**Checks.** `cargo test --locked -p bevy_voxel_anim` with and without `--features parallel-playback` passed 289 unit, 16 integration and four doc tests per build, with 135 ignored. `cargo test --locked -p animatrwr --lib --bins` passed 259 with 36 ignored. `cargo fmt --all --check`, `cargo check --locked --workspace --all-targets` and `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings` passed, including the Clippy repeat with `--all-features`. No interactive, GPU or timing runs for H.6C.

###### 9.7H.6D — Verify the public path

- [x] Document startup and effective execution in [Rustdoc](../../../crates/bevy_voxel_anim/src/lib.rs) and the [bundled example](../../../crates/bevy_voxel_anim/examples/playback.rs).
- [x] Check both public plugins with the mixed-rig roster, first-update consumers, ordered completions and an isolated one-worker pool.
- [x] Compare both startup modes and both visibility policies with H.5’s 11 paired camera hashes on each backend. Keep timing separate.
- [x] Verify the workspace, plugin test suites, example outputs, docs, formatting and strict plugin Clippy.

**Host checks.** Both [first-update consumers](../../../crates/bevy_voxel_anim/tests/playback.rs) ran with and without a parallel request. The separate `tests/playback_single_worker.rs` process confirmed `SingleWorker` and serial execution with the feature enabled. The [two-worker process](../../../crates/bevy_voxel_anim/tests/playback_execution.rs) observed all 86 completions once in query order.

**Public replay · Windows x64, based on `9166f5c`.** Run `cargo test --locked -p bevy_voxel_anim --features parallel-playback --lib rotation::pose_controls::bounds_trial::parity::public::mixed_rigs -- --ignored --exact --nocapture --test-threads=1` with installed vanilla `RWR_DIR`, [RWR_POSE_ROSTER](../ref/plan_00018_pose_roster.txt), `RWR_POSE_WORKERS=12` and `RWR_POSE_BATCH=16`. Both public plugins matched default serial against requested parallel for all 40 updates at 274, 1,000 and 5,000 actors. Each run produced 69, 250 and 1,250 ordered completions respectively. The checks include reverse, seek, cross-fades, rotation changes and a key edit during a pause. The full plugin also compares child bounds and the staged pose buffer without a GPU.

The first comparison hashed raw Bevy entity IDs. Actor zero was `39v0` in the standalone serial app and `40v0` in the parallel app. The replay now identifies each actor by its original roster position while retaining query and completion order. The original `verify_parallel_playback` fixture still hashes raw IDs and also passed all three sizes.

**Example.** Loading the bundled assets sometimes advanced the first reported pose to 0.1 s in a threaded build. The example now holds the clock at zero until the first pose arrives. Use `cargo run --locked -p bevy_voxel_anim --features parallel-playback --example playback -- --parallel` to print the effective execution on stderr and the trajectory on stdout.

**Camera parity · Windows x64, based on `9166f5c`.** The [two-camera replay](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/playback/parity.rs) selects the executor before plugin registration and asserts its status. Each process compares `WhenVisible` with `Always` across 11 updates, including first visible poses, a camera pan, clip transition and offscreen completion. The two sample hashes per update matched [H.5](#97h5--when-to-use-workers) exactly for serial and parallel on Vulkan and DX12. All four supervised runs reached both boundaries and recovered. Peak board use ranged from 1,716 to 1,756 MiB. No timings collected.

Build `cargo test --release --locked -p bevy_voxel_anim --features parallel-playback --lib --no-run` (test executable SHA-256 prefix `86B26E1474FD4E03`). Use H.5’s supervisor budgets, 12 workers, 16 actors per batch, Ultra HDR and 320 px width. Run exact ignored tests `render::raster::tests::plugin::playback::parity::public_serial` and `public_parallel` in separate processes with `--nocapture --test-threads=1`. Compare every `parity,` line in `target/gpu-benchmark/97h6d/<api>-<mode>/stderr.log` with the corresponding `97h5/<api>-274-parity2/stderr.log`.

**Checks.** Passed `cargo fmt --all --check` and `cargo check --locked --workspace --all-targets`. Ran `cargo test`, `cargo doc --no-deps` and `cargo clippy --all-targets -- -D warnings` for `--locked -p bevy_voxel_anim` across the four configurations below. The workspace checks used the same plugin feature combinations. With and without `--parallel`, all eight example runs produced the same 20 samples from 0.0 to 1.9 s.

| Plugin features | Unit passed | Integration passed | Doc passed | Ignored by ordinary suite |
| --- | ---: | ---: | ---: | ---: |
| Default | 289 | 16 | 5 | 136 |
| `parallel-playback` | 289 | 17 | 5 | 138 |
| `visibility-probe` | 292 | 16 | 5 | 136 |
| Both | 292 | 17 | 5 | 138 |

The mixed-rig, historical and camera replays ran separately. No interactive viewer, wasm or performance qualification in D. Keep app playback serial pending H.6E.

###### 9.7H.6E — Qualify and review

- [x] Verify the serial release baseline and startup-selected [H.6E fixture](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/playback/batches.rs).
- [x] Compare `f903535` without Bevy threading against the current threaded build with serial playback at 50 and 274 actors.
- [x] Compare serial and parallel playback in the same threaded executable at 512, 768, 1,024 and 5,000 actors on Vulkan and DX12.
- [x] Isolate the small-roster regression with the saved threaded H.5 executable and the same serial timing harness on both revisions.
- [x] Check variation, p95, visibility, workload equivalence and memory recovery.
- [x] Review whether to retain the opt-in executor and how to investigate app threading costs.

**Builds.** Base `2cab6af` plus the H.6E timing fixture and a test-only [worker timer](../../../crates/bevy_voxel_anim/src/animation/workers.rs). Build `cargo test --release --locked -p bevy_voxel_anim --lib --no-run --features parallel-playback` once for both public modes (SHA-256 prefix `42839543EFE3E20B`). Use an isolated `git archive` of `f903535` without the feature for the earlier unthreaded baseline (`A1166F53E233A275`). Its test-only `batches::compare` runs two serial repetitions with the trial registration and configuration calls omitted. No changes to its production systems.

**Protocol.** Use the [supervisor](../../../tools/gpu-benchmark/supervise.py) with H.5’s 4,864 MiB peak, 1,536 MiB resize, 2,048 MiB reserve and 300 s deadline. Set `RWR_VIEW_PROFILE=ultra`, `RWR_VIEW_HDR=1`, `RWR_VIEW_WIDTH=1920`, `RWR_POSE_WORKERS=12`, `RWR_POSE_BATCH=16`, `RWR_POSE_STEPS=24`, installed vanilla `RWR_DIR`, `WGPU_DX12_COMPILER=dxc` and `RWR_POSE_PHASES=independent,sync,mixed,pause,sparse,fringe`. Set `RWR_POSE_CASE` to each population. Run the release tests with `--ignored --nocapture --test-threads=1 --exact` and `render::raster::tests::plugin::playback::batches::` followed by `compare`, `public_serial` or `public_parallel`. Check startup resolution, completed updates and recovery. Logs under `target/gpu-benchmark/97h6e/`.

Each size and API uses six fresh processes in AA, AB, BA order. Each process runs both policies twice, reversing policy order on repeat. Each phase has 12 warmups, 24 serially drained frame measurements and a separate four-update counter replay after another 12 warmups. Pair corresponding repetitions. Four paired differences come from two process pairs. A/A is the larger absolute paired difference of the two control repeats.

**Small rosters.** With serial poses on both sides, changing from the old unthreaded build to the new threaded build increased median frame time beyond A/A variation in 47 of 48 comparisons. Only 4–22 µs of the 458–872 µs paired increase below came from the combined selection, playback, bounds and staging spans. This measures the whole build change. It cannot isolate worker execution.

Independent clocks and `WhenVisible`. Times in ms show the median of four run medians and the worst nearest-rank p95 in parentheses. Δ and percent are medians of paired changes. Negative values favour B.

| Actors | API | Unthreaded serial | Threaded serial | A/A | Δ | Change |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 50 | Vulkan | 1.90 (2.71) | 2.63 (3.33) | 0.32 | +0.62 | +33.0% |
| 50 | DX12 | 2.22 (3.08) | 2.94 (3.60) | 0.24 | +0.74 | +36.5% |
| 274 | Vulkan | 2.50 (3.45) | 3.19 (3.69) | 0.07 | +0.46 | +16.5% |
| 274 | DX12 | 2.67 (3.63) | 3.61 (4.38) | 0.14 | +0.87 | +34.5% |

Across both policies and all six phases, the median extra time from frame start through render preparation was 0.41–0.48 ms across the four size/API combinations. The median change in the final GPU wait was −0.06 to −0.02 ms. Preparation includes scheduling, extraction and other work outside the pose systems. These spans do not identify a specific Bevy system.

**Public executor comparison.** Same threaded executable, 12 compute workers. Independent clocks and `WhenVisible`. Each policy uses two repeats in each process. Wins count faster parallel medians across the four paired repetitions.

| Actors | API | Serial ms (p95) | Parallel ms (p95) | A/A ms | Δ ms | Change | Wins |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 512 | Vulkan | 3.83 (4.88) | 3.45 (4.18) | 0.17 | −0.33 | −8.6% | 4 |
| 512 | DX12 | 3.92 (4.71) | 3.71 (4.34) | 0.30 | −0.19 | −4.8% | 4 |
| 768 | Vulkan | 4.25 (4.93) | 3.78 (4.74) | 0.54 | −0.48 | −11.3% | 4 |
| 768 | DX12 | 4.36 (5.16) | 3.98 (4.72) | 0.48 | −0.40 | −9.1% | 4 |
| 1,024 | Vulkan | 4.25 (5.06) | 3.49 (4.36) | 0.04 | −0.83 | −19.6% | 4 |
| 1,024 | DX12 | 5.34 (5.89) | 4.62 (5.39) | 0.56 | −0.71 | −13.3% | 4 |
| 5,000 | Vulkan | 13.99 (15.61) | 10.09 (10.96) | 0.27 | −3.80 | −27.2% | 4 |
| 5,000 | DX12 | 14.24 (15.65) | 10.42 (11.51) | 0.25 | −3.85 | −26.9% | 4 |

At 512 actors the DX12 improvement was smaller than A/A. At 768 both APIs were inside A/A. At 1,024 and 5,000 both exceeded it. Use 1,024 as a useful point to start profiling on this machine. The results do not establish a portable switching threshold.

**Demand at 5,000 actors.** The 10,515,204-point roster repeats the 274 vanilla models. Median paired frame changes in ms with A/A in parentheses. The off-centre camera drew a median 1,102 actors. Conservative visibility required 1,624 poses while all clocks advanced.

| Motion | Evaluations with `WhenVisible` | Vulkan `WhenVisible` | DX12 `WhenVisible` | Vulkan `Always` | DX12 `Always` |
| --- | ---: | ---: | ---: | ---: | ---: |
| Independent | 5,000 | −3.80 (0.27) | −3.85 (0.25) | −3.62 (0.25) | −3.62 (0.14) |
| Synchronised | 5,000 | −3.35 (0.24) | −3.72 (0.17) | −3.65 (0.31) | −3.68 (0.10) |
| Half moving | 2,500 | −1.81 (0.33) | −2.01 (0.26) | −1.92 (0.18) | −1.90 (0.22) |
| Off-centre | 1,624 | −0.93 (0.25) | −1.12 (0.44) | −3.39 (0.18) | −3.33 (0.21) |
| Every 256th moving | 20 | +0.06 (0.26) | −0.07 (0.48) | +0.03 (0.16) | −0.09 (0.30) |
| Paused | 0 | −0.06 (0.49) | +0.20 (0.55) | +0.02 (0.19) | −0.07 (0.41) |

Both policies won all four paired repetitions of each dense, synchronised, half-moving and off-centre case at 5,000 on both APIs. Sparse and paused changes were within A/A. At this size the worst p95 across both policies and all phases fell from 15.61 to 11.29 ms on Vulkan and 15.65 to 11.51 ms on DX12. Both executors stayed below 16.67 ms in these headless trials.

**Main series.** All 72 processes passed admission, both boundaries and process recovery on the RTX 5070 Ti. Peak board use was 3,664 MiB Vulkan and 3,549 MiB DX12, at most 2,115 and 2,006 MiB above idle respectively. All 1,248 updates between boundaries completed per process. Visible counts matched step by step. Separate counter replays matched evaluations, writes, advancing clocks, deferrals and reuse. Raw logs and `summary.csv` stay local. No windowed performance or other hardware claims.

**Matched threaded control.** The saved [H.5 executable](#97h5--when-to-use-workers) matched its recorded SHA-256 (`A4D1CA3D2DDEF47B…`). Run `batches::compare` with `RWR_POSE_VARIANTS=serial,serial` on both that executable and the new threaded one. Both use the historical trial schedule with serial playback, 12 compute workers and the same AA, AB, BA process order. This checks the cost of integrating the plugin under matched Bevy threading. The harness differs from the public series. Compare the two revisions within this control.

| Actors | API | H.5 ms (p95) | H.6E ms (p95) | A/A ms | Δ ms | Faster repeats |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 50 | Vulkan | 2.49 (3.69) | 2.51 (3.42) | 0.060 | −0.010 | 2/4 |
| 50 | DX12 | 2.97 (3.55) | 2.92 (3.58) | 0.309 | −0.032 | 2/4 |
| 274 | Vulkan | 2.85 (4.03) | 2.96 (3.64) | 0.118 | +0.081 | 1/4 |
| 274 | DX12 | 3.62 (4.35) | 3.48 (4.16) | 0.051 | −0.173 | 3/4 |

The table uses independent clocks with `WhenVisible`. Across the 48 small-roster cases the median paired change went from +0.540 ms in the cross-build series to −0.010 ms under matched threading. Of those 48 controls, 39 were within A/A, six faster beyond A/A and three slower beyond A/A. All three losses were at 50 actors and lost three of four repetitions.

- Independent `Always` cost +0.088 ms against 0.064 ms A/A on Vulkan and +0.126 ms against 0.112 ms on DX12. DX12 p95 rose from 4.58 to 4.99 ms.
- Off-centre `WhenVisible` on DX12 cost +0.195 ms against 0.177 ms A/A. The p95 fell from 4.42 to 4.20 ms.
- Combined pose spans changed by less than 3 µs in these cases. No 274-actor control regressed beyond A/A. All 24 control processes under `97h6e/control/` matched workload counters and recovered. Peak board use reached 2,286 MiB Vulkan and 2,488 MiB DX12, up to 753 and 951 MiB above idle.

**Verification.** Passed `cargo fmt --all --check`, `cargo check --locked --workspace --all-targets` and `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings` with default features, `parallel-playback` and all features. `cargo test --locked -p bevy_voxel_anim --lib` passed 289 with 137 ignored by default and 292 with 140 ignored under `--all-features`. The supervised release runs exercised the ignored timing fixtures separately. No interactive run or production behaviour change in this step.

**Integration decision.** The large-roster and parity goals passed. The small-roster serial criterion did not pass across the build change. Matched controls suggest most of that cost accompanies Bevy threading. They do not prove a particular cause. Keep serial playback in animatrwr and `WhenVisible` in LAB BENCH. The user approved retaining the worker option for hosts with sustained motion. The user accepted the small-roster overhead for now and kept Bevy threading enabled by default in the app build. Automatic switching, Rayon and explicit SIMD remain deferred.

The [threading investigation](#bevy-threading-overhead) is deferred and no longer blocks H.6.

## Stage 10 — Evaluate a reusable renderer

**Handover · `4400b68`.** Keep the design findings and fixture results in [Plan 27](../plan_00027_point_cloud_render_strategies.md#stage-10-findings). [Permanent build availability](../plan_00027_point_cloud_render_strategies.md#stage-26--build-ultra-into-every-release) shipped before [9.6C](#96c--verify-capture-and-export) and [9.6D](#96d--measure-the-integrated-route). Review these results before considering new formats, extraction or Auto selection.

- [x] Trace the current inputs, view admission and output. Identify the smallest reusable contract and where RWR assumptions still enter.
- [x] Review coordinate limits, bone IDs, chunk origins and [17- and 32-matrix pose tables](../plan_00020_extended_voxel_rigs.md). Record portability, compatibility and migration risks.
- [ ] Use [Plan 27’s fixtures](../plan_00027_point_cloud_render_strategies.md#fixtures-and-checks) to render a static cloud without pose resources and two independently animated non-RWR instances without installation discovery or viewer dependencies. Record image, resource and maintenance evidence here by linking the results.
- [ ] Compare a private module with a separate crate using the [extraction criteria](../plan_00027_point_cloud_render_strategies.md#stage-5--extract-a-private-renderer-crate). Review the integrated cost and capture limits from Stage 9 before deciding on broader production use.

## Checkpoint E — Integration and reuse

**Approved · `4177740`.** Retain Ultra as an optional renderer in ordinary builds. The integration investigation is complete. Plan 27 owns the remaining reuse experiments. Public APIs, crate boundaries and defaults stay unchanged.

### Evidence for the decision

- [Integrated comparison](#96d--measure-the-integrated-route) · Ultra recorded lower medians than High in all eight 800 × 600 Quick comparisons. Several differences were within repeat variation. These runs compared High and Ultra on one RTX 5070 Ti. They cannot establish the best Auto choice across hardware.
- [Production qualification](#97g4--production-verification) · Full and partial grids ran strict Ultra on Vulkan and DX12. Live 4K F12 and standalone output matched each backend’s own references. Keep Regional 64 with adaptive allocation from nine storage bindings and fixed capacity at eight. The 3 GiB app budget covers the measured live plus frozen 4K pair. Per-binding limits still apply. Eight-binding hardware remains untested.
- [Playback qualification](#97h6e--qualify-and-review) · At 1080p with 5,000 independently moving actors and `WhenVisible`, median headless updates took 13.99 → 10.09 ms on Vulkan and 14.24 → 10.42 ms on DX12 with workers. These figures compare playback modes within Ultra. Retain opt-in workers, serial app playback and LAB BENCH visibility selection. Keep the accepted small-roster cost and [threading follow-ups](#bevy-threading-overhead) visible.

### Approved decisions

1. **Keep Ultra explicit.** Preserve [Auto](../../../src/cli/graphics.rs) on Low for viewing and benchmarking and High for Photographrwr. Keep Standard contours, strict reporting and the verified hardware fallbacks. A second partially faded actor still requires whole-view fallback. Transparent mesh intersections, sample rounding and depth ties remain limits. Keep the unexplained [flat contour timing](#97f-results) on record.
2. **Keep both transparency references.** In [9.4F.4](#94f4-results), storing winners avoided repeated work on deep stacks. Regeneration reduced the estimated 4K footprint by 689 MiB, but moving Vulkan p95 worsened. Retain the copy path as the reference for regeneration. Defer direct writes and mesh packing until a measured workload warrants them.
3. **Hand off reuse before archival.** Keep the implementation private. [Plan 27 Stage 3](../plan_00027_point_cloud_render_strategies.md#fixtures-and-checks) owns the static and independently animated fixtures. [Stage 5](../plan_00027_point_cloud_render_strategies.md#stage-5--extract-a-private-renderer-crate) owns extraction. Neither experiment is complete. Leave SIMD, larger stress tiers and analytical coverage deferred.

**Review method.** Compared the recorded results with the merged CLI, app budget and capacity policy. `git diff 5282142 e1b9ba5 -- crates/bevy_voxel_anim src Cargo.toml Cargo.lock` was empty. The research tip is tagged `renderer-research-5282142`. No new GPU timings or image captures were taken.

**Next** — Continue with [Plan 46](plan_00046_enhanced_outlines.md#stage-1--recover-the-visual-reference), then revisit [High visibility](../plan_00034_voxel_visibility_optimisation.md#stage-3--match-visibility-to-the-draw) before the reusable renderer fixtures.

## Research references

- [Rendering Point Clouds with Compute Shaders](https://arxiv.org/abs/1908.02681) and [reference implementation](https://github.com/m-schuetz/compute_rasterizer) — depth arbitration and point splatting.
- [Software Rasterization of 2 Billion Points in Real Time](https://arxiv.org/abs/2204.01287) — batching, visibility and coordinate precision. Recheck assumptions for animated points, variable footprints and outlines.

## Review log

| Checkpoint | Revision, hardware, commands and evidence | Decision and next steps |
| --- | --- | --- |
| 0 · Shader parity | [0A import proof](#0a-results) · `96844b7` plus working changes | 0A approved. [0B layout and GPU checks](#0b-results) passed on `d209fe0` plus working changes. [0C comparisons](#0c--verify-parity) passed at `09708fa` plus test changes. Stage 0 signed off. Retain the Bevy shader cache and test-only WESL resolver. Proceed to Stage 1. |
| A · Visibility and workloads | [Stage 1 measurements](#stage-1-results) · `4323330` plus diagnostics | Approved the reference suite, independent 1080p scale target and separate partial-grid stress case. Proceed to Stage 2. |
| B · Coverage and appearance | [Stage 5 results](#stage-5-results) · `e28de2d` plus test harness | Approved the Classic edge and moving winner exceptions. Retain the [opt-in capsule fade](#stage-5-follow-up--capsule-fade) at 12.5–25 units (`5421dd9`). Proceed to Stage 6. |
| C · Fusion and VRAM | `20c82bb` plus [6D timings](../ref/plan_00025_fusion.csv) | [Approved 23 December 2026](#checkpoint-c-decision) · staged baseline, fused A for individual views, compact winners, 6E deferred |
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
| D · Scale and frame time | [8F](#8f-results) · `acd40fd` · 24 supervised processes and [timings](../ref/plan_00025_checkpoint_d.csv) | Approved. Proceed to 9.1. Standard met the 1080p stress target with workload-specific CPU preparation. |
| 9.5C · Conditional depth reduction | [Results](#95c-results) on `cb5ed05` · Vulkan and DX12 | Approved. Retain C. All 24 distant pairs saved GPU time through mask selection. Proceed to [9.6](#96--verify-integration-and-fallback). |
| 9.6A · Integration audit | [Findings](#96a--integration-readiness-audit) at `6197354` · 22 focused tests passed | Approved the single-camera test for 9.6B. Production paths unchanged. |
| 9.6B.2 · Failure handling | [Results](#96b2-results) based on `983cd0e` · 14 supervised cases and 18 matching B.1 hashes | Strict checks rejected every fallback and warm-up. Review the scope of B.3 before application integration. |
| 9.6B.3A–C · Admission and camera colour | [Results](#96b3c--qualify-resolution-and-camera-colour) based on `983cd0e` · 14 regression cases and 32 resolution cases | Approved RGBA16F through 4K subject to admission, a host budget with plugin accounting and opt-in integration per build and camera. |
| 9.6B.3D · Standalone plugin | [Results](#96b3d--connect-the-standalone-plugin) based on `b191840` · 22 supervised runs and 64 matching hashes | Keep the per-camera opt-in isolated. Next verify simultaneous views and resource lifetimes in 3E. |
| 9.6B.3E · Camera lifetimes | [Results](#96b3e--verify-camera-and-resource-lifetimes) based on `cf99f51` · 10 supervised runs and 16 matching reference hashes | Per-camera fallback, shared pages, recovery and teardown verified. Proceed to 3F for application checks. |
| 9.6B.3F · Viewer and LAB BENCH | [Automated checks](#96b3f--verify-the-viewer-and-lab-bench) based on `7ac8fea` · 40 captures, 14 supervised runs | Overlap fix approved after the interactive review. Native proximity was verified in [Plan 39](plan_00039_compute_camera_fade.md). |
| 9.7A · Dispatch | [Verified](#97a-results) at `1f789ef` | Approved proceeding to demand measurement. |
| 9.7B · Capacity | [Measurements and replays](#97b-results) based on `1f789ef` | Approved 4×, a 1 MiB floor capped at worst case, 50% growth headroom and delayed shrink. Keep 64 tiles through qualification, then investigate selective regional lists. |
| 9.7C · Recovery | [Paired GPU checks](#97c-results) based on `ed90b45` | Carried direct recovery and the adaptive pool into D. |
| 9.7D · Integrated scale | [Replays, viewer and stress tests](#97d-results) based on `8123583` | Carried the flat 64-tile route and direct recovery into E as the control. |
| 9.7E · Regional bins | [Seven routes and warmed pairs](#97e-results) from `e03dabc` | Flat 64 remains the default. Approved testing adaptive selection in F before deciding on regional 64. |
| 9.7F · Routing selector | [Motion, shared scratch and three-way timings](#97f-results) from `1a86de6` | Approved regional 64 as the production default. Keep capacity unchanged. |
| 9.7 · Production | [Isolated route and viewport checks](#regional-64-promotion) from `1a86de6` with 9.7F changes | Regional 64 enabled. No repeat of the 1080p contour gap. |
| 9.7G · Capacity | [Readiness review](#97g4-readiness-review) on `95c22a7` with G.4 changes | Approved the 3 GiB budget and device-based selection. The full-grid overhead is acceptable. |
| 9.7H.1 · Serial baseline | [30 supervised processes](#97h1-results) recorded in `1c44a1a` | Approved paused-pose reuse with invalidation, conservative animation spheres with a safety margin and per-character policy. Review H.1E before H.2. |
| 9.7H.1E · Serial optimisations | [Two-camera parity and paired timings](#97h1e--verify-and-review-before-h2) on `923e8bd` with test instrumentation | Approved reuse and opt-in selection. Keep LAB BENCH on `WhenVisible` pending [H.2](#97h2--compare-bevy-batches-under-both-policies). |
| 9.7H.2 · Bevy batches | [Paired playback, selection and sparse grids](#97h2--compare-bevy-batches-under-both-policies) based on `9404cf0` | Use Bevy batches of 16 for H.3. Keep LAB BENCH serial during the experiment. Rayon deferred. |
| 9.7H.3 · Contiguous workers | [Gathering, staging and full frames](#97h3--contiguous-batches-on-bevys-compute-pool) at `3665bb3` | Accepted split staging as the large moving workload reference. Investigate skipping clean rows in [H.3E](#97h3e--skip-unchanged-staging-rows). Keep LAB BENCH serial. |
| 9.7H.3E · Clean staging | [Guard and row mask comparisons](#97h3e--skip-unchanged-staging-rows) based on `3665bb3` | Approved. Carry the mask into large mixed workloads. Retain the guard for the dense control and repeat Vulkan `Always` before adoption. Keep production serial. |
| 9.7H.5 · Worker crossover | [Serial, fixed and switching trials](#97h5--when-to-use-workers) based on `1d1757b` | H.4 SIMD deferred by agreement. Batch sizes approved at 16 actors and 64 staging rows. Opt-in production workers remain a separate decision. |
| 9.7H.6 · Production integration | [H.6A](#97h6--production-integration) follows `f903535` | [Host contract](#97h6a--host-contract) investigated on `c3ee13c`. Review H approved. Enabled Bevy threading in the app by default. [H.6B](#97h6b--integrate-playback) added opt-in playback with serial fallback. [H.6C](#97h6c--integrate-rendered-bounds-and-uploads) verified worker bounds and masked staging on CPU. [H.6D](#97h6d--verify-the-public-path) matched both public plugins and H.5 camera hashes on both APIs from `9166f5c`. [H.6E](#97h6e--qualify-and-review) measured with 96 supervised processes. Opt-in workers approved. Keep app playback serial. Accepted the small-roster overhead for now. Schedule and pool tuning deferred. |
| E · Integration and reuse | [Evidence and decisions](#checkpoint-e--integration-and-reuse) reviewed at `4177740` | Approved explicit Ultra, both transparency references, the Plan 27 handover and archival. |

## Future possibilities

### Bevy threading overhead

Deferred after [H.6E](#97h6e--qualify-and-review) at `c63ea21`. If small-roster latency becomes a priority, first compare the same revision with Bevy threading disabled and enabled while keeping pose playback serial. Repeat the 50- and 274-actor controls, including the three cases outside A/A variation. Confirm the effect in the viewer.

- **A · Schedule execution.** Profile lightweight schedules and try Bevy’s single-threaded executor on one schedule at a time. Keep the compute pool available for parallel pose jobs.
- **B · Compute pool size.** Compare 2, 4, 8 and 12 compute workers with the same schedules. Configure the pool in the host. Recheck large moving rosters to quantify any loss of throughput.

### Adaptive tile reference allocation

Follow [9.7B](#97b-results) → [9.7C](#97c--recover-overflow-in-the-same-frame) → [9.7D](#97d--retest-ten-million-points) → [9.7E](#97e--bin-oversized-voxels-by-region). Carry the results into the [Ultra promotion review](../plan_00027_point_cloud_render_strategies.md#25d--review-promotion).

### Other research

- **RGBA16F candidates.** Four half floats preserve finer fades and permit RGB above 1.0. The current two `vec2<u32>` bounds require 8-byte alignment. With 4 bytes of depth and 8 of colour the 28-byte payload rounds to a 32-byte array stride, up from 24. Classic stores two records, so this adds 16 bytes per point, about 152.59 MiB at 10 million points. That equals the centre payload removed in 6B. Compare a separate colour plane if the padding matters. Check the shader and host layouts, capacity limits and bandwidth. Preserve precision through winner colour, hit storage and linear composition before output conversion. An RGBA16F camera target alone cannot recover an earlier RGBA8 quantisation.
- **Hardware subpixel rounding.** Replay the Classic side-view pixel (203, 216). Compare projected edge coordinates and sample inclusion on hardware and compute while shifting the camera by fractions of a pixel. Check whether rounding or an edge inclusion rule explains the extra black sample before changing coverage.
- **Near-depth ties.** If moving winner differences warrant investigation, capture the competing point IDs, layers and depths at the affected samples. Start with frame 52, where both backends recorded differences against their own hardware. The measured four-ULP maximum covers matching winners only. Establish whether the competing depths are actually close before considering quantisation or a tolerance.
