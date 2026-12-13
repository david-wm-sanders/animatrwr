# Depth-aware character outlines

**Status** — Planned for Bevy 0.20.1

The outline camera draws first. The main camera preserves its colour but clears depth, so a distant character can paint over a nearer character's outline. Use a character-ID texture and scene depth to preserve each silhouette without outlining limbs against their own torso.

## Progress

Complete and commit each phase independently. Check off tasks as they pass and update the phase status after verifying its acceptance criteria.

| Phase | Deliverable | Status |
| --- | --- | --- |
| 1 | Regression scenes and baseline | Pending |
| 2 | Character identification and ID buffer | Pending |
| 3 | Depth-aware outlines | Pending |
| 4 | Single-camera integration | Pending |
| 5 | Correctness and performance verification | Pending |

## Phase 1 — Establish a rendering regression test

- [ ] Create a reproducible scene with two characters at different depths. Record models, transforms, camera, viewport, clip and paused sample time.
- [ ] Capture the original renderer with partial occlusion, intersecting silhouettes and an arm crossing its own torso.
- [ ] Capture a single-character reference using the same pose and camera.
- [ ] Run both release benchmarks from Phase 5 and fill in the baseline columns. Record the revision and reproduction instructions.

**Acceptance** — The references reproduce the missing foreground edge and show the intended single-character silhouette. The existing renderer remains unchanged.

Suggested commit — `Establish visual regression scenes and baseline for character outlines`

## Phase 2 — Implement character identification

### 2.1 — Character IDs

- [ ] Introduce a dedicated rendering module under [voxel_anim](../src/plugins/voxel_anim/).
- [ ] Assign each live character a unique nonzero `u32` ID shared by both materials. Reserve zero for the background.
- [ ] Replace the uniform padding field in Rust and WESL with the ID. Test spawning, despawning and safe ID reuse, including multiple characters sharing one model.

### 2.2 — Per-camera resources

- [ ] Allocate an `R32Uint` texture and matching private depth attachment per view.
- [ ] Match the camera's target dimensions, viewport and sample count. Verify format support on the adapter before enabling multisampling.
- [ ] Recreate attachments when settings change. Clear IDs to zero and depth to the reverse-Z far value each frame.

### 2.3 — Character-ID pass

- [ ] Register a render stage that draws normal-sized skinned billboards and records the nearest character ID per sample.
- [ ] Reuse existing storage buffers, explicit model-local point indices, skinning, cached geometry and visibility results.
- [ ] Add a temporary false-colour view to inspect the ID buffer alongside the working renderer.

**Acceptance** — All 267 LAB BENCH characters have distinct IDs. Visible silhouettes track animated geometry during camera movement and resizing without GPU validation errors. The original outline path remains available.

Suggested commit — `Add a depth-tested character identification render pass`

## Phase 3 — Implement depth-aware outlines

| Stage | Output | Purpose |
| --- | --- | --- |
| Character ID | Integer texture and private depth | Identify the nearest character at each sample |
| Main | Scene colour and depth | Draw normal coloured voxels |
| Outline | Scene colour and shared scene depth | Draw expanded billboards around visible silhouettes |

### 3.1 — Outline shader

- [ ] Bind the ID texture and load the ID at the fragment's pixel and sample, accounting for the viewport origin.
- [ ] Discard fragments where the visible character ID matches the outline's owner. Preserve sample coverage at multisampled edges.
- [ ] Preserve outline colour, world-space thickness and embedded WESL distribution.

### 3.2 — Depth integration

- [ ] Draw outlines after opaque geometry and before transparent overlays using the main scene depth attachment.
- [ ] Apply Bevy's reverse-Z depth test and write accepted outline depths without artificial offsets.
- [ ] Keep the original path selectable for side-by-side regression captures until the replacement passes the following checks.

| Situation | Expected result |
| --- | --- |
| Outline against empty background | Visible |
| Foreground outline against background character | Visible |
| Background outline against foreground character | Hidden |
| Arm crossing its own torso | No internal outline |
| Two overlapping outlines | Nearest outline wins |

**Acceptance** — Reproduce every Phase 1 scene with the new renderer. Verify all five cases and confirm no internal voxel edges appear before proceeding.

Suggested commit — `Render depth-aware character silhouettes using the character ID buffer`

## Phase 4 — Simplify the camera architecture

- [ ] Remove `OutlineCamera`, projection synchronisation, obsolete camera ordering and outline layer routing.
- [ ] Use one scene camera for orbit and free-camera operation. Restore normal colour clearing.
- [ ] Keep skeleton gizmos, HUD and search above the scene. Preserve bone colouring, skinning bypass and independent outline settings.
- [ ] Remove the legacy rendering path and temporary ID visualisation after Phase 3 passes.
- [ ] Update camera tests, plugin Rustdoc and [README examples](../README.md) for a single camera.

**Acceptance** — The public character spawning API remains unchanged. Applications using `VoxelAnimPlugin` need only one scene camera for outlines. Repeated LAB BENCH toggles preserve rendering, controls and UI.

Suggested commit — `Simplify voxel rendering to a single scene camera`

## Phase 5 — Verify correctness and performance

### 5.1 — Visual regression checks

- [ ] Compare Phase 1 captures. Verify continuous foreground outlines and unchanged single-character silhouettes.
- [ ] Test all 267 characters together for ID collisions.
- [ ] Check animation, cross-fades, bind poses, bone colours and skeleton gizmos.
- [ ] Resize the window, switch camera modes and toggle LAB BENCH repeatedly.
- [ ] Move characters across every frustum edge and check for premature culling.

### 5.2 — Performance benchmarks

Run these commands in Phases 1 and 5 with identical hardware, release settings, window size, VSync, model count, clip and camera positions.

```powershell
cargo run --release -- --benchmark
cargo run --release -- --benchmark --partial-grid
```

Record timings in milliseconds. For entry and exit use the benchmark's five-frame totals. Calculate percentage changes against the corresponding baseline.

| View | Scenario | Baseline median | New median | Median change | Baseline p95 | New p95 | p95 change |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Full | Playing | | | | | | |
| Full | Paused | | | | | | |
| Full | Entry | | | | | | |
| Full | Exit | | | | | | |
| Partial | Playing | | | | | | |
| Partial | Paused | | | | | | |
| Partial | Entry | | | | | | |
| Partial | Exit | | | | | | |

- [ ] Record revisions, conditions and results in the [performance backlog](planning_backlog.md).
- [ ] Investigate regressions exceeding 10% before accepting the additional pass.
- [ ] Inspect GPU resource allocations across repeated grid toggles and confirm unchanged materials still receive zero writes while paused.

### 5.3 — Automated checks and packaging

```powershell
cargo test
cargo test --lib installed_catalog_and_grid -- --ignored --nocapture
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

- [ ] Run tests, installed catalogue checks, Clippy and formatting checks.
- [ ] Verify the standalone release executable with no external assets directory and the embedded fallback active.

**Acceptance** — All regression checks pass without rendering validation errors. Performance changes are documented and the standalone executable remains portable.

Suggested commit — `Validate depth-aware outlines and document rendering performance`

## Design constraints

- Preserve billboard appearance, world-space outline thickness and independent character animations and transforms.
- Retain animated frustum culling, cached geometry, explicit model-local voxel indices and unchanged material upload optimisations.
- Embed all shaders for standalone distribution.
- Avoid CPU readback during normal rendering, per-character render textures and arbitrary character-count limits.
- Keep the original renderer available until the replacement passes visual regression checks.

## Implementation notes

Record discoveries, Bevy limitations and deviations from the plan as work progresses.

| Phase | Finding or decision | Resolution |
| --- | --- | --- |
| | | |
