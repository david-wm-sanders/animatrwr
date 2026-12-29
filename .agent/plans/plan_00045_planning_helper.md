# animatrwr — Read-only planning helper

**Status** — Proposed · Scope approved in [Plan 23](archive/plan_00023_agent_guidance.md#checkpoint-c-review) · Implementation has not started

Help a contributor choose the next plan number, find broken links and preview an archive move without changing the checkout. Keep the [planning checklist](../../AGENTS.md#planning-checklist) usable without Python.

## Handover

- **Resume** — [Stage 1](#stage-1--inventory-and-numbering). Confirm the report format and inventory rules.
- **Last verified** — [Plan 23's rehearsal](archive/plan_00023_agent_guidance.md#stage-6-results) at `a5e4c04` proposed 965 path edits across 24 files. Sixteen documents matched the eventual text exactly. Eight still needed review.
- **Review** — No implementation approved yet. Stop at Checkpoint A after link checks.
- **Next action** — Once requested, start with a disposable tree containing an archived plan and an ignored draft with a higher number.
- **Known limits** — The rehearsal used Windows with simulated POSIX paths. Complex Markdown and a native POSIX filesystem still need testing.

## Progress

| Stage | Deliverable | Status |
| --- | --- | --- |
| 1 | [Inventory and numbering](#stage-1--inventory-and-numbering) | Proposed |
| 2 | [Link and handover report](#stage-2--link-and-handover-report) | Pending · Checkpoint A |
| 3 | [Archive preview](#stage-3--archive-preview) | Pending |
| 4 | [Replay and adoption](#stage-4--replay-and-adoption) | Pending · Checkpoint B |

## Boundaries

Proposed interface from the workspace root using Python's standard library and local Git. Print results to stdout and diagnostics to stderr. Keep output stable for review. No writes, network access, staging, commits or archive operations. Leave templates, approvals, task transfers and actual edits to the contributor.

```sh
python scripts/plans.py next
python scripts/plans.py check
python scripts/plans.py preview-archive .agent/plans/plan_NNNNN_name.md
```

## Stage 1 — Inventory and numbering

- [ ] Scan direct plan files in `.agent/plans/` and `archive/` on disk, including ignored drafts. Exclude `ref/` and unrelated files. Detect ambiguous names, duplicate IDs, case collisions and unreadable or linked paths.
- [ ] Return the highest number plus one, padded to five digits. Start at 00001 for an empty tree. Never reuse gaps, wrap past 99999 or reserve a number. Recheck before manual creation.
- [ ] Show the working revision and scan scope for reports. Use relative paths with forward slashes. Distinguish tracked files, local drafts and missing files. Never follow a link outside the repository.

## Stage 2 — Link and handover report

- [ ] Check tracked Markdown across the repository plus local plan drafts. Resolve relative links from the source document. Cover images, directory links, encoded paths, same-page fragments and duplicate headings. Exclude code examples. Report unsupported syntax with a location.
- [ ] Group findings by source, line, destination and reason. Separate missing files and headings from local evidence in `target/`, `experiments/` and `renders/`. Check pinned repository links against the named Git tree when available. Mark unavailable revisions unverified. Leave other URLs alone.
- [ ] Flag archived root priorities, stale stage labels, references to retired files and open boxes for review. Preserve historical decisions. Separate pre-existing problems from new ones in the preview. Agree exit codes for findings and incomplete scans.

**Checkpoint A** — Review representative findings and false positives. Decide whether the supported Markdown subset is enough before implementing previews.

## Stage 3 — Archive preview

- [ ] Accept one or more explicit active plans. Reject missing inputs, duplicate moves, occupied destinations and paths outside the active directory. Map all sources and destinations before rewriting anything.
- [ ] Compute incoming, outgoing and between-plan links from their original targets. Preserve fragments, queries, line endings, unrelated edits and code examples. Leave uncertain destinations for review.
- [ ] Print the move map, unified diff, unresolved findings and root priority reminders. Compare against current working files and discard a stale preview after further edits. Offer no apply command. Require a separate user decision before the contributor moves files.

## Stage 4 — Replay and adoption

- [ ] Repeat [the disposable cases](archive/plan_00023_agent_guidance.md#disposable-fixture-results) on Windows and a POSIX host. Verify file bytes, paths, status and index are unchanged after successful, failing and repeated calls, including ignored drafts.
- [ ] Rehearse `bdd522d^` → `bdd522d` using isolated snapshots. Confirm 00043 was available. Inspect the 169 incoming and 796 outgoing rewrites. Explain differences from the rehearsal. Keep the choice of successor and creation of [Plan 43](plan_00043_voxel_renderer_follow_ups.md) manual.
- [ ] Compare review effort and missed problems against the written checklist. Document only the commands worth keeping. Record platform and syntax limits.

**Checkpoint B** — Decide whether to adopt the helper, narrow its scope or keep the checklist alone. Any future write mode requires separate review.

## Review log

| Review | Decision |
| --- | --- |
| Scope · 29 December 2026 | Plan 23 Checkpoint C approved a separate plan for a read-only helper. |
| A · Report quality | Pending |
| B · Adoption | Pending |
