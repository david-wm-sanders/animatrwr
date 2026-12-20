"""Find redundant captures and journal explicitly reviewed removals."""

import json
import re
import stat
from collections import defaultdict
from pathlib import Path
from urllib.parse import unquote

from .. import digest, require
from ..cargo import COMPILED_SUFFIXES
from ..filesystem import Entry
from . import RESERVED, SOURCE_DIRS
from .captures import CAPTURE_SUFFIXES, CaptureManifest, capture_files, capture_hash
from .plans import PlanIndex

# Only raw diagnostics are eligible. Encoded media are checked in the approved
# baseline but remain outside this selection, even when byte-identical.
RAW_CAPTURES = CAPTURE_SUFFIXES - {".png", ".webp"}
PROTECTED_CAPTURE = re.compile(
    r"(?:^|[/_.-])(?:baseline|approved|final|verified|reference|signoff|golden)(?:$|[/_.-])",
    re.IGNORECASE,
)


class DuplicateCaptures:
    """A single immutable survivor tree, separate from every scratch selection."""

    def __init__(self, target, entries, options):
        self.target = target
        self.entries = entries
        keep = Path(options["keep"])
        baseline = Path(options["baseline"])
        require(keep.resolve(strict=True) == keep and keep.is_dir(), "Invalid --keep")
        self.folder = keep.relative_to(target).as_posix()
        require(
            self.folder.count("/") >= 1 and self.folder in entries,
            "Choose a run below target/<experiment>/",
        )
        self.prefix = self.folder.rpartition("/")[0] + "/"
        require(
            not baseline.resolve().is_relative_to(target),
            "Keep the approved manifest outside target",
        )
        manifest = CaptureManifest.load(baseline)
        self.baseline_hash = digest(manifest.report())
        expected = manifest.cases
        actual = capture_files(keep)
        require(expected.keys() == actual.keys(), "Approved capture list changed")
        self.by_size = defaultdict(lambda: defaultdict(list))
        for name, entry in actual.items():
            path = f"{self.folder}/{name}"
            sha = capture_hash(target / path, entry)
            require(
                entry == entries[path]
                and entry.length == expected[name]["bytes"]
                and sha == expected[name]["sha256"],
                f"Approved capture changed: {name}",
            )
            self.by_size[entry.length][sha].append(path)

        # Bind summaries and source evidence to the review. Protect raw captures
        # named by local reports, including URL-encoded links and Windows paths.
        self.evidence = {}
        self.references = set()
        for path, entry in entries.items():
            if not self.in_scope(path) or not stat.S_ISREG(entry.mode):
                continue
            suffix = Path(path).suffix.lower()
            if suffix in RAW_CAPTURES or suffix in COMPILED_SUFFIXES | {".exe", ".pdb"}:
                continue
            self.evidence[path] = capture_hash(target / path, entry)
            if suffix in {".html", ".htm", ".md", ".json", ".csv", ".tsv"}:
                with (target / path).open(encoding="utf-8-sig", errors="replace") as f:
                    for line in f:
                        text = unquote(line).replace("\\", "/").casefold()
                        for name in re.findall(r"[\w.-]+", text):
                            if "." in name and Path(name).suffix in RAW_CAPTURES:
                                self.references.add(name)

    def in_scope(self, path):
        return path.startswith(self.prefix)

    def candidate(self, path):
        return (
            self.in_scope(path)
            and not path.startswith(self.folder + "/")
            and "/" in path[len(self.prefix) :]
            and Path(path).suffix.lower() in RAW_CAPTURES
        )

    def match(self, folder, paths, references):
        parts = folder.split("/")
        if any(
            part.casefold() in SOURCE_DIRS | RESERVED
            or part.startswith(".")
            or part.endswith("-working")
            or "/".join(parts[:i] + ["Cargo.toml"]) in self.entries
            for i, part in enumerate(parts, 1)
        ):
            return "source or build tree", {}
        if any(PROTECTED_CAPTURE.search(p[len(self.prefix) :]) for p in paths):
            return "reference output", {}
        if any(not re.fullmatch(r"[\w.-]+", Path(p).name) for p in paths):
            return "check unusual filename", {}
        if any(ref.startswith(folder.casefold() + "/") for ref in references) or any(
            Path(p).name.casefold() in self.references for p in paths
        ):
            return "report dependency", {}

        copies = {}
        for path in paths:
            item = self.entries[path]
            options = self.by_size.get(item.length)
            if not options:
                return "unmatched size", {}
            sha = capture_hash(self.target / path, item)
            survivors = options.get(sha)
            if not survivors:
                return "unique capture", {}
            relative = path[len(self.prefix) :].partition("/")[2]
            same = f"{self.folder}/{relative}"
            survivor = same if same in survivors else survivors[0]
            copies[path] = {
                "identity": item.identity,
                "bytes": item.length,
                "sha256": sha,
                "retained": survivor,
                "retained_identity": self.entries[survivor].identity,
            }
        return "", copies


class CaptureJournal:
    """Validate both sides immediately before deletion and log completed paths."""

    def __init__(self, target, probe, selected, stream):
        self.target = target
        self.entries = probe.entries
        self.stream = stream
        self.copies = {
            path: pair
            for row in probe.report["candidates"].values()
            for path, pair in row["copies"].items()
        }
        self.survivors = {self.copies[p]["retained"] for p in selected}
        require(self.survivors.isdisjoint(selected), "Selection includes a survivor")

    def log(self, **data):
        print(json.dumps(data), file=self.stream, flush=True)

    def verify(self, name, sha):
        path = self.target / name
        entry = Entry.read(path)
        require(
            path.resolve(strict=True) == path
            and entry.identity == self.entries[name].identity
            and capture_hash(path, entry) == sha,
            f"Capture or evidence changed: {name}",
        )

    def before(self, name):
        pair = self.copies[name]
        self.verify(pair["retained"], pair["sha256"])
        self.verify(name, pair["sha256"])


def apply_duplicates(target, probe, selected, review_path, token, *, remove):
    """Journal a reviewed removal and recheck survivors before recording success."""
    review = review_path.resolve(strict=True)
    require(not review.is_relative_to(target), "Keep the review outside target")
    journal = review.with_name(review.name + ".progress.jsonl")
    approved = probe.report["duplicates"]
    require(not journal.exists(), "Journal exists. Inspect progress and probe again")
    print("Recovery journal:", journal)
    with journal.open("x", encoding="utf-8") as stream:
        audit = CaptureJournal(target, probe, selected, stream)
        audit.log(review=token, selected=len(selected))
        remove(target, probe.entries, selected, experiment=True, audit=audit)
        for path, sha in probe.report["evidence"].items():
            audit.verify(path, sha)
        manifest = CaptureManifest.load(Path(approved["baseline"]))
        require(
            digest(manifest.report()) == probe.report["baseline_hash"],
            "Baseline changed",
        )
        keep = Path(approved["keep"]).relative_to(target)
        for name, case in manifest.cases.items():
            audit.verify((keep / name).as_posix(), case["sha256"])
        require(
            PlanIndex(target.parent).hashes == probe.report["plans"], "Plans changed"
        )
        audit.log(verified=True, survivors=len(audit.survivors))
        print("Verified approved captures, retained evidence and plan hashes.")
