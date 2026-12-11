#!/usr/bin/env python3
"""Render both PostRust bitmap faces at integer pixel scales using the stdlib."""

import argparse
from hashlib import sha256
from pathlib import Path
import re
import struct
import zlib


HERE = Path(__file__).resolve().parent
LEGACY_PATH = HERE.parents[1] / "crates/engine-renderer/src/font_basic_legacy.rs"
LEGACY_SHA = "66bba26c3b351634ed4dd3ad7561f6cc892e1727d4887204bd4d1d3883a18b37"
CANVAS = bytes.fromhex("12161D")
PANEL = bytes.fromhex("1B212A")
SEPARATOR = bytes.fromhex("323C49")
TEXT = bytes.fromhex("E8EDF2")
MUTED = bytes.fromhex("AEBBC9")
ACCENT = bytes.fromhex("74E5CE")
ERROR = bytes.fromhex("FFB5A8")

SAMPLES = (
    ("Inspector | Position", TEXT),
    ("Close project [C]", TEXT),
    ("Paused | Tick 108", ACCENT),
    ("X -12.50 Y +0.25", TEXT),
    (r"C:\Map\Upper 01.glb", MUTED),
    (r"Lift \u{e9}tage.glb", ERROR),
    ("O0  Il1  S5  B8", TEXT),
)


def load_legacy():
    pattern = r"^\s*\[(0x[\dA-F]{2}(?:, 0x[\dA-F]{2}){7})\], // 0x([\dA-F]{2})"
    rows = re.findall(pattern, LEGACY_PATH.read_text(encoding="utf-8"), re.MULTILINE)
    glyphs = {
        int(code, 16): bytes(int(value, 16) for value in values.split(", "))
        for values, code in rows
    }
    if sorted(glyphs) != list(range(128)):
        raise ValueError("The production legacy table must contain all 128 ASCII cells.")
    packed = b"".join(glyphs[code] for code in range(128))
    if sha256(packed).hexdigest() != LEGACY_SHA:
        raise ValueError("The production legacy table no longer matches its recorded digest.")
    return glyphs


def load_candidate():
    glyphs = {}
    for line in (HERE / "postrust-8x8.txt").read_text(encoding="ascii").splitlines():
        if not line or line.startswith("#"):
            continue
        code_point, *rows = line.split()
        code = int(code_point, 16)
        if code in glyphs or len(rows) != 8 or not 1 <= len(rows[0]) <= 8:
            raise ValueError(f"Invalid glyph cell U+{code:04X}")
        width = len(rows[0])
        pixel_offset = (8 - width) // 2
        if any(len(row) != width or set(row) - {".", "#"} for row in rows):
            raise ValueError(f"Invalid row in glyph U+{code:04X}")
        glyphs[code] = bytes(
            sum(1 << (pixel_offset + x) for x, pixel in enumerate(row) if pixel == "#")
            for row in rows
        )
    if sorted(glyphs) != list(range(0x20, 0x7F)):
        raise ValueError("The candidate must cover all 95 printable ASCII characters.")
    comparisons = ("O0", "Il", "I1", "l1", "S5", "B8")
    if any(glyphs[ord(left)] == glyphs[ord(right)] for left, right in comparisons):
        raise ValueError("The candidate must distinguish ambiguous editor glyphs.")
    return glyphs


def chunk(kind, data):
    checksum = zlib.crc32(kind + data)
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", checksum)


def render(legacy, candidate):
    margin = 30
    panel_width = 598
    gap = 20
    width = 2 * (margin + panel_width) + gap
    sections = [(scale, 42 + 13 * scale * len(SAMPLES)) for scale in (1, 2, 3)]
    height = 132 + sum(rows + gap for _, rows in sections)
    pixels = bytearray(CANVAS * (width * height))

    def rectangle(x, y, w, h, color):
        if not (0 <= x <= x + w <= width and 0 <= y <= y + h <= height):
            raise ValueError("Specimen geometry exceeds the canvas.")
        row = color * w
        for yy in range(y, y + h):
            start = (yy * width + x) * 3
            pixels[start : start + len(row)] = row

    def label(face, x, y, words, scale, color):
        for index, character in enumerate(words):
            for row, bits in enumerate(face[ord(character)]):
                for column in range(8):
                    if bits & (1 << column):
                        rectangle(
                            x + (index * 9 + column) * scale,
                            y + row * scale,
                            scale,
                            scale,
                            color,
                        )

    rectangle(margin, 26, 24, 2, ACCENT)
    label(candidate, margin, 38, "PostRust editor bitmap study", 2, TEXT)
    label(
        legacy,
        margin,
        65,
        "Identical strings, colors and 9px advance at integer scales",
        1,
        MUTED,
    )
    for column, (name, face) in enumerate(
        (("Basic Legacy", legacy), ("PostRust candidate", candidate))
    ):
        left = margin + column * (panel_width + gap)
        label(candidate, left, 97, name, 2, TEXT)
        y = 124
        for scale, rows in sections:
            rectangle(left, y, panel_width, rows, PANEL)
            label(legacy, left + 16, y + 12, f"{scale}x / {scale * 8}px cell", 1, MUTED)
            rectangle(left + 16, y + 26, panel_width - 32, 1, SEPARATOR)
            for index, (sample, color) in enumerate(SAMPLES):
                label(face, left + 16, y + 35 + index * 13 * scale, sample, scale, color)
            y += rows + gap

    # RGB rows use PNG's unfiltered form. The RGB digest is the pixel
    # witness even when installations encode the zlib stream differently.
    stride = width * 3
    scanlines = b"".join(
        b"\0" + pixels[start : start + stride]
        for start in range(0, len(pixels), stride)
    )
    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(scanlines, level=9))
    png += chunk(b"IEND", b"")
    return png, sha256(pixels).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    png, rgb_sha = render(load_legacy(), load_candidate())
    args.output.write_bytes(png)
    print(f"RGB SHA-256 {rgb_sha}")
    print(f"PNG SHA-256 {sha256(png).hexdigest()}")


if __name__ == "__main__":
    main()
