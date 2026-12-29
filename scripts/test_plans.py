"""Disposable Git fixtures for the read-only planning commands."""

import os
import subprocess
import sys
import tempfile
import unittest
from contextlib import chdir
from pathlib import Path
from unittest.mock import patch

import plans
from plan_archive import Preview, unified_diff
from plan_markdown import parse

SCRIPT = Path(__file__).with_name("plans.py").resolve()


class Checkout(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name) / "checkout"
        self.root.mkdir()
        self.git("init", "-q")
        self.git("config", "core.autocrlf", "false")
        self.write(".gitignore", ".agent/\ntarget/\n")

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.root).decode().strip()

    def write(self, name, text=""):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf8")
        return path

    def track(self, *names):
        self.git("add", "-f", "--", *names)

    def linked_directory(self, name):
        link = self.root / name
        link.parent.mkdir(parents=True, exist_ok=True)
        outside = self.root.parent / "outside"
        outside.mkdir()
        if os.name == "nt":
            subprocess.run(
                ["cmd", "/c", "mklink", "/J", str(link), str(outside)],
                check=True,
                capture_output=True,
            )
        else:
            link.symlink_to(outside, target_is_directory=True)

    def report(self, command, status=0, *args):
        result = subprocess.run(
            [sys.executable, "-X", "utf8", str(SCRIPT), command, *args],
            cwd=self.root,
            capture_output=True,
            encoding="utf8",
            check=False,
        )
        self.assertEqual(result.returncode, status, result.stdout + result.stderr)
        return result.stdout + result.stderr

    def snapshot(self):
        paths = {
            p.relative_to(self.root): p.read_bytes() if p.is_file() else None
            for p in self.root.rglob("*")
            if ".git" not in p.parts
        }
        status = self.git("--no-optional-locks", "status", "--porcelain=v1", "-uall", "--ignored")
        return paths, status, (self.root / ".git/index").read_bytes()


class Numbering(Checkout):
    def test_ignored_draft_outnumbers_archive_without_writes(self):
        old = ".agent/plans/archive/plan_00009_old.md"
        self.write(old)
        self.track(old)
        self.write(".agent/plans/plan_00013_local.md")
        self.write(".agent/plans/ref/plan_99999_map.md")
        self.write(".agent/plans/README.md")
        before = self.snapshot()
        report = self.report("next")
        self.assertIn("next 00014", report)
        self.assertIn("local draft  .agent/plans/plan_00013_local.md", report)
        self.assertIn("1 tracked, 1 local", report)
        self.assertEqual(report, self.report("next"))
        self.assertEqual(before, self.snapshot())

    def test_empty_and_exhausted(self):
        self.assertIn("next 00001", self.report("next"))
        self.write(".agent/plans/plan_99999_final.md")
        self.assertIn("exhausted", self.report("next", 1))

    def test_collisions_and_malformed_ids(self):
        self.write(".agent/plans/plan_00001_a.md")
        self.write(".agent/plans/archive/plan_00001_b.md")
        self.write(".agent/plans/archive/Plan_00001_A.md")
        self.write(".agent/plans/plan_00000_zero.md")
        self.write(".agent/plans/plan_42_short.md")
        result = self.report("next", 2)
        for message in ("case collision", "duplicate ID 00001", "ambiguous plan name"):
            self.assertIn(message, result)
        self.assertNotIn("next ", result)

    def test_missing_tracked_plan_does_not_free_its_id(self):
        name = ".agent/plans/plan_00002_lost.md"
        path = self.write(name)
        self.track(name)
        path.unlink()
        self.assertIn("missing tracked plan", self.report("next", 1))

    def test_unreadable_draft(self):
        self.write(".agent/plans/plan_00004_private.md")
        inventory = plans.Inventory(set())
        with chdir(self.root), patch.object(Path, "open", side_effect=PermissionError("denied")):
            inventory.scan()
        self.assertIn("denied", inventory.errors[0])

    def test_linked_archive(self):
        self.linked_directory(".agent/plans/archive")
        self.assertIn("linked path", self.report("next", 2))


class Reports(Checkout):
    def test_linked_destination_blocks_traversal(self):
        self.linked_directory("docs")
        self.write("README.md", "[link](docs/outside.md)")
        self.track("README.md")
        self.assertIn("linked path docs", self.report("check", 2))

    def test_anchors_and_unsupported_links(self):
        self.write(
            "README.md",
            """\
# Résumé
<a id="old-name"></a>
[anchor](#old-name) [encoded](#r%C3%A9sum%C3%A9)
[![image](icon.png)](other.md)
<a href="link.md">HTML link</a>
""",
        )
        self.write("icon.png")
        self.track("README.md", "icon.png")
        result = self.report("check")
        self.assertIn("README.md:4  -  nested link label", result)
        self.assertIn("README.md:5  -  reference or HTML link", result)
        self.assertIn("fix 0", result)

    def test_working_tree_links_and_code(self):
        page = self.write("docs/a (b).md", "# Before\n")
        self.write("images/icon.png")
        self.write(
            "README.md",
            """\
# Home
[1](docs/a%20(b).md?plain=1#repeat-1) [2](<docs/a (b).md> "Title")
![icon](images/icon.png) [dir](docs/) [self](#home)
`[inline](no)` and ``[example](no)`` <!-- [comment](no) -->
~~~md
[tilde](no)
~~~
````
```
[fence](no)
````
    [indented](no)
[external](https://example.com/unavailable)
""",
        )
        self.track("README.md", "images", "docs")
        page.write_text("# Repeat\n# Repeat\n", encoding="utf8")
        before = self.snapshot()
        report = self.report("check")
        self.assertIn("links 5 relative", report)
        self.assertEqual(report, self.report("check"))
        self.assertEqual(before, self.snapshot())

    def test_local_draft_and_historical_handover(self):
        old = ".agent/plans/archive/plan_00001_old.md"
        draft = ".agent/plans/plan_00002_draft.md"
        self.write(old, "## Stage 3 — Review\n- [ ] One\n- [ ] Two\n")
        self.write(draft, "[missing](#forgotten)\n")
        self.write(
            "AGENTS.md",
            f"## Suggested next tasks\n[Stage 2]({old}#stage-3--review)\n"
            f"[draft]({draft})\n![gone](image.png)\n",
        )
        self.track("AGENTS.md", old)
        before = self.snapshot()
        report = self.report("check", 1)
        self.assertEqual(report, self.report("check", 1))
        for message in (
            "archived root priority",
            "stage label differs",
            "depends on local draft",
            "archived, 2 unchecked",
            f"{draft}:1  #forgotten  missing heading",
            "AGENTS.md:4  image.png  missing file",
        ):
            self.assertIn(message, report)
        self.assertEqual(before, self.snapshot())

    def test_resume_is_actionable_but_prior_evidence_is_history(self):
        plan = ".agent/plans/plan_00001_start.md"
        self.write(
            plan,
            """\
## Handover
- **Resume** — [Stage 1](#stage-1)
- **Next action** — Review [the evidence](#stage-1-results)
- **Last verified** — [Stage 1](#stage-1)
## Progress
| 1 | [Example](#stage-1) | [Complete](#stage-1) |
## Stage 1
### Stage 1 results
""",
        )
        self.track(plan)
        report = self.report("check")
        self.assertEqual(report.count("points to completed stage"), 1)
        self.assertIn(f"{plan}:2  #stage-1", report)

    def test_local_evidence_and_unsupported_syntax(self):
        self.write(
            "README.md",
            """\
[exists](target/proof.md) [export](renders/a.png) [local](experiments/run)
[label][ref]
[ref]: missing.md
[broken](multi
line)
""",
        )
        self.write("target/proof.md", "[ignored](missing)")
        self.track("README.md")
        result = self.report("check")
        self.assertIn("target/proof.md  present locally", result)
        self.assertEqual(result.count("absent locally"), 2)
        self.assertIn("README.md:2  -  reference", result)
        self.assertIn("README.md:4  -  multiline", result)
        self.assertIn("fix 0", result)

    def test_git_tree_lookup_never_uses_live_files_or_network(self):
        self.git("remote", "add", "origin", "git@github.com:sample/project.git")
        source = self.write("docs/old.md", "# Past\n")
        self.track("docs")
        commit = (
            "-c",
            "user.name=Tester",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "--no-gpg-sign",
            "-qm",
        )
        self.git(*commit, "add")
        rev = self.git("rev-parse", "HEAD")
        source.unlink()
        self.git("add", "-u")
        self.git(*commit, "retire")
        repo = "https://github.com/sample/project"
        self.write(
            "README.md",
            f"""\
[valid]({repo}/blob/{rev}/docs/old.md#past)
[wrong]({repo}/blob/{rev}/docs/old.md#L2)
[directory]({repo}/tree/{rev}/docs)
[invalid]({repo}/blob/{rev}/gone)
[unknown]({repo}/blob/1234567890abcdef/docs/old.md)
[other](https://github.com/owner/another/blob/{rev}/gone)
[retired](docs/old.md)
""",
        )
        self.track("README.md")
        result = self.report("check", 1)
        self.assertIn("5 pinned across 2 revisions", result)
        self.assertIn("docs/old.md  retired file in Git history", result)
        self.assertIn("missing pinned line range", result)
        self.assertIn("missing in pinned tree", result)
        self.assertIn("unverified 1", result)
        self.assertIn("fix 3", result)

    def test_portability_and_unreadable_markdown(self):
        self.write("README.md", "[external](%2E%2E/file.md) [drive](C:/notes.md)\n")
        self.track("README.md")
        report = self.report("check", 1)
        self.assertIn("outside repository", report)
        self.assertIn("absolute path", report)
        self.write("bad.md").write_bytes(b"\xff")
        self.track("bad.md")
        self.assertIn("incomplete 1", self.report("check", 2))


class Archive(Checkout):
    first = ".agent/plans/plan_00001_first.md"
    second = ".agent/plans/plan_00002_second.md"

    def test_round_trip_preserves_root_links_when_returning_to_shallower_directory(self):
        archived = ".agent/plans/archive/plan_00001_first.md"
        source = "[source](../../src/lib.rs#top) [root](../../)"
        forward = Preview({self.first: archived})
        moved = forward.rewrite(self.first, source, parse(source))
        self.assertEqual(moved, "[source](../../../src/lib.rs#top) [root](../../../)")
        reverse = Preview({archived: self.first})
        self.assertEqual(reverse.rewrite(archived, moved, parse(moved)), source)
        self.assertFalse(reverse.uncertain)
        unsafe = "[unsafe](../../../outside.md)"
        self.assertEqual(forward.rewrite(self.first, unsafe, parse(unsafe)), unsafe)

    def test_only_destinations_change_with_mixed_line_endings(self):
        text = (
            '\ufeff[one](ref/a%20b.md?x=1#repeat-1) ![two](<ref/a b.png> "title")\r\n'
            "Unrelated work in progress\n[local](#same) [root](../../) [query](?foo)\r\n"
            "~~~md\n[example](other.md)\n~~~\r\n"
            "[web](https://example.com/page) [peer](plan_00002_second.md?#)"
        )
        moved = ".agent/plans/archive/plan_00001_first.md"
        preview = Preview({self.first: moved})
        result = preview.rewrite(self.first, text, parse(text[1:]))
        expected = (
            text.replace("ref/", "../ref/")
            .replace("(../../)", "(../../../)")
            .replace("(plan_00002", "(../plan_00002")
        )
        self.assertEqual(result, expected)
        self.assertIn("\\ No newline at end of file", unified_diff(self.first, moved, text, result))

    def test_both_endpoints_use_original_paths(self):
        preview = Preview(
            {
                self.first: ".agent/plans/archive/plan_00001_first.md",
                self.second: ".agent/plans/archive/plan_00002_second.md",
            }
        )
        text = "[peer](plan_00002_second.md) [historic](archive/plan_00003_test.md)"
        self.assertEqual(
            preview.rewrite(self.first, text, parse(text)), text.replace("archive/", "")
        )
        text = "[first](../plan_00001_first.md) [self](#details)"
        self.assertEqual(
            preview.rewrite(".agent/plans/ref/map.md", text, parse(text)),
            text.replace("../", "../archive/"),
        )

    def test_uncertain_syntax_is_untouched(self):
        preview = Preview({self.first: ".agent/plans/archive/plan_00001_first.md"})
        text = "[![image](icon.png)](page.md)\n[uncertain](dir%2Fpath.md)"
        doc = parse(text)
        self.assertEqual(preview.rewrite(self.first, text, doc), text)
        self.assertEqual(len(doc.unsupported), 1)
        self.assertEqual(len(preview.uncertain), 1)

    def test_preview_uses_working_files_and_keeps_historical_findings(self):
        old = "plan_00001_first.md"
        other = "plan_00002_second.md"
        self.write("AGENTS.md", f"## Suggested next tasks\n[task]({self.first}#repeat-1)\n")
        page = self.write(self.first, "# Original\n")
        self.track(self.first, "AGENTS.md")
        self.write(self.second, f"[peer]({old}#repeat-1)\n")
        self.write("docs/photo 1.png")
        self.track("docs")
        page.write_bytes(
            (
                "# Repeat\r\n# Repeat\r\n- [ ] Needs a successor\r\n"
                f"[draft]({other}) ![photo](../../docs/photo%201.png?x=1#frame)\r\n"
                "[dead](missing.md) [bad heading](#absent)"
            ).encode()
        )
        before = self.snapshot()
        result = self.report("preview-archive", 0, self.first, self.second)
        self.assertEqual(result, self.report("preview-archive", 0, self.second, self.first))
        self.assertEqual(before, self.snapshot())
        self.assertIn("new fixes 0", result)
        self.assertIn("existing fixes 3", result)
        self.assertIn("archived root priority", result)
        self.assertIn("archived, 1 unchecked", result)
        self.assertIn(f"+[task](.agent/plans/archive/{old}#repeat-1)", result)
        self.assertIn(f"--- a/{self.first}\n+++ b/.agent/plans/archive/{old}", result)
        self.assertIn(f"+[draft]({other}) ![photo](../../../docs/photo%201.png?x=1#frame)", result)
        self.assertIn("+[dead](../missing.md) [bad heading](#absent)", result)
        self.assertNotIn("# Original", result)
        self.assertNotIn(f"--- a/{self.second}", result)
        self.assertIn(r"\ No newline at end of file", result)

    def test_unsupported_line_left_for_review_can_introduce_new_failure(self):
        self.write(self.first, "# Title\n")
        self.write("README.md", f"[ref][name] [task]({self.first})\n")
        self.track(self.first, "README.md")
        result = self.report("preview-archive", 1, self.first)
        self.assertIn("new fixes 1", result)
        self.assertIn(f"README.md:1  {self.first}  missing file", result)
        self.assertIn("unsupported 1", result)
        self.assertNotIn("--- a/README.md", result)

    def test_repeated_occurrences_and_a_previously_missing_destination(self):
        self.write(self.first, "# First\n")
        future = ".agent/plans/archive/plan_00001_first.md"
        self.write("README.md", f"[a]({self.first}) [b]({self.first}) [future]({future})\n")
        self.track(self.first, "README.md")
        result = self.report("preview-archive", 0, self.first)
        self.assertIn("link edits 2 across 1 files", result)
        self.assertIn("resolved by move 1", result)
        self.assertIn(f"+[a]({future}) [b]({future}) [future]({future})", result)

    def test_discard_stale_preview_and_reread_draft(self):
        self.write(self.first, "[start](before.md)")
        self.write("README.md", f"[one]({self.first})")
        self.track("README.md")
        with chdir(self.root):
            revision, inventory = plans.scan()
            moves = inventory.archive_moves([self.first])
            real_rewrite = Preview.rewrite

            def edit_during_preview(preview, *args):
                self.write(self.first, "[new](after.md)")
                return real_rewrite(preview, *args)

            with (
                patch.object(Preview, "rewrite", edit_during_preview),
                patch("sys.stdout") as output,
            ):
                with self.assertRaisesRegex(ValueError, "working tree changed"):
                    plans.preview_archive(inventory, moves, revision)
                self.assertNotIn("--- a/", str(output.write.call_args_list))
        result = self.report("preview-archive", 0, self.first)
        self.assertIn("+[new](../after.md)", result)
        self.assertNotIn("before.md", result)

    def test_no_diff_on_incomplete_scan(self):
        self.write(self.first, "[go](README.md)")
        self.write("README.md").write_bytes(b"\xff")
        self.track("README.md")
        result = self.report("preview-archive", 2, self.first)
        self.assertIn("incomplete 1", result)
        self.assertNotIn("--- a/", result)

    def test_reject_invalid_moves_before_printing_a_diff(self):
        self.write(self.first)
        self.track(self.first)
        before = self.snapshot()
        for args in (
            (),
            (self.first, self.second),
            (self.first, "./" + self.first),
            (".agent/plans/archive/plan_00002_second.md",),
            (".agent/plans/ref/../plan_00001_first.md",),
            ("../plan_00001_first.md",),
            ("--apply", self.first),
        ):
            with self.subTest(args=args):
                result = self.report("preview-archive", 2, *args)
                self.assertNotIn("--- a/", result)
        self.assertEqual(before, self.snapshot())
        self.write(".agent/plans/archive/plan_00001_first.md")
        self.assertIn("occupied destination", self.report("preview-archive", 2, self.first))

    def test_map_includes_a_draft_and_uses_forward_slashes(self):
        self.write(self.first)
        self.write(self.second)
        self.track(self.first)
        with chdir(self.root):
            inventory = plans.Inventory({self.first})
            inventory.scan()
            self.assertEqual(
                inventory.archive_moves([self.second, self.first.replace("/", "\\")]),
                {
                    self.first: ".agent/plans/archive/plan_00001_first.md",
                    self.second: ".agent/plans/archive/plan_00002_second.md",
                },
            )


if __name__ == "__main__":
    unittest.main()
