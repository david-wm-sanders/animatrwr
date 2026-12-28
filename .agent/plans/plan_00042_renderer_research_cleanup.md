# animatrwr — Archive renderer research and retain regression coverage

**Status** — [Checkpoint A approved](#restoration-results) · Stage 3 next · [Plan 27 Stage 2.6](plan_00027_point_cloud_render_strategies.md#stage-26--build-ultra-into-every-release) signed off · Baseline `9e86b55`

Make [the renderer](../../crates/bevy_voxel_anim/src/render/) easier to navigate and maintain. Preserve the experiments in a reproducible source snapshot **(A)** and keep a smaller, permanent regression suite beside the code it protects **(C)**. Defer a [separate research crate (B)](#future-research) until a new experiment needs it.

Use the accepted squash commit on `main` as the cleanup baseline. Preserve the camera, fallback and lifetime checks used to qualify Ultra.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| [1](#stage-1--classify-the-research) | Inventory and coverage map | Complete |
| [2](#stage-2--preserve-the-source) | A · Verified source archive | Complete · Checkpoint A approved |
| [3](#stage-3--rescue-the-regression-suite) | C · Shallow tests and shared fixtures | Next · Checkpoint B |
| [4](#stage-4--retire-experiments-in-batches) | Remove approved research and repair references | Pending |
| [5](#stage-5--verify-and-review) | Behaviour, coverage and maintenance comparison | Pending · Checkpoint C |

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
- [x] Trace `use super::*`, private access, relative shader includes and test-only hooks. The raster trials borrow screenshot, fade and memory admission helpers from surface tests. Check the [MSAA OIT integration](archive/plan_00037_unified_transparency.md), GPU supervisor case names and active work in Plans [18](plan_00018_voxel_rendering.md), [25](plan_00025_compute_rasterisation.md), [27](plan_00027_point_cloud_render_strategies.md) and [41](plan_00041_smooth_gpu_indirect_and_model_fades.md).

### Inventory at `9e86b55`

Clean squash baseline on Windows x64 MSVC, Rust 1.100.1, Cargo 1.100.1 and Tokei 12.1.2. `tokei --files -o json -t Rust crates/bevy_voxel_anim/src` counted 77,468 Rust code lines. The initial test tree totals still hold. Skinning contributes 34 shaders and surface 41.

Ran `cargo build --locked -p bevy_voxel_anim --lib` and `cargo test --locked -p bevy_voxel_anim --lib --no-run`, then repeated both with `--features visibility-probe`. Listed each executable with `--list --format terse` and again with `--ignored`. Saved compiler JSON, dependency files and qualified names under `target/renderer-cleanup/9e86b55/`.

| Plugin build | Regular | Ignored | In-scope files in library / harness |
| --- | ---: | ---: | ---: |
| Ordinary | 299 | 227 | 0 / 309 |
| Visibility probe | 302 | 227 | 0 / 309 |

All 423 in-scope names and ignore flags match across configurations. The three extra probe tests cover instance selection, command offsets and rank decoding elsewhere. The two harness builds took 9.4 s and 57.2 s under different cache conditions. Establish comparable warm dependency baselines before drawing timing conclusions.

The [coverage map](ref/plan_00042_renderer_inventory.md) accounts for 32 keep, 60 move, 19 archive candidates and 312 unresolved tests. All archive candidates are ignored. Leave every unresolved dependency in place. Of 234 Rust files, 217 import `super::*` and 64 contain `include_str!`. Rescue the five plugin checks and the shared admission helpers first. Preserve the PNG fixture consumed outside the crate.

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

## Stage 3 — Rescue the regression suite

Move one family at a time while the old controls still work. Prefer tests beside their owner. Share helpers only when multiple suites use them.

| Proposed home under `src/render/` | Coverage to retain |
| --- | --- |
| `skinning/tests` | Packed decoding, pose addressing, CPU/GPU parity, dispatch limits and recovery |
| `surface/tests` | Ownership, opacity, depth, outlines, camera proximity and fallback |
| `raster/tests` | Coverage, admission, composition, missing capabilities, budgets and camera lifetime |
| `test_support` | Shared scene setup, readback, image comparison and supervised device helpers |

- [ ] Rescue the five plugin checks buried under `…/resident/resolution/plugin` first. Preserve late camera activation, resize, removal, multiple views and resource replacement. Keep [Plan 39’s fade checks](archive/plan_00039_compute_camera_fade.md#39c-results--based-on-2f8c888) and the unmarked-camera allocation assertions.
- [ ] Separate current shader and layout checks from superseded implementations. Keep reusable correctness references where they catch failures that image hashes alone miss. Preserve useful CPU-only tests in the ordinary suite.
- [ ] Run each successor against the same inputs and expected results. Update exact test filters and supervisor callers. Keep private access narrow and avoid expanding the public renderer API for historical probes.

**Checkpoint B** — Review the old-to-new coverage map and parity results. Agree on the removal batches before deleting any remaining experiments.

## Stage 4 — Retire experiments in batches

- [ ] Remove superseded raster, binning, subgroup and timing comparisons, then historical surface storage, transparency and outline trials. Adjust the order for shared dependencies. Keep each batch independently buildable and reversible.
- [ ] Remove orphaned trial shaders, hooks, fixtures and development dependencies only after checking all remaining consumers. Preserve the production renderer, diagnostic features, benchmark harness and active OIT crate.
- [ ] Point live instructions to retained tests. Link historical plan references to the original revision or archive index, preserving the findings and reproduction context. Check archived plans, skills, scripts and documentation for broken paths.

## Stage 5 — Verify and review

- [ ] Reconcile every retired regular and ignored test with the approved inventory. Run workspace formatting, locked checks, tests and Clippy, plus standalone plugin and diagnostic builds. Compare existing lint findings separately.
- [ ] Use [hash-first comparisons](../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#compare-experiment-captures) and the [supervised workflow](../skills/benchmark-lab-bench/SKILL.md#compare-deterministic-captures) for retained Vulkan and DX12 cases. Include unmarked views, Standard contours, fades, budget refusal, fallback and recovery. Investigate mismatches before refreshing any reference.
- [ ] Report Rust and shader counts, test inventory, deepest path and matched test build times before and after. Keep toolchain, profile, features and cache conditions comparable. Leave the normal development cache intact.

**Checkpoint C** — Confirm preserved behaviour and coverage, archive recoverability and remaining limitations. Ask before archiving this plan.

## Future research

**B · Separate experimental crate.** If new research needs a reusable harness, trial a local crate under ignored `experiments/` with its own workspace and path dependencies on the production crates. Start with one experiment using public inputs. Keep private regression tests in the plugin. Promote reusable tools into the repository deliberately. Avoid porting retired trials solely to preserve them.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Archive and inventory | `9e86b55` · [Coverage map](ref/plan_00042_renderer_inventory.md) · [Verified restore](#restoration-results) | Approved. Rescue the five plugin tests first. Leave unresolved cases in place. No removals before Checkpoint B. |
| B · Regression coverage | | |
| C · Final verification | | |
