# Two-camera outline references

Captured at renderer revision `4b3b029` with the 267-model vanilla RWR catalogue.
The original images are preserved here. To reproduce the two-camera setup, use commit `02c2dde`, which added the capture example before the renderer changed. To compare today's single-camera renderer, run the same [capture example](../../examples/outline_references.rs) from the current repository root.
Leave the viewer controls untouched until it exits.

```powershell
cargo run --example outline_references --features bevy/dynamic_linking
```

Append `-- "C:\path\to\RunningWithRifles"` to supply the game directory manually.
The example writes fresh images to `target/outline-references/` and leaves these originals intact.
Use the same game files for comparisons. Different GPU drivers may change individual pixels.

The example enters LAB BENCH through the X shortcut with `running` paused at 0.100 s.
Both cameras use 4× MSAA at 800 × 600 physical pixels. The HUD and sticks are hidden.
Camera offsets below are relative to the target, with +Y up and the viewer's perspective projection.

| Image | Camera offset (X, Y, Z) | Inspect |
| --- | --- | --- |
| [Grid](grid.png) | (30, 9, 146) | The foreground character's right-hand edge loses its black contour over the brown figure behind it. |
| [Agent in front](agent-front.png) | (0, 0, 106) | Follow the agent's arm and shoulder across the panda. |
| [Panda in front](panda-front.png) | (0, 0, 106) | Follow the panda's left edge across the blue uniform. |
| [Close](close.png) | (0, 0, 82) | The forearm crosses the torso without an internal outline. Check the flat cap and uniform. |
| [Distant](distant.png) | (0, 0, 215) | Compare silhouette thickness and limb separation at smaller sizes. |
| [Oblique](oblique.png) | (57, 30, 58) | Inspect the sloping cap and shoulder for unwanted voxel seams. |
| [Side](side.png) | (84, 0, 7) | Compare the outer contour and bent knee. |
| [Crossed](crossed.png) | (-72, 0, 40) | The projected legs merge where one thigh crosses the other. |

The grid keeps the viewer's original 17-column layout at 65-unit spacing and targets (0, 25, 32.5).
All other views target (0, 26, 0). The pair places `soldier_agent_female` at X = −6 and
`costume_panda` at X = 6, both at Y = 0. The nearer character uses Z = 14 and the farther
character uses Z = −14. The single views place the agent at the origin. All roots retain
identity rotation and unit scale.
