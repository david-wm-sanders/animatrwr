# animatrwr — Vulkan subgroups and DX12 waves

**Status** — Checkpoint A approved · Stage 3 tile address measurements next · Independent of [Plan 25, Stage 7D](plan_00025_compute_rasterisation.md#7d--test-hierarchical-depth-rejection)

Can nearby shader invocations share enough work to make a previously expensive rendering strategy worthwhile? Start with the measured cost of projection. Revisit culling, atomic contention and tile construction only where the workload offers a reason to expect a gain.

A subgroup (Vulkan) or wave (DX12) lets active invocations within a workgroup exchange values, vote, count or reduce together. For example, lanes can count their surviving points and reserve one contiguous output range together. A workgroup may contain multiple waves. A 64-point cluster does not imply a 64-lane wave.

## Progress

| Stage | Question | Status |
| --- | --- | --- |
| 1 | [Which operations actually run?](#stage-1--qualify-the-shader-path) | [Verified · A approved](#qualification-results--01063a1-plus-stage-1) |
| 2 | [Can we keep projection contiguous?](#stage-2--revisit-projection-and-culling) | Deferred · B |
| 3 | [Can we combine competing writes?](#stage-3--reduce-atomic-contention) | Tile addresses next |
| 4 | [Where else would cooperation help?](#stage-4--revisit-tile-and-depth-work) | Conditional |
| 5 | [Should any variant ship?](#stage-5--review-cost-and-portability) | Pending · C |

## Stage 1 — Qualify the shader path

The [test shader](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/subgroups.wesl) uses uniform collectives for each predicate. The [CPU check](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/subgroups.rs) groups rows by the broadcast leader and sorts by the reported lane. It checks each output against the original local index. Sweep every live prefix from empty to full and a sparse predicate with gaps. Keep this independent of raster timing.

- [x] Recheck [Plan 25’s hardware observation](plan_00025_compute_rasterisation.md#later-experiment--vulkan-subgroups-and-dx12-waves). The RTX 5070 Ti reported 32 lanes on Vulkan at `452bb0a`. Record adapter, driver, backend, compiler, supported and enabled device features, reported limits and observed subgroup sizes on each run. Try another wave width when hardware permits.
- [x] Start in the [standalone WESL harness](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone.rs) with the locked versions of WESL, Naga and wgpu. Check [wgpu’s compute subgroup feature](https://docs.rs/wgpu/30.0.2/wgpu/struct.Features.html#associatedconstant.SUBGROUP) before requesting it. Probe barriers and 64-bit operations separately. Compile a portable variant on a device created without the optional features.
- [x] Run tiny known-answer tests for any/all votes, active lane counts, election, broadcast, shuffle, exclusive sums, integer maximum and bitwise OR. Record which operations compile, validate and execute through Vulkan and DX12 with static DXC. Probe partitioning by address and 64-bit maximum as optional extensions.
- [x] Test empty and partial groups, divergent predicates and several waves per workgroup. Keep collectives in uniform control flow with neutral values for invalid lanes. Validate local IDs independently of lane indices. Exercise sizes just below, at and above the observed lane count. Keep workgroup barriers where different waves exchange data.

Use the [Vulkan subgroup guide](https://docs.vulkan.org/guide/latest/subgroups.html), [Direct3D wave intrinsics](https://learn.microsoft.com/en-us/windows/win32/direct3dhlsl/hlsl-shader-model-6-0-features-for-direct3d-12) and [WGSL specification](https://www.w3.org/TR/WGSL/) to interpret probe results. Native support alone cannot establish what survives shader translation.

### Qualification results · `01063a1` plus Stage 1

**Both backends passed the common 32-bit operations.** The test used Bevy 0.20.1, WESL 0.6.0 and Naga/wgpu 30.0.2 on one RTX 5070 Ti. Vulkan used SPIR-V and NVIDIA 617.42. DX12 used static DXC and driver 32.0.16.1742. Both reported 32–32 lanes and executed 32-lane waves. This machine offered no second hardware width. Do not bake 32 into the shader.

| Backend and device | Compute subgroups | Subgroup barrier | Shader int64 | Workgroup storage | Reports checked | Peak growth |
| --- | --- | --- | --- | ---: | ---: | ---: |
| Vulkan native | Enabled | Enabled | Enabled | 48 KiB | 36,546 | 220 MiB |
| Vulkan portable | Disabled | Disabled | Disabled | 48 KiB | 16,640 | 227 MiB |
| DX12 native | Enabled | Unavailable | Enabled | 32 KiB | 36,546 | 182 MiB |
| DX12 portable | Disabled | Unavailable | Disabled | 32 KiB | 16,640 | 181 MiB |

Both devices reported up to 1,024 invocations per workgroup, dimensions 1,024 × 1,024 × 64 and 65,535 groups per dispatch dimension. Bevy selects from adapter-supported features. The portable run removes subgroup and 64-bit shader features before device creation and checks they stayed disabled. Its 128-thread reference uses ordinary workgroup operations. Its logical width is not a hardware wave observation.

| Probe | Vulkan | DX12 |
| --- | --- | --- |
| Any/all, executing count, live count, ballot, exclusive sum and first live lane by prefix | Passed | Passed |
| First-lane broadcast, shuffle from last executing lane, unsigned maximum and bitwise OR | Passed | Passed |
| Four destination keys, separate counts and ranks via uniform sums and exclusive prefixes | Passed | Passed |
| Two-word maximum with depth ties and rank restricted to the winning depth | Passed | Passed |
| Exchange within one wave using `subgroupBarrier` | Passed | Feature unavailable |
| Native `subgroupMax(u64)` | WESL and Naga validated only | Passed |
| Cross-wave total using `workgroupBarrier` and forced portable reference | Passed | Passed |

The four-key loop tests grouping semantics. It does not establish support for a native partition instruction or the cost of arbitrary addresses. Vulkan reports partitioned operations and `shaderSubgroupExtendedTypes = true` in `vulkaninfo`. The locked wgpu path does not confirm that [extended subgroup types](https://docs.vulkan.org/refpages/latest/refpages/source/VK_KHR_shader_subgroup_extended_types.html) are enabled on the logical device. Keep native 64-bit reduction out of the shared path. The existing packed atomic winner is a separate operation.

**Edges.** Workgroups of 31, 32, 33 and 128 produced 31, 32, 32 + 1 and four sets of 32 executing lanes respectively. Every live prefix and a scattered predicate passed, including empty waves and the one-lane tail. The shared 32-bit probe checked 19,906 rows per backend. Optional probes and portable runs brought the total to 106,372. These are correctness checks only.

**Reproduce.** Run `cargo fmt --all --check` and the following from the workspace root. Use the release test executable Cargo reports as `$exe`. Repeat with `$api` set to `vulkan` and `dx12` and `$kind` set to `portable` and `native`. Give each supervised run a fresh `$out` and check recovery before continuing.

```powershell
cargo clippy --release --locked -p bevy_voxel_anim --features visibility-probe,bevy/statically-linked-dxc --lib --tests
cargo test --release --locked -p bevy_voxel_anim --features visibility-probe,bevy/statically-linked-dxc --lib
python tools/gpu-benchmark/supervise.py --case "waves-$kind-$api" --backend $api `
    --peak-mib 1024 --resize-mib 0 --reserve-mib 2048 --deadline 180 --output $out `
    -- $exe --ignored --nocapture --test-threads=1 "qualify_${kind}_waves"
```

Formatting passed. Release tests passed 238 with 149 ignored. Clippy completed with the same 45 existing warnings. All four supervised runs recovered. Local logs and complete feature lists are under `target/subgroups/01063a1/<kind>-<api>-2383bdb6/`.

**Approved at A.** Carry the common 32-bit operations forward behind `SUBGROUP`. Keep the ordinary projector and direct atomics available without it. Use workgroup barriers across waves. Keep Vulkan barriers and DX12 native wide reduction as optional research. Prioritise [Stage 3 tile address agreement](#stage-3--reduce-atomic-contention) on [Plan 25’s gameplay batches](plan_00025_compute_rasterisation.md#mixed-size-projection-results) before revisiting Stage 2. Measure distinct addresses inside actual waves before changing atomics.

**Checkpoint A signed off** — Use the common 32-bit operations for experiments with the original fallback. Keep the experiments out of normal device requirements and graphics presets.

## Stage 2 — Revisit projection and culling

[7B](plan_00025_compute_rasterisation.md#7b-results) saved transforms but added a mask pass. [7C](plan_00025_compute_rasterisation.md#7c-results) increased partial-grid projection time by about 85 µs on Vulkan and 70 µs on DX12 for 64-point source-order compact lists, even with CPU preparation excluded. Removing empty groups alone cannot recover that cost.

- [ ] Repeat 7A posed character selection and the unculled correctness control on the same build. Freeze point order, cameras, pose sharing, 4× MSAA and Classic layers. Measure adjacent lanes’ agreement on bone, visibility and tile separately from timings.
- [ ] **A · Vote before extra work.** Keep contiguous source reads and original projection slots. Compare ordinary per-lane rejection with an all-rejected vote and a mixed-lane path. Keep the test predicate and its production cost identical. Check whether ordinary branching already handles coherent groups efficiently.
- [ ] **B · Compact within the dispatch.** Use an exclusive sum of live flags for local offsets. Reserve one range per nonempty wave and broadcast its base. Compare with per-point atomics and the portable workgroup scan. Charge list writes, downstream reads, clearing and any new dispatch. Keep original rank alongside compacted data. Allocation order across waves can vary.
- [ ] **C · Revisit 7B and 7C selectively.** Try sharing one mask lookup or transform when lanes agree on a bone. Separate sorting and remapping costs. Compare dense torsos, thin limbs, boots, the full and partial grids, disjoint views and a [7D opaque wall](plan_00025_compute_rasterisation.md#7d--test-hierarchical-depth-rejection) once available. Skin the union across views and project each view independently.
- [ ] Check zero survivors, all survivors, short tails, page boundaries, shared geometry with distinct poses, equal depths and overflow. Fall back to a complete result if a reservation fails. Only consider GPU-written dispatch counts if downstream work on empty groups is material.

**Checkpoint B** — Compare each step against 7A and its closest portable equivalent. Keep 7A unless the total improves beyond repeat noise. A failed culling trial can still leave a worthwhile contention experiment.

## Stage 3 — Reduce atomic contention

Use [Plan 25’s binning profile](plan_00025_compute_rasterisation.md#8d35--profile-binning-and-cpu-poses) to decide whether to prioritise tile reservations after capability checks. Distinguish global list construction from competition for per-sample winners inside a tile.

- [ ] **Tile reservations.** Measure distinct tile addresses among active lanes, including view, page and actor. In counting, add the number of matching lanes once. In scatter, reserve that many slots with one atomic, broadcast the base and add each matching lane’s exclusive prefix. Eight matching lanes could replace eight increments with one. Test mixed destinations, multi-tile footprints, partial waves and overflow. Compare lists by original identity.
- [ ] **Workgroup histograms.** Compare a portable shared-memory count per destination with direct global atomics. Include clearing, barriers, sparse-key lookup, local ranks and safe fallback for a full table. Test aggregation within waves before updating the shared histogram only if each technique paid for itself separately.

- [ ] Reuse [Plan 25’s packed winner and two-pass reference](plan_00025_compute_rasterisation.md#stage-3-results) and [Plan 34’s collision tests](plan_00034_voxel_visibility_optimisation.md#stage-6--reduce-competing-atomic-writes). Hold sample visits constant across sparse, dense and hotspot cases. Count distinct addresses per wave and actual global updates outside timed runs.
- [ ] Start with lanes targeting one identical destination. Reduce the packed key and let one active lane issue the atomic. Keep independent writes for mixed destinations. Try grouping equal addresses only if collisions justify the additional votes and shuffles.
- [ ] Match the complete address, including view, surface owner where applicable, pixel and MSAA sample. For a two-word reduction, select maximum reverse-depth bits first, then maximum original priority **only among lanes at that depth**. Preserve the global two-pass boundary if using separate depth and owner atomics.
- [ ] Separately combine mask bits by destination word with OR. Keep overlapping translucent characters’ surfaces independent. Verify one-sample gaps, outline ties, depth-zero hits and repeated frames.

## Stage 4 — Revisit tile and depth work

| Candidate | Wave experiment | Cost to include |
| --- | --- | --- |
| [Compact tile lists](plan_00025_compute_rasterisation.md#stage-4d--compact-tile-lists) | Count contributions to one tile, reserve a range together, scatter by prefix | Mixed tiles, list capacity, extra scans and downstream locality |
| [Hierarchical depth](plan_00025_compute_rasterisation.md#7d--test-hierarchical-depth-rejection) | Reduce conservative reverse-Z minima within waves, then across the workgroup | Uncovered samples, partial cells, shared memory and barriers |
| Point and draw compaction | Replace only the local scan in an existing portable implementation | Cross-wave offsets, stable order where required, indirect arguments and synchronisation |

- [ ] Compare wave prefix sums plus cross-wave offsets against the [portable scan alternatives](plan_00025_compute_rasterisation.md#binning-experiments). Include serial block totals, extra barriers and partial groups in the comparison.
- [ ] Pick one measured bottleneck at a time. Keep workgroup shape fixed first, then sweep it independently. Retire candidates with little lane agreement or negligible total cost.

## Stage 5 — Review cost and portability

- [ ] Use [supervised release runs](../skills/benchmark-lab-bench/SKILL.md) and [capture hashes](../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures). Require same-backend parity for coverage, IDs, layers, depth bits and final colour. Inspect intermediate lists by original identity when append order is irrelevant.
- [ ] Run A/A controls and both A/B orders per backend. Record median and p95 GPU and serial times, preparation, uploads, scratch memory, worst regression and hardware coverage. Include the one-character case and [million-point workloads](plan_00025_compute_rasterisation.md#stage-8--scale-to-millions-of-points) when available.
- [ ] Recommend adoption, a narrower experiment or retirement per operation. Link any proposed runtime specialisation to [Plan 27](plan_00027_point_cloud_render_strategies.md). Preserve the portable implementation and test forced fallback.

**Checkpoint C** — Review repeatability and hardware coverage before any production change. Record the revision, commands, adapter, evidence and decision below.

## Review log

| Review | Evidence | Decision |
| --- | --- | --- |
| A · Capabilities | `01063a1` plus [Stage 1](#qualification-results--01063a1-plus-stage-1) · 106,372 lane reports across four supervised runs | Approved the 32-bit set and unchanged fallback. Defer Stage 2. Measure tile agreement first in Stage 3. |
| B · Projection and culling | | |
| C · Adoption | | |
