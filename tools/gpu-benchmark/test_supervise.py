"""CPU fixtures only. Never query the host GPU or start a renderer."""

import json
import subprocess
import sys
import tempfile
import time
import unittest
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch

from process_memory import process_total
from process_tree import exclusive
from supervise import ROOT, Run, Timing, main
from telemetry import Budget, Monitor, Reading, Stop, nvidia

GPU = Reading("GPU-test", "00000000:01:00.0", 0x2C0510DE, "NVIDIA test", "1", 16000, 2000, 14000, 100)
HOT = replace(GPU, used=14000, free=2000)
FAST = Timing(interval=0.02, stall=2, deadline=5, grace=0.4, recovery=0.2)

CHILD = r"""
import os, subprocess, sys, time
from pathlib import Path

root = Path(os.environ["RWR_GPU_GUARD"])
(root / "child.pid").write_text(str(os.getpid()))
assert os.environ["RWR_GPU_CASE"] == "fixture"
mode = sys.argv[1]
def event(*fields):
    with (root / "events.tsv").open("a", encoding="utf-8") as log:
        print(*fields, sep="\t", file=log)
def wait_for(name):
    while not (root / name).exists():
        if (root / "STOP").exists():
            sys.exit(1)
        time.sleep(0.005)
def wait_for_go(seq, kind="request"):
    event(kind, seq, "Vulkan", 0x10DE, 0x2C05, "0000:01:00.0", "NVIDIA test", "pilot")
    wait_for(f"go-{seq}")
if mode.startswith("bounded"):
    assert os.environ["RWR_GPU_QUEUE_DEPTH"] == "2"
    wait_for_go(1, "timing2")
    event("frame", 1, 3)
    event("boundary", 1, "before", 3)
    wait_for("sampled-1-before")
    if mode != "bounded-missing":
        event("queue", 1, 15, 14 if mode == "bounded-pending" else 15, 2, 6, 2, 101, 8)
    final = 16 if mode == "bounded-mismatch" else 15
    event("frame", 1, final)
    event("boundary", 1, "after", final)
    wait_for("sampled-1-after")
    sys.exit(0)
wait_for_go(1)
event("frame", 1, 1)
if mode.startswith("timed"):
    wait_for_go(2, "timing")
    event("frame", 2, 21)
    if mode == "timed-no-readings":
        sys.exit(0)
    event("boundary", 2, "before", 21)
    wait_for("sampled-2-before")
    event("frame", 2, 31)
    if mode != "timed-no-after":
        event("boundary", 2, "after", 31)
        wait_for("sampled-2-after")
elif mode == "success":
    wait_for_go(2)
    event("frame", 2, 21)
elif mode == "failure":
    sys.exit(7)
elif mode == "hung":
    subprocess.Popen([sys.executable, "-B", "-c", '''
import os, time
from pathlib import Path
path = Path(os.environ["RWR_GPU_GUARD"]) / "heartbeat"
for tick in range(500):
    path.write_text(str(tick))
    time.sleep(0.02)
'''])
    time.sleep(10)
else:
    for i in range(2, 501):
        if (root / "STOP").exists():
            (root / "cooperative").touch()
            sys.exit(1)
        if mode == "busy":
            event("frame", 1, i)
        time.sleep(0.02)
"""


class PolicyTests(unittest.TestCase):
    def test_process_memory_counts_only_exact_pid_across_adapters(self):
        counters = [
            ("pid_12_luid_a_phys_0", 0, 100),
            ("pid_12_luid_b_phys_0", 1, 200),
            ("pid_123_luid_a_phys_0", 0, 900),
        ]
        self.assertEqual(process_total(12, counters), 300)
        self.assertIsNone(process_total(1, counters))
        with self.assertRaises(OSError):
            process_total(12, [])
        with self.assertRaises(OSError):
            process_total(12, [*counters, ("pid_12_luid_c_phys_0", 2, 0)])

    def test_nvidia_csv_and_unique_adapter(self):
        line = "GPU-test, 00000000:01:00.0, 0x2C0510DE, NVIDIA test, 1, 16000, 2000, 14000, 100"
        with patch("telemetry.subprocess.run") as run:
            run.return_value.stdout = line
            self.assertEqual(nvidia(), [GPU])
            run.return_value.stdout = line.replace("14000", "[N/A]")
            with self.assertRaises(ValueError):
                nvidia()
        monitor = Monitor(query=lambda: [GPU])
        monitor.sample()
        monitor.match(0x10DE, 0x2C05, "", "dx12")
        with self.assertRaises(Stop):
            monitor.match(0x10DE, 0x2C05, "0000:02:00.0", "vulkan")
        with self.assertRaises(Stop):
            monitor.match(0x8086, 0x2C05, "", "dx12")

    def test_two_identical_cards_require_bus_identity(self):
        other = replace(GPU, uuid="GPU-2", bus="00000000:02:00.0")
        def query():
            return [GPU, other]
        with self.assertRaises(Stop):
            Monitor(query=query).sample()
        monitor = Monitor(GPU.uuid, query)
        monitor.sample()
        with self.assertRaises(Stop):
            monitor.match(0x10DE, 0x2C05, "", "vulkan")
        with self.assertRaises(Stop):
            monitor.match(0x10DE, 0x2C05, "0000:01:00.0", "dx12")
        monitor.match(0x10DE, 0x2C05, "0000:01:00.0", "vulkan")

    def test_stale_and_missing(self):
        with patch("telemetry.monotonic", side_effect=[0, 1.1]), self.assertRaises(Stop):
            Monitor(query=lambda: [GPU]).sample()
        with self.assertRaises(Stop):
            Monitor(query=list).sample()

    def test_small_adapter_resize_overlap_and_reserved_memory(self):
        small = replace(GPU, total=4096, used=1024, free=3072)
        self.assertFalse(Budget(1024).check(small, preflight=True))
        with self.assertRaises(Stop):
            Budget(1024, resize=1).check(small, preflight=True)
        with self.assertRaises(Stop):
            Budget(256).check(replace(small, free=2047))

    def test_warning_and_absolute_limit(self):
        self.assertFalse(Budget(1).check(GPU))  # 100% busy is fine.
        self.assertTrue(Budget(1).check(replace(GPU, used=12000, free=4000)))
        with self.assertRaises(Stop):
            Budget(1).check(replace(GPU, used=13600, free=2400))
        with self.assertRaises(ValueError):
            Budget(-1)
        with self.assertRaises(ValueError):
            Timing(stall=float("nan"))


class SupervisorTests(unittest.TestCase):
    def setUp(self):
        self.memory = self.enterContext(patch("supervise.dedicated_bytes", return_value=None))
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.output = Path(tmp.name) / "run"

    def trial(self, mode="success", query=lambda: [GPU], timing=FAST, backend="vulkan",
              *, test_stop_growth_mib=None, queue_depth=1):
        return Run(self.output, "fixture", backend, [sys.executable, "-B", "-c", CHILD, mode],
                   Budget(256), Monitor(query=query), timing, test_stop_growth_mib=test_stop_growth_mib,
                   queue_depth=queue_depth)

    def result(self):
        return json.loads((self.output / "result.json").read_text(encoding="utf-8"))

    def test_two_frame_pacing_records_final_drain(self):
        self.trial("bounded", queue_depth=2).run()
        report = self.result()
        self.assertEqual(report["pacing"], "bounded-2")
        self.assertEqual(report["queue"], {
            "submitted": 15, "completed": 15, "peak_depth": 2, "oldest_waits": 6,
            "drains": 2, "oldest_us": 101, "drain_us": 8,
        })
        self.assertTrue(report["recovered"])

    def test_bounded_trial_requires_matching_runner_and_drained_frames(self):
        for mode in ("success", "bounded-missing", "bounded-pending", "bounded-mismatch"):
            with self.subTest(mode=mode):
                self.output = self.output.parent / mode
                with self.assertRaisesRegex(Stop, "queue"):
                    self.trial(mode, queue_depth=2).run()
                self.assertNotIn("after", self.result()["boundaries"])
                self.assertTrue(self.result()["recovered"])

    def test_legacy_zero_exit_without_handshake_is_rejected(self):
        case = self.trial()
        case.command = [sys.executable, "-B", "-c", "print('legacy')"]
        with self.assertRaisesRegex(Stop, "Legacy binaries"):
            case.run()
        self.assertEqual(self.result()["exit_code"], 0)
        self.assertTrue(self.result()["recovered"])

    def test_cli_records_the_case_and_raw_streams(self):
        (ROOT / "target").mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=ROOT / "target") as tmp:
            out = Path(tmp) / "fixture"
            args = [
                "supervise.py", "--output", str(out), "--case", "fixture", "--backend", "vulkan",
                "--peak-mib", "256", "--resize-mib", "64", "--",
                sys.executable, "-B", "-c", CHILD, "success",
            ]
            with patch.object(sys, "argv", args), patch(
                    "supervise.Monitor", return_value=Monitor(query=lambda: [GPU])):
                main()
            report = json.loads((out / "result.json").read_text(encoding="utf-8"))
            self.assertEqual(report["budget_mib"]["resize"], 64)
            self.assertEqual(report["case"], "fixture")
            self.assertEqual(report["command"][-1], "success")
            self.assertEqual(report["request"], 2)
            self.assertEqual(report["idle_adapter"]["uuid"], GPU.uuid)
            for name in ("stdout.log", "stderr.log", "telemetry.jsonl", "events.tsv"):
                self.assertTrue((out / name).is_file())

    def test_success_and_no_reuse(self):
        run = self.trial()
        run.run()
        report = self.result()
        self.assertEqual(report["last_frame"], 21)
        self.assertEqual(report["exit_code"], 0)
        self.assertTrue(report["recovered"])
        self.assertIsNone(report["stop_reason"])
        with self.assertRaises(FileExistsError):
            run.run()

    def test_live_readings_are_fresh_and_bracket_timing(self):
        def query():
            if not (self.output / "go-2").exists() or (self.output / "sampled-2-after").exists():
                return [GPU]
            # The live values fit even though a second admission would fail.
            growth = 11510 if (self.output / "sampled-2-before").exists() else 11500
            return [replace(GPU, used=GPU.used + growth, free=GPU.free - growth)]

        self.trial("timed", query).run()
        result = self.result()
        self.assertEqual(result["boundaries"], {
            "before": {"request": 2, "frame": 21, "used_mib": 13500, "free_mib": 2500},
            "after": {"request": 2, "frame": 31, "used_mib": 13510, "free_mib": 2490},
        })
        rows = (self.output / "telemetry.jsonl").read_text(encoding="utf-8").splitlines()
        self.assertEqual([(r["phase"], r["frame"], r["used"]) for r in map(json.loads, rows)
                          if r["phase"] in ("before", "after")],
                         [("before", 21, 13500), ("after", 31, 13510)])
        self.assertTrue(result["recovered"])

    def test_missing_live_readings_reject_clean_exit(self):
        for mode in ("timed-no-readings", "timed-no-after"):
            with self.subTest(mode=mode):
                self.output = self.output.parent / mode
                with self.assertRaisesRegex(Stop, "Missing synchronised"):
                    self.trial(mode).run()
                self.assertEqual(self.result()["exit_code"], 0)

    def test_boundary_requires_current_request_and_advancing_frames(self):
        run = self.trial()
        run.timing_request = run.request = 2
        run.record_frame(["frame", "2", "21"])
        for event in ("1 before 21", "2 before 20", "2 after 21", "2 unknown 21"):
            with self.subTest(event=event), self.assertRaises(Stop):
                run.boundary_phase(["boundary", *event.split()])
        run.boundaries["before"] = {"frame": 21}
        for phase in ("before", "after"):
            with self.subTest(phase=phase), self.assertRaises(Stop):
                run.boundary_phase(["boundary", "2", phase, "21"])

    def test_no_acknowledgement_on_unsafe_or_missing_telemetry(self):
        for failure, reason in (([HOT], "VRAM limit"), ([], "telemetry")):
            with self.subTest(reason=reason):
                self.output = self.output.parent / reason

                def query():
                    if (self.output / "sampled-2-before").exists() and not (self.output / "STOP").exists():
                        return failure
                    return [GPU]

                with self.assertRaisesRegex(Stop, reason):
                    self.trial("timed", query).run()
                self.assertFalse((self.output / "sampled-2-after").exists())
                self.assertEqual(list(self.result()["boundaries"]), ["before"])
                self.assertTrue(self.result()["recovered"])

    def test_exclusive_until_recovery(self):
        lock = self.output.parent / "guard.lock"
        with exclusive(lock), self.assertRaises(OSError), exclusive(lock):
            self.fail("Overlapping supervisor acquired the lock")
        with exclusive(lock):
            self.assertTrue(lock.exists())

    def test_preflight_refusal_never_launches(self):
        with self.assertRaises(Stop):
            self.trial(query=lambda: [HOT]).run()
        self.assertFalse((self.output / "stdout.log").exists())
        self.assertIsNone(self.result()["exit_code"])

    def test_wrong_backend_never_granted(self):
        with self.assertRaisesRegex(Stop, "backend"):
            self.trial(backend="dx12").run()
        self.assertFalse((self.output / "go-1").exists())

    def test_admission_is_rechecked_before_next_case(self):
        # Below the live limit, but the next allocation would cross it.
        def query():
            if (self.output / "go-1").exists() and not (self.output / "STOP").exists():
                return [replace(GPU, used=13500, free=2500)]
            return [GPU]
        with self.assertRaisesRegex(Stop, "preflight"):
            self.trial(query=query).run()
        self.assertTrue((self.output / "go-1").exists())
        self.assertFalse((self.output / "go-2").exists())

    def test_pressure_requests_clean_stop_and_records_peak(self):
        def query():
            return [HOT if (self.output / "go-1").exists() and not (self.output / "STOP").exists() else GPU]
        with self.assertRaisesRegex(Stop, "VRAM limit"):
            self.trial("busy", query).run()
        self.assertTrue((self.output / "cooperative").exists())
        self.assertEqual(self.result()["peak_used_mib"], HOT.used)
        self.assertTrue(self.result()["recovered"])

    def test_controlled_stop_waits_for_progress_and_recovers(self):
        elevated = replace(GPU, used=GPU.used + 32, free=GPU.free - 32)

        def query():
            # Rise before admission and recover when the stop file appears.
            return [elevated if run.monitor.previous and not (self.output / "STOP").exists() else GPU]

        run = self.trial("busy", query, test_stop_growth_mib=32)
        with self.assertRaisesRegex(Stop, "Test VRAM growth limit reached"):
            run.run()
        result = self.result()
        self.assertGreaterEqual(result["last_frame"], 1)
        self.assertEqual(result["test_stop_growth_mib"], 32)
        self.assertTrue((self.output / "cooperative").exists())
        self.assertTrue(result["recovered"])

    def test_controlled_stop_cannot_report_success_if_missed(self):
        with self.assertRaises(ValueError):
            self.trial(test_stop_growth_mib=0)
        with self.assertRaisesRegex(Stop, "without triggering"):
            self.trial(test_stop_growth_mib=32).run()
        self.assertEqual(self.result()["exit_code"], 0)

    def test_controlled_stop_preserves_normal_admission(self):
        # Below 85% now, above it once the declared peak is included.
        tight = replace(GPU, used=13500, free=2500)
        with self.assertRaisesRegex(Stop, "preflight"):
            self.trial(query=lambda: [tight], test_stop_growth_mib=32).run()
        self.assertFalse((self.output / "stdout.log").exists())

    def test_lost_monitor_records_failed_recovery(self):
        def query():
            return [] if (self.output / "events.tsv").read_bytes().count(b"frame") >= 2 else [GPU]
        with self.assertRaisesRegex(Stop, "telemetry"):
            self.trial("busy", query).run()
        self.assertFalse(self.result()["recovered"])
        self.assertIsNotNone(self.result()["last_frame"])

    def test_recovery_timeout_rejects_success(self):
        def query():
            return [replace(GPU, used=3000, free=13000) if (self.output / "go-1").exists() else GPU]
        with self.assertRaisesRegex(Stop, "did not return"):
            self.trial(query=query).run()
        self.assertFalse(self.result()["recovered"])
        self.assertEqual(self.result()["recovery"]["scope"], "adapter")

    def test_unrelated_board_growth_does_not_fail_process_recovery(self):
        def query():
            if (self.output / "go-1").exists():
                return [replace(GPU, used=GPU.used + 553, free=GPU.free - 553)]
            return [GPU]

        self.memory.side_effect = [512 << 20, None]
        self.trial(query=query).run()
        result = self.result()
        recovery = result["recovery"]
        self.assertTrue(result["recovered"])
        self.assertEqual(recovery["scope"], "process")
        self.assertEqual(recovery["pid"], int((self.output / "child.pid").read_text()))
        self.assertNotEqual(recovery["pid"], result["wrapper_pid"])
        self.assertEqual(recovery["adapter_delta_mib"], 553)
        self.assertIsNone(recovery["remaining_bytes"])
        self.assertEqual([call.args[0] for call in self.memory.call_args_list], [recovery["pid"]] * 2)

    def test_process_recovery_checks_bytes_even_when_board_recovers(self):
        self.memory.return_value = (256 << 20) + 1
        with self.assertRaisesRegex(Stop, "Workload VRAM"):
            self.trial().run()
        self.assertFalse(self.result()["recovered"])

    def test_process_recovery_accepts_exact_limit(self):
        self.memory.side_effect = [512 << 20, 256 << 20]
        self.trial().run()
        self.assertTrue(self.result()["recovered"])

    def test_lost_process_provider_is_not_an_absent_pid(self):
        self.memory.side_effect = [512 << 20, OSError("counter unavailable")]
        with self.assertRaisesRegex(Stop, "Recovery: counter unavailable"):
            self.trial().run()
        self.assertFalse(self.result()["recovered"])

    def test_failure_stops_series(self):
        with self.assertRaisesRegex(Stop, "nonzero exit"):
            self.trial("failure").run()
        self.assertEqual(self.result()["exit_code"], 7)

    def test_deadline_even_with_progress(self):
        with self.assertRaisesRegex(Stop, "deadline"):
            self.trial("busy", timing=replace(FAST, deadline=1.5)).run()

    def test_hung_tree_stops_but_bystander_survives(self):
        other = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(10)"])
        try:
            with self.assertRaisesRegex(Stop, "stalled"):
                self.trial("hung", timing=replace(FAST, stall=1.5)).run()
            heartbeat = self.output / "heartbeat"
            last = heartbeat.read_bytes()
            time.sleep(0.15)
            self.assertEqual(last, heartbeat.read_bytes())
            self.assertIsNone(other.poll())
            self.assertTrue(self.result()["recovered"])
        finally:
            other.terminate()
            other.wait(timeout=5)


if __name__ == "__main__":
    unittest.main()
