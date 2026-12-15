# animatrwr — Cargo workspace and modular architecture

**Status** — All eight phases complete · Checkpoint H approved · Bevy 0.20.1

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

Keep the existing `animatrwr` package at the root of a non-virtual Cargo workspace. Use resolver 3, a shared lockfile and workspace dependencies. Keep the root profiles, executable name and [Cargo aliases](../../../.cargo/config.toml). Leave publishing and version changes for a separate release decision.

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

The [model validator](../../../crates/rwr_data/src/model.rs) resolves source references. The [asset conversion](../../../crates/bevy_rwr_assets/src/model.rs) prepares renderable points. This separation lets tools inspect everything the renderer omits.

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

- Expose the [supported XML fields](../../../crates/rwr_data/src/xml.rs) in source order. Preserve particle IDs, integer voxel coordinates, sRGB channels, alpha, binding groups and original frame order. Allow inspection before reference validation. Exact XML round-tripping and unknown fields are outside this migration.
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

The public `VoxelAnimSet` order is unchanged. Inside `Spawn`, three public `VoxelSpawnSet` values run in sequence. The [viewer](../../../src/plugins/viewer/catalog.rs) uses `Configure` for catalogue selection and hollowing.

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

- [x] Inventory [public imports](../../../src/lib.rs), compatibility modules, private cross-module calls, feature flags, embedded paths, fixtures and ECS scheduling.
- [x] Record the revision, toolchain, Bevy features, hardware, installed catalogue and test results. Record existing lint failures separately.
- [x] Save reference images and sequences using the [Photographrwr verification settings](archive/plan_photographrwr.md#phase-8-evidence--66369bc-plus-regression-tests). Record frame names, counts and hashes.
- [x] Record catalogue load time, peak and settled memory, point capacities, geometry payload, LAB BENCH timing and clean and incremental build timings. Keep build profiles and comparison conditions fixed.

**Checkpoint A** — Review the reference results and dependency boundaries before moving code.

### Baseline inventory · `3b75b81`

Measured on 15 December 2026. Only an unrelated local `.gitignore` edit was present. Local evidence lives under `target/workspace-refactor/3b75b81/`. Preserve it before cleaning the target directory. The source archive, instrumented tests and build products there are disposable after comparison.

| Current boundary | Migration checks |
| --- | --- |
| Root API | Map `AnimationFinished`, `AnimationPlayer`, `AnimationSet`, `ClipTransition`, `VoxelSpawnFailed`, `VoxelAnimPlugin`, `VoxelAnimSet`, `VoxelRenderSettings`, `VoxelHollowing` and `spawn_voxel_character` to the runtime. Keep `ViewerPlugin` in the app. Distinguish the playback handle component `AnimationSet` from the proposed data type. |
| Compatibility paths | Audit `systems` re-exports of demo, discovery, scene, material, uniforms, mesh, plugin, sets and spawn helpers. Include `components::AnimationViewer` and viewer aliases for discovery and hollowing in the migration guide. Update the outline example and doctests. |
| File and asset APIs | `parsing` exposes XML structs and two parsers returning Bevy assets. The model loader also calls private `parse_voxel_model_with_source`. Split source validation from point conversion, shared skeleton math and loader registration. Move `components::VoxelPoint` alongside the prepared assets. |
| Discovery and catalogue | Move the three path finders in `discovery` behind the tool API. Keep both source configuration functions and `DiscoveredRwrFiles` in the Bevy integration. Viewer and export share private `request_xml`, `CatalogAssets` readiness and take methods, and `ModelError`. Preserve single ownership on transfer. |
| Runtime consumers | Viewer uses `LoopMode`, `CharacterHollowing`, `switch_geometry`, counts and cache internals. Exports need configured spawn, `sample_paused_pose`, `BoneBounds`, uniforms and cache eviction. F12 shares capture, output and shutdown helpers inside the app. Expose snapshots and statistics at the boundary. |
| Paths and fixtures | Keep `embedded://animatrwr/assets/soldier_agent_female_xmas.model` and `embedded://animatrwr/assets/soldier.animations`. Move both registration and lookup of `skinned_billboard.wesl` with the material. Review relative `include_str!` fixtures, inline XML, temporary installation trees and installed `rwr://` paths after every move. |

The existing Update chain is Controls → Spawn → Animate → UploadMaterials → DebugDraw. Benchmark input precedes Mode → Search → Shortcuts within Controls. Spawn chains invalidation → geometry switch → pending preparation. Viewer catalogue work orders directly before the switch. Preserve the headless pre-spawn requests, post-propagation bounds before visibility, HUD after animation, F12 in Last and render extraction. The proposed nested sets above replace the private ordering dependency.

**Environment** — Windows x86_64 MSVC, Rust 1.97.1, Cargo 1.97.1, edition 2024, Core Ultra 7 265KF, RTX 5070 Ti, Vulkan 617.42, 1920 × 1080 at 60 Hz, 3XS-Overclock power plan. See `inventory.txt`, `features.txt` and `duplicates.txt` for source declarations, `cargo tree -e features` and `cargo tree -d`.

Bevy 0.20.1 disables defaults and enables `bevy_asset`, `bevy_render`, `bevy_pbr`, `bevy_core_pipeline`, `bevy_window`, `bevy_winit`, `bevy_log`, `bevy_gizmos`, `bevy_gizmos_render`, `bevy_ui`, `bevy_ui_render`, `ui_picking`, `default_font`, `pan_orbit_camera`, `free_camera`, `tonemapping_luts` and `zstd_rust`. Only `cargo dev` adds `bevy/dynamic_linking` here. Preserve Windows-only `winreg` and isolate Serde derive and quick-xml serialisation from graphics.

### Build and test reference

Used a fresh `git archive` of `Cargo.toml`, `Cargo.lock`, `.cargo`, `src` and `examples` in `base/` with its own empty target and the existing Cargo package cache. Repeat with workspace members included after extraction. PowerShell wall time for `cargo build --locked` in the dev profile (opt-level 1, dependencies 3, static Bevy linkage) was 214.40 s clean, 0.41 s unchanged and 7.99 s incremental after appending a whitespace-only line to `src/main.rs`. One sample per condition. Compare like edits in Phase 8.

- Passed the Phase 8 workspace commands for formatting, all-target checking, tests and documentation. 91 library tests, three binary tests and three doctests passed.
- All six ignored tests passed separately. Ran the three Phase 8 application test commands and `cargo test --lib measure_catalogue_interiors -- --ignored --nocapture`. Coverage includes installed grid transitions, F12 overlay exclusion, headless startup, coloured edges and catalogue failure recovery.
- **Existing lint failures** — `cargo clippy --workspace --all-targets -- -D warnings` exited 101. Both `apply_selection` and `update_results` in `src/plugins/viewer/ui/search.rs` take eight arguments against the Clippy threshold of seven. Track separately from regressions.

### Installed catalogue and captures

Steam discovery scanned 641 XML files, skipping eight non-model roots and 366 models without sticks. All 267 candidates loaded, with 556 clips and 3,382 frames. The selected model was `soldier_agent_female`. Keep the existing unbound and duplicate binding diagnostics, including `costume_lizard`.

In the isolated dev copy, timed three fresh `installed_catalog_and_grid` processes from test entry through source registration (211.43, 131.27, 133.59 ms) and through first selected external character (884.38, 764.18, 774.81 ms total). The **774.81 ms median** includes discovery, app setup, loading and updates without a GPU. Across all three runs the 267 point vectors had 562,443 elements and 562,443 capacity at 32 bytes each, 17,998,176 retained bytes and zero spare bytes.

All **290 PNGs** matched their corresponding archived Phase 8 outputs byte for byte. Used `cargo dev -- --render` and the isolated F12 test with square target sizes and a file copy before temporary directory cleanup. For the CLI parity fixture use the bundled Christmas model as `media/packages/vanilla/models/agent.xml` and animations as `media/packages/vanilla/soldier_animations.xml` under the override root. Use `--model agent --animation "dancing, flossing" --distance 101.735 --target 5,28.5,0` at time zero. Catalogue export peaked at one cached geometry.

Each row gives the SHA-256 of its local `<set>.sha256` manifest. Sort by path in Windows PowerShell, write uppercase SHA-256, two spaces and the relative path with forward slashes per line (UTF-8 without BOM, CRLF including the last line). `images.csv` records individual hashes and comparisons. The CLI and F12 manifests include different filenames.

| Set | Files and settings | Manifest SHA-256 |
| --- | --- | --- |
| all | 267 × `all/<stem>.png`, 256 × 256, `--all-models` defaults | `8025149DDA6659C7666C5E19477CA896D2EA94724601DF378E49FE45B860B55C` |
| loop | 6 × `loop/0001.png` through `0006.png`, costume_panda running, 10 FPS, 256 × 320 | `4F61C8ACF1FF0DC1A64BF173E99768028EBDA362EAA7F7B73827DE7BF919573F` |
| one | 11 × `one/0001.png` through `0011.png`, costume_panda throwing self over, 20 FPS, 320 × 256 | `C67F1C3E16479048ADA9B8FBD7FB1D2D12D7ACE0B20648AE135181FD1ACB316A` |
| cli | `cli512.png`, `cli1024.png`, `cli2048.png` | `78566D1D22ADDDBF7B51D14A3BE72E7DB7C04445985579DD693552867C0B61A1` |
| view | `view512.png`, `view1024.png`, `view2048.png` | `69A221CC893408D276625312A874A6DA81B870A6CF9E12058BA77693607AF363` |

### LAB BENCH reference

Built with `cargo build --release --locked` (ThinLTO, four codegen units). Ran `target/release/animatrwr.exe --benchmark --standard` twice in fresh processes before the clean build. Both used the full Faces grid, `running`, sticks off, 800 × 600, AutoNoVsync, 120 warmup frames, ten cycles and 30 settling frames. Timings are median / P95 in milliseconds. Transitions cover five frames.

| Scenario | Samples per run | Run 1 | Run 2 |
| --- | ---: | ---: | ---: |
| Cold entry | 1 | 128.556 | 134.680 |
| Playing | 500 | 15.724 / 18.147 | 15.812 / 17.574 |
| Paused | 500 | 8.589 / 9.274 | 8.548 / 9.796 |
| Warm entry | 10 | 48.591 / 49.963 | 48.580 / 49.779 |
| Exit | 10 | 12.120 / 13.894 | 12.131 / 14.558 |

Both runs recorded 267,000 playing and zero paused material writes. Faces retained 522,838 of 562,443 points (7.04% removed). The initial Disabled agent contributed 2,009 additional cached points and 216,972 bytes. First and last grids held 268 entries, 268 misses, 191 meshes, 268 buffers and 45,291,456 estimated payload bytes including the agent. Hits rose from zero to 2,680. This estimate excludes allocator and driver overhead.

Windows process counters in MiB sampled externally on each `geometry_cache` line. Each cell gives working set / private bytes / cumulative peak working set through that sample. The first two samples occur 60 frames into warmup. The final two occur seven frames into each transition, early in settling. Use the same boundaries for comparison. The cache stayed stable while process memory grew. These samples cannot establish a leak or measure GPU residency.

| Snapshot | Run 1 | Run 2 |
| --- | ---: | ---: |
| Single | 347.47 / 519.61 / 347.47 | 347.60 / 518.44 / 347.60 |
| First grid | 393.03 / 576.21 / 398.42 | 394.71 / 580.34 / 398.47 |
| Tenth exit | 427.42 / 616.96 / 427.42 | 433.32 / 628.23 / 433.32 |
| Tenth re-entry | 428.52 / 617.46 / 428.52 | 433.84 / 628.23 / 433.84 |

Two additional Standard runs sampled the final report after all 30 settling frames in the full grid. Working set / private bytes / peak through the report were **432.54 / 624.30 / 432.54 MiB** and **430.12 / 619.80 / 430.12 MiB**. Playing median / P95 was 15.354 / 17.660 ms and 15.496 / 17.067 ms respectively. All four runs completed. See `bench1.log` through `bench4.log` and the corresponding `driver` and `memory` logs.

## Phase 2 — Workspace and rwr_data

- [x] Introduce the workspace and shared dependencies. Add member packages as they become buildable.
- [x] Extract XML structures, root detection, independent domain data, validation and diagnostics. Use temporary application adapters to keep the existing renderer working.
- [x] Test sparse IDs, malformed references, duplicate and unbound voxels, more than 17 sticks, omitted alpha, frame sorting, aliases and non-finite timing.
- [x] Add a Rust example accepting model and animation paths. Print source counts, validated relationships and diagnostics without Bevy.

**Step 1 evidence** — Cargo metadata confirmed `animatrwr` as the sole and default member of the resolver 3 workspace. Bevy, quick-xml and Serde inherit workspace declarations. The app retains its Bevy features. The lockfile and profiles are unchanged. Formatting, locked all-target workspace checks, locked workspace tests (97 passed, six ignored) and `cargo dev --locked -- --help` passed.

**Step 2 evidence** — [rwr_data](../../../crates/rwr_data/src/lib.rs) owns root detection, raw documents, resolved models, animation sets, diagnostics and frame-size checks. Strict validation checks all references. The temporary adapters retain the renderer's constraint limit and defer shared frame-size checks to catalogue selection. The crate depends directly on quick-xml and Serde only. Its isolated tests, documentation and strict Clippy passed, as did workspace formatting, all-target checking and tests (97 passed, six ignored). The separate installed grid test matched Phase 1 with 267 models, 556 clips and 45,291,456 cached geometry bytes.

**Checkpoint B** — Inspect real files and verify the isolated dependency tree contains no Bevy packages.

Seven [validation tests](../../../crates/rwr_data/tests/validation.rs) passed. Workspace formatting, all-target checking, tests (104 passed, six ignored) and strict Clippy for `rwr_data` passed. `cargo tree -p rwr_data --locked` contained no Bevy packages.

Run the [inspection example](../../../crates/rwr_data/examples/inspect.rs) from the workspace root.

```powershell
cargo run -p rwr_data --example inspect -- src/assets/soldier_agent_female_xmas.model src/assets/soldier.animations
```

The bundled pair matched at 15 particles, 2,009 bound voxels and 13 frames. The installed `costume_lizard.xml` and `soldier_animations.xml` matched at 15 particles across 556 clips and 3,382 frames. Inspection preserved all 1,392 voxels and identified one unbound voxel and one duplicate assignment.

## Phase 3 — bevy_rwr_assets

- [x] Extract typed assets, consuming conversions, skeleton preparation, loader registration and `RwrAssetPlugin`. Retire the temporary parser adapters.
- [x] Exercise all three extensions, wrong roots, missing files, unsupported first bindings, duplicate bindings and malformed input.
- [x] Compare point order, colour, bone assignments, capacities, skeleton metadata, animation timing and rendered references against Phase 1.
- [x] Check independent compilation without GPU rendering and compare conversion allocations and retained memory.

**Checkpoint C** — Review asset and image parity before changing discovery.

Repeated the Phase 1 capture commands and square F12 fixture in an isolated copy. All 290 PNGs matched the five reference manifests byte for byte. See `target/workspace-refactor/phase3/images.csv`. The installed grid test reproduced 45,291,456 geometry bytes. Formatting, workspace checks, documentation, 106 workspace tests (six ignored) and strict asset-crate Clippy passed. After the image comparison, the final conversion guard for callers using shorter constraint ranges was verified against the same full catalogue dump. Registration tests cover both automatic installation and reuse of explicitly registered assets.

The [asset plugin](../../../crates/bevy_rwr_assets/src/lib.rs) owns the three loaders. Existing application imports re-export the same types and functions. Isolated `cargo test -p bevy_rwr_assets --locked` passed eight unit tests and the [AssetServer integration test](../../../crates/bevy_rwr_assets/tests/loaders.rs). The normal dependency tree excludes Bevy rendering, PBR, WGPU and windowing.

Compared isolated dev builds of `3b75b81` and the Phase 3 working tree under `target/workspace-refactor/phase3/`. Both ran the same temporary `examples/measure.rs` over sorted, preloaded XML. All 267 model debug dumps including point capacities, ordered colours, bone assignments and rest metadata, plus 556 clips and sorted alias mappings, matched byte for byte. Combined SHA-256 was `980195ED7899226B36670CA22FA08CA0DC9A0F04409DA245710698ED38A18CFF`.

| Parser heap measurement | Phase 1 | Phase 3 |
| --- | ---: | ---: |
| Allocation and reallocation calls | 3,870,899 | 3,872,808 |
| Cumulative requested bytes | 251,402,848 | 247,042,482 |
| Peak live bytes | 19,127,821 | 19,127,506 |
| Retained bytes | 19,049,281 | 19,010,689 |

The counting allocator measured from immediately before parsing through retaining the converted catalogue, excluding XML input, preallocated result slots and dump formatting. Reallocations count the full requested size. Calls increased by 0.05%, peak live bytes stayed nearly unchanged and retained storage fell by 38,592 bytes. These are Rust allocation requests, separate from process and GPU memory.

## Phase 4 — rwr_catalog

- [x] Extract [discovery](../../../crates/rwr_catalog/src/discovery.rs), Windows-only dependencies, file indexing and model and clip resolution. Preserve manual overrides, candidate ordering and skip diagnostics.
- [x] Move [shared loading](../../../crates/rwr_catalog/src/integration.rs) behind the optional Bevy feature. Separate loaded catalogue data from application selection and fallback.
- [x] Exercise discovery without Bevy, source registration, absent installations, incomplete scans, ambiguous names, incompatible files and partial failures.
- [x] Verify full viewer loading, selective single-model requests and bounded catalogue export. Test both feature configurations separately.

**Checkpoint D** — Reconcile discovery with the baseline and review external, embedded and headless loading.

The [catalogue index](../../../crates/rwr_catalog/src/lib.rs) stores ordered source-relative paths and resolves complete stems. For custom sources migrate `DiscoveredRwrFiles` literals to `DiscoveredRwrFiles::new(models, animations)` and read through `models()` and `animations()`. This keeps the index consistent. The viewer owns preferred selection and fallback. Photographrwr retains renderability checks and per-model eviction.

Both `cargo test -p rwr_catalog --no-default-features` and `cargo test -p rwr_catalog --features bevy` passed, including strict Clippy in each configuration. The default dependency tree contains no Bevy. The [mixed catalogue test](../../../crates/rwr_catalog/tests/catalog.rs) published one compatible model once and counted one malformed, one wrong-root and one incompatible candidate. Workspace formatting, all-target checking, documentation and 109 tests passed. All seven ignored tests passed separately.

The standalone installed test reproduced the 641 XML scan with eight other roots and 366 models without sticks. Both loading paths found 267 models and 556 clips. The tool counted 562,443 bound voxels and the viewer selected `soldier_agent_female` with unchanged grid cache payload. Embedded F12 and selective request checks passed. The Phase 1 catalogue export and six-frame panda loop (requested as `Costume_PANDA` and `RUNNING`) matched all 273 PNGs byte for byte. Catalogue export peaked at one cached geometry. See `target/workspace-refactor/phase4/comparison.csv` and adjacent logs.

## Phase 5 — Runtime interfaces

- [x] Establish component ownership, ordered spawn sets and narrow public APIs within the current package before moving the runtime.
- [x] Replace private system ordering, direct cache field access and viewer-specific configuration. Preserve cache statistics for tests across crate boundaries.
- [x] Expose pose, bounds and snapshot interfaces. Test same-frame spawning, failed loads, paused cross-fades, loop restart, F5 changes and F12 capture.

**Checkpoint E** — Run the viewer, grid and headless checks before extracting the plugin.

The [runtime](../../../crates/bevy_voxel_anim/src/lib.rs) owns character components. Existing application imports remain available. Mesh sharing is optional and independent of per-character hollowing. Both capture paths use [VoxelDraws and VoxelSnapshot](../../../crates/bevy_voxel_anim/src/snapshot.rs) to validate paired geometry. F12 freezes the evaluated uniforms and transforms while headless framing reads the billboard extent.

Workspace formatting, all-target checks, documentation and 111 tests passed. All seven ignored tests passed separately. The new tests cover same-update preparation from `Configure`, pose and world bounds, F5 during a paused blend with a fixed clock and grid-wide filter changes. The installed grid retained 45,291,456 geometry bytes for 267 models plus the single-view variant. The six Phase 1 panda running frames matched byte for byte. Logs and captures are under `target/workspace-refactor/phase5/`. Strict Clippy reported only the two Phase 1 search UI argument-count findings.

## Phase 6 — bevy_voxel_anim

- [x] Extract components, messages, spawning, animation, skinning, geometry, bounds, materials and the embedded WESL shader.
- [x] Move independent unit tests and use local fixtures. Keep installed-catalogue measurements and application integration tests at the root.
- [x] Add a documented prelude and a standalone playback example loading bundled assets without the catalogue, viewer or Steam.
- [x] Test asset plugin registration exactly once, shader loading, bone layout, culling, geometry reuse and source eviction.

**Checkpoint F** — Run standalone playback and inspect the plugin's dependency tree.

`cargo run -p bevy_voxel_anim --example playback` printed 20 poses from the [two-bone example](../../../crates/bevy_voxel_anim/examples/playback.rs) at 100 ms intervals without a window or GPU. The tip moved from (0, 4, 0) to (2, 2, 0) and back towards the starting point. `cargo tree -p bevy_voxel_anim` showed only Bevy, `bevy_rwr_assets` and `bytemuck` as direct dependencies. The tree excludes catalogue discovery, registry access via `winreg`, Winit, UI and export dependencies.

`cargo test -p bevy_voxel_anim` passed 31 checks in isolation, including loading the embedded shader through both material stages. Workspace formatting, all-target checks, documentation and strict plugin Clippy passed. All 112 regular workspace tests and seven separately run ignored tests passed, including F12, GPU capture and the installed 267-model grid. The application retains its import bridge until Phase 7.

## Phase 7 — Application migration and documentation

- [x] Finish migrating consumers, examples and doctests. Remove obsolete compatibility re-exports and legacy imports from `src/systems.rs`.
- [x] Document the new imports, plugin ordering, features, validation semantics and loading strategies in the [migration guide](../../../docs/workspace-migration.md) and crate docs.
- [x] Update the [README](../../../README.md) and affected agent skills. Preserve archived plans as historical records.

| Previous API | Migration destination |
| --- | --- |
| `animatrwr::parsing` | `rwr_data` for source and validated data, `bevy_rwr_assets` for prepared assets |
| `animatrwr::discovery` and shared catalogue APIs | `rwr_catalog` with the Bevy feature for asset integration |
| `animatrwr::assets` | `bevy_rwr_assets` |
| `animatrwr::VoxelAnimPlugin`, playback components and runtime systems | `bevy_voxel_anim` |
| Viewer and Photographrwr APIs | Root application library |

**Checkpoint G** — Verify documented examples and existing Cargo aliases, CLI workflows and controls.

Both README Rust examples compiled against the workspace. The XML inspector confirmed 2,009 bound voxels and 15 particles per frame for the bundled soldier. The independent playback example ran successfully. `cargo dev -- --help` and `cargo rel -- --help` produced identical help. The six `costume_panda` running frames at 10 FPS and 256 × 320 matched Phase 1 byte for byte. See `target/workspace-refactor/phase7/` for the CLI output, frames and test logs.

Formatting, all-target workspace checks, Rustdoc, 113 regular tests and seven separately run ignored tests passed, including the installed grid, F12 and headless GPU checks. Strict workspace Clippy reported the two existing argument-count findings in `apply_selection` and `update_results`.

## Phase 8 — Final verification

- [x] Run workspace checks and isolated package checks below. Compare lint results with Phase 1 and resolve new failures.
- [x] Verify dependency isolation, one compatible Bevy version, public documentation and independent examples.
- [x] Compare render references, playback, transitions, catalogue loading, F12, PNG alpha and sequence timing. Reconcile all exported model names and verify bounded cache growth.
- [x] Repeat the [LAB BENCH workflow](../../skills/benchmark-lab-bench/SKILL.md) and [export checks](../../skills/photographrwr/SKILL.md). Review live viewer and grid behaviour with `cargo dev`.
- [x] Compare build times, loading, peak and retained memory, geometry and frame timing. Investigate material regressions and record limitations.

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

### Verification results · `b5fa16f`

Evidence is under `target/workspace-refactor/b5fa16f/`. The comparison uses [Phase 1](#phase-1--architecture-and-baseline) and the same Windows machine, RTX 5070 Ti, Vulkan driver 617.42 and 3XS-Overclock power plan.

**Checks** — Workspace formatting, all-target checking, documentation, 113 regular tests and seven separately run ignored tests passed. Both examples and every isolated package test passed, including both catalogue feature configurations. Strict Clippy still reports only the baseline eight-argument functions in `src/plugins/viewer/ui/search.rs` at lines 284 and 460.

**Dependencies** — The workspace resolves one Bevy version, 0.20.1. The isolated data and default catalogue trees exclude Bevy. The asset crate excludes the renderer. The runtime excludes installation discovery, `winreg`, Winit, UI and PNG export. See `checks.txt`, `tree*.log` and `duplicates.log`.

### Build and catalogue loading

Repeated the Phase 1 dev build procedure with the workspace members included in a fresh archive. One sample per build condition limits precision.

| `cargo build --locked` | Original | Workspace |
| --- | ---: | ---: |
| Clean | 214.40 s | 207.06 s |
| Unchanged | 0.41 s | 0.55 s |
| Whitespace edit to `src/main.rs` | 7.99 s | 7.12 s |

Discovery again scanned 641 XML files, skipped eight other roots and 366 models without sticks, and loaded 267 models with 556 clips and 3,382 frames. The viewer selected `soldier_agent_female`. The standalone inspector agreed on 562,443 bound voxels. In the isolated viewer test, point capacity equalled length at 32 bytes per point, retaining 17,998,176 bytes with zero spare capacity. At first external selection the XML collection was empty and typed storage held 268 models including the embedded fallback. No second source catalogue persisted.

The three fresh workspace processes took 275.10, 213.28 and 206.15 ms through discovery and 992.84, 934.06 and 927.14 ms through first selection. The median total exceeded Phase 1's 774.81 ms. To check whether the difference followed the code, the original and current instrumented test binaries then ran six times each in interleaved fresh processes. Median discovery / total was 204.76 / 947.28 ms for the original and 203.90 / 924.09 ms for the workspace. The historical slowdown also affected the original build. These timings include app setup and updates without a GPU. See `build.txt`, `probe*.log` and `pair*.log`.

### Rendering and playback

- All 290 PNGs matched the five Phase 1 SHA-256 manifests byte for byte. Each image decoded at the expected dimensions in RGBA with transparent, partially covered and opaque pixels. The 267 distinct catalogue stems matched all 267 outputs, with zero failures and one cached geometry at peak.
- The panda running loop at 10 FPS and one-shot at 20 FPS produced six and eleven contiguous frames respectively. Tests covered loop seams, endpoints, clip speed, paused blends, grid transitions and F5 changes. The isolated F12 test matched CLI output at 512, 1024 and 2048 pixels and verified overlay exclusion.
- Six of eight live viewer images differed from an older local outline set by 2–105 pixels. Fresh captures from the exact Phase 1 revision resolved the discrepancy. All eight views matched pixel for pixel in two runs per revision and again with `cargo dev --example outline_references`. The example enters the grid via X and captures fixed paused poses. The user checked interactive `cargo dev` at Checkpoint G on the same application code.

### Standard LAB BENCH

Repeated the Phase 1 full-grid workload with fresh release processes. Each used 267 models, Faces, `running`, 800 × 600, AutoNoVsync, sticks off, 120 warmup frames, 500 samples per playback state, ten cycles and 30 settling frames. Each timing pair is median / P95 in ms. Cold entry is one sample. Transitions cover five frames.

| Run | Revision | Cold | Playing | Paused | Warm entry | Exit |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | Workspace | 134.326 | 15.834 / 16.860 | 8.562 / 9.359 | 49.406 / 51.082 | 11.882 / 14.286 |
| 2 | Workspace | 128.722 | 16.112 / 17.921 | 8.580 / 9.455 | 49.259 / 54.855 | 12.751 / 13.135 |
| 3 | Workspace | 174.178 | 21.680 / 23.853 | 10.985 / 12.658 | 62.072 / 66.134 | 14.399 / 16.336 |
| 4 | Workspace | 135.014 | 17.160 / 18.518 | 9.098 / 9.908 | 52.052 / 53.857 | 12.628 / 15.369 |
| 5 | Original | 135.239 | 15.512 / 16.591 | 8.450 / 9.430 | 49.082 / 51.899 | 12.398 / 13.680 |
| 6 | Workspace | 127.000 | 15.935 / 17.497 | 8.575 / 9.380 | 48.679 / 54.095 | 12.195 / 14.598 |
| 7 | Workspace | 132.586 | 15.702 / 16.608 | 8.536 / 9.450 | 47.838 / 49.451 | 11.651 / 14.218 |
| 8 | Original | 133.447 | 15.507 / 16.597 | 8.200 / 9.098 | 47.355 / 49.179 | 12.062 / 12.596 |

Run 3 slowed across all scenarios. To investigate, runs 5–8 bracketed two workspace runs with a rebuild of the original `3b75b81` archive. The only manifest addition to the archive was an empty workspace table to isolate it from the parent workspace. The large slowdown did not recur. The two workspace playing medians remained 0.19–0.43 ms above the original pair. This small sample cannot rule out a modest regression or explain the outlier. All runs are included. Neither revision consistently met a 16.67 ms P95 across the original and repeat measurements.

**Cache** — All eight runs reproduced the reference counters exactly. The grid retained 522,838 of 562,443 points. Cache hits rose from 0 to 2,680 while misses stayed at 268. Meshes stayed at 191, buffers and entries at 268, and geometry at 45,291,456 bytes including the single-view variant. Each run recorded 267,000 playing writes and zero paused writes.

### Process memory

Each cell shows working set / private bytes / cumulative peak working set in MiB at the same log boundaries as Phase 1.

| Snapshot | Workspace run 1 | Workspace run 2 |
| --- | ---: | ---: |
| Single | 347.75 / 518.67 / 347.75 | 347.91 / 517.77 / 347.91 |
| First grid | 393.42 / 580.25 / 398.64 | 394.83 / 575.25 / 398.50 |
| Tenth exit | 433.29 / 625.97 / 433.29 | 412.29 / 595.89 / 412.29 |
| Tenth re-entry | 434.67 / 627.35 / 434.68 | 413.30 / 596.64 / 413.30 |

After all settling frames, workspace runs 3, 4, 6 and 7 measured 410.10 / 594.43 / 410.10, 410.62 / 592.47 / 410.62, 430.12 / 617.79 / 430.12 and 411.97 / 595.61 / 411.97 MiB. Original runs 5 and 8 measured 413.28 / 595.59 / 413.28 and 411.39 / 593.98 / 411.39 MiB. Both revisions show variation across runs. Process counters rose after the first grid even with a stable cache, as in Phase 1. These readings cannot isolate allocator retention, driver allocations or GPU residency.

## Review log

Record the revision, commands, output locations, findings and decision at each checkpoint. Keep generated captures and build measurements under `target/workspace-refactor/` outside version control.

| Review | Revision | Evidence and decision |
| --- | --- | --- |
| A · Baseline | `3b75b81` | [Phase 1 evidence](#phase-1--architecture-and-baseline) · 290 matching PNGs, 267 models, 556 clips, four Standard runs. Two pre-existing Clippy findings. Baseline approved for extraction. |
| B · Data | `50dc5cf` plus tests and example | Installed and bundled files verified with the standalone inspector. No Bevy dependencies. Approved. |
| C · Assets | `67d9d25` plus Phase 3 changes | All 267 models, 556 clips and 290 images matched Phase 1. Independent loader tests passed. User verified `cargo dev` and approved Checkpoint C. |
| D · Catalogue | `6affe37` plus Phase 4 changes | Independent discovery, installed grid, embedded fallback and headless exports verified. User confirmed `cargo dev` and approved Checkpoint D. |
| E · ECS | `a0f08ca` plus Phase 5 changes | Viewer, installed grid, F12 and headless checks passed. User verified playback, F5, LAB BENCH and F12 with `cargo dev` and approved Checkpoint E. |
| F · Plugin | `ecd4a95` plus Phase 6 changes | Standalone playback and dependency isolation verified. GPU and catalogue checks passed. User verified `cargo dev` and approved Checkpoint F. |
| G · Migration | `0120474` plus Phase 7 changes | Imports, documentation, examples, aliases and capture checks verified. User verified `cargo dev` and approved Checkpoint G. |
| H · Verification | `b5fa16f` | All reference images, dependency boundaries and catalogue ownership verified. Cache counters matched. See timing variation and existing Clippy findings above. User approved Checkpoint H. |

## Future possibilities

- Add XML writing and editing once requirements for preserving unknown fields, comments and formatting are clear.
- Extend discovery to mod packages and multiple asset roots. Define collision and override behaviour using real installations.
- Explore independent pose sampling or alternative renderers when a second consumer needs them. Keep playback and skinning in the Bevy plugin for this migration.
- Extract a separate `bevy_rwr_catalog` package if the integration grows enough to warrant its own release cycle. Evaluate publishing and independent versioning separately.
