# animatrwr — Multiple fading characters on High and Ultra

**Status** — Checkpoint C approved · Stage 5 next · 4× MSAA order-independent transparency (OIT) · Baseline `2bbd2ae`

**Handover** — Keep the trial opt-in. Checkpoint C approved the [Stage 4 recommendations](#stage-4-results). Run [Stage 5](#stage-5--verify-and-adopt) on both APIs at 1080p and 4K. Include close overlaps, binding pressure and the cost of copying narrow rectangles. The default viewer retains [Plan 41’s fallback](plan_00041_smooth_gpu_indirect_and_model_fades.md#wider-automatic-range).

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Qualify the existing two-ghost reference](#stage-1--qualify-the-existing-two-ghost-reference) | Complete · Checkpoint A approved |
| 2 | [Integrate the compositor](#stage-2--integrate-the-compositor) | Complete · 2C–D verified alongside Stage 3 |
| 3 | [Generalise the voxel provider](#stage-3--generalise-the-voxel-provider) | Complete · Checkpoint B approved |
| 4 | [Bound memory and replay deep stacks](#stage-4--bound-memory-and-replay-deep-stacks) | Complete · Checkpoint C approved |
| 5 | [Verify and adopt](#stage-5--verify-and-adopt) | Next · Checkpoint D |

## What we already have

[Plan 25 §9.4A–C](archive/plan_00025_compute_rasterisation.md#94ac-results) demonstrated two independently fading characters, intersecting limbs, a moving transparent pane and camera reversal. At 256 × 256 on Vulkan and DX12, the 15 full-frame comparisons per backend were within one 8-bit channel step of the CPU reference. The tilted pane had separate analytical probes. The experiment used two full-view reservations, half-opacity surfaces and Standard outlines.

The [retained fixture](../../crates/bevy_voxel_anim/src/render/raster/tests/ghosts.rs) prepares two independent Standard surfaces. Its [provider](../../crates/bevy_msaa_oit/src/experimental.rs) has two ways to present them.

| Scene | Existing implementation | Production work |
| --- | --- | --- |
| Fading characters alone | The provider’s standalone callback orders and blends the pair. | Extend the voxel-only resolve beyond two inputs without paying for mesh capture. |
| Fading characters and participating meshes | The mixed resolver interleaves voxel winners and captured mesh fragments at each MSAA sample. | Supply the same variable set of surfaces and preserve [Plan 37’s mesh limits](../../crates/bevy_msaa_oit/README.md#what-works). |

By default [High](../../crates/bevy_voxel_anim/src/render/indirect/standard.rs) rejects a second private draw. [Ultra](../../crates/bevy_voxel_anim/src/render/raster.rs) reserves one optional private pass. Both can fall back to [ordinary rendering](../../crates/bevy_voxel_anim/src/render/surface.rs) even if the silhouettes never touch. Sorting whole actors by distance can reverse the correct order on part of an intersection.

**Goal** — Remove actor count as a reason for fallback. Follow the [surface opacity contract](../../crates/bevy_voxel_anim/docs/render-architecture.md#surface-opacity-contract). Select each character’s nearest surface, including outline-only coverage, independently at each sample. Apply opacity once, order against other surfaces and participating fragments, then blend premultiplied linear colour before MSAA resolve. Two half-opacity characters over an opaque wall contribute 50% front, 25% rear and 25% wall.

## Stage 1 — Qualify the existing two-ghost reference

- [x] Run [`verify_bevy_ghosts`](../../crates/bevy_voxel_anim/src/render/raster/tests/ghosts/check.rs) alongside the hardware [`native_winners`](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit.rs) and [`intersections`](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit/live.rs) controls on Vulkan and DX12. Trace standalone and mixed routing separately. Check moving glass, opaque occlusion, coincident depths, crossing limbs and camera reversal against the CPU blend and analytical probes.
- [x] Compare approved hashes first. Preserve [Plan 42’s unresolved historical discrepancy](archive/plan_00042_renderer_research_cleanup.md#stage-3u--sparse-surface-controls) separately. Twelve older two-character captures differed from `b197176` before cleanup. Keep those references alongside the later passing controls.
- [x] Reproduce the [mixed camera test](../../src/plugins/viewer/tests/offscreen/colour/raster/sweep.rs) on High and Ultra. Place the snowman and panda 65 units apart at 115° vertical field of view. Move from the midpoint to X +6 at Z +10 and back. Compare automatic 20–40 and 15–30 with fixed 15–30 and disabled fading. Record admission, opacity, fallback and recovery.
- [x] Inventory the adapter’s fixed pair assumptions, shader bindings, view ownership, allocation lifetime and error paths. Record which checks use a full-frame CPU reference and which independently verify the winning geometry.

**Checkpoint A** — Confirm the reference and agree on the smallest provider interface to promote. Review any unexplained mismatches before changing the viewer.

### Stage 1 evidence · `2bbd2ae`

**Reference checks.** Untimed release runs on the RTX 5070 Ti, driver 617.42, 4× MSAA, linear HDR. Results below are per backend unless stated otherwise. The historical comparisons use [Plan 42 Stage 5](archive/plan_00042_renderer_research_cleanup.md#stage-5-results) logs from `target/renderer-cleanup/c4c7e11/runs/`.

| Check | Vulkan and DX12 outcome | Scope of the evidence |
| --- | --- | --- |
| Sparse surfaces and controls | All 40 captures across both backends matched the approved `9d93870` manifest, declared settings and input hashes. | Includes packed samples and resolved colours. Against the older `b197176` hashes, 12/12 single-character cases matched and 0/12 two-character cases matched. Leave that separate historical discrepancy open. |
| Compute pair · `ghosts` | All 15 full-frame comparisons passed within one 8-bit channel step. All 31 logged comparison records matched Plan 42. | The CPU reads both GPU winner pages. It independently checks ordering, opacity and blending, including ink. It cannot prove that each page chose the right voxel. |
| Crossing pane · `oit-wall` | All 12 RGBA8 probes exactly matched the compute pair, covering three positions, both camera directions and opaque or blended glass. | The compute test predicts the colours from the arm geometry. The hardware reference intersects the camera ray with the pane at each sample using captured cloud winners. This is not a full-frame comparison of tilted glass. |
| Hardware winners · `oit-native` | Both APIs matched the pinned BLAKE3 image hash `a1969f546e17edbff89f2583d513b710e12142c725979a77fe102589a80c8469`. | Includes outlines, instanced versus ordinary capture, interleaved depths, empty mesh bins, switching routes, overflow and recovery. |

The compute fixture checked three standalone frames (opposite views and a tie), eight mixed frames with moving glass or arms and four mixed character frames. Mixed images also matched the unrestricted dispatch. In the first cowboy/agent frame, 10,847 samples had one character nearer and 10,023 had the other nearer, with 615 ties. A single actor order fails within this frame.

The hardware reference logged the two cloud ordinals in reverse relative to Plan 42 on both APIs. Exchanging `Cloud(0)` and `Cloud(1)` in the comparison accounted for **all 48 lane records per backend**. Colours, depths and probe pixels were unchanged. [The reference](../../crates/bevy_voxel_anim/src/render/surface/tests/transparency.rs) enumerates region slots. Do not use those transient indices to break equal-depth ties in production. This observation does not explain the older sparse hash difference.

### Provider inventory

| Boundary | Existing behaviour | Implication for Stage 2 |
| --- | --- | --- |
| [Registration](../../crates/bevy_msaa_oit/src/experimental.rs) | One `ProviderView` per render view. The provider type supplies its shader, binding limits, mixed gather and standalone callback. The compositor owns group 0 and three storage bindings. | One provider can represent many actors. Register per view, never per actor. Keep the shader and layout stable and the data view-local. |
| [Compute pair](../../crates/bevy_voxel_anim/src/render/raster/tests/ghosts.rs) | Two `CameraPass` allocations, each with its own point and pose buffers. Both rasterise after opaque rendering. The provider bounds are the union of projected rectangles padded for ink. | Reuse existing production geometry and poses. Keep the two full-view buffers as a small correctness reference only. |
| [Pair shader](../../crates/bevy_voxel_anim/src/render/raster/tests/ghosts/provider.wgsl) | Group 1 bindings 0 and 1 read 8-byte depth and packed-colour winners in 8 × 8 tiles. The cursor visits exactly two surfaces before mesh fragments. Uniform opacity is fixed at 0.5. | Replace pair indices, hard-coded mesh offset and opacity with stable descriptors. Preserve per-lane opaque depth rejection and identical ties on both routes. |
| [Hardware adapter](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit.rs) | Already gathers a variable list of draws once per attempt, with per-draw fades, pooled scratch and a lazy standalone output. Mixed group 1 uses five storage buffers through binding 13. The fixture assumes one route and one point page. | Reuse its list and gather design. Check page boundaries and device limits before taking ownership. Move frame state off the global test route. |
| [Compositor routing](../../crates/bevy_msaa_oit/src/render.rs) | Retains output for consecutive mixed frames at matching size. Releases unused outputs. With no participating mesh, only standalone runs. Recoverable preparation errors can leave ordinary meshes plus separately blended clouds. Missing providers or invalid attachments can skip the overlay. Pool overflow suppresses the participant overlay. | Decide fallback before excluding actors. Report failed frames and verify recovery. Delayed diagnostics cannot establish success for the current frame. |

### Viewer fallback and recovery

The extended [mixed camera test](../../src/plugins/viewer/tests/offscreen/colour/raster/sweep.rs) ran 24 stops per profile and API on the same warmed camera. A temporary trace after the distance calculation in [surface extraction](../../crates/bevy_voxel_anim/src/render/surface.rs) recorded both actors’ factors before routing. All four release runs agreed. These are extracted opacity values and submission reports, not pixel measurements. The trace was removed. The test retains the three camera policies and route assertions.

| Policy | Midpoint · snowman / panda | X +6 · snowman / panda | Route at +6 → return |
| --- | --- | --- | --- |
| Automatic reach | 78.423% / 100% | 99.963% / 96.534% | Two compute-direct draws → native with one partial |
| Fixed 15–30 | 100% / 100% | 100% / 96.534% | Native with one partial → native opaque |
| Disabled | Both opaque | Both opaque | Native opaque throughout |

Both actors remained admitted. At X +6, their axes were 39.778 and 28.324 units away. Even a nearly opaque snowman triggers the second-partial rule. High lost Standard and compaction with no draw error. Ultra reported `Subject`, zero composed actors and two billboards. Both recovered at the midpoint without rebuilding the camera. Preserve the actual fade curve when removing this restriction.

**Build qualification.** The default debug viewer passed Vulkan High and Ultra and DX12 High. DX12 Ultra reported `Device` before reaching the test and the supervisor recovered. The [device gate](../../crates/bevy_voxel_anim/src/render/raster.rs) checks multiple features and limits, so this report alone cannot identify the missing capability. Rebuilt with static DXC and repeated all four combinations in release. All 96 stops passed. Use this configuration for the matched matrix.

### Reproduction

Use the [GPU supervisor](../skills/benchmark-lab-bench/SKILL.md) with the installed vanilla `RWR_DIR`, `RWR_CAMERA_HDR=1`, and process-local [ATL setup](archive/plan_00025_compute_rasterisation.md) where needed. Build each suite separately.

```powershell
cargo test --locked -p bevy_voxel_anim --lib --release --features bevy/statically-linked-dxc --no-run
cargo test --locked -p animatrwr --lib --release --features static-dxc --no-run
python -B tools/gpu-benchmark/supervise.py --case $case --backend $api --output $freshDir --peak-mib 4864 --resize-mib 1024 --reserve-mib 2048 --deadline 300 -- $testExe --ignored --exact --nocapture --test-threads=1 $fullTestName
```

Use `--list --ignored` on each executable to find the full names. Run each case separately on Vulkan and DX12. Local logs are under `target/gpu-benchmark/47-1-2bbd2ae/` for renderer and debug viewer checks and `47-1-2bbd2ae-release/` for the release viewer. All 22 release processes passed and recovered. Peak sampled board growth was 477 MiB. No performance claim.

- First run `sparse_surfaces_match_hardware` with `single,256,256,8` and `overlap,513,387,8`. Run `surface_controls` with `single,odd,MODE,check` for region, compacted-region, masked and compacted-masked. Use `API/FILTER/CASE` directories with commas replaced by hyphens in the directory name only.
- Compare with `experiments/renderer-cleanup/9d93870/baseline.json` using the [capture helper](../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures), `experiments/plan47/2bbd2ae/sparse-settings.json` and vanilla `clips=soldier_animations.xml` and `cowboy=soldier_cowboy_pink.xml` inputs. The initial bytes-only check omitted the inputs. Use `sparse-verified.json` for the complete comparison. Check older per-pass hashes separately under `experiments/gpu-benchmark/parity-small-b197176/`.
- Run `verify_bevy_ghosts` as `ghosts`, `native_winners` as `oit-native` and `intersections` as `oit-wall`. For `mixed_model_fade`, set `RWR_VIEW_PROFILE` to `high` or `ultra` with case `camera-high` or `camera-ultra`.

After removing the temporary trace, the locked viewer, CLI and renderer suites passed 564 tests with 178 ignored by default. Both supervised Vulkan debug camera cases passed again under `target/gpu-benchmark/47-1-2bbd2ae-clean/`. Formatting passed. Viewer Clippy reported existing warnings and none in the changed sweep.

### Checkpoint A recommendation

Keep the existing `FragmentProvider` and `ProviderView` boundary private to this workspace. Start with a viewer opt-in for two actors, using one voxel provider per view and the existing standalone and mixed callbacks. Let the voxel renderer own actor identity, opacity, coverage and winner buffers. Let the compositor own mesh capture, ordering and replay. Keep the test pair independent as the reference. Verify stable ties under reordered inputs before generalising the adapter. Defer public API changes and the wider rollout until the integration checks pass.

## Stage 2 — Integrate the compositor

- [x] **2A** — Move `bevy_msaa_oit` into production dependencies and register `MsaaOitPlugin` once in the viewer. Keep the compositor independent of voxel types. Keep standalone voxel consumers functional without requiring the host to install the plugin.
- [x] **2B** — Use the existing [fragment provider interface](archive/plan_00037_unified_transparency.md#5e-results) to connect one voxel provider per eligible view. Start with the verified pair behind an explicit trial selection. Keep CPU readbacks and test fixtures out of the frame loop.
- [x] **2C** — Check HDR colour, sampleable opaque depth, 4× MSAA, storage bindings, pipeline readiness and memory before taking ownership. Submit a complete view through exactly one route. Preserve ordinary rendering on rejection and report the reason. Check that removing a participant or camera releases its state.
- [x] **2D** — Verify standalone and mixed callbacks are mutually exclusive. Only opted-in meshes share OIT ordering. Keep non-participants on Bevy’s ordinary path and avoid duplicate draws.

### 2A — Viewer registration · `b8bd840`

[ViewerPlugin](../../src/plugins/viewer/mod.rs) installs `MsaaOitPlugin` for both interactive and offscreen viewers unless the host already installed it. The [voxel crate](../../crates/bevy_voxel_anim/Cargo.toml) can use the provider interface in production without installing the plugin itself. Photographrwr keeps its existing host. No camera requests OIT and no mesh participates by default.

- `cargo check --workspace --all-targets --locked` and `cargo fmt --all --check` passed. `cargo test --workspace --locked` passed 712 tests with 189 ignored. [Registration checks](../../src/plugins/viewer/tests.rs) cover standalone playback, a host with OIT installed and default camera opt-out across grid switches. Cargo warned that the voxel crate only consumes the new dependency in tests until 2B connects the provider.
- Repeated the Stage 1 supervised `mixed_model_fade` checks with the debug workspace test executable on Vulkan High and Ultra. All 48 stops passed, including the two-draw fallback at X +6 and return to native rendering. Both processes recovered with no stop reason. Peak sampled board growth was 477 MiB. Logs are under `target/gpu-benchmark/47-2a-d948290/vulkan/`. DX12 and live viewer checks were deferred to provider integration.
- Both strict Clippy commands in the [verification matrix](../../README.md#rust-and-clippy-checks) failed on existing findings in `hollowrwr`, `rwr_data`, `bevy_rwr_assets` and `rwr_catalog`. Focused `cargo clippy --locked -p bevy_msaa_oit -p bevy_voxel_anim -p animatrwr --lib --bins --tests --no-deps` completed with existing viewer and CLI warnings. None pointed at changed lines.

### 2B — Ultra pair trial

Working tree over `b8bd840`. The hidden session flag `--oit-pair` requires the Ultra viewer. It leaves timed benchmarks, F12, Photographrwr and saved preferences alone. To review, enter LAB BENCH with X and cross between the snowman and panda. The second command is the original control.

```powershell
cargo dev -- view soldier_snowman -a running --graphics ultra --oit-pair
cargo dev -- view soldier_snowman -a running --graphics ultra
```

The pair provider at `0c0afa1` runs only for two visible partial actors on an eligible full-target camera. Each actor uses its own Standard pass with shared point and pose inputs. The pair shader reads both independent winner pages and the actual fade uniforms. At each sample it rejects occluded winners, applies opacity once and orders by reverse depth with main-entity rank breaking ties. No extra winner copy, CPU readback or test fixture enters the live path. Without participating meshes the pair blends directly. With participating meshes it feeds the same keys into mixed ordering.

**Scope.** Zero and one partial actor retain existing presentation. Three or more partial actors and two simultaneously glowing partial actors still fall back. The viewer has one selected actor. High reuses one attachment set and needs a separate retention step in Stage 3. For 2C check first-use pipeline creation, resource pressure, lost or rejected attachments, camera removal and provider transitions. A submission count alone cannot prove successful mixed presentation after a late rejection.

**Verification.** `cargo test --workspace --locked` passed 714 tests with 191 ignored by default. Strict renderer Clippy passed. The [supervised sweep](../../src/plugins/viewer/tests/offscreen/colour/raster/sweep.rs) uses the Stage 1 setup with `RWR_VIEW_PROFILE=ultra`. Run `oit_pair_fade` and `oit_pair_overlap` separately, giving the latter a fresh `RWR_CAMERA_OUTPUT`. Repeat `mixed_model_fade` on both High and Ultra as controls.

Vulkan debug passed all four runs under `target/gpu-benchmark/47-2b-b8bd840/vulkan/`. At X +6 the trial reported two partial actors composed and zero billboards. Both controls retained two ordinary draws. All 24 stops per sweep passed. The overlapping cowboy and panda used a fixed 0–200 range. With 25.82% front opacity, 16,641 interior pixels matched the linear blend of the opaque front and faded rear controls within 0.015 per channel. A 50% red pane passed the centre probe. Removing it restored the full frame byte for byte. All processes recovered, with at most 486 MiB sampled growth. These checks cover routing and selected pixels. They do not independently prove every sample winner or measure performance.

**Release cross-check.** Repeated all four cases per API with the Stage 1 static-DXC release command and supervisor budget (4,864 MiB peak, 1,024 MiB resize, 2,048 MiB reserve). All eight processes passed both boundaries and recovered. Peak sampled growth was 486 MiB on Vulkan and 442 MiB on DX12. See `target/gpu-benchmark/47-2b-b8bd840-release/{vulkan,dx12}/`. Both backends reproduced the route counts, 16,641 overlap checks and exact restoration within each API.

For 2D, keep the cross-backend difference visible. Comparing all 800 × 600 RGBA8 pixels in `ultra-oit_pair_overlap/captures/`, front and rear controls matched exactly. Four pixels differed in the pair and 7,259 with glass. Every difference was one 8-bit RGB step lower on DX12. Alpha matched. The cause remains unverified. Keep separate backend hashes when comparing future runs.

Formatting and the locked all-target workspace check passed. Focused viewer Clippy returned to its 2A warning counts. The workspace-wide strict failures recorded in 2A remain out of scope. Interactive review is pending.

### 2C and 2D · verified with Stage 3

[Camera validation](../../crates/bevy_msaa_oit/src/lib.rs) filters invalid requests before extraction. The [mesh phase](../../crates/bevy_msaa_oit/src/render.rs) checks the actual attachments and claims participating draws only after preparing a complete route. The voxel side checks full-target HDR, 4× MSAA, sampleable depth, provider limits, projected storage, actor membership and producer readiness. A failed voxel producer leaves the mixed callback an empty descriptor instead of stale winners. [Ultra](../../crates/bevy_voxel_anim/src/render/raster.rs) reports the admission issue. [High](../../crates/bevy_voxel_anim/src/render/indirect/standard.rs) retains its ordinary fallback and the trial logs admission failures.

The [regression](../../crates/bevy_voxel_anim/src/render/raster/fades/tests.rs) forces an invalid one-byte mesh pool. Both actors return to ordinary draws and restoring the request restores the image. The unmarked pane contributes 50% red once. Marking it switches to shared ordering. Removing it from a one-fade view releases the provider. Despawning the camera releases its pages. These checks do not simulate device loss, a late attachment change or exhaustion during fragment capture. Retain the existing mixed failure diagnostics and exercise pressure and recovery in Stage 4.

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

The [provider](../../crates/bevy_voxel_anim/src/render/raster/fades.rs) orders visible partial draws by main entity. Each descriptor records padded projected bounds, opacity and an offset into a shared buffer of 8-byte Standard winners. Stage 3 retained whole 8-pixel tile rows in one GPU copy per character. Stage 4 narrows the saved rows. Both producers finish a character’s glow field before moving to the next one. The two selected glow owners have independent coverage masks and do not limit the list of fades.

The [shader](../../crates/bevy_voxel_anim/src/render/raster/fades.wgsl) orders each of four samples independently. Standalone presentation uses a pair shortcut or repeated selection. Mixed presentation feeds the same keys to mesh sorting and replay. One actor joins mixed ordering only for visible participating geometry. No provider is needed for zero fades. Hardware attachments remain reusable on High. Ultra still reserves independent passes and charges the saved winners against its budget. Exact-size buffers and full-width strips can be expensive as coverage changes. Measure that in Stage 4.

**Viewer comparison.** With the Stage 1 static-DXC commands and budgets, run `oit_pair_fade`, `oit_pair_overlap` and the unchanged `mixed_model_fade` control with each profile and API. All 12 processes passed and recovered. Peak sampled board growth was 495 MiB on Vulkan and 441 MiB on DX12. At X +6 High retained Standard and Ultra composed both actors. Both controls fell back. Each overlap checked 16,641 foreground interiors at 25.82% opacity. All 20 RGBA8 captures matched the corresponding Stage 2B Ultra SHA-256 on the same backend, including glass and restoration. Keep the existing cross-backend rounding observation. Logs and captures are under `target/gpu-benchmark/47-3-0c0afa1-release/`.

**Independent composition check.** Run `render::raster::fades::tests::verify_fade_stack` from the Stage 1 renderer test binary with each API and profile. The [fixture](../../crates/bevy_voxel_anim/src/render/raster/fades/tests.rs) reads the saved Standard winners only in tests. It sorts each of the four samples on the CPU, blends linear colours with each actor’s own opacity and the analytical glass plane, then compares the resolved 256 × 256 frame. This verifies ordering and blending given the saved winners. The earlier single-actor and two-ghost controls remain the check on producer behaviour.

- All four final runs in `target/gpu-benchmark/47-3-0c0afa1-ties/` recovered. Across 48 full-frame comparisons the largest difference was one 8-bit channel step. The crossing pair reversed front actor within 516 individual pixels. Reversing spawn order passed the same CPU ordering rule. Tests include three coincident winners with different colours, nine overlapping actors with and without glass, and one fading actor with glass.
- Two glow owners changed the three-actor image without losing the third actor’s descriptor. Removing both glows restored the clean frame byte for byte. Compare glow appearance interactively. The CPU reference excludes the halo itself.
- `cargo test --workspace --locked` passed 715 tests with 192 ignored by default. The last additions to the ignored GPU fixture ran separately as above. Formatting, all-target workspace check and strict Clippy for both rendering crates passed. Viewer Clippy retained existing warnings. The viewer runs used the offscreen host. A CLI startup regression test also checks the trial resource on High and Ultra, with and without the flag. No timings yet.

**Interactive review.** The user confirmed LAB BENCH works but could not confirm simultaneous fades in the ordinary grid. [Grid centres](../../src/plugins/viewer/stress_test.rs) are 65 units apart. Two centred [default fade ranges](../../crates/bevy_voxel_anim/src/proximity.rs) reach only 30 units each, leaving a 5-unit gap. Automatic reach can extend the outer distance to 40 units. The supervised snowman and panda crossing confirmed two partial actors at X +6.

**Checkpoint B** — Review High and Ultra against the same per-sample reference. Confirm both routes preserve the rear character and never reveal a character’s own interior.

## Stage 4 — Bound memory and replay deep stacks

- [x] Measure surface storage, compositor output and fragment scratch separately. Avoid a full viewport allocation per character. Start with [sparse independent winners](archive/plan_00035_surface_storage.md). Compare [regeneration on demand](archive/plan_00025_compute_rasterisation.md#94f4-results) if storage dominates.
- [x] Restrict work to occupied tiles. Consider grouping disjoint coverage only with conservative bounds including ink and glow. Require proof of depth separation before using a whole-actor order.
- [x] Reuse [exact replay](archive/plan_00037_unified_transparency.md#deep-mesh-stacks) for deeper stacks. Extend [`native_stack`](../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit/limits.rs) to test below, at and above the eight-key window with ties and interleaved mesh fragments. Distinguish sort capacity from capture pool exhaustion. Retry bounded batches or reject the complete result on resource failure. Never silently truncate layers.
- [x] Exercise sparse and dense crowds, repeated zoom, two cameras, resizing and forced pressure. Measure peak and retained memory, replay count, recovery and the cost of extra passes.

### Storage and replay trial · `14aa727` plus changes

Both producers preserve four independent 8-byte depth and colour winners per pixel in [8 × 8 tiles](../../crates/bevy_voxel_anim/src/render/raster/fades.rs). Copy only the tile rectangle for each padded projection. The previous layout saved the full viewport width. A full-width rectangle still needs one copy. Narrow rectangles use one copy per tile row. Each actor adds a 24-byte descriptor and each view has one 24-byte empty descriptor for failed publication. Admission includes old and replacement buffers. High limits the pool to one storage binding and Ultra charges it against the aggregate raster budget as well. The effective device buffer limit still applies to every allocation.

High reuses two 4× R32Uint attachments, one 4× Depth32Float attachment and the filtered output. For two or more partial actors Ultra now reuses the depth snapshot and raw and filtered planes in command order. Each pass finishes its glow work and saves its winners or presents its opaque result before those planes change. Keep uploads, tile lists and capacity feedback separate. Each camera owns its own scratch. Camera attachments count once per view.

The standalone pass scissors disjoint bands of the union. Mixed CPU bins include the individual rectangles and all mesh tiles. Bounds include 10 px of ink padding and fall back to full coverage at the camera plane. Glow has independent padded fields. These are conservative screen bounds, so holes inside a rectangle still cost work. Producer passes still visit the viewport. No whole-actor depth order or shared winner identity is assumed.

**Replay.** Keep the pair shortcut. With three or more actors the standalone fragment shader uses the [same eight-key sort and grouped replay](../../crates/bevy_msaa_oit/src/mesh.wgsl) as the mixed compute resolve. At the ninth key, rescan the original winners in groups of eight, advancing past the last depth and stable rank. The ninth key costs two complete scans after detection. Opacity is applied once per actor per sample.

The independent `native_stack` fixture uses cases `oit-stack-7`, `oit-stack-8`, `oit-stack-9` and the original `oit-stack` for 33 contributors, including one front pane. All four matched across APIs, including the original 32-cloud BLAKE3 digest. The [integrated fixture](../../crates/bevy_voxel_anim/src/render/raster/fades/tests.rs) puts the pane through the actors, checks individual sample ordering and counts replay-eligible samples from the saved winners. These counts come from the CPU reference, with no GPU counters in the hot path.

**Memory.** Nine paused instances of the running pink cowboy, 256 × 256 and 4× MSAA. Count logical buffer payloads separately from driver allocations. The [capacity fixture](../../crates/bevy_voxel_anim/src/render/raster/fades/tests/capacity.rs) checks the live page buffers and [Ultra inventory](../../crates/bevy_voxel_anim/src/render/raster/audit.rs). The High and mixed scratch figures below follow the allocation descriptors.

| Allocation | Payload and lifetime |
| --- | --- |
| Winners and descriptors on either path | 8.16 MiB coincident at Z 100, 2.13 MiB in a 3 × 3 grid at Z 225 and 2.52 MiB at Z 180. Peak page charge during replacement was 10.29 MiB. Nine full planes would take 18 MiB. |
| [High producer](../../crates/bevy_voxel_anim/src/render/indirect/standard/filter.rs) | 3 MiB of attachments plus 2 MiB of output per live view, excluding small uniforms and paint. |
| Ultra producer | 10.13 MiB including pass data, excluding 4.25 MiB of camera attachments and 164 KiB of shared inputs. Sharing three planes removes 8 × 5 MiB from the previous calculated 50.13 MiB scratch for this scene. |
| [Mixed output and mesh scratch](../../crates/bevy_msaa_oit/src/gpu.rs) | One 2 MiB output plus an 8-byte status slot. Default fragment nodes take 256 KiB. The single-tile path needs 5,128 bytes for heads and control data, plus 3 KiB of origins for 256 tiles, geometry and 4 bytes of status readback. Standalone needs none of these. |

Two Ultra cameras held 4.74 MiB of pages. Resizing the second from 384 × 256 to 512 × 384 charged 9.66 MiB including replacements and settled at 7.06 MiB with 30.48 MiB of raster scratch. The first image stayed identical. High has one live indirect remap. Two live High cameras use ordinary draws together and skip page reservations. Both routes restored the original image and 2.13 MiB of pages when the second camera closed. Removing the final camera released the page charge. A forced Ultra budget below the page cost rejected the view and restoring the budget reproduced the image.

Stored winners can dominate High's incremental cost near the camera. [The matched regeneration trial](archive/plan_00025_compute_rasterisation.md#94f4-results) found repeated reconstruction expensive for deep overlap. Nine clouds with 26 panes cost an extra 2.40 ms on Vulkan and 5.51 ms on DX12. Keep stored winners here. Revisit reconstruction only if the Stage 5 high-resolution evidence justifies the extra traversal. No new regeneration timings in this stage.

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

- [ ] Use [supervised comparisons](../skills/benchmark-lab-bench/SKILL.md) on Vulkan and DX12 at 1080p and 4K. Compare zero, one, two and many partial actors against the current viewer. Separate cold entry from steady-state median and p95. Verify that ordinary scenes avoid extra OIT allocations and dispatches.
- [ ] Review moving LAB BENCH overlaps, automatic and explicit fades, glow, settings changes and camera reversal. Check High visibility telemetry, Ultra admission, F12 and Photographrwr isolation. Leave GPU-built indirect dithering in Plan 41.
- [ ] Replace count-based fallback assertions with native overlap and recovery checks after parity passes. Retain forced-failure controls and the two-ghost oracle. Update the renderer architecture, supported mesh scope and crate documentation.

**Checkpoint D** — Decide on High and Ultra adoption separately after visual review, performance and recovery checks. Record any remaining limits.

## Review log

| Checkpoint | Evidence | Decision |
| --- | --- | --- |
| A · Reference and interface | [Stage 1 evidence](#stage-1-evidence--2bbd2ae) · [Viewer recovery](#viewer-fallback-and-recovery) | Approved 31 December 2026. Retain `FragmentProvider` and `ProviderView`, use one voxel provider per eligible view and start with two actors behind an opt-in. Preserve the zero- and single-fade fast paths and the independent two-ghost reference. |
| B · Native composition | Stage 3 over `0c0afa1` · 20 matched captures and 48 CPU comparisons across High and Ultra on Vulkan and DX12 | Approved 31 December 2026. Retain the opt-in provider for storage and pressure tests. Use controlled overlaps alongside ordinary LAB BENCH. |
| C · Capacity and replay | [Stage 4 results](#stage-4-results) over `14aa727` · 76 CPU comparisons and 20 matched viewer images | Approved 31 December 2026. Keep shared scratch, independent tiled winners, eight-key replay, existing budgets and whole-overlay rejection on overflow. Verify high-resolution demand in Stage 5. |
| D · Adoption | | |
