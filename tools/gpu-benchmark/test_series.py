"""CPU fixtures. The only real children are Python and the PowerShell report scripts."""

import contextlib
import csv
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch

import series
from series import ROOT, Series, digest, file_hash
from supervise import Run
from telemetry import Monitor, Stop
from test_supervise import FAST, GPU

SHELL = shutil.which("pwsh") or shutil.which("powershell")


def monitor():
    return Monitor(query=lambda: [GPU])


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


class IndependentTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name) / "reports"
        self.exe = Path(directory.name) / "fixture"
        self.exe.write_text("binary")
        self.plan = {
            "Mode": "independent", "Backend": "vulkan", "Budget": {"peak": 128},
            "Groups": [{"Id": i, "Runs": [{
                "Label": f"pose-{i}", "Arguments": [str(i)],
                "Binary": {"Path": str(self.exe), "SHA256": file_hash(self.exe)},
            }]} for i in range(1, 21)],
        }
        self.launched = []
        self.failure = None

    def simulate(self, resume=False):
        def run(case):
            self.launched.append(case.case)
            case.directory.mkdir()
            for name in ["stdout.log", "stderr.log", "telemetry.jsonl", "events.tsv"]:
                (case.directory / name).write_text(case.case)
            case.result.update(idle_adapter=vars(case.monitor.sample()), last_frame=8,
                               exit_code=0, recovered=case.case != self.failure)
            series.save(case.directory / "result.json", case.result)

        with patch.object(Run, "run", run), contextlib.redirect_stdout(io.StringIO()):
            Series(self.root, self.plan, monitor()).run(resume)

    def test_first_gap_after_13_of_20(self):
        self.failure = "pose-14"
        with self.assertRaisesRegex(Stop, "recovery"):
            self.simulate()
        self.assertEqual(len(self.launched), 14)
        self.failure = None
        self.simulate(True)
        self.assertEqual(self.launched[14:], [f"pose-{i}" for i in range(14, 21)])
        state = read(self.root / "comparison.json")
        self.assertEqual([s["Retained"] for s in state["Sessions"]], [0, 13])
        self.assertEqual(state["Status"], "complete")
        self.assertEqual(state["Attempts"][13]["Status"], "failed")

    def test_atomic_replacement_keeps_last_manifest(self):
        self.simulate()
        manifest = self.root / "comparison.json"
        original = manifest.read_bytes()
        with patch("series.os.replace", side_effect=OSError("interrupted")), self.assertRaises(OSError):
            series.save(manifest, {"incomplete": True})
        self.assertEqual(original, manifest.read_bytes())
        self.simulate(True)
        self.assertEqual(len(self.launched), 20)

    def test_independent_cases_remain_serial(self):
        self.plan["QueueDepth"] = 2
        with self.assertRaisesRegex(Stop, "LAB BENCH"):
            self.simulate()
        self.assertEqual(self.launched, [])

    def test_reject_corrupt_manifest_and_duplicate_attempts(self):
        self.simulate()
        path = self.root / "comparison.json"
        state = read(path)
        state["Attempts"].append(state["Attempts"][0])
        series.save(path, state)
        with self.assertRaisesRegex(Stop, "manifest"):
            self.simulate(True)
        state.pop("Digest")
        series.save(path, {**state, "Digest": digest(state)})
        with self.assertRaisesRegex(Stop, "Duplicate"):
            self.simulate(True)
        self.assertEqual(len(self.launched), 20)

    def test_reject_drift_before_launch(self):
        self.simulate()
        with self.assertRaises(FileExistsError):
            self.simulate()
        with self.assertRaisesRegex(Stop, "conditions"):
            Series(self.root, self.plan, Monitor(query=lambda: [replace(GPU, driver="2")])).run(True)
        self.plan["Budget"]["peak"] += 1
        with self.assertRaisesRegex(Stop, "conditions"):
            self.simulate(True)
        self.exe.write_text("changed")
        with self.assertRaisesRegex(Stop, "Executable"):
            self.simulate(True)
        self.assertEqual(len(self.launched), 20)

    def test_missing_or_changed_log_blocks_resume(self):
        self.simulate()
        path = self.root / "attempt-0001-1/stdout.log"
        path.write_text("different")
        with self.assertRaisesRegex(Stop, "evidence"):
            self.simulate(True)
        path.unlink()
        with self.assertRaises(FileNotFoundError):
            self.simulate(True)
        self.assertEqual(len(self.launched), 20)


class QueueTests(unittest.TestCase):
    def test_quick_and_standard_require_both_windows_and_all_waits(self):
        for frames in (250, 500):
            metrics = {state: {"samples": frames} for state in ("playing", "paused")}
            queue = {"oldest_waits": 2 * (frames - 1), "drains": 2}
            stderr = "".join(f"LAB BENCH bounded {s} frames={frames} elapsed_us=125000\n"
                             for s in metrics)
            evidence = series.bounded_evidence(queue, metrics, stderr)
            self.assertEqual(evidence["elapsed_us"], {"playing": 125000, "paused": 125000})
            for mismatch in ({"oldest_waits": 2 * frames}, {"drains": 1}):
                with self.assertRaisesRegex(Stop, "waits or drains"):
                    series.bounded_evidence({**queue, **mismatch}, metrics, stderr)
            for invalid in ("", stderr * 2, stderr.replace("125000", "0"),
                            stderr.replace(f"frames={frames}", "frames=42")):
                with self.assertRaisesRegex(Stop, "timing total"):
                    series.bounded_evidence(queue, metrics, invalid)


# An executable fixture named "benchmark" makes Python accept the production
# command line. The real supervisor still owns the tree, event files and logs.
CHILD = r"""
import os, sys, time
from pathlib import Path

assert "RUST_LOG" not in os.environ
assert sys.argv[sys.argv.index("--rwr-dir")+1] == 'C:\\Games and "Spaces"\\'
if "RWR_GPU_GUARD" not in os.environ:
    print(Path("fixture.txt").read_text(encoding="utf-8"))
    sys.exit(0)
root = Path(os.environ["RWR_GPU_GUARD"])
def event(*fields):
    with (root / "events.tsv").open("a", encoding="utf-8") as log:
        print(*fields, sep="\t", file=log)
def wait(name):
    while not (root / name).exists():
        if (root / "STOP").exists():
            sys.exit(1)
        time.sleep(0.005)
bounded = os.environ["RWR_GPU_QUEUE_DEPTH"] == "2"
event("timing2" if bounded else "timing",1,"Vulkan",0x10DE,0x2C05,"0000:01:00.0","Test GPU",os.environ["RWR_GPU_CASE"])
wait("go-1")
for phase, frame in (("before", 45), ("after", 800)):
    if phase == "after" and bounded:
        event("queue", 1, 800, 800, 2, 498, 2, 2200, 800)
        for state in ("playing", "paused"):
            print(f"LAB BENCH bounded {state} frames=250 elapsed_us=300000", file=sys.stderr)
    event("frame",1,frame)
    event("boundary",1,phase,frame)
    wait("sampled-1-" + phase)
text = Path("fixture.txt").read_text(encoding="utf-8")
if "overlay" in sys.argv:
    text = text.replace("sticks=false","sticks=true")
print(text)
"""


def fixture_main():
    # This entry point only runs under the disposable test's PowerShell wrapper.
    # Refuse any other command before passing control to the real series runner.
    spec = read(Path(sys.argv[sys.argv.index("--plan") + 1]))
    if any(job["Binary"]["Path"] != sys.executable or job["Arguments"][0] != "benchmark"
           for group in spec["Groups"] for job in group["Runs"]):
        raise ValueError("Unexpected test command")
    if Path("benchmark").read_text(encoding="utf-8") != CHILD:
        raise ValueError("Not the disposable CPU fixture")

    class FakeRecovery(Run):
        def sample(self, phase):
            if phase == "before" and self.test_stop_growth_mib is not None:
                self.monitor.query = lambda: [replace(GPU, used=GPU.used+32, free=GPU.free-32)]
            return super().sample(phase)

        def recover(self, baseline):
            if self.directory.parent.name == "results" and self.directory.name == "attempt-0002-2":
                self.monitor.query = lambda: [replace(GPU, used=GPU.used+300, free=GPU.free-300)]
            super().recover(baseline)

    with patch("supervise.dedicated_bytes", return_value=None), \
            patch.object(series, "Monitor", lambda _: monitor()), patch.object(series, "Run", FakeRecovery), \
            patch.object(series, "Timing", lambda **_: FAST):
        series.main()


@unittest.skipUnless(SHELL, "PowerShell required for LAB BENCH reports")
class ComparisonTests(unittest.TestCase):
    def test_interrupted_pair_and_report_rebuild(self):
        (ROOT / "target").mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=ROOT / "target", prefix="cpu series ") as tmp:
            base = Path(tmp)
            (base / "benchmark").write_text(CHILD, encoding="utf-8")
            output = base / "results"
            script = r"""
$ErrorActionPreference = 'Stop'
. "$env:FIX_ROOT/scripts/benchmark/Test-Report.ps1"
[IO.File]::WriteAllText((Join-Path $PWD 'fixture.txt'), $auto)
function python { & $env:FIX_EXE -B $env:FIX_SCRIPT fixture @args }
if ($env:FIX_RESUME -eq 'direct') {
    & "$env:FIX_ROOT/scripts/Compare-LabBench.ps1" -Baseline $env:FIX_EXE -Pairs 1 -Output direct -BenchmarkArgs @('--rwr-dir','C:\Games and "Spaces"\')
    return
}
if ($env:FIX_RESUME -in 'invalid','drill','bounded','changed') {
    $depth = if ($env:FIX_RESUME -eq 'bounded') { 2 } else { 1 }
    $options = @{ Resume = $true }
    if ($env:FIX_RESUME -in 'invalid','drill') {
        $depth = 2
        $options = @{ TestStopAt = 'AA-01-B' }
        if ($env:FIX_RESUME -eq 'invalid') { $options.TestStopAt = 'AA-03-A' }
    }
    & "$env:FIX_ROOT/scripts/Compare-LabBench.ps1" -Baseline $env:FIX_EXE -Pairs 1 -Output bounded `
        -BenchmarkArgs @('--rwr-dir','C:\Games and "Spaces"\') -Supervised -QueueDepth $depth `
        -PeakMiB 128 -ResizeMiB 0 @options
    return
}
& "$env:FIX_ROOT/scripts/Compare-LabBench.ps1" -Baseline $env:FIX_EXE -Pairs 2 -CompareOverlay `
    -Output results -BenchmarkArgs @('--rwr-dir','C:\Games and "Spaces"\') -Supervised `
    -PeakMiB 128 -ResizeMiB 0 -Resume:($env:FIX_RESUME -ne 'no') -DryRun:($env:FIX_RESUME -eq 'preview')
"""

            def invoke(mode):
                env = {**os.environ, "FIX_ROOT": str(ROOT), "FIX_EXE": sys.executable,
                       "FIX_SCRIPT": str(Path(__file__).resolve()), "RUST_LOG": "trace",
                       "FIX_RESUME": mode}
                return subprocess.run([SHELL, "-NoProfile", "-NonInteractive", "-Command", script],
                                      cwd=base, env=env, capture_output=True, text=True, timeout=90)

            direct = invoke("direct")
            self.assertEqual(direct.returncode, 0, direct.stdout + direct.stderr)
            self.assertTrue((base / "direct/AA-01-A/parsed.json").is_file())
            invalid = invoke("invalid")
            self.assertNotEqual(invalid.returncode, 0)
            self.assertIn("exact LAB BENCH job label", invalid.stderr)
            self.assertFalse((base / "bounded").exists())
            drill = invoke("drill")
            self.assertNotEqual(drill.returncode, 0)
            self.assertIn("Test VRAM growth limit reached", drill.stderr)
            manifest = base / "bounded/comparison.json"
            failed = read(manifest)
            self.assertEqual(failed["Sessions"][0]["TestStopAt"], "AA-01-B")
            self.assertEqual(failed["Attempts"][0]["Status"], "failed")
            self.assertFalse((base / "bounded/pairs.csv").exists())
            rejected = read(base / "bounded/attempt-0001-2/result.json")
            self.assertTrue(rejected["recovered"])
            self.assertEqual(rejected["test_stop_growth_mib"], 32)
            bounded = invoke("bounded")
            self.assertEqual(bounded.returncode, 0, bounded.stdout + bounded.stderr)
            self.assertIn("complete | bounded-2", bounded.stdout)
            state = read(manifest)
            self.assertEqual([a["Status"] for a in state["Attempts"]], ["failed", "accepted"])
            self.assertNotIn("TestStopAt", state["Sessions"][1])
            self.assertEqual(state["Plan"]["QueueDepth"], 2)
            self.assertEqual(state["Conditions"]["Pacing"], "bounded-2")
            for entry in state["Attempts"][1]["Runs"]:
                self.assertEqual(entry["Observed"]["queue"]["oldest_waits"], 498)
                self.assertEqual(entry["Observed"]["queue"]["elapsed_us"]["paused"], 300000)
            changed = invoke("changed")
            self.assertNotEqual(changed.returncode, 0)
            self.assertIn("conditions changed", changed.stderr)
            self.assertEqual(state, read(manifest))
            failed = invoke("no")
            self.assertNotEqual(failed.returncode, 0)
            self.assertIn("VRAM did not return", failed.stderr, failed.stdout + failed.stderr)
            state = read(output / "comparison.json")
            self.assertEqual(state["Status"], "partial")
            self.assertEqual(state["Conditions"]["Pacing"], "serial")
            self.assertEqual(state["Attempts"][-1]["Runs"][-1]["Observed"]["exit_code"], 0)
            self.assertFalse((output / "summary.csv").exists())
            partial = (output / "summary.partial.csv").read_text(encoding="utf-8-sig")
            self.assertEqual(partial.count("Partial"), 10)
            preview = invoke("preview")
            self.assertEqual(preview.returncode, 0, preview.stdout + preview.stderr)
            self.assertIn("Would retain 1 groups", preview.stdout)
            self.assertNotIn("AA-01-A", preview.stdout)
            self.assertEqual(state, read(output / "comparison.json"))
            resumed = invoke("yes")
            self.assertEqual(resumed.returncode, 0, resumed.stdout + resumed.stderr)
            state = read(output / "comparison.json")
            self.assertEqual([s["Retained"] for s in state["Sessions"]], [0, 1])
            self.assertEqual([[r["Label"] for r in a["Runs"]] for a in state["Attempts"]], [
                ["AA-01-A", "AA-01-B"], ["AA-02-B", "AA-02-A"], ["AA-02-B", "AA-02-A"],
                ["AB-01-A", "AB-01-B"], ["AB-02-B", "AB-02-A"]])
            pairs = output / "pairs.csv"
            with pairs.open(encoding="utf-8-sig") as stream:
                rows = list(csv.DictReader(stream))
                self.assertEqual(len(rows), 40)
                self.assertEqual(len({(r["Series"], r["Pair"], r["Scenario"], r["Metric"])
                                      for r in rows}), 40)
            original_pairs = pairs.read_bytes()
            summary = output / "summary.csv"
            original = summary.read_bytes()
            summary.unlink()
            rebuilt = invoke("yes")
            self.assertEqual(rebuilt.returncode, 0, rebuilt.stdout + rebuilt.stderr)
            self.assertEqual(original, summary.read_bytes())
            self.assertEqual(original_pairs, pairs.read_bytes())
            self.assertEqual(len(read(output / "comparison.json")["Attempts"]), 5)


if __name__ == "__main__":
    if sys.argv[1:2] == ["fixture"]:
        # The wrapper forwards -B and the script path before the real arguments.
        del sys.argv[1:4]
        fixture_main()
    else:
        unittest.main()
