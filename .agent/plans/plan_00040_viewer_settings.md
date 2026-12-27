# animatrwr — Viewer settings and in-app tuning

**Status** — Proposed · Planning only · Baseline `f5fa5db`

Ship a working viewer with all defaults embedded. Let users keep a small, readable file containing only their changes. A fresh installation should run without a settings directory. A later in-app menu should preview, save and reset the same preferences that users can edit by hand.

## Progress

| Stage | Deliverable | Review |
| --- | --- | --- |
| [1](#stage-1--compare-options-and-agree-on-scope) | Compare formats, paths and first settings | Next · A |
| [2](#stage-2--embed-defaults-and-resolve-startup) | Typed settings and read-only startup | Pending |
| [3](#stage-3--save-only-differences) | Safe writes, reset and recovery | Pending · B |
| [4](#stage-4--add-the-settings-menu) | Localised controls and live preview | Later · C |
| [5](#stage-5--verify-and-document) | Upgrade, isolation and deployment checks | Later · D |

## Recommended behaviour

**First launch.** Load an embedded `settings.default.toml` using `include_str!`. An absent user file is normal. Reading settings, launching with flags or quitting without edits creates nothing.

**First save.** If the user disables VSync and changes the near-camera fade range, the entire proposed `%LOCALAPPDATA%\animatrwr\settings.toml` could look like this.

```toml
schema_version = 1

[display]
vsync = false

[camera]
fade_range = [16.0, 30.0]
```

Only the schema version is metadata. `fade_range` is one pair of distances in world units, hidden then opaque. Storing the range does not enable the effect or select a renderer. The [current shared range](plan_00039_compute_camera_fade.md#shared-1530-unit-range) is 15–30. Other preferences keep following the shipped defaults.

**Next launch.** Load the embedded defaults, overlay validated user changes, then apply explicit command-line choices for this session. A new default takes effect on upgrade wherever the user has no override. Reset removes the selected override so it follows future defaults again.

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
    M -->|Cancel| R
    M -->|Save| W[Validate and write differences from defaults]
    W -->|Success| P
    W -->|Failure| M
```

Keep **saved intent** separate from **active values**. If a user saved High, starts with `--graphics medium` and changes only VSync, High remains saved. If a device falls back to Low, never save that fallback over High. Show why a setting differs from its active value.

## Stage 1 — Compare options and agree on scope

| Decision | Options and trade-offs | Recommendation |
| --- | --- | --- |
| Format | TOML supports named groups and comments. JSON is widely supported but lacks standard comments. RON maps naturally to Rust types and can expose Rust-specific syntax. | TOML with Serde. Compare typed decoding plus [toml_edit](https://docs.rs/toml_edit/latest/toml_edit/) for preserving comments against a simpler generated file. |
| Defaults | A typed Rust default is simple. An embedded TOML file doubles as an editable example. A loose file adds a deployment dependency. | Use one embedded, commented TOML source for viewer defaults. Validate it in tests. Keep Clap and the UI aligned with the embedded values. |
| Windows location | Local keeps machine-specific choices on one PC. Roaming suits portable preferences where profile roaming is configured. Two files add merge and reset rules. | Start with one Local file. Revisit portability if users want language and accessibility choices shared across machines. |
| Saving | A complete snapshot freezes old defaults. Sparse overrides follow updates. Autosaving every slider movement causes avoidable writes. | Save only deliberate edits on **Apply**. Use temporary preview while editing. No writes on startup or exit. |

Use the platform’s local configuration directory. Evaluate [BaseDirs::config_local_dir](https://docs.rs/directories/latest/directories/struct.BaseDirs.html#method.config_local_dir) plus `animatrwr/settings.toml`. Check the exact resulting path because [ProjectDirs](https://docs.rs/directories/latest/directories/struct.ProjectDirs.html#method.config_local_dir) adds a `config` directory on Windows.

| Platform | Proposed location |
| --- | --- |
| Windows | `%LOCALAPPDATA%\animatrwr\settings.toml` |
| Linux | `$XDG_CONFIG_HOME/animatrwr/settings.toml` or `~/.config/animatrwr/settings.toml` |
| macOS | `~/Library/Application Support/animatrwr/settings.toml` |

- [ ] Inventory [viewer arguments](../../src/cli/view.rs), [graphics selection](../../src/cli/graphics.rs), [window setup](../../src/main.rs), language, VSync and [camera tuning](../../src/plugins/viewer/camera.rs). Record current defaults and which changes need a restart.
- [ ] Start with VSync, language and camera fading as a small pilot. Consider window mode, size, graphics profile, camera speeds and [accessibility](plan_00026_viewer_accessibility.md#stage-7--save-preferences-and-verify-behaviour) next. Keep the current session’s model, clip, playback time, transient effects, paths and benchmark parameters out of the first schema.
- [ ] Compare a documented manual override file with an optional `settings` command for showing the path, printing defaults and validating edits before the menu exists. Decide whether a recovery flag such as `--no-settings` is useful.
- [ ] Check direct dependencies, available workspace features and release footprint. Prototype parsing and round-tripping a commented document in a temporary directory.

**Checkpoint A** — Agree on TOML, Local versus Roaming, the first settings, comment preservation, save triggers and CLI escape hatches before integrating storage.

## Stage 2 — Embed defaults and resolve startup

- [ ] Keep storage, validation and preference resolution in `animatrwr`. Use a complete typed default, a sparse override with optional fields and a resolved view. Keep filesystem access injectable. Use typed `thiserror` errors with paths and sources.
- [ ] Keep [CLI parsing](../../src/cli.rs) independent of disk access. Resolve preferences only for the default viewer and `view`, before constructing the window or configuring the renderer. Preserve explicit flag presence through conversion. Reuse Clap’s `ValueSource` or optional arguments so implicit `auto` and `false` cannot mask saved settings.
- [ ] Provide a way to override saved booleans in either direction for one launch. Validate the merged request. Explicitly conflicting flags remain errors. If saved fade is incompatible with a temporary profile, explain the inactive effect and retain the preference.
- [ ] Keep `benchmark` and its aliases, `render`, `packages`, help, version and automated fixtures independent of user files. Interactive LAB BENCH entered with X shares the viewer’s settings.
- [ ] Pass validated values to Bevy resources and components. Keep the renderer independent of the file format. For fade tuning, validate finite distances with `0 ≤ hidden < opaque`. Review overlapping fades before allowing ranges beyond half the grid spacing. Preserve existing plugin behaviour for other consumers.
- [ ] Test missing, partial, malformed and newer files. Fall back safely with one actionable diagnostic. Preserve the original bytes and block automatic rewrites on load errors. Test explicit `--graphics auto` versus an omitted profile.

## Stage 3 — Save only differences

- [ ] Compare the edited preferences with the current embedded defaults. Store semantic choices such as `system` language or `auto` graphics rather than the detected locale or GPU path. Never serialise transient CLI, preview or fallback values.
- [ ] Create the directory lazily. Write to a temporary sibling and replace the previous file safely on each supported platform. Test interrupted writes, read-only paths and a second process editing the file. Preserve the previous valid file on failure.
- [ ] Reset one field, a section or all preferences. Remove an empty app-owned file when the last override disappears. Preserve unknown keys and user comments. Never delete the directory or unrelated files.
- [ ] Keep schema migrations versioned independently of crate releases. Exercise added, renamed and retired keys, older executables seeing a newer schema and a changed default. Avoid destructive recovery without explicit consent.

**Checkpoint B** — Demonstrate first launch, one saved edit, restart, a temporary CLI override, upgrade and reset using disposable directories. Review the actual TOML before UI work.

## Stage 4 — Add the settings menu

- [ ] Follow the [viewer guide](../../docs/viewer-development.md). Add a Feathers settings dialog reachable from both views through a shared Enhanced Input action. Use existing modal focus, keyboard navigation, Fluent labels and accessible descriptions.
- [ ] Begin with the pilot settings. Show values, units, inherited defaults and per-field reset. Use a paired fade control with a numerical readout. Preview safe changes live and label restart-only settings. Keep the camera pose and playback state.
- [ ] **Apply** validates and saves once. **Cancel** or Esc restores the pre-dialog state. Explain session overrides. On write failure retain the draft and offer retry or cancel. Route feedback through existing notifications.
- [ ] Decide whether ordinary hotkeys should ever persist changes. Initially leave them session-only. Coordinate keyboard-only reset, reduced motion and message timing with Plan 26.

**Checkpoint C** — Review the menu in single view and LAB BENCH, including keyboard-only operation, the expanded locale, cancel, failed saves and restart.

## Stage 5 — Verify and document

- [ ] Run workspace formatting, locked checks, tests and Clippy. Use isolated config roots and prove tests never consult the developer’s preferences. Repeat with and without compute rasterisation.
- [ ] Compare unchanged default startup and deterministic exports against the baseline. Test launching the executable from another working directory without a loose defaults file. Confirm timed benchmarks ignore saved tuning.
- [ ] Document paths, precedence, defaults, examples, reset and recovery in the README. Leave interactive `cargo dev` verification to the user.

**Checkpoint D** — Confirm deployment, compatibility and recovery. Review remaining platform limitations before archiving.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Format and scope | | |
| B · Persistence | | |
| C · Menu | | |
| D · Release | | |
