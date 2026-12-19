"""Reproduce Plan 18's hardware vs compute visibility comparison twice."""

import argparse
import csv
import os
import subprocess
import sys
from pathlib import Path

from summary import write_report

ROOT = Path(__file__).resolve().parents[2]
SCENES = ("controls", "near", "far", "full", "partial")
SIZES = ("small", "large")
CONTROLS = ("isolated", "hidden", "tied", "front")
FRAMES = ("pause0", "pause1", *(f"play{i:02}" for i in range(1, 13)),
          *(f"orbit{i:02}" for i in range(1, 13)))


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read_rows(path):
    with path.open(encoding="utf-8", newline="") as stream:
        return list(csv.DictReader(stream))


def words(path):
    return memoryview(path.read_bytes()).cast("I")


def slot(owner):
    return (owner - 1) >> 15


def remap(owner, slots):
    if not owner:
        return 0
    return 1 + (slots[slot(owner)] << 15) + ((owner - 1) & 32767)


def check_controls(folder, ext):
    rear, hidden, tied, front = [words(folder / f"{name}.{ext}") for name in CONTROLS]
    require(all((x or y) == z for x, y, z in zip(front, rear, hidden, strict=True)),
            f"Unexpected occlusion in {folder} ({ext})")
    # The last submitted draw wins equal-depth samples, irrespective of slot order.
    last = int(read_rows(folder / "tied.draws")[-1]["slot"])
    front_slot = int(read_rows(folder / "front.draws")[0]["slot"])
    require(all(remap(x, {front_slot: last}) == y for x, y in zip(front, tied, strict=True)),
            f"Unexpected depth tie in {folder} ({ext})")


def roster(path):
    rows = read_rows(path)
    by_entity = {r["entity"]: (int(r["slot"]), int(r["points"])) for r in rows}
    require(len(rows) == len(by_entity) == len({r["slot"] for r in rows}),
            f"Duplicate slot or entity in {path}")
    return by_entity


def same_readbacks(before, after, label, samples):
    # Storage slots can move across processes. Compare by character identity.
    a = roster(before / f"{label}.draws")
    b = roster(after / f"{label}.draws")
    require(a.keys() == b.keys() and all(a[k][1] == b[k][1] for k in a),
            f"Different character rosters at {after / label}")
    slots = {a[k][0]: b[k][0] for k in a}
    for ext in (("bits", "coverage", "ids", "compute") if samples else ("bits",)):
        old, new = (d / f"{label}.{ext}" for d in (before, after))
        if all(i == j for i, j in slots.items()):
            equal = old.read_bytes() == new.read_bytes()
        elif ext in ("bits", "coverage"):
            x, y = old.read_bytes(), new.read_bytes()
            equal = all(x[i*4096:(i+1)*4096] == y[j*4096:(j+1)*4096] for i, j in slots.items())
        else:
            equal = all(remap(x, slots) == y for x, y in zip(words(old), words(new), strict=True))
        require(equal, f"Readback changed at {new}")


def run_case(exe, root, scene, size, previous):
    case = f"{scene}-{size}"
    folder = root / case
    log = root / f"{case}.log"
    print(f"{root.name}  {case}", flush=True)
    with log.open("wb") as stream:
        result = subprocess.run([exe, scene, size, folder], cwd=ROOT, stdout=stream,
                                stderr=subprocess.STDOUT, timeout=120, env={**os.environ, "NO_COLOR": "1"})
    require(result.returncode == 0 and "ERROR " not in log.read_text(errors="replace"),
            f"Probe failed. Check {log}")
    labels = CONTROLS if scene == "controls" else FRAMES
    require({p.stem for p in folder.glob("*.csv")} == set(labels), f"Incomplete run at {folder}")
    if scene == "controls":
        for ext in ("ids", "compute"):
            check_controls(folder, ext)
    else:
        for ext in ("csv", "ids", "bits", "coverage", "compute"):
            require((folder / f"pause0.{ext}").read_bytes() == (folder / f"pause1.{ext}").read_bytes(),
                    f"Paused repeat changed in {folder} ({ext})")
    for label in labels:
        row, = read_rows(folder / f"{label}.csv")
        data = {k: int(v) for k, v in row.items()}
        require(data["diff"] == data["ordering"] + data["edges"] and
                data["silhouette"] == data["empty_ref"] + data["empty_compute"] and
                max(data["missing"], data["extra"]) <= data["diff"] <= data["union"],
                f"Inconsistent counters in {folder / label}")
        if previous:
            same_readbacks(previous / case, folder, label, scene == "controls" or label.startswith("pause"))
        yield {"case": case, "frame": f"{scene}-{label}", **data}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", required=True, type=Path, help="New directory for both passes")
    parser.add_argument("--exe", type=Path, default=ROOT / "target/debug/examples" /
                        ("voxel_visibility.exe" if os.name == "nt" else "voxel_visibility"))
    parser.add_argument("--check-reference", action="store_true",
                        help="Require exact agreement with the recorded RTX 5070 Ti CSV")
    args = parser.parse_args()
    exe = args.exe.resolve(strict=True)
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=False)
    first = out / "first"
    for run in (first, out / "repeat"):
        run.mkdir()
        rows = [row for size in SIZES for scene in SCENES
                for row in run_case(exe, run, scene, size, None if run == first else first)]
        if run == first:
            baseline = rows
        else:
            require(rows == baseline, f"Per-frame counters changed between runs in {out}")
    write_report(out, rows)
    print(f"Verified {len(rows)} frames twice. Open {out / 'index.html'}")
    if args.check_reference:
        saved = read_rows(ROOT / ".agent/plans/ref/7c2/comparison.csv")
        for old, new in zip(saved, rows, strict=True):
            changed = [k for k, v in new.items() if old.get(k) != str(v)]
            require(not changed, f"Recorded baseline differs for {new['case']} {new['frame']} in {changed}")
        print("All counters match the recorded reference.")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.TimeoutExpired) as exc:
        sys.exit(str(exc))
