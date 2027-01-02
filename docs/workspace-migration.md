# Migrating from the original animatrwr library

Existing vanilla commands still work. The viewer, LAB BENCH and Photographrwr now share [package selection](../README.md#packages-and-workshop). Rust consumers import the crates that own the data and systems they use. The root application still provides [the viewer and Photographrwr](../src/plugins/).

## Choose dependencies

The workspace uses Bevy 0.20.1. The libraries are local path dependencies. For example, a Bevy project next to this checkout can animate its own files with these dependencies.

```toml
[dependencies]
bevy = "0.20.1"
bevy_rwr_anim = { path = "../animatrwr/crates/bevy_rwr_anim" }
```

Adjust paths relative to your manifest. Add each crate you import directly. Use the same Bevy version across the host and plugins so components and resources share type identities.

| Task | Dependency | What to enable |
| --- | --- | --- |
| Inspect or validate XML | `rwr_data` | No Bevy dependency |
| Discover installed files or resolve model stems | `rwr_catalog` | Default features, independent of Bevy |
| Load typed Bevy assets without rendering | `bevy_rwr_assets` | Bevy asset support and `RwrAssetPlugin` |
| Spawn and animate characters | `bevy_rwr_anim` | The plugin supplies rendering dependencies. The host chooses windowing and camera setup. |
| Register the installed catalogue with Bevy | `rwr_catalog` | Add `features = ["bevy"]` to this dependency |
| Use the interactive viewer or PNG exporter | `animatrwr` | Use the root package and the [viewer setup](../README.md#plugin-setup) |

## RWR playback and point cloud rendering

The former `bevy_voxel_anim` package is now `bevy_rwr_anim`. Update the dependency key and path, Rust imports, Cargo package selectors and feature forwarding. The crate version remains 0.5.7. To migrate the manifest first and keep existing Rust imports temporarily, use this dependency **instead of** the entry above.

```toml
bevy_voxel_anim = { package = "bevy_rwr_anim", path = "../animatrwr/crates/bevy_rwr_anim" }
```


Keep `VoxelPlaybackPlugin` for CPU tools. For a rendered character install `VoxelAnimPlugin` once. It includes playback and reuses an existing `AnimatedPointCloudPlugin`. Hosts can keep the same spawn helpers, `VoxelSpawnSet`, `VoxelAnimSet` and buffered completion messages. The RWR adapter selects `RwrLayout` (17 matrices).

- Use `VoxelGeometryCache`, `BoneBounds` and `BoneColorOverride` for RWR data. The adapter stages poses and updates bone colours before rendering. Read the resulting `SkinnedUniforms` after `VoxelAnimSet::UploadMaterials`.
- Use `VoxelDraws::snapshot` for frozen captures and `BillboardCapture` for camera-specific completion. Existing low-level consumers can still import `PointAllocation`, `BillboardBuffers`, `BillboardDraw` and `VoxelBindGroups` through the adapter. These names share the renderer's types.
- For procedural inputs use [bevy_animated_pointclouds](../crates/bevy_animated_pointclouds/examples/) directly. Register layouts before app finish. Shader imports use `bevy_animated_pointclouds::` regardless of which plugin installed the renderer.

## Replace imports

The old `animatrwr::systems`, `components` and `parsing` modules have been removed. The old paths below are relative to `animatrwr::`.

| Old path or symbol | New path |
| --- | --- |
| `parsing` XML records | `rwr_data::xml` |
| `parsing::{parse_voxel_model, parse_animation_asset}` | `bevy_rwr_assets::{parse_voxel_model, parse_animation_asset}` |
| `assets`, `components::{VoxelPoint, MAX_BONES}` | `bevy_rwr_assets` |
| `discovery` | `rwr_catalog::discovery` |
| `catalog`, viewer source configuration, `systems::DiscoveredRwrFiles`, Photographrwr's `PendingSelection` | `rwr_catalog::integration` with the `bevy` feature |
| `plugins::voxel_anim`, runtime plugin, system sets and spawn helpers from the root or `systems` | `bevy_rwr_anim` |
| Player, transition, skeleton, model and animation handles, spawn failure and completion message | `bevy_rwr_anim::components` |
| Root and viewer render settings and cache | `bevy_rwr_anim::{VoxelRenderSettings, VoxelGeometryCache}` |
| `systems::{SkinnedBillboardMaterial, SkinnedUniforms}` | `bevy_rwr_anim::{BillboardBuffers, SkinnedUniforms}` on render children. See [custom voxel bind groups](#custom-voxel-bind-groups). |
| `components::AnimationViewer`, `systems::{DemoCharacter, setup_scene}` | `animatrwr::plugins::viewer` |
| `ViewerPlugin`, `plugins::photographrwr` | Remain in `animatrwr` |

For common playback imports use `bevy_rwr_anim::prelude`. Qualify `bevy_rwr_anim::components::AnimationPlayer` when Bevy's own animation features are enabled. The runtime `AnimationSet` component holds a Bevy asset handle. The separate `rwr_data::AnimationSet` owns validated clips and frames.

## Choose how to read files

**Particle metadata.** Code constructing `rwr_data::xml::ParticleXml` directly must now supply `inv_mass: Option<f32>`, `name: Option<String>` and `body_area_hint: Option<i32>`. Use `None` for omitted XML attributes. Both model validation paths retain these fields in particle order. An explicitly empty name stays `Some("")`. Empty or unparseable numeric attributes cause an XML error. The renderer continues to use the same rest positions and directed sticks.

**Inspect source data.** Decode with `ModelXml::from_xml` or `AnimationsXml::from_xml` from `rwr_data::xml`. Inspect authored order before calling `validate()`, which consumes the records. For strict validation in one step use `rwr_data::Model::from_xml` and `rwr_data::AnimationSet::from_xml`, then call `clips.compatible_with(&model)`.

- Model validation resolves particle IDs, checks references and retains all sticks, unbound voxels and repeated assignments. Empty binding groups now load with an empty `voxel_refs` list, preserving group order after optimisation. Inspect `diagnostics` and `first_bindings` for ambiguous data.
- Animation validation checks finite timing and requires nonempty clips and frames with one common particle count. Frames are sorted by time. Clip comments and zero-based decimal indices are playback keys.
- The Bevy parsers use `validate_constraints(MAX_BONES)` and `validate_timing()`. The first assignment wins even when outside the 17-stick rendering limit. Only bound points within that limit reach the renderer. The catalogue checks frame sizes and model compatibility during loading. Custom loaders should check compatibility too.

**Load your own Bevy assets.** Add `VoxelAnimPlugin` after `DefaultPlugins`. It registers `RwrAssetPlugin` once if absent. For asset-only use, install `RwrAssetPlugin` after `AssetPlugin`. Load `.model` and `.animations` as typed handles or load `.xml` as `RwrXmlAsset` and match its variant. The runtime embeds its shader. The viewer owns the fallback soldier and animation.

**Keep a single root.** Without Bevy, `Catalog::discover` returns the vanilla installation root and an index. Join that root to paths from `models()` and `animations()` for filesystem reads. Use `Catalog::new` for your own ordered paths. The Bevy resource `DiscoveredRwrFiles` aliases this index. Existing `configure_rwr_source` and `try_configure_rwr_source` callers can keep the single `rwr://` source.

## Migrate to multiple roots

**Filesystem tools** can use `rwr_catalog` without Bevy. Call `discovery::DiscoveryOptions::discover`, then `PackageIndex::new(&roots)`. Use `packages()` for inventory. Folder keys identify packages even when display metadata is missing or malformed. Resolve one roster and library with `index.resolve("game/vanilla.winter", Some("game/vanilla"))`. Passing `None` requires a local library. Use the returned `AssetLocation` for each file, since model and animation roots can differ. For viewer-compatible validation without a GPU, enable the `bevy` feature and use `integration::check_package`.

**Bevy hosts** should replace the single-source registration with one `integration::PackageRequest` **before** installing `DefaultPlugins` or `AssetPlugin`. Propagate `SelectionError` so the caller can handle a missing package separately from an ambiguous name.

```rust
use bevy::prelude::App;
use rwr_catalog::{SelectionError, integration::PackageRequest};

fn configure_winter(app: &mut App) -> Result<(), SelectionError> {
    let request = PackageRequest {
        package: Some("game/vanilla.winter".into()),
        animations_from: Some("game/vanilla".into()),
        ..Default::default()
    };
    request.configure(app)
}
```

- Set `request.discovery` when constructing the request to override the install, replace automatic Workshop directories or add named roots. Use `PackageRequest::default()` for vanilla. Propagate explicit selection errors. The [viewer example](../README.md#plugin-setup) handles ordinary startup failure with the bundled character.
- `RegisteredRoots` keeps `rwr://` for the installation and registers additional sources up front. Use `RegisteredRoots::resolve` for later switches. `ActivePackage` records the selected keys and animation origin. Keep generated source names internal.
- In a package selection, model paths are relative to the package's `models/` folder. Use `CatalogAssets` to route requests. Cache by full Bevy asset path including source. Matching stems can identify different files.
- `CatalogLoading::replacement` can reuse accepted typed handles. Pending entries use `CatalogInput::Xml` or `CatalogInput::Shared`. Keep the current `LoadedCatalog` alive until the replacement passes validation. Discard cancelled or failed replacements and release obsolete handles after publishing a successful switch.

Photographrwr accepts a `PackageRequest` through `run_headless_package` and processes catalogue models one at a time. Package policy stays in the host and catalogue crates. Standalone animation and rendering need no Steam installation or package resources.

## Upgrade bevy_voxel_anim to 0.2.0

The spawning API is unchanged. Remove the experimental `compact-mesh` and `shared-poses` features from manifests and build commands. Both changes now apply to every build, including standalone plugin hosts.

| Previous dependency | How to migrate |
| --- | --- |
| `SkinnedUniforms::bones` | Read `SkeletonData::skin_matrices` on the character root after `VoxelAnimSet::Animate`. Skinning bypass uploads identity matrices while leaving the evaluated skeleton available. |
| `SkinnedBillboardMaterial::uniforms` | Query `SkinnedUniforms` on the character's single render child. Remove `outline_mode` from struct literals. Add `BoneColorOverride(bool)` on that child to override global bone colours, or remove it to resume following the global flag. |
| Custom `SkinnedBillboardMaterial` literals | Supply `BillboardBuffers` with a `PointAllocation` and pose table handle on each child. Group 3 reads the point page at binding 0 and pose table at binding 1. Each pose row stores 17 model-space skin matrices. |
| Custom render child tags | Reserve `MeshTag` on the billboard child for the row index. Put application identifiers on the root or use a separate component. Despawning a character frees its row for reuse. |
| Reading `Mesh::ATTRIBUTE_POSITION` | Use the source model for rest positions and the plugin's animated bounds for culling. The 0.2.0 compact mesh stored a packed attribute at location 1. The [shared index buffer](#shared-index-buffer) now supplies that value directly. |
| Prepass or shadow consumers | The billboard draw writes main-pass depth but skips prepass textures and shadow maps. Other materials keep their own pass settings. |

Both instances share a character's matrices, including when several characters use the same model at different times. A change to any row uploads the populated range of the table. A fully unchanged pose table needs no upload. A frozen capture copies the selected row so playback and row reuse can continue independently.

Each character uses one of up to 65,536 pose rows. A smaller GPU buffer or storage binding limit reduces that capacity. A full table reports `VoxelSpawnFailed` on the pending root. Released rows can be reused. `MeshTag` still holds the plain row number. Extraction rejects values above 65,535 before combining the row with the bone colour flag and outline depth bias. The point offset remains a full 32-bit index.

`SkinnedUniforms::outline_color` remains a linear RGBA `Vec4`. The GPU receives the same RGBA8 encoding as voxel colours. Each channel is clamped to 0 through 1 and rounded to the nearest multiple of 1/255. Default opaque black stays exact. Use byte-aligned values for predictable custom colours, including alpha.

### Cloud instance storage table

Group 2 binds one read-only [cloud instance table](../crates/bevy_animated_pointclouds/src/render/instances.rs) with a 64-byte stride. Each live or frozen render child has a slot shared across views. Slots survive temporary culling. The renderer uploads the populated span when it creates or replaces the GPU buffer. With the same buffer, it writes adjacent changed rows together and skips instance writes when the packed records are unchanged. Bone matrices update independently. The vertex stage requires three storage bindings for instances, points and poses, plus one when Bevy stores visibility ranges in a storage buffer.

Three full-precision affine rows include translation and retain non-uniform scale, reflection and shear. The remaining four words hold the following data.

| Byte offset | Contents |
| --- | --- |
| 48 | Outline colour in linear RGBA8 |
| 52 | Pose slot in bits 0–15, bone colours in bit 16 and non-negative binary16 outline depth bias in bits 17–31. The shader restores a zero sign bit. |
| 56 | Point offset within the page |
| 60 | Main width in the low 16 bits and outline width in the high 16 bits |

Keep supplying world units as `f32` in `SkinnedUniforms`. The renderer computes `point_size` and `point_size + 2 * outline_offset` and stores each in tenths of a world unit using IEEE binary16. To migrate separate main and outline widths, set `point_size` to the main width and `outline_offset` to `(outline_width - point_size) / 2`. The depth bias stays in world units. Widths can still include fractional tenths. The default widths of 1.5 and 1.9 and the default depth bias of 2.5 round-trip exactly. Custom values may round. Culling and camera fitting use the decoded values.

Positive widths saturate to approximately 0.0000061 through 6,550.4 world units. Outline bias saturates to 0 through 65,504. Culling and framing use the larger of the two rounded widths. A non-positive width or non-finite effective dimension skips the draw and snapshot capture returns an error.

## Checked voxel positions

`VoxelPoint.position` now requires a `VoxelPosition` with integer coordinates in `-256..=255`. The animation plugin re-exports the types from `bevy_rwr_assets`. Validate signed coordinates before any conversion to floating point. Use `position.as_ivec3()` for grid operations and `position.as_vec3()` for transforms. Skeleton particles and animated poses retain floating-point precision.

```rust
use bevy::prelude::LinearRgba;
use bevy_rwr_anim::{VoxelPoint, VoxelPosition, VoxelPositionError};

fn point(x: i32, y: i32, z: i32) -> Result<VoxelPoint, VoxelPositionError> {
    Ok(VoxelPoint {
        position: VoxelPosition::new(x, y, z)?,
        color: LinearRgba::WHITE,
        bone_index: 0,
    })
}
```

Directly constructed points must reference an existing stick in the first 17. Invalid bindings fail character preparation before upload. For unrestricted XML coordinates use `rwr_data`.

## Migrate to typed errors

| Library | Upgrade | Main caller change |
| --- | --- | --- |
| `rwr_data` | 0.1.0 → 0.2.0 | Add a fallback arm when matching the [document error](../crates/rwr_data/src/error.rs). |
| `bevy_rwr_assets` | 0.1.1 → 0.2.0 | Replace parser and loader `io::Error` handling with [asset errors](#typed-asset-errors). |
| `rwr_catalog` | 0.1.0 → 0.2.0 | Propagate [catalogue errors](#typed-catalogue-errors) in place of strings and handle rejected models individually. |
| `bevy_voxel_anim` | 0.2.0 → 0.3.0 | Match [spawn and capture errors](#typed-animation-plugin-errors) before formatting. |

Match the cases your caller can act on. Keep a fallback for `#[non_exhaustive]` enums and return the original error when the caller cannot recover. For example, a model editor can select the faulty binding group directly. The indices are zero-based.

```rust
use rwr_data::Error;

fn missing_binding(error: &Error) -> Option<(usize, usize)> {
    match error {
        Error::MissingVoxel { group, voxel, .. } => Some((*group, *voxel)),
        _ => None,
    }
}
```

**Reporting.** Keep library diagnostics in English. Attach the package and file at the layer that knows them. Use `Display` once for the final detail. For instance, `rwr_data::Error::Xml` already displays its immediate source, `quick_xml::DeError`. Use [`Error::source()`](../crates/rwr_data/tests/validation.rs) for inspection. Appending every source's display text would repeat the XML message.

In the viewer, keep the typed failure until the UI chooses a translated message or a technical fallback. The standalone `hollowrwr` tool uses `anyhow` to add file-operation context at the command boundary. Library consumers need no new error-handling dependency.

## Typed asset errors

Replace checks for `io::ErrorKind::InvalidData` with matches on the parser's error type. Include a fallback arm for future variants.

| Entry point | Error handling |
| --- | --- |
| `parse_voxel_model`, `VoxelModelAsset::from_model` | Match `VoxelModelError::InvalidPosition { index, source }` for the original zero-based XML index, `source.axis` and `source.value`. Parsing can also return `VoxelModelError::Data` with the underlying `rwr_data::Error`. |
| `parse_animation_asset` | Match `rwr_data::Error` directly for XML and timing failures. Frame-size checks still happen during selection. |
| `.model`, `.animations` and `.xml` loaders | [`RwrAssetError`](../crates/bevy_rwr_assets/src/loaders.rs) separates stream I/O, UTF-8 decoding, unsupported roots, model conversion and animation validation. Inspect `Io(source)` for the original I/O error kind. |
| Bevy asset server | For `AssetLoadError::AssetLoaderError(loader)`, use `loader.path()` and `loader.error().downcast_ref::<RwrAssetError>()`. Missing files can fail in Bevy's reader before a loader runs. |

The `source` argument to `from_model` labels warnings. When calling the parsers directly, supply the path when reporting failures. Bevy already includes it in the loader diagnostic.

## Typed catalogue errors

Match the [catalogue errors](../crates/rwr_catalog/src/error.rs) directly. Keep a fallback arm for future variants and format errors when reporting them.

| Operation | What to handle |
| --- | --- |
| Discover roots, index packages or scan a catalogue | `DiscoveryError` retains paths and underlying I/O failures. |
| Resolve packages, libraries, models or clips | `SelectionError` distinguishes missing and ambiguous selectors. Each `AmbiguousPackage` candidate contains a physical path and all matching package keys, including aliases. |
| Load a selected pair | `CompatibilityError` identifies the failing file and package for read and parse failures. `Incompatible` gives both package keys and the actual and required particle counts. |

With the `bevy` feature, `check_package` returns `Result<PackageCheck, CompatibilityError>`. A checked package can still have rejected models. Each entry in `CompatibilityReport.rejected` pairs a path relative to the models directory with a [`ModelError`](../crates/rwr_catalog/src/integration/error.rs). For example, an editor can locate the out-of-range voxel and read the original coordinate.

```rust
use bevy_rwr_assets::{VoxelModelError, VoxelPositionError};
use rwr_catalog::integration::ModelError;

fn invalid_position(error: &ModelError) -> Option<(usize, &VoxelPositionError)> {
    match error {
        ModelError::Invalid(VoxelModelError::InvalidPosition { index, source }) => {
            Some((*index, source))
        }
        _ => None,
    }
}
```

For asynchronous loads, `CatalogAssets::request`, `selection_ready`, `take_animations` and `CatalogLoading::poll` return `CatalogLoadError` on failure. Read `CatalogLoading.rejected` for totals and `rejection_details` for individual failures, including after partial success.

`CatalogAssets::take_model` returns `ModelError` on failure. Update matches on `Incompatible` to include `required` alongside `actual`, or use `..`. Handle `Unavailable` when no recorded failure exists. Both `LoadFailed` variants retain Bevy's `Arc<AssetLoadError>`. Use the loader downcast above to inspect a parser failure.

## Typed animation plugin errors

`VoxelSpawnFailed.reason` now holds a [`VoxelSpawnError`](../crates/bevy_rwr_anim/src/error.rs). Keep observing `Added<VoxelSpawnFailed>` on the original character entity. A pending handle can still become ready later. A terminal failure removes the pending component and creates no render child. The host decides when to despawn the failed entity.

Match by reference and keep a fallback arm for new variants. For example, a full pose table can accept a new request after a character releases its slot.

```rust
use bevy_rwr_anim::{AllocationError, VoxelSpawnError, components::VoxelSpawnFailed};

fn full_pose_table(failure: &VoxelSpawnFailed) -> Option<u32> {
    match &failure.reason {
        VoxelSpawnError::Allocation(AllocationError::PoseTableFull { limit }) => Some(*limit),
        _ => None,
    }
}
```

`ModelLoad` and `AnimationLoad` retain Bevy's original `Arc<AssetLoadError>`. Use `failure.reason.to_string()` when a UI or CLI needs the diagnostic.

| Call | Error type | Useful context |
| --- | --- | --- |
| `TransportRange::new` | `TransportRangeError` | Both supplied angles in degrees |
| `VoxelDraws::snapshot` | `SnapshotError` | Draw count mismatch, missing pose slot or invalid appearance |
| `VoxelSnapshot::billboard_extent` | `BillboardError` | Invalid width or depth offset |
| `BoneBounds::world_corners` | `BoundsError` | Empty bounds or the bone with a non-finite transform or corner |

## Shared index buffer

The standard build uses one [shared index buffer](../crates/bevy_animated_pointclouds/src/render/shared_index_buffer.rs) per render device. Remove the experimental `c3` feature from manifests and commands. Run `cargo dev` for the viewer. Standalone hosts still add `VoxelAnimPlugin` after `DefaultPlugins` and use the same character spawn helpers.

| Previous API | How to migrate |
| --- | --- |
| `build_voxel_billboard_mesh`, `Mesh3d` or the experimental `BillboardMesh` on voxel children | Let the plugin prepare the draws. Query `bevy_rwr_anim::BillboardDraw` once per character and read `point_count`. Query `bevy_rwr_anim::VoxelCount` on the root to count a character once. |
| `components::SkinnedMeshInstance` | Use `components::SkinnedBillboard` for the live child’s skeleton and source model. The old name remains an alias. |
| `VoxelGeometryCache::with_shared_meshes()` | Remove the explicit insertion. The plugin initialises the cache and shares the index buffer automatically. |
| `VoxelGeometryCache::meshes_built()` or experimental `index_capacity()` | Read `shared_index_buffer_capacity()` in quads and `shared_index_buffer_bytes()` in bytes. Both are zero before allocation. `payload_bytes()` counts cached point records and the retained allocation once. |
| `VoxelSnapshot::mesh()` or experimental `geometry()` and `BillboardGeometry` | Use `point_count()` for the draw size and `points()` for the storage page ID. Compare `allocation()` for model range identity. Its `point_offset()` counts eight-byte records. `spawn_frozen` keeps the selected pose independent of live playback. |

Query `bevy_rwr_anim::BillboardBuffers` alongside `BillboardDraw` on live and frozen render children. Use `buffers.points` to compare allocations. The page ID alone can refer to multiple ranges of the same size.

`VoxelAnimPlugin` extracts a strong copy of the child's buffers. For Classic, given cloud instance slot `s`, one indexed draw uses instances `2*s` and `2*s+1`. The shader reads the cloud instance row with `instance_index >> 1`. The low bit selects the main layer (0) or outline (1). Both layers use the same point allocation, transform and pose slot.

The [opaque draw](../crates/bevy_animated_pointclouds/src/render/mod.rs) binds the shared index buffer at offset zero and uses a zero base vertex. The shader adds the model-local point number (`vertex_index >> 2`) to the allocation offset in the cloud instance record. The low two bits still select the corner. Each instance draws exactly `point_count()` quads from that allocation. A missing upload or out-of-bounds range skips the draw and its capture acknowledgement. The buffer uses 16-bit indices through 16,384 quads, then grows to 32-bit indices and retains that capacity until device replacement. Host meshes and skeleton overlays keep their regular Bevy mesh pipelines.

### Custom voxel bind groups

Remove queries for `MeshMaterial3d<SkinnedBillboardMaterial>` and resources for the old material assets. The plugin prepares group 3 directly from `BillboardBuffers`. Edit each child's `SkinnedUniforms` or `BoneColorOverride` for appearance. The existing `VoxelAnimSet::UploadMaterials` schedule label still orders pose uploads and appearance updates.

All visible characters using the same GPU point page and pose table share one group. Temporarily hidden draws retain their existing groups. The renderer drops unused groups and replaces bindings when either GPU buffer changes, even if its asset ID stays the same. Query `VoxelBindGroups` in the render world for the current group count and cumulative creations on that device.

Call `draws.snapshot(children)` on `VoxelDraws`. Use `snapshot.entity()` in place of `snapshot.entities()` for the live billboard ID. `snapshot.spawn_frozen(commands, layers)` returns a single frozen entity with its own one-row pose buffer and the original point allocation. Attach `BillboardCapture::new(entity)` to the intended render-world camera and check `submitted(entity)` on the following extraction. Despawn the frozen entity after readback. The skeleton overlay still uses Bevy materials.

## Migrate to full-detail rendering

The renderer packs every bound point in model order. Single view, LAB BENCH and captures use the same geometry.

| Previous API | How to migrate |
| --- | --- |
| `spawn_voxel_character_with_playback` with a final filter argument | Call `spawn_voxel_character_with_playback(&mut commands, model, animations, transform, playback)`. The simpler `spawn_voxel_character` call is unchanged. |
| `VoxelHollowing`, `CharacterHollowing` and `ViewerPlugin { hollowing: ... }` | Remove filter imports, components and switching systems. Register the unit struct `ViewerPlugin` in viewer apps. |
| `VoxelCounts::source`, `VoxelCounts::gpu` and `reduction_percent()` | Query `&bevy_rwr_anim::VoxelCount` on character roots. Sum the `usize` in `count.0` across these roots for a scene total. The renderer draws every bound point. |
| `VoxelGeometryCache::counts()` | Call `cache.point_count()` for a `usize` total across cached models, counting each asset once. |
| `surface_points` | Read the model's `points` directly. To optimise an XML copy offline, use [hollowrwr](../tools/hollowrwr/README.md) and load the result as a separate model. |

The cache holds one current point allocation per `AssetId<VoxelModelAsset>`. Repeated instances share points and retain independent pose slots. Modifying or removing an asset evicts its cache entry. Existing draws and frozen captures keep their original ranges alive, and the next spawn uses the updated model.

Keep the `PointAllocation` alive for as long as a draw or capture needs its points. A cloned page handle alone allows the range to be recycled. The pool keeps the packed eight-byte records for device recovery. On page growth, existing ranges retain their offsets and the renderer rebuilds the affected bind groups. The renderer waits for range uploads and validates the full range against the prepared page before acknowledging a capture.

`VoxelGeometryCache::payload_bytes()` reports the logical payload of current cache entries plus the shared index allocation. It excludes spare page capacity, retired ranges, the CPU recovery copy and transient buffers during growth. The LAB BENCH `buffers_built` field still tracks cumulative cache misses. Multiple misses can share one physical page.

## Schedule character systems

Choose one animation plugin. For rendering, use `VoxelAnimPlugin` and supply a camera or add `ViewerPlugin` for the demo scene and controls. For CPU playback, use `VoxelPlaybackPlugin` after `MinimalPlugins` and `AssetPlugin`. Both reuse an existing `RwrAssetPlugin` and accept the same spawn helpers. The returned entity starts pending and receives playback components or `VoxelSpawnFailed`.

Use public system sets in `Update` to order custom work.

1. Apply input in `VoxelAnimSet::Controls`.
2. Queue characters in `VoxelSpawnSet::Configure`. The nested `Geometry` and `Prepare` sets run next inside `VoxelAnimSet::Spawn`.
3. Read `SkeletonData` and `AnimationFinished` after `VoxelAnimSet::Animate`. The playback-only plugin retains the ordered extension sets and creates no render child.
4. With rendering enabled, apply appearance overrides before `UploadMaterials` and inspect the effective `SkinnedUniforms` afterwards. Use `DebugDraw` for overlays.

Rendered characters update their bounds in `PostUpdate` after transform propagation and before visibility checks. Keep the model handle alive to reuse cached geometry.

See the [bundled playback example](../crates/bevy_rwr_anim/examples/playback.rs), [XML inspector](../crates/rwr_data/examples/inspect.rs) and [workspace commands](../README.md#development).
