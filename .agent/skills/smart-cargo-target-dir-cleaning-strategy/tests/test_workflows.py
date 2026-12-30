"""Exercise review, apply and debug refresh in disposable workspaces."""

import io
import json
import os
import subprocess
import sys
import tempfile
import time
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import Mock, patch

from cargo_cleanup import digest, workspace
from cargo_cleanup.cargo.refresh import DebugRefresh
from cargo_cleanup.experiments import captures
from cargo_cleanup.review import remove

from .fixtures import SCRIPT, retired_program, variant


class RefreshTests(unittest.TestCase):
    def test_grouped_symbols_and_locked_dll(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        target = Path(tmp.name).resolve() / "target"
        refresh = DebugRefresh(workspace.Workspace(target, {"animatrwr": ["animatrwr"]}, {}))
        old = time.time() - 86400
        symbols = []
        for number in range(5):
            unit = refresh.debug / f"build/animatrwr/{number:016x}"
            (unit / "out").mkdir(parents=True)
            (unit / "fingerprint").mkdir()
            if number != 1:
                (unit / "fingerprint/bin-animatrwr.json").touch()
            pdb = unit / "out/animatrwr.pdb"
            symbols.append(pdb.relative_to(refresh.debug))
            pdb.write_bytes(b"old")
            os.utime(pdb, (old, old))
            exe = pdb.with_suffix(".exe")
            if number != 2:
                exe.touch()
                if number != 3:
                    os.utime(exe, (old, old))
        os.link(pdb, refresh.debug / "animatrwr.pdb")
        dll = unit / "out/macro.dll"
        dll.write_bytes(b"loaded")
        unlink = Path.unlink

        def locked(path):
            if path.name == dll.name:
                error = PermissionError("loaded")
                error.winerror = 5
                raise error
            unlink(path)

        def build(commands):
            self.assertFalse((refresh.backup / symbols[0]).exists())
            self.assertTrue(all((refresh.backup / p).exists() for p in symbols[1:]))
            refresh.debug.mkdir()
            viewer = "animatrwr.exe" if os.name == "nt" else "animatrwr"
            (refresh.debug / viewer).write_bytes(b"new")
            artifact = {"kind": ["bin"], "files": [viewer], "fresh": True}
            return [
                {"args": args, "artifacts": [artifact], "duration_seconds": 1}
                for args in commands
            ]

        with (
            patch.object(workspace.Workspace, "guard"),
            patch.object(workspace.Workspace, "run_builds", side_effect=build),
            patch.object(Path, "unlink", locked),
        ):
            self.assertEqual(refresh.review()["symbols"], [])
            review = refresh.review(pdb_first=True)
            self.assertEqual(review["symbols"], [symbols[0].as_posix()])
            self.assertEqual(review["symbol_bytes"], 3)
            refresh.apply(review, remove=remove)
        self.assertFalse(refresh.backup.exists())
        residue, = target.glob(".locked-debug-*")
        self.assertEqual([p.name for p in residue.rglob("*") if p.is_file()], ["macro.dll"])

    def test_disposable_refresh(self):
        tmp = tempfile.TemporaryDirectory(prefix="refresh fixture ")
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name).resolve()
        target = root / "target"

        def run(*args, error=None):
            result = subprocess.run(
                args,
                check=False,
                cwd=root,
                capture_output=True,
                text=True,
                env={**os.environ, "CARGO_TARGET_DIR": str(target)},
            )
            if error:
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(error, result.stderr)
            else:
                self.assertEqual(result.returncode, 0, result.stderr)
            return result.stdout

        def cli(*args, **kwargs):
            return run(
                sys.executable,
                "-B",
                str(SCRIPT),
                *args,
                **kwargs,
            )

        run("git", "init", "-q")
        for name, folder, source in [
            ("animatrwr", root, "main"),
            ("bevy", root / "bevy", "lib"),
        ]:
            (folder / "src").mkdir(parents=True)
            (folder / f"src/{source}.rs").write_text(
                "fn main() {}" if source == "main" else ""
            )
            (folder / "Cargo.toml").write_text(
                f'[package]\nname="{name}"\nversion="0.1.0"\nedition="2021"\n'
                + (
                    '[dependencies]\nbevy={path="bevy"}\n'
                    if name == "animatrwr"
                    else "[features]\ndynamic_linking=[]\n"
                )
            )
        run("cargo", "generate-lockfile", "--offline")
        run("cargo", "build", "--locked", "--offline")
        old = variant(target, "some-old", 100000)
        keep = [target / "release/keep", target / "study/render.png"]
        for p in keep:
            p.parent.mkdir(exist_ok=True)
            p.write_bytes(b"keep")
        review = ["review-refresh", "--save", "review.json"]
        apply = ["apply-refresh", "review.json", "--confirm"]
        unknown = target / "debug/notes.txt"
        unknown.touch()
        cli(*review, error="Unexpected debug")
        unknown.unlink()
        link = target / "release/alias"
        os.link(old, link)
        cli(*review, error="shares files")
        link.unlink()
        backup = target / DebugRefresh.backup_name
        backup.mkdir()
        cli(*review, error="recovery copy")
        backup.rmdir()
        cli(*review)
        token = digest(json.loads((root / "review.json").read_text()))[:16]
        cli(*apply, "incorrect", error="Confirmation")
        old.write_bytes(b"drift")
        cli(*apply, token, error="Inventory changed")
        self.assertTrue(old.exists())
        (root / "review.json").unlink()
        cli(*review)
        token = digest(json.loads((root / "review.json").read_text()))[:16]
        output = cli(*apply, token)
        self.assertIn("freshness check", output)
        self.assertFalse(old.exists())
        self.assertFalse(backup.exists())
        self.assertTrue(all(p.read_bytes() == b"keep" for p in keep))
        self.assertTrue(
            (
                target / "debug" / ("animatrwr.exe" if os.name == "nt" else "animatrwr")
            ).is_file()
        )
        cli(*apply, token, error="Inventory changed")

    def test_failed_build_keeps_recovery(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name).resolve()
        target = root / "target"
        for name in ["deps", ".fingerprint"]:
            (target / "debug" / name).mkdir(parents=True)
        old = variant(target, "abc-def", 100000)
        fixture = workspace.Workspace(target, {"animatrwr": ["animatrwr"]}, {})
        refresh = DebugRefresh(fixture)
        remove = Mock()
        with (
            patch.object(workspace.Workspace, "guard"),
            patch.object(
                workspace.Workspace,
                "run_builds",
                side_effect=ValueError("build failed"),
            ),
        ):
            review = refresh.review()
            with self.assertRaisesRegex(ValueError, "build failed"):
                refresh.apply(review, remove=remove)
        remove.assert_not_called()
        self.assertEqual(
            (refresh.backup / old.relative_to(refresh.debug)).read_bytes(), b"data"
        )

    def test_rebuilt_viewer_blocks_old_profile_removal(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        target = Path(tmp.name).resolve() / "target"
        for name in ("deps", ".fingerprint"):
            (target / "debug" / name).mkdir(parents=True)
        old = variant(target, "abc-def", 100000)
        fixture = workspace.Workspace(target, {"animatrwr": ["animatrwr"]}, {})
        refresh = DebugRefresh(fixture)
        remove = Mock()
        built = [
            {
                "args": workspace.DYNAMIC_BUILD,
                "artifacts": [
                    {"kind": ["bin"], "files": ["debug/animatrwr.exe"], "fresh": False}
                ],
                "duration_seconds": 1,
            }
        ]
        with (
            patch.object(workspace.Workspace, "guard"),
            patch.object(
                workspace.Workspace,
                "run_builds",
                return_value=[{**built[0], "args": args} for args in refresh.commands],
            ),
            redirect_stderr(io.StringIO()),
            redirect_stdout(io.StringIO()),
        ):
            review = refresh.review()
            with self.assertRaisesRegex(ValueError, "rebuilt"):
                refresh.apply(review, remove=remove)
        remove.assert_not_called()
        self.assertTrue((refresh.backup / old.relative_to(refresh.debug)).exists())


class WorkflowTests(unittest.TestCase):
    def test_disposable_workspace(self):
        tmp = tempfile.TemporaryDirectory(prefix="cargo cleaning fixture ")
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name).resolve()
        target = root / "target"

        def call(*args, error=None):
            result = subprocess.run(
                args,
                check=False,
                cwd=root,
                env={**os.environ, "CARGO_TARGET_DIR": str(target)},
                text=True,
                capture_output=True,
            )
            if error:
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(error, result.stderr)
            else:
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            return result.stdout

        def cli(*args, **kwargs):
            return call(
                sys.executable,
                "-B",
                str(SCRIPT),
                *args,
                **kwargs,
            )

        call("git", "init", "--quiet")
        (root / "src").mkdir()
        (root / "src/lib.rs").write_text("pub fn fixture() {}")
        (root / "Cargo.toml").write_text(
            '[package]\nname="fixture"\nversion="0.1.0"\nedition="2021"\n'
        )
        call("cargo", "generate-lockfile", "--offline")
        old = variant(target, "dep-old", 100000)
        variant(target, "other-check", int(time.time()) - 8 * 3600)
        variant(target, "other-warm", int(time.time()) - 2 * 3600)
        variant(target, "other-latest", int(time.time()) - 3600)
        kept = variant(target, "dep-new", 300000)
        shared = kept.parent / "shared.o"
        shared.write_bytes(b"linked")
        os.utime(shared, (100000, 100000))
        os.link(shared, old.parent / "shared.o")
        os.link(old, old.parent / "same.o")
        os.utime(old.parent, (100000, 100000))
        sentinel = target / "release/keep"
        sentinel.parent.mkdir()
        sentinel.touch()
        cli("probe", "--save", "cold.json")
        cli(
            "review",
            "cold.json",
            "--select",
            "bad=test",
            "--save",
            "bad.json",
            error="--verify-builds",
        )
        output = cli(
            "probe", "--verify-builds", "--age-window", "all", "--save", "probe.json"
        )
        probe = json.loads((root / "probe.json").read_text())
        self.assertIn("Build verification", output)
        self.assertIn("Verified evidence", output)
        self.assertEqual(probe["version"], 3)
        self.assertTrue(probe["builds"])
        for build in probe["builds"]:
            self.assertGreater(build["duration_seconds"], 0)
            self.assertIn(f"{build['duration_seconds']:.2f}s", output)
        ids = {v["path"].split("/")[-1]: k for k, v in probe["candidates"].items()}
        self.assertTrue(
            any(v["hold"] == "live build" for v in probe["candidates"].values())
        )
        review = ["review", "probe.json", "--save", "review.json", "--select"]
        legacy = {**probe, "version": 2}
        (root / "legacy.json").write_text(json.dumps(legacy))
        cli(
            "review",
            "legacy.json",
            "--save",
            "bad.json",
            "--select",
            "bad=test",
            error="new verified probe",
        )
        cli(*review, ids["other-warm"] + "=superseded", error="under 6h")
        cli(*review, ids["other-check"] + "=superseded", error="--corroborate")
        cli(
            "review",
            "probe.json",
            "--select",
            ids["other-check"] + "=superseded",
            "--corroborate",
            ids["other-check"] + "=confirmed replacement",
            "--save",
            "middle.json",
        )
        middle = json.loads((root / "middle.json").read_text())
        self.assertEqual(
            middle["corroboration"][ids["other-check"]], "confirmed replacement"
        )
        cli(*review, "../release=bad", error="Unknown ID")
        cli(*review, ids["dep-new"] + "=bad", error="protected")
        cli(*review, ids["dep-old"], error="Missing evidence")
        cli(*review, ids["dep-old"] + "=retired fixture build")
        self.assertTrue(old.exists())
        data = json.loads((root / "review.json").read_text())
        apply = ["apply", "review.json", "--confirm"]
        token = digest(data)[:16]
        cli(*apply, "wrong", error="Confirmation")
        manifest = root / "Cargo.toml"
        saved = manifest.read_bytes()
        manifest.write_bytes(saved + b"# drift")
        cli(*apply, token, error="Inventory changed")
        manifest.write_bytes(saved)
        call("git", "add", "-f", "--", "target/release/keep")
        cli(*apply, token, error="Tracked target")
        call("git", "rm", "--cached", "--", "target/release/keep")
        old.write_bytes(b"changes")
        cli(*apply, token, error="Inventory changed")
        self.assertTrue(old.exists())
        cli("probe", "--verify-builds", "--save", "again.json")
        # Editing the old variant promoted it to newest. Restore its old age and re-probe.
        cli(
            "review",
            "again.json",
            "--save",
            "bad.json",
            "--select",
            ids["dep-old"] + "=stale",
            error="protected",
        )
        os.utime(old, (100000, 100000))
        cli("probe", "--verify-builds", "--save", "final.json")
        cli(
            "review",
            "final.json",
            "--save",
            "final-review.json",
            "--select",
            ids["dep-old"] + "=obsolete dependency variant",
        )
        final = json.loads((root / "final-review.json").read_text())
        cli("apply", "final-review.json", "--confirm", digest(final)[:16])
        self.assertFalse(old.parent.parent.exists())
        self.assertEqual(kept.read_bytes(), b"data")
        self.assertEqual(shared.read_bytes(), b"linked")
        self.assertTrue(sentinel.exists())
        cli(
            "apply",
            "final-review.json",
            "--confirm",
            digest(final)[:16],
            error="Inventory changed",
        )

        # Retired binaries use verified Cargo evidence and exact companion paths.
        exe, pdb, fp = retired_program(target, "old_audit", "bin")
        alias = target / "debug/old-audit.exe"
        symbol = target / "debug/old_audit.pdb"
        os.link(exe, alias)
        os.link(pdb, symbol)
        cli("probe", "--include-debug-aliases", error="requires --retired")
        cli("probe", "--retired", "--save", "inspect.json")
        cli(
            "review",
            "inspect.json",
            "--save",
            "unchecked.json",
            "--select",
            "bad=test",
            error="--verify-builds",
        )
        cli(
            "probe",
            "--retired",
            "--include-debug-aliases",
            "--verify-builds",
            "--save",
            "retired.json",
        )
        retired = json.loads((root / "retired.json").read_text())
        (key,) = retired["candidates"]
        args = [
            "review",
            "retired.json",
            "--save",
            "retired-review.json",
            "--select",
            key + "=temporary audit target removed",
        ]
        cli(*args, error="--corroborate")
        preview = cli(*args, "--corroborate", key + "=historical test recorded")
        for f in (exe, pdb, alias, symbol):
            self.assertIn(f.relative_to(target).as_posix(), preview)
        reviewed = json.loads((root / "retired-review.json").read_text())
        args = ["apply", "retired-review.json", "--confirm", digest(reviewed)[:16]]
        warning = root / "plans/review.md"
        warning.parent.mkdir()
        warning.write_text("Still needed at target/debug/old-audit.exe")
        cli(*args, error="Inventory changed")
        warning.unlink()
        cli(*args)
        self.assertFalse(any(f.exists() for f in (exe, pdb, alias, symbol)))
        self.assertTrue(
            fp.exists() and exe.with_suffix(".d").exists() and sentinel.exists()
        )

        # Experiment reviews have their own scope and need no live builds.
        plan = root / ".agent/plans/archive/old.md"
        plan.parent.mkdir(parents=True)
        plan.write_text("Benchmark target/lab/retired/")
        run = target / "lab/retired"
        run.mkdir(parents=True)
        keep = [
            "probe.rs",
            "bench.log",
            "data.tsv",
            "0001.png",
            "0002.png",
            "final.webp",
        ]
        for name in [*keep, "probe.exe", "probe.pdb"]:
            (run / name).touch()
        cli("experiments", "--save", "runs.json")
        report = json.loads((root / "runs.json").read_text())
        build = next(
            k for k, row in report["candidates"].items() if row["kind"] == "build"
        )
        choice = [
            "--select",
            build + "=archived results recorded",
            "--save",
            "cleanup.json",
        ]
        cli("review", "runs.json", *choice, error="--verify-builds")
        cli("review-experiments", "runs.json", *choice)
        review = json.loads((root / "cleanup.json").read_text())
        args = [
            "apply-experiments",
            "cleanup.json",
            "--confirm",
            digest(review)[:16],
        ]
        active = plan.parent.parent / "active.md"
        active.write_text("target/lab/retired/")
        cli(*args, error="Inventory changed")
        self.assertTrue((run / "probe.exe").exists())
        active.unlink()
        cli(*args)
        self.assertEqual(sorted(p.name for p in run.iterdir()), sorted(keep))
        self.assertTrue(kept.exists())
        self.assertTrue(sentinel.exists())

        # A duplicate review uses the same CLI and workspace guard, with a
        # separate immutable survivor and a log outside the experiment.
        approved = run / "final"
        pilot = run / "pilot"
        approved.mkdir()
        pilot.mkdir()
        for folder in (approved, pilot):
            (folder / "test.ids").write_bytes(b"result")
        cli("record-captures", approved, "--save", "baseline.json")
        cli(
            "experiments",
            "--keep",
            approved,
            "--baseline",
            "baseline.json",
            "--save",
            "copies.json",
        )
        copies = captures.capture_json(root / "copies.json")
        (key,) = copies["candidates"]
        cli(
            "review-experiments",
            "copies.json",
            "--select",
            key + "=retired pilot",
            "--save",
            "duplicates.json",
        )
        token = digest(captures.capture_json(root / "duplicates.json"))[:16]
        cli("apply-experiments", "duplicates.json", "--confirm", token)
        self.assertEqual((approved / "test.ids").read_bytes(), b"result")
        self.assertFalse((pilot / "test.ids").exists())
        self.assertTrue((root / "duplicates.json.progress.jsonl").exists())
        self.assertTrue(kept.exists())
        self.assertTrue(sentinel.exists())
