"""Check table formatting, filters and build summaries."""

import argparse
import io
import unittest
from contextlib import redirect_stderr, redirect_stdout

from cargo_cleanup import digest, reporting, workspace


class ReportingTests(unittest.TestCase):
    def test_dynamic_freshness_only_checks_last_build(self):
        viewer = {"kind": ["bin"], "files": ["debug/animatrwr.exe"], "fresh": True}
        first = {
            "args": workspace.DYNAMIC_BUILD,
            "artifacts": [{**viewer, "fresh": False}],
            "duration_seconds": 10.125,
        }
        final = {
            "args": workspace.DYNAMIC_BUILD,
            "artifacts": [viewer],
            "duration_seconds": 0.47,
        }
        output = io.StringIO()
        errors = io.StringIO()
        with redirect_stdout(output), redirect_stderr(errors):
            reporting.display_builds([first, final])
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
                reporting.warn_if_not_fresh(
                    [{"args": workspace.DYNAMIC_BUILD, "artifacts": artifacts}]
                )
                self.assertIn("WARNING", errors.getvalue())
                self.assertIn(message, errors.getvalue())

    def test_legacy_timings_and_non_viewer_builds(self):
        with (
            redirect_stdout(io.StringIO()) as output,
            redirect_stderr(io.StringIO()) as errors,
        ):
            reporting.display_builds(
                [{"args": ["build"], "artifacts": [{"fresh": False}]}]
            )
        self.assertIn("n/a", output.getvalue())
        self.assertEqual(errors.getvalue(), "")

    def test_size_and_relative_age(self):
        self.assertEqual(reporting.size(2**30), "1.00 GiB")
        self.assertEqual(reporting.size(-(2**20)), "-1.00 MiB")
        self.assertEqual(reporting.size(100), "100 B")
        self.assertEqual(reporting.relative_age(0, 6 * reporting.HOUR_NS), "6h 00m")
        self.assertEqual(reporting.relative_age(1, 0), "future")

    def test_inclusive_hours_and_all(self):
        window = reporting.AgeWindow.parse("6,12")
        now = 24 * reporting.HOUR_NS
        low, high = 6 * reporting.HOUR_NS, 12 * reporting.HOUR_NS
        self.assertEqual(
            [window.band(now - age, now) for age in (low - 1, low, high, high + 1)],
            [0, 1, 1, 2],
        )
        self.assertIsNone(reporting.AgeWindow.parse("all"))
        for value in ("-1,12", "12,6", "6,6", "6", "bad"):
            with self.assertRaises(argparse.ArgumentTypeError):
                reporting.AgeWindow.parse(value)

    def test_details_filter_preserves_totals_and_holds(self):
        now = 24 * reporting.HOUR_NS
        rows = {
            key: {
                "name": "example",
                "kind": "test",
                "evidence": ["pkg"],
                "path": key,
                "newest": now - hours * reporting.HOUR_NS,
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
        before = digest(rows)
        output = io.StringIO()
        with redirect_stdout(output):
            reporting.display(totals, rows, None, now, reporting.AgeWindow())
        text = " ".join(output.getvalue().split())
        self.assertIn("pkg example 3 1 3.00 GiB", text)
        self.assertIn("test All 3 1 0 1 1 1.00 GiB", text)
        self.assertIn("within.exe", text)
        self.assertNotIn("old.exe", text)
        self.assertNotIn("recent.exe", text)
        self.assertEqual(before, digest(rows))
