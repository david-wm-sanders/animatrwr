# animatrwr — Smart Cargo target cleaning

**Status** — Archived 17 December 2026 · Implemented and verified on Windows · Native Linux and macOS checks remain open

Extend the [cleaning skill](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md) with a portable Python tool. Help an agent explain what grew, find old build variants and remove exactly what it reviewed. Preserve the fast edit cycle for `cargo dev`.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Inventory](#stage-1--inventory) | Complete |
| 2 | [Read-only probe](#stage-2--read-only-probe) | Complete |
| 3 | [Selection and deletion](#stage-3--selection-and-deletion) | Complete |
| 4 | [Verification and handover](#stage-4--verification-and-handover) | Complete on Windows |
| 5 | [Historical experiments and plan references](#stage-5--historical-experiments-and-plan-references) | Complete on Windows |
| 6 | [Verified object ownership](#stage-6--verified-object-ownership) | Complete on Windows |
| 7 | [Retired debug outputs](#stage-7--retired-debug-outputs) | Complete on Windows |
| 8 | [Preferred debug refresh](#stage-8--preferred-debug-refresh) | Complete on Windows |

## Stage 1 — Inventory

- [x] Check Cargo metadata, aliases, worktrees, workspace targets and current experiments.
- [x] Measure logical sizes, file identities, link counts and the newest write anywhere in each incremental variant.

Read-only survey on Windows at `619790f`, 17 December 2026. One worktree, six packages, shared target and build directory at `./target`. The [dev alias](../../../.cargo/config.toml) runs with `bevy/dynamic_linking`. The [compute skinning comparison](../plan_00018_voxel_rendering.md) needs both renderer configurations and its saved evidence.

| Area | Logical GiB | Finding |
| --- | ---: | --- |
| All of target | 205.53 | 133,417 files, 179.24 GiB counting each file identity once |
| debug/deps | 88.05 | PDBs alone account for 61.19 GiB. A file in deps may belong to a workspace test |
| debug/incremental | 69.32 | 421 variants across 31 name groups, three working sessions |
| bone-rotation | 11.94 | Review separately with the research owner |
| debug/examples | 9.77 | Both current examples and retired probes |
| release | 7.68 | Preserve |
| voxel-rendering | 6.06 | Active investigation, preserve |

`animatrwr` accounted for 47.98 GiB across 97 incremental variants and `bevy_voxel_anim` for 13.56 GiB across 68. Of all incremental paths, 31.64 GiB had multiple links. Neither logical nor unique bytes predict physical savings. Every observed variant's latest write fell within about 28 hours. A fixed number of days would miss the growth.

## Stage 2 — Read-only probe

- [x] Put a standard-library Python CLI and tests beside the skill. Discover the root via Cargo, check Git and inventory without building by default.
- [x] Print sorted summaries for directories, dependency extensions, incremental groups, oldest variants and large binaries. Include stable IDs, sizes, UTC dates, protection reasons and machine-readable evidence.
- [x] Group whole incremental variants by stripping only the final suffix. Distinguish workspace names, possible dependencies and retired targets. Check the newest descendant. Treat age as a ranking signal only.
- [x] Count hard links once per device and file ID. Estimate which bytes would lose their last link across the entire selection. Report unknowns and skipped links.

## Stage 3 — Selection and deletion

```mermaid
flowchart LR
    A[Probe] --> B[Inspect sizes and old variants]
    B --> C[Verify live builds and save fresh inventory]
    C --> D[Agent selects exact IDs with evidence]
    D --> E[Review paths and estimated savings]
    E --> F{Approved and unchanged?}
    F -->|No| A
    F -->|Yes| G[Apply reviewed set]
    G --> H[Measure and verify warm builds]
```

- [x] Collect live Cargo outputs explicitly. Protect current binaries, their symbols and linked copies. Keep release, metadata, fingerprints, build scripts, arbitrary evidence and dependency libraries out of scope.
- [x] Allow reviewed obsolete incremental variants, including dependencies with independent evidence. Never infer ownership from hash similarity. Protect recent representatives, working sessions and uncertain layouts.
- [x] Require per-ID rationale, preview the exact selection, bind confirmation to that review and reconstruct it from the filesystem. Reject drift, busy builds, tracked paths, shared roots and traversal through links.
- [x] Remove only enumerated entries, report partial failure and measure free space before further builds. Verify retained caches before checking Cargo freshness.

## Stage 4 — Verification and handover

- [x] Test success and refusal paths on temporary fixtures. Use the real checkout for read-only validation only.
- [x] Rewrite the skill around the CLI, including dependency review, active renderer configurations and post-cleanup checks.
- [x] Record findings, portability limits and any follow-up. No live cleanup is part of this implementation.

### Results · 17 December 2026

[The tool](../../skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py) requires Python 3.11 or later. The default probe matched the independent survey above. It identified 75 hashed test executable and PDB pairs with workspace fingerprints. Four lacked a matching current target name. Preserve those pending separate investigation. No live builds were run, so the counts establish no deletion budget.

All eight [tests](../../skills/smart-cargo-target-dir-cleaning-strategy/test_cargo_target.py) passed on Windows with Python 3.14.2. The end-to-end test compiled a disposable Cargo package offline, protected its live test executable, removed a selected obsolete dependency cache and verified retained links. Other checks covered test symbols, unexpected files, busy processes, directory links, missing locks, stale metadata, changed manifests, tracked files, invalid IDs, replay and confirmation.

```text
python .agent/skills/smart-cargo-target-dir-cleaning-strategy/cargo_target.py probe --limit 10
python -B -m unittest discover -s .agent/skills/smart-cargo-target-dir-cleaning-strategy -v
```

**Follow-up** — Run the same fixtures on Linux and macOS before claiming native verification there. Use trusted local reports and a quiescent workspace. Process snapshots and metadata checks cannot exclude all concurrent writers. A fresh build cannot identify every reusable incremental variant. Require independent evidence for each ID. The first authorised real cleanup should record actual free-space change and dynamic viewer freshness using the skill.

## Stage 5 — Historical experiments and plan references

- [x] Add a separate `experiments` probe. Match runs against project plans, prioritise archived work and protect active, mixed and unidentified runs. Include source line numbers and exact candidate files in the report.
- [x] Keep experiment builds and numbered PNG sequences separately selectable. Preserve source, crates, scripts, logs, raw measurements, named captures and final previews. Keep ordinary Cargo profiles outside this workflow.
- [x] Require the agent to check indirect references and summarise test outcomes, benchmark measurements and decisions where removal would invalidate the evidence. Replace obsolete links before deletion and check the resulting documents afterwards.
- [x] Revalidate plan contents and target inventory during `review-experiments` and `apply-experiments`. Reject directly referenced files and changed reports. Use the [skill workflow](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#6-review-historical-experiments) for future cleanups.

**Verification · 17 December 2026** — All 11 tests passed on Windows. In a disposable workspace, adding an active plan invalidated an approved experiment review. Removing the conflict allowed the selected binary and symbols to be deleted while the source, logs, measurements, frames and final preview survived. The real read-only probe identified the archived package discovery run, held the rotation run shared by Plans 00016 and 00017, and found no selectable files in the point cloud baseline. No real experiment was cleaned or historical reference removed.

## Stage 6 — Verified object ownership

- [x] Match embedded rustc output paths across incremental sessions. Protect any live match and hold conflicting owners. Keep ordinary inspection free of object scans.
- [x] Compare workspace fingerprints with equivalent verified targets. Report retired feature declarations and newly required dependencies, including one matched workspace library dependency. Preserve per-ID review and corroboration.
- [x] Recompute evidence during review and apply. Require version 3 Cargo reports and include every workspace member manifest in drift checks.

**Verification · 17 December 2026** — All 27 tests passed on Windows. Ruff checks and formatting passed. A read-only replay used the saved build records and frozen age reference from the earlier verified inventory. All 501 groups matched the original tree. Of 342 initially reviewable groups, four incremental caches matched live outputs, 213 lacked complete ownership evidence, 24 remained inconclusive and one lacked a verified equivalent.

The other 100 groups comprised 63 incremental variants and 37 test pairs. They included the 96 earlier review leads and four additional `hollowrwr` groups from before `tempfile` became a required dependency in `d10e4ae`. Together they accounted for an estimated **58.45 GiB** of last-link bytes. No real files were selected or removed. Generate a fresh verified report before cleanup.

The embedded path convention remains toolchain-dependent. A sample of 30 files each from `dep-graph.bin`, `query-cache.bin`, `work-products.bin` and `metadata.rmeta` yielded no matching hashed output paths. Keep objectless variants unresolved pending independent evidence.

## Stage 7 — Retired debug outputs

- [x] Add a separate [retired program inventory](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#retired-debug-outputs) for experimental tests, binaries and examples. Check Cargo targets, fingerprints, dep-info, source presence, plan references and verified live outputs.
- [x] Group executable and PDB companions. Protect top-level debug aliases by default. Support explicit review of matching hard links together with the original pair.
- [x] Require two independent reasons, preserve the six-hour minimum age and revalidate the complete selection before removal.

**Verification · 17 December 2026** — All 32 tests passed on Windows, including a disposable CLI cleanup with four hard-linked paths, plan drift rejection and retained metadata checks. POSIX executable permissions were simulated. Native Linux and macOS checks remain open.

The read-only scan matched the earlier inventory and found 15 groups totalling 18.06 GiB of unique data. With the saved build records and ages at this scan, eight groups totalling 9.35 GiB were available for review. Including matching aliases added the older `pool_audit` pair for a total of 10.67 GiB across nine groups. Six groups were under six hours old. These figures are estimates. No real outputs were removed.

## Stage 8 — Preferred debug refresh

- [x] Replace the debug profile at the user's request. Retain the previous profile until the replacement builds and the repeated dynamic build is fresh. Preserve release, experimental outputs and logs.
- [x] Make [review-refresh and apply-refresh](../../skills/smart-cargo-target-dir-cleaning-strategy/SKILL.md#preferred-fast-path--refresh-the-debug-profile) the preferred workflow for substantial cleanups. Keep the selective paths for other cases.
- [x] Test an offline rebuild, review drift, unexpected files, links, recovery on build failure and refusal to remove the previous profile if Cargo still rebuilds the viewer.

### Windows results · 17 December 2026 · based on `d791371`

| Measurement | Before | After |
| --- | ---: | ---: |
| Whole target, logical | 203.69 GiB | 44.65 GiB |
| Whole target, unique file data | 178.56 GiB | 40.79 GiB |
| Debug, unique file data | 150.96 GiB | 13.19 GiB |
| Release, unique file data | 6.62 GiB | 6.62 GiB |

The final inventory measured 43.80 GB of unique data and 47.95 GB counting every path. The volume gained about 136 GiB of free space during the refresh. Concurrent disk activity and filesystem allocation affect this figure.

The locked offline default build took 241.51 seconds. The dynamic build took 244.07 seconds including a wait for Rust Analyzer. The repeat took 0.64 seconds with 0 of 413 targets rebuilt. Rust Analyzer refreshed its two flycheck logs and wrote additional check artifacts. A follow-up inventory confirmed the retained area counts and sizes after accounting for the logs. The last two dynamic builds took 0.54 and 0.41 seconds with zero rebuilds. These are no-change builds without launching the UI.

The live refresh used a temporary recovery directory under `experiments/` before the commands were implemented. The tool keeps recovery inside the ignored target directory to avoid moving generated source into the editor's project tree. Its review passed on the refreshed workspace. The full command workflow ran on disposable fixtures. All 35 tests passed on Windows.
