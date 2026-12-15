# animatrwr — Typed Fluent internationalisation

**Status** — I5 verified · G approved · Archived 15 December 2026 · Bevy 0.20.1 · `bevy_fluent_typed` 0.5.0 · Starting revision `0668eda`

Localise the viewer, interactive LAB BENCH and visible benchmark progress. Ship British English first. Use an expanded test language to catch layout problems while building the [Feathers interface](plan_viewer_ui.md).

## Progress

See the [combined roadmap](plan_ui_and_i18n.md) for the stage order and the [shared delivery schedule](plan_viewer_ui.md#shared-delivery-schedule) for progress. Record translation evidence here, controls in the [Enhanced Input plan](plan_enhanced_input.md) and visual results in the viewer plan. Stop for joint approval at each letter.

| Stage | Deliverable | Input integration | Shared review | Status |
| --- | --- | --- | --- | --- |
| [I1](#i1-fluent-foundation) | Build integration and a typed message | Independent of E1 | A · Foundations | Verified |
| [I2](#i2-language-selection) | Catalogue, language choice and first translated tooltip | E2 colour action | B · First integrated control | Verified for B · picker in U5 |
| [I3](#i3-typed-presentation) | Structured state, typed messages and formatting | E3 descriptors | C · Visual language | Approved |
| [I4](#i4-viewer-coverage) | HUD and controls, picker, progress and notices | E4 controls, E5 picker, E6 transitions | D · Main interface, E · Search, F · Localisation stress test | Verified through F |
| [I5](#i5-validation-and-contributor-guide) | Layout tests, translation checks and documentation | E6 stress tests, E7 audit | F · Localisation stress test, G · Final acceptance | F layout verified · G approved |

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

Use the application's [root manifest](../../../Cargo.toml) for both dependency entries. Merge the following into the existing package sections. Retain `bevy = { workspace = true, ... }` and the explicit feature list. [E1](plan_enhanced_input.md#e1-foundation) enables scenes and [U2](plan_viewer_ui.md#u2-theme-and-bsn) adds Feathers.

```toml
[dependencies]
bevy_fluent_typed = { version = "0.5.0", features = ["codegen"] }

[build-dependencies]
bevy_fluent_typed = { version = "0.5.0", default-features = false, features = ["build"] }

[package.metadata.localization]
catalog = "assets/localizations/localization.toml"
```

- [x] Confirm the toolchain meets the crate's Rust 1.97.1 minimum. Update the lockfile and inspect the resolved feature graph for a single Bevy release family. Check regular and dynamic-linking builds.
- [x] Add a root `build.rs` returning `bevy_fluent_typed::build()` as `std::process::ExitCode`. Declare the generated module once with `bevy_fluent_typed::translations!(mod texts);` inside the application's viewer localisation module.
- [x] Create the manifest and an initial British English HUD message. Use the generated `texts::embed_manifest!()` with `LocalizationPlugin::<texts::Translations>` so the executable can run without a loose translations directory.
- [x] Register the runtime once through the [viewer plugin](../../../src/plugins/viewer/mod.rs) after asset setup. Keep inventory commands and headless capture independent of locale detection and runtime loading. Add the minimal resources required by windowless viewer tests.
- [x] Exercise the first generated accessor in a small automated test and the existing loading label. Wait for the requested scope to become ready. Keep camera, catalogue loading and animation independent of translation readiness.
- [x] Check `cargo check --workspace --all-targets --locked`, strict workspace Clippy and the existing viewer tests. Verify a missing variable or malformed FTL fails the validation fixture with a useful diagnostic.

### I1 verification

| Check | Evidence |
| --- | --- |
| Catalogue | [British English HUD](../../../assets/localizations/translations/en-GB/hud.ftl) generates a typed `msg_loading_character()` accessor. The [viewer test](../../../src/plugins/viewer/i18n.rs) verifies the rendered HUD text includes “Loading character…” with the embedded catalogue. |
| Portable launch | Ran a copy of the executable from an empty temporary working directory with `--window-size 800x600 --rwr-dir missing-test-dir`. The embedded Christmas character, HUD and F picker rendered. The executable had no adjacent assets directory. See `target/viewer-ui/i1-portable/`. |
| Invalid catalogue | Ran the compiled build script against an isolated fixture with a missing closing brace. The generator exited 1 and identified `en-GB/hud.ftl`, the position and the missing token. See `target/viewer-ui/fluent-invalid/diagnostic.log`. |
| Workspace | Formatting, locked all-target check and strict Clippy passed. 153 tests passed including doctests. All 12 separately run ignored tests passed, including installed packages, F12 and headless GPU capture. See `target/viewer-ui/verify-a-*.log` and `extra-a-0.log`. |
| Generated Rust | Clippy found 11 diagnostics across six rules in the generated files. Scoped those allowances to the `texts` module generated by Fluent 0.5.0. The rest of the application and the workspace retain the existing policy. |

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

- [x] Add `--language <locale>` to [CLI parsing](../../../src/cli.rs) for interactive and timed viewer startup. Reject it for terminal-only inventory, checks and headless rendering. Report invalid explicit choices in English with available tags.
- [x] Put language negotiation in a pure function tested with supplied preference lists. Read the system preferences once through `sys-locale` in the application. Normalise case and underscores, prefer exact matches, then a unique supported language match. Map English variants to `en-GB` while it is the sole public English locale.
- [x] When no system preference matches, use `en-GB`. Never select `en-XA` automatically. Restrict explicit selection and listing of the pseudo-locale to debug builds and tests. Verify that normal release builds neither offer nor accept it.
- [x] Choose the initial locale before the viewer requests translated text.
- [x] In U5, keep the language selector visible with the current language's own name. Disable switching when only one public language is available and omit interactive settings during timed runs.
- [x] Implement the session-only picker with Feathers in U5. Use the generated locale values and Fluent's `set_locale` flow. Retain the active language during preparation. On failure keep the previous language and display a translated notice. Persist no preference.
- [x] Exercise the switching path programmatically before the picker exists. Bind the first tooltip and state label to [E2's colour action](plan_enhanced_input.md#e2-one-action-end-to-end) on the [C button prototype](plan_viewer_ui.md#u2-theme-and-bsn). Confirm a language change refreshes both without changing the colour mode or registering new bindings.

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

- [x] Bind fixed labels using `Localized<Text, Scope>` in `bsn!` scenes. For changing values, use generated scope accessors and refresh on relevant state or language changes. Give each text target one writer.
- [x] Map [E3's action IDs](plan_enhanced_input.md#e3-contexts-and-dispatch) to typed descriptions, state variants and disabled reasons for [U3](plan_viewer_ui.md#u3-actions-and-focus). Accept shortcut tokens as message arguments. Keep binding definitions and key combinations out of FTL. Never dispatch actions by translated text.
- [x] Replace preformatted viewer strings with small typed values for benchmark phase and counts, package progress, selection errors and photograph results. Preserve timing, cancellation and notification expiry independently of the text.
- [x] Use complete messages with named arguments and generated argument types. Keep numeric values available for singular and plural selection. Test zero, one and several models or rejections.
- [x] Own number formatting in the application. Preserve English grouping, one decimal for FPS, two for milliseconds and two for reduction percentages. Apply the same conventions in the test language and keep formatting out of machine-readable output.
- [x] Split dynamic counters from stable labels. Refresh FPS independently, retain the benchmark's progress throttling and avoid reformatting unchanged rows or requesting translations every frame.
- [x] Represent expected application failures as translated categories with parameters. Preserve technical details from library and OS errors verbatim where useful and keep the complete original diagnostic in logs. Avoid interpreting English error strings as identifiers.

**Checkpoint C** — Exercise the colour, photograph, playback and hollowing prototypes in both languages. Check pressed, disabled and active descriptions, plural fixtures, key aliases and the absence of duplicate text updates.

## I4 Viewer coverage

- [x] Separate localised photograph headings from the unmodified path or error and check the shared popup in both locales.

- [x] Translate the quit prompt, both options and Escape help in en-GB and en-XA. Keep the Y shortcut visible.

### D · HUD and controls

- [x] Migrate [HUD](../../../src/plugins/viewer/ui/hud.rs) loading, model and animation positions, package and library names, voxel counts and reduction. Keep playback state on the play button and show localised voxel counts alongside FPS and frame time at bottom left. Translate the four status labels independently so their colons align at the end of the widest label. Preserve actual names and indices.
- [x] Translate every tool group, action, accessible name, hover and focus tooltip, camera hint, F1 help entry and language setting. Cover differences between orbit and grid controls, especially M and Q/E.
- [x] Translate all hollowing variants and current states, keeping the separate full-detail and filtered count formats. Verify `voxels: 522,838 gpu / 562,443 src (7.04%)` in British English using a fixed formatting fixture.
- [x] Switch language from the live interface without changing camera, playback time, pause, loop, colour mode, selected model, active catalogue or the current grid. Test both visible and hidden HUD refreshes.

**Checkpoint D** — Compare single and grid views against [U5](plan_viewer_ui.md#u5-main-interface). Check that every icon has a meaningful description and all applicable shortcut badges remain visible.

### E · Search and package changes

- [x] Translate [search](../../../src/plugins/viewer/ui/search.rs) tabs, titles, hints, empty results, category labels and keyboard guidance. Preserve typed input, IME composition, focused choice and scroll position when visible labels refresh. Check that [E5](plan_enhanced_input.md#e5-picker-and-modal-input) keeps its active context throughout the refresh.
- [x] Keep search and sort keys independent of translated display labels. Preserve model names, clip names, package keys and existing origin searches. Keep numeric aliases and package resolution rules unchanged.
- [x] Translate [package rows](../../../src/plugins/viewer/ui/search/packages.rs), origin and active markers, library requirements, previous-choice suggestions and rejection summaries. Preserve explicit confirmation.
- [x] Translate [replacement progress](../../../src/plugins/viewer/switch.rs), including startup wait, scanning, loading, file counts, cancellation and failure. Ensure a change of language cannot publish a cancelled catalogue, discard an error or reload the inventory.

**Picker evidence** — Typed Fluent messages live in [en-GB](../../../assets/localizations/translations/en-GB/picker.ftl) and the [expanded fixture](../../../assets/localizations/translations/en-XA/picker.ftl). The initial expanded capture exposed missing glyphs in the placeholder and frame counter. The bundled Fira Sans and Fira Mono fonts resolved these at 800×600. See `target/viewer-ui/e-confirm/`. Tests change languages while composing, choosing a library, waiting on a replacement and viewing a rejection. They check the original entities, query, focus, scroll, pending keys, cancellation and prior scene.

### Checkpoint E refinements

- [x] E.1 · Translate wheel zoom help in both locales.
- [x] E.2 · Verify scrollbar behaviour with expanded text and preserve the current locale during navigation.
- [x] E.3 · Translate the three column headings, origin, library status and badges. Keep package identities and filter keys independent of language.

**E.3 checks** — Checked en-XA at 800×600 and 1920×1080. Choosing `vanilla.winter` with the vanilla library and returning displayed both translated badges. The Workshop key wrapped within its column. Tests cover changing language without losing the matching key, suggestion or confirmation. See `target/viewer-ui/e-final-{small,xa}/`.

**Checkpoint E** — Run the same searches and selections in both languages. Test a locale change during a pending library choice and a pending load using the test harness. Compare selected identities, visible rows and outcome with [U6](plan_viewer_ui.md#u6-search-and-selection).

### F · Remaining messages

- [x] Translate visible [benchmark progress](../../../src/plugins/viewer/benchmark.rs) for loading, warmup, playback, pause and transitions. Keep the timed workload and terminal CSV schema stable.
- [x] Translate [F12 notices](../../../src/plugins/viewer/photo.rs), including success paths and failure context. Confirm changing languages during a notice preserves its remaining lifetime and the exact output path.
- [x] Cover embedded fallback, missing assets and spawn failures. Audit viewer-facing string literals and debug enum formatting. Record any deliberately untranslated technical values.

**F message checks · based on `2ac0e06`** — Nine focused tests passed in `target/viewer-ui/f-local2-2.log`. The HUD test reads the progress field directly for all seven phases in en-GB and en-XA. Quick and Standard now use typed messages in the viewer. The timed workload, terminal reports and CSV code are unchanged.

Opening the language picker used to dismiss F12 feedback. A live switch now updates the title and error context while keeping the original deadline. The test checks a long Unicode path, a missing viewport, half opacity at 1.625 seconds and expiry at 1.75 seconds. Another test deliberately omits the requested HUD module and checks that English remains readable and the language picker stays open.

At 800×600 in en-XA, a clean temporary directory containing just the development executable used the embedded character with `--rwr-dir missing-test-dir`. The runtime DLLs were on PATH. Both this run and the installed Workshop package produced a PNG and a readable notice that faded without moving the selection rows. See `target/viewer-ui/f-portable-XA/` and `target/viewer-ui/f-workshop-XA/`. The empty-model test translated the spawn failure, kept the library reason and recovered on the next selection.

The string audit retains asset names, package keys, input queries, paths, key and mouse tokens, locale names, numbers, units and underlying library, renderer or OS diagnostics as data. Localised messages supply the surrounding labels and actions. Debug formatting of the benchmark preset no longer reaches the HUD.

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

**F layout results** — The [eight U7 runs](plan_viewer_ui.md#u7-refinement-and-verification) cover both languages at all four sizes and scales. [E6](plan_enhanced_input.md#e6-transition-and-language-tests) checks live changes with retained input and scene state. The portable check above supplements the I1 and I2 language, fallback and release checks. The matched benchmark, headless comparison, catalogue validation fixtures and contributor guide are scheduled for G.

- [x] Compare required files, message identifiers, argument names and types across every catalogue. Include negative fixtures for missing keys, mismatched arguments and invalid syntax. Exercise the generated API in tests.
- [x] Update [viewer tests](../../../src/plugins/viewer/tests.rs) to check structured values, specific text targets and representative rendered messages. Remove assumptions that all HUD lines belong to one `Text` entity.
- [x] Run the [shared verification commands](plan_viewer_ui.md#u7-refinement-and-verification) and check that standalone workspace libraries do not depend on Fluent. Exercise `cargo dev` and a release build with the final catalogue.
- [x] Add contributor instructions to the [development documentation](../../../README.md#development) covering tags, file layout, typed arguments, plural cases, pseudo-locale maintenance, visual review, supported fonts and testing from a portable build.
- [x] Document how to add a real language, validate coverage and expose its native name. Explain English fallback, CLI precedence and the session-only picker.

**G catalogue checks · based on `edf32ee`** — Both [contract tests](../../../src/plugins/viewer/i18n/contracts.rs) passed. Each compiled locale loads its complete on-disk set of modules against the generated schema. Negative cases cover a missing module, changed key, wrong argument name and invalid syntax. Fluent reads argument types only from the default locale. The same generated methods exercise text, counts, file progress, plurals and preformatted numbers for each language. Duplicating the type comments in en-XA produced warnings and was discarded. The picker now shares the available language list with the CLI and checks each native name against the translated badge. See `target/viewer-ui/g-validation-2.log`.

**Final build · `7da1dd6`** — The [development guide](../../../docs/viewer-development.md) covers typed messages, adding a language, fonts, testing and portable distribution. Checked `cargo dev --locked -- --window-size 800x600 --language en-XA` and the locked release executable with en-GB. Release rejected en-XA with exit code 2. Running a release copy alone in a temporary directory with a missing installation produced translated controls and a valid embedded F12 shot. Package listing and headless diagnostics stayed in English. Normal and build dependency trees for all four workspace libraries excluded Fluent, Enhanced Input and Feathers. Evidence in `target/viewer-ui/g-dev/`, `g-portable/`, `g-locale.log` and `g-*.tree`.

**Checkpoint G** — Signed off on 15 December 2026. All four plans were archived together.

## Review log

| Checkpoint | Revision | Languages, evidence and findings | Decision |
| --- | --- | --- | --- |
| A · Foundations | Based on `23d2f48` | Rust 1.97.1, Bevy 0.20.1, Fluent 0.5.0. Regular and dynamic-linking builds passed. See [I1 verification](#i1-verification) for en-GB, portability and error checks. | Approved to proceed to B. |
| B · First integrated control | `bfdf9d0` + U2 | Tested region aliases, case, underscores, unsupported input, CLI conflicts and system fallback. Release rejected `--language en-XA` with code 2 and only listed `en-GB`. A live `set_locale` test refreshed the description and state without changing selection, icon or bindings. | Reviewed the expanded tooltip at 800×600. The session picker remains in U5. Approved to proceed to C. |
| C · Visual language | `46b61eb`, `b8ae199` | English and expanded en-XA tools, state changes, disabled reasons, shortcut tokens and fixed heading. Tests cover language changes, unchanged presentation ticks, replay, plurals, numerical precision and progress. | Keep icon handles and action IDs stable. The live HUD and picker migration continue at D and E. Approved after manual `cargo dev` review. |
| D · Main interface | `b869c5f`, `7640ff0` | Checked en-GB and expanded en-XA at 800×600 in both views. Tests cover state preservation, hidden HUD refresh, key badges and voxel precision. | The live selector is session-only. The test locale is available in development builds. Picker text follows at E. Approved after manual `cargo dev` checks through `6b9312b`. |
| E · Search | `95adab0`, `0c1fbd2`, `9d479b2` | Compared en-GB and en-XA at 800×600. Checked expanded captions and fonts in `target/viewer-ui/e-confirm/`. Tests change language during composition, library selection, loading, rejection and cancellation. | Query, identities, focus and pending selections survive translation changes. Approved in `cargo dev`. |
| F · Localisation stress test | `007a869`, `2ac0e06` + I4 message checks | [I4](#f--remaining-messages) covers progress, notices, missing translations and fallback. [I5](#i5-validation-and-contributor-guide) records the layout matrix. | User approved through `e4f23dc` in `cargo dev`. Remaining message and layout checks passed. |
| G · Final acceptance | `7da1dd6`, `9d8b182`, `4eaef68` | Both catalogues validated. Portable release, development picker, dependency isolation, benchmark and export checks passed. [Contributor guide](../../../docs/viewer-development.md) covers typed messages, languages and fonts. | English is the only public locale. Additional scripts need separate font and layout review. Approved 15 December 2026. |

## Future possibilities

- Add real translations with native-speaker review, locale-specific numbering and plural categories. Evaluate dedicated formatters when a second public locale needs them.
- Assess font fallback, redistribution licences, text shaping, bidirectional text and mirrored layouts before adding scripts that require them.
- Explore external translation packs, translator previews and saved preferences separately from the embedded, session-only workflow.
- Revisit terminal localisation independently while protecting script-facing output, command names and stable diagnostics.
