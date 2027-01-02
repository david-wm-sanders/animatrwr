# animatrwr — Separate voxel playback from billboard rendering

**Status** — Complete · Checkpoint E signed off · Bevy 0.20.1

Keep [`VoxelAnimPlugin`](../../../crates/bevy_voxel_anim/src/lib.rs) as the one-line setup for the viewer, LAB BENCH, Photographrwr and existing Bevy hosts. Let a simulation or animation tool load a character, advance clips and receive `AnimationFinished` without preparing any billboard data.

The [standalone playback example](../../../crates/bevy_voxel_anim/examples/playback.rs) is the first consumer. Compare its arm trajectory with the Stage 1 baseline, which installed `MeshPlugin` and registered `ShaderBuffer`.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Trace the current lifecycle](#stage-1--trace-the-current-lifecycle) | Complete · A reviewed |
| 2 | [Centralise scheduling and registration](#stage-2--centralise-scheduling-and-registration) | Complete |
| 3 | [Organise renderer modules and tests](#stage-3--organise-renderer-modules-and-tests) | Complete |
| 4 | [Separate playback and render preparation](#stage-4--separate-playback-and-render-preparation) | Complete · B reviewed |
| 5 | [Offer standalone playback](#stage-5--offer-standalone-playback) | Complete · C reviewed |
| 6 | [Separate submission and device setup](#stage-6--separate-submission-and-device-setup) | Complete |
| 7 | [Review features and public APIs](#stage-7--review-features-and-public-apis) | Complete · D reviewed |
| 8 | [Verify and document the result](#stage-8--verify-and-document-the-result) | Complete · [E reviewed](#stage-8-results--dc9ea22) |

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

Use the full plugin for windowless PNG capture. A headless renderer still needs a GPU. Select playback-only mode explicitly because existing tests also prepare render data without a `RenderApp`. Keep [`PoseSampler`](../../../crates/bevy_voxel_anim/src/animation.rs) available for direct sampling without ECS playback.

**Alternatives.** Private helpers alone simplify registration but leave the example coupled to renderer resources. A public `PluginGroup` would let hosts disable or reorder individual plugins, adding combinations we would need to support. Start with two supported entry points. Revisit a group if a real host needs finer control.

**Related work.** Keep the existing vertex, compute and multi-draw paths working during this refactor. [Plan 18](plan_00018_voxel_rendering.md#stage-6d--cpu-built-multi-draw-indirect) owns the performance comparison. Use these boundaries before implementing [Plan 27](../plan_00027_point_cloud_render_strategies.md), which owns runtime strategy selection and possible renderer extraction. [Plan 25](plan_00025_compute_rasterisation.md) owns compute rasterisation. Leave those experiments out of this change.

## Stage 1 — Trace the current lifecycle

- [x] Record the revision, host setups and feature flags. Compare the [viewer](../../../src/main.rs), [Photographrwr](../../../src/plugins/photographrwr/runtime.rs), standalone example and [playback tests](../../../crates/bevy_voxel_anim/tests/playback.rs). Distinguish a render device, a render sub-app and main-world render assets.
- [x] Trace one [pending character](../../../crates/bevy_voxel_anim/src/spawn.rs) through asset resolution, validation, allocations, deferred commands, animation, upload, bounds, extraction and its first eligible draw. Include failure, despawn and cache invalidation.
- [x] Map systems, schedules, resources and public consumers to their current and proposed owners. Note which components identify a ready character, when observers can run and how frozen snapshots outlive a live character.
- [x] Run the default plugin tests and playback example below. Keep the original trajectory and logs under `target/voxel-anim-refactor/<revision>/`. Summarise results here. Make no implementation changes.

```powershell
cargo test --locked -p bevy_voxel_anim
cargo run --locked -p bevy_voxel_anim --example playback
```

**Checkpoint A** — Review the inventory, the smallest useful split and the baseline. Agree on readiness, validation and failure semantics before moving code.

### Stage 1 findings · `6ec401d`

**Hosts and dependencies** — `bevy_voxel_anim 0.3.0` builds against Bevy 0.20.1 with asset, render, core pipeline and PBR support. No optional crate features were enabled for this baseline. [Compute skinning](../../../crates/bevy_voxel_anim/Cargo.toml) is opt-in. `experimental-multi-draw` enables `experimental-compute-skinning` and retains direct fallback.

| Host today | Main world | Render world and device |
| --- | --- | --- |
| Viewer and LAB BENCH | `DefaultPlugins`, `VoxelAnimPlugin`, `ViewerPlugin`. The host supplies rotation settings and initialises optional `LoopMode`. | Windowed. Both views use the same renderer. |
| Photographrwr | `DefaultPlugins` without Winit or a primary window, schedule runner and the full plugin. | Required for offscreen images. Checks the evaluated pose and draw before capture. |
| Playback example | `MinimalPlugins`, transform and asset plugins, `MeshPlugin`, explicit `ShaderBuffer` asset registration and the full plugin. | Neither present. Prints particle 2 without drawing. |
| Playback integration tests | Similar minimal setup without transform propagation in `core_app`. Tests can preinstall `RwrAssetPlugin`. | Neither present. Tests inspect geometry, slots and frozen draws in the main world. |

[`render::register`](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) returns early without `RenderApp`. The full plugin still embeds shaders and installs main-world preparation and upload systems. `RenderDevice` is optional there, but `Assets<ShaderBuffer>` is a required system parameter. Dropping render registration alone would still allocate point records and pose rows. The examples install `MeshPlugin` today. Test whether it can be omitted rather than assuming it is required.

**One character from request to draw** — Trace the [example arm](../../../crates/bevy_voxel_anim/examples/assets/arm.model) through the common path. The final two steps describe the graphical host by source inspection. The example stops before render extraction.

1. [Spawning](../../../crates/bevy_voxel_anim/src/spawn.rs) reserves an entity and queues `PendingVoxelCharacter`. A missing handle with no reported failure stays pending. A known load failure, empty point set or unknown clip can fail while the other asset is pending. Failure removes pending state and attaches `VoxelSpawnFailed` to the same entity once.
2. On a cache miss, [geometry preparation](../../../crates/bevy_voxel_anim/src/cache.rs) validates bindings, leases 29 packed points (232 bytes) for the arm and builds bounds for two bones. A [pose slot](../../../crates/bevy_voxel_anim/src/poses.rs) is reserved next. A failed slot reservation can leave reusable model geometry cached. It publishes neither a player nor a child.
3. Deferred commands attach player, transition, model and animation handles, default skeleton, transform, visibility, bounds, count and slot to the root. One child receives the draw, buffer handles, appearance, skeleton link and a `MeshTag` selecting the root's row. Ordered sets make the result observable before animation in the same update.
4. [Animation](../../../crates/bevy_voxel_anim/src/animation.rs) advances the clock, blends particle positions, then applies bone rotation and inverse bind transforms. The upload system copies changed matrices into the live row, using identity in bypass mode. After transform propagation, [bounds](../../../crates/bevy_voxel_anim/src/bounds.rs) include both billboard widths before visibility checks.
5. Extraction validates the draw and pose row, retains the point allocation and requests one character row across views. Visible draws enter each camera's `Opaque3d` phase. Point pages, the shared index buffer, character data and bindings must be ready for submission.
6. The default path skins in the vertex shader. A visible 29-point arm would use 174 indices and two instances for surface and outline. Missing resources can skip a draw without failing the spawn. Capture acknowledgement is separate from main-world readiness.

**Lifetime** — Modified, removed and unused model events evict cached geometry for subsequent spawns. Existing draws retain their point leases. Despawning the root removes its linked child and returns the pose slot through its discard hook. The last slot releases the live table's buffer handle. A [snapshot](../../../crates/bevy_voxel_anim/src/snapshot.rs) retains the point allocation, copies the pose and appearance, and spawns an independent draw with its own one-row buffer. It survives live slot reuse and cache eviction.

### System ownership and observation points

The [current entry point](../../../crates/bevy_voxel_anim/src/lib.rs) configures both ordered chains. Give playback ownership of that single scheduling contract in both modes, including empty extension sets. Use explicit ordering wherever the host relies on deferred commands becoming visible.

| Schedule or set | Current system, state and consumers | Proposed owner |
| --- | --- | --- |
| Plugin build | Reuse [`RwrAssetPlugin`](../../../crates/bevy_rwr_assets/src/lib.rs) if present. Initialise `RotationSettings` without overwriting the host's value and register `AnimationFinished` once. | Playback |
| `Update` · Controls and Spawn/Configure | Viewer input and [catalogue switching](../../../src/plugins/viewer/catalog.rs) queue characters. Photographrwr schedules loading before Spawn. | Host, ordered by playback |
| Spawn/Geometry | `invalidate_geometry` consumes model events and configures point pool limits. | Renderer |
| Spawn/Prepare | `prepare_pending_characters` resolves both handles, configures the pose limit, prepares the root and creates one child. | Playback owns shared resolution and root data. Renderer owns `VoxelGeometryCache`, `PoseTable`, shader buffers and the child. |
| Animate | `animate_skeletons` reads time, assets and optional loop override. Its local sampler updates `SkeletonData`, `AnimationPlayer` and `ClipTransition`. Read completion messages and the evaluated pose after this set. | Playback |
| UploadMaterials and DebugDraw | `poses::upload` and `update_bone_colors` apply `VoxelRenderSettings` and per-child overrides. [Stick overlays](../../../src/plugins/viewer/debug.rs) follow. | Renderer for uploads, host for overlays |
| `PostUpdate` and `Last` | Update bounds between transform propagation and visibility. Photographrwr checks the character after propagation. [F12](../../../src/plugins/viewer/photo.rs) snapshots the final camera and appearance in `Last`. | Renderer for bounds and snapshot access, host for capture |
| `ExtractSchedule`, `RenderStartup`, `Render` and render graph | Extract draws and point leases, specialise pipelines, queue visible entities and prepare pages, indices, character rows and bindings. Optional [compute dispatch](../../../crates/bevy_animated_pointclouds/src/render/skinning.rs) follows row and binding preparation. Multi-draw groups are built at graph start. | Renderer |

**Readiness** — A prepared root has a player, asset references and initially empty `SkeletonData`. The [viewer startup hooks](../../../src/plugins/viewer/catalog/startup.rs) can hold a pose after Prepare and resume after Animate, before UploadMaterials. Empty clips currently skip evaluation. A sampled frame with the wrong particle count logs once and leaves the previous pose untouched. Neither case currently produces a spawn failure. Photographrwr checks for nonempty particles, matching draw data and valid framing before waiting for GPU acknowledgement.

### Baseline and Checkpoint A proposal

Both commands above passed with Rust and Cargo 1.97.1. Raw stdout, stderr, revision and toolchain logs are in `target/voxel-anim-refactor/6ec401d/`. The default suite passed 46 unit, 12 integration and two documentation tests. Eight GPU tests were ignored. No viewer, timed benchmark or GPU capture was run.

The [swing clip](../../../crates/bevy_voxel_anim/examples/assets/arm.animations) produced 20 samples at 100 ms intervals from 0.0 through 1.9 s. The tip went from (0, 4, 0) through (1, 3, 0) to (2, 2, 0) at 1.0 s and back towards (0, 4, 0). The largest per-axis difference from linear interpolation at the printed times was below 0.000001 model units. Three additional executions of the built example reproduced `playback.stdout` byte for byte. Compare by clip time if asynchronous loading shifts the first sample on another host.

**Recommended decisions for review**

1. **One preparation system per host.** Select a playback-only or rendered system at registration. Share resolution, root construction and failure handling as private functions. Only the rendered system requests render resources. Preserve full-plugin behaviour in tests without a render sub-app.
2. **One success or failure per request.** Keep the root pending until the selected path can publish all required components together. Preserve the original entity and host components on failure. Keep asset and clip checks shared. Enforce nonempty voxel geometry, binding checks and allocation limits only when rendering. An existing asset loader may still reject invalid XML.
3. **Keep timing and validation changes separate.** Preserve the current observation points and completion semantics. Defer stricter rejection of empty or mismatched clips to a separate decision. Add tests around those cases before changing how hosts observe them.

## Stage 2 — Centralise scheduling and registration

- [x] Give one module ownership of schedule configuration. Preserve public import paths, set names and the host's ability to configure resources before plugin installation.
- [x] Preserve `Controls → Spawn → Animate → UploadMaterials → DebugDraw` and nested `Configure → Geometry → Prepare`. Keep startup hooks and deferred command visibility in the same update.
- [x] Keep animated bounds after transform propagation and before visibility checks. Test same-frame spawn and pose observation, including when the asset plugin was installed first.

### Stage 2 results · based on `baccfc8`

The private [schedule module](../../../crates/bevy_voxel_anim/src/schedule.rs) owns both set chains, main-world system placement and bounds ordering. The [plugin entry point](../../../crates/bevy_voxel_anim/src/lib.rs) re-exports both sets and retains resource initialisation, loader reuse, embedded shader paths and render registration.

The new [playback integration test](../../../crates/bevy_voxel_anim/tests/playback.rs) passed before and after the move. It preinstalls the asset plugin and host settings, queues an arm during Configure, holds it at 0.5 s between Prepare and Animate, then checks the tip and colour mode during DebugDraw and billboard coverage during CheckVisibility, all in one update.

- The Stage 1 commands passed with 61 tests, eight ignored GPU tests and all 20 trajectory samples byte-identical to the baseline. Logs are under `target/voxel-anim-refactor/baccfc8-stage2/`.
- `cargo fmt --all --check`, `cargo doc --locked -p bevy_voxel_anim --no-deps` and `cargo clippy --locked -p bevy_voxel_anim --all-targets -- -D warnings` passed.
- `cargo test --locked -p animatrwr --lib` with the `configure_set_spawns` and `viewer::tests::startup` filters passed five tests. Ran `installed_panda_matches_photographrwr_shot` separately with `-- --ignored --test-threads=1`. The paused viewer and headless renderer agreed on particle positions and skin matrices at 0.35 s. No interactive viewer run.

## Stage 3 — Organise renderer modules and tests

- [x] Separate extraction, pipeline specialisation, queueing and drawing in [render.rs](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) where each has a clear owner. Preserve shader paths, bindings, packed layouts and render schedules.
- [x] Move large inline tests, starting with [character storage](../../../crates/bevy_animated_pointclouds/src/render/instances.rs), into sibling test modules. Retain private access and coverage. Avoid widening visibility solely to move files.
- [x] Compile all three feature configurations and run affected tests. Keep the current [render architecture](../../../crates/bevy_voxel_anim/docs/render-architecture.md) accurate as files move.

### Stage 3 results · based on `945d676`

[Extraction](../../../crates/bevy_animated_pointclouds/src/render/extract.rs), [pipeline specialisation](../../../crates/bevy_animated_pointclouds/src/render/pipeline.rs), [queueing](../../../crates/bevy_animated_pointclouds/src/render/queue.rs) and [drawing](../../../crates/bevy_animated_pointclouds/src/render/draw.rs) now have private modules. Registration, shared component and row definitions stay in `render.rs`. The shader loader stays there too because `embedded_path!` resolves relative to its source file.

Moved 25 tests into child modules for extraction, character storage, compute scratch space and multi-draw grouping. Their assertions are unchanged. The [render guide](../../../crates/bevy_voxel_anim/docs/render-architecture.md#from-pose-to-pixels) follows the new file layout.

| `cargo test --locked -p bevy_voxel_anim` | Passed, including integration and doc tests | Ignored GPU tests |
| --- | ---: | ---: |
| Default vertex skinning | 61 | 8 |
| `--features experimental-compute-skinning` | 69 | 12 |
| `--features experimental-multi-draw` | 69 | 12 |

- All 12 GPU tests passed separately with `--features experimental-multi-draw --lib -- --ignored --test-threads=1`.
- `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked`, strict plugin Clippy with `--all-targets` in each configuration and `cargo doc --locked -p bevy_voxel_anim --all-features --no-deps` passed.
- On the RTX 5070 Ti with Vulkan, `cargo test --locked -p animatrwr` passed five `--bin animatrwr photographrwr_` and two `--lib f12_preserves_` fixtures, both with `-- --ignored --test-threads=1`. These covered edges, overlays, catalogue failure recovery and frozen capture across model changes. The combined headless run logged the deliberately missing model and repeated Bevy logger setup. No GPU validation errors surfaced.
- Test logs are under `target/voxel-anim-refactor/945d676-stage3/`. Interactive viewer checks and performance measurements remain for Stage 8.

## Stage 4 — Separate playback and render preparation

- [x] Extract shared asset resolution and playback preparation. Keep pending handles retryable and terminal errors typed. Distinguish invalid playback inputs from invalid voxel bindings and renderer capacity failures.
- [x] Isolate geometry lookup, pose allocation, bounds and render child creation. Prepare all required data before publishing a ready root. Keep the existing rendered path as the default.
- [x] Exercise either asset arriving first, missing clips, invalid models and allocation failure. Check stable entity IDs, retained host components, one failure report, no orphan children or leaked pose slots, and no extra frame of latency.

**Checkpoint B** — Verify the full plugin's existing behaviour before adding another public entry point.

### Stage 4 results · based on `be79861`

[Shared spawning](../../../crates/bevy_voxel_anim/src/spawn.rs) resolves handles and clip names, installs playback components on the queued entity and records typed failures. It runs a host-supplied check as soon as the model is available, so an empty model still fails in the rendered path while the animation loads.

The [rendered preparation system](../../../crates/bevy_voxel_anim/src/spawn/rendered.rs) remains the only system in the plugin's Prepare set. It obtains geometry and bounds before reserving a pose slot. Slot allocation is the last fallible step because the release hook only runs after the slot belongs to a root. A failed allocation can leave reusable cached geometry. Each successful request installs the playback and render components together and creates one linked child.

Before moving preparation code, the expanded default suite passed 62 tests with eight GPU tests ignored. The [arrival tests](../../../crates/bevy_voxel_anim/tests/playback.rs) cover both orders, a paused clock, host components, the first evaluated pose and the uploaded matrices. The [three-slot test](../../../crates/bevy_voxel_anim/src/poses.rs) also checks for partial roots and leftover draws after an allocation failure and despawn.

- Repeated the Stage 1 commands. All 62 default tests passed again and all 20 arm samples matched the Stage 1 output byte for byte. Both feature suites passed 70 tests each. The multi-draw build also passed all 12 ignored GPU tests in a separate serial run.
- The viewer's `configure_set_spawns` and `viewer::tests::startup` filters passed five tests. The separate `installed_panda_matches_photographrwr_shot` run confirmed matching particle positions and skin matrices. Both `f12_preserves_` fixtures and all five headless `photographrwr_` fixtures passed, including model changes during capture and recovery after a failed catalogue entry.
- `cargo fmt --all --check`, `cargo check --workspace --all-targets --locked`, plugin docs and strict all-target plugin Clippy with default and all features passed. Logs are under `target/voxel-anim-refactor/be79861-stage4/`. No interactive viewer run.

## Stage 5 — Offer standalone playback

- [x] Introduce the two plugins behind the existing facade. Document supported combinations and prevent duplicate loaders, systems, messages or resource initialisation. Keep `LoopMode` optional.
- [x] Convert the example to `MinimalPlugins`, `AssetPlugin` and `VoxelPlaybackPlugin`. Verify it needs no mesh plugin, shader buffers, geometry cache, pose table, render child or render device.
- [x] Compare the baseline trajectory and matching full-plugin poses. Test pause, reverse, looping, cross-fades, one-shot completion and despawn. Ensure the full plugin still supports renderer-free test worlds with explicitly registered render assets.

**Checkpoint C** — Review both host setups and compare the same character's poses and completion messages. Confirm the viewer and Photographrwr still use the full plugin.

### Stage 5 results · based on `d78bbac`

Choose one [public entry point](../../../crates/bevy_voxel_anim/src/lib.rs). The full plugin installs the private renderer first, then the playback plugin. [Schedule registration](../../../crates/bevy_voxel_anim/src/schedule.rs) selects one preparation system based on the installed plugin, independent of whether the host has a render sub-app. Bevy's plugin uniqueness check rejects installing both public entry points. Both reuse registered RWR assets and host rotation settings. Neither adds `LoopMode`.

| Host | Setup | What to observe |
| --- | --- | --- |
| [Playback example](../../../crates/bevy_voxel_anim/examples/playback.rs) | `MinimalPlugins`, `AssetPlugin`, `VoxelPlaybackPlugin` | Read the root's `SkeletonData` and completion messages after Animate. No render child, device, mesh plugin, shader buffers, geometry cache or pose table. |
| [Viewer](../../../src/main.rs) and [Photographrwr](../../../src/plugins/photographrwr/runtime.rs) | Existing `VoxelAnimPlugin` setup in both | The same root drives a linked billboard child. A test world with render assets can still prepare the character without a render sub-app. |

The [plugin tests](../../../crates/bevy_voxel_anim/src/plugin_tests.rs) compare 12 updates of the bundled arm with a 250 ms clock. Both setups produced identical particle positions, bone matrices and skin matrices through pause, reverse and forward wrapping, a 500 ms blend, completion at both ends and restart under loop override. Each one-shot emitted exactly one message for the expected character and clip. Despawning left no players or draws. Separate tests cover a delayed clip library, a directly supplied skeleton with no voxels and a missing clip while the model is pending.

Running `cargo run --locked -p bevy_voxel_anim --example playback` reproduced the 20 samples from `6ec401d` byte for byte. The default plugin suite passed 66 tests with eight ignored. Both experimental suites passed 74 tests each with 12 ignored. Evidence is under `target/voxel-anim-refactor/d78bbac-stage5/`.

- `cargo test --workspace --locked` passed 317 tests with 25 ignored. Separate serial runs passed all 12 multi-draw GPU tests, the installed panda comparison, five Photographrwr tests and both F12 fixtures. As in Stage 3, the headless tests logged the intentionally missing model and repeated logger setup. No GPU validation errors surfaced.
- Formatting, the workspace all-targets check, plugin documentation, both workspace [Clippy checks](../../../README.md#rust-and-clippy-checks) and strict default and all-feature plugin Clippy passed. The user confirmed `cargo dev` worked.

The split changes runtime setup. Both builds still compile the same Bevy rendering dependencies. Stage 7 covers optional Cargo features and versioning.

## Stage 6 — Separate submission and device setup

- [x] Separate [indirect draw grouping](../../../crates/bevy_animated_pointclouds/src/render/indirect.rs) from compute dispatch. Preserve the current feature dependency, direct fallback, per-view eligibility and capture acknowledgements.
- [x] Consolidate device limit handling previously split between [cache invalidation](../../../crates/bevy_voxel_anim/src/cache.rs) and spawn preparation. Configure point and pose limits before allocation. Exercise absent and recreated devices.
- [x] Verify pose-slot reuse, geometry eviction, shared point lifetimes and frozen captures. Keep the shared index buffer and character table under one render-world owner each.

### Stage 6 results · feature branch after Stage 5

The [indirect module](../../../crates/bevy_animated_pointclouds/src/render/indirect.rs) owns adapter support, per-view grouping, command uploads and submission tracking. [Compute dispatch](../../../crates/bevy_animated_pointclouds/src/render/skinning/dispatch.rs) exposes the prepared pipeline ID, slot, point count and binding through read-only methods. The planner no longer reads compute jobs or batch internals. The dependency on compute skinning stays in place. Only multi-draw schedules grouping and upload at the start of the render graph.

The [main-world setup](../../../crates/bevy_voxel_anim/src/spawn/rendered.rs) reads the device once on arrival or change and configures both allocators during Geometry, before Prepare. Without a device, configured limits remain intact. The [device test](../../../crates/bevy_voxel_anim/src/plugin_tests.rs) starts without a device, forces zero limits, then installs and replaces real devices. Each new root received the next pose slot in the same update and the original root kept its slot. This checks reconfiguration on one adapter. It does not test migrating existing allocations to a smaller GPU.

**Verification on top of `d78bbac` and the Stage 5 working tree.** [Render registration](../../../crates/bevy_animated_pointclouds/src/render/mod.rs) still owns one character table and shared index buffer. Logs are under `target/voxel-anim-refactor/d78bbac-stage6/`.

- `cargo test --locked -p bevy_voxel_anim -- --include-ignored --test-threads=1` passed 75 tests. The same run with `--features experimental-compute-skinning` or `--features experimental-multi-draw` passed 87 each, including slot reuse, point lease lifetimes, eviction and device recreation.
- With `bevy_voxel_anim/experimental-multi-draw` enabled, all five `photographrwr_` and both `f12_preserves_` GPU fixtures passed. The `bevy_voxel_anim::render::indirect=trace` log confirmed native support and separate live and frozen submissions. The captured runs contained one draw apiece. Multi-member runs and unsupported devices remain covered by synthetic tests. No GPU validation errors surfaced.
- `cargo test --workspace --locked` passed 317 tests with 26 ignored. Workspace formatting, all-targets check, both Clippy checks, strict compute and multi-draw plugin Clippy and plugin docs passed. Interactive Stage 6 checks remain for Stage 8.

## Stage 7 — Review features and public APIs

- [x] Compare runtime-only separation with an optional rendering Cargo feature. Inspect standalone dependency trees outside workspace feature unification. Document what a playback-only build would save and cost.
- [x] Audit low-level draw, buffer and diagnostic exports and the legacy `UploadMaterials` set name. Identify downstream callers, compatibility options and migration costs.
- [x] Decide whether further changes justify their maintenance cost. Preserve defaults and existing public APIs unless a separate migration is approved.

**Checkpoint D** — Agree on compile-time features, API scope and versioning. Keeping the current dependency graph is a valid outcome.

### Stage 7 findings · Checkpoint D decisions

**Standalone builds.** Two isolated Cargo workspaces under `experiments/plan-00030/` used resolver 3, Bevy 0.20.1 with defaults off and the workspace lockfile as a starting point. On `x86_64-pc-windows-msvc`, Cargo 1.97.1, count distinct package names and versions from `cargo tree --offline --locked --edges normal,build --prefix none --format "{p}"`. Exclude the probe and plugin itself. Trees, feature lists and the difference are in `target/voxel-anim-refactor/d78bbac-stage7/`.

| Host dependencies | Packages | Interpretation |
| --- | ---: | --- |
| Bevy assets and the current `bevy_voxel_anim` path dependency | 254 | Actual dependency tree even when installing only `VoxelPlaybackPlugin` |
| Bevy assets, `bevy_rwr_assets` and `thiserror` | 138 | Estimate of the shared playback dependencies without the renderer |

The estimate omits 116 packages, including Bevy's renderer, PBR, mesh, shader and core pipeline crates, wgpu and Naga. This compares dependency resolution only. The reduced manifest does not compile the plugin, and these counts do not predict build time or binary size. The viewer and Photographrwr already require rendering.

**Feature options.** Keep runtime selection in this change. If a standalone consumer needs a smaller build, prototype a default-on `render` feature separately. Forward Bevy's render features, optional `half` and the direct `bytemuck` dependency through it. Make compute require `render` and retain multi-draw's dependency on compute. Gate renderer modules, rendered spawning, plugin and prelude exports, related examples, docs and tests. Keep the playback sets available. Verify a real external host with `default-features = false` because the app can unify features in a workspace build.

**Public API audit.** The following callers are in this repository. External use is unknown.

| Surface | Callers and recommendation |
| --- | --- |
| `VoxelDraws`, `VoxelSnapshot`, `BillboardCapture`, `BoneBounds` | [F12](../../../src/plugins/viewer/photo.rs) and [Photographrwr](../../../src/plugins/photographrwr/runtime.rs) consume snapshots, bounds and [submission acknowledgements](../../../src/plugins/photographrwr/capture.rs). Keep these APIs. |
| `VoxelCount`, `VoxelGeometryCache`, `VoxelRenderSettings` | The HUD, [benchmark](../../../src/plugins/viewer/benchmark.rs), catalogue export and controls read them. Preserve these host-facing resources and components. |
| `BillboardDraw`, `BillboardBuffers`, `PointAllocation`, `VoxelBindGroups` | Draw inspection and binding counts mainly serve tests. Allocations also appear in public buffer and snapshot signatures. A future change could expose smaller diagnostics before deprecating direct access. Hiding them now would break callers. |
| `SkinnedBillboard`, `SkinnedMeshInstance`, `SkinnedUniforms`, `BoneColorOverride` | Keep the existing alias and appearance hooks for callers that customise individual draws. |
| `VoxelAnimSet::UploadMaterials` | [Viewer startup](../../../src/plugins/viewer/catalog/startup.rs) resumes playback before this set. Keep the exact set and document its current role. A second independent set would change scheduling guarantees. |

**Version decision.** Bumped `bevy_voxel_anim` from 0.3.0 to 0.4.0 for the new public playback plugin. The workspace uses a path dependency without a version constraint. External consumers with a `0.3` requirement need to update it to use 0.4.0.

## Stage 8 — Verify and document the result

- [x] Run the [workspace checks](../../../AGENTS.md#verification) and compare the Stage 1 playback example.
- [x] Run the default and experimental plugin suites below. Record ignored tests separately and run relevant GPU fixtures on supported hardware.
- [x] Follow the [Photographrwr skill](../../skills/photographrwr/SKILL.md) for matched captures. Check skeleton overlays and outlines.
- [x] Verify frozen F12 captures and model switching during readback.
- [x] Check draw counts and culling. Follow the [LAB BENCH skill](../../skills/benchmark-lab-bench/SKILL.md) for a Quick regression check.
- [x] Document both setups in the [README](../../../README.md#animation-without-the-viewer), [crate docs](../../../crates/bevy_voxel_anim/src/lib.rs), [render guide](../../../crates/bevy_voxel_anim/docs/render-architecture.md) and [playback example](../../../crates/bevy_voxel_anim/examples/playback.rs).
- [x] Confirm interactive playback, package changes and grid transitions with the user's `cargo dev` review.

```powershell
cargo test --locked -p bevy_voxel_anim --features experimental-compute-skinning
cargo test --locked -p bevy_voxel_anim --features experimental-multi-draw
cargo doc --locked -p bevy_voxel_anim --no-deps
```

**Checkpoint E** — Review parity, remaining limitations and follow-up work for Plan 27. Ask before archiving.

### Stage 8 results · `dc9ea22`

Compared the feature branch with `6ec401d` from Stage 1. Local evidence is in `target/voxel-anim-refactor/dc9ea22-stage8/`.

**Workspace and playback.** Formatting, the locked all-targets workspace check, [both strict Clippy checks](../../../README.md#rust-and-clippy-checks) and plugin documentation passed. The locked workspace suite passed 317 tests with 26 ignored. The playback example reproduced all 20 tip positions at 100 ms intervals byte for byte, now using only the playback plugin.

| Plugin configuration | Passed in normal run | Ignored GPU tests passed separately |
| --- | ---: | ---: |
| Default | 66 | 9 |
| `experimental-compute-skinning` | 74 | 13 |
| `experimental-multi-draw` | 74 | 13 |

All 26 ignored workspace tests passed in separate runs with `-- --ignored --test-threads=1`. These include the nine default plugin GPU tests. The installed package checks exercised vanilla (266 models), winter with vanilla animations (23), WW2 (217) and Running from Exterminatus (184). The paused viewer and Photographrwr agreed on the panda's pose.

Both default and multi-draw builds passed the five `photographrwr_` tests, both `f12_preserves_` tests and the `shared_index_buffer` and `voxel_submission` integration tests. F12 retained its frozen pose and geometry across model changes. The capture suites logged the expected missing XML fixture and repeated Bevy logger registration. No GPU validation errors appeared.

**Capture parity.** Built both revisions with `cargo build --release --locked --bin animatrwr` and default features. Used `render shot <model> -p game/vanilla -a running -t 0.35 -s 512x512 -o <file>` with the local animation library. All four PNG pairs matched byte for byte. Inspected `backgrounds.png` over white, black, blue and a checkerboard. The black outlines, partially covered edges and joint alignment were preserved.

| Model | Camera and layers | Partially covered pixels |
| --- | --- | ---: |
| `soldier_agent_female` | Front | 1,183 |
| `costume_panda` | `--camera oblique` | 1,082 |
| `costume_panda` | Oblique with `--skeleton overlay --joint-markers` | 1,082 |
| `costume_panda` | Oblique with `--skeleton only --joint-markers` | 1,351 |

**Draws and culling.** Repeated the [6D grid checks](../../../tests/voxel_submission.rs) with `RUST_LOG=warn,bevy_voxel_anim::render=trace,voxel_submission=info` and `--nocapture`. Native multi-draw matched direct pixels at 800 × 600 before and after moving the camera and in the partial grid. All 34 traced groups matched the direct entity order, slots and index counts. Each command used two instances. Full views submitted 266 characters and 562,442 points per group. The closer view submitted 119 characters and 243,102 points.

**Quick regression check.** Ran the default release binaries with `benchmark`, tracing off, on an RTX 5070 Ti, Vulkan 617.42. Used local `game/vanilla`, `running`, full grid, 800 × 600, AutoNoVsync, sticks off. Eight fresh processes ran in ABBA then BAAB order, with A as Stage 1. Each run warmed up for 30 frames per state, sampled 250 frames per state and cycled the grid three times. All runs completed. Values are medians of the four per-run statistics for each revision, in ms.

| Scenario | Stage 1 median | Stage 1 p95 | Stage 8 median | Stage 8 p95 |
| --- | ---: | ---: | ---: | ---: |
| Playing | 1.624 | 2.125 | 1.635 | 2.121 |
| Paused | 1.568 | 2.013 | 1.598 | 2.055 |
| First entry, five frames (one per run) | 22.333 | — | 21.964 | — |
| Warm entry, five frames | 9.608 | 9.879 | 9.004 | 9.415 |
| Exit, five frames | 7.545 | 7.713 | 7.535 | 8.139 |

The first block showed slightly slower paused frames on the branch. Reversing the order narrowed the paused median difference to 0.006 ms. Playing medians ranged from 1.521 to 1.792 ms on Stage 1 and 1.529 to 1.735 ms on Stage 8. No clear performance change emerged. Each transition p95 is the slowest of just three samples per run. All runs retained 266 cache entries, 266 misses and 4.70 MB of payload from first to last grid. Hits rose from 1 to 802.

**Checkpoint E.** The user confirmed that playback, pausing, clip transitions, package and library switching, repeated LAB BENCH transitions, skeleton overlays, outlines and F12 capture all worked in `cargo dev`.

**Follow-up.** [Plan 27](../plan_00027_point_cloud_render_strategies.md#stage-1--define-the-strategy-contract) can keep playback independent while selecting skinning and submission separately inside the renderer. The automated checks covered one GPU. Emulated multi-draw and lower-spec hardware remain unverified.

## Review log

| Checkpoint | Revision and evidence | Decision |
| --- | --- | --- |
| A · Lifecycle and baseline | [`6ec401d` · 60 passed, eight ignored, four identical trajectories](#baseline-and-checkpoint-a-proposal) | Proceed to Stage 2 on a feature branch. Keep current spawn and validation behaviour during the scheduling refactor. |
| B · Character preparation | [Stage 4 results based on `be79861`](#stage-4-results--based-on-be79861) | Approved to proceed with standalone playback. |
| C · Standalone playback | [Stage 5 results based on `d78bbac`](#stage-5-results--based-on-d78bbac) | User confirmed `cargo dev` and approved continuing to Stage 6. |
| D · Features and API | [Stage 7 dependency and caller review](#stage-7-findings--checkpoint-d-decisions) | Approved runtime selection and version 0.4.0. Defer the Cargo feature and retain existing exports and `UploadMaterials`. |
| E · Final verification | [Automated checks and comparisons at `dc9ea22`](#stage-8-results--dc9ea22) | User signed off after the interactive review. All eight stages are complete. |
