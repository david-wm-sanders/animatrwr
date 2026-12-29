"""Pure path and text transformations for the read-only archive preview."""

import difflib
import posixpath
import re
from dataclasses import dataclass, field
from urllib.parse import unquote, urlsplit

from plan_markdown import Document


def relative_target(source: str, path: str) -> str:
    """Resolve an already decoded, repository-relative Markdown path."""
    if not path:
        return source
    target = posixpath.normpath(posixpath.join(posixpath.dirname(source), path))
    if target == ".." or target.startswith(("../", "/")) or ":" in path or "\\" in path:
        raise ValueError("outside repository or nonportable path")
    return target


def rebase(source: str, destination: str, moves: dict[str, str]) -> str:
    """Resolve both ends in the old tree before computing their new relationship."""
    url = urlsplit(destination)
    if url.scheme or url.netloc or not url.path or url.path.startswith("/"):
        return destination
    path = unquote(url.path, errors="strict")
    try:
        target = relative_target(source, path)
    except ValueError:
        # The baseline report already calls out absolute and escaping paths.
        return destination
    new_source = moves.get(source, source)
    new_target = moves.get(target, target)
    # The old spelling may temporarily point above the root from a shallower
    # directory. Compare it lexically, then rebase the validated original target.
    directory = posixpath.dirname(new_source) or "."
    if posixpath.normpath(posixpath.join(directory, path)) == new_target:
        return destination

    # Keep the spelling of encoded components. Never decode a reserved separator
    # into a different path or reconstruct an empty query/fragment delimiter.
    if re.search(r"%2f|%2e", url.path, re.I) or "<" in destination:
        raise ValueError("ambiguous path encoding or placeholder")
    parts = posixpath.relpath(new_target, directory).split("/")
    old_parts = posixpath.normpath(url.path).split("/")
    for i, old in enumerate(reversed(old_parts), 1):
        if i > len(parts) or unquote(old) != parts[-i]:
            break
        parts[-i] = old
    trailing = "/" if url.path.endswith("/") else ""
    return "/".join(parts) + trailing + destination[len(url.path) :]


@dataclass
class Preview:
    moves: dict[str, str]
    edits: int = 0
    changes: dict[tuple[str, int, str], str] = field(default_factory=dict)
    uncertain: list[tuple[str, int, str, str]] = field(default_factory=list)

    def rewrite(self, source: str, text: str, doc: Document) -> str:
        # Parser offsets are relative to the UTF-8 text after a possible BOM.
        bom = "\ufeff" if text.startswith("\ufeff") else ""
        lines = text.removeprefix(bom).splitlines(keepends=True)
        unsupported = {line for line, _ in doc.unsupported}
        for link in reversed(doc.links):
            if link.line in unsupported:
                continue
            try:
                dest = rebase(source, link.destination, self.moves)
            except ValueError as error:
                self.uncertain.append(
                    (self.moves.get(source, source), link.line, link.destination, str(error))
                )
                continue
            if dest == link.destination:
                continue
            old = lines[link.line - 1]
            lines[link.line - 1] = old[: link.start] + dest + old[link.end :]
            self.edits += 1
            self.changes[source, link.line, link.destination] = dest
        return bom + "".join(lines)


def unified_diff(source: str, target: str, original: str, revised: str) -> str:
    """Include the usual marker for a missing final newline in a review diff."""
    result = []
    for line in difflib.unified_diff(
        original.splitlines(keepends=True),
        revised.splitlines(keepends=True),
        fromfile="a/" + source,
        tofile="b/" + target,
    ):
        result.append(line)
        if not line.endswith(("\r", "\n")):
            result.append("\n\\ No newline at end of file\n")
    return "".join(result)
