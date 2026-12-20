"""Check file identities, link handling and workspace guards."""

import io
import os
import subprocess
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

from cargo_cleanup import filesystem, workspace
from cargo_cleanup.review import remove


class FilesystemTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.target = Path(tmp.name).resolve()

    def test_link_accounting_across_selections(self):
        a = self.target / "first"
        a.write_bytes(b"1234")
        os.link(a, self.target / "other")
        entries, _ = filesystem.scan(self.target)
        self.assertEqual(filesystem.measure(entries, ["first"]), (4, 4, 0))
        self.assertEqual(filesystem.measure(entries, entries), (8, 4, 4))

    def test_inaccessible_directory_marks_scan_incomplete(self):
        with patch.object(os, "scandir", side_effect=PermissionError("denied")):
            entries, skipped = filesystem.scan(self.target)
        self.assertEqual(list(entries), [""])
        self.assertEqual(len(skipped), 1)
        self.assertIn("denied", skipped[0])

    def test_signature_preserves_file_identity_and_ignores_scan_order(self):
        path = self.target / "capture"
        path.write_bytes(b"old")
        entries, skipped = filesystem.scan(self.target)
        self.assertFalse(skipped)
        before = filesystem.signature(entries)
        self.assertEqual(before, filesystem.signature(dict(reversed(entries.items()))))
        replacement = self.target / "new"
        replacement.write_bytes(b"new")
        os.utime(replacement, ns=(entries["capture"].modified,) * 2)
        replacement.replace(path)
        entries["capture"] = filesystem.Entry.read(path)
        self.assertNotEqual(before, filesystem.signature(entries))

    @staticmethod
    def link_directory(link, destination):
        try:
            link.symlink_to(destination, target_is_directory=True)
        except OSError:
            if os.name != "nt":
                raise
            # A junction works without the Windows symlink privilege.
            subprocess.run(
                [
                    "powershell.exe",
                    "-NoProfile",
                    "-Command",
                    "New-Item -ItemType Junction -Path $env:TEST_LINK -Target $env:TEST_DEST",
                ],
                env={
                    **os.environ,
                    "TEST_LINK": str(link),
                    "TEST_DEST": str(destination),
                },
                check=True,
                stdout=subprocess.DEVNULL,
            )

    def test_no_traversal(self):
        sentinel = self.target / "keep"
        sentinel.mkdir()
        (sentinel / "data").touch()
        self.link_directory(self.target / "linked", sentinel)
        entries, skipped = filesystem.scan(self.target)
        self.assertTrue(skipped)
        self.assertNotIn("linked/data", entries)
        self.assertIn("keep/data", entries)

    def test_removal_refuses_a_parent_redirected_outside_target(self):
        target = self.target / "target"
        folder = target / "selected"
        folder.mkdir(parents=True)
        (folder / "data").write_bytes(b"keep")
        entries, skipped = filesystem.scan(target)
        self.assertFalse(skipped)

        # The leaf still has the scanned identity. Only its parent has changed.
        outside = self.target / "outside"
        folder.rename(outside)
        self.link_directory(folder, outside)
        with (
            redirect_stdout(io.StringIO()),
            self.assertRaisesRegex(
                ValueError, "Unsupported path|Parent changed|Path changed"
            ),
        ):
            remove(target, entries, ["selected/data"])
        self.assertEqual((outside / "data").read_bytes(), b"keep")

    def test_removal_refuses_replaced_file_with_matching_metadata(self):
        selected = self.target / "selected"
        selected.write_bytes(b"old")
        entries, skipped = filesystem.scan(self.target)
        self.assertFalse(skipped)
        replacement = self.target / "replacement"
        replacement.write_bytes(b"new")
        os.utime(replacement, ns=(entries["selected"].modified,) * 2)
        replacement.replace(selected)
        with (
            redirect_stdout(io.StringIO()),
            self.assertRaisesRegex(ValueError, "File changed"),
        ):
            remove(self.target, entries, ["selected"])
        self.assertEqual(selected.read_bytes(), b"new")

    def test_workspace_guard_rejects_tracked_outputs_and_shared_worktrees(self):
        fixture = workspace.Workspace(self.target, {}, {})
        for results, reason in (
            (["target/tracked"], "Tracked target files"),
            (["", "worktree first\n\nworktree second\n"], "shared worktrees"),
        ):
            with (
                self.subTest(reason=reason),
                patch.object(workspace, "command", side_effect=results),
                self.assertRaisesRegex(ValueError, reason),
            ):
                fixture.guard()

    def test_busy_and_unavailable_process_list(self):
        for listing in (
            '"cargo.exe","1","a","b","c"' if os.name == "nt" else "rustc",
            "",
        ):
            with (
                patch.object(workspace, "command", return_value=listing),
                self.assertRaises(ValueError),
            ):
                workspace.idle()
