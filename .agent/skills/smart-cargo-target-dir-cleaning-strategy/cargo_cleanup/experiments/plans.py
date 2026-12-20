"""Index plan references with ripgrep or a complete Python fallback."""

import hashlib
import json
import re
import shutil
import stat
import subprocess
import sys
from collections import defaultdict
from pathlib import Path
from urllib.parse import unquote

from .. import require
from ..filesystem import linked, scan

PLAN_DIRS = (".agent/plans", ".agents/plans", "plans", "docs/plans")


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
