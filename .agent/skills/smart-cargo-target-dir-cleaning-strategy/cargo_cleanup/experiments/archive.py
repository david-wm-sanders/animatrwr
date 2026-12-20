"""Preserve independently named runs using trusted manifests outside the ZIP."""

import hashlib
import os
import re
import stat
import tempfile
import unicodedata
import zipfile
import zlib
from pathlib import Path

from .. import require
from ..filesystem import Entry, scan
from .captures import (
    CaptureManifest,
    capture_files,
    capture_hash,
    capture_json,
    capture_settings,
    case_fields,
)


def regular_file(path):
    entry = Entry.read(path)
    require(
        path.resolve(strict=True) == path.absolute() and stat.S_ISREG(entry.mode),
        f"Expected a regular file without links: {path}",
    )
    return entry


def fresh_path(path, target):
    path = path.absolute()
    require(
        path.parent.resolve(strict=True) == path.parent
        and not path.is_relative_to(target)
        and not os.path.lexists(path),
        f"Choose a fresh path outside target without links: {path}",
    )
    return path


def check_names(names):
    """Validate every path component, including implicit parent directories."""
    seen = {}
    for name in names:
        parent = ""
        for part in name.split("/"):
            require(
                part
                and not part.endswith((".", " "))
                and not re.search(r'[\\:*?"<>|\x00-\x1f]', part)
                and not re.fullmatch(
                    r"(?i:con|prn|aux|nul|com[1-9¹²³]|lpt[1-9¹²³])",
                    part.split(".")[0].rstrip(),
                ),
                f"Unsafe archive path: {name!r}",
            )
            current = parent + part
            key = unicodedata.normalize("NFC", current).casefold()
            require(
                seen.setdefault(key, current) == current, f"Case collision: {current}"
            )
            require(
                current == name or current not in names,
                f"File used as directory: {current}",
            )
            parent = current + "/"


def validate_zip(archive, expected):
    """Only approved relative names and exact sizes may reach the streaming reader."""
    seen = set()
    for info in archive.infolist():
        name = info.filename
        require(
            name == info.orig_filename and name in expected,
            f"Unexpected member: {name!r}",
        )
        require(name not in seen, f"Duplicate member: {name}")
        seen.add(name)
        unsafe_attributes = (
            stat.FILE_ATTRIBUTE_REPARSE_POINT | stat.FILE_ATTRIBUTE_DIRECTORY
        )
        require(
            stat.S_IFMT(info.external_attr >> 16) in (0, stat.S_IFREG)
            and not info.external_attr & unsafe_attributes
            and not info.flag_bits & 1
            and info.compress_type in (zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED),
            f"Unsupported member: {name}",
        )
        require(info.file_size == expected[name][0], f"Size mismatch: {name}")
    require(seen == expected.keys(), "Missing archive members")


def stream_member(archive, name, expected, output=None):
    length, sha = expected
    digest = hashlib.sha256()
    with archive.open(name) as source:
        while chunk := source.read(min(length + 1, 1024 * 1024)):
            length -= len(chunk)
            require(length >= 0, f"Excess data: {name}")
            digest.update(chunk)
            if output is not None:
                output.write(chunk)
    require(length == 0 and digest.hexdigest() == sha, f"SHA-256 mismatch: {name}")


class CaptureArchive:
    """The external manifest list determines every allowed member and byte count."""

    def __init__(self, path, manifests, target):
        self.path = path.absolute()
        self.target = target.absolute()
        self.runs = {}
        self.metadata = {}
        self.expected = {}
        require(self.path.suffix.lower() == ".zip", "Expected a .zip archive")
        for file in manifests:
            file = file.absolute()
            require(
                file.parent == self.path.parent and file.suffix == ".json",
                "Keep approved JSON manifests alongside the archive",
            )
            require(file.stem not in self.runs, f"Repeated manifest: {file}")
            self.add_metadata(file)
            manifest = CaptureManifest.load(file)
            context = file.with_suffix(".context.json")
            if os.path.lexists(context):
                self.add_metadata(context)
                settings, overrides = capture_settings(capture_json(context))
                require(
                    settings == manifest.context
                    and all(
                        case_fields(name, overrides) == case["fields"]
                        for name, case in manifest.cases.items()
                    ),
                    f"Context differs from manifest: {context}",
                )
            self.runs[file.stem] = manifest
            for name, case in manifest.cases.items():
                self.expected[f"{file.stem}/{name}"] = case["bytes"], case["sha256"]
        require(self.runs, "Supply at least one approved manifest")
        check_names(self.expected)

    def add_metadata(self, path):
        entry = regular_file(path)
        require(path.name not in self.expected, f"Duplicate metadata: {path}")
        self.metadata[path.name] = path
        self.expected[path.name] = entry.length, capture_hash(path, entry)

    def verify(self):
        self._check(self.path)

    def _check(self, path, folder=None):
        entry = regular_file(path)
        try:
            with zipfile.ZipFile(path) as archive:
                validate_zip(archive, self.expected)
                for name, expected in self.expected.items():
                    if folder is None:
                        stream_member(archive, name, expected)
                    else:
                        output = folder / name
                        output.parent.mkdir(parents=True, exist_ok=True)
                        with output.open("xb") as dest:
                            stream_member(archive, name, expected, dest)
        except (zipfile.BadZipFile, EOFError, NotImplementedError, zlib.error) as exc:
            raise ValueError(f"Invalid ZIP: {exc}") from exc
        require(regular_file(path) == entry, f"Archive changed: {path}")
        if folder is not None:
            entries, skipped = scan(folder)
            actual = {
                name: (item.length, capture_hash(folder / name, item))
                for name, item in entries.items()
                if stat.S_ISREG(item.mode)
            }
            require(
                not skipped and actual == self.expected, "Restored inventory differs"
            )
        for name, meta in self.metadata.items():
            require(
                capture_hash(meta, regular_file(meta)) == self.expected[name][1],
                f"Metadata changed: {name}",
            )

    def restore(self, destination):
        destination = fresh_path(destination, self.target)
        with tempfile.TemporaryDirectory(dir=destination.parent) as temp:
            staging = Path(temp) / "restored"
            staging.mkdir()
            self._check(self.path, staging)
            staging.rename(fresh_path(destination, self.target))

    def create(self, folders):
        fresh_path(self.path, self.target)
        sources = dict(self.metadata)
        inventories = {}
        for label, folder in zip(self.runs, folders, strict=True):
            require(
                not self.path.is_relative_to(folder.resolve()),
                f"Archive inside source: {folder}",
            )
            entries = capture_files(folder)
            inventories[folder] = entries
            require(
                entries.keys() == self.runs[label].cases.keys(),
                f"Capture inventory differs: {label}",
            )
            for name, entry in entries.items():
                member = f"{label}/{name}"
                require(
                    entry.length == self.expected[member][0], f"Size mismatch: {member}"
                )
                sources[member] = folder / name
        with tempfile.TemporaryDirectory(dir=self.path.parent) as temp:
            pending = Path(temp) / "pending.zip"
            with zipfile.ZipFile(
                pending,
                "x",
                zipfile.ZIP_DEFLATED,
                compresslevel=6,
                strict_timestamps=False,
            ) as archive:
                for name, source in sources.items():
                    regular_file(source)
                    archive.write(source, name)
            restored = Path(temp) / "check"
            restored.mkdir()
            self._check(pending, restored)
            for folder, entries in inventories.items():
                require(capture_files(folder) == entries, f"Source changed: {folder}")
            # A same-volume hard link publishes atomically and refuses an existing file.
            os.link(pending, self.path)
