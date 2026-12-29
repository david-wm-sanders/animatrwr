# Build the pause example

Copy this directory, including `.cargo/`, `assets/` and `Cargo.lock`, outside any parent workspace. Run Cargo from the copy so it picks up the local alias. The [simulation](crates/simulation/src/lib.rs) is plain Rust. The [host](src/lib.rs) adds Bevy scheduling. The [desktop binary](src/main.rs) adds a rotating cube, pause control and language dialog.

```sh
cargo test --locked --workspace
cargo test --locked --workspace --features desktop
cargo build --locked -p pause_host --features desktop
cargo clippy --locked --workspace --all-targets --features desktop -- -D warnings
cargo fmt --all --check
```

Expect four default tests including the [ordering checks](tests/ordering.rs). Enabling `desktop` adds six tests covering [input and UI](src/tests.rs) and [locale selection and recovery](src/language.rs). They dispatch keyboard messages to a window entity and trigger widget activation without opening a native window or drawing a frame.

For an interactive check, run `cargo run --locked --features desktop` or [`cargo dev`](.cargo/config.toml). The [development profile](Cargo.toml) omits debug information to reduce build storage. Remove that override for source-level debugging.

1. Press and hold Space. The cube should stop once. Release, then click the shortcut badge to resume.
2. Tab to Pause. Look for keyboard focus and help, then press Space once. The button should offer Resume.
3. Tab to Language and press Space. The dialog owns Tab and Space. Try clicking outside it. Rotation must stay paused.
4. In a debug build choose expanded English. Close with Esc. Expect focus back on Language, an expanded Resume caption and the same paused cube.

## Check the feature boundary

```sh
cargo tree --locked -p simulation -e normal
cargo tree --locked -p pause_host --no-default-features --depth 1 -f "{p} [{f}]"
cargo tree --locked -p pause_host --features desktop --depth 1 -f "{p} [{f}]"
```

The first tree should contain only the library. The second should show Bevy with just `std` and the simulation. The third includes the desktop dependencies. Check the host alone before adding other workspace members. A sibling building with Bevy defaults can hide a missing feature in a workspace build.

| Desktop responsibility | Features in this example |
| --- | --- |
| Window and scene | `bevy_winit` brings in window support. `bevy_scene` supports the `bsn_list!` scene. |
| Lit cube | `bevy_pbr` brings in lights, materials and the core render pipeline. The camera disables tonemapping so the example needs no lookup textures. |
| Label and theme | `bevy_ui_render`, `default_font` and `bevy_feathers` supply the UI renderer, built-in font and widgets. |
| Interaction | `ui_picking`, `bevy_input_focus` and `custom_cursor` support pointer, focus and cursor handling. The decorative label ignores picking. |
| Host integrations | Enhanced Input, system locale detection and typed Fluent. Compare `cargo tree --features desktop --depth 1 -e normal,build -f "{p} [{f}]"` with the manifest. The runtime uses `codegen`, the build dependency only `build`. |

Verified with Rust and Cargo 1.100.1 on `x86_64-pc-windows-msvc` using the MSVC linker, Windows SDK and cached dependencies (`--offline`). The lockfile resolves Bevy and Feathers 0.20.1, Enhanced Input 0.27.2 and bevy_fluent_typed 0.5.0. The desktop build was linked without launching it. On Linux, select a window backend such as `--features desktop,bevy/x11` or `--features desktop,bevy/wayland` and provide the corresponding system libraries. Verify each target separately.
