# animatrwr — Viewer redesign with Bevy Feathers

**Status** — U7 verified · G approved · Archived 15 December 2026 · Bevy 0.20.1 · Starting revision `0668eda`

Keep the character in the centre of the screen. Replace the wall of shortcut text with compact, clickable controls that teach their keyboard equivalents. Use Feathers and `bsn!` for the HUD, search and selection. Bind controls through [Enhanced Input](plan_00012_enhanced_input.md) and present them using [typed Fluent messages](plan_00010_i18n.md).

## Shared delivery schedule

See the [combined roadmap](plan_00011_ui_and_i18n.md) for the stage order. Each row ends with **one joint review**. Tick tasks as verified, record evidence in all three review logs and stop for user approval before the next row. A stage spanning several rows can be signed off in parts.

| Phase | Viewer work | Enhanced Input | Localisation work | Checkpoint | Status |
| --- | --- | --- | --- | --- | --- |
| 1 | [U1 · Baseline and window modes](#u1-window-management) | [E1 · Plugin and F11](plan_00012_enhanced_input.md#e1-foundation) | [I1 · Fluent foundation](plan_00010_i18n.md#i1-fluent-foundation) | A · Foundations | Approved |
| 2 | [U2 · Theme, BSN and bone button](#u2-theme-and-bsn) | [E2 · Colour action](plan_00012_enhanced_input.md#e2-one-action-end-to-end) | [I2 · Language and tooltip](plan_00010_i18n.md#i2-language-selection) | B · First integrated control | Approved |
| 3 | [U3 · Actions and focus](#u3-actions-and-focus), [U4 · Prototypes](#u4-procedural-icons) | [E3 · Contexts and dispatch](plan_00012_enhanced_input.md#e3-contexts-and-dispatch) | [I3 · Typed presentation](plan_00010_i18n.md#i3-typed-presentation) | C · Visual language | Approved |
| 4 | Finish U4 and [U5 · Main interface](#u5-main-interface) | [E4 · Viewer and cameras](plan_00012_enhanced_input.md#e4-viewer-and-camera-controls) | [I4 · HUD, help and controls](plan_00010_i18n.md#i4-viewer-coverage) | D · Main interface | Approved |
| 5 | [U6 · Search and selection](#u6-search-and-selection) | [E5 · Modal input](plan_00012_enhanced_input.md#e5-picker-and-modal-input) | I4 · Search and packages | E · Search | Approved |
| 6 | [U7 · Visual refinement](#u7-refinement-and-verification) | [E6 · Transition tests](plan_00012_enhanced_input.md#e6-transition-and-language-tests) | Finish I4 and [I5 · Layout tests](plan_00010_i18n.md#i5-validation-and-contributor-guide) | F · Localisation stress test | Verified |
| 7 | U7 · Regression checks and documentation | [E7 · Final input audit](plan_00012_enhanced_input.md#e7-final-verification) | I5 · Validation and contributor guide | G · Final acceptance | Approved |

## Layout

The sketch shows placement in the interactive single viewer. Bracketed keys stand in for illustrated buttons. Each shortcut stays visible on a small badge along the lower edge of its button. The language selector displays the language name.

```text
┌────────────────────────────────────────────────────────────────────────┐
│    Package:  name                                    [F] [F1] [en-GB]  │
│ Animations:  library                                                   │
│      Model:  [index/total] name                                        │
│       Clip:  [index/total] name                                        │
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
│ FPS (ms) | Voxels: count gpu                                           │
└────────────────────────────────────────────────────────────────────────┘
```

Use dark panels over the existing dark viewport. Keep the model and camera projection unchanged. Anchor the status area to the top, the playback dock to the bottom centre and tool groups to the right. Keep transient messages clear of the dock.

At smaller logical sizes, wrap status fields first, then compact group headings and wrap the dock by group. Allow scrolling within overflowing panels. Elide long asset names at a character boundary and expose their full value on hover and focus. Preserve the shortcut badges, usable hit areas and access to every action.

## Starting points

| Current responsibility | Migration constraint |
| --- | --- |
| [Application startup](../../../src/main.rs) and [CLI](../../../src/cli.rs) | Both windowed paths start at 800×600. Headless capture already owns `--width` and `--height`. |
| [HUD](../../../src/plugins/viewer/ui/hud.rs) | One cached text block combines counters, selection, help and notices. Keep statistics independent of the slower-changing labels. |
| [Viewer scheduling](../../../src/plugins/viewer/mod.rs) and [controls](../../../src/plugins/viewer/controls.rs) | Preserve mode → search → shortcut ordering inside the animation control set. Read the evaluated pose after animation. |
| [Camera](../../../src/plugins/viewer/camera.rs) | Orbit input runs in PreUpdate. Bevy's free camera handles keyboard, pointer capture and scroll in the fixed-loop preparation schedule. |
| [Search](../../../src/plugins/viewer/ui/search.rs) and [switching](../../../src/plugins/viewer/switch.rs) | Retain filtering, row reuse, pending choices and cancellation. Decouple loading from the presence of a particular text entity. |
| [Timed runs](../../../src/plugins/viewer/benchmark.rs) and [photographs](../../../src/plugins/viewer/photo.rs) | The benchmark drives X programmatically. F12 snapshots the completed frame in Last. Preserve both timing contracts. |

## U1 Window management

- [x] Record the existing 800×600 single view, grid, picker and a release Quick benchmark before changing the HUD. Record revision, package, GPU, scale factor and run settings for comparison at G.
- [x] Start the interactive viewer in borderless fullscreen on the primary monitor. Use the window's current monitor for F11. Keep the desktop resolution and respect OS scaling.
- [x] Add `--window-size WIDTHxHEIGHT` to start a resizable window. Parse two positive physical pixel dimensions. Reject missing, zero, overflowing or malformed values with a useful example.
- [x] Restrict this flag to interactive startup. Reject combinations with timed benchmarking, headless rendering and package inventory or check commands. Keep timed runs fixed at 800×600.
- [x] After capturing the baseline, use [E1's F11 action](plan_00012_enhanced_input.md#e1-foundation) to switch modes without resetting the scene. Remember the last windowed dimensions for the session, using 1280×720 for the first return from default fullscreen. Share this behaviour with the button in U5.
- [x] Verify startup, repeated toggles, manual resizing, switching views with X and F12 viewport dimensions. Confirm the old window size remains available explicitly.

```powershell
cargo dev
cargo dev -- --window-size 1280x720
cargo dev -- --window-size 800x600
```

### Baseline · `252031d`

The locked release build ran on an NVIDIA GeForce RTX 5070 Ti, driver 617.42, Vulkan, Windows at 96 DPI (100%). Captured the focused 800×600 client area in single view, F search and the full X grid. The agent showed 2,009 GPU voxels and the grid showed 522,838 of 562,443 (Faces). Local evidence under `target/viewer-ui/252031d/` includes `single.png`, `picker.png`, `grid.png` and `quick.log`.

One fresh `animatrwr.exe --benchmark` run used game/vanilla with its own library, 267 models, running, full grid, sticks off, AutoNoVsync, 30 warmup frames, 250 samples and three cycles. Repeat under the same conditions at G.

| Quick sample | Median (ms) | P95 (ms) |
| --- | ---: | ---: |
| First entry (5 frames) | 145.399 | 145.399 |
| Playing | 17.562 | 20.284 |
| Paused | 9.693 | 12.004 |
| Entry (5 frames) | 52.067 | 52.486 |
| Exit (5 frames) | 12.871 | 13.873 |

Last grid cache had 804 hits, 268 misses, 191 meshes and 268 buffers (45,291,456 bytes). Material writes totalled 133,500 during playback and zero while paused.

**Checkpoint A** — Review both startup modes, F11 restoration and the independent [Fluent smoke test](plan_00010_i18n.md#i1-fluent-foundation). The old interface remains usable during migration.

## U2 Theme and BSN

- [x] Add `bevy_feathers` to the application's Bevy features alongside E1's `bevy_scene`. Keep workspace defaults and the four library manifests unchanged. Check which focus, picking, scene and widget plugins are already registered.
- [x] Register Feathers and the dark theme once through the viewer. Preserve `ViewerPlugin::default()` and keep UI setup out of Photographrwr's headless runtime. Exercise the minimal windowless viewer test harness.
- [x] Define shared spacing, icon scale, text styles, panel colours, borders and focus outlines. Distinguish hover, pressed, toggled, keyboard focus and disabled states with shape or contrast as well as colour.
- [x] Create reusable `bsn!` scenes for panels, themed labels, tool buttons, shortcut badges and translated tooltips. Use `FeathersToolButton` with an image and text badge as its caption. Make decoration ignore picking so the entire control is clickable.
- [x] Build one complete example beside the existing HUD. Generate a coloured bone once, derive its C badge from [E2's colour action](plan_00012_enhanced_input.md#e2-one-action-end-to-end), bind the [typed tooltip](plan_00010_i18n.md#i2-language-selection) and send activation through the action's custom binding. Read the current state from `VoxelRenderSettings`.

**Integration notes** — The application enables `bevy_feathers` and `custom_cursor` together so Winit supports the same cursor variants as Feathers. `DefaultPlugins` supplies input dispatch, focus, picking and UI widgets. The viewer installs `FeathersCorePlugin` and uses Bevy’s Tab handler only while the toolbar is visible. The existing picker keeps Tab during search. Windowless tests can build the button scene separately without a renderer.

**B verification** — Workspace formatting, all-target checks and strict Clippy passed. The regular suite passed 159 tests including doctests. All 12 additional tests passed with `cargo test --workspace --locked -- --ignored --test-threads=1`, including installed content and GPU capture. Local logs are under `target/viewer-ui/b-final-*.log` and `b-installed-0.log`.

**Checkpoint B** — Run `cargo dev`. Review the actual bone icon, badge, contrast, focus, translated tooltip and toggled appearance. Verify that clicking once and pressing C once restores the original colours. Extend this pattern after review.

Reference implementation — [Bevy Feathers gallery](https://bevy.org/examples/ui-user-interface/feathers-gallery/).

## U3 Actions and focus

```mermaid
flowchart LR
    K[Physical bindings] --> A[Enhanced Input actions]
    P[Feathers activation] --> B[Custom bindings]
    B --> A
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

- [x] Use [E3's action definitions and eligibility checks](plan_00012_enhanced_input.md#e3-contexts-and-dispatch) for icons, shortcut badges, aliases, disabled states and typed descriptions. Keep the current viewer resources authoritative for toggle and playback state.
- [x] Feed activation and held state into the registered custom bindings. Reuse IDs across widget rebuilds. Only the input layer dispatches commands and deduplicates requests.
- [x] Give the active modal first claim on input. Outside modals, Tab and Shift+Tab move keyboard focus. Enter or Space activates a keyboard-focused control exactly once. Clear pointer-acquired button focus after activation so Space resumes ordinary playback. Escape transfers toolbar focus to No in the quit prompt.
- [x] Keep timed runs read-only while E3 switches the benchmark to direct mode requests. Route F12 through E4's Last-stage capture request.
- [x] Supply directional press, hold, release and cancellation to [E4's camera actions](plan_00012_enhanced_input.md#e4-viewer-and-camera-controls). Review a short tap and sustained movement separately. Cancel held input on pointer cancellation, lost focus, view change, hidden controls or modal entry.
- [x] Ensure UI clicks and wheel scrolling never steer the camera underneath. Release free-camera capture while a modal is open. Preserve right-button look or orbit in the unobstructed viewport and M to release captured input.
- [x] Test the behaviour with keyboard-only, pointer-only and mixed input. Include Space after clicking C, clicking an overlaid badge, holding a movement key while opening search and closing a modal without triggering a shortcut.

## U4 Procedural icons

Draw original pixel-art icons into small transparent RGBA images using integer lines, filled rectangles, circles and silhouettes. Cache handles by icon and visual variant for the viewer lifetime. Scale with nearest-neighbour sampling and keep text out of the pixel data. Avoid generating images during normal frame updates.

- [x] Prototype the coloured bone, photograph, play/pause/replay and three hollowing states. Show them at normal and high DPI, including on disabled and focused buttons.
- [x] Review the visual language at C, then complete the remaining icons for D. Verify cached handle reuse across repeated view and language changes.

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

### Checkpoint C prototype settings

| Element | Current value for review |
| --- | --- |
| Artwork | 16×16 transparent pixel art, nearest-neighbour sampling at 32×32 logical pixels. Cache the ten variants once per viewer. |
| Controls | 66×64 logical pixels per button with 8 px gaps. Centre a 13 px shortcut badge 3 px below each icon. The whole button, including the badge, accepts a click. |
| Feedback | Dark panel `#1C1F28` at 60% opacity with `#4B5365` edge, mint `#70EED5` selection border and gold `#FFD36E` keyboard focus ring. Disabled icons use 38% opacity. Hover or focus reveals the action and current state. |
| Camera | A/D buttons orbit in single view. A completed tap gives at least 1/12 s of travel at the existing 360 screen units/s. A hold continues at that rate. A cancelled press gets no final nudge. |

Try `cargo dev -- --window-size 1000x720`. Tab to a tool, reverse with Shift+Tab and activate with Space. Click the C badge and press Space again to check playback. Cycle F5, save a photograph, compare tapping and holding the arrows, then use F and X to check the picker and grid. The old HUD remains until D. Grid movement buttons follow with the grid camera migration.

**Checkpoint C** — Approve the four prototype designs, badge placement, tap distance, hold speed, focus behaviour and state feedback. Record the chosen sizes, colours and spacing before drawing the remaining set.

## U5 Main interface

- [x] Replace the HUD text block with persistent BSN scenes. Use a content-sized two-column grid for package, animation library, indexed model and indexed clip. Right-align the labels at their colons and keep each value on one line. Show playback state on the play button. Show FPS, frame time and voxel counts together at bottom left without a panel. Refresh only changed values.
- [x] Count all spawned characters including off-screen ones. In British English use `(voxels: X gpu)` for Disabled and `(voxels: X gpu / Y src (Z%))` for Faces and Neighbours. Preserve the current precision and per-view defaults.
- [x] Build the playback dock and grouped controls from U4. Hide single-only actions in the grid, explain temporarily disabled actions and make current toggle states visible. H hides the HUD and releases its focus. H restores it, and F still opens search independently.
- [x] Provide translated hover and keyboard-focus tooltips, accessible names, F1 help with secondary shortcuts and mouse gestures, and the [session language selector](plan_00010_i18n.md#i2-language-selection). Keep tooltips inside the window.
- [x] Show loading, rejection, failure and photograph notices using structured state. Keep UI on the live camera. Preserve screenshot filenames, transparency and exclusion of skeleton lines.
- [x] Use a compact read-only HUD for timed runs. Keep counters, selection, benchmark phase and progress. Avoid per-frame reformatting of static labels or triggering catalogue enumeration.

**Checkpoint D** — Inspect `cargo dev` in single view and LAB BENCH. Exercise every control and its shortcut, including F5 cycling, F12 success and busy states, loop replay, hidden HUD recovery and the embedded fallback.

**D camera revision** — Left Shift triples keyboard and button orbit and zoom speed in single view, matching LAB BENCH movement. F1 lists the modifier in both views. Right-drag sensitivity stays fixed.

**D layout revision** — Replaced the shared timing column with a standalone bottom-left text label. At 800×600, checked the three selection rows, filtered counts, grid and hidden HUD in `target/viewer-ui/dock-stats/`. The regression test varies frame time and checks that H hides and restores both elements in the same update. The playback dock leaves space for the counter on narrow windows.

**Verification at `79e6cf6`** — Workspace formatting, all-target check, strict Clippy and `cargo test --workspace --locked` passed (176 tests). All 11 installed-content and GPU tests passed with `cargo test --workspace --locked --lib --bins --tests -- --ignored --test-threads=1`. Logs are under `target/viewer-ui/d-review-*.log`.

Forcing ignored doctests as well exposed a missing `validate` import in the ignored example generated by `bevy_fluent_typed` (`validation.rs:181`, E0425). Both assertions passed in a local harness with the import. Leave generated files untouched and track this separately at G. See `target/viewer-ui/d-suite-1.log` and `target/viewer-ui/d_validation.rs`.

## U6 Search and selection

- [x] Rebuild the modal using BSN with a Feathers text field, tabs, scrolling list and selectable rows. Autofocus the field, retain the query while browsing and delegate navigation and confirmation to [E5's modal context](plan_00012_enhanced_input.md#e5-picker-and-modal-input). Leave text editing and IME composition with the field.
- [x] Keep Models & Clips, Packages and Libraries in single view. Alternate matching models and animations from the first row, starting with a model. Keep each group alphabetical and append remaining results. Offer animation search only in the grid. Preserve click and Tab / Shift+Tab switching without allowing default tab traversal to escape the modal.
- [x] Preserve first-match highlighting after typing, no initial selection for an empty query, Up/Down browsing, explicit Enter or click, Escape cancellation, wheel, Page Up/Down, Home and End. Reveal the active row after layout. Let IME composition finish before treating Enter as confirmation.
- [x] Retain stable choices and reuse filtered rows. Separate translated display labels from the search index. Check that hidden results cannot receive focus or clicks, and avoid competing navigation from the text field and list.
- [x] Preserve the session library suggestion for a returning package, requiring confirmation. Keep the current scene during replacement. Expose cancellable progress, rejected counts and errors through the [localised picker](plan_00010_i18n.md#i4-viewer-coverage).
- [x] Extend the [picker tests](../../../src/plugins/viewer/ui/search/picker_tests.rs) and [viewer tests](../../../src/plugins/viewer/tests.rs). Cover query editing, no results, late rows, interrupted scans, library changes, failed replacements and selecting a clip for every grid member.

**E.2 scrollbar** — Live checks at 800×600 in en-GB and en-XA exercised wheel, track, Home, thumb dragging and typing `panda` immediately after a drag. The two results reclaimed the gutter. The final thumb uses a 24 px minimum and the mint accent for visibility on long lists. See `target/viewer-ui/e-scroll-xa/`.

**Panel review** — At 800×600 the English status panel measured 344 px for `soldier_b1_camouflage_suit`, 264 px for LAB BENCH and 265 px for `costume_panda`. Both en-GB and en-XA kept all four rows on one line each. See `target/viewer-ui/e-panel-focus/` and `target/viewer-ui/e-panel-xa/`. Shared panel fills use 60% opacity. Controls, text and borders retain their previous opacity.

**Checkpoint E feedback** — With `game/vanilla.winter` and `game/vanilla`, all 23 models appeared after the animation list. The mixed list now ranks visible matches again after each edit. Close uses the shared `Close (Esc)` shortcut label. At 800×600, `a` showed alternating results and `winter` → Down → Enter selected `soldier_c1_camouflage_suit_winter`. Verified bottom-left counts in both views and clip-only grid search. See `target/viewer-ui/e-after-switch/`. All 183 regular workspace tests and the ten-cycle installed package switch check passed.

**Picker implementation** — Feathers tabs, Close, a focused field and selectable rows share the modal. Live 800×600 checks in `target/viewer-ui/e-pointer/` confirmed that `dog` highlighted the first result and Down then Enter selected `dog bark`. Clicking Packages, typing `winter` and confirming opened the Libraries tab. Close returned to the viewer and grid search offered clips only. The first test driver sent a numeric keypad scan code for Down. The corrected run used the extended arrow scan code.

### Checkpoint E refinements

- [x] E.1 · Show single-view wheel zoom in Help. Check drag sensitivity and LAB BENCH controls.
- [x] E.2 · Add an auto-hiding vertical Feathers scrollbar with a 14 px gutter to all results tabs.
- [x] E.3 · Align package and library rows under three headings. Wrap the name and catalogue key in the first column and preserve active and previous badges.

**E.3 columns** — The header and rows use 50%, 16% and 34% of the available width. The name and key share a wrapping text block with a subdued key. Setting the text width to the available column width fixed an initial measurement issue with multi-line labels. Checked game and Workshop packages at 800×600, 1280×720 and 1920×1080 fullscreen. See `target/viewer-ui/e-final-{small,720,full}/`. Formatting, workspace check, strict Clippy, 186 regular tests and three installed tests passed. Logs are in `target/viewer-ui/e-refined-*.log`. Approved in `cargo dev`.

**Checkpoint E** — Review keyboard and mouse selection in both views. Try `dog`, a query containing shortcut letters, a model-only package and a failed replacement. Confirm keyboard focus, camera control and the old scene recover correctly.

## U7 Refinement and verification

- [x] Replace the HUD photograph row and corner tooltip with a shared, compact popup at one third of the viewport height.

**Popup timing** — Capture results take precedence for 1.5 seconds. Control help lasts up to three seconds per hover or focus, fades early on departure and stays hidden until a new gesture. Both slide up 7 px in 120 ms and fade over 250 ms using real time. The popup ignores picking and leaves the status grid unchanged.

**Verification** — Tested `workshop/2263465540/running_from_exterminatus` at 800×600 in en-GB and en-XA. Formatting, workspace check, strict Clippy, 191 regular tests and the F12 GPU test passed. See `target/viewer-ui/popup-*.log`.

- [x] Use the shared Feathers modal for quit confirmation in both interactive views. Focus No and accept deliberate clicks on either option.

- [x] Keep long package keys clear of the top-right controls at 800×600. Retain four aligned rows. Compare `target/viewer-ui/e-wrap/selection.png` and `target/viewer-ui/f-overlap/selection.png`.

- [x] Review fullscreen, 1280×720, 800×600 and high-DPI windows in both test languages. Check narrow layouts, long names, tooltips, search rows, modal scrolling, focus outlines and the character silhouette.
- [x] Check that refreshing labels never recreates the camera, character, picker inventory or icon cache. Repeat language changes, grid transitions and package switches. See [E6](plan_00012_enhanced_input.md#e6-transition-and-language-tests). The paused viewer retained the camera and character IDs, pose and cached bone icon across both language changes.

**F layout checks · based on `e4f23dc`** — Compared en-GB and en-XA at 800×600, 1280×720, 1920×1080 borderless fullscreen (96 DPI) and 1200×900 with a temporary 1.5× Bevy scale override (800×600 logical). The host monitor remained at 100%. See `target/viewer-ui/f-check-{small,720,full,dpi}-{GB,XA}/` for single view, LAB BENCH, Tab focus, help, picker and quit. The NVIDIA overlay appears in some fullscreen captures.

The original HUD covered the tools on long keys. Middle ellipses now use the actual shaped glyph widths and preserve the distinct suffix. The picker retains the full key. Expanded grid counters also reached the dock and the lower-right controls. Reserving a stats line and placing shortcuts beside the playback icons below 820 logical pixels in height cleared both the stats and the default pose’s feet. Camera framing is unchanged.

**F verification** — Formatting, locked workspace check and strict Clippy across all targets passed, as did the development build with dynamic linking. The first workspace test build hit a Windows lock on the running viewer executable. After the viewer exited, `cargo test --workspace --locked` passed 197 tests. Three additional installed viewer tests and the F12 GPU test passed serially. See `target/viewer-ui/f-verify-{0..4}.log` and `target/viewer-ui/f-tests-{0..2}.log`. The release comparison and final documentation follow at G.

**Checkpoint F** — Compare the same views with British English and expanded text. Record screenshots, viewport sizes and scale factors alongside the E6 input results. Resolve clipping, missing glyphs, overlaps and unexpected focus changes before final checks.

- [x] Run the checks below and the [localisation validation](plan_00010_i18n.md#i5-validation-and-contributor-guide). Record installed-content or graphics limitations explicitly.
- [x] Compare a matched release Quick run with U1. Record median and P95 playback times, transition timings, geometry and cache counters. Repeat unexpected regressions under matching conditions and investigate idle UI work.
- [x] Compare F12 with the live scene at matching physical dimensions and inspect a headless PNG. Check that the HUD, picker, notifications and skeleton lines stay out of photographs.
- [x] Update [viewer controls](../../../README.md#viewer-controls), startup examples, layout, shortcut help, language selection and benchmark guidance. Keep all workspace library APIs independent of the new UI.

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

**G checks · `7da1dd6` and timed UI follow-up** — All listed build, lint, test and rustdoc commands passed. The final workspace run passed 201 regular tests and 12 separately enabled tests including installed packages, GPU captures and a generated doctest. Standalone catalogue runs passed 19 tests without default features and 24 with Bevy. Logs are under `target/viewer-ui/g-last-{0..9}.log`. See the [viewer guide](../../../docs/viewer-development.md) for contribution steps and the [README](../../../README.md#viewer-controls) for controls and startup options.

**G photographs** — Paused `soldier_agent_female` on `still` at 800×600. The F12 PNGs with HUD and skeleton on and off were byte-identical. F12 during search produced no extra file. The save notice appeared in the viewer only. All 36,090 fully opaque pixels matched the clean live RGB capture. All 442,548 transparent pixels corresponded to the uniform live background. Another 1,362 partially transparent pixels formed the edges. A separate `--render --model soldier_agent_female --animation still --width 800 --height 600` export had the expected automatic framing, 43,584 opaque pixels and 1,516 partially covered pixels. No interface elements or gizmos appeared. See `target/viewer-ui/g-capture/` and `g-headless.png`. Repeated with the timed UI change in `g-newcapture/`. Both PNGs still had the same SHA-256 digest.

**Timed UI investigation** — A timed run has no buttons or search actions, but it constructed the hidden Feathers picker and ran its systems. Startup now skips that panel and editor. The picker and toolbar systems run only when their panels exist. Timing, camera, model selection, hotkeys and progress sampling are unchanged. A startup regression test waits for localisation separately from model loading. The first version assumed both were ready together and failed. The release HUD remained visible at playing sample 77/250 in `target/viewer-ui/g-progress/progress.png`.

### Release comparison

Repeated [U1](#baseline--252031d) on the same RTX 5070 Ti, Vulkan driver 617.42, Windows 96 DPI. Each fresh release process ran `--benchmark` with game/vanilla and its local animations, 267 models, running, full grid, Faces, no sticks, 800×600, AutoNoVsync, 30 warmup and 250 measured frames per state. Each transition spans five frames followed by 30 settling frames. All measured runs completed.

The first six runs per build alternated baseline and `7da1dd6`, then reversed the order. The medians of playing medians were 16.590 and 17.188 ms. Entry took 49.897 and 56.993 ms. Variation was substantial, with individual playing medians from 15.592 to 21.362 ms. This prompted the hidden picker check. See `target/viewer-ui/g-quick-*.log` and `g-quickR-*.log`.

The final comparison rotated three builds through each position in three groups. **A** is the saved U1 executable, **C** is the feature build before skipping the picker, **B** is the final build. Logs under `target/viewer-ui/g-idle-*.log` follow ACB, CBA, BAC. Each cell shows the median of three run medians followed by the median of their P95s in ms. Cold entry has one sample per run.

| Scenario | A · `252031d` | C · `7da1dd6` | B · `4eaef68` |
| --- | ---: | ---: | ---: |
| First entry | 132.825 | 135.021 | 133.649 |
| Playing | 15.877 / 16.842 | 16.114 / 17.291 | 16.000 / 16.942 |
| Paused | 8.543 / 9.247 | 8.863 / 9.549 | 8.716 / 9.482 |
| Entry | 49.140 / 50.682 | 54.138 / 54.976 | 54.320 / 55.311 |
| Exit | 12.901 / 13.453 | 14.250 / 14.369 | 13.616 / 14.866 |

All 21 comparisons retained the CSV schema, scenario order, four entries including the cold grid and three exits. Both grid snapshots reported 522,838 of 562,443 points, 268 entries, 268 misses, 191 meshes, 268 buffers and 45,291,456 bytes. Hits rose from zero to 804. Material writes were 133,500 playing and zero paused. The separate Cargo entry-point check in `g-cargo-quick.log` passed with playing 20.884 / 22.217 ms. It was outside the balanced groups.

**Review finding** — Playing and paused medians rose by 0.123 and 0.173 ms from A to B. Warm entry rose by **5.180 ms over five frames** (10.5%) and exit by 0.715 ms. All three B entries were slower than all three A entries. C and B entries overlap. Skipping the picker removes unused UI work but does not explain the transition cost. No cache growth or additional material writes were observed. Profile grid spawning, schedule execution and render waits separately before attributing the difference to a specific subsystem. Quick timings alone do not establish consistent 60 FPS.

**Checkpoint G** — Signed off on 15 December 2026. All four plans were archived together.

## Review log

| Checkpoint | Revision | Command, settings and evidence | Decision |
| --- | --- | --- | --- |
| A · Foundations | Based on `0c191ea` | Windows, 96 DPI. Default 1920×1080 → F11 1280×720 → resize 950×591 → fullscreen → 950×591. Explicit 800×600 → F11 1920×1080. X round trips and F12 PNG sizes verified. Evidence in `target/viewer-ui/e1-window/`, `e1-full/` and `u1-primary/`. | Winit has no current monitor before creation. Selected Primary at launch to avoid a warning, then Current for F11. Approved to proceed to B. |
| B · First integrated control | Based on `bfdf9d0` | Windows at 96 DPI. `cargo dev -- --window-size 1280x720 --language en-GB` and debug en-XA at 800×600. Compared keyboard focus, hover, pressed, selected, C restoration, H, F and X. Captures in `target/viewer-ui/bone-dev/` and `bone-xa/`. | Increased tooltip contrast and focus visibility. Fixed a first-Tab warning. Approved to proceed to C. |
| C · Visual language | `b8ae199` | English `cargo dev` 1000×720 and expanded en-XA 1600×960 with a 2× Bevy scale override on a 96 DPI display. See `tools-dev/motion.png` and `tools-dpi2/motion.png` under `target/viewer-ui/`. Compared the badge, tab focus, Space, active colours, all three cubes, F12 output, disabled grid controls, search and X both ways. | Kept the temporary HUD. Review icon style, focus feedback and orbit feel before D. Approved after manual `cargo dev` review. |
| D · Main interface | `b869c5f`, `7640ff0`, `79e6cf6` | `cargo dev --locked -- --window-size 800x600 --language en-GB` covered single, grid, language switching, help, F12, H and F. Also checked the embedded fallback at 1280×720 and Quick with 267 models, 250 samples per state and three five-frame transitions each way. Captures under `target/viewer-ui/{main-final,fallback-d,timed-d}/` precede the last focus fix. | Automated regression covers focus and holds across X. Timed HUD is read-only. Review live controls before E. Approved after manual `cargo dev` checks through `6b9312b`. |
| E · Search | `95adab0`, `0c1fbd2`, `9d479b2` | Ran the 800×600 viewer in en-GB and en-XA. Verified `dog` → Down → Enter, `winter` → Libraries, clicking `costume_panda` and LAB BENCH clip search. Captures under `target/viewer-ui/{e-pointer,e-confirm}/`. | Formatting, workspace check, strict Clippy, 182 regular tests and 11 installed-content and GPU tests passed. Approved in `cargo dev`. |
| F · Localisation stress test | `007a869`, `2ac0e06` + final message checks | [U7](#u7-refinement-and-verification) covers both languages, four display settings, long keys, popup and quit. Enter and No cancel the dialog. Y and a deliberate Yes click exit. | User approved through `e4f23dc` in `cargo dev`. The remaining checks passed with simulated 1.5× scale. |
| G · Final acceptance | `4eaef68` | [Release comparison](#release-comparison), 201 regular tests, 12 separately enabled tests and matching live/F12 pixels. | Approved 15 December 2026. The warm-entry regression is documented in the [archived transition investigation](plan_00013_lab_bench_transition_regression.md). |

## Future possibilities

- Compare procedural meshes or vector icons with cached pixel artwork if fractional scaling makes details hard to recognise.
- Explore a seekable animation timeline, remappable bindings and configurable tool groups after the current controls reach parity.
- Evaluate virtualised picker rows if large Workshop catalogues show measurable layout or input delays.
