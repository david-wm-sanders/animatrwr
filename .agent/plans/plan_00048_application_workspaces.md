# animatrwr — Application workspaces

**Status** — Initial direction approved · Planning only · Baseline `6d83c56`

**Handover** — Start with Stage 1 when editor work begins. This plan coordinates [Voxels](plan_00049_voxel_model_editor.md) and [Animate](plan_00050_animation_editor.md). [The horse experiment](plan_00020_extended_voxel_rigs.md) can proceed independently. No editor implementation or file format changes yet.

A user opens the pink cowboy in Viewer, repaints his hat in Voxels, adjusts a lasso pose in Animate and watches the result in Viewer. The selection, edits and undo history survive every switch. Neither source file changes until the user chooses a destination outside the installed packages.

## Progress and implementation order

Follow the rows in order across the three plans. Stop at each checkpoint and record the decision before continuing.

| Order | Deliverable | Status |
| --- | --- | --- |
| 1 | [Workspace selector and input](#stage-1--workspace-selector-and-input) | Next · A |
| 2 | [Documents and editor lifecycle](#stage-2--documents-and-editor-lifecycle) | Pending · B |
| 3 | [49.1 · Cube view and picking](plan_00049_voxel_model_editor.md#stage-1--cube-view-and-picking) | Pending |
| 4 | [49.2 · Voxel edits and undo](plan_00049_voxel_model_editor.md#stage-2--voxel-edits-and-undo) | Pending |
| 5 | [50.1 · Timeline and scrubbing](plan_00050_animation_editor.md#stage-1--timeline-and-scrubbing) | Pending |
| 6 | [50.2 · Poses and keyframes](plan_00050_animation_editor.md#stage-2--poses-and-keyframes) | Pending |
| 7 | [Save As, export and recovery](#stage-3--save-as-export-and-recovery) · [49.3](plan_00049_voxel_model_editor.md#stage-3--model-xml) and [50.3](plan_00050_animation_editor.md#stage-3--animation-xml) | Pending · C |
| 8 | [Split viewport and advanced tools](#stage-4--split-viewport-and-advanced-tools) | Later · D |

## Stage 1 — Workspace selector and input

- [ ] Keep Viewer the startup default. Add a top-centre Feathers segmented control between the [selection HUD](../../src/plugins/viewer/ui/hud.rs) and [corner tools](../../src/plugins/viewer/ui/tools/layout.rs). Show `1 Viewer`, `2 Voxels` and `3 Animate` with icons, shortcut hints and an unmistakable selected state independent of colour. Keep the active item distinct from hover and keyboard focus.
- [ ] Reserve space for both neighbours. Test long package names, expanded English, display scaling and 800 × 600. Collapse to accessible icon buttons with key badges and localised tooltips before overlap. Retain search, settings, language and contextual F1 help. Update both Fluent locales and generated callers together.
- [ ] Introduce `WorkspaceMode` as a Bevy state above [ViewerMode](../../src/plugins/viewer/mod.rs). Check workspace feature availability. Keep Single Model and LAB BENCH inside Viewer. Start with separate workspace, viewer, voxel editor and animation editor plugins inside the application. Keep shared UI and camera services alive. Enable only the relevant tools and input contexts. Use small placeholder panels for the first transition test.
- [ ] Route clicks and number-row keys through the same [Enhanced Input](../../src/plugins/viewer/input.rs) actions. Preserve numpad camera views and Viewer’s X toggle. Ignore mode shortcuts during text entry, modal interaction and pointer capture. Cancel or finish a drag exactly once before tearing down tools. Test simultaneous click and key, held movement keys, focus loss and repeated selection.
- [ ] Preserve model, clip, playhead and camera framing on first entry. Pause destructive editing, remember per-mode camera state and restore Viewer playback deliberately. Proposed LAB BENCH transition uses the selected single model and releases the grid before entering an editor. Keep timed benchmarks, headless exports and CLI startup behaviour independent of editor UI.

**Checkpoint A** — Review the selector at normal and compact sizes, keyboard and mouse transitions, LAB BENCH exit and camera continuity. Confirm the behaviour for unsaved gestures before wiring documents.

## Stage 2 — Documents and editor lifecycle

- [ ] Start with one working session containing a model document and a separately identified animation library. Resolve provenance for each, including independent packages, Workshop content and the embedded fallback. Create working copies lazily. Keep original bytes and source order alongside editable records. Treat renderer assets as derived previews. Never mutate cached source assets shared with LAB BENCH or another view.
- [ ] Give records stable editor identities independent of XML offsets, names and GPU slots. Validate model and clip compatibility before preview. A model swap must not silently reinterpret another skeleton’s particle order. Decide how search, package changes, reload and missing sources affect dirty documents.
- [ ] Build one history mechanism with document-specific reversible commands and independent saved revisions. A brush stroke or gizmo drag produces one undo step. Esc rolls back the preview. New edits after undo clear redo. Undoing to the saved revision clears dirty state. Keep camera moves, selection, playback and workspace switches outside history. Route Ctrl+Z and redo to the active document unless a text widget owns them.
- [ ] Publish validated revisions to all interested views. Retain the last good preview and show a visible error if conversion fails. Reject stale asynchronous results. Preserve dirty state, selection, camera and history across modes. Keep document state separate from [settings autosave](../../src/plugins/viewer/settings/autosave.rs).
- [ ] Test a synthetic model and animation edit through Viewer → Voxels → Animate → Viewer. Guard replacement and exit with explicit discard or cancel while saving is unavailable. Use disposable fixtures until persistence is verified.

**Checkpoint B** — Agree on document ownership, history semantics, preview invalidation and dirty-document prompts. Proceed through 49.1–2 and 50.1–2 before implementing the writers.

## Stage 3 — Save As, export and recovery

- [ ] Implement one destination and validation policy around both writers. Save As establishes a new editable source and saved revision. Export writes a copy without retargeting or clearing unsaved changes. Display source, destination and dirty state separately for model and library.
- [ ] Protect installed game, Workshop and embedded sources. Check destination aliases and links, external modifications and explicit overwrite intent. Write to a temporary sibling, validate and reopen before replacement. Retain the previous file and working copy on failure. Clearly identify which document succeeded if saving a pair only partially succeeds.
- [ ] Apply the [model](plan_00049_voxel_model_editor.md#stage-3--model-xml) and [animation](plan_00050_animation_editor.md#stage-3--animation-xml) round-trip checks. Prefer pure Rust operations and typed errors below the UI. Use localised notices and actionable recovery options. Defer crash recovery drafts until explicit saving is reliable.
- [ ] Exercise save, export, cancel, discard, restart, read-only destinations, write failures and quit with two dirty files. Run the [verification matrix](../../README.md#verification-matrix), viewer input, tools, localisation and editor suites. Leave interactive `cargo dev` review to the user.

**Checkpoint C** — Demonstrate the opening workflow end to end. Reopen both outputs, compare the preview and verify original hashes. Decide whether to expose editor startup through CLI subcommands.

## Stage 4 — Split viewport and advanced tools

- [ ] Prototype an optional split view with orthographic bind-pose cubes on the left and a running character through the existing renderer on the right. Feed both from one document revision. Show a clear preview state during uploads. Allow different cameras, a resizable divider and an easy return to one view.
- [ ] Test picking with viewport origin, scale and resizing. Keep input with the viewport that owns the gesture. Isolate editor guides, selection, render layers and capture targets. Check multi-camera admission, scratch memory and fallback using the [renderer guide](../../crates/bevy_animated_pointclouds/README.md). Avoid a second render cost when hidden.
- [ ] Review [voxel tools](plan_00049_voxel_model_editor.md#stage-4--advanced-modelling) and [animation tools](plan_00050_animation_editor.md#stage-4--advanced-animation) independently. Keep IK, sockets and extended rigs optional. Extract reusable crates only after demonstrated reuse.

**Checkpoint D** — Compare single and split workflows on supported graphics paths. Agree on adoption and follow-ups.

## Review log

| Review | Decision |
| --- | --- |
| Direction · `6d83c56` | Three modes, selector, working copies, shared history infrastructure, source protection, separate app plugins and split-view research approved. |
| A · Navigation | Pending |
| B · Documents | Pending |
| C · Persistence | Pending |
| D · Split view | Pending |
