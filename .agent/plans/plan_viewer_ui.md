# animatrwr — Viewer redesign with Bevy Feathers

**Status** — Planned · U1 next · Bevy 0.20.1 · Starting revision `0668eda`

Keep the character in the centre of the screen. Replace the wall of shortcut text with compact, clickable controls that teach their keyboard equivalents. Use Feathers and `bsn!` for the HUD, search and selection. Bind controls through [Enhanced Input](plan_enhanced_input.md) and present them using [typed Fluent messages](plan_i18n.md).

## Shared delivery schedule

See the [combined roadmap](plan_ui_and_i18n.md) for the stage order. Each row ends with **one joint review**. Tick tasks as verified, record evidence in all three review logs and stop for user approval before the next row. A stage spanning several rows can be signed off in parts.

| Phase | Viewer work | Enhanced Input | Localisation work | Checkpoint | Status |
| --- | --- | --- | --- | --- | --- |
| 1 | [U1 · Baseline and window modes](#u1-window-management) | [E1 · Plugin and F11](plan_enhanced_input.md#e1-foundation) | [I1 · Fluent foundation](plan_i18n.md#i1-fluent-foundation) | A · Foundations | Next |
| 2 | [U2 · Theme, BSN and bone button](#u2-theme-and-bsn) | [E2 · Colour action](plan_enhanced_input.md#e2-one-action-end-to-end) | [I2 · Language and tooltip](plan_i18n.md#i2-language-selection) | B · First integrated control | Pending |
| 3 | [U3 · Actions and focus](#u3-actions-and-focus), [U4 · Prototypes](#u4-procedural-icons) | [E3 · Contexts and dispatch](plan_enhanced_input.md#e3-contexts-and-dispatch) | [I3 · Typed presentation](plan_i18n.md#i3-typed-presentation) | C · Visual language | Pending |
| 4 | Finish U4 and [U5 · Main interface](#u5-main-interface) | [E4 · Viewer and cameras](plan_enhanced_input.md#e4-viewer-and-camera-controls) | [I4 · HUD, help and controls](plan_i18n.md#i4-viewer-coverage) | D · Main interface | Pending |
| 5 | [U6 · Search and selection](#u6-search-and-selection) | [E5 · Modal input](plan_enhanced_input.md#e5-picker-and-modal-input) | I4 · Search and packages | E · Search | Pending |
| 6 | [U7 · Visual refinement](#u7-refinement-and-verification) | [E6 · Transition tests](plan_enhanced_input.md#e6-transition-and-language-tests) | Finish I4 and [I5 · Layout tests](plan_i18n.md#i5-validation-and-contributor-guide) | F · Localisation stress test | Pending |
| 7 | U7 · Regression checks and documentation | [E7 · Final input audit](plan_enhanced_input.md#e7-final-verification) | I5 · Validation and contributor guide | G · Final acceptance | Pending |

## Layout

The sketch shows placement in the interactive single viewer. Bracketed keys stand in for illustrated buttons. Each shortcut stays visible on a small badge along the lower edge of its button. The language selector displays the language name.

```text
┌────────────────────────────────────────────────────────────────────────┐
│ FPS · frame time     Model  [index/total]  name       [F] [F1] [en-GB] │
│ Voxels · reduction   Clip   [index/total]  name · state                │
│ Package · animation library · origin                                   │
│                                                          ┌───────────┐ │
│                                                          │  Camera   │ │
│                                                          │  [Q] [E]  │ │
│                                                          │  [A] [D]  │ │
│                                                          │  [W] [S]  │ │
│                       Character                          ├───────────┤ │
│                                                          │  Display  │ │
│                                                          │  [G] [B]  │ │
│                                                          │  [C] [V]  │ │
│                                                          ├───────────┤ │
│                                                          │  Special  │ │
│                                                          │ [F5][F12] │ │
│                                                          └───────────┘ │
│               [K][M]  [P][,][ Space ][.][N][L]     [X][F11][H]         │
└────────────────────────────────────────────────────────────────────────┘
```

Use dark panels over the existing dark viewport. Keep the model and camera projection unchanged. Anchor the status area to the top, the playback dock to the bottom centre and tool groups to the right. Keep transient messages clear of the dock.

At smaller logical sizes, wrap status fields first, then compact group headings and wrap the dock by group. Allow scrolling within overflowing panels. Elide long asset names at a character boundary and expose their full value on hover and focus. Preserve the shortcut badges, usable hit areas and access to every action.

## Starting points

| Current responsibility | Migration constraint |
| --- | --- |
| [Application startup](../../src/main.rs) and [CLI](../../src/cli.rs) | Both windowed paths start at 800×600. Headless capture already owns `--width` and `--height`. |
| [HUD](../../src/plugins/viewer/ui/hud.rs) | One cached text block combines counters, selection, help and notices. Keep statistics independent of the slower-changing labels. |
| [Viewer scheduling](../../src/plugins/viewer/mod.rs) and [controls](../../src/plugins/viewer/controls.rs) | Preserve mode → search → shortcut ordering inside the animation control set. Read the evaluated pose after animation. |
| [Camera](../../src/plugins/viewer/camera.rs) | Orbit input runs in PreUpdate. Bevy's free camera handles keyboard, pointer capture and scroll in the fixed-loop preparation schedule. |
| [Search](../../src/plugins/viewer/ui/search.rs) and [switching](../../src/plugins/viewer/switch.rs) | Retain filtering, row reuse, pending choices and cancellation. Decouple loading from the presence of a particular text entity. |
| [Timed runs](../../src/plugins/viewer/benchmark.rs) and [photographs](../../src/plugins/viewer/photo.rs) | The benchmark drives X programmatically. F12 snapshots the completed frame in Last. Preserve both timing contracts. |

## U1 Window management

- [ ] Record the existing 800×600 single view, grid, picker and a release Quick benchmark before changing the HUD. Record revision, package, GPU, scale factor and run settings for comparison at G.
- [ ] Start the interactive viewer in borderless fullscreen on the current monitor. Keep the default desktop resolution and respect OS scaling.
- [ ] Add `--window-size WIDTHxHEIGHT` to start a resizable window. Parse two positive physical pixel dimensions. Reject missing, zero, overflowing or malformed values with a useful example.
- [ ] Restrict this flag to interactive startup. Reject combinations with timed benchmarking, headless rendering and package inventory or check commands. Keep timed runs fixed at 800×600.
- [ ] After capturing the baseline, use [E1's F11 action](plan_enhanced_input.md#e1-foundation) to switch modes without resetting the scene. Remember the last windowed dimensions for the session, using 1280×720 for the first return from default fullscreen. Share this behaviour with the button in U5.
- [ ] Verify startup, repeated toggles, manual resizing, switching views with X and F12 viewport dimensions. Confirm the old window size remains available explicitly.

```powershell
cargo dev
cargo dev -- --window-size 1280x720
cargo dev -- --window-size 800x600
```

**Checkpoint A** — Review both startup modes, F11 restoration and the independent [Fluent smoke test](plan_i18n.md#i1-fluent-foundation). The old interface remains usable during migration.

## U2 Theme and BSN

- [ ] Add `bevy_feathers` to the application's Bevy features alongside E1's `bevy_scene`. Keep workspace defaults and the four library manifests unchanged. Check which focus, picking, scene and widget plugins are already registered.
- [ ] Register Feathers and the dark theme once through the viewer. Preserve `ViewerPlugin::default()` and keep UI setup out of Photographrwr's headless runtime. Exercise the minimal windowless viewer test harness.
- [ ] Define shared spacing, icon scale, text styles, panel colours, borders and focus outlines. Distinguish hover, pressed, toggled, keyboard focus and disabled states with shape or contrast as well as colour.
- [ ] Create reusable `bsn!` scenes for panels, themed labels, tool buttons, shortcut badges and translated tooltips. Use `FeathersToolButton` with an image and text badge as its caption. Make decoration ignore picking so the entire control is clickable.
- [ ] Build one complete example beside the existing HUD. Generate a coloured bone once, derive its C badge from [E2's colour action](plan_enhanced_input.md#e2-one-action-end-to-end), bind the [typed tooltip](plan_i18n.md#i2-language-selection) and send activation through the action's custom binding. Read the current state from `VoxelRenderSettings`.

**Checkpoint B** — Run `cargo dev`. Review the actual bone icon, badge, contrast, focus, translated tooltip and toggled appearance. Verify that clicking once and pressing C once restores the original colours. Extend this pattern after review.

Reference implementation — [Bevy Feathers gallery](https://bevy.org/examples/ui-user-interface/feathers-gallery/).

## U3 Actions and focus

```mermaid
flowchart LR
    K[Physical bindings] --> A[Enhanced Input actions]
    P[Feathers activation] --> V[Custom bindings]
    V --> A
    A --> G[Mode and focus checks]
    T[Timed benchmark] --> X[Mode transition]
    G --> X
    G --> S[Playback, display and capture]
    A --> C[Continuous camera input]
    X --> V[Viewer state]
    S --> V
    C --> V
    V --> U[Stateful controls and translated labels]
```

- [ ] Use [E3's action definitions and eligibility checks](plan_enhanced_input.md#e3-contexts-and-dispatch) for icons, shortcut badges, aliases, disabled states and typed descriptions. Keep the current viewer resources authoritative for toggle and playback state.
- [ ] Feed activation and held state into the registered custom bindings. Reuse IDs across widget rebuilds. Only the input layer dispatches commands and deduplicates requests.
- [ ] Give the active modal first claim on input. Outside modals, Tab and Shift+Tab move keyboard focus. Enter or Space activates a keyboard-focused control exactly once. Clear pointer-acquired button focus after activation so Space resumes ordinary playback. Escape releases toolbar focus.
- [ ] Keep timed runs read-only while E3 switches the benchmark to direct mode requests. Route F12 through E4's Last-stage capture request.
- [ ] Supply directional press, hold, release and cancellation to [E4's camera actions](plan_enhanced_input.md#e4-viewer-and-camera-controls). Review a short tap and sustained movement separately. Cancel held input on pointer cancellation, lost focus, view change, hidden controls or modal entry.
- [ ] Ensure UI clicks and wheel scrolling never steer the camera underneath. Release free-camera capture while a modal is open. Preserve right-button look or orbit in the unobstructed viewport and M to release captured input.
- [ ] Test the behaviour with keyboard-only, pointer-only and mixed input. Include Space after clicking C, clicking an overlaid badge, holding a movement key while opening search and closing a modal without triggering a shortcut.

## U4 Procedural icons

Draw original pixel-art icons into small transparent RGBA images using integer lines, filled rectangles, circles and silhouettes. Cache handles by icon and visual variant for the viewer lifetime. Scale with nearest-neighbour sampling and keep text out of the pixel data. Avoid generating images during normal frame updates.

- [ ] Prototype the coloured bone, photograph, play/pause/replay and three hollowing states. Show them at normal and high DPI, including on disabled and focused buttons.
- [ ] Review the visual language at C, then complete the remaining icons for D. Verify cached handle reuse across repeated view and language changes.

| Group | Badge | Picture and behaviour |
| --- | --- | --- |
| Selection | F | Magnifier opens the appropriate search |
| Selection | K / M | Previous and next character silhouettes in single view |
| Playback | P / N | Skip arrows for previous and next clip. Retain ← and → aliases in help |
| Playback | , / . | Frame bars and arrows step backward or forward and pause |
| Playback | Space | Play, pause or replay according to the current clip |
| Playback | L | Circular arrows indicate loop override |
| Camera | A / D | Orbit left or right in single view, strafe in the grid |
| Camera | Q / E | Orbit up or down in single view, move down or up in the grid |
| Camera | W / S | Magnifiers zoom in or out in single view, arrows move forward or back in the grid |
| Grid camera | M | Pointer lock toggles capture. Explain keyboard release before capture |
| Grid camera | Shift, wheel | Fast movement and speed controls. Retain held Shift and wheel input |
| Display | G / B | Connected joints for skeletons and a T-pose for skinning bypass |
| Display | C / V | Coloured bone for model or bone colours and a monitor for VSync |
| Special | F5 | Solid, face-filtered and neighbour-filtered cubes cycle hollowing |
| Special | F12 | Camera saves the current single-view pose |
| View | X | Grid or single silhouette switches views |
| View | F11 / H | Expanding corners toggle fullscreen and an eye hides the HUD |
| Help | F1 | Question mark opens the complete mode-specific shortcut reference |

**Checkpoint C** — Approve the four prototype designs, badge placement, tap distance, hold speed, focus behaviour and state feedback. Record the chosen sizes, colours and spacing before drawing the remaining set.

## U5 Main interface

- [ ] Replace the HUD text block with persistent BSN scenes. Keep FPS and milliseconds together, voxels below, and package, library, origin, model, clip, indices and playback state available. Refresh only changed values.
- [ ] Count all spawned characters including off-screen ones. In British English retain `Voxels: X gpu` for Disabled and `Voxels: X gpu / Y src (Z%)` for Faces and Neighbours. Preserve the current precision and per-view defaults.
- [ ] Build the playback dock and grouped controls from U4. Hide single-only actions in the grid, explain temporarily disabled actions and make current toggle states visible. H hides the HUD and releases its focus. H restores it, and F still opens search independently.
- [ ] Provide translated hover and keyboard-focus tooltips, accessible names, F1 help with secondary shortcuts and mouse gestures, and the [session language selector](plan_i18n.md#i2-language-selection). Keep tooltips inside the window.
- [ ] Show loading, rejection, failure and photograph notices using structured state. Keep UI on the live camera. Preserve screenshot filenames, transparency and exclusion of skeleton lines.
- [ ] Use a compact read-only HUD for timed runs. Keep counters, selection, benchmark phase and progress. Avoid per-frame reformatting of static labels or triggering catalogue enumeration.

**Checkpoint D** — Inspect `cargo dev` in single view and LAB BENCH. Exercise every control and its shortcut, including F5 cycling, F12 success and busy states, loop replay, hidden HUD recovery and the embedded fallback.

## U6 Search and selection

- [ ] Rebuild the modal using BSN with a Feathers text field, tabs, scrolling list and selectable rows. Autofocus the field, retain the query while browsing and delegate navigation and confirmation to [E5's modal context](plan_enhanced_input.md#e5-picker-and-modal-input). Leave text editing and IME composition with the field.
- [ ] Keep Models & Clips, Packages and Libraries in single view. Offer animation search only in the grid. Preserve click and Tab / Shift+Tab switching without allowing default tab traversal to escape the modal.
- [ ] Preserve first-match highlighting after typing, no initial selection for an empty query, Up/Down browsing, explicit Enter or click, Escape cancellation, wheel, Page Up/Down, Home and End. Reveal the active row after layout. Let IME composition finish before treating Enter as confirmation.
- [ ] Retain stable choices and reuse filtered rows. Separate translated display labels from the search index. Check that hidden results cannot receive focus or clicks, and avoid competing navigation from the text field and list.
- [ ] Preserve the session library suggestion for a returning package, requiring confirmation. Keep the current scene during replacement. Expose cancellable progress, rejected counts and errors through the [localised picker](plan_i18n.md#i4-viewer-coverage).
- [ ] Extend the [picker tests](../../src/plugins/viewer/ui/search/picker_tests.rs) and [viewer tests](../../src/plugins/viewer/tests.rs). Cover query editing, no results, late rows, interrupted scans, library changes, failed replacements and selecting a clip for every grid member.

**Checkpoint E** — Review keyboard and mouse selection in both views. Try `dog`, a query containing shortcut letters, a model-only package and a failed replacement. Confirm keyboard focus, camera control and the old scene recover correctly.

## U7 Refinement and verification

- [ ] Review fullscreen, 1280×720, 800×600 and high-DPI windows in both test languages. Check narrow layouts, long names, tooltips, search rows, modal scrolling, focus outlines and the character silhouette.
- [ ] Check that refreshing labels never recreates the camera, character, picker inventory or icon cache. Repeat language changes, grid transitions and package switches.

**Checkpoint F** — Compare the same views with British English and expanded text. Record screenshots, viewport sizes and scale factors alongside the E6 input results. Resolve clipping, missing glyphs, overlaps and unexpected focus changes before final checks.

- [ ] Run the checks below and the [localisation validation](plan_i18n.md#i5-validation-and-contributor-guide). Record installed-content or graphics limitations explicitly.
- [ ] Compare a matched release Quick run with U1. Record median and P95 playback times, transition timings, geometry and cache counters. Repeat unexpected regressions under matching conditions and investigate idle UI work.
- [ ] Compare F12 with the live scene at matching physical dimensions and inspect a headless PNG. Check that the HUD, picker, notifications and skeleton lines stay out of photographs.
- [ ] Update [viewer controls](../../README.md#viewer-controls), startup examples, layout, shortcut help, language selection and benchmark guidance. Keep all workspace library APIs independent of the new UI.

```powershell
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p rwr_catalog --no-default-features --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test -p rwr_catalog --no-default-features --locked
cargo test -p rwr_catalog --features bevy --locked
cargo test --workspace --locked -- --ignored --test-threads=1
cargo doc --workspace --no-deps --locked
cargo run --release --locked -- --benchmark
```

**Checkpoint G** — Review verification, documentation, performance and remaining limitations together with the [input](plan_enhanced_input.md#review-log) and [i18n](plan_i18n.md#review-log) evidence. Archive all three plans and the roadmap together after sign-off.

## Review log

| Checkpoint | Revision | Command, settings and evidence | Decision |
| --- | --- | --- | --- |
| A · Foundations | | | |
| B · First integrated control | | | |
| C · Visual language | | | |
| D · Main interface | | | |
| E · Search | | | |
| F · Localisation stress test | | | |
| G · Final acceptance | | | |

## Future possibilities

- Compare procedural meshes or vector icons with cached pixel artwork if fractional scaling makes details hard to recognise.
- Explore a seekable animation timeline, remappable bindings and configurable tool groups after the current controls reach parity.
- Evaluate virtualised picker rows if large Workshop catalogues show measurable layout or input delays.
