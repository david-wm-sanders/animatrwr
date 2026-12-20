"""Check plan references and experiment inventories."""

import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from cargo_cleanup import filesystem
from cargo_cleanup.experiments import plans
from cargo_cleanup.experiments.inventory import experiment_inventory


class ExperimentTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.target = self.root / "target"
        self.plans = self.root / ".agent/plans"
        (self.plans / "archive").mkdir(parents=True)

    def inventory(self, *paths):
        for name in paths:
            path = self.target / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.touch()
        entries, skipped = filesystem.scan(self.target)
        self.assertFalse(skipped)
        report, _ = experiment_inventory(self.target, entries)
        return report

    @unittest.skipUnless(shutil.which("rg"), "ripgrep not installed")
    def test_ripgrep_and_python_produce_identical_reports(self):
        (self.root / ".ignore").write_text(".agent/\n")
        (self.plans / "archive/a plan.md").write_bytes(
            b"\xef\xbb\xbf# Results\r\n<!-- EXPERIMENT: lab/run -->\r\n[shot](../target/lab/run/0001.png)"
        )
        (self.plans / "current.md").write_text(r"TARGET\LAB\other\*.log")
        (self.plans / "notes.md").write_text("No references")
        (self.plans / "archive/mixed.md").write_text("target/lab/mixed/")
        (self.plans / "active.md").write_text("target/lab/mixed/")
        with patch.object(plans.shutil, "which", return_value=None):
            expected = self.inventory(
                "lab/run/0001.png",
                "lab/run/0002.png",
                "lab/other/app.exe",
                "lab/mixed/app.exe",
                "lab/unknown/app.exe",
            )
        with patch.object(plans.subprocess, "run", wraps=subprocess.run) as search:
            with patch.object(plans.sys, "stderr") as errors:
                actual = self.inventory()
            search.assert_called_once()
            errors.write.assert_not_called()
        self.assertEqual(actual, expected)
        self.assertEqual(
            actual["runs"]["lab/run"]["archived"],
            [".agent/plans/archive/a plan.md:2", ".agent/plans/archive/a plan.md:3"],
        )
        self.assertEqual(
            {run: row["status"] for run, row in actual["runs"].items()},
            {
                "lab/run": "archived",
                "lab/other": "active",
                "lab/mixed": "mixed",
                "lab/unknown": "unknown",
            },
        )

    def test_incomplete_search_falls_back_to_all_plans(self):
        (self.plans / "archive/old.md").write_text("target/lab/run/")
        (self.plans / "current.md").write_text("target/lab/run/")
        for failure in (
            subprocess.CompletedProcess(["rg"], 2, b"partial", b"error"),
            subprocess.CompletedProcess(["rg"], 0, b'{"type":"begin"}', b""),
        ):
            with (
                self.subTest(status=failure.returncode),
                patch.object(plans.shutil, "which", return_value="rg"),
                patch.object(plans.subprocess, "run", return_value=failure),
                patch.object(plans.sys, "stderr"),
            ):
                report = self.inventory("lab/run/app.exe")
                self.assertEqual(report["runs"]["lab/run"]["status"], "mixed")
                self.assertEqual(
                    next(iter(report["candidates"].values()))["hold"], "mixed plans"
                )

    def test_active_overlap_and_unknown_folders(self):
        (self.plans / "archive/old.md").write_text(
            "[old](../../../target/lab/ab/)\n" + r"target\lab\abc"
        )
        (self.plans / "current.md").write_text("target/lab/abc/keep.log\n")
        report = self.inventory(
            "lab/ab/model.exe",
            "lab/abc/model.exe",
            "lab/other/b.exe",
            "debug/foo/b.exe",
            "release/test.exe",
            "lab/no-plan.exe",
        )
        self.assertEqual(
            {k: r["status"] for k, r in report["runs"].items()},
            {
                "lab/ab": "archived",
                "lab/abc": "mixed",
                "lab/other": "unknown",
                "lab": "unknown",
            },
        )
        self.assertEqual(
            [r["run"] for r in report["candidates"].values() if not r["hold"]],
            ["lab/ab"],
        )
        (self.plans / "current.md").write_text("target/lab/")
        self.assertTrue(
            all(row["hold"] for row in self.inventory()["candidates"].values())
        )

    def test_protect_referenced_files_and_separate_frames(self):
        plan = self.plans / "archive/old.md"
        plan.write_text(
            "[image](../../target/lab/run/0001.png)\n" + r"target\lab\run\probe.exe"
        )
        report = self.inventory(
            "lab/run/probe.exe",
            "lab/run/0001.png",
            "lab/run/0002.png",
            "lab/run/hero.png",
            "lab/run/final.webp",
            "lab/run/src/tool.exe",
            "lab/run/crates/demo/0001.png",
            "lab/run/original.rs",
            "lab/run/keep.log",
            "lab/run/metrics.csv",
            "lab/run/notes.md",
        )
        rows = report["candidates"]
        self.assertEqual({r["hold"] for r in rows.values()}, {"referenced file"})
        self.assertEqual(sum(r["files"] for r in rows.values()), 3)
        plan.write_text("<!-- experiment: lab/run -->\nResults retained here.")
        self.assertEqual(
            {
                r["kind"]
                for r in self.inventory()["candidates"].values()
                if not r["hold"]
            },
            {"frames", "build"},
        )

    def test_nested_build_and_source_protection(self):
        (self.plans / "archive/history.md").write_text("target/suite/run/")
        profile = "suite/run/build/release"
        report = self.inventory(
            f"{profile}/.fingerprint/pkg/marker",
            f"{profile}/deps/x.rlib",
            f"{profile}/deps/x.rmeta",
            "suite/run/Cargo.toml",
            "suite/run/Cargo.lock",
            "suite/run/helper.exe",
            "suite/run/library.rlib",
            "suite/run/0001.png",
        )
        self.assertEqual(
            [r["paths"] for r in report["candidates"].values()],
            [[f"{profile}/deps/x.rlib", f"{profile}/deps/x.rmeta"]],
        )
