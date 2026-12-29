# Portable Bevy application architecture for agents

**Status** — Archived · All seven stages verified · Checkpoint D and archiving approved

Can an agent start in an empty directory and build a small, localised Bevy application with coherent controls, focus and persistent preferences? Give it a short entry point, working examples and a way to verify each integration independently.

## Handover

- **Distribution** — Share the [portable skill](../../skills/bevy-application-architecture/SKILL.md) and its [bundled workspace](../../skills/bevy-application-architecture/examples/foundation/README.md) together. Keep that workspace as the sole maintained example.
- **Last verified** — [Stage 7 checks](#stage-7-results) based on `35b8f1f`. A fresh project built from the ZIP and passed an extension test.
- **Maintenance** — Follow the [upgrade checklist](../../skills/bevy-application-architecture/references/maintenance.md) when dependencies change. Revisit the [distribution decision](#distribution-decision) if consumers need independent releases.
- **Limit** — Windows MSVC only. The [Stage 6 reader exercise and interactive review](#stage-6-results) still apply. Both extension exercises stayed in disposable copies.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Identify reusable conventions](#stage-1--identify-reusable-conventions) | [Complete](#stage-1-results) · Checkpoint A approved |
| 2 | [Design the portable skill](#stage-2--design-the-portable-skill) | [Complete](#stage-2-results) · [Workspace patterns](#choose-a-workspace-pattern) and [templates](#portable-agent-templates) |
| 3 | [Workspace and plugin foundations](#stage-3--workspace-and-plugin-foundations) | [Complete](#stage-3-results) |
| 4 | [Input, UI and localisation](#stage-4--input-ui-and-localisation) | [Complete](#stage-4-results) · Checkpoint B approved |
| 5 | [Settings, errors and testing](#stage-5--settings-errors-and-testing) | [Complete](#stage-5-results) |
| 6 | [Build the reference application](#stage-6--build-the-reference-application) | [Complete](#stage-6-results) · Checkpoint C approved |
| 7 | [Distribution and maintenance](#stage-7--distribution-and-maintenance) | [Complete](#stage-7-results) · Checkpoint D approved |

## Stage 1 — Identify reusable conventions

For each example, record the behaviour to preserve, why it matters, the smallest independent equivalent and the project assumptions to drop. Label each choice as a dependency requirement, a recommended convention or an optional extension.

| Inspect here | Extract for a new workspace |
| --- | --- |
| [Manifest](../../../Cargo.toml), [Cargo aliases](../../../.cargo/config.toml) and [workspace architecture](../../../docs/architecture.md) | Shared dependencies and lints, profiles, optional development shortcuts and ownership boundaries |
| [Viewer registration](../../../src/plugins/viewer/mod.rs) and [input scheduling](../../../src/plugins/viewer/input.rs) | Plugin composition, typed actions, context activation and ordering across schedules |
| [Tool layout](../../../src/plugins/viewer/ui/tools/layout.rs) and [presentation](../../../src/plugins/viewer/ui/tools/presentation.rs) | Feathers widgets, `bsn!`, shortcut badges, focus and translated state |
| [Build script](../../../build.rs), [catalogue](../../../assets/localizations/localization.toml) and [runtime](../../../src/plugins/viewer/i18n.rs) | Fluent code generation, embedding, locale selection and live updates |
| [Settings](../../../src/plugins/viewer/settings.rs), [publication](../../../src/plugins/viewer/settings/save.rs) and [error handling](../../../docs/architecture.md#error-handling) | Defaults, overrides, preview, recovery and typed errors |

- [x] Trace the [discrete toggle example](../../../docs/viewer-development.md#add-a-control) and a modal slider. Note how a disabled action, focus loss and a modal opened during the same frame affect each route.
- [x] Separate common patterns from application policy. Drop the eight-context layout, renderer profiles, game data, CLI commands and benchmarking infrastructure. Keep optional features such as clipboard support and dynamic linking clearly labelled.
- [x] Agree the boundary with [Plan 23](plan_00023_agent_guidance.md) and record gaps that need a working experiment.

### Stage 1 results

Reviewed the source, manifests and existing test definitions at `a6b3e48`. The [lockfile](../../../Cargo.lock) confirms the versions in Stage 3. The key distinction for the starter is between an **immediate command** and an **editable value**. Both need one owner, but only the command needs a shared shortcut binding.

#### Two interaction traces

**Immediate command · C or the bone button**

1. [Layout](../../../src/plugins/viewer/ui/tools/layout.rs) associates the button with `Control::Colours`. The [activation observer](../../../src/plugins/viewer/ui/tools.rs) ignores disabled buttons and writes a control message. [Input registration](../../../src/plugins/viewer/input.rs) binds the same `ToggleColours` action to C and a custom input.
2. In `PreUpdate`, after picking and focus dispatch, `sync_activity` determines ownership. `stage_buttons` consumes clicks and stages only active, visible controls before `EnhancedInputSystems::Update`. Unfocused windows suspend interactive contexts. A focused toolbar consumes Space ahead of playback.
3. After `EnhancedInputSystems::Apply`, `collect` requires a fired action plus a fresh key edge or staged input. It deduplicates requests and removes transient inputs. In `Update`, `revalidate` handles search, mode changes and unavailable actions. Opening a menu clears pending shortcuts, so pressing C and opening settings together cannot change the colour state behind the dialog.
4. `toggle_colours` flips `bone_colors` once. [Autosave](../../../src/plugins/viewer/settings/autosave.rs) receives `Remember::BoneColours` and debounces for one second with an exit flush. [Presentation](../../../src/plugins/viewer/ui/tools/presentation.rs) reads the live state and availability. The same action label and distinct on/off state labels exist in [English](../../../assets/localizations/translations/en-GB/controls.ftl) and [expanded English](../../../assets/localizations/translations/en-XA/controls.ftl).

**Editable value · Settings → Camera → hidden distance**

1. [Settings update](../../../src/plugins/viewer/ui/tools/menu/settings.rs) runs after shortcuts. Opening the modal clears stale widget actions, takes a snapshot of the live state and focus, and creates a draft. The modal owns navigation.
2. The [slider observer](../../../src/plugins/viewer/ui/tools/menu/settings/widgets.rs) translates `ValueChange<f32>` from a known field into `Action::Adjust`. The draft validates the new distance against its partner, then previews it. Widget refresh writes `SliderValue` only when it differs. Programmatic refresh must not create another user edit.
3. Cancel or keyboard dismissal beats Apply in the same frame. Cancel restores the snapshot. Apply checks that writing is allowed, saves, then resolves the session with launch overrides. A failed save retains the draft. Closing returns focus to the previous entity if it still exists.
4. The existing [slider test](../../../src/plugins/viewer/ui/tools/menu/settings/tests.rs) drives a focused arrow key and a synthetic value change, then checks rollback. Window focus loss disables Enhanced Input contexts. The slider observer itself checks the field identity only. Verify pending widget events on focus loss separately before promising that an unfocused draft never changes.

**Test leads.** The [viewer tests](../../../src/plugins/viewer/tests.rs) cover coalesced key and click edges, unavailable clicks, held movement across search and focus loss. [Tool tests](../../../src/plugins/viewer/ui/tools/tests.rs) cover focused activation without pausing. Recreate these behaviours with the cube. Add explicit simultaneous open plus toggle, dismissal plus edit, disabled Apply and queued slider events on focus loss. These are proposed independent tests, not results from a starter build.

#### Portable scope

| Classification | Source behaviour and reason | Smallest portable equivalent |
| --- | --- | --- |
| Requirement for the selected Fluent setup | [Cargo metadata and dependencies](../../../Cargo.toml), [build script](../../../build.rs), [catalogue](../../../assets/localizations/localization.toml) and [runtime registration](../../../src/plugins/viewer/i18n.rs) work together. Generated methods need the build inputs and a locale needs an available catalogue. | One FTL module, build-only `build`, runtime `codegen`, generated accessors, embedded manifest and one active locale. Verify the packaged executable outside its source tree. |
| Requirement for the chosen UI | The [viewer](../../../src/plugins/viewer/mod.rs) registers systems and [UI setup](../../../src/plugins/viewer/ui/mod.rs) checks for the host UI plugin. Input staging relies on picking, focus and the Enhanced Input schedule. | Explicitly identify the host plugins and features that provide the window, cube, fonts, widgets, focus, picking and input. Confirm them in isolation. |
| Recommended convention | Shared lints and a clear simulation owner let tests run without UI, translation or files. | Root binary plus a small simulation library. Use a module when a second package adds no useful boundary. |
| Recommended convention | Key and button converge before mutating state. Modal edits stay reversible until committed. | One pause action, a focused-button Space guard and application/modal contexts. One finite, bounded speed value with preview, Apply, Cancel and Reset. |
| Recommended convention | Translation failures retain the current locale. [Typed errors](../../../docs/architecture.md#error-handling) keep context until presentation. | English, a development-only expanded locale, an embedded default, a language picker and one recoverable settings error. |
| Optional extensions | The host also supports immediate preference autosave, sparse comment-preserving writes, launch overrides, clipboard input and fast development builds. | Document these as recipes. Omit the game catalogue, renderer modes, eight-context controller, capture and benchmark infrastructure. |

**Experiments still needed.** Determine the smallest feature set without workspace feature unification. Test focused Space both on the pause button and on a different widget. Check that live language changes preserve the slider draft. Use a reversible preview of angular speed and define whether cancelling restores the angle or only the rate. The source viewer deliberately defers playback speed until Apply because a one-shot could finish during preview.

**Checkpoint A approved** — Plan 23 owns repository routing, verification policy and evidence. The portable example uses a rotating cube to demonstrate an immediate pause action shared by keyboard and button, a reversible speed preview with a saved preference, and live language switching. Keep CLI overrides, autosave and comment-preserving TOML updates as optional recipes. Test persistence in a temporary directory. Decide distribution after an independent build.

## Stage 2 — Design the portable skill

The [skill entry point](../../skills/bevy-application-architecture/SKILL.md) and its references live together. Distribution remains subject to review.

```text
.agent/skills/bevy-application-architecture/
├── SKILL.md
├── agents/openai.yaml
├── references/
│   ├── workspace.md
│   ├── plugin-architecture.md
│   ├── enhanced-input.md
│   ├── feathers-ui.md
│   ├── localisation.md
│   ├── settings.md
│   └── testing.md
├── templates/
│   ├── root-AGENTS.md
│   └── feature-AGENTS.md
└── examples/control.rs
```

- [x] Keep the entry point short. Offer routes for creating a workspace, adding a control, adding a locale, persisting a preference and diagnosing input conflicts. Link each route to the smallest set of references needed.
- [x] Give each reference a working example, the assumptions behind it, likely symptoms when it breaks and the first useful check. Identify snippets by source file and avoid duplicating complete implementations.
- [x] Tell an agent joining an existing project to inspect its lockfile, features, schedules and conventions before recommending changes. Keep setup for a new project separate from migration advice.

### Choose a workspace pattern

Adapt the [feature-oriented workspace proposal](https://gist.github.com/david-wm-sanders/348ea67d44fc111f45d053b4c336bfc4) to the application's actual dependencies. Document three options in `references/workspace.md` and implement **B** once for the cube.

| Pattern | Shape and use | When to reconsider |
| --- | --- | --- |
| A · Simple | One application crate with private plugin modules. Suitable for small applications and prototypes. | Extract a library when it gains a second consumer, a distinct dependency budget or independent tests that benefit from isolation. |
| B · Layered | A thin binary assembles Bevy plugins. Application modules adapt input, UI and persistence to a small, Bevy-independent simulation library. Useful for tools, editors and reusable logic. | If distinct features repeatedly reach into one another's internals, identify the shared vocabulary before introducing more crates. |
| C · Feature-oriented | A host composes feature plugins such as combat, inventory and HUD. Independent features can depend on a small shared contracts crate for genuinely shared types. | Keep feature-private data local. If the contracts crate accumulates unrelated policy or changes with every feature, move responsibility back to the owner. |

- [x] Show the same command in A, B and C with a dependency diagram and one example of a legitimate direct library dependency. Explain runtime versus dev-dependencies. Avoid mandatory feature isolation where one module is an actual consumer of another's public API.
- [x] Explain how to move from modules to a library or isolated plugins without changing semantics. Use a real second consumer or dependency conflict to justify each boundary. Check reverse dependencies and compatibility before moving public types.

### Portable agent templates

- [x] Include the [approved handover pattern](plan_00023_agent_guidance.md#stage-4--handover-convention) for substantial work. Show where to resume, the last verified milestone, pending review, next action and known limitations. Link one active task per area from the root.
- [x] Draft a root template with placeholders for entry points, crate responsibilities, dependency directions, current work, common checks and routes to local guidance. Keep host-specific commands, personal preferences and project names out of the portable template.
- [x] Draft an optional feature template for a crate or subsystem. Cover its owner, supported entry points, critical ordering and invariants, nearest tests and reasons to inspect consumers. Point to Rustdoc for API details and architecture notes for trade-offs. Include one example of a small module that needs no local guide.
- [x] Keep templates inert until deliberately installed. Demonstrate starting from the root and inside the feature directory. Provide explicit navigation when a tool does not discover nested guidance. Check the result against [Plan 23's local guide findings](plan_00023_agent_guidance.md#2a--trial-local-agent-guides) before distribution.

### Stage 2 results

Based on `857610f`. The [local skill](../../skills/bevy-application-architecture/SKILL.md) routes five tasks to seven references. [Workspace patterns](../../skills/bevy-application-architecture/references/workspace.md) follow the same pause command through A, B and C. The layered cube keeps the simulation independent while the host handles focus, presentation and persistence.

| Trial | Result |
| --- | --- |
| Skill structure | The bundled `quick_validate.py` passed. All seven references are reachable. The skill contains no project-specific paths or live `AGENTS.md` files. |
| Standalone example | Copied the skill outside the checkout on Windows. Compiled [control.rs](../../skills/bevy-application-architecture/examples/control.rs) with `rustc --edition 2024 --test`. All five checks passed for input coalescing, focused Space, modal boundaries, next-action labels and reversible preview. `rustfmt --edition 2024 --check` passed. |
| Workspace recipe | Ran `cargo init` and `cargo new` in a separate empty directory. After adding the example manifest entries, `cargo test -p simulation --offline` passed the generated test. `cargo tree -p simulation -e normal --offline` listed only the library. |
| Template navigation | Substituted paths in memory. The [root template](../../skills/bevy-application-architecture/templates/root-AGENTS.md) reached the feature guide and task. The [feature template](../../skills/bevy-application-architecture/templates/feature-AGENTS.md) reached the root, API, decision, writer and test. This follows [Plan 23's explicit navigation](plan_00023_agent_guidance.md#2a-results) without depending on editor discovery. |

The examples check decisions in plain Rust. The two FTL fragments share the example's action IDs. Host feature selection, actual widget and input scheduling, generated translations, persistence and the rendered cube remain for Stages 3–6. No global installation or distribution took place.

## Stage 3 — Workspace and plugin foundations

The source lockfile resolves Bevy and Feathers **0.20.1**, `bevy_enhanced_input` **0.27.2** and `bevy_fluent_typed` **0.5.0**. Use this combination first. Record the Rust toolchain, target, features, platform dependencies and successful commands alongside the example.

- [x] Show a root application and one small library owning simulation state. Explain when a module is enough. Demonstrate workspace dependency and lint inheritance, a lockfile, development profiles and an optional `cargo dev` alias. Keep plain Cargo commands usable.
- [x] Derive the required features with the standalone build. Account for windows, platform backends, rendering the cube, scene notation, UI rendering, fonts, picking, focus and Feathers. Check that another workspace member has not silently enabled a missing feature.
- [x] Draw the startup and update order. Give one plugin ownership of each resource, message and system set. Explain when registration order matters and where explicit scheduling is necessary. Keep the simulation usable in tests without a window, UI, translator or file access.

### Plugin contracts and communication

- [x] Provide a compact crate-level Rustdoc example covering entry points, prerequisites, public configuration, components, helpers, notifications, errors and schedule extension points. Document what a host needs to install, configure, control and observe. Omit categories the example does not use.
- [x] Keep systems and helpers private by default. Use `pub(super)` or `pub(crate)` for internal collaboration and `pub` for supported consumers. A plugin can expose useful state, messages and system sets alongside its registration type. Show a host using that surface without importing an implementation module.
- [x] Trace each cross-feature contract from its producer to its readers. Include the schedule, when data becomes visible, who mutates it and what happens if a consumer is inactive. Show a same-frame ordering test with a failing case such as duplicate pause activation.

| Need | Bevy 0.20 example or Rust mechanism |
| --- | --- |
| State belonging to one entity | Component |
| Shared application state | Resource with a clear writer |
| Scheduled consumers that process buffered notifications | `Message` with a writer and readers |
| React when an event is triggered | `Event` or entity event and an observer. Explain when deferred commands actually trigger it. |
| Guarantee ordering between independently registered systems | Public `SystemSet` with explicit order in the relevant schedule |
| Compute or validate a value for an immediate caller | Ordinary Rust function with typed inputs and a return value |

### Stage 3 results

Verified the [locked example and commands](../../skills/bevy-application-architecture/examples/foundation/README.md) based on `b3e97af` in a temporary workspace outside the checkout. Used Rust and Cargo 1.100.1 on Windows MSVC with cached dependencies and `--offline`.

| Check | Result |
| --- | --- |
| Dependency boundary | `cargo tree` showed no simulation dependencies. The host alone resolved Bevy with only `std` and the simulation. Building `pause_host` with `desktop` linked the cube scene, Feathers and Enhanced Input with typed Fluent available. No window was opened. |
| [Plugin schedule](../../skills/bevy-application-architecture/references/plugin-architecture.md#follow-one-update) | `cargo test --locked --workspace` passed one plain Rust test, two host integration tests and the public Rustdoc example. A reader that misses the first update sees current playback state on return. |
| Negative control | In the disposable copy, toggling once per request produced `[false, false]` instead of `[true, true]`. Restoring the source and forcing recompilation restored all four passing checks. |
| Quality | Formatting, strict Clippy with and without `desktop`, and `cargo doc --locked --workspace --no-deps` with warnings denied passed. |

## Stage 4 — Input, UI and localisation

Teach one action end to end. Both Space and the pause button should change the same state exactly once. The translated label, shortcut badge, tooltip and disabled state should describe the action currently available.

```mermaid
flowchart LR
    K[Keyboard] --> A[Enhanced Input action]
    B[Feathers activation] --> I[Custom input]
    I --> A
    F[Focus and active context] --> A
    A --> V[Collect and revalidate]
    V --> S[Update simulation state]
    S --> U[Refresh widget presentation]
    L[Active Fluent locale] --> U
```

- [x] **Enhanced Input.** Start with application and modal contexts. After picking and focus dispatch, stage widget inputs before `EnhancedInputSystems::Update`. Collect after `EnhancedInputSystems::Apply`. Revalidate after modal changes and before consuming commands. Demonstrate press, release and held input separately. Leave typing, clipboard and IME with the text widget.
- [x] **Feathers.** Build the layout with `bsn!`. Show reusable styling, keyboard traversal, focus restoration, pointer blocking, accessible names and hover or focus help. Exercise Space on a focused button without also activating the global shortcut. Keep decorative badge children from intercepting clicks.
- [x] **Fluent.** Include the Cargo metadata path, runtime `codegen` and build-only `build` dependencies, `build.rs`, catalogue configuration, generated accessors and embedded manifest. Group FTL messages by context and preserve typed variable comments. Include a parameterised message and a plural example.
- [x] **Language changes.** Demonstrate system selection, fallback, an explicit choice and a live switch. Keep the old language until the new catalogue is ready and recover from failure. Refresh existing widgets without resetting state. Include British English and a development-only expanded pseudo-locale, and explain how to add a release locale.

### Stage 4 results

The [standalone example](../../skills/bevy-application-architecture/examples/foundation/README.md) still uses [pattern B](../../skills/bevy-application-architecture/references/workspace.md). The host owns input, focus and translations. The simulation exposes one operation that the [pause plugin](../../skills/bevy-application-architecture/references/plugin-architecture.md) calls at most once per update.

- [Input trace](../../skills/bevy-application-architecture/references/enhanced-input.md#trace-one-frame) · Space on a focused button follows widget activation. Opening or closing Language cancels any pending gameplay request. Losing window focus discards physical and virtual edges.
- [Feathers](../../skills/bevy-application-architecture/references/feathers-ui.md) · The overlay blocks pointer hits, scopes Tab navigation and restores focus on dismissal. An initial regression left the disabled toolbar's accessible name in English during a switch. The [test](../../skills/bevy-application-architecture/examples/foundation/src/tests.rs) now checks the existing button, visible caption, badge, accessible name and paused state together.
- [Fluent](../../skills/bevy-application-architecture/references/localisation.md) · The host embeds the generated manifest, matches release locales against system preferences and offers expanded English for development. A deliberately missing translation retained English and allowed recovery.

Verified outside the checkout on Windows MSVC, based on `259fd60`. Used the example's own lockfile and `--offline`. The [documented commands](../../skills/bevy-application-architecture/examples/foundation/README.md) passed formatting, desktop linking, four default tests and ten tests with `desktop`, including the original four. Both configurations passed strict Clippy. Desktop Rustdoc passed with warnings denied. Running the six desktop tests again from an empty working directory passed without loose catalogues. No interactive or release run was performed.

**Checkpoint B** — Review the workspace chooser, [templates](#portable-agent-templates), plugin contracts and interaction trace. A reader should be able to explain why the cube uses B, predict what happens when Space is pressed while a dialog owns focus and trace a label change without changing the action.

## Stage 5 — Settings, errors and testing

- [x] Start with embedded, commented TOML defaults. Show precedence from defaults to saved overrides to optional launch overrides. Keep the editable draft separate. Preview rotation speed, cancel to restore it, apply to persist and reset to inherit future defaults. Avoid persisting a temporary launch value.
- [x] Keep sparse updates, comment preservation, validation, external edit detection and safe replacement in a focused persistence example. Compare explicit Apply with debounced autosave and an exit flush for immediate controls. Isolate tests from real user settings.
- [x] Use `thiserror` to preserve causes and context at the owning layer. Translate recoverable failures at presentation time. Test failed loads and writes without losing a draft or overwriting an invalid file.
- [x] Extract useful calculations, validation and state transitions into pure Rust functions. Demonstrate a bounded angular speed and an update from elapsed time and pause state. Keep input collection, queries, resource writes and message dispatch in the Bevy adapter. Return typed outcomes so the UI owns translation.
- [x] Teach three verification levels. Give each an expected result and a reason to widen the checks.

| Level | Starter example | What to verify |
| --- | --- | --- |
| Pure Rust | Simulation library unit tests | Invalid and non-finite speed, bounds, paused rotation, elapsed time and reset. No Bevy `App` required. |
| Headless Bevy | Drive a minimal app through multiple updates | Key and button edges, modal conflicts, focus loss, locale changes, preview rollback and persistence with a temporary settings root. |
| Rendered integration | Windowed review or an offscreen GPU check where available | Visible rotation, focus cues, translated layout and asset packaging. Record which checks need a device or user review. |

- [x] Start with `cargo check --locked -p <package>` and scoped tests. Include downstream packages for changed contracts, feature combinations for optional integrations and workspace verification for shared configuration. Ensure the selected test actually ran. Keep GPU supervision instructions specific to the host project.

### Stage 5 results

Extended the [independent example](../../skills/bevy-application-architecture/examples/foundation/README.md) based on `fd797dc`. The Settings dialog combines a reversible speed edit and an immediate session language choice. The cube starts at 60°/s with a whole-number range of 0–360°/s. Cancel restores the previous rate without reversing elapsed rotation. An untouched Apply never persists the optional `CUBE_SPEED` launch override. A deliberate speed edit supersedes it for the session after a successful save.

The [settings guide](../../skills/bevy-application-architecture/references/settings.md) traces embedded defaults, the draft and the [TOML writer](../../skills/bevy-application-architecture/examples/foundation/src/settings/store.rs). The example uses `./cube-settings.toml` for inspection. Reset removes the owned key and its attached comments. The writer checks for external edits before replacement. It cannot exclude another process racing the final rename. Autosave and an exit flush remain optional recipes for immediate preferences.

| Verification in the isolated Windows MSVC workspace | Evidence |
| --- | --- |
| [Scoped checks and workspace commands](../../skills/bevy-application-architecture/examples/foundation/README.md) with `--offline` | Both package checks passed. Four simulation tests passed independently. Seven workspace tests passed by default and 22 with `desktop`, including the original seven. Formatting, strict Clippy in both configurations, desktop linking and Rustdoc with warnings denied passed. |
| [Headless schedule](../../skills/bevy-application-architecture/examples/foundation/src/tests.rs) | A 100 ms step advanced 9° during preview, 6° on Cancel and 0° on Pause. Tested keyboard adjustment, focus loss, simultaneous Esc and Apply, live translation of the existing draft and error, persistence and restart. |
| [Temporary file tests](../../skills/bevy-application-architecture/examples/foundation/src/settings/tests.rs) | Verified comment preservation, invalid input protection, external edits, typed error sources and retry after a failed write. All 15 binary tests also passed from an empty working directory and left no settings file there. |
| Portable materials | Five independent `control.rs` tests and the skill validator passed. Interactive rendering and release verification remain in Stage 6. |

## Stage 6 — Build the reference application

- [x] Prototype [pattern B](#choose-a-workspace-pattern) under ignored `experiments/` as an independent Cargo workspace. Run the simulation library tests alone and verify its normal dependencies exclude Bevy. Copy the workspace outside the repository for verification. No parent manifest, shared build output, path dependencies into this project or loose catalogue files should be necessary.
- [x] Render a procedurally generated coloured cube. Support Space and a Feathers pause button, a speed slider in a settings modal, a language picker and translated help. Use the same action and persistence routes described in the guide.
- [x] From a clean directory, build and test with the lockfile, run formatting and Clippy, then build a release executable. Check embedded resources from a different working directory. Record platforms actually tested and distinguish manual checks from automated results.
- [x] Ask the user to check pointer and keyboard parity, modal focus, expanded text at 800 × 600, live language changes and persistence after restart. Verify the release does not expose the test locale.
- [x] Give a fresh reader only the proposed portable materials. Ask them to add a second translated control and a test. Record files consulted, missing steps and any reliance on repository knowledge. Check that the templates help them find both the owner and affected consumers without requiring a full source scan.

### Stage 6 results

Starting at `4893628`, copied the [standalone workspace](../../skills/bevy-application-architecture/examples/foundation/README.md) to ignored `experiments/bevy-guide-44/foundation/` and then outside the repository. Checked all 21 files against the source. Cargo reported only `pause_host` and `simulation` and a separate target directory. Rust and Cargo 1.100.1 on `x86_64-pc-windows-msvc` used cached dependencies with `--offline`.

| Check | Evidence |
| --- | --- |
| Dependency boundary | `cargo tree --locked -p simulation -e normal` showed no dependencies. All four library tests passed alone. |
| Clean build | Ran the [documented checks](../../skills/bevy-application-architecture/examples/foundation/README.md), strict Clippy with and without desktop features, and desktop Rustdoc with warnings denied. Seven default tests and 22 desktop-enabled tests passed with none ignored. Repeated the checks after the layout fixes. Both debug and release executables linked. |
| Packaging and rendering | All 15 binary tests ran again from an empty directory. A temporary harness kept the same scene and UI, replaced the native window with an 800 × 600 image target and rendered both profiles without loose assets. Inspected the cube, focus help, settings, translated Resume state and restored focus. The release picker excluded expanded English. This tests selection, not removal of pseudo-locale data from the binary. |
| User review | The user reported all checks passed in the standalone executables under ignored `experiments/bevy-guide-44/review/`. This covered Space, badge clicks, Tab, Esc, expanded English at 800 × 600, live switching, speed persistence across restart and the release language list. |

The first offscreen capture showed only the cube. Explicitly marking the [UI camera](../../skills/bevy-application-architecture/examples/foundation/src/main.rs) allowed the image target to receive UI. Disabled redundant dithering and set the example window to the review size. The next capture exposed a [Feathers slider](../../skills/bevy-application-architecture/examples/foundation/src/ui.rs) stretching vertically across the preview. Turning off flex growth, using a 32 px height and grouping language choices horizontally kept the cube visible. The headless checks had passed before this visual fix.

**Independent reader.** A fresh agent received only the portable skill copy and a request for an R shortcut, translated Reverse button and test. It followed [SKILL.md](../../skills/bevy-application-architecture/SKILL.md) through the input, Feathers, plugin, localisation and testing references. The templates prompted ownership and schedule checks. The plugin links located the simulation, host library, input, rotation, UI and tests. The manifest, lockfile, build script, catalogue, language module and both FTL files supplied the remaining context. No source application knowledge was needed.

The reader measured the cube's angle at 100 ms intervals through R, repeat, release, activation, simultaneous inputs and focused Space. The translated caption, badge and accessible name also passed. Its separate copy passed seven default and 23 desktop tests, formatting and desktop Clippy. The reader found that pure decision tests could miss broken UI or FTL. Updated [Feathers](../../skills/bevy-application-architecture/references/feathers-ui.md) and [localisation](../../skills/bevy-application-architecture/references/localisation.md) to point to real integration tests, verified both filters ran one test each and added a [worked ownership route](../../skills/bevy-application-architecture/references/plugin-architecture.md#agent-guidance) for adapting the templates.

**Checkpoint C approved** — Keep one immediate action and one reversible setting in the working example. Keep live language switching, the isolated writer and the focused tests that demonstrate their failure modes. Leave Reverse as an extension exercise. Keep autosave, multi-plugin contracts, alternate workspace layouts and the offscreen harness out of the default setup. Decide where to maintain the example in Stage 7.

## Stage 7 — Distribution and maintenance

- [x] Compare a self-contained skill with a bundled example, a skill pointing to a versioned template, and an independent template repository. Prefer the independent template if separate dependency testing justifies its maintenance. Choose one authoritative copy of the example.
- [x] Make the approved materials durable before retiring the prototype. Verify relative links and version references after copying them out of this repository. Obtain separate approval before creating or publishing an external repository.
- [x] Define an upgrade checklist for Rust, Bevy, Enhanced Input and Fluent. Recheck feature selection, generated code, focus and schedule ordering, packaging and tests. Record the last verified combination and known platform gaps.

**Checkpoint D** — Confirm a fresh project can start from the distributed guide, build the example and extend it without consulting the source application.

### Distribution decision

| Option | Benefit | Maintenance cost |
| --- | --- | --- |
| Bundle the workspace with the skill | One revision pins the instructions, links, source and lockfile. A reader can start from one download. | Test the nested workspace explicitly whenever it changes. |
| Link to a versioned template | A small skill can point to several supported releases. | Readers need a second download. Every guide update must check the pinned revision and links. |
| Maintain an independent template repository | Consumers could follow their own release cadence and platform test matrix. | Requires a release owner, separate CI and compatibility checks against the skill. |

Keep the [bundled workspace](../../skills/bevy-application-architecture/examples/foundation/README.md) as the sole maintained example. Its own manifest and lockfile already isolate dependency testing. The [independent reader](#stage-6-results) could extend it offline with cached dependencies. Revisit a separate repository if consumers need independent releases or sustained testing across platforms. Moving the source would require approval and replacing the bundled copy with a pinned reference.

### Stage 7 results

The [maintenance checklist](../../skills/bevy-application-architecture/references/maintenance.md) ships with the guide. The workspace ignores its own build output and saved speed. The ignored Stage 6 prototype and review executables remain local working copies.

To distribute a committed revision, run this from the repository root with an existing output directory and a fresh filename. Replace `HEAD` with the reviewed revision when reproducing an older bundle.

```sh
git archive --format=zip --prefix=bevy-application-architecture/ --output=target/bevy-application-architecture.zip HEAD:.agent/skills/bevy-application-architecture
```

Based on `35b8f1f`, exported the candidate skill tree `adaaba471689ee1752816c788f10dd8a505fbbc0` through a temporary Git index. Unpacked outside the repository and compared all 35 files with the source, allowing for Git line endings. The skill validator, 89 relative links, both instantiated templates and five plain Rust decision tests passed. All eight references are reachable from [SKILL.md](../../skills/bevy-application-architecture/SKILL.md).

Rust and Cargo 1.100.1 on Windows MSVC matched the [verification record](../../skills/bevy-application-architecture/examples/foundation/README.md#check-the-feature-boundary). Checked Bevy and Feathers 0.20.1, Enhanced Input 0.27.2 and typed Fluent 0.5.0 against the lockfile and the applicable runtime and build pins. Linux, macOS and web remain unverified.

Copied the 22 starter files from the extracted ZIP to a fresh sibling directory. Cargo metadata showed only `simulation` and `pause_host` with a private target directory. Used the local dependency cache with `--locked --offline`.

| Check | Result |
| --- | --- |
| Clean project | `cargo build --features desktop` linked. `cargo test --workspace` passed seven tests and adding `--features desktop` passed 22. All 15 binary tests also passed from an empty directory. |
| Quality | `cargo fmt --all --check`, strict all-target Clippy in both feature sets and desktop Rustdoc with warnings denied passed. During desktop Clippy, rustc exited with a Windows access violation compiling `moxcms`. A retry with `CARGO_BUILD_JOBS=3` passed with unchanged dependencies. Cause undetermined. |
| Extension | Added a translated playback status to the disposable UI using two new typed messages in each catalogue. The new test checked the actual label before pause, after pause, after switching to expanded English and after resume. All 23 desktop-enabled tests, formatting and strict desktop Clippy passed. All 16 binary tests passed again without loose assets. |

The bundled application code and assets are unchanged from Checkpoint C. Its release and interactive results come from Stage 6. Removed only the temporary project's build output after verification. No external repository or installation was needed.

## Review log

| Checkpoint | Evidence | Decision |
| --- | --- | --- |
| Scope · 29 December 2026 | [Plan 23](plan_00023_agent_guidance.md) and `bdd522d` | Plan reusable Bevy guidance alongside project-specific workflow improvements. |
| A · Portable scope | `a6b3e48` · [Two interaction traces](#two-interaction-traces) and [portable scope](#portable-scope) | Approved on 29 December 2026 with Plan 23. Teach immediate commands and editable values through the minimal cube application. |
| Architecture refinement | `beba90a` · [Workspace patterns](#choose-a-workspace-pattern) | Use B for the cube, teach A and C as alternatives, include both agent templates and document useful public contracts and pure Rust test boundaries. |
| B · Integration guide | [Stage 4 results](#stage-4-results) · `fd797dc` | Approved. Extend the same host with a reversible preference. |
| C · Reference application | [Stage 6 results](#stage-6-results) based on `4893628` | Interactive checks passed. Starter scope approved on 29 December 2026. |
| D · Distribution | [Stage 7 results](#stage-7-results) based on `35b8f1f` | Approved on 29 December 2026. Distribute the skill with one independently tested workspace and the maintenance checklist. |
