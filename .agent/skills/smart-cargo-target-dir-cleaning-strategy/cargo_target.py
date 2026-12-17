"""Inspect Cargo outputs and apply a locally reviewed selection. Python 3.11+."""

import argparse
import csv
import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import time
import tomllib
from collections import Counter, defaultdict
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path
from urllib.parse import unquote


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(json.dumps(data, sort_keys=True).encode()).hexdigest()


def command(*args):
    return subprocess.check_output(args).decode("utf-8", errors="replace")


def stamp(ns):
    return datetime.fromtimestamp(ns / 1e9, UTC).strftime("%Y-%m-%d %H:%M:%S")


def size(n):
    for scale, unit in ((2**30, "GiB"), (2**20, "MiB"), (2**10, "KiB")):
        if abs(n) >= scale:
            return f"{n / scale:,.2f} {unit}"
    return f"{n:,} B"


HOUR_NS = 3_600_000_000_000


def relative_age(timestamp, now):
    if timestamp > now:
        return "future"
    minutes = (now - timestamp) // 60_000_000_000
    hours, minutes = divmod(minutes, 60)
    if hours >= 48:
        return f"{hours // 24}d {hours % 24}h"
    if hours:
        return f"{hours}h {minutes:02}m"
    return f"{minutes}m" if minutes else "<1m"


@dataclass(frozen=True)
class AgeWindow:
    """Inclusive hour range. CLI display filters cannot change the cleanup policy."""

    low: int = 6
    high: int = 12

    @classmethod
    def parse(cls, value):
        if value == "all":
            return None
        try:
            low, high = map(int, value.split(","))
            if 0 <= low < high:
                return cls(low, high)
        except ValueError:
            pass
        raise argparse.ArgumentTypeError("Use all or increasing whole hours, e.g. 6,12")

    @property
    def labels(self):
        return (f"<{self.low}h", f"{self.low}-{self.high}h", f">{self.high}h")

    def band(self, timestamp, now):
        age = now - timestamp
        if age < self.low * HOUR_NS:
            return 0
        if age > self.high * HOUR_NS:
            return 2
        return 1


CARGO_AGES = AgeWindow(6, 12)


def table(title, headers, rows):
    rows = [headers, *rows]
    widths = [max(map(len, col)) for col in zip(*rows)]
    print(f"\n{title}")
    for row in rows:
        print("  ".join(v.ljust(w) for v, w in zip(row, widths)).rstrip())


def linked(s):
    return stat.S_ISLNK(s.st_mode) or (
        getattr(s, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    )


DYNAMIC_BUILD = ["build", "--features", "bevy/dynamic_linking"]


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


def warn_if_not_fresh(builds):
    if not (problem := freshness_issue(builds)):
        return
    print(
        f"WARNING: Viewer freshness unconfirmed because {problem}. "
        "Check the build and repeat the verified probe before cleanup.",
        file=sys.stderr,
    )


def display_builds(builds):
    rows = []
    for number, build in enumerate(builds, 1):
        artifacts = build["artifacts"]
        duration = build.get("duration_seconds")
        command_line = "cargo " + " ".join(build["args"])
        if build["args"] == DYNAMIC_BUILD and number == len(builds):
            command_line += " (freshness check)"
        rows.append(
            [
                str(number),
                command_line,
                str(len(artifacts)),
                str(sum(not artifact["fresh"] for artifact in artifacts)),
                f"{duration:.2f}s" if duration is not None else "n/a",
            ]
        )
    table(
        "Build verification",
        ["#", "Configuration", "Targets", "Rebuilt", "Duration"],
        rows,
    )
    warn_if_not_fresh(builds)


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


@dataclass(frozen=True)
class Entry:
    identity: tuple
    links: int
    mode: int
    length: int
    modified: int

    @classmethod
    def read(cls, path):
        s = path.lstat()
        require(
            not linked(s) and (stat.S_ISDIR(s.st_mode) or stat.S_ISREG(s.st_mode)),
            f"Unsupported path: {path}",
        )
        require(s.st_ino and s.st_nlink, f"Missing file identity: {path}")
        return cls(
            (s.st_dev, s.st_ino),
            s.st_nlink,
            s.st_mode,
            0 if stat.S_ISDIR(s.st_mode) else s.st_size,
            s.st_mtime_ns,
        )


def scan(root):
    entries, skipped = {}, []

    def visit(path, rel):
        try:
            item = Entry.read(path)
            if rel and (
                item.identity[0] != entries[""].identity[0]
                or (stat.S_ISDIR(item.mode) and os.path.ismount(path))
            ):
                skipped.append(rel)
                return
            entries[rel] = item
            if stat.S_ISDIR(item.mode):
                with os.scandir(path) as children:
                    for child in children:
                        visit(
                            path / child.name,
                            f"{rel}/{child.name}" if rel else child.name,
                        )
        except (OSError, ValueError) as exc:
            skipped.append(f"{rel}: {exc}")

    visit(root, "")
    return entries, skipped


def measure(entries, paths):
    links = Counter()
    unique = {}
    logical = 0
    for path in paths:
        item = entries[path]
        if stat.S_ISREG(item.mode):
            logical += item.length
            links[item.identity] += 1
            unique[item.identity] = item
    return (
        logical,
        sum(i.length for i in unique.values()),
        sum(i.length for k, i in unique.items() if links[k] == i.links),
    )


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


class ObjectOwners:
    """Recognise rustc compilation paths embedded in incremental object files."""

    def __init__(self, target, entries):
        self.target = target
        self.entries = entries
        self.cache = {}
        # Match only this checkout, including the output area and object stem.
        # Keep the maximum match bounded so reads can overlap across chunks.
        root = re.escape(os.fsencode(target / "debug"))
        self.pattern = re.compile(
            root
            + rb"[\\/](deps|examples)[\\/]([\w-]{1,255}-[0-9a-f]{16})\."
            + rb"([a-z0-9_]{1,128})\.[a-z0-9]{1,64}\.rcgu\.o\x00"
        )
        self.overlap = len(root) + 512

    def outputs(self, path):
        identity = self.entries[path].identity
        if identity not in self.cache:
            owners = defaultdict(set)
            with (self.target / path).open("rb") as stream:
                tail = b""
                while chunk := stream.read(1024 * 1024):
                    data = tail + chunk
                    for area, output, stem in self.pattern.findall(data):
                        name, suffix = output.decode().rsplit("-", 1)
                        owners[stem.decode()].add(
                            f"debug/{area.decode()}/{name.replace('-', '_')}-{suffix}"
                        )
                    tail = data[-self.overlap :]
            self.cache[identity] = owners
        return self.cache[identity].get(Path(path).stem, set())

    def inspect(self, paths, sessions):
        outputs = set()
        missing = set(sessions)
        unmatched = 0
        for path in paths:
            if not path.endswith((".o", ".obj")):
                continue
            missing.discard(path.split("/")[3])
            found = self.outputs(path)
            unmatched += not found
            outputs.update(found)
        return {
            "outputs": sorted(outputs),
            "unmatched_objects": unmatched,
            "sessions_without_objects": sorted(missing),
        }


@dataclass
class Fingerprint:
    path: str
    package: str
    signature: tuple
    features: set[str]
    dependencies: dict[str, int]

    @classmethod
    def read(cls, target, path):
        # Cargo's on-disk format is private. Unknown formats supply no evidence.
        name = Path(path)
        package = name.parent.name.rsplit("-", 1)[0]
        fields = (
            "rustc",
            "path",
            "target",
            "profile",
            "config",
            "compile_kind",
            "rustflags",
        )
        try:
            data = json.loads((target / path).read_bytes())
            signature = (package, name.name, digest([data[k] for k in fields]))
            features = json.loads(data["declared_features"])
            if not isinstance(features, list) or not all(
                isinstance(f, str) for f in features
            ):
                return None
            deps = {dep: value for _, dep, _, value in data["deps"]}
            if any(
                not isinstance(k, str) or not isinstance(v, int)
                for k, v in deps.items()
            ):
                return None
            return cls(path, package, signature, set(features), deps)
        except (KeyError, TypeError, ValueError):
            return None


class BuildEvidence:
    """Compare otherwise selectable groups with the verified build matrix."""

    def __init__(self, workspace, inventory):
        self.workspace = workspace
        self.inventory = inventory
        self.objects = ObjectOwners(workspace.target, inventory.entries)
        self.live = set()
        self.paths = defaultdict(list)
        self.libraries = defaultdict(list)
        self.replacements = defaultdict(list)
        self._index()

    def _index(self):
        inv = self.inventory
        # Also recognise hashed aliases of unversioned live outputs via hard links.
        live_files = {p for b in inv.builds for a in b["artifacts"] for p in a["files"]}
        for path, item in inv.entries.items():
            if item.identity in inv.live_ids:
                live_files.add(path)
            if not stat.S_ISREG(item.mode) or not path.startswith(
                "debug/.fingerprint/"
            ):
                continue
            match = re.fullmatch(
                r"debug/\.fingerprint/([^/]+)-([0-9a-f]{16})/"
                r"(test-integration-test|test-lib|test-bin|lib|bin|example)-([\w-]+)\.json",
                path,
            )
            if not match:
                continue
            package, suffix, kind, name = match.groups()
            if package not in inv.packages:
                continue
            area = "examples" if kind == "example" else "deps"
            output = f"debug/{area}/{name.replace('-', '_')}-{suffix}"
            self.paths[output].append(path)
            if kind == "lib" and (marker_entry := inv.entries.get(path[:-5])):
                if not stat.S_ISREG(marker_entry.mode) or marker_entry.length != 16:
                    continue
                # Cargo stores the dependency fingerprint as little-endian hex.
                marker = (self.workspace.target / path[:-5]).read_bytes()
                if re.fullmatch(rb"[0-9a-f]{16}", marker):
                    value = int.from_bytes(bytes.fromhex(marker.decode()), "little")
                    self.libraries[name.replace("-", "_"), value].append(path)

        for path in live_files:
            match = re.fullmatch(
                r"(debug/(?:deps|examples)/)([\w-]+)-([0-9a-f]{16})(?:\..*)?", path
            )
            if match:
                area, name, suffix = match.groups()
                name = name.replace("-", "_")
                self.live.add(f"{area}{name}-{suffix}")
                if name.startswith("lib"):
                    self.live.add(f"{area}{name[3:]}-{suffix}")
        for output in sorted(self.live):
            if current := self._lookup(output):
                self.replacements[current.signature].append(current)

    def _lookup(self, output):
        paths = self.paths.get(output, [])
        if len(paths) == 1:
            return Fingerprint.read(self.workspace.target, paths[0])
        return None

    def _workspace_edges(self, fp):
        # Follow one exact workspace dependency edge (e.g. app -> renderer).
        result = {}
        for edge in fp.dependencies.items():
            paths = self.libraries.get(edge, [])
            if len(paths) == 1 and (
                dep := Fingerprint.read(self.workspace.target, paths[0])
            ):
                result[dep.signature] = dep
        return result

    def _compare(self, old, current):
        removed = old.features.difference(*(fp.features for fp in current))
        required = self.workspace.required_deps[old.package]
        added = required.difference(old.dependencies).intersection(
            *(fp.dependencies for fp in current)
        )
        if removed or added:
            return {
                "source": old.path,
                "verified": [fp.path for fp in current],
                "retired_features": sorted(removed),
                "new_required_dependencies": sorted(added),
            }

    def _changes(self, old, current):
        if change := self._compare(old, current):
            yield change
        live_edges = [self._workspace_edges(fp) for fp in current]
        for signature, dep in self._workspace_edges(old).items():
            if any(signature not in edges for edges in live_edges):
                continue
            if change := self._compare(dep, [edges[signature] for edges in live_edges]):
                yield change

    def analyse(self, key, row):
        if row["kind"] == "incremental":
            result = self.objects.inspect(
                self.inventory.members[key], row["evidence"][1:]
            )
            outputs = result["outputs"]
            if self.live.intersection(outputs):
                row["hold"] = "live object owner"
                return {**result, "status": "live"}
            if len(outputs) > 1:
                row["hold"] = "conflicting object owners"
                return {**result, "status": "conflict"}
            if (
                not outputs
                or result["unmatched_objects"]
                or result["sessions_without_objects"]
            ):
                return {**result, "status": "unresolved"}
            output = outputs[0]
            owner = output.rsplit("/", 1)[1].rsplit("-", 1)[0]
            if owner != row["name"].replace("-", "_"):
                row["hold"] = "conflicting object owners"
                return {**result, "status": "conflict"}
        else:
            name, suffix = row["path"].removesuffix(".exe").rsplit("-", 1)
            output = f"{name.replace('-', '_')}-{suffix}"
            result = {"outputs": [output]}
        old = self._lookup(output)
        if not old or (row["kind"] == "test" and old.path != row["evidence"][1]):
            return {**result, "status": "unresolved"}
        result["fingerprint"] = old.path
        current = self.replacements.get(old.signature)
        if not current:
            return {**result, "status": "no verified equivalent"}
        result["replacements"] = [fp.path for fp in current]
        changes = list(self._changes(old, current))
        return {
            **result,
            "changes": changes,
            "status": "review change" if changes else "inconclusive",
        }

    def annotate(self):
        for key, row in self.inventory.rows.items():
            if not row["hold"]:
                row["comparison"] = self.analyse(key, row)


class RetiredOutputs:
    """Identify retired Cargo programs separately from regular cache candidates."""

    extensionless = os.name != "nt"
    program = re.compile(
        r"debug/(deps|examples)/([\w-]+?)(?:-([0-9a-f]{16}))?(\.exe)?$"
    )
    fingerprint = re.compile(
        r"debug/\.fingerprint/([\w-]+)-([0-9a-f]{16})/"
        r"(test-integration-test|test-bin|example|bin)-([\w-]+)\.json"
    )

    def __init__(self, workspace, inventory, aliases):
        self.workspace = workspace
        self.inv = inventory
        self.aliases = aliases
        self.plans = PlanIndex(workspace.target.parent)
        self.fingerprints = defaultdict(list)
        self.links = defaultdict(list)
        self.reserved = {
            self.norm(n) for n in inventory.current | set(inventory.dependencies)
        }
        self.packages = {self.norm(n) for n in inventory.packages}
        for path, entry in inventory.entries.items():
            if not stat.S_ISREG(entry.mode):
                continue
            if entry.links > 1:
                self.links[entry.identity].append(path)
            if match := self.fingerprint.fullmatch(path):
                package, suffix, kind, name = match.groups()
                area = "examples" if kind == "example" else "deps"
                self.fingerprints[area, self.norm(name)].append(
                    (package, suffix, kind, path)
                )

    @staticmethod
    def norm(name):
        return name.replace("-", "_").casefold()

    def _source(self, path, kind, name, package):
        # Accept only a dep-info rule for this exact output and a conventional
        # workspace-relative Rust entry point. Never open a path supplied by .d.
        dep = path.removesuffix(".exe") + ".d"
        entry = self.inv.entries.get(dep)
        if not entry or not stat.S_ISREG(entry.mode) or entry.length > 4 * 1024**2:
            return None
        text = (self.workspace.target / dep).read_bytes().decode("utf-8", "replace")
        output = (self.workspace.target / path).as_posix() + ": "
        sources = set()
        for line in text.splitlines():
            line = line.replace("\\ ", " ").replace("\\", "/")
            if line.startswith(output):
                sources.add(line[len(output) :].partition(" ")[0])
        if len(sources) != 1:
            return None
        source = sources.pop()
        if source == "src/main.rs" and kind in {"bin", "test-bin"}:
            # A renamed experiment can reuse the current source tree.
            if f"# env-dep:CARGO_PKG_NAME={package}" in text.splitlines():
                return dep, source
            return None
        folder = {"example": "examples", "test-integration-test": "tests"}.get(
            kind, "src/bin"
        )
        match = re.fullmatch(folder + r"/([\w-]+)(?:/main)?\.rs", source)
        if not match or self.norm(match[1]) != name:
            return None
        return dep, source

    def _owner(self, area, name, suffix):
        matches = [
            (pkg, kind, fp)
            for pkg, hashed, kind, fp in self.fingerprints[area, name]
            if (hashed == suffix if suffix else kind in {"bin", "example"})
        ]
        # Unhashed outputs may have several profiles for the same target.
        owners = {(pkg, kind) for pkg, kind, _ in matches}
        if len(owners) != 1:
            return None
        pkg, kind = owners.pop()
        return pkg, kind, sorted(fp for _, _, fp in matches)

    def _companions(self, path, windows, allow_alias):
        stem = path.removesuffix(".exe")
        paths = [path]
        if any(
            stem + ext in self.inv.entries
            for ext in (".dSYM", ".debug", ".dwp", ".dll", ".lib")
        ):
            return paths, "separate symbols or library"
        if windows:
            pdb = stem + ".pdb"
            if pdb not in self.inv.entries or not stat.S_ISREG(
                self.inv.entries[pdb].mode
            ):
                return paths, "missing PDB"
            paths.append(pdb)
        for p in paths.copy():
            item = self.inv.entries[p]
            if item.links == 1:
                continue
            aliases = [x for x in self.links[item.identity] if x != p]
            if (
                item.links != 2
                or len(aliases) != 1
                or aliases[0].count("/") != 1
                or not aliases[0].startswith("debug/")
                or self.norm(Path(aliases[0]).name) != self.norm(Path(p).name)
            ):
                return paths, "unrecognised links"
            paths.append(aliases[0])
        if len(paths) > (2 if windows else 1):
            if windows and len(paths) != 4:
                return paths, "partial aliases"
            if not allow_alias:
                return paths, "unexpected debug aliases"
            if not self.aliases:
                return paths, "debug aliases excluded"
        return paths, ""

    def collect(self):
        for path, item in sorted(self.inv.entries.items()):
            match = self.program.fullmatch(path)
            if not match or not stat.S_ISREG(item.mode):
                continue
            area, raw, suffix, windows = match.groups()
            if not windows and (not self.extensionless or not item.mode & 0o111):
                continue
            name = self.norm(raw)
            if name in self.reserved or self.norm(Path(path).stem) in self.reserved:
                continue
            owner = self._owner(area, name, suffix)
            if not owner:
                continue
            package, kind, fingerprints = owner
            if self.norm(package) in self.reserved - self.packages:
                continue
            paths, hold = self._companions(path, windows, kind == "bin" and not suffix)
            evidence = [package, kind, *fingerprints]
            if any(
                Fingerprint.read(self.workspace.target, fp) is None
                for fp in fingerprints
            ):
                hold = "unverified fingerprint"
            source = self._source(path, kind, name, package)
            if not source:
                hold = "unverified dep-info"
            else:
                dep, entry = source
                evidence.extend([dep, entry])
                root = self.workspace.target.parent
                if entry != "src/main.rs" and any(
                    os.path.lexists((root / manifest).parent / entry)
                    for manifest in self.workspace.manifests
                ):
                    hold = "source still present"
            hits = sorted(
                {
                    where
                    for ref, _, where in self.plans.references["debug"]
                    if any(
                        p.casefold() == ref
                        or p.casefold().removesuffix(".exe") == ref
                        or p.casefold().startswith(ref + "/")
                        for p in paths
                    )
                }
            )
            if hits:
                hold = "referenced by plan"
                evidence.extend(hits)
            if (
                self.inv.builds
                and max(self.inv.entries[p].modified for p in paths)
                >= self.inv.builds[0]["start"]
            ):
                hold = "touched during builds"
            key = self.inv._add("retired", name, paths, evidence, hold)
            self.inv.rows[key].update(path=path, paths=sorted(paths))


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
        retired_workspace=None,
        include_aliases=False,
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
        if retired_workspace:
            retired = RetiredOutputs(retired_workspace, self, include_aliases)
            retired.collect()
            self.retired = {
                "include_aliases": include_aliases,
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

    def _add(self, kind, name, paths, evidence, reason=""):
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
            key = self._add("incremental", name, paths, [label, *sorted(sessions)], why)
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
            self._add(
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


def findings(comparison):
    notes = []
    for change in comparison.get("changes", []):
        package = Path(change["source"]).parent.name.rsplit("-", 1)[0]
        if removed := change["retired_features"]:
            notes.append(f"{package} retired features " + ", ".join(removed))
        if added := change["new_required_dependencies"]:
            notes.append(f"{package} now requires " + ", ".join(added))
    return " / ".join(dict.fromkeys(notes)) or comparison["status"]


def display_comparisons(probe, limit):
    groups = defaultdict(list)
    rows = probe.report["candidates"]
    for key, row in rows.items():
        if comparison := row.get("comparison"):
            groups[comparison["status"]].append(key)
    if not groups:
        return

    summary = []
    for status, keys in sorted(groups.items()):
        paths = (p for k in keys for p in probe.members[k])
        logical, _, last = measure(probe.entries, paths)
        counts = Counter(rows[k]["kind"] for k in keys)
        summary.append(
            [
                status,
                str(counts["incremental"]),
                str(counts["test"]),
                size(logical),
                size(last),
            ]
        )
    table(
        "Verified evidence for initially reviewable groups (all ages)",
        ["Finding", "Incremental", "Tests", "Logical", "Last link"],
        summary,
    )
    for status in ("live", "conflict", "review change"):
        if status not in groups:
            continue
        ids = sorted(groups[status], key=lambda k: (-rows[k]["sizes"][2], k))
        table(
            f"{status} ({len(ids)} groups)",
            ["ID", "Last link", "Target", "Evidence"],
            [
                [
                    key,
                    size(rows[key]["sizes"][2]),
                    rows[key]["name"],
                    findings(rows[key]["comparison"])
                    if status == "review change"
                    else ", ".join(rows[key]["comparison"]["outputs"]),
                ]
                for key in ids[:limit]
            ],
        )
    print(
        "Changes are review leads only. Check candidates[ID].comparison before selecting."
    )


def display_retired(report, limit, window):
    now = report["as_of"]
    rows = report["candidates"]
    print(
        "Retired debug outputs",
        "with verified builds"
        if report["builds"]
        else "(inspection only, live builds unknown)",
    )
    print(
        "Matching top-level debug aliases:",
        "included" if report["retired"]["include_aliases"] else "protected",
    )
    candidate_summary(rows, now, CARGO_AGES)
    ordered = sorted(rows.items(), key=lambda pair: (-pair[1]["sizes"][2], pair[0]))
    for title, subset in [
        (
            "Retired outputs over 12h",
            [(k, r) for k, r in ordered if r["tier"] == "priority"] if window else [],
        ),
        (
            "Retired outputs " + (window.labels[1] if window else "all ages"),
            [
                (k, r)
                for k, r in ordered
                if not window or window.band(r["newest"], now) == 1
            ],
        ),
    ]:
        if subset:
            table(
                f"{title} ({len(subset)} groups)",
                ["ID", "Newest UTC", "Age", "Last link", "Review / hold", "Program"],
                [
                    [
                        k,
                        stamp(r["newest"]),
                        relative_age(r["newest"], now),
                        size(r["sizes"][2]),
                        r["hold"] or "two checks",
                        r["path"],
                    ]
                    for k, r in subset[:limit]
                ],
            )
    print(
        "Use --age-window all --limit 0 for every group. Inspect paths and evidence in JSON."
    )


def candidate_summary(rows, now, window):
    """Count each group once, including all holds even when details are limited."""
    summary = []
    for kind in sorted({r["kind"] for r in rows.values()}):
        group = [r for r in rows.values() if r["kind"] == kind]
        bands = [("All", group)]
        if window:
            bands.extend(
                (label, [r for r in group if window.band(r["newest"], now) == i])
                for i, label in enumerate(window.labels)
            )
        for label, candidates in bands:
            holds = Counter(r["hold"] for r in candidates)
            working = holds["working session"]
            unresolved = holds["unresolved test"] + holds["unknown plans"]
            protected = len(candidates) - holds[""] - working - unresolved
            review_bytes = sum(r["sizes"][0] for r in candidates if not r["hold"])
            summary.append(
                [
                    kind,
                    label,
                    str(len(candidates)),
                    str(protected),
                    str(working),
                    str(unresolved),
                    str(holds[""]),
                    size(review_bytes),
                ]
            )
    table(
        f"Candidate groups at {stamp(now)} UTC (review sizes are logical)",
        [
            "Kind",
            "Age",
            "Total",
            "Protected",
            "Working",
            "Unresolved",
            "Review",
            "Review size",
        ],
        summary,
    )


def test_targets(rows, limit):
    groups = defaultdict(list)
    for row in rows.values():
        if row["kind"] == "test":
            groups[row["evidence"][0], row["name"]].append(row)
    totals = [
        (
            sum(r["sizes"][0] for r in tests),
            package,
            target,
            len(tests),
            sum(not r["hold"] for r in tests),
        )
        for (package, target), tests in groups.items()
    ]
    table(
        "Test binaries and companion symbols by target (all ages)",
        ["Package", "Target", "Groups", "Review", "Logical"],
        [
            [package, target, str(count), str(review), size(total)]
            for total, package, target, count, review in sorted(totals, reverse=True)[
                :limit
            ]
        ],
    )


def display(totals, rows, limit, now, window):
    print(
        "Target (logical / unique file IDs):",
        *map(size, totals["target"]["all"][:2]),
    )
    counts = Counter(r["name"] for r in rows.values() if r["kind"] == "incremental")
    labels = {
        r["name"]: r["evidence"][0] for r in rows.values() if r["kind"] == "incremental"
    }
    for group in ("root", "debug", "deps", "incremental"):
        areas = [(values, name) for name, values in totals.get(group, {}).items()]
        inc = group == "incremental"
        headers = ["Group", "Logical", "Unique"] + (
            ["Variants", "Name match"] if inc else []
        )
        table(
            group,
            headers,
            [
                [name, size(s[0]), size(s[1])]
                + ([str(counts[name]), labels[name]] if inc else [])
                for s, name in sorted(areas, reverse=True)[:limit]
            ],
        )
    test_targets(rows, limit)
    candidate_summary(rows, now, CARGO_AGES)
    priority = sorted(
        (
            (key, row)
            for key, row in rows.items()
            if not row["hold"] and row["tier"] == "priority"
        ),
        key=lambda pair: (-pair[1]["sizes"][2], pair[1]["newest"], pair[0]),
    )
    table(
        f"Priority review over 12h ({len(priority)} groups, largest last-link sizes first)",
        ["ID", "Kind", "Newest UTC", "Age", "Last link", "Path"],
        [
            [
                key,
                row["kind"],
                stamp(row["newest"]),
                relative_age(row["newest"], now),
                size(row["sizes"][2]),
                row["path"],
            ]
            for key, row in priority[:limit]
        ],
    )
    if window:
        print(
            f"Detail tables below show {window.labels[1]} only. Use --age-window all for every age."
        )
        rows = {k: r for k, r in rows.items() if window.band(r["newest"], now) == 1}
    for kind, order in (
        ("incremental", "oldest"),
        ("incremental", "largest"),
        ("test", "largest"),
    ):
        subset = [(k, r) for k, r in rows.items() if r["kind"] == kind]
        subset.sort(
            key=lambda x: (
                x[1]["newest"] if order == "oldest" else -x[1]["sizes"][0],
                x[0],
            )
        )
        table(
            f"{kind} - {order} ({len(subset)} total)",
            [
                "ID",
                "Newest UTC",
                "Age",
                "Logical",
                "Last link",
                "Review / hold",
                "Path",
            ],
            [
                [
                    k,
                    stamp(r["newest"]),
                    relative_age(r["newest"], now),
                    size(r["sizes"][0]),
                    size(r["sizes"][2]),
                    r["hold"] or r["tier"],
                    r["path"],
                ]
                for k, r in subset[:limit]
            ],
        )


def signature(entries):
    h = hashlib.sha256()
    for path, item in sorted(entries.items()):
        h.update(repr((path, item)).encode("utf-8", "surrogatepass"))
    return h.hexdigest()


PLAN_DIRS = (".agent/plans", ".agents/plans", "plans", "docs/plans")
RESERVED = {"debug", "release", "doc", "tmp", "test", "bench", "package", "profiles"}
SOURCE_DIRS = {
    "src",
    "source",
    "crates",
    "assets",
    "vendor",
    ".git",
    "fixtures",
    "tests",
}
COMPILED = {
    ".rlib",
    ".rmeta",
    ".o",
    ".obj",
    ".bc",
    ".dll",
    ".lib",
    ".a",
    ".so",
    ".dylib",
}


class PlanIndex:
    """Index plan references without trusting search output as a source of paths."""

    pattern = re.compile(r"(?<![\w.-])(?:target/|<!--\s*experiment:\s*)([\w./%*-]+)")

    def __init__(self, root: Path):
        self.hashes = {}
        self.references = defaultdict(list)
        paths = list(self._plans(root))
        rg = shutil.which("rg")
        matches = self._search(rg, root, paths) if rg and paths else None
        for path in paths:
            content = (root / path).read_bytes()
            self.hashes[path] = hashlib.sha256(content).hexdigest()
            text = content.decode("utf-8-sig")
            # Preserve Python's line numbering for CR-only and Unicode line breaks.
            if matches is None or re.search(
                r"\r(?!\n)|[\v\f\x1c-\x1e\x85\u2028\u2029]", text
            ):
                lines = enumerate(text.splitlines(), 1)
            else:
                lines = matches[path]
            self._index(path, lines)

    @staticmethod
    def _plans(root):
        for folder in PLAN_DIRS:
            base = root / folder
            if not base.exists():
                continue
            require(
                base.resolve() == base and not linked(base.parent.lstat()),
                f"Linked plans: {base}",
            )
            files, skipped = scan(base)
            require(not skipped, f"Incomplete plan scan: {skipped[:3]}")
            for name, entry in sorted(files.items()):
                if stat.S_ISREG(entry.mode) and name.lower().endswith(".md"):
                    yield f"{folder}/{name}"

    @staticmethod
    def _search(rg, root, paths):
        # Explicit files include ignored plans. A failed search must never yield partial evidence.
        args = [
            rg,
            "--no-config",
            "--json",
            "--text",
            "--encoding",
            "none",
            "-i",
            "-F",
            "-e",
            "target",
            "-e",
            "experiment",
            "--",
            *paths,
        ]
        try:
            result = subprocess.run(args, check=False, cwd=root, capture_output=True)
            require(result.returncode in (0, 1) and not result.stderr, "Search failed")
            matches = {path: [] for path in paths}
            stats = {}
            for record in result.stdout.splitlines():
                event = json.loads(record)
                if event["type"] == "summary":
                    stats = event["data"]["stats"]
                if event["type"] == "match":
                    data = event["data"]
                    path = Path(data["path"]["text"]).as_posix()
                    matches[path].append((data["line_number"], data["lines"]["text"]))
            require(
                stats["searches"] == len(paths)
                and stats["matched_lines"] == sum(map(len, matches.values())),
                "Incomplete plan search",
            )
            return matches
        except (OSError, ValueError, KeyError, TypeError):
            print(
                "ripgrep search incomplete. Reading plans with Python.", file=sys.stderr
            )
            return None

    def _index(self, path, lines):
        archived = "archive" in path.casefold().split("/")[:-1]
        for number, line in lines:
            line = line.replace("\\", "/").casefold()
            for match in self.pattern.finditer(line):
                ref = unquote(match[1]).casefold().rstrip("./")
                if "*" in ref:
                    # A pattern only identifies the containing directory.
                    ref = ref.split("*", 1)[0].rpartition("/")[0]
                self.references[ref.partition("/")[0]].append(
                    (ref, archived, f"{path}:{number}")
                )

    def for_run(self, run, files):
        name = run.casefold()
        top = name.partition("/")[0]
        # Direct files under an experiment are separate from sibling runs.
        direct = {p.casefold() for p in files} if name == top else set()
        return [
            (ref, archived, source)
            for ref, archived, source in self.references[top]
            if ref in {name, top}
            or ref in direct
            or (name != top and ref.startswith(name + "/"))
        ]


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
            suffix in COMPILED | {".exe", ".pdb"}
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


def experiment_inventory(target, entries):
    plans = PlanIndex(target.parent)
    rows, members, runs = {}, {}, {}
    for run, files in sorted(experiment_files(entries).items()):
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
            kind = experiment_kind(path, entries)
            if kind:
                buckets[
                    kind, path.rpartition("/")[0] if kind == "frames" else run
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
                for kind in ("build", "frames")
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
            members[key] = paths
    return {"plans": plans.hashes, "runs": runs, "candidates": rows}, members


def display_experiments(report, limit, now):
    runs = report["runs"]
    rows = report["candidates"]
    order = {"archived": 0, "unknown": 1, "mixed": 2, "active": 3}
    names = sorted(
        runs, key=lambda n: (order[runs[n]["status"]], -runs[n]["sizes"][0], n)
    )
    table(
        "Experiments by plan status",
        [
            "Plans",
            "Newest UTC",
            "Age",
            "Total",
            "Build",
            "Frames",
            "Run",
            "Plan matches",
        ],
        [
            [
                runs[n]["status"],
                stamp(runs[n]["newest"]),
                relative_age(runs[n]["newest"], now),
                size(runs[n]["sizes"][0]),
                size(runs[n]["by_kind"]["build"][0]),
                size(runs[n]["by_kind"]["frames"][0]),
                n,
                ", ".join(
                    sorted(
                        {
                            Path(s.rsplit(":", 1)[0]).stem
                            for s in runs[n]["active"] + runs[n]["archived"]
                        }
                    )
                )
                or "-",
            ]
            for n in names[:limit]
        ],
    )
    candidate_summary(rows, now, None)
    ids = sorted(
        rows,
        key=lambda k: (
            bool(rows[k]["hold"]),
            order[runs[rows[k]["run"]]["status"]],
            -rows[k]["sizes"][2],
            k,
        ),
    )
    table(
        "Archived candidates first",
        ["ID", "Kind", "Files", "Logical", "Last link", "Status", "Folder"],
        [
            [
                k,
                r["kind"],
                str(r["files"]),
                size(r["sizes"][0]),
                size(r["sizes"][2]),
                r["hold"] or "review",
                r["path"],
            ]
            for k in ids[:limit]
            for r in [rows[k]]
        ],
    )
    print(
        "Check plans and retain benchmark results before review. See saved JSON for lines and files."
    )


def save(path, data, target):
    path = path.resolve()
    require(not path.is_relative_to(target), "Keep reports outside target")
    with path.open("x", encoding="utf-8") as f:
        json.dump(data, f, indent=2, sort_keys=True)
    print("Saved", path)


def remove(target, entries, selected, *, experiment=False, refresh=False):
    """Operate only on the scanner's fresh listing, children before parents."""
    removed_links = Counter()
    before = shutil.disk_usage(target).free
    removed = 0
    try:
        for rel in sorted(selected, key=lambda p: p.count("/"), reverse=True):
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
                path.unlink()
                removed_links[now.identity] += 1
            removed += 1
    finally:
        delta = shutil.disk_usage(target).free - before
        print(
            f"Removed {removed}/{len(selected)} entries. Free space change: {size(delta)}"
        )
    remaining, skipped = scan(target)
    require(
        not skipped and set(remaining) == set(entries).difference(selected),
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
        "Recheck plan references and surviving evidence."
        if experiment
        else "Dynamic viewer already verified."
        if refresh
        else "Verify the dynamic build before other Cargo commands.",
    )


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
                in COMPILED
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

    def apply(self, review):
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
            self._finish(review, free)
        except (Exception, KeyboardInterrupt):
            if self.backup.exists():
                print(
                    "Refresh interrupted. Inspect both profiles before retrying. Recovery path:",
                    self.backup,
                    file=sys.stderr,
                )
            raise

    def _finish(self, review, free):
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
    ):
        target = workspace.target
        entries, skipped = scan(target)
        if experiments:
            report, members = experiment_inventory(target, entries)
        else:
            cargo = CargoInventory(
                entries,
                workspace.packages,
                builds,
                locked_names(),
                as_of=as_of,
                retired_workspace=workspace if retired else None,
                include_aliases=include_aliases,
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
            if row["kind"] in {"build", "frames"}:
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


def run(args):
    workspace = Workspace.discover()
    if args.action in {"review-refresh", "apply-refresh"}:
        refresh = DebugRefresh(workspace)
        if args.action == "review-refresh":
            review = refresh.review()
            print(
                "Replace",
                refresh.debug,
                f"({review['entries']} entries, including recent builds)",
            )
            print("Target before (logical / unique):", *map(size, review["before"][:2]))
            print(
                "Old debug profile (logical / unique):", *map(size, review["debug"][:2])
            )
            print(
                "Free space for the rebuild:",
                size(shutil.disk_usage(workspace.target).free),
            )
            print(
                "Keep release and experiments. Rebuild default, dynamic and repeat dynamic offline."
            )
            save(args.save, review, workspace.target)
            print("Review confirmation:", digest(review)[:16])
        else:
            review = json.loads(args.report.read_text(encoding="utf-8"))
            require(
                digest(review)[:16] == args.confirm,
                "Confirmation does not match the review",
            )
            refresh.apply(review)
        return
    experiments = args.action.endswith("experiments")
    if args.action in {"probe", "experiments"}:
        require(args.limit >= 0, "Limit must be non-negative")
        builds = []
        if not experiments:
            require(
                not args.features or args.verify_builds,
                "Features require --verify-builds",
            )
            if args.verify_builds:
                builds = workspace.verify_builds(args.features)
        probe = Probe.collect(
            workspace,
            experiments=experiments,
            builds=builds,
            retired=getattr(args, "retired", False),
            include_aliases=getattr(args, "include_debug_aliases", False),
        )
        probe.show(args.limit or None, None if experiments else args.age_window)
        if args.save:
            save(args.save, probe.report, workspace.target)
        return

    data = json.loads(args.report.read_text(encoding="utf-8"))
    if args.action.startswith("apply"):
        require(
            digest(data)[:16] == args.confirm, "Confirmation does not match the review"
        )
        probe = Probe.revalidate(workspace, data["probe"], experiments=experiments)
        selected = probe.select(data["reasons"], data.get("corroboration"))
        workspace.guard()
        remove(workspace.target, probe.entries, selected, experiment=experiments)
        return

    probe = Probe.revalidate(workspace, data, experiments=experiments)
    reasons = evidence_map(args.select)
    corroboration = evidence_map(getattr(args, "corroborate", ()))
    probe.select(reasons, corroboration)
    review = {"probe": probe.report, "reasons": reasons}
    if corroboration:
        review["corroboration"] = corroboration
    save(args.save, review, workspace.target)
    print("Review confirmation:", digest(review)[:16])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    review_refresh = actions.add_parser(
        "review-refresh",
        help="Preview replacing only target/debug and warming the viewer",
    )
    review_refresh.add_argument("--save", type=Path, required=True)
    apply_refresh = actions.add_parser(
        "apply-refresh",
        help="Rebuild the reviewed debug profile before removing its backup",
    )
    apply_refresh.add_argument("report", type=Path)
    apply_refresh.add_argument("--confirm", required=True)
    probe = actions.add_parser("probe", help="Inspect without building by default")
    probe.add_argument(
        "--limit", type=int, default=10, help="Rows per table, 0 for all"
    )
    probe.add_argument("--save", type=Path, help="New JSON file outside target")
    probe.add_argument(
        "--retired",
        action="store_true",
        help="Inspect retired debug tests, binaries and examples separately",
    )
    probe.add_argument(
        "--include-debug-aliases",
        action="store_true",
        help="With --retired, allow matching top-level debug hard links in reviewed groups",
    )
    probe.add_argument(
        "--age-window",
        type=AgeWindow.parse,
        default=AgeWindow(),
        metavar="LOW,HIGH|all",
        help="Limit detail tables to this age in hours (default 6,12). All ages remain in JSON.",
    )
    probe.add_argument(
        "--verify-builds",
        action="store_true",
        help="Run live Cargo builds and compare object paths and fingerprints",
    )
    probe.add_argument(
        "--features", action="append", default=[], help="Additional build, repeatable"
    )
    experiments = actions.add_parser(
        "experiments", help="Inspect experiment runs and project plans"
    )
    experiments.add_argument(
        "--limit", type=int, default=20, help="Rows per table, 0 for all"
    )
    experiments.add_argument("--save", type=Path, help="New JSON file outside target")
    for suffix, scope in (
        ("", "verified Cargo"),
        ("-experiments", "archived experiment"),
    ):
        review = actions.add_parser(
            "review" + suffix, help=f"Preview selected {scope} outputs"
        )
        review.add_argument("report", type=Path)
        review.add_argument(
            "--select", action="append", required=True, metavar="ID=EVIDENCE"
        )
        if not suffix:
            review.add_argument(
                "--corroborate",
                action="append",
                default=[],
                metavar="ID=EVIDENCE",
                help="Second independent reason required for each 6-12h group and all retired outputs",
            )
        review.add_argument("--save", type=Path, required=True)
        apply = actions.add_parser(
            "apply" + suffix, help=f"Remove reviewed {scope} outputs"
        )
        apply.add_argument("report", type=Path)
        apply.add_argument("--confirm", required=True)
    args = parser.parse_args()
    if args.action == "probe" and args.include_debug_aliases and not args.retired:
        parser.error("--include-debug-aliases requires --retired")
    try:
        run(args)
    except (
        OSError,
        ValueError,
        KeyError,
        TypeError,
        subprocess.CalledProcessError,
    ) as exc:
        parser.exit(1, f"Stopped: {exc}\n")


if __name__ == "__main__":
    main()
