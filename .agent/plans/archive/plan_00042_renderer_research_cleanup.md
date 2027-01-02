# animatrwr — Archive renderer research and retain regression coverage

**Status** — Archived 29 December 2026 · Complete · [Checkpoint A approved](#restoration-results) · [Checkpoint B approved](#checkpoint-b-evidence--3aa3ad) · [Checkpoint C approved](#stage-5-results) · Baseline `9e86b55`

**Archive tags** — `renderer-research-9e86b55` preserves the baseline, `renderer-research-8a0f4b2` the pre-4B regression suite and `renderer-research-26fe289` the signed-off branch history. All three are on origin. The final tree matches `dbabd3d` on main.

> **Open issue — two-character reference.** All 12 two-character capture hashes already differed from the `b197176` reference before [Stage 3U](#stage-3u--sparse-surface-controls). All 12 single-character hashes matched. The cause remains unknown. Preserve the historical reference for investigation. All 40 captures were byte-identical before and after 3U.

Make [the renderer](../../../crates/bevy_animated_pointclouds/src/render) easier to navigate and maintain. Preserve the experiments in a reproducible source snapshot **(A)** and keep a smaller, permanent regression suite beside the code it protects **(C)**. Defer a [separate research crate (B)](#future-research) until a new experiment needs it.

Aim to remove **30,000–40,000 net Rust source lines** in 4B across `crates/bevy_voxel_anim/src`. Preserve the camera, fallback and lifetime checks used to qualify [Ultra](../plan_00027_point_cloud_render_strategies.md#stage-26--build-ultra-into-every-release). Report any shortfall with the live dependencies that justify it.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| [1](#stage-1--classify-the-research) | Inventory and coverage map | Complete |
| [2](#stage-2--preserve-the-source) | A · Verified source archive | Complete · Checkpoint A approved |
| [3](#stage-3--rescue-the-regression-suite) | C · Shallow tests and shared fixtures | [3A](#stage-3a--plugin-regressions), [3B](#stage-3b--shared-admission), [3C](#stage-3c--contour-and-effect-interfaces), [3D](#stage-3d--raster-coverage-and-depth-priority), [3E](#stage-3e--subgroup-compatibility), [3F](#stage-3f--view-admission-and-routing), [3G](#stage-3g--resident-inputs-and-resolution), [3H](#stage-3h--opaque-scene-depth), [3I](#stage-3i--scene-composition-and-fading), [3J](#stage-3j--mixed-scene-binning-and-tile-lists), [3K](#stage-3k--indirect-tile-queues), [3L](#stage-3l--stored-and-regenerated-winners), [3M](#stage-3m--tile-masks-and-compact-lists), [3N](#stage-3n--surface-projection-and-motion), [3O](#stage-3o--culling-and-depth-rejection), [3P](#stage-3p--scale-and-atlas-admission), [3Q](#stage-3q--million-point-workloads), [3R](#stage-3r--strategy-profiles), [3S](#stage-3s--surface-overlap-and-visibility), [3T](#stage-3t--surface-review-controls), [3U](#stage-3u--sparse-surface-controls), [3V](#stage-3v--motion-admission-and-retry-limits), [3W](#stage-3w--streaming-surface-readback), [3X](#stage-3x--motion-budgets-ordering-and-resize), [3Y](#stage-3y--mesh-intersections-and-sample-ordering) and [3Z](#stage-3z--native-winners-and-msaa-oit-routing) complete · Checkpoint B approved |
| [3](#stage-3--rescue-the-regression-suite) | C · Remaining surface controls | [3AA](#stage-3aa--mixed-capture), [3AB](#stage-3ab--tiled-resolve-and-export), [3AC](#stage-3ac--live-mesh-batching), [3AD](#stage-3ad--outline-references) · Checkpoint B approved |
| [4A](#4a--retire-profiling-filters) | Retire 19 historical filters and preserve three culling checks | Complete |
| [4B](#4b--retire-historical-implementations) | Remove historical implementations and keep production regressions | [Complete](#4b-results) · 34,224 fewer Rust code lines |
| [4C.1](#4c1--retire-isolated-fixtures) | Retire isolated fixtures and preserve useful assertions | [Complete](#4c1-results) |
| [4C.2](#4c2--simplify-wesl-variants) | Remove unselected shader branches | [Complete](#4c2-results) |
| [4C.3](#4c3--review-remaining-surface-experiments) | Consolidate surface controls and reconcile coverage | [Complete](#4c3-results) |
| [5](#stage-5--verify-and-review) | Behaviour, coverage and maintenance comparison | [Complete](#stage-5-results) · Checkpoint C approved |

## Initial survey

Tokei counted 77,441 Rust source lines under `bevy_voxel_anim/src`. Cargo dependency files showed that ordinary library builds excluded both test trees. The five implementation files for skinning and surfaces contained 1,618 Rust source lines, including some test-only helpers.

| Test tree | Rust files | Rust SLOC | Regular tests | Ignored tests |
| --- | ---: | ---: | ---: | ---: |
| Skinning and dispatch | 122 | 31,675 | 100 | 114 |
| Surface | 112 | 29,174 | 119 | 90 |
| **Combined** | **234** | **60,849** | **219** | **204** |

The trees also contain 75 shader files. Two nested branches, `standalone/raster` and `sparse_trial`, account for 51,195 Rust source lines. Removing 40,000–50,000 lines might be possible. Let coverage determine the outcome. The expected benefits are easier navigation, smaller test builds and fewer dependencies between experiments. Measure any build improvements separately. No runtime speedup is assumed.

## Stage 1 — Classify the research

- [x] Record the clean revision, toolchain, feature sets, Tokei counts and compiler dependency files. List regular and ignored tests by fully qualified name for ordinary and `visibility-probe` builds. Save local evidence under `target/renderer-cleanup/<revision>/`.
- [x] Map each test or related family to the behaviour it checks, owning plan, fixtures, shaders and consumers. Mark **keep**, **move**, **replace**, **archive** or **unresolved**. Give every replacement a named successor. Keep unresolved cases in place.
- [x] Trace `use super::*`, private access, relative shader includes and test-only hooks. The raster trials borrow screenshot, fade and memory admission helpers from surface tests. Check the [MSAA OIT integration](plan_00037_unified_transparency.md), GPU supervisor case names and active work in Plans [18](plan_00018_voxel_rendering.md), [25](plan_00025_compute_rasterisation.md), [27](../plan_00027_point_cloud_render_strategies.md) and [41](../plan_00041_smooth_gpu_indirect_and_model_fades.md).

### Inventory at `9e86b55`

Clean squash baseline on Windows x64 MSVC, Rust 1.100.1, Cargo 1.100.1 and Tokei 12.1.2. `tokei --files -o json -t Rust crates/bevy_voxel_anim/src` counted 77,468 Rust code lines. The initial test tree totals still hold. Skinning contributes 34 shaders and surface 41.

Ran `cargo build --locked -p bevy_voxel_anim --lib` and `cargo test --locked -p bevy_voxel_anim --lib --no-run`, then repeated both with `--features visibility-probe`. Listed each executable with `--list --format terse` and again with `--ignored`. Saved compiler JSON, dependency files and qualified names under `target/renderer-cleanup/9e86b55/`.

| Plugin build | Regular | Ignored | In-scope files in library / harness |
| --- | ---: | ---: | ---: |
| Ordinary | 299 | 227 | 0 / 309 |
| Visibility probe | 302 | 227 | 0 / 309 |

All 423 in-scope names and ignore flags match across configurations. The three extra probe tests cover instance selection, command offsets and rank decoding elsewhere. The two harness builds took 9.4 s and 57.2 s under different cache conditions. Establish comparable warm dependency baselines before drawing timing conclusions.

The [coverage map](../ref/plan_00042_renderer_inventory.md) accounts for 32 keep, 60 move, 19 archive candidates and 312 unresolved tests. All archive candidates are ignored. Leave every unresolved dependency in place. Of 234 Rust files, 217 import `super::*` and 64 contain `include_str!`. Rescue the five plugin checks and the shared admission helpers first. Preserve the PNG fixture consumed outside the crate.

## Stage 2 — Preserve the source

- [x] Create an annotated local tag at the clean, accepted pre-cleanup revision. Save a ZIP of the **whole tracked repository** from that tag under `experiments/archive/` with `git archive`. Include manifests, lockfile, test code, shaders, tools and tracked fixtures. Keep the ZIP outside Git.
- [x] Record the tag, full commit ID, ZIP filename, SHA-256 and restoration instructions here. Inventory any required ignored inputs separately. Document installed RWR content and toolchain requirements. Preserve approved capture hashes and essential evidence without bundling game files or build caches.
- [x] Extract into a short, fresh path to exercise Windows path limits. Compare the archive inventory with the tagged tree, check the deepest shader paths, run locked Cargo metadata and rebuild the plugin test harness. Compare test names with Stage 1. Record how a fresh clone can recover the snapshot by commit ID.

### Restoration results

| Item | Verified 28 December 2026 |
| --- | --- |
| Accepted commit | `9e86b55ce2653f40ca9294b9837e5b61434ce2e7` |
| Local annotated tag | `renderer-research-9e86b55` |
| Local source ZIP | `experiments/archive/renderer-research-9e86b55.zip` · 8.71 MB |
| ZIP SHA-256 | `AC266B92682DB9B34EB8E1CD97B7371A5581CA01E997CD85D0EE52C0D9A581C6` |
| Evidence directory | `experiments/archive/renderer-research-9e86b55-evidence/` |
| SHA-256 of `evidence.sha256` | `705B807611118B24A792C1F44E29EB9B287A952B3B3CC1F38B43FC39BEE9831E` |

Created the ZIP with `git archive --format=zip --output=experiments/archive/renderer-research-9e86b55.zip renderer-research-9e86b55`. Compared filenames, extracted bytes and Git blob IDs for all 887 tracked files, including 104 shaders. Windows checkout conversion required CRLF normalisation for 867 files. The longest path was the queue shader `signatures.wgsl`, 219 characters relative to the repository and 258 in the temporary extraction under `%TEMP%\r42a`.

Locked offline metadata passed for `x86_64-pc-windows-msvc`. Reused the dependency cache with `CARGO_TARGET_DIR` and confirmed both plugin test executables were rebuilt from the extracted sources. All names and ignore flags matched after correcting a PowerShell argument expansion in the inventory script. The restored harnesses passed all 299 ordinary and 302 probe tests. The 227 ignored tests in each build remained disabled.

**Recovery.** Verify the ZIP digest and extract into a fresh short directory. A full clone can also use `git worktree add --detach C:\r42 9e86b55ce2653f40ca9294b9837e5b61434ce2e7` with an unused destination. The tag can stay local. From the restored root, run the Stage 1 commands after `cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc`. Add `--offline` when dependencies are cached. Compare both test listings with the evidence directory. In PowerShell pass `--ignored` literally or splat a one-element array.

**Inputs outside Git.** Ordinary plugin tests need no installed game or original captures. GPU cases can require a compatible adapter, the supervised harness, Windows ATL for static DXC, `RWR_DIR` pointing at a matching vanilla install and case-specific inputs. The evidence directory contains the inventories and Plan 27 hash manifests from `1504829` and `63fbe4a`. The ZIP contains tracked reference manifests and plans. Preserve the separate evidence directory when transferring the archive. Neither includes the installed game, Cargo caches or raw local GPU runs.

**Checkpoint A** — Review the restoration evidence, keep list and archive candidates together before moving code. Publishing the tag is a separate decision.

### Stage 4A recovery snapshot

Use this snapshot to restore the refactored regression suite immediately before 4B. Use the [first archive](#restoration-results) for the original research implementations. Both ZIPs contain the entire tracked workspace. The tags and ZIPs remain local.

| Item | Verified 29 December 2026 |
| --- | --- |
| Stage 4A commit | `8a0f4b241a7af718b5647bd4515d9f280080e597` |
| Annotated tag | `renderer-research-8a0f4b2` |
| Source ZIP | `experiments/archive/renderer-research-8a0f4b2.zip` · 8.79 MB |
| ZIP SHA-256 | `4C27F63A20652A8ED1CA2A26371E6C2440A575E00875E529D09045CF24BC661F` |
| Test inventories | `experiments/archive/renderer-research-8a0f4b2-evidence/` |
| SHA-256 of `evidence.sha256` | `B315528ED7F1C012828BE077468402EDBBDBC7443FBDD6F47D8F9EF214D63EFC` |

Created with `git archive --format=zip --output=experiments/archive/renderer-research-8a0f4b2.zip renderer-research-8a0f4b2`. Verified the embedded commit, ZIP integrity and extracted bytes of all 945 files against the tagged tree, including 70 WGSL and 34 WESL shaders. Normalising CRLF for comparison recovered the Git blob IDs of 925 files. The other 20 matched directly. The first ZIP still matches its recorded digest.

**Restore test.** From the extracted root, `cargo metadata --offline --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc` found all eight workspace packages. Using the existing Cargo cache, rebuild with `cargo test --offline --locked -p bevy_voxel_anim --lib --no-run` and repeat with `--features visibility-probe`. Both executables matched the [4A inventories](#4a--retire-profiling-filters) by test name and ignore flag. The default suite passed 326 tests and the probe suite passed 329. Each left 215 ignored tests disabled.

**Recovery.** Check the ZIP with `Get-FileHash -Algorithm SHA256`, then extract to a fresh short directory. The longest extracted path under `%TEMP%\r42b` was 258 characters. Alternatively, from a clone containing the commit, run `git worktree add --detach C:\r42b 8a0f4b241a7af718b5647bd4515d9f280080e597` with an unused path. The external inputs listed above still apply to GPU experiments.

## Stage 3 — Rescue the regression suite

Move one family at a time while the old controls still work. Prefer tests beside their owner. Share helpers only when multiple suites use them.

| Proposed home under `src/render/` | Coverage to retain |
| --- | --- |
| `skinning/tests` | Packed decoding, pose addressing, CPU/GPU parity, dispatch limits and recovery |
| `surface/tests` | Ownership, opacity, depth, outlines, camera proximity and fallback |
| `raster/tests` | Coverage, admission, composition, missing capabilities, budgets and camera lifetime |
| `test_support` | Shared scene setup, readback, image comparison, admission accounting and supervised device helpers |

- [x] Rescue the five plugin checks buried under `…/resident/resolution/plugin` first. Preserve late camera activation, resize, removal, multiple views and resource replacement. Keep [Plan 39’s fade checks](plan_00039_compute_camera_fade.md#39c-results--based-on-2f8c888) and the unmarked-camera allocation assertions.
- [x] Separate current shader and layout checks from superseded implementations. Keep reusable correctness references where they catch failures that image hashes alone miss. Preserve useful CPU-only tests in the ordinary suite.
- [x] Run each successor against the same inputs and expected results. Update exact test filters and supervisor callers. Keep private access narrow and avoid expanding the public renderer API for historical probes.

**Checkpoint B** — The coverage map and parity results were approved on 29 December 2026. Stage 4 is next.

### Stage 3A — Plugin regressions

- [x] Move the [three activation and fallback tests](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin.rs) and [two lifetime tests](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/lifetime.rs) out of the experimental resolution harness. Share [offscreen test support](../../../crates/bevy_voxel_anim/src/render/test_support.rs) with the older fixtures. Keep experimental camera routing in the research modules.
- [x] Compare ordinary and diagnostic inventories with `9e86b55`. Permit only the five module path changes.
- [x] Run the moved tests and the four fade modes under supervision on Vulkan and DX12. Compare each backend against its own Plan 27 results.

**Reproduction.** Build with `cargo test --release --locked -p bevy_voxel_anim --lib --no-run --features bevy/statically-linked-dxc`. Use the [supervisor](../../skills/benchmark-lab-bench/SKILL.md#compare-deterministic-captures) for one case per process with `--ignored --exact --nocapture --test-threads=1`. Prefix the following filters with `render::raster::tests::plugin::`. Set `RWR_VIEW_HDR=1`, `RWR_VIEW_OFFSET=1` and `RWR_VIEW_WIDTH=320` for the plugin checks.

| Filter | Cases and inputs |
| --- | --- |
| `verify_bevy_plugin` | Bundled arm, late activation, budget fallback and recovery |
| `verify_bevy_plugin_camera` | Set `RWR_DIR` to the game root. Test widths 320 and 1920 with clean, opaque, rear and front panels. |
| `verify_bevy_plugin_fallback` | Set `RWR_STRATEGY_DISABLE` to `packed` or `waves` for this test only. |
| `lifetime::verify_bevy_plugin_lifetimes` | Independent cameras, resize, marker removal and teardown |
| `lifetime::verify_bevy_plugin_recovery` | Warm-up, fresh reports and resource replacement |

Clear the view overrides for `render::surface::tests::proximity::recovery::camera_fade_recovery`. Use case labels `fade-low`, `fade-medium`, `fade-high` and `fade-ultra`.

**Results based on `139e9cb`.** All 22 supervised runs passed and recovered. The 16 camera crops and eight 15-position fade sweeps matched the [pre-move BLAKE3 hashes](../ref/plan_00042_plugin_hashes.csv) from `target/ultra-27/63fbe4a/`. Use these for the current offset views. The older Plan 25 manifest predates the change at 320 × 180. Both lifetime runs settled at zero live raster views.

The locked plugin tests passed in ordinary debug (299), debug with `visibility-probe` (302) and release with static DXC (299). Each build listed 227 ignored tests. Both debug inventories matched after substituting the new module prefix. Workspace formatting and strict plugin library Clippy passed. Test Clippy reported 41 warnings, none in the new modules. Local logs are in `target/renderer-cleanup/139e9cb/`.

The move adds 91 Rust lines for standalone test support, imports and compatibility with the existing experiments. No production code or public API changed.

### Stage 3B — Shared admission

- [x] Extract the [shared test budget](../../../crates/bevy_voxel_anim/src/render/test_support/admission.rs), allocation leases, resolution tiers and mixed-view limits. Import the account directly in the stored and on-demand raster fixtures. Remove the five surface re-exports.
- [x] Move the attachment, overflow and physical-area checks into [independent CPU tests](../../../crates/bevy_voxel_anim/src/render/test_support/admission/tests.rs). Cover reuse after completion, account identity, size mismatch and per-view refusal without allocating GPU memory.
- [x] Compare both plugin test inventories and run all ordinary and diagnostic CPU checks.

**Results based on `139e9cb` with 3A applied.** Ran `cargo test --locked -p bevy_voxel_anim --lib --no-run` with and without `--features visibility-probe`, then listed and ran both binaries. All 301 ordinary and 304 diagnostic tests passed, including 13 focused accounting and layout checks. Against 3A, three test paths moved and two tests were added. Both ignored lists remained at 227 with identical names. See `target/renderer-cleanup/139e9cb-3b/`.

`cargo fmt --all --check` and strict plugin library Clippy passed. Test Clippy retained 41 warnings. This step changes CPU-side test accounting only. No additional GPU captures were needed.

The [sparse trial adapter](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/shared.rs) prices layouts and passes a previous lease only for tiled storage. [3V](#stage-3v--motion-admission-and-retry-limits) moved the adapter and its tests together. Driver reporting stays in the GPU harness. Its five layout-dependent tests retain coverage of retries, reuse, shrink and regrowth, device limits and 4K readback. The stored-versus-hardware comparison still needs `mixed.rs` for `hardware_pair`. Keep that fixture until its comparison has a successor.

### Stage 3C — Contour and effect interfaces

- [x] Move WESL compilation, Naga validation and entry-point binding inspection to [test support](../../../crates/bevy_voxel_anim/src/render/test_support/shader.rs). Preserve the missing-decoder test and the paged trial’s import of `Hit`.
- [x] Group the [viewer checks](../../../crates/bevy_voxel_anim/src/render/raster/tests/effects.rs) under `render::raster::tests::effects`. Keep the dense reference checks under its `trial` module. Check the 20-byte paint record, 8-byte winner and optional opacity uniform.
- [x] Compare the ordinary and diagnostic inventories with 3B. Verify both producers, camera presentation and trial variants with the CPU shader tests.

**Results based on `5f6de1a`.** All four checks passed with `cargo test --locked -p bevy_voxel_anim --lib render::raster::tests::effects` and with `--features visibility-probe`. The complete binaries passed 302 and 305 tests respectively. Three tests moved and one was added. Both lists of 227 ignored tests matched 3B. Workspace formatting and strict plugin library Clippy passed. Test Clippy retained 41 warnings. These checks validate shader interfaces on the CPU. No new image or timing claims. Local inventories and logs are in `target/renderer-cleanup/5f6de1a/`.

**Retirement review.** Both High and Ultra use [contours.wesl](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) and [camera.wesl](../../../crates/bevy_animated_pointclouds/src/shaders/raster/camera.wesl). [High](../../../crates/bevy_animated_pointclouds/src/render/indirect/standard/filter.rs) reads multisampled hardware attachments. [Ultra](../../../crates/bevy_animated_pointclouds/src/render/raster/pipelines.rs) reads compute buffers and rejects empty blocks. Keep both variants and the [opaque and fading presentation layouts](../../../crates/bevy_animated_pointclouds/src/render/standard.rs).

The dense contour adapter still serves `profile_surface_review`. The original effects shader still serves projection, parity, depth and paged comparisons. The atlas tests still compile glow, compact and wave-list variants. Review these with their consumers at Checkpoint B. All shader sources remain unchanged.

### Stage 3D — Raster coverage and depth priority

- [x] Move centre projection, page addressing and reverse-depth checks to [coverage](../../../crates/bevy_voxel_anim/src/render/raster/tests/coverage.rs). Group native sample comparisons under [billboards](../../../crates/bevy_voxel_anim/src/render/raster/tests/coverage/billboards.rs) and Standard contour coverage under [standard](../../../crates/bevy_voxel_anim/src/render/raster/tests/coverage/standard.rs).
- [x] Share the [reference rasteriser](../../../crates/bevy_voxel_anim/src/render/test_support/raster.rs) and [hardware comparison](../../../crates/bevy_voxel_anim/src/render/test_support/raster/hardware.rs) with the remaining research. Keep the tile, profile and subgroup module paths intact.
- [x] Check both test inventories against `2d8d023` and verify that both reference shaders are unchanged.
- [x] Run the eight ignored checks on Vulkan and DX12 under supervision. Compare the near-agent hashes with [Plan 25](plan_00025_compute_rasterisation.md) and check per-sample ownership at 1× and 4×.

**Reproduction.** Use the 3A release build command. List the coverage tests with `--list render::raster::tests::coverage::`. Run each ignored test with its full name and `--ignored --exact --nocapture --test-threads=1` through the [supervisor](../../skills/benchmark-lab-bench/SKILL.md#register-a-new-workload). Set `RWR_DIR` to the game root for the agent checks. Use one process per test and backend. Allow 2,048 MiB peak, 512 MiB resize and 2,048 MiB reserve. These checks compare results, with no timing claim.

| Filter after `render::raster::tests::coverage::` | Reference |
| --- | --- |
| `raster_single_sample`, `raster_viewport_and_invalid_projections`, `raster_shared_points_and_competing_pages` | Exact CPU expectations for clear pixels, projections and point addressing |
| `raster_depth_order_and_clear` | Exact priority ties, one-ULP differences, the far plane and repeated clears |
| `raster_near_agent` | Serial CPU depth buffer and Plan 25 owner and colour hashes at 800 × 600 and 1920 × 1080 |
| `billboards::billboard_sample_owners_match_hardware`, `billboards::billboard_near_agent` | Native `R32Uint` ownership before resolve, including empty samples and shared edges |
| `standard::standard_coverage_preserves_unclaimed_colour_and_depth` | Fractional exterior coverage, preserved rear samples and interior contrast |

**Results based on `2d8d023`.** All 16 supervised processes passed and recovered on an RTX 5070 Ti with Vulkan and DX12 (static DXC). Both supported packed selection and matched the split reference. At each sample count, 36 synthetic views matched hardware. The nine-position agent pan checked 21.6 million sample locations per backend across 1× and 4× with zero ownership or coverage differences. The centre tests reproduced both Plan 25 hashes and the 2 ULP maximum depth difference on each backend.

Four regular and eight ignored tests moved. No other inventory changes. The ordinary and release plugin suites each passed 302 tests, and `visibility-probe` passed 305. Each listed 227 ignored. Formatting and strict library Clippy passed. Test Clippy retained 41 warnings. Both moved WESL files matched the original Git blobs. Evidence is under `target/renderer-cleanup/2d8d023/`.

The shared fixture still supports the legacy profiling and tile comparisons.

### Stage 3E — Subgroup compatibility

- [x] Move the [shader translation and two GPU checks](../../../crates/bevy_voxel_anim/src/render/raster/tests/subgroups.rs) together with their [WESL probe](../../../crates/bevy_voxel_anim/src/render/raster/tests/subgroups.wesl). Use the shared supervisor setup directly and preserve the portable device feature mask.
- [x] Compare ordinary, diagnostic and release inventories against `9c17be7`. Verify the shader is byte-identical and the portable translation contains no wave or 64-bit instructions.
- [x] Check native and portable execution separately on Vulkan and DX12. Record the observed wave widths, optional capabilities and supervisor results.

**Reproduction.** Use the [3A release build](#stage-3a--plugin-regressions) with static DXC and the [3D supervisor settings](#stage-3d--raster-coverage-and-depth-priority). The first link failed with `LNK1104` for `atls.lib` on this machine. Use [Plan 25’s local ATL setup](plan_00025_compute_rasterisation.md#35a-results) for the build process if the Visual Studio component is missing. Run `render::raster::tests::subgroups::qualify_native_waves` and `render::raster::tests::subgroups::qualify_portable_waves` in separate processes per backend. These synthetic tests need no game data.

**Results based on `9c17be7`.** The four supervised runs reproduced [Plan 38’s checks](plan_00038_subgroup_and_wave_research.md#stage-1--qualify-the-shader-path) on the RTX 5070 Ti (617.42). Both APIs used 32-lane waves with workgroups of 31, 32, 33 and 128. The 33-thread group exercised a one-lane tail. Vulkan passed the subgroup barrier check. DX12 lacked that feature and passed the optional 64-bit maximum with static DXC. Each backend checked 36,546 native rows and 16,640 portable rows with subgroup and 64-bit features disabled for the portable run. No other hardware width was available.

All four processes recovered. Peak board usage above idle was 220 MiB native and 226 MiB portable on Vulkan, 183 MiB and 182 MiB respectively on DX12. The shader matched its original Git blob. Only three test paths changed. Ordinary and release each passed 302 tests, and `visibility-probe` passed 305. All listed 227 ignored. Formatting and strict library Clippy passed. Test Clippy retained the same 41 warnings. Evidence is under `target/renderer-cleanup/9c17be7/`.

The [inventory’s raster row](../ref/plan_00042_renderer_inventory.md#skinning-and-dispatch) now has successors for all six regular and ten ignored correctness checks. Keep `profile_raster_contention` for Checkpoint B.

### Stage 3F — View admission and routing

- [x] Trace the four `strategy/view` checks. The old adapter owns a separate allocation model, an early composition pass and sRGB compute support. Preserve those controls until Checkpoint B. Exercise the shipped renderer directly in the retained suite.
- [x] Check device limits, aggregate budget and padded view replacements against production reservations, from 320 × 180 to 3840 × 2160.
- [x] Check two offset cameras, independent animation, an empty layer, resize, missing depth sampling, MSAA fallback and recovery with the installed cowboy.
- [x] Compare test inventories and run both the original and successor camera checks under supervision on Vulkan and DX12. Record which expectations are specific to the adapter.

| Historical check under `strategy::view` | Successor under `render::raster::tests` | Difference to review at Checkpoint B |
| --- | --- | --- |
| `limits_before_allocation` | [`admission::limits_before_allocation`](../../../crates/bevy_voxel_anim/src/render/raster/tests/admission.rs) | Same 640 × 480 limits, empty viewport and overflowing origin. The standalone page offset helper belongs to the old adapter. |
| `fixture_limits_are_separate_from_device_limits` | `admission::page_binding_and_view_budget_are_independent` | Test the bound pool page and the separate aggregate byte allowance at 1080p. The million-point fixture ceiling has no production equivalent. |
| `resolution_ladder` | `admission::resolution_ladder` | Charge real HDR attachments and shared inputs across simultaneous padded views and successive replacements. Check the exact peak and one byte below it. Keep the adapter’s sRGB estimates as historical evidence. |
| `verify_bevy_view` | [`plugin::view::verify_camera_routes`](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/view.rs) | The plugin requires HDR and sampleable depth. Check explicit billboard fallback for sRGB, missing depth sampling and 1× MSAA. Only the adapter compares early and late composition. |

**Results based on `5bf759b`.** All three original admission checks and their successors passed. The ordinary and static DXC release suites each passed 305 tests, and `visibility-probe` passed 308. Each listed 228 ignored. The only additions were these four successors. Workspace formatting and strict library Clippy passed. Test Clippy retained 41 existing warnings.

Both the [Plan 25 control](plan_00025_compute_rasterisation.md#91-results) and the installed plugin returned the following non-black pixel counts on Vulkan and DX12. The first compute image used sRGB in the adapter and HDR in the plugin. Counts measure coverage. Byte comparisons apply within a run to camera isolation, disabled versus unsampleable depth, and recovery after restoring depth sampling and 4× MSAA.

| Camera | Pixel counts on both backends |
| --- | --- |
| First, 320 × 180 | 3,109 billboards, 3,116 compute |
| Second, 240 × 172 | 2,811 at 0.20 s, 3,223 at 0.05 s, zero on an empty layer |
| First resized to 281 × 157 | 2,395 compute, 2,387 without sampleable depth, 2,165 at 1× MSAA |

**Reproduction.** Use the [3A release build](#stage-3a--plugin-regressions) and set `RWR_DIR` for vanilla `soldier_cowboy_pink` and `running`. Run the exact `verify_bevy_view` filter from `--ignored --list` with Plan 25’s 9.1 environment. Run `render::raster::tests::plugin::view::verify_camera_routes` with only the game root. Use one supervised process per case and backend with `--peak-mib 3072 --resize-mib 256 --reserve-mib 2048`. On the RTX 5070 Ti the control and plugin peaked at 222 and 220 MiB above idle on Vulkan, 183 and 184 MiB on DX12. All recovered. Logs and inventories are under `target/renderer-cleanup/5bf759b/`.

### Stage 3G — Resident inputs and resolution

- [x] Trace the two CPU and three GPU cases. Run the original resident, failure and offset HDR controls on both backends before changing shared fixtures.
- [x] Test the plugin's strict delivery report and individual device feature requirements. Cover native, packed-disabled and wave-disabled fallback.
- [x] Exercise live point and pose pages, a nonzero point range, palette changes, a frozen panda after removal of its live parent and return to the cowboy.
- [x] Share the four-sample CPU colour reference with the installed plugin. Keep bounded readbacks and the trial’s separate DX12 sRGB diagnostic.
- [x] Verify the inventory, supervised runs, capture hashes and coverage map. Keep the historical controls through Checkpoint B.

| Historical check | Retained coverage |
| --- | --- |
| `strict_requires_one_complete_replacement` | [`strict_report_requires_every_member_and_no_fallback`](../../../crates/bevy_animated_pointclouds/src/render/raster.rs) rejects incomplete, duplicate and fallback submissions using the actual plugin report. |
| `packed_and_subgroup_requirements_are_independent` | The same name under `render::raster::tests` now tests the production device check with each required feature removed in turn. |
| `verify_bevy_resident` | [`resident::verify_resident_inputs`](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/resident.rs) compares bound page identities, the first GPU skinning job and nine images across the cowboy, panda, pose, palette, frozen copy and recovery. |
| `verify_bevy_resident_failures` | [Plugin](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin.rs) budget and missing-feature tests, [3A lifetime and recovery](#stage-3a--plugin-regressions) and [3F attachment checks](#stage-3f--view-admission-and-routing). Refusal on a feature-limited device leaves no raster pipeline or camera state. The adapter alone promises retention of the old buffer ID after a refused resize. |
| `verify_bevy_resolution` | `verify_bevy_plugin_camera` uses the [shared sample checker](../../../crates/bevy_voxel_anim/src/render/test_support/camera/samples.rs) on the plugin’s raw and outlined winners. Only test builds enable copies from these buffers and the job list. The adapter retains its early-pass comparison and sRGB diagnostic. |

**Results based on `f41ba57`.** All 42 supervised processes recovered on the RTX 5070 Ti. Peak growth over idle reached 1,765 MiB on Vulkan and 1,724 MiB on DX12. Ordinary and release each passed 306 tests and `visibility-probe` passed 309. All listed 229 ignored. One CPU and one ignored GPU test were added. Formatting and strict library Clippy passed. Test Clippy retained 41 warnings. Local evidence is under `target/renderer-cleanup/f41ba57/`.

- **Resident inputs.** All 18 offset, slot and point-count records matched [Plan 25](../ref/plan_00025_96b_resident.csv). The original adapter already differed from all 18 historical image hashes before 3G. Its pre-change images repeated exactly after extraction. The adapter uses an sRGB camera for this sequence and the plugin requires HDR. Keep the [new plugin hashes](../ref/plan_00042_resident_hashes.csv) separate for Checkpoint B. The frozen panda matched its original pose even after despawning its parent.
- **Resolution.** All 64 HDR images were within one byte per channel of the CPU reconstruction. Both origins matched the [3A captures](../ref/plan_00042_plugin_hashes.csv) through 1080p. At 1440p and 4K the final crops differed by origin but matched their respective [Plan 25 references](../ref/plan_00025_96b3_camera.csv). Raw and outlined buffers matched between origins at every size. The 320 × 180 DX12 sRGB control still showed 982 foreground-glass pixels beyond tolerance. No HDR case showed that error.

**Reproduction.** Use the [3A release build](#stage-3a--plugin-regressions) with the [local ATL setup](#stage-3e--subgroup-compatibility) as needed. Run each exact filter separately on each backend with `RWR_DIR` set. Use 4,864 MiB peak, 2,048 MiB reserve and 640 MiB resize, increasing resize to 768 MiB at 1440p and 1,536 MiB at 4K.

- Under `render::raster::tests::plugin`, use the 3A settings for `resident::verify_resident_inputs`, `verify_bevy_plugin`, `view::verify_camera_routes` and both `verify_bevy_plugin_fallback` modes. Run `verify_bevy_plugin_camera` at widths 320, 1920, 2560 and 3840 with `RWR_VIEW_HDR=1` and `RWR_VIEW_OFFSET` unset or 1.
- For the adapter use [Plan 25’s resident inputs](plan_00025_compute_rasterisation.md#96b1-results) with the same 3A executable. Run the resident case, the failure case with all features and with `packed` or `waves` disabled, and offset HDR at width 320. Repeat the resident and offset checks after extraction, including offset sRGB.

### Stage 3H — Opaque scene depth

- [x] Trace all four historical checks and repeat the [Plan 25 pilot](plan_00025_compute_rasterisation.md#95-results) with conditional coarse reduction on Vulkan and DX12.
- [x] Exercise foreground occlusion and reveal through the installed plugin. Check individual samples before presentation so hardware depth testing cannot hide a broken compute pass.
- [x] Compare the inventories and results, then classify the depth hierarchy controls for Checkpoint B.

**Coverage decision · based on `c4cac3b`.** The [installed pipelines](../../../crates/bevy_animated_pointclouds/src/render/raster/pipelines.rs) snapshot Bevy’s opaque depth at four samples per pixel. [The atlas](../../../crates/bevy_animated_pointclouds/src/shaders/raster/atlas.wesl) tests candidate depths against those samples. Only the research adapter builds a hierarchy to skip work before skinning.

| Historical check | What to retain |
| --- | --- |
| `occlusion_variants_gate_before_pose_access` | Archive candidate. It checks bindings for staged and fused early gates. Neither gate runs in the plugin. |
| `depth_cell_bindings` | Keep the [production snapshot binding check](../../../crates/bevy_voxel_anim/src/render/raster/tests/effects.rs). The 1× and 4× reduction kernels belong with the experiment. |
| `coarse_level_uses_exclusive_padded_extents` | Preserve the 64 px cutoff with the research source. Restore this test if the conditional 32 px reduction returns. |
| `verify_bevy_occlusion` | Retain [foreground depth and reveal](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/occlusion.rs) alongside 3G’s rear panel. Leave early rejection counts, shared skinning masks and grid timings with Plan 25. |

**Historical control.** Before changing the tests, the conditional pyramid matched exact rendering on both APIs within the same run. Compared with the [original](../ref/plan_00025_95_parity.csv) and [distant](../ref/plan_00025_95_pyramid_distant.csv) records, all 112 cases per API matched actor and point counts. Only 20 matched all fields. The other 92 differed in visible samples, colour and depth. Eight sliver cases also differed in opaque depth and rejected samples. The sliver wall follows the measured contour. Keep the archived hashes separate and leave all four checks in place until Checkpoint B.

**Plugin results.** The new four-sample test uses two HDR cameras at 320 × 180 with a viewport offset of (16, 8). On both APIs the paused cowboy had 2,024 visible samples in the open, 857 behind a half-wall, 183 through a 1.5 px slit and zero behind a solid wall. Every exposed sample kept its original depth and owner. The covered half of column 160 lost exactly lanes 0 and 2. The second view and the revealed view both matched the original image and winners byte for byte. The 3G camera control repeated all four image hashes and both sample hashes on each backend.

**Verification.** All 112 control records per backend repeated exactly before and after 3H. All eight supervised processes recovered. The only inventory change was one ignored test. Ordinary and release suites passed 306 tests each, the visibility probe passed 309 and each listed 230 ignored. Workspace formatting and strict library Clippy passed. Test Clippy still reports 41 warnings.

**Reproduction.** Use the [3A release build and filters](#stage-3a--plugin-regressions) and [3G supervision settings](#stage-3g--resident-inputs-and-resolution) with 640 MiB resize headroom. Run `occlusion::verify_opaque_occlusion` and `verify_bevy_plugin_camera` on both APIs. For the historical `verify_bevy_occlusion` use the [9.5 pilot environment](plan_00025_compute_rasterisation.md#95-results) with `RWR_PYRAMID_BASE=waves`, `RWR_PYRAMID=waves-auto` and `RWR_RASTER_PILOT=1`. Compare the `occlusion_check` rows by backend, scene, camera, skinning and early rejection. Logs are under `target/renderer-cleanup/c4cac3b/`.

### Stage 3I — Scene composition and fading

- [x] Trace the original scene, fade and ghost controls. Run all three on Vulkan and DX12 before changing shared fixtures.
- [x] Verify the plugin’s opaque and faded depth writes, including moving glass and exterior ink.
- [x] Check the retained fade and overlap controls. Separate plugin fallback from the two-ghost research reference and record the inventory decision for Checkpoint B.

**Coverage map · based on `1d9fb3a`.** Keep the three original filters working until Checkpoint B. The production renderer can present one private fading surface per view. The experimental compositor resolves multiple independent cloud surfaces and mesh fragments together.

| Historical case | Production coverage | Research dependency |
| --- | --- | --- |
| [9.2](plan_00025_compute_rasterisation.md#92-results) · `verify_bevy_scene` | 3G checks colours, 3H checks wall coverage and [3I](../../../crates/bevy_voxel_anim/src/render/raster/tests/plugin/composition.rs) checks depth after presentation. Share the skybox, panels and paused cowboy. | Preserve the single-sample control, early versus late rejection, exact and one-step depth ties and isolated replay in the snapshot. |
| [9.3](plan_00025_compute_rasterisation.md#93-results) · `verify_bevy_fade` | 3I checks that a private surface leaves depth untouched. Keep [camera fade recovery](../../../crates/bevy_voxel_anim/src/render/surface/tests/proximity/recovery.rs) for endpoints, linear blending, two cameras, overlap fallback and return to one partial actor. Medium also checks manual opacity and the height sweep. | Keep the sorted glass reference, per-point alpha and bounded sweep with the adapter. The live compute path excludes manual effects. |
| [9.4](plan_00025_compute_rasterisation.md#94--investigate-overlapping-transparency) · `verify_bevy_ghosts` | Two partial actors trigger whole-view fallback on Ultra. Both must contribute and removing either must restore the remaining actor. | Retain the independent CPU colour reference, moving pane, depth ties, camera reversal and intersecting tilted geometry. The control also exercises bounded scheduling and on-demand replay. Review those consumers before separating the fixture. |

**Results.** Both backends passed the new 384 × 224 HDR test. Each of six frames compared 344,064 scene depth samples with the initial snapshot and shaded winners. At 0 s the plugin wrote 18,251 body and 2,142 exterior samples when opaque. Fading preserved the rear depth at both 0 and 0.2 s. Returning the blue pane and restoring the opaque pose reproduced the corresponding images exactly.

- The [3A manifest](../ref/plan_00042_plugin_hashes.csv) matched all eight offset camera images and all eight 15-position fade sweeps across the two APIs. The overlap controls confirmed both actors contributed and Ultra recovered after fallback.
- All 56 selected historical measurements per API repeated before and after sharing the skybox. The 15 ghost comparisons per backend stayed within one 8-bit step of the CPU reference. Keep those controls for Plan 25. The original adapter still found 4,128 exterior samples, versus the plugin’s 2,142. Its wall image hash already differed from 9.2 before this change (`45c0d955…` versus `27e8d417…`). These are separate image baselines.
- All 24 qualifying processes passed and recovered. Exclude an initial DX12 camera launch that inherited a cleared `RWR_VIEW_HDR` after the Vulkan fades. It reported camera fallback and recovered. The corrected HDR run passed. Ordinary and release passed 306 tests each, the visibility probe passed 309, and all three inventories gained only the new ignored test (231 ignored). Formatting and strict library Clippy passed. Test Clippy retained 41 warnings.

**Reproduction.** Use the [3A release command and supervisor](#stage-3a--plugin-regressions) with the [3G limits](#stage-3g--resident-inputs-and-resolution) and 640 MiB resize headroom. Run `composition::verify_scene_composition`, the offset 320 px camera control and all four 3A fade labels separately on Vulkan and DX12. For the original `verify_bevy_scene`, `verify_bevy_fade` and `verify_bevy_ghosts` use [Plan 25’s 9.1 settings](plan_00025_compute_rasterisation.md#91-results) with `RWR_CAMERA_HDR=1`. Compare the scene, fade and ghost records in each backend’s `control` and `repeat` logs under `target/renderer-cleanup/1d9fb3a/`.

**3I review approved.** Retain the two-ghost experiment and its CPU reference for checking independent surfaces and transparency ordering.

### Stage 3J — Mixed scene binning and tile lists

- [x] Trace all eight checks through the CPU bins, compact scan, bounded append and queue consumers. Run the four verification filters and the retained two-ghost reference on both APIs before extraction.
- [x] Isolate the tile span format, shader bindings, sizing and readback checks. Verify rank preservation, cloud-only tiles and exact recovery capacity without a GPU.
- [x] Compare the inventories and repeat the supervised controls. Review the profiling cases separately from the correctness controls.

**Ownership · based on `4e6c272`.** [Bevy MSAA OIT](../../../crates/bevy_msaa_oit/src/geometry.rs) builds the CPU reference. A clipped triangle still consumes its original rank. The final rectangle reserves cloud coverage and contributes no triangle ID. [The trial hook](../../../crates/bevy_msaa_oit/src/render.rs) compares every returned list against the CPU bins before allowing capture. The queued path also needs the same rectangle header, checked capacity and compact retry.

| Original tests under `scene::ghosts::check` | Decision for Checkpoint B |
| --- | --- |
| `lists::span_bindings_match_compact_scan`, `lists::append::append_layout_and_limits` | Move both to [`render::test_support::tile_lists`](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/test_support/tile_lists.rs) with the [unchanged shader](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/test_support/tile_lists.wesl). Keep these checks CPU-only. |
| `bins::verify_bevy_bins` | Keep the full-view and bounded CPU comparison, including near-plane fallback. The portable, subgroup, append and queue controls share its five scenes. |
| `lists::verify_bevy_lists`, `lists::verify_bevy_wave_lists` | Keep both exact builders. They cover the final partial block, capacity refusal, many overlapping triangles and the live mixed provider. |
| `lists::append::verify_bevy_append` | Keep the 4–64 slot boundary checks and whole-view retry. A cloud reservation can overflow a full tile even though it adds no draw. |
| `lists::profile_bevy_lists`, `lists::append::profile::profile_bevy_append` | Keep for now. They check results after replay at larger resolutions, including concentrated versus spread-out references. Preserve those assertions before retiring timing loops. |

**Results.** All 28 supervised runs passed and recovered. On each backend the same 147 correctness records repeated exactly, including coverage, pane intersections, ghost comparisons and retry counts. The five scenes scheduled 28, 212, 82, 256 and 256 tiles respectively, matching [Plan 25](plan_00025_compute_rasterisation.md#94d12-results). Portable and subgroup scans checked 98 mixed lists each. Forced overflow triggered six retries per backend.

Both queue modes passed, including CPU fallback. Each API also checked three scan sizes and 50 append cases at 1080p and 4K. Concentrated references triggered retry at 4, 8 and 16 slots at both sizes. The approved 32-slot setting fitted all ten workloads. These replay checks establish correctness only. No new timing comparison was made.

**Verification.** Ordinary and release passed 308 tests each, the visibility probe passed 311 and `cargo test --locked -p bevy_msaa_oit --lib` passed 21. The three voxel inventories differ only by the two moved checks and two new CPU tests. All 231 ignored names are unchanged. Workspace formatting and strict library Clippy passed. Test Clippy retained 41 warnings.

**Reproduction.** Use the [3A release build and supervisor](#stage-3a--plugin-regressions) with the [3G limits](#stage-3g--resident-inputs-and-resolution), 640 MiB resize headroom and Plan 25’s [9.1 environment](plan_00025_compute_rasterisation.md#91-results) with HDR. Run the four verification filters above plus `verify_bevy_ghosts` before and after extraction on both APIs. Also run the two profiling filters and `verify_bevy_queue` and `verify_bevy_queue_fallback` after extraction. Set `RWR_QUALIFY=queued` for the two queue filters and `batched` otherwise. Compare `coverage`, `checked_mixed_lists`, `append_retries`, `intersection`, `pair` and `half_pane` records under `target/renderer-cleanup/4e6c272/`.

**3J review approved.** Keep both profiling cases for their large-grid and concentrated-overlap replay checks.

### Stage 3K — Indirect tile queues

- [x] Trace queue storage, scheduling, replay and deep-stack consumers. Establish supervised controls on Vulkan and DX12.
- [x] Move the CPU layout and kernel checks together. Cover partial rows and limits for rectangular dispatch.
- [x] Compare the test inventories and repeat the GPU controls. Classify all twelve checks for Checkpoint B.

**Ownership · based on `c7a4554`.** The [matched producer comparison](plan_00025_compute_rasterisation.md#94f4-results) still needs occupancy packing, rectangular scissors and eight-key replay. The 32 append slots per tile limit how many references fit before retry. The separate batch width controls how many tiles one workgroup packs.

| Original tests under `lists::queue` | Decision for Checkpoint B |
| --- | --- |
| `queue_layout_and_limits`, `queue_width_matches_shader_and_header_stride` | Move to [tile_queue.rs](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/test_support/tile_queue.rs) with the [unchanged shader](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/test_support/tile_queue.wesl). The scheduler uses the same sizing function as the CPU tests. |
| `verify_bevy_queue`, `verify_bevy_queue_fallback` | Keep the live mixed capture, per-view resize, whole-overlay rejection and CPU fallback checks. |
| `replay::verify_bevy_replay`, `waves::verify_bevy_waves` | Keep the replay order and tie cases for widths 1, 4 and 8 and the subgroup signature and fallback checks. |
| `isolated::profile_queue_dispatches`, `profile::profile_bevy_queue` | Keep for now. The first checks every output slice after direct and indirect dispatch. The second compares images and checks that frozen queues stay frozen. |
| `qualify::qualify_bevy_queue`, `qualify::stacks::qualify_bevy_stacks` | Keep the allocation, submission, draw-count and deep-stack reference assertions. |
| `qualify::diagnose_bevy_queue`, `qualify::stacks::diagnose_bevy_stacks` | Keep on the existing archive shortlist. Both wrap the corresponding qualification exercise with render diagnostics. Preserve the shared exercises. |

**Results.** The new CPU regression fits 33 × 65 tiles into 68 linear batches of 32 tiles. Rectangular capture needs 130 because the scissor cannot wrap across rows. The test checks the exact capacity and refuses one fewer group or one byte less. At widths 32, 64, 128 and 256, all three packing kernels use the selected width and retry stays at one invocation.

All 24 supervised runs passed and recovered. Each backend reproduced its own 571 correctness records exactly, including 396 replay records and two subgroup checks. Both rectangular routes rejected the entire overlay on pool exhaustion. Peak observed board memory growth was 326 MiB. No timing comparison was made.

**Verification.** Ordinary and release each passed 309 tests, `visibility-probe` passed 312 and `bevy_msaa_oit` passed 21. The inventories differed only by two moves and the new CPU regression. All 231 ignored names were unchanged. Formatting and strict library Clippy passed. Test Clippy still reported 41 warnings. The four profiling and qualification exercises and two diagnostic wrappers were inspected only.

**Reproduction.** Use the [3J setup](#stage-3j--mixed-scene-binning-and-tile-lists) on each API before and after the move. For `verify_bevy_queue`, pair `RWR_QUALIFY` and `RWR_RESOLVE_TILES` as `queued/32`, `rectangles/256` and `occupancy/256`. Set `RWR_REPLAY_WIDTH=8` only for occupancy. Run the fallback, replay and wave verifiers at `queued/32`. Compare queue layout, stress, per-view, rectangle, coverage, rejection, pair, intersection, half-pane, replay and wave correctness records under `target/renderer-cleanup/c7a4554/`. Exclude wave timings.

**3K review approved.** Retain the eight GPU controls above. Review the three [stored, regenerated and paired winner families](../ref/plan_00042_renderer_inventory.md#skinning-and-dispatch) together next because they share the matched producer and queue.

### Stage 3L — Stored and regenerated winners

- [x] Trace shared admission, storage, replay and paired controls. Establish supervised 256 × 256 references on both APIs.
- [x] Isolate CPU checks and shader validation. Preserve the production boundaries, matched inputs and live GPU filters.
- [x] Compare the inventories and repeat the supervised cases. Record coverage and any remaining dependencies for Checkpoint B.

**Ownership · based on `e8bbfe4`.** [Plan 25’s stored path](plan_00025_compute_rasterisation.md#94f1-results) copies independent winners into pages. The [on-demand path](plan_00025_compute_rasterisation.md#94f3-results) reconstructs them from projected points. Both paths need the same per-instance ranks, tile coordinates, replay order and memory ceilings. The shared [winner fixtures](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/test_support/winners.rs) accept source buffers by rank, leaving the historical scene and its Bevy providers in charge of scheduling.

| Original family | Decision for Checkpoint B |
| --- | --- |
| `check::stored` | Move three [budget](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/test_support/winners/budget.rs) and two [directory](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/test_support/winners/directory.rs) tests plus stored shader validation. Keep `verify_bevy_stored` and `verify_bevy_stored_budget` for the independent dense oracle, simultaneous views and recovery after final-tile overflow. |
| `stored::demand` | Move [shader validation and cache fill](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/test_support/winners/shaders.rs) and the replay threshold test. Keep five demand checks, both isolated producers and `qualify_bevy_cache`. Only `diagnose_bevy_cache` is already shortlisted for archiving. It runs the same exercise with diagnostics enabled. |
| `stored/paired` | Move [replay slice layout](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/test_support/winners/replay.rs). Keep `demand::matched::trial::verify_bevy_matched` to compare readers using the same producer, including direct writes and 3K’s occupancy queue. |

All ten WGSL files moved byte-for-byte. Both cached resolve variants now check that workgroup initialisation precedes the early return at partial edges. A new CPU test covers the empty offset table, invalid slice lengths and exact binding capacity. The shared transfer reserve remains 64 MiB. No public API or production renderer changed.

**Verification.** Ordinary and release passed 310 tests each, `visibility-probe` passed 313 and `cargo test --locked -p bevy_msaa_oit --lib` passed 21. The three inventories changed by ten moves and one additional CPU test. All 231 ignored filters stayed identical. Workspace formatting and strict renderer library Clippy passed. Test Clippy retained 41 warnings.

**Reproduction.** Use the [3J build and supervisor](#stage-3j--mixed-scene-binning-and-tile-lists) at 256 × 256 with HDR, 4× MSAA, `RWR_QUALIFY=batched`, `RWR_STACK_SIDE=32`, `RWR_RESOLVE_TILES=32` and no `RWR_DEMAND_HEIGHT`. Run these 13 cases per backend before and after extraction. Compare each backend with its own records under `target/renderer-cleanup/e8bbfe4/`.

- Run `verify_bevy_stored`, `verify_bevy_stored_budget`, `verify_bevy_independent` and `verify_bevy_stored_scale` in separate processes.
- Run `verify_bevy_demand` and `verify_bevy_demand_stacks` with `RWR_DEMAND_CACHE=0` and `1`. Repeat the `_alpha`, `_crossing` and `_edges` checks with the cache enabled.
- Run `verify_bevy_matched` twice with `RWR_F4_PILOT=1`. Pair `RWR_F4=edge` with `RWR_F4_OCCUPANCY=1` and `RWR_F4=cowboy` with `RWR_F4_DIRECT=1`. Leave the other switch unset. Compare the scene hashes and storage counts. Exclude timing records. The longer cache qualification, diagnostic timings and resolution sweeps were outside this cleanup.

**Results.** All 52 supervised runs passed and recovered on the RTX 5070 Ti. Vulkan and static-DXC DX12 each repeated 1,059 correctness records exactly. All [48 historical hashes and coverage records](../ref/plan_00025_stored_hashes.csv) matched both builds. Direct and cached replay agreed on order. The independent cowboy and stored reference matched, as did each paired pilot’s readers. Peak whole-board growth was 660 MiB above idle against the 4,864 MiB estimate, 640 MiB resize allowance and 2,048 MiB reserve.

**3L review approved.** Keep 11 GPU controls and leave the diagnostic wrapper on the archive shortlist until Checkpoint B. Review tile masks, compact lists and partial edges together next.

### Stage 3M — Tile masks and compact lists

- [x] Trace the dense, flat and two-level tile controls. Connect the three GPU edge tests to the coverage supervisor and run them under the original filters on both APIs.
- [x] Isolate reusable fixtures and CPU layout checks. Preserve partial edges, rank boundaries and rejection checks.
- [x] Compare inventories and repeat the GPU checks. Review the three profiling cases separately before Checkpoint B.

**Ownership · based on `dafbbb7`.** The [dense mask](../../../crates/bevy_voxel_anim/src/render/test_support/tiling.rs) assigns one bit per rank. The [compact path](../../../crates/bevy_voxel_anim/src/render/test_support/tiling/compact.rs) allocates IDs for actual references. The [two-level path](../../../crates/bevy_voxel_anim/src/render/test_support/tiling/compact/regions.rs) first bins into 64 px regions, then refines to 8 px tiles. These are research fixtures. The scale, surface and mixed-scene trials still use their scans, allocation checks and readbacks. The dense [shader](../../../crates/bevy_voxel_anim/src/render/test_support/tiles.wesl) moved unchanged. The production compact shader stayed in place.

| Original tests under `standalone::raster::tiles` | Decision for Checkpoint B |
| --- | --- |
| `mask_budget_includes_the_last_partial_word`, `tile_layout_matches_the_budget`, `compact::compact_layout_and_limits` | Move to [coverage::tiles](../../../crates/bevy_voxel_anim/src/render/raster/tests/coverage/tiles.rs). Check record stride, workgroup sizes, partial mask words, scan blocks and binding limits without a GPU. |
| `tile_edges_and_rank_boundaries` | Move alongside the CPU checks. Compare direct, dense and flat results for 97 ranks on a 35 × 19 view at 1× and 4×. |
| `compact::compact_empty_stack_and_rejections` | Move. Exercise 257 tiles, 257 coincident points, empty coverage and both within-block and between-block scan overflow. Verify rejected writes leave the poisoned buffers intact. |
| `compact::regions::region_corners_stacks_and_capacity` | Move. Compare full sample output and sorted tile membership on a 139 × 131 view at 1× and 4×. Reject one fewer reference at either level. |
| `profile_billboard_tiles`, `profile_flat_lists`, `profile_two_levels` | Keep the original filters. Their six-scene checks compare coverage and list membership across spread, stacked, giant and animated character inputs. Preserve these checks before retiring the timing loops. |

**Results.** All 28 supervised processes passed and recovered on the RTX 5070 Ti. Vulkan and static-DXC DX12 each reproduced 64 correctness records exactly. Across the six pilot scenes, dense masks and flat lists agreed on reference counts. The two-level fine lists matched their flat counterparts. The region corner case needed exactly 2,065 coarse and 2,362 fine references. The new CPU test covers a 65 × 65 view where the final row and column require 81 fine tiles and four regions. The masks need 324 bytes for one rank and the compact headers need 648 bytes. Both reject a binding one byte short.

**Verification.** Ordinary and release each passed 311 tests and `visibility-probe` passed 314. All three inventories differed only by the six moved names and the new CPU test. Each retained 231 ignored checks. All 21 MSAA OIT tests, workspace formatting and strict renderer library Clippy passed. Test Clippy retained 41 warnings. The shared GPU helper also reproduced both Plan 25 near-agent hashes at 2 ULP maximum depth difference and matched 36 hardware views at each of 1× and 4× per API.

**Reproduction.** Use the [3D release setup and limits](#stage-3d--raster-coverage-and-depth-priority), `RWR_DIR` pointing to the game root, `RWR_RASTER_PILOT=1` and no `RWR_GRID_FRAMES`. For the control, first wire the original GPU tests to [the shared device helper](../../../crates/bevy_voxel_anim/src/render/test_support/raster.rs) so the supervisor sees both boundaries. Run the three edge and three profile filters above on each backend before and after moving them. Compare `lists`, `occupied` and `tile_check` under `target/renderer-cleanup/dafbbb7/`. Repeat `billboard_sample_owners_match_hardware` and `raster_near_agent` after the move. Peak whole-board growth was 315 MiB against the 2,048 MiB estimate, with 512 MiB resize allowance and 2,048 MiB reserve. The 128 × 128 pilots establish correctness only. No full-grid or timing comparison was made.

**3M review approved.** Keep the three profiling controls and review the surface projection, effects and motion fixtures next.

### Stage 3N — Surface projection and motion

- [x] Trace the three CPU tests and seven supervised profiles. Reuse the Plan 25 Stage 5 capture manifests and establish controls for the other profiles.
- [x] Move the independent surface checks and their shared inputs out of the nested timing and capture modules.
- [x] Verify test discovery and capture parity on both backends. Classify the remaining controls before review.

**Ownership · based on `388a83d`.** The [surface reference](../../../crates/bevy_voxel_anim/src/render/test_support/surface.rs) shares the original linear-light composition, height sweep and compact winner decoding with the GPU controls. Its historical per-hit distance ramp stays separate from the viewer’s whole-character fade. The [slot decoder](../../../crates/bevy_voxel_anim/src/render/test_support/surface/slots.wesl) moved unchanged.

| Original tests under `standalone::raster::tiles::compact::surface::review` | Decision for Checkpoint B |
| --- | --- |
| `motion::height_and_distance_are_independent`, `parity::compact_rank_keeps_zero_depth_and_layer_order` | Move to [effects::trial](../../../crates/bevy_voxel_anim/src/render/raster/tests/effects.rs). Retain the zero-depth winner, empty sentinel and interleaved owner mapping. Add a two-surface case where half opacity over two of four samples contributes one quarter of the final colour, regardless of submission order. |
| `timing::slots::direct_storage_bindings` | Move alongside those checks. Validate matching 8-byte and 16-byte sample strides in the writer and decoder as well as the entry point bindings. |
| `profile_surface_review`, `capsule::profile_capsule_flight` | Keep. The hardware comparison, four-sample stills, moving clips and capsule flight provide image references. |
| `budget::profile_staged_budget`, `budget::profile_fused_budget`, `budget::profile_projected_effects`, `budget::profile_surface_parity` | Keep. The controls check allocation sizes, projection rounding, depth, owners and decoded surfaces. |
| `timing::profile_surface_timing` | Keep its replay checks for staged and fused projection and direct storage. Separate these from timing before retiring the harness. |

**Results.** All 28 supervised processes passed and recovered on the RTX 5070 Ti. Each API reproduced 123 non-timing records and eight control captures exactly. All 50 files per API from the full surface review matched the original Plan 25 Stage 5 hashes. The historical manifests provide byte comparisons only. The new control also records the four input XML hashes. Both direct storage sizes and the extra-capacity control matched the reference at 320 × 320 and 800 × 600. Peak whole-board growth was 477 MiB on Vulkan and 693 MiB on static-DXC DX12.

**Verification.** Ordinary and release each passed 312 tests and `visibility-probe` passed 315. Each inventory retained 231 ignored tests and changed only by the three moves and the new overlap test. All 21 MSAA OIT tests, workspace formatting and strict renderer library Clippy passed. Test Clippy retained 41 warnings.

**Reproduction.** Use the [3A release build](#stage-3a--plugin-regressions) and one exact filter per [supervised process](../../skills/benchmark-lab-bench/SKILL.md) with `--peak-mib 4096 --resize-mib 640 --reserve-mib 2048 --deadline 300`. Set `RWR_DIR` to the installation and `RWR_SURFACE_OUTPUT` to a fresh directory per run. With `RWR_RASTER_PILOT=1`, repeat the four budget filters, capsule flight and timing pilot before and after the move. Compare the complete `profile_surface_review` after the move against `experiments/compute-rasterisation/e28de2d/{vulkan,dx12}.json`. For the additional storage checks, unset the pilot and run `profile_surface_timing` once per API with `RWR_GRID_FRAMES=target/compute-rasterisation/4323330/workload-run2-1080/frames`. See `experiments/renderer-cleanup/388a83d/` for the [capture manifests and comparisons](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) and `target/renderer-cleanup/388a83d/` for logs. No full budget sweeps or performance comparison.

**3N review approved.** Retain all seven profiles for now. The culling controls are covered in [3O](#stage-3o--culling-and-depth-rejection).

### Stage 3O — Culling and depth rejection

- [x] Trace the 14 ordinary tests and eight ignored controls. Record the CPU workload preflight and six supervised culling pilots per API. Locate the Plan 25 paged capture manifests.
- [x] Extract shared view masks, conservative depth queries and coverage checks. Keep the rejected alternatives beside their experiments.
- [x] Verify the inventories, CPU workloads, guarded results and paged captures. Record the remaining dependencies for review.

**Scope · based on `388a83d` with 3N applied.** Eight CPU checks moved to [raster::tests::culling](../../../crates/bevy_voxel_anim/src/render/raster/tests/culling.rs). The [shared camera, masks and depth queries](../../../crates/bevy_voxel_anim/src/render/test_support/culling.rs) preserve the original view slots and the separate reverse-Z near plane. The [coverage fixture](../../../crates/bevy_voxel_anim/src/render/test_support/culling/coverage.rs) tracks self-overlap separately from intersections between actors. The depth and paged shaders moved unchanged.

| Original coverage under `surface::review::timing::culling` | Decision for Checkpoint B |
| --- | --- |
| Projection and union masks | Move both checks. Preserve eligibility holes, unknown bounds and slots 31 and 32 across the word boundary. |
| Depth bindings, uncertain queries and partial edge cells | Move all three. Add a clear sample outside the fine cells but inside their coarse parent. Verify that a hole in any of the four lanes inside the query prevents rejection at both levels. |
| Scene depth packing, tiled pair bindings and actor masks | Move all three. The mask check needs only a 65 × 1 image to exercise both sides of a 64-bit word boundary. |
| Two coarse sphere checks, bone bindings, cluster bindings and shared cluster ranges | Keep these five with their historical alternatives until review. Their implementation details are specific to the rejected strategies. |
| Single-page budget rejection | Review alongside `compact/scale`. Its admission calculation and request type still belong to the atlas fixture. |
| Eight ignored controls | Retain seven supervised GPU probes and the CPU-only scale preflight. The six culling pilots compare projected records or surviving samples. The paged probe compares joined and split pages against the unculled result. |

**Results.** The CPU preflight reproduced 52 workload rows and seven motion counts. All 26 guarded GPU runs passed and recovered on the RTX 5070 Ti. Vulkan and static-DXC DX12 each reproduced 476 pilot records after excluding timing fields. Both kept 1,600 equal-depth samples and 100 outline-only samples through the doorway. Peak whole-board growth was 222 MiB on Vulkan and 188 MiB on DX12.

**Paged comparison.** All 42 captures matched the original seven Plan 25 controls per API across unculled, joined and split layouts. Model and animation XML hashes also matched. The historical build included `visibility-probe`, so the [capture tool](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) records a feature mismatch despite identical bytes. See `experiments/renderer-cleanup/388a83d-3o/verified-*.json`.

**Verification.** Ordinary and release each passed 313 tests and `visibility-probe` passed 316. All three inventories retained 231 ignored checks. Only the eight moves and the new hole check differ from 3N. All 21 MSAA OIT tests, workspace formatting and strict renderer library Clippy passed. Test Clippy retained 41 warnings.

**Reproduction.** Use the [3A release build](#stage-3a--plugin-regressions) and `RWR_DIR` pointing to the game. Run `verify_scale_workloads` before and after with `--ignored --nocapture --test-threads=1`. Set `RWR_RASTER_PILOT=1` and `RWR_GRID_FRAMES=target/compute-rasterisation/4323330/workload-run2-1080/frames`. Supervise `profile_character_culling`, `profile_coarse_culling`, `profile_bone_culling`, `profile_cluster_culling`, `profile_depth_rejection` and `profile_verify_culling` individually before and after on each API. Use `--peak-mib 2048 --resize-mib 512 --reserve-mib 2048 --deadline 300`. Repeat `verify_paged_pair` after the move with a fresh `RWR_PAIR_DIR` per backend and compare against `experiments/compute-rasterisation/8148abe/pair-{vulkan,dx12}.json`. Logs are under `target/renderer-cleanup/388a83d-3o/`. No full-grid timing comparison.

**3O review approved.** Take the single-page budget test into the scale review next. Keep the historical alternatives intact until Checkpoint B.

### Stage 3P — Scale and atlas admission

- [x] Reconcile the scale inventory with the page budget check from 3O. Establish the CPU and supervised GPU controls on both backends.
- [x] Separate scale and atlas arithmetic from device allocation. Move reusable layout and shader checks beside the raster tests.
- [x] Verify the test inventories, actor pages, sample work and limits. Record remaining trial dependencies before review.

**Scope · based on `f2611f2`.** Move the [scale forecasts](../../../crates/bevy_voxel_anim/src/render/test_support/scale.rs), [synthetic actors](../../../crates/bevy_voxel_anim/src/render/test_support/scale/fixture.rs) and [atlas admission](../../../crates/bevy_voxel_anim/src/render/test_support/scale/atlas.rs) into test support. The historical device replays use these same calculations. No production renderer changes.

**Baseline correction.** The first Vulkan `verify_actor_tiles` stopped at the rear sample in `check_depth`. Since `51d549b`, [interior lines](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl) use black. Only the exterior uses the selected blue ink. Correct that one expected colour, keep the depth and blue exterior assertions, and establish a fresh baseline before extracting the fixtures. The failed process recovered and its logs remain under `vulkan-control-verify_actor_tiles`.

| Original coverage | Decision for Checkpoint B |
| --- | --- |
| Scale descriptors, device limits and source identity | Move three CPU checks and `profile_scale_limits` to [raster::tests::scale](../../../crates/bevy_voxel_anim/src/render/raster/tests/scale.rs). The device query estimates up to 100 million points without allocating those workloads. |
| Actor page layout, compact dispatch and full-view bins | Move three CPU checks there along with 3O’s `measured_page_rejects_insufficient_budget`. Check overflow and the 32 MiB transfer allowance independently of the whole-page ceiling. |
| ATLAS, scatter, scan, winner addressing and contour stores | Move 12 interface tests to [scale::bindings](../../../crates/bevy_voxel_anim/src/render/raster/tests/scale/bindings.rs). Share shader flags with the historical replays. The [resolve shader](../../../crates/bevy_voxel_anim/src/render/test_support/scale/resolve.wesl) moved unchanged. |
| Remaining 13 ordinary scale tests | Keep two block checks, two ordering checks, fused projection and eight sample-work checks beside their experimental implementations until review. |
| `verify_actor_tiles` and `verify_sample_work` | Keep the original filters. These controls exercise the device replays, including depth ties, clipping, stale winners and counts for overlapping points. |

**Verification.** Build the release test executable with `cargo test --locked -p bevy_voxel_anim --lib --release --no-run --features bevy/statically-linked-dxc`. Set `RWR_DIR` to the game installation. Run `verify_scale_workloads` on CPU with `--ignored --nocapture --test-threads=1`. Run the exact filters for `profile_scale_limits`, `verify_actor_tiles` and `verify_sample_work` individually through the [GPU supervisor](../../../tools/gpu-benchmark/supervise.py) with `--peak-mib 2048 --resize-mib 0 --reserve-mib 2048 --deadline 300` on Vulkan and DX12. After extraction also run `verify_paged_pair` with a fresh `RWR_PAIR_DIR` per backend.

- The 52 fixture rows and seven bounds rows matched before and after. Both backends reproduced all 108 scale estimates, five quadrants and five waves per backend. All 16 supervised runs after correcting the baseline recovered. Peak board growth was 220 MiB on Vulkan and 184 MiB on DX12.
- All four sample-work winner hashes per backend matched the corrected baseline. Repeating the same binary confirmed that scatter order can change how often a candidate temporarily leads. Rejected comparisons and provisional updates varied, but their sum, coverage, final wins and point classifications matched exactly.
- All 42 paged captures matched the 3O manifests byte for byte with identical settings. See local logs under `target/renderer-cleanup/f2611f2/` and manifests under `experiments/renderer-cleanup/f2611f2/`.
- Moved 20 existing tests across the two inventory rows and added one budget regression. Inventories matched after accounting for those changes. Ordinary and release suites passed 314 tests each, visibility-probe passed 317 and MSAA OIT passed 21. The plugin retains 231 ignored tests. Formatting and strict library Clippy passed. Test Clippy reported the existing 41 warnings outside the moved scale code.

**3P review approved.** Keep both GPU replays with the historical experiments until Checkpoint B.

### Stage 3Q — Million-point workloads

- [x] Trace all 33 controls, including the six in the two fusion modules outside `strategy`. Record CPU pose hashes, tier budgets and GPU projection results before the move.
- [x] Separate CPU pose controls, skinning jobs and projection planning from the device and timing harnesses. Check the job counts against the live renderer.
- [x] Repeat the controls, compare test inventories and account for the remaining profiles before review.

**Baseline · `e8bd413`.** Use the [3P release setup](#stage-3p--scale-and-atlas-admission). Run the ignored CPU filters `verify_pose_batches`, `profile_serial_stress` and `profile_pose_slices` individually with `RWR_POSE_WORKERS=1` and `RWR_POSE_BATCH=serial`. Check `preflight_tier` with `RWR_SCALE=Dense` and `Many`, each at `RWR_PAGES=1`, `5` and `10`. Supervise `verify_projection_table` separately on Vulkan and DX12. It checks four unequal draw ranges over nine changing visibility masks with individual, padded and packed dispatches.

| Original controls | Decision for Checkpoint B |
| --- | --- |
| Three chunk checks | Move the [CPU job builder and its tests](../../../crates/bevy_voxel_anim/src/render/test_support/scale/chunks.rs) together. Check remapped poses, shared source offsets, complete writes and scratch reuse. |
| Two projection checks | Share [dispatch sizing and range reuse](../../../crates/bevy_voxel_anim/src/render/test_support/scale/projection.rs) with the replay. The [projection tests](../../../crates/bevy_voxel_anim/src/render/raster/tests/scale/projection.rs) now check exact capacity as well as a one-byte shortfall. |
| Three ignored pose controls | Move [the CPU comparisons](../../../crates/bevy_voxel_anim/src/render/raster/tests/scale/poses.rs) out of the GPU timing hierarchy. Keep four identical clip phases, serial and split sampling, adaptation and posed bounds. |
| Nine ordinary trial checks | Keep persistent slot uploads, two fusion checks, grid defaults, four selector checks and the width signal with their experiments. These checks cover alternative strategies and their configuration. |
| Sixteen ignored controls | Keep the projection replay, tier preflight and 14 profiling entry points until review. The [strategy subtree](../ref/plan_00042_renderer_inventory.md) has its own 15 controls. |

**Results.** The new `million_point_jobs_match_the_renderer` test compares each CPU workload to the live raster layout at 1920 × 1080. Five actors with 200,000 points each need 490 skinning jobs and 7,815 projection groups. Five hundred actors with 2,000 points each need 500 jobs and 8,000 groups. Each actor starts its own groups, so summing the points before rounding would give the wrong answer.

- All six CPU preflights reproduced the workload, scratch and budget rows. The cowboy and agent passed the split versus interleaved matrix comparison. Serial and slice hashes matched for 50 and 5,000 actors, including an additional `RWR_POSE_BATCH=16` run on one worker. This checks indexing and parity. The parallel crossover remains open in [Plan 18](plan_00018_voxel_rendering.md#find-the-ecs-crossover).
- Each backend passed 27 projection comparisons before and after extraction. All four supervised processes recovered. Peak board growth was 220 MiB on Vulkan and 182 MiB on DX12. Logs are under `target/renderer-cleanup/e8bd413/`. No new GPU throughput measurements.
- The inventories matched after eight moves and one added check. Ordinary and release passed 315 tests each, visibility-probe passed 318 and MSAA OIT passed 21. There are still 231 ignored plugin tests. Formatting and strict library Clippy passed. All 41 test Clippy diagnostics matched 3P.

**3Q review approved.** Keep the remaining workload profiles for Checkpoint B.

### Stage 3R — Strategy profiles

- [x] Reconcile the 15 ignored entry points with the historical strategies. Identify which checks can run independently of the GPU timing harness.
- [x] Preserve the 8D and Plan 18 controls. Extract the worker-local and shared-guide pose comparison for CPU verification.
- [x] Check the inventories, preflight budgets, pose results and GPU pilot hashes. Record what stays with the research until Checkpoint B.

**Scope · `9470031`.** Keep all 15 ignored [strategy profiles](https://github.com/david-wm-sanders/animatrwr/blob/8a0f4b241a7af718b5647bd4515d9f280080e597/crates/bevy_voxel_anim/src/render/skinning/dispatch/tests/standalone/raster/tiles/compact/surface/review/timing/culling/cases/verify/million/tier/fusion/strategy.rs) with the historical runner until Checkpoint B. The `view` descendants have their own inventory rows. These entry points depend on clock queries, resident buffers and the alternatives they compare. Moving them wholesale would bring those dependencies into the ordinary suite.

| Controls | What to preserve |
| --- | --- |
| `preflight_contour_search`, `preflight_tile_pair`, `preflight_adaptive_tiles` | CPU capacity checks for the actual experiment configurations. The [3P atlas checks](#stage-3p--scale-and-atlas-admission) cover layout and admission independently. |
| `profile_contour_cost`, `profile_contour_compare`, `profile_wave_strategy` | Plan 38 dispatch, nearest-first, scan and fallback comparisons. Keep their device and forced-path setup together. |
| `profile_tile_costs`, `profile_tile_pair`, `profile_adaptive_tiles` | Tile membership, subdivision, fixed and width-driven layouts. The four pair choices are `size`, `lanes`, `local` and `reuse`. |
| `profile_depth_order`, `profile_quadrant_rejection`, `profile_shading_waves`, `profile_base_reads` | Comparison paths for ordering, depth rejection, wave cooperation and list addressing. Keep the [8D decision](plan_00025_compute_rasterisation.md#8d-review-setup) and the source snapshot. |
| `profile_retained_scale`, `profile_pose_scale` | Preserve the [8D baseline](plan_00025_compute_rasterisation.md#8d-review-results) and [pose comparison](../ref/plan_00018_pose_scale.csv). Keep these filters available for supervised replay. |

**Permanent coverage.** The [new ordinary test](../../../crates/bevy_voxel_anim/src/render/raster/tests/scale/poses.rs) uses the same [worker range code](../../../crates/bevy_voxel_anim/src/render/test_support/scale/fixture.rs) as `profile_pose_scale`. Bend the bundled arm near reversal to exercise local transport. Across four phases, compare 500 independent clocks in batches of 16 against serial sampling, including the final four rows. Check the processed row count, exact matrix bytes and that live sharing builds and retains one guide. No installed assets or GPU required.

**Verification · based on `9470031`.** Use the [3P release and supervisor settings](#stage-3p--scale-and-atlas-admission) with [8D’s pilot variables](plan_00025_compute_rasterisation.md#8d-review-results), `RWR_PAGES=1`, `RWR_SCALE=Dense` or `Many`, `RWR_POSE_WORKERS=1` and `RWR_POSE_BATCH=16`. Run each filter separately, with `RWR_FUSION_PILOT=1` throughout. Set `RWR_TILE_PAIR` only for the paired preflights. Repeat the Many pose pilot with `--features visibility-probe,bevy/statically-linked-dxc,bevy/multi_threaded` and 12 workers. Logs are under `target/renderer-cleanup/9470031/`.

- The [historical 8D hashes](../ref/plan_00025_review_hashes.csv) matched all 16 winner hashes and reference counts at 1080p. All 16 final image hashes already differed before extraction. The contour shader has changed since 8D. The comparison does not isolate the cause. Preserve the [3R pre-change hashes](../ref/plan_00042_scale_hashes.csv) separately, one row per backend, shape and phase.
- All 12 CPU preflights repeated exactly. On Vulkan and DX12 the five-actor and 500-actor pilots each ran four phases. All 96 results matched the pre-change centres, winners, reference counts and images across six paths. The scale pilot used reference, posed and all-visible paths. The pose pilot used serial, worker-local and live-shared guides.
- All 24 additional threaded pose results matched. On each backend the local workers retained nine guides and the shared pool retained one. All 18 supervised processes recovered, with peak board growth of 526 MiB. These are correctness checks at one million points. No throughput retiming or larger grid runs.
- The only inventory change was the new ordinary test, which also passed six threaded invocations. Ordinary and release passed 316 tests each, visibility-probe passed 319 and MSAA OIT passed 21. All 231 ignored tests remain. Formatting and strict library Clippy passed. Test Clippy reproduced the same 41 warnings.

**3R review approved.** Keep the 15 strategy controls with their runner until Checkpoint B.

### Stage 3S — Surface overlap and visibility

- [x] Reconcile the two overlap and 13 visibility checks with their eight ignored device controls. Exclude the nested `visible/review` trials.
- [x] Establish supervised controls for independent winners, composition, visibility and slot reuse.
- [x] Separate reusable CPU references and layout checks from the GPU harnesses. Retain original draw order and device limits.
- [x] Compare ordinary and diagnostic inventories, repeat the GPU controls and map remaining dependencies for review.

**Scope · based on `bc6d2fd`.** All 15 ordinary checks moved to [visibility](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility.rs) and its [helpers](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility). The eight device controls retain their exact filters under `render::surface::tests::overlap`. The new `compact_records_change_bytes_without_moving_samples` check packs the same overlapping rectangles into 960 and 480 bytes and rejects a 479-byte budget. Both formats preserve page order and sample offsets.

| Original checks | Current home under `surface::tests::visibility` |
| --- | --- |
| Pair composition and atlas, page order, rounded dispatch and draw-local owner | Module root |
| Point-buffer batching and compact ordering limits | `gather` |
| Compact and mixed OIT bindings | `shaders` |
| Sparse slots and directory limits | `sparse` |
| Candidate order, crowded tiles, listed dispatch and masked gaps | `tiles` |

**Reproduction.** Use the [3A release build](#stage-3a--plugin-regressions) with static DXC, `RWR_DIR` and one supervised process per filter and backend. Select the eight ignored overlap tests outside `visible::review` from `--ignored --list --format terse`. Use `--peak-mib 2048 --resize-mib 128 --reserve-mib 2048 --deadline 300`. Set `RWR_CAMERA_HDR=1` except for the sRGB `compare_scene_composition` control. Use a fresh `RWR_SURFACE_OUTPUT` directory per build. The pre-extraction control added supervisor admission and allowed the installed grid to grow beyond 266 actors. Both runs exercised 274 actors. Historical fixed-grid comparisons still require exactly 266.

**Capture reference.** The three 256 × 256 RGBA captures from `compute_matches_crossing_vanilla_characters` matched across Vulkan and DX12 before extraction. Logs and inventories are under `target/renderer-cleanup/bc6d2fd/`. The local manifest at `experiments/renderer-cleanup/bc6d2fd/baseline.json` records each API separately.

| Capture | SHA-256 on both backends |
| --- | --- |
| `agent-ahead.rgba` | `fe600daf30705e23b8a154021838c46a57a5470489ab029622692000ed898694` |
| `agent-behind.rgba` | `9ed8aff11f6c12638eeea3823bc4f8af791d0f7d6ef43b71beeacffc5e48f915` |
| `crossing.rgba` | `8b6fc3f712dfa3604506169941a32ae077a3a1b7272abdf5cafefbc7757e9087` |

**Verification.** All 32 supervised processes passed and recovered across the two builds and two backends. Peak board growth was 440 MiB. All six repeated captures matched the original bytes. Only the expected 15 filter moves and one new test changed the inventories. Default and release passed 317 tests each, visibility-probe passed 320 and MSAA OIT passed 21. All 231 ignored filters stayed identical. Formatting and strict library Clippy passed. Test Clippy dropped from 41 to 38 warnings.

**3S review.** Keep the eight hardware controls until Checkpoint B. The binding tests still assemble the four original WGSL files from the overlap tree. The sparse and mixed trials also depend on them. Keep the readback sample and shared depth-owner record distinct because their field order differs. Next review the three ordinary checks and 11 ignored controls directly under `visible/review` before tackling `sparse_trial`.

**3S review approved.** Keep the eight controls and their shader dependencies until Checkpoint B.

### Stage 3T — Surface review controls

- [x] Trace the three ordinary checks and 11 ignored controls directly under `visible/review`. Leave `sparse_trial` for its own review.
- [x] Establish supervised camera, grid, recovery, packing, occupancy and profiling controls with a small memory budget.
- [x] Separate CPU coverage for tile occupancy, sample storage and diagnostic aggregation. Check the GPU callers still exercise the same helpers.
- [x] Compare test inventories, repeated captures and device results. Record the remaining dependencies before Checkpoint B.

**Coverage · based on `98b1ae0`.** The three checks run without a device. All 11 ignored filters stay in place, including two historical sRGB diagnostics and the separate scheduled parity comparison.

| Check | Shared implementation under `render/surface/tests` |
| --- | --- |
| `output_layout_checks_four_samples_and_device_limits` | [visibility/output.rs](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/output.rs) checks all four strides, buffer limits and a view where two vectors per sample overflow the shader’s 32-bit index. The new `packed_channels_allow_only_bracketing_halves` checks both neighbouring halves and exact endpoints. |
| `tiles_preserve_independent_layers_and_clipped_edges` | [visibility/tiles.rs](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/tiles.rs) counts each instance separately, including a zero-depth winner in sample four. The dense and sparse controls still call the same function. |
| `surface_spans_exclude_gathers_and_count_each_source_frame_once` | [profile.rs](../../../crates/bevy_voxel_anim/src/render/surface/tests/profile.rs) accounts for delayed timestamps once and separates gather time from the per-frame sum. |

**Reproduction.** Use [3S’s supervised release setup](#stage-3s--surface-overlap-and-visibility) on all 11 filters under `overlap::visible::review` outside `sparse_trial`. Set `RWR_CAMERA_HDR=1` for the linear grid and profile controls. The camera diagnostics choose their own formats. Use `RWR_SURFACE_PATH=trial`, `RWR_SURFACE_OUTPUT=packed` and `RWR_SURFACE_GPU=1` for the single-character and camera profiling checks. These are smoke tests, with no performance comparison. Use `RWR_OCCUPANCY_PILOT=1` to stop after 256² and 512² in all four scenes. The full occupancy sweep through 4K remains available without that variable.

Untimed checks use the installed 274 actors. Timings and historical sparse controls keep the fixed roster. Set `RWR_PACKED_REVIEW` to a fresh directory per build and backend for `packed_overlay_precision`. The local manifest and settings under `experiments/renderer-cleanup/98b1ae0/` cover the pink cowboy and animation XML hashes, backend, resolution, scene and output format. Logs are under `target/renderer-cleanup/98b1ae0/`.

**Verification.** Default and release passed 318 tests each and `visibility-probe` passed 321. MSAA OIT passed 21. Compared all three inventories against 3S. Only the three moves and one new ordinary check changed. All 231 ignored filters remain. Workspace formatting and strict renderer library Clippy passed. Test Clippy warnings fell from 38 to 28.

**Hardware results.** Each build ran 22 supervised processes. 18 passed and four reproduced [Plan 35’s strict diagnostics](plan_00035_surface_storage.md). Keep the assertions unchanged.

| Control | Vulkan | DX12 |
| --- | --- | --- |
| Float camera with and without sampleable scene colour | Passed | Passed |
| Stock and sampleable sRGB | Passed | Both failed after glass. Stock failed 16/16 frames. The sampleable camera failed 8/8 native and 8/8 explicit frames. |
| Scheduled opaque parity with the linear camera | Medium and High agreed. Trial differed by one encoded level. | Same |
| Recovery, full-precision audit, packed precision, bounded occupancy and both profiles | Passed | Passed |

On both APIs the trial differed in 95 and 227 bytes for the single character, 29 and 110 for the full grid and 38 and 142 for the partial grid at 256² and 512² respectively. The DX12 sRGB controls reproduced pixel 44 at `[187, 47, 141, 255]` instead of `[188, 99, 165, 255]`.

All 44 processes recovered. Peak sampled board growth was 541 MiB. All 40 before/after capture hashes matched, keeping Compact and Packed separate for each backend. The 80 occupancy rows, 40 precision rows and profile labels and counts matched. All four failing diagnostics repeated their original mismatch reports. The full 4K occupancy sweep was outside this check.

**3T review.** Keep the 11 controls until Checkpoint B. The [review harness](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review.rs) still supplies fixed scenes, scheduling and readback to the sparse trials. Keep the strict sRGB diagnostics separate from the floating-point camera results. Next review the eight ordinary checks and eight ignored controls directly under `sparse_trial` before its motion, integration and outline branches.

**3T review approved.** Keep the controls and strict diagnostics until Checkpoint B.

### Stage 3U — Sparse surface controls

- [x] Trace the eight ordinary checks and eight ignored controls in `sparse_trial`, excluding its motion, integration and outline branches.
- [x] Establish bounded supervised controls for sparse storage, ties, recovery, tile demand, hardware and compacted draws. Check earlier manifests where available.
- [x] Separate case selection, device limits, readback and sample coverage checks from the GPU harness. Retain the command filters and shared helpers.
- [x] Reconcile test inventories, compare captures and control results on both backends and record the remaining dependencies.

**Coverage · based on `9d93870`.** Eight ordinary tests moved out of the sparse GPU harness. All eight ignored filters retain their names.

| New home under `render/surface/tests` | What the checks protect |
| --- | --- |
| [visibility/cases.rs](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/cases.rs) | Five checks for bounded parity, timing inputs, opt-in compaction and 4K adapter limits. The historical GPU pilot remains a separate explicit command. |
| [readback/chunks.rs](../../../crates/bevy_voxel_anim/src/render/surface/tests/readback/chunks.rs) | Two checks for aligned transfers, exact tails and failed maps. Sparse and moving captures share the same 64 MiB reader. |
| [visibility/coverage.rs](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/coverage.rs) | The original independent sample check plus a new comparison of dense winners with streamed masks across 4 × 4 blocks. Both 4 and 8 px tiles cover a clipped edge, a shared sample and disjoint lanes. |

**Reproduction.** Use [3S’s supervised release setup](#stage-3s--surface-overlap-and-visibility) with `RWR_CAMERA_HDR=1` throughout. Run each exact filter under `render::surface::tests::overlap::visible::review::sparse_trial` in its own process. Set `RWR_SURFACE_GPU=1` only for the cost check.

| Filter | Supervisor cases on each backend |
| --- | --- |
| `sparse_surfaces_match_hardware` | `single,256,256,8` and `overlap,513,387,8` |
| `sparse_ties_survive_reversed_pages`, `sparse_pool_overflow`, `correctness::grazing_outlines_and_ties` | `ties`, `overflow`, `grazing` respectively |
| `surface_tile_demand` | `single,256,256,8` through 15 poses and camera positions |
| `controls::surface_controls` | `single,odd,MODE,check` with `region`, `compacted-region`, `masked` and `compacted-masked` |
| `sparse_surface_cost` | `single,256,256,8,3,8` with both timing boundaries. Smoke check only. |

The dedicated Vulkan `dense_4k_gpu_pilot` and fixed-grid comparisons still require the historical 266 actors. The installed catalogue has 274. Leave these runs deferred and keep the roster assertion intact.

**Verification.** Default and release passed 319 tests each, `visibility-probe` passed 322 and MSAA OIT passed 21. Only the eight moves and the new mask check changed the three inventories. All 231 ignored filters remain. Workspace formatting and strict renderer library Clippy passed. Test warnings fell from 28 to 26.

- All 44 supervised processes passed and recovered. Peak board growth was 223 MiB. Both backends repeated the same coverage counts, tile demand and grazing results. The hardware and compacted region and masked paths each used 290 slots.
- All 40 packed overlays and resolved captures matched their pre-extraction bytes and declared settings. See `target/renderer-cleanup/9d93870/` and the local manifests under `experiments/renderer-cleanup/9d93870/`.
- Against the older `experiments/gpu-benchmark/parity-small-b197176/` evidence, the single character matched all 12 hashes. All 12 two-character hashes already differed before extraction. The cause remains open. Each current reference, dense and sparse comparison agreed on both APIs.

**3U review.** Keep the GPU controls with their fixtures until Checkpoint B. Next review the [motion family](../ref/plan_00042_renderer_inventory.md) in smaller groups, starting with memory admission and retry limits. Preserve the shared reader and masks for the streaming checks.

**3U review approved.** Keep the hardware controls and preserve the open historical comparison above.

### Stage 3V — Motion admission and retry limits

- [x] Reconcile the motion inventory with 3B and trace the shared leases, growth decisions and retry rules.
- [x] Record supervised moving and stacked controls before extraction on Vulkan and DX12.
- [x] Move the CPU admission, capacity and replay checks alongside the visibility layouts. Keep the hardware runners and their exact filters.
- [x] Compare test inventories, byte estimates, demand, retries and dense image parity. Record remaining dependencies for Checkpoint B.

**Scope · based on `d74a0ed`.** Of the original 45 ordinary motion checks, [3B](#stage-3b--shared-admission) moved three and 3V moved 32. Ten remain under `motion::continuous`. All 12 ignored motion filters stay with their GPU fixtures until Checkpoint B.

| Home under [visibility/admission](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission.rs) | Original checks | What they protect |
| --- | ---: | --- |
| Module root and [limits](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/limits.rs), including phases | 16 | Directory charges, sample offsets, dense fallback, device limits and resize peaks |
| [Policy](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/policy.rs) | 6 | Independent view histories, delayed shrinking and regrowth |
| [Shared charges](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/shared.rs) | 5 | Concurrent cameras, lease lifetime, reuse and readback |
| [Recovery](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/recovery.rs) | 5 | One replay at the same pose, invalid counts, refused growth and dense recovery |

The new rejection test also checks that a deliberately rejected overflow restores the previous request and leaves the retry count unchanged. The GPU harness still owns allocation, submission and driver reporting. Both paths use the same planning code.

**Reproduction.** Run `cargo test --locked -p bevy_voxel_anim --lib visibility::admission -- --nocapture`. The [phase estimates](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/limits/phases.rs) retain the original calculation. At 4K the moving comparison estimates 4,926 MiB. At equal coverage, six layers require an estimated 4,891 MiB with 16-byte records or 3,372 MiB with 8-byte records. These are CPU estimates. No 4K GPU allocation is needed.

Use the [3A release build](#stage-3a--plugin-regressions) with [local ATL](plan_00025_compute_rasterisation.md#35a-results) and the [3S supervisor settings](#stage-3s--surface-overlap-and-visibility). Run the following filters under `render::surface::tests::overlap::visible::review::sparse_trial::motion` on Vulkan and DX12 with `RWR_CAMERA_HDR=1`.

- `recover_moving_tiles` with `single,256,256,8` and `single,513,387,8` compares 15 poses and camera cuts per run against dense rendering. The initial `single,513,387,4` request was rejected before GPU setup. Only the full grid permits 4-pixel tiles.
- `overlap::stacked_clouds` with `stacked` tests 32 overlapping surfaces, a refused frame, sparse retry, reuse, explicit rejection and dense recovery.

**Verification.** Default and static-DXC release passed 320 tests each, `visibility-probe` passed 323 and MSAA OIT passed 21. All three inventories matched after the 32 moves and one new test. All 231 ignored filters are unchanged. Workspace formatting and strict renderer library Clippy passed. Test Clippy retained 26 warnings.

All 12 valid supervised runs passed and recovered. Peak board growth was 477 MiB. Both APIs repeated the same 15 demand counts per size and matched dense images, with two retries and three allocations per moving run. Stacked recovery used 7,808 tiles. Its BLAKE3 was `abb21f88258defc8011b8c16a3c162e3f2cd9f2350c7f1a8bf9b717821a6de84` before and after on both APIs. Logs and inventories are under `target/renderer-cleanup/d74a0ed/`. The older two-character discrepancy remains open.

**3V review.** Keep the motion controls and mixed hardware fixture until Checkpoint B. Review the [three streaming checks](../../../crates/bevy_voxel_anim/src/render/surface/tests/readback/stream/tests.rs) next, then the seven budget, handover, ordering and resize checks.

**3V review approved.** Retain the shared admission rules and the supervised motion fixtures.

### Stage 3W — Streaming surface readback

- [x] Trace dense and tiled sample hashing, masked overlays and the three CPU tests through the continuous motion harness.
- [x] Capture moving and compact ordering baselines on Vulkan and DX12 before moving the checks.
- [x] Move streaming comparisons alongside the bounded reader. Keep the sparse pool and GPU trial setup in the harness.
- [x] Compare test inventories, owner and overlay hashes, replay counts and memory recovery. Record remaining dependencies for Checkpoint B.

**Scope · based on `ea1c26e`.** The [streaming comparison](../../../crates/bevy_voxel_anim/src/render/surface/tests/readback/stream.rs) uses the same bounded reader, winner layout and occupancy reference as the other surface checks. The GPU harness reads its directory and checks the pool capacity before passing slots to the comparison. The [three original tests](../../../crates/bevy_voxel_anim/src/render/surface/tests/readback/stream/tests.rs) cover split transfers, empty sample payloads, reversed and duplicate slots, and clipped 4- and 8-pixel tiles. A fourth compares streamed overlay hashes with a complete 35 × 19 image across mask and region edges, including a short final transfer.

**Reproduction.** Run `cargo test --locked -p bevy_voxel_anim --lib readback::stream`. Use the [3V release setup](#stage-3v--motion-admission-and-retry-limits) with one supervised process per case and backend. Set the peak to 3,072 MiB, reserve 2,048 MiB and allow 256 MiB for resize, increased to 2,048 MiB for 1080p. Prefix these filters with `render::surface::tests::overlap::visible::review::sparse_trial::motion::continuous::`.

| Filter | Cases | Matched per backend before and after |
| --- | --- | --- |
| `moving_overlap` | `overlap,513,387,8`, `overlap,1920,1080,8` | 40 winner and 40 overlay hashes. Five and six retries respectively. |
| `decode::compact_winner_parity` | `decode,single` | 3 decoded winner and 6 ordered overlay hashes |
| `decode::overlap::compact_order_parity` | `order,pair`, `order,four`, `order,stack` | 21 decoded winner and 42 ordered overlay hashes |

**Verification.** All 304 hash comparisons matched. All 24 processes recovered on Vulkan and DX12, with peak board growth of 989 MiB. Default and static-DXC release passed 321 tests each, `visibility-probe` passed 324 and MSAA OIT passed 21. All three inventories showed the three moves, one addition and identical names for all 231 ignored filters. Workspace formatting and strict renderer library Clippy passed. Test warnings fell from 26 to 21. See `target/renderer-cleanup/ea1c26e/`.

**Historical comparisons.** Before extraction, the Vulkan motion baseline matched all 40 packed overlays from `target/gpu-benchmark/readback-005da2e/`. The winner hashes differed only at steps 0–7 in both sizes, before the second actor leaves at step 8. Against `order-ee56273-final/`, single and four-draw overlays matched on both backends, while half the pair overlays and all stack overlays differed. Some decoded winners also differed. Keep those logs and check draw order and fixture inputs before attributing any drift to the [3U comparison](#stage-3u--sparse-surface-controls).

**3W review.** Keep the 12 supervised motion controls until Checkpoint B. Next review the seven remaining ordinary checks for budget selection, handover, ordering and resize.

**3W review approved.** Keep the streaming comparisons alongside the bounded reader.

### Stage 3X — Motion budgets, ordering and resize

- [x] Trace the seven remaining ordinary motion checks and their supervised callers. Record the six handover estimates.
- [x] Capture budget, matched capacity, shared output and resize baselines on both backends.
- [x] Extract the CPU workload rules and handover estimates. Preserve the supervised cases and their exact filters.
- [x] Compare inventories, byte estimates, hash outputs, allocation counts and recovery. Reconcile the original 45 motion checks.

**Scope · based on `0c13f24`.** [Workload selection](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/workloads.rs) now covers the four original checks for budgets, ordering, tile capacity and resize. A new test rejects unsupported resize combinations before GPU setup. [Handover](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/handover.rs) owns the three CPU checks for sharing output with the mesh compositor. Device creation, driver readings and timing stay with the supervised fixtures.

**Reproduction.** Run `cargo test --locked -p bevy_voxel_anim --lib -- visibility::admission::workloads visibility::admission::handover --nocapture`. Use the [3W setup](#stage-3w--streaming-surface-readback) and filter prefix, allowing 2,048 MiB for both resize cases and 256 MiB otherwise. Use timing windows as smoke checks only.

| Filter | Cases | Matched per backend before and after |
| --- | --- | --- |
| `budgets::compare_budgets` | `budget,layers,small` | Eight overlay hashes across four budgets and two strides |
| `budgets::order::matched_slots` | `matched,stack,small` | Two overlay hashes at matched capacity |
| `budgets::handover::shared_output_replay` | `shared-output` | Two hashes through refusal, clearing and restoration |
| `resize::resize_parity` | `region,resize,single,8`, `masked,resize,overlap,8` | 11 and 61 comparisons including retries, with matching winners and overlays |

**Verification.** All six handover estimates matched byte for byte at 1080p, 1440p and 4K. All 312 hash comparisons matched, as did allocation and replay counts. All 20 supervised processes recovered on Vulkan and DX12 with peak board growth of 1,009 MiB. The 4K limits were checked on the CPU. The `investigate_order` GPU trial requires exactly 266 models and stays deferred with 274 installed. See `target/renderer-cleanup/0c13f24/`.

Default and static-DXC release passed 322 tests each, `visibility-probe` passed 325 and MSAA OIT passed 21. All three inventories matched after seven moves and one addition. All 231 ignored filters are unchanged. Workspace formatting and strict renderer library Clippy passed. Test Clippy retained 21 warnings.

**3X review.** All 45 original CPU motion checks are accounted for across 3B (3), 3V (32), 3W (3) and 3X (7). Keep all 12 supervised motion controls until Checkpoint B. Review the [integration family](../ref/plan_00042_renderer_inventory.md) next, starting with the two ordinary checks and four controls for mesh intersections, MSAA and depth ties.

### Stage 3Y — Mesh intersections and sample ordering

- [x] Trace the two CPU reference checks and four supervised controls, including consumers in capture and MSAA OIT.
- [x] Record the opaque and blended wall, character pair, native OIT and broadcast controls on Vulkan and DX12.
- [x] Extract the CPU reference and check per-cloud winner decoding without a GPU.
- [x] Compare inventories, sample ordering, overlay hashes and memory recovery. Preserve the known blended wall and broadcast limitations.

**Scope · based on `a34402d`.** [Transparency](../../../crates/bevy_voxel_anim/src/render/surface/tests/transparency.rs) now owns the linear reverse-Z reference, nominal 4× sample offsets, cloud decoding and the two original tests for crossing panes and stable depth ties. An additional test reads overlapping rectangles at different offsets, skips empty lanes and preserves both a fully transparent winner and a valid zero-depth winner. The [wall and character fixtures](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/reference.rs) still own camera geometry and interpretation of GPU readbacks.

**Reproduction.** Run `cargo test --locked -p bevy_voxel_anim --lib surface::tests::transparency`. Use the [3V release setup](#stage-3v--motion-admission-and-retry-limits) with `RWR_DIR` and `RWR_CAMERA_HDR=1`. Run each case separately on Vulkan and DX12 through `tools/gpu-benchmark/supervise.py` with `--peak-mib 3072 --resize-mib 1024 --reserve-mib 2048 --deadline 300`. Prefix the exact filters below with `render::surface::tests::overlap::visible::review::sparse_trial::integration::`. Results and executable hashes are under `target/renderer-cleanup/a34402d/`.

| Filter | Cases | Observations per backend |
| --- | --- | --- |
| `intersecting_mesh` | `wall-opaque`, `wall-blend` | Both camera directions matched the original pixels and all 48 sample references. The opaque wall orders correctly at all six probes. This older blended path orders correctly only at the two probes behind both clouds. |
| `character_pair` | `character-pair` | 2,683 fully shared pixels. The pane lay between clouds at 10,727 samples and ahead of both at five. Each backend matched its own [Plan 37 reference](plan_00037_unified_transparency.md#stage-1--reference-and-contract). Their hashes still differ across backends. This separate fixture does not resolve the 3U discrepancy. |
| `native::native_oit` | `native` | Both eye positions matched. Under deliberate overflow, 1–8,192 pixels may change depending on scheduling. Check the capacity bound instead of requiring the same survivor count. |
| `native::broadcast::broadcast` | `broadcast` | Broadcasting one centre fragment gave the wrong result on two of four lanes in both the crossing and edge cases, as expected. |

**Verification.** All 258 deterministic records matched, including ten overlay hashes. All 20 supervised processes recovered. Maximum sampled board growth was 254 MiB. Default and static-DXC release passed 323 tests each, `visibility-probe` passed 326 and MSAA OIT passed 21. All three inventories showed only two moves and one addition, with 231 ignored filters unchanged. Workspace formatting and strict renderer library Clippy passed. Test Clippy retained 21 warnings.

**3Y review.** Keep the four GPU controls through Checkpoint B. Next review the two ordinary tests and five supervised controls for [native winners and MSAA OIT routing](../ref/plan_00042_renderer_inventory.md).

### Stage 3Z — Native winners and MSAA OIT routing

- [x] Trace both CPU limits checks and the five supervised MSAA OIT controls. Preserve the 3Y release executable and its hash before rebuilding.
- [x] Record both backend baselines for split pages, native winners, 32 clouds, wall intersections and live changes.
- [x] Share the moving cloud layout with the shallow directory and job checks. Verify the compact winner storage limit without a device.
- [x] Compare test inventories, sample and image results, routing, rejection and recovery. Keep active plugin integration covered.

**Scope · based on `9eb4f87`.** [OIT checks](../../../crates/bevy_voxel_anim/src/render/surface/tests/oit.rs) and the [supervised adapter](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/oit.rs) now share the compact layout for moving clouds. At 256 × 256, one cloud fills 1,024 tiles. Check every directory offset with 31, 32 and 33 overlapping clouds, including the former mesh flag boundary. The 32-cloud fixture needs 2,048 bytes of jobs and 64 MiB of winners at 4× MSAA. Both checks reject a binding or buffer one byte too small. No production or shader changes.

**CPU verification.** Run `cargo test --locked -p bevy_voxel_anim --lib surface::tests::oit`. Default and static-DXC release passed 324 tests each, `visibility-probe` passed 327 and MSAA OIT passed 21. All three inventories showed two moves, one addition and identical names for all 231 ignored filters. Workspace formatting and strict renderer library Clippy passed. Test Clippy retained 21 warnings.

**GPU reproduction.** Use the [Plan 37 controls](plan_00037_unified_transparency.md#5d-results) and [3V release setup](#stage-3v--motion-admission-and-retry-limits). Set `RWR_CAMERA_HDR=1` and use one `tools/gpu-benchmark/supervise.py` process per case and backend with `--peak-mib 4096 --resize-mib 1024 --reserve-mib 2048 --deadline 240`. Prefix the exact ignored filters below with `render::surface::tests::overlap::visible::review::sparse_trial::integration::oit::`.

| Filter | Case | Check |
| --- | --- | --- |
| `limits::reject_split_pages` | `oit-pages` | Reject multiple point pages before attaching either route |
| `native_winners` | `oit-native` | Mixed and standalone routing, image digest and recovery after three rejected frames |
| `limits::native_stack` | `oit-stack` | 32-cloud image digest and first versus last cloud through glass |
| `live::intersections` | `oit-wall` | Both camera directions, depth blocking and subpixel coverage |
| `live::changes` | `oit-live` | Recovery, view isolation, resize and transparent export |

**Interrupted baseline.** Vulkan passed and recovered for `oit-pages` and `oit-native`. The first `oit-stack` child completed 18 frames and matched its expected hash, but the supervisor rejected the run. Board use ended at 2,901 MiB against 2,348 MiB idle, 553 MiB above idle after 10 s. Liftoff was active. Whole-board readings cannot attribute the increase to either process. Exclude that attempt. The original binary, SHA-256, telemetry and test inventories are under `target/renderer-cleanup/9eb4f87/`.

**Process recovery verification · `caa5b32` plus supervisor changes.** A fresh series used the saved 3Y and 3Z binaries under the same [workload PID policy](../../skills/benchmark-lab-bench/SKILL.md#stop-and-resume). Both executables matched their saved SHA-256 values. Each Windows run observed dedicated memory for the renderer at admission and a working provider without that PID after exit. All 20 runs passed and recovered. Whole-board growth peaked at 440 MiB. No timings were compared. See `target/renderer-cleanup/9eb4f87/pid-before/` and `pid-after/`.

All 34 deterministic records matched across builds on their respective backends. These include four image digests, 24 wall probes, four export alpha histograms and two status summaries. Both builds also rejected split point pages before attaching the provider and passed the camera lifecycle and recovery checks. The initial failed attempt remains excluded.

The 40 CPU supervisor and series tests passed with `python -B -m unittest discover -s tools/gpu-benchmark`. They include a simulated 553 MiB board increase after renderer exit, a one-byte process overrun and loss of the counter provider. Keep the whole-board limits for admission and live pressure.

**3Z review.** Retain all five supervised controls through Checkpoint B.

### Stage 3AA — Mixed capture

- [x] Trace the linked and peeled sample lists and their shared shader consumers at `dd55c89`.
- [x] Extract capture decoding and corruption checks.
- [x] Compare both capture controls on Vulkan and DX12.

[Capture](../../../crates/bevy_voxel_anim/src/render/surface/tests/oit/capture.rs) owns the pane and node layouts, depth peels and linked sample chains. The corruption test moved with the decoder. A new eight-layer comparison checks equal hit order, an extra peel and a ninth link. Keep the two historical shader validators beside the shared WGSL sources.

### Stage 3AB — Tiled resolve and export

- [x] Trace tile layout, admission and the Photographrwr export fixture at `dd55c89`.
- [x] Extract the CPU references and export contract.
- [x] Compare all 14 tile controls and the PNG round trip on Vulkan and DX12.

[Tiles](../../../crates/bevy_voxel_anim/src/render/surface/tests/oit/tiles.rs) owns the grid, sweep, stack and timestamp checks. [Capacity](../../../crates/bevy_voxel_anim/src/render/surface/tests/oit/capacity.rs) uses the same [admission and lease logic](../../../crates/bevy_voxel_anim/src/render/surface/tests/visibility/admission/mixed.rs) as the live controls. All 14 capacity, resize and concurrency records matched the saved 3Z executable. [Export](../../../crates/bevy_voxel_anim/src/render/surface/tests/oit/export.rs) checks the four-lane mean and hands the transparent result to Photographrwr. Keep the ignored entry point with the existing scene renderer so both supervisor commands stay valid.

### Stage 3AC — Live mesh batching

- [x] Trace live draw eligibility, tile bins and mesh capture at `dd55c89`.
- [x] Extract participant and binning rules.
- [x] Compare the four live controls on Vulkan and DX12.

[Live mesh](https://github.com/david-wm-sanders/animatrwr/blob/2123fd6ead1dc46dbf8079e6a18c2ce488df4f83/crates/bevy_voxel_anim/src/render/surface/tests/oit/live.rs) keeps the material restrictions and compares sparse row-major triangle bins with the full scan, including empty, clipped and partial tiles. The trial still chooses the path and owns rendering. Keep the mesh shader validator with it.

### Stage 3AD — Outline references

- [x] Trace outline eligibility, distance, reuse and historical shader checks at `dd55c89`.
- [x] Extract the CPU references for contour and effect behaviour.
- [x] Compare the paired outline audit on Vulkan and DX12.

[Outline references](../../../crates/bevy_voxel_anim/src/render/surface/tests/outlines.rs) cover spacing, disk and square distance, projected width and fractional masks. [Jump checks](../../../crates/bevy_voxel_anim/src/render/surface/tests/outlines/jumps.rs) cover reach, seed encoding and partial tiles. [Reuse checks](../../../crates/bevy_voxel_anim/src/render/surface/tests/outlines/reuse.rs) separate field invalidation from paint changes. The classifier’s WGSL validation now runs separately from its CPU test. Keep the 13 shader-only checks with the experimental variants pending review.

### Checkpoint B evidence · 3AA–3AD

**Coverage.** Against `dd55c89`, 20 of 39 ordinary checks moved into shallow modules. The other 19 validate experimental shaders. Two additional tests cover linked versus peeled samples and the separated classifier validator. All 231 ignored names stayed identical, including the 21 controls in these families. The [inventory](../ref/plan_00042_renderer_inventory.md#surfaces) and [Plan 37](plan_00037_unified_transparency.md) link to the new locations. No production, shader or package version changes.

**Automated checks.** Run `cargo test --locked -p bevy_voxel_anim --lib` with defaults (326 passed), `--features visibility-probe` (329) and `--release --features bevy/statically-linked-dxc` (326). The MSAA OIT library passed 21 tests. Workspace formatting and strict library Clippy passed. Test Clippy matched the previous 21 warnings by file, lint and message.

**GPU comparison.** Repeat the [3Z setup](#stage-3z--native-winners-and-msaa-oit-routing) from `target/renderer-cleanup/dd55c89/{before,after}`. Each `result.json` records the command and case. Use `RWR_MESH_PATH=bins`. For the outline driver set `RWR_OUTLINE_CASE=pair`, `RWR_OUTLINE_HEIGHT=387`, `RWR_OUTLINE_PASS=audit` and `RWR_OUTLINE_MAP` to a fresh `coverage.bin`. Use `RWR_SURFACE_GPU=1` only for the tile cost control. Compare correctness and coverage, excluding variable timestamps and wait durations.

- All 21 controls passed before and after on Vulkan and DX12. All 84 processes recovered. The 3,488 paired log rows matched within each backend. This covers one supervised case per filter, including the paired outline audit. Other outline variants remain available.
- Both backends matched before and after for `coverage.bin` (SHA-256 `FA39E52630FBF3077B020B03925A93C36255C0BED0E88BB0EB5AC859628A417A`) and `mixed.rgba` (`D687572742B471863323324A2A444F7A609EB55664B8E91BAC0EB5D2343C6E2B`).
- Set `RWR_MIXED_RGBA` to each readback and run `cargo test --locked -p animatrwr --lib mixed_transparency_png -- --ignored --nocapture`. The four round trips each returned 41,652 clear, 23,618 fractional and 266 opaque pixels.

## Stage 4 — Retire renderer research

Use `62f9a5c` for the last source tree with all Stage 3 extractions and historical filters. The [first archive](#restoration-results) preserves the original experiments at `9e86b55`. The [4A snapshot](#stage-4a-recovery-snapshot) preserves the starting point for 4B.

### 4A — Retire profiling filters

- [x] Retire the [19 archive candidates](../ref/plan_00042_renderer_inventory.md#exceptions-to-the-family-defaults). Preserve the [3U](#stage-3u--sparse-surface-controls) two-character evidence and comparison paths.
- [x] Resolve shared dependencies for the 19 filters. Remove unused trial shaders, hooks, fixtures and development dependencies after checking their last consumers. Preserve the production renderer, diagnostics, benchmark harness and active OIT crate.
- [x] Account for every removed regular and ignored test against the inventory. Update live commands and links in plans, skills, scripts and docs. Point historical references to the original revision or archive index.
- [x] Verify the combined change once with workspace formatting, locked checks, tests and Clippy, plus standalone plugin and diagnostic builds. Compare existing lint findings separately. Fix failures and rerun affected checks.

#### First pass results · based on `339d102`

The [inventory](../ref/plan_00042_renderer_inventory.md#exceptions-to-the-family-defaults) records all 19 retired timing and diagnostic filters. Use `62f9a5c` for historical reproduction with the Stage 3 paths. The shared shaders, hardware comparisons, serial queue qualification, deep stacks, matched capacities, recovery and eight-key references remain available. No active script, benchmark skill or application command invoked any of the retired filters.

**Coverage.** Three culling profiles were the only callers of the coarse, bone and cluster validation paths. Preserve these as supervised `verify_*` tests without the timing loops. Compare the fully qualified `--list` and `--ignored --list` results with `target/renderer-cleanup/dd55c89/final/`. Both configurations lost exactly 19 ignored names and gained the three culling checks. Every ordinary test name matched.

| Plugin configuration | Passed | Ignored before → after |
| --- | ---: | ---: |
| Default | 326 | 231 → 215 |
| `visibility-probe` | 329 | 231 → 215 |

**Retained adapter.** The 15 earlier camera checks and the test-only draw hook remain in place. The moving pane and two-ghost comparison still use the adapter. Separate its depth snapshot and scene inputs before retiring the other routes. Keep the existing reference hashes and the open 3U discrepancy unchanged.

**Scope.** The change removes a net 1,250 Rust lines from 24 test and test-support files. The retained checks still use each development dependency. No production, shader, package or version changes. The workspace enables Bevy UI, which exposed a collision between the UI and capture types named `Node`. Import the capture types explicitly so the same fixture builds in both configurations.

**Verification.** Logs and lists are under `target/renderer-cleanup/339d102/`. The ignored GPU checks were compiled and inventoried. Stage 5 covers running the retained cases.

- `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked` and `cargo test --workspace --locked` passed. The workspace ran 718 tests with 258 ignored.
- `cargo test --locked -p bevy_voxel_anim --lib` passed with defaults and with `--features visibility-probe`. The final executables supplied the lists above. New relative plan links and `git diff --check` passed.
- `cargo clippy --locked -p bevy_voxel_anim --lib --no-deps -- -D warnings` passed. With `--tests --no-deps --message-format=json`, the plugin matched the 21 prior warnings by file, lint and message.
- Both [strict repository commands](../../../README.md#rust-and-clippy-checks) still fail outside the edited files. Workspace Clippy reported six empty assertions and four unfulfilled expectations in `hollowrwr`, `rwr_data` and `bevy_rwr_assets`. Standalone `rwr_catalog` reported two `map` and `unwrap_or_default` combinations and one empty assertion. Keep those fixes separate.

### 4B — Retire historical implementations

Stage 3 moved tests and built production replacements. Stage 4A removed 1,250 physical lines by Git diff. Across the crate, Tokei still counts **924 more Rust source lines** than at the original baseline. The two largest experimental directories alone contain 40,224 lines, excluding their sibling module files.

| Tokei Rust code lines | At `9e86b55` | After 4A |
| --- | ---: | ---: |
| Entire `bevy_voxel_anim/src` | 77,468 | 78,392 |
| `render/skinning/dispatch/tests/` | 31,675 | 24,520 |
| `render/surface/tests/` | 29,174 | 28,640 |

**Retention rule.** Keep code that serves a shipped renderer, a permanent regression, an active diagnostic or a benchmark we still use. Archive an obsolete implementation together with its private assertions, alternative algorithms, comparison drivers, shaders and fixtures. A test that only validates a retired algorithm can retire with it. Where a trial is the only check of a production guarantee, extract the smallest useful check against production first.

Use the [inventory](../ref/plan_00042_renderer_inventory.md) to trace dependencies. Its Stage 3 decisions to keep trials until Checkpoint B are now open for retirement. Preserve explicit ongoing commitments, including the [3U evidence](#stage-3u--sparse-surface-controls), two-ghost and moving-pane comparisons, pose crossover controls, active OIT integration and capture-to-PNG round trip.

- [x] Preserve [4A at `8a0f4b2`](#stage-4a-recovery-snapshot) and repeat the Tokei baseline before editing. Confirmed 78,392 Rust code lines.
- [x] Trace the retained entry points through module imports, shader includes, scripts and plan commands. Identify the small set of shared providers they require.
- [x] **Raster and skinning · 24,393 lines in `standalone/raster/`.** Isolate the ghost fixture, depth snapshot and scene inputs. Use the 3F–3I production successors to retire superseded camera routes and their unused draw hook. Retire historical projection, culling, binning, subgroup, queue and timing implementations by family. Apply the same retention rule to the three culling checks rescued in 4A.
- [x] **Surfaces · 15,831 lines in `sparse_trial/`.** Retire superseded storage, replay, transparency, sorting and outline implementations. Keep shared production-facing tests for admission, precision, recovery, ordering, contours and export. Follow dependencies into parent modules and remove orphaned helpers, shaders and development dependencies.
- [x] Reconcile removed tests by family against the inventory. Record the production successor or the archived implementation each family tested. Redirect historical commands to the preserved revision and check active filters and links.
- [x] Run one combined verification pass using the 4A commands and compare lint findings. Recount with `tokei --files -o json -t Rust crates/bevy_voxel_anim/src`. Include all extracted helpers in the total. Record the net reduction from 78,392 and from 77,468 separately. Moving code to another directory earns no reduction.

Work across both families without intermediate checkpoints. Pause if a required consumer or production guarantee would be lost. Keep the changes together for review before Stage 5.

**Dependency trace.** The two-ghost fixture needs two independent winner buffers, opaque depth, pose sampling and the mixed mesh provider. Use the Standard camera pass for each cloud and keep the independent CPU sample comparison. The three standalone pose controls live under `raster/tests/scale/poses.rs`. Keep the sparse hardware reference, native OIT routing and `scene_and_export` with its capture and resolve inputs. The benchmark skill uses the serial sparse fixture. No launch script invokes the historical scale or fusion drivers.

### 4B results

**Based on `8a0f4b2`.** Tokei counts **44,168 Rust code lines** under `crates/bevy_voxel_anim/src`, including the new fixture and all remaining test helpers. That removes **34,224** since 4A (43.7%) and **33,300** since `9e86b55` (43.0%). Both comparisons meet the 30,000–40,000 target. Use `tokei --files -o json -t Rust crates/bevy_voxel_anim/src` to reproduce the count.

| Area | 4A | 4B |
| --- | ---: | ---: |
| `render/skinning/dispatch/tests/` | 24,520 | 117 |
| `render/surface/tests/` | 28,640 | 18,512 |
| Of which `sparse_trial/` | 15,831 | 5,710 |

**Scope.** The approved removals cover the standalone raster tree, its private controls, 15 trial camera checks, the `TrialSurface` draw hook and obsolete sparse outline, capture, batching and overdraw variants. The [family inventory](../ref/plan_00042_renderer_inventory.md#stage-4b-retirements) records the historical implementations and surviving checks. Restore the [4A snapshot](#stage-4a-recovery-snapshot) for retired experiments. The 190 affected links point to that revision. Active scripts and the serial benchmark example still use retained paths.

**Replacement.** The [ghost fixture](../../../crates/bevy_voxel_anim/src/render/raster/tests/ghosts.rs) compiled alongside the trial before retirement. It runs two independent Standard camera passes through the same [rasterisation step](../../../crates/bevy_animated_pointclouds/src/render/raster/pass.rs) as the viewer and feeds their sample winners to the mixed MSAA provider. The production pass still presents each layer immediately after rasterisation. Keep the CPU comparison, both camera directions, equal-depth ties, crossing and sloped panes and bounded versus full output. All development dependencies still have consumers. No public API, manifest or lockfile changes.

**Combined verification.** The 4A commands used the same locked workspace. Logs and exact inventories are under `target/renderer-cleanup/8a0f4b2/`. Comparing full names and ignored status gave identical changes in both builds. Retired 56 regular and 93 ignored tests, moved four effect references and one ghost test, and added one regular WGSL validation.

| Check | Passed | Ignored |
| --- | ---: | ---: |
| `cargo test --locked -p bevy_voxel_anim --lib` | 271 | 122 |
| Same with `--features visibility-probe` | 274 | 122 |
| `cargo test --locked -p bevy_msaa_oit --lib` | 21 | 0 |
| `cargo test --workspace --locked` | 663 | 165 |

- Formatting, locked workspace check with all targets, strict plugin library Clippy and `git diff --check` passed. The plugin test lint inventory matched all 21 previous findings by file, lint and message (13 chunk conversions, five empty assertions and three unfulfilled expectations).
- Both strict repository Clippy commands remain blocked. This run reached the 21 plugin test findings as well as existing errors in `hollowrwr`, `rwr_data`, `bevy_rwr_assets` and `rwr_catalog`. The standalone catalogue still reports the same three errors.
- Stage 5 must run the supervised GPU comparisons, including `verify_bevy_ghosts`, the moving pane and `scene_and_export`. Compiling the GPU fixtures and validating their shaders leaves image parity unverified. Keep the earlier 3U reference discrepancy open.

### 4C — Prune remaining research

Start from `2123fd6` and the [4B results](#4b-results). Of 44,168 Rust code lines, 18,512 remain under `render/surface/tests/`. Apply the [4B retention rule](#4b--retire-historical-implementations) again now that the historical callers have gone. The working estimate is **2,000–4,000 further Rust lines** across 4C. Keep useful coverage even if the saving is smaller. Count shader changes separately.

#### 4C.1 — Retire isolated fixtures

The candidates below contain **1,612 Rust code lines** before extracting shared helpers or retaining assertions. Paths are relative to [render/](../../../crates/bevy_animated_pointclouds/src/render). The last three rows live under `surface/tests/overlap/visible/review/`.

| Candidate | Rust lines | Proposed action |
| --- | ---: | --- |
| `test_support/tile_lists.rs` and `tile_queue.rs` | 262 | Retire the standalone list and queue builders and their private shaders. Check append overflow, rank order, partial edges and dispatch limits against the live OIT implementation first. |
| `test_support/winners/` and `winners.rs` | 432 | Review stored versus regenerated winners. Preserve unique checks for shared allocation limits, replay boundaries, ordering and cache reads before retiring private variants. |
| `surface/tests/oit/live.rs` | 137 | Compare the duplicate material filter and sparse bins with [OIT geometry](../../../crates/bevy_msaa_oit/src/geometry.rs). Move missing assertions to the real implementation. Keep the live mixed-scene integration tests. |
| `camera_colour.rs` | 444 | Extract the panel helper used by `output.rs`. Check that the retained tests cover floating-point blending and the DX12 rounding regression before retiring camera experiments. |
| `sparse_trial/integration/native.rs` and `native/` | 239 | Retire the single-sample Bevy OIT and broadcast comparisons. Preserve the four-sample winner and mesh routing checks under `integration/oit/`. |
| `occupancy.rs` | 98 | Retire the historical measurement driver. Keep the occupancy calculation used to check independent layers and clipped tiles. |

- [x] Trace each family's callers, shader includes, scripts and active plan commands. Record the replacement check or historical purpose in the [inventory](../ref/plan_00042_renderer_inventory.md#stage-4c1-review). If a production guarantee has no successor, keep its fixture until the replacement passes.
- [x] Remove confirmed historical fixtures and their unused helpers. Run the plugin and OIT library suites and compare regular and ignored filters with 4B.

#### 4C.1 results

Based on `e87f7be`, compared with the [4B tree](#4b-results) at `2123fd6`. The [inventory](../ref/plan_00042_renderer_inventory.md#stage-4c1-review) records coverage for each family. The floating-point camera test still checks blending before and after glass. It now shares the panel helper with the output tests. The mixed-view budget, OIT geometry, partial batches, queue limits and cooperative replay checks passed alongside the old fixtures before removal.

| Rust code lines under `src/` | 4B | 4C.1 | Change |
| --- | ---: | ---: | ---: |
| `bevy_voxel_anim` | 44,168 | 42,705 | −1,463 |
| `bevy_msaa_oit` | 2,741 | 2,831 | +90 |
| Combined | 46,909 | 45,536 | −1,373 |

Removed 527 physical lines from 12 private test shaders (168 WESL and 359 WGSL). Production shader variants remain for 4C.2.

- `cargo test --locked -p bevy_voxel_anim --lib` passed 251 tests and the same suite with `--features visibility-probe` passed 254. Both retained 116 ignored tests. Comparing `--list` and `--ignored --list` against 4B showed the same changes in both builds. The two-ghost, moving pane, deep stack, camera and export controls remain available for Stage 5. No ignored GPU tests ran here.
- `cargo test --locked -p bevy_msaa_oit --lib` passed all 25 tests. Formatting, the locked workspace check across all targets and strict Clippy with `--no-deps` for the plugin library and OIT tests passed. Standalone plugin test Clippy dropped from 21 findings to 20 with no new findings.
- Local reports are under `target/renderer-cleanup/e87f7be/`. Historical source links now point to `2123fd6`.

#### 4C.2 — Simplify WESL variants

- [x] Trace selections from [production pipelines](../../../crates/bevy_animated_pointclouds/src/render/raster/pipelines.rs), diagnostics, imports and test helpers. Check dynamically constructed flags such as `ROUNDS_{rounds}` before classifying a variant as unused.
- [x] In [distribute.wesl](../../../crates/bevy_animated_pointclouds/src/shaders/raster/distribute.wesl), investigate `LOCKSTEP`, `COMBINE`, `AUDIT_WRITES`, `WAVE_DEPTH`, `VOTE_TAIL`, `LATER`, `CENTRE_ONLY` and `EARLY_SCENE`. Check `COUNT_ONLY` across [atlas.wesl](../../../crates/bevy_animated_pointclouds/src/shaders/raster/atlas.wesl) and [footprint.wesl](../../../crates/bevy_animated_pointclouds/src/shaders/raster/footprint.wesl). None of these nine flags has a remaining selector.
- [x] Remove only confirmed unused branches, private bindings and matching obsolete test cases. Validate the retained WESL combinations, entry points, binding layouts and workgroup storage. Preserve the viewer's packed shading, wave scan, camera depth and Standard contours. Rebuild the embedded shaders for Stage 5.

#### 4C.2 results

Against `e67b5c2`, the three modules shed **174 physical WESL lines**. Removed the unused lockstep writer, wave depth reduction, tail vote, alternate prefix, centre-only sampling, early scene test and fused count-only projection. The active depth audit and width comparison still need binding 18 in their respective variants. [Grouped counting](../../../crates/bevy_voxel_anim/src/render/test_support/scale/shaders.rs) constructs all four round caps at runtime. No Rust tests selected the retired variants.

- Compiled and Naga-validated 34 combinations of projection, scan, binning, shading and Standard contours with the [test resolver](../../../crates/bevy_voxel_anim/src/render/test_support/shader.rs) before and after cleanup. All 1,127 top-level WGSL declarations matched, including duplicate counts. Comparing raw file hashes gave 31 differences. A second compilation of the unchanged sources also reordered declarations, so the comparison ignored declaration order and preserved each declaration's full text.
- Reflected the viewer's exact flag sets for `project`, `wave_scan`, `wave_totals`, `count_actor_tiles`, `fill_actor_tiles`, `shade_candidates` and `contours`. All seven matched their Rust binding tables. Packed shading still uses 2,048 bytes of workgroup storage.
- `cargo test --locked -p bevy_voxel_anim --lib` passed 251 tests by default, 254 with `--features visibility-probe` and 251 with `--release --features bevy/statically-linked-dxc`. Each left 116 ignored. The release link required [Plan 25’s process-local ATL setup](plan_00025_compute_rasterisation.md#35a-results) after `LNK1104`. Formatting, the locked workspace check across all targets and strict plugin library Clippy passed.
- Local comparison helpers, generated WGSL and build logs are under `target/renderer-cleanup/e67b5c2/`. Stage 5 retains the supervised image checks.

#### 4C.3 — Review remaining surface experiments

- [x] Trace the allocation, output and compositor alternatives. Keep the basic hybrid policy, full-precision controls, packed output, dense reference and sparse replay. The [inventory](../ref/plan_00042_renderer_inventory.md#stage-4c3-review) records the reasons.
- [x] Review historical allocation policies, alternative output formats and dense versus sparse compositors individually. Identify which alternatives still provide an independent correctness reference. Consolidate shared setup where practical.
- [x] Keep admission, resize, overflow, recovery, ordering, precision and export checks. Preserve the unresolved [3U](#stage-3u--sparse-surface-controls) evidence, two ghosts, moving pane, pose crossover controls and the benchmark skill's serial fixture.
- [x] Repeat the [4B verification](#4b-results) with both plugin configurations. Reconcile test names and ignored status, compare lint findings, verify active links and point retired commands to `2123fd6`. Report net Rust and shader reductions separately, including any code moved to another crate.

#### 4C.3 results

Based on `7cef307`. Only test code changed. Removed the old retain, trim, cooldown and prediction comparisons and the padded D.6 output. [Plan 35](plan_00035_surface_storage.md) points historical commands to `2123fd6`. The [hybrid zoom test](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/motion/continuous/returns.rs) now checks the final timed overlay against an independent replay after measurement. The precision comparisons share scene and capture setup.

**Size.** This step removed 235 net Rust code lines and changed no shaders. Across 4C, Tokei reports 44,168 → 42,470 Rust code lines in `bevy_voxel_anim/src` and 2,741 → 2,831 in `bevy_msaa_oit/src`. The combined reduction is **1,608 Rust code lines** plus **701 physical shader lines**. This falls below the 2,000–4,000 Rust estimate. Keeping both dense and sparse compositors preserves independent checks of tile addressing and overflow recovery.

**Verification.** Reports are under `target/renderer-cleanup/7cef307/`. Both plugin configurations lost exactly two ordinary tests (prediction and cooldown) and one ignored timing filter (`moving_retention`) since 4C.2. All other names and ignored classifications matched. The active renderer links and all 29 links pinned to `2123fd6` resolved locally. Four unrelated links in archived Plan 3 still target the former point-cloud and mesh modules.

| Locked checks | Passed | Ignored |
| --- | ---: | ---: |
| `cargo test -p bevy_voxel_anim --lib` | 249 | 115 |
| Same with `--features visibility-probe` | 252 | 115 |
| `cargo test -p bevy_msaa_oit --lib` | 25 | 0 |
| `cargo test --workspace -j 1` | 645 | 158 |

The first parallel workspace link exhausted memory (MSVC LNK1102). One build job succeeded. Formatting, the workspace check across all targets, strict plugin library and OIT test Clippy, and `git diff --check` passed. Both repository-wide and standalone catalogue strict Clippy checks remain blocked by existing findings in `hollowrwr`, `rwr_data`, `bevy_rwr_assets` and `rwr_catalog`. The plugin test comparison retained 20 findings, one fewer than 4B and unchanged since 4C.1.

**Proposed Stage 5 coverage.** On Vulkan and DX12, include `scheduled_opaque_parity`, `trial_releases_the_whole_view_and_recovers`, `compact_samples_match_audit_before_and_after_blend`, `packed_overlay_precision` and `float_camera_colour`. Run supervised `returns::repeated_zoom` with `overlap,1920,1080,8,hybrid,verify` and separately with `time` for the final timed overlay. Retain the 3U single and overlap controls, two ghosts, moving pane, export and recovery cases. Keep the 266-model ordering comparison deferred while the roster differs. No GPU comparisons ran in 4C.3.

**Review before Stage 5.** Agree on the retained controls and the affected Vulkan and DX12 cases. Record outstanding dependencies and leave uncertain candidates in place.

## Stage 5 — Verify and review

- [x] Carry forward the [Stage 4 inventory and automated results](#4c3-results). Repeat affected checks if verification requires further code changes.
- [x] Use [hash-first comparisons](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) and the [supervised workflow](../../skills/benchmark-lab-bench/SKILL.md#compare-deterministic-captures) for retained Vulkan and DX12 cases. Include unmarked views, Standard contours, fades, budget refusal, fallback and recovery. Investigate mismatches before refreshing any reference.
- [x] Report Rust and shader counts, test inventory, deepest path and matched test build times before and after. Keep toolchain, profile, features and cache conditions comparable. Leave the normal development cache intact.

### Stage 5 results

Compared the original archive at `9e86b55` with `c4c7e11`. **The plugin lost 34,998 Rust code lines (45.2%)** over the whole cleanup. The 4B figure above measures that step alone. Including the 90 lines added to MSAA OIT, the combined reduction was 34,908 Rust code lines. No renderer code changed in Stage 5.

| `bevy_voxel_anim` | Before | After |
| --- | ---: | ---: |
| Rust files and Tokei code lines under `src/` | 305 · 77,468 | 202 · 42,470 |
| WESL and WGSL files and physical lines under `src/` | 98 · 7,906 | 45 · 4,703 |
| Longest repository-relative source path | 219 characters | 131 characters |
| Maximum directory depth from repository root | 28 | 14 |
| Default tests · ordinary / ignored | 299 / 227 | 249 / 115 |
| `visibility-probe` tests · ordinary / ignored | 302 / 227 | 252 / 115 |
| Default test compile and link | 58.9 s | 36.1 s |
| `visibility-probe` test compile and link | 53.5 s | 36.2 s |

**Restore and measurement.** Rechecked the [archive and evidence manifest](#restoration-results), including all 14 evidence files. Extracted both revisions to fresh short paths and verified all 887 and 736 files respectively against Git, allowing for CRLF conversion. The deepest retained shader is [crossing.wgsl](../../../crates/bevy_voxel_anim/src/render/surface/tests/overlap/visible/review/sparse_trial/integration/capture/resolve/tiles/crossing.wgsl). MSAA OIT kept nine Rust files (2,741 → 2,831 code lines) and five shaders (534 physical lines).

Built each plugin test executable once with Rust 1.100.1, `rustc --test --edition=2024 -Copt-level=1 -Cdebuginfo=2 -Ccodegen-units=256 --emit=link`, pre-read sources, the same warm dependency artefacts per configuration and no incremental reuse. Ran default old first and probe new first. All four test lists and ignored lists matched their respective inventories. These single observations isolate plugin compilation and linking. They exclude dependency builds and give no estimate for an incremental `cargo dev` run.

**GPU checks.** Built with `cargo test --locked -p bevy_voxel_anim --lib --release --features bevy/statically-linked-dxc --no-run` and the process-local ATL setup from Plan 25. The release suite passed 249 tests with 115 ignored. Ran the retained cases under the supervisor on an RTX 5070 Ti, driver 617.42. All 38 processes per backend recovered. Peak sampled board growth was 995 MiB. **74 passed and two reproduced the known strict parity failure.**

- All [24 camera hashes](../ref/plan_00042_plugin_hashes.csv) matched across Vulkan and DX12, including offset views and the four graphics modes during near-camera travel. Checked unmarked views, lifetimes, resident inputs, Standard contours, budget refusal, fallback and recovery.
- All 40 [packed captures](#stage-3t--surface-review-controls) and 40 [sparse captures](#stage-3u--sparse-surface-controls) matched their respective manifests byte for byte. The two-ghost, moving-pane, crossing, precision and OIT controls passed. Both 1,920 × 1,080 hybrid zoom modes passed on both APIs, including the independent final overlay check after timing.
- All four live OIT readbacks matched the earlier captures at `9eb4f87`. Both direct scene exports matched the Checkpoint B digest. Ran `cargo test --locked -p animatrwr --lib -j 1 <filter> -- --ignored --nocapture` with `RWR_MIXED_RGBA` pointing to each fixture. Both `mixed_transparency_png` and `mixed_camera_png` preserved alpha on both APIs, including 23,618 and 31,914 fractional pixels respectively.

**Known differences.** `scheduled_opaque_parity` failed once per API. Medium and High matched. Trial differed from Medium by at most one encoded level. At 256² and 512² respectively the changed byte counts were 95 / 227 for single, 29 / 110 for full grid and 38 / 142 for partial grid. All six diagnostics per backend matched the Stage 3T repeat at `98b1ae0`, including the first differing bytes. No assertion or reference was relaxed. The older 12 two-character mismatches against `b197176` remain unresolved. The 266-model ordering replay stays deferred with the current 274-model roster. The [4C.3 workspace results and existing lint failures](#4c3-results) still apply.

Local run logs, test lists and build arguments are under `target/renderer-cleanup/c4c7e11/`. The packed and sparse comparison reports are under `experiments/renderer-cleanup/c4c7e11/`.

**Checkpoint C approved** — The retained checks and verified archive cover the agreed cleanup. Keep the strict parity assertions and historical references for the outstanding discrepancies.

## Future research

**B · Separate experimental crate.** If new research needs a reusable harness, trial a local crate under ignored `experiments/` with its own workspace and path dependencies on the production crates. Start with one experiment using public inputs. Keep private regression tests in the plugin. Promote reusable tools into the repository deliberately. Avoid porting retired trials solely to preserve them.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Archive and inventory | `9e86b55` · [Coverage map](../ref/plan_00042_renderer_inventory.md) · [Verified restore](#restoration-results) | Approved. Rescue the five plugin tests first. Leave unresolved cases in place. No removals before Checkpoint B. |
| B · Regression coverage | [3AA–3AD results](#checkpoint-b-evidence--3aa3ad) and [inventory](../ref/plan_00042_renderer_inventory.md) | Approved on 29 December 2026. Keep the unresolved 3U evidence. No experiments retired during Stage 3. |
| 4B · Scope correction | [4A results](#4a--retire-profiling-filters) | Approved on 29 December 2026. Retire historical implementations by family. Target 30,000–40,000 fewer Rust source lines across the crate. |
| C · Final verification | `c4c7e11` · [Stage 5 results](#stage-5-results) | Approved on 29 December 2026 with the known Stage 3T parity failures and older two-character discrepancy recorded. |
