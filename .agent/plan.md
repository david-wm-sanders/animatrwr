## Codebase Review

The crate targets Bevy 0.20.1 and uses WESL for its custom billboard shader. Phase 1 correctness and robustness work is complete. Phase 2 adds a reusable `VoxelAnimPlugin`, per-character asset handles and pending spawn helper, cross-fades, clip completion messages, and keyboard controls.

### Remaining Findings

1. **Rendering and GPU/CPU overhead** ([systems.rs](../src/systems.rs), [skinned_billboard.wesl](../assets/shaders/skinned_billboard.wesl))
   - Each voxel now has one packed storage-buffer point record; the mesh keeps four dummy corner positions and six indices to drive Bevy's standard mesh draw.
   - `NoFrustumCulling` is applied unconditionally; a conservative model bound could allow culling.

2. **Tooling**
   - Automated tests have not been added. `bevy_gizmos` is enabled for stick visualization; `zstd_rust` is required alongside Bevy's tonemapping LUT feature.

## Enhancement Plan

### Phase 1 — Correctness and Robustness — Complete

- [x] Propagate parsing errors to asset loaders; validate particle, voxel, and bone references and warn about unsupported bones and unbound voxels.
- [x] Define `MAX_BONES` once in `components.rs` and keep the WESL limit aligned.
- [x] Parse clip speed (default `1.0`) and apply it with `AnimationPlayer.speed`.
- [x] Sort keyframes on load and use `partition_point` for sampling.
- [x] Evaluate paused poses; support reverse looping with `rem_euclid` and clamp non-looping playback.
- [x] Use one bone pose update helper for sampled/interpolated positions.
- [x] Remove the outline shader's `depth_push`.

The initial review mentioned malformed `--` sequences in XML comments. Inspection found no such comment bodies in `soldier.animations`, so no asset workaround was needed.

### Phase 2 — Architecture and Ergonomics — Complete

- [x] Extract asset registration, the material plugin, and animation/render systems into `VoxelAnimPlugin`, ordered as Controls → Spawn → Animate → UploadMaterials → DebugDraw.
- [x] Replace `GlobalAnimationAsset` and the single-model library with per-character model and animation asset handles.
- [x] Add the public `spawn_voxel_character` pending spawn helper, supporting multiple models, animation assets, clips, and transforms without `Local<bool>` polling.
- [x] Add clip switching with optional cross-fades and an `AnimationFinished` message for non-looping playback completion.
- [x] Add viewer controls: N / P or left / right arrow to change clips, Space to pause or resume, comma / period to step by 1/30 second, and G to toggle stick gizmos.
- [x] Enable `bevy_gizmos` for the stick skeleton visualization.

### Phase 3 — Visual Quality, Performance, and Tests — In Progress

1. **Stabilize bone frames — Complete**
   - Select a strong non-collinear reference from nearby sticks (up to two connections away) and build full orthonormal rest and animated frames.
   - Use a deterministic fallback for isolated sticks and degenerate or antiparallel poses.

2. **Reduce skinning and mesh overhead**
   - [x] Compute skin matrices once per skeleton and upload them to the main and outline materials.
   - [x] Store each voxel once in a packed storage buffer and use vertex pulling to build billboard corners in the shader.
   - [ ] Replace `NoFrustumCulling` with a conservative bound derived from model bounds and skeleton extent.

3. **Add automated tests**
   - Parsing: valid and malformed XML, stick mapping, index validation, clip speed, and keyframe sorting.
   - Animation: looping and non-looping boundaries, reverse playback, paused pose evaluation, and bone matrix results.
