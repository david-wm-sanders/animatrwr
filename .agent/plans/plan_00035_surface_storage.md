# animatrwr — Surface storage for point clouds

**Status** — [3E.4 · Basic hybrid adopted for moving surface trials](#3e4-decision) · [GPU timings remain paused](#3e4-results)

How can a viewer see one ghost through another without seeing either ghost’s internal voxels? Follow the [renderer’s surface opacity contract](../../crates/bevy_voxel_anim/docs/render-architecture.md#surface-opacity-contract). Preserve one winner per translucent cloud instance per sample, then blend in depth order. Keep 32-bit ownership and depth throughout the first comparison.

## Starting point

[Plan 18 · 7C.7A](plan_00018_voxel_rendering.md#architecture-review) proposes the first live surface. These resources serve different purposes.

| Resource | What survives at each sample? |
| --- | --- |
| Bevy opaque colour and depth | The scene behind the fading cloud, provided the cloud was excluded from opaque rendering |
| [High visibility scratch](../../crates/bevy_voxel_anim/src/render/diagnostics/visible.wgsl) | A depth estimate used to conservatively retain points. The per-point masks do not identify a unique winner per sample |
| [Offline reference](../../crates/bevy_voxel_anim/src/render/diagnostics/probe/replay.rs) | Exact hardware ownership and depth for diagnostic comparisons |
| Proposed live effect surface | One winning point and layer in `R32Uint` and its hardware depth in `Depth32Float`, both at 4× MSAA |

**Single-character baseline.** For 7C.7B use one viewport-sized pair for one fading character. Keep the opaque scene in Bevy’s attachments. Exclude the fading character from opaque depth and High’s shared occluders. A fully faded torso reveals the scene behind it. Its own deeper voxels stay hidden.

**Multiple clouds · A → C.** [Plan 18 · 7C.7D](plan_00018_voxel_rendering.md#7c7d--verify-high-and-measure-cost) starts with hardware depth and compute composition (A). Establish the reference first, then pack hardware attachments into an atlas. Later move winner selection into tiled compute (C). The original storage option D describes the sparse layout for that comparison. Keep the same instance, point, outline and depth semantics across both implementations.

## Research stages

| Stage | Question | Status |
| --- | --- | --- |
| 1 | [Measure the shared surface](#stage-1--measure-the-shared-surface) | Reuse 7C.7B measurements |
| 2 | [Establish the overlap reference](#stage-2--establish-the-overlap-reference) | [Reference approved](plan_00018_voxel_rendering.md#7c7d2-results) · [Slot reuse verified](#before-3a--verify-instance-identity) |
| Pre-3A | [Compare linear composition over opaque samples](#explicit-linear-composition-over-a-sampleable-background) | Experiment complete · Native DX12 discrepancy open |
| Pre-3A | [Route the camera’s opaque draws](#sampleable-camera-colour) | Complete · Native blending into linear camera colour passed both backends |
| Pre-3A | [Validate linear camera colour](#pre-3a--validate-linear-camera-colour) | [Adopted in 0.5.1](#camera-adoption-review) |
| 2A | [Pack hardware surfaces into an atlas](#stage-2a--pack-hardware-surfaces-into-an-atlas) | [7C.7D.6 accepted as baseline](plan_00018_voxel_rendering.md#7c7d6-results) |
| 3 | [Prototype sparse tiled independent surfaces](#stage-3--prototype-sparse-tiled-independent-surfaces) | In progress |
| 3A | [Batch winner gathering](#3a--batch-winner-gathering) | [Accepted as 3B baseline](#3a-results) |
| 3B | [Index candidates by screen tile](#3b--index-candidates-by-screen-tile) | [16 × 16 for full-grid trials](#3b-results) |
| 3C | [Compact the compositor output](#3c--compact-the-compositor-output) | [Accepted](#3c-results) · 16 bytes per sample |
| 3C.2 | [Investigate packed RGBA16F](#3c2--investigate-packed-rgba16f) | [Accepted for 3D](#3c2-results) · 8 bytes per sample |
| 3D | [Evaluate sparse allocation](#3d--evaluate-sparse-allocation) | [1080p comparisons complete](#3d2-paired-timings) · [Tile demand](#tile-demand-before-3e) |
| 3E | [Verify moving scenes](#3e--verify-moving-scenes) | [Moving overlap](#3e2--continuous-motion-and-invalidation) and [retention](#3e3--retained-memory-after-a-close-up) measured through 1080p |
| 3E.4 | [Returning to close-up](#3e4--returning-to-close-up) | [Basic hybrid approved](#3e4-decision) · 13 of 20 timing runs accepted |
| 4 | [Group disjoint coverage](#stage-4--group-disjoint-coverage) | Optional |
| 5 | [Verify correctness and cost](#stage-5--verify-correctness-and-cost) | Review |

## Stage 1 — Measure the shared surface

- [ ] Start from the [7C.7B single-character measurements](plan_00018_voxel_rendering.md#7c7b--fade-one-character). During the atlas trial compare disabled effects, full-screen composition and a conservative screen-space scissor at 1080p and 4K. Include a distant cloud, a close-up and a busy grid. Verify that views outside the trial incur no extra passes.
- [ ] Report allocated bytes, peak resident allocations during resize, clears, shading and resolve time separately. A scissor can reduce shading while the full allocation and resolve remain. Record High's scratch separately.

At 4× MSAA the additional pair costs 32 bytes per pixel, about **63.3 MiB at 1080p** or **253.1 MiB at 4K** per affected view before allocation overhead. A shared pair has the same size for one or many participating clouds.

Keep the single-character baseline available for comparison. Record whether capacity, bandwidth or shading dominates each case.

## Stage 2 — Establish the overlap reference

- [x] Render two instances of the same model into separate full-resolution reference pairs. Test separated, crossing and intersecting silhouettes, reverse the camera and include a foreground blocker. Use distinct colours to reveal ordering errors.
- [x] Establish the CPU reference using each instance's hardware winner per sample. Reject winners behind opaque depth and blend in stable far-to-near order before resolve. Verify 0%, 50% and 100% opacity, including the 50% front, 25% rear and 25% wall case. The arm fixture covers a thick section, thin tips, outline-only overlaps and depth crossings within a pixel.
- [x] Compare GPU composition against the [reference](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap.rs) for independently varying opacities. Compare sample IDs, depths, linear colour and the resolved image. Extend coverage to full characters with thick torsos.

- [x] Preserve the original point and layer after compaction. The rectangle identifies the instance. The [shader](../../crates/bevy_voxel_anim/src/skinned_billboard.wesl) remaps the compacted ordinal to the original model-local point, then writes `1 + 2 × local_point + layer` (main 0, outline 1). The [D.5 audit](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/audit.rs) compared occupied samples against the unfiltered draw before sorting reused the owner word.
- [x] Reserve zero for empty samples and reject unencodable point counts. The [boundary test](../../crates/bevy_voxel_anim/src/render/surface/tests/owners.rs) checks zero, the last representable count and the first overflow. The [shared index buffer](../../crates/bevy_voxel_anim/src/render/shared_index_buffer.rs) has separate draw limits.

**Checkpoint A approved** — Use the [two-ghost reference and captures](plan_00018_voxel_rendering.md#7c7d2-results) to compare storage strategies. Keep the reference independent of tile assignment and grouping.

### Before 3A — Verify instance identity

- [x] Extend the [D.6 replacement check](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review.rs) to assert that the old draw loses its slot and its replacement acquires that exact slot.
- [x] Force reuse of a hole in the table with a second draw still active. Verify point ranges, posed centres and independent opacity after compaction and reversed page order.

**Pre-3A · Based on `6cb43de`.** The [bundled arm fixture](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/reuse.rs) replaces a red 28-point arm with a bent 29-point arm. It shares the upright survivor’s geometry. Their character slots and posed centre ranges remain distinct. The survivor keeps its slot while its centre range moves as the first slot empties and refills.

The two poses give different tip opacity even at equal sweep progress. At 45% and 65% progress the test checks each occupied sample’s colour and alpha against the CPU skin matrices, including the moving tip and both layers. The existing audit compares original owner IDs and depth against unfiltered draws. Reversing page order must preserve the resolved image byte for byte.

**Results.** Both focused checks passed on the RTX 5070 Ti with Vulkan and DX12 at 256 × 256 and 4× MSAA. Both retained 21 of 58 points, checked 3,907 occupied samples in each page order and produced identical images across orders. Workspace formatting, strict plugin Clippy and 75 default library tests passed. To repeat, set `WGPU_BACKEND` and `RWR_DIR` for the vanilla replacement check. The arm fixture alone needs no installation.

```powershell
cargo test --locked -p bevy_voxel_anim --lib -- recycled_slot_preserves trial_releases_the_whole_view --ignored --test-threads=1 --nocapture
cargo test --locked -p bevy_voxel_anim --lib render::surface::tests::overlap -- --include-ignored --test-threads=1 --skip surface_cost
```

**Separate DX12 finding.** The wider suite passed 12/12 on Vulkan. DX12 returned 10/12, 11/12 and 11/12. The two slot checks passed every time. Three earlier two-character tests in [compute.rs](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/compute.rs) intermittently failed at the final sRGB comparison after the per-sample linear checks passed. All three also failed together in the unmodified pre-3A release executable. Three blue samples at 0.5 and one at zero yielded byte 141 where a linear average gives 165. Averaging encoded values predicts 141. The cause remains unconfirmed.

- [x] Compare a fixed four-sample pattern with an explicit linear resolve on DX12 and Vulkan. Keep existing tolerances.
- [x] Compare fixed-function blending and explicit composition over a sampleable background with colour and depth edges. Swap camera assignments and submission order.
- [ ] Resolve the remaining scene-dependent discrepancy before using DX12 image parity to accept a new gather implementation.

#### DX12 investigation · Based on `6a97ee2`

The [fixed-pattern test](../../crates/bevy_voxel_anim/src/render/surface/tests/resolve.rs) draws an opaque green wall and overlays bands containing zero to four blue samples at 0.5. It checks stored blue samples, an explicit linear average and the native resolve of the same attachment. A second, render-only attachment matches Bevy’s usage. The [shader](../../crates/bevy_voxel_anim/src/render/surface/tests/resolve.wgsl) compares four masked instances with one sample-frequency draw, each with and without blending.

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

**Based on `b49db1e` · RTX 5070 Ti · 256 × 256 · 4× MSAA.** The [paired camera test](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/compute/background.rs) reuses the two crossing arms, the same independent winners and one computed overlay. It alternates draw order and swaps which camera uses each method. Both cameras see the green wall. A second scene adds two diagonal edges, a blue mid-tone obstacle between the arms and a yellow one in front. One draw writes the same geometry to both cameras and two private targets. The green-only control leaves both original camera backgrounds untouched.

The [fragment shader](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/compute/background.wgsl) reads the matching opaque colour sample with `textureLoad`. It writes `overlay.rgb + (1 − overlay.a) × background.rgb` in linear space with blending disabled. The four sample masks and hardware resolve stay in place. A separate single-sample control averages four compositions in linear space before encoding once. The test also reads private MSAA samples and checks owners, depth, overlay and final bytes against the CPU reference.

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

**Based on `57078a4`.** The [camera experiment](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/camera_colour.rs) uses a single full-viewport Bevy camera, real unlit meshes, the bundled arm at 50% opacity and the scheduled High atlas trial. The fixture replaces the opaque system only in its own render app. Both variants submit Bevy’s prepared `Opaque3d` phase once and keep the camera depth. The native path renders to Bevy’s usual attachments. The explicit path draws into a private sampleable 4× colour target without an interim resolve, then writes the four blended samples into Bevy’s original MSAA target. A separate transparent panel exercises the existing transparent pass.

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
- [ ] With [Plan 27’s typed formats](plan_00027_point_cloud_render_strategies.md#stage-3--prove-typed-point-and-pose-formats), test mixed point and pose layouts. Keep format decoding in the gather step so the compositor can consume the same winner records. Until then, batch only compatible bindings.

### Pre-3A — Validate linear camera colour

**Approved investigation.** Test native blending into `Rgba16Float` on both Vulkan and DX12 following [Plan 27’s camera policy](plan_00027_point_cloud_render_strategies.md#camera-colour-policy). Keep Vulkan as the reference. Use the existing 4× MSAA, hardware resolve and 16 px visibility cutoff. Vary only the internal camera colour format within each matched comparison. Keep the original sRGB cases and their strict assertions.

#### 1 · Reproduce and isolate

- [x] Repeat the original two-character overlap, crossing, clipping, resize and slot reuse cases on both formats. Compare owners, depth, linear samples and resolved bytes. Include a later transparent draw and the stock Bevy control. Record DX12 sRGB failures separately.
- [x] Exercise the application’s [viewer camera](../../src/plugins/viewer/camera.rs) and offscreen LAB BENCH camera in a trial build. Use Bevy’s `Hdr`, `Tonemapping::None` and `DebandDither::Disabled` for float. Check renderability, blending and 4× support before allocating. Report the active format and exclude fallbacks from matched timings.

**Overlap evidence · based on `c6481fa`.** Run the release `bevy_voxel_anim` test executable with `::compute::compute_matches ::compute::atlas_clipping ::reuse::recycled_slot ::overlap::two_surfaces --ignored --nocapture --test-threads=1`, `RWR_DIR` set and `RWR_CAMERA_HDR` absent or set to 1. Three fresh processes per backend and format. Logs under `target/scene-colour/c6481fa/check/`. The [later transparent draw and stock control](#sampleable-camera-colour) use separate fixtures.

| Backend | sRGB | Float | Finding |
| --- | ---: | ---: | --- |
| Vulkan | 15/15 | 15/15 | Both formats passed every assertion |
| DX12 | 7/15 | 13/15 | Eight sRGB colour failures. Two float exact-equality failures in the vanilla crossing test |

For both failing float comparisons the dense and packed owners, depth and linear overlay samples matched byte for byte. The resolved images each differed in two channels by one encoded level. The first differing half floats were adjacent values, e.g. 0.28979492 and 0.28955078. Both images independently met the CPU colour tolerance. The sRGB failures were larger, e.g. blue 99 against 145. Keep strict equality and distinguish this residual resolve difference from the original dark edges. These checks convert intermediate float samples on the CPU. Test the actual final output separately below.

#### 2 · Check the displayed and exported image

- [x] Compare final offscreen SDR output against the existing viewer path. Inspect voxel and bone colours, black outlines, skeletons, dark background, a held fade, Feathers UI and F7 diagnostic colours. Switch views, resize and check simultaneous viewer and capture cameras. The independent overlapping fades use the test fixture in step 1.
- [x] Keep F12 and [Photographrwr](../../src/plugins/photographrwr/capture.rs) on their verified capture routes while comparing equivalent poses. Check transparent edges, straight alpha and the 8-bit sRGB PNGs, including skeleton overlays. Compare hashes first and inspect differences before accepting any new reference.

**Viewer evidence.** The [offscreen review](../../src/plugins/viewer/tests/offscreen/colour.rs) pauses `soldier_cowboy_pink` at 0.2 s of `running`. It checks the extracted format, 4× MSAA and submission report. Medium uses compute/direct and High uses compacted indirect. Low retained sRGB on both backends with the trial requested. Full and partial grids showed 266 and 202 characters respectively. The [F12 tests](../../src/plugins/viewer/photo.rs) verified frozen poses, model changes, independent capture cameras and cleanup. The opacity panel survived resize, zero extent and restoration. All four checks passed on each backend. Returning to the clean character after toggling effects restored identical bytes in all ten visual runs.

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

The [headless reference](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.rs) assigns each rectangle to the first page with no overlap in screen space. Reuse one 256 × 256 owner/depth pair (2 MiB) between pages. Preserve the winners in a separate 16-byte record per projected sample until composition. The checked allocator rejects unrepresentable or oversized scratch requests as a whole. A live path still needs a preflight fallback before diverting draws.

| Fixture at 4× MSAA | Page passes | Rectangle pixels | Occupied samples | Occupancy | Winner scratch | Peak layers per sample |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Four overlapping arms | 4 | 76,186 | 245,352 | 80.5% | 4.65 MiB | 4 |
| 266 vanilla models | 3 | 42,586 | 41,785 | 24.5% | 2.60 MiB | 2 |

Occupancy divides nonempty hardware winners by four times the total rectangle area, before opacity. The grid leaves three quarters of these records empty. First measure how much empty space falls into whole tiles and how often a sample has just one winner. The figures exclude the diagnostic output, readback and driver allocations. They describe the trial at this resolution only.

### Tile estimates from the hardware reference

[D.5](plan_00018_voxel_rendering.md#7c7d5-results) counted each instance separately in global screen tiles at 256 × 256. A candidate intersects the conservative rectangle. An occupied candidate has at least one hardware winner, including zero-alpha winners. The [audit](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/audit.rs) counts clipped pixel area inside occupied tiles after rasterisation. This gives a best case for dropping empty tiles, before metadata.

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
- [x] Replace the [per-character uniform and bind group setup](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/gather.rs) with a shared parameter table. Include clipped bounds, destination offset, point and centre offsets, outline settings and fade parameters.
- [x] Group work by hardware page and compatible point buffer. Dispatch over the rectangles in each group and gather all four samples before the next page overwrites the attachments. Keep the existing winner records and full rectangle scan.
- [x] Compare upload bytes, bind groups, dispatches, CPU preparation, GPU gather time and frame intervals. Exercise unequal rectangle sizes, multiple point buffers and reversed page order.

**Review** — Does batching reduce the cost of the 266 gathers without losing independent winners or slowing the single-character case appreciably?

**Experiment · Based on `f5dbce9`.** The [test shader](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.wgsl) reads one 64-byte job per original rectangle. Each compatible group shares a storage buffer and dispatch. Four Z slices per job cover the four MSAA samples. X and Y cover the largest dimensions in that group, with a bounds check per job. Split groups at the device’s storage binding and dispatch limits. The full rectangle scan and clipped winner ranges stay in original draw order. The D.6 uniform path remains selectable in the same test executable.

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

**Implementation · Based on `4f7c2af`.** The [CPU directory](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/tiles.rs) stores one 32-bit offset per tile plus a sentinel, followed by original draw indices. Each instance has one half-open rectangle. Visiting its covered tiles once in draw order avoids duplicates while retaining distinct instances of the same model. Checked prefix sums, allocation checks and device limits guard the complete list. The [shader](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.wgsl) checks exact bounds before reading a clipped winner. Empty tile ranges write transparent output. If construction fails, the view uses the full scan.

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

**Implementation · Based on `9b98cfb`.** [OutputLayout](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/compute.rs) controls allocation and supplies the same vector count to the [compute writer](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.wgsl) and [blend reader](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/compute.wgsl). The last vector always holds the four premultiplied float components. Audit mode writes a preceding vector of counters. The padded control skips the counter write while keeping the original gap. Compact mode removes the gap. Both timing paths use identical arithmetic and four sample masks. Check buffer and storage binding limits before allocation.

**Correctness.** The [output comparison](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/output.rs) checks four samples per pixel before blending and compares the resolved images separately. It includes a transparent clear and an opaque panel across the cowboy. The audit confirms the panel rejects covered samples. Each backend passed all six mixed scenes at the viewer’s RGBA16F camera setting, including bitwise equality of all three layouts’ linear overlays and resolved images. The [scheduled check](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review.rs) also matched padded and compact opaque output in all six scenes per backend.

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

**Trial based on `1d16c94`.** The [compute writer](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.wgsl) uses the same full-precision sample calculation for both layouts. Only the packed entry point stores RG and BA as two 32-bit words. The [blend reader](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/compute.wgsl) unpacks each sample separately before hardware blending. The 16-byte winner records, four sample masks, opacity cutoff and live renderer are unchanged.

**Precision.** The [readback test](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/output.rs) checks each component against the two neighbouring binary16 values and requires exact preservation of representable inputs. All ten cases passed on each backend. The existing strict 3C audit also passed on both. The table compares each backend with its own 16-byte reference on an RGBA16F camera. Entries count pixels with any changed channel after resolve and sRGB encoding.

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

Local evidence is under `target/3c2-surface-1d16c94/`. Group the resulting `<case>-<layout>.rgba` files as `<backend>/<layout>/<case>.rgba` for the [capture comparison](../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures). The byte-only control manifests and reports in `experiments/3c2-surface-1d16c94/` matched 1/10 Vulkan and 10/10 DX12 cases. The strict 3C audit compares original layouts separately. The earlier cross-renderer and sRGB questions remain open.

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

The [3D.2 fixture](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial.rs) selects `OutputLayout::Packed` for all variants. Account for the shared 8-byte output separately from the 16-byte winner records stored per character per sample. The earlier 3C.2 comparison uses `RWR_SURFACE_OUTPUT=packed` or `compact` for full precision.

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

**Method · Based on `78fe897`.** The [untimed audit](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/occupancy.rs) reads the existing dense winner buffer after composition. The compositor reuses link words, but the depth sentinel survives sorting. Count an instance once in each screen tile where any of its four MSAA samples at any pixel has a winner. Depth zero and alpha zero count. The [tile counter](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/audit.rs) clips at the original rectangle and checks that the areas partition its allocation. A synthetic 9 × 5 test includes two coincident instances, one hit in the last sample lane and a one-pixel corner tile.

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

**Implementation based on `666c642`.** The [pool](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/sparse.rs) reuses the rectangle’s spare word for the start of its tile directory. Each candidate instance-tile pair has one 4-byte entry. Word zero counts reservations across all batches and pages. Only this counter is cleared. The [gather shader](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.wgsl) overwrites every entry, including empty tiles. A workgroup covers one tile and all four samples, using 256 invocations at 8 × 8 or 64 at 4 × 4. An occupied group takes one atomic reservation, broadcasts the slot and stores its winners. The two workgroup words live only for that dispatch. The GPU needs no extra mark or prefix-scan dispatch.

**Safety.** Each occupied layer reserves a disjoint range of 16-byte sample records. A zero-alpha owner counts. The compositor walks the original instance order and resolves the slot by instance and pixel before consulting depth. Atomic order never breaks ties. The candidate directory retains the full-scan fallback. The sort retains one link per winner with no fixed overlap limit. A pool overflow counts the required slots but suppresses the whole overlay before traversal. The test deliberately exhausts a one-tile pool at 257 × 193, verifies an empty result and retries with the exact count against the dense image. Both backends passed. Views exceeding checked buffer and dispatch limits are unsupported in this prototype.

- [x] Assign checked ranges in a shared pool. Map each layer to an instance, pair ownership with depth and verify ties against hardware. Keep the same compositor for a future [compute rasteriser comparison](plan_00025_compute_rasterisation.md#94--investigate-overlapping-transparency).
- [x] Force pool exhaustion, suppress incomplete output and verify an exact retry against the dense reference.
- [ ] Verify remaining bin, sort and allocation limits before accepting larger scenes. Retry in exact batches of tiles or report an unsupported workload. Never drop rear clouds.
- [x] Account for persistent winner storage and the directory separately from [workgroup-local reuse](plan_00033_screen_space_outlines.md#stage-3--draw-internal-contours) and [tiled visibility work](plan_00034_voxel_visibility_optimisation.md#stage-7--give-each-tile-one-owner).

##### 3D.2 correctness and storage

Based on `666c642`, before the pacing edit. Six release checks passed on each of Vulkan and DX12 with `RWR_CAMERA_HDR=1`, installed vanilla assets and the [sparse trial](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial.rs). The plugin test binary ran `sparse_ties sparse_pool_overflow sparse_surfaces_match_hardware compact_samples_match_audit vanilla_grid every_visible_draw_including_shared_poses --ignored --test-threads=1 --nocapture`. See `target/3d2-surface-666c642/{vulkan,dx12}-parity.log`. The regular release suite passed 80 tests with 60 ignored.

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

The first Vulkan timing process reached the **dense** 3840 × 2160 full grid after the 1080p cases. The [collector](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review.rs) exhausted 480 measurement updates with only 48 of 120 required fresh, complete GPU timestamp sets. This count cannot establish how many frames completed or remained queued. Exclude the entire timing run from comparisons. The retry stopped during compilation. See `target/3d2-surface-666c642/vulkan-1-gpu.log`.

The user observed the 16 GB card filling and 100% GPU 3D utilisation. Memory returned to about 1.6 GiB after stopping. No peak trace was recorded. The camera-colour trial waited for frame completion, while this loop could run ahead. [Hybrid::surface_page](../../crates/bevy_voxel_anim/src/render/indirect/hybrid.rs) also creates new visibility and compaction buffers per atlas page. These are plausible contributors. The evidence cannot establish a leak or attribute the peak to sparse tiles.

At 4K, four samples × four bytes × 3840 × 2160 costs **126.6 MiB per page** before point masks. Two fresh pages per frame cost 253.1 MiB. If 60 such frames retained separate buffers simultaneously, visibility alone would occupy about 14.83 GiB. This illustrates the risk. Queue depth was unmeasured.

##### 3D.2 restart checklist

1. [x] **Bound frame submission.** [Plan 36 · Stage 1](archive/plan_00036_gpu_benchmark_harness.md#stage-1-results) covers the complete review schedule, including readiness, resize and calibration. CPU simulations passed. The [Vulkan dense pilot](archive/plan_00036_gpu_benchmark_harness.md#vulkan-dense-pilot) confirmed native completion for all 29 updates. Never rerun the unbounded control.
2. [x] **Reuse visibility scratch.** Allocate once per fixed view for its largest page including masks. Clear the live prefix before each use on the same encoder. Keep independent views and ordinary opaque work isolated. Check growth and device limits. Audit compaction storage separately.
3. [x] **Guard VRAM and stalls.** [Plan 36 · Stage 2](archive/plan_00036_gpu_benchmark_harness.md#stage-2-results) passed simulated failures. Checkpoint A approved one supervised 256 × 256 Vulkan dense pilot.
4. [x] **Use the common harness.** Approved [Plan 36 · Stage 3](archive/plan_00036_gpu_benchmark_harness.md#stage-3--qualify-the-first-workload). [Small cases](archive/plan_00036_gpu_benchmark_harness.md#small-case-image-parity) matched the unfiltered control on both backends after scratch reuse, including two-page overlap and resize. At 512 × 512 the full grid used 17.9% more winner storage with 8 × 8 tiles and 25.2% less with 4 × 4. [1080p qualification](archive/plan_00036_gpu_benchmark_harness.md#1080p-qualification) passed on Vulkan and DX12 with 11.0% and 36.1% savings respectively for 8 × 8 and 4 × 4. The [synchronised 4K Vulkan dense pilot](archive/plan_00036_gpu_benchmark_harness.md#synchronised-4k-pilot) measured +1,510 MiB at both boundaries and +5 MiB after exit. Checkpoint B approved serially paced Vulkan and DX12 comparisons through 1920 × 1080. Keep 4K isolated.
5. [x] After Checkpoint B, rerun dense, 8 × 8 and full-grid 4 × 4 with identical pacing and rotating order. Use 60 warm-up frames and 120 valid samples per case. Separate GPU spans from serial wall latency. Record median, p95, sampled VRAM peak, scratch allocations and completion counts by backend.
6. [x] Agree the [layout to take into 3E](#3d2-layout-review).

**Decision** — Keep clipped rectangles if sparse allocation saves too little after overhead. Proceed to 3E with the best verified layout either way.

**Scratch changes for Checkpoint A · based on `fc4e057`.** The [test-only budget](../../crates/bevy_voxel_anim/src/render/indirect/hybrid.rs) checks every page with the existing visibility planner. The [fixed fixture](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible.rs) owns one buffer until it is dropped or rebuilt. Depth and masks are cleared before each page’s compute, raster and gather sequence. Both dense and sparse trials use it. Page jobs, remaps and indirect arguments remain independent and are budgeted per frame. Each construction logs requested visibility and compaction bytes and the page count.

For the interrupted two-page 4K example, the old depth request was 253.1 MiB per frame. The guarded dense pilot logged one reusable 126.63 MiB allocation including the largest mask prefix. Actual peak VRAM is unknown. The CPU test checks reversed page order, unequal mask sizes, invalid membership, growth and exact device limits. The supervised checks through 1080p found no stale-mask differences against the unfiltered controls.

##### 3D.2 paired timings

**Method · `f22d6a0`.** The [Plan 36 release executable](archive/plan_00036_gpu_benchmark_harness.md#synchronised-4k-pilot) ran the frozen mixed-opacity views on an RTX 5070 Ti, driver 617.42. Use the installed vanilla assets, `RWR_CAMERA_HDR=1` and the supervised command below. Set `RWR_SURFACE_GPU=1` for timestamp collection and unset it for serial wall latency. Each process completes before the next begins.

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

Before 3E, agree how to handle a changing pool requirement. The frozen calibration adds 10% spare capacity and cannot guarantee coverage in motion. Verify the remaining bin, sort and allocation limits before expanding scene size. Keep the [Plan 36 limits](archive/plan_00036_gpu_benchmark_harness.md#synchronised-4k-pilot) until separately reviewed.

##### Tile demand before 3E

- [x] Check candidate lists, pool size and sort addresses on the CPU. The [candidate directory](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/tiles.rs) keeps 266 overlapping draws in order or rejects the entire list when one byte short. The [pool budget](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/sparse.rs) checks both bindings, workgroup dimensions and 32-bit sample indices. These checks do not qualify larger workloads.
- [x] Measure demand across the run cycle and two camera cuts. Compare with the opening pose plus 10% and check the return to that pose.
- [x] Agree the capacity and overflow policy before using a moving pool. Never present the rejected overlay as a valid frame.

**Sizing probe · based on `e38402a`.** The [untimed test](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial.rs) freezes 12 evenly spaced phases of vanilla `running`, excluding the duplicate loop endpoint. At phase zero it also changes camera distance to 75%, then 125%, then restores the initial view. Each sample rebuilds the layout and reads only the four-byte reservation count from an intentionally undersized pool. The shader discards the overlay. This measures demand independently of a growth policy. Pixel parity and continuous playback still need 3E.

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
- [x] Compare with dense reference frames for both approved tile sizes under [Plan 36 supervision](archive/plan_00036_gpu_benchmark_harness.md#synchronised-4k-pilot). Report retry counts, growth, peak memory and limitations.

**Trial policy.** The [capacity test](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion.rs) starts deliberately undersized at one tile. On overflow, request the observed count plus 10%, rounded up. Keep the higher request through zoom-outs. Reuse the winner buffer while it fits and rebuild the directory for each pose. Cap winners plus directory at 128 MiB for this experiment, also respecting each device binding limit. This cap is separate from the Plan 36 whole-board safeguards. If a dense retry cannot fit, reject that frame. CPU tests cover exact fit, a one-byte shortfall, keeping spare slots across smaller directories, device limits and saturated arithmetic.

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

The [motion test](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous.rs) runs two pink cowboys with shared geometry and animation assets at a fixed 30 Hz simulation step. One Bevy update produces each pose. Both the compacted trial and unfiltered dense reference use that extraction. The test rebuilds the visible rectangles and tile directory and keeps the winner buffer across frames when capacity permits. A failed reservation discards the attempt before composition. The retry uses the same pose, camera and draw identities.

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

The [retention comparison](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous/retention.rs) begins with the 20 verified 3E.2 frames. Both variants then run 40 more warm-ups and 120 measured moving frames at the same camera distance. Start tracking demand after the verified opening. A full qualifying window therefore changes the buffer on timed sample 21. An empty-only window leaves the buffer alone. The CPU test checks the exact quarter boundary, pressure, interrupted windows, spare capacity and empty frames.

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

- [x] **3E.4A** — Extend the [retention fixture](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous/retention.rs) with a second zoom and repeated cycles. Test growth beyond the remembered peak, independent views and resetting history when a view is destroyed or its tile layout becomes incompatible.
- [x] **3E.4B** — Alternate rapid cuts with long holds. Compare cooldown against immediate eligibility for shrinking. Record the cooldown duration in frames and elapsed time.
- [x] **3E.4C** — Include near-plane crossings and empty coverage inside full-screen bounds. Charge prediction work to the measured frame and record how much extra memory false predictions retain.
- [ ] Run paired, order-balanced Vulkan and DX12 comparisons under [Plan 36 supervision](archive/plan_00036_gpu_benchmark_harness.md#synchronised-4k-pilot) through 1080p. Separate return-to-close-up latency from steady playback. Report median, p95 and worst frame, retries, allocations, peak and retained winner bytes, allocator totals and synchronised board readings.
- [x] Verify per-sample winners and packed output against the dense reference outside timing. Enforce the current device and 128 MiB trial limits on every request. Discard incomplete output and preserve the same-frame dense retry where it fits. Report unsupported frames explicitly.

**Review** — [Basic hybrid accepted](#3e4-decision). Defer peak decay and memory-pressure-aware shrinking.

##### 3E.4 method

The [repeated zoom fixture](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous/returns.rs) uses the [per-view policies](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/policy.rs) only in the supervised tests. The pool owns its history for the lifetime of one view and tile layout. The CPU checks cover independent pools, recreation, growth beyond a remembered peak, cooldown and the prediction threshold.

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

**Guard stop.** The reverse-order DX12 trim workload completed 649 updates and exited with code zero. The supervisor excluded it because board usage remained 286–383 MiB above its 1,896 MiB starting point during the recovery window, exceeding the 256 MiB allowance. The game process started at 00:58:47 UTC during the case (00:58:43–00:59:02 UTC). Its contribution cannot be isolated from board readings. The test's allocator dropped from 441.9 to 339.8 MiB. Both wrapper and child exited. Board usage later returned within the recovery allowance. At the user's request GPU testing stopped here. The outstanding reverse cases are DX12 trim and retain, then all five Vulkan policies.

**Trade-off.** Hybrid needed three retries instead of nine with trim, averaging only 1.3 MiB more retained storage. Cooldown saved one additional retry at a cost of 12.9 MiB more on average. Prediction avoided all retries in this trace but held 34.6 MiB more on average than hybrid. The incomplete timing series cannot establish a throughput winner.

**Reproduction.** Use the [paired timing command](#3d2-paired-timings) with `RWR_SURFACE_GPU` unset, test suffix `sparse_trial::motion::continuous::returns::repeated_zoom` and case `overlap,1920,1080,8,<policy>,<mode>`. Run `verify` separately from `time`. Use retain, trim, hybrid, cooldown and predict in that order on Vulkan then DX12, reversing both orders for the second timing round. Logs under `target/gpu-benchmark/zoom-73cc992/`. Executable SHA-256 `A668A9B3C35A0267CE9BBFED5F5A8FAA1E5E4B0E4BD4583AA73C78E7436D4A30`. Formatting, strict plugin Clippy and all 100 CPU tests passed.

##### 3E.4 decision

**21 December 2026 · Approved after `6060374`.** Use [basic hybrid](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/policy.rs) by default for per-view sparse winner storage in moving surface trials. After 60 consecutive frames below 25% utilisation, shrink to the busiest frame in that window plus 10%. Keep the allocation for an entirely empty window. Remember the largest successful sparse capacity for this view and tile layout. On overflow, retry the same frame densely if supported, then request the greater of that peak or current demand plus 10%, subject to the existing limits.

Retain, trim, cooldown and prediction remain explicit comparison options. Named comparisons start a fresh observation window after the 20 opening poses while keeping the measured peak. The production viewer is unchanged. Carry this policy into subsequent surface trials. The remaining reverse timings stay paused.

**Verification.** `cargo fmt --all --check`, `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings` and `cargo test --locked -p bevy_voxel_anim --lib --quiet` passed (101 passed, 66 ignored). The new CPU test checks window reset, one recovery from 4,910 to 31,047 slots and immediate eligibility for the next shrink window. No further GPU runs.

#### Remaining motion checks

- [ ] Repeat the fixed views, then test odd sizes, 1080p and 4K where supported. Include resize peaks and verify explicit fallback at resource limits. Complete the outstanding [Stage 1 comparisons](#stage-1--measure-the-shared-surface) alongside these runs.
- [ ] Compare matched frames with the hardware reference, including zero-alpha winners, outlines and equal-depth crossings. Record CPU layout and upload costs, GPU spans, peak allocations and median and p95 intervals against D.6 where comparable. Use current High and Medium indirect as opaque controls.

**Review** — Agree which changes to retain. Pursue Stage 4 only if crowded tiles account for enough remaining cost to justify grouping. Carry accepted variants into Stage 5 for the final comparison.

## Stage 4 — Group disjoint coverage

- [ ] Measure how often clouds share a tile without sharing any possible samples. Skip grouping when savings cannot cover the extra work. Global graph colouring alone cannot reduce the number of distinct overlapping contributors at a sample.
- [ ] Try a conservative conflict graph **within crowded tiles**. Connect two instances if their expanded rectangles or conservative coverage masks may overlap. Greedily assign the same layer only to mutually disjoint instances. Treat uncertain coverage as a conflict. Recompute on changes to pose, camera, size or effects.
- [ ] A shared layer can no longer infer the cloud from the layer number. Retain an unambiguous owner per winning sample, for example a 32-bit ID into view-wide point ranges. Check representable limits and include any extra lookup or storage cost. Keep the ungrouped tile path as a fallback.
- [ ] Compare view-wide grouping only if it reduces hardware passes or simplifies an atlas. Sequential reuse is a control for consistently depth-ordered clouds. Intersections still require independent depth ordering per sample.

## Stage 5 — Verify correctness and cost

- [ ] Compare dense, tiled and optionally grouped output against Stage 2, including rapid motion, odd resolutions, camera cuts, grazing overlaps, animated outline expansion and depth ties. Verify cloud identity survives compaction, slot reuse and repeated model instances.
- [ ] Record allocated and occupied bytes, peak tile overlap, directory and bin costs, clears, dispatches, synchronisation, per-pass time and frame-time variation. Include sparse and dense scenes at 1080p and 4K. Compare the same inputs with grouping disabled.
- [ ] Compare against [Plan 25 · overlapping transparency](plan_00025_compute_rasterisation.md#94--investigate-overlapping-transparency). Record the maximum supported overlap and visible behaviour on overflow. Test opaque blockers and ordinary Bevy transparency independently.

**Checkpoint B** — Retain the simplest strategy that preserves the required images and meets the measured budget. Keep allocation policy inside the renderer so changing storage never requires an author to repack a point cloud.

**Deferred options** — Revisit narrower IDs only if bandwidth warrants it. A 16-bit local ID with one layer bit and zero reserved fits 32,767 complete point pairs. Require a lossless 32-bit fallback.
