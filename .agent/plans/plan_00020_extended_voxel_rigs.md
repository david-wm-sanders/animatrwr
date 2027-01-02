# animatrwr — Separate 17- and 32-matrix pose tables

**Status** — Design agreed · Implementation deferred · Independent of [compute skinning](archive/plan_00018_voxel_rendering.md#stage-7b--compute-skinning)

**Decision** — Support up to 32 bones in `bevy_voxel_anim` using two pose tables. Keep the current 17-matrix rows for vanilla characters. Allocate a separate table with 32-matrix rows only when a larger rig needs it. Both use the same 8-byte voxel points, pooled point pages and shared index buffer. Keep the default RWR loading policy and the [6C direct renderer](archive/plan_00018_voxel_rendering.md#6c4d--compare-and-decide) as controls.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Define compatibility and build fixtures](#stage-1--define-compatibility-and-build-fixtures) | Future · Checkpoint A |
| 2 | [Extend CPU playback and bounds](#stage-2--extend-cpu-playback-and-bounds) | Pending |
| 3 | [Implement separate pose tables](#stage-3--implement-separate-pose-tables) | Pending · Checkpoint B |
| 4 | [Verify mixed rigs and decide](#stage-4--verify-mixed-rigs-and-decide) | Pending · Checkpoint C |

## What limits us today?

The [vanilla shader investigation](archive/plan_00016_investigate_bone_rotational_anomalies.md) found a 17-matrix soldier rendering path. That evidence applies to that path. It does not establish a universal XML limit or imply that RWR can play an extended rig.

| Layer | Current contract | Implication |
| --- | --- | --- |
| [Source and validation](../../crates/rwr_data/src/model.rs) | Strict validation retains every valid stick. A caller can instead request prefix validation. | The existing source representation already supports larger rigs. |
| [Bevy asset conversion](../../crates/bevy_rwr_assets/src/model.rs) | `MAX_BONES = 17` controls prefix validation, stick truncation, first-binding filtering and fixed rest arrays. | Raising it globally can turn a previously ignored missing stick into a load error or bring previously omitted voxels into view. |
| [Playback](../../crates/bevy_voxel_anim/src/animation.rs) and [components](../../crates/bevy_voxel_anim/src/components.rs) | Each stick connects two particles. Each voxel follows one stick. Bone and skin matrices are separate fixed arrays. | Stick count and particle count can differ. Frame compatibility follows particle count and order. Weighted skinning and a new animation format are out of scope. |
| [Point packing](../../crates/bevy_voxel_anim/src/point_buffer.rs) and [shader](../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl) | The first word holds three biased 9-bit axes and a 5-bit bone. The second holds linear RGBA8. A compile-time check caps the layout at 32 bones. | IDs 0–31 fit. ID 32 needs a sixth bit. The CPU's `u32` field already has room. |
| [Pose table](../../crates/bevy_voxel_anim/src/poses.rs) and [draw preparation](../../crates/bevy_animated_pointclouds/src/render/mod.rs) | A 16-bit slot selects a row of 17 matrices. The bone selects a matrix within it. | Slot width controls character capacity. Widening the slot cannot fix bone addressing. |
| [Bounds](../../crates/bevy_voxel_anim/src/bounds.rs), [snapshots](../../crates/bevy_voxel_anim/src/snapshot.rs) and [stick colours](../../src/plugins/photographrwr/sticks.rs) | Bounds, frozen poses and the diagnostic palette also depend on the current size. | Review CPU and capture paths alongside GPU decoding. |

## Keep the 8-byte point format

The [5.1 audit](archive/plan_00018_voxel_rendering.md#51--audit-voxel-data) found binding indices 0–16 across 826 model files. The five existing bone bits cover **0–31**, so the plugin can support 32 bones while preserving the full coordinate range of −256…255 and fractional point alpha.

| Word | Bits | Meaning |
| --- | --- | --- |
| 0 | 0–26 | Three biased 9-bit coordinates |
| 0 | 27–31 | Zero-based index within the character's pose |
| 1 | 0–31 | Linear RGBA8 |

Validate the bone index against the actual rig before packing. An 18-stick rig uses the larger table but accepts indices only through 17. Reject index 32 before a shift can discard its high bit.

## Pose table design

[Plan 27 Stage 3D](plan_00027_point_cloud_render_strategies.md#3d--supply-independent-poses) verified both strides with one 8-byte point decoder on Vulkan and DX12. The external arm fixture changed one row at a time (1,088 or 2,048 bytes) and preserved a frozen row across the 17-to-18 switch in a separate buffer test. Reuse those controls when extending playback. Loader compatibility, live ECS ownership and mixed-layout views remain open.

Each current skin matrix takes 64 bytes. The CPU also holds a second matrix array for bone transforms. The following figures cover only the GPU skin matrix payload, assuming 266 occupied contiguous slots and a full prefix update. They exclude spare capacity, CPU arrays, snapshots and any extra lookup tables.

| Fixed row | Bytes per pose | 266 poses | 65,536 poses |
| --- | ---: | ---: | ---: |
| 17 matrices | 1,088 | 282.625 KiB | 68 MiB |
| 32 matrices | 2,048 | 532 KiB | 128 MiB |

A single 32-matrix table would add 960 bytes per vanilla pose. Separate tables preserve the current vanilla upload size. Each table has its own high-water mark, free slots and device limit. Bound its capacity by the smaller of the buffer and storage binding limits divided by its row size, up to 65,536 slots. Skip uploads independently when a table is unchanged.

- **Allocation** — Choose the table from the retained stick count at spawn. Use 17-matrix rows for up to 17 sticks and 32-matrix rows for 18–32. Identify a pose by its table and local 16-bit slot. Both tables can have a live slot zero.
- **Rendering** — Keep the 64-byte character record and the existing pose-buffer binding. Group compatible draws by pose buffer and match the shader's matrix stride to that table. Binding a different buffer alone cannot change a fixed shader array stride.
- **Lifetime** — Return a slot to its owning table. On a reload that crosses the 17/18 boundary, acquire the new slot before switching the draw. Preserve the original table size and pose data for frozen snapshots.

## Stage 1 — Define compatibility and build fixtures

- [ ] Separate the RWR compatibility limit of 17 from the plugin capacity of 32. Preserve default prefix validation, first-binding semantics, catalogue diagnostics and model counts. Define an opt-in extended loader with strict validation.
- [ ] Specify errors for missing sticks, invalid direct construction and rigs above 32 sticks in extended mode. Document changes to public arrays and constructors.
- [ ] Build synthetic rigs with 17, 18, 31, 32 and 33 sticks. Give bones 0, 16, 17 and 31 distinct motions where present. Include shared particles, both coordinate extremes, fractional alpha and a missing-stick binding.

**Checkpoint A** — Review the loader API, migration path and boundary fixtures. Keep RWR compatibility claims limited to tested content.

## Stage 2 — Extend CPU playback and bounds

- [ ] Extend rest data, bone and skin matrices and animated bounds. Evaluate only the actual sticks. Measure CPU component sizes and avoid per-frame allocation.
- [ ] Check bind identity, independent last-bone motion, all rotation modes, cross-fades and skinning bypass. Compare transformed centres against a CPU reference.
- [ ] Prove byte-for-byte point compatibility for vanilla models. Round-trip bone IDs 17 and 31 with the existing packer and decoder. Reject invalid IDs and a 33-stick extended rig without truncation.

## Stage 3 — Implement separate pose tables

- [ ] Allocate, grow, upload and release each table independently. Verify a vanilla-only scene never allocates the extended table. Test device limits and slot reuse in each table.
- [ ] Pair the bound pose buffer with the correct shader stride. Test slots zero and one in both tables simultaneously to expose cross-table aliasing and stride errors. Preserve both billboard layers and one direct draw per character.
- [ ] Check that changing one table leaves the other untouched. Record allocated and uploaded bytes, paused updates, binding changes and draw groups in vanilla-only, extended-only and mixed scenes.
- [ ] If [7B](archive/plan_00018_voxel_rendering.md#stage-7b--compute-skinning) exists by then, verify identical pose addressing in direct and compute paths. Measure the table change independently of compute skinning.

**Checkpoint B** — Confirm independent slot ownership, correct addressing and unchanged vanilla point and pose payloads.

## Stage 4 — Verify mixed rigs and decide

- [ ] Render vanilla and extended characters together with independent clocks and shared models. Exercise reloads across size classes, despawn, slot reuse, multiple cameras and frozen F12 snapshots.
- [ ] Preserve colours for bones 0–16 and define deterministic diagnostic colours for higher IDs. Compare viewer, Photographrwr `--skeleton overlay`, `--skeleton only`, joint markers and normal renders.
- [ ] Compare vanilla catalogue output, representative captures and matched LAB BENCH timings against the 6C control. Include extended-only and mixed workloads. Run workspace checks, tests and strict Clippy.
- [ ] Record performance, compatibility, migration and maintenance costs before proposing adoption.

**Checkpoint C** — Review compatibility and performance before shipping the plugin change. Decide separately whether animatrwr should opt into extended loading.

## Future possibilities

If [GPU pose evaluation](plan_00043_voxel_renderer_follow_ups.md#stage-4--evaluate-poses-on-the-gpu) proceeds, check that its output targets the correct 17- or 32-matrix table and slot. Size particle work separately from the stick count. Test both strides with mixed rigs before comparing fused workgroup storage. Keep the CPU reference available for bounds and plugin callers.

Defer rigs above 32 bones. A 64-bone rig would require six bone bits, taking the full coordinate and RGBA8 payload to 65 bits. Revisit a separate high-bit array or wider records only if a concrete use case justifies changing point storage.
