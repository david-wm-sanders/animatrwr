# animatrwr — Viewer accessibility and colour vision

**Status** — Future work · Unscheduled · No stages started · Baseline `baf9204`

Make it easier to find a character, follow its movement and inspect its skeleton without relying on colour alone, precise mouse control or short-lived messages. Cover the single viewer and interactive LAB BENCH. Keep the current viewer appearance available and preserve the source colours of exported artwork by default.

This plan is independent of [compute rasterisation](archive/plan_00025_compute_rasterisation.md). It leaves the current work order unchanged. Recheck the baseline and agree on the first set of improvements before implementation.

## Progress

| Stage | Deliverable | Review |
| --- | --- | --- |
| 1 | [Establish the baseline](#stage-1--establish-the-baseline) | Future · A |
| 2 | [Make the interface easier to read](#stage-2--make-the-interface-easier-to-read) | Future |
| 3 | [Distinguish bones and joints](#stage-3--distinguish-bones-and-joints) | Future · B |
| 4 | [Explore scene colour assistance](#stage-4--explore-scene-colour-assistance) | Future · C |
| 5 | [Adapt motion and controls](#stage-5--adapt-motion-and-controls) | Future |
| 6 | [Verify assistive technology support](#stage-6--verify-assistive-technology-support) | Future |
| 7 | [Save preferences and verify behaviour](#stage-7--save-preferences-and-verify-behaviour) | Future · D |

Pause at each lettered checkpoint. The stages can be delivered separately. In particular, keyboard and screen reader improvements can proceed independently of shader experiments.

## Starting evidence

| Area | Observation at the baseline | Question to test |
| --- | --- | --- |
| [Search results](../../src/plugins/viewer/ui/search.rs) | The focused row background has about 1.70:1 contrast against a normal row and 1.23:1 against a hovered row, calculated from the configured sRGB colours. | Can someone tell which result Enter will activate when the pointer rests elsewhere? |
| [Feathers controls](../../src/plugins/viewer/ui/tools.rs) | Panels use 60% opacity. Toolbar controls already have translated accessible labels and keyboard focus. | Are text, focus and toggle states legible over bright and moving models? |
| [Popup help](../../src/plugins/viewer/ui/tools/popup.rs) | Help lasts 3 seconds and notices last 1.5 seconds. | Can someone recover a screenshot path or error after it disappears? |
| [Bone colours](../../crates/bevy_animated_pointclouds/src/skinned_billboard.wesl) and [skeletons](../../src/plugins/viewer/debug.rs) | The shader has 17 bone colours. Live sticks use one green. [Photographrwr sticks](../../src/plugins/photographrwr/sticks.rs) follow the bone palette. | Can someone identify the same forearm in all three views without naming its colour? |

These observations come from source inspection. Screen reader behaviour, rendered contrast and usefulness to people with different colour vision still need direct evaluation.

## Stage 1 — Establish the baseline

- [ ] Record the revision, platform, display scaling, window size, language and input method. Include 800 × 600 with expanded `en-XA`, normal desktop size with `en-GB` and a high-DPI display where available.
- [ ] Exercise the complete keyboard route through model and clip selection, package switching, playback, bone colours, camera controls, F12, help and quit cancellation. Record focus loss, hidden actions and time limits.
- [ ] Collect reference views with bright, dark and camouflaged characters. Use greyscale and colour vision simulations to find ambiguous cues. Seek feedback from people who use accessibility features before selecting presets.

**Checkpoint A** — Agree on the tasks to improve first, how users will reach settings and how they can reset them using only the keyboard. Start with search selection, focus and message timing.

## Stage 2 — Make the interface easier to read

- [ ] Add a persistent shape or marker to the keyboard-selected search result. Distinguish focus, hover, active choice, pressed, toggled and disabled states. Keep labels and markers stable as the pointer moves.
- [ ] Consolidate hardcoded colours and Feathers theme tokens. Try high-contrast dark and light themes, larger buttons and a UI scale control. Build on [Plan 40’s Interface tab](archive/plan_00040_viewer_settings.md#45c--interface-and-feedback) for HUD opacity. Check long Workshop names, optional shortcut badges, scrolling and modal layouts. Preserve keyboard access when badges are hidden.
- [ ] Measure text and control contrast against actual composited backgrounds. Use [WCAG text contrast](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html) and [non-text contrast](https://www.w3.org/WAI/WCAG22/Understanding/non-text-contrast.html) as design targets, including 4.5:1 for ordinary text and 3:1 for essential visual indicators.
- [ ] Extend [Plan 40’s timed help and notifications](archive/plan_00040_viewer_settings.md#45c--interface-and-feedback) with persistent focus help and a keyboard-accessible history. Keep errors recoverable without blocking playback. Review reduced motion in Stage 5 before changing popup animation.

## Stage 3 — Distinguish bones and joints

- [ ] Retain the classic palette. Compare palettes with greater brightness and hue separation between neighbouring bones. Use [Plan 40’s Appearance controls](archive/plan_00040_viewer_settings.md#45e--appearance-and-nested-toml) for background and outlines. Explore skeleton colour and line thickness here. Check marks against both the model and the background.
- [ ] Prototype a keyboard-navigable bone list with numerical IDs, optional labels, joint shapes and a selected-bone highlight that dims other voxels. Use anatomical names only for verified rigs. Check a humanoid, a dog and a Workshop model.
- [ ] Keep the inspection palette consistent across the legend, sticks and voxel highlights. Preserve the original palette for captures unless explicitly requested. Avoid changing voxel data, bindings or skeletons.

**Checkpoint B** — Identify a bone, follow it through an animation and distinguish left from right in greyscale. Review readability at rest and during playback. Use [additional visual cues](https://www.w3.org/WAI/WCAG22/Understanding/use-of-color.html) wherever colour still carries essential information.

## Stage 4 — Explore scene colour assistance

| Option | Useful for | Trade-off |
| --- | --- | --- |
| Semantic palettes | UI states, bone identity and diagnostics | Leaves original model colours unchanged |
| Fullscreen colour matrix | Adjustable colour, brightness and contrast | A global transform may reduce separation elsewhere |
| Daltonisation or colour lookup table | Redistributing difficult-to-distinguish colour differences | Requires visual evaluation across users, palettes and displays |

- [ ] Compare optional protan, deutan and tritan assistance profiles with adjustable strength, live preview, bypass and reset. Label simulations separately as development tools. Test alongside existing operating-system colour filters.
- [ ] Start with a viewer-only scene transform before UI composition. Compare a whole-window variant if users want the UI included. Check the actual Bevy pass order, colour space, alpha preservation and cost at multiple resolutions. Skip the pass when disabled.
- [ ] Keep [F12](../../src/plugins/viewer/photo.rs) and headless output free of display assistance by default. Preserve intentional render choices such as the existing bone-colour toggle. Compare decoded PNGs at identical poses with assistance on and off.

**Checkpoint C** — Decide whether a scene filter adds value beyond the palettes. Record which tasks improved, any colours that became harder to distinguish and whether an explicit assisted export option is worth supporting.

## Stage 5 — Adapt motion and controls

- [ ] Offer reduced popup motion, instant camera snaps and configurable smoothing. Keep animation inspection independent with optional paused startup, playback speed, clip cross-fade duration and autoplay preferences.
- [ ] Evaluate remappable and alternative bindings, sticky acceleration, tap or hold controls, camera sensitivity, axis inversion, wheel rate and repeat timing. Test one-handed navigation and consider gamepad support.
- [ ] Route changes through [Enhanced Input](../../docs/viewer-development.md#input-and-focus). Detect conflicts within active contexts and update badges, help and accessible labels together. Verify text entry, focus loss and quit confirmation remain safe.

## Stage 6 — Verify assistive technology support

- [ ] Inspect the [Bevy and AccessKit](https://docs.rs/bevy/0.20.1/bevy/a11y/index.html) accessibility tree. Check roles, names, focus order, selected and disabled states, modal focus containment and focus restoration. Verify actions actually work from assistive technology.
- [ ] Announce meaningful changes such as selected model, clip, pause time, search count, bone identity and capture result. Coalesce rapid search updates. Keep FPS and continuously changing playback time silent.
- [ ] Test with Windows Narrator and NVDA where available. Record versions, completed tasks, failures and untested platforms. Include live language switching and recovery of previous notifications.

## Stage 7 — Save preferences and verify behaviour

- [ ] Keep settings in the application. Expose only reusable rendering parameters in the animation plugin. Localise settings and accessible names through [Fluent](../../docs/viewer-development.md#add-messages-or-a-language).
- [ ] Follow [Plan 40’s save policy](archive/plan_00040_viewer_settings.md#recommended-behaviour). Keep accessibility preferences on Apply. Only the globe, bone colours and skeleton visibility currently qualify for planned automatic saves. Test first launch, restart, invalid preferences, unwritable storage and a keyboard-only reset. Keep timed benchmarks reproducible and headless exports independent of viewer preferences.
- [ ] Add focused UI, input and capture tests. Run workspace formatting, locked checks, tests and strict Clippy for affected configurations. Document settings and known limitations. Leave interactive `cargo dev` review to the user.

**Checkpoint D** — Repeat the baseline tasks with the chosen settings. Record direct user feedback separately from automated checks and simulations. Agree on defaults and supported platforms before release.

## Future exploration

If [per-sample voxel IDs](archive/plan_00025_compute_rasterisation.md#stage-3--resolve-depth-and-contention) become available, investigate pointer picking for bone, source position and original colour inspection. Keep the keyboard-accessible list usable on the billboard renderer.

## Review log

| Checkpoint | Revision, settings and evidence | Decision and limitations |
| --- | --- | --- |
| A · Baseline and scope | | |
| B · Interface and skeleton inspection | | |
| C · Colour assistance | | |
| D · Verification and release | | |
