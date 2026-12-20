"""Group Cargo artifacts and classify incremental and test candidates."""

import os
import re
import stat
import sys
import time
from collections import defaultdict
from pathlib import Path

from .. import digest, require
from ..filesystem import measure
from ..reporting import CARGO_AGES
from ..workspace import config_hashes


class CargoInventory:
    """Classify Cargo outputs and keep candidate IDs tied to scanned paths."""

    def __init__(
        self,
        entries,
        packages,
        builds,
        dependencies=(),
        *,
        as_of=None,
        retired=None,
    ):
        self.as_of = time.time_ns() if as_of is None else as_of
        self.entries = entries
        self.packages = packages
        self.builds = builds
        self.dependencies = dependencies
        self.current = {t for targets in packages.values() for t in targets}
        live = {
            os.path.normcase(p)
            for b in builds
            for a in b["artifacts"]
            for p in a["files"]
        }
        self.live_ids = {
            item.identity for p, item in entries.items() if os.path.normcase(p) in live
        }
        self.groups = defaultdict(list)
        self.rows = {}
        self.members = {}
        variants, fingerprints = self._index()
        self.retired = None
        if retired is not None:
            retired.collect(self)
            self.retired = {
                "include_aliases": retired.include_aliases,
                "plan_hashes": retired.plans.hashes,
            }
        else:
            self._incremental(variants)
            self._tests(fingerprints)
        # Preserve existing holds and the newest complete variant per name.
        for row in self.rows.values():
            band = CARGO_AGES.band(row["newest"], self.as_of)
            row["tier"] = ("recent", "corroborate", "priority")[band]
            if band == 0 and not row["hold"]:
                row["hold"] = "under 6h"

    def _index(self):
        variants = defaultdict(list)
        fingerprints = defaultdict(list)
        for path, item in self.entries.items():
            parts = path.split("/")
            if parts[:2] == ["debug", "incremental"] and len(parts) >= 3:
                variants[parts[2]].append(path)
            if (
                parts[:2] == ["debug", ".fingerprint"]
                and len(parts) == 4
                and stat.S_ISREG(item.mode)
                and parts[3].startswith("test-")
                and parts[3].endswith(".json")
            ):
                package, _, suffix = parts[2].rpartition("-")
                if package in self.packages:
                    fingerprints[suffix].append((package, path))
            if stat.S_ISREG(item.mode):
                self.groups["root", parts[0] if len(parts) > 1 else "(files)"].append(
                    path
                )
                if parts[0] == "debug":
                    self.groups[
                        "debug", parts[1] if len(parts) > 2 else "(files)"
                    ].append(path)
                if parts[:2] == ["debug", "deps"]:
                    self.groups[
                        "deps", Path(path).suffix.lower() or "(no extension)"
                    ].append(path)
        return variants, fingerprints

    def add_candidate(self, kind, name, paths, evidence, reason=""):
        """Record one group, protecting live files even when another reason applies."""
        paths = sorted(paths)
        key = digest(paths)[:12]
        require(key not in self.rows, "ID collision")
        if any(self.entries[p].identity in self.live_ids for p in paths):
            reason = "live build"
        if kind == "test" and any(self.entries[p].links != 1 for p in paths):
            reason = "linked output"
        self.rows[key] = {
            "kind": kind,
            "name": name,
            "path": paths[0],
            "evidence": evidence,
            "newest": max(self.entries[p].modified for p in paths),
            "files": sum(stat.S_ISREG(self.entries[p].mode) for p in paths),
            "sizes": measure(self.entries, paths),
            "hold": reason,
        }
        self.members[key] = paths
        return key

    def _variant(self, variant, paths):
        name, _, suffix = variant.rpartition("-")
        why = ""
        sessions = []
        if not name or not re.fullmatch("[a-z0-9]+", suffix):
            why = "unknown variant"
        for path in paths:
            parts = path.split("/")[3:]
            if not parts:
                if not stat.S_ISDIR(self.entries[path].mode):
                    why = "unexpected file"
            elif len(parts) == 1 and re.fullmatch(r"s-[\w-]+\.lock", parts[0]):
                if not stat.S_ISREG(self.entries[path].mode):
                    why = "unexpected lock"
            elif len(parts) == 1 and stat.S_ISDIR(self.entries[path].mode):
                sessions.append(parts[0])
                if not re.fullmatch("s-[a-z0-9]+-[a-z0-9]+-[a-z0-9]+", parts[0]):
                    why = "unknown session"
            elif (
                len(parts) != 2
                or not stat.S_ISREG(self.entries[path].mode)
                or Path(path).suffix not in {".o", ".obj", ".bc", ".bin", ".rmeta"}
            ):
                why = "unknown contents"
        if not sessions:
            why = "no sessions"
        elif any(
            f"debug/incremental/{variant}/{s.rsplit('-', 1)[0]}.lock"
            not in self.entries
            for s in sessions
        ):
            why = "missing session lock"
        if any(s.endswith("-working") for s in sessions):
            why = "working session"
        if name in self.current:
            label = "workspace"
        elif name in self.dependencies:
            label = "locked name"
        else:
            label = "unknown/retired"
        return name, label, sessions, why

    def _incremental(self, variants):
        by_name = defaultdict(list)
        for variant, paths in variants.items():
            name, label, sessions, why = self._variant(variant, paths)
            key = self.add_candidate(
                "incremental", name, paths, [label, *sorted(sessions)], why
            )
            if (
                not self.rows[key]["hold"]
                and self.builds
                and self.rows[key]["newest"] >= self.builds[0].get("start", sys.maxsize)
            ):
                self.rows[key]["hold"] = "touched during builds"
            by_name[name].append(key)
            self.groups["incremental", name].extend(paths)
        for ids in by_name.values():
            latest = max(
                (self.rows[i]["newest"] for i in ids if not self.rows[i]["hold"]),
                default=None,
            )
            for i in ids:
                if self.rows[i]["newest"] == latest and not self.rows[i]["hold"]:
                    self.rows[i]["hold"] = "newest complete"

    def _tests(self, fingerprints):
        for path, item in self.entries.items():
            match = re.fullmatch(r"debug/deps/([\w-]+)-([0-9a-f]{16})(?:\.exe)?", path)
            if not match or not stat.S_ISREG(item.mode):
                continue
            name, suffix = match.groups()
            if len(fingerprints.get(suffix, [])) != 1:
                continue
            package, fingerprint = fingerprints[suffix][0]
            paths = [path]
            if path.endswith(".exe"):
                pdb = path[:-4] + ".pdb"
                if pdb not in self.entries or not stat.S_ISREG(self.entries[pdb].mode):
                    continue
                paths.append(pdb)
            elif os.name == "nt" or not item.mode & 0o111:
                continue
            self.add_candidate(
                "test",
                name,
                paths,
                [package, fingerprint],
                ""
                if name.replace("-", "_") in self.packages[package]
                else "unresolved test",
            )

    def summary(self):
        entries = self.entries
        totals = {"target": {"all": measure(entries, entries)}}
        for (group, name), paths in self.groups.items():
            totals.setdefault(group, {})[name] = measure(entries, paths)
        return totals

    def report(self, root, manifests=()):
        return {
            "version": 3,
            **({"retired": self.retired} if self.retired else {}),
            "as_of": self.as_of,
            "config": config_hashes(root, manifests),
            "packages": self.packages,
            "builds": self.builds,
            "candidates": self.rows,
            "summary_bytes": self.summary(),
        }
