# Viewer agent guide

Start with the [workspace agreements](../../../AGENTS.md#working-agreements) and [viewer development guide](../../../docs/viewer-development.md). The viewer owns input, UI and user preferences. Keep the animation crate usable without this host.

## Trace a control

1. Start in [input.rs](input.rs). `Control::Colours` maps C and the toolbar's virtual input to the same Enhanced Input action, `ToggleColours`. Keep bindings and shortcut text together.
2. [Feathers layout](ui/tools/layout.rs) builds the button with `bsn!`. The [activation observer](ui/tools.rs) filters out `InteractionDisabled` tools and writes a `Control` message.
3. In `PreUpdate`, `stage_buttons` runs before Enhanced Input updates. After it applies actions, `collect` merges simultaneous requests and clears virtual inputs. Preserve focus and context checks.
4. In `Update`, `revalidate` checks availability after search and before shortcuts. `toggle_colours` changes `VoxelRenderSettings.bone_colors` once and sends `Remember::BoneColours`.
5. [Presentation](ui/tools/presentation.rs) reads the resulting state for typed Fluent labels. Follow [Add a control](../../../docs/viewer-development.md#add-a-control) for help and icons and [Add messages](../../../docs/viewer-development.md#add-messages-or-a-language) for both locales and generated callers.

## Choose the save path

- [Autosave](settings/autosave.rs) debounces deliberate inspection actions and successful globe choices for one second and flushes on normal exit. Startup, previews and captures can also change resources. Only user intent should enqueue a save.
- [Settings tabs](ui/tools/menu/settings.rs) edit a draft. Apply merges pending choices. Cancel rolls back the preview. Keep unsaved drafts out of timed and exit writes. See [settings precedence and recovery](../../../docs/viewer-development.md#maintain-viewer-settings).

## First checks from the workspace root

[Input tests](tests.rs) inject control messages for simultaneous key and button activation and unavailable clicks. [Tool tests](ui/tools/tests.rs) exercise widget focus and disabling. [Settings tests](ui/tools/menu/settings/tests.rs) check persistence across restart.

```sh
cargo test --locked -p animatrwr --lib -- colour_action_merges_clicks_and_key_edges_without_repeating unavailable_colour_clicks_are_discarded
cargo test --locked -p animatrwr --lib -- focused_activation_does_not_pause_and_hiding_releases_focus inspection_actions_coalesce_restore_and_ignore_programmatic_changes
```

For changes to shared input or focus, widen to the viewer suite including search, dialogs and LAB BENCH. For text changes rebuild and run the [localisation and UI checks](../../../docs/viewer-development.md#verify-changes).
Leave interactive `cargo dev` to the user unless requested. Give a short checklist for the affected key, button, focus, disabled state and saved behaviour.
