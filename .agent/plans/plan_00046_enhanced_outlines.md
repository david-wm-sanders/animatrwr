# animatrwr — Enhanced outlines and visual effects

**Handover** — Proposed · Stage 1 next · [Plan 25 · 9.6C](archive/plan_00025_compute_rasterisation.md#96c--verify-capture-and-export) signed off at `b31247b`. Standard is the capture reference. Agree on the first effect before implementing Enhanced. Keep the [Photographrwr default](../../README.md#headless-png-export) independent of this investigation.

Can a subtle halo make a selected character easier to follow without obscuring its silhouette, leaking through scenery or making distant crowds harder to read? Start with one actor, then test adjacent and overlapping effects. Keep Enhanced opt-in and give Standard users a path with no extra work or allocations when effects are off.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Recover the visual reference](#stage-1--recover-the-visual-reference) | Next · Checkpoint A |
| 2 | [One selected actor](#stage-2--one-selected-actor) | Pending |
| 3 | [Depth, overlap and motion](#stage-3--depth-overlap-and-motion) | Pending · Checkpoint B |
| 4 | [F12 and Photographrwr](#stage-4--f12-and-photographrwr) | Pending |
| 5 | [Controls and accessibility](#stage-5--controls-and-accessibility) | Pending |
| 6 | [Cost and adoption](#stage-6--cost-and-adoption) | Pending · Checkpoint C |

## Stage 1 — Recover the visual reference

- [ ] Trace [Plan 33](archive/plan_00033_screen_space_outlines.md#stage-10-results), its historical fixtures and the remaining [contour shader](../../crates/bevy_voxel_anim/src/shaders/raster/contours.wesl). Identify which glow code still compiles in the shipping pipelines. Use the retired experiment revision only to recover missing evidence.
- [ ] Freeze a cowboy, panda, overlapping pair and a distant LAB BENCH selection. Save Standard references with pose, camera, dimensions, backend and decoded RGBA hashes. Include a bright background and a dark one.
- [ ] Compare a solid selection halo, a soft glow and a short damage pulse. Decide which effect to implement first, how wide it should be in screen pixels and whether it should be visible through a partially faded actor.

**Checkpoint A** — Review stills and motion. Recommend a steady selection glow first. Decide whether an optional per-character effect can serve both High and Ultra without adding another graphics profile. Keep [Plan 27](plan_00027_point_cloud_render_strategies.md#25d--review-promotion) in sync.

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
| A · Visual target | Pending |
| B · Composition | Pending |
| C · Adoption | Pending |
