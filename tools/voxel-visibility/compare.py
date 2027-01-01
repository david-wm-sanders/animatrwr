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


def check_control_masks(folder):
    # Both overlapping characters use the same model. A perfect tie must
    # preserve both copies, while a closer character may only remove points
    # from the one behind it. Entity order can put the front copy in either half.
    rear, hidden, tied, front = [words(folder / f"{name}.candidates") for name in CONTROLS]
    require(tied[:len(front)] == tied[len(front):] == front,
            f"Equal-depth candidates differ in {folder}")
    first, second = hidden[:len(front)], hidden[len(front):]
    back = second if first == front else first
    require((first == front or second == front) and
            all((x & ~y) == 0 for x, y in zip(back, rear, strict=True)) and back != rear,
            f"Unexpected conservative occlusion in {folder}")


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


def mask_rows(folder, row):
    """Check the shader's margin-major bit order and the point union for each frame."""
    label = row["frame"].split("-", 1)[1]
    path = folder / f"{label}.masks"
    submitted = sum(count for _, count in roster(folder / f"{label}.draws").values())
    require((folder / f"{label}.candidates").stat().st_size == submitted * 4,
            f"Incomplete candidate masks at {path}")
    settings = [(m, u) for m in (0, 1, 2, 4) for u in (0, 1, 2, 4, 8, 16)]
    for setting, raw in zip(settings, read_rows(path), strict=True):
        data = {k: int(v) for k, v in raw.items()}
        require((data["margin"], data["ulps"]) == setting and
                data["submitted"] == submitted and data["reference"] == row["unique"] and
                0 <= data["missing"] <= row["missing"] and data["extra"] >= row["extra"] and
                submitted >= data["retained"] == row["unique"] - data["missing"] + data["extra"],
                f"Inconsistent mask counters at {path} for {setting}")
        yield {"case": row["case"], "frame": row["frame"], **data}


def compaction_row(out, mask):
    """The probe checks every bit, remap entry and command against candidate bit 9."""
    case = mask["case"]
    label = mask["frame"].split("-", 1)[1]
    path = Path(case) / f"{label}.draws"
    draws, repeat = (read_rows(out / run / path) for run in ("first", "repeat"))
    # The Rust checks validate first_instance against the current slot.
    # Compare commands in submission order with that slot mapped to its entity.
    def commands(rows):
        return [(d["entity"], int(d["survivors"]) * 6) for d in rows]

    require(commands(draws) == commands(repeat), f"Compacted commands changed at {path}")
    counts = [int(d["points"]) for d in draws]
    kept = [int(d["survivors"]) for d in draws]
    require(mask["missing"] == 0 and sum(kept) == mask["retained"] and
            all(0 <= k <= n for k, n in zip(kept, counts, strict=True)),
            f"Incorrect compacted totals at {path}")
    end = 0
    for draw in sorted(draws, key=lambda d: int(d["remap_start"])):
        start = int(draw["remap_start"])
        require(start >= end, f"Overlapping remap ranges at {path}")
        end = start + int(draw["points"])
    words = sum((n + 31) // 32 for n in counts)
    batches = [(n + 4095) // 4096 for n in counts]
    return {**mask, "commands": len(draws), "empty": kept.count(0),
            "batches": sum(batches), "multi_batch": sum(n > 1 for n in batches),
            "padding_lanes": sum(batches) * 128 - words,
            "mask_bytes": words * 4, "remap_bytes": end * 4, "command_bytes": len(draws) * 20}


def report_masks(out, rows):
    frames = [mask for row in rows for mask in mask_rows(out / "first" / row["case"], row)]
    totals = {}
    for mask in frames:
        key = mask["margin"], mask["ulps"]
        group = totals.setdefault(key, {"margin": key[0], "ulps": key[1], "frames_with_loss": 0})
        group["frames_with_loss"] += int(mask["missing"] > 0)
        for name in ("submitted", "reference", "retained", "missing", "extra"):
            group[name] = group.get(name, 0) + mask[name]
    compacted = [compaction_row(out, m) for m in frames if (m["margin"], m["ulps"]) == (1, 4)]
    require(len(compacted) == len(rows), "Missing compaction frames")
    for name, records in (("masks", frames), ("mask-summary", list(totals.values())),
                          ("compaction", compacted)):
        with (out / f"{name}.csv").open("w", encoding="utf-8", newline="") as stream:
            writer = csv.DictWriter(stream, fieldnames=records[0])
            writer.writeheader()
            writer.writerows(records)
    print(f"Verified {sum(c['commands'] for c in compacted):,} commands and "
          f"{sum(c['retained'] for c in compacted):,} compacted indices per run.")
    passing = [t for t in totals.values() if not t["missing"]]
    require(passing, f"No setting preserved every hardware winner. See {out / 'mask-summary.csv'}")
    best = min(passing, key=lambda t: t["extra"])
    print(f"{len(passing)}/{len(totals)} settings kept every winner. Fewest extra points "
          f"({best['extra']:,}) at {best['margin']}/256 px and {best['ulps']} ULPs.")


def report_redraw(out, rows):
    results = []
    cases = [(r["case"], r["frame"]) for r in rows]
    cases.extend((f"controls-{size}", f"controls-{label}")
                 for size in SIZES for label in ("empty", "restored"))
    for case, frame in cases:
        label = frame.split("-", 1)[1]
        path = Path(case) / f"{label}.redraw"
        data, = read_rows(out / "first" / path)
        require([data] == read_rows(out / "repeat" / path), f"Redraw changed at {path}")
        totals = {k: int(v) for k, v in data.items()}
        if label == "empty":
            require(not any(totals.values()), f"Stale empty view at {path}")
        else:
            require(totals["runs"] > 0 and 0 < totals["pixels"] <= totals["occupied"] <= 4 * totals["pixels"],
                    f"Unexpected coverage at {path}")
        require(totals["owner_diff"] == totals["depth_diff"] == totals["color_diff"] == totals["pixel_diff"] == 0,
                f"Indirect redraw differs from the posed control at {path}")
        results.append({"case": case, "frame": frame, **totals})
    require(any(r["outline_only"] for r in results), "No outline-only points exercised")
    with (out / "redraw.csv").open("w", encoding="utf-8", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=results[0])
        writer.writeheader()
        writer.writerows(results)
    print(f"Verified {len(results)} resolved frames per pass, including empty views. "
          f"{sum(r['runs'] for r in results):,} indirect runs matched posed draws.")


def run_case(exe, root, scene, size, previous, redraw):
    case = f"{scene}-{size}"
    folder = root / case
    log = root / f"{case}.log"
    print(f"{root.name}  {case}", flush=True)
    with log.open("wb") as stream:
        command = [exe, scene, size, folder]
        if redraw:
            command.append("--redraw")
        result = subprocess.run(command, cwd=ROOT, stdout=stream,
                                stderr=subprocess.STDOUT, timeout=120, env={**os.environ, "NO_COLOR": "1"})
    require(result.returncode == 0 and "ERROR " not in log.read_text(errors="replace"),
            f"Probe failed. Check {log}")
    manifest = (folder / "fixture.tsv").read_bytes()
    for other in root.parent.glob("*/*/fixture.tsv"):
        require(other.read_bytes() == manifest, f"Changed fixture at {other}")
    labels = CONTROLS if scene == "controls" else FRAMES
    require({p.stem for p in folder.glob("*.csv")} == set(labels), f"Incomplete run at {folder}")
    if scene == "controls":
        for ext in ("ids", "compute"):
            check_controls(folder, ext)
        check_control_masks(folder)
        if redraw:
            for ext in ("redraw", "ids"):
                require((folder / f"front.{ext}").read_bytes() == (folder / f"restored.{ext}").read_bytes(),
                        f"Foreground changed after empty view in {folder} ({ext})")
    else:
        for ext in ("csv", "ids", "bits", "coverage", "compute", "masks", "candidates", "draws"):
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
            # The probe serialises candidate words by entity, independent of slot allocation.
            for ext in ("masks", "candidates"):
                name = f"{label}.{ext}"
                require((previous / case / name).read_bytes() == (folder / name).read_bytes(),
                        f"Conservative masks changed at {folder / name}")
        yield {"case": case, "frame": f"{scene}-{label}", **data}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", required=True, type=Path, help="New directory for both passes")
    parser.add_argument("--exe", type=Path, default=ROOT / "target/debug/examples" /
                        ("voxel_visibility.exe" if os.name == "nt" else "voxel_visibility"))
    parser.add_argument("--check-reference", action="store_true",
                        help="Require exact agreement with the recorded RTX 5070 Ti CSV")
    parser.add_argument("--redraw", action="store_true",
                        help="Compare unfiltered posed draws with compacted indirect draws")
    args = parser.parse_args()
    exe = args.exe.resolve(strict=True)
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=False)
    first = out / "first"
    for run in (first, out / "repeat"):
        run.mkdir()
        rows = [row for size in SIZES for scene in SCENES
                for row in run_case(exe, run, scene, size, None if run == first else first, args.redraw)]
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
    report_masks(out, rows)
    if args.redraw:
        report_redraw(out, rows)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.TimeoutExpired) as exc:
        sys.exit(str(exc))
