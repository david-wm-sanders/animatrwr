# animatrwr — Context-aware controls with Bevy Enhanced Input

**Status** — Planned · E1 next · Bevy 0.20.1 · `bevy_enhanced_input` 0.27.2 · Starting revision `b10f331`

Give every viewer command one meaning whether it comes from a shortcut, a Feathers button or a held camera control. The active input contexts determine what a gesture means. For example, M selects the next model in single view, toggles pointer capture in LAB BENCH and types a letter in search.

Follow the [combined roadmap](plan_ui_and_i18n.md) and [shared delivery schedule](plan_viewer_ui.md#shared-delivery-schedule). Review each row with the matching UI and [localisation](plan_i18n.md) work. Keep application code and dependencies in the root package.

## Progress

| Stage | Deliverable | Integrates with | Review | Status |
| --- | --- | --- | --- | --- |
| [E1](#e1-foundation) | Plugin, context lifecycle and F11 | U1, I1 | A | Next |
| [E2](#e2-one-action-end-to-end) | C shortcut, button and translated description | U2, I2 | B | Pending |
| [E3](#e3-contexts-and-dispatch) | Action groups, focus, mode changes and benchmark driver | U3, I3, U4 prototypes | C | Pending |
| [E4](#e4-viewer-and-camera-controls) | Playback, display, capture and camera controls | U4, U5, I4 | D | Pending |
| [E5](#e5-picker-and-modal-input) | Search, selection and cancellation | U6, I4 | E | Pending |
| [E6](#e6-transition-and-language-tests) | Mixed input, context changes and translation stress tests | U7, I4, I5 | F | Pending |
| [E7](#e7-final-verification) | Remove remaining legacy readers, verify and document | U7, I5 | G | Pending |

## Ownership and data flow

```mermaid
flowchart TD
    K[Keyboard, mouse and wheel] --> B[Bindings in active contexts]
    W[Feathers activation and held controls] --> V[CustomInputs]
    V --> B
    B --> A[Typed actions]
    A --> D[Ordered viewer commands]
    A --> C[Continuous camera input]
    R[Timed benchmark driver] --> M[Mode transition]
    D --> M
    D --> S[Playback, display, picker and capture]
    T[Text and IME] --> Q[Feathers text field]
    Q --> S
    B --> H[Shortcut badges and help]
    L[Fluent messages] --> H
```

| Owner | Responsibility |
| --- | --- |
| Enhanced Input | Physical and virtual bindings, typed actions, modifiers, activation edges, holds, context priority and consumption |
| Viewer systems | Current mode, selection, playback state, camera, command eligibility, operation ordering and effects |
| Feathers | Widget focus, hit testing, pointer activation, text editing, IME and accessible presentation |
| Fluent | Descriptions, hints, state and disabled reasons keyed by stable action identity |
| Benchmark | Deterministic mode requests and an independent check for real keyboard input during measurement |

Use one persistent viewer controller entity with registered context components and their action entities. Keep it alive when replacing a character, camera controller, catalogue or translated widget. The grid uses the same controller regardless of model count.

Define typed `InputAction` markers and bind them with `Actions<Context>` and `Bindings` in `bsn!`. Keep a stable viewer action ID for widget references, icon lookup, presentation and queued commands. Describe each default physical binding once, including aliases, modifiers and axis direction. Use those definitions to construct bindings and project human-readable shortcuts for the [control map](plan_viewer_ui.md#u4-procedural-icons). Exclude internal custom binding IDs from display.

## Context and action map

Use `ContextActivity<C>` for eligibility and explicit `ContextPriority<C>` for overlapping contexts. Prioritise cancellation, then modal navigation, then focused widgets, then view-specific controls and shared shortcuts. Disable unrelated groups while a modal is open. Consumption alone cannot protect unbound letters typed into a search field.

Enhanced Input does not automatically follow Bevy's `InputFocus`. Bridge focus and pointer ownership explicitly. Use `ActionSources` only when a whole device channel should be blocked across all Enhanced Input contexts. Keep keyboard input available to the active picker context and prevent background actions through context activity. Feathers widget navigation has its own event handling, so test it alongside action consumption.

| Active context or state | Actions and defaults | Restrictions |
| --- | --- | --- |
| Shared interactive controls | F search, F1 help, F11 fullscreen, H HUD, X change view, G skeleton, B bind pose, C colours, V VSync, F5 hollowing | Validate readiness before execution. H restores a hidden HUD. X requires a usable catalogue. |
| Playback | Space play/pause/replay, comma/period step, P/N and ←/→ change clip, L loop | Affect the selected player or the whole grid. Preserve current replay, stepping and cross-fade behaviour. |
| Single view | K/M previous/next model, F12 photograph | Require a usable selection. Guard capture during switching, a pending snapshot or a save. |
| Orbit camera | A/D horizontal orbit, Q/E up/down, W/S zoom, RMB drag | Use the existing orbit target and sensitivity. |
| Grid camera | A/D strafe, W/S forward/back, Q/E down/up, left Shift fast, wheel speed, RMB look, M capture | Preserve existing free-camera axis shortcuts and their reverse modifier. Release capture on modal entry, focus loss and exit. |
| Toolbar focus | Tab / Shift+Tab traversal, Enter or Space activation, Escape release | Feathers handles focused widget activation once. Suppress competing playback or camera actions on those gestures. |
| Search | Tab / Shift+Tab, Up/Down, Enter or numpad Enter, Escape, Home/End, Page Up/Down, wheel, row and tab clicks | Search owns navigation. Grid search has clips only. Text entry owns characters, caret edits and composition. |
| Package replacement | Escape and a cancel button | Only cancel the current request. Discard stale completions and retain the visible scene. |
| Help or language picker | Navigate, activate, dismiss | Confine focus to the open panel. Do not change viewer mode or playback underneath. |
| Timed run or unfocused window | No interactive viewer actions | Keep benchmark automation independent. Clear held movement, pending taps and captured pointers. |

The table groups behaviour. Split contexts where activation differs, such as orbit and grid cameras. Keep readiness checks for individual commands in one viewer predicate shared with disabled buttons. A state change between input collection and execution must invalidate an obsolete request.

## E1 Foundation

- [ ] Together with U1, capture existing keyboard and camera behaviour and a matched Quick benchmark before migration. Include free-camera speed, pointer lock, scroll and axis snapping. Record test fixtures that press keys then run only Update.
- [ ] Add the following entry to the [root application dependencies](../../Cargo.toml). Keep the four reusable libraries unchanged. Use explicit context activity with the existing viewer resources. No Bevy state machine or binding serialisation is required.

```toml
bevy_enhanced_input = { version = "0.27.2", default-features = false }
```

- [ ] Enable the application's `bevy_scene` feature for input BSN now. U2 adds Feathers later. Check the lockfile, Bevy feature unification, dynamic linking and strict Clippy. Confirm the plugin and scene setup work with the minimal viewer test app.
- [ ] Register `EnhancedInputPlugin` once and register contexts through `add_input_context` in [ViewerPlugin](../../src/plugins/viewer/mod.rs). Keep package commands, headless Photographrwr and standalone voxel animation independent of viewer input.
- [ ] Implement F11 through the new path from its first appearance. U1 owns the window operation and E1 owns the shortcut. Gate it on window focus, existing search state and absence of timed runs. Verify that holding F11 toggles only once.
- [ ] Add a test helper that runs full app frames with real press, hold and release input. Keep command-level tests for business logic and binding-level tests for actual input evaluation.

**Checkpoint A** — Verify default fullscreen, windowed startup and F11 with the existing HUD, plus the I1 smoke test. Existing shortcuts continue to work during incremental migration.

References — [0.27.2 crate documentation](https://docs.rs/bevy_enhanced_input/0.27.2/bevy_enhanced_input/) · [Context evaluation](https://docs.rs/bevy_enhanced_input/0.27.2/bevy_enhanced_input/context/) · [Custom input storage](https://docs.rs/bevy_enhanced_input/0.27.2/bevy_enhanced_input/context/input_reader/custom/).

## E2 One action end to end

- [ ] Move C out of [display shortcuts](../../src/plugins/viewer/controls.rs) in the same change that enables its boolean action. Apply a `Press` condition on the physical binding. A held key must fire once.
- [ ] Register a stable `CustomInput` through `CustomInputs::register_input` and add `Binding::Custom` to that action. Queue a one-evaluation pulse from Feathers activation. Explicitly clear it after sampling. Handle consecutive clicks without requiring an empty frame between pulses.
- [ ] Stage available widget input before `EnhancedInputSystems::Update`. Buffer later arrivals for the next evaluation and discard requests if focus or context changes. Use the action's fired value once per evaluation. Never write simulated keys into Bevy's global input resources.
- [ ] Feed U2's coloured-bone button and I2's tooltip from the same action ID. Derive the badge from its physical binding and the selected appearance from `VoxelRenderSettings`.
- [ ] Test key alone, pointer alone, keyboard activation of a focused button, two consecutive clicks, holding C and a simultaneous key and click. Check that search, hidden buttons and timed runs never leak a click.

**Checkpoint B** — One C action drives the real model and button in both test languages. Changing language or recreating the widget cannot register duplicate bindings.

## E3 Contexts and dispatch

- [ ] Extend the prototype with the context map above. Keep existing handlers working for unmigrated commands. Delete each old shortcut reader when its replacement becomes active.
- [ ] Before evaluation, synchronise activity from mode, modal, focus and benchmark state. Apply `ActionSettings::require_reset` where held keys could carry across contexts. Use explicit consumption for competing bindings and test Shift+Tab before plain Tab. Keep unrelated controls available when only the pointer is over a panel.
- [ ] After Enhanced Input applies action values, collect discrete requests once into an ordered frame buffer. Use typed continuous values for motion. Preserve `ViewerSet::Mode → Search → Shortcuts` within `VoxelAnimSet::Controls`. Recheck the active owner after mode or modal changes, including the frame that opens or closes search.
- [ ] Move X onto a shared mode request handled by [grid transitions](../../src/plugins/viewer/stress_test.rs). Replace [benchmark](../../src/plugins/viewer/benchmark.rs) synthetic X presses and resets with requests to the same operation before the mode set. Retain the separate real-key abort, sample counts and five-frame transition windows. Do not enable interactive actions to drive automation.
- [ ] Connect U3 focus and I3 presentation to the action descriptors. Verify toolbar Space cannot also toggle playback and clicking a button returns ordinary shortcut behaviour. Prototype held directions with the U4 controls before approving movement feel.

**Checkpoint C** — Review input priority and the U4 prototypes. Exercise X in both directions, held keys through modal changes, competing shortcut aliases and benchmark-driven transitions. Confirm the timing path still crosses the same frame boundaries.

## E4 Viewer and camera controls

- [ ] Migrate all remaining non-picker commands from the action map alongside U5, including F, F1, H, playback, display, F5 and F12. Keep the old picker's navigation behind its modal boundary until E5. Check the meanings of M and Q/E on both sides of X.
- [ ] Deliver one accepted photograph request to [the Last-stage snapshot](../../src/plugins/viewer/photo.rs). Consume it once after pose, transforms and camera updates. Reject stale or busy requests without queueing an extra photograph.
- [ ] Feed [single-camera motion](../../src/plugins/viewer/camera.rs) from typed orbit, zoom, drag and pointer-delta actions before the pan-orbit update. Retain the existing target, zoom start/end transitions and RMB behaviour.
- [ ] Replace the raw-input portion of Bevy's free-camera controller with a viewer-owned action-driven update in the same fixed-loop preparation slot. Keep camera movement, orientation, friction, speed scaling, axis snapping and capture/release semantics. Do not run the original key reader alongside the replacement.
- [ ] Use signed axes for movement, `Vec2` for pointer deltas and boolean actions for holds. Combine opposite directions by cancellation and clamp duplicate directions. Preserve diagonal speed. Scale held movement by elapsed time and apply mouse deltas and wheel steps once, without an extra time factor or repeated pixel conversion.
- [ ] Connect press-and-hold buttons through custom values. A short released tap gives the agreed minimum movement once. Clear held values on release, cancellation, lost focus, hidden HUD, view change and modal entry. Never turn a cancelled hold into a final nudge.
- [ ] Check grid pointer capture using M and RMB independently. Route wheel input over a scrollable UI surface solely to that surface. Confirm F12 still captures a clean image while a button has focus.

**Checkpoint D** — Compare every [U5 control](plan_viewer_ui.md#u5-main-interface) with its shortcut in both views. Test simultaneous held input, low and high frame rates, cursor recovery, filtered geometry and screenshot timing.

## E5 Picker and modal input

- [ ] Move viewer navigation commands from [search](../../src/plugins/viewer/ui/search.rs) into the picker context alongside U6. Delegate text insertion, deletion, paste, cursor edits and IME composition to the focused Feathers field. The opening F must never appear in the query.
- [ ] Route widget activation through the same selection and cancellation commands as keyboard actions. Keep the chosen row or tab identity as data. Discard stale, hidden or disabled targets and keep the current selection separate from the highlighted row.
- [ ] Give each gesture one owner. Keep tab cycling inside search, arrow repeat for browsing, non-repeating confirmation, and wheel or page scrolling. Suppress competing Feathers default navigation. Let an active IME finish or cancel composition before handling Enter or Escape as a picker command.
- [ ] Apply text edits, refresh matches, navigate and then confirm within the same frame. Preserve ordered navigation and repeats through a local event queue when a sampled boolean would collapse multiple events. Keep that adapter confined to the active field or list.
- [ ] Suspend ordinary controls during replacement. Escape cancels the request once. Restore the correct context on success, cancellation, rejection or close, with no held movement or accidental confirmation.

**Checkpoint E** — Extend [picker tests](../../src/plugins/viewer/ui/search/picker_tests.rs) and [viewer tests](../../src/plugins/viewer/tests.rs). Cover `xmas`, literal F and spaces, empty results, multiple edits plus Enter in one frame, numpad Enter, arrows, Shift+Tab, library suggestions, cancellation and grid-only clip selection.

## E6 Transition and language tests

- [ ] Exercise focus loss during an orbit, held camera button, pointer capture and a queued click. Restore focus while a key remains down. Verify movement, toggles and taps require fresh input where appropriate.
- [ ] Repeat modal, grid, catalogue and language changes with the same controller. Count context, action and binding entities to detect leaks. Confirm no stale target survives a widget rebuild.
- [ ] Inspect help, badges and disabled reasons in both languages. Check M, Q/E, P/N aliases and grid-only controls. Language changes must leave bindings, current action state, picker highlight and camera unchanged.
- [ ] Exercise the expanded interface at the U7 sizes. Click badges and icon edges, scroll long lists and verify camera input stays confined to the viewport.

**Checkpoint F** — Record keyboard, mouse and mixed-input evidence with the [layout stress tests](plan_i18n.md#i5-validation-and-contributor-guide).

## E7 Final verification

- [ ] Audit direct `ButtonInput`, `KeyboardInput`, mouse accumulation, input run conditions and synthetic key presses. Document the remaining narrow uses for benchmark interruption, native text or ordered UI events and test injection. No parallel gameplay shortcut polling or second camera controller should remain.
- [ ] Replace tests that bypass PreUpdate for migrated bindings. Keep full-schedule coverage alongside direct command tests, including the installed catalogue and F12 GPU tests.
- [ ] Run the [shared checks and matched Quick benchmark](plan_viewer_ui.md#u7-refinement-and-verification). Compare stage order, abort behaviour, CSV shape, workload and frame times with A. Check the disabled input path in headless rendering.
- [ ] Document the action groups, focus rules and how to add a binding, icon, translated label and test together. Verify newly added actions cannot silently omit help or translation coverage.

**Checkpoint G** — Review all three implementation plans and the roadmap together. Archive all four documents after sign-off.

## Review log

| Checkpoint | Revision | Contexts, inputs and evidence | Decision |
| --- | --- | --- | --- |
| A · Foundations | | | |
| B · First integrated control | | | |
| C · Visual language | | | |
| D · Main interface | | | |
| E · Search | | | |
| F · Localisation stress test | | | |
| G · Final acceptance | | | |

## Future possibilities

Use the same typed actions for configurable bindings, conflict detection, alternative keyboard layouts, gamepads or touch. Keep the first migration focused on keyboard, mouse and the planned Feathers controls. Assess saved profiles and device-specific glyphs separately.
