# Experiment captures and historical evidence

Use [the skill's command setup](../SKILL.md) for `$tool`. Run these commands from the workspace root.

## Transparent NTFS compression

On Windows with NTFS, keep raw captures usable in place. Preview specific experiment directories, review the counts and confirm the scope with the user before applying. The preview reports logical bytes. Check the audit for actual savings. Run outside timing and stop concurrent writers.

```powershell
python "$tool" compress-captures target/study
python "$tool" compress-captures target/study --apply --save experiments/study-ntfs.jsonl
```

The command skips already compressed files, PNG, WebP and build directories. It passes only individual raw files to `compact.exe`. It rejects hard-linked captures and incomplete scans. Each batch records the original SHA-256 before compression and verifies the same file afterwards. Use a fresh audit path. After an interruption, compare any `pending` entries lacking a matching `verified` line against the saved hashes before resuming. A new preview skips already compressed files even if verification was interrupted.

For new runs, prepare the capture root once. If it already exists, check its `Compressed` attribute first. Use a fresh empty subdirectory when the existing root contains files and lacks compression.

```powershell
New-Item -ItemType Directory -Path target/captures
python "$tool" compress-captures target/captures --inherit
python "$tool" compress-captures target/captures --inherit --apply --save experiments/captures-root-ntfs.jsonl
```

Direct new captures to `target/captures/<study>/<run>/`. New files of **every format** and new subdirectories inherit the setting. Existing files moved into the tree may retain their original attributes. Keep executables, Cargo profiles and timing outputs elsewhere. Recheck inheritance if the root is recreated. To undo compression, allow space for expansion and use `compact.exe /U` on specific files or the directory. Unmarking the directory alone changes future writes.

## Formats and metadata

Record approved outputs once. Use a fresh filename outside `target/`. Keep a local manifest under `experiments/` or a small, reviewed baseline in the owning plan's references. Never replace a baseline without approval. Compare each new run using the same relative paths. A match needs only the JSON and new outputs. Keep backend, scene, pass, frame and repeat in paths or settings. Equal files are independent cases.

```text
python "$tool" record-captures target/study/approved --context experiments/old.json --input model=experiments/model.xml --save experiments/baseline.json
python "$tool" compare-captures experiments/baseline.json target/study/new --context experiments/new.json --input model=experiments/model.xml --save experiments/comparison.json
```

Both commands hash raw `.rgba`, `.rgb`, `.ids`, `.compute`, `.bits`, `.coverage` and `.candidates` files plus encoded PNG and WebP bytes. Other files remain outside the comparison. Repeat `--input NAME=FILE` for matching logical inputs. Supply the actual producing settings for each run via `--context`. Unknown settings limit the conclusion to byte equality and the declared conditions.

```json
{
  "revision": "f8f2f3d",
  "patches": "working tree at 7C.7B.4",
  "backend": "Vulkan",
  "gpu": "RTX 5070 Ti",
  "width": 512, "height": 512, "samples": 4,
  "format": "premultiplied RGBA8",
  "cases": {"poses/*.rgba": {"scene": "running", "camera": "7C.7A"}}
}
```

`cases` maps case-sensitive patterns to overrides. Use `/` between directories. A `*` can span directories. Additional settings include `driver`, `toolchain`, `features`, `view`, `frame`, `pass` and `settings`. Changes in `revision`, `patches` or `command` are informational. The tool never runs a stored command.

Interpret exit codes. **0** means matching inventory, bytes and declared settings. **1** means invalid data or a stopped scan. **2** means missing, extra, changed or incompatible cases. The console shows up to ten examples per category. Use `--save` for the full comparison. Keep [visibility counter and slot checks](../../../../tools/voxel-visibility/compare.py), visual checks and timing comparisons separate. A slot permutation or different image encoding can change bytes without changing the visible result.

On differences, repeat the comparison with `--retained DIR` to search for verified copies of affected originals. For remaining cases, replay just those old outputs into an isolated directory under their original relative paths and add `--replay DIR`. A replay matching the old hash supplies evidence for inspection. An `unreproduced` case means the replay itself differs. Keep both results and investigate before attributing a regression. Neither outcome accepts a changed candidate.

## Archive and restore captures

Start with [hash comparison](../SKILL.md#compare-experiment-captures). A matching run needs no extraction. Archive when the original files matter, including independent runs with identical pixels. Keep each trusted manifest and its optional `<run>.context.json` beside the ZIP. Protect these files separately so you can verify the ZIP against an approved inventory.

For example, start with approved `Vulkan.json` and `Dx12.json` under `experiments/evidence/`. Use the manifest stem for the run name. If you recorded a separate settings file, keep it as `Vulkan.context.json` or `Dx12.context.json`. Each context must reproduce the manifest's global settings and per-case overrides.

```text
python "$tool" archive-captures experiments/evidence/run.zip --set experiments/evidence/Vulkan.json target/vk --set experiments/evidence/Dx12.json target/dx
python "$tool" verify-archive experiments/evidence/run.zip --manifest experiments/evidence/Vulkan.json --manifest experiments/evidence/Dx12.json
python "$tool" restore-captures experiments/evidence/run.zip experiments/restored --manifest experiments/evidence/Vulkan.json --manifest experiments/evidence/Dx12.json
```

- **Create** — Repeat `--set MANIFEST FOLDER` for every run. Each folder's supported captures must match its manifest exactly. Logs, source files and other unsupported formats stay outside the ZIP. Use a fresh ZIP path in an existing directory outside `target/` and the source trees. Allow space for both the compressed ZIP and a full trial restore. Publication requires hard links on that volume.
- **Verify** — Repeat `--manifest FILE` for every run. Verification streams all members and checks names, sizes, CRCs and SHA-256 without writing restored files. Use only trusted external manifests. They set the extraction limits.
- **Restore** — Use a fresh destination outside `target/` with an existing parent. After verification, the example publishes `experiments/restored/Vulkan/` and `experiments/restored/Dx12/` plus their metadata. Point `compare-captures` at the relevant run directory and supply the original context and inputs where applicable.

If verification fails, keep the ZIP, original manifests, contexts and any loose files. Check for omitted runs, changed metadata or damaged media. Recover missing records from a trusted copy. Never approve a replacement baseline from an unverified ZIP. Archival leaves the sources in place. Any subsequent cleanup needs its own review and authorisation.

## Duplicate review

Use an approved sibling directory and its `record-captures` baseline. The example checks other runs under `target/study/` and leaves `approved/` intact.

```text
python "$tool" experiments --keep target/study/approved --baseline experiments/baseline.json --save experiments/duplicates.json
```

Review `candidates[ID].copies` and the plan references. Only archived runs qualify. The tool groups raw captures by directory, excluding encoded media, builds and source trees. An unmatched file holds the raw group. Each candidate needs an actual survivor with the same bytes in the approved tree. The same relative path takes preference. Check for indirect dependencies such as scripts that construct filenames or HTML that loads a sequence dynamically. Keep any unresolved group.

Use [the same review and apply commands](../SKILL.md#review-and-apply) with `duplicates.json` in place of `runs.json`. Keep both reports outside `target/`. The review records original and retained paths, identities, sizes and hashes. During apply the tool writes `<review>.progress.jsonl`. Check for a final `verified` record. After interruption, reconcile the logged removals against the review and disk, verify survivors and probe again with new filenames. Never reuse a partial review.

For example, a historical dry run found 515 poses and four alpha controls. The Vulkan and DX12 files matched byte for byte. Plan 18 still required independent backend evidence. The probe reported two protected groups and **0 B** eligible. Check the status before counting space as recoverable.

## Historical builds and frames

Start with the project's planning directories. Read the status, decisions, review log and outstanding comparisons for each relevant plan. **Prioritise experiments owned by archived plans**, then rank by recoverable bytes and age. Archiving alone does not establish that an experiment is disposable. Check whether a later investigation still uses its baseline.

This read-only probe requires no live builds. It searches Markdown under `.agent/plans/`, `.agents/plans/`, `plans/` and `docs/plans/`, including their `archive/` subdirectories. It groups direct files separately from child runs. An active reference to a parent directory can protect multiple runs. The report lists plan locations and line numbers under `runs`, and exact file lists under `candidates[ID].paths`.

The tool detects ripgrep (`rg`) on PATH and uses it to search the scanned Markdown files, including ignored plans. If ripgrep is missing or its output is incomplete, Python searches all plans. Python always hashes the full documents so edits outside matching lines also invalidate a review. File identity, link checks and deletion use Python throughout.

| Status | Agent action |
| --- | --- |
| Archived | Review first. Verify the run is retired and the results will survive. |
| Active or mixed | Keep. Check whether an active plan depends on an archived comparison. |
| Unknown | Keep. Search for the experiment name, revision, script, filename and related work before deciding ownership. |

Search other project planning locations, skills, README files and scripts too. The scanner follows literal paths and historical IDs. It can miss indirect links through another plan, variables, aliases or prose. Hold a candidate whenever the evidence conflicts. Never edit a live reference merely to make a run selectable.

Review build outputs first. A build ID covers executable and symbol files for one run, plus recognised compiled artifacts inside nested Cargo profiles. A separate frames ID covers a directory's numbered PNG sequence. Select frames only when the scope includes old media and you have verified they are disposable intermediates. Preserve approved baselines, named captures, final animations and unresolved pixel comparisons. If even one file in a group needs to stay, skip that group.

## Preserve evidence before deletion

Use the [hash-first workflow](../SKILL.md#compare-experiment-captures) for deterministic outputs in scope. Keep archived build inventories separate. The cleaning tool's plan and file identity checks still apply.

1. Read the relevant logs, CSVs, timing reports and comparisons. Keep source trees, crates, manifests, scripts, source archives, settings, logs and raw measurements. Identify any irreplaceable files under `target/` and recommend a durable home.
2. For every plan that points at selected files, check whether the results already stand on their own. Where needed, summarise the revision, command or settings, hardware, test counts and outcome, benchmark baseline and comparison with units, visual findings, decision and caveats. Use measured figures only. If important evidence cannot be recovered, retain the files.
3. Replace links and prose that would point at removed files with the verified summary or a durable reference. Preserve valid links and reproduction commands. Keep key visual comparisons in the project's reference directory when appropriate. If the last path disappears from a plan, an optional Markdown comment such as `<!-- experiment: study/revision -->` records historical ownership without a dangling link. Use the actual run ID, with no target prefix.
4. **Run the probe again after any plan edit**, using a fresh report name. A changed plan invalidates earlier reports and reviews. Inspect the refreshed file list. The tool holds groups containing directly referenced files. The agent writes and checks the summaries.

After [review and apply](../SKILL.md#review-and-apply), check removed paths against active and archived documents. Verify the links and the surviving source and evidence. Report recovered space, skipped runs and any plan updates.
