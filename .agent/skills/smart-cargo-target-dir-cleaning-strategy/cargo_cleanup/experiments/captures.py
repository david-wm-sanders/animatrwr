"""Record and compare capture manifests, including retained and replayed cases."""

import hashlib
import json
import os
import re
import stat
import sys
from collections import defaultdict
from dataclasses import dataclass
from fnmatch import fnmatchcase
from pathlib import Path

from .. import require
from ..filesystem import Entry, linked, scan

# An experiment can keep many equal frames. The relative path identifies the
# case (including backend, pass and repetition), never the content hash.
# Only raw diagnostics are candidates for compression or duplicate removal.
RAW_CAPTURES = {
    ".rgba",
    ".rgb",
    ".ids",
    ".compute",
    ".bits",
    ".coverage",
    ".candidates",
}
CAPTURE_SUFFIXES = RAW_CAPTURES | {".png", ".webp"}
CAPTURE_SCHEMA = "animatrwr/capture-sha256/v1"
PROVENANCE = {"revision", "patches", "command"}
CAPTURE_FIELDS = {
    "scene",
    "view",
    "frame",
    "pass",
    "backend",
    "format",
    "width",
    "height",
    "samples",
    "camera",
    "settings",
    "gpu",
    "driver",
    "features",
    "toolchain",
}


def capture_json(path):
    def unique(pairs):
        result = {}
        for key, value in pairs:
            require(key not in result, f"Repeated JSON key or capture case: {key}")
            result[key] = value
        return result

    data = json.loads(path.read_text(encoding="utf-8-sig"), object_pairs_hook=unique)
    require(isinstance(data, dict), f"Expected an object in {path}")
    return data


def capture_hash(path, entry):
    with path.open("rb") as stream:
        s = os.fstat(stream.fileno())
        require(
            (s.st_dev, s.st_ino) == entry.identity and stat.S_ISREG(s.st_mode),
            f"File replaced before hashing: {path}",
        )
        value = hashlib.file_digest(stream, "sha256").hexdigest()
    require(Entry.read(path) == entry, f"File changed while hashing: {path}")
    return value


def capture_files(folder):
    root = folder.absolute()
    require(
        root.is_dir()
        and root.resolve(strict=True) == root
        and not linked(root.lstat()),
        f"Expected an ordinary capture directory: {folder}",
    )
    entries, skipped = scan(root)
    require(not skipped, f"Incomplete capture scan: {skipped[:3]}")
    return {
        name: entry
        for name, entry in sorted(entries.items())
        if stat.S_ISREG(entry.mode) and Path(name).suffix.lower() in CAPTURE_SUFFIXES
    }


def validate_fields(values, allowed):
    require(isinstance(values, dict), "Expected a capture metadata object")
    unknown = values.keys() - allowed
    require(not unknown, f"Unknown capture metadata: {sorted(unknown)}")
    for key in ("width", "height", "samples"):
        if values.get(key) is not None:
            require(type(values[key]) is int and values[key] > 0, f"Invalid {key}")


def capture_settings(metadata):
    options = dict(metadata or {})
    overrides = options.pop("cases", {})
    validate_fields(options, CAPTURE_FIELDS | PROVENANCE)
    require(isinstance(overrides, dict), "Expected case patterns in 'cases'")
    for fields in overrides.values():
        validate_fields(fields, CAPTURE_FIELDS)
    return {key: options.get(key) for key in CAPTURE_FIELDS | PROVENANCE}, overrides


def case_fields(name, overrides, unused=None):
    fields = {}
    for pattern, values in overrides.items():
        if fnmatchcase(name, pattern):
            if unused is not None:
                unused.discard(pattern)
            require(
                not fields.keys() & values.keys(),
                f"Repeated metadata for {name}",
            )
            fields.update(values)
    return fields


@dataclass
class CaptureManifest:
    """Exact bytes and caller-supplied producing context, independent of Cargo builds."""

    context: dict
    inputs: dict
    cases: dict

    @classmethod
    def record(cls, folder, metadata=None, inputs=()):
        context, overrides = capture_settings(metadata)
        source = {}
        for item in inputs:
            key, _, filename = item.partition("=")
            require(
                key and filename and key not in source,
                f"Invalid or repeated input: {item}",
            )
            path = Path(filename)
            source[key] = capture_hash(path, Entry.read(path))

        entries = capture_files(folder)
        cases = {}
        unused = set(overrides)
        for name, entry in entries.items():
            require(entry.length, f"Empty capture: {name}")
            cases[name] = {
                "bytes": entry.length,
                "sha256": capture_hash(folder / name, entry),
                "fields": case_fields(name, overrides, unused),
            }
        require(
            capture_files(folder) == entries, "Capture inventory changed during scan"
        )
        if unused:
            print("Unmatched case patterns:", sorted(unused), file=sys.stderr)
        return cls(context, source, cases)

    def report(self):
        return {
            "schema": CAPTURE_SCHEMA,
            "context": self.context,
            "inputs": self.inputs,
            "cases": self.cases,
        }

    @classmethod
    def load(cls, path):
        data = capture_json(path)
        require(data.get("schema") == CAPTURE_SCHEMA, "Unsupported capture manifest")
        context, inputs, cases = data["context"], data["inputs"], data["cases"]
        validate_fields(context, CAPTURE_FIELDS | PROVENANCE)
        require(
            context.keys() == CAPTURE_FIELDS | PROVENANCE, "Incomplete capture context"
        )
        require(isinstance(inputs, dict), "Invalid input list")
        require(isinstance(cases, dict) and cases, "Empty or invalid baseline")
        for key, value in inputs.items():
            require(
                key and re.fullmatch("[0-9a-f]{64}", value), f"Invalid input: {key}"
            )
        for name, case in cases.items():
            require(
                isinstance(case, dict)
                and Path(name).suffix.lower() in CAPTURE_SUFFIXES
                and type(case["bytes"]) is int
                and case["bytes"] > 0
                and re.fullmatch("[0-9a-f]{64}", case["sha256"]),
                f"Invalid capture: {name}",
            )
            validate_fields(case["fields"], CAPTURE_FIELDS)
        return cls(context, inputs, cases)

    def compare(self, candidate):
        before, after = self.cases, candidate.cases
        differences = {
            "missing": sorted(before.keys() - after.keys()),
            "extra": sorted(after.keys() - before.keys()),
            "incompatible": {},
            "changed": [],
        }
        for name in sorted(before.keys() & after.keys()):
            left = self.context | before[name]["fields"]
            right = candidate.context | after[name]["fields"]
            reasons = sorted(k for k in CAPTURE_FIELDS if left[k] != right[k])
            if self.inputs != candidate.inputs:
                reasons.append("inputs")
            if reasons:
                differences["incompatible"][name] = reasons
            if any(before[name][k] != after[name][k] for k in ("bytes", "sha256")):
                differences["changed"].append(name)
        return differences

    def investigate(self, names, retained, replay):
        """Look up old bytes only for missing or changed cases. Never run saved commands."""
        pending = set(names)
        findings = {}
        if pending and retained:
            wanted = defaultdict(set)
            for name in pending:
                wanted[self.cases[name]["sha256"]].add(name)
            sizes = {self.cases[name]["bytes"] for name in pending}
            for path, entry in capture_files(retained).items():
                if entry.length in sizes:
                    sha = capture_hash(retained / path, entry)
                    for name in wanted.pop(sha, ()):
                        findings[name] = {"status": "retained", "path": path}
                        pending.remove(name)
                    if not pending:
                        break
        replay_files = capture_files(replay) if pending and replay else {}
        for name in sorted(pending):
            if name in replay_files:
                value = capture_hash(replay / name, replay_files[name])
                matched = value == self.cases[name]["sha256"]
                status = "reproduced" if matched else "unreproduced"
                findings[name] = {"status": status, "sha256": value}
            else:
                findings[name] = {"status": "replay needed"}
        return findings
