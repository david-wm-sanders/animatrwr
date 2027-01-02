"""Inspect Cargo outputs and apply a locally reviewed selection. Python 3.11+."""

import argparse
import shutil
import subprocess
from pathlib import Path

from . import digest, require, review
from .cargo.refresh import DebugRefresh
from .experiments.archive import CaptureArchive
from .experiments.captures import PROVENANCE, CaptureManifest, capture_json
from .experiments.compression import compress_captures
from .reporting import AgeWindow, size
from .workspace import Workspace


def run_captures(args, workspace):
    target = workspace.target
    recording = args.action == "record-captures"
    baseline = None if recording else CaptureManifest.load(args.baseline)
    metadata = capture_json(args.context) if args.context else {}
    current = CaptureManifest.record(args.folder, metadata, args.input)
    unknown = sorted(k for k, v in current.context.items() if v is None)
    if unknown:
        print("Unspecified run defaults:", ", ".join(unknown))
    if not current.inputs:
        print("No input hashes supplied.")
    if recording:
        require(current.cases, "No supported captures found")
        review.save(args.save, current.report(), target)
        print(f"Recorded {len(current.cases)} captures using SHA-256.")
        return

    differences = baseline.compare(current)
    for key in sorted(PROVENANCE):
        if baseline.context[key] != current.context[key]:
            print(f"Provenance differs: {key}")
    affected = set(differences["changed"]) | set(differences["missing"])
    evidence = baseline.investigate(affected, args.retained, args.replay)
    matched = len(baseline.cases) - len(affected | differences["incompatible"].keys())
    exact = len(baseline.cases) - len(affected)
    print(f"Exact bytes: {exact}/{len(baseline.cases)} baseline cases.")
    print(
        f"{matched}/{len(baseline.cases)} baseline cases match bytes and declared settings."
    )
    for label, names in differences.items():
        if names:
            print(f"{label}: {len(names)}")
            for name in sorted(names)[:10]:
                details = evidence.get(name, {})
                if label == "incompatible":
                    details = ", ".join(names[name])
                elif details:
                    details = details["status"] + (
                        " " + details["path"] if "path" in details else ""
                    )
                print(" ", name, details or "")
    if args.save:
        review.save(
            args.save,
            {
                "baseline": digest(baseline.report()),
                "exact_bytes": exact,
                "matched": matched,
                "candidate": current.report(),
                "differences": differences,
                "evidence": evidence,
            },
            target,
        )
    if any(differences.values()):
        raise SystemExit(2)
    print("No historical captures or replay needed.")


def archive_captures(args, workspace):
    manifests, folders = zip(*args.sets, strict=True)
    archive = CaptureArchive(args.archive, manifests, workspace.target)
    archive.create(folders)
    print(f"Created and verified {args.archive} ({size(args.archive.stat().st_size)})")


def verify_archive(args, workspace):
    archive = CaptureArchive(args.archive, args.manifest, workspace.target)
    archive.verify()
    print(f"Verified {args.archive}")


def restore_captures(args, workspace):
    archive = CaptureArchive(args.archive, args.manifest, workspace.target)
    archive.restore(args.destination)
    print(f"Restored and verified {args.destination}")


def preview_refresh(args, workspace):
    refresh = DebugRefresh(workspace)
    summary = refresh.review(pdb_first=args.pdb_first)
    print(
        "Replace",
        refresh.debug,
        f"({summary['entries']} entries, including recent builds)",
    )
    print("Target before (logical / unique):", *map(size, summary["before"][:2]))
    print(
        "Old debug profile (logical / unique):",
        *map(size, summary["debug"][:2]),
    )
    print(
        "Free space for the rebuild:",
        size(shutil.disk_usage(workspace.target).free),
    )
    if summary["symbols"]:
        print(
            "Before rebuild:", len(summary["symbols"]), "PDBs, up to",
            size(summary["symbol_bytes"]), "excluded from recovery. Review report symbols."
        )
    print(
        "Keep release and experiments. Rebuild default, dynamic and repeat dynamic offline."
    )
    review.save_review(args.save, summary, workspace.target)


def run_refresh(args, workspace):
    review.apply_refresh(DebugRefresh(workspace), args.report, args.confirm)


def show_probe(args, workspace, *, window=None, **options):
    probe = review.Probe.collect(workspace, **options)
    probe.show(args.limit or None, window)
    if args.save:
        review.save(args.save, probe.report, workspace.target)


def run_probe(args, workspace):
    require(args.limit >= 0, "Limit must be non-negative")
    require(not args.features or args.verify_builds, "Features require --verify-builds")
    builds = workspace.verify_builds(args.features) if args.verify_builds else []
    show_probe(
        args,
        workspace,
        window=args.age_window,
        builds=builds,
        retired=args.retired,
        include_aliases=args.include_debug_aliases,
    )


def run_experiments(args, workspace):
    require(args.limit >= 0, "Limit must be non-negative")
    require(
        bool(args.keep) == bool(args.baseline), "Supply --keep and --baseline together"
    )
    duplicates = None
    if args.keep:
        duplicates = {
            "keep": str(args.keep.absolute()),
            "baseline": str(args.baseline.absolute()),
        }
    show_probe(args, workspace, experiments=True, duplicates=duplicates)


def preview_selection(args, workspace):
    review.prepare_selection(
        workspace,
        args.report,
        args.save,
        args.select,
        experiments=args.experiments,
        corroborate=args.corroborate,
    )


def apply_selection(args, workspace):
    review.apply_selection(
        workspace, args.report, args.confirm, experiments=args.experiments
    )


def build_parser():
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    review_refresh = actions.add_parser(
        "review-refresh",
        help="Preview replacing only target/debug and warming the viewer",
    )
    review_refresh.set_defaults(handler=preview_refresh)
    review_refresh.add_argument(
        "--pdb-first", action="store_true",
        help="Review unaliased workspace symbols for removal before rebuilding",
    )
    review_refresh.add_argument("--save", type=Path, required=True)
    apply_refresh = actions.add_parser(
        "apply-refresh",
        help="Rebuild the reviewed debug profile before removing its backup",
    )
    apply_refresh.set_defaults(handler=run_refresh)
    apply_refresh.add_argument("report", type=Path)
    apply_refresh.add_argument("--confirm", required=True)
    probe = actions.add_parser("probe", help="Inspect without building by default")
    probe.set_defaults(handler=run_probe)
    probe.add_argument(
        "--limit", type=int, default=10, help="Rows per table, 0 for all"
    )
    probe.add_argument("--save", type=Path, help="New JSON file outside target")
    probe.add_argument(
        "--retired",
        action="store_true",
        help="Inspect retired debug tests, binaries and examples separately",
    )
    probe.add_argument(
        "--include-debug-aliases",
        action="store_true",
        help="With --retired, allow matching top-level debug hard links in reviewed groups",
    )
    probe.add_argument(
        "--age-window",
        type=AgeWindow.parse,
        default=AgeWindow(),
        metavar="LOW,HIGH|all",
        help="Limit detail tables to this age in hours (default 6,12). All ages remain in JSON.",
    )
    probe.add_argument(
        "--verify-builds",
        action="store_true",
        help="Run live Cargo builds and compare object paths and fingerprints",
    )
    probe.add_argument(
        "--features", action="append", default=[], help="Additional build, repeatable"
    )
    experiments = actions.add_parser(
        "experiments", help="Inspect experiment runs and project plans"
    )
    experiments.set_defaults(handler=run_experiments)
    experiments.add_argument(
        "--limit", type=int, default=20, help="Rows per table, 0 for all"
    )
    experiments.add_argument("--save", type=Path, help="New JSON file outside target")
    experiments.add_argument(
        "--keep",
        type=Path,
        help="Protect this approved run and inspect only sibling raw captures",
    )
    experiments.add_argument(
        "--baseline",
        type=Path,
        help="Verify --keep against this record-captures manifest",
    )
    for action, help_text in (
        (
            "record-captures",
            "Hash deterministic experiment outputs into a new baseline",
        ),
        (
            "compare-captures",
            "Check captures against hashes before requesting a replay",
        ),
    ):
        captures = actions.add_parser(action, help=help_text)
        captures.set_defaults(handler=run_captures)
        if action == "compare-captures":
            captures.add_argument("baseline", type=Path)
            captures.add_argument(
                "--retained", type=Path, help="Search for old bytes on mismatch"
            )
            captures.add_argument(
                "--replay", type=Path, help="Check replayed cases against old hashes"
            )
        captures.add_argument("folder", type=Path, help="Root of this capture set")
        captures.add_argument(
            "--context", type=Path, help="Producing settings and provenance JSON"
        )
        captures.add_argument(
            "--input", action="append", default=[], metavar="NAME=FILE"
        )
        captures.add_argument(
            "--save",
            type=Path,
            required=action == "record-captures",
            help="New JSON outside target",
        )
    compress = actions.add_parser(
        "compress-captures", help="Preview or verify in-place NTFS compression"
    )
    compress.set_defaults(handler=compress_captures)
    compress.add_argument(
        "folders", nargs="+", type=Path, help="Experiment folders under target"
    )
    compress.add_argument(
        "--inherit",
        action="store_true",
        help="Only mark empty capture directories for future writes",
    )
    compress.add_argument(
        "--apply", action="store_true", help="Apply the previewed operation"
    )
    compress.add_argument(
        "--save",
        type=Path,
        help="New JSONL audit outside target, required with --apply",
    )
    create = actions.add_parser(
        "archive-captures", help="Create a verified ZIP from approved capture sets"
    )
    create.set_defaults(handler=archive_captures)
    create.add_argument("archive", type=Path, help="New ZIP beside the manifests")
    create.add_argument(
        "--set",
        dest="sets",
        action="append",
        nargs=2,
        type=Path,
        metavar=("MANIFEST", "FOLDER"),
        required=True,
        help="Pair an approved manifest with its source folder. Repeat for each run.",
    )
    verify = actions.add_parser(
        "verify-archive", help="Check every ZIP member without extracting files"
    )
    verify.set_defaults(handler=verify_archive)
    restore = actions.add_parser(
        "restore-captures", help="Restore a verified ZIP into a fresh directory"
    )
    restore.set_defaults(handler=restore_captures)
    for command in (verify, restore):
        command.add_argument("archive", type=Path, help="Existing capture ZIP")
        command.add_argument(
            "--manifest",
            action="append",
            type=Path,
            required=True,
            metavar="FILE",
            help="Trusted manifest beside the ZIP. Repeat for every archived run.",
        )
    restore.add_argument("destination", type=Path, help="New directory outside target")
    for suffix, scope in (
        ("", "verified Cargo"),
        ("-experiments", "archived experiment"),
    ):
        preview = actions.add_parser(
            "review" + suffix, help=f"Preview selected {scope} outputs"
        )
        preview.set_defaults(
            handler=preview_selection, experiments=bool(suffix), corroborate=()
        )
        preview.add_argument("report", type=Path)
        preview.add_argument(
            "--select", action="append", required=True, metavar="ID=EVIDENCE"
        )
        if not suffix:
            preview.add_argument(
                "--corroborate",
                action="append",
                default=[],
                metavar="ID=EVIDENCE",
                help="Second independent reason required for each 6-12h group and all retired outputs",
            )
        preview.add_argument("--save", type=Path, required=True)
        apply = actions.add_parser(
            "apply" + suffix, help=f"Remove reviewed {scope} outputs"
        )
        apply.set_defaults(handler=apply_selection, experiments=bool(suffix))
        apply.add_argument("report", type=Path)
        apply.add_argument("--confirm", required=True)
    return parser


def main():
    parser = build_parser()
    args = parser.parse_args()
    if args.action == "probe" and args.include_debug_aliases and not args.retired:
        parser.error("--include-debug-aliases requires --retired")
    try:
        args.handler(args, Workspace.discover())
    except (
        OSError,
        ValueError,
        KeyError,
        TypeError,
        subprocess.CalledProcessError,
    ) as exc:
        parser.exit(1, f"Stopped: {exc}\n")
