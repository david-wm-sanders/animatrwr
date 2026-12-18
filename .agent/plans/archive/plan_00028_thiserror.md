# animatrwr — Adopt thiserror across the workspace libraries

**Status** — Complete · Checkpoints A–D signed off · Baseline `90869f1`

Can callers distinguish a missing package from a malformed model without parsing an English error message? Adopt `thiserror` across `rwr_data`, `rwr_catalog`, `bevy_rwr_assets` and `bevy_voxel_anim`. Give each crate ownership of the failures it can explain.

Use `thiserror` for typed library errors first. Then trial `anyhow` in the standalone `hollowrwr` tool. Keep `animatrwr` free of a direct `anyhow` dependency. Revisit that choice only if the trial identifies a concrete benefit for a specific application path.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Dependency and diagnostic conventions](#stage-1--dependency-and-diagnostic-conventions) | Complete |
| 2 | [rwr_data pilot](#stage-2--rwr_data-pilot) | Complete · A |
| 3 | [Bevy asset errors](#stage-3--bevy-asset-errors) | Complete |
| 4 | [Catalogue errors](#stage-4--catalogue-errors) | Complete |
| 5 | [Animation plugin errors](#stage-5--animation-plugin-errors) | Complete |
| 6 | [Application reporting and hollowrwr trial](#stage-6--application-reporting-and-hollowrwr-trial) | Complete · B |
| 7 | [Verification and documentation](#stage-7--verification-and-documentation) | Complete · C |
| 8 | [Localise viewer errors](#stage-8--localise-viewer-errors) | Complete · D |

## Agreed conventions

- Define specialised errors by responsibility. Add variants when a caller can distinguish failures, recover differently or report useful context. Keep the existing unified `rwr_data::Error` for the pilot. Simple helpers may return an existing error directly.
- Preserve causes with `#[from]` for unambiguous conversions and `#[source]` when attaching context. Keep indices, coordinates, paths and package keys as data. Format at the point of presentation where practical. Give each detail one owner so a printed chain explains the failure once.
- Keep library diagnostics in English and independent of Fluent. Preserve useful wording, exit codes, stdout and CSV formats. Keep existing viewer translations working throughout.
- Public signature changes are approved. Migrate workspace callers and tests in the same stage as each change. Use `#[non_exhaustive]` on public enums likely to grow and document how downstream callers should handle unknown variants. Review affected package versions and the lockfile before implementation commits.

## Stage 1 — Dependency and diagnostic conventions

- [x] Declare `thiserror = "2"` in [workspace dependencies](../../../Cargo.toml). Opt in each library as it migrates. Record current public error types and representative diagnostics before changing them.
- [x] Trace a malformed model and an out-of-range **bound** voxel through [asset conversion](../../../crates/bevy_rwr_assets/src/model.rs) and [package checks](../../../crates/rwr_catalog/src/integration/compatibility.rs). Capture where formatting currently discards a cause.
- [x] Define assertions for both the typed cause and the final message. For example, a package rejection should identify the package and file, the model error should identify the voxel index and `VoxelPositionError` should retain the offending axis and value.

### Stage 1 results · `90869f1`

The workspace already locks `thiserror` 2.0.20 transitively. The declaration alone leaves `Cargo.lock` unchanged. No member has opted in yet.

| Public boundary | Current failure representation |
| --- | --- |
| [rwr_data](../../../crates/rwr_data/src/error.rs) | Parsing and validation return `Error`. Only `Xml` exposes a source. Other variants carry record indices, names or counts. |
| [bevy_rwr_assets](../../../crates/bevy_rwr_assets/src/loaders.rs) | Parsers, model conversion and all three loaders return `io::Error`. Direct coordinate validation returns [VoxelPositionError](../../../crates/bevy_rwr_assets/src/position.rs) with `axis` and `value`. |
| [rwr_catalog](../../../crates/rwr_catalog/src/packages.rs) | Filesystem access uses `io::Result`. Discovery, selection and compatibility largely return `String`. [Bevy model selection](../../../crates/rwr_catalog/src/integration.rs) distinguishes `LoadFailed`, `WrongType`, `NoPoints` and `Incompatible { actual }` through `ModelError`. |
| [bevy_voxel_anim](../../../crates/bevy_voxel_anim/src/components.rs) | `VoxelSpawnFailed.reason`, world corners and billboard extent use `String`. Snapshot lookup and transport range validation use `&'static str`. The plugin re-exports `VoxelPositionError`. |

### Diagnostic baseline and assertions

The [package command test](../../../tests/package_commands.rs) builds a temporary `game/pilot` package with one valid model and three failures. Running `--check-package --package game/pilot` reports four candidates, one accepted and three rejected on stdout and exits with code 1. These are the observed rejection lines on stderr.

```text
game/pilot: rejected binding.xml: Bone 0 references missing voxel 9 in group 0
game/pilot: rejected broken.xml: ill-formed document: expected `</model>`, but `</wrong>` was found
game/pilot: rejected outside.xml: Model '<input>' voxel 0 has x=256 outside the allowed range -256..=255
```

- **Malformed XML.** The [data tests](../../../crates/rwr_data/tests/validation.rs) check that `Error::Xml` exposes the original `quick_xml::DeError` and displays its message once. Asset parsing wraps the data error in an `io::Error` of kind `InvalidData`. Catalogue `check_model` calls `to_string()`, leaving only a path and text in `CompatibilityReport.rejected`.
- **Bound voxel.** In `bound_points`, `format!` already discards the coordinate error before constructing the I/O error. Stage 3 should assert the original XML index and typed cause (`axis = 'x'`, `value = 256`) and retain the existing unbound-voxel control. Stage 4 should recover both typed causes through package rejections. The CLI test requires one line per rejected file and one occurrence of its reason. It deliberately allows removal of the redundant `<input>` label.
- **Validation.** Keep the missing binding indices above. The frame-size test checks `ParticleCount` fields and the message `clip 1, frame 0 has 2 particles, expected 1`.

Reproduce the baseline from the workspace root without an installation or GPU.

```powershell
cargo test --locked -p rwr_data --test validation -p animatrwr --test package_commands
cargo test --locked -p bevy_rwr_assets --lib validates_only_retained_coordinates_with_the_original_xml_index
cargo clippy --locked -p rwr_data --test validation -p animatrwr --test package_commands -- -D warnings
cargo fmt --all --check
```

All 18 focused tests passed, covering 10 data validation cases, seven package commands and one asset coordinate check. Focused Clippy and workspace formatting passed.

## Stage 2 — rwr_data pilot

- [x] Derive `thiserror::Error` for the [existing enum](../../../crates/rwr_data/src/error.rs). Preserve its variants, zero-based indices and the underlying `quick_xml::DeError` returned by `Error::source()`.
- [x] Compare malformed XML, invalid bindings and inconsistent keyframes with Stage 1. Check that validation failures remain matchable and messages retain their useful details.

### Stage 2 results · Based on `3c31ee6`

Only `rwr_data` opted into the workspace dependency. All 12 variants and their fields remain intact. The [decoder](../../../crates/rwr_data/src/lib.rs) uses `?` to convert the XML error. The combination of `#[error("{0}")]` and `#[from]` displays the parser message and exposes the parser error itself as the immediate source. A transparent wrapper would skip that level of the chain.

**Compatibility** — The enum is now `#[non_exhaustive]` so new validation cases can be added later. Downstream exhaustive matches need a fallback arm such as `other => report(other)`. All workspace targets compiled without caller changes. Bumped `rwr_data` from 0.1.0 to 0.2.0 for this API change.

The 11 validation tests passed against both implementations. They cover wrong and unreadable roots, the XML source type, missing binding indices and the inconsistent frame count. The pilot package produced identical stdout, three rejection lines, final error and exit code 1. Local comparisons are under `target/thiserror/3c31ee6/`.

```powershell
cargo test --locked -p rwr_data -p hollowrwr
cargo test --locked -p animatrwr --test package_commands
cargo test --locked -p bevy_rwr_assets --lib validates_only_retained_coordinates_with_the_original_xml_index
cargo clippy --locked -p rwr_data --all-targets -- -D warnings
cargo check --workspace --all-targets --locked
cargo fmt --all --check
```

All 40 tests passed, including the data doctest, 19 tool tests, seven package commands and the asset coordinate check. Strict crate Clippy, workspace compilation and formatting passed.

**Checkpoint A** — Review the derived enum, source chain and diagnostic output before migrating the Bevy libraries.

## Stage 3 — Bevy asset errors

- [x] Separate file reads and UTF-8 decoding from XML validation and model conversion in the [loaders](../../../crates/bevy_rwr_assets/src/loaders.rs). Preserve genuine I/O errors and retain the typed cause of invalid data.
- [x] Derive the [coordinate error](../../../crates/bevy_rwr_assets/src/position.rs) and attach it to the failing voxel. Update parser callers and tests that currently expect `io::ErrorKind::InvalidData`. Verify direct parsing and Bevy loading.

### Stage 3 results · Based on `3188d3e`

The [migration guide](../../../docs/workspace-migration.md#typed-asset-errors) covers the new public signatures. Direct model parsing returns `VoxelModelError`, which preserves the document error or the original voxel index and `VoxelPositionError`. Direct animation parsing returns `rwr_data::Error` and still defers frame-size checks to selection. Bumped `bevy_rwr_assets` from 0.1.1 to 0.2.0 for these API changes.

All three loaders return `RwrAssetError`. A failed stream retains its I/O error kind. Invalid UTF-8 retains the decoding offset without keeping the file bytes. Bevy reports a missing file before the loader runs. The [asset server test](../../../crates/bevy_rwr_assets/tests/loaders.rs) retrieved the typed failure through `AssetLoaderError::error()` and followed its sources to voxel 0, axis x, value 256. Bevy supplied the file path once.

The Stage 1 pilot returned the same stdout, exit code 1 and rejection details. The only change to the rejection lines was removing `Model '<input>'` from the coordinate message. Evidence is under `target/thiserror/3188d3e/`. Stage 4 still needs to preserve these errors in catalogue rejections.

```powershell
cargo test --locked -p bevy_rwr_assets
cargo test --locked -p animatrwr --test package_commands
cargo test --locked -p rwr_catalog --features bevy
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo doc --locked -p bevy_rwr_assets --no-deps
```

All 46 focused tests passed (14 assets, seven CLI, 25 catalogue). Three installed-content tests remained ignored. Formatting, workspace checks, strict Clippy and crate documentation passed. The shared index buffer test helper compiled with Bevy’s result type. No GPU run was needed for these parser changes.

## Stage 4 — Catalogue errors

- [x] Separate discovery, [package selection](../../../crates/rwr_catalog/src/packages.rs) and compatibility errors. Distinguish missing and ambiguous selectors, retaining candidate keys and paths for disambiguation.
- [x] Preserve individual rejection causes in [catalogue checks](../../../crates/rwr_catalog/src/integration/compatibility.rs) and available asset load failures in [Bevy integration](../../../crates/rwr_catalog/src/integration.rs). Keep partial success, explicit library pairing and rejection counts intact.
- [x] Test standalone discovery without default features and the Bevy integration separately. Keep standalone errors independent of Bevy types.

### Stage 4 results · Based on `d1b60d0`

The [standalone errors](../../../crates/rwr_catalog/src/error.rs) distinguish filesystem discovery, selection and compatibility. Ambiguous package candidates retain their qualified keys, aliases and paths. A fixture changed after discovery now exposes the original missing voxel index or I/O error alongside its package and source-relative path.

The [Bevy integration](../../../crates/rwr_catalog/src/integration/error.rs) separates a failed catalogue or selection from individual model rejections. The synchronous pilot recovered both the malformed XML cause and voxel 0's original `x = 256` error. The asynchronous fixture published one valid model once and retained all four rejected candidates in order. The counts remained two failed, one wrong type and one incompatible. A broken library exposed the same Bevy error during readiness and consumption.

Viewer switching retains typed errors through the picker. Package commands and Photographrwr use their existing text reporting boundaries. Bumped `rwr_catalog` from 0.1.0 to 0.2.0 for the [public signature changes](../../../docs/workspace-migration.md#typed-catalogue-errors).

```powershell
cargo test --locked -p rwr_catalog --no-default-features
cargo test --locked -p rwr_catalog --features bevy
cargo test --locked -p rwr_catalog --features bevy --test catalog -- --ignored
cargo tree --locked -p rwr_catalog --no-default-features -e normal
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo test --workspace --locked
cargo clippy --locked -p rwr_catalog --no-default-features --all-targets -- -D warnings
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo doc --locked -p rwr_catalog --features bevy --no-deps
```

All checks passed. The standalone suite passed 21 tests with no Bevy dependency. The Bevy suite passed 28 tests. The workspace passed 273 tests, including the seven CLI tests, with 24 ignored. All three ignored catalogue tests passed separately against installed content. No interactive or GPU checks were run.

## Stage 5 — Animation plugin errors

- [x] Review [spawn resolution](../../../crates/bevy_voxel_anim/src/spawn.rs), pose and point allocation, configuration and capture. Separate pending assets from terminal failures and distinguish invalid inputs from exhausted capacity.
- [x] Give `VoxelSpawnFailed.reason` a typed error. Update HUD, Photographrwr and plugin callers together. Keep the existing entity and failure notification lifecycle. Test that an unsuccessful spawn leaves no render child.

### Stage 5 results · Based on `090c9be`

[`VoxelSpawnError`](../../../crates/bevy_voxel_anim/src/error.rs) distinguishes failed model and animation loads, empty models, missing clips, invalid bone indices and storage allocation failures. Both load variants retain Bevy's original `Arc<AssetLoadError>`. The [playback tests](../../../crates/bevy_voxel_anim/tests/playback.rs) verified pointer identity through both the variant and `Error::source()`, including when the other handle was still pending.

Reserved assets can still arrive on separate frames. A failed spawn retains its root, drops the pending component and creates no render child. Each invalid request triggered `Added<VoxelSpawnFailed>` once. A full pose table rejected a fourth character at a three-slot device limit and reused a released slot. An oversized model left the geometry cache and buffer collection empty.

Bumped `bevy_voxel_anim` from 0.2.0 to 0.3.0 for the public API changes. The [migration guide](../../../docs/workspace-migration.md#typed-animation-plugin-errors) covers matching the new errors and the changed return types for transport angles, camera bounds, snapshots and billboard dimensions. The HUD, CLI, F12 and Photographrwr use the existing text reporting paths. Stage 6 will review application error handling separately.

```powershell
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo check --locked -p bevy_voxel_anim --all-targets --all-features
cargo test --locked -p bevy_voxel_anim
cargo test --locked --workspace
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p rwr_catalog --no-default-features --all-targets --locked -- -D warnings
cargo doc --locked -p bevy_voxel_anim --no-deps
cargo run --locked -p bevy_voxel_anim --example playback
```

All checks passed. The plugin suite passed 60 tests with eight ignored. The workspace passed 274 tests, including HUD recovery and Photographrwr preparation, with 24 ignored. The windowless playback example printed 20 samples at 100 ms intervals. The optional compute and multi-draw paths compiled. No GPU or interactive checks were run.

## Stage 6 — Application reporting and hollowrwr trial

- [x] **Trial first in hollowrwr.** Replace boxed errors in [the command](../../../tools/hollowrwr/src/main.rs) and [export](../../../tools/hollowrwr/src/export.rs) with `anyhow::Result`. Use `with_context` for file operations. Print the cause chain once at the CLI boundary. Check malformed input, an existing destination and interrupted publication. Preserve no-overwrite behaviour and temporary file cleanup.
- [x] **Review animatrwr separately.** Keep typed decisions through [startup](../../../src/main.rs), [package switching](../../../src/plugins/viewer/switch.rs), character spawning and [Photographrwr shutdown](../../../src/plugins/photographrwr/shutdown.rs). Verify embedded fallback, preservation of the previous scene, batch continuation and the first reported fatal error.

### Stage 6 results · Based on `70b36b6`

Built the original `hollowrwr` and repeated the same cases with `anyhow` 1.0.105. The local fixtures in `target/thiserror/70b36b6/` use [shift.xml](../../../tools/hollowrwr/tests/fixtures/shift.xml) as `source.xml`, a mismatched closing tag in `broken.xml` and a pre-existing `occupied.xml`. All four errors returned exit code 1. Successful analysis kept the same stdout and exit code 0.

| Arguments | Original diagnostic | Trial |
| --- | --- | --- |
| `broken.xml --analyse` | XML mismatch after the filename | Adds `cannot parse model` and prints the mismatch once |
| `absent.xml --analyse` | OS error 2 | Adds `cannot read model` |
| `source.xml --output occupied.xml` | Destination already exists | Same message, original file unchanged |
| `source.xml --output missing/copy.xml` | OS error 3 and a temporary filename | Adds `cannot create temporary file` before the original cause |

The trial removed the boxed result alias and string conversion around export errors. File operations now identify the failing step and expose the original I/O error for downcasting. A simulated interrupted write, a competing writer and a failed validation left no temporary files, even while holding the error. All 20 tool tests and strict Clippy passed.

**Trade-off** — The default alternate formatter repeated the mismatched closing tag four times because XML wrappers already include their sources. The [terminal formatter](../../../tools/hollowrwr/src/main.rs) suppresses repeated trailing causes without changing the chain. The benefit is better context and source retention. The formatter and extra checks cost more lines than the conversion removed.

### Application review

- [Viewer startup](../../../src/main.rs) now handles discovery and package selection separately. An empty default installation can use the embedded character. Benchmarks, explicit package failures and invalid additional roots return the selection error. This removes the inference from a missing Bevy resource.
- [Package switching](../../../src/plugins/viewer/switch.rs) already keeps the previous scene and pairing until the candidate passes validation. Stage 4's typed rejection stays available when the UI language changes. No further switch changes were needed.
- [Capture preparation](../../../src/plugins/photographrwr/shutdown.rs) uses the workspace `thiserror` dependency for spawn, snapshot, bounds, billboard, save and timeout errors. The spawn reason can be cloned from the ECS component without removing it. The first failure survives later errors and a late readback. Existing text diagnostics remain where no recovery decision depends on a variant.
- [Catalogue export](../../../src/plugins/photographrwr/catalogue.rs) consumes a failed model's diagnostic once, counts failures for the summary and continues while the deadline allows. A timeout stops the batch. The summary no longer repeats the full list of failures on stderr.

### Stage 6 verification

| Check | Result |
| --- | --- |
| `cargo fmt --all --check` and `cargo check --workspace --all-targets --locked` | Passed |
| `cargo test --workspace --locked --quiet` | 277 passed, 24 ignored by default. Includes fallback, rejected switch, spawn recovery, first failure, batch deadline and late readback tests. |
| [Both strict Clippy checks](../../../README.md#rust-and-clippy-checks) | Passed for the workspace and standalone catalogue |
| `cargo tree --locked -i anyhow --workspace` | Only `hollowrwr` depends on `anyhow` |

Ran the ignored [headless recovery test](../../../src/main.rs) separately on an RTX 5070 Ti with Vulkan.

```powershell
cargo test --locked -p animatrwr --bin animatrwr photographrwr_catalogue_continues_after_a_failed_model -- --ignored --test-threads=1 --nocapture
```

The test verified red and blue pixels in the two 64 × 64 PNGs on either side of a missing model. No middle file was created. The run reported 2 saved, 1 failed and 0 unprocessed and returned the expected error exit. Photographrwr printed one failure line. Bevy's asset server also logged the missing path independently. Viewer checks used automated fixtures. Interactive `cargo dev` was left to the user.

### Would anyhow help animatrwr?

| Application path | Potential benefit | Trade-off |
| --- | --- | --- |
| Package CLI and one-shot export | Add file and operation context with little code and report a full chain at one exit point. | The application still owns output formatting and exit status. Printing context twice can obscure the cause. |
| Viewer and asynchronous loading | A common error type can carry unrelated causes across tasks. | Recovering by variant becomes less direct. Downcasts can hide which cases a caller needs to handle. |
| Bevy systems and capture | Convenient propagation within a fallible helper. | The host still needs to manage ECS state, cleanup, retries and `AppExit`. A generic error alone cannot express those decisions. |

**Checkpoint B** — Compare the tool’s before-and-after diagnostics and code. Record whether the trial improved context or removed boilerplate. Any proposal to use `anyhow` in a terminal-only part of `animatrwr` needs a separate decision.

## Stage 7 — Verification and documentation

- [x] Run formatting, locked workspace checks and tests, both catalogue feature configurations and [both Clippy checks](../../../README.md#rust-and-clippy-checks). Compare the representative failures against Stage 1, including source traversal and output without duplicate context.
- [x] Document public signature changes, matching examples, source ownership and presentation conventions. Record commands, revisions and limitations below.

### Stage 7 results · Based on `2966928`

The [migration guide](../../../docs/workspace-migration.md#migrate-to-typed-errors) lists the four version changes and shows how to handle a missing binding, invalid position and exhausted pose table. The multiple-root example now propagates `SelectionError` from `PackageRequest::configure`. Extracted all five Rust blocks from the guide and type-checked them as separate modules with `rustc --edition 2024 --crate-type lib --emit metadata -D warnings` using the workspace's checked dependencies. The examples compiled. This was a one-off check, outside Cargo's doctests.

Replayed `target/debug/animatrwr.exe --rwr-dir target/thiserror/90869f1/diagnostics --check-package --package game/pilot` against the original local fixture. Compared the summary, rejection lines and final error with the pre-migration output saved under `target/thiserror/3c31ee6/`. The [portable CLI test](../../../tests/package_commands.rs) recreates the package without those files.

| Stage 1 case | Final result |
| --- | --- |
| Package summary | Same stdout and exit code 1. Four candidates, one accepted, three rejected. Each file had one rejection line. |
| Missing binding | Same bone 0, voxel 9 and group 0. |
| Malformed XML | Same closing-tag mismatch, printed once. The catalogue retains the model and data errors down to the XML parser. |
| Bound coordinate | Same voxel 0, axis x, value 256 and range −256 to 255. Only the redundant `Model '<input>'` prefix disappeared. |
| Inconsistent keyframes | [Data validation](../../../crates/rwr_data/tests/validation.rs) checks clip 1, frame 0, two particles and one expected. |

Strengthened the [catalogue test](../../../crates/rwr_catalog/tests/packages/mod.rs) to follow `Error::source()` from the rejection through `VoxelModelError` and `rwr_data::Error` to `quick_xml::DeError`. The outer diagnostic must match the parser's text exactly. The same test recovers the bound coordinate as a `VoxelPositionError`. The CLI test now rejects extra rejection lines and the placeholder path.

```powershell
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p rwr_catalog --no-default-features --all-targets --locked -- -D warnings
cargo test --workspace --locked --quiet
cargo test -p rwr_catalog --no-default-features --locked --quiet
cargo test -p rwr_catalog --features bevy --locked --quiet
cargo test --locked -p rwr_catalog --features bevy --test catalog -- --ignored
cargo doc --workspace --no-deps --locked
```

All checks passed. The workspace suite passed 277 tests with 24 ignored by default. Separate catalogue runs passed 21 tests without default features and 28 with Bevy. All three installed-content tests passed when enabled separately. These runs overlap. Stage 7 changed tests and documentation only. It relied on [Stage 6's headless recovery check](#stage-6-verification) for GPU coverage and did not launch the interactive viewer.

**Checkpoint C** — Review diagnostic quality, recovery behaviour and downstream migration before starting Stage 8.

## Stage 8 — Localise viewer errors

The [character HUD](../../../src/plugins/viewer/ui/hud.rs) and [package picker](../../../src/plugins/viewer/ui/search.rs) already translate failure headings. Some reasons still come from English `Display` strings. Give users a translated explanation and a useful next action while retaining the original diagnostic for troubleshooting.

- [x] Trace missing clips, ambiguous package selections and incompatible models to the viewer surfaces that can report them. Identify which paths retain a typed cause and which carry only rejection counts. Keep the existing translated summary for batch rejections.
- [x] Match typed variants at the viewer boundary. Offer another clip for `VoxelSpawnError::ClipNotFound`, a qualified package key for `SelectionError::AmbiguousPackage` and a compatible animation library for a particle-count mismatch. Show actual and required counts only when available. Preserve model names, clip names and package keys verbatim.
- [x] Follow the [Fluent editing guide](../../../docs/viewer-development.md#add-messages-or-a-language). Update `en-GB`, `en-XA` and typed callers together. Retain the failure so changing language refreshes the visible message without retrying the operation. Provide a translated fallback for unknown variants and keep English technical details in logs. Avoid logging again on redraw or language change.
- [x] Test both locales, fallback handling, language changes during a failure and recovery after a new selection. Verify that a failed switch preserves the previous scene. Run the localisation, HUD, search and package CLI tests. Leave interactive `cargo dev` review to the user.

### Stage 8 results · Based on `56586f1`

- The [HUD](../../../src/plugins/viewer/ui/hud.rs) keeps the model name on its own row. A wrapping message explains an empty model or missing clip. Failed spawns have no player, so the [picker](../../../src/plugins/viewer/ui/search.rs) can now retry the same catalogue model when the user confirms a replacement clip. Changing language alone never triggers that retry.
- An ambiguous package suggests a unique qualified key when one exists. If multiple directories share the key, the picker suggests checking the asset roots. The fixture exercises both cases directly because interactive rows usually start with qualified keys.
- [Switching](../../../src/plugins/viewer/switch.rs) retains the name and both particle counts for a single incompatible model. Mixed or multiple rejections keep the translated totals. A failed switch leaves the active character and library intact.
- The [English](../../../assets/localizations/translations/en-GB/hud.ftl) and [expanded](../../../assets/localizations/translations/en-XA/hud.ftl) messages use the existing typed failures. Unmapped spawn and switch errors refer users to the log. The existing spawn and switch systems own the English diagnostics. Formatting and refreshing the UI do not log again.

### Stage 8 verification

```powershell
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p rwr_catalog --no-default-features --all-targets --locked -- -D warnings
cargo test --locked -p animatrwr --lib --quiet -- i18n ui::hud ui::search hud_reports_a_failed_selection missing_clip_translates
cargo test --locked -p animatrwr --lib installed_switch_cycles -- --ignored
cargo test --locked -p animatrwr --test package_commands --quiet
cargo test --workspace --locked --quiet
cargo build --locked --release -p animatrwr --bin animatrwr
.\target\release\animatrwr.exe --language en-XA --help
```

The focused suite passed 30 tests. Its ignored installed-content test passed separately across ten switching cycles. All seven package CLI tests passed. The overlapping workspace run passed 281 tests with 24 ignored by default. Formatting, compilation, both strict Clippy checks and the release build passed. The release binary rejected `en-XA` with exit code 2 and listed only `en-GB`, as expected.

Automated viewer tests verified live translation, fallback messages, recovery by selecting a clip or model, and preservation of the previous character and library on a rejected switch. They do not establish visual fit. No renderer or headless code changed.

**Checkpoint D — Viewer review.** Confirm that the translated messages fit, identify the problem and suggest an action. Keep Fluent confined to the application. Library diagnostics, terminal and CSV output, exit codes and headless behaviour stay unchanged.

```powershell
cargo dev -- --asset-root review=target/thiserror/checkpoint-d --window-size 800x600 --language en-XA
```

Open **F → Packages** and try `review/single`, then `review/batch`. The first should show `Agent_Xmas`, 15 particles and 2 required. The second should report two incompatible models. The previous character should remain visible. Choose `review/good` to recover. Check English at normal size too.

The local review packages are ignored. Each uses a copy of the [embedded character](../../../src/assets/soldier_agent_female_xmas.model) named `models/Agent_Xmas.xml`. The batch adds `Second_Agent.xml`. Each `models/soldier_animations.xml` contains the two-particle [pilot library](../../../tests/package_commands.rs) except `good`, which uses the [embedded animation](../../../src/assets/soldier.animations). Verified the expected failures and successful recovery pairing with `--check-package`.

### Checkpoint D follow-up · Based on `d604028`

The picker briefly disappeared on a failed switch. The bottom-left line showed loading progress, and the error replaced the picker title when it returned. The user could not see the failure.

- [x] Keep the picker visible during loading. Preserve the filter and selected row on rejection. Delay the progress line by 250 ms to avoid a flash on quick switches.
- [x] Show the translated error and recovery advice in the [shared popup](../../../src/plugins/viewer/ui/tools/popup.rs) above the picker for 5 s, then fade over 250 ms. A retry restarts the timer. A language change updates the message without restarting it.
- [x] Centre the popup at 20% of the viewport height for all notices and control help. Keep the 1.5 s capture and 3 s help durations.
- [x] Review the picker and shared popup changes with the user. Checkpoint D signed off at `91027f6`.

`cargo test --locked -p animatrwr --lib --quiet` passed 130 tests with five ignored. The picker tests now run failures through the real popup systems and check visibility, timing, retries and both locales. `cargo fmt --all --check` and `cargo clippy --locked -p animatrwr --all-targets -- -D warnings` passed.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Data pilot | [Stage 2 results](#stage-2-results--based-on-3c31ee6) · 40 tests passed · CLI diagnostics unchanged | Keep the derived enum and preserve the immediate XML source. |
| B · Application reporting | [Stage 6 results](#stage-6-results--based-on-70b36b6) · [Verification](#stage-6-verification) | Keep `anyhow` in `hollowrwr` only. Retain typed failures for viewer and capture recovery. |
| C · Core error verification | `56586f1` · [Stage 7 results](#stage-7-results--based-on-2966928) · Workspace, catalogue, CLI and migration examples passed | User approved diagnostic quality, recovery behaviour and downstream migration. |
| D · Viewer localisation | `91027f6` · [Stage 8 results](#stage-8-results--based-on-56586f1) · [Popup follow-up](#checkpoint-d-follow-up--based-on-d604028) | User signed off after the picker stayed open during loading and errors moved to the shared popup. |
