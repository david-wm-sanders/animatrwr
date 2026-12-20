"""Protect live programs and match retired executables to their companions."""

import os
import re
import stat
from collections import defaultdict
from pathlib import Path

from .evidence import Fingerprint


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

    def __init__(self, workspace, plans, *, include_aliases=False):
        self.workspace = workspace
        self.plans = plans
        self.include_aliases = include_aliases

    def _index(self, inventory):
        self.inv = inventory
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
            if not self.include_aliases:
                return paths, "debug aliases excluded"
        return paths, ""

    def collect(self, inventory):
        self._index(inventory)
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
            key = self.inv.add_candidate("retired", name, paths, evidence, hold)
            self.inv.rows[key].update(path=path, paths=sorted(paths))
