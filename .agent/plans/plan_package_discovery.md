# animatrwr — RWR packages, Workshop and multiple asset roots

**Status** — Draft for review · No implementation started · Bevy 0.20.1

Discover packages across an RWR installation, Steam Workshop libraries and user-supplied directories. Let the user choose which package supplies the characters and show where its animations came from. Keep existing viewer, benchmark and Photographrwr commands reproducible.

**Recommendation** — Index many roots, then load one selected package at a time. Start with CLI selection shared by all modes. Add interactive package switching after the loading and cleanup rules are verified. Keep vanilla as the default. A combined grid of unrelated animation sets is a separate design decision.

## Decisions for review

| Question | Proposed starting point | Trade-off |
| --- | --- | --- |
| What opens by default? | Installed `vanilla`. Discover other packages when listing, selecting or opening the package picker. | Existing startup stays cheap. Mod content needs an explicit selection. |
| What does a package contain? | Its own character models and one resolved animation set. Show variants separately. | Keeps overrides inspectable. A package with 14 variants shows those 14 candidates, without automatically adding the base roster. |
| How should missing animations work? | Explicit override, then local file, then a unique declared base, then installed vanilla if no base is declared. Always show the source. | Helps model-only packages. Matching particle counts alone cannot prove the pose is right. |
| How should duplicate names work? | Qualify the package by source. Resolve model stems only within the selected package. Refuse ambiguous selections. | Avoids silent changes when a new mod is installed. |
| What belongs in the first release? | Inventory, explicit selection, viewer, per-package LAB BENCH and Photographrwr. Review interactive switching separately. | Useful early milestone without changing the runtime to coordinate unrelated clip libraries. |

## Local evidence · 15 December 2026

Read-only inspection found 23 directories under `RunningWithRifles/media/packages` and two items under the supplied Workshop root. The candidate counts below come from an exploratory XML scan of model roots containing skeleton sticks. Reproduce them with the Rust scanner before using them as acceptance data. The [XML inspector](../../crates/rwr_data/examples/inspect.rs) verified one model and its local clip library for each row with a clip count.

| Origin | Package | Character candidates | Local soldier clips | Notes |
| --- | --- | ---: | ---: | --- |
| Game | `vanilla` | 267 | 556 | Existing reference |
| Game | `vanilla.desert` / `vanilla.winter` | 14 / 23 | — | Variants overlap vanilla stems. Winter has no top-level package config. |
| Game | `man_vs_world` / `man_vs_zombies` / `teddy_hunt` | 10 / 43 / 1 | — | Model-only cases |
| Game | `ww2_base` | 217 | 641 | Verified `soldier_fsj_1` |
| Game | `ww2_undead` | 63 | — | Config contains an overlay referencing `media/packages/ww2_base` |
| Workshop 2263465540 | `running_from_exterminatus` | 184 | 958 | Verified `am_commissar` |
| Workshop 784538402 | `viper` | 0 | — | Maps only. A valid item can have no characters. |

The scan found 48 repeated stems, including `soldier_a1` in vanilla and winter. All three sampled animation files have 15 positions per frame and different contents. Choosing a file on frame size alone would hide those differences. The overlay declaration is evidence of a relationship. Its effect on soldier animations needs testing before adopting it as an automatic rule.

```text
<library>/steamapps/
├── common/RunningWithRifles/media/packages/
│   ├── vanilla/models/
│   ├── vanilla.winter/models/
│   └── ww2_base/models/
└── workshop/content/270150/
    ├── 2263465540/media/packages/running_from_exterminatus/models/
    └── 784538402/media/packages/viper/maps/
```

## Proposed interface

These commands illustrate the draft. Only the existing vanilla invocations work today. Quote paths containing spaces. Package keys use forward slashes on every platform.

```powershell
# Inventory with origin, stable key, candidate count and animation source
cargo dev -- --list-packages

# An installed package, with a short name allowed when unique
cargo dev -- --package game/ww2_base
cargo rel -- --benchmark --package ww2_base

# Workshop content in any detected Steam library
cargo dev -- --package workshop/2263465540/running_from_exterminatus

# Explicit roots for a portable installation or another Steam library
cargo dev -- --rwr-dir "D:/Games/RunningWithRifles" --workshop-dir "C:/Program Files (x86)/Steam/steamapps/workshop/content/270150" --list-packages
cargo dev -- --asset-root "scratch=D:/RWR mods/media/packages" --package scratch/my_mod

# Choose a base explicitly for models without their own animation file
cargo dev -- --package game/ww2_undead --animations-from game/ww2_base

# Use a verified model and the package's own first clip
cargo rel -- --render --package workshop/2263465540/running_from_exterminatus --model am_commissar --animation 0 --output ./renders/commissar.png
cargo rel -- --render --package game/ww2_base --all-models --animation 0 --output ./renders/ww2_base
```

| Option | Contract |
| --- | --- |
| `--rwr-dir <install>` | Preserve the existing installation override. An explicit installation limits automatic Workshop lookup to its containing Steam library when identifiable. Other roots remain available by explicit request. |
| `--workshop-dir <path>` | Repeatable directory containing item IDs, such as `…/workshop/content/270150`. Explicit entries replace automatic Workshop scanning. |
| `--asset-root <alias=path>` | Repeatable named directory containing package folders directly. Split on the first equals sign. Reject duplicate aliases, separators and reserved names `game` and `workshop`. |
| `--list-packages` | Print a deterministic inventory without creating a window or GPU device. Send warnings to stderr. Reject rendering and benchmark options. Distinguish a discovered candidate from a validated character. |
| `--package <key>` | Select one package for viewing, benchmarking or rendering. A bare name must be unique. Omission keeps the existing installed vanilla selection. |
| `--animations-from <key>` | Require a package selection and use the named package's local soldier file. Report missing, ambiguous or incompatible data explicitly. |

## Architecture

The [current discovery code](../../crates/rwr_catalog/src/discovery.rs) hard-codes vanilla and stops after finding one game installation. The [catalogue](../../crates/rwr_catalog/src/lib.rs) stores paths relative to one root. The [Bevy integration](../../crates/rwr_catalog/src/integration.rs) registers one `rwr://` reader and moves completed XML into typed storage. The [viewer](../../src/plugins/viewer/catalog.rs) and [grid](../../src/plugins/viewer/stress_test.rs) share one animation handle. Preserve that simple playback model for each active package.

```mermaid
flowchart TD
    A[Game installation] --> D[Enumerate package directories]
    B[Steam libraries and Workshop items] --> D
    C[Named package roots] --> D
    D --> E[Package index with origin and diagnostics]
    E --> F[List packages without Bevy rendering]
    E --> G[Resolve one package key]
    G --> H[Resolve local models and animation source]
    H --> I[Register bounded Bevy asset sources]
    I --> J[Load and validate typed assets]
    J --> K[Viewer and LAB BENCH]
    J --> L[Photographrwr]
```

- **`rwr_catalog` without Bevy** owns root enumeration, package identity, relative file locations, deterministic selection and diagnostics. Keep the vanilla convenience APIs as adapters. Use a separate package index so existing single-root users can still construct a catalogue from relative paths.
- **`rwr_catalog` with `bevy`** maps each validated root to a distinct asset source before `AssetPlugin` starts. Keep `rwr://` for existing installation paths. Generate internal source names for other roots. Use a root ID plus relative path for every model and animation, including cross-root fallback. Never use the stem as a cache key.
- **`animatrwr`** owns CLI policy, the package picker, embedded fallback, benchmark labels and output naming. Keep [Photographrwr](../../src/plugins/photographrwr/) and viewer selection on the same resolver.
- **`rwr_data`**, **`bevy_rwr_assets`** and **`bevy_voxel_anim`** retain their current responsibilities. Keep Steam and package policy out of asset conversion, animation systems and the shader. No new renderer features are planned.

## Delivery stages

Each stage should leave vanilla usable. Record evidence in the review log and check in before committing or starting the next stage.

### Stage 1 — Establish the package inventory

- [ ] Capture the existing vanilla candidate order, selected character, clip aliases, diagnostics and [workspace reference results](archive/plan_workspace_refactor.md#verification-results--b5fa16f).
- [ ] Create small synthetic filesystem fixtures for one installation, two Steam libraries, multiple packages in one Workshop item, separate manual roots, map-only content, duplicate stems and missing config files. Keep commercial and Workshop assets out of Git.
- [ ] Compare the Rust candidate predicate with the exploratory counts. Record malformed XML, unreadable files, empty skeletons and any layout exceptions separately. Inspect package configs for real overlay relationships.
- [ ] Measure directory enumeration, listing, selected-package loading and peak memory separately. Preserve a vanilla-only path that avoids scanning all Workshop model XML.

**Checkpoint A** — Agree on supported directory layouts and confirm the local counts or explain differences.

### Stage 2 — Discover multiple roots without Bevy

- [ ] Extract Steam library enumeration from installation lookup. Retain the primary Steam folder and parse legacy and modern `libraryfolders.vdf` entries, including escaped paths. Avoid treating numeric app IDs and sizes inside nested tables as library paths.
- [ ] Probe each library's `steamapps/workshop/content/270150` independently of its RWR app manifest. Enumerate numeric item folders, then each direct child of `media/packages`. Do not assume one package per item or require the game and mods to share a drive.
- [ ] Accept explicit roots on all platforms, including standalone self-contained packages when Steam or the base game is unavailable. Validate supplied roots and distinguish user errors from absent optional libraries.
- [ ] Canonicalise existing roots, deduplicate repeated physical paths and enforce containment. Skip directory links, junctions and cycles during traversal. Reject absolute or parent-traversing metadata paths and files resolving outside the intended root. Read local files only.
- [ ] Enumerate immediate package directories even when `package_config.xml` is absent. Treat display names as optional metadata. Avoid promoting nested overlay content such as `ww2_base/packages/edelweiss` to a new top-level package.

**Checkpoint B** — Fixture tests pass on the engine-independent path. The local inventory finds both Workshop items and identifies the map-only package without loading any character assets.

### Stage 3 — Resolve identities, models and animations

- [ ] Use stable keys `game/<package>`, `workshop/<item-id>/<package>` and `<alias>/<package>`. Preserve spelling for display and use the current ASCII-insensitive matching rules. Sort by origin, item ID or alias, package and relative path with deterministic tie-breaks.
- [ ] Deduplicate the same physical package reached twice. If distinct libraries contain different copies of one Workshop key, report both paths and require a narrower explicit root or named alias. Never silently prefer scan order.
- [ ] Generalise the existing recursive `models/` scan and preserve skip counts. Collect package-local `soldier_animations.xml` candidates, preferring the conventional `models/` location. Restrict any wider search to that package, excluding nested package trees. Report ties.
- [ ] Resolve exact qualified keys first. For ambiguous bare package names or duplicate model stems inside a package, list the qualified choices or relative files. Support an exact indexed model-relative path when a stem alone cannot disambiguate. Never interpret arbitrary input as a host file path.
- [ ] Test the proposed animation policy below against winter, WW2 and Workshop content. Parse only relevant config data. Do not run scripts or emulate the game's full overlay engine.

| Priority | Selection | Failure policy |
| --- | --- | --- |
| 1 | Explicit `--animations-from` | Require a local animation file in that package. Never silently substitute another. |
| 2 | Selected package's local file | A malformed or incompatible local file is a diagnostic, not a reason to switch libraries. |
| 3 | Verified declared base | Follow only indexed package references. Detect self-references, cycles, missing bases and conflicting candidates. Require an explicit choice if unresolved. |
| 4 | Installed vanilla | Only for a missing local file with no declared base. Label the fallback, validate it and allow an explicit override. |

A package with no character models remains visible in inventory with a reason. A package with animations alone may still supply clips. Validate timing, nonempty frames, shared particle count, model bindings and renderable points using the existing loaders. Review representative poses because equal particle counts do not establish matching joint order.

**Checkpoint C** — Demonstrate distinct vanilla and winter `soldier_a1` selections and correct provenance for the three measured clip sets. Approve or revise automatic fallback before integration.

### Stage 4 — Integrate asset loading and the CLI

- [ ] Add the [CLI](../../src/cli.rs) options, conflicts, examples and actionable errors. Route inventory through the data-only path before application setup. Test selection without a GPU.
- [ ] Register selected model and animation roots before Bevy builds the asset server. For later interactive switching, register all permitted roots up front or restart discovery explicitly. Keep the inventory separate from loaded assets.
- [ ] Carry package identity and resolved animation origin through requests, diagnostics and selection. Verify that identical relative paths from different roots produce distinct handles. Keep typed transfers single-owner and preserve strong handles for active characters.
- [ ] Keep the viewer's embedded fallback for ordinary startup. Report a specific failure for an explicit unusable package. Timed and headless commands must fail with a nonzero exit if the requested assets cannot be used.
- [ ] Exercise selected-package viewing, one-model loading and shared animations across roots. Verify an unrelated broken package cannot block a valid selection.

**Checkpoint D** — Demonstrate `--list-packages` and review a vanilla, model-only, WW2 and Workshop character with `cargo dev`.

### Stage 5 — Verify LAB BENCH and Photographrwr

- [ ] Keep the grid scoped to the selected package. Show package, animation origin, model count and clip in benchmark output. Preserve the existing vanilla workload and CSV columns. Reject timed runs without `running` instead of changing the workload silently.
- [ ] Resolve search, clip aliases, selection and camera fitting against the active package. Preserve F5, loop mode, bind pose, overlays, grid transitions and paused playback.
- [ ] Keep `--model`, sequences and `--all-models` scoped to one package. Preserve explicit destinations, preflight filename collisions and honour overwrite rules. Keep single-model requests selective and catalogue export bounded to one model at a time.
- [ ] Preserve vanilla F12 filenames. Include a filesystem-safe origin and package identifier for other sources. Test duplicate names, invalid filename characters, capture during loading and output collisions.
- [ ] Compare vanilla reference images and grid cache counters with the archived baseline. Validate at least one full Workshop export and one inherited-animation package. Report rejected models by package and reason.

**Checkpoint E** — Review the CLI-selected package workflow, benchmark labels, representative PNGs and memory behaviour. Decide whether to proceed with interactive switching in this release.

### Stage 6 — Interactive package switching

- [ ] Prototype a separate package selector in single view. Show origin, display name, folder key and animation source. Retain the current model and clip search within the active package. Review the control and HUD placement before assigning a shortcut.
- [ ] Prepare the next package separately, retain the current scene until success and discard stale completions after rapid changes. Reuse a shared animation handle when switching between packages that inherit the same file.
- [ ] Publish the new selection in `VoxelSpawnSet::Configure`. Reset stale search rows, model indices and camera framing. Preserve a compatible named clip where possible, otherwise use the package's preferred clip. Avoid carrying numeric aliases across unrelated libraries.
- [ ] Block switches during timed runs, grid playback and active capture. Release superseded character and catalogue handles after the swap and verify geometry eviction. On failure keep the previous scene usable.
- [ ] Compare peak memory during swaps and settled memory over ten repeated cycles. If maintaining two loaded packages is too costly, review an unload-first design with a loading screen.

**Checkpoint F** — Review switching, failed loads and recovery in the viewer. Confirm that repeated switches do not retain old catalogues.

### Stage 7 — Regression checks and documentation

- [ ] Run the workspace and isolated catalogue checks. Include synthetic tests for unavailable Steam, explicit paths with spaces, case collisions, conflicting roots, traversal, bad metadata and missing clips.
- [ ] Repeat installed checks when the relevant content is available. Keep optional Workshop tests independent of specific subscriptions in CI. Record the inventory used in each manual run.
- [ ] Update the [README](../../README.md), [migration guide](../../docs/workspace-migration.md), [benchmark workflow](../skills/benchmark-lab-bench/SKILL.md) and [export workflow](../skills/photographrwr/SKILL.md). Document package keys, precedence, diagnostics, fallback and exclusions.

```powershell
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo test --workspace --locked
cargo test -p rwr_catalog --no-default-features --locked
cargo test -p rwr_catalog --features bevy --locked
cargo tree -p rwr_catalog --no-default-features
cargo test -p animatrwr --lib installed_catalog_and_grid -- --ignored --nocapture
cargo test -p animatrwr --lib f12_preserves -- --ignored
cargo test -p animatrwr --bin animatrwr photographrwr_ -- --ignored --test-threads=1
cargo doc --workspace --no-deps --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

**Checkpoint G** — Verify unchanged vanilla commands, deterministic package selection, explicit failures, stable memory and dependency isolation. Compare lint results with the two existing search UI argument-count findings.

## Review log

| Checkpoint | Revision | Evidence and decision |
| --- | --- | --- |
| A · Inventory | | |
| B · Roots | | |
| C · Resolution | | |
| D · CLI and loading | | |
| E · Benchmark and export | | |
| F · Interactive switching | | |
| G · Final verification | | |

## Future possibilities

- A merged view of a base package plus overrides, once real package precedence is established. Keep an option to compare both versions of each overridden model.
- A cross-package browser or grid with per-character clip handles. Define how missing clips, speeds, numeric aliases and benchmark comparability work first.
- Batch export across packages into per-origin subdirectories with a manifest linking each PNG to its source model and animation library.
- Additional Workshop layouts, custom animation filenames, hot reload, persistent root preferences and discovery outside Windows Steam. Workshop downloads and subscription management remain outside this plan.
