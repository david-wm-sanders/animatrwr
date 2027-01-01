"""Run isolated timing and counter sweeps. Requires Python 3.10+, no packages."""
import argparse
import csv
import hashlib
import json
import math
import os
import re
import statistics
import subprocess
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
EXE = ROOT / "target/release/examples" / ("visibility_sweep.exe" if os.name == "nt" else "visibility_sweep")
DISTANCES = [160, 128, 102, 90, 80, 72, 64, 56, 48, 40, 36, 32, 28, 24, 20, 18, 16, 14, 12, 10, 8, 6]
CUTS = [0, 127, 64, 16]
SIZES = ["800x600", "1920x1080"]
GPU = ["voxel_clear", "voxel_depth", "voxel_mask", "voxel_scan", "main_opaque_pass_3d",
       "standard_draw", "standard_filter", "standard_present"]
COUNTS = ("submitted retained skip_main skip_outline offscreen pixels_main pixels_outline "
          "depth_samples mask_samples early_main early_outline overflow").split()


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT, text=True).strip()


def launch(out, executable, meta, size, mode, cutoff, repeat):
    stem = f"{size}-{mode}-{cutoff}-{repeat}"
    print(stem, flush=True)
    samples = 8 if mode == "counts" else meta["samples"]
    path = out / (stem + ".csv")
    cmd = [str(executable), "--cutoff", str(cutoff), "--mode", mode, "--samples", str(samples),
           "--distances", ",".join(map(str, meta["distances"])), str(path)]
    if size == SIZES[1]:
        cmd.append("--large")
    log = path.with_suffix(".log")
    with log.open("xb") as handle:
        run = subprocess.run(cmd, cwd=ROOT, stdout=handle, stderr=subprocess.STDOUT, timeout=270,
                             env={**os.environ, "RUST_LOG": "info"})
    require(run.returncode == 0, f"{stem} failed, check {log}")
    info = log.read_text(encoding="utf8", errors="replace")
    adapter = re.search(r'AdapterInfo \{ name: "([^"]+)".*?driver_info: "([^"]*)".*?backend: (\w+)', info)
    require(adapter and adapter[3] == "Vulkan", f"Missing Vulkan adapter in {log}")
    require(meta.setdefault("adapter", list(adapter.groups())) == list(adapter.groups()), "Adapter changed")
    meta["runs"].append({
        "file": path.name, "size": size, "mode": mode, "cutoff": cutoff,
        "repeat": repeat, "samples": samples, "command": cmd,
    })
    (out / "manifest.json").write_text(json.dumps(meta, indent=2), encoding="utf8")


def fixture(path, comparison):
    """Reject changed catalogue order, model contents or running keys across launches."""
    data = path.with_suffix(".tsv").read_bytes()
    digest = hashlib.sha256(data).hexdigest()
    require(comparison.setdefault("fixture_sha256", digest) == digest, f"Changed fixture at {path}")
    clip, *models = csv.reader(data.decode().splitlines(), delimiter="\t")
    counts = {name: int(count) for name, count, _ in models}
    require(clip[0] == "running" and int(clip[1]) > 0 and len(counts) == len(models)
            and min(counts.values()) > 0, f"Invalid fixture at {path}")
    return counts["soldier_cowboy_pink"], sum(counts.values())


def collect(path, run, cases, comparison=None):
    """Match delayed results by GPU source tag. Never substitute a neighbouring frame."""
    solo, total = fixture(path, comparison if comparison is not None else run)
    rows = defaultdict(dict)
    with path.open(encoding="utf8") as f:
        reader = csv.reader(f)
        require(next(reader, None) == ["id", "metric", "value"], f"Invalid header in {path}")
        for tag, metric, raw in reader:
            frame = rows[int(tag)]
            if metric in GPU + COUNTS + ["interval", "case", "sweep_id"]:
                require(metric not in frame, f"Duplicate {metric} on {path}, frame {tag}")
                frame[metric] = float(raw)
    samples = run["samples"]
    require(set(rows) == set(range(1, samples * len(cases) + 1)), f"Incomplete frames in {path}")
    mode = run["mode"]
    keys = {"gpu": GPU if run["cutoff"] else ["main_opaque_pass_3d"], "counts": COUNTS, "frames": ["interval"]}[mode]
    for i, case in enumerate(cases):
        frames = [rows[t] for t in range(i * samples + 1, (i + 1) * samples + 1)]
        require(all(f["case"] == i for f in frames), f"Wrong camera for {case}")
        # High draws later. DX12 can report zero ticks for an empty opaque pass.
        # Require the query itself and positive durations for all real voxel work.
        positive = set(keys) if mode != "counts" else set()
        if run["cutoff"]:
            positive.discard("main_opaque_pass_3d")
        valid = [f for f in frames if all(k in f and math.isfinite(f[k]) and f[k] >= 0 for k in keys)
                 and all(f[k] > 0 for k in positive)]
        minimum = {"counts": 4, "gpu": math.ceil(samples * .9), "frames": samples}[mode]
        require(len(valid) >= minimum, f"Missing {mode} data in {path} at {case}: {len(valid)}/{samples}")
        metrics = {k: statistics.median(f[k] for f in valid) for k in keys}
        if mode == "counts":
            require(all(all(f[k] == metrics[k] for k in keys) for f in valid), f"Unstable counts {case}")
            require(metrics.pop("overflow") == 0 and 0 < metrics["retained"] <= metrics["submitted"],
                    f"Invalid counters {case}")
            if case == "partial":
                require(solo < metrics["submitted"] < total, "Expected a partial grid")
            else:
                require(metrics["submitted"] == (total if case == "full" else solo), f"Wrong roster {case}")
        elif mode == "frames":
            metrics["p95"] = sorted(f["interval"] for f in valid)[math.ceil(.95 * len(valid)) - 1]
        else:
            metrics["stages"] = statistics.median(sum(f[k] for k in keys) for f in valid)
        yield case, {**metrics, f"{mode}_samples": len(valid)}


def save_csv(path, records):
    fields = list(dict.fromkeys(key for row in records for key in row))
    with path.open("w", encoding="utf8", newline="") as handle:
        writer = csv.DictWriter(handle, fields)
        writer.writeheader()
        writer.writerows(records)


def report(out, meta):
    cases = meta["distances"] + ["full", "partial"]
    buckets = defaultdict(list)
    runs = []
    for run in meta["runs"]:
        for case, metrics in collect(out / run["file"], run, cases, meta):
            key = run["size"], case, run["cutoff"]
            buckets[key].append(metrics)
            runs.append({**{k: run[k] for k in ("size", "cutoff", "mode", "repeat")}, "case": case, **metrics})
    summary = []
    for size in SIZES:
        for case in cases:
            submitted = {r["submitted"] for cut in CUTS for r in buckets[size, case, cut] if "submitted" in r}
            require(len(submitted) == 1, f"Roster mismatch at {size} {case}")
            for cutoff in CUTS:
                rows = buckets[size, case, cutoff]
                times = [r["interval"] for r in rows if "interval" in r]
                require(len(times) == meta["repeats"] == sum("stages" in r for r in rows)
                        and sum("submitted" in r for r in rows) == int(bool(cutoff)), f"Incomplete {case}")
                data = {k: statistics.median(r[k] for r in rows if k in r) for k in dict.fromkeys(k for r in rows for k in r)}
                if not cutoff:
                    data.update(submitted=next(iter(submitted)), retained=next(iter(submitted)))
                data["retained_pct"] = data["retained"] * 100 / data["submitted"]
                if isinstance(case, int):
                    data["width"] = int(size.split("x")[1]) * 1.5 / (2 * math.tan(math.pi / 8) * case)
                summary.append({
                    "size": size, "case": case, "cutoff": cutoff,
                    "low": min(times), "high": max(times), **data,
                })
    save_csv(out / "runs.csv", runs)
    save_csv(out / "summary.csv", summary)
    payload = {
        "rows": summary, "cases": cases, "sizes": SIZES, "cuts": CUTS,
        "meta": {k: v for k, v in meta.items() if k != "runs"},
    }
    page = (HERE / "report.html").read_text(encoding="utf8")
    (out / "index.html").write_text(page.replace("__SWEEP_DATA__", json.dumps(payload).replace("<", "\\u003c")),
                                    encoding="utf8")
    print(out / "index.html")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--exe", type=Path, default=EXE)
    parser.add_argument("--samples", type=int, default=24)
    parser.add_argument("--repeats", type=int, default=3)
    parser.add_argument("--distances", type=int, nargs="+", default=DISTANCES)
    parser.add_argument("--report-only", action="store_true", help="Rebuild the report from a finished sweep")
    args = parser.parse_args()
    out = args.output.resolve()
    if args.report_only:
        report(out, json.loads((out / "manifest.json").read_text(encoding="utf8")))
        return
    require(1 <= args.repeats and 10 <= args.samples <= 500, "Use at least one repeat and 10–500 samples")
    require(2 <= len(args.distances) <= 128 and args.distances == sorted(set(args.distances), reverse=True)
            and min(args.distances) > 0, "Use 2–128 distinct positive distances, far to near")
    exe = args.exe.resolve()
    binary = hashlib.sha256(exe.read_bytes()).hexdigest()
    meta = {
        "revision": git("rev-parse", "--short", "HEAD"),
        "dirty": bool(git("status", "--porcelain")),
        "workload": "soldier_cowboy_pink, running, paused at 0.35 s, 4x MSAA, GPU wait after each frame",
        "sha256": binary, "samples": args.samples, "repeats": args.repeats,
        "distances": args.distances, "runs": [],
    }
    out.mkdir(parents=True)
    for size in SIZES:
        for mode in ("gpu", "frames", "counts"):
            for i in range(1 if mode == "counts" else args.repeats):
                order = CUTS if i % 2 == 0 else CUTS[::-1]
                for cutoff in order:
                    if cutoff or mode != "counts":
                        launch(out, exe, meta, size, mode, cutoff, i + 1)
                        # Fail early on a missing query feature, shader error or wrong roster.
                        run = meta["runs"][-1]
                        list(collect(out / run["file"], run, args.distances + ["full", "partial"], meta))
    require(hashlib.sha256(exe.read_bytes()).hexdigest() == binary, "Sweep executable changed")
    report(out, meta)


if __name__ == "__main__":
    main()
