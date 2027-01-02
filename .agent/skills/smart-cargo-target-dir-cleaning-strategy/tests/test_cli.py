"""Exercise the public script by path, independently of its Python modules."""

import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from .fixtures import SCRIPT

OPTIONS = {
    "probe": "limit save retired include-debug-aliases age-window verify-builds features",
    "review": "select corroborate save",
    "apply": "confirm",
    "review-refresh": "pdb-first save",
    "apply-refresh": "confirm",
    "experiments": "limit save keep baseline",
    "review-experiments": "select save",
    "apply-experiments": "confirm",
    "record-captures": "context input save",
    "compare-captures": "retained replay context input save",
    "compress-captures": "inherit apply save",
    "archive-captures": "set",
    "verify-archive": "manifest",
    "restore-captures": "manifest",
}


class CommandTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="cleanup CLI ")
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.env = {
            **os.environ,
            "CARGO_TARGET_DIR": str(self.root / "target"),
            "COLUMNS": "100",
            "NO_COLOR": "1",
            "PYTHON_COLORS": "0",
        }

    def cli(self, *args, status=0):
        result = subprocess.run(
            [sys.executable, "-B", str(SCRIPT), *args],
            check=False,
            cwd=self.root,
            env=self.env,
            capture_output=True,
            text=True,
        )
        self.assertEqual(result.returncode, status, result.stdout + result.stderr)
        return result

    def test_help_and_options(self):
        main = self.cli("--help")
        self.assertFalse(main.stderr)
        commands = re.search(r"\{([^}]+)\}", main.stdout)
        self.assertIsNotNone(commands)
        self.assertEqual(set(commands[1].split(",")), set(OPTIONS))
        for command, options in OPTIONS.items():
            with self.subTest(command=command):
                help_text = self.cli(command, "--help")
                self.assertFalse(help_text.stderr)
                flags = set(
                    re.findall(r"^\s+--([\w-]+)", help_text.stdout, re.MULTILINE)
                )
                self.assertEqual(flags, set(options.split()))
                if command == "probe":
                    self.assertIn("default 6,12", help_text.stdout)

    def test_invalid_arguments(self):
        result = self.cli("probe", "--include-debug-aliases", status=2)
        self.assertFalse(result.stdout)
        self.assertIn("--include-debug-aliases requires --retired", result.stderr)

    def workspace(self):
        for args in (
            ["git", "init", "-q"],
            [
                "cargo",
                "init",
                "--offline",
                "--lib",
                "--name",
                "fixture",
                "--vcs",
                "none",
            ],
            ["cargo", "generate-lockfile", "--offline"],
        ):
            subprocess.run(
                args, cwd=self.root, env=self.env, check=True, capture_output=True
            )

    def test_default_table_limits_and_order(self):
        self.workspace()
        for index in range(21):
            path = self.root / f"target/run-{index:02}/result.csv"
            path.parent.mkdir(parents=True)
            path.write_bytes(b"x" * (index + 1))
            os.utime(path, (1704067200, 1704067200))
        probe = self.cli("probe").stdout
        self.assertIn("inspection only, live builds unknown", probe)
        self.assertIn("Detail tables below show 6-12h only", probe)
        runs = self.cli("experiments").stdout
        self.assertIn("2024-01-01 00:00:00", runs)
        for output, count in ((probe, 10), (runs, 20)):
            self.assertEqual(
                re.findall(r"run-\d+", output),
                [f"run-{n:02}" for n in range(20, 20 - count, -1)],
            )

    def test_archive_requires_explicit_approval_files(self):
        for args in (
            ("archive-captures", "run.zip", "--set", "only.json"),
            ("verify-archive", "run.zip"),
            ("restore-captures", "run.zip", "out"),
        ):
            with self.subTest(args=args):
                self.assertIn("error:", self.cli(*args, status=2).stderr)

    def test_archive_commands_preserve_independent_runs(self):
        self.workspace()
        archive = "renders.zip"
        sets, approved = [], []
        for name in ("Vulkan", "Dx12"):
            folder = self.root / "target" / name.lower()
            folder.mkdir(parents=True)
            (folder / "frame.rgba").write_bytes(b"rgba")
            context = self.root / f"{name}.context.json"
            context.write_text(json.dumps({"backend": name}))
            manifest = f"{name}.json"
            self.cli(
                "record-captures", folder, "--context", context, "--save", manifest
            )
            sets.extend(["--set", manifest, folder])
            approved.extend(["--manifest", manifest])

        self.cli("archive-captures", archive, *sets)
        self.cli("archive-captures", archive, *sets, status=1)
        self.cli("verify-archive", archive, *approved[:-2], status=1)
        self.cli("verify-archive", archive, *approved)
        self.assertFalse((self.root / "Vulkan").exists())
        out = self.root / "fresh restore"
        self.cli("restore-captures", archive, out, *approved)
        self.cli("restore-captures", archive, out, *approved, status=1)
        for name in ("Vulkan", "Dx12"):
            result = self.cli(
                "compare-captures",
                f"{name}.json",
                out / name,
                "--context",
                out / f"{name}.context.json",
            )
            self.assertIn("1/1 baseline cases match", result.stdout)

    def test_capture_review_and_apply(self):
        self.workspace()
        plan = self.root / ".agent/plans/archive/study.md"
        plan.parent.mkdir(parents=True)
        plan.write_text("Archived run under target/study/pilot", encoding="utf-8")
        keep = self.root / "target/study/approved"
        pilot = keep.with_name("pilot")
        for folder in (keep, pilot):
            folder.mkdir(parents=True)
            (folder / "frame.rgba").write_bytes(b"rgba")
        raw = pilot / "frame.rgba"
        self.cli("record-captures", keep, "--save", "baseline.json")
        compare = ["compare-captures", "baseline.json", pilot]
        self.assertIn("Exact bytes: 1/1", self.cli(*compare).stdout)
        raw.write_bytes(b"diff")
        changed = self.cli(*compare, status=2)
        self.assertFalse(changed.stderr)
        self.assertIn("changed: 1", changed.stdout)
        raw.write_bytes(b"rgba")

        probe = self.cli(
            "experiments",
            "--keep",
            keep,
            "--baseline",
            "baseline.json",
            "--save",
            "runs.json",
        )
        self.assertIn("Experiments by plan status", probe.stdout)
        runs = json.loads((self.root / "runs.json").read_bytes())
        (key,) = runs["candidates"]
        review = self.cli(
            "review-experiments",
            "runs.json",
            "--select",
            f"{key}=archived copy",
            "--save",
            "review.json",
        )
        self.assertIn("Sizes (logical / unique / last link):", review.stdout)
        data = json.loads((self.root / "review.json").read_bytes())
        token = hashlib.sha256(json.dumps(data, sort_keys=True).encode()).hexdigest()[
            :16
        ]
        self.assertIn(f"Review confirmation: {token}", review.stdout)
        apply = ["apply-experiments", "review.json", "--confirm"]
        refused = self.cli(*apply, "invalid", status=1)
        self.assertIn("Stopped: Confirmation does not match the review", refused.stderr)
        journal = self.root / "review.json.progress.jsonl"
        self.assertFalse(journal.exists())
        self.assertTrue(raw.exists())
        self.cli(*apply, token)
        self.assertFalse(raw.exists())
        self.assertEqual((keep / "frame.rgba").read_bytes(), b"rgba")
        events = [json.loads(line) for line in journal.read_bytes().splitlines()]
        self.assertEqual(events[0], {"review": token, "selected": 1})
        self.assertEqual(events[1]["removed"], "study/pilot/frame.rgba")
        self.assertEqual(events[-1], {"verified": True, "survivors": 1})
