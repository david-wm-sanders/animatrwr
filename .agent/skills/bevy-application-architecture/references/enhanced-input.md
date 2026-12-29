# Route one action from two inputs

Follow [input.rs](../examples/foundation/src/input.rs) for one controller. Its `Play` context binds Space and a registered custom input to the same `Pause` action. Its `Modal` context binds Esc to `Dismiss`. Only the [pause plugin](../examples/foundation/src/lib.rs) changes simulation state. For multiple players, scope each action to its controller.

## Trace one frame

| Time | Check |
| --- | --- |
| Picking and focus dispatch | The `activate` observer accepts an enabled control in its current context. A focused button owns Space. |
| Before `EnhancedInputSystems::Update` in `PreUpdate` | `stage` switches contexts, disables both on window focus loss and stages a button edge in `CustomInputs`. |
| After `EnhancedInputSystems::Apply` | `collect` requires a fired action and a fresh source. Remove the custom value every frame. Accept a keyboard edge only when the window or no widget owns focus. |
| In `Update` | Run `menu` then `commit` before `PauseSet::Apply`. A dialog transition invalidates even a request collected earlier in the same frame. |
| After `PauseSet::Apply` | Rotation and [button presentation](feathers-ui.md) both read the new state. |

In [control.rs](../examples/control.rs), `pause_requested` models the expected result. Use it as a test oracle. When the action already combines both sources, polling Space in another writer can undo the change.

**First check.** Run [focused_space and modal_boundary](testing.md#run-the-example). A focused Pause button may emit its own activation. Space on a different widget must leave gameplay alone. For a double toggle, log focus, context, activation, collected edge and state writes for one frame.

**Press, hold and release.** A held action can stay `Fired` across updates. Use its value each update for continuous movement. For Pause, `just_pressed` or a virtual edge admits one request. Repeat, idle and release frames never toggle. Release stops a held action and permits a fresh press. Reset on focus loss. Leave typing, clipboard and IME with the text widget.

In the [desktop tests](../examples/foundation/src/tests.rs), follow `opening_and_closing_own_the_frame`. A virtual Pause arrives alongside Space on Settings. The dialog opens, so the request is discarded. Space on Cancel then restores focus without resuming the cube.
