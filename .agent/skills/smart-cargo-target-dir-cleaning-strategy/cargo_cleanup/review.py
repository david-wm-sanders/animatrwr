"""Save reports, verify reviewed selections and guard each removal."""

import json
import shutil
import stat
import time
from collections import Counter
from dataclasses import dataclass
from pathlib import Path

from . import digest, require
from .cargo.evidence import BuildEvidence
from .cargo.inventory import CargoInventory
from .cargo.refresh import DebugRefresh
from .cargo.retired import RetiredOutputs
from .experiments.duplicates import apply_duplicates
from .experiments.inventory import experiment_inventory
from .experiments.plans import PlanIndex
from .filesystem import Entry, measure, scan, signature
from .reporting import (
    display,
    display_builds,
    display_comparisons,
    display_experiments,
    display_retired,
    findings,
    size,
    warn_if_not_fresh,
)
from .workspace import Workspace, locked_names


def save(path, data, target):
    path = path.resolve()
    require(not path.is_relative_to(target), "Keep reports outside target")
    with path.open("x", encoding="utf-8") as f:
        json.dump(data, f, indent=2, sort_keys=True)
    print("Saved", path)


def remove(target, entries, selected, *, experiment=False, refresh=False, symbols=False, audit=None):
    """Operate only on the scanner's fresh listing, children before parents."""
    removed_links = Counter()
    blocked = set()
    before = shutil.disk_usage(target).free
    removed = 0
    try:
        for rel in sorted(selected, key=lambda p: p.count("/"), reverse=True):
            if rel in blocked:
                continue
            path = target / rel
            parent = target
            for part in ("", *Path(rel).parts[:-1]):
                parent = parent / part
                key = "" if parent == target else parent.relative_to(target).as_posix()
                require(
                    Entry.read(parent).identity == entries[key].identity,
                    f"Parent changed: {parent}",
                )
            require(
                path.resolve(strict=True) == path and path.is_relative_to(target),
                f"Path changed: {path}",
            )
            previous = entries[rel]
            now = Entry.read(path)
            if stat.S_ISDIR(previous.mode):
                # Removing children changes directory times and sometimes link counts.
                require(
                    now.identity == previous.identity and now.mode == previous.mode,
                    f"Directory changed: {path}",
                )
                path.rmdir()
            else:
                require(
                    now.identity == previous.identity
                    and now.length == previous.length
                    and now.modified == previous.modified
                    and now.mode == previous.mode
                    and now.links == previous.links - removed_links[now.identity],
                    f"File changed: {path}",
                )
                if audit:
                    audit.before(rel)
                try:
                    path.unlink()
                except PermissionError as error:
                    # A loaded Windows proc macro can survive the profile rename.
                    if getattr(error, "winerror", None) not in (5, 32, 33) or not (
                        (refresh and path.suffix.lower() == ".dll")
                        or (symbols and path.suffix.lower() == ".pdb")
                    ):
                        raise
                    print("Still in use or access denied, keeping", path)
                    blocked.add(rel)
                    blocked.update(p.as_posix() for p in Path(rel).parents if p.parts)
                    continue
                if audit:
                    audit.log(removed=rel)
                removed_links[now.identity] += 1
            removed += 1
    finally:
        delta = shutil.disk_usage(target).free - before
        print(
            f"Removed {removed}/{len(selected)} entries. Free space change: {size(delta)}"
        )
    remaining, skipped = scan(target)
    require(
        not skipped and set(remaining) == set(entries).difference(set(selected) - blocked),
        "Unexpected paths after removal. Inspect before building",
    )
    for path, item in remaining.items():
        old = entries[path]
        require(
            item.identity == old.identity
            and item.mode == old.mode
            and (
                stat.S_ISDIR(item.mode)
                or (
                    item.length == old.length
                    and item.modified == old.modified
                    and item.links == old.links - removed_links[old.identity]
                )
            ),
            f"Retained entry changed: {path}",
        )
    print(
        "Retained files checked.",
        "Continue with the offline rebuild."
        if symbols
        else "Recheck plan references and surviving evidence."
        if experiment
        else "Dynamic viewer already verified."
        if refresh
        else "Verify the dynamic build before other Cargo commands.",
    )
    return remaining


@dataclass
class Probe:
    """Bind a serialisable report to the fresh file identities used for selection."""

    entries: dict[str, Entry]
    report: dict
    members: dict[str, list[str]]

    @classmethod
    def collect(
        cls,
        workspace: Workspace,
        *,
        experiments=False,
        builds=(),
        as_of=None,
        retired=False,
        include_aliases=False,
        duplicates=None,
    ):
        target = workspace.target
        entries, skipped = scan(target)
        if experiments:
            if duplicates:
                require(not skipped, "Incomplete capture inventory")
            report, members = experiment_inventory(target, entries, duplicates)
        else:
            programs = None
            if retired:
                programs = RetiredOutputs(
                    workspace, PlanIndex(target.parent), include_aliases=include_aliases
                )
            cargo = CargoInventory(
                entries,
                workspace.packages,
                builds,
                locked_names(),
                as_of=as_of,
                retired=programs,
            )
            if builds and not skipped and not retired:
                print(
                    "Matching object files and verified Cargo fingerprints...",
                    flush=True,
                )
                BuildEvidence(workspace, cargo).annotate()
            report = cargo.report(target.parent, workspace.manifests)
            members = cargo.members
        report.update(root=str(target), tree=signature(entries), skipped=skipped)
        return cls(entries, report, members)

    def show(self, limit, window=None):
        now = time.time_ns()
        if "plans" in self.report:
            display_experiments(self.report, limit, now)
        elif "retired" in self.report:
            display_retired(self.report, limit, window)
            if self.report["builds"]:
                display_builds(self.report["builds"])
        else:
            print(
                self.report["root"],
                "with live builds"
                if self.report["builds"]
                else "inspection only, live builds unknown",
            )
            display(
                self.report["summary_bytes"],
                self.report["candidates"],
                limit,
                self.report["as_of"],
                window,
            )
            if self.report["builds"]:
                display_builds(self.report["builds"])
                display_comparisons(self, limit)
        if skipped := self.report["skipped"]:
            print(
                "Incomplete inventory. Skipped:", len(skipped), *skipped[:10], sep="\n"
            )

    @classmethod
    def revalidate(cls, workspace, original, *, experiments):
        require(
            original["root"] == str(workspace.target) and not original["skipped"],
            "Need a complete probe for this workspace",
        )
        if experiments:
            require("plans" in original, "Need an experiments report")
        else:
            require(
                original.get("builds"),
                "Need a complete --verify-builds probe for this workspace",
            )
            require(
                original.get("version") == 3
                and 0 < original["as_of"] <= time.time_ns(),
                "Need a new verified probe (version 3) with a valid age reference",
            )
        workspace.guard()
        # Waiting between probe, review and apply must never relax protection.
        probe = cls.collect(
            workspace,
            experiments=experiments,
            duplicates=original.get("duplicates"),
            builds=original.get("builds", ()),
            as_of=original.get("as_of"),
            retired="retired" in original,
            include_aliases=original.get("retired", {}).get("include_aliases", False),
        )
        require(
            digest(original) == digest(probe.report), "Inventory changed. Probe again"
        )
        warn_if_not_fresh(original.get("builds"))
        return probe

    def select(self, reasons, corroboration=None):
        rows = self.report["candidates"]
        require(reasons, "Select exact IDs with evidence")
        corroboration = corroboration or {}
        require(
            corroboration.keys() <= reasons.keys(),
            "Extra evidence for an unselected ID",
        )
        selected = []
        for key, why in reasons.items():
            require(key in rows, f"Unknown ID: {key}")
            row = rows[key]
            require(not row["hold"], f"{key} is protected: {row['hold']}")
            require(isinstance(why, str) and why.strip(), f"Missing evidence for {key}")
            if (
                row["kind"] == "retired"
                or row.get("tier") == "corroborate"
                or key in corroboration
            ):
                extra = corroboration.get(key, "")
                require(
                    isinstance(extra, str)
                    and extra.strip()
                    and extra.strip().casefold() != why.strip().casefold(),
                    f"Supply independent evidence with --corroborate {key}=EVIDENCE",
                )
                print("Corroboration:", key, extra)
            selected.extend(self.members[key])
            print(key, row["path"], "-", why)
            if row["kind"] in {"test", "retired"}:
                for sibling in self.members[key]:
                    if sibling != row["path"]:
                        print("  +", sibling)
            if row["kind"] in {"build", "frames", "duplicate"}:
                print(
                    f"  {row['files']} {row['kind']} files. Exact paths in candidates.{key}.paths"
                )
            print("  ", *row["evidence"])
            if comparison := row.get("comparison"):
                print("  ", findings(comparison))
                for change in comparison.get("changes", []):
                    print("  ", change["source"], "->", *change["verified"])
        require(len(selected) == len(set(selected)), "Overlapping selections")
        amounts = measure(self.entries, selected)
        print(f"{len(reasons)} selections, {len(selected)} entries.")
        print("Sizes (logical / unique / last link):", *map(size, amounts))
        return selected


def evidence_map(items):
    reasons = {}
    for arg in items:
        key, _, reason = arg.partition("=")
        require(key not in reasons, f"Duplicate ID: {key}")
        reasons[key] = reason
    return reasons


def _confirmation(data):
    return digest(data)[:16]


def save_review(path, data, target):
    save(path, data, target)
    print("Review confirmation:", _confirmation(data))


def _confirmed_review(path, token):
    # The token binds the selection. Live evidence still needs revalidation.
    data = json.loads(path.read_text(encoding="utf-8"))
    require(_confirmation(data) == token, "Confirmation does not match the review")
    return data


def prepare_selection(
    workspace, path, output, selections, *, experiments, corroborate=()
):
    data = json.loads(path.read_text(encoding="utf-8"))
    probe = Probe.revalidate(workspace, data, experiments=experiments)
    reasons = evidence_map(selections)
    corroboration = evidence_map(corroborate)
    probe.select(reasons, corroboration)
    review = {"probe": probe.report, "reasons": reasons}
    if corroboration:
        review["corroboration"] = corroboration
    save_review(output, review, workspace.target)


def apply_selection(workspace, path, token, *, experiments):
    """Resolve reviewed IDs against a fresh scan before touching any files."""
    data = _confirmed_review(path, token)
    probe = Probe.revalidate(workspace, data["probe"], experiments=experiments)
    selected = probe.select(data["reasons"], data.get("corroboration"))
    workspace.guard()
    if "duplicates" in probe.report:
        apply_duplicates(workspace.target, probe, selected, path, token, remove=remove)
    else:
        remove(workspace.target, probe.entries, selected, experiment=experiments)


def apply_refresh(refresh: DebugRefresh, path, token):
    """Keep whole-profile recovery separate from selective file removal."""
    refresh.apply(_confirmed_review(path, token), remove=remove)
