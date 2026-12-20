"""Check Cargo inventories, build evidence and retired outputs."""

import io
import json
import os
import tempfile
import time
import unittest
from contextlib import redirect_stdout
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch

from cargo_cleanup import filesystem, reporting, workspace
from cargo_cleanup.cargo.evidence import BuildEvidence
from cargo_cleanup.cargo.inventory import CargoInventory
from cargo_cleanup.cargo.retired import RetiredOutputs
from cargo_cleanup.experiments import plans
from cargo_cleanup.review import Probe, remove

from .fixtures import retired_program, variant


class InventoryTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.target = Path(tmp.name).resolve()

    def rows(self, builds=()):
        entries, skipped = filesystem.scan(self.target)
        self.assertFalse(skipped)
        inventory = CargoInventory(entries, {"my-package": ["my_test"]}, builds)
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
        entries, _ = filesystem.scan(self.target)
        inv = CargoInventory(entries, {}, [], as_of=reference * 10**9)
        probe = Probe(entries, inv.report(self.target), inv.members)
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

    def test_touched_dependency_and_missing_lock(self):
        old = variant(self.target, "my_dep-old", 100000)
        variant(self.target, "my_dep-cur", 200000)
        variant(self.target, "my_dep-new", 300000)
        (old.parent.parent / "s-abc-def.lock").unlink()
        entries, _ = filesystem.scan(self.target)
        builds = [{"artifacts": [], "start": 250000 * 10**9}]
        rows = CargoInventory(entries, {}, builds, {"my_dep"}).rows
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
        entries, _ = filesystem.scan(self.target)
        inventory = CargoInventory(entries, {"my-package": ["my_test"]}, [])
        self.assertEqual(len(inventory.rows), 1)
        key = next(iter(inventory.rows))
        self.assertFalse(inventory.rows[key]["hold"])
        remove(self.target, entries, inventory.members[key])
        self.assertFalse(list(deps.iterdir()))
        self.assertTrue(fp.is_dir())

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


class EvidenceTests(unittest.TestCase):
    OLD = "0123456789abcdef"
    LIVE = "fedcba9876543210"

    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="cargo evidence ")
        self.addCleanup(tmp.cleanup)
        self.target = Path(tmp.name).resolve() / "target"
        self.workspace = workspace.Workspace(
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
        entries, skipped = filesystem.scan(self.target)
        self.assertFalse(skipped)
        builds = [{"artifacts": [{"files": self.live}]}]
        inv = CargoInventory(entries, self.workspace.packages, builds)
        evidence = BuildEvidence(self.workspace, inv)
        evidence.annotate()
        self.scanned = len(evidence.objects.cache)
        self.probe_result = Probe(entries, inv.report(self.target.parent), inv.members)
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
            reporting.display_comparisons(self.probe_result, 10)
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
        inv = CargoInventory({}, {}, ())
        before = inv.report(root, [manifest])
        (root / manifest).write_text("[package]\n# changed")
        self.assertNotEqual(before["config"], inv.report(root, [manifest])["config"])


class RetiredTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="retired fixture ")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.target = self.root / "target"
        self.workspace = workspace.Workspace(
            self.target, {"fixture": ["fixture"]}, {}, ("Cargo.toml",)
        )

    def rows(self, aliases=False, live=(), locked=(), executable=None):
        entries, skipped = filesystem.scan(self.target)
        self.assertFalse(skipped)
        if executable:
            key = executable.relative_to(self.target).as_posix()
            entries[key] = replace(entries[key], mode=entries[key].mode | 0o111)
        inv = CargoInventory(
            entries,
            self.workspace.packages,
            [{"artifacts": [{"files": live}], "start": time.time_ns()}],
            locked,
            retired=RetiredOutputs(
                self.workspace, plans.PlanIndex(self.root), include_aliases=aliases
            ),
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
        with patch.object(RetiredOutputs, "extensionless", True):
            self.assertFalse(self.rows(executable=exe)["old"]["hold"])
            exe.with_suffix(".dSYM").mkdir()
            self.assertEqual(
                self.rows(executable=exe)["old"]["hold"], "separate symbols or library"
            )
