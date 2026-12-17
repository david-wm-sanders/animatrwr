# Fluent message map for Plan 00022

[Back to the plan](../archive/plan_00022_fluent_readability.md) · [Controls](#controls) · [HUD](#hud) · [Picker](#picker)

Use this temporary map during the migration. Read each row within its module. A repeated ID in both columns means the name stays as it is. The section headings give the proposed order for both locales. The usage column is for review. Only add a translator note when the context would otherwise be unclear.

The source of truth for the original values is the six files under `assets/localizations/translations/` at `c928587`. Compare each locale against its own original by **module and old ID**, looking up the new ID in that same module. Ignore file order, new prose comments and line endings. Preserve each complete value, including continuation indentation, variable order, select branches and the default marker. Compare the attached English type declarations in order as well.

## Controls

[controls.ftl](../../../assets/localizations/translations/en-GB/controls.ftl) · 85 messages · 81 renames · 4 unchanged

Start the pilot at **Camera — Shared** and stop before **Display**. Check both the [button presentation](../../../src/plugins/viewer/ui/tools/presentation.rs) and [keyboard help](../../../src/plugins/viewer/ui/tools/menu.rs). The shared input label is separate from what the wheel does. The [panel heading](../../../src/plugins/viewer/ui/tools/layout.rs) is also bound through `Localized`.

### Selection

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `find` | `search-open-picker` | Open the model, animation and package picker. |
| `find-clip` | `search-open-clip-picker` | Open the animation picker in LAB BENCH. |
| `prev-model` | `model-previous` | Select the previous model in single view. |
| `next-model` | `model-next` | Select the next model in single view. |
| `no-alternatives` | `model-no-alternatives` | Explain why model navigation is unavailable. |

### Playback

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `previous` | `playback-previous-clip` | Select the previous animation. |
| `next` | `playback-next-clip` | Select the next animation. |
| `step-back` | `playback-step-back` | Step back one frame. |
| `step-next` | `playback-step-forward` | Step forward one frame. |
| `playback` | `playback-toggle` | Button title shared by the play, pause and replay states. |
| `play` | `playback-play` | Offer playback when stopped or paused. |
| `pause` | `playback-pause` | Offer to pause a playing animation. |
| `replay` | `playback-replay` | Offer to restart a finished animation. |
| `play-help` | `playback-toggle-help` | Describe the three playback actions in keyboard help. |
| `loop-mode` | `playback-loop-one-shots` | Toggle looping for one-shot clips. |

### Camera — Shared

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `camera` | `camera-heading` | Heading in the camera panel and keyboard help. |
| `wheel` | `camera-wheel-label` | Input label paired with the current view’s wheel action. |

### Camera — Single view

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `orbit-left` | `camera-orbit-left` | Orbit left around the selected model. |
| `orbit-right` | `camera-orbit-right` | Orbit right around the selected model. |
| `orbit-up` | `camera-orbit-up` | Orbit upwards. |
| `orbit-down` | `camera-orbit-down` | Orbit downwards. |
| `zoom-in` | `camera-zoom-in` | Move the view closer to the model. |
| `zoom-out` | `camera-zoom-out` | Move the view away from the model. |
| `mouse-orbit` | `camera-drag-orbit` | Describe right-button orbit in keyboard help. |
| `wheel-zoom` | `camera-wheel-zoom` | Describe the wheel’s single-view action. |
| `fast-orbit` | `camera-boost-orbit-zoom` | Temporarily speed up orbit and zoom. |

### Camera — LAB BENCH

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `strafe-left` | `camera-strafe-left` | Move sideways to the left. |
| `strafe-right` | `camera-strafe-right` | Move sideways to the right. |
| `move-forward` | `camera-move-forward` | Move forward through the grid. |
| `move-back` | `camera-move-backward` | Move backward through the grid. |
| `move-up` | `camera-move-up` | Move vertically upwards. |
| `move-down` | `camera-move-down` | Move vertically downwards. |
| `mouse-look` | `camera-mouse-look` | Describe free look with the right button held. |
| `capture` | `camera-capture-pointer` | Button title including the pointer release hint. |
| `capture-help` | `camera-capture-help` | Describe pointer capture in keyboard help. |
| `fast` | `camera-move-faster` | Temporarily boost movement while the modifier is held. |
| `slower` | `camera-decrease-speed` | Reduce the movement speed setting. |
| `faster` | `camera-increase-speed` | Increase the movement speed setting. |
| `speed` | `camera-wheel-speed` | Describe the wheel’s speed adjustment in LAB BENCH. |
| `snap` | `camera-snap-views` | Describe the front, side and top shortcuts. |
| `reverse` | `camera-reverse-snap` | Describe the modifier that reverses a snapped view. |

### Display

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `display` | `display-heading` | Heading in the display panel and keyboard help. |
| `skeleton` | `display-show-skeleton` | Toggle the skeleton overlay. |
| `bind` | `display-bypass-skinning` | Show the bind pose by bypassing skinning. |
| `toggle-colours` | `display-toggle-colours` | Switch between model and bone colours. |
| `model-colours` | `display-model-colours` | Report the model colour mode. |
| `bone-colours` | `display-bone-colours` | Report the bone colour mode. |
| `sync` | `display-vsync` | Toggle vertical synchronisation. |

### Bone rotation

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `rotation` | `rotation-cycle` | Cycle the available bone rotation methods. |
| `rotation-title` | `rotation-title` | Heading of the rotation change notification. |
| `shortest-arc` | `rotation-shortest-arc` | Name the shortest arc method. |
| `corrected-slerp` | `rotation-corrected-slerp` | Name the corrected SLERP method. |
| `local-transport` | `rotation-local-transport` | Name the method and show the low and high angles. |

### Photography

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `photo` | `photo-save` | Request a single-view photograph. |
| `ready` | `photo-ready` | Report that the photograph action is available. |
| `saving` | `photo-saving` | Explain why another capture cannot start yet. |

### Window and view

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `special` | `special-heading` | Heading above the special controls. |
| `enter-grid` | `view-enter-grid` | Switch to LAB BENCH. |
| `exit-grid` | `view-exit-grid` | Return to the single viewer. |
| `fullscreen` | `window-fullscreen` | Toggle fullscreen. |
| `show-hud` | `view-toggle-controls` | Hide or restore the controls. |

### Language

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `language` | `language-picker` | Language button and dialog title. |
| `language-name` | `language-name` | Native name on the language button, checked against `native_name`. |
| `no-languages` | `language-no-alternatives` | Explain why language switching is unavailable. |
| `language-failed` | `language-switch-failed` | Show a language preparation failure in the dialog. |

### Keyboard help

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `help` | `help-keyboard-shortcuts` | Help button and keyboard shortcuts dialog title. |
| `tools` | `help-tools-heading` | Heading above the general tools shortcuts. |
| `selection-playback` | `help-selection-playback-heading` | Heading above selection and playback shortcuts. |
| `shortcut` | `shortcut-label` | Combine an action and a binding in help, tooltips and Close buttons. |
| `tab-focus` | `focus-move` | Describe cycling keyboard focus. |
| `activate` | `focus-activate` | Describe activating the focused button. |
| `escape` | `dialog-escape-help` | Explain the context-dependent Escape shortcut. |
| `close` | `dialog-close` | Close the current dialog, with Esc added separately. |

### Shared button states

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `hold` | `button-tap-or-hold` | Explain continuous controls. |
| `pressed` | `button-pressed` | Show that a button is currently pressed. |
| `enabled` | `toggle-enabled` | Report a toggle’s on state. |
| `disabled` | `toggle-disabled` | Report a toggle’s off state. |
| `single-only` | `button-single-view-only` | Explain an action restricted to the single viewer. |
| `not-ready` | `button-character-loading` | Explain an unavailable action while the character loads. |

### Quit confirmation

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `confirm-quit` | `quit-confirm-title` | Question shown when Escape opens the quit dialog. |
| `quit-yes` | `quit-yes` | Affirmative choice with its Y mnemonic. |
| `quit-no` | `quit-no` | Default cancellation choice. |

### Retained messages without direct callers

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `hide` | `view-hide-controls` | Retain the hide-only label separately from the visibility toggle. |
| `search-hint` | `search-confirm-hint` | Retain the search and Enter instruction. |
| `control-hint` | `tool-shortcut-hint` | Retain the tool or shortcut instruction. |

## HUD

[hud.ftl](../../../assets/localizations/translations/en-GB/hud.ftl) · 36 messages · 31 renames · 5 unchanged

The [selection and performance text](../../../src/plugins/viewer/ui/hud.rs), [package progress](../../../src/plugins/viewer/switch.rs) and [photograph notices](../../../src/plugins/viewer/ui/tools/popup.rs) all use this module. The picker also displays package errors and the embedded fallback name.

### Character and selection

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `loading-character` | `character-loading` | Show while the selected character is being prepared. |
| `spawn-failed` | `character-spawn-failed` | Show the spawn failure reason beside the character name. |
| `embedded` | `character-embedded` | Name the embedded character in the HUD and picker. |
| `package-label` | `package-label` | Heading for the active package. |
| `animations-label` | `animation-library-label` | Heading for the selected animation library. |
| `model-label` | `model-label` | Heading for a model name or the grid total. |
| `clip-label` | `clip-label` | Heading for the selected animation. |
| `indexed-name` | `selection-indexed-name` | Format a model or clip name with its current position and total. |

### Performance — Bottom left

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `metrics` | `performance-frame-stats` | Show FPS and frame time in milliseconds. |
| `voxel-count` | `voxel-count` | Show the preformatted GPU voxel count. |

### Package switching

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `waiting` | `package-waiting-for-catalogue` | Wait for startup catalogue preparation. |
| `scanning` | `package-scanning` | Identify the package being scanned. |
| `loading` | `package-loading` | Identify the package being loaded. |
| `files` | `package-loading-progress` | Show the package and numeric ready and total file counts. |
| `cancel-hint` | `package-cancel-hint` | Show the current cancellation shortcut. |
| `discovery-failed` | `package-discovery-failed` | Explain why package discovery failed. |
| `switch-failed` | `package-switch-failed` | Show the switch failure reason or rejection summary. |
| `skipped` | `package-skipped-models` | Select a plural using the total and append three formatted rejection counts. |

### LAB BENCH — Model total

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `grid-models` | `grid-model-count` | Show the number of models in the grid, including off-screen models. |

### Benchmark — Presets

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `benchmark` | `benchmark-title` | Include the chosen preset in the progress heading. |
| `quick` | `benchmark-preset-quick` | Name the Quick preset. |
| `standard` | `benchmark-preset-standard` | Name the Standard preset. |

### Benchmark — Phases

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `catalogue` | `benchmark-phase-catalogue` | Show the catalogue loading phase. |
| `single-warmup` | `benchmark-phase-single-warmup` | Show the single-view warmup. |
| `playing-warmup` | `benchmark-phase-playing-warmup` | Show the playing warmup. |
| `playing` | `benchmark-phase-playing` | Show the timed playback phase. |
| `paused-warmup` | `benchmark-phase-paused-warmup` | Show the paused warmup. |
| `paused` | `benchmark-phase-paused` | Show the timed paused phase. |
| `transitions` | `benchmark-phase-grid-transitions` | Show the timed grid transitions. |

### Photograph results

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `saved` | `photo-saved` | Success notification with the output path supplied separately. |
| `photo-failed` | `photo-failed` | Failure notification heading. |
| `photo-camera` | `photo-missing-camera` | Explain that no viewer camera is available. |
| `photo-viewport` | `photo-missing-viewport` | Explain that no visible viewport is available. |
| `photo-character` | `photo-character-not-ready` | Explain that the character is still unavailable. |
| `photo-model` | `photo-missing-model` | Explain that there is no selected model. |
| `photo-pixels` | `photo-missing-pixels` | Explain that no screenshot pixels were received. |

## Picker

[picker.ftl](../../../assets/localizations/translations/en-GB/picker.ftl) · 27 messages · 27 renames · 0 unchanged

Read the [search dialog](../../../src/plugins/viewer/ui/search.rs) alongside the [package and library rows](../../../src/plugins/viewer/ui/search/packages.rs). The dialog borrows the close action and shortcut format from Controls.

### Tabs and navigation

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `models` | `tab-models-and-clips` | Caption for the combined model and animation tab. |
| `packages` | `tab-packages` | Caption for the package tab. |
| `libraries` | `tab-libraries` | Caption for the animation library tab. |
| `switch-tabs` | `tab-switch-hint` | Explain the forward and reverse tab shortcuts. |
| `guide` | `results-navigation-hint` | Explain result navigation, confirmation and scrolling. |

### Dialog titles and context

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `find-clip` | `clip-search-title` | Title in the animation-only LAB BENCH picker. |
| `active-pair` | `package-active-pair` | Show the active package and animation library above the tabs. |
| `choose-package` | `library-choose-package-first` | Prompt for a package when there is no library context. |
| `choose-library` | `library-choose-for-package` | Prompt for a library for the pending or active package. |

### Search field hints

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `hint-model` | `search-models-and-clips-hint` | Search both character and animation names. |
| `hint-clip` | `search-clips-hint` | Search animations in LAB BENCH. |
| `hint-package` | `search-packages-hint` | Search packages by name, key or origin. |
| `hint-library` | `search-libraries-hint` | Search animation libraries. |

### Results

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `model` | `result-model-label` | Mark a model in combined search results. |
| `clip` | `result-clip-label` | Mark an animation in combined search results. |
| `no-results` | `results-no-matches` | Empty state for a search with no matches. |

### Package and library columns

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `package-header` | `package-column-heading` | Heading for package name and key. |
| `origin-header` | `origin-column-heading` | Heading for the package source. |
| `library-header` | `library-column-heading` | Heading for library availability and badges. |

### Origins

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `game` | `origin-game` | Identify a package installed with the game. |
| `workshop` | `origin-workshop` | Identify a Steam Workshop package. |
| `custom` | `origin-custom` | Identify a package from a custom root. |

### Library availability

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `local` | `library-local-animations` | Mark a model package with its own animations. |
| `required` | `library-required` | Mark a package that needs a separate library. |
| `only` | `library-animations-only` | Mark an animation library without models. |

### Selection badges

| Original ID | Proposed ID | Usage |
| --- | --- | --- |
| `active` | `selection-active-badge` | Mark the active package or animation library. |
| `previous` | `library-previous-choice-badge` | Mark the last library chosen for the pending package. |
