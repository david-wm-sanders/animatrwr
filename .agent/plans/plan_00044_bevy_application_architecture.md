# Portable Bevy application architecture for agents

**Status** — Scope agreed · Stage 1 next · No skill or reference application created yet

Can an agent start in an empty directory and build a small, localised Bevy application with coherent controls, focus and persistent preferences? Give it a short entry point, working examples and a way to verify each integration independently.

## Handover

- **Next action** — [Stage 1](#stage-1--identify-reusable-conventions). Trace one toggle from keyboard and button through application state to a translated label.
- **Starting evidence** — [Workspace dependencies](../../Cargo.toml), [lockfile](../../Cargo.lock) and [viewer development](../../docs/viewer-development.md) at `bdd522d`. These establish the source stack. The independent combination still needs testing.
- **Stop at** — Checkpoint A to agree the portable scope and example size with [Plan 23](plan_00023_agent_guidance.md#where-guidance-belongs).
- **Boundary** — Keep repository-specific source links in this plan. The eventual skill and example must work without this checkout, its assets, installed games, local paths or personal editor instructions.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Identify reusable conventions](#stage-1--identify-reusable-conventions) | Next · Checkpoint A |
| 2 | [Design the portable skill](#stage-2--design-the-portable-skill) | Proposed |
| 3 | [Workspace and plugin foundations](#stage-3--workspace-and-plugin-foundations) | Proposed |
| 4 | [Input, UI and localisation](#stage-4--input-ui-and-localisation) | Proposed · Checkpoint B |
| 5 | [Settings, errors and testing](#stage-5--settings-errors-and-testing) | Proposed |
| 6 | [Build the reference application](#stage-6--build-the-reference-application) | Proposed · Checkpoint C |
| 7 | [Distribution and maintenance](#stage-7--distribution-and-maintenance) | Proposed · Checkpoint D |

## Stage 1 — Identify reusable conventions

For each example, record the behaviour to preserve, why it matters, the smallest independent equivalent and the project assumptions to drop. Label each choice as a dependency requirement, a recommended convention or an optional extension.

| Inspect here | Extract for a new workspace |
| --- | --- |
| [Manifest](../../Cargo.toml), [Cargo aliases](../../.cargo/config.toml) and [workspace architecture](../../docs/architecture.md) | Shared dependencies and lints, profiles, optional development shortcuts and ownership boundaries |
| [Viewer registration](../../src/plugins/viewer/mod.rs) and [input scheduling](../../src/plugins/viewer/input.rs) | Plugin composition, typed actions, context activation and ordering across schedules |
| [Tool layout](../../src/plugins/viewer/ui/tools/layout.rs) and [presentation](../../src/plugins/viewer/ui/tools/presentation.rs) | Feathers widgets, `bsn!`, shortcut badges, focus and translated state |
| [Build script](../../build.rs), [catalogue](../../assets/localizations/localization.toml) and [runtime](../../src/plugins/viewer/i18n.rs) | Fluent code generation, embedding, locale selection and live updates |
| [Settings](../../src/plugins/viewer/settings.rs), [publication](../../src/plugins/viewer/settings/save.rs) and [error handling](../../docs/architecture.md#error-handling) | Defaults, overrides, preview, recovery and typed errors |

- [ ] Trace the [discrete toggle example](../../docs/viewer-development.md#add-a-control) and a modal slider. Note how a disabled action, focus loss and a modal opened during the same frame affect each route.
- [ ] Separate common patterns from application policy. Drop the eight-context layout, renderer profiles, game data, CLI commands and benchmarking infrastructure. Keep optional features such as clipboard support and dynamic linking clearly labelled.
- [ ] Agree which advice stays in [Plan 23](plan_00023_agent_guidance.md) and which belongs in a portable skill. Record gaps that need a working experiment.

**Checkpoint A** — Review the extraction table and agree the minimum example. The proposed application has one rotating cube, one pause action, one speed preference and a language picker.

## Stage 2 — Design the portable skill

Proposed authoring location, subject to review before distribution.

```text
.agent/skills/bevy-application-architecture/
├── SKILL.md
├── references/
│   ├── workspace.md
│   ├── plugin-architecture.md
│   ├── enhanced-input.md
│   ├── feathers-ui.md
│   ├── localisation.md
│   ├── settings.md
│   └── testing.md
└── examples/
```

- [ ] Keep the entry point short. Offer routes for creating a workspace, adding a control, adding a locale, persisting a preference and diagnosing input conflicts. Link each route to the smallest set of references needed.
- [ ] Give each reference a working example, the assumptions behind it, likely symptoms when it breaks and the first useful check. Identify snippets by source file and avoid duplicating complete implementations.
- [ ] Tell an agent joining an existing project to inspect its lockfile, features, schedules and conventions before recommending changes. Keep setup for a new project separate from migration advice.

## Stage 3 — Workspace and plugin foundations

The source lockfile resolves Bevy and Feathers **0.20.1**, `bevy_enhanced_input` **0.27.2** and `bevy_fluent_typed` **0.5.0**. Use this combination first. Record the Rust toolchain, target, features, platform dependencies and successful commands alongside the example.

- [ ] Show a root application and one small library owning simulation state. Explain when a module is enough. Demonstrate workspace dependency and lint inheritance, a lockfile, development profiles and an optional `cargo dev` alias. Keep plain Cargo commands usable.
- [ ] Derive the required features with the standalone build. Account for windows, platform backends, rendering the cube, scene notation, UI rendering, fonts, picking, focus and Feathers. Check that another workspace member has not silently enabled a missing feature.
- [ ] Draw the startup and update order. Give one plugin ownership of each resource, message and system set. Explain when registration order matters and where explicit scheduling is necessary. Keep the simulation usable in tests without a window, UI, translator or file access.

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

- [ ] **Enhanced Input.** Start with application and modal contexts. After picking and focus dispatch, stage widget inputs before `EnhancedInputSystems::Update`. Collect after `EnhancedInputSystems::Apply`. Revalidate after modal changes and before consuming commands. Demonstrate press, release and held input separately. Leave typing, clipboard and IME with the text widget.
- [ ] **Feathers.** Build the layout with `bsn!`. Show reusable styling, keyboard traversal, focus restoration, pointer blocking, accessible names and hover or focus help. Exercise Space on a focused button without also activating the global shortcut. Keep decorative badge children from intercepting clicks.
- [ ] **Fluent.** Include the Cargo metadata path, runtime `codegen` and build-only `build` dependencies, `build.rs`, catalogue configuration, generated accessors and embedded manifest. Group FTL messages by context and preserve typed variable comments. Include a parameterised message and a plural example.
- [ ] **Language changes.** Demonstrate system selection, fallback, an explicit choice and a live switch. Keep the old language until the new catalogue is ready and recover from failure. Refresh existing widgets without resetting state. Include British English and a development-only expanded pseudo-locale, and explain how to add a release locale.

**Checkpoint B** — Review the short guide and the interaction trace. A reader should be able to predict what happens when Space is pressed while a dialog owns focus, and how a label changes language without changing the action.

## Stage 5 — Settings, errors and testing

- [ ] Start with embedded, commented TOML defaults. Show precedence from defaults to saved overrides to optional launch overrides. Keep the editable draft separate. Preview rotation speed, cancel to restore it, apply to persist and reset to inherit future defaults. Avoid persisting a temporary launch value.
- [ ] Keep sparse updates, comment preservation, validation, external edit detection and safe replacement in a focused persistence example. Compare explicit Apply with debounced autosave and an exit flush for immediate controls. Isolate tests from real user settings.
- [ ] Use `thiserror` to preserve causes and context at the owning layer. Translate recoverable failures at presentation time. Test failed loads and writes without losing a draft or overwriting an invalid file.
- [ ] Separate pure Rust tests, schedule-driven Bevy tests and checks needing a real window. Exercise input through press and release, modal conflicts, focus loss, duplicate activation, locale contracts, preview rollback, restart and reset. Document the expected state after each action.

## Stage 6 — Build the reference application

- [ ] Prototype under ignored `experiments/` as an independent Cargo workspace. Copy it outside the repository for verification. No parent manifest, shared build output, path dependencies into this project or loose catalogue files should be necessary.
- [ ] Render a procedurally generated coloured cube. Support Space and a Feathers pause button, a speed slider in a settings modal, a language picker and translated help. Use the same action and persistence routes described in the guide.
- [ ] From a clean directory, build and test with the lockfile, run formatting and Clippy, then build a release executable. Check embedded resources from a different working directory. Record platforms actually tested and distinguish manual checks from automated results.
- [ ] Ask the user to check pointer and keyboard parity, modal focus, expanded text at 800 × 600, live language changes and persistence after restart. Verify the release does not expose the test locale.
- [ ] Give a fresh reader only the proposed portable materials. Ask them to add a second translated control and a test. Record any missing step or dependency on repository knowledge.

**Checkpoint C** — Review the working example and clean-room results. Decide which complexity is useful to a new application and which belongs in optional recipes.

## Stage 7 — Distribution and maintenance

- [ ] Compare a self-contained skill with a bundled example, a skill pointing to a versioned template, and an independent template repository. Prefer the independent template if separate dependency testing justifies its maintenance. Choose one authoritative copy of the example.
- [ ] Make the approved materials durable before retiring the prototype. Verify relative links and version references after copying them out of this repository. Obtain separate approval before creating or publishing an external repository.
- [ ] Define an upgrade checklist for Rust, Bevy, Enhanced Input and Fluent. Recheck feature selection, generated code, focus and schedule ordering, packaging and tests. Record the last verified combination and known platform gaps.

**Checkpoint D** — Confirm a fresh project can start from the distributed guide, build the example and extend it without consulting the source application.

## Review log

| Checkpoint | Evidence | Decision |
| --- | --- | --- |
| Scope · 29 December 2026 | [Plan 23](plan_00023_agent_guidance.md) and `bdd522d` | Plan reusable Bevy guidance alongside project-specific workflow improvements. |
| A · Portable scope | | |
| B · Integration guide | | |
| C · Reference application | | |
| D · Distribution | | |
