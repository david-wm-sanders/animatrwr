# Viewer controls and localisation

The [viewer](../src/plugins/viewer/) owns Enhanced Input bindings, Feathers UI and Fluent messages. Keep those dependencies in the application. Package commands and Photographrwr headless exports return before the viewer starts. Keep terminal diagnostics and CSV output in English.

Viewer rendering paths and live visibility diagnostics are built in. Only the [offline visibility tools](../tools/voxel-visibility/README.md) require `visibility-probe`. See the [renderer architecture](../crates/bevy_voxel_anim/docs/render-architecture.md) for eligibility and fallback.

## Input and focus

[Enhanced Input registration](../src/plugins/viewer/input.rs) attaches eight contexts to one controller. In PreUpdate, `sync_activity` chooses the contexts after picking and focus dispatch. Buttons and held movements supply custom inputs before Enhanced Input runs. Collect actions after `EnhancedInputSystems::Apply`. In Update, recheck availability after search and before dispatching shortcuts. This prevents a selection or view switch from applying an old command to the new scene.

| Context | Responsibility |
| --- | --- |
| Interactive | Shared controls including X, F, F1, F11 and the quit request |
| Playback | Clips, stepping, play and loop |
| SingleView | Model selection and F12 |
| GridView | Pointer capture, speed buttons and axis snaps |
| CameraInput | Held directions, modifiers, right drag and wheel motion |
| Toolbar | Focused button activation, including Space before playback |
| Picker | Modal navigation, selection, cancellation and scrolling |
| Menu | Help, language, surface opacity, settings and quit dialogs |

Search and dialogs have exclusive ownership. Native text input handles typing, clipboard and IME. The [picker](../src/plugins/viewer/input/picker.rs) preserves key order, repeats for navigation and Shift+Tab. Quit requires a fresh Y or a deliberate click on Yes. An unrelated key cancels, even when Y arrives in the same frame. On focus loss or a timed run, all interactive contexts switch off. Timed LAB BENCH independently aborts on a fresh key press.

Panels block wheel input and new camera drags. Once a right-drag is moving the camera, it continues across panels and suppresses hover help until release. The [motion adapter](../src/plugins/viewer/input/motion.rs) prevents held directions leaking into a new context. [Camera systems](../src/plugins/viewer/camera.rs) use the resulting frame. Keep a single owner for each gesture.

Apply [movement rates](../src/plugins/viewer/settings/movement.rs) in the camera controllers after input collection. Keys and buttons already supply elapsed seconds. Wheel steps and pointer deltas are independent of elapsed time and Shift. In LAB BENCH the wheel adjusts the session multiplier on top of the saved walking speed. Keep the camera pose and multiplier intact when applying settings.

The [opacity panel](../src/plugins/viewer/ui/tools/menu/opacity.rs) uses Feathers activation and slider changes for both keyboard and pointer input. It sends `OpacityAction` messages to the [viewer clock](../src/plugins/viewer/opacity.rs). Refresh widget values from that clock after `UpdatePreview` so automatic progress never triggers a manual scrub.

## Maintain viewer settings

The [user guide](../README.md#viewer-settings) lists file locations, preview behaviour and recovery. The viewer embeds [settings.default.toml](../assets/settings.default.toml) at compile time. Rebuild after edits. Distribution requires no loose TOML file. Only interactive startup resolves Bevy’s `preferences_dir()/animatrwr/settings.toml` under Local AppData, the Linux config directory or macOS Preferences. Package commands, CLI rendering and timed benchmarks skip lookup entirely.

Resolve each field in order from embedded defaults, then saved overrides, then explicit launch flags. A reset removes the override so the next release can change the default. Preserve explicit overrides even when they match the current default.

The [settings menu](../src/plugins/viewer/ui/tools/menu/settings.rs) is available when the interactive host supplies `ViewerSettings`. Keep saved preferences, explicit launch overrides and the live preview separate. Start each edit at `Edit::Keep`. Use `Edit::Set` for an explicit choice and `Edit::Reset` to inherit future defaults. Only Apply commits the draft. Dismissal rolls back the preview and Reset tabs covers just the fields in the menu.

Send [`Remember`](../src/plugins/viewer/settings/autosave.rs) from deliberate bone colour and skeleton actions or after a globe choice succeeds. Observing resource changes would also pick up startup and capture setup. The queue waits one second in real time after the last action and flushes on normal exit. Apply merges pending choices into the same sparse write. Timers and exit never include a draft. Keep the shared writer’s checks for external edits and blocked files.

The [interactive request](../src/cli/view.rs) loads the settings document once before graphics validation. Pass that same snapshot to the viewer. The graphics button edits the next launch, while the active label uses completed camera reports. Each [settings tab](../src/plugins/viewer/ui/tools/menu/settings/widgets.rs) keeps its own scroll area and last focused field. Keep Apply, Cancel and errors outside the tab pages.

Use the same bounds for sliders, TOML validation and saving. The [Interface controls](../src/plugins/viewer/settings/feedback.rs) preview a live `Feedback` resource. Keep the statistics preference independent of H and the globe independent of Reset interface. The timing samples use the popup fade curve and real time, including while paused. Leave error feedback readable even at the shortest notice setting.

Keep [Playback](../src/plugins/viewer/settings/playback.rs) edits in the draft until Apply. Set the rate on existing and newly spawned players. Leave the requested startup timestamp and paused frame steps in their original units. Both clip shortcuts and search use [the same transition duration](../src/plugins/viewer/controls.rs). Restore looping and start paused once at launch because enabling looping can restart a finished clip.

The [Appearance tab](../src/plugins/viewer/settings/appearance.rs) previews the clear colour, selection glow and shared outline settings. Keep Standard pixel limits and glow preferences stored when Classic is active. The [viewer glow](../src/plugins/viewer/glow.rs) follows the current actor or its catalogue index in interactive LAB BENCH. Evaluate the radius after camera and transform updates so F12 can freeze the style with the ink, thickness and pixel limits in `Last`. Keep timed benchmarks and CLI exports independent of viewer preferences.

### Add a preference safely

1. Add a commented default and a typed field in the [settings document](../src/plugins/viewer/settings.rs). Tables merge recursively, including `[outlines.standard]`. Arrays such as `fade_range` replace a whole value. Validate the merged document even for inactive settings.
2. Extend `pinned()`, [edits and assignments](../src/plugins/viewer/settings/edit.rs), reset scope and draft resolution together. The first save comments out inherited fields. Later saves splice only edited spans. Preserve unknown keys and notes. Refuse ambiguous structural edits to inline or dotted tables.
3. Add the controls, both Fluent locales and a rollback snapshot for any preview. Display previews window and sync settings, with graphics deferred until restart. Camera previews fade controls and applies movement rates on save. Keep active device fallbacks and CLI choices out of the writer.
4. Test first launch, upgrade, explicit defaults, reset, malformed files and external edits with a temporary root. Exercise [CLI routing](../src/cli/tests.rs) with a failing lookup closure for commands that must bypass preferences. Pass `--no-settings` to viewer subprocess fixtures. On Windows, Bevy reads a known folder directly, so changing the `LOCALAPPDATA` environment variable alone cannot isolate a test.

An invalid document or unsupported schema blocks writes until repaired and reloaded. A file changed since launch needs a restart to pick up the other edit. A transient write failure keeps the draft available for retry. [Publication](../src/plugins/viewer/settings/save.rs) uses a temporary sibling and locks the final comparison and replacement.

## Add a control

Follow `Control::Colours` for a discrete toggle.

1. Define a typed action and a stable `Control` in [input.rs](../src/plugins/viewer/input.rs). Supply keys, aliases, badge and availability. Register the keyboard and custom button binding together in the appropriate context in `spawn_controller`. For a held control, use the motion adapter.
2. Consume the validated frame once in the owning system. Keep buttons and keys on the same route. The active scene and selection determine availability.
3. Place the button with `bsn!` in [layout.rs](../src/plugins/viewer/ui/tools/layout.rs). Add a cached procedural [icon](../src/plugins/viewer/ui/tools/icons.rs) and map it to the control in [presentation.rs](../src/plugins/viewer/ui/tools/presentation.rs). Supply the translated title, state and disabled reason. Preserve the badge hit area, Tab order and small-window layout.
4. Add the action to the appropriate [F1 reference](../src/plugins/viewer/ui/tools/menu.rs) and the [README controls](../README.md#viewer-controls). Use `Control::shortcut` for the binding and a typed message for the label. Document any shared help entry in the coverage test.
5. Exercise the key, button, disabled state and modal or focus transitions in [viewer tests](../src/plugins/viewer/tests.rs) and [tool tests](../src/plugins/viewer/ui/tools/tests.rs). Send press and release messages through PreUpdate. Check focus, presentation and the actual component that changed.

## Add messages or a language

[localization.toml](../assets/localizations/localization.toml) sets the source and default to `en-GB`. [build.rs](../build.rs) generates typed accessors. [i18n.rs](../src/plugins/viewer/i18n.rs) embeds the catalogue, so rebuild after any FTL edit.

### Find and translate a message

Start with [controls.ftl](../assets/localizations/translations/en-GB/controls.ftl) for buttons and help, [hud.ftl](../assets/localizations/translations/en-GB/hud.ftl) for status and notices, or [picker.ftl](../assets/localizations/translations/en-GB/picker.ftl) for search and selection. Each file opens with a `###` description. Search for a `##` heading or the message ID. For example, the LAB BENCH total in `hud.ftl` appears under this heading.

```ftl
## LAB BENCH — Model total

# Counts every spawned character in the grid, including off-screen characters.
# $count (Number)
grid-model-count = { $count ->
    [one] LAB BENCH ({ $count } model)
   *[other] LAB BENCH ({ $count } models)
    }
```

Translate the wording in the matching locale file. Keep `grid-model-count` and `$count` stable. Use the language’s plural categories, mark one default branch with `*` and test zero, one and several. Keep paths, names, shortcut keys and technical diagnostics as data.

### Add or rename a message

1. Add the message under the same heading in every locale. Use a short, lowercase kebab-case ID that names the feature and action, such as `camera-orbit-left`. Put a `#` note immediately above the message when the context is easy to miss.
2. In `en-GB` only, put each argument declaration after the note with no blank line before the message. Use `Number` for plural selection and `String` for preformatted values such as the digit-separated `voxel-count`.
3. Call the generated method or use a typed `Localized` binding. For example, `grid-model-count` becomes `msg_grid_model_count(count)`. Refresh existing text on language changes while preserving the selection, inputs, camera, animation and notification deadline.

Keep IDs stable when the wording changes. If a rename is necessary, search for both the Fluent ID and its Rust method, including tests and string fixtures. Check which module each caller uses. Update all locales and callers together, then rebuild and [verify the change](#verify-changes). The build regenerates the methods.

### Show a recoverable error

Keep the [typed error](architecture.md#error-handling) in viewer state until the UI chooses a Fluent message. For example, the [package picker](../src/plugins/viewer/ui/search.rs) matches `SelectionError::AmbiguousPackage` and suggests a unique key when available. Give unknown variants a translated fallback. Log the English diagnostic once where the operation fails. Test that switching language updates the message without retrying or logging again.

### Check the layout and add a language

Update [en-XA](../assets/localizations/translations/en-XA/) with longer accented text and visible delimiters. Keep variables and formatting expressions intact. Check 800×600, 1280×720, fullscreen and high DPI with long Workshop keys, search, help, disabled controls, F12 and LAB BENCH. The bundled Fira Sans and Fira Mono fonts cover the current samples. Check glyphs, clipping, shaping, direction and font redistribution rights before shipping another script.

For a real language, copy the three English modules into a sibling directory named with a canonical BCP 47 tag. Translate the prose, omit English type annotations and set `language-name` to the native name. Rebuild and add the generated locale variant to `native_name` in [i18n.rs](../src/plugins/viewer/i18n.rs). Update language-list and matching tests for the new public locale. Review the result with a fluent speaker.

The CLI override wins at startup, followed by a saved explicit language, the first supported system preference and British English. An exact tag wins over a unique same-language match. Invalid explicit tags report available choices. The globe also offers System language. Remember `system` even if it currently resolves to the displayed locale. A failed load keeps the previous translations and preference. Automatic selection excludes the expanded test locale. Release builds treat a saved `en-XA` as System and omit it from the picker.

## Compare a startup pose with a render

Use the same installed package, model, clip and playback time in both commands. Pass application arguments after Cargo's `--`. Press **Space** to resume the paused viewer.

```powershell
cargo dev --locked -- view costume_panda -a running --paused -t 0.35 --window-size 800x600
cargo run --release --locked -- render shot costume_panda -a running -t 0.35 -s 800x600 -o ./renders/panda-pose.png
```

Compare limb positions. The viewer and renderer frame the character independently. [Playback timing](../src/plugins/playback.rs) applies clip speed once, wraps loops and holds the last pose of a one-shot.

[ViewerStartup](../src/plugins/viewer/catalog/startup.rs) applies the request once the intended catalogue is ready. A temporary demo must leave it pending. Check that the initial pose holds while paused and that changing the model, clip or package does not reapply the startup options.

## Verify changes

```powershell
cargo test --locked --lib i18n
cargo test --locked --lib ui::tools
cargo test --locked --lib ui::search
cargo dev --locked -- --window-size 800x600 --language en-XA
cargo build --release --locked
```

The [catalogue tests](../src/plugins/viewer/i18n/contracts.rs) load every locale, check native names and typed formatting, and reject missing modules, invalid keys, changed variables and broken syntax. Also run the [workspace checks](../README.md#rust-and-clippy-checks).

For a portable Windows check, copy only `target/release/animatrwr.exe` into a new empty directory outside the repository. From that directory run `.\animatrwr.exe --window-size 800x600 --language en-GB --rwr-dir missing-test-dir`. Inspect the embedded character, controls, F picker and F12 notification. The release build must reject `--language en-XA` before opening a window.
