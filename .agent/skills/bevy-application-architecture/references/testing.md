# Test the boundary that can fail

## Run the example

The [decision tests](../examples/control.rs) need only a Rust toolchain supporting edition 2024. From the skill directory, use a fresh temporary directory for the binary.

### POSIX shell

```sh
out=$(mktemp -d) &&
rustc --edition 2024 --test examples/control.rs -o "$out/controls" &&
"$out/controls"
```

### PowerShell

```powershell
$out = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid()))
rustc --edition 2024 --test examples/control.rs -o "$out/controls.exe"
if ($LASTEXITCODE -eq 0) { & "$out/controls.exe" }
```

Expect five passing tests. Pass a test name to the executable to isolate one decision. If `focused_space` fails, check the distinction between a widget activation and the global shortcut.

## Widen the check

Run the [standalone workspace checks](../examples/foundation/README.md) for the actual schedules. The [desktop tests](../examples/foundation/src/tests.rs) use a primary window entity, real keyboard dispatch, Feathers scenes and widget activation. They can catch stale accessible names and lost input edges. Physical hit testing, tab traversal and visible layout still require an interactive check.

| Level | Expected result | When to widen |
| --- | --- | --- |
| Pure Rust | `cargo test --locked -p simulation` rejects non-finite and out-of-range speeds. Pause yields zero rotation. Reset can be cancelled. | A rule passes but a key, widget, clock or save produces a different result. |
| Headless Bevy | `cargo test --locked --features desktop --bin pause_host` runs the input schedule, language provider and isolated file tests. At 100 ms per step the preview adds 9°, Cancel adds 6° at the restored rate and Pause holds 15°. | A schedule passes but an actual click, focus cue, glyph or frame looks wrong. |
| Rendered application | Follow the [interactive checklist](../examples/foundation/README.md). Check the badge click, focus ring, expanded captions, visible rotation and restart. | Recheck on target devices or from a clean working directory when packaging, rendering or platform behaviour changes. |

Start with `cargo check --locked -p simulation` or the affected package. Check each filtered test actually ran. For public changes include downstream consumers, here `cargo check --locked -p pause_host --features desktop`. Run the workspace suite with and without optional integrations. Use the host's own GPU supervision rules. Record automated results and interactive observations separately.
