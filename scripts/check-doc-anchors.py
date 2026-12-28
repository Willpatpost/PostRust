#!/usr/bin/env python3
"""Check local Markdown file targets and semantic heading/line anchors.

This is a semantic consistency check, not a claim to reproduce every GitHub
renderer detail. Heading fragments are compared with normalized heading text
(Unicode letters/numbers only), which catches missing headings and typo drift
while allowing harmless punctuation differences. Line anchors use the #Lnnn
form and are checked against the target file's length.

Run from the repository root:
    python3 scripts/check-doc-anchors.py
    python3 scripts/check-doc-anchors.py --self-test
"""

from __future__ import annotations

import re
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path
from urllib.parse import unquote

LINK_RE = re.compile(r"\]\(([^)]+)\)")
DEFINITION_RE = re.compile(r"^\s{0,3}\[[^\]]+\]:\s*(\S+)", re.MULTILINE)
HEADING_RE = re.compile(r"^#{1,6}\s+(.+?)\s*#*$")
HTML_ANCHOR_RE = re.compile(r"<a\s+(?:id|name)=[\"']([^\"']+)[\"']", re.I)
LINE_ANCHOR_RE = re.compile(r"L(\d+)(?:-L(\d+))?")


@dataclass
class Stats:
    files: int = 0
    links: int = 0
    heading_anchors: int = 0
    line_anchors: int = 0


def normalized(value: str) -> str:
    """Normalize a heading or fragment for semantic comparison."""
    return "".join(char for char in unquote(value).lower() if char.isalnum())


def heading_slugs(doc: Path) -> set[str]:
    """Return normalized heading slugs, including duplicates and HTML anchors."""
    bases: list[str] = []
    fenced = False
    fence_char = ""
    for line in doc.read_text(encoding="utf-8").splitlines():
        stripped = line.lstrip()
        if stripped.startswith(("```", "~~~")):
            marker = stripped[:3]
            if not fenced:
                fenced = True
                fence_char = marker
            elif marker == fence_char:
                fenced = False
                fence_char = ""
            continue
        if fenced:
            continue
        match = HEADING_RE.match(line)
        if match:
            text = re.sub(r"<[^>]*>", "", match.group(1)).strip()
            bases.append(normalized(text))
        for anchor in HTML_ANCHOR_RE.finditer(line):
            bases.append(normalized(anchor.group(1)))

    counts: dict[str, int] = {}
    slugs: set[str] = set()
    for base in bases:
        index = counts.get(base, 0)
        slugs.add(base if index == 0 else f"{base}{index}")
        counts[base] = index + 1
    return slugs


def markdown_files(root: Path) -> list[Path]:
    return sorted(
        path
        for path in root.rglob("*.md")
        if path.is_file() and ".git" not in path.parts
    )


def check(root: Path) -> tuple[Stats, list[str]]:
    stats = Stats()
    failures: list[str] = []
    files = markdown_files(root)
    stats.files = len(files)
    slugs_by_file = {path: heading_slugs(path) for path in files}

    for doc in files:
        text = doc.read_text(encoding="utf-8")
        targets = [
            (match.group(1).strip(), match.start())
            for match in LINK_RE.finditer(text)
        ]
        targets.extend(
            (match.group(1).strip(), match.start())
            for match in DEFINITION_RE.finditer(text)
        )
        for raw_target, position in targets:
            if not raw_target or raw_target.startswith(("http://", "https://", "mailto:")):
                continue
            target = raw_target
            if target.startswith("<") and ">" in target:
                target = target[1 : target.index(">")]
            path_text, separator, fragment = target.partition("#")
            path_text = unquote(path_text)
            fragment = unquote(fragment)
            if not path_text and not separator:
                continue

            target_path = Path(path_text) if path_text else doc
            if not target_path.is_absolute():
                target_path = doc.parent / target_path
            target_path = target_path.resolve()
            stats.links += 1
            if not target_path.exists():
                line = text.count("\n", 0, position) + 1
                failures.append(f"{doc.relative_to(root)}:{line}: missing file target {raw_target}")
                continue

            if separator and LINE_ANCHOR_RE.fullmatch(fragment):
                stats.line_anchors += 1
                match = LINE_ANCHOR_RE.fullmatch(fragment)
                assert match is not None
                end = int(match.group(2) or match.group(1))
                line_count = len(target_path.read_text(encoding="utf-8", errors="replace").splitlines())
                if end > line_count:
                    failures.append(
                        f"{doc.relative_to(root)}: {raw_target} points past EOF ({end} > {line_count})"
                    )
                continue

            if not separator or not fragment or target_path.suffix != ".md":
                continue
            stats.heading_anchors += 1
            slugs = slugs_by_file.get(target_path)
            if slugs is None:
                slugs = heading_slugs(target_path)
                slugs_by_file[target_path] = slugs
            if normalized(fragment) not in slugs:
                failures.append(
                    f"{doc.relative_to(root)}: missing heading target {raw_target}"
                )

    return stats, failures


def self_test() -> int:
    with tempfile.TemporaryDirectory(prefix="doc-anchor-selftest-") as temporary:
        root = Path(temporary)
        (root / "other.md").write_text("## Other heading\n", encoding="utf-8")
        (root / "good.md").write_text(
            "# Title\n\n[ok](good.md#title) [other](other.md#other-heading) [line](other.md#L1)\n\n[reference][id]\n\n[id]: other.md#other-heading\n",
            encoding="utf-8",
        )
        good_stats, good_failures = check(root)
        if good_failures:
            print("SELF_TEST_FAIL unexpected good-fixture failures:", *good_failures, sep="\n")
            return 1
        (root / "bad.md").write_text(
            "# Bad\n\n[missing](missing.md) [heading](bad.md#missing) [line](other.md#L99)\n",
            encoding="utf-8",
        )
        stats, failures = check(root)
        expected_fragments = ["missing.md", "bad.md#missing", "other.md#L99"]
        if len(failures) != 3 or any(
            fragment not in "\n".join(failures) for fragment in expected_fragments
        ):
            print("SELF_TEST_FAIL expected three controlled failures, got:", *failures, sep="\n")
            return 1
        if stats.heading_anchors < 1 or stats.line_anchors < 1:
            print("SELF_TEST_FAIL anchor classes were not exercised")
            return 1
    print("SELF_TEST_PASS missing-file, missing-heading, and past-EOF controls all bite")
    return 0


def main(argv: list[str]) -> int:
    if argv[1:] == ["--self-test"]:
        return self_test()
    if len(argv) != 1:
        print("usage: python3 scripts/check-doc-anchors.py [--self-test]", file=sys.stderr)
        return 2
    stats, failures = check(Path.cwd())
    for failure in failures:
        print("FAIL", failure)
    if failures:
        print(f"DOC_ANCHORS_FAIL count={len(failures)}")
        return 1
    print(
        "DOC_ANCHORS_PASS "
        f"files={stats.files} links={stats.links} "
        f"heading_anchors={stats.heading_anchors} line_anchors={stats.line_anchors}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
