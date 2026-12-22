# animatrwr — Screen-space outlines and character effects

**Status** — Next rendering investigation · Stage 1 pending · Planning baseline `15d13fe` · No implementation started

Can we draw one billboard per voxel, keep the arm readable against the torso and give distant characters a clear silhouette? Investigate **local depth-aware contours (D)** for internal edges and **a bounded screen-space distance field (E)** for external outlines and effects. Compare each separately and together. Keep the current renderer available throughout.

## Progress

| Stage | Deliverable | Review |
| --- | --- | --- |
| 1 | [Define the visual references](#stage-1--define-the-visual-references) | Next · Hardware controls |
| 2 | [Capture a reusable surface](#stage-2--capture-a-reusable-surface) | A · Surface ownership |
| 3 | [Draw internal contours](#stage-3--draw-internal-contours) | Pending |
| 4 | [Compare tiling and separable dilation](#stage-4--compare-tiling-and-separable-dilation) | B · Limb separation |
| 5 | [Build the external distance field](#stage-5--build-the-external-distance-field) | Pending |
| 6 | [Resolve competing outlines](#stage-6--resolve-competing-outlines) | C · Ownership and quality |
| 7 | [Combine internal and external outlines](#stage-7--combine-internal-and-external-outlines) | Pending |
| 8 | [Animate appearance and test accessibility](#stage-8--animate-appearance-and-test-accessibility) | D · Visual review |
| 9 | [Reduce bandwidth and reuse work](#stage-9--reduce-bandwidth-and-reuse-work) | Pending |
| 10 | [Benchmark and decide](#stage-10--benchmark-and-decide) | E · Decision and [Plan 25 handover](#handover-to-compute-rasterisation) |

Stop at each checkpoint and record the decision below. Keep experiments under `experiments/` and rebuildable evidence under `target/screen-space-outlines/<revision>/`. Agree on production changes separately.

## How the investigations fit together

**Research order.** Start with the hardware billboard renderer. Capture the existing two-layer result and a main-only control, then test internal contours and external silhouettes separately and together. Review appearance, frame time and peak memory at [Checkpoint E](#stage-10--benchmark-and-decide) before starting [Plan 25](plan_00025_compute_rasterisation.md). Keep the current renderer as the fallback throughout. A useful result can be a surface specification even if the new outlines cost too much.

| Prior evidence | What to reuse |
| --- | --- |
| [Plan 18 · Visibility audit](plan_00018_voxel_rendering.md#7c1--measure-which-voxels-contribute) | In the paused full grid, 5,829 points at 800 × 600 and 7,924 at 1920 × 1080 won only through the outline layer. Use these views to find lost silhouettes and gaps. Each point may cover several samples. |
| [Plan 35 · Compact winners](archive/plan_00035_surface_storage.md#cloud-input-for-plan-37) | Start with the experimental 8-byte depth and owner record per cloud and sample, addressed through an 8 × 8 tile directory. Reuse the [shared output](archive/plan_00035_surface_storage.md#shared-output) for comparisons. Keep the information needed by contours available before colour resolve. |
| [Plan 37 · Fragment provider](archive/plan_00037_unified_transparency.md#5e-results) | Test intersecting transparent meshes later with the opt-in provider. The [5J.4 settings](archive/plan_00037_unified_transparency.md#5j4-results) apply to mesh capture. Choose contour workgroup sizes independently. The viewer and exports still run without this plugin. |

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
| External thickness per side | 2–5 physical px at range, up to 10 px close up |
| Internal thickness | 1–3 px, test up to 5 px |
| Internal depth gap | Start at 2.5 world units and tune against the references |
| Maximum effect reach | 16 px, extend to 32 px for wide glows |
| Workgroup | 16 × 16, compare 8 × 8 and 32 × 8 |
| Candidate count | One baseline, two distinct owners preferred for comparison |

## Stage 1 — Define the visual references

- [ ] Record the actual revision, backend, camera, graphics path, compaction state and clip time. Start with the paused [7C.1 views](plan_00018_voxel_rendering.md#7c1--measure-which-voxels-contribute) using `running` at 0.35 s of clip time. Use the [hash comparison workflow](../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) for matched controls. Establish new references where inputs differ.
- [ ] Use the [existing outline views](../../docs/outline-baseline/README.md) and capture fresh controls with the current [billboard shader](../../crates/bevy_voxel_anim/src/skinned_billboard.wesl). Record both widths, depth bias, pose, projection, viewport and sample count.
- [ ] Include arms over torsos, crossed legs, sloping shoulders, hat brims, gaps between boots, two overlapping characters in both orders and a foreground wall. Include poses where an internal line should be absent.
- [ ] Compare single, full and partial grids at 800 × 600 and 1920 × 1080. Include a slow orbit, zoom, playback and a pause. Track outline width in pixels and visible gaps at distance. Mark representative crops and record the expected internal and external edges before tuning either method.

## Stage 2 — Capture a reusable surface

Use the [hardware visibility experiment](archive/plan_00035_surface_storage.md#3e5e--hardware-visibility) to supply main-only samples first. Keep geometry, pose, camera, clipping and tie order fixed. High’s compaction mask identifies possible contributors. The contour pass needs the actual winning surface even when compaction is bypassed.

- [ ] Render the same scene with the current two layers and with one main billboard per point. Compare the main-only surface against an independent main-only hardware colour and depth reference. Simply discarding outline winners from the two-layer image can hide the main samples behind them.
- [ ] Record the following information for each covered sample. Demonstrate that the compact representation and its lookup tables can supply it. Document any extra storage and the cost of reading neighbouring tiles.

| Information | Rule to verify |
| --- | --- |
| View, pixel and MSAA lane | Keep all four lanes through ownership and shading. Use 1× for isolated checks. Never average integer IDs. |
| Cloud instance and local point | Resolve the point page and style through the owning instance. Two characters sharing geometry may have different poses, opacity and outlines. |
| Depth and coverage | Keep reverse-Z ordering, opaque rejection and deterministic ties. Distinguish empty from valid zero depth. Derive linear view depth for contours and unbiased depth for fading. |
| Independent contributions | Preserve one nearest point per cloud per sample before applying opacity. Zero opacity reveals other clouds behind it while deeper voxels of the same cloud stay hidden. |
| Outline source | Track main versus outline in the two-layer reference. For a generated edge, retain its source owner, sample and depth separately from the destination. |

- [ ] Compare thin edges, touching characters, empty tiles, two overlapping fades and wall occlusion. Map missing outline-only coverage separately from incorrect main ownership. Identify silhouette gaps where a point has no main sample to seed an outline.
- [ ] Measure the cost of producing and reading winners against the current path before adding contour work. Include directory, winner and output allocations. Compare shared gathering with [D.6](plan_00018_voxel_rendering.md#7c7d6-results) only under matched conditions.

**Checkpoint A** — Review the sample data, main-only parity, lost outline coverage and memory budget. Agree which differences the contours should recover. Keep [surface opacity](plan_00018_voxel_rendering.md#7c3--fade-the-winning-surface) independent of compaction.

## Stage 3 — Draw internal contours

- [ ] Build an exhaustive local reference up to 5 px. Compare linear view depths within one character. Let a nearer forearm place a contour on a farther torso, preserving the forearm's own colour.
- [ ] Test depth gap, slope rejection and projected voxel spacing. Use bone identity as a diagnostic cue. Check for false seams on continuous surfaces and instability at oblique angles. The existing depth bias and a depth-gap threshold need separate calibration.
- [ ] Retain a D-only external dilation control at 2, 5 and 10 px to measure what the distance field adds.

## Stage 4 — Compare tiling and separable dilation

- [ ] Compare direct neighbourhood search, tiled direct search, horizontal then vertical dilation, and a fused tiled version. Separate edge detection from expansion. Check owner and depth at the destination. A single horizontal winner can discard a valid vertical candidate.
- [ ] For a 16 × 16 output tile and radius 5, cooperatively load a 26 × 26 region including the halo. Synchronise, produce 16 × 26 horizontal results, synchronise again and write the vertical result. Keep partial tiles participating in barriers. Test odd viewport sizes and tile boundaries.
- [ ] At eight bytes per element, the two shared arrays need 8,736 bytes before extra state or padding. Check per-workgroup limits independently of VRAM. Compare 676 input loads per tile with 30,976 naive lookups. Measure actual time, cache effects and occupancy where available.
- [ ] Compare a square mask with a round reference. Two 11-tap passes reproduce square binary dilation. Test depth-aware ownership and round corners separately.

See NVIDIA's [Image Convolution with CUDA](https://developer.download.nvidia.com/assets/cuda/files/convolutionSeparable.pdf) for cooperative tile loading and halo reuse. Dilation selects candidates, whereas convolution accumulates weighted samples. See also the [WGSL barrier rules](https://www.w3.org/TR/WGSL/#workgroupBarrier-builtin).

**Checkpoint B** — Choose the simplest internal method that preserves the accepted contours in stills and motion. Retain tiled direct search if separability loses important edges.

## Stage 5 — Build the external distance field

- [ ] Extract visible boundary seeds. Store screen coordinates so composition can retrieve owner, depth and colour from the original surface. Define how a seed identifies the correct sample at mixed-coverage pixels.
- [ ] Implement bounded [jump flooding](https://www.comp.nus.edu.sg/~tants/jfa/i3d06.pdf) with one nearest seed. Start with jumps of 16, 8, 4, 2 and 1 px. Clamp final reach to 16 px. Compare Euclidean and square distances for the voxel aesthetic.
- [ ] Build a slow exhaustive reference over the same radius with deterministic ties. Compare distance error, missed outlines, incorrect owners and frame-to-frame flicker. JFA is approximate.

## Stage 6 — Resolve competing outlines

A pixel lies 8 px from a red character with a 12 px outline and 4 px from a blue character with a 2 px outline. Only red reaches the pixel. A nearest-only field can lose red. Repeat with swapped depths, a third character and a blocking wall.

- [ ] Compare one nearest seed, one weighted by `distance − width`, two nearest **distinct character owners** and four as a stress test. Deduplicate during propagation. Record the cost of looking up IDs or carrying them with the seeds.
- [ ] Define foreground rejection, selection priority, tie-breaking and whether overlapping glows add or compete. For per-voxel variation, test distinct style regions within one character. Include separate selection fields as an alternative.
- [ ] Compare every variant with exhaustive results during a pulse. A width change can invalidate weighted propagation. A fixed geometric field can survive appearance changes within its reach, but a limited candidate set can miss a valid owner.
- [ ] Treat a fixed number of nearest seeds as an approximation for effects. Compare against independent per-owner expansion where several fading outlines reach one sample. Preserve all required contributions for exact transparency or retain the reference path.

**Checkpoint C** — Review error maps and animated overlaps alongside time and memory. Choose the smallest candidate set that satisfies the agreed visual rules.

## Stage 7 — Combine internal and external outlines

- [ ] Compare contour colour, translucent edges and glow on both [camera formats](plan_00027_point_cloud_render_strategies.md#camera-colour-policy). Check the final SDR image and transparent captures for clipping or fringes. Keep brightness effects optional so the reference palette survives unchanged.
- [ ] Composite the main surface, internal contours and external field with explicit depth and ownership rules. Check character contacts, walls, viewport edges and transparent backgrounds. Include a character just outside the viewport whose expanded outline could reach it.
- [ ] Scale external width using projected character height, with adjustable limits. Compare a stable model extent against animated bounds to avoid pulsing as limbs move. Check camera fitting, culling margins, resolution changes and F12 framing.
- [ ] Resolve a fading character's surface before applying opacity once per sample. Fade its outlines with their owner. Keep the background available and check for black remnants at zero opacity. Verify the [surface opacity contract](../../crates/bevy_voxel_anim/docs/render-architecture.md#surface-opacity-contract) against opaque scene depth.
- [ ] After cloud-only checks pass, try the [Plan 37 crossing](archive/plan_00037_unified_transparency.md#5c4-shared-composition-results) with a pane in front of, behind and cutting through a contour. Supply generated edges at the owning surface depth with stable ties. Check that expanded bounds include outline-only tiles and that overflow rejects the whole mixed result. Keep this experimental check separate from the normal viewer and capture paths.
- [ ] Test [two overlapping ghosts](archive/plan_00035_surface_storage.md#stage-2--establish-the-overlap-reference) whose bodies are disjoint but expanded outlines overlap. Include animated width and halo extent in tile bounds. Where both contribute, preserve both owners through expansion and composition.
- [ ] For [near-camera fading](plan_00018_voxel_rendering.md#7c7e--near-camera-surface-fade), derive internal and external contour opacity from the owning point’s unbiased view depth. Test an expanded edge over a distant character. The background depth at the outline pixel must not control its fade.

## Stage 8 — Animate appearance and test accessibility

- [ ] Prototype a per-character appearance table with independent internal and external colour, width, glow, opacity and effect controls. Change one character sharing geometry with another. Preserve the 8-byte point format and snapshot the effective appearance for F12.
- [ ] Try a red damage flash with a widening silhouette and steady internal contours, a selection halo, an expanding ring, a soft glow and a boots-to-hat reveal. Test localised hits using a position and radius before adding per-bone or sparse per-voxel overrides.
- [ ] Coordinate with [Plan 26](plan_00026_viewer_accessibility.md). Compare high-contrast presets, adjustable line thickness and distinct ring patterns for friendly and hostile characters. Provide static alternatives to flashing and motion. Test readability without colour and against bright and dark backgrounds.

**Checkpoint D** — Review the distant grid, close-up anatomy, animated overlaps, static accessibility options and transparent captures together. Agree on acceptable visual differences before tuning.

## Stage 9 — Reduce bandwidth and reuse work

- [ ] Try packing two 16-bit coordinates into one word. Reserve an invalid sentinel without losing the top-left seed. Check viewport and sample limits. Compare against explicit owner storage and validate decoded results.
- [ ] Profile late JFA jumps fused in workgroup memory. Jumps 4, 2 and 1 need a 7 px halo. Two 30 × 30 arrays of four-byte seeds need 7,200 bytes per 16 × 16 output tile for one candidate. Shrink the valid region after each step and compare against separate dispatches.
- [ ] Skip empty tiles conservatively, including neighbouring effects within reach. Try half resolution for soft glow only. Reuse unchanged fields while paused. Invalidate on changes to projection, viewport, scene depth, surface owners, sample count or propagation parameters.
- [ ] Compare dispatches in one ordered encoder with separate passes. Record intermediate writes and queue submissions independently. Feed findings on tile size, shared memory and contention into Plan 25's point projection experiments.

### Scratch estimates

Two full-resolution ping-pong buffers, one packed coordinate per candidate per pixel. Excludes owner lookups, MSAA storage, depth, output and other effects.

| Resolution | One candidate | Two candidates | Four candidates |
| --- | ---: | ---: | ---: |
| 800 × 600 | 3.84 MB | 7.68 MB | 15.36 MB |
| 1920 × 1080 | 16.59 MB | 33.18 MB | 66.36 MB |
| 3840 × 2160 | 66.36 MB | 132.71 MB | 265.42 MB |

At 4K, five full-screen jumps with nine reads and one write of four bytes per pixel imply 1.66 GB of logical accesses per frame for one candidate. Measure GPU time and physical traffic separately. Available VRAM alone cannot predict throughput.

## Stage 10 — Benchmark and decide

- [ ] Use the [supervised GPU harness](archive/plan_00036_gpu_benchmark_harness.md#review-log) for release comparisons on Vulkan and DX12. Estimate peak allocations including all views, MSAA lanes, effect buffers and resize overlap before scaling resolution. Use repeated identical controls and alternate run order. Keep serial timings separate from profiling.
- [ ] Follow the [LAB BENCH](../skills/benchmark-lab-bench/SKILL.md) and [Photographrwr](../skills/photographrwr/SKILL.md) workflows. Compare the current renderer, main-only control, D alone, E alone and D + E. Hold skinning, submission, camera, resolution, MSAA and clip constant. Report missing visual features in each control.
- [ ] Test small and large projected characters, sparse and crowded views, overlapping effects, playback and pause. Include 4K where practical. Record per-pass GPU time where available, end-to-end median and p95, scratch memory, draw calls and dispatches. Keep readbacks and diagnostic captures outside timings.
- [ ] Compare contour continuity, incorrect owner counts, uncovered gaps, temporal instability and alpha against the agreed references. Report the cost of adding D to E and E to D separately. Confirm which results transfer to [Plan 25](plan_00025_compute_rasterisation.md).

**Checkpoint E** — Compare the cost of the second billboard layer with the full cost of surface capture, outline generation and composition. Decide whether to retain the current renderer, offer a screen-space option or pursue a replacement. Review hardware requirements and fallback behaviour with [Plan 27](plan_00027_point_cloud_render_strategies.md) before changing defaults.

### Handover to compute rasterisation

- [ ] Record the Checkpoint E choice, accepted visual differences and hardware fallback. Include the sample fields, depth and tie rules, test scenes, reference hashes, ownership diagnostics and measured frame and memory costs. Distinguish requirements from implementation details such as an 8-byte record or a specific tile size.
- [ ] Start [Plan 25 · Stage 1](plan_00025_compute_rasterisation.md#stage-1--measure-visibility-and-define-the-workload) with those references. Compare hardware and compute winners before changing the outline algorithm. If D or E is rejected, carry the two-layer reference and failure cases forward. Production adoption is a separate decision.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Surface ownership | | |
| B · Limb separation | | |
| C · Ownership and quality | | |
| D · Visual review | | |
| E · Recommendation | | |
