# Voxel animation agent guide

Use the [workspace agreements](../../AGENTS.md#working-agreements) and [crate Rustdoc](src/lib.rs). Keep package discovery, input and UI in the host.

## Playback and ordering

- For CPU playback add `VoxelPlaybackPlugin` after `MinimalPlugins` and `AssetPlugin`. For rendering add `VoxelAnimPlugin` after `DefaultPlugins`. The latter already installs playback. See the [standalone example](examples/playback.rs).
- [Spawning](src/spawn.rs) returns a pending root. Queue it in `VoxelSpawnSet::Configure`. When assets are ready, select a pose after `VoxelSpawnSet::Prepare` and before `VoxelAnimSet::Animate`.
- In `Update`, read the root's `SkeletonData` and buffered `AnimationFinished` messages **after** `VoxelAnimSet::Animate`. Use [public sets](src/schedule.rs) for ordering. [Animation](src/animation.rs) evaluates the pose even without a render child.
- With rendering, inspect `SkinnedUniforms` after `UploadMaterials`. Use `DebugDraw` for overlays. [World bounds](src/bounds.rs) follow transform propagation in `PostUpdate`.

## Follow the data

- Trace [pose uploads](src/poses.rs) and [appearance](src/appearance.rs) to [character records](src/render/characters.rs). Keep the render child's `MeshTag` reserved for the plugin.
- Follow [eight-byte points](src/point_buffer.rs) through the [point pool](src/point_pool.rs) and [shared index buffer](src/render/shared_index_buffer.rs). Check Rust packing, offsets, stride and [shader decoding](src/shaders/) together. Classify opacity before rounding alpha.
- Check the [renderer architecture](docs/render-architecture.md) for path eligibility, fallback and buffer ownership before changing a pass.

## First checks from the workspace root

The [standalone comparison](src/plugin_tests.rs) checks pose and completion after each update. The [integration test](tests/playback.rs) checks same-update ordering in a full plugin host, including the `DebugDraw` consumer. Run both for schedule changes.

```sh
cargo test --locked -p bevy_voxel_anim --lib standalone_matches_rendered_poses_and_completion_in_both_directions
cargo test --locked -p bevy_voxel_anim --test playback configured_character_reaches_debug_draw_and_visibility_in_one_update
```

For point layout start with `cargo test --locked -p bevy_voxel_anim --lib storage_records_match_shader_stride_and_color_order`.
Widen to the crate suite, examples and affected host tests for public contract changes. CPU checks alone cannot verify GPU output.
For shader or draw changes rebuild and use the [GPU supervisor workflow](../../.agent/skills/benchmark-lab-bench/SKILL.md) for GPU trials and the [capture guide](../../.agent/skills/photographrwr/SKILL.md) for image comparisons.
