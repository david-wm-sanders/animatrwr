# Preview and persist one preference

Assume a modal edits angular speed in degrees per second. For this example Cancel restores the rate and leaves the cube at its current angle.

| Action | Live speed | Saved override |
| --- | --- | --- |
| Open at 60 | Snapshot 60 | Unchanged |
| Drag to 90 | Preview 90 after validation | Unchanged |
| Cancel | Restore 60 | Unchanged |
| Reopen, choose 90 and Apply | Use 90 after successful save | 90 |
| Reset and Apply | Resolve the inherited value | Remove this override |

**First check.** Run [preview_is_reversible](testing.md#run-the-example) for an integer slider bounded to 0–360. It checks preview and rollback only. Exercise Apply and restart against a temporary directory. A failed write should leave edits available for retry.

Distinguish defaults, saved overrides, optional launch overrides and the draft. If a temporary launch value leaks into the file, inspect which fields are written on Apply. Persist deliberate edits only. Share bounds between sliders and file validation. Reject invalid files without overwriting them. Check finiteness before bounding floating-point input.

If a language change discards the draft, check whether rebuilding widgets also recreated editor state. Immediate preferences outside a modal can share the writer. Keep uncommitted previews out of autosave and exit flushes.
