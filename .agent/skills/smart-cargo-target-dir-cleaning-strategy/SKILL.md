---
name: smart-cargo-target-dir-cleaning-strategy
description: Inspect and selectively clean Cargo target directories on Windows, Linux and macOS. Use for disk usage reports, old incremental caches including dependencies, and superseded test binaries and symbols. Preserve fast cargo dev builds.
---

# Smart Cargo target dir cleaning strategy

Use [cargo_target.py](cargo_target.py) from the workspace root with Python 3.11+, Git and Cargo. It uses the standard library. Replace `python` with `python3` or `py -3.11` where appropriate. The commands below work in PowerShell and POSIX shells.

**For inspection, run step 1 and stop.** A cleanup request permits review within its stated scope. Only apply a selection after the agent has reviewed the evidence and the user has authorised that scope. Leave ambiguous builds alone.

## 1. Inspect without building

```text
python .agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py probe --limit 12
```

The probe asks Cargo for offline metadata and scans the workspace's dedicated `target/`. It requires matching target and build roots. It skips links, reparse points, detected mounts and unreadable paths. An incomplete inventory cannot be applied. Inspect overrides, other checkouts and build activity if the layout is unexpected.

- Show the user sorted tables of the largest areas, dependency extensions and incremental groups. Include oldest and largest variants, the data behind your recommendations and what you would keep. Use `--limit 0` for every row. Add `--save experiments/target-inspection.json` for a complete inventory of candidates, holds and session names. Use a fresh filename in an existing private directory outside `target/`.
- **Logical** counts every path. **Unique** counts each device and file ID once within that row. **Last link** estimates bytes whose final link would disappear. Recalculate this across the selection. Summing individual estimates misses links shared across candidates. Sparse files, compression and other disk activity can change actual savings.
- **Review** marks a candidate for investigation. Dates are UTC and use the newest modification anywhere within the variant. A frequently reused cache can be old. A no-change build may leave all its timestamps untouched.
- Check [active plans](../../plans/) before recommending removal of experiment binaries, benchmark references or captures. The tool reports these areas but leaves them intact.

## 2. Establish live outputs for an authorised cleanup

Check [Cargo aliases](../../../.cargo/config.toml), profiles, active feature sets and `git worktree list`. Pause background builds and close the viewer. Use a trusted local checkout. Cargo builds can run build scripts, compile and relink. Avoid this step for a size enquiry.

```text
python .agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py probe --verify-builds --features bevy_voxel_anim/experimental-compute-skinning --save experiments/target-live.json
```

Use the compute feature while the [renderer experiment](../../plans/plan_00018_voxel_rendering.md) is active. Repeat `--features` for other build configurations, using commas for features enabled together. Check feature names against current manifests.

The verified probe runs locked offline workspace no-run tests, examples, standalone and Bevy-enabled catalogue tests, extra builds, the default build and two dynamic viewer builds. Check the last run for freshness. Inspect `builds` in the JSON for each command's targets, features, profiles, filenames and freshness. Keep all active configurations, even if they share a top-level executable.

## 3. Review the evidence

| Selection | Required evidence |
| --- | --- |
| Whole `debug/incremental/<name>-<variant>` | Identify which build became obsolete using session history, changed manifests, feature sets, fingerprint dependencies or removal of a probe. Verify the replacement and exclude **all** current uses. |
| Dependency incremental cache | Check the package, version, source and features in the lockfile, dependency tree and fingerprints. Confirm a superseded graph or removed dependency. Check standalone builds too. A name match alone cannot distinguish a dependency, workspace target or retired example. |
| Hashed workspace tests in `debug/deps` | Open the listed `.fingerprint/<package>-<hash>/test-*.json`. Match package, target kind, features, profile and dependencies against a verified replacement. Review the executable and matching PDB together on Windows. Check any separate debug information on other platforms. |

Cargo artifact hashes and incremental suffixes differ. Never infer a mapping from similar names or dates alone. Keep distinct library, binary, example, test, check, Clippy, default, dynamic and experimental caches. Protect `bevy_dylib`, its import library and third-party outputs. The tool holds working sessions, unrecognised layouts, variants touched during verification and at least the newest remaining complete variant per name. These are minimum protections. Keep any other potentially live variants even when selectable.

The tool accepts only whole recognised incremental variants and hashed test outputs. Never prune sessions inside a retained variant. Leave dependency libraries, unversioned executables, release builds, fingerprints, locks, examples and research artifacts outside this selection. For retired probes, inspect `.d` source paths, current targets and plans and propose a separate scoped cleanup if needed. Avoid blanket `cargo clean`.

## 4. Preview and apply

Use IDs from the verified probe. Replace the example ID and rationale with specific evidence. Repeat `--select "ID=reason"` for every candidate. Read the preview, including companion files, session names, totals and potential rebuilds. Report the proposed set to the user and respect any requested approval checkpoint.

```text
python .agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py review experiments/target-live.json --select "ID=Retired probe, verified removed at revision REV" --save experiments/target-review.json
python .agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py apply experiments/target-review.json --confirm TOKEN
```

Use only your own unmodified reports. The token identifies the reviewed data. It cannot authenticate a report from another person. Keep the workspace idle throughout. The tool checks for busy processes, tracked target files, multiple worktrees and metadata changes. It reconstructs paths from the scan and checks parents and identities again during deletion. These checks cannot prevent a concurrent writer racing the tool. If anything changes, stop and start over with a fresh probe. Deletion is permanent and a failure may leave partial progress.

## 5. Check retained builds

Read the removal count, measured free-space change and retained-file verification **before** rebuilding. On any mismatch inspect the survivors first. After a successful cleanup, check the dynamic viewer first.

```text
cargo build --locked --offline --features bevy/dynamic_linking
```

Then repeat step 2 with a fresh report filename. Compare the build records and timings. Finish with the dynamic viewer warm and its second build fresh. Report reclaimed space, the largest remaining groups, skipped items, missing sessions and unexpected recompilation or relinking. A warm no-change build measures freshness. Only an actual edit can establish edit-to-run time. Never touch tracked sources to force a rebuild.

## Test the tool

Run [the tests](test_cargo_target.py) with builds idle. They create disposable files and a temporary Git and Cargo workspace with no third-party dependencies. The real workspace is never a deletion fixture.

```text
python -B -m unittest discover -s .agent/skills/smart-cargo-target-dir-cleaning-strategy -v
```
