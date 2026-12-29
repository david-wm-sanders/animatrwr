"""Supervise one opt-in benchmark case. Stop the series on any nonzero exit."""

import argparse
import json
import math
import os
import subprocess
import sys
import time
from dataclasses import asdict, dataclass
from datetime import datetime, timezone
from pathlib import Path

from process_memory import dedicated_bytes
from process_tree import exclusive, launch
from telemetry import Budget, Monitor, Stop

ROOT = Path(__file__).resolve().parents[2]
RECOVERY_MIB = 256


@dataclass(frozen=True)
class Timing:
    interval: float = 0.25
    stall: float = 15
    deadline: float = 180
    grace: float = 2
    recovery: float = 10

    def __post_init__(self):
        if not all(math.isfinite(t) and t > 0 for t in asdict(self).values()):
            raise ValueError("All deadlines must be finite and positive")


class Run:
    def __init__(self, directory, case, backend, command, budget, monitor, timing=Timing(),
                 *, test_stop_growth_mib=None, queue_depth=1):
        if queue_depth not in (1, 2):
            raise ValueError("Only serial and two-frame pacing are supported")
        self.queue_depth = queue_depth
        if test_stop_growth_mib is not None and test_stop_growth_mib <= 0:
            raise ValueError("Test stop growth must be positive")
        self.test_stop_growth_mib = test_stop_growth_mib
        self.directory = directory.resolve()
        self.command = command
        self.case = case
        self.budget = budget
        self.monitor = monitor
        self.timing = timing
        self.backend = backend
        self.timing_request = None
        self.boundaries = {}
        self.recovery = {"scope": "adapter", "limit_mib": RECOVERY_MIB}
        self.result = {
            "case": case, "backend": backend, "command": command, "budget_mib": asdict(budget),
            "timing_seconds": asdict(timing), "pacing": "serial" if queue_depth == 1 else "bounded-2",
            "peak_used_mib": 0,
            "last_frame": None, "stop_reason": None, "exit_code": None, "recovered": None,
            "test_stop_growth_mib": test_stop_growth_mib,
            "boundaries": self.boundaries,
            "recovery": self.recovery,
            "settings": {key: os.environ[key] for key in (
                "RWR_CAMERA_HDR", "RWR_SURFACE_GPU"
            ) if key in os.environ},
        }
        self.request = 0
        self.progress = 0
        self.warned = False

    def sample(self, phase):
        gpu = self.monitor.sample()
        self.result["peak_used_mib"] = max(self.result["peak_used_mib"], gpu.used)
        row = {
            **asdict(gpu), "phase": phase, "utc": datetime.now(timezone.utc).isoformat(),
            "elapsed_s": time.monotonic() - self.start, "request": self.request,
            "frame": self.result["last_frame"],
        }
        with (self.directory / "telemetry.jsonl").open("a", encoding="utf-8") as log:
            log.write(json.dumps(row) + "\n")
        if phase != "recovery" and self.budget.check(gpu) and not self.warned:
            self.warned = True
            print(f"Warning: {gpu.used} of {gpu.total} MiB dedicated memory used", file=sys.stderr)
        return gpu

    def identify_workload(self):
        # Only trust disappearance after seeing a live counter for this PID.
        # Probe at admission, outside the measured window, and retry on the
        # next request if the driver has not published the instance yet.
        if self.recovery["scope"] == "process":
            return
        try:
            pid = int((self.directory / "workload.pid").read_text(encoding="ascii"))
            used = dedicated_bytes(pid)
        except OSError as error:
            self.recovery["fallback"] = str(error)
            return
        if not used:
            self.recovery["fallback"] = "No live dedicated memory counter for workload"
            return
        self.recovery.pop("fallback", None)
        self.recovery.update(scope="process", pid=pid, observed_bytes=used)

    def admit(self, fields, gpu):
        kind, sequence, backend, vendor, device, bus, name, label = fields
        if (kind == "timing2") != (self.queue_depth == 2):
            raise Stop("Child does not support the requested queue depth")
        if self.timing_request is not None:
            raise Stop("Unexpected admission after timing began")
        if int(sequence) != self.request + 1 or backend.lower() != self.backend:
            raise Stop("Unexpected case sequence or graphics backend")
        self.monitor.match(int(vendor), int(device), bus, self.backend)
        self.budget.check(gpu, preflight=True)
        self.identify_workload()
        self.request += 1
        if kind in ("timing", "timing2"):
            self.timing_request = self.request
            self.result["timing_request"] = self.request
        self.progress = 0
        self.result.update(adapter=name, last_case=label, request=self.request, last_frame=None)
        (self.directory / f"go-{self.request}").touch(exist_ok=False)

    def record_frame(self, fields):
        _, sequence, frame = fields
        if ("after" in self.boundaries or not self.request
                or int(sequence) != self.request or int(frame) <= self.progress):
            raise Stop("Invalid frame progress")
        self.progress = int(frame)
        self.result["last_frame"] = self.progress

    def record_queue(self, fields):
        _, sequence, *counters = fields
        if (self.queue_depth != 2 or int(sequence) != self.timing_request
                or "queue" in self.result or set(self.boundaries) != {"before"}):
            raise Stop("Unexpected queue summary")
        submitted, completed, peak, waits, drains, oldest_us, drain_us = map(int, counters)
        if (submitted != completed or peak != 2 or not 0 < drains <= waits
                or waits + drains > completed or min(oldest_us, drain_us) < 0):
            raise Stop("Invalid queue depth, waits or final drain")
        self.result["queue"] = {
            "submitted": submitted, "completed": completed, "peak_depth": peak,
            "oldest_waits": waits, "drains": drains, "oldest_us": oldest_us, "drain_us": drain_us,
        }

    def boundary_phase(self, fields):
        _, sequence, phase, frame = fields
        if (int(sequence) != self.timing_request or not self.progress
                or int(frame) != self.progress):
            raise Stop("Memory boundary does not match the active timing frame")
        expected = "after" if "before" in self.boundaries else "before"
        if phase != expected or phase in self.boundaries:
            raise Stop("Unexpected memory boundary order")
        if phase == "after" and self.progress <= self.boundaries["before"]["frame"]:
            raise Stop("No completed frames between memory boundaries")
        if (phase == "after" and self.queue_depth == 2
                and self.result.get("queue", {}).get("completed") != self.progress):
            raise Stop("Missing or mismatched queue summary at final drain")
        return phase

    def acknowledge(self, phase, gpu):
        self.boundaries[phase] = {
            "request": self.request, "frame": self.progress,
            "used_mib": gpu.used, "free_mib": gpu.free,
        }
        (self.directory / f"sampled-{self.request}-{phase}").touch(exist_ok=False)

    def watch(self, process, baseline):
        last = time.monotonic()
        previous = last
        with (self.directory / "events.tsv").open("rb") as events:
            while True:
                tick = time.monotonic()
                if tick - previous > 1:
                    raise Stop("Telemetry sampling stalled")
                previous = tick
                code = process.poll()
                # Only consume complete records. The child can be mid-write.
                request = None
                while True:
                    position = events.tell()
                    line = events.readline(4096)
                    if len(line) == 4096:
                        raise Stop("Oversized progress record")
                    if not line.endswith(b"\n"):
                        events.seek(position)
                        break
                    fields = line.decode().rstrip("\r\n").split("\t")
                    if fields[0] in ("request", "timing", "timing2", "boundary") and request is None:
                        request = fields
                    elif fields[0] == "queue" and request is None:
                        self.record_queue(fields)
                    elif fields[0] == "frame" and request is None:
                        self.record_frame(fields)
                        last = tick
                    else:
                        raise Stop("Malformed benchmark progress")
                # Query after the request while the child holds its resources.
                # Check live limits without charging the admission estimate again.
                boundary = request is not None and request[0] == "boundary"
                phase = self.boundary_phase(request) if boundary else "running"
                gpu = self.sample(phase)
                now = time.monotonic()
                if now - self.start >= self.timing.deadline:
                    raise Stop("Elapsed deadline exceeded")
                if now - last >= self.timing.stall:
                    raise Stop("Benchmark stalled")
                # Exercise live shutdown without weakening admission or the real VRAM limit.
                # Require progress so device creation alone cannot satisfy the drill.
                if (self.test_stop_growth_mib is not None and self.progress and code is None
                        and gpu.used - baseline.used >= self.test_stop_growth_mib):
                    raise Stop(f"Test VRAM growth limit reached ({self.test_stop_growth_mib} MiB)")
                if request:
                    if process.poll() is not None:
                        raise Stop("Child exited before supervisor acknowledgement")
                    if boundary:
                        self.acknowledge(phase, gpu)
                    else:
                        self.admit(request, gpu)
                    last = now
                if code is not None:
                    self.result["exit_code"] = code
                    if code == 0 and not self.request:
                        raise Stop("Missing supervisor handshake. Legacy binaries are unsupported")
                    if code != 0 or not self.progress:
                        raise Stop(f"Incomplete workload or nonzero exit ({code})")
                    if self.timing_request is not None and "after" not in self.boundaries:
                        raise Stop("Missing synchronised memory readings")
                    if self.test_stop_growth_mib is not None:
                        raise Stop("Workload finished without triggering the test stop")
                    return
                time.sleep(max(0, self.timing.interval - (time.monotonic() - tick)))

    def recover(self, baseline):
        end = time.monotonic() + self.timing.recovery
        self.result["recovered"] = False
        limit = self.recovery["limit_mib"]
        while True:
            reading = self.sample("recovery")
            delta = reading.used - baseline.used
            self.recovery["adapter_delta_mib"] = delta
            if self.recovery["scope"] == "process":
                # The wrapper and its owned tree have already exited. Only
                # an absent PID in a working provider counts as disappeared.
                used = dedicated_bytes(self.recovery["pid"])
                self.recovery["remaining_bytes"] = used
                recovered = used is None or used <= limit * 1024**2
                failure = f"Workload VRAM did not return within {limit} MiB of zero"
            else:
                recovered = delta <= limit
                failure = f"Adapter VRAM did not return within {limit} MiB of idle"
            if recovered:
                self.result["recovered"] = True
                return
            if time.monotonic() >= end:
                raise Stop(failure)
            time.sleep(self.timing.interval)

    def run(self):
        self.directory.mkdir(parents=True, exist_ok=False)
        (self.directory / "events.tsv").touch()
        self.start = time.monotonic()
        failures = []
        started = False
        try:
            self.result["revision"] = subprocess.check_output(
                ["git", "rev-parse", "HEAD"], text=True, cwd=ROOT, timeout=5).strip()
            baseline = self.sample("idle")
            self.result["idle_adapter"] = asdict(baseline)
            self.budget.check(baseline, preflight=True)
            with launch(self.command, self.directory, self.backend, self.timing.grace,
                        self.case, self.queue_depth) as process:
                started = True
                self.result["wrapper_pid"] = process.pid
                self.watch(process, baseline)
        except (Stop, OSError, ValueError, subprocess.SubprocessError, KeyboardInterrupt) as error:
            failures.append(str(error) or type(error).__name__)
        finally:
            if started:
                self.result["exit_code"] = process.poll()
                try:
                    self.recover(baseline)
                except (Stop, OSError, ValueError, subprocess.SubprocessError) as error:
                    failures.append(f"Recovery: {error}")
            self.result["stop_reason"] = "; ".join(failures) or None
            (self.directory / "result.json").write_text(
                json.dumps(self.result, indent=2) + "\n", encoding="utf-8")
        if failures:
            raise Stop(self.result["stop_reason"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--case", required=True, help="Passed to the workload as RWR_GPU_CASE")
    parser.add_argument("--backend", required=True, choices=["vulkan", "dx12"])
    parser.add_argument("--gpu-uuid")
    parser.add_argument("--queue-depth", type=int, choices=(1, 2), default=1,
                        help="LAB BENCH only: overlap two measured frames, default serial")
    parser.add_argument("--peak-mib", type=int, required=True)
    parser.add_argument("--resize-mib", type=int, required=True)
    parser.add_argument("--reserve-mib", type=int, default=2048)
    parser.add_argument("--test-stop-growth-mib", type=int,
                        help="Shutdown test only. Stop after a completed frame at this rise "
                             "above idle VRAM. Always returns failure.")
    parser.add_argument("--stall", type=float, default=15)
    parser.add_argument("--deadline", type=float, default=180)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    if args.command[:1] != ["--"] or len(args.command) < 2:
        parser.error("supply -- followed by the instrumented executable and arguments")
    output = args.output.resolve()
    if (ROOT / "target").resolve() not in output.parents:
        parser.error("choose a fresh directory below target/")
    command = args.command[1:]
    command[0] = str(Path(command[0]).resolve(strict=True))
    with exclusive(ROOT / "target" / "gpu-benchmark.lock"):
        Run(output, args.case, args.backend, command,
            Budget(args.peak_mib, args.resize_mib, args.reserve_mib), Monitor(args.gpu_uuid),
            Timing(stall=args.stall, deadline=args.deadline),
            test_stop_growth_mib=args.test_stop_growth_mib, queue_depth=args.queue_depth).run()


if __name__ == "__main__":
    try:
        main()
    except (Stop, OSError, ValueError) as exc:
        sys.exit(f"Stopped: {exc}")
