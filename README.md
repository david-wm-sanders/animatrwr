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

## Viewer controls

| Key | Action |
| --- | --- |
| `A` / `D` | Orbit left / right |
| `Q` / `E` | Orbit up / down |
| Right mouse button | Orbit with pointer movement |
| `W` / `S` | Zoom in / out |
| `N` or `Right Arrow` | Switch to the next animation clip |
| `P` or `Left Arrow` | Switch to the previous animation clip |
| `F` | Search and select a model or animation |
| `X` | Toggle the all-model stress test |
| `Space` | Pause or resume playback |
| `,` | Step backward by 1/30 second and pause |
| `.` | Step forward by 1/30 second and pause |
| `G` | Toggle stick skeleton visualization |
| `K` | Select the previous compatible vanilla model |
| `M` | Select the next compatible vanilla model |
| `B` | Toggle bind-pose rendering to diagnose skinning |
| `C` | Toggle between model colors and bone colors |

Changing clips cross-fades from the current pose over 0.2 seconds. The same key controls apply to every spawned character, with each character cycling through its own animation asset.

In stress-test mode, all discovered models are arranged on a grid and animated together. The free camera uses right mouse to look, WASD to move, Q/E to move vertically, Shift to move faster, and the mouse wheel to change movement speed. Press `X` again to return to the selected model.

## Use the plugin

Add `VoxelAnimPlugin` to the app alongside Bevy's `DefaultPlugins`. Load model and animation handles, then call `spawn_voxel_character` from a system that has `Commands`:

```rust
use animatrwr::{spawn_voxel_character, VoxelAnimPlugin};
use animatrwr::assets::{VoxelAnimationAsset, VoxelModelAsset};
use bevy::prelude::*;

app.add_plugins((DefaultPlugins, VoxelAnimPlugin));

fn spawn_character(mut commands: Commands, asset_server: Res<AssetServer>) {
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

The helper queues the character while its assets load. Once both are ready, the plugin creates the skeleton and render passes. It is safe to call the helper for multiple characters with different model handles, animation handles, clips, and transforms.

`AnimationPlayer::play_clip` switches clips at runtime and accepts a blend duration in seconds. The plugin writes an `AnimationFinished` message when a non-looping clip reaches its end.
