# hollowrwr — Offline voxel model optimisation

**Status** — Read-only analysis complete · Stage 2.5 next · XML output pending

Give RWR model authors a standalone Rust CLI to inspect interior voxels and write an optimised copy of a model. Keep the original XML intact for editing. Authors choose which version to distribute after comparing the results.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Establish the XML contract](#stage-1--establish-the-xml-contract) | Complete · Proposed export boundary recorded |
| 2 | [Analyse interior voxels](#stage-2--analyse-interior-voxels) | Complete · [Checkpoint A results](#checkpoint-a-results) |
| 2.5 | [Extend rwr_data particle metadata](#stage-25--extend-rwr_data-particle-metadata) | Next · Read-only |
| 3 | [Write a separate optimised model](#stage-3--write-a-separate-optimised-model) | Pending |
| 4 | [Verify and document](#stage-4--verify-and-document) | Pending · Checkpoint B |

## Scope and ownership

The [workspace binary](../../tools/hollowrwr/) inherits the shared lint policy and uses [rwr_data](../../crates/rwr_data/) for parsing and validation. The selection algorithm lives in the tool. Keep the future XML writer there too. No Bevy, Steam installation, GPU or catalogue discovery is needed. The viewer, loaders and animation plugin have no dependency on the tool.

The [rendering plan](plan_00018_voxel_rendering.md) can remove the runtime implementation and proceed with pooling independently. Recover the original Rust filter and tests from Git when work begins.

```powershell
git show 1256e24:crates/bevy_voxel_anim/src/point_cloud.rs
```

```mermaid
flowchart LR
    S[Original XML] --> V[Validate model and particle metadata with rwr_data]
    V --> H[Find same-bone interiors]
    H --> R[Report candidates and savings]
    H -->|Explicit output path| M[Remap retained voxel indices]
    S --> W[Rewrite only voxel definitions and binding references]
    M --> W
    W --> C[Reparse and verify skeleton bytes against original]
    S --> C
    C -->|Verified| O[Publish separate XML]
    O --> A[Inspect in animatrwr or RWR]
```

## Proposed interface

**Available at Checkpoint A** — Run the analysis from the repository root using any model XML path.

```powershell
cargo run --locked -p hollowrwr -- tools/hollowrwr/tests/fixtures/shift.xml --analyse
```

**Future exports** — Only the first command below is supported today.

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

- [x] Inspect representative vanilla and Workshop models alongside [the XML types](../../crates/rwr_data/src/xml.rs) and [binding resolution](../../crates/rwr_data/src/model.rs). Identify metadata, optional attributes, unknown elements and references beyond the standard binding table.
- [x] Create small original fixtures for solid blocks, cavities, adjacent bones, negative coordinates, duplicate assignments, unbound voxels, partial alpha and extra sticks. Include malformed indices and a case where removing a voxel shifts references in several groups.
- [x] Define the safe subset for export. Preserve unbound and ambiguously bound voxels. Treat uncertain or transparent neighbours conservatively when determining coverage. Reject unsupported references that cannot be remapped safely. Document any difference from the historical filter.
- [x] Evaluate an XML event-based rewrite using the workspace's `quick-xml`. The existing deserialisation types describe known fields. Verify preservation of unknown data before selecting a writer.

### Source observations and proposed export boundary

Scanned the 638 game and 184 Workshop XML files in the Stage 5.1 inventory, including the invisible placeholder. All 822 used the standard binding table. No other voxel references were observed. Of 2,062,332 voxel definitions, 1,146 omitted alpha, which defaults to one. All 12,330 particles carried `invMass`, `name` and `bodyAreaHint` alongside the fields exposed by `rwr_data`. Serialising the typed model alone would lose these attributes.

Classify each voxel once, in order. Keep unbound voxels, then voxels assigned to different sticks, then voxels whose parsed alpha differs from one. None supplies cover. Repeated references to the same stick are unambiguous and count as one spatial sample. The historical renderer used the first assignment even for conflicts and did not test opacity. Analysis validates every source reference with `Model::from_xml`.

The [in-memory event test](../../tools/hollowrwr/tests/xml_contract.rs) preserved the [fixture](../../tools/hollowrwr/tests/fixtures/shift.xml) byte for byte, including its declaration, comment, escaped attribute, particle metadata and CDATA. This tests forwarding untouched events. Stage 3 must still verify edited records.

For Stage 3, propose supporting standard tables with known index semantics. Preserve unrelated metadata, comments and particle attributes. Refuse export if an extension could contain unrecognised voxel references, if values cannot be preserved or if the remapped model fails validation. Analysis alone does not certify a file for export.

## Stage 2 — Analyse interior voxels

- [x] Port the same-bone occupancy checks and tests from `1256e24`. Return a keep mask indexed by **original XML voxel index**. Evaluate every point against the unchanged occupancy set so a single pass removes the interior and keeps the outer layer.
- [x] Support the source format's integer coordinates and stick indices independently of the renderer's packed coordinate range, 17-bone limit and the old occupancy bit mask. Check neighbour arithmetic at integer limits. Test widely separated points without allocating a huge grid.
- [x] Implement the read-only report. Compare clean fixtures with the previous implementation and reconcile any differences on installed characters. Include `costume_panda` and `soldier_easter_bunny`, which previously lost 344 and 956 points respectively with Faces.

### Checkpoint A results

Based on `53e8d19`. The [analyser](../../tools/hollowrwr/src/hollow.rs) stores occupied cells by stick and coordinates, widening each coordinate to `i64` before adding offsets. It checks the six faces first and the other 20 cells only for enclosed candidates. Both masks refer to the source order. The [tests](../../tools/hollowrwr/src/hollow/tests.rs) include stick 32 and both `i32` limits.

| Inventory | Files | XML voxels | Eligible | Neighbours removals | Faces removals |
| --- | ---: | ---: | ---: | ---: | ---: |
| Game packages | 638 | 1,323,418 | 1,323,410 | 11,643 | 70,474 |
| Workshop | 184 | 738,914 | 738,914 | 9,816 | 32,009 |
| **Total** | **822** | **2,062,332** | **2,062,324** | **21,459 (1.04%)** | **102,483 (4.97%)** |
| Vanilla subset | 267 | 562,448 | 562,440 | 8,305 | 39,605 |

**Skipped voxels** — Five unbound, two with conflicting bindings (`costume_lizard` index 1354 and `soldier_wickwere` index 246) and the transparent `soldier_invisible` point. The 140 Workshop voxels referenced repeatedly by the same stick remained eligible.

**Comparison** — The [local harness](../../target/hollowrwr/53e8d19/compare.rs) compared original indices against the unchanged renderer filter from `1256e24`, retaining unbound records in the reference mask. [Four clean fixtures](../../target/hollowrwr/53e8d19/fixture-check/fixtures.tsv) matched both methods. The renderer accepted 821 installed models. It rejects the invisible placeholder's Z coordinate of 10,000. The CLI accepts it and keeps its single voxel.

All comparable Neighbours masks matched. Faces matched on 815 of 821 models. The old dense grid skipped six Workshop files because their padded volume exceeded 64 cells per point. The sparse analysis found 153 additional enclosed points. An [independent check](../../target/hollowrwr/53e8d19/check.py) confirmed each count. Unedited XML event forwarding preserved all 822 inputs byte for byte. See the [per-file results](../../target/hollowrwr/53e8d19/comparison.tsv).

| Workshop model | Additional Faces candidates |
| --- | ---: |
| `tyr_hrmgnt01` | 14 |
| `tyr_lycho` | 30 |
| `tyr_spore_mine01` | 24 |
| `tyr_war04_legged` | 31 |
| `tyr_war_melee` | 27 |
| `tyr_war_ranged` | 27 |

**Example report** — `costume_panda.xml` reproduced the historical 344 Faces candidates. The bunny likewise reproduced 956, with 304 Neighbours candidates out of 3,571.

```text
Input: 2914 voxels, 2914 eligible
Skipped voxels: 0 unbound, 0 with conflicting bindings, 0 non-opaque
neighbours: would remove 60 (2.06% of input), 2854 remaining
faces: would remove 344 (11.81% of input), 2570 remaining
Faces can expose gaps or lose detail. No files written.
```

**Verification** — All 12 tests passed with `cargo test -p hollowrwr --locked`. Workspace formatting, locked all-target checks and strict Clippy passed. The normal dependency tree contains no Bevy. CLI tests verify read-only operation, explicit mode selection and errors identifying the file, group and invalid index.

**Recommendation** — Default future exports to Neighbours. Make Faces explicit and retain the visual warning. Use the [proposed export boundary](#source-observations-and-proposed-export-boundary) and reject uncertain extensions before writing. Candidate counts describe spatial coverage. Visual review remains open for Stage 4.

**Checkpoint A** — Review counts, skipped cases, method defaults and example reports before enabling XML output. Agree which inputs can be rewritten safely.

## Stage 2.5 — Extend rwr_data particle metadata

Expose the known RWR particle attributes to model tools and future editors. Keep the original XML as the source for Stage 3 so unfamiliar attributes, comments and numeric formatting survive export too.

- [ ] Inspect the values and omissions of `invMass`, `name` and `bodyAreaHint` in vanilla, Workshop and minimal models. Confirm suitable Rust types and document how missing, empty and malformed values are handled.
- [ ] Add optional `inv_mass`, `name` and `body_area_hint` fields to [ParticleXml](../../crates/rwr_data/src/xml.rs) using the original XML attribute names. Preserve absent values without inventing defaults. Verify [Model::particles](../../crates/rwr_data/src/model.rs) retains the metadata through both validation paths.
- [ ] Update callers that construct `ParticleXml` directly and document the public API change. Preserve particle order, ID resolution, directed stick endpoints and existing Bevy animation behaviour.
- [ ] Test fully populated particles, mixed and missing attributes, explicit zero values, escaped names and unfamiliar metadata. Use the [mixed fixture](../../tools/hollowrwr/tests/fixtures/shift.xml) to check that attributes remain attached to the correct particle after validation.
- [ ] Run the `rwr_data` and `hollowrwr` tests, workspace checks and strict Clippy. Compare parsed metadata against the original attributes across the [Checkpoint A inventory](#checkpoint-a-results) and confirm both analysis masks remain unchanged.

**Acceptance** — Known attributes are accessible on raw and validated particles. Models omitting them still load. On the same 822 files, all 12,330 particles retain their metadata and the analyser selects the same voxel indices. This stage keeps the CLI read-only.

## Stage 3 — Write a separate optimised model

- [ ] Build one old-to-new index map in original order. Remove selected voxel definitions and every reference to them. Rewrite each retained `skeletonVoxelBindings` index through the map. Preserve group order, constraint indices, repeated references and first-binding precedence.
- [ ] Use `quick-xml` events to identify the affected voxel definitions and binding references. Copy untouched source spans verbatim, including the complete `<skeleton>` element. Refuse export when an extension could contain references that cannot be remapped safely.
- [ ] Keep particle IDs, particle order, stick direction, positions, colour values, opacity and unrelated metadata intact. Test empty groups and models with no removable points. Fail clearly if the result cannot round-trip.
- [ ] Write a temporary sibling file. Reparse with `rwr_data` and compare the complete skeleton, retained voxel sequence and remapped bindings with the expected result. Publish only after validation, without overwriting an existing file. Clean up temporary output on failure.
- [ ] Test invalid XML, invalid references, source aliases, occupied destinations and interrupted writes. Confirm the input remains byte-identical on success and failure.

**Acceptance** — Before publishing, require a byte-for-byte match of the entire source and output `<skeleton>` elements, including particle attributes, stick definitions, ordering and unknown metadata. Verify the parsed metadata and remapped bindings independently. Test both methods on files where voxel removal actually shifts indices.

## Stage 4 — Verify and document

- [ ] Run formatting, locked checks, tests and strict Clippy for the tool. Inspect its dependency tree and confirm it builds without Bevy. Verify the existing viewer and plugin can still build independently.
- [ ] Load originals and exported copies from separate scratch packages. Use [Photographrwr](../skills/photographrwr/SKILL.md) with identical camera settings and animation times. Compare front, side, oblique and close-up views at joint bends. Record lost details or exposed gaps for each method.
- [ ] Check output in RWR where possible. Record renderer-specific limits and any unverified compatibility. Document the CLI, safe output behaviour, examples and the importance of retaining the editable original.

**Checkpoint B** — Review the XML comparisons and visual examples. Decide whether the tool is ready to distribute. Keep batch export, additional shell thicknesses and other optimisation methods for later.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| Scope | `1256e24` · Historical filter and tests | Separate offline Rust CLI. Preserve original source files and keep hollowing out of the runtime. |
| A · Analysis | `53e8d19` plus working tree · 822 files, 821 renderer comparisons, four clean fixtures | Awaiting review of skipped cases, Neighbours default and export boundary. XML output remains disabled. |
| 2.5 · Metadata decision | Checkpoint A inventory · 12,330 particles | User approved both typed particle metadata in `rwr_data` and event-based XML preservation in `hollowrwr`. Extend the reader before implementing exports. |
| B · Export | | |
