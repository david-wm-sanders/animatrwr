"""Match object owners and Cargo fingerprints to verified live builds."""

import json
import os
import re
import stat
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path

from .. import digest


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
        for edge, dep in self._workspace_edges(old).items():
            if any(edge not in edges for edges in live_edges):
                continue
            if change := self._compare(dep, [edges[edge] for edges in live_edges]):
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
