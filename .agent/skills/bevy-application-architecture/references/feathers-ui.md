# Present an action with Feathers

Start with the [desktop host](../examples/foundation/src/main.rs) and [mounted controls](../examples/foundation/src/ui.rs). Install `FeathersPlugins` after the window, picking, focus and UI plugins. Choose a theme once. Reuse `button(control)` for consistent sizing and `text(part)` for a non-interactive caption or badge.

Each `bsn!` button scene assigns `Control` to the Feathers button. Its caption contains the next action and an optional key badge. Keep `Pickable::IGNORE` on both children so a click targets the button. The example localises the display name for a fixed Space binding. If bindings are editable, derive the badge from the active binding.

| Responsibility | Where to look |
| --- | --- |
| Mouse and keyboard | `FeathersButton` supplies a tab stop. Tab and Shift+Tab traverse its group. The [activation observer](../examples/foundation/src/input.rs) forwards enabled presses into the [input route](enhanced-input.md). |
| Modal ownership | `menu` remembers focus and moves it to Cancel inside `TabGroup::modal()`. The full-screen overlay blocks pointer hits. `availability` disables the toolbar. Dismissal restores a surviving focus target. |
| Editable values | The speed slider emits `ValueChange<f32>`. Check the source and validate before [previewing](settings.md). Reflect the draft back into `SliderValue` only when it differs. |
| Presentation | `present` updates text and accessible names in place, including disabled controls during a language change. Only enabled buttons offer help. Hover takes priority over keyboard focus. |

**First check.** [button_offers_next_action](testing.md#run-the-example) starts with Pause and expects Resume after one change. In the host, click the badge, then Tab to the button and press Space. Each gesture should toggle once. A dead badge area suggests a child picking target. A double toggle suggests a second handler. Test disabled activation with a widget event as well as the pointer.
