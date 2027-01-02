# animatrwr — Multiple fading characters on High and Ultra

**Status** — [Checkpoint E](#checkpoint-e--default-adoption) approved · Ordered fades enabled by default on High and Ultra · 4× MSAA order-independent transparency (OIT) · Baseline `2bbd2ae`

**Handover** — [Production adoption](#stage-7--production-adoption) passed automated verification over `6531f48` and the user approved the interactive review. All planned stages are complete. Retain [Plan 41’s fallback](../plan_00041_smooth_gpu_indirect_and_model_fades.md#wider-automatic-range). [Deep-stack research](#future-research--deep-stacks) can wait.

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Qualify the existing two-ghost reference](#stage-1--qualify-the-existing-two-ghost-reference) | Complete · Checkpoint A approved |
| 2 | [Integrate the compositor](#stage-2--integrate-the-compositor) | Complete · 2C–D verified alongside Stage 3 |
| 3 | [Generalise the voxel provider](#stage-3--generalise-the-voxel-provider) | Complete · Checkpoint B approved |
| 4 | [Bound memory and replay deep stacks](#stage-4--bound-memory-and-replay-deep-stacks) | Complete · Checkpoint C approved |
| 5 | [Verify and adopt](#stage-5--verify-and-adopt) | Complete · Checkpoint D approved |
| 6 | [Address entry and overlap costs](#stage-6--address-entry-and-overlap-costs) | Complete · Checkpoint E approved |
| 7 | [Production adoption](#stage-7--production-adoption) | Complete · Interactive review approved |

## What we already have

[Plan 25 §9.4A–C](plan_00025_compute_rasterisation.md#94ac-results) demonstrated two independently fading characters, intersecting limbs, a moving transparent pane and camera reversal. At 256 × 256 on Vulkan and DX12, the 15 full-frame comparisons per backend were within one 8-bit channel step of the CPU reference. The tilted pane had separate analytical probes. The experiment used two full-view reservations, half-opacity surfaces and Standard outlines.

The [retained fixture](../../../crates/bevy_voxel_anim/src/render/raster/tests/ghosts.rs) prepares two independent Standard surfaces. Its [provider](../../../crates/bevy_msaa_oit/src/experimental.rs) has two ways to present them.

| Scene | Existing implementation | Production work |
| --- | --- | --- |
| Fading characters alone | The provider’s standalone callback orders and blends the pair. | Extend the voxel-only resolve beyond two inputs without paying for mesh capture. |
| Fading characters and participating meshes | The mixed resolver interleaves voxel winners and captured mesh fragments at each MSAA sample. | Supply the same variable set of surfaces and preserve [Plan 37’s mesh limits](../../../crates/bevy_msaa_oit/README.md#what-works). |

By default [High](../../../crates/bevy_animated_pointclouds/src/render/indirect/standard.rs) rejects a second private draw. [Ultra](../../../crates/bevy_animated_pointclouds/src/render/raster.rs) reserves one optional private pass. Both can fall back to [ordinary rendering](../../../crates/bevy_animated_pointclouds/src/render/surface.rs) even if the silhouettes never touch. Sorting whole actors by distance can reverse the correct order on part of an intersection.

**Goal** — Remove actor count as a reason for fallback. Follow the [surface opacity contract](../../../crates/bevy_voxel_anim/docs/render-architecture.md#surface-opacity-contract). Select each character’s nearest surface, including outline-only coverage, independently at each sample. Apply opacity once, order against other surfaces and participating fragments, then blend premultiplied linear colour before MSAA resolve. Two half-opacity characters over an opaque wall contribute 50% front, 25% rear and 25% wall.

## Stage 1 — Qualify the existing two-ghost reference

- [x] Run [`verify_bevy_ghosts`](../../../crates/bevy_voxel_anim/src/render/raster/tests/ghosts/check.rs) alongside the hardware [`native_winners`](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit.rs) and [`intersections`](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit/live.rs) controls on Vulkan and DX12. Trace standalone and mixed routing separately. Check moving glass, opaque occlusion, coincident depths, crossing limbs and camera reversal against the CPU blend and analytical probes.
- [x] Compare approved hashes first. Preserve [Plan 42’s unresolved historical discrepancy](plan_00042_renderer_research_cleanup.md#stage-3u--sparse-surface-controls) separately. Twelve older two-character captures differed from `b197176` before cleanup. Keep those references alongside the later passing controls.
- [x] Reproduce the [mixed camera test](../../../src/plugins/viewer/tests/offscreen/colour/raster/sweep.rs) on High and Ultra. Place the snowman and panda 65 units apart at 115° vertical field of view. Move from the midpoint to X +6 at Z +10 and back. Compare automatic 20–40 and 15–30 with fixed 15–30 and disabled fading. Record admission, opacity, fallback and recovery.
- [x] Inventory the adapter’s fixed pair assumptions, shader bindings, view ownership, allocation lifetime and error paths. Record which checks use a full-frame CPU reference and which independently verify the winning geometry.

**Checkpoint A** — Confirm the reference and agree on the smallest provider interface to promote. Review any unexplained mismatches before changing the viewer.

### Stage 1 evidence · `2bbd2ae`

**Reference checks.** Untimed release runs on the RTX 5070 Ti, driver 617.42, 4× MSAA, linear HDR. Results below are per backend unless stated otherwise. The historical comparisons use [Plan 42 Stage 5](plan_00042_renderer_research_cleanup.md#stage-5-results) logs from `target/renderer-cleanup/c4c7e11/runs/`.

| Check | Vulkan and DX12 outcome | Scope of the evidence |
| --- | --- | --- |
| Sparse surfaces and controls | All 40 captures across both backends matched the approved `9d93870` manifest, declared settings and input hashes. | Includes packed samples and resolved colours. Against the older `b197176` hashes, 12/12 single-character cases matched and 0/12 two-character cases matched. Leave that separate historical discrepancy open. |
| Compute pair · `ghosts` | All 15 full-frame comparisons passed within one 8-bit channel step. All 31 logged comparison records matched Plan 42. | The CPU reads both GPU winner pages. It independently checks ordering, opacity and blending, including ink. It cannot prove that each page chose the right voxel. |
| Crossing pane · `oit-wall` | All 12 RGBA8 probes exactly matched the compute pair, covering three positions, both camera directions and opaque or blended glass. | The compute test predicts the colours from the arm geometry. The hardware reference intersects the camera ray with the pane at each sample using captured cloud winners. This is not a full-frame comparison of tilted glass. |
| Hardware winners · `oit-native` | Both APIs matched the pinned BLAKE3 image hash `a1969f546e17edbff89f2583d513b710e12142c725979a77fe102589a80c8469`. | Includes outlines, instanced versus ordinary capture, interleaved depths, empty mesh bins, switching routes, overflow and recovery. |

The compute fixture checked three standalone frames (opposite views and a tie), eight mixed frames with moving glass or arms and four mixed character frames. Mixed images also matched the unrestricted dispatch. In the first cowboy/agent frame, 10,847 samples had one character nearer and 10,023 had the other nearer, with 615 ties. A single actor order fails within this frame.

The hardware reference logged the two cloud ordinals in reverse relative to Plan 42 on both APIs. Exchanging `Cloud(0)` and `Cloud(1)` in the comparison accounted for **all 48 lane records per backend**. Colours, depths and probe pixels were unchanged. [The reference](../../../crates/bevy_voxel_anim/src/render/surface/tests/transparency.rs) enumerates region slots. Do not use those transient indices to break equal-depth ties in production. This observation does not explain the older sparse hash difference.

### Provider inventory

| Boundary | Existing behaviour | Implication for Stage 2 |
| --- | --- | --- |
| [Registration](../../../crates/bevy_msaa_oit/src/experimental.rs) | One `ProviderView` per render view. The provider type supplies its shader, binding limits, mixed gather and standalone callback. The compositor owns group 0 and three storage bindings. | One provider can represent many actors. Register per view, never per actor. Keep the shader and layout stable and the data view-local. |
| [Compute pair](../../../crates/bevy_voxel_anim/src/render/raster/tests/ghosts.rs) | Two `CameraPass` allocations, each with its own point and pose buffers. Both rasterise after opaque rendering. The provider bounds are the union of projected rectangles padded for ink. | Reuse existing production geometry and poses. Keep the two full-view buffers as a small correctness reference only. |
| [Pair shader](../../../crates/bevy_voxel_anim/src/render/raster/tests/ghosts/provider.wgsl) | Group 1 bindings 0 and 1 read 8-byte depth and packed-colour winners in 8 × 8 tiles. The cursor visits exactly two surfaces before mesh fragments. Uniform opacity is fixed at 0.5. | Replace pair indices, hard-coded mesh offset and opacity with stable descriptors. Preserve per-lane opaque depth rejection and identical ties on both routes. |
| [Hardware adapter](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit.rs) | Already gathers a variable list of draws once per attempt, with per-draw fades, pooled scratch and a lazy standalone output. Mixed group 1 uses five storage buffers through binding 13. The fixture assumes one route and one point page. | Reuse its list and gather design. Check page boundaries and device limits before taking ownership. Move frame state off the global test route. |
| [Compositor routing](../../../crates/bevy_msaa_oit/src/render.rs) | Retains output for consecutive mixed frames at matching size. Releases unused outputs. With no participating mesh, only standalone runs. Recoverable preparation errors can leave ordinary meshes plus separately blended clouds. Missing providers or invalid attachments can skip the overlay. Pool overflow suppresses the participant overlay. | Decide fallback before excluding actors. Report failed frames and verify recovery. Delayed diagnostics cannot establish success for the current frame. |

### Viewer fallback and recovery

The extended [mixed camera test](../../../src/plugins/viewer/tests/offscreen/colour/raster/sweep.rs) ran 24 stops per profile and API on the same warmed camera. A temporary trace after the distance calculation in [surface extraction](../../../crates/bevy_animated_pointclouds/src/render/surface.rs) recorded both actors’ factors before routing. All four release runs agreed. These are extracted opacity values and submission reports, not pixel measurements. The trace was removed. The test retains the three camera policies and route assertions.

| Policy | Midpoint · snowman / panda | X +6 · snowman / panda | Route at +6 → return |
| --- | --- | --- | --- |
| Automatic reach | 78.423% / 100% | 99.963% / 96.534% | Two compute-direct draws → native with one partial |
| Fixed 15–30 | 100% / 100% | 100% / 96.534% | Native with one partial → native opaque |
| Disabled | Both opaque | Both opaque | Native opaque throughout |

Both actors remained admitted. At X +6, their axes were 39.778 and 28.324 units away. Even a nearly opaque snowman triggers the second-partial rule. High lost Standard and compaction with no draw error. Ultra reported `Subject`, zero composed actors and two billboards. Both recovered at the midpoint without rebuilding the camera. Preserve the actual fade curve when removing this restriction.

**Build qualification.** The default debug viewer passed Vulkan High and Ultra and DX12 High. DX12 Ultra reported `Device` before reaching the test and the supervisor recovered. The [device gate](../../../crates/bevy_animated_pointclouds/src/render/raster.rs) checks multiple features and limits, so this report alone cannot identify the missing capability. Rebuilt with static DXC and repeated all four combinations in release. All 96 stops passed. Use this configuration for the matched matrix.

### Reproduction

Use the [GPU supervisor](../../skills/benchmark-lab-bench/SKILL.md) with the installed vanilla `RWR_DIR`, `RWR_CAMERA_HDR=1`, and process-local [ATL setup](plan_00025_compute_rasterisation.md) where needed. Build each suite separately.

```powershell
cargo test --locked -p bevy_voxel_anim --lib --release --features bevy/statically-linked-dxc --no-run
cargo test --locked -p animatrwr --lib --release --features static-dxc --no-run
python -B tools/gpu-benchmark/supervise.py --case $case --backend $api --output $freshDir --peak-mib 4864 --resize-mib 1024 --reserve-mib 2048 --deadline 300 -- $testExe --ignored --exact --nocapture --test-threads=1 $fullTestName
```

Use `--list --ignored` on each executable to find the full names. Run each case separately on Vulkan and DX12. Local logs are under `target/gpu-benchmark/47-1-2bbd2ae/` for renderer and debug viewer checks and `47-1-2bbd2ae-release/` for the release viewer. All 22 release processes passed and recovered. Peak sampled board growth was 477 MiB. No performance claim.

- First run `sparse_surfaces_match_hardware` with `single,256,256,8` and `overlap,513,387,8`. Run `surface_controls` with `single,odd,MODE,check` for region, compacted-region, masked and compacted-masked. Use `API/FILTER/CASE` directories with commas replaced by hyphens in the directory name only.
- Compare with `experiments/renderer-cleanup/9d93870/baseline.json` using the [capture helper](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures), `experiments/plan47/2bbd2ae/sparse-settings.json` and vanilla `clips=soldier_animations.xml` and `cowboy=soldier_cowboy_pink.xml` inputs. The initial bytes-only check omitted the inputs. Use `sparse-verified.json` for the complete comparison. Check older per-pass hashes separately under `experiments/gpu-benchmark/parity-small-b197176/`.
- Run `verify_bevy_ghosts` as `ghosts`, `native_winners` as `oit-native` and `intersections` as `oit-wall`. For `mixed_model_fade`, set `RWR_VIEW_PROFILE` to `high` or `ultra` with case `camera-high` or `camera-ultra`.

After removing the temporary trace, the locked viewer, CLI and renderer suites passed 564 tests with 178 ignored by default. Both supervised Vulkan debug camera cases passed again under `target/gpu-benchmark/47-1-2bbd2ae-clean/`. Formatting passed. Viewer Clippy reported existing warnings and none in the changed sweep.

### Checkpoint A recommendation

Keep the existing `FragmentProvider` and `ProviderView` boundary private to this workspace. Start with a viewer opt-in for two actors, using one voxel provider per view and the existing standalone and mixed callbacks. Let the voxel renderer own actor identity, opacity, coverage and winner buffers. Let the compositor own mesh capture, ordering and replay. Keep the test pair independent as the reference. Verify stable ties under reordered inputs before generalising the adapter. Defer public API changes and the wider rollout until the integration checks pass.

## Stage 2 — Integrate the compositor

- [x] **2A** — Move `bevy_msaa_oit` into production dependencies and register `MsaaOitPlugin` once in the viewer. Keep the compositor independent of voxel types. Keep standalone voxel consumers functional without requiring the host to install the plugin.
- [x] **2B** — Use the existing [fragment provider interface](plan_00037_unified_transparency.md#5e-results) to connect one voxel provider per eligible view. Start with the verified pair behind an explicit trial selection. Keep CPU readbacks and test fixtures out of the frame loop.
- [x] **2C** — Check HDR colour, sampleable opaque depth, 4× MSAA, storage bindings, pipeline readiness and memory before taking ownership. Submit a complete view through exactly one route. Preserve ordinary rendering on rejection and report the reason. Check that removing a participant or camera releases its state.
- [x] **2D** — Verify standalone and mixed callbacks are mutually exclusive. Only opted-in meshes share OIT ordering. Keep non-participants on Bevy’s ordinary path and avoid duplicate draws.

### 2A — Viewer registration · `b8bd840`

[ViewerPlugin](../../../src/plugins/viewer/mod.rs) installs `MsaaOitPlugin` for both interactive and offscreen viewers unless the host already installed it. The [voxel crate](../../../crates/bevy_voxel_anim/Cargo.toml) can use the provider interface in production without installing the plugin itself. Photographrwr keeps its existing host. No camera requests OIT and no mesh participates by default.

- `cargo check --workspace --all-targets --locked` and `cargo fmt --all --check` passed. `cargo test --workspace --locked` passed 712 tests with 189 ignored. [Registration checks](../../../src/plugins/viewer/tests.rs) cover standalone playback, a host with OIT installed and default camera opt-out across grid switches. Cargo warned that the voxel crate only consumes the new dependency in tests until 2B connects the provider.
- Repeated the Stage 1 supervised `mixed_model_fade` checks with the debug workspace test executable on Vulkan High and Ultra. All 48 stops passed, including the two-draw fallback at X +6 and return to native rendering. Both processes recovered with no stop reason. Peak sampled board growth was 477 MiB. Logs are under `target/gpu-benchmark/47-2a-d948290/vulkan/`. DX12 and live viewer checks were deferred to provider integration.
- Both strict Clippy commands in the [verification matrix](../../../README.md#rust-and-clippy-checks) failed on existing findings in `hollowrwr`, `rwr_data`, `bevy_rwr_assets` and `rwr_catalog`. Focused `cargo clippy --locked -p bevy_msaa_oit -p bevy_voxel_anim -p animatrwr --lib --bins --tests --no-deps` completed with existing viewer and CLI warnings. None pointed at changed lines.

### 2B — Ultra pair trial

Working tree over `b8bd840`. The hidden session flag `--oit-pair` requires the Ultra viewer. It leaves timed benchmarks, F12, Photographrwr and saved preferences alone. To review, enter LAB BENCH with X and cross between the snowman and panda. The second command is the original control.

```powershell
cargo dev -- view soldier_snowman -a running --graphics ultra --oit-pair
cargo dev -- view soldier_snowman -a running --graphics ultra
```

The pair provider at `0c0afa1` runs only for two visible partial actors on an eligible full-target camera. Each actor uses its own Standard pass with shared point and pose inputs. The pair shader reads both independent winner pages and the actual fade uniforms. At each sample it rejects occluded winners, applies opacity once and orders by reverse depth with main-entity rank breaking ties. No extra winner copy, CPU readback or test fixture enters the live path. Without participating meshes the pair blends directly. With participating meshes it feeds the same keys into mixed ordering.

**Scope.** Zero and one partial actor retain existing presentation. Three or more partial actors and two simultaneously glowing partial actors still fall back. The viewer has one selected actor. High reuses one attachment set and needs a separate retention step in Stage 3. For 2C check first-use pipeline creation, resource pressure, lost or rejected attachments, camera removal and provider transitions. A submission count alone cannot prove successful mixed presentation after a late rejection.

**Verification.** `cargo test --workspace --locked` passed 714 tests with 191 ignored by default. Strict renderer Clippy passed. The [supervised sweep](../../../src/plugins/viewer/tests/offscreen/colour/raster/sweep.rs) uses the Stage 1 setup with `RWR_VIEW_PROFILE=ultra`. Run `oit_pair_fade` and `oit_pair_overlap` separately, giving the latter a fresh `RWR_CAMERA_OUTPUT`. Repeat `mixed_model_fade` on both High and Ultra as controls.

Vulkan debug passed all four runs under `target/gpu-benchmark/47-2b-b8bd840/vulkan/`. At X +6 the trial reported two partial actors composed and zero billboards. Both controls retained two ordinary draws. All 24 stops per sweep passed. The overlapping cowboy and panda used a fixed 0–200 range. With 25.82% front opacity, 16,641 interior pixels matched the linear blend of the opaque front and faded rear controls within 0.015 per channel. A 50% red pane passed the centre probe. Removing it restored the full frame byte for byte. All processes recovered, with at most 486 MiB sampled growth. These checks cover routing and selected pixels. They do not independently prove every sample winner or measure performance.

**Release cross-check.** Repeated all four cases per API with the Stage 1 static-DXC release command and supervisor budget (4,864 MiB peak, 1,024 MiB resize, 2,048 MiB reserve). All eight processes passed both boundaries and recovered. Peak sampled growth was 486 MiB on Vulkan and 442 MiB on DX12. See `target/gpu-benchmark/47-2b-b8bd840-release/{vulkan,dx12}/`. Both backends reproduced the route counts, 16,641 overlap checks and exact restoration within each API.

For 2D, keep the cross-backend difference visible. Comparing all 800 × 600 RGBA8 pixels in `ultra-oit_pair_overlap/captures/`, front and rear controls matched exactly. Four pixels differed in the pair and 7,259 with glass. Every difference was one 8-bit RGB step lower on DX12. Alpha matched. The cause remains unverified. Keep separate backend hashes when comparing future runs.

Formatting and the locked all-target workspace check passed. Focused viewer Clippy returned to its 2A warning counts. The workspace-wide strict failures recorded in 2A remain out of scope. Interactive review is pending.

### 2C and 2D · verified with Stage 3

[Camera validation](../../../crates/bevy_msaa_oit/src/lib.rs) filters invalid requests before extraction. The [mesh phase](../../../crates/bevy_msaa_oit/src/render.rs) checks the actual attachments and claims participating draws only after preparing a complete route. The voxel side checks full-target HDR, 4× MSAA, sampleable depth, provider limits, projected storage, actor membership and producer readiness. A failed voxel producer leaves the mixed callback an empty descriptor instead of stale winners. [Ultra](../../../crates/bevy_animated_pointclouds/src/render/raster.rs) reports the admission issue. [High](../../../crates/bevy_animated_pointclouds/src/render/indirect/standard.rs) retains its ordinary fallback and the trial logs admission failures.

The [regression](../../../crates/bevy_voxel_anim/src/render/raster/fades/tests.rs) forces an invalid one-byte mesh pool. Both actors return to ordinary draws and restoring the request restores the image. The unmarked pane contributes 50% red once. Marking it switches to shared ordering. Removing it from a one-fade view releases the provider. Despawning the camera releases its pages. These checks do not simulate device loss, a late attachment change or exhaustion during fragment capture. Retain the existing mixed failure diagnostics and exercise pressure and recovery in Stage 4.

## Stage 3 — Generalise the voxel provider

- [x] Replace the fixed pair with a per-view list of visible partial actors. Give each a stable identity, independent opacity, projected bounds and surface location, including repeated instances of one model. Keep opaque depth, hidden actors and High’s occluder list consistent.
- [x] Feed the same provider from High’s hardware depth and owner attachments and Ultra’s compute winners. Retain each actor’s winners before reusing scratch. Preserve Standard ink, depth rejection and selection glow. The two-owner glow policy must never truncate transparency.
- [x] Extend standalone traversal and mixed gathering together. Compare zero, one, two, three and deeper stacks, unequal opacities, reversed spawn order, exact ties and intersections that change order within one pixel. Check continuity as actors enter and leave the partial set.
- [x] Keep the existing zero- and one-fade paths when no participating mesh needs shared ordering. Route even one fading character through mixed ordering when required. Keep the count-based production fallback until the replacement qualifies.

### Stage 3 implementation · working tree over `0c0afa1`

The hidden viewer switch is now `--oit-fades`. The original `--oit-pair` spelling remains an alias. Neither changes stored settings. Without the switch, two partial actors still select the ordinary fallback.

```powershell
cargo dev -- view soldier_snowman -a running --graphics high --oit-fades
cargo dev -- view soldier_snowman -a running --graphics ultra --oit-fades
```

The [provider](../../../crates/bevy_animated_pointclouds/src/render/raster/fades.rs) orders visible partial draws by main entity. Each descriptor records padded projected bounds, opacity and an offset into a shared buffer of 8-byte Standard winners. Stage 3 retained whole 8-pixel tile rows in one GPU copy per character. Stage 4 narrows the saved rows. Both producers finish a character’s glow field before moving to the next one. The two selected glow owners have independent coverage masks and do not limit the list of fades.

The [shader](../../../crates/bevy_animated_pointclouds/src/render/raster/fades.wgsl) orders each of four samples independently. Standalone presentation uses a pair shortcut or repeated selection. Mixed presentation feeds the same keys to mesh sorting and replay. One actor joins mixed ordering only for visible participating geometry. No provider is needed for zero fades. Hardware attachments remain reusable on High. Ultra still reserves independent passes and charges the saved winners against its budget. Exact-size buffers and full-width strips can be expensive as coverage changes. Measure that in Stage 4.

**Viewer comparison.** With the Stage 1 static-DXC commands and budgets, run `oit_pair_fade`, `oit_pair_overlap` and the unchanged `mixed_model_fade` control with each profile and API. All 12 processes passed and recovered. Peak sampled board growth was 495 MiB on Vulkan and 441 MiB on DX12. At X +6 High retained Standard and Ultra composed both actors. Both controls fell back. Each overlap checked 16,641 foreground interiors at 25.82% opacity. All 20 RGBA8 captures matched the corresponding Stage 2B Ultra SHA-256 on the same backend, including glass and restoration. Keep the existing cross-backend rounding observation. Logs and captures are under `target/gpu-benchmark/47-3-0c0afa1-release/`.

**Independent composition check.** Run `render::raster::fades::tests::verify_fade_stack` from the Stage 1 renderer test binary with each API and profile. The [fixture](../../../crates/bevy_voxel_anim/src/render/raster/fades/tests.rs) reads the saved Standard winners only in tests. It sorts each of the four samples on the CPU, blends linear colours with each actor’s own opacity and the analytical glass plane, then compares the resolved 256 × 256 frame. This verifies ordering and blending given the saved winners. The earlier single-actor and two-ghost controls remain the check on producer behaviour.

- All four final runs in `target/gpu-benchmark/47-3-0c0afa1-ties/` recovered. Across 48 full-frame comparisons the largest difference was one 8-bit channel step. The crossing pair reversed front actor within 516 individual pixels. Reversing spawn order passed the same CPU ordering rule. Tests include three coincident winners with different colours, nine overlapping actors with and without glass, and one fading actor with glass.
- Two glow owners changed the three-actor image without losing the third actor’s descriptor. Removing both glows restored the clean frame byte for byte. Compare glow appearance interactively. The CPU reference excludes the halo itself.
- `cargo test --workspace --locked` passed 715 tests with 192 ignored by default. The last additions to the ignored GPU fixture ran separately as above. Formatting, all-target workspace check and strict Clippy for both rendering crates passed. Viewer Clippy retained existing warnings. The viewer runs used the offscreen host. A CLI startup regression test also checks the trial resource on High and Ultra, with and without the flag. No timings yet.

**Interactive review.** The user confirmed LAB BENCH works but could not confirm simultaneous fades in the ordinary grid. [Grid centres](../../../src/plugins/viewer/stress_test.rs) are 65 units apart. Two centred [default fade ranges](../../../crates/bevy_voxel_anim/src/proximity.rs) reach only 30 units each, leaving a 5-unit gap. Automatic reach can extend the outer distance to 40 units. The supervised snowman and panda crossing confirmed two partial actors at X +6.

**Checkpoint B** — Review High and Ultra against the same per-sample reference. Confirm both routes preserve the rear character and never reveal a character’s own interior.

## Stage 4 — Bound memory and replay deep stacks

- [x] Measure surface storage, compositor output and fragment scratch separately. Avoid a full viewport allocation per character. Start with [sparse independent winners](plan_00035_surface_storage.md). Compare [regeneration on demand](plan_00025_compute_rasterisation.md#94f4-results) if storage dominates.
- [x] Restrict work to occupied tiles. Consider grouping disjoint coverage only with conservative bounds including ink and glow. Require proof of depth separation before using a whole-actor order.
- [x] Reuse [exact replay](plan_00037_unified_transparency.md#deep-mesh-stacks) for deeper stacks. Extend [`native_stack`](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit/limits.rs) to test below, at and above the eight-key window with ties and interleaved mesh fragments. Distinguish sort capacity from capture pool exhaustion. Retry bounded batches or reject the complete result on resource failure. Never silently truncate layers.
- [x] Exercise sparse and dense crowds, repeated zoom, two cameras, resizing and forced pressure. Measure peak and retained memory, replay count, recovery and the cost of extra passes.

### Storage and replay trial · `14aa727` plus changes

Both producers preserve four independent 8-byte depth and colour winners per pixel in [8 × 8 tiles](../../../crates/bevy_animated_pointclouds/src/render/raster/fades.rs). Copy only the tile rectangle for each padded projection. The previous layout saved the full viewport width. A full-width rectangle still needs one copy. Narrow rectangles use one copy per tile row. Each actor adds a 24-byte descriptor and each view has one 24-byte empty descriptor for failed publication. Admission includes old and replacement buffers. High limits the pool to one storage binding and Ultra charges it against the aggregate raster budget as well. The effective device buffer limit still applies to every allocation.

High reuses two 4× R32Uint attachments, one 4× Depth32Float attachment and the filtered output. For two or more partial actors Ultra now reuses the depth snapshot and raw and filtered planes in command order. Each pass finishes its glow work and saves its winners or presents its opaque result before those planes change. Keep uploads, tile lists and capacity feedback separate. Each camera owns its own scratch. Camera attachments count once per view.

The standalone pass scissors disjoint bands of the union. Mixed CPU bins include the individual rectangles and all mesh tiles. Bounds include 10 px of ink padding and fall back to full coverage at the camera plane. Glow has independent padded fields. These are conservative screen bounds, so holes inside a rectangle still cost work. Producer passes still visit the viewport. No whole-actor depth order or shared winner identity is assumed.

**Replay.** Keep the pair shortcut. With three or more actors the standalone fragment shader uses the [same eight-key sort and grouped replay](../../../crates/bevy_msaa_oit/src/mesh.wgsl) as the mixed compute resolve. At the ninth key, rescan the original winners in groups of eight, advancing past the last depth and stable rank. The ninth key costs two complete scans after detection. Opacity is applied once per actor per sample.

The independent `native_stack` fixture uses cases `oit-stack-7`, `oit-stack-8`, `oit-stack-9` and the original `oit-stack` for 33 contributors, including one front pane. All four matched across APIs, including the original 32-cloud BLAKE3 digest. The [integrated fixture](../../../crates/bevy_voxel_anim/src/render/raster/fades/tests.rs) puts the pane through the actors, checks individual sample ordering and counts replay-eligible samples from the saved winners. These counts come from the CPU reference, with no GPU counters in the hot path.

**Memory.** Nine paused instances of the running pink cowboy, 256 × 256 and 4× MSAA. Count logical buffer payloads separately from driver allocations. The [capacity fixture](../../../crates/bevy_voxel_anim/src/render/raster/fades/tests/capacity.rs) checks the live page buffers and [Ultra inventory](../../../crates/bevy_voxel_anim/src/render/raster/audit.rs). The High and mixed scratch figures below follow the allocation descriptors.

| Allocation | Payload and lifetime |
| --- | --- |
| Winners and descriptors on either path | 8.16 MiB coincident at Z 100, 2.13 MiB in a 3 × 3 grid at Z 225 and 2.52 MiB at Z 180. Peak page charge during replacement was 10.29 MiB. Nine full planes would take 18 MiB. |
| [High producer](../../../crates/bevy_animated_pointclouds/src/render/indirect/standard/filter.rs) | 3 MiB of attachments plus 2 MiB of output per live view, excluding small uniforms and paint. |
| Ultra producer | 10.13 MiB including pass data, excluding 4.25 MiB of camera attachments and 164 KiB of shared inputs. Sharing three planes removes 8 × 5 MiB from the previous calculated 50.13 MiB scratch for this scene. |
| [Mixed output and mesh scratch](../../../crates/bevy_msaa_oit/src/gpu.rs) | One 2 MiB output plus an 8-byte status slot. Default fragment nodes take 256 KiB. The single-tile path needs 5,128 bytes for heads and control data, plus 3 KiB of origins for 256 tiles, geometry and 4 bytes of status readback. Standalone needs none of these. |

Two Ultra cameras held 4.74 MiB of pages. Resizing the second from 384 × 256 to 512 × 384 charged 9.66 MiB including replacements and settled at 7.06 MiB with 30.48 MiB of raster scratch. The first image stayed identical. High has one live indirect remap. Two live High cameras use ordinary draws together and skip page reservations. Both routes restored the original image and 2.13 MiB of pages when the second camera closed. Removing the final camera released the page charge. A forced Ultra budget below the page cost rejected the view and restoring the budget reproduced the image.

Stored winners can dominate High's incremental cost near the camera. [The matched regeneration trial](plan_00025_compute_rasterisation.md#94f4-results) found repeated reconstruction expensive for deep overlap. Nine clouds with 26 panes cost an extra 2.40 ms on Vulkan and 5.51 ms on DX12. Keep stored winners here. Revisit reconstruction only if the Stage 5 high-resolution evidence justifies the extra traversal. No new regeneration timings in this stage.

### Stage 4 results

All 76 comparisons against CPU sample sorting passed on Vulkan and DX12, High and Ultra. The largest error was one 8-bit channel step. For eight tied and overlapping actors with glass, the pane lay between actor depths in 4,260 samples. Replay was required in 16,900 samples for eight actors plus glass or nine actors alone, and 25,619 for nine plus glass. At eight total contributors or fewer there was no replay.

A separate pressure check put two full panes in a valid 32 KiB pool. Both producers reported `Overflow` and the entire overlay was absent on the black background. Removing the extra pane and restoring the 256 KiB pool reproduced the preceding nine-actor mixed frame byte for byte. This differs from an invalid one-byte request, which fails before ownership changes. Keep the rejection visible to callers. A production retry would need to split capture work without discarding the rest of the view.

**Reproduce** using the [Stage 1 commands](#reproduction) and static DXC, one release process per API and case. The 32-cloud control and the three shorter `native_stack` cases are in `target/gpu-benchmark/47-4-14aa727-native/`. The extra pilot cases are separate. For `47-4-14aa727-qualified/`, set `RWR_VIEW_PROFILE` to `high` or `ultra` and prefix each case with the profile and a hyphen. Run `verify_fade_stack` and `verify_capacity` under their own names. Run `measure_passes` as `dense-1`, `dense-2`, `dense-8` and `dense-9`. The final number selects the number of paused overlapping actors.

**Serial timings.** RTX 5070 Ti, driver 617.42. All actors share one 256 × 256 pixel offscreen camera target with four MSAA samples per pixel. This small workload isolates the cost of adding passes. Repeat the qualified timing cases in reverse order under `47-4-14aa727-reverse/`. Each process warmed up for 20 updates after readiness and timed 61 completed updates without screenshots. Cells show the mean of two run medians / mean of two p95s in ms. The last column shows the largest difference between repeated medians for any one count. These are end-to-end frame times for different actor counts.

| Profile and API | 1 actor | 2 actors | 8 actors | 9 actors | Repeat spread |
| --- | ---: | ---: | ---: | ---: | ---: |
| High Vulkan | 0.81 / 1.18 | 0.98 / 1.34 | 1.55 / 2.02 | 1.61 / 2.05 | 0.09 |
| High DX12 | 1.02 / 1.42 | 1.15 / 1.57 | 1.67 / 2.15 | 1.88 / 2.41 | 0.15 |
| Ultra Vulkan | 0.90 / 1.25 | 1.17 / 1.50 | 2.26 / 2.76 | 2.45 / 2.97 | 0.05 |
| Ultra DX12 | 1.15 / 1.53 | 1.40 / 1.92 | 2.78 / 3.60 | 2.88 / 3.63 | 0.26 |

The second actor added 0.13–0.17 ms on High and 0.26 ms on Ultra. Nine actors add another producer pass over eight and also trigger replay. The DX12 Ultra difference changed direction between runs. Avoid attributing this delta to replay alone or extrapolating to full resolution.

**Verification.** Repeat the Stage 3 viewer overlap, trial sweep and ordinary control under `47-4-14aa727-viewer/`. All 20 RGBA8 SHA-256 values matched their Stage 3 equivalents. All 60 supervised reference, capacity, correctness, timing and viewer processes plus three preliminary pilots passed both boundaries and recovered by process. Peak sampled board growth was 494 MiB on Vulkan and 443 MiB on DX12 using the Stage 1 supervisor limits.

`cargo fmt --all --check`, `cargo check --workspace --all-targets --locked` and strict Clippy for the two rendering crates with `--lib --tests --no-deps` passed. `cargo test --workspace --locked` passed 716 tests with 194 ignored by default. The supervised cases above ran separately. Strict workspace Clippy still reports existing assertion and lint expectation issues in `hollowrwr`, `rwr_data` and `bevy_rwr_assets`. The separate no-default-features Clippy check for `rwr_catalog` reports assertion and Option simplification issues. No interactive review or Stage 5 qualification yet.

**Recommendation.** Keep the device binding limits, existing Ultra budget and 256 KiB mesh pool for Stage 5. Retain independent rectangles, per-view scratch reuse, exact eight-key replay and whole-overlay rejection on overflow. Test peak old-plus-new page demand when zooming at 4K before changing the defaults. A full 4K rectangle alone is about 253 MiB. Keep the existing two-live-High-camera fallback explicit.

**Checkpoint C** — Agree on memory limits, deep-stack handling and recovery. Keep actor count independent of scratch capacity.

## Stage 5 — Verify and adopt

- [x] Use [supervised comparisons](../../skills/benchmark-lab-bench/SKILL.md) on Vulkan and DX12 at 1080p and 4K. Compare zero, one, two and many partial actors against the current viewer. Separate cold entry from steady-state median and p95. Verify that ordinary scenes avoid extra OIT allocations and dispatches.
- [x] Review moving LAB BENCH overlaps, automatic and explicit fades, glow, settings changes and camera reversal. Check High visibility telemetry, Ultra admission, F12 and Photographrwr isolation. Leave GPU-built indirect dithering in Plan 41.
- [x] Replace count-based fallback assertions with native overlap and recovery checks after parity passes. Retain forced-failure controls and the two-ghost oracle. Update the renderer architecture, supported mesh scope and crate documentation.

### Stage 5 method

Use the Stage 1 release builds, static DXC, supervisor and vanilla package. Run [`raster::fades::cost`](../../../src/plugins/viewer/tests/offscreen/colour/raster/fades.rs) under `plugins::viewer::tests::offscreen::colour` once per process. Set `RWR_VIEW_PROFILE` to match the first field of `--case <high|ultra>-<1080|2160>-<control|trial>-<0|1|2|9>`. Read the timing line as case, entry, median, p95 in ms, then allocated bytes before entry, after the first update and at steady state.

The offscreen LAB BENCH host keeps ten visible actors at 0.2 s of `running`, including the cowboy and panda. Vary only the explicit fade range for each count. One actor always stays opaque. Measure the first update after range change separately on a warm opaque camera. This includes any initial setup in that update and excludes application startup. Allow 30 more updates, then check the submitted path and frame number on all 121 synchronised updates. No screenshots or readbacks in the timed interval. At two and nine fades the control uses ordinary rendering and loses Standard. The added time buys different output.

Run `fades::zoom` separately with 6,144 MiB peak, 2,048 MiB replacement overlap and 2,048 MiB reserve. One full 4K rectangle costs 253.125 MiB. Nine can request about 2,278 MiB before descriptors, old pages, producer buffers and the camera. Move the foreground from 100 to 80 units and back, then bring all nine to 10 units to force rejection. Return to the original positions and disable proximity. Keep selection glow on and check High’s F7 reading against the opaque actor alone.

### Stage 5 timings

Release over `76fbedc` on the RTX 5070 Ti. Each cell below is one process with a fixed workload. See `target/gpu-benchmark/47-5-76fbedc-ab/` for the control-first series. These serial wall times include the viewer and GPU wait. They do not predict interactive FPS. Treat small differences between single runs as inconclusive.

**Steady trial** · median / p95 in ms

| Viewer | 0 partial | 1 partial | 2 partial | 9 partial |
| --- | ---: | ---: | ---: | ---: |
| High Vulkan 1080p | 4.17 / 4.77 | 3.95 / 4.60 | 4.65 / 5.28 | 7.56 / 8.10 |
| High DX12 1080p | 4.90 / 5.61 | 5.95 / 6.65 | 6.67 / 7.34 | 13.25 / 14.25 |
| Ultra Vulkan 1080p | 4.07 / 4.60 | 4.42 / 5.23 | 4.86 / 5.39 | 9.79 / 10.59 |
| Ultra DX12 1080p | 4.13 / 4.82 | 4.99 / 5.59 | 6.90 / 7.77 | 15.44 / 16.59 |
| High Vulkan 4K | 7.73 / 8.47 | 11.86 / 12.56 | 16.04 / 16.93 | 42.69 / 43.66 |
| High DX12 4K | 8.19 / 8.77 | 12.32 / 13.04 | 16.15 / 16.93 | 41.79 / 42.54 |
| Ultra Vulkan 4K | 8.16 / 8.63 | 12.69 / 13.40 | 17.81 / 18.46 | 49.37 / 51.88 |
| Ultra DX12 4K | 8.06 / 8.93 | 13.06 / 13.83 | 17.35 / 18.21 | 48.04 / 49.20 |

**Steady default viewer** · median / p95 in ms

| Viewer | 0 partial | 1 partial | 2 partial | 9 partial |
| --- | ---: | ---: | ---: | ---: |
| High Vulkan 1080p | 4.22 / 4.98 | 4.06 / 4.78 | 2.54 / 3.21 | 3.40 / 4.10 |
| High DX12 1080p | 5.18 / 5.82 | 5.93 / 6.69 | 2.97 / 3.67 | 3.64 / 4.39 |
| Ultra Vulkan 1080p | 3.85 / 4.74 | 4.66 / 5.43 | 2.51 / 3.05 | 3.08 / 3.66 |
| Ultra DX12 1080p | 4.55 / 5.15 | 4.86 / 5.67 | 3.17 / 3.89 | 3.41 / 4.23 |
| High Vulkan 4K | 7.67 / 8.17 | 11.56 / 12.57 | 3.31 / 3.83 | 5.40 / 6.08 |
| High DX12 4K | 8.29 / 9.03 | 12.36 / 13.20 | 3.50 / 4.12 | 5.69 / 6.39 |
| Ultra Vulkan 4K | 7.64 / 8.36 | 12.61 / 13.41 | 3.30 / 3.80 | 5.46 / 5.96 |
| Ultra DX12 4K | 8.02 / 8.86 | 13.08 / 13.97 | 3.38 / 4.07 | 5.81 / 6.57 |

**First update after the range change** · default → trial in ms

| Viewer | 0 partial | 1 partial | 2 partial | 9 partial |
| --- | ---: | ---: | ---: | ---: |
| High Vulkan 1080p | 5.95 → 5.59 | 6.04 → 5.83 | 5.26 → 9.47 | 6.47 → 12.24 |
| High DX12 1080p | 6.10 → 6.57 | 8.18 → 7.64 | 4.90 → 76.44 | 7.50 → 84.30 |
| Ultra Vulkan 1080p | 5.54 → 5.17 | 6.68 → 6.81 | 4.82 → 10.01 | 5.46 → 14.69 |
| Ultra DX12 1080p | 5.57 → 5.31 | 11.78 → 11.54 | 5.77 → 77.43 | 7.76 → 87.83 |
| High Vulkan 4K | 8.70 → 9.42 | 15.44 → 15.48 | 8.77 → 23.04 | 11.33 → 48.66 |
| High DX12 4K | 9.86 → 9.49 | 17.15 → 16.80 | 9.40 → 91.28 | 13.15 → 123.22 |
| Ultra Vulkan 4K | 8.81 → 9.60 | 15.45 → 14.65 | 7.93 → 24.45 | 12.95 → 57.37 |
| Ultra DX12 4K | 9.28 → 9.37 | 21.56 → 18.20 | 9.61 → 89.37 | 13.67 → 120.45 |

The 4K single-fade entry on Ultra shows the ordinary fallback frame. Both APIs logged `Budget` on that frame and returned to Standard on the next frame, with or without the trial. Check replacement charges before changing the 3 GiB allowance. The solo path keeps two sets of screen planes, while the multi-fade path reuses them. At 4K Ultra the settled allocator reported roughly 2,140 MiB for one partial actor and 1,550 MiB for two.

With no participating meshes, every zero- and one-fade trial frame in the measured window lacked a `ProviderView`. No trial case retained a mixed mesh output. The [provider preparation](../../../crates/bevy_animated_pointclouds/src/render/raster/fades.rs) skips allocation before pipeline creation and the [compositor](../../../crates/bevy_msaa_oit/src/render.rs) queues neither standalone nor tiled work for these ordinary views. The one-character surface still has its existing cost.

DX12’s first multi-fade update includes [synchronous pipeline creation](../../../crates/bevy_animated_pointclouds/src/render/raster/fades.rs) in a fresh process. Its share of the elapsed time is unmeasured. Separately, restricting copies and final composition to rectangles leaves the [High filter](../../../crates/bevy_animated_pointclouds/src/render/indirect/standard.rs) and Ultra producer passes repeating work per actor. Nine partial actors are a stress case. They should stay correctly ordered even if a normal grid rarely needs that depth.

### Stage 5 review

The user reported both profiles looked good with `cargo dev -- view soldier_snowman -a running --graphics high --oit-fades` and its Ultra equivalent. The checklist covered LAB BENCH, reversing the camera, toggling proximity and glow, High F7 and F12 in single view. Grid spacing can prevent simultaneous fades, so the controlled overlaps remain necessary.

**4K pressure and recovery.** Both APIs and profiles admitted nine fading actors plus one opaque actor, retained Standard through the first reversal and rejected the 10-unit case with `Binding`. All ten actors remained submitted. High used nine direct and one unfiltered indirect draw. Ultra used ten direct draws. All four recovered native ordering at 100 units and released the provider when fading was disabled. With glow enabled, High’s F7 readback counted only the opaque actor before and after recovery.

| Profile and backend | Live allocation at 100 → 80 → 100 units | Rejected → restored | Peak sampled board growth |
| --- | ---: | ---: | ---: |
| High Vulkan | 1,727 → 1,774 → 1,729 MiB | 995 → 1,727 MiB | 2,276 MiB |
| High DX12 | 1,744 → 1,791 → 1,746 MiB | 1,010 → 1,747 MiB | 2,255 MiB |
| Ultra Vulkan | 1,622 → 1,668 → 1,624 MiB | 866 → 1,613 MiB | 2,015 MiB |
| Ultra DX12 | 1,637 → 1,684 → 1,639 MiB | 879 → 1,636 MiB | 2,144 MiB |

Live allocations come from the wgpu allocator after settling. Sampled board growth includes transient replacements and driver activity and may miss short peaks. An initial High pilot stopped on a test assumption that all ten draws would be direct. Its process recovered. The corrected check verifies the opaque draw separately. See `target/gpu-benchmark/47-5-76fbedc-pressure/`.

**Regression tests.** Run [`render::surface::tests::proximity::recovery::camera_fade_recovery`](../../../crates/bevy_voxel_anim/src/render/surface/tests/proximity/recovery.rs) with cases `fade-high` and `fade-ultra`. All four runs passed under `47-5-76fbedc-recover/`. The unmarked camera exercises fallback, then the same view must accept two ordered surfaces. Removing either actor changes the image. Restoring it recovers the pair byte for byte, as does returning to the single-fade reference. Preserve Ultra’s zero-budget refusal and the independent two-ghost oracle.

**Parity.** Repeated `oit_pair_overlap`, `oit_pair_fade` and `mixed_model_fade` for both profiles and APIs under `47-5-76fbedc-viewer/`. The 192 camera stops across trial and control covered automatic reach, fixed range, fade off and reversal. Only the marked camera kept native ordering at the two-partial crossing. The 20 RGBA8 captures matched Stage 4 hashes on their respective backends. Each overlap check verified 16,641 interior pixels, interleaved a glass pane and restored the image after its removal. The independent `verify_bevy_ghosts` reference passed on both APIs under `47-5-76fbedc-oracle/`. [Capture setup](../../../src/plugins/photographrwr/capture.rs) checks that neither F12 nor standalone exports inherit the viewer’s OIT or proximity components.

**Repeatability.** Reversed trial and control under `47-5-76fbedc-ba/` for all two-fade cases and Ultra 4K single-fade cases. Two-fade medians changed by at most 0.39 ms on the trial. DX12 two-fade entry took 76–78 ms at 1080p and 89–92 ms at 4K across both orders. Every Ultra 4K single-fade run showed a one-frame budget refusal. All 106 qualifying processes passed both timing boundaries and process recovery. Maximum sampled board growth was 2,746 MiB. The failed pilot is excluded.

**Build checks.** `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked` and strict renderer Clippy (`--lib --tests --no-deps`) passed. `cargo test --locked --workspace` passed 718 tests with 196 ignored by default. The renderer library rerun after the recovery edit passed 299 with 141 ignored. Strict viewer Clippy still reports 18 existing findings outside the changed files, including assertions, midpoint arithmetic and stale lint expectations.

### Checkpoint D recommendations

- **High** — Keep opt-in for now. Test preparing the standalone pipeline before the first overlap, especially on DX12. Keep winner buffers lazy. Then restrict the [per-actor contour dispatch](../../../crates/bevy_animated_pointclouds/src/render/indirect/standard/filter.rs) to conservative coverage including ink and glow. Two fades at 4K already reach about 17 ms p95.
- **Ultra** — Keep opt-in for now. Investigate the shared 4K single-fade entry issue first. Trace old and replacement reservations and test reusing screen planes for a solo fade before increasing the budget. Measure the private producer stages individually. Two fades exceed 17 ms median at 4K.
- Repeat the affected cases and verify the same images before changing defaults. Keep the shared resolver, current limits, forced refusals and the GPU-built indirect exception in [Plan 41](../plan_00041_smooth_gpu_indirect_and_model_fades.md).

**Checkpoint D** — Approved 31 December 2026. Keep both profiles opt-in while addressing the measured costs.

## Stage 6 — Address entry and overlap costs

- [x] **6A · First overlap** — Test prewarming the shared ordering pipeline on DX12. Measure startup and first overlap separately for both profiles. Keep winner allocations lazy and cross-check Vulkan.
- [x] **6B · Ultra admission** — Trace the one-frame 4K budget refusal with and without OIT. Try reusing screen planes for one fade within the existing 3 GiB allowance.
- [x] **6C · Per-actor work** — Restrict High contour dispatch to padded coverage. Profile Ultra’s private passes before deciding where to reduce work. Preserve ink and glow at the edges.
- [x] **6C.1 · Ultra private contours** — Compare bounded and full dispatch before changing any other stage.
- [x] **6C.2 · Shading and depth** — Measure A alone, then the incremental effect of B. Review the combination.
- [x] **6C.3 · Winner storage and spatial ordering** — [Profile](#6c3a--profile-copies-and-ordering), then test [direct writes](#6c3b--c--write-winners-directly) and [regional actor lists](#6c3c--d--restrict-actor-search-by-region) independently and together.
- [x] Recheck approved Stage 5 overlap and 6B solo-glow hashes against the retained C+D build.
- [x] Repeat the Stage 5 viewer matrix in both orders and force pressure and recovery on each profile and API.
- [x] Review default adoption separately for High and Ultra.

### 6A — Pipeline prewarming

Compare the Stage 5 lazy pipeline with a background build on the first eligible view. Use the same [startup probe](../../../src/plugins/viewer/tests/offscreen/colour/raster.rs) and [fixed ten-actor scene](../../../src/plugins/viewer/tests/offscreen/colour/raster/fades.rs) for both builds. Run the Stage 5 release procedure with two partial actors. Keep the viewer opted in on both sides.

- [x] Time startup from the first admitted update through the first reported complete native single view. Record its longest update. Exclude application and device creation, supervisor admission and the later grid transition.
- [x] Measure the first overlap after warming the opaque grid. Check that the very first ordered frame submits correctly, then record steady median and p95 across 121 updates.
- [x] Verify one pipeline per device, lazy winner allocations, unchanged overlap images and fallback recovery.

**Method.** Use `cff3698` plus the two viewer test edits as the control. Save the release test executable before applying the renderer changes. Build the candidate with the same static DXC command from Stage 1. Run `cost` with cases `<high|ultra>-<1080|2160>-trial-2` and both `RWR_VIEW_PROFILE` values on Vulkan and DX12. Keep the Stage 5 budget, vanilla inputs and supervisor boundaries. Run lazy then warm and reverse the order in fresh processes. The two values in `startup` are elapsed and longest update in ms. The `timing` line retains the Stage 5 format. Compare the first overlap with the same opaque warm-up on both sides.

The Stage 5 executable predates the startup probe. Rebuild the control with the probe before repeating these measurements. Local binaries and logs are under `target/gpu-benchmark/47-6a-cff3698*`.

| Release viewer | SHA-256 |
| --- | --- |
| Lazy | `EE26BB4E38ED39D0508DAFF42A8BFD66AA6CB1D7D15B1AE3C16335D5D179083D` |
| Prewarmed | `D74AD2FBECDC0A5CA5F427178A86C915DDFBB30E4D9A312D60D423C634A90F32` |

**Lifetime.** The [renderer check](../../../crates/bevy_voxel_anim/src/render/raster/fades/tests/capacity.rs) passed on High and Ultra with both APIs. Build the renderer test executable as in Stage 1 with `--features bevy/statically-linked-dxc,bevy/multi_threaded`. Run `render::raster::fades::tests::capacity::prewarm` with each profile. The unmarked camera kept an empty pipeline slot. Adding OIT to a single-fade view completed preparation with zero winner bytes. The second actor reused the prepared pipeline ID. A new device gets a fresh pool. The worker and first overlapping frame share initialisation, so an immediate overlap can still wait. Single-threaded builds, web and macOS retain the lazy route.

**Timings.** Each cell shows on-demand → prewarmed in ms. Take the median of three fresh processes per build in each case (lazy first, warm first, lazy first). Entry measures the first update with two partial characters after 20 opaque updates. After 30 further updates each process measured 121 consecutive completed frames. These are host update times. Driver caches were uncontrolled.

| Case | Startup | Longest startup update | First overlap | Steady median | Steady p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| DX12 · High · 1080p | 381 → 404 | 132 → 132 | 74.92 → 8.37 | 6.67 → 6.73 | 7.31 → 7.40 |
| DX12 · Ultra · 1080p | 448 → 457 | 111 → 115 | 77.79 → 8.69 | 7.04 → 6.92 | 7.68 → 7.65 |
| DX12 · High · 4K | 419 → 452 | 144 → 140 | 89.25 → 21.50 | 16.43 → 16.36 | 16.98 → 16.96 |
| DX12 · Ultra · 4K | 373 → 452 | 139 → 127 | 91.57 → 23.49 | 17.45 → 17.47 | 17.98 → 18.15 |
| Vulkan · High · 1080p | 225 → 226 | 84 → 82 | 9.94 → 7.41 | 4.65 → 4.66 | 5.36 → 5.33 |
| Vulkan · Ultra · 1080p | 255 → 248 | 109 → 98 | 9.03 → 6.82 | 4.94 → 4.95 | 5.64 → 5.72 |
| Vulkan · High · 4K | 255 → 248 | 93 → 96 | 22.43 → 19.87 | 16.28 → 16.28 | 16.82 → 16.86 |
| Vulkan · Ultra · 4K | 275 → 278 | 117 → 110 | 21.41 → 19.39 | 17.56 → 17.56 | 18.11 → 18.17 |

**Approved.** Retain background preparation for the opt-in path. First overlap improved in every pair. Median entry fell by 67–69 ms on DX12 and 2–3 ms on Vulkan. Steady medians changed by at most 0.12 ms. This addresses a hitch and leaves 4K frame costs for 6C.

DX12 startup medians rose by 8–79 ms, with the largest change on Ultra 4K. Its three paired startup times were 373 → 452, 414 → 347 and 372 → 488 ms. The first 1080p High launches also varied sharply (1,057 → 826 ms on DX12 and 587 → 541 ms on Vulkan). Vulkan’s first lazy overlap in that case took 104 ms, then 9.94 and 8.77 ms. Three runs and uncontrolled caches limit any estimate of the startup penalty. Users who never see an overlap can still pay for compilation.

**Verification.** All 64 supervised processes passed both timing boundaries and process recovery. Maximum sampled board growth was 2,529 MiB. Every timed pair used the ordered route on entry. The 20 overlap captures matched their respective Stage 5 hashes. Automatic and fixed camera reversal, 4K pressure with glow, forced binding rejection and recovery passed on both profiles and APIs. High retained opaque-only F7 counts. See the `-lifetime`, `-ab`, `-ba`, `-ab2`, `-viewer` and `-pressure` run directories.

`cargo fmt --all --check`, `cargo check --locked --workspace --all-targets` and strict renderer Clippy with and without `bevy/multi_threaded` passed. `cargo test --locked --workspace` passed 718 tests with 197 ignored by default. The supervised checks above ran separately.

### 6B — Ultra single-fade admission

- [x] Trace the held and incoming 4K reservations for the first private surface, reversal and re-entry. Compare the ordinary Ultra camera with `--oit-fades` on both APIs.
- [x] Reuse the screen planes within a view while preserving per-pass inputs, feedback, independent views and the 3 GiB ceiling. Check the exact budget boundary.
- [x] Verify first-frame submission, settled image hashes with glow, multi-fade transitions, memory and pressure recovery. Compare against `d41b56f`.

**Diagnosis.** With ten actors at 3840 × 2160, entering the first fade changes the opaque roster from ten to nine. Budget checks retain the previous roster through admission. The [old code](https://github.com/david-wm-sanders/animatrwr/blob/d41b56f/crates/bevy_voxel_anim/src/render/raster.rs#L501-L509) then charged both the replacement roster and the private actor as independent full-screen passes. The first request totalled **3,532 MiB** (1,187 held + 1,172 replacement + 1,173 private) against 3,072 MiB. All ten actors used ordinary billboards for one frame. The next update could admit both passes after the old allocations retired. Leaving and re-entering the fade each requested 3,524 MiB and hit the same refusal. All three transitions reproduced with OIT off and on, on Vulkan and DX12.

**Change.** The first pass in each view owns the scene depth snapshot, raw winners and filtered output. The [composition loop](../../../crates/bevy_animated_pointclouds/src/render/raster/pass.rs) finishes presentation, glow or the winner copy before the next pass overwrites them. Keep inputs, tile lists and feedback separate per pass. At 4K the [follower reservation](../../../crates/bevy_animated_pointclouds/src/render/raster/layout.rs) saves 632.8 MiB of GPU buffers and omits 537.9 MiB of duplicate camera target accounting. The first request now budgets about 2,362 MiB, including the conservative outgoing reservation. A single fading actor with no opaque neighbours owns the planes itself. Other cameras stay independent.

**Boundary.** The [CPU preflight](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/qualification.rs) uses a larger 274-actor grid estimate. Its conservative replacement peak fell from 3,593 to 2,422 MiB at 4K. Admission succeeds with the exact allowance and fails one byte below it at 1080p, 1440p and 4K.

**Viewer checks.** With the [Stage 1 setup](#reproduction), set `RWR_VIEW_PROFILE=ultra` and run [`raster::fades::solo`](../../../src/plugins/viewer/tests/offscreen/colour/raster/fades.rs) as `ultra-solo-control` and `ultra-solo-trial` on both APIs. Use the 4K pressure guard (6,144 MiB peak and 2,048 MiB resize). For the original trace on `d41b56f`, log held and proposed `layout::charge` and `extra.private` inside `Reservation::admit`. Record status one update after changing the range and allow recovery before capturing. The retained regression requires native submission immediately on all three transitions and also goes from one to two fades and back on the trial. The temporary allocation logging has been removed.

Four 4K captures with glow matched the original settled image on the corresponding API. Both settings produced the same SHA-256 per backend. The ten Ultra `oit_pair_overlap` images also matched Stage 5. Automatic and fixed reversal checks passed with and without OIT. The 4K nine-fade zoom still hit the intended `Binding` limit at 10 units and recovered at 100 units.

| Backend | 4K single fade with glow · RGBA8 SHA-256 |
| --- | --- |
| Vulkan | `2BF4AABF4F772FFCD3E1EAD3AB3216CCB0F0D77768AAF79258CCD409AA6B5948` |
| DX12 | `3330B35D3FB1F1040233CC2B6B37941233BF02A9306CC9D61904022DF64B527E` |

**Separate cost check.** Repeat Stage 5 `cost` as `ultra-2160-control-1` and `ultra-2160-trial-1` without screenshots or tracing. One process per cell and 121 settled updates per process. Values are before → after. The first update changed rendering paths, so its times are for context only. The old build briefly dropped to billboards and retried the next frame.

| API · OIT | Settled wgpu allocation (MiB) | First update (ms) | Steady median (ms) | Steady p95 (ms) |
| --- | ---: | ---: | ---: | ---: |
| Vulkan · off | 2,137 → 1,512 | 13.88 → 16.56 | 12.93 → 12.94 | 13.65 → 13.60 |
| Vulkan · on | 2,137 → 1,512 | 13.70 → 17.35 | 12.69 → 12.95 | 13.50 → 13.70 |
| DX12 · off | 2,151 → 1,526 | 11.33 → 17.06 | 12.92 → 12.98 | 13.67 → 13.71 |
| DX12 · on | 2,151 → 1,526 | 11.69 → 17.16 | 13.36 → 13.06 | 14.21 → 13.90 |

Steady GPU allocation fell by about **625 MiB**. The new path can keep its existing adaptive tile capacity across entry, whereas the previous retry started with a fresh pool. Timing differences at steady state need more repetitions before drawing performance conclusions. Logs are under `target/gpu-benchmark/47-6b-d41b56f-*`.

**Renderer checks.** All 30 supervised processes passed both boundaries and process recovery. The [15-position sweep](../../../crates/bevy_voxel_anim/src/render/surface/tests/proximity/recovery.rs) reproduced the Stage 5 hashes on each API. The [allocation audit](../../../crates/bevy_voxel_anim/src/render/raster/audit.rs) checks all three buffer IDs and counts them once. Repeat `camera_fade_recovery` as `fade-ultra` and `verify_capacity` with `RWR_VIEW_PROFILE=ultra`. The [tile recovery test](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/recovery.rs) also checks the final composite when both passes overflow, since only the last pass remains in the sample buffers. Run `render::raster::tests::plugin::recovery::recovery` with `RWR_VIEW_WIDTH=320` and `RWR_VIEW_HDR=1` for this pilot. Use the threaded static DXC build from 6A.

**Build checks.** `cargo fmt --all --check`, `cargo check --locked --workspace --all-targets` and strict renderer Clippy passed. Concurrent release and test builds exhausted Windows commit space. Separate builds succeeded. `cargo test --locked --workspace -j 1` passed 718 tests with 198 ignored by default. The supervised GPU checks ran separately.

**Recommendation.** Keep per-view plane sharing on Ultra with and without OIT. Retain the 3 GiB budget, the independent capture camera and the existing overflow fallback.

### 6C — Per-actor work

- [x] Measure High with one, two and nine partial actors. Keep the opaque batch and capture path unchanged. Limit private contours and single-fade presentation to conservative coverage.
- [x] Check glow, actor order, viewport edges, partial tiles, pressure and fallback. Compare against `ae8013d` on Vulkan and DX12 at 1080p and 4K.
- [x] Time Ultra’s opaque and private compute stages separately. Identify the next worthwhile change before modifying that path.

**High implementation.** Reuse the [padded actor projection](../../../crates/bevy_animated_pointclouds/src/render/surface.rs) used for the OIT copy. Include both glow fields when the final selected actor presents the pair. Round out to 16 × 16 groups and keep all reads and writes in view coordinates. A solo fade limits its hardware draw to the same area because the shared output can still contain another actor’s pixels. Missing bounds and bounds crossing the eye use the full view. Opaque contours and capture cameras keep full coverage. This reduces dispatch work while retaining full-size scratch.

**Image and failure checks.** On both Vulkan and DX12 the five High overlap images matched the Stage 5 hashes and the 15-position sweep matched its previous digest. The [window test](../../../crates/bevy_voxel_anim/src/render/raster/fades/tests/capacity.rs) compared bounded and full dispatch byte for byte in five poses per API at 512 × 287, including two glowing actors, opposite corners and the return to one fade over opaque geometry. The 38 stack checks covered crossing limbs, ties, glass, nine actors and replay. The 4K zoom forced a binding refusal at 10 units and restored the ordered view on retreat. The automatic, disabled and mixed-model camera sweeps passed.

**High cost.** Repeat the [Stage 5 cost probe](../../../src/plugins/viewer/tests/offscreen/colour/raster/fades.rs) with the threaded static DXC builds before (`ae8013d`) and after, then reverse the build, API and case order. Each `high-{1080,2160}-trial-{1,2,9}` process measures 121 settled updates of the fixed ten-actor scene with the stated partial count. Each cell averages the two process medians or p95s in ms. Both repetitions improved every median and p95. These are offscreen frame times on one RTX 5070 Ti. Actors filling the viewport may see little benefit.

| API · size | Fades | Median before → after | p95 before → after |
| --- | ---: | ---: | ---: |
| Vulkan · 1080p | 1 | 4.20 → 3.75 | 4.96 → 4.48 |
| Vulkan · 1080p | 2 | 4.65 → 3.96 | 5.31 → 4.50 |
| Vulkan · 1080p | 9 | 7.56 → 4.76 | 8.21 → 5.43 |
| Vulkan · 4K | 1 | 11.85 → 8.08 | 12.60 → 8.73 |
| Vulkan · 4K | 2 | 16.42 → 8.92 | 17.03 → 9.60 |
| Vulkan · 4K | 9 | 43.23 → 11.29 | 44.26 → 12.11 |
| DX12 · 1080p | 1 | 6.01 → 5.13 | 6.54 → 5.76 |
| DX12 · 1080p | 2 | 6.79 → 4.83 | 7.44 → 5.46 |
| DX12 · 1080p | 9 | 13.24 → 5.44 | 14.09 → 6.05 |
| DX12 · 4K | 1 | 12.37 → 8.70 | 13.09 → 9.42 |
| DX12 · 4K | 2 | 16.43 → 9.14 | 16.99 → 9.83 |
| DX12 · 4K | 9 | 41.89 → 10.61 | 42.70 → 11.30 |

**Ultra profile.** The [profile_fades probe](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/routing.rs) freezes three pink cowboys on `running` at 0.2 s with one opaque and two partial. Use `RWR_VIEW_HDR=1` and `RWR_VIEW_WIDTH=1920` or `3840`. Each row reports medians over 12 GPU timestamp samples per pass in ms. The two private values follow submission order. These intervals exclude presentation, winner copies and OIT resolve.

| API · size | Opaque total | Private totals | Private contours | Private shading |
| --- | ---: | ---: | ---: | ---: |
| Vulkan · 1080p | 1.034 | 1.062 / 1.073 | 0.745 / 0.755 | 0.183 / 0.184 |
| DX12 · 1080p | 0.961 | 0.990 / 1.053 | 0.750 / 0.762 | 0.171 / 0.184 |
| Vulkan · 4K | 3.962 | 4.012 / 4.063 | 3.112 / 3.129 | 0.619 / 0.631 |
| DX12 · 4K | 3.909 | 3.945 / 4.010 | 3.109 / 3.129 | 0.599 / 0.603 |

At 4K the other private stages took 0.138–0.191 ms for depth snapshots, 0.010–0.011 ms for skinning, 0.004–0.005 ms for projection and 0.086–0.096 ms for binning. Contours account for about 77–79% of private compute time. Ultra already skips some work inside empty blocks, but still launches every block.

**Verification.** All 66 supervised processes passed both boundaries and process recovery under `target/gpu-benchmark/47-6c-ae8013d-*`. The 48 cost processes ran separately from the viewer, pressure, edge, stack, recovery and timestamp checks. `cargo fmt --all --check`, `cargo check --locked --workspace --all-targets` and strict renderer Clippy passed. `cargo test --locked --workspace -j 2` passed 719 tests with 200 ignored by default. Interactive review remains separate.

**Recommendation.** Keep High’s bounded contours. Try bounding Ultra’s private contour dispatch next, with the same glow coverage and full-view fallback. Scissor solo presentation before reusing a restricted output. Preserve the existing full-view opaque pass and depth snapshot, shading, tile recovery and shared screen allocation for that comparison. Recheck images and pressure before deciding on defaults.

### 6C.1 — Ultra private contours

- [x] Bound each private contour pass and solo draw. Include every glow reader, preserve the full-view fallback and leave all other passes unchanged.
- [x] Check edge coverage, captures, overlap, replay and pressure against the full dispatch reference on both APIs.
- [x] Repeat the matched 6C timings for Ultra and profile the private stages separately. Review the result before changing defaults.

**Implementation over `468c62a`.** Both renderers share the [private contour bounds](../../../crates/bevy_animated_pointclouds/src/render/standard.rs) and [shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl). Ultra supplies a 16-byte uniform per pass, up from eight bytes. Only the final contour workgroup count and solo draw scissor shrink. Use viewport-local workgroup origins for sampling and target coordinates for the scissor. The opaque pass, snapshot, shading, shared screen allocation, tile lists and recovery policy stay unchanged. A solo fade supports an offset viewport. The multi-actor OIT trial still requires the entire target.

**GPU stages.** Repeat the 6C `profile_fades` probe. The columns show the first and second private actors in submission order, in ms. Opaque work remains full-view. Each timestamp interval is measured separately from the wall-clock series.

| API · size | Opaque total | Private total | Contours | Shading | Depth snapshot |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan · 1080p | 1.041 | 0.338 / 0.352 | 0.020 / 0.032 | 0.184 / 0.187 | 0.089 / 0.089 |
| DX12 · 1080p | 0.965 | 0.258 / 0.294 | 0.024 / 0.037 | 0.168 / 0.187 | 0.025 / 0.028 |
| Vulkan · 4K | 3.965 | 0.979 / 1.086 | 0.078 / 0.173 | 0.619 / 0.628 | 0.175 / 0.174 |
| DX12 · 4K | 3.909 | 0.921 / 1.029 | 0.085 / 0.180 | 0.599 / 0.603 | 0.138 / 0.145 |

**Renderer checks.** Across both APIs, `verify_windows` matched full dispatch in all 20 High and Ultra comparisons. This includes both glow owners at opposite edges and an Ultra solo fade in a 489 × 273 viewport starting at (13, 7). Ultra’s 15-position sweep matched the Stage 5 digest on each API. All 38 Ultra stack comparisons passed. The standalone coverage block, forced tile recovery and independent two-ghost reference also passed on both APIs.

**Offscreen cost.** Repeat the [6C protocol](#6c--per-actor-work) with `ultra-{1080,2160}-trial-{1,2,9}` on the same RTX 5070 Ti. Before is the saved 6C release viewer (SHA-256 prefix `0A801E79A499`), after is the 6C.1 viewer (`27B776F421C6`). Each value averages two process medians or p95s in ms, with 121 settled updates per process and order reversed for the repeat. Both run orders improved every median. With one fade at 1080p on Vulkan, p95 rose from 4.15 to 4.41 ms in the first pair and fell from 4.43 to 4.02 ms in the second. Treat that small difference as inconclusive.

| API · size | Fades | Median before → after | p95 before → after |
| --- | ---: | ---: | ---: |
| Vulkan · 1080p | 1 | 3.70 → 3.53 | 4.29 → 4.22 |
| Vulkan · 1080p | 2 | 4.69 → 4.33 | 5.38 → 5.03 |
| Vulkan · 1080p | 9 | 9.71 → 7.95 | 10.47 → 8.90 |
| Vulkan · 4K | 1 | 12.44 → 8.84 | 13.26 → 9.72 |
| Vulkan · 4K | 2 | 17.45 → 10.89 | 18.16 → 11.80 |
| Vulkan · 4K | 9 | 48.54 → 19.60 | 51.04 → 20.43 |
| DX12 · 1080p | 1 | 5.29 → 4.50 | 6.06 → 5.24 |
| DX12 · 1080p | 2 | 6.86 → 5.31 | 7.67 → 6.24 |
| DX12 · 1080p | 9 | 15.56 → 8.12 | 16.58 → 9.16 |
| DX12 · 4K | 1 | 12.63 → 9.06 | 13.61 → 9.99 |
| DX12 · 4K | 2 | 17.10 → 10.56 | 18.19 → 11.39 |
| DX12 · 4K | 9 | 47.23 → 18.61 | 48.15 → 19.68 |

These timings cover one fixed scene. The 4K nine-fade stress case still exceeds 16.67 ms. A character covering the entire viewport will still pay the full contour cost. The change does not reduce the allocated screen buffers or lift the winner storage limit.

**Verification.** All 80 supervised processes passed both boundaries and recovery under `target/gpu-benchmark/47-6c1-468c62a-*`. All 20 overlap images on High and Ultra matched Stage 5 byte for byte. All four 4K solo captures with glow matched the 6B hashes, with and without OIT. The 4K zoom forced binding refusal and restored ordered rendering on both APIs. Formatting, locked workspace checks, strict renderer Clippy and `cargo test --locked --workspace -j 2` passed (719 passed, 200 ignored by default). Interactive review remains separate.

**Recommendation.** Retain bounded Ultra contours and keep multiple fades opt-in. Measure private shading next before deciding whether to extend the optimisation to more stages.

### 6C.2 — Bounded private shading and shared depth

- [x] **A** — Limit private shading to whole 8 × 8 tiles. Keep the four-pixel contour border, both glow readers and absolute tile addresses. Compare to full shading, including offset views, partial tiles, regional bins and overflow.
- [x] **B** — Snapshot depth once at the first private pass and reuse only within that view and frame. Exercise all-private and mixed batches, visibility transitions and independent views. Preserve opaque depth updates.
- [x] Compare 6C.1, A and A+B on both APIs. Use the same scene and reversed-order repeats. Collect GPU timestamps separately. Reject visible differences, unexpected fallback or lost depth occlusion. Record the result and leave default adoption for review.

**Implementation over `a587c9d`.** [Window the shade dispatch](../../../crates/bevy_animated_pointclouds/src/render/raster/pass.rs) using the padded contour bounds. A 16-byte uniform replaces the redundant 208-byte copy of the first draw. [Restore the full-view tile origin](../../../crates/bevy_animated_pointclouds/src/shaders/raster/distribute.wesl) before indexing fine, regional or overflow data. Opaque and uncertain projections still shade the whole viewport. B skips the depth dispatch and its bindings after the first private pass. Even an all-private view takes a fresh snapshot each frame. Revisit sharing if private presentation or glow ever writes depth.

**GPU stages.** Repeat `profile_fades` separately from wall-clock timing. Values are medians in ms for the first / second private passes. The [6C.1 readings](#6c1--ultra-private-contours) are the reference. B removes one full-view depth copy per additional fade. No depth saving applies to a solo fade.

| API · size | 6C.1 shade | A shade | A depth | A total | A+B total |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan · 1080p | 0.184 / 0.187 | 0.066 / 0.077 | 0.089 / 0.089 | 0.218 / 0.242 | 0.219 / 0.151 |
| DX12 · 1080p | 0.168 / 0.187 | 0.072 / 0.084 | 0.025 / 0.027 | 0.162 / 0.191 | 0.162 / 0.168 |
| Vulkan · 4K | 0.619 / 0.628 | 0.132 / 0.189 | 0.175 / 0.175 | 0.481 / 0.632 | 0.480 / 0.430 |
| DX12 · 4K | 0.599 / 0.603 | 0.134 / 0.206 | 0.138 / 0.145 | 0.447 / 0.615 | 0.448 / 0.459 |

**Correctness.** [`verify_windows`](../../../crates/bevy_voxel_anim/src/render/raster/fades/tests/capacity.rs) matched full dispatch with separate snapshots byte for byte on both APIs. It covers opposing edges, two glow owners, an offset solo viewport and the transition to two fades with an opaque actor. Independent cameras, resize, forced tile overflow, depth occlusion, glass, two ghosts and nine-layer replay passed. Both 15-stop sweeps matched their respective Stage 5 hashes.

**Offscreen timing.** Repeat [6C.1](#6c1--ultra-private-contours) with the same ten actors and `ultra-{1080,2160}-trial-{1,2,9}`. Each column averages two process medians or p95s in ms, each from 121 settled updates. Reverse build, API and case order for the second run. Saved release viewer SHA-256 prefixes are `27B776F421C6` (6C.1), `940293D6E3EE` (A) and `8628D62BDF25` (A+B).

| API · size | Fades | Median 6C.1 → A → A+B | p95 6C.1 → A → A+B |
| --- | ---: | ---: | ---: |
| Vulkan · 1080p | 1 | 3.32 → 3.33 → 3.46 | 3.86 → 3.96 → 4.15 |
| Vulkan · 1080p | 2 | 4.35 → 4.47 → 3.90 | 5.27 → 5.16 → 4.59 |
| Vulkan · 1080p | 9 | 7.75 → 6.77 → 5.83 | 8.58 → 7.87 → 6.54 |
| Vulkan · 4K | 1 | 8.76 → 8.24 → 8.38 | 9.64 → 9.17 → 9.20 |
| Vulkan · 4K | 2 | 10.44 → 9.74 → 9.62 | 11.30 → 10.49 → 10.65 |
| Vulkan · 4K | 9 | 19.55 → 14.85 → 13.17 | 20.35 → 15.74 → 13.98 |
| DX12 · 1080p | 1 | 4.43 → 4.33 → 4.37 | 5.11 → 5.12 → 5.03 |
| DX12 · 1080p | 2 | 4.99 → 5.15 → 4.76 | 5.74 → 5.98 → 5.50 |
| DX12 · 1080p | 9 | 8.46 → 7.54 → 6.96 | 9.28 → 8.33 → 8.00 |
| DX12 · 4K | 1 | 9.07 → 8.88 → 8.74 | 9.85 → 9.64 → 9.65 |
| DX12 · 4K | 2 | 10.62 → 9.60 → 9.29 | 11.73 → 10.45 → 10.12 |
| DX12 · 4K | 9 | 18.90 → 14.48 → 12.68 | 19.76 → 15.43 → 13.69 |

**Recommendation.** Retain A+B. For nine fades each step improved both median and p95 across both APIs, resolutions and run orders. At 4K the combined change cut median time by about 33% and kept both runs below 16.67 ms at p95 on this RTX 5070 Ti. For two fades the combination beat 6C.1 in every pair. Vulkan solo at 1080p was mixed (3.36 → 3.76 ms, then 3.29 → 3.17 ms). Treat small solo differences as inconclusive. These offscreen results do not establish an interactive frame rate. Full-screen actors still shade the viewport and winner storage limits are unchanged.

**Verification.** All 120 supervised processes under `target/gpu-benchmark/47-6c2-a587c9d-*` passed both boundaries and process recovery. Each candidate matched all ten Stage 5 Ultra overlap images and four Stage 6B solo glow hashes. Both recovered ordered rendering after the deliberate 4K binding refusal. `cargo fmt --all --check`, `cargo check --locked --workspace --all-targets -j 3`, strict renderer Clippy and `cargo test --locked --workspace -j 2` passed (720 passed, 200 ignored by default). Interactive review remains separate.

### 6C.3 — Winner storage and spatial ordering

How much time goes into saving each character’s winning samples, and how much goes into finding which characters contribute to a sample? Use `238f265` as the control. Keep the 6C.2 shading window and depth sharing fixed on Ultra.

#### 6C.3a — Profile copies and ordering

- [x] Repeat the supervised 6C.2 protocol on High and Ultra, Vulkan and DX12, at 1080p and 4K. Keep one fade as a control. Compare two and nine fades in dense, partially overlapping and scattered layouts. Match projected actor sizes where possible and report total saved tiles and the union of covered pixels.
- [x] Measure CPU command recording, copy commands and bytes per frame in [`Pages::save`](../../../crates/bevy_animated_pointclouds/src/render/raster/fades.rs). Narrow rectangles need a copy per 8-pixel tile row. Full-width rectangles already use one copy.
- [x] Time GPU copies and [ordering](../../../crates/bevy_animated_pointclouds/src/render/raster/fades.wgsl) separately from uninstrumented median and p95 frame times. Count candidate checks and replay rounds in a separate diagnostic run. Distinguish voxel-only composition from mixed mesh work.
- [x] Review which costs scale with copied area, row count, actor count and actual overlap. Prioritise C or D accordingly and record any case where the expected saving is too small to justify a prototype.

**Fixture over `238f265`.** The [supervised costs test](../../../crates/bevy_voxel_anim/src/render/raster/fades/tests/profile.rs) uses the 6C.2 serial protocol with a controlled layout. Ten copies of `game/vanilla`’s `soldier_cowboy_pink` hold `running` at 0.2 s in a renderer-only HDR view with 4× MSAA. Compare layouts within this fixture. The previous ten-model viewer includes different models and host work.

Keep the camera at +100 Z with a 60° vertical field of view. Centre the fading actors at −95 Z and place the opaque remainder behind them to one side. One fade bypasses both copies and ordering. Two fades share a row. Nine form a 3 × 3 grid. Use coincident actors for dense, 14 × 24 world units between centres for partial and 110 × 68 for spread. Fixed depth preserves projected scale, although conservative bounds expand towards the viewport edges.

Build with `cargo test --locked -p bevy_voxel_anim --lib --release --features bevy/statically-linked-dxc,bevy/multi_threaded --no-run -j 6`. Use the [supervisor](../../skills/benchmark-lab-bench/SKILL.md#register-a-new-workload) on Vulkan and DX12 with `--peak-mib 4864 --resize-mib 1024 --reserve-mib 2048 --deadline 300`, `RWR_DIR` set to the game and `RWR_VIEW_PROFILE` matching the first field. Run `--ignored --exact --nocapture --test-threads=1 render::raster::fades::tests::profile::costs`. Cases use `{high,ultra}-{1080,2160}-{dense,partial,spread}-{2,9}-{wall,split,census}`, plus `{high,ultra}-{1080,2160}-dense-1-wall` and `{high,ultra}-glass-dense-{2,9}-split`.

**Stage costs.** Each cell shows median CPU copy recording / GPU copies / GPU ordering in ms over 12 settled frames. Sum the intervals within a frame before taking medians. GPU timestamps bracket each actor’s row copies and the standalone composite pass, including its attachment operations. Dependencies and barriers can fall inside these intervals. They are not predictions of achievable savings. Keep timestamps and readbacks outside wall runs.

| Size · layout | Fades | High Vulkan | High DX12 | Ultra Vulkan | Ultra DX12 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1080p · dense | 2 | 0.009 / 0.079 / 0.035 | 0.010 / 0.010 / 0.034 | 0.008 / 0.079 / 0.031 | 0.009 / 0.008 / 0.039 |
| 1080p · partial | 2 | 0.009 / 0.081 / 0.036 | 0.011 / 0.010 / 0.035 | 0.007 / 0.078 / 0.031 | 0.011 / 0.008 / 0.040 |
| 1080p · spread | 2 | 0.009 / 0.092 / 0.038 | 0.009 / 0.012 / 0.038 | 0.007 / 0.089 / 0.035 | 0.011 / 0.010 / 0.041 |
| 1080p · dense | 9 | 0.032 / 0.400 / 0.071 | 0.035 / 0.046 / 0.061 | 0.030 / 0.403 / 0.068 | 0.040 / 0.038 / 0.062 |
| 1080p · partial | 9 | 0.031 / 0.406 / 0.065 | 0.036 / 0.048 / 0.056 | 0.034 / 0.406 / 0.065 | 0.040 / 0.039 / 0.057 |
| 1080p · spread | 9 | 0.032 / 0.488 / 0.097 | 0.038 / 0.060 / 0.091 | 0.027 / 0.481 / 0.098 | 0.032 / 0.051 / 0.094 |
| 4K · dense | 2 | 0.017 / 0.192 / 0.112 | 0.019 / 0.027 / 0.114 | 0.016 / 0.190 / 0.121 | 0.019 / 0.024 / 0.116 |
| 4K · partial | 2 | 0.016 / 0.194 / 0.117 | 0.017 / 0.026 / 0.116 | 0.014 / 0.188 / 0.121 | 0.019 / 0.024 / 0.118 |
| 4K · spread | 2 | 0.015 / 0.209 / 0.124 | 0.018 / 0.033 / 0.122 | 0.016 / 0.208 / 0.127 | 0.020 / 0.030 / 0.122 |
| 4K · dense | 9 | 0.060 / 0.960 / 0.189 | 0.064 / 0.121 / 0.183 | 0.051 / 0.951 / 0.191 | 0.059 / 0.112 / 0.186 |
| 4K · partial | 9 | 0.058 / 0.976 / 0.192 | 0.065 / 0.121 / 0.185 | 0.060 / 0.959 / 0.193 | 0.065 / 0.111 / 0.185 |
| 4K · spread | 9 | 0.062 / 1.268 / 0.306 | 0.077 / 0.171 / 0.300 | 0.056 / 1.216 / 0.306 | 0.074 / 0.160 / 0.299 |

**Glass control.** A separate 256 × 256 view adds one participating glass pane. Across High and Ultra the 256 compute resolve batches summed to 1.82–1.83 ms with two fades and 2.03–2.04 ms with nine on Vulkan. DX12 took 0.86–0.88 ms and 1.25–1.27 ms respectively. These timings exclude mesh capture and final blending. Each short batch has timestamp overhead. The initial glass pilot exhausted a single query set and exited with process recovery confirmed. The measured build chains query sets and repeats the full workload.

**Coverage.** All four profile/API combinations agreed on the CPU census of the saved voxel pages. Union counts pixels within the disjoint scissors. Covered and overlap count MSAA samples with at least one or two valid hits respectively. Deep counts samples with nine hits, each requiring two extra eight-key replay rounds after the first traversal. With no intervening opaque geometry, the CPU can reconstruct logical actor checks from those hits and the shader loops. The last column compares the current count with an estimate using only actors that intersect each existing region. It excludes GPU helper lanes and list construction.

| Height · layout · fades | Copies | Tiles | MiB | Union px | Regions | Covered | Overlap | Deep | Checks in millions, current → regional |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1080-dense-2 | 78 | 1560 | 3.05 | 46818 | 1 | 59130 | 59130 | 0 | 0.37 → 0.37 |
| 1080-dense-9 | 351 | 7020 | 13.71 | 46818 | 1 | 59130 | 59130 | 59130 | 2.75 → 2.75 |
| 1080-partial-2 | 78 | 1560 | 3.05 | 70074 | 1 | 108597 | 9841 | 0 | 0.56 → 0.56 |
| 1080-partial-9 | 351 | 7137 | 13.94 | 172630 | 5 | 362591 | 139589 | 0 | 6.21 → 3.37 |
| 1080-spread-2 | 78 | 1950 | 3.81 | 117198 | 2 | 124764 | 0 | 0 | 0.94 → 0.47 |
| 1080-spread-9 | 381 | 10414 | 20.34 | 636444 | 9 | 596688 | 0 | 0 | 22.91 → 2.55 |
| 2160-dense-2 | 150 | 5550 | 10.84 | 169312 | 1 | 237797 | 237797 | 0 | 1.35 → 1.35 |
| 2160-dense-9 | 675 | 24975 | 48.78 | 169312 | 1 | 237797 | 237797 | 237797 | 10.38 → 10.38 |
| 2160-partial-2 | 150 | 5400 | 10.55 | 257520 | 1 | 436282 | 39918 | 0 | 2.06 → 2.06 |
| 2160-partial-9 | 675 | 24975 | 48.78 | 650983 | 5 | 1454344 | 562830 | 0 | 23.44 → 12.52 |
| 2160-spread-2 | 150 | 6975 | 13.62 | 429792 | 2 | 501746 | 0 | 0 | 3.44 → 1.72 |
| 2160-spread-9 | 732 | 37820 | 73.87 | 2342520 | 9 | 2399995 | 0 | 0 | 84.33 → 9.37 |

**Offscreen wall times.** Median / p95 in ms, averaging two 121-update processes in opposite case order after at least 30 settled updates. No timestamps or winner readbacks during these runs. Across the 56 cells the median absolute difference between repeated medians was 0.14 ms and the largest was 0.50 ms. Small differences need matched before/after runs.

| Size · layout | Fades | High Vulkan | High DX12 | Ultra Vulkan | Ultra DX12 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1080p · solo | 1 | 2.66 / 3.03 | 3.14 / 3.56 | 3.03 / 3.52 | 3.39 / 3.96 |
| 1080p · dense | 2 | 2.85 / 3.22 | 3.29 / 3.82 | 3.37 / 3.81 | 3.65 / 4.33 |
| 1080p · partial | 2 | 2.96 / 3.35 | 3.29 / 3.81 | 3.38 / 3.85 | 3.71 / 4.26 |
| 1080p · spread | 2 | 2.93 / 3.37 | 3.36 / 3.80 | 3.29 / 3.77 | 3.61 / 4.07 |
| 1080p · dense | 9 | 3.83 / 4.34 | 3.94 / 4.46 | 5.38 / 5.92 | 5.94 / 6.59 |
| 1080p · partial | 9 | 3.80 / 4.32 | 3.91 / 4.44 | 5.36 / 5.92 | 6.01 / 6.63 |
| 1080p · spread | 9 | 4.11 / 4.74 | 4.07 / 4.58 | 5.46 / 6.09 | 6.07 / 6.83 |
| 4K · solo | 1 | 6.79 / 7.28 | 7.60 / 8.26 | 7.16 / 7.70 | 7.43 / 8.12 |
| 4K · dense | 2 | 7.08 / 7.56 | 8.04 / 8.62 | 7.91 / 8.50 | 8.05 / 8.67 |
| 4K · partial | 2 | 7.08 / 7.66 | 8.12 / 8.87 | 7.75 / 8.33 | 8.15 / 8.86 |
| 4K · spread | 2 | 7.14 / 7.63 | 8.21 / 8.80 | 7.80 / 8.57 | 8.17 / 8.73 |
| 4K · dense | 9 | 8.71 / 9.22 | 9.01 / 9.75 | 11.23 / 11.84 | 11.47 / 12.10 |
| 4K · partial | 9 | 8.69 / 9.21 | 9.01 / 9.64 | 11.34 / 12.05 | 11.49 / 12.15 |
| 4K · spread | 9 | 9.41 / 10.01 | 9.36 / 10.04 | 11.55 / 12.27 | 11.71 / 12.42 |

**Review recommendation.** Try C first with nine actors, especially on Vulkan. At 4K the dense and partial cases copied exactly the same bytes in 675 commands despite very different overlap. The scattered case used 732 commands and 51% more bytes. CPU recording stayed under 0.08 ms, while GPU copy intervals reached 1.22–1.27 ms on Vulkan and 0.16–0.17 ms on DX12. The timings do not isolate bandwidth from synchronisation. Measure the entire frame and check DX12 for regressions before retaining a direct writer.

Reserve D for a cheap region-based trial with nine partially overlapping or scattered actors. At 4K it could remove 47% or 89% of logical checks respectively, but the entire standalone ordering pass took at most 0.31 ms. Dense stacks have no regional saving. Keep the pair shortcut and defer finer tile lists. Neither C nor D explains most of Ultra’s additional frame cost relative to High.

**Verification.** All 216 measured processes (112 wall, 56 split, 48 census) passed path checks, both boundaries and process recovery. Pilot runs are excluded. Logs under `target/gpu-benchmark/47-6c3a-f1a8762-*` use the RTX 5070 Ti, static DXC and release test binary SHA-256 `D665A37D9C3B86B8D5643034D3971F49C48622A09A3BF7BDB14AC8C228BC5705`. Peak sampled board growth was 2,048 MiB. Board changes at recovery ranged from −141 to +164 MiB. Formatting, locked workspace all-target checks, strict renderer Clippy and release renderer unit tests passed (301 passed, 145 ignored by default). All new instrumentation is test-only.

#### 6C.3b — C · Write winners directly

- [x] Test writing filtered samples from the [contour shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) directly into each actor’s compact page. Preserve all four MSAA samples, partial edge tiles and empty samples. Keep opaque and solo output unchanged.
- [x] Check both glow readers, binding limits and page lifetime. Publish only after every actor finishes. Reject incomplete output without exposing stale winners. Compare against row copies with glow off and with two selected actors.

**Implementation over `f7820e5`.** Both producers reuse the existing output binding. The contour and glow uniforms each gain 16 bytes for tile origin, packed tile dimensions and first sample. The contour writer keeps the original viewport addresses for neighbourhood, depth and raw winner reads. It translates stores into the actor’s 8 × 8 tile space, including clears, and skips writes outside it. This removes 675 or 732 row copies per frame in the dense or scattered nine-actor 4K fixtures. It saves no allocated winner memory. The scratch output stays available for opaque and solo presentation. Binding counts and admission limits stay unchanged.

The [selection shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/selection.wesl) treats missing tiles as empty when seeding and masking a single halo. A private pair saves both ownership masks before presentation. The producers validate actor order and opacity before recording. Each frame starts unpublished even when buffers are reused. Only the last private pass publishes the pages to standalone or mixed OIT.

**Whole-frame comparison.** Repeat the [6C.3a fixture](#6c3a--profile-copies-and-ordering) with the same release binary, running copy, direct, direct, copy and reversing scene order on alternate runs. Set `RWR_COPY_REFERENCE=1` for the old row copies and leave it unset for direct. Set `RWR_PAIR_GLOW=1` for the first two actors and leave it unset otherwise. The lit runs check that the paired pipeline is ready. Use `costs` with `{high|ultra}-{2160-spread-9|2160-dense-9|1080-partial-2}-wall` and the same supervisor limits. Each cell gives the mean of two run medians / mean of two p95s in ms, copies → direct, 121 serial updates per run.

| API | Size · layout · fades | Glow owners | High | Ultra |
| --- | --- | --- | ---: | ---: |
| Vulkan | 4K · spread · 9 | Off | 9.54 / 10.27 → 7.68 / 8.27 | 11.39 / 11.98 → 9.50 / 10.18 |
| Vulkan | 4K · dense · 9 | Off | 8.74 / 9.30 → 7.26 / 7.84 | 11.11 / 11.66 → 9.54 / 10.21 |
| Vulkan | 1080p · partial · 2 | Off | 2.86 / 3.32 → 2.75 / 3.15 | 3.20 / 3.60 → 3.11 / 3.58 |
| Vulkan | 4K · spread · 9 | Two | 9.90 / 10.62 → 8.02 / 8.71 | 11.85 / 12.60 → 9.86 / 10.47 |
| Vulkan | 1080p · partial · 2 | Two | 3.04 / 3.55 → 3.04 / 3.55 | 3.40 / 3.94 → 3.25 / 3.96 |
| DX12 | 4K · spread · 9 | Off | 9.06 / 9.78 → 8.33 / 9.05 | 11.31 / 12.30 → 10.64 / 11.49 |
| DX12 | 4K · dense · 9 | Off | 8.61 / 9.29 → 8.06 / 8.83 | 10.83 / 11.89 → 10.30 / 11.26 |
| DX12 | 1080p · partial · 2 | Off | 3.24 / 3.74 → 3.21 / 3.85 | 3.57 / 4.16 → 3.41 / 4.01 |
| DX12 | 4K · spread · 9 | Two | 9.36 / 10.10 → 8.73 / 9.34 | 11.52 / 12.48 → 10.69 / 11.78 |
| DX12 | 1080p · partial · 2 | Two | 3.59 / 4.19 → 3.41 / 4.02 | 3.57 / 4.21 → 3.54 / 4.09 |

All 80 timed processes passed route, boundary and recovery checks. Peak observed board growth was 2,095 MiB. Logs under `target/gpu-benchmark/47-6c3b-f7820e5-{off,lit}{copy,direct}*` use the RTX 5070 Ti and static DXC, test binary SHA-256 `B25ECB39C146FEF283A946F5A28A1DA5C971F8081E3B8E405F34C1E08032E85A`. The subsequent test cleanup isolates the old copy code and extends edge checks.

**Approved 1 January 2027.** Keep C for both profiles in the opt-in trial. With nine fades the median and p95 improved in both orders across all tested combinations. The mean median saving was 1.48–1.99 ms on Vulkan and 0.53–0.83 ms on DX12. Two-fade gains were smaller and sometimes reversed. High DX12 without glow rose from 3.74 to 3.85 ms at p95. These are end-to-end results and cannot separate transfer costs from barriers or cache effects.

**Verification.** The final release builds passed 14 supervised renderer and 18 offscreen viewer runs across Vulkan and DX12 (`-checks`, `-viewer`, `-pressure`). The [window test](../../../crates/bevy_voxel_anim/src/render/raster/fades/tests/capacity.rs) compared every saved sample and the final image against full-view row copies, including zero, one and two glow owners, odd edges and changing opacity. All 76 CPU comparisons including ties, glass and nine-layer replay stayed within one colour step. All 20 Stage 5 overlap images and four Ultra solo glow captures matched their approved hashes. Both backends recovered after the deliberate 4K binding refusal. Capacity, resize and Standard coverage checks passed. Locked workspace all-target checks, strict renderer Clippy and the release renderer suite passed (302 passed, 145 ignored by default). Interactive review remains separate.

#### 6C.3c — D · Restrict actor search by region

- [x] Start with the existing disjoint scissor regions. Retain the stable global indices of all actors intersecting each region. Keep the exact per-sample bounds and depth tests, the two-actor shortcut, mesh tie order and eight-key replay.
- [x] Include list construction, uploads and draw count in the cost. Compare against scanning all actors, especially when every actor overlaps. Try finer bands or per-tile lists only if broad regions still waste significant work. Keep the mixed mesh path as a correctness control until it has equivalent coverage information.

**Trial over `99cb465`.** Merge a 32-bit membership mask alongside each existing horizontal interval. Bit `i` always names the same global actor, even when its neighbours miss the scissor. Pass the mask as the first instance of the existing fullscreen triangle. Zero selects the ordinary scan for pairs, complete overlap, mixed mesh batches and views above 32 actors. This limits the optimisation only. There is no new transparency limit. Each region gains one CPU word, with no extra draw, GPU buffer, binding or separate queue write. The shader handles singletons directly, uses the pair shortcut for two members and visits set bits in stable order for larger subsets. Replay restarts from the original mask.

**Measurement.** Repeat the [6C.3a fixture](#6c3a--profile-copies-and-ordering) on the RTX 5070 Ti using the supervised static DXC release renderer tests and the same memory limits. Use `render::raster::fades::tests::profile::costs` with `{high|ultra}-{2160-spread-9|2160-partial-9|2160-dense-9|1080-partial-2}-{split|wall}`, glow off. Compare the retained C executable at `99cb465` (SHA-256 `8F0A56A6646FDCDA2169E3B7C93EE634BA1F14CFF5D2778A3C090BA76A55B5A3`) with C+D (`FDA7C8E74995D62CE13E917514184C2ADC72AE6EB827B667FC770AC0447B867E`). Set `RWR_COPY_REFERENCE=1` on each for the original row-copy baseline and D alone. The four-way spread runs used baseline, D, C, C+D and then the reverse order. Other layouts compared C and C+D in both orders. Reverse scene order on the return run.

Ordering is the median GPU time across 12 samples in a separate instrumented process for each case. Whole-frame columns show the mean of two run medians / mean of two p95s, each from 121 uninstrumented serial updates. All values are ms, C → C+D. The whole frame includes CPU preparation, command encoding and GPU work. These offscreen timings do not predict displayed FPS.

| API | Layout · fades | High ordering | Ultra ordering | High frame | Ultra frame |
| --- | --- | ---: | ---: | ---: | ---: |
| Vulkan | 4K spread · 9 | 0.298 → 0.171 | 0.301 → 0.173 | 7.70 / 8.37 → 7.55 / 8.23 | 9.71 / 10.37 → 9.45 / 10.06 |
| Vulkan | 4K partial · 9 | 0.178 → 0.168 | 0.182 → 0.172 | 7.35 / 8.11 → 7.29 / 8.01 | 9.72 / 10.38 → 9.73 / 10.35 |
| Vulkan | 4K dense · 9 | 0.175 → 0.178 | 0.186 → 0.182 | 7.29 / 8.01 → 7.33 / 8.00 | 9.74 / 10.45 → 9.65 / 10.27 |
| Vulkan | 1080p partial · 2 | 0.034 → 0.035 | 0.030 → 0.031 | 2.71 / 3.38 → 2.80 / 3.32 | 3.20 / 3.75 → 3.09 / 3.75 |
| DX12 | 4K spread · 9 | 0.300 → 0.212 | 0.299 → 0.213 | 8.37 / 8.90 → 8.30 / 8.91 | 10.50 / 11.11 → 10.43 / 11.12 |
| DX12 | 4K partial · 9 | 0.181 → 0.177 | 0.187 → 0.183 | 8.10 / 8.77 → 8.03 / 8.63 | 10.25 / 10.94 → 10.30 / 10.93 |
| DX12 | 4K dense · 9 | 0.183 → 0.189 | 0.186 → 0.194 | 8.06 / 8.66 → 8.13 / 8.75 | 10.30 / 11.05 → 10.20 / 10.85 |
| DX12 | 1080p partial · 2 | 0.034 → 0.033 | 0.040 → 0.040 | 3.40 / 4.04 → 3.22 / 3.68 | 3.44 / 3.91 → 3.35 / 3.84 |

With the older row copies, spread medians / p95s went from 9.47 / 10.13 to 9.33 / 9.93 on Vulkan High and 11.36 / 11.93 to 11.18 / 11.96 on Vulkan Ultra. DX12 went from 9.02 / 9.60 to 8.90 / 9.44 and 11.10 / 11.84 to 11.05 / 11.70 respectively. The 80 whole-frame and 32 ordering processes under `target/gpu-benchmark/47-6c3c-99cb465-{runs,gpu}*` passed the path, timing boundary and process recovery checks. Peak sampled board growth was 2,051 MiB.

**Interpretation.** All nine spread scissors reduced to one actor each. Four of five partial scissors used subsets, with the central band still scanning all nine. Dense and pair controls kept one draw and a full scan. For the spread case D cut ordering by about 42% on Vulkan and 29% on DX12. Median frame time improved in all eight paired spread comparisons, though DX12 p95 was essentially flat. Partial overlap saved just 0.004–0.010 ms in ordering despite the projected 47% reduction in actor checks. Reducing checks cannot remove the remaining sample, sorting and blending work.

**Approved 1 January 2027.** Keep C+D on both opt-in profiles for its repeatable spread benefit. Treat the pair and dense results as controls. Dense High medians increased by 0.04 ms on Vulkan and 0.07 ms on DX12, while Ultra decreased on both. Vulkan High pair medians rose by 0.09 ms, although the ordering measurement changed by less than 0.001 ms. Avoid attributing all frame variation to the shader. Defer finer bands, per-tile lists and expanding the mask. Revisit if a representative workload has enough partially overlapping fades to make ordering a material cost.

**Correctness.** The [regional test](../../../crates/bevy_voxel_anim/src/render/raster/fades/tests/capacity.rs) split ten differently coloured, equal-depth actors into two separated groups. Membership changed between frames with non-contiguous global ranks. All 20 comparisons against forced full scans matched byte for byte, including nine actors in one subset. The 32nd bit, complete masks and 33-actor fallback have CPU coverage. The largest live mask test used ten actors. All 76 CPU ordering comparisons including glass stayed within one colour step. Edge, glow, resize and capacity checks passed.

Sixteen supervised renderer processes and 18 viewer processes under `-checks`, `-viewer` and `-pressure` passed both boundaries and recovery. The 20 Stage 5 overlap captures and four Stage 6B solo glow images matched the approved references. Both APIs recovered from deliberate 4K binding rejection. Formatting, locked workspace all-target checks, strict renderer Clippy and the release renderer suite passed (303 passed, 146 ignored by default). No interactive review was run.

### 6D — Adoption benchmarks

**Method.** Use the [Stage 5 workload](#stage-5-method) on `bf1effe` with the retained 6C.3c release binaries. The viewer SHA-256 is `FB05D792BB0E9CF84F5C7F6A5AFB6141BAF510153797DD9CE9E2638D51A0FE73`. Run both routes from the same executable in fresh processes. Start with control then trial for each count. Reverse the entire order for the second pass. Keep both APIs serial and use the 6,144 MiB peak, 2,048 MiB resize and 2,048 MiB reserve settings for timing and zoom. Run the [Stage 5 renderer recovery checks](#stage-5-review) with the [original supervisor limits](#reproduction).

**Image checks.** Rechecked hashes under `target/gpu-benchmark/47-6c3c-99cb465-{viewer,pressure}` against the original Stage 5 overlap captures and Stage 6B solo-glow references. All 20 overlap images and four solo images matched. Reused the [same build’s](#6c3c--d--restrict-actor-search-by-region) edge, mixed glass and CPU ordering checks.

**Results · 1 January 2027.** RTX 5070 Ti, driver 617.42, 274 vanilla models and 560 clips. All 128 timing processes completed 121 consecutive synchronised updates each (15,488 total) with the requested routes, both boundaries and successful process recovery. Local evidence is under `target/gpu-benchmark/47-adoption-bf1effe-{forward,reverse,pressure,recover}`. The tables average the two per-process medians and the two per-process p95s separately. Entry shows the range across both runs. These are serial viewer update times with a GPU wait.

**Ordered trial · median / p95 in ms**

| Viewer | 0 partial | 1 partial | 2 partial | 9 partial |
| --- | ---: | ---: | ---: | ---: |
| High Vulkan 1080p | 4.24 / 4.90 | 3.57 / 4.35 | 3.89 / 4.76 | 3.94 / 4.59 |
| High DX12 1080p | 4.88 / 5.66 | 5.34 / 6.08 | 4.92 / 5.61 | 5.09 / 5.75 |
| Ultra Vulkan 1080p | 3.95 / 4.64 | 3.69 / 4.50 | 3.69 / 4.37 | 5.27 / 6.06 |
| Ultra DX12 1080p | 3.93 / 4.60 | 4.64 / 5.51 | 4.64 / 5.56 | 6.71 / 7.97 |
| High Vulkan 4K | 8.19 / 8.94 | 8.16 / 8.88 | 8.27 / 9.04 | 8.83 / 9.49 |
| High DX12 4K | 8.08 / 8.72 | 8.41 / 9.28 | 8.67 / 9.26 | 9.69 / 10.47 |
| Ultra Vulkan 4K | 7.63 / 8.32 | 8.52 / 9.28 | 9.31 / 10.02 | 11.07 / 11.86 |
| Ultra DX12 4K | 7.69 / 8.63 | 8.75 / 9.59 | 9.14 / 9.88 | 12.22 / 13.18 |

**Current default · median / p95 in ms**

| Viewer | 0 partial | 1 partial | 2 partial | 9 partial |
| --- | ---: | ---: | ---: | ---: |
| High Vulkan 1080p | 4.50 / 5.30 | 3.95 / 4.73 | 2.85 / 3.55 | 3.13 / 3.68 |
| High DX12 1080p | 4.74 / 5.49 | 5.02 / 5.72 | 3.07 / 3.86 | 3.47 / 4.12 |
| Ultra Vulkan 1080p | 3.77 / 4.46 | 3.85 / 4.52 | 2.56 / 3.10 | 3.22 / 3.91 |
| Ultra DX12 1080p | 3.96 / 4.57 | 4.55 / 5.42 | 2.50 / 3.26 | 3.60 / 4.53 |
| High Vulkan 4K | 7.68 / 8.74 | 7.96 / 8.75 | 3.49 / 4.15 | 5.63 / 6.37 |
| High DX12 4K | 8.16 / 8.93 | 8.40 / 9.07 | 3.55 / 4.20 | 5.94 / 6.58 |
| Ultra Vulkan 4K | 7.61 / 8.36 | 8.45 / 9.11 | 3.25 / 4.01 | 5.34 / 5.88 |
| Ultra DX12 4K | 7.76 / 8.69 | 8.66 / 9.68 | 3.22 / 3.77 | 5.66 / 6.31 |

At zero and one fade both routes use the existing fast paths. No trial frame in the measured window had a provider at those counts. The largest paired median change was +0.84 ms, with differences in both directions. Two passes cannot establish that small differences are repeatable. At two and nine fades the default switches to ordinary rendering without Standard outlines. Its lower cost comes with different output. Compare the trial with the [Stage 5 trial](#stage-5-timings) for the same requested appearance.

**Trial entry after opaque warm-up · ms**

| Viewer | 0 partial | 1 partial | 2 partial | 9 partial |
| --- | ---: | ---: | ---: | ---: |
| High Vulkan 1080p | 5.88–6.01 | 5.92–6.02 | 5.84–6.09 | 6.45–6.45 |
| High DX12 1080p | 5.94–6.51 | 6.08–6.46 | 6.74–7.61 | 8.47–9.39 |
| Ultra Vulkan 1080p | 5.10–5.20 | 5.56–5.86 | 5.87–6.01 | 7.54–8.47 |
| Ultra DX12 1080p | 5.42–6.05 | 6.62–6.72 | 7.20–7.52 | 12.15–12.23 |
| High Vulkan 4K | 8.33–8.91 | 10.21–10.36 | 12.35–12.61 | 13.49–14.06 |
| High DX12 4K | 8.79–9.22 | 13.54–13.65 | 14.41–14.57 | 16.84–18.69 |
| Ultra Vulkan 4K | 8.57–8.92 | 12.43–13.44 | 13.67–14.70 | 16.04–16.78 |
| Ultra DX12 4K | 9.63–9.95 | 14.46–14.52 | 14.92–15.14 | 18.28–19.57 |

**Variability.** For two High fades on DX12 at 1080p the median varied from 4.38 to 5.46 ms and p95 from 4.86 to 6.36 ms. This was the largest spread between trial overlap runs. The slowest individual overlap p95 was 10.74 ms on High and 13.31 ms on Ultra. Starting nine simultaneous fades at 4K could still exceed 16.67 ms on the first update. Startup itself was outside these timings.

**Settled wgpu allocations · control → trial in MiB**

| Viewer | 0 partial | 1 partial | 2 partial | 9 partial |
| --- | ---: | ---: | ---: | ---: |
| High Vulkan 1080p | 400 → 400 | 464 → 464 | 305 → 474 | 305 → 490 |
| High DX12 1080p | 419 → 420 | 485 → 487 | 323 → 496 | 323 → 512 |
| Ultra Vulkan 1080p | 375 → 375 | 440 → 440 | 271 → 451 | 271 → 470 |
| Ultra DX12 1080p | 389 → 390 | 458 → 458 | 286 → 471 | 286 → 495 |
| High Vulkan 4K | 1376 → 1376 | 1631 → 1631 | 995 → 1669 | 995 → 1724 |
| High DX12 4K | 1391 → 1391 | 1647 → 1647 | 1010 → 1685 | 1010 → 1741 |
| Ultra Vulkan 4K | 1255 → 1255 | 1512 → 1512 | 866 → 1552 | 866 → 1618 |
| Ultra DX12 4K | 1267 → 1267 | 1526 → 1526 | 879 → 1567 | 879 → 1641 |

**Pressure and recovery.** Sampled whole-board growth peaked at 2,382 MiB in the timing series and 2,700 MiB in the separate 4K zoom test. All eight additional processes passed the supervisor boundaries and process recovery. At 10 units all four zoom cases reported `Binding`, submitted all ten actors through fallback and restored native ordering on return to 100 units. High kept opaque-only F7 counts before and after rejection. The four renderer recovery checks restored both overlapping actors and the solo reference byte for byte. Both Ultra zero-budget refusals matched ordinary rendering.

### Checkpoint E — Default adoption

**Approved 1 January 2027.** Enable ordered fades by default on eligible High and Ultra viewer cameras.

- **High** — DX12 4K two-fade entry fell from 91.28 ms in Stage 5 to 14.41–14.57 ms. The 4K nine-fade medians fell from 41.79–42.69 ms to 8.83–9.69 ms.
- **Ultra** — All eight 4K solo entries across both routes and APIs stayed native on the first submitted frame. Nine-fade 4K medians fell from 48.04–49.37 ms to 11.07–12.22 ms.
- Keep existing limits, explicit recovery tests and the GPU-built indirect exception. These results cover one GPU and a controlled ten-actor workload. Keep an ordinary comparison route for troubleshooting. Agree on the viewer and CLI transition before changing defaults.

## Stage 7 — Production adoption

- [x] Enable ordering on eligible interactive High and Ultra cameras at startup. Keep timed benchmarks and exports separate. Preserve the existing memory limits and fallback paths.
- [x] Document the session-only `--no-oit-fades` comparison route. Keep `--oit-fades` and `--oit-pair` as hidden compatibility options.
- [x] Verify saved and explicit profiles, CLI conflicts, default and opt-out overlap behaviour, image parity and pressure recovery.

**Implementation · 1 January 2027.** The [viewer camera](../../../src/plugins/viewer/camera.rs) adds `MsaaOit` once on eligible High and Ultra views, including interactive LAB BENCH. Toggling proximity does not rebuild the camera. The [CLI](../../../src/cli/view.rs) resolves saved and explicit profiles before validating switches. The session opt-out inserts `DisableOitFades` and leaves solo fades available. It conflicts with either legacy switch. Camera eligibility, zero and solo fast paths, budgets and shaders are unchanged.

**Verification.** Build the viewer as in [Stage 1](#reproduction). Run the [sweeps](../../../src/plugins/viewer/tests/offscreen/colour/raster/sweep.rs) `oit_pair_fade` and `oit_pair_overlap` with default ordering and `mixed_model_fade` with the opt-out. Repeat the 4K `zoom` check on both profiles and Ultra `solo` on both routes. The historical `trial` label now means the shipping default and `control` requests the opt-out. All 20 supervised Vulkan and DX12 processes passed both boundaries and process recovery. All 20 overlap images and four solo-glow images matched the approved hashes. All four zoom cases reported `Binding` at 10 units, kept every actor and recovered on return. Logs are under `target/gpu-benchmark/47-default-6531f48-{viewer,pressure}`. See the [review log](#review-log) for the subsequent interactive sign-off.

`cargo fmt --all --check`, locked workspace all-target checks, the two focused CLI tests and the locked workspace suite passed (723 passed, 202 ignored by default). Standard viewer and CLI Clippy completed with warnings. Strict workspace and standalone catalogue Clippy remain blocked by existing findings in `hollowrwr` and `rwr_catalog`. Focused strict viewer checks also report existing lints, including the length of `start_configured`, which did not change.

## Future research — Deep stacks

Leave this work outside the adoption decision. Dense nine-actor ordering took 0.178–0.194 ms at 4K in [6C.3c](#6c3c--d--restrict-actor-search-by-region), roughly 2% of a frame in that fixture. First measure how many samples actually exceed eight hits in representative scenes. The letters below refer only to these follow-ups.

The [eight-key sorter](../../../crates/bevy_msaa_oit/src/mesh.wgsl) restarts at the beginning on the ninth hit. Grouped replay reads the stream once per group of eight. For 8, 9, 16 and 35 hits that means 8, 27, 41 and 184 successful key visits respectively, excluding misses and end checks. These are counts from the algorithm, not timings.

**Preferred order · A → D → B**

1. **A · Keep the ninth key.** Probe for a tenth. If the stream ends at nine, isolate the nearest key, sort the other eight with the existing network and blend the nearest last. Aim for nine successful visits instead of 27. Retain exact replay at ten and beyond. Check register pressure and the common one-to-eight path.
2. **D · Read opaque depth once per sample.** Test carrying the lane’s depth in the [voxel cursor](../../../crates/bevy_animated_pointclouds/src/render/raster/fades.wgsl) across candidates and replays. Check whether the compiler already reuses the load and whether eager reads cost more on sparse coverage.
3. **B · Remember actual contributors.** Build a per-sample actor mask during the first complete scan and skip misses on later scans. The scissor mask only describes possible coverage. A scan stopped at nine cannot classify unseen actors. Preserve global ranks, mesh traversal and the full-scan path beyond 32 actors.

**Other avenues.** C could stop front-to-back traversal at zero remaining transmission if it can avoid repeated nearest-key searches. Treat a 99.9% opacity cutoff as a separate approximate mode requiring explicit approval. E could try cooperative Vulkan subgroup and DX12 wave sorting for very deep stacks. Revisit [earlier replay results](plan_00025_compute_rasterisation.md) first and retain a portable fallback.

Compare each change separately on both APIs with shallow controls and 8, 9, 10, 16, 17 and 35 hits. Include ties, misses and intersecting glass. Check all four MSAA lanes against the CPU reference and preserve exact ordering without a fixed layer cap. Time ordering and whole frames separately.

## Review log

| Checkpoint | Evidence | Decision |
| --- | --- | --- |
| A · Reference and interface | [Stage 1 evidence](#stage-1-evidence--2bbd2ae) · [Viewer recovery](#viewer-fallback-and-recovery) | Approved 31 December 2026. Retain `FragmentProvider` and `ProviderView`, use one voxel provider per eligible view and start with two actors behind an opt-in. Preserve the zero- and single-fade fast paths and the independent two-ghost reference. |
| B · Native composition | Stage 3 over `0c0afa1` · 20 matched captures and 48 CPU comparisons across High and Ultra on Vulkan and DX12 | Approved 31 December 2026. Retain the opt-in provider for storage and pressure tests. Use controlled overlaps alongside ordinary LAB BENCH. |
| C · Capacity and replay | [Stage 4 results](#stage-4-results) over `14aa727` · 76 CPU comparisons and 20 matched viewer images | Approved 31 December 2026. Keep shared scratch, independent tiled winners, eight-key replay, existing budgets and whole-overlay rejection on overflow. Verify high-resolution demand in Stage 5. |
| D · Adoption | [Stage 5 review](#stage-5-review) · Visual pass on both profiles · 106 supervised runs | Approved 31 December 2026. Keep both profiles opt-in. Pursue prewarming, Ultra allocation reuse and narrower contour dispatch before reconsidering defaults. |
| 6C.3 · Winner storage and ordering | [Direct writes](#6c3b--c--write-winners-directly) and [regional search](#6c3c--d--restrict-actor-search-by-region) | Approved 1 January 2027. Retain C+D on High and Ultra. Defer finer region lists and wider masks. Default adoption remains open. |
| E · Default adoption | [6D](#6d--adoption-benchmarks) · `bf1effe` · 128 timing and eight pressure or recovery runs, 24 image hashes | Approved 1 January 2027 for both High and Ultra. Retain memory limits, fallback and a troubleshooting opt-out. |
| Production sign-off | [Stage 7](#stage-7--production-adoption) · Automated checks and user review | User approved the interactive viewer on 1 January 2027. Keep ordered fades enabled by default on High and Ultra. |
