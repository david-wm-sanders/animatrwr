"""Read-only target inventory and hard-link accounting."""

import hashlib
import os
import stat
from collections import Counter
from dataclasses import dataclass

from . import require


def linked(s):
    return stat.S_ISLNK(s.st_mode) or (
        getattr(s, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    )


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


def signature(entries):
    h = hashlib.sha256()
    for path, item in sorted(entries.items()):
        h.update(repr((path, item)).encode("utf-8", "surrogatepass"))
    return h.hexdigest()
