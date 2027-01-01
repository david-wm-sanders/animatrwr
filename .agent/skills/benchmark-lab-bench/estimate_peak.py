"""Estimate additional VRAM from comparable supervised runs. Never launches a job."""

import argparse
import json
from pathlib import Path


def estimate(reports):
    conditions = set()
    growth = []
    for path in reports:
        run = json.loads(path.read_text(encoding="utf-8"))
        if (run["exit_code"] != 0 or run["stop_reason"] or run["recovered"] is not True
                or not all(run["boundaries"].get(key) for key in ("before", "after"))):
            raise ValueError(f"Incomplete or rejected run in {path}")
        idle = run["idle_adapter"]
        conditions.add((idle["uuid"], idle["driver"], run["backend"], run["pacing"]))
        delta = run["peak_used_mib"] - idle["used"]
        if delta <= 0 or run["peak_used_mib"] > idle["total"]:
            raise ValueError(f"No usable peak growth in {path}")
        growth.append(delta)
    if len(growth) < 2 or len(conditions) != 1:
        raise ValueError("Select at least two runs on one adapter, driver, backend and pacing")
    peak = max(growth)
    # Sampled board use can miss short spikes. Leave a margin and round up.
    padded = peak + max(512, (peak + 1) // 2)
    return peak, ((padded + 255) // 256) * 256


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="Comparison directory")
    parser.add_argument("patterns", nargs="+", help="Relative glob(s) selecting result.json files")
    args = parser.parse_args()
    reports = set()
    try:
        for pattern in args.patterns:
            matches = {path.resolve() for path in args.root.glob(pattern)}
            if not matches:
                parser.error(f"No matches for {pattern}")
            reports.update(matches)
        peak, estimate_mib = estimate(sorted(reports))
    except (KeyError, OSError, TypeError, ValueError) as error:
        parser.error(str(error))
    print(f"{len(reports)} reports, maximum adapter growth {peak} MiB")
    print(f"Suggested PeakMiB {estimate_mib} before allocation floors and resize overlap")


if __name__ == "__main__":
    main()
