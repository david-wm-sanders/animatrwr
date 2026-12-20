"""Refresh the debug profile with a recoverable backup and warm build checks."""

import os
import re
import shutil
import stat
import sys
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
        require(
            "" in profile
            and stat.S_ISDIR(profile[""].mode)
            and "deps" in profile
            and ".fingerprint" in profile,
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

    def review(self):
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
        return {
            "kind": "debug-refresh-v1",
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
            digest(review) == digest(self.review()), "Inventory changed. Review again"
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
        require(signature(old) == review["profile"], "Previous profile changed")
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
        remove(self.target, entries, paths, refresh=True)
        print(
            "Target after refresh (logical / unique):",
            *map(size, measure(retained, retained)[:2]),
        )
        print(
            "Net free space change:", size(shutil.disk_usage(self.target).free - free)
        )
