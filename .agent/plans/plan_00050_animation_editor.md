# animatrwr — Animation editor

**Status** — Direction approved · Awaiting [Plan 49 Checkpoint B](plan_00049_voxel_model_editor.md#stage-2--voxel-edits-and-undo) · Baseline `6d83c56`

**Handover** — Begin with read-only scrubbing. Then adjust the pink cowboy’s hand orbit in a working copy of `invisible_lasso`, inspect the loop and undo it. Keep the original animation and rig intact. Follow [Plan 48’s implementation order](plan_00048_application_workspaces.md#progress-and-implementation-order).

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Timeline and scrubbing](#stage-1--timeline-and-scrubbing) | Order 5 · A |
| 2 | [Poses and keyframes](#stage-2--poses-and-keyframes) | Order 6 · B |
| 3 | [Animation XML](#stage-3--animation-xml) | Order 7 · C |
| 4 | [Advanced animation](#stage-4--advanced-animation) | Later |

## Stage 1 — Timeline and scrubbing

- [ ] Add `AnimationEditorPlugin` inside the application. Use the shared header, a viewport with skeleton and marker toggles, a particle inspector and a bottom timeline. Move playback controls beside the playhead. Keep F1, focus, text input and localisation consistent with [the viewer guide](../../docs/viewer-development.md).
- [ ] Open a compatible model and animation library in the [working session](plan_00048_application_workspaces.md#stage-2--documents-and-editor-lifecycle). Preserve the model and library origins independently. Keep identity by source record even when clips share a name. Check particle counts and order. Warn when skeleton correspondence cannot be established.
- [ ] Start with one row of whole-pose keys. [RWR frames](../../crates/rwr_data/src/xml.rs) store ordered particle positions at a timestamp. Distinguish actual keys from interpolated poses. Show source seconds, selected key, duration, loop and speed. Offer timeline zoom, pan, jump to key, play, pause, step and scrub.
- [ ] Use [existing playback](../../crates/bevy_rwr_anim/src/animation.rs) as the sampling reference. Pause during scrubbing, keep the playhead stable when changing speed and avoid applying the playback multiplier twice. Define exact-key, end hold, zero-duration, repeated-time and loop-seam behaviour. A display or snapping frame rate must not quantise source timestamps.
- [ ] Compare direct seeking with sequential playback at keys, midpoints and around the seam. Include one-shot and looping clips, a single-frame pose and the local [lasso reference](plan_00020_extended_voxel_rigs.md#stage-6--gait-synchronisation-and-lasso) when available. Keep a synthetic fixture so tests work without installed assets.

**Checkpoint A** — Review the timeline and preview against Viewer at identical times. Confirm scrubbing, navigation and switching modes leave the document clean.

## Stage 2 — Poses and keyframes

- [ ] Add, duplicate, delete and retime whole-pose keys. Inserting between keys starts from the evaluated particle positions. Require an explicit key before editing an interpolated pose in the first iteration. Define collision, last-key deletion and clip-end policies. Never silently overwrite another key or shorten a final hold.
- [ ] Select particles directly in the viewport or by name in the inspector. Display skeleton-only, overlaid and clean views. Provide model-space XYZ fields, axis handles, constrained planes and optional snapping. Make occluded or coincident joints selectable. Distinguish anatomical left and right from screen direction.
- [ ] Write a changed model-space particle position into the selected frame. Re-evaluate connected sticks, bounds and skin matrices through the existing animation path. Warn about collapsed or stretched segments using the bind pose as a reference. Leave authored positions intact until the user explicitly requests a correction.
- [ ] Add previous and next key onion skins with clear time and colour cues. Keep guides out of picking, clean captures and ordinary Viewer playback. Compare hand trajectories, foot drift, abrupt roll and seam continuity. Consult [Plan 24](plan_00024_forearm_transport_symmetry.md) when plausible joint motion still produces a twist.
- [ ] Treat a gizmo drag, numeric edit or key retime as one command in the shared history. Cancel restores the prior pose and time. Preserve selections by stable identity after sorting. Verify undo and redo across mode switches with an independently edited voxel model.
- [ ] Review the lasso from the front and above at normal speed and slow motion. Check the raised hand clears the hat, the planted boots remain stable and the invisible rope reads from the movement alone. Compare a clean preview with the original at matched camera settings.

**Checkpoint B** — Approve particle editing and key operations. Demonstrate a changed loop in Viewer and an exact undo. Proceed to [shared persistence](plan_00048_application_workspaces.md#stage-3--save-as-export-and-recovery) with [model export](plan_00049_voxel_model_editor.md#stage-3--model-xml).

## Stage 3 — Animation XML

- [ ] Preserve original XML alongside the [validated animation set](../../crates/rwr_data/src/animation.rs). Validation sorts frames for playback. Retain source ordering, comments, unknown metadata, original numeric spelling and absent defaults in untouched records. Preserve the distinction between clip names and record identity.
- [ ] Save As writes the complete working library to a chosen safe destination. Offer a separate selected-clip export with explicit scope. Keep other clips intact. Write finite coordinates and times, preserve position order and revalidate duration, speed, loop and frame sizes. Keep any retiming or reordering of edited keys explicit.
- [ ] Require byte-identical no-op copies on supported fixtures. Reparse changes and compare key values, untouched spans, sampled positions and transforms. Test duplicate names, source order, missing optional speed, invalid values and failed writes. Leave unrelated clips and the original installed source untouched.
- [ ] Reopen the exported library and compare rendered keys, fixed-rate frames and the loop seam through the [Photographrwr workflow](../skills/photographrwr/SKILL.md). Compare approved hashes before regenerating old captures. Record commands, inputs, timing and any differences. Distinguish viewer compatibility from in-game verification.

**Checkpoint C** — Review the exported loop, round-trip evidence and remaining unsupported source cases before adopting the writer.

## Stage 4 — Advanced animation

- [ ] Explore stick manipulation, rotation handles, foot planting, length constraints and inverse kinematics as optional editing operations. For RWR, bake approved results to complete particle frames. Retain undo and compare the baked motion to the preview.
- [ ] Investigate motion trails, multi-key selection, copy and paste, mirroring, offsets and curve tools. Keep authoring interpolation separate from what the target format actually plays back.
- [ ] Use [Plan 20’s horse and rider](plan_00020_extended_voxel_rigs.md#stage-5--sockets-and-a-seated-rider) to evaluate hierarchical rotations, sockets and independent clocks. Retain explicit bone roll in a suitable provider. Identify information loss before offering conversion to particle-only clips.
- [ ] Consider paired perspective and orthographic views through the [shared split viewport](plan_00048_application_workspaces.md#stage-4--split-viewport-and-advanced-tools). Keep one playhead, pose and selection across views.

## Review log

| Review | Decision |
| --- | --- |
| Direction · `6d83c56` | Whole-pose timeline and native particle editing first. Rotation tools, IK and hierarchical authoring follow later. |
| A · Sampling | Pending |
| B · Editing | Pending |
| C · Export | Pending |
