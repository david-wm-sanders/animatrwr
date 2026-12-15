# animatrwr — Cargo workspace and modular architecture

**Status** — Architecture agreed · Phase 1 pending · Bevy 0.20.1

Make RWR files and installed catalogues useful to ordinary Rust tools. Let Bevy applications animate bundled characters without installing RWR or pulling in Steam discovery. Keep the viewer, LAB BENCH and Photographrwr working throughout the migration.

Breaking changes to the Rust library API are welcome where they simplify ownership. Document the migration. Preserve application commands, controls, output formats and rendering behaviour.

## Progress

Keep every phase buildable. Tick tasks as they are verified, record evidence in the [review log](#review-log) and check in for approval before committing each phase and moving on.

| Phase | Deliverable | Review |
| --- | --- | --- |
| 1 | [Architecture and baseline](#phase-1--architecture-and-baseline) | A · Reference behaviour |
| 2 | [Workspace and engine-independent data](#phase-2--workspace-and-rwr_data) | B · Inspect files without Bevy |
| 3 | [Bevy asset conversion](#phase-3--bevy_rwr_assets) | C · Asset and image parity |
| 4 | [Discovery and catalogue](#phase-4--rwr_catalog) | D · Installed and bundled assets |
| 5 | [Runtime interfaces](#phase-5--runtime-interfaces) | E · ECS ordering |
| 6 | [Standalone animation plugin](#phase-6--bevy_voxel_anim) | F · Independent playback |
| 7 | [Application migration and documentation](#phase-7--application-migration-and-documentation) | G · Existing workflows |
| 8 | [Final verification](#phase-8--final-verification) | H · Sign-off |

## Workspace design

Keep the existing `animatrwr` package at the root of a non-virtual Cargo workspace. Use resolver 3, a shared lockfile and workspace dependencies. Keep the root profiles, executable name and [Cargo aliases](../../.cargo/config.toml). Leave publishing and version changes for a separate release decision.

```text
animatrwr/
├── Cargo.toml
├── Cargo.lock
├── crates/
│   ├── rwr_data/
│   ├── rwr_catalog/
│   ├── bevy_rwr_assets/
│   └── bevy_voxel_anim/
├── src/
│   ├── main.rs, lib.rs, cli.rs
│   ├── assets/
│   └── plugins/
│       ├── viewer/
│       └── photographrwr/
├── examples/
└── scripts/
```

Arrows point from consumers to dependencies. The two catalogue boxes belong to one package. Only the application enables its optional Bevy integration by default in this workspace.

```mermaid
flowchart TD
    App["animatrwr · Viewer, LAB BENCH and Photographrwr"]
    subgraph Engine["Bevy integration"]
        Runtime["bevy_voxel_anim"]
        Assets["bevy_rwr_assets"]
        Bridge["rwr_catalog · bevy feature"]
    end
    subgraph Data["Engine-independent Rust"]
        Catalog["rwr_catalog · discovery and file index"]
        Format["rwr_data · XML, validation and data"]
    end
    App --> Runtime
    App --> Assets
    App --> Bridge
    Runtime --> Assets
    Bridge --> Assets
    Bridge --> Catalog
    Catalog --> Format
    Assets --> Format
```

| Package | Owns | Dependency boundary |
| --- | --- | --- |
| `rwr_data` | XML structures, root detection, validation, resolved models and clips | Standard Rust, `quick-xml` and `serde`. No Bevy, filesystem discovery or GPU policy |
| `rwr_catalog` | Installation paths, Steam libraries, discovery, stable file index and name resolution | `rwr_data` and Windows-only `winreg`. Optional `bevy` feature adds asset source registration and handle management |
| `bevy_rwr_assets` | Typed assets, loaders, colour conversion and rest-pose preparation | `rwr_data` and Bevy asset, ECS, maths and colour support. No renderer or discovery |
| `bevy_voxel_anim` | Spawning, playback, skinning, billboard rendering, bounds, geometry and diagnostics | `bevy_rwr_assets`, Bevy rendering and PBR, and `bytemuck`. No catalogue, registry, UI or export dependencies |
| `animatrwr` | CLI, startup, viewer, selection, demo assets, controls, benchmark and capture | Composes the libraries and owns windowing, UI, camera controllers, gizmos, `clap`, `png` and `tempfile` |

Declare Bevy centrally with default features disabled. Each package enables its own required features. Check packages in separate Cargo invocations because a workspace build can combine features and hide a missing declaration.

## Where parsing belongs

The [current model parser](../../src/parsing/model.rs) both interprets RWR files and prepares renderable points. Separate those decisions so a tool can inspect everything that a renderer omits.

```mermaid
flowchart LR
    XML["RWR XML"] --> Raw["Source structures"]
    Raw --> Inspect["Inspect source fields and order"]
    Raw --> Valid["Validate and resolve references"]
    Valid --> Tool["Non-Bevy tools"]
    Valid --> Convert["Consume into Bevy assets"]
    Convert --> Runtime["Animation and rendering"]
    Convert --> Release["Drop temporary source data"]
```

### Source and validated representations

- Expose the [supported XML fields](../../src/parsing/xml.rs) in source order. Preserve particle IDs, integer voxel coordinates, sRGB channels, alpha, binding groups and original frame order. Allow inspection before reference validation. Exact XML round-tripping and unknown fields are outside this migration.
- Use primitive numbers and arrays in the engine-independent API. Provide raw deserialisation, consuming validation and convenient `Model::from_xml` and `AnimationSet::from_xml` entry points.
- Resolve sparse particle IDs to dense indices. Retain all voxels, duplicate bindings in order, unbound voxels and every valid stick, including those beyond the renderer's 17-bone limit. Provide first-binding lookup without discarding other assignments.
- Preserve clip order, sort validated keyframes by time and retain named and numeric aliases. Share frame particle-count checks and model compatibility logic with catalogue consumers.
- Return structured errors and diagnostics with source context. Distinguish malformed XML, invalid references and non-finite timing from conditions such as duplicate bindings. Keep source inspection available when validation fails. Let callers format diagnostics.

### Conversion and memory

- Convert by ownership transfer. Reuse allocations where element layouts permit and drop temporary XML, source data and indices after conversion. Avoid a permanent second catalogue of source models.
- Convert colours to linear RGBA and coordinates to Bevy types in `bevy_rwr_assets`. Prepare inverse bind poses, rest axes and rest-pose bounds there. Keep the shared frame conventions in one place. Live pose evaluation, transitions and skinning belong to `bevy_voxel_anim`.
- Preserve first-binding precedence **before** filtering unsupported bones. A later supported binding must never rescue an unsupported first assignment. Keep existing errors for missing supported sticks and bad voxel references. Preserve the loader's warning-and-skip behaviour for unsupported indices even when strict tool validation reports a dangling constraint. Use a shared validation path with explicit conversion policy for that difference.
- Allocate exactly the number of retained points, in source order. Preserve `point_count`, the 17-bone runtime limit and the shader's matching array size. Measure temporary and retained memory separately.

## Catalogue and asset lifecycle

Keep filesystem paths and name indexes in an engine-independent `Catalog`. The optional integration owns a Bevy `LoadedCatalog` resource and selective loading operations. The feature has no default activation in `rwr_catalog`.

```toml
[features]
default = []
bevy = ["dep:bevy", "dep:bevy_rwr_assets"]
```

Register the `rwr://` source before Bevy creates its asset server. Install `RwrAssetPlugin` after Bevy's asset support. It owns registration of the three asset types and their `.model`, `.animations` and root-dispatched `.xml` loaders. `VoxelAnimPlugin` adds it only if absent. Test both automatic and explicit registration.

| Consumer | Loading and ownership |
| --- | --- |
| Rust inspection tool | Discover paths without Bevy. Parse only the files requested |
| Viewer | Retain strong handles for the compatible catalogue. Keep selection, preferred character and permissive embedded fallback in the app |
| LAB BENCH | Reuse the viewer catalogue and existing geometry cache |
| Single photograph or sequence | Strict discovery, requested model and shared animations only. Retain the model across frames |
| Catalogue export | Process one model at a time. Release handles and derived geometry between models. Preserve progress and failure reporting |

Keep lookup rules and diagnostics consistent across consumers. Preserve the difference between a failed request and one still loading. Transfer temporary XML assets into typed storage once, with one owner for each transfer.

## Components and systems

All plugins participate in one Bevy application. Keep the existing render sub-app and extraction flow. Define each component, resource, message and asset exactly once. Use shared Bevy versions so a query in one crate sees the types registered by another.

| Owner | State and interfaces |
| --- | --- |
| `rwr_data` | Ordinary Rust values for source and validated files |
| `rwr_catalog` with Bevy | Discovered files, catalogue loading state, typed handles and compatibility reports |
| `bevy_rwr_assets` | `VoxelModelAsset`, `VoxelAnimationAsset`, temporary XML asset, prepared points and keyframes |
| `bevy_voxel_anim` | Pending and failed spawns, model and clip handles, player, transition, skeleton, mesh instances, bounds, voxel counts, hollowing, render settings, loop override, cache and completion messages |
| `animatrwr` | Demo and grid markers, viewer selection, search, input, camera, HUD, benchmark and capture state |

Preserve the character root entity ID from the pending request through preparation or failure. Each character retains independent playback and material uniforms. Its main and outline children share immutable geometry. Application markers can be attached without introducing viewer dependencies in the runtime.

### Scheduling contract

Retain the public `VoxelAnimSet` order. Inside `Spawn`, chain three public `VoxelSpawnSet` values. Replace the [viewer's direct dependency on switch_geometry](../../src/plugins/viewer/catalog.rs) with the `Configure` set.

```mermaid
flowchart TD
    Controls["Controls · mode, search, shortcuts"] --> Configure
    subgraph Spawn["VoxelAnimSet · Spawn"]
        Configure["Configure · finish catalogue and apply character settings"]
        Geometry["Geometry · invalidate stale entries, then switch geometry"]
        Prepare["Prepare · resolve pending characters"]
        Configure --> Geometry --> Prepare
    end
    Prepare --> Animate --> UploadMaterials --> DebugDraw
```

Verify deferred commands become visible at the ordered boundaries within the same frame. Preserve headless requests before spawn, animated bounds after transform propagation and before visibility checks, F12 snapshots in `Last` and GPU readiness in render extraction.

### Runtime API

- Keep the simple spawn helper and expose configurable initial playback, transform and hollowing. Retain optional global loop override semantics and completion messages.
- Expose deterministic pose sampling, posed bounds, billboard extent and read-only render snapshots for Photographrwr. Keep GPU preparation and material synchronisation internal.
- Replace viewer-specific cache construction with explicit geometry configuration. Keep storage private and expose read-only counts, payload, hits, misses and mesh statistics to diagnostics and tests.
- Preserve full detail for standalone playback and CLI renders. The viewer opts into mesh sharing, defaults to Disabled in single view and Faces in LAB BENCH, and retains F5 switching. Keep cache keys per model and hollowing variant, source eviction and reload behaviour.
- Resolve the embedded shader relative to its owning crate. Keep bundled demo files and their embedded paths in the application. Audit reflected type paths and avoid relying on old module names.

## Phase 1 — Architecture and baseline

- [ ] Inventory [public imports](../../src/lib.rs), compatibility modules, private cross-module calls, feature flags, embedded paths, fixtures and ECS scheduling.
- [ ] Record the revision, toolchain, Bevy features, hardware, installed catalogue and test results. Record existing lint failures separately.
- [ ] Save reference images and sequences using the [Photographrwr verification settings](archive/plan_photographrwr.md#phase-8-evidence--66369bc-plus-regression-tests). Record frame names, counts and hashes.
- [ ] Record catalogue load time, peak and settled memory, point capacities, geometry payload, LAB BENCH timing and clean and incremental build timings. Keep build profiles and comparison conditions fixed.

**Checkpoint A** — Review the reference results and dependency boundaries before moving code.

## Phase 2 — Workspace and rwr_data

- [ ] Introduce the workspace and shared dependencies. Add member packages as they become buildable.
- [ ] Extract XML structures, root detection, independent domain data, validation and diagnostics. Use temporary application adapters to keep the existing renderer working.
- [ ] Test sparse IDs, malformed references, duplicate and unbound voxels, more than 17 sticks, omitted alpha, frame sorting, aliases and non-finite timing.
- [ ] Add a Rust example accepting model and animation paths. Print source counts, validated relationships and diagnostics without Bevy.

**Checkpoint B** — Inspect real files and verify the isolated dependency tree contains no Bevy packages.

## Phase 3 — bevy_rwr_assets

- [ ] Extract typed assets, consuming conversions, skeleton preparation, loader registration and `RwrAssetPlugin`. Retire the temporary parser adapters.
- [ ] Exercise all three extensions, wrong roots, missing files, unsupported first bindings, duplicate bindings and malformed input.
- [ ] Compare point order, colour, bone assignments, capacities, skeleton metadata, animation timing and rendered references against Phase 1.
- [ ] Check independent compilation without GPU rendering and compare conversion allocations and retained memory.

**Checkpoint C** — Review asset and image parity before changing discovery.

## Phase 4 — rwr_catalog

- [ ] Extract [discovery](../../src/discovery.rs), Windows-only dependencies, file indexing and model and clip resolution. Preserve manual overrides, candidate ordering and skip diagnostics.
- [ ] Move [shared loading](../../src/catalog.rs) behind the optional Bevy feature. Separate loaded catalogue data from application selection and fallback.
- [ ] Exercise discovery without Bevy, source registration, absent installations, incomplete scans, ambiguous names, incompatible files and partial failures.
- [ ] Verify full viewer loading, selective single-model requests and bounded catalogue export. Test both feature configurations separately.

**Checkpoint D** — Reconcile discovery with the baseline and review external, embedded and headless loading.

## Phase 5 — Runtime interfaces

- [ ] Establish component ownership, ordered spawn sets and narrow public APIs within the current package before moving the runtime.
- [ ] Replace private system ordering, direct cache field access and viewer-specific configuration. Preserve cache statistics for tests across crate boundaries.
- [ ] Expose pose, bounds and snapshot interfaces. Test same-frame spawning, failed loads, paused cross-fades, loop restart, F5 changes and F12 capture.

**Checkpoint E** — Run the viewer, grid and headless checks before extracting the plugin.

## Phase 6 — bevy_voxel_anim

- [ ] Extract components, messages, spawning, animation, skinning, geometry, bounds, materials and the embedded WESL shader.
- [ ] Move independent unit tests and use local fixtures. Keep installed-catalogue measurements and application integration tests at the root.
- [ ] Add a documented prelude and a standalone playback example loading bundled assets without the catalogue, viewer or Steam.
- [ ] Test asset plugin registration exactly once, shader loading, bone layout, culling, geometry reuse and source eviction.

**Checkpoint F** — Run standalone playback and inspect the plugin's dependency tree.

## Phase 7 — Application migration and documentation

- [ ] Finish migrating consumers, examples and doctests. Remove obsolete compatibility re-exports and [legacy system imports](../../src/systems.rs).
- [ ] Document the new imports, plugin ordering, features, validation semantics and loading strategies in the migration guide and crate docs.
- [ ] Update the [README](../../README.md) and affected agent skills. Preserve archived plans as historical records.

| Previous API | Migration destination |
| --- | --- |
| `animatrwr::parsing` | `rwr_data` for source and validated data, `bevy_rwr_assets` for prepared assets |
| `animatrwr::discovery` and shared catalogue APIs | `rwr_catalog` with the Bevy feature for asset integration |
| `animatrwr::assets` | `bevy_rwr_assets` |
| `animatrwr::VoxelAnimPlugin`, playback components and runtime systems | `bevy_voxel_anim` |
| Viewer and Photographrwr APIs | Root application library |

**Checkpoint G** — Verify documented examples and existing Cargo aliases, CLI workflows and controls.

## Phase 8 — Final verification

- [ ] Run workspace checks and isolated package checks below. Compare lint results with Phase 1 and resolve new failures.
- [ ] Verify dependency isolation, one compatible Bevy version, public documentation and independent examples.
- [ ] Compare render references, playback, transitions, catalogue loading, F12, PNG alpha and sequence timing. Reconcile all exported model names and verify bounded cache growth.
- [ ] Repeat the [LAB BENCH workflow](../skills/benchmark-lab-bench/SKILL.md) and [export checks](../skills/photographrwr/SKILL.md). Review live viewer and grid behaviour with `cargo dev`.
- [ ] Compare build times, loading, peak and retained memory, geometry and frame timing. Investigate material regressions and record limitations.

```powershell
cargo fmt --all --check
cargo check --workspace --all-targets
cargo test --workspace
cargo doc --workspace --no-deps
cargo clippy --workspace --all-targets -- -D warnings

cargo test -p rwr_data
cargo test -p rwr_catalog --no-default-features
cargo test -p rwr_catalog --features bevy
cargo test -p bevy_rwr_assets
cargo test -p bevy_voxel_anim
cargo tree -p rwr_data
cargo tree -p rwr_catalog --no-default-features
cargo tree -p bevy_rwr_assets
cargo tree -p bevy_voxel_anim
cargo tree -d

cargo test -p animatrwr --lib installed_catalog_and_grid -- --ignored --nocapture
cargo test -p animatrwr --lib f12_preserves -- --ignored
cargo test -p animatrwr --bin animatrwr photographrwr_ -- --ignored --test-threads=1
```

**Checkpoint H** — Sign off when the dependency boundaries hold, the application matches the baseline and no duplicate source catalogue persists. The current installation has 267 models and 556 clips. Compare against the actual Phase 1 installation if that changes.

## Review log

Record the revision, commands, output locations, findings and decision at each checkpoint. Keep generated captures and build measurements under `target/workspace-refactor/` outside version control.

| Review | Revision | Evidence and decision |
| --- | --- | --- |
| A · Baseline | | |
| B · Data | | |
| C · Assets | | |
| D · Catalogue | | |
| E · ECS | | |
| F · Plugin | | |
| G · Migration | | |
| H · Verification | | |

## Future possibilities

- Add XML writing and editing once requirements for preserving unknown fields, comments and formatting are clear.
- Extend discovery to mod packages and multiple asset roots. Define collision and override behaviour using real installations.
- Explore independent pose sampling or alternative renderers when a second consumer needs them. Keep playback and skinning in the Bevy plugin for this migration.
- Extract a separate `bevy_rwr_catalog` package if the integration grows enough to warrant its own release cycle. Evaluate publishing and independent versioning separately.
