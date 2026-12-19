"""Exercise the report's sample checks without a GPU."""
import csv
from pathlib import Path
import tempfile
import unittest

from sweep import COUNTS, GPU, collect


class TestSamples(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name) / "samples.csv"
        self.cases = [102, 14]
        self.run_info = {"samples": 10, "mode": "gpu", "cutoff": 16}
        self.rows = []
        for tag in range(1, 21):
            self.rows.extend([(tag, "case", (tag - 1) // 10), (tag, "interval", tag * 2)])

    def results(self):
        with self.path.open("w", newline="") as f:
            writer = csv.writer(f)
            writer.writerow(["id", "metric", "value"])
            writer.writerows(self.rows)
        return dict(collect(self.path, self.run_info, self.cases))

    def test_late_queries_stay_with_their_camera(self):
        self.rows.extend((i, key, i) for i in range(20, 0, -1) for key in GPU)
        result = self.results()
        self.assertEqual(result[102]["stages"], 5 * 5.5)
        self.assertEqual(result[14]["stages"], 5 * 15.5)

    def test_missing_gpu_queries_reject_a_stop(self):
        self.rows.extend((i, key, 1) for i in range(1, 19) for key in GPU)
        with self.assertRaisesRegex(ValueError, "8/10"):
            self.results()

    def test_one_counter_change_invalidates_a_paused_view(self):
        self.run_info["mode"] = "counts"
        for tag in range(1, 21):
            counters = dict.fromkeys(COUNTS, 0)
            counters.update(submitted=1923, retained=701 if tag == 4 else 700)
            self.rows.extend((tag, key, value) for key, value in counters.items())
        with self.assertRaisesRegex(ValueError, "Unstable counts"):
            self.results()

    def test_frame_percentile_is_per_stop(self):
        self.run_info["mode"] = "frames"
        result = self.results()
        self.assertEqual(result[102], {"interval": 11, "p95": 20, "frames_samples": 10})
        self.assertEqual(result[14], {"interval": 31, "p95": 40, "frames_samples": 10})

    def test_duplicate_frame_rejected(self):
        self.rows.append(self.rows[0])
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            self.results()


if __name__ == "__main__":
    unittest.main()
