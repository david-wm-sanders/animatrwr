# Draw the plugin contract

For the [layered pattern](workspace.md), wrap the simulation in a host resource. Keep the rules in ordinary Rust. Keep actions, focus, translation and registration in the Bevy adapter.

## Follow one update

The [desktop host](../examples/foundation/src/main.rs) installs `DefaultPlugins` before Feathers and Enhanced Input, then registers the language, controller and UI with a theme before startup. The [pause plugin](../examples/foundation/src/lib.rs) needs only basic scheduling. Its ordering tests substitute `MinimalPlugins` and supply requests directly.

```mermaid
flowchart TD
    Host[Host installs plugins] --> Pause[PausePlugin registers Playback, TogglePause and PauseSet]
    Pause --> Startup[Startup · desktop spawns scene, controller and UI]
    Startup --> Collect[PreUpdate · stage and collect input]
    Collect --> Input[Update · menu settles then host writes accepted requests]
    Input --> Apply[PauseSet::Apply · consume all and toggle at most once]
    Apply --> Read[Update · rotate or observe current Playback]
    Read --> Collect
```

| Boundary | Owner and timing | What a reader sees |
| --- | --- | --- |
| `TogglePause` | A host producer writes before `PauseSet::Apply` in `Update`. The plugin reads every pending message each update. | Two accepted presses in one update count once. Keep the reader active. Discard blocked input at the producer so it cannot fire when a modal closes. |
| `Playback` | Only the plugin's private `apply` system toggles the simulation. | `rotate.after(PauseSet::Apply)` sees the change immediately. A returning reader sees current state without needing old messages. |
| `Rotor` | The desktop scene marks the cube. Only `rotate` changes its transform during playback. | A paused frame leaves its angle alone. An absent cube requires no queued work. |

Registration order matters when a plugin looks up a prerequisite during construction. For per-frame execution, order writers and readers explicitly in the same schedule. Here a message write and a resource mutation are immediate. If a producer queues a component change through `Commands`, ensure deferred work is applied before querying that component.

**First check.** Run `cargo test --locked --test ordering` in the [standalone workspace](../examples/foundation/README.md). The [first test](../examples/foundation/tests/ordering.rs) deliberately registers the reader first. It expects `[true, true]` after two requests and an idle update. Toggling per message produces `[false, false]`. A one-frame lag would give `[false, true]`.

Trace [real input](enhanced-input.md#trace-one-frame) through the same contract. The label follows the same set as rotation and should offer Resume immediately. The [plain Rust tests](testing.md#run-the-example) cover the next-action rule separately.

Keep systems private. Use `pub(super)` for a parent module or `pub(crate)` for collaborators inside one crate. Reserve `pub` for the documented host contract. Here the registration type, message, read API and set suffice. Consumers never import `apply` or access the wrapped simulation directly.

## Agent guidance

Adapt the [root template](../templates/root-AGENTS.md) for the host. Use the [feature template](../templates/feature-AGENTS.md) where a local invariant is easy to miss, such as modal dismissal invalidating gameplay input. A small angle conversion module with one caller and adjacent tests can rely on function documentation.

For a second command in the cube example, fill in the template with the [input producer](../examples/foundation/src/input.rs), [state writer and ordering set](../examples/foundation/src/lib.rs), [rotation](../examples/foundation/src/main.rs) and [presentation](../examples/foundation/src/ui.rs) consumers, and [schedule test](../examples/foundation/src/tests.rs). This gives a reader the route from a shortcut to the changed frame.

- From the root, follow the explicit local guide link to the writer and nearest test, even when the editor discovers only root instructions.
- Starting inside a feature, follow its link back to the workspace for dependency boundaries and common checks.
- Copy templates only when requested. Resolve links relative to each installed guide, remove unused sections, replace placeholders and verify both routes. Keep the full handover in the linked task.
