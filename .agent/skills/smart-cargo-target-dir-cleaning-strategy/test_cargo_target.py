"""Run from the skill directory with python -B -m unittest -v."""

import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch

import cargo_target as tool


def variant(target, name, time, working=False):
    folder = target / "debug/incremental" / name
    session = folder / ("s-abc-def-working" if working else "s-abc-def-123")
    session.mkdir(parents=True)
    obj = session / "example.o"
    obj.write_bytes(b"data")
    (folder / "s-abc-def.lock").touch()
    for path in [*folder.rglob("*"), folder]:
        os.utime(path, (time, time))
    return obj


class ReportingTests(unittest.TestCase):
    def test_dynamic_freshness_only_checks_last_build(self):
        viewer = {"kind": ["bin"], "files": ["debug/animatrwr.exe"], "fresh": True}
        first = {
            "args": tool.DYNAMIC_BUILD,
            "artifacts": [{**viewer, "fresh": False}],
            "duration_seconds": 10.125,
        }
        final = {
            "args": tool.DYNAMIC_BUILD,
            "artifacts": [viewer],
            "duration_seconds": 0.47,
        }
        output = io.StringIO()
        errors = io.StringIO()
        with redirect_stdout(output), redirect_stderr(errors):
            tool.display_builds([first, final])
        text = " ".join(output.getvalue().split())
        self.assertIn("bevy/dynamic_linking 1 1 10.12s", text)
        self.assertIn("bevy/dynamic_linking (freshness check) 1 0 0.47s", text)
        self.assertEqual(errors.getvalue(), "")

    def test_dynamic_warning_covers_rebuilt_dependencies_and_missing_viewer(self):
        viewer = {"kind": ["bin"], "files": ["debug/animatrwr"], "fresh": True}
        for artifacts, message in (
            ([viewer, {"fresh": False}], "rebuilt 1 of 2 targets"),
            ([], "did not report"),
            ([{**viewer, "files": ["debug/other"]}], "did not report"),
        ):
            with (
                self.subTest(artifacts=artifacts),
                redirect_stderr(io.StringIO()) as errors,
            ):
                tool.warn_if_not_fresh(
                    [{"args": tool.DYNAMIC_BUILD, "artifacts": artifacts}]
                )
                self.assertIn("WARNING", errors.getvalue())
                self.assertIn(message, errors.getvalue())

    def test_legacy_timings_and_non_viewer_builds(self):
        with (
            redirect_stdout(io.StringIO()) as output,
            redirect_stderr(io.StringIO()) as errors,
        ):
            tool.display_builds([{"args": ["build"], "artifacts": [{"fresh": False}]}])
        self.assertIn("n/a", output.getvalue())
        self.assertEqual(errors.getvalue(), "")

    def test_size_and_relative_age(self):
        self.assertEqual(tool.size(2**30), "1.00 GiB")
        self.assertEqual(tool.size(-(2**20)), "-1.00 MiB")
        self.assertEqual(tool.size(100), "100 B")
        self.assertEqual(tool.relative_age(0, 6 * tool.HOUR_NS), "6h 00m")
        self.assertEqual(tool.relative_age(1, 0), "future")

    def test_inclusive_hours_and_all(self):
        window = tool.AgeWindow.parse("6,12")
        now = 24 * tool.HOUR_NS
        low, high = 6 * tool.HOUR_NS, 12 * tool.HOUR_NS
        self.assertEqual(
            [window.band(now - age, now) for age in (low - 1, low, high, high + 1)],
            [0, 1, 1, 2],
        )
        self.assertIsNone(tool.AgeWindow.parse("all"))
        for value in ("-1,12", "12,6", "6,6", "6", "bad"):
            with self.assertRaises(tool.argparse.ArgumentTypeError):
                tool.AgeWindow.parse(value)

    def test_details_filter_preserves_totals_and_holds(self):
        now = 24 * tool.HOUR_NS
        rows = {
            key: {
                "name": "example",
                "kind": "test",
                "evidence": ["pkg"],
                "path": key,
                "newest": now - hours * tool.HOUR_NS,
                "sizes": [2**30] * 3,
                "hold": reason,
                "tier": "corroborate",
            }
            for key, hours, reason in (
                ("recent.exe", 3, "live build"),
                ("within.exe", 7, ""),
                ("old.exe", 18, "unresolved test"),
            )
        }
        totals = {"target": {"all": [3 * 2**30] * 3}}
        before = tool.digest(rows)
        output = io.StringIO()
        with redirect_stdout(output):
            tool.display(totals, rows, None, now, tool.AgeWindow())
        text = " ".join(output.getvalue().split())
        self.assertIn("pkg example 3 1 3.00 GiB", text)
        self.assertIn("test All 3 1 0 1 1 1.00 GiB", text)
        self.assertIn("within.exe", text)
        self.assertNotIn("old.exe", text)
        self.assertNotIn("recent.exe", text)
        self.assertEqual(before, tool.digest(rows))


class InventoryTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.target = Path(tmp.name).resolve()

    def rows(self, builds=()):
        entries, skipped = tool.scan(self.target)
        self.assertFalse(skipped)
        inventory = tool.CargoInventory(entries, {"my-package": ["my_test"]}, builds)
        return {r["path"].split("/")[-1]: r for r in inventory.rows.values()}

    def test_age_policy_respects_boundaries_and_holds(self):
        reference = 1_700_000_000
        for name, age in (
            ("newest", 1),
            ("recent", 2),
            ("low", 6),
            ("high", 12),
            ("old", 13),
        ):
            variant(self.target, "dep-" + name, reference - age * 3600)
        entries, _ = tool.scan(self.target)
        inv = tool.CargoInventory(entries, {}, [], as_of=reference * 10**9)
        probe = tool.Probe(entries, inv.report(self.target), inv.members)
        keys = {row["path"].split("-")[-1]: key for key, row in inv.rows.items()}
        self.assertEqual(inv.rows[keys["newest"]]["hold"], "newest complete")
        with self.assertRaisesRegex(ValueError, "under 6h"):
            probe.select({keys["recent"]: "reason"})
        for name in ("low", "high"):
            key = keys[name]
            self.assertEqual(inv.rows[key]["tier"], "corroborate")
            for extra in ({}, {key: "  REASON "}):
                with self.assertRaisesRegex(ValueError, "--corroborate"):
                    probe.select({key: "reason"}, extra)
            with redirect_stdout(io.StringIO()):
                self.assertEqual(
                    probe.select({key: "reason"}, {key: "replacement verified"}),
                    inv.members[key],
                )
        self.assertEqual(inv.rows[keys["old"]]["tier"], "priority")
        self.assertFalse(inv.rows[keys["old"]]["hold"])

    def test_age_uses_nested_files_and_preserves_newest_and_working(self):
        child = variant(self.target, "dep-name-abc", 100000)
        variant(self.target, "dep-name-def", 200000)
        variant(self.target, "dep-name-ghi", 400000, working=True)
        os.utime(child, (300000, 300000))
        rows = self.rows()
        self.assertEqual(rows["dep-name-abc"]["hold"], "newest complete")
        self.assertEqual(rows["dep-name-abc"]["name"], "dep-name")
        self.assertFalse(rows["dep-name-def"]["hold"])
        self.assertEqual(rows["dep-name-ghi"]["hold"], "working session")

    def test_link_accounting_across_selections(self):
        a = self.target / "first"
        a.write_bytes(b"1234")
        os.link(a, self.target / "other")
        entries, _ = tool.scan(self.target)
        self.assertEqual(tool.measure(entries, ["first"]), (4, 4, 0))
        self.assertEqual(tool.measure(entries, entries), (8, 4, 4))

    def test_touched_dependency_and_missing_lock(self):
        old = variant(self.target, "my_dep-old", 100000)
        variant(self.target, "my_dep-cur", 200000)
        variant(self.target, "my_dep-new", 300000)
        (old.parent.parent / "s-abc-def.lock").unlink()
        entries, _ = tool.scan(self.target)
        builds = [{"artifacts": [], "start": 250000 * 10**9}]
        rows = tool.CargoInventory(entries, {}, builds, {"my_dep"}).rows
        self.assertEqual(
            {r["hold"] for r in rows.values()},
            {"touched during builds", "newest complete", "missing session lock"},
        )
        self.assertTrue(all(r["evidence"][0] == "locked name" for r in rows.values()))

    def test_posix_test_and_real_symbol_pair_removal(self):
        deps = self.target / "debug/deps"
        deps.mkdir(parents=True)
        stem = "my_test-1234567890abcdef"
        fp = self.target / "debug/.fingerprint/my-package-1234567890abcdef"
        fp.mkdir(parents=True)
        (fp / "test-integration-test-my_test.json").write_text("{}")
        exe = deps / (stem + (".exe" if os.name == "nt" else ""))
        exe.touch()
        os.utime(exe, (100000, 100000))
        exe.chmod(0o755)
        if os.name == "nt":
            pdb = deps / (stem + ".pdb")
            pdb.touch()
            os.utime(pdb, (100000, 100000))
        entries, _ = tool.scan(self.target)
        inventory = tool.CargoInventory(entries, {"my-package": ["my_test"]}, [])
        self.assertEqual(len(inventory.rows), 1)
        key = next(iter(inventory.rows))
        self.assertFalse(inventory.rows[key]["hold"])
        tool.remove(self.target, entries, inventory.members[key])
        self.assertFalse(list(deps.iterdir()))
        self.assertTrue(fp.is_dir())

    def test_no_traversal(self):
        sentinel = self.target / "keep"
        sentinel.mkdir()
        (sentinel / "data").touch()
        try:
            (self.target / "linked").symlink_to(sentinel, target_is_directory=True)
        except OSError:
            if os.name != "nt":
                raise
            # A junction works without the Windows symlink privilege.
            subprocess.run(
                [
                    "powershell.exe",
                    "-NoProfile",
                    "-Command",
                    "New-Item -ItemType Junction -Path linked -Target keep",
                ],
                cwd=self.target,
                check=True,
                stdout=subprocess.DEVNULL,
            )
        entries, skipped = tool.scan(self.target)
        self.assertTrue(skipped)
        self.assertNotIn("linked/data", entries)
        self.assertIn("keep/data", entries)

    def test_unexpected_contents_and_live_test_pairs(self):
        obj = variant(self.target, "my_test-old", 100000)
        (obj.parent / "notes.txt").touch()
        deps = self.target / "debug/deps"
        deps.mkdir()
        stem = "my_test-1234567890abcdef"
        fp = self.target / "debug/.fingerprint/my-package-1234567890abcdef"
        fp.mkdir(parents=True)
        (fp / "test-integration-test-my_test.json").write_text("{}")
        exe = deps / (stem + ".exe")
        exe.touch()
        self.assertNotIn(exe.name, self.rows())
        (deps / (stem + ".pdb")).touch()
        self.assertEqual(self.rows()[exe.name]["hold"], "under 6h")
        builds = [{"artifacts": [{"files": [f"debug/deps/{exe.name}"]}]}]
        self.assertEqual(self.rows(builds)[exe.name]["hold"], "live build")
        self.assertEqual(self.rows()["my_test-old"]["hold"], "unknown contents")
        os.link(exe, self.target / "outside")
        self.assertEqual(self.rows()[exe.name]["hold"], "linked output")

    def test_busy_and_unavailable_process_list(self):
        for listing in (
            '"cargo.exe","1","a","b","c"' if os.name == "nt" else "rustc",
            "",
        ):
            with (
                patch.object(tool, "command", return_value=listing),
                self.assertRaises(ValueError),
            ):
                tool.idle()


class EvidenceTests(unittest.TestCase):
    OLD = "0123456789abcdef"
    LIVE = "fedcba9876543210"

    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="cargo evidence ")
        self.addCleanup(tmp.cleanup)
        self.target = Path(tmp.name).resolve() / "target"
        self.workspace = tool.Workspace(
            self.target,
            {"app": ["app"], "rig": ["rig"]},
            {"app": set(), "rig": {"half"}},
        )
        self.obj = variant(self.target, "app-old", 100000)
        variant(self.target, "app-new", 200000)
        self.live = [f"debug/deps/app-{self.LIVE}.exe"]

    def embedded(self, suffix, stem="example", name="app", root=None):
        path = (
            (root or self.target) / "debug/deps" / f"{name}-{suffix}.{stem}.abc.rcgu.o"
        )
        return os.fsencode(path) + b"\x00"

    def write(self, path, data):
        path.write_bytes(data)
        os.utime(path, (100000, 100000))
        os.utime(path.parent, (100000, 100000))

    def fingerprint(self, suffix, name="app", kind="test-bin", **attrs):
        path = self.target / f"debug/.fingerprint/{name}-{suffix}/{kind}-{name}.json"
        path.parent.mkdir(parents=True, exist_ok=True)
        data = {
            "rustc": 1,
            "path": 2,
            "target": 3,
            "profile": 4,
            "config": 5,
            "compile_kind": 0,
            "rustflags": [],
            "declared_features": "[]",
            "deps": [],
            **attrs,
        }
        path.write_text(json.dumps(data))
        return path

    def probe(self):
        entries, skipped = tool.scan(self.target)
        self.assertFalse(skipped)
        builds = [{"artifacts": [{"files": self.live}]}]
        inv = tool.CargoInventory(entries, self.workspace.packages, builds)
        evidence = tool.BuildEvidence(self.workspace, inv)
        evidence.annotate()
        self.scanned = len(evidence.objects.cache)
        self.probe_result = tool.Probe(
            entries, inv.report(self.target.parent), inv.members
        )
        self.key = next(k for k, r in inv.rows.items() if r["path"].endswith("app-old"))
        return inv.rows[self.key]

    def test_live_match_across_chunk_boundary_overrides_mixed_sessions(self):
        self.write(self.obj, b"X" * (1024 * 1024 - 7) + self.embedded(self.LIVE))
        folder = self.obj.parent.parent
        session = folder / "s-old-abc-123"
        session.mkdir()
        (folder / "s-old-abc.lock").touch()
        self.write(session / "example.o", self.embedded(self.OLD))
        for path in (folder / "s-old-abc.lock", folder):
            os.utime(path, (100000, 100000))
        row = self.probe()
        self.assertEqual(row["hold"], "live object owner")
        self.assertEqual(len(row["comparison"]["outputs"]), 2)
        with self.assertRaisesRegex(ValueError, "live object owner"):
            self.probe_result.select({self.key: "old session"})

    def test_exact_workspace_stem_and_unambiguous_owner_required(self):
        self.write(
            self.obj,
            self.embedded(self.LIVE, root=self.target.parent / "other")
            + self.embedded(self.LIVE, stem="wrong"),
        )
        self.assertEqual(self.probe()["comparison"]["status"], "unresolved")
        self.write(self.obj, self.embedded(self.OLD) + self.embedded("f" * 16))
        self.assertEqual(self.probe()["hold"], "conflicting object owners")
        self.obj.rename(self.obj.with_suffix(".bin"))
        os.utime(self.obj.parent, (100000, 100000))
        result = self.probe()["comparison"]
        self.assertEqual(result["status"], "unresolved")
        self.assertEqual(result["sessions_without_objects"], [self.obj.parent.name])

    def test_live_library_alias_and_deduplicated_physical_reads(self):
        deps = self.target / "debug/deps"
        deps.mkdir()
        lib = deps / f"libapp-{self.LIVE}.rlib"
        lib.touch()
        os.link(lib, deps.parent / "libapp.rlib")
        self.live = ["debug/libapp.rlib"]
        os.link(self.obj, self.obj.parent / "different.o")
        self.write(self.obj, self.embedded(self.LIVE))
        row = self.probe()
        self.assertEqual(row["hold"], "live object owner")
        self.assertEqual(self.scanned, 1)
        self.assertEqual(row["comparison"]["unmatched_objects"], 1)

    def test_removed_feature_needs_verified_equivalent_and_complete_objects(self):
        self.write(self.obj, self.embedded(self.OLD))
        old = self.fingerprint(self.OLD, declared_features='["compact"]')
        self.fingerprint(self.LIVE, profile=99)
        self.assertEqual(self.probe()["comparison"]["status"], "no verified equivalent")
        self.fingerprint(self.LIVE)
        row = self.probe()
        self.assertFalse(row["hold"])
        self.assertEqual(
            row["comparison"]["changes"][0]["retired_features"], ["compact"]
        )
        output = io.StringIO()
        with redirect_stdout(output):
            tool.display_comparisons(self.probe_result, 10)
        self.assertIn("retired features compact", output.getvalue())
        old.write_text("broken")
        self.assertEqual(self.probe()["comparison"]["status"], "unresolved")
        self.fingerprint(self.OLD, declared_features='["compact"]')
        self.write(self.obj.parent / "second.o", b"missing")
        self.assertEqual(self.probe()["comparison"]["status"], "unresolved")
        self.assertEqual(self.probe()["comparison"]["unmatched_objects"], 1)

    def test_dependency_changes_require_exact_workspace_edge_and_required_dep(self):
        self.write(self.obj, self.embedded(self.OLD))
        for suffix, value in ((self.OLD, 101), (self.LIVE, 102)):
            self.fingerprint(suffix, deps=[[1, "rig", False, value]])
            lib = self.fingerprint(
                suffix,
                "rig",
                "lib",
                deps=[]
                if value == 101
                else [[2, "half", False, 3], [3, "optional", False, 4]],
            )
            lib.with_suffix("").write_text(value.to_bytes(8, "little").hex())
        deps = self.target / "debug/deps"
        deps.mkdir()
        for ext in (".exe", ".pdb"):
            self.write(deps / f"app-{self.OLD}{ext}", b"test")
        row = self.probe()
        self.assertEqual(
            row["comparison"]["changes"][0]["new_required_dependencies"], ["half"]
        )
        test = next(
            r
            for r in self.probe_result.report["candidates"].values()
            if r["kind"] == "test"
        )
        self.assertEqual(test["comparison"]["changes"], row["comparison"]["changes"])
        self.fingerprint(self.LIVE, deps=[[1, "rig", False, 900]])
        self.assertEqual(self.probe()["comparison"]["status"], "inconclusive")

    def test_all_verified_alternatives_must_agree(self):
        self.write(self.obj, self.embedded(self.OLD))
        self.fingerprint(self.OLD, declared_features='["audit"]')
        self.fingerprint(self.LIVE)
        other = "a" * 16
        self.live.append(f"debug/deps/app-{other}.exe")
        self.fingerprint(other, declared_features='["audit"]')
        result = self.probe()["comparison"]
        self.assertEqual(len(result["replacements"]), 2)
        self.assertEqual(result["status"], "inconclusive")

    def test_workspace_tool_manifest_participates_in_drift_checks(self):
        root = self.target.parent
        manifest = "tools/sample/Cargo.toml"
        (root / manifest).parent.mkdir(parents=True)
        (root / manifest).write_text("[package]")
        inv = tool.CargoInventory({}, {}, ())
        before = inv.report(root, [manifest])
        (root / manifest).write_text("[package]\n# changed")
        self.assertNotEqual(before["config"], inv.report(root, [manifest])["config"])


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
        entries, skipped = tool.scan(self.target)
        self.assertFalse(skipped)
        report, _ = tool.experiment_inventory(self.target, entries)
        return report

    @unittest.skipUnless(shutil.which("rg"), "ripgrep not installed")
    def test_ripgrep_and_python_produce_identical_reports(self):
        (self.root / ".ignore").write_text(".agent/\n")
        (self.plans / "archive/a plan.md").write_bytes(
            b"\xef\xbb\xbf# Results\r\n<!-- EXPERIMENT: lab/run -->\r\n[shot](../target/lab/run/0001.png)"
        )
        (self.plans / "current.md").write_text(r"TARGET\LAB\other\*.log")
        (self.plans / "notes.md").write_text("No references")
        with patch.object(tool.shutil, "which", return_value=None):
            expected = self.inventory(
                "lab/run/0001.png", "lab/run/0002.png", "lab/other/app.exe"
            )
        with patch.object(tool.subprocess, "run", wraps=subprocess.run) as search:
            with patch.object(tool.sys, "stderr") as errors:
                actual = self.inventory()
            search.assert_called_once()
            errors.write.assert_not_called()
        self.assertEqual(actual, expected)
        self.assertEqual(
            actual["runs"]["lab/run"]["archived"],
            [".agent/plans/archive/a plan.md:2", ".agent/plans/archive/a plan.md:3"],
        )
        self.assertEqual(actual["runs"]["lab/other"]["status"], "active")

    def test_incomplete_search_falls_back_to_all_plans(self):
        (self.plans / "archive/old.md").write_text("target/lab/run/")
        (self.plans / "current.md").write_text("target/lab/run/")
        for failure in (
            subprocess.CompletedProcess(["rg"], 2, b"partial", b"error"),
            subprocess.CompletedProcess(["rg"], 0, b'{"type":"begin"}', b""),
        ):
            with (
                self.subTest(status=failure.returncode),
                patch.object(tool.shutil, "which", return_value="rg"),
                patch.object(tool.subprocess, "run", return_value=failure),
                patch.object(tool.sys, "stderr"),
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


def retired_program(target, name="old", kind="example", hashed=False):
    area = "examples" if kind == "example" else "deps"
    suffix = "abcdef0123456789"
    stem = f"{name}-{suffix}" if hashed else name
    program = target / f"debug/{area}/{stem}.exe"
    program.parent.mkdir(parents=True, exist_ok=True)
    symbols = program.with_suffix(".pdb")
    for f in (program, symbols):
        f.write_bytes(b"fixture")
        os.utime(f, (100000, 100000))
    fp = target / f"debug/.fingerprint/fixture-{suffix}/{kind}-{name}.json"
    fp.parent.mkdir(parents=True, exist_ok=True)
    fp.write_text(
        json.dumps(
            {
                "rustc": 1,
                "target": 2,
                "profile": 3,
                "path": 4,
                "config": 5,
                "compile_kind": 0,
                "rustflags": [],
                "declared_features": "[]",
                "deps": [],
            }
        )
    )
    entry = {
        "example": f"examples/{name}.rs",
        "test-integration-test": f"tests/{name}.rs",
    }.get(kind, "src/main.rs")
    program.with_suffix(".d").write_text(
        f"{program}: {entry}\n# env-dep:CARGO_PKG_NAME=fixture\n", encoding="utf-8"
    )
    return program, symbols, fp


class RetiredTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="retired fixture ")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.target = self.root / "target"
        self.workspace = tool.Workspace(
            self.target, {"fixture": ["fixture"]}, {}, ("Cargo.toml",)
        )

    def rows(self, aliases=False, live=(), locked=(), executable=None):
        entries, skipped = tool.scan(self.target)
        self.assertFalse(skipped)
        if executable:
            key = executable.relative_to(self.target).as_posix()
            entries[key] = replace(entries[key], mode=entries[key].mode | 0o111)
        inv = tool.CargoInventory(
            entries,
            self.workspace.packages,
            [{"artifacts": [{"files": live}], "start": tool.time.time_ns()}],
            locked,
            retired_workspace=self.workspace,
            include_aliases=aliases,
        )
        return {r["name"]: r for r in inv.rows.values()}

    def test_removed_target_needs_exact_dep_info_and_valid_fingerprint(self):
        exe, pdb, fp = retired_program(
            self.target, "old", "test-integration-test", True
        )
        self.assertFalse(self.rows()["old"]["hold"])
        self.assertFalse(self.rows(locked={"old"}))
        self.assertEqual(
            self.rows(live=[exe.relative_to(self.target).as_posix()])["old"]["hold"],
            "live build",
        )
        source = self.root / "tests/old.rs"
        source.parent.mkdir()
        source.touch()
        self.assertEqual(self.rows()["old"]["hold"], "source still present")
        source.unlink()
        fp.write_text("broken")
        self.assertEqual(self.rows()["old"]["hold"], "unverified fingerprint")
        exe.with_suffix(".d").write_text(f"{exe}.other: tests/old.rs")
        self.assertEqual(self.rows()["old"]["hold"], "unverified dep-info")
        self.workspace.packages["fixture"].append("old")
        self.assertFalse(self.rows())
        self.assertTrue(pdb.exists())

    def test_protect_incomplete_companions_other_links_and_foreign_outputs(self):
        exe, pdb, fp = retired_program(self.target)
        os.link(exe, self.root / "external")
        self.assertEqual(self.rows(True)["old"]["hold"], "unrecognised links")
        pdb.unlink()
        self.assertEqual(self.rows()["old"]["hold"], "missing PDB")
        fp.unlink()
        self.assertFalse(self.rows())

    def test_aliases_require_identity_name_and_all_links(self):
        exe, pdb, _ = retired_program(self.target, "old_audit", "bin")
        alias = self.target / "debug/old-audit.exe"
        os.link(exe, alias)
        self.assertEqual(self.rows(True)["old_audit"]["hold"], "partial aliases")
        os.link(pdb, self.target / "debug/old_audit.pdb")
        self.assertEqual(self.rows()["old_audit"]["hold"], "debug aliases excluded")
        row = self.rows(True)["old_audit"]
        self.assertEqual(len(row["paths"]), 4)
        self.assertFalse(row["hold"])
        self.assertEqual(row["sizes"], (28, 14, 14))
        self.assertEqual(
            self.rows(True, ["debug/old-audit.exe"])["old_audit"]["hold"], "live build"
        )
        alias.rename(alias.with_name("unrelated.exe"))
        self.assertEqual(self.rows(True)["old_audit"]["hold"], "unrecognised links")

    def test_recent_symbol_and_direct_plan_reference(self):
        exe, pdb, _ = retired_program(self.target)
        os.utime(pdb, None)
        self.assertEqual(self.rows()["old"]["hold"], "under 6h")
        plan = self.root / ".agent/plans/archive/test.md"
        plan.parent.mkdir(parents=True)
        plan.write_text("See target/debug/examples/old.exe")
        self.assertEqual(self.rows()["old"]["hold"], "referenced by plan")
        self.assertTrue(exe.exists())

    def test_extensionless_posix_and_split_symbols(self):
        exe, pdb, _ = retired_program(self.target)
        exe.with_suffix(".d").write_text(f"{exe.with_suffix('')}: examples/old.rs")
        pdb.unlink()
        exe = exe.rename(exe.with_suffix(""))
        with patch.object(tool.RetiredOutputs, "extensionless", True):
            self.assertFalse(self.rows(executable=exe)["old"]["hold"])
            exe.with_suffix(".dSYM").mkdir()
            self.assertEqual(
                self.rows(executable=exe)["old"]["hold"], "separate symbols or library"
            )


class RefreshTests(unittest.TestCase):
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
                str(Path(tool.__file__).resolve()),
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
        backup = target / tool.DebugRefresh.backup_name
        backup.mkdir()
        cli(*review, error="recovery copy")
        backup.rmdir()
        cli(*review)
        token = tool.digest(json.loads((root / "review.json").read_text()))[:16]
        cli(*apply, "incorrect", error="Confirmation")
        old.write_bytes(b"drift")
        cli(*apply, token, error="Inventory changed")
        self.assertTrue(old.exists())
        (root / "review.json").unlink()
        cli(*review)
        token = tool.digest(json.loads((root / "review.json").read_text()))[:16]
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
        workspace = tool.Workspace(target, {"animatrwr": ["animatrwr"]}, {})
        refresh = tool.DebugRefresh(workspace)
        with (
            patch.object(tool.Workspace, "guard"),
            patch.object(
                tool.Workspace, "run_builds", side_effect=ValueError("build failed")
            ),
        ):
            review = refresh.review()
            with self.assertRaisesRegex(ValueError, "build failed"):
                refresh.apply(review)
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
        workspace = tool.Workspace(target, {"animatrwr": ["animatrwr"]}, {})
        refresh = tool.DebugRefresh(workspace)
        built = [
            {
                "args": tool.DYNAMIC_BUILD,
                "artifacts": [
                    {"kind": ["bin"], "files": ["debug/animatrwr.exe"], "fresh": False}
                ],
                "duration_seconds": 1,
            }
        ]
        with (
            patch.object(tool.Workspace, "guard"),
            patch.object(
                tool.Workspace,
                "run_builds",
                return_value=[{**built[0], "args": args} for args in refresh.commands],
            ),
            redirect_stderr(io.StringIO()),
            redirect_stdout(io.StringIO()),
        ):
            review = refresh.review()
            with self.assertRaisesRegex(ValueError, "rebuilt"):
                refresh.apply(review)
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
                str(Path(tool.__file__).resolve()),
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
        variant(target, "other-check", int(tool.time.time()) - 8 * 3600)
        variant(target, "other-warm", int(tool.time.time()) - 2 * 3600)
        variant(target, "other-latest", int(tool.time.time()) - 3600)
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
        token = tool.digest(data)[:16]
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
        cli("apply", "final-review.json", "--confirm", tool.digest(final)[:16])
        self.assertFalse(old.parent.parent.exists())
        self.assertEqual(kept.read_bytes(), b"data")
        self.assertEqual(shared.read_bytes(), b"linked")
        self.assertTrue(sentinel.exists())
        cli(
            "apply",
            "final-review.json",
            "--confirm",
            tool.digest(final)[:16],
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
        args = ["apply", "retired-review.json", "--confirm", tool.digest(reviewed)[:16]]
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
            tool.digest(review)[:16],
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
