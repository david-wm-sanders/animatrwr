# animatrwr — Typed Fluent internationalisation

**Status** — Planned · I1 next · Bevy 0.20.1 · `bevy_fluent_typed` 0.5.0 · Starting revision `0668eda`

Localise the viewer, interactive LAB BENCH and visible benchmark progress. Ship British English first. Use an expanded test language to catch layout problems while building the [Feathers interface](plan_viewer_ui.md).

## Progress

See the [combined roadmap](plan_ui_and_i18n.md) for the stage order and the [shared delivery schedule](plan_viewer_ui.md#shared-delivery-schedule) for progress. Record translation evidence here, controls in the [Enhanced Input plan](plan_enhanced_input.md) and visual results in the viewer plan. Stop for joint approval at each letter.

| Stage | Deliverable | Input integration | Shared review | Status |
| --- | --- | --- | --- | --- |
| [I1](#i1-fluent-foundation) | Build integration and a typed message | Independent of E1 | A · Foundations | Next |
| [I2](#i2-language-selection) | Catalogue, language choice and first translated tooltip | E2 colour action | B · First integrated control | Pending |
| [I3](#i3-typed-presentation) | Structured state, typed messages and formatting | E3 descriptors | C · Visual language | Pending |
| [I4](#i4-viewer-coverage) | HUD and controls, picker, progress and notices | E4 controls, E5 picker, E6 transitions | D · Main interface, E · Search, F · Localisation stress test | Pending |
| [I5](#i5-validation-and-contributor-guide) | Layout tests, translation checks and documentation | E6 stress tests, E7 audit | F · Localisation stress test, G · Final acceptance | Pending |

## Translation boundaries

| Content | Treatment |
| --- | --- |
| HUD, help, tooltips, accessible labels, picker, loading, notifications and on-screen errors | Translate complete messages inside `animatrwr`. |
| Timed LAB BENCH | Translate its read-only on-screen progress. Preserve workload, stage identity, output columns, numeric conventions and terminal reports. |
| Models, clips, package keys, library names, user queries, paths and filenames | Pass through as data. Preserve casing and spelling. |
| Keyboard bindings and mouse gestures | Take primary shortcuts, aliases and modifiers from the [action map](plan_enhanced_input.md#context-and-action-map). Translate descriptions around those values. Keep custom input IDs internal. |
| Photographrwr | Translate viewer F12 notices. Keep headless commands, diagnostics and image naming unchanged. |
| Terminal and logs | Keep CLI help, argument errors, discovery reports, stdout, stderr and CSV in English. |
| Workspace libraries | Keep `rwr_data`, `rwr_catalog`, `bevy_rwr_assets` and `bevy_voxel_anim` independent of Fluent. Translate application-owned context around technical details. |

## I1 Fluent foundation

Use the application's [root manifest](../../Cargo.toml) for both dependency entries. Merge the following into the existing package sections. Retain `bevy = { workspace = true, ... }` and the explicit feature list. [E1](plan_enhanced_input.md#e1-foundation) enables scenes and [U2](plan_viewer_ui.md#u2-theme-and-bsn) adds Feathers.

```toml
[dependencies]
bevy_fluent_typed = { version = "0.5.0", features = ["codegen"] }

[build-dependencies]
bevy_fluent_typed = { version = "0.5.0", default-features = false, features = ["build"] }

[package.metadata.localization]
catalog = "assets/localizations/localization.toml"
```

- [ ] Confirm the toolchain meets the crate's Rust 1.97.1 minimum. Update the lockfile and inspect the resolved feature graph for a single Bevy release family. Check regular and dynamic-linking builds.
- [ ] Add a root `build.rs` returning `bevy_fluent_typed::build()` as `std::process::ExitCode`. Declare the generated module once with `bevy_fluent_typed::translations!(mod texts);` inside the application's viewer localisation module.
- [ ] Create the manifest and an initial British English HUD message. Use the generated `texts::embed_manifest!()` with `LocalizationPlugin::<texts::Translations>` so the executable can run without a loose translations directory.
- [ ] Register the runtime once through the [viewer plugin](../../src/plugins/viewer/mod.rs) after asset setup. Keep inventory commands and headless capture independent of locale detection and runtime loading. Add the minimal resources required by windowless viewer tests.
- [ ] Exercise the first generated accessor in a small automated test and the existing loading label. Wait for the requested scope to become ready. Keep camera, catalogue loading and animation independent of translation readiness.
- [ ] Check `cargo check --workspace --all-targets --locked`, strict workspace Clippy and the existing viewer tests. Verify a missing variable or malformed FTL fails the validation fixture with a useful diagnostic.

**Checkpoint A** — Record dependency versions, build evidence, the first rendered English message and the result of running the executable from a different working directory. Review alongside [U1](plan_viewer_ui.md#u1-window-management).

References — [Published 0.5.0 setup and embedding](https://docs.rs/crate/bevy_fluent_typed/0.5.0/source/README.md) · [Typed messages in BSN](https://docs.rs/crate/bevy_fluent_typed/0.5.0/source/docs/bsn.md).

## I2 Language selection

### Catalogue layout

Keep source and default language aligned. Use one leaf file per interface area and introduce each leaf with its first working message.

```toml
source-language = "en-GB"
default-language = "en-GB"
translations-directory = "translations"
```

```text
assets/localizations/
├── localization.toml
└── translations/
    ├── en-GB/
    │   ├── hud.ftl
    │   ├── controls.ftl
    │   ├── camera.ftl
    │   ├── search.ftl
    │   ├── packages.ftl
    │   ├── benchmark.ftl
    │   ├── notifications.ftl
    │   └── settings.ftl
    └── en-XA/
        └── … matching expanded test messages
```

Use `en-XA` as a deliberate layout fixture. Accentuate and expand visible words by roughly 30–50%, bracket the result and leave variable names, Fluent expressions, key labels and interpolated data intact. Keep paired fixtures under review as English messages change.

### Startup and live changes

```mermaid
flowchart TD
    A[Viewer startup] --> B{Explicit --language?}
    B -->|Yes| C{Supported tag?}
    C -->|No| D[CLI error with available languages]
    C -->|Yes| E[Request chosen locale]
    B -->|No| F[Read system language preferences]
    F --> G{Supported match?}
    G -->|Yes| E
    G -->|No| H[Use en-GB]
    H --> E
    E --> I[Publish ready translations]
    I --> J[Session language picker]
    J --> K{Requested locale ready?}
    K -->|Yes| I
    K -->|Failed| L[Keep current locale and show notice]
```

- [ ] Add `--language <locale>` to [CLI parsing](../../src/cli.rs) for interactive and timed viewer startup. Reject it for terminal-only inventory, checks and headless rendering. Report invalid explicit choices in English with available tags.
- [ ] Put language negotiation in a pure function tested with supplied preference lists. Read the system preferences once through `sys-locale` in the application. Normalise case and underscores, prefer exact matches, then a unique supported language match. Map English variants to `en-GB` while it is the sole public English locale.
- [ ] When no system preference matches, use `en-GB`. Never select `en-XA` automatically. Restrict explicit selection and listing of the pseudo-locale to debug builds and tests. Verify that normal release builds neither offer nor accept it.
- [ ] Choose the initial locale before the viewer requests translated text. Keep the language selector visible with the current language's own name. Disable switching when only one public language is available and omit interactive settings during timed runs.
- [ ] Implement the session-only picker with Feathers in U5. Use the generated locale values and Fluent's `set_locale` flow. Retain the active language during preparation. On failure keep the previous language and display a translated notice. Persist no preference.
- [ ] Exercise the switching path programmatically before the picker exists. Bind the first tooltip and state label to [E2's colour action](plan_enhanced_input.md#e2-one-action-end-to-end) on the [C button prototype](plan_viewer_ui.md#u2-theme-and-bsn). Confirm a language change refreshes both without changing the colour mode or registering new bindings.

```powershell
cargo dev -- --language en-GB
cargo dev -- --language en-XA --window-size 1280x720
```

**Checkpoint B** — Compare the same C button in English and expanded text. The translated description changes while the icon, shortcut and colour state remain stable. Record the locale matching and unsupported-tag tests.

## I3 Typed presentation

Store facts in viewer resources and translate them at the display boundary. A pending operation must survive a language change without being restarted.

```mermaid
flowchart LR
    A[Viewer state and operation results] --> B[Typed presentation values]
    B --> C[Generated Fluent accessors]
    D[Active language] --> C
    D --> E[Number and unit formatting]
    E --> C
    C --> F[BSN text, tooltips and accessible names]
    A --> G[Existing English logs and CSV]
```

- [ ] Bind fixed labels using `Localized<Text, Scope>` in `bsn!` scenes. For changing values, use generated scope accessors and refresh on relevant state or language changes. Give each text target one writer.
- [ ] Map [E3's action IDs](plan_enhanced_input.md#e3-contexts-and-dispatch) to typed descriptions, state variants and disabled reasons for [U3](plan_viewer_ui.md#u3-actions-and-focus). Accept shortcut tokens as message arguments. Keep binding definitions and key combinations out of FTL. Never dispatch actions by translated text.
- [ ] Replace preformatted viewer strings with small typed values for benchmark phase and counts, package progress, selection errors and photograph results. Preserve timing, cancellation and notification expiry independently of the text.
- [ ] Use complete messages with named arguments and generated argument types. Keep numeric values available for singular and plural selection. Test zero, one and several models or rejections.
- [ ] Own number formatting in the application. Preserve English grouping, one decimal for FPS, two for milliseconds and two for reduction percentages. Apply the same conventions in the test language and keep formatting out of machine-readable output.
- [ ] Split dynamic counters from stable labels. Refresh FPS independently, retain the benchmark's progress throttling and avoid reformatting unchanged rows or requesting translations every frame.
- [ ] Represent expected application failures as translated categories with parameters. Preserve technical details from library and OS errors verbatim where useful and keep the complete original diagnostic in logs. Avoid interpreting English error strings as identifiers.

**Checkpoint C** — Exercise the colour, photograph, playback and hollowing prototypes in both languages. Check pressed, disabled and active descriptions, plural fixtures, key aliases and the absence of duplicate text updates.

## I4 Viewer coverage

### D · HUD and controls

- [ ] Migrate [HUD](../../src/plugins/viewer/ui/hud.rs) loading, model and animation positions, playing or paused state, package and library origin, FPS, timing, voxel counts and reduction. Preserve actual names and indices.
- [ ] Translate every tool group, action, accessible name, hover and focus tooltip, camera hint, F1 help entry and language setting. Cover differences between orbit and grid controls, especially M and Q/E.
- [ ] Translate all hollowing variants and current states, keeping the separate full-detail and filtered count formats. Verify `Voxels: 522,838 gpu / 562,443 src (7.04%)` in British English using a fixed formatting fixture.
- [ ] Switch language from the live interface without changing camera, playback time, pause, loop, colour mode, selected model, active catalogue or the current grid. Test both visible and hidden HUD refreshes.

**Checkpoint D** — Compare single and grid views against [U5](plan_viewer_ui.md#u5-main-interface). Check that every icon has a meaningful description and all applicable shortcut badges remain visible.

### E · Search and package changes

- [ ] Translate [search](../../src/plugins/viewer/ui/search.rs) tabs, titles, hints, empty results, category labels and keyboard guidance. Preserve typed input, IME composition, focused choice and scroll position when visible labels refresh. Check that [E5](plan_enhanced_input.md#e5-picker-and-modal-input) keeps its active context throughout the refresh.
- [ ] Keep search and sort keys independent of translated display labels. Preserve model names, clip names, package keys and existing origin searches. Keep numeric aliases and package resolution rules unchanged.
- [ ] Translate [package rows](../../src/plugins/viewer/ui/search/packages.rs), origin and active markers, library requirements, previous-choice suggestions and rejection summaries. Preserve explicit confirmation.
- [ ] Translate [replacement progress](../../src/plugins/viewer/switch.rs), including startup wait, scanning, loading, file counts, cancellation and failure. Ensure a change of language cannot publish a cancelled catalogue, discard an error or reload the inventory.

**Checkpoint E** — Run the same searches and selections in both languages. Test a locale change during a pending library choice and a pending load using the test harness. Compare selected identities, visible rows and outcome with [U6](plan_viewer_ui.md#u6-search-and-selection).

### F · Remaining messages

- [ ] Translate visible [benchmark progress](../../src/plugins/viewer/benchmark.rs) for loading, warmup, playback, pause and transitions. Keep the timed workload and terminal CSV schema stable.
- [ ] Translate [F12 notices](../../src/plugins/viewer/photo.rs), including success paths and failure context. Confirm changing languages during a notice preserves its remaining lifetime and the exact output path.
- [ ] Cover embedded fallback, missing assets and spawn failures. Audit viewer-facing string literals and debug enum formatting. Record any deliberately untranslated technical values.

**Checkpoint F** — Review the expanded interface using the matrix below, [E6 transition tests](plan_enhanced_input.md#e6-transition-and-language-tests) and [U7 visual checks](plan_viewer_ui.md#u7-refinement-and-verification).

## I5 Validation and contributor guide

### Layout and language tests

| Scenario | Expected result |
| --- | --- |
| System English, unsupported locale, unavailable OS preference | British English appears without configuration |
| Explicit supported or invalid locale | Valid override wins. Invalid input reports available languages before a window opens |
| Test language in release or OS preferences | Hidden from the release picker, rejected as an explicit release choice and never selected automatically |
| Repeated live changes, including a failed request | Previous content stays readable until replacement succeeds. Viewer state survives |
| Fullscreen, 1280×720, 800×600 and high DPI | No overlapping badges, trapped focus, clipped actions, missing accents or unreadable notices |
| Long Workshop key, Unicode name, long file path | Original values survive formatting. Full values remain accessible |
| Launch outside the repository with no loose FTL files | Embedded translations and fallback character remain usable |
| Timed benchmark, package CLI and headless export | Terminal output remains English. Image naming and CSV format stay stable |

- [ ] Compare required files, message identifiers, argument names and types across every catalogue. Include negative fixtures for missing keys, mismatched arguments and invalid syntax. Exercise the generated API in tests.
- [ ] Update [viewer tests](../../src/plugins/viewer/tests.rs) to check structured values, specific text targets and representative rendered messages. Remove assumptions that all HUD lines belong to one `Text` entity.
- [ ] Run the [shared verification commands](plan_viewer_ui.md#u7-refinement-and-verification) and check that standalone workspace libraries do not depend on Fluent. Exercise `cargo dev` and a release build with the final catalogue.
- [ ] Add contributor instructions to the [development documentation](../../README.md#development) covering tags, file layout, typed arguments, plural cases, pseudo-locale maintenance, visual review, supported fonts and testing from a portable build.
- [ ] Document how to add a real language, validate coverage and expose its native name. Explain English fallback, CLI precedence and the session-only picker.

**Checkpoint G** — Review translation coverage, glyph or formatting limitations and contributor guidance alongside [E7](plan_enhanced_input.md#e7-final-verification) and [U7](plan_viewer_ui.md#u7-refinement-and-verification). Archive all three plans and the roadmap together after approval.

## Review log

| Checkpoint | Revision | Languages, evidence and findings | Decision |
| --- | --- | --- | --- |
| A · Foundations | | | |
| B · First integrated control | | | |
| C · Visual language | | | |
| D · Main interface | | | |
| E · Search | | | |
| F · Localisation stress test | | | |
| G · Final acceptance | | | |

## Future possibilities

- Add real translations with native-speaker review, locale-specific numbering and plural categories. Evaluate dedicated formatters when a second public locale needs them.
- Assess font fallback, redistribution licences, text shaping, bidirectional text and mirrored layouts before adding scripts that require them.
- Explore external translation packs, translator previews and saved preferences separately from the embedded, session-only workflow.
- Revisit terminal localisation independently while protecting script-facing output, command names and stable diagnostics.
