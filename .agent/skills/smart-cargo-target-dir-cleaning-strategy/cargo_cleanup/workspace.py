"""Discover the Git workspace and verify live Cargo build outputs."""

import csv
import hashlib
import json
import os
import subprocess
import time
import tomllib
from dataclasses import dataclass
from pathlib import Path

from . import require
from .filesystem import linked, scan

DYNAMIC_BUILD = ["build", "--features", "bevy/dynamic_linking"]


def command(*args):
    return subprocess.check_output(args).decode("utf-8", errors="replace")


def freshness_issue(builds):
    """Only the final dynamic build tests whether the viewer is warm."""
    if not builds or builds[-1]["args"] != DYNAMIC_BUILD:
        return
    artifacts = builds[-1]["artifacts"]
    rebuilt = sum(not artifact["fresh"] for artifact in artifacts)
    if rebuilt:
        return f"the final dynamic build rebuilt {rebuilt} of {len(artifacts)} targets"
    elif not any(
        "bin" in artifact["kind"]
        and any(
            Path(path).name in {"animatrwr", "animatrwr.exe"}
            for path in artifact["files"]
        )
        for artifact in artifacts
    ):
        return "Cargo did not report the dynamic viewer executable"
    return None


@dataclass(frozen=True)
class Workspace:
    """A validated checkout and the build configurations to protect."""

    target: Path
    packages: dict[str, list[str]]
    required_deps: dict[str, set[str]]
    manifests: tuple[str, ...] = ()

    @classmethod
    def discover(cls):
        meta = json.loads(
            command(
                "cargo",
                "metadata",
                "--locked",
                "--offline",
                "--no-deps",
                "--format-version",
                "1",
            )
        )
        root = Path.cwd().resolve()
        target = root / "target"
        require(
            root == Path(meta["workspace_root"]).resolve(),
            "Run from the Cargo workspace root",
        )
        require(
            root
            == Path(command("git", "rev-parse", "--show-toplevel").strip()).resolve(),
            "Expected a dedicated Git workspace",
        )
        for key in ("target_directory", "build_directory"):
            require(
                Path(meta.get(key) or meta["target_directory"]) == target,
                f"Shared or relocated {key} is outside this tool's scope",
            )
        require(
            not linked(target.lstat())
            and target.resolve(strict=True) == target
            and target.is_dir()
            and not os.path.ismount(target),
            "Unsafe target directory",
        )
        packages = {
            p["name"]: [t["name"].replace("-", "_") for t in p["targets"]]
            for p in meta["packages"]
        }
        required_deps = {
            p["name"]: {
                (dep["rename"] or dep["name"]).replace("-", "_")
                for dep in p["dependencies"]
                if not dep["optional"] and not dep["kind"] and not dep["target"]
            }
            for p in meta["packages"]
        }
        manifests = tuple(
            Path(p["manifest_path"]).relative_to(root).as_posix()
            for p in meta["packages"]
        )
        return cls(target, packages, required_deps, manifests)

    def guard(self):
        target = self.target
        require(
            not command("git", "ls-files", "-z", "--", "target"), "Tracked target files"
        )
        require(
            command("git", "worktree", "list", "--porcelain").count("worktree ") == 1,
            "Review shared worktrees manually",
        )
        require(
            not linked(target.lstat()) and target.resolve(strict=True) == target,
            "Root changed",
        )
        idle()

    def build_matrix(self, features):
        """Finish with two dynamic builds to check viewer freshness."""
        builds = [
            ["test", "--workspace", "--no-run"],
            ["build", "--workspace", "--examples"],
        ]
        if "rwr_catalog" in self.packages:
            builds += [
                ["test", "-p", "rwr_catalog", "--no-run", *flags]
                for flags in (["--no-default-features"], ["--features", "bevy"])
            ]
        builds += [["build", "--features", feature] for feature in features]
        builds += [["build"]]
        if "animatrwr" in self.packages:
            builds += [DYNAMIC_BUILD] * 2
        return builds

    def verify_builds(self, features):
        """Opt-in only. These commands may compile or relink."""
        unsafe = scan(self.target)[1]
        require(not unsafe, f"Incomplete target inventory before builds: {unsafe[:3]}")
        return self.run_builds(self.build_matrix(features))

    def run_builds(self, commands):
        self.guard()
        results = []
        for args in commands:
            print("Verifying cargo", *args, flush=True)
            start = time.time_ns()
            timer = time.perf_counter()
            lines = command(
                "cargo",
                *args,
                "--locked",
                "--offline",
                "--message-format=json-render-diagnostics",
            )
            duration = time.perf_counter() - timer
            artifacts = []
            for line in lines.splitlines():
                data = json.loads(line)
                if data["reason"] != "compiler-artifact":
                    continue
                paths = [Path(p) for p in [*data["filenames"], data["executable"]] if p]
                artifacts.append(
                    {
                        "package": data["package_id"],
                        "kind": data["target"]["kind"],
                        "features": data["features"],
                        "profile": data["profile"],
                        "fresh": data["fresh"],
                        "files": [
                            p.relative_to(self.target).as_posix()
                            for p in paths
                            if p.is_relative_to(self.target)
                        ],
                    }
                )
            results.append(
                {
                    "args": args,
                    "artifacts": artifacts,
                    "start": start,
                    "duration_seconds": duration,
                }
            )
        require(
            any(a["files"] for r in results for a in r["artifacts"]), "No live outputs"
        )
        self.guard()
        return results


def idle():
    if os.name == "nt":
        names = [
            row[0]
            for row in csv.reader(command("tasklist", "/FO", "CSV", "/NH").splitlines())
            if len(row) >= 5
        ]
    else:
        names = command("ps", "-A", "-o", "comm=").splitlines()
    require(names, "Cannot check running processes")
    busy = {
        "cargo",
        "rustc",
        "rustdoc",
        "clippy-driver",
        "rust-lld",
        "link",
        "ld",
        "ld.lld",
        "animatrwr",
    }
    found = {Path(n.strip()).name.lower().removesuffix(".exe") for n in names} & busy
    require(not found, f"Busy processes: {sorted(found)}")


def config_hashes(root, manifests):
    inputs = {
        "Cargo.toml",
        "Cargo.lock",
        ".cargo/config.toml",
        ".cargo/config",
        *manifests,
    }
    return {
        path: hashlib.sha256((root / path).read_bytes()).hexdigest()
        for path in sorted(inputs)
        if (root / path).is_file()
    }


def locked_names():
    with Path("Cargo.lock").open("rb") as f:
        return {p["name"].replace("-", "_") for p in tomllib.load(f)["package"]}
