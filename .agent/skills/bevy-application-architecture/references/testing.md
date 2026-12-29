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

| Level | Check |
| --- | --- |
| Pure Rust | Verify that equivalent requests produce one change and that discarding a draft restores the original rate. |
| Headless Bevy | Drive real systems. Inspect the first update and an idle second update for duplicates. Check focus loss, modal ownership, language change and failed persistence with temporary settings. |
| Rendered application | Check picking, focus cues, expanded text, visible rotation and packaged resources on the target platform. |

When adapting an existing workspace, use its lockfile and scoped tests first. Include consumers of changed public types and system sets. Distinguish example results from checks that still need a running host.
