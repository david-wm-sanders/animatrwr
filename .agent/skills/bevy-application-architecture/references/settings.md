# Preview and persist one preference

The [standalone host](../examples/foundation/README.md) edits angular speed in degrees per second. The [simulation](../examples/foundation/crates/simulation/src/lib.rs) owns the bounds and the reversible `SpeedPreview`. The Bevy [input adapter](../examples/foundation/src/input.rs) accepts changes only from the active slider, drops queued edits on focus loss and lets dismissal win over Apply. Cancel restores the rate and leaves the cube at its current angle.

| Action | Live speed | Saved override |
| --- | --- | --- |
| Open at 60 | Snapshot 60 | Unchanged |
| Drag to 90 | Preview 90 after validation | Unchanged |
| Cancel | Restore 60 | Unchanged |
| Reopen, choose 90 and Apply | Use 90 after successful save | 90 |
| Reset and Apply | Resolve the inherited value | Remove this override |

## Resolve the rate

1. Compile [defaults.toml](../examples/foundation/assets/defaults.toml) into the binary. Overlay the saved `rotation_speed`, then the optional `CUBE_SPEED` launch value. The example uses `./cube-settings.toml` for easy inspection. Choose a per-user path in a distributed application.
2. Keep that resolved rate as the committed value. The optional draft starts empty. Validate before converting to whole degrees in 0–360. The slider uses the same limits. Refreshing `SliderValue` after a language change must never create a user edit.
3. Apply with no draft does nothing. A deliberate edit supersedes the temporary launch value after a successful write. Reset previews the embedded default. Applying that value removes the key so a later version can supply a new default. Resetting the only key can leave an empty file.

## Save and recover

Follow [Settings](../examples/foundation/src/settings.rs) into the [file writer](../examples/foundation/src/settings/store.rs). The writer edits the loaded TOML with `toml_edit`, preserving neighbouring keys, comments and the existing value's formatting when replacing it. Removing a key also removes comments attached to it. The first write seeds the single setting from the commented default. For a larger schema, start with an empty document and copy comments only for changed keys.

Write and sync a temporary file beside the destination. Compare the current file with the original bytes before replacement. Use a no-clobber operation on first creation. This catches stale snapshots. A concurrent writer can still race the final replacement of an existing file. Coordinate writers if that matters.

| Failure | Response |
| --- | --- |
| Invalid or unreadable at startup | Use the fallback rate, show the issue and block writes. Repair the file and restart. |
| External edit | Preserve both the external file and the in-memory draft. Restart to load the new file. Cancel discards the draft. |
| Write failure | Keep the dialog open. Repair access and retry Apply. Publish the rate only after the writer accepts it. |

Use `thiserror` at the file boundary. Keep the path and underlying error for logs. [Presentation](../examples/foundation/src/ui.rs) matches the variant and selects a typed message. A language switch can retranslate the same problem without repeating the write.

## Choose when to save

Use explicit Apply for previews. The language choice here takes effect immediately and lasts for the session. To remember an immediate preference, queue just that committed field, restart a short debounce timer after each change and flush pending work on exit. Share one writer and refresh its snapshot after each save. Keep launch values and unfinished previews out of both the queue and the exit flush. Test closing during the debounce period and cancelling another field while a write is pending.

**First check.** Run `cargo test --locked --features desktop --bin pause_host settings::` from the example. The [file tests](../examples/foundation/src/settings/tests.rs) use temporary directories. Then run the [schedule tests](testing.md#widen-the-check) to check dismissal, language changes and restart.
