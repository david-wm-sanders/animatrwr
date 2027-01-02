# animatrwr — Enhanced outlines and visual effects

**Handover** — Complete · Checkpoint C approved. Ship the opt-in [4–16 px selection glow](#viewer-glow-scaling-trial) on High and Ultra. Investigate [intermittent Ultra LAB BENCH popping in Plan 41](../plan_00041_smooth_gpu_indirect_and_model_fades.md#high-versus-ultra-near-camera-pop). One [skeleton-only export failure](#6d--regression-checks-and-adoption) remains unexplained. Revisit the [slow-pan transition](#3e--motion) later.

Can a subtle halo make a selected character easier to follow without obscuring its silhouette, leaking through scenery or making distant crowds harder to read? Start with one actor, then test adjacent and overlapping effects. Keep Enhanced opt-in and give Standard users a path with no extra work or allocations when effects are off.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Recover the visual reference](#stage-1--recover-the-visual-reference) | [Complete](#stage-1-evidence) · Checkpoint A approved |
| 2 | [One selected actor](#stage-2--one-selected-actor) | [Complete](#stage-2-evidence) · Distance plus blur preferred |
| 3 | [Depth, overlap and motion](#stage-3--depth-overlap-and-motion) | Complete · Checkpoint B approved |
| 4 | [F12 and Photographrwr](#stage-4--f12-and-photographrwr) | Complete · [Export checks](#stage-4-evidence) |
| 5 | [Controls and accessibility](#stage-5--controls-and-accessibility) | Complete · Viewer review passed |
| 6A | [Production blending and disabled baseline](#6a--production-blending-and-disabled-baseline) | Complete · [Results](#6a-evidence) |
| 6B | [Active effects](#6b--active-effects) | Complete · [Results](#6b-results) |
| 6C | [Optimisation and recovery](#6c--optimisation-and-recovery) | Complete · [Results](#6c-results) |
| 6C.1 | [Deferred MSAA resolve](#6c1--deferred-msaa-resolve) | [Complete](#6c1d-results) · Deferred resolves approved |
| 6D | [Regression checks and adoption](#6d--regression-checks-and-adoption) | Complete · Checkpoint C approved |

## Stage 1 — Recover the visual reference

- [x] Trace [Plan 33](plan_00033_screen_space_outlines.md#stage-10-results), its historical fixtures and the remaining [contour shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl). Identify which glow code still compiles in the shipping pipelines. Use the retired experiment revision only to recover missing evidence.
- [x] Freeze a cowboy, panda, overlapping pair and a distant LAB BENCH selection. Save Standard references with pose, camera, dimensions, backend and decoded RGBA hashes. Include a bright background and a dark one.
- [x] Compare a solid selection halo, a soft glow and a short damage pulse. Propose the first effect, screen width and behaviour through a partially faded actor for Checkpoint A.

**Checkpoint A approved** — Start with a steady per-character selection glow on High and Ultra. Keep the existing graphics profiles in [Plan 27](../plan_00027_point_cloud_render_strategies.md#25d--review-promotion).

### Stage 1 evidence

All 12 original PNGs in `renders/glow-2bffe5c/` matched the [Plan 33 SHA-256 records](../ref/plan_00033_glow_captures.csv) using `Get-FileHash`. No rebuild needed. The approved wide effect C used half-resolution Euclidean jump flooding, Gaussian falloff, separable blur and bilinear reconstruction. [Plan 33's final cost comparison](plan_00033_screen_space_outlines.md#stage-10-results) excluded that effect.

[High](../../../crates/bevy_animated_pointclouds/src/render/indirect/standard/filter.rs) and [Ultra](../../../crates/bevy_animated_pointclouds/src/render/raster/pipelines.rs) both select `RINGS` and `VIEW_BATCH` without `GLOW`. The [remaining shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) has a small local five-tap blur branch. The batched style uses the glow word for crease strength. The [binding tests](../../../crates/bevy_voxel_anim/src/render/raster/tests/scale/bindings.rs) still exercise non-batched variants. Turning on a flag alone cannot restore C.

### Visual comparison

The [capture fixture](../ref/plan_00046_capture.rs) freezes the real offscreen viewer in `game/vanilla` with local `running` at 0.20 s. High and Ultra each rendered 14 RGBA8 frames per backend at 800 × 600, 4× MSAA and 45° vertical FOV on an RTX 5070 Ti. Both backgrounds use sRGB, dark `#21232c` and light `#efebde`. The HUD is hidden.

| Scene | Camera and actor positions | Review finding |
| --- | --- | --- |
| Cowboy and panda | Camera (0, 27.5, 102) looking down −Z. Each at the origin. | A 3 px solid ring is distinct against light ground. The soft glow keeps the edge of the hat and the black contour easy to follow. |
| Overlap | Same camera. Cowboy (−9, 0, 0), panda (10, 0, −34). Capture both and each alone. | Select the rear panda and vary front opacity. Full strength through the cowboy would hide the separation around his hand. |
| LAB BENCH | 274 actors, grid camera (1256.9375, 1574.5, 1256.9375), quaternion (−0.32379538, 0.35841084, 0.13412043, 0.8652803). Repeat without the cowboy at (65, 0, 65). | The 9 × 13 px selection needs a smaller radius. Compare the 4× crop with Full frame. A 6 px glow draws attention without recolouring neighbouring bodies. |

All four supervised runs and the Vulkan High pilot completed both boundaries and recovered. Every readback required a complete profile report. All 28 Vulkan/DX12 pairs matched exactly within their profile. **Keep separate High and Ultra controls.** Across profiles, the cowboy differed at 11 pixels, panda 35, pair 27 and grid 2,581 of 480,000 on either background. These differences exist in Standard before any effects. Keep the [56 decoded RGBA hashes](../ref/plan_00046_hashes.csv) as the baseline.

The [browser study](../ref/plan_00046_review.html) uses resolved masks from the isolated actors and the grid difference. It previews a full-resolution ring, half-resolution Euclidean jump flood with Gaussian falloff, five-tap separable blur and bilinear reconstruction, and a 420 ms hit. It blends in linear light. The opacity slider mixes the opaque pair and the rear-only capture. This approximates ordered composition. Only the hit animates. Moving geometry, scene depth, subpixel coverage and GPU cost still need the later stages.

**Checks.** Headless Edge passed all 32 combinations of scene, background, backend and profile. Checked Standard against captured bytes, preservation of selected bodies and the opaque foreground, the hidden endpoint, partial fade and pulse peak and return. Inspected the cowboy, bright panda, grid and both overlap selections. Regeneration reproduced the standalone page and manifest byte for byte.

**Approved visual target.** Start with a 12 px falloff radius up close and 6 px in the distant grid at 75% strength. Use these presets to evaluate the prototype before choosing a distance curve. Keep full-resolution Standard ink. Opaque foreground blocks the rear glow. A partially faded foreground transmits the rear contribution in proportion to its transparency. Keep the solid ring as a high-contrast alternative and the pulse for later.

### Reproduce the review

Use the [GPU supervisor](../../skills/benchmark-lab-bench/SKILL.md#register-a-new-workload) for one process at a time. Check existing hashes before regenerating frames. On the reviewed revision, temporarily add the following line after `mod sweep;` in [the viewer raster tests](../../../src/plugins/viewer/tests/offscreen/colour/raster.rs), then remove that line after building.

```rust
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/.agent/plans/ref/plan_00046_capture.rs"));
```

Build with `cargo test --locked --offline --release -p animatrwr --lib --no-run`. Set `$exe` to the printed test executable (reviewed SHA-256 prefix `D045164823A82A8D`), `RWR_DIR` to the installed game root and put the Windows SDK x64 DXC directory on PATH. Use a fresh root for a repeat. Run the single-frame pilot first and check the supervisor report before proceeding. Stop on a failed run.

```powershell
$root = 'target/gpu-benchmark/46a'
$env:WGPU_DX12_COMPILER = 'dxc'
foreach ($run in 'vulkan-high-pilot','vulkan-high','vulkan-ultra','dx12-high','dx12-ultra') {
    $api, $profile = $run.Split('-')[0..1]
    $env:RWR_VIEW_PROFILE = $profile
    if ($run.EndsWith('pilot')) { $env:RWR_46_PILOT = '1' }
    else { Remove-Item Env:RWR_46_PILOT -ErrorAction SilentlyContinue }
    $out = "$root/$run"
    $env:RWR_CAMERA_OUTPUT = Join-Path $PWD "$out/images"
    python -B tools/gpu-benchmark/supervise.py --case "46-$run" --backend $api `
        --peak-mib 4096 --resize-mib 0 --reserve-mib 2048 --deadline 180 --output $out -- `
        $exe outline_selection_reference --ignored --nocapture --test-threads=1
    if ($LASTEXITCODE) { throw "Inspect $out" }
    $r = Get-Content "$out/result.json" -Raw | ConvertFrom-Json
    if (!$r.recovered -or $r.stop_reason -or !$r.boundaries.before -or !$r.boundaries.after) { throw $run }
}
node .agent/plans/ref/plan_00046_review.cjs $root renders/outline-46
```

The [builder](../ref/plan_00046_review.cjs) uses Node 24 built-ins and writes a fresh, self-contained `index.html` and `hashes.csv`. Compare the latter with the reference before accepting a new baseline. No server or installed game is needed for the built page.

## Stage 2 — One selected actor

- [x] Reuse Standard’s surface ownership, depth and full-resolution ink. Keep black interior creases and independent exterior colour. Store effect properties per actor, separately from point records.
- [x] Start with the approved half-resolution Euclidean jump flood, Gaussian falloff, separable blur and bilinear reconstruction. Compare with an unblurred control. Restrict dispatch to affected bounds plus the full halo and blur radius.
- [x] Specify linear premultiplied colour and coverage at each boundary. Keep solid contours sharp. Verify that disabling the effect restores the exact Standard image and releases unused scratch storage.

### Stage 2 prototype

Attach [`VoxelSelectionGlow`](../../../crates/bevy_animated_pointclouds/src/render/glow.rs) to one actor root. Default strength is 75% with a cyan tint, 12 px radius and smoothing enabled. The grid fixture sets 6 px explicitly. Removing the component, zero strength, zero radius, multiple selections or an ineligible actor leaves Standard alone. There is no new viewer control or export option.

1. Read the opaque Standard winners. High identifies the hardware slot and Ultra identifies the draw through its winning point. A half-resolution cell takes the nearest selected body sample among four pixels × four MSAA samples. Match its depth to the presented surface so background geometry cannot seed through an opaque wall.
2. The [selection shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/selection.wesl) jumps 8, 4, 2 and 1 half-texels between two pages. Gaussian falloff produces scalar coverage. The unblurred control skips both binomial passes. Stage 2 used five taps per axis and Stage 3A adopted seven. Both variants reconstruct coverage bilinearly. Neither filters scene colour.
3. Convert the tint to linear RGB, premultiply by strength and multiply all four channels by coverage. Blend over the linear RGBA16F target with reverse-depth testing and no depth writes. Skip each occupied Standard sample, including exterior ink. Draw the private fade afterwards. Stage 3 will test depth boundaries and moving owners.

### Stage 2 evidence

The [fixture](../ref/plan_00046_capture.rs) used the Stage 1 cameras and actors. A three-frame Vulkan High pilot preceded four supervised runs of 38 captures each. All five passed the memory and recovery guards. All 76 pairs matched byte for byte across Vulkan and DX12 within their respective profiles. All 56 Standard hashes matched [Stage 1](../ref/plan_00046_hashes.csv), including 48 removals and eight unselected grid controls. Each selected scene differed from Standard and its unblurred control.

The work rectangle projects the posed bounds and adds the radius plus 8 px for filtering and alignment. Missing bounds or a camera-plane crossing conservatively use the full viewport. The two half-resolution pages use 16 bytes per half-resolution cell in total, plus a 64-byte uniform. They can grow while active. Both named allocations disappeared after each removal. Reported live allocations for the dark cowboy were about 539 kB on Vulkan and 655 kB on DX12, dropping to 9 kB and 131 kB respectively for the grid selection. These are allocator readings, not whole-device VRAM or timing results.

The blur softens the steps around the hat and the distant cowboy while keeping the crease and silhouette ink sharp. The glow is subtler against light ground. The rear panda does not tint the foreground cowboy. This prototype protects **all** occupied samples, including actors behind the selection. It picks the nearest contributing depth for the filtered field. Check this conservative policy against a depth-aware reference in Stage 3.

To repeat the five-tap baseline, use revision `e50f653` and follow [Stage 1](#reproduce-the-review) with `$env:RWR_46_GLOW='1'`, a fresh output root such as `target/gpu-benchmark/46b`, and expect three pilot frames and 38 frames per complete case. Inspect the `selection` log lines for positive live bytes and zero remaining after removal. Remove the temporary include and environment flag afterwards. The [GPU comparison](../ref/plan_00046_selection.html) only displays captured pixels. Its builder checks the original hashes before writing a new page.

```powershell
node .agent/plans/ref/plan_00046_review.cjs target/gpu-benchmark/46b renders/outline-46-selection --selection
cargo test --offline --locked --release -p bevy_voxel_anim --lib
cargo clippy --offline --locked -p bevy_voxel_anim --tests -- -D warnings
```

The release library suite passed 291 tests with 137 ignored. This includes both WESL binding variants and conservative bounds at odd viewport edges. Strict Clippy passed. The supervised runs above exercised the separate ignored viewer fixture. Interactive checks and performance measurements remain outside this stage.

## Stage 3 — Depth, overlap and motion

### 3A — Compare blur widths

- [x] Isolate the five-, seven- and nine-tap binomial filters in the supervised [visual fixture](../ref/plan_00046_capture.rs). Use the same work rectangle, scene, tint, radius and strength for all three.
- [x] Match five-tap captures to Stage 2 and check Standard after removing each effect. Compare Vulkan and DX12 on High and Ultra.
- [x] Inspect the near cowboy, panda, overlap and distant grid on both backgrounds. Compare the three kernels in the offline reviewer before choosing a default.
- [x] Adopt seven taps for the opt-in glow on High and Ultra. Verify the integrated filter against the approved images without a shader override.

Each horizontal and vertical pass uses a normalised binomial filter on the same half-resolution coverage field. The wider kernels change the spread of the glow, leaving the distance falloff, depth rule and sharp ink untouched. All three use 75% strength with a 12 px radius near the camera and 6 px in the grid.

| Taps per axis | Weights from edge to centre, mirrored | Divisor | Blur reads per half-resolution cell | Standard deviation in screen pixels per axis |
| ---: | --- | ---: | ---: | ---: |
| 5 | 1, 4, 6 | 16 | 10 | 2.00 |
| 7 | 1, 6, 15, 20 | 64 | 14 | 2.45 |
| 9 | 1, 8, 28, 56, 70 | 256 | 18 | 2.83 |

The read counts cover the two blur passes only. The spread describes the filter before bilinear reconstruction. Neither predicts whole-frame cost.

**Seven taps approved** — Seven taps soften the steps around the hat and shoulders. Nine spread the halo farther, most clearly in the grid, where the bright core is already small. On Vulkan High with dark ground, 307, 336 and 363 grid pixels respectively gained at least 30 green levels over Standard in the resolved RGBA8 captures. The peak increase fell from 142 to 137 to 133. This is a spatial comparison of the cyan glow, not a perceptual brightness measure. Black contours stayed distinct on both backgrounds.

The [reviewer](../ref/plan_00046_selection.html) opens with matched crops. Press **5**, **7** or **9** to compare full frames, **0** for Standard and **C** for crops. Magnify crops shows the hat and shoulders at 3× or the grid at 12×.

**Verification** — One pilot and 12 full serial cases passed on an RTX 5070 Ti, driver 617.42. All recovered under the Stage 1 guard settings with peak sampled board growth of 662 MiB. The 32 five-tap images matched the Stage 2 hashes. All 96 post-removal images matched Stage 1 and all 96 named scratch checks returned to zero. All 48 glow pairs were byte-identical across APIs within each profile. The offline page decoded all 128 unique capture slots and opened in headless Edge. The SHA-256 of the generated `hashes.csv` was `AB836EE17E74B7671BCC1A86379364C2C5E252250605900FFD954906C65DBA44`.

**Reproduction.** Temporarily include the [fixture](../ref/plan_00046_capture.rs) as in [Stage 1](#reproduce-the-review) and change `radius.ceil() + 10.` to `radius.ceil() + 12.` in [the projected bounds](../../../crates/bevy_animated_pointclouds/src/render/glow.rs) for the three-way comparison. This allows four half-resolution texels per side plus reconstruction and seed padding. Build once and revert both temporary edits. The fixture uses the embedded seven-tap shader directly and substitutes the five- and nine-tap filters only for their respective trials. Each process runs one kernel.

Use the same supervisor settings and game root as Stage 1 with a fresh root such as `target/gpu-benchmark/46c`. For each backend and profile, set `$env:RWR_46_TAPS` to `5`, `7` or `9` and name the case directory `<backend>-<profile>-<taps>`. Use a separate nine-tap Vulkan High pilot with `RWR_46_PILOT=1` first. Expect two pilot frames and 16 frames per full case. Compare each five-tap image with the corresponding `-blur` hash in the Stage 2 manifest. Unset both variables after testing.

```powershell
node .agent/plans/ref/plan_00046_review.cjs target/gpu-benchmark/46c renders/outline-46-blur --blur
```

**Integration check** — With `RWR_46_TAPS=7` and the normal 10 px filter margin, the pilot and four full cases under `target/gpu-benchmark/46d` passed on both APIs. All 32 selected frames matched the approved seven-tap hashes and all 32 removals restored Standard with zero live selection allocations. Peak sampled board growth was 536 MiB. The release library suite passed 291 tests with 137 ignored. Formatting and strict Clippy passed. The glow remains opt-in.

### 3B — Two simultaneous glow owners

- [x] Admit up to two opaque selections per view after visibility and fade routing. Use stable root order across the two producers. Keep each radius, colour and filtered coverage separate.
- [x] Scissor both draws to the individual work rectangles. Order the two contributions per pixel where they overlap, preserving each contribution's hardware depth test and the four Standard ink samples.
- [x] Compare against independent captures of each glow with the same geometry. Reverse foreground depth and insertion order. Check separated actors, a clipped edge, removal and third-owner admission.
- [x] Confirm single-owner captures still match 3A on High and Ultra.

**Ownership** — Both producers map their visible opaque draws back to the same actor roots. High supplies the hardware slot and Ultra supplies the current raster draw index. Each view keeps the first two distinct eligible roots in entity order. Two independent [fields](../../../crates/bevy_animated_pointclouds/src/render/glow.rs) cost one pair of half-resolution pages per selected actor. They avoid propagating a single nearest colour through the blur. A narrow nearby effect cannot displace a wider one during the distance search.

Only pixels inside both rectangles need both glows. The [shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/selection.wesl) presents the farther filtered depth first, then the nearer one, using premultiplied blending without writing depth. Equal depths put the later root on top. Each draw retains its own scissor. Standard body and ink samples remain protected.

**Limit** — Two is a per-view cap for this experiment. A third eligible actor can lose its halo even in a separate part of the view. A fully occluded actor can also occupy a slot. For example, if the first two roots are behind a wall, a third visible selection gets no glow. An effect falling out of the eligible set can then change the admitted pair. Review per-region admission or explicit selection priorities before supporting crowds of effects.

**Reference** — Freeze both bodies in every shot. Select the cowboy in red at 12 px and the panda in cyan at 8 px, both at 75% strength. Use the separate captures to recover the two coverages in linear light on clear background pixels. Compare the expected back-to-front result with the GPU pair in both depth orders. Count pixels where the reverse order exceeds the two-code-value tolerance to ensure the scene distinguishes the two. A resolved image cannot establish per-sample correctness at mixed MSAA edges.

**Results** — Vulkan and DX12 matched byte for byte across all 56 pairs of 800 × 600 captures on High and Ultra. Reversing component insertion, returning to one owner and removing both restored the corresponding captures exactly. The separated and clipped scenes matched the individual contributions exactly, including 74 affected pixels on the left edge. All 32 single-owner and 32 Standard controls matched the 3A hashes. The third-owner check is a Rust admission test.

| Foreground | Clear pixels with both glows | Largest RGB error in 8-bit levels | Pixels failing if reversed |
| --- | ---: | ---: | ---: |
| Cowboy | 1,352 | 1 | 710 |
| Panda | 1,190 | 1 | 342 |

**Repeat** — On the 3B working tree based on `f468f7f`, use the [Stage 1 inclusion and supervisor](#reproduce-the-review) with the unmodified seven-tap kernel. Set `RWR_46_PAIR=1` and run `outline_selection_reference` for each profile and API in `target/gpu-benchmark/46e/<backend>-<profile>`. Use the pilot first. Clear the pair flag and set `RWR_46_TAPS=7` for the 3A controls under `46f`. Both pilots and all eight full runs recovered. Peak sampled board growth ranged from 439 to 478 MiB. Release library tests passed (292 passed, 137 ignored), as did formatting and strict crate Clippy.

Build a fresh reviewer with `node .agent/plans/ref/plan_00046_review.cjs target/gpu-benchmark/46e renders/outline-46-pair --pair`. The generated manifest SHA-256 was `4D1BEB97FA6BC81960F365AA2DF438E7EE4A8F124899F022824C141F69953433`. Headless Edge displayed the comparison. Use **1**, **2** and **3** for red, cyan and both, **0** for Standard and **C** for crops.

### 3C — Depth and occlusion

- [x] Test a crossing pair, a foreground wall and screen edges at 4× MSAA.
- [x] Inspect pixel (389, 282) in the panda-front case on each sample. Cyan alone resolved to Standard there. Red alone gave RGB (174, 80, 6) and both gave (174, 81, 8).
- [x] Check occlusion at each sample and prevent glow bleeding through opaque surfaces. Leave the independent translucent surfaces and [transparency requirements](../../../crates/bevy_voxel_anim/docs/render-architecture.md) intact for 3D.

**Method** — Freeze the Stage 3B pair at 800 × 600. Bevy's 4× colour attachment only permits rendering. After each ordinary capture, [replay the halo draws](../ref/plan_00046_samples.rs) on transparent RGBA16F with the original pipeline, bindings, scissors and live depth. Extract the red and cyan contributions, scene depth and Standard ink at all 1,920,000 samples. This isolates the halo before resolve and leaves the main colour attachment alone. Compare the ordinary screenshots separately.

**Panda edge** — On both APIs and profiles, three samples contained ink and received neither glow. Only sample 2 was open. Its red contribution was 0.692871 alone and 0.691895 behind cyan. Cyan contributed 0.001558 both alone and over red. This explains the apparent discrepancy. The three covered samples have zero blue. The open sample starts with sRGB blue 44. Blending in linear light, averaging the four samples and encoding back to sRGB predicts the observed blue values.

| Underneath cyan | Without cyan | With cyan | Rounded blue |
| --- | ---: | ---: | --- |
| Background | 18.54 | 19.34 | 19 → 19 |
| Red glow | 6.37 | 7.65 | 6 → 8 |

**Opaque geometry** — Across 7,885 overlapping samples in the panda-front scene, the largest absolute error against independent red and cyan contributions in linear light was 0.000376. All Standard ink samples blocked the glow. The left-edge crop touched the left boundary without wrapping to the right. All 16 repeated 3B controls matched their hashes.

The green wall used Bevy's opaque mesh pass. Each of its 111,090 fully green pixels stayed unchanged in every comparison. No covered sample received glow, including in pixels straddling the wall. The middle column counts samples lit without the wall that fall behind it. The last column counts pixels where at least one covered sample stayed clear of glow and another sample still received glow.

| Crossing position | Previously lit samples behind wall, High / Ultra | Split pixels with glow |
| --- | ---: | ---: |
| Approach | 65,617 / 65,609 | 154 |
| Crossing | 74,208 / 74,208 | 28 |
| Exit | 66,971 / 66,971 | 64 |

Vulkan and DX12 matched byte for byte across all 26 frame pairs within profiles. The pilot and four full runs under `target/gpu-benchmark/46h` recovered, with sampled board growth of 359–612 MiB. The three positions are frozen poses. Moving edges and translucent foregrounds still need 3D and 3E. No production change was needed.

**Reproduction** — Use the [Stage 1 procedure](#reproduce-the-review) on the 3C revision with these temporary additions. Remove the hooks after building.

1. Beside the capture include, include [plan_00046_depth.rs](../ref/plan_00046_depth.rs) the same way. In the capture fixture, call `selection_depth` in place of `selection_pair` with the same arguments.
2. In [glow.rs](../../../crates/bevy_animated_pointclouds/src/render/glow.rs), add the following module. At the end of `Pass::record`, immediately after the draw loop, call `drop(pass);` then `sample46::record(self, ctx, device, depth, ink, &group);`. Add `pub use render::glow::sample46;` beside the glow export in [lib.rs](../../../crates/bevy_voxel_anim/src/lib.rs).

```rust
/// Temporary Plan 46 sample replay.
pub mod sample46 {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.agent/plans/ref/plan_00046_samples.rs"));
}
```

3. Set `RWR_46_PAIR=1` and use a fresh output root. The pilot checks the three panda captures. Each full run also checks a clipped edge and three frozen crossing positions with and without a tilted opaque wall. Exclude `warm-*` from the 13 captures. The first attempt under `46g` stopped when the first wall reference lacked the mesh. Voxel readiness precedes mesh readiness in that case. The fixture now waits for an opaque green centre pixel before taking the reference.

4. Run `node .agent/plans/ref/plan_00046_review.cjs target/gpu-benchmark/46h renders/outline-46-depth --depth`. Open `renders/outline-46-depth/index.html`. Headless Edge checked 60 combinations of backend, profile, crossing position and view, including full-frame byte comparisons. The manifest SHA-256 was `A633A6DF545C881123679DE0969FC2965BD365B7F6C956F4A481DA50F595412A`.

#### 3C.1 — Foreground glow over a background character

In **Approach** (`cross-0`), the cowboy’s left hand retains its black contour but loses its red halo over the panda. [Standard contours](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) are composed before [the halo pass](../../../crates/bevy_animated_pointclouds/src/shaders/raster/selection.wesl). The halo currently discards every occupied Standard sample before depth testing can distinguish the two actors.

- [x] Replace blanket rejection with an owner and depth check for each glow at each MSAA sample. Keep the hardware depth test against opaque geometry. Preserve the existing seven-tap blur and blending for this comparison.
- [x] Trace the winning body or contour owner through High and Ultra. Preserve the final owner where a foreground contour replaces a different actor’s body. Account for storage and guard against a near blur tap borrowing depth across an occluder.
- [x] Update the [sample checks](../ref/plan_00046_depth.rs) to require a positive red contribution over eligible panda samples by the hand. Reverse the depth order and test both selected and unselected background actors.

| Sample beneath a glow | Expected result |
| --- | --- |
| Source actor’s body or contour | Protect it, including when the limb and halo seed differ in depth |
| Another actor’s nearer or equal-depth body or contour | Block the glow |
| Another actor’s farther body or contour | Allow the foreground halo to blend over it |
| Nearer opaque wall | Block the glow on covered samples only |
| Clear background | Preserve the existing halo |

**Implementation** — High marks the two selected hardware slots and Ultra marks the two selected draw rows in the existing paint table. [Contours](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) copy the final winner’s tag, including a nearer outline replacing another actor’s body. An unselected actor has tag zero. Reversed depth in [0, 1] uses at most the low 30 bits of a positive float. The tag fits into the top two bits and [opaque presentation](../../../crates/bevy_animated_pointclouds/src/shaders/raster/camera.wesl) removes it before converting back to float. The sample remains 8 bytes, colour and alpha stay intact and no new buffer is needed.

Seed only where the tagged depth matches a raw body hit. This removes the separate owner lookup from both seed kernels. During blur and bilinear reconstruction use the farthest contributing seed for depth testing. A faint near tap can no longer pull a farther contribution through a wall. This conservative rule can trim a mixed-depth halo where only part of the filter footprint lies in front. The fragment shader still tests each glow independently against the final sample before blending.

**Verification on base `dada635`** — The red halo reached 12,403 panda samples in Approach, including 2,439 in the hand crop (x 412–439, y 242–279). Reversing the actors let cyan reach 2,733 cowboy samples. Neither glow tinted its own surface or the nearer actor. The largest linear channel error against the independently selected controls was 0.000376. All six wall images and the clipped edge matched the 3C baseline byte for byte on each profile and API.

All 30 Vulkan/DX12 frame pairs matched, as did the 32 pairs in the seven-tap controls. All 32 Standard removal checks and the 24 non-grid single-glow checks matched 3A. Only the grid glow changed, by 60–77 pixels depending on profile and background. All changes fell on occupied pixels near the selection (x 384–415, y 301–315). The ten supervised runs including pilots recovered with sampled board growth of 439–480 MiB. These checks cover separated depths and a foreground wall. They do not measure performance or establish the best depth rule at close intersections.

**Repeat** — Use the 3C procedure with the updated fixtures. The additional cowboy-only and panda-only selections bring the full run to 15 captures under `target/gpu-benchmark/46i`. Repeat 3A seven-tap controls under `46j`. Supply the original `46h` images for the previous column. If those are missing, use the embedded frames in the original depth reviewer or rebuild the fixture against `dada635` with the two new `check_pair` calls omitted. The older renderer has no owner tags. Verify the original depth manifest before comparing.

Run `node .agent/plans/ref/plan_00046_review.cjs target/gpu-benchmark/46i renders/outline-46-ownership --ownership target/gpu-benchmark/46h`. Headless Edge checked 72 reviewer combinations. The manifest SHA-256 was `7076F377AA83C6586CAEAD06D7878894AEE5AAC09D1B1C0B2A3636CFEDD166C3`.

**Regression checks** — `cargo fmt --all --check` and `cargo clippy --offline --locked -p bevy_voxel_anim --tests -- -D warnings` passed. `cargo test --release --offline --locked -p bevy_voxel_anim --lib` passed 292 tests with 137 ignored. Ran [standard_coverage_preserves_unclaimed_colour_and_depth](../../../crates/bevy_voxel_anim/src/render/raster/tests/coverage/standard.rs) separately under the supervisor on both APIs (`46k`). All five fractional widths preserved the winning tag, colour and depth on each lane.

#### 3C.2 — Isolate the palette

- [x] Compare red/cyan and red/blue with the same linear premultiplied blending, pose, radii and strength.
- [x] Keep red/cyan as a stress case. Use separate captures of each glow as controls and inspect the hand, legs and contact edges at native size and magnified.

**Result at `7ea052a`** — At Crossing, the pixel between the legs (394, 384) gave identical results on High and Ultra across Vulkan and DX12. Red and cyan contribute nearly equal amounts of each RGB channel here. Removing green from the panda turns the overlap purple.

| Standard | Cowboy only | Cyan only | Blue only | Red + cyan | Red + blue |
| --- | --- | --- | --- | --- | --- |
| `#21232C` | `#8C1D25` | `#1A9E9F` | `#1A1C9F` | `#8B8A8B` | `#8B178B` |

At native size and 3×, the red halo follows the hand over the panda on Approach. Cyan makes the panda easier to see against the dark background. Blue makes the overlap less conspicuous between the legs and along the shoulder on Exit. Keep both for 3C.3. These are frozen poses with the same foreground actor. Motion and ordering remain open.

**Verification** — All 72 captures passed. All 12 red/cyan pairs matched their 3C.1 hashes. The eight isolated Approach controls matched the earlier raw frames byte for byte. In the panda-only and combined frames, switching to blue reduced green and preserved red, blue and alpha. All 18 frames per profile matched across APIs. The supervisor confirmed recovery for the pilot and all four runs. Headless Edge checked 144 reviewer combinations, including full-frame pixel comparisons. Manifest SHA-256 `0DDE438350D45B3D5E2336369B239D30C4ED1315F0A69E4A106A0F7977AFC517`.

**Repeat** — Include only the [capture fixture](../ref/plan_00046_capture.rs) in the offscreen raster test. Build with `cargo test --locked --offline --release -p animatrwr --lib --no-run`. Run the supervised `outline_selection_reference` as in 3B with `RWR_46_PAIR=1` and `RWR_46_PALETTE=1`. Set `RWR_46_PILOT=1` for Crossing alone, then unset it for all three positions. Use a fresh output root. Run `node .agent/plans/ref/plan_00046_review.cjs target/gpu-benchmark/46l renders/outline-46-palette --palette`. Choose **Isolated glows** for the controls or press **0** for Standard.

#### 3C.3 — Compare depth-weighted dominance

- [x] Compare the current back-to-front blend, a strongest-contribution winner and **C · depth-weighted dominance** on both palettes. Prefer C for the experiment. Keep the final choice open for visual review.
- [x] For C, favour the nearer visible glow smoothly as depth separation increases. Use comparable view-space distances, keep the combined opacity fixed for the colour comparison and preserve single-glow output. A faint foreground tail should not erase a strong rear halo.
- [x] Swap depth and insertion order. Inspect equal depths and small depth changes for abrupt colour changes, bright seams or lost separation. Apply weighting only where both glows pass 3C.1 at the same sample.

**Experiment at `19bd146`** — The [trial patch](../ref/plan_00046_blend.patch) keeps the two selection fields and the 3C.1 ownership checks. In their intersection the fragment shader reads the same read-only 4× scene depth attachment that hardware tests. Combine colours once only if both glows pass at that sample. Otherwise retain the independent hardware-tested draws. Outside the intersection and for single selections the existing path still applies.

| Rule | Colour when both glows survive |
| --- | --- |
| A · Current | Draw back to front with premultiplied source-over. The later root wins the last draw at equal depth. |
| B · Strongest | Choose the larger individual alpha. Average colours on an exact tie. |
| C · Depth weighted | Weight each straight colour by its own alpha and a smooth depth preference. At equal depth only strength matters. |

All three use combined opacity `a + b − a × b`. For C, recover each filtered seed's distance with `near / reverse_z` for this infinite perspective camera. For a distance difference of 0–50 world units, ramp a bias from 0 to 0.6 with smoothstep. Multiply the nearer strength by `1 + bias` and the farther by `1 − bias`, then normalise. This caps the preference at 4×. A 5% foreground tail against a 60% rear glow therefore supplies at most 25% of the mixed colour. These trial values need visual review.

**Recommendation** — Carry C into review with A as the reference. B gives the strongest separation but leaves a hard seam beside the leg and around the panda's arm. C favours the red cowboy at Crossing and the cyan or blue panda when it moves in front. Red/cyan can still approach grey where both contributions balance. The rear colour is harder to see at Crossing with C, especially with blue.

| Observation | A · Current | B · Strongest | C · Weighted |
| --- | ---: | ---: | ---: |
| Crossing (394, 384), red/cyan | `#8B8A8B` | `#15BDBD` | `#A66667` |
| Same pixel, red/blue | `#8B178B` | `#1517BD` | `#A61767` |
| Largest adjacent change, Crossing | 18 | 219 | 19 |
| Panda in front | 20 | 195 | 27 |
| Level roots | 22 | 192 | 20 |

The [review script](../ref/plan_00046_review.cjs) measures the largest red or blue step in 8-bit sRGB between horizontal or vertical neighbours over clear background. Both isolated glows must exceed 90 in their respective channels at both pixels. Crossing had 893 qualifying edges. The largest difference from A in the sum of linear red and blue was 0.00895. This sum checks opacity indirectly because the two tints each sum to one in those channels.

**Continuity** — Moving the cowboy root ±0.1 units around Level kept C's largest step at 20. Equal root depth need not mean equal seed depth. A separate Crossing control held both fields and depth tests fixed and forced the weighting gap to −0.1, 0 and +0.1 units. Each perturbation changed at most one 8-bit level per channel from the tie. Reversing component insertion matched all 48 references across both foreground orders, three rules, two palettes and four API/profile combinations. Root IDs stayed fixed.

**Verification** — The 22-frame pilot and four supervised 88-frame runs recovered. Peak sampled board growth was 488 MiB. All 72 previous palette hashes matched. Vulkan and DX12 matched byte for byte within each profile. High and Ultra have distinct source images. Headless Edge checked 336 reviewer combinations. Manifest SHA-256 `5622D7460F03FD480EF1FB4FA13BADBCC41DC72030BFDA02716EF2F24F0E18C0`. No timing claim. The wall and clipped-edge controls remain in 3C.4.

**Repeat** — From the clean baseline with the [blend fixture](../ref/plan_00046_blend.rs) present, run `git apply .agent/plans/ref/plan_00046_blend.patch`. It includes both temporary test hooks. Follow 3C.2's release build and supervisor procedure with `RWR_46_PAIR=1` and `RWR_46_BLEND=1` in place of the palette flag. After capture, reverse only this patch with `git apply -R .agent/plans/ref/plan_00046_blend.patch`. Build the local comparison with `node .agent/plans/ref/plan_00046_review.cjs target/gpu-benchmark/46m renders/outline-46-blending --blend`.

#### 3C.3B — Soft occlusion around the foreground silhouette

In the Level crop, red fades into cyan just before the panda's edge and returns over the panda itself. The rear halo is strongest beside its own silhouette and disappears on its own ink. Keep that owner protection. Test whether softening the rear halo *before* the edge improves continuity.

- [x] Compare the 3C.3 weighted reference, a separate occlusion footprint and the footprint combined with the existing depth weighting. Derive the mask from silhouette distance independently of RGB. Test both palettes.
- [x] Inspect the original hand contact, Crossing and the panda in front. Check near ties, reversed insertion, single glows and the extent of suppression against the saved hashes.
- [x] Review the narrower and wider falloffs for lost separation or dark gaps. Keep stronger depth weighting alone and suppression based on visible glow alpha as future alternatives.

**Trial** — The last jump already knows the distance to the visible silhouette. Store a separate soft mask in a third half-resolution page before filtering the visible glow. Bilinearly reconstruct it at presentation. This prototype increases field storage from 16 to 24 bytes per half-resolution cell without an extra jump or blur dispatch.

Only mix two contributions that both passed owner rejection and opaque depth at the same MSAA sample. The nearer mask attenuates the rear premultiplied colour and alpha together. Recompute combined opacity after attenuation. At equal depth neither mask suppresses the other. Smoothly increase confidence from zero to full over the first five units of view-space separation. A separate strength guard releases the mask below 10% selection strength so an almost invisible actor cannot keep suppressing its neighbour.

| Comparison | Colour weighting after visibility |
| --- | --- |
| Reference | Original 3C.3 depth weighting without a mask |
| C1 · Footprint | Remaining alpha alone after masking |
| C2 · Footprint + depth | Remaining alpha and the original 3C.3 depth preference |

Both variants share a smooth falloff in units of the foreground actor's configured glow radius. Narrow falls from full coverage at 0.4× to zero at 1.2×. Wide spans 0.8× to 1.5×. Both are limited to samples where the foreground glow contributes.

**Hand check** — In the 800 × 600 Level frame, count rows in x 401–422, y 250–274 that change from red-dominant to blue-dominant and back. Ignore channel differences of eight sRGB levels or less. The same red and blue channels work for both test palettes. Only the diagnostic uses them to identify the two glows.

| Observation | Weighted reference | Narrow C1 | Narrow C2 | Wide C1 | Wide C2 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rows with colour reversal out of 25 | 25 | 17 | 17 | 8 | 8 |
| Largest adjacent step, Level | 20 | 47 | 46 | 47 | 46 |
| Crossing | 19 | 23 | 20 | 16 | 16 |
| Panda in front | 27 | 38 | 38 | 36 | 34 |

**Pilot** — The initial Vulkan High pilot under `46n` failed the red-only hash. The first selected image matched Standard exactly even though the camera reported completion. The fixture now waits for visible changes on the first single and paired selections and still requires reference matches. The replacement pilot under `46o` passed all six hashes.

**Visual preference** — Carry wide C2 forward with the 0.8–1.5× footprint and depth weighting. Width did most of the work at the hand. C2 also had slightly smaller maximum colour steps than C1 when the panda was in front. The red rim stays clearer around the glove with either palette. Some cyan still returns below it. Wide C2 almost hides the rear glow at Crossing, and Level has a sharper shoulder transition around (406, 210). Check both in motion before adoption. Consider smoothing the depth confidence there if it flickers.

**Verification at `19bd146` with the trial applied** — Four runs of 130 frames each passed. All 184 matching reference hashes were unchanged. Reversing component insertion reproduced all 80 corresponding pairs. Forced depth gaps of ±0.1 around a tie changed at most one sRGB level. Vulkan and DX12 agreed on all actual scenes per profile. The narrow C2 synthetic +0.1 test differed at (443, 279) in red only, 169 versus 168 on both profiles and palettes. All runs recovered, with peak sampled board growth of 711 MiB. No timing or fade claim.

**Repeat** — Use the [3C.3 procedure](#3c3--compare-depth-weighted-dominance) with the updated patch and `RWR_46_FOOTPRINT=1` alongside the pair and blend flags. The pilot now targets Level. Exclude `warm-*` frames. Run `node .agent/plans/ref/plan_00046_review.cjs target/gpu-benchmark/46o renders/outline-46-footprint --footprint`. Choose **Compare widths** for the two C2 falloffs or one width to compare C1 and C2. The new manifest SHA-256 is `138BECEB213A18FB5756FA0AE4D3A7351CCB2FD46F38363E590E2BEB389F49BF`.

Headless Edge checked 1,008 combinations of scene, API, profile, palette, comparison and layout, including full-frame byte checks.

#### 3C.4 — Interactive review

- [x] Extend the [reviewer](../ref/plan_00046_selection.html) with matched Approach, Crossing and Exit crops. Compare the original and corrected hand overlap, then switch palettes and blend rules independently.
- [x] Repeat the supervised High and Ultra checks on Vulkan and DX12. Keep the tilted wall, clipped edge, self-protection, removal and Standard controls. Record intentional differences separately from regressions.
- [x] Review wide C2 against the occlusion controls before [3D](#3d--fading). Retain both palettes.

**Review** — Open `renders/outline-46-occlusion/index.html` locally. **Hand fix** shows the original missing red rim, the owner and depth correction, then wide C2. Only the original red/cyan pairing has a historical reference. Choose **Blend rules** to compare either palette, then toggle **Tilted wall** on Approach, Crossing and Exit. Check the shoulder at Level, the reversed overlap with Panda in front and the left edge. Press 0 for Standard.

**Results at `bcf744c` with the [occlusion fixture](../ref/plan_00046_occlusion.rs)** — Four supervised runs produced 396 frames. All 240 matching prior hashes passed. Vulkan and DX12 agreed byte for byte within each graphics profile. All 36 removals restored Standard exactly and released the selection allocations. All runs recovered with peak sampled board growth of 491 MiB. The reviewer includes 12 verified original captures from `46h`. Headless Edge checked 1,368 combinations, including full-frame bytes and exposed wall edges in magnified crops.

- On Approach, 2,439 samples in the glove region received the foreground red glow over the panda. Wide C2 softens the cyan band below the hand. Reversing the foreground let the panda glow reach the cowboy. Neither glow tinted its own surface or leaked from behind the nearer actor in the separated-depth scenes.
- Both palettes preserved the solid green wall. The four-sample checks also covered partially blocked pixels. The clipped glow reached the left edge without wrapping to the right. Changing cyan to blue affected only green in the paired images. No motion, fade or performance claim.

**Repeat** — Follow the [3C.3 procedure](#3c3--compare-depth-weighted-dominance) with the updated [trial patch](../ref/plan_00046_blend.patch). Build with `cargo test --locked --offline --release -p animatrwr --lib --no-run`. Set `RWR_46_PAIR=1` and `RWR_46_REVIEW=1` only for the review mode. Add `RWR_46_PILOT=1` for the 22-frame pilot, then unset it for the full series. Exclude `warm-*`. The first pilot in `46p` compared the pair to itself and stopped safely. Saving the cowboy-only warm-up before enabling the panda fixed the fixture. The new pilot passed all 12 reference hashes.

After reversing the patch, run `node .agent/plans/ref/plan_00046_review.cjs target/gpu-benchmark/46q renders/outline-46-occlusion --review target/gpu-benchmark/46h` with a fresh output directory. Manifest SHA-256 `252A26F8F95E0EA6FF2493AB18CF683CBB08599C5A81053A83C6C86021EEED4A`.

### 3D — Fading

- [x] Trace both producers from selection to presentation. Separate the fading character's glow from attenuation of the glow behind it.
- [x] Freeze Approach and Panda in front. Vary opacity alone, then move the camera through the default 15–30 unit range. Check both palettes and opaque, partial and hidden routing.
- [x] Measure rear glow transmission on fully covered pixels. Compare the selected foreground at the opaque boundary and inside the fade.

**Finding at `5afda1b` with the wide C2 trial** — [High](../../../crates/bevy_animated_pointclouds/src/render/indirect/standard.rs) and [Ultra](../../../crates/bevy_animated_pointclouds/src/render/raster.rs) choose glow owners only from opaque draws. They present opaque ink and glows before blending the private fading surface. This attenuates the rear glow once, but removes the front selection as soon as opacity drops below one. In all 120 partial comparisons, selecting only the foreground matched Standard byte for byte and selecting both matched rear only. Changing the tint or adjusting the depth bias cannot recover a missing owner.

**Review** — Open `renders/outline-46-fade/index.html`. Toggle 100% and 99.3% on the fixed cowboy view. The middle GPU capture loses the red rim around the hat and glove. At 50% compare **Front only**, **Rear only** and **Both selected**. The right column is an illustrative linear-light interpolation of matched opaque and hidden screenshots, calculated after resolve. It shows a continuity target, not a measured GPU implementation. **Camera travel** captures separate opaque and hidden controls at each intermediate camera position.

**Transmission** — The [fixture](../ref/plan_00046_fade.rs) uses `VoxelCameraFade` on the frozen 3C.4 pair. Shift both ends of the range equally for fixed projections. For camera travel, use the default range at distances 30.25, 29.25, 26.25, 22.5, 18.75, 15.75 and 14.75 units from the cowboy's bind axis. Verify private and hidden draw counts. The [comparison](../ref/plan_00046_fade.cjs) takes pixels owned by the front actor at all four opaque MSAA samples. Subtract Standard from the isolated rear selection in linear light. Divide the total by the same difference with the front hidden, requiring at least 0.08 hidden signal in the rear tint's red or blue channel per pixel.

| Fixed view | Eligible pixels | Rear signal at 99.275% front opacity | At 50% | At 0.725% |
| --- | ---: | ---: | ---: | ---: |
| Cowboy in front | 780 | 0.80% | 50.17% | 99.23% |
| Panda in front | 499 | 0.41% | 50.11% | 99.25% |

All 88 measurable cases were within 0.40 percentage points of `1 − opacity`. Maximum absolute per-pixel linear error was 0.00732. During camera travel 503 pixels qualified at 29.25 units. The other four partial stops had no qualifying overlap, so exclude those 32 cases from the transmission result. These measurements cover fully occupied pixels only.

**Other differences** — On Vulkan, moving from opaque to 99.275% changed at least one 8-bit colour channel by more than eight levels in 16,898 High and 16,881 Ultra pixels on Approach with both red and cyan selected. With selection off, 75 and 58 pixels still changed respectively. High's largest Standard change was 142 at (345, 306). Keep this separate edge discrepancy open. Across APIs 366 of 372 frame pairs matched exactly. At 0.725% with the panda in front, red differed by one level at (399, 219) and (408, 229) for the rear red and both paired captures on each profile.

**Repeat** — Use the [3C.4 procedure](#3c4--interactive-review) with `RWR_46_PAIR=1` and `RWR_46_FADE=1` instead of the review flag. Keep the `.coverage` sidecars. The 66-frame Vulkan High pilot and four 186-frame runs under `target/gpu-benchmark/46r` recovered. Peak sampled board growth was 482 MiB including the pilot. All 48 full-run opaque checks matched 3C.4. Match `approach-0` to `cross-0`, `reverse-0` to `panda` and `pair-<tint>` to `<tint>-wide-combined`. Run `node .agent/plans/ref/plan_00046_review.cjs target/gpu-benchmark/46r renders/outline-46-fade --fade` with a fresh output directory. Manifest SHA-256 `3DB1823EF764C1ABEF3ACA2AA17B87900DDA679B9F321B48D8B2050F342E8FE2`. Headless Edge checked 672 reviewer states including full GPU frame bytes. No timing claim.

#### 3D.1 — Keep selection glows during camera fades

**Approved behaviour** — A selected character keeps its glow as it moves into and out of the camera fade range on High and Ultra. The glow fades with the character. At zero opacity the character contributes no colour, glow or suppression of other glows. Its selection component stays on the root so the effect returns automatically.

- [x] **Keep the owner.** Apply the same two-owner priority across opaque and partially visible actors in each view. Carry the selected root, style and camera opacity through the private surface path. Keep fading actors out of opaque depth and visibility compaction. Check a solo fade with no opaque actors as well as the pair.
- [x] **Preserve the silhouette.** On [High](../../../crates/bevy_animated_pointclouds/src/render/indirect/standard.rs), preserve the required opaque glow data before reusing the hardware attachments. On [Ultra](../../../crates/bevy_animated_pointclouds/src/render/raster/pass.rs), identify the private pass explicitly. Seed the fading glow from visible body samples and protect its full silhouette, including outline ink. Keep owner tags distinct across passes even when local slots coincide.
- [x] **Blend once.** Scale premultiplied glow colour and alpha together by camera opacity. Release wide C2's suppression of the rear halo as the nearer actor fades. Where the private surface already attenuates the rear glow, avoid applying that factor again. Preserve self-protection and opaque wall rejection at each MSAA sample. Check shared halo space outside the body as well as covered pixels.
- [x] **Verify both directions.** Extend the [fade fixture](../ref/plan_00046_fade.rs) and [comparison](../ref/plan_00046_fade.cjs) to fail on loss of a measurable foreground glow. Repeat both palettes, reversed ownership and the default camera sweep on Vulkan and DX12. Compare isolated foreground glow against Standard in linear light. At 99.275% opacity it should remain close to full strength, at 50% about half, and at zero absent. Check the return to opaque for stale fields or changed priority.
- [x] **Prepare the comparison.** Match the approved opaque wide C2 and hidden rear-only hashes. Repeat the 3D rear-transmission measurements and keep the separate Standard edge discrepancy visible. Show the previous GPU result, revised GPU result and labelled smooth reference together. Record any additional scratch storage and confirm that disabling selection releases it.
- [x] **Advance to 3E.** The user requested motion after the fade comparison. Keep the first step and midpoint available for joint review at Checkpoint B.

**Acceptance** — No abrupt halo loss or return at the fade boundaries. The rear glow still passes through fully covered pixels in proportion to foreground transparency. Unselected scenes keep their Standard appearance. The offline preview guides visual review and is not a pixel-exact shader reference.

**Implementation at `b9066d1` plus working changes** — [Selection](../../../crates/bevy_animated_pointclouds/src/render/glow.rs) assigns root priority before routing the fields. The private pass contains one character, so its winning samples identify that character directly. The opaque partner saves 16 ownership bits per half-resolution cell (four pixels × four samples), including contour ink. The two passes share no slot index. Four focused tests passed, including opaque slot zero in either priority order.

The [ordinary shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/selection.wesl) attenuates premultiplied colour and alpha before source-over. The [C2 trial](../ref/plan_00046_blend.patch) mixes the isolated remaining glow with the full depth-weighted pair by camera opacity where both halos meet. On the fading body only the other halo can contribute. The private surface then attenuates it once.

**Results** — The 78-frame pilot and four supervised 198-frame runs under `target/gpu-benchmark/46s` recovered. Of 744 prior captures, all 544 controls matched, including opaque, hidden, Standard and rear-only images. All 200 captures with a partially visible selected foreground changed as intended. The additional 48 controls covered return through the fade, ordinary source-over, the tilted wall and a solo fade. All three return steps matched the corresponding inbound frames byte for byte.

| Cowboy opacity | Isolated glow on High | Rear transmission on High |
| ---: | ---: | ---: |
| 99.275% | 99.277% | 0.804% |
| 50% | 50.022% | 50.170% |
| 0.725% | 0.739% | 99.232% |

The foreground measurement uses the same 0.08 minimum linear signal as 3D, restricted to pixels with no foreground coverage. All 120 foreground ratios were within 0.07 percentage points of the requested opacity. All 88 measurable rear ratios stayed within 0.40 percentage points of expected transmission. At 99.275% the paired red/cyan Approach changed 229 pixels on Vulkan High and 208 on Ultra by more than eight levels from opaque, down from 16,898 and 16,881. The separate Standard edge discrepancy remains. Vulkan and DX12 agreed on 390 of 396 pairs. The other six retained the same two one-level red differences as 3D.

**Storage** — Ordinary source-over adds one 8-byte record per half-resolution cell of the opaque partner in a mixed pair. The full-view upper bound at 800 × 600 is 960 kB extra, plus 16 bytes per active uniform. An existing allocation can be reused until deselection. C2 already reserves that page for the footprint and uses its spare word for ownership. Observed C2 selection allocations peaked at 4.63 MB on Vulkan and 4.79 MB on DX12. Removing both selections released them. Peak sampled board growth was 722 MiB including the pilot. No performance claim.

**Repeat** — Follow 3D's supervisor procedure with the refreshed patch and fixture. Use the saved 3D reviewer at `renders/outline-46-fade` for the original frames. Build the standalone comparison with `node .agent/plans/ref/plan_00046_review.cjs target/gpu-benchmark/46s renders/outline-46-fade-owners --fade renders/outline-46-fade`. Manifest SHA-256 `9E23D7F554FEE3174ABAB474A6683846D43A786DF62CD4EE95580337C8647921`. Edge checked 672 reviewer states. The middle column is the revised GPU output, the right column is still the smooth reference.

**Unpatched checks** — Reversing the trial patch restored the checksums of all five production files. Rebuild the release test executable and run [the fade regression](../../../src/plugins/viewer/tests/offscreen/colour/raster.rs) with `raster_selection_fade --ignored --nocapture --test-threads=1` under the same supervisor for both APIs and profiles. All four runs passed and recovered under `target/gpu-benchmark/46s/ordinary-*`. All 744 original frames embedded in the comparison matched their 3D hashes.

`cargo fmt --all --check` and strict Clippy for `bevy_voxel_anim --lib --tests` passed. The renderer's release library suite passed 293 tests with 137 ignored. Broader strict Clippy still reports existing warnings in untouched `rwr_catalog` and `animatrwr` files, including `map_unwrap_or`, empty assertions, midpoint calculations and unfulfilled lint expectations.

### 3E — Motion

- [x] Animate radius, strength and colour on the frozen pair. Capture consecutive updates on Standard, ordinary source-over and wide C2 without changing geometry.
- [x] Cross the actors and pan slowly. Compare identical states approached from opposite directions. Check selection transfer, removal, despawn and scratch release on High and Ultra across both APIs.
- [x] Prepare a synchronised offline comparison. Inspect the silhouette, overlap and background for shimmer and stale fields before Checkpoint B.

**Review** — Open `renders/outline-46-motion/index.html` locally. Space plays or pauses and the arrow keys step through consecutive captures. Use 6 fps to inspect contact or 30 fps for a two-second round trip. Playback speed is a review aid. The [fixture](../ref/plan_00046_motion.rs) advances the viewer at 60 Hz with the same frozen `running` pose as 3D.1. The browser plays the measured states forwards then backwards without synthesising in-between frames.

| Sequence | Change over 30 updates | Result on High and Ultra |
| --- | --- | --- |
| Pulse | Cowboy radius 6–16 px and strength 30–95%. Panda steady at 8 px and 75%. | Total excess red over clear background rose monotonically. Every Standard frame matched the original. |
| Colour | Red to gold and cyan to blue by varying only linear green | Red and blue stayed fixed. Green changed by at most 12 sRGB levels per update. |
| Crossing | Cowboy moves from −9 to +9 while the panda travels the other way 50 units behind | No visible swap of owner colours. Both directions matched at every position. |
| Slow pan | Camera travels 2 units horizontally, glows fixed | A small cyan step is more pronounced with wide C2 in the gap beside the cowboy. See below. |
| Selection changes | Select either, neither and both, then despawn the cowboy and deselect the panda | Each first update matched its control. The final deselection released the selection allocations. |

**Slow pan** — Compare frames 8 and 9 in Overlap at 5×. At (400, 332) on Vulkan High the background stays `#21232C`. Source-over goes from `#337477` to `#239C9D`, while wide C2 goes from `#48454A` to `#368788`. The brighter cyan persists as the camera travels. Reversing the camera reproduces the same change at the same location. The sharper transition is consistent with the nearer footprint weakening as the two half-resolution fields move. This test does not isolate the cause.

The [analysis](../ref/plan_00046_motion.cjs) measures the largest adjacent-frame channel change per pixel where Standard stays clear at the pixel and its four neighbours. Include pixels reaching 55 in red or blue in either frame. Both blends measured 23 at p95 and 31 at p99 on both profiles and APIs. Source-over peaked at 40. Wide C2 peaked at 66, with 310 of about 468,000 observations above 40 per run (0.066%). These are screen-space changes including the intended motion. They do not measure flicker alone.

**Evidence** — The Vulkan High pilot and four supervised runs on Vulkan and DX12 recovered. Peak sampled board growth was 477 MiB. All 1,488 forward states matched the reverse render byte for byte. All 312 checks against 3D.1 hashes passed. Of 768 High and Ultra image pairs across APIs, 714 matched exactly. The remaining 54 differed by one level at 78 pixels in total. The [offline reviewer](../ref/plan_00046_motion.html) passed 1,572 full-frame panel comparisons in headless Edge. Manifest SHA-256 `B0F1C874E1F890B12E9C434B6175D482CF99E1DA83FE7799CB6353AE3A1C4BF0`. No timing claim. The trial hooks were removed and all five input file checksums restored.

**Repeat** — Use [3C.3's temporary patch](#3c3--compare-depth-weighted-dominance) and [supervised release procedure](#reproduce-the-review) with `RWR_46_PAIR=1` and `RWR_46_MOTION=1`. Use a fresh output root in place of `46t`. Check the five-state pilot before running the four full cases. Omit the output directory from the following command for the pilot. Append `--verify` to check an existing reviewer against its inputs.

```powershell
node .agent/plans/ref/plan_00046_motion.cjs target/gpu-benchmark/46t renders/outline-46-fade-owners/hashes.csv renders/outline-46-motion
```

**Checkpoint B approved** — Retain wide C2 for its clearer foreground silhouette, two stable owners and per-sample depth rejection. Keep source-over as the comparison control.

**Deferred investigation** — If the cyan step becomes distracting, replay Slow pan → Overlap → frames 8–9 in `renders/outline-46-motion/index.html`. Compare a slightly smoothed foreground footprint against wide C2 on the same sweep. Check that smoothing preserves the foreground glove outline and rear glow during fades before considering temporal accumulation.

## Stage 4 — F12 and Photographrwr

**Approved behaviour** — F12 copies the selected actor's evaluated style at keypress on High and Ultra. Photographrwr keeps plain output by default and accepts `--glow` on shots, sequences and catalogues. Use the steady default tint, strength and radius. Defer individual controls to Stage 5. Capture one actor per image, so the two-owner wide C2 blend has no second contribution to combine.

- [x] Freeze effect phase, strength, owner and colour at F12 keypress. Keep the live camera independent. Decide whether a selection aid belongs in exported art or needs an explicit opt-in.
- [x] Match High and Ultra on shots, timed sequences and catalogue changes. Define deterministic effect time for paused poses and loops. Test transparent margins and a deliberately cropped halo.
- [x] Composite straight-alpha PNGs over black, white and checkerboard backgrounds. Check for double coverage, dark fringes and hidden RGB. Decide how to represent light extending beyond the silhouette in ordinary PNGs.

### Stage 4 evidence

Working tree on `0518902`. The [F12 regression](../../../src/plugins/viewer/photo.rs) changed the live glow to a smaller, dimmer red one while a cyan capture was pending. The saved image retained the original cyan style. A capture owns its frozen style and waits for the matching surface and glow work. A plain draw cannot satisfy that request. The CLI uses a steady effect independent of playback and wall time. Low, Medium and skeleton-only reject `--glow`. A skeleton overlay is supported.

Run the [Photographrwr workflow](../../skills/photographrwr/SKILL.md) with the [GPU supervisor](../../skills/benchmark-lab-bench/SKILL.md). Repeat on High and Ultra with each backend. Compare against the same commands without `--glow`.

```powershell
animatrwr render shot soldier_cowboy_pink -a running -t 0.2 --size 320x240 --target 0,28,0 --distance 100 --graphics high --glow -o renders/cowboy-glow.png
```

All 52 supervised runs recovered, with peak sampled growth of 463 MiB. Local guard records are in `target/gpu-benchmark/46u/`. See `renders/outline-46-exports/hashes.csv` and the standalone comparison beside it.

| Check | Result |
| --- | --- |
| F12, CLI shot and two-model catalogue | All 12 glowing cowboy PNGs matched SHA-256 `8aa76fe74c7199392b03d2c916c36077311297bf3d043b15d86cc8f4da216180`. All eight plain references matched `787e28e80f277468784e08a9591251cb2f6b2e35926e73ae147bba9728789636`. The catalogue used `lab/pair` under `target/capture-96c/packages` and vanilla animations. |
| Motion and framing | All three 5 FPS sequence frames matched across profiles and APIs and on replay. At 0.7625 s the loop matched the 0.2 s shot. Frame 0002 differed from the shot at one opaque pixel (172, 71) both with and without glow. Cause unresolved. |
| Alpha | All 5,606 opaque cowboy pixels unchanged. Store the halo as tinted straight alpha for normal compositing. The 7,502 halo-only pixels peaked at 188/255 alpha. All 61 PNGs had zero RGB wherever alpha was zero. No visible dark fringe on black, white or checkerboard. |
| Edges | The reference had 22 px clear margin. At 321 × 241 with target `-52,28,0`, 132 right-edge pixels were covered and none wrapped to the left. |

**Automated checks** — `cargo test --locked --offline -p animatrwr -p bevy_voxel_anim --lib --bin animatrwr` passed 554 tests, with 175 ignored in that run. The supervised series separately exercised F12 and Photographrwr. Formatting and strict renderer Clippy passed. Strict application Clippy remains blocked by existing findings in untouched code. The local comparison page was checked in headless Edge. Interactive viewer review remains with the user.

## Stage 5 — Controls and accessibility

- [x] Review the glow size at range. The 6 px grid preset may be too large around a 9 × 13 px character. Compare 4, 5 and 6 px at native size in the full grid and during zoom, keeping seven taps, 75% strength and the near radius fixed. Check selection readability and separation from neighbours before choosing a distance curve.
- [x] Review settings, per-character overrides and optional export flags together. Keep an off switch and a steady, non-flashing alternative. Check legibility without relying on hue alone.
- [x] Use the [viewer conventions](../../../docs/viewer-development.md) for actions, Feathers, localisation and validated settings. Confirm live changes and reset behaviour.

### Stage 5 range comparison

At `f5a4c92` the [range fixture](../ref/plan_00046_range.rs) froze the Stage 1 grid and moved the real camera towards the cowboy at 1×, 2×, 3×, 4×, 6×, 8× and 12×. Test each distant radius against Standard with the same 75% cyan and seven taps. Interpolate towards 12 px with smoothstep between 0.5 and 2.5 physical pixels per world unit at the actor's centre. Near views at 8× and 12× converged byte for byte.

| Distant radius | Pixels changed on dark | Stronger greyscale change on dark | Stronger greyscale change on light |
| --- | ---: | ---: | ---: |
| 4 px | 593 | 329 | 24 |
| 5 px | 665 | 390 | 50 |
| 6 px | 745 | 448 | 77 |

High full grid, 800 × 600. The last two columns count changes of at least 10 levels in a weighted greyscale estimate over encoded RGB. This compares the presets, not accessibility conformance. **Propose 5 px** for better separation than 6 px with a clearer signal than 4 px. In greyscale on pale ground even 6 px is easy to miss. Provide a darker alternative and preserve the ink silhouette.

The pilot and four supervised runs recovered with at most 478 MiB sampled growth. All eight full-grid controls matched the [original hashes](../ref/plan_00046_hashes.csv). Of 112 Vulkan/DX12 pairs, 88 were identical. High differed at 4, 1 and 2 pixels at 2×, 3× and 8× respectively, on both backgrounds. The signed channel differences matched the Standard control exactly at every radius. No backend difference in the added glow.

To reproduce, use the Stage 1 include and supervisor procedure with `plan_00046_range.rs`, `cargo test --locked --offline -p animatrwr --lib --no-run` and `selection_radius_reference`. Use 4,864 MiB peak, no resize, 2,048 MiB reserve and 240 s deadline. Put the guard in `<root>/<backend>-<profile>/guard` and captures in the sibling `images` directory. Remove the temporary include after compilation. Run the [builder](../ref/plan_00046_range.cjs) with the [template](../ref/plan_00046_range.html) beside it.

```powershell
node .agent/plans/ref/plan_00046_range.cjs target/gpu-benchmark/46v renders/outline-46-range target/gpu-benchmark/46x
```

**Approved controls** — Add a steady selection glow to Appearance. Offer Off by default, cyan and a darker contrast choice with text labels. Use 5 px at range and 12 px up close. Keep CLI tuning as [future work](#future-work).

- Use a validated setting under `[outlines]`. Support live preview, Cancel, Apply, reset and restart. Preserve the choice on unsupported profiles and explain availability in both locales. Keep it independent of colour-by-bone and the outline ink colour.
- Track the active character in single view. When entering the interactive grid, [the viewer despawns the single actor](../../../src/plugins/viewer/stress_test.rs). Resolve its grid counterpart by active catalogue index and drop stale selections on catalogue switches. Leave timed benchmarks unchanged.
- Apply the evaluated radius to the viewer-owned `VoxelSelectionGlow` only. Respect independent per-actor overrides. F12 freezes the current style. Verify the dark alternative in greyscale on both grounds before accepting it.

### Stage 5 viewer checks

The [Appearance control](../../../src/plugins/viewer/ui/tools/menu/settings/widgets.rs) cycles through Off, Cyan and Dark contrast. [Selection tracking](../../../src/plugins/viewer/glow.rs) uses the rest centre to avoid changing the highlight with the running pose. Standard and Ultra camera markers enable the effect. A timed benchmark preset skips the system. Classic retains the preference. A pre-existing actor glow or a changed custom style takes precedence.

- [x] `cargo test --locked --offline -p animatrwr --lib` passed 220 tests with 34 ignored, including separate coverage for invalid TOML, preview, cancel, pin, restart and reset in the active suite. Formatting passed. App Clippy with warnings enabled returned to the pre-existing warning set. Strict application Clippy remains outstanding.
- [x] Run [`selection_glow_follows_the_grid`](../../../src/plugins/viewer/tests/offscreen/colour/raster.rs) through the same supervisor with root `46x` and no temporary include. Settle the real grid, then pin all players to 0.2 s as in the comparison. An initial unpinned run under `46w` exercised the transition but had a different starting pose. Both sets of four runs recovered. Peak sampled growth was 484 MiB.
- [x] On both APIs and profiles the viewer matched the Off and 5 px cyan reference bytes for both backgrounds. Dark contrast matched between APIs within each profile. Verify single → grid → single identity and radius, removal on Off and preservation of a custom override. The optional final builder argument adds the live 1× contrast comparison.
- [x] At 1× in greyscale on light ground, Dark contrast changed 210 pixels by at least 10 levels on High (208 Ultra), against 50 (49) for cyan. On dark ground prefer cyan, with 390 (388) against 10 (9). No automatic background detection. Checked the light comparison in headless Edge.

**User review** — The user reported that `cargo dev` looked good. To repeat the review, run `cargo dev -- view soldier_cowboy_pink -a running --graphics ultra`. In Appearance preview both choices, Cancel, then Apply. Switch with X, travel towards the selected character, return to single view and try F12. Check reset and restart.

### Adjustable viewer radii

After reviewing Stage 5 the user requested a 15 px close radius. Keep the 5 px distant radius and the same distance curve. The earlier comparison and its hashes describe the original 12 px close preset. F12 freezes the evaluated radius and Photographrwr keeps its independent 12 px `--glow` preset.

- [x] Add paired Appearance sliders with a shared reset and live preview. Use 0.5 px steps across 1–16 px. Equal radii give a fixed halo. Validate `[outlines]` → `glow_range` even with the glow off.
- [x] On the working tree based on `8d7d83e`, `cargo test --locked --offline -p animatrwr --lib` passed 222 tests with 34 ignored. Covered slider limits, Cancel, Apply, restart, reset, invalid files and comment preservation. Formatting passed. Clippy reported the existing warnings.
- [x] Repeat the supervised `selection_glow_follows_the_grid` test under `46y` on Vulkan and DX12, High and Ultra. All four runs recovered. All 24 full-grid hashes matched `46x`. All eight single-view captures changed as expected and matched across APIs within each profile. Check the new controls interactively before final adoption.

## Stage 6 — Cost and adoption

Use the [benchmark skill](../../skills/benchmark-lab-bench/SKILL.md) throughout. Keep captures and GPU profiling separate from serial release timings. Compare High and Ultra separately on Vulkan and DX12 at 1920 × 1080 and 3840 × 2160. Stop a series on failed admission, missing frames, unexpected fallback or failed recovery.

### 6A — Production blending and disabled baseline

- [x] Freeze Standard at `5a312f5`, immediately before the glow prototype. Use the same [offscreen viewer fixture](../ref/plan_00046_cost.rs) for both builds. Hold the roster, playback, camera and build settings fixed.
- [x] Integrate [wide C2](#3c3b--soft-occlusion-around-the-foreground-silhouette) for two selections in production. Preserve per-sample depth rejection, foreground suppression, fades, stable owners, ink and the single-owner path. Verify against approved trial evidence without shipping diagnostic hooks.
- [x] Compare Standard to the integrated build with selection off. Require complete reports, unchanged Standard images and zero live selection scratch. Measure playing and paused host medians, p95, GPU allocation and peak sampled memory. Estimate A/A noise before interpreting differences.

**Review** — Report baseline cost and any backend differences before starting 6B.

#### 6A evidence

**Production** — The user chose wide C2. [Field preparation](../../../crates/bevy_animated_pointclouds/src/render/glow.rs) allocates a third 8-byte page per half-resolution cell for a pair. Its two words hold the soft silhouette and, where needed, saved sample ownership. [The shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/selection.wesl) saves the silhouette before blur, samples read-only scene depth and emits the joint colour once where both glows pass. Single selections and captures still require two pages. The viewer selects one actor. Plugin users can supply two. No trial switch or diagnostic bindings shipped.

**Replay** — In a disposable copy of `3df6605` with the production changes, append the [capture](../ref/plan_00046_capture.rs) and [motion](../ref/plan_00046_motion.rs) fixtures to [the offscreen tests](../../../src/plugins/viewer/tests/offscreen/colour/raster.rs). Route the pair call to `selection_motion`, remove the trial imports and stores and iterate just `["standard", "wide"]`. Use the 3E procedure with `RWR_46_PAIR=1` and no trial patch. Keep the old patch with the earlier revision for the historical alternatives.

All 12 supervised visual runs recovered on Vulkan and DX12, High and Ultra. Each `outline_selection_reference` run matched 124 Standard, 124 wide C2 and 12 control or lifecycle hashes against the 3E manifest. Reverse playback reproduced all 992 motion states across the four runs. Clearing both owners released selection storage. All 32 `selection_glow_follows_the_grid` frames matched 46y and all four `raster_selection_fade` checks passed. The known slow-pan step is unchanged.

**Timing method** — Build the [cost fixture](../ref/plan_00046_cost.rs) appended to the same offscreen module on both revisions with `cargo test --locked --offline --release -p animatrwr --lib --no-run`. Keep separate executables and ensure Cargo rebuilds the workspace crates when switching source roots. Use `tools/gpu-benchmark/supervise.py` with `--peak-mib 4864 --resize-mib 0 --reserve-mib 2048 --deadline 300` and `selection_cost_reference --ignored --nocapture --test-threads=1`. Set `RWR_DIR`, `RWR_VIEW_PROFILE=high|ultra`, `RWR_46_SIZE=hd|uhd` and DXC for DX12. No screenshot readbacks in timed runs. This exercises the actual viewer with UI hidden and supports both resolutions and profiles.

Use the pink cowboy and the full 274-model grid, `running` from 0.2 s, fixed 60 Hz simulation, playing then paused. Each interval warms up for 16 updates and samples 120 host updates. Require consecutive complete reports with the same generation and expected count. Check the allocator after each interval. Local evidence lives under `target/gpu-benchmark/46z/`.

**Disabled results** — RTX 5070 Ti, driver 617.42. A is pre-glow Standard. B is the integrated build with selection off. One pilot excluded. All 64 serial runs (AB, BA, AB, BA per configuration) passed both supervision boundaries and recovered. All 30,720 measured updates had complete reports. All 256 end-of-interval checks found zero live selection bytes.

Times are in ms, ordered **single playing / single paused / grid playing / grid paused**. The baseline is the median of four A medians. Changes are medians of paired B minus A differences. † marks changes larger than the full spread of the four A results for that metric. This is a noise check with few repeats. Memory columns show peaks in MiB for A / B, rounded. Board growth includes other processes.

| Configuration | Baseline | Median change | p95 change | wgpu allocated | Board growth |
| --- | --- | --- | --- | --- | --- |
| DX12 High 1080p | 4.29 / 4.33 / 5.13 / 4.80 | -0.009 / -0.024 / +0.017 / -0.012 | -0.118 / -0.012 / -0.076 / 0.000 | 420 / 420 | 696 / 697 |
| DX12 High 4K | 8.23 / 8.26 / 10.03 / 9.88 | +0.068 / +0.052 / -0.006 / -0.078 | +0.038 / +0.123 / -0.157 / +0.168 | 1,391 / 1,391 | 1,739 / 1,978 |
| DX12 Ultra 1080p | 4.43 / 4.60 / 5.12 / 4.84 | -0.041 / -0.066 / -0.074 / -0.117 | -0.048 / -0.278 / -0.025 / -0.097 | 416 / 416 | 952 / 953 |
| DX12 Ultra 4K | 9.16 / 9.20 / 10.62 / 9.56 | +0.194 / -0.066 / -0.807 / +0.253 | +0.073 / -0.773 / -0.730 / -0.455 | 1,293 / 1,293 | 2,252 / 2,240 |
| Vulkan High 1080p | 3.74 / 3.83 / 4.56 / 4.45 | -0.041 / -0.038 / +0.109† / +0.119† | -0.086 / -0.118 / +0.089 / +0.137 | 400 / 400 | 734 / 741 |
| Vulkan High 4K | 8.21 / 8.33 / 9.74 / 9.37 | +0.035 / -0.030 / -0.084 / +0.165 | +0.005 / -0.025 / -0.303 / +0.219 | 1,376 / 1,376 | 1,762 / 1,760 |
| Vulkan Ultra 1080p | 4.02 / 4.10 / 4.79 / 4.72 | -0.037 / -0.004 / -0.034 / -0.060 | -0.066 / -0.022 / +0.020 / +0.083 | 401 / 401 | 990 / 990 |
| Vulkan Ultra 4K | 8.32 / 8.48 / 9.56 / 9.24 | -0.052 / +0.181 / -0.089 / -0.015 | +0.002 / +0.621† / +0.245 / +0.500 | 1,281 / 1,281 | 2,028 / 2,112 |

Thirty of 32 median changes and 31 of 32 p95 changes were within the repeat spread. Vulkan High 1080p grid medians increased by 0.109 ms playing and 0.119 ms paused. Vulkan Ultra 4K single paused p95 rose by 0.621 ms, with the largest difference in the first pair. The DX12 Ultra 4K grid playing drop of 0.807 ms was within a 1.66 ms baseline spread. Peak wgpu allocation differed by at most 0.25 MiB. These comparisons include all changes since Stage 1. They cannot attribute differences to pair blending, which never ran with selection off.

**Checks** — `cargo fmt --all --check`, `cargo clippy --locked --offline -p bevy_voxel_anim --lib --tests -- -D warnings` and separate `cargo test --locked --offline -p <package> --lib` runs passed. The renderer had 293 passed and 137 ignored. The app had 222 passed and 34 ignored. Supervised GPU checks are reported separately above.

### 6B — Active effects

- [x] Compare off, one glow and two overlapping glows. Include close-ups, a full grid and a crowded partial view. Use the 5–15 px defaults and a 16 px stress case. Verify active owners and match conditions within each pair.
- [x] Repeat the Vulkan High 1080p grid and Ultra 4K paused single controls. Separate any repeatable disabled regression from the incremental active cost.
- [x] Record median and p95, allocation per view, peak memory and separate GPU timings for seeding, jumps, horizontal and vertical blur and composition. Report the extra cost of the second owner and wide C2.

**Disabled repeat** — Reversed 6A order to BA, AB, BA, AB with the same binaries. All 16 processes under `target/gpu-benchmark/46za/` recovered with zero selection storage. High 1080p grid median changes were −0.075 ms playing and +0.014 ms paused. Ultra 4K paused single p95 changed by +0.054 ms. All changes fell within their respective A spreads. The earlier outliers did not repeat consistently.

#### 6B method

Use a clean disposable archive of `832553c`. Apply the [measurement patch](../ref/plan_00046_active.patch) there and copy the [active fixture](../ref/plan_00046_active.rs) to `src/plugins/viewer/tests/offscreen/colour/active.rs`. Build with the 6A release command, checking that Cargo recompiles both the renderer and the app. Run `selection_active_cost --ignored --nocapture --test-threads=1` under the same supervisor. Use a separate process for each combination of backend, profile, resolution and pass.

Freeze `running` at 0.2 s. Put the pink cowboy and panda 50 units apart in depth. Use a close pair, the full grid with the pair moved in front and the same grid at 30% camera distance. Keep the remaining actors in place. Use the viewer’s radius curve for each selected actor independently. The host fixture installs the second selection directly. Both colours have 75% strength. Clear previous allocations before each case, wait for 16 consecutive ready updates and require the correct owner count, intersecting pair rectangles and stable camera reports.

| Pass | Environment in addition to 6A | Observation |
| --- | --- | --- |
| Images | `RWR_46_IMAGES=1` and a fresh `RWR_CAMERA_OUTPUT` | Count pixels changed from off by each individual glow at the same location. |
| Host | No extra flags, then `RWR_46_REVERSE=1` | Serial update intervals, off → one → pair → 16 px pair and the reverse order. |
| GPU | `RWR_46_GPU=1` | Per-frame timestamp sums across owners for seed, four jumps, horizontal blur, vertical blur and composition. |
| Ordered control | GPU plus `RWR_46_ORDERED=1` | Skip the silhouette write and joint blend, retaining the pair buffers and bindings. Compare the incremental shader cost with the same draw layout. |

Use separate output directories under `target/gpu-benchmark/46zb/`. Run the image check first, then host, both GPU variants and finally host in reverse. Run wide C2 first on Vulkan and ordered first on DX12. Keep 120 samples per interval. Use the benchmark frame tag to reject missing, stale or duplicate GPU measurements and allow eight updates for delayed results. Exclude the two ten-sample Vulkan High pilots. Keep this instrumentation out of the shipping renderer.

**Matching checks** — The three views consistently reported 2, 274 and 211 actors. At 1080p the cowboy and panda radii were 15 / 15 px close, 5.06 / 5.05 px full and 14.90 / 14.33 px partial. At 4K the full grid used 7.73 / 7.55 px and both other scenes reached 15 px. Individual glows affected 2,536, 339–340 and 1,155 shared pixels respectively at 1080p, then 3,250, 444 and 1,661–1,662 at 4K. Counts matched across APIs within each profile. This confirms overlapping influence, without assuming that every affected pixel blends both colours at every MSAA sample.

#### 6B results

All 40 main processes, two GPU pilots and two reverse-order GPU repeats recovered. The [full tables](../ref/plan_00046_active.md) cover 23,040 measured host updates and 14,400 complete GPU samples in the main series. Measurements are for paused scenes on one RTX 5070 Ti. GPU sums include the glow passes only. They exclude host preparation and any work elsewhere in Standard.

| Scene | One glow | Two glows | Additional second owner | Wide C2 over ordered |
| --- | ---: | ---: | ---: | ---: |
| 1080p close | 87–94 µs | 138–145 µs | 51–52 µs | 3–4 µs |
| 1080p full | 43–61 µs | 64–97 µs | 21–36 µs | <1 µs |
| 1080p partial | 42–62 µs | 67–98 µs | 24–36 µs | 0.5–1.1 µs |
| 4K close | 225–271 µs | 327–389 µs | 97–118 µs | 5–11 µs |
| 4K full | 105–129 µs | 128–165 µs | 23–36 µs | Within ±1.3 µs |
| 4K partial | 116–141 µs | 153–181 µs | 31–40 µs | 0.3–1.7 µs |

Ranges span High and Ultra on Vulkan and DX12. The second-owner column already includes wide C2. The final column isolates its shader work with both owners present. Sub-microsecond differences need more repeats to distinguish from noise. The 16 px stress pair stayed within 5 µs of the default pair median in every scene.

**Cost drivers** — Composition was the largest measured stage in all 12 default 4K pair cases, reaching 178–189 µs close up and 95–112 µs even for small grid selections. The four jumps together led in the Vulkan 1080p grids. Peak pair scratch was 12.44 MiB close up at 4K, compared with at most 0.25 MiB in the full grid. Off allocated no selection storage. Maximum sampled board growth was 2,650 MiB during profiling, including unrelated allocations.

**Outliers** — Vulkan High 4K close pair p95 measured 1.282 ms. Reversing both process and case order yielded 0.384 ms. The medians were 0.381 and 0.379 ms and the incremental C2 difference was 5.4 µs both times. DX12 High 4K partial host medians averaged 16.93 ms off and 18.00 ms paired. The paired increase was 1.01 and 1.12 ms across the two orders, much more than the 0.155 ms GPU sum. The isolated stage timings alone cannot explain this. Ultra on the same backend averaged 9.49 and 9.38 ms.

**Recommendation** — Keep wide C2. Measure the cost of opening and closing the composition pass with identical attachments and zero draws, then compare current scissors against tighter occupied bounds. Check the separate DX12 High partial-grid host cost before assuming that shader tuning will address it.

### 6C — Optimisation and recovery

- [x] Isolate 4K composition pass overhead from fragment work. Repeat the DX12 High partial scene with more interleaved off and pair controls. Keep wide C2 as the visual reference.
- [x] Prioritise measured costs. Check bounded dispatch and reuse during movement, resizing and selection churn. Recheck the images and timings for any retained change.
- [x] Exercise concurrent F12 capture, allocation failure, unsupported profiles, automatic fallback and explicit export errors. Check resource release after deselection and camera removal.

#### 6C method

In a disposable archive of `12c8f8f`, prepare the [6B fixture](#6b-method) without building it. Apply the [recovery patch](../ref/plan_00046_recovery.patch) next, copy the [extra fixture](../ref/plan_00046_recovery.rs) alongside `active.rs` as `recovery.rs`, then build the release tests. Use the same GPU supervisor and settings as 6B, with 512 MiB resize allowance for lifetime and fallback runs. Keep all instrumentation outside production.

- For `selection_active_cost`, use `RWR_46_SIZE=uhd` and point `RWR_46_REFERENCE` at the matching 6B image directory. The image and GPU variants use the same two actors, attachments, bindings and compute work throughout. The empty variant skips both draws. Tight scissors intersect each original rectangle with the bounding box of the final pixels changed by the pair, plus 4 px. The box comes from the frozen controls outside the timed updates. It estimates potential savings for these poses only. A moving character would require a fresh conservative bound.
- Compare current and tight with the 6B pair and empty with off. Then profile current, tight, empty and the reverse order using 120 frames per case. Interpret empty as a control for pass costs, including any work the driver can elide without draws.
- With neither flag, time only the DX12 High partial grid. Alternate off, pair, pair, off three times per process. Reverse the second process. Keep the same 16 ready updates and 120 measured host updates per interval.
- Run `selection_lifetime` on the pink cowboy. Compare opaque Standard, a glowing capture, the same pose after a 48-update camera sweep and after 641 × 479 → 1280 × 720 → 800 × 600. Force the selection storage limit to zero, restore it, cycle selection four times and remove the camera. Count page allocations and check the live storage after each change. This exercises admission failure without inducing a device out-of-memory error.
- Run `f12_glow_reference` and `raster_recovery` separately. Compare F12 with the [Stage 4 hash](#stage-4-evidence). Use the existing zero-budget Ultra test to exercise the normal billboard fallback. Logs and captures are local under `target/gpu-benchmark/46zc/`.

**DX12 High partial grid** — All 12 matched pairs were slower with glows enabled. The median paired change was +0.355 ms for the host median (range +0.236 to +0.495 ms) and +0.341 ms for p95. The unpaired median across intervals was 15.78 ms off and 16.10 ms with the pair. The two original 6B increases above 1 ms did not repeat. A host interval includes more work than the instrumented GPU stages. These measurements leave the remaining difference unattributed.

#### 6C results

**4K composition** — RTX 5070 Ti, driver 617.42. Each figure averages two GPU medians in µs, with differences calculated before rounding. Only the presentation pass is timed here. Both fields still run in the empty control. All 36 RGBA frames matched their 6B controls byte for byte. Current and tight matched the pair, empty matched off.

| Profile | Scene | Current | Tight | Empty | Saved by tightening |
| --- | --- | ---: | ---: | ---: | ---: |
| Vulkan High | close | 179.2 | 151.2 | 95.0 | 28.0 |
| Vulkan High | full | 95.4 | 95.6 | 90.9 | -0.3 |
| Vulkan High | partial | 110.3 | 107.1 | 100.2 | 3.3 |
| Vulkan Ultra | close | 191.4 | 161.2 | 106.4 | 30.2 |
| Vulkan Ultra | full | 95.9 | 95.7 | 92.4 | 0.2 |
| Vulkan Ultra | partial | 110.8 | 107.3 | 100.8 | 3.6 |
| DX12 High | close | 187.1 | 158.1 | 102.1 | 29.1 |
| DX12 High | full | 92.2 | 92.0 | 86.1 | 0.1 |
| DX12 High | partial | 106.4 | 102.9 | 94.1 | 3.5 |
| DX12 Ultra | close | 187.6 | 158.5 | 100.9 | 29.2 |
| DX12 Ultra | full | 91.5 | 91.5 | 86.4 | 0.0 |
| DX12 Ultra | partial | 106.2 | 102.8 | 94.2 | 3.5 |

The two scissor areas together decreased by 29% close up, 46% in the full grid and 54% in partial. Overlap counts twice. Compute dispatch stayed fixed across variants at 8,439, 96 and 760 workgroups respectively per field generation step summed over the pair. The empty control still took 86–92 µs in the full grid. Smaller scissors saved at most 0.2 µs there and about 3.5 µs in partial. Even the 28–30 µs close-up saving excludes the cost of computing a live bound.

**Recovery** — All 22 supervised processes recovered with peak observed board growth of 2,640 MiB. On each backend and profile the 48-update movement sweep used at most 450 workgroups per step with no new allocation. Shrinking reused the pages. Growing to 1280 × 720 replaced them once. Returning to 800 × 600 kept that larger allocation until the next release. The original pixels returned after motion, resizing and simulated storage denial. During denial the plain image matched exactly. Four deselect/reselect cycles released and recreated both buffers each time. Removing the camera released all selection storage.

All four concurrent `f12_glow_reference` tests kept the live viewer active while the frozen shot retained its original colour. Compare **decoded RGBA** by running `ffmpeg -v error -i FILE.png -pix_fmt rgba -f hash -hash sha256 -`. All four matched the Stage 4 pixel hash. The initial file-byte comparison used the wrong hash domain. The original and new Vulkan High PNG files were also identical. All four `raster_recovery` runs passed, including Ultra’s forced zero-budget billboard route. The focused CLI and capture tests for opt-in glow, unsupported profiles, automatic fallback and strict capture requests passed (four tests).

**Recommendation** — Keep the existing per-owner rectangles and wide C2. No production change was needed for this stage. The empty-pass control measures a substantial fixed cost but does not identify its cause.

### 6C.1 — Deferred MSAA resolve

The [6C full-grid control](#6c-results) spent 86–92 µs in an empty 4K glow pass. Bevy 0.20.1’s `ViewTarget::get_color_attachment` supplies a resolve target for MSAA. How much of that time goes towards producing a single-sample image that the next pass immediately replaces?

- [x] **A · Isolate the resolve.** Repeat the [empty-pass experiment](#6c-method) on High and Ultra, Vulkan and DX12. Alternate the current attachment with the same attachment using `resolve_target = None`. Keep the 4× RGBA16F view, load/store operations, depth, bindings and zero draws identical. Start at 4K and check resolution scaling at 1080p. Record GPU median, p95 and repeat variation. An empty pass may be optimised away. Confirm any apparent saving with real draws.
- [x] **B · Defer intermediate resolves.** Trace [High](../../../crates/bevy_animated_pointclouds/src/render/indirect/standard.rs), [Ultra](../../../crates/bevy_animated_pointclouds/src/render/raster/pass.rs) and [glow presentation](../../../crates/bevy_animated_pointclouds/src/render/glow.rs) per view. Identify the next reader of resolved colour. In an isolated prototype, skip a resolve only when a later pass will load the same stored multisample colour and resolve it before that reader. Base this decision on passes ready to run. Preserve the final resolve and retain the current behaviour whenever the next pass is uncertain.
- [x] **C · Verify correctness and recovery.** Compare decoded RGBA against the approved controls for no glow, one owner, overlapping owners and private fades with and without glows. Check missing pipelines, storage denial, fallback, resize and camera removal. Verify simultaneous viewer and F12 cameras, multiple views and Photographrwr exports independently. Require exact matches and current frames on each backend.
- [x] **D · Measure the whole sequence.** Use the [benchmark skill](../../skills/benchmark-lab-bench/SKILL.md) for matched release runs in both orders. Repeat the close, full and partial scenes at both resolutions, including DX12 High partial. Compare GPU time from the first affected pass through the final resolve, then measure serial host intervals separately. Record median, p95, memory and any regressions against the unchanged renderer.

**Review before 6D** — The user approved deferred MSAA resolves for High and Ultra after reviewing image parity, recovery and complete sequence timings.

#### 6C.1 method

Prepare the [6C archive](#6c-method), including both fixtures. Apply the [resolve patch](../ref/plan_00046_resolve.patch) in that copy only. Build the release tests as in 6B. The patch adds a separate `resolve46` binary for CLI checks. Use the [same supervisor](#6a-evidence), DXC, profiles and resolutions. Keep the pair, wide C2, scissors and 4× RGBA16F attachment fixed.

- **Empty pass** — Run `selection_active_cost` with `RWR_46_GPU=1` and `RWR_46_EMPTY=1`. The preceding opaque pass still resolves. The two alternatives omit both glow draws, bind the same resources and vary only the glow resolve target.
- **Real draws** — Clear `RWR_46_EMPTY`. Time the opaque Standard presentation, both fields and their glow through the final resolve as one GPU interval. Disable the inner timestamps. Run again without `RWR_46_GPU` for serial host updates. The timed scenes have two opaque owners. Private passes have separate correctness checks.
- Alternate current → deferred → deferred → current, with 16 consecutive ready frames and 120 samples per interval. Set `RWR_46_REVERSE=1` to exchange the two orders. Each case starts with selection cleared. Require consecutive reports, stable generation and expected owner and actor counts.

#### 6C.1A and B results

Empty full-grid glow pass in µs. Each cell averages the two interval medians / p95s. Repeat medians differed by at most 0.3 µs. The eight runs recovered. DX12’s near-zero result is consistent with eliding an empty pass.

| View | Resolve | Skip | Median saved |
| --- | ---: | ---: | ---: |
| Vulkan High 4K | 92.2 / 93.4 | 7.2 / 7.4 | 85.0 |
| DX12 High 4K | 86.1 / 87.7 | 0.3 / 0.3 | 85.9 |
| Vulkan Ultra 4K | 92.2 / 94.3 | 7.2 / 7.4 | 85.0 |
| DX12 Ultra 4K | 86.3 / 87.7 | 0.3 / 0.3 | 86.0 |
| Vulkan High 1080p | 22.9 / 24.6 | 4.4 / 5.9 | 18.6 |
| DX12 High 1080p | 23.3 / 23.6 | 0.3 / 0.3 | 23.0 |
| Vulkan Ultra 1080p | 23.2 / 23.6 | 4.4 / 4.6 | 18.8 |
| DX12 Ultra 1080p | 23.4 / 23.7 | 0.3 / 0.3 | 23.2 |

**Which pass resolves?** Both renderers retain the same stored multisample colour until the last scheduled writer. No intervening field, raster or filtering step samples resolved colour. The next consumer outside composition, such as post-processing or capture, still gets a resolved image. This is a per-view decision.

- High’s opaque presentation defers for a prepared glow or a queued private fade. Ultra also checks the remaining prepared layers. With neither present, Standard resolves immediately.
- An opaque glow resolves unless a private pass follows. A mixed pair waits for the private field. Private glow always precedes the private surface presentation, which resolves at the end. A missing glow pipeline or rejected storage produces no prepared glow.

#### 6C.1C results

All 40 supervised checks recovered on the RTX 5070 Ti. Compare within each API and profile. These runs check correctness only.

| Fixture | Procedure and result |
| --- | --- |
| `selection_active_cost` | Set `RWR_46_IMAGES=1` and `RWR_46_REFERENCE` to each corresponding 6B image directory. All 72 RGBA buffers matched across three scenes, both resolutions, High and Ultra, Vulkan and DX12, off, one and paired. |
| `raster_selection_fade` | All 20 stable captures matched 6A. Check plain, solo, restored pair, rear again and solo plain. Exclude variable pipeline warmup attempts. |
| `raster_fade` | Use the exact test name. Run first with `RWR_46_CONTROL=1`, then unset it. All 24 images matched, including the two rear-only views per run. |
| `selection_lifetime` and `raster_recovery` | Use the 6C resize allowance. Exercise camera movement, resize, selection churn, simulated storage denial and unavailable pipeline, then removal. Plain pixels returned during both forced failures and glow recovered exactly. Camera removal released selection storage. Ultra’s forced zero budget fell back to billboards and recovered. |
| `f12_glow_reference` | The viewer kept composing while the second camera photographed frozen cyan and the live selection changed to red. All four decoded F12 images matched the [Stage 4 reference](#stage-4-evidence). The live camera check uses render reports. |
| Photographrwr | Build `cargo build --locked --offline --release --bin resolve46` in the archive. Repeat the Stage 4 shot with and without `--glow`. All eight decoded images matched their respective hashes. |

Four focused workspace tests passed for CLI opt-in, required glow, Auto fallback and strict capture versus F12 submission. No interactive viewer run.

#### 6C.1D results

All 70 supervised runs across A–D recovered. [Full timings and reverse-order checks](../ref/plan_00046_resolve.md) cover 11,520 GPU samples with real draws and 20,160 serial host updates. All GPU intervals delivered 120 fresh results with no missing frames. The timed runs retained identical actor counts, radii, scissor areas and workgroup counts. Local logs are under `target/gpu-benchmark/46zd/`.

| Paired glow | Median GPU saving across 12 comparisons | Largest same-mode repeat difference |
| --- | ---: | ---: |
| 1080p | 13.2–38.4 µs (6–15%) | 7.4 µs |
| 4K | 76.9–92.3 µs (10–14%) | 5.4 µs |

Both deferred interval medians beat both current medians in every comparison. GPU p95 improved in 23 of 24 cases. Vulkan Ultra 4K close rose from 925.2 to 928.8 µs. The scope includes Standard presentation and the glow work. These percentages apply only to that sequence.

**Host checks** — DX12 High 4K partial improved by 0.082 and 0.092 ms across the two orders. DX12 High 1080p full looked slower twice and faster twice. Vulkan Ultra 4K full and partial also reversed direction. No consistent material host penalty emerged. The earlier 6C comparison of selection off versus on asks a different question. The cost of enabling glow remains.

**Memory** — The prototype uses the existing multisample and resolve attachments. No new texture or buffer. Selection allocations peaked at 12.44 MiB and varied by at most 48 bytes within a matched scene. Peak sampled board growth in timing runs reached 1,001 MiB at 1080p and 2,533 MiB at 4K. Each process exercised both variants, so these peaks cannot isolate their individual memory cost.

**Recommendation** — Defer intermediate resolves in High and Ultra. Keep the final resolve, all fallback paths and the existing scissors. Retain one check for a prepared later writer and one for rejection with no later writer. Review before integration. Evidence covers one GPU, frozen paired scenes for timing and separate correctness checks for fades, exports and recovery.

### 6D — Regression checks and adoption

- [x] Retain small regression checks for disabled, single, overlap, fade and export paths. Record hashes, commands, limits and deferred work. Preserve evidence before removing research code.
- [x] Reviewed the [README](../../../README.md), [embedded defaults](../../../assets/settings.default.toml) and [renderer guide](../../../crates/bevy_voxel_anim/docs/render-architecture.md). The viewer starts with glow off. Cyan and Dark use the adjustable 4–16 px range by default. F12 freezes the active style. Photographrwr keeps its independent 12 px cyan preset at 75% strength with `--glow`.

**Production integration** — Working tree on `7f8d438`. [ViewColour](../../../crates/bevy_animated_pointclouds/src/render/standard.rs) chooses the final writer independently for each camera from prepared work. The new test covers Standard alone, a ready glow and a private fade with or without glow. High and Ultra use the same rule, including captures. Preserve Bevy’s load and store operations and request each attachment only when recording the pass. The [architecture guide](../../../crates/bevy_voxel_anim/docs/render-architecture.md) explains the ordering. The [6C.1 measurements](../ref/plan_00046_resolve.md) are from the isolated prototype. No trial switches or timestamps were added to production.

**Verification** — Run `cargo fmt --all --check`, `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings`, `cargo test --locked -p bevy_voxel_anim --lib` and `cargo test --locked -p animatrwr --lib --bin animatrwr`. Formatting and strict Clippy passed. The ordinary suites passed 294 renderer, 222 application library and 43 CLI tests. They ignored 137, 34 and five respectively. Run the selected ignored tests separately as below.

Use the 6C.1 supervisor settings with the workspace debug test binaries and `cargo build --locked --bin animatrwr`. Use fresh `RWR_CAMERA_OUTPUT` paths per test. All 28 main runs recovered on Vulkan and DX12, High and Ultra. Local reports are under `target/gpu-benchmark/46ze/`.

- `selection_glow_follows_the_grid`, `raster_selection_fade` and the exact `raster_fade` test matched 32 grid and selection images, 20 stable fade images and 24 travel images against 6A and the 6C.1 controls. `raster_recovery` passed on all four routes.
- `f12_glow_reference` and the [Stage 4 shot](#stage-4-evidence) with and without glow reproduced the approved decoded RGBA hashes across 12 PNGs.
- On Vulkan the five `photographrwr_` fixtures and three `f12_preserves_pose` or `f12_preserves_frozen_ranges` tests passed individually. The first `photographrwr_skeleton_excludes_voxels` invocation failed with “no visible foreground”. It reported `voxel_path=n/a` and recovered. Four fresh runs of the same binary passed. The cause is unresolved.

#### Viewer glow scaling trial

- [x] **Option B** — Starting from `74d0e41`, change the [viewer curve](../../../src/plugins/viewer/glow.rs) to smoothstep from 1 to 6 physical pixels per world unit at the actor’s rest centre. Default to 8–16 px. At 2.5 px per unit the radius now reaches 9.73 px, down from 15 px. The [Stage 5](#adjustable-viewer-radii) and 6C.1 evidence describes the earlier 5–15 px curve. Saved radii still override defaults. F12 follows the live radius and the CLI keeps 12 px.
- [x] Run `cargo test --locked -p animatrwr --lib` (222 passed, 34 ignored), formatting and the supervised `selection_glow_follows_the_grid` test. All four High and Ultra runs recovered on Vulkan and DX12 under `target/gpu-benchmark/46zf/`. The single view reached 16 px and the grid reached 8 px. Eight glow-off controls matched 6A. Strict application Clippy remains blocked by warnings in unchanged files.
- [x] **4–16 px trial** — The user found 8 px too large at range. Lower only the distant default to 4 px. Keep the 1–6 px per unit smoothstep, 16 px close radius and seven-tap blur. At 2.5 px per unit, the radius drops from 9.73 to 6.59 px. At the midpoint it drops from 12 to 10 px.
- [x] **4–16 px verification** — Repeat the Option B checks under `target/gpu-benchmark/46zg/`. All four supervised runs passed and recovered. At 800 × 600, count changed RGBA pixels between dark-background cyan and off. High fell from 891 to 593 and Ultra from 888 to 591 on both APIs. Single, returned and glow-off images matched Option B exactly. The library suite passed 222 tests with 34 ignored. Formatting passed and Clippy reported warnings only in unchanged files.
- [x] **Viewer review** — The user accepted the 4–16 px scaling after reviewing the distant glow. The [Stage 5 controls review](#stage-5-viewer-checks) and automated grid, return and F12 checks above cover the remaining interactions. The user reported intermittent Ultra grid popping during close approaches. [Plan 41](../plan_00041_smooth_gpu_indirect_and_model_fades.md#high-versus-ultra-near-camera-pop) tracks the reproduction separately.

**Checkpoint C approved** — Adopt Enhanced as an opt-in selection effect on High and Ultra. Keep Standard as the default.

## Future work

**Larger effects** — Compare physical versus resolution-relative widths at 1080p, 1440p and 4K. Before raising the 16 px renderer limit, investigate jump distances, scratch bounds, blur support and cost for 32 and 64 px radii.

**Photographrwr glow controls** — Extend `--glow` with optional colour, strength and radius overrides for shots, sequences and catalogues. Share validation and units with the viewer controls. Preserve the current steady preset for bare `--glow` and clean exports when omitted. Keep CLI results independent of saved viewer preferences. Check invalid combinations, clipping at the image edge and deterministic playback before exposing more effects.

## Review log

| Checkpoint | Evidence and decision |
| --- | --- |
| A · Visual target | [Stage 1 evidence](#stage-1-evidence) at `e037987` · Approved a steady opt-in glow on High and Ultra, 12 px near and 6 px distant at 75% strength, with foreground attenuation. |
| Stage 2 · Visual review | The user preferred distance plus blur in the interactive comparison at `e50f653`. Keep it as the baseline while testing a slightly stronger blur. |
| Stage 3A · Blur width | Seven taps approved for High and Ultra. Keep current radii pending a separate review of the distant glow. |
| Stage 3B · Two owners | Visual comparison accepted for now. Both depth orders verified on clear background. Investigate the [edge discrepancy](#3c--depth-and-occlusion) before drawing conclusions about per-sample occlusion. |
| Stage 3C · Occlusion | [Four-sample replay](#3c--depth-and-occlusion) explained the panda edge by rounding and confirmed wall rejection. Keep those controls. |
| Stage 3C · Visual feedback | Approved [owner and depth checks](#3c1--foreground-glow-over-a-background-character) and a [depth-weighted dominance trial](#3c3--compare-depth-weighted-dominance). [Review the comparison](#3c4--interactive-review) before fading. |
| Stage 3C.1 · Foreground glow | [Owner-aware sample checks](#3c1--foreground-glow-over-a-background-character) passed. Keep the palette and blend unchanged for the hand review. |
| Stage 3C.2 · Palette | [Matched controls](#3c2--isolate-the-palette) isolate the grey overlap. User approved retaining both palettes for the blend comparison. |
| Stage 3C.3 · Blend | [Depth weighting](#3c3--compare-depth-weighted-dominance) favours the nearer glow smoothly. Review against A before adoption. |
| Stage 3C.3B · Hand contact | The user preferred [wide C2](#3c3b--soft-occlusion-around-the-foreground-silhouette) in the visual comparison. Retain both palettes for 3C.4. |
| Stage 3C.4 · Opaque occlusion | [All four runs passed](#3c4--interactive-review). The user approved wide C2 after visual review. Retain both palettes for fading. |
| Stage 3D · Fading | [Rear transmission verified](#3d--fading). The user approved [3D.1](#3d1--keep-selection-glows-during-camera-fades) to keep fading actors eligible for selection glows on High and Ultra. |
| Stage 3D.1 · Selection during fades | [GPU comparison](#3d1--keep-selection-glows-during-camera-fades) and ordinary renderer checks passed on both profiles and APIs. User requested 3E. |
| Stage 3E · Motion | [Motion comparison](#3e--motion) passed replay and selection checks. Review the cyan transition during the slow pan. |
| B · Composition | Approved wide C2, two stable owners and per-sample depth rejection. Defer smoothing the [slow-pan transition](#3e--motion). |
| Stage 4 · Exports | User chose frozen F12 selection and opt-in steady CLI glow. [File comparisons](#stage-4-evidence) passed on both backends with the one-pixel cross-mode difference recorded above. |
| Stage 5 · Radius and controls | [Seven-position comparison](#stage-5-range-comparison) checked in headless Edge at native size, in greyscale and during zoom. User approved 5 px, both steady choices, preview and reset, and tracking the active model in the interactive grid. [Interactive review](#stage-5-viewer-checks) passed. |
| Stage 5 · Adjustable radii | User approved configurable limits with 5–15 px defaults. [Verification](#adjustable-viewer-radii) passed for the viewer and unchanged grid. |
| Stage 6C.1 · Resolve | User approved the [deferred resolve](#6c1d-results) for High and Ultra. Integrated and checked in 6D. |
| C · Adoption | User approved the [4–16 px viewer trial](#viewer-glow-scaling-trial) on top of `74d0e41`. Retain wide C2 blending, the seven-tap blur and deferred MSAA resolves. |
