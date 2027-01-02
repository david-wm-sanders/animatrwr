# animatrwr — Voxel model editor

**Status** — Direction approved · Awaiting [Plan 48 Checkpoint B](plan_00048_application_workspaces.md#stage-2--documents-and-editor-lifecycle) · Baseline `6d83c56`

**Handover** — Begin with picking and a disposable cube view. The first real edit is a reversible change to the pink cowboy’s hat in bind pose. View it on the running cowboy without saving, undo it and recover the original image. Use [Plan 48’s implementation order](plan_00048_application_workspaces.md#progress-and-implementation-order).

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Cube view and picking](#stage-1--cube-view-and-picking) | Order 3 · A |
| 2 | [Voxel edits and undo](#stage-2--voxel-edits-and-undo) | Order 4 · B |
| 3 | [Model XML](#stage-3--model-xml) | Order 7 · C |
| 4 | [Advanced modelling](#stage-4--advanced-modelling) | Later |

## Stage 1 — Cube view and picking

- [ ] Implement `VoxelEditorPlugin` in the application. Keep the shared header, add a left tool rail, right colour and stick inspector, and a compact status line for XYZ, selection count, binding and mirror state. Hide Viewer transport controls while editing. Use localised labels, visible focus and contextual F1 help.
- [ ] Build a sparse cell index from [source voxels and binding groups](../../crates/rwr_data/src/xml.rs). Preserve stable record identity, order, unbound records, duplicate coordinates and multiple references. Identify ambiguous cells explicitly. Decide how overlapping records can be inspected before allowing edits there.
- [ ] Show actual cubes in bind pose with a ground grid, axis indicator and selected-face highlight. Start with a simple cube path. Compare instancing and exposed-face meshes if rebuilding becomes expensive. Keep the existing point-cloud renderer for playback preview. Both views consume the same working copy.
- [ ] Implement CPU grid traversal using a 3D digital differential analyser. Transform the viewport ray into model space, intersect the grid bounds and step cell boundaries in distance order. Establish cell centres, handedness and half-cell offsets against known source points. Return the hit record, face normal and adjacent placement cell.
- [ ] Cover orthographic and perspective cameras, numpad views, orbit, pan, zoom, a ray starting inside the grid, negative coordinates, zero direction components, edge and corner ties, empty cells and out-of-bounds placement. Define a work plane for the first voxel in empty space. Keep camera dragging and UI clicks from painting.

**Checkpoint A** — Pick and highlight a known face on all six sides of an asymmetric fixture. Compare the proposed placement ghost with the adjacent cell at several zoom levels. Confirm camera feel and compact UI before allowing mutation.

## Stage 2 — Voxel edits and undo

- [ ] Start with selection, eyedropper and paint. Edit source sRGB and opacity. Preserve omitted alpha and unrelated values where possible. Round-trip colours through the [existing conversion](../../crates/bevy_rwr_assets/src/model.rs) for display. Keep packed linear RGBA8 out of the editable source.
- [ ] Add and erase individual voxels and continuous strokes. Preview the adjacent cell and active stick. Reject unsupported coordinates, missing bindings and unintended overwrites with clear feedback. For the initial RWR preview respect the −256…255 packed range and 17-stick compatibility policy. Surface source records that the viewer omits.
- [ ] Add rectangular selection, box creation and removal, move, connected fill and mirroring incrementally. Define fill connectivity, collision policy, symmetry plane and mirrored binding behaviour. Deduplicate symmetry-plane cells. Preview affected counts and allow cancellation before large edits.
- [ ] Support explicit stick assignment with a searchable binding list, skeleton overlay and bone colours. Distinguish geometry edits from rig edits. Keep skeleton particle IDs, rest transforms and stick order intact. Test newly added voxels and moved regions against an animation that separates neighbouring limbs.
- [ ] Use [shared history](plan_00048_application_workspaces.md#stage-2--documents-and-editor-lifecycle). Store the exact prior records and bindings for each changed identity. Coalesce a drag into one command, interpolate skipped cells, cancel cleanly and skip no-ops. Verify undo after erasing a lower-index voxel restores later references.
- [ ] Refresh only affected previews where practical. Test paint, rebind, delete, undo and redo while switching modes. Check bounds, counts, colours and old allocation release. Start with sequential bind-pose editing and animated preview. Defer picking animated geometry.

**Checkpoint B** — Repaint the cowboy’s hat, add a bound detail and inspect it while running. Undo to the original source and compare a matched capture. Proceed to [Plan 50 Stage 1](plan_00050_animation_editor.md#stage-1--timeline-and-scrubbing) before model export.

## Stage 3 — Model XML

- [ ] Join [Plan 48 Stage 3](plan_00048_application_workspaces.md#stage-3--save-as-export-and-recovery) after both editors support in-memory edits. Study [hollowrwr’s span-preserving exporter](../../tools/hollowrwr/src/export.rs) and its limits. Additions, painting and rebinding need more than its deletion mask. Keep shared XML operations Bevy-independent.
- [ ] Preserve source spelling, comments, unknown attributes, untouched colours and the complete skeleton, including `bodyAreaHint` and `invMass`. Rebuild affected voxel indices and references consistently. Preserve original first-binding semantics and untouched group order. Refuse edits that cannot safely retain ambiguous data.
- [ ] Require byte-identical no-op output on supported fixtures. After edits, check the changed spans and compare parsed positions, bindings and metadata. Exercise empty groups, duplicate names, alpha, malformed references and deletions crossing multiple groups. Validate the output with [rwr_data](../../crates/rwr_data/src/model.rs) and the actual viewer loader.
- [ ] Reopen a Save As copy, compare bind and animated images to the preview and verify the original file hash. Keep installed and Workshop assets read-only. Separate viewer verification from any future game compatibility claim.

**Checkpoint C** — Approve the supported edit and export matrix, documented exclusions and recovery behaviour.

## Stage 4 — Advanced modelling

- [ ] Join the [split viewport prototype](plan_00048_application_workspaces.md#stage-4--split-viewport-and-advanced-tools). Check that a change to the orthographic cube view reaches the posed preview while motion continues.
- [ ] Consider slice isolation, extrusion, rotations, reusable stamps, palette replacement, layers and procedural brushes. Evaluate hollowing as an explicit export operation on a copy.
- [ ] Investigate animated picking only after defining how a posed hit maps back to a unique source voxel. Review extended rig bindings separately with [Plan 20](plan_00020_extended_voxel_rigs.md).

## Review log

| Review | Decision |
| --- | --- |
| Direction · `6d83c56` | Bind-pose cubes, CPU grid picking and existing renderer preview approved for the first iteration. |
| A · Picking | Pending |
| B · Editing | Pending |
| C · Export | Pending |
