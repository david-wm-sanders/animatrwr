"""Exercise lossless archival with temporary independent capture sets."""

import json
import stat
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

from cargo_cleanup.experiments.archive import CaptureArchive, check_names
from cargo_cleanup.experiments.captures import CaptureManifest


class ArchiveTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.target = self.root / "target"
        self.path = self.root / "result.zip"
        self.out = self.root / "restored"
        self.sources = []
        self.manifests = []
        for backend in ("Vulkan", "Dx12"):
            folder = self.target / backend
            (folder / "frames").mkdir(parents=True)
            for n in ("one", "two"):
                (folder / f"frames/{n}.rgba").write_bytes(b"rgba" * 1024)
            (folder / "timings.csv").write_text("keep")
            context = {"backend": backend, "cases": {"frames/*": {"samples": 4}}}
            manifest = self.root / f"{backend}.json"
            manifest.with_suffix(".context.json").write_text(json.dumps(context))
            data = CaptureManifest.record(folder, context)
            manifest.write_text(json.dumps(data.report()))
            self.sources.append(folder)
            self.manifests.append(manifest)

    def archive(self):
        return CaptureArchive(self.path, self.manifests, self.target)

    def test_round_trip_preserves_every_name_and_metadata(self):
        task = self.archive()
        task.create(self.sources)
        task.verify()
        task.restore(self.out)
        with zipfile.ZipFile(self.path) as archive:
            self.assertEqual(len(archive.namelist()), 8)
            for item in archive.infolist():
                self.assertEqual(item.compress_type, zipfile.ZIP_DEFLATED)
                source = (
                    self.root if item.filename.endswith(".json") else self.target
                ) / item.filename
                self.assertEqual(
                    (self.out / item.filename).read_bytes(), source.read_bytes()
                )
        self.assertFalse((self.out / "Vulkan/timings.csv").exists())
        self.assertTrue((self.sources[0] / "timings.csv").exists())
        with self.assertRaises(ValueError):
            task.restore(self.out)
        before = self.path.read_bytes()
        with self.assertRaises(ValueError):
            task.create(self.sources)
        self.assertEqual(self.path.read_bytes(), before)

    def test_manifest_alone_and_missing_approval(self):
        for file in self.manifests:
            file.with_suffix(".context.json").unlink()
        self.archive().create(self.sources)
        self.archive().verify()
        self.manifests.pop()
        with self.assertRaisesRegex(ValueError, "Unexpected member"):
            self.archive().restore(self.out)
        self.assertFalse(self.out.exists())

    def test_changed_context_or_manifest_stops_restore(self):
        self.archive().create(self.sources)
        file = self.manifests[0]
        context = file.with_suffix(".context.json")
        original = context.read_bytes()
        context.write_bytes(original.replace(b"4", b"8"))
        with self.assertRaisesRegex(ValueError, "Context differs"):
            self.archive()
        context.write_bytes(original)
        file.write_bytes(file.read_bytes() + b" ")
        with self.assertRaisesRegex(ValueError, "Size mismatch"):
            self.archive().restore(self.out)
        self.assertFalse(self.out.exists())

    def test_changed_source_or_extra_capture_blocks_publication(self):
        source = self.sources[0] / "frames/one.rgba"
        source.write_bytes(b"oops" * 1024)
        with self.assertRaisesRegex(ValueError, "SHA-256 mismatch"):
            self.archive().create(self.sources)
        self.assertFalse(self.path.exists())
        (self.sources[0] / "extra.png").write_bytes(b"extra")
        with self.assertRaisesRegex(ValueError, "inventory differs"):
            self.archive().create(self.sources)
        self.assertFalse(self.path.exists())
        self.assertEqual(source.read_bytes(), b"oops" * 1024)

    def test_source_drift_during_verification_stops_publication(self):
        task = self.archive()
        original = task._check

        def drift(path, folder):
            original(path, folder)
            (self.sources[1] / "frames/two.rgba").write_bytes(b"changed")

        with (
            patch.object(task, "_check", side_effect=drift),
            self.assertRaisesRegex(ValueError, "Source changed"),
        ):
            task.create(self.sources)
        self.assertFalse(self.path.exists())

    def test_publication_race_preserves_other_archive_and_cleans_staging(self):
        task = self.archive()
        before = set(self.root.iterdir())
        original = task._check

        def publish_first(path, folder):
            original(path, folder)
            self.path.write_bytes(b"independent evidence")

        with (
            patch.object(task, "_check", side_effect=publish_first),
            self.assertRaises(FileExistsError),
        ):
            task.create(self.sources)
        self.assertEqual(self.path.read_bytes(), b"independent evidence")
        self.assertEqual(set(self.root.iterdir()), before | {self.path})

    def test_outputs_must_be_fresh_and_outside_target_and_sources(self):
        with self.assertRaisesRegex(ValueError, "inside source"):
            self.archive().create([self.root, self.sources[1]])
        self.archive().create(self.sources)
        with self.assertRaisesRegex(ValueError, "outside target"):
            self.archive().restore(self.target / "check")
        with self.assertRaisesRegex(ValueError, "fresh path"):
            self.archive().restore(self.sources[0])
        for path in self.manifests:
            path.rename(self.target / path.name)
        paths = [self.target / path.name for path in self.manifests]
        with self.assertRaisesRegex(ValueError, "outside target"):
            CaptureArchive(self.target / "out.zip", paths, self.target).create(
                self.sources
            )

    def test_manifest_cannot_authorise_unsafe_names(self):
        for name in (
            "../file",
            "/abs",
            "C:/file",
            "file:stream",
            "a\\b",
            "a//b",
            "./file",
            "device./x",
            "nul.txt",
            "COM1.png",
            "bad\0name",
        ):
            with self.subTest(name=name), self.assertRaises(ValueError):
                check_names({name})
        for names in ({"a/b", "A/c"}, {"a/b", "a"}, {"a/B", "a/b"}):
            with self.subTest(names=names), self.assertRaises(ValueError):
                check_names(names)

    def test_unapproved_duplicate_and_unsafe_members_fail_before_streaming(self):
        for name in (
            "../escaped",
            "/absolute",
            "C:/abs",
            "VULKAN/frames/one.rgba",
            "extra.json",
            "Vulkan.json",
        ):
            with self.subTest(name=name):
                self.archive().create(self.sources)
                with zipfile.ZipFile(self.path, "a") as z:
                    if name == "Vulkan.json":
                        with self.assertWarns(UserWarning):
                            z.writestr(name, b"{}")
                    else:
                        z.writestr(name, b"bad")
                with (
                    patch.object(zipfile.ZipFile, "open", side_effect=AssertionError),
                    self.assertRaisesRegex(ValueError, "Unexpected|Duplicate"),
                ):
                    self.archive().restore(self.out)
                self.assertFalse(self.out.exists())
                self.assertFalse((self.root / "escaped").exists())
                self.path.unlink()

    def test_reject_link_missing_member_expansion_and_corruption(self):
        task = self.archive()
        item = "Vulkan/frames/one.rgba"
        for issue, message in (
            ("link", "Unsupported"),
            ("missing", "Missing"),
            ("size", "Size mismatch"),
            ("crc", "Invalid ZIP"),
            ("hash", "SHA-256 mismatch"),
        ):
            with self.subTest(issue=issue):
                with zipfile.ZipFile(self.path, "w") as z:
                    for name in task.expected:
                        info = zipfile.ZipInfo(name)
                        data = (
                            (self.root if name.endswith(".json") else self.target)
                            / name
                        ).read_bytes()
                        if name == item:
                            if issue == "missing":
                                continue
                            if issue == "link":
                                info.external_attr = (stat.S_IFLNK | 0o777) << 16
                            if issue == "size":
                                info.compress_type = zipfile.ZIP_DEFLATED
                                data = bytes(1024 * 1024)
                            if issue == "hash":
                                data = bytes(len(data))
                        z.writestr(info, data)
                if issue == "crc":
                    self.path.write_bytes(
                        self.path.read_bytes().replace(b"rgba" * 1024, bytes(4096), 1)
                    )
                with self.assertRaisesRegex(ValueError, message):
                    task.restore(self.out)
                self.assertFalse(self.out.exists())
                self.assertTrue((self.target / item).exists())
