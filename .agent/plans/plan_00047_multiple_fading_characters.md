# animatrwr — Multiple fading characters on High and Ultra

**Status** — Proposed · Build on the existing 4× MSAA order-independent transparency (OIT) compositor · Baseline `f552bce`

**Handover** — Start with [Stage 1](#stage-1--qualify-the-existing-two-ghost-reference). The two-ghost experiment survived renderer cleanup. Reproduce it alongside [Plan 41’s viewer fallback](plan_00041_smooth_gpu_indirect_and_model_fades.md#wider-automatic-range) before changing dependencies. Keep the existing zero- and one-fade paths. No production changes yet.

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Qualify the existing two-ghost reference](#stage-1--qualify-the-existing-two-ghost-reference) | Next · Checkpoint A |
| 2 | [Integrate the compositor](#stage-2--integrate-the-compositor) | Proposed |
| 3 | [Generalise the voxel provider](#stage-3--generalise-the-voxel-provider) | Proposed · Checkpoint B |
| 4 | [Bound memory and replay deep stacks](#stage-4--bound-memory-and-replay-deep-stacks) | Proposed · Checkpoint C |
| 5 | [Verify and adopt](#stage-5--verify-and-adopt) | Proposed · Checkpoint D |

## What we already have

[Plan 25 §9.4A–C](archive/plan_00025_compute_rasterisation.md#94ac-results) demonstrated two independently fading characters, intersecting limbs, a moving transparent pane and camera reversal. At 256 × 256 on Vulkan and DX12, the 15 full-frame comparisons per backend were within one 8-bit channel step of the CPU reference. The tilted pane had separate analytical probes. The experiment used two full-view reservations, half-opacity surfaces and Standard outlines.

The [retained fixture](../../crates/bevy_voxel_anim/src/render/raster/tests/ghosts.rs) prepares two independent Standard surfaces. Its [provider](../../crates/bevy_msaa_oit/src/experimental.rs) has two ways to present them.

| Scene | Existing implementation | Production work |
| --- | --- | --- |
| Fading characters alone | The provider’s standalone callback orders and blends the pair. | Extend the voxel-only resolve beyond two inputs without paying for mesh capture. |
| Fading characters and participating meshes | The mixed resolver interleaves voxel winners and captured mesh fragments at each MSAA sample. | Supply the same variable set of surfaces and preserve [Plan 37’s mesh limits](../../crates/bevy_msaa_oit/README.md#what-works). |

Today [`bevy_msaa_oit`](../../crates/bevy_voxel_anim/Cargo.toml) is a development dependency. [High](../../crates/bevy_voxel_anim/src/render/indirect/standard.rs) rejects a second private draw. [Ultra](../../crates/bevy_voxel_anim/src/render/raster.rs) reserves one optional private pass. Both can fall back to [ordinary rendering](../../crates/bevy_voxel_anim/src/render/surface.rs) even if the silhouettes never touch. Sorting whole actors by distance can reverse the correct order on part of an intersection.

**Goal** — Remove actor count as a reason for fallback. Follow the [surface opacity contract](../../crates/bevy_voxel_anim/docs/render-architecture.md#surface-opacity-contract). Select each character’s nearest surface, including outline-only coverage, independently at each sample. Apply opacity once, order against other surfaces and participating fragments, then blend premultiplied linear colour before MSAA resolve. Two half-opacity characters over an opaque wall contribute 50% front, 25% rear and 25% wall.

## Stage 1 — Qualify the existing two-ghost reference

- [ ] Run [`verify_bevy_ghosts`](../../crates/bevy_voxel_anim/src/render/raster/tests/ghosts/check.rs) alongside the hardware [`native_winners`](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit.rs) and [`intersections`](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit/live.rs) controls on Vulkan and DX12. Trace standalone and mixed routing separately. Check moving glass, opaque occlusion, coincident depths, crossing limbs and camera reversal against the CPU blend and analytical probes.
- [ ] Compare approved hashes first. Preserve [Plan 42’s unresolved historical discrepancy](archive/plan_00042_renderer_research_cleanup.md#stage-3u--sparse-surface-controls) separately. Twelve older two-character captures differed from `b197176` before cleanup. Keep those references alongside the later passing controls.
- [ ] Reproduce the [mixed camera test](../../src/plugins/viewer/tests/offscreen/colour/raster/sweep.rs) on High and Ultra. Place the snowman and panda 65 units apart at 115° vertical field of view. Move from the midpoint to X +6 at Z +10 and back. Compare automatic 20–40 and 15–30 with fixed 15–30 and disabled fading. Record admission, opacity, fallback and recovery.
- [ ] Inventory the adapter’s fixed pair assumptions, shader bindings, view ownership, allocation lifetime and error paths. Record which checks use a full-frame CPU reference and which independently verify the winning geometry.

**Checkpoint A** — Confirm the reference and agree on the smallest provider interface to promote. Review any unexplained mismatches before changing the viewer.

## Stage 2 — Integrate the compositor

- [ ] Move `bevy_msaa_oit` into production dependencies and register `MsaaOitPlugin` once in the viewer. Keep the compositor independent of voxel types. Keep standalone voxel consumers functional without requiring the host to install the plugin.
- [ ] Use the existing [fragment provider interface](archive/plan_00037_unified_transparency.md#5e-results) to connect one voxel provider per eligible view. Start with the verified pair behind an explicit trial selection. Keep CPU readbacks and test fixtures out of the frame loop.
- [ ] Check HDR colour, sampleable opaque depth, 4× MSAA, storage bindings, pipeline readiness and memory before taking ownership. Submit a complete view through exactly one route. Preserve ordinary rendering on rejection and report the reason. Check that removing a participant or camera releases its state.
- [ ] Verify standalone and mixed callbacks are mutually exclusive. Only opted-in meshes share OIT ordering. Keep non-participants on Bevy’s ordinary path and avoid duplicate draws.

## Stage 3 — Generalise the voxel provider

- [ ] Replace the fixed pair with a per-view list of visible partial actors. Give each a stable identity, independent opacity, projected bounds and surface location, including repeated instances of one model. Keep opaque depth, hidden actors and High’s occluder list consistent.
- [ ] Feed the same provider from High’s hardware depth and owner attachments and Ultra’s compute winners. Retain each actor’s winners before reusing scratch. Preserve Standard ink, depth rejection and selection glow. The two-owner glow policy must never truncate transparency.
- [ ] Extend standalone traversal and mixed gathering together. Compare zero, one, two, three and deeper stacks, unequal opacities, reversed spawn order, exact ties and intersections that change order within one pixel. Check continuity as actors enter and leave the partial set.
- [ ] Keep the existing zero- and one-fade paths when no participating mesh needs shared ordering. Route even one fading character through mixed ordering when required. Keep the count-based production fallback until the replacement qualifies.

**Checkpoint B** — Review High and Ultra against the same per-sample reference. Confirm both routes preserve the rear character and never reveal a character’s own interior.

## Stage 4 — Bound memory and replay deep stacks

- [ ] Measure surface storage, compositor output and fragment scratch separately. Avoid a full viewport allocation per character. Start with [sparse independent winners](archive/plan_00035_surface_storage.md). Compare [regeneration on demand](archive/plan_00025_compute_rasterisation.md#94f4-results) if storage dominates.
- [ ] Restrict work to occupied tiles. Consider grouping disjoint coverage only with conservative bounds including ink and glow. Require proof of depth separation before using a whole-actor order.
- [ ] Reuse [exact replay](archive/plan_00037_unified_transparency.md#deep-mesh-stacks) for deeper stacks. Extend [`native_stack`](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit/limits.rs) to test below, at and above the eight-key window with ties and interleaved mesh fragments. Distinguish sort capacity from capture pool exhaustion. Retry bounded batches or reject the complete result on resource failure. Never silently truncate layers.
- [ ] Exercise sparse and dense crowds, repeated zoom, two cameras, resizing and forced pressure. Measure peak and retained memory, replay count, recovery and the cost of extra passes.

**Checkpoint C** — Agree on memory limits, deep-stack handling and recovery. Keep actor count independent of scratch capacity.

## Stage 5 — Verify and adopt

- [ ] Use [supervised comparisons](../skills/benchmark-lab-bench/SKILL.md) on Vulkan and DX12 at 1080p and 4K. Compare zero, one, two and many partial actors against the current viewer. Separate cold entry from steady-state median and p95. Verify that ordinary scenes avoid extra OIT allocations and dispatches.
- [ ] Review moving LAB BENCH overlaps, automatic and explicit fades, glow, settings changes and camera reversal. Check High visibility telemetry, Ultra admission, F12 and Photographrwr isolation. Leave GPU-built indirect dithering in Plan 41.
- [ ] Replace count-based fallback assertions with native overlap and recovery checks after parity passes. Retain forced-failure controls and the two-ghost oracle. Update the renderer architecture, supported mesh scope and crate documentation.

**Checkpoint D** — Decide on High and Ultra adoption separately after visual review, performance and recovery checks. Record any remaining limits.

## Review log

| Checkpoint | Evidence | Decision |
| --- | --- | --- |
| A · Reference and interface | | |
| B · Native composition | | |
| C · Capacity and replay | | |
| D · Adoption | | |
