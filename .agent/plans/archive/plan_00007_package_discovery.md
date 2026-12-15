# animatrwr — RWR packages, Workshop and multiple asset roots

**Status** — Stage 9 complete · Checkpoint I awaiting sign-off · Bevy 0.20.1

**The viewer opens `game/vanilla` on every launch unless `--package` is supplied.** Use vanilla’s own animation library, prefer `soldier_agent_female` and `still`, and retain the embedded fallback if ordinary startup fails. Installing mods, adding search roots or switching packages in a previous session must never change this default.

## Agreed behaviour

| Area | First release |
| --- | --- |
| Discovery | Detect Windows Steam libraries automatically. Accept repeatable Workshop and named roots on all platforms. Save no settings. |
| Inventory | List package directories and animation availability quickly. Defer model XML reads until selection or validation. |
| Roster | Show only the selected package’s own models. Winter’s 23 observed candidates stay separate from vanilla. |
| Animations | Use one local library or an explicit override. Require a choice when local animations are absent. Never infer a library from overlays or particle counts. |
| Validation | Check one pairing or all local pairings without a window or GPU. |
| Viewer | Switch packages and libraries through **F** search. Keep compatible characters, summarise rejections and retain the previous scene if none work. |
| LAB BENCH and Photographrwr | Use one selected package and library per grid or export. Preserve existing vanilla commands. |

## Local evidence · 15 December 2026

Read-only inspection found 23 directories under `RunningWithRifles/media/packages` and two items under the supplied Workshop root. The candidate counts below come from an exploratory XML scan of model roots containing skeleton sticks. Reproduce them with the Rust scanner before using them as acceptance data. The [XML inspector](../../../crates/rwr_data/examples/inspect.rs) verified one model and its local clip library for each row with a clip count.

| Origin | Package | Character candidates | Local soldier clips | Notes |
| --- | --- | ---: | ---: | --- |
| Game | `vanilla` | 267 | 556 | Existing reference |
| Game | `vanilla.desert` / `vanilla.winter` | 14 / 23 | — | Variants overlap vanilla stems. Winter has no top-level package config. |
| Game | `man_vs_world` / `man_vs_zombies` / `teddy_hunt` | 10 / 43 / 1 | — | Model-only cases |
| Game | `ww2_base` | 217 | 641 | Verified `soldier_fsj_1` |
| Game | `ww2_undead` | 63 | — | Config contains an overlay referencing `media/packages/ww2_base` |
| Workshop 2263465540 | `running_from_exterminatus` | 184 | 958 | Verified `am_commissar` |
| Workshop 784538402 | `viper` | 0 | — | Maps only. A valid item can have no characters. |

The scan found 48 repeated stems, including `soldier_a1` in vanilla and winter. All three sampled animation files have 15 positions per frame and different contents. Choosing a file on frame size alone would hide those differences. The overlay declaration is evidence of a relationship. It does not establish which soldier animations to use.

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

### Inventory and compatibility

```powershell
cargo dev -- --list-packages
cargo dev -- --check-package --package game/ww2_base
cargo dev -- --check-package --package game/vanilla.winter --animations-from game/vanilla
cargo dev -- --check-all-packages
```

These are mutually exclusive commands. Run them before viewer or renderer setup, reject benchmark and render options, and keep diagnostics on stderr.

| Command | Contract |
| --- | --- |
| `--list-packages` | Show stable key, origin, display name, models directory presence and local library availability. Include map-only and animation-only packages. Do not claim candidate counts or compatibility. |
| `--check-package` | Require `--package`. Validate one local or explicitly selected pairing. Report library origin, clips, required particles, candidate and accepted counts, and rejected files with reasons. |
| `--check-all-packages` | Check local pairings sequentially without selection flags. Report compatible, partially compatible, failed, library required and no character models separately. Do not try combinations across packages. |

Return a nonzero status for invalid requests, failed checks or any rejected candidates in a checked pairing. Finish the batch and print totals even after failures. Missing libraries and packages without characters are informational in batch mode. A requested individual check needs both a library and characters. Structural compatibility cannot prove that joint order matches visually.

### Selection and roots

```powershell
# Default viewer with vanilla
cargo dev

# An installed package, with a short name allowed when unique
cargo dev -- --package game/ww2_base
cargo rel -- --benchmark --package ww2_base

# Workshop content in any detected Steam library
cargo dev -- --package workshop/2263465540/running_from_exterminatus

# Explicit roots for a portable installation or another Steam library
cargo dev -- --rwr-dir "D:/Games/RunningWithRifles" --workshop-dir "C:/Program Files (x86)/Steam/steamapps/workshop/content/270150" --list-packages
cargo dev -- --asset-root "scratch=D:/RWR mods/media/packages" --package scratch/my_mod

# Choose an animation library explicitly for models without their own animation file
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
| `--package <key>` | Select one package for viewing, benchmarking or rendering. A bare name must be unique. Omission selects `game/vanilla`. Explicit CLI selection requires a local library or `--animations-from`. |
| `--animations-from <key>` | Require a package selection and use the named package's local soldier file. Report missing, ambiguous or incompatible data explicitly. |

## Architecture

The [current discovery code](../../../crates/rwr_catalog/src/discovery.rs) hard-codes vanilla and stops after finding one game installation. The [catalogue](../../../crates/rwr_catalog/src/lib.rs) stores paths relative to one root. The [Bevy integration](../../../crates/rwr_catalog/src/integration.rs) registers one `rwr://` reader and moves completed XML into typed storage. The [viewer](../../../src/plugins/viewer/catalog.rs) and [grid](../../../src/plugins/viewer/stress_test.rs) share one animation handle. Preserve that simple playback model for each active package.

```mermaid
flowchart TD
    A[Game installation] --> D[Discover permitted roots]
    B[Steam Workshop libraries] --> D
    C[Named roots] --> D
    D --> E[Lazy package index]
    E --> F[Fast inventory]
    E --> G[Resolve selected or local pairings]
    G --> H[Scan package models]
    H --> I[Compatibility report without GPU]
    D --> J[Register Bevy sources before AssetPlugin]
    J --> K[Load and validate selected assets]
    H --> K
    K --> L[Active catalogue]
    L --> M[Viewer and LAB BENCH]
    L --> N[Photographrwr]
```

- **`rwr_catalog` without Bevy** owns root enumeration, package identity, relative file locations, deterministic selection and diagnostics. Keep the vanilla convenience APIs as adapters. Use a separate package index so existing single-root users can still construct a catalogue from relative paths.
- **`rwr_catalog` with `bevy`** maps each validated root to a distinct asset source before `AssetPlugin` starts. Keep `rwr://` for existing installation paths. Generate internal source names for other roots. Use a root ID plus relative path for every model and animation, including explicit cross-root pairings. Never use the stem as a cache key.
- **`animatrwr`** owns CLI policy, the package picker, embedded fallback, benchmark labels and output naming. Keep [Photographrwr](../../../src/plugins/photographrwr/) and viewer selection on the same resolver.
- **`rwr_data`**, **`bevy_rwr_assets`** and **`bevy_voxel_anim`** retain their current responsibilities. Keep Steam and package policy out of asset conversion, animation systems and the shader. No new renderer features are planned.

Register the game installation, permitted Workshop content directories and named roots up front for interactive use. Enumerate packages when first needed. Ordinary startup can scan vanilla directly without indexing unrelated packages. Inventory and checks bypass Bevy application setup.

| Proposed types | Responsibility |
| --- | --- |
| `DiscoveryOptions`, `AssetRootId` | Root configuration and internal identity |
| `PackageKey`, `PackageOrigin`, `DiscoveredPackage`, `PackageIndex` | Stable keys, source metadata and deterministic inventory |
| `AssetLocation`, `ResolvedPackage`, `AnimationOrigin` | Root-relative requests and provenance of local or explicitly selected animations |
| `CompatibilityReport` | Animation details, accepted models and per-file rejection reasons |

## Interactive switching

Extend the [existing search](../../../src/plugins/viewer/ui/search.rs) with three tabs. Show the active package and animation source in the HUD.

```text
 Models & Clips     [ Packages ]     Libraries

 Search: winter

 > vanilla.winter                         Game
   game/vanilla.winter
   Animation library required
```

| Control | Single viewer |
| --- | --- |
| F | Open Models & Clips with the existing combined search |
| Tab / Shift+Tab | Cycle tabs forwards or backwards |
| Mouse | Select tabs and results |
| Up / Down | Navigate filtered rows and keep the highlighted result visible |
| Enter | Confirm the highlighted choice |
| Escape | Cancel pending changes and retain the active scene |

```mermaid
flowchart TD
    A[Select package] --> B{Local library?}
    B -->|Yes| C[Use local library]
    B -->|No| D[Open Libraries for pending package]
    D --> E[Highlight last successful choice if available]
    E --> F[Confirm library]
    G[Change active package library] --> F
    C --> H[Prepare replacement catalogue]
    F --> H
    H --> I{Compatible models?}
    I -->|None or load failed| J[Show error and retain current scene]
    I -->|Some or all| K[Activate compatible models]
    K --> L[Show rejection summary and release old assets]
```

Libraries lists packages with local animation files, including animation-only packages. Opening it directly changes the active package’s pairing. For a model-only package, highlight its last successful library during this session if still available. Always require confirmation before loading it. No selection survives restart.

LAB BENCH keeps animation-only search. Block switches during grid playback, timed runs and active captures.

## Delivery stages

Each stage should leave vanilla usable. Record evidence in the review log and check in before committing or starting the next stage.

### Stage 1 — Establish the package inventory

- [x] Capture the existing vanilla candidate order, selected character, clip aliases, diagnostics and [workspace reference results](plan_00006_workspace_refactor.md#verification-results--b5fa16f).
- [x] Create small synthetic filesystem fixtures for one installation, two Steam libraries, multiple packages in one Workshop item, separate manual roots, map-only content, duplicate stems and missing config files. Keep commercial and Workshop assets out of Git.
- [x] Compare the Rust candidate predicate with the exploratory counts. Record malformed XML, unreadable files, empty skeletons and any layout exceptions separately. Record overlay metadata for context only.
- [x] Measure directory enumeration, listing, selected-package loading and peak memory separately. Preserve a vanilla-only path that avoids scanning all Workshop model XML.

#### Stage 1 results · `17ef846`

**Inventory** — 23 game packages and two packages across two Workshop items. Nine have a direct `models/` directory. The Rust candidate counts match every row in the [exploratory inventory](#local-evidence--15-december-2026). These are candidates, not confirmed compatible characters.

| Package | XML scanned | Candidates | Skeleton without sticks | No skeleton | Other roots |
| --- | ---: | ---: | ---: | ---: | ---: |
| man_vs_world | 11 | 10 | 1 | 0 | 0 |
| man_vs_zombies | 44 | 43 | 1 | 0 | 0 |
| teddy_hunt | 1 | 1 | 0 | 0 | 0 |
| vanilla | 641 | 267 | 365 | 1 | 8 |
| vanilla.desert | 18 | 14 | 4 | 0 | 0 |
| vanilla.winter | 27 | 23 | 4 | 0 | 0 |
| ww2_base | 497 | 217 | 278 | 1 | 1 |
| ww2_undead | 63 | 63 | 0 | 0 | 0 |
| running_from_exterminatus | 376 | 184 | 191 | 0 | 1 |
| **Total** | **1,678** | **822** | **844** | **2** | **10** |

A temporary Rust probe reused the [vanilla scan loop](../../../crates/rwr_catalog/src/discovery.rs) with each models directory as input. A separate quick-xml event pass counted direct `model/skeleton/stick` elements. It found zero unreadable files and zero XML stream errors. This pass does not check every attribute or validate asset semantics. The remaining 16 packages include map-only `viper`.

**Layouts** — Both desert and winter lack top-level configs. Only vanilla, ww2_base and running_from_exterminatus have a local `models/soldier_animations.xml`. Keep `ww2_base/packages/{edelweiss,pacific,ww2_undead}` out of top-level discovery. The configs of edelweiss, pacific, ww2_combined and ww2_undead reference ww2_base. camera_mod references itself. None grant animation inheritance. Steam reported 31 library candidates for one VDF library path. Stage 2 must exclude numeric app entries.

**Vanilla reference** — The installed viewer test selected `soldier_agent_female` (row 106 of 267). The preferred clip is `still` (1), with `running` at 2. All 556 decimal aliases resolve to their authored indices. The 556 clips, 3,382 frames and 562,443 bound voxels match the archived reference. Discovery skipped 631 mesh files and three other files in addition to the XML exclusions above. Only vanilla was scanned at ordinary startup.

Local evidence lives under `target/package-discovery/17ef846/`. For comparisons, hash UTF-8 rows with LF terminators using SHA-256.

- `models.txt` — installation-relative paths with forward slashes in discovery order, from `chick_bananchick.xml` through `ww2_soldier_ss_radio_undead.xml`. Digest `8ECDEE144302F6913C49C661FA5E9A02FCAAD0B70F2472C34BED37AABE560E2D`.
- `aliases.tsv` — 1,112 sorted alias and index rows separated by a tab. Digest `6B2A5F58995C6E2431446643634D8706374B45D074EEA9B05E670A67DBDCA41E`.

**Measurement** — Local Rust probe, Windows x64, dev dependencies, optimisation level 1, supplied game and Workshop paths. Each row used one warm-up and five fresh processes. Medians below use elapsed time inside the probe and process-lifetime peak working set through that operation. No Steam lookup, Bevy or GPU setup. The first two rows estimate filesystem costs ahead of CLI implementation.

| Operation | Median ms | Median peak MiB |
| --- | ---: | ---: |
| Enumerate game and Workshop package directories | 0.219 | 4.625 |
| Enumerate and probe config, models and conventional library paths without reading XML | 1.371 | 4.664 |
| Vanilla only, discover and retain all validated rwr_data models and clips | 727.262 | 38.199 |

**Checks** — The [synthetic fixture](../../../crates/rwr_catalog/tests/fixtures/mod.rs) covers two Steam libraries, one installation, a second-library Workshop item containing character and map packages, a standalone named root, ambiguous stems and a config-free variant. The current tests verify vanilla isolation and independent sample data. Multi-root enumeration comes in Stage 2. Both catalogue feature configurations and the ignored `installed_catalog_without_renderer` and `installed_catalog_and_grid` tests passed.

**Checkpoint A** — Approved direct game packages, numeric Workshop items containing `media/packages/`, and named package parents. All exploratory counts confirmed.

### Stage 2 — Discover multiple roots without Bevy

- [x] Extract Steam library enumeration from installation lookup. Retain the primary Steam folder and parse legacy and modern `libraryfolders.vdf` entries, including escaped paths. Avoid treating numeric app IDs and sizes inside nested tables as library paths.
- [x] Probe each library's `steamapps/workshop/content/270150` independently of its RWR app manifest. Enumerate numeric item folders, then each direct child of `media/packages`. Do not assume one package per item or require the game and mods to share a drive.
- [x] Accept explicit roots on all platforms, including standalone self-contained packages when Steam or the base game is unavailable. Validate supplied roots and distinguish user errors from absent optional libraries.
- [x] Canonicalise existing roots, deduplicate repeated physical paths and enforce containment. Skip directory links, junctions and cycles during traversal. Reject absolute or parent-traversing metadata paths and files resolving outside the intended root. Read local files only.
- [x] Enumerate immediate package directories even when `package_config.xml` is absent. Treat display names as optional metadata. Avoid promoting nested overlay content such as `ww2_base/packages/edelweiss` to a new top-level package.

#### Stage 2 results · based on `be0010e`

The [root API](../../../crates/rwr_catalog/src/discovery/roots.rs) separates `DiscoveryOptions::discover()` from `DiscoveredRoots::packages()`. The latter reads directory metadata only. The [Steam reader](../../../crates/rwr_catalog/src/discovery/steam.rs) now reports one library on the reference machine, down from 31 candidates. Explicit Workshop paths replace automatic lookup. A supplied installation limits automatic probing to its own Steam library. Named roots work without Steam or an installation.

**Installed inventory** — 23 game packages and two Workshop packages, matching Stage 1. Item `2263465540` contains `running_from_exterminatus` with a models directory. Item `784538402` contains `viper` with maps and no models directory. Neither package needed character XML reads. Reproduce with `cargo test -p rwr_catalog --no-default-features --locked installed_package_directories -- --ignored --nocapture`.

**Checks** — [Fixture tests](../../../crates/rwr_catalog/tests/roots/mod.rs) covered a Workshop-only secondary library, multiple packages per item, excluded nested overlays, absent or malformed library lists, invalid manifest paths, explicit overrides, standalone roots and Windows directory junctions. Windows symlink privileges were unavailable, so the test creates real junctions using PowerShell on Windows and symlinks on Unix. Only Windows was run here.

- 13 regular catalogue tests passed without default features and 15 with Bevy. Both installed catalogue checks and the installed viewer/grid check passed. Vanilla loaded 267 models, 556 clips and 562,443 bound voxels and selected `soldier_agent_female`.
- Workspace formatting and all-target checks passed. Strict catalogue Clippy passed in both configurations. The default catalogue dependency tree contains no Bevy crates.
- Package keys and model resolution remain in Stage 3. The viewer still uses the vanilla adapter.

**Checkpoint B** — Installed and synthetic inventories verified and approved.

### Stage 3 — Resolve identities, models and animations

- [x] Use stable keys `game/<package>`, `workshop/<item-id>/<package>` and `<alias>/<package>`. Preserve spelling for display and use the current ASCII-insensitive matching rules. Sort by origin, item ID or alias, package and relative path with deterministic tie-breaks.
- [x] Deduplicate the same physical package reached twice. If distinct libraries contain different copies of one Workshop key, report both paths and require a narrower explicit root or named alias. Never silently prefer scan order.
- [x] Generalise the existing recursive `models/` scan and preserve skip counts. Collect package-local `soldier_animations.xml` candidates, preferring the conventional `models/` location. Restrict any wider search to that package, excluding nested package trees. Report ties.
- [x] Resolve exact qualified keys first. For ambiguous bare package names or duplicate model stems inside a package, list the qualified choices or relative files. Support an exact indexed model-relative path when a stem alone cannot disambiguate. Never interpret arbitrary input as a host file path.
- [x] Resolve `--animations-from` first, otherwise use the selected package’s local file. Require explicit selection for missing libraries. Report malformed, ambiguous or incompatible files without substituting another library.

#### Stage 3 results · based on `212d102`

The [package index](../../../crates/rwr_catalog/src/packages.rs) keeps one entry per physical package, retaining named aliases for explicit selection. Separate copies sharing a Workshop key remain ambiguous. Model paths are exact indexed filenames relative to `models/`, including the XML extension. Bare stems are ASCII case-insensitive. The [shared scanner](../../../crates/rwr_catalog/src/discovery.rs) reports skip counts and excludes nested `packages/` trees.

**Installed pairings** — Run `cargo test --locked -p rwr_catalog --no-default-features installed_package_pairings -- --ignored --nocapture`. Each row checked one selected character and the complete chosen animation library.

| Package | Candidates | Character | Animation source | Clips |
| --- | ---: | --- | --- | ---: |
| `game/vanilla` | 267 | `soldier_a1` | Local | 556 |
| `game/vanilla.winter` | 23 | `soldier_a1` | Explicit `game/vanilla` | 556 |
| `game/ww2_base` | 217 | `soldier_fsj_1` | Local | 641 |
| `workshop/2263465540/running_from_exterminatus` | 184 | `am_commissar` | Local | 958 |

Vanilla and winter resolved distinct model files. Winter alone reported the missing library and requested `--animations-from <package>`. All four selected pairs parsed and matched particle counts. Full compatibility reports follow in Stage 4 and visual review in Stage 5.

**Checks** — [Resolver fixtures](../../../crates/rwr_catalog/tests/packages/mod.rs) cover conflicting copies in reversed root order, aliases, duplicate stems, path rejection, nested packages, library priority, ties and malformed or incompatible pairings. The catalogue passed 19 regular tests without Bevy, 21 with Bevy and three installed checks. The installed viewer/grid test retained the vanilla selection and 45,291,456-byte geometry payload. Formatting, workspace all-target checking, catalogue documentation and strict Clippy in both catalogue configurations passed.

**Checkpoint C** — Resolution verified and approved.

### Stage 4 — Inventory and compatibility CLI

- [x] Add the three inventory and validation commands, root options, conflicts and examples to the [CLI](../../../src/cli.rs).
- [x] Share validation with typed loading. Check parsing, timing, nonempty frames, consistent particle counts, model bindings and renderable points.
- [x] Retain one library and process one model at a time. Release completed assets between packages.
- [x] Test partial acceptance, invalid XML, empty packages, missing libraries, batch continuation, summaries and exit codes.
- [x] Verify fast listing reads no model XML and all three commands run without a window or GPU.

#### Stage 4 results · based on `819a19e`

The [CLI commands](../../../src/packages.rs) return before Bevy application setup. Listing reads optional package labels and checks library availability without scanning model XML. The [compatibility checker](../../../crates/rwr_catalog/src/integration/compatibility.rs) processes one character at a time and shares typed parsing, frame-size, particle-count and renderable-point checks with asset loading. Empty models are now rejected before entering the viewer catalogue.

**Installed results** — `--list-packages` listed 25 packages. `--check-all-packages` exited 0 with three compatible local pairings, six requiring a library, 16 without characters and no failures or partial results. All three libraries required 15 particles.

| Package | Library | Clips | Accepted / candidates |
| --- | --- | ---: | ---: |
| `game/vanilla` | Local | 556 | 267 / 267 |
| `game/ww2_base` | Local | 641 | 217 / 217 |
| `workshop/2263465540/running_from_exterminatus` | Local | 958 | 184 / 184 |
| `game/vanilla.winter` | Explicit `game/vanilla`, individual check only | 556 | 23 / 23 |

Winter alone exited 1 and requested `--animations-from`. The [command tests](../../../tests/package_commands.rs) verified exit 2 for incompatible flags, exit 1 on failed or partial checks, batch continuation, invalid timing and frame sizes, malformed assets, binding errors and informative skips. The inventory test held a model file exclusively open on Windows and saw no model scan.

**Regression checks** — Workspace tests, formatting, all-target checks and strict catalogue Clippy passed. Application Clippy allowed the existing search UI argument-count lint. The installed viewer/grid test accepted the same 267 vanilla models and retained `soldier_agent_female` and 45,291,456 geometry bytes.

**Checkpoint D** — Inventory and compatibility reports approved.

### Stage 5 — Bevy integration and CLI selection

- [x] Route viewer, benchmark and export selections through the shared resolver. Register permitted roots before creating the asset server.
- [x] Carry package identity and resolved animation origin through requests, diagnostics and selection. Verify that identical relative paths from different roots produce distinct handles. Keep typed transfers single-owner and preserve strong handles for active characters.
- [x] Keep the viewer's embedded fallback for ordinary startup. Report a specific failure for an explicit unusable package. Timed and headless commands must fail with a nonzero exit if the requested assets cannot be used.
- [x] Exercise selected-package viewing, one-model loading and shared animations across roots. Verify an unrelated broken package cannot block a valid selection.
- [x] Verify fresh launches open vanilla even with Workshop and named roots present. Test a standalone package without an installed game.

#### Stage 5 results · based on `a0ea872`

The [source registration code](../../../crates/rwr_catalog/src/integration/sources.rs) registers canonical directories before Bevy creates its asset server. The game retains `rwr://`. The active package records separate model and animation sources. Default startup resolves `game/vanilla` without enumerating Workshop items or named packages. The viewer retains the demo on ordinary loading failures, while explicit package failures exit with an error.

**Viewer and grid** — `cargo test --locked -p animatrwr --lib installed_package_viewer_and_grid -- --ignored --nocapture` exercised the windowless viewer schedules, grid entry and exit, character changes and geometry cache reuse. Accepted counts matched Stage 4.

| Package | Library | Loaded | Clips | First character |
| --- | --- | ---: | ---: | --- |
| `game/vanilla` | Local | 267 | 556 | `soldier_agent_female` |
| `game/vanilla.winter` | Explicit vanilla | 23 | 556 | `soldier_a1` |
| `game/ww2_base` | Local | 217 | 641 | `soldier_fsj_1` |
| `workshop/2263465540/running_from_exterminatus` | Local | 184 | 958 | `am_commissar` |

**Photographrwr** — Four 256 × 256 RGBA captures under `target/package-discovery/819a19e/stage5/` used `soldier_a1` with `still` for vanilla and winter, and clip 0 for the first WW2 and Workshop characters. The vanilla PNG matched the archived reference byte for byte. A separate `cargo dev` batch used two project models from `characters/demo` with `animations/shared` on another root. Both images saved, with one cached geometry at peak. All six PNGs had transparent, partially covered and opaque pixels.

**Checks** — Workspace tests, isolated catalogue tests without Bevy, formatting and all-target checks passed. Strict catalogue Clippy passed. Application Clippy allowed the existing search argument-count lint. [Source tests](../../../crates/rwr_catalog/tests/sources/mod.rs) covered standalone loading without Steam, distinct handles for identical relative paths, selective model requests and a single shared animation asset. Missing-library requests failed before window or GPU setup in all three modes. Timed performance checks remain in Stage 8.

**Checkpoint E** — Stage 5 approved for commit. To review interactively, launch each command separately and compare poses while playing, then press X to check the selected grid.

```powershell
cargo dev
cargo dev -- --package game/vanilla.winter --animations-from game/vanilla
cargo dev -- --package game/ww2_base
cargo dev -- --package workshop/2263465540/running_from_exterminatus
```

### Stage 6 — Search interface

- [x] Add Models & Clips, Packages and Libraries to the existing search state. Keep filtering, mouse selection, scrolling and keyboard navigation.
- [x] Show package keys, origins, local animation availability and the active pairing. Allow discovery from the embedded viewer too.
- [x] Implement pending pair selection, session-only highlights and cancellation. Test with simulated successful and failed load results before enabling live swaps.
- [x] Preserve animation-only grid search and suppress conflicting shortcuts.

**Checkpoint F** — Review tab layout, confirmation and cancellation with the current scene intact.

#### Stage 6 results · based on `32460cc`

The first visit to Packages or Libraries reads directory metadata for the open picker. Packages lists folders with a models directory. Libraries includes animation-only packages. Confirming a pair shows **Preview only** and leaves the scene and HUD pairing intact until Stage 7. Only a published catalogue updates session history.

Fixture tests covered keyboard and mouse input, embedded fallback, explicit library confirmation, a failed replacement after a library disappeared, cancellation and shortcut suppression. The installed viewer/grid test checked HUD and picker state for vanilla, winter, WW2 and the Workshop package.

Passed `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked`, `cargo clippy -p animatrwr --all-targets --no-deps --locked -- -D warnings`, `cargo test --workspace --locked --quiet` and `cargo test --locked -p animatrwr --lib installed_package_viewer_and_grid -- --ignored --nocapture`.

For visual review, run `cargo dev`, press **F**, then **Tab**, search for `vanilla.winter` and press **Enter**. Select `game/vanilla` in Libraries and verify the preview. Cancel with **Esc**. Try a local package by mouse, **Shift+Tab** directly to Libraries from Models & Clips, and **X** then **F** for animation-only grid search.

### Stage 7 — Live catalogue switching

- [x] Prepare replacements separately while the current scene stays visible. Display progress, block competing requests, support cancellation and discard stale completions.
- [x] Reuse typed handles for shared files, including unchanged models during library swaps. Validate each pairing before publication. Avoid consuming the same XML asset twice.
- [x] Publish in `VoxelSpawnSet::Configure`. Accept compatible models and display rejection counts and reasons. On failure retain the old scene and previous successful pairing.
- [x] Preserve the selected model by unambiguous name and the clip by authored name where possible. Never carry numeric aliases between libraries. Otherwise prefer `soldier_agent_female` then the first model, and `still` then the first playable clip in file order.
- [x] Reset stale rows, indices and camera framing. Preserve playback preferences, hollowing and colour settings. Update session history only on success.
- [x] Release superseded handles and verify geometry eviction. Measure peak and settled memory over ten repeated switching cycles.

**Checkpoint G** — Test successful, partial, failed and cancelled switches, library changes and return visits. Restart and verify vanilla opens with no remembered pairings.

#### Stage 7 results · based on `ac44063`

The viewer scans on a worker, then loads candidate assets through the registered Bevy sources. Escape discards the worker or queued handles. Publication in `VoxelSpawnSet::Configure` replaces the roster, selection, sources and camera framing together. Only published pairings update session history.

`CatalogLoading` indexes accepted source-qualified paths. Its pending fields use `CatalogInput::Xml` for new requests or `CatalogInput::Shared` for existing typed handles. Shared models are rechecked against the requested library. The HUD reports partial rejections and the picker explains failures. Playback speed and pause state carry over. A shared library keeps playback time and a new library starts at zero.

**Verification** — Workspace tests, formatting, all-target checking and strict workspace Clippy passed. Fixtures exercised embedded startup, partial acceptance, failed library validation, cancellation during scan and XML loading, subsequent selection, typed handle reuse, duplicate stems, numeric clip aliases, playback, hollowing and colours. The installed package/grid check passed for vanilla, winter, WW2 and Workshop.

**Ten-cycle check** — Run `cargo test --locked -p animatrwr --lib installed_switch_cycles -- --ignored --nocapture`. Each cycle selects winter with vanilla animations, then WW2, then vanilla. Return visits require confirmation. All 30 switches released superseded assets within five extra updates. One geometry, one library, exactly the current model roster and no raw XML assets remained. Recreating the app restored vanilla with only its startup pairing in history.

| Final run checkpoint | Working set (MiB) | Private bytes (MiB) | Lifetime peak working set (MiB) |
| --- | ---: | ---: | ---: |
| Startup | 43.73 | 27.18 | 43.73 |
| Cycle 1 | 50.34 | 33.58 | 68.86 |
| Cycle 5 | 52.81 | 37.85 | 70.43 |
| Cycle 10 | 52.82 | 38.71 | 70.53 |

PowerShell sampled the test process with `Get-Process` during a 150 ms pause after each settled marker. The first trial sampled teardown and was discarded. The two subsequent runs ended at 51.94 and 52.82 MiB working set. These measurements cover a headless ECS test without GPU rendering. Raw samples are under `target/package-discovery/ac44063/stage7-final/memory.csv`.

**Interactive review** — Use `cargo dev` to switch via **F → Tab**, change the library via **F → Shift+Tab**, cancel a load with **Esc** and revisit winter. Inspect the character, camera, colours, playback and HUD, then restart to check the vanilla default.

### Stage 8 — LAB BENCH and Photographrwr

- [x] Keep the grid scoped to the selected package. Show package, animation origin, model count and clip in benchmark output. Preserve the existing vanilla workload and CSV columns. Reject timed runs without `running` instead of changing the workload silently.
- [x] Resolve search, clip aliases, selection and camera fitting against the active package. Preserve F5, loop mode, bind pose, overlays, grid transitions and paused playback.
- [x] Keep `--model`, sequences and `--all-models` scoped to one package. Preserve explicit destinations, preflight filename collisions and honour overwrite rules. Keep single-model requests selective and catalogue export bounded to one model at a time.
- [x] Preserve vanilla F12 filenames. Include a filesystem-safe origin and package identifier for other sources. Test duplicate names, invalid filename characters, capture during loading and output collisions.
- [x] Compare vanilla reference images and grid cache counters with the archived baseline. Validate at least one full Workshop export and one explicit cross-package pairing. Report rejected models by package and reason.

**Checkpoint H** — Review benchmark labels and cache counters, representative PNGs and memory behaviour.

#### Stage 8 results · based on `96d0528`

The benchmark reports the package key, library, local or explicit origin, model count and clip before measurement. The five timing rows retain `scenario,samples,median_ms,p95_ms`. Photographrwr identifies the pairing on stdout and in failure messages. F12 keeps vanilla and embedded stems and prefixes other sources with the sanitised package key, including the Workshop item ID where applicable. Existing numbered files remain protected.

**LAB BENCH** — Two fresh `target/release/animatrwr.exe --benchmark --standard` runs used the [archived workload](plan_00006_workspace_refactor.md#lab-bench-reference) on an RTX 5070 Ti, NVIDIA 617.42, Vulkan, 800 × 600, AutoNoVsync, full Faces grid, sticks off and `running`. Times are median / P95 in ms. Memory is working set / private bytes / cumulative peak working set in MiB sampled at geometry reports.

| Measurement | Run 1 | Run 2 |
| --- | ---: | ---: |
| Playing, 500 frames | 15.378 / 16.875 | 15.321 / 17.375 |
| Paused, 500 frames | 8.243 / 8.936 | 8.672 / 10.098 |
| Warm entry, 10 transitions | 48.157 / 49.783 | 48.169 / 49.761 |
| Exit, 10 transitions | 11.792 / 12.556 | 11.941 / 13.002 |
| Single | 349.27 / 521.47 / 349.27 | 349.38 / 521.09 / 349.38 |
| First grid | 396.23 / 581.89 / 400.46 | 396.73 / 582.21 / 401.42 |
| Tenth re-entry | 414.51 / 602.64 / 414.52 | 428.82 / 620.30 / 428.82 |

Both matched the archived 267 models, 522,838 / 562,443 points, 268 entries, 268 misses, 191 meshes, 268 buffers and 45,291,456 payload bytes. Hits rose from zero to 2,680. Material writes were 267,000 playing and zero paused. Process memory grew across transitions despite stable geometry counts, as in the baseline. These runs do not establish a performance change.

Quick `--benchmark --package game/vanilla.winter --animations-from game/vanilla` reported Explicit, 23 models, 24 entries and 4,711,688 bytes throughout both grid snapshots. A fixture lacking `running` exited 1 before timing. A unit test also rejects non-looping `running`.

**Exports** — All five [archived manifests](plan_00006_workspace_refactor.md#installed-catalogue-and-captures) matched byte for byte across 290 PNGs. The 267 vanilla images, six running and eleven one-shot frames used the archived settings. A temporary F12 test used the bundled Christmas model from `test/mixed` with `test/shared` animations, verified `test_mixed_agent_dancing_flossing_0001.png` and matched the CLI at 512, 1024 and 2048 pixels. Removed the temporary instrumentation.

| Catalogue at 256 × 256 | Pose | Saved / expected | Failed | Peak cached geometries |
| --- | --- | ---: | ---: | ---: |
| game/vanilla | still | 267 / 267 | 0 | 1 |
| game/vanilla.winter with game/vanilla | still | 23 / 23 | 0 | 1 |
| workshop/2263465540/running_from_exterminatus | 0 | 184 / 184 | 0 | 1 |

Every catalogue filename matched its roster. All catalogue and panda frames decoded as RGBA with transparent, partial and opaque pixels. Inspected the vanilla agent, winter soldier, Workshop commissar and running panda. Winter alias 1 matched still and alias 2 matched six `RUNNING` frames after explicit overwrite. Winter rejected the vanilla-only panda and an existing destination. The mixed fixture saved its valid model, reported the package, library, broken file and XML parse error, and exited 1.

**Checks** — Workspace tests, formatting, all-target checks, strict workspace Clippy, both installed grid tests, the F12 GPU test and three headless Photographrwr GPU tests passed. The switched-grid test checks model and clip handles, search, F5, loop, bind pose, sticks and paused playback. Logs, memory CSVs, manifests and images are under `target/package-discovery/96d0528/stage8/`.

### Stage 9 — Final verification and documentation

- [x] Run the workspace and isolated catalogue checks. Include synthetic tests for unavailable Steam, explicit paths with spaces, case collisions, conflicting roots, traversal, bad metadata and missing clips.
- [x] Repeat installed checks when the relevant content is available. Keep optional Workshop tests independent of specific subscriptions in CI. Record the inventory used in each manual run.
- [x] Update the [README](../../../README.md), [migration guide](../../../docs/workspace-migration.md), [benchmark workflow](../../skills/benchmark-lab-bench/SKILL.md) and [export workflow](../../skills/photographrwr/SKILL.md). Document package keys, precedence, diagnostics, fallback and exclusions.

```powershell
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo test --workspace --locked
cargo test -p rwr_catalog --no-default-features --locked
cargo test -p rwr_catalog --features bevy --locked
cargo tree -p rwr_catalog --no-default-features
cargo test -p rwr_catalog --no-default-features --locked installed_ -- --ignored --nocapture
cargo test -p animatrwr --lib installed_catalog_and_grid -- --ignored --nocapture
cargo test -p animatrwr --lib installed_package_viewer_and_grid -- --ignored --nocapture
cargo test -p animatrwr --lib installed_switch_cycles -- --ignored --nocapture
cargo test -p animatrwr --lib measure_catalogue_interiors -- --ignored
cargo test -p animatrwr --lib f12_preserves -- --ignored
cargo test -p animatrwr --bin animatrwr photographrwr_ -- --ignored --test-threads=1
cargo doc --workspace --no-deps --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

- [x] Compare vanilla reference renders with the archived workspace baseline. Verify default startup, search controls, explicit pairings and compatibility reports.
- [x] Compare lint output with the two existing search UI argument-count findings.

**Checkpoint I** — Record release readiness against the criteria below. Archive the completed plan after sign-off.

#### Stage 9 results · based on `79e4c65` · 15 December 2026

All automated criteria passed. The only code change in this stage extends the CLI inventory test with malformed `package_config.xml`. The package retains its key and displays its folder name. Logs and inventory are under `target/package-discovery/79e4c65/stage9/`.

| Check | Result |
| --- | --- |
| Workspace | 145 passed. All 11 ignored tests passed separately, including the three headless GPU tests and F12. Formatting, all-target checks, Rustdoc and strict Clippy passed. Neither earlier search argument-count warning remains. |
| Isolation | 19 tests passed without default features and 24 with Bevy, excluding installed tests. The standalone catalogue dependency tree contains no Bevy. Synthetic tests cover absent Steam, spaces, conflicting keys and roots, traversal, metadata and missing clips. |
| Installed inventory | One Windows Steam library, 23 game packages and Workshop items `784538402` and `2263465540`. The same installation served all installed checks. Workshop content remains optional in automated tests. |
| CLI and viewer | Local checks and viewer grids agreed on 267 vanilla, 217 WW2 Base and 184 Running from Exterminatus models. Batch reported three compatible, six requiring a library, 16 without characters and zero partial or failed. Winter accepted 23 with explicit vanilla animations and exited 1 without a library. |
| Switching | Search and replacement tests passed for keyboard and mouse selection, library confirmation, cancellation, partial acceptance and failed replacement. Thirty installed switches released obsolete assets and fresh startup restored vanilla. Stage 7 includes the interactive user check. |
| Rendering and timing | Rehashed all 290 saved Stage 8 PNGs and verified all five manifests against the [archived reference](plan_00006_workspace_refactor.md#installed-catalogue-and-captures). Used the Stage 8 Standard runs for the unchanged runtime and benchmark workload. |

Ready for user review. Structural checks cannot establish visual joint alignment for arbitrary mod pairings. Stage 9 used automated viewer checks and did not repeat the interactive session or timed runs.

## Acceptance criteria

- Ordinary startup always selects installed vanilla with its own animations when usable. Existing vanilla commands, rendering and benchmark workload remain reproducible.
- Basic discovery builds without Bevy. Fast listing skips model XML. Compatibility checks run without a GPU and agree with viewer acceptance.
- Only explicit choices cross package boundaries. Missing libraries never trigger inferred inheritance.
- Single-view switching needs no restart. Partial loads report rejected models, failed switches preserve the scene and repeated cycles release obsolete assets.
- Workshop subscriptions are optional for automated tests. No package policy enters the voxel renderer or animation plugin.

## Review log

| Checkpoint | Revision | Evidence and decision |
| --- | --- | --- |
| A · Inventory | `be0010e` | 25 packages, 822 candidates, all nine counts matched. Layouts approved. |
| B · Roots | `212d102` | One Steam library, 23 game packages and both Workshop items. Approved. |
| C · Resolution | `819a19e` | Distinct vanilla and winter models, three local libraries, four pairings verified. Approved. |
| D · Inventory and checks | `a0ea872` | 668 local candidates and 23 winter candidates accepted. Approved. |
| E · CLI and loading | `8587ecd` | Four automated viewer/grid selections and six PNGs verified. Approved for commit. |
| F · Search interface | `ac44063` | Automated checks passed. Picker approved for commit. |
| G · Live switching | `96d0528` | Thirty installed switches and restart passed. User confirmed `cargo dev` and approved Stage 7. |
| H · Benchmark and export | `79e4c65` | Cache counters and all five manifests match. Winter and Workshop exports verified. Approved for commit. |
| I · Final verification | Based on `79e4c65` | Automated checks and documentation complete. Awaiting user sign-off before archiving. |

## Future possibilities

- Explicit package inheritance and merged rosters with independent access to overridden variants.
- Cached reports with file-change invalidation and a compatibility matrix across libraries.
- A cross-package browser or grid with per-character clip handles. Define how missing clips, speeds, numeric aliases and benchmark comparability work first.
- Batch export across packages into per-origin subdirectories with a manifest linking each PNG to its source model and animation library.
- Additional Workshop layouts, custom animation filenames, hot reload, persistent roots and pairings and discovery outside Windows Steam. Workshop downloads and subscription management remain outside this plan.
