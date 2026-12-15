# animatrwr — Context-aware controls with Bevy Enhanced Input

**Status** — E7 verified · G approved · Archived 15 December 2026 · Bevy 0.20.1 · `bevy_enhanced_input` 0.27.2 · Starting revision `b10f331`

Give every viewer command one meaning whether it comes from a shortcut, a Feathers button or a held camera control. The active input contexts determine what a gesture means. For example, M selects the next model in single view, toggles pointer capture in LAB BENCH and types a letter in search.

Follow the [combined roadmap](plan_00011_ui_and_i18n.md) and [shared delivery schedule](plan_00009_viewer_ui.md#shared-delivery-schedule). Review each row with the matching UI and [localisation](plan_00010_i18n.md) work. Keep application code and dependencies in the root package.

## Progress

| Stage | Deliverable | Integrates with | Review | Status |
| --- | --- | --- | --- | --- |
| [E1](#e1-foundation) | Plugin, context lifecycle and F11 | U1, I1 | A | Verified |
| [E2](#e2-one-action-end-to-end) | C shortcut, button and translated description | U2, I2 | B | Verified |
| [E3](#e3-contexts-and-dispatch) | Action groups, focus, mode changes and benchmark driver | U3, I3, U4 prototypes | C | Approved |
| [E4](#e4-viewer-and-camera-controls) | Playback, display, capture and camera controls | U4, U5, I4 | D | Approved |
| [E5](#e5-picker-and-modal-input) | Search, selection and cancellation | U6, I4 | E | Approved |
| [E6](#e6-transition-and-language-tests) | Mixed input, context changes and translation stress tests | U7, I4, I5 | F | Verified |
| [E7](#e7-final-verification) | Remove remaining legacy readers, verify and document | U7, I5 | G | Approved |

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

Define typed `InputAction` markers and bind them with `Actions<Context>` and `Bindings` in `bsn!`. Keep a stable viewer action ID for widget references, icon lookup, presentation and queued commands. Describe each default physical binding once, including aliases, modifiers and axis direction. Use those definitions to construct bindings and project human-readable shortcuts for the [control map](plan_00009_viewer_ui.md#u4-procedural-icons). Exclude internal custom binding IDs from display.

## Context and action map

Use `ContextActivity<C>` for eligibility and explicit `ContextPriority<C>` for overlapping contexts. Prioritise cancellation, then modal navigation, then focused widgets, then view-specific controls and shared shortcuts. Disable unrelated groups while a modal is open. Consumption alone cannot protect unbound letters typed into a search field.

Enhanced Input does not automatically follow Bevy's `InputFocus`. Bridge focus and pointer ownership explicitly. Use `ActionSources` only when a whole device channel should be blocked across all Enhanced Input contexts. Keep keyboard input available to the active picker context and prevent background actions through context activity. Feathers widget navigation has its own event handling, so test it alongside action consumption.

| Active context or state | Actions and defaults | Restrictions |
| --- | --- | --- |
| Shared interactive controls | Esc quit prompt, F search, F1 help, F11 fullscreen, H HUD, X change view, G skeleton, B bind pose, C colours, V VSync, F5 hollowing | Validate readiness before execution. H restores a hidden HUD. X requires a usable catalogue. |
| Playback | Space play/pause/replay, comma/period step, P/N and ←/→ change clip, L loop | Affect the selected player or the whole grid. Preserve current replay, stepping and cross-fade behaviour. |
| Single view | K/M previous/next model, F12 photograph | Require a usable selection. Guard capture during switching, a pending snapshot or a save. |
| Orbit camera | A/D horizontal orbit, Q/E up/down, W/S zoom, left Shift fast, RMB drag | Hold left Shift for 3× orbit and zoom speed with keys or direction buttons. Keep RMB sensitivity unchanged. |
| Grid camera | A/D strafe, W/S forward/back, Q/E down/up, left Shift fast, wheel speed, RMB look, M capture | Preserve existing free-camera axis shortcuts and their reverse modifier. Release capture on modal entry, focus loss and exit. |
| Toolbar focus | Tab / Shift+Tab traversal, Enter or Space activation, Escape opens quit confirmation | Feathers handles focused widget activation once. Suppress competing playback or camera actions on those gestures. |
| Search | Tab / Shift+Tab, Up/Down, Enter or numpad Enter, Escape, Home/End, Page Up/Down, wheel, row and tab clicks | Search owns navigation. Grid search has clips only. Text entry owns characters, caret edits and composition. |
| Package replacement | Escape and a cancel button | Only cancel the current request. Discard stale completions and retain the visible scene. |
| Help or language picker | Navigate, activate, dismiss | Confine focus to the open panel. Do not change viewer mode or playback underneath. |
| Quit confirmation | Y or click Yes to quit, any other key or click No to cancel | Default to No. Ignore held keys and consume the entire gesture before restoring viewer controls. |
| Timed run or unfocused window | No interactive viewer actions | Keep benchmark automation independent. Clear held movement, pending taps and captured pointers. |

The table groups behaviour. Split contexts where activation differs, such as orbit and grid cameras. Keep readiness checks for individual commands in one viewer predicate shared with disabled buttons. A state change between input collection and execution must invalidate an obsolete request.

## E1 Foundation

- [x] Together with U1, capture existing keyboard and camera behaviour and a matched Quick benchmark before migration. Include free-camera speed, pointer lock, scroll and axis snapping. Record test fixtures that press keys then run only Update.
- [x] Add the following entry to the [root application dependencies](../../../Cargo.toml). Keep the four reusable libraries unchanged. Use explicit context activity with the existing viewer resources. No Bevy state machine or binding serialisation is required.

```toml
bevy_enhanced_input = { version = "0.27.2", default-features = false }
```

- [x] Enable the application's `bevy_scene` feature for input BSN now. U2 adds Feathers later. Check the lockfile, Bevy feature unification, dynamic linking and strict Clippy. Confirm the plugin and scene setup work with the minimal viewer test app.
- [x] Register `EnhancedInputPlugin` once and register contexts through `add_input_context` in [ViewerPlugin](../../../src/plugins/viewer/mod.rs). Keep package commands, headless Photographrwr and standalone voxel animation independent of viewer input.
- [x] Implement F11 through the new path from its first appearance. U1 owns the window operation and E1 owns the shortcut. Gate it on window focus, existing search state and absence of timed runs. Verify that holding F11 toggles only once.
- [x] Add a test helper that runs full app frames with real press, hold and release input. Keep command-level tests for business logic and binding-level tests for actual input evaluation.

**Baseline · `252031d`** — [U1 evidence](plan_00009_viewer_ui.md#baseline--252031d) includes the original release run and F, Escape and X checks. The controller configuration and startup log establish grid movement at 80 units/s or 240 with left Shift, wheel speed scaling, RMB hold and M toggle capture. Numpad 7/3/1 snap to top/right/front, reversed with left Ctrl. Single orbit sensitivity is 1 and zoom sensitivity is 3. The [viewer tests](../../../src/plugins/viewer/tests.rs) use Update-only fixtures for F5, playback, loop, model selection, picker clicks and grid transitions. Migrate those fixtures with their actions. F12's GPU test injects keys in PostUpdate.

**Checkpoint A** — Verify default fullscreen, windowed startup and F11 with the existing HUD, plus the I1 smoke test. Existing shortcuts continue to work during incremental migration.

References — [0.27.2 crate documentation](https://docs.rs/bevy_enhanced_input/0.27.2/bevy_enhanced_input/) · [Context evaluation](https://docs.rs/bevy_enhanced_input/0.27.2/bevy_enhanced_input/context/) · [Custom input storage](https://docs.rs/bevy_enhanced_input/0.27.2/bevy_enhanced_input/context/input_reader/custom/).

## E2 One action end to end

- [x] Move C out of [display shortcuts](../../../src/plugins/viewer/controls.rs) in the same change that enables its boolean action. Apply a `Press` condition on the physical binding. A held key must fire once.
- [x] Register a stable `CustomInput` through `CustomInputs::register_input` and add `Binding::Custom` to that action. Queue a one-evaluation pulse from Feathers activation. Explicitly clear it after sampling. Handle consecutive clicks without requiring an empty frame between pulses.
- [x] Stage available widget input before `EnhancedInputSystems::Update`. Buffer later arrivals for the next evaluation and discard requests if focus or context changes. Use the action's fired value once per evaluation. Never write simulated keys into Bevy's global input resources.
- [x] Feed U2's coloured-bone button and I2's tooltip from the same action ID. Derive the badge from its physical binding and the selected appearance from `VoxelRenderSettings`.
- [x] Test key alone, pointer alone, keyboard activation of a focused button, two consecutive clicks, holding C and a simultaneous key and click. Check that search, hidden buttons and timed runs never leak a click.

**Checkpoint B** — One C action drives the real model and button in both test languages. Changing language or recreating the widget cannot register duplicate bindings.

## E3 Contexts and dispatch

- [x] Extend the prototype with the context map above. Keep existing handlers working for unmigrated commands. Delete each old shortcut reader when its replacement becomes active.
- [x] Before evaluation, synchronise activity from mode, modal, focus and benchmark state. Apply `ActionSettings::require_reset` where held keys could carry across contexts. Use explicit consumption for competing bindings and test Shift+Tab before plain Tab. Keep unrelated controls available when only the pointer is over a panel.
- [x] After Enhanced Input applies action values, collect discrete requests once into an ordered frame buffer. Use typed continuous values for motion. Preserve `ViewerSet::Mode → Search → Shortcuts` within `VoxelAnimSet::Controls`. Recheck the active owner after mode or modal changes, including the frame that opens or closes search.
- [x] Move X onto a shared mode request handled by [grid transitions](../../../src/plugins/viewer/stress_test.rs). Replace [benchmark](../../../src/plugins/viewer/benchmark.rs) synthetic X presses and resets with requests to the same operation before the mode set. Retain the separate real-key abort, sample counts and five-frame transition windows. Do not enable interactive actions to drive automation.
- [x] Connect U3 focus and I3 presentation to the action descriptors. Verify toolbar Space cannot also toggle playback and clicking a button returns ordinary shortcut behaviour. Prototype held directions with the U4 controls before approving movement feel.

**Checkpoint C** — Review input priority and the U4 prototypes. Exercise X in both directions, held keys through modal changes, competing shortcut aliases and benchmark-driven transitions. Confirm the timing path still crosses the same frame boundaries.

## E4 Viewer and camera controls

- [x] Migrate all remaining non-picker commands from the action map alongside U5, including F, F1, H, playback, display, F5 and F12. Keep the old picker's navigation behind its modal boundary until E5. Check the meanings of M and Q/E on both sides of X.
- [x] Deliver one accepted photograph request to [the Last-stage snapshot](../../../src/plugins/viewer/photo.rs). Consume it once after pose, transforms and camera updates. Reject stale or busy requests without queueing an extra photograph.
- [x] Feed [single-camera motion](../../../src/plugins/viewer/camera.rs) from typed orbit, zoom, drag and pointer-delta actions before the pan-orbit update. Retain the existing target, zoom start/end transitions and RMB behaviour.
- [x] Replace the raw-input portion of Bevy's free-camera controller with a viewer-owned action-driven update in the same fixed-loop preparation slot. Keep camera movement, orientation, friction, speed scaling, axis snapping and capture/release semantics. Do not run the original key reader alongside the replacement.
- [x] Use signed axes for movement, `Vec2` for pointer deltas and boolean actions for holds. Combine opposite directions by cancellation and clamp duplicate directions. Preserve diagonal speed. Scale held movement by elapsed time and apply mouse deltas and wheel steps once, without an extra time factor or repeated pixel conversion.
- [x] Connect press-and-hold buttons through custom values. A short released tap gives the agreed minimum movement once. Clear held values on release, cancellation, lost focus, hidden HUD, view change and modal entry. Never turn a cancelled hold into a final nudge.
- [x] Check grid pointer capture using M and RMB independently. Route wheel input over a scrollable UI surface solely to that surface. Confirm F12 still captures a clean image while a button has focus.

**Checkpoint D** — Compare every [U5 control](plan_00009_viewer_ui.md#u5-main-interface) with its shortcut in both views. Test simultaneous held input, low and high frame rates, cursor recovery, filtered geometry and screenshot timing.

## E5 Picker and modal input

- [x] Move viewer navigation commands from [search](../../../src/plugins/viewer/ui/search.rs) into the picker context alongside U6. Delegate text insertion, deletion, paste, cursor edits and IME composition to the focused Feathers field. The opening F must never appear in the query.
- [x] Route widget activation through the same selection and cancellation commands as keyboard actions. Keep the chosen row or tab identity as data. Discard stale, hidden or disabled targets and keep the current selection separate from the highlighted row.
- [x] Give each gesture one owner. Keep tab cycling inside search, arrow repeat for browsing, non-repeating confirmation, and wheel or page scrolling. Suppress competing Feathers default navigation. Let an active IME finish or cancel composition before handling Enter or Escape as a picker command.
- [x] Apply text edits, refresh matches, navigate and then confirm within the same frame. Preserve ordered navigation and repeats through a local event queue when a sampled boolean would collapse multiple events. Keep that adapter confined to the active field or list.
- [x] Suspend ordinary controls during replacement. Escape cancels the request once. Restore the correct context on success, cancellation, rejection or close, with no held movement or accidental confirmation.

**Input implementation** — Picker bindings gate an ordered list of keyboard edges. The focused Feathers field applies queued edits before filtering and confirmation, using Bevy’s native clipboard. Windowless tests register Fira Mono so cursor moves and deletion use real glyph layout. `cargo test --lib --locked` passed 91 tests, including cursor movement, IME composition and same-frame edits. Strict all-target Clippy passed.

### Checkpoint E refinements

- [x] E.1 · Increase key and button orbit speed to 540. Keep Shift at 3× and wheel zoom at one unmodified button tap per line. Check UI gating and fractional input.
- [x] E.2 · Keep picker wheel, keys and scrollbar on one scroll position. Preserve editor focus and prevent camera movement.
- [x] E.3 · Verify keyboard navigation and confirmation with wrapped package rows.

**E.1 checks** — At 20, 60 and 120 Hz, the camera tests covered Shift, simultaneous orbit and zoom, both wheel directions and a fractional trackpad step. Live 800×600 checks in `target/viewer-ui/e-camera/` confirmed wheel zoom and identical scene pixels when scrolling over the HUD.

**E.3 checks** — With ten long custom keys at 800×600, seven Down presses revealed the entire eighth result. Enter selected that package. Clicking the status cell of the first result after reopening selected its package. See `target/viewer-ui/e-final-wrap/`.

**Checkpoint E** — Extend [picker tests](../../../src/plugins/viewer/ui/search/picker_tests.rs) and [viewer tests](../../../src/plugins/viewer/tests.rs). Cover `xmas`, literal F and spaces, empty results, multiple edits plus Enter in one frame, numpad Enter, arrows, Shift+Tab, library suggestions, cancellation and grid-only clip selection.

## E6 Transition and language tests

- [x] Verify hover and Tab help share a timer and the popup never steals input or focus.

- [x] Escape opens quit confirmation outside other dialogs. Only a fresh Y confirms by keyboard. Consume all other presses and keep the timed benchmark isolated.

- [x] Exercise focus loss during an orbit, held camera button, pointer capture and a queued click. Restore focus while a key remains down. Verify movement, toggles and taps require fresh input where appropriate.
- [x] Repeat modal, grid, catalogue and language changes with the same controller. Count context, action and binding entities to detect leaks. Confirm no stale target survives a widget rebuild.
- [x] Inspect help, badges and disabled reasons in both languages. Check M, Q/E, P/N aliases and grid-only controls. Language changes must leave bindings, current action state, picker highlight and camera unchanged.
- [x] Exercise the expanded interface at the U7 sizes. Click badges and icon edges, scroll long lists and verify camera input stays confined to the viewport.

**E6 results · based on `007a869`** — All 16 tests selected by `cargo test --lib --locked -- losing_focus catalogue_and_language_cycles ui::tools` passed. Focus loss cancelled orbit, held input, queued clicks and grid capture. Four rounds of catalogue, modal, grid and language changes kept the same eight context instances and the same action, binding and row entities. Rebuilding tools cleared obsolete focus. Both languages showed the correct M, Q/E, P/N aliases, preset keys and disabled reasons.

In the [U7 matrix](plan_00009_viewer_ui.md#u7-refinement-and-verification), Tab and hover help, scrolling to the end of the picker and entering the grid worked in both languages. Clicking the C badge and icon edge at 800×600 toggled colours once per click. Automated wheel tests cover HUD, search and viewport ownership.

**Checkpoint F** — Record keyboard, mouse and mixed-input evidence with the [layout stress tests](plan_00010_i18n.md#i5-validation-and-contributor-guide).

## E7 Final verification

- [x] Audit direct `ButtonInput`, `KeyboardInput`, mouse accumulation, input run conditions and synthetic key presses. Document the remaining narrow uses for benchmark interruption, native text or ordered UI events and test injection. No parallel gameplay shortcut polling or second camera controller should remain.
- [x] Replace tests that bypass PreUpdate for migrated bindings. Keep full-schedule coverage alongside direct command tests, including the installed catalogue and F12 GPU tests.
- [x] Run the [shared checks and matched Quick benchmark](plan_00009_viewer_ui.md#u7-refinement-and-verification). Compare stage order, abort behaviour, CSV shape, workload and frame times with A. Check the disabled input path in headless rendering.
- [x] Document the action groups, focus rules and how to add a binding, icon, translated label and test together. Verify newly added actions cannot silently omit help or translation coverage.

**G input audit · based on `a61d0fa`** — Verified all 111 regular library tests and strict workspace Clippy. Test log under `target/viewer-ui/g-input2-2.log`. The registered-control test checks both languages and help views, including shared entries for snap and speed. The Shift+Tab fixture now sends physical key messages. Both direct picker activations run PreUpdate. Shortcut fixtures run the real PreUpdate binding pipeline before Update, with controlled animation time. Update-only calls now cover simulation ticks. The GPU test injects F12 at PostUpdate for the next PreUpdate.

| Remaining reader | Responsibility |
| --- | --- |
| [input.rs](../../../src/plugins/viewer/input.rs) | Press edges distinguish adjacent taps after action evaluation. Fresh key messages let cancellation win over simultaneous Y in the quit dialog. |
| [motion.rs](../../../src/plugins/viewer/input/motion.rs) | Mask a held direction until released after a context or mode change. Motion and wheel values come from actions. |
| [picker.rs](../../../src/plugins/viewer/input/picker.rs) | Preserve key order, navigation repeats and either Shift for reverse Tab after action evaluation. Native editing stays with the text widget. |
| [tools.rs](../../../src/plugins/viewer/ui/tools.rs) | Forward focused Tab to Bevy navigation outside picker and quit ownership. |
| [benchmark.rs](../../../src/plugins/viewer/benchmark.rs) | Any fresh key aborts the timed run. All interactive contexts are inactive. |

The viewer installs no second camera controller, raw mouse accumulator or parallel gameplay shortcut run condition. Synthetic keyboard messages are confined to tests.

**G runtime checks** — Both `252031d` and the current release aborted with exit 1 on a key press, with the same English diagnostic and no completed timing CSV. See `target/viewer-ui/g-abort-base/`, `g-abort/` and `g-progress/`. The timed startup test verifies the editor and panel are absent while translated progress remains available. The embedded model and translations can finish loading in either order, so the test waits for both. The [headless entry point](../../../src/main.rs) returns before adding `ViewerPlugin` or registering Enhanced Input. The headless GPU tests verify windowless capture without the viewer plugin.

**Checkpoint G** — Signed off on 15 December 2026. All four plans were archived together.

## Review log

| Checkpoint | Revision | Contexts, inputs and evidence | Decision |
| --- | --- | --- | --- |
| A · Foundations | Based on `0c191ea` | Full-frame F11 tests cover holds, repeats, focus loss, modal and benchmark suppression. Normal and dynamic builds, 77 application tests including doctests, strict workspace Clippy and formatting passed. | A held key could fire on context reactivation. Suppressed that edge and verified the regression test. Approved to proceed to B. |
| B · First integrated control | `85b6bc5` + U2 | One action, two bindings. Tests cover held C, two successive pulses, combined C and click, search, hidden controls, focus loss and timed runs. Widget recreation keeps the action entity and both bindings. | Stage after picking and focus dispatch. Space and Enter activate once. Space leaves playback unchanged while focused. Approved to proceed to C. |
| C · Visual language | `86e1bd5`, `635973e`, `b8ae199` | 167 regular and 12 installed or GPU tests passed, plus formatting, workspace check and strict Clippy. Quick used 267 models, 250 samples per state and three five-frame transitions each way. Playing medians varied from 21.82 to 22.25 ms over the first three runs. An interleaved baseline/current/baseline check gave 15.79 / 16.12 / 15.83 ms. Revisit entry cost at G (48.74 / 53.30 / 48.75 ms). Logs in `target/viewer-ui/c-quick*.log`. | Collect after Enhanced Input applies values to avoid a frame of lag. Tested aliases, focus, Shift+Tab, held A through search, pointer cancellation, grid wheel gating and F12. Review tap and hold before D. Approved after manual `cargo dev` review. |
| D · Main interface | `60160d7`, `7640ff0`, `79e6cf6` | Compared widget and shortcut actions in both views, taps and holds at 20 and 120 Hz, opposing directions, cursor release, grid snaps, F12 and playback after X. | A tap gives at least 1/12 s of movement. Changing views cancels held buttons and clears tool focus. Picker navigation stays on the existing implementation until E. Approved after manual `cargo dev` checks through `6b9312b`. |
| E · Search | `95adab0`, `0c1fbd2`, `9d479b2` | Live keyboard checks covered arrows, Page Down, Home, End, editing inside the query and explicit confirmation. Wheel scrolling advanced one row per notch. See `target/viewer-ui/e-wheel/`. | Tests cover same-frame edits, modal cancellation and IME composition. Native paste and OS IME still need hands-on review. |
| F · Localisation stress test | `007a869`, `2ac0e06` | [E6](#e6-transition-and-language-tests) covers focus recovery, controller reuse, shared shortcuts and pointer input. Earlier tests cover quit, hidden HUD, timed runs and popup ownership. | User approved through `e4f23dc` in `cargo dev`. The installed switching and F12 GPU tests passed. |
| G · Final acceptance | `edf32ee`, `4eaef68` | All checks passed. [Matched Quick runs](plan_00009_viewer_ui.md#release-comparison) retained stage order, abort behaviour, CSV and cache counters. The [guide](../../../docs/viewer-development.md) documents ownership, focus and binding coverage. | Approved 15 December 2026. See the [transition investigation](../plan_00013_lab_bench_transition_regression.md) for warm grid entry. |

## Future possibilities

Use the same typed actions for configurable bindings, conflict detection, alternative keyboard layouts, gamepads or touch. Keep the first migration focused on keyboard, mouse and the planned Feathers controls. Assess saved profiles and device-specific glyphs separately.
