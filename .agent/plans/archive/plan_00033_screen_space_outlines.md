# animatrwr — Screen-space outlines and character effects

> **Historical commands.** Use `8a0f4b2` for the standalone and sparse outline experiments. See the [4B inventory](../ref/plan_00042_renderer_inventory.md#stage-4b-retirements).

**Status** — Archived 23 December 2026 · [Checkpoint E approved](#stage-10-results) · Classic retained as default and fallback

Can we draw one billboard per voxel, keep the arm readable against the torso and give distant characters a clear silhouette? Investigate **local depth-aware contours (D)** for internal edges and **a bounded screen-space distance field (E)** for external outlines and effects. Compare each separately and together. Keep the current renderer available throughout.

## Progress

| Stage | Deliverable | Review |
| --- | --- | --- |
| 1A | [Capture current outlines](#1a--capture-current-outlines) | Verified · 72 views |
| 1B | [Disable outline geometry](#1b--disable-outline-geometry) | Verified · Direct only |
| 1C | [Compare matched images](#1c--compare-matched-images) | Verified · 72 pairs |
| 1D | [Measure the outline budget](#1d--measure-the-outline-budget) | Verified · Proceed to Stage 2 |
| 2 | [Capture a reusable surface](#stage-2--capture-a-reusable-surface) | Verified · [Checkpoint A approved](#stage-2-results) |
| 3 | [Draw internal contours](#stage-3--draw-internal-contours) | [Reference verified](#stage-3-results) |
| 4 | [Compare tiling and separable dilation](#stage-4--compare-tiling-and-separable-dilation) | Verified · [Checkpoint B approved](#stage-4-results) |
| 5 | [Build the external distance field](#stage-5--build-the-external-distance-field) | [Square dilation approved](#square-dilation-results) · [Distance field strategy approved](#distance-field-results) · [Glow C approved](#glow-comparison) |
| 6 | [Resolve competing outlines](#stage-6--resolve-competing-outlines) | [Two owners approved · Checkpoint C](#stage-6-results) |
| 7 | [Combine internal and external outlines](#stage-7--combine-internal-and-external-outlines) | [Reference complete](#stage-7-results) |
| 8 | [Animate appearance and test accessibility](#stage-8--animate-appearance-and-test-accessibility) | [Checkpoint D approved](#stage-8-results) |
| 8.5 | [Scale outlines with distance](#stage-85--scale-outlines-with-distance) | [C · Projected voxel width approved](#distance-scaling-results) |
| 9 | [Reduce bandwidth and reuse work](#stage-9--reduce-bandwidth-and-reuse-work) | [9A complete](#stage-9a-results) · [9B complete](#stage-9b-results) · [9C complete](#stage-9c-results) · [9D complete](#stage-9d-results) · [9E complete](#stage-9e-results) · [9F complete](#stage-9f-results) |
| 10 | [Benchmark and decide](#stage-10--benchmark-and-decide) | [Results](#stage-10-results) · Checkpoint E approved · [Plan 25 handover](#handover-to-compute-rasterisation) |

Stop at each checkpoint and record the decision below. Keep experiments under `experiments/` and rebuildable evidence under `target/screen-space-outlines/<revision>/`. Agree on production changes separately.

## Outline presets

**Accepted design for integration.** Select outline quality independently of vertex or compute skinning and direct or indirect submission. The viewer still draws Classic. The other presets are research targets.

| Preset | Billboard instances per character | Outline source |
| --- | ---: | --- |
| Classic | 2 | Existing main and enlarged depth-biased layers. Retain as the compatibility fallback. |
| Standard | 1 | Main surface only. Generate depth-aware square internal contours and Euclidean external lines using [rule C](#distance-scaling-results). |
| Enhanced | 1 | Standard plus optional distance-field effects including blurred glows and selection halos. |

Standard and Enhanced must omit the second instance in both direct draws and indirect arguments. Preserve character indexing and main coverage when changing the instance count. Capture depth and owner per sample and per contributing cloud, including when High bypasses compaction. Keep the outline with its owner through opacity and depth ordering.

Low can supply the surface from vertex-skinned geometry. Check the outline pass's compute, attachment and storage requirements separately for each device. Keep Classic available on devices without those capabilities. Consider a fragment-only Standard variant if hardware coverage justifies it.

**Live width changes.** Resolve the base width per view and character. Allow a global scale and a per-character override in the appearance row. For a hit flash, add a temporary exterior width in pixels after distance scaling and leave the internal width at its baseline. Reserve the maximum intended radius when generating masks. Reuse valid distances within that radius when the winning candidates stay valid. Revisit coverage or owner selection if an effect exceeds that reach or changes which owner wins.

## How the investigations fit together

**Research order.** Start with the hardware billboard renderer. Capture the existing two-layer result and a main-only control, then test internal contours and external silhouettes separately and together. Review appearance, frame time and peak memory at [Checkpoint E](#stage-10--benchmark-and-decide) before starting [Plan 25](plan_00025_compute_rasterisation.md). Keep the current renderer as the fallback throughout. A useful result can be a surface specification even if the new outlines cost too much.

| Prior evidence | What to reuse |
| --- | --- |
| [Plan 18 · Visibility audit](plan_00018_voxel_rendering.md#7c1--measure-which-voxels-contribute) | In the paused full grid, 5,829 points at 800 × 600 and 7,924 at 1920 × 1080 won only through the outline layer. Use these views to find lost silhouettes and gaps. Each point may cover several samples. |
| [Plan 35 · Compact winners](../archive/plan_00035_surface_storage.md#cloud-input-for-plan-37) | Start with the experimental 8-byte depth and owner record per cloud and sample, addressed through an 8 × 8 tile directory. Reuse the [shared output](../archive/plan_00035_surface_storage.md#shared-output) for comparisons. Keep the information needed by contours available before colour resolve. |
| [Plan 37 · Fragment provider](../archive/plan_00037_unified_transparency.md#5e-results) | Test intersecting transparent meshes later with the opt-in provider. The [5J.4 settings](../archive/plan_00037_unified_transparency.md#5j4-results) apply to mesh capture. Choose contour workgroup sizes independently. The viewer and exports still run without this plugin. |

```mermaid
flowchart TD
    R[Current main and outline billboards] --> V[Visual and cost comparison]
    A[Hardware main billboard] --> S[Per-view surface winners by cloud and sample]
    B[Future Plan 25 compute producer] -.-> S
    S --> D[D · Internal depth contours]
    S --> E[E · External distance field]
    S --> F[Surface shading]
    D --> G[Resolve per-owner appearance and opacity]
    E --> G
    F --> G
    G --> H[Depth-ordered composition]
    I[Opaque scene depth and colour] --> H
    M[Optional Plan 37 mesh fragments] -.-> H
    H --> V
```

### Starting values to test

| Parameter | First experiment |
| --- | --- |
| External thickness per side | Try 2–4 physical px, with 4 px as the provisional maximum for ordinary outlines |
| Internal thickness | Try 1–2 physical px with tiled direct search |
| Internal depth gap | Start at 2.5 world units and tune against the references |
| Maximum effect reach | 16 px, extend to 32 px for wide glows |
| Workgroup | 16 × 16, compare 8 × 8 and 32 × 8 |
| Candidate count | One baseline, two distinct owners preferred for comparison |

## Stage 1 — Define the visual references

### 1A · Capture current outlines

- [x] Record the actual revision, backend, camera, graphics path, compaction state and clip time. Start with the paused [7C.1 views](plan_00018_voxel_rendering.md#7c1--measure-which-voxels-contribute) using `running` at 0.35 s of clip time. Use the [hash comparison workflow](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) for matched controls. Establish new references where inputs differ.
- [x] Use the [existing outline views](../../../docs/outline-baseline/README.md) and capture fresh controls with the current [billboard shader](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl). Record both widths, depth bias, pose, projection, viewport and sample count.
- [x] Include arms over torsos, crossed legs, sloping shoulders, hat brims, gaps between boots, two overlapping characters in both orders and a foreground wall. Include poses where an internal line should be absent.
- [x] Compare single, full and partial grids at 800 × 600 and 1920 × 1080. Include a slow orbit, zoom, playback and a pause. Track outline width in pixels and visible gaps at distance. Mark representative crops and record the expected internal and external edges before tuning either method.

**1A findings · `6cc58e2`.** The installed vanilla catalogue now contains 274 characters and 560 clips. The first pilot stopped at the old 266-model assertion and recovered. Preserve that historical check in the Plan 35 test. Treat these as fresh controls, including the eight historical camera setups at 0.1 s. The full grid submitted 274 characters, partial 181 at 800 × 600 and 211 at 1920 × 1080. Use the forearm against the shirt and crossed legs for internal lines, the sloped cap for false seams, the cowboy brim and panda ears for distant silhouettes and the wall for occlusion. Inspect both orders of the agent and panda.

### 1B · Disable outline geometry

- [x] Add an isolated direct-draw control. Preserve the even first instance for each character and submit exactly one instance. Keep the same shader, point sizes, culling bounds and camera. Do not hide outlines with colour, alpha or zero width.
- [x] Verify the submitted ranges for different character slots. Check the control is opt-in and record unsupported paths. Leave indirect commands, compaction and production defaults alone.

### 1C · Compare matched images

- [x] Capture main-only with the identical scene list and repeat the two-layer control. Check counts, settings and hashes, then compare decoded pixels. Inspect silhouette losses, internal contours, overlap and motion.
- [x] Produce a local browser comparison with zoom, a draggable divider and difference views. Keep both controls available for Stage 2.

### 1D · Measure the outline budget

- [x] Use the [supervised GPU harness](../archive/plan_00036_gpu_benchmark_harness.md#review-log) for matched release controls and alternating comparisons. Measure serial frames and GPU opaque time separately from captures. Record variation, median, p95, memory and recovery.
- [x] Estimate the time removed with the second instance for each view. Compare future surface capture, contour and composition costs against that saving.

**Reference review — Stop before Stage 2.** Agree on visual targets, lost edges and the performance budget. Checkpoint A remains the later review of ownership and sample precision.

### Stage 1 results

**For review.** Use the current silhouettes as a close-up control and improve separation at range. Start with 2 px external and 1 px internal lines at distance. Try 4 px external on the near 1080p agent before exploring the 10 px maximum. Preserve the gap between the boots, the black line where the forearm crosses the shirt and the wall’s straight edge. Reject a continuous seam across a sloping shoulder. Check that the panda’s dark limbs remain distinct from the background throughout the overlap.

**Coverage.** [Visual pairs and hashes](../ref/plan_00033_1c.csv) cover 36 views per size. Each original matched the diagnostic build with the marker absent. All 72 main-only images differed. The unchanged control adds a median 2 px per side to the near agent at 800 × 600 and 4 px at 1080p. At distance 215 the median is 1 px in both, with no extra width on 29.1% of sampled sides at 800 × 600. Measure first and last non-background pixel on each row containing the agent in both images. These are silhouette extensions after resolve, not stroke widths at every sample.

| View | Changed pixels · 800 × 600 | Changed pixels · 1080p | Neighbour pixels still background · 800 × 600 / 1080p |
| --- | ---: | ---: | ---: |
| Near agent | 7,734 | 22,250 | 0% / 0% |
| Distant agent | 1,421 | 3,717 | 27.4% / 0% |
| Full grid | 5,693 | 17,385 | 89.9% / 82.3% |
| Partial grid | 29,272 | 100,924 | 71.2% / 50.6% |

For the last column, take distinct background pixels immediately above, below, left or right of a main-only foreground pixel. Count the share that remain the clear colour in the original. This measures how far the outline extends beyond the resolved silhouette. A partly covered foreground pixel can still darken without reaching a neighbour. The panda legs and dark equipment are especially hard to separate without the outline. The orbit, zoom and running sets are seven stepped poses each. They support inspection of continuity, not a live playback verdict.

**Cost in ms.** A draws main and outline together. B submits only the even instance. Both issue one direct indexed draw per visible character. Each entry gives median / p95 across the two run summaries. Saving is A minus B for the median, with the absolute gap between two independent A controls in brackets. GPU timestamps cover the opaque pass. Serial timing covers a full update including the GPU wait.

| Size and view | Opaque GPU · A | Opaque GPU · B | GPU saving | Serial · A | Serial · B | Serial saving |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 800 × 600 · single | 0.0156 / 0.0157 | 0.0115 / 0.0118 | 0.0041 (0.0000) | 1.609 / 2.613 | 1.630 / 2.599 | -0.020 (0.060) |
| 800 × 600 · full | 0.4239 / 0.4255 | 0.1606 / 0.1620 | 0.2633 (0.0000) | 2.132 / 2.948 | 1.779 / 2.453 | 0.353 (0.010) |
| 800 × 600 · partial | 0.2545 / 0.2568 | 0.1057 / 0.1073 | 0.1487 (0.0003) | 1.837 / 2.686 | 1.767 / 2.528 | 0.071 (0.052) |
| 1080p · single | 0.0289 / 0.0292 | 0.0228 / 0.0230 | 0.0061 (0.0000) | 1.553 / 2.285 | 1.607 / 2.379 | -0.053 (0.138) |
| 1080p · full | 0.3786 / 0.3808 | 0.1547 / 0.1573 | 0.2239 (0.0003) | 2.068 / 2.832 | 1.750 / 2.514 | 0.317 (0.065) |
| 1080p · partial | 0.5398 / 0.5434 | 0.2130 / 0.2153 | 0.3268 (0.0010) | 2.298 / 3.026 | 1.889 / 2.629 | 0.409 (0.010) |

Both grid GPU savings repeated in both orders. The single-character serial result changed sign and was within control variation. The 800 × 600 partial serial saving fell to 0.009 ms in reverse order. Treat the GPU deltas as provisional break-even estimates for **all** additional work, including surface capture and composition. At 1080p, compare against 0.224 ms full and 0.327 ms partial. At 0.006 ms for one character, try restricting work to the projected bounds plus outline reach before assuming the new path will save time. Keep the current path available for small workloads. A more readable outline may still justify an explicit quality option.

#### Stage 1 reproduction

- [Headless fixture](../../../src/plugins/viewer/tests/offscreen/colour/outlines.rs) and [direct draw](../../../crates/bevy_animated_pointclouds/src/render/draw.rs) at `6cc58e2` plus the working changes. RTX 5070 Ti, Vulkan 617.42, 4× MSAA, 45° vertical FOV, sRGB target. Vertex skinning, direct submission, no compaction, dark viewer background, UI and sticks hidden. Widths 1.5 and 1.9 world units, bias 2.5. Only the diagnostic render camera receives `MainOnlyBillboards` in B. No change to indirect, ownership replay, surface opacity or normal viewer settings.
- Build with `cargo test --release --locked -p animatrwr --features visibility-probe --lib --no-run`. Set `RWR_DIR`, `RWR_OUTLINE_HEIGHT=600|1080`, `RWR_OUTLINE_MODE=reference|main`, `RWR_CAMERA_PASS=visual|wall|gpu` and a fresh `RWR_CAMERA_OUTPUT` for visual runs. Use `python tools/gpu-benchmark/supervise.py --case <label> --backend vulkan --peak-mib 3328 --resize-mib 512 --reserve-mib 2048 --deadline 240 --output <fresh-target-dir> -- <test-exe> --ignored hardware_outlines --nocapture --test-threads=1`. Allow the 3,072 MiB Low workload plus 256 MiB for HD targets and staging, with an additional 512 MiB resize allowance.
- [Timing CSV](../ref/plan_00033_1d.csv). For each resolution and pass, run A/A, A/B, B/A in fresh processes. Measure 120 frames per scene after 60 settling frames. No capture during timing. All 24 timing processes recovered, peaking at 510 MiB above idle. The profiles collected 4,320 fresh GPU samples with no missing timestamps. The paused single view hides the other 273 grid characters, so its CPU cost includes the loaded grid. These measurements do not predict displayed FPS. DX12, High and interactive checks remain outside this reference.
- Open `target/screen-space-outlines/6cc58e2/review/index.html` locally with its two PNG directories. Raw captures and supervision logs are beside `review/`. The [original manifest](../ref/plan_00033_1a.json) uses paths relative to `original/vulkan/reference/`. Use the [capture workflow](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) with `experiments/screen-space-outlines/6cc58e2/settings.json` and `--input animations=<vanilla-models>/soldier_animations.xml`. The timing binary SHA-256 was `ac0e653c5d04fe7440986524c10e3dced0f8cd05a9b6e59c279327d6d73927f5`.

**Final verification.** After the draw helper and trace cleanup, test binary `4f6d3eea6a5970da56ee1f38b5a1be1bdb696f6a20981790a08555165b910eba` reproduced all 72 two-layer and 72 main-only captures byte for byte. The plugin test run passed 170 tests with 105 ignored. Formatting and the default release library check passed. Targeted Clippy still reports existing warnings. Timings above use the earlier paired build.

## Stage 2 — Capture a reusable surface

Use the [hardware visibility experiment](../archive/plan_00035_surface_storage.md#3e5e--hardware-visibility) to supply main-only samples first. Keep geometry, pose, camera, clipping and tie order fixed. High’s compaction mask identifies possible contributors. The contour pass needs the actual winning surface even when compaction is bypassed.

**2A · Independent hardware control**

- [x] Render the same scene with the current two layers and with one main billboard per point. Compare the main-only surface against an independent main-only hardware colour and depth reference. Simply discarding outline winners from the two-layer image can hide the main samples behind them.

**2B · Per-sample ownership**

- [x] Record the following information for each covered sample. Demonstrate that the compact representation and its lookup tables can supply it. Document any extra storage and the cost of reading neighbouring tiles.

| Information | Rule to verify |
| --- | --- |
| View, pixel and MSAA lane | Keep all four lanes through ownership and shading. Use 1× for isolated checks. Never average integer IDs. |
| Cloud instance and local point | Resolve the point page and style through the owning instance. Two characters sharing geometry may have different poses, opacity and outlines. |
| Depth and coverage | Keep reverse-Z ordering, opaque rejection and deterministic ties. Distinguish empty from valid zero depth. Derive linear view depth for contours and unbiased depth for fading. |
| Independent contributions | Preserve one nearest point per cloud per sample before applying opacity. Zero opacity reveals other clouds behind it while deeper voxels of the same cloud stay hidden. |
| Outline source | Track main versus outline in the two-layer reference. For a generated edge, retain its source owner, sample and depth separately from the destination. |

**2C · Coverage and occlusion**

- [x] Compare thin edges, touching characters, empty tiles, two overlapping fades and wall occlusion. Map missing outline-only coverage separately from incorrect main ownership. Identify silhouette gaps where a point has no main sample to seed an outline.

**2D · GPU cost and memory**

- [x] Measure the cost of producing and reading winners against the current path before adding contour work. Include directory, winner and output allocations. Compare shared gathering with [D.6](plan_00018_voxel_rendering.md#7c7d6-results) only under matched conditions.

**Checkpoint A** — Review the sample data, main-only parity, lost outline coverage and memory budget. Agree which differences the contours should recover. Keep [surface opacity](plan_00018_voxel_rendering.md#7c3--fade-the-winning-surface) independent of compaction.

### Stage 2 results

**Recommendation for Checkpoint A.** Keep the 8-byte per-cloud winner and all four MSAA lanes. Start the Stage 3 reference on covered pixels, with neighbour access across tile boundaries. Compare against the two-layer control at every distance. Keep the existing path available and test a restricted composition region before considering adoption. The cost of scanning and writing a full viewport already exceeds the single-character budget before any contour work.

#### What survived the hardware comparison

The [offscreen trial](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines.rs) freezes one extraction. It draws the existing two instances, then shortens each range to the even main instance, preserving the character slot. A separate unscissored draw uses the ordinary posed colour pipeline with its own RGBA16F and Depth32Float attachments. The candidate uses hardware owner/depth, sparse gathering and compact ordering from Plan 35. It diverts the visible draws before compaction. Both paths share the same poses and vertex math, so this checks surface handling rather than skinning.

- **16 cases at two sizes.** All 81,715,200 viewport sample locations passed. Front depth matched bit for bit. Visible linear channels matched the hardware reference quantised back to RGBA8 within 0.0005 after half-float storage. Empty and wall-rejected overlay samples were zero. Individual draws in the two-cloud cases also matched isolated hardware depths. Only the frontmost combined depth was checked against hardware on the grids.
- **Ownership.** Each 8 × 8 tile spans 256 samples. The per-view draw job maps screen tile to slot, point page, point offset, character and posed centres. Each 8-byte entry stores f32 reverse Z and u32 owner. Negative depth means empty, zero can be valid. Subtract one from a nonzero owner, then shift right once for the local point. The low bit distinguishes the original layers. A generated contour will still need to retain its source separately from the destination.
- **Depth.** For infinite reverse-Z perspective, positive view distance is the projection near value divided by positive device depth. Handle zero separately. Use the main surface for contours and the original posed height for fades. An isolated one-sample CPU check covered reverse-Z reconstruction, empty and zero depth, ties and an outline hiding a main sample. GPU checks used 4× throughout.
- **Opacity and obstruction.** At 1080p the agent and panda shared 60,123 samples. Two half-opacity layers, then each cloud hidden independently, agreed with CPU composition in camera-depth order. The synthetic arms checked touching edges and exact ties. The later draw won ties. The opaque wall blocked 362,751 front samples and left 456,549 overlapping lanes visible. The [lookup probe](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/neighbours.wgsl) matched CPU checksums including 5,069,288 occupied neighbour reads across tile boundaries.

#### Coverage lost when the outline geometry is removed

Open `target/screen-space-outlines/1b2402c/review.html` locally. Amber marks main samples exposed underneath the original outline. Cyan marks samples that became empty. Pink means both changes occurred at one pixel. Classify independently per cloud before wall rejection or opacity. A point with no main winner anywhere cannot supply its own colour or identity to a new outline, although another nearby point may cover the gap.

| 1920 × 1080 | Main samples exposed | Samples left empty | Points winning only as outlines |
| --- | ---: | ---: | ---: |
| Near agent | 24,148 | 49,509 | 0 |
| Distant agent | 2,903 | 6,650 | 3 |
| Agent and panda | 32,019 | 59,222 | 2 |
| Full grid · 274 visible | 7,540 | 14,114 | 7,786 |
| Partial grid · 211 visible | 53,370 | 103,594 | 1,538 |

[Coverage metrics and allocation summaries](../ref/plan_00033_2c.csv) include SHA-256 hashes of the raw byte maps. At 800 × 600 the full grid loses 5,874 outline-only points. Retain the forearm boundary and separation at the boots as visual goals. Judge distant outlines by legibility, since exact source recovery from main winners alone is impossible in some places.

#### GPU cost before generating contours

All times in ms. Each figure averages two block medians. Direct draws use a single full-view hardware colour and depth target. Gather includes the independent hardware owner rasters and sparse writes. Order reads winners and writes the packed four-lane overlay across the viewport. Surface measures gather through order together. The last column is a separate centre-plus-four-neighbours checksum pass over allocated tiles.

| View | Direct two layers | Direct main | Gather main | Order main | Surface main | Five lookups |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 800 × 600 · near | 0.0214 | 0.0168 | 0.0243 | 0.0511 | 0.0754 | 0.0141 |
| 800 × 600 · full | 0.4317 | 0.1663 | 0.1963 | 0.0512 | 0.2475 | 0.0142 |
| 800 × 600 · partial | 0.2598 | 0.1099 | 0.1614 | 0.0531 | 0.2142 | 0.0224 |
| 1920 × 1080 · near | 0.0427 | 0.0366 | 0.0507 | 0.2006 | 0.2514 | 0.0219 |
| 1920 × 1080 · full | 0.3885 | 0.1662 | 0.1980 | 0.1976 | 0.3956 | 0.0193 |
| 1920 × 1080 · partial | 0.5572 | 0.2248 | 0.3607 | 0.2703 | 0.6312 | 0.0613 |

Adding four neighbour reads to the centre probe cost about 0.0060 ms on the 1080p full grid. Partial-grid deltas ranged from 0.0015 to 0.0137 ms as probe order changed. This measures lookups with checksum writes, not a finished filter. The surface path still needs final blending. These isolated GPU intervals exclude CPU work, skinning, presentation and the rest of the camera. Do not add them to Stage 1 timings or extrapolate to live High. D.6 used different draws and storage, so use the in-process controls here.

**Memory.** At 1080p the reused owner and depth attachments cost 63.28 MiB together. The packed output costs another 63.28 MiB. At 800 × 600 each allocation is 14.65 MiB. The 1080p full and partial grids reserve 4.79 and 19.37 MiB for winners respectively, plus 15,180 / 69,956 bytes for instance slots, 38,288 / 54,028 bytes for screen bins and 8,768 / 6,752 bytes for rectangles. Gather and ordering also upload 64 bytes per draw per job table. The reference attachments, audit buffers and checksum scratch are diagnostic costs. The probe reserves four bytes per sample for checksums. No extra per-winner field was needed for these reads.

#### Stage 2 reproduction

- Revision `1b2402c` plus test changes, release test binary SHA-256 `d2ec98cc6efb7c5ab731c8fc177f508162b67fb88c7d6abaceee2429106dd748`. RTX 5070 Ti, Vulkan 617.42, 4× MSAA. The installed vanilla roster had 274 characters. Use `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe --lib --no-run`. Set `RWR_DIR`, `RWR_CAMERA_HDR=1`, `RWR_OUTLINE_HEIGHT=600|1080`, `RWR_OUTLINE_CASE=near|far|full|partial|pair|touch|tie|wall` and `RWR_OUTLINE_PASS=audit|gpu`. Optional `RWR_OUTLINE_MAP` names a fresh binary map for audit. Its pixel bits are unchanged main (1), exposed main (2) and empty (4).
- Run `python tools/gpu-benchmark/supervise.py --case <label> --backend vulkan --peak-mib 4096 --resize-mib 512 --reserve-mib 2048 --deadline 240 --output <fresh-directory> -- <test-exe> --ignored outline_surface_trial --nocapture --test-threads=1`. Start with a 513 × 387 pilot using height 387. A pilot without synchronised memory boundaries was rejected. After adding the boundaries the pilot, 16 audits and six profiles passed and recovered.
- [GPU block medians and p95s](../ref/plan_00033_2d.csv) use 12 warm-ups and 48 measured replays in each of four blocks, two layers → main → main → two layers. Reverse the lookup order halfway through. Both modes share the larger measured tile demand plus 10% spare. The supervisor brackets manual submissions with completed Bevy updates. No frame readback inside the measured intervals.
- Formatting and default release library checks passed. The release plugin suite passed 171 tests with 106 ignored. Targeted Clippy finished with existing warnings. The interactive viewer and DX12 were outside this Vulkan experiment.

## Stage 3 — Draw internal contours

- [x] Build an exhaustive local reference up to 5 px. Compare linear view depths within one character. Let a nearer forearm place a contour on a farther torso, preserving the forearm's own colour.
- [x] Test depth gap, slope rejection and projected voxel spacing. Use bone identity as a diagnostic cue. Check for false seams on continuous surfaces and instability at oblique angles. The existing depth bias and a depth-gap threshold need separate calibration.
- [x] Retain a D-only external dilation control at 2, 5 and 10 px to measure what the distance field adds.

### Stage 3 results

**User review.** The contours and outlines are good enough to compare implementations. Defer visual tuning until later.

**Carry a 2.5 world-unit gap into Stage 4.** Compare the same round search at fixed radii of 2 px at 800 × 600 and 3 px at 1920 × 1080. Include 5 px as a stress case. Keep projected spacing as a separate comparison during zoom. These settings give us repeatable controls while we assess which edges to preserve at Checkpoint B.

[Open the local comparison](../../../target/screen-space-outlines/a71a1f5/review.html) in a browser. The left panel shows both hardware layers. The centre starts from the main layer alone. Turn Internal and Exterior off to verify the clean input, then enable them separately. The right panel distinguishes bone changes, overlap with the original internal edges and the untouched main layer. Use 1× to inspect pixels. The offline page reconstructs linear colour from the captured samples over a dark background. Its stepped strips cannot establish stability at playback speed.

#### Where the line goes

The [test shader](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/contours.wgsl) searches the original sparse winners of one character, independently in each of four MSAA lanes. An internal mark requires a covered destination and a nearer source with enough linear view-depth separation. A forearm can draw on the torso without masking the forearm itself. The nearest qualifying source wins, with ties resolved by depth then row order. Bone identity only colours the diagnostic. An empty destination can receive an exterior mark from the separate 10 px search, including across tile boundaries.

The [capture manifest](../ref/plan_00033_3a.csv) records sample counts, CPU comparisons and SHA-256 for each binary capture. The [radius sweep](../ref/plan_00033_3b.csv) compares each mask with the equivalent hardware samples. The table gives mean intersection over union across seven stills per resolution. Agreement measures similarity to the old look. It cannot identify the most readable result on its own.

| Internal rule | 800 × 600 | 1920 × 1080 |
| --- | ---: | ---: |
| 1.5 units, 2 px | 0.440 | 0.405 |
| 2.5 units, 2 px | 0.748 | 0.560 |
| 2.5 units, 3 px | 0.612 | 0.748 |
| 4 units, 2 px | 0.513 | 0.359 |
| 2.5 units, 20% of projected voxel spacing clamped to 1–5 px | 0.625 | 0.776 |

- **Oblique and crossed limbs.** A gap of 1.5 adds speckles on the cap and seams along the arm. At 4 the hand loses detail. At 2.5 and 2 px the crossed pose shares 3,965 of 4,412 old internal samples at 600p. The cowboy brim also needs same-bone edges. Rejecting all such edges would erase useful detail.
- **Slope.** Raising the gap by one unit per projected spacing beyond the first removed 457 of 94,491 internal samples at 5 px across the 600p stills and none at 1080p. Keep the simpler rule for now. The old billboard depth bias remains independently configured.
- **Motion.** At 600p the fixed 2 px rule averaged 0.807 on orbit and 0.800 on running. Scaling improved zoom overlap from 0.611 to 0.698, but the last two zoom steps jumped from 2,377 to 4,858 marks against 4,082 to 7,147 hardware marks. Test finer zoom steps around discrete disk radii before adopting this rule.
- **Exterior control.** The 2, 5 and 10 px masks use squared distance to the closest occupied sample. At 600p the 5 px cowboy outline emphasises the brim and the 10 px panda outline thickens the entire silhouette. Keep all three for comparison with the future distance field.

#### Stage 3 reproduction

Use the [Stage 2 release build and supervisor](#stage-2-reproduction) with `RWR_OUTLINE_PASS=contours` and `RWR_CONTOURS` set to a fresh output file. Choose `near`, `far`, `oblique`, `side`, `crossed`, `cowboy` or `panda` at heights 600 and 1080. For motion use `orbit-0` through `orbit-6`, `zoom-0` through `zoom-6` and `play-0` through `play-6` at height 600. Each 20-byte diagnostic record stores lane index, main and original linear RGBA bytes, six squared distances, destination bone and original outline flag. Distance zero means no source. Bit 7 on an internal distance indicates a different bone. The production winner remains 8 bytes.

- `a71a1f5` plus test changes, Vulkan on RTX 5070 Ti, 4× MSAA. Binary SHA-256 `6cc44648ab9c0b503714f334d565e7fd7dfb04e95ad461d552f122dc24fb95a8`. The odd-size pilot, 35 cases and repeat completed. The four near/far coverage hashes matched Stage 2. Repeating the 600p near capture gave identical bytes.
- The CPU checked eligibility of all returned sources and independently searched 741,059 sampled cases across the six variants. No mismatches. The release plugin suite passed 173 tests with 106 ignored. Formatting passed. Clippy completed with existing warnings.
- Local helpers under `experiments/screen-space-outlines/a71a1f5/` generated the offline page and tables. This isolated Vulkan reference leaves the viewer, exports and production shaders unchanged. Timing the alternatives, testing multiple clouds and checking DX12 remain separate work.

## Stage 4 — Compare tiling and separable dilation

- [x] Compare direct neighbourhood search, tiled direct search, horizontal then vertical dilation, and a fused tiled version. Separate edge detection from expansion. Check owner and depth at the destination. A single horizontal winner can discard a valid vertical candidate.
- [x] For a 16 × 16 output tile and radius 5, cooperatively load a 26 × 26 region including the halo. Synchronise, produce 16 × 26 horizontal results, synchronise again and write the vertical result. Keep partial tiles participating in barriers. Test odd viewport sizes and tile boundaries.
- [x] At eight bytes per element, the two shared arrays need 8,736 bytes before extra state or padding. Check per-workgroup limits independently of VRAM. Compare 676 input loads per tile with 30,976 naive lookups. Measure actual time, cache effects and occupancy where available.
- [x] Compare a square mask with a round reference. Two 11-tap passes reproduce square binary dilation. Test depth-aware ownership and round corners separately.

See NVIDIA's [Image Convolution with CUDA](https://developer.download.nvidia.com/assets/cuda/files/convolutionSeparable.pdf) for cooperative tile loading and halo reuse. Dilation selects candidates, whereas convolution accumulates weighted samples. See also the [WGSL barrier rules](https://www.w3.org/TR/WGSL/#workgroupBarrier-builtin).

**Checkpoint B** — Choose the simplest internal method that preserves the accepted contours in stills and motion. Retain tiled direct search if separability loses important edges.

### Stage 4 results

**Checkpoint B approved.** Carry tiled direct search forward for internal contours. It preserved every source pixel and cut the isolated search time by 29–45% across the 16 measured pose, resolution and radius combinations. Keep the exhaustive disk as the oracle. Retain the fused variant for comparison where exact source selection matters less. Leave visual tuning for later.

[Open the local comparison](../../../target/screen-space-outlines/b570783/review.html). The left panel shows the exact disk, the middle shows the separable result and the right highlights missing samples in amber and changed source pixels in cyan. Try Distant agent at the reference radius and Running 1/7 at 5 px with Missing marks. The latter exposes gaps along the underside of the arm. Exterior starts off and uses the same Stage 3 mask in both panels when enabled.

#### Accuracy and cost

The [test kernels](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/contours/dilation.wgsl) read one frozen main-only character per case. Each sample lane retains its own source. All four methods check the 2.5-unit depth gap at the final destination. Direct and tiled direct inspect every eligible offset. Split and fused keep the frontmost source per row. Split writes these rows to a separate buffer, while fused shares them within the workgroup.

- **Exact disk.** The [70 comparisons](../ref/plan_00033_4a.csv) cover all 35 Stage 3 captures at the reference width (2 px at 600p or 3 px at 1080p) and 5 px. The saved Stage 3 hashes matched before comparison. All disk destinations and squared distances matched the saved masks. Direct and tiled direct agreed with the Stage 3 source lookup, including 129,103 marks across 16 px tile boundaries.
- **Separable disk.** Split and fused agreed exactly with one another. At the reference widths they missed 3,330 of 225,976 marked samples (1.47%) and switched the source voxel on 11,460 others. At 5 px they missed 11,527 of 535,117 (2.15%) and switched 71,229. The largest loss was 6.49% on Running 1/7 at 5 px. A foreground corner outside the disk can win a row and displace an eligible inner source. The vertical check discards the corner after the inner source is gone.
- **Square control.** At a fixed depth gap the frontmost row choice preserved the square mask in every case. It still selected a different voxel on 98,644 samples. Square corners added 110,558 marks relative to the disks across both widths. A black line can conceal a change that would affect per-voxel colour or opacity.

[GPU timestamps](../ref/plan_00033_4b.csv) below are medians of four block medians in microseconds for the round search. Each block used 12 warm-ups and 48 measured repetitions, balancing position and predecessor. The split interval includes both dispatches. The frozen extraction, gathering, readback, shading and presentation are outside the intervals. These figures apply to one cloud on Vulkan and do not predict whole-frame or grid performance.

| Scene | Height | Radius | Direct | Tiled direct | Split | Fused |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Near | 600 px | 2 px | 28.53 | 16.16 | 35.66 | 18.24 |
| Far | 600 px | 2 px | 14.11 | 10.08 | 16.18 | 10.00 |
| Near | 1080 px | 3 px | 123.87 | 75.79 | 84.38 | 47.41 |
| Crossed | 1080 px | 3 px | 125.30 | 83.95 | 113.76 | 65.30 |
| Near | 1080 px | 5 px | 301.84 | 165.86 | 103.44 | 67.65 |

At radius 5 a 16 × 16 group loads 676 halo entries per lane. The 30,976 figure assumes all 256 destinations read an entire 11 × 11 square. The actual direct disk has 81 sites including its centre, skips empty destinations and prunes by best distance. The lookup ratio therefore overstates the timing benefit. The fused arrays reserve 5,408 + 3,328 = 8,736 bytes of workgroup storage. The fixture checks device limits separately. Split needs 32 bytes of intermediate storage per rectangle pixel at 4× MSAA. Cache and occupancy counters were unavailable, so timings alone cannot attribute the gain to either.

#### Stage 4 reproduction

Use the [Stage 2 build and supervisor](#stage-2-reproduction) and [Stage 3 cases](#stage-3-reproduction). Revision `b570783` plus test changes, RTX 5070 Ti, Vulkan 617.42, 4× MSAA. Release test SHA-256 `fb86961f83b121d43dc745cb28c73baa0663eb7146d56ca6efb131b2d75a99d5`.

- Set `RWR_OUTLINE_PASS=dilation` and optionally `RWR_CONTOURS=<fresh-directory>/samples.bin`. The [test](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/contours/dilation.rs) saves `samples.rN.bin` with three little-endian u32 words per exact mark, in order of screen sample. They hold destination pixel × 4 + lane, exact source pixel and separable source pixel (u32 maximum if absent).
- Use `RWR_OUTLINE_PASS=dilation-gpu` separately for near, far, oblique and crossed at both resolutions. The first correctness pilot requested a timing boundary without timing admission. The supervisor stopped it and confirmed recovery. After restricting those boundaries to timing runs, both 513 × 387 pilots, all 35 comparisons and eight timing runs passed and recovered. The correctness pilot included a 159 × 320 rectangle with partial workgroups.
- Local helpers and the offline page live under `experiments/screen-space-outlines/b570783/` and `target/screen-space-outlines/b570783/`. Formatting passed. The release plugin suite with `visibility-probe` passed 175 tests with 106 ignored. Clippy completed with existing warnings and none in the changed modules. Production rendering is unchanged.

## Stage 5 — Build the external distance field

### Compare edge sharpness

The [original shader](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl) rasterises larger axis-aligned squares around the same projected centres. The Stage 3 reference expands sampled coverage with a disk. At 1 px the disk includes four axial neighbours and omits all four diagonals. This can cut corners. A square can also close intentional gaps. Compare both on the same visible samples.

- [x] Compare the original quads, main only, tiled disk and tiled square at native 1× and integer magnification. Avoid fractional Fit scaling for judgement. Keep the same camera, pose, four sample lanes and 2.5-unit internal gap across the new variants. Disable the hardware outline layer for all new variants. Inspect internal and external edges independently.
- [x] Try 1 and 2 px internal and 2, 3 and 4 px external per side. Match width along straight edges before judging corners. Check the cowboy brim, diagonal forearm, shoulder and boot gap in stills and slow motion. Separate missing corners, false interior seams and shimmer. Keep wider masks as stress controls or effects.
- [ ] If sampled edges still break up, use the winning voxel ID to recover its projected centre and half-width. Test the expanded square against actual sample positions before resolving colour. Check hidden and offscreen seeds against the hardware control. A point without a winning main sample cannot seed this path.

#### Square dilation results

**Visual review approved.** Use tiled square dilation as the reference for narrow, pixel-art outlines. Defer projected billboard reconstruction unless visible gaps persist. Start distant characters at 1 px internal and 2 px external. Try 2 and 2 px on the near 600p character, then 2 and 3 px at 1080p. Keep 4 px as a heavier option. Treat these as visual starting points. No automatic distance rule or viewer change was introduced.

[Open the offline comparison](../../../target/screen-space-outlines/65a6492/review.html). Drag any panel to pan all three. Try Cowboy at 4× for the hat brim, Near agent at 2× for the forearm and Distant agent with both internal widths. Set Left to Square additions to see which corners restore the original coverage. Turn either line off independently or compare both off against Main only.

The square restored the hard corners at the brim and glove. The diagonal contour follows the individual voxel steps more closely. The oblique shoulder showed no continuous false seam in the inspected poses. At 4 px the near agent's boots still separated, though the outline encroached on the gap. Small surface details still differ from the enlarged quads. The seven-step orbit, zoom and playback strips allow pose comparisons but cannot rule out shimmer at full speed.

[Sample masks and hashes](../ref/plan_00033_5a.csv) cover the same 35 inputs as Stage 3. Higher intersection over union means closer agreement with the hardware coverage for that layer. The old width varies with depth. Only the disk and square have identical axial reach. Their diagonal reach differs by design.

| Case | Width | Disk | Square |
| --- | ---: | ---: | ---: |
| Near 600p internal | 2 px | 0.749 | 0.849 |
| Near 600p external | 2 px | 0.856 | 0.920 |
| Distant 600p internal | 1 px | 0.675 | 0.725 |
| Distant 600p internal | 2 px | 0.451 | 0.337 |
| Seven 1080p stills, mean external | 3 px | 0.791 | 0.826 |
| Seven 1080p stills, mean external | 4 px | 0.743 | 0.714 |

The square increased internal agreement in 62 of 70 pose and width comparisons. On the distant 600p agent both 2 px exterior masks extended beyond the hardware reference, consistent with the goal of a more readable silhouette at range. Similarity to the old outline alone does not decide visual quality.

**Reproduction.** Use the [Stage 3 cases](#stage-3-reproduction) with `RWR_OUTLINE_PASS=edges` and a fresh `RWR_CONTOURS` path. The [paired shader](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/contours/dilation.wgsl) reads main-only winners once per tile and measures both distances per MSAA lane, including exterior pixels beyond the character bounds. It stores two little-endian u32 words per retained sample. The first is the viewport pixel index × 4 + lane. The second holds squared Euclidean distance and Chebyshev radius in successive bytes (255 if absent) and bit 16 for main coverage. This is a mask experiment. Source tie-breaking and the cost of each method need separate tests.

- `65a6492` plus diagnostics, Vulkan on RTX 5070 Ti, 4× MSAA. The supervised 513 × 387 pilot, 35 poses and two repeats passed. Stage 3 source hashes matched before reuse. Every tested disk mask matched the corresponding saved samples and all 600p internal 2 px square counts matched Stage 4. The CPU independently checked a subset of the distances.
- Release test binary SHA-256 `e9ed9e70448a1f40127fb7c86e5f8da25832aa65e1f6c7a1735e5f31307c2609`. The near 600p mask repeated byte-for-byte, including after isolating the extent checks and strengthening assertions. Formatting passed, 175 plugin tests passed and 106 were ignored. Clippy reported existing warnings outside the changed files. Local helpers are under `experiments/screen-space-outlines/65a6492/`.

### Distance field experiment

Keep exact tiled square dilation as the narrow-outline control. Measure whether the field is worthwhile at 2–4 px separately from its value for wider effects.

- [x] Extract visible boundary seeds. Store screen coordinates so composition can retrieve owner, depth and colour from the original surface. Define how a seed identifies the correct sample at mixed-coverage pixels.
- [x] Implement bounded [jump flooding](https://www.comp.nus.edu.sg/~tants/jfa/i3d06.pdf) with one nearest seed. Start with jumps of 16, 8, 4, 2 and 1 px. Clamp final reach to 16 px. Compare Euclidean and square distances for the voxel aesthetic.
- [x] Build a slow exhaustive reference over the same radius with deterministic ties. Compare distance error, missed outlines, incorrect owners and frame-to-frame flicker. JFA is approximate.

### Distance field results

**Stage 5 decision.** Use exact tiled dilation for ordinary contours and reserve jump flooding for wide glows and selection effects where a small error is acceptable. Keep square dilation for internal contours. Prefer Euclidean distance for exterior edges and glows, retaining square as the sharp-corner comparison. Test competing characters in Stage 6 before choosing how to assign styles. This experiment used one character at a time and left the viewer and exports unchanged.

[Open the local comparison](../../../target/screen-space-outlines/2c08fe2/review.html) · [Accuracy and capture hashes](../ref/plan_00033_5b.csv) · [GPU timings](../ref/plan_00033_5c.csv)

The page previews solid colour or an illustrative glow over saved main-only samples. For a visible error, select Orbit 1/7, 16 px, Square, Solid and 8×. Centre on pixel (352, 263) at 800 × 600. The red mark identifies one missing MSAA sample at the outer limit. The other square miss was at the same pixel in Running 6/7, in a different lane.

#### Accuracy on 35 poses

| Radius | Metric | Exact exterior samples | Missed | Different seed | Different voxel | Farther | Largest excess |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 2 px | Square | 541,642 | 0 | 29 | 6 | 0 | 0 px |
| 4 px | Square | 1,055,036 | 0 | 68 | 14 | 0 | 0 px |
| 16 px | Square | 3,973,442 | 2 | 375 | 106 | 0 | 0 px |
| 2 px | Euclidean | 490,531 | 0 | 0 | 0 | 0 | 0 px |
| 4 px | Euclidean | 947,002 | 0 | 29 | 6 | 29 | 0.592 px |
| 16 px | Euclidean | 3,508,403 | 1 | 197 | 130 | 157 | 0.877 px |

No false positives. Seed, voxel and distance differences overlap and exclude misses. A different source pixel can belong to the same voxel. Equal square distance preserves uniform shading but can change per-voxel styling.

Across the three seven-pose strips, compare only screen samples inside the exact outline in both successive poses. Square misses appeared or disappeared 0, 0 and 3 times at radii 2, 4 and 16 px, respectively. Voxel disagreement changed 4, 8 and 103 times where both outputs were present. These are indicators of possible flicker. The strips do not measure perceived flicker during continuous playback.

#### GPU cost

Median GPU time across eight cases for both metrics, in microseconds. The ratio uses paired cases. All eight agreed on the faster method at each radius, for both metrics.

| Radius | Metric | Exact tiled | Jump flood including seeds | Median jump / exact |
| --- | --- | ---: | ---: | ---: |
| 2 px | Euclidean | 16.3 µs | 54.2 µs | 3.32 |
| 4 px | Euclidean | 23.4 µs | 76.2 µs | 3.29 |
| 16 px | Euclidean | 600.3 µs | 147.5 µs | 0.27 |
| 2 px | Square | 18.3 µs | 54.3 µs | 3.09 |
| 4 px | Square | 29.5 µs | 76.8 µs | 2.69 |
| 16 px | Square | 583.2 µs | 149.6 µs | 0.28 |

Near, distant, crossed and oblique poses at 800 × 600 and 1920 × 1080. Each case uses the median of four block medians with balanced ordering, 12 warm-ups and 12 measured iterations per block. GPU timestamps cover field construction on a frozen surface. They exclude gathering, shading, readback and the rest of the frame. The exact kernel returns a source pixel as well as coverage. A mask alone may cost less. The crossover between 4 and 16 px remains unmeasured.

#### Method and reproduction

- Use the [Stage 3 cases](#stage-3-reproduction) with `RWR_OUTLINE_PASS=field` for accuracy and `field-gpu` for timings. Give `RWR_CONTOURS` a fresh path such as `samples.bin`. The [test](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/contours/field.rs) writes `samples.r{2,4,16}.bin`. Each record holds six little-endian u32 values. First comes pixel × 4 + lane, then exact and approximate source pixel IDs for Euclidean and square distances, then changed-voxel bits 0 and 1 respectively. A missing ID is `u32::MAX`. Both metric rows share a hash and CPU check count.
- The [shader](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/contours/field.wgsl) keeps the original 4× MSAA lane. The exact 16 × 16 tile search reads all occupied samples in reach. Jump flooding seeds covered samples with an exposed axial neighbour, then halves the step from the requested radius through 1 px. Propagate through the body and reject occupied or out-of-range destinations at the end. Break square ties by Euclidean distance, then use the lowest screen pixel ID for both metrics.
- Clip the expanded character rectangle to the viewport. One seed buffer costs 16 bytes per pixel across four lanes. Jump flooding alternates two buffers. The largest tested rectangle, 829 × 886, needed 11.2 MiB per buffer or 22.4 MiB together. The supervised series peaked 747 MiB above whole-board idle including other allocations. All runs passed recovery.
- `2c08fe2` plus test changes, RTX 5070 Ti, Vulkan 617.42. Release test binary SHA-256 `31cf2828ed7f8dde07f2a686313ad0195d8ac50e12e13b91a5f7538912bf50f6`. The two 513 × 387 pilots passed. All 70 saved Stage 3 and 5A inputs matched their hashes. Exact 2 and 4 px masks matched Stage 5A. All 238,671 sampled CPU comparisons passed. The near 600p repeat matched byte-for-byte at every radius.
- Formatting passed. Release plugin tests with `visibility-probe` passed 177 with 106 ignored. Clippy reported existing warnings outside the changed files. Local analysis and capture scripts are under `experiments/screen-space-outlines/2c08fe2/`. DX12 and multi-character interactions remain untested here.

### Glow comparison

Use the same frozen main surface, 16 px Euclidean reach and linear cyan tint. Compare only the glow. Retain the exact square internal and Euclidean external contours at full resolution.

- [x] **A** — Full-resolution jump flooding, Gaussian falloff and separable blur.
- [x] **B** — Half-resolution jump flooding and Gaussian falloff, then bilinear upsampling.
- [x] **C** — Add a separable blur at half resolution before upsampling.
- [x] Compare matched PNGs, silhouette preservation and GPU times including reconstruction. Keep a full-resolution unblurred control.

#### Glow results · `2bffe5c` plus test changes

[Near agent](../../../renders/glow-2bffe5c/600-near-comparison.png) · [Elbow at 4×](../../../renders/glow-2bffe5c/600-near-elbow.png) · [Cowboy](../../../renders/glow-2bffe5c/600-cowboy-comparison.png) · [Distant agent](../../../renders/glow-2bffe5c/600-far-comparison.png) · [Capture hashes](../ref/plan_00033_glow_captures.csv) · [Timing blocks](../ref/plan_00033_glow_timings.csv)

**Visual review approved.** Carry C forward for wide glows. Run Euclidean jump flooding and Gaussian falloff at half resolution, apply a separable blur, then upsample bilinearly. Keep solid contours at full resolution. Retain A as the full-resolution reference and B as the unblurred half-resolution control. At native size the differences are small. At 4× the elbow shows a smoother outer corner with C. The solid contours are identical by construction. C had slightly lower mean absolute weight error against A in all three stills, but a larger worst-case error. Check movement, adjacent colours and foreground blockers before adopting a default.

| Path | Median GPU time | Near 600p | Crossed 1080p |
| --- | ---: | ---: | ---: |
| A · Full with blur | 185.4 µs | 151.4 µs | 518.0 µs |
| B · Half with bilinear reconstruction | 69.6 µs | 63.3 µs | 147.5 µs |
| C · Half with blur and bilinear reconstruction | 86.0 µs | 79.7 µs | 176.3 µs |
| Full without blur | 153.4 µs | 124.8 µs | 437.5 µs |

B was fastest in all eight cases. C took 24% longer than B and 47% of A's time by median paired ratios. Same eight Vulkan cases as Stage 5, four balanced blocks of 12 warm-ups and 24 measured iterations each. Timestamps include seeding, jump flooding, falloff, optional filters and any reconstruction. They exclude gathering, readback and final colour composition. The experiment reuses two full-size buffers across all variants, so these timings establish no allocation saving.

**Reproduction.** Use the [Stage 3 supervisor and cases](#stage-3-reproduction) with `RWR_OUTLINE_PASS=glow` or `glow-gpu`. With `RWR_CONTOURS=samples.bin` in a fresh output directory the [test](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/contours/field/glow.rs) writes `samples.{full-blur,half,half-blur,full}.bin`. Read four f32 weights per pixel in the logged `glow_window` rectangle. The [shader](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/contours/field/glow.wgsl) seeds all occupied samples. Half resolution retains any covered source in each viewport-aligned 2 × 2 cell per lane. The Gaussian has σ = 6 px, tapered from 12 to 16 px before filtering. Blur uses [1, 2, 1] / 4 on each axis. Reconstruction uses bilinear storage-buffer taps.

- For the local PNGs, mix linear cyan (0.045, 0.79, 1) over `#1a1a1e` with 90% × weight. Place the saved main and sharp black masks over it per lane, average in linear light and encode sRGB. Internal width is 2 px near and 1 px far. External width is 2 px. The local exporter and checks are under `experiments/screen-space-outlines/2bffe5c/`. Only the glow weight is generated by these GPU trials.
- Release binary SHA-256 `3cc7f67580a7ff3d28c457d7000b5e43dfeb4a9e647e780d89533e91374a53be` before a formatting-only lint fix. RTX 5070 Ti, Vulkan, 4× MSAA. The initial pilot caught a buffer parity assertion. Corrected the destination after fusing falloff into the last jump. Fresh odd-size capture and timing pilots passed, all runs recovered and the main series peaked 741 MiB above whole-board idle.
- Verified 18 source hashes, all four near-agent repeats and nine previous field hashes. Independent checks of 16,260 filter outputs agreed within 0.000001. Release plugin tests passed 178 with 106 ignored. Formatting passed. Clippy reported existing warnings outside the changed files.

## Stage 6 — Resolve competing outlines

Use [glow variant C](#glow-comparison) for soft effects in these comparisons. Keep owner IDs and depth separate from the filtered glow.

**Working rules for Checkpoint C.** Generate one nearest exterior seed per style and sample. Reject wall-hidden sources and destinations. The nearest visible depth wins among eligible opaque contributions. Selection breaks equal-depth ties, then later draw order, then lower source pixel. Give selected objects a separate field if priority must survive truncation. Two regions of one character may compete for style but contribute opacity only once. Composite independent soft glows in depth order with their owners. Do not add light through a foreground blocker.

A pixel lies 8 px from a red character with a 12 px outline and 4 px from a blue character with a 2 px outline. Only red reaches the pixel. A nearest-only field can lose red. Repeat with swapped depths, a third character and a blocking wall.

- [x] Compare one nearest seed, one weighted by `distance − width`, two nearest **distinct character owners** and four as a stress test. Deduplicate during propagation. Record the cost of looking up IDs or carrying them with the seeds.
- [x] Define foreground rejection, selection priority, tie-breaking and whether overlapping glows add or compete. For per-voxel variation, test distinct style regions within one character. Include separate selection fields as an alternative.
- [x] Compare every variant with exhaustive results during a pulse. A width change can invalidate weighted propagation. A fixed geometric field can survive appearance changes within its reach, but a limited candidate set can miss a valid owner.
- [x] Treat a fixed number of nearest seeds as an approximation for effects. Compare against independent per-owner expansion where several fading outlines reach one sample. Preserve all required contributions for exact transparency or retain the reference path.

**Checkpoint C** — Review error maps and animated overlaps alongside time and memory. Choose the smallest candidate set that satisfies the agreed visual rules.

### Stage 6 results

**Checkpoint C approved.** Carry the two nearest distinct owners forward for approximate effects. Retain independent expansion per contributing owner for exact transparency. Keep exact tiled search for narrow contours and C for broad glows. Four candidates cost more and still omit a fifth contributor. If using a fast path, establish an upper bound on competing owners from overlapping expanded bounds or tiles *before* discarding seeds. A truncated list cannot reliably report its own omissions.

[Open the standalone pulse and error maps](../../../target/screen-space-outlines/b63dd82/review.html) · [Sample counts](../ref/plan_00033_6a.csv) · [Timing blocks](../ref/plan_00033_6b.csv) · [Raw hashes](../ref/plan_00033_6c.csv)

Start with three characters, Weighted, 12 px. Watch the green arm crossing the red cowboy. Switch to Two owners, then 50% opacity. Try Six controlled cases to see where two fail. The pulse changes width on frozen poses. The map compares solid ownership in front and behind even when the preview is opaque. It omits source-only changes.

#### Which samples were lost?

Counts sum six unique widths (2, 4, 6, 8, 10 and 12 px) at 800 × 600, 4× MSAA. A front error means a missing, spurious or wrong front style. A fade error means a different quantised linear RGB sample with every owner at 50% opacity, before MSAA resolve. Pair and trio have 279,356 and 296,066 reference front outline samples respectively.

| Candidates | Pair front | Pair fade | Trio front | Trio fade | Controlled front | Controlled fade |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Nearest | 7,284 | 8,670 | 16,794 | 35,876 | 12,344 | 17,240 |
| Weighted, rebuilt | 454 | 7,840 | 19,808 | 31,191 | 4,224 | 10,184 |
| Weighted, frozen at 2 px | 7,284 | 8,670 | 9,354 | 36,486 | 15,096 | 17,016 |
| Two distinct | 0 | 0 | 0 | 0 | 3,612 | 3,740 |
| Four distinct | 0 | 0 | 0 | 0 | 256 | 256 |

- Two and four matched the real scenes on these measures. Both still changed the chosen source pixel 14 times on the pair and 12 on the trio. A different pose, depth or colour could expose these changes.
- Weighting by width can suppress a nearer character that should win on depth. In the trio the wide red cowboy is behind the agent. Rebuilding the weighted field improved some samples and made others worse. Changing the radius on a frozen weighted field also changes which answers it can represent.
- In the controlled board at 12 px the nearest blue seed missed the only eligible red edge in both depth orders. A closer third character defeated two candidates. The wall rejected the edge. Four candidates missed red behind four closer seeds. Two equal-depth regions of one character required style-level competition followed by one opacity application. A separate exact red field supplying missing red seeds brought nearest-only front errors to zero for the pair but left 12,138 for the trio. It cannot restore missing non-selected styles.
- The independent CPU reference visits every original sample within 16 px, resolves the closest source per region by squared distance then screen order, and applies the depth and tie rules above. It compares all cloud contributions before and after half-opacity composition. For the real scenes both sides share the same independent C glow weights, with depth from the reference seed inside 16 px. Each cloud contributes its surface, edge or glow once. The synthetic board isolates solid edges without glow. Multi-colour glow rejection during motion remains for later stages.

#### Cost of propagation

Median of four block medians in µs with the red width at 12 px. Each block uses 12 warm-ups and eight measured iterations in balanced order. These GPU spans include initial candidate packing and five jumps. They exclude preparing the boundary masks, glow, readback and composition. There is no full-frame or independent-expansion GPU comparison here.

| View | Window | Nearest | Weighted | Two | Four |
| --- | --- | ---: | ---: | ---: | ---: |
| 600p pair | 310 × 476 | 144 | 153 | 261 | 409 |
| 600p trio | 374 × 442 | 161 | 170 | 309 | 461 |
| 1080p pair | 522 × 822 | 327 | 344 | 589 | 1,005 |
| 1080p trio | 640 × 762 | 375 | 396 | 715 | 1,200 |

The [shader](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/owners.wgsl) packs the region ID in the upper byte and window pixel in the low 24 bits. The lane stays implicit. No extra owner fetch is needed during propagation. These are test limits. Two alternating buffers require 32 bytes per pixel per candidate at 4× MSAA. The 1080p trio therefore touches up to 14.9, 29.8 or 59.5 MiB of field storage plus 7.4 MiB of input masks. The trial allocates four slots for every run and uses the relevant prefix for each method.

#### Stage 6 reproduction

- Use the [supervised Stage 2 harness](#stage-2-reproduction) with `RWR_OUTLINE_CASE=pair|trio`, height 600 and `RWR_OUTLINE_PASS=compete`. For the controlled board use `probes` with the 387 pair fixture. Use `compete-gpu` separately at 600 and 1080. Give each capture a fresh `RWR_CONTOURS` path ending in `samples.bin`. The [test](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition.rs) checks source depths against isolated hardware draws, candidate uniqueness and lane membership.
- Read `competition,width,height,owners` from stderr. In pixel then lane order, layer files hold three little-endian words (reverse-Z f32 bits, linear RGBA8, C weight f32 bits). Wall holds depth bits. Each method file holds one, two or four seed words per sample with all ones for empty. Reuse geometric lists across the pulse. Recompute weighted lists for each width. The local reference, browser template and packer are under `experiments/screen-space-outlines/b63dd82/`.
- `b63dd82` plus test changes, RTX 5070 Ti, supervised Vulkan, 4× MSAA. Timing build SHA-256 `0c5d1aea11ad97756d1c29996f353276c1d96b4f93cdae4043cd2b52ad34d80d`. The pair repeated byte-for-byte. After refactoring setup and tightening assertions, build `4644b17d6b345462f4891036bd95517574b0ed0b023da975e31d5fcacd554836` reproduced all 40 raw files and the four Stage 5 near glow hashes. Peak whole-board growth over idle was 735 MiB and all runs recovered.
- Release plugin tests passed 179 with 106 ignored. Formatting passed. Clippy reported existing warnings outside these changes. Headless Edge loaded all scene, method and width combinations and completed a pulse. DX12, continuous character motion, camera motion and live viewer integration were outside this comparison.

## Stage 7 — Combine internal and external outlines

- [x] Compare contour colour, translucent edges and glow on both [camera formats](../plan_00027_point_cloud_render_strategies.md#camera-colour-policy). Check the final SDR image and transparent captures for clipping or fringes. Keep brightness effects optional so the reference palette survives unchanged.
- [x] Composite the main surface, internal contours and external field with explicit depth and ownership rules. Check character contacts, walls, viewport edges and transparent backgrounds. Include a character just outside the viewport whose expanded outline could reach it.
- [x] Scale external width using projected character height, with adjustable limits. Compare a stable model extent against animated bounds to avoid pulsing as limbs move. Check camera fitting, culling margins, resolution changes and F12 framing.
- [x] Resolve a fading character's surface before applying opacity once per sample. Fade its outlines with their owner. Keep the background available and check for black remnants at zero opacity. Verify the [surface opacity contract](../../../crates/bevy_voxel_anim/docs/render-architecture.md#surface-opacity-contract) against opaque scene depth.
- [x] After cloud-only checks pass, try the [Plan 37 crossing](../archive/plan_00037_unified_transparency.md#5c4-shared-composition-results) with a pane in front of, behind and cutting through a contour. Supply generated edges at the owning surface depth with stable ties. Check that expanded bounds include outline-only tiles and that overflow rejects the whole mixed result. Keep this experimental check separate from the normal viewer and capture paths.
- [x] Test [two overlapping ghosts](../archive/plan_00035_surface_storage.md#stage-2--establish-the-overlap-reference) whose bodies are disjoint but expanded outlines overlap. Include animated width and halo extent in tile bounds. Where both contribute, preserve both owners through expansion and composition.
- [x] For [near-camera fading](plan_00018_voxel_rendering.md#7c7e--near-camera-surface-fade), derive internal and external contour opacity from the owning point’s unbiased view depth. Test an expanded edge over a distant character. The background depth at the outline pixel must not control its fade.

### Stage 7 results

**Recommendation for review.** Carry square internal contours and Euclidean external edges into Stage 8. Keep glow C optional. Use a stable, character-specific extent for width and reserve the maximum animated reach before culling. The current thresholds are experimental.

The [combined probe](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/combined.rs) freezes the hardware main layer alone. The original enlarged quads are excluded. It expands each owner independently on the CPU using the same four sample lanes, with the GPU's half-resolution blurred field for glow. The [GPU comparison](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/combined/gpu.rs) feeds these entries into Plan 37's ordering code, resolves real 4× RGBA16F and sRGB8 targets and compares both with a CPU depth sort. This is a correctness reference. It measures neither the production cost nor the quality of truncating translucent owners to two.

- **One contribution per owner per sample.** A foreground seed at least 2.5 world units nearer can replace the covered destination with an internal line. Empty samples take an exterior line or a halo. Prefer the nearest seed in screen space, then larger reverse Z, then the earlier raster address. Use the seed depth for the wall test, ordering and near fade. At equal depth the later draw wins. Multiply the selected contribution by owner opacity and `smoothstep(2, 8, view_depth)` once.
- **Width.** Project a fixed 55-unit test extent at the camera target. Below 240 px use 4 px outside, from 240 to under 440 use 3 px, then 2 px. Clamp to the requested limits. Internal lines use 1 px except at the closest setting, where they use 2 px. At 800 × 600 the seven running poses spanned 422–482 px. Using their changing silhouettes would give 2, 3, 3, 3, 3, 3, 2 px. The stable projection held 3 px at 433 px. At 387, 600 and 1,080 px viewport heights, the near view used 3, 2 and 2 px. The far view used 4 and 3 px at 600 and 1,080 px. Revisit thresholds and zoom hysteresis with real model extents.
- **Margins.** A four-pixel gap between disjoint bodies retained both half-opacity outlines (combined alpha 0.75). A crop beginning at x = 16 receives the outline of a character ending at x = 15. A second edge enters a body-free tile at x = 32 as widths change. The 16 px halo reaches x = 47 and stops before x = 48. Expand culling and gather into an overscan region before cropping. A 5% fitting margin gives 12 px at 240 px and 30 px at 600 px. At small sizes a full halo can exceed that margin. Keep F12's exact framing and crop to its viewport. Reserve space explicitly for auto-fitted exports.
- **Opacity.** A seed five units away at 50% owner opacity produced 25% opacity for its body and both contours, including over a more distant body. At two units the foreground disappeared and the distant owner remained. Zero opacity left transparent samples empty and preserved the opaque wall. The optional 55% colour and glow examples kept the two characters distinguishable on a checkerboard. No obvious black fringe appeared on light or dark backgrounds. Some internal lines still break up on the glove.
- **Glass.** After the cloud checks, exercised the shared hardware triangle capture and resolver on a 64 × 32 fixture. The foreground and equal-depth pane both gave 0.375 premultiplied red at (17,16). Behind both owners it gave 0.75. Crossing between the two owners on half the samples gave 0.5. All four produced 0.875 resolved alpha. Forcing spill exhaustion in the last tile rejected the whole overlay including the earlier tiles.

#### Stage 7 verification

- Base `547cbb9` plus test-only diagnostics, RTX 5070 Ti, Vulkan 617.42. Run `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe --lib`. Use the supervised ignored `outline_surface_trial` with `RWR_OUTLINE_PASS=combined` then `mixed`. The local driver is `experiments/screen-space-outlines/547cbb9/driver.py`. Each argument has the form `check:combined:600:pair` or `check:mixed:387:near`. The [capture manifest](../ref/plan_00033_7.csv) records viewport height, scene, crop size, linear errors and SHA-256 of the resolved premultiplied bytes. Open `target/screen-space-outlines/547cbb9/review.html` for the local self-contained comparison with straight-alpha PNGs.
- All 12 matching Stage 5A single-character checks reproduced the square internal and disk exterior sample totals. The Stage 6 pair and trio input layers and wall buffers matched their saved hashes. The full series covers 513 × 387, 800 × 600 and 1,920 × 1,080. The first pilot caught an undersized dummy binding and the next caught a shifted tile fixture. Both recovered and were excluded. The initial pane slope crossed away from the contour, so the final probe puts the crossing at x = 17.5.
- All 26 successful supervised runs recovered. Peak sampled board growth was 736 MiB. The cloud matrix used release SHA-256 `ae2f70013e9b10c74e0bcb6e1dac9b21dcfae232eab4c5a9f72bcfb8e76d7310`. The tightened pane and repeated near, pair and wall checks used `d9486e8007e03bb87f4bb05134f21d6dc7b9cd9f279b7bf93dc2bcaf43fc3d70`. All 51 compared raw files matched their respective references. Across 46 output pairs the worst absolute linear errors were 0.000601 for RGBA16F and 0.00840 for sRGB8. Fully transparent pixels were exactly clear in both.
- Formatting passed. Release plugin tests passed 179 with 106 ignored. Focused Clippy reported 44 existing warnings outside the changed files. Nine `photographrwr::camera` tests and the ignored `f12_preserves_pose` and `f12_preserves_frozen_ranges` tests passed with `cargo test --release --locked -p animatrwr --lib` and their filters. These exercise existing capture routes. The off-screen guard and pane are controlled fixtures. Live frustum expansion, F12 integration of the new lines, DX12 qualification and GPU cost remain open.

## Stage 8 — Animate appearance and test accessibility

- [x] Prototype a per-character appearance table with independent internal and external colour, width, glow, opacity and effect controls. Change one character sharing geometry with another. Preserve the 8-byte point format and snapshot the effective appearance for F12.
- [x] Extend the [single-colour glow study](#glow-comparison) to adjacent owners. Compare the preview’s quadratic profile with the tapered Gaussian in motion. Filter premultiplied glow colour and alpha together. Keep the solid edge crisp, preserve depth and ownership, and check for light leaking across foreground objects.
- [x] Try a red damage flash with a widening silhouette and steady internal contours, a selection halo, an expanding ring, a soft glow and a boots-to-hat reveal. Test localised hits using a position and radius before adding per-bone or sparse per-voxel overrides.
- [x] Coordinate with [Plan 26](../plan_00026_viewer_accessibility.md). Compare high-contrast presets, adjustable line thickness and distinct ring patterns for friendly and hostile characters. Provide static alternatives to flashing and motion. Test readability without colour and against bright and dark backgrounds.

**Checkpoint D approved.** Review covered the distant grid, close-up anatomy, animated overlaps, static accessibility options and transparent captures. Proceed to the tile classification experiment.

### Stage 8 results

[Open the local comparison](../../../renders/outlines-f83e39f/review.html) · [Capture hashes and errors](../ref/plan_00033_8.csv) · [Appearance probe](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/combined/effects.rs)

**Initial Stage 8 recommendation.** Keep the tapered Gaussian, 2 px ordinary exterior lines on dense grids (revised to a 1.25 px minimum in [Stage 8.5](#distance-scaling-results)) and opt-in single or double high-contrast rims. Retain the wider damage accent for isolated characters. Review the static cues on both backgrounds before deciding how to indicate teams at range.

| Review tab | What to look for | Findings |
| --- | --- | --- |
| Effects | Play once or step through the 13 phases. | The damage pulse widens from 2 to 4 px and returns. Internal samples stay fixed. A second hit uses a 10-unit radius around a chest sample in view space. The travelling ring expands from 3 to 15 px. The eased reveal uses the seed height for each line and fades from clear to the original image. |
| Shared geometry | Compare the cyan and amber halos across seven poses. | Two runners share one allocation of 2,009 points, with a 0.125 s pose offset. Updating one leaves every sample of the other unchanged. Between 4,910 and 10,253 sample locations receive both halos. Only halo samples differ between curves. The Gaussian gives a fuller inner falloff. |
| Static cues | Switch to greyscale. Identify the friendly single rim and hostile double rim on light and dark backgrounds. | The alternating black and white bands distinguish the two characters better than glow colour alone. They become harder to count at distance. These are visual observations, pending user review. |
| Anatomy | Compare the elbow, glove and cap at 1 and 2 px inside and 2 and 4 px outside. | The stationary high-contrast rim and steady soft selection give alternatives to movement. The 4 px edge is conspicuous on a single subject. |
| Grid | Step through 2 px, 4 px and 18 marked characters at 800 × 600. | At half coverage, 2 px produced 245 connected regions, 4 px produced 89 and selective accents produced 216. Wider edges join many neighbours. Counts use 8-connected pixels with resolved alpha ≥128/255 and include detached details. They do not count identifiable people. |
| Occlusion | Inspect the sloping wall against a checkerboard. | Wall depth rejected 63,556 halo samples and admitted 69,276. No halo crossed the foreground wall in the reviewed images. |

**Implementation boundary.** The test keeps per-draw appearance separate from 8-byte points. The host uses the Stage 7 full-resolution contour seeds. Each owner has one constant glow tint, so filtering alpha and multiplying by that linear tint before compositing is equivalent to filtering premultiplied RGBA. The two profiles use the same 16 px reach, half-resolution jump flooding, blur and reconstruction. The quadratic uses the Stage 5 preview curve with the centre clamped to one. A varying tint would need premultiplied colour taps too. Opaque grids keep only the nearest contribution after independent expansion. The separate overlapping runners retain both layers.

The capture prototype pairs a real `VoxelSnapshot` with a copy of the effective appearance at shutter time. It verifies frozen rows after a live change, with display assistance excluded by default and included by explicit request, following [Plan 26](../plan_00026_viewer_accessibility.md). The viewer, F12 handler and Photographrwr are unchanged. The page embeds the transparent frames, preserves crop origins during motion, opens paused and offers a single playback or manual stepping. Playback is slowed for inspection. No new accessibility setting is enabled in the application.

#### Stage 8 verification

- Base `f83e39f` with test changes, RTX 5070 Ti, Vulkan 617.42. Release test binary SHA-256 `cf9327a2c4754eeeabce7d50b0bde2f5e8a53e45d5b494618d8e01df80381e51`. Use the Stage 7 supervised command with `RWR_OUTLINE_PASS=effects`, height 600, scenes `near`, `wall`, `full` and `twins-0` through `twins-6`. Local driver and HTML packer under `experiments/screen-space-outlines/f83e39f/`. Output under `target/screen-space-outlines/f83e39f/`.
- All four pilots and 11 final supervised cases recovered. The final series peaked at 487 MiB sampled board growth. Both 600p controls matched Stage 7. The 387p pilot deliberately used fixed 2 px lines, so it is excluded from comparisons with Stage 7's scaled width. All eight raw outputs repeated exactly at `twins-3`. Across 88 pairs, the worst absolute linear errors against CPU composition were 0.000608 for RGBA16F and 0.00959 for sRGB8. Both damage variants returned to the plain bytes. The reveal progressed monotonically and matched both endpoints.
- `cargo fmt --all --check` passed. `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe --lib` passed 179 tests with 106 ignored. The focused release Clippy check retained 44 existing warnings outside the changed files. Headless Edge decoded the embedded images and exercised playback, frame stepping and greyscale. No live viewer, DX12 or performance qualification in this stage.

## Stage 8.5 — Scale outlines with distance

The user found the exterior line heavy on a character about 175 px tall. Compare two continuous rules using the same captured poses, projection and four sample lanes. Skip discrete thresholds (A). Defer per-seed depth scaling (D). Keep the viewer unchanged through Checkpoint D.

- [x] **B · Projected height.** Measure each character's rest height, project at its rest centre and use 0.006 times the height in pixels. Use the original 1–4 px comparison range. Preserve the same width as limbs move at a fixed depth.
- [x] **C · Projected voxel width.** Use the packed main billboard width at the same centre depth and projection. Start at 0.25 times its pixel width with the same limits. Check different models and the full and partial grids.
- [x] Interpolate adjacent radius masks for fractional widths. Compare an independently adjustable internal line, initially half the exterior width, with a fixed 1 px and disabled. Preserve the colour under partially covered inner lines. Keep explicit effect overrides separate.
- [x] Extend the interactive review with sampled camera distances, both scale factors, width limits and internal controls. Check the distant character, grid separation, motion, close crops and the prior 4 px example against reference captures. Record results before choosing a default.

### Distance scaling results

[Interactive comparison](../../../renders/outline-scale-f83e39f/review.html) · [Distant agent](../../../renders/outline-scale-f83e39f/far.png) · [Close agent](../../../renders/outline-scale-f83e39f/close.png) · [Full grid](../../../renders/outline-scale-f83e39f/grid.png) · [Capture hashes](../ref/plan_00033_8_5.csv)

**Accepted scaling rule.** Use C at 25% of the projected billboard width, clamped to **1.25–4 px outside** and half that inside (0.625–2 px). It follows the size of the voxel detail without making a hat or a shorter body change the line weight. B gives a slightly finer line on the agent. Try C at 23% in the local review for a similar weight. Leave explicit damage, selection and accessibility overrides independent.

**Minimum width refinement · `42d1041` plus changes.** The user preferred a more defined distant edge in the reviewer. At the new floor the first exterior band has full coverage and the second has 25%. Replaying the saved full-grid samples at an alpha threshold of 128/255 gave 260 connected regions at 1.25 px, between 267 at 1 px and 245 at 2 px. This is a CPU replay before byte rounding. The focused release test `fractional_lines_preserve_integer_masks_and_the_far_floor` passed. The local reviewer starts and resets at 1.25 px and still permits 1 px for comparison.

The following measurements and GPU capture hashes retain the original 1 px minimum. Set the reviewer minimum to 1 px to reproduce that comparison.

| 800 × 600 view | B · Rest height | C · Voxel width |
| --- | ---: | ---: |
| Agent at depth 760 | 1 px | 1 px |
| Agent at 215, matching the reported example | 1.17 px | 1.26 px |
| Agent at 92, all seven running poses | 2.74 px | 2.95 px |
| Agent at 82 | 3.07 px | 3.31 px |
| Agent at 56 | 4 px | 4 px |
| Cowboy | 2.52 px | 2.81 px |
| Panda | 2.33 px | 2.55 px |
| Full and partial grids | 1 px | 1 px |

The [distance probe](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/combined/effects/distance.rs) evaluated B then C on the same four samples per pixel. Each draw uses its transformed rest centre for depth. Interpolating coverage between adjacent radii keeps the square internal and Euclidean external shapes. Both methods held their width across the running poses. Both produced identical HDR captures on each grid. In the full grid, counting eight-connected regions at half opacity gave 267 at 1 px, 245 at 2 px and 89 at 4 px. Merged silhouettes and disconnected parts affect this measure of separation.

**Evidence · `f83e39f` plus diagnostics.** The local harness ran 32 Vulkan cases on the RTX 5070 Ti, including 19 sampled depths, seven poses and two 513 × 387 checks. Example command from the workspace root, with a fresh output tag, `python -B experiments/screen-space-outlines/f83e39f-scale/driver.py review:distance:600:far`. All 35 binary files from five repeated cases matched by SHA-256. The maximum absolute linear error against the CPU reference was 0.00059 or less for RGBA16F and 0.00857 or less for sRGB8.

The standalone HTML replays captured samples locally. Edge decoded all 32 cases, exercised the limits, internal override and reset, and reproduced the distant, close and full-grid comparisons within 0.004 linear error after byte conversion. The distant and grid fixed references were checked against the Stage 7 and 8 manifests. Use **Fit viewport** to see the entire grid. The local HTML and screenshots are ignored.

`cargo fmt --all --check` passed. `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe --lib` passed 180 tests with 106 ignored. Package Clippy with the same profile and feature plus `--lib --tests --no-deps` reported 44 existing warnings outside the changes. This opaque visual trial leaves the viewer and F12 unchanged. DX12, transparent scenes and performance remain unverified for distance scaling.

## Stage 9 — Reduce bandwidth and reuse work

**Optimisation shortlist after Stage 7.** Measure A, B and C first. Replay identical scenes and widths against the combined result. Record propagation, composition and complete frame time separately. Retain exact per-owner transparency and compare the [Stage 6 error maps](#stage-6-results) before accepting a speed-up.

- [x] **A · Classify 8 × 8 tiles before propagation.** Count distinct owners from conservative bounds expanded for maximum width, glow and filter support. Include neighbouring source tiles and each jump’s propagation dependencies. Skip empty tiles, specialise one-owner regions and use two slots where two can contribute. For three or more, test the approved two-owner approximation for optional effects and independent expansion for exact coverage. Never infer a safe upper bound from an already truncated list. Measure classification cost, tile occupancy, indirect dispatches and boundary errors.
- [x] **B · Pack relative seeds.** Compare the current 8-bit owner and 24-bit pixel index with a 20-bit owner and two signed 6-bit offsets. A 16 → 8 → 4 → 2 → 1 chain travels up to 31 px per axis. Rebase offsets at each jump. Test ±31, origin, negative offsets, no-seed sentinels and larger reaches. Fall back before overflow. Measure avoided coordinate division against rebasing cost. Consider a 16-bit variant with tile-local owners only if cross-tile remapping stays correct.
- [x] **C · Fuse late jumps in workgroup memory.** Compare 4 → 2 → 1 against separate dispatches. A 16 × 16 output plus a 7 px halo uses two 30 × 30 arrays, 14,400 bytes per lane with two four-byte candidates. Shrink the valid area after each barrier. Measure redundant halo reads, occupancy and bandwidth. Test clipped and partially active tiles.
- [x] **D · Reuse geometric fields.** Animate tint, opacity, intensity and width within the reserved reach without rebuilding when eligibility and geometry stay fixed. Invalidate on pose, projection, viewport, depth, sample layout, coverage or ownership changes. Recompute width-weighted lists when widths change. Test paused views and moving occluders.
- [x] **E · Specialise the two-owner kernel.** Compare two explicit seed and score pairs with the current override-specialised loop. Preserve deduplication and deterministic ties. Check generated code or timings before assuming a gain.

- [x] **F · Consolidate compute passes.** Compare six ordered dispatches in one compute pass with the current six compute passes. Hold the command encoder, queue submission count and ping-pong buffers fixed. Record intermediate writes and queue submissions independently. Feed findings on tile size, shared memory and contention into Plan 25's point projection experiments.

### Stage 9A — Classify before propagation

- [x] Form conservative 8 × 8 tile masks before discarding any owners. Cover the full jump chain and filter support.
- [x] Generate indirect work lists for single and competing owners. Check skipped tiles after scratch reuse and compare seeds with Stage 6.
- [x] Verify independent transparent coverage against Stage 7 and measure the classifier and propagation separately and together.
- [x] Cross-check against the one-owner dense control on solo views and repeat the comparisons in reverse order.

**Initial check.** The small pair pilot skipped 162 of 1,107 tiles. Its classifier and indirect dispatches together took 177 µs against 161 µs for dense propagation. At 1080p the single-character trial appeared faster against a two-owner control, but a known solo character can run one dense candidate directly. Use that control for the decision.

#### Stage 9A results

**Decision approved.** Keep dense propagation for the next comparison. Use one candidate for a known solo character and two for competing optional effects. Keep classified dispatch as a research variant. Only the 1080p pair improved consistently, saving 26 µs. The 1080p trio was effectively tied. There is too little evidence for a runtime switching threshold.

[Block timings and occupancy](../ref/plan_00033_9a.csv) · [GPU classifier](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/classify.wgsl) · [Indirect replay](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/tiles.rs)

| Viewport and scene | Tiles with 0 / 1 / 2 / 3+ possible owners | Dense µs | Classify µs | Indirect µs | Tiled total µs | Change |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 800 × 600 solo | 699 / 1,677 / 0 / 0 | 139.4 | 22.7 | 183.7 | 211.1 | +51.5% |
| 800 × 600 pair | 490 / 1,271 / 579 / 0 | 259.5 | 20.7 | 246.5 | 268.5 | +3.5% |
| 800 × 600 trio | 436 / 1,232 / 778 / 186 | 305.1 | 20.7 | 293.9 | 317.2 | +3.9% |
| 1920 × 1080 solo | 2,667 / 4,293 / 0 / 0 | 315.3 | 45.6 | 392.7 | 441.1 | +39.9% |
| 1920 × 1080 pair | 2,031 / 3,698 / 1,069 / 0 | 574.6 | 39.3 | 506.7 | 548.6 | −4.5% |
| 1920 × 1080 trio | 1,891 / 3,704 / 1,930 / 155 | 700.6 | 39.6 | 661.6 | 703.7 | +0.4% |

**Why the control matters.** The first 1080p solo trial looked promising against dense two-owner propagation (439 versus 532 µs). With one known owner the dense pass can already use one word per sample. Tiling retains a two-word stride for cross-tile reads and incurs classification, list and indirect dispatch costs. Even the propagation interval alone exceeded the dense solo control. For the 1080p pair it saved enough to cover classification in all eight blocks.

**Coverage.** The frozen input records every owner with a main sample in each pixel before occlusion or candidate limits. The GPU unions those bits over 8 × 8 tiles and gathers a four-tile halo. The jump chain travels at most 31 px per axis, covering the 16 px glow and filter support as well as the narrow contours. This conservative bound also covers seeds that visit intermediate neighbours. Each frame resets the argument counts, runs two classification dispatches and issues two indirect dispatches at each of six steps including initialisation. Empty tiles restore both scratch sentinels. Each nonempty work list dispatches four sample lanes. The dense path uses six direct dispatches over the same cropped window.

**Correctness.** GPU masks, lists and counts matched an independent CPU scatter. Every seed word matched the dense two-owner result after poisoning both buffers, including clipped tiles and the five-owner board. All three [Stage 6](../ref/plan_00033_6c.csv) two-owner hashes matched. Its known overlap errors therefore remain unchanged. All 24 checked [Stage 7](../ref/plan_00033_7.csv) colour hashes matched across solo, pair and trio. Independent expansion checked every contributing owner against the complete mask before compositing, including 186 tiles with at least three possible owners in the 600p trio. Transparency still uses independent expansion.

**Reproduce.** Base `4c5881a` plus diagnostics, RTX 5070 Ti 617.42, Vulkan 4× MSAA. Use the [Stage 2 build and supervisor](#stage-2-reproduction) with `RWR_CAMERA_HDR=1`, fresh `RWR_CONTOURS` paths and the same 4,096 MiB peak, 512 MiB resize and 2,048 MiB reserve. Run a 387 pair pilot first. Use `RWR_OUTLINE_PASS=tiles-probes` with the 387 pair, `tiles` at 600 for near, pair and trio, and `tiles-gpu` for timing. The local launcher and logs are under `experiments/screen-space-outlines/4c5881a-tiles/` and `target/screen-space-outlines/4c5881a-tiles/`. Final release test SHA-256 `dfedee5a871c9e8fd0441cd25ae50d05caf4f27fa2ff51cfc99a68be9788e16e`. All 29 supervised processes including the pilots recovered. Peak board growth was 744 MiB.

**Scope.** Two runs in opposite scene order, four balanced blocks each with 12 warm-ups and eight measured replays. Each column reports the median of eight block medians. The total was measured directly. GPU intervals exclude input preparation, capture, exact composition, readbacks and presentation. Complete frame time and separate composition timing remain integration checks. These few-owner diagnostics use a 32-bit owner mask and fixed-size scratch. No claim about large grids, DX12 or viewer FPS. Release library tests passed 181 with 106 ignored. Formatting passed and Clippy reported 44 existing warnings outside the changes.

### Stage 9B — Pack relative seeds

- [x] Keep the dense control. Store a 20-bit owner and two biased 6-bit displacements in the same four bytes. Preserve owner, row and column tie order and fall back to absolute addressing before an unsupported jump chain.
- [x] Check signed extremes, zero displacement, empty samples, clipping and ties. Decode every candidate against the dense reference and verify the Stage 6 hashes.
- [x] Measure the one-owner and two-owner paths separately on identical inputs. Compare repeat timings and decide whether smaller records are worth tile-local remapping.

#### Stage 9B results

**Decision approved.** Carry the dense 32-bit relative format into 9C for the 16 → 8 → 4 → 2 → 1 chain. Keep the absolute control for wider reaches. Relative propagation was 5.8–9.0% faster across the six frozen scenes. Both layouts use four bytes per candidate, so the improvement is in processing time. Scratch size stays the same.

[GPU block medians and p95s](../ref/plan_00033_9b.csv) · [Shared shader](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/owners.wgsl) · [Comparison and decoder](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/relative.rs)

| Viewport and scene | Candidates | Absolute µs | Relative µs | Change |
| --- | ---: | ---: | ---: | ---: |
| 800 × 600 solo | 1 | 141.3 | 131.0 | −7.3% |
| 800 × 600 pair | 2 | 260.2 | 239.6 | −7.9% |
| 800 × 600 trio | 2 | 305.8 | 278.1 | −9.0% |
| 1920 × 1080 solo | 1 | 320.5 | 301.1 | −6.1% |
| 1920 × 1080 pair | 2 | 575.5 | 541.9 | −5.8% |
| 1920 × 1080 trio | 2 | 701.1 | 651.1 | −7.1% |

**Encoding.** Each target stores the source displacement as `[owner:20 | dy+31:6 | dx+31:6]`. Adding the signed displacement from the target to the neighbour rebases the packed word. Each component stays within 0–62 for this chain. This leaves all ones available for empty, preserves owner then row then column order at a tie, and avoids dividing the source index by the window width in every candidate lookup. The host checks the total jump reach before selecting the shader. The timing probe requires a supported chain to avoid accidentally timing the fallback against itself.

**Correctness.** The decoder compared every slot and lane before timing. All 12 [archived Stage 6 hashes](../ref/plan_00033_6c.csv) matched for nearest, weighted at 12 px, two and four candidates across the pair, trio and five-owner board. A 65 × 65 GPU check exercised the four ±31 corners, an empty 32 px ring, origin, owner 31, independent lanes and a tie across zero. CPU tests covered all 3,969 offset pairs, empty sentinels and oversized chains. The existing source mask admits at most 32 owners, so the larger ID space is a property of the record only. Transparency retains independent owner expansion.

**Smaller records.** Defer a 16-bit variant. Keeping both offsets leaves four bits for a local owner. Correct remapping would require a stable dictionary for every tile's entire dependency halo, cross-tile translation at each jump and a fallback for more than 16 owners. The few-owner fixtures cannot establish that cost or coverage for a grid.

**Verification.** Base `cdf31cc` plus diagnostics. RTX 5070 Ti, driver 617.42, Vulkan 4× MSAA. Use the [Stage 9A harness](#stage-9a-results) with `RWR_OUTLINE_PASS=relative` for the 387 pair pilot and the 600 near, pair and trio captures, `relative-probes` for the 387 pair board and `relative-gpu` for timings. Local scripts and logs use `experiments/screen-space-outlines/cdf31cc-relative/` and `target/screen-space-outlines/cdf31cc-relative/`. Timing executable SHA-256 `f49d6128bb4de47091f760ee8f98cfdedbb361a4bf7e531db85c7c37b798dfa5`. All 18 initial supervised runs recovered, peaking at 741 MiB above idle.

Two opposite scene orders, four balanced blocks per run, 12 warm-ups and eight measured replays per block. Both methods ran twice per block. The table reports medians of 16 block medians per method and scene. Every paired median favoured relative offsets. Within-method repeat medians differed by less than 0.4%. The short blocks had noisy tails, with 47 of 192 p95s exceeding 1.5 times the corresponding median. Do not infer sustained p95 or viewer FPS improvements. Input preparation, final decoding, composition and readback are outside these propagation intervals. DX12 and full frames remain unmeasured.

The final build after lint cleanup reproduced all 12 hashes and the Stage 9A two-owner tile probe. All four additional processes recovered. Release plugin tests passed 183 with 106 ignored. Formatting passed and Clippy retained 44 existing warnings outside the changes.

### Stage 9C — Fuse late jumps

- [x] Run the dense relative initialisation and first two jumps unchanged. Stage a 30 × 30 region per sample lane and shrink it to 22 × 22, 18 × 18 and 16 × 16 with uniform barriers. Check the device storage limit.
- [x] Verify every slot against separate propagation, including clipped groups, sparse inputs, ties, empty lanes and the Stage 6 reference files.
- [x] Measure the final three jumps and complete propagation separately. Record halo duplication, thread utilisation and storage traffic alongside timing and available hardware counters. Compare solo, pair and trio at both resolutions.

#### Stage 9C results

**Decision approved.** Keep separate dense relative jumps for both budgets. Fusing saved 4.3 µs at 600p and 1.6 µs at 1080p for the solo character. It slowed the two-owner chain in every paired block. Keep the fused variant for research and investigate [field reuse](#stage-9--reduce-bandwidth-and-reuse-work) next.

[Replay and traffic counts](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/fused.rs) · [Fused shader](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/fused.wgsl) · [Timing blocks and logical bytes](../ref/plan_00033_9c.csv)

| Viewport and scene | Separate chain µs | Fused chain µs | Change | Last three jumps µs, separate → fused | Logical traffic for last three jumps, MB |
| --- | ---: | ---: | ---: | ---: | ---: |
| 800 × 600 solo | 116.6 | 112.3 | −3.7% | 55.1 → 50.0 | 71.1 → 10.5 |
| 800 × 600 pair | 223.3 | 248.5 | +11.3% | 118.5 → 143.3 | 116.9 → 21.0 |
| 800 × 600 trio | 256.4 | 292.0 | +13.9% | 138.9 → 173.5 | 135.4 → 23.5 |
| 1920 × 1080 solo | 264.8 | 263.2 | −0.6% | 116.7 → 114.6 | 211.1 → 31.4 |
| 1920 × 1080 pair | 518.2 | 591.8 | +14.2% | 255.0 → 329.6 | 311.5 → 61.4 |
| 1920 × 1080 trio | 617.9 | 711.4 | +15.1% | 306.0 → 403.6 | 367.9 → 69.5 |

**Work and storage.** Both paths initialise and run 16 and 8 px jumps identically. Fusion reduces the full chain from six dispatches to four. Each 16 × 16 workgroup handles one MSAA sample lane, loading a 30 × 30 patch and writing successively smaller 22 × 22, 18 × 18 and 16 × 16 regions. Three uniform barriers separate the phases. Clipped intermediate pixels stay empty. Two local buffers require 7,200 bytes for one candidate or 14,400 for two. Global scratch capacity stays unchanged.

Across the clipped windows, 96.1–99.2% of launched threads produced a final pixel. Overlapping halos loaded each input pixel 3.40–3.47 times on average and repeated 37–38% more jump evaluations than the separate path. The replay counts valid reads using each dense intermediate's first-slot sentinel and counts fused patch reads and output writes from the clipped extents. The resulting 80–85% reduction in logical global traffic excludes local reads, barriers and cache effects. For the 1080p trio this corresponds to 1,202 versus 172 GB/s of logical accesses. Hardware occupancy, cache counters and physical bandwidth were unavailable. The timings cannot isolate the cost of redundant work from synchronisation or occupancy.

**Correctness.** Every packed slot matched the separate path for the full chain and isolated last three jumps. Six [Stage 6 hashes](../ref/plan_00033_6c.csv) matched across pair, trio and the five-owner board. A 65 × 33 fixture covered an almost empty corner group, opposite corners, a tie across a workgroup boundary, overlapping owners and an empty sample lane. The shared scoring helpers also passed all 12 earlier relative comparisons and the tiled board check. Exact per-owner transparency is unchanged.

**Reproduction.** Base `dd45ff4` plus diagnostics. Release test SHA-256 `d83cf06de8d07b4c2c5a3577a01f8ddbae84d471f9d6dd1ef646281b6ce24326`, RTX 5070 Ti 617.42, Vulkan 4× MSAA. Use the [Stage 9A harness](#stage-9a-results) with `RWR_OUTLINE_PASS=fused` for the 387 pair pilot and the 600 near, pair and trio captures, `fused-probes` for the 387 pair board and `fused-gpu` for timings. Local scripts and logs use `experiments/screen-space-outlines/dd45ff4-fused/` and `target/screen-space-outlines/dd45ff4-fused/`. All 18 trial processes and four regression processes recovered. Peak sampled growth was 741 MiB.

The two scene orders used four balanced blocks each, 12 warm-ups and eight timed replays per block. Each cell uses the median of eight block medians. Tail timings start from a frozen copy of the 8 px result. Compare within this build, which shares the candidate replacement code between paths. The timing excludes capture, host checks, readback, composition and presentation. Block p95s were noisy. DX12 and viewer frame times remain unmeasured. Release library tests passed 184 with 106 ignored. Formatting passed and Clippy retained 44 pre-existing warnings outside these changes.

### Stage 9D — Reuse geometric fields

- [x] Keep the final dense relative field per view. Separate safe appearance changes from view, pose, owner, coverage, depth, sample layout, eligibility and reach changes. Include width in the weighted policy.
- [x] Compare reused seeds and shaded effect samples with forced rebuilds. Exercise paused appearance changes, a moving wall and disappearing owners. Check geometric and weighted fields against Stage 6.
- [x] Profile warm reuse and forced rebuilding with the same appearance pass. Report miss behaviour, retained memory, timings and the scope of the invalidation tests.

#### Stage 9D results

**Recommendation.** Retain the last dense relative field for optional effects while a view is unchanged. A hit skips initialisation and all five jumps, then shades the candidates with the current appearance. A miss runs the full separate chain and the same shading pass. Rebuild whenever an input is uncertain. A paused animation alone says nothing about camera motion or an intervening wall.

[Replay and key](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/reuse.rs) · [Candidate shading](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/reuse.wgsl) · [Block medians and p95](../ref/plan_00033_9d.csv)

| Viewport and scene | Rebuild + shade µs | Reuse + shade µs | Reduction | Retained field MB |
| --- | ---: | ---: | ---: | ---: |
| 800 × 600 solo | 131.9 | 16.2 | 87.7% | 2.39 |
| 800 × 600 pair | 258.0 | 34.7 | 86.6% | 4.72 |
| 800 × 600 trio | 293.0 | 38.8 | 86.8% | 5.29 |
| 1920 × 1080 solo | 299.7 | 32.7 | 89.1% | 7.07 |
| 1920 × 1080 pair | 602.7 | 86.1 | 85.7% | 13.73 |
| 1920 × 1080 trio | 680.0 | 99.2 | 85.4% | 15.61 |

**Invalidation.** Each replay owns a fixed view, crop and candidate count. Retaining the final ping-pong buffer costs 16 bytes per cropped pixel per candidate at 4× MSAA. No copy is needed. A live implementation must keep that buffer exclusive until invalidated. The experiment allocates another pair solely for the forced rebuild control.

- Tint, positive opacity, intensity and geometric width through the reserved 16 px reach can change on hits. Reject widths beyond that reservation. Changing a width used to rank candidates requires rebuilding. The 600p pair and trio changed 28,006 and 56,566 weighted slots respectively across five width transitions.
- Remove an owner at zero opacity before limiting the candidate list. Rebuild on disappearance and return. Moving an opaque wall across the view and clearing it also forced rebuilds. Each subsequent hit matched the updated scene and clearing restored the original field.
- Unit tests changed the pose, projection, viewport, depth, sample layout, coverage and ownership revisions individually. The fixture supplies these revisions explicitly. Live change detection, cross-view lifetimes and cache hit rates remain untested.

**Verification.** Each correctness scene exercised nine geometric hits and six rebuilds, then six weighted hits and six rebuilds. Every seed and premultiplied RGBA8 effect sample matched a separate forced rebuild. All 21 [Stage 6 hashes](../ref/plan_00033_6c.csv) matched across the five-owner board, pair and trio. The solo case used the one-owner control. The two-owner approximation still has its known overlap limits. Independent transparent surfaces and final composition remain unchanged.

**Reproduction.** Base `c7831b2` plus diagnostics, release test SHA-256 `2e4809e06aafb30612205f31eaf93c2a10efb006547af69ca5502f86914a814d`, RTX 5070 Ti 617.42, Vulkan 4× MSAA. Follow the [Stage 9A harness](#stage-9a-results) with `RWR_OUTLINE_PASS=reuse` for 600 near, pair and trio, `reuse-probes` for the 387 pair board and `reuse-gpu` for timings. The first 387 pair correctness pilot preceded an assertion-only cleanup. All 18 supervised processes recovered. Peak sampled growth was 763 MiB. Local scripts and logs are under `experiments/screen-space-outlines/c7831b2-reuse/` and `target/screen-space-outlines/c7831b2-reuse/`.

Run both scene orders with four balanced blocks each, 12 warm-ups and eight timed replays per block. Each cell summarises 16 block medians across two prebound styles, a 2 px base and a 12 px flash. Hits won all 96 paired comparisons. GPU timestamps cover propagation when required and candidate shading. They exclude capture, CPU setup, readback, composition and presentation. DX12 and viewer frame times remain unmeasured. Release library tests passed 186 with 106 ignored. Formatting passed and Clippy retained 44 pre-existing warnings outside these changes.

### Stage 9E — Specialise the two-owner kernel

- [x] Share the initial mask expansion and compare separate dense relative jumps with two explicit seed and score pairs. Keep both candidates in traversal order.
- [x] Compare both slots after every step. Exercise repeated owners, empty lanes, tied scores, evictions and the five-owner board. Verify the final Stage 6 hashes.
- [x] Time full rebuilds on the pair and trio at 600p and 1080p. Include repeat controls and report the trade-off against the existing loop.

#### Stage 9E results

**Decision approved.** Use explicit pairs for dense geometric rebuilds with two relative seeds. Keep the loop for other budgets and encodings, including the weighted reference. Stage 9D hits already skip propagation. This optimisation applies to misses and moving views.

[Shader](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/owners.wgsl) · [Replay and tie tests](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/relative.rs) · [Block medians and p95](../ref/plan_00033_9e.csv)

| Scene | Loop µs | Explicit pair µs | Paired change | Repeat variation, loop / pair |
| --- | ---: | ---: | ---: | ---: |
| 800 × 600 pair | 221.9 | 191.1 | −14.01% | 0.21% / 0.36% |
| 800 × 600 trio | 255.7 | 214.7 | −15.97% | 0.22% / 0.19% |
| 1920 × 1080 pair | 517.3 | 452.9 | −12.31% | 0.19% / 0.19% |
| 1920 × 1080 trio | 616.3 | 532.4 | −13.60% | 0.03% / 0.23% |

Explicit pairs won all 64 paired comparisons. At 1080p this saved about 64 µs per pair rebuild and 84 µs per trio rebuild.

**What changed.** Both paths use the same source masks, initialisation and five separate jumps. The specialised path reads both slots of each neighbouring sample explicitly and keeps two seed and score pairs. A duplicate challenges only its own slot. A new owner challenges the worse candidate, with ties resolved by packed seed. Preserving the slot order also preserves traversal at the next jump. Both paths use six dispatches, 16 × 16 workgroups and two scratch buffers, each storing 32 bytes per cropped pixel across four sample lanes. The experiment measures GPU time. It cannot establish how the compiler allocated registers.

**Correctness.** Both slots matched after every step on the pair and trio at both resolutions, the pilot and the five-owner board. All three [Stage 6 two-owner hashes](../ref/plan_00033_6c.csv) matched. A 5 × 3 fixture checked exact winners for tied distances, duplicate owners, eviction, coincident starts, empty lanes and owner 31. The existing coordinate comparison also passed on the board and 600p trio. The optional two-owner approximation and its existing limitations remain unchanged.

**Reproduction.** Base `d528a39` plus diagnostics, release test SHA-256 `ebe5ba6be48a5d6bc40131926a2d63d82c8707d8b62b41379f02649fed5e8771`, RTX 5070 Ti 617.42, Vulkan 4× MSAA. Use the [Stage 9A harness](#stage-9a-results) with `RWR_OUTLINE_PASS=specialised` for the 387 pair pilot and each scene above, `specialised-probes` for the 387 pair board and `specialised-gpu` for timings. Local scripts and logs use `experiments/screen-space-outlines/d528a39-pair/` and `target/screen-space-outlines/d528a39-pair/`. All 23 supervised processes recovered including the initial checks before lint cleanup. Peak sampled growth was 832 MiB.

Run the four cases forwards and backwards. Each process rotates two copies of each method through four balanced blocks, with 12 warm-ups and eight timed replays per block. Times are medians of 16 block medians per method. Changes use paired percentages within blocks. Repeat variation is the median absolute percentage change between the two copies of one method. Timings exclude capture, readback, shading, composition and presentation. DX12 and viewer frame times remain unmeasured. Release library tests passed 186 with 106 ignored. Formatting passed and Clippy retained 44 pre-existing warnings outside these changes.

### Stage 9F — Consolidate compute passes

- [x] Run the 9E explicit pair kernel with six passes or a single pass. Share one pipeline and all six bind groups. Keep every dispatch and intermediate field write.
- [x] Compare both slots at all six steps, including the tie fixture, the five-owner board and the 9E pair and trio. Check archived hashes.
- [x] Measure host recording and GPU propagation separately. Repeat each method, reverse scene order and report queue submissions and logical writes.
- [x] [Carry the findings into Plan 25](plan_00025_compute_rasterisation.md#stage-3--resolve-depth-and-contention) and recommend which schedule to take to Stage 10.

#### Stage 9F results

**Decision approved.** Carry a single compute pass per two-owner rebuild into Stage 10. Keep all six ordered dispatches. A hit on the Stage 9D cache still skips the chain. The viewer is unchanged.

[Schedule comparison](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/relative.rs) · [Timing harness](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/contours/dilation.rs) · [CPU and GPU block medians and p95](../ref/plan_00033_9f.csv)

| Scene | CPU recording µs, six → one | GPU propagation µs, six → one | Paired GPU change | Logical writes per chain MB |
| --- | ---: | ---: | ---: | ---: |
| 800 × 600 pair | 1.85 → 0.70 | 190.6 → 168.1 | −11.89% | 28.33 |
| 800 × 600 trio | 1.85 → 0.75 | 213.9 → 190.8 | −10.80% | 31.74 |
| 1920 × 1080 pair | 2.85 → 1.25 | 453.4 → 430.7 | −5.04% | 82.38 |
| 1920 × 1080 trio | 2.35 → 0.90 | 532.6 → 509.0 | −4.39% | 93.63 |

The single pass won all 64 paired GPU comparisons. Savings stayed near 23 µs as field size grew, consistent with a fixed cost. This test cannot isolate individual backend barriers or driver operations. Median absolute GPU variation between identical repeats was 0.04–0.34%. CPU recording won 51 of 64 comparisons and had a lower median in every matched scene and recording position. Position strongly affected these short intervals, with 19–79% median absolute variation between repeats. Treat the CPU figures as directional.

**Work accounting.** Both schedules share the 9E pipeline, six bind groups and two scratch buffers. One pass binds the pipeline once instead of six times. Initialisation and five jumps each write a full cropped field of two 32-bit slots across four MSAA lanes, or 32 bytes per pixel per dispatch. Five intermediate fields and one final field give the logical totals above. Physical memory traffic was unmeasured. Each timed replay records four chains into one encoder and submits once for all four. Timestamp resolution and readback use separate commands outside the measurements. Recording time covers opening the pass through closing it, excluding timestamp commands, encoder creation, finish, submission and waiting.

**Verification.** Every prefix matched for both slots on all lanes. The pilot, five-owner board and four scene captures matched the six 9E hash references. The board and both 600p scenes also matched [Stage 6](../ref/plan_00033_6c.csv). The tie and eviction fixture passed, as did the 9E loop comparison on the board and 600p pair.

**Reproduction.** Base `d868ed8` plus diagnostics, release test SHA-256 `66f075b267c969e058c87ced798eeb024006b4cf0fb2db88c3628ed7a2b213fe`, RTX 5070 Ti 617.42, Vulkan 4× MSAA. Use the [Stage 9A harness](#stage-9a-results) with `RWR_OUTLINE_PASS=schedule` for the 387 pair pilot and each scene above, `schedule-probes` for the 387 pair board and `schedule-gpu` for timings. Run scenes in both orders with four balanced blocks per process, 12 warm-ups and 32 timed replays per block. Each time is the median of 16 block medians including the repeats. Changes are median paired percentages. The measurements exclude capture, composition and presentation. DX12 and viewer frame times remain for Stage 10.

Local scripts and logs use `experiments/screen-space-outlines/d868ed8-passes/` and `target/screen-space-outlines/d868ed8-passes/`. All 17 processes recovered. Peak sampled growth was 756 MiB. Release library tests passed 186 with 106 ignored. Formatting passed and Clippy reported the same 44 existing warnings.

### Scratch estimates

Two full-resolution ping-pong buffers, one packed coordinate per candidate per pixel. Excludes owner lookups, MSAA storage, depth, output and other effects.

| Resolution | One candidate | Two candidates | Four candidates |
| --- | ---: | ---: | ---: |
| 800 × 600 | 3.84 MB | 7.68 MB | 15.36 MB |
| 1920 × 1080 | 16.59 MB | 33.18 MB | 66.36 MB |
| 3840 × 2160 | 66.36 MB | 132.71 MB | 265.42 MB |

At 4K, five full-screen jumps with nine reads and one write of four bytes per pixel imply 1.66 GB of logical accesses per frame for one candidate. Measure GPU time and physical traffic separately. Available VRAM alone cannot predict throughput.

## Stage 10 — Benchmark and decide

- [x] Use the [supervised GPU harness](../archive/plan_00036_gpu_benchmark_harness.md#review-log) for release comparisons on Vulkan and DX12. Estimate peak allocations including all views, MSAA lanes, effect buffers and resize overlap before scaling resolution. Use repeated identical controls and alternate run order. Keep serial timings separate from profiling.
- [x] Follow the [LAB BENCH](../../skills/benchmark-lab-bench/SKILL.md) and [Photographrwr](../../skills/photographrwr/SKILL.md) workflows. Compare the current renderer, main-only control, D alone, E alone and D + E. Hold skinning, submission, camera, resolution, MSAA and clip constant. Report missing visual features in each control.
- [x] Verify the [preset instance counts](#outline-presets) in frozen direct and indirect controls, exercise width changes on one extraction and compare the production Classic paths on Low, Medium and High.
- [ ] **Conditional on viewer integration.** Exercise live width changes, the compatibility fallback and High with compaction bypassed in a live Standard view. See [integration limits](#integration-checks-and-limits).
- [x] Test small and large projected characters, sparse and crowded views, overlapping effects, playback and pause. Include 4K where practical. Record per-pass GPU time where available, end-to-end median and p95, scratch memory, draw calls and dispatches. Keep readbacks and diagnostic captures outside timings.
- [x] Compare contour continuity, incorrect owner counts, uncovered gaps, temporal instability and alpha against the agreed references. Report the cost of adding D to E and E to D separately. Confirm which results transfer to [Plan 25](plan_00025_compute_rasterisation.md).

### Stage 10 comparison protocol

- [x] **10A · Assemble the controls.** Keep the viewer unchanged. Extend the frozen hardware trial with an opaque GPU implementation of the Stage 8.5 reference. Compare Classic, main only, internal D, external E and Standard D + E, including delivery to the same four-sample colour target. Keep selected glows separate from the narrow line comparison.
- [x] **10B · Verify the images.** Check the independent CPU masks against GPU samples before timing. Include the approved 1.25 px floor, motion, grid, overlap and varying widths. Check sample alpha separately from resolved appearance.
- [x] **10C · Measure.** Run supervised Vulkan and DX12 release pilots first. Keep paired GPU profiling and serial measurements separate. Track storage, calls, robust timing summaries and the effect of each added filter.
- [x] **10D · Review integration.** Check submission, skinning, bypass and fallback capabilities. Record limits and recommend how to proceed at Checkpoint E.

**Admission estimate.** One frozen view per process, no concurrent resize or glow allocation. At 1080p the four-sample RGBA16F and Depth32Float reference costs 95 MiB, owner/depth and packed output 64 MiB each. Allow 128 MiB each for winners and lane readback, 64 MiB for tables and staging overhead, plus 3,072 MiB for the headless app. Use the Stage 9 guard of 4,096 MiB peak growth, 512 MiB resize allowance and 2,048 MiB reserve. Recheck before expanding. A four-lane 4K output alone needs 253 MiB and the audit buffer 506 MiB. Check binding limits before attempting either.

### Stage 10 results

**Checkpoint E approved.** Keep Classic as the default and fallback. Standard improves distant silhouette control, but removing the second instance did not pay for generating and delivering the new contours in these tests. Keep Standard and Enhanced as research references. Revisit them when the renderer already has reusable per-character surfaces. The viewer, Photographrwr and graphics presets are unchanged.

#### Matched opaque controls

Base `b169c1d` plus [test-only diagnostics](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/decision.rs). All five paths use the same frozen posed points, camera, direct submission, RGBA16F target and four MSAA lanes. Classic draws both billboard instances. Main only drops all outlines. D adds only limb separation. E adds only the silhouette. Standard combines them. The optional Enhanced glow and Stage 9 jump propagation are outside these measurements.

The [filter](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/decision/lines.wgsl) visits every overlapping owner in a padded tile. Each 16 × 16 workgroup loads a 24 × 24 depth patch for one owner and lane at a time. Internal lines use a square neighbourhood and the 2.5-unit depth gap. External lines use bounded Euclidean distance. Keep the [approved width rule](#distance-scaling-results), a quarter of projected voxel width clamped to 1.25–4 px outside and half that width inside. The nearest body wins, with later draws winning equal depths. Only black lines in front contribute. Multiplication of their transmittances is specific to this opaque black-ink comparison.

**Correctness.** The [sample audit](../ref/plan_00033_10_samples.csv) covers 99 comparisons and 374,556,744 lane checks. No RGBA channel exceeded the existing 1.1 byte tolerance. Peak absolute error was 0.603 byte or less. The audit compares GPU output to independent CPU masks over the main-only hardware colour and alpha. Classic has a different silhouette by design. They cannot distinguish two owners contributing identical black ink. Keep the [ownership diagnostics](#stage-6-results) and [transparent overlap controls](#stage-7-results) for that purpose.

- Both backends passed near, far, overlapping pair, full and partial grid controls. Standard covered 219,546 samples on the 1080p full grid and 543,170 on the partial grid on both backends. A one-character width pulse in the 800 × 600 trio changed Standard coverage from 52,004 to 54,106 samples and back to 52,004. It rebuilt the style bindings on the same extraction. Live animation of widths in the viewer remains untested.
- Checked seven playback poses, three zoom positions and two additional orbit views on Vulkan, plus the middle playback pose on DX12. These samples check gaps and coverage at specific poses. Continuous motion and perceived shimmer still need viewer review if adopted.
- The first DX12 full grid failed at one lane and reproduced on a second run. At (952, 832), lane 0, draw 44, subtracting two rounded view distances gave 2.5 for a gap of 2.499938. The difference added a false internal line in the CPU reference. Compare positive reverse depths with `near × (source − centre) ≥ 2.5 × centre × source` in WGSL and use double precision distances for the CPU check. Both backends passed without relaxing tolerance. Reproduce the threshold discrepancy with `RWR_LEGACY_GAP=1`.

#### Timing and storage

GPU times in ms. The last two columns measure the additional cost of each filter when the other is present. They are differences of medians between otherwise matched render chains.

| Backend and view | Classic | Main only | D | E | Standard | Add D to E | Add E to D |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan 800 × 600 full | 0.432 | 0.166 | 0.278 | 0.291 | 0.437 | 0.146 | 0.159 |
| Vulkan 1080p near | 0.041 | 0.037 | 0.328 | 0.328 | 0.374 | 0.046 | 0.047 |
| Vulkan 1080p pair | 0.063 | 0.044 | 0.359 | 0.359 | 0.445 | 0.086 | 0.086 |
| Vulkan 1080p full | 0.391 | 0.167 | 0.478 | 0.493 | 0.667 | 0.174 | 0.189 |
| Vulkan 1080p partial | 0.558 | 0.224 | 0.708 | 0.754 | 1.277 | 0.523 | 0.569 |
| DX12 800 × 600 full | 0.429 | 0.163 | 0.301 | 0.475 | 0.527 | 0.052 | 0.226 |
| DX12 1080p near | 0.041 | 0.029 | 0.943 | 0.948 | 0.954 | 0.006 | 0.011 |
| DX12 1080p pair | 0.059 | 0.037 | 0.979 | 0.982 | 0.993 | 0.011 | 0.014 |
| DX12 1080p full | 0.385 | 0.163 | 1.075 | 1.128 | 1.183 | 0.054 | 0.108 |
| DX12 1080p partial | 0.536 | 0.217 | 1.369 | 1.487 | 1.732 | 0.245 | 0.363 |

**Where the time went.** The 1080p full grid saved 0.224 ms on Vulkan and 0.222 ms on DX12 by removing the second instance. In Vulkan / DX12 order, Standard spent 0.200 / 0.191 ms gathering surfaces, 0.395 / 0.880 ms filtering and 0.072 / 0.112 ms delivering the four lanes. The filter still covers the viewport for one character and visits more owner lists in crowded tiles. On the 800 × 600 Vulkan grid the difference between Classic and Standard was only 0.005 ms. Repeating both grid sizes in fresh processes preserved the result. Separate profiling cannot establish the cause of the DX12 difference.

Serial ms from encoder creation through submission and completion. Each pair is median / p95. [Per-block results](../ref/plan_00033_10_cost.csv) include all controls, timestamps, calls and allocation counts. Draws and dispatches below apply to D, E and Standard. Classic and main only use one indexed draw per visible character and zero outline dispatches.

| View | Vulkan Classic | Vulkan Standard | DX12 Classic | DX12 Standard | Draws + dispatches | Working buffers |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 800 × 600 full | 0.523 / 0.833 | 0.653 / 2.301 | 0.600 / 1.581 | 0.885 / 3.126 | 275 + 4 | 17.1 MiB |
| 1080p near | 0.105 / 0.221 | 0.497 / 0.694 | 0.124 / 0.613 | 1.310 / 3.972 | 2 + 2 | 69.7 MiB |
| 1080p pair | 0.110 / 0.149 | 0.571 / 0.895 | 0.152 / 0.398 | 1.336 / 4.063 | 3 + 3 | 71.3 MiB |
| 1080p full | 0.533 / 1.290 | 0.882 / 1.753 | 0.537 / 1.406 | 1.567 / 4.185 | 275 + 3 | 68.1 MiB |
| 1080p partial | 0.653 / 0.970 | 1.535 / 2.223 | 0.707 / 2.657 | 2.208 / 4.526 | 212 + 4 | 82.8 MiB |

The working subtotal includes winners, slots, rectangles, expanded bins and packed output. Attachments, other fixture resources and staging are additional. The output alone costs 63.3 MiB at 1080p. Peak observed whole-board growth across the 57 successful supervised runs was 996 MiB. All recovered. The two earlier threshold failures are excluded from timings. Defer 4K until the 253 MiB output and 506 MiB audit readback can be safely split or qualified against binding limits.

**Reproduction.** Use the [Stage 2 supervisor](#stage-2-reproduction) and admission settings above on the RTX 5070 Ti, driver 617.42. Set `RWR_CAMERA_HDR=1` and run `RWR_OUTLINE_PASS=decision` for the 513 × 387 pilot and lane checks, then `decision-gpu` and `decision-serial` separately. Use fresh output paths. The measured release test executable had SHA-256 `d097845bbcdabe2db1da13014c95da137eb73324b463ad1f3d8a7d19b83fdcdc`. Local logs are under `target/screen-space-outlines/b169c1d-decision/`.

Each process ran the five controls forwards then backwards with 12 warmups and 24 measured samples per control per block. Both full grids ran twice for four blocks each. Tables use the median of block medians and median of block p95s. Timestamp resolution and readbacks run outside the measured work. These isolated render chains exclude skinning, building bins and widths, Bevy updates and presentation. Desktop activity and serial tails limit small comparisons. Do not translate the differences into viewer FPS.

#### Integration checks and limits

`cargo fmt --all --check` passed. `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe --lib` passed 187 tests with 106 ignored. The focused release Clippy check with `--lib --tests --no-deps` completed with 44 existing test-build warnings including three library duplicates. After renaming local bounds in the failure report, the final binary passed a fresh 1080p full grid on both backends with 71,344 internal, 148,202 external and 219,546 combined samples each. These two confirmations are separate from the timing series.

- With `RWR_OUTLINE_INDIRECT=1`, all native samples matched direct drawing for both one and two instances on 274 draws at 800 × 600 on both backends. The test preserves the even character slot and submits one indexed indirect command per character. Production multi-draw grouping and the compacted argument writer still draw two instances. `RWR_OUTLINE_PULSE=1` enables the width test.
- Build with `cargo build --release --locked --bin animatrwr`. Under the same supervisor run `animatrwr benchmark --headless --preset quick --grid full --skeleton off --package game/vanilla` with the options below. Each Vulkan Classic control completed 250 playing and 250 paused frames at 800 × 600, 4× MSAA, 274 models, 577,013 points and zero missing or fallback frames. All three recovered. One run per profile confirms routing and playback only.

| Options | Active path | Playing median / p95 (ms) | Paused median / p95 (ms) |
| --- | --- | ---: | ---: |
| `--graphics low --submission direct` | Vertex direct | 2.167 / 3.352 | 2.135 / 3.285 |
| `--graphics medium --submission indirect` | Compute indirect | 2.143 / 3.211 | 2.145 / 3.271 |
| `--graphics high` | Compute indirect, 137,000 compacted members | 1.961 / 3.177 | 1.947 / 3.022 |

The frozen trial takes the posed geometry before High compaction. Release tests cover compaction bypass for unsupported cameras, jobs, limits and capacity. No unsupported hardware was forced. Keep Classic when surface storage, compute or MSAA support is missing. Before offering a viewer switch, verify live fallback, Low vertex-skinned capture, High bypass and compacted multi-draw, transparency, moving width changes and Enhanced effects together. Do not infer these from the opaque trial.

**Carry forward to Plan 25.** Preserve per-character, per-lane depth and identity, stable tie handling, independent translucent surfaces and the threshold regression. Use the [hardware references](#stage-2-results) and [overlap captures](#stage-7-results) to check geometry first. Compare incremental filter and delivery costs with surfaces already available before deciding whether to replace Classic.

**Checkpoint E** — Compare the cost of the second billboard layer with the full cost of surface capture, outline generation and composition. Decide whether to retain the current renderer, offer a screen-space option or pursue a replacement. Review hardware requirements and fallback behaviour with [Plan 27](../plan_00027_point_cloud_render_strategies.md) before changing defaults.

### Handover to compute rasterisation

- [x] Retain Classic for its sharp edges, lower measured cost and hardware compatibility. Accept its thinner silhouettes at range for now. Keep the [1.25–4 px exterior](#distance-scaling-results) and [optional glow](#glow-comparison) as visual targets for later experiments.
- [x] Carry the [paired image hashes](../ref/plan_00033_1c.csv), [hardware depth and coverage](#stage-2-results), [owner diagnostics](#stage-6-results), [overlap tests](#stage-7-results) and [time and memory costs](#timing-and-storage) into Plan 25. Preserve character and point identity, depth and deterministic ties per MSAA lane. The 8-byte record and tile dimensions can change.
- [ ] Start [Plan 25 · Stage 1](plan_00025_compute_rasterisation.md#stage-1--measure-visibility-and-define-the-workload) with those references. Compare hardware and compute winners before changing the outline algorithm. Carry the two-layer reference and failure cases forward. Production adoption is a separate decision.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| Stage 1 · References and cost | [Results](#stage-1-results) · `6cc58e2` plus diagnostics | Proceed to Stage 2 at the user’s request. Keep the proposed widths provisional. |
| A · Surface ownership | [Results](#stage-2-results) · `1b2402c` plus diagnostics | Approved. Keep 8-byte winners and four lanes, test contours on occupied tiles and investigate bounded composition. Keep the hardware fallback. |
| B · Limb separation | [Results](#stage-4-results) · `b570783` plus diagnostics | Approved tiled direct for internal contours. The user finds the new edges rougher than the enlarged quads. Compare edge shape before tuning widths. |
| C · Ownership and quality | [Results](#stage-6-results) · `b63dd82` plus diagnostics | Approved two distinct owners for approximate effects and independent expansion for exact transparency. |
| D · Visual review | [Stage 8](#stage-8-results) and [distance scaling](#distance-scaling-results) · `f83e39f` plus diagnostics | C approved for ordinary width, with a 1.25–4 px exterior. [Preset design](#outline-presets) accepted. Checkpoint D signed off. Keep the Stage 8 glow and static cues for comparison and revisit tuning in the viewer. |
| E · Recommendation | [Stage 10 results](#stage-10-results) · `b169c1d` plus diagnostics | Approved. Retain Classic as default and fallback. Carry Standard and Enhanced into Plan 25 as research references. |
