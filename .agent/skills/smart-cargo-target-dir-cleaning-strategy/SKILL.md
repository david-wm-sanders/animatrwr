---
name: smart-cargo-target-dir-cleaning-strategy
description: Audit and selectively clean animatrwr's Cargo target directory on Windows. Use for disk usage, obsolete incremental caches, test executables, symbols and retired probes while keeping cargo dev fast.
---

# Smart Cargo target dir cleaning strategy

Keep the viewer ready for the next edit. Preserve the dynamic Bevy build, ordinary debug and release builds, workspace tests, current examples and standalone catalogue variants. Never use a full or profile-wide `cargo clean` for routine housekeeping.

## 1. Establish scope and measure

For an inspection request, report candidates and stop before builds or deletion. Run PowerShell from the workspace root.

```powershell
$meta = cargo metadata --locked --offline --no-deps --format-version 1 | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw 'Cannot identify Cargo directories' }
$meta | Select-Object workspace_root, target_directory, build_directory
git worktree list
Get-Content -LiteralPath .cargo/config.toml
Get-Process -Name cargo,rustc,rustdoc,clippy-driver,link,rust-lld,animatrwr -ErrorAction SilentlyContinue
```

- Resolve the checkout, target and build directories. Confirm each cleanup root is a dedicated directory inside this checkout. Check overrides, worktrees and active plans before selecting paths. Exclude tracked files, linked directories and shared caches. Inspect reparse points **before** descending, including nested junctions.
- Inventory `debug/deps` by extension, `debug/incremental` by crate and variant, `debug/examples`, top-level experiments and nested builds. Check saved A/B binaries, logs, reference captures and recent user review outputs against [active plans](../../plans/).
- Report logical sizes separately from physical savings. Cargo and rustc hard-link binaries, metadata and incremental products. Count file IDs once per volume for unique file bytes. Measure free space on the target volume immediately before and after removal, separately from builds. Other processes can affect free space.

## 2. Establish the live builds

For an authorised cleanup, inspect the current `dev` alias and manifests. Capture the union of Cargo's reported files for relevant configurations. These commands can compile or relink. For a small logs-only cleanup, leave Cargo alone.

```powershell
function Get-AnimatrwrBuildRecords([string[]]$CargoArguments) {
    $lines = & cargo @CargoArguments --locked --offline --message-format=json
    if ($LASTEXITCODE -ne 0) { throw "Could not verify cargo $CargoArguments" }
    $lines | ForEach-Object { $_ | ConvertFrom-Json } |
        Where-Object { $_.reason -eq 'compiler-artifact' }
}
$live = @(
    Get-AnimatrwrBuildRecords @('test','--workspace','--no-run')
    Get-AnimatrwrBuildRecords @('test','-p','rwr_catalog','--no-default-features','--no-run')
    Get-AnimatrwrBuildRecords @('test','-p','rwr_catalog','--features','bevy','--no-run')
    Get-AnimatrwrBuildRecords @('build')
    Get-AnimatrwrBuildRecords @('build','--features','bevy/dynamic_linking')
)
$protected = @($live.filenames + $live.executable) | Where-Object { $_ } | Sort-Object -Unique
```

Include other actively used feature sets. Save target kind, package, features, profile, filenames and freshness per run. Preserve every live file, its companion symbols, hard links and unversioned outputs. The default and dynamic builds can replace the same top-level executable. Keep `bevy_dylib` and its import library, dependencies, fingerprints, build scripts, Cargo locks and metadata intact.

## 3. Review incremental caches by build variant

When cleaning the full target or incremental data, review **whole obsolete variant directories** directly under `debug/incremental`. A narrow request for logs or binaries does not include these caches.

1. Group direct children by crate or target name after removing only the final hash suffix. For each variant, record its absolute path, session names, newest write across the entire tree, file count and bytes. Note `s-…-working` sessions. Check for unexpected files and links before recursion.
2. Identify the current variants using build observations, fingerprint dependencies and manifest history. Protect both library and binary caches for `cargo dev`, default builds, tests, examples, check, Clippy and standalone packages. A fresh Cargo run may touch **no** incremental files. A cache suffix differs from Cargo's artifact hash. Age alone, a single newest folder or a fixed number per crate cannot identify the live set.
3. Look for a verified change in the build graph. For example, enabling Bevy's `system_clipboard` superseded earlier full viewer builds. Confirm the dependency change in `debug/.fingerprint` and correlate it with the build sessions. A standalone catalogue can still use Bevy without viewer features. Keep all uncertain variants and any directory containing a current session. Never reuse a previous cleanup's timestamps or hashes.
4. For an old `-working` session, require independent proof that the entire variant is obsolete, no compiler or linker activity, unchanged contents and successful exclusive access checks on existing session locks. A lock file can remain after completion. Skip ambiguous or busy directories. Leave individual sessions and their linked object files in place within retained variants.
5. A no-op build alone cannot prove that edit-time caches survived. Record protected directory names and their completed session files before removal and verify them immediately afterwards, before any further builds. Avoid touching tracked sources to force recompilation.

## 4. Review other large artifacts

| Candidate | Evidence required |
| --- | --- |
| Old workspace test executables and PDBs | Match direct `debug/deps` siblings by `<target>-<16 hex digits>` and require both files. Resolve integration test names to their owning package. Inspect `.fingerprint/<package>-<hash>/test-*.json` for target, profile, features and dependencies. Require a superseded build and exclude the live set. |
| Old application libraries | Limit to hashed `libanimatrwr-*.rlib` outputs with a matching obsolete `lib-animatrwr.json` and a verified replacement. Keep dependency libraries and shared metadata. |
| Retired probes and temporary examples | Check the matching `.d` source path, current Cargo targets and plans. Select only the exact outputs of removed probes. Preserve current examples, debugging evidence and user files. |
| Experiments and historical builds | Check active investigations and benchmark baselines first. Keep needed binaries, logs and captures together. |

Check each standalone candidate with `fsutil hardlink list <absolute-file-path>`. Skip additional links or failed checks. Within a verified obsolete incremental directory, shared links may reduce the space reclaimed. Never follow them to delete another path.

## 5. Remove the reviewed set and verify

- Preview exact paths locally. Report counts, estimated size, protected builds and potential rebuilds. A historical configuration may require compilation or relinking if revisited.
- Recheck active processes, including builds triggered by rust-analyzer. Revalidate the reviewed paths, file sizes, timestamps, session lists and reparse points. Stop on drift. Require each resolved absolute path to have the intended parent inside the verified target tree.
- Use PowerShell end to end. Use `Remove-Item -LiteralPath` for each verified file. Use `-Recurse` only for individually verified disposable directories. Never pass enumerated paths to another shell for deletion. Avoid wildcards and blanket deletion of `incremental`, `deps` or `.fingerprint`.
- Measure space before rebuilding. Confirm the selected paths are gone and the protected paths remain. Check the dynamic build first to detect unexpected recompilation. Repeat relevant no-run queries and compare live outputs. Record whether switching configurations relinked the application.
- **Finish with the dynamic viewer build** after any tests or other profiles. Run it again to verify freshness without opening a window.

```powershell
cargo build --locked --offline --features bevy/dynamic_linking
if ($LASTEXITCODE -ne 0) { throw 'Dynamic viewer build failed' }
$warm = Get-AnimatrwrBuildRecords @('build','--features','bevy/dynamic_linking')
$warm | Where-Object { -not $_.fresh } | Select-Object package_id, target
```

Report the reclaimed space, largest remaining caches, any skipped candidates, final build duration and unexpected rebuilds. Distinguish the no-change build check from actual edit-to-run latency.
