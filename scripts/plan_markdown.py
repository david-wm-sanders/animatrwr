"""The planning report's single-line Markdown subset, with source locations."""

import re
from collections import defaultdict
from dataclasses import dataclass, field


@dataclass(frozen=True)
class Link:
    line: int
    section: str
    label: str
    destination: str
    start: int  # Destination columns in the original line, useful for archive previews.
    end: int


@dataclass
class Document:
    headings: set[str] = field(default_factory=set)
    links: list[Link] = field(default_factory=list)
    boxes: dict[str, list[int]] = field(default_factory=lambda: defaultdict(list))
    unsupported: list[tuple[int, str]] = field(default_factory=list)
    completed: set[str] = field(default_factory=set)
    directions: set[int] = field(default_factory=set)


FENCE = re.compile(r"^ {0,3}(~{3,}|`{3,})")
CODE = re.compile(r"(?<!`)(`+)(?!`).*?(?<!`)\1(?!`)")
OPEN = re.compile(r"(?<!\\)\[([^\[\]]*)\]\(")
REFERENCE = re.compile(r"\[[^\]]+\](?:\[[^\]]*\]|: +\S+)|<(?:a|img)\s+[^>]*(?:href|src)=")
ANCHOR = re.compile(r"""<a\s+(?:id|name)=["']([^"']+)["']""", re.I)
STAGE = re.compile(r"\bstage\s+(\d+[a-z]?(?:\.\d+[a-z]?)*)\b", re.I)


def stage_name(label: str) -> str:
    match = STAGE.search(label)
    return match[1].lower() if match else ""


def destination_end(text: str, start: int) -> int | None:
    """Allow nested parentheses, angle destinations and optional quoted titles."""
    depth = 0
    escaped = False
    for index in range(start, len(text)):
        char = text[index]
        if escaped:
            escaped = False
        elif char == "\\":
            escaped = True
        elif char == "(":
            depth += 1
        elif char == ")":
            if depth == 0:
                return index
            depth -= 1
    return None


def inline_links(doc: Document, raw: str, text: str, number: int, section: str) -> None:
    cursor = 0
    while opening := OPEN.search(text, cursor):
        stop = destination_end(text, opening.end())
        if stop is None:
            doc.unsupported.append((number, "multiline or incomplete destination"))
            return
        cursor = stop + 1
        inner = raw[opening.end() : stop]
        match = re.fullmatch(r"""\s*(?:<([^>]*)>|(\S*?))(?:\s+(?:"[^"]*"|'[^']*'))?\s*""", inner)
        if not match or (match[2] and "<" in match[2]):
            doc.unsupported.append((number, f"complex destination {inner}"))
            continue
        group = 1 if match[1] is not None else 2
        start, end = match.span(group)
        doc.links.append(
            Link(
                number,
                section,
                raw[slice(*opening.span(1))],
                match[group],
                opening.end() + start,
                opening.end() + end,
            )
        )


def parse(source: str) -> Document:
    doc = Document()
    section = "(introduction)"
    fence = ""
    comment = False
    for number, raw in enumerate(source.splitlines(), 1):
        if fence:
            if re.fullmatch(r" {0,3}" + fence + fence[0] + r"*\s*", raw):
                fence = ""
            continue
        if not comment and (opening := FENCE.match(raw)):
            fence = opening[1]
            continue
        if raw.startswith(("    ", "\t")) and not comment:
            continue
        # Mask examples without shifting later destinations on the same line.
        text = CODE.sub(lambda m: " " * len(m[0]), raw)
        if comment:
            if "-->" not in text:
                continue
            text = " " * (text.index("-->") + 3) + text.split("-->", 1)[1]
            comment = False
        text = re.sub(r"<!--.*?-->", lambda m: " " * len(m[0]), text)
        if "<!--" in text:
            text = text.split("<!--", 1)[0]
            comment = True
        if not text.strip():
            continue

        doc.headings.update(ANCHOR.findall(text))
        if re.match(r"^ {0,3}#{1,6}\s+", text):
            title = re.sub(r"\s+#+\s*$", "", raw.lstrip().lstrip("#")).strip()
            title = re.sub(r"\[([^]]*)\]\([^)]*\)", r"\1", title)
            slug = re.sub(r"[^\w -]", "", title.lower()).replace(" ", "-")
            section = slug
            suffix = 0
            while section in doc.headings:
                suffix += 1
                section = f"{slug}-{suffix}"
            doc.headings.add(section)
        if re.match(r"^\s*[-*+] \[ \]\s+", text):
            doc.boxes[section].append(number)
        if section == "handover" and re.match(
            r"^\s*[-*+]\s+\**(?:Resume|Next action)\b", text, re.I
        ):
            doc.directions.add(number)
        if section == "progress" and text.startswith("|"):
            cells = text.strip("|").split("|")
            if len(cells) >= 3 and re.search(r"\b(?:complete|completed|done)\b", cells[2], re.I):
                doc.completed.add(cells[0].strip().lower())
        for match in REFERENCE.finditer(text):
            doc.unsupported.append((number, f"reference or HTML link {match[0]}"))
        if re.search(r"\[[^\]]*\[[^\]]*\].*?\]\(", text):
            doc.unsupported.append((number, "nested link label"))
        inline_links(doc, raw, text, number, section)
    return doc
