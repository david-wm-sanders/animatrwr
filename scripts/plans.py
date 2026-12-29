"""Read-only planning reports. Run from the repository root with Python 3.11+."""

import argparse
import posixpath
import re
import stat
import subprocess
import sys
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path, PurePosixPath
from urllib.parse import unquote, urlsplit

if __name__ == "__main__":
    sys.dont_write_bytecode = True

from plan_markdown import Document, Link, parse, stage_name

ACTIVE = ".agent/plans"
ARCHIVE = f"{ACTIVE}/archive"
NAME = re.compile(r"plan_([0-9]{5})_[a-z0-9]+(?:_[a-z0-9]+)*\.md")


def git(*args: str, optional: bool = False) -> str:
    """Avoid index refreshes and network fetches in partial clones."""
    result = subprocess.run(
        ["git", "--no-optional-locks", "--no-lazy-fetch", *args],
        capture_output=True,
        check=False,
    )
    if result.returncode:
        if optional:
            return ""
        raise ValueError(result.stderr.decode(errors="replace").strip() or "Git failed")
    return result.stdout.decode("utf-8")


def kind(path: str) -> str:
    """Inspect each component before descending, including Windows junctions."""
    current = Path()
    for part in path.split("/"):
        if not part or part in {".", ".."} or any(c in part for c in ":\\\0"):
            raise ValueError("unsafe path component")
        current /= part
        try:
            info = current.lstat()
        except (FileNotFoundError, NotADirectoryError):
            return "missing"
        if stat.S_ISLNK(info.st_mode) or (
            getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
        ):
            raise ValueError(f"linked path {current.as_posix()}")
    if stat.S_ISDIR(info.st_mode):
        return "directory"
    if stat.S_ISREG(info.st_mode):
        return "file"
    raise ValueError("not a regular file or directory")


@dataclass
class Inventory:
    tracked: set[str]
    plans: set[str] = field(default_factory=set)
    missing: set[str] = field(default_factory=set)
    errors: list[str] = field(default_factory=list)
    numbers: dict[int, list[str]] = field(default_factory=lambda: defaultdict(list))

    def scan(self) -> None:
        names = defaultdict(list)
        for folder in (ACTIVE, ARCHIVE):
            expected = {p for p in self.tracked if p.rpartition("/")[0] == folder}
            try:
                status = kind(folder)
                if status == "file":
                    raise ValueError("expected a directory")
                found = (
                    {p.as_posix() for p in Path(folder).iterdir()}
                    if status == "directory"
                    else set()
                )
            except (OSError, ValueError) as error:
                self.errors.append(f"{folder}: {error}")
                continue
            for path in sorted(found | expected):
                name = PurePosixPath(path).name
                if not re.match(r"plan(?:[_ -]|[0-9]).*\.md$", name, re.I):
                    continue
                names[name.casefold()].append(path)
                match = NAME.fullmatch(name)
                if not match or int(match[1]) == 0:
                    self.errors.append(f"{path}: ambiguous plan name, expected plan_NNNNN_name.md")
                else:
                    self.numbers[int(match[1])].append(path)
                if path not in found:
                    self.missing.add(path)
                    continue
                try:
                    if kind(path) != "file":
                        raise ValueError("expected a plan file")
                    with Path(path).open("rb") as source:
                        source.read(1)
                    self.plans.add(path)
                except (OSError, ValueError) as error:
                    self.errors.append(f"{path}: {error}")
        for paths in names.values():
            if len({PurePosixPath(p).name for p in paths}) > 1:
                self.errors.append("case collision: " + ", ".join(paths))
        for number, paths in self.numbers.items():
            if len(paths) > 1:
                self.errors.append(f"duplicate ID {number:05}: " + ", ".join(paths))

    def report(self, revision: str) -> None:
        archived = sum(p.startswith(ARCHIVE + "/") for p in self.plans)
        print(f"revision {revision} | working tree | {ACTIVE}/ + archive/ (direct)")
        print(
            f"plans {len(self.plans) - archived} active, {archived} archived | "
            f"{len(self.plans & self.tracked)} tracked, {len(self.plans - self.tracked)} local, "
            f"{len(self.missing)} missing"
        )
        for path in sorted(self.plans - self.tracked):
            print(f"local draft  {path}")
        for path in sorted(self.missing):
            print(f"missing tracked plan  {path}")
        for error in sorted(self.errors):
            print(error, file=sys.stderr)

    def next_number(self) -> int:
        if self.missing:
            return 1
        number = max(self.numbers, default=0) + 1
        if number > 99999:
            print("numbering exhausted at 99999", file=sys.stderr)
            return 1
        print(f"next {number:05}")
        return 0


@dataclass(frozen=True, order=True)
class Finding:
    source: str
    line: int
    destination: str
    reason: str


class Report:
    def __init__(self, inventory: Inventory):
        self.inventory = inventory
        self.pages: dict[str, Document] = {}
        self.groups: dict[str, set[Finding]] = defaultdict(set)
        self.missing: dict[str, list[Finding]] = defaultdict(list)
        self.trees: dict[str, dict[str, str] | None] = {}
        self.paths: dict[str, str] = {}
        self.pinned = 0
        self.local = 0
        origin = git("config", "--get", "remote.origin.url", optional=True).strip()
        match = re.search(r"github\.com[/:]([^/]+/[^/]+?)(?:\.git)?/?$", origin, re.I)
        self.repos = {"david-wm-sanders/animatrwr"}
        if match:
            self.repos.add(match[1].casefold())

    def read(self) -> None:
        tracked = {p for p in self.inventory.tracked if p.lower().endswith(".md")}
        for path in sorted(tracked | self.inventory.plans):
            try:
                if kind(path) != "file":
                    self.groups["fix"].add(Finding(path, 0, path, "missing tracked Markdown"))
                    continue
                doc = parse(Path(path).read_text(encoding="utf-8-sig"))
                self.pages[path] = doc
            except (OSError, ValueError) as error:
                self.groups["incomplete"].add(Finding(path, 0, path, str(error)))
                continue
            for line, reason in doc.unsupported:
                self.groups["unsupported"].add(Finding(path, line, "-", reason))
            if path in self.inventory.plans:
                for heading, lines in doc.boxes.items():
                    state = "archived" if path.startswith(ARCHIVE + "/") else "active"
                    self.groups["open"].add(
                        Finding(path, lines[0], "#" + heading, f"{state}, {len(lines)} unchecked")
                    )
        print(
            f"Markdown {len(self.pages)} read | {len(tracked)} tracked + "
            f"{len(self.inventory.plans - tracked)} local drafts"
        )

    def tree(self, rev: str) -> dict[str, str] | None:
        if rev not in self.trees:
            commit = git("rev-parse", "--verify", f"{rev}^{{commit}}", optional=True).strip()
            if not commit:
                self.trees[rev] = None
            else:
                entries = git("ls-tree", "-rtz", commit).split("\0")
                self.trees[rev] = {
                    entry.split("\t", 1)[1]: entry.split()[1] for entry in entries if entry
                }
        return self.trees[rev]

    def pinned_link(self, source: str, link: Link, path: str, fragment: str) -> None:
        match = re.fullmatch(r"/([^/]+/[^/]+)/(blob|tree)/([a-fA-F0-9]{7,40})(?:/(.*))?", path)
        if not match or match[1].casefold() not in self.repos:
            return
        _, mode, rev, name = match.groups()
        name = (name or "").rstrip("/")
        tree = self.tree(rev)
        self.pinned += 1
        if tree is None:
            self.note("unverified", source, link, "revision unavailable locally")
        elif not (mode == "tree" and not name) and tree.get(name) != mode:
            self.note("fix", source, link, "missing in pinned tree")
        elif fragment and mode == "blob":
            lines = re.fullmatch(r"L(\d+)(?:-L(\d+))?", fragment)
            if lines or name.lower().endswith(".md"):
                text = git("cat-file", "blob", f"{rev}:{name}")
                if lines:
                    if (
                        not 1
                        <= int(lines[1])
                        <= int(lines[2] or lines[1])
                        <= len(text.splitlines())
                    ):
                        self.note("fix", source, link, "missing pinned line range")
                elif fragment not in parse(text).headings:
                    self.note("fix", source, link, "missing pinned heading")

    def note(self, group: str, source: str, link: Link, reason: str) -> None:
        self.groups[group].add(Finding(source, link.line, link.destination, reason))

    def check_link(self, source: str, link: Link) -> None:
        dest = link.destination
        if re.match(r"^[A-Za-z]:|^\\|^/(?!/)", dest):
            self.note("fix", source, link, "absolute path")
            return
        if "<" in dest or ("/templates/" in source and dest.endswith("-path")):
            self.note("unsupported", source, link, "template placeholder")
            return
        url = urlsplit(dest)
        fragment = unquote(url.fragment)
        if url.scheme or url.netloc:
            if url.hostname == "github.com":
                self.pinned_link(source, link, unquote(url.path), fragment)
            elif url.scheme == "file":
                self.note("fix", source, link, "absolute file URL")
            return

        self.local += 1
        path = unquote(url.path)
        target = (
            posixpath.normpath(posixpath.join(posixpath.dirname(source), path)) if path else source
        )
        if target == ".." or target.startswith(("../", "/")) or ":" in path or "\\" in path:
            self.note("fix", source, link, "outside repository or nonportable path")
            return
        if target == ".":
            return
        if target not in self.paths:
            self.paths[target] = kind(target)
        status = self.paths[target]
        if target.split("/", 1)[0] in {"target", "experiments", "renders"}:
            self.note(
                "evidence",
                source,
                link,
                "absent locally" if status == "missing" else "present locally",
            )
            return
        if status == "missing":
            self.missing[target].append(Finding(source, link.line, dest, "missing file"))
            return
        if path.endswith("/") and status != "directory":
            self.note("fix", source, link, "expected directory")
            return
        if (
            status == "file"
            and target not in self.inventory.tracked
            and source in self.inventory.tracked
        ):
            self.note("fix", source, link, "depends on local draft or untracked file")
        if status == "directory":
            target = posixpath.join(target, "README.md")
        page = self.pages.get(target)
        if fragment and page and fragment not in page.headings:
            self.note("fix", source, link, "missing heading")

        priority = source == "AGENTS.md" and link.section == "suggested-next-tasks"
        if priority and target.startswith(ARCHIVE + "/"):
            self.note("review", source, link, "archived root priority")
        label = stage_name(link.label)
        anchor = stage_name(fragment.replace("-", " "))
        if label and anchor and label.replace(".", "") != anchor.replace(".", ""):
            self.note("review", source, link, "stage label differs from heading")
        direction = link.line in self.pages[source].directions and not source.startswith(
            ARCHIVE + "/"
        )
        # A checkpoint can ask for review of the previous stage's evidence.
        evidence = re.search(r"-(?:results|evidence|review)(?:-|$)", fragment)
        if (
            (priority or direction)
            and not evidence
            and page
            and (label or anchor) in page.completed
        ):
            self.note("review", source, link, "points to completed stage")

    def classify_missing(self) -> None:
        # One local history walk for all unresolved paths, never one process per link.
        if not self.missing:
            return
        retired = set(
            git(
                "--literal-pathspecs",
                "log",
                "--all",
                "--format=",
                "--diff-filter=D",
                "--no-renames",
                "--name-only",
                "-z",
                "--",
                *self.missing,
            ).split("\0")
        )
        for target, findings in self.missing.items():
            for f in findings:
                if target in retired and target not in self.inventory.tracked:
                    f = Finding(f.source, f.line, f.destination, "retired file in Git history")
                self.groups["fix"].add(f)

    def check(self) -> int:
        self.read()
        for path, doc in self.pages.items():
            for link in doc.links:
                try:
                    self.check_link(path, link)
                except (ValueError, OSError) as error:
                    self.note("incomplete", path, link, str(error))
        self.classify_missing()
        print(
            f"links {self.local} relative, {self.pinned} pinned across {len(self.trees)} revisions"
        )
        boxes = sum(
            len(lines)
            for path, doc in self.pages.items()
            if path in self.inventory.plans
            for lines in doc.boxes.values()
        )
        print(f"unchecked plan items {boxes} across {len(self.groups['open'])} sections")
        for group in (
            "incomplete",
            "fix",
            "review",
            "unsupported",
            "unverified",
            "evidence",
            "open",
        ):
            entries = self.groups[group]
            if group == "incomplete" and not entries:
                continue
            stream = sys.stderr if group == "incomplete" else sys.stdout
            print(f"{group} {len(entries)}", file=stream)
            for item in sorted(entries):
                print(
                    f"  {item.source}:{item.line}  {item.destination}  {item.reason}", file=stream
                )
        if self.groups["incomplete"]:
            return 2
        return int(bool(self.groups["fix"]))


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__,
        epilog="Exit 0 for no required fixes, 1 for findings, 2 for an incomplete or ambiguous scan.",
    )
    parser.add_argument(
        "command",
        choices=("next", "check"),
        help="suggest an unreserved number or review links and plan handovers",
    )
    args = parser.parse_args()
    try:
        if git("rev-parse", "--show-prefix").strip():
            parser.error("run from the repository root")
        revision = git("rev-parse", "--short", "HEAD", optional=True).strip() or "unborn"
        inventory = Inventory(set(git("ls-files", "-z").split("\0")) - {""})
        inventory.scan()
        inventory.report(revision)
        if inventory.errors:
            return 2
        if args.command == "next":
            return inventory.next_number()
        return Report(inventory).check()
    except (OSError, ValueError) as error:
        print(error, file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
