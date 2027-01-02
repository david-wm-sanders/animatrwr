# animatrwr — Vulkan subgroups and DX12 waves

> **Historical commands.** Use revision `62f9a5c` for the three fusion profiles. See [Plan 42’s filter inventory](../ref/plan_00042_renderer_inventory.md#exceptions-to-the-family-defaults). Use `8a0f4b2` for the standalone wave, scale and outline comparisons. See the [4B inventory](../ref/plan_00042_renderer_inventory.md#stage-4b-retirements).

**Status** — Archived 26 December 2026 · Checkpoint E signed off at `866a508` · [Research handover](#research-handover) · Independent of [Plan 25, Stage 7D](plan_00025_compute_rasterisation.md#7d--test-hierarchical-depth-rejection)

Can nearby shader invocations share enough work to make a previously expensive rendering strategy worthwhile? Start with the measured cost of projection. Revisit culling, atomic contention and tile construction only where the workload offers a reason to expect a gain.

A subgroup (Vulkan) or wave (DX12) lets active invocations within a workgroup exchange values, vote, count or reduce together. For example, lanes can count their surviving points and reserve one contiguous output range together. A workgroup may contain multiple waves. A 64-point cluster does not imply a 64-lane wave.

## Progress

| Stage | Question | Status |
| --- | --- | --- |
| 1 | [Which operations actually run?](#stage-1--qualify-the-shader-path) | [Verified · A approved](#qualification-results--01063a1-plus-stage-1) |
| 2 | [Can we keep projection contiguous?](#stage-2--revisit-projection-and-culling) | Deferred · B |
| 3 | [Can we combine competing writes?](#stage-3--reduce-atomic-contention) | [3A measured](#3a-results--actual-wave-membership) · [3B.1 replay](#3b1-results--bounded-grouping-replay) · [3B.2 verified](#3b2-results--first-writer-counting) · [3B.3 verified](#3b3-results--bounded-counting) · [3B.4 measured](#3b4-results--count-timings) · [3B.5 approved](#3b5-results--two-round-scatter) |
| 3B.6 | [When should the renderer group writes?](#3b6--choose-direct-or-grouped-writes-automatically) | [3B.6a measured](#3b6a-results--visible-point-count) · [3B.6b verified](#3b6b--select-once-before-counting) · [3B.6c approved](#3b6c-results--combined-selector) · [3B.6d results](#3b6d--secondary-tile-density-check) |
| 4 | [Where else would cooperation help?](#stage-4--revisit-tile-and-depth-work) | [4A queue](#4a-results--outline-queue) and [4B scan](#4b-results--checked-prefix-scan) approved · [4C approved](#4c-results--range-fusion) · [Point-only selector approved](#automatic-selection-with-fusion) |
| 4D | [Should scatter follow the fused counter?](#4d--adaptive-grouped-scatter) | [Approved](#4d-results--fused-scatter) |
| 4E | [Can we remove the global offset dispatch?](#4e--investigate-the-global-offset-dispatch) | [A approved](#4e-results--block-relative-offsets) |
| 5 | [Should any variant ship?](#stage-5--review-cost-and-portability) | [Measured](#stage-5-results--complete-strategies) · C approved |
| 6 | [Can adjacent pixels share jump flood and blur reads?](#stage-6--share-jump-flood-and-blur-reads) | [6A verified](#6a-results--outline-controls) · [6B approved](#6b-results--horizontal-exchange) · [6C approved](#6c-results--independent-blur-axes) · [6D approved](#6d-results--cost-and-portability) · D signed off |
| 7 | [Where does Standard spend its contour time?](#stage-7--profile-and-optimise-standard-contours) | [7A complete](#7a--separate-contour-work-from-storage) · [7B complete](#7b--test-the-dominant-cost) · [7C complete](#7c--verify-the-whole-view) · [E signed off](#7c-whole-view-results) |

## Stage 1 — Qualify the shader path

The [test shader](../../../crates/bevy_voxel_anim/src/render/raster/tests/subgroups.wesl) uses uniform collectives for each predicate. The [CPU check](../../../crates/bevy_voxel_anim/src/render/raster/tests/subgroups.rs) groups rows by the broadcast leader and sorts by the reported lane. It checks each output against the original local index. Sweep every live prefix from empty to full and a sparse predicate with gaps. Keep this independent of raster timing.

- [x] Recheck [Plan 25’s hardware observation](plan_00025_compute_rasterisation.md#later-experiment--vulkan-subgroups-and-dx12-waves). The RTX 5070 Ti reported 32 lanes on Vulkan at `452bb0a`. Record adapter, driver, backend, compiler, supported and enabled device features, reported limits and observed subgroup sizes on each run. Try another wave width when hardware permits.
- [x] Start in the [standalone WESL harness](../../../crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone.rs) with the locked versions of WESL, Naga and wgpu. Check [wgpu’s compute subgroup feature](https://docs.rs/wgpu/30.0.2/wgpu/struct.Features.html#associatedconstant.SUBGROUP) before requesting it. Probe barriers and 64-bit operations separately. Compile a portable variant on a device created without the optional features.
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

- [x] **3A · Measure tile agreement.** Record wave membership inside the existing count and scatter kernels. Replay tile references independently per view, page and actor. Compare the same wave visiting the same destination at any time with lanes visiting that destination on the same loop iteration. Validate hashes and counts before drawing conclusions.
- [x] **3B · Tile reservations.** Compare [first-writer and bounded multi-round grouping](#3b--first-writer-and-bounded-multi-round-grouping) with direct writes. Review counting before extending the experiment to scatter.
- [x] **3B.6 · Automatic selection.** [Compare projected width with tile density](#3b6--choose-direct-or-grouped-writes-automatically) before choosing the automatic path.
- [ ] **Workgroup histograms.** Compare a portable shared-memory count per destination with direct global atomics. Include clearing, barriers, sparse-key lookup, local ranks and safe fallback for a full table. Test aggregation within waves before updating the shared histogram only if each technique paid for itself separately.

- [ ] Reuse [Plan 25’s packed winner and two-pass reference](plan_00025_compute_rasterisation.md#stage-3-results) and [Plan 34’s collision tests](../plan_00034_voxel_visibility_optimisation.md#stage-6--reduce-competing-atomic-writes). Hold sample visits constant across sparse, dense and hotspot cases. Count distinct addresses per wave and actual global updates outside timed runs.
- [ ] Start with lanes targeting one identical destination. Reduce the packed key and let one active lane issue the atomic. Keep independent writes for mixed destinations. Try grouping equal addresses only if collisions justify the additional votes and shuffles.
- [ ] Match the complete address, including view, surface owner where applicable, pixel and MSAA sample. For a two-word reduction, select maximum reverse-depth bits first, then maximum original priority **only among lanes at that depth**. Preserve the global two-pass boundary if using separate depth and owner atomics.
- [ ] Separately combine mask bits by destination word with OR. Keep overlapping translucent characters’ surfaces independent. Verify one-sample gaps, outline ties, depth-zero hits and repeated frames.

### 3A results · Actual wave membership

**Decision.** Pursue first-writer grouping and bounded multi-round grouping. The figures below estimate atomic savings. See the [measured GPU timings](#3b4-results--count-timings) for the cost of the elections.

Based on `a5d25d3` plus the pilot instrumentation. The [count and scatter entry points](../../../crates/bevy_animated_pointclouds/src/shaders/raster/atlas.wesl) record the leader, lane and width before rejecting tails. The [CPU replay](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/work/waves.rs) joins these tags to the submitted tile lists by candidate rank. It isolates each view, page, actor, workgroup and wave. A 3A round means one tile-loop iteration at the same row and column offsets from each candidate’s first tile. Stage 3B can group several destinations within that iteration. This models a cooperative rewrite in uniform control flow. It does not measure hardware stalls or assume a particular branch schedule.

| Scene | References per pass per frame | Repeat anywhere in wave | Unanimous | First writer | Best single address | All addresses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Full grid | 702,868 | 91.69% | 14.40% | 51.36% | 63.25% | 87.38% |
| Partial grid | 701,671 | 82.50% | 1.76% | 20.93% | 35.31% | 70.19% |
| Changing roster | 623,967 | 91.65% | 14.50% | 51.35% | 63.27% | 87.27% |
| Near cowboy | 15,990 | 69.92% | 0.02% | 2.05% | 5.80% | 24.53% |
| Far cowboy | 3,134 | 87.70% | 2.02% | 31.71% | 42.45% | 79.18% |
| 500 actors · 1 M points | 2,122,726 | 93.87% | 18.80% | 53.85% | 71.42% | 91.68% |

[Raw counts and weighted percentages](../ref/plan_00038_wave_tiles.csv) cover ten scenes, four phases and both APIs. Count and scatter agreed on every page. Percentages use total references across the four phases. Only the first percentage ignores round boundaries. The last four estimate increments avoided if each matching set uses one atomic per round.

- **Unanimous** groups only when all writing lanes target one address. **First writer** groups only the address selected by the lowest participating lane.
- **Best single address** assumes the largest matching set is known for free. **All addresses** assumes perfect partitioning by tile. Both are upper bounds. The gap between wave-wide reuse and the achievable savings in a round grows when close-up points span more tiles.
- A full grid and a partial grid issue nearly identical numbers of increments. The partial grid spreads them across more addresses per round. Measure both. High repetition alone cannot predict a faster frame.

**Verification.** On the Stage 1 adapter and drivers, all 80 images matched the existing [contour](../ref/plan_00025_contour_trials.csv) and [changing-roster](../ref/plan_00025_mixed_projection.csv) hashes. Across 112 page evaluations the posed centres, projected records, header hashes, tile totals, coverage and winner checks matched the uninstrumented replay. All 20 supervised runs recovered. Maximum observed growth was 491 MiB. Formatting passed, 239 release library tests passed with 149 ignored, and Clippy retained 45 existing warnings.

**Reproduction.** Use the [Plan 25 mixed projection inputs](plan_00025_compute_rasterisation.md#mixed-size-projection-results) with the approved gameplay defaults, `profile_tier`, `RWR_TIER_PILOT=1`, `RWR_SAMPLE_WORK=1` and `RWR_WAVE_AUDIT=1`. Run `RWR_TIER_ORDER=s` on the seven review scenes and `S` on the three scale controls, leaving `RWR_TIER_PROJECTION` unset. Use the Stage 1 supervisor command with 2,048 MiB peak and reserve, a 300 s deadline and a fresh directory per case. Logs are local under `target/subgroups/a5d25d3/`. The extra two words per candidate cost 7.63 MiB for a million main-layer points. Disable the trace for timings.

### 3B — First-writer and bounded multi-round grouping

For each tile-loop iteration, start with all lanes that have a valid write. In each **grouping round**, the lowest remaining lane picks a destination. All pending lanes targeting that address contribute to one atomic add and retire. A singleton still uses a round. After the cap, every remaining lane writes directly. Never combine addresses across iterations, waves, actors, pages, views or passes.

| Cap | Strategy | Atomic adds for `A A A B B A C C A B D A C A B A` |
| --- | --- | ---: |
| 0 | Direct writes, portable control | 16 |
| 1 | First writer groups A | 9 |
| 2 | Group A then B | 6 |
| 3 | Group A, B and C, leaving D direct | 4 |
| 4 | Group all four destinations | 4 |

Perfect grouping costs one atomic per distinct address. Use it as an upper bound on savings. In the example, a fourth round adds work without saving another atomic.

- [x] **3B.1 · Replay before implementing.** Extend the [3A replay](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/work/waves.rs) to order destinations by their lowest participating lane. Repeat the supervised pilot with the existing hash references. The aggregate CSV omits lane order. Report weighted savings and the extra savings per round for caps 1–4 in count and scatter separately. Cross-check cap 1 and the ideal bound against 3A. Include all-distinct, unanimous, sparse and empty inputs.
- [x] **3B.2 · First-writer counting.** Implement cap 1 in the standalone count shader. Elect the minimum pending lane, shuffle its address and count matches. Only the elected lane adds the count. Keep collectives uniform through multi-tile loops, including rejected and tail lanes. Use neutral values and a valid shuffle source when nobody writes. Preserve the direct kernel on devices without subgroup support.
- [x] **3B.3 · Bounded counting.** Test fixed caps 2, 3 and 4 in the same WESL path, re-electing among pending lanes each round. Check that each reference contributes exactly once, including the direct remainder. Compare tile counts, overflow handling, scan offsets, winners and image hashes with direct writes. Keep projection, point ranges and the scatter kernel fixed.
- [x] **3B.4 · Measure counting.** Follow the [timing protocol](#stage-5--review-cost-and-portability) with tracing disabled on Vulkan and DX12. Compare count, total binning and whole-frame times against direct writes and cap 1. Prioritise the changing roster, full and partial grids. Check close-up regressions and million-point controls.
- [x] **Review before scatter.** Approved two rounds for the scatter experiment. Keep direct writes as the portable default.
- [x] **3B.5 · Two-round scatter.** Reserve a contiguous range with one atomic per group. Shuffle the returned base from the elected lane and add each member’s exclusive rank. Check exact capacity, a five-rank tail, mixed destinations and rejected scans on Vulkan and DX12.
  - [x] Reconstruct every tile’s multiset of original candidate IDs from the projected boxes. Check capacities, gaps and duplicate slots before comparing final images.
  - [x] Compare with grouped counting alone using paired timings on both backends. Review the close-up and gameplay results separately from the scale controls.

### 3B.1 results · Bounded grouping replay

**Two rounds are the strongest candidate to test after first-writer counting.** On the changing roster the second round adds 23.60 percentage points of potential savings, the third adds 9.13 and the fourth adds 2.67. The partial grid still gains 8.20 points in round four. Keep all four caps in the comparison. For the near cowboy four rounds still require over 92% of the original atomic adds. Check this scene for regressions.

The table shows **cumulative atomic increments avoided** relative to one per reference. The ideal column groups every distinct destination once per wave and tile-loop iteration. These are replay estimates. The GPU still issued direct atomics throughout.

| Scene | First writer | Cap 2 | Cap 3 | Cap 4 | Ideal |
| --- | ---: | ---: | ---: | ---: | ---: |
| Changing roster | 51.35% | 74.96% | 84.09% | 86.76% | 87.27% |
| Full grid | 51.36% | 75.22% | 84.36% | 86.86% | 87.38% |
| Partial grid | 20.93% | 36.74% | 48.38% | 56.58% | 70.19% |
| Near cowboy | 2.05% | 3.69% | 5.48% | 7.44% | 24.53% |
| Far cowboy | 31.71% | 55.03% | 68.65% | 74.55% | 79.18% |
| Crossing pair | 3.06% | 5.53% | 8.18% | 10.89% | 30.72% |
| Five characters | 5.75% | 11.58% | 17.65% | 23.28% | 54.90% |
| 1 M · Many | 53.85% | 87.59% | 91.29% | 91.63% | 91.68% |
| 1 M · Dense | 51.96% | 87.73% | 91.26% | 91.74% | 91.80% |
| 5 M · Overlap | 66.21% | 91.82% | 92.96% | 93.21% | 93.22% |

[Counts and marginal gains](../ref/plan_00038_wave_groups.csv) separate count and scatter on each backend. All four sets agreed for every scene on this 32-lane adapter. Each pass on each API covered 55,894,799 references across the ten scenes. For each tile-loop iteration, sort the matching sets by their lowest lane. Set `i` saves its size minus one in grouping round `i`. Sum these savings over the four phases and all pages before dividing by total references. A singleton uses its turn even when a later set is larger.

**Verification · `2de60ad` plus the CPU replay.** Repeated the [3A pilot](#3a-results--actual-wave-membership) on the same RTX 5070 Ti with driver 617.42. Used the Stage 1 release commands with [ATL on the process library path](plan_00025_compute_rasterisation.md#35a-results) and `RWR_CROSS_PAGE=1` for the five-page overlap. The replay emits `wave_groups,pass,round1,round2,round3,round4` with marginal savings for each page. All 20 supervised processes recovered, with peak growth of 515 MiB. Logs are under `target/subgroups/2de60ad/`.

All 80 image hashes matched the approved Plan 25 references. The original wave statistics, including first-writer and ideal totals, matched 3A across 112 page evaluations in both passes. Posed centres, projections, headers, tile totals, coverage and winner checks also matched. Formatting passed. The release suite passed 240 tests with 149 ignored. The active cases covered sparse and empty input, unanimous and distinct destinations, and a large fifth group beyond the cap. Clippy retained 45 existing warnings.

### 3B.2 results · First-writer counting

The [standalone count shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/atlas.wesl) groups one destination per wave at each tile offset. The lowest writing lane adds its group's size. Other destinations still receive individual increments. Lanes with empty spans take part in the collectives. An offset with no writers shuffles from an executing lane and issues no atomic. Scan, scatter and production rendering are unchanged.

**Reproduce.** Use the [3B.1 release build and pilot inputs](#3b1-results--bounded-grouping-replay) with `RWR_WAVE_AUDIT` unset. Under the Stage 1 supervisor, run `verify_actor_tiles` with `RWR_WAVE_COUNT=direct` and `first` separately on each backend. Then run the ten `profile_tier` pilots per backend with `first`. Check for `wave_count,first` in stderr. The [harness](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas.rs) defaults to direct counting and falls back to it without device `SUBGROUP` support. Trials require split projection and counting.

**Verification · `2de60ad` plus 3B.1 and 3B.2.** The [sparse fixture](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/tests.rs) returned pre-scan counts `[4, 2, 1, 3]` for both paths on Vulkan and DX12. It exercises mixed addresses, an empty offset and a five-rank tail. Classic and main-only checks covered depth ties, insufficient list capacity, edge clipping and rejected pages with subsequent reuse.

All 80 image hashes matched the approved references. All 112 page evaluations matched the 3B.1 direct control for projected records and header hashes (tile counts and scan offsets). Coverage, winner checks and posed centres also agreed. All 24 final supervised runs recovered with peak growth of 478 MiB. Logs are under `target/subgroups/2de60ad-first/` with executable hash prefix `47a8f20a`. Formatting passed, 241 release tests passed with 149 ignored, and Clippy retained 45 existing warnings.

Only the RTX 5070 Ti’s 32-lane waves were available. Fallback selection was unit tested. These checks establish correctness on the tested hardware. Compare GPU costs in 3B.4 after implementing the bounded variants.

### 3B.3 results · Bounded counting

The [standalone WESL shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/atlas.wesl) now compiles the same election loop for one through four rounds. Each election retires every writer for the chosen destination. Each leader retains its count until the loop ends. Every remaining writer then contributes one. No lane can issue more than one atomic per tile offset. Projection, point ranges, scan and scatter are unchanged.

**Verification · `c815724` plus 3B.3.** All four variants matched the 3B.1 direct controls on Vulkan and DX12. Each row covers ten scenes per backend, including the changing roster, close-up and five-million-point overlap. The existing CPU replay checked every sample winner against the submitted lists and the scatter cursors independently confirmed every tile count.

| `RWR_WAVE_COUNT` | Images matching Plan 25 | Pages matching direct counts and offsets |
| --- | ---: | ---: |
| `first` | 80/80 | 112/112 |
| `2` | 80/80 | 112/112 |
| `3` | 80/80 | 112/112 |
| `4` | 80/80 | 112/112 |

The [GPU fixture](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/tests.rs) checked each lane's contribution across five repeating destinations with the first lane inactive. This exposed the direct remainder even at cap four. All modes, including `direct`, produced the same sparse counters and rejected undersized lists and out-of-region footprints. Injecting `u32::MAX` into one counter before the scan raised the overflow status and left the ID buffer untouched.

**Reproduce.** Follow [3B.2](#3b2-results--first-writer-counting) for each mode above. Run `verify_actor_tiles` with `direct` too. Confirm the requested mode in `wave_count` and leave tracing off. Local evidence is under `target/subgroups/c815724/`. The 80 scene pilots used build `54a7b2dc`. The ten final fixture runs used `82161e88` after adding the scan overflow assertion. All recovered, with peak growth of 479 MiB. Formatting passed, 242 release tests passed with 149 ignored, and Clippy retained the 45 existing warnings.

### 3B.4 results · Count timings

**Approved.** Try cap 2 in a standalone scatter experiment against cap 2 counting with direct scatter. Keep direct writes as the portable default and the close-up control. Cap 2 gave the fastest count in both runs on both APIs for the changing roster, full grid and all three scale controls. Caps 3 and 4 sometimes edged ahead on the partial grid, with no consistent frame benefit.

Each cell shows **first run / repeat** in µs. Negative values are faster. All deltas compare cap 2 with direct counting except the column comparing it with first-writer grouping. GPU wins count paired blocks out of eight. Serial time includes CPU preparation, submission and waiting for GPU completion.

| Scene | API | Count | Count vs cap 1 | Binning | Whole GPU | GPU wins | Serial |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Changing roster | Vulkan | -9.5 / -10.1 | -2.1 / -2.0 | -9.1 / -9.7 | -10.2 / -8.8 | 8 | -17.2 / -1.9 |
| Changing roster | DX12 | -11.4 / -11.4 | -3.7 / -3.8 | -11.1 / -11.8 | -10.5 / -9.8 | 8 | -22.2 / -22.1 |
| Full grid | Vulkan | -10.3 / -10.6 | -2.1 / -2.1 | -11.2 / -11.2 | -11.4 / -11.4 | 8 | -19.3 / -0.8 |
| Full grid | DX12 | -12.9 / -12.9 | -4.1 / -4.2 | -12.5 / -11.3 | -12.3 / -13.4 | 8 | -16.6 / -25.7 |
| Partial grid | Vulkan | -4.1 / -4.0 | -0.1 / 0.0 | -4.1 / -4.4 | +4.8 / +4.9 | 4 | +55.6 / +29.0 |
| Partial grid | DX12 | -4.1 / -4.2 | -1.5 / -1.5 | -4.4 / -3.5 | -4.5 / -2.0 | 7 | +3.9 / +5.8 |
| Near cowboy | Vulkan | +4.3 / +4.3 | +2.3 / +2.3 | +3.3 / +3.4 | -1.5 / -2.1 | 4 | -5.5 / -8.7 |
| Near cowboy | DX12 | +2.3 / +2.3 | +1.4 / +1.4 | +4.0 / +4.0 | +1.7 / +2.4 | 0 | +8.1 / +6.7 |
| 1 M · Many | Vulkan | -28.6 / -28.5 | -12.3 / -12.2 | -28.0 / -27.6 | -25.1 / -25.2 | 6 | -2.4 / -23.7 |
| 1 M · Many | DX12 | -30.9 / -31.0 | -15.4 / -15.4 | -28.5 / -29.5 | -30.8 / -30.3 | 8 | -24.6 / -49.8 |
| 1 M · Dense | Vulkan | -47.2 / -47.2 | -25.0 / -25.9 | -46.5 / -46.2 | -5.4 / -3.6 | 4 | +39.9 / +32.7 |
| 1 M · Dense | DX12 | -49.9 / -49.9 | -27.5 / -27.4 | -48.1 / -48.9 | -50.4 / -49.2 | 8 | -60.0 / -62.1 |
| 5 M · Dense | Vulkan | -282.7 / -280.4 | -159.9 / -158.9 | -310.9 / -278.6 | -340.1 / -284.6 | 8 | -450.0 / -292.0 |
| 5 M · Dense | DX12 | -302.3 / -301.8 | -170.6 / -170.2 | -304.0 / -302.8 | -300.1 / -297.2 | 8 | -333.1 / -292.3 |

- **Gameplay.** The changing roster and full grid won every paired GPU comparison, but direct repeats sometimes varied by more than the saving. Serial gains varied and the changing roster’s GPU p95 moved in both directions. The evidence supports another experiment. It does not establish a viewer frame-rate improvement.
- **Limits.** The partial grid on Vulkan had the largest cap 2 median regressions, up to 4.9 µs GPU and 55.6 µs serial, both within the observed direct variation. Near the cowboy, cap 2 lost all eight count comparisons on both APIs. Grouping avoids only 3.69% of increments there. The worst count penalty across all caps was 6.4 µs for cap 3 near the cowboy on Vulkan.
- **Scale.** With five million overlapping points the GPU saved 0.28–0.34 ms and serial time fell by 0.29–0.45 ms. GPU p95 improved on both runs and APIs. At one million dense points, Vulkan’s faster count translated into little whole-GPU benefit and serial medians rose in both runs. Keep these controls separate from gameplay.

**Method · `83b2f67` plus the [timing harness](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier.rs).** One RTX 5070 Ti, driver 617.42, 32-lane waves, 1080p Standard, 4× MSAA. Prebuild all five pipelines on the same buffers. Hold projection, scan, scatter and playback fixed. Each process begins with four direct A/A pairs. Then run caps in blocks `0011234`, `4321100`, `0011423`, `3241100`. Each digit represents 12 warm-up frames, 36 endpoint samples and a separate 36-frame replay for phase timings. Only warm-up checks read the images.

The [timing CSV](../ref/plan_00038_wave_timings.csv) gives pooled medians and nearest-rank p95 after the A/A pairs, including CPU preparation through encoding, upload preparation and scratch sizes. For each block average the two direct trial medians and the two first-writer trial medians separately. Compare each cap with each control and report the median of four paired differences. Noise is the largest absolute gap between same-control medians, including A/A for direct. Use this as a guide to repeat variation.

**Reproduce.** Follow the [Stage 1 build and supervisor instructions](#qualification-results--01063a1-plus-stage-1) with `profile_wave_counts` on the performance cores, 2,048 MiB peak and reserve, no resize and a 300 s deadline. Use the [3A inputs](#3a-results--actual-wave-membership), `RWR_BIN_DETAIL=1` and split counting. Leave `RWR_WAVE_COUNT`, `RWR_WAVE_AUDIT`, `RWR_TIER_PILOT`, `RWR_SAMPLE_WORK` and `RWR_TIER_PROJECTION` unset.

- Use `RWR_TIER_ORDER=s` with `RWR_CONTOUR_SCENE` set to `mixed-motion`, `full-main`, `partial-main` or `near`. Use point ranges for the changing roster and grids.
- Use `RWR_TIER_ORDER=S` without a contour scene for one page of `Many` or `Dense` and five pages of `Dense`. Set `RWR_SCALE` and `RWR_PAGES` accordingly and enable `RWR_CROSS_PAGE=1` only for the five-page overlap. Repeat all seven cases on both backends.

**Verification.** All 28 supervised processes recovered. Peak growth was 482 MiB. All 4,032 warm-up image checks matched the [contour](../ref/plan_00025_contour_trials.csv) and [changing-roster](../ref/plan_00025_mixed_projection.csv) references. The same four phases recur across trials. [3B.3](#3b3-results--bounded-counting) covers intermediate correctness. Local logs are under `target/subgroups/83b2f67/` with executable hash prefix `782fc11c`. Formatting passed, 242 release tests passed with 150 ignored and Clippy retained the 45 existing warnings.

### 3B.5 results · Two-round scatter

**Correctness · `0fb96f2` plus 3B.5.** The [grouped shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/atlas.wesl) reserves one contiguous slice per elected tile. Its leader shuffles the returned base to the wave. An exclusive sum of membership bits gives each member a unique position within the slice. After two elections, remaining writers still reserve one slot each. The scan, storage format and original rank tie-break stay unchanged.

The [CPU replay](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/work.rs) rebuilt each tile’s expected IDs from projected half-open boxes. It checked offsets, lengths and sorted ID copies before replaying winners in the actual scatter order. Across 40 scene pilots the check covered 223,579,196 references on 224 pages, counting both variants and both APIs. Every projected-record and header hash matched the 3B.3 control. All 160 image checks matched the approved references. Four extra fixture runs checked exact capacity with unwritten slots marked, insufficient capacity, overflow and a partial workgroup.

**Reproduce.** Follow [3B.2](#3b2-results--first-writer-counting) with `RWR_WAVE_COUNT=2` for direct scatter and `2+scatter` for grouped scatter. Run both `verify_actor_tiles` and the ten scene pilots under supervision on both APIs. Check `wave_count` for the selected mode and `scatter_verified` for each pilot page.

**Timing.** Follow the [3B.4 settings](#3b4-results--count-timings) with `RWR_WAVE_COUNT=2` and `profile_wave_scatter`. Keep two-round counting on both sides. The [paired harness](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier.rs) prebuilds both pipelines and binding groups on the same buffers. It runs four direct-scatter A/A pairs, then eight direct/grouped pairs alternating order. Each trial uses the same 12 warm-up frames, 36 endpoint frames and separate 36-frame replay. Verification stays outside the measured frames.

The table gives median paired changes in µs, grouped scatter minus direct scatter. Negative is faster. Wins and the largest absolute A/A gap refer to whole-GPU time. [Detailed results](../ref/plan_00038_scatter_timings.csv) include both orders, percentages, pooled medians and p95 over 288 samples per variant, CPU preparation, uploads and scratch. Phase medians come from a separate replay and need not sum to the endpoint.

| Scene | API | Scatter | Binning | Shading | Whole GPU | GPU wins | A/A gap | Serial |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Changing roster | Vulkan | -7.14 | -6.21 | -0.52 | -8.51 | 8/8 | 2.72 | -8.18 |
| Changing roster | DX12 | -5.74 | -6.16 | -4.92 | -8.52 | 8/8 | 3.39 | -22.40 |
| Full grid | Vulkan | -8.78 | -8.52 | -2.06 | -10.62 | 8/8 | 0.98 | -11.45 |
| Full grid | DX12 | -6.91 | -6.86 | -5.25 | -12.25 | 8/8 | 1.89 | -16.55 |
| Partial grid | Vulkan | +1.85 | +1.06 | -2.54 | -2.95 | 6/8 | 1.89 | +18.55 |
| Partial grid | DX12 | +0.36 | 0.00 | -5.10 | -3.11 | 7/8 | 0.98 | -7.62 |
| Near cowboy | Vulkan | +10.84 | +11.22 | +6.47 | +15.63 | 0/8 | 1.38 | +17.82 |
| Near cowboy | DX12 | +10.78 | +10.27 | -0.25 | +9.67 | 0/8 | 2.03 | +7.67 |
| 1 M · Many | Vulkan | -20.24 | -20.27 | -17.61 | -40.52 | 8/8 | 3.25 | -34.90 |
| 1 M · Many | DX12 | -16.24 | -16.26 | -13.10 | -26.79 | 8/8 | 2.00 | -26.93 |
| 1 M · Dense | Vulkan | -44.82 | -44.65 | -10.42 | -53.94 | 7/8 | 3.41 | -46.12 |
| 1 M · Dense | DX12 | -39.85 | -40.37 | -6.72 | -45.24 | 8/8 | 4.11 | -39.33 |
| 5 M · Dense | Vulkan | -292.76 | -291.70 | -29.65 | -321.87 | 8/8 | 6.30 | -375.70 |
| 5 M · Dense | DX12 | -285.54 | -285.76 | -26.70 | -310.25 | 8/8 | 11.82 | -312.70 |

- **Changing roster and full grid.** Scatter cost fell by 12–17%. Whole GPU time improved by 1.1–1.8% with eight wins in each comparison. Serial gains were generally within repeat variation. These are supervised offscreen measurements on one card.
- **Partial grid.** Scatter alone lost every pair. Shading was 2.5 µs faster on Vulkan and 5.1 µs faster on DX12. The GPU endpoint improved by about 3 µs on both. Grouping can change the order of IDs within a tile. Better read locality is one possible explanation for the shading change. We did not measure cache behaviour.
- **Near cowboy.** Scatter cost more than doubled on both APIs. Whole GPU time rose by 6.8% on Vulkan and 3.6% on DX12. All 16 GPU pairs regressed. The [replay](#3b1-results--bounded-grouping-replay) predicted only 3.69% fewer atomics, leaving little opportunity to recover the cost of elections, shuffles and prefix sums.
- **Scale.** On five million overlapping points the GPU saved 0.322 ms on Vulkan (11.9%) and 0.310 ms on DX12 (10.1%). Both won every GPU and serial pair. At one million points the GPU saved 27–54 µs across both distributions and APIs.

**Approved.** Carry two-round counting and scatter together for mixed rosters and dense workloads. Keep direct writes for close-ups and devices without subgroups. [Investigate automatic selection next](#3b6--choose-direct-or-grouped-writes-automatically). Actor count alone cannot distinguish the full grid from the partial grid.

**Checks.** All 58 supervised processes recovered on the Stage 1 RTX 5070 Ti. The largest observed board growth was 604 MiB against a 2,048 MiB budget. The 14 timing runs matched all 1,344 warm-up image hashes. Local evidence is under `target/subgroups/0fb96f2/`, build `e95ac278`. Formatting passed, 243 release tests passed with 151 ignored, and release Clippy retained 45 existing warnings.

### 3B.6 — Choose direct or grouped writes automatically

**Question.** Can one cheap decision per view and actor page keep the grid savings and avoid the close-up penalty? The [count](#3b4-results--count-timings) and [scatter](#3b5-results--two-round-scatter) trials support two rounds for changing rosters and dense workloads. In the close-up, grouping scatter alone cost about 11 µs on each API. That is a small budget for making the decision. The partial grid is the important middle case.

| Path | Count | Scatter | Purpose |
| --- | --- | --- | --- |
| Direct | Direct | Direct | Portable fallback and close-up baseline |
| Grouped | Cap 2 | Cap 2 | Candidate for small projected voxels and dense pages |
| Count only | Cap 2 | Direct | Diagnostic control if the partial grid favours different choices |

Start with the first two choices. Use the third to explain a result before adding another threshold. Keep selection in the standalone split-projection harness. Leave viewer and plugin defaults unchanged.

#### 3B.6a — Find a useful signal

- [x] In an untimed replay of the [page planning loop](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier.rs), collect estimates for visible actors only. Keep the page layout, point ranges, padding and capacity rules unchanged.
- [x] **A · Projected width first.** Estimate each main billboard’s width in physical pixels at the posed bounds centre using the actual projection, view depth and packed width. Check scale and units against projected boxes. Try the point-weighted share of the page above a candidate width. Compare squared quantities or precompute a depth threshold if this avoids per-actor division. A single nearby actor should not automatically classify a crowd.
- [x] **B · Tile density.** Compare visible source points divided by the sum of their allocated actor tiles. Reuse [existing rectangles](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/paged.rs) and account for padding and conservative full-view bounds. These tiles can be empty. Use actual references per occupied tile and wave agreement only as offline checks, since they arrive after counting.
- [x] Run the three forced paths on the same build. Sweep the cowboy from far to near and the grid from full to partial. Include a nearby actor among distant actors, clipped bounds, empty pages and mixed page sizes. Record width, density, reference counts, whole-GPU and serial costs. Find where the faster path changes. Start with low, high and middle thresholds and narrow only where results separate from A/A noise.
- [x] Choose the simplest promising rule. Reserve separate tuning by backend, combinations of A and B and per-actor dispatch splitting for measured failures. Hold back camera positions and the changing roster for validation.

#### 3B.6a results · Visible point count

**Calibration decision.** Test one integer comparison in 3B.6b. On a subgroup-capable device use cap 2 for both passes at **32,768 or more visible source points per view and page**. Otherwise use direct writes. Sum the point counts of draws surviving posed culling while already visiting them. Exclude hidden actors and count repeated visible instances separately. Reuse the result for scatter. This was an offline prediction from forced paths. The comparison below tests it live in the standalone harness.

**Why start with point count?** It requires neither a depth estimate nor a tile-area calculation. It picked the lower paired binning time in 39 of 40 scene/backend comparisons, with one tie at recorded precision. It picked the lower whole-GPU median in 38. The two GPU misses were the four-actor page, by 0.55 µs on Vulkan and 0.79 µs on DX12. Neither API showed a clear binning benefit there. The count-only control never beat both alternatives by more than the direct A/A GPU gap in the same comparison.

- **A · Projected width.** Use the packed main width times 0.1 and vertical focal length in pixels, divided by forward depth at the world-space posed bounds centre. The point-weighted relative error against each actor’s mean unclipped horizontal box width was at most 2.35% per scene. The estimate was accurate but width alone misclassified the 2.29 px distant cowboy or the 3.75 px million-point controls. With a foreground actor the largest width reached 12.74 px while the point-weighted median stayed 0.83 px. Grouping still won binning by 18–20 µs.
- **B · Tile density.** Divide visible source points by the sum of the visible actors’ padded, clipped tile areas. The held-back distant cowboy had 54.9 points per allocated tile, similar to the full grid’s 51.1. Direct won for the cowboy and grouped won for the grid. Compare the [wave replay](#3b1-results--bounded-grouping-replay) for context. Even 55.03% potential atomic savings on the far cowboy did not cover grouping overhead. Actual references per occupied tile are diagnostic only.
- **Page size.** At the same camera, a four-actor page had 10,017 points. With 32 actors and 68,245 points, grouping saved about 6.4 µs GPU on each API. DX12 serial time nevertheless rose by 15.6 µs against a 7.9 µs A/A gap. Recheck this case in 3B.6c. Thresholds of 16,384, 65,536 and 32,768 made identical training decisions. Freeze the middle value for validation. The exact break-even point remains unknown.

| Offline rule for grouping | Thresholds in test order | Lower whole-GPU median selected out of 30 training cases |
| --- | --- | --- |
| At least half the points at or below this width | 1, 4, 2, 3 px | 20, 28, 24, 24 |
| At least this many points per allocated tile | 4, 32, 16, 8 | 26, 26, 26, 28 |
| At least this many visible points per page | 16,384, 65,536, 32,768 | 28, 28, 28 |

**Held-back checks.** Each cell gives grouped minus direct median whole-GPU time in µs and the largest absolute direct A/A gap. Each prediction won all six paired GPU comparisons on each backend. Six of the ten median changes exceeded the gap. Nine serial medians favoured the prediction, all within serial variation. These are held-back camera and roster cases on the same adapter. They do not establish an FPS improvement.

| Held-back scene | Predicted | Vulkan Δ / gap | DX12 Δ / gap |
| --- | --- | ---: | ---: |
| Cowboy at 1,700 | Direct | +2.12 / 0.35 | +1.82 / 0.67 |
| Five cowboys | Direct | +6.26 / 1.87 | +6.53 / 1.31 |
| Partial roster at scale 0.42 | Grouped | −10.02 / 65.09 | −12.57 / 118.35 |
| 16 actors · 36,184 points | Grouped | −5.68 / 0.40 | −2.44 / 1.46 |
| Changing roster | Grouped | −21.01 / 69.49 | −19.30 / 55.02 |

**Limits.** A page with many large nearby characters may behave differently. Try one before adopting the rule. Retain width and density as possible secondary checks only if the simple rule misses a repeatable regression. No per-backend threshold, third path or hysteresis is justified yet.

**Reproduce · `8c78216` plus [3B.6a](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/signals.rs).** Use the [3B.4 build and supervisor settings](#3b4-results--count-timings) with `profile_wave_signals`, `RWR_BIN_DETAIL=1`, `RWR_SAMPLE_WORK=1` and no forced wave mode. Set `RWR_WAVE_SIGNALS=reference` unless the [signal and timing CSV](../ref/plan_00038_selector_signals.csv) gives a value after `@`. Use that value for the cowboy distance or grid camera scale. Use the scene name before `@` for `RWR_CONTOUR_SCENE`. For scale controls use the original 3B.4 page and shape settings instead.

- Initial build `a9d55a93` covered ten scenes. Build `6c0f2789` added fixed-camera roster subsets sampled across the original draw order. It covered five more calibration scenes and five held-back cases. Each three-way comparison used one binary, one process and the same buffers. The 211-actor camera sweep held the roster fixed at scales 1, 0.60, 0.42 and 0.30. The last included 32 padded rectangles touching a screen edge per phase. The 274-actor full grid was a separate reference.
- Per process, verify all three paths over four phases, run four direct A/A pairs, then run all six permutations of direct, count only and both. Each timed trial has 12 warm-ups, 36 endpoint and 36 separately instrumented frames. CSV timings are µs. Deltas are medians of paired differences. `delta` compares both with direct, `count_delta` compares count only with direct and `scatter_delta` compares both with count only. Width and density use page-phase medians. `refs` sums four phases across all pages on one path. `points` averages visible source points per page.
- All 40 comparisons and six empty-page fixtures recovered under supervision on the Stage 1 adapter. Peak growth was 541 MiB. The 576 pilot pages checked 410,372,472 references across paths. All 4,640 pilot and warm-up image hashes agreed per scene, backend and phase. Existing scenes also matched the approved manifests. New views used their direct control. The external checker initially compared the four-actor subset against the full roster. Correcting that lookup verified the same logs. For empty pages run `verify_actor_tiles` with `RWR_WAVE_COUNT` set to `direct`, `2` and `2+scatter`. These check clearing a reused page after rejection, outside timing.
- Logs are local under `target/subgroups/8c78216/`. Formatting passed, 244 release tests passed with 152 ignored and Clippy retained 45 existing warnings.

#### 3B.6b — Select once before counting

- [x] Prebuild only supported pipeline and binding pairs. Pick one pair per view and page before encoding count, and use it through scatter. Reuse the existing scan, buffers and dispatches. Require no additional point traversal, GPU readback, synchronisation or allocation per frame.
- [x] Keep forced controls. Use direct writes without subgroup support or usable estimates. Test threshold equality, the near plane, resolution and FOV changes, page reuse, independent views and transitions in both directions. Start stateless. Consider hysteresis only if repeated switching has a measured cost.
- [x] Log choices and reasons outside timings. Repeat the 3B.5 ID, capacity, winner and image checks for both forced paths and automatic selection, including frames where adjacent pages choose differently.

The [selector](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/selector.rs) counts visible instances while preparing requests and stores the sum on that view’s page. [Pipeline selection](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/waves.rs) swaps existing pipeline and binding handles only when a decision changes. The portable local prefix stays fixed. Supported devices use wave totals even on direct pages. Missing estimates use direct writes. Without subgroup support the standalone harness retains direct writes and serial totals.

**3B.6b verification · `4562cb7` plus selector.** The CPU tests cover 32,767 / 32,768, empty and missing estimates, the unsupported branch and two copies of the same source. Three camera views check near-plane overlap, a narrow versus wide field of view and a resolution change. Only the current view's mask contributes. The union would have selected the wrong path for the narrow view.

Both APIs passed the two-page GPU test. Each page has 32 slots, with either four or all slots eligible. The smaller set contributed 9,631 points and the larger 68,245. The second roster is offset in world space. No additional per-frame GPU storage, upload, pass or host readback is needed. Only pilots log choices, verify capacity, compare the scatter membership and check the resulting surfaces and images. All timed frames also check the deferred status buffer after the run.

| Phase | Page 1 | Page 2 |
| --- | --- | --- |
| 0 | Direct | Grouped |
| 1 | Grouped | Direct |
| 2 | Direct | Direct |
| 3 | Grouped | Grouped |

#### 3B.6c — Verify that selection pays for itself

- [x] Follow the [supervised timing protocol](#stage-5--review-cost-and-portability) on Vulkan and DX12. Include decision cost in CPU preparation and serial time. Compare automatic selection with each forced path on matched frames in both orders. Measure the cost of computing the estimate even when it selects the same path every frame.
- [x] Repeat the seven 3B.5 cases and held-back transitions. Report median and p95, A/A variation, the worst regression, switches and time lost against the faster fixed path for each scene. Keep scale controls separate from gameplay.

#### 3B.6c results · Combined selector

**Recommendation for review.** Carry the combined selector forward in standalone comparisons. Retain the portable fallback and forced controls. Keep the 32,768-point threshold fixed for now. Before considering wider adoption, try a second check for nearby crowds based on the number of tiles already allocated to each visible actor. Leave the viewer and shipped renderer unchanged.

Median paired **whole GPU** change in µs. Each pair gives Vulkan / DX12. Negative is faster. The first column includes the combined benefit of wave totals and adaptive writes. The second isolates the remaining difference from the faster fixed write method with wave totals. The last column isolates parallel totals with both write passes forced to cap 2.

| Scene | Auto vs portable | Auto vs best fixed | Grouped with wave vs serial totals |
| --- | ---: | ---: | ---: |
| Near cowboy | −1.3 / −1.7 | −2.4 / +0.9 | −6.8 / −2.7 |
| Changing roster | −25.8 / −32.2 | −0.3 / −1.0 | −5.8 / −9.4 |
| Full grid | −27.8 / −36.5 | −0.2 / −0.2 | −5.8 / −9.8 |
| Partial grid | −33.0 / −49.3 | +1.0 / +0.6 | −28.9 / −45.2 |
| Switching pages | −6.0 / −7.9 | −1.9 / +0.1 | −3.3 / +0.9 |
| Nearby crowd | −13.6 / −20.4 | +7.0 / +6.4 | −29.0 / −26.8 |

**Scale controls.** The automatic choice was grouped on every page. Against portable, 1 M points saved 83 / 85 µs for Many and 115 / 111 µs for Dense. The overlapping 5 M case saved 621 / 628 µs (20.7% / 18.6%). Parallel totals alone saved 11 / 20 µs in that last case with grouping held fixed. Most of the gain there came from the writes. These measurements cover serial standalone workloads on one RTX 5070 Ti. Viewer FPS remains unmeasured.

**Decision cost and variation.** In the 28 primary comparisons auto won 260 of 280 GPU pairs and 223 serial pairs against portable. For scenes with one choice throughout, median paired page preparation changed by −0.10 to +0.63 µs against the matching fixed path. Auto lost at most 1 µs of GPU time against the best fixed path outside the crowd case. The largest serial loss against the faster fixed method was 22.2 µs on DX12 5 M, inside the 79.6 µs maximum A/A gap. DX12 32 actors changed by +2.3 µs serial against portable, inside 70.5 µs variation. The two-page test switched four times per four-phase cycle with no consistent penalty.

**Noisy control.** Vulkan full-grid first A/A GPU medians were 2.35 and 0.61 ms, then settled near 0.61 ms. A fresh process reproduced that first-pair gap. Both comparisons favoured auto in all ten paired blocks with a median GPU saving of 27.8 µs. Median absolute A/A gaps were 2.6 and 0.5 µs. Keep both maximum gaps in the CSV. The cause remains unknown.

**Where it misses.** Eighteen nearby cowboys have 34,614 visible points and reserve 34,686 tiles at peak. Grouping added 4.1 / 6.2 µs to binning against direct wave totals, then 4.5 / 6.1 µs in fresh processes. Whole GPU time lost 6.4–7.0 µs. The 16-actor distant roster has a similar 36,184 points but reserves only 697 tiles. Grouping saved 2.1 / 4.1 µs of binning there. Moving the point threshold to separate two close counts risks fitting the test cases too closely.

**Decision.** Carry the point-only rule forward as the control. Investigate a second condition for the nearby crowd in [3B.6d](#3b6d--secondary-tile-density-check).

**Evidence.** Revision `4562cb7` plus selector build `9a1c834f` under `target/subgroups/4562cb7/`. All 31 measured processes recovered, including the three repeats. Peak board growth was 801 MiB. All 7,812 pilot and warm-up hashes agreed across paths for the same four phases. Existing scenes matched the [contour](../ref/plan_00025_contour_trials.csv) or [changing-roster](../ref/plan_00025_mixed_projection.csv) manifest. New rosters, cameras and transitions used the portable control. The 820 pilot pages verified 623,480,120 references across paths, including coverage, original sorted IDs per tile, headers and winners. Only 32-lane hardware was available. The unsupported branch was checked in Rust.

**Final control check.** Unbatched projection originally used persistent slots on the new switching roster. Those slots assume all actors are visible. Build `acb446e2` uses the visibility-aware table for that control and verifies the installed pipeline choices during pilots. The timed range path already used that table. Eight additional supervised `profile_tier` pilots with `RWR_TIER_PILOT=1`, `RWR_CONTOUR_SCENE=switch-pages`, `RWR_TIER_PROJECTION=control|ranges` and `RWR_TIER_BINS=portable|auto` on the two APIs matched the timed build's headers, decisions, centres, winners and 32 image hashes. Formatting passed, 247 release tests passed, 155 ignored and release Clippy retained the 45 existing warnings.

**How to repeat.** Use the [3B.4 build, supervisor and scene inputs](#3b4-results--count-timings) with `profile_wave_selector`, `RWR_BIN_DETAIL=1` and `RWR_SAMPLE_WORK=1`. Leave `RWR_WAVE_COUNT`, `RWR_WAVE_AUDIT`, `RWR_TIER_BINS`, `RWR_TIER_PILOT` and projection overrides unset. Use `RWR_TIER_ORDER=s` for the viewer fixtures and `S` for the three scale controls. A suffix after `@` gives the value of `RWR_WAVE_SIGNALS` for the camera sweep. Use the name before it as the scene. To replay one mode separately, use `profile_tier` and set `RWR_TIER_BINS` to its name below.

| Mode | Tile count and scatter | Block totals |
| --- | --- | --- |
| `portable` | Direct | Serial |
| `serial-grouped` | Cap 2 | Serial |
| `direct` | Direct | Wave |
| `grouped` | Cap 2 | Wave |
| `auto` | Cap 2 at 32,768 visible points or more, direct below | Wave |

All modes keep the portable local scan, split projection and a single resident renderer. Grid fixtures use point ranges. On each API run all five pilots first, then four portable A/A pairs, then ten balanced blocks with each path in each position twice. Each trial uses 12 warm-ups, 36 serial endpoint frames and 36 separate detailed frames. Timed preparation includes the estimate only for auto. Logs and intermediate checks run outside the measured frames.

[Per-mode results](../ref/plan_00038_auto_selector.csv) give medians of run medians and pooled p95 in µs. Each delta is the median of paired differences. `vs_best_fixed` takes the larger of the two deltas against wave direct and wave grouped. Positive means time lost. Wins compare against portable. Both maximum and median absolute A/A gaps are recorded. `plans` measures the full page planning interval, including automatic accumulation. `prepare` includes command encoding. Path letters give the four pilot phases in page order. Switches include the return to the first phase. The budget, total verified references across the five pilots and peak board growth repeat on every row for a process.

**Review before adoption.** Prefer automatic selection only if it preserves the close-up direct result and grouped grid gains within repeat variation, without a repeatable partial-grid or transition penalty. Otherwise keep explicit paths and document where the estimate failed. Review the evidence together before changing defaults or pursuing workgroup histograms.

#### 3B.6d — Secondary tile density check

- [x] Keep the point-only control and add a separate density mode. Verify current-view masking, equality, overlapping allocations and a rectangle straddling tile boundaries. Compare the pilot estimate with actual region extents.
- [x] Hold the 18-actor roster fixed and sweep camera distance on Vulkan and DX12. Compare direct and grouped writes before choosing a density threshold.
- [x] Test the candidate on fresh distances, clipping, a foreground outlier, adjacent pages and larger workloads. Review image hashes, tile contents, CPU planning, GPU binning and whole-frame costs.

The optional gate requires at least 32,768 visible source points on this page **and** at least the specified number per visible 8 × 8 tile. Sum clipped, padded rectangles in whole tiles, counting each character separately where they overlap. Use the current frame and camera. Ignore hidden actors and keep empty pages direct. Compare by widened integer multiplication during page planning. No extra GPU pass or readback is needed for selection.

**Calibration.** Keep the same 34,614 points. Run the camera at 180, 540, 330, 240 and 420 units with a two-point minimum. It selects direct writes at 180 and 240, saving 4.1–6.1 µs of binning versus the point-only control. At 330 and 420 the forced grouped path still cost about 2 µs of binning on Vulkan, with little difference on DX12. At 540 the crowd reaches 8.7–9.5 points per tile and grouping costs about 2 µs on both. The partial grid previously benefited from grouping around 8.6 points per tile. Check eight as the upper candidate before treating density as a universal predictor.

**Recommendation for review.** Carry `density-4` as an opt-in research candidate. Keep `auto` point-only, all forced controls and the shipped renderer unchanged. Four catches the close crowd without placing the boundary just below the clipped grid. The benefit is small. Before adopting it more broadly, check more mixed rosters and hardware and reuse existing layout work where possible.

Median paired change against point-only auto in µs, final build. Negative is faster. Pairs give Vulkan / DX12.

| 1080p scene | Choice | Binning | Whole GPU | CPU planning |
| --- | --- | ---: | ---: | ---: |
| Crowd at 180 | Direct | −4.79 / −4.10 | −6.74 / −6.44 | 0.00 / +0.10 |
| Crowd at 280 | Direct | −2.99 / −2.94 | −2.02 / −1.62 | 0.00 / +0.20 |
| Partial grid | Grouped | −0.05 / −0.02 | +0.92 / +0.82 | +1.08 / +0.45 |
| Single close-up · Vulkan | Direct | +0.02 | +2.52 | 0.00 |

At 180 the candidate won all eight paired GPU blocks per API. The saving was under 1% of the whole GPU interval. At 280 it won all eight binning pairs, but only five and six whole GPU pairs. The partial grid retained 3.02 / 2.29 µs of binning savings against forced direct. Its serial time rose 20.85 / 22.78 µs against auto, inside maximum A/A gaps of 124.9 / 206.6 µs. No consistent end-to-end speedup across scenes.

**Comparison.** Run `profile_wave_density` using the 3B.6c settings above, with `RWR_TIER_BINS=density-2`, `density-8` or `density-4`. A crowd suffix after `@` gives the camera distance in `RWR_WAVE_SIGNALS` (180 by default). For each API compare point-only auto, forced direct, forced cap 2 and the density candidate. All use the same wave block totals. Run four pilots, four point-only A/A pairs and eight balanced blocks. The CPU planning interval includes the selector. The four pilot phases check the decision, scan, scatter, coverage and image outside timing.

**What density predicts.** The half-way test at four points per tile keeps direct writes at distance 330 and groups at 420. At 340 the poses span 3.86–4.07 points per tile and the decision sequence is `DDGD`. With eight, distance 500 spans 7.80–8.33 and gives `DGGG`. Both transitions preserved the images. Neither threshold locates a universal crossover. Even the distant crowd at 1,000 units gave mixed results. The main constraint is preserving grouping on the partial grid, where the eight-point rule leaves little margin.

**Limits.** At eight, the foreground outlier, changing roster, distant 16-actor roster, both grid cameras and 1 M Many stayed grouped. The two-page test kept `DGGDDDGG`. The million-point case saved 47–49 µs of binning with grouped writes versus direct, but computing density added 1.6 µs of CPU planning over point-only auto. The extra check does no useful work on those dense pages. Consider reusing tile spans from layout if that overhead matters.

**Variation.** On Vulkan at distance 280, density-8 lost 7.5 µs of whole GPU time to forced direct even though they used identical writes and differed by only 0.016 µs in binning. At four the same anomaly recurred (+5.73 µs GPU, −0.016 µs binning). Its cause remains open. Vulkan’s 16-actor roster lost 2.43 µs against auto on the first run and 0.19 µs on repeat. The single close-up lost 3.37 and 2.34 µs, at eight, then 2.52 µs at four. Each was inside the largest A/A gap but the direction repeated. Recheck this before wider use. Keep the repeats and avoid treating small whole-frame differences as proof of a shader cost.

[Measurements](../ref/plan_00038_tile_density.csv) use µs. Each row covers one process. The point and tile lists follow phase then page order. `D` means direct and `G` grouped. Times are medians of run medians with pooled p95. Paired differences use density minus point-only (`delta`), density minus the forced paths (`vs_D` and `vs_G`) or grouped minus direct (`G_D`). Negative is faster. Wins count negative pairs out of eight. A/A gives median and maximum absolute gaps.


**Verification.** Revision `4562cb7` plus this standalone work. Release executable SHA-256 prefixes `022f6b0b` for the first 42 processes and `3f420aaa` for seven checks after moving the mode lookup into page planning. All 49 supervised processes recovered on one RTX 5070 Ti, driver 617.42, 32 lanes, Vulkan and static DXC DX12. Peak board growth was 563 MiB. Under `target/subgroups/4562cb7/density/` all 8,624 pilot and warm-up hashes agreed within the same backend, scene and phase. Existing fixtures matched earlier manifests. New cameras used the point-only control. The 816 pilot pages checked 236,717,152 references across all paths. Formatting passed, 248 release tests passed, 156 ignored, release Clippy retained 45 existing warnings. No viewer timings or other hardware tested.

## Stage 4 — Revisit tile and depth work

| Candidate | Wave experiment | Cost to include |
| --- | --- | --- |
| [Compact tile lists](plan_00025_compute_rasterisation.md#stage-4d--compact-tile-lists) | Count contributions to one tile, reserve a range together, scatter by prefix | Mixed tiles, list capacity, extra scans and downstream locality |
| [Hierarchical depth](plan_00025_compute_rasterisation.md#7d--test-hierarchical-depth-rejection) | Reduce conservative reverse-Z minima within waves, then across the workgroup | Uncovered samples, partial cells, shared memory and barriers |
| Point and draw compaction | Replace only the local scan in an existing portable implementation | Cross-wave offsets, stable order where required, indirect arguments and synchronisation |

- [x] Compare wave prefix sums plus cross-wave offsets against the [portable scan alternatives](plan_00025_compute_rasterisation.md#binning-experiments). Include serial block totals, extra barriers and partial groups in the comparison.
- [ ] Pick one measured bottleneck at a time. Keep workgroup shape fixed first, then sweep it independently. Retire candidates with little lane agreement or negligible total cost.

### 4A and 4B — Outline queue and checked prefix scan

Test these independently of the proposed 3B.6b selector. Hold tile count and scatter on the direct path. Neither trial changes viewer defaults.

- [x] **4A · Outline queue.** Compare Standard early rejection, the existing compact list and a wave reservation on the full grid. Include the page clear, list build and indirect contour dispatch. Sort the emitted blocks and compare membership and all three dispatch dimensions with the CPU oracle.
- [x] **4B · Checked scan.** Compare all four combinations of portable and wave local prefixes with serial and wave block totals. Retain the separate global offset pass. Check empty input, exact capacity, one extra reference, cursor reset and overflow within and across waves, blocks and chunks of totals.
- [x] Repeat on a close-up, partial grid, changing roster and million-point scene. Check image hashes and intermediate results on both APIs. Review total GPU and serial time alongside the individual phases.

[Queue shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) · [Scan shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/compact.wesl) · [Trial order](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/waves.rs)

**Queue.** Every lane votes, including padding. One leader reserves space for the entire non-empty wave. Exclusive ranks give active blocks distinct slots even if the leader contributes nothing. The output order may change.

**Scan.** Each wave claims a consecutive range of tile indices in a 256-entry block. The same logical index reads the count and writes the header. This avoids assuming that subgroup lanes match local invocation order. Two workgroup barriers surround a short serial prefix over wave totals. The second experiment replaces the separate one-thread scan of block totals with one wave walking chunks in order. Each lane checks for unsigned wrap, including the carry from earlier chunks. A failed scan still prevents scatter.

#### 4A results · Outline queue

**Original search.** Stage 4A approved early rejection for ordinary gameplay and the compact queue for heavily padded layouts. [Checkpoint E](#7c-whole-view-results) supersedes this dispatch choice for ordered Standard contours. Keep the wave append as an experimental control. Grouping reservations changed the median contour interval by less than 2 µs in every case. Skipping large numbers of padded groups mattered much more.

Median contour time in µs including clear, list construction and indirect dispatch where applicable. Each pair gives **Vulkan / DX12**.

| Scene | Early rejection | Individual appends | Grouped appends |
| --- | ---: | ---: | ---: |
| Near | 44 / 62 | 55 / 86 | 55 / 86 |
| Changing roster | 261 / 377 | 265 / 389 | 265 / 389 |
| Full grid | 285 / 403 | 294 / 430 | 294 / 430 |
| Partial grid | 708 / 1,256 | 608 / 1,038 | 608 / 1,039 |
| 1 M points · Many | 771 / 1,042 | 816 / 1,193 | 814 / 1,193 |

On the partial grid, the list reduced 243,072 contour workgroups to about 20,596 across all four samples. Either queue saved about 0.10 ms on Vulkan and 0.21 ms on DX12 in whole GPU time. Both won every paired block there. The full grid removed only 11,344 groups and the extra dispatch and clear outweighed the saving. For 1 M points the grouped queue increased whole GPU time by 42 µs on Vulkan and 138 µs on DX12 against early rejection. These are measurements of the complete contour operation. They do not isolate the atomic instruction.

**Control correction.** The first comparison held both renderers resident. Vulkan partial-grid delivery rose to 968 µs with the queue and the resolve also slowed. Running the original `profile_tier` with `RWR_TIER_ORDER=ssCCCssCCssCCCsss` restored the [earlier result](plan_00025_compute_rasterisation.md#8d37b-results) on both APIs. The corrected trial drops the previous renderer before switching styles and shares one queue allocation between append methods. Only these reruns appear in the table. Extra residency and allocation order changed together. The underlying cause remains open.

#### 4B results · Checked prefix scan

**Approved.** Keep the portable local scan. Carry the wave scan of block totals forward on supported devices and keep serial totals as the fallback. Confirm it alongside cap 2 grouping before changing any defaults.

The partial grid scans 50,888 tile headers, or 199 totals. The portable local pass already processed all those headers in about 8 µs on Vulkan and 6 µs on DX12. The single-thread loop took 37 and 47 µs respectively. A wave of 32 lanes finished the totals in seven chunks, taking 10 and 7 µs. Removing 14 local workgroup barriers alone gave no consistent gain. Each wave still needs to claim its range, exchange totals and wait for the cross-wave prefix.

Median scan time in µs includes local prefixes, block totals and the unchanged global offset dispatch. The last column gives the paired change in **whole GPU time** for wave totals alone against the portable control. Negative is faster.

| Scene | API | Portable | Local only | Totals only | Both | GPU change |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Near | Vulkan | 22.5 | 22.6 | 22.5 | 22.5 | −2.1 |
| Near | DX12 | 12.8 | 12.8 | 10.8 | 10.9 | −2.3 |
| Changing roster | Vulkan | 29.6 | 29.5 | 23.5 | 23.5 | −5.1 |
| Changing roster | DX12 | 22.9 | 25.1 | 14.8 | 16.0 | −9.4 |
| Full grid | Vulkan | 29.8 | 30.6 | 23.5 | 23.5 | −5.9 |
| Full grid | DX12 | 23.0 | 25.0 | 14.7 | 15.1 | −8.9 |
| Partial grid | Vulkan | 52.5 | 53.3 | 25.6 | 26.6 | −27.4 |
| Partial grid | DX12 | 56.6 | 56.6 | 16.8 | 16.5 | −39.4 |
| 1 M points · Many | Vulkan | 41.0 | 41.0 | 24.6 | 24.6 | −17.0 |
| 1 M points · Many | DX12 | 37.1 | 38.7 | 15.5 | 16.7 | −20.6 |

Wave totals alone won 75 of 80 GPU pairs and 54 of 80 serial pairs. Frame changes were about 1–2% of GPU time on the grids. Serial times varied more, especially during roster changes. At close range there were only 14 block totals and the Vulkan scan interval was unchanged. Treat small end-to-end differences with caution.

#### 4A and 4B verification

[Paired timings and work counts](../ref/plan_00038_queue_scan.csv) · `a0c4119` plus the standalone experiments on one RTX 5070 Ti, driver 617.42, 32-lane waves on Vulkan and static-DXC DX12. Use the [3B.4 release and supervisor settings](#3b4-results--count-timings) with `RWR_BIN_DETAIL=1` and **enable** `RWR_SAMPLE_WORK=1` for the untimed checks. Run the four named scenes plus `RWR_SCALE=Many` with `RWR_PAGES=1` and no contour scene. Use these orders for all five scenes, including the scale case.

| Test | Order | CSV paths | Matched blocks |
| --- | --- | --- | --- |
| `profile_wave_queue` | `RWR_TIER_ORDER=sC` | 0 reject, 1 individual, 2 grouped | All six permutations |
| `profile_wave_scan` | `RWR_TIER_ORDER=s` | 0 portable, 1 local, 2 totals, 3 both | Four balanced orders twice |

Each test starts with four pilot phases per path and eight consecutive control runs. Each timed run has 12 warm-up frames, 36 endpoint frames and a separate 36-frame breakdown. The CSV reports the median of run medians, pooled p95, median paired change against path 0, paired wins and the median absolute gap of four consecutive A/A pairs. Extra columns compare path 2 with 1 for the queue and path 3 with 2 for the scan. The contour interval includes all queue costs. Queue scratch is eight bytes per allocated tile plus 12 bytes for dispatch. Both scans reuse the same storage buffers.

All 2,920 pilot and warm-up hashes in the final series matched the [contour](../ref/plan_00025_contour_trials.csv) or [changing-roster](../ref/plan_00025_mixed_projection.csv) references. These repeat four phases per scene. Pilot checks matched projected records, headers, scatter IDs, coverage, winners and active blocks. Local logs are under `target/subgroups/a0c4119/`, with executable prefixes `e5c5513f` for the corrected queue and `e34cdc23` for the scans. All 20 final runs recovered, with peak growth of 582 MiB. The ten superseded queue trials and two single-resident controls also recovered. Formatting passed, 245 release tests passed with 154 ignored and Clippy retained the existing 45 warnings. The optional shader paths require subgroups. This series did not test other GPUs or wave widths.

### 4C — Fuse range projection and tile counting

Can we count tiles while each projected box is still in registers and improve whole-frame time on a changing roster? Fusion removes one count dispatch per page and a logical read of the candidate bounds. Scatter and shading still need the stored candidate.

[Earlier fusion](plan_00025_compute_rasterisation.md#projection-and-tile-counting-results) increased projection plus binning time by 41.2% for 500 actors with individual dispatches on both APIs. One padded batch changed that to +2.1% on Vulkan and −3.2% on DX12. We have since added [point ranges](plan_00025_compute_rasterisation.md#mixed-size-projection-results) and cap 2 counting. The earlier timings do not establish whether atomic contention caused the regression.

| Variant | Projection and tile count | Counter updates |
| --- | --- | --- |
| A | Split · baseline | Direct |
| B | Split | Cap 2 grouped |
| C | Fused | Direct |
| D | Fused | Cap 2 grouped |
| E | Split · range-matched count | Direct |
| F | Split · range-matched count | Cap 2 grouped |

Hold the projection ranges, actor order, Standard outlines, portable local prefix, wave block totals and separate direct scatter fixed across A–F. Disable automatic selection and the density gate during the comparison. Keep the portable fallback and viewer unchanged.

#### 4C.1 — Establish the controls and direct fusion

- [x] Reuse the [range lookup](../../../crates/bevy_animated_pointclouds/src/shaders/raster/compact.wesl) in the [fused projector](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/project_count.wesl). Give the ranges and actor directory distinct bindings in the combined shader. Both currently use binding 16. Validate the shader and Rust layouts together.
- [x] Keep one actor per 128-lane job. Preserve the original directory slot, point offset, candidate rank and visibility mask. Install the directory and clear padded cursors and status before counting. Write the projected candidate once.
- [x] Check A against the existing split path, then compare C with A. Log dispatched workgroups and unused lanes. If the actor-based split count launches different work, add a range-matched split count control to separate scheduling gains from fusion.

#### 4C.2 — Add two-round counting

- [x] Share the [grouped counter](../../../crates/bevy_animated_pointclouds/src/shaders/raster/atlas.wesl) between B and D. In D pass the live bounds directly. Keep tail, clipped and hidden lanes participating in wave operations with empty spans. Preserve the direct remainder after two rounds.
- [x] Verify all four variants on Vulkan and static DXC DX12 before timing. Check projected records, per-tile counts, checked offsets, overflow handling, sorted scatter IDs, sample winners and same-backend image hashes. Include partial workgroups, unequal model sizes, changing visibility and page resets.

#### 4C.3 — Measure and review

- [x] Follow the [Stage 5 protocol](#stage-5--review-cost-and-portability). Start with mixed motion and the full and partial grids. Include the single close-up, nearby crowd, switching pages and 1 M Many. Use matched 1080p 4× MSAA release runs with A/A controls and balanced order.
- [x] Compare C against A and D against B for fusion, then B against A and D against C for grouping. Measure projection through scatter once, including setup and clears. The fused count interval already includes projection. Report paired changes, whole GPU and serial median and p95, CPU preparation and variation. Treat register pressure, occupancy and stalls as hypotheses unless measured.
- [x] Record revision, commands and results here. Link the evidence from [Plan 25](plan_00025_compute_rasterisation.md#binning-experiments).

#### 4C pilot results · Range dispatch and projection parity

**Scheduling.** The split actor counter dispatches the widest actor's group count across all slots. The [new kernel](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/range_count.wesl) follows one compact visible row per 128-point job. The range table moved to binding 19 and the directory remains at 16. On the first mixed-motion pose, counting 508,392 points takes 12,878 actor groups with 1,139,992 excess lanes or 4,095 range groups with 15,768 excess lanes. Add **E** (split range direct) and **F** (split range cap 2). They reload the saved candidate using the same job and rank as C and D. Compare C−E and D−F to separate fusion from a change in count dispatch shape. All six paths still write candidates for the same direct scatter and shading.

**Precision.** The initial Vulkan D pilot changed projected records in three close-up poses, despite matching images. On the mixed roster it changed two of four images. A temporary field comparison found differences of one 1/256-pixel step in bounds and up to two depth ULPs in the first mixed pose, with identical colours. Changing the layer index, keeping projection active for tails or adding a workgroup barrier did not fix it. The [clip transform](../../../crates/bevy_animated_pointclouds/src/shaders/raster/footprint.wesl) now explicitly accumulates matrix columns in order with `fma` for fused range counting. Reversing the order worsened the mismatch. This establishes a working arithmetic order on the tested hardware. It does not identify the driver optimisation responsible. The timings include that change in C and D. The split paths keep the original matrix product.

**Verification.** All 14 final untimed pilots passed before timing. A–F matched the same backend's [previous images](../ref/plan_00038_auto_selector.csv) for all four phases. Centres, projected records and headers agreed exactly across paths. Each pilot checked scan overflow and capacity, scatter membership by original rank, coverage and winners. The two-page fixture changed visible rows between phases to exercise directory and cursor reuse. No relaxed tolerance or updated reference hashes.

#### 4C results · Range fusion

**Approved.** Carry D (fused cap 2) forward for multi-actor experiments and C (fused direct) for close-ups. Keep the split controls and portable fallback. The viewer and production renderer remain unchanged.

Median paired change in whole GPU time from F to D, in µs. Both use identical point ranges for counting and cap 2. Negative is faster. Each cell gives Vulkan / DX12.

| Scene | First process | Fresh process |
| --- | ---: | ---: |
| Moving roster | −8.11 / −15.80 | −8.00 / −14.63 |
| Full grid | −5.24 / −11.19 | −6.58 / −8.68 |
| Partial grid | −4.57 / −7.55 | −5.39 / −7.47 |
| Single close-up | −7.43 / −2.99 | −9.60 / −0.90 |
| Nearby crowd | −4.18 / −4.78 | — |
| Switching pages | −12.94 / −8.30 | — |
| 1 M Many | −18.00 / −13.35 | — |

- **Moving roster.** F was fastest among the four split controls in all four processes. D won 24/24 whole GPU pairs against F, saving about 1.4% on Vulkan and 2.0–2.1% on DX12. Comparing D with B alone gives larger gains of 12.7–16.1 / 17.4–19.4 µs and includes dispatch changes. C versus E saved 7.2–8.5 / 12.8–16.7 µs. Grouping also helped within each schedule. B beat A by 8.32 / 9.29 µs on the first run and D beat C by 7.79 / 11.14 µs.
- **Grids and scale.** D won against F in 132/132 projection-through-scatter pairs and 128/132 whole GPU pairs across the entire series. C won 116/132 whole GPU pairs against E. B was the fastest split control on the Vulkan partial grid. D saved 1.51 and 5.05 µs against B there, winning three and five of six pairs. On 1 M Many, actor and range dispatches both launch 8,000 groups. D still saved 18.32 / 10.78 µs against B. Hardware occupancy, register pressure, cache reads and stalls were not measured.
- **Exceptions.** Direct fusion C beat D by 3.34–3.67 / 1.49–2.11 µs on the single close-up. D lost 0.78 µs to A on the DX12 repeat, within a 1.47 µs maximum A/A gap. C beat A on both runs. The nearby crowd favoured C by 3.17 µs on Vulkan and was close on DX12 (D ahead by 0.12 µs). Keep density selection open.
- **Variation.** Moving-roster median absolute A/A gaps were 3.28 and 3.53 µs on Vulkan, 1.78 and 0.37 µs on DX12. Maximum gaps reached 66.24 and 50.67 µs respectively. The direction across balanced pairs and repeats carries more weight than any one run. D saved 4.4–14.9 µs of CPU preparation and 21.1–31.9 µs of serial wall time versus F on that roster. Serial timings varied more than GPU timings and some grids showed no consistent wall benefit. No estimate of viewer FPS follows from these runs.

**Reproduce.** Base `338dfb6` plus 4C, executable SHA-256 prefix `a6059710`. Use the [3B.4 release build and supervisor](#3b4-results--count-timings) with [`profile_wave_fusion`](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion.rs). Keep `RWR_BIN_DETAIL=1` and `RWR_SAMPLE_WORK=1`. Leave selector, projection, wave override and tier pilot flags unset. Set `RWR_TIER_ORDER=r` for Standard early rejection and `RWR_CONTOUR_SCENE` to the CSV scene. For 1-Many omit the scene, set `RWR_SCALE=Many`, `RWR_PAGES=1` and `RWR_TIER_ORDER=R` for Standard. First set `RWR_FUSION_PILOT=1` for untimed verification, then unset it for timing.

One resident harness per process, 1080p 4× MSAA, RTX 5070 Ti, driver 617.42, 32 lanes, Vulkan and static DXC DX12. Each timing process reruns six pilots and measures four A/A pairs then six blocks, balancing positions and preceding paths. Each trial uses 12 warm-ups, 36 serial endpoint frames and 36 separate phase replays. Repeat the moving roster, both grids and close-up in fresh processes with reversed backend order. Timings cover this standalone workload only.

[Results CSV](../ref/plan_00038_range_fusion.csv) gives one row per variant and process. Times are in µs. Use `combined` for projection through scatter, including directory and clear exactly once. Fused runs charge the combined dispatch to `project`. Never add the nested count interval again. Medians summarise run medians. P95 pools measured frames. `vs_X` gives median paired change from X and wins count faster pairs out of six. A/A columns report median and maximum absolute gaps. Job and excess lane lists follow phase then page order. Reference counts include all six pilots and repeat on each variant row.

**Evidence.** All 36 final supervised processes recovered. Across 14 pilot-only processes and 22 timing processes, the checks covered 960 pilot pages, 526,171,716 tile references and 4,736 matching pilot and warm-up image hashes. Peak board growth was 628 MiB under the 2,048 MiB estimate with zero resize overlap and 2,048 MiB reserve. The earlier four discovery runs and eleven diagnostic runs also recovered and are excluded from the timings. Logs are local under `target/subgroups/338dfb6/fusion/`. Formatting passed, 249 release library tests passed, 157 ignored. Release Clippy completed with the same 45 existing warnings.

#### Automatic selection with fusion

- [x] Compare the [point-only selector](#3b6c-results--combined-selector) and [four-point density check](#3b6d--secondary-tile-density-check) with forced C and D. Select per view and page with wave block totals and direct scatter fixed.
- [x] Verify the selected pipeline and page binding, changing visibility, page resets and image parity before timing.
- [x] Measure balanced trials on both backends and review the selector against forced C and D.

**Pilot.** The two automatic paths both start at 32,768 visible source points per resident page. Point-only groups at or above that count. Density also requires at least four points per padded tile in the visible layout. Both select between fused C (direct) and D (cap 2) before projection. The four pilots check each page’s actual pipeline and bind group against the choice, plus the scan, projection, scatter, coverage and four reference images.

All 16 untimed runs passed on Vulkan and DX12. The two-page fixture chose direct/grouped, grouped/direct, direct/direct and grouped/grouped across successive poses. In the crowd, point-only always grouped at 34,614 points. Density stayed direct at 180 units and switched direct → direct → grouped → direct at 340 units. Both rules grouped the moving roster, both grids and 1-Many, and used direct for the single close-up.

**Approved.** Use point-only for the next fused experiments. Keep density-4 available for research. The extra calculation helped one crowd on Vulkan, cost CPU time on larger rosters and gave no consistent end-to-end improvement. Keep the forced controls, portable fallback and production renderer unchanged.

| Workload | Point-only choice | GPU time saved vs opposite forced path, Vulkan | DX12 |
| --- | --- | ---: | ---: |
| Moving roster | D | 7.89 µs | 11.98 µs |
| Full grid | D | 7.54 µs | 12.81 µs |
| Partial grid | D | 2.38 µs | 3.50 µs |
| 1-Many | D | 37.34 µs | 26.54 µs |
| Single close-up | C | 5.25 µs | 2.24 µs |

Point-only won all 64 paired GPU comparisons against forced C across the first four workloads and all 32 against forced D in the close-up. Against the *same* fixed choice the largest median GPU penalty in these rows was 0.62 µs. On the two-page fixture point-only cost 1.54 µs on Vulkan and 0.22 µs on DX12 against forced D, within each maximum A/A gap.

**When the choices differed.** At 180 and 340 units density saved 1.69 and 1.71 µs of GPU time on Vulkan against point-only. At 340 it won 14 of 16 Vulkan GPU pairs but serial time increased by 3.99 µs. On DX12 it cost 0.35 and 0.92 µs of GPU time. On the moving roster, grids and 1-Many the extra density calculation added 0.62–2.00 µs to median CPU planning despite identical choices. Even the close-up showed a 2.85 µs Vulkan GPU difference between selectors running the same direct shader. Treat small differences cautiously.

**Reproduce.** Base `fa5ab44` plus this trial, executable SHA-256 prefix `5b58d360`. Follow the [4C setup](#4c-results--range-fusion) with `profile_adaptive_fusion` in place of `profile_wave_fusion`. For `crowd@340` use `RWR_CONTOUR_SCENE=crowd` and `RWR_WAVE_SIGNALS=340`. Leave the latter unset otherwise. Run four pilots before timing. Each timing process repeats the pilots, then runs four point-only A/A pairs and eight balanced blocks with the same warm-up and sample counts as 4C. The forced controls install once before timing. Both automatic modes include estimation and selection. Repeat the close-up and both crowd distances in fresh processes with backend order reversed.

[Results CSV](../ref/plan_00038_adaptive_fusion.csv) uses the 4C timing conventions with eight pairs per comparison. The table reports median paired savings, taking the median of both runs for repeated cases. In the `choices` column D means direct (variant C) and G means grouped (variant D), in pose then page order. Tile counts come from the density pilot. Planning measures the CPU page plan including estimation. Handle changes occur during encoding. All four pilots contribute to the reference total, repeated per row.

**Verification.** All 38 supervised processes recovered on the same RTX 5070 Ti with Vulkan and static DXC DX12. Peak growth was 604 MiB under the 2,048 MiB guard. All 4,128 pilot and warm-up image hashes matched same-backend references. Verified 672 pilot pages and 302,006,472 tile references. Local logs under `target/subgroups/fa5ab44/automatic/`. Formatting passed, 250 release library tests passed and 158 were ignored. Release Clippy retained the 45 existing warnings. This experiment covers one adapter and the standalone harness.

### 4D — Adaptive grouped scatter

Keep [4C’s automatic fused counter](#automatic-selection-with-fusion), portable local prefix, wave block totals and global offsets fixed. Only change how projected point IDs enter the tile lists.

- [x] Reuse the [3B.5 scatter](#3b5-results--two-round-scatter). Compare direct writes, following the counter’s 32,768-point decision per view and page, and forced cap 2. Prepare the pipelines and bindings before timing.
- [x] Verify both installed handles when alternating pages and poses. Compare point membership, capacity checks and same-backend image hashes with 4C before timing.
- [x] Compare scatter, projection through scatter, whole GPU and serial time on the 4C workloads. Include A/A controls, both backends and repeated runs. Review close-up cost and switching before adopting a research baseline.

**Pilot.** All 16 untimed processes matched the [4C manifest](../ref/plan_00038_adaptive_fusion.csv) on their respective backends. All 1,824 logged records for centres, ranges, projection and header hashes, reference counts, verification, coverage, tiles, samples and images matched the local 4C pilots. The CPU replay checked each tile’s sorted IDs. The two-page fixture repeated the direct/grouped, grouped/direct, direct/direct and grouped/grouped sequence with the expected scatter pipeline and binding installed for each page. Both forced controls kept their own scatter choice throughout.

#### 4D results · Fused scatter

**Approved.** Let scatter follow the fused counter in the next experiment. Keep the 32,768-point threshold, both forced controls and the portable fallback. On the moving roster, full grid and 1-Many, adaptive beat direct in 72/72 scatter pairs, 69/72 whole-GPU pairs and 53/72 serial pairs. It also beat forced grouping in all 24 close-up GPU pairs. Leave production unchanged.

Median paired change in µs, adaptive minus direct. Each cell gives Vulkan / DX12. Negative is faster. The close-up uses forced grouped as the comparison because adaptive already runs direct there.

| Workload | Scatter | Whole GPU | Serial |
| --- | ---: | ---: | ---: |
| Moving roster | −6.58 / −5.46 | −8.75 / −9.10 | −3.09 / −18.26 |
| Full grid | −8.62 / −8.24 | −9.48 / −11.02 | −8.51 / −5.17 |
| Partial grid | +1.16 / +1.01 | −1.69 / −2.32 | −9.58 / −1.85 |
| Two alternating pages | −1.05 / −0.20 | −2.25 / −3.02 | −6.81 / −14.71 |
| 1-Many | −19.45 / −16.38 | −37.99 / −29.37 | −30.33 / −36.64 |
| Crowd at 180 | +4.10 / +4.06 | +5.95 / +3.29 | +26.39 / −12.21 |
| Crowd at 340 | +1.61 / +1.53 | +2.45 / −0.40 | +7.92 / −3.95 |
| 16-character roster | 0.00 / −1.26 | −1.44 / −0.91 | −2.35 / −9.00 |
| Close-up vs grouped | −10.72 / −10.62 | −14.13 / −10.19 | −14.51 / −13.56 |

**Where the threshold misses.** Direct beat adaptive in all 48 scatter pairs for the 34,614-point crowd. The 36,184-point roster broke even on Vulkan scatter and benefited on DX12. Raising the cutoff to 65,536 would switch both. If nearby crowds become a priority, test density only for borderline pages before adding a second rule. On the partial grid, slower scatter coincided with 2.48 / 3.16 µs faster shading. Grouping can change ID order within a tile. The measurements do not establish the cause of the shading change.

**Variation.** The Vulkan crowd at 180 showed an 18.61 µs paired GPU gap between adaptive and forced grouped despite the same shader and only 0.01–0.02 µs scatter difference. Both runs showed endpoint spikes at the same trial positions, including the first two trials of block three. Backend order reversed but the six within-process permutations ran in the same sequence. Rotate that sequence before attributing the whole gap to the policy. A/A variation also exceeded many serial changes.

**Reproduce.** Base `e60440f` plus 4D, release executable SHA-256 prefix `6c00f319`. Follow the [automatic fusion setup](#automatic-selection-with-fusion) with [`profile_fused_scatter`](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion.rs). Add `RWR_CONTOUR_SCENE=roster-16` against the [3B.6c hashes](../ref/plan_00038_auto_selector.csv). For each scene and API run three untimed pilots first, then two timing processes in opposite backend order. Each repeats the pilots, runs four direct A/A pairs and all six permutations of direct, adaptive and grouped scatter. Keep the 4C warm-ups, serial endpoint and separate phase replay. Each trial uses the same per-page selection code. Only a change of pipeline replaces the two handles.

[Results CSV](../ref/plan_00038_fused_scatter.csv) records medians, pooled p95, paired differences, wins and A/A variation for each process. The table takes the median of both process differences. D and G in the choice columns denote direct and grouped, in pose then page order. Reference totals cover three pilots per process and repeat on each policy row.

**Verification.** All 54 supervised processes recovered on the RTX 5070 Ti, driver 617.42, 1080p 4× MSAA, Vulkan and static DXC DX12. Peak growth was 663 MiB under the 2,048 MiB guard with zero resize overlap and 2,048 MiB reserve. Checked 720 pilot pages, 331,589,124 references and 4,392 matching pilot and warm-up images. Logs under `target/subgroups/e60440f/scatter/`. Formatting passed, 251 release library tests passed, 159 ignored and release Clippy retained the same 45 warnings. No viewer or other adapter measurements.

### 4E — Investigate the global offset dispatch

The 4D adaptive phase replay measured roughly 6–8 µs for global offsets on Vulkan and 3–5 µs on DX12 for one page. Two alternating pages took 12.39 / 6.82 µs. Treat these as the available dispatch cost before accounting for additional loads in consumers.

- [x] **A · Add the block base on demand.** Leave each header relative to its 256-tile block. Reuse the scanned bases in a shared WESL helper at direct and grouped scatter and before the shading loop. Keep the checked totals, cursor reset, capacity guards and 4D adaptive selection.
- [x] **B · Broadcast absolute reservations.** In grouped scatter, let each elected lane add the base before broadcasting the reserved start. Resolve ungrouped remainders individually. Reuse A for direct pages and shading.
- [x] **Verify.** Check both layouts with empty, partial, overflowing and capacity-boundary scans. Reconstruct absolute headers only for untimed verification. Check tile membership, reused pages and final images against 4D before measuring.
- [x] **Compare.** Hold the 4D workloads and scan fixed. Time the separate dispatch, A and B in balanced blocks with A/A controls. Rotate the trial order on repeats. Include scatter, shading, whole GPU and serial costs. Retain the separate dispatch unless the whole frame benefits.

Reserve workgroup caching for evidence of repeated base loads. Defer single-pass decoupled look-back pending a separate portability and forward-progress investigation.

**Pilot.** All 18 supervised pilots matched the [4D hashes](../ref/plan_00038_fused_scatter.csv) and 2,040 corresponding local records across the three paths. Every fixture exercised a partial final scan block. Verified zero counts, exact capacity, one extra reference, overflow and cursor resets in both layouts. For A and B the CPU readback added each scanned base to its local header before checking offsets, tile membership and hashes. This conversion stays outside timing. The two-page fixture alternated direct and grouped scatter on the same buffers.

#### 4E results · Block-relative offsets

**Approved.** Carry A forward for standalone packed shading with the 4D adaptive scatter policy. Preserve the absolute-header control and the portable fallback. B added complexity without a consistent improvement over A. Keep C and D deferred. Investigate the partial grid on DX12 before wider adoption.

Whole-GPU change in µs against the separate dispatch. Negative is faster. Values are medians of two process-level paired medians. Each process compares six blocks. Wins include all 12 pairs per scene and API.

| Scene | Vulkan A | Vulkan B | DX12 A | DX12 B |
| --- | ---: | ---: | ---: | ---: |
| Moving roster | −3.83 | −0.28 | −2.06 | −2.88 |
| Full grid | −7.63 | −4.83 | −0.47 | −2.55 |
| Partial grid | −10.12 | −7.60 | +5.00 | +5.90 |
| Single close-up | −6.74 | −5.49 | −4.00 | −4.12 |
| Crowd at 180 | −7.87 | −7.30 | −1.28 | +0.03 |
| Crowd at 340 | −6.79 | −7.18 | −2.16 | −1.98 |
| Two alternating pages | −11.86 | −12.68 | −7.92 | −6.16 |
| 1-Many | −7.96 | −3.28 | −2.29 | +0.60 |
| 16-character roster | −5.84 | −3.98 | −0.90 | −1.52 |
| GPU wins / 108 | 97 | 90 | 81 | 75 |

A beat the control in 178/216 GPU pairs and 159/216 serial pairs. Both repeats favoured A on every Vulkan workload and seven of nine DX12 workloads. The 16-character DX12 result changed sign. B beat A in 41/108 Vulkan and 54/108 DX12 GPU pairs. The simpler A won every close-up and alternating-page GPU pair against the control.

**Where the time went.** A increased median scatter time by 0.68 µs on Vulkan and 1.08 µs on DX12 across the 18 process comparisons per API. Projection through scatter still improved in 202/216 pairs. B reduced scatter cost on the DX12 moving roster, but the extra work on Vulkan erased most of the moving-roster gain.

**DX12 exception.** On the partial grid A saved 2.01 µs through scatter while shading cost 9.33 µs more. B showed the same pattern. Both lost all 12 GPU pairs each against the control, including the rotated repeat. A’s 5 µs whole-GPU penalty is about 0.24% of the 2.05 ms control. The replay identifies a cost in shading but does not isolate its cause. Before changing defaults, isolate the block-base read on partially occupied tiles and check the generated shader and memory accesses. Avoid a backend-specific threshold on this evidence.

**Limits.** Some A/A gaps exceeded the paired differences, particularly on the moving roster and 1-Many. The Vulkan partial grid also had high variation. Treat small gains as directional. All results are standalone measurements on one adapter.

**How the comparison works.** The [control](../../../crates/bevy_animated_pointclouds/src/shaders/raster/compact.wesl) adds the block start to every header in `global_offsets`. A and B skip that dispatch. Their `tile_header` adds the base when the caller needs the absolute start. [Packed shading](../../../crates/bevy_animated_pointclouds/src/shaders/raster/distribute.wesl) does this before the candidate loop. In [grouped scatter](../../../crates/bevy_animated_pointclouds/src/shaders/raster/atlas.wesl), A adds the start in each writing lane. B broadcasts an absolute address for each elected group. Its remaining writers calculate their own addresses. Both reuse the same direct scatter and packed shading pipelines. The experiment requires packed traversal and leaves other paths on absolute headers.

**Reproduce.** Base `312df49` plus 4E, release executable SHA-256 prefix `62522563`. Use the [4D settings](#4d-results--fused-scatter) with [`profile_tile_offsets`](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion.rs). Run the control, A and B in all six orders after the four control A/A pairs. Reverse backend order for the second timing process and set `RWR_ROTATE_OFFSETS=1` to rotate each path to the next trial position. Leave it unset for pilots and the first timing run.

[Results CSV](../ref/plan_00038_tile_offsets.csv) uses the 4D conventions. In the diagnostic replay, adjacent timestamps remain even when the dispatch is omitted. The residual `offsets_us` interval for A and B includes timing and scheduling effects. Use whole GPU and serial endpoints for the decision. All variants use the same buffer capacities.

**Verification.** All 54 supervised processes recovered. Peak board growth was 648 MiB against a 2,048 MiB estimate, zero resize overlap and 2,048 MiB reserve. RTX 5070 Ti, driver 617.42, 1080p 4× MSAA, Vulkan and static DXC DX12. All 4,392 pilot and warm-up hashes matched. Checked 331,589,124 references across 720 pilot pages. Logs under `target/subgroups/312df49/offsets/`. The release library suite passed 252 tests with 160 ignored. Release Clippy retained the same 45 warnings.

## Stage 5 — Review cost and portability

- [x] Use [supervised release runs](../../skills/benchmark-lab-bench/SKILL.md) and [capture hashes](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures). Require same-backend parity for coverage, IDs, layers, depth bits and final colour. Inspect intermediate lists by original identity when append order is irrelevant.
- [x] Run A/A controls and both A/B orders per backend. Record median and p95 GPU and serial times, preparation, uploads, scratch memory, worst regression and hardware coverage. Include the one-character case and [million-point workloads](plan_00025_compute_rasterisation.md#stage-8--scale-to-millions-of-points) when available.
- [x] Recommend adoption, a narrower experiment or retirement per operation. Link any proposed runtime specialisation to [Plan 27](../plan_00027_point_cloud_render_strategies.md). Preserve the portable implementation and test forced fallback.

**Checkpoint C** — Review repeatability and hardware coverage before any production change. Record the revision, commands, adapter, evidence and decision below.

### Stage 5 results · Complete strategies

Base `1929017` plus the [Stage 5 comparison](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy.rs), release test SHA-256 prefix `9164cdfa`. Compare three paths in one allocation. Each uses Standard, range projection, the portable local prefix, individual outline appends and the same packed winner selection. The first comparison measures the complete change including fusion. The last two isolate the offset decision.

| Path | Counting and scatter | Block totals | Headers |
| --- | --- | --- | --- |
| Portable control | Separate projection and direct actor count, direct scatter | Serial | Absolute |
| A | Fused projection and count, adaptive scatter | Wave | Block-relative |
| Absolute | Same as A | Wave | Separate global pass |

**Correctness.** All ten scenes on each API matched the four approved colour hashes from [4E](../ref/plan_00038_tile_offsets.csv) or [automatic selection](../ref/plan_00038_auto_selector.csv) for 1-Dense. Verified projected records, coverage, references by original identity and every winning sample against the CPU calculation. The [sample check](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/work.rs) also hashes each page's depth bits and ranked point/layer IDs before colour resolve. Both APIs followed the same direct/grouped sequence on alternating pages (`DGGDDDGG`).

**Forced fallback.** Ten additional pilots masked features at device creation and checked the device flags. Disabling subgroups alone preserved packed shading on alternating pages. Disabling subgroups and shader int64 also exercised split 32-bit winners on alternating pages, the close-up, partial grid and 1-Many. Both APIs reported unsupported grouping, took direct writes and matched the native page and colour hashes. This verifies device feature handling on one GPU. Other vendors and wave widths remain untested.

**Reproduce.** Use the [4E run order](#4e-results--block-relative-offsets) and guard settings with `profile_wave_strategy`. Add `RWR_SCALE=Dense`, `RWR_PAGES=1` and `RWR_TIER_ORDER=R` for 1-Dense without a contour scene. Set `RWR_FUSION_PILOT=1` for verification only. Add `RWR_STRATEGY_DISABLE=waves` or `all` only in separate fallback pilots. Clear both flags for timings. Local logs live under `target/subgroups/1929017/review/`.

#### Timing and repeatability

Changes in µs. Each cell is the median of two process-level paired medians. Negative is faster. The last two columns isolate the effect of on-demand offsets by comparing A with the otherwise identical absolute path.

| Scene | GPU vs portable Vulkan | DX12 | Serial vs portable Vulkan | DX12 | GPU vs absolute Vulkan | DX12 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Moving roster | −40.06 | −51.06 | −47.29 | −73.35 | −1.40 | −1.68 |
| Full grid | −46.44 | −47.56 | −58.14 | −65.67 | −7.84 | −1.33 |
| Partial grid | −56.00 | −50.82 | −66.46 | −59.79 | −6.30 | +4.62 |
| Single close-up | −13.05 | −8.57 | −29.83 | −18.41 | −5.38 | −4.68 |
| Crowd at 180 | −24.51 | −27.89 | −51.76 | −31.31 | −7.23 | −1.82 |
| Alternating pages | −31.49 | −22.38 | −73.05 | −46.59 | −11.91 | −7.29 |
| 1-Many | −106.24 | −94.36 | −132.31 | −129.82 | −7.68 | −1.39 |
| Crowd at 340 | −13.95 | −14.41 | −31.59 | −24.74 | −5.07 | −3.78 |
| 16-character roster | −16.11 | −11.72 | −22.30 | −14.82 | −6.38 | −3.96 |
| 1-Dense | −178.48 | −121.66 | −205.20 | −143.66 | −43.40 | −3.07 |
| Wins / 120 | 117 | 120 | 112 | 119 | 107 | 96 |

Portable / A in µs. Each value summarises 20 process results per API with equal weight per scene and repeat. Each process takes the median of six 36-frame block medians per strategy and the p95 of its 216 samples. These summaries describe the workload mix. Use the [per-scene CSV](../ref/plan_00038_strategy_review.csv) for individual workloads and tails.

| API | GPU | GPU p95 | Serial | Serial p95 | CPU preparation | Upload calls |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 605.94 / 562.72 | 725.01 / 727.33 | 1009.14 / 958.95 | 1276.05 / 1205.60 | 230.51 / 207.04 | 29.10 / 29.20 |
| DX12 | 770.04 / 720.75 | 844.70 / 737.47 | 1218.05 / 1139.20 | 1541.10 / 1465.35 | 253.11 / 240.26 | 54.41 / 55.55 |

Preparation starts before pose evaluation and ends after command encoding. Serial time includes submission and waiting for GPU completion. Upload times measure CPU calls in the separate diagnostic replay. The CSV includes A/A gaps from four pairs on the portable control, phase hashes and page winner hashes in pose then page order. Reference totals cover all three pilots in one process and repeat on each strategy row.

**Outcome.** A won 237/240 GPU pairs and 231/240 serial pairs against portable. Both repeats favoured A on both endpoints for every scene and API. The largest GPU p95 increase in one process was 113.57 µs on the DX12 moving roster. The other repeat improved by 181.06 µs. The worst serial p95 increase was 50.00 µs on the DX12 close-up, which improved by 64.10 µs in the other run. The median control A/A gaps across processes were 1.66 / 1.46 µs GPU and 24.81 / 14.58 µs serial on Vulkan / DX12.

**Memory.** All paths shared the same buffer capacities. Bin scratch excluding projected records ranged from 0.51 to 15.58 MiB, or 0.55 to 38.47 MiB including records. The upload budget was 0.17–4.97 MiB and the overall allocation estimate was 133–355 MiB. These are capacity bounds. Peak observed whole-board growth was 555 MiB under the 2,048 MiB guard with zero resize overlap and 2,048 MiB reserve.

**Verification.** All 70 supervised processes recovered. All 4,920 pilot and warm-up image hashes matched. Verified 510,277,574 references across 848 audited pages. The release plugin tests passed 252 with 161 ignored, including the separately supervised test. Release Clippy retained the 45 existing warnings. No production shaders or viewer settings changed.

```powershell
cargo test --release --locked -p bevy_voxel_anim --features visibility-probe,bevy/statically-linked-dxc --lib
cargo clippy --release --locked -p bevy_voxel_anim --features visibility-probe,bevy/statically-linked-dxc --lib --tests
```

#### Checkpoint C recommendation

**Approved for standalone research.** Leave runtime defaults unchanged.

| Operation | Recommendation |
| --- | --- |
| Range projection and counting | Use the fused projector for Standard. Select direct below 32,768 visible points per page and at most two grouping rounds at or above it. Keep split projection as the portable control. |
| Scatter | Follow the counting choice. Reserve the density check for a separate borderline-crowd study. The [nearby crowd exception](#4d-results--fused-scatter) still matters when comparing against forced direct scatter. |
| Prefix scan | Retain the portable local prefix and wave block totals with overflow checks. Keep serial totals for devices without waves. |
| Tile offsets | Carry A for packed traversal and retain absolute headers as the comparison and fallback. Investigate DX12 partial-grid shading before any runtime selection. |
| Contours | Keep individual queue appends. Test neighbour sharing separately in [Stage 6](#stage-6--share-jump-flood-and-blur-reads). |
| Other experiments | Leave Stage 2 deferred. No recommendation to change culling, hierarchical depth, workgroup dimensions or native 64-bit wave operations. |

**DX12 partial grid.** Against absolute headers, A lost all 12 GPU pairs. The two runs saved 2.20 and 1.97 µs through scatter but spent 9.10 and 9.30 µs more shading. The net GPU costs were 4.98 and 4.26 µs. The complete A path still saved 50.59 and 51.06 µs against portable. The replay locates the penalty in shading. It cannot distinguish block-base access from compiler effects. Compare the generated code and isolate that load before adding any device rule.

**Variation.** The DX12 partial-grid control's first A/A pair differed by about 176 µs in each process. Median A/A gaps were only 1.01 and 0.78 µs. Vulkan partial-grid median A/A gaps reached 81.06 and 80.10 µs, larger than the paired advantage. Treat its magnitude cautiously even when repeated.

**Runtime gate.** Follow [Plan 27 device and view selection](../plan_00027_point_cloud_render_strategies.md#device-and-view-selection) if this path moves beyond the harness. Check enabled compute subgroups separately from packed workgroup atomics. Preserve the split 32-bit path and direct fallback. Repeat on another vendor and wave width before generalising the threshold. This review covers one RTX 5070 Ti with 32-lane waves, NVIDIA 617.42, Vulkan and static DXC DX12, 1,920 × 1,080 at 4× MSAA.

#### Where the GPU time goes

Stage 5 A, in µs. For each scene take the median of both process medians per phase. Divide shading by the sum of those six values. The [diagnostic replay](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier.rs) adds timestamps, so the sum differs from the separately measured whole GPU time above. These are standalone Standard timings.

| Scene | API | Skin | Project and count | Scan and scatter | Shade | Contours and store | Resolve | Shade share |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Moving roster | Vulkan | 20.4 | 54.5 | 60.3 | 124.4 | 261.7 | 38.4 | 22.2% |
| Moving roster | DX12 | 25.5 | 56.7 | 61.9 | 165.0 | 376.9 | 45.7 | 22.6% |
| Full grid | Vulkan | 20.4 | 48.3 | 61.8 | 123.5 | 287.7 | 38.4 | 21.3% |
| Full grid | DX12 | 25.4 | 37.7 | 62.8 | 165.0 | 402.8 | 46.5 | 22.3% |
| Partial grid | Vulkan | 19.8 | 46.3 | 59.8 | 317.9 | 708.3 | 69.8 | 26.0% |
| Partial grid | DX12 | 19.5 | 36.1 | 61.6 | 544.0 | 1,258.5 | 143.7 | 26.4% |
| Single close-up | Vulkan | 10.2 | 14.6 | 27.3 | 91.9 | 44.6 | 39.0 | 40.4% |
| Single close-up | DX12 | 6.8 | 10.1 | 22.6 | 134.9 | 61.3 | 29.2 | 50.9% |
| Crowd at 180 | Vulkan | 14.1 | 19.7 | 36.1 | 381.4 | 396.0 | 94.9 | 40.5% |
| Crowd at 180 | DX12 | 10.5 | 13.9 | 33.5 | 503.3 | 591.5 | 116.9 | 39.6% |
| Alternating pages | Vulkan | 22.2 | 38.5 | 55.2 | 129.5 | 62.4 | 24.8 | 38.9% |
| Alternating pages | DX12 | 20.2 | 26.1 | 47.7 | 152.6 | 82.9 | 30.9 | 42.4% |
| 1-Many | Vulkan | 21.0 | 62.5 | 69.0 | 548.0 | 741.0 | 63.6 | 36.4% |
| 1-Many | DX12 | 23.2 | 56.3 | 71.0 | 645.5 | 993.7 | 89.3 | 34.4% |
| Crowd at 340 | Vulkan | 12.5 | 17.6 | 29.3 | 113.3 | 158.0 | 49.3 | 29.8% |
| Crowd at 340 | DX12 | 10.6 | 12.4 | 28.6 | 163.4 | 221.5 | 43.0 | 34.1% |
| 16-character roster | Vulkan | 10.1 | 14.6 | 29.2 | 70.5 | 28.2 | 36.9 | 37.2% |
| 16-character roster | DX12 | 6.8 | 8.7 | 21.9 | 84.8 | 39.1 | 26.8 | 45.1% |
| 1-Dense | Vulkan | 30.4 | 60.5 | 67.8 | 532.6 | 443.9 | 60.1 | 44.6% |
| 1-Dense | DX12 | 29.7 | 53.2 | 69.9 | 618.5 | 592.5 | 60.2 | 43.4% |

[Shading](../../../crates/bevy_animated_pointclouds/src/shaders/raster/distribute.wesl) tests billboard coverage at four sample locations, selects the winning depth and point ID and checks opaque depth. The median share across ten scenes was 36.8% on Vulkan and 37.0% on DX12. The [contour and store interval](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/stream.rs) takes longer than shading in six scenes on each API, especially the partial grid. It includes saving the outlined winners for resolve. Neither jump flooding nor the optional glow ran in this comparison.

## Stage 6 — Share jump flood and blur reads

Can neighbouring invocations exchange values more cheaply than loading the same neighbours independently? Measure each effect against its own reference. The [Plan 33 two-owner field](plan_00033_screen_space_outlines.md#stage-9e--specialise-the-two-owner-kernel) and [wide glow](plan_00033_screen_space_outlines.md#glow-comparison) are separate test paths. The [compute rasteriser](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) already stages depths in workgroup memory and uses a different five-tap filter for Enhanced. Keep Standard, the viewer and production shaders unchanged.

### 6A — Establish the controls

- [x] Reproduce Plan 33's two relative seeds per sample with separate dense jump dispatches in [one compute pass](plan_00033_screen_space_outlines.md#stage-9f--consolidate-compute-passes). Measure moving views and forced rebuilds separately from cache hits, which skip propagation.
- [x] Time the existing half-resolution glow with separate horizontal and vertical blur, then reconstruction. Record each jump, both blur axes, the complete effect and total GPU time. Keep resolution, 4× MSAA, foreground masks and existing dispatch order fixed.
- [x] Check which neighbouring coordinates share a wave on each device, including partial workgroups. Validate lane mapping at runtime or fall back to direct loads. Never infer a row from lane index alone. Keep collectives uniform and supply safe inputs for inactive image edges.

#### 6A results · Outline controls

Base `2014386` plus the [Stage 6A harness](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/wave_review.rs). All 28 supervised processes recovered on the RTX 5070 Ti, driver 617.42. Peak sampled board growth was 1,056 MiB. [Phase medians, p95 and reference hashes](../ref/plan_00038_outline_controls.csv) cover 4× MSAA on Vulkan and static DXC DX12. No changes to the viewer or Standard.

**Two owners.** The [replay](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/reuse/jumps.rs) alternates a captured view and a one-pixel horizontal translation of its masks and depths through a single retained field. The pan isolates screen-space motion with fixed input dimensions. It excludes camera updates, pose evaluation and capture. The independent 9D loop verified both seed slots and painted samples before timing, including the return to the initial view.

Times in µs at 1080p, median of two process medians. Each total includes painting. A hit skips propagation. A forced rebuild uses the original input every time. The last two columns time individual dispatches in the forced rebuild replay.

| Scene and crop | API | Hit | Forced | Pan | 16 px jump | 1 px jump |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Pair · 522 × 822 | Vulkan | 86.30 | 515.07 | 515.45 | 110.34 | 61.74 |
| Pair · 522 × 822 | DX12 | 80.53 | 587.54 | 557.09 | 135.54 | 60.78 |
| Trio · 640 × 762 | Vulkan | 98.70 | 604.13 | 604.82 | 131.22 | 72.11 |
| Trio · 640 × 762 | DX12 | 88.92 | 655.70 | 653.98 | 153.42 | 72.02 |

**Half-resolution glow.** [Variant C](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/contours/field/glow.rs) includes seed generation, four jumps, two blur axes and bilinear reconstruction of one weight per full-resolution sample. These timings exclude final tinting and display.

| Scene and crop | API | Total µs | Horizontal µs | Vertical µs | Reconstruct µs |
| --- | --- | ---: | ---: | ---: | ---: |
| Near · 478 × 924 | Vulkan | 127.74 | 12.18 | 12.38 | 28.62 |
| Near · 478 × 924 | DX12 | 121.86 | 8.83 | 8.21 | 20.96 |
| Far · 190 × 358 | Vulkan | 61.29 | 8.03 | 7.40 | 10.10 |
| Far · 190 × 358 | DX12 | 43.14 | 3.14 | 4.21 | 6.35 |

**Neighbour mapping.** The [probe](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/wave_review.wgsl) dispatches six 16×16 workgroups over a 35×31 image. Padded threads participate. A CPU check groups pixels by workgroup and the local index broadcast by each wave's first invocation. Both APIs used 32 lanes. Of 2,108 horizontal neighbour requests, 1,984 shared a wave. Of 2,100 vertical requests, 1,050 shared a wave.

| Candidate lane | Vulkan verified | DX12 verified |
| --- | ---: | ---: |
| Horizontal ±1 | 1,984 / 2,108 (94.1%) | 1,054 / 2,108 (50.0%) |
| Vertical ±16 | 1,050 / 2,100 (50.0%) | 0 / 2,100 |

Naga rejected `subgroup_invocation_id` on a two-dimensional workgroup. A prefix of ones gives a usable lane number for a full wave. The probe checks the shuffled coordinate against the requested pixel. This measures one shader's layout. A different kernel must check its own mapping.

**Next.** Try the horizontal 1 px jump first with a coordinate check and direct fallback. Compare it with direct reads on both APIs before adding another shuffle. The 16 px jump is the slowest but crosses a workgroup boundary on every non-central tap. Reserve that one for a different technique. Evaluate blur independently.

**Parity.** The original two-owner fields matched Plan 33's local 9E references in both APIs and the [600p manifest](../ref/plan_00033_6c.csv) where available. All three 600p Vulkan glows matched the [variant C hashes](../ref/plan_00033_glow_captures.csv). Across the five glow scenes the largest cross-API absolute weight difference was 1.19 × 10⁻⁷, with no differences after rounding weights to bytes. Keep exact per-backend float hashes. Every repeated 1080p result matched its own backend. The CSV SHA-256 identifies the unshifted decoded seeds or reconstructed weights. BLAKE3 columns identify the actual replay's relative seeds and paint or weights.

**Reproduce.** Release test executable SHA-256 prefix `a182bf6e`. Use the Stage 5 build command and [Plan 33 supervision settings](plan_00033_screen_space_outlines.md#stage-9a-results) for `outline_surface_trial` with `RWR_CAMERA_HDR=1`, a fresh `RWR_CONTOURS` path per run, 4,096 MiB peak allowance, 512 MiB resize allowance and 2,048 MiB reserve. Set `RWR_OUTLINE_PASS` to `jump-profile` or `glow-profile`, `RWR_OUTLINE_HEIGHT` to the viewport height and `RWR_OUTLINE_CASE` to the scene.

- Pilot at 387 with pair, then 600 with pair, trio, near, far and cowboy. Use jumps for pair and trio, glow for single characters.
- At 1080 repeat pair, trio, near and far in reversed backend order. Each process records 12 warm-ups and 48 samples for each whole effect, followed by a separate diagnostic replay with the same counts. Per-dispatch times need not sum to the total.
- Logs and captures are under `target/subgroups/2014386/outlines/`. Release library tests passed 253 with 161 ignored. Release Clippy retained the existing 45 warnings.

### 6B — Try the smallest jumps first

- [x] In [jump_pair](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/owners.wgsl), start with the 1 px jump. Load the centre column of the 3×3 neighbourhood and exchange the two seed words horizontally where the source lane is valid. Load missing neighbours normally. Extend to 2 px and then 4 px only if timings justify it.
- [x] Rebase relative seeds for each destination. Preserve empty sentinels, distinct owners, sample identity, traversal and tie order. An empty wave can still receive seeds across its boundary. Skip only a proven empty incoming neighbourhood.
- [x] Compare both owner slots after each jump with the [relative reference](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/relative.rs). Include equal distances, competing owners, isolated seeds just outside a wave or workgroup, clipped silhouettes and odd extents.

#### 6B results · Horizontal exchange

**Approved.** Keep the direct two-owner kernel. Sharing was slower in 63 of 64 paired final jumps and 62 of 64 complete effects at 1080p. Defer the 2 px and 4 px versions. Test the simpler horizontal blur independently in 6C.

**Why the probe differed.** Both APIs mapped a wave to the same two rows of 16 pixels. The [probe](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/wave_review.wgsl) recorded these lane numbers for the first eight columns in every process.

```text
             Vulkan                    DX12
row 0     0  1  2  3  4  5  6  7     0  1  4  5  8  9 12 13
row 1    16 17 18 19 20 21 22 23     2  3  6  7 10 11 14 15
```

Vulkan numbered across rows. DX12 numbered 2×2 blocks. On DX12 a step right within a block advances one lane, crossing into the next block advances three and stepping down inside a block advances two. This explains the 6A lookup rates. [WGSL §15.5](https://www.w3.org/TR/WGSL/#subgroups) leaves this mapping unspecified. These results establish the probe layout on this adapter, without identifying which compiler or driver decision produced it. Other shaders can use a different order.

**Trial.** The [standalone shader](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/reuse/jumps/exchange.wgsl) loads the centre column for each sample, exchanges two seed words with adjacent lanes and verifies their local coordinates. Incomplete waves, row edges and mismatches take direct reads. Padded lanes participate until all shuffles finish. The original first five dispatches, 9F pass, field buffers and painting stay fixed. Timing includes switching the final pipeline.

Median paired change in µs across 32 pairs per API, combining forced rebuilds and pans of the pair and trio. Positive means slower. A/A reports the median absolute control difference.

| API | 1 px jump | Jump A/A | Full effect | Full A/A | Shared wins, jump / effect |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan | +4.30 (6.96%) | 0.08 | +5.03 (0.85%) | 0.26 | 1 / 2 |
| DX12 | +3.92 (6.02%) | 0.21 | +4.57 (0.77%) | 0.29 | 0 / 0 |

Jump p95 also rose by 4.21 µs on Vulkan and 3.95 µs on DX12. Whole-effect p95 was noisy, with median A/A gaps of 120 and 95 µs. The comparison includes shuffles, coordinate checks, fallback reads and the pipeline switch. It does not isolate their costs or measure cache traffic. A high same-wave neighbour count alone did not predict a faster kernel.

**Verification.** All 14 supervised runs recovered, peaking at 1,064 MiB above idle. Both slots at all six steps matched the independent relative loop for original and translated masks, the five-owner board and a clipped 35×31 fixture with isolated samples at boundaries and competing equidistant owners. The unshifted decoded fields, both relative seed arrays and painted samples matched the [6A hashes](../ref/plan_00038_outline_controls.csv). Release tests passed 254 with 161 ignored. Clippy retained 45 existing warnings.

**Reproduce.** Base `2014386` plus 6A and 6B, release test SHA-256 prefix `836b627c`. Use the 6A guard and [harness](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/competition/reuse/jumps/exchange.rs) with `RWR_OUTLINE_PASS=jump-share`. Run the 387 pair, then pair and trio at 600 and 1080 on both backends. Repeat 1080 with backend order reversed and `RWR_REVERSE_JUMPS=1`. Each process runs four A/A and four balanced direct/share pairs per motion. [Block results](../ref/plan_00038_jump_exchange.csv) include medians and p95. Local evidence lives under `target/subgroups/2014386/jump-share/`.

### 6C — Test blur independently

- [x] Start with [glow_blur](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/contours/field/glow.wgsl) and the portable jump chain. Share horizontal neighbours first. Preserve zero padding, the three weights, arithmetic order and bilinear reconstruction.
- [x] Try vertical sharing separately only where the mapping supports it.
- [x] Compare intermediate weights and final colour. Inspect thin silhouettes, overlapping owners, view edges and moving glows. Compare the two changes together only where they use the same pipeline. Reserve a separate trial for Enhanced's five-tap workgroup filter if profiling warrants it.

#### 6C results · Independent blur axes

**Approved.** Retain direct reads in both directions. Each exchange kernel lost 28 of 32 paired blur measurements. Across both experiments the complete near glow took longer in 31 of 32 pairs. The small far-view changes gave no consistent benefit across APIs. Keep the original jump chain. The two-owner jump and the single-owner glow are separate paths, so combining their experimental kernels would change the comparison.

The [trial shader](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/contours/field/glow/exchange.wgsl) substitutes one of the eight dispatches. X tries the preceding and following lanes. Y looks at the first and third lane coordinates to guess whether XOR 2 or XOR 16 reaches an adjacent row. It can reuse one vertical tap. Each path checks the actual coordinate and uses direct reads on mismatch or an incomplete wave. Padded threads supply zero through the last shuffle. Neither variant allocates more GPU scratch. The extra lane operations, checks and pipeline change are plausible costs. The timings cannot separate those costs or establish physical memory traffic.

**1080p GPU times in µs.** Each row covers eight balanced pairs. The first two columns of times show medians for the selected axis alone. The final two columns show the median paired change for the complete eight dispatches and the median absolute change between two direct runs. Positive changes cost time. Kernel timestamps come from a separate replay.

| Axis | View | API | Direct | Exchange | Whole glow Δ | A/A |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| X | Near | Vulkan | 12.144 | 13.280 | +2.064 | 0.240 |
| X | Near | DX12 | 8.776 | 9.496 | +2.016 | 0.016 |
| X | Far | Vulkan | 7.992 | 8.016 | +0.240 | 0.016 |
| X | Far | DX12 | 3.136 | 3.488 | −0.048 | 0.040 |
| Y | Near | Vulkan | 12.296 | 12.392 | +1.952 | 0.424 |
| Y | Near | DX12 | 8.192 | 8.736 | +2.048 | 0.088 |
| Y | Far | Vulkan | 7.368 | 7.352 | −0.056 | 0.192 |
| Y | Far | DX12 | 4.192 | 4.496 | −0.032 | 0.032 |

**Parity.** All 48 supervised processes passed on the RTX 5070 Ti. Across 72 owner fields and 48 synthetic fields the horizontal, vertical and reconstructed weights matched direct reads byte for byte on each backend. The 35 × 31 probe places a thin diagonal, a line beside a workgroup boundary and opposite corner impulses in separate MSAA samples. Every available [6A control](../ref/plan_00038_outline_controls.csv) matched its own backend. The [parity record](../ref/plan_00038_blur_parity.csv) puts the probe first, then each character in draw order, separated by `|`. The colour hash checks a CPU diagnostic composite in linear RGB with independent tints, foreground coverage and four-sample resolve. This was a numerical comparison. Viewer presentation and Enhanced's five-tap filter were outside this trial.

**Reproduce.** Base `b6bc2a6` plus the [6C harness](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/contours/field/glow/exchange.rs), release executable SHA-256 prefix `c699c823`. Use 6A supervision with `RWR_OUTLINE_PASS=blur-x` then `blur-y`. Set `RWR_BLUR_HASH` to the 6A reconstructed BLAKE3 where available. Check near, far, cowboy, pair, trio and twins-0/3/6 at 600p. Time near and far at 1080p with `RWR_TIME_BLUR=1`, then reverse API order and set `RWR_REVERSE_BLUR=1`. Each timed process runs four A/A pairs and four alternating direct/exchange pairs with 12 warm-ups and 48 samples per replay. [Block medians and p95](../ref/plan_00038_blur_exchange.csv) use blocks 0–3 for A/A and 4–7 for comparison. Logs are under `target/subgroups/b6bc2a6/blur/`. Peak observed board growth was 964 MiB. Release tests passed 255 with 161 ignored. Release Clippy retained the existing 45 warnings.

### 6D — Review cost and portability

- [x] Review memory headroom before 4K. The RTX 5070 Ti reported 14,572 MiB free. Previous 1080p growth peaked at 1,064 MiB. Four times that plus the 506 MiB native reference and conservative allowance for transient allocations fits an 8,192 MiB peak estimate. Require another 1,024 MiB for resize overlap and 2,048 MiB reserve. Check texture, buffer, binding and 512 MiB fixed layout limits. Start with a single far character and require fresh admission and recovery per process.
- [x] Use [supervised release runs](../../skills/benchmark-lab-bench/SKILL.md) on Vulkan and static DXC DX12. Start at 1080p with a single character, overlapping crowd and sparse scene. Verify the direct fallback with subgroup capabilities disabled on the device.
- [x] Repeat A/A and both comparison orders at 4K after reviewing memory headroom and checking the portable hashes.
- [x] Compare [reference hashes](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) before timings. Report parity, eligible neighbour share, direct fallback reads, scratch, median and p95 at kernel and whole-effect level. Keep diagnostic counters out of timed runs. Fewer logical loads alone cannot establish lower memory traffic or a speedup.

**Interrupted attempt.** The first 4K DX12 pair on build `d01f8000` passed parity. The last recorded Bevy frame was 29 while GPU timing output continued through `pan-2-1-direct`. The 15 s no-frame watchdog stopped the process. Its memory recovered and the after boundary was absent. Exclude these timings. Preserve the logs under `target/subgroups/ad40de3/review/dx12-jump-2160-pair-ref-d01f8000/`. Split the 4K jump series by motion with two A/A and two A/B pairs per process. Keep all guards, 12 warm-ups and 48 measured samples per replay.

#### 6D results · Cost and portability

**Checkpoint D decision.** Retain direct reads for the final jump and both glow axes. All 48 processes in the fresh series passed parity and recovery. Peak board growth was 3,040 MiB. Portable outputs matched 6A and 6C at 1080p and supplied the reference for every timed 4K comparison. No production shaders changed.

**4K results in µs.** Each row pools 16 comparisons and 16 A/A pairs across that effect's scenes. Values show median paired changes for block medians and p95. Positive means slower. Noise is the median absolute difference between direct runs for the whole effect.

| Experiment | API | Kernel Δ | Kernel p95 Δ | Effect Δ | Effect p95 Δ | Effect noise |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Final jump | Vulkan | −1.960 | −98.304 | +1.600 | −42.032 | 31.568 |
| Final jump | DX12 | +1.408 | +14.112 | +2.200 | +10.240 | 77.152 |
| Horizontal | Vulkan | 0.000 | 0.000 | +0.224 | −0.080 | 0.352 |
| Horizontal | DX12 | +0.976 | +0.688 | −0.080 | +0.064 | 0.056 |
| Vertical | Vulkan | +0.904 | +0.032 | +0.376 | +0.144 | 0.304 |
| Vertical | DX12 | +0.896 | +0.736 | −0.048 | −0.496 | 0.280 |

- **Jump flood.** The Vulkan trio's final jump improved by 25.65 µs on forced rebuilds and 22.61 µs on pans. The complete effect won only two of four comparisons in each case. On DX12 the kernel lost all 16 comparisons.
- **Blur.** DX12 horizontal saved 0.08 µs overall but the kernel lost every comparison. The near scene's 0.72 µs whole-effect saving was smaller than its 1.42 µs A/A variation. No axis improved the complete glow consistently across resolutions and APIs.

**Portability.** On the RTX 5070 Ti, explicitly disable `SUBGROUP`, `SUBGROUP_VERTEX` and `SUBGROUP_BARRIER` at device creation and assert all three are absent. The same experimental requests then use direct reads without compiling the wave shaders. This checks the capability boundary on one adapter. It leaves older GPUs and other vendors untested.

**Neighbour availability.** The separate [35 × 31 lane probe](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/outlines/wave_review.wgsl) counts in-bounds side taps, excluding centre reads and zero padding. The same result held across 4K jump runs. These are logical requests under the observed mapping. Actual kernel lane layouts, the second seed slot and hardware cache traffic can vary.

| Axis and API | Eligible in the same wave | Verified exchanges | Direct fallback |
| --- | ---: | ---: | ---: |
| Horizontal · Vulkan | 1,984 / 2,108 | 1,984 (94.1%) | 124 |
| Horizontal · DX12 | 1,984 / 2,108 | 1,054 (50.0%) | 1,054 |
| Vertical · both | 1,050 / 2,100 | 1,050 (50.0%) | 1,050 |

For vertical blur, choosing the partner from the observed lane pattern recovered all 1,050 eligible taps on DX12. The fixed ±16 probe in 6A found none there. The direct control still reads every in-bounds tap.

**Scratch.** The two-owner field uses two buffers of two 32-bit seeds per sample at 4× MSAA, or 64 bytes per cropped pixel. The half-resolution glow reserves two full-sized buffers of one float per sample for reconstruction, or 32 bytes per cropped pixel. The largest 4K crops were 1,234 × 1,476 for the trio (111.2 MiB) and 914 × 1,816 for the near glow (50.7 MiB). Exchange adds no field storage. These figures exclude the harness's independent oracle, shifted inputs, colour, depth and readback.

**Reproduce.** Base `ad40de3` plus 6D, release build `bd103ecd`, driver 617.42, Vulkan and static DXC DX12. Follow 6A supervision at 1080p and the reviewed 4K budget above at 2160p. Use `RWR_OUTLINE_HASH_ONLY=1` and a fresh directory per process. The [portability manifest](../ref/plan_00038_outline_portability.csv) records BLAKE3 hashes and observed peak growth. Field and colour identify relative seeds and paint for jumps, or reconstructed weights and the diagnostic linear composite for glow.

1. Set `RWR_OUTLINE_PORTABLE=1` for near and far with `blur-x` and for pair and trio with `jump-share`. Check 1080p against 6A and 6C. Establish each 4K control on its own backend. Remove the portable variable before timing.
2. For 4K blur follow 6C with `RWR_BLUR_HASH` from the corresponding portable field. For 4K jumps set `RWR_JUMP_HASHES` to the four comma-separated hashes in manifest order. Run `RWR_JUMP_MOTION=forced` and `pan` separately. Repeat both experiments with reversed API and comparison order per 6B and 6C.
3. Use the 6B and 6C 1080p timings as the matched baseline. [Cost by scene and motion](../ref/plan_00038_outline_cost.csv) reports median block values and median paired changes in µs. Each block uses 48 samples after 12 warm-ups. The p95 is the 46th sorted sample. Noise is the median absolute A/A difference. Whole-effect measurements run separately from per-dispatch profiling.

Logs are under `target/subgroups/ad40de3/split/`. Release library tests passed 255 with 161 ignored. Release Clippy retained 45 existing warnings. Workspace formatting and diff checks passed.

**Future research.** If we adopt effects wider than 4 px, revisit subgroup sharing for jump flooding and blur independently. Use the intended radii, tap counts and screen coverage. Compare each complete effect against direct reads and require matching output and a repeatable gain beyond A/A noise. The current measurements establish no performance crossover at 4 px.

## Stage 7 — Profile and optimise Standard contours

[Stage 5](#where-the-gpu-time-goes) measured 708 µs on Vulkan and 1,259 µs on DX12 for the partial grid's contour and store interval. It exceeded shading in six of ten scenes on both APIs. Standard reads the surface winners and writes outlined samples for resolve. It runs neither Stage 6 effect, so measure it independently.

### 7A — Separate contour work from storage

- [x] Reproduce A with [Standard](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) and [its existing dispatch options](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/contours.rs). Start with the full and partial grids, single close-up and both million-point layouts. Record valid, padded, empty and edge blocks, active samples and logical bytes read and written per view.
- [x] Compare the full pass against a diagnostic copy of the same winners and a pass that stores unchanged samples through the same addressing path. Keep the same destination layout, clearing policy and resolve. These controls omit visible outlines and only estimate the cost of moving data.
- [x] Isolate depth staging, neighbourhood tests and final stores with one change at a time. Measure counters separately from timings. Check whether the extra partial-grid cost follows projected area, empty work or memory traffic.

#### 7A controls and counters

The [standalone experiment](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/scale/atlas/live/stream/delivery.rs) keeps strategy A, the 4× sample layout, saved buffer and final resolve. Only the GPU interval between winner selection and resolve is compared.

| Path | Work inside the interval | Verification outside the interval |
| --- | --- | --- |
| Copy | Native buffer copy of every 8-byte depth and owner pair | Compare every byte with the winners |
| Store | Same raw pairs via Standard's actor, block and lane addressing, including early clears | Same byte check, including empty depth −1 |
| Body | Convert the owner to point colour and write depth and RGBA8 | Compare resolved body images with Staged |
| Staged | Body using the centre of Standard's 24×24 depth patch after its barrier | Compare with Body across all four phases |
| Standard | Staged depth plus the wall test, neighbour search and ink calculation | Match [Stage 5 A](../ref/plan_00038_strategy_review.csv) on the same backend |

Raw paths regenerate Standard **after** the delivery timestamp so resolve always receives colours. Their total frame and resolve timings include that extra work and are excluded. An initial pilot caught a zero-depth clear in Store. The raw path now preserves the empty winner sentinel while both body controls clear to transparent black.

[Per-view counters](../ref/plan_00038_contour_work.csv) come from untimed pilots. Each workgroup covers one 16×16 block in one sample plane. Padded groups exit outside the actor. Edge groups are a subset of valid groups clipped by the actor extent. Valid groups either clear on empty candidate headers, finish empty after processing, produce ink alone or contain a body sample. Active samples count nonzero owners. All five paths matched Stage 5 winner hashes for both APIs and all four phases. Compare image hashes within each backend.

Logical bytes count 8 per saved sample including clears. Copy reads the same amount. Store reads 8 per processed sample plus 4 per tested header. Body adds 4 per active colour. Staged replaces centre depth reads with the in-bounds patch depth reads. Standard also reads 4 per processed wall depth. These estimates exclude uniforms, actor metadata, shared-memory accesses and cache behaviour. Actual DRAM traffic can differ.

#### 7A results · Standard contours

Median delivery time in µs across ten paired blocks per scene and backend, **Vulkan / DX12**. The last two columns are paired differences. Staging includes the shared patch and barrier. Contouring includes wall depth, neighbour tests, ink and packing. The controls change shader instructions and scheduling, so differences estimate the cost of replacing a path. They cannot isolate a single instruction.

| View | Copy | Store | Body | Staged | Standard | Staging added | Contouring added |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Full grid | 50.2 / 28.0 | 69.8 / 75.0 | 71.3 / 84.2 | 86.7 / 115.9 | 287.4 / 402.4 | 15.7 / 31.7 | 200.7 / 286.6 |
| Partial grid | 209.9 / 255.0 | 346.2 / 433.4 | 331.7 / 493.4 | 379.8 / 778.7 | 709.8 / 1259.4 | 47.1 / 285.7 | 330.5 / 479.8 |
| Close-up | 15.5 / 7.3 | 24.6 / 21.6 | 23.8 / 22.2 | 25.9 / 26.7 | 44.8 / 61.4 | 2.0 / 4.5 | 18.5 / 34.7 |
| 1 M · Many | 128.0 / 135.8 | 177.8 / 180.0 | 180.9 / 186.6 | 233.4 / 241.1 | 742.1 / 995.3 | 52.4 / 54.4 | 508.8 / 754.5 |
| 1 M · Dense | 79.3 / 75.8 | 137.3 / 118.2 | 141.0 / 125.7 | 169.7 / 173.1 | 445.7 / 593.1 | 28.6 / 47.2 | 276.3 / 420.0 |

**Why the partial grid costs more.** Median issued work rises from 21,920 to 243,072 groups. On the partial grid 188,724 are padding, 33,752 clear on empty headers and 20,596 run the depth patch. The latter includes 7,080 groups that finish empty. Compared with the full grid, active samples rise from 158,260 to 1,253,027, processed centres from 2.54 to 5.26 million and destination writes from 23.1 to 104.2 MB. Actor rectangles overlap and store four samples per pixel. Even rejected blocks clear their valid destinations.

- **Vulkan** spends about 260 µs of the additional 422 µs in Body before staging. Staging adds another 31 µs to the difference and contouring about 130 µs.
- **DX12** spends about 409 µs of the additional 857 µs in Body. The staging difference alone is 254 µs, with a further 193 µs in contouring. The two APIs see the same work counts. Timing alone cannot identify the driver or hardware cause.
- The two million-point layouts have nearly equal active samples (2.76 and 2.77 million) but Many processes 7.24 million centres versus Dense's 4.51 million. Occupied area alone poorly predicts the cost. On partial Vulkan, Body even beats Store, so avoid treating the difference as a literal cost per colour lookup.

**Recommendation for 7B.** First measure the [4A compact queue with individual appends](#4a-results--outline-queue) against A on the heavily padded partial grid, including the full clear and indirect dispatch. Keep early rejection for ordinary views. Then test a neighbour search in increasing squared distance, finishing all equal-distance candidates before stopping. Keep the 24×24 patch and compare against the same dispatch strategy so the two gains can be distinguished. The current 4 px exterior reach needs the full halo. Only try a smaller halo where the style guarantees a smaller radius.

**Reproduce.** Base `f1b70f9` plus these standalone tests, release executable SHA-256 prefix `7cd386e0`. Use `cargo test --release --locked -p bevy_voxel_anim --features visibility-probe,bevy/statically-linked-dxc --lib`. Run the resulting executable with `--ignored --nocapture --test-threads=1 profile_contour_cost` via the [GPU supervisor](plan_00036_gpu_benchmark_harness.md#review-log) on Vulkan and static DXC DX12. RTX 5070 Ti, driver 617.42, CPU affinity mask 801795. Peak and reserve 2,048 MiB each, resize 0, deadline 300 s. Logs under `target/subgroups/f1b70f9/contours/`.

1. Set `RWR_DIR` to the installation and `RWR_GRID_FRAMES` to the absolute path of `target/compute-rasterisation/4323330/workload-run2-1080/frames`. Set `RWR_BIN_DETAIL=1`, `RWR_SAMPLE_WORK=1` and `RWR_CONTOUR_COST=1`. For `full-main`, `partial-main` and `near` set `RWR_CONTOUR_SCENE` and `RWR_TIER_ORDER=r`. For the million-point cases omit the scene, set `RWR_SCALE=Many` or `Dense`, `RWR_PAGES=1` and `RWR_TIER_ORDER=R`.
2. Set `RWR_FUSION_PILOT=1` for the initial checks only. Each timing process repeats those checks, then runs four Standard A/A pairs followed by five balanced orders. Reverse the API order and set `RWR_REVERSE_CONTOURS=1` for the second process. Each trial warms up 12 frames, samples 36 serial frames and replays 36 for GPU phase timestamps.
3. [Block medians and p95](../ref/plan_00038_contour_cost.csv) use the delivery interval from the phase replay. Standard medians came within 3.2 µs of Stage 5 repeat zero. Contouring added time beyond the largest same-process A/A difference in all 100 paired blocks. Staging was slower in 99 of 100, with one reversal on Vulkan Many. Peak observed board growth was 516 MiB. All 30 accepted processes recovered. Release tests passed 257 with 162 ignored. Formatting passed and release Clippy reported the same 45 existing warnings.

### 7B — Test the dominant cost

- [x] Compare early rejection with individual queue appends on the heavily padded partial grid using [Stage 4A](#4a-results--outline-queue) as the control. Include queue construction, stale-output prevention and indirect dispatch in the cost.
- [x] Compare a nearest-first neighbour search on the same 24×24 shared depth patch. Keep smaller halos, new store layouts and lane sharing for later if the measurements warrant them.
- [x] Check all four sample lanes, internal separation, external width, owner and depth ties, occlusion, odd extents and reuse across moving pages. Verify winner and image hashes against the same-backend Stage 5 reference. Keep Enhanced glow and Classic unchanged.

#### 7B dispatch results

The [comparison harness](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy.rs) holds strategy A fixed and uses the same GPU allocation for both paths. The queued interval includes clearing the current page and counter, building the list with individual appends and dispatching indirectly. The pilot compares the sorted GPU list against the CPU's expected actor blocks. Queue capacity adds 407,116 bytes for the partial grid and 90,372 bytes for the full grid.

| Grid | API | Early rejection µs | Queue µs | Paired change µs | Whole GPU wins |
| --- | --- | ---: | ---: | ---: | ---: |
| Partial | Vulkan | 709.3 | 608.3 | −100.3 | 7/8 |
| Partial | DX12 | 1,257.5 | 1,042.6 | −215.3 | 8/8 |
| Full | Vulkan | 287.5 | 295.9 | +8.3 | 0/8 |
| Full | DX12 | 402.5 | 431.1 | +28.6 | 0/8 |

The direction matched [4A](#4a-results--outline-queue) in all 32 contour pairs. Use the queue for the partial-grid search comparison. Retain early rejection on the full grid and close-up, and the original direct dispatch on the million-point layouts. These are explicit benchmark selections. The two grids alone cannot establish a general automatic threshold.

#### 7B ordered search

The [WESL experiment](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) keeps the 24×24 shared patch, barrier, wall test, separation rule, width, colour and output layout. `RINGS` groups opposite pairs of neighbours by squared distance and tests four depths together. It checks up to five rings inside and nine outside. Within each ring the greatest eligible reverse depth wins. Only then can the search stop. A smaller patch would lose the 4 px exterior reach at block boundaries. This version uses ordinary vector operations without subgroup shuffles.

[Paired measurements](../ref/plan_00038_contour_search.csv) in µs. A uses the original nested loops and B uses rings under **identical dispatch**. The CSV also contains separate `queue` and `ring-queue` comparisons, which hold the search fixed and change dispatch. Changes are medians of paired differences or percentages. Whole GPU wins count lower median frame times across the eight pairs. The last two rows repeat the partial grid without a queue to check the interaction.

| View | API | A contour | B contour | Change | Whole GPU change | GPU wins |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Full grid | Vulkan | 287.4 | 112.3 | −61.0% | −174.5 | 8/8 |
| Full grid | DX12 | 403.2 | 159.6 | −60.4% | −243.9 | 8/8 |
| Partial grid · queue | Vulkan | 608.3 | 507.0 | −16.7% | −103.2 | 7/8 |
| Partial grid · queue | DX12 | 1,042.3 | 1,027.4 | −1.4% | −12.6 | 8/8 |
| Close-up | Vulkan | 44.8 | 28.5 | −36.3% | −14.9 | 8/8 |
| Close-up | DX12 | 61.6 | 31.8 | −48.4% | −30.6 | 8/8 |
| 1 M · Many | Vulkan | 743.7 | 303.4 | −59.2% | −439.1 | 8/8 |
| 1 M · Many | DX12 | 996.8 | 341.6 | −65.7% | −656.3 | 8/8 |
| 1 M · Dense | Vulkan | 446.1 | 201.4 | −54.9% | −247.9 | 8/8 |
| 1 M · Dense | DX12 | 594.9 | 224.6 | −62.2% | −367.4 | 8/8 |
| Partial grid · early | Vulkan | 709.3 | 425.7 | −40.0% | −282.3 | 8/8 |
| Partial grid · early | DX12 | 1,257.5 | 896.0 | −28.7% | −367.0 | 8/8 |

The ordered search won 96/96 contour pairs and 95/96 whole GPU pairs. The search also replaces dynamic row and column loops with explicit vector reads, so these results cannot attribute the gain solely to early exits. The queued DX12 partial grid improved by only 1.4% in the contour interval. This prompted a paired dispatch check with the new search.

#### 7B image checks

Both backends passed the supervised `verify_actor_tiles` fixtures. They exercise all four sample lanes across block boundaries, different owners at equal depth, the nearest eligible source at equal distance, opaque occlusion, internal separation and external reach at 1.25, 2 and 4 px. Clearing headers while leaving old winners in place checks reuse. The Classic and Enhanced controls still run their original shaders.

The [pilot manifest](../ref/plan_00038_contour_parity.csv) records 112 page results across 96 resolved views, one row per page with the image hash repeated for a two-page view. Both paths matched [Stage 5 A](../ref/plan_00038_strategy_review.csv) on their own backend in every phase. Odd actor extents are present in the grid cases. The moving `switch-pages` case passed with early rejection and with the queue. The latter clears each page independently before indirect dispatch.

- [x] Cross-check the apparent dispatch reversal with ordered search on both sides of a paired comparison. Hold queue capacity, pipelines and the candidate lists fixed.

#### 7B paired dispatch check

Both paths now use the ordered search on one allocation. A uses early rejection. B clears the page, builds a queue and dispatches indirectly. Positive changes favour A.

| View | API | A contour µs | B contour µs | Change | Whole GPU change µs | Queue GPU wins |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Partial grid | Vulkan | 425.1 | 507.1 | +19.3% | +78.8 | 1/8 |
| Partial grid | DX12 | 893.6 | 1,025.5 | +14.7% | +139.9 | 0/8 |
| Full grid | Vulkan | 112.5 | 119.9 | +7.7% | +8.0 | 0/8 |
| Full grid | DX12 | 159.1 | 196.2 | +23.3% | +19.7 | 0/8 |

**Recommendation for 7C.** Carry the ordered search forward with the original Stage 5 A dispatch choices. Use early rejection on both grids and the close-up, and direct processing on both million-point layouts. Keep the queue as a control. With the old search it helped on the partial grid. With rings it lost all 32 contour pairs across both grids. Both paths search the same candidate-bearing blocks. The queue changes clearing, scheduling and block order. This comparison cannot separate those costs or establish a driver-level explanation. Check the portable path and 4K before any default changes. The production renderer is unchanged.

**Reproduce.** Base `f22af7d` plus 7B, release executable SHA-256 prefix `7e990a49` for the initial study and `5c25a6e7` for the paired dispatch check. Repeat [7A](#7a-results--standard-contours) with `profile_contour_compare` and omit `RWR_CONTOUR_COST`. Keep 1080p, 4× MSAA, the same supervisor limits and per-scene tier settings. Run `verify_actor_tiles` separately without a comparison variable.

- Set `RWR_CONTOUR_COMPARE=queue` to compare early rejection against individual queue appends with the original search. Both use the same allocation sized for the queued path. Set `ring-queue` to repeat with the ordered search. The `wave_trial` path number identifies the active path, even though both report the capacity label.
- Use `search` to compare original and ordered searches on the original dispatch. Use `queued-search` for the same comparison on compact dispatch. Test both on `switch-pages` in pilots only.
- Each process repeats the winner and image pilots, then times four A/A pairs and four A/B pairs in AB, BA, BA, AB order. Reverse both backend and pair order for the second run. Keep 12 warm-up frames and 36 each for serial and phase replays. Logs under `target/subgroups/f22af7d/contour-search/`. Peak observed board growth was 502 MiB. All 66 supervised processes recovered. Release tests passed 257 with 163 ignored. Formatting passed and release Clippy retained the existing 45 warnings.

### 7C — Verify the whole view

- [x] Check the portable path on Vulkan and DX12 against Stage 5 at 1080p. Confirm winner and image parity for the original and ordered searches.
- [x] Preflight the same five views at 4K with fixed point counts. Review scratch, binding limits and available memory before GPU admission. Establish a portable reference per backend.
- [x] Repeat supervised release A/A and balanced A/B runs on both APIs at 1080p and at 4K where admitted. Hold dispatch fixed per 7B.
- [x] Report contour and store, resolve, whole GPU and serial median and p95, scratch and worst regression. Compare with control noise before Checkpoint E.

#### 7C qualification

Base `4bf7f1f` plus the [7C harness](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy.rs), release executable SHA-256 prefix `ec283952`. Reuse 7B's five views, 4× MSAA, controller, driver and dispatch choices. The original and ordered searches use the same bindings and dispatch dimensions. The queue is off throughout.

- Run `preflight_contour_search` with `--ignored --nocapture --test-threads=1` and the [7A scene variables](#7a-results--standard-contours), omitting `RWR_CONTOUR_COST`. Set `RWR_CONTOUR_COMPARE=search`. Add `RWR_CONTOUR_4K=1` for 3840 × 2160 with unchanged actors, point count, poses and framing. Keep the 2,048 MiB layout ceiling and check device limits again before allocation.
- Run supervised `profile_contour_compare` pilots with `RWR_FUSION_PILOT=1`. Start with `RWR_STRATEGY_DISABLE=all` to force split selection without subgroups or 64-bit atomic operations. Repeat without that flag for strategy A. Both searches and both paths matched every [Stage 5](../ref/plan_00038_strategy_review.csv) winner and resolved-image hash on their own backend at 1080p. Forced fallback on the same card checks portability of the code path. It does not characterise older hardware.
- The [qualification manifest](../ref/plan_00038_contour_qualification.csv) records one row per phase, view, resolution and backend. At 4K, use the original search on the portable device as the new reference. Both searches matched it on both paths. All 40 pilot processes recovered. No historical captures needed regeneration.

**Memory.** The GPU reported 13,757 MiB free before the series. Reserve 2,048 MiB, with peak growth allowances of 2,048 MiB at 1080p and 4,096 MiB at 4K. Each process holds one fixed view without resize overlap. The largest CPU estimate was 1,034.7 MiB for the 4K partial grid, including two 342.9 MiB sample buffers. Each 4K colour or opaque depth buffer uses 126.6 MiB. Both sizes fit the device binding limit. Observed board growth includes driver and validation costs and peaked at 1,459 MiB in the pilots.

| 4K workload | Estimated total MiB | Binning scratch MiB | Saved samples MiB |
| --- | ---: | ---: | ---: |
| Close-up | 370.2 | 0.62 | 25.38 |
| Full grid | 474.2 | 9.15 | 59.72 |
| Partial grid | 1,034.7 | 8.67 | 342.90 |
| 1 M · Many | 698.1 | 16.21 | 161.91 |
| 1 M · Dense | 639.1 | 16.03 | 132.12 |

Both searches stage 576 depths (2,304 bytes per workgroup) and use the same output and scratch buffers. Early rejection also uses four shared header words per workgroup. Rings add no explicit buffer or workgroup storage. Register occupancy and spilling were not measured.

#### 7C whole-view results

A uses the original nested search and B uses nearest-first rings. [All 160 pairs](../ref/plan_00038_contour_view_pairs.csv) and [the 20 workload summaries](../ref/plan_00038_contour_view_summary.csv) include contour and store, resolve, whole GPU and serial medians and p95, paired deltas, control variation and memory estimates. Times in the table are µs. Each entry shows A → B. The GPU percentage is the median of eight paired changes. GPU wins count pairs with a lower median for B.

| Height | View | API | Contour and store | Whole GPU | Serial | GPU change | GPU wins |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| 1080p | Close-up | Vulkan | 45 → 29 | 217 → 202 | 409 → 380 | −6.9% | 8/8 |
| 1080p | Close-up | DX12 | 62 → 32 | 257 → 228 | 539 → 512 | −11.4% | 8/8 |
| 1080p | Full grid | Vulkan | 287 → 113 | 572 → 398 | 964 → 787 | −30.4% | 8/8 |
| 1080p | Full grid | DX12 | 403 → 159 | 724 → 481 | 1,166 → 903 | −33.6% | 8/8 |
| 1080p | Partial grid | Vulkan | 708 → 425 | 1,223 → 937 | 1,690 → 1,394 | −23.2% | 8/8 |
| 1080p | Partial grid | DX12 | 1,256 → 895 | 2,052 → 1,687 | 2,796 → 2,273 | −17.8% | 8/8 |
| 1080p | 1 M · Many | Vulkan | 741 → 303 | 1,502 → 1,064 | 2,650 → 2,178 | −29.1% | 8/8 |
| 1080p | 1 M · Many | DX12 | 994 → 341 | 1,869 → 1,215 | 3,057 → 2,333 | −35.0% | 8/8 |
| 1080p | 1 M · Dense | Vulkan | 445 → 203 | 1,198 → 955 | 1,578 → 1,308 | −20.6% | 8/8 |
| 1080p | 1 M · Dense | DX12 | 593 → 224 | 1,411 → 1,043 | 1,859 → 1,454 | −26.0% | 8/8 |
| 2160p | Close-up | Vulkan | 119 → 94 | 571 → 540 | 889 → 859 | −4.8% | 7/8 |
| 2160p | Close-up | DX12 | 184 → 138 | 708 → 661 | 1,071 → 1,020 | −6.6% | 8/8 |
| 2160p | Full grid | Vulkan | 528 → 266 | 1,069 → 808 | 1,570 → 1,270 | −24.4% | 8/8 |
| 2160p | Full grid | DX12 | 800 → 423 | 1,472 → 1,097 | 2,040 → 1,630 | −25.5% | 8/8 |
| 2160p | Partial grid | Vulkan | 1,887 → 1,302 | 3,877 → 3,281 | 5,626 → 4,966 | −15.5% | 8/8 |
| 2160p | Partial grid | DX12 | 3,903 → 3,161 | 7,659 → 6,046 | 9,363 → 8,270 | −21.2% | 8/8 |
| 2160p | 1 M · Many | Vulkan | 1,841 → 798 | 5,374 → 3,812 | 7,096 → 5,658 | −29.1% | 8/8 |
| 2160p | 1 M · Many | DX12 | 2,472 → 875 | 5,945 → 4,291 | 8,352 → 6,395 | −27.8% | 8/8 |
| 2160p | 1 M · Dense | Vulkan | 2,620 → 2,632 | 6,366 → 6,123 | 7,354 → 7,211 | −0.8% | 4/8 |
| 2160p | 1 M · Dense | DX12 | 2,653 → 2,630 | 6,732 → 6,618 | 7,706 → 7,708 | −1.7% | 5/8 |

**Results and limits**

- B won 152 of 160 whole GPU pairs and 154 of 160 serial pairs. The median paired GPU improvement exceeded A/A variation for all ten 1080p cases and eight of ten 4K cases. Full-grid GPU time improved 30–34% at 1080p and 24–26% at 4K. The DX12 partial grid remains more expensive than Vulkan. The separate shading question at Checkpoint C stays open.
- **4K Dense remains inconclusive.** Five characters sharing one million points gave mixed GPU wins (4/8 Vulkan, 5/8 DX12). Median paired savings of 49 and 116 µs fell within 314 and 303 µs of A/A variation respectively. The largest median contour slowdown was 8.7 µs there on Vulkan, also within 33.7 µs of variation. The 500-character Many layout improved on both APIs at both resolutions.
- **Resolve and tails.** At 1080p on DX12, resolve cost 0.26 µs more on Many and 0.91 µs more on Dense, above 0.15 and 0.13 µs of variation. Whole GPU medians still improved 35% and 26%. No workload had a slower paired median for whole GPU or serial time. The largest paired p95 increases were 512 µs GPU and 372 µs serial on DX12 4K Dense, within 788 and 592 µs of control variation. Its worst individual GPU pair was 679 µs slower at the median and 1,450 µs slower at p95. Keep the tails visible when comparing future changes.

**Timing protocol.** Remove both pilot and device overrides, then run the same five workloads on strategy A. Run Vulkan followed by DX12, then DX12 followed by Vulkan with `RWR_REVERSE_CONTOURS=1`. Each process verifies both paths, compares the reference with itself four times, then collects four balanced A/B pairs per 7B. Each trial uses 12 warm-ups, 36 serial frames and a separate 36-frame timestamp replay. Hash checks and pilot readbacks are outside the clocks. The serial measurement includes CPU work and waiting for the GPU. It does not predict presented FPS.

Within each pair calculate median and nearest-rank p95 per trial. Summarise each metric by the median across pairs. Compare signed B − A differences with the median absolute A/A difference. A positive value indicates a slowdown. Treat p95 as exploratory because a 36-frame trial uses the second slowest frame. Keep the original 7B controls and this study separate.

**Verification.** All 80 supervised processes completed both boundaries and recovered. Peak board growth across the series was 493 MiB at 1080p and 1,476 MiB at 4K. Logs under `target/subgroups/4bf7f1f/whole-view/` include the ten CPU preflights. The locked release suite passed 257 tests with 164 ignored. Formatting passed. Release Clippy retained the existing 45 warnings.

**Checkpoint E · Signed off.** Use nearest-first rings for Standard in standalone research. Keep early rejection for both grids and the close-up, and direct dispatch for the million-point layouts. Retain the portable fallback. Keep the original search and compact queue as experimental controls. The 4K Dense timings remain inconclusive on both backends, so keep one search strategy across the tested layouts. Production rendering, Enhanced glow and Classic remain unchanged.

## Review log

| Review | Evidence | Decision |
| --- | --- | --- |
| A · Capabilities | `01063a1` plus [Stage 1](#qualification-results--01063a1-plus-stage-1) · 106,372 lane reports across four supervised runs | Approved the 32-bit set and unchanged fallback. Defer Stage 2. Measure tile agreement first in Stage 3. |
| 3B.1 · Bounded replay | [Four caps](#3b1-results--bounded-grouping-replay) · 20 supervised runs | Test first-writer counting next. Compare cap 2 first among the bounded variants. |
| 3B.2 · First writer | [Count-only comparison](#3b2-results--first-writer-counting) · 80 matching images | Keep the opt-in path for comparison with caps 2–4. Leave scatter direct. |
| 3B.3 · Bounded counting | [Caps 1–4](#3b3-results--bounded-counting) · 320 image comparisons and 448 pages | Compare timings with direct counting before changing scatter. |
| 3B.4 · Count timings | [Two runs per backend and scene](#3b4-results--count-timings) · 4,032 matching hashes | Approved cap 2 for the standalone scatter trial. Retain direct writes as the default. |
| 3B.5 · Two-round scatter | [Paired timings](#3b5-results--two-round-scatter) · 224 verified pages · 58 supervised runs | Approved cap 2 for both passes in multi-actor research. Keep direct writes for close-ups and unsupported devices. |
| 3B.6a · Estimate | [Three forced paths](#3b6a-results--visible-point-count) · 40 comparisons | Use 32,768 visible points per page for the first implementation. |
| 3B.6c · Automatic selection | [31 comparisons](#3b6c-results--combined-selector) · 820 verified pages | Approved the combined selector experiment and secondary density check. |
| 3B.6d · Tile density | [Camera sweep and controls](#3b6d--secondary-tile-density-check) | Review four visible points per padded tile in the standalone harness. |
| 4A and 4B · Queue and scan | [20 supervised comparisons](#4a-and-4b-verification) · 2,920 matching hashes | Approved individual appends and wave block totals. Keep outline dispatch independent of binning choices. |
| 4C · Range fusion | [Six variants](#4c-results--range-fusion) · 36 final processes | Approved D for mixed rosters and C for close-ups. Retain split controls and the portable fallback. |
| 4C · Automatic selection | [38 supervised runs](#automatic-selection-with-fusion) · 4,128 matching hashes | Approved point-only at 32,768 visible points per page for fused research. Keep density-4 optional. |
| 4D · Adaptive grouped scatter | [54 supervised processes](#4d-results--fused-scatter) · 4,392 matching images | Approved adaptive scatter for 4E. Nearby crowds remain an exception. |
| 4E · Global offsets | [54 supervised processes](#4e-results--block-relative-offsets) · 4,392 matching images | Approved A for packed research. Keep the separate pass as control and investigate the DX12 partial-grid regression before wider adoption. |
| B · Projection and culling | [Stage 2](#stage-2--revisit-projection-and-culling) deferred at A | No trial or sign-off. Revisit if projection or wasted downstream work becomes significant. |
| 3A · Tile agreement | [Wave replay](#3a-results--actual-wave-membership) · 80 matching images | Pursue caps 1–4 in counting. Review timings before scatter. |
| C · Adoption | `1929017` plus [Stage 5](#stage-5-results--complete-strategies) · 70 supervised runs · [120 timing rows](../ref/plan_00038_strategy_review.csv) | Approved A for standalone packed research. Retain the portable fallback and investigate DX12 partial-grid shading before wider adoption. |
| 6B · Final jump | [Paired trials](../ref/plan_00038_jump_exchange.csv) on both backends | Approved direct reads. Defer wider jumps and test blur separately. |
| 6C · Blur | [Paired timings](../ref/plan_00038_blur_exchange.csv) and [parity](../ref/plan_00038_blur_parity.csv) | Approved direct reads on both axes. |
| D · Jump flood and blur | `ad40de3` plus [6D](#6d-results--cost-and-portability) · 48 supervised processes | Signed off. Retain direct reads for jump flooding and both blur axes. |
| E · Standard contours | `4bf7f1f` plus [7C](#7c-whole-view-results) · 80 supervised processes · 160 timing pairs | Approved nearest-first Standard with 7B dispatch for standalone research. Retain the portable fallback. No special case for 4K Dense. |

## Research handover

At `866a508`, [Checkpoint C](#checkpoint-c-recommendation) supplies the standalone binning strategy and [Checkpoint E](#7c-whole-view-results) supplies nearest-first Standard contours. Keep [direct reads](#6d-results--cost-and-portability) for jump flooding and blur. Production defaults remain unchanged. Continue with [Plan 25, tile measurements](plan_00025_compute_rasterisation.md#8d4a--measure-tile-costs). Recheck [DX12 partial-grid shading](plan_00025_compute_rasterisation.md#dx12-partial-grid-shading) after choosing the tile layout and before runtime adoption.

### Future wave experiments

These are hypotheses. Measure how often lanes can cooperate before adding instructions. Compare the complete frame against the best portable equivalent and retain a fallback.

| Opportunity | When to revisit and what to test |
| --- | --- |
| Depth and winner selection | [Plan 25, 8D.6b](plan_00025_compute_rasterisation.md#8d6b--test-wave-cooperation) covers conservative depth reductions, early-exit votes and combining competing writes to the same actor sample. Preserve depth and rank together. |
| Bone transforms and visibility | Reopen [Stage 2](#stage-2--revisit-projection-and-culling) if contiguous projection becomes expensive. Measure agreement on pose and bone before broadcasting a matrix. Compare whole-wave rejection with reserving a contiguous range for survivors, including remapping and stable ranks. |
| Uneven billboard sizes | If a few large footprints keep most lanes idle, share their pixel ranges across lanes. Compare with ordinary per-candidate traversal on mixed sizes and close-ups, including redistribution overhead. |
| Wider effects | Revisit jump flooding and blur separately if effect radii grow beyond 4 px. Measure the crossover against direct reads with the intended tap counts and coverage. |
| Other hardware | Repeat [qualification](#stage-1--qualify-the-shader-path) on other vendors and available widths, including 16 and 64 lanes. Both APIs ran 32 lanes on one RTX 5070 Ti. Check partial waves, operation support and the portable fallback before generalising. |
