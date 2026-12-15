# Migrating from the original animatrwr library

Viewer controls, CLI flags and output formats are unchanged. Rust consumers now import the crates that own the data and systems they use. The root application still provides [the viewer and Photographrwr](../src/plugins/).

## Choose dependencies

The workspace uses Bevy 0.20.1. The libraries are local path dependencies. For example, a Bevy project next to this checkout can animate its own files with these dependencies.

```toml
[dependencies]
bevy = "0.20.1"
bevy_voxel_anim = { path = "../animatrwr/crates/bevy_voxel_anim" }
```

Adjust paths relative to your manifest. Add each crate you import directly. Use the same Bevy version across the host and plugins so components and resources share type identities.

| Task | Dependency | What to enable |
| --- | --- | --- |
| Inspect or validate XML | `rwr_data` | No Bevy dependency |
| Discover installed files or resolve model stems | `rwr_catalog` | Default features, independent of Bevy |
| Load typed Bevy assets without rendering | `bevy_rwr_assets` | Bevy asset support and `RwrAssetPlugin` |
| Spawn and animate characters | `bevy_voxel_anim` | The plugin supplies rendering dependencies. The host chooses windowing and camera setup. |
| Register the installed catalogue with Bevy | `rwr_catalog` | Add `features = ["bevy"]` to this dependency |
| Use the interactive viewer or PNG exporter | `animatrwr` | Use the root package and the [viewer setup](../README.md#plugin-setup) |

## Replace imports

The old `animatrwr::systems`, `components` and `parsing` modules have been removed. The old paths below are relative to `animatrwr::`.

| Old path or symbol | New path |
| --- | --- |
| `parsing` XML records | `rwr_data::xml` |
| `parsing::{parse_voxel_model, parse_animation_asset}` | `bevy_rwr_assets::{parse_voxel_model, parse_animation_asset}` |
| `assets`, `components::{VoxelPoint, MAX_BONES}` | `bevy_rwr_assets` |
| `discovery` | `rwr_catalog::discovery` |
| `catalog`, viewer source configuration, `systems::DiscoveredRwrFiles`, Photographrwr's `PendingSelection` | `rwr_catalog::integration` with the `bevy` feature |
| `plugins::voxel_anim`, runtime plugin, system sets and spawn helpers from the root or `systems` | `bevy_voxel_anim` |
| Player, transition, skeleton, model and animation handles, spawn failure and completion message | `bevy_voxel_anim::components` |
| Root and viewer `VoxelHollowing`, render settings and cache | `bevy_voxel_anim::{VoxelHollowing, VoxelRenderSettings, VoxelGeometryCache}` |
| `systems::{SkinnedBillboardMaterial, SkinnedUniforms, build_voxel_billboard_mesh}` | Same names in `bevy_voxel_anim` |
| `components::AnimationViewer`, `systems::{DemoCharacter, setup_scene}` | `animatrwr::plugins::viewer` |
| `ViewerPlugin`, `plugins::photographrwr` | Remain in `animatrwr` |

For common playback imports use `bevy_voxel_anim::prelude`. Qualify `bevy_voxel_anim::components::AnimationPlayer` when Bevy's own animation features are enabled. The runtime `AnimationSet` component holds a Bevy asset handle. The separate `rwr_data::AnimationSet` owns validated clips and frames.

## Choose how to read files

**Inspect source data.** Decode with `ModelXml::from_xml` or `AnimationsXml::from_xml` from `rwr_data::xml`. Inspect authored order before calling `validate()`, which consumes the records. For strict validation in one step use `rwr_data::Model::from_xml` and `rwr_data::AnimationSet::from_xml`, then call `clips.compatible_with(&model)`.

- Model validation resolves particle IDs, checks references and retains all sticks, unbound voxels and repeated assignments. Inspect `diagnostics` and `first_bindings` for ambiguous data.
- Animation validation checks finite timing and requires nonempty clips and frames with one common particle count. Frames are sorted by time. Clip comments and zero-based decimal indices are playback keys.
- The Bevy parsers use `validate_constraints(MAX_BONES)` and `validate_timing()`. The first assignment wins even when outside the 17-stick rendering limit. Only bound points within that limit reach the renderer. The catalogue checks frame sizes and model compatibility during loading. Custom loaders should check compatibility too.

**Load your own Bevy assets.** Add `VoxelAnimPlugin` after `DefaultPlugins`. It registers `RwrAssetPlugin` once if absent. For asset-only use, install `RwrAssetPlugin` after `AssetPlugin`. Load `.model` and `.animations` as typed handles or load `.xml` as `RwrXmlAsset` and match its variant. The runtime embeds its shader. The viewer owns the fallback soldier and animation.

**Use an installation.** Without Bevy, `Catalog::discover` returns a root and an index. Join the root to paths from `models()` and `animations()` for filesystem reads. Use `Catalog::new` for your own ordered paths. The Bevy resource `DiscoveredRwrFiles` is an alias for this index. Replace direct field access with those methods.

Register the `rwr://` source **before** `DefaultPlugins` creates the asset server. Use `configure_rwr_source` for viewer fallback or `try_configure_rwr_source` to propagate discovery errors. The viewer loads the whole catalogue into `LoadedCatalog`. Photographrwr requests selected files or processes catalogue models one at a time. Transfer each loaded XML asset once and share typed handles between consumers.

## Schedule character systems

Add `ViewerPlugin` after `VoxelAnimPlugin` when using the viewer. It installs its own scene and camera controls. For independent playback, supply a camera and call `spawn_voxel_character`. The returned entity starts pending and receives playback components or `VoxelSpawnFailed`.

Use public system sets in `Update` to order custom work.

1. Apply input in `VoxelAnimSet::Controls`.
2. Queue characters and configure `CharacterHollowing` in `VoxelSpawnSet::Configure`. The nested `Geometry` and `Prepare` sets run next inside `VoxelAnimSet::Spawn`.
3. Read `AnimationFinished` after `VoxelAnimSet::Animate`. Inspect evaluated material data after `UploadMaterials`. Use `DebugDraw` for overlays.

Bounds update in `PostUpdate` after transform propagation and before visibility checks. Keep the model handle alive to reuse cached geometry. Changes or removal invalidate the affected entries for future spawns.

See the [bundled playback example](../crates/bevy_voxel_anim/examples/playback.rs), [XML inspector](../crates/rwr_data/examples/inspect.rs) and [workspace commands](../README.md#development).
