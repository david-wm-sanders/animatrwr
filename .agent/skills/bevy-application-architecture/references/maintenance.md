# Distribute and maintain the starter

## Start a project

Keep the whole skill directory together when sharing the guide. Its links resolve relative to the files in the bundle. The [cube workspace](../examples/foundation/README.md) is the maintained example.

1. Copy `examples/foundation/` to an empty directory outside any other Cargo workspace. Include dotfiles, the lockfile, build script and assets. Leave behind any local `target/` and `cube-settings.toml`.
2. Run the [build and test commands](../examples/foundation/README.md) from the new root before renaming packages. Cargo may need to download dependencies on the first build. The library and desktop checks exercise different feature sets.
3. Make one observable change. For example, add a Reverse action using the [ownership route](plugin-architecture.md#agent-guidance), translate its caption in both catalogues and test the direction of rotation through the keyboard and button.

Keep project-specific edits in the new project. Adapt the agent templates only when asked. Check their paths from the locations where they will be installed.

## Upgrade the bundle

The [verified toolchain and platform](../examples/foundation/README.md#check-the-feature-boundary) travel with the example. Record results there. A suggested Linux feature flag alone gives no evidence of a working Linux build. macOS and web also remain unverified.

- [ ] Record `rustc -Vv` and `cargo -V`. Start from a passing locked build. Change one compatible set of pins in the [manifest](../examples/foundation/Cargo.toml), update the lockfile deliberately and review its diff.
- [ ] Compare the three [feature trees](../examples/foundation/README.md#check-the-feature-boundary). Check the simulation alone, the minimal host and the desktop host. Confirm Bevy and Feathers agree and Enhanced Input registers in the intended schedule.
- [ ] Rebuild from a clean copy. Check [Fluent generation](../examples/foundation/build.rs), typed callers, both embedded catalogues and recovery from a missing translation. Confirm release language choices separately.
- [ ] Run the [decision tests](testing.md#run-the-example), workspace tests, formatting and strict Clippy with both feature sets. Check that a single input edge changes playback once and the simulation sees the change in the intended frame.
- [ ] Repeat the [interactive checklist](../examples/foundation/README.md) for focus, modal input, expanded text and saved speed. Run debug and release binaries from an empty directory to catch accidental asset dependencies.
- [ ] Export only tracked skill files from one reviewed revision. Unpack elsewhere, follow every relative link, copy the example out again and repeat the locked build and tests. Record the revision, verified targets and any checks still outstanding.
