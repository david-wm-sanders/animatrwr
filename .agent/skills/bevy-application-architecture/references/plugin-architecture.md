# Draw the plugin contract

For the [layered pattern](workspace.md), wrap the simulation in a host resource. Keep the rules in ordinary Rust. Keep actions, focus, translation and registration in the Bevy adapter.

| Boundary | Writer | Reader and observable result |
| --- | --- | --- |
| Pause request | Collect one press in `PreUpdate` | Gameplay rechecks availability after modal changes in `Update`. Consume or discard the request once. |
| Paused state | Gameplay calls `Simulation::toggle_pause` | Presentation reads after gameplay. A paused simulation offers Resume in the same update. |

A transient request can expire every frame. Decide explicitly what happens when its reader is inactive. Use state for a value that must persist. A buffered message can notify several scheduled readers. An observer can handle widget activation. A simple decision such as `pause_requested` can return its answer directly.

**First check.** Run [one_toggle and button_offers_next_action](testing.md#run-the-example). In a Bevy host, repeat by advancing one update and asserting state and label. If the label lags, check system ordering. Plugin installation order alone cannot guarantee the writer runs first. Chain systems or order public sets in a shared schedule. Check when deferred changes become visible.

Expose the registration type plus what consumers need to configure, drive or observe the feature. Put prerequisites, schedule and supported extension points in crate Rustdoc. A consumer should be able to use the plugin without importing its private systems.

## Agent guidance

Adapt the [root template](../templates/root-AGENTS.md) for the host. Use the [feature template](../templates/feature-AGENTS.md) where a local invariant is easy to miss, such as modal dismissal invalidating gameplay input. A small angle conversion module with one caller and adjacent tests can rely on function documentation.

- From the root, follow the explicit local guide link to the writer and nearest test, even when the editor discovers only root instructions.
- Starting inside a feature, follow its link back to the workspace for dependency boundaries and common checks.
- Copy templates only when requested. Resolve links relative to each installed guide, remove unused sections, replace placeholders and verify both routes. Keep the full handover in the linked task.
