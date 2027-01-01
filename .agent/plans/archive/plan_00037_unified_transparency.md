# animatrwr — Unified transparency for point clouds and meshes

> **Historical commands.** Use revision `62f9a5c` for `insertion_sort` and `network_sort`. See [Plan 42’s filter inventory](../ref/plan_00042_renderer_inventory.md#exceptions-to-the-family-defaults). Use `8a0f4b2` for the sparse mesh batching, overdraw and sorting comparisons. See the [4B inventory](../ref/plan_00042_renderer_inventory.md#stage-4b-retirements). Use `2123fd6` for the single-sample and broadcast controls and duplicate geometry tests retired in [4C.1](../ref/plan_00042_renderer_inventory.md#stage-4c1-review).

**Status** — Archived 22 December 2026 · Stage 5J.4 approved · Bevy 0.20.1

Can a transparent pane pass through two fading characters while preserving the right colour at every covered sample? Build a shared ordering and composition step that accepts mesh fragments from hardware and cloud winners from either hardware or compute.

**Primary target · Option E** — [Sparse tiled composition at 4× MSAA](#stage-3--merge-by-sample). Keep hardware triangle rasterisation. Give the compositor independent cloud winners and shaded mesh fragments. Use the same depth ordering and resolve with either cloud rasteriser. Use D and A to establish references. Take the verified per-sample path into E. Keep per-sample lists as the reference while investigating [storage for deep mesh stacks](#deep-mesh-stacks).

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Reference and contract](#stage-1--reference-and-contract) | Complete · A approved |
| 2.1 | [Native Bevy OIT](#21--native-bevy-oit) | Verified · C approximate |
| 2.2 | [D · Hardware depth peeling](#22--hardware-depth-peeling) | Verified · distinct depths |
| 2.3 | [A · Per-sample lists](#23--per-sample-lists) | Verified · B approved |
| 2.4 | [B · Coverage masks](#24--coverage-masks) | Deferred to [4D](#4d--coverage-masks-and-depth-reconstruction) |
| 2.5 | [B2 · Reconstructed depth](#25--reconstructed-depth) | Conditional in [4D](#4d--coverage-masks-and-depth-reconstruction) |
| 3 | [E · Sparse tiled compositor](#stage-3--merge-by-sample) · [Eight-entry sort](#eight-entry-insertion-sort) · [Four-key network](#four-key-sorting-network) · [Eight-key network](#eight-key-sorting-network) · [Scatter](#tile-local-count-scan-and-scatter) · [Export](#scene-colour-and-transparent-export) · [Ordering](#submission-order-and-cloud-rasters) | Complete · C approved |
| 4A | [Serial mixed output](#4a--serial-mixed-output) | Verified |
| 4B | [Mixed view capacity](#4b--mixed-view-capacity) | Verified |
| 4C | [Compact mesh records](#4c--compact-mesh-records) | Verified |
| 4C.1 | [Interleaved RGBA16F](#4c1--interleaved-rgba16f) | Verified · Interleaved selected for 4D |
| 4D | [Coverage masks and depth reconstruction](#4d--coverage-masks-and-depth-reconstruction) | Approved · Restricted use |
| 4E | [Tile batching and exact overflow recovery](#4e--tile-batching-and-exact-overflow-recovery) | Approved · 16 × 16 with shared spill |
| 4F | [Bevy mesh integration](#4f--bevy-mesh-integration) | Verified · 12/12 transparent and 12/12 opaque |
| 4G | [Performance and regression checks](#4g--performance-and-regression-checks) | Verified · D approved |
| 4H | [CPU binning and persistent uploads](#4h--cpu-binning-and-persistent-uploads) | Approved · A is the reference |
| 5A | [Establish the sibling crate](#5a--establish-the-sibling-crate) | Complete · Approved |
| 5B | [Prove mesh-only rendering](#5b--prove-mesh-only-rendering) | Verified · Vulkan and DX12 |
| 5C | [Specialise for compact cloud winners](#5c--specialise-for-compact-cloud-winners) | Verified · Vulkan and DX12 |
| 5D | [Verify parity and failure handling](#5d--verify-parity-and-failure-handling) | Approved |
| 5E | [Derive the fragment provider interface](#5e--derive-the-fragment-provider-interface) | Approved |
| 5F | [Benchmark and review reuse](#5f--benchmark-and-review-reuse) | Approved · Checkpoint E |
| 5G | [Per-view output reuse](#5g--per-view-output-reuse) | Approved |
| 5H | [Status readback cost](#5h--status-readback-cost) | Approved |
| 5I | [Independent tiles](#5i--independent-tiles) | Approved |
| 5J.1 | [Horizontal runs](#5j1--horizontal-runs) | Verified |
| 5J.2 | [Instance consecutive triangles](#5j2--instance-consecutive-triangles) | Verified |
| 5J.3 | [Scale the reusable pool](#5j3--scale-the-reusable-pool) | Verified |
| 5J.4 | [Compare the combined approach](#5j4--compare-the-combined-approach) | Approved |

## Where this fits

[Plan 35 · 5C](../archive/plan_00035_surface_storage.md#5c-results) found correct opaque blocking at all 12 probes. Ordinary alpha blending ordered the mesh correctly at only four. Once Bevy has blended glass into the scene colour, the compositor cannot insert a character behind that glass. Drawing the whole overlay earlier merely reverses the error.

Order-independent transparency (OIT) allows contributors to arrive in any draw order. Exact source-over blending still needs their depth order at each sample. Keep the GPU’s triangle rasteriser for meshes. [Plan 25](plan_00025_compute_rasterisation.md#94--investigate-overlapping-transparency) can replace the cloud rasteriser independently. The reusable part is the merge, including opaque depth tests, indexing, sorting, overflow handling and resolve.

[Plan 27](../plan_00027_point_cloud_render_strategies.md#stage-4--qualify-generalised-rendering-strategies) can proceed with typed layouts, opaque compute and independent cloud transparency. Gate the claim of **correct intersections with participating transparent meshes** on this plan. Keep mixed transparency optional for hosts and avoid an OIT dependency in point formats.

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

- [x] Reuse the [tilted mesh fixture](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration.rs). Keep the present post-main-pass result as a negative control. Compare against a CPU reference for front, middle and rear positions with the camera on both sides. Extend to a subpixel edge, two crossing panes and a full character pair.
- [x] Record view, pixel, sample coverage, reverse-Z depth, stable tie order and premultiplied linear RGBA. Use a 4× MSAA linear camera. One cloud contributes only its nearest point or outline at each sample. A transparent front winner hides that cloud’s interior. Each visible mesh fragment can contribute independently.
- [x] Scope the first trial to unlit, conventional alpha blending. Decide explicitly how to report unsupported materials, refraction, additive effects, meshes outside the participating set and equal-depth ties. Keep UI and unrelated cameras outside the trial.

### Approved contract at Checkpoint A

- **Participation.** Opt in one offscreen linear RGBA16F camera at 4× MSAA. Begin with flat, unlit `StandardMaterial` panes using conventional `AlphaMode::Blend`. Honour culling, including the double-sided wall. Opaque geometry supplies per-sample scene colour and depth. Leave UI, unrelated cameras and their resources alone.
- **Coverage and order.** At each pixel and sample, take one independent point or outline winner per cloud before applying opacity. A zero-alpha winner still hides its own interior. Include each covered mesh fragment once, even when two primitives belong to one draw. Reject depths smaller than opaque reverse Z. Sort the rest by increasing depth, compositing far to near. At exact ties, composite clouds in original draw order, then meshes in stable draw and primitive order. Later entries sit on top. Keep the ordinals invariant under shuffled submission and storage. Flag any method unable to resolve ties.
- **Colour.** Premultiply linear RGB exactly once. Apply `front + (1 − front.a) × back` to all four channels per sample, average four samples in linear space and encode for display last. Keep transparent background alpha for exports.
- **Fallback.** Report excluded transparent meshes by view, draw and reason. They keep Bevy’s normal path and have no mixed ordering guarantee. Reject unsupported participants such as refraction, additive, lit or textured materials before redirecting draws. In strict trials fail the case. In a host fall back for that whole view to the existing renderer and report degraded ordering. Never draw a participant twice or accept a partial list after overflow.

### Stage 1 results · `230ea61` plus the test changes

The [CPU reference](../../../crates/bevy_voxel_anim/src/render/surface/tests/transparency.rs) uses the [wall and character fixtures](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/reference.rs) to read independent dense cloud winners before GPU sorting. Each log line lists the eye position, pixel, lane, covered sources in compositing order, reverse-Z depths and premultiplied linear RGBA. Mesh depth comes from intersecting camera rays with the known plane. The four nominal sample offsets in pixels are `(3,1)/8`, `(7,3)/8`, `(1,5)/8` and `(5,7)/8`. Confirm actual hardware coverage and lane positions during Stage 2.

**Tilted wall.** At 256 × 256 with eye Z = +12, the red arm is nearer. Both arms and the black pane have 50% opacity over opaque green. The opposite view swaps red and blue. These are resolved linear colours before display encoding.

| Pane at y = 128 | Correct RGBA from +12 | Correct RGBA from −12 | Current post-pass |
| --- | --- | --- | --- |
| In front · x = 102 | (0.25, 0.125, 0.125, 1) | (0.125, 0.125, 0.25, 1) | Rear colour |
| Between · x = 128 | (0.5, 0.125, 0.125, 1) | (0.125, 0.125, 0.5, 1) | Rear colour |
| Behind · x = 154 | (0.5, 0.125, 0.25, 1) | (0.25, 0.125, 0.5, 1) | Correct |

Vulkan and DX12 matched all eight Plan 35 overlay hashes and all 24 resolved probe records from `matched-92833a8-a`. The opaque control passed **12/12**. The blended control passed **4/12**, all behind both arms. Preserve these failures on the old path so a future mixed pass has a meaningful comparison.

**Crossing and coverage.** Two analytical panes exchange depth at half a pixel. Blue covers only the upper two samples. Red covers all four. The two shared lanes have opposite winners. The resolved colour is `(0.4375, 0.375, 0.1875, 1)`. A separate test reverses arrivals, preserves two mesh primitives at equal depth, rejects a fragment behind opaque depth and checks a zero-alpha winner over a transparent background.

**Full characters.** Two vanilla `soldier_cowboy_pink` instances use `running` at time zero, Z = ±24 and 50% opacity. The camera looks down −Z from (0, 28, 120). Insert a virtual half-black pane at Z = 0 on the CPU. For every pixel fully shared by both clouds, check the sorted result against independently weighted RGB contributions over opaque green. Both backends found 2,683 pixels. Of 10,732 samples per backend the pane was between the surfaces at 10,727 and in front at five. Origin order alone would have misclassified those five.

All four logged centre lanes at (128, 128) agreed across backends. Lane zero gave `(0.279412, 0.125, 0.340686, 1)`. The cloud-only overlay BLAKE3 hashes differ. Keep separate references and locate the first differing sample before claiming cross-backend image parity. The CPU crossing and character panes are analytical. Hardware capture of individual mesh fragments is Stage 2.

| Backend | Character overlay BLAKE3 |
| --- | --- |
| Vulkan | `b90e99f1e6e241dedffb2d0cf4c905f22357b0e191b20c5a7a856229fb90b42c` |
| DX12 | `a0b7e6f6304f9abb4ab2ed08f9bfb7cb74af3d9eb99f30507e7d8ab89fad8d98` |

**Verification.** `cargo fmt --all --check`, `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings` and `cargo test --locked -p bevy_voxel_anim --release --lib` passed (145 passed, 78 ignored). Run the ignored `sparse_trial::integration` tests individually through `tools/gpu-benchmark/supervise.py` with `RWR_DIR` and `RWR_CAMERA_HDR=1`. Use `intersecting_mesh` for `wall-opaque` and `wall-blend`, and `character_pair` for `character-pair`. Serial RTX 5070 Ti checks used 3,072 MiB peak, 1,024 MiB resize and 2,048 MiB reserve. No timings claimed.

Local evidence under `target/gpu-benchmark/contract-230ea61-{a,b,c}/`. Series A passed all wall checks and recovered. A and B stopped on Vulkan character assertions and recovered. Corrected the expected alpha over green and replaced the assumption that the pane always lies between the surfaces. Series C passed both character cases and the wall assertions. Five runs recovered with 181–238 MiB peak growth. The final DX12 blended wall repeat exited successfully but failed the recovery guard, peaking 886 MiB above idle and staying 700–721 MiB above idle for the recovery readings. Whole-board telemetry cannot attribute the increase. Stopped the series. Use A for that control and check stable idle before further GPU work.

**Checkpoint A** — Agree on reference colours, coverage, material scope and the fallback contract before implementing capture.

## Stage 2 — Capture mesh fragments

The pinned [Bevy OIT plugin](https://docs.rs/bevy/latest/bevy/core_pipeline/oit/struct.OrderIndependentTransparencyPlugin.html) provides a useful comparison. Its [0.20.1 implementation](https://github.com/bevyengine/bevy/blob/a0577b5c6a7b208719dd761c5c6a7a539e472a97/crates/bevy_core_pipeline/src/oit/mod.rs) rejects MSAA above one sample. [The material shader](https://github.com/bevyengine/bevy/blob/a0577b5c6a7b208719dd761c5c6a7a539e472a97/crates/bevy_pbr/src/render/pbr.wesl) submits compatible colours to [oit_draw](https://github.com/bevyengine/bevy/blob/a0577b5c6a7b208719dd761c5c6a7a539e472a97/crates/bevy_core_pipeline/src/oit/draw.wesl) instead of blending them directly. The node stores packed colour, 24-bit depth, 8-bit alpha and a link. Exceeding node capacity can drop fragments.

Use the same mesh, transforms, viewport, colour space and probes throughout. At 4×, check each covered sample before resolve. Compare fragment counts, depth, colour, coverage, duplicate contributions and overflow independently. Keep all prototypes offscreen until review.

### 2.1 — Native Bevy OIT

- [x] Use a separate single-sample camera with compatible materials. Trace list allocation, clearing, material participation and the resolve schedule. Record precision, sort limits and behaviour when the node buffer fills. Preserve 4× in the viewer.
- [x] **Optional C.** If the collection buffers can be consumed before resolve, try broadcasting single-sample mesh fragments across four cloud samples. Record errors at silhouettes and intersections. Keep C as an approximate comparison only.

### 2.1 results · `a2b338e` plus trial

[Native comparison](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/native.rs) on the separate 256 × 256 single-sample HDR camera passed on Vulkan and DX12. The two mirrored unlit 80° panes exchanged order across the screen from both sides. At x = 102 and 154 the resolved sRGB bytes were `(188,137,137,255)` and `(137,137,188,255)`. Deliberately shrinking the shared pool to 8,192 nodes left only 6,910 pixels changed on Vulkan and 8,192 on DX12. Allocation order affects what survives. Treat incomplete results as failures.

In the pinned Bevy source, `prepare_oit_buffers` sizes a shared head array and node pool from the maximum target dimensions and average fragments. At defaults the control has 65,536 four-byte heads, 262,144 twelve-byte nodes and a counter. `pbr.wesl` premultiplies Blend, calls `oit_draw` and discards the ordinary output. The shader increments the counter before checking capacity. Overflow drops the fragment. Nodes store RGB9E5, 24-bit depth, 8-bit alpha and a link. `oit_resolve` runs after the transparent pass in `MainPass`, resets heads and counter and sorts up to eight fragments by default. Further fragments trigger early blending with limited ordering. Packed depth and alpha cannot reproduce the agreed exact tie keys.

**C · Broadcast.** The [pre-resolve probe](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/native/broadcast.rs) reads Bevy’s centre node between `main_transparent_pass_3d` and `oit_resolve`. Reusing that node for all four synthetic cloud samples produced two incorrect lanes in each case on both backends. At a depth crossing the linear RGB was `(0.250, 0.249, 0.500)` against `(0.375, 0.250, 0.375)`. At a silhouette the red contribution doubled from 0.250 to 0.500. Keep this as an approximate control only.

### 2.2 — Hardware depth peeling

- [x] **D.** Render the closest surviving transparent mesh fragment at each MSAA sample into private multisampled colour and depth attachments. Preserve opaque scene depth. For later peels sample the previous depth and select the nearest fragment behind it using reverse Z. Alternate attachments to avoid simultaneous reads and writes to one texture.
- [x] Begin with separated panes. Compare successive peels with the CPU reference, including uncovered samples and intersections within a pixel. Define a stable primitive tie rule or flag equal-depth cases outside the reference. Depth alone cannot separate coincident layers.
- [x] Run an extra detection pass at the peel limit to identify remaining contributors. Record redraw cost and memory at increasing depth complexity. Use D as a reference only where the captured stack is complete.

### 2.3 — Per-sample lists

- [x] **A.** Start with one opt-in material. Capture a node per covered sample using `@builtin(sample_index)` and separate list heads for each view, pixel and sample. Preserve culling, discard, depth and premultiplied colour. Suppress the mesh’s normal colour contribution. Read the matching opaque depth explicitly before accepting a node.
- [x] Preserve stable tie identity independently of atomic insertion order. Detect pool overflow, invalid links and sort truncation. Compare all four lists with D and the CPU result on Vulkan and DX12. Keep A as an exact fallback candidate within verified capacity.

### 2.2 and 2.3 results · `a2b338e` plus trials

The [fixtures](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture.rs) submit only the selected flat, double-sided unlit panes to [private GPU passes](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/gpu.rs). No ordinary colour draw follows. The [capture shader](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/capture.wgsl) discards zero alpha, samples the matching read-only opaque depth and uses sample-interpolated reverse Z. Each draw has two triangles with stable identities independent of submission order. This tests the approved material subset through a dedicated fixture, leaving general Bevy material extraction and dispatch for later.

**D · Depth peeling.** Two private Depth32Float targets alternate. Reuse one RGBA16Float colour and R32Uint identity attachment after inspecting each layer. A strict depth comparison cannot separate coincident fragments. Exclude those cases from D. Check an additional peel for leftovers. The deliberate ninth layer rejected the eight-peel result.

**A · Sample lists.** Each view owns four one-based heads per pixel. A node contains premultiplied float32 RGBA, depth, draw and triangle key, next link and padding. Reverse submission preserved the captured stacks after sorting. An undersized one-node pool detected all 18,432 attempts. The CPU reader rejected a ninth contributor at its eight-entry sort limit and unit tests rejected invalid, repeated, cyclic and unreachable links. Reject the whole trial on incomplete capture. The runtime fallback and GPU sorting remain future work.

**Verification.** The 256 × 256 viewport used a 64 × 8 scissor around the original probes, giving 2,048 samples per trial. Both backends checked all samples against the same CPU reference before resolve. Require exact coverage, identities and fixture colours, depth error below 0.000001 and linear RGBA error at most 0.000001. The 33 count and draw records matched across backends. These comparisons establish agreement on the fixtures, without claiming bitwise equality of arbitrary float depths.

| Case | Captured fragments per run | Finding |
| --- | ---: | --- |
| Tilted black pane from either side | 2,048 | Projected plane restricted to the scissor |
| One-pixel crossing and partial edge | 6 | Two shared lanes with opposite order, two red-only lanes |
| Same geometry with opaque depth 0.5 | 3 | Hidden lanes rejected per sample |
| Crossing panes and a zero-alpha pane | 4,096 | Clear pane contributed nothing |
| Coincident panes · A only | 4,096 | Both contributors retained in either submission order |

**Redraw and storage cost.** D needs 5 MiB of private 4× attachments at this size. Both trials share the 1 MiB opaque depth input. The list trial reuses a depth attachment with writes disabled. The table counts D’s extra detection pass and A’s 32-byte nodes at full scissor coverage. Add 8,196 bytes for A’s heads and counter. D’s 64 KiB inspection buffers per pass are test readback overhead. Draw counts and logical sizes describe workload. GPU latency remains unmeasured.

| Layers | D draws | A draws | A nodes | D inspection |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 2 | 1 | 64 KiB | 128 KiB |
| 2 | 6 | 2 | 128 KiB | 192 KiB |
| 4 | 20 | 4 | 256 KiB | 320 KiB |
| 8 | 72 | 8 | 512 KiB | 576 KiB |

**Reproduction.** On the RTX 5070 Ti, check idle memory before each series. Run `cargo test --locked -p bevy_voxel_anim --release --lib` (147 passed, 81 ignored), `cargo fmt --all --check` and `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings`. All passed. For each backend use the [supervisor](../../../tools/gpu-benchmark/supervise.py) with `RWR_CAMERA_HDR=1`, `--peak-mib 3072 --resize-mib 1024 --reserve-mib 2048` and a fresh output directory. Pass the release library test executable, the exact test under `render::surface::tests::overlap::visible::review::sparse_trial::integration::` and `--exact --ignored --test-threads=1 --nocapture`.

| Case | Test suffix | Evidence under `target/gpu-benchmark/` | Peak growth Vulkan / DX12 |
| --- | --- | --- | --- |
| `native` | `native::native_oit` | `oit-a2b338e-a` | 220 / 182 MiB |
| `capture` | `capture::mesh_fragments` | `capture-a2b338e-a` | 214 / 184 MiB |
| `broadcast` | `native::broadcast::broadcast` | `broadcast-a2b338e-a` | 232 / 230 MiB |

All six runs passed and recovered. Peak growth is sampled whole-board usage above each idle baseline. Verification and staging were included. These are offscreen experiments on one GPU. Production behaviour and the separate Stage 1 full-character overlay hash difference remain unchanged.

**Checkpoint B** — Approved A for E because it retained exact ties and independent sample coverage with one mesh submission per pane. Keep D as the independent control for distinct depths and C as a negative control. Start Stage 3 with separate mesh and cloud inputs and a shared GPU resolve. Keep coverage masks and depth reconstruction deferred.

### 2.4 — Coverage masks

Revisit masks in [4D](#4d--coverage-masks-and-depth-reconstruction) following the overdraw trial. Test reconstructed depth separately so the cost and accuracy of each change are visible.

- [x] **B.** Try one node per mesh fragment with a four-bit coverage mask and one head per pixel. During composition, visit the node only for lanes whose bit is set. Retain separate records for distinct triangles and layers. Measure nodes and atomics per covered sample, including fully covered interiors, thin diagonals and foliage.
- [x] Inspect [WGSL sample mask behaviour](https://www.w3.org/TR/WGSL/#sample-mask-builtin-value) on both backends. Detect single-bit invocations versus full masks and verify every covered lane appears exactly once. Never assume one invocation per pixel. Test sample-dependent colours and depth independently.
- [x] Start with explicit fields for colour, depth, alpha, mask, next link and tie identity. Measure actual GPU stride, head storage and any side tables before packing. Compare against A at equal workloads and equal byte budgets. A centre-depth record is a control for measuring errors on sloping surfaces.

### 2.5 — Reconstructed depth

- [x] **B2.** Probe screen-space depth gradients and centre depth in the shader before committing to a storage layout. For each covered lane evaluate `z_sample = z_centre + dz_dx × dx + dz_dy × dy` using that lane’s offset from the pixel centre. Establish the sample positions and coordinate conventions on each backend before relying on reconstruction.
- [x] Test float32 gradients before a packed pair of float16 values. Check nearly coplanar surfaces, steep slopes, clipped triangles, exact ties and opaque rejection against A. Reject on any sample ordering failure.
- [ ] Only if revisiting reconstruction, add a D comparison at distinct depths and test actual gradient storage across passes. Custom fragment depth and depth bias remain outside the supported cases.
- [x] Keep A as the reference for unsupported depth or shading. Test sharing explicitly in the fixture and leave automatic material selection to 4F. A depth plane cannot reconstruct different colours at each sample. Retain B or B2 only where the measured storage or bandwidth gain justifies the added work.

## Stage 3 — Merge by sample

**Cloud input.** Carry [Plan 35’s 8-byte depth and owner records](../archive/plan_00035_surface_storage.md#cloud-input-for-plan-37) into this trial. Read them in place through each draw’s tile directory. Keep the 16-byte control and the mesh producer independent. Agree on cross-source ties in Stage 1. Check the binding count for the selected capture path before dispatch.

**E · Primary target.** Use one sparse directory of active screen tiles for both producers. Keep the mesh representation replaceable. Compare mesh-only, cloud-only, disjoint and overlapping coverage before optimising.

- [x] Form the union of cloud and mesh tiles, including mesh coverage outside the cloud scissor. Keep the cloud candidate ranges and mesh list heads accessible to the resolve.
- [x] Verify a GPU consumer using the [guarded blend](../archive/plan_00035_surface_storage.md#dispatch-b2--guard-the-blend-with-the-tile-directory) only where it can reject untouched samples safely. Plan 35’s B2 names a dispatch strategy, independent of the B2 depth experiment here.
- [x] Start with one shared compute resolve and separate input buffers. Check the reference sort over the Stage 2 probe region before tuning tile dispatch.
- [x] Compare full and sparse dispatch with the same exact sort. Include the cost of marking tiles, building the directory and consuming the overlay.
- [x] Compare direct 8 × 8 workgroups with an empty-mask return against dense and active-list dispatch. Keep the exact sort, verify all samples and time both backends.
- [x] Compare dense and direct dispatch at 256, 512 and 1,024 pixels square with fixed framing. Verify coverage and image parity before timing each size.
- [x] Check Vulkan A/A allocation bias by alternating both algorithms on the same GPU storage.
- [x] Check that adding an overlapping pane leaves the occupied tile set unchanged at five border widths. Verify each sample at 512² and 1,024² on both backends.
- [x] Repeat the shared-buffer comparisons at each coverage level. Check whether coverage alone predicts which dispatch wins.
- [x] [Narrow the DX12 crossover](#narrowing-the-dx12-crossover) at 1,024² with whole-tile increments.
- [x] [Profile mesh capture, mask build, resolve and blend](#gpu-pass-profile--d5d94e8-plus-trial) at matched coverage. Check the effect of extra timestamps.
- [x] **A · Serial scan.** Check one invocation per tile with early exit against fragment marking and dense resolve. Include the scan in the full cost.
- [x] **B · Parallel scan.** Check one workgroup per tile against A, fragment marking and dense resolve. Verify per-sample parity and the overflow path on both backends.
- [x] Verify fixed-footprint mesh stacks with 1, 2, 4 and where admitted 8 layers. Check reversed submission, exact allocation counts and one-node overflow.
- [x] Time fragment marking against the parallel scan at each depth, with dense as a control. Compare uninterrupted and pass timings.
- [x] Bound the sort to eight private keys per sample. Restart exact selection on a ninth contribution. Keep mesh collection, gather and resolve ordered without CPU readback in the normal path.
- [x] **Checkpoint C decision** — [Defer shared workgroup staging](#submission-order-and-cloud-rasters) until profiling demonstrates reuse. The current resolver keeps keys private and falls back per sample.
- [x] Keep [independent cloud winners](../archive/plan_00035_surface_storage.md#stage-7--compact-winner-records) in their own storage. First combine the two sources with an exact reference sort. Share the ordering contract without copying every cloud winner into another full-screen list.
- [x] Check [eight-entry insertion sort](#eight-entry-insertion-sort) against selection over the same linked lists. Exercise stable ties, exact fallback and failed capture independently.
- [x] Time both sorts with matched storage and occupancy on Vulkan and DX12. Compare short lists with cases where eight panes overlap cloud winners.
- [x] Verify the [four-key network](#four-key-sorting-network) with all 24 draw permutations, four panes with and without clouds, depth ties and exact fallback from five contributions.
- [x] Compare selection and eight-key insertion directly against the network in matched GPU intervals.
- [x] Check the eight-key network’s comparator order for all permutations with one to eight distinct keys.
- [x] Verify both supervised 256² pilots, including depth ties and fallback at nine.
- [x] Compare the [eight-key network](#eight-key-sorting-network) with insertion at equal capacity. Retain four keys and exact selection as controls.
- [x] Verify [tile-local count, scan and scatter](#tile-local-count-scan-and-scatter) against linked lists, including overflow, mixed coverage and stable ties.
- [x] Compare linked and contiguous storage with the same eight-key network. Include clearing, allocation, raster replay, sorting and blending. Distinguish atomic counts from measured contention.
- [x] Bin into the existing compositor tiles. Include mesh-only tiles and skip empty tiles. Reject hidden samples against opaque scene depth, sort far to near using stable ties and blend once over the flat test background.
- [x] Verify [varying opaque scene colour and hardware resolve](#scene-colour-and-transparent-export) per sample and per pixel.
- [x] Check alpha and linear colour through the Photographrwr PNG encoder.
- [x] [Shuffle draw order, swap cloud backends and reverse the camera](#submission-order-and-cloud-rasters). Require the same per-sample result at every crossing. Validate resolved images separately from the fragment stream.

### First shared GPU resolve · `88ed51c` plus the trial

The [offscreen comparison](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve.rs) records mesh list capture, 8 × 8 sparse cloud gathering and [one shared compute resolve](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve.wgsl) in order in a single command buffer. The opaque depth fixture is prepared beforehand. Read back the packed RGBA16F result only after submission. The independent CPU reference uses the separate frozen 16-byte shaded control.

The shader scans both inputs for the next far-to-near key, breaking exact ties by cloud draw then mesh draw and primitive. It reads compact depth and owner records through their existing tile directory, shades a cloud winner only when selected and keeps constant sorting scratch. This deliberately repeats work for deep stacks. Keep it as the exact comparison for future tile-local sorts. An exhausted producer marks the result invalid with negative alpha. The undersized mesh test rejected every lane.

| Case · two camera directions | Samples checked per backend | Result |
| --- | ---: | --- |
| Tilted pane over green | 4,096 | Correct in front of, between and behind both clouds |
| Crossing panes over transparent black | 4,096 | Correct premultiplied RGBA and identical bytes after reversing mesh submission |
| Tilted pane with opaque depth 0.009 | 4,096 | 888 overlapping lanes per view, with hidden contributions rejected |

All **12,288 samples per backend** matched the CPU reference with zero observed channel error. All six packed output hashes matched across Vulkan and DX12. Both cloud-only overlay hashes on each backend matched the corresponding Stage 1 `contract-230ea61-a` blended-wall controls. Both supervised runs recovered. Peak board growth was 221 MiB on Vulkan and 185 MiB on DX12. Use the Stage 2 commands with case `mixed`, suffix `capture::resolve::mixed_samples` and evidence under `target/gpu-benchmark/merge-88ed51c-a`. Formatting, strict plugin Clippy and release library tests passed (148 passed, 82 ignored). No timing claim.

**Reference scope.** This reference dispatch covers the Stage 2 scissor of 64 × 8 pixels at 4× MSAA. It requires two cloud draws sharing one point page, eight storage bindings and a flat background. Reject extra point pages for now. The full-view comparison below keeps this reference sort.

### Unified 8 × 8 tile coverage · `f2b2f53` plus trial

The [full-view trial](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles.rs) uses the original 256 × 256 viewport at 4× MSAA. [Mesh capture](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/capture.wgsl) marks a tile after alpha and opaque depth rejection, independently of cloud bounds. The [GPU directory builder](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/tiles.wgsl) uses the existing `Scan::Tile8` candidate ranges to check which cloud draws reserved a slot. It appends each nonempty tile once. A cloud can still be hidden by opaque depth when the sample is resolved.

- Keep one mask per tile, an active count and space for one ID per tile after the mesh list heads. That adds 8,196 bytes for 1,024 tiles while keeping the resolve at eight storage bindings. The high bit marks mesh coverage. Other bits identify candidate cloud draws. These are tile flags, independent of the deferred per-fragment MSAA coverage masks.
- Dispatch 64 workgroups per MSAA lane directly. They walk the GPU-built list in strides of 64. Empty tiles receive no resolve writes. The original exact ordering still determines the colour, regardless of tile append order. No indirect dispatch or CPU count readback is needed.
- Compare with an all-pixel GPU dispatch on the same inputs and the independent CPU reference. Seed sparse output with half-float NaNs. Require untouched bytes in every skipped tile and substitute the background only during guarded verification. Check masks, duplicate or missing IDs, equal-depth ties and whole-frame rejection when the node pool overflows.

| Scene | Empty | Clouds only | Mesh only | Both |
| --- | ---: | ---: | ---: | ---: |
| Clouds | 644 | 380 | 0 | 0 |
| Corner pane | 1,008 | 0 | 16 | 0 |
| Disjoint | 628 | 380 | 16 | 0 |
| Overlap | 607 | 344 | 37 | 36 |
| Opaque depth | 628 | 380 | 16 | 0 |
| Coincident depth | 644 | 364 | 0 | 16 |
| Empty | 1,024 | 0 | 0 | 0 |

**Results.** Vulkan and DX12 each checked 1,835,008 samples across seven scenes, including 2,048 cross-source ties. Guarded sparse results matched dense RGBA16F bytes and the CPU comparison passed within 0.0005 per channel. All seven full-view hashes matched across backends. The six original mixed hashes and two shaded control hashes per backend matched `merge-88ed51c-a`. The overlap case skipped 59.3% of tiles. This measures coverage only. Mesh heads and output still span the view, and the cost of marking tiles, building the list and dispatching work remains unmeasured.

**Reproduction.** Use the Stage 2 release and supervision commands for case `tiles` with suffix `capture::resolve::tiles::tile_union` and case `mixed` with `capture::resolve::mixed_samples`. See `target/gpu-benchmark/tiles-f2b2f53-a`. All four serial runs passed recovery. Peak growth over idle for tiles and mixed respectively was 222 and 222 MiB on Vulkan, 183 and 184 MiB on DX12. Workspace formatting and strict plugin Clippy passed. The release library suite passed 148 tests with 83 ignored.

**Limits.** The fixture still binds two draws sharing one point page. It simulates a mesh-only scene by setting the retained cloud directory to empty. The mask has space for 31 cloud draws. Larger sets need variable-length ranges or another representation before grid use.

### Guarded GPU blend and dispatch cost · `b08a407` plus trial

The [GPU consumer](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/blend.wgsl) reads a premultiplied foreground resolved over transparent black. It returns a zero sample mask on an empty tile before fetching the overlay. Four instances of a full-screen triangle blend the lanes independently into RGBA16F. The [dense control](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/capture.wgsl) omits the mesh marking atomic, tile directory and fragment guard. Both paths use the same exact sort and full-view mesh heads.

**Verification.** Inspect every lane before hardware averaging. Require skipped storage to retain its NaN sentinel, the blended image to match the dense path byte for byte and each channel to match the CPU oracle within 0.0005. Overflow must leave the scene unchanged. Compare the seven established image hashes and overlay control to `tiles-f2b2f53-a`. Add a full-screen pane covering all 1,024 tiles.

**Timing method.** The [timestamp trial](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/cost.rs) freezes cloud gather and scene depth at 256 × 256 with 4× MSAA. Time head clearing, mesh capture, optional directory build, exact sort and final blend together. Exclude setup, hashing, readback and presentation. Each case runs dense against itself (A/A), then dense against sparse (A/B), with 12 warm-up pairs and 48 recorded pairs alternating order in each series. Check the final active tile count outside the timed interval. These measurements apply to a two-cloud fixture on one point page. They do not predict viewer FPS or a grid crossover.

**Results.** All eight scenes matched between dense and sparse, and across Vulkan and DX12. Both backends matched the historical hashes and the overlay control. This checks 2,097,152 individual samples per backend, including the 2,048 cross-source ties. Overflow left the entire target unchanged. Varying scene colour, hardware averaging and exports remain open.

Median GPU times in µs for the first series, followed by the median paired change (sparse minus dense) for both independent series. A positive change favours dense.

| Scene | Active / 1,024 | Vulkan dense / sparse | Vulkan change A / B | DX12 dense / sparse | DX12 change A / B |
| --- | ---: | ---: | ---: | ---: | ---: |
| Clouds | 380 | 29.0 / 43.6 | +14.4 / +14.4 | 26.4 / 34.3 | +7.9 / +8.0 |
| Corner pane | 16 | 29.0 / 27.8 | −0.8 / −0.6 | 27.8 / 22.0 | −5.9 / +2.0 |
| Disjoint | 396 | 30.3 / 44.0 | +13.8 / +13.6 | 30.9 / 39.8 | +8.7 / +17.8 |
| Overlap | 417 | 32.3 / 46.7 | +14.4 / +14.5 | 33.1 / 46.9 | +13.6 / +20.8 |
| Full pane and clouds | 1,024 | 67.1 / 95.0 | +28.0 / +27.1 | 58.3 / 120.2 | +61.9 / +62.7 |

Dense won all 96 overlap pairs per backend despite 59.3% empty tiles. Median absolute A/A differences for overlap were 0.51 / 0.35 µs on Vulkan and 0.34 / 1.18 µs on DX12. The first Vulkan disjoint dense p95 reached 305 µs and fell to 31.5 µs on repeat. DX12 had a 194 µs sparse disjoint p95 on repeat, and the 16-tile result reversed direction. Keep both runs. Avoid choosing a dispatch threshold from these data.

**Recommendation.** Keep dense as the speed reference and the verified guarded path as the experimental comparison. Isolate the cost of tile marking, directory construction, scheduling and the final guard before changing the sort. Try one direct workgroup per screen tile with a uniform early return on an empty mask, keeping the current exact ordering. This removes the list append and fixed 64-group walk. Compare at larger viewports before deciding how to dispatch. The timings above cannot isolate the cause of the slowdown.

**Reproduction.** RTX 5070 Ti, release library test binary SHA-256 `895D3CC3A53C17870D5E7AC564E4977CC00D0DCE76EB5FA80324C51064908EC0`. Repeat the Stage 2 supervision commands for each backend with case `tiles` and suffix `capture::resolve::tiles::tile_union`. For timing only set `RWR_SURFACE_GPU=1`, case `tile-cost`, suffix `capture::resolve::tiles::cost::tile_cost`. Evidence under `target/gpu-benchmark/blend-b08a407-a` and timing repeat `blend-b08a407-b`. All six runs recovered. Peak growth over idle for verification and both timing runs was 222 / 221 / 223 MiB on Vulkan and 181 / 439 / 438 MiB on DX12. Workspace formatting, strict plugin Clippy and release library tests passed (148 passed, 84 ignored).

### Direct tile dispatch · `938d8a5` plus trial

The [direct shader](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/tiles.wgsl) launches one 8 × 8 workgroup for each screen tile and MSAA lane. All invocations see the same tile mask. An empty tile returns immediately unless an overflow requires the entire view to be rejected. Both tiled paths keep the mesh marking atomic, cloud mask build, exact sort and guarded GPU blend. Direct removes the active count, tile ID append and 64-group traversal. The directory shrinks from 8,196 to 4,096 bytes at 256 × 256. Full-view heads and overlay storage remain unchanged.

The [verification trial](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles.rs) compares identical masks and raw overlays between the two tiled paths, including untouched poison and overflow rejection. Compare the blended lanes with dense and the independent CPU reference. The [timing trial](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/cost.rs) retains 12 warm-up and 48 recorded pairs per block, alternating order. A is dense, B walks the active list and C uses direct workgroups. Run A/A, A/B, A/C and B/C so each comparison uses adjacent timestamps. Head clearing, capture, directory work, exact sort and blending are inside each interval. The common cloud gather, checks and readbacks stay outside.

**Correctness.** All eight scenes and the shaded overlay matched `blend-b08a407-a` on both Vulkan and DX12. The six scissored probes and two overlay controls matched `tiles-f2b2f53-a` on each backend. Each full-view series checked 2,097,152 samples, including 2,048 exact ties. The empty frame, poisoned skipped tiles and overflow rejection passed.

**Timings.** Median paired change in µs for the first run and repeat on the RTX 5070 Ti. Negative means direct was faster. Each column uses its own paired block. Reverse the backend order for the repeat.

| Scene | Active tiles | Vulkan C − A | Vulkan C − B | DX12 C − A | DX12 C − B |
| --- | ---: | ---: | ---: | ---: | ---: |
| Clouds | 380 | +4.14 / +3.97 | −10.26 / −10.34 | +1.60 / +1.23 | −6.67 / −6.69 |
| Corner pane | 16 | +1.23 / −0.08 | +1.17 / +1.34 | −3.87 / −3.76 | +1.95 / +2.21 |
| Disjoint | 396 | +3.38 / +2.83 | −12.18 / −12.27 | +1.76 / +1.97 | −6.78 / −7.04 |
| Overlap | 417 | +4.42 / +4.35 | −11.82 / −10.62 | +7.31 / +6.75 | −6.27 / −6.29 |
| Full pane and clouds | 1,024 | +7.82 / +7.02 | −20.37 / −20.78 | +42.32 / +41.46 | −22.06 / −19.60 |

For overlap, direct beat the list in 96/96 Vulkan and 95/96 DX12 pairs. It beat dense in 0/96 and 3/96 respectively. The A/C median times were 31.81 / 36.35 µs on Vulkan and 33.15 / 40.53 µs on DX12 in the first series. Median absolute A/A changes were 0.26 / 0.18 µs and 0.32 / 0.40 µs across the two runs. Full coverage had noisy tails on repeat, including a DX12 direct p95 of 538 µs in A/C. Use medians for this small trial.

**Recommendation.** Retain dense as the speed reference. Carry direct as the tiled comparison for mixed scenes and keep the active list as a control for exceptionally sparse coverage. The list won against direct in both corner-pane repeats. These results measure scheduling and list construction together. They do not establish which remaining pass explains the gap to dense. Repeat at larger viewports with matched projected coverage and memory admission before selecting a policy. Keep the sort fixed and measure capture, mask construction, resolve and blend separately if the gap persists.

**Reproduction.** Use the preceding supervised commands with the release test executable reported by Cargo (Rust 1.100.1, SHA-256 `3858B39A6FECCB9B7AE08FFA53E3C30D2FDD99648F6329A8BB8AF0DB824830A7`). See `target/gpu-benchmark/direct-938d8a5-a` for `tiles`, `mixed` and `tile-cost`, and `direct-938d8a5-b` for the timing repeat. All eight processes recovered. Peak growth over idle was 263 / 222 / 224 / 223 MiB on Vulkan and 213 / 183 / 437 / 426 MiB on DX12, in that case order.

Workspace formatting and release library tests passed (148 passed, 84 ignored). Strict plugin Clippy on the updated toolchain reported 41 distinct diagnostics outside the modified files. A second run passed with only `chunks_exact_to_as_chunks`, `assert_is_empty`, `map_unwrap_or` and `unfulfilled_lint_expectations` relaxed for that command. Leave workspace policy unchanged.

### Resolution comparison · `03edf81` plus trial

The [fixture](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles.rs) keeps the two arms, camera, projected pane corners, 4× MSAA, 8 × 8 tiles and exact sort fixed. It evaluates the CPU pane reference in the original 256-pixel coordinate system at the new sample positions. Coverage changes slightly as fewer tiles straddle edges. Keep the aspect ratio square to avoid a second change in framing.

**Bounds.** One supervised process per approved size and backend. The two panes in the overlap test are disjoint from each other, so a single node per sample across the viewport covers the worst case. Allocate 8, 32 or 128 MiB per populated mesh pool, check the binding limit before resizing and reject overflow. The direct directory requires 4, 16 or 64 KiB. The 1,024 test can hold three 128 MiB node pools, three 16 MiB head arrays and six 32 MiB overlay and inspection buffers during verification, before scene, scratch and staging allocations. Keep larger sizes out of this fixture pending a fresh memory review.

**Parity.** All eight scenes and the shaded overlay matched `blend-b08a407-a` at 256. At each size the two backends agreed on all nine hashes. Dense, listed and direct outputs matched per lane and the CPU checks passed. Exact cross-source ties increased from 2,048 to 8,192 to 32,768. The timed coverage counts matched verification. The overlap scene occupied 417/1,024 tiles (40.7%), 1,526/4,096 (37.3%) and 6,048/16,384 (36.9%). The corner pane occupied 1.56%, 1.37% and 1.37%.

**Allocation control.** The first [timing trial](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/cost.rs) repeated the original independent storage method, with fresh timing at all three sizes. At 1,024 on Vulkan, the median absolute difference between two identical dense overlap draws was 270 and 268 µs in the two series, larger than the 140 and 139 µs paired differences against direct. The slower dense arm stayed slower in both submission orders. Do not use the independent allocation results to claim a speedup. The follow-up shares the same head, node and output buffers between both arms and across the A/A and A/C blocks. Both arms clear the same mask tail. Only direct marks and reads it. End with the direct arm so its coverage can be checked after the timestamps.

**Shared-buffer results.** Times below are GPU microseconds for the overlap scene from mesh head clear through final blend. They exclude the common cloud gather, CPU work, readback and presentation. Each run used 12 warm-up pairs and 48 recorded pairs in alternating order. Run 2 reversed the backend and resolution sequence. Compare the two run medians and the median paired percentage change from dense to direct. Negative favours direct.

| Backend | Pixels | Dense 1 / 2 | Direct 1 / 2 | Change 1 / 2 | Direct wins |
| --- | --- | ---: | ---: | ---: | ---: |
| Vulkan | 256² | 31.98 / 31.82 | 36.58 / 36.40 | +14.1% / +14.3% | 0/96 |
| Vulkan | 512² | 67.62 / 67.71 | 62.58 / 62.50 | −7.0% / −7.2% | 94/96 |
| Vulkan | 1,024² | 297.39 / 297.09 | 173.78 / 173.90 | −41.0% / −41.3% | 94/96 |
| DX12 | 256² | 33.18 / 32.80 | 40.77 / 39.54 | +22.6% / +20.8% | 1/96 |
| DX12 | 512² | 72.34 / 72.16 | 76.94 / 77.31 | +6.2% / +7.0% | 0/96 |
| DX12 | 1,024² | 660.51 / 659.15 | 245.06 / 244.74 | −63.0% / −63.0% | 96/96 |

At 1,024² the median absolute A/A difference fell to 3.63 / 2.98 µs on Vulkan and measured 2.58 / 2.18 µs on DX12. Direct won in both execution orders by median. Tails varied, especially on dense DX12 (overlap p95 1,047 / 1,033 µs versus direct 251 / 249 µs). Sharing storage controlled the observed bias. The underlying cause remains unknown.

| Other scenes | Vulkan 512² | Vulkan 1,024² | DX12 512² | DX12 1,024² |
| --- | ---: | ---: | ---: | ---: |
| Clouds | −9% / −9% | −29% / −29% | −4% / −16% | −72% / −80% |
| Corner pane | −29% / −29% | −47% / −47% | −20% / −33% | −69% / −69% |
| Disjoint | −10% / −9% | −35% / −33% | −11% / −11% | −70% / −70% |
| Full pane and clouds | +4% / +4% | +0.8% / +0.7% | +40% / +48% | +15% / +15% |

**Recommendation.** Keep direct for larger mixed-scene experiments and dense as the control for small or full views. Retain the shared-buffer control for future timings. Before choosing a dispatch policy, vary occupied area at fixed resolution and compare disjoint and overlapping surfaces at similar tile counts. The DX12 512² results already differ in direction at 35% and 37% coverage. Profile the individual stages if needed. These square two-cloud trials do not establish a full-grid threshold or viewer FPS.

**Reproduction.** Use the previous supervised commands with `--peak-mib 4096 --resize-mib 1024 --reserve-mib 2048`. Use `tiles,N` for verification, `tile-cost,N` for independent timing and `tile-shared,N` for shared timing where N is 256, 512 or 1024. Both timing modes use the same `tile_cost` test and `RWR_SURFACE_GPU=1`. Unsuffixed cases retain the 256² verification and three-path comparison. See `target/gpu-benchmark/scale-03edf81-{a,b}` for verification and independent timings (binary SHA-256 `187DEFD233C172660C8D8C37DC1201AA866C5617A74C6B6B8AEDAA1279171FD7`) and `shared-03edf81-{a,b}` for the timing control (binary `B3EC701496D82AA9D0AB60705D64EF447B45FFE83C86F9993EA34A8227F7C34B`). All 30 processes passed recovery. Maximum sampled board growth over idle was 1,310 MiB for verification, 997 MiB for independent timing and 737 MiB for shared timing. Workspace formatting and release library tests passed (149 passed, 84 ignored). Strict plugin Clippy still reports the 41 distinct findings above, all outside the modified files.

### Matched tile coverage · `03edf81` plus trial

The [coverage sweep](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/sweep.rs) grows five disjoint border rectangles around the frozen clouds. The top border leaves room for the raised arm. For each border width, add a sixth rectangle entirely over the clouds. This changes 784 tiles at 512² or 3,136 at 1,024² from cloud-only to mixed. The occupied tile set is identical within each pair. The extra pane also adds a draw and covers 19.14% of the screen with additional mesh fragments. The comparison tests whether occupancy predicts cost across workloads. It cannot separate sorting cost from extra rasterisation.

**Verification.** All ten scenes at each size passed on Vulkan and DX12. The cloud control matched the prior hash per backend. Dense, listed and direct matched at every sample, the independent CPU reference agreed within 0.0005, and the final RGBA16F hashes matched across backends. No mesh rectangles overlap one another. The previous one-node-per-sample allocation and guards still apply.

**Timings.** Repeat the shared-buffer A/A and dense/direct comparison above with 12 warm-up and 48 alternating measured pairs per series. Reverse the order of sizes and backends on the second run. The table gives the median paired percentage change in GPU time from dense to direct for runs 1 / 2. Negative favours direct. The two coverage values are for 512² and 1,024² respectively.

| Occupied tiles | Mesh | Vulkan 512² | DX12 512² | Vulkan 1,024² | DX12 1,024² |
| --- | --- | ---: | ---: | ---: | ---: |
| 39.5% / 39.1% | Apart | −5.3 / −5.4 | +7.0 / +1.6 | −37.8 / −38.0 | −63.8 / −63.7 |
| | Overlap | −2.3 / −1.8 | +19.8 / +18.6 | −50.6 / −50.7 | −50.4 / −50.4 |
| 50.4% / 50.0% | Apart | −1.8 / −1.6 | +17.2 / +17.6 | −48.7 / −48.7 | −51.0 / −50.9 |
| | Overlap | −1.4 / −1.3 | +25.4 / +25.1 | −42.6 / −42.5 | −30.0 / −30.1 |
| 65.3% / 65.0% | Apart | +0.8 / +0.9 | +18.8 / +19.3 | −33.5 / −33.3 | −22.5 / −22.5 |
| | Overlap | +0.4 / +1.1 | +25.1 / +24.5 | −22.3 / −22.3 | −11.7 / −11.7 |
| 78.5% / 78.2% | Apart | +2.5 / +2.6 | +24.4 / +24.0 | −15.5 / −15.5 | −6.4 / −6.4 |
| | Overlap | +1.9 / +2.2 | +27.5 / +27.9 | −12.0 / −12.1 | −1.9 / −2.0 |
| 89.9% / 89.6% | Apart | +2.5 / +2.9 | +24.7 / +24.4 | −6.5 / −6.5 | +1.1 / +1.4 |
| | Overlap | +2.4 / +2.7 | +26.8 / +26.7 | −5.4 / −5.2 | +3.8 / +3.8 |

The direction of the median agreed across both repeats and both submission orders in all 40 comparisons. At 512² on Vulkan the gap near 65% was only 0.5–1.2 µs, comparable to median absolute A/A differences of 0.6–1.1 µs. At 1,024² the DX12 overlap advantage near 78% was 21–22 µs by median, with direct p95 slightly higher in both repeats. Avoid an exact crossover claim from the medians alone.

**Reproduction.** Run the supervised release test `render::surface::tests::overlap::visible::review::sparse_trial::integration::capture::resolve::tiles::sweep::tile_sweep` with the preceding 4,096 / 1,024 / 2,048 MiB guards. Use `sweep,N` for verification and `sweep-cost,N` with `RWR_SURFACE_GPU=1` for timing, N = 512 or 1024. Evidence in `target/gpu-benchmark/coverage-03edf81-{a,b}` uses SHA-256 `7F600C7850454C8E5797FD0076670346C1F110E34CBA1307452789406A3CBAB3`. All 12 processes recovered. Peak sampled growth was 1,310 MiB for verification and 769 MiB for timing.

#### Narrowing the DX12 crossover

A second 1,024² sweep fills the five remaining whole-tile steps between 78% and 90%. Each cell shows the median paired percentage change from dense to direct in each run. A noisy DX12 control prompted a third run of the whole DX12 series. Keep all three.

| Occupied | Vulkan apart | Vulkan overlap | DX12 apart | DX12 overlap |
| ---: | ---: | ---: | ---: | ---: |
| 80.2% | −13.7 / −13.6 | −11.2 / −11.2 | −5.1 / −5.0 / −5.0 | −0.7 / −0.7 / −0.7 |
| 82.2% | −12.7 / −12.6 | −10.4 / −10.3 | −3.2 / −3.3 / −3.1 | +1.2 / +1.1 / +0.9 |
| 84.1% | −11.4 / −11.2 | −9.1 / −9.2 | −2.5 / −2.4 / −2.3 | +1.2 / +0.8 / +1.1 |
| 86.0% | −9.9 / −9.7 | −7.7 / −8.0 | −1.2 / −0.9 / −1.2 | +2.2 / +2.3 / +2.2 |
| 87.8% | −8.2 / −8.0 | −6.9 / −6.8 | −0.1 / 0.0 / −0.1 | +2.9 / +2.8 / +3.1 |

**The same occupied tiles can favour different dispatches.** At 14,088 of 16,384 tiles on DX12, direct won 114 of 144 pairs with disjoint coverage, saving 10–13 µs by median. Adding the central pane left the same tiles active and direct won only 19 pairs, costing 26–28 µs. Median absolute A/A differences were 5–7 µs and 4–6 µs respectively. The disjoint result at 87.8% was within noise and changed sign by submission order. At 82.2% overlap the second DX12 A/A difference reached 151 µs. Treat that point cautiously even though the median direction repeated. Vulkan favoured direct in both arrangements across this interval.

**Reproduction.** Use the same test with `fine,1024` and `fine-cost,1024`. Evidence in `target/gpu-benchmark/fine-03edf81-{a,b,c}` uses SHA-256 `EC50929835D9648FE15C0A49DCA8B5A02B3FDE299C0169341AD7BCE591D67E98`. Both backends passed all ten new scenes and matched hashes. All seven processes recovered, with maximum sampled growth of 1,304 MiB for verification and 805 MiB for timing. `cargo fmt --all --check` and `cargo test --locked -p bevy_voxel_anim --release --lib` passed (150 passed, 85 ignored). Strict plugin Clippy still reports 41 distinct findings outside the edited files. A second check passed with only the four previously recorded categories relaxed for that command.

**Recommendation.** Keep both paths available in the trial. Use direct as the starting point for larger sparse scenes and keep dense as the reference. A single occupied-tile threshold would miss the DX12 reversal. Before adding selection logic, profile clearing and mesh capture, mask construction, exact resolve and blend separately on matched pairs. Start at 86% and include a sparse control. Check the sum against the uninterrupted interval to quantify timestamp overhead. Keep the normal path free of CPU readback. Confirm on representative scenes before selecting any production policy.

### GPU pass profile · `d5d94e8` plus trial

**Where the time goes.** On DX12 at 86% coverage, direct saves time during resolve and blend in both scenes. Adding the central pane increases the capture penalty by 20–24 µs and reduces the resolve saving by 19–20 µs. Together those changes reverse the winner. The mask-building pass stays near 5 µs. On Vulkan the additional capture cost stays below 4 µs and direct wins both comparisons.

The [timing fixture](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/cost.rs) keeps the same GPU storage for three successive blocks. Measure dense against itself, then dense against direct uninterrupted, then the same comparison with encoder timestamps between passes. Each block has 12 warm-up and 48 measured pairs alternating BA and AB. Dense skips mask construction and has no timestamp for that step. Capture includes clearing the heads, rasterising the panes, appending sample records and, for direct, marking mesh tiles. The separate build step adds cloud bits. Keep cloud gather, opaque depth preparation, readback and presentation outside these intervals.

Median paired differences in µs, direct minus dense, first / second run. Negative favours direct. Each pair’s stage durations sum to its instrumented interval. Medians of separate columns need not add up.

| Backend | Coverage and mesh | Capture | Mask build | Resolve | Blend | Profiled total | Uninterrupted total |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 39.1% apart | +0.2 / +0.8 | +7.6 / +7.6 | −107.2 / −104.8 | −4.0 / −4.0 | −102.8 / −100.3 | −101.3 / −105.4 |
| Vulkan | 39.1% overlap | +0.7 / +1.1 | +7.3 / +7.3 | −272.6 / −274.8 | −10.4 / −10.4 | −274.3 / −275.8 | −273.0 / −272.1 |
| Vulkan | 86.0% apart | +1.5 / +1.8 | +7.7 / +7.9 | −62.1 / −62.6 | −34.2 / −34.5 | −87.0 / −87.2 | −88.8 / −88.7 |
| Vulkan | 86.0% overlap | +1.9 / +3.2 | +7.4 / +7.3 | −55.3 / −54.6 | −35.7 / −35.8 | −81.4 / −79.7 | −83.0 / −82.0 |
| DX12 | 39.1% apart | +25.8 / +26.1 | +4.5 / +4.5 | −418.9 / −418.9 | −26.2 / −26.2 | −414.3 / −414.5 | −415.0 / −414.8 |
| DX12 | 39.1% overlap | +52.4 / +52.5 | +4.6 / +4.6 | −407.6 / −406.4 | −29.8 / −29.6 | −380.0 / −379.1 | −380.2 / −378.8 |
| DX12 | 86.0% apart | +102.7 / +103.1 | +4.8 / +4.7 | −90.1 / −89.2 | −31.3 / −31.4 | −12.0 / −13.5 | −13.0 / −11.7 |
| DX12 | 86.0% overlap | +123.1 / +126.8 | +4.7 / +4.7 | −69.9 / −69.9 | −31.6 / −32.1 | +28.0 / +28.1 | +28.7 / +24.8 |

**Timing control.** The extra timestamps shifted individual arm medians by −1.9 to +8.6 µs across blocks. This includes run variation. The largest change in paired median difference was 5.1 µs. At 86% on DX12 the uninterrupted median absolute A/A difference was 3.9–6.6 µs. The winner repeated in both submission orders with and without the intermediate timestamps. Use uninterrupted results for dispatch decisions.

**Next experiment.** [Direct mesh capture](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/capture.wgsl) computes a tile address and atomically stores the same mesh bit for every accepted sample. A fully covered single-layer tile receives 256 stores at 4× MSAA. The timings isolate the capture pass but cannot identify contention, instruction cost or backend code generation individually. Test reusing dense capture and deriving mesh occupancy from the existing sample heads before [adding cloud bits](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/tiles.wgsl). Keep the exact sort and blend. Check mesh-only tiles, empty tiles, sparse edges, overflow and hashes. Charge the extra scan to direct and repeat both workloads on both backends. Scanning all heads reads up to 16 MiB at 1,024² and could erase the saving, especially on Vulkan. Keep dispatch selection open.

**Reproduction.** Use the preceding release test and guards with `profile,1024` and `profile-cost,1024` (timings only with `RWR_SURFACE_GPU=1`). Border widths 4 and 44 select the sparse and crossover scenes. All eight images, tile counts and cloud control hashes matched the earlier sweep per backend. Both timed series reproduced the verified active counts. All six supervised processes recovered. Peak sampled growth was 477 MiB for verification and 738 MiB for timing. See `target/gpu-benchmark/passes-d5d94e8-{a,b}` on the RTX 5070 Ti, 4× MSAA, HDR, binary SHA-256 `28FD5E22C0F84DFDFCF26DC631549F1C2221431B59D0B5C84B531F01D2D4CB04`.

After profiling, moved the CPU readback length assertion before timestamp decoding to satisfy Clippy. GPU commands were unchanged. Workspace formatting and the release library suite passed (151 passed, 85 ignored). Strict plugin Clippy reported the same 41 distinct findings outside the edited files. The check passed with only the four previously recorded categories relaxed for that invocation.

### Sample-head scans · `217034c` plus trial

**Decision for review.** Keep fragment marking as the reference. Carry B into a DX12 overdraw test. A lost to B in every measured scene. Vulkan preferred fragment marking throughout. A backend-only switch would regress the sparse DX12 case.

[Both scans](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/tiles.wgsl) reuse `collect_dense` and the existing 32-bit linked-list heads. Allocation and list insertion remain atomic. The scans replace the per-fragment mesh tile store and share the cloud mask writer. They add no persistent buffers or dispatches. The resolve, sort and blend remain unchanged.

- **A · Serial.** One invocation per tile reads successive sample heads until the first nonzero link. Empty tiles require all 256 reads. An early exit did little for this workload.
- **B · Parallel.** One 8 × 8 workgroup per tile reads four heads per pixel. Threads with hits set a shared flag. After a barrier one thread combines it with the cloud bits. The scan reads 16 MiB of heads at 1,024² regardless of coverage. This is logical read volume. Physical memory traffic was not measured.

**Correctness.** Each scan matched the saved counts and RGBA16F hashes for eight 256² and four 1,024² scenes on both backends, 48 comparisons in total. The independent CPU reference, listed masks and skipped-tile checks passed. Forced overflow rejected the entire frame on all four small runs. Allocation failures publish no link, so the rejected frame can have fewer marked tiles. Require equal attempted counts, the full rejection sentinel and identical blend output in that case. Require matching masks on every valid frame.

**Full GPU interval.** As above, use the shared buffers and alternate order for 12 warm-up and 48 measured pairs per block. Compare each scan directly against fragment marking and dense, and B directly against A. The table shows the range of median paired differences across repeats in µs, including capture, mask construction, resolve and blend. Negative favours the first method. The last column reports the profiled mask pass alone, including cloud bits, in µs.

| Backend | Occupied tiles and mesh | A − marked | B − marked | B − A | Mask time A / B |
| --- | --- | ---: | ---: | ---: | ---: |
| Vulkan | 39.1% apart | +74 to +75 | +14 | −60 | 81–82 / 22–23 |
| Vulkan | 39.1% overlap | +62 | +13 | −49 to −48 | 69 / 22 |
| Vulkan | 86.0% apart | +51 to +52 | +10 to +11 | −40 to −39 | 62 / 23–24 |
| Vulkan | 86.0% overlap | +49 to +50 | +10 to +12 | −37 | 60 / 24 |
| DX12 | 39.1% apart | +73 to +74 | +25 to +26 | −47 | 99 / 54 |
| DX12 | 39.1% overlap | +90 | +1 | −89 to −87 | 140 / 60 |
| DX12 | 86.0% apart | +41 | −48 to −46 | −85 to −84 | 147 / 68 |
| DX12 | 86.0% overlap | +12 to +16 | −65 to −60 | −75 to −72 | 141 / 69 |

**DX12 reversal.** With 86% occupancy and overlap, B won 121 of 144 pairs against marking (4.8–5.2% faster) and 122 of 144 against dense (2.8–3.1% faster). Direct with marking previously lost to dense here. In the 39% disjoint scene B was 10.8–10.9% slower than marking. Sparse overlap was within the A/A noise. The dense-versus-B block for sparse disjoint in the first DX12 run was unusually slow (1,138 / 314 µs, then 653 / 262 and 652 / 264 µs). Retain the outlier. The separate paired marking-versus-B block reproduced the 25–26 µs penalty in all three runs.

**Reproduction.** Use the preceding supervised release commands, HDR and 4× MSAA on the RTX 5070 Ti. Prefix `tiles,256` for `tile_union` and `profile,1024` / `profile-cost,1024` for `sweep::tile_sweep` with `serial-` or `parallel-`. Set `RWR_SURFACE_GPU=1` only for costs. Compare against `scale-03edf81-a` and `passes-d5d94e8-a`. Logs under `target/gpu-benchmark/heads-217034c-{a,b,c}` use release test SHA-256 `BF1B029188B6D85C547F538D02A835E86AF03E2D5B466892DA7401582013BA13`. Repeat B on DX12 a third time to investigate the outlier. All 17 processes recovered. Peak sampled board growth was 1,208 MiB for verification and 738 MiB for timings. Formatting and release library tests passed (151 passed, 85 ignored). Strict plugin Clippy still reports 41 distinct findings outside the edited files. The check passed with only the four previously recorded categories relaxed for that invocation.

**Next experiment.** Hold the mesh footprint fixed while varying actual transparent mesh layers. These panes overlap clouds but never each other. Repeated writes from overlapping mesh layers could change the trade-off independently of occupied tile count. Start with bounded 512² or smaller cases, account for one node per accepted sample per layer, verify depth order and overflow, then time marking against B. Repeat on Vulkan as a control. Keep production dispatch unchanged pending representative content.

### Transparent mesh overdraw · `5905824` plus trial

**Question.** Does replacing per-sample marking with the parallel scan pay off when more transparent mesh surfaces land on the same samples? The [overdraw fixture](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/overdraw.rs) repeats the six rectangles of the previous overlap scene at distinct depths with different colours, all at 50% alpha. Each layer adds six draws. Keep the two clouds, opaque depth, camera, mesh footprint, 8 × 8 tiles and 4× MSAA fixed. This isolates layer count from screen coverage. Draw count and fragment count both increase.

| View | Mesh area | Occupied tiles including clouds | Layers | Mesh nodes per layer | Pool per arm |
| --- | ---: | ---: | --- | ---: | ---: |
| 256² sparse pilot | 24.9% | 496 / 1,024 | 1, 2, 4, 8 | 65,280 | 15.94 MiB |
| 512² sparse | 24.9% | 1,616 / 4,096 | 1, 2, 4, 8 | 261,120 | 63.75 MiB |
| 512² wide | 71.8% | 3,536 / 4,096 | 1, 2, 4 | 752,640 | 91.88 MiB |
| 1,024² sparse | 24.9% | 6,408 / 16,384 | 1, 2, 4 | 1,044,480 | 127.5 MiB |

**Bounds and correctness.** Reserve 32 bytes per accepted sample per mesh layer at maximum depth. Require the pool to fit both the device binding limit and 128 MiB. Verification can hold three pools concurrently. Timings reuse one pool, heads and output across all arms and layer counts. All 28 scenes matched the CPU reference within 0.0005 per channel, agreed exactly across GPU paths and yielded matching hashes across backends. Reversing the distinct-depth panes preserved the image in all 20 multilayer cases. At maximum depth, removing exactly one node rejected the whole frame in all eight tests. Tile counts stayed fixed and attempted allocations matched the expected area times sample count times layers. Cloud hashes matched earlier controls. Sparse single-layer hashes matched the previous 512² and 1,024² sweep where the same scene existed.

**Method.** Time the full interval with the same 12 warm-up and 48 measured pairs alternating BA and AB. For each depth run marking against itself, marking against B, dense against B and a separate profiled marking/B comparison. Charge capture, mask construction, exact resolve and blend to each path. Keep the timed inputs frozen and the GPU readbacks outside those intervals. Runs a and b reversed the case and backend order. Repeat DX12 in c after variable shallow timings. Run d measured the deepest case first on both backends without changing pane submission order. Use the uninterrupted pairs for comparisons.

**Full GPU interval.** Range of median paired differences over three Vulkan and four DX12 runs, in µs. Negative favours B, the parallel scan. Marked is the original direct path with per-sample mesh marking. Dense bypasses the tile directory. These are offscreen pass timings on one RTX 5070 Ti.

| View | Layers | Vulkan B − marked | DX12 B − marked | DX12 B − dense |
| --- | ---: | ---: | ---: | ---: |
| 512² sparse | 1 | +2.6 to +3.1 | −10.8 to −8.9 | +7.8 to +25.3 |
| | 2 | +2.0 to +2.3 | −23.2 to −22.2 | +8.0 to +8.9 |
| | 4 | +1.3 to +2.3 | −50.3 to −49.8 | +8.1 to +9.3 |
| | 8 | −0.6 to +1.3 | −98.4 to −93.5 | −17.0 to −15.6 |
| 512² wide | 1 | +1.4 to +2.2 | −24.7 to −18.8 | +13.5 to +14.7 |
| | 2 | +0.4 to +1.5 | −47.2 to −24.2 | +9.5 to +13.7 |
| | 4 | −0.9 to −0.1 | −97.0 to −51.1 | +11.7 to +13.2 |
| 1,024² sparse | 1 | +13.1 to +13.4 | −0.8 to +32.1 | −778.0 to −378.6 |
| | 2 | +11.6 to +11.7 | −43.5 to −41.0 | −318.4 to −316.3 |
| | 4 | +9.4 to +11.6 | −111.2 to −108.2 | −216.8 to −213.6 |

**Where B helps.** With four layers at 1,024², B beat marking in 175 of 192 DX12 pairs, a 10.7–10.9% median saving. The capture pass saved 137–140 µs, building the mask cost an extra 63–64 µs and resolve saved 34–36 µs despite using the same shader. The cause of the resolve difference is unknown. On Vulkan the scan remained 1.2–1.5% slower than marking. At 512² the deepest Vulkan results were within A/A noise. Dense still beat B on DX12 across the wide 512² series and on sparse 512² through four layers.

**Limits.** The 1,024² single-layer DX12 result varied. Runs a and c measured 26–32 µs penalties for B, while b and deepest-first d were within 1 µs of marking. Wide 512² also varied at two and four layers, with a smaller four-layer saving when measured first. No evidence establishes a precise switching threshold. This synthetic scene uses flat panes at fixed depths and a small number of clouds. Exclude presentation, animation, cloud gathering and CPU submission from any speedup claim.

**Next recommendation.** Retain marking as the Vulkan reference and B as the DX12 comparison for heavier overdraw. Keep dense for small views. At eight layers on sparse 512², run b spent 248 µs (Vulkan) and 322 µs (DX12) resolving B, versus 180 µs and 147 µs capturing. The [exact selection sort](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve.wgsl) repeatedly walks the same lists. Next measure a bounded per-sample sort with exact fallback for longer lists, preserving tie order and whole-frame allocation failure. Keep occupancy fixed within each comparison. Leave production selection unchanged.

**Reproduction.** Run the supervised release test `render::surface::tests::overlap::visible::review::sparse_trial::integration::capture::resolve::tiles::overdraw::mesh_layers` with the preceding HDR, 4× MSAA and 4,096 / 1,024 / 2,048 MiB guards. Verify `sparse,256`, `sparse,512`, `wide,512` and `sparse,1024`. For timings omit the 256² pilot, set `RWR_SURFACE_GPU=1` and insert `-cost` or `-desc-cost` before the comma. Logs under `target/gpu-benchmark/layers-5905824-{a,b,c,d}` use SHA-256 `5E751B9FF3824325AF1A77993EF3D5EC03AD2108B6B2AAE0CD5210802C6C5AC7` for verification and ascending runs a–c, then `2CA84A3D9CB1B5FBC5AF3622A9AAD808199D0BB98F3EAAD4FED2345FDF648E32` for the timing-order control. All 29 supervised processes recovered. Peak sampled board growth was 1,207 MiB during verification and 868 MiB during timing. Formatting and release library tests passed (152 passed, 86 ignored). Strict plugin Clippy still reports the 41 distinct findings outside the edited files. The check passed with only the four previously recorded categories relaxed for that invocation.

### Eight-entry insertion sort

**Trial · `8f852eb` plus working changes.** [Specialise the direct resolve](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve.wgsl) to insert up to eight visible keys per sample in far-to-near order. Each key stores depth, stable ordering identity and source index. On a ninth contribution, discard the local keys and restart the exact selection sort over both complete inputs before blending. A failed capture still rejects the whole frame. This tests [Plan 27’s local sort](../plan_00027_point_cloud_render_strategies.md#resolving-deep-transparent-stacks) with the existing 32-byte mesh records.

**Correctness.** Keep listed and dense selection as controls. Compare packed overlays and blended samples against listed selection, blended samples against dense selection, then check the CPU oracle. In the 256² pilot, 2,048 samples each saw six coincident panes plus two clouds at the local limit. Adding one pane sent all 2,048 through the fallback by the CPU count. Test 6, 7, 8, 9 and 33 panes with and without the clouds. The sparse 512² eight-layer case has 200,704 samples above eight contributions. The other timed stacks fit locally.

All 28 existing stack hashes matched the [overdraw controls](#transparent-mesh-overdraw--5905824-plus-trial) on their respective backends. Reversing the distinct-depth panes preserved the result. Removing one node still rejected the entire frame. Every new boundary case matched selection on its own backend.

**Cross-backend difference.** Vulkan and DX12 matched in 22 of 24 cases. Only the two 33-pane cases differed. All 2,048 overlapping lanes in each of those DX12 cases differed from CPU round-to-nearest half precision before hardware blending. At the first lane, red was `13524` in the packed half bits versus `13525` on the CPU, a difference of 0.00024414. The blended bits matched the packed bits. Vulkan matched the CPU. Both algorithms used selection for these deep stacks and passed the existing 0.0005 channel tolerance. Isolate accumulation from half conversion before attributing the cause to either.

**Timing.** On one RTX 5070 Ti, use the same buffers, capture, occupancy and blend in each pair. Only the direct resolve changes. Run 12 warm-up and 48 measured alternating BA/AB pairs per workload, with selection A/A and separate pass profiling. Reverse backend, workload and stack-depth order in the second series. The table shows the range of median paired changes in the uninterrupted capture-through-blend GPU interval. Negative favours insertion. A/A medians stayed within 0.5%. These offscreen intervals exclude cloud gathering and presentation.

| View | Mesh layers | Vulkan · fragment marking | DX12 · parallel scan |
| --- | ---: | ---: | ---: |
| 512² sparse | 1 | −4.8% | +70.8 to +70.9% |
| | 2 | −9.1 to −9.0% | +70.3 to +73.0% |
| | 4 | −23.3 to −23.2% | +46.1 to +48.7% |
| | 8 | −2.6% | +6.1 to +27.4% |
| 512² wide | 1 | −2.5 to −2.4% | +100.4 to +101.4% |
| | 2 | −2.6 to −2.5% | +83.4 to +83.7% |
| | 4 | −7.9 to −7.8% | +46.0 to +46.6% |
| 1,024² sparse | 1 | −2.4 to −2.3% | +46.9 to +61.5% |
| | 2 | −3.0 to −2.8% | +47.9 to +48.1% |
| | 4 | −6.3 to −6.2% | +37.8 to +37.9% |

**Interpretation.** Insertion won 929 of 960 pairs on Vulkan and 29 of 960 on DX12. At four layers on sparse 512², the profiled resolve fell from about 86 to 39 µs on Vulkan and rose from 108 to 216 µs on DX12. Swapping occupancy methods still gave −22.5% and +38.2% in the full interval respectively. The eight-layer DX12 total varied with order, though the profiled resolve penalty remained about 136 µs. The slowdown already appears with a single pane and no overflow. Dynamic indexing and private storage are hypotheses. No register or spill counters were measured.

**Recommendation.** Keep selection as the common control and insertion as a Vulkan comparison. Try four explicitly named keys and fixed compare-exchanges next. Measure the cost of falling back at five mixed contributions. Do not promote a backend-specific default from this fixture.

**Reproduction.** Use the [overdraw harness](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/overdraw.rs) and preceding guards with test suffix `tiles::overdraw::insertion_sort`. Prefix the DX12 labels with `parallel-`. In `target/gpu-benchmark/sort-8f852eb-{a,b,c,d}`, a verified the initial build, b repeated checks with half diagnostics and timed ascending depths, c used `-desc-cost`, and d swapped occupancy for sparse 512². The release SHA-256 for b–d was `6C7D26E9646140FA952CCB467568049A3D47A8FB670DBB7B72412E706DB1A003`. All 32 processes recovered. Maximum sampled board growth was 1,389 MiB during verification and 816 MiB during timing.

Workspace formatting and release plugin tests passed (152 passed, 87 ignored). Strict plugin Clippy reported 42 locations outside the edited files. The check passed with the four previously recorded categories relaxed for that invocation.

### Four-key sorting network

**Trial · `81a6d32` plus working changes.** The [experimental resolver](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve.wgsl) gathers four named keys per sample. Compare pairs AB and CD, then AC and BD, then BC. Shorter stacks skip comparisons touching absent keys. A fifth visible contribution restarts exact selection before blending. This changes local capacity, indexing and control flow together. It cannot isolate register pressure or prove why a backend prefers one implementation.

**Pilot.** The [overdraw fixture](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/overdraw.rs) submitted all 24 permutations of four distinct depths across disjoint patches. Hardware can link fragments in any order. Check against the CPU oracle, listed selection before and after blending, and dense selection after blending. With two cloud winners, adding a third coincident pane took all 2,048 covered samples over the four-key limit. With meshes alone, that happened at pane five. Verify ties through 33 panes and reject the entire frame on a one-node capture shortfall.

**Verification.** All 48 existing per-backend hashes matched the eight-key trial. Of 37 distinct cases per backend, 35 matched across backends. The same two 33-pane cases retained the [previous half-precision difference](#eight-entry-insertion-sort). No new differences appeared. Multiple algorithms can produce the same colour on equal-depth inputs, so these checks establish output parity within the fixture.

**Matched GPU timings.** On the RTX 5070 Ti, use the same marking on Vulkan and parallel scan on DX12 as in the eight-key trial. Measure selection against itself, selection against the network, insertion against the network and a separate profiled selection/network pair. Each series uses the same GPU allocations, 12 warm-up and 48 measured alternating pairs. Repeat in reverse backend, scene and layer order. The ranges below are median paired percentage changes from capture through blend. Negative favours the network. Selection A/A medians stayed within 0.61%. Exclude cloud gathering, CPU submission and presentation.

| View | Panes | Vulkan vs selection | Vulkan vs insertion | DX12 vs selection | DX12 vs insertion |
| --- | ---: | ---: | ---: | ---: | ---: |
| 512² sparse | 1 | −7.3 to −7.2 | −3.7 to −2.9 | −6.9 to −6.8 | −45.3 to −45.1 |
| | 2 | −11.8 to −11.3 | −3.0 to −2.9 | −13.3 to −12.8 | −49.5 to −48.7 |
| | 3 | 0.0 to +0.1 | +17.4 to +17.5 | −2.9 to −2.5 | −40.1 |
| | 4 | +3.9 to +4.1 | +34.2 to +34.4 | −3.6 to −3.3 | −35.1 to −34.9 |
| | 5 | +7.1 to +7.4 | +50.0 to +50.1 | +1.1 to +1.2 | −26.6 to −26.5 |
| | 8 | +4.5 to +4.6 | +7.6 to +7.7 | −0.8 | −22.2 to −22.0 |
| 512² wide | 1 | −2.9 | −1.3 to −0.7 | −4.0 to −3.6 | −52.1 to −51.6 |
| | 2 | −2.9 to −2.8 | −0.1 to 0.0 | −5.9 | −48.9 |
| | 4 | −3.7 | +4.5 | −10.3 to −6.6 | −38.8 to −38.7 |
| 1,024² sparse | 1 | −5.5 to −5.3 | −3.2 to −3.0 | −1.6 to −1.5 | −39.1 |
| | 2 | −2.3 to −2.1 | +0.7 to +0.9 | −2.6 to −2.3 | −34.2 to −34.1 |
| | 4 | +3.9 to +4.0 | +10.5 to +10.6 | −3.7 to −3.4 | −30.0 to −29.9 |

**DX12.** The network beat insertion in 1,139 of 1,152 pairs and selection in 1,020. Five sparse panes at 512² were the only repeated regression against selection. Four sparse panes reduced the profiled resolve from about 108 to 101 µs. Swapping to fragment marking kept a 1.9% saving over selection in the full interval there.

**Vulkan.** The network won 443 of 1,152 pairs against insertion and 703 against selection. At four sparse panes and 512², resolve rose from 86 to 94 µs versus selection. Swapping to the parallel scan retained a 3.8% penalty in the full interval. The CPU oracle counted 200,704 samples needing fallback for four panes in both 512² views. That is 76.9% of mesh-covered samples in sparse and 26.7% in wide. Five panes force every mesh-covered sample to restart. This helps explain why the network loses ground on deeper stacks. Coverage and capture cost also differ between views.

**Recommendation.** Keep the network as the DX12 comparison and insertion as the Vulkan comparison for heavier overlap. Test eight named keys with a fixed network to compare against insertion at equal capacity, especially three to five panes overlapping two clouds. Include five to eight mesh-only contributions and exact fallback beyond eight. Keep production selection unchanged.

**Reproduction.** Use the previous supervised release commands with test suffix `tiles::overdraw::network_sort`, the same HDR, 4× MSAA and 4,096 / 1,024 / 2,048 MiB guards. Evidence under `target/gpu-benchmark/network-81a6d32-{a,b,c}` covers verification and ascending timings in a, reversed timings in b and the swapped 512² sparse check in c. Executable SHA-256 `4AB72EF4EDF573269156CEAFF96CE29EC30A7F981EA0FBCFFB97031E66941ACD`. All 24 processes recovered. Maximum sampled growth was 1,321 MiB for verification and 780 MiB for timing. Workspace formatting and release plugin tests passed (152 passed, 88 ignored). Strict plugin Clippy retained 42 findings outside the edited files. The check passed with the same four categories relaxed for that run.

### Eight-key sorting network

**Trial · `3acaebc` plus working changes.** The [shader](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve.wgsl) sorts two groups of up to four named keys and merges them with Batcher’s odd-even network. A full stack uses 19 comparisons. Shorter stacks skip comparisons involving the unused suffix. The ninth visible contribution restarts selection over all inputs. Reuse the previous buffer sizes, tie rules, blend and capture overflow checks.

**Comparator check.** A local Python check extracted the compare-exchanges and their size guards from `merge_network` and replayed them over all 46,233 permutations of lengths one through eight. All sorted correctly. This checks the schedule independently of GPU capture, execution and blending.

**First pilot.** Vulkan passed. DX12 failed at sample 74,156 (pixel 107,72, lane 0) with seven mesh panes. The supervisor stopped the series and confirmed recovery. A diagnostic repeat showed 35,862 packed overlay mismatches before blending, exactly the number of samples with nine contributions according to the CPU oracle. At the first difference, the network produced alpha 0.9921875 (seven half-opacity layers) and selection produced 0.998046875 (nine). Both failed processes recovered. Keep the failed runs in `target/gpu-benchmark/eight-3acaebc-{a,diag}`.

**Correction.** Check capacity before slot assignment and restart selection from the original inputs on overflow. This replaced a return inside nested switches. Both revised pilots passed, including the failing case and 33 coincident panes. This isolates a control-flow change that restores parity. The precise compiler or driver cause remains unknown.

**Correctness.** After the correction all 74 existing hashes matched on their respective backends. Of 45 cases per backend, 43 matched across backends. Only the two known 33-pane cases retained the [half-precision difference](#eight-entry-insertion-sort). Compare the packed and blended samples with listed selection, the blend with dense selection and the CPU oracle, and the additional timed controls on the new stack depths. Reversing distinct-depth panes preserved the hashes. Exhausting the capture pool by one node rejected the frame.

**Timing.** Use the [overdraw fixture](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/overdraw.rs) with fragment marking on Vulkan and the parallel scan on DX12. Measure the network directly against each control using shared allocations. Run selection A/A and profile selection versus the network separately. Repeat the 12 warm-up and 48 measured alternating pairs with backend, workload and pane-count order reversed. Across 18 workloads per backend, A/A median changes stayed within 0.86%.

The table shows the range of median paired percentage changes in GPU time from mesh capture through blend on the RTX 5070 Ti. Negative favours the eight-key network. The new mesh-only cases use the sparse footprint with no cloud winners. These timings exclude common cloud preparation, CPU submission and presentation.

| View | Panes | Vulkan vs selection | vs insertion | vs four | DX12 vs selection | vs insertion | vs four |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 512² sparse | 1 | −5.0 | −2.1 to −1.2 | +2.6 to +2.9 | −5.6 | −44.9 to −44.3 | +2.7 to +3.1 |
| | 2 | −11.0 to −10.8 | −2.0 to −1.9 | +2.0 to +2.1 | −12.5 to −12.1 | −49.3 | +2.3 |
| | 3 | −17.3 to −17.1 | −3.0 to −2.5 | −16.7 to −16.3 | −21.8 to −21.7 | −51.8 to −51.6 | −19.3 to −19.1 |
| | 4 | −25.0 to −24.7 | −2.4 to −2.2 | −27.2 to −26.9 | −30.3 to −29.9 | −52.7 | −28.6 |
| | 5 | −30.9 to −30.5 | −3.3 to −2.9 | −35.3 to −34.9 | −35.1 to −35.0 | −52.9 to −52.8 | −36.4 to −36.2 |
| | 6 | −34.6 to −33.8 | −2.9 to −2.6 | −37.8 to −37.6 | −37.0 to −36.9 | −50.8 to −50.7 | −38.3 to −38.2 |
| | 7 | −11.3 to −11.1 | −1.1 to −0.9 | −15.4 to −15.3 | −12.4 to −12.0 | −34.0 to −33.9 | −12.8 to −12.4 |
| | 8 | −2.6 to −2.3 | +0.5 to +0.6 | −6.4 to −6.0 | −19.0 to −8.1 | −27.4 to −27.0 | −6.3 to −6.2 |
| 512² mesh only | 5 | −24.7 to −24.3 | −1.2 to −1.1 | −29.2 to −28.9 | −27.4 to −27.0 | −50.8 | −29.3 to −29.0 |
| | 6 | −29.3 to −29.0 | −1.1 to −0.9 | −32.7 | −31.2 to −30.8 | −50.0 to −49.6 | −33.1 to −32.8 |
| | 7 | −30.5 to −30.3 | −0.2 to +0.2 | −32.7 to −32.4 | −33.3 to −33.1 | −48.0 to −47.9 | −34.1 |
| | 8 | −32.4 to −32.3 | +0.9 to +1.0 | −33.3 to −33.1 | −36.1 to −30.8 | −46.2 to −31.0 | −36.3 to −36.1 |
| 512² wide | 1 | −1.5 to −1.4 | +0.4 to +0.8 | +1.5 to +1.6 | −2.7 | −51.4 to −51.1 | +2.4 |
| | 2 | −2.7 to −2.3 | +0.1 to +0.3 | +0.6 to +0.8 | −6.2 to −5.8 | −48.7 to −48.6 | +0.1 to +0.2 |
| | 4 | −7.8 to −7.5 | +0.4 | −4.3 to −4.2 | −11.9 to −7.2 | −40.1 to −39.8 | −3.0 to −2.9 |
| 1,024² sparse | 1 | −2.8 | −0.6 | +2.6 to +2.9 | −1.4 to −0.5 | −39.0 to −38.8 | +0.7 to +0.8 |
| | 2 | −2.3 to −1.9 | +0.4 to +0.5 | −0.2 to 0.0 | −2.5 to −2.4 | −34.1 to −34.0 | 0.0 to +0.2 |
| | 4 | −5.9 to −5.7 | +0.5 | −8.7 to −8.6 | −8.4 to −8.3 | −33.5 to −33.4 | −6.2 |

**Interpretation.** Against selection the network won 1,648 of 1,728 pairs on Vulkan and 1,642 on DX12. Against insertion at equal capacity it won 1,069 on Vulkan and 1,684 on DX12. The earlier DX12 regression disappeared in these workloads. At six sparse panes the profiled resolve fell from 158–159 to 49 µs on Vulkan and 196–197 to 67 µs on DX12. Swapping occupancy methods still saved 33.9% and 32.7% respectively over selection for the full interval. No compiler or register counters establish the cause.

**Overlap.** With six panes, even two additional cloud winners fit. At seven and eight panes the CPU oracle counted 144,108 and 200,704 samples over capacity respectively, or 55.2% and 76.9% of mesh-covered samples at 512². Removing the clouds kept all eight panes local and restored much of the gain. The eight-pane mixed DX12 interval varied with order, though profiled resolve savings stayed around 36–38 µs.

**Approved baseline.** Carry the eight-key network with exact overflow forward as the common experimental baseline. Keep selection for correctness and comparisons. Four keys still helped shallow stacks, and insertion was up to 1% faster on some Vulkan workloads. Avoid adding runtime switching on this evidence. Next compare tile-local counts, prefix sums and scatter with the same sort. Leave production rendering unchanged.

**Reproduction.** Use the preceding supervised release settings with suffix `tiles::overdraw::network_eight`. Verify `sparse,256`, `sparse,512`, `mesh-sparse,512`, `wide,512` and `sparse,1024`. Prefix DX12 labels with `parallel-`. Omit 256² for timing and use `-cost` or `-desc-cost` before the comma with `RWR_SURFACE_GPU=1`. Logs in `target/gpu-benchmark/eight-3acaebc-{b,c,d}` cover verification and ascending order, reversed order and swapped occupancy at sparse 512². Release SHA-256 `6D54E4CB00065272B9D67F8ED907DCB53F5B9524985537494B616DB3282288A2`. All 30 revised processes passed and recovered. Maximum sampled board growth was 1,310 MiB for verification and 852 MiB for timing. Workspace formatting and release plugin tests passed (152 passed, 89 ignored). Strict plugin Clippy retained 42 findings outside the changed files. The check passed with the four previously recorded categories relaxed for that invocation.

### Tile-local count, scan and scatter

**Trial based on `0daf624`.** Can contiguous mesh fragments repay the cost of rasterising the mesh twice? Keep the cloud inputs, 4× MSAA, fragment format, stable ordering and exact fallback identical. Only the ignored test changes.

1. Count visible mesh fragments per sample in the existing 32-bit head buffer, in tile order.
2. Scan the four counts per pixel in registers and 64 pixel totals in one workgroup per 8 × 8 tile. Reserve one range per nonempty mesh tile with a single global atomic add. Publish the combined cloud and mesh mask and save the tile end.
3. Replay the frozen panes with the same coverage, alpha and opaque depth tests. Decrement each sample cursor to scatter its fragments into consecutive slots. The cursor now points to the start. The next start or saved tile end bounds the range.
4. Resolve each range with the approved eight-key network. On the ninth key restart exact selection. Reject a short pool before presenting any partial output.

The global allocator goes from one atomic per surviving mesh sample fragment to one per occupied mesh tile. Counting and scattering still require two sample-local atomics per fragment. Both arms retain the 32-byte record to isolate layout from compression. Scatter adds 260 bytes of workgroup storage and one 32-bit end per tile (64 KiB at 1024²). The replay assumes deterministic inputs. Arbitrary materials with stochastic discard would need a separate replay contract.

**Verification.** All 90 hashes matched the preceding eight-key trial on the same backend. Including the eight additional tile fixtures, 51 of 53 cases matched between APIs. Only the two known 33-pane cases differed. The sparse linked reference agreed byte for byte before and after blending. Sample boundaries were ordered within every tile. Nonempty ranges covered all attempted allocations exactly once, including rejected frames. The short-pool cases rejected the entire frame.

**Paired GPU timings.** Use the same allocations and clear the same head, mask and end words on both arms. Compare against linked capture with tile marking on Vulkan and parallel occupancy scanning on DX12. Time clear through blend on the RTX 5070 Ti, excluding common cloud preparation, readback and presentation. For each workload run 12 warm-up and 48 measured alternating pairs for linked A/A, linked versus scatter, then separate pass timings. Repeat with backend, workload and depth order reversed. Median paired A/A changes stayed within 0.74%.

Scatter took longer in **34 of 36** workload and API combinations in both orders. Each range below spans the two median paired changes and, for grouped rows, all indicated pane counts. Positive means scatter cost more.

| Footprint | Mesh panes | Vulkan | DX12 |
| --- | ---: | ---: | ---: |
| Sparse 512² with clouds | 1–4 | +2.5 to +37.9% | +3.0 to +34.7% |
| Sparse 512² with clouds | 5–7 | +42.5 to +86.2% | +40.9 to +42.6% |
| Sparse 512² with clouds | 8 | +69.6 to +70.0% | +23.6 to +24.5% |
| Sparse 512² mesh only | 5–8 | +44.2 to +79.0% | +34.0 to +53.9% |
| Wide 512² with clouds | 1 | −7.9 to −7.8% | +2.3 to +4.0% |
| Wide 512² with clouds | 2 | +7.9 to +8.6% | −1.1 to −0.5% |
| Wide 512² with clouds | 4 | +18.8% | +2.2 to +3.0% |
| Sparse 1024² with clouds | 1, 2, 4 | +20.1 to +25.5% | +6.1 to +31.2% |

**Where the time went.** Separate GPU stamps for eight panes over two clouds at sparse 512², in µs. Each entry averages the two run medians. The first column includes clearing. Profiled intervals have their own timestamp overhead.

| API and layout | Capture or count | Mask or prefix | Replay | Resolve | Blend |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan linked | 180.9 | 7.5 | — | 239.1 | 18.7 |
| Vulkan scatter | 28.4 | 11.5 | 230.5 | 472.6 | 18.0 |
| DX12 linked | 147.2 | 23.2 | — | 282.1 | 17.2 |
| DX12 scatter | 25.6 | 18.2 | 206.1 | 315.1 | 16.9 |

The second raster pass alone exceeded linked capture here. Resolve also slowed down. Each thread sees consecutive records for its own sample, but adjacent threads process adjacent pixels at the same MSAA lane. With eight panes and four lanes that can put their corresponding 32-byte records 1,024 bytes apart. Poor memory coalescing is a hypothesis. We measured elapsed time, not cache misses or atomic stalls. Even the mesh-only stacks regressed without triggering exact fallback.

A further 512² sparse run swapped the linked occupancy methods. Scatter beat per-fragment marking on DX12 by 10.3–13.9% at two to four panes, but lost to the usual parallel scan at those depths. On Vulkan it beat parallel scanning only at one pane (1.5%). Neither exception supports switching storage by API.

**Recommendation.** Keep linked lists with the eight-key network and exact fallback for Stage 3. Keep scatter as a test-only comparison. If revisiting locality, try storing equal-depth ranks across adjacent pixels together and measure memory transactions.

**Reproduction.** Use the preceding eight-key commands with suffix `tiles::overdraw::scatter_eight`. Logs in `target/gpu-benchmark/scatter-0daf624-{a,b,c}` cover verification and ascending timings, reversed timings and the swapped occupancy timing check. Release SHA-256 `D472DB6087568EC5C40BD9FA643080EA8810FCA572C110129386700B53EAF139`. All 28 supervised processes passed and recovered. Peak sampled board growth was 1,309 MiB during verification and 736 MiB during timing. Workspace formatting and release plugin tests passed (152 passed, 90 ignored). Strict plugin Clippy retained 42 findings outside the changed files. Relaxing only the four previously recorded categories for that invocation passed.

### Scene colour and transparent export

**Fixture · `0daf624` plus the scatter and scene trials.** Keep linked lists, the eight-key network and exact fallback. The [scene test](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/scene.rs) overlays two half-opacity arms, a crossing band, a corner pane and a fully opaque patch at 256². Half-pixel edges test fractional coverage. Draw a repeating red and green gradient with a different blue value in each MSAA lane. Repeat with an opaque reverse-Z threshold of 0.016, then remove both the blocker and background for export.

**GPU verification.** Each of the three scenes matched the linked selection reference on both APIs before and after blending. All 262,144 lanes per scene agreed with the CPU oracle and all 65,536 hardware-resolved RGBA16F pixels agreed with their four-lane linear means (absolute tolerance 0.0005). All per-sample, resolved linear and converted sRGBA hashes matched between Vulkan and DX12. The unblocked scene covered 598 empty, 344 cloud-only, 46 mesh-only and 36 mixed tiles. The opaque background remained fully opaque.

**PNG verification.** Convert the hardware-resolved linear readback to premultiplied sRGBA with the existing CPU helper. Feed those bytes to [Photographrwr’s encoder](../../../src/plugins/photographrwr/output.rs) and decode the resulting 8-bit straight-alpha PNG. All 65,536 alpha bytes survived, with 41,652 clear, 23,618 fractional and 266 opaque pixels. Both PNGs had SHA-256 `E1E3ABE124342278FFC1FB2E7050B5A34DC7FF415677379AB9A0F295446FF2F9`. The maximum absolute linear RGB contribution error after premultiplying again was 0.003923 (limit 0.005). Matching alpha makes this error independent of the chosen background. This checks the isolated compositor and actual PNG encoder. Live Bevy camera integration, GPU conversion to sRGB, F12 and CLI export of mixed scenes remain outside this fixture.

**Reproduction.** Build `cargo test --locked --release -p bevy_voxel_anim --lib`. Use the same supervised 4× HDR settings with suffix `tiles::scene::scene_and_export` and cases `scene,256` on Vulkan and `parallel-scene,256` on DX12. Run `cargo test --locked --release -p animatrwr --lib photographrwr::output::tests::mixed_transparency_png -- --ignored --nocapture` with `RWR_MIXED_RGBA` pointing to each supervisor directory’s `mixed.rgba`. Set `RWR_MIXED_PNG` to a fresh output path to retain a PNG.

Local logs under `target/gpu-benchmark/scene-0daf624-{a,network,scatter}`. All six supervised processes recovered. Maximum sampled board growth was 492 MiB. The two earlier 256² controls matched 54 network and 70 scatter hashes on their respective APIs. Release plugin tests passed (152 passed, 91 ignored). Formatting passed. Strict Clippy still reports pre-existing findings outside the changes. The library and test check passed with the four previous categories and `manual_midpoint` relaxed for that invocation.

### Submission order and cloud rasters

**Trial · `4c788e0` plus working changes.** The [crossing test](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/crossing.rs) keeps linked mesh lists, the eight-key network and exact fallback. A black pane crosses two half-opacity arms. Two coincident green and white panes sit at the nearest central cloud depth to exercise both kinds of tie. Mesh submission permutes the original draw IDs. Cloud pages and compute jobs can reverse while retaining the original draw rectangles and tie ordinals.

The [compute producer](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/crossing.wgsl) projects the same posed points with the diagnostic camera and billboard math. One invocation per sample tests every point in a single arm, including outlines and GreaterEqual ties. It writes independent compact depth/owner winners into the same 8 × 8 sparse layout as hardware. No hardware winners feed this producer. Both use the same projection conventions. This deliberately small test covers axis-aligned, unclipped billboards and the standard four sample locations. It establishes interchangeability on these inputs only. General clipping, arbitrary angles, sustained performance and production integration remain open.

**Results.** At 256², 4× MSAA and RGBA16F the final matrix ran 6 mesh orders × 2 cloud orders × 2 cloud producers × 2 camera positions × 2 APIs = **96 comparisons**. All passed.

- Each comparison checked 125,806 occupied cloud samples across 554 tiles against the dense hardware source. Depth bits, local owners and empty coverage agreed. The Stage 2 decoder independently checked all 6,144 linked mesh fragments across 2,048 lanes, including stable primitive identity, depth and premultiplied colour.
- There were 4,096 cloud/mesh ties per comparison. All four samples at each of the three centre-line probes placed the angled wall in front of, between and behind the arms respectively. From Z = +12 the red arm was nearest at the centre. From Z = −12 the blue arm was nearest.
- The per-sample blend agreed with the CPU reference. For each camera, all 48 variants matched in per-sample, hardware-resolved linear and converted sRGBA hashes. Reversing the camera changed the output as expected. The resolved linear BLAKE3 hashes were `fad61fec10145469d3de100b796f01f88c5019485bfee8f0019008c20894e26c` (front) and `e4bdf6b4394d8409164e1e83297c3de10aad39f1b90ad286adc4731da32d3a66` (rear).

**Reproduction.** Build `cargo test --locked --release -p bevy_voxel_anim --lib`. Follow the preceding guarded HDR settings with suffix `tiles::crossing::cloud_and_mesh_order`, `crossing,256` on Vulkan and `parallel-crossing,256` on DX12. Use the same 4,096 MiB peak, 1,024 MiB resize and 2,048 MiB reserve limits. Local logs in `target/gpu-benchmark/crossing-4c788e0-{a,b}` cover the two-order pilot and the six-order matrix with raw mesh validation. The final run matched the pilot hashes. All four supervised processes recovered. Peak sampled board growth was 576 MiB. Release test executable SHA-256 `C2525875ED8A37E5AA5991ABDB9887FCC380509335D78B48830A6E98E7F61379`. Formatting, plugin test compilation and release tests passed (153 passed, 92 ignored). Strict plugin Clippy retained 42 unrelated findings. Relaxing only the four earlier categories for this invocation passed.

**Approved at C.** Keep linked lists and private eight-key sorting with exact per-sample fallback. Retain the existing cloud-only route when no transparent meshes participate. Defer workgroup staging until a profile shows enough repeated reads to justify it. Each sample owns distinct keys. Sharing all eight 12-byte keys for a 64-thread workgroup would require 6 KiB before any additional scratch, with no demonstrated reuse. This is a storage estimate. We have not benchmarked shared staging. Start Stage 4 with bounded storage and overflow handling.

**Checkpoint C** — Prefer the simplest method meeting the reference and resource limits. Keep a cloud-only path with no mesh storage when unused.

## Stage 4 — Bound cost and verify integration

### 4A · Serial mixed output

- [x] Apply [Plan 35’s shared output](../archive/plan_00035_surface_storage.md#shared-output) to mixed GPU inputs. Verify the prior consumer has finished. Repeat the 4K pair with a full mesh layer, a quarter of tiles and fragmented coverage. Check the 3,072 MiB shared cap against measured strides and lifetimes. Preserve the previous image on failure or report the failed frame explicitly.
- [x] Check storage binding limits before resizing. Verify resolved hashes and whole-frame rejection before reusing the output. Vulkan and DX12 agreed at 256² and 1080p. On the small fixture 262,144 attempts against 65,536 slots rejected the whole frame. Replaying the valid quarter restored its original hash.

#### Serial storage results · `4da77d0` plus trial

Use two half-opacity clouds at camera Z = 1.8, each reserving every 8 × 8 tile. Capture a nearer green pane across the view, the left quarter or one eight-pixel strip every 32 pixels. Reserve exactly the nodes required for each coverage. Keep four list heads per pixel across the whole view, even at quarter coverage. The fragmented and contiguous quarters therefore cost the same. These are **logical peak charges** under the Plan 35 policy for one view.

| Camera | Quarter or strips | Full layer | Spare under 3,072 MiB |
| --- | ---: | ---: | ---: |
| 256² | 16.52 MiB | 22.52 MiB | 3,049.48 MiB |
| 1920 × 1080 | 522.82 MiB | 712.66 MiB | 2,359.34 MiB |
| 3840 × 2160 | 2,091.26 MiB | 2,850.63 MiB | 221.37 MiB |

- **Lifetime.** Finish cloud gathering before borrowing its atlas depth attachment for list capture. Use the camera’s depth, multisampled colour and resolve textures. The fixture clears those targets for a controlled scene. Keep peeling attachments exclusive to the small reference. Dense selection and direct eight-key sorting share lists and one packed output. Verify the ordered camera copy before reusing it. This fence belongs to verification. Continuous playback still needs a GPU ordering and retirement policy.
- **Storage.** At 4K, 33,177,600 nodes × 32 bytes take 1,012.5 MiB. Both backends on the RTX 5070 Ti exposed a 2,147,483,644-byte storage binding limit. Measured buffer sizes totalled 1,901.40 MiB including two compact winner sets and one output. Charge 88 bytes/pixel for the camera, 32 for the atlas and a bounded allowance for uploads and the counter. The finer directories and pane upload bring the full view 1.49 MiB above Plan 35’s estimate. A second output would add 253.13 MiB and exceed the cap. The separate verification copy and staging buffer each use 63.28 MiB at 4K.
- **Parity.** All three images at each resolution matched between the two sorts, both backends and the pilot and final runs. Check the green coverage at every pixel and the joint red/blue contribution and expected alpha on an interior pixel. Full 4K RGBA16F BLAKE3 `84e171031b360352569a4375a179952a9c56809881c915e95e067ae39d7c1d0d`. The small case also confirmed that overflow left the clear colour everywhere before the successful replay. No prior image was retained.
- **Limits.** A single view and flat synthetic panes establish capacity and correctness. A stack of two full 4K mesh layers would exceed this budget. Eight keys bound the fast sort only. The exact fallback can rescan all captured fragments, but cannot restore missing ones. Keep complete-frame rejection until a bounded retry is verified. Test compact mesh records before assuming any coverage-mask saving.

**Reproduction.** Build `cargo test --locked --release -p bevy_voxel_anim --lib`. Follow the preceding HDR supervisor settings for `tiles::shared::shared_output`, cases `mixed,small`, `mixed,1080`, `mixed,4k` and the `parallel-` prefix on DX12. Use 4,096 MiB peak through 1080p and 6,144 MiB at 4K with 1,024 MiB resize and 2,048 MiB reserve. All guards recovered. Maximum sampled whole-board increases across both 4K series were 3,027 MiB on Vulkan and 3,030 MiB on DX12. Sampling can miss short peaks and includes unrelated activity. No timing claim.

Local evidence under `target/gpu-benchmark/mixed-4da77d0-{a,b}` and `mixed-control-4da77d0-b`. The earlier `capture` reference passed on both APIs. All 96 crossing comparisons matched the previous per-sample and resolved records. Final release executable SHA-256 `D2BB611FAE75D57EF0E41E82117F6F5D40087FC8E5CB7FFD126AA3F4D86E3CE2`. Formatting and release tests passed (154 passed, 93 ignored). Strict plugin Clippy retained 42 baseline findings. The run excluding only the same four categories passed.

### 4B · Mixed view capacity

- [x] Coordinate mesh capacity with [Plan 35’s view budgets](../archive/plan_00035_surface_storage.md#stage-6--resolution-aware-winner-budgets). Compare the 16-byte control with [compact winners](../archive/plan_00035_surface_storage.md#7a--layout-and-decode) at equal cloud coverage. Count list heads, fragments, sort scratch, attachments, overlap during resize and concurrent views by lifetime. Keep verification staging separate from playback peaks. Exercise hard overflow with artificially small pools. Retry the complete scene, choose a documented fallback or report failure before presenting incomplete output.
- [x] Check equal full-cloud reservations at 1080p, 1440p and 4K using the same allocator as Plan 35. Compare one full mesh layer and quarter coverage.
- [x] Hold leases for simultaneous views and resizing. Check failure, retirement and successful retry without allocating rejected combinations on the GPU.

#### Capacity results · `75ff8d7` plus trial

The [mixed fixture](../../../crates/bevy_voxel_anim/src/render/surface/tests/oit/capacity.rs) now calls [Plan 35's view planner and shared account](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/mixed.rs) before resizing. Require all tiles for two overlapping clouds. A smaller grant would guarantee an incomplete gather. Keep the resolution-aware view caps of 256, 512 and 1,024 MiB respectively, the shared winner cap of 1,536 MiB and the total cap of 3,072 MiB. Add the measured head, mask, node and pane layouts to the existing camera, atlas, winner, directory, job and output charges. The private eight-key sort adds no explicit global scratch allocation. Exclude verification copies, driver allocations and shader spills from playback accounting.

**CPU admission at matched coverage, in MiB.** Each cell includes the entire view. The only format change is the cloud winner stride. Mesh records remain 32 bytes. Evaluate rejected totals on the CPU only. The mixed shader still reads compact winners.

| Camera | Quarter · 8 B | Quarter · 16 B | Full · 8 B | Full · 16 B |
| --- | ---: | ---: | ---: | ---: |
| 1080p | 522.82 | 649.38 | 712.66 | 839.22 |
| 1440p | 929.45 | 1,154.45 | 1,266.95 | 1,491.95 |
| 4K | 2,091.26 | 2,597.51 | 2,850.63 | **3,356.88 · refused** |

At 4K compact winners save **506.25 MiB**. The shaded pair fits its own view ceiling. A full mesh layer takes the combined view 284.88 MiB over the shared limit.

**Simulated lifetimes.** With both views pending, two full 1440p views fit with either format. A full 1080p view and a quarter-covered 4K view fit together at 2,803.92 MiB with compact winners. Two full compact views at 1080p and 4K would require 3,563.29 MiB.

On the simulated 1080p to 4K resize, consuming the old frame releases its lists and cloud scratch. Moving just the targets out of the frame had kept the other Rust fields live until scope exit in the first test. The old camera and packed output still bring the replacement to 3,087.94 MiB. Retiring the output after its last consumer leaves the old camera alive and the replacement fits at 3,024.66 MiB. Failed attempts release their partial reservations. Keep the last completed camera image while waiting for storage, then retry the whole frame. This is a proposed retirement order for integration. These checks model completion with leases and do not time live resizes.

**Verification.** Run `cargo test --locked --release -p bevy_voxel_anim --lib tiles::shared:: -- --nocapture --test-threads=1` for the accounting matrix. The complete release library run passed 158 tests with 93 ignored. Formatting and plugin test compilation passed. Strict plugin Clippy retained the same 42 baseline findings and passed with the four existing categories relaxed for this invocation.

Repeat the six supervised 4A compact cases in size order. All resolved hashes, attempted counts, rejection flags, allocated buffer totals and limits matched `mixed-4da77d0-b`. All processes recovered. Local logs in `target/gpu-benchmark/capacity-75ff8d7-a`, release executable SHA-256 `B62AA04498D65AB9C267BFC9568039BDEC925F3EB278D9B0B80DAB98FB59EE55`. The small pool exercised explicit whole-frame failure followed by a valid replay. The shaded comparison, concurrent views and resize were CPU capacity checks only.

### Deep mesh stacks

**Already verified.** The [eight-key network](#eight-key-sorting-network) handles up to eight contributions per sample. A ninth triggers exact selection over all captured inputs. The trials included 33 coincident panes and recorded a small cross-backend half-precision difference within tolerance. [4A](#4a--serial-mixed-output) verified whole-frame rejection when the mesh pool filled, followed by a valid replay.

**Still open.** Sorting requires complete inputs. If capture runs out of space, rescanning the list cannot recover missing fragments. [Ordinary transparency has no fixed layer limit](../../../crates/bevy_voxel_anim/docs/render-architecture.md#surface-opacity-contract). Explore smaller records, sharing across samples and bounded replay in that order. Retain the 32-byte per-sample reference whenever a candidate loses required information.

### 4C · Compact mesh records

- [x] Reproduce the [overdraw trial](#transparent-mesh-overdraw--5905824-plus-trial) from its recorded hashes and counts. Four layers at 1,024² and 24.9% coverage used 127.5 MiB of a 128 MiB pool. The sparse 512² case fit eight layers. Keep the same guards and sample coverage.
- [x] Compare the 32-byte reference with a 16-byte node containing packed premultiplied RGBA8, float32 depth, a stable tie key and the next link. Keep the cloud winners, 4× MSAA, capture order and sort fixed. The four-layer node payload would fall to 63.75 MiB.
- [x] Check HDR colours, faint alpha, repeated blending, ties and outlines against the linear reference on Vulkan and DX12. Where RGBA8 loses needed range or precision, compare RGBA16F with separate metadata arrays. Report actual stride, padding, side tables, peak bytes and decode time.

#### Record comparison · `2321141` plus trial

**Recommendation for review** — Keep 32-byte per-sample lists as the reference. Carry the 20-byte RGBA16F option into the combined 4D experiment after verifying masks independently. Exclude RGBA8 from general mixed rendering. See [4C.1](#4c1--interleaved-rgba16f) for the follow-up on Vulkan capture cost.

**Method.** The [fixture](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/overdraw/records.rs) shares list heads, output, camera, geometry and eight-key sort. Each arm has its own node allocation and matching [writer](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/write_packed.wgsl) and [reader](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/read_packed.wgsl). All preserve float32 depth bits, a stable 32-bit draw/primitive key and a 32-bit link. Colour is premultiplied once before storage.

| Layout | Bytes per node | Node pool at 1,024² | Including heads and masks |
| --- | ---: | ---: | ---: |
| Float32 reference | 12 metadata + 16 colour + 4 padding | 127.50 MiB | 143.56 MiB |
| RGBA8 | 12 metadata + 4 colour | 63.75 MiB | 79.81 MiB |
| RGBA16F | 12 metadata + 8 colour | 79.69 MiB | 95.75 MiB |

At 4,177,920 nodes the split layout saves **47.81 MiB**. It places tightly packed metadata first and two colour words per node at the end of the same binding. Index by capacity so the colour array stays fixed while nodes are appended. No padding or extra binding. Heads, masks and counter use 16,842,756 bytes in every arm. The comparison holds all three pools simultaneously, so these columns describe individual layouts. Camera, cloud and verification storage are separate.

**Colour and failure handling.** The original 28 scene hashes and attempt counts matched the recorded controls. All 28 RGBA16F scenes were byte-identical to the reference, including cloud outlines. RGBA8 exceeded the linear 0.0005 tolerance in every scene, with a maximum channel error of 0.001953125. Both APIs rejected the whole image for all layouts when one node was missing.

| 256² stress case | RGBA8 worst absolute channel error | RGBA16F worst |
| --- | ---: | ---: |
| HDR red 4 at 50% opacity | 1.00196 | 0 |
| 33 white layers at 0.1% opacity | 0.03248 | 0.000031 |
| 33 coloured layers at 1% opacity | 0.05909 | 0.000062 |
| 33 half-opacity panes at a cloud depth tie | 0.000977 | 0 |

Values rounded up across Vulkan and DX12. These are per-sample errors against the same backend’s blended reference. Weak contributions can round to zero in RGBA8. The tested half-precision cases passed, with no claim of exactness for arbitrary HDR values or stack depths.

**Cost.** Median paired GPU time changes for 20 versus 32 bytes, in µs. Negative saves time. Each cell spans two runs with reversed case, backend and candidate order. The full interval includes capture, mask construction, sort, composition and blending. The resolve column includes fetching and decoding, sorting and compositing. GPU timestamps cannot isolate an unpack instruction.

| Case | Vulkan full | Vulkan resolve | DX12 full | DX12 resolve |
| --- | ---: | ---: | ---: | ---: |
| 512² sparse · 8 layers | −124.1 | −49.1 to −48.3 | −100.6 to −99.7 | −54.9 to −53.3 |
| 512² wide · 4 layers | −94.9 to −94.8 | +14.4 to +14.8 | −19.0 to −18.4 | +39.6 |
| 1,024² sparse · 4 layers | +73.1 to +73.2 | +1.7 to +2.1 | −18.1 to −17.7 | +66.0 to +66.5 |

The largest Vulkan case regressed 9.8%. Capture alone added 70–71 µs. DX12 capture saved 84–85 µs and the full interval fell about 2.1%. A/A paired medians stayed within 1.2 µs. The first wide DX12 run changed baseline speed between candidates. Treat the fast but inaccurate RGBA8 timings as diagnostic only. No end-to-end FPS claim.

**Reproduction.** Build `cargo test --locked --release -p bevy_voxel_anim --lib`. Use the [overdraw supervisor settings](#transparent-mesh-overdraw--5905824-plus-trial) and test suffix `tiles::overdraw::records::packed_nodes`. Run `sparse,256`, `sparse,512`, `wide,512` and `sparse,1024` on Vulkan. Prefix each DX12 label with `parallel-`. For timings omit the pilot, set `RWR_SURFACE_GPU=1` and insert `-cost` or `-desc-cost` before the comma. Measure the deepest stack per case with 12 warmups and 48 alternating pairs. Separate pass timings from the full interval.

Logs under `target/gpu-benchmark/nodes-2321141-{base,a,b,final}`. Base reproduced `layers-5905824-a`. Series a and b used release SHA-256 `ADA0E04AC8C83272AA5AB67716A50031FDF5B29960861EE22208BEAF403FB51E`. After enforcing the stress tolerance, the final executable `599DB394523DE8856D624DD2308AA235753A1A83A8A06C7353A4F1BEDC9BE94D` repeated the format checks and matched all 96 original 32-byte crossing comparisons. All 38 processes recovered. Peak sampled board growth was 1,319 MiB. Formatting, plugin test compilation and the release suite passed (159 passed, 94 ignored). Strict plugin Clippy retained 42 existing findings. Excluding only the four baseline categories for this run passed.

### 4C.1 · Interleaved RGBA16F

- [x] Compare five consecutive words per node against split metadata and colour using the same 20-byte allocation, 4× coverage and eight-key sort with exact fallback.
- [x] Require bit-identical output between the two layouts, including faint alpha and HDR. Repeat capacity failure and historical reference checks on both backends.
- [x] Compare each layout with 32 bytes and directly against the other layout. Check whether the 1,024² Vulkan capture penalty repeats.

#### Layout experiment · `fe66bc1` plus trial

The [shared offsets](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/packed.wgsl) select either a split pool or five consecutive 32-bit words per fragment. The latter puts depth, tie key, link and the two half-colour pairs together. The two shaders reuse the same buffer in successive captures. Both use 79.69 MiB for 4,177,920 nodes, saving 37.5% of the original node payload.

Both layouts produced bit-identical samples in 28 layer cases and eight stress cases across Vulkan and DX12. All ordinary layer cases matched the 32-byte reference exactly. Faint and repeated alpha retained the rounding errors recorded in 4C. Both backends rejected a pool one node short. The prior 4C reference hashes, attempt counts and error measurements matched throughout.

**Paired timings.** Median change in the full GPU interval, in µs. Negative saves time. Series a and b reverse the case, backend and comparison order. Each row uses three separately timed pairings, so the last column cannot be inferred by subtracting the preceding two.

| Case | Backend | Split vs 32 B | Interleaved vs 32 B | Interleaved vs split, shared buffer |
| --- | --- | ---: | ---: | ---: |
| 512² sparse · 8 layers | Vulkan | −123.5 to −123.3 | −78.0 to −76.8 | +45.1 to +46.3 |
| 512² sparse · 8 layers | DX12 | −101.7 to −99.8 | −53.0 to −51.9 | +47.7 to +48.0 |
| 512² wide · 4 layers | Vulkan | −94.5 to −94.0 | −98.8 to −98.1 | −4.3 to −4.1 |
| 512² wide · 4 layers | DX12 | −19.4 to −19.2 | −57.2 to −56.9 | −39.1 to −38.4 |
| 1,024² sparse · 4 layers | Vulkan | +72.6 to +73.3 | −34.4 to −34.1 | −36.4 to −19.6 |
| 1,024² sparse · 4 layers | DX12 | −17.9 to −17.8 | −35.8 to −35.5 | −18.5 to −18.2 |

At 1,024² on Vulkan, the split capture pass again cost 68–71 µs more than the reference. Interleaving saved 20–21 µs in capture and about 13.5 µs in resolve. The full interval went from a 9.7–9.8% penalty to a 4.6% saving against 32 bytes. The shared-buffer comparison was sensitive to which layout ran first in each pair. On DX12, interleaving cost about 41 µs in capture relative to split, then saved 58–59 µs in resolve.

**Allocation control.** Series c and d repeated 1,024² with an extra interleaved buffer used only for a separate pairing. Vulkan favoured interleaving by 23–37 µs with the shared buffer and 176 µs with distinct buffers. The latter difference came mainly from capture. DX12 saved about 18–19 µs either way. Allocation and reuse affect the Vulkan result. These timings cannot distinguish a specific cache or driver mechanism. Use the comparison against 32 bytes for planning. It repeated across all four runs with a 4.4–4.6% Vulkan saving and a 4.2–4.4% DX12 saving. One DX12 A/A run started at a higher absolute time. All paired A/A medians differed by less than 1 µs.

**Recommendation for review.** Start [4D](#4d--coverage-masks-and-depth-reconstruction) with 32 bytes to isolate coverage sharing. Then test interleaved RGBA16F as the compact candidate. It beat 32 bytes in every measured case. Keep split as a control for small, deep stacks where it still won. Recheck after masks change the working set. These fixture timings cover capture through blend only.

**Reproduction.** Follow [4C](#4c--compact-mesh-records) with `packed_nodes`. The `half` and `interleaved` series each use the 32-byte baseline. The `layout` and `separate` series compare split with interleaved directly. Local logs under `target/gpu-benchmark/layout-fe66bc1-{a,b,c,d}`. Release SHA-256 for a/b was `F4215B563B90F89E92A5A93A95D7CD84F8445811E8DB67D6EDD03FBD0D060F0F`. The extra timing control in c/d used `EE9AD3FD745DB2610B76B841B0673E09AF3F2AA5ACAB86ABE56EE1A0E9354E87`. All 24 supervised processes recovered with peak sampled board growth of 1,001 MiB. Formatting, plugin test compilation and release tests passed (159 passed, 94 ignored). Strict plugin Clippy retained the 42 baseline findings and passed with the same four categories excluded.

### 4D · Coverage masks and depth reconstruction

- [x] Run the [2.4 mask checks](#24--coverage-masks) against the original per-sample layout first. Measure how often four samples can share one mesh record. Verify each covered lane appears exactly once at edges and across triangle boundaries.
- [x] Where sample depth differs, run [2.5](#25--reconstructed-depth) separately. Compare reconstructed depths, opaque rejection and tie order per lane. Preserve individual records for unsupported depth or shading.
- [x] Combine successful changes with the 4C layout. Compare node counts, mask and head storage, atomics and GPU time at equal byte budgets. Keep sharing optional if the savings depend on the material or coverage pattern.

**Approved decision** — Retain 20-byte interleaved RGBA16F masks for primitives with constant depth and sample-invariant shading where half precision is acceptable. Preserve hardware per-sample depth for general geometry and individual colours for sample-dependent shading. Keep the 32-byte per-sample oracle. Review material eligibility in 4F. No production routing has changed.

#### 4D.1 · Per-pixel lists with float32 colour

The 32-byte trial replaces padding with four coverage bits and uses one list head per pixel. Each triangle keeps its own key. For every lane the sort follows links through uncovered nodes, skipping their contribution before counting sort keys. Full sample coverage and independent opaque rejection still apply.

Both backends matched the historical controls across 28 layer cases. At 256² we expanded the actual links and compared lane, primitive and float32 depth, including a 33-layer tie stack. A single sparse layer gave 480 single-lane records, 672 pairs, 480 triples and 15,504 full masks. A thin diagonal needed 222 records for 274 samples. Synthetic foliage strips needed 7,200 for 14,336. At 1,024² four layers needed 1,057,536 records for 4,177,920 samples. Centre depth alone misclassified eight samples on the tilted opaque threshold test on **each** backend.

#### 4D.2 · Depth reconstruction rejected for general draws

The [GPU depth probe](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/mask_depth.wgsl) uses centre depth, screen derivatives and the four [sample offsets](../../../crates/bevy_voxel_anim/src/render/surface/tests/transparency.rs). It writes reconstructed depths into diagnostic colour slots. The [host comparison](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/overdraw/mask_depth.rs) checks per-lane identities and ordering against hardware sample interpolation before blending.

- Both backends exactly reproduced the binary X and Y slopes, the opaque threshold that failed with centre depth and the exact-tie fixture.
- With float32 gradients, 625 steep-plane samples and 914 clipped samples differed by one representable depth step. On two nearly coincident planes **439 of 2,048 samples changed order on each backend**. Both planes have the same colour, so a colour hash alone could miss the error.
- An inline float16 pack/unpack gave the same results as float32 on Vulkan. On DX12 the steep-plane error reached 553 steps and the clipped case reached 170. This diagnostic uses no separate gradient buffer. It cannot establish whether the compiler preserved the round trip. Even the full-precision failure rules out this method for general ordering.
- Keep per-sample capture for varying depth, custom depth, depth bias or sample-dependent shading. As a separate colour bound, assigning a distinct colour to each sample ID would force at least 48,144 mismatches in the first 65,280-sample pilot if each record stored one colour. That bound comes from measured mask populations.

#### 4D.3 · Combined compact masks

The [trial](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/overdraw/masks.rs) compares unshared 32-byte nodes, masked 32-byte nodes and [masked 20-byte nodes](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/mask20.wgsl). Store the four coverage bits above the 28-bit one-based link. The test pool is at most 128 MiB, far below the link limit. No side table is needed. Both masked layouts matched each other and the original per-sample results on the flat cases, including the 33-layer fallback. All three rejected a pool one node short.

| Workload | Samples → records | Per-sample 32 B | Masked 32 B | Masked 20 B |
| --- | ---: | ---: | ---: | ---: |
| 512² sparse · 8 layers | 2,088,960 → 535,296 | 67.77 MiB | 17.35 MiB | 11.23 MiB |
| 512² wide · 4 layers | 3,010,560 → 758,400 | 95.89 MiB | 24.16 MiB | 15.48 MiB |
| 1,024² sparse · 4 layers | 4,177,920 → 1,057,536 | 143.56 MiB | 36.34 MiB | 24.23 MiB |

These figures count occupied payload, one counter, heads and tile words. All three draws reused the same node allocation at the original byte budget. At 1,024², heads alone fell from 16 to 4 MiB. Each published record needs one allocation atomic and one head exchange, plus one tile store on the Vulkan marking path. Thus the largest case used 0.506 append atomics per covered sample instead of two, with 0.253 tile stores per sample on Vulkan. DX12 scans heads separately.

**GPU time saved relative to the original per-sample 32-byte control.** Ranges span two release runs with reversed comparison, case and backend order. Each value is a median of 48 alternating pairs after 12 warmups. Whole GPU intervals cover capture, directory, resolve and blend. A/A median differences stayed within 1.7 µs.

| Case | Vulkan masked 32 B | Vulkan masked 20 B | DX12 masked 32 B | DX12 masked 20 B |
| --- | ---: | ---: | ---: | ---: |
| 512² sparse | 26.1% | 48.1–48.4% | 27.8–28.0% | 45.2–45.3% |
| 512² wide | 62.3–62.4% | 72.3–72.4% | 63.8–63.9% | 67.2% |
| 1,024² sparse | 45.4–45.7% | 69.1–69.2% | 39.8–39.9% | 59.3–59.4% |

Directly comparing the two masked formats, packing saved another 27–44% on Vulkan and 10–32% on DX12. The main savings at 1,024² came from resolve. These results apply to synthetic, unlit, constant-depth panes on one RTX 5070 Ti. The thin geometry checks measured coverage only. General materials and viewer frame times remain unmeasured.

**Reproduction** — Use the [4C procedure](#4c--compact-mesh-records) with test suffix `tiles::overdraw::masks::coverage_masks` and the same case names. Local evidence under `target/gpu-benchmark/masks-fe66bc1-{a,b,c,regress}`. Series a isolated 32-byte sharing (release SHA-256 `2ED6D87EF318BF020C1CFDA94645BB156552E37BB0072654B5FCF2F667EB2D39`). Series b and c added the depth diagnostic and compact format (`7069EB4F448F9040ED0F921B2037EB706A2F068A4885B53CF5ABC7B8C7621C01`). Timed counts matched correctness runs. All 38 supervised processes recovered, with peak sampled board growth of 746 MiB. Both original 4C.1 pilots passed and the 96 original crossing hashes matched on the per-sample path. Formatting, plugin test compilation and release tests passed (160 passed, 95 ignored). Strict plugin Clippy retained 42 baseline findings. The same check excluding the four baseline categories passed.

### 4E · Tile batching and exact overflow recovery

Start with the existing per-sample reference. Compare the approved 20-byte masks on eligible draws. Record the distribution of covered lanes per primitive and pixel, peak live bytes and replay frequency. Batching bounds the working set across the view. A deep stack at one sample still needs exact overflow recovery regardless of record size.

**Pilot scope.** Use a 64 × 32 region in the existing 256² two-cloud view, with one scissored tile per batch. Compare 8 × 8 and 16 × 16 tiles at equal node bytes. Reserve a small number of records per head, then let any head borrow from the same tile’s remaining pool. Test exact spill first. If that pool also fills, reject the entire trial frame. Depth-range replay remains a follow-up for recovering those frames.

- [x] Bin mesh primitives and cloud candidates. Resolve disjoint batches of 8 × 8 and 16 × 16 tiles, reusing storage after its last reader finishes. Preserve viewport sample positions across tile boundaries. Eight full layers in one 16 × 16 tile at 4× and 32 bytes per node need 256 KiB before sorting.
- [x] Force one sample beyond capacity with 4, 5, 8, 9 and 33 layers, including coincident panes between fading clouds. Smaller tiles cannot split one sample. Test exact spill or replay in successive depth ranges with a stable tie key. Reject the entire frame if recovery fails.
- [x] Compare identities, order, linear RGBA and resolved hashes against the reference on both backends. Report peak live bytes and total GPU time at equal budgets, including binning, scissored draws, synchronisation and retries.

#### 4E pilot log · `b026a7d` plus trial

The first Vulkan audit read the final node word instead of the preceding status flag. Corrected the audit to verify every tile header and require the first rejection in the tile containing sample (128, 128, 0). Vulkan then passed. Two DX12 runs agreed on the captured mesh identities and depths but disagreed with the reference colour at local lane 832 of the tilted case. The raw overlay matched. Repeating the blend with different directory layouts and sample selection did not fix the cropped comparison.

The revised fixture compares the complete frame, including cloud-only tiles outside the mesh region, and attaches a real hardware resolve target to both arms. The first DX12 run reached the final comparison but exceeded the supervisor’s 15 s progress interval while doing manual readbacks after Bevy stopped updating. Discard that run. The fixture now reports completed GPU readbacks to the guard with the original stall and memory limits.

**Verified on Vulkan and DX12.** The final [tile fixture](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/batch.rs) passed 32 comparisons and 20 forced rejections per backend. All 32 hardware-resolved RGBA16F hashes matched across backends, including seven distinct frames. The raw overlay and individual blended lanes matched the full-view per-sample reference bit for bit. Changing both the coverage extent and resolve target eliminated the cropped discrepancy here. Its precise cause remains open.

- Freeze the two fading clouds once. Bin their projected bounds and both triangles of each pane on the CPU. Use the original viewport with disjoint scissors. Process 32 small tiles or eight large tiles serially in one GPU submission. Finish cloud-only tiles separately and blend once after checking the entire frame.
- Keep one primary slot per sample, or per pixel for masks. A head can borrow any unused spill slot from its tile. Audit the ordered primitive keys and hardware depth bits before reuse. Reverse the submission order and include a tilted pane on the per-sample path only.
- For 4, 5, 8, 9 and 33 coincident fragments at (128, 128), lane zero, set capacity to exactly the primary allocation plus depth minus one. Every stack matched the reference. With one fewer slot the failure flag survived later tiles, all overlay lanes carried the rejection sentinel and both the blended and resolved frame stayed clear. These are controlled reruns with different capacities. No automatic replay was needed or measured.

**Storage.** The six-pane workload produced 37,741 sample records (29,549 spill allocations) or 9,811 eligible masked records (7,763 spills). The respective counts for one through four covered lanes were 341, 70, 340 and 9,060 masked records. The equivalent whole-region payloads were 1,207,712 and 196,220 bytes. Both layouts reserved the same 256 KiB pool to isolate the cost of reuse.

| Tile | Format | Node slots | Heads, counts and status | Tile headers | Peak scratch including 4 KiB directory and pool |
| --- | --- | ---: | ---: | ---: | ---: |
| 8 × 8 | 32 B samples | 8,192 | 2,076 B | 640 B | 268,956 B |
| 16 × 16 | 32 B samples | 8,192 | 8,220 B | 160 B | 274,620 B |
| 8 × 8 | 20 B masks | 13,107 | 540 B | 640 B | 267,420 B |
| 16 × 16 | 20 B masks | 13,107 | 2,076 B | 160 B | 268,476 B |

Add the same 2 MiB overlay per arm. These are logical live buffer sizes for one strategy, excluding camera attachments, frozen inputs, allocator overhead, other comparison arms and verification copies.

#### 4E timing and recommendation

RTX 5070 Ti, driver 617.42, 256², 4× MSAA. Each row shows the two series in order. Reverse the backend and comparison order in the second series. Each comparison had 12 warm-up pairs, then 48 alternating pairs. The A/A control’s median paired GPU change stayed within 0.3%.

| Backend | Format | GPU 8 × 8 → 16 × 16 (µs, medians) | Paired GPU reduction | Serial 8 × 8 → 16 × 16 (µs, medians) |
| --- | --- | --- | --- | --- |
| Vulkan | Samples | 601 → 198 / 596 → 199 | 66.9% / 66.9% | 1,162 → 473 / 1,135 → 477 |
| Vulkan | Masks | 665 → 220 / 664 → 219 | 66.9% / 66.9% | 1,256 → 511 / 1,266 → 513 |
| DX12 | Samples | 457 → 188 / 407 → 174 | 57.9% / 57.1% | 1,498 → 791 / 1,304 → 612 |
| DX12 | Masks | 370 → 134 / 371 → 135 | 63.8% / 64.0% | 1,234 → 564 / 1,349 → 641 |

GPU timestamps cover scratch clears, header copies, scissored draws, per-tile resolve, cloud completion, validation, blend and hardware resolve. Serial time also includes CPU binning and resource setup (median 33–38 µs Vulkan, 77–92 µs DX12 for these pairs), encoding, submission, waiting and reading timestamps and status. No timed frame needed a retry. These are fixture costs with the cloud gather frozen. There is no timing comparison against an unbatched renderer here.

**Separate layout comparison at 16 × 16.** On DX12 the masks reduced paired GPU time by 23.1% and 23.5%. On Vulkan they increased it by 11.6% and 11.1%. Both used the same allocation. Fewer records do not guarantee a faster resolve.

**Approved baseline.** Keep 16 × 16 with shared spill as the experimental baseline. It won every paired tile comparison, reducing 32 scissored passes to eight for this workload. Keep hardware samples as the common reference and masks as an eligible option. Defer four-depth packing until a real sloped mesh workload demonstrates pressure. Before scaling to whole views, compare several disjoint tiles per pass and preserve the frame rejection guard. A single exceptionally deep sample can still exhaust the entire pool. Exact depth-range replay remains open.

**Reproduction.** Follow [4C’s supervised procedure](#4c--compact-mesh-records) with suffix `tiles::batch::tile_batches`, `RWR_CAMERA_HDR=1` and the 4,096 / 1,024 / 2,048 MiB guards. Run `batch,256` first, then `batch-cost,256` and `batch-desc-cost,256` with `RWR_SURFACE_GPU=1` for timings only. Prefix DX12 cases with `parallel-`. Accepted series under `target/gpu-benchmark/batch-b026a7d-{i,j,k}` used release SHA-256 `EB091CB2AFBFEEC46FA8538708A609EE4805EAB582C77D1E3A2F4FAFC92920BA`. All six recovered. Peak sampled board growth was 230 MiB. The flat resolved BLAKE3 was `5c34dcf5883d7dea4f5d1263887b23397abc9d970a19a24b12ce74df6aa4c0bf`. Workspace formatting, plugin test compilation and release tests passed (161 passed, 96 ignored). Strict plugin Clippy retained 42 baseline findings and passed with the same four categories excluded.

#### Optional follow-up · Four exact depths

Review after 4E if varying-depth geometry with sample-invariant shading still drives storage or replay cost. Keep this independent of 4F. A sloping pane can share one colour while retaining the original hardware depth at each covered lane. This avoids the [reconstruction errors](#4d2--depth-reconstruction-rejected-for-general-draws).

- [ ] Prototype a 32-byte record at 4× MSAA with four float32 depths (16 B), premultiplied RGBA16F (8 B), a stable draw/primitive key (4 B) and a link with four coverage bits (4 B). Group only the same pixel, draw, primitive and layer. Keep separate records for different shading, overlapping primitives and layers. Verify lane ownership, opaque rejection and order against the oracle, especially the 439 near-tie failures.
- [ ] Compare coordinated sample-frequency writes with a tile-local compute pass that groups captured samples. Include reservation, synchronisation, scratch space, reads and writes in peak memory and GPU time. Post-capture grouping still needs space for the originals until their last reader finishes.
- [ ] At one, two, three and four covered lanes, compact per-sample payloads cost 20, 40, 60 and 80 B respectively. The shared record costs 32 B throughout. At full coverage it saves 60% against compact samples and 75% against the 128 B oracle. Single-lane edges cost 12 B more than compact samples. Compare measured distributions and total cost before adopting another format.

### 4F · Bevy mesh integration

**Scope.** Keep this as a supervised offscreen integration test. Use an explicit participant layer for flat unlit meshes and one selected camera. Exercise the same 16 × 16 pool and shared spill inside Bevy’s camera schedule. Keep the ordinary path for controls and leave production defaults unchanged.

- [x] Route participating unlit `StandardMaterial` meshes through the shared compositor under the [approved contract](#approved-contract-at-checkpoint-a). Capture each fragment once. Keep the ordinary Bevy path as a control and retain cloud-only rendering when no mesh participates.
- [x] Repeat [Plan 35’s intersection test](../archive/plan_00035_surface_storage.md#5c-results) at 256² and 4× MSAA. Sample the centre row at x = 102, 128 and 154 with the tilted wall in front of, between and behind the two fading arms. Reverse the camera and repeat on Vulkan and DX12. Require **12/12 transparent probes** and retain **12/12 opaque controls**. The old diagnostic expected 4/12 transparent probes. The [96 synthetic comparisons](#submission-order-and-cloud-rasters) verified ordering in isolation.
- [x] Check per-sample edges, moving intersections, opaque blockers, outlines, zero-alpha winners and the 32-cloud stack. Exercise material hot reload, multiple cameras, captures and live resize. Verify the [4B retirement order](#4b--mixed-view-capacity) against GPU completion and check that failed frames never publish partial results.

#### 4F results · `bc620d0` plus trial

**Routing.** The [test pass](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/batch/live.rs) runs after the main pass and before early post-processing. An explicit layer excludes participating triangles from the selected camera’s ordinary transparent draw. A second camera can still render the same material normally. The trial reads CPU-resident positions, indices, global transforms and material assets each extraction. Stable draw ordinals and index order define the tie key. Hardware clips each triangle, determines facing and interpolates depth at the sample. Read the chosen view’s opaque depth, gather independent cloud winners, merge and blend onto the existing multisampled colour attachment. Removing the participants and retiring the mixed resources reproduced the original cloud-only capture.

**Verification.** Both Vulkan and DX12 reproduced the ordinary Bevy control (4/12 transparent probes across the two APIs, 12/12 opaque). With the shared compositor, all 12 transparent and 12 opaque probes matched. All 96 individual lanes matched the independent reference exactly before blending. Camera screenshots passed the existing tolerance of two 8-bit channel values.

| Exercise | Result on each backend |
| --- | --- |
| Motion and outlines | Compared a pane in front of, between and behind two arms against dense cloud winners including 24,789 outline samples. All 786,124 tested lanes agreed within 0.0005. Omitted 308 lanes within 0.01 px of an analytical edge. A separate subpixel boundary test matched the four expected lanes and the resolved pixel. |
| Live material changes | Changed the same asset’s colour and front/back culling. Zero-opacity cloud winners left only the glass. Moving a black opaque wall from in front of white glass to behind it correctly blocked both producers and then only the clouds. |
| Camera isolation and rejection | A second camera drew the glass through Bevy. Two coincident participants and no spill slots rejected every lane in the mixed view. The rest of the scene stayed intact. Restoring the original inputs and pool recovered a byte-identical capture. |
| Resize and retirement | Kept the mixed pass active through 256² → 320² → 256². Checked every completed update, retained the old image through replacement, retired lists and cloud scratch before output and reproduced the original screenshot. |
| Deep stack | A mesh in front of 32 overlapping clouds at 1/32 opacity gave alpha 0.81884766 at all four centre samples, within 0.0005 of the analytical value. The exact sorting fallback retained draw 32. |

**Resize finding.** Series c caught a 256² extracted viewport when the requested image was already 320². The supervisor reported a failed case and successful recovery. Size the scratch buffers from the extracted viewport after Bevy prepares the view. The serial harness drains all work from the preceding frame before this happens. A pipelined host would still need completion tracking.

**Limits for 4G.** This is a strict test of one opted-in 4× RGBA16F camera and an ordinary second camera. The fixture explicitly switches back to cloud-only rendering. Hot reload exercises live asset edits in memory. Captures use Bevy screenshots. File watching, user-facing F12 and CLI export remain outside this trial. The mixed path uses 32-byte hardware samples and one point page. It reserves full-view cloud rectangles, dispatches every 16 × 16 tile and caps test dimensions at 512 px per axis. Restore sparse projected bounds and qualify memory before increasing that limit. Avoid extrapolating these results to 4K. Production defaults are unchanged.

**Reproduction.** Use the [benchmark skill](../../skills/benchmark-lab-bench/SKILL.md) with the 4E release command, HDR setting and memory guards. Run the following exact test suffixes under `render::surface::tests::overlap::visible::review::sparse_trial::integration::` on both backends. The [camera checks](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/batch/live/checks.rs) are ignored in the ordinary suite.

| Test suffix | Supervised case |
| --- | --- |
| `capture::resolve::tiles::batch::live::checks::intersecting_material` | `live-wall` |
| `capture::resolve::tiles::batch::live::checks::changing_scene` | `live-changes` |
| `capture::resolve::tiles::batch::live::checks::mesh_in_deep_stack` | `live-stack` |
| `intersecting_mesh` | `wall-blend` and `wall-opaque` |
| `capture::resolve::tiles::batch::tile_batches` | `batch,256` on Vulkan and `parallel-batch,256` on DX12 |

Series `target/gpu-benchmark/live-bc620d0-d` used SHA-256 `BF19A51F24DD7840724F34F096A5AB35736E76BB832C2F985614D9401508BB9B`. All 12 supervised runs passed and recovered. Peak sampled board growth was 449 MiB. All 64 batch results matched 4E series i, including identities checked against the reference, spill counts and resolved hashes. Both backends agreed on the following BLAKE3 screenshot hashes.

| Capture | BLAKE3 |
| --- | --- |
| Mixed scene and resize round trip | `a1969f546e17edbff89f2583d513b710e12142c725979a77fe102589a80c8469` |
| 32 clouds and glass | `22c633ef4bfe3479b981aa5d217458732139812f964b9e68a2d9fa3d901bdb9c` |

After extracting the resize assertions into a helper, series `live-bc620d0-e` repeated `live-changes` on both backends with SHA-256 `0475A0ED867E0C44E40BE71CB276A4BD4AAB98C75F4E9A697069DA29309A12ED`. Both reproduced the mixed hash and recovered. Workspace formatting, plugin test compilation and release tests passed (163 passed, 99 ignored). Strict plugin Clippy retained the 42 existing findings and passed with only the four baseline categories excluded.

### 4G · Performance and regression checks

- [x] Recheck the 4F changes and deep-stack screenshot hashes on both backends before changing the fixture. All four matched at `3f921cf` and recovered under supervision.
- [x] Qualify all four small and 1080p scenes on Vulkan and DX12. The only differing hashes at either size were the twelve-pane stacks. Confirm the two-level tolerance on every pixel before proceeding to 4K.
- [x] Follow the [benchmark skill](../../skills/benchmark-lab-bench/SKILL.md). Compare capture hashes first. Start small and qualify 1080p before 4K on both backends. Include the disabled path, cloud-only views, mixed intersections and deep stacks.
- [x] Measure release GPU passes, serial latency and peak storage separately. Keep verification staging out of playback costs. Compare against the 4A and 4B budgets and record any backend differences, regressions or unsupported combinations.

#### 4G method

Use the [supervised offscreen fixture](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/batch/live/cost.rs) with a fixed 4× RGBA16F camera and two stationary red and blue arms over green. Check the resolved centre against linear composition and compare whole screenshot hashes across APIs. Use 256², 1920 × 1080 and 3840 × 2160 in order.

| Case | What the test includes |
| --- | --- |
| Disabled | Ordinary High opaque arms and Bevy’s transparent pane. No mixed resources. |
| Clouds | Two half-opacity arms using the existing 16-byte shaded cloud-only control and full scan. |
| Mixed | Two half-opacity arms, compact 8-byte cloud winners and one sloping black pane at half opacity. |
| Deep | The same compact clouds with twelve half-opacity panes between them. A six-pixel-wide strip exercises the exact fallback beyond eight keys without overflowing a tile. |

Use projected 8 × 8 cloud tile bounds and a reusable 256 KiB mesh pool. Replay 16 × 16 bins touched by triangle bounds. With 32 clouds, retain the full batch directory because the mesh flag shares the last cloud bit. Clip partial edge bins and validate the frame with a 2D dispatch and four samples. The static bounds are specific to this test. A moving scene must refresh them.

#### 4G results · `3f921cf` plus trial

**Image checks.** Both 4F hashes matched before and after the changes. All 24 centre checks passed. Of the 12 Vulkan/DX12 image pairs, six matched byte for byte. Replay of the six differing pairs reproduced each backend’s original hash. Across every replay only the green channel differed, within the existing tolerance of two 8-bit levels. Keep [separate backend hashes and timing summaries](../ref/plan_00037_4g.csv).

| Differing pixels · maximum channel difference | Disabled | Clouds | Mixed | Deep |
| --- | ---: | ---: | ---: | ---: |
| 256² | 0 | 0 | 0 | 120 · 2 |
| 1080p | 0 | 0 | 0 | 516 · 2 |
| 4K | 13 · 1 | 12 · 1 | 12 · 1 | 1,053 · 2 |

Eleven of the twelve mixed differences at 4K coincide with cloud-only differences. The deep centre over green was RGBA8 (188, 0, 0, 255) on Vulkan and (188, 2, 0, 255) on DX12 at each size. This is consistent with a small residual background contribution near opaque alpha. These captures do not establish the rounding stage. No tolerance change.

**Release measurements in ms.** RTX 5070 Ti, driver 617.42. Separate supervised processes for screenshots, GPU diagnostics and serial wall time. Twelve warm-up updates after installing the route, then 60 measured frames. GPU is the median of per-frame sums of named passes. It includes ordinary opaque rendering and either High compaction and ordinary glass, or cloud raster, gather, composition and blend. The inner column isolates ordinary glass, full rectangle scan or mixed batches respectively. Mixed batches include the output clear, tile replay, remaining cloud tiles and validity check. Serial is the median / p95 for a complete synchronised update without diagnostics. Neither measure predicts interactive FPS.

| Size | Scene | Vulkan GPU | Inner | Serial | DX12 GPU | Inner | Serial |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 256² | Disabled | 0.282 | 0.002 | 1.145 / 1.506 | 0.353 | 0.003 | 1.821 / 4.681 |
| 256² | Clouds | 0.046 | 0.013 | 0.859 / 1.109 | 0.039 | 0.012 | 1.105 / 2.066 |
| 256² | Mixed | 0.125 | 0.095 | 1.029 / 1.566 | 0.097 | 0.066 | 1.631 / 4.327 |
| 256² | Deep | 0.281 | 0.251 | 1.224 / 1.528 | 0.236 | 0.205 | 1.807 / 4.482 |
| 1080p | Disabled | 0.042 | 0.002 | 0.945 / 1.400 | 0.073 | 0.004 | 2.792 / 4.204 |
| 1080p | Clouds | 0.346 | 0.196 | 1.196 / 1.614 | 1.874 | 1.305 | 3.157 / 3.803 |
| 1080p | Mixed | 0.723 | 0.631 | 1.985 / 2.385 | 0.613 | 0.518 | 2.396 / 2.778 |
| 1080p | Deep | 0.925 | 0.831 | 2.318 / 2.788 | 0.930 | 0.835 | 2.741 / 3.484 |
| 4K | Disabled | 0.158 | 0.003 | 1.341 / 1.735 | 0.232 | 0.005 | 2.073 / 2.642 |
| 4K | Clouds | 4.090 | 3.170 | 5.419 / 5.947 | 4.611 | 3.188 | 6.189 / 6.878 |
| 4K | Mixed | 3.297 | 2.982 | 6.373 / 6.791 | 2.563 | 2.263 | 6.583 / 7.819 |
| 4K | Deep | 2.514 | 2.201 | 5.345 / 5.799 | 2.778 | 2.406 | 6.069 / 7.176 |

- At 4K the sloping pane touched 65 bins and the twelve-pane strip touched 22. The strip was faster on Vulkan despite more layers. Measure bin count and depth together. Neither case establishes throughput for full-screen glass.
- The 1080p cloud-only control repeated at 0.346 ms Vulkan and 1.865 ms DX12. Its first DX12 run spent 1.305 ms scanning and 0.536 ms blending, versus 0.196 and 0.105 ms on Vulkan. Investigate that full scan separately. The cloud format, dispatch and coverage differ between controls. Subtracting these timings would misstate the cost of adding a mesh.
- At 4K mixed GPU sums beat the cloud-only full scan on both APIs while serial latency increased. The CPU tests every triangle bound against all 32,400 screen tiles at 4K before discarding empty bins. Measure projection and binning, buffer preparation, command recording and GPU waits separately. Compare visiting just the tile range of each projected triangle against this baseline. The timing gap alone cannot identify a CPU bottleneck.

**Storage in MiB.** Charge two full clouds with the [4B planner](#4b--mixed-view-capacity) before allocating projected winners. For the projected estimate substitute actual winner and directory sizes, retaining conservative camera and other scratch charges. Exclude screenshot readback from timings. Allocator ranges are synchronised serial readings across both backends, including other renderer allocations. They are separate from the shared account and from sampled whole-board peaks.

| View | Full cloud reservation · mixed | Projected mixed | Mesh-specific | Projected cloud-only | Allocator · disabled / mixed |
| --- | ---: | ---: | ---: | ---: | --- |
| 256² | 13.78 | 9.85 | 0.26 | 9.67 | 52.6–74.1 / 56.9–82.2 |
| 1080p | 428.15 | 302.16 | 0.38 | 302.60 | 216.7–227.5 / 314.2–325.4 |
| 4K | 1,711.82 | 1,207.60 | 0.75 | 1,209.86 | 715.7–728.1 / 1,101.5–1,112.4 |

The 4A full mesh layer with two fully reserved compact clouds cost 712.66 MiB at 1080p and 2,850.63 MiB at 4K. The corresponding 4G reservations fit the 3,072 MiB cap with a reusable list pool. The projected 4K mixed winner buffer was 3.02 MiB. Camera, atlas and output still scale with resolution. Peak sampled whole-board growth was 1,257 MiB in timings and 1,474 MiB in verification. Sampling includes unrelated activity and can miss short peaks.

**Reproduction.** Build `cargo test --locked --release -p bevy_voxel_anim --lib`. Use the [4C supervisor procedure](#4c--compact-mesh-records) with test suffix `tiles::batch::live::cost::qualify`, `RWR_CAMERA_HDR=1`, 4,096 MiB peak, 1,024 MiB resize and 2,048 MiB reserve. On each API use `{disabled|clouds|mixed|deep}-{256|1080|2160}-{check|gpu|serial}`. Set `RWR_SURFACE_GPU=1` only for GPU timings. For a differing hash replay the check with `RWR_SURFACE_DUMP=1` and compare the two row-major RGBA8 files in the case directories.

Local series under `target/gpu-benchmark/qualify-3f921cf-*`. Series c supplied small cases (SHA-256 `B463AA9BC36A620F39162B35EB6E8354A765D70D81229CEAE138597397EC4459`). Series d added the ordinary transparent timing span, superseded the two small disabled GPU readings and covered 1080p and 4K. Series d, diff and repeat used `645ED8550E5E7996429916AE8A99A138EE5F093754CF85E29ED47C8B5D7DA326`. All 106 processes recovered. Two early fixture assertions stopped before timing. Wait for character transforms and account for the slot directory separately. All 72 selected runs passed, with 60 fresh frames per GPU run. Formatting, plugin test compilation and release tests passed (163 passed, 100 ignored). Strict Clippy retained the 42 existing findings. It passed with the four baseline categories relaxed.

**Approved at Checkpoint D.** Keep an explicit experimental opt-in per view and participant. Limit it to verified untextured, unlit, constant-colour alpha-blended triangles at 4× RGBA16F with hardware sample depth. Keep ordinary Bevy for disabled views and cloud-only rendering when no mesh participates. On unsupported materials or overflow reject the whole mixed result. A host may explicitly retry or accept ordinary blending with degraded intersection order (4/12 probes in 4F). No automatic production fallback or public API is implemented here. Keep full-view glass, arbitrary materials and dynamic bounds outside this qualification.

**Checkpoint D** — Report supported materials, unsupported combinations, fallback quality and costs to Plans 25 and 27. Decide on an opt-in capability before changing any production defaults.

### 4H · CPU binning and persistent uploads

- [x] **A · Triangle-driven bins.** Visit only the clipped tile range of each projected triangle. Preserve draw order, conservative eye-plane handling, partial tiles and the 32-cloud path. Compare with 4G’s full scan.
- [x] **B · Persistent uploads.** Reuse per-view mesh buffers, skip identical data and test replacement, motion, edits, rejection and resize. Compare A+B against A alone.
- [x] Compare the [4G hashes](../ref/plan_00037_4g.csv) before supervised timings. Both variants matched 24/24 backend-specific images across 256², 1080p and 4K. The rebuilt 4K control matched 4/4. The four 4F motion, resize and deep-stack captures matched with reuse enabled.
- [x] Separate CPU preparation and command encoding from GPU passes and serial latency. Keep [GPU binning and indirect dispatch](plan_00025_compute_rasterisation.md#94--investigate-overlapping-transparency) for the unified compute rasteriser.

**Implementation.** [Binning](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/surface/tests/oit/live.rs) clips triangle bounds, rounds outwards and visits a half-open tile range. A row-major map retains primitive order within each tile. The 32-cloud case keeps the full scan for the shared flag bit. If every triangle misses the viewport, one empty header initialises validation without claiming any cloud pixels.

[Persistent uploads](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/batch/live/uploads.rs) keep exact byte copies of the projected triangles, headers and blend directory per view. Skip matching inputs, write changed data of the same length and replace the binding when its size changes. The camera owns the cache and retires it on resize. This trades a CPU copy and byte comparisons for fewer allocations. Cloud jobs, uniforms and bind groups remain outside the cache. The test drains every frame. Revisit lifetime management for overlapping frames.

#### 4H results · `d5d6c82` plus trial

**Approved decision.** Use A as the performance reference for Stage 5. Keep B selectable in the test harness for further comparisons. A shortened all eight paired serial runs. With B, skipping unchanged uploads worked but only three of eight runs improved. Measure a moving camera and larger mesh coverage before choosing a persistent upload policy. No production changes.

**4K serial frames in ms.** Each cell gives the median of two run medians / median of two run p95s. A/A is the absolute difference between two additional full-scan medians. Changes are the median of paired differences and percentages. The last fraction counts faster pairs. Two pairs per case give directional evidence only.

| Scene | API | A/A | Scan | A | A+B | A vs scan | A+B vs A |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Crossing | Vulkan | 0.040 | 6.532 / 7.368 | 5.808 / 6.453 | 5.909 / 6.665 | −0.725 (−11.0%, 2/2) | +0.102 (+1.8%, 1/2) |
| Crossing | DX12 | 0.079 | 6.676 / 7.218 | 6.245 / 7.158 | 5.917 / 6.774 | −0.431 (−6.5%, 2/2) | −0.328 (−5.1%, 2/2) |
| Deep | Vulkan | 0.080 | 5.439 / 6.295 | 4.213 / 4.776 | 4.258 / 4.860 | −1.226 (−22.5%, 2/2) | +0.045 (+1.1%, 0/2) |
| Deep | DX12 | 0.246 | 6.150 / 6.881 | 4.919 / 5.723 | 4.968 / 5.666 | −1.231 (−20.0%, 2/2) | +0.049 (+1.0%, 0/2) |

**Separate profiling runs.** Each triplet gives scan / A / A+B medians in ms. Projection includes binning. Binding includes header and directory preparation, cloud inputs and bind groups. Encoding covers batch commands. CPU intervals exclude the common cloud gather, extraction, final blend and GPU waits. GPU sums follow 4G. Do not infer CPU time by subtraction.

| Scene | API | CPU projection | CPU binding | CPU encoding | GPU sum |
| --- | --- | --- | --- | --- | --- |
| Crossing | Vulkan | 0.484 / 0.008 / 0.008 | 0.072 / 0.084 / 0.078 | 0.052 / 0.051 / 0.052 | 3.310 / 3.296 / 3.297 |
| Crossing | DX12 | 0.495 / 0.008 / 0.009 | 0.091 / 0.098 / 0.099 | 0.052 / 0.049 / 0.049 | 2.559 / 2.559 / 2.887 |
| Deep | Vulkan | 1.048 / 0.010 / 0.011 | 0.072 / 0.082 / 0.092 | 0.024 / 0.026 / 0.027 | 2.511 / 2.514 / 2.515 |
| Deep | DX12 | 1.062 / 0.010 / 0.010 | 0.093 / 0.093 / 0.104 | 0.025 / 0.025 / 0.025 | 2.482 / 2.482 / 2.479 |

- B reduced geometry preparation from 3.0–10.9 µs with A to 0.5–0.8 µs. Each of the three buffers allocated once and skipped unchanged frames in the fixed trials. B still constructs and compares the 518,400-byte blend directory at 4K. Motion and resize checks verified updates and replacement separately.
- The DX12 crossing GPU increase repeated in one of two additional comparisons. A versus A+B measured 2.559 versus 2.884 ms and 2.563 versus 2.562 ms. The mechanism remains open. Separate serial runs favoured B on that one workload.
- These fixtures cover just 65 or 22 of 32,400 possible mesh tiles. Measure dense coverage and high triangle counts separately. The sparse map has an insertion cost and retains a draw ID for each overlap.

**Reproduction.** Follow 4G with `RWR_MESH_PATH=scan`, `bins` (A, experimental test default after approval) or `reuse` (A+B). Run `live-changes` and `live-stack` with reuse. Compare `mixed` and `deep` checks against each API’s saved hashes through 4K. For 4K, time 60 frames per process. After the A/A controls, run scan → bins → reuse, then reverse. Use separate `-gpu` processes for CPU spans and GPU passes. Local evidence under `target/gpu-benchmark/mesh-d5d6c82-*`. Release SHA-256 `A46B8C128F566813FADA4115DDE2ED193B9525EC21D8F4A1360EFC2F496F5558`. All 80 final processes and four preliminary smoke tests recovered. Peak board growth was 1,475 MiB during checks and 1,258 MiB during measurements under the 4G guards. Formatting, test compilation and release tests passed (164 passed, 100 ignored). Strict Clippy retained the same 42 existing findings and passed with the four baseline categories excluded.

After approval, unset `RWR_MESH_PATH` and repeat `mixed-256-check` on Vulkan and `deep-256-check` on DX12. Both reported `Bins`, matched their 4G hashes and recovered. The updated release suite passed (164 passed, 100 ignored).

## Stage 5 — Reusable Bevy plugin and upstream review

Build `crates/bevy_msaa_oit` alongside `bevy_voxel_anim` as a private workspace crate. Prove that an ordinary Bevy application can use it for transparent meshes alone. Then connect the voxel trial without expanding its compact winners into another fragment buffer.

**Agreed direction · B → C.** Start with shader specialisation (B). Once mesh-only and mixed views work, use the two implementations to identify the smallest useful fragment provider interface (C). These letters describe integration choices. Keep [4H’s triangle-driven binning](#4h-results--d5d6c82-plus-trial) as the performance reference and buffer reuse opt-in.

```mermaid
flowchart LR
    Example[Standalone Bevy example] --> OIT[bevy_msaa_oit]
    Trial[Mixed transparency trial] --> OIT
    Trial --> Voxel[bevy_voxel_anim]
    Voxel -->|Independent compact winners| Adapter[Voxel integration]
    Adapter -->|Shader and per-view bindings| OIT
    OIT -->|Ordered samples| View[Bevy camera colour and resolve]
```

The arrows show data flow and use. The voxel integration depends on the compositor. The compositor must build without the voxel crate, RWR assets, viewer or benchmark harness. [Plan 27’s point-cloud extraction](../plan_00027_point_cloud_render_strategies.md#stage-5--decide-whether-to-extract-a-crate) remains a separate decision.

### 5A · Establish the sibling crate

- [x] Add `crates/bevy_msaa_oit` to the [workspace](../../../Cargo.toml) with `publish = false`, workspace lints, minimal Bevy features and typed errors. Keep windowing and test helpers in example or development dependencies where possible.
- [x] Inventory the [live pass](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/batch/live.rs) and [mixed bindings](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve.rs). Keep the Stage 4 harness runnable as an independent reference.
- [x] Define the initial `MsaaOitPlugin`, per-camera `MsaaOit` settings and `MsaaOitParticipant` marker. Specify who selects the route, owns each allocation and reports an unsupported view. Leave production plugin registration unchanged.
- [x] Check the isolated package with `cargo check --locked -p bevy_msaa_oit --all-targets` and inspect `cargo tree --locked -p bevy_msaa_oit`. Confirm there is no dependency in either direction between the two libraries at this stage.

#### 5A results

**Base `a3474e4` plus the 5A changes.** The [private crate](../../../crates/bevy_msaa_oit/src/lib.rs) validates requests in `PostUpdate`. The host adds `MsaaOitPlugin` once, `MsaaOit` to each participating 3D camera and `MsaaOitParticipant` to selected meshes. The single setting, `fragment_pool_bytes`, defaults to the trial’s 256 KiB. The 32 KiB minimum reserves one 32-byte record per sample in a 16 × 16 tile at 4× MSAA. Additional capacity is shared spill space. Heads, output and camera attachments are separate.

`MsaaOitDiagnostics::camera(entity)` returns `None` without a request, a typed `MsaaOitError` for invalid settings or success for a valid request. Success covers camera configuration only. The plugin leaves the camera unchanged, allocates no GPU resources and redirects no draws. Production registration and the Stage 4 reference are unchanged.

| Owner | What the trial does and what to carry forward |
| --- | --- |
| Host and Bevy | The host selects cameras and participants. Bevy owns scene colour, depth and the final resolve. The live fixture explicitly requests sampleable depth. In 5B arrange `TEXTURE_BINDING` before depth preparation and check the actual 4× RGBA16F attachments. |
| Compositor in 5B | Replace the fixture’s layer isolation with a decision per view before transparent draws are queued. Validate materials, device limits and pipeline readiness. Route a participant once, preserve ordinary draws in other views and report whole-view failures to the host. Never publish a partial result on overflow. |
| Compositor storage in 5B | Own extracted triangles, projected bins, tile directory, heads, fragment pool, spill accounting and ordered output. Blend into Bevy’s multisampled colour before resolve. Resize or retire scratch only when prior use is complete. |
| Voxel integration in 5C | The trial’s `MixedInputs::bind` requires cloud draws on one point page. Keep points (2), posed centres (3), cloud jobs (9), tile slots (11) and compact winners (13) on the voxel side. The mesh-only variant needs depth, nodes, output, heads and region parameters without placeholder cloud buffers. |

**Checks.** `cargo tree --locked -p` for each library confirmed independence in both directions. The new crate depends directly on Bevy with `bevy_render` and on `thiserror`. Bevy brings in window types transitively, without Winit. The isolated all-target check, strict all-target Clippy, rustdoc and `cargo fmt --all --check` passed. `cargo test --locked -p bevy_msaa_oit` passed [three integration tests](../../../crates/bevy_msaa_oit/tests/camera.rs) and one doctest without a render sub-app. `cargo check --locked -p bevy_voxel_anim --tests` compiled the reference harness. GPU verification starts in 5B.

**Review before 5B.** Agree the crate boundary and smallest camera and participant API before moving the renderer.

### 5B · Prove mesh-only rendering

- [x] Build a standalone Bevy example with two intersecting translucent panes, an opaque blocker and an ordinary camera control. Start with the [approved 4× RGBA16F contract](#approved-contract-at-checkpoint-a), untextured unlit `StandardMaterial`, constant colour and `AlphaMode::Blend`.
- [x] Give the plugin ownership of mesh extraction, triangle-driven bins, hardware sample capture, scratch storage, ordering and final blend. Preserve 16 × 16 batches, shared spill storage, the eight-key fast path and exact processing of deeper stacks.
- [x] Route participating draws once per opted-in camera. Read opaque depth, blend premultiplied linear samples before resolve and leave UI and other cameras alone. Reject unsupported participants before redirecting draws.
- [x] Reverse draw order and camera direction. Verify crossing colours, equal-depth ties, double-sided culling, transparent backgrounds, a stack deeper than eight and complete rejection on overflow.

**Acceptance.** Run the example independently. Inspect the mesh-only shader and bindings for zero cloud jobs, point buffers, skinning resources or placeholder winners. A disabled camera allocates no OIT scratch.

#### 5B results

**Base `3383e33` plus 5B.** The [standalone example](../../../crates/bevy_msaa_oit/examples/crossing.rs) renders the same meshes through two 128 × 128 headless cameras. One requests OIT and the other uses ordinary Bevy transparency. Both use 4× MSAA and RGBA16F internally. The [mesh shader](../../../crates/bevy_msaa_oit/src/mesh.wgsl) reads triangles and opaque scene depth, with tile heads, fragment records and packed output. It needs no point pages, skinning, jobs or dummy winners. The normal dependency tree excludes the voxel plugin, RWR, Winit and the benchmark harness. Only the example uses the development dependency on `gpu_benchmark`.

**Routing refinement.** Bevy 0.20.1 retains `Transparent3d` entries between frames. The [plugin](../../../crates/bevy_msaa_oit/src/render.rs) requests sampleable depth on the extracted camera, then validates the actual attachments, visible meshes and queued entries after resource preparation. Before batching, it takes the participating entries out of that view’s sorted phase. It restores them after rendering. This preserves Bevy’s visibility decisions and makes opt-out work on stationary meshes. Cameras without requests skip OIT scratch allocation. The overlay runs after the main pass and before post-processing. The example has no UI.

**Ordering and failure.** Triangle bounds populate [16 × 16 bins](../../../crates/bevy_msaa_oit/src/geometry.rs). Each tile shares one [pool](../../../crates/bevy_msaa_oit/src/gpu.rs) with one reserved slot per sample and shared spill capacity. The eight-key sorting network uses stable entity and primitive order for ties. A ninth contribution restarts exact selection from the original list. Unsupported participants leave the entire view on Bevy’s ordinary path. Pool exhaustion suppresses the complete participant overlay on the GPU. `MsaaOitDiagnostics::rendered` reports completed attempts asynchronously, separate from camera configuration. The verification host explicitly retried with a larger pool.

| Supervised release run · RTX 5070 Ti | Completed frames | Peak board growth over idle | Outcome |
| --- | ---: | ---: | --- |
| Vulkan · `oit5b-vulkan-20261222-044813` | 126 | 218 MiB | Passed and recovered |
| DX12 · `oit5b-dx12-20261222-044832` | 126 | 192 MiB | Passed and recovered |

Both runs verified crossing colours and transparent alpha, the opaque blocker, reversed camera and pane creation order, back-face culling, exact depth ties, eight and ten layers, unsupported participant fallback, 32 KiB pool rejection and 512 KiB recovery. Pixel probes allow two byte values per channel. Disabling and re-enabling OIT reproduced the ordinary and OIT images byte for byte on the same backend. The earlier Vulkan pilot `oit5b-vulkan-20261222-044513` reported frames after its final boundary and was excluded. Both accepted runs took their final readings after the image checks.

**Reproduce.** Build `cargo build --locked --release -p bevy_msaa_oit --example crossing`. Run `target/release/examples/crossing.exe` through the [single-process supervisor](../../skills/benchmark-lab-bench/SKILL.md#register-a-new-workload) with case `oit5b-crossing`, each backend separately, peak 3,072 MiB, resize 256 MiB, reserve 2,048 MiB and deadline 180 s. Local results are under `target/gpu-benchmark/`. Executable SHA-256 `8C04533109E4762A2710E95B6360B8A95D1F234CCDF352F4B8A90D0C0CE00DE1`. Workspace formatting and locked all-target check passed. Isolated release library check, strict all-target Clippy, rustdoc and seven tests including the doctest passed.

**Limits.** This proof covers full-target cameras and CPU-readable, untextured, unlit triangle meshes. For now it rebuilds scratch per participating view and reads back a four-byte status word. Large targets can exceed a single storage binding and return `Capacity`. Mixed clouds, performance qualification and production registration remain outside 5B.

### 5C · Specialise for compact cloud winners

- [x] **5C.1 · Development dependency.** Add `bevy_msaa_oit` to the voxel trial only. Check both normal dependency trees and the development edge.
- [x] **5C.2 · Shader specialisation.** Assemble mesh-only and mixed WGSL. Keep the compositor independent of point layouts, pose data and RWR. Validate both compute entry points and their active bindings without connecting live winners.

**Review before 5C.3 approved.** Keep group 0 for the compositor and group 1 for the five read-only voxel buffers.

- [x] **5C.3 · Native buffers.** Connect the voxel trial’s per-view buffers and decode each 8-byte depth and owner record directly. Keep skinning, visibility, independent surface selection, outline coverage and opacity on the voxel side. Even a zero-alpha winner hides its own interior.
- [x] **5C.4 · Shared composition.** Verify the live variants share depth comparisons, stable ordering, blending and whole-view overflow handling. Select one composition path per view. Retain the existing cloud-only path without mesh lists when no mesh participates.
- [x] **5C.5 · Limits and independence.** Validate binding limits, the single point page and 32-cloud directory case explicitly. Recheck independent builds.

**Acceptance.** Both consumers use the same ordering logic. The mixed route reads native winners directly and a mesh-only application still builds independently.

#### 5C shader results

**Base `1504f11` plus the 5C.1–2 changes.** The [voxel manifest](../../../crates/bevy_voxel_anim/Cargo.toml) adds one development dependency. `cargo tree --locked -p` with `--edges normal` for each crate confirmed neither depends on the other at runtime. The voxel tree with `--edges dev --depth 1` includes `bevy_msaa_oit`.

[ResolveShader](../../../crates/bevy_msaa_oit/src/experimental.rs) pairs the [shared shader](../../../crates/bevy_msaa_oit/src/mesh.wgsl) with either [mesh traversal](../../../crates/bevy_msaa_oit/src/mesh_only.wgsl) or the [trial’s mixed traversal](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/compact/oit.wgsl). Both feed the same eight-key network and exact deep replay. A cursor starts each sample, returns candidate keys for sorting and defers shading until the compositor needs the colour. The mixed variant visits each cloud’s independent winner once per traversal and assigns mesh keys after the cloud ordinals for equal-depth ties. The [decoder](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/compact/decode.wgsl) is shared with the Stage 4 trial so winner addressing, bone colours, opacity and outline selection stay on the voxel side.

| Compute input | Mesh only | Mixed |
| --- | --- | --- |
| Group 0 · compositor | Opaque depth, tile heads, fragment pool and packed output | Same |
| Group 1 · voxel trial | Absent | Points (2), posed centres (3), jobs (9), slots (11), compact winners (13) |
| Storage buffers used by resolve | 3 | 8 |

**Verification.** [Mesh-only](../../../crates/bevy_msaa_oit/tests/shader.rs) and [mixed](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/shaders.rs) Naga tests inspect the resources each entry point actually uses. All five additional bindings are read-only and confined to compute. The winner array stride matches the eight-byte Rust record. Release tests passed for `bevy_msaa_oit` (seven including the doctest) and `bevy_voxel_anim --lib` (165 passed, 100 ignored). Workspace formatting, locked all-target check, isolated compositor build, rustdoc and strict compositor Clippy passed. Strict voxel test Clippy still reported 42 findings in the four existing categories. The invocation excluding just those categories passed. No lint settings changed.

**Mesh-only GPU regression.** Repeat the [5B procedure](#5b-results) with case `oit5c2-crossing`. Vulkan `oit5c2-vulkan-20261222-050025` and DX12 `oit5c2-dx12-20261222-050041` passed all probes over 126 frames each. Peak board growth was 218 MiB and 192 MiB respectively. Both recovered. Release executable SHA-256 `6AC77BFCE4E2781210260001807A6A18A472A2E3906CE91636A2B59017CB77BA`.

**Limit.** Only the mesh-only variant ran on the GPU. The mixed shader was assembled and validated offline. The approved layout uses group 1 for the five existing buffers, including 8 × 8 winner tiles alongside the compositor’s 16 × 16 scratch tiles. Live integration must also cover tiles containing clouds alone and preserve the cloud-only route when a view has no participating meshes.

#### 5C.3 native winner results

**Base `c400f8a` plus 5C.3.** The [voxel trial](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit.rs) attaches [MixedResolve](../../../crates/bevy_msaa_oit/src/experimental.rs) to one render-world view. The compositor calls the voxel gather once before resolving any tiles, on the same command encoder. The producer supplies current jobs and binds the existing points, posed centres, slots and 8-byte winners directly. No winner readback, expanded colour image or separate GPU submission is needed between gather and resolve.

**Coverage.** A glass-only tile list would lose clouds outside the glass. The small mixed control visits all 16 × 16 tiles in a 256 × 256 view and skips triangle capture in empty tiles. The mesh-only path still visits only triangle bins. The two arms use one point page and independent 8 × 8 winner directories. This is a correctness control. Production routing and large-view optimisation remain separate.

**Checks.** The full RGBA image matched the Stage 4F `changing_scene` BLAKE3 digest `a1969f546e17edbff89f2583d513b710e12142c725979a77fe102589a80c8469`. Moving the pane aside left both arms visible in a mesh-free tile. Fading both arms to zero left the glass over green. Restoring opacity recovered the original bytes.

An end-on sweep then left the lower red voxels opaque while hiding the upper ones. Looking along the arm from its opaque end showed red. From the transparent end the centre showed the blue arm behind it, confirming that the invisible winner still hid its own interior.

| Supervised release case | Vulkan · peak above idle | DX12 · peak above idle | Result per backend |
| --- | --- | --- | --- |
| `oit-native` | `oit5c3-vulkan-20261222-051844` · 229 MiB | `oit5c3-dx12-20261222-051851` · 192 MiB | 27 frames, matching hash and probes |
| `oit5c3-mesh-crossing` | `oit5c3-mesh-vulkan-20261222-051903` · 226 MiB | `oit5c3-mesh-dx12-20261222-051913` · 184 MiB | 126 frames, all 5B probes |

All four runs recovered. Memory is whole-board growth. For the mixed test build with `cargo test --locked --release -p bevy_voxel_anim --lib --no-run`. Set `RWR_CAMERA_HDR=1` and run the resulting binary via `tools/gpu-benchmark/supervise.py` with `--case oit-native --peak-mib 4096 --resize-mib 1024 --reserve-mib 2048 --deadline 240`, one backend and fresh output per run. Pass `--ignored --exact render::surface::tests::overlap::visible::review::sparse_trial::integration::oit::native_winners --nocapture --test-threads=1` to the binary. Repeat the [5B procedure](#5b-results) for the mesh control.

**Verification.** Workspace formatting and locked all-target check passed. Release tests passed for `bevy_msaa_oit` (eight including the doctest) and `bevy_voxel_anim --lib` (165 passed, 101 ignored before the supervised test). Isolated compositor check, rustdoc and strict Clippy passed. Strict voxel test Clippy still reports the same 42 findings in the four categories recorded above. Excluding only those categories passed.

**5C.3 limits.** The initial trial required a participating mesh, a fixed camera size and two clouds. The next test removes the first restriction.

#### 5C.4 shared composition results

**Base `fa2ef4d` plus 5C.4.** [View routing](../../../crates/bevy_msaa_oit/src/render.rs) selects one path per camera. Mesh-only and mixed views share the tile capture, depth checks, sort, exact replay, whole-view rejection and premultiplied blend. With no participating triangles the [voxel trial](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit.rs) gathers once and uses its existing compact order and packed blend without creating mesh lists. A preparation error remains an error. Standalone frames leave the latest mesh diagnostics unchanged.

**[Live checks](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit/routing.rs).** Repeated the [5C.3 procedure](#5c3-native-winner-results) with `oit-native` and the same 256 × 256 view, 4× MSAA and RGBA16F. Both backends matched the Stage 4F digest. The following probes passed.

- Moving the pane from the red surface to just behind it, then behind both arms, changed the centre pixel in the expected order. Seven coincident panes over two arms exceeded the eight-key network. Exact replay matched the expected entity order and repeated byte for byte.
- Hiding the pane selected cloud-only composition. The full image matched mixed composition with a visible zero-alpha pane. Restoring half opacity recovered the original image.
- Forcing mesh spill exhaustion or restricting winner storage to a single 8 × 8 tile left only the green background across the entire view. The [compact cloud-only shader](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/compact_order.wgsl) now checks the reservation count before reading winners. Both cloud-only and mixed images recovered byte for byte after capacity was restored.

| Supervised release case | Vulkan · peak above idle | DX12 · peak above idle | Result per backend |
| --- | --- | --- | --- |
| `oit-native` | `oit5c4-vulkan-20261222-053050` · 226 MiB | `oit5c4-dx12-20261222-053059` · 192 MiB | 72 frames, all probes passed and recovered |
| `oit5c4-mesh-crossing` | `oit5c4-mesh-vulkan-20261222-053243` · 231 MiB | `oit5c4-mesh-dx12-20261222-053254` · 183 MiB | 126 frames, all 5B probes passed and recovered |

Memory reports whole-board growth. The [mesh-only control](#5b-results) covered the ordinary second camera, opt-out, opaque depth, ties, ten layers, overflow and recovery. These are correctness checks at the original small sizes. Performance and multi-camera mixed qualification remain open.

**Build checks.** `cargo fmt --all --check`, `cargo check --locked --workspace --all-targets`, isolated compositor check, rustdoc and strict compositor Clippy passed. Locked release tests passed for the compositor (eight including the doctest) and voxel library (165 passed, 101 ignored before the supervised case). Strict voxel test Clippy retained 42 existing findings. The check passed with only the four baseline categories excluded. No production registration or defaults changed.

#### 5C.5 limits and independence results

**Base `a1e3d8c` plus 5C.5.** The [compositor](../../../crates/bevy_msaa_oit/src/experimental.rs) checks device limits before creating each pipeline. The highest binding number matters because gaps still count towards the per-group limit.

| Path | Bind groups | Highest binding index | Storage buffers per shader stage |
| --- | ---: | ---: | ---: |
| Mesh only | 1 | 5 | 3 |
| Mixed | 2 | 13 | 8 |
| Existing compact cloud-only order | 1 | 14 | 8 |

The [voxel trial](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit.rs) checks both optional routes at connection time. It needs 15 binding slots because the standalone order shader includes binding 14. The mixed shader has room for one point page. With two arms on separate 256-byte pages it returned `MultiplePages` before attaching either render-world component or opting the camera into OIT. This is a fixed-input experiment. Changing the participating clouds requires reconnecting the view.

**[Boundary tests](../../../crates/bevy_voxel_anim/src/render/surface/tests/oit.rs).** At 256 × 256, 32 fully overlapping clouds reserve 32,768 independent 8 × 8 tile slots, a 32,769-word directory including the counter, 64 MiB of compact winners and 2,048 bytes of jobs. The CPU checks cover 31, 32 and 33 directories and reject a one-byte short job binding. Mesh bins are separate, so the last cloud no longer shares a mask bit with mesh presence. [GPU qualification](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit/limits.rs) here covers 32 clouds.

At 1/32 opacity per cloud behind half-transparent black glass, Vulkan and DX12 both reproduced the [4F reference](#4f--bevy-mesh-integration) BLAKE3 digest `22c633ef4bfe3479b981aa5d217458732139812f964b9e68a2d9fa3d901bdb9c`. Moving the glass away from the centre tile and showing only cloud 32 produced exactly the same bytes as showing only cloud 1. Both backends also retained the original two-arm hash and passed the [5C.4 controls](#5c4-shared-composition-results).

Repeat the [5C.3 procedure](#5c3-native-winner-results) with the test suffix after `integration::oit::` set to `limits::reject_split_pages`, `limits::native_stack` or `native_winners`. Use the [5B procedure](#5b-results) for the mesh example. All eight supervised release runs passed and recovered. Figures show sampled whole-board growth above idle.

| Case | Vulkan · MiB | DX12 · MiB | Frames per backend |
| --- | --- | --- | ---: |
| `oit-pages` | `oit5c5-pages-vulkan-20261222-053910` · 222 | `oit5c5-pages-dx12-20261222-053927` · 183 | 8 |
| `oit-stack` | `oit5c5-stack-vulkan-20261222-053918` · 226 | `oit5c5-stack-dx12-20261222-053935` · 439 | 18 |
| `oit-native` | `oit5c5-native-vulkan-20261222-053955` · 224 | `oit5c5-native-dx12-20261222-054003` · 188 | 72 |
| `oit5c5-mesh-crossing` | `oit5c5-mesh-vulkan-20261222-054016` · 218 | `oit5c5-mesh-dx12-20261222-054027` · 186 | 126 |

**Independent builds.** Separate `cargo check --locked -p <package> --lib` and `cargo tree --locked -p <package> --edges normal` checks passed for both crates. Neither normal tree contains the other crate. Only the voxel development tree includes the compositor. The mesh example also built independently. Locked release tests passed for the compositor (nine including the doctest) and voxel library (167 passed, 103 ignored before supervised checks). Workspace formatting, locked all-target check, compositor rustdoc and strict compositor Clippy passed. Strict voxel test Clippy still reported 42 findings. Excluding just the four existing categories passed.

**Handover.** 5C is complete. Begin 5D with the small reference cases and memory admission before increasing resolution. The current trial still reserves full-view capacity for every cloud. Revisit that choice before scaling up the stack.

### 5D · Verify parity and failure handling

- [x] Follow the [benchmark skill](../../skills/benchmark-lab-bench/SKILL.md). Compare the [4F probes](#4f--bevy-mesh-integration) and [4G backend hashes](../ref/plan_00037_4g.csv) before regenerating reference images. Qualify 256², 1080p and 4K in order on Vulkan and DX12. Investigate every hash mismatch against the same backend.
- [x] Check subpixel edges, opaque blocking, shuffled submission, live edits, resize, overlapping cameras, the 32-cloud stack and transparent export. Verify resource retirement after GPU completion, including replacement while earlier frames remain in flight.
- [x] Exercise pending pipelines, unsupported materials, allocation refusal and list overflow. Reject the entire mixed result on failure. Verify a complete retry or an explicitly reported fallback with degraded ordering. Never present partial results or draw participants twice.

#### 5D results

**4G parity · base `0421b67` plus 5D.** All 24 RGBA8 BLAKE3 digests matched the [stored backend-specific references](../ref/plan_00037_4g.csv) directly. No reference images were regenerated. Each resolution passed before moving to the next. The stationary fixtures use the same projected cloud regions as 4G. The compositor adds the union of those bounds to the mesh tiles. The moving fixtures still cover the entire small viewport.

| Resolution | Winner buffer for both arms | Peak board growth Vulkan / DX12 |
| --- | ---: | ---: |
| 256 × 256 | 80 KiB | 259 / 284 MiB |
| 1920 × 1080 | 840 KiB | 481 / 442 MiB |
| 3840 × 2160 | 3,088 KiB | 1,084 / 1,237 MiB |

Repeat the 4G release `cost::qualify` checks with `RWR_CAMERA_HDR=1` and cases `{disabled,clouds,mixed,deep}-{256,1080,2160}-oit`. Run one supervised process at a time with 4,096 MiB peak, 1,024 MiB resize, 2,048 MiB reserve and a 240 s deadline. All recovered. The initial series and final repeat both matched. The table uses the final repeat under `target/gpu-benchmark/oit5d-final-*-20261222-06*`, executable SHA-256 `BF72CECACB4A6D6EB6AA403A6FF1F2FA07EAC1FE41A145169B3750B214E875E8`. These are correctness runs. Board growth includes other applications.

**4F intersections.** All 12 probes on each backend passed. The [live trial](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit/live.rs) looks through the same sloping pane from both directions, then replaces it with an opaque depth blocker. At x = 102, 128 and 154 the resolved colours matched the four-sample CPU reference within two byte levels. A half-pixel edge across the centre also gave the expected linear RGB (0.375, 0.1875, 0.1875).

**Live changes and recovery.** Both APIs passed the 256² `oit-live`, `oit-wall`, `oit-native`, `oit-stack` and `oit-pages` runs. Use the same guards as above and the ignored tests under `integration::oit` with suffixes `live::changes`, `live::intersections`, `native_winners`, `limits::native_stack` and `limits::reject_split_pages` respectively. Peak growth reached 527 MiB. Local evidence under `target/gpu-benchmark/oit5d-*-20261222-06*`.

- A second camera saw only the shared pane on its own layer. The mixed camera retained identical pixels during and after that camera's lifetime. Resizing to 320² and back restored the starting image byte for byte.
- Replaced the producer scratch after submission, before the harness wait. The queue completion callback released the old allocation. The next capture matched. This tests the lifetime boundary under serial supervision. It does not measure how many frames the device executes concurrently.
- Withheld one queued draw for one frame to simulate the missing phase item while a pipeline is pending. The compositor reported `Pending` and recovered the full image after restoring the draw. Its own pipelines are synchronous.
- Set an unsupported depth bias and requested one byte over the adapter binding limit separately. Each rejected the mixed route before removing any mesh draws. [View preparation](../../../crates/bevy_msaa_oit/src/render.rs) now keeps Bevy's available meshes and draws the clouds once over them on compatible attachments. Diagnostics report the reason. The centre changed from linear RGB (0.25, 0.125, 0.125) to (0.5, 0.125, 0.25), showing the degraded order. Both retries restored the reference bytes.
- A mesh list overflow and a one-tile winner allocation each rejected the whole overlay on the GPU. Neither drew a second fallback over partial output. Restoring capacity recovered the image. The 32-cloud stack and early refusal of split point pages still passed.

**Transparent export.** The first Vulkan pilot stopped on a missing alpha value of 128 and recovered. The revised fixture takes two readbacks of the same scene. On both APIs the 16,708 half-opacity pixels came back as 127 through Bevy's 8-bit camera target and 128 through CPU conversion of linear RGBA16F. The only other differences were two blue bytes, each one level apart. Each route matched across backends.

Run `cargo test --locked -p animatrwr --lib photographrwr::output::tests::<test> -- --ignored --nocapture` with `RWR_MIXED_RGBA` set to the indicated file in each `oit5d-live` directory and `RWR_MIXED_PNG` set to a fresh path. The [encoder tests](../../../src/plugins/photographrwr/output.rs) preserved every alpha byte across 32,997 clear, 31,914 fractional and 625 opaque pixels. Both maximum linear RGB errors were below 0.005. The original linear test still requires 128. Only the separate camera test allows either rounding direction.

| Input and test | Max error | PNG SHA-256 on both backends |
| --- | ---: | --- |
| `camera.rgba` · `mixed_camera_png` | 0.0048474 | `FEB3852E0B0C7728F717570A7A1346BFB13C91DAABE8752E4DDC17AEA1B95A24` |
| `mixed.rgba` · `mixed_transparency_png` | 0.0017454 | `1475B2DAB296C21807449D4FB77BE3305F3E3A54472CC7D3C69A20F39DE4350A` |

**Independent checks.** The [crossing example](../../../crates/bevy_msaa_oit/examples/crossing.rs) passed 126 frames per API including reversed pane creation order, culling, an ordinary camera, opt-out, overflow and recovery. Repeat the 5B procedure with case `oit5d-mesh-crossing`. Workspace formatting and locked all-target check passed. Isolated compositor release check, tests including the doctest, strict all-target Clippy and rustdoc passed. Release voxel library tests passed (167 passed, 105 ignored by default). Strict voxel Clippy retained 42 existing findings and passed with only the four 4H baseline categories relaxed.

**Review before 5E.** Retain the extracted paths as the parity baseline. Stage 4's fixed trial knew both sources. The new mesh-only and mixed routes share view validation, phase ownership, tile capture, exact depth ordering, overflow rejection and premultiplied blending. Keep those operations in the compositor. Let a private provider supply shader specialisation, conservative bounds, per-view resources, gathering and sample lookup. The cloud producer retains its point-page checks, scratch lifetime and standalone path. Keep the two routes explicit until the interface reproduces these checks. No change to production viewer, F12 or CLI routing.

### 5E · Derive the fragment provider interface

- [x] Use the working specialisations to prototype a private provider interface for shader registration, pipeline keys, per-view binding preparation, contribution lookup and resource lifetime. Keep the hot loop in the shader. Avoid requiring all sources to use one record layout.
- [x] Prove the interface with mesh-only and mixed consumers. Test independent cameras, missing providers and coexistence with native OIT on another view. Compare direct specialisation with the provider version for complexity, storage and CPU preparation cost.
- [x] Review per-camera capture method, sample count, expected fragment capacity, overflow policy and diagnostics. Keep 4× as the qualified mode. Capacity guides allocation and the fast sort threshold remains internal. Neither imposes a fixed transparency layer limit.
- [x] Compare participant markers, a dedicated mesh phase and material shader specialisation. Document required material changes. Test textured, lit and skinned materials individually before extending support. Keep unverified combinations explicitly excluded.

#### 5E results

**Trial boundary · base `265f106` plus 5E.** The unpublished [compositor](../../../crates/bevy_msaa_oit/src/experimental.rs) exposes the experimental hook only for cross-crate trials. A render-world component type identifies one fixed set of WGSL functions and group 1 bindings. A different layout needs a different component type. One device cache entry per type holds the pipelines and gather function. Per-view components own buffers, bounds and lifetime. An unmarked camera retains its existing route. A camera with `MsaaOit` and no extra provider uses the original mesh traversal and allocates no group 1 resources.

A provider supplies `Cursor`, `begin_sample`, `next_key` and `colour`. A copied cursor must replay the same contributions with unique, stable tie keys. The shared shader keeps depth ordering, the eight-key network, exact deep replay and premultiplied composition. The voxel trial owns its five bindings up to index 13. The interface still assumes one optional extra producer per view, read-only storage buffers, mesh list access, reverse Z and a common key format. The Rust module is documentation-hidden and workspace experimental. No stable external API is promised.

**CPU preparation.** Compare the direct 5D specialisation with the provider in the same release `mixed-256-oit` scene. For each binary temporarily bracket the body of `render::prepare` with `Instant`, recording the elapsed nanoseconds after the interval. This includes projection, binning, GPU resource setup and phase routing. It excludes extraction, command encoding, queue waits and capture. Use the 5D serial guards, 30 extra warm-up frames and 180 frames between synchronised timing boundaries. Use three alternating pairs per API in each series, first direct/direct, then direct/provider, provider/direct and direct/provider. Check the final route and winner use outside timing. Remove the instrumentation for image checks.

| Backend | Direct / provider medians | Paired deltas in run order | Median paired change | Largest absolute A/A change |
| --- | ---: | ---: | ---: | ---: |
| Vulkan | 19.20 / 20.25 µs | +0.70, +1.10, +0.30 µs | +0.70 µs (+3.58%) | 1.30 µs |
| DX12 | 40.50 / 40.60 µs | +0.20, +0.35, +0.10 µs | +0.20 µs (+0.50%) | 1.15 µs |

All three pairs on each API were slightly slower. Every difference fell inside the corresponding A/A range. Treat cost as inconclusive. The change adds a component-presence check and a type-keyed lookup per active view. It replaces per-view pipeline construction with device-level sharing. No extra per-pixel storage, geometry conversion, dispatch or draw is required. The trade-off is an additional registration contract and retaining one cached pipeline set per encountered type for the device lifetime.

Local evidence under `target/gpu-benchmark/oit5e-265f106/` in `aa-20261222-061519` and `ab2-20261222-062317`. All 24 accepted processes recovered, with peak board growth of 305 MiB. Exclude the first A/B attempt. An unrestricted entity query conflicted with mutable resources before the provider could render. Read archetype metadata instead. Release SHA-256 for the direct build was `2160916F8B4598A09A881AA3AE38BFE18EF6500EF631E5488BDDB7C95E56FE20` and for the provider build `9BFC9C23A9500FD786AF99D88D92C750D59C58FE1A43D4F4EBD22D305AB89CA0`.

**Independent producer.** The [backing example](../../../crates/bevy_msaa_oit/examples/crossing/backing.rs) supplies one 16-byte premultiplied colour at group 1 binding 0. Its [WGSL](../../../crates/bevy_msaa_oit/examples/crossing/backing.wgsl) contributes once behind each covered sample with clear scene depth. No mesh means no contribution. Two 4× cameras shared one compiled provider pipeline and showed different colours. Empty samples and the opaque blocker were unchanged. Removing the inputs restored the ordinary and mesh-only images exactly. The shared ordering shader needed no changes.

**Coexistence.** The [crossing example](../../../crates/bevy_msaa_oit/examples/crossing.rs) also checked a third camera using Bevy's native OIT with MSAA off. It retained its own ordering and image while the 4× camera toggled. Neither renderer took the other's camera. This covers separate views only. Repeat the 5B procedure with case `oit5e-mesh-crossing`, 162 frames per backend, executable SHA-256 `28B5324966CE0DBEC3A00E299032E6EA0EEC1BDFCFA853EF3D6DAB58596CEB09`.

**Provider recovery.** Removing the voxel state while retaining its selection reported `MissingProvider` before phase removal. The pane stayed visible. Restoring the state restored every original byte. The ten 5D live, wall, native, stack and page reruns passed with up to 448 MiB board growth. The camera and linear readbacks matched the 5D inputs to the encoder byte for byte on both APIs.

**Camera policy.** Retain full-target 4× MSAA, RGBA16F and sampleable Depth32Float. The camera's 256 KiB default fragment pool controls how many records share a tile, with 32 KiB minimum. A preparation failure leaves ordinary mesh draws available. GPU overflow rejects the entire overlay. Monitor camera validation and asynchronous render diagnostics separately. Reconsider allocation estimates and retry policies with additional scenes. Keep the eight-key threshold internal.

| Material integration | Benefit | Cost and decision |
| --- | --- | --- |
| Participant marker | Explicit opt-in and ordinary Bevy fallback for other cameras | Retain for the verified CPU-readable unlit geometry. CPU projection and phase ownership remain necessary. |
| Dedicated mesh phase | Native mesh draw data and culling, fewer CPU geometry copies | Requires queueing, batching and separate pipeline readiness checks. Investigate if CPU preparation dominates. |
| Material specialisation | Can reuse vertex deformation, UVs, lighting and alpha logic | Each shader needs a capture variant that appends premultiplied shaded fragments at sample depth and suppresses ordinary blending. Verify texture sampling, lighting and skinning independently before enabling them. |

**Material scope.** Separate [eligibility checks](../../../crates/bevy_msaa_oit/src/geometry.rs) rejected a textured unlit material, a lit material, joint indices and joint weights. These are rejection tests. The verified capture path remains constant-colour, unlit `AlphaMode::Blend` on CPU-readable triangles.

**Verification.** Repeat the 5D procedures with the uninstrumented release voxel test binary, SHA-256 `AD2B27541EC5A954D1589009F7903AEA291A4EAB24B9950978358B37FBA7B62F`. All 24 backend-specific hashes matched at 256², 1080p and 4K. Peak board growth reached 995 MiB on Vulkan and 1,469 MiB on DX12. All final supervised cases recovered. Evidence under `target/gpu-benchmark/oit5e-*`. These readings include other applications. Compare storage separately in 5F.

Workspace formatting, locked all-target check, release compositor tests, strict compositor Clippy, rustdoc and release voxel library tests passed (167 passed, 105 ignored by default). Strict voxel Clippy still reports 42 baseline findings. The check excluding the same four categories passed.

**Recommendation before 5F.** Retain the provider trial for the broader comparison with 4H. Keep the interface experimental and keep participant markers until measured CPU costs or material requirements justify another integration. Production viewer, export paths and defaults remain unchanged.

### 5F · Benchmark and review reuse

- [x] Verify reference and provider hashes for the 4K crossing, twelve-layer stack and moving glass. Start wide glass at 256² before 1080p.
- [x] Compare the extracted renderer with [4H](#4h-results--d5d6c82-plus-trial) using the same cameras, coverage and budgets. Measure CPU binning, upload and encoding, GPU passes, serial latency and peak storage separately. Add moving geometry and broad glass coverage as separate workloads.
- [x] Document the minimal example, device requirements, verified material scope, fallback behaviour and limitations. Confirm normal viewer and export paths remain unchanged.
- [x] Review current Bevy OIT work and the engine hooks this prototype needs. Compare keeping a workspace crate, publishing independently and contributing upstream. Discuss external proposals with the user first.

#### 5F evidence · `f1b70e9` plus trial

**Image checks.** Both Vulkan and DX12 passed the 256² pilot before wider testing. The 4K crossing and twelve-pane stack matched their own [4G hashes](../ref/plan_00037_4g.csv) on each backend. The extracted plugin matched the reference on **14/14** resolved RGBA8 images, including the moving pane at centre and both extremes and a front-facing pane over the central quarter of the 1080p viewport. The three positions gave three distinct hashes per backend. Parity covers these sampled poses. Intermediate frames remain unverified.

**Matched comparison.** The [qualification test](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/batch/live/cost.rs) runs 4H A (sparse CPU bins) and the extracted 5F provider in one release build. Keep the camera, two stationary half-transparent arms, 4× HDR, projected cloud layout and 256 KiB pool fixed. The moving pane travels vertically by ±1.5 units over 60 updates. Wide glass covers half the width and height. Its conservative bounds occupy 2,135 of 8,160 mesh tiles at 1080p, compared with 65 for the crossing and 22 for the stack out of 32,400 at 4K. Coverage and resolution change together, so this comparison cannot isolate resolution scaling.

**Serial frame time in ms.** Each cell gives the median of two run medians / median of two run p95s, with 60 drained frames per process. A/A is the absolute difference between two further reference medians. Changes use paired differences and percentages in forward and reverse order. Treat two pairs as directional evidence.

| Scene | API | A/A | 4H | 5F | Change |
| --- | --- | ---: | ---: | ---: | ---: |
| Crossing | Vulkan | 0.030 | 6.24 / 6.81 | 10.39 / 11.19 | +4.15 (+66.6%) |
| Crossing | DX12 | 0.147 | 7.16 / 7.62 | 15.59 / 16.28 | +8.43 (+117.8%) |
| Twelve layers | Vulkan | 0.066 | 4.43 / 4.80 | 10.61 / 11.29 | +6.17 (+139.2%) |
| Twelve layers | DX12 | 0.006 | 5.84 / 6.25 | 16.08 / 17.60 | +10.23 (+175.0%) |
| Moving | Vulkan | 0.112 | 6.14 / 6.77 | 10.65 / 11.28 | +4.51 (+73.5%) |
| Moving | DX12 | 0.056 | 7.01 / 7.64 | 15.94 / 17.17 | +8.93 (+127.5%) |
| Wide | Vulkan | 11.949 | 117.49 / 139.45 | 103.45 / 124.06 | -14.03 (-9.3%) |
| Wide | DX12 | 10.047 | 92.57 / 102.35 | 95.03 / 99.10 | +2.46 (+3.0%) |

**Separate profiling runs in ms.** Each cell gives 4H / 5F medians from one process per route. CPU projection includes mesh binning. Upload covers the triangle buffer. Setup covers different work. 4H binds existing scratch and prepares directories and cloud inputs. 5F allocates scratch and binds the mesh passes. Its header and provider input intervals are separate in the [measurements](../ref/plan_00037_5f.csv). GPU sums include the opaque pass, cloud raster and gather, tile work and final blend. They exclude other frame work. Do not subtract these independently measured intervals to infer CPU or driver time.

| Scene | API | CPU projection | CPU upload | CPU setup | CPU encoding | GPU tiles | GPU blend | GPU sum |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Crossing | Vulkan | 0.010 / 0.010 | 0.004 / 0.003 | 0.106 / 0.446 | 0.060 / 0.156 | 2.995 / 3.373 | 0.234 / 0.434 | 3.309 / 3.915 |
| Crossing | DX12 | 0.010 / 0.010 | 0.016 / 0.013 | 0.153 / 3.758 | 0.053 / 0.149 | 2.258 / 2.063 | 0.235 / 0.424 | 2.560 / 2.561 |
| Twelve layers | Vulkan | 0.012 / 0.015 | 0.004 / 0.002 | 0.092 / 0.406 | 0.026 / 0.131 | 2.201 / 3.638 | 0.235 / 0.434 | 2.515 / 4.178 |
| Twelve layers | DX12 | 0.013 / 0.015 | 0.016 / 0.013 | 0.154 / 3.466 | 0.028 / 0.134 | 2.179 / 2.625 | 0.235 / 0.424 | 2.480 / 3.124 |
| Moving | Vulkan | 0.009 / 0.009 | 0.004 / 0.002 | 0.099 / 0.556 | 0.058 / 0.171 | 2.972 / 3.408 | 0.234 / 0.434 | 3.287 / 3.970 |
| Moving | DX12 | 0.010 / 0.009 | 0.017 / 0.012 | 0.153 / 3.845 | 0.053 / 0.147 | 2.252 / 2.087 | 0.235 / 0.424 | 2.553 / 2.598 |
| Wide | Vulkan | 0.206 / 0.200 | 0.004 / 0.003 | 0.068 / 0.025 | 2.817 / 3.112 | 47.225 / 34.124 | 0.095 / 0.061 | 47.360 / 34.228 |
| Wide | DX12 | 0.358 / 0.228 | 0.022 / 0.014 | 0.141 / 0.047 | 2.437 / 2.755 | 26.532 / 20.067 | 0.106 / 0.237 | 26.668 / 20.343 |

**Storage.** At 4K the conservative two-cloud admission charge is about 1,712 MiB for both paths. The projected winner buffer actually uses 3,162,112 bytes. The output needs 253.1 MiB at 4K and 63.3 MiB at 1080p. The reference keeps it across frames. The plugin releases it before the boundary readings, explaining why allocator snapshots look about one output smaller. Peak demand still includes that output. Across serial comparison runs the boundary samples ranged from 1,102–1,114 MiB versus 848–861 MiB at 4K and 314–325 MiB versus 251–262 MiB at 1080p. Peak whole-board growth across both paths was 1,465 MiB for verification, 1,336 MiB for serial runs and 1,396 MiB for profiling. Other applications contribute to these readings. All 84 supervised processes recovered.

**What changed.** The provider was slower in every 4K pair, including the moving pane. DX12 crossing GPU sums differ by roughly 0.001 ms despite an 8.43 ms serial penalty. On DX12 the plugin spent 3.47–3.85 ms preparing scratch and bindings at 4K. Triangle upload and binning alone cannot explain the difference. The plugin also reads back a status word each frame, handles a different set of cloud tiles and blends a full-screen overlay. The measurements do not isolate those costs.

**Wide glass.** Both APIs split the two serial comparisons, with A/A differences over 10 ms. The plugin recorded shorter GPU tile intervals on both APIs, but neither serial comparison establishes a consistent improvement. Both paths issue a capture and compute pass per occupied mesh tile. The same two triangles now trigger thousands of passes. Pool reuse alone is unlikely to solve this case. Test grouping independent tiles with separate list ranges under a bounded budget before changing the sort or provider interface.

**Reproduce.** Follow [4G](#4g-results--3f921cf-plus-trial) with `RWR_CAMERA_HDR=1`, `RWR_MESH_PATH=bins` and the supervised `cost::qualify` test. Use `mixed-2160`, `deep-2160`, `moving-2160` and `wide-1080` on each backend. Start with `wide-256`. Append `-check` / `-oit` for hashes, then `-serial` / `-oitserial` in AA, AB, BA order. Only set `RWR_SURFACE_GPU=1` for separate `-gpu` / `-oitgpu` runs. Keep peak 4,096 MiB, resize allowance 1,024 MiB, reserve 2,048 MiB and deadline 240 s. Evidence under `target/gpu-benchmark/oit5f-01/` on an RTX 5070 Ti. Measured binary SHA-256 `C094FDC01187AC7E1E18F962A1F026B5411C37C1BFB50EE248463B7DA5CDDD48`. Subsequent harness cleanup clarified the lease type, checked profile labels and rejected unsupported timing modes.

**Verification.** `cargo fmt --all --check`, `cargo check --locked --workspace --all-targets`, release tests for the voxel library (167 passed, 105 ignored) and compositor (12 passed including the doctest), strict release compositor Clippy, rustdoc and a compile check of the README example passed. Strict voxel test Clippy still reports 42 baseline findings. It passed with only the same four categories relaxed. After harness cleanup, the final release binary (`75A1E52705D21BA2054111D05490765DE7CB5E9FB49830742D7D7FD3AC9D3508`) repeated the wide 256² provider image and profiling checks on both backends. Both hashes matched, all six CPU intervals were present and all four additional processes recovered under `target/gpu-benchmark/oit5f-final/`.

**Scope.** The [crate guide](../../../crates/bevy_msaa_oit/README.md) describes the example, supported materials, device limits, failure behaviour and trial interface. `cargo tree --locked -p animatrwr -e normal` includes `bevy_voxel_anim` without `bevy_msaa_oit`. Only the test adapter imports it. Neither the viewer nor Photographrwr changes route.

#### 5F reuse options

[Bevy's OIT plugin](https://docs.rs/bevy/latest/bevy/core_pipeline/oit/struct.OrderIndependentTransparencyPlugin.html) already captures linked fragments and resolves them in a fullscreen pass. Its [settings](https://docs.rs/bevy/latest/bevy/core_pipeline/oit/struct.OrderIndependentTransparencySettings.html) control average capacity and how many fragments sort exactly. In 0.20.1 the [camera check](https://docs.rs/bevy_core_pipeline/latest/src/bevy_core_pipeline/oit/mod.rs.html#136-142) rejects multisampling. Keep that path as a separate single-sample control. The [depth peeling proposal](https://github.com/bevyengine/bevy/issues/26156) covers a broader problem including transmission. This experiment verifies plain alpha blending only.

Our [integration](../../../crates/bevy_msaa_oit/src/render.rs) requests readable depth before allocation, checks every visible participant, temporarily removes its queued `Transparent3d` entries before batching and restores them after rendering. It records after the main pass and before early post-processing. The [provider](../../../crates/bevy_msaa_oit/src/experimental.rs) contributes native buffers on the same encoder. The fragile points are phase ownership, ordering relative to other transparent draws and keeping per-view data valid across resize and device changes.

| Route | Value | What it would require |
| --- | --- | --- |
| Private workspace crate | Preserve mesh-only use and the tested voxel boundary while we optimise. | Keep the provider experimental. Retest phase scheduling and failure recovery on Bevy upgrades. |
| Independent public plugin | Other Bevy apps could opt in without voxel dependencies. | Qualify pipelined frames, formats, adapters and wider materials. Specify compatibility, diagnostic timing and a maintainable provider contract first. |
| Upstream collaboration | A supported way to claim selected phase items or contribute per-sample inputs could remove reliance on phase internals. | First reproduce a narrow engine limitation with a mesh-only example. Coordinate with Bevy's transparency work before proposing an API. |

**Recommendation for Checkpoint E.** Retain the private crate and experimental provider. Keep 4H A as the performance reference and production unchanged. First vary only output lifetime. Reuse a compatible per-view output while preserving the clear and overflow checks. Verify resize, multiple views, device loss and frames in flight. Then isolate status readback and tile scheduling. Compare wider glass separately before discussing publication or an upstream proposal.

**Checkpoint E — Reuse and upstream review.** Decide whether to retain the private crate and provider interface, prepare a public plugin or pursue an upstream proposal. Publication, external submissions and production default changes require separate approval.

### 5G · Per-view output reuse

- [x] Save the approved `cf8095a` release executable separately. Use the same camera, workload, sample count, pool size and supervision as 5F.
- [x] Reuse only the compatible output buffer for each retained view. Keep clears, fragment lists, status readback, shaders and scheduling unchanged.
- [x] Check reuse, resize, separate cameras, fallback and retirement. Verify device reinitialisation and ordered writes while frames are outstanding.
- [x] Compare against [5F hashes](../ref/plan_00037_5f.csv) before matched A/A, A/B and profiling runs on both APIs. Report serial latency, CPU setup, GPU time and memory separately.
- [x] Review the results before changing status readback or tile scheduling.

#### 5G implementation and checks

[Routes](../../../crates/bevy_msaa_oit/src/render.rs) owns the output between frames. The next accepted view takes it by `RetainedViewEntity` and exact extent. The output moves back after rendering. Removing the camera, skipping the mixed and mesh passes or falling back retires the unused handle. A resize drops the incompatible handle before allocating its replacement. Device startup replaces the whole resource. [Work](../../../crates/bevy_msaa_oit/src/gpu.rs) keeps the same whole-buffer clear, overflow test, draw order and four-byte readback. Only the output lifetime changed.

- All 12 resolved RGBA8 images matched [5F](../ref/plan_00037_5f.csv) on the respective backend, including all three pane positions. The pilot at 256² belongs to 5F.
- The [live test](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit/live.rs) confirmed distinct simultaneous outputs, a stable identity for the surviving camera after removing its neighbour, release on fallback, new identities on 256² → 320² → 256² and reuse after each resize. The ordinary [crossing example](../../../crates/bevy_msaa_oit/examples/crossing.rs) still rejected an overflowing overlay and recovered.
- Run the same supervised example with `--queue-depth 2` for the overlap check. One pane moves between the left and right sides. The test requests a screenshot before the second submission and checks both positions and uncovered pixels after draining. Vulkan and DX12 each completed 62/62 frames, reached depth two with two drains and reused the same buffer. This verifies ordering with outstanding submissions. Actual parallel execution on the device was not measured.
- The unit test reruns Bevy’s `RenderStartup` schedule and checks replacement of the device-owned routes. No physical device loss was induced.

#### 5G timings

Both sides use the extracted renderer. A allocates the output every frame (5F), B reuses it (5G). The [full measurements](../ref/plan_00037_5g.csv) include allocator readings, timings, p95s and resolved RGBA8 hashes. Compare 5G with its own baseline from this series. Earlier [4H results](#4h-results--d5d6c82-plus-trial) provide context only.

**Serial frames in ms.** Each row uses two fresh A runs for noise, then AB and BA. Show the median of the two medians / median of the two p95s, the paired change and the number of faster B runs. Two pairs per row give directional evidence.

| Scene | API | A/A gap | Allocate | Reuse | Change | Wins |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Crossing | Vulkan | 0.307 | 9.74 / 10.44 | 7.93 / 8.76 | -1.81 (-18.6%) | 2/2 |
| Crossing | DX12 | 0.691 | 12.93 / 13.93 | 8.24 / 8.96 | -4.69 (-36.3%) | 2/2 |
| Twelve layers | Vulkan | 0.707 | 9.88 / 10.73 | 8.25 / 8.75 | -1.63 (-16.4%) | 2/2 |
| Twelve layers | DX12 | 0.109 | 13.09 / 13.90 | 8.33 / 8.93 | -4.76 (-36.3%) | 2/2 |
| Moving | Vulkan | 0.095 | 10.86 / 11.56 | 8.43 / 9.11 | -2.44 (-22.4%) | 2/2 |
| Moving | DX12 | 0.185 | 13.07 / 14.50 | 8.39 / 9.39 | -4.68 (-35.8%) | 2/2 |
| Wide | Vulkan | 24.093 | 115.93 / 123.13 | 114.35 / 121.56 | -1.57 (-1.4%) | 2/2 |
| Wide | DX12 | 0.333 | 73.43 / 75.90 | 73.06 / 75.53 | -0.37 (-0.5%) | 2/2 |

**Separate CPU and GPU medians in ms.** Each cell gives allocate / reuse for a single profile pair. Setup includes scratch buffers and bind groups. GPU sum covers the same timestamp intervals as 5F.

| Scene | API | CPU setup | CPU encoding | GPU tiles | GPU blend | GPU sum |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Crossing | Vulkan | 0.346 / 0.016 | 0.159 / 0.129 | 3.380 / 3.367 | 0.434 / 0.432 | 3.926 / 3.881 |
| Crossing | DX12 | 3.609 / 0.024 | 0.144 / 0.126 | 2.071 / 2.069 | 0.424 / 0.424 | 2.568 / 2.560 |
| Twelve layers | Vulkan | 0.505 / 0.015 | 0.128 / 0.115 | 3.665 / 3.677 | 0.433 / 0.433 | 4.206 / 4.194 |
| Twelve layers | DX12 | 3.483 / 0.021 | 0.135 / 0.117 | 2.624 / 2.616 | 0.424 / 0.424 | 3.120 / 3.108 |
| Moving | Vulkan | 0.516 / 0.016 | 0.144 / 0.133 | 3.439 / 3.381 | 0.434 / 0.434 | 3.990 / 3.898 |
| Moving | DX12 | 3.423 / 0.023 | 0.146 / 0.135 | 2.102 / 2.108 | 0.425 / 0.424 | 2.601 / 2.609 |
| Wide | Vulkan | 0.024 / 0.025 | 3.103 / 3.083 | 35.197 / 34.758 | 0.064 / 0.063 | 35.304 / 34.864 |
| Wide | DX12 | 0.033 / 0.028 | 3.206 / 3.096 | 19.269 / 19.278 | 0.131 / 0.131 | 19.432 / 19.448 |

**Interpretation.** All 12 paired 4K runs favoured reuse, with larger changes than their A/A gaps. Vulkan saved 1.63–2.44 ms per frame and DX12 saved 4.68–4.76 ms. At 4K the DX12 CPU setup interval fell from 3.42–3.61 ms to 0.021–0.024 ms. The recorded GPU sums changed by under 0.10 ms on either API. Removing per-frame allocation helps the host. It does not account for the entire serial difference. At 1080p the wide pane saved 1.4% on Vulkan and 0.5% on DX12. The Vulkan noise was larger than the change and the DX12 change was close to the noise floor. Neither result establishes a meaningful broad-coverage benefit.

**Storage and recovery.** The allocator boundary readings increased by approximately 253 MiB per 4K view and 63 MiB at 1080p, consistent with one retained output. Across the 4K scene and backend pairs the maximum board growth in the two serial comparisons differed by at most 6 MiB between builds. Retaining storage increases residency and leaves less headroom for unrelated allocations. Allow for old resources still referenced by the queue during resize and for inactive views to release their outputs at the end of preparation. All 78 supervised runs recovered under the 5F guards (14 correctness, 48 serial and 16 profile). Peak whole-board growth reached 1,464 MiB, 1,261 MiB and 1,262 MiB respectively. The board readings include other processes. Local logs are under `target/gpu-benchmark/oit5g-01/`.

**Reproduce.** Repeat the [5F procedure](#5f--benchmark-and-review-reuse) with the same RTX 5070 Ti, cameras, inputs, budgets and deadline. Use the provider modes on both binaries, `-oit` for candidate hashes, `-oitserial` for serial comparison and `-oitgpu` for profiling. Each timing process measures 60 frames after warm-up. The stage makes no changes to viewer or export defaults.

| Release binary | SHA-256 |
| --- | --- |
| 5F · `cf8095a` | `75A1E52705D21BA2054111D05490765DE7CB5E9FB49830742D7D7FD3AC9D3508` |
| 5G · same revision plus trial | `D831300C3043DC9619556400BF683029CD0CD17E69EC8E4040049FA609CCDAD2` |
| Crossing and overlap | `800C1116A05421E8A7B1EC51A243A8A5AFC9201AE88630F6E3C3915B6031C032` |

**Checks.** Workspace formatting and the locked all-target check passed. Release tests passed for the voxel library (167 passed, 105 ignored) and the compositor (13 including the doctest). Strict release compositor Clippy and rustdoc passed. Strict voxel Clippy still reports the 42 baseline findings. It passed with the four baseline categories relaxed. Two equivalent empty-list assertions in the live test were restyled for Clippy after the release build.

**Recommendation.** Keep one compatible output per active view as the experimental baseline. Isolate the four-byte status readback next, preserving the GPU rejection of an overflowing overlay and the ability to diagnose it. For broad panes investigate batching independent tile ranges separately. No changes to either mechanism in this trial.

### 5H · Status readback cost

- [x] Preserve the 5G release binary. Trace the two copies of the same failure flag. The GPU blend uses the first. Only the second feeds CPU diagnostics.
- [x] Compare ordinary per-frame mapping with a bounded single-view trial. Keep one status word per frame, read them together after the timing window and report that cost separately. Keep output reuse, the GPU overflow check, clearing, tiles and shaders fixed.
- [x] Verify image hashes on both APIs. Force overflow and recovery within one batch. Reject missing, overwritten or invalid statuses. Keep the normal error path working.
- [x] Measure the 4K crossing on Vulkan and DX12 in both orders with fresh A/A controls. Check setup costs, frame time, memory and GPU spans separately. Expand only if the evidence warrants it.
- [x] Decide whether the gain justifies further work on readback. Keep the current diagnostic behaviour for ordinary callers. Review before changing tile scheduling.

#### 5H results

**Recommendation.** Keep asynchronous per-frame diagnostics. Batching showed a small median saving on both APIs, within the largest differences between identical runs. Neither backend improved at p95. Delaying fault reporting until the end of a run is a poor trade for ordinary callers. Keep batching as a supervised control. Review independent tile batches for broad glass next, where 5G recorded 2,135 passes for a single 1080p pane.

**Trial.** One release executable at `bfcd934` plus the trial, SHA-256 `11E96EB7093CD40EB99135B15188C38EFDD96B74FCF14D0CA67CA45E09C3EEBD`. A maps the four-byte report every frame. B opts one test view into `StatusBatch` after warm-up. It copies each status to a separate slot in a 512-byte buffer initialised with sentinels. After timing, read the used prefix once and replay every outcome in order. The harness requires one valid word per completed frame. The 128-slot limit protects the buffer. Excess frames resume normal reporting and invalidate the comparison. During collection the CPU can still show the last result from before the batch.

**Correctness.** All 12 batched image hashes matched 5G across `mixed-2160`, `deep-2160`, `moving-2160` and `wide-1080`. Rechecked the ordinary 4K crossing on both APIs. In `integration::oit::native_winners`, both APIs returned `0,1,1,1,0` in order. The GPU suppressed the entire failed overlay before the CPU read and restored it on recovery. The final success could not conceal the intervening failures.

**4K crossing.** [Per-process measurements](../ref/plan_00037_5h.csv) from `tools/gpu-benchmark/supervise.py` under `target/gpu-benchmark/oit5h-01/`. Run `cost::qualify` with `RWR_CAMERA_HDR=1`, `RWR_MESH_PATH=bins` and `mixed-2160-oitserial` or `mixed-2160-batchserial`. Each API used three fresh A/A pairs, then A/B, B/A, A/B. Each process measured 60 frames after 40 warm-up frames. Values below are milliseconds, with medians of run summaries. The paired change is the median of B minus A within each pair.

| API | A/A absolute gaps | A median / p95 | B median / p95 | Paired change | Faster pairs | Final read per 60 frames |
| --- | --- | --- | --- | --- | --- | --- |
| Vulkan | 0.360, 0.157, 0.049 | 8.159 / 8.728 | 7.970 / 8.753 | −0.174 | 2/3 | 0.291 |
| DX12 | 0.069, 0.690, 0.064 | 8.167 / 8.862 | 8.066 / 8.928 | −0.118 | 3/3 | 0.410 |

The final read falls outside the measured window and adds about 0.005 ms per frame on Vulkan and 0.007 ms on DX12 when amortised. One separate `oitgpu` / `batchgpu` pair per API with `RWR_SURFACE_GPU=1` showed nearly identical summed GPU spans (3.906 → 3.903 ms Vulkan, 2.551 → 2.549 ms DX12). Median CPU status encoding fell from 1.0 to 0.4 µs and 4.3 to 0.5 µs respectively. That timer covers command setup and map registration only. It excludes callbacks and waits.

All 40 supervised processes recovered within the 5G guards. Peak whole-board growth was 1,465 MiB for verification, 1,352 MiB for serial timing and 1,261 MiB for profiling. The extra allocation at the end of the window was 512 bytes on Vulkan and 64 KiB on DX12.

**Checks.** Workspace formatting, locked all-target check, release tests for both crates (180 passed, 105 ignored) and strict release compositor Clippy passed. Strict voxel Clippy still reports the 42 baseline findings and passed with the same four categories relaxed. No interactive checks or changes to production defaults.

### 5I · Independent tiles

- [x] Preserve the 5H release executable. Keep the 256 KiB fragment pool, 4× MSAA, output reuse and per-frame reporting fixed.
- [x] Group at most eight disjoint tiles. Bound concurrent use by triangle count. Give dense tiles the entire pool and preserve whole-overlay rejection. Test tails, empty bins, partial coverage and minimum budgets.
- [x] Compare crossing, deep, moving and wide image hashes with the 5H evidence on both APIs. Verify overflow and recovery.
- [x] Time the 1080p wide pane in both orders with A/A controls. Check the 4K crossing separately. Record actual batch counts, CPU encoding, GPU spans, memory and recovery.
- [x] Review whether to retain the trial before changing defaults.

#### 5I design

The render-world `TileBatching` component opts one view into the [scheduler](../../../crates/bevy_msaa_oit/src/gpu/batches.rs). Process the existing ordered bins without changing the draw keys. A 16 × 16 tile has 1,024 samples at 4× MSAA. One 32-byte record per sample occupies 32 KiB. Charge each tile at least one such block for primary slots and one more for every triangle after its first. A triangle can contribute at most once per sample. A tile exceeding this conservative bound runs alone with all 256 KiB available, so sparse coverage can still succeed. No additional limit on layers per sample.

Each batch copies a spill cursor and origins, clears disjoint heads, captures with one scissor per tile and resolves four Z slices per tile. The first vertex selects the tile. The instance index remains the triangle key. A cloud-only batch skips mesh capture. The sticky failure flag outlives every batch. At eight tiles the list allocation grows from 4,112 to 32,840 bytes. The upload needs eight bytes per tile plus four per batch. The comparison reserves 48 KiB for heads and other small buffers and budgets 12 bytes per tile on both paths.

#### 5I results

**Recommendation.** Retain independent tile batching for the experimental compositor. Keep single-tile execution as the control and automatic fallback for dense bins. All eight paired runs improved, including p95. The smallest gain in each scene exceeded that scene's observed A/A gap. The wide pane still takes about 20–22 ms in this serial fixture. Next, investigate reducing the remaining scissor and draw calls for neighbouring tiles with identical triangle lists. Preserve the per-sample depth tests, stable keys and overflow policy. Review before promotion.

**Correctness.** On the RTX 5070 Ti both backends matched all 12 tiled RGBA8 hashes from [5H](../ref/plan_00037_5h.csv), including the moving pane at its centre and both extremes. The one-tile controls matched the wide pane and crossing too. The native mixed test compared both paths in one view and exercised empty bins, exact depth ties, failure and recovery. Each API recorded the expected success, three failures and recovery. No change to the production viewer. Counts after warm-up include cloud-only tiles, which need a resolve but skip mesh capture when an entire batch is empty.

| Scene | Tiles | Batches | API | A/A gap (ms) | One tile, median / p95 (ms) | Batched, median / p95 (ms) | Median saving |
| --- | ---: | ---: | --- | ---: | ---: | ---: | ---: |
| Wide 1080p | 2,135 | 534 | Vulkan | 19.60 | 111.49 / 124.20 | 21.87 / 23.03 | 80.4% |
| Wide 1080p | 2,135 | 534 | DX12 | 0.22 | 73.15 / 77.73 | 20.06 / 22.07 | 72.6% |
| Crossing 4K | 216 | 36 | Vulkan | 0.08 | 7.85 / 8.84 | 3.36 / 3.87 | 57.2% |
| Crossing 4K | 216 | 36 | DX12 | 0.06 | 8.04 / 10.03 | 4.28 / 5.02 | 46.8% |

The two triangles of the wide pane charge two blocks per tile. Four tiles fit the pool, with three in the last batch. At 4K the moving case also scheduled 36 batches at warm-up and the deep stack scheduled 55. These two cases were checked for image parity only.

**Separate profiles.** One pair per workload, 60 fresh timestamp sets per process. Medians in ms, one tile → batched. CPU encoding and GPU tile work both fell. Serial update time also includes submission, waits and work outside the measured spans. Do not infer interactive throughput from these numbers.

| Scene | API | CPU encode | GPU tiles | GPU summed spans |
| --- | --- | ---: | ---: | ---: |
| Wide 1080p | Vulkan | 3.085 → 0.661 | 35.363 → 10.546 | 35.469 → 10.652 |
| Wide 1080p | DX12 | 3.121 → 0.685 | 18.775 → 4.742 | 18.936 → 4.896 |
| Crossing 4K | Vulkan | 0.127 → 0.034 | 3.385 → 1.084 | 3.901 → 1.601 |
| Crossing 4K | DX12 | 0.131 → 0.036 | 2.046 → 0.770 | 2.540 → 1.262 |

**Evidence.** [Per-process CSV](../ref/plan_00037_5i.csv) and local `target/gpu-benchmark/oit5i-01/`. Revision `5a85c1d` plus trial. Release test executable SHA-256 `AE1A57E1937D6376DE05526593B62D71A7A7A4499D953D8D8F493F86F32B8010`. Use the 5H supervisor and environment with `cost::qualify`, suffixes `oit` / `tiles` for images, `oitserial` / `tileserial` for timings and `oitgpu` / `tilegpu` for profiles. Both sides share the updated shader and differ in tile grouping. Two fresh A runs, then AB and BA with 40 warm-up and 60 measured frames per process. Report medians of the two run summaries and the percentage reduction in median time. Two pairs provide directional evidence on one card. The 1080p and 4K scenes differ in coverage.

All 46 processes recovered under the same guards. Peak whole-board growth was 1,469 MiB for the 14 correctness checks, 1,337 MiB for the 24 serial runs and 1,256 MiB for the eight profile runs. End-of-window allocator readings matched within each profile pair. These readings exclude transient allocations released before the boundary.

**Final checks.** `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked`, `cargo test --release -p bevy_msaa_oit --locked` (16 passed), `cargo test --release -p bevy_voxel_anim --lib --locked` (167 passed, 105 ignored) and strict release compositor Clippy passed. Strict voxel Clippy reports the same 42 baseline findings. It passed with the four previously documented categories relaxed for that invocation. After extracting two test helpers and adjusting an empty-list assertion, release executable `D99D6AAB8D7DB18A6BB22A5817109FCCBD5B4660B4B706EF68C1465EB413223E` repeated both workloads on Vulkan and DX12. All four hashes and batch counts matched and all four processes recovered under `target/gpu-benchmark/oit5i-final/`. No interactive checks.

### 5J · Combine neighbouring tiles

Keep [5I](#5i-results) as the experimental baseline. **A** combines neighbouring tiles into horizontal runs so the CPU issues fewer scissors and draws within a batch. **D** increases the reusable fragment pool and concurrent tile capacity so the GPU needs fewer capture and resolve passes. They complement each other. A larger batch also gives a run more room before the batch boundary cuts it short. Measure each independently before combining them.

For four consecutive tiles with the same two triangle IDs, 5I sets four scissors and issues eight draws. A single horizontal run needs one scissor and two draws. Consecutive IDs could then share one instanced draw. All four tiles still own independent sample lists and resolve the same pixels. This example predicts command counts only.

#### 5J.1 · Horizontal runs

- [x] Keep the [5I scheduler](../../../crates/bevy_msaa_oit/src/gpu/batches.rs), 256 KiB pool, eight-tile cap and batch boundaries fixed. Within each batch, combine consecutive 16 × 16 tiles only when they touch horizontally, share a row and have identical ordered triangle IDs. Break at gaps, row ends, empty bins or differing lists. Keep singletons valid.
- [x] In [capture](../../../crates/bevy_msaa_oit/src/gpu.rs), scissor once per run and clip to the viewport. Pass the first slot to the [shader](../../../crates/bevy_msaa_oit/src/mesh.wgsl). Derive the slot from the pixel’s horizontal offset in the run, then use that tile’s origin for its sample head. Leave depth tests, draw keys, shared spill, cloud-only resolves and the sticky failure flag intact.
- [x] Test run boundaries, partial edge tiles, sparse gaps, equal sets in different orders and mixed cloud coverage. Count tiles, batches, runs, scissor changes and actual draw calls. Confirm unchanged batch counts and image hashes before adding instancing.

##### 5J.1 results

**Capture.** The [run iterator](../../../crates/bevy_msaa_oit/src/gpu/batches.rs) walks each existing batch without allocating another list. The first vertex still identifies the first local slot. The fragment shader uses the horizontal pixel offset divided by 16 to select the owning slot and the remainder to address that tile. The control and trial use the same shader. Only the trial joins neighbouring lists and skips redundant scissors on empty bins. Neither path instances triangles.

**Correctness.** All 12 trial images and 12 control images matched the [5I hashes](../ref/plan_00037_5i.csv) on their respective backends. Both APIs passed the native mixed test including overflow rejection and recovery. The post-warm-up counts agreed across APIs. The moving row describes the centre pose. Its two extremes also matched.

| Scene | Tiles / batches | Nonempty runs | Scissor changes | Draws |
| --- | ---: | ---: | ---: | ---: |
| Wide 1080p | 2,135 / 534 | 2,135 → 560 | 2,135 → 560 | 4,270 → 1,120 |
| Crossing and moving 4K | 216 / 36 | 65 → 26 | 139 → 26 | 125 → 50 |
| Deep stack 4K | 216 / 55 | 22 → 22 | 22 → 22 | 528 → 528 |

Row boundaries split some wide batches into multiple runs. The wide pane uses 73.8% fewer draws. In mixed batches the control can set a scissor for an empty tile without drawing it. Dense mesh tiles still run alone with access to the full pool.

**Serial timing.** Medians of the two run summaries in ms. A uses the 5I schedule with one scissor per tile in a capture pass. B uses horizontal runs. A/A is the absolute difference between two fresh A medians. The final two columns are separate profiles, one pair per workload. The GPU tile interval includes capture and resolve.

| Scene | API | A/A | A median / p95 | B median / p95 | CPU encode A → B | GPU tiles A → B |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Wide 1080p | Vulkan | 0.598 | 21.907 / 24.689 | 21.170 / 22.378 | 0.673 → 0.614 | 10.562 → 10.074 |
| Wide 1080p | DX12 | 0.177 | 20.132 / 23.429 | 20.255 / 22.713 | 0.668 → 0.627 | 4.780 → 4.956 |
| Crossing 4K | Vulkan | 0.053 | 3.337 / 3.835 | 3.238 / 3.690 | 0.039 → 0.031 | 1.088 → 1.055 |
| Crossing 4K | DX12 | 0.035 | 3.762 / 4.637 | 3.773 / 4.970 | 0.033 → 0.031 | 0.772 → 0.773 |

**Recommendation.** Carry runs into 5J.2 as an opt-in variant. Keep 5I as the baseline. Vulkan medians improved in both orders for both scenes, by about 3%. DX12 wide results split by order and the small median changes in both DX12 scenes fell within the A/A gaps. The 4K DX12 p95 rose by 0.333 ms. Recheck it with instancing before adoption. One card and two pairs give directional evidence only. Grouping reduces CPU encoding work but leaves pass boundaries, fragment coverage and resolve work unchanged.

**Reproduction.** [Per-process evidence](../ref/plan_00037_5j1.csv) and local `target/gpu-benchmark/oit5j1-01/`. Revision `80569ab` plus trial, RTX 5070 Ti, release executable SHA-256 `2729D261386AEB321AB20315E03B393C0506E3AF456ABF4CF2014D217FC4E725`. Use the 5I supervisor, guards and environment. In `cost::qualify` use suffixes `tiles` / `runs` for images, `tileserial` / `runserial` for serial timings and `tilegpu` / `rungpu` for profiles. For each scene and backend run A/A, AB, BA, then a separate profile pair. Measure 60 frames after 40 warm-up frames. The two modes share the shader and instrumentation, so this isolates grouping within the new binary.

All 50 processes recovered. Peak board growth was 1,534 MiB for 18 checks, 1,296 MiB for 24 serial runs and 1,252 MiB for eight profiles. Final allocator readings matched within each profile pair. Workspace formatting and locked all-target check passed. Release tests passed for the compositor (18) and voxel library (167, with 105 ignored). Strict release compositor Clippy passed. Strict voxel Clippy still reports the same 42 findings and passed with only the four documented baseline categories relaxed. No interactive checks or changes to viewer defaults.

#### 5J.2 · Instance consecutive triangles

- [x] Split each ordered list into maximal consecutive ID ranges. Issue one instanced triangle draw per range, retaining the first instance as the original triangle ID. Keep the run’s first slot in the vertex range. Never sort, fill gaps or renumber depth ties.
- [x] Compare runs alone with runs plus instancing at 256 KiB. Test non-zero first IDs, gaps, singletons, equal depths and deep replay. Record the extra CPU work and draws saved.

##### 5J.2 results

**Recommendation.** Keep instancing optional for the combined comparison. The 12-layer stack dropped from 528 draws to 22 and improved by about 3.2% on Vulkan. The wide Vulkan pane regressed by 3.6% in both orders, with GPU tile time rising from 10.291 to 11.032 ms. The crossing regressed slightly on Vulkan. DX12 changes in median frame time were smaller than their A/A gaps. The DX12 crossing p95 fell by 0.098 ms in this comparison. Keep 5I as the baseline.

[Measurements](../ref/plan_00037_5j2.csv). A uses horizontal runs. B also instances consecutive triangle keys, preserving each run’s vertex range. Both use the same shader, 256 KiB pool and batch counts. Times in ms are medians of two run summaries. CPU encoding includes range detection and draw submission. A separate profile pair isolates the GPU tile interval.

| Scene | API | Draws A → B | A/A gap | A median / p95 | B median / p95 | CPU encode A → B | GPU tiles A → B |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Wide 1080p | Vulkan | 1,120 → 560 | 0.093 | 21.365 / 22.210 | 22.142 / 22.896 | 0.593 → 0.597 | 10.291 → 11.032 |
| Wide 1080p | DX12 | 1,120 → 560 | 0.297 | 19.971 / 21.253 | 20.152 / 21.577 | 0.627 → 0.613 | 4.961 → 4.915 |
| Crossing 4K | Vulkan | 50 → 26 | 0.028 | 3.273 / 3.963 | 3.308 / 3.979 | 0.031 → 0.030 | 1.058 → 1.084 |
| Crossing 4K | DX12 | 50 → 26 | 0.052 | 3.764 / 4.408 | 3.787 / 4.310 | 0.032 → 0.032 | 0.774 → 0.772 |
| Deep 4K | Vulkan | 528 → 22 | 0.098 | 4.542 / 5.304 | 4.395 / 5.010 | 0.042 → 0.036 | 1.939 → 1.908 |
| Deep 4K | DX12 | 528 → 22 | 0.169 | 5.010 / 5.559 | 5.049 / 5.750 | 0.044 → 0.036 | 1.605 → 1.611 |

**Checks.** All 24 control and trial images matched 5I. Both native tests passed, including equal depths, deep replay, transition from an 8 MiB pool to the 32 KiB minimum, whole-overlay rejection and recovery. All 66 supervised processes recovered. The release suite passed 19 compositor and 167 voxel tests, with 105 ignored. Formatting, locked workspace check and strict compositor Clippy passed. Voxel Clippy retained 42 baseline findings and passed with the four documented categories relaxed.

**Reproduction for 5J.2 and 5J.3.** Revision `80569ab` plus 5J.1–3, one RTX 5070 Ti release executable SHA-256 `DCC973666887ED77E2F610106FC37E441ABDF520FEADE73E00CB58E4EDB0DD15`. Use the 5J.1 supervisor and environment with peak 4,128 MiB, resize overlap 1,040 MiB and reserve 2,048 MiB. Local 5J.2 logs under `target/gpu-benchmark/oit5j23-01/`. Compare `runs` / `inst`, `runserial` / `instserial` and `rungpu` / `instgpu` with the same A/A, AB, BA and profile protocol as 5J.1.

#### 5J.3 · Scale the reusable pool

- [x] Test D alone against 5I first. Measure 256 KiB, 8 MiB and 2 MiB in that order, then narrow the search with 512 KiB, 1 MiB or 4 MiB as warranted. Compare measured batch counts with the expected capacity for two triangles per tile.
- [x] Extend the Rust and WGSL origin tables, head offsets, spill cursor and dispatch bounds together. Beyond 512 KiB the current eight-slot limit already caps the two-triangle case. Validate device limits and account for 4 KiB of heads per concurrent tile, headers, active views and resize overlap before admission.
- [x] Preserve the dense single-tile fallback and per-frame diagnostics. Force overflow with a constrained budget even when larger pools would hide it. Confirm whole-overlay rejection and recovery. Shortlist the smallest capacity that captures a repeatable benefit on both APIs.

##### 5J.3 results

**Capacity.** With a fixed pair of triangles per tile, 256 KiB through 8 MiB accommodate 4, 8, 16, 32, 64 and 128 tiles as the budget doubles. A dense bin that exceeds the conservative estimate still runs alone. Each sample keeps its own head and all tiles share spill storage after their primary records. The header now occupies 1,032 bytes, including 128 origins. The CPU checks the pool and list binding sizes and up to 512 workgroups in Z before allocation. The shader addresses the active prefix. The default 256 KiB pool still admits at most eight tiles.

**Memory.** Per active view, the pool plus worst-case heads grows from 256 KiB + 32 KiB to 8 MiB + 512 KiB, a difference of 8.22 MiB. At 2 MiB allow 256 KiB for heads. Actual list size follows the largest scheduled batch. Charge the header, per-tile upload, triangles and status separately. The single-view test reserves an extra 32 MiB for peak growth and 16 MiB for resize overlap relative to 5I. For simultaneous views count every pool and any old resources still in flight. This sweep does not qualify concurrent views or resize performance.

**Method.** Use the 5J.2 build with 5I’s per-tile draws and per-frame diagnostics. Both horizontal merging and instancing are off. Append the pool in KiB to `tiles`, `tileserial` or `tilegpu`, for example `wide-1080-tileserial-8192`. Omit the suffix for 256 KiB. Run the wide pane at 256 KiB, 8 MiB, 2 MiB and in reverse, then compare 4 MiB with 8 MiB in both orders. At 4K include 4 MiB in the first sweep. Finally compare 512 KiB and 1 MiB in both orders. Use 40 warm-up and 60 measured frames per process. Report the median of run medians and run p95s. Each cell has two runs except wide 8 MiB with four. These are directional serial measurements on one card. Save matched A/A controls and the combined comparison for 5J.4.

**Pool sweep.** Serial median / p95 in ms. The wide pane retained 4,270 draws and the crossing retained 125 draws at every capacity.

| Pool | Wide batches | Vulkan wide | DX12 wide | Crossing batches | Vulkan crossing | DX12 crossing |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 256 KiB | 534 | 21.969 / 22.911 | 20.056 / 21.106 | 36 | 3.365 / 3.883 | 3.807 / 4.552 |
| 512 KiB | 267 | 12.181 / 12.880 | 11.687 / 12.539 | 18 | 2.730 / 3.304 | 3.267 / 3.823 |
| 1 MiB | 134 | 6.854 / 7.560 | 7.081 / 10.878 | 9 | 2.368 / 2.950 | 3.384 / 3.982 |
| 2 MiB | 67 | 4.329 / 5.065 | 4.653 / 8.318 | 5 | 2.222 / 2.800 | 2.854 / 3.286 |
| 4 MiB | 34 | 3.120 / 3.832 | 3.965 / 9.721 | 3 | 2.154 / 2.740 | 2.813 / 3.420 |
| 8 MiB | 17 | 2.441 / 2.921 | 3.028 / 3.540 | 2 | 2.096 / 2.709 | 3.184 / 3.803 |

**Recommendation.** Shortlist 8 MiB for wide glass and 2 MiB for the smaller 4K crossing. 512 KiB is the smallest tested increase that helped both workloads on both APIs. The 8 MiB wide median fell by 88.9% on Vulkan and 84.9% on DX12 relative to 256 KiB. At 4K, DX12 took 3.587 and 2.781 ms at 8 MiB, compared with 2.852 and 2.856 ms at 2 MiB. The latter also had the lowest DX12 crossing p95. Recheck variability before choosing a general default. Keep the 256 KiB control. Do not infer a universal threshold from two coverage patterns.

**Profile checks.** At 256 KiB → 8 MiB, one separate profile pair per scene and backend gave these median times in ms. The CPU and GPU intervals both decreased with fewer batches.

| Scene | API | CPU encode | GPU tile passes | GPU summed spans |
| --- | --- | ---: | ---: | ---: |
| Wide 1080p | Vulkan | 0.681 → 0.070 | 10.807 → 0.667 | 10.912 → 0.768 |
| Wide 1080p | DX12 | 0.676 → 0.070 | 4.766 → 0.481 | 4.923 → 0.636 |
| Crossing 4K | Vulkan | 0.033 → 0.010 | 1.084 → 0.354 | 1.604 → 0.872 |
| Crossing 4K | DX12 | 0.034 → 0.011 | 1.015 → 0.456 | 1.887 → 0.948 |

**Evidence.** [Per-process measurements](../ref/plan_00037_5j3.csv) and local `target/gpu-benchmark/oit5j3-01/`. All 32 image hashes matched 5I, including the moving and deep scenes at maximum capacity. At 8 MiB the deep stack ran in three batches and the moving pane in two at warm-up. The same executable exercised forced overflow and recovery in [5J.2](#5j2-results). All 88 processes recovered. Peak board growth reached 1,474 MiB during 28 verification runs, 1,256 MiB during 52 serial runs and 1,252 MiB during eight profiles. End-of-window allocator totals were identical across the profile pairs. Those readings do not measure transient pool allocations.

#### 5J.4 · Compare the combined approach

- [x] Compare 5I, A alone, A plus instancing, D alone, A + D and the full combination. Use the same release build and matched cameras. Check [5I hashes](../ref/plan_00037_5i.csv) for wide, crossing, moving and deep scenes on Vulkan and DX12. Include the native overflow and recovery test.
- [x] Use the [GPU benchmark harness](../archive/plan_00036_gpu_benchmark_harness.md#review-log) with revised memory estimates. Prioritise wide 1080p and the 4K crossing. Repeat A/A controls and alternate comparison order. Report serial median and p95, separate CPU grouping and encoding times, GPU tile and blend spans, command counts, peak memory and recovery.
- [x] **Review before adoption.** Select the simplest configuration with repeatable gains and unchanged output. Record the chosen pool budget, tile limit, fallbacks and any backend differences. Keep production defaults unchanged. Defer rectangular grouping and GPU-generated groups until the remaining bottleneck is clear.

##### 5J.4 results

**Approved.** Carry A + D forward in the experimental provider. Use horizontal runs with 8 MiB for the wide pane and 2 MiB for the crossing. The respective batch limits are 128 and 64 tiles. The scheduler admits fewer when list storage requires it. Keep 256 KiB and the eight-tile cap as the low-memory control. Keep instancing opt-in for deep stacks. Defer rectangles and GPU grouping.

**Why.** Most of the gain came from fewer batches. For wide glass, adding horizontal runs to the large pool saved 4,168 draws and reduced median CPU encoding from 69 to 24 µs on Vulkan and 69 to 25 µs on DX12. The serial median improved in both orders on both APIs. The DX12 gain was smaller than the control gap. Halving the last 102 draws with instancing gave no repeatable improvement. For the crossing the GPU tile cost barely changed with grouping. The Vulkan advantage reversed in one order. On DX12, grouping lowered the median by 0.030 ms but raised p95 by 0.112 ms relative to D alone. Keep one grouping policy for now.

**Correctness.** All 72 RGBA8 hashes matched the [5I reference](../ref/plan_00037_5i.csv) on their respective backends. Each configuration covered the wide pane, crossing, deep stack and three positions of the moving pane. Each native test rejected all three forced overflows and displayed the next valid frame. Retain singleton draws for incompatible neighbours, the isolated batch for an over-budget tile and whole-overlay rejection on overflow. Even with extra capacity, the 12-layer stack needed 13 batches. Instancing reduced its grouped draws from 264 to 11. Only image parity and command counts were tested for that stack here.

**Serial results.** Times in ms. Each column reports the median of two process medians and the median of their p95s. A joins matching tiles horizontally. D increases the pool from 256 KiB to 8 MiB for wide 1080p or 2 MiB for the 4K crossing. Command counts agreed across APIs.

| Scene | Configuration | Batches | Scissors | Draws | Vulkan median / p95 | DX12 median / p95 |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Wide | 5I | 534 | 2,135 | 4,270 | 22.216 / 22.896 | 20.150 / 21.421 |
| Wide | A | 534 | 560 | 1,120 | 21.404 / 22.349 | 20.030 / 21.200 |
| Wide | A + instancing | 534 | 560 | 560 | 22.219 / 23.022 | 20.107 / 21.134 |
| Wide | D | 17 | 2,135 | 4,270 | 2.435 / 2.946 | 2.901 / 3.443 |
| Wide | A + D | 17 | 51 | 102 | 2.217 / 2.751 | 2.692 / 3.049 |
| Wide | A + D + instancing | 17 | 51 | 51 | 2.346 / 2.935 | 2.683 / 3.156 |
| Crossing | 5I | 36 | 139 | 125 | 3.348 / 3.964 | 3.787 / 4.389 |
| Crossing | A | 36 | 26 | 50 | 3.328 / 3.693 | 3.776 / 4.388 |
| Crossing | A + instancing | 36 | 26 | 26 | 3.318 / 3.955 | 3.885 / 4.509 |
| Crossing | D | 5 | 216 | 125 | 2.301 / 2.983 | 2.814 / 3.295 |
| Crossing | A + D | 5 | 15 | 28 | 2.196 / 2.665 | 2.784 / 3.407 |
| Crossing | A + D + instancing | 5 | 15 | 15 | 2.197 / 2.668 | 2.832 / 3.392 |

**Control variation.** The absolute gaps between repeated per-tile A/A medians at 256 KiB and the larger capacity were 0.098 and 0.038 ms for wide Vulkan, 0.014 and 0.283 ms for wide DX12, 0.014 and 0.002 ms for crossing Vulkan and 0.090 and 0.013 ms for crossing DX12. These are noise checks on a single RTX 5070 Ti. Two trials cannot establish small effects or predict interactive FPS.

**Profiles.** Each cell shows Vulkan / DX12 medians. Planning includes header construction. Grouping replays the same scissor and draw ranges on warm data without emitting commands. Encoding includes normal grouping. Keep the replay estimate separate from encoding. Each profile collected 60 fresh GPU samples with no missing timestamps.

| Scene | Configuration | CPU plan (µs) | CPU grouping (µs) | CPU encode (µs) | GPU tiles (ms) | GPU blend (ms) |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Wide | 5I | 26.9 / 25.1 | 4.1 / 4.3 | 647.4 / 680.6 | 10.675 / 4.764 | 0.060 / 0.127 |
| Wide | A | 25.9 / 25.5 | 5.3 / 5.2 | 611.2 / 618.9 | 10.344 / 4.954 | 0.060 / 0.127 |
| Wide | A + instancing | 27.2 / 25.9 | 5.6 / 5.5 | 601.8 / 597.6 | 11.001 / 5.094 | 0.060 / 0.228 |
| Wide | D | 23.3 / 22.8 | 3.5 / 3.5 | 69.2 / 68.5 | 0.663 / 0.518 | 0.059 / 0.230 |
| Wide | A + D | 22.6 / 21.6 | 3.4 / 3.5 | 24.0 / 25.2 | 0.656 / 0.487 | 0.059 / 0.127 |
| Wide | A + D + instancing | 23.3 / 21.5 | 3.5 / 3.5 | 23.7 / 26.1 | 0.655 / 0.490 | 0.059 / 0.127 |
| Crossing | 5I | 3.6 / 3.5 | 0.6 / 0.7 | 33.7 / 34.9 | 1.084 / 0.772 | 0.434 / 0.423 |
| Crossing | A | 3.5 / 3.7 | 0.8 / 0.9 | 31.0 / 32.4 | 1.060 / 0.774 | 0.435 / 0.423 |
| Crossing | A + instancing | 3.7 / 3.5 | 0.8 / 0.9 | 30.6 / 31.2 | 1.086 / 0.774 | 0.435 / 0.424 |
| Crossing | D | 3.0 / 3.2 | 0.6 / 0.6 | 12.8 / 14.1 | 0.419 / 0.485 | 0.435 / 0.425 |
| Crossing | A + D | 3.1 / 3.2 | 0.8 / 0.8 | 9.6 / 11.3 | 0.418 / 0.484 | 0.435 / 0.424 |
| Crossing | A + D + instancing | 3.1 / 3.1 | 0.8 / 0.8 | 9.2 / 11.2 | 0.417 / 0.484 | 0.435 / 0.424 |

**Reproduction.** [Per-process evidence](../ref/plan_00037_5j4.csv) and local `target/gpu-benchmark/oit5j4-01/`. Release test binary built from `974fb6a` plus profiling changes, SHA-256 `5ffc4cfe991c2f5005c913f5b292f52fe36e18ca21e102a0b710b87ed9e84363`. Use the [5J.3](#5j3-results) harness and `cost::qualify` with `RWR_CAMERA_HDR=1`, `RWR_MESH_PATH=bins` and 4× MSAA. For each scene and API, repeat both per-tile controls twice. Run the six configurations in table order then reverse on Vulkan, reverse then forward on DX12. Use `tileserial`, `runserial` and `instserial` with 40 warm-up and 60 measured frames. Run separate `tilegpu`, `rungpu` and `instgpu` profiles with `RWR_SURFACE_GPU=1`. Append `-8192` or `-2048` to the case for D.

**Memory.** Supervisor allowances were 4,128 MiB peak growth, 1,040 MiB resize overlap and 2,048 MiB reserve. All 138 processes recovered. Peak whole-board growth reached 1,610 MiB during 50 verification processes, 1,260 MiB during 64 serial runs and 1,342 MiB during 24 profiles. All 88 timed and profiled runs reported identical allocator totals at the start and end of their own measurement window. The readings do not measure transient per-view allocations. Use the [5J.3 memory estimates](#5j3-results) when budgeting concurrent views.

## Review log

| Checkpoint | Evidence | Decision |
| --- | --- | --- |
| A · Contract | `230ea61` plus Stage 1 tests · [results](#stage-1-results--230ea61-plus-the-test-changes) | Approved the per-sample reference, stable ties, unlit alpha scope and whole-view fallback. Proceed to mesh capture. |
| B · Capture | `a2b338e` plus Stage 2 tests · [4× results](#22-and-23-results--a2b338e-plus-trials) | Approved 4× per-sample lists for E. Retain D for distinct depths and C as a negative control. |
| C · Ordering | `4c788e0` plus [crossing trials](#submission-order-and-cloud-rasters) · 96 comparisons passed | Approved linked lists, the private eight-key network with exact fallback, the cloud-only route and deferral of shared staging. |
| 4D · Coverage | [Mask and depth trials](#4d--coverage-masks-and-depth-reconstruction) | Approved restricted masks and hardware per-sample depth for general geometry. Investigate [four exact depths](#optional-follow-up--four-exact-depths) after measuring tile pressure. |
| 4E · Tile batching | [Spill, parity and timings](#4e-timing-and-recommendation) | Approved 16 × 16 with shared spill. Retain restricted masks and defer four-depth packing. |
| 4F · Bevy meshes | [Offscreen verification](#4f-results--bc620d0-plus-trial) | Correct ordering on both APIs. Retain the ordinary control for 4G. |
| D · Integration | [4G results](#4g-results--3f921cf-plus-trial) · all image pairs within two levels | Approved experimental opt-in per view and participant, whole-view rejection on failure and unchanged production defaults. |
| 4H · CPU preparation | [Matched comparisons](#4h-results--d5d6c82-plus-trial) | Approved A as the reference. Keep B opt-in for further experiments. |
| 5A · Crate boundary | [Checks and ownership](#5a-results) · `a3474e4` plus 5A | Crate boundary, camera settings and mesh opt-in approved. Proceed to 5B. |
| 5B · Mesh-only | [Supervised checks](#5b-results) · `3383e33` plus 5B | Both backends passed. Review before adding compact cloud input. |
| 5C.1–2 · Shader boundary | [Shader validation and GPU control](#5c-shader-results) · `1504f11` plus changes | Shader boundary and group 1 approved. Proceed to native bindings. |
| 5C.3 · Native buffers | [Mixed and mesh controls](#5c3-native-winner-results) · `c400f8a` plus changes | Vulkan and DX12 matched Stage 4F. |
| 5C.4 · Shared composition | [Per-view routing and overflow](#5c4-shared-composition-results) · `fa2ef4d` plus changes | All four runs passed. |
| 5C.5 · Limits and independence | [Stack, point pages and separate builds](#5c5-limits-and-independence-results) · `a1e3d8c` plus changes | 5C verified on both backends. Begin 5D at 256². |
| 5D · Parity and recovery | [24 image pairs, live rejection and PNG checks](#5d-results) · `0421b67` plus changes | Approved at `265f106`. Keep the two paths as the 5E baseline. |
| 5E · Provider interface | [Provider parity, CPU cost and camera isolation](#5e-results) · `265f106` plus changes | Approved at `f1b70e9`. Proceed to 5F. |
| E · Reuse and upstream | [5F comparison](#5f--benchmark-and-review-reuse) · `f1b70e9` plus trial | Approved. Keep the crate private and the provider experimental. Investigate per-view output reuse first. |
| 5G · Output reuse | [Matched comparison](#5g-timings) · `cf8095a` plus trial | Approved. Retain per-view output reuse and investigate status readback next. |
| 5H · Status readback | [Matched comparison](#5h-results) · `bfcd934` plus trial | Approved. Retain per-frame diagnostics. Investigate batching independent tiles for broad glass next. |
| 5I · Independent tiles | [Matched comparison](#5i-results) · `5a85c1d` plus trial | Approved. Retain bounded batching as the experimental baseline and keep the single-tile control. Proceed to [5J](#5j--combine-neighbouring-tiles). |
| 5J.1 · Horizontal runs | [Counts and timings](#5j1-results) · `80569ab` plus trial | Verified. Carried horizontal runs into 5J.2 with 5I as the baseline. |
| 5J.2 · Instancing | [Instancing results](#5j2-results) · `80569ab` plus trial | Approved as an optional comparison. Lower draw counts did not consistently reduce frame times. |
| 5J.3 · Pool capacity | [Pool sweep](#5j3-results) · same build | Approved for 5J.4. Use 8 MiB for wide glass and 2 MiB for the crossing. Keep the 256 KiB control. |
| 5J.4 · Combined comparison | [Results](#5j4-results) · `974fb6a` plus profiling | Approved A + D for the experimental provider on both backends. Keep instancing optional for deep stacks and retain the 256 KiB control. |
