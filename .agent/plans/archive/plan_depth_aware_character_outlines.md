# Depth-aware character outlines

**Status** — All five phases complete · Bevy 0.20.1 · Option A, depth-biased billboards

The original main camera cleared depth between passes, allowing distant characters to paint over nearer outlines. Both draws now share a single camera and depth buffer. Only the outline depth moves away from the camera.

The renderer preserves the outer silhouette **and visible internal contours where limbs cross the body**. The selected 2.5-unit depth bias suppresses voxel seams at the cost of some shallow overlap edges, even between different characters.

## Progress

Complete each phase independently. Record the evidence and update the status before committing each step.

| Phase | Deliverable | Status |
| --- | --- | --- |
| 1 | Reproducible scenes and baseline | Complete |
| 2 | Shared-depth rendering prototype | Complete |
| 3 | Bias tuning and visual acceptance | Complete |
| 4 | Single-camera cleanup and documentation | Complete |
| 5 | Regression and performance checks | Complete |

## Phase 1 — Capture the current renderer

- [x] Fix the models, transforms, clip, paused time, camera, window size and MSAA for each scene. Record reproduction instructions and capture reference images.
- [x] Reproduce the missing foreground outline in LAB BENCH. Include a controlled pair of overlapping characters and swap which one is nearer.
- [x] Capture a single character with an arm crossing the torso, crossed legs, a flat surface and a sloped surface. Include close, distant and oblique views.
- [x] Run both Phase 5 benchmarks before changing the renderer. Record the revision and baseline timings.

**Acceptance** — Each scene can be recreated at the same pose and viewpoint. The references show the existing occlusion bug and establish the outer silhouette and colour to preserve.

Suggested commit — `Establish visual and performance baselines for depth-biased outlines`

### Reference evidence

The [eight baseline images and reproduction instructions](../../../docs/outline-baseline/README.md) cover the full catalogue, the depth swap and five single-character views. Two consecutive capture runs produced byte-identical PNGs. The [grid](../../../docs/outline-baseline/grid.png) and [agent in front](../../../docs/outline-baseline/agent-front.png) show the missing foreground contour.

Release baseline at `4b3b029` on an RTX 5070 Ti, Vulkan driver 617.42. Both runs used 267 models, `running`, 800 × 600, AutoNoVsync, default MSAA and sticks off. The benchmark warmed up for 120 frames, sampled 750 frames per playback state and measured 10 transition cycles with 15 settle frames. Both runs reported 400,500 playing material writes and zero paused writes. See Phase 5 for the timings.

## Phase 2 — Prototype shared-depth billboards

### Camera and materials

- [x] Add a temporary development switch between the original setup and the prototype. Activate only one path at a time.
- [x] In the prototype, use one camera with normal colour and depth clearing. Include the main and outline children in that view. Disable the old outline camera and its projection synchronisation.
- [x] Keep both draws opaque, with depth testing and depth writes enabled against the same attachment. Retain Bevy's reverse-Z convention. Check both submission orders so the result does not depend on opaque sorting.
- [x] Replace the trailing `_pad: u32` in [SkinnedUniforms](../../../src/plugins/voxel_anim/material.rs) and the [embedded shader](../../../src/plugins/voxel_anim/skinned_billboard.wesl) with `outline_depth_offset: f32`. Start at 1.0 world unit. Verify the Rust and WESL layouts still agree.

### Shader

- [x] Keep the existing skinning, model transform and billboard expansion. Preserve `point_size = 1.5` and `outline_offset = 0.2` while tuning depth.
- [x] Compute the original clip position for each corner. For outline vertices only, project a second position displaced along camera forward (negative camera-local Z) by the nonnegative world-space offset.
- [x] Apply only the displaced depth. Set the output clip Z to `(biased_clip.z / biased_clip.w) * original_clip.w` while preserving the original X, Y and W. Guard invalid projection denominators and preserve clipping behind the camera.
- [x] Check near and far plane behaviour. Keeping the original projected footprint avoids shrinking or shifting outlines near screen edges. Verify the existing animated bounds still cover all visible corners.

**Acceptance** — A single camera renders both draws. A nearer body covers a distant outline and a sufficiently separated foreground outline survives over a distant body. The main voxel positions and colours are unchanged.

Suggested commit — `Prototype shared-depth voxel outlines with a world-space depth offset`

### Prototype evidence

Phase 4 retired the temporary comparison feature. Run `cargo dev` for the single-camera renderer. Use the [capture instructions](../../../docs/outline-baseline/README.md) to compare the same eight scenes.

- At 1.0 world unit, the near character retains its contour in both depth-swap views. The agent's forearm is outlined over the torso. The grid also shows visible foreground edges.
- All eight legacy captures matched the Phase 1 PNGs byte-for-byte. Temporarily exchanging the two material roles in the shared-depth draw slots produced identical PNGs to the normal prototype. The experiment was removed and the captures repeated.
- Both configurations passed 44 library tests and three Rustdoc examples, including camera switching, animated bounds, uniform packing and a CPU reference check of reverse-Z depth and clipping. Only clip Z changes, so the existing world-space corner bounds still apply.
- **Phase 3 follow-up** — Dotted seams remain along the arm and trousers, with visible steps on the oblique cap and shoulders. Compare bias settings in motion before accepting a final value.

## Phase 3 — Tune internal contours

- [x] Compare offsets of 0.5, 1.0 and 1.5 world units in the Phase 1 scenes. Use zero only as a diagnostic for depth ties. Keep outline width fixed.
- [x] Inspect paused frames and moving clips while orbiting and zooming. Check running, crouching, cross-fades and close contact between characters.
- [x] Record captures and observations below. Identify the smallest offset that clears distracting seams, then select the preferred appearance after visual review.
- [x] If no setting passes, keep the original path available and record the failing views before revisiting the approach. Do not proceed to cleanup until the visual checks pass.

| Scene | Expected result |
| --- | --- |
| Character against empty background | Continuous silhouette with the original width |
| Arm in front of torso or one leg crossing another | A clear contour where depth separation exceeds the bias |
| Flat or gently sloped body surface | No distracting grid of individual voxel borders |
| Near character against a distant character | Foreground outline remains visible over the background |
| Distant outline behind a nearer body | No bleed-through |
| Two overlapping outline bands | Nearer band wins for equal bias |
| Orbit, zoom and motion | No obvious shimmering or sideways drift |

| Offset | Internal edges | Surface noise | Overlap and motion | Capture |
| ---: | --- | --- | --- | --- |
| 0.5 | Excessive | Individual voxels outlined | Grid pattern distracts during orbit | Local only |
| 1.0 | Strong | Dashes on arm and trousers | Moving seams on limbs | Local only |
| 1.5 | Clear | Dots across cap and forearm | Cleaner running pose, visible stepping | Local only |
| 1.75 | Clear | Dotted cap remains | Similar to 1.5 | [Cap](../../../docs/outline-tuning/oblique-1.75.png) |
| 2.0 | Clear | Short vertical marks on cap | Some seams during orbit | [Cap](../../../docs/outline-tuning/oblique-2.png) |
| 2.25 | Clear | No repeating cap seams | Keeps deeper overlaps readable | [Cap](../../../docs/outline-tuning/oblique-2.25.png) |
| **2.5** | **Fewer shallow edges** | **Clean surfaces** | **Less separation at close contact** | [Cap](../../../docs/outline-tuning/oblique-2.5.png) |

Selected **2.5 world units** after visual review. The 2.25 setting cleared the repeating cap seams, but the cleaner appearance at 2.5 was preferred despite the loss of some shallow contours. Billboard width stays at 1.5 and outline expansion at 0.2 per side. A surface within 2.5 units of the outline source along camera depth can hide its edge, including between different characters. Individual pixels may still change as the camera crosses that threshold.

Compared the eight fixed views at each offset and sampled an orbit and zoom during running, a [cross-fade](../../../docs/outline-tuning/m18.png) to crouch still and [close contact](../../../docs/outline-tuning/m38.png) with the panda. The normal capture example reproduced all eight selected images byte-for-byte, including the [forearm](../../../docs/outline-tuning/close.png), [crossed legs](../../../docs/outline-tuning/crossed.png) and [LAB BENCH grid](../../../docs/outline-tuning/grid.png).

**Acceptance** — Record the chosen default, visual evidence and any limits for shallow overlaps. Confirm the result in single-model and LAB BENCH modes.

Suggested commit — `Tune outline depth bias for clean silhouettes and internal contours`

## Phase 4 — Retire the outline camera

- [x] Remove the original rendering path, temporary switch, `OutlineCamera`, projection synchronisation and obsolete camera ordering.
- [x] Put both render children on the normal scene layer. Remove outline-only layer routing. Keep separate materials and per-pass bounds.
- [x] Retain one scene camera across orbit and free-camera modes. Check that skeleton gizmos render once, and the HUD and search remain above the scene.
- [x] Update camera and spawn tests, plugin Rustdoc and [README examples](../../../README.md). Document the single-camera setup, migration from layer 1, and the distinction between outline width and depth offset.
- [x] Keep the public character spawning API unchanged. Document the renamed public uniform field for callers using struct literals.

**Acceptance** — Repeated LAB BENCH toggles preserve controls, projection, outlines and UI. A minimal application using `VoxelAnimPlugin` displays outlined characters with one standard scene camera.

Suggested commit — `Remove the dedicated outline camera and simplify viewer setup`

All eight captures matched the Phase 3 images at 2.5 world units byte-for-byte. The headless grid tests verify one camera with normal clearing and two default-layer draws per character across repeated mode switches. All 44 library tests and three Rustdoc examples passed.

## Phase 5 — Verify the final renderer

### Visual and automated checks

- [x] Repeat the Phase 3 visual checks after cleanup. Compare with Phase 1 captures, allowing the intended internal contours and corrected overlaps.
- [x] Check the full 267-model grid, bind poses, animated poses, bone colours, skinning bypass and skeleton gizmos.
- [x] Resize the window and move characters across every frustum edge. Inspect near and far clipping and test MSAA on and off.
- [x] Test that the main draw has unchanged depth, positive bias moves outline depth farther under reverse-Z, and projected X/Y stay fixed for off-centre corners.
- [x] Run the headless suite, Rustdoc examples, installed catalogue test, Clippy and formatting checks.
- [x] Verify the standalone release executable without an external assets directory and with the embedded fallback active.

```powershell
cargo test
cargo test --lib installed_catalog_and_grid -- --ignored --nocapture
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

### Release benchmarks

Use identical hardware, release settings, window size, VSync, MSAA, model count, clip and camera positions in Phases 1 and 5.

```powershell
cargo run --release -- --benchmark --standard
cargo run --release -- --benchmark --standard --partial-grid
```

Standard retains the original 120 warmup frames. Phase 1 used 750 samples per state and 15 settling frames. Standard now uses 500 samples and 30 settling frames. Record that difference when comparing historical results. For a controlled comparison, rerun the original renderer with the current Standard preset before switching renderers.

Record milliseconds and percentage changes against baseline. Entry and exit use the benchmark's five-frame totals.

| View | Scenario | Baseline median | New median | Median change | Baseline p95 | New p95 | p95 change |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Full | Playing | 15.455 | 15.420 | -0.2% | 17.445 | 16.585 | -4.9% |
| Full | Paused | 8.519 | 8.476 | -0.5% | 9.167 | 9.304 | 1.5% |
| Full | Entry | 51.164 | 49.430 | -3.4% | 56.724 | 52.220 | -7.9% |
| Full | Exit | 14.001 | 12.418 | -11.3% | 17.351 | 13.200 | -23.9% |
| Partial | Playing | 11.827 | 11.563 | -2.2% | 14.646 | 12.402 | -15.3% |
| Partial | Paused | 6.309 | 5.854 | -7.2% | 6.965 | 6.674 | -4.2% |
| Partial | Entry | 37.400 | 36.051 | -3.6% | 38.741 | 36.339 | -6.2% |
| Partial | Exit | 12.152 | 10.177 | -16.3% | 13.415 | 11.967 | -10.8% |

The table above compares Phase 1 with the verified repeat run at `7a1e81b`. For the same-preset comparison with `79fde0e`, see the [performance backlog](../../planning_backlog.md#single-camera-outlines-2026-12-14).

### Verification evidence — 2026-12-14

- All eight reference PNGs matched the 2.5-unit Phase 3 captures byte-for-byte. Compared with Phase 1, foreground contours survive both depth swaps and the agent's forearm separates from the torso. Shallow overlaps can still lose an edge within the bias distance.
- Inspected the full grid, bat costume, running, cross-fade to crouch, close contact, orbit and zoom. Checked sticks, bone colours and bind pose. Temporary isolation via hidden roots still showed their debug sticks, since the debug system queries all skeletons. This does not affect voxel visibility.
- All 21 fixed captures matched with frustum culling enabled and disabled, including four screen edges, 800×600 and 960×540, MSAA 4× and off. The near plane clipped the model and a character behind the camera disappeared. The perspective view still showed a character beyond the nominal far distance with or without culling. Bevy uses infinite reverse-Z and skips the far plane in this visibility test. There is no hard far cutoff in this configuration.
- The library suite passed 44 tests including installed catalogue, animated bounds, uniform packing and reverse-Z projection checks. Three Rustdoc examples, Clippy and formatting passed. No GPU validation errors appeared.
- Launched the release executable alone in an isolated folder with `--rwr-dir missing-directory`. Two window captures 400 ms apart showed different poses of the embedded Xmas agent playing `dancing, flossing`. The missing-directory diagnostic was expected.

- [x] Record revisions, conditions and results in the [performance backlog](../../planning_backlog.md). Investigate regressions exceeding 10%.
- [x] Check resource use across repeated grid toggles and confirm zero unchanged material writes while paused.

**Acceptance** — All regression checks pass without GPU validation errors. Performance changes and visual trade-offs are documented.

Suggested commit — `Validate shared-depth outlines and record benchmark results`

## Constraints across all phases

- Keep the existing two billboard draws. No character-ID texture, stencil attachment, custom render schedule or full-screen post-processing pass is required.
- Preserve animated frustum culling, cached geometry, explicit model-local point indices and unchanged material upload optimisations.
- Keep shaders embedded and preserve independent character transforms, playback and outline settings.

## Implementation notes

| Phase | Finding or decision | Evidence or resolution |
| --- | --- | --- |
| | | |
