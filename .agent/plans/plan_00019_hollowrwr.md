# hollowrwr — Offline voxel model optimisation

**Status** — Planned · Independent of the [renderer refactor](plan_00018_voxel_rendering.md#pre-stage-6--retire-runtime-hollowing) · No implementation started

Give RWR model authors a standalone Rust CLI to inspect interior voxels and write an optimised copy of a model. Keep the original XML intact for editing. Authors choose which version to distribute after comparing the results.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Establish the XML contract](#stage-1--establish-the-xml-contract) | Pending |
| 2 | [Analyse interior voxels](#stage-2--analyse-interior-voxels) | Pending · Checkpoint A |
| 3 | [Write a separate optimised model](#stage-3--write-a-separate-optimised-model) | Pending |
| 4 | [Verify and document](#stage-4--verify-and-document) | Pending · Checkpoint B |

## Scope and ownership

Propose a workspace binary at `tools/hollowrwr/` with the shared lint policy. Depend on [rwr_data](../../crates/rwr_data/) for parsing and validation. Keep the selection algorithm and XML writer in the tool. No Bevy, Steam installation, GPU or catalogue discovery is needed. The viewer, loaders and animation plugin have no dependency on the tool.

The [rendering plan](plan_00018_voxel_rendering.md) can remove the runtime implementation and proceed with pooling independently. Recover the original Rust filter and tests from Git when work begins.

```powershell
git show 1256e24:crates/bevy_voxel_anim/src/point_cloud.rs
```

```mermaid
flowchart LR
    S[Original XML] --> V[Validate with rwr_data]
    V --> H[Find same-bone interiors]
    H --> R[Report candidates and savings]
    H -->|Explicit output path| M[Remap retained voxel indices]
    S --> W[Rewrite affected XML records]
    M --> W
    W --> C[Reparse and compare]
    C -->|Verified| O[Publish separate XML]
    O --> A[Inspect in animatrwr or RWR]
```

## Proposed interface

```powershell
hollowrwr costume_panda.xml --analyse
hollowrwr costume_panda.xml --method neighbours --output costume_panda_optimised.xml
hollowrwr costume_panda.xml --method faces --output costume_panda_faces.xml
```

Require either `--analyse` or an explicit `--output`. Analysis writes no files and compares both methods. Default exports to `neighbours`. Refuse existing destinations and source aliases. Report the method, input count, eligible points, skipped cases, removed count, output count and percentage reduction. Include the input path and relevant index in errors.

| Method | Same-bone coverage needed to remove a voxel | Evidence from the [original investigation](archive/plan_00003_gpu_point_cloud_optimisation.md) |
| --- | --- | --- |
| `neighbours` | All 26 surrounding cells | Removed 1.48% of vanilla points. Eight fixed views matched. |
| `faces` | All six axis-aligned neighbours | Removed 7.04%. Six of eight views changed. Warn about gaps and loss of detail. |

These historical measurements used bound renderer points. XML can include unbound voxels, duplicate references and extra sticks. Report raw and eligible counts separately. Neither filter guarantees visual equivalence for every pose, renderer or camera.

## Stage 1 — Establish the XML contract

- [ ] Inspect representative vanilla and Workshop models alongside [the XML types](../../crates/rwr_data/src/xml.rs) and [binding resolution](../../crates/rwr_data/src/model.rs). Identify metadata, optional attributes, unknown elements and references beyond the standard binding table.
- [ ] Create small original fixtures for solid blocks, cavities, adjacent bones, negative coordinates, duplicate assignments, unbound voxels, partial alpha and extra sticks. Include malformed indices and a case where removing a voxel shifts references in several groups.
- [ ] Define the safe subset for export. Preserve unbound and ambiguously bound voxels. Treat uncertain or transparent neighbours conservatively when determining coverage. Reject unsupported references that cannot be remapped safely. Document any difference from the historical filter.
- [ ] Evaluate an XML event-based rewrite using the workspace's `quick-xml`. The existing deserialisation types describe known fields. Verify preservation of unknown data before selecting a writer.

## Stage 2 — Analyse interior voxels

- [ ] Port the same-bone occupancy checks and tests from `1256e24`. Return a keep mask indexed by **original XML voxel index**. Evaluate every point against the unchanged occupancy set so a single pass removes the interior and keeps the outer layer.
- [ ] Support the source format's integer coordinates and stick indices independently of the renderer's packed coordinate range, 17-bone limit and the old occupancy bit mask. Check neighbour arithmetic at integer limits. Test widely separated points without allocating a huge grid.
- [ ] Implement the read-only report. Compare clean fixtures with the previous implementation and reconcile any differences on installed characters. Include `costume_panda` and `soldier_easter_bunny`, which previously lost 344 and 956 points respectively with Faces.

**Checkpoint A** — Review counts, skipped cases, method defaults and example reports before enabling XML output. Agree which inputs can be rewritten safely.

## Stage 3 — Write a separate optimised model

- [ ] Build one old-to-new index map in original order. Remove selected voxel definitions and every reference to them. Rewrite each retained `skeletonVoxelBindings` index through the map. Preserve group order, constraint indices, repeated references and first-binding precedence.
- [ ] Keep particle IDs, particle order, stick direction, positions, colour values, opacity and unrelated metadata intact. Test empty groups and models with no removable points. Fail clearly if the result cannot round-trip.
- [ ] Write a temporary sibling file. Reparse with `rwr_data` and compare the complete skeleton, retained voxel sequence and remapped bindings with the expected result. Publish only after validation, without overwriting an existing file. Clean up temporary output on failure.
- [ ] Test invalid XML, invalid references, source aliases, occupied destinations and interrupted writes. Confirm the input remains byte-identical on success and failure.

## Stage 4 — Verify and document

- [ ] Run formatting, locked checks, tests and strict Clippy for the tool. Inspect its dependency tree and confirm it builds without Bevy. Verify the existing viewer and plugin can still build independently.
- [ ] Load originals and exported copies from separate scratch packages. Use [Photographrwr](../skills/photographrwr/SKILL.md) with identical camera settings and animation times. Compare front, side, oblique and close-up views at joint bends. Record lost details or exposed gaps for each method.
- [ ] Check output in RWR where possible. Record renderer-specific limits and any unverified compatibility. Document the CLI, safe output behaviour, examples and the importance of retaining the editable original.

**Checkpoint B** — Review the XML comparisons and visual examples. Decide whether the tool is ready to distribute. Keep batch export, additional shell thicknesses and other optimisation methods for later.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| Scope | `1256e24` · Historical filter and tests | Separate offline Rust CLI. Preserve original source files and keep hollowing out of the runtime. |
| A · Analysis | | |
| B · Export | | |
