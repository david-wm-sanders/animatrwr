# animatrwr — Support up to 64 bones in the voxel animation plugin

**Status** — Proposed research · No implementation started · Independent of [compute skinning](plan_00018_voxel_rendering.md#stage-7b--compute-skinning)

Can a standalone `bevy_voxel_anim` user animate a 64-stick character alongside a vanilla RWR character without making every vanilla pose or point more expensive? Keep the current RWR loading policy and the [6C direct renderer](plan_00018_voxel_rendering.md#6c4d--compare-and-decide) as controls. This proposal leaves the rendering roadmap unchanged.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Define compatibility and build fixtures](#stage-1--define-compatibility-and-build-fixtures) | Proposed · Checkpoint A |
| 2 | [Build a correctness reference](#stage-2--build-a-correctness-reference) | Pending |
| 3 | [Compare point and pose storage](#stage-3--compare-point-and-pose-storage) | Pending · Checkpoint B |
| 4 | [Verify mixed rigs and decide](#stage-4--verify-mixed-rigs-and-decide) | Pending · Checkpoint C |

## What limits us today?

The [vanilla shader investigation](archive/plan_00016_investigate_bone_rotational_anomalies.md) found a 17-matrix soldier rendering path. That evidence applies to that path. It does not establish a universal XML limit or imply that RWR can play an extended rig.

| Layer | Current contract | Implication |
| --- | --- | --- |
| [Source and validation](../../crates/rwr_data/src/model.rs) | Strict validation retains every valid stick. A caller can instead request prefix validation. | The existing source representation can describe 64 sticks. |
| [Bevy asset conversion](../../crates/bevy_rwr_assets/src/model.rs) | `MAX_BONES = 17` controls prefix validation, stick truncation, first-binding filtering and fixed rest arrays. | Raising it globally can turn a previously ignored missing stick into a load error or bring previously omitted voxels into view. |
| [Playback](../../crates/bevy_voxel_anim/src/animation.rs) and [components](../../crates/bevy_voxel_anim/src/components.rs) | Each stick connects two particles. Each voxel follows one stick. Bone and skin matrices are separate fixed arrays. | A rig with 64 sticks does not require 64 particles. Frame compatibility follows particle count and order. Weighted skinning and a new animation format are out of scope. |
| [Point packing](../../crates/bevy_voxel_anim/src/point_buffer.rs) and [shader](../../crates/bevy_voxel_anim/src/skinned_billboard.wesl) | The first word holds three biased 9-bit axes and a 5-bit bone. The second holds linear RGBA8. A compile-time check caps the layout at 32 bones. | IDs 0–31 fit. ID 32 needs a sixth bit. The CPU's `u32` field already has room. |
| [Pose table](../../crates/bevy_voxel_anim/src/poses.rs) and [draw preparation](../../crates/bevy_voxel_anim/src/render.rs) | A 16-bit slot selects a row of 17 matrices. The bone selects a matrix within it. | Slot width controls character capacity. Widening the slot cannot fix bone addressing. |
| [Bounds](../../crates/bevy_voxel_anim/src/bounds.rs), [snapshots](../../crates/bevy_voxel_anim/src/snapshot.rs) and [stick colours](../../src/plugins/photographrwr/sticks.rs) | Bounds, frozen poses and the diagnostic palette also depend on the current size. | Review CPU and capture paths alongside GPU decoding. |

The [5.1 audit](plan_00018_voxel_rendering.md#51--audit-voxel-data) found binding indices 0–16 across 826 model files. The only non-opaque point belonged to the excluded `soldier_invisible` placeholder. This makes opaque packing interesting for that sample. Standalone callers can still supply fractional point alpha.

## Point storage options

With the full coordinate range of −256…255, 64 bone IDs and RGBA8, a general independent record needs **27 + 6 + 32 = 65 bits**. An 8-byte solution must constrain a field, share information across points or keep extra data elsewhere.

| Option | Point storage | Benefit | Cost |
| --- | --- | --- | --- |
| Existing format through 32 bones | 8 bytes | No point decoding changes | Cannot address bone 63. Other fixed arrays and validation still need work beyond 17. |
| Three scalar `u32` words for extended models | 12 bytes | Straightforward lossless reference with a separate bone word | 50% more point storage for extended models. Verify CPU and shader stride. |
| Five low bone bits plus a separate high-bit array | 8 bytes + 1 bit per point | Full coordinates and RGBA8, original point order | One extra packed word per 32 points rounded up per allocation. Extra lookup, addressing and lifetime management. |
| RGB8 plus an 8-bit bone in the colour word | 8 bytes | Simple for explicitly opaque assets, room for 256 IDs | Requires a lossless fallback for fractional alpha. Keep outline RGBA and capture edge coverage independent. |
| Reduce point alpha to 7 bits | 8 bytes | Fits exactly and preserves the opaque endpoint | Loses alpha precision. Requires explicit approval and separate point and outline decoding. |
| Store one axis relative to a model origin in 8 bits | 8 bytes | Retains RGBA8 and exact positions when that axis spans at most 255 units | Needs origin metadata and a fallback for wider models. Never clamp valid positions. |

**Recommended first comparison** — Keep vanilla points unchanged. Use the 12-byte extended record as an oracle. Compare the extra bit array only if extended point storage matters. Keep each point page's format unambiguous for live draws, reloads, snapshots and any future compute decoder.

## Pose storage options

Each current skin matrix takes 64 bytes. The CPU also holds a second matrix array for bone transforms. The following figures cover only the GPU skin matrix payload, assuming 266 occupied contiguous slots and a full prefix update. They exclude spare capacity, CPU arrays, snapshots and any extra lookup tables.

| Fixed row | Bytes per pose | 266 poses | 65,536 poses |
| --- | ---: | ---: | ---: |
| 17 matrices | 1,088 | 282.625 KiB | 68 MiB |
| 32 matrices | 2,048 | 532 KiB | 128 MiB |
| 64 matrices | 4,096 | 1,064 KiB | 256 MiB |

The current upload skips an unchanged scene. A larger fixed row still increases the initialised prefix when poses change. Actual slot capacity is bounded by both the device buffer and storage binding limits, then capped at 65,536. A 128 MiB binding, for example, fits 32,768 rows of 64 matrices.

| Strategy | Advantage | Cost |
| --- | --- | --- |
| One fixed 64-matrix table | Simplest correctness prototype | Every vanilla row becomes 3.76× as large. |
| Separate 17- and 64-matrix tables | Keeps compact vanilla rows and stable slot lookup. The bound table determines the stride. | Requires compatible draw groups, separate allocation and correct table selection for snapshots. |
| Flat matrix pool with a base and count per pose | Pays for actual rig sizes | Needs range allocation, safe reuse, lookup metadata and more complex uploads. A 16-bit slot cannot simply become a general matrix offset. |

**Recommendation** — Start with separate size classes for mixed rigs if the simple prototype warrants further work. Reuse the existing pose-buffer binding to distinguish tables. Measure additional binding changes before considering a variable-length pool. Keep the read-only character record at 64 bytes where possible.

## Stage 1 — Define compatibility and build fixtures

- [ ] Separate the named RWR compatibility limit from the plugin's capacity. Preserve the default 17-stick loader, first-binding semantics, catalogue diagnostics and existing model counts. Define an explicit opt-in path for extended assets using strict validation.
- [ ] Specify errors for missing sticks, over-capacity rigs and invalid direct construction before indexing, allocating or packing. Document the public array and constructor changes and how downstream callers migrate.
- [ ] Create small synthetic fixtures for 17, 18, 32, 33, 64 and 65 sticks. Give bones 0, 16, 17, 31, 32 and 63 distinct motions where present. Include shared particles, negative coordinates, both grid extremes, non-opaque colours and a binding to a nonexistent stick.

**Checkpoint A** — Agree on the loader API, 64-stick ceiling and fidelity requirements. Keep RWR game compatibility claims limited to tested content.

## Stage 2 — Build a correctness reference

- [ ] Prototype fixed 64-matrix rows and three-word points in isolation. Validate the actual skeleton length before indexing. Check bind identity, independent last-bone motion, all rotation modes, cross-fades, skinning bypass and animated bounds.
- [ ] Compare transformed centres with a CPU reference. Check bone 32 cannot alias 0 and bone 63 cannot alias 31. Preserve point order, RGBA8, the two billboard layers and the shared index buffer.
- [ ] Verify shader and CPU layouts together. Confirm invalid rigs fail clearly without truncation in extended mode.

## Stage 3 — Compare point and pose storage

- [ ] Measure fixed versus separate pose tables with unchanged point decoding. Record CPU component sizes, matrix work, allocated and uploaded bytes, draw groups, paused updates, device limits and slot reuse.
- [ ] Hold pose storage fixed and compare extended point formats only where the cost justifies it. Verify page boundaries, partial final words, eviction, device recovery and concurrent models with different formats.
- [ ] If [7B](plan_00018_voxel_rendering.md#stage-7b--compute-skinning) exists by then, test the same decoding and pose addressing in the direct and compute paths. Do not combine the experiments in the first timing comparison.

**Checkpoint B** — Choose the simplest lossless design that meets measured needs, or retain the existing limit.

## Stage 4 — Verify mixed rigs and decide

- [ ] Render vanilla and extended characters together with independent clocks and shared models. Exercise reloads across size classes, despawn, slot reuse, multiple cameras and frozen F12 snapshots.
- [ ] Preserve colours for bones 0–16 and define deterministic diagnostic colours for higher IDs. Compare viewer, Photographrwr `--sticks`, `--sticks-only`, joint markers and normal renders.
- [ ] Compare vanilla catalogue output, representative captures and matched LAB BENCH timings against the 6C control. Include extended-only and mixed workloads. Run workspace checks, tests and strict Clippy.
- [ ] Record performance, compatibility, migration and maintenance costs before proposing adoption.

**Checkpoint C** — Decide whether extended rigs belong in the standalone plugin and whether animatrwr should ever opt in.
