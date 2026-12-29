# Route one action from two inputs

Assume one controller and a discrete pause command. Bind the physical key and virtual button to one action. Only the consumer changes simulation state. For multiple players, scope that action to its controller.

## Trace one frame

| Time | Check |
| --- | --- |
| After picking and focus dispatch | Determine who owns Space. Let the focused widget handle activation. Block gameplay while a modal owns input or the window lacks focus. |
| Before `EnhancedInputSystems::Update` in `PreUpdate` | Stage the enabled widget's activation as a one-frame custom input. Respect context ownership at collection. |
| After `EnhancedInputSystems::Apply` | Collect a fresh press once, coalesce equivalent sources and clear the virtual edge. A held key alone supplies no new press. |
| In `Update` | Process modal changes before consuming requests. Drop requests that became invalid. |
| After the writer | Read the result for both simulation and [button presentation](feathers-ui.md). |

In [control.rs](../examples/control.rs), `pause_requested` models the expected result. Use it as a test oracle. When the action already combines both sources, polling Space in another writer can undo the change.

**First check.** Run [focused_space and modal_boundary](testing.md#run-the-example). A focused Pause button may emit its own activation. Space on a different widget must leave gameplay alone. For a double toggle, log focus, context, activation, collected edge and state writes for one frame.

For movement, track held state until release and cancel it on focus loss. Leave text entry and IME events with the text widget.
