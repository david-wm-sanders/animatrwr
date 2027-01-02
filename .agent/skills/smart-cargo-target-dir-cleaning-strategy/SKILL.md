---
name: smart-cargo-target-dir-cleaning-strategy
description: Compare experiment captures by SHA-256, compress raw outputs on NTFS, archive and restore approved runs, and safely review stale Cargo executables, symbols, builds and caches. Use for target/ disk usage, duplicate captures and keeping cargo dev fast.
---

# Smart Cargo target cleaning

Run [cargo_target.py](cargo_target.py) from the workspace root with Python 3.11+, Cargo and Git. Set `$tool` once in PowerShell. In a POSIX shell, omit the leading `$` on the assignment and use `python3` if needed.

```powershell
$tool='.agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py'
```

- **Results** — [Compare hashes](#compare-experiment-captures) before rebuilding. [Archive or restore independent runs](references/captures.md#archive-and-restore-captures) when you need the original bytes. [Review duplicate raw captures](#duplicate-raw-captures) only when cleanup is requested.
- **Space without deletion** — On Windows, prefer [verified NTFS compression](references/captures.md#transparent-ntfs-compression) for raw captures that need to stay available. Use a dedicated compressed `target/captures/` for new runs when the producer allows it. Keep Cargo outputs separate.
- **Builds** — [Check stale PDBs and executables](#retired-debug-outputs) or [inspect archived experiments](#review-historical-experiments).
- **Size enquiry** — Run `python "$tool" probe --limit 12` and stop. For incremental caches use the [selective cleanup guide](references/incremental-caches.md).

Use fresh report names in an existing private directory outside `target/`. For inspection, stop at the probe. Apply only a selection the agent has reviewed and the user has authorised. Keep the workspace idle during cleanup.

## Compare experiment captures

Check the experiment plan for an approved manifest first. If missing, record a reviewed control once. Keep its manifest and settings outside `target/` and link them from the plan. Compare new captures using the same relative paths.

```text
python "$tool" record-captures target/study/approved --save experiments/baseline.json
python "$tool" compare-captures experiments/baseline.json target/study/new --save experiments/comparison.json
```

Add `--context SETTINGS.json` and repeated `--input NAME=FILE` for known settings and inputs. Keep backend, frame, pass and repetition distinct. See [formats and metadata](references/captures.md) for examples. Without metadata, report byte equality only.

- **0** — All cases match bytes and declared conditions. Skip the historical rebuild.
- **1** — Invalid data or incomplete scan. Resolve the error before comparing.
- **2** — Inspect missing, extra, incompatible or changed cases. Try `--retained DIR` for old copies or [restore a verified archive](references/captures.md#archive-and-restore-captures). Replay only unresolved cases in isolation and check `--replay DIR` against the old hashes. Keep an unreproduced baseline for investigation.

Never silently replace a baseline. Prefer raw RGBA for pixel checks when available. For encoded differences, [compare decoded pixels](../photographrwr/SKILL.md#viewer-regression-checks). Assess [LAB BENCH timings](../benchmark-lab-bench/SKILL.md#compare-deterministic-captures), numerical tolerances and [visibility counters](../../../tools/voxel-visibility/compare.py) separately.

### Duplicate raw captures

```text
python "$tool" experiments --keep target/study/approved --baseline experiments/baseline.json --save experiments/runs.json
```

Inspect `candidates[ID].copies`. Every selected raw file needs a verified survivor in the approved tree. Keep final media, unique captures and independent comparison evidence. Check [report dependencies and recovery](references/captures.md#duplicate-review) before [reviewing the selection](#review-and-apply).

## Retired debug outputs

For old programs under `debug/deps` or `debug/examples`, inspect without rebuilding first.

```text
python "$tool" probe --retired --age-window all --limit 0 --save experiments/retired.json
```

Check the exact paths, source history, active configurations and replacement. Keep uncertain groups and live aliases. Review matching EXE/PDB pairs together on Windows. Never prune by filename or age alone.

For authorised cleanup, follow [build verification](references/build-verification.md). This rebuilds live targets. Every retired group needs two independent reasons and must be at least six hours old.

```text
python "$tool" probe --retired --verify-builds --save experiments/live.json
python "$tool" review experiments/live.json --select "ID=Probe removed in REV" --corroborate "ID=Replacement verified in PLAN" --save experiments/review.json
```

<a id="6-review-historical-experiments"></a>

## Review historical experiments

```text
python "$tool" experiments --limit 0 --save experiments/runs.json
```

Prioritise archived plans. Keep active, mixed and unknown runs. Inspect `candidates[ID].paths` and preserve source, logs, measurements, visual references and replay instructions. [Summarise evidence](references/captures.md#preserve-evidence-before-deletion) before removing linked outputs. Probe again after any plan edit.

## Review and apply

For archived builds, numbered frames or raw duplicates, preview the exact IDs. Repeat `--select` for each group. For retired debug outputs use the `review` command above.

```text
python "$tool" review-experiments experiments/runs.json --select "ID=Archived PLAN, results retained in SECTION" --save experiments/review.json
```

Check the complete selection and **last-link bytes**. Report the expected savings and rebuild costs. The token identifies the selection. Get authorisation separately before applying it. Use only your own unmodified reports. Run **one** matching command.

| Reviewed with | Apply |
| --- | --- |
| `review` | `python "$tool" apply experiments/review.json --confirm TOKEN` |
| `review-experiments` | `python "$tool" apply-experiments experiments/review.json --confirm TOKEN` |

Check removals, free-space change and survivors. On interruption, reconcile partial changes and probe afresh. For raw duplicates inspect `<review>.progress.jsonl` for the final `verified` record. For debug cleanup [verify the warm viewer](references/build-verification.md#verify-retained-builds). Experiment cleanup leaves normal profiles alone.

## Preferred fast path — Refresh the debug profile

Use the [debug refresh procedure](references/debug-refresh.md) only for substantial space recovery when the user accepts replacing all of `target/debug/` and a one-time rebuild. Never run an unscoped `cargo clean`.

On Windows, prefer `review-refresh --pdb-first` when space is tight. Review the exact `symbols` list and report how much can be freed **before** rebuilding. Those PDBs will be missing from recovery if the build fails. Omit the flag for a complete rollback copy. Report any locked DLLs left behind.

## Test the tool

Run `python -B -m unittest discover -s .agent/skills/smart-cargo-target-dir-cleaning-strategy -v` with builds idle. Tests use disposable workspaces.
