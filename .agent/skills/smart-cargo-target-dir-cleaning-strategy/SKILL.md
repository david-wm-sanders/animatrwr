---
name: smart-cargo-target-dir-cleaning-strategy
description: Inspect Cargo disk use and recover space. Prefer a reviewed debug profile refresh for large animatrwr cleanups, then warm cargo dev. Also support selective cleanup of incremental caches, tests, retired binaries and archived experiments on Windows, Linux and macOS.
---

# Smart Cargo target dir cleaning strategy

Use [cargo_target.py](cargo_target.py) from the workspace root with Python 3.11+, Git and Cargo. It uses the standard library. Replace `python` with `python3` or `py -3.11` where appropriate. The commands below work in PowerShell and POSIX shells.

**For inspection, run the relevant probe and stop.** For a large cleanup, prefer the [debug refresh](#preferred-fast-path--refresh-the-debug-profile) below. For selective work, use steps 1–5 for Cargo caches, [retired debug outputs](#retired-debug-outputs) for old experimental programs and [step 6](#6-review-historical-experiments) for historical experiment directories. Only apply a cleanup after the agent has reviewed the evidence and the user has authorised that scope.

## Preferred fast path — Refresh the debug profile

Use this first for **substantial space recovery** when the user authorises replacing the entire debug profile and accepts a one-time rebuild. It saves investigation time by replacing all debug variants together. The cold build can take several minutes. Keep the selective workflow below for a small cleanup, limited disk headroom, other workspaces, or requests to preserve test, example or experimental build speed. For a size enquiry, run the inspection in step 1 only.

**Scope.** The refresh covers the whole workspace `target/debug/`, including current and recent artifacts, dependency libraries, incremental sessions, all examples, tests and hard links within that directory. The age and per-ID rules below apply to selective cleanup only. Preserve release, historical experiment directories, logs outside debug and the rest of the workspace. Never use an unscoped `cargo clean` for this task.

1. Inspect the profile and check for manually stored inputs or results. Inspect any nonstandard build-script outputs. Keep irreplaceable data out of the replacement scope. Check the [dev alias](../../../.cargo/config.toml), available space and offline dependencies. Stop builds, close the viewer and pause automatic editor checks where possible. Rust Analyzer can trigger a workspace check after the profile moves. Do not kill editor processes.
2. Preview the exact directory and its measured footprint. Choose a **new** report filename outside `target/`. Ensure enough free space to build a second debug profile alongside the first. Include headroom for temporary files, linking and editor activity. The review token confirms the scope. It does not grant permission to replace the profile.

```text
python .agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py review-refresh --save experiments/debug-refresh.json
```

3. After verifying the requested scope, use the printed token with the same report. The dedicated refresh commands apply to animatrwr. Review again if the target inventory or workspace configuration changes.

```text
python .agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py apply-refresh experiments/debug-refresh.json --confirm TOKEN
```

4. The tool moves the old profile to `target/.previous-debug` on the same volume. It builds at the original path using locked offline Cargo. It runs the normal build once and the dynamic build twice. The final pass must report the viewer and zero rebuilt targets. No window opens. Only after matching the backup, retained files and manifests does it remove the reviewed old contents. It verifies survivors and reports timings and net space change.
5. Record the before and after sizes, actual free-space change, cold timings, repeat timing, rebuild count and limitations. If needed, run the read-only size probe again. Finish with the dynamic viewer warm. Skip the full verification matrix on this path unless requested. The first subsequent tests, examples or other configurations can rebuild. A fresh no-change build does not measure edit-to-run time.

**Space and timing reference.** The [first Windows refresh](../../plans/archive/plan_00021_smart_cargo_target_cleaning.md#stage-8--preferred-debug-refresh) took about eight minutes for both builds. The new debug tree occupied 13.19 GiB of unique data, plus temporary space during compilation. A subsequent dynamic build took 0.41 seconds. Allow for changes in dependencies, linkers and hardware. Cargo can rewrite `.rustc_info.json` and Rust Analyzer can update `flycheck*/stdout` and `stderr` during builds. The tool leaves those files alone and excludes their changes from the retained-file comparison during the rebuild.

**Recovery.** If interrupted, keep both directories. Inspect the error and compare the backup with the reviewed inventory. A failure during removal can leave a partial backup. Never overwrite a recovery copy, assume a partial copy is intact or automatically delete the new build. If the previous profile is intact and restoration is needed, stop Cargo, check the exact paths and identities, move the failed build to a fresh recovery location and rename the complete previous profile back to `debug`. Verify the dynamic build. If the new profile is good, resolve the failure and independently verify any remaining backup before authorising its removal.

## 1. Inspect without building

```text
python .agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py probe --limit 12
```

The probe asks Cargo for offline metadata and scans the workspace's dedicated `target/`. It requires matching target and build roots. It skips links, reparse points, detected mounts and unreadable paths. An incomplete inventory cannot be applied. Inspect overrides, other checkouts and build activity if the layout is unexpected.

- Show the user the largest areas, dependency extensions, incremental groups and test binaries grouped by package and target. Sizes use GiB for large groups and smaller units as needed. Candidate counts separate protected, working, unresolved and reviewable groups. Review size is the logical total for reviewable groups only.
- The probe lists priority candidates first and defaults to `--age-window 6,12` for the additional detail tables. Use `--age-window all --limit 0` for every detail row. This filter cannot change the policy below.
- Add `--save experiments/target-inspection.json` for a complete inventory of candidates, holds and session names across all ages. Use a fresh filename in an existing private directory outside `target/`.
- **Logical** counts every path. **Unique** counts each device and file ID once within that row. **Last link** estimates bytes whose final link would disappear. Recalculate this across the selection. Summing individual estimates misses links shared across candidates. Sparse files, compression and other disk activity can change actual savings.
- **Review** marks a candidate for investigation. Dates are UTC and use the newest modification anywhere within the variant. A frequently reused cache can be old. A no-change build may leave all its timestamps untouched.
- Check [active](../../plans/) and [archived plans](../../plans/archive/) before recommending removal of experiment binaries, benchmark references or captures. The ordinary Cargo workflow leaves these areas intact.

## 2. Establish live outputs for an authorised cleanup

Check [Cargo aliases](../../../.cargo/config.toml), profiles, active feature sets and `git worktree list`. Pause background builds and close the viewer. Use a trusted local checkout. Cargo builds can run build scripts, compile and relink. Avoid this step for a size enquiry.

```text
python .agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py probe --verify-builds --features bevy_voxel_anim/experimental-compute-skinning --save experiments/target-live.json
```

Use the compute feature while the [renderer experiment](../../plans/plan_00018_voxel_rendering.md) is active. Repeat `--features` for other build configurations, using commas for features enabled together. Check feature names against current manifests.

The verified probe runs locked offline workspace no-run tests, examples, standalone and Bevy-enabled catalogue tests, extra builds, the default build and two dynamic viewer builds. Its **Build verification** table lists each command, total targets, rebuilt targets and elapsed time. Each JSON `builds` record includes `duration_seconds` measured with a monotonic clock. Older reports show `n/a` for missing timings. Inspect the artifact records for target kinds, features, profiles, filenames and freshness. Keep all active configurations, even if they share a top-level executable.

The first dynamic build can relink the viewer. The repeated build should report the viewer executable and zero rebuilt targets. If the tool warns about an unexpected rebuild or missing viewer, investigate and repeat the verified probe before cleanup. The warning also appears when reviewing or applying that report. It does not block the command.

The verified probe also reads object files and compares Cargo fingerprints. Allow extra time for large caches. The plain probe skips these reads. Use a fresh **version 3** verified report for cleanup. Earlier reports lack object-owner protection and cannot be reviewed or applied. Review and apply repeat the checks against the saved build records and compare all workspace manifests, including tools outside `crates/`.

## 3. Review the evidence

### Interpret verified matches

Start with the **Verified evidence** table. It covers the groups left after the ordinary protections, across all ages. Last-link bytes are recalculated per finding. Always measure the exact selection again during preview.

| Finding | What to do |
| --- | --- |
| `live` | Keep the whole variant. At least one object points to a verified output, even if Cargo left the timestamps untouched. |
| `conflict` | Keep the whole variant. Object owners disagree with each other or with the variant name. Both this and a live match block selection. |
| `review change` | Inspect the old and verified fingerprints. Confirm the change against manifests, Git history and active configurations before proposing removal. |
| `inconclusive` | An equivalent target exists, but the comparison found no decisive feature or dependency change. Preserve potentially useful variants. |
| `no verified equivalent` | Check separate builds, removed targets and historical plans. Require independent evidence. |
| `unresolved` | Ownership or fingerprint data is missing, incomplete or unsupported. Keep the group unless separate evidence establishes retirement. |

Inspect `candidates[ID].comparison` in the verified JSON. This example reads one finding without running Cargo again.

```powershell
$report = Get-Content -Raw experiments/target-live.json | ConvertFrom-Json
$id = 'replace-with-id'
$report.candidates.$id.comparison | ConvertTo-Json -Depth 8
```

**Object ownership.** For each otherwise selectable incremental variant the script searches every session's `.o` and `.obj` files for a rustc path under this workspace's `target/debug/deps` or `target/debug/examples`. The path must include the hashed target, the same object stem and the `.rcgu.o` ending. Reads are chunked and hard-linked copies share a scan. One live match protects the whole cache. A change finding requires a single consistent owner, matched objects throughout and no objectless sessions. This string pattern was observed on Windows. Other toolchains can omit it. Never treat a missing string as proof of disuse.

**Fingerprint comparison.** Match the package, target kind and name, toolchain, source path, profile, configuration, compile kind and Rust flags. Compare declared features against all matching verified builds. A disabled feature can still be declared. Check for unconditional dependencies required by current Cargo metadata and present in every matching build but missing from the old fingerprint. The script also follows one workspace library dependency when Cargo's little-endian fingerprint marker identifies it uniquely. These private Cargo formats may change.

Use `fingerprint`, `replacements` and `changes` to explain the finding. Each change records the source, verified alternatives, retired feature names and new required dependencies. Check enabled features, standalone builds and custom build matrices yourself. A flagged change never selects a group or supplies either required rationale automatically.

### Apply the age and evidence rules

Use the newest write anywhere in each Cargo group. The probe freezes ages at its recorded UTC time through review and apply. Generate a new verified probe to reassess older work. Existing protections always take precedence. Historical experiments use the separate plan-based policy in step 6.

| Age at probe | Policy |
| --- | --- |
| Under 6 hours, including future timestamps | Protected. The tool rejects selection. |
| 6 through 12 hours inclusive | Require two independent checks per ID. Use `--select` for the reason the build is obsolete and `--corroborate` for separate evidence, such as the verified replacement. |
| Over 12 hours | Prioritise review by estimated last-link bytes. Still require evidence for each ID. |

Check that the two reasons actually establish different facts. The script rejects missing and repeated explanations but cannot judge their substance. Age alone never establishes obsolescence.

| Selection | Required evidence |
| --- | --- |
| Whole `debug/incremental/<name>-<variant>` | Identify which build became obsolete using session history, changed manifests, feature sets, fingerprint dependencies or removal of a probe. Verify the replacement and exclude **all** current uses. |
| Dependency incremental cache | Check the package, version, source and features in the lockfile, dependency tree and fingerprints. Confirm a superseded graph or removed dependency. Check standalone builds too. A name match alone cannot distinguish a dependency, workspace target or retired example. |
| Hashed workspace tests in `debug/deps` | Open the listed `.fingerprint/<package>-<hash>/test-*.json`. Match package, target kind, features, profile and dependencies against a verified replacement. Review the executable and matching PDB together on Windows. Check any separate debug information on other platforms. |

Cargo artifact hashes and incremental suffixes differ. Never infer a mapping from similar names or dates alone. Keep distinct library, binary, example, test, check, Clippy, default, dynamic and experimental caches. Protect `bevy_dylib`, its import library and third-party outputs. The tool holds working sessions, unrecognised layouts, variants touched during verification and at least the newest remaining complete variant per name. These are minimum protections. Keep any other potentially live variants even when selectable.

The ordinary Cargo workflow accepts only whole recognised incremental variants and hashed test outputs. Never prune sessions inside a retained variant. Leave dependency libraries, unversioned executables, release builds, fingerprints, locks, examples and research artifacts outside this selection. Avoid blanket `cargo clean`.

### Retired debug outputs

Use a separate report for old experimental tests, binaries and examples in `debug/deps` and `debug/examples`. This covers programs such as temporary renderer probes that disappeared from Cargo's target list. Start with a read-only inventory.

```text
python .agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py probe --retired --age-window all --limit 0 --save experiments/retired-inspection.json
```

1. Inspect `candidates[ID].paths`, `evidence`, `hold` and last-link estimates. The tool excludes current targets and locked dependency names. It checks Cargo fingerprint ownership, the exact output rule in the matching `.d` file and the Rust entry point. Missing fingerprints or ambiguous ownership can exclude a file entirely. An unlisted file stays untouched.
2. Check Git history, manifests, scripts, source trees and plans for the target and package names. Verify the probe is retired and its measurements survive. An absent target can belong to another active checkout, feature combination or ongoing experiment. For a renamed binary sharing `src/main.rs`, verify the old package and build command explicitly. The script checks the recorded Cargo package name. It cannot establish retirement from that name alone.
3. On Windows review the executable and PDB together. On POSIX check executable permissions and separate symbols. Keep partial groups, surprising links, live outputs and files referenced by plans. If a reference must change, follow [the evidence preservation steps](#preserve-evidence-before-deletion) and probe again. Keep sources, fingerprints, `.d` files, libraries and benchmark evidence.
4. **Top-level debug hard links are protected by default.** If the approved scope includes aliases, add `--include-debug-aliases` to the retired probe. This only admits an unhashed binary's matching top-level links with the same file identities, allowing Cargo's hyphen/underscore spelling. A Windows pair must have both aliases. Count each file once and review every path. Unrelated top-level files are never candidates.
5. For an authorised cleanup, run the verified probe using the active configurations from step 2. It checks live output identities and skips incremental object scans in this mode. Every retired group requires **two independent reasons** at any selectable age. The six-hour protection still applies.

```text
python .agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py probe --retired --verify-builds --features bevy_voxel_anim/experimental-compute-skinning --save experiments/retired-live.json
python .agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py review experiments/retired-live.json --select "ID=Temporary test removed in REV" --corroborate "ID=Verified replacement and retained results in PLAN" --save experiments/retired-review.json
```

Use actual IDs and evidence. Follow steps 4–5 with `retired-review.json` and its token. Review and apply recheck the plan hashes, target list, files and aliases. Any cleanup changes the inventory, so regenerate other reports before continuing.

## 4. Preview and apply

Use IDs from the verified probe. Replace the example ID and rationale with specific evidence. Repeat `--select "ID=reason"` for every candidate. Read the preview, including companion files, session names, totals and potential rebuilds. Report the proposed set to the user and respect any requested approval checkpoint.

```text
python .agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py review experiments/target-live.json --select "ID=Retired probe, verified removed at revision REV" --save experiments/target-review.json
python .agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py apply experiments/target-review.json --confirm TOKEN
```

For a 6–12 hour group, include both `--select "ID=Probe removed in REV"` and `--corroborate "ID=Verified replacement TARGET in the live build report"` in the same review command. Replace placeholders with actual evidence. Both explanations are bound to the confirmation token.

Use only your own unmodified reports. The token identifies the reviewed data. It cannot authenticate a report from another person. Keep the workspace idle throughout. The tool checks for busy processes, tracked target files, multiple worktrees and metadata changes. It reconstructs paths from the scan and checks parents and identities again during deletion. These checks cannot prevent a concurrent writer racing the tool. If anything changes, stop and start over with a fresh probe. Deletion is permanent and a failure may leave partial progress.

## 5. Check retained builds

Read the removal count, measured free-space change and retained-file verification **before** rebuilding. On any mismatch inspect the survivors first. After a successful cleanup, check the dynamic viewer first.

```text
cargo build --locked --offline --features bevy/dynamic_linking
```

Then repeat step 2 with a fresh report filename. Compare the build records and timings. Finish with the dynamic viewer warm and its second build fresh. Report reclaimed space, the largest remaining groups, skipped items, missing sessions and unexpected recompilation or relinking. A warm no-change build measures freshness. Only an actual edit can establish edit-to-run time. Never touch tracked sources to force a rebuild.

## 6. Review historical experiments

Start with the project's planning directories. Read the status, decisions, review log and outstanding comparisons for each relevant plan. **Prioritise experiments owned by archived plans**, then rank by recoverable bytes and age. Archiving alone does not establish that an experiment is disposable. Check whether a later investigation still uses its baseline.

```text
python .agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py experiments --limit 0 --save experiments/runs.json
```

This read-only probe requires no live builds. It searches Markdown under `.agent/plans/`, `.agents/plans/`, `plans/` and `docs/plans/`, including their `archive/` subdirectories. It groups direct files separately from child runs. An active reference to a parent directory can protect multiple runs. The report lists plan locations and line numbers under `runs`, and exact file lists under `candidates[ID].paths`.

The tool detects ripgrep (`rg`) on PATH and uses it to search the scanned Markdown files, including ignored plans. If ripgrep is missing or its output is incomplete, Python searches all plans. Python always hashes the full documents so edits outside matching lines also invalidate a review. File identity, link checks and deletion use Python throughout.

| Status | Agent action |
| --- | --- |
| Archived | Review first. Verify the run is retired and the results will survive. |
| Active or mixed | Keep. Check whether an active plan depends on an archived comparison. |
| Unknown | Keep. Search for the experiment name, revision, script, filename and related work before deciding ownership. |

Search other project planning locations, skills, README files and scripts too. The scanner follows literal paths and historical IDs. It can miss indirect links through another plan, variables, aliases or prose. Hold a candidate whenever the evidence conflicts. Never edit a live reference merely to make a run selectable.

### Preserve evidence before deletion

1. Read the relevant logs, CSVs, timing reports and comparisons. Keep source trees, crates, manifests, scripts, source archives, settings, logs and raw measurements. Identify any irreplaceable files under `target/` and recommend a durable home.
2. For every plan that points at selected files, check whether the results already stand on their own. Where needed, summarise the revision, command or settings, hardware, test counts and outcome, benchmark baseline and comparison with units, visual findings, decision and caveats. Use measured figures only. If important evidence cannot be recovered, retain the files.
3. Replace links and prose that would point at removed files with the verified summary or a durable reference. Preserve valid links and reproduction commands. Keep key visual comparisons in the project's reference directory when appropriate. If the last path disappears from a plan, an optional Markdown comment such as `<!-- experiment: study/revision -->` records historical ownership without a dangling link. Use the actual run ID, with no target prefix.
4. **Run the probe again after any plan edit**, using a fresh report name. A changed plan invalidates earlier reports and reviews. Inspect the refreshed file list. The tool holds groups containing directly referenced files. The agent writes and checks the summaries.

### Select and verify

Review build outputs first. A build ID covers executable and symbol files for one run, plus recognised compiled artifacts inside nested Cargo profiles. A separate frames ID covers a directory's numbered PNG sequence. Select frames only when the scope includes old media and you have verified they are disposable intermediates. Preserve approved baselines, named captures, final animations and unresolved pixel comparisons. If even one file in a group needs to stay, skip that group.

```text
python .agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py review-experiments experiments/runs.json --select "ID=Archived plan NUMBER, results retained under SECTION" --save experiments/runs-review.json
python .agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py apply-experiments experiments/runs-review.json --confirm TOKEN
```

Use the same authorisation, trusted reports and idle-workspace checks as step 4. After applying, check the actual removed paths against every affected document, including archived plans. Verify links, inspect the documentation diff and confirm the retained source and evidence still exist. If interrupted, reconcile the summaries with the actual files. Report recovered space, skipped runs and plan updates. Experiment-only cleanup leaves the primary Cargo profiles alone.

## Test the tool

Run [the tests](test_cargo_target.py) with builds idle. They create disposable files and a temporary Git and Cargo workspace with no third-party dependencies. The real workspace is never a deletion fixture.

```text
python -B -m unittest discover -s .agent/skills/smart-cargo-target-dir-cleaning-strategy -v
```
