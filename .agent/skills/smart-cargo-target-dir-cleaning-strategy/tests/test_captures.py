"""Capture comparison and reviewed cleanup use disposable directories only."""

import hashlib
import io
import json
import os
import shutil
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import patch

from cargo_cleanup import filesystem, workspace
from cargo_cleanup.cli import main
from cargo_cleanup.experiments import captures
from cargo_cleanup.experiments.duplicates import CaptureJournal
from cargo_cleanup.review import Probe, apply_selection


class CaptureTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="capture fixture ")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.target = self.root / "target"
        self.old = self.target / "old"
        self.new = self.target / "new"
        self.baseline = self.root / "approved.json"
        self.context = self.root / "settings.json"
        self.source = self.root / "asset.xml"
        self.source.write_bytes(b"source")
        self.options = ["--context", self.context, "--input", f"model={self.source}"]
        self.ctx = {
            "scene": "cowboy",
            "revision": "abc",
            "samples": 4,
            "cases": {"vulkan/*": {"backend": "Vulkan"}, "dx12/*": {"backend": "DX12"}},
        }
        self.context.write_text(json.dumps(self.ctx), encoding="utf-8")
        for folder in (self.old, self.new):
            for backend in ("vulkan", "dx12"):
                (folder / backend).mkdir(parents=True)
                for i in range(2):
                    (folder / backend / f"{i}.rgba").write_bytes(bytes([i]) * 4)
            (folder / "results.csv").write_text("timing", encoding="utf-8")
        self.record = [
            "record-captures",
            self.old,
            "--save",
            self.baseline,
            *self.options,
        ]
        self.compare = ["compare-captures", self.baseline, self.new, *self.options]
        self.cli(*self.record)

    def cli(self, *args, status=0):
        with (
            patch.object(sys, "argv", ["cargo_target.py", *map(str, args)]),
            patch.object(
                workspace.Workspace,
                "discover",
                return_value=workspace.Workspace(self.target, {}, {}),
            ),
            redirect_stderr(io.StringIO()) as err,
            redirect_stdout(io.StringIO()) as out,
        ):
            code = 0
            try:
                main()
            except SystemExit as exc:
                code = exc.code
        output = out.getvalue() + err.getvalue()
        self.assertEqual(code, status, output)
        return output

    def test_exact_match_without_historical_files_or_replay(self):
        manifest = captures.CaptureManifest.load(self.baseline)
        self.assertEqual(len(manifest.cases), 4)
        self.assertEqual(
            manifest.inputs["model"], hashlib.sha256(b"source").hexdigest()
        )
        self.assertEqual(manifest.cases["dx12/0.rgba"]["fields"]["backend"], "DX12")
        shutil.rmtree(self.old)
        self.ctx["revision"] = "xyz"
        self.context.write_text(json.dumps(self.ctx), encoding="utf-8")
        (self.new / "results.csv").write_text("different", encoding="utf-8")
        text = self.cli(*self.compare, "--retained", self.old, "--replay", self.old)
        self.assertIn("4/4", text)
        self.assertIn("Provenance differs: revision", text)

    def test_one_changed_frame_and_failed_then_valid_replay(self):
        before = self.baseline.read_bytes()
        name = "vulkan/1.rgba"
        (self.new / name).write_bytes(b"diff")
        replay = self.root / "replay"
        (replay / "vulkan").mkdir(parents=True)
        (replay / name).write_bytes(b"diff")
        report = self.root / "diff.json"
        self.assertIn("replay needed", self.cli(*self.compare, status=2))
        text = self.cli(*self.compare, "--replay", replay, "--save", report, status=2)
        self.assertIn("3/4", text)
        data = json.loads(report.read_text(encoding="utf-8"))
        self.assertEqual(data["differences"]["changed"], [name])
        self.assertEqual(data["evidence"][name]["status"], "unreproduced")
        (replay / name).write_bytes((self.old / name).read_bytes())
        self.assertIn(
            "reproduced", self.cli(*self.compare, "--replay", replay, status=2)
        )
        self.assertEqual(self.baseline.read_bytes(), before)

    def test_reuse_one_renamed_copy_for_two_missing_cases(self):
        retained = self.root / "copies"
        retained.mkdir()
        (retained / "other.rgba").write_bytes(bytes(4))
        for backend in ("vulkan", "dx12"):
            (self.new / backend / "0.rgba").unlink()
        (self.new / "unexpected.bits").write_bytes(b"bits")
        text = self.cli(
            *self.compare,
            "--retained",
            retained,
            "--replay",
            self.root / "unused",
            status=2,
        )
        self.assertIn("missing: 2", text)
        self.assertIn("extra: 1", text)
        self.assertEqual(text.count("other.rgba"), 2)

    def test_same_output_different_inputs_or_settings(self):
        self.source.write_bytes(b"edited")
        self.ctx["samples"] = 2
        self.context.write_text(json.dumps(self.ctx), encoding="utf-8")
        text = self.cli(*self.compare, status=2)
        self.assertIn("incompatible: 4", text)
        self.assertIn("samples, inputs", text)
        self.assertNotIn("replay needed", text)

    def test_changed_backend_is_incompatible_even_when_bytes_match(self):
        self.ctx["cases"]["dx12/*"]["backend"] = "Vulkan"
        self.context.write_text(json.dumps(self.ctx), encoding="utf-8")
        text = self.cli(*self.compare, status=2)
        self.assertIn("Exact bytes: 4/4", text)
        self.assertIn("incompatible: 2", text)
        self.assertIn("dx12/1.rgba backend", text)

    def test_no_supported_results_is_not_a_match(self):
        empty = self.root / "empty"
        empty.mkdir()
        text = self.cli("compare-captures", self.baseline, empty, status=2)
        self.assertIn("missing: 4", text)
        self.assertIn(
            "No supported captures",
            self.cli(
                "record-captures", empty, "--save", self.root / "empty.json", status=1
            ),
        )

    def test_cannot_replace_baseline_or_save_under_target(self):
        before = self.baseline.read_bytes()
        self.cli(*self.record, status=1)
        self.assertEqual(self.baseline.read_bytes(), before)
        self.cli(
            "record-captures", self.new, "--save", self.target / "bad.json", status=1
        )
        self.assertFalse((self.target / "bad.json").exists())

    def test_reject_invalid_empty_and_duplicate_data(self):
        path = self.root / "invalid.json"
        for data, issue in (
            ('{"cases":{"a.ids":1,"a.ids":2}}', "Repeated"),
            ('{"schema":"unknown"}', "Unsupported"),
        ):
            path.write_text(data, encoding="utf-8")
            self.assertIn(issue, self.cli("compare-captures", path, self.new, status=1))
        (self.new / "empty.compute").touch()
        self.assertIn("Empty capture", self.cli(*self.compare, status=1))
        (self.new / "empty.compute").unlink()
        (self.new / "ignored.masks").touch()
        self.assertIn("4/4", self.cli(*self.compare))

    def test_incomplete_scan_stops_before_writing(self):
        with patch.object(captures, "scan", return_value=({}, ["unsafe link"])):
            self.assertIn("Incomplete", self.cli(*self.compare, status=1))

    def test_source_changed_before_hashing(self):
        entry = filesystem.Entry.read(self.source)
        self.source.write_bytes(b"longer source")
        with self.assertRaisesRegex(ValueError, "changed"):
            captures.capture_hash(self.source, entry)


class DuplicateCaptureTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="duplicate fixture ")
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.target = self.root / "target"
        self.study = self.target / "study"
        self.keep = self.study / "approved"
        self.old = self.study / "pilot"
        self.keep.mkdir(parents=True)
        self.old.mkdir()
        self.plan = self.root / ".agent/plans/archive/old.md"
        self.plan.parent.mkdir(parents=True)
        self.plan.write_text("Results under target/study/pilot", encoding="utf-8")
        self.baseline = self.root / "baseline.json"
        self.probe = self.root / "probe.json"
        self.review = self.root / "review.json"
        self.progress = self.root / "review.json.progress.jsonl"
        self.workspace = workspace.Workspace(self.target, {}, {})
        self.options = {"keep": str(self.keep), "baseline": str(self.baseline)}
        for name in ("first.rgba", "second.rgba"):
            (self.keep / name).write_bytes(b"abcd")
            (self.old / name).write_bytes(b"abcd")
        (self.keep / "unique.ids").write_bytes(b"bigger")
        (self.old / "report.csv").write_text("result,pass", encoding="utf-8")
        (self.old / "hero.png").write_bytes(b"approved")
        self.baseline.write_text(
            json.dumps(captures.CaptureManifest.record(self.keep).report()),
            encoding="utf-8",
        )

    def inventory(self):
        return Probe.collect(self.workspace, experiments=True, duplicates=self.options)

    def cli(self, *args, status=0):
        with (
            patch.object(sys, "argv", ["cargo_target.py", *map(str, args)]),
            patch.object(workspace.Workspace, "discover", return_value=self.workspace),
            patch.object(workspace.Workspace, "guard") as guard,
            redirect_stdout(io.StringIO()) as out,
            redirect_stderr(io.StringIO()) as err,
        ):
            code = 0
            try:
                main()
            except SystemExit as exc:
                code = exc.code
        text = out.getvalue() + err.getvalue()
        self.assertEqual(code, status, text)
        if not status and args[0] != "experiments":
            guard.assert_called()
        return text

    def review_args(self):
        self.cli(
            "experiments",
            "--keep",
            self.keep,
            "--baseline",
            self.baseline,
            "--save",
            self.probe,
        )
        rows = captures.capture_json(self.probe)["candidates"]
        selection = []
        for key, row in rows.items():
            self.assertFalse(row["hold"])
            selection.extend(["--select", f"{key}=superseded pilot"])
        text = self.cli(
            "review-experiments", self.probe, *selection, "--save", self.review
        )
        return ["apply-experiments", self.review, "--confirm", text.split()[-1]]

    def test_duplicate_probe_is_read_only(self):
        before, skipped = filesystem.scan(self.root)
        self.assertFalse(skipped)
        rows = self.inventory().report["candidates"]
        (candidate,) = rows.values()
        self.assertEqual(len(candidate["copies"]), 2)
        self.assertFalse(candidate["hold"])
        self.assertEqual(filesystem.scan(self.root), (before, []))

    def test_manifest_proves_renamed_and_same_path_survivors(self):
        (self.old / "first.rgba").rename(self.old / "renamed.rgba")
        args = self.review_args()
        rows = captures.capture_json(self.review)["probe"]["candidates"]
        copies = next(iter(rows.values()))["copies"]
        self.assertEqual(
            copies["study/pilot/second.rgba"]["retained"], "study/approved/second.rgba"
        )
        self.assertEqual(
            copies["study/pilot/renamed.rgba"]["retained"], "study/approved/first.rgba"
        )
        self.cli(*args[:-1], "wrong", status=1)
        self.assertFalse(self.progress.exists())
        self.cli(*args)
        self.assertEqual(
            {p.name for p in self.old.iterdir()}, {"report.csv", "hero.png"}
        )
        self.assertEqual(len(list(self.keep.iterdir())), 3)
        events = [json.loads(line) for line in self.progress.read_text().splitlines()]
        self.assertEqual({e["removed"] for e in events if "removed" in e}, set(copies))
        self.assertTrue(events[-1]["verified"])

    def test_portable_plan_paths_and_capture_keys(self):
        # Reports must identify the same protected file for either spelling
        # of a plan link, independently of the filesystem hosting the test.
        for link in ("target/study/pilot/first.rgba", r"target\study\pilot\first.rgba"):
            with self.subTest(link=link):
                self.plan.write_text(link, encoding="utf-8")
                row = next(iter(self.inventory().report["candidates"].values()))
                self.assertEqual(row["hold"], "referenced file")
                self.assertIn("study/pilot/first.rgba", row["paths"])
        self.plan.write_text("target/study/pilot", encoding="utf-8")
        self.cli(
            "experiments",
            "--keep",
            self.keep.as_posix(),
            "--baseline",
            self.baseline.as_posix(),
            "--save",
            self.probe,
        )
        row = next(iter(captures.capture_json(self.probe)["candidates"].values()))
        self.assertEqual(
            row["copies"]["study/pilot/first.rgba"]["retained"],
            "study/approved/first.rgba",
        )

    def test_hold_active_unknown_referenced_and_source_groups(self):
        active = self.root / ".agent/plans/current.md"
        active.write_text("target/study/pilot", encoding="utf-8")
        for folder in ("extra", "trial", "scratch", "reference", "old/src"):
            dst = self.study / folder
            dst.mkdir(parents=True)
            (dst / "same.bits").write_bytes(b"abcd")
        self.plan.write_text(
            "target/study/pilot target/study/trial/same.bits target/study/reference target/study/old"
        )
        holds = {
            v["path"]: v["hold"] for v in self.inventory().report["candidates"].values()
        }
        self.assertEqual(holds["study/pilot"], "mixed plans")
        self.assertEqual(holds["study/extra"], "unknown plans")
        self.assertEqual(holds["study/reference"], "reference output")
        self.assertEqual(holds["study/trial"], "referenced file")
        self.assertEqual(holds["study/old/src"], "source or build tree")
        self.assertTrue(all(holds.values()))

    def test_unmatched_and_referenced_cases_block_selection(self):
        def hold():
            return next(iter(self.inventory().report["candidates"].values()))["hold"]

        (self.old / "first.rgba").write_bytes(b"xxxx")
        self.assertEqual(hold(), "unique capture")
        (self.old / "first.rgba").write_bytes(b"x")
        self.assertEqual(hold(), "unmatched size")
        (self.old / "first.rgba").write_bytes(b"abcd")
        (self.old / "index.html").write_text('<a href="first%2Ergba">')
        self.assertEqual(hold(), "report dependency")

    def test_detect_metadata_preserving_changes_to_either_side_or_report(self):
        args = self.review_args()
        for p in (
            self.old / "first.rgba",
            self.keep / "unique.ids",
            self.old / "report.csv",
            self.plan,
        ):
            with self.subTest(path=p):
                content, ns = p.read_bytes(), p.stat().st_mtime_ns
                p.write_bytes(b"x" * len(content))
                os.utime(p, ns=(ns, ns))
                self.cli(*args, status=1)
                self.assertFalse(self.progress.exists())
                p.write_bytes(content)
                os.utime(p, ns=(ns, ns))
        self.assertTrue((self.old / "second.rgba").exists())

    def test_shared_links_across_selected_groups(self):
        trial = self.study / "trial"
        trial.mkdir()
        self.plan.write_text("target/study/pilot target/study/trial")
        os.link(self.old / "first.rgba", trial / "shared.rgba")
        probe = self.inventory()
        paths = [p for items in probe.members.values() for p in items]
        self.assertEqual(filesystem.measure(probe.entries, paths), (12, 8, 8))
        self.cli(*self.review_args())
        self.assertFalse((trial / "shared.rgba").exists())
        self.assertEqual((self.keep / "first.rgba").read_bytes(), b"abcd")

    def test_link_to_retained_copy_has_no_last_link_saving(self):
        self.old.joinpath("first.rgba").unlink()
        os.link(self.keep / "first.rgba", self.old / "first.rgba")
        row = next(iter(self.inventory().report["candidates"].values()))
        self.assertEqual(row["sizes"], (8, 8, 4))
        self.cli(*self.review_args())
        self.assertEqual((self.keep / "first.rgba").read_bytes(), b"abcd")

    def test_busy_workspace_after_revalidation_prevents_journal_and_removal(self):
        token = self.review_args()[-1]
        before, skipped = filesystem.scan(self.root)
        self.assertFalse(skipped)
        with (
            patch.object(
                workspace.Workspace, "guard", side_effect=[None, ValueError("busy")]
            ),
            redirect_stdout(io.StringIO()),
            self.assertRaisesRegex(ValueError, "busy"),
        ):
            apply_selection(self.workspace, self.review, token, experiments=True)
        self.assertFalse(self.progress.exists())
        self.assertEqual(filesystem.scan(self.root), (before, []))

    def test_selected_survivor_changed_during_apply(self):
        args = self.review_args()
        original = CaptureJournal.before

        def change(audit, name):
            (self.target / audit.copies[name]["retained"]).write_bytes(b"gone")
            original(audit, name)

        with patch.object(CaptureJournal, "before", change):
            self.assertIn("changed", self.cli(*args, status=1))
        self.assertEqual(len(list(self.old.glob("*.rgba"))), 2)

    def test_interruption_leaves_progress_and_invalidates_review(self):
        args = self.review_args()
        original = CaptureJournal.before

        def interrupt(audit, name):
            if any(not (self.old / f).exists() for f in ("first.rgba", "second.rgba")):
                raise OSError("interrupted")
            original(audit, name)

        with patch.object(CaptureJournal, "before", interrupt):
            self.assertIn("interrupted", self.cli(*args, status=1))
        events = [json.loads(line) for line in self.progress.read_text().splitlines()]
        self.assertEqual(len(events), 2)
        self.assertEqual(events[0], {"review": args[-1], "selected": 2})
        self.assertEqual(set(events[1]), {"removed"})
        self.assertFalse((self.target / events[1]["removed"]).exists())
        self.assertIn("Inventory changed", self.cli(*args, status=1))
        self.assertEqual(len(list(self.old.glob("*.rgba"))), 1)
