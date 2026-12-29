# Choose a workspace boundary

Consider one command, `TogglePause`. Space and a button request it. The simulation changes once and the UI reads the result. Arrows below mean “depends on”. Brackets denote private modules.

| Pattern | Dependency diagram | Where the command goes |
| --- | --- | --- |
| A · One package | `app [controls] → [simulation] ← [ui]` | A private system consumes the request and changes local state. Start here for a small app with one consumer. |
| B · Thin host and library | `app [input, UI, persistence] → simulation` | A host system maps the action to a plain Rust operation. The library has no Bevy dependency. Use this when the same logic needs independent tests or a second host. |
| C · Feature plugins | `host → controls, simulation, HUD` and `controls → contracts ← simulation` | Controls publish a request, simulation consumes it, HUD observes the result. Share only types that cross real boundaries. |

For the rotating cube choose B. A window and a plain Rust test both drive the pause rule. Keep focus, keyboard input and file access in the host. A HUD that reads a simulation plugin's public state can depend directly on that plugin. A contracts crate earns its place if it prevents a cycle or serves several independent producers. Move unrelated policy back to its owner.

## Try the command

Run the [plain Rust example](testing.md#run-the-example). The `one_toggle` case describes the same behaviour for all three designs. In B the host handles focus and coalescing. Only the operation on the simulation state belongs in the library.

For a fresh B workspace, run these commands from an empty directory outside any parent workspace. Replace the generated library body when introducing the simulation.

```sh
cargo init --bin --name cube .
cargo new --lib crates/simulation
```

In the root `Cargo.toml`, keep the generated package and add the workspace table. Put the path dependency inside the existing dependencies table.

```toml
[dependencies]
simulation = { path = "crates/simulation" }

[workspace]
members = ["crates/simulation"]
```

Run `cargo test -p simulation` and `cargo tree -p simulation -e normal`. Expect the generated test to pass and no Bevy dependency. If the library pulls in UI code, trace the first normal dependency that imports it. Dependencies used by shipped code belong in normal dependencies. A harness used only by tests or examples can be a dev-dependency.

## Extract incrementally

1. Pin the current behaviour with a test. Check imports, re-exports, examples and `cargo tree -i <package>` for existing consumers.
2. Move one decision behind a small function. Extract a library if a second consumer or conflicting dependencies justify the boundary. Preserve the public path with a re-export where compatible.
3. For separate plugins, identify the writer and order the reader before moving registration. See [plugin contracts](plugin-architecture.md). Recheck the old behaviour with the actual downstream host. If the new package needs the host to compile, revisit the direction of the dependency.
