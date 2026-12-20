"""Classify experiment runs and group their outputs for review."""

import re
import stat
from collections import defaultdict
from pathlib import Path

from .. import digest, require
from ..cargo import COMPILED_SUFFIXES
from ..filesystem import measure
from . import RESERVED, SOURCE_DIRS
from .duplicates import DuplicateCaptures
from .plans import PlanIndex


def experiment_files(entries):
    """Group each experiment's direct files separately from its individual runs."""
    runs = defaultdict(list)
    for path, item in entries.items():
        if "/" not in path or not stat.S_ISREG(item.mode):
            continue
        parts = path.split("/")
        top = parts[0].casefold()
        if (
            top in RESERVED
            or top.startswith((".", "flycheck"))
            or any(
                f"{parts[0]}/{profile}/.fingerprint" in entries
                for profile in ("debug", "release")
            )
            or f"{parts[0]}/.fingerprint" in entries
        ):
            continue
        run = "/".join(parts[:2]) if len(parts) > 2 else parts[0]
        runs[run].append(path)
    return runs


def experiment_kind(path, entries):
    parts = path.split("/")
    if any(p.casefold() in SOURCE_DIRS or p.endswith("-working") for p in parts[:-1]):
        return None
    suffix = Path(path).suffix.casefold()
    # Restrict libraries, objects and extensionless executables to nested Cargo output.
    for i, part in enumerate(parts[1:-1], 1):
        if part not in {"release", "debug"}:
            continue
        profile = "/".join(parts[: i + 1])
        cargo_output = (
            f"{profile}/.fingerprint" in entries and f"{profile}/deps" in entries
        )
        if cargo_output and (
            suffix in COMPILED_SUFFIXES | {".exe", ".pdb"}
            or (not suffix and entries[path].mode & 0o111)
        ):
            return "build"
    if any(
        "/".join(parts[:i]) + "/Cargo.toml" in entries for i in range(1, len(parts))
    ):
        return None
    if re.fullmatch(r"\d{4,}\.png", parts[-1], re.IGNORECASE):
        return "frames"
    if suffix in {".exe", ".pdb"}:
        return "build"
    return None


def experiment_inventory(target, entries, duplicates=None):
    plans = PlanIndex(target.parent)
    approved = DuplicateCaptures(target, entries, duplicates) if duplicates else None
    rows, members, runs = {}, {}, {}
    for run, files in sorted(experiment_files(entries).items()):
        if approved and not any(approved.in_scope(p) for p in files):
            continue
        hits = plans.for_run(run, files)
        active = sorted({s for _, archived, s in hits if not archived})
        archived = sorted({s for _, archived, s in hits if archived})
        if active:
            status = "mixed" if archived else "active"
        else:
            status = "archived" if archived else "unknown"
        matches = {ref for ref, _, _ in hits}
        buckets = defaultdict(list)
        for path in files:
            if approved:
                kind = "duplicate" if approved.candidate(path) else None
            else:
                kind = experiment_kind(path, entries)
            if kind:
                buckets[
                    kind,
                    path.rpartition("/")[0] if kind in {"frames", "duplicate"} else run,
                ].append(path)
        runs[run] = {
            "status": status,
            "active": active,
            "archived": archived,
            "sizes": measure(entries, files),
            "newest": max(entries[p].modified for p in files),
            "by_kind": {
                kind: measure(
                    entries,
                    [
                        p
                        for (k, _), paths in buckets.items()
                        if k == kind
                        for p in paths
                    ],
                )
                for kind in (("duplicate",) if approved else ("build", "frames"))
            },
        }
        for (kind, folder), paths in sorted(buckets.items()):
            paths.sort()
            key = digest([kind, paths])[:12]
            require(key not in rows, "ID collision")
            hold = ""
            if status != "archived":
                hold = f"{status} plans"
            elif any(p.casefold() in matches for p in paths):
                hold = "referenced file"
            elif kind == "frames" and len(paths) < 2:
                hold = "single frame"
            copies = {}
            if approved and not hold:
                hold, copies = approved.match(folder, paths, matches)
            rows[key] = {
                "kind": kind,
                "path": folder,
                "run": run,
                "hold": hold,
                "files": len(paths),
                "sizes": measure(entries, paths),
                "newest": max(entries[p].modified for p in paths),
                "evidence": sorted({s.rsplit(":", 1)[0] for _, _, s in hits}),
                "paths": paths,
            }
            if approved:
                rows[key]["copies"] = copies
            members[key] = paths
    report = {"plans": plans.hashes, "runs": runs, "candidates": rows}
    if approved:
        report["duplicates"] = duplicates
        report["baseline_hash"] = approved.baseline_hash
        report["evidence"] = approved.evidence
    return report, members
