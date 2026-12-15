# animatrwr

A Bevy viewer for voxel character models and skeletal animations. `VoxelAnimPlugin` loads the model and animation asset types, builds character render entities, and updates animation and materials.

## Run

If Rust is not installed, install the Rust toolchain from [rustup.rs](https://rustup.rs/) and follow its instructions. Then open a terminal in this project folder and run:

```sh
cargo run
```

The viewer searches for the Steam installation of Running With Rifles and loads compatible vanilla character models with `soldier_animations.xml`. On Windows it checks the Steam registry entry and library manifests. If the game is not found or no compatible model/animation pair can be loaded, it starts with the bundled soldier assets.

To specify the game directory manually (also useful on non-Windows platforms):

```sh
cargo run -- --rwr-dir "C:/path/to/Running With Rifles"
```

## Export an animation with Photographrwr

From the repository root, render a numbered sequence of transparent PNGs. This example needs the installed game's panda model and a graphics adapter. Use a fresh directory for each sequence so old frames cannot extend a shorter animation.

```powershell
cargo run --release -- --render --model costume_panda --animation running --sequence --fps 30 --yaw 45 --pitch 30 --fov 15 --output ./renders/panda
```

To convert the PNGs, use Windows PowerShell 5.1 or PowerShell 7 with `ffmpeg` and `ffprobe` on PATH. Choose an [FFmpeg build](https://ffmpeg.org/download.html) with the encoder for your output format. The [conversion script](scripts/Convert-Sequence.ps1) chooses the format from the filename.

```powershell
.\scripts\Convert-Sequence.ps1 -InputDir ./renders/panda -Output ./renders/panda.webp -Fps 30
.\scripts\Convert-Sequence.ps1 -InputDir ./renders/panda -Output ./renders/panda.gif -Fps 30
.\scripts\Convert-Sequence.ps1 -InputDir ./renders/panda -Output ./renders/panda.mp4 -Fps 30
```

| Format | Encoder | Defaults |
| --- | --- | --- |
| Animated WebP | `libwebp_anim` | Lossless, transparent edges, infinite playback |
| GIF | `gif` | Solid `#1a1a1e`, shared palette, infinite playback |
| MP4 | `libx264` | Solid `#1a1a1e`, H.264, one pass, no audio |

- **Timing** — Match `-Fps` (default 30) to the render rate. Frames must start at `0001.png` with no gaps and have identical dimensions. Exporting without `--fps` gives authored keyframes, which the converter plays at equal intervals. GIF rounds delays to hundredths of a second, so 25 FPS is exact and 30 FPS is approximate.
- **Background** — Add `-Background white` or `-Background '#263238'` to composite any format over a solid colour. Quote hexadecimal colours in PowerShell. MP4 pads odd widths or heights by one pixel on the right or bottom.
- **Playback** — For WebP and GIF, `-Loop 3` plays three times, `-Loop 1` plays once and `-Loop 0` repeats forever.
- **Existing files** — Add `-Overwrite` to replace an existing animation after successful encoding. The converter leaves the PNGs untouched.

## Portable Windows build

Run `cargo build --release` and distribute just `target/release/animatrwr.exe`. The executable embeds the billboard shader, fallback model and animation. It needs no `assets/` directory and still discovers installed RWR content at launch. Rebuild after editing the shader.

## Viewer controls

| Key | Action |
| --- | --- |
| `A` / `D` | Orbit left / right |
| `Q` / `E` | Orbit up / down |
| Right mouse button | Orbit with pointer movement |
| `W` / `S` | Zoom in / out |
| `N` or `Right Arrow` | Switch to the next animation clip |
| `P` or `Left Arrow` | Switch to the previous animation clip |
| `F` | Search models and animations. In LAB BENCH, search animations only and apply the selection to the whole grid. Scroll with the wheel or Page Up/Down, jump with Home/End, click to select, or press Esc to close. |
| `X` | Toggle the all-model stress test |
| `F5` | Cycle voxel hollowing through Disabled → Faces → Neighbours → Disabled. X restores Disabled for single characters and Faces for LAB BENCH. Search and timed benchmarks disable F5. |
| `V` | Toggle VSync (on by default). The setting carries between the single-character viewer and interactive LAB BENCH. Automated benchmarks keep VSync off. |
| `Space` | Pause or resume playback, or replay a finished clip |
| `L` | Toggle Loop Mode for one-shot clips (off by default). Enabling it restarts finished one-shot clips. |
| `,` | Step backward by 1/30 second and pause |
| `.` | Step forward by 1/30 second and pause |
| `G` | Toggle stick skeleton visualization |
| `K` | Select the previous compatible vanilla model |
| `M` | Select the next compatible vanilla model |
| `B` | Toggle bind-pose rendering to diagnose skinning |
| `C` | Toggle between model colors and bone colors |
| `H` | Toggle the HUD |

Changing clips cross-fades from the current pose over 0.2 seconds. The same key controls apply to every spawned character, with each character cycling through its own animation asset.

In stress-test mode, all discovered models are arranged on a grid and animated together. The free camera uses right mouse to look, WASD to move, Q/E to move vertically, Shift to move faster, and the mouse wheel to change movement speed. Press `X` again to return to the selected model.

The voxel counter below FPS shows GPU points followed by source points. It counts each spawned character once, including off-screen grid characters. The viewer removes a point only when all 26 neighbouring cells contain a voxel attached to its bone. Models with the same retained point count share a billboard mesh. Each model keeps its own point buffer. The standalone `VoxelAnimPlugin` uses full geometry so custom scales and billboard sizes can reveal interior detail.

## Benchmark LAB BENCH

**Contributors and coding agents should use Quick by default** for routine development, optimisation and regression checks. Use Standard for formal measurements, investigations that need more samples or an explicit request. Compare runs with matching presets and conditions.

| Preset | Release command | Warmup frames per stage | Samples per playback state | Grid cycles |
| --- | --- | ---: | ---: | ---: |
| Quick (default) | `cargo run --release -- --benchmark` | 30 | 250 | 3 |
| Standard | `cargo run --release -- --benchmark --standard` | 120 | 500 | 10 |

Both presets require RWR. Append `--rwr-dir "C:/path/to/Running With Rifles"` for a manual installation. Leave the window visible and avoid keyboard and mouse input until the viewer prints its CSV summary and exits. The HUD shows the preset, current stage and progress below the FPS counter.

The benchmark uses the normal grid camera, all compatible models, the `running` clip, an 800×600 window and `AutoNoVsync`. Keep the machine, driver, display settings and model count the same between runs. The renderer log identifies the GPU.

To measure the cost of the G overlay, repeat the run with `cargo run --release -- --benchmark --sticks`. The summary includes `sticks=true` when enabled. Sticks use the evaluated pose, including cross-fades, and share transformed joints between connected lines.

Use `cargo run --release -- --benchmark --partial-grid` to test frustum culling. The camera moves to 30% of its normal distance from the grid centre while the full catalogue continues animating. Omit the flag for a full-grid measurement. Both presets support combining `--partial-grid` and `--sticks`.

- Playing and paused results measure wall time between successive application updates, including any wait for rendering. Each state has its own warmup. The paused pose is at time zero.
- Entry and exit results measure the **total time over five frames** starting with the X toggle. The single `first_entry_5_frames` sample includes initial grid geometry creation. Subsequent cycles sample warm entry and exit with 30 settling frames after each measurement. For both presets, nearest-rank P95 is the slowest observed transition in each direction. Use Standard for closer investigation of transition timings.
- Compare the median and 95th percentile in milliseconds for each scenario. Lower is faster. Repeat runs to check whether a difference exceeds normal variation.
- `material_writes` counts Bevy material modification events across both passes during the measured frames. A static paused grid should report zero. This counts changed assets, not individual GPU transfers.
- The `geometry_cache` lines report cumulative hits and misses, generated meshes and buffers, and the number of retained model entries. Point counts and the percentage removed cover each cached model once, even when the viewer returns to a single character. Compare `first_grid` and `last_grid` to check for new allocations. Payload bytes estimate a single copy of the vertex, index and point data. CPU and GPU copies, allocator overhead and materials affect actual memory usage.

## Plugin setup

`VoxelAnimPlugin` now installs only the loaders, character spawning, playback and rendering. If you previously relied on its viewer controls, add `ViewerPlugin` too. It provides the camera, keyboard controls, picker, HUD, demo character and stress test. Remove any separate registration of `setup_scene` and the orbit and free camera plugins when using it.

```rust
use animatrwr::{ViewerPlugin, VoxelAnimPlugin, plugins::viewer::configure_rwr_source};
use bevy::prelude::*;

fn main() {
    let mut app = App::new();
    configure_rwr_source(&mut app, None);
    app.add_plugins((DefaultPlugins, VoxelAnimPlugin, ViewerPlugin::default())).run();
}
```

Call `configure_rwr_source` before `DefaultPlugins` for Steam discovery. Omit the call to use the embedded character only. Bind-pose and bone-color overrides now live in `VoxelRenderSettings`. The viewer manages search state internally.

### Animation without the viewer

`VoxelAnimPlugin` embeds its billboard shader. One `Camera3d` on the default layer renders both coloured voxels and outlines using the same depth buffer. The viewer switches this camera between orbit and free movement.

When migrating from the two-camera setup, remove the outline camera, restore normal colour clearing and drop any layer 1 routing used for outlines. The character spawning API is unchanged.

In `SkinnedUniforms`, `outline_offset` expands each side of the billboard by 0.2 world units. The separate `outline_depth_offset` moves only the outline depth 2.5 world units away from the camera. This keeps the silhouette width fixed while allowing deeper overlaps to show internal contours. Update old struct literals by replacing `_pad: 0` with `outline_depth_offset: 2.5`.

The renderer caches a rest-pose bounding box for each occupied bone. Each frame it transforms those boxes with the evaluated skin matrices and combines them once per character. Each render pass gets extra room for its camera-facing billboard corners in world units. Characters with singular or sheared transforms stay visible without frustum culling.

Characters using the same model and hollowing mode share an immutable mesh and point buffer. Each keeps its own materials and playback state. The viewer builds each variant on first use and retains it while the source model stays loaded. Once Bevy delivers a model change or removal event, future spawns and filter switches rebuild the geometry.

Press Space to pause and F5 to compare variants at the same pose. The SPECIAL section shows the active filter. Disabled shows only the GPU voxel count. Faces and Neighbours also show the source count and the percentage of source voxels removed across all spawned characters, for example `Voxels: 522,838 gpu / 562,443 src (7.04%)`.

Add `VoxelAnimPlugin` to the app alongside Bevy's `DefaultPlugins`. Load model and animation handles, then call `spawn_voxel_character` from a system that has `Commands`:

```rust
use animatrwr::{spawn_voxel_character, VoxelAnimPlugin};
use animatrwr::assets::{VoxelAnimationAsset, VoxelModelAsset};
use bevy::prelude::*;

fn main() {
    App::new()
        .add_plugins((DefaultPlugins, VoxelAnimPlugin))
        .add_systems(Startup, spawn_character)
        .run();
}

fn spawn_character(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0., 28., 100.).looking_at(Vec3::Y * 28., Vec3::Y),
    ));
    let model: Handle<VoxelModelAsset> = asset_server.load("models/agent.model");
    let animations: Handle<VoxelAnimationAsset> = asset_server.load("animations/agent.animations");

    spawn_voxel_character(
        &mut commands,
        model,
        animations,
        "walking",
        Transform::IDENTITY,
    );
}
```

The helper returns an entity immediately and queues the character while its assets load. Once both are ready, the plugin creates the skeleton and render passes. It is safe to call the helper for multiple characters with different model handles, animation handles, clips, and transforms.

If an asset fails to load, a clip is missing or a model has no renderable voxels, the plugin stops polling and records the reason on that entity. Use `Query<(Entity, &VoxelSpawnFailed), Added<VoxelSpawnFailed>>` to handle each failure once and despawn the entity when you no longer need it.

`AnimationPlayer::play_clip` switches clips at runtime and accepts a blend duration in seconds. The plugin writes an `AnimationFinished` message when playback stops at a one-shot boundary.

## Code guide

- `src/plugins/voxel_anim/` handles spawning, clip evaluation, billboard meshes and materials. The update order is Controls → Spawn → Animate → UploadMaterials → DebugDraw.
- `src/plugins/viewer/` owns the catalog, selection, camera controllers, stress test, gizmos and UI. Input runs in mode, search and shortcut order.
- `src/assets/` defines runtime assets and loaders. `src/parsing/` reads XML and validates references. `src/skeleton.rs` builds rest and animated bone frames.

Run `cargo doc --no-deps --document-private-items --open` to browse the source documentation and `cargo test` to run the headless tests and Rustdoc examples.

### Rendering checklist

With RWR installed, run `cargo test --lib installed_catalog_and_grid -- --ignored --nocapture` to test the installed catalog without opening a window. Set `RWR_DIR` to the installation directory for this test if Steam detection is unavailable.

For visual checks, start the viewer with `cargo run`.

- Check `soldier_agent_female`, `costume_bat` and `costume_panda` for complete limbs, correct colors and outlines, and no stray point at the origin.
- Check orbit, zoom, clip transitions, pause, frame stepping, and the G/B/C overlays. Confirm model changes retain the selected clip.
- Press F and click both the text and the empty area of a result. Check that the HUD stays behind the picker.
- Toggle X repeatedly. Check the grid, free camera, FPS, playback continuity and return to the selected character.
- Launch with `cargo run -- --rwr-dir missing-directory` to check the embedded Xmas model and flossing clip.
