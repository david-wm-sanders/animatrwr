"""Run a frozen sequence of supervised attempts. Only complete groups are reusable.

Compare-LabBench.ps1 supplies ordered pairs and validates the reports. A plan
with Mode=independent supplies singleton groups for a sequence of standalone
cases. Commands always come from the current invocation, never saved state.
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
from dataclasses import asdict
from datetime import datetime, timezone
from pathlib import Path

from process_tree import exclusive
from supervise import ROOT, Run, Timing
from telemetry import Budget, Monitor, Stop

REPORT = ROOT / "scripts/benchmark/SeriesReport.ps1"
VERSION = 1
DRILL_GROWTH_MIB = 32


def utc():
    return datetime.now(timezone.utc).isoformat()


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, allow_nan=False).encode()).hexdigest()


def file_hash(path):
    with Path(path).open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest().upper()


def save(path, value):
    # Same-directory replacement leaves the last complete checkpoint readable
    # even if the machine stops between a child exit and the next checkpoint.
    temp = tempfile.NamedTemporaryFile(dir=path.parent, mode="w", encoding="utf-8", delete=False)
    try:
        with temp:
            json.dump(value, temp, indent=2, allow_nan=False)
            temp.write("\n")
            temp.flush()
            os.fsync(temp.fileno())
        os.replace(temp.name, path)
    finally:
        Path(temp.name).unlink(missing_ok=True)


def identity(reading):
    return {k: reading[k] for k in ("uuid", "driver", "pci_id", "bus", "name", "total")}


def verify_binary(binary):
    if file_hash(binary["Path"]) != binary["SHA256"].upper():
        raise Stop(f"Executable changed: {binary['Path']}")


def validate_plan(plan, test_stop_at=None):
    if plan["Backend"] not in ("vulkan", "dx12"):
        raise Stop("Unsupported graphics backend")
    paired = plan["Mode"] == "lab"
    if not paired and plan["Mode"] != "independent":
        raise Stop("Unknown series mode")
    depth = plan.get("QueueDepth", 1)
    if type(depth) is not int or depth not in (1, 2) or (not paired and depth != 1):
        raise Stop("Only LAB BENCH supports queue depth two")
    groups = plan["Groups"]
    if not groups or len({group["Id"] for group in groups}) != len(groups):
        raise Stop("Expected unique ordered groups")
    labels = set()
    checked = set()
    for group in groups:
        if len(group["Runs"]) != (2 if paired else 1):
            raise Stop("Incomplete group")
        for job in group["Runs"]:
            label = job["Label"]
            case = job.get("Case", label)
            if (not label or label in labels or not case
                    or any(c in label or c in case for c in "\r\n\t")):
                raise Stop("Missing, duplicate or invalid case label")
            labels.add(label)
            binary = job["Binary"]
            key = (binary["Path"], binary["SHA256"])
            if key not in checked:
                verify_binary(binary)
                checked.add(key)
    if test_stop_at is not None and (not paired or test_stop_at not in labels):
        raise Stop("Recovery drill requires an exact LAB BENCH job label from the dry run")


def bounded_evidence(queue, metrics, stderr):
    # The report parser already checks sample counts against Quick or Standard.
    # Each measured state waits for N-1 old frames and drains the final frame.
    states = ("playing", "paused")
    waits = sum(metrics[state]["samples"] - 1 for state in states)
    if queue["oldest_waits"] != waits or queue["drains"] != len(states):
        raise Stop("Queue waits or drains do not match the measured states")
    totals = {}
    for state in states:
        lines = re.findall(rf"^LAB BENCH bounded {state} frames=(\d+) elapsed_us=(\d+)$",
                           stderr, re.MULTILINE)
        if len(lines) != 1 or int(lines[0][0]) != metrics[state]["samples"] or int(lines[0][1]) <= 0:
            raise Stop(f"Missing or invalid bounded timing total for {state}")
        totals[state] = int(lines[0][1])
    return {**queue, "elapsed_us": totals}


class LabReports:
    def __init__(self, shell):
        self.command = [shell, "-NoProfile", "-NonInteractive", "-File", str(REPORT)]

    def validate(self, directory, first):
        args = [*self.command, "-Directory", str(directory)]
        if first:
            args.extend(["-First", str(first)])
        subprocess.run(args, check=True, timeout=30)
        return json.loads((directory / "parsed.json").read_text(encoding="utf-8"))

    def publish(self, root):
        subprocess.run([*self.command, "-Root", str(root)], check=True, timeout=120)


class Series:
    def __init__(self, root, plan, monitor, reports=None):
        self.root = root
        self.manifest = root / "comparison.json"
        self.plan = plan
        self.groups = plan["Groups"]
        self.queue_depth = plan.get("QueueDepth", 1)
        self.pacing = "serial" if self.queue_depth == 1 else "bounded-2"
        self.budget = Budget(**plan["Budget"])
        self.timing = Timing(deadline=300)
        self.monitor = monitor
        self.reports = reports
        self.first = None
        self.accepted = 0
        if (plan["Mode"] == "lab") != (reports is not None):
            raise Stop("LAB BENCH pairs require report validation")

    def checkpoint(self):
        save(self.manifest, {**self.state, "Digest": digest(self.state)})

    def conditions(self):
        return {
            "WorkingDirectory": str(Path.cwd()), "Pacing": self.pacing,
            "Adapter": identity(asdict(self.monitor.sample())), "Timing": asdict(self.timing),
            "Budget": asdict(self.budget),
            "EnvironmentHashes": {key: digest(value) for key, value in os.environ.items()
                                  if key.startswith(("WGPU_", "RWR_")) and key != "WGPU_BACKEND"},
        }

    def restore(self, conditions):
        state = json.loads(self.manifest.read_text(encoding="utf-8"))
        if state.pop("Digest", None) != digest(state) or state["Version"] != VERSION:
            raise Stop("Invalid comparison manifest or unsupported version")
        if state["Plan"] != self.plan or state["Conditions"] != conditions:
            raise Stop("Comparison conditions changed. Start a new series")
        # Validate the ordered prefix before opening a new session. A crash can
        # leave a validated first side, but never splice it into the next pair.
        for number, attempt in enumerate(state["Attempts"], 1):
            if (attempt["Number"] != number or attempt["Index"] != self.accepted
                    or self.accepted >= len(self.groups)):
                raise Stop("Duplicate or out-of-order attempt")
            group = self.groups[self.accepted]
            if attempt["Group"] != group["Id"] or not 1 <= attempt["Session"] <= len(state["Sessions"]):
                raise Stop("Attempt identity changed")
            runs = attempt["Runs"]
            if attempt["Status"] == "running":
                attempt["Status"] = "interrupted"
            if attempt["Status"] in ("interrupted", "failed"):
                continue
            if attempt["Status"] != "accepted" or len(runs) != len(group["Runs"]):
                raise Stop("Invalid accepted group")
            for side, (job, entry) in enumerate(zip(group["Runs"], runs, strict=True)):
                directory = self.attempt_dir(number, side)
                if (entry["Directory"] != directory.name or entry["Label"] != job["Label"]
                        or entry["Side"] != job.get("Side") or entry["Status"] != "validated"
                        or self.evidence(directory) != entry["Evidence"]):
                    raise Stop(f"Missing or changed evidence in {directory}")
                self.first = self.first or directory
            self.accepted += 1
        if (state["Status"] == "complete") != (self.accepted == len(self.groups)):
            raise Stop("Completion state disagrees with accepted groups")
        self.state = state

    def attempt_dir(self, number, side):
        return self.root / f"attempt-{number:04d}-{side + 1}"

    def evidence(self, directory):
        files = ["command.json", "stdout.log", "stderr.log", "events.tsv",
                 "result.json", "telemetry.jsonl"]
        if self.reports:
            files.append("parsed.json")
        return {name: file_hash(directory / name) for name in files}

    def execute(self, job, entry, directory):
        if directory.exists():
            raise Stop(f"Refusing to overwrite existing attempt {directory}")
        binary = job["Binary"]
        verify_binary(binary)
        backend = self.plan["Backend"]
        command = [str(Path(binary["Path"]).resolve(strict=True)), *job["Arguments"]]
        record = {**job, "Backend": backend, "QueueDepth": self.queue_depth, "StartedUtc": utc(),
                  "WorkingDirectory": str(Path.cwd()), "ExitCode": None}
        # Repeated independent trials can share an RWR_GPU_CASE selector
        # while keeping a unique label and directory for each repetition.
        selector = job.get("Case", job["Label"])
        drill = self.state["Sessions"][-1].get("TestStopAt") == job["Label"]
        case = Run(directory, selector, backend, command, self.budget, self.monitor, self.timing,
                   queue_depth=self.queue_depth,
                   test_stop_growth_mib=DRILL_GROWTH_MIB if drill else None)
        try:
            case.run()
        finally:
            if directory.is_dir():
                record["ExitCode"] = case.result["exit_code"]
                save(directory / "command.json", record)
                entry["Observed"] = {key: case.result.get(key) for key in (
                    "idle_adapter", "adapter", "backend", "pacing", "last_frame",
                    "exit_code", "recovered", "recovery", "stop_reason", "peak_used_mib")}
        result = case.result
        if (result["exit_code"] != 0 or result["stop_reason"] or result["recovered"] is not True
                or not result["last_frame"] or result["backend"] != backend or result["pacing"] != self.pacing
                or identity(result["idle_adapter"]) != self.state["Conditions"]["Adapter"]):
            raise Stop("Incomplete workload, changed device or failed recovery")
        if self.reports:
            if (result.get("last_case") != selector or not result.get("timing_request")
                    or set(result["boundaries"]) != {"before", "after"}):
                raise Stop("Missing supervised timing handshake. Legacy builds are unsupported")
            report = self.reports.validate(directory, self.first)
            if self.queue_depth == 2:
                entry["Observed"]["queue"] = bounded_evidence(
                    result["queue"], report["Metrics"],
                    (directory / "stderr.log").read_text(encoding="utf-8"))
            entry["Observed"].update({k: report[k] for k in (
                "Display", "Package", "Rotation", "Renderer", "Points")})
        entry.update(Status="validated", Evidence=self.evidence(directory))
        self.first = self.first or directory

    def attempt(self, index):
        group = self.groups[index]
        attempts = self.state["Attempts"]
        number = len(attempts) + 1
        attempt = {"Number": number, "Index": index, "Group": group["Id"],
                   "Session": len(self.state["Sessions"]), "Status": "running", "Runs": []}
        attempts.append(attempt)
        try:
            for side, job in enumerate(group["Runs"]):
                directory = self.attempt_dir(number, side)
                entry = {"Directory": directory.name, "Label": job["Label"],
                         "Side": job.get("Side"), "Status": "running"}
                attempt["Runs"].append(entry)
                self.checkpoint()
                print(f"Running {job['Label']} in {directory.name}", flush=True)
                self.execute(job, entry, directory)
            attempt["Status"] = "accepted"
            self.accepted += 1
        except (Exception, KeyboardInterrupt) as exc:
            attempt["Status"] = "failed"
            entry["Status"] = "failed"
            attempt["Error"] = str(exc) or type(exc).__name__
            self.state["Status"] = "partial"
            self.checkpoint()
            raise
        if self.accepted == len(self.groups):
            self.state["Status"] = "complete"
        self.checkpoint()

    def run(self, resume=False, *, test_stop_at=None):
        validate_plan(self.plan, test_stop_at)
        if resume and test_stop_at is not None:
            raise Stop("A recovery drill requires a fresh series")
        if not resume and self.root.exists():
            raise FileExistsError(f"Choose a fresh output directory or resume {self.manifest}")
        conditions = self.conditions()
        if resume:
            self.restore(conditions)
        else:
            self.root.mkdir(parents=True, exist_ok=False)
            self.state = {"Version": VERSION, "Plan": self.plan, "Conditions": conditions,
                          "Status": "running", "Sessions": [], "Attempts": []}
        session = {"StartedUtc": utc(), "Resume": resume, "Retained": self.accepted}
        # The drill can only reject an attempt. Never change the workload
        # or the real resource limits when replaying the interrupted pair.
        if test_stop_at is not None:
            session["TestStopAt"] = test_stop_at
        self.state["Sessions"].append(session)
        if self.accepted < len(self.groups):
            self.state["Status"] = "running"
        self.checkpoint()
        try:
            for index in range(self.accepted, len(self.groups)):
                self.attempt(index)
        finally:
            session["EndedUtc"] = utc()
            self.checkpoint()
            if self.reports:
                self.reports.publish(self.root)
        print(f"Accepted {self.accepted} groups in {self.root}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--plan", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--shell", default="pwsh")
    start = parser.add_mutually_exclusive_group()
    start.add_argument("--resume", action="store_true")
    start.add_argument("--test-stop-at", metavar="LABEL", help="Recovery drill on one LAB BENCH job")
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()
    root = args.output.resolve()
    if (ROOT / "target").resolve() not in root.parents:
        parser.error("choose a directory below target/")
    plan = json.loads(args.plan.read_text(encoding="utf-8-sig"))
    reports = LabReports(args.shell) if plan["Mode"] == "lab" else None
    if reports:
        os.environ.pop("RUST_LOG", None)
    series = Series(root, plan, Monitor(plan.get("GpuUuid") or None), reports)
    if args.dry_run:
        validate_plan(plan, args.test_stop_at)
        if args.resume:
            # Offline preview checks stored evidence. Live device identity
            # and memory admission are always checked again on real resume.
            saved = json.loads(series.manifest.read_text(encoding="utf-8"))
            series.restore(saved["Conditions"])
            print(f"Would retain {series.accepted} groups, pending live environment checks")
        elif root.exists():
            raise Stop("Choose a fresh directory or supply --resume")
        print(f"Dry run, {plan['Backend']}, {series.pacing}, {series.budget}")
        if args.test_stop_at:
            print(f"Recovery drill: reject {args.test_stop_at} at {DRILL_GROWTH_MIB} MiB growth")
        for group in series.groups[series.accepted:]:
            for job in group["Runs"]:
                print(job["Label"], job["Binary"]["Path"], json.dumps(job["Arguments"]))
        return
    with exclusive(ROOT / "target" / "gpu-benchmark.lock"):
        series.run(args.resume, test_stop_at=args.test_stop_at)


if __name__ == "__main__":
    try:
        main()
    except (Stop, OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as exc:
        sys.exit(f"Stopped: {exc}")
