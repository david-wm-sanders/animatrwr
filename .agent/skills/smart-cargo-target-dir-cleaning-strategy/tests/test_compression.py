"""Exercise compression only on disposable files."""

import hashlib
import io
import json
import os
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from cargo_cleanup.experiments import compression
from cargo_cleanup.experiments.captures import RAW_CAPTURES


class CompressionTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name).resolve()
        self.target = root / "target"
        self.folder = self.target / "experiment with spaces"
        self.folder.mkdir(parents=True)
        self.audit = root / "compression.jsonl"

    def test_only_raw_experiment_files(self):
        paths = {self.folder / ("frame" + ext) for ext in RAW_CAPTURES}
        for path in paths | {
            self.folder / "skip.png",
            self.folder / "viewer.exe",
            self.folder / "debug" / "ignore.bits",
        }:
            path.parent.mkdir(exist_ok=True)
            path.write_bytes(b"raw")
        with patch.object(compression, "compressed", return_value=False):
            found = compression.select(self.target, [self.folder, self.folder], False)
            self.assertEqual(set(found), paths)
            os.link(next(iter(paths)), self.folder / "alias")
            with self.assertRaisesRegex(ValueError, "shared capture"):
                compression.select(self.target, [self.folder], False)

    def test_inheritance_requires_empty_experiment_folder(self):
        (self.folder / "file").touch()
        for path in [
            self.target,
            self.target / "release",
            self.folder,
            self.audit.parent,
        ]:
            with self.subTest(path=path), self.assertRaises(ValueError):
                compression.select(self.target, [path], True)

    def test_failed_hash_check_leaves_pending_record(self):
        frame = self.folder / "frame.rgba"
        frame.write_bytes(b"data")
        selected = {frame: compression.Entry.read(frame)}
        audit = io.StringIO()
        with (
            patch.dict(os.environ, {"SystemRoot": str(self.target)}),
            patch.object(compression.subprocess, "run"),
            patch.object(compression, "compressed", return_value=True),
            patch.object(compression, "storage_bytes", return_value=4),
            patch.object(
                compression, "capture_hash", side_effect=["before", "changed"]
            ),
            self.assertRaisesRegex(ValueError, "SHA-256 mismatch"),
        ):
            compression.apply_batch(self.target, [frame], selected, False, audit)
        self.assertEqual(json.loads(audit.getvalue())["status"], "pending")

    @unittest.skipUnless(os.name == "nt", "requires Windows NTFS")
    def test_live_round_trip_and_inheritance(self):
        args = SimpleNamespace(
            folders=[self.folder], inherit=False, apply=False, save=None
        )
        workspace = SimpleNamespace(target=self.target)
        frame = self.folder / "frame.bits"
        data = bytes(256 * 1024)
        frame.write_bytes(data)
        if compression.compressed(frame):
            self.skipTest("Temp directory already compressed")
        compression.compress_captures(args, workspace)
        self.assertFalse(compression.compressed(frame))
        args.apply, args.save = True, self.audit
        compression.compress_captures(args, workspace)
        pending, verified = map(json.loads, self.audit.read_text().splitlines())
        self.assertEqual(pending["status"], "pending")
        self.assertEqual(verified["status"], "verified")
        self.assertEqual(verified["sha256"], hashlib.sha256(data).hexdigest())
        self.assertLess(verified["after"], verified["before"])
        self.assertEqual(frame.read_bytes(), data)
        self.assertEqual(compression.select(self.target, args.folders, False), {})

        folder = self.folder / "captures"
        folder.mkdir()
        args.folders, args.inherit, args.save = (
            [folder],
            True,
            self.audit.with_suffix(".log"),
        )
        compression.compress_captures(args, workspace)
        child = folder / "next" / "image.rgba"
        child.parent.mkdir()
        child.write_bytes(data)
        self.assertTrue(compression.compressed(child))
        self.assertEqual(child.read_bytes(), data)
