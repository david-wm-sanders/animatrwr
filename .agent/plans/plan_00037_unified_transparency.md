# animatrwr — Unified transparency for point clouds and meshes

**Status** — Research direction agreed · Stage 1 next · Bevy 0.20.1

Can a transparent pane pass through two fading characters while preserving the right colour at every covered sample? Build a shared ordering and composition step that accepts mesh fragments from hardware and cloud winners from either hardware or compute.

**Primary target · Option E** — [Sparse tiled composition at 4× MSAA](#stage-3--merge-by-sample). Keep hardware triangle rasterisation. Give the compositor independent cloud winners and shaded mesh fragments. Use the same depth ordering and resolve with either cloud rasteriser. Use D and A to establish references. Take the verified per-sample path into E. Defer coverage masks and depth reconstruction until there is a measured need.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Reference and contract](#stage-1--reference-and-contract) | Next · A |
| 2.1 | [Native Bevy OIT](#21--native-bevy-oit) | 1× comparison · C optional |
| 2.2 | [D · Hardware depth peeling](#22--hardware-depth-peeling) | 4× hardware reference |
| 2.3 | [A · Per-sample lists](#23--per-sample-lists) | 4× programmable reference · Checkpoint B |
| 2.4 | [B · Coverage masks](#24--coverage-masks) | Deferred |
| 2.5 | [B2 · Reconstructed depth](#25--reconstructed-depth) | Deferred with 2.4 |
| 3 | [E · Sparse tiled compositor](#stage-3--merge-by-sample) | Primary target · Checkpoint C |
| 4 | [Bound cost and verify integration](#stage-4--bound-cost-and-verify-integration) | Checkpoint D |
| 5 | [Reusable Bevy plugin and upstream review](#stage-5--reusable-bevy-plugin-and-upstream-review) | Exploratory · Checkpoint E |

## Where this fits

[Plan 35 · 5C](archive/plan_00035_surface_storage.md#5c-results) found correct opaque blocking at all 12 probes. Ordinary alpha blending ordered the mesh correctly at only four. Once Bevy has blended glass into the scene colour, the compositor cannot insert a character behind that glass. Drawing the whole overlay earlier merely reverses the error.

Order-independent transparency (OIT) allows contributors to arrive in any draw order. Exact source-over blending still needs their depth order at each sample. Keep the GPU’s triangle rasteriser for meshes. [Plan 25](plan_00025_compute_rasterisation.md#94--investigate-overlapping-transparency) can replace the cloud rasteriser independently. The reusable part is the merge, including opaque depth tests, indexing, sorting, overflow handling and resolve.

[Plan 27](plan_00027_point_cloud_render_strategies.md#stage-4--integrate-compute-rasterisation) can proceed with typed layouts, opaque compute and independent cloud transparency. Gate the claim of **correct intersections with participating transparent meshes** on this plan. Keep mixed transparency optional for hosts and avoid an OIT dependency in point formats.

```mermaid
flowchart TD
    O[Opaque scene and opaque clouds] --> D[Per-sample depth and linear background]
    H[Hardware or compute cloud rasteriser] --> W[One winner per cloud per sample]
    W --> F[Apply surface opacity once]
    M[Opt-in transparent mesh draw] --> L[Covered fragments with depth and colour]
    D --> C[Reject occluded contributors]
    L --> C
    F --> C
    C --> T[Order contributors within each tile and sample]
    D --> R[Blend over opaque colour and resolve once]
    T --> R
```

## Stage 1 — Reference and contract

- [ ] Reuse the [tilted mesh fixture](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration.rs). Keep the present post-main-pass result as a negative control. Compare against a CPU reference for front, middle and rear positions with the camera on both sides. Extend to a subpixel edge, two crossing panes and a full character pair.
- [ ] Record view, pixel, sample coverage, reverse-Z depth, stable tie order and premultiplied linear RGBA. Use a 4× MSAA linear camera. One cloud contributes only its nearest point or outline at each sample. A transparent front winner hides that cloud’s interior. Each visible mesh fragment can contribute independently.
- [ ] Scope the first trial to unlit, conventional alpha blending. Decide explicitly how to report unsupported materials, refraction, additive effects, meshes outside the participating set and equal-depth ties. Keep UI and unrelated cameras outside the trial.

**Checkpoint A** — Agree on reference colours, coverage, material scope and the fallback contract before implementing capture.

## Stage 2 — Capture mesh fragments

The pinned [Bevy OIT plugin](https://docs.rs/bevy/latest/bevy/core_pipeline/oit/struct.OrderIndependentTransparencyPlugin.html) provides a useful comparison. Its [0.20.1 implementation](https://github.com/bevyengine/bevy/blob/a0577b5c6a7b208719dd761c5c6a7a539e472a97/crates/bevy_core_pipeline/src/oit/mod.rs) rejects MSAA above one sample. [The material shader](https://github.com/bevyengine/bevy/blob/a0577b5c6a7b208719dd761c5c6a7a539e472a97/crates/bevy_pbr/src/render/pbr.wesl) submits compatible colours to [oit_draw](https://github.com/bevyengine/bevy/blob/a0577b5c6a7b208719dd761c5c6a7a539e472a97/crates/bevy_core_pipeline/src/oit/draw.wesl) instead of blending them directly. The node stores packed colour, 24-bit depth, 8-bit alpha and a link. Exceeding node capacity can drop fragments.

Use the same mesh, transforms, viewport, colour space and probes throughout. At 4×, check each covered sample before resolve. Compare fragment counts, depth, colour, coverage, duplicate contributions and overflow independently. Keep all prototypes offscreen until review.

### 2.1 — Native Bevy OIT

- [ ] Use a separate single-sample camera with compatible materials. Trace list allocation, clearing, material participation and the resolve schedule. Record precision, sort limits and behaviour when the node buffer fills. Preserve 4× in the viewer.
- [ ] **Optional C.** If the collection buffers can be consumed before resolve, try broadcasting single-sample mesh fragments across four cloud samples. Record errors at silhouettes and intersections. Keep C as an approximate comparison only.

### 2.2 — Hardware depth peeling

- [ ] **D.** Render the closest surviving transparent mesh fragment at each MSAA sample into private multisampled colour and depth attachments. Preserve opaque scene depth. For later peels sample the previous depth and select the nearest fragment behind it using reverse Z. Alternate attachments to avoid simultaneous reads and writes to one texture.
- [ ] Begin with separated panes. Compare successive peels with the CPU reference, including uncovered samples and intersections within a pixel. Define a stable primitive tie rule or flag equal-depth cases outside the reference. Depth alone cannot separate coincident layers.
- [ ] Run an extra detection pass at the peel limit to identify remaining contributors. Record redraw cost and memory at increasing depth complexity. Use D as a reference only where the captured stack is complete.

### 2.3 — Per-sample lists

- [ ] **A.** Start with one opt-in material. Capture a node per covered sample using `@builtin(sample_index)` and separate list heads for each view, pixel and sample. Preserve culling, discard, depth and premultiplied colour. Suppress the mesh’s normal colour contribution. Read the matching opaque depth explicitly before accepting a node.
- [ ] Preserve stable tie identity independently of atomic insertion order. Detect pool overflow, invalid links and sort truncation. Compare all four lists with D and the CPU result on Vulkan and DX12. Keep A as an exact fallback candidate within verified capacity.

**Checkpoint B** — Select a verified 4× mesh producer for E. Record the supported material set, accuracy, cost and overflow checks. Continue directly to Stage 3.

### 2.4 — Coverage masks

**Deferred together with 2.5.** Keep the following ideas for future research. Neither is required for Checkpoint B or the shared output.

- [ ] **B.** Try one node per mesh fragment with a four-bit coverage mask and one head per pixel. During composition, visit the node only for lanes whose bit is set. Retain separate records for distinct triangles and layers. Measure nodes and atomics per covered sample, including fully covered interiors, thin diagonals and foliage.
- [ ] Inspect [WGSL sample mask behaviour](https://www.w3.org/TR/WGSL/#sample-mask-builtin-value) on both backends. Detect single-bit invocations versus full masks and verify every covered lane appears exactly once. Never assume one invocation per pixel. Test sample-dependent colours and depth independently.
- [ ] Start with explicit fields for colour, depth, alpha, mask, next link and tie identity. Measure actual GPU stride, head storage and any side tables before packing. Compare against A at equal workloads and equal byte budgets. A centre-depth record is a control for measuring errors on sloping surfaces.

### 2.5 — Reconstructed depth

- [ ] **B2.** Store screen-space depth gradients with centre depth. For each covered lane evaluate `z_sample = z_centre + dz_dx × dx + dz_dy × dy` using that lane’s offset from the pixel centre. Establish the sample positions and coordinate conventions on each backend before relying on reconstruction.
- [ ] Test float32 gradients before a packed pair of float16 values. Check nearly coplanar surfaces, steep slopes, clipped triangles, custom fragment depth and depth bias. Compare winner order with A and D even when resolved colours agree. Test opaque rejection at the reconstructed depth.
- [ ] Route unsupported depth or shading cases through A or another verified path. A depth plane cannot reconstruct different colours at each sample. Retain B or B2 only where the measured storage or bandwidth gain justifies the added work.

## Stage 3 — Merge by sample

**Cloud input.** Carry [Plan 35’s 8-byte depth and owner records](archive/plan_00035_surface_storage.md#cloud-input-for-plan-37) into this trial. Read them in place through each draw’s tile directory. Keep the 16-byte control and the mesh producer independent. Agree on cross-source ties in Stage 1. Check the binding count for the selected capture path before dispatch.

**E · Primary target.** Use one sparse directory of active screen tiles for both producers. Keep the mesh representation replaceable. Compare mesh-only, cloud-only, disjoint and overlapping coverage before optimising.

- [ ] Form the union of cloud and mesh tiles, including mesh coverage outside the cloud scissor. Store candidate ranges for each source. Reuse the [guarded blend](archive/plan_00035_surface_storage.md#dispatch-b2--guard-the-blend-with-the-tile-directory) only where it can reject untouched samples safely. Plan 35’s B2 names a dispatch strategy, independent of the B2 depth experiment here.
- [ ] Start with one shared compute resolve and separate input buffers. Bring only the current tile’s candidates into workgroup memory where useful. Count candidates per lane, bound sorting scratch and divert overfull tiles to a complete fallback. Keep mesh collection, gather and resolve ordered without CPU readback in the normal path.
- [ ] Keep [independent cloud winners](archive/plan_00035_surface_storage.md#stage-7--compact-winner-records) in their own storage. First combine the two sources with an exact reference sort. Share the ordering contract without copying every cloud winner into another full-screen list.
- [ ] Compare a bounded per-sample array with an exact overflow path, linked fragment lists and tile-local counts with a prefix sum and scatter. Measure contention, clearing, extra raster passes, sorting and storage. Treat weighted blending as an approximate control only.
- [ ] Bin into the existing compositor tiles. Include mesh-only tiles and skip empty tiles. Reject hidden samples against opaque scene depth, sort far to near using stable ties and blend once over the opaque background. Preserve alpha for transparent exports.
- [ ] Shuffle draw order, swap cloud backends and reverse the camera. Require the same per-sample result at every crossing. Validate resolved images separately from the fragment stream.

**Checkpoint C** — Prefer the simplest method meeting the reference and resource limits. Keep a cloud-only path with no mesh storage when unused.

## Stage 4 — Bound cost and verify integration

- [ ] Apply [Plan 35’s shared output](archive/plan_00035_surface_storage.md#shared-output) to mixed GPU inputs. Verify the prior consumer has finished. Repeat the 4K pair with a full mesh layer, a quarter of tiles and fragmented coverage. Check the 3,072 MiB shared cap against measured strides and lifetimes. Preserve the previous image on failure or report the failed frame explicitly.

- [ ] Coordinate mesh capacity with [Plan 35’s view budgets](archive/plan_00035_surface_storage.md#stage-6--resolution-aware-winner-budgets). Compare the 16-byte control with [compact winners](archive/plan_00035_surface_storage.md#7a--layout-and-decode) at equal cloud coverage. Count list heads, fragments, sort scratch, attachments, overlap during resize and concurrent views by lifetime. Keep verification staging separate from playback peaks. Exercise hard overflow with artificially small pools. Retry the complete scene, choose a documented fallback or report failure before presenting incomplete output.
- [ ] Repeat 5C on Vulkan and DX12 with 4× MSAA. Check moving intersections, opaque blockers, outlines, zero-alpha winners, material hot reload, multiple cameras, captures and a 32-cloud stack. Require correctly ordered colours for all 12 transparent probes. Check per-sample edges independently.
- [ ] Follow the [benchmark skill](../skills/benchmark-lab-bench/SKILL.md). Compare capture hashes first. Measure release GPU passes, serial latency and peak storage separately. Start small and qualify 1080p before 4K. Include the disabled path.

**Checkpoint D** — Report supported materials, unsupported combinations, fallback quality and costs to Plans 25 and 27. Decide on an opt-in capability before changing any production defaults.

## Stage 5 — Reusable Bevy plugin and upstream review

- [ ] Prove a private `MsaaOitPlugin` with a mesh-only Bevy example and the point-cloud trial as separate consumers. Keep RWR assets, animation, skeletons and viewer policy outside the plugin. Coordinate extraction with [Plan 27](plan_00027_point_cloud_render_strategies.md#stage-5--decide-whether-to-extract-a-crate).
- [ ] Explore per-camera configuration for capture method, sample count, average fragment capacity, exact sort limits, overflow policy and diagnostics. Test coexistence with cameras using native OIT or no transparency. Allocate no mesh scratch for disabled views.
- [ ] Compare explicit material opt-in, a dedicated mesh phase and shader specialisation. Verify textured, lit, skinned and double-sided materials before proposing broader compatibility. Document what existing materials would need to change.
- [ ] Assess a standalone plugin against extending Bevy’s existing OIT. Review current upstream work, demonstrate a minimal non-RWR scene, document device requirements and publishable performance evidence, and identify any engine hooks needed. Discuss external proposals with the user first.

**Checkpoint E** — Decide whether to keep the experiment internal, extract a reusable plugin or prepare an upstream proposal. No external submission is implied.

## Review log

| Checkpoint | Evidence | Decision |
| --- | --- | --- |
| A · Contract | | |
| B · Capture | | |
| C · Ordering | | |
| D · Integration | | |
| E · Reuse and upstream | | |
