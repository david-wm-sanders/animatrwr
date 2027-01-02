# bevy_msaa_oit

Experimental order-independent transparency for Bevy 0.20.1. Two translucent panes can cross each other in a single view and swap which one is in front within the same triangle. The plugin evaluates depth and colour separately at each of four MSAA samples.

This private workspace crate runs without the voxel plugin. The animatrwr viewer installs `MsaaOitPlugin` once. Cameras opt in individually with `MsaaOit`. The viewer adds it to eligible High and Ultra cameras by default, including interactive LAB BENCH. Use `--no-oit-fades` for a session without ordering. Timed benchmarks and export cameras stay opted out.

## Try the crossing

From the workspace root, build the [windowless example](examples/crossing.rs). It checks intersecting red and blue panes, an opaque occluder, deeper layers and failure handling. Separate cameras use ordinary Bevy sorting and Bevy's single-sample OIT as controls.

```powershell
cargo run --locked --release -p bevy_msaa_oit --example crossing
```

For supervised GPU runs use the [5B procedure](../../.agent/plans/archive/plan_00037_unified_transparency.md#5b-results).

## Add it to a scene

Install `MsaaOitPlugin` after Bevy's rendering plugins. Add `MsaaOit` to the camera and `MsaaOitParticipant` to each mesh that must share the ordering. Keep the CPU mesh data available.

```rust
use bevy::{camera::Hdr, prelude::*};
use bevy_msaa_oit::{MsaaOit, MsaaOitParticipant, MsaaOitPlugin};

fn glass(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>,
         mut materials: ResMut<Assets<StandardMaterial>>) {
    commands.spawn((
        Camera3d::default(), Hdr, Msaa::Sample4, MsaaOit::default(),
        Transform::from_xyz(0., 0., 5.),
    ));
    let pane = meshes.add(Rectangle::new(3., 2.5));
    for (angle, colour) in [(0.45, Color::linear_rgba(1., 0., 0., 0.5)),
                            (-0.45, Color::linear_rgba(0., 0., 1., 0.5))] {
        commands.spawn((
            Mesh3d(pane.clone()),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: colour, alpha_mode: AlphaMode::Blend,
                unlit: true, cull_mode: None, ..default()
            })),
            Transform::from_rotation(Quat::from_rotation_y(angle)),
            MsaaOitParticipant,
        ));
    }
}

fn main() {
    App::new().add_plugins((DefaultPlugins, MsaaOitPlugin))
        .add_systems(Startup, glass).run();
}
```

## What works

- Use a full-target HDR 3D camera with 4× RGBA16F colour and sampleable 4× Depth32Float. Keep Bevy's native OIT on a separate, single-sample camera.
- Use CPU-readable triangle lists with `Float32x3` positions and constant, unlit `StandardMaterial` base colour with `AlphaMode::Blend`. Textures, vertex colours, lighting, skinning, morphs, transmission and depth bias are outside the verified scope.
- Opaque depth occludes participants. Ordinary transparent draws stay in Bevy's phase and do not share the participant order. Include both panes if they intersect.
- The [experimental provider](src/experimental.rs) allows one additional source per render view. The [voxel provider](../bevy_animated_pointclouds/src/render/raster/fades.rs) can supply many independently fading characters through that one source. Adding a participating mesh interleaves its fragments with the character surfaces at each sample. The interface can change.

## Capacity and failures

The device needs fragment storage writes and atomics, multisampled depth reads and compute. The mesh path uses bindings 0–5, up to three storage buffers per stage and 8 × 8 workgroups. The live voxel provider adds two storage bindings for saved surfaces and actor descriptors. Check both buffer size and storage binding limits.

Mixed output uses 32 bytes per pixel plus 8 bytes, about 63 MiB at 1080p and 253 MiB at 4K per view. With only voxel participants, the provider draws directly over the scene and skips that output and the mesh pool. See [camera fades](../bevy_voxel_anim/docs/render-architecture.md#multiple-fades) for the separate cost of saved surfaces.

A 16 × 16 tile reuses the fragment pool. Its 32 KiB minimum reserves one record per sample. The 256 KiB default leaves space for 7,168 additional records shared across the tile. More than eight layers use exact replay. A dense tile can still exhaust the pool.

Inspect `MsaaOitDiagnostics::camera(entity)` after `PostUpdate` for configuration errors and `rendered(entity)` for the last completed render attempt. The latter can lag by several frames and stays unchanged without participating meshes.

- A rejected view keeps ordinary mesh draws. On usable attachments the provider can draw separately with degraded ordering.
- Overflow suppresses the entire participant overlay for that frame. Increase `fragment_pool_bytes` within device limits or opt out by removing `MsaaOit`.
- Large panes increase tile work. The [5G trial](../../.agent/plans/archive/plan_00037_unified_transparency.md#5g--per-view-output-reuse) retains one output per active view between consecutive frames at the same dimensions. The output is fully cleared before reuse. Allow for the old allocation to remain in flight on resize.
