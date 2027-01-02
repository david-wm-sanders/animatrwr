# animatrwr — Surface storage for point clouds

> **Historical commands.** Use revision `62f9a5c` for the historical surface cost, budget and ordering filters. See [Plan 42’s filter inventory](../ref/plan_00042_renderer_inventory.md#exceptions-to-the-family-defaults). Use `2123fd6` for the camera background and occupancy trials retired in [4C.1](../ref/plan_00042_renderer_inventory.md#stage-4c1-review). Use `2123fd6` for the padded D.6 output, `moving_retention` and the non-hybrid `repeated_zoom` cases retired in [4C.3](../ref/plan_00042_renderer_inventory.md#stage-4c3-review).

**Status** — Closed at `0602958` · [Checkpoint D approved](#7d--handover) · [Shared output verified](#shared-output)

Retain the 8-byte compact winners and shared output for offscreen research. The shaded control remains available. Production integration is a separate decision. [Plan 37](plan_00037_unified_transparency.md#stage-3--merge-by-sample) owns mixed GPU composition and [verification of the mesh storage estimates](plan_00037_unified_transparency.md#stage-4--bound-cost-and-verify-integration). Unchecked research items below remain deferred, including disjoint grouping, additional hardware and cross-backend investigations.

How can a viewer see one ghost through another without seeing either ghost’s internal voxels? Follow the [renderer’s surface opacity contract](../../../crates/bevy_voxel_anim/docs/render-architecture.md#surface-opacity-contract). Preserve one winner per translucent cloud instance per sample, then blend in depth order. Keep 32-bit ownership and depth throughout the first comparison.

## Starting point

[Plan 18 · 7C.7A](plan_00018_voxel_rendering.md#architecture-review) proposes the first live surface. These resources serve different purposes.

| Resource | What survives at each sample? |
| --- | --- |
| Bevy opaque colour and depth | The scene behind the fading cloud, provided the cloud was excluded from opaque rendering |
| [High visibility scratch](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/visible.wgsl) | A depth estimate used to conservatively retain points. The per-point masks do not identify a unique winner per sample |
| [Offline reference](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/probe/replay.rs) | Exact hardware ownership and depth for diagnostic comparisons |
| Proposed live effect surface | One winning point and layer in `R32Uint` and its hardware depth in `Depth32Float`, both at 4× MSAA |

**Single-character baseline.** For 7C.7B use one viewport-sized pair for one fading character. Keep the opaque scene in Bevy’s attachments. Exclude the fading character from opaque depth and High’s shared occluders. A fully faded torso reveals the scene behind it. Its own deeper voxels stay hidden.

**Multiple clouds · A → C.** [Plan 18 · 7C.7D](plan_00018_voxel_rendering.md#7c7d--verify-high-and-measure-cost) starts with hardware depth and compute composition (A). Establish the reference first, then pack hardware attachments into an atlas. Later move winner selection into tiled compute (C). The original storage option D describes the sparse layout for that comparison. Keep the same instance, point, outline and depth semantics across both implementations.

## Research stages

| Stage | Question | Status |
| --- | --- | --- |
| 1 | [Measure the shared surface](#stage-1--measure-the-shared-surface) | [1080p measured](#3e5c-results) · [4K measured](#3e5d-results) |
| 2 | [Establish the overlap reference](#stage-2--establish-the-overlap-reference) | [Reference approved](plan_00018_voxel_rendering.md#7c7d2-results) · [Slot reuse verified](#before-3a--verify-instance-identity) |
| Pre-3A | [Compare linear composition over opaque samples](#explicit-linear-composition-over-a-sampleable-background) | Experiment complete · Native DX12 discrepancy open |
| Pre-3A | [Route the camera’s opaque draws](#sampleable-camera-colour) | Complete · Native blending into linear camera colour passed both backends |
| Pre-3A | [Validate linear camera colour](#pre-3a--validate-linear-camera-colour) | [Adopted in 0.5.1](#camera-adoption-review) |
| 2A | [Pack hardware surfaces into an atlas](#stage-2a--pack-hardware-surfaces-into-an-atlas) | [7C.7D.6 accepted as baseline](plan_00018_voxel_rendering.md#7c7d6-results) |
| 3 | [Prototype sparse tiled independent surfaces](#stage-3--prototype-sparse-tiled-independent-surfaces) | Complete |
| 3A | [Batch winner gathering](#3a--batch-winner-gathering) | [Accepted as 3B baseline](#3a-results) |
| 3B | [Index candidates by screen tile](#3b--index-candidates-by-screen-tile) | [16 × 16 for full-grid trials](#3b-results) |
| 3C | [Compact the compositor output](#3c--compact-the-compositor-output) | [Accepted](#3c-results) · 16 bytes per sample |
| 3C.2 | [Investigate packed RGBA16F](#3c2--investigate-packed-rgba16f) | [Accepted for 3D](#3c2-results) · 8 bytes per sample |
| 3D | [Evaluate sparse allocation](#3d--evaluate-sparse-allocation) | [1080p comparisons complete](#3d2-paired-timings) · [Tile demand](#tile-demand-before-3e) |
| 3E | [Verify moving scenes](#3e--verify-moving-scenes) | [Moving overlap](#3e2--continuous-motion-and-invalidation) and [retention](#3e3--retained-memory-after-a-close-up) measured through 1080p |
| 3E.4 | [Returning to close-up](#3e4--returning-to-close-up) | [Basic hybrid approved](#3e4-decision) · [20 of 20 timing runs accepted](#3e4-reverse-round) |
| 3E.5 | [Remaining motion checks](#3e5--remaining-motion-checks) | [Limits checked](#3e5a-results) · [Motion parity passed](#3e5b-results) · [1080p cost and coverage](#3e5c-results) · [4K dispatch choices retained](#3e5d-results) |
| Dispatch A | [Restrict compositor dispatch](#experiment--restrict-compositor-dispatch) | [Single-character baseline and general reference](#dispatch-a-results) |
| Dispatch B | [Skip empty candidate tiles](#dispatch-b--skip-empty-candidate-tiles) | Control for measuring the output clear |
| Dispatch B2 | [Guard the blend with the tile directory](#dispatch-b2--guard-the-blend-with-the-tile-directory) | Accepted for partial and full grid trials |
| 3E.5E | [Hardware visibility](#3e5e--hardware-visibility) | Fixed comparison accepted |
| 3E.5F | [Adopt hardware winner draws](#3e5f--adopt-hardware-winner-draws) | Adopted · Vulkan and DX12 verified |
| 3E.5G | [Per-view winner budgets](#3e5g--per-view-winner-budgets) | Verified · Vulkan and DX12 |
| 4 | [Group disjoint coverage](#stage-4--group-disjoint-coverage) | Deferred · [4K evidence](#3e5d-results) |
| 5A | [Correctness](#5a--correctness) | [Verified](#5a-results) |
| 5B | [Performance](#5b--performance) | [Measured](#5b-results) |
| 5C | [Integration](#5c--integration) | [Ordering limit recorded](#5c-results) |
| 5D | [Review](#5d--review) | Complete · Checkpoint B approved |
| 6 | [Resolution-aware winner budgets](#stage-6--resolution-aware-winner-budgets) | [6A verified](#6a--admission) · [6B verified](#6b--shared-budget) · [6C.1 verified](#6c1-results) · [6C.2 verified](#6c2-results) · [7B verified](#7b-results) · [6D verified](#6d-results) · Checkpoint C approved |
| 7 | [Compact winner records](#stage-7--compact-winner-records) | [7A CPU checks passed](#7a--layout-and-decode) · [7B verified on GPU](#7b-results) · [7C verified](#7c-results) · [7D](#7d--handover) approved · [Shared output](#shared-output) |
| Related | [Unified transparency](plan_00037_unified_transparency.md) | Separate research with Plans 25 and 27 |

## Stage 1 — Measure the shared surface

- [x] Start from the [7C.7B single-character measurements](plan_00018_voxel_rendering.md#7c7b--fade-one-character). During the atlas trial compare disabled effects, full-screen composition and a conservative screen-space scissor at 1080p and 4K. Include a distant cloud, a close-up and a busy grid. Verify that views outside the trial incur no extra passes.
- [x] Report allocated bytes, sampled memory peaks during resize, clears, shading and resolve time separately. [Record the limits of the residency measurements](#3e5d-results). A scissor can reduce shading while the full allocation and resolve remain. Record High's scratch separately.

At 4× MSAA the additional pair costs 32 bytes per pixel, about **63.3 MiB at 1080p** or **253.1 MiB at 4K** per affected view before allocation overhead. A shared pair has the same size for one or many participating clouds.

Keep the single-character baseline available for comparison. Record whether capacity, bandwidth or shading dominates each case.

## Stage 2 — Establish the overlap reference

- [x] Render two instances of the same model into separate full-resolution reference pairs. Test separated, crossing and intersecting silhouettes, reverse the camera and include a foreground blocker. Use distinct colours to reveal ordering errors.
- [x] Establish the CPU reference using each instance's hardware winner per sample. Reject winners behind opaque depth and blend in stable far-to-near order before resolve. Verify 0%, 50% and 100% opacity, including the 50% front, 25% rear and 25% wall case. The arm fixture covers a thick section, thin tips, outline-only overlaps and depth crossings within a pixel.
- [x] Compare GPU composition against the [reference](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap.rs) for independently varying opacities. Compare sample IDs, depths, linear colour and the resolved image. Extend coverage to full characters with thick torsos.

- [x] Preserve the original point and layer after compaction. The rectangle identifies the instance. The [shader](../../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl) remaps the compacted ordinal to the original model-local point, then writes `1 + 2 × local_point + layer` (main 0, outline 1). The [D.5 audit](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/audit.rs) compared occupied samples against the unfiltered draw before sorting reused the owner word.
- [x] Reserve zero for empty samples and reject unencodable point counts. The [boundary test](../../../crates/bevy_voxel_anim/src/render/surface/tests/owners.rs) checks zero, the last representable count and the first overflow. The [shared index buffer](../../../crates/bevy_animated_pointclouds/src/render/shared_index_buffer.rs) has separate draw limits.

**Checkpoint A approved** — Use the [two-ghost reference and captures](plan_00018_voxel_rendering.md#7c7d2-results) to compare storage strategies. Keep the reference independent of tile assignment and grouping.

### Before 3A — Verify instance identity

- [x] Extend the [D.6 replacement check](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review.rs) to assert that the old draw loses its slot and its replacement acquires that exact slot.
- [x] Force reuse of a hole in the table with a second draw still active. Verify point ranges, posed centres and independent opacity after compaction and reversed page order.

**Pre-3A · Based on `6cb43de`.** The [bundled arm fixture](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/reuse.rs) replaces a red 28-point arm with a bent 29-point arm. It shares the upright survivor’s geometry. Their character slots and posed centre ranges remain distinct. The survivor keeps its slot while its centre range moves as the first slot empties and refills.

The two poses give different tip opacity even at equal sweep progress. At 45% and 65% progress the test checks each occupied sample’s colour and alpha against the CPU skin matrices, including the moving tip and both layers. The existing audit compares original owner IDs and depth against unfiltered draws. Reversing page order must preserve the resolved image byte for byte.

**Results.** Both focused checks passed on the RTX 5070 Ti with Vulkan and DX12 at 256 × 256 and 4× MSAA. Both retained 21 of 58 points, checked 3,907 occupied samples in each page order and produced identical images across orders. Workspace formatting, strict plugin Clippy and 75 default library tests passed. To repeat, set `WGPU_BACKEND` and `RWR_DIR` for the vanilla replacement check. The arm fixture alone needs no installation.

```powershell
cargo test --locked -p bevy_voxel_anim --lib -- recycled_slot_preserves trial_releases_the_whole_view --ignored --test-threads=1 --nocapture
cargo test --locked -p bevy_voxel_anim --lib render::surface::tests::overlap -- --include-ignored --test-threads=1 --skip surface_cost
```

**Separate DX12 finding.** The wider suite passed 12/12 on Vulkan. DX12 returned 10/12, 11/12 and 11/12. The two slot checks passed every time. Three earlier two-character tests in [compute.rs](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/compute.rs) intermittently failed at the final sRGB comparison after the per-sample linear checks passed. All three also failed together in the unmodified pre-3A release executable. Three blue samples at 0.5 and one at zero yielded byte 141 where a linear average gives 165. Averaging encoded values predicts 141. The cause remains unconfirmed.

- [x] Compare a fixed four-sample pattern with an explicit linear resolve on DX12 and Vulkan. Keep existing tolerances.
- [x] Compare fixed-function blending and explicit composition over a sampleable background with colour and depth edges. Swap camera assignments and submission order.
- [ ] Resolve the remaining scene-dependent discrepancy before using DX12 image parity to accept a new gather implementation.

#### DX12 investigation · Based on `6a97ee2`

The [fixed-pattern test](../../../crates/bevy_voxel_anim/src/render/surface/tests/resolve.rs) draws an opaque green wall and overlays bands containing zero to four blue samples at 0.5. It checks stored blue samples, an explicit linear average and the native resolve of the same attachment. A second, render-only attachment matches Bevy’s usage. The [shader](../../../crates/bevy_voxel_anim/src/render/surface/tests/resolve.wgsl) compares four masked instances with one sample-frequency draw, each with and without blending.

On the RTX 5070 Ti, both backends passed all four combinations at 256 × 256 over 256 frames per combination. Three blue samples should give byte 165. Averaging three encoded bytes of 188 and one zero gives 141. The test accepts a difference of at most two from the linear result. Run once per backend with `WGPU_BACKEND` set to `dx12` or `vulkan`.

```powershell
cargo test --locked -p bevy_voxel_anim --lib surface::tests::resolve -- --ignored --nocapture
cargo test --locked -p bevy_voxel_anim --lib surface::tests::overlap::compute:: -- --ignored --test-threads=1
```

The second command needs `RWR_DIR` for the vanilla case. Repeated DX12 runs in fresh test processes gave the following results. Temporary instrumentation stayed out of the renderer.

| Control | Result |
| --- | --- |
| Original two-character tests | Two failures in 36 tests. Both first mismatches matched the encoded average. |
| Repeat the camera resolve without drawing | One failure in 18 tests. No channel changed by more than two between resolves. |
| Replay the same overlay on a fresh, sampleable green target | Four camera failures in 30 tests. In those four frames, all 359 discrepant red or blue channel values matched the encoded average within two. Another 4,099 values in those frames matched the linear result where the two predictions differed by more than four. The private replay matched its explicit average within two for the checked red and blue channels. |
| Disable fixed-function blending and include the green wall in the fragment shader | All 30 character tests passed across ten processes with the original sample masks and native camera resolve. This control assumes a known opaque background. It cannot handle an arbitrary scene. |

**Limit of the comparison.** Bevy 0.20.1 creates the scene MSAA texture with render-attachment usage only (`bevy_render/src/view/mod.rs`, `prepare_view_targets`). The explicit read therefore used a replay of the same overlay over green. It could not inspect samples inside a failing camera attachment. The main texture was `Rgba8UnormSrgb`. In wgpu-hal 30.0.2, `dx12/command.rs` passes the resolve target view format to `ResolveSubresource`. The mixed results within one frame argue against a global format mismatch. They do not identify a specific driver fault.

**Recommendation.** Keep Vulkan as the reference for image acceptance. Continue checking DX12 ownership, depth, linear lanes and the final image at the existing tolerances. Treat a failing final image as unresolved. The fixed-function blend over the previously drawn scene is the next variable to isolate. Compare native blending with explicit linear composition over a sampleable background containing several colours and depth edges, alternating the two paths with identical camera inputs. Preserve per-sample coverage and inspect both before and after resolve. Require a repeatable difference before proposing a renderer change.

**Final checks.** After restoring the original test blend, the full overlap suite passed 12/12 on each backend with `cargo test --locked -p bevy_voxel_anim --lib render::surface::tests::overlap -- --include-ignored --test-threads=1 --skip surface_cost`. This single clean pass does not erase the intermittent failures. Workspace formatting, strict all-target plugin Clippy and 75 default plugin tests passed. The new GPU diagnostic is opt-in. Production rendering and image tolerances are unchanged.

#### Explicit linear composition over a sampleable background

**Based on `b49db1e` · RTX 5070 Ti · 256 × 256 · 4× MSAA.** The [paired camera test](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/compute/background.rs) reuses the two crossing arms, the same independent winners and one computed overlay. It alternates draw order and swaps which camera uses each method. Both cameras see the green wall. A second scene adds two diagonal edges, a blue mid-tone obstacle between the arms and a yellow one in front. One draw writes the same geometry to both cameras and two private targets. The green-only control leaves both original camera backgrounds untouched.

The [fragment shader](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/compute/background.wgsl) reads the matching opaque colour sample with `textureLoad`. It writes `overlay.rgb + (1 − overlay.a) × background.rgb` in linear space with blending disabled. The four sample masks and hardware resolve stay in place. A separate single-sample control averages four compositions in linear space before encoding once. The test also reads private MSAA samples and checks owners, depth, overlay and final bytes against the CPU reference.

**Ten fresh processes per backend.** Each process ran 16 frames per scene covering opacity pairs 50/50, 25/75, 0/0 and 100/100 percent. Entries count frames outside the existing two-byte tolerance.

| Output | DX12 wall | DX12 obstacles | Vulkan wall | Vulkan obstacles |
| --- | ---: | ---: | ---: | ---: |
| Bevy camera, hardware blend and resolve | 9/160 | 0/160 | 0/160 | 0/160 |
| Bevy camera, shader blend and hardware resolve | 0/160 | 0/160 | 0/160 | 0/160 |
| Private MSAA copies, either blend method | 0/160 | 0/160 | 0/160 | 0/160 |
| Shader blend and linear resolve | 0/160 | 0/160 | 0/160 | 0/160 |

All nine failures occurred at partial opacity across five DX12 processes, affecting 1,745 pixels in total. Both camera assignments and both draw orders exhibited the issue. The private samples passed before resolve. The failing camera's own samples remain inaccessible. The obstacle draw changes attachment history as well as the picture, so its success alone cannot explain the fault.

**Why keep the samples?** A CPU control replaced the four background colours with their linear average while keeping depth per sample. Of 218 pixels where an edge crossed an arm, 134 exceeded tolerance at each partial-opacity setting, 133 at full opacity and zero when both arms were invisible. This control ran after the repeated series and agreed across both backends. A resolved scene colour cannot recover which opaque colour belongs to each depth.

To repeat, set `WGPU_BACKEND` to `vulkan` or `dx12` and run the command in fresh processes. The fixture needs no game assets. It reports each method separately and fails if any path exceeds tolerance, including the native control. A final single run passed on both backends. Workspace formatting, strict all-target plugin Clippy and 75 default plugin tests passed.

```powershell
cargo test --locked -p bevy_voxel_anim --lib compare_scene_composition -- --ignored --nocapture
```

**Follow-up.** The paired trial used known opaque geometry. The [camera experiment](#sampleable-camera-colour) below tested explicit per-sample blending with hardware resolve against real opaque draws. Keep the fully explicit resolve as a diagnostic reference. A single-sample result alone cannot supply later passes with the original four colours.

#### Sampleable camera colour

**Based on `57078a4`.** The [camera experiment](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/camera_colour.rs) uses a single full-viewport Bevy camera, real unlit meshes, the bundled arm at 50% opacity and the scheduled High atlas trial. The fixture replaces the opaque system only in its own render app. Both variants submit Bevy’s prepared `Opaque3d` phase once and keep the camera depth. The native path renders to Bevy’s usual attachments. The explicit path draws into a private sampleable 4× colour target without an interim resolve, then writes the four blended samples into Bevy’s original MSAA target. A separate transparent panel exercises the existing transparent pass.

- [x] Test the opaque route with depth edges and verify the camera colour against the per-sample depths and computed overlay. Check the same frame on both sides of Bevy’s transparent pass.
- [x] Repeat with Bevy’s ordinary opaque and transparent systems and no voxel draws to isolate subsequent blending.
- [x] Compare the sRGB camera with a linear floating-point camera on both backends.
- [x] Measure the release frame interval and GPU cost separately from sample readbacks. Record the storage and bandwidth implications.

**Image checks.** On an RTX 5070 Ti at 256 × 256 with 4× MSAA, compare the resolved camera colour to a CPU calculation using the four depth samples, known wall colours and the trial’s linear overlay. Allow two sRGB byte values per channel. For the float variant, Bevy’s `Hdr` selects an internal `Rgba16Float` target with tone mapping disabled. Read the linear values before output conversion and encode them for the comparison. This does not require an HDR display.

Every frame passed before the transparent pass, and all frames without glass passed. With a 50% red glass panel, the following frames **failed after** Bevy’s transparent pass.

| Backend and main colour | Stock Bevy without voxels | Native voxel blend | Explicit voxel blend |
| --- | ---: | ---: | ---: |
| Vulkan · sRGB or float, each | 0/16 | 0/8 | 0/8 |
| DX12 · sRGB | 16/16 | 8/8 | 8/8 |
| DX12 · float | 0/16 | 0/8 | 0/8 |

Pixel 44, outside the arm, read `[187, 47, 141, 255]` instead of `[188, 99, 165, 255]` on DX12 sRGB. The stock control uses Bevy’s usual opaque and transparent passes. A later transparent draw can reproduce the discrepancy independently of voxel composition. This isolates a failing configuration without establishing the driver or API mechanism. The two ignored sRGB diagnostics still fail on DX12 by design of the strict comparison.

**Release cost at 1920 × 1080.** One static arm, opaque panels, no glass or readback. Alternate native and explicit in ABBA then BAAB order, with 60 warm-up frames and 120 samples per round. Entries are the medians of four round medians / p95s in ms. GPU spans sum the opaque and final blend passes per frame, excluding unchanged atlas work. Separate host runs include the full update and a GPU completion wait each frame. These intervals do not predict viewer FPS.

| Backend and main colour | Native GPU | Explicit GPU | Native host | Explicit host |
| --- | ---: | ---: | ---: | ---: |
| Vulkan · sRGB | 0.452 / 0.463 | 0.595 / 0.820 | 4.108 / 4.862 | 4.288 / 4.895 |
| Vulkan · float | 0.487 / 0.732 | 0.807 / 1.059 | 4.164 / 4.712 | 4.586 / 5.240 |
| DX12 · sRGB | 0.734 / 1.011 | 0.843 / 1.118 | 4.468 / 5.048 | 4.573 / 5.264 |
| DX12 · float | 0.763 / 1.043 | 1.083 / 1.457 | 4.535 / 5.156 | 4.896 / 5.567 |

Discard the unpaced pilot. Allocations reached 15.1 GB and timestamps went missing. With completion waits, reported allocations stayed constant across eight rounds in each host run. Both routes preallocate the private target to keep switching outside the timings. Bevy’s stock MSAA colour lacks texture binding usage here. Redirecting opaque draws avoids copying or redrawing them, but the private target still costs 31.6 MiB for RGBA8 or 63.3 MiB for RGBA16F per 1080p view. Reading all four samples once at 60 Hz represents 1.99 or 3.98 GB/s of logical reads. The interim resolve is skipped and actual memory traffic was not measured.

**Reproduce.** Set `WGPU_BACKEND` to `vulkan` or `dx12`. For timings set `RWR_CAMERA_HEIGHT=1080` and run separate processes with `RWR_CAMERA_HDR` absent or set to 1 for float, and `RWR_SURFACE_GPU` absent or set to 1 for timestamps. Local logs are under `target/scene-colour/57078a4/bounded/`.

```powershell
cargo test --locked --release -p bevy_voxel_anim --lib camera_colour:: -- --ignored --skip surface_cost --nocapture --test-threads=1
cargo test --locked --release -p bevy_voxel_anim --lib surface_cost_camera_colour -- --ignored --nocapture --test-threads=1
```

Formatting, plugin Clippy and 75 ordinary release tests passed. The wider Vulkan overlap suite passed 17/17 including the camera checks. DX12 passed both float checks and failed the two sRGB checks above.

**Decision.** Native blending into float added about 0.029 ms to the measured DX12 passes. Explicit composition added 0.109 ms on sRGB and left subsequent glass vulnerable. Keep explicit composition as a diagnostic. The fixed camera trial leaves resize, multiple views, skyboxes, masked meshes and transmission unverified.

**Later identity checks.** These become relevant when the storage or asset format changes.

- [ ] In [Stage 4](#stage-4--group-disjoint-coverage), compare local IDs with a view-wide index into checked, non-overlapping instance ranges if a shared layer loses the implicit instance identity. Test empty values, range overflow and repeated models.
- [ ] With [Plan 27’s typed formats](../plan_00027_point_cloud_render_strategies.md#stage-3--prove-typed-point-and-pose-formats), test mixed point and pose layouts. Keep format decoding in the gather step so the compositor can consume the same winner records. Until then, batch only compatible bindings.

### Pre-3A — Validate linear camera colour

**Approved investigation.** Test native blending into `Rgba16Float` on both Vulkan and DX12 following [Plan 27’s camera policy](../plan_00027_point_cloud_render_strategies.md#camera-colour-policy). Keep Vulkan as the reference. Use the existing 4× MSAA, hardware resolve and 16 px visibility cutoff. Vary only the internal camera colour format within each matched comparison. Keep the original sRGB cases and their strict assertions.

#### 1 · Reproduce and isolate

- [x] Repeat the original two-character overlap, crossing, clipping, resize and slot reuse cases on both formats. Compare owners, depth, linear samples and resolved bytes. Include a later transparent draw and the stock Bevy control. Record DX12 sRGB failures separately.
- [x] Exercise the application’s [viewer camera](../../../src/plugins/viewer/camera.rs) and offscreen LAB BENCH camera in a trial build. Use Bevy’s `Hdr`, `Tonemapping::None` and `DebandDither::Disabled` for float. Check renderability, blending and 4× support before allocating. Report the active format and exclude fallbacks from matched timings.

**Overlap evidence · based on `c6481fa`.** Run the release `bevy_voxel_anim` test executable with `::compute::compute_matches ::compute::atlas_clipping ::reuse::recycled_slot ::overlap::two_surfaces --ignored --nocapture --test-threads=1`, `RWR_DIR` set and `RWR_CAMERA_HDR` absent or set to 1. Three fresh processes per backend and format. Logs under `target/scene-colour/c6481fa/check/`. The [later transparent draw and stock control](#sampleable-camera-colour) use separate fixtures.

| Backend | sRGB | Float | Finding |
| --- | ---: | ---: | --- |
| Vulkan | 15/15 | 15/15 | Both formats passed every assertion |
| DX12 | 7/15 | 13/15 | Eight sRGB colour failures. Two float exact-equality failures in the vanilla crossing test |

For both failing float comparisons the dense and packed owners, depth and linear overlay samples matched byte for byte. The resolved images each differed in two channels by one encoded level. The first differing half floats were adjacent values, e.g. 0.28979492 and 0.28955078. Both images independently met the CPU colour tolerance. The sRGB failures were larger, e.g. blue 99 against 145. Keep strict equality and distinguish this residual resolve difference from the original dark edges. These checks convert intermediate float samples on the CPU. Test the actual final output separately below.

#### 2 · Check the displayed and exported image

- [x] Compare final offscreen SDR output against the existing viewer path. Inspect voxel and bone colours, black outlines, skeletons, dark background, a held fade, Feathers UI and F7 diagnostic colours. Switch views, resize and check simultaneous viewer and capture cameras. The independent overlapping fades use the test fixture in step 1.
- [x] Keep F12 and [Photographrwr](../../../src/plugins/photographrwr/capture.rs) on their verified capture routes while comparing equivalent poses. Check transparent edges, straight alpha and the 8-bit sRGB PNGs, including skeleton overlays. Compare hashes first and inspect differences before accepting any new reference.

**Viewer evidence.** The [offscreen review](../../../src/plugins/viewer/tests/offscreen/colour.rs) pauses `soldier_cowboy_pink` at 0.2 s of `running`. It checks the extracted format, 4× MSAA and submission report. Medium uses compute/direct and High uses compacted indirect. Low retained sRGB on both backends with the trial requested. Full and partial grids showed 266 and 202 characters respectively. The [F12 tests](../../../src/plugins/viewer/photo.rs) verified frozen poses, model changes, independent capture cameras and cleanup. The opacity panel survived resize, zero extent and restoration. All four checks passed on each backend. Returning to the clean character after toggling effects restored identical bytes in all ten visual runs.

No earlier manifest covers these 1920 × 1080 scenes. Per-backend SHA-256 controls and comparisons are under `experiments/scene-colour/c6481fa/`. Raw RGBA, camera reports and run settings are under `target/scene-colour/c6481fa/`. Hashes compare bytes only. All 32 sRGB versus float captures differed. Across both backends, 4,132 pixels in the clean single view differed by one channel level at most. Grid, bone, sweep and diagnostic views stayed within two levels. Each HUD image had six pixels with a maximum difference of three. Alpha matched throughout. No reference was replaced.

**Capture evidence.** The reviewed trial used `--features camera-colour-trial` at `4ddee8a`. Use a standard release build from 0.5.1 onwards. Run `render shot soldier_cowboy_pink -a running -t 0.2 -s 512x512 --graphics medium -o <file.png>` and repeat with `--skeleton overlay --joint-markers`. Both outputs matched the Low control by SHA-256 on each backend. Decoded 8-bit RGBA included transparent and opaque pixels plus 1,300 partially covered pixels for the plain shot and 1,306 for the overlay. The straight-alpha unit checks passed. F12 compares repeated frozen poses separately. These checks preserve the existing SDR capture routes and do not establish float readback parity.

**Interactive review approved.** The user reported a good visual review and approved adoption. The trial checklist covered palette, UI, skeletons, F8 fading on Medium, F7 diagnostics on High, LAB BENCH, resize and F12. The automated F7 captures hide the HUD.

```powershell
cargo dev -- view soldier_cowboy_pink -a running --time 0.2 --paused --graphics medium
cargo dev -- view soldier_cowboy_pink -a running --time 0.2 --paused --graphics high
```

#### 3 · Measure the cost

At 4× MSAA Bevy allocates two single-sample main colour textures and one four-sample texture per independent target set. The extra logical payload is `width × height × (1 + 1 + 4) × 4` bytes. This excludes alignment, transient allocations and post-processing. Native blending needs no private copy of the opaque scene.

| Resolution | Additional colour storage |
| --- | ---: |
| 1280 × 720 | 21.1 MiB |
| 1920 × 1080 | 47.5 MiB |
| 2560 × 1440 | 84.4 MiB |
| 3840 × 2160 | 189.8 MiB |

- [x] Compare release single, full and partial grid runs at 1080p and a higher resolution. Hold pose, camera, submission and workload fixed within Medium and High. Record GPU timings, median and p95 frame times, settled and peak allocations including resize. Use separate runs for capture, GPU timestamps and host timing. Bound queued work in offscreen trials.
- [ ] Check a lower-bandwidth or shared-memory device when available. Record untested configurations and distinguish estimated attachment traffic from measured bandwidth.

**Reproduce the viewer trial.** Use the default-feature release test binary so one executable can select either format. Set `RWR_DIR` to the installed game. Use `WGPU_BACKEND=vulkan` or `dx12`, `RWR_CAMERA_PROFILE=medium` or `high` and `RWR_CAMERA_PASS=visual`, `memory`, `gpu` or `wall`. For visual runs set `RWR_CAMERA_OUTPUT` to a fresh directory. From 0.5.1, leave `RWR_CAMERA_SRGB` absent for the production path or set it to 1 to reproduce the old sRGB control in this test only. At `4ddee8a` the viewer test instead used `RWR_CAMERA_HDR=1` to enable float. The separate plugin overlap tests still use `RWR_CAMERA_HDR` as described above.

```powershell
cargo test --release --locked -p animatrwr --lib camera_colour_review -- --ignored --nocapture --test-threads=1
```

**Allocation measurements.** The device allocator reported an additional 48.7–50.9 MiB settled at 1080p and 82.5–87.5 MiB at 1440p. Sampled resize peaks increased by 131.6–136.8 MiB while old and new targets overlapped. The largest total reported was 535.1 MiB on DX12 High during partial-grid resize. These are allocator samples across 60 updates after each switch, excluding any unobserved peaks between samples. They do not measure driver residency or DRAM bandwidth. The only local hardware adapter was an RTX 5070 Ti (Windows driver 32.0.16.1742). Shared-memory and lower-bandwidth devices remain untested.

**Timing evidence.** 48 fresh release processes on the same RTX 5070 Ti. For each backend, profile and metric run three pairs in AB, BA, AB order, with A as sRGB. Each process covers the paused single, full and partial views at 1080p then 1440p. Warm 60 frames and take 120 samples per case. All 576 format and submission checks before and after measurement passed. Frame completion waits prevent unbounded queuing.

GPU timestamps cover only the main opaque pass. They exclude compaction, UI and final output conversion. Host intervals include the whole app update and GPU wait. The median change across 24 case medians was +0.021 ms for host intervals, with individual changes from −0.181 to +0.160 ms. DX12 Medium increased in all six cases. Opaque GPU changes were under 0.005 ms. These fixed-pose results measure format cost within each path. They cannot establish interactive FPS or a regression beyond normal run variation without A/A and windowed controls.

<details>
<summary>Median / p95 in ms, each summarised by the median of three rounds</summary>

| Workload | Opaque sRGB | Opaque float | Host sRGB | Host float |
| --- | ---: | ---: | ---: | ---: |
| DX12 · High · full 1080p | 0.054 / 0.056 | 0.054 / 0.054 | 2.438 / 3.055 | 2.389 / 3.043 |
| DX12 · High · full 1440p | 0.067 / 0.068 | 0.068 / 0.068 | 2.579 / 3.265 | 2.608 / 3.163 |
| DX12 · High · partial 1080p | 0.127 / 0.129 | 0.129 / 0.130 | 3.884 / 4.716 | 3.812 / 4.407 |
| DX12 · High · partial 1440p | 0.187 / 0.189 | 0.188 / 0.189 | 5.513 / 6.038 | 5.429 / 6.037 |
| DX12 · High · single 1080p | 0.028 / 0.029 | 0.028 / 0.029 | 1.637 / 2.410 | 1.697 / 2.338 |
| DX12 · High · single 1440p | 0.039 / 0.039 | 0.039 / 0.039 | 1.793 / 2.466 | 1.858 / 2.419 |
| DX12 · Medium · full 1080p | 0.398 / 0.400 | 0.397 / 0.400 | 2.180 / 2.849 | 2.213 / 2.883 |
| DX12 · Medium · full 1440p | 0.386 / 0.389 | 0.386 / 0.388 | 2.188 / 2.866 | 2.282 / 2.827 |
| DX12 · Medium · partial 1080p | 0.527 / 0.531 | 0.528 / 0.533 | 2.296 / 2.922 | 2.311 / 2.940 |
| DX12 · Medium · partial 1440p | 0.702 / 0.706 | 0.702 / 0.707 | 2.565 / 3.255 | 2.725 / 3.309 |
| DX12 · Medium · single 1080p | 0.028 / 0.028 | 0.028 / 0.029 | 1.419 / 1.982 | 1.491 / 2.074 |
| DX12 · Medium · single 1440p | 0.039 / 0.039 | 0.039 / 0.039 | 1.477 / 2.044 | 1.564 / 2.138 |
| Vulkan · High · full 1080p | 0.054 / 0.055 | 0.055 / 0.056 | 1.918 / 2.488 | 2.041 / 2.650 |
| Vulkan · High · full 1440p | 0.068 / 0.069 | 0.069 / 0.070 | 2.082 / 2.642 | 2.084 / 2.648 |
| Vulkan · High · partial 1080p | 0.129 / 0.131 | 0.131 / 0.132 | 3.180 / 3.741 | 3.298 / 3.804 |
| Vulkan · High · partial 1440p | 0.189 / 0.191 | 0.190 / 0.191 | 4.799 / 5.894 | 4.752 / 5.537 |
| Vulkan · High · single 1080p | 0.028 / 0.028 | 0.027 / 0.028 | 1.514 / 1.867 | 1.332 / 1.831 |
| Vulkan · High · single 1440p | 0.037 / 0.037 | 0.037 / 0.038 | 1.483 / 1.951 | 1.551 / 1.979 |
| Vulkan · Medium · full 1080p | 0.398 / 0.400 | 0.398 / 0.400 | 2.187 / 2.632 | 2.182 / 2.695 |
| Vulkan · Medium · full 1440p | 0.392 / 0.394 | 0.392 / 0.395 | 2.004 / 2.579 | 1.983 / 2.507 |
| Vulkan · Medium · partial 1080p | 0.559 / 0.563 | 0.560 / 0.565 | 2.139 / 2.573 | 2.122 / 2.663 |
| Vulkan · Medium · partial 1440p | 0.735 / 0.740 | 0.739 / 0.746 | 2.558 / 3.142 | 2.467 / 3.116 |
| Vulkan · Medium · single 1080p | 0.027 / 0.027 | 0.028 / 0.029 | 1.222 / 1.681 | 1.226 / 1.692 |
| Vulkan · Medium · single 1440p | 0.035 / 0.036 | 0.037 / 0.037 | 1.243 / 1.713 | 1.311 / 1.864 |

</details>

#### Camera adoption review

**Approved.** Adopt native 4× `Rgba16Float` for Medium and High on capable devices. Keep Low and current Auto on sRGB. Preserve host control in the plugin and retain SDR capture. Keep the explicit composition path for diagnostics. On an unsupported device, report the fallback to the existing viewer format and exclude it from float benchmark results.

- [x] Accept the measured memory cost and small DX12 differences for live display. Keep exact fixture failures visible and deterministic export checks strict.
- [x] Agree on adoption before changing defaults. Keep D.6 as the fixed reference for [3A](#3a--batch-winner-gathering) and compare gather variants at the same camera format.

**Trial checks at `4ddee8a`.** Formatting and strict all-target Clippy for both packages with `camera-colour-trial` passed. The default release library test binaries passed 75 plugin and 164 application tests. GPU experiments and their failures are reported separately above.

**Production verification · animatrwr 0.5.1.** The default build matched all 44 reviewed 1080p captures byte for byte across Vulkan and DX12. Each backend covered seven Medium, nine High and six Low cases. F12 and resize checks passed on both backends. The explicit Vulkan sRGB test control also passed. The adapter capability test uses synthetic flags. We did not exercise a physical adapter lacking RGBA16F support. The separate DX12 crossing diagnostic remains unresolved.

The release application library passed 165 tests with 15 ignored by default. Workspace formatting, all-target compilation and strict Clippy passed. Local logs and captures are under `target/scene-colour/4ddee8a/`, with the reviewed baseline hashes under `experiments/scene-colour/4ddee8a/`.

## Stage 2A — Pack hardware surfaces into an atlas

- [x] Allocate a rectangle per visible instance, clipped to the view and expanded for the outline. Translate by whole pixels with no scaling. Preserve the projection, depth and sample positions. Prevent writes outside each rectangle, including for near-plane crossings.
- [x] Batch hardware draws into the atlas. Map each screen sample back to candidate rectangles and read the independent winners. Reuse the Stage 2 compute compositor. Verify matching sample masks and deterministic ties on Vulkan and DX12.
- [x] Limit the two-instance atlas to 512 pixels per side or the device limit, whichever is smaller. Test overflow using a one-pixel limit and fall back to both original surfaces.
- [x] Measure two-instance projected area, occupied samples, packing waste and overlap.
- [x] Preserve overlapping contributions across atlas pages for larger workloads. Blending each page independently can give the wrong order when characters intersect.
- [x] Compare ordinary opaque scenes and mixed opacity without CPU classification across all visible instances. Record where sparse tiles could save memory or work.
- [x] Measure empty whole tiles and the potential benefit of indexing candidates by screen tile before building a tile allocator.

### Two-instance atlas results

[7C.7D.3](plan_00018_voxel_rendering.md#7c7d3-results) measured the following layouts at 256 × 256 and 4× MSAA. Both backends returned the same counts. Waste counts pixels outside the two allocated rectangles. Overlap counts screen samples covered by both instances.

| Pose | Atlas | Rectangle pixels | Packing waste | Occupied samples | Overlap | Owner and depth |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Agent behind | 151 × 201 | 29,840 | 511 | 52,637 | 7,169 | 948.5 KiB |
| Crossing | 170 × 201 | 31,962 | 2,208 | 54,344 | 20,743 | 1,067.8 KiB |
| Agent ahead | 176 × 214 | 36,650 | 1,014 | 62,181 | 6,607 | 1,177 KiB |

The atlas needs 71–77% fewer logical bytes than two full 2 MiB pairs in these three poses. Only 40–43% of allocated samples carry a winner. Most empty space lies inside the projected rectangles, which makes sparse tiles worth investigating. The experiment retains both references alongside the atlas. Measure actual allocation and timing separately on the many-character path.

### Screen-aligned pages

[7C.7D.4](plan_00018_voxel_rendering.md#7c7d4-results) exposed a precision issue missed by the two-character trial. On Vulkan, translating the viewport by whole pixels changed three of 65,536 pixels on the distant grid. Rasterising each rectangle at its original coordinates matched High exactly. Keep that invariant for tiled experiments.

The [headless reference](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.rs) assigns each rectangle to the first page with no overlap in screen space. Reuse one 256 × 256 owner/depth pair (2 MiB) between pages. Preserve the winners in a separate 16-byte record per projected sample until composition. The checked allocator rejects unrepresentable or oversized scratch requests as a whole. A live path still needs a preflight fallback before diverting draws.

| Fixture at 4× MSAA | Page passes | Rectangle pixels | Occupied samples | Occupancy | Winner scratch | Peak layers per sample |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Four overlapping arms | 4 | 76,186 | 245,352 | 80.5% | 4.65 MiB | 4 |
| 266 vanilla models | 3 | 42,586 | 41,785 | 24.5% | 2.60 MiB | 2 |

Occupancy divides nonempty hardware winners by four times the total rectangle area, before opacity. The grid leaves three quarters of these records empty. First measure how much empty space falls into whole tiles and how often a sample has just one winner. The figures exclude the diagnostic output, readback and driver allocations. They describe the trial at this resolution only.

### Tile estimates from the hardware reference

[D.5](plan_00018_voxel_rendering.md#7c7d5-results) counted each instance separately in global screen tiles at 256 × 256. A candidate intersects the conservative rectangle. An occupied candidate has at least one hardware winner, including zero-alpha winners. The [audit](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/audit.rs) counts clipped pixel area inside occupied tiles after rasterisation. This gives a best case for dropping empty tiles, before metadata.

| Grid tile | Occupied / candidate layers | Clipped area left from 42,586 pixels | Full tile pixels for all candidates |
| --- | ---: | ---: | ---: |
| 8 × 8 | 1,016 / 1,673 | 37,169 | 107,072 |
| 16 × 16 | 497 / 788 | 39,729 | 201,728 |
| 32 × 32 | 366 / 482 | 41,153 | 493,568 |

**Index candidates first.** The grid compositor currently checks 266 rectangles for each of 65,536 pixels, or 17,432,576 candidate tests per MSAA lane. A 16 × 16 directory would reduce this to 201,728 before counting bin construction. Allocating a full layer for each of those candidates would also use 4.7 times the current rectangle area. Keep clipped storage and measure the directory separately. Compare 8 × 8 against 16 × 16 before selecting a tile size.

Only 24.5% of grid sample records had winners, yet removing every empty 8 × 8 tile would save at most 12.7% of clipped area. For four close arms, 1,104 of 1,270 such tiles contained winners, leaving 66,724 of 76,186 pixels. At distance, all 24 of their 16 × 16 candidates were occupied. Repeat at viewer resolutions before drawing conclusions about memory or timing.

## Stage 3 — Prototype sparse tiled independent surfaces

**Baseline · `c98ba1b`.** In [D.6](plan_00018_voxel_rendering.md#7c7d6-results), gathering and scanning rectangles accounted for about 73% of the opaque trial’s measured GPU time on the 512² full grid. The scissored hardware draws and clears together took 0.075–0.082 ms. Start with the two largest costs. Retain screen-aligned hardware pages, independent winners, 32-bit ownership and depth, 4× MSAA and the 16 px visibility cutoff.

Compare each change against the preceding accepted variant and keep D.6 available as a fixed reference. Use the same single, full and partial views on Vulkan and DX12. Separate release timings from correctness runs. Check original owners, depth, linear colour, tie order and resolved images, including mixed opacity and zero-alpha self-occlusion. Leave live High and Auto unchanged during these experiments.

### 3A — Batch winner gathering

- [x] Preserve the original draw index for each job even when batching reorders work. Repeat the [slot reuse check](#before-3a--verify-instance-identity) against the batched gather.
- [x] Replace the [per-character uniform and bind group setup](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/gather.rs) with a shared parameter table. Include clipped bounds, destination offset, point and centre offsets, outline settings and fade parameters.
- [x] Group work by hardware page and compatible point buffer. Dispatch over the rectangles in each group and gather all four samples before the next page overwrites the attachments. Keep the existing winner records and full rectangle scan.
- [x] Compare upload bytes, bind groups, dispatches, CPU preparation, GPU gather time and frame intervals. Exercise unequal rectangle sizes, multiple point buffers and reversed page order.

**Review** — Does batching reduce the cost of the 266 gathers without losing independent winners or slowing the single-character case appreciably?

**Experiment · Based on `f5dbce9`.** The [test shader](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.wgsl) reads one 64-byte job per original rectangle. Each compatible group shares a storage buffer and dispatch. Four Z slices per job cover the four MSAA samples. X and Y cover the largest dimensions in that group, with a bounds check per job. Split groups at the device’s storage binding and dispatch limits. The full rectangle scan and clipped winner ranges stay in original draw order. The D.6 uniform path remains selectable in the same test executable.

**Correctness.** All 76 default release plugin tests and five focused GPU checks per backend passed. Run the release library test executable with `render::surface::tests::overlap::visible --ignored --test-threads=1 --nocapture --skip surface_cost --skip camera_colour`. The original unfiltered individual gather and the compacted batch agreed exactly on depth, occupied owners, colour, opacity and linear overlays. The slot reuse check covered both page orders. A disjoint variant placed four draws from three point buffers on one page. The group test also forced unequal dimensions, interleaved keys and both device limits.

The scheduled test directly compared individual and batched captures in memory for the single character, 266-character grid and 42-character partial grid at 256² and 512². All 12 opaque and mixed images per backend matched byte for byte. These D.6 fixtures retain their original sRGB target on both sides. The separate DX12 crossing discrepancy remains open, so keep the pre-blend sample checks and Vulkan reference.

**Opacity boundary.** The first DX12 run and three isolated repeats found owner 57 at sample 9,667 with identical depth and colour but different alpha bits. The individual uniform path returned exactly 1 while the storage path preserved the requested float immediately below 1. That difference can hide the rear layer. Both shader entries now skip multiplication by fully opaque source and outline alpha. The strict test still requires the rear contribution below 1 and omits it at 1. This correction is confined to the test shader and applies equally to both timing variants.

#### 3A results

**Recommendation for review.** Retain batched gathering for [3B](#3b--index-candidates-by-screen-tile). Keep the individual route as a control. For the opaque 512² full grid the measured GPU total fell 41.6% on Vulkan and 31.6% on DX12. The rectangle scan alone now takes 0.374 ms and 0.611 ms respectively, roughly half the total or more. Even after batching, 0.767 ms and 1.041 ms remain well above [D.6’s historical High measurements](plan_00018_voxel_rendering.md#7c7d6-results) of 0.284 ms and 0.323 ms. Leave live High and Auto unchanged.

Every paired full-grid and partial-grid comparison improved both GPU total and headless frame interval (24/24 each per scene across sizes, opacity settings, backends and rounds). For a single character, GPU differences ranged from −0.0084 to +0.0095 ms. Intervals improved in 11/24 comparisons and ranged from −0.0605 to +0.0787 ms relative to the control. No consistent single-character change emerged. Larger variation in individual p95s warrants caution.

| Visible draws | Size | Gather bind groups and dispatches, each | Job payload per frame, either method |
| ---: | --- | ---: | ---: |
| 1 | Both | 1 → 1 | 64 B |
| 42 | Both | 42 → 1 | 2,688 B |
| 266 | 256² | 266 → 3 | 17,024 B |
| 266 | 512² | 266 → 2 | 17,024 B |

The table counts logical job bytes before driver allocation and padding. Each dispatch creates one parameter buffer and one bind group. The original hardware draws, attachments and winner storage are unchanged.

**Reproduction.** Run `cargo test --release --locked -p bevy_voxel_anim --lib --no-run`. Use the [D.6 settings](plan_00018_voxel_rendering.md#7c7d6-results) with `RWR_SURFACE_PATH=trial` and the exact test `render::surface::tests::overlap::visible::review::surface_cost --exact --ignored --test-threads=1 --nocapture`. Set `RWR_SURFACE_GATHER` to `individual` (A) or `batched` (B). Run AB, BA, AB in fresh processes on the RTX 5070 Ti. Separate GPU diagnostics (`RWR_SURFACE_GPU=1`) from intervals (unset). Each process tests both resolutions and both opacity settings with 60 warm-up and 120 measured updates each. Local logs under `target/3a-surface-f5dbce9/` include 72 timing processes. Exclude the preliminary pilot and earlier correctness logs. The final checks are in `*-verified.log`.

<details>
<summary>Individual → batched timings in ms</summary>

Report the median of three medians and the median of three p95s. Gather CPU covers command preparation and recording across pages, including grouping, parameter buffers and bindings. GPU total sums same-frame measured passes once. Interval measures headless app updates with CPU/GPU overlap and no presentation. Mixed means half opacity on alternating draws starting with the first.

| Backend · draws · size · opacity | Gather CPU | Gather GPU | GPU total | Interval | GPU p95 | Interval p95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| DX12 · 1 · 256² · opaque | 0.012 → 0.012 | 0.004 → 0.004 | 0.237 → 0.237 | 0.948 → 0.966 | 0.252 → 0.251 | 1.383 → 1.415 |
| DX12 · 1 · 256² · mixed | 0.012 → 0.012 | 0.004 → 0.004 | 0.237 → 0.237 | 0.956 → 0.951 | 0.249 → 0.255 | 1.298 → 1.301 |
| Vulkan · 1 · 256² · opaque | 0.005 → 0.006 | 0.009 → 0.009 | 0.207 → 0.207 | 0.708 → 0.654 | 0.211 → 0.211 | 0.935 → 0.844 |
| Vulkan · 1 · 256² · mixed | 0.005 → 0.006 | 0.009 → 0.008 | 0.207 → 0.206 | 0.653 → 0.702 | 0.213 → 0.211 | 0.819 → 0.992 |
| DX12 · 1 · 512² · opaque | 0.012 → 0.012 | 0.008 → 0.009 | 0.784 → 0.784 | 0.970 → 0.969 | 1.160 → 0.967 | 1.383 → 1.413 |
| DX12 · 1 · 512² · mixed | 0.011 → 0.012 | 0.009 → 0.009 | 0.795 → 0.795 | 0.979 → 0.975 | 1.206 → 1.352 | 1.384 → 1.304 |
| Vulkan · 1 · 512² · opaque | 0.006 → 0.006 | 0.017 → 0.017 | 0.592 → 0.592 | 0.718 → 0.733 | 0.760 → 0.763 | 1.089 → 1.064 |
| Vulkan · 1 · 512² · mixed | 0.005 → 0.006 | 0.017 → 0.017 | 0.615 → 0.614 | 0.742 → 0.741 | 0.942 → 1.009 | 0.977 → 1.047 |
| DX12 · 42 · 256² · opaque | 0.362 → 0.014 | 0.069 → 0.007 | 0.226 → 0.162 | 1.746 → 1.232 | 0.273 → 0.190 | 2.494 → 1.829 |
| DX12 · 42 · 256² · mixed | 0.361 → 0.013 | 0.063 → 0.007 | 0.218 → 0.163 | 1.680 → 1.212 | 0.252 → 0.174 | 2.311 → 1.749 |
| Vulkan · 42 · 256² · opaque | 0.139 → 0.007 | 0.078 → 0.011 | 0.218 → 0.150 | 1.118 → 0.902 | 0.247 → 0.161 | 1.718 → 1.315 |
| Vulkan · 42 · 256² · mixed | 0.141 → 0.007 | 0.078 → 0.011 | 0.220 → 0.152 | 1.132 → 0.856 | 0.246 → 0.162 | 1.733 → 1.060 |
| DX12 · 42 · 512² · opaque | 0.356 → 0.013 | 0.092 → 0.018 | 0.621 → 0.550 | 1.698 → 1.190 | 0.667 → 0.598 | 2.586 → 1.645 |
| DX12 · 42 · 512² · mixed | 0.364 → 0.014 | 0.090 → 0.018 | 0.617 → 0.508 | 1.671 → 1.209 | 0.672 → 0.594 | 2.599 → 1.718 |
| Vulkan · 42 · 512² · opaque | 0.144 → 0.007 | 0.099 → 0.028 | 0.457 → 0.389 | 1.131 → 0.939 | 0.514 → 0.449 | 1.748 → 1.376 |
| Vulkan · 42 · 512² · mixed | 0.141 → 0.007 | 0.097 → 0.028 | 0.449 → 0.379 | 1.104 → 0.909 | 0.526 → 0.450 | 1.680 → 1.296 |
| DX12 · 266 · 256² · opaque | 2.346 → 0.039 | 0.511 → 0.016 | 1.026 → 0.528 | 5.276 → 1.638 | 1.200 → 0.550 | 6.242 → 2.237 |
| DX12 · 266 · 256² · mixed | 2.318 → 0.038 | 0.512 → 0.014 | 1.028 → 0.531 | 5.268 → 1.725 | 1.223 → 0.546 | 6.318 → 2.210 |
| Vulkan · 266 · 256² · opaque | 0.909 → 0.021 | 0.477 → 0.023 | 0.862 → 0.407 | 2.604 → 1.127 | 1.058 → 0.459 | 3.460 → 1.584 |
| Vulkan · 266 · 256² · mixed | 0.920 → 0.021 | 0.480 → 0.023 | 0.851 → 0.410 | 2.625 → 1.141 | 0.995 → 0.458 | 3.498 → 1.731 |
| DX12 · 266 · 512² · opaque | 2.330 → 0.027 | 0.497 → 0.022 | 1.521 → 1.041 | 5.017 → 1.525 | 2.139 → 1.300 | 6.112 → 2.085 |
| DX12 · 266 · 512² · mixed | 2.359 → 0.028 | 0.504 → 0.022 | 1.526 → 1.043 | 5.022 → 1.565 | 2.400 → 1.304 | 6.148 → 2.289 |
| Vulkan · 266 · 512² · opaque | 0.898 → 0.015 | 0.578 → 0.030 | 1.313 → 0.767 | 2.532 → 1.107 | 1.638 → 0.773 | 3.407 → 1.698 |
| Vulkan · 266 · 512² · mixed | 0.894 → 0.015 | 0.543 → 0.029 | 1.369 → 0.766 | 2.836 → 1.103 | 1.701 → 0.775 | 3.784 → 1.713 |

</details>

### 3B — Index candidates by screen tile

**Decision at `4f7c2af`.** Retain batched gathering and use its full scan as the control. Keep individual gathering available for D.6 comparisons. Change only candidate lookup in the test compositor. Charge directory reconstruction and upload every frame, even for stationary timing fixtures.

- [x] Keep clipped winner storage. Compare the full rectangle scan with 8 × 8 and 16 × 16 directories. Use conservative per-view bounds including animated outlines, effect radius and near-plane crossings.
- [x] Count overlapping instances per tile, prefix-sum the counts into checked offsets and fill a flat list of candidates. Deduplicate repeated contributions from one instance. Preserve original draw order for depth ties across pages.
- [x] For each sample, visit only its tile’s candidates and check exact rectangle bounds before reading winners. Skip empty tiles safely. Fall back to the full scan if the directory cannot represent the complete view.
- [x] Record candidate counts, occupancy, directory bytes, construction and upload time, scan time and total cost. Include the cost of rebuilding after a camera or pose change.

```mermaid
flowchart LR
    A[Projected rectangles] --> B[Hardware pages]
    B --> C[Gather into clipped records]
    A --> D[Build tile candidate lists]
    C --> E[Read candidates per sample]
    D --> E
    E --> F[Reject behind opaque depth]
    F --> G[Sort and blend winners]
```

**Review** — Keep a directory only where savings survive construction costs. A directory can accelerate lookup while leaving the physical allocation unchanged.

**Implementation · Based on `4f7c2af`.** The [CPU directory](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/tiles.rs) stores one 32-bit offset per tile plus a sentinel, followed by original draw indices. Each instance has one half-open rectangle. Visiting its covered tiles once in draw order avoids duplicates while retaining distinct instances of the same model. Checked prefix sums, allocation checks and device limits guard the complete list. The [shader](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.wgsl) checks exact bounds before reading a clipped winner. Empty tile ranges write transparent output. If construction fails, the view uses the full scan.

Use the existing projected bone bounds, current maximum main and outline width, one-pixel guard and full-view fallback at near-plane crossings. The trial fades change alpha only and have no extra screen-space radius. Any future effect that expands coverage must expand the shared rectangle before atlas packing and binning. The tile directory adds storage without changing winner or compositor allocations.

**Verification.** All 77 default release plugin tests and the five focused GPU tests per backend passed. Repeat the 3A correctness command on Vulkan and DX12. The CPU test compares an odd 35 × 19 viewport against direct intersections, including coincident instances, exact tile edges, empty tiles and a one-byte budget shortfall. The GPU audit checks all four samples’ linear overlays and counters byte for byte against the batched full scan, including page reversal, ties and slot reuse. The scheduled comparisons matched the original single-dispatch-per-character reference for both tile sizes and the batched full scan on all 12 opaque and mixed cases per backend. The tests compare in memory, with no saved capture set.

#### 3B results

**Recommendation for review.** Carry 16 × 16 into 3C as the full-grid experiment. Retain the full scan for the single and partial views and as a control. Both tile sizes reduced measured GPU time in all 24 paired full-grid cases across both backends, resolutions, opacity settings and three rounds. Only 14/24 headless intervals improved with 16 × 16. There is no demonstrated general frame-rate gain or measured draw-count threshold. Leave live High and Auto unchanged.

| 266 characters at 512² | Scan GPU, ms | Total GPU, ms | Headless interval, ms |
| --- | ---: | ---: | ---: |
| Vulkan opaque | 0.375 → 0.262 | 0.769 → 0.658 | 1.162 → 1.203 |
| Vulkan mixed | 0.378 → 0.114 | 0.764 → 0.506 | 1.154 → 1.167 |
| DX12 opaque | 0.610 → 0.109 | 1.041 → 0.538 | 1.688 → 1.546 |
| DX12 mixed | 0.611 → 0.248 | 1.043 → 0.682 | 1.625 → 1.835 |

The table compares full scan → 16 × 16. At this size both directories capped work at four candidate rectangles per tile. The 16 × 16 directory required 9,892 B versus 31,184 B for 8 × 8. Median build and upload preparation together took about 9 µs on Vulkan and 13 µs on DX12 for opaque 16 × 16. The GPU savings exceed that cost on the full grid. Across partial views the median paired GPU saving was only 12 µs on Vulkan and 18 µs on DX12, with mixed interval results. On a single character DX12 intervals regressed in 11 of 12 comparisons with 16 × 16.

**Method.** RTX 5070 Ti, [3A release fixture](#3a-results), 4× MSAA and the same D.6 sRGB target. Use `RWR_SURFACE_PATH=trial` and `RWR_SURFACE_GATHER=batched`. Rotate `RWR_SURFACE_TILES` through `full`, `8`, `16`, moving the first mode to the end each round. Use separate processes for three rounds × three variants × three scenes × two backends × GPU diagnostics or uninstrumented wall intervals. Each runs both sizes and opacity settings. Keep 60 warm-up and 120 measured updates. All 108 logs are under `target/3b-surface-4f7c2af/`. Formatting and strict all-target plugin Clippy passed.

Every tiled frame rebuilds and uploads its list, including when the paused rectangles repeat. CPU upload measures creating and filling the GPU buffer. GPU timestamps measure the same render spans as 3A and do not isolate transfers. Headless intervals include directory preparation and CPU/GPU overlap. Both variants reuse projected bounds and atlas layout for timing. [3E](#3e--verify-moving-scenes) owns the full moving-camera and pose costs. The D.6 and 3A controls remain available.

<details>
<summary>Tile occupancy, bytes and CPU costs</summary>

Occupied tiles contain at least one candidate rectangle. Counts include background pixels inside those rectangles. The directory byte total includes its sentinel.

| Draws | View side, px | Tile side, px | Occupied / total | Peak candidates | Entries | Bytes |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 256 | 8 | 275/1024 | 1 | 275 | 5,200 |
| 1 | 256 | 16 | 78/256 | 1 | 78 | 1,340 |
| 1 | 512 | 8 | 912/4096 | 1 | 912 | 20,036 |
| 1 | 512 | 16 | 240/1024 | 1 | 240 | 5,060 |
| 42 | 256 | 8 | 895/1024 | 1 | 895 | 7,680 |
| 42 | 256 | 16 | 256/256 | 4 | 300 | 2,228 |
| 42 | 512 | 8 | 2823/4096 | 1 | 2823 | 27,680 |
| 42 | 512 | 16 | 865/1024 | 1 | 865 | 7,560 |
| 266 | 256 | 8 | 840/1024 | 4 | 1673 | 10,792 |
| 266 | 256 | 16 | 224/256 | 6 | 788 | 4,180 |
| 266 | 512 | 8 | 3086/4096 | 4 | 3699 | 31,184 |
| 266 | 512 | 16 | 840/1024 | 4 | 1448 | 9,892 |

Opaque CPU medians in µs, 8 × 8 / 16 × 16. Each profiled run uses the last 120 builds and uploads.

| Backend · draws · size | Build | Upload preparation |
| --- | ---: | ---: |
| DX12 · 1 · 256² | 1.8 / 0.9 | 7.5 / 7.5 |
| Vulkan · 1 · 256² | 1.8 / 0.8 | 3.0 / 2.7 |
| DX12 · 1 · 512² | 4.6 / 1.8 | 8.2 / 7.5 |
| Vulkan · 1 · 512² | 4.1 / 1.9 | 4.1 / 3.1 |
| DX12 · 42 · 256² | 2.5 / 1.8 | 7.6 / 7.6 |
| Vulkan · 42 · 256² | 2.9 / 1.9 | 3.0 / 2.7 |
| DX12 · 42 · 512² | 7.3 / 2.8 | 8.3 / 7.7 |
| Vulkan · 42 · 512² | 7.2 / 3.2 | 4.4 / 3.0 |
| DX12 · 266 · 256² | 5.6 / 4.2 | 7.7 / 7.5 |
| Vulkan · 266 · 256² | 6.3 / 4.7 | 3.0 / 2.5 |
| DX12 · 266 · 512² | 10.2 / 5.6 | 8.3 / 7.6 |
| Vulkan · 266 · 512² | 11.2 / 6.0 | 4.4 / 2.9 |

</details>

<details>
<summary>Full scan / 8 × 8 / 16 × 16 timings in ms</summary>

Median of three medians and median of three p95s, with mixed opacity as in 3A.

| Backend · draws · size and opacity | Scan GPU | GPU total | Interval | GPU p95 | Interval p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| DX12 · 1 · 256² opaque | 0.012 / 0.012 / 0.012 | 0.237 / 0.237 / 0.237 | 0.964 / 0.972 / 1.115 | 0.238 / 0.240 / 0.240 | 1.177 / 1.187 / 1.224 |
| DX12 · 1 · 256² mixed | 0.012 / 0.012 / 0.012 | 0.237 / 0.237 / 0.237 | 0.967 / 0.979 / 1.115 | 0.238 / 0.239 / 0.242 | 1.288 / 1.192 / 1.243 |
| Vulkan · 1 · 256² opaque | 0.019 / 0.017 / 0.017 | 0.206 / 0.205 / 0.204 | 0.721 / 0.740 / 0.703 | 0.210 / 0.209 / 0.208 | 1.013 / 0.974 / 0.821 |
| Vulkan · 1 · 256² mixed | 0.019 / 0.017 / 0.017 | 0.206 / 0.204 / 0.205 | 0.733 / 0.702 / 0.696 | 0.210 / 0.209 / 0.207 | 0.929 / 0.827 / 0.783 |
| DX12 · 1 · 512² opaque | 0.080 / 0.051 / 0.050 | 0.788 / 0.760 / 0.760 | 0.987 / 1.144 / 1.122 | 0.801 / 0.886 / 0.879 | 1.301 / 1.297 / 1.182 |
| DX12 · 1 · 512² mixed | 0.087 / 0.092 / 0.079 | 0.797 / 0.802 / 0.787 | 0.966 / 1.127 / 1.134 | 0.805 / 0.830 / 0.792 | 1.247 / 1.275 / 1.265 |
| Vulkan · 1 · 512² opaque | 0.047 / 0.047 / 0.048 | 0.589 / 0.589 / 0.590 | 0.731 / 0.744 / 0.726 | 0.686 / 0.714 / 0.712 | 1.011 / 0.919 / 0.874 |
| Vulkan · 1 · 512² mixed | 0.075 / 0.082 / 0.074 | 0.618 / 0.627 / 0.615 | 0.727 / 0.730 / 0.735 | 0.823 / 0.815 / 0.893 | 1.060 / 0.887 / 0.906 |
| DX12 · 42 · 256² opaque | 0.036 / 0.014 / 0.014 | 0.162 / 0.140 / 0.141 | 1.181 / 1.177 / 1.178 | 0.171 / 0.143 / 0.144 | 1.583 / 1.560 / 1.530 |
| DX12 · 42 · 256² mixed | 0.035 / 0.014 / 0.014 | 0.162 / 0.141 / 0.141 | 1.153 / 1.189 / 1.187 | 0.169 / 0.144 / 0.144 | 1.581 / 1.503 / 1.508 |
| Vulkan · 42 · 256² opaque | 0.031 / 0.020 / 0.019 | 0.150 / 0.137 / 0.137 | 0.995 / 1.009 / 1.004 | 0.153 / 0.141 / 0.141 | 1.185 / 1.099 / 1.190 |
| Vulkan · 42 · 256² mixed | 0.033 / 0.019 / 0.019 | 0.151 / 0.138 / 0.138 | 0.973 / 1.006 / 0.981 | 0.155 / 0.143 / 0.141 | 1.269 / 1.169 / 1.192 |
| DX12 · 42 · 512² opaque | 0.219 / 0.211 / 0.217 | 0.548 / 0.542 / 0.548 | 1.194 / 1.198 / 1.198 | 0.598 / 0.600 / 0.597 | 1.604 / 1.662 / 1.581 |
| DX12 · 42 · 512² mixed | 0.184 / 0.173 / 0.177 | 0.509 / 0.500 / 0.501 | 1.196 / 1.200 / 1.177 | 0.599 / 0.595 / 0.594 | 1.637 / 1.639 / 1.568 |
| Vulkan · 42 · 512² opaque | 0.095 / 0.093 / 0.093 | 0.384 / 0.385 / 0.381 | 0.965 / 0.994 / 0.983 | 0.440 / 0.392 / 0.393 | 1.310 / 1.203 / 1.274 |
| Vulkan · 42 · 512² mixed | 0.093 / 0.079 / 0.079 | 0.385 / 0.369 / 0.369 | 1.012 / 1.034 / 1.006 | 0.410 / 0.426 / 0.407 | 1.203 / 1.268 / 1.206 |
| DX12 · 266 · 256² opaque | 0.207 / 0.015 / 0.015 | 0.529 / 0.335 / 0.333 | 1.637 / 1.635 / 1.627 | 0.545 / 0.376 / 0.375 | 2.121 / 2.319 / 2.390 |
| DX12 · 266 · 256² mixed | 0.207 / 0.015 / 0.015 | 0.530 / 0.337 / 0.338 | 1.609 / 1.644 / 1.721 | 0.546 / 0.355 / 0.357 | 2.203 / 2.256 / 2.319 |
| Vulkan · 266 · 256² opaque | 0.120 / 0.019 / 0.019 | 0.407 / 0.307 / 0.307 | 1.231 / 1.238 / 1.256 | 0.415 / 0.311 / 0.311 | 1.600 / 1.329 / 1.365 |
| Vulkan · 266 · 256² mixed | 0.121 / 0.020 / 0.021 | 0.408 / 0.308 / 0.310 | 1.232 / 1.236 / 1.241 | 0.413 / 0.311 / 0.318 | 1.395 / 1.321 / 1.399 |
| DX12 · 266 · 512² opaque | 0.610 / 0.120 / 0.109 | 1.041 / 0.548 / 0.538 | 1.688 / 1.530 / 1.546 | 1.049 / 0.560 / 0.558 | 2.299 / 2.144 / 2.497 |
| DX12 · 266 · 512² mixed | 0.611 / 0.245 / 0.248 | 1.043 / 0.679 / 0.682 | 1.625 / 1.611 / 1.835 | 1.069 / 0.696 / 0.839 | 2.362 / 2.115 / 2.439 |
| Vulkan · 266 · 512² opaque | 0.375 / 0.262 / 0.262 | 0.769 / 0.659 / 0.658 | 1.162 / 1.170 / 1.203 | 0.773 / 0.668 / 0.665 | 1.338 / 1.269 / 1.484 |
| Vulkan · 266 · 512² mixed | 0.378 / 0.112 / 0.114 | 0.764 / 0.503 / 0.506 | 1.154 / 1.199 / 1.167 | 0.773 / 0.511 / 0.542 | 1.261 / 1.345 / 1.225 |

</details>

### 3C — Compact the compositor output

At `9b98cfb`, retain batched gathering and compare output layouts using 16 × 16 tiles on the full grid and the full scan elsewhere. Preserve the 32-byte timing control with counter writes disabled. Keep the per-sample colour at full precision.

- [x] Retain the 32-byte output with coverage counters for audits. In the timed variant, change both the allocation and shader stride to a 16-byte premultiplied RGBA value per sample. Update the blend reader in lockstep.
- [x] Keep the separate 16-byte per-instance winner records intact. Compare linear overlays and resolved images against the audit variant. Check all four sample masks, opaque blockers and transparent backgrounds.
- [x] Verify that the 512² output falls from 33.6 MB to 16.8 MB. Measure actual allocation and GPU time separately. Check binding limits before attempting larger views.

**Review** — Confirm the saving survives real allocation and that disabling diagnostics leaves the image unchanged.

**Implementation · Based on `9b98cfb`.** [OutputLayout](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/compute.rs) controls allocation and supplies the same vector count to the [compute writer](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.wgsl) and [blend reader](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/compute.wgsl). The last vector always holds the four premultiplied float components. Audit mode writes a preceding vector of counters. The padded control skips the counter write while keeping the original gap. Compact mode removes the gap. Both timing paths use identical arithmetic and four sample masks. Check buffer and storage binding limits before allocation.

**Correctness.** The [output comparison](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/output.rs) checks four samples per pixel before blending and compares the resolved images separately. It includes a transparent clear and an opaque panel across the cowboy. The audit confirms the panel rejects covered samples. Each backend passed all six mixed scenes at the viewer’s RGBA16F camera setting, including bitwise equality of all three layouts’ linear overlays and resolved images. The [scheduled check](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review.rs) also matched padded and compact opaque output in all six scenes per backend.

**Two separate strict checks remain open.** With the linear camera, the experimental opaque composite differed from Medium by one encoded level in 15–232 bytes per view on both backends. This occurred with the 32-byte control too. Medium and High agreed. With the original sRGB camera Vulkan passed. DX12 again showed intermittent differences after identical linear samples. In the final run one compact image differed from audit by up to 53 levels and the separate scheduled comparison also failed. Keep these assertions strict. The evidence supports the layout change on the linear camera, without establishing general parity between render paths.

#### 3C results

**Accepted decision.** Use the 16-byte RGBA32F output as the reference for subsequent experiments. Keep the padded timing control and the full audit path. The smaller layout preserved every tested linear overlay and all RGBA16F camera results relative to the control. Retain the strict cross-renderer and sRGB checks above as separate follow-ups. The live renderer stays unchanged.

**Memory.** Actual GPU buffer sizes halved from 8 to 4 MiB at 256² and 32 to 16 MiB at 512². The separate 16-byte winner records did not change. Both backends reported a 2,147,483,644 B storage binding limit on this machine. Check the smaller of the binding and buffer limits per device. The CPU test exercises the exact fit, an insufficient budget, zero dimensions and overflow. Larger views remain unmeasured.

| Backend · size | Median reduction in allocator peak | Median paired GPU saving | Faster GPU totals | Shorter headless intervals |
| --- | ---: | ---: | ---: | ---: |
| Vulkan · 256² | 4.00 MiB | 0.0077 ms | 18/18 | 8/18 |
| DX12 · 256² | 4.00 MiB | 0.0019 ms | 17/18 | 8/18 |
| Vulkan · 512² | 16.00 MiB | 0.0639 ms | 18/18 | 8/18 |
| DX12 · 512² | 15.16 MiB | 0.0892 ms | 18/18 | 14/18 |

Each row covers three rounds × three scenes × two opacity cases. Allocation is the peak of 16 post-timing wgpu allocator observations, including other resources. It fell in all 72 comparisons. This is distinct from physical VRAM residency. Both the scan and the blend took less GPU time in every pair. Total measured GPU spans fell in 71/72 pairs, but only 38/72 headless intervals improved. Do not infer a displayed FPS gain.

**Reproduction.** Run the [3A release harness](#3a-results) on the RTX 5070 Ti with `RWR_CAMERA_HDR=1` to use the viewer’s linear camera for both variants. Use `RWR_SURFACE_PATH=trial`, `RWR_SURFACE_GATHER=batched` and `RWR_SURFACE_TILES=16` for the 266-character grid or `full` for the 42-character view and single cowboy. Alternate `RWR_SURFACE_OUTPUT=padded` and `compact` (default) in AB, BA, AB order. Keep diagnostic timestamps and wall intervals in separate processes. The 72 timing logs under `target/3c-surface-9b98cfb/` use 60 warm-up and 120 measured updates per case. Compare within this series because 3B used sRGB.

Workspace formatting, strict plugin Clippy and 78 default release library tests passed. Repeat the 3A visible suite with `RWR_CAMERA_HDR=1` for the linear checks (5/6 per backend, strict opaque comparison above). Run `sampleable_float_camera_colour` separately for the explicit background control (passed both). For the sRGB diagnostic unset `RWR_CAMERA_HDR` and run `compact_samples_match_audit scheduled_opaque_parity --ignored --test-threads=1 --nocapture`. The final sRGB run passed 2/2 on Vulkan and 0/2 on DX12. See `*-hdr-final.log`, `*-srgb-final.log` and the earlier isolated repeat logs. No comparison tolerance changed.

<details>
<summary>Padded / compact timings in ms</summary>

Median of three medians and median of three p95s. The fixed camera and pose, 4× MSAA, visibility cutoff and opacity cases follow 3B.

| Backend · draws · size and opacity | Scan GPU | Blend GPU | GPU total | Interval | GPU p95 | Interval p95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| DX12 · 1 · 256² opaque | 0.0120 / 0.0115 | 0.0148 / 0.0143 | 0.2381 / 0.2371 | 0.9679 / 0.9693 | 0.2455 / 0.2406 | 1.3764 / 1.3613 |
| DX12 · 1 · 256² mixed | 0.0118 / 0.0113 | 0.0148 / 0.0143 | 0.2383 / 0.2371 | 0.9678 / 0.9591 | 0.2447 / 0.2406 | 1.2993 / 1.2958 |
| Vulkan · 1 · 256² opaque | 0.0189 / 0.0136 | 0.0123 / 0.0100 | 0.2071 / 0.1992 | 0.7350 / 0.7180 | 0.2122 / 0.2040 | 1.0449 / 1.0251 |
| Vulkan · 1 · 256² mixed | 0.0189 / 0.0128 | 0.0123 / 0.0100 | 0.2068 / 0.1984 | 0.6941 / 0.7174 | 0.2120 / 0.2035 | 0.9070 / 1.0459 |
| DX12 · 1 · 512² opaque | 0.1124 / 0.0284 | 0.0348 / 0.0312 | 0.8253 / 0.7342 | 1.0023 / 0.9535 | 1.2173 / 0.7575 | 1.4465 / 1.2986 |
| DX12 · 1 · 512² mixed | 0.1091 / 0.0284 | 0.0351 / 0.0310 | 0.8207 / 0.7337 | 1.0031 / 0.9673 | 1.2275 / 0.9449 | 1.3655 / 1.3199 |
| Vulkan · 1 · 512² opaque | 0.0538 / 0.0407 | 0.0333 / 0.0228 | 0.6021 / 0.5765 | 0.7523 / 0.7261 | 0.8584 / 0.5929 | 1.0696 / 1.1171 |
| Vulkan · 1 · 512² mixed | 0.0581 / 0.0305 | 0.0328 / 0.0200 | 0.6060 / 0.5640 | 0.7254 / 0.6921 | 0.7741 / 0.5796 | 1.0102 / 0.8490 |
| DX12 · 42 · 256² opaque | 0.0356 / 0.0343 | 0.0151 / 0.0146 | 0.1646 / 0.1605 | 1.2023 / 1.1896 | 0.1820 / 0.1651 | 1.7359 / 1.9374 |
| DX12 · 42 · 256² mixed | 0.0353 / 0.0340 | 0.0151 / 0.0146 | 0.1633 / 0.1618 | 1.1947 / 1.1884 | 0.1782 / 0.1672 | 1.6658 / 1.9550 |
| Vulkan · 42 · 256² opaque | 0.0325 / 0.0284 | 0.0138 / 0.0118 | 0.1516 / 0.1459 | 0.9233 / 0.9009 | 0.1610 / 0.1526 | 1.4953 / 1.1476 |
| Vulkan · 42 · 256² mixed | 0.0325 / 0.0284 | 0.0136 / 0.0120 | 0.1521 / 0.1462 | 0.8510 / 0.9109 | 0.1610 / 0.1518 | 1.0900 / 1.3489 |
| DX12 · 42 · 512² opaque | 0.2483 / 0.0963 | 0.0412 / 0.0320 | 0.5827 / 0.4188 | 1.1753 / 1.2010 | 0.6021 / 0.4257 | 1.7183 / 1.8890 |
| DX12 · 42 · 512² mixed | 0.2271 / 0.0965 | 0.0381 / 0.0320 | 0.5576 / 0.4196 | 1.2133 / 1.1790 | 0.6042 / 0.4270 | 1.8617 / 1.8010 |
| Vulkan · 42 · 512² opaque | 0.2342 / 0.0684 | 0.0379 / 0.0271 | 0.5294 / 0.3530 | 0.8964 / 0.9173 | 0.5745 / 0.3640 | 1.1840 / 1.3706 |
| Vulkan · 42 · 512² mixed | 0.0991 / 0.0681 | 0.0348 / 0.0233 | 0.3917 / 0.3476 | 0.9074 / 0.9267 | 0.4419 / 0.3576 | 1.4144 / 1.4210 |
| DX12 · 266 · 256² opaque | 0.0156 / 0.0146 | 0.0154 / 0.0148 | 0.3338 / 0.3313 | 1.6226 / 1.7293 | 0.3730 / 0.3405 | 2.1428 / 2.6252 |
| DX12 · 266 · 256² mixed | 0.0151 / 0.0143 | 0.0151 / 0.0146 | 0.3364 / 0.3343 | 1.6663 / 1.6392 | 0.3564 / 0.3410 | 2.2395 / 2.2943 |
| Vulkan · 266 · 256² opaque | 0.0210 / 0.0161 | 0.0133 / 0.0105 | 0.3082 / 0.3011 | 1.1131 / 1.1531 | 0.3190 / 0.3095 | 1.3401 / 1.8219 |
| Vulkan · 266 · 256² mixed | 0.0210 / 0.0159 | 0.0141 / 0.0108 | 0.3095 / 0.3011 | 1.1492 / 1.1646 | 0.3195 / 0.3103 | 1.7547 / 1.7053 |
| DX12 · 266 · 512² opaque | 0.1129 / 0.0655 | 0.0371 / 0.0317 | 0.5432 / 0.4905 | 1.5290 / 1.5020 | 0.5573 / 0.4943 | 2.1415 / 2.0253 |
| DX12 · 266 · 512² mixed | 0.1124 / 0.0627 | 0.0374 / 0.0325 | 0.5432 / 0.4882 | 1.6162 / 1.5441 | 0.5583 / 0.4954 | 2.1505 / 2.0954 |
| Vulkan · 266 · 512² opaque | 0.2629 / 0.0509 | 0.0399 / 0.0282 | 0.6630 / 0.4396 | 1.1134 / 1.1235 | 0.6712 / 0.4426 | 1.6311 / 1.6461 |
| Vulkan · 266 · 512² mixed | 0.1216 / 0.0479 | 0.0366 / 0.0282 | 0.5151 / 0.4311 | 1.1071 / 1.1082 | 0.5279 / 0.4419 | 1.7434 / 1.6663 |

</details>

### 3C.2 — Investigate packed RGBA16F

Keep all sorting and blending arithmetic in 32-bit float. Pack only the final premultiplied overlay with two `pack2x16float` calls, then unpack in the blend reader. An 8-byte sample reduces the calculated 4× output to 63.3 MiB at 1080p or 253.1 MiB at 4K. The intermediate overlay is quantised before blending over the background, so a float camera alone cannot guarantee identical results.

- [x] Compare against the 16-byte reference on both backends. Inspect alpha near zero and one, colour fringes, intersecting fades, MSAA edges, opaque blockers and transparent backgrounds. Keep strict audit checks.
- [x] Measure memory and total GPU cost including conversion. Review the visual differences and binding limits before any adoption.

#### 3C.2 results

**Accepted decision.** Carry the 8-byte packed output into 3D. Keep the 16-byte output as the test harness default and full-precision reference. Packing halved the output and reduced measured GPU time in 71/72 pairs, but changed some Vulkan colours. Require separate visual approval before adopting it for live rendering.

**Trial based on `1d16c94`.** The [compute writer](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.wgsl) uses the same full-precision sample calculation for both layouts. Only the packed entry point stores RG and BA as two 32-bit words. The [blend reader](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/compute.wgsl) unpacks each sample separately before hardware blending. The 16-byte winner records, four sample masks, opacity cutoff and live renderer are unchanged.

**Precision.** The [readback test](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/output.rs) checks each component against the two neighbouring binary16 values and requires exact preservation of representable inputs. All ten cases passed on each backend. The existing strict 3C audit also passed on both. The table compares each backend with its own 16-byte reference on an RGBA16F camera. Entries count pixels with any changed channel after resolve and sRGB encoding.

| Scene | Vulkan changed pixels | Largest RGB difference out of 255 | DX12 changed pixels |
| --- | ---: | ---: | ---: |
| Transparent clear and opaque panel · 256² / 512² | 17 / 35 | 1 | 0 / 0 |
| Partial grid · 256² / 512² | 71 / 248 | 1 | 0 / 0 |
| Full grid · 256² / 512² | 132 / 422 | 1 | 0 / 0 |
| Overlapping sweep and 37% opacity · 512² | 3,413 | 2 | 0 |
| Both at 0.0001 · 512² | 0 | 0 | 0 |
| Both one float step below 1 · 512² | 16,730 | 2 | 0 |
| Both opaque · 512² | 318 | 1 | 0 |

Final alpha bytes matched throughout. At nearly full opacity, Vulkan rounded 105,805 intermediate alpha samples up to one. DX12 rounded none up, but its maximum linear alpha error reached 0.00048822 in this case. The exact final DX12 bytes therefore do not imply exact intermediate values. Quantisation happens after the last per-cloud visibility decision. Never feed this rounded alpha back into opaque rejection. Side-by-side inspection of the Vulkan 512² crossing, nearly opaque, panel and full-grid pairs revealed no obvious new fringes or missing silhouettes. These are static checks.

The two-level changes were confined to green over saturated green. Vulkan lowered that channel by two in 88 crossing pixels and 15,916 nearly opaque pixels. Do not treat the 8-byte variant as a bit-exact substitute for the 16-byte reference.

**Reproduce.** Use the default release plugin test binary and the 3C settings on the RTX 5070 Ti with `RWR_DIR`, `RWR_CAMERA_HDR=1` and `WGPU_BACKEND=vulkan` or `dx12`. Run `packed_overlay_precision compact_samples_match_audit --ignored --test-threads=1 --nocapture`. Set `RWR_PACKED_REVIEW` to a fresh, existing directory per backend to save raw resolved RGBA8. The two overlapping cowboys use the same running pose, offset by (6, 0, −8). The nearly opaque input is the largest f32 below one.

Local evidence is under `target/3c2-surface-1d16c94/`. Group the resulting `<case>-<layout>.rgba` files as `<backend>/<layout>/<case>.rgba` for the [capture comparison](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures). The byte-only control manifests and reports in `experiments/3c2-surface-1d16c94/` matched 1/10 Vulkan and 10/10 DX12 cases. The strict 3C audit compares original layouts separately. The earlier cross-renderer and sRGB questions remain open.

**Cost including conversion.** Repeat the [3C timing procedure](#3c-results) with `RWR_SURFACE_OUTPUT=compact` (A) and `packed` (B), alternating AB, BA, AB in fresh release processes. Set `RWR_SURFACE_GRID=1` for the full grid, `partial` for the partial grid and leave it unset for the single view. There were 72 processes across both backends, three views, two layouts, three rounds and separate GPU and wall runs. Each measured both resolutions and both opacity cases. The figures below are medians of paired savings across 18 cases per row.

| Backend · size | Output buffer | Allocator peak saved | GPU time saved | Faster GPU totals | Shorter headless intervals |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan · 256² | 4 → 2 MiB | 2.00 MiB | 1.66 µs | 18/18 | 7/18 |
| DX12 · 256² | 4 → 2 MiB | 2.00 MiB | 2.43 µs | 17/18 | 6/18 |
| Vulkan · 512² | 16 → 8 MiB | 8.00 MiB | 16.00 µs | 18/18 | 10/18 |
| DX12 · 512² | 16 → 8 MiB | 10.00 MiB | 10.75 µs | 18/18 | 10/18 |

The output size is exact. Whole-scene wgpu allocations fell in 67/72 pairs and include other resources. The extra 2 MiB on DX12 at 512² cannot be attributed to packing alone. Both backends reported a 2,147,483,644 B storage binding limit. The derived 4K output fits this limit, subject to the device buffer limit and memory available for the other resources. No resolution above 512² was measured.

For the full grid at 512², median GPU totals changed from 0.4390 to 0.4145 ms opaque and 0.4308 to 0.4060 ms mixed on Vulkan. DX12 went from 0.4910 to 0.4498 ms opaque and 0.4879 to 0.4470 ms mixed. The only slower pair was on DX12 at 256² (+0.51 µs). Only 33/72 headless intervals improved. No viewer FPS gain established.

**Verification.** Workspace formatting, strict all-target plugin Clippy and 78 default release plugin tests passed (55 ignored). Both backends passed the two targeted precision and audit tests plus `sampleable_float_camera_colour`. These diagnostics leave the earlier strict sRGB and cross-renderer comparisons unchanged.

### 3D — Evaluate sparse allocation

The [3D.2 fixture](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial.rs) selects `OutputLayout::Packed` for all variants. Account for the shared 8-byte output separately from the 16-byte winner records stored per character per sample. The earlier 3C.2 comparison uses `RWR_SURFACE_OUTPUT=packed` or `compact` for full precision.

Use the [tile estimates](#tile-estimates-from-the-hardware-reference) to decide whether changing storage is worthwhile. At 256², dropping every empty 8 × 8 tile could save at most 12.7% of clipped area before metadata. The table below describes raw owner and depth storage only. A gathered winner at 16 bytes per sample costs twice as much.

| Tile | Possible contributors | Independent layers | Payload at 16 × 16 and 4× |
| --- | --- | ---: | ---: |
| Empty sky | None | 0 | 0 |
| Left | A | 1 | 8 KiB |
| Centre | A and B overlap | 2 | 16 KiB |
| Right | B | 1 | 8 KiB |

Layer zero can hold A on the left and B on the right. The centre tile needs both. Splitting the image this way avoids giving either cloud a dedicated full-screen allocation.

#### 3D.1 — Measure occupancy

- [x] Count independent character layers per screen tile, including overlaps, partial edge tiles and zero-alpha winners.
- [x] Recheck the 256² baseline, then measure viewer resolutions through 1080p and 4K where supported on Vulkan and DX12.
- [x] Compare clipped rectangles, clipped tile layers and whole tile layers. Account for metadata, spare capacity, empty-tile detection, clears and dispatches. Separate estimates from measured costs.

**Review** — Decide whether the savings justify implementing a sparse allocator.

**Method · Based on `78fe897`.** The [untimed audit](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/occupancy.rs) reads the existing dense winner buffer after composition. The compositor reuses link words, but the depth sentinel survives sorting. Count an instance once in each screen tile where any of its four MSAA samples at any pixel has a winner. Depth zero and alpha zero count. The [tile counter](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/audit.rs) clips at the original rectangle and checks that the areas partition its allocation. A synthetic 9 × 5 test includes two coincident instances, one hit in the last sample lane and a one-pixel corner tile.

Each `view` row records the scene, width, height, visible instance count, atlas pages, gather dispatches, winner bytes, occupied samples and packed output bytes. Each `layers` row records tile side, candidate and occupied instance-tile counts, clipped occupied pixels and a histogram. Bin N counts screen tiles containing exactly N independent layers, including empty tiles in bin zero. This readback deliberately excludes frame-time measurement.

#### 3D.1 results

**Recommendation for review.** Prototype 8 × 8 storage tiles with the current clipped rectangles as the control. Start with whole occupied tiles and check the full grid against 4 × 4 before deciding whether edge clipping is worthwhile. Keep the 16 × 16 full-grid candidate lookup independent of storage tile size. No allocator or live renderer changes in 3D.1.

**Measured occupancy.** Vulkan and DX12 each repeated all 100 of their own data rows exactly. Both reproduced the 256² grid baseline of 1,016 occupied 8 × 8 layers from 1,673 candidates, covering 37,169 of 42,586 clipped pixels. The best possible clipped saving there is 12.7% before overhead. At 512² it rises to 19.6%. At 1080p and 4K it reaches 28.6% and 38.5%. The partial view contains 42 characters at square sizes and 78 at 16:9. Keep aspect ratios separate when interpreting scale.

Both backends produced identical tile histograms, candidate counts and clipped areas in all 80 combinations. The only sample-count difference was the 4K partial grid, with 7,207,623 occupied samples on Vulkan and 7,207,621 on DX12. The cause is unresolved. No pixel parity claim follows from equal occupancy.

**Storage comparison · 8 × 8.** D/P/G lists visible draws, atlas pages and measured batched gather dispatches. Dense is the current winner buffer in MiB. Fill is the fraction of its samples with winners. Layers counts occupied versus candidate instance-tile pairs. The last five columns are estimates. Clipped and whole are raw occupied payloads in MiB. Budget adds 10% spare payload to clipped and charges the metadata estimate below. Savings apply to the winner buffer only.

| View | D/P/G | Dense | Fill | Layers | Clipped | Whole | Metadata | Budget | Saving |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Single · 1280 × 720 | 1 / 1 / 1 | 6.7 | 46.2% | 913 / 1,836 | 3.6 | 3.6 | 0.1 | 4.0 | 40.5% |
| Single · 1920 × 1080 | 1 / 1 / 1 | 15.1 | 46.3% | 1,965 / 3,939 | 7.7 | 7.7 | 0.2 | 8.6 | 42.8% |
| Single · 3840 × 2160 | 1 / 1 / 1 | 59.8 | 46.7% | 7,500 / 15,554 | 29.3 | 29.3 | 0.7 | 33.0 | 44.9% |
| Full · 1280 × 720 | 266 / 2 / 2 | 14.4 | 35.0% | 3,247 / 5,887 | 10.9 | 12.7 | 0.1 | 12.2 | 15.6% |
| Full · 1920 × 1080 | 266 / 2 / 2 | 30.3 | 37.4% | 6,272 / 10,431 | 21.7 | 24.5 | 0.3 | 24.1 | 20.5% |
| Full · 3840 × 2160 | 266 / 2 / 2 | 112.1 | 40.4% | 18,226 / 34,283 | 68.9 | 71.2 | 1.0 | 76.8 | 31.5% |
| Partial · 1280 × 720 | 78 / 1 / 1 | 35.0 | 35.0% | 4,821 / 10,272 | 18.5 | 18.8 | 0.2 | 20.5 | 41.3% |
| Partial · 1920 × 1080 | 78 / 1 / 1 | 77.0 | 35.7% | 9,576 / 21,848 | 37.0 | 37.4 | 0.5 | 41.2 | 46.5% |
| Partial · 3840 × 2160 | 78 / 1 / 1 | 301.3 | 36.5% | 33,389 / 81,093 | 130.1 | 130.4 | 1.7 | 144.8 | 51.9% |
| Overlap · 1280 × 720 | 2 / 2 / 2 | 12.6 | 45.4% | 1,680 / 3,386 | 6.5 | 6.6 | 0.1 | 7.3 | 42.0% |
| Overlap · 1920 × 1080 | 2 / 2 / 2 | 28.2 | 45.7% | 3,644 / 7,380 | 14.2 | 14.2 | 0.2 | 15.9 | 43.8% |
| Overlap · 3840 × 2160 | 2 / 2 / 2 | 112.0 | 46.1% | 13,846 / 29,318 | 54.1 | 54.1 | 0.9 | 60.4 | 46.0% |

**Accounting assumptions.** Each covered pixel reserves four 16-byte winners. Clipped payload sums the rectangle intersections of occupied tiles. Whole payload reserves the entire tile per occupied layer. Charge 16 bytes per candidate for instance, offset, occupancy and scan scratch, plus a 4-byte offset per screen tile and a final sentinel. This is an illustrative extra directory even where 3B already builds one. Spare capacity applies only to sparse payload in this comparison. More scan scratch, allocation granularity and resize peaks remain unmeasured. At 25% spare, clipped 8 × 8 still saves an estimated 22.3% on the 4K full grid and 45.4% on the 4K partial grid.

The measured packed output remains 63.3 MiB at 1080p and 253.1 MiB at 4K. The shared 4× owner/depth atlas has the same logical byte count and is cleared and reused for each page. Neither is reduced here. The CPU readback buffer is diagnostic only.

**Tile size sensitivity.** Each cell estimates percentage saved for clipped / whole occupied layers under the same budget. Negative values mean growth.

| View | 4 × 4 | 8 × 8 | 16 × 16 | 32 × 32 |
| --- | ---: | ---: | ---: | ---: |
| Single · 1920 × 1080 | 41.8 / 41.8 | 42.8 / 42.8 | 39.6 / 39.5 | 31.3 / 29.3 |
| Single · 3840 × 2160 | 42.5 / 42.5 | 44.9 / 44.9 | 43.2 / 43.2 | 39.4 / 39.2 |
| Full · 1920 × 1080 | 33.9 / 33.1 | 20.5 / 10.2 | 2.6 / -32.9 | -5.5 / -147.6 |
| Full · 3840 × 2160 | 39.7 / 39.4 | 31.5 / 29.3 | 17.4 / 1.9 | 0.8 / -44.6 |
| Partial · 1920 × 1080 | 51.4 / 51.4 | 46.5 / 45.9 | 35.9 / 32.0 | 20.1 / 4.5 |
| Partial · 3840 × 2160 | 54.0 / 54.0 | 51.9 / 51.8 | 45.7 / 44.9 | 34.9 / 30.3 |
| Overlap · 1920 × 1080 | 44.0 / 44.0 | 43.8 / 43.6 | 39.8 / 39.5 | 31.9 / 29.0 |
| Overlap · 3840 × 2160 | 44.8 / 44.8 | 46.0 / 46.0 | 44.0 / 43.8 | 39.6 / 39.2 |

- **Overlap.** The 4K cowboy pair had 118,927 empty 8 × 8 screen tiles, 7,500 with one layer and 3,173 with two. The latter each need two independent records per covered sample. The full grid had only two double-layer tiles at that size. Verify both workloads.
- **Detection and dispatch.** These figures know occupancy after gathering. Allocating all 81,093 candidate 8 × 8 layers in the 4K partial view would cost 316.8 MiB before overhead, exceeding the existing 301.3 MiB. To save space, detect empty layers before writing winners, while each page is available. Compare a mark, prefix scan and gather against the existing gather. Budget at least two extra dispatches per page for separate marking and scanning, potentially more for hierarchical scans. Overwrite every flag or charge its clear explicitly. Preserve the existing owner and depth clears. Check dispatch limits and use multiple dimensions where required. No new dispatch timings were measured.
- **Trade-off.** At 4K the partial grid needs 315,230 candidate checks at 4 × 4 versus 81,093 at 8 × 8. The smaller size saves only another 6.1 MiB of clipped budget there. On the full grid it saves another 9.2 MiB. Whole 8 × 8 costs about 0.4 MiB more than clipped on the 4K partial grid but 3.1 MiB more on the 1080p full grid. Measure timing before choosing a layout.

**Reproduction.** Build with `cargo test --locked --release -p bevy_voxel_anim --lib --no-run`. Set `RWR_DIR` to the installation, `RWR_CAMERA_HDR=1` and `WGPU_BACKEND=vulkan` or `dx12`. Run the release test binary with `surface_tile_occupancy --ignored --test-threads=1 --nocapture`. The fixture selects packed output, batched gather and the 3B scan policy directly. It uses High with 4× MSAA, the 16 px cutoff, vanilla running at time zero and alternating half and full opacity. The overlap fixture reuses the 3C.2 positions. The initial harness incorrectly checked ordinary submissions after atlas diversion. The corrected run checks that all expected draws reach the atlas and none use ordinary submission.

**Verification.** RTX 5070 Ti, both backends. Local logs under `target/3d1-surface-78fe897/` include `*-occupancy-final.log` and `*-review.log`. The repeat added `compact_samples_match_audit packed_overlay_precision vanilla_grid every_visible_draw_including_shared_poses`. All five tests passed on each backend. Workspace formatting, strict plugin Clippy and 79 default release plugin tests passed (56 ignored).

#### 3D.2 — Prototype whole occupied tiles

The 3D.1 review approved an 8 × 8 trial with a 4 × 4 full-grid comparison. Try fusing tile detection and reservation into the batched gather. Measure the cost of workgroup synchronisation and one global atomic reservation per occupied layer. Keep allocation order independent of draw order.

**Implementation based on `666c642`.** The [pool](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/sparse.rs) reuses the rectangle’s spare word for the start of its tile directory. Each candidate instance-tile pair has one 4-byte entry. Word zero counts reservations across all batches and pages. Only this counter is cleared. The [gather shader](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.wgsl) overwrites every entry, including empty tiles. A workgroup covers one tile and all four samples, using 256 invocations at 8 × 8 or 64 at 4 × 4. An occupied group takes one atomic reservation, broadcasts the slot and stores its winners. The two workgroup words live only for that dispatch. The GPU needs no extra mark or prefix-scan dispatch.

**Safety.** Each occupied layer reserves a disjoint range of 16-byte sample records. A zero-alpha owner counts. The compositor walks the original instance order and resolves the slot by instance and pixel before consulting depth. Atomic order never breaks ties. The candidate directory retains the full-scan fallback. The sort retains one link per winner with no fixed overlap limit. A pool overflow counts the required slots but suppresses the whole overlay before traversal. The test deliberately exhausts a one-tile pool at 257 × 193, verifies an empty result and retries with the exact count against the dense image. Both backends passed. Views exceeding checked buffer and dispatch limits are unsupported in this prototype.

- [x] Assign checked ranges in a shared pool. Map each layer to an instance, pair ownership with depth and verify ties against hardware. Keep the same compositor for a future [compute rasteriser comparison](plan_00025_compute_rasterisation.md#94--investigate-overlapping-transparency).
- [x] Force pool exhaustion, suppress incomplete output and verify an exact retry against the dense reference.
- [x] [Verify remaining bin, sort and allocation limits](#3e5a-results) before accepting larger scenes. Retry in exact batches of tiles or report an unsupported workload. Never drop rear clouds.
- [x] Account for persistent winner storage and the directory separately from [workgroup-local reuse](plan_00033_screen_space_outlines.md#stage-3--draw-internal-contours) and [tiled visibility work](../plan_00034_voxel_visibility_optimisation.md#stage-7--give-each-tile-one-owner).

##### 3D.2 correctness and storage

Based on `666c642`, before the pacing edit. Six release checks passed on each of Vulkan and DX12 with `RWR_CAMERA_HDR=1`, installed vanilla assets and the [sparse trial](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial.rs). The plugin test binary ran `sparse_ties sparse_pool_overflow sparse_surfaces_match_hardware compact_samples_match_audit vanilla_grid every_visible_draw_including_shared_poses --ignored --test-threads=1 --nocapture`. See `target/3d2-surface-666c642/{vulkan,dx12}-parity.log`. The regular release suite passed 80 tests with 60 ignored.

The frozen single, partial and full views matched dense storage at 1080p and 4K. Checks included per-sample winners before sorting, packed output and resolved images. Additional fixtures covered odd-sized overlaps, equal depths, reversed page order and zero-alpha owners. Calibrate occupied slots outside timing, then reserve 10% extra rounded up. Moving scenes still need a capacity policy.

| View | Tile | Used / reserved slots | Directory KiB | Dense MiB | Pool + directory MiB | Saved MiB | Saved |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Single · 1080p | 8 × 8 | 1,965 / 2,162 | 15.4 | 15.08 | 8.46 | 6.62 | 43.9% |
| Single · 4K | 8 × 8 | 7,500 / 8,250 | 60.8 | 59.79 | 32.29 | 27.51 | 46.0% |
| Partial · 1080p | 8 × 8 | 9,576 / 10,534 | 85.3 | 76.95 | 41.23 | 35.72 | 46.4% |
| Partial · 4K | 8 × 8 | 33,389 / 36,728 | 316.8 | 301.26 | 143.78 | 157.48 | 52.3% |
| Full · 1080p | 8 × 8 | 6,272 / 6,900 | 40.8 | 30.33 | 26.99 | 3.34 | 11.0% |
| Full · 1080p | 4 × 4 | 17,913 / 19,705 | 138.5 | 30.33 | 19.38 | 10.95 | 36.1% |
| Full · 4K | 8 × 8 | 18,226 / 20,049 | 133.9 | 112.14 | 78.45 | 33.70 | 30.0% |
| Full · 4K | 4 × 4 | 59,668 / 65,635 | 486.1 | 112.14 | 64.57 | 47.57 | 42.4% |

These are requested winner-storage bytes. The directory includes its reservation counter. Total VRAM also includes visibility scratch, compaction, attachments, compositor resources, in-flight work and driver allocations.

##### 3D.2 timing interruption

The first Vulkan timing process reached the **dense** 3840 × 2160 full grid after the 1080p cases. The [collector](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review.rs) exhausted 480 measurement updates with only 48 of 120 required fresh, complete GPU timestamp sets. This count cannot establish how many frames completed or remained queued. Exclude the entire timing run from comparisons. The retry stopped during compilation. See `target/3d2-surface-666c642/vulkan-1-gpu.log`.

The user observed the 16 GB card filling and 100% GPU 3D utilisation. Memory returned to about 1.6 GiB after stopping. No peak trace was recorded. The camera-colour trial waited for frame completion, while this loop could run ahead. [Hybrid::surface_page](../../../crates/bevy_animated_pointclouds/src/render/indirect/hybrid.rs) also creates new visibility and compaction buffers per atlas page. These are plausible contributors. The evidence cannot establish a leak or attribute the peak to sparse tiles.

At 4K, four samples × four bytes × 3840 × 2160 costs **126.6 MiB per page** before point masks. Two fresh pages per frame cost 253.1 MiB. If 60 such frames retained separate buffers simultaneously, visibility alone would occupy about 14.83 GiB. This illustrates the risk. Queue depth was unmeasured.

##### 3D.2 restart checklist

1. [x] **Bound frame submission.** [Plan 36 · Stage 1](plan_00036_gpu_benchmark_harness.md#stage-1-results) covers the complete review schedule, including readiness, resize and calibration. CPU simulations passed. The [Vulkan dense pilot](plan_00036_gpu_benchmark_harness.md#vulkan-dense-pilot) confirmed native completion for all 29 updates. Never rerun the unbounded control.
2. [x] **Reuse visibility scratch.** Allocate once per fixed view for its largest page including masks. Clear the live prefix before each use on the same encoder. Keep independent views and ordinary opaque work isolated. Check growth and device limits. Audit compaction storage separately.
3. [x] **Guard VRAM and stalls.** [Plan 36 · Stage 2](plan_00036_gpu_benchmark_harness.md#stage-2-results) passed simulated failures. Checkpoint A approved one supervised 256 × 256 Vulkan dense pilot.
4. [x] **Use the common harness.** Approved [Plan 36 · Stage 3](plan_00036_gpu_benchmark_harness.md#stage-3--qualify-the-first-workload). [Small cases](plan_00036_gpu_benchmark_harness.md#small-case-image-parity) matched the unfiltered control on both backends after scratch reuse, including two-page overlap and resize. At 512 × 512 the full grid used 17.9% more winner storage with 8 × 8 tiles and 25.2% less with 4 × 4. [1080p qualification](plan_00036_gpu_benchmark_harness.md#1080p-qualification) passed on Vulkan and DX12 with 11.0% and 36.1% savings respectively for 8 × 8 and 4 × 4. The [synchronised 4K Vulkan dense pilot](plan_00036_gpu_benchmark_harness.md#synchronised-4k-pilot) measured +1,510 MiB at both boundaries and +5 MiB after exit. Checkpoint B approved serially paced Vulkan and DX12 comparisons through 1920 × 1080. Keep 4K isolated.
5. [x] After Checkpoint B, rerun dense, 8 × 8 and full-grid 4 × 4 with identical pacing and rotating order. Use 60 warm-up frames and 120 valid samples per case. Separate GPU spans from serial wall latency. Record median, p95, sampled VRAM peak, scratch allocations and completion counts by backend.
6. [x] Agree the [layout to take into 3E](#3d2-layout-review).

**Decision** — Keep clipped rectangles if sparse allocation saves too little after overhead. Proceed to 3E with the best verified layout either way.

**Scratch changes for Checkpoint A · based on `fc4e057`.** The [test-only budget](../../../crates/bevy_animated_pointclouds/src/render/indirect/hybrid.rs) checks every page with the existing visibility planner. The [fixed fixture](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.rs) owns one buffer until it is dropped or rebuilt. Depth and masks are cleared before each page’s compute, raster and gather sequence. Both dense and sparse trials use it. Page jobs, remaps and indirect arguments remain independent and are budgeted per frame. Each construction logs requested visibility and compaction bytes and the page count.

For the interrupted two-page 4K example, the old depth request was 253.1 MiB per frame. The guarded dense pilot logged one reusable 126.63 MiB allocation including the largest mask prefix. Actual peak VRAM is unknown. The CPU test checks reversed page order, unequal mask sizes, invalid membership, growth and exact device limits. The supervised checks through 1080p found no stale-mask differences against the unfiltered controls.

##### 3D.2 paired timings

**Method · `f22d6a0`.** The [Plan 36 release executable](plan_00036_gpu_benchmark_harness.md#synchronised-4k-pilot) ran the frozen mixed-opacity views on an RTX 5070 Ti, driver 617.42. Use the installed vanilla assets, `RWR_CAMERA_HDR=1` and the supervised command below. Set `RWR_SURFACE_GPU=1` for timestamp collection and unset it for serial wall latency. Each process completes before the next begins.

```powershell
python -B tools/gpu-benchmark/supervise.py --case "$scene,1920,1080,$layout,60,120" `
    --backend $backend --peak-mib 3072 --resize-mib 256 --output $out -- `
    $exe 'render::surface::tests::overlap::visible::review::sparse_trial::sparse_surface_cost' `
    --exact --ignored --test-threads=1 --nocapture
```

Each round measures serial latency then GPU spans, Vulkan then DX12 within each mode, and single, partial then full grid within each backend. For single and partial, alternate dense and 8 × 8 in AB, BA, AB order. For full, rotate dense, 8 × 8 and 4 × 4 so each layout runs first once. Sparse calibration and both memory handshakes sit outside the 120 samples. Each variant has 60 warm-up frames.

**Results · 20 December 2026.** Each timing cell shows the median of three run medians followed by the median of their p95s in milliseconds. GPU time sums the recorded spans. Serial time covers an entire update including the GPU wait. Each Δ is the median of the three within-round differences in median time, tiled minus dense. Negative values favour tiles. Peak is the largest sampled whole-board usage across both modes and all rounds, in MiB.

| Backend | View | Storage | GPU median / p95 | GPU Δ | Serial median / p95 | Serial Δ | Peak |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan | Single | Dense | 1.653 / 1.928 | — | 2.617 / 3.101 | — | 2,778 |
| Vulkan | Single | 8 × 8 | 1.603 / 1.806 | −0.050 | 2.558 / 2.924 | −0.089 | 2,800 |
| Vulkan | Partial | Dense | 2.917 / 3.405 | — | 4.226 / 4.707 | — | 2,869 |
| Vulkan | Partial | 8 × 8 | 2.691 / 3.037 | −0.226 | 3.967 / 4.613 | −0.268 | 2,872 |
| Vulkan | Full | Dense | 1.840 / 2.222 | — | 3.254 / 3.858 | — | 2,843 |
| Vulkan | Full | 8 × 8 | 1.841 / 2.248 | +0.001 | 3.257 / 3.829 | +0.003 | 2,828 |
| Vulkan | Full | 4 × 4 | 1.819 / 2.150 | −0.021 | 3.243 / 3.750 | −0.011 | 2,828 |
| DX12 | Single | Dense | 2.076 / 2.449 | — | 3.375 / 4.075 | — | 2,801 |
| DX12 | Single | 8 × 8 | 2.019 / 2.443 | −0.055 | 3.388 / 3.963 | +0.013 | 2,788 |
| DX12 | Partial | Dense | 3.437 / 3.942 | — | 5.162 / 5.767 | — | 2,785 |
| DX12 | Partial | 8 × 8 | 3.324 / 3.864 | −0.115 | 5.076 / 5.647 | −0.132 | 2,785 |
| DX12 | Full | Dense | 2.355 / 2.798 | — | 4.305 / 4.852 | — | 2,760 |
| DX12 | Full | 8 × 8 | 2.297 / 2.754 | −0.057 | 4.211 / 4.843 | −0.093 | 2,705 |
| DX12 | Full | 4 × 4 | 2.247 / 2.706 | −0.108 | 4.228 / 5.050 | −0.115 | 2,705 |

**Completion and memory.** All 84 supervised runs passed on the first recovery poll. Each backend completed 8,418 of 8,418 updates with zero timeouts, including 2,520 timed serial intervals and 2,520 fresh GPU timestamp sets. Each profiled run discarded two stale sets and missed none. No allocator total changed between the two readings within a run. Maximum sampled growth over each run’s idle reading reached 906 MiB on Vulkan and 755 MiB on DX12. The largest positive differences after exit were 174 and 60 MiB respectively. Board usage includes other programs and can miss transient peaks.

The same layouts reproduced the [1080p winner sizes](#3d2-correctness-and-storage) on both backends. Visibility scratch includes the largest page mask. Compaction budgets matched within every paired comparison. The full grid’s per-page remap capacity depends on the highest addressed point range on each page. All variants used a separate 63.28 MiB packed output and the same candidate search within a view.

| View | Characters / pages | Reused visibility | Compaction per frame | Winner storage saved vs dense |
| --- | ---: | ---: | ---: | --- |
| Single | 1 / 1 | 31.64 MiB | 7.55 KiB | 6.62 MiB with 8 × 8 |
| Partial | 78 / 1 | 31.66 MiB | 638.71 KiB | 35.72 MiB with 8 × 8 |
| Full | 266 / 2 | 31.71 MiB | 4.14–4.16 MiB | 3.34 MiB with 8 × 8 or 10.95 MiB with 4 × 4 |

**Evidence.** See `target/gpu-benchmark/paired-1080-f22d6a0/{runs,pairs,summary}.csv` and the individual logs under `r{1,2,3}/{serial,gpu}/{vulkan,dx12}/<scene>-<layout>/`. The three dense repetitions give a measure of run-to-run variation. There was no separate A/A series. These are frozen headless measurements, so viewer FPS and moving-scene memory remain open.

##### 3D.2 layout review

**Approved for trials.** Carry 8 × 8 into single and partial trials and 4 × 4 into full-grid trials. Keep dense rectangles as the reference and fallback. Treat the choice as provisional until motion tests establish how occupancy varies. The 4 × 4 path has only been measured on the full grid.

- **Partial** gave the clearest result. Every 8 × 8 pair improved both median and p95 in both modes on both backends. Median paired GPU reductions were 7.74% on Vulkan and 3.35% on DX12. On Vulkan the gather and rectangle scan each saved about 0.11 ms.
- **Full** favoured 4 × 4 for storage. Its GPU median beat dense in all six pairs, by 1.14% on Vulkan and 4.57% on DX12 across the paired medians. Vulkan 8 × 8 was within 1 µs of dense. Full-grid serial p95 varied, particularly on DX12. Keep the 16 × 16 candidate search independent of storage tile size.
- **Single** saved 43.9% of winner storage with 8 × 8. GPU medians improved in all six pairs. DX12 serial latency went both ways. No reliable single-view wall-time benefit is established.

Before 3E, agree how to handle a changing pool requirement. The frozen calibration adds 10% spare capacity and cannot guarantee coverage in motion. Verify the remaining bin, sort and allocation limits before expanding scene size. Keep the [Plan 36 limits](plan_00036_gpu_benchmark_harness.md#synchronised-4k-pilot) until separately reviewed.

##### Tile demand before 3E

- [x] Check candidate lists, pool size and sort addresses on the CPU. The [candidate directory](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/tiles.rs) keeps 266 overlapping draws in order or rejects the entire list when one byte short. The [pool budget](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/sparse.rs) checks both bindings, workgroup dimensions and 32-bit sample indices. These checks do not qualify larger workloads.
- [x] Measure demand across the run cycle and two camera cuts. Compare with the opening pose plus 10% and check the return to that pose.
- [x] Agree the capacity and overflow policy before using a moving pool. Never present the rejected overlay as a valid frame.

**Sizing probe · based on `e38402a`.** The [untimed test](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial.rs) freezes 12 evenly spaced phases of vanilla `running`, excluding the duplicate loop endpoint. At phase zero it also changes camera distance to 75%, then 125%, then restores the initial view. Each sample rebuilds the layout and reads only the four-byte reservation count from an intentionally undersized pool. The shader discards the overlay. This measures demand independently of a growth policy. Pixel parity and continuous playback still need 3E.

| Starting view | Opening slots | Capacity with 10% spare | Cycle min–max | Closer | Further | Return |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Single · 8 × 8 | 1,965 | 2,162 | 1,881–2,024 | **3,569** | 1,260 | 1,965 |
| Partial · 8 × 8 | 9,576 | 10,534 | 9,040–9,576 | 10,001 | **10,785** | 9,576 |
| Full · 4 × 4 | 17,913 | 19,705 | 17,315–18,358 | **25,621** | 12,301 | 17,913 |

Both backends agreed on all 45 counts and visible draw totals. Every sampled pose at the original distance fit. **One camera cut exceeded each view's opening budget.** Moving closer increased single-view demand by 81.6% and full-grid demand by 43.0% even as visible draws fell from 266 to 233. Moving further back in the partial grid admitted 136 draws instead of 78 and raised demand by 12.6%. Neither camera distance nor character count alone predicts the peak.

**Reproduction.** Use the [paired timing command](#3d2-paired-timings) with the test suffix `sparse_trial::surface_tile_demand`, `RWR_SURFACE_GPU` unset and no warm-up or sample fields. Run `single,1920,1080,8`, `partial,1920,1080,8` and `full,1920,1080,4` separately on Vulkan and DX12. Logs are under `target/gpu-benchmark/demand-e38402a/<backend>/<case>/`. Release executable SHA-256 `38943B8FB1950B47C0F0CE9AEF37EEECAE1EB2461F2FC55E73E059BF035C8D1F`. All six runs passed recovery, with 147 updates per backend. Workspace formatting, strict plugin Clippy and 94 CPU tests passed.

**Approved for 3E.** Keep a per-view capacity across frames. On overflow, hold the same pose and camera, discard the incomplete pass and retry with dense storage if it fits the approved budget. Use the observed demand to grow the next sparse allocation within checked device and memory limits. Report an unsupported frame if no complete path fits. Measure retries and resize peaks separately. Avoid a blocking counter readback in the normal live path.

### 3E — Verify moving scenes

#### 3E.1 — Capacity and recovery

- [x] Retain the winner buffer per view. Bound growth by the device and trial budgets, including directory bytes. Test sparse, dense and unsupported outcomes.
- [x] Collect tile demand on the existing submission. On overflow, discard the failed output, hold the inputs and retry dense before accepting any image. Revisit the same demand and confirm reuse.
- [x] Compare with dense reference frames for both approved tile sizes under [Plan 36 supervision](plan_00036_gpu_benchmark_harness.md#synchronised-4k-pilot). Report retry counts, growth, peak memory and limitations.

**Trial policy.** The [capacity test](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion.rs) starts deliberately undersized at one tile. On overflow, request the observed count plus 10%, rounded up. Keep the higher request through zoom-outs. Reuse the winner buffer while it fits and rebuild the directory for each pose. Cap winners plus directory at 128 MiB for this experiment, also respecting each device binding limit. This cap is separate from the Plan 36 whole-board safeguards. If a dense retry cannot fit, reject that frame. CPU tests cover exact fit, a one-byte shortfall, keeping spare slots across smaller directories, device limits and saturated arithmetic.

**Results · based on `e38402a`.** All 12 supervised runs on the RTX 5070 Ti, driver 617.42, recovered successfully. Each used the [15 demand samples](#tile-demand-before-3e). In every run the one-tile start and one camera cut required dense recovery. The test dropped the rejected frame and retried once with the camera and animation held. The next sparse attempt at each of those same poses succeeded. All 180 accepted images and 24 additional sparse repeats matched the unfiltered dense render byte for byte within their respective backend. Every run used three sparse winner allocations, including the one-tile start.

| View | Tile | 1080p slots after startup → after cut | 513 × 387 slots after startup → after cut |
| --- | --- | ---: | ---: |
| Single | 8 × 8 | 2,162 → 3,926 | 319 → 560 |
| Partial | 8 × 8 | 10,534 → 11,864 | 1,490 → 1,671 |
| Full | 4 × 4 | 19,705 → 28,184 | 4,085 → 5,356 |

All 1,632 render updates completed without timeouts. At 1080p the highest sampled whole-board usage was 3,092 MiB on Vulkan and 2,973 MiB on DX12. Maximum increases over idle were 929 MiB and 799 MiB respectively. At 513 × 387 the sampled peaks were 2,500 and 2,445 MiB. These include reference rendering and screenshots. Periodic polling cannot isolate short retry or resize peaks.

**Reproduction.** Use the sizing probe command with the test suffix `sparse_trial::motion::recover_moving_tiles` and both resolutions. See `target/gpu-benchmark/recovery-e38402a/` and `target/gpu-benchmark/recovery-odd-e38402a/` for 1080p and odd-size logs respectively. Release executable SHA-256 `A355CFEECCABFF41827AFE3AD4526AC46CC3C476BE0AD3E45FA7FC3076A03FA4`. Workspace formatting, strict plugin Clippy and 95 CPU tests passed.

**Scope.** The counter copy shares the render encoder and maps on submission. The offscreen harness already waits for GPU completion and screenshot delivery. A retry preserves the same logical image across additional render updates. The trial verifies resolved pixels. Per-sample identity and recovery inside a single live presentation interval remain unverified. The viewer is unchanged. Measure continuous playback, retry latency and resize peaks separately before integration.

#### 3E.2 — Continuous motion and invalidation

- [x] Rebuild the layout on every animation update. Complete any dense retry against that same extracted frame.
- [x] Exercise repeated models, moving overlaps, changing opacity, animated outline widths, camera cuts and a near-plane crossing. Check draw removal and slot reuse.
- [x] Compare individual sample winners and packed output against dense hardware results on Vulkan and DX12. Record recovery latency separately from verification readback.

The [motion test](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous.rs) runs two pink cowboys with shared geometry and animation assets at a fixed 30 Hz simulation step. One Bevy update produces each pose. Both the compacted trial and unfiltered dense reference use that extraction. The test rebuilds the visible rectangles and tile directory and keeps the winner buffer across frames when capacity permits. A failed reservation discards the attempt before composition. The retry uses the same pose, camera and draw identities.

The initial odd-size Vulkan run stopped on step 10 because the test assumed every intersecting bounding box produced samples. The camera had passed the moving torso. The revised path deliberately frames the torso up close, then checks for an empty result inside a conservative full-viewport rectangle. The failed pilot recovered under supervision and is excluded from the results.

**Results · based on `6afb9d1`.** All 80 accepted frames matched their own backend's dense reference for occupancy, depth bits, winning point and layer, colour, alpha and the packed overlay at 4× MSAA. This includes 22 dense retries. The two actors coincided at step 4, one despawned at step 8 and a new draw reused its slot at step 12. Opacity ran from zero to one and outline offsets varied from 0.1 to 0.5. At 1080p the close-up, empty view and replacement occupied 28,224 → 0 → 3,647 tiles. At 513 × 387 they occupied 3,050 → 0 → 537. The survivor kept its slot throughout.

| View | Backend | Retries / 20 | First retry | Subsequent retry range | Peak board usage (above idle) |
| --- | --- | ---: | ---: | ---: | ---: |
| 513 × 387 | Vulkan | 5 | 0.86 ms | 0.46–1.38 ms | 2,068 MiB (+221) |
| 513 × 387 | DX12 | 5 | 1.00 ms | 0.48–1.60 ms | 2,030 MiB (+183) |
| 1920 × 1080 | Vulkan | 6 | 5.09 ms | 0.88–1.79 ms | 2,580 MiB (+743) |
| 1920 × 1080 | DX12 | 6 | 6.62 ms | 1.04–3.07 ms | 2,788 MiB (+941) |

Retry times measure the extra dense allocation, layout, compacted gather, submission and completion wait. They exclude the failed attempt, composition and verification readbacks. Each case ran once. The first retry always follows the deliberately undersized start. All four supervised processes completed 38 updates each including setup, with zero timeouts and successful memory recovery. The 1080p close-up grew the retained pool to 31,047 tiles (121.3 MiB of winners), even after returning to about 4,000 tiles. Track retained capacity after camera cuts alongside peak allocation in the next comparison.

**Reproduction.** Build with `cargo test --locked --release -p bevy_voxel_anim --lib --no-run`. Use the 3E.1 supervision settings with test suffix `sparse_trial::motion::continuous::moving_overlap`, cases `overlap,513,387,8` and `overlap,1920,1080,8`, one process per case and backend. Logs under `target/gpu-benchmark/motion-6afb9d1-b/`. Release executable SHA-256 `7782BF2B9E6ADCF540D273D12D5AE6E9E0641D435AD32D32CB53BE201279BD1F`. Workspace formatting, strict plugin Clippy and 95 CPU tests passed.

**Scope.** This checks consecutive extracted poses before final scene blending. The serial verification waits preclude claims about live presentation, cross-backend pixel equality or playback throughput. The production renderer is unchanged.

#### 3E.3 — Retained memory after a close-up

- [x] Implement the test-only alternative to the approved high-water allocation. After 60 consecutive frames below a quarter of capacity, request the highest observed demand in that window plus 10%. Restart the window on growth or renewed pressure.
- [x] Replay the same close-up and withdrawal. Measure 120 further moving frames per case at 1080p with the supervisor's synchronised memory readings. Include reallocation and any retries. Check packed output outside timing.
- [x] Record the savings, serial intervals and trade-off on a return to the close-up. Review before changing the default policy.

The [retention comparison](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous/retention.rs) begins with the 20 verified 3E.2 frames. Both variants then run 40 more warm-ups and 120 measured moving frames at the same camera distance. Start tracking demand after the verified opening. A full qualifying window therefore changes the buffer on timed sample 21. An empty-only window leaves the buffer alone. The CPU test checks the exact quarter boundary, pressure, interrupted windows, spare capacity and empty frames.

**Results · based on `6afb9d1`.** The 513 × 387 Vulkan pilot passed. All 12 supervised 1080p runs recovered with 198 updates each and zero timeouts. Demand matched frame by frame across the 1,440 timed samples, ranging from 3,718 to 4,461 tiles. Neither policy needed a timed retry. Every run's last packed overlay matched the dense reference on that backend. The 20 opening poses and last pose also passed the per-sample checks.

Each trim run replaced the buffer once, from 31,047 to 4,910 tiles. **Live winner storage fell from 121.3 to 19.2 MiB per view**, saving 102.1 MiB (84%). The wgpu allocator reported a 102.1 MiB drop on both backends. The retained controls held steady. Synchronised whole-board readings stayed flat in five of the six trim runs and fell by 17 MiB in one. The experiment establishes a reduction in allocated bytes. It cannot establish how much memory the driver returned to the OS.

| Backend | Retain median / p95 | Trim median / p95 | Paired median Δ | Trim faster |
| --- | ---: | ---: | ---: | ---: |
| Vulkan | 2.560 / 3.373 ms | 2.507 / 3.172 ms | +0.016 ms | 1 of 3 |
| DX12 | 3.508 / 4.407 ms | 3.506 / 4.156 ms | −0.047 ms | 2 of 3 |

The columns summarise three rounds in AB, BA, AB order, with A retaining capacity. Each timing is the median of the corresponding run statistics. The paired Δ uses each round's trim minus retain median. The direction varied. Serial intervals cover the animation update, layout, allocation, gather, reservation check, packed composition and GPU waits. They exclude final scene blending, validation readbacks and supervisor handshakes. Preparation alone took 0.21–0.22 ms on Vulkan and 0.10–0.13 ms on DX12 across run medians. These numbers describe the diagnostic path and cannot predict viewer FPS.

**Return to close-up.** Replaying each log's first 20 demand counts against its final capacity predicts three retries for trim at steps 8, 9 and 10 (5,476 → 13,362 → 28,224 tiles). Retain predicts none. This was an arithmetic replay. [3E.4](#3e4-results) subsequently tested repeated close-ups on the GPU.

**Reproduction.** Use the [paired timing command](#3d2-paired-timings) with `RWR_SURFACE_GPU` unset, test suffix `sparse_trial::motion::continuous::retention::moving_retention` and cases `overlap,1920,1080,8,retain` and `overlap,1920,1080,8,trim`. Logs under `target/gpu-benchmark/retention-6afb9d1/`. RTX 5070 Ti, driver 617.42. Release executable SHA-256 `783209AE8FC16FF438692C7D591E21248AF27BAC830D74C4F89FF873599B2D8E`. Workspace formatting, strict all-target plugin Clippy and 96 CPU tests passed.

#### 3E.4 — Returning to close-up

Can we reclaim the 102.1 MiB saved in [3E.3](#3e3--retained-memory-after-a-close-up) and avoid repeated retries when the camera moves back in? Keep **retain** and **trim** as controls. Run the following experiments in order, changing one decision at a time.

| Step | Policy | What to test |
| --- | --- | --- |
| 3E.4A | Hybrid | Remember the largest successful sparse capacity per view as a tile count. Shrink using the 3E.3 rule. On overflow, request `max(grow(used), remembered_peak)` for the next sparse allocation. |
| 3E.4B | Hybrid with cooldown | After regrowth, wait before starting another 60-frame low-demand window. Compare short and sustained zoom-outs. Record how long the larger allocation stays resident and how many reallocations the delay avoids. |
| 3E.4C | Predictive hybrid | Use growth in projected character bounds to restore capacity before submitting the visibility pass. Compare against the same policy with prediction disabled. Count avoided retries, missed overflows and unnecessary allocations when bounds expand but occupied tiles do not. |

**Prediction from the recorded trace.** Replaying the six trimmed 1080p logs from 3E.3 predicts one hybrid retry at step 8. Demand reaches 5,476 tiles against 4,910 allocated. Restoring 31,047 slots covers the next two demands of 13,362 and 28,224. Trim alone predicts three retries and retain predicts zero. Verify these predictions on the GPU.

- [x] **3E.4A** — Extend the [retention fixture](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous/retention.rs) with a second zoom and repeated cycles. Test growth beyond the remembered peak, independent views and resetting history when a view is destroyed or its tile layout becomes incompatible.
- [x] **3E.4B** — Alternate rapid cuts with long holds. Compare cooldown against immediate eligibility for shrinking. Record the cooldown duration in frames and elapsed time.
- [x] **3E.4C** — Include near-plane crossings and empty coverage inside full-screen bounds. Charge prediction work to the measured frame and record how much extra memory false predictions retain.
- [x] Run paired, order-balanced Vulkan and DX12 comparisons under [Plan 36 supervision](plan_00036_gpu_benchmark_harness.md#synchronised-4k-pilot) through 1080p. Separate return-to-close-up latency from steady playback. Report median, p95 and worst frame, retries, allocations, peak and retained winner bytes, allocator totals and synchronised board readings.
- [x] Verify per-sample winners and packed output against the dense reference outside timing. Enforce the current device and 128 MiB trial limits on every request. Discard incomplete output and preserve the same-frame dense retry where it fits. Report unsupported frames explicitly.

**Review** — [Basic hybrid accepted](#3e4-decision). Defer peak decay and memory-pressure-aware shrinking.

##### 3E.4 method

The [repeated zoom fixture](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous/returns.rs) uses the [per-view policies](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/policy.rs) only in the supervised tests. The pool owns its history for the lifetime of one view and tile layout. The CPU checks cover independent pools, recreation, growth beyond a remembered peak, cooldown and the prediction threshold.

After the verified 20-frame opening and 40 more warm-ups, repeat the exact poses from steps 8–11 four times. The first zoom follows 120 distant frames including warm-up. Subsequent holds last 12, 72, 132, 128 and 130 frames, with a direct cut to the empty step 11 after the 132-frame hold. At 30 Hz these holds span 0.4 to 4.4 seconds of simulated time. Each run covers 571 measured or verification updates. Diagnostic wall time differs from simulation time.

Cooldown waits 60 frames (2 s of simulation) from the first successful regrown allocation before starting the 60-frame low-demand window. Prediction uses this same cooldown. Before allocation it scales the previous occupied count by the ratio of current to previous candidate tiles across projected rectangles. If coverage grows and the estimate exceeds the requested capacity, restore the remembered peak subject to the usual limits. A prediction counts as unnecessary when observed demand fits the smaller request.

##### 3E.4 results

All ten 1080p verification runs passed on the RTX 5070 Ti, driver 617.42. Across Vulkan and DX12, 470 selected poses including the opening, allocation changes, returns, near-plane crossings and empty cuts matched the dense reference for sample winners and packed overlays. Both backends reproduced the same demand. The first return confirmed the predicted **0 / 3 / 1** retries for retain, trim and hybrid. No frame required storage beyond the trial limits.

| Policy | Dense retries over four returns | Sparse allocations | Mean retained MiB | Final retained MiB |
| --- | ---: | ---: | ---: | ---: |
| Retain | 0 | 0 | 121.3 | 121.3 |
| Trim | 9 | 13 | 57.5 | 19.1 |
| Hybrid | 3 | 7 | 58.8 | 19.1 |
| Cooldown | 2 | 5 | 71.7 | 19.3 |
| Predictive | 0 | 7 | 93.4 | 19.3 |

These are per-run figures from the 571 updates after warm-up. Mean retained bytes count the sparse buffer held **between** frames. A discarded pool counts as zero on a dense retry. Peak sparse storage reached 121.3 MiB for every policy. The largest dense retry used 126.6 MiB. Preparation, prediction, reallocation, submission and GPU waits all contribute to serial time.

The 12-frame hold kept the large buffer under every policy. The 72-frame hold triggered shrinking under hybrid. Cooldown avoided that shrink and regrowth. Prediction avoided both remaining cooldown retries with no missed overflow. Its third prediction was unnecessary. At sample 308 (zero-based), an empty full-screen bound expanded 4,901 slots to 31,047, holding an extra 102.1 MiB for 120 updates (4 simulated seconds). The next real zoom followed just nine frames after shrinking again.

**Forward round only · based on `73cc992`.** Times are median / nearest-rank p95 / worst in ms over 554 distant frames and 12 occupied return frames per run. With only 12 returns, p95 equals the maximum. The five empty frames are excluded from both timing columns. Allocator and whole-board readings bracket the run. Peak is sampled whole-board usage. The serial test measures through packed composition, excluding scene blending and display.

| Backend | Policy | Distant ms | Return ms | Allocator MiB | Board MiB (forward) | Peak MiB |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan | retain | 2.69/3.60/5.28 | 2.73/3.66/3.66 | 434.0→434.0 | 2718→2733 | 2733 |
| Vulkan | trim | 2.66/3.40/4.54 | 4.18/5.64/5.64 | 434.0→331.9 | 2689→2683 | 2705 |
| Vulkan | hybrid | 2.73/3.53/5.19 | 3.16/3.77/3.77 | 434.0→331.9 | 2689→2681 | 2690 |
| Vulkan | cooldown | 2.73/3.50/30.20 | 3.02/4.01/4.01 | 434.0→332.0 | 2695→2685 | 2717 |
| Vulkan | predict | 2.83/3.87/5.78 | 3.13/3.45/3.45 | 434.0→332.0 | 2821→2936 | 2938 |
| DX12 | retain | 3.70/4.71/5.40 | 3.38/4.35/4.35 | 441.9→441.9 | 2772→2857 | 2857 |
| DX12 | trim | 3.52/4.42/4.99 | 4.58/6.85/6.85 | 441.9→339.8 | 2738→2718 | 2781 |
| DX12 | hybrid | 3.59/4.43/5.01 | 3.77/4.79/4.79 | 441.9→339.8 | 2739→2723 | 2739 |
| DX12 | cooldown | 3.50/4.37/5.15 | 3.54/4.25/4.25 | 441.9→339.9 | 2745→2731 | 2751 |
| DX12 | predict | 3.69/4.57/5.21 | 3.50/3.88/3.88 | 441.9→339.9 | 2718→2774 | 2955 |

Across cooldown and predict, each 60-frame delay accounted for 156–183 ms of measured serial time on Vulkan and 216–230 ms on DX12. The 30.20 ms Vulkan cooldown outlier occurred on distant sample 432. Preparation took 26.84 ms without a retry or winner reallocation. Its cause is unresolved. The drop in live allocator bytes did not consistently translate to lower whole-board usage.

**Partial reverse round.** DX12 predict, cooldown and hybrid passed in that order. The return medians were 3.41, 3.52 and 3.85 ms respectively. All three reproduced the forward allocation and retry counts. Keep these separate from the complete forward round. The order-balanced comparison remains incomplete.

**Guard stop.** The reverse-order DX12 trim workload completed 649 updates and exited with code zero. The supervisor excluded it because board usage remained 286–383 MiB above its 1,896 MiB starting point during the recovery window, exceeding the 256 MiB allowance. The game process started at 00:58:47 UTC during the case (00:58:43–00:59:02 UTC). Its contribution cannot be isolated from board readings. The test's allocator dropped from 441.9 to 339.8 MiB. Both wrapper and child exited. Board usage later returned within the recovery allowance. At the user's request GPU testing stopped here. The [resumed round](#3e4-reverse-round) covers DX12 trim and retain, then all five Vulkan policies.

**Trade-off.** Hybrid needed three retries instead of nine with trim, averaging only 1.3 MiB more retained storage. Cooldown saved one additional retry at a cost of 12.9 MiB more on average. Prediction avoided all retries in this trace but held 34.6 MiB more on average than hybrid. The incomplete timing series cannot establish a throughput winner.

**Reproduction.** Use the [paired timing command](#3d2-paired-timings) with `RWR_SURFACE_GPU` unset, test suffix `sparse_trial::motion::continuous::returns::repeated_zoom` and case `overlap,1920,1080,8,<policy>,<mode>`. Run `verify` separately from `time`. Use retain, trim, hybrid, cooldown and predict in that order on Vulkan then DX12, reversing both orders for the second timing round. Logs under `target/gpu-benchmark/zoom-73cc992/`. Executable SHA-256 `A668A9B3C35A0267CE9BBFED5F5A8FAA1E5E4B0E4BD4583AA73C78E7436D4A30`. Formatting, strict plugin Clippy and all 100 CPU tests passed.

##### 3E.4 decision

**21 December 2026 · Approved after `6060374`.** Use [basic hybrid](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/policy.rs) by default for per-view sparse winner storage in moving surface trials. After 60 consecutive frames below 25% utilisation, shrink to the busiest frame in that window plus 10%. Keep the allocation for an entirely empty window. Remember the largest successful sparse capacity for this view and tile layout. On overflow, retry the same frame densely if supported, then request the greater of that peak or current demand plus 10%, subject to the existing limits.

Retain, trim, cooldown and prediction were explicit comparison options at this revision. Named comparisons start a fresh observation window after the 20 opening poses while keeping the measured peak. The production viewer is unchanged. Carry this policy into subsequent surface trials. The remaining reverse timings were paused at this decision.

**Verification.** `cargo fmt --all --check`, `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings` and `cargo test --locked -p bevy_voxel_anim --lib --quiet` passed (101 passed, 66 ignored). The new CPU test checks window reset, one recovery from 4,910 to 31,047 slots and immediate eligibility for the next shrink window. No further GPU runs.

##### 3E.4 reverse round

**21 December 2026 · 20 of 20 timings accepted.** At `8318a3a` the original release test executable still matched the [recorded SHA-256](#3e4-results). Kept the 10 forward and three accepted reverse runs. Resumed DX12 trim and retain, then Vulkan predict, cooldown, hybrid, trim and retain. Used the same RTX 5070 Ti, driver 617.42 and [serial command](#3d2-paired-timings) with the [repeated zoom case](#3e4-results), `RWR_DIR` set to the installation and `RWR_CAMERA_HDR=1`. Leave `RWR_SURFACE_GPU` unset. The current supervisor ran the original binary, so its recorded checkout revision differs from the build.

| Reverse order | Policy | Distant ms | Return ms | Allocator MiB | Board MiB | Peak MiB |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| DX12 | predict | 3.54/4.30/4.85 | 3.41/3.73/3.73 | 441.9→339.9 | 2690→2691 | 2954 |
| DX12 | cooldown | 3.53/4.39/5.42 | 3.52/4.59/4.59 | 441.9→339.9 | 2717→2711 | 2717 |
| DX12 | hybrid | 3.65/4.59/5.29 | 3.85/4.63/4.63 | 441.9→339.8 | 2587→2592 | 2726 |
| DX12 | trim | 3.28/4.13/4.75 | 4.04/6.20/6.20 | 441.9→339.8 | 2366→2367 | 2367 |
| DX12 | retain | 3.34/4.15/5.50 | 2.94/3.84/3.84 | 441.9→441.9 | 2366→2357 | 2622 |
| Vulkan | predict | 2.54/3.32/4.51 | 2.72/3.61/3.61 | 434.0→332.0 | 2394→2404 | 2404 |
| Vulkan | cooldown | 2.55/3.25/5.30 | 2.93/3.73/3.73 | 434.0→332.0 | 2394→2394 | 2403 |
| Vulkan | hybrid | 2.50/3.31/4.96 | 2.98/4.02/4.02 | 434.0→331.9 | 2398→2398 | 2398 |
| Vulkan | trim | 2.59/3.33/4.32 | 4.36/5.60/5.60 | 434.0→331.9 | 2394→2398 | 2404 |
| Vulkan | retain | 2.59/3.33/5.45 | 2.59/3.51/3.51 | 434.0→434.0 | 2403→2398 | 2404 |

**Checks.** Recomputed median / nearest-rank p95 / worst from each log. All 20 processes completed 649 updates without timeouts, with synchronised readings at 78 and 649. Each had 554 distant, 12 occupied return and five excluded empty frames. Return p95 equals worst. For every backend and policy, forward and reverse matched on all 571 rows for demand, capacity, allocations, retries, prediction and winner bytes. Allocator totals matched too. The seven resumed runs peaked at 2,622 MiB whole-board usage, at most 951 MiB above idle, and recovered to within 10 MiB of idle.

**Interpretation.** Keep basic hybrid. Against trim it cut retries from nine to three for 1.3 MiB more mean retained storage. Median return latency fell by 1.02 and 1.38 ms on Vulkan and 0.81 and 0.19 ms on DX12 in forward and reverse order respectively. Retain was faster on returns but kept 121.3 MiB even at distance. The DX12 reverse round spans two sessions with different idle loads. Treat small timing differences as directional. This measures serial latency through composition, with no claim about viewer FPS.

**Evidence.** Under `target/gpu-benchmark/zoom-73cc992/`, use `forward/`, the three accepted DX12 cases in `reverse/` and the seven cases in `reverse-resume-8318a3a-02/`. Exclude the original failed recovery and the first resumed launch in `reverse-resume-8318a3a/`, which lacked `RWR_DIR` and exited before sampling.

#### 3E.5 — Remaining motion checks

Keep [basic hybrid](#3e4-decision) and the [3D.2 layouts](#3d2-layout-review) fixed. Use a current release test build for new work. Keep the hardware reference and comparisons on the same backend.

- [x] **A · Limits and resize.** Start with CPU checks for bin, sort, directory, allocation and binding limits. Include exact fits and overflows. Account for old and new allocations during resize. Hold the pose for a dense retry or report unsupported when neither layout fits. Never silently drop a rear cloud. Set a peak and resize budget before GPU work.
- [x] **B · Motion parity.** Repeat fixed single, partial and full views, then resize between 513 × 387 and 1920 × 1080 under [serial supervision](plan_00036_gpu_benchmark_harness.md#review-log). Compare sample ownership, depth and packed colour with the dense reference on Vulkan and DX12. Include zero-alpha winners, moving outlines, equal-depth crossings, empty cuts and repeated close-ups. Verify supported frames after a fallback.
- [x] **C · Cost and coverage.** Complete the [Stage 1 controls](#stage-1--measure-the-shared-surface) through 1080p. Reserve 4K for D. Separate verification, GPU timestamps and serial timings. Record CPU layout and uploads, clears, shading, resolve, median and p95, peak and retained allocations, and synchronised board readings. Compare matched cases against [D.6](plan_00018_voxel_rendering.md#7c7d6-results), with High and Medium indirect as opaque controls. Record crowded tile frequency and potential storage savings.
- [x] **D · [Isolated 4K qualification](#3e5d-results).** Review device limits and memory budgets for A on single characters and B2 on grids before any 4K pilot. Include resize overlap and the full-size packed output in both budgets. The earlier dense pilot only qualified that workload. Check limits first, run a supervised pilot where supported and review recovery before extending the series. Document unsupported cases and any remaining [Stage 1 work](#stage-1--measure-the-shared-surface).

**Review** — Agree which changes to retain. Pursue Stage 4 only if crowded tiles account for enough remaining cost to justify grouping. Carry accepted variants into Stage 5 for the final comparison.

##### 3E.5A results

**CPU checks · based on `b72433c`.** The [six new tests](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/limits.rs) exercise the same storage decision as the moving trial. Changes are confined to test fixtures. The [layout](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.rs) checks the texture dimension, compositor dispatch, full rectangle binding and room for one gather job. The [output check](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/compute.rs) also bounds shader vector indices to 32 bits. These checks assume the existing High device requirements and prepared point and pose bindings.

| Limit | Complete result or fallback |
| --- | --- |
| Candidate bins | The existing 266-draw test fits exactly in 1,072 bytes. One byte less rejects the entire directory. The compositor can scan all rectangles when bins are unavailable. A short rectangle binding is unsupported even for a full scan. |
| Sorting and dispatch | Dense links stop at the last whole pixel before the 32-bit sentinel. Existing sparse tests cover both tile sizes and directory limits. Batched jobs split at binding and dispatch limits. A failed tile dispatch plan can still use dense storage. |
| Moving pool | Keep the 128 MiB winner and directory cap. A sparse overflow allows one dense retry of the same pose. A full-screen 1080p layer takes 126.6 MiB. Two need 253.1 MiB, so a dense retry is unsupported even with a large enough device binding. No partial frame is accepted. A subsequent smaller view still fits. |

**Budget for 3E.5B.** The vanilla estimate allows all 266 draws to require separate pages addressing the last of 562,442 posed points. It includes compaction remaps, 16 × 16 candidate bins, camera and atlas attachments, visibility depth, two packed outputs and staging, four winner-sized allocations for retention, retry and verification, plus 16 MiB for small tables, masks and padding. It assumes serial processing and one replacement at a time. Rounded up separately, 513 × 387 costs 1,141 MiB and 1920 × 1080 costs 1,535 MiB. The unrounded sum rounds up to **2,675 MiB**. These are conservative estimates of trial resources. Measure actual peaks during 3E.5B.

Use `--peak-mib 3072 --resize-mib 2048 --reserve-mib 2048` in both directions, allowing headroom for Bevy and driver allocations. The overlap allowance covers the larger old view. The free reserve is separate. Keep [Plan 36 supervision](plan_00036_gpu_benchmark_harness.md#review-log) and stop on any failure. Start with a small Vulkan case on a freshly built release test executable. Recheck the budget for changed fixtures or 4K.

**Verification.** Passed `cargo fmt --all --check`, `cargo test --locked -p bevy_voxel_anim --lib -- motion::limits --nocapture` (six), `cargo test --locked -p bevy_voxel_anim --lib --quiet` (100 passed, 66 ignored) and `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings`. No GPU runs in 3E.5A.

##### 3E.5B results

**Passed · 21 December 2026 · based on `b72433c` with 3E.5A and B edits.** The RTX 5070 Ti (617.42) completed 678/678 updates across 15 supervised serial processes with no timeouts. Every recovery reading was within 20 MiB of the initial board usage. Keep basic hybrid and the existing 8 × 8 single, partial and overlap layouts and 4 × 4 full grid for the cost comparison.

**Fixed controls.** Started with a 256 × 256 Vulkan single-character pilot, then repeated single, partial and full views at 1920 × 1080 on Vulkan and DX12. For each case the unfiltered dense reference, compacted dense and compacted sparse paths matched on ownership, depth and colour. All 42 packed overlay and resolved RGBA files matched the seven corresponding [Plan 36](plan_00036_gpu_benchmark_harness.md#1080p-qualification) per-backend controls by SHA-256. The historical references cover declared settings and bytes. They do not establish cross-backend equality or independently identify the installed XML.

**Motion.** The [resize fixture](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous/resize.rs) kept one camera, pool and hybrid history through 513 × 387 → 1920 × 1080 → 513 × 387. It rebuilt size-specific packed outputs. The three standard views sampled the running clip at 0, 0.1 and 0.2 seconds at each size. Full-grid candidate bins were compared against the dense full scan. The two cowboys exercised zero-alpha front winners, occupied depth ties, changing outlines, slot reuse, repeated close-ups and five empty cuts per backend. All 166 poses passed within their own backend at 4× MSAA, including point and layer IDs, depth bits, colour, alpha and packed output. Moving checks end before scene blending and display.

| Resize case | Poses per backend | Dense retries / sparse allocations | Vulkan peak (rise) MiB | DX12 peak (rise) MiB |
| --- | ---: | ---: | ---: | ---: |
| Single | 9 | 2 / 3 | 2,564 (+741) | 2,514 (+701) |
| Partial | 9 | 2 / 3 | 2,553 (+734) | 2,769 (+960) |
| Full | 9 | 2 / 3 | 2,551 (+733) | 2,513 (+704) |
| Overlap | 56 | 10 / 11 | 2,807 (+989) | 2,779 (+952) |

Both backends agreed on every logged overlap demand and retry. The existing 20-pose opening needed five retries, followed by five during the first 1080p crossing and approach. The second 1080p approach and return to the smaller target needed none. Each standard view needed one retry at startup and one after growing. Outside the opening, all 11 retries per backend were followed by successful sparse replays of the same extraction with identical packed bytes.

**Memory.** At the end of the three overlap legs the allocator reported 77.2 → 434.0 → 197.5 MiB on Vulkan and 89.4 → 444.2 → 206.6 MiB on DX12. The pool still held its 31,047 slots (121.3 MiB) after shrinking the viewport. The last 18 poses did not reach the 60-frame shrink threshold. The table reports sampled whole-board peaks, which can miss brief resize allocations. These verification runs include readbacks and establish no timing or throughput result.

**Reproduction.** Build with `cargo test --locked --release -p bevy_voxel_anim --lib --no-run`. Release executable SHA-256 `4593323CD0B0495CF3649C9C4270F5A045EAF1A9E092430CA7202DAE9F49C391`. Use the [serial command](#3d2-paired-timings) with the [3E.5A budget](#3e5a-results), `RWR_DIR` set to the installation, `RWR_CAMERA_HDR=1` and `RWR_SURFACE_GPU` unset. Use one process per case and backend with test prefix `render::surface::tests::overlap::visible::review::sparse_trial::`.

- `sparse_surfaces_match_hardware` — `single,256,256,8` (Vulkan pilot), then `single,1920,1080,8`, `partial,1920,1080,8`, `full,1920,1080,4`.
- `motion::continuous::resize::resize_parity` — `resize,single,8`, `resize,partial,8`, `resize,full,4`, `resize,overlap,8`.
- See `target/gpu-benchmark/resize-b72433c/` for logs and fixed captures. The [hash comparison](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) saved reports under `experiments/gpu-benchmark/resize-b72433c/` against `parity-small-b197176` and `parity-1080-89aa7fa`. No historical rebuild was needed.
- Passed `cargo fmt --all --check`, `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings` and `cargo test --locked --release -p bevy_voxel_anim --lib --quiet` (100 passed, 67 ignored).

##### 3E.5C results

- [x] Verify full and scissored blends against hardware and compare saved hashes. Count occupied and crowded tiles separately from samples shared by several characters.
- [x] Measure opaque controls and surface paths in separate serial and timestamp processes. Isolate attachment operations in diagnostic runs.
- [x] Compare D.6 with the selected layouts, record allocation and recovery evidence, and decide whether grouping merits a trial.

**Recommendation for review.** Carry the conservative blend scissor into the next comparison. Keep the packed output, basic hybrid and existing tile sizes. Defer Stage 4 grouping. The best moving frame could save only 48 KiB before bookkeeping. Investigate [restricting compositor dispatch](#experiment--restrict-compositor-dispatch) to skip empty regions.

The full-grid 512² GPU median fell about 70% from the matched D.6 algorithm. At 1080p the scissor alone saved 0.085 ms on Vulkan and 0.303 ms on DX12 for the full grid. Both paths still cost more than opaque High. The full-screen scan took 0.736–1.167 ms across the tested views. On the partial grid, visibility and remapping alone took 1.383–1.473 ms. On the full grid CPU layout reconstruction also merits attention when the pose changes. Leave graphics defaults unchanged.

**Coverage · based on `cc80e4a`.** In [the guarded controls](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/controls.rs), the scissor covers the union of the conservative projected rectangles. Only the last sample-masked blend changes. The winner pass, compute scan, full allocation and 4× resolve stay in place. All five 1920 × 1080 views on Vulkan and DX12 matched their own unfiltered hardware reference for depth, ownership, colour, packed output and final image, with and without the scissor. The 256² Vulkan pilot and the six standard 1080p views also matched all 14 previously recorded packed and resolved hashes. Far and close have no historical manifest.

| Frozen running pose | Blend area | Occupied screen tiles | Instance tiles | Crowded tiles | Maximum layers | Slots potentially saved |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Far · Z 350 | 0.9% | 186 | 186 | 0 | 1 | 0 |
| Single · Z 100 | 11.9% | 1,965 | 1,965 | 0 | 1 | 0 |
| Close · Z 60 | 30.5% | 4,807 | 4,807 | 0 | 1 | 0 |
| Partial · Z 375 | 100% | 9,576 | 9,576 | 0 | 1 | 0 |
| Full · Z 1,250 | 42.5% | 17,911 | 17,913 | 2 | 2 | 0 |

Both backends returned the same counts. Treat a tile as crowded when two or more characters win at least one sample there, including winners with zero alpha. Each tile needs at least as many independent layers as the busiest of its samples. Subtract that minimum from occupied instance tiles to bound possible savings before any owner or grouping overhead. Both crowded full-grid tiles had at least one shared sample.

**Motion coverage.** Reuse each [dense verification readback](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous.rs) at 1080p. Count the successful sparse pose once, excluding the earlier dense retry. Both backends gave the same totals below. Counts sum over poses. The last column is the most a single pose could save from occupied storage.

| Motion | Poses | Occupied screen tiles | Crowded | Disjoint | Occupied instance tiles | Best frame |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Partial · 8 × 8 | 3 | 28,502 | 0 | 0 | 28,502 | 0 |
| Full · 4 × 4 | 3 | 54,134 | 7 | 3 | 54,141 | 2 KiB |
| Cowboy crossing and cuts · 8 × 8 | 18 | 121,168 | 7,224 | 36 | 128,392 | 48 KiB |

At the exact crossing all 2,036 occupied tiles needed both layers. Across the sequence only 0.028% of occupied instance tiles were potentially redundant. The most promising frame offered 12 slots of 4 KiB each. Reducing demand by that amount might leave the retained pool unchanged. This bound applies to these scenes and tile sizes. Larger tiles or different scenes could change the decision.

**Timing method · 21 December 2026.** RTX 5070 Ti, driver 617.42, RGBA16F camera, 4× MSAA, 16 px cutoff. Pause vanilla `running` at zero. Use the pink cowboy, 78 visible characters in the partial grid and all 266 in the full grid at 1080p. Only the surface trial changes opacity, alternating 50% and 100% from the first draw. Medium indirect and High submit all expected draws through the opaque path. Only the trial installs the redirection and extra render systems. No live viewer or capture path changed.

Each timing cell below gives median / p95 in ms for 120 updates after 60 warm-ups in one independent process. Keep GPU timestamps separate from drained serial updates. Compare medians directionally. A single round cannot resolve small differences or establish viewer FPS. In particular, the partial scissor covers the entire screen and gives a useful check on run-to-run variation.

**1080p GPU spans.** Sum the instrumented work for each frame before calculating percentiles.

| View | Medium indirect | High | Full blend | Scissored blend |
| --- | ---: | ---: | ---: | ---: |
| Vulkan · far | 0.008/0.008 | 0.189/0.191 | 1.116/1.136 | 1.009/1.020 |
| Vulkan · single | 0.027/0.027 | 0.615/0.617 | 1.605/1.616 | 1.493/1.519 |
| Vulkan · close | 0.027/0.027 | 0.063/0.064 | 1.123/1.135 | 1.025/1.038 |
| Vulkan · partial | 0.290/0.292 | 1.489/1.502 | 2.697/3.383 | 2.696/3.321 |
| Vulkan · full | 0.466/0.469 | 0.670/0.674 | 1.820/2.484 | 1.735/1.753 |
| DX12 · far | 0.008/0.008 | 0.276/0.279 | 1.350/1.522 | 1.113/1.304 |
| DX12 · single | 0.030/0.030 | 0.802/0.808 | 2.024/2.823 | 1.699/1.892 |
| DX12 · close | 0.029/0.030 | 0.101/0.104 | 1.399/1.595 | 1.129/1.340 |
| DX12 · partial | 0.282/0.285 | 1.622/2.151 | 3.329/4.103 | 3.327/4.122 |
| DX12 · full | 0.465/0.468 | 0.824/0.982 | 2.264/2.960 | 1.961/2.174 |

**Matched D.6 control.** Re-run the mixed D.6 algorithm (individual gathers, dense winners, full scan, padded output) beside batched sparse storage with a full blend, using the same current linear camera and supervisor at 512². Partial has 42 draws here. The [historical D.6 series](plan_00018_voxel_rendering.md#7c7d6-results) used an sRGB target and overlapping updates. Its wall times are not comparable. The differences below include all intervening layout changes.

| 512² | D.6 layout | Sparse | Median change |
| --- | ---: | ---: | ---: |
| Vulkan · single | 0.590/0.760 | 0.560/0.772 | -5.2% |
| Vulkan · partial | 0.588/0.751 | 0.338/0.350 | -42.5% |
| Vulkan · full | 1.317/1.554 | 0.403/0.415 | -69.4% |
| DX12 · single | 0.780/1.158 | 0.727/0.734 | -6.8% |
| DX12 · partial | 0.629/0.671 | 0.407/0.418 | -35.2% |
| DX12 · full | 1.522/2.072 | 0.448/0.467 | -70.5% |

<details>
<summary>Serial timings, GPU pass costs and memory evidence</summary>

**1080p serial update including GPU wait · ms**

| View | Medium indirect | High | Full blend | Scissored blend |
| --- | ---: | ---: | ---: | ---: |
| Vulkan · far | 0.762/1.073 | 1.045/1.385 | 2.206/2.782 | 2.043/2.429 |
| Vulkan · single | 0.806/1.114 | 1.506/1.844 | 2.685/3.165 | 2.621/3.083 |
| Vulkan · close | 0.807/1.103 | 0.893/1.250 | 2.229/2.642 | 2.097/2.508 |
| Vulkan · partial | 1.394/1.764 | 2.852/3.257 | 4.594/5.138 | 4.443/5.082 |
| Vulkan · full | 1.635/1.931 | 2.051/2.462 | 3.678/4.323 | 3.494/4.056 |
| DX12 · far | 1.272/1.853 | 1.475/1.899 | 3.068/3.806 | 2.536/2.878 |
| DX12 · single | 1.204/1.502 | 2.200/2.536 | 3.627/4.173 | 3.306/3.740 |
| DX12 · close | 1.091/1.620 | 1.224/1.668 | 2.729/3.162 | 2.408/2.937 |
| DX12 · partial | 1.642/2.108 | 3.401/4.292 | 5.269/6.003 | 5.424/6.433 |
| DX12 · full | 1.809/2.245 | 2.337/2.869 | 4.324/4.834 | 4.000/4.756 |

**1080p GPU pass medians · ms.** Visibility includes page compaction and remaps. Sum each pass across pages per frame. Columns marked ¹ come from a diagnostic run with separate attachment clear and resolve passes. The extra stores, loads and boundaries affect those timings. Use ordinary fused passes for comparisons. The last two columns include the resolve. The scan covers all pixels in both.

| View | Visibility | Clear¹ | Raster¹ | Gather | Scan | Blend¹ | Resolve¹ | Blend + resolve | Scissored + resolve |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan · far | 0.186 | 0.010 | 0.010 | 0.013 | 0.736 | 0.136 | 0.031 | 0.166 | 0.055 |
| Vulkan · single | 0.591 | 0.010 | 0.033 | 0.033 | 0.760 | 0.155 | 0.028 | 0.182 | 0.068 |
| Vulkan · close | 0.037 | 0.010 | 0.033 | 0.068 | 0.788 | 0.166 | 0.027 | 0.192 | 0.092 |
| Vulkan · partial | 1.383 | 0.010 | 0.112 | 0.119 | 0.879 | 0.169 | 0.027 | 0.196 | 0.195 |
| Vulkan · full | 0.603 | 0.019 | 0.132 | 0.062 | 0.826 | 0.161 | 0.027 | 0.187 | 0.102 |
| DX12 · far | 0.268 | 0.007 | 0.013 | 0.007 | 0.764 | 0.267 | 0.023 | 0.293 | 0.057 |
| DX12 · single | 0.771 | 0.007 | 0.039 | 0.030 | 0.802 | 0.354 | 0.021 | 0.377 | 0.071 |
| DX12 · close | 0.067 | 0.007 | 0.038 | 0.065 | 0.808 | 0.394 | 0.022 | 0.416 | 0.103 |
| DX12 · partial | 1.473 | 0.007 | 0.114 | 0.141 | 1.167 | 0.398 | 0.028 | 0.427 | 0.428 |
| DX12 · full | 0.785 | 0.013 | 0.137 | 0.059 | 0.869 | 0.387 | 0.025 | 0.413 | 0.111 |

**Stationary allocation and CPU costs.** CPU columns in ms measure 120 separate reconstructions of the projected rectangles, atlas pages and sparse directory offsets, followed by creation and initialisation of the rectangle buffer. They exclude GPU transfer time. The timed update caches fixed rectangles. The 266-character grid also rebuilds and uploads its 16 × 16 candidate lists each frame (45,892 B). Build / upload medians were 0.0155 / 0.0070 ms on Vulkan and 0.0120 / 0.0092 ms on DX12.

The allocator and synchronised board columns give before → after values for the full-blend serial runs. Peaks are sampled whole-board usage and rise above pre-launch idle. They include other processes and can miss short peaks. See [3E.5B](#3e5b-results) for resize overlap and the retained close-up allocation.

| View | CPU layout | CPU upload | Allocator MiB | Board MiB | Peak MiB (rise) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan · far | 0.0026/0.0027 | 0.0020/0.0037 | 345.6 → 345.6 | 2,759 → 2,759 | 2,759 (+743) |
| Vulkan · single | 0.0026/0.0028 | 0.0020/0.0039 | 353.2 → 353.2 | 2,750 → 2,750 | 2,750 (+734) |
| Vulkan · close | 0.0026/0.0028 | 0.0020/0.0039 | 365.5 → 365.5 | 2,746 → 2,743 | 2,746 (+653) |
| Vulkan · partial | 0.1788/0.1901 | 0.0025/0.0038 | 401.8 → 401.8 | 2,725 → 2,724 | 2,725 (+732) |
| Vulkan · full | 0.6368/0.6713 | 0.0032/0.0079 | 380.0 → 380.0 | 2,683 → 2,682 | 2,683 (+733) |
| DX12 · far | 0.0017/0.0020 | 0.0076/0.0106 | 354.0 → 354.0 | 2,798 → 2,809 | 2,815 (+917) |
| DX12 · single | 0.0018/0.0020 | 0.0082/0.0102 | 361.7 → 361.7 | 2,597 → 2,597 | 2,597 (+696) |
| DX12 · close | 0.0017/0.0018 | 0.0070/0.0105 | 373.9 → 373.9 | 2,592 → 2,592 | 2,592 (+686) |
| DX12 · partial | 0.1113/0.1238 | 0.0080/0.0116 | 413.2 → 413.2 | 2,612 → 2,606 | 2,612 (+688) |
| DX12 · full | 0.4071/0.5557 | 0.0092/0.0139 | 391.4 → 391.4 | 2,610 → 2,601 | 2,610 (+701) |

The 1080p atlas and packed overlay each retain 63.3 MiB. High-style visibility scratch adds 31.6–31.7 MiB per view, reused across pages, plus per-frame commands, jobs and remaps. The independent winner pool reserves ten percent spare slots rounded up for frozen poses. Basic hybrid still governs moving views.

| View | Occupied MiB | Reserved MiB | Slot directory KiB | Dense MiB |
| --- | ---: | ---: | ---: | ---: |
| Far | 0.73 | 0.80 | 1.2 | 1.13 |
| Single | 7.68 | 8.45 | 15.4 | 15.08 |
| Close | 18.78 | 20.66 | 39.0 | 38.63 |
| Partial | 37.41 | 41.15 | 85.3 | 76.95 |
| Full | 17.49 | 19.24 | 138.5 | 30.33 |

</details>

**Reproduction.** Follow the [3E.5B command and budget](#3e5b-results) using `controls::surface_controls` after the same test prefix. Use `--case scene,size,path,measurement` with one process per tuple. Use `RWR_SURFACE_GPU=1` only for `gpu`. Fixed release SHA-256 `148CAE3017B05E6363F50C80262FA61D4C795EC2D292253942AE4C834401F952`. Evidence under `target/gpu-benchmark/cost-cc80e4a/` and hash reports under `experiments/gpu-benchmark/cost-cc80e4a/`.

- Vulkan pilot at `single,256` with `scissor,check`, `split,gpu` and `full,serial`.
- Both backends at `1080` with `far`, `single`, `close`, `partial` and `full`. Use `scissor,check`, then `medium`, `high`, `full` and `scissor` in serial and GPU runs, plus `split,gpu`.
- Both backends at `512` with `single`, `partial` and `full`, using `d6,gpu` and `full,gpu`.
- 115 fixed processes, 21,016 completed updates, zero timeouts and all timestamp windows complete. Maximum whole-board sample 3,045 MiB, largest rise 989 MiB. Recovery at most 215 MiB above idle.
- After adding the motion counter and page aggregation test, rebuilt release SHA-256 `427D31521B7FA59001A9718F73CCCAD23DF516D7A929B5DFAC59B05A9B489761`. Small Vulkan serial pilot followed by the [3E.5B resize fixture](#3e5b-results) on both backends for full, partial and overlap. All 581 updates passed. Peak 2,871 MiB, rise at most 989 MiB, recovery within 9 MiB above idle. See `target/gpu-benchmark/motion-cc80e4a/`. No 4K runs.
- Passed `cargo fmt --all --check`, `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings` and `cargo test --locked --release -p bevy_voxel_anim --lib --quiet` (101 passed, 68 ignored). Test fixtures and documentation only.

### Experiment — Restrict compositor dispatch

**Question.** Can we skip the parts of the screen where no independent surface can contribute? Try rectangle A through 1080p before the [3E.5D](#3e5--remaining-motion-checks) budget review. Compare B against the approved A baseline. Leave C for discussion. This is a separate experiment from sharing storage in Stage 4.

The [3E.5C scissor](#3e5c-results) limits the final raster blend. Earlier, the [compute dispatch](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.rs) launches 240 × 135 groups of 8 × 8 threads for each of four MSAA samples at 1080p. That is 8,294,400 invocations. The [packed compositor](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.wgsl) checks candidate rectangles, tests surface winners against scene depth, orders contributing winners and writes an 8-byte result per sample. Even an empty candidate list writes transparent black. The 0.736–1.167 ms range measures the whole scan across views and backends. Only part of that time can be recovered.

| Trial | Work to submit | Where it could help |
| --- | --- | --- |
| A · Rectangle first | Reuse the blend bounds. Round out to 8 × 8 groups, offset coordinates back into the view and clip edge threads. Keep absolute depth, directory and output addressing. | The standard cowboy needs 39 × 101 groups per sample, about 12.2% of the current invocations. The partial grid still needs the whole screen. |
| B · Nonempty candidate tiles | Build a unique list from the existing 16 × 16 candidate directory. Dispatch four 8 × 8 groups per listed tile per sample. Preserve candidate order within each tile. | Skips gaps between characters. The full grid had 2,970 candidate tiles out of 8,160. Include list generation and upload in the cost. |
| C · Occupied tiles on the GPU | If B leaves substantial empty work, merge per-instance occupancy into a screen mask, compact unique workgroups and dispatch indirectly. | Can reject empty portions of conservative bounds. Adds synchronisation, buffer and overflow handling. |

- [x] Start with A against the same scissored full-dispatch reference. Keep the current winner pool, output allocation, depth tests, tie order and resolve. A smaller dispatch alone saves no allocated VRAM.
- [x] Prevent stale pixels. A may leave skipped samples undefined only when every reader is limited to the freshly written region. For whole-buffer comparisons, clear skipped samples or materialise transparent black. Keep views without a layout out of both passes. Fall back to the full dispatch if coverage is uncertain. B and C will need defined gaps inside the scissor and must measure the cost of any clears or validity checks.
- [x] Verify moving outlines, shrinking bounds, camera cuts, resize, off-screen edges, overlapping translucent characters and zero-alpha winners. Compare packed results and resolved images on each backend. Measure GPU scan, list preparation, clears, blend and serial latency separately. Keep the full-screen partial grid as a control.

#### Dispatch A results

**Decision · 21 December 2026.** Adopt A as the experimental baseline for subsequent surface trials. Keep the full-dispatch fallback for uncertain bounds. The [B2 decision](#dispatch-b2--guard-the-blend-with-the-tile-directory) updates the grid baseline for 3E.5D. Restricting the rectangle reduced median GPU totals by 34.5–37.7% on the 266-character grid and 45.4–50.4% on the standard cowboy. The 78-character partial grid spans the screen. Its GPU totals differed by at most 0.4% with the same code path, and its serial medians rose by 0.06–0.22 ms. Treat that spread as a warning against overinterpreting small deltas.

For B, start with partial grids containing gaps. Compare against A, include the cost of generating the tile list and account for skipped samples within the blend rectangle. Keep the current whole-screen scan as a control. No production renderer changes, 4K work or tile-list experiments in this step.

**Based on `3e4d989`.** The [test compositor](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility.rs) rounds the blend bounds out to 8 × 8 pixels and passes a pixel origin to the packed shader. Add it to the invocation coordinates before all depth, rectangle, candidate and output lookups. Retain the original path when the rounded region covers the view or the trial retries with dense storage.

- [x] Verify odd dimensions, unchanged image hashes and a sentinel outside the scissor.
- [x] Verify packed samples during camera cuts, crossings, resize and dense retries.
- [x] Compare `scissor` and `region` with identical blend bounds, then review.

**Fixed verification.** All 102 default release tests passed (68 ignored), including odd dimensions, edge groups, invalid bounds and full-view fallback. Strict locked all-target plugin Clippy and workspace formatting passed. Each of the five 1080p cameras matched the dense reference on its own backend for winners and packed samples, as well as the final resolved image. All 14 approved SHA-256 comparisons passed including the 256² Vulkan pilot. The other eight files (far and close) matched their saved 3E.5C counterparts by direct SHA-256 comparison.

**Skipped pixels.** The test seeds the top-left pixel with opaque white in all four MSAA samples when the dispatch excludes it. It must remain untouched in the raw GPU output and invisible in the rendered image. The scheduled blend reads only the scissor. The existing layout builder rejects an empty draw list. A near-plane cut that still has a full-view rectangle runs the entire scan, writing fresh transparent samples. For whole-buffer comparisons the CPU materialises transparent black outside the rounded workgroups after readback. All samples in the rounded border still participate in the comparison. No output clear or readback is included in timings.

**Moving verification.** Reuse the hybrid pool across 513 × 387 → 1920 × 1080 → 513 × 387. After the original 20-pose overlap opening, each backend verified 63 held poses against its own unfiltered dense reference. Of these, 46 used smaller dispatches and 17 took the full-view fallback. Each of the eight overflows after the opening took a dense retry and successfully replayed the same pose with sparse storage. Checks included equal-depth crossings, invisible front winners, changing outlines, near-plane cuts, shrinking rectangles and slot reuse. They compare packed samples before the final blend. The fixed controls above verify resolved images.

**1080p comparison · 21 December 2026.** Times in ms, median / p95. Both paths use exactly the same scissored final blend and 8-byte packed samples. Control dispatches across the whole view. A rounds the rectangle outwards to workgroups. GPU totals sum the instrumented spans on each frame. Serial measurements include CPU work and a GPU wait with timestamps disabled. Δ uses the unrounded GPU total medians.

| View | Scan control | Scan A | GPU control | GPU A | Serial control | Serial A | GPU Δ |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan · Far | 0.736/0.769 | 0.011/0.011 | 1.009/1.033 | 0.251/0.255 | 2.083/2.607 | 1.180/1.724 | -75.2% |
| Vulkan · Single | 0.762/0.935 | 0.034/0.036 | 1.493/1.745 | 0.740/0.743 | 2.606/3.078 | 1.766/2.311 | -50.4% |
| Vulkan · Close | 0.786/0.803 | 0.101/0.102 | 1.022/1.040 | 0.313/0.317 | 2.121/2.752 | 1.247/1.628 | -69.4% |
| Vulkan · Partial | 0.875/1.537 | 0.876/1.500 | 2.725/3.386 | 2.727/3.354 | 4.305/4.779 | 4.523/5.053 | +0.1% |
| Vulkan · Full | 0.824/0.846 | 0.205/0.209 | 1.729/1.751 | 1.076/1.083 | 3.433/3.816 | 2.856/3.371 | -37.7% |
| DX12 · Far | 0.761/0.971 | 0.008/0.008 | 1.110/1.325 | 0.336/0.338 | 2.746/3.145 | 1.870/2.230 | -69.7% |
| DX12 · Single | 0.782/0.824 | 0.034/0.035 | 1.694/1.729 | 0.924/0.928 | 3.326/3.761 | 2.452/3.016 | -45.4% |
| DX12 · Close | 0.849/0.885 | 0.161/0.181 | 1.126/1.287 | 0.437/0.467 | 2.707/3.247 | 1.718/2.134 | -61.2% |
| DX12 · Partial | 1.168/1.835 | 1.168/1.600 | 3.327/4.020 | 3.341/3.827 | 5.973/6.560 | 6.035/6.545 | +0.4% |
| DX12 · Full | 0.865/1.357 | 0.228/0.233 | 1.955/2.499 | 1.279/1.290 | 4.740/5.477 | 3.835/4.859 | -34.5% |

**Other costs.** Draw counts, blend bounds, pool sizes and page budgets matched within every pair. The full-grid median blend including resolve changed from 0.102 to 0.070 ms on Vulkan and from 0.112 to 0.073 ms on DX12 despite matching scissors. Total savings include this difference. The existing full-grid list cost about 0.015 ms to prepare and 0.007 ms to upload on Vulkan, or 0.015 ms each on DX12. No new list is required for A.

**Scope.** The control launches 240 × 135 groups per sample. A launches 11 × 29 far, 39 × 101 single, 74 × 135 close and 114 × 123 full grid. Partial uses the original 240 × 135. Each group covers 8 × 8 pixels and runs once per sample. Bounds and the 8-byte origin uniform are prepared outside the timed window on these fixed poses. No new tile list or per-frame clear. Output allocation stays at 63.3 MiB. The full grid still rebuilds its 16 × 16 candidate list every frame. The measured serial intervals do not include rebuilding changing poses or bounds. This single round establishes neither displayed FPS nor a reliable ranking for small differences.

**Reproduction.** Build and supervise as in [3E.5C](#3e5c-results) with the same 3,072 MiB peak, 2,048 MiB resize and 2,048 MiB free reserve. Release SHA-256 `18A6D8A1AF159E5A2DFC254ED272CF3DC309FFC5B95476AB30D3C755382E9C9D`. Use the same adapter, driver, linear camera and rosters. See `target/gpu-benchmark/region-3e4d989/` for logs and `experiments/gpu-benchmark/region-3e4d989/` for the hash reports.

- Use `controls::surface_controls` for the Vulkan `single,256,region,check` pilot and five 1080p views per backend with `scene,1080,region,check`. Compare the same five views in `scissor` and `region` modes with separate serial and GPU processes. Alternate order across scenes, modes and backends. One process per tuple, 60 warm-ups and 120 samples.
- Use `motion::continuous::resize::resize_parity` with `region,resize,scene,tile` to repeat the [3E.5B](#3e5b-results) motion fixtures, including the original tile sizes.
- All 59 processes passed. 8,814 completed updates, zero timeouts, 120 fresh timestamp samples per profile. Whole-board peak 2,834 MiB, maximum rise 991 MiB and final recovery at most 188 MiB above idle. Serial allocator readings were stable within each process.

#### Dispatch B — Skip empty candidate tiles

**Based on `39a8eff`.** Use the [16 × 16 candidate directory](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/tiles.rs) to skip gaps inside A's rectangle. Candidate tiles contain at least one projected draw bound. They can still contain no visible samples. Leave exact GPU occupancy to C.

- [x] Append unique tile indices in screen order to the same upload. Preserve all candidate ranges and tie order. Check the binding size and dispatch limits before running. Abort an unsupported trial.
- [x] Launch four 8 × 8 groups per tile per MSAA sample. Clear the packed output before scanning so the scissored blend sees transparent gaps. Measure the clear separately and include it in the GPU total.
- [x] Poison the output before static checks. Compare against dense winners, packed samples and resolved hashes. Repeat moving overlap and resize checks on both backends.
- [x] Compare A (`region`) and B (`listed`). For partial grids add A with the same 16 × 16 directory (`binned`) to isolate the effect of skipping tiles. Review before 4K or C.

**Verification.** 103 default release tests passed, including exact binding limits, duplicate candidate coverage, odd edges and dispatch limits. Workspace formatting and strict all-target plugin Clippy passed. The same [3E.5C supervision and settings](#3e5c-results) apply. Release executable SHA-256 `898552B65F81BA49C80D3A9A198A366C22102742BAD46397A2B3DD2522ECCCB8`. See `target/gpu-benchmark/listed-39a8eff/` for the runs and `experiments/gpu-benchmark/listed-39a8eff/` for hash comparisons.

- Run `controls::surface_controls` with `single,256,listed,check` on Vulkan, then `scene,1080,listed,check` for far, single, close, partial and full on both backends. Include `partial,1080,binned,check`. All 26 files matched their own backend. Compare 18 files with approved reference manifests and eight far and close files directly with A. Both the packed overlay and the resolved image matched the unfiltered dense reference after poisoning every sample in B.
- Run `motion::continuous::resize::resize_parity` with `listed,resize,scene,tile` for the same four fixtures as A. Both backends passed the 513 × 387 → 1920 × 1080 → 513 × 387 sequence, including crossings and dense overflow retries. Motion checks compare packed samples before blending. Fixed checks also compare resolved images.

**Recommendation for review.** Keep A as the baseline. B is useful for scattered views spanning the viewport. On the partial grid both rounds lowered GPU totals by 5.1–5.2% on Vulkan and 9.2% on DX12 versus A. Using the same directory in both reduced the advantage to 4.4% and 3.7–3.8% respectively. The extra DX12 gain largely came from looking up fewer candidates. Serial medians improved in both rounds against A, though the smaller DX12 difference against `binned` changed sign.

On the full grid the clear alone cost more than the saved scan time. On a single cowboy B launched more work and increased the GPU total by 10–12%. Keep B available for comparison. Before adopting any automatic switch, sample other camera distances and test rejecting empty tiles in the blend using the directory instead of clearing the whole output. A threshold based on these three views alone would be premature.

<details>
<summary>Dispatch B timing, coverage and memory</summary>

**1080p method.** Use `controls::surface_controls` with `scene,1080,mode,measurement`. Compare `region` and `listed` on single, full and partial, adding `binned` on partial. Run two rounds in opposite orders, starting Vulkan GPU and DX12 serial with A first. Reverse that order for DX12 GPU and Vulkan serial. Each process warms up for 60 updates and samples 120. The fixed views reuse bounds. Rebuild and upload the candidate directory every frame when enabled. Collect timestamps separately from GPU-drained serial timings.

| View | A groups per sample | B groups per sample | B change | B list bytes |
| --- | ---: | ---: | ---: | ---: |
| Partial · 78 draws | 32,400 | 24,452 | −24.5% | 24,452 |
| Full · 266 draws | 14,022 | 11,880 | −15.3% | 11,880 |
| Single | 3,939 | 4,080 | +3.6% | 4,080 |

Each listed tile adds one 32-bit index after the candidate ranges. A tile covers four groups, even on partial edges. A rounds to an 8-pixel boundary and B to 16 pixels. B can launch extra groups for a single rectangle. The packed output still occupies 63.3 MiB.

**Milliseconds.** Average of two run medians and two run p95s, reported as median/p95 for the GPU sum and serial update. Build and upload measure CPU preparation, including buffer initialisation. The GPU sum includes B’s clear. All other columns show medians.

| Backend · view | Mode | Build | Upload | Clear | Scan | GPU sum | Serial update |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan partial | region | — | — | — | 0.876 | 2.725/3.395 | 4.508/5.107 |
| Vulkan partial | binned | 0.016 | 0.007 | — | 0.855 | 2.704/3.282 | 4.477/5.030 |
| Vulkan partial | listed | 0.026 | 0.008 | 0.080 | 0.674 | 2.585/3.180 | 4.388/5.028 |
| DX12 partial | region | — | — | — | 1.167 | 3.330/3.899 | 5.761/6.299 |
| DX12 partial | binned | 0.019 | 0.016 | — | 0.959 | 3.140/3.675 | 5.644/6.230 |
| DX12 partial | listed | 0.029 | 0.015 | 0.106 | 0.759 | 3.023/3.650 | 5.623/6.202 |
| Vulkan full | region | 0.015 | 0.007 | — | 0.205 | 1.077/1.087 | 2.816/3.677 |
| Vulkan full | listed | 0.029 | 0.008 | 0.092 | 0.128 | 1.093/1.100 | 2.791/3.345 |
| DX12 full | region | 0.016 | 0.015 | — | 0.229 | 1.282/1.300 | 3.906/4.647 |
| DX12 full | listed | 0.028 | 0.015 | 0.106 | 0.126 | 1.294/1.302 | 3.975/4.606 |
| Vulkan single | region | — | — | — | 0.034 | 0.742/0.745 | 1.737/2.208 |
| Vulkan single | listed | 0.015 | 0.006 | 0.058 | 0.046 | 0.817/0.823 | 1.883/2.396 |
| DX12 single | region | — | — | — | 0.036 | 0.929/0.931 | 2.492/3.112 |
| DX12 single | listed | 0.016 | 0.015 | 0.106 | 0.039 | 1.038/1.086 | 2.790/3.406 |

All 77 supervised processes passed on the RTX 5070 Ti with driver 617.42. 12,124 completed updates, zero timeouts and 120 fresh timestamp samples per GPU run. Whole-board peak 2,800 MiB, largest rise 989 MiB, final recovery at most 150 MiB above idle. All 28 serial runs had stable allocator readings. Draw counts, pool sizes, layout, blend bounds and scratch budgets matched within each backend, view and measurement type. The two rounds cover fixed poses at 1080p. Live viewer throughput and 4K costs remain unmeasured.

</details>

#### Dispatch B2 — Guard the blend with the tile directory

**Based on `873e87d`.** Can the [blend shader](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/compute.wgsl) skip stale pixels more cheaply than B clears them? Keep A as the baseline. Compare B2 (`masked`) against B (`listed`) to isolate the cost of exchanging the clear for a directory lookup.

- [x] Use the same 16 × 16 directory buffer in compute and blend. For equal adjacent offsets, return a zero MSAA sample mask before reading the packed output. Preserve normal blending for candidate tiles. Leave the full output allocation intact.
- [x] Seed all output samples with opaque white. Confirm raw gaps still contain white after rendering. Verify resolved images independently. Only the diagnostic CPU copy substitutes transparent black for gaps to compare whole-buffer hashes.
- [x] Exercise odd viewport edges, moving views, overlap, resize and dense retries. Compare against the dense reference on Vulkan and DX12.
- [x] Measure the clear, compositor scan, blend including resolve, total GPU time and serial latency across partial, full and single views. Review before extending the trial.

**Initial verification.** 104 default release tests passed. Formatting and strict all-target plugin Clippy passed. Release SHA-256 `891067F96D677C34E6F5A4A793CD09B9B83F3BAC98DA05FE3F3667879DE487A9`. The 256 × 256 Vulkan pilot and 1080p partial, full, single and far checks passed with ten matching packed and resolved hashes. The partial grid left all four lanes of 520,704 pixels untouched within its full-screen blend bounds. The resolved image still matched. Reports are under `experiments/gpu-benchmark/masked-873e87d/`.

**Interrupted attempt.** On 21 December at 04:38:17 UTC, the Vulkan close-up started with 1,790 MiB in use. A separate debug viewer started in the same second. Both capture hashes matched and the test completed 28 updates with exit code zero. Whole-board recovery stayed at 2,332–2,342 MiB over 10 seconds, above the 256 MiB allowance. The supervisor stopped the series. Exclude this attempt from the results. Keep the logs in `target/gpu-benchmark/masked-873e87d/vulkan/close-1080-masked-check/`. Whole-board telemetry cannot attribute allocations to a process.

**Verification resumed at `fd9bc82`.** After the viewer closed, four idle samples held at 1,639 MiB. The same release executable passed `close,1080,masked,check` on Vulkan in a fresh directory with unchanged limits. All 22 hash comparisons passed including the pilot, ten 1080p views across the two backends, and both output files per view. Fourteen used the approved manifests and eight used the corresponding far and close captures from A. Both backends also passed `partial,odd,masked,check` (513 × 387) against the dense reference with 10,896 untouched pixels each. The four `masked,resize,scene,tile` motion cases on each backend passed the packed comparisons, including dense retries.

**Timing method.** Repeat the [Dispatch B method](#dispatch-b--skip-empty-candidate-tiles) with `region` (A), `listed` (B) and `masked` (B2). Run all three for each camera, backend and metric, reversing their order for the second round.

**Results · `fd9bc82`.** B2 reduced GPU time relative to B and shortened serial updates in all twelve paired runs for each metric. On the partial grid the blend itself fell from 0.180 to 0.137 ms on Vulkan and 0.421 to 0.285 ms on DX12. Skipping the clear saved another 0.081 and 0.106 ms respectively. The scan was slightly slower in these runs. The output allocation remains 63.3 MiB.

**Decision · 21 December 2026.** Use B2 for partial and full grid experiments. Retain A for single characters and as the general reference. This decision applies only to the experimental compositor. Compared with A, B2 cut GPU time by 9.3% on Vulkan and 16.0% on DX12 for the partial grid. The full grid improved by 5.2% on each backend, though serial time fell by only 1.1% and 1.9%. A single character has no gaps between rectangles. B2 cost 2.3% and 3.9% more serial time there. Keep B as a clear-cost control. Measure more views before selecting automatically.

<details>
<summary>Dispatch B2 · 1080p paired measurements</summary>

All times in ms. Average of the two run medians and, after the slash, the two run p95s. GPU sums include all measured passes. Blend includes resolve. Serial times include CPU setup for candidate lists and the GPU wait. Changes above use unrounded averages. These are headless, fixed-pose trials on an RTX 5070 Ti with driver 617.42.

| Backend and view | Mode | Clear | Scan | Blend | GPU sum | Serial update |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan partial | region | — | 0.876 | 0.195 | 2.724/3.260 | 4.125/4.761 |
| Vulkan partial | listed | 0.081 | 0.674 | 0.180 | 2.586/3.162 | 4.202/4.942 |
| Vulkan partial | masked | — | 0.682 | 0.137 | 2.472/2.945 | 3.923/4.533 |
| DX12 partial | region | — | 1.166 | 0.427 | 3.328/4.067 | 5.202/6.007 |
| DX12 partial | listed | 0.106 | 0.759 | 0.421 | 3.018/3.505 | 4.962/5.702 |
| DX12 partial | masked | — | 0.775 | 0.285 | 2.796/3.381 | 4.626/5.355 |
| Vulkan full | region | — | 0.205 | 0.070 | 1.076/1.192 | 2.488/3.081 |
| Vulkan full | listed | 0.092 | 0.128 | 0.071 | 1.092/1.203 | 2.512/3.100 |
| Vulkan full | masked | — | 0.153 | 0.065 | 1.020/1.149 | 2.461/3.059 |
| DX12 full | region | — | 0.229 | 0.073 | 1.278/1.417 | 3.245/3.930 |
| DX12 full | listed | 0.106 | 0.126 | 0.075 | 1.281/1.429 | 3.323/4.047 |
| DX12 full | masked | — | 0.167 | 0.070 | 1.212/1.340 | 3.183/3.907 |
| Vulkan single | region | — | 0.034 | 0.042 | 0.741/0.745 | 1.655/2.055 |
| Vulkan single | listed | 0.058 | 0.046 | 0.048 | 0.817/0.907 | 1.764/2.246 |
| Vulkan single | masked | — | 0.036 | 0.043 | 0.743/0.856 | 1.693/2.117 |
| DX12 single | region | — | 0.035 | 0.049 | 0.927/0.931 | 2.175/2.771 |
| DX12 single | listed | 0.106 | 0.041 | 0.050 | 1.039/1.165 | 2.417/2.912 |
| DX12 single | masked | — | 0.044 | 0.059 | 0.967/1.061 | 2.260/2.882 |

93 accepted processes including 21 verification runs and 72 timing runs. The interrupted attempt above is excluded. 15,324 completed updates and zero timeouts. Each timestamp run captured 120 fresh samples after 60 warm-ups. Draw counts, scratch budgets, layouts, blend bounds and winner pools matched within each view, metric and backend. All 36 serial runs had stable allocator readings. Whole-board peak 2,833 MiB, maximum rise 1,123 MiB and final recovery within 164 MiB of idle. See `target/gpu-benchmark/masked-873e87d/` for logs. No 4K or interactive timing claims.

</details>

#### 3E.5D — Isolated 4K qualification

- [x] Check 3840 × 2160 storage, dispatch and replacement budgets before GPU trials. Keep the moving pool at 128 MiB. Separate fixed-pose calibration and dense correctness readbacks from moving admission.
- [x] Start with one supervised Vulkan pilot. Review device limits, completed updates, fresh timestamps, synchronised memory readings and recovery before expanding. Repeat admission on DX12.
- [x] Compare frozen A and B2 with dense hardware winners, packed samples and resolved images. Exercise supported moving views through resize. Report unsupported cases.
- [x] Check the Stage 1 controls, including GPU shading, clears, resolve, allocations and serial latency. Record limits and review before proceeding.

**Preflight · based on `01ff246`.** [Fixed trials](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/uhd.rs) use A on far, single and close views and B2 on partial and full grids. Check the packed binding (265,420,800 bytes), 480 × 270 workgroups for a full scan or up to 32,400 tile groups along X for B2, four lanes and a maximum 256 invocations per workgroup. Recheck the actual projected layout after extraction. Limit fixed dense winners and the conservative sparse ceiling separately to 512 MiB. Abort on a failed device check, admission, allocation, recovery or parity check. Never substitute an incomplete image.

The [budget tests](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/limits.rs) extend 3E.5A with the B2 list and a packed sentinel upload. Estimated resources round up to 4,630 MiB for a fixed verification run and 2,841 MiB for one moving 4K view. Allow a 6,144 MiB peak plus 3,072 MiB for replacement in either direction and keep 2,048 MiB free. The 1080p estimate is 1,535 MiB. These figures cover the specified trials with one outstanding frame. They are conservative estimates, not measured VRAM.

**Pilots.** Both backends admitted the workload on the same RTX 5070 Ti. The smaller texture limit was 16,384. Both backends allow 2,147,483,644 bytes per storage binding and support 65,535 groups per axis and 1,024 invocations per group. Each isolated full grid used 59,668 of 65,635 slots and 10,074 candidate tiles. Both completed 32 updates with eight fresh GPU samples and no timeouts. Whole-board idle → before → after → recovered readings were 1,714 → 3,219 → 3,219 → 1,714 MiB on Vulkan and 1,707 → 3,177 → 3,177 → 1,712 MiB on DX12. Allocator readings were stable within each pilot.

**Original moving limit · [superseded in 3E.5G](#3e5g--per-view-winner-budgets).** The historical partial-grid pose required 33,389 slots. Its 81,094 directory words leave room for 32,688 slots under the 128 MiB cap. A 301 MiB dense retry also exceeds the cap. Exclude this moving case and full-screen near-plane retries. Keep the frozen partial grid in the fixed calibration trial. Test moving single and full views only, using 1080p → 4K → 1080p.

##### 3E.5D results

**Decision · 21 December 2026.** Retain A for single characters and B2 for grids for now. This applies to the experimental compositor.

**Recommendation for review.** Skip optional Stage 4 grouping for these workloads. Take the 128 MiB overflow case and backend-specific edges into Stage 5. Qualify the tested fixed views and the single and full resize sequences only. Keep production graphics settings unchanged.

**Method.** Based on `01ff246` with test fixture changes. Formatting, strict plugin Clippy across all targets and 107 default release library tests passed. Release test executable SHA-256 `A62F16222537DED45482535EB5E7DDDFC0F0E2D7053F912D74274D01AD6CC790`. RTX 5070 Ti, driver 617.42, 3840 × 2160, linear HDR and 4× MSAA. Use the [3E.5B supervision procedure](#3e5b-results) with the budgets above and `RWR_SURFACE_GPU=1` for timestamp processes only.

- For `controls::surface_controls` run `full,4k-pilot,masked,gpu` first. Then use `scene,4k,mode,measurement` for far, single, close, partial and full. Check `region` (A) or `masked` (B2) and `scissor`. Measure `medium`, `high`, `full`, `scissor`, `split` and the selected path with `gpu`, then the selected path with `serial`. Alternate GPU order across views and backends. One round with 60 warm-ups and 120 samples per timing process qualifies the workload. Repeat in balanced order before attributing small differences to a change.
- For `motion::continuous::resize::resize_parity` use `region,resize4k,single,8` and `masked,resize4k,full,4` separately.
- All **96** supervised 4K processes recovered after 14,826 completed updates with zero timeouts. Two pilots, 20 fixed checks, four resize cases and 70 timing runs. All 60 regular GPU runs collected 120 fresh timestamps each. Allocator snapshots matched across every timing interval. Peak whole-board use was 4,540 MiB, largest rise 2,235 MiB and largest residual above idle 213 MiB. See `target/gpu-benchmark/uhd-01ff246/`.
- The preliminary 256² Vulkan smoke check matched both existing hashes. No matching historical 4K manifest was available. Record dense-verified captures under `experiments/gpu-benchmark/uhd-01ff246/<backend>/<scene>/reference.json`. All 20 packed and resolved hashes matched the separate scissor controls in `scissor.json`.

**Parity.** All ten fixed cases matched the dense hardware reference on their own backend for winners, packed samples and resolved images. The unrestricted sparse path passed the same comparison. The B2 test seeded the output with white. Its untouched area was 5,715,456 pixels on the full grid and 2,794,496 on the partial grid. No stale colour reached the image.

**Between backends.** Vulkan and DX12 hashes differ. Out of 8,294,400 resolved pixels per view, differences were within one channel level for all 45 differing pixels in far, 666 in close and 9,311 in full. Single had 411 differences, including 46 consecutive pixels at x 2,013–2,058, y 453 with a maximum channel delta of 28. Partial had 5,661 differences, four above one level and a maximum of 137. These discrepancies are also present in the respective dense references. Use backend-specific hashes. This check does not identify the cause.

**Resize.** Keep the same view and pool through 1080p → 4K → 1080p. Check 0, 0.1 and 0.2 seconds per leg with alternating 50% and 100% opacity. All 36 poses matched dense winners and packed samples before blending. Each process retried once on initial growth and once on entry to 4K, then verified the grown pool on the same extraction. There were no retries on return. The pool retained capacity across the short final leg.

| Backend and view | Allocator after each leg (MiB) | Whole-board idle → sampled peak → recovered (MiB) |
| --- | ---: | ---: |
| Vulkan single | 321.1 → 1,128.7 → 344.9 | 2,266 → 4,320 → 2,305 |
| Vulkan full | 347.7 → 1,176.3 → 392.6 | 2,305 → 4,540 → 2,269 |
| DX12 single | 329.1 → 1,137.7 → 353.2 | 2,269 → 3,700 → 1,717 |
| DX12 full | 358.7 → 1,185.2 → 400.4 | 1,717 → 3,667 → 1,688 |

Allocator snapshots and board telemetry measure different things. The board includes other applications and sampling can miss brief replacement peaks. These numbers bound the observations only. Exact process residency during resize remains unknown.

**Fixed storage.** At 4× MSAA the depth and owner atlas costs 253.125 MiB per page-sized working set, reused across pages, and the packed output another 253.125 MiB per view. Restricting dispatch or scissoring the blend leaves both allocations intact. High-style visibility uses another 126.56–126.63 MiB for the viewport and largest page mask, plus separate compaction jobs, commands and remaps. The B2 dispatch directory adds 210,524 bytes on full and 301,476 bytes on partial.

| Frozen view | Blend area | Used / reserved slots | Winners + slot directory (MiB) | Dense winners (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Far · A | 0.87% | 623 / 686 | 2.68 | 4.41 |
| Single · A | 11.81% | 7,500 / 8,250 | 32.29 | 59.79 |
| Close · A | 30.44% | 18,779 / 20,657 | 80.84 | 154.12 |
| Partial · B2 | 100% | 33,389 / 36,728 | 143.78 | 301.26 |
| Full · B2 | 42.43% | 59,668 / 65,635 | 64.57 | 112.14 |

Full had four crowded tiles among 59,664 occupied screen tiles. All four shared at least one sample between characters. Every other fixed view had zero crowded tiles. Grouping would save zero slots here. The resize fixture counts crowded tiles at 1080p only.

**Cost.** Full-screen sparse → selected dispatch reduced median GPU totals by 57–82% on single characters and 38% on the full grid. The partial view spans the viewport, leaving nothing for scissoring alone to skip. B2 ran 21,484 of 32,400 candidate groups and saved 10–14% overall. Visibility and remapping still consumed 5.30–6.27 ms on partial. The opaque controls recorded no independent surface passes. Both cost less than the selected surface path in every view.

**Why partial costs more.** The [camera](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review.rs) moves from Z 1,250 to 375. Only 78 of 266 characters remain in view, but their larger projected rectangles cover more pixels. Compare the same 16 × 16 compositor tiles on both grids. B2 processes 21,484 on partial versus 10,074 on full (2.13×). The 8 × 8 and 4 × 4 winner slot counts use different units. Partial stores roughly 2.24× as many pixel positions in occupied slots, including padding.

| 4K B2 median increase from full to partial | Vulkan (ms) | DX12 (ms) |
| --- | ---: | ---: |
| Visibility + remap | +2.812 | +3.219 |
| Compositor scan | +1.317 | +1.498 |
| Gather | +0.290 | +0.387 |
| Blend including resolve | +0.224 | +0.720 |
| Winner raster | −0.022 | −0.026 |
| Measured GPU total | +4.986 | +6.045 |

The [visibility kernel](../../../crates/bevy_animated_pointclouds/src/render/diagnostics/visible.wgsl) visits projected pixel boxes for the main and outline layers, testing four samples per pixel. Above 16 px a layer bypasses these loops. Below the cutoff, larger footprints can increase work even with fewer points. The opaque High Vulkan control corroborates this. Depth rose from 1.401 to 3.205 ms and mask from 0.705 to 1.953 ms while the prefix scan stayed below 0.012 ms. The trial groups visibility and remapping in one timer. Separating sample visits, early exits, cutoff skips and atomic contention would need an untimed work-counter comparison and GPU profiling. Independent medians need not sum to the median total.

<details>
<summary>4K timings and allocator readings</summary>

GPU columns show median sums of measured passes in ms. Medium and High are opaque indirect controls. Full and Scissor both dispatch the full compute scan, with only the latter clipping the blend. Selected uses A for individual characters or B2 for grids. Serial shows selected GPU-drained update p50 / p95 in ms from separate processes. The final column shows stable wgpu allocations for Medium / High / selected during the GPU runs, in MiB.

| View | Medium | High | Full | Scissor | Selected | Serial | Allocated |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan far | 0.019 | 0.667 | 4.687 | 4.046 | 0.847 | 2.093 / 2.707 | 589.2 / 715.8 / 1,227.6 |
| Vulkan single | 0.049 | 0.195 | 4.295 | 3.748 | 0.901 | 2.056 / 2.569 | 589.2 / 715.8 / 1,257.2 |
| Vulkan close | 0.055 | 0.202 | 4.572 | 4.121 | 1.954 | 3.113 / 3.852 | 589.2 / 715.8 / 1,305.7 |
| Vulkan partial | 0.746 | 5.786 | 10.567 | 10.837 | 9.476 | 11.593 / 12.114 | 602.8 / 731.5 / 1,384.5 |
| Vulkan full | 0.895 | 2.522 | 7.239 | 6.823 | 4.490 | 6.544 / 7.294 | 602.8 / 731.5 / 1,305.3 |
| DX12 far | 0.017 | 0.934 | 5.521 | 4.295 | 1.110 | 2.635 / 3.270 | 598.8 / 725.6 / 1,238.7 |
| DX12 single | 0.058 | 0.345 | 5.163 | 3.953 | 1.016 | 2.893 / 3.427 | 598.8 / 725.6 / 1,268.2 |
| DX12 close | 0.059 | 0.359 | 5.776 | 4.574 | 2.401 | 4.279 / 4.883 | 598.8 / 725.6 / 1,316.9 |
| DX12 partial | 0.694 | 6.207 | 13.423 | 13.566 | 11.585 | 14.372 / 15.137 | 612.3 / 741.2 / 1,395.4 |
| DX12 full | 0.893 | 3.016 | 8.906 | 8.315 | 5.540 | 9.305 / 9.820 | 612.3 / 741.3 / 1,316.2 |

The first four columns isolate atlas clears, shaded winner draws, full-screen blending and 4× resolve in a diagnostic split pass. Splitting changes attachment traffic. The remaining columns use ordinary GPU runs. Medians from different passes do not add up to a frame time.

| View | Clear | Raster | Blend | Resolve | Full scan | Selected scan | Selected visibility + remap |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan far | 0.030 | 0.017 | 0.720 | 0.076 | 3.164 | 0.017 | 0.660 |
| Vulkan single | 0.030 | 0.056 | 0.681 | 0.076 | 3.216 | 0.400 | 0.150 |
| Vulkan close | 0.030 | 0.053 | 0.711 | 0.080 | 3.308 | 1.146 | 0.150 |
| Vulkan partial | 0.029 | 0.289 | 0.623 | 0.095 | 3.478 | 2.501 | 5.301 |
| Vulkan full | 0.058 | 0.295 | 0.679 | 0.088 | 3.302 | 1.185 | 2.489 |
| DX12 far | 0.025 | 0.017 | 1.280 | 0.076 | 3.175 | 0.016 | 0.929 |
| DX12 single | 0.025 | 0.067 | 1.382 | 0.079 | 3.291 | 0.428 | 0.222 |
| DX12 close | 0.025 | 0.058 | 1.655 | 0.083 | 3.485 | 1.133 | 0.222 |
| DX12 partial | 0.025 | 0.280 | 1.746 | 0.107 | 4.497 | 2.808 | 6.270 |
| DX12 full | 0.044 | 0.292 | 1.581 | 0.094 | 3.448 | 1.310 | 3.051 |

</details>

#### 3E.5E — Hardware visibility

Can the atlas depth test pick the frontmost sample efficiently if we send it every voxel of each visible character? Test this before changing the 16 px cutoff or adding an adaptive policy. Keep A for single characters and B2 for grids.

- [x] Add a test-only route that skips per-page compute visibility, remapping and indirect argument generation. Reuse the [unfiltered indexed draw](../../../crates/bevy_animated_pointclouds/src/render/surface/ownership.rs), 4× MSAA, outline, depth/owner attachments, gather, packed output and blend.
- [x] Compare hardware winners, packed samples and resolved images with the dense reference and approved per-backend captures. Check single, partial and full at 1080p and 4K.
- [x] Time matched fixed-pose comparisons on Vulkan and DX12. Separate GPU diagnostics from serial latency. Check raster cost, compaction, total and memory recovery. Review before changing any default.

**Parity · based on `84d1f1d`.** All 26 packed and resolved capture hashes matched. One Vulkan 256² smoke check and single, partial and full views at 1080p and 4K on both APIs. The fixture compares dense hardware winners with compacted unrestricted sparse and unfiltered restricted sparse draws before saving the latter. The 16 px setting remains configured for the control and calibration. The hardware candidate does no per-voxel compute visibility in the measured loop. Keep the same camera, pose, 4× samples, per-character scissor, both billboard layers and independent winners. The candidate changes compacted indirect draws to direct indexed draws, so the result includes that submission difference.

Use `experiments/gpu-benchmark/hardware-84d1f1d/<backend>/<scene>-<size>/compare.json`. Compare against `parity-small-b197176`, `parity-1080-89aa7fa` or `uhd-01ff246` under the same experiment root. Match each backend separately.

**Method.** Use the [same supervised fixture](#3e5d-results) with test executable SHA-256 `7316862F4042929907476C0371A2F1519D8963CD3ECBB2244767F3D85A7A2F50`. Keep the scene and bounds frozen. Compare `region` with `hardware-region` for single and `masked` with `hardware-masked` for the grids. Run `check` before timing and use the short hardware pilot on full at 4K. Each timing uses a fresh process, 60 warm-ups and 120 samples. Alternate order by scene, backend and resolution, and reverse GPU order for serial. This is one paired comparison per condition on the same RTX 5070 Ti. Use reversed repeats before interpreting marginal differences.

The [fixture](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/controls.rs) still initialises High and uses compacted calibration outside timing. Both paths reserve visibility scratch. The [hardware run](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.rs) omits every page compaction pass from execution and timing. It still uses compute skinning, sparse gather and composition. The per-character hardware depth test selects the winning voxel before opacity is applied. The ordinary opaque renderer is unchanged.

**Results.** In all twelve comparisons hardware reduced GPU time and serial p50 and p95. The extra raster work for the 4K partial grid cost 0.459 ms on Vulkan while the omitted visibility and remap pass had cost 5.283 ms. Most of the remaining GPU cost there is now the compositor scan (2.50 ms). The trial addresses the cost of per-point visibility. It leaves the moving partial-grid capacity limit unchanged.

| View | Removed visibility + remap | Raster | GPU total | GPU reduction | Serial p50 | Serial p95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 4K Vulkan partial | 5.283 | 0.307 / 0.766 | 9.404 / 4.262 | 54.7% | 11.536 / 5.995 | 12.249 / 6.595 |
| 4K DX12 partial | 5.934 | 0.301 / 0.717 | 11.343 / 5.468 | 51.8% | 13.858 / 7.779 | 14.796 / 8.726 |
| 4K Vulkan full | 2.489 | 0.330 / 0.942 | 4.492 / 2.618 | 41.7% | 6.392 / 4.261 | 7.130 / 4.723 |
| 4K DX12 full | 3.050 | 0.329 / 0.939 | 5.536 / 3.101 | 44.0% | 8.340 / 5.162 | 8.994 / 5.960 |
| 4K Vulkan single | 0.150 | 0.076 / 0.071 | 0.900 / 0.746 | 17.1% | 2.013 / 1.786 | 2.341 / 2.133 |
| 4K DX12 single | 0.222 | 0.089 / 0.083 | 1.017 / 0.788 | 22.5% | 2.516 / 2.057 | 2.977 / 2.441 |
| 1080p Vulkan partial | 1.415 | 0.115 / 0.295 | 2.473 / 1.233 | 50.2% | 3.841 / 2.453 | 4.292 / 2.868 |
| 1080p DX12 partial | 1.477 | 0.118 / 0.289 | 2.802 / 1.490 | 46.8% | 4.558 / 2.935 | 5.350 / 3.438 |
| 1080p Vulkan full | 0.600 | 0.139 / 0.478 | 1.020 / 0.758 | 25.7% | 2.399 / 2.096 | 2.902 / 2.729 |
| 1080p DX12 full | 0.784 | 0.142 / 0.478 | 1.221 / 0.760 | 37.7% | 3.158 / 2.464 | 3.926 / 3.006 |
| 1080p Vulkan single | 0.593 | 0.037 / 0.035 | 0.743 / 0.148 | 80.1% | 1.721 / 1.005 | 2.032 / 1.262 |
| 1080p DX12 single | 0.775 | 0.043 / 0.037 | 0.966 / 0.176 | 81.7% | 2.163 / 1.198 | 2.619 / 1.534 |

Pairs show compacted / hardware in ms. GPU figures are medians of per-frame measured passes. These are offscreen fixed-pose timings. The single-character visibility pass cost more at 1080p than at 4K. The 16 px bypass is a possible explanation. These runs did not count bypasses.

All 63 supervised processes recovered with 10,088 completed updates and zero timeouts. All 24 regular GPU profiles had 120 fresh samples each. The repeated pool and layout checks matched and the wgpu allocator readings were stable and equal within each pair. Whole-board use peaked at 3,862 MiB, maximum rise 2,115 MiB and maximum residual 10 MiB. No memory saving claimed. See `target/gpu-benchmark/hardware-84d1f1d/`. Formatting, strict all-target plugin Clippy and 107 default release tests passed.

**Decision.** Adopt hardware winner draws as the default experimental surface path. Keep compacted draws as a comparison. See [3E.5F](#3e5f--adopt-hardware-winner-draws) for motion verification, capacity limits and scratch savings. Keep A and B2. Leave production and the standalone opaque High path unchanged.

#### 3E.5F — Adopt hardware winner draws

- [x] Default to direct hardware winner draws for sparse calibration, fixed controls and moving trials. Keep an explicit compacted comparison and the earlier compaction audits.
- [x] Allocate page visibility scratch only for compacted comparisons. Check allocations against the same workload.
- [x] Verify approval hashes, moving overlaps, repeated instances, pool retries and resize on Vulkan and DX12. Retain the 128 MiB moving limit and test the unsupported 4K partial case at admission.

**Adoption · based on `84d1f1d`.** Use `region` (A) for single characters and `masked` (B2) for grids. Both now use hardware depth for visibility in [the fixed controls](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/controls.rs). The previous `hardware-region` and `hardware-masked` labels remain aliases. To reproduce the earlier compacted A and B2 runs use `compacted-region` and `compacted-masked`. Winner selection is independent of compositor dispatch and the moving pool policy.

The [shared scratch](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.rs) no longer allocates compute visibility storage. The compacted comparison requests its own reusable buffer. Calibration, the sparse motion fixtures and dense retries use hardware depth. The parity test still runs a compacted draw as an independent check. Earlier D.6 profiling and explicit compaction audits retain their original path. The harness still boots High for draw routing and pipeline readiness. This change does not extend adapter support or alter the viewer, opaque High or Photographrwr.

**Verification.** Release test executable SHA-256 `37FA7452DBED3FA8D434EDC0E66FB13DC22CC46E99ABEF08A146D5F8E8BA9022`. Formatting, strict all-target plugin Clippy and 108 default release tests passed, including hardware selection and the unsupported 4K partial-grid admission check. Use the same guard and camera as 3E.5D. All 39 supervised processes recovered with 3,270 completed updates and zero timeouts. Peak sampled board use was 3,983 MiB. Logs are under `target/gpu-benchmark/adopt-84d1f1d/`.

- All 26 hashes matched the 3E.5E reference set, with reports under `experiments/gpu-benchmark/adopt-84d1f1d/<backend>/<scene>-<size>/compare.json`.
- Run `motion::continuous::resize::resize_parity` on each backend with `region,resize,single,8`, `masked,resize,partial,8`, `masked,resize,full,4`, `masked,resize,overlap,8` and the two 3E.5D resize4k cases. All 202 poses matched dense winners and packed samples before blending. The repeated cowboys exercised crossing, replacement, zoom cuts, transparent front winners and slot reuse.
- Run `motion::recover_moving_tiles` with `partial,512,512,8` and `full,512,512,4` on both backends. All 60 resolved frames matched their dense references. Each run needed two retries and three allocations. The same-pose replays also matched.

**Allocator check.** Compare `masked` against `compacted-masked` in separate GPU profiles with 60 warm-ups and 120 fresh samples. Allocator readings were stable before and after sampling. The omitted buffer was 33,198,088 bytes on the 1080p partial grid and 132,779,812 bytes on the 4K full grid. Allocator granularity varies by backend. These are wgpu allocation savings within the trial. The moving 4K partial grid exceeded this original 128 MiB budget. [3E.5G](#3e5g--per-view-winner-budgets) supersedes this limit.

| View | Backend | Compacted (MiB) | Hardware (MiB) | Saved (MiB) |
| --- | --- | ---: | ---: | ---: |
| 1080p partial | Vulkan | 401.84 | 370.18 | 31.66 |
| 1080p partial | DX12 | 416.81 | 385.13 | 31.69 |
| 4K full | Vulkan | 1,305.32 | 1,178.69 | 126.63 |
| 4K full | DX12 | 1,316.25 | 1,189.56 | 126.69 |

#### 3E.5G — Per-view winner budgets

Use the same limits from 1080p through 4K. Apply them independently to each moving view. Continue allocating on demand and retain the basic hybrid growth and shrink policy.

- [x] Cap normal storage at 256 MiB including the tile directory. Allow up to 512 MiB for a single temporary dense retry of the same pose. Respect device limits on both paths.
- [x] Test exact boundaries, the earlier 4K partial-grid demand, recovery failures and replacement estimates before running the GPU cases.
- [x] Verify moving partial-grid parity through 1080p → 4K → 1080p on Vulkan and DX12. Check sparse replay after a dense retry and record measured allocations separately from whole-board telemetry.

**Implementation.** The [moving view pool](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion.rs) counts both winners and directory against 256 MiB. A normal dense fallback must also fit 256 MiB. After a failed sparse reservation, discard the incomplete attempt, hold the extraction and allow one dense retry up to 512 MiB. Never retain that buffer. Device binding and buffer limits still apply. The dense reference readback in the verification fixture uses the same 512 MiB ceiling.

**Admission.** Formatting, strict all-target plugin Clippy and 109 release tests passed. The [nine limit tests](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/limits.rs) include exact 256 and 512 MiB boundaries, rejection above device limits and the measured 33,389-tile case. One full-screen 4K dense rectangle (506.25 MiB) fits recovery on a capable device. Two such rectangles exceed it. The estimate includes the retained pool, a dense retry, owner copy and staging, even though the test releases scratch between attempts. Estimated per-view totals are 2,421 MiB at 513 × 387, 2,815 MiB at 1080p and 4,121 MiB at 4K. The moving checks use `--peak-mib 5120 --resize-mib 4608 --reserve-mib 2048` with one frame in flight.

**Results · based on `84d1f1d` with 3E.5E–G fixture changes.** Release executable SHA-256 `EED7C214D45FFE172411ED570EE965C54A214A4B83F2367E825822FFE08806CF`. Run `motion::continuous::resize::resize_parity` with `masked,resize,partial,8` first, then `masked,resize4k,partial,8`. Repeat the single and full resize4k controls and `masked,resize,overlap,8` on each backend. Logs under `target/gpu-benchmark/budget-84d1f1d/`. All ten supervised processes recovered after 594 completed updates with zero timeouts. Across 202 sampled poses, winner and packed-sample checks passed against the same-backend dense reference before blending. These are correctness checks, with no timing or interactive playback claim.

Both APIs gave the same result on the 78-character partial grid. Sample three poses at 1080p, twelve at 4K from 0 to 1.1 seconds in 0.1-second steps and three at 1080p again. At 4K the first pose exceeded the 10,534 slots carried from 1080p. The 301.26 MiB dense retry succeeded. Replaying that pose used 33,389 of 36,728 sparse slots (143.78 MiB reserved including the directory). Across 4K samples demand ranged from 31,445 to 33,453 slots. No subsequent retry was needed. The hybrid policy retained the grown capacity on the short return leg.

| Partial grid | Allocator after each leg (MiB) | Whole-board idle → sampled peak → recovered (MiB) |
| --- | ---: | ---: |
| Vulkan | 369.60 → 1,255.67 → 471.92 | 1,780 → 4,098 → 1,781 |
| DX12 | 380.62 → 1,267.88 → 483.75 | 1,780 → 4,059 → 1,779 |

The two ceilings apply to winner storage in one view. They do not cap total renderer memory. Multiple active views can each consume their own budget. A scene beyond both pool and dense recovery capacity still needs a separate fallback.

## Stage 4 — Group disjoint coverage

**Deferred.** The best moving frame saved at most 48 KiB before bookkeeping. In the [fixed 4K full grid](#3e5d-results), all four crowded tiles out of 59,664 occupied tiles shared samples. Grouping could save no slots. Reopen the remaining work only if new scenes show sustained, substantial disjoint coverage within crowded tiles. Keep independent storage for each cloud in Stage 5.

- [x] Measure how often clouds share a tile without sharing any possible samples. Skip grouping when savings cannot cover the extra work. Global graph colouring alone cannot reduce the number of distinct overlapping contributors at a sample.
- [ ] Try a conservative conflict graph **within crowded tiles**. Connect two instances if their expanded rectangles or conservative coverage masks may overlap. Greedily assign the same layer only to mutually disjoint instances. Treat uncertain coverage as a conflict. Recompute on changes to pose, camera, size or effects.
- [ ] A shared layer can no longer infer the cloud from the layer number. Retain an unambiguous owner per winning sample, for example a 32-bit ID into view-wide point ranges. Check representable limits and include any extra lookup or storage cost. Keep the ungrouped tile path as a fallback.
- [ ] Compare view-wide grouping only if it reduces hardware passes or simplifies an atlas. Sequential reuse is a control for consistently depth-ordered clouds. Intersections still require independent depth ordering per sample.

## Stage 5 — Verify correctness and cost

### 5A — Correctness

- [x] Check the [Stage 2 reference](#stage-2--establish-the-overlap-reference) against the retained hardware path. Compare dense and tiled winners, packed samples and resolved pixels. Use region dispatch for single characters and masked dispatch with a guarded blend for grids.
- [x] Exercise grazing overlaps, expanding outlines and depth ties on an odd viewport. Reverse page order and check the compacted control. Verify that a second translucent cloud contributes through the first.
- [x] Check rapid motion, camera cuts, resize, repeated model instances and slot reuse. Distinguish per-sample checks from resolved image checks.
- [x] Compare approved capture hashes on Vulkan and DX12. Record the scope and any gaps before starting timings.

#### 5A results

Based on `c1b8478` with [test-only changes](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/correctness.rs). The renderer is unchanged. Formatting, strict all-target plugin Clippy and `cargo test --locked --release -p bevy_voxel_anim --lib` passed (109 passed, 69 ignored by the default run). Release test executable SHA-256 `8035DB6F94C59EE3B12BCD812D2D91BD10998106E5A9ABFE1CCF0A556745488D`.

| Supervised case | Evidence on Vulkan and DX12 |
| --- | --- |
| `grazing` · 513 × 387 | Two half-transparent arms at equal depth retained their original colour order after page reversal. The centre samples contained 50% front colour, 25% rear colour and 75% combined alpha. Expanding the outlines through offsets 0.1, 0.2 and 0.35 gave **0, 2 and 4 shared samples** at the centre pixel on both APIs. |
| `single,1080,region,check`, `full,1080,masked,check` and `partial,1080,masked,check` | Hardware and compacted controls matched dense winners, packed samples and resolved pixels. Including Vulkan’s `single,256,region,check`, all **14 files** matched the approved same-backend hashes byte for byte. References came from `parity-1080-89aa7fa` and `parity-small-b197176`. |
| `masked,resize,overlap,8` | Two instances of the same cowboy crossed, changed outline width and opacity, and underwent near-camera cuts and slot replacement. Each API checked 20 + 18 + 18 poses across 513 × 387 → 1080p → 513 × 387. All 112 pose checks matched dense winners and packed samples before blending, including sparse replay after dense recovery. |

The arm test checks the [Stage 2 blend rule](#stage-2--establish-the-overlap-reference) independently at the centre and compares the entire image to the dense hardware control for all four poses. The moving case does not read back resolved images. Retain [3E.5G](#3e5g--per-view-winner-budgets) as the 4K moving evidence. No new 4K runs, timing claims or interactive checks in 5A.

Run the cases individually with `tools/gpu-benchmark/supervise.py`, `RWR_CAMERA_HDR=1` and the 3E.5G guards. Use `correctness::grazing_outlines_and_ties`, `controls::surface_controls` and `motion::continuous::resize::resize_parity` under `render::surface::tests::overlap::visible::review::sparse_trial`. All 11 processes recovered after 512 completed updates with zero timeouts. Peak whole-board usage reached 2,753 MiB. Local logs and comparisons use `correctness-c1b8478` under `target/gpu-benchmark/` and `experiments/gpu-benchmark/` respectively.

### 5B — Performance

- [x] Audit existing evidence before rerunning tests. All 24 [3E.5E](#3e5e--hardware-visibility) hardware timing logs passed the recovery, sample and allocation checks. They retained unused visibility scratch. [3E.5F](#3e5f--adopt-hardware-winner-draws) removed it but only profiled two workloads for allocation savings. Reuse the earlier hardware runs as controls. The two capture hashes for each scene and backend matched in 5A at 1080p and 3E.5F at 4K.
- [x] Collect the missing complete series without visibility scratch. Require identical layouts, dispatch bounds, tile counts and pool sizes against the controls.

- [x] Compare single, full and partial views at 1080p and 4K with identical inputs and grouping disabled. Reuse comparable evidence from Stage 3 and identify missing comparisons before scheduling runs.
- [x] Record allocated and occupied bytes, peak overlap, directory and bin costs, clears, dispatches, synchronisation, per-pass time and frame-time variation. Separate GPU timings from end-to-end cost and correctness readback.

#### 5B results

**Accepted.** Keep A for single characters and B2 for grids through integration. On the 4K partial grid, scanning took 2.50 ms on Vulkan and 2.81 ms on DX12. This is the largest measured cost on both APIs. The 78 nearby characters touched 21,484 candidate bins versus 10,074 for the full grid of 266. Their blend rectangle also spanned the entire viewport. No partial-grid winner tile held more than one cloud. Grouping disjoint clouds would leave this work unchanged.

**Reproduction · `a6584fb`.** Use the [5A release executable](#5a-results) on the RTX 5070 Ti, driver 617.42, linear HDR camera, 4× MSAA and frozen poses. Run [`controls::surface_controls`](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/controls.rs) with the [GPU supervisor](../../../tools/gpu-benchmark/supervise.py), `RWR_CAMERA_HDR=1`, `--peak-mib 6144 --resize-mib 3072 --reserve-mib 2048`. Logs and exact child commands are under `target/gpu-benchmark/performance-a6584fb/<backend>/<case>/`. Compare against the matching `hardware-region` and `hardware-masked` runs in `hardware-84d1f1d`.

- Run Vulkan then DX12. At each resolution use `single,1080,region,gpu`, `full,1080,masked,gpu` and `partial,1080,masked,gpu` with separate `serial` runs. Replace `1080` with `4k` after passing `full,4k-pilot,masked,gpu`. Alternate GPU-first and serial-first by scene, resolution and backend. Exclude the two short pilots from timings.
- All 26 processes recovered after 4,888 completed updates with zero timeouts. Peak whole-board use was 3,526 MiB, maximum rise 1,761 MiB and maximum final reading 1 MiB above idle. The wgpu allocator stayed stable across each timing interval. Layouts, blend bounds, pools, region dispatches and bin counts matched the earlier controls.
- Each regular run warmed up for 60 updates and collected 120 samples. Each GPU profile returned 120 fresh timestamps. Serial latency covers an offscreen update with one frame in flight and a completion wait. Calibration, capture comparisons and supervisor file I/O sit outside the timing windows. These results describe fixed scenes. Moving pool retries and interactive FPS need separate measurements.

**Time in milliseconds.** Per-pass columns show GPU medians. The GPU total sums measured passes within each frame, including the opaque camera pass, before computing percentiles. Serial p50 and p95 come from independent processes. The last column shows total wgpu allocation at the GPU profile boundaries in MiB.

| View | API | Raster | Gather | Scan | Blend + resolve | GPU p50 / p95 | Serial p50 / p95 | MiB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1080p single | Vulkan | 0.035 | 0.033 | 0.035 | 0.041 | 0.146 / 0.148 | 0.972 / 1.346 | 321.63 |
| 1080p single | DX12 | 0.037 | 0.030 | 0.038 | 0.059 | 0.165 / 0.167 | 1.227 / 1.731 | 330.38 |
| 1080p full | Vulkan | 0.477 | 0.062 | 0.100 | 0.060 | 0.701 / 0.707 | 2.028 / 2.595 | 348.34 |
| 1080p full | DX12 | 0.476 | 0.057 | 0.146 | 0.068 | 0.748 / 0.753 | 2.253 / 2.888 | 360.00 |
| 1080p partial | Vulkan | 0.293 | 0.119 | 0.682 | 0.136 | 1.232 / 1.609 | 2.413 / 3.054 | 370.18 |
| 1080p partial | DX12 | 0.288 | 0.141 | 0.772 | 0.283 | 1.484 / 1.860 | 2.998 / 3.563 | 385.12 |
| 4K single | Vulkan | 0.071 | 0.099 | 0.286 | 0.172 | 0.631 / 0.801 | 1.645 / 2.149 | 1,130.61 |
| 4K single | DX12 | 0.083 | 0.096 | 0.429 | 0.179 | 0.787 / 0.976 | 2.069 / 2.795 | 1,141.62 |
| 4K full | Vulkan | 0.939 | 0.160 | 1.165 | 0.300 | 2.565 / 3.280 | 4.329 / 4.879 | 1,178.69 |
| 4K full | DX12 | 0.937 | 0.185 | 1.309 | 0.670 | 3.103 / 3.998 | 5.004 / 5.720 | 1,189.56 |
| 4K partial | Vulkan | 0.763 | 0.470 | 2.500 | 0.524 | 4.259 / 5.237 | 6.098 / 6.673 | 1,257.88 |
| 4K partial | DX12 | 0.716 | 0.569 | 2.807 | 1.367 | 5.477 / 6.571 | 7.692 / 8.438 | 1,268.75 |

The 4K partial grid measured 4.262 / 5.468 ms on the earlier Vulkan / DX12 hardware paths. These medians agree within 0.01 ms. Removing unused visibility scratch reduced wgpu allocation across the six 4K profiles by 126.56–126.69 MiB and across 1080p by 28.50–31.81 MiB. Treat the memory change as the benefit. One round per workload across separate sessions cannot establish a speedup.

**Storage and dispatch.** Occupied and reserved figures count whole winner tiles at 64 bytes per pixel, including unused lanes inside a tile. Frozen runs reserve 10% spare tiles. Savings compare reserved payload plus the winner directory against the same dense rectangles. The independent compositor bins and full-view attachments are outside that comparison. The two peaks count clouds per occupied winner tile and candidate rectangles per 16 × 16 compositor bin respectively.

| View | Occupied / reserved MiB | Dense MiB | Directory KiB | Saved | Peak tile / bin | Bins incl. list KiB | Scan workgroups |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1080p single | 7.68 / 8.45 | 15.08 | 15.4 | 43.9% | 1 / — | — | 15,756 |
| 1080p full | 17.49 / 19.24 | 30.33 | 138.5 | 36.1% | 2 / 3 | 56.4 | 47,520 |
| 1080p partial | 37.41 / 41.15 | 76.95 | 85.3 | 46.4% | 1 / 2 | 79.8 | 97,808 |
| 4K single | 29.30 / 32.23 | 59.79 | 60.8 | 46.0% | 1 / — | — | 62,216 |
| 4K full | 58.27 / 64.10 | 112.14 | 486.1 | 42.4% | 2 / 2 | 205.6 | 161,184 |
| 4K partial | 130.43 / 143.47 | 301.26 | 316.8 | 52.3% | 1 / 1 | 294.4 | 343,744 |

- A scans one rounded region. B2 uses four 8 × 8 quadrants per listed bin and four sample lanes in one dispatch. CPU bin construction and upload were charged each frame. At 1080p median build costs ranged from 16.5 to 20.2 µs and upload from 7.3 to 11.4 µs. At 4K they ranged from 51.6 to 72.8 µs and 14.8 to 22.9 µs respectively.
- [Raster and gather](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.rs) alternate for each page, two pages on full and one elsewhere. Raster includes clearing owner and depth. Gather resets the 4-byte reservation counter once, then overwrites candidate entries. Composition waits for all pages and the blend consumes that output on the same command encoder. Neither path clears the packed output. Both keep a full-size output and owner/depth pair, each 63.28 MiB at 1080p or 253.13 MiB at 4K. See [3E.5D](#3e5d-results) for the separate clear and resolve controls.

### 5C — Integration

- [x] Check opaque scene depth with a sloping mesh in front of, between and behind two fading clouds. Reverse the camera.
- [x] Repeat with ordinary Bevy transparency. Check the [overlapping transparency requirements](plan_00025_compute_rasterisation.md#94--investigate-overlapping-transparency) and document ordering limits.
- [x] Record maximum supported overlap, behaviour on overflow and recovery. Verify that exhausting a view budget never silently drops a contributor.

#### 5C results

**Mesh ordering.** On Vulkan and DX12 the [intersection test](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration.rs) places two 50% opaque arms along the camera axis over green. An unlit black rectangle tilted 80° crosses the arms. Sample the centre row at x = 102, 128 and 154 in a 256 × 256 image. These points put the mesh in front of both arms, between them and behind both. Reverse the camera to swap the nearer arm. Dense, tiled and compacted results agree on each backend.

| Mesh | Front | Between | Behind |
| --- | --- | --- | --- |
| Opaque, +Z camera | Black | Red only | Red over blue |
| Opaque, −Z camera | Black | Blue only | Blue over red |
| 50% blend, +Z | Incorrect · both arms in front | Incorrect · both arms in front | Correct · both arms in front |
| 50% blend, −Z | Incorrect · both arms in front | Incorrect · both arms in front | Correct · both arms in front |

All 12 opaque probes passed. **Ordinary transparent meshes only ordered correctly at 4 of 12 probes.** The +Z blend returned sRGB (188, 99, 137) at all three locations. The −Z blend returned (137, 99, 188). The test accepts the known background-only result or the correct per-sample order and logs which occurred. Passing this diagnostic does not qualify mixed transparency.

The [trial](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review.rs) runs after Bevy’s main pass. Opaque scene depth rejects hidden winners. An ordinary blended mesh has already contributed to scene colour without supplying a sortable depth layer. Moving the entire overlay before transparent drawing would reverse the error. Correct intersections require a shared per-sample ordering solution, as proposed in [Plan 25](plan_00025_compute_rasterisation.md#94--investigate-overlapping-transparency).

**Overlap limits.** There is no fixed layer count per sample. The [stack test](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/overlap.rs) verified **32 coincident instances** of the same arm at 256 × 256. This is the deepest stack tested. All four centre samples matched the independent opacity formula `1 − (31/32)^32` at 0.6379447 in full precision. Dropping one contribution would yield 0.6262655.

The first DX12 run stopped on an exact binary16 assertion. Its process recovered. The revised test compares every packed channel with the [existing binary16 check](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/output.rs) against dense float32 and separately checks the centre formula within 0.000001. Vulkan stored 0.6381836 and DX12 stored 0.6376953. These are the representable neighbours bracketing the same full-precision result. No renderer change was necessary.

The [budget tests](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/limits.rs) check the boundaries for 4 × 4 and 8 × 8 tiles. Each fully covered pixel costs 64 bytes of winners across four samples. These worst-case counts assume sufficient device limits and every rectangle covering the entire screen. Smaller or sparsely occupied regions can fit more instances.

| View | Dense MiB per full layer | Complete layers in 256 MiB sparse budget including directory | Complete layers in one 512 MiB dense retry |
| --- | ---: | ---: | ---: |
| 1920 × 1080 | 126.56 | 2 | 4 |
| 3840 × 2160 | 506.25 | 0 | 1 |

**Overflow and recovery.** Both APIs started with one available tile. The 513 × 513 close-up needed 135,200 tiles and the 32 rectangles required 514.00 MiB for a dense retry. The [moving trial](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion.rs) discarded the incomplete private capture, rejected the retry before allocating it and returned no image. Returning to 256 × 256 and forcing another one-slot miss needed 7,808 tiles. The complete 34.78 MiB dense retry matched the next sparse image byte for byte. This protects the offscreen caller. An interactive renderer still needs an explicit fallback when both budgets fail.

**Verification · `8d9a822` plus test fixtures.** Formatting, strict plugin Clippy and 110 default release tests passed. Use the [5A supervisor settings](#5a-results) with `--peak-mib 5120 --resize-mib 4608 --reserve-mib 2048`. Run `integration::intersecting_mesh` with `wall-opaque` and `wall-blend`, `motion::overlap::stacked_clouds` with `stacked`, and the 5A `grazing` regression. Release test executable SHA-256 `C8C0E2C60EF447096D17DC6986206D3FDC0FFB969C1074ACACF2B78151C85A59`. Use the `-v2` results under `target/gpu-benchmark/integration-8d9a822/<backend>/`. All eight final processes recovered after 360 completed updates with zero timeouts. Peak sampled board use was 2,339 MiB. Earlier attempts are excluded.

### 5D — Review

- [x] Summarise correctness, costs and remaining integration risks. Recommend what to carry into [Plan 18](plan_00018_voxel_rendering.md#7c7d--verify-high-and-measure-cost) and what to defer.

**Checkpoint B signed off · `624e67d`.** Retain direct hardware winner draws, sparse independent storage, A for single characters, B2 for grids, 4× MSAA and 32-bit ownership. Keep the allocation policy inside the renderer. These are the experimental references for Plan 18. No viewer defaults change.

[5A](#5a-results) matched 14 files and 112 moving poses. [5B](#5b-results) saved 36–52% of winner storage, with the partial-grid scan still the largest cost. [5C](#5c-results) verified 32 overlapping instances, opaque blocking and complete-frame rejection, but ordinary transparent meshes ordered correctly at only four of 12 probes. Defer mixed ordering to [Plan 37](plan_00037_unified_transparency.md). Bring the compact winner prototype forward so its measured costs can inform Checkpoint C.

## Stage 6 — Resolution-aware winner budgets

**Question.** Can a screen filled with overlapping clouds stay on the normal sparse path? The [5C limits](#5c-results) leave little room at 4K. Keep the 256 MiB normal and 512 MiB retry policy as the control. Keep A and B2 fixed. Compare the policies at the same winner stride, then compare strides under the same policy.

**Work order after 6B.** Keep stage numbers stable for existing links. Prototype the smaller record before qualifying larger allocations.

1. **[7A · Layout and decode](#7a--layout-and-decode) complete on CPU.** Establish the 8-byte contract and CPU sizing alongside the 16-byte control.
2. **[6C · Recovery](#6c--recovery).** Bound verification memory and replay for both strides.
3. **[7B · Order](#7b--order).** Verify exact composition on small fixtures before scaling up.
4. **[6D · Compare](#6d--compare) → Checkpoint C.** Choose provisional limits from matched workloads. Reuse these measurements in [7C](#7c--compare) and decide on the format at Checkpoint D.

| Physical viewport | Normal ceiling including directory | One temporary dense retry | Complete 16-byte winner layers, normal / retry |
| --- | ---: | ---: | ---: |
| 1280 × 720 | 256 MiB | 512 MiB | 4 / 9 |
| 1920 × 1080 | 256 MiB | 512 MiB | 2 / 4 |
| 2560 × 1440 | 512 MiB | 1 GiB | 2 / 4 |
| 3840 × 2160 | 1 GiB | 2 GiB | 2 / 4 |

These are proposed ceilings. Allocate on demand. Counts assume 4× MSAA, complete aligned layers, sufficient device limits and no spare slots. At 4K two full layers already need 1,012.5 MiB before the directory. Cap the growth margin before sacrificing required slots. Even a 2 GiB binding may be unavailable. A ceiling alone cannot fix an opening miss when projected rectangles exceed the recovery budget.

### 6A — Admission

- [x] Select by physical pixel count, using the next listed tier for intermediate sizes. Treat portrait and landscape equally. Cap larger views at the 4K tier for the trial. Check odd sizes, zero-sized views, threshold crossings, padded edge tiles, both tile sizes and checked byte arithmetic. Use the tighter of policy, binding, buffer and addressing limits for each allocation.
- [x] Keep the fixed control reproducible. Check that a higher ceiling does not trigger eager allocation and that a resize recomputes the limit without resetting the existing view.
- [x] Verify the normal and retry boundaries without allocating large GPU buffers.

**6A results · `624e67d` plus trial changes.** The [view pool](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion.rs) recomputes its ceiling on every plan. The [resize trial](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous/resize.rs) opts in with `tiered4k` for single, full and partial scenes. Existing `resize` and `resize4k` cases retain the fixed policy. A new 4K view still requests one tile. No production changes.

The [CPU tests](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/limits.rs) verified the table for both tile sizes, including the first layer beyond each ceiling. At 4K the fixed policy holds zero complete layers normally and one on retry. The new tier holds two and four respectively where device limits permit. Two normal layers fit with the directory for both layers and a reduced growth margin. A one-byte buffer or binding shortfall prevents the dense retry and rounds sparse capacity down to a whole tile.

**Guard review before 6D.** The conservative moving 4K verification estimate rose from 4,121 to 9,497 MiB for one view. It includes retained winners, a dense retry, owner copy and staging. This is a sizing calculation only. Recalculate peak and resize overlap, including the previous view and driver headroom, before running `tiered4k`. The old 4,608 MiB resize guard does not cover this estimate. Follow [6C](#6c--recovery) before changing guards or running larger cases.

`cargo fmt --all --check`, `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings` and `cargo test --locked --release -p bevy_voxel_anim --lib` passed with 114 tests and 71 ignored. The original filter covered 13 admission tests. After [Plan 42 Stage 3V](plan_00042_renderer_research_cleanup.md#stage-3v--motion-admission-and-retry-limits), append `visibility::admission::limits -- --nocapture` to run the current suite and print its estimates. No GPU trials ran.

### 6B — Shared budget

- [x] Add one configurable winner cap and one total admission limit shared by the trial views in a render world. Count retained winners, live directories and dense retries.
- [x] Charge the atlas, packed outputs, camera, bins and any [mesh fragments](plan_00037_unified_transparency.md#stage-3--merge-by-sample) separately. Count reused storage once and keep pending releases charged until GPU completion.
- [x] Test overlapping cameras, exact limits, failed replacement, resize and shrinking with the [basic hybrid](#3e4-decision).

**6B implementation · `3559b0f` plus trial changes.** The [shared budget](../../../crates/bevy_voxel_anim/src/render/test_support/admission.rs) lives in the test render world. Set both byte limits with `SharedBudget::new` before creating trial views. These provisional defaults are for evaluation at Checkpoint C.

| Limit | Trial default | What counts |
| --- | ---: | --- |
| Winners across all views | 3 GiB | Live sparse directories and winners, retained buffers, replacements and dense retries or references. Allows one maximum pool alongside a maximum retry, subject to the total. |
| Total modelled allocations | 4.5 GiB | Winners plus camera targets, packed outputs, one atlas per scratch set, rectangle and gather tables, conservative candidate bins, and workload-specific staging. Future mesh producers can reserve auxiliary bytes against this limit. |

Admission checks both limits before allocating winners. A refused replacement leaves the old buffer available. Only an idle, identically sized buffer in the same account can be reused. Each frame pays for its own directory. The trial holds reservations through its existing serial GPU waits and releases them with the last owner. A future asynchronous renderer must retain those reservations until the corresponding submission completes.

The 4K four-layer CPU case models about 3,480 MiB during timing and 5,505 MiB with a full winner readback. The second path exceeds the provisional total even though the winners fit. These figures describe the trial allocations only. Keep the [6A supervisor estimate](#6a--admission) separate for remaps, verification copies, replacement overlap and other process costs. Neither limit guarantees physical VRAM availability.

**Verification.** Six CPU tests for [trial layouts](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/shared/tests.rs) and [shared accounting](../../../crates/bevy_voxel_anim/src/render/test_support/admission/tests.rs) cover concurrent camera reservations, pending releases, reuse, 60-frame hybrid shrink and regrowth, exact limits, overflow and readback pressure. `cargo fmt --all --check`, `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings` and `cargo test --locked --release -p bevy_voxel_anim --lib` passed with 120 tests and 71 ignored. No GPU runs or viewer changes. Simultaneous camera lifetimes were simulated on the CPU.

### 6C — Recovery

#### 6C.1 — Bound verification memory

The [original sizing model](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/limits.rs) sums maximum capacities. At 4K the 2,329 MiB base is unchanged. Moving from 256 to 1,024 MiB retained and from 512 to 2,048 MiB for each of three allowances (retry, owner copy, staging) adds 5,376 MiB. **9,497 MiB is a conservative verification estimate.** The [earlier moving 4K partial grid](#3e5g--per-view-winner-budgets) reserved 143.78 MiB of sparse storage including the directory and used one 301.26 MiB retry.

- [x] Trace allocation and release by phase. For timing, screenshot and parity runs separately, compute the maximum sum of simultaneously live bytes across gather, readback, composition, retry, dense reference and resize. Count shared allocations once. Include old views and queued work until completion. Identify which paths actually copy owners. Keep remaps, driver headroom and the supervisor reserve visible.
- [x] Stream verification through one reusable **64 MiB** staging buffer. Keep double buffering deferred unless mapping stalls justify it. Read aligned ranges before sorting can overwrite owners. Check the final short range, empty lanes, boundary mismatches and map failures. Compare against whole-buffer results on small cases. Hash equivalent decoded samples in stable order across layouts and retain image hashes separately. Avoid a second full-size GPU or host copy. Keep verification outside timings.
- [x] Cross-check the [shared account](#6b--shared-budget) against the phase estimates and observed small-case peaks. Model both strides, replacement overlap and concurrent cameras. Recalculate supervisor peak and resize guards before increasing resolution. Pause on unexplained excess or failed recovery.

#### 6C.1 results

**21 December 2026 · `005da2e` plus test changes.** The [reader](../../../crates/bevy_voxel_anim/src/render/surface/tests/readback/chunks.rs) reuses one 64 MiB staging allocation across moving poses, directories, winners and packed overlays. A 2 GiB source takes 32 serial transfers and saves 1,984 MiB of staging. Total transfer bytes still depend on the case. Wait for each map, consume only the valid range and unmap before reuse. A missing or failed map fails verification. Release the reader before timed playback. The viewer is unchanged.

The [comparison](../../../crates/bevy_voxel_anim/src/render/surface/tests/readback/stream.rs) reads owners before sorting replaces them with links. It hashes decoded 4 × 4 blocks in draw and screen order, keeping all four MSAA lanes and ignoring undefined payload only at empty depth. CPU storage includes a four-row band, block digests, masks and the directory. It scales with occupied area. BLAKE3 is a test dependency. Log the packed overlay hash separately. The fixed screenshot fixture still needs a GPU owner snapshot and full CPU arrays for file and pixel checks. Its staging is capped too. The tiny 7A fixture still expands the compact records on the GPU.

**[Phase estimates](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/limits/phases.rs) in MiB, rounded up.** These are conservative per-view envelopes. They include a worst-case 570.72 MiB for vanilla remaps and 16 MiB for miscellaneous allocations. Driver headroom and the supervisor reserve are separate.

| View | Serial timing | Moving screenshot | Moving parity | Frozen control |
| --- | ---: | ---: | ---: | ---: |
| 513 × 387 | 1,134 | 1,129 | 1,454 | 1,705 |
| 1920 × 1080 | 1,463 | 1,408 | 1,783 | 1,984 |
| 2560 × 1440 | 2,258 | 2,160 | 2,834 | 2,273 |
| 3840 × 2160 | 4,091 | 3,871 | **5,179** | 3,100 |

- Charge both old and new pools at replacement. A failed gather finishes and releases scratch before retry. An accepted pool can remain through the dense reference. Candidate bins and the independent full scan have different lifetimes. The serial path waits before releasing submitted work. At resize the old camera stays charged until replacement completes.
- The moving 4K maximum falls from 9,497 to 5,179 MiB. At unchanged byte caps both strides have the same ceiling. Holding coverage fixed at two retained and four reference layers gives 5,144 MiB for 16-byte winners and 3,625 MiB for 8-byte winners, before directory padding. The shared account admits either case alone. With another 4K camera charged it refuses the larger one. Device binding limits still apply.
- For a future supervised tiered 4K resize pilot, propose **6,144 MiB peak + 5,376 MiB resize + 2,048 MiB free reserve**. This gives over 768 MiB of application and driver margin and conservatively keeps one entire old view through retirement. Check actual idle usage against both supervisor limits first. Keep the live 3,072 MiB winner and 4,608 MiB aggregate caps. No larger allocation or 4K run was authorised by this calculation.

**Checks.** `cargo fmt --all --check`, `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings` and `cargo test --locked --release -p bevy_voxel_anim --lib` passed, with 130 passed and 72 ignored in the default test run. CPU checks included short tails, failed maps, owner changes on both sides of a split, empty payloads, clipped and reversed physical tiles, duplicate slots, both strides and concurrent cameras.

**Vulkan smoke checks.** Run the [serial supervisor command](#3d2-paired-timings) with `RWR_CAMERA_HDR=1`, `RWR_DIR` set to the installation, `RWR_SURFACE_GPU` unset and the test suffix `sparse_trial::motion::continuous::moving_overlap`. Use 3,072 MiB peak, 2,048 MiB reserve and the resize allowances below. Release executable SHA-256 `55B48E80BBFDCB07C62557A1E125BE11A06A92D1D064734C86B446F7988ACC75`. Logs and per-pose hashes are under `target/gpu-benchmark/readback-005da2e/vulkan/`.

| Case | Resize MiB | Retries | Max account at readback MiB | Max allocator at readback MiB | Board idle → sampled peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| `overlap,513,387,8` | 256 | 5 | 124.06 | 172.51 | 1,809 → 2,034 |
| `overlap,1920,1080,8` | 2,048 | 6 | 675.71 | 688.30 | 1,813 → 2,545 |

Both processes recovered. All 40 poses matched their dense winner and packed overlay controls, including the empty cut, transparent winners and tied depths. At 1080p a 126.56 MiB dense source used a full 64 MiB transfer and a short tail. At both maxima the shared account matched the live winner bytes plus 184 bytes per pixel, the reader and one draw's 100 bytes of tables and counter. The allocator and whole-board readings cover different scopes. These checks used the existing 16-byte path and fixed ceilings. DX12, compact GPU decode, tiered 4K and timing comparisons remain unverified here.

**Review before 6C.2.** Retain the 64 MiB reader. Use the existing fixed ceilings and supervised small cases for recovery. Keep the proposed tiered 4K guards for review before 6D.

#### 6C.2 — Prefer a bounded sparse replay

- [x] Force cold starts, rapid zoom and refused growth. After tile overflow, freeze the pose, camera and bindings. Validate the demand counter and size one sparse replay from occupied tiles, directory and actual stride. Drop optional growth margin first. Recheck device, per-view and aggregate limits including pending releases.
- [x] Allow **one retry per pose**. Prefer sparse replay. If it cannot be admitted, allow a dense retry only if it fits independently and no retry has run. Keep dense-first and explicit rejection as controls. Never present a partial frame. Define a visible interactive fallback and an actionable export error. Verify recovery on the next admissible frame.

**[Recovery policy](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/recovery.rs).** The GPU counts every occupied tile, including reservations beyond capacity. Hold the same extraction for continuous checks and keep the screenshot fixtures paused. After a completed miss, discard the private result and release its leases. Try the requested growth, then the exact tile count under the normal ceiling. Include the directory and use four samples per pixel at the selected stride. A rejected allocation proposal costs no GPU retry. Only if sparse cannot fit, consider the independently admitted temporary dense buffer. Never submit a third gather, even when replay demand changes.

**Failure contract.** A failed map, impossible count, changed replay demand or unaffordable frame must never publish a partial image. Preserve the previous request so the next pose can recover. The trial returns an error with the required tiles, dimensions and stride when the budgets refuse recovery. At future viewer integration, retain the last complete frame with a visible localised warning and retry the next pose. With no prior image, show a visible unavailable state. Exports should return a non-zero exit code, leave existing files untouched and suggest reducing resolution or visible layers. These are integration requirements. The current change is confined to offscreen trials.

#### 6C.2 results

**21 December 2026 · `08b0293` plus trial changes.** Sparse-first recovery is the offscreen trial default. One-slot openings, rapid camera cuts and refused growth use the same decision for either stride. The [CPU cases](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/recovery/tests.rs) exercised 4 × 4 and 8 × 8 tiles, exact directory and binding limits, pending charges, dense fallback for padded edges, failed counters, a changed replay count and rejection without poisoning the next request. The compact decode fixture now starts with one tile too. Its GPU runs belong to [7B](#7b--order).

**Vulkan · RTX 5070 Ti · 4× MSAA · 16-byte winners.** Used the [6C.1 supervisor settings](#6c1-results) with the original fixed 256 MiB pool and 512 MiB dense recovery limits. Ran `motion::continuous::moving_overlap` twice and `motion::overlap::stacked_clouds` with the [5C guards](#5c-results). All three processes exited successfully and recovered. Logs and exact commands are under `target/gpu-benchmark/replay-08b0293/vulkan/`. Release test executable SHA-256 `9ECF18AF5DAD2AF68367A4520D2EAC926B3EB3DDFEC06877B4F98D535CFDB766`.

| Case | Outcome | Board idle → sampled peak MiB |
| --- | --- | ---: |
| `overlap,513,387,8` | 5 sparse replays. All 20 poses matched the dense reference and both ordered 6C.1 hashes per pose. | 887 → 1,109 |
| `overlap,1920,1080,8` | 6 sparse replays. All 20 poses matched the same checks, including the empty cut. | 887 → 1,877 |
| `stacked` | The 32-cloud close-up failed admission without returning an image. The next 256 × 256 pose recovered 7,808 occupied tiles without resetting the request. Reuse and the dense-only control gave byte-identical images. Explicit rejection returned no image. | 887 → 1,365 |

**Cost to revisit in 6D.** The 1080p opening reserved 6.86 MiB including the directory against 11.70 MiB dense. At step 10 this was 121.40 versus 126.56 MiB. At 513 × 387 the equivalent near cut reserved 13.12 versus 12.12 MiB. Ten percent growth room can outweigh the sparse saving. Compare trimming spare slots when the total would exceed dense bytes against the cost of more frequent regrowth. These are logical allocation sizes. Board peaks include other allocations and the independent reference. No timing, DX12, live rendering or larger-budget qualification claim.

**Checks.** `cargo fmt --all --check`, `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings` and `cargo test --locked --release -p bevy_voxel_anim --lib --quiet` passed with 135 tests and 72 ignored by default. The three supervised cases ran separately. Continue with [7B](#7b--order) before [6D](#6d--compare).

### 6D — Compare

**6D trial design · `a3c76b6` plus offscreen tests.** Use the approved local four with exact overflow and compare against the linked 16-byte control. Both visit the same 16 × 16 screen bins and write every packed sample. Storage tiles are 8 × 8. The compact ordering pass now binds a candidate directory as its eighth storage buffer. Rebuild jobs in draw order and cache both dense and sparse kernels outside the sample window. Compare exact BLAKE3 overlay hashes on the same backend. Log refusals separately and time only complete sequences. Keep the 7B expanded diagnostic out of this trial.

| Policy | Per-view limit | Shared winner / total MiB |
| --- | --- | ---: |
| Fixed | 256 MiB with 512 MiB dense retry | 3,072 / 4,608 |
| Tiered | Resolution-aware per 6A | 3,072 / 4,608 |
| Middle | Resolution-aware | 1,536 / 3,072 |
| Lower | Resolution-aware | 768 / 2,304 |

**Guard review.** Each process tests one workload at one target resolution. Keep 2,048 MiB free and both supervisor stop conditions. Use peak plus resize allowances of 3,072 + 1,024 MiB at 513 × 387, 3,072 + 2,048 MiB at 1080p, 4,096 + 2,048 MiB at 1440p and 6,144 + 3,072 MiB at 4K. The 6C.1 parity estimates cover the peak. In the new resize loop, drain GPU work and drop scratch, both outputs and the reader before changing the camera. Only one previous camera and the retained pool can overlap the replacement. At 4K that is at most 696.1 + 1,024 MiB, plus the 586.8 MiB external allowance and driver margin. Keep the larger 6C.1 resize allowance for overlapping complete views.

- [x] Qualify the 513 × 387 partial grid, two near-camera layers and 32 coincident clouds on Vulkan and DX12. Compare 1080p and 1440p independently and resize the partial grid down to the odd size and back.
- [x] Extend the [5C stack](#5c-results) and [7B](#7b--order) checks with 4K full-screen coverage, a moving partial grid and resize loops on both backends under revised guards. Record skipped cases and reasons. Keep the 16-byte control available.
- [x] Compare fixed and tiered limits within each verified format. Test lower aggregate caps alongside the provisional 3 GiB winner and 4.5 GiB modelled total ceilings. Report matched hashes, accepted frames, retries, peak and retained bytes, allocation churn and serial p50/p95. Separate verification peaks from playback costs.

#### 6D results

**21 December 2026 · `a3c76b6` plus [trial changes](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous/budgets.rs).** All 18 primary processes recovered. The 880 accepted packed overlays agreed within each backend at matching poses, including the controls. Four requests were refused before composition. Both backends rejected the same two 16-byte settings at 4K, fixed and lower, for the two full-screen layers. Neither configuration entered timing for that case. Every other combination passed.

- **Coverage.** The grid ran 12 poses 0.1 s apart with alternating half and full opacity. Each tiered format also went from the target resolution to 513 × 387 and back, preserving its allocation and original pose hash. The full-screen pair occupied all 259,200 storage tiles at 4K. The 32-cloud fixture used the [5C](#5c-results) arm and opacity at 513 × 387. Its projected area is smaller than the screen. This does not qualify 32 full-screen layers.
- **Churn.** Each of 140 complete configurations ran 12 warm-ups then 48 measured updates. Of those, 136 needed only the opening retry and two sparse allocations, including the one-tile start. The remaining four used 60 retries, 60 sparse allocations and 60 temporary dense winners each, with zero retained bytes. These were fixed 16-byte at 1440p and fixed 8-byte at 4K on both backends.
- **Memory.** The biggest modelled account was 2,533.33 MiB in verification and 2,469.33 MiB in playback, both for the 4K shaded pair. The corresponding compact figures were 2,077.70 and 2,013.70 MiB. Whole-board sampled peaks reached 4,287 MiB on Vulkan and 4,237 MiB on DX12, respectively 2,459 and 2,479 MiB above idle for those processes. These include other GPU users. The thresholds bound allocation on demand.

**Tiered results.** Retained winner buffers in MiB exclude the directory. Serial times are p50 / p95 in ms. The timing window includes the Bevy update, demand check, any retry, tile list construction, composition and GPU waits. Hash readback, compilation and resize updates are outside the samples. Limits are the provisional 3,072 / 4,608 MiB for this table.

| Scene | Retained 16 / 8 | Vulkan 16 | Vulkan 8 | DX12 16 | DX12 8 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Small grid | 5.82 / 2.91 | 2.15 / 3.06 | 2.10 / 2.75 | 2.30 / 3.01 | 2.33 / 2.93 |
| Small pair | 27.37 / 13.69 | 1.64 / 2.33 | 1.44 / 2.25 | 1.71 / 2.46 | 1.71 / 2.08 |
| Small stack | 78.93 / 39.46 | 4.78 / 5.79 | 5.15 / 5.86 | 7.07 / 7.84 | 5.44 / 6.31 |
| 1080p grid | 41.15 / 20.57 | 3.74 / 4.31 | 3.84 / 4.58 | 3.76 / 4.56 | 3.65 / 4.31 |
| 1080p pair | 253.13 / 139.22 | 5.73 / 6.42 | 3.63 / 4.21 | 10.36 / 10.88 | 3.14 / 3.92 |
| 1440p grid | 68.91 / 34.46 | 5.02 / 5.61 | 10.92 / 11.55 | 4.86 / 5.48 | 4.74 / 5.39 |
| 1440p pair | 495.00 / 247.50 | 13.48 / 14.32 | 10.99 / 11.48 | 13.20 / 13.84 | 10.03 / 10.73 |
| 4K grid | 143.47 / 71.73 | 13.31 / 14.32 | 12.74 / 13.29 | 13.27 / 13.85 | 12.86 / 13.49 |
| 4K pair | 1,012.50 / 556.88 | 21.85 / 22.71 | 16.66 / 17.29 | 21.95 / 22.37 | 15.34 / 16.10 |

**Pressure cases.** With fixed budgets the 1440p shaded pair replayed 450 MiB densely each update. Vulkan measured 35.75 / 38.19 ms and DX12 37.26 / 38.52 ms. At 4K the compact pair replayed 506.25 MiB each update at 47.36 / 49.48 ms and 43.76 / 44.94 ms respectively. Tiering removed these repeated retries. Where the normal ceiling fits demand but excludes 10% growth, the pool retains exactly the occupied count. That explains why the 4K shaded buffer is less than twice the compact buffer.

**Timing caveat.** The Vulkan 1440p grid repeated at 4.86 / 10.98 and 4.84 / 11.03 ms median for shaded / compact with identical hashes, retained allocations and retries. Investigate in [7C](#7c--compare). Time gather and composition separately, reverse the format order, and check GPU clocks and local sort spill costs before assigning a cause. The fixed run order and wide timing variations even between equal allocations preclude a general format speed claim.

**Reproduce.** Use the [7B supervisor setup](#7b-results) with the guards above, RTX 5070 Ti, 4× MSAA, `game/vanilla`, and test suffix `sparse_trial::motion::continuous::budgets::compare_budgets`. Use `budget,grid,SIZE` and `budget,layers,SIZE` for `small`, `1080`, `1440` and `4k`, plus `budget,stack,small`. Release SHA-256 `41CA15584F944CD925D2AD25030D6DD76029335655AC4F4CC46618B27D9FD307`. Commands, hashes and all per-policy rows are under `target/gpu-benchmark/budget-a3c76b6-a/`. Suffixes `-b` and `-c` hold the Vulkan repeats. Under `-controls` all six 7B full-grid, pair and stack reruns recovered and matched the earlier per-backend decode and overlay hashes. Workspace formatting, strict plugin Clippy and release plugin tests passed (137 passed, 74 ignored by default).

**Checkpoint C approved · 21 December 2026.** Carry 6A’s resolution tiers and the middle shared limits of **1,536 MiB winners and 3,072 MiB total** into [7C](#7c--compare). These were the smallest tested caps that admitted both formats across this single-view matrix. The lower 768 / 2,304 MiB caps fit compact alone. A shared cap can restrict the nominal 2 GiB dense retry. No concurrent camera or four-full-layer GPU workload was qualified here. Keep the provisional high caps available as a control and defer production defaults until Checkpoint D.

The original resize loops used the higher tiered control. The [7C rerun](#7c-attachment-reuse-and-resize-results) verifies both formats at the approved middle caps.

## Stage 7 — Compact winner records

**Priority · 7A brought forward ahead of 6C.** Halve the independent winner payload while retaining 32-bit depth and ownership. This is separate from the existing 8-byte packed RGBA compositor output. A single full layer would fall from 126.56 to 63.28 MiB at 1080p and from 506.25 to 253.13 MiB at 4K, before directories and sorting scratch.

| Per-sample storage | Current | Candidate |
| --- | --- | --- |
| Winner | Depth, packed colour, float alpha, owner reused as next link | Depth and original point/layer owner |
| Cloud identity | Instance rectangle and tile directory | Same implicit instance, with a valid lookup into the correct point page |
| Shading | Gather before sorting | Reconstruct at composition from point, pose, character and effect inputs |

### 7A — Layout and decode

- [x] Define the compact record as a 32-bit depth and a 32-bit point/layer owner. Preserve negative depth for empty lanes and zero as valid reverse Z. Trace the cloud instance and point page needed to recover each sample. Keep the source point format, 4× MSAA and packed compositor output unchanged.
- [x] Parameterise layout, directory addressing, allocation, admission, retry and readback calculations by winner stride. Test both strides at identical resolutions and device limits, including checked offsets and partially filled edge tiles. At equal slot count only the winner payload halves. At equal byte caps a larger pool can consume the same memory.
- [x] Prototype decoding in the [trial shader](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.wgsl). Keep empty lanes, unbiased posed centres for fades, biased outline depth for ordering, exact opacity endpoints and bone colouring. Check binding limits and reconstruct from the original draw and point page. Verify runtime parity in [7B](#7b--order).

**Prototype scope · based on `0d444ad`.** The [trial](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/compact.rs) stores hardware depth and original owner in eight bytes. Dense offsets count samples and the sparse directory counts tiles, so both retain their original indices. The 4 × 4 and 8 × 8 tiles now need 512 B and 2 KiB respectively, down from 1 KiB and 4 KiB. Two complete 4K layers need 506.25 MiB before directory and auxiliary storage, which fits the fixed 512 MiB dense retry on a capable device.

The [gather jobs](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/gather.rs) freeze one extraction. After atlas reuse, group jobs again by point buffer. Resolve the original instance’s point offset and current pooled centre range independently. The shader retains biased hardware depth, uses posed centre Y for the sweep and preserves the opaque endpoint. Both trial formats use the billboard palette for bone colours. Compact gather skips point and centre bindings. Decode reads the point for a nonempty winner and the posed centre for an active sweep. This is a source-level count. Measure GPU traffic and any repeated skinning later with Plan 25.

The [256 × 256 diagnostic](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous/decode.rs) expands winners into a separate 16-byte comparison buffer. Charge the expansion, readback and second job table to verification. It needs six storage bindings in the decoder and binding index 13. Keep this diagnostic out of timing and larger targets. The reference compositor still takes shaded records. [7B](#7b-results) reads compact input in a separate pass.

**Verification.** `cargo fmt --all --check`, `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings` and `cargo test --locked --release -p bevy_voxel_anim --lib` passed with 125 tests and 72 ignored. Naga 30.0.2, already in the lockfile, is now a direct test dependency. It parsed and validated the WGSL and checked entry point bindings and struct strides. CPU tests cover local owner decoding, equal slots and equal byte caps, odd edges, maximum offsets, retry and admission. No GPU trial ran. These checks establish capacity and shader validity only.

### 7B — Order

- [x] The current sort overwrites the owner with a link. Keep the owner intact. Start with direct zero/one/two contributor paths and an exact repeated selection by depth and stable ID for larger overlaps. Compare a small local sort with overflow to that reference, then separate links only if needed. Charge all indices, alignment, spills, page lookups and scratch against savings. Never discard a farther translucent contributor.
- [x] After [6C](#6c--recovery), run the supervised `motion::continuous::decode::compact_winner_parity` cases `decode,single` and `decode,full` on Vulkan and DX12.
- [x] Exercise palette colours, fade endpoints, slot reuse and mixed point pages. Then check small overlapping fixtures against the 16-byte reference before 6D. Compare decoded samples and output for transparent front winners, outline ties, mixed pages and slot reuse. Record any binding or sorting blocker before expanding the GPU matrix.

#### 7B results

**Ordering · based on `ee56273`.** The [compact shader](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/compact_order.wgsl) reads winners without changing them. Each sample rejects surfaces behind opaque scene depth. Blend back to front by increasing reverse Z and then original draw index. Both variants handle zero, one and two contributors directly. The exact variant repeatedly selects the next key from all draws. The second variant insertion-sorts up to four locally, then restarts exact selection on the fifth. A 32-cloud stack retains every layer. Neither variant needs separate links.

**Cost and limits.** The [test pipeline](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/compact/order.rs) keeps the 8-byte stride and the existing directory. It uploads one 64-byte job per draw in original order (17,024 B for 266 draws). A spare word selects the point page. Each contribution looks up its source point and a sweep also reads the posed centre. The local array holds four 12-byte keys in addition to the direct pair. These are logical shader sizes. Driver register allocation, spills and traffic remain unmeasured. Exact selection can scan all draws once per layer. There is no global sort allocation.

The trial requires seven storage bindings, binding index 14 and a complete job table. It binds up to two distinct point buffers. More pages need a different lookup or the 16-byte control. The diagnostic expands winners for comparison only and releases that buffer before either order check. For [6D](#6d--compare) cache pipelines, budget the job upload and keep this full-viewport audit out of playback timings.

**Verification · 21 December 2026.** All ten supervised release processes passed and recovered on the RTX 5070 Ti. Across both backends the 54 decoded sample hashes and 108 packed overlay hashes matched the same backend’s dense 16-byte control. Both kernels left every compact winner buffer byte-identical. Each pose used dense storage and 4 × 4 and 8 × 8 tiles, opening sparse storage with one slot to force bounded replay. The [overlap fixtures](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous/decode/overlap.rs) check for at least one sample covered by the entire stack.

| Case | Coverage | Vulkan overlay | DX12 overlay |
| --- | --- | --- | --- |
| `decode,single` | Sweeping fade | `d3b52fdd0b0c` | `4a954ebcd333` |
| `decode,full` | 266 draws, sweep, zero, one and one float below one | `ad362933ce11` | `5a0b9778945b` |
| `order,pair` | Equal main and outline depths on two pages, then transparent front, slot reuse and bone palette | `2f275348b277` | `2f275348b277` |
| `order,four` | Four shuffled depths, then three | `344cee76c6f9` | `344cee76c6f9` |
| `order,stack` | 32 coincident clouds, each at 1/32 opacity | `20b42ebc495d` | `137a69d178c0` |

These BLAKE3 prefixes identify each case’s opening state. The single and grid decode hashes also matched the earlier decode-only runs under `target/gpu-benchmark/decode-ee56273-b/`. Cross-backend equality remains open. The stack had identical decoded records (`01e7b75ae5b2`) but different final blends, including in the control.

**Corrections during verification.** The frozen scenes lacked the moving fixture’s effect components, so assign explicit fades in draw order. On DX12 the compact grid initially differed at 356 packed samples despite matching decoded records. Handling saturated channels alone left five. Bounding the nonnegative normalised RGB values via their float bits before multiplying by alpha eliminated the remaining differences. The control blend is unchanged.

**Reproduce.** Use the [6C.1 supervisor workflow](#6c1-results) with `RWR_CAMERA_HDR=1`, `RWR_SURFACE_GPU` unset, 4× MSAA and peak/resize/reserve guards of 3,072/256/2,048 MiB. After `sparse_trial::motion::continuous::decode::` use `compact_winner_parity` for `decode` cases and `overlap::compact_order_parity` for `order` cases. Exact commands and results are under `target/gpu-benchmark/order-ee56273-final/{vulkan,dx12}/`. Release test SHA-256 `18CEC09581B6BA8FC87245C5289D479C29EA0C1ED87A97602723D509937EC5A1`. The [6C.2 checks](#6c2-results) passed with 136 release tests and 73 ignored by default.

**Approved for 6D.** Keep the local four with exact overflow as the candidate and repeated selection as a correctness check. Use the shaded control for unsupported page counts. No speed or production adoption decision follows from this comparison.

### 7C — Compare

- [x] Investigate the [1440p Vulkan grid slowdown](#6d-results) first. See the [Vulkan results](#7c-investigation--vulkan-1440p-partial-grid). Keep the middle caps fixed and compare the same 12 poses. Reverse the format order, align GPU clocks with each block and collect GPU timestamps separately. Compare exact selection with the four-entry local sort if the cost follows compact composition.
- [x] Adopt same-size attachment reuse for both winner formats in the comparison harness. Retain fresh allocation as a diagnostic control.
- [x] Complete the grid resize loops at 1080p, 1440p and 4K with the [approved shared limits](#6d-results) on both backends. Keep the higher caps as a control. See [resize results](#7c-attachment-reuse-and-resize-results).
- [x] Hold byte limits constant. Reuse [6D](#6d-results) for capacity, refusal and recovery and the [reused attachments](#7c-attachment-reuse-and-resize-results) for the moving grid. Do not compare fresh-allocation times with retained timings.
- [x] Check the [5A](#5a-results) grazing and [5C](#5c-results) mesh fixtures against the packed overlays for both formats on each backend. Reuse [7B](#7b-results) for mixed pages, transparent front winners, ties and exact overflow.
- [x] Match occupied and allocated slots frame by frame across both formats. Cover single and full views, motion, two full layers and the 32-cloud stack. Check output hashes before timing.
- [x] Report memory, usable layers, traffic estimates and serial timings. Profile gather and composition separately. Distinguish point and centre reads from the repeated skinning proposed in [Plan 25](plan_00025_compute_rasterisation.md#62--preserve-depth-and-transparency-without-stored-centres).

#### 7C investigation · Vulkan 1440p partial grid

**Method.** Use the [order trial](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous/budgets/order.rs) with the [6D guards](#6d--compare) and approved middle caps. Hold animation times, draw order, 8 × 8 storage tiles and 16 × 16 candidate bins constant. Verify packed overlays before timing. Each format runs four blocks, each with 12 warm-ups and 48 samples. Check that no winner allocation or replay occurs during the samples. Reverse just the timed order. Record external graphics and memory clocks against each block’s wall-clock timestamps.

- `order` starts at the target size and verifies only the middle caps. `resized` repeats 6D’s policy checks and resize loops before timing. Those two setups differ in both verification workload and resize history.
- `reuse` repeats the resized setup but retains one same-size 4× MSAA owner and depth pair across the serial comparisons. Release it before resizing. Keep the full allocation charged to the trial while it is live. Use fresh winners for each block.
- In separate profile processes timestamp manual gather and composition directly on their wgpu encoders. Resolve queries after each block. Record elapsed CPU times around the extraction update, scratch preparation, gather and wait, composition and wait, and final cleanup. GPU times lie inside the CPU intervals. Never add them together.

**Finding · `ef65b3c` plus trial changes.** Recreating a 4× MSAA R32Uint owner texture and Depth32Float depth texture every frame caused most of the observed penalty in this fixture. Together these represent 112.5 MiB at 2560 × 1440. Reversing the order after the full 6D setup preserved the slowdown. Reusing the pair removed it in either order. The [live surface path](../../../crates/bevy_animated_pointclouds/src/render/surface.rs) already retains matching attachments per camera. No production change was required.

| Setup and timed order | Shaded 16 B p50 / p95 ms | Compact 8 B p50 / p95 ms |
| --- | ---: | ---: |
| Fresh pair each frame · shaded first | 4.80 / 5.38 | 10.45 / 11.27 |
| Fresh pair each frame · compact first | 4.78 / 5.40 | 10.78 / 11.58 |
| Reuse pair · shaded first | 3.26 / 3.75 | 3.11 / 3.64 |
| Reuse pair · compact first | 3.28 / 3.84 | 3.28 / 3.99 |

Each entry is the median of the four block statistics in one process. In the compact-first fresh-pair run, median block graphics clocks were about 2,805 MHz compact and 2,812 MHz shaded with 14,001 MHz memory for both. Low clocks cannot explain that gap. Clock samples varied between processes. The small differences remaining after reuse are insufficient to rank formats.

| Separate profile · ranges across orders in ms | Prepare | Cleanup | GPU gather | GPU composition |
| --- | ---: | ---: | ---: | ---: |
| Fresh · shaded | 0.37–0.38 | 0.17–0.19 | 0.63 | 1.51 |
| Fresh · compact | 3.51–3.62 | 2.15–2.29 | 0.55 | 1.51 |
| Reuse · shaded | 0.20 | 0.002 | 0.63 | 0.59–0.60 |
| Reuse · compact | 0.20–0.21 | 0.002 | 0.54 | 0.57–0.59 |

Winner allocation counts stayed fixed during every sampled block. The two GPU passes provided no evidence of a compact sorting bottleneck, so the exact-selection comparison and register spill investigation can wait. The driver-level reason for the larger host cost with compact winners remains unknown. Alternating board-memory readings alone cannot establish allocator block sizes.

**Reproduce.** Use the 6D supervisor settings, 4,096 MiB peak, 2,048 MiB resize and 2,048 MiB reserve. Run `sparse_trial::motion::continuous::budgets::order::investigate_order` with `--case resized,forward,1440`, `resized,reverse,1440`, `reuse,forward,1440` and `reuse,reverse,1440`. Unset `RWR_SURFACE_GPU` for wall timings and set it to `1` for separate GPU profiles. Log `nvidia-smi` graphics and memory clocks at 25 ms requested intervals against `window_ms`. Commands and clocks are under `target/gpu-benchmark/order-ef65b3c-1440-{resized,reuse}-{forward,reverse}-{wall,gpu}-a/`. Release test SHA-256 `C4F9373FF31374151EE4619EFF970B8AC8302957D7F3727FCACCEA7DCEB574D1`. The timestamp probe uses the locked wgpu 30 via a development dependency.

All eight matched processes recovered. All 816 verification overlay rows matched `budget-a3c76b6-a/vulkan/grid-1440` including the approved-cap 1440p resize round trips. Hashes were collected outside the timed intervals. Peak sampled board growth was 1,128 MiB. Formatting, strict plugin Clippy and 138 default release tests passed. The following rerun covers the remaining resolutions and DX12.

#### 7C attachment reuse and resize results

**Approved and adopted.** The [comparison harness](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous/budgets.rs) now shares one owner and depth pair across serial shaded and compact trials at a fixed size. Wait for gather and composition before reuse. Charge the pair once against total memory, release it before resizing and allocate for the new extent. The `order` and `resized` probes retain fresh allocation for comparison. Live rendering already reused attachments.

**Verification · `ef65b3c` plus trial changes.** Repeat the [6D supervisor setup](#6d-results) for `budget,grid,SIZE` at all four sizes on Vulkan and DX12. Each larger size went down to 513 × 387 and back for each format at the approved 1,536 MiB winner and 3,072 MiB total caps. All eight processes recovered. All 804 overlay hashes and every budget row matched the corresponding backend and fixture in `budget-a3c76b6-a`. Maximum sampled board growth above idle was 2,018 MiB. Formatting, strict plugin Clippy and 139 default release tests passed.

| Grid | Vulkan 16 / 8 bytes (ms) | DX12 16 / 8 bytes (ms) |
| --- | ---: | ---: |
| 513 × 387 | 1.56 / 1.53 | 1.79 / 1.84 |
| 1080p | 3.03 / 3.10 | 3.27 / 3.35 |
| 1440p | 4.04 / 4.19 | 4.27 / 4.12 |
| 4K | 6.93 / 6.92 | 7.50 / 7.05 |

These are serial medians at the middle caps, one run per fixture. The large Vulkan 1440p split did not recur. Defer format selection until the matched-byte and matched-slot comparisons. Evidence under `target/gpu-benchmark/reuse-ef65b3c-a/`. Release SHA-256 `854DC529A5C2F110595C2086940EBDD3DA1325C8B199B4E005888FB184BE3BA2`.

#### 7C matched slots

**Method · `92833a8` plus test changes.** Use the [6D supervisor settings](#6d-results) with `motion::continuous::budgets::order::matched_slots` under `sparse_trial`, `matched,SCENE,SIZE` and the approved middle caps. Test `single` and `full` with the [7B](#7b-results) fades, `grid` with 12 moving partial-grid poses, `layers` with the near-camera pair and `stack` with 32 coincident arms at the odd size. This compares winner formats within the same 8 × 8 sparse storage and 16 × 16 candidate scan. The single view deliberately uses that same scan here. It does not measure the specialised regional dispatch.

1. Compare every packed sample by BLAKE3 before timing. Compare the hashes for matching configurations against 6D on the same backend.
2. Run 16, 8, 8, 16-byte blocks. Verify from one tile, then initialise each timed pool to the smaller verified capacity before 12 warm-ups and 48 measurements. Fail on replay or allocation changes inside a measured block, dense fallback or any mismatch in occupied or allocated tile counts at the same step. The demand counter is already available after gather. No extra per-frame GPU readback is needed.
3. Repeat with `RWR_SURFACE_GPU=1` for separate gather and composition timestamps. The serial trial includes the Bevy update, two waits and CPU setup. Compare block medians within a backend.

**Equal bytes versus equal slots.** The first supervised Vulkan `layers-1080` run stopped on a slot mismatch. Recovery passed. Both paths used 64,800 tiles. Only compact could keep 10% headroom (71,280 tiles) within 256 MiB. Exclude that timing. The matched run starts both pools at 64,800, while verification still uses the original policy. Do the same from measured allocations at each size. Production growth rules and byte limits stay unchanged.

**Capture parity.** With [5A’s `grazing`](#5a-results) and [5C’s `wall-opaque` and `wall-blend`](#5c-results) fixtures, compare both packed overlays directly to the dense capture before advancing the pose. All 16 reference frames passed across Vulkan and DX12, including outline expansion through 0, 2 and 4 shared centre samples and both camera directions. The opaque wall passes all three ordering checks. The transparent wall remains correct only behind both clouds. Both winner formats inherit the same ordering limit. The new check compares all packed samples before resolve. The existing controls still check the resolved pixels.

#### 7C results

**All 52 final supervised processes recovered** on the RTX 5070 Ti. At each size and backend the [matched trial](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous/budgets/order.rs) agreed on all 412 overlay hash rows across formats. All 372 rows with a 6D counterpart matched that backend’s baseline. All 176 profile rows matched their serial run. Across 9,984 measured frames every block matched demand and slot count at every step. Each timing pool allocated once with zero retries. Verification separately forced the opening retry.

**Timings in ms · 16-byte / 8-byte.** Mean of the two block medians per format. Gather includes hardware ownership and winner writes. Scan includes ordering and composition. Separate GPU timestamps exclude CPU work and waits. Do not sum them with serial time. These are supervised offscreen trials, with one process per workload, backend and measurement type. Small differences need independent repeats.

| Scene | Vulkan serial | DX12 serial | Vulkan gather | DX12 gather | Vulkan scan | DX12 scan |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Single 1080p | 1.37 / 1.42 | 2.61 / 2.29 | 0.075 / 0.055 | 0.056 / 0.052 | 0.210 / 0.206 | 1.094 / 0.764 |
| Full grid 1080p | 3.21 / 3.16 | 4.34 / 4.27 | 0.557 / 0.532 | 0.536 / 0.526 | 0.275 / 0.256 | 0.854 / 0.844 |
| Moving grid 1080p | 2.42 / 2.36 | 3.21 / 3.27 | 0.412 / 0.369 | 0.393 / 0.373 | 0.353 / 0.312 | 0.963 / 0.862 |
| Pair 1080p | 4.45 / 2.88 | 4.61 / 3.32 | 0.934 / 0.335 | 0.495 / 0.378 | 2.183 / 1.362 | 2.742 / 1.366 |
| Moving grid 1440p | 3.86 / 3.78 | 4.24 / 4.08 | 0.632 / 0.542 | 0.591 / 0.554 | 1.539 / 1.547 | 1.612 / 1.544 |
| Pair 1440p | 6.92 / 4.39 | 7.65 / 4.85 | 1.658 / 0.613 | 0.914 / 0.721 | 3.793 / 2.424 | 4.868 / 2.420 |
| Single 4K | 4.98 / 4.80 | 5.28 / 5.17 | 0.190 / 0.114 | 0.141 / 0.127 | 3.203 / 3.186 | 3.255 / 3.211 |
| Full grid 4K | 6.95 / 6.74 | 7.35 / 7.18 | 1.187 / 1.081 | 1.140 / 1.092 | 3.314 / 3.324 | 3.493 / 3.349 |
| Moving grid 4K | 6.78 / 6.66 | 7.28 / 6.83 | 1.222 / 1.036 | 1.132 / 1.063 | 3.434 / 3.477 | 3.591 / 3.466 |
| Pair 4K | 14.58 / 8.60 | 15.59 / 9.39 | 3.698 / 1.368 | 2.261 / 1.843 | 8.705 / 5.419 | 11.166 / 5.426 |
| 32 arms 513 × 387 | 4.12 / 4.09 | 5.94 / 4.53 | 0.702 / 0.456 | 0.468 / 0.371 | 1.545 / 1.801 | 2.848 / 1.729 |

Both compact blocks beat both shaded blocks for every full-screen pair. The 4K pair saved 41.0% of serial time on Vulkan and 39.7% on DX12. At 1080p the first DX12 shaded block had a high p95 of 8.15 ms, but even the faster shaded median was 4.25 ms against 3.31 and 3.32 ms. The 4K full grid saved only 3.1% and 2.3% in this series. The Vulkan 1440p grid stayed close. For 32 overlapping arms the Vulkan compact scan grew from 1.55 to 1.80 ms, offsetting the gather saving. DX12 gained in both passes. Do not infer a uniform FPS improvement.

**Storage · 16-byte / 8-byte.** Occupied tiles are means rounded to the nearest tile. Reservations and retained winner payloads are exact before conversion to MiB. Playback is the peak charged to the shared budget, including conservative candidate storage. These figures matched on both backends.

| Scene | Tiles used / reserved | Winner MiB | Playback MiB |
| --- | ---: | ---: | ---: |
| Single 1080p | 1,965 / 2,162 | 8.45 / 4.22 | 372.39 / 368.17 |
| Full grid 1080p | 6,272 / 6,900 | 26.95 / 13.48 | 399.20 / 385.72 |
| Moving grid 1080p | 9,358 / 10,534 | 41.15 / 20.57 | 407.57 / 386.99 |
| Pair 1080p | 64,800 / 64,800 | 253.125 / 126.56 | 617.33 / 490.77 |
| Moving grid 1440p | 15,610 / 17,642 | 68.91 / 34.46 | 720.28 / 685.82 |
| Pair 1440p | 115,200 / 126,720 | 495.00 / 247.50 | 1142.48 / 894.98 |
| Single 4K | 7,500 / 8,250 | 32.23 / 16.11 | 1488.00 / 1471.89 |
| Full grid 4K | 18,226 / 20,049 | 78.32 / 39.16 | 1566.94 / 1527.78 |
| Moving grid 4K | 32,651 / 36,728 | 143.47 / 71.73 | 1609.02 / 1537.28 |
| Pair 4K | 259,200 / 259,200 | 1,012.50 / 506.25 | 2469.33 / 1963.08 |
| 32 arms 513 × 387 | 18,368 / 20,205 | 78.93 / 39.46 | 113.95 / 74.49 |

- **Equal byte ceilings.** The 4K verification pair reserved 259,200 shaded and 285,120 compact tiles with independent growth. Modelled verification peaks reached 2,533.33 / 2,077.70 MiB. With matched slots, playback saved 506.25 MiB, or 20.5% of the charged total. Whole-board sampled peaks were 4,651 MiB Vulkan and 4,616 MiB DX12, respectively 2,780 and 2,736 MiB above idle. Both formats run in one process, so those readings cannot isolate either format.
- **Layers.** At 1080p, 1440p and 4K the tiered per-view limits fit two shaded or four compact aligned full-screen layers at exact demand, including a 4-byte directory entry per tile and one counter. At 1080p and 4K that requires dropping spare capacity. Only two full layers were exercised. The 32-arm test covers a smaller area.
- **Traffic proxy.** Each occupied tile bounds winner writes to 256 samples × 16 or 8 bytes. Clip to valid rectangle lanes at edges. The 4K pair touches 259,200 tiles, up to 1,012.50 / 506.25 MiB written per frame. The moving 4K grid averages about 127.54 / 63.77 MiB. Actual device traffic depends on caching, coverage and repeated reads. Shaded records also serve as sort links. Compact selection reads depth first and fetches an 8-byte point for each blended winner plus posed Y for sweeps. Neither path repeats skinning. Direct fetch counters and fused skinning belong to [Plan 25 §6.2](plan_00025_compute_rasterisation.md#62--preserve-depth-and-transparency-without-stored-centres).
- **Evidence.** Under `target/gpu-benchmark/` use `matched-92833a8-a` for the six grazing and wall runs and the excluded slot mismatch, and `matched-92833a8-b` for all final comparisons. The latter includes four additional serial smoke cases at 513 × 387 on each backend. Release SHA-256 values were `4EBFCC6BEE812607B91938CD15EAF21F42367884577324A28080FECF44D3916E` and `54141241A1CA01B333CC44916BE164528A630FA52B6CCACA50C42702B975529D`. Workspace formatting, strict all-target plugin Clippy and release plugin tests passed (140 passed, 76 ignored by default).

**Approved for 7D.** Carry compact winners into the capacity and binding review. Keep the shaded reference for unsupported page counts and as the correctness control. Production rendering is unchanged.

### 7D — Handover

- [x] Recalculate capacity using the actual winner strides, directories and 7C playback allocations. Retain the independent cloud-only trial.
- [x] Compare the complete shaded and compact paths. Reconsider 12 bytes only if a separate sort link becomes necessary.
- [x] Define the cloud input and estimate the cost of both producers, shared tiles and overflow. Keep coverage and depth gradients on the mesh side.
- [x] Transfer verification of actual mixed GPU allocations and composition to [Plan 37 Stage 3](plan_00037_unified_transparency.md#stage-3--merge-by-sample) after that plan selects a mesh producer at Checkpoint B.

#### Cloud input for Plan 37

Use **8-byte depth and owner** per independent instance and MSAA lane. The instance’s 8 × 8 tile directory locates the record. The draw job identifies the point page, point offset, posed centres and effect. Negative depth is empty. Zero depth is valid. Reject samples behind opaque depth, order far to near and preserve draw order on equal cloud depths. Shade the winning point or outline once. Zero opacity never exposes a deeper point from the same cloud.

Keep the [16-byte shaded control](#7c-results) for comparison and where its own limits permit fallback. Local sorting of four candidates with exact repeated selection on overflow needs no global link or spill array. A 12-byte linked record would add 253.13 MiB to the 4K pair without addressing a demonstrated need. Re-evaluate sorting cost with deep mixed lists. The 32-arm Vulkan scan was slower with compact winners.

The [compact order kernel](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/compact/order.rs) binds eight storage buffers including two point pages, jobs, centres, input, output, slots and the candidate directory. Opaque depth is a texture. Two separate mesh buffers for heads and nodes would require ten storage bindings in the same stage. Check device limits and page counts before choosing a pipeline. Investigate packing ranges or phasing the resolve when constrained. A shaded cloud fallback alone cannot fix mesh intersections.

#### Capacity and projected mixed storage

The original [CPU checks](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/handover.rs) reproduced all six 7C pair charges byte for byte. The current checks use the [shared output](#shared-output) and per-sample lists. With 2 GiB synthetic buffer and binding limits, the approved budgets admit two shaded or four compact aligned full layers at each size. Only 1440p retains the full 10% spare capacity at that maximum. GPU qualification still covers two layers.

**Two-output baseline in MiB including two full cloud layers.** The B2 projection is retained for historical comparison. Coverage masks and depth reconstruction are deferred. The first column uses 7C playback accounting. The remaining columns project a single mesh layer. They exclude verification, multiple views and resize overlap. The shared total cap is 3,072 MiB.

| Size and winner | Clouds only | A · quarter of tiles | A · all tiles | B2 · one node per pixel |
| --- | ---: | ---: | ---: | ---: |
| 1080p · 16 B | 617.33 | 689.08 | 904.24 | 720.96 |
| 1080p · 8 B | 490.77 | 562.52 | 777.68 | 594.40 |
| 1440p · 16 B | 1,142.48 | 1,269.10 | 1,648.78 | 1,325.35 |
| 1440p · 8 B | 894.98 | 1,021.60 | 1,401.28 | 1,077.85 |
| 4K · 16 B | 2,469.33 | 2,754.22 | 3,608.51 | 2,880.78 |
| 4K · 8 B | 1,963.08 | 2,247.97 | 3,102.26 | 2,374.53 |

- Extend the existing 16 × 16 screen directory by one four-byte mesh head offset per bin. Include padded edge tiles, a counter and an overflow flag. With no mesh, skip all three additions.
- **A** budgets four heads and four 32-byte nodes per covered pixel. Each node holds float RGBA, depth, stable draw and primitive IDs and a link. **B2** estimates one head and a 48-byte node with mask, depth gradients and padding. Four distinct masked fragments per pixel would bring the compact 4K case to 3,513.59 MiB. Verify device limits and actual shader strides before allocation.
- Exact sorting can rescan stored candidates. It cannot recover missing fragments. On pool overflow retry the complete view within budget or refuse the frame. Count any future spill pool separately.

**Original projection before sharing output.** Keep the caps fixed. At 4K the compact pair with A exceeds the total by 30.26 MiB. The trial keeps separate dense and sparse packed outputs. Reuse a single output after the prior consumer finishes and before publishing the successful attempt. Saving 253.13 MiB would bring that estimate to 2,849.14 MiB. Test failed replay, stale samples and overlapping lifetimes before claiming that saving. The shaded pair would still exceed the cap.

**Verification · `2f7e0bd` plus CPU checks.** Run `cargo test --locked --release -p bevy_voxel_anim --lib budgets::handover -- --nocapture --test-threads=1`. Three focused checks and all 143 default release plugin tests passed, with 76 ignored. Workspace formatting and strict plugin Clippy passed. No GPU allocations or new GPU timings were needed for this projection.

**Checkpoint D approved.** Adopt 8-byte compact winners for continued offscreen research. Keep the 16-byte shaded control, approved caps and live paths. The decision on production integration is separate. Defer mesh coverage masks and depth reconstruction.

#### Shared output

- [x] Share one packed output between dense and tiled pipelines for a single view and size. Keep other cameras independent. Charge it once and update verification, timing and resize estimates.
- [x] Exercise successful and refused replay, complete clearing on a transparent frame, dense to sparse transitions and resizing on both backends.
- [x] Check matched overlay hashes against 7C and revise the mixed storage estimates for per-sample lists.

**Implementation · `2f7e0bd` plus test changes.** [Continuous trials](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous.rs) now share one output and blend pipeline set between the dense and tiled compositors. Each view owns its own allocation. Rebuild it on resize. The successful gather alone can compose. Complete the consumer before reusing the buffer. This serial lifetime does not authorise overlapping writes in a future pipelined renderer.

**Verification.** All 20 supervised runs completed and recovered on Vulkan and DX12. All 688 hash rows matched the corresponding backend in 7C. These include 612 moving-grid and resize rows, 64 matched rows, eight grazing captures and four restored overlays. Both formats preserved the preceding output on a refused replay, cleared all samples to zero on a transparent dense retry and restored the original tiled image. Across 192 budget rows the charged peak fell by exactly one packed output at the peak resolution. Allocation counts, winner bytes and retries stayed the same. Maximum sampled board growth was 2,555 MiB on Vulkan and 2,486 MiB on DX12. These readings include other applications on the board.

| Size | Output saved per view | Two clouds · 16 / 8 bytes | With projected full-screen mesh A · 16 / 8 bytes |
| --- | ---: | ---: | ---: |
| 1080p | 63.28 MiB | 554.05 / 427.49 MiB | 840.96 / 714.40 MiB |
| 1440p | 112.50 MiB | 1,029.98 / 782.48 MiB | 1,536.28 / 1,288.78 MiB |
| 4K | 253.13 MiB | 2,216.20 / 1,709.95 MiB | 3,355.39 / 2,849.14 MiB |

**Handover.** These are peak logical charges at matched cloud capacities. The compact 4K case leaves a projected 222.86 MiB under the 3,072 MiB limit with one full mesh layer. The shaded control still exceeds it. Validate the mesh column in [Plan 37](plan_00037_unified_transparency.md#stage-4--bound-cost-and-verify-integration) once the producer exists. No coverage-mask saving is assumed.

**Reproduce.** Use the [6D guards](#6d--compare) and [7C supervisor setup](#7c-matched-slots) with GPU timestamps off. Run `budgets::handover::shared_output_replay` with `shared-output`, `budgets::order::matched_slots` with `matched,grid,small`, `matched,stack,small` and `matched,layers,SIZE`, and `budgets::compare_budgets` with `budget,grid,SIZE` under `sparse_trial::motion::continuous`. Use `1080`, `1440` and `4k` for SIZE. Include [5A’s grazing test](#5a-results). Logs under `target/gpu-benchmark/shared-output-2f7e0bd-a/`. Release SHA-256 `346EBA01391BC213DA900E8232EDB43FD3F9DD35F94E3410058ED2357AFE0EA`. Formatting, strict plugin Clippy and 143 default release tests passed (77 ignored, including the new supervised replay).

**Deferred options** — Revisit narrower IDs only if bandwidth warrants it. A 16-bit local ID with one layer bit and zero reserved fits 32,767 complete point pairs. Require a lossless 32-bit fallback.
