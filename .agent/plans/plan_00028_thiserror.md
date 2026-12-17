# animatrwr — Adopt thiserror across the workspace libraries

**Status** — Approach agreed · Stage 1 next · No implementation started

Can callers distinguish a missing package from a malformed model without parsing an English error message? Adopt `thiserror` across `rwr_data`, `rwr_catalog`, `bevy_rwr_assets` and `bevy_voxel_anim`. Give each crate ownership of the failures it can explain.

Use `thiserror` for typed library errors first. Then trial `anyhow` in the standalone `hollowrwr` tool. Keep `animatrwr` free of a direct `anyhow` dependency. Revisit that choice only if the trial identifies a concrete benefit for a specific application path.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Dependency and diagnostic conventions](#stage-1--dependency-and-diagnostic-conventions) | Next |
| 2 | [rwr_data pilot](#stage-2--rwr_data-pilot) | Pending · A |
| 3 | [Bevy asset errors](#stage-3--bevy-asset-errors) | Pending |
| 4 | [Catalogue errors](#stage-4--catalogue-errors) | Pending |
| 5 | [Animation plugin errors](#stage-5--animation-plugin-errors) | Pending |
| 6 | [Application reporting and hollowrwr trial](#stage-6--application-reporting-and-hollowrwr-trial) | Pending · B |
| 7 | [Verification and documentation](#stage-7--verification-and-documentation) | Pending · C |

## Agreed conventions

- Define specialised errors by responsibility. Add variants when a caller can distinguish failures, recover differently or report useful context. Keep the existing unified `rwr_data::Error` for the pilot. Simple helpers may return an existing error directly.
- Preserve causes with `#[from]` for unambiguous conversions and `#[source]` when attaching context. Keep indices, coordinates, paths and package keys as data. Format at the point of presentation where practical. Give each detail one owner so a printed chain explains the failure once.
- Keep library diagnostics in English and independent of Fluent. Preserve useful wording, exit codes, stdout and CSV formats. Keep existing viewer translations working throughout.
- Public signature changes are approved. Migrate workspace callers and tests in the same stage as each change. Use `#[non_exhaustive]` on public enums likely to grow and document how downstream callers should handle unknown variants. Review affected package versions and the lockfile before implementation commits.

## Stage 1 — Dependency and diagnostic conventions

- [ ] Declare `thiserror = "2"` in [workspace dependencies](../../Cargo.toml). Opt in each library as it migrates. Record current public error types and representative diagnostics before changing them.
- [ ] Trace a malformed model and an out-of-range **bound** voxel through [asset conversion](../../crates/bevy_rwr_assets/src/model.rs) and [package checks](../../crates/rwr_catalog/src/integration/compatibility.rs). Capture where formatting currently discards a cause.
- [ ] Define assertions for both the typed cause and the final message. For example, a package rejection should identify the package and file, the model error should identify the voxel index and `VoxelPositionError` should retain the offending axis and value.

## Stage 2 — rwr_data pilot

- [ ] Derive `thiserror::Error` for the [existing enum](../../crates/rwr_data/src/error.rs). Preserve its variants, zero-based indices and the underlying `quick_xml::DeError` returned by `Error::source()`.
- [ ] Compare malformed XML, invalid bindings and inconsistent keyframes with Stage 1. Check that validation failures remain matchable and messages retain their useful details.

**Checkpoint A** — Review the derived enum, source chain and diagnostic output before migrating the Bevy libraries.

## Stage 3 — Bevy asset errors

- [ ] Separate file reads and UTF-8 decoding from XML validation and model conversion in the [loaders](../../crates/bevy_rwr_assets/src/loaders.rs). Preserve genuine I/O errors and retain the typed cause of invalid data.
- [ ] Derive the [coordinate error](../../crates/bevy_rwr_assets/src/position.rs) and attach it to the failing voxel. Update parser callers and tests that currently expect `io::ErrorKind::InvalidData`. Verify direct parsing and Bevy loading.

## Stage 4 — Catalogue errors

- [ ] Separate discovery, [package selection](../../crates/rwr_catalog/src/packages.rs) and compatibility errors. Distinguish missing and ambiguous selectors, retaining candidate keys and paths for disambiguation.
- [ ] Preserve individual rejection causes in [catalogue checks](../../crates/rwr_catalog/src/integration/compatibility.rs) and available asset load failures in [Bevy integration](../../crates/rwr_catalog/src/integration.rs). Keep partial success, explicit library pairing and rejection counts intact.
- [ ] Test standalone discovery without default features and the Bevy integration separately. Keep standalone errors independent of Bevy types.

## Stage 5 — Animation plugin errors

- [ ] Review [spawn resolution](../../crates/bevy_voxel_anim/src/spawn.rs), pose and point allocation, configuration and capture. Separate pending assets from terminal failures and distinguish invalid inputs from exhausted capacity.
- [ ] Give `VoxelSpawnFailed.reason` a typed error. Update HUD, Photographrwr and plugin callers together. Keep the existing entity and failure notification lifecycle. Test that an unsuccessful spawn leaves no render child.

## Stage 6 — Application reporting and hollowrwr trial

- [ ] **Trial first in hollowrwr.** Replace boxed errors in [the command](../../tools/hollowrwr/src/main.rs) and [export](../../tools/hollowrwr/src/export.rs) with `anyhow::Result`. Use `with_context` for file operations. Print the cause chain once at the CLI boundary. Check malformed input, an existing destination and interrupted publication. Preserve no-overwrite behaviour and temporary file cleanup.
- [ ] **Review animatrwr separately.** Keep typed decisions through [startup](../../src/main.rs), [package switching](../../src/plugins/viewer/switch.rs), character spawning and [Photographrwr shutdown](../../src/plugins/photographrwr/shutdown.rs). Verify embedded fallback, preservation of the previous scene, batch continuation and the first reported fatal error.

### Would anyhow help animatrwr?

| Application path | Potential benefit | Trade-off |
| --- | --- | --- |
| Package CLI and one-shot export | Add file and operation context with little code and report a full chain at one exit point. | The application still owns output formatting and exit status. Printing context twice can obscure the cause. |
| Viewer and asynchronous loading | A common error type can carry unrelated causes across tasks. | Recovering by variant becomes less direct. Downcasts can hide which cases a caller needs to handle. |
| Bevy systems and capture | Convenient propagation within a fallible helper. | The host still needs to manage ECS state, cleanup, retries and `AppExit`. A generic error alone cannot express those decisions. |

**Checkpoint B** — Compare the tool’s before-and-after diagnostics and code. Record whether the trial improved context or removed boilerplate. Any proposal to use `anyhow` in a terminal-only part of `animatrwr` needs a separate decision.

## Stage 7 — Verification and documentation

- [ ] Run formatting, locked workspace checks and tests, both catalogue feature configurations and [both Clippy checks](../../README.md#rust-and-clippy-checks). Compare the representative failures against Stage 1, including source traversal and output without duplicate context.
- [ ] Document public signature changes, matching examples, source ownership and presentation conventions. Record commands, revisions and limitations below.

**Checkpoint C** — Review diagnostic quality, recovery behaviour and downstream migration before sign-off.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Data pilot | | |
| B · Application reporting | | |
| C · Final verification | | |

## Future work

Localise common actionable failures in the viewer by mapping typed variants to Fluent messages at the UI boundary. Start with missing clips, ambiguous packages and incompatible models. Retain English technical details in logs and provide a fallback for unfamiliar variants. Defer new translations and locale changes until that work begins.
