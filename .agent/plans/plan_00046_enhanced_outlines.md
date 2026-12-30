# animatrwr — Enhanced outlines and visual effects

**Handover** — Checkpoint A approved on `e037987`. [Stage 2](#stage-2--one-selected-actor) is next. Prototype a steady selection glow for one actor on High and Ultra. Open `renders/outline-46/index.html` locally or [rebuild the reviewer](#reproduce-the-review). Standard remains the [capture reference](archive/plan_00025_compute_rasterisation.md#96c--verify-capture-and-export). Keep the [Photographrwr default](../../README.md#headless-png-export) independent of this investigation.

Can a subtle halo make a selected character easier to follow without obscuring its silhouette, leaking through scenery or making distant crowds harder to read? Start with one actor, then test adjacent and overlapping effects. Keep Enhanced opt-in and give Standard users a path with no extra work or allocations when effects are off.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Recover the visual reference](#stage-1--recover-the-visual-reference) | [Complete](#stage-1-evidence) · Checkpoint A approved |
| 2 | [One selected actor](#stage-2--one-selected-actor) | Next |
| 3 | [Depth, overlap and motion](#stage-3--depth-overlap-and-motion) | Pending · Checkpoint B |
| 4 | [F12 and Photographrwr](#stage-4--f12-and-photographrwr) | Pending |
| 5 | [Controls and accessibility](#stage-5--controls-and-accessibility) | Pending |
| 6 | [Cost and adoption](#stage-6--cost-and-adoption) | Pending · Checkpoint C |

## Stage 1 — Recover the visual reference

- [x] Trace [Plan 33](archive/plan_00033_screen_space_outlines.md#stage-10-results), its historical fixtures and the remaining [contour shader](../../crates/bevy_voxel_anim/src/shaders/raster/contours.wesl). Identify which glow code still compiles in the shipping pipelines. Use the retired experiment revision only to recover missing evidence.
- [x] Freeze a cowboy, panda, overlapping pair and a distant LAB BENCH selection. Save Standard references with pose, camera, dimensions, backend and decoded RGBA hashes. Include a bright background and a dark one.
- [x] Compare a solid selection halo, a soft glow and a short damage pulse. Propose the first effect, screen width and behaviour through a partially faded actor for Checkpoint A.

**Checkpoint A approved** — Start with a steady per-character selection glow on High and Ultra. Keep the existing graphics profiles in [Plan 27](plan_00027_point_cloud_render_strategies.md#25d--review-promotion).

### Stage 1 evidence

All 12 original PNGs in `renders/glow-2bffe5c/` matched the [Plan 33 SHA-256 records](ref/plan_00033_glow_captures.csv) using `Get-FileHash`. No rebuild needed. The approved wide effect C used half-resolution Euclidean jump flooding, Gaussian falloff, separable blur and bilinear reconstruction. [Plan 33's final cost comparison](archive/plan_00033_screen_space_outlines.md#stage-10-results) excluded that effect.

[High](../../crates/bevy_voxel_anim/src/render/indirect/standard/filter.rs) and [Ultra](../../crates/bevy_voxel_anim/src/render/raster/pipelines.rs) both select `RINGS` and `VIEW_BATCH` without `GLOW`. The [remaining shader](../../crates/bevy_voxel_anim/src/shaders/raster/contours.wesl) has a small local five-tap blur branch. The batched style uses the glow word for crease strength. The [binding tests](../../crates/bevy_voxel_anim/src/render/raster/tests/scale/bindings.rs) still exercise non-batched variants. Turning on a flag alone cannot restore C.

### Visual comparison

The [capture fixture](ref/plan_00046_capture.rs) freezes the real offscreen viewer in `game/vanilla` with local `running` at 0.20 s. High and Ultra each rendered 14 RGBA8 frames per backend at 800 × 600, 4× MSAA and 45° vertical FOV on an RTX 5070 Ti. Both backgrounds use sRGB, dark `#21232c` and light `#efebde`. The HUD is hidden.

| Scene | Camera and actor positions | Review finding |
| --- | --- | --- |
| Cowboy and panda | Camera (0, 27.5, 102) looking down −Z. Each at the origin. | A 3 px solid ring is distinct against light ground. The soft glow keeps the edge of the hat and the black contour easy to follow. |
| Overlap | Same camera. Cowboy (−9, 0, 0), panda (10, 0, −34). Capture both and each alone. | Select the rear panda and vary front opacity. Full strength through the cowboy would hide the separation around his hand. |
| LAB BENCH | 274 actors, grid camera (1256.9375, 1574.5, 1256.9375), quaternion (−0.32379538, 0.35841084, 0.13412043, 0.8652803). Repeat without the cowboy at (65, 0, 65). | The 9 × 13 px selection needs a smaller radius. Compare the 4× crop with Full frame. A 6 px glow draws attention without recolouring neighbouring bodies. |

All four supervised runs and the Vulkan High pilot completed both boundaries and recovered. Every readback required a complete profile report. All 28 Vulkan/DX12 pairs matched exactly within their profile. **Keep separate High and Ultra controls.** Across profiles, the cowboy differed at 11 pixels, panda 35, pair 27 and grid 2,581 of 480,000 on either background. These differences exist in Standard before any effects. Keep the [56 decoded RGBA hashes](ref/plan_00046_hashes.csv) as the baseline.

The [browser study](ref/plan_00046_review.html) uses resolved masks from the isolated actors and the grid difference. It previews a full-resolution ring, half-resolution Euclidean jump flood with Gaussian falloff, five-tap separable blur and bilinear reconstruction, and a 420 ms hit. It blends in linear light. The opacity slider mixes the opaque pair and the rear-only capture. This approximates ordered composition. Only the hit animates. Moving geometry, scene depth, subpixel coverage and GPU cost still need the later stages.

**Checks.** Headless Edge passed all 32 combinations of scene, background, backend and profile. Checked Standard against captured bytes, preservation of selected bodies and the opaque foreground, the hidden endpoint, partial fade and pulse peak and return. Inspected the cowboy, bright panda, grid and both overlap selections. Regeneration reproduced the standalone page and manifest byte for byte.

**Approved visual target.** Start with a 12 px falloff radius up close and 6 px in the distant grid at 75% strength. Use these presets to evaluate the prototype before choosing a distance curve. Keep full-resolution Standard ink. Opaque foreground blocks the rear glow. A partially faded foreground transmits the rear contribution in proportion to its transparency. Keep the solid ring as a high-contrast alternative and the pulse for later.

### Reproduce the review

Use the [GPU supervisor](../skills/benchmark-lab-bench/SKILL.md#register-a-new-workload) for one process at a time. Check existing hashes before regenerating frames. On the reviewed revision, temporarily add the following line after `mod sweep;` in [the viewer raster tests](../../src/plugins/viewer/tests/offscreen/colour/raster.rs), then remove that line after building.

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

The [builder](ref/plan_00046_review.cjs) uses Node 24 built-ins and writes a fresh, self-contained `index.html` and `hashes.csv`. Compare the latter with the reference before accepting a new baseline. No server or installed game is needed for the built page.

## Stage 2 — One selected actor

- [ ] Reuse Standard’s surface ownership, depth and full-resolution ink. Keep black interior creases and independent exterior colour. Store effect properties per actor, separately from point records.
- [ ] Start with the approved half-resolution Euclidean jump flood, Gaussian falloff, separable blur and bilinear reconstruction. Compare with an unblurred control. Restrict dispatch to affected bounds plus the full halo and blur radius.
- [ ] Specify linear premultiplied colour and coverage at each boundary. Keep solid contours sharp. Verify that disabling the effect restores the exact Standard image and releases unused scratch storage.

## Stage 3 — Depth, overlap and motion

- [ ] Test adjacent colours, a crossing pair, a foreground wall, screen edges and near-camera fading at 4× MSAA. Compare two candidate owners with an independent reference. Document where a third owner can change the result.
- [ ] Check occlusion at each sample and prevent glow bleeding through opaque surfaces. Preserve independent translucent surfaces and the [renderer’s transparency requirements](../../crates/bevy_voxel_anim/docs/render-architecture.md).
- [ ] Evaluate animated width and colour without modifying geometry. Inspect slow movement for shimmer, stale tiles, abrupt owner changes and halos left behind after despawn.

**Checkpoint B** — Agree on ownership, depth rejection and blending. Retire a prototype if it changes unaffected ink or cannot respect occlusion.

## Stage 4 — F12 and Photographrwr

- [ ] Freeze effect phase, strength, owner and colour at F12 keypress. Keep the live camera independent. Decide whether a selection aid belongs in exported art or needs an explicit opt-in.
- [ ] Match High and Ultra on shots, timed sequences and catalogue changes. Define deterministic effect time for paused poses and loops. Test transparent margins and a deliberately cropped halo.
- [ ] Composite straight-alpha PNGs over black, white and checkerboard backgrounds. Check for double coverage, dark fringes and hidden RGB. Decide how to represent light extending beyond the silhouette in ordinary PNGs.

## Stage 5 — Controls and accessibility

- [ ] Review settings, per-character overrides and optional export flags together. Keep an off switch and a steady, non-flashing alternative. Check legibility without relying on hue alone.
- [ ] If approved, use the [viewer conventions](../../docs/viewer-development.md) for actions, Feathers, localisation and validated settings. Confirm live changes and reset behaviour.

## Stage 6 — Cost and adoption

- [ ] Follow the [benchmark skill](../skills/benchmark-lab-bench/SKILL.md) on Vulkan and DX12. Compare Standard, Enhanced off, one active effect and a crowded view at 1080p and 4K. Include concurrent F12 capture, resize and allocation failure.
- [ ] Report median and p95 frame time, per-pass GPU time, allocated bytes per view and peak memory. Check automatic fallback and explicit export failures. Keep image comparisons separate from timing.
- [ ] Record the smallest lasting regression checks, reference hashes, recovery commands and any reasons to defer adoption. Preserve evidence before removing research code.

**Checkpoint C** — Choose whether to ship, refine or retire Enhanced. Review defaults and documentation separately.

## Review log

| Checkpoint | Evidence and decision |
| --- | --- |
| A · Visual target | [Stage 1 evidence](#stage-1-evidence) at `e037987` · Approved a steady opt-in glow on High and Ultra, 12 px near and 6 px distant at 75% strength, with foreground attenuation. |
| B · Composition | Pending |
| C · Adoption | Pending |
