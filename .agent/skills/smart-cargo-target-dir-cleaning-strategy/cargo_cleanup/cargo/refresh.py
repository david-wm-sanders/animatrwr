"""Refresh the debug profile with a recoverable backup and warm build checks."""

import os
import re
import shutil
import stat
import sys
import time
from pathlib import Path

from .. import digest, require
from ..filesystem import linked, measure, scan, signature
from ..reporting import display_builds, size
from ..workspace import DYNAMIC_BUILD, config_hashes, freshness_issue
from . import COMPILED_SUFFIXES


def profile_entries(entries, name):
    prefix = name + "/"
    return {
        path[len(prefix) :]: item
        for path, item in entries.items()
        if path == name or path.startswith(prefix)
    }


def retained_tree(entries):
    # Cargo and rust-analyzer rewrite these logs while the new profile builds.
    return signature(
        {
            p: item
            for p, item in entries.items()
            if p
            and p.split("/", 1)[0] != "debug"
            and p != ".rustc_info.json"
            and not re.fullmatch(r"flycheck\d+(?:/stdout|/stderr)?", p)
        }
    )


class DebugRefresh:
    """Replace only the workspace debug profile, keeping recovery until warm."""

    backup_name = ".previous-debug"

    def __init__(self, workspace):
        self.commands = [["build"], DYNAMIC_BUILD, DYNAMIC_BUILD]
        self.workspace = workspace
        self.target = workspace.target
        self.debug = self.target / "debug"
        self.backup = self.target / self.backup_name

    def _scan(self):
        self.workspace.guard()
        entries, skipped = scan(self.target)
        require(not skipped, f"Incomplete inventory: {skipped[:3]}")
        return entries

    @staticmethod
    def _check_layout(profile):
        # Cargo can keep fingerprints and outputs together per compilation unit.
        legacy = all(
            p in profile and stat.S_ISDIR(profile[p].mode)
            for p in ("deps", ".fingerprint")
        )
        grouped = any(
            re.fullmatch(r"build/[\w-]+/[0-9a-f]{16}/out", p)
            and stat.S_ISDIR(item.mode)
            and (fp := profile.get(p.removesuffix("out") + "fingerprint"))
            and stat.S_ISDIR(fp.mode)
            for p, item in profile.items()
        )
        require(
            "" in profile
            and stat.S_ISDIR(profile[""].mode)
            and (legacy or grouped),
            "Unrecognised debug profile",
        )
        folders = {".fingerprint", "build", "deps", "examples", "incremental"}
        locks = {".cargo-lock", ".cargo-artifact-lock", ".cargo-build-lock"}
        for path, item in profile.items():
            if not path:
                continue
            top = path.split("/", 1)[0]
            if top in folders:
                if path == top:
                    require(stat.S_ISDIR(item.mode), f"Unexpected debug file: {path}")
                if top in {"build", ".fingerprint"} or stat.S_ISDIR(item.mode):
                    continue
            else:
                require(
                    "/" not in path and stat.S_ISREG(item.mode),
                    f"Unexpected debug path: {path}",
                )
            suffix = Path(path).suffix.lower()
            if (
                path in locks
                or suffix
                in COMPILED_SUFFIXES
                | {".exe", ".pdb", ".exp", ".d", ".bin", ".lock", ".dwp", ".debug"}
                or re.fullmatch(r"deps/[\w-]+\.long-type-\d+\.txt", path)
                or (os.name != "nt" and not suffix and item.mode & 0o111)
            ):
                continue
            raise ValueError(f"Unexpected debug file, inspect first: {path}")

    def _old_symbols(self, profile):
        """Only unaliased workspace programs in Cargo's grouped build layout."""
        cutoff = time.time_ns() - 12 * 3600 * 10**9
        for path, pdb in profile.items():
            match = re.fullmatch(r"build/([\w-]+)/[0-9a-f]{16}/out/([\w-]+)\.pdb", path)
            if not match:
                continue
            package, name = match.groups()
            if name not in self.workspace.packages.get(package, ()):
                continue
            exe = profile.get(path.removesuffix(".pdb") + ".exe")
            prefix = path.rsplit("/", 2)[0] + "/fingerprint/"
            if (
                exe
                and all(
                    stat.S_ISREG(i.mode) and i.links == 1 and i.modified <= cutoff
                    for i in (pdb, exe)
                )
                and any(
                    (fp := profile.get(f"{prefix}{kind}-{name}.json"))
                    and stat.S_ISREG(fp.mode)
                    for kind in ("bin", "test-bin", "test-lib", "example", "test-integration-test")
                )
            ):
                yield path

    def review(self, *, pdb_first=False):
        require(
            "animatrwr" in self.workspace.packages,
            "Refresh requires the animatrwr viewer",
        )
        require(
            not os.path.lexists(self.backup),
            f"Inspect the existing recovery copy: {self.backup}",
        )
        entries = self._scan()
        profile = profile_entries(entries, "debug")
        self._check_layout(profile)
        sizes = measure(profile, profile)
        require(sizes[1] == sizes[2], "Debug shares files with another directory")
        symbols = sorted(self._old_symbols(profile)) if pdb_first else []
        return {
            "kind": "debug-refresh-v2",
            "pdb_first": pdb_first,
            "symbols": symbols,
            "symbol_bytes": measure(profile, symbols)[2],
            "root": str(self.target),
            "commands": self.commands,
            "config": config_hashes(self.target.parent, self.workspace.manifests),
            "profile": signature(profile),
            "retained": retained_tree(entries),
            "before": measure(entries, entries),
            "debug": sizes,
            "entries": len(profile),
        }

    def apply(self, review, *, remove):
        """Use the caller's guarded removal only after verifying the rebuild."""
        require(
            digest(review) == digest(self.review(pdb_first=review.get("pdb_first", False))),
            "Inventory changed. Review again",
        )
        self.workspace.guard()
        require(
            self.debug.resolve(strict=True) == self.debug
            and not os.path.lexists(self.backup),
            "Debug or recovery path changed",
        )
        free = shutil.disk_usage(self.target).free
        self.debug.rename(self.backup)
        print("Recovery path until verification succeeds:", self.backup, flush=True)
        try:
            self._finish(review, free, remove)
        except (Exception, KeyboardInterrupt):
            if self.backup.exists():
                print(
                    "Refresh interrupted. Inspect both profiles before retrying. Recovery path:",
                    self.backup,
                    file=sys.stderr,
                )
            raise

    def _finish(self, review, free, remove):
        expected = review["profile"]
        if review["symbols"]:
            self.workspace.guard()
            require(self.backup.resolve(strict=True) == self.backup, "Backup moved")
            old, skipped = scan(self.backup)
            require(not skipped and signature(old) == expected, "Previous profile changed")
            print("Removing reviewed symbols before building. Recovery excludes them.")
            remaining = remove(self.backup, old, review["symbols"], symbols=True)
            expected = signature(remaining)
        results = self.workspace.run_builds(self.commands)
        display_builds(results)
        require(
            [r["args"] for r in results] == self.commands, "Incomplete refresh builds"
        )
        if issue := freshness_issue(results):
            raise ValueError(issue)
        viewer = self.debug / ("animatrwr.exe" if os.name == "nt" else "animatrwr")
        require(
            viewer.is_file() and viewer.stat().st_size > 0,
            "Missing viewer after rebuild",
        )
        entries = self._scan()
        old = profile_entries(entries, self.backup_name)
        require(signature(old) == expected, "Previous profile changed")
        retained = {
            p: item
            for p, item in entries.items()
            if p.split("/", 1)[0] != self.backup_name
        }
        require(
            retained_tree(retained) == review["retained"]
            and config_hashes(self.target.parent, self.workspace.manifests)
            == review["config"],
            "Retained files or configuration changed",
        )
        require(
            self.backup.resolve(strict=True) == self.backup
            and self.debug.resolve(strict=True) == self.debug,
            "Profile path changed",
        )
        require(
            self.target.resolve(strict=True) == self.target
            and not linked(self.backup.lstat()),
            "Recovery path changed",
        )
        self.workspace.guard()
        paths = [p for p in entries if p.split("/", 1)[0] == self.backup_name]
        remaining = remove(self.target, entries, paths, refresh=True)
        if self.backup_name in remaining:
            residue = profile_entries(remaining, self.backup_name)
            destination = self.target / f".locked-debug-{time.time_ns()}"
            require(
                not os.path.lexists(destination)
                and self.backup.resolve(strict=True) == self.backup
                and self.target.resolve(strict=True) == self.target,
                "Locked DLL path changed",
            )
            self.backup.rename(destination)
            print("Retained blocked DLLs:", size(measure(residue, residue)[1]), destination)
        print(
            "Target after refresh (logical / unique):",
            *map(size, measure(remaining, remaining)[:2]),
        )
        print(
            "Net free space change:", size(shutil.disk_usage(self.target).free - free)
        )
