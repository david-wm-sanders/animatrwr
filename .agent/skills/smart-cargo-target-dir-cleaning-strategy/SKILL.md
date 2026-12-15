---
name: smart-cargo-target-dir-cleaning-strategy
description: Audit and selectively clean animatrwr's Cargo target directory on Windows while keeping development builds fast. Use for disk usage reviews, stale test executables and PDBs, or old benchmark and phase outputs.
---

# Smart Cargo target dir cleaning strategy

## 1. Measure first

For an inspection request, stop after reporting candidates. Run these read-only checks from the workspace root in PowerShell.

```powershell
$meta = cargo metadata --locked --offline --no-deps --format-version 1 | ConvertFrom-Json
$target = (Resolve-Path -LiteralPath $meta.target_directory).Path
Get-ChildItem -LiteralPath $target -Force
Get-ChildItem -LiteralPath (Join-Path $target 'debug') -Directory -Force |
    ForEach-Object {
        $stats = Get-ChildItem -LiteralPath $_.FullName -File -Recurse -Force |
            Measure-Object -Property Length -Sum
        [pscustomobject]@{Folder=$_.Name; Files=$stats.Count; GiB=[math]::Round($stats.Sum / 1GB, 2)}
    } | Sort-Object GiB -Descending
```

Confirm the resolved target belongs to this workspace. Check for junctions, symlinks and shared target directories before descending into unfamiliar paths. Directory totals count hard links repeatedly. Use file IDs per volume for unique totals or measure free space immediately before and after cleanup.

## 2. Rank by rebuild cost

| Candidate | Default treatment |
| --- | --- |
| Finished experiment logs, frame dumps and nested historical builds | Check active plans, Git worktrees and reference captures first. List exact disposable paths. |
| Superseded application test executables and matching symbols | Verify each pair below. An old configuration may need relinking if used again. |
| Incremental caches and compiled examples | Keep unless explicitly included. Removing them slows subsequent edits or example runs. |
| Dependencies, build scripts, fingerprints, current binaries, release builds and Cargo metadata | Preserve for routine cleanup. A full or profile-wide clean discards warm builds. |

## 3. Identify live builds

Inspect `.cargo/config.toml` and the workspace manifests. Separate the viewer, library tests, binary tests, integration tests and feature variants. Hashes identify build variants and do not establish age.

For an authorised cleanup, collect current executables using Cargo's JSON output. This can compile or relink targets. Skip builds for a read-only audit.

```powershell
$records = cargo test --workspace --locked --no-run --message-format=json
if ($LASTEXITCODE -ne 0) { throw 'Could not establish current test outputs' }
$live = $records | ForEach-Object { $_ | ConvertFrom-Json } |
    Where-Object { $_.reason -eq 'compiler-artifact' -and $_.executable } |
    Select-Object -ExpandProperty executable
$live
```

Include other regularly used feature sets when relevant. Keep every live stem and its symbols, unversioned outputs, running programs and any builds needed for crash analysis. Switching between tests and the dynamic viewer can replace the top-level executable.

## 4. Review a narrow deletion list

Under `debug/deps`, group only direct children matching `^animatrwr-[0-9a-f]{16}\.(exe|pdb)$` by basename. Require both files. Compare each stem with the live set and inspect `debug/.fingerprint/<stem>/test-*.json` for target, profile, features and dependencies. Confirm obsolescence against manifest changes or superseded dependency builds. Keep ambiguous pairs, including alternate configurations still in use.

Check both files with `fsutil hardlink list <absolute-file-path>`. Skip extra links and failed checks. Report candidate counts, sizes and expected rebuild costs. Stay within the user's approved scope.

Immediately before removal, check for active builds and revalidate the exact list, resolved parent paths, timestamps and reparse points. Stop on unexpected changes. Use PowerShell `Remove-Item -LiteralPath` per verified file. Avoid wildcard deletion. Verify any separately approved recursive directory targets are strictly inside the intended workspace target tree.

## 5. Verify

Measure reclaimed space before running builds. Confirm protected files remain and removed paths are absent. For test cleanup, repeat the Cargo query and compare live paths. Finish with `cargo build --locked --features bevy/dynamic_linking` to leave the development viewer ready without launching it. Report any failures, skipped candidates and remaining large caches.
