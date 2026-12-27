"""Summarise the Plan 25 hardware_workload fixture, including per-lane ownership."""

import argparse
import csv
import hashlib
import json
import struct
import sys
from collections import Counter
from pathlib import Path


def require(ok, message):
    if not ok:
        raise ValueError(message)


def read_plane(folder, name, samples):
    data = (folder / f"{name}.bin").read_bytes()
    require(len(data) == 4 * samples, f"{folder}: truncated {name} plane")
    require(sys.byteorder == "little", "the capture planes use little-endian u32 words")
    return memoryview(data).cast("I")


def measure(folder, height, samples):
    with (folder / "draws.csv").open(encoding="utf-8") as file:
        draws = list(csv.DictReader(file))
    if folder.name == "twins":
        require(len(draws) == 2 and draws[0]["model"] == draws[1]["model"]
                and draws[0]["time"] != draws[1]["time"], "need two poses of one model")
    if folder.name.startswith("independent-"):
        require(len({draw["time"] for draw in draws}) == len(draws) == 274,
                "every character must have a distinct clip time")
    owners = read_plane(folder, "owners", samples)
    depth = read_plane(folder, "depth", samples)
    counts = Counter(owners)
    occupied = samples - counts.pop(0, 0)
    require(occupied > 0, f"{folder}: no winners")
    # These fixtures keep all billboards strictly inside the depth interval.
    require(all((0 < z < 0x3F800000) if owner else z == 0
                for owner, z in zip(owners, depth)), f"{folder}: invalid reverse depth")
    points = (folder / "points.bin").read_bytes()
    require(len(points) == sum(int(d["points"]) for d in draws) * 12,
            f"{folder}: unexpected number of points")
    records = struct.iter_unpack("<IIf", points)
    widths = []
    hits = Counter()
    classes = Counter()
    winners = set()
    slots = {}
    contributing = set()
    for draw in draws:
        slot = int(draw["slot"])
        require(slot not in slots, f"{folder}: slot reused")
        slots[slot] = draw["actor"]
        for local in range(int(draw["points"])):
            main, outline, width = next(records)
            key = (slot << 15) | (local << 1)
            body = counts.pop(key + 1, 0)
            line = counts.pop(key + 2, 0)
            require(body <= main and line <= outline, f"{folder}: winner without coverage")
            hits["main"] += main
            hits["outline"] += outline
            if width < 0:
                require(main + outline == 0, f"{folder}: covered point classified as clipped")
                classes["clipped"] += 1
                continue
            widths.append(width)
            if body or line:
                classes["both" if body and line else "outline_only" if line else "main_only"] += 1
                winners.add(key)
                contributing.add(slot)
            else:
                classes["hidden" if main or outline else "no_sample"] += 1
    require(not counts, f"{folder}: unknown character or point")
    if folder.name == "twins":
        require(len(contributing) == 2, "both copies must win at least one lane")
    if folder.name.endswith("-main"):
        require(hits["outline"] == 0, f"{folder}: unexpected second layer")
    widths.sort()
    row = {
        "height": height, "scene": folder.name, "draws": len(draws),
        "points": classes.total(), "winners": len(winners),
        **{key: classes[key] for key in ("main_only", "outline_only", "both", "hidden", "clipped", "no_sample")},
        "main_hits": hits["main"], "outline_hits": hits["outline"], "occupied": occupied,
        "overdraw": round(hits.total() / occupied, 3),
        **{f"width_p{p}": round(widths[(len(widths) - 1) * p // 100], 4) for p in (10, 50, 90, 100)},
        "subpixel": sum(w < 1 for w in widths),
        "lost_without_outline": "", "revealed_without_outline": "",
        "changed_lanes": "", "gained_points": "", "lost_points": "",
        "owners_sha256": hashlib.sha256(owners).hexdigest(),
        "depth_sha256": hashlib.sha256(depth).hexdigest(),
        "points_sha256": hashlib.sha256(points).hexdigest(),
        "classification_sha256": "", "clear_sha256": "",
        "draws_sha256": hashlib.sha256((folder / "draws.csv").read_bytes()).hexdigest(),
    }
    return row, (slots, owners, winners)


def classification(classic, main):
    """Plan 33 bit meanings, applied to global winners across the view."""
    mask = bytearray(len(main) // 4)
    for index, (original, body) in enumerate(zip(classic, main)):
        if original & 1:
            require(original == body, "an existing main winner changed when outlines were removed")
            mask[index // 4] |= 1
        elif original:
            mask[index // 4] |= 2 if body else 4
        elif body:
            raise ValueError("main-only sample outside Classic coverage")
    return hashlib.sha256(mask).hexdigest()


def summarise(run):
    info = json.loads((run / "result.json").read_text(encoding="utf-8"))
    require(info["recovered"] and not info["stop_reason"] and info["exit_code"] == 0,
            f"{run}: incomplete or rejected run")
    root = run / "frames"
    empty = (root / "empty.rgba").read_bytes()
    height = {800 * 600 * 4: 600, 1920 * 1080 * 4: 1080}[len(empty)]
    require(empty == empty[:4] * (len(empty) // 4), f"{run}: residual colour in empty view")
    for name in ("owners.bin", "depth.bin", "points.bin", "draws.csv"):
        require((root / "near" / name).read_bytes() == (root / "repeat" / name).read_bytes(),
                f"paused capture changed in {name}")
    samples = len(empty)  # Four channels in the resolved image, four lanes in each plane.
    for name in ("near", "near-main", "full", "full-main", "partial", "partial-main",
                 "crossed", "twins", "independent-0", "independent-1"):
        row, current = measure(root / name, height, samples)
        if name.endswith("-main"):
            require(current[0] == paired_slots, f"{name}: actors changed between layer modes")
            require(row["main_hits"] == paired_hits, f"{name}: main footprint changed")
            row["classification_sha256"] = classification(paired_owners, current[1])
            row["lost_without_outline"] = len(paired_points - current[2])
            row["revealed_without_outline"] = len(current[2] - paired_points)
        else:
            paired_slots, paired_owners, paired_points = current
            paired_hits = row["main_hits"]
        if name == "independent-0":
            previous = current
        elif name == "independent-1":
            require(current[0] == previous[0], "changing slots invalidate temporal comparison")
            row["changed_lanes"] = sum(a != b for a, b in zip(previous[1], current[1]))
            row["gained_points"] = len(current[2] - previous[2])
            row["lost_points"] = len(previous[2] - current[2])
        yield row
    # Empty views have no voxel draws to replay. Hash the cleared colour
    # target separately instead of manufacturing an all-zero owner plane.
    yield {"height": height, "scene": "empty", "draws": 0, "points": 0, "winners": 0,
           "occupied": 0, "clear_sha256": hashlib.sha256(empty).hexdigest()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runs", nargs="+", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    rows = [row for run in args.runs for row in summarise(run)]
    with args.output.open("x", encoding="utf-8", newline="") as file:
        writer = csv.DictWriter(file, rows[0].keys(), lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


if __name__ == "__main__":
    main()
