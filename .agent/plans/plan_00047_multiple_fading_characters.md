# animatrwr — Multiple fading characters on High and Ultra

**Status** — Proposed · Native camera fades first · Follow-up to [Plan 41](plan_00041_smooth_gpu_indirect_and_model_fades.md#stage-4--verify-interactions)

**Handover** — Start with the snowman and panda in [the mixed camera test](../../src/plugins/viewer/tests/offscreen/colour/raster/sweep.rs). The current test expects ordinary rendering during overlap. Preserve that control until both native paths have a verified replacement. No multiple-actor implementation has been approved yet.

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Reproduce and classify](#stage-1--reproduce-and-classify) | Next |
| 2 | [Independent surfaces](#stage-2--independent-surfaces) | Proposed · Checkpoint A |
| 3 | [Intersecting surfaces](#stage-3--intersecting-surfaces) | Proposed · Checkpoint B |
| 4 | [Adoption](#stage-4--adoption) | Proposed · Checkpoint C |

## Why the second actor changes the whole view

At `5ab4961`, opaque actors can share one nearest surface per sample. A fading actor must preserve the scene behind it. Choose its nearest voxel first, then blend that surface and its ink once. Combining two fading actors in the same nearest-only surface discards the rear actor. Blending every voxel makes the front actor opaque through accumulation.

- [High](../../crates/bevy_voxel_anim/src/render/indirect/standard.rs) collects private draws but rejects a second one. It reuses the opaque hardware attachments after presenting the opaque scene.
- [Ultra](../../crates/bevy_voxel_anim/src/render/raster.rs) stores one optional private actor and budgets a second full-view pass. A second partial actor fails admission.
- [Ordinary rendering](../../crates/bevy_voxel_anim/src/render/surface.rs) sorts actors by distance and can draw them independently. This preserves a usable image but loses the native path. One object order can be wrong where actors intersect.

**Goal** — Remove actor count as a reason for fallback. Preserve the [surface opacity contract](../../crates/bevy_voxel_anim/docs/render-architecture.md#surface-opacity-contract) at each of the four MSAA samples. Keep memory bounded and allow additional work for deeper stacks. Retain explicit recovery for unsupported devices, pending pipelines and genuine resource failures.

## Stage 1 — Reproduce and classify

- [ ] Start 65 units apart with automatic 20–40 and 15–30. At a 115° vertical field of view, move the eye from the midpoint to X +6 at Z +10 relative to the axes and back. Check both actors are admitted. Compare automatic, fixed 15–30 and disabled. Record the selected route and effective opacity per actor.
- [ ] Separate simultaneous fading from overlapping pixels. Include disjoint silhouettes, overlapping actors with a known front actor, crossing limbs that exchange depth within one pixel, equal depths and three or more stacked actors. Include an opaque occluder, outlines and selection glow.
- [ ] Reuse the [two-ghost reference](../../crates/bevy_voxel_anim/src/render/raster/tests/ghosts/check.rs) and an independent per-sample CPU blend. Reverse spawn order, move the camera and check continuity as actors enter and leave the partial set. Record how often the simple cases occur on representative LAB BENCH routes.

## Stage 2 — Independent surfaces

- [ ] Keep zero and one partial fast paths. Build a per-view list with stable identities and per-actor opacity. Include only visible partial actors. Decide the route before removing any actor from the opaque batch.
- [ ] Prove disjoint coverage using conservative projected bounds including contour and glow support. For overlap, accept an actor order only when conservative depth intervals prove it. Send ambiguous cases to the existing fallback until Stage 3.
- [ ] On High, trial replaying private draws through reusable attachments. On Ultra, reuse one scratch pass sequentially and measure grouping disjoint actors with per-owner opacity. Avoid allocating one full viewport per actor. Preserve opaque depth and blend in linear colour without translucent depth writes.

**Checkpoint A** — Compare image parity, transitions, passes and peak memory. Decide how much grouping is worthwhile. A distance sort alone cannot qualify intersection support.

## Stage 3 — Intersecting surfaces

- [ ] Restrict exact ordering to ambiguous tiles. Compare [sparse independent winners](archive/plan_00035_surface_storage.md) against [regenerating winners on demand](archive/plan_00025_compute_rasterisation.md). High can capture hardware depth and ownership. Ultra can revisit regional bins.
- [ ] Order one winning surface per actor per sample by depth with stable tie breaks. Blend premultiplied linear colours before resolving MSAA. Preserve ink ownership and depth rejection. Keep the glow owner limit independent of transparency depth.
- [ ] Use bounded batches with continuation for arbitrarily deep stacks. Test beyond each batch boundary, with ties, zero alpha and forced scratch pressure. Never silently drop a layer. Compare with [unified transparency](archive/plan_00037_unified_transparency.md) before promising exact ordering with transparent meshes.

**Checkpoint B** — Require order-independent results when actor order reverses and correct per-sample crossings. Review the shared resolver, replay cost and resource limits.

## Stage 4 — Adoption

- [ ] Run [supervised comparisons](../skills/benchmark-lab-bench/SKILL.md) on Vulkan and DX12 at 1080p and 4K with zero, one, two and many partial actors. Measure cold and steady frames, median and p95, memory, fallback reasons and recovery. Include resizing, two cameras, settings changes and capture isolation.
- [ ] Verify High visibility telemetry and Ultra admission. Replace the count-based fallback assertions only after the new checks pass. Keep regression coverage for genuine failures. Document manual effects and mesh ordering separately.

**Checkpoint C** — Adopt each route only after visual review, measured costs and verified recovery. Keep GPU-built indirect dithering in Plan 41.
