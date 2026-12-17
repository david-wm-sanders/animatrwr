# animatrwr — Make Fluent messages easier to find and edit

**Status** — Complete · Checkpoint B signed off · Archived · Baseline `c928587`

An editor looking for “Orbit left” should be able to open the controls file, find the camera section and see the related actions together. Someone reading `msg_camera_orbit_left()` in Rust should be able to find the same message by searching for `camera-orbit-left`.

Keep the three existing modules and all displayed text. Change how messages are named, grouped and explained. Preserve the viewer, LAB BENCH, embedded translations, language selection and keyboard shortcuts.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Inventory and naming map](#stage-1--inventory-and-naming-map) | Complete |
| 2 | [Camera pilot](#stage-2--camera-pilot) | Complete · Checkpoint A |
| 3 | [Remaining messages](#stage-3--remaining-messages) | Complete |
| 4 | [Editing guide and verification](#stage-4--editing-guide-and-verification) | Complete · Checkpoint B |

## What an editor would see

Proposed extract from [English controls](../../../assets/localizations/translations/en-GB/controls.ftl). Keep the short labels as they appear in the viewer. Use the comments to explain where they appear.

```ftl
### Viewer controls, button labels and keyboard help.

## Camera — Single view
## Orbit moves the camera around the selected character.

camera-orbit-left = Orbit left
camera-orbit-right = Orbit right
camera-orbit-up = Orbit up
camera-orbit-down = Orbit down
camera-zoom-in = Zoom in
camera-zoom-out = Zoom out

# The wheel binding is displayed separately in the help panel.
camera-wheel-zoom = Zoom in / out

## Camera — LAB BENCH
## The camera moves freely through the grid.

camera-strafe-left = Strafe left
camera-strafe-right = Strafe right
camera-move-forward = Move forward
camera-move-backward = Move backward
camera-move-up = Move up
camera-move-down = Move down
camera-wheel-speed = Change movement speed
```

The two wheel messages are a useful test of the design. A translator can see why the same input has two different descriptions. In [keyboard help](../../../src/plugins/viewer/ui/tools/menu.rs), the generated calls would become `c.msg_camera_wheel_zoom()` and `c.msg_camera_wheel_speed()`.

## Editing conventions

| Element | Convention |
| --- | --- |
| File | One `###` line saying what the file covers. Keep `controls.ftl`, `hud.ftl` and `picker.ftl` as the generated module boundaries. |
| Section | Start with `##` and a short heading. Leave a blank line between groups and after the heading. Use a second `##` line when the whole group needs context. |
| Message | Use lowercase kebab-case. Lead with the feature or object, then the action or meaning. Add a role such as `-title`, `-hint`, `-badge` or `-failed` where it distinguishes uses. |
| Order | Follow the UI and the task. Put opposite directions, previous/next, play/pause/replay and success/failure messages together. Avoid padding keys to align equals signs. |
| Translator note | Use `#` immediately above the message for constraints, hidden context or an ambiguous word. Skip comments that just repeat the label. |
| Arguments | In `en-GB`, keep each `# $name (Type)` line attached to its message, after any prose note, with no intervening blank line. Preserve names, types and order. |
| Locales | Mirror IDs, section boundaries and message order in `en-XA`. Keep headings readable and retain the expanded pseudo-localised values. Keep type declarations in English only. |

Prefer a short, specific name. `camera-orbit-left` is enough to identify the action. Adding `controls-`, a widget location or the current key binding would make the ID harder to read and less stable. Keep existing names such as `language-name` when they already explain the meaning. A section heading provides context without forcing another prefix onto every ID.

### Keep argument comments useful

These examples from [the HUD](../../../assets/localizations/translations/en-GB/hud.ftl) both use `$count`. The translator needs to know which value can select a plural.

```ftl
## LAB BENCH — Model total

# Counts every spawned character in the grid, including off-screen characters.
# $count (Number)
grid-model-count = { $count ->
    [one] LAB BENCH ({ $count } model)
   *[other] LAB BENCH ({ $count } models)
    }

## Performance — Bottom left

# The viewer has already formatted the voxel total with digit separators.
# $count (String)
voxel-count = Voxels: { $count } gpu
```

## Stage 1 — Inventory and naming map

The [configuration](../../../assets/localizations/localization.toml) uses British English as the source and default. [build.rs](../../../build.rs) generates typed Rust accessors and [i18n.rs](../../../src/plugins/viewer/i18n.rs) embeds the translations. A message rename therefore includes its Rust callers in the same change.

| Module | Messages per locale | English argument declarations | Main consumers |
| --- | ---: | ---: | --- |
| [controls.ftl](../../../assets/localizations/translations/en-GB/controls.ftl) | 85 | 4 | [Control presentation](../../../src/plugins/viewer/ui/tools/presentation.rs), [tool layout](../../../src/plugins/viewer/ui/tools/layout.rs) and help |
| [hud.ftl](../../../assets/localizations/translations/en-GB/hud.ftl) | 36 | 20 | [HUD](../../../src/plugins/viewer/ui/hud.rs), [package switching](../../../src/plugins/viewer/switch.rs) and [notifications](../../../src/plugins/viewer/ui/tools/popup.rs) |
| [picker.ftl](../../../assets/localizations/translations/en-GB/picker.ftl) | 27 | 3 | [Search dialog](../../../src/plugins/viewer/ui/search.rs) and [package rows](../../../src/plugins/viewer/ui/search/packages.rs) |
| **Total** | **148** | **27** | Two locales, six files |

- [x] Record a temporary [map of module, old ID, proposed ID, section and usage](../ref/plan_00022_fluent_map.md). Include unchanged IDs. Check for duplicate destinations and generated Rust name collisions within each module.
- [x] Capture each locale's original message patterns, variables, selectors and default branches for comparison after renaming. Preserve multiline expressions, spacing, punctuation, accents and shortcut text.
- [x] Trace ambiguous IDs through the UI, including `Localized` closures, tests and string-based fixtures. Retain messages without identified callers for this migration.
- [x] Review these examples before applying the mapping. Always qualify a rename by module. Two IDs currently occur in more than one module.

| Module | Current ID | Proposed ID | Meaning |
| --- | --- | --- | --- |
| Controls | `orbit-left` | `camera-orbit-left` | Single-view camera action |
| Controls | `fast` / `faster` | `camera-move-faster` / `camera-increase-speed` | Temporary movement modifier versus a speed adjustment |
| Controls | `previous` | `playback-previous-clip` | Select the preceding animation |
| Picker | `previous` | `library-previous-choice-badge` | Mark a previously chosen animation library |
| Controls | `find-clip` | `search-open-clip-picker` | Action that opens search in LAB BENCH |
| Picker | `find-clip` | `clip-search-title` | Title inside the open dialog |
| Controls | `photo` / `ready` | `photo-save` / `photo-ready` | F12 action and availability |
| HUD | `saved` / `photo-pixels` | `photo-saved` / `photo-missing-pixels` | Capture result and specific failure |
| HUD | `files` | `package-loading-progress` | Package name and ready/total file counts |
| HUD | `playing` | `benchmark-phase-playing` | Timed benchmark phase |
| Picker | `models` / `model` | `tab-models-and-clips` / `result-model-label` | Tab caption versus result type |
| Picker | `only` | `library-animations-only` | Package provides animations only |

**Acceptance** — Every source message has one destination within its existing module. No merges, deletions or wording changes are bundled into the rename.

### Stage 1 results · `cfc1969`

The six files still match `c928587`. The [complete naming map](../ref/plan_00022_fluent_map.md) proposes **139 renames and nine unchanged IDs**. Applying the map in memory and reversing it recovered all 296 locale-specific message patterns, including their whitespace, variables and branches. There were no duplicate destinations or collisions after converting kebab-case IDs to `msg_snake_case`. Both existing debug code generation outputs matched all 148 original accessor names and their argument types.

| Module | Rename | Keep | Unchanged IDs |
| --- | ---: | ---: | --- |
| [Controls](../ref/plan_00022_fluent_map.md#controls) | 81 | 4 | `rotation-title`, `language-name`, `quit-yes`, `quit-no` |
| [HUD](../ref/plan_00022_fluent_map.md#hud) | 31 | 5 | `package-label`, `model-label`, `clip-label`, `voxel-count`, `photo-failed` |
| [Picker](../ref/plan_00022_fluent_map.md#picker) | 27 | 0 | — |

**Callers.** The Rust inventory found 192 accessor references in 12 files, covering 145 module-qualified messages. Keep `hide`, `search-hint` and `control-hint` in both locales. All three have generated methods but no direct source references. The current visibility toggle uses `show-hud`.

- The [control titles](../../../src/plugins/viewer/ui/tools/presentation.rs) use `previous` for clip navigation and `find-clip` for opening search. The [help test](../../../src/plugins/viewer/ui/tools/tests.rs) also calls `msg_previous()`. In the picker, `previous` marks the remembered library for a pending package and `find-clip` titles the LAB BENCH dialog.
- Include the `Localized` closures in [tool layout](../../../src/plugins/viewer/ui/tools/layout.rs), [button badges](../../../src/plugins/viewer/ui/tools.rs) and [package rows](../../../src/plugins/viewer/ui/search/packages.rs). Keep `language-name` aligned with `native_name`.
- The [negative test](../../../src/plugins/viewer/i18n/contracts.rs) searches for `saved =`. That substring also matches `photo-saved =` and would leave the old prefix behind. Mutate the complete ID at the start of a line. Keep the separate `{ $shortcut }` variable mutation intact.

**Comparison baseline.** Local snapshots in `experiments/fluent-readability/c928587/` contain `baseline.json` (patterns, argument declarations, selectors, branches, defaults, generated signatures and source hashes), `usage.json` (file and line references) and `map.json` (proposed destinations). The directory is ignored. On another checkout recover the original values with `git show c928587:assets/localizations/translations/<locale>/<module>.ftl` and use the linked map. The English contract has 23 String and four Number declarations. The two selectors in each locale are `grid-models` on `$count` and `skipped` on `$total`, both with `[one]` and default `*[other]`.

**Pilot scope.** Start with the [three camera groups](../ref/plan_00022_fluent_map.md#camera--shared) only. They contain two shared messages, nine single-view messages and 15 LAB BENCH messages. The other 122 IDs stay in place until Checkpoint A. No FTL or Rust files changed during the inventory.

## Stage 2 — Camera pilot

- [x] Start with the shared Camera heading and wheel input label, then the two view-specific sections above. Include drag, look, snap, reverse snap and speed controls.
- [x] Add the same sections in [expanded controls](../../../assets/localizations/translations/en-XA/controls.ftl). Update both locales, generated method callers and their tests together. Leave generated Rust files untouched.
- [x] Confirm that file, section and message comments work with the pinned code generator. Run the localisation and tool tests below. Compare the migrated message patterns to Stage 1.
- [x] Open help in both views. Check orbit versus strafe, wheel zoom versus movement speed, and the distinction between holding Shift and adjusting speed.

### Stage 2 results · Based on `abd3104`

Both [English](../../../assets/localizations/translations/en-GB/controls.ftl#L67) and [expanded controls](../../../assets/localizations/translations/en-XA/controls.ftl#L63) now group 26 camera messages under Shared, Single view and LAB BENCH. Search for `camera-wheel-` to find the input label and both actions. The other 122 IDs retain their original names. Comparing all six files with `c928587` confirmed that all 296 message patterns and 27 type declarations are unchanged. All 148 generated signatures match the Stage 1 snapshot after mapping the names.

The [camera help test](../../../src/plugins/viewer/ui/tools/tests.rs#L511) opens the dialog through its button, switches views with X and checks the displayed text in both locales. It verifies that A, RMB, Shift and the wheel each show only the action for the active view. This exercises the Bevy UI without a window. Visual layout review remains in Stage 4.

Formatting, `cargo check --locked -p animatrwr`, strict Clippy for the application library and tests, six localisation tests and 19 tool tests passed.

**Checkpoint A — Read the files together.** Can an editor locate the right wheel label without opening Rust? Are the IDs comfortable to read in both Fluent and Rust? Agree on prefix length and comment density before migrating the rest.

## Stage 3 — Remaining messages

Migrate controls, HUD and picker together in one batch. Use the [message map](../ref/plan_00022_fluent_map.md) to order both locales. Preserve the camera pilot and the nine stable IDs.

- [x] Have Python read the current FTL keys, match them to the map within each module and derive both Rust names with `"msg_" + key.replace("-", "_")`. Call ripgrep once to locate Rust callers across the workspace, including tests and closures. Preview whole-token replacements and resolve `msg_previous` and `msg_find_clip` by the caller's module.
- [x] Apply the six FTL files and all matching Rust edits together. Replace each original token once and let the build regenerate the typed accessors.

- [x] **Controls** — Group selection and playback, camera, display and bone rotation, photography, window and view switching, language selection, keyboard help, shared button states and quit confirmation. Keep the action, status and help for a control adjacent where practical.
- [x] **HUD** — Group character selection, performance, package loading and rejection counts, LAB BENCH totals, benchmark presets and phases, then photograph results. Keep errors next to the operation that produces them.
- [x] **Picker** — Group tabs and navigation, dialog titles, search field hints, result types and empty states, package columns, origins, library availability and selection badges.
- [x] Update [contract tests](../../../src/plugins/viewer/i18n/contracts.rs) in the same batch. Replace the literal `saved =` mutation with an exact match for the new ID and assert that the fixture was actually changed. Preserve coverage for unknown variables and malformed syntax.
- [x] Compare the combined migration against Stage 1 by module and ID. Require one-to-one parity for all 148 messages in each locale, including the English argument declarations and generated signatures. Check for stale callers and run the localisation, tools, search and HUD tests.

**Acceptance** — Both catalogues load, all typed callers compile and each message still produces its original output for the same inputs. Shared English wording can retain distinct IDs where the contexts differ.

### Stage 3 results · Based on `543961a`

The combined batch renamed **113 IDs** in both locales (55 controls, 31 HUD and 27 picker). Python called ripgrep to locate the Rust callers and updated 144 references across 12 files. Five uses of `msg_previous` and `msg_find_clip` needed the controls or picker context. The three messages without direct callers remain in the final controls section.

- Both catalogues match the Stage 1 baseline for all 296 message patterns and 27 argument declarations, including plural branches, spacing and shortcut text. All 148 generated signatures match after allowing for renamed methods, line wrapping and trailing commas.
- The final scan found 202 accessor references and no stale names. The negative contract test changes the complete `photo-saved` ID at a line boundary and checks that each invalid fixture differs from the source.
- `cargo test --locked --lib` passed 124 tests with five ignored. Formatting, `cargo check --locked -p animatrwr` and strict Clippy for the application library and tests passed. Stage 4 covers the editing guide and live viewer checks.

## Stage 4 — Editing guide and verification

- [x] Add a short example to the [viewer development guide](../../../docs/viewer-development.md#add-messages-or-a-language). Explain how to locate a group, translate a value, add a message and rename an ID safely. Update examples such as `grid-models` and document that IDs should stay stable after migration.
- [x] Run the checks below. Exercise zero, one and several models, formatted voxel totals, file progress, rotation ranges, keyboard shortcuts and the native language name.
- [x] Close the interactive review with the user's Checkpoint B sign-off. The review scope covered English at normal size and expanded text at 800×600 across both views, the three search tabs, dialogs, tooltips, disabled controls and F12 notices.
- [x] Record the revision, automated results and existing user feedback below. Keep terminal messages, CLI flags, input behaviour, display layout and release language availability unchanged.

```powershell
cargo fmt --all --check
cargo check --locked -p animatrwr
cargo test --locked --lib i18n
cargo test --locked --lib ui::tools
cargo test --locked --lib ui::search
cargo test --locked --lib ui::hud
cargo dev --locked -- --window-size 800x600 --language en-XA
```

### Stage 4 results · Based on `cc9701d`

- Compared each file with `git show c928587:assets/localizations/translations/<locale>/<module>.ftl` using the [module-qualified map](../ref/plan_00022_fluent_map.md). All 296 message patterns and 27 English argument declarations match. Both locales use the same ID order within each module.
- The four focused suites passed 44 tests across localisation (6), tools (19), search (17) and HUD (2). The normally ignored picker test passed separately with `cargo test --locked --lib ui::search::picker_tests::installed_switch_cycles -- --ignored --nocapture`. It completed ten cycles through vanilla.winter, ww2_base and vanilla.
- Strengthened the [catalogue contract](../../../src/plugins/viewer/i18n/contracts.rs) to check the package name, `3/17` progress and `145°–171°` range in both locales. Existing checks cover zero, one and several models, `562,442` voxels, shortcuts and native language names.
- Formatting, the application check and [both strict Clippy checks](../../../README.md#rust-and-clippy-checks) passed. After strengthening the assertions, `cargo test --locked --lib` passed 124 tests with five ignored by default, including the picker test run separately. The other four installed-content and GPU tests were outside this pass.
- `cargo test --locked --bin animatrwr language_is_for_interactive_and_timed_viewers_only` and `cargo build --release --locked --bin animatrwr` passed. Running the release binary with `--language en-GB --help` exited successfully. With `--language en-XA --help` it exited with code 2 and listed only `en-GB`.

**Visual review.** The user reported `cargo dev` working at `e5f9249`. The application source and translations were unchanged from that revision through `cc9701d`. Windowless tests switched languages while paused, preserved picker state and retranslated capture notices without restarting the fade. The user signed off Checkpoint B at `1390d8b` on 17 December 2026.

**Checkpoint B — Sign-off.** An editor can find a control, distinguish it from a status or dialog title and change a translation using the comments alone. Both locales retain the same content and behaviour.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Camera pilot | `543961a` · 26 IDs migrated · 25 tests passed | Carry the pilot conventions forward and migrate the remaining modules together. |
| B · Catalogue and editing guide | [Automated results](#stage-4-results--based-on-cc9701d) · User smoke check at `e5f9249` | User signed off at `1390d8b` · All four stages complete. |
