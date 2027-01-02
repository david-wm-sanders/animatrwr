# animatrwr — Viewer settings and in-app tuning

**Status** — Complete · Checkpoint D approved 28 December 2026 · Archived · [Stage 5 results](#stage-5-evidence--based-on-a77dfbb)

Ship a working viewer with embedded defaults and one human-editable TOML file. **Preserve explanatory comments and users’ own notes.** Save sparse overrides and keep a fresh installation free of settings files until the first deliberate change.

## Progress

| Stage | Deliverable | Review |
| --- | --- | --- |
| [1](#stage-1--compare-options-and-agree-on-scope) | Investigate native loading and comment-preserving saves (B → C) | Complete · A approved |
| [2](#stage-2--embed-defaults-and-resolve-startup) | Typed settings and read-only startup | Complete |
| [3](#stage-3--save-settings-and-preserve-comments) | Safe writes, reset and recovery | Complete · [B approved](#checkpoint-b-evidence) |
| [4](#stage-4--add-the-settings-menu) | Localised controls and live preview | Complete · [C approved](#checkpoint-c-evidence) |
| [4.5](#stage-45--extend-viewer-preferences) | Five settings tabs and remembered toolbar choices | Complete · Approved |
| [5](#stage-5--verify-and-document) | Upgrade, isolation and deployment checks | Complete · D approved |

## Recommended behaviour

**First launch.** Load an embedded `settings.default.toml` using `include_str!`. An absent user file is normal. Reading settings, launching with flags or quitting without edits creates nothing.

**Agreed save policy from [4.5B.5](#45b5--remember-toolbar-choices).** The earlier checkpoints record the original Apply-only pilot. Keep its sparse writer and conflict protection. Use the action that made a change to decide whether to save it.

| Source | What persists | When |
| --- | --- | --- |
| Settings dialog | Deliberate edits and resets across Display, Camera, Interface, Playback and Appearance | Apply only. Cancel and exit discard unconfirmed edits. |
| Globe picker | System or a specifically chosen language | Queue after successful activation. |
| Viewer controls | Bone colours (C) and skeleton overlay (G), shared by both views | Queue on a deliberate key or button toggle. |
| Other runtime state | Nothing automatically | Review further candidates individually. CLI choices, device fallbacks and previews stay temporary. |

**First save under Option C.** If the user disables VSync and changes the near-camera fade range, the proposed `%LOCALAPPDATA%\animatrwr\settings.toml` could look like this.

```toml
# Commented values are examples from when this file was created.
# Uncomment a setting to override it. Comment it out to follow future defaults.
schema_version = 1

[display]
# Synchronise rendering with the monitor refresh rate.
vsync = false

[camera]
# Fade characters as the camera approaches.
# near_camera_fade = false

# Distances in world units at which a character is hidden and fully opaque.
fade_range = [16.0, 30.0]

[interface]
# Use "system" to detect the operating system language.
# language = "system"
```

Only the schema version is metadata. `fade_range` is one pair of distances in world units, hidden then opaque. Storing the range does not enable the effect or select a renderer. The [current shared range](plan_00039_compute_camera_fade.md#shared-1530-unit-range) is 15–30. Other preferences keep following the shipped defaults.

**Next launch.** Load the embedded defaults, overlay validated saved values, then apply explicit command-line choices for this session. Under C, inactive settings follow future defaults. Under B, a complete file pins saved values until reset. New keys inherit embedded defaults in both cases.

```mermaid
flowchart TD
    C[Parse command and explicit flags] --> V{Interactive viewer?}
    V -->|No| I[Keep existing command behaviour]
    V -->|Yes| D[Embedded defaults]
    D --> P[Overlay valid saved preferences if present]
    P --> S[Apply explicit session overrides]
    S --> R[Resolve supported settings for this device]
    R --> U[Viewer and interactive LAB BENCH]
    P --> M[Settings draft]
    M -->|Preview| U
    M -->|Cancel| T[Restore pre-dialog session]
    M -->|Apply| W[Validate and update TOML while preserving comments]
    U -->|Globe succeeds or user toggles C or G| Q[Pending toolbar edits]
    Q -->|Idle for 1 s or normal exit| W
    Q -->|Include on Apply| W
    W -->|Success| P
    W -->|Failure| E[Report failure and protect existing file]
```

Keep **saved intent** separate from **active values**. If a user saved High, starts with `--graphics medium` and changes only VSync, High remains saved. If a device falls back to Low, never save that fallback over High. Show why a setting differs from its active value.

## Stage 1 — Compare options and agree on scope

Investigate **B first, then C** in disposable directories. Compare both against the same edits. [Bevy 0.20.1’s native writer](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_settings/src/lib.rs) builds a fresh TOML table from resources. Use it as a control only. Keep one writer for the user file and avoid a Bevy fork.

### B · Native Bevy loading and a custom writer

- [x] Enable `bevy_settings` in the prototype. Register [`SettingsGroup` resources](https://docs.rs/bevy/0.20.1/bevy/settings/struct.SettingsPlugin.html) with defaults derived from the embedded TOML. Check that `SettingsPlugin` can load a partial file before window and renderer setup without creating files on first launch.
- [x] Verify that tests can isolate the settings path and that malformed or newer files can be diagnosed and protected. Check how to handle `schema_version` outside the resource groups. If native loading prevents these guarantees, compare a small Serde loader feeding the same Bevy resources.
- [x] On first Apply, start from the commented embedded document. On later saves, edit the existing file with [`toml_edit`](https://docs.rs/toml_edit/latest/toml_edit/). Start with a complete file. Exercise a dedicated save command with no native save commands targeting that file.
- [x] Change a value with a trailing comment, edit another section and reset a field. Check that heading comments, inline notes, unknown keys and unrelated formatting survive. Reload the result through the chosen loader and verify the values.

**B results.** A minimal Bevy 0.20.1 app registered three resources and loaded them synchronously before any window plugins. First launch created no directory. A partial camera section changed the range to 16–30 while inheriting the other defaults. For isolation the probe passed an absolute temporary path as the app name and checked the joined path first. This relies on the current implementation of [the filesystem store](https://github.com/bevyengine/bevy/blob/v0.20.1/crates/bevy_settings/src/store_fs.rs). Prefer a path argument for production tests.

| Input | Native loader | Typed Serde comparison |
| --- | --- | --- |
| Malformed TOML | Default resources. Bevy logs parse failures internally. | Returned the line and column |
| Schema 2 with VSync off | Applied VSync despite the newer version | Rejected the version before merging |
| String VSync plus valid fade toggle | Ignored the bad field and applied the toggle | Rejected the file |
| One distance | Kept the default range | Rejected the length |
| Reversed distances, infinity or unsupported language | Accepted the supplied value in each case | Rejected each during validation |

Neither reader wrote to the seven invalid fixtures. The native save control dropped comments, the top-level schema version and an unregistered section. The prototype used `toml_edit` value spans to edit the template and subsequent document. A dedicated Bevy command validated and wrote the result. Both loaders recovered the expected preferences. A VSync reset and edits to language and one array element preserved the rest byte for byte, including inline notes inside a multiline array.

### C · Commented defaults with active overrides

- [x] Reuse B’s loader and writer. Generate inactive examples from the same embedded defaults. Activate only deliberate overrides. Test manual uncommenting, simulated menu edits and resetting to inheritance.
- [x] Test an explicit override equal to the current default, then change the shipped default. Distinguish a deliberate choice from an inherited value. Check that simulated session changes stay out of the saved draft. Verify actual CLI and device paths in Stages 2–3.
- [x] Simulate an upgrade with new and changed defaults. Compare refreshing identifiable app-generated examples with leaving existing notes untouched. Treat ambiguous comments as user text. Check for duplicated examples after repeated saves.
- [x] Compare the two files side by side and record implementation cost. Retain B’s full commented output if maintaining inactive examples risks user notes or adds disproportionate complexity.

**C results.** Both first saves carried identical explanations, VSync off and a 16–30 fade range. The [example above](#recommended-behaviour) illustrates C. These were the only differences in the settings themselves.

| Untouched field | B · Full file | C · Inherited |
| --- | --- | --- |
| Fade switch | `near_camera_fade = false` | `# near_camera_fade = false` |
| Language | `language = "system"` | `# language = "system"` |
| Simulated new defaults of on and en-GB | Kept off and system | Adopted on and en-GB |

Uncommenting the old defaults pinned them across the same upgrade. Five repeat saves were stable. The prototype also inserted an extra key and compared refreshing tagged examples with preserving ordinary comments. Refreshing worked for known, unchanged example lines but adds a marker convention and requires tracking old examples. Prefer leaving existing comments alone and describing examples as a snapshot. Offer current defaults separately.

**Reset is C’s main extra cost.** Commenting out an assignment every time produced four examples after three enable/reset cycles. Removing a clean assignment returned the original file byte for byte. For annotated values, retain leading notes and lift inline notes into standalone comments. Limit edits to recognised syntax and refuse an ambiguous rewrite. Protect unknown sections and keys.

The annotated reset retained both a VSync note and a note inside the numeric array. Inserting a missing key via `DocumentMut` normalised CRLF to LF. Restoring the original uniform line ending fixed this. Three further edit/reset cycles reproduced the reset file byte for byte. Include CRLF and LF fixtures in Stage 3. Mixed endings, dotted keys, inline tables and concurrent edits still need explicit handling.

### Shared decisions and pilot scope

| Decision | Options and trade-offs | Recommendation |
| --- | --- | --- |
| Format | TOML supports named groups and comments and matches Bevy’s native loader. | Use TOML with a comment-preserving writer for both options. |
| Defaults | A typed Rust default is simple. An embedded TOML file doubles as an editable example. A loose file adds a deployment dependency. | Use one embedded, commented TOML source for viewer defaults. Validate it in tests. Keep Clap and the UI aligned with the embedded values. |
| Windows location | Local keeps machine-specific choices on one PC. Roaming suits portable preferences where profile roaming is configured. Two files add merge and reset rules. | Start with one Local file. Revisit portability if users want language and accessibility choices shared across machines. |
| Saving | A complete snapshot freezes old defaults. Sparse overrides follow updates. Autosaving every slider movement causes avoidable writes. | Save only deliberate edits on **Apply**. Use temporary preview while editing. No writes on startup or exit. |

Verify both reader and writer resolve `bevy::platform::dirs::preferences_dir()` plus `animatrwr/settings.toml`. Prefer the existing Bevy API to adding a directory dependency.

| Platform | Proposed location |
| --- | --- |
| Windows | `%LOCALAPPDATA%\animatrwr\settings.toml` |
| Linux | `$XDG_CONFIG_HOME/animatrwr/settings.toml` or `~/.config/animatrwr/settings.toml` |
| macOS | `~/Library/Preferences/animatrwr/settings.toml` |

- [x] Inventory [viewer arguments](../../../src/cli/view.rs), [graphics selection](../../../src/cli/graphics.rs), [window setup](../../../src/main.rs), language, VSync and [camera tuning](../../../src/plugins/viewer/camera.rs). Record current defaults and which changes need a restart.
- [x] Start with VSync, language and camera fading as a small pilot. Consider window mode, size, graphics profile, camera speeds and [accessibility](../plan_00026_viewer_accessibility.md#stage-7--save-preferences-and-verify-behaviour) next. Keep the current session’s model, clip, playback time, transient effects, paths and benchmark parameters out of the first schema.
- [x] Compare a documented manual override file with an optional `settings` command for showing the path, printing defaults and validating edits before the menu exists. Decide whether a recovery flag such as `--no-settings` is useful.
- [x] Check direct dependencies, available workspace features and release footprint. Prototype parsing and round-tripping a commented document in a temporary directory.

### Startup inventory · `b6e17a0`

| Preference | Current interactive default | When a change can apply |
| --- | --- | --- |
| VSync | On, `Fifo` | Live. [Sync](../../../src/plugins/viewer/controls.rs) toggles the primary window to `AutoNoVsync` and back. |
| Language | System preference, then en-GB | Live. [LanguageSwitch](../../../src/plugins/viewer/i18n.rs) currently expects the language dialog to stay open. Generalise that check for settings preview. Keep en-XA restricted to debug and tests. |
| Near-camera fade | Off, hidden at 15 and opaque at 30 world units | Startup today. [The camera marker](../../../src/main.rs) carries no distances. To preview live, supply one validated range to both ordinary and Ultra paths through [the shared capsule calculation](../../../crates/bevy_voxel_anim/src/proximity.rs). Preserve the marker's current defaults for other callers. |
| Window | Primary monitor, borderless fullscreen. Explicit size opens a resizable window. | Live fullscreen toggle and resize already exist. Defer persistence. |
| Graphics and submission | Auto resolves to Low and direct. Medium defaults to direct, High to indirect. Ultra requires the compute rasterisation feature and automatic submission. | Treat as restart-only. Keep profile selection outside the pilot. Fade requires compatible Medium, High or Ultra. |
| Camera controls | Orbit 540, zoom 120, grid walk 80, Shift ×3. Initial orbit distance 101.735 around `(0, 28, 0)`. | Speeds are constants today. Defer making them live resources. |

[Clap](../../../src/cli.rs) routes both bare startup and `view` through `ViewArgs::into_request`. It currently resolves graphics and rejects conflicting fade flags before `App::new`. Capture explicit choices before conversion. Merge interactive preferences before validating the final viewer request, configuring sources or creating the window. Keep explicit conflicts as errors. A saved fade on the default Low path should remain saved but inactive with an explanation. Never silently raise the graphics profile.

### Prototype verification

The ignored `experiments/settings-40/` project used its own lockfile seeded from the workspace. Bevy 0.20.1, Serde 1.0.229, TOML 1.2.3 and toml_edit 0.25.21 matched the workspace versions. `animatrwr` already has `tempfile` and workspace Serde is available. Declare Serde, `toml` and `toml_edit` directly in the application if approved. Native loading additionally needs `bevy/bevy_settings`. Bevy’s existing platform API supplies the preferences directory. Windows was exercised with disposable paths. Linux and macOS paths were checked in Bevy source only.

| Windows x64 release build | Empty Bevy app | Validated read and VSync edit probe | Increase over its own empty app |
| --- | ---: | ---: | ---: |
| Native plugin plus typed preflight | 4.38 MB | 5.67 MB | 1.29 MB |
| Typed loader alone | 1.31 MB | 1.82 MB | 0.51 MB |

The feature sets change the empty app substantially. These are isolated executable sizes with ThinLTO and four codegen units. Measure the integrated viewer separately before drawing deployment conclusions. The decision rests on validation and maintenance.

Local rerun from the repository root with Rust 1.100.1. The scratch project and logs are ignored. The probes simulate a settings draft and session overrides. They use temporary files and ordinary writes. Actual CLI integration, device fallback, atomic replacement and Feathers remain future stages.

```powershell
$env:CARGO_TARGET_DIR = Join-Path $PWD 'target/settings-40'
Set-Location experiments/settings-40
cargo fmt --all --check
foreach ($mode in 'native', 'custom') {
    $extra = @()
    if ($mode -eq 'custom') { $extra = @('--no-default-features') }
    cargo build --release --locked --offline --target x86_64-pc-windows-msvc --bins @extra
    if ($LASTEXITCODE) { throw 'Build failed' }
    $bin = Join-Path $env:CARGO_TARGET_DIR 'x86_64-pc-windows-msvc/release'
    foreach ($case in 'b', 'c') {
        & "$bin/$case.exe"
        if ($LASTEXITCODE) { throw "Failed $mode $case" }
    }
    Get-Item "$bin/settings40.exe", "$bin/probe.exe" | Select-Object Name, Length
    cargo clippy --release --locked --offline --target x86_64-pc-windows-msvc --bins @extra -- -D warnings
    if ($LASTEXITCODE) { throw 'Clippy failed' }
}
```

### Checkpoint A decision

1. **Choose C’s file layout.** Start with examples for inherited settings, preserve existing comments on subsequent saves and reset by removing active values safely. Keep B available if broader fixtures expose unsafe edits.
2. **Load once with Serde and publish typed Bevy resources.** Native loading worked, but guarding against partial application and newer schemas already required reading and validating the file. Passing it through `SettingsPlugin` again adds another read that could observe different bytes. Keep Bevy’s path API, resources and command model. Use one `toml_edit` writer.
3. **Start with Local, VSync, language and camera fading.** Save deliberate edits on Apply only. Keep session hotkeys temporary. An incompatible saved effect stays inactive until the user chooses a compatible path.
4. **Document hand edits and provide a viewer-only `--no-settings` escape hatch** that skips reads and writes. A `settings path|defaults|validate` command would make discovery and diagnostics easier, especially before the menu ships. Defer that extra CLI surface until the need is clear.

**Approved on 27 December 2026.** Stage 2 covers read-only startup. Saving and reset follow in Stage 3.

## Stage 2 — Embed defaults and resolve startup

- [x] Keep storage, validation and preference resolution in `animatrwr`. Load once with Serde and publish typed Bevy resources. Keep embedded defaults, saved preferences and the resolved session distinct. Track explicit overrides for C. Keep filesystem access testable. Use typed `thiserror` errors with paths and sources.
- [x] Add viewer-only `--no-settings` for bare startup and `view`. Skip user file access entirely and carry the no-write policy forward to Stage 3.
- [x] Keep [CLI parsing](../../../src/cli.rs) independent of disk access. Resolve preferences only for the default viewer and `view`, before constructing the window or configuring the renderer. Preserve explicit flag presence through conversion. Reuse Clap’s `ValueSource` or optional arguments so implicit `auto` and `false` cannot mask saved settings.
- [x] Provide a way to override saved booleans in either direction for one launch. Validate the merged request. Explicitly conflicting flags remain errors. If saved fade is incompatible with a temporary profile, explain the inactive effect and retain the preference.
- [x] Keep `benchmark` and its aliases, `render`, `packages`, help, version and automated fixtures independent of user files. Interactive LAB BENCH entered with X shares the viewer’s settings.
- [x] Pass validated values to Bevy resources and components. Keep the renderer independent of the file format. For fade tuning, validate finite distances with `0 ≤ hidden < opaque`. Review overlapping fades before allowing ranges beyond half the grid spacing. Preserve existing plugin behaviour for other consumers.
- [x] Test missing, partial, malformed and newer files. Fall back safely with one actionable diagnostic. Preserve the original bytes and block automatic rewrites on load errors. Test explicit `--graphics auto` versus an omitted profile.

### Stage 2 results · Based on `4bb836a`

[Embedded defaults](../../../assets/settings.default.toml) keep VSync on, system language detection and fading off with a 15–30 unit range. [ViewerSettings](../../../src/plugins/viewer/settings.rs) retains the original document, including explicit values equal to defaults, comments and unknown fields. Only `SettingsSource::File` permits a future save. `Disabled` bypasses path lookup and `Blocked` protects a failed read. Existing files without a schema version inherit version 1. New files should declare it.

The [interactive entry point](../../../src/main.rs) resolves settings once. Bare flags enable VSync or fading. Use `--vsync=false` or `--near-camera-fade=false` to disable either for one session. Explicit incompatible fade requests still fail during parsing. A saved fade on Low or GPU-counted submission stays inactive with a diagnostic. [Hand-editing instructions](../../../README.md#getting-started) include a sample.

The optional [camera range component](../../../crates/bevy_voxel_anim/src/proximity.rs) leaves marker-only cameras on the original curve. The [shared extraction](../../../crates/bevy_animated_pointclouds/src/render/surface.rs) supplies ordinary rendering and Ultra. The viewer caps the outer radius at half the 65-unit grid spacing (32.5). This limits overlap while Ultra supports a single partial fade. The renderer itself has no grid-specific limit.

**Verification on Windows.** `cargo test --workspace --locked -j 1` passed after the parallel build ran out of memory. Disposable fixtures covered file handling, defaults, invalid values, CLI precedence, benchmark isolation and startup with a real Bevy schedule. The renderer test extracted three cameras from one world and checked default, custom and disabled fading. The CLI smoke checks covered `view --help` and `--version`. No interactive launch or user file changes.

`cargo fmt --all --check` and `cargo check --locked --workspace --all-targets -j 1` passed. With `cargo test --locked -p animatrwr -p bevy_voxel_anim --features compute-rasterisation --lib --bins -j 1`, 500 passed and 253 were ignored. The compute test checked the extracted opacity passed to Ultra. Visual verification remains with the user.

Strict workspace and standalone catalogue Clippy checks remain blocked by existing diagnostics on Rust 1.100.1. A separate `cargo clippy --workspace --all-targets --locked -j 1 --message-format=json` run found no primary warning spans on added or changed lines, including the new settings module.

## Stage 3 — Save settings and preserve comments

- [x] Implement C with commented examples and active overrides. Preserve explanatory comments and user notes. Store semantic choices such as `system` language. Never serialise transient CLI, preview or fallback values.
- [x] Create the directory lazily. Write to a temporary sibling and replace the previous file safely on each supported platform. Test interrupted writes, read-only paths and a second process editing the file. Preserve the previous valid file on failure.
- [x] Reset one field, a section or all preferences to inheritance. Retain files containing user notes or unknown keys even after a full reset. Never delete the directory or unrelated files.
- [x] Keep schema migrations versioned independently of crate releases. Exercise added, renamed and retired keys, older executables seeing a newer schema and a changed default. Avoid destructive recovery without explicit consent.

### Stage 3 implementation · Based on `e383415`

Use [`SettingsEdits`](../../../src/plugins/viewer/settings/edit.rs) to record only deliberate changes. Each field can keep the original setting, set a value explicitly or reset to inheritance. Setting language to `None` pins `"system"`. Resetting language follows future defaults. Profile persistence remains outside this pilot. The [Apply method](../../../src/plugins/viewer/settings/save.rs) validates the proposed TOML through the startup loader, publishes it and refreshes the saved resource. The menu will handle the live session separately.

The writer uses `toml_edit` source spans to leave unrelated bytes in place. It edits range elements independently and lifts notes from removed assignments into standalone comments. Existing examples stay as snapshots. Dotted keys support value changes and reset. Inline tables support value changes. For structural edits that would require rewriting an inline or implicit table, Apply requests an explicit section such as `[camera]` and leaves the file alone.

The first write creates the parent folder and a temporary sibling. The writer syncs the temporary file and takes an OS lock on `settings.toml.lock`, a stable, empty sibling that survives replacement. The lock releases on exit. First publication refuses to overwrite a new file. For an existing document the writer compares its bytes with the last load or save immediately before replacement. A non-cooperating editor could still write between comparison and replacement. Reload after a conflict. No autosave on startup, hotkeys or exit.

Schema 1 remains independent of package versions. Added keys inherit their shipped values. Preserve unfamiliar keys, including old names, without guessing replacements. A future breaking rename needs an explicit versioned migration and review before writing. Unsupported versions block Apply.

### Checkpoint B evidence

Actual first save from the [second-process test](../../../src/plugins/viewer/settings/persistence_tests.rs) with only VSync disabled. The second process ran the same persistence code in the test executable without opening the viewer.

```toml
# Commented settings show defaults at creation time.
# Uncomment to override, or comment out a value to follow future defaults.
# animatrwr viewer settings
schema_version = 1

[display]
# Synchronise rendering with the monitor refresh rate.
vsync = false

[camera]
# Fade nearby characters in Medium, High or Ultra.
# near_camera_fade = false

# Hidden and fully opaque distances in world units. Use 0 <= hidden < opaque <= 32.5.
# fade_range = [15.0, 30.0]

[interface]
# Use "system" to detect the operating system language, or a locale such as "en-GB".
# language = "system"
```

| Disposable fixture | Verified outcome |
| --- | --- |
| First launch, empty Apply, reset without a file | No settings directory. First edit created the file above and restart recovered VSync off. |
| [Temporary CLI choices](../../../src/cli/tests.rs) | Saving only the 12–28 range while overriding VSync, language and fading left all three inherited on restart. |
| Simulated upgrade | Inherited language and fade followed changed defaults. Explicit `system` and `false` stayed pinned until reset. Unknown former names and retired fields survived. Schema 2 blocked saves. |
| Field, camera and full reset | Notes inside the range and after assignments survived. Three further edit/reset cycles reproduced the reset bytes with LF, CRLF and mixed endings. |
| Failure and recovery | Interrupted writes left no temporary file. A read-only file and a held lock prevented Apply and allowed retry. A competing first save, an external comment edit and deletion all produced conflicts. |

On Windows, `cargo test --locked -p animatrwr --lib --bin animatrwr -j 1` passed 216 tests with 22 ignored. `cargo fmt --all --check` and `cargo check --workspace --all-targets --locked -j 1` passed. The application Clippy check with `--no-deps` reported no diagnostics in the changed files. Other platforms and the interactive menu remain untested. The actual user profile was untouched.

**Checkpoint B approved on 28 December 2026** · Retain the commented overrides, reset behaviour and conflict handling in `ee743cc`. Use the existing writer for the menu.

## Stage 4 — Add the settings menu

Build one Feathers dialog for single view and interactive LAB BENCH. Start with three sections in a scrollable body and keep Apply and Cancel reachable at the bottom. Add future categories when they have controls. Keep graphics selection, window size and camera speed outside this pilot.

| Step | Deliverable | Status |
| --- | --- | --- |
| [4A](#4a--open-and-dismiss-settings) | F10, gear button and modal focus | Complete |
| [4B](#4b--edit-a-draft) | Typed controls and fade sliders | Complete |
| [4C](#4c--preview-apply-and-cancel) | Live preview, persistence and rollback | Complete |
| [4D](#4d--explain-overrides-resets-and-recovery) | Inheritance, session overrides and failure handling | Complete |
| [4E](#4e--verify-the-menu) | Automated and interactive review | Complete · C approved |

### 4A — Open and dismiss Settings

- [x] Follow the [viewer guide](../../../docs/viewer-development.md#add-a-control). Register `Control::Settings` and `Dialog::Settings` in [Enhanced Input](../../../src/plugins/viewer/input.rs). Route F10 and the gear through one shared Interactive action. Reuse the Menu context for dismissal. F10 is unassigned at `ee743cc`.
- [x] Add a cached procedural [gear icon](../../../src/plugins/viewer/ui/tools/icons.rs), F10 badge, translated hover and focus help, F1 entry and [README binding](../../../README.md#viewer-controls). Update en-GB, en-XA and typed callers together throughout Stage 4.
- [x] Place Settings after Search, Help and Language in the [top-right group](../../../src/plugins/viewer/ui/tools/layout.rs) in both views. Keep the same Tab order and leave room for the wider panel beside the [selection HUD](../../../src/plugins/viewer/ui/hud.rs). Hide an empty Special group independently. Keep timed runs and hosts without `ViewerSettings` free of settings actions.
- [x] Build the dialog with `bsn!` alongside the [existing menus](../../../src/plugins/viewer/ui/tools/menu.rs). Move focus inside, contain Tab and Shift+Tab, restore prior focus on close and isolate camera, playback and quit input. Esc, F10 and Cancel must share one dismissal path, ready for rollback in 4C.
- [x] Test both entry points in both views, with and without rotation cycling. Check that picker, quit and other menus retain exclusive input and that closing Settings cannot trigger a second action on that frame.

### 4B — Edit a draft

- [x] On open, capture the live window mode for VSync, active locale and camera fade components. Read saved intent from [`ViewerSettings`](../../../src/plugins/viewer/settings.rs). Start a separate [`SettingsEdits`](../../../src/plugins/viewer/settings/edit.rs) draft with every field set to `Keep`. Opening the dialog must leave the scene and disk untouched.
- [x] Build the controls below with accessible names, keyboard operation and readable values. Reuse the [opacity slider pattern](../../../src/plugins/viewer/ui/tools/menu/opacity.rs). A programmatic refresh must never count as a user edit.

| Section | Controls | Behaviour |
| --- | --- | --- |
| Display | VSync toggle | Switch between `Fifo` and `AutoNoVsync`. Keep the toolbar indicator in sync. |
| Interface | System and available languages | Use native names and the existing release filter. Keep System distinct from the locale it resolves to. |
| Camera | Near-camera fade toggle, Hidden and Fully opaque sliders | Show both distances in world units. Update the pair as one value. Enforce `0 ≤ hidden < opaque ≤ 32.5` with the shared validator. Editing the range alone never enables fading. |

- [x] Test boundary values, keyboard adjustment, disabled states and draft isolation. Refreshing controls or changing one field must leave all unrelated edits intact.

### 4C — Preview, Apply and Cancel

- [x] Preview supported edits against the live window, locale and camera. Preserve the selected model, clip, playback state and camera transform. Ordinary toolbar shortcuts remain session-only.
- [x] Generalise [`LanguageSwitch`](../../../src/plugins/viewer/i18n.rs). The current language picker closes on success. A settings preview must keep the dialog, draft and focus intact. Handle pending and failed preparation, including cancellation while a language is loading.
- [x] Apply the camera marker and validated range together on compatible profiles. Verify both ordinary and Ultra extraction. Never change the renderer to make a preference work.
- [x] **Apply** validates the draft and calls [`ViewerSettings::apply`](../../../src/plugins/viewer/settings/save.rs) once. Prevent duplicate activation. On success, refresh the effective session, close and notify. Wire basic failure handling immediately so the draft survives a failed save.
- [x] **Cancel, Esc or F10** restore the exact pre-dialog live values, including earlier hotkey changes. Discard the draft without writing. Route every close through this logic before clearing the dialog.

### 4D — Explain overrides, resets and recovery

- [x] Show inherited values, explicit choices and the current shipped defaults. Derive inheritance from key presence in the loaded document. Equality with a default cannot distinguish a pinned value from an inherited one.
- [x] Retain explicit CLI choices from [startup](../../../src/main.rs) separately from resolved preferences. Keep CLI overrides effective for this session. Explain when a saved edit will take effect on a later launch or requires compatible graphics. Preserve the saved choice through fallback.
- [x] Provide keyboard-accessible field, section and full reset actions. Reset updates the draft and preview. Only Apply persists it. Verify that choosing System explicitly and resetting language behave differently after a default changes.
- [x] Explain disabled persistence under `--no-settings` and blocked files. Disable saving when unavailable. For write failures, keep the draft and show a localised reason with Retry or Cancel. For an external edit, require a fresh load before retrying. Never force an overwrite.
- [x] Keep actionable errors visible in the dialog and use existing notifications for brief feedback. Coordinate focus, timing and motion with [Plan 26](../plan_00026_viewer_accessibility.md#stage-7--save-preferences-and-verify-behaviour).

### 4E — Verify the menu

- [x] Extend [viewer tool tests](../../../src/plugins/viewer/ui/tools/menu/settings/tests.rs), [CLI tests](../../../src/cli/tests.rs) and localisation contracts. Use disposable preference roots. Cover first open, preview, cancel, apply once, restart, reset, delayed locale changes, CLI overrides, blocked writes and recovery.
- [x] Run formatting, workspace checks and focused tests with and without `compute-rasterisation`. Record results and limitations here. Verify that timed benchmarks and exports remain isolated.
- [x] Review the menu with the user at Checkpoint C. Keep the following checklist for repeat checks with `cargo dev`. Use a disposable profile for save and restart checks.

| Review | What to check |
| --- | --- |
| Single view and X into LAB BENCH | Check Search → Help → Language → Settings at the top right, including Tab order and clearance from long names. F10 and the gear open the same dialog. Focus returns correctly without camera movement or accidental quit. |
| 800×600 with `--language en-XA` | Expanded labels, scrolling, focus indicators, slider values and footer remain usable. Repeat without a language override to test live switching. |
| Medium, High and feature-enabled Ultra | Preview and cancel fade changes. Reopen and Apply, then restart. Check Low explains inactive fading without losing the saved preference. |
| Recovery | Try `--no-settings`, an external file edit and a failed save. Confirm notes survive reset and no unrelated session choices become permanent. |

### Stage 4 implementation · Based on `ee743cc`

The [dialog](../../../src/plugins/viewer/ui/tools/menu/settings.rs) starts from the saved choices. A separate snapshot of the window, camera, language and keyboard focus lets Cancel restore earlier session changes. The [widgets](../../../src/plugins/viewer/ui/tools/menu/settings/widgets.rs) keep their entities across language previews. Tab navigates the controls, arrow keys adjust distances in 0.5-unit steps and the footer stays outside the scroll area. The language button cycles through System and each available language.

The interactive host retains explicit CLI overrides. The menu marks those fields and lets the user save a different choice for a later launch. Resetting a field removes its override on Apply. A locked file allows a retry with the current draft. A changed file requires a restart to load the new contents.

### Checkpoint C evidence

Automated tests on Windows used temporary directories. The two views exercised the gear and F10 with rotation cycling both enabled and disabled. Tests checked keyboard focus, camera rollback, CLI precedence, locale changes, duplicate Apply, restart, resets, write failures and recovery. The CLI test rejects a settings lookup in timed runs. The render command dispatches directly to Photographrwr, outside viewer configuration. Export comparisons remain in Stage 5.

| Command | Result |
| --- | --- |
| `cargo fmt --all --check` and `cargo check --workspace --all-targets --locked -j 1` | Passed |
| `cargo test --locked -p animatrwr --lib --bins -j 1` | 223 passed, 22 ignored |
| `cargo test --locked -p animatrwr --lib -j 1` after moving the cog | 186 passed, 17 ignored. Both views verified the four buttons share a parent and Tab reaches Settings after Language, with and without rotation cycling. |
| `cargo test --workspace --locked -j 1` | 652 passed, 251 ignored |
| `cargo test --locked -p animatrwr -p bevy_voxel_anim --features compute-rasterisation --lib --bins -j 1` | 516 passed, 253 ignored |
| `cargo clippy --locked -p animatrwr --tests --lib --bins -j 1 --no-deps` | No diagnostics in the new menu or notification changes. Existing warnings remain elsewhere, including capture tests in `src/main.rs`. |
| [Both strict Clippy checks](../../../README.md#rust-and-clippy-checks) with `-j 1` | Existing `map(...).unwrap_or_default()` diagnostics in `rwr_catalog` at `discovery/roots.rs:95` and `lib.rs:106` |

**Repeat the review.** Start with `cargo dev -- view soldier_cowboy_pink -a running --graphics medium --no-settings` to try the controls without touching the user file. Omit `--no-settings` on a disposable profile to test Apply and restart. Bevy uses the Windows known folder for Local AppData, so changing the shell variable alone does not isolate the file.

**Checkpoint C approved on 28 December 2026.** The user accepted the menu. Keep the cog beside Language and proceed to category tabs and display preferences.

## Stage 4.5 — Extend viewer preferences

Keep F10 and the top-right cog as the entry points. Use one draft, a persistent footer and one reset per tab. Keep the globe beside the cog as the sole language picker.

| Step | Deliverable | Status |
| --- | --- | --- |
| [4.5A](#45a--tabs-and-display) | Navigation, window preferences and graphics profile | Complete · Approved |
| [4.5B](#45b--camera-movement) | Input sensitivity and movement speeds | Complete · Approved |
| [4.5B.5](#45b5--remember-toolbar-choices) | Globe picker, bone colours, skeleton and debounced saves | Complete · Approved |
| [4.5C](#45c--interface-and-feedback) | Panel opacity, message durations and statistics | Complete · Approved |
| [4.5D](#45d--playback) | Playback defaults and transitions | Complete · Approved |
| [4.5E](#45e--appearance-and-nested-toml) | Nested tables, viewer background and outline controls | Complete · Approved |

For every step, extend the embedded comments, typed settings, validation, sparse edits, resets and both Fluent catalogues together. Verify that an existing schema 1 file inherits the additions without a rewrite. Keep CLI precedence. Use disposable profiles for Apply, Cancel, autosave and restart tests. Keep timed benchmarks, CLI exports and standalone plugin defaults independent of viewer preferences.

### 4.5A — Tabs and Display

- [x] Add Feathers tabs with pointer and keyboard navigation. Preserve the draft, focus and scroll position when revisiting a tab or changing language. Keep errors visible across tabs and test the expanded locale at 800×600.
- [x] Preview borderless fullscreen and resizable windowed mode. Propose 1280×720 for the first windowed size. Preserve fullscreen as the shipped mode. Restore the previous mode, size and position on Cancel. Respect explicit `--window-size` and keep F11 session-only.
- [x] Offer Auto, Low, Medium, High and feature-enabled Ultra as **restart-only** graphics choices. Show active and saved profiles separately. Resolve explicit arguments, saved choices and defaults before validating the [graphics request](../../../src/cli/view.rs). Preserve unavailable choices through fallback and explain inactive fading. Keep backend and submission overrides on the CLI.
- [x] Check a profile change followed by a restart, including an unavailable Ultra build, an explicit CLI override and an incompatible submission. Verify that changing VSync alone never pins the active fallback.

#### 4.5A results · Based on `fa0a21a`

Display, Camera, Interface, Playback and Appearance share one draft and footer. Each page keeps its own scroll area and remembers the last focused field. Display offers six window sizes from 800×600 to 3840×2160 and retains a custom TOML size. An explicit `--window-size` keeps control of the live window. F11 remains temporary.

The viewer reads settings once before graphics validation. Display distinguishes the active renderer, saved profile and next-launch edit. An explicit `--graphics` wins, including Auto. A saved Ultra selection falls back to High in builds without compute rasterisation and survives unrelated edits. Existing schema 1 files inherit new fields without a rewrite.

**Automated checks.** `cargo test --locked -p animatrwr --lib --bins -j 1` passed 227 tests with 22 ignored. Adding `--features compute-rasterisation` passed 227 with 30 ignored. Both suites covered profile selection on restart, CLI precedence, sparse edits, window rollback, tab navigation and language changes. `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked` and the compute-enabled application check passed. `cargo clippy --locked -p animatrwr --all-targets --no-deps` completed with existing warnings in unrelated code, including capture tests in `src/main.rs`.

**Review approved on 28 December 2026.** To repeat the review, use `cargo dev -- view --no-settings` for previews and Cancel. Check scrolling and text fit with `cargo dev -- view --window-size 800x600 --language en-XA --no-settings`. The automated test checks the expanded labels and focus at that size.

### 4.5B — Camera movement

- [x] Move the interactive [camera constants](../../../src/plugins/viewer/camera.rs) into typed tuning values. Start percentage sliders at 100% of current behaviour. Expose orbit, keyboard and button zoom, right-drag sensitivity, wheel zoom and LAB BENCH walking speed independently.
- [x] Offer inverted vertical drag and a Shift multiplier, initially 3×. Preserve fractional wheel input and its independence from Shift and elapsed time. Keep LAB BENCH's in-session wheel speed adjustments separate from its saved starting speed.
- [x] Check taps, holds and drags in both views. Cancel must restore the previous tuning without moving the camera. Confirm comparable movement at different frame rates.

#### 4.5B results · Based on `fb83ec1`

The [Camera tab](../../../src/plugins/viewer/ui/tools/menu/settings/widgets.rs) offers five independent rates from 10% to 300% in 1% steps. The original rates are 100%. Shift starts at 3× and adjusts from 1× to 8× in 0.25× steps. Vertical inversion affects pointer motion in both views. Shift affects only key and button movement. The LAB BENCH wheel adjusts the current camera’s multiplier independently of the saved base speed.

Movement uses the [resolved preferences](../../../src/plugins/viewer/settings/movement.rs) after Apply. The dialog blocks motion while editing. Both views keep the same camera pose on Apply and Cancel. Each control can inherit its default independently. Schema 1 files inherit absent rates and retain unrelated comments.

**Automated checks.** `cargo test --locked -p animatrwr --lib -j 1` passed 193 tests with 17 ignored. The corresponding `--bins` run passed 38 with five ignored. Tests covered simulated 20, 60 and 120 FPS, fractional wheel input, key and button motion, inverted drag, independent resets, invalid rates and disposable settings profiles. Formatting, workspace all-target checks and the compute-enabled application check passed. Application Clippy reported no new warnings in the changed files.

**Review approved on 28 December 2026.** To repeat the review, run `cargo dev -- view`, press F10 and open Camera. Try slower orbit with faster wheel zoom, invert vertical drag and Apply. Check key and button taps and holds with Shift. Press X, adjust grid speed with the wheel, then change walking speed in Settings. Check that Cancel leaves the camera in place and that Reset camera followed by Apply restores the defaults.

### 4.5B.5 — Remember toolbar choices

Keep one local `settings.toml` and one [writer](../../../src/plugins/viewer/settings/save.rs). Only the two inspection toggles below join the existing language preference. Neither toggle needs a duplicate widget in Settings.

```toml
[interface]
language = "system"

[viewer]
bone_colours = false
show_skeleton = false
```

#### 1 · Record deliberate actions

- [x] Restore both booleans at interactive startup through [`VoxelRenderSettings.bone_colors`](../../../crates/bevy_voxel_anim/src/appearance.rs) and [`AnimationViewer.show_sticks`](../../../src/plugins/viewer/mod.rs). Queue deliberate [C](../../../src/plugins/viewer/input.rs) and [G](../../../src/plugins/viewer/controls.rs) actions from keys or buttons, shared across both views, models and packages.
- [x] Ignore resource initialisation, temporary overrides and capture setup. Leave bind pose, HUD visibility, F11, VSync shortcuts, rotation, looping, selections and camera position session-only. Review further candidates individually. Playback defaults in 4.5D still require Apply.
- [x] Make the [globe](../../../src/plugins/viewer/ui/tools/menu.rs) authoritative. Offer System and supported native language names. Keep System accessible even when only English ships. Remove the Settings language control and hide the empty Interface tab until 4.5C. Update keyboard focus, help, both locales and tests together.
- [x] Keep `interface.language` compatible with existing files. Queue the semantic choice only after [Fluent publication](../../../src/plugins/viewer/i18n.rs) succeeds, including System resolving to the already active locale. Preserve the previous choice on failure or dismissal. Never save a detected language, automatic fallback or `--language` itself. Keep the test locale out of release choices.

#### 2 · Debounce and flush safely

- [x] Keep pending [sparse edits](../../../src/plugins/viewer/settings/edit.rs) separate from the Settings draft. Apply actions live and restart a one-second real-time timer on each change. Coalesce by field, drop toggles returned to their original state and skip empty writes.
- [x] Route elapsed timers, Apply and normal exit through one save path. Include pending choices on Apply. Cancel must leave independent toolbar choices intact. If autosave completes during editing, preserve the draft and merge against the latest saved document. Clear only successfully written edits. Avoid per-toggle success popups.
- [x] Flush pending choices once on confirmed quit and normal window close, including a quit inside the debounce interval. Never publish an unconfirmed draft. Test cancelled quits and simultaneous timer expiry. A crash or forced kill can lose the last second of changes.
- [x] Respect `--no-settings`, blocked files and absent settings resources. Preserve external-change detection and atomic replacement. On failure keep the live choice, report it visibly and avoid retrying every frame. Never overwrite an externally changed file on exit.
- [x] Test with a controlled clock and disposable files. Cover rapid C/G changes, combined writes, pause, restart, failed language preparation, CLI overrides, concurrent Settings edits, exit before timeout, read-only storage and untouched first launch.

#### 4.5B.5 results · Based on `f2c5c3e`

The [autosave queue](../../../src/plugins/viewer/settings/autosave.rs) receives explicit toolbar actions and successful globe choices. It waits one second after the last change, even while paused. Apply merges the queue into the draft write. Normal exit saves only pending toolbar choices. A failed write keeps the live choices and queues a warning for when the toolbar is visible. A new action, Apply or exit can retry. Release builds interpret a saved development-only `en-XA` as System so all other preferences still load.

The [viewer tests](../../../src/plugins/viewer/ui/tools/menu/settings/tests.rs) use disposable files and a controlled clock. They cover language focus and dismissal, the same locale reached via two different choices, restart, pause, cancelling quit, exit at the deadline, closing a window with a draft open, read-only files and external edits. No interactive check or release launch was performed.

- `cargo test --locked -p animatrwr --lib -j 1` passed with 198 passed and 17 ignored.
- `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked -j 1` and `cargo check -p animatrwr --all-targets --locked --features compute-rasterisation -j 1` passed.
- `cargo clippy --locked -p animatrwr --all-targets -j 1 --no-deps` completed with existing warnings outside the changed logic.

**Review approved · `c25b865`.** Keep **Reset tabs** scoped to the settings pages. It preserves the globe, C and G choices.

### 4.5C — Interface and feedback

- [x] Restore Interface with panel opacity, hover and focus help duration, notification duration and the statistics display. Preview all four. Start from the current appearance, 3 seconds for help and 1.5 seconds for ordinary notices. Keep errors readable and persistent settings failures visible. Leave language selection on the globe.
- [x] Check contrast estimates, expanded translations, popup timing and the interaction between statistics and H. Preserve the user's previous HUD visibility when cancelling.
- [x] Obtain user approval for the Interface tab. Keep the 800 × 600 expanded-text check below for regression testing.
- [x] Coordinate UI scaling, shortcut badge visibility, reduced motion and wider accessibility work with [Plan 26](../plan_00026_viewer_accessibility.md). Review layout and input implications before adding those controls.

#### 4.5C results · Based on `c25b865`

The [interface limits](../../../src/plugins/viewer/settings/feedback.rs) apply to the sliders, the merged TOML at startup and validation before writing. Existing schema 1 files inherit these values. The globe keeps its own entry in the same table.

| Key in `[interface]` | Default | Proposed limits and behaviour |
| --- | ---: | --- |
| `panel_opacity_percent` | 60 | 40–100%. HUD and toolbar backgrounds only. Dialogs and popups keep their own backgrounds. |
| `help_seconds` | 3 | 1–10 s for pointer and keyboard help |
| `notice_seconds` | 1.5 | 1–10 s for ordinary notices. Capture errors hold for at least 5 s. Save errors in the dialog remain visible. |
| `show_statistics` | true | Frame, voxel and visibility data appear only while H also allows the HUD. |

**Legibility check.** The two catalogues have the same 52 settings keys. The longest new expanded sample has 63 characters. With linear blending over solid white, the estimated contrast of the [HUD value text](../../../src/plugins/viewer/ui/hud.rs) rises from 1.95:1 at 60% opacity to 14.02:1 at 100%. The dimmer headings reach 8.38:1 at 100%. Keep 60% as the familiar default and offer opaque panels for bright scenes. These are colour calculations. Check rendered contrast, wrapping and keyboard focus interactively.

**Automated verification.** `cargo test --locked -p animatrwr --lib -j 1` passed 200 tests with 17 ignored. This includes invalid hand edits, both preview deadlines, paused and translated feedback, Apply, restart, reset without touching the globe, and Cancel with H off. The first run caught a test expecting the old capture error deadline. It now checks the half-faded frame at 1.625 s for success and 5.125 s for failure across a language switch. Formatting, `cargo check --workspace --all-targets --locked -j 1` and `cargo check -p animatrwr --all-targets --locked --features compute-rasterisation -j 1` passed. Application Clippy with `--all-targets --no-deps` completed with existing warnings.

**Review approved on 28 December 2026.** For regression testing, run `cargo dev -- view --window-size 800x600 --language en-XA`. Open F10 → Interface, compare panel opacity over a bright model, try different hold times and check the two sample lines. Toggle statistics, try Cancel and Apply, then check H and focused help in both views. The launch language is temporary.

### 4.5D — Playback

- [x] Offer default playback speed, looping, start paused and clip transition duration. Preserve normal speed, looping off, current startup behaviour and the 0.2-second cross-fade. Keep explicit `--paused` and `--time` authoritative.
- [x] Identify which changes can preview safely. Apply startup choices on the next launch. Avoid restarting a finished one-shot, seeking the current clip or changing the selected model while editing preferences.
- [x] Check both views, paused stepping, replay, loop boundaries and clip changes. Verify that saving a default never persists the current model, clip or playhead.

#### 4.5D results · Based on `feeff97`

The [Playback tab](../../../src/plugins/viewer/ui/tools/menu/settings/widgets.rs) uses the same [limits](../../../src/plugins/viewer/settings/playback.rs) as the sparse TOML reader and writer. It keeps edits in the draft until Apply. A speed preview could finish a one-shot before Cancel, and enabling the loop override could restart it.

| `[playback]` key | Default | When it takes effect |
| --- | --- | --- |
| `speed_percent` | 100 | Apply sets 10–300% of authored speed on current players and subsequent spawns. Stepping stays at 1/30 of a clip second. |
| `transition_seconds` | 0.2 | The next shortcut or picker selection uses 0–2 seconds of real time. Zero cuts instantly. |
| `looping` | false | On launch, optionally repeat one-shots too. Authored loops keep repeating. L controls this session only. |
| `start_paused` | false | On launch, hold the initial pose. Explicit `--paused` always wins. `--time` retains the authored clock independently of the speed setting. |

Windowless tests used temporary profiles, the embedded demo and a three-character catalogue. They covered invalid values, comment preservation, reset, cancellation, applying at the end of a clip, replay, wraparound, and cuts and cross-fades in both views. A fresh save with all four controls changed contained only those assignments and the schema version.

`cargo test --locked -p animatrwr --lib` and `cargo test --locked -p animatrwr --bin animatrwr` passed 208 library and 38 CLI tests, with 23 ignored. Three consecutive runs of `cargo test --locked -p animatrwr --lib -- playback` passed all nine matching tests. Formatting, `cargo check --workspace --all-targets --locked` and the compute-enabled application check passed. `cargo clippy --locked -p animatrwr --lib --tests --no-deps --features compute-rasterisation` completed with existing warnings and none in the added code.

**Visual review.** Run `cargo dev -- view costume_panda -a running --paused --time 0.35`. Open F10 → Playback. Apply 50% speed and a zero cross-fade, check the paused pose, resume, switch clips and try X → F in LAB BENCH. Enable both launch choices, restart without `--paused`, and confirm L stays temporary. Reset Playback and Apply when finished.

### 4.5E — Appearance and nested TOML

**Default restored ahead of 4.5E · Based on `2fc48d1`.** High and Ultra now use a 1 px exterior floor. The earlier 1.25 px setting added a partial second band across the distant grid. The 25% slope and 4 px ceiling stay unchanged. `cargo test --locked -p bevy_voxel_anim --lib -j 1 -- standard_outline_scales_between_one_and_four_pixels fractional_lines_preserve_integer_masks_and_the_far_floor` passed both tests. Formatting and the compute-enabled application check passed. Renderer Clippy completed with unrelated warnings.

#### Standard outline refinements before the Appearance tab

Keep the 1–4 px exterior range, the 25% projection rule and Classic unchanged while comparing the [High and Ultra filter](../plan_00027_point_cloud_render_strategies.md#standard-outline-refinements).

- [x] Reduce internal line contrast at distance. Use projected voxel width before the exterior clamp so very small characters can retain more body colour. Preserve close-up contrast and the existing depth discontinuity test.
- [x] Correct fractional exterior coverage against both empty space and other actors. Use the same four-sample rule on High and Ultra. Check colour and depth together. [Plan 27 records the GPU results](../plan_00027_point_cloud_render_strategies.md#standard-outline-refinements).
- [x] User visual review approved the improved outlines. Keep 1–4 px and 25% scaling for now.

**Deferred until live tuning is available.** Compare medium-distance characters and the distant LAB BENCH grid using the Appearance panel. Revisit a 1.125 px floor between 1 and 1.25 px, then try 20% scaling against 25%. Check [the four-sample coverage limit](../plan_00027_point_cloud_render_strategies.md#standard-outline-refinements) before offering eighth-pixel steps. Include overlapping characters, near-camera fades, thin limbs and silhouette stability in motion.

#### Appearance settings

Use nested tables for renderer-specific options. The background accepts `"default"` to retain the original sRGB (0.1, 0.1, 0.12) exactly or a six-digit sRGB string such as `"#1a1a1e"`. The viewer exposes RGB channels and shows the hex value beside a swatch. Thickness scales from 25% to 200% in 5% steps.

```toml
[appearance]
background_colour = "default"

[outlines]
enabled = true
colour = "#000000"
thickness_percent = 100

[outlines.standard]
minimum_width = 1.0
maximum_width = 4.0
```

#### 1 · Extend the document model

- [x] Use the same bounds for sliders, startup validation and Apply. Ranges are 1–2 px for `minimum_width` and 2–4 px for `maximum_width`. The two controls can meet at 2 px for a fixed width without crossing. Keep the 1–4 px defaults. Require finite values even when Standard is inactive and clamp the scaled result to the selected limits.
- [x] Test a hand-edited `outlines.standard.maximum_width = 100`, reversed limits, NaN, infinity and both boundaries. Report the file, key, offending value and permitted range once at startup. Use embedded defaults and block Apply and autosave until the file is repaired and the viewer restarted. Preserve the original bytes. Reject invalid drafts before writing.
- [x] Replace the [one-level overlay](../../../src/plugins/viewer/settings.rs) with recursive table merging. Preserve arrays as whole values. Validate known paths, colours, finite positive widths and ordered limits. Keep old schema 1 files valid and retain unknown keys.
- [x] Extend pin detection, insert, replace and reset to operate on complete key paths. Reuse the existing comment-preserving writer for both save modes. Test missing parents, a lone child table, siblings, dotted keys, inline tables, mixed line endings and comments. Refuse unsafe edits without rewriting the document.
- [x] Prove that overriding only `outlines.standard.minimum_width` inherits the other defaults and resetting it leaves neighbouring notes and overrides intact. Round-trip a nested edit alongside a queued C/G change.

#### 2 · Preview appearance in both views

- [x] Add an Appearance tab with live background colour, outline visibility, colour and thickness. Show Standard minimum and maximum widths in pixels only when applicable. Keep inactive preferences through fallback. Preserve per-character overrides, transient effects and the original appearance on Cancel.
- [x] Map thickness to [Classic’s world-space offset](../../../crates/bevy_voxel_anim/src/appearance.rs) and the [shared Standard projection](../../../crates/bevy_animated_pointclouds/src/render/standard.rs) for High and Ultra. At 100%, take 25% of projected billboard width at the actor origin and clamp to 1–4 px. Internal creases use half the exterior width. Keep depth bias and point size independent.
- [x] Offer 0.25 px steps for 4× MSAA. The renderer clamps the projected width after scaling and quantises exterior coverage to four samples. Snap keyboard and pointer edits, preserving imported values until edited.
- [x] Respect [Plan 27’s profile policy](../plan_00027_point_cloud_render_strategies.md#stage-25--separate-high-and-ultra). Keep the reusable plugin independent of TOML and UI. Hiding ink collapses Classic outline quads and zeroes Standard ink without requesting a pipeline change.
- [x] Verify transparent F12 backgrounds and agree which appearance edits carry into F12. Keep CLI exports and timed benchmarks independent of the file.
- [x] Appearance accepted at Checkpoint D. The [visual checklist](#45e-results--based-on-84923e5) covers both views, distant silhouettes, overlaps, near-camera fades, [contrast](../plan_00026_viewer_accessibility.md#stage-3--distinguish-bones-and-joints), package switching, profile fallback and the expanded locale at 800×600. Individual manual results were not recorded.

**Interior colour decision.** Standard and experimental Enhanced use the configured colour for exterior ink. Interior creases blend towards linear black, set by `INTERIOR_CONTOUR_COLOUR` at the top of the [shared shader](../../../crates/bevy_animated_pointclouds/src/shaders/raster/contours.wesl). Keep the existing coverage, contrast, visibility and fade controls. Compare a bright exterior against internal detail when reviewing. Classic retains one colour for both.

**Capture decision.** F12 freezes the live ink colour, visibility and thickness. Its background stays transparent and its Classic projection ignores Standard pixel limits. CLI renders and timed benchmarks remain independent of the viewer file. In a separate follow-up, investigate making Standard or Enhanced the default for both F12 and Photographrwr, including transparent edge coverage and fallback.

#### 4.5E results · Based on `84923e5`

The [Appearance editor](../../../src/plugins/viewer/ui/tools/menu/settings/widgets.rs) shows the live swatch, hex and RGB channels for each colour. The [shared outline resource](../../../crates/bevy_voxel_anim/src/appearance.rs) styles copies during bounds calculation, extraction and capture. The original uniforms remain available for cancellation, transient changes and reuse. Non-black character tints and local alpha take precedence. The default Standard floor stays at 1 px with 25% scaling.

Temporary profiles covered inherited settings, nested comments and mixed line endings, invalid values on inactive profiles, editing existing inline values and refusing unsafe structural changes. The modal tests cover both views, restoring the original clear colour and ink, saving alongside queued inspection choices, switching back to defaults and restarting.

On Vulkan, `cargo test --locked -p animatrwr --lib -- f12_preserves_pose f12_preserves_frozen_ranges --ignored --test-threads=1` passed three checks. The custom test used double-width green ink, hid the live ink during capture and found identical transparent PNGs. The installed vanilla test switched live models while the capture retained its original character.

`cargo fmt --all --check`, `cargo check --workspace --all-targets --locked`, `cargo check -p animatrwr --features compute-rasterisation --all-targets --locked` and `cargo test --workspace --locked` passed. The explicit `cargo test --locked -p animatrwr --bin animatrwr -- photographrwr_ --ignored --test-threads=1` run passed all five GPU checks. Both strict Clippy checks stopped on existing catalogue lints in `discovery/roots.rs:95` and `lib.rs:106`. The no-default-features test build also flagged `discovery/steam.rs:147`.

**Visual review.** Run `cargo dev --features compute-rasterisation -- view --graphics ultra` and open F10 → Appearance. In LAB BENCH compare 1 and 1.25 px at the same zoom, check 2 px for both limits, then Cancel. Try High and Medium for Standard and Classic respectively. Change colours, hide and show outlines, Apply, take an F12 shot and restart. Only Standard should show pixel limits.

**Before Stage 5** — Review all five tabs, the globe and both remembered toggles together. Combine pending autosaves with Cancel, Apply, reset and restart. Defer frame limiting, skeleton styling, additional remembered actions and Enhanced effects to separate review.

## Stage 5 — Verify and document

- [x] Run workspace formatting, locked checks, tests and Clippy. Use isolated config roots and prove tests never consult the developer’s preferences. Repeat with and without compute rasterisation.
- [x] Compare unchanged default startup and deterministic exports against the baseline. Test launching the executable from another working directory without a loose defaults file. Confirm timed benchmarks ignore saved tuning.
- [x] Document paths, precedence, nested settings, defaults, reset and recovery in the [README](../../../README.md#viewer-settings) and [viewer guide](../../../docs/viewer-development.md#maintain-viewer-settings). Distinguish Apply, automatic saves, exit flush and temporary shortcuts. Identify live previews and restart-only settings for each tab. Leave interactive `cargo dev` verification to the user.

### Stage 5 evidence · Based on `a77dfbb`

**Isolation.** The binary's [entry point](../../../src/main.rs) supplies the platform path to [command dispatch](../../../src/cli.rs). Only interactive viewing calls it. On Windows, Bevy uses the Local AppData known folder directly. Changing the environment variable alone leaves the real profile accessible. The [package subprocess fixture](../../../tests/package_commands.rs) previously allowed its invalid viewer selection to read personal settings. It now runs in a temporary directory and supplies `--no-settings` for that viewer case.

The [CLI tests](../../../src/cli/tests.rs) inject a temporary root for fresh interactive startup and a lookup that panics if reached for benchmark aliases, package tasks, render tasks and `--no-settings`. The benchmark test also checks that neither the settings document nor session preferences reach Bevy. [Persistence fixtures](../../../src/plugins/viewer/settings/persistence_tests.rs) exercise upgrades, unknown fields, comments and recovery.

**Fresh launch.** Compared with `ca98e3d` on main, bare startup and `view` still select primary-monitor borderless fullscreen, FIFO presentation, vertex skinning with direct submission and no requested clip or pose. The new test constructs the window configuration without opening a window and verifies the temporary root stays empty.

**Capture control.** No matching Plan 40 manifest existed. Built `ca98e3d` from a Git archive and copied the executable out of the source tree. On Windows x64 with Vulkan, RTX 5070 Ti and driver 617.42, rendered the vanilla panda using its local animation library and default CLI rendering path. Each run used a fresh empty working directory and absolute paths for the executable, installation and output.

```powershell
& $exe render shot costume_panda --rwr-dir $rwr -p game/vanilla -a running -t 0.35 -s 384x384 -o "$out/pose.png"
& $exe render sequence costume_panda --rwr-dir $rwr -p game/vanilla -a running --fps 10 --camera oblique -s 256x256 -o "$out/sequence"
```

The local [control manifest](../../../experiments/settings-40/stage5-a77dfbb/control.json) records the model, animation library and seven PNG hashes. The SHA-256 of the concatenated PNG bytes in order from `pose.png` through `sequence/0001.png`–`0006.png` is `4974755cd27b6418455f2137b5fb0cd1ea7e8f55f4fec9bce78884cb342e5a37`. This checks CLI export stability. Interactive Standard outline changes have their own visual review.

**Deployment and export results.** Both standalone debug builds ran from empty working directories without a loose settings file. `view --no-settings` with an intentionally empty installation reached the expected discovery failure after resolving defaults, before opening a window. Both builds also completed the headless exports above. The [default comparison](../../../experiments/settings-40/stage5-a77dfbb/default-deploy.json) and [compute-enabled comparison](../../../experiments/settings-40/stage5-a77dfbb/compute.json) matched all seven control files byte for byte. Both use the default CLI renderer. Enabling the feature does not select Ultra for exports. Logs and rebuildable captures are under `target/settings-40/stage5-a77dfbb/`.

**Workspace results.** Ran `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked`, `cargo test --workspace --locked` and `cargo clippy --workspace --all-targets --locked -- -D warnings`. Repeated the build, tests and lint checks with `--features compute-rasterisation`. Formatting and both all-target checks passed. The README example parses as TOML with matching keys and types.

| Build | Passed | Failed | Ignored | PNG matches |
| --- | ---: | ---: | ---: | ---: |
| Default | 680 | 0 | 253 | 7/7 |
| Compute enabled | 683 | 0 | 266 | 7/7 |

Strict Clippy failed in both builds on existing `map(...).unwrap_or_default()` calls in `rwr_catalog/src/discovery/roots.rs:95` and `rwr_catalog/src/lib.rs:106`. The separate `cargo clippy -p rwr_catalog --no-default-features --all-targets --locked -- -D warnings` also flagged an assertion in `discovery/steam.rs:147`. The catalogue is unchanged from `ca98e3d`. Application-only Clippy with `--no-deps` completed with existing warnings.

**Checkpoint D** — The user signed off on 28 December 2026. The existing Clippy findings remain open. Deployment checks ran on Windows. Linux and macOS file locations were checked against Bevy source only.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Format and scope | `b6e17a0` · Both loaders and B/C fixtures passed the final checks. Formatting and strict Clippy passed in the isolated project. | [Approved 27 December 2026](#checkpoint-a-decision) · C with Serde, Bevy resources, Local storage, Apply-only saves and viewer-only recovery. |
| B · Persistence | `ee743cc` · [First save and verification](#checkpoint-b-evidence) | Approved 28 December 2026 · Retain C, explicit Apply, resets and conflict protection. |
| C · Menu | Based on `ee743cc` · [Tests and manual checklist](#checkpoint-c-evidence) | Approved 28 December 2026 · Top-right cog and F10 retained. Stage 4.5A next. |
| 4.5 · Scope | After `b60a5f4` · 28 December 2026 | Approved the globe as sole language picker, one-second debounced saves with exit flush, C/G as the only remembered toggles, and nested TOML for Appearance. The dialog still requires Apply. |
| D · Release | Based on `a77dfbb` · [Stage 5 evidence](#stage-5-evidence--based-on-a77dfbb) | Approved 28 December 2026 · Archive Plan 40 and squash merge the viewer settings branch. |
