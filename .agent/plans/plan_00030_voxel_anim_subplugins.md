# animatrwr — Separate voxel playback from billboard rendering

**Status** — Plan approved · Stage 1 next · Design baseline `d54d72d` · Bevy 0.20.1

Keep [`VoxelAnimPlugin`](../../crates/bevy_voxel_anim/src/lib.rs) as the one-line setup for the viewer, LAB BENCH, Photographrwr and existing Bevy hosts. Let a simulation or animation tool load a character, advance clips and receive `AnimationFinished` without preparing any billboard data.

The [standalone playback example](../../crates/bevy_voxel_anim/examples/playback.rs) is the first consumer. It prints an arm's position but currently installs `MeshPlugin` and registers `ShaderBuffer`. Use the same input and compare the tip trajectory before and after the split.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Trace the current lifecycle](#stage-1--trace-the-current-lifecycle) | Next · A |
| 2 | [Centralise scheduling and registration](#stage-2--centralise-scheduling-and-registration) | Pending |
| 3 | [Organise renderer modules and tests](#stage-3--organise-renderer-modules-and-tests) | Pending |
| 4 | [Separate playback and render preparation](#stage-4--separate-playback-and-render-preparation) | Pending · B |
| 5 | [Offer standalone playback](#stage-5--offer-standalone-playback) | Pending · C |
| 6 | [Separate submission and device setup](#stage-6--separate-submission-and-device-setup) | Pending |
| 7 | [Review features and public APIs](#stage-7--review-features-and-public-apis) | Decision · D |
| 8 | [Verify and document the result](#stage-8--verify-and-document-the-result) | Pending · E |

Record evidence and pause at the lettered checkpoints. Keep mechanical moves separate from behaviour changes. Judge success by simpler hosts, clearer ownership and preserved behaviour. No frame-rate improvement is assumed.

## Proposed boundaries

| Owner | Responsibilities |
| --- | --- |
| Public `VoxelAnimPlugin` | Install playback and rendering together. Preserve existing configuration, imports and spawn helpers. |
| Public `VoxelPlaybackPlugin` | Reuse or install `RwrAssetPlugin` once. Own the schedule contract, asset resolution, player state, transitions, pose evaluation, rotation settings and completion messages. |
| Private `VoxelRenderPlugin` | Prepare geometry, pose slots, render children, appearance, bounds and snapshots. Register embedded shaders and render-world systems. |
| Private registration functions | Organise individual systems and resources within each plugin. Keep caches, uploads, bounds and draw commands internal. |

```mermaid
flowchart LR
    Full[VoxelAnimPlugin] --> Play[VoxelPlaybackPlugin]
    Full --> Render[Private VoxelRenderPlugin]
    Tool[Playback-only host] --> Play
    Play --> Root[Character root and SkeletonData]
    Root --> Consumer[Pose and completion consumers]
    Root --> Upload[Pose upload and animated bounds]
    Render --> Upload
    Render --> Child[Billboard child and shared geometry]
    Child --> Draw[Render world]
    Upload --> Draw
```

Use the full plugin for windowless PNG capture. A headless renderer still needs a GPU. Select playback-only mode explicitly because existing tests also prepare render data without a `RenderApp`. Keep [`PoseSampler`](../../crates/bevy_voxel_anim/src/animation.rs) available for direct sampling without ECS playback.

**Alternatives.** Private helpers alone simplify registration but leave the example coupled to renderer resources. A public `PluginGroup` would let hosts disable or reorder individual plugins, adding combinations we would need to support. Start with two supported entry points. Revisit a group if a real host needs finer control.

**Related work.** Keep the existing vertex, compute and multi-draw paths working during this refactor. [Plan 18](plan_00018_voxel_rendering.md#stage-6d--cpu-built-multi-draw-indirect) owns the performance comparison. Use these boundaries before implementing [Plan 27](plan_00027_point_cloud_render_strategies.md), which owns runtime strategy selection and possible renderer extraction. [Plan 25](plan_00025_compute_rasterisation.md) owns compute rasterisation. Leave those experiments out of this change.

## Stage 1 — Trace the current lifecycle

- [ ] Record the revision, host setups and feature flags. Compare the [viewer](../../src/main.rs), [Photographrwr](../../src/plugins/photographrwr/runtime.rs), standalone example and [playback tests](../../crates/bevy_voxel_anim/tests/playback.rs). Distinguish a render device, a render sub-app and main-world render assets.
- [ ] Trace one [pending character](../../crates/bevy_voxel_anim/src/spawn.rs) through asset resolution, validation, allocations, deferred commands, animation, upload, bounds, extraction and its first eligible draw. Include failure, despawn and cache invalidation.
- [ ] Map systems, schedules, resources and public consumers to their current and proposed owners. Note which components identify a ready character, when observers can run and how frozen snapshots outlive a live character.
- [ ] Run the default plugin tests and playback example below. Keep the original trajectory and logs under `target/voxel-anim-refactor/<revision>/`. Summarise results here. Make no implementation changes.

```powershell
cargo test --locked -p bevy_voxel_anim
cargo run --locked -p bevy_voxel_anim --example playback
```

**Checkpoint A** — Review the inventory, the smallest useful split and the baseline. Agree on readiness, validation and failure semantics before moving code.

## Stage 2 — Centralise scheduling and registration

- [ ] Give one module ownership of schedule configuration. Preserve public import paths, set names and the host's ability to configure resources before plugin installation.
- [ ] Preserve `Controls → Spawn → Animate → UploadMaterials → DebugDraw` and nested `Configure → Geometry → Prepare`. Keep startup hooks and deferred command visibility in the same update.
- [ ] Keep animated bounds after transform propagation and before visibility checks. Test same-frame spawn and pose observation, including when the asset plugin was installed first.

## Stage 3 — Organise renderer modules and tests

- [ ] Separate extraction, pipeline specialisation, queueing and drawing in [render.rs](../../crates/bevy_voxel_anim/src/render.rs) where each has a clear owner. Preserve shader paths, bindings, packed layouts and render schedules.
- [ ] Move large inline tests, starting with [character storage](../../crates/bevy_voxel_anim/src/render/characters.rs), into sibling test modules. Retain private access and coverage. Avoid widening visibility solely to move files.
- [ ] Compile all three feature configurations and run affected tests. Keep the current [render architecture](../../crates/bevy_voxel_anim/docs/render-architecture.md) accurate as files move.

## Stage 4 — Separate playback and render preparation

- [ ] Extract shared asset resolution and playback preparation. Keep pending handles retryable and terminal errors typed. Distinguish invalid playback inputs from invalid voxel bindings and renderer capacity failures.
- [ ] Isolate geometry lookup, pose allocation, bounds and render child creation. Prepare all required data before publishing a ready root. Keep the existing rendered path as the default.
- [ ] Exercise either asset arriving first, missing clips, invalid models and allocation failure. Check stable entity IDs, retained host components, one failure report, no orphan children or leaked pose slots, and no extra frame of latency.

**Checkpoint B** — Verify the full plugin's existing behaviour before adding another public entry point.

## Stage 5 — Offer standalone playback

- [ ] Introduce the two plugins behind the existing facade. Document supported combinations and prevent duplicate loaders, systems, messages or resource initialisation. Keep `LoopMode` optional.
- [ ] Convert the example to `MinimalPlugins`, `AssetPlugin` and `VoxelPlaybackPlugin`. Verify it needs no mesh plugin, shader buffers, geometry cache, pose table, render child or render device.
- [ ] Compare the baseline trajectory and matching full-plugin poses. Test pause, reverse, looping, cross-fades, one-shot completion and despawn. Ensure the full plugin still supports renderer-free test worlds with explicitly registered render assets.

**Checkpoint C** — Review both host setups and compare the same character's poses and completion messages. Confirm the viewer and Photographrwr still use the full plugin.

## Stage 6 — Separate submission and device setup

- [ ] Separate [indirect draw grouping](../../crates/bevy_voxel_anim/src/render/skinning/dispatch/groups.rs) from compute dispatch. Preserve the current feature dependency, direct fallback, per-view eligibility and capture acknowledgements.
- [ ] Consolidate device limit handling currently split between [cache invalidation](../../crates/bevy_voxel_anim/src/cache.rs) and spawn preparation. Configure point and pose limits before allocation. Exercise absent and recreated devices.
- [ ] Verify pose-slot reuse, geometry eviction, shared point lifetimes and frozen captures. Keep the shared index buffer and character table under one render-world owner each.

## Stage 7 — Review features and public APIs

- [ ] Compare runtime-only separation with an optional rendering Cargo feature. Inspect standalone dependency trees outside workspace feature unification. Document what a playback-only build would save and cost.
- [ ] Audit low-level draw, buffer and diagnostic exports and the legacy `UploadMaterials` set name. Identify downstream callers, compatibility options and migration costs.
- [ ] Decide whether further changes justify their maintenance cost. Preserve defaults and existing public APIs unless a separate migration is approved.

**Checkpoint D** — Agree on compile-time features, API scope and versioning. Keeping the current dependency graph is a valid outcome.

## Stage 8 — Verify and document the result

- [ ] Run the [workspace checks](../../AGENTS.md#verification), the Stage 1 commands and the feature checks below. Record ignored tests separately and run relevant GPU fixtures on supported hardware.
- [ ] Follow the [Photographrwr skill](../skills/photographrwr/SKILL.md) for matched captures and the [LAB BENCH skill](../skills/benchmark-lab-bench/SKILL.md) for a Quick regression check. Check draw counts, culling, skeleton overlays, outlines and frozen F12 captures.
- [ ] Ask the user to verify interactive playback, package changes and grid transitions with `cargo dev`. Document the supported plugin setups in the [README](../../README.md#plugin-setup), crate docs and example.

```powershell
cargo test --locked -p bevy_voxel_anim --features experimental-compute-skinning
cargo test --locked -p bevy_voxel_anim --features experimental-multi-draw
cargo doc --locked -p bevy_voxel_anim --no-deps
```

**Checkpoint E** — Review parity, remaining limitations and follow-up work for Plan 27. Ask before archiving.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Lifecycle and baseline | | |
| B · Character preparation | | |
| C · Standalone playback | | |
| D · Features and API | | |
| E · Final verification | | |
