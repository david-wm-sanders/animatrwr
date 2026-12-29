# Smart Cargo cleanup — Hash comparison, Python modules and archival

**Status** — Stage 12 complete · Checkpoint E approved · Checkpoint B and native POSIX verification remain open. The [cleaning skill](SKILL.md#compare-experiment-captures) starts deterministic comparisons with hashes.

Keep a small record of each approved result. Compare a new run against that record first. On a difference, use a retained copy or recreate just the affected historical case. Keep build cleanup, regression checking and capture deletion as separate decisions.

[cargo_target.py](cargo_target.py) now dispatches through [shared operations and two workflow packages](#module-layout). The ten original commands remain available alongside three [lossless archive commands](references/captures.md#archive-and-restore-captures).

| Stage | Outcome | Status |
| --- | --- | --- |
| 1 | [Record comparable results](#1-record-comparable-results) | Complete · exact bytes |
| 2 | [Compare and investigate](#2-compare-and-investigate) | Complete · Checkpoint A accepted |
| 3 | [Review redundant files](#3-review-redundant-files) | Complete · disposable fixtures |
| 4 | [Test and document](#4-test-and-document) | Checkpoint B · Windows verified |
| 5 | [Freeze the command contract](#5-freeze-the-command-contract) | Complete · Windows baseline |
| 6 | [Extract shared operations](#6-extract-shared-operations) | Complete · Windows |
| 7 | [Extract Cargo maintenance](#7-extract-cargo-maintenance) | Complete · Windows |
| 8 | [Extract experiment management](#8-extract-experiment-management) | Complete · Windows |
| 9 | [Centralise review and deletion safeguards](#9-centralise-review-and-deletion-safeguards) | Complete · Checkpoint C approved |
| 10 | [Simplify dispatch and organise tests](#10-simplify-dispatch-and-organise-tests) | Complete · Checkpoint D approved |
| 11 | [Archive captures losslessly](#11-archive-captures-losslessly) | Complete · CLI verified |
| 12 | [Verify and document](#12-verify-and-document) | Complete · Checkpoint E approved |

## 1. Record comparable results

- [x] Add a read-only capture inventory to the Python tool. Include `.rgba`, `.rgb`, `.ids`, `.compute`, `.bits`, `.coverage` and `.candidates`. Check format and owner before adding `.draws`, `.masks` or `.redraw`. Ignore logs, source, CSVs and reports.
- [x] Store versioned JSON outside `target/`. Use `experiments/` for local inventories. Promote small reviewed baselines to the owning plan's references when they must survive a clean checkout. Require explicit approval to replace a baseline.
- [x] Identify each result by its relative path. Supply scene, view, frame, pass, backend, format, dimensions and sample count through run defaults and case patterns. Record separate lengths and SHA-256 digests for every case.
- [x] Support producing revision, local patches, toolchain, features, replay command, GPU, driver, camera and render settings. Hash named input files. Report missing provenance rather than guessing from the current checkout.
- [x] Keep exact file digests including encoded PNG and WebP bytes. Keep performance distributions and numerical tolerances separate. Optional decoded-pixel hashing is deferred until colour, alpha, layout and frame timing conventions are agreed.

## 2. Compare and investigate

- [x] Compare the complete expected case list before checking values. Report missing, extra, repeated, incompatible and changed cases separately. Allow a different code revision under test. Flag changes in assets, settings or hardware that affect interpretation.
- [x] For comparable deterministic output, report exact matches without rebuilding the older revision. Preserve existing checks such as the [visibility counter comparison](../../../tools/voxel-visibility/compare.py). Matching image bytes alone cannot verify timing, hidden samples or untested behaviour.
- [x] Search `--retained` by size and digest on a mismatch. Request only missing or changed cases that still need old bytes. The operator can replay those cases separately, then use `--replay` to verify each against the old digest. No command in a manifest is executed.
- [x] If the replay differs from the old digest, record the baseline as unreproduced. Keep both results and investigate inputs, nondeterminism or driver changes. Never silently accept the new result.

**Checkpoint A** — Try one exact match, a deliberate one-frame change and a failed replay. Confirm the report explains which tests ran and which old artifacts were needed.

### Checkpoint A evidence · based on `25524eb`

Ran `python -B -m unittest discover -s .agent/skills/smart-cargo-target-dir-cleaning-strategy -v` on Windows with Python 3.14.2. All 45 tests passed, including ten new [capture tests](tests/test_captures.py).

| Check | Result |
| --- | --- |
| Exact match | Four cases matched after the old directory was removed. Neither retained nor replay paths were opened. |
| One changed frame | A same-length byte change gave three matches and one request for replay. A bad replay was marked `unreproduced`. A valid replay supplied the old bytes while the candidate remained changed. Neither overwrote the baseline. |
| Missing and extra cases | One renamed retained copy satisfied two missing cases. The unexpected output was reported separately. |
| Historical 7C.7B.4 | Recorded the existing `target/voxel-rendering/f8f2f3d/7c7b/Vulkan` tree and compared it with itself and `Dx12` using the [documented commands](SKILL.md#compare-experiment-captures). All 519 byte pairs matched in each comparison. All 519 DX12 cases flagged the backend difference. No GPU run or old build was required. |

The historical check used temporary reports and the known GPU, camera, dimensions, sample count and encoding. Driver and original input hashes were unavailable to the check. Only supplied metadata was compared. Accepted in `7ae7639`.

## 3. Review redundant files

- [x] Reuse the skill's plan search, archived-first ordering, hard-link accounting and workspace checks. Rank pilots and superseded intermediates ahead of approved runs. Group by size before hashing duplicate candidates. Hash every baseline output, including unique sizes.
- [x] For each proposed deletion record its path, identity, size, digest and a matching survivor outside the entire selection. Keep the same relative path where possible. Prefer the approved run over an arbitrary identical file. Check report dependencies and links. Preserve a manifest even when the source and survivor use different names.
- [x] Show logical, unique and estimated last-link bytes for the complete selection. Require a reviewed inventory, explicit selection and confirmation. Recheck paths, links, plan hashes, identities and contents before deletion. Stop on drift. Delete individual verified files only, then rehash survivors and verify unrelated evidence. Record partial completion for recovery.
- [x] Keep the last copy. The duplicate workflow always requires a physical survivor. Retain irreplaceable captures, visual sign-offs and any unique executable or source needed for replay.

### Stage 3 evidence · based on `7ae7639`

The [duplicate workflow](SKILL.md#duplicate-raw-captures) adds `--keep` and `--baseline` to `experiments`. The existing review and apply commands handle the selection. The scope is raw diagnostics in sibling runs. Named reference outputs, source trees, encoded images and non-archived groups are excluded or protected. Each qualifying folder has a complete original-to-survivor mapping. A single unmatched raw file blocks that folder. Literal report references are checked conservatively. Dynamic filename construction still needs human review.

Ran `python -B -m unittest discover -s .agent/skills/smart-cargo-target-dir-cleaning-strategy` on Windows with Python 3.14.2. All 53 tests passed, including an end-to-end disposable Cargo workspace. The shared-link fixture counted 12 logical bytes, eight unique bytes and eight last-link bytes. A link into the approved run yielded zero savings for that file. Equal-length edits with restored modification times invalidated review. A simulated interruption recorded one removal and rejected the stale review on retry.

No real captures were removed during Stage 3.

### Simplified entry point

The 95-line skill guide covers hash comparison and retired executable/symbol cleanup. It shares one review procedure and links to [capture details](references/captures.md), [build verification](references/build-verification.md), [incremental caches](references/incremental-caches.md) and [debug refresh](references/debug-refresh.md). Keep these guides and their existing links through the [Python refactor](#module-layout).

## 4. Test and document

- [x] Use disposable fixtures for identical trees, renamed subsets, cross-backend matches, changed bytes of equal length, incomplete runs, stale manifests, links, shared survivors, interrupted cleanup and unexpected files. Test Windows and POSIX path spellings.
- [x] Exercise a historical experiment read-only. Compare predicted savings with the per-file review. Update [SKILL.md](SKILL.md) with the tested commands, example output and recovery procedure.
- [ ] Repeat the suite on a native POSIX filesystem. WSL was unavailable on this Windows host.

### Checkpoint B evidence · based on `e656dfa`

Ran `python -B -m unittest discover -s .agent/skills/smart-cargo-target-dir-cleaning-strategy` on Windows with Python 3.14.2. All 54 tests passed. The new path test checks both slash styles in plans and forward-slash keys in JSON. Ruff formatting, lint checks including C408 and skill validation passed. Checked the Markdown links and parsed the CLI examples without running the destructive commands.

Used the saved Stage 2 Vulkan baseline for the [Plan 18 surface opacity comparison](../../plans/archive/plan_00018_voxel_rendering.md#7c7b4--verify-image-parity). Both backend trees were subsequently archived together. To repeat the dry run, follow the linked restore instructions first and use `$tool` from the skill.

```powershell
$run = 'target/voxel-rendering/f8f2f3d/7c7b-restored'
$baseline = 'experiments/voxel-rendering/f8f2f3d/7c7b/Vulkan.json'
$context = 'experiments/voxel-rendering/f8f2f3d/7c7b/Vulkan.context.json'
python "$tool" compare-captures "$baseline" "$run/Vulkan" --context "$context"
python "$tool" experiments --keep "$run/Vulkan" --baseline "$baseline" --save experiments/duplicate-dry-run.json
```

The approved run matched 519/519 cases. Independent SHA-256 and length checks confirmed all 515 DX12 pose captures and four alpha controls matched the Vulkan files (544,210,944 bytes). Both groups were protected by the active plan. The dry run correctly offered **0 B** for review. No real apply command ran.

**Checkpoint B** — Review a dry run together before applying the new tool to a real experiment. Leave normal Cargo profiles and archived builds outside capture cleanup.

## Module layout

At `b9397d6`, the 2,838-line script combines filesystem checks, Cargo evidence, capture comparison and deletion. A hybrid layout keeps reusable operations easy to find and puts each workflow's rules together. Keep Python 3.11+ and the standard library. Running the script by path must work without installation or `PYTHONPATH` changes.

```text
cargo_target.py              Existing entry point
cargo_cleanup/
    __init__.py
    cli.py                   Argument parsing, dispatch and exit handling
    filesystem.py            Entry, scans, identity, sizes and signatures
    workspace.py             Workspace discovery, Cargo, Git and idle checks
    reporting.py             Sizes, ages, timestamps and table formatting
    review.py                Probe, selection, confirmation and guarded removal
    cargo/
        __init__.py
        inventory.py         CargoInventory and incremental groups
        evidence.py          ObjectOwners, Fingerprint and BuildEvidence
        retired.py           RetiredOutputs and protected aliases
        refresh.py           DebugRefresh and rebuild verification
    experiments/
        __init__.py
        plans.py             PlanIndex and plan references
        inventory.py         Experiment groups and eligibility
        captures.py          CaptureManifest, comparison and replay evidence
        duplicates.py        DuplicateCaptures and CaptureJournal
        archive.py           ZIP creation, verification and restore
tests/
    __init__.py
    fixtures.py              Public script path and shared Cargo fixtures
    test_archive.py
    test_captures.py
    test_cargo.py
    test_cli.py
    test_experiments.py
    test_filesystem.py
    test_reporting.py
    test_workflows.py
```

Keep imports one-way. The CLI assembles the workflows. Review consumes inventories and checks their evidence. Inventories may use shared operations but never import the CLI or call deletion. Pass the capture journal's verification hook to guarded removal. Keep classes for stateful operations and use functions for simple checks and formatting.

Move one responsibility at a time. Run the baseline suite after each move. Update imports and mocks in the same change, patching names where the consuming module looks them up. Keep policy changes, new formats and compression out of Stages 5–10. Use disposable workspaces for every apply and refresh test.

## 5. Freeze the command contract

- [x] Record revision, Python version, platform, test count and results. Preserve all 54 existing cases in [the original suite](tests/). Track any skipped tests explicitly.
- [x] Exercise the entry point in a subprocess. Capture help, flags, defaults, printed tables, stdout, stderr and exit codes for success, refused operations and invalid arguments.
- [x] Save representative fixture reports, selections, confirmations, manifests and journals outside the fixture target. Keep real signature and digest checks intact.

| Workflow | Commands to preserve |
| --- | --- |
| Selected Cargo outputs | `probe`, `review`, `apply` |
| Debug profile | `review-refresh`, `apply-refresh` |
| Experiment outputs | `experiments`, `review-experiments`, `apply-experiments` |
| Capture evidence | `record-captures`, `compare-captures` |

```powershell
python -B -m unittest discover -s .agent/skills/smart-cargo-target-dir-cleaning-strategy -v
```

### Stage 5 evidence · based on `6c08c12`

On Windows 11 (build 26300), Python 3.14.2 ran all 54 original tests in 24.61 seconds. The [four new subprocess tests](tests/test_cli.py) brought the total to **58 passed, zero skipped** in 35.17 seconds with recording enabled. The cleanup script is unchanged. Ruff formatting and lint checks including C408 passed.

- Checked the top-level help and all ten command option sets. A fixture with 21 differently sized runs and fixed modification times checked descending size order, UTC display, the 10-row probe and 20-row experiment defaults and the 6–12 hour detail window.
- Recorded **68 CLI invocations** across disposable workspaces. All ten commands succeeded at least once. Exit codes were 0 for 40 successes including help, 1 for 25 refusals and 2 for two invalid invocations and one changed capture. Check the output stream as well as the code. A capture difference is reported on stdout and argument errors on stderr.
- The verified local snapshot is `experiments/cargo-cleanup/6c08c12/verified/`. `commands.json` contains arguments, output streams, exit codes and file digests. Verified all 22 saved files, including two recovery journals, and independently recomputed all nine review tokens from the JSON. Only duplicate removals produce these journals. The earlier `baseline/` recording was incomplete.

For subsequent moves run the discovery command above. To record another local run use `python -B experiments/cargo-cleanup/6c08c12/record.py <fresh-name>`. The recorder and evidence are ignored. On a fresh checkout the tests recreate the inputs and `git show 6c08c12:.agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py` recovers the original script. Reports refer to temporary paths and are evidence only. Never reuse them for cleanup.

## 6. Extract shared operations

- [x] Move [scanning and signatures](cargo_cleanup/filesystem.py) first. Check hard links, symlinks, Windows junctions, inaccessible paths, changed files and logical versus unique sizes.
- [x] Move [workspace discovery and command execution](cargo_cleanup/workspace.py). Preserve worktree, tracked-file and busy-workspace checks. Keep imports free of scans, builds and process launches.
- [x] Move [shared display helpers](cargo_cleanup/reporting.py). Compare sort order, limits, age windows, relative ages and UTC output against Stage 5.

### Stage 6 evidence · based on `321cb6e`

The original CLI now imports three shared modules. Its length fell from 2,838 to 2,081 lines. Imports succeeded with directory scans and subprocess launches blocked. The script still runs by path without installing a package.

Ran `python -B experiments/cargo-cleanup/6c08c12/record.py <run>` after each move on Windows with Python 3.14.2. No tests were skipped. Only disposable fixtures were modified.

| Local run | Tests passed | Additional checks |
| --- | ---: | --- |
| `stage6-fs` | 58 | Identical signatures and logical, unique and last-link sizes on the same tree. The traversal test uses a symlink or junction. Simulated metadata exercised both guards separately. |
| `stage6-workspace` | 61 | Added coverage for denied directory access, file replacement with unchanged size and timestamp, and refusal of tracked outputs and shared worktrees. |
| `stage6-reporting` | 61 | Replayed nine Stage 5 inventory reports with row limits of one, ten and unlimited. All 27 stdout and stderr comparisons matched at fixed times. |

Each run matched the Stage 5 command and flag sequence, exit codes and use of stdout and stderr across 68 invocations. All 11 help outputs matched exactly. Verified each run's 22 saved file digests and nine confirmation tokens against its own evidence. Ruff formatting, lint including C408 and skill validation passed. The native POSIX run remains open.

## 7. Extract Cargo maintenance

- [x] Move [build evidence](cargo_cleanup/cargo/evidence.py). Check missing fingerprints, alternate features, dependency changes and ambiguous object ownership.
- [x] Move [retired output detection](cargo_cleanup/cargo/retired.py) and check protected executables and companion files.
- [x] Extract the [inventory](cargo_cleanup/cargo/inventory.py) and check incremental caches and dependency variants.
- [x] Preserve the default 6–12 hour window and independent corroboration rules for recent candidates and retired outputs. Age alone never authorises deletion.
- [x] Isolate [debug refresh](cargo_cleanup/cargo/refresh.py). Exercise its separate approval, retained release and experiment trees, rebuild failures and warm offline repeat. Leave interactive `cargo dev` checks to the user.

### Stage 7 evidence · based on `ac76d67`

The CLI supplies the plan index to retired-output detection and passes guarded removal to debug refresh. The four Cargo modules import independently without loading the CLI, scanning directories or starting processes. The entry script went from 2,081 to 1,252 lines.

Ran `python -B experiments/cargo-cleanup/6c08c12/record.py <run>` on Windows with Python 3.14.2 after each move. All **61 tests passed with no skips** in each run.

| Local run | Checks |
| --- | --- |
| `stage7-evidence` | Missing evidence, ambiguous object owners, feature changes and dependency comparisons. |
| `stage7-retired` | Live programs, executable and PDB pairs, aliases, referenced files and corroboration. |
| `stage7-inventory` | Compared eight synthetic dependency variants against the original script at `321cb6e`. Reports and membership matched at 6 and 12 hours and one nanosecond either side. Both boundaries require independent evidence. |
| `stage7-refresh` | The disposable viewer retained release and experiment files. The second offline dynamic build rebuilt zero of two targets. Failed builds and failed freshness checks preserved the backup without calling removal. |

All four runs matched Stage 5 across 68 CLI calls each for command order, flags, exit codes and use of stdout and stderr. Help output matched exactly. Verified each run's 22 file digests and nine review tokens. Ruff formatting and lint including C408 passed. The real workspace's `target/` was untouched.

## 8. Extract experiment management

- [x] Move [plan lookup](cargo_cleanup/experiments/plans.py). Compare ripgrep and Python fallback results for archived, active, mixed and unknown references.
- [x] Move [capture recording and comparison](cargo_cleanup/experiments/captures.py). Read existing `animatrwr/capture-sha256/v1` manifests unchanged. Exercise exact matches, changed bytes, context mismatches and missing replays.
- [x] Move [duplicate detection and journalling](cargo_cleanup/experiments/duplicates.py). Test shared survivors, a changed survivor immediately before removal and interrupted cleanup. Keep detection read-only.
- [x] Move [experiment classification](cargo_cleanup/experiments/inventory.py) once plan lookup and duplicate detection are available. Recheck plan status, holds and candidate membership.

### Stage 8 evidence · based on `199ebf6`

The CLI went from 1,252 to 597 lines. It retains command output and exit handling, and supplies the guarded removal function to the duplicate journal. The four experiment modules load without importing the CLI, scanning directories or starting subprocesses.

Ran `python -B experiments/cargo-cleanup/6c08c12/record.py <run>` on Windows with Python 3.14.2 after each move. No tests were skipped.

| Local run | Passed | Evidence |
| --- | ---: | --- |
| `stage8-plans` | 61 | Ripgrep and the Python fallback produced identical reports for all four plan statuses. Incomplete searches still fell back to Python. |
| `stage8-captures` | 61 | Loaded two Stage 5 manifests and both [Plan 18 backend manifests](../../plans/archive/plan_00018_voxel_rendering.md#7c7b4--verify-image-parity) unchanged. All 519 corresponding hashes matched across backends. The comparison flagged the different settings for all 519 cases. This check used recorded hashes only. |
| `stage8-duplicates` | 62 | A new [read-only probe test](tests/test_captures.py) compared the entire fixture inventory before and after finding two copies. Shared survivors, changes during apply and interrupted removal passed. |
| `stage8-inventory` | 62 | Ran both versions against one disposable tree with all four plan statuses. The complete reports and membership matched for five ordinary groups and four duplicate groups. |

Each run matched Stage 5 across 68 calls for command order, flags, exit codes and use of stdout and stderr. All 11 help outputs matched exactly. Verified all 22 saved digests and nine review tokens per run. Ruff formatting and lint including C408 passed. No real build outputs or captures were removed.

## 9. Centralise review and deletion safeguards

- [x] Move `Probe`, evidence selection, report saving and confirmation checks into [review.py](cargo_cleanup/review.py). Verify pre-refactor fixture reports still work with unchanged evidence and fail when stale.
- [x] Trace each apply path from confirmation through fresh validation and workspace guards to the exact selected files. Keep refresh approval distinct and preserve per-file duplicate checks and journal order.
- [x] Test wrong tokens, missing corroboration, replaced paths, escaping links, modified plans and changed target contents. Confirm refusals preserve protected files and partial failures leave an accurate record.

### Apply paths

The confirmation token identifies a saved review. It does not grant permission to delete files. All paths check the token before processing the selection.

| Path | Revalidation and removal |
| --- | --- |
| `apply` | Require a verified Cargo probe. Check workspace guards, rescan with the original age reference, compare the report digest and resolve selected IDs from fresh membership. Recheck holds, corroboration and the workspace before removal. |
| `apply-experiments` | Require an experiment report. Repeat the workspace and inventory checks, including plan hashes and eligibility, then resolve the selected groups and guard the workspace again. |
| Duplicate captures | Follow the experiment path. [Open an exclusive journal](cargo_cleanup/experiments/duplicates.py), record the selection, check survivor and copy immediately before each unlink and log each completed removal. Verify retained evidence, the approved manifest, survivors and plans before logging success. |
| `apply-refresh` | [Recreate the profile review](cargo_cleanup/cargo/refresh.py) independently. Preserve the old debug tree until the rebuild, warm repeat, viewer, backup, retained files and configuration checks pass. Guard again and remove only the verified backup. |

The shared removal routine checks parent identities and resolved paths, processes children before parents and accounts for hard links. It rescans the remaining tree after removal. An interruption can leave a partial result. Inspect the journal or recovery copy and probe afresh before retrying.

### Checkpoint C evidence · based on `d864627`

Ran `python -B experiments/cargo-cleanup/6c08c12/record.py <run>` on Windows with Python 3.14.2. All 62 existing tests passed in `stage9-review`. All **65 tests passed with zero skips** in `stage9-guards`. Both runs matched Stage 5 across 68 calls for command order, flags, exit codes and use of stdout and stderr. All 11 help outputs matched exactly. Verified each run's 22 file digests and nine review tokens. Ruff formatting and lint including C408 passed.

**Compatibility.** Ran the [disposable workflow and refresh tests](tests/test_workflows.py) with `cargo_target.py` from `321cb6e` producing the probes and reviews. Stage 9 handled every apply on the same temporary trees. This preserved real paths and file identities throughout. All five valid operations succeeded. The ten refusals included wrong tokens, drift in plans, manifests and files, tracked target files and repeated attempts after removal.

| Apply command | Accepted | Refused |
| --- | ---: | ---: |
| `apply` | 2 | 6 |
| `apply-experiments` | 2 | 1 |
| `apply-refresh` | 1 | 3 |

**Changes after validation.** New tests replaced a selected file while preserving its size and timestamp, redirected a parent outside the fixture target while preserving the leaf identity, and simulated a busy workspace at the final guard. Each operation stopped with protected files intact. The [interruption test](tests/test_captures.py) checked that the journal contained the review token and exactly one completed removal out of two, without a success record. These tests cover specific changes between checks. They do not guarantee atomic deletion under concurrent writers. Keep the workspace idle.

**Checkpoint C approved** — The user accepted the deletion paths and disposable fixture evidence and authorised Stage 10. No live cleanup was performed.

## 10. Simplify dispatch and organise tests

- [x] Move argument parsing, handlers and error presentation into [cli.py](cargo_cleanup/cli.py). Reduce [cargo_target.py](cargo_target.py) to importing `main` and calling it under the usual script guard. Remove temporary re-exports.
- [x] Group [tests](tests/) by responsibility. Replace assumptions about `tool.__file__` with an explicit entry-point path for subprocess tests. Keep discovery working from the skill directory.
- [x] Compare the original and refactored commands on the same fixture inputs. Control timestamps in fixtures and account for temporary paths, timings and space readings only in comparisons. Verify signatures, selections and tokens against each run's real data. Parse the skill examples without executing destructive operations. Repair moved test links in this plan.

### Stage 10 evidence · based on `343e64b`

The public script now imports and calls `main`. Each of the ten subcommands selects its handler in [the parser](cargo_cleanup/cli.py). The [review module](cargo_cleanup/review.py) still owns confirmation and removal. The seven test modules share [fixtures and the public script path](tests/fixtures.py).

- On Windows with Python 3.14.2, all 65 tests passed before and after splitting the suite. Running `python -B -m unittest` from the skill directory also passed all 65 in 42.56 seconds with zero skips. Both recordings matched the Stage 5 command options, exit codes, output streams and 11 help texts across 68 calls, allowing for discovery order. Verified each run's 22 saved file hashes and recomputed all nine review tokens from the actual reports. Local recordings are under `experiments/cargo-cleanup/6c08c12/` in `stage10-cli` and `stage10-tests`.
- Compared 35 invocations with `321cb6e` on the same temporary trees, using a shared clock per pair. Output and status agreed after accounting for temporary save paths and free space. All 16 paired JSON reports matched, including selections and signatures. Build verification ran once per fixture state so a second build could not change the evidence.
- The original script consumed the new reviews. Six valid operations succeeded and eleven invalid attempts were refused. Stage 9 checked the reverse direction. All applies and refreshes used disposable fixtures.
- Parsed all 21 documented command examples without invoking handlers. Updated the moved test links here and in archived Plan 21. Ruff formatting, lint checks including C408, skill validation and Markdown link checks passed.

**Checkpoint D approved** — Keep the public script, explicit handlers and split test suite. Agree the archive interface separately before adding commands.

## 11. Archive captures losslessly

The [Plan 18 surface opacity archive](../../plans/archive/plan_00018_voxel_rendering.md#7c7b4--verify-image-parity) preserved 519 independently named captures per backend. The 1,038 MiB of raw data compressed to about 10.22 MiB. Preserve every path even when multiple files have the same digest.

- [x] Implement `archive-captures`, `verify-archive` and `restore-captures`. Use `zipfile` with Deflate, initially level 6. Keep manifests and contexts both inside the ZIP and alongside it so routine comparisons need no extraction.
- [x] Write a fresh temporary archive outside the source and target trees. Check member names, sizes, CRCs and every SHA-256 against the source manifests. Restore to a fresh directory and verify both inventories before publishing. Never delete inputs or overwrite existing evidence.
- [x] Reject absolute paths, traversal, links, duplicate or case-colliding names, unexpected members, excessive expansion and corrupted data. Validate before writing and bound extraction by the approved inventory.
- [x] Test synthetic fixtures first. When available, use the existing Plan 18 archive read-only and compare all 1,038 restored files against both manifests. Compare contents independently of ZIP timestamps. Record any unavailable evidence.

Archival preserves independent runs. Removing loose copies requires separate review and authorisation. Keep the active-plan protections in place.

### Approved archive interface

Use the trusted external manifests as the list of approved paths, sizes and hashes. Each manifest stem names its run inside the ZIP. Keep `Vulkan.json` beside the ZIP and include `Vulkan.context.json` there when the original settings file is available. The manifest already records the resolved context for every case.

```text
archive-captures evidence/run.zip --set evidence/Vulkan.json target/vk --set evidence/Dx12.json target/dx
verify-archive evidence/run.zip --manifest evidence/Vulkan.json --manifest evidence/Dx12.json
restore-captures evidence/run.zip experiments/restored --manifest evidence/Vulkan.json --manifest evidence/Dx12.json
```

Repeat `--set` or `--manifest` for each independent run. Explicit inputs avoid guessing which nearby JSON files belong to the archive. The user approved this interface after reviewing the archive operations.

### Stage 11 evidence · based on `e38d2fa`

- The [archive module](cargo_cleanup/experiments/archive.py) uses Deflate level 6. It checks the complete ZIP directory against the external inventory before streaming any member, then checks CRCs and SHA-256. Creation includes a full trial restore and a second scan of source file identities, sizes and modification times. Publication requires hard link support on the destination volume. Allow temporary space for the ZIP and one expanded copy.
- On Windows, `python -B -m unittest` from the skill directory passed all 75 tests, including [ten archive tests](tests/test_archive.py). A competing ZIP survived a simulated publication race. Source changes, corrupt or oversized entries, links, unsafe names and unapproved members stopped publication. Ruff checks including C408 and formatting passed.
- Verified the original Plan 18 ZIP against its recorded SHA-256, restored to a disposable folder, then independently checked 519 Vulkan and 519 DX12 captures (1,088,421,888 bytes) and four metadata files. All paths, sizes and hashes matched. The original ZIP and sidecars were unchanged. Only the temporary copy was discarded. Native POSIX coverage remains open.

## 12. Verify and document

- [x] Repeat discovery, CLI comparisons, Ruff formatting and lint checks including C408, skill validation and Markdown link checks. Record Windows and native POSIX results separately.
- [x] Update the [capture guide](references/captures.md#archive-and-restore-captures) with the approved archive, verification and recovery commands. Keep hash comparison first and the main skill short.
- [x] Record revisions, commands, results, skipped cases and remaining limitations here. Distinguish disposable fixture runs from real evidence checks.

### Stage 12 evidence · based on `b7cdf5f`

**Windows.** Python 3.14.2 passed all 77 tests with zero skips using `python -B -m unittest discover -s .agent/skills/smart-cargo-target-dir-cleaning-strategy`. The [CLI tests](tests/test_cli.py) cover explicit approvals, two backend runs, refusals on missing or existing paths and comparing restored captures with their original context.

**Disposable fixtures.** The recorded run under `experiments/cargo-cleanup/6c08c12/stage12-cli/` covered 84 invocations. Matched the 68 original calls to the Stage 5 baseline by command, options, exit status and output stream. All ten existing subcommand help texts matched. Top-level help lists the three new commands. Checked all 24 recorded file hashes and recomputed the nine review tokens.

**Plan 18.** Ran `verify-archive` and `restore-captures` with both trusted manifests. Independent checks matched all 1,038 paths, byte counts and SHA-256 hashes. Ran `archive-captures` with two `--set` pairs in disposable storage and verified the rebuilt 10.22 MiB ZIP. Container bytes can vary with ZIP metadata. The original ZIP and four sidecars retained their recorded hashes.

**Documentation and checks.** Ruff `format --check` and `check --extend-select C408` passed, as did skill validation and `git diff --check`. Parsed 24 documented commands without running handlers. Checked local Markdown links and included all four previously ignored reference guides so they travel with the skill.

**Native POSIX.** No registered WSL distribution or local container runtime was available. Repeat discovery on a native POSIX filesystem before closing the platform item in Stage 4. Windows path tests alone cannot verify that platform.

**Checkpoint E approved** — The user signed off on CLI compatibility and recovery of all 1,038 Plan 18 captures. Native POSIX verification remains a separate follow-up at Checkpoint B.

## Initial evidence

At checkout `25524eb`, a one-off review removed 5,811 scratch outputs from 16 folders under `target/voxel-rendering/`, totalling 14,415,671,760 bytes (13.43 GiB). Each original matched a retained SHA-256 digest. Rechecking 5,113 distinct surviving files covered every entry. All 7,357 other files in the selected folders remained. The local inventory at `experiments/capture-review-25524eb.json` maps original paths to survivors. Its metadata describes cleanup provenance only.

The subsequent archived build cleanup recovered 12.55 GiB across 12 groups (4,414 paths, 4,150 distinct files). The two largest groups were the isolated builds for [Plan 00017](../../plans/archive/plan_00017_forearm_rotation_continuity.md) and [Plan 00016](../../plans/archive/plan_00016_investigate_bone_rotational_anomalies.md). The one-off `experiments/archived-hashes-25524eb.json` integrity check verified 20,746 retained files, ten plans and both ordinary executables. Both historical manifests predate the capture format and remain local cleanup records.
