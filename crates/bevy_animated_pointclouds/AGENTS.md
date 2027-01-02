# Animated point clouds

Follow the [workspace agreements](../../AGENTS.md) and [renderer guide](README.md). This private crate owns GPU resources, drawing and render status. Keep asset discovery, animation clocks, rig conventions, settings and CLI parsing in consumers.

- Start with the [public entry points](src/lib.rs) and [example host](examples/common/mod.rs). Add one renderer per app. Keep provider registration independent of plugin order before app finish.
- For layout changes trace [packing](src/formats.rs), [registration](src/registry.rs), [embedded modules](src/shader_assets.rs) and [publication](src/render/submission.rs) together. Check stride, active joints and shader variants. Reject unsupported routes explicitly.
- Preserve lease identity through replacement, camera-local admission and independent transparency ordering. Reproduce failures with the smallest applicable [example](examples/) or [adapter fixture](../bevy_rwr_anim/src/render/).
- Run `cargo test --locked -p bevy_animated_pointclouds` and `cargo check --locked -p bevy_animated_pointclouds --examples --features static-cloud`. The adapter test harness also compiles private renderer probes. Check it after changing internals.
- Before GPU work read the [benchmark skill](../../.agent/skills/benchmark-lab-bench/SKILL.md). Use the [5D controls](../../.agent/plans/archive/plan_00027_point_cloud_render_strategies.md#5d--prove-standalone-consumers) for the examples and [5F](../../.agent/plans/archive/plan_00027_point_cloud_render_strategies.md#5f--verify-isolation-and-parity) for host parity. Compare like backends and distinguish ignored tests from executed checks.
