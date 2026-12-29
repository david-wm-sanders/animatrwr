# Build the rotating cube example

Copy this directory, including `.cargo/`, `assets/` and `Cargo.lock`, outside any parent workspace. Run Cargo from the copy so it picks up the local alias. The [simulation](crates/simulation/src/lib.rs) is plain Rust. The [host](src/lib.rs) adds Bevy scheduling. The [desktop binary](src/main.rs) adds a rotating cube, pause control and settings dialog.

```sh
cargo check --locked -p simulation
cargo test --locked -p simulation
cargo check --locked -p pause_host --features desktop
cargo test --locked --workspace
cargo test --locked --workspace --features desktop
cargo build --locked -p pause_host --features desktop
cargo build --locked --release -p pause_host --features desktop
cargo clippy --locked --workspace --all-targets --features desktop -- -D warnings
cargo fmt --all --check
```

Expect seven default tests including the [ordering checks](tests/ordering.rs). Enabling `desktop` adds fifteen tests covering [input and UI](src/tests.rs), [locale selection and recovery](src/language.rs) and [persistence](src/settings/tests.rs). Tests use temporary settings directories and run without opening a native window.

For an interactive check, run `cargo run --locked --features desktop` or [`cargo dev`](.cargo/config.toml). The window starts at 800 × 600. The [development profile](Cargo.toml) omits debug information to reduce build storage. Remove that override for source-level debugging.

1. Press and hold Space. The cube should stop once. Release, then click the shortcut badge to resume.
2. Tab to Pause. Look for keyboard focus and help, then press Space once. The button should offer Resume.
3. Tab to Settings and press Space. The dialog owns Tab and Space. Try clicking outside it. Rotation must stay paused.
4. In a debug build choose expanded English. Close with Esc. Expect focus back on Settings, an expanded Resume caption and the same paused cube.
5. Resume, preview 180°/s and Cancel. The original rate should return without rewinding. Apply a new rate, restart, then Reset and Apply to inherit the embedded default.
6. Copy only the debug and release executables to an empty directory, giving them distinct names. Launch each from that directory. Both should show the cube, labels and settings. Only the debug picker should offer expanded English. The release build filters that choice even if its translations remain embedded.

The [settings adapter](src/settings.rs) reads `./cube-settings.toml` in the working directory. It writes only on an explicit speed edit followed by Apply. Use an isolated copy for manual checks. The optional environment variable `CUBE_SPEED` temporarily overrides [the default](assets/defaults.toml) and any saved speed. Use whole degrees per second from 0 to 360. Applying an untouched dialog leaves the file alone. An explicit edit replaces the temporary rate for the current session. Unset the variable before testing restart.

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

Verified with Rust and Cargo 1.100.1 on `x86_64-pc-windows-msvc` using the MSVC linker, Windows SDK and cached dependencies (`--offline`). The lockfile resolves Bevy and Feathers 0.20.1, Enhanced Input 0.27.2 and bevy_fluent_typed 0.5.0. Debug and release builds linked. A separate offscreen check rendered both profiles at 800 × 600. On Linux, select a window backend such as `--features desktop,bevy/x11` or `--features desktop,bevy/wayland` and provide the corresponding system libraries. Verify each target separately.
