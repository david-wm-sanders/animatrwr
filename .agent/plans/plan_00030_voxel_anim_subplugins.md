# animatrwr — Is it time to split VoxelAnimPlugin?

**Status** — Proposed · Explore plugin boundaries before refactoring

[VoxelAnimPlugin](../../crates/bevy_voxel_anim/src/lib.rs) coordinates asset registration, spawning, playback, pose uploads, bounds and rendering. As [render strategies](plan_00027_point_cloud_render_strategies.md) evolve, would smaller Bevy plugins make these responsibilities easier to test and reuse? Where would private registration functions work just as well?

Start by tracing one character from a pending spawn to its first draw. Identify which systems need a render device, which resources they share and who owns their initialisation.

## Questions for the first review

- Could a host evaluate poses and receive animation events without installing the billboard renderer? What currently couples spawning to GPU resources?
- Should sub-plugins stay private behind `VoxelAnimPlugin`, or would hosts benefit from composing them directly?
- Who guarantees `VoxelSpawnSet` and `VoxelAnimSet` ordering, bounds updates before visibility checks and exactly one registration of shared resources?

Compare the smallest useful split with the existing module structure. Keep the default setup simple for both the viewer and Photographrwr.
