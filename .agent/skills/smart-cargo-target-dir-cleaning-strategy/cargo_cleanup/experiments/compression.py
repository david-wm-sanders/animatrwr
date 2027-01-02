"""Preview and verify transparent compression of named raw capture files."""

import ctypes
import json
import os
import stat
import subprocess
from collections import Counter
from pathlib import Path

from .. import require
from ..filesystem import Entry
from ..reporting import size
from . import RESERVED, SOURCE_DIRS
from .captures import RAW_CAPTURES, capture_files, capture_hash

EXCLUDED = RESERVED | SOURCE_DIRS | {"build", "deps", "examples", "incremental"}


def experiment_path(target, path):
    parts = path.relative_to(target).parts
    return bool(parts) and all(
        p.casefold() not in EXCLUDED and not p.casefold().startswith((".", "flycheck"))
        for p in parts
    )


def compressed(path):
    return bool(path.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_COMPRESSED)


def storage_bytes(path):
    """Get the byte count Windows reports, including sizes above 4 GiB."""
    high = ctypes.c_uint32()
    kernel = ctypes.windll.kernel32
    kernel.SetLastError(0)
    low = kernel.GetCompressedFileSizeW(str(path), ctypes.byref(high)) & 0xFFFFFFFF
    if low == 0xFFFFFFFF and (error := kernel.GetLastError()):
        raise ctypes.WinError(error)
    return (high.value << 32) | low


def select(target, folders, inherit):
    selected = {}
    for folder in folders:
        root = folder.absolute()
        require(
            experiment_path(target, root)
            and root.resolve(strict=True) == root
            and root.is_dir(),
            f"Choose an ordinary experiment directory under target: {root}",
        )
        if inherit:
            require(not any(root.iterdir()), f"Expected an empty directory: {root}")
            if not compressed(root):
                selected[root] = Entry.read(root)
            continue
        for name, entry in capture_files(root).items():
            path = root / name
            if path.suffix.lower() not in RAW_CAPTURES or not experiment_path(
                target, path
            ):
                continue
            if not compressed(path):
                require(entry.links == 1, f"Refusing shared capture: {path}")
                selected[path] = entry
    return selected


def apply_batch(target, batch, selected, inherit, audit):
    # Journal the hashes before invoking compact. A failed batch can be partial.
    rows = {}
    for path in batch:
        entry = selected[path]
        require(
            path.resolve(strict=True) == path and Entry.read(path) == entry,
            f"Selection changed: {path}",
        )
        row = {"path": path.relative_to(target).as_posix()}
        if inherit:
            require(not any(path.iterdir()), f"Directory no longer empty: {path}")
        else:
            row.update(
                logical=entry.length,
                before=storage_bytes(path),
                sha256=capture_hash(path, entry),
            )
        rows[path] = row
        print(json.dumps({"status": "pending", **row}), file=audit)
    audit.flush()
    # No wildcard or recursive switches. Only the named files or empty folders.
    exe = Path(os.environ["SystemRoot"]) / "System32/compact.exe"
    result = subprocess.run([exe, "/C", "/A", "/Q", *batch], stdout=subprocess.DEVNULL)
    saved = 0
    for path, row in rows.items():
        require(compressed(path), f"NTFS compression failed: {path}")
        if inherit:
            require(
                Entry.read(path).identity == selected[path].identity,
                f"Directory replaced: {path}",
            )
        else:
            require(
                capture_hash(path, selected[path]) == row["sha256"],
                f"SHA-256 mismatch: {path}",
            )
            row["after"] = storage_bytes(path)
            saved += row["before"] - row["after"]
        print(json.dumps({"status": "verified", **row}), file=audit)
    audit.flush()
    result.check_returncode()
    return saved


def compress_captures(args, workspace):
    require(os.name == "nt", "Transparent compression requires Windows and NTFS")
    require(args.apply == bool(args.save), "Use --apply and --save together")
    target = workspace.target
    selected = select(target, args.folders, args.inherit)
    counts, lengths = Counter(), Counter()
    for path, entry in selected.items():
        key = "inherit" if args.inherit else path.suffix.lower()
        counts[key] += 1
        lengths[key] += entry.length
    for key, total in lengths.most_common():
        print(f"{key:12s} {counts[key]:6,d}  {size(total):>12s}")
    print(
        f"Selected {len(selected):,} entries ({size(sum(lengths.values()))} logical)."
    )
    if not args.apply or not selected:
        return
    report = args.save.resolve()
    require(not report.is_relative_to(target), "Keep the audit outside target")
    saved = 0
    with report.open("x", encoding="utf-8") as audit:
        paths = list(selected)
        # Bound the command line even when the workspace path is long.
        batch_size = max(1, min(64, 14000 // (max(len(str(p)) for p in paths) + 3)))
        for start in range(0, len(paths), batch_size):
            batch = paths[start : start + batch_size]
            saved += apply_batch(target, batch, selected, args.inherit, audit)
            done = start + len(batch)
            if done % (10 * batch_size) == 0 or done == len(paths):
                print(
                    f"Verified {done:,}/{len(paths):,}, saved {size(saved)}", flush=True
                )
    print("Saved audit", report)
