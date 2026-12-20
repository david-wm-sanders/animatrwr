"""Format Cargo and experiment inventories for the terminal."""

import argparse
import re
import sys
from collections import Counter, defaultdict
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path

from .filesystem import measure
from .workspace import DYNAMIC_BUILD, freshness_issue


def stamp(ns):
    return datetime.fromtimestamp(ns / 1e9, UTC).strftime("%Y-%m-%d %H:%M:%S")


def size(n):
    for scale, unit in ((2**30, "GiB"), (2**20, "MiB"), (2**10, "KiB")):
        if abs(n) >= scale:
            return f"{n / scale:,.2f} {unit}"
    return f"{n:,} B"


HOUR_NS = 3_600_000_000_000


def relative_age(timestamp, now):
    if timestamp > now:
        return "future"
    minutes = (now - timestamp) // 60_000_000_000
    hours, minutes = divmod(minutes, 60)
    if hours >= 48:
        return f"{hours // 24}d {hours % 24}h"
    if hours:
        return f"{hours}h {minutes:02}m"
    return f"{minutes}m" if minutes else "<1m"


@dataclass(frozen=True)
class AgeWindow:
    """Inclusive hour range. CLI display filters cannot change the cleanup policy."""

    low: int = 6
    high: int = 12

    @classmethod
    def parse(cls, value):
        if value == "all":
            return None
        try:
            low, high = map(int, value.split(","))
            if 0 <= low < high:
                return cls(low, high)
        except ValueError:
            pass
        raise argparse.ArgumentTypeError("Use all or increasing whole hours, e.g. 6,12")

    @property
    def labels(self):
        return (f"<{self.low}h", f"{self.low}-{self.high}h", f">{self.high}h")

    def band(self, timestamp, now):
        age = now - timestamp
        if age < self.low * HOUR_NS:
            return 0
        if age > self.high * HOUR_NS:
            return 2
        return 1


CARGO_AGES = AgeWindow(6, 12)


def table(title, headers, rows):
    rows = [headers, *rows]
    widths = [max(map(len, col)) for col in zip(*rows)]
    print(f"\n{title}")
    for row in rows:
        print("  ".join(v.ljust(w) for v, w in zip(row, widths)).rstrip())


def warn_if_not_fresh(builds):
    if not (problem := freshness_issue(builds)):
        return
    print(
        f"WARNING: Viewer freshness unconfirmed because {problem}. "
        "Check the build and repeat the verified probe before cleanup.",
        file=sys.stderr,
    )


def display_builds(builds):
    rows = []
    for number, build in enumerate(builds, 1):
        artifacts = build["artifacts"]
        duration = build.get("duration_seconds")
        command_line = "cargo " + " ".join(build["args"])
        if build["args"] == DYNAMIC_BUILD and number == len(builds):
            command_line += " (freshness check)"
        rows.append(
            [
                str(number),
                command_line,
                str(len(artifacts)),
                str(sum(not artifact["fresh"] for artifact in artifacts)),
                f"{duration:.2f}s" if duration is not None else "n/a",
            ]
        )
    table(
        "Build verification",
        ["#", "Configuration", "Targets", "Rebuilt", "Duration"],
        rows,
    )
    warn_if_not_fresh(builds)


def findings(comparison):
    notes = []
    for change in comparison.get("changes", []):
        package = Path(change["source"]).parent.name.rsplit("-", 1)[0]
        if removed := change["retired_features"]:
            notes.append(f"{package} retired features " + ", ".join(removed))
        if added := change["new_required_dependencies"]:
            notes.append(f"{package} now requires " + ", ".join(added))
    return " / ".join(dict.fromkeys(notes)) or comparison["status"]


def display_comparisons(probe, limit):
    groups = defaultdict(list)
    rows = probe.report["candidates"]
    for key, row in rows.items():
        if comparison := row.get("comparison"):
            groups[comparison["status"]].append(key)
    if not groups:
        return

    summary = []
    for status, keys in sorted(groups.items()):
        paths = (p for k in keys for p in probe.members[k])
        logical, _, last = measure(probe.entries, paths)
        counts = Counter(rows[k]["kind"] for k in keys)
        summary.append(
            [
                status,
                str(counts["incremental"]),
                str(counts["test"]),
                size(logical),
                size(last),
            ]
        )
    table(
        "Verified evidence for initially reviewable groups (all ages)",
        ["Finding", "Incremental", "Tests", "Logical", "Last link"],
        summary,
    )
    for status in ("live", "conflict", "review change"):
        if status not in groups:
            continue
        ids = sorted(groups[status], key=lambda k: (-rows[k]["sizes"][2], k))
        table(
            f"{status} ({len(ids)} groups)",
            ["ID", "Last link", "Target", "Evidence"],
            [
                [
                    key,
                    size(rows[key]["sizes"][2]),
                    rows[key]["name"],
                    findings(rows[key]["comparison"])
                    if status == "review change"
                    else ", ".join(rows[key]["comparison"]["outputs"]),
                ]
                for key in ids[:limit]
            ],
        )
    print(
        "Changes are review leads only. Check candidates[ID].comparison before selecting."
    )


def display_retired(report, limit, window):
    now = report["as_of"]
    rows = report["candidates"]
    print(
        "Retired debug outputs",
        "with verified builds"
        if report["builds"]
        else "(inspection only, live builds unknown)",
    )
    print(
        "Matching top-level debug aliases:",
        "included" if report["retired"]["include_aliases"] else "protected",
    )
    candidate_summary(rows, now, CARGO_AGES)
    ordered = sorted(rows.items(), key=lambda pair: (-pair[1]["sizes"][2], pair[0]))
    for title, subset in [
        (
            "Retired outputs over 12h",
            [(k, r) for k, r in ordered if r["tier"] == "priority"] if window else [],
        ),
        (
            "Retired outputs " + (window.labels[1] if window else "all ages"),
            [
                (k, r)
                for k, r in ordered
                if not window or window.band(r["newest"], now) == 1
            ],
        ),
    ]:
        if subset:
            table(
                f"{title} ({len(subset)} groups)",
                ["ID", "Newest UTC", "Age", "Last link", "Review / hold", "Program"],
                [
                    [
                        k,
                        stamp(r["newest"]),
                        relative_age(r["newest"], now),
                        size(r["sizes"][2]),
                        r["hold"] or "two checks",
                        r["path"],
                    ]
                    for k, r in subset[:limit]
                ],
            )
    print(
        "Use --age-window all --limit 0 for every group. Inspect paths and evidence in JSON."
    )


def candidate_summary(rows, now, window):
    """Count each group once, including all holds even when details are limited."""
    summary = []
    for kind in sorted({r["kind"] for r in rows.values()}):
        group = [r for r in rows.values() if r["kind"] == kind]
        bands = [("All", group)]
        if window:
            bands.extend(
                (label, [r for r in group if window.band(r["newest"], now) == i])
                for i, label in enumerate(window.labels)
            )
        for label, candidates in bands:
            holds = Counter(r["hold"] for r in candidates)
            working = holds["working session"]
            unresolved = holds["unresolved test"] + holds["unknown plans"]
            protected = len(candidates) - holds[""] - working - unresolved
            review_bytes = sum(r["sizes"][0] for r in candidates if not r["hold"])
            summary.append(
                [
                    kind,
                    label,
                    str(len(candidates)),
                    str(protected),
                    str(working),
                    str(unresolved),
                    str(holds[""]),
                    size(review_bytes),
                ]
            )
    table(
        f"Candidate groups at {stamp(now)} UTC (review sizes are logical)",
        [
            "Kind",
            "Age",
            "Total",
            "Protected",
            "Working",
            "Unresolved",
            "Review",
            "Review size",
        ],
        summary,
    )


def test_targets(rows, limit):
    groups = defaultdict(list)
    for row in rows.values():
        if row["kind"] == "test":
            groups[row["evidence"][0], row["name"]].append(row)
    totals = [
        (
            sum(r["sizes"][0] for r in tests),
            package,
            target,
            len(tests),
            sum(not r["hold"] for r in tests),
        )
        for (package, target), tests in groups.items()
    ]
    table(
        "Test binaries and companion symbols by target (all ages)",
        ["Package", "Target", "Groups", "Review", "Logical"],
        [
            [package, target, str(count), str(review), size(total)]
            for total, package, target, count, review in sorted(totals, reverse=True)[
                :limit
            ]
        ],
    )


def display(totals, rows, limit, now, window):
    print(
        "Target (logical / unique file IDs):",
        *map(size, totals["target"]["all"][:2]),
    )
    counts = Counter(r["name"] for r in rows.values() if r["kind"] == "incremental")
    labels = {
        r["name"]: r["evidence"][0] for r in rows.values() if r["kind"] == "incremental"
    }
    for group in ("root", "debug", "deps", "incremental"):
        areas = [(values, name) for name, values in totals.get(group, {}).items()]
        inc = group == "incremental"
        headers = ["Group", "Logical", "Unique"] + (
            ["Variants", "Name match"] if inc else []
        )
        table(
            group,
            headers,
            [
                [name, size(s[0]), size(s[1])]
                + ([str(counts[name]), labels[name]] if inc else [])
                for s, name in sorted(areas, reverse=True)[:limit]
            ],
        )
    test_targets(rows, limit)
    candidate_summary(rows, now, CARGO_AGES)
    priority = sorted(
        (
            (key, row)
            for key, row in rows.items()
            if not row["hold"] and row["tier"] == "priority"
        ),
        key=lambda pair: (-pair[1]["sizes"][2], pair[1]["newest"], pair[0]),
    )
    table(
        f"Priority review over 12h ({len(priority)} groups, largest last-link sizes first)",
        ["ID", "Kind", "Newest UTC", "Age", "Last link", "Path"],
        [
            [
                key,
                row["kind"],
                stamp(row["newest"]),
                relative_age(row["newest"], now),
                size(row["sizes"][2]),
                row["path"],
            ]
            for key, row in priority[:limit]
        ],
    )
    if window:
        print(
            f"Detail tables below show {window.labels[1]} only. Use --age-window all for every age."
        )
        rows = {k: r for k, r in rows.items() if window.band(r["newest"], now) == 1}
    for kind, order in (
        ("incremental", "oldest"),
        ("incremental", "largest"),
        ("test", "largest"),
    ):
        subset = [(k, r) for k, r in rows.items() if r["kind"] == kind]
        subset.sort(
            key=lambda x: (
                x[1]["newest"] if order == "oldest" else -x[1]["sizes"][0],
                x[0],
            )
        )
        table(
            f"{kind} - {order} ({len(subset)} total)",
            [
                "ID",
                "Newest UTC",
                "Age",
                "Logical",
                "Last link",
                "Review / hold",
                "Path",
            ],
            [
                [
                    k,
                    stamp(r["newest"]),
                    relative_age(r["newest"], now),
                    size(r["sizes"][0]),
                    size(r["sizes"][2]),
                    r["hold"] or r["tier"],
                    r["path"],
                ]
                for k, r in subset[:limit]
            ],
        )


def display_experiments(report, limit, now):
    if "duplicates" in report:
        print("Verified survivor directory:", report["duplicates"]["keep"])
        kinds = ("duplicate",)
    else:
        print("Deterministic results: use compare-captures before rebuilding old runs.")
        kinds = ("build", "frames")
    runs = report["runs"]
    rows = report["candidates"]
    order = {"archived": 0, "unknown": 1, "mixed": 2, "active": 3}
    names = sorted(
        runs, key=lambda n: (order[runs[n]["status"]], -runs[n]["sizes"][0], n)
    )
    table(
        "Experiments by plan status",
        [
            "Plans",
            "Newest UTC",
            "Age",
            "Total",
            *(kind.title() for kind in kinds),
            "Run",
            "Plan matches",
        ],
        [
            [
                runs[n]["status"],
                stamp(runs[n]["newest"]),
                relative_age(runs[n]["newest"], now),
                size(runs[n]["sizes"][0]),
                *(size(runs[n]["by_kind"][kind][0]) for kind in kinds),
                n,
                ", ".join(
                    sorted(
                        {
                            Path(s.rsplit(":", 1)[0]).stem
                            for s in runs[n]["active"] + runs[n]["archived"]
                        }
                    )
                )
                or "-",
            ]
            for n in names[:limit]
        ],
    )
    candidate_summary(rows, now, None)
    ids = sorted(
        rows,
        key=lambda k: (
            bool(rows[k]["hold"]),
            order[runs[rows[k]["run"]]["status"]],
            0
            if rows[k]["kind"] == "duplicate"
            and re.search(
                r"/(?:pilot|scratch|trial|repeat|intermediate)",
                rows[k]["path"],
                re.IGNORECASE,
            )
            else 1,
            -rows[k]["sizes"][2],
            k,
        ),
    )
    table(
        "Archived candidates first",
        ["ID", "Kind", "Files", "Logical", "Last link", "Status", "Folder"],
        [
            [
                k,
                r["kind"],
                str(r["files"]),
                size(r["sizes"][0]),
                size(r["sizes"][2]),
                r["hold"] or "review",
                r["path"],
            ]
            for k in ids[:limit]
            for r in [rows[k]]
        ],
    )
    print(
        "Check plans and retain benchmark results before review. See saved JSON for lines and files."
    )
