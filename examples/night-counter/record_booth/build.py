"""Build the original ORBIT listening booth and its two printed atlas runs.

Attribution: original procedural geometry and artwork authored for PostRust by
the record-booth lane on 2026-12-23. No downloaded, paid, protected, or
third-party source art is used. Only Python's standard library is required.

Coordinates are integer millimetres, Y up and +Z toward the street. The pivot
is the pavement at the bay centre. UV texels use a top-left origin, matching
the existing Night Counter convention. Running without --check rewrites every
committed artifact; --check requires byte-for-byte equality and changes nothing.
"""

import argparse
from collections import Counter
from hashlib import sha256
import json
from math import isqrt
from pathlib import Path
from struct import pack

ROOT = Path(__file__).resolve().parent
ATTRIBUTION = (
    "Original procedural ORBIT booth and album art authored for PostRust by "
    "the record-booth lane, 2026-12-23; no acquired or third-party source art."
)
SHEET_SIZE = 512
ALBUM_PADDING = 8
TRIM_PADDING = 5
PLACEMENT_X = [-2.73, 0.91, 2.73]
PLACEMENT_ISLAND_ROTATION = [0, 3, 6]
CONTACT_STAMPS = [
    # x, z, radius x, radius z, strength; relative to each booth pivot.
    [0.0, 0.36, 0.88, 0.80, 211],
    [-0.56, 0.70, 0.24, 0.28, 198],
    [0.60, 0.72, 0.22, 0.24, 198],
]

IRON, BRASS, CEDAR, PAPER, CYAN, LIGHT, CHROME, INK = range(8)
ACOUSTIC, FELT, CONSOLE, DISPLAY, SLEEVE, RUBBER, LABEL, FLOOR = range(8, 16)
ORBIT_SIGN, RAIL, BIN, STATUS, AMP, STRIP, SIDE = 16, 20, 22, 24, 26, 30, 31

RINGS = {
    4: [(1000, 0), (0, 1000), (-1000, 0), (0, -1000)],
    6: [(1000, 0), (500, 866), (-500, 866), (-1000, 0), (-500, -866), (500, -866)],
    8: [
        (1000, 0), (707, 707), (0, 1000), (-707, 707),
        (-1000, 0), (-707, -707), (0, -1000), (707, -707),
    ],
    12: [
        (1000, 0), (866, 500), (500, 866), (0, 1000),
        (-500, 866), (-866, 500), (-1000, 0), (-866, -500),
        (-500, -866), (0, -1000), (500, -866), (866, -500),
    ],
    16: [
        (1000, 0), (924, 383), (707, 707), (383, 924),
        (0, 1000), (-383, 924), (-707, 707), (-924, 383),
        (-1000, 0), (-924, -383), (-707, -707), (-383, -924),
        (0, -1000), (383, -924), (707, -707), (924, -383),
    ],
    24: [
        (1000, 0), (966, 259), (866, 500), (707, 707),
        (500, 866), (259, 966), (0, 1000), (-259, 966),
        (-500, 866), (-707, 707), (-866, 500), (-966, 259),
        (-1000, 0), (-966, -259), (-866, -500), (-707, -707),
        (-500, -866), (-259, -966), (0, -1000), (259, -966),
        (500, -866), (707, -707), (866, -500), (966, -259),
    ],
}


def trim_rect(tile, span=1):
    return ((tile % 8) * 64, 256 + (tile // 8) * 64, 64 * span, 64)


def album_rect(island):
    return ((island % 4) * 128, (island // 4) * 128, 128, 128)


def cross(a, b):
    return [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]


def sub(a, b):
    return [x - y for x, y in zip(a, b)]


def fixed_unit(v):
    length = isqrt(sum(c * c for c in v) << 48)
    if not length:
        raise ValueError(f"degenerate direction {v}")
    return tuple((c << 24) / length for c in v)


def integer_unit(v):
    length = isqrt(sum(c * c for c in v))
    if not length:
        raise ValueError(f"degenerate beam axis {v}")
    return tuple(round(c * 1000 / length) for c in v)


def polygon_uv(points, normal, left, right, top, bottom):
    """Project a convex cap into its padded rect without dropping vertices.

    Cyclic projected axes preserve the fan's orientation, with top-left UV area
    opposing the geometric normal. The dominant normal axis is dropped. All
    arithmetic uses fixed integer bounds followed by one deterministic division
    per coordinate.
    """
    drop = max(range(3), key=lambda axis: abs(normal[axis]))
    axes = ((drop + 1) % 3, (drop + 2) % 3)
    ranges = []
    for axis in axes:
        low = min(point[axis] for point in points)
        high = max(point[axis] for point in points)
        assert high > low, f"degenerate cap projection on axis {axis}"
        ranges.append((low, high))
    uv = []
    for point in points:
        fractions = [
            (point[axis] - low) / (high - low)
            for axis, (low, high) in zip(axes, ranges)
        ]
        s = left + (right - left) * fractions[0]
        t = bottom + (top - bottom) * fractions[1]
        uv.append((s, t))
    return uv


class Mesh:
    def __init__(self, mid=False):
        self.mid = mid
        self.vertices = []
        self.indices = []
        self.records = []
        self.omitted = Counter()

    def face(self, points, rect, group, padding=TRIM_PADDING, cover=None, disc=None):
        if self.mid and cover is not None:
            self.omitted[f"{group}:{cover}"] += 1
            return
        assert len(points) >= 3, f"face needs at least three points: {group}"
        u = sub(points[1], points[0])
        v = sub(points[-1], points[0])
        normal_vector = cross(u, v)
        normal = fixed_unit(normal_vector)
        x, y, w, h = rect
        left, right = x + padding, x + w - padding
        top, bottom = y + padding, y + h - padding
        if disc is not None:
            # All fan triangles sample one record, with a shared UV at
            # the spindle. A separate full island per wedge creates seams.
            cx, cz, r = disc
            uv = [(x + w / 2 + (px - cx) * (w / 2 - padding) / r,
                   y + h / 2 + (pz - cz) * (h / 2 - padding) / r) for px, _, pz in points]
        elif len(points) <= 4:
            uv = [(left, bottom), (right, bottom), (right, top), (left, top)][:len(points)]
        else:
            uv = polygon_uv(points, normal_vector, left, right, top, bottom)
        assert len(uv) == len(points)
        vertex_start = len(self.vertices)
        index_start = len(self.indices)
        for point, (s, t) in zip(points, uv):
            self.vertices.append((
                tuple(c / 1000 for c in point),
                normal,
                (s / SHEET_SIZE, t / SHEET_SIZE),
            ))
        for i in range(1, len(points) - 1):
            self.indices.extend((vertex_start, vertex_start + i, vertex_start + i + 1))
        self.records.append({
            "group": group,
            "cover": cover,
            "points": points,
            "uv": uv,
            "normal": normal,
            "rect": rect,
            "padding": padding,
            "vertex_start": vertex_start,
            "vertex_end": len(self.vertices),
            "index_start": index_start,
            "index_end": len(self.indices),
            "emitted_triangles": (len(self.indices) - index_start) // 3,
        })

    def front(self, x, y, z, w, h, rect, group, padding=TRIM_PADDING, cover=None):
        self.face(
            [(x - w // 2, y, z), (x + w // 2, y, z),
             (x + w // 2, y + h, z), (x - w // 2, y + h, z)],
            rect, group, padding, cover,
        )

    def box(self, x, y, z, w, h, depth, tile, group, cap=None, covered=(), span=1):
        a, b = x - w // 2, x + w // 2
        c, d = z - depth // 2, z + depth // 2
        top = y + h
        foot = [(a, y, d), (b, y, d), (b, y, c), (a, y, c)]
        lid = [(a, top, d), (b, top, d), (b, top, c), (a, top, c)]
        rect = trim_rect(tile, span)
        for name, i in zip(("left", "front", "right", "back"), range(4)):
            cover = name if name in covered else None
            self.face([foot[i - 1], foot[i], lid[i], lid[i - 1]], rect, group, cover=cover)
        self.face(lid, trim_rect(tile if cap is None else cap, span), group,
                  cover="top" if "top" in covered else None)
        self.face(foot[::-1], rect, group, cover="bottom" if "bottom" in covered else None)

    def beam(self, a, b, radius, tile, group, sides=6, covered=()):
        axis = integer_unit(sub(b, a))
        reference = (0, 1000, 0) if abs(axis[1]) < 900 else (1000, 0, 0)
        u = integer_unit(cross(axis, reference))
        v = integer_unit(cross(axis, u))
        ring = RINGS[sides]

        def point(base, radial):
            return tuple(
                base[k] + round(radius * (u[k] * radial[0] + v[k] * radial[1]) / 1_000_000)
                for k in range(3)
            )

        lower = [point(a, radial) for radial in ring]
        upper = [point(b, radial) for radial in ring]
        rect = trim_rect(tile)
        for i in range(sides):
            self.face([lower[i - 1], lower[i], upper[i], upper[i - 1]], rect, group)
        self.face(lower[::-1], rect, group, cover="start" if "start" in covered else None)
        self.face(upper, rect, group, cover="end" if "end" in covered else None)

    def lathe(self, x, z, y, radius, bands, group, lid=None, sides=24, covered=()):
        ring_direction = RINGS[sides]

        def ring(height, r):
            return [
                (x + round(u * r / 1000), height, z - round(v * r / 1000))
                for u, v in ring_direction
            ]

        lower = ring(y, radius)
        height = y
        for height, next_radius, tile in bands:
            upper = ring(height, next_radius)
            for i in range(sides):
                self.face(
                    [lower[i - 1], lower[i], upper[i], upper[i - 1]],
                    trim_rect(tile), group,
                )
            lower = upper
        if lid is not None:
            for i in range(sides):
                self.face([lower[i - 1], lower[i], (x, height, z)], trim_rect(lid), group,
                          disc=(x, z, next_radius))
                assert self.records[-1]["normal"][1] > 0, "turntable lid faces down"
        if "bottom" in covered:
            # The base cap is never emitted in either quality; this records the
            # explicit mid-distance omission without a post-build triangle strip.
            if self.mid:
                self.omitted[f"{group}:bottom"] += 1

    def tilted_bin(self):
        # A 15-degree authored lean, represented by a 120 mm top setback rather
        # than a runtime rotation. The opening and all sleeve cards share it.
        x0, x1 = -750, -370
        y0, y1 = 80, 560
        front0, back0 = 910, 490
        front1, back1 = 790, 370
        corners = [
            (x0, y0, front0), (x1, y0, front0), (x1, y0, back0), (x0, y0, back0),
            (x0, y1, front1), (x1, y1, front1), (x1, y1, back1), (x0, y1, back1),
        ]
        rect = trim_rect(BIN, 2)
        for name, points in [
            ("left", [corners[0], corners[3], corners[7], corners[4]]),
            ("front", [corners[0], corners[1], corners[5], corners[4]]),
            ("right", [corners[1], corners[2], corners[6], corners[5]]),
            ("back", [corners[2], corners[3], corners[7], corners[6]]),
            ("bottom", [corners[3], corners[2], corners[1], corners[0]]),
        ]:
            self.face(points, rect, "sleeve-bin", cover=name if name in ("bottom", "back") else None)
        # Dark inner well and a front lip make the tilt legible without a boolean.
        self.face([corners[4], corners[5], corners[6], corners[7]], trim_rect(INK), "sleeve-bin")
        self.front(-560, 480, 806, 380, 80, trim_rect(BRASS), "sleeve-bin")
        count = 3 if self.mid else 6
        for i in range(count):
            # Stagger the sleeves above the lip. The previous stack was
            # completely inside the closed bin and invisible from the street.
            x = -580 + i * 40 // (count - 1)
            island = i % 8
            z0 = 756 - i * 51
            z1 = z0 - 72
            y = 460 + i * 14
            self.face(
                [(x - 152, y, z0), (x + 152, y, z0),
                 (x + 152, y + 300, z1), (x - 152, y + 300, z1)],
                album_rect(island), f"sleeve-{i}", ALBUM_PADDING,
            )

    def build(self):
        # Outer shell: identical coordinates and faces in both quality levels.
        self.box(0, 4, 360, 1700, 76, 1480, FLOOR, "shell", cap=CEDAR)
        self.box(0, 80, -340, 1700, 2460, 80, IRON, "shell")
        for side in (-1, 1):
            self.box(side * 806, 80, 360, 88, 2460, 1480, SIDE, "shell")
            self.front(side * 806, 140, 1101, 54, 2320, trim_rect(STRIP), "shell")
        self.box(0, 2540, 360, 1700, 80, 1480, INK, "shell", cap=IRON)
        self.box(0, 2420, 1040, 1524, 140, 120, IRON, "shell")
        self.box(0, 2280, 1040, 1524, 120, 120, CEDAR, "shell")
        self.front(0, 2440, 1121, 1180, 100, trim_rect(ORBIT_SIGN, 4), "shell")
        self.front(0, 2500, 1110, 1380, 18, trim_rect(LIGHT), "shell")

        # Rear acoustic bays and the explicit sliding-display rail/carriage.
        for x in (-560, 0, 560):
            self.box(x, 900, -292, 500, 1260, 16, ACOUSTIC, "shelf-backs",
                     covered=("back", "bottom"))
            for y in (1040, 1370, 1700):
                self.box(x, y, -274, 460, 22, 28, BRASS, "shelf-backs",
                         covered=("back", "bottom"))
        self.box(0, 1880, -218, 1380, 34, 34, RAIL, "display", span=2,
                 covered=("bottom", "back"))
        self.box(220, 1280, -218, 560, 600, 76, DISPLAY, "display",
                 covered=("bottom", "back"))
        self.front(220, 1340, -174, 420, 420, album_rect(6), "display", ALBUM_PADDING)
        self.box(220, 1260, -160, 180, 28, 28, CHROME, "display", covered=("bottom",))
        for x in (-20, 460):
            self.box(x, 1860, -218, 44, 74, 54, BRASS, "display", covered=("bottom",))

        # Turntable console stays behind z=420 mm, clearing the entrance path.
        self.box(0, 80, 80, 1180, 720, 620, CONSOLE, "turntable", covered=("bottom",))
        self.box(0, 800, 80, 1240, 70, 680, CEDAR, "turntable", cap=INK,
                 covered=("bottom",))
        self.front(0, 250, 391, 1040, 420, trim_rect(AMP, 4), "turntable")
        self.front(0, 710, 421, 920, 24, trim_rect(STRIP), "turntable")
        self.lathe(-190, 80, 870, 270, [(900, 270, CHROME), (934, 270, RUBBER)],
                   "turntable", lid=INK, sides=24 if not self.mid else 12,
                   covered=("bottom",))
        self.lathe(-190, 80, 934, 224, [(942, 224, INK)], "record",
                   lid=LABEL, sides=24 if not self.mid else 12, covered=("bottom",))
        self.lathe(-190, 80, 942, 64, [(950, 64, CYAN)], "record",
                   lid=PAPER, sides=12 if not self.mid else 6, covered=("bottom",))
        self.box(210, 870, 40, 56, 40, 56, CHROME, "tonearm", covered=("bottom",))
        self.beam((210, 920, 40), (90, 936, 190), 14, CHROME, "tonearm",
                  sides=8 if not self.mid else 4)
        self.box(82, 928, 194, 42, 24, 70, INK, "tonearm", covered=("bottom",))
        for x in (380, 480):
            self.lathe(x, 40, 870, 42, [(920, 42, BRASS)], "controls",
                       lid=INK, sides=12 if not self.mid else 6, covered=("bottom",))

        self.tilted_bin()

        # Headphone stand: fixed endpoints and arc extremes survive the mid LOD.
        self.lathe(550, 720, 80, 160, [(112, 160, IRON), (142, 70, CHROME)],
                   "headphones", lid=BRASS, sides=16 if not self.mid else 8,
                   covered=("bottom",))
        self.beam((550, 142, 720), (550, 1480, 720), 24, CHROME, "headphones",
                  sides=8 if not self.mid else 4)
        arc = [
            (420, 1240, 720), (432, 1330, 720), (470, 1410, 720),
            (528, 1470, 720), (600, 1500, 720), (672, 1470, 720),
            (730, 1410, 720), (768, 1330, 720), (780, 1240, 720),
        ]
        arc = [(550 + (x - 600) * 4 // 5, y, z) for x, y, z in arc]
        # Nine points give eight full segments; the mid keeps every other point.
        points = arc if not self.mid else arc[::2]
        for a, b in zip(points, points[1:]):
            self.beam(a, b, 22, INK, "headphones", sides=6 if not self.mid else 4)
        for x in (406, 694):
            self.box(x, 1130, 720, 100, 190, 140, RUBBER, "headphones",
                     covered=("bottom", "back"))
            self.box(x, 1170, 794, 74, 110, 24, CYAN, "headphones", covered=("bottom",))
        cable = [
            (780, 1140, 720), (800, 1080, 720), (810, 980, 720),
            (790, 880, 720), (750, 800, 720), (710, 720, 720),
            (690, 620, 720), (670, 520, 720), (630, 420, 720),
        ]
        cable = [(550 + (x - 600) * 4 // 5, y, z) for x, y, z in cable]
        points = cable if not self.mid else [cable[0], cable[4], cable[-1]]
        for a, b in zip(points, points[1:]):
            self.beam(a, b, 8, INK, "cables", sides=4, covered=("start", "end"))

        # Small status light and a physical slide handle remain readable mid-distance.
        self.front(220, 1810, -173, 180, 34, trim_rect(STATUS, 2), "display")
        self.box(220, 1240, -160, 240, 30, 36, BRASS, "display", covered=("bottom",))


def glb(mesh):
    data = bytearray()
    views, accessors = [], []

    def stream(rows, fmt, kind, component):
        start = len(data)
        for row in rows:
            data.extend(pack("<" + fmt, *row))
        views.append(dict(buffer=0, byteOffset=start, byteLength=len(data) - start))
        accessors.append(dict(bufferView=len(views) - 1, count=len(rows),
                              type=kind, componentType=component))

    positions, normals, uvs = zip(*mesh.vertices)
    stream(positions, "3f", "VEC3", 5126)
    accessors[0].update(min=list(map(min, zip(*positions))), max=list(map(max, zip(*positions))))
    stream(normals, "3f", "VEC3", 5126)
    stream(uvs, "2f", "VEC2", 5126)
    stream([(i,) for i in mesh.indices], "H", "SCALAR", 5123)
    primitive = dict(attributes=dict(POSITION=0, NORMAL=1, TEXCOORD_0=2), indices=3, material=0)
    surface = dict(baseColorFactor=[1, 1, 1, 1], metallicFactor=0, roughnessFactor=0.45)
    doc = dict(
        asset=dict(version="2.0"),
        buffers=[dict(byteLength=len(data))], bufferViews=views, accessors=accessors,
        meshes=[dict(primitives=[primitive])], materials=[dict(pbrMetallicRoughness=surface)],
    )
    header = json.dumps(doc, separators=(",", ":"), allow_nan=False).encode("ascii")
    header += b" " * (-len(header) % 4)
    data += bytes(-len(data) % 4)
    return (pack("<4sIII4s", b"glTF", 2, 28 + len(header) + len(data), len(header), b"JSON")
            + header + pack("<I4s", len(data), b"BIN\0") + data)


FONT = {
    "A": ["01110", "10001", "10001", "11111", "10001", "10001", "10001"],
    "B": ["11110", "10001", "10001", "11110", "10001", "10001", "11110"],
    "C": ["01111", "10000", "10000", "10000", "10000", "10000", "01111"],
    "D": ["11110", "10001", "10001", "10001", "10001", "10001", "11110"],
    "E": ["11111", "10000", "10000", "11110", "10000", "10000", "11111"],
    "F": ["11111", "10000", "10000", "11110", "10000", "10000", "10000"],
    "G": ["01111", "10000", "10000", "10111", "10001", "10001", "01111"],
    "H": ["10001", "10001", "10001", "11111", "10001", "10001", "10001"],
    "I": ["11111", "00100", "00100", "00100", "00100", "00100", "11111"],
    "J": ["00111", "00010", "00010", "00010", "10010", "10010", "01100"],
    "K": ["10001", "10010", "10100", "11000", "10100", "10010", "10001"],
    "L": ["10000", "10000", "10000", "10000", "10000", "10000", "11111"],
    "M": ["10001", "11011", "10101", "10101", "10001", "10001", "10001"],
    "N": ["10001", "11001", "10101", "10011", "10001", "10001", "10001"],
    "O": ["01110", "10001", "10001", "10001", "10001", "10001", "01110"],
    "P": ["11110", "10001", "10001", "11110", "10000", "10000", "10000"],
    "Q": ["01110", "10001", "10001", "10001", "10101", "10010", "01101"],
    "R": ["11110", "10001", "10001", "11110", "10100", "10010", "10001"],
    "S": ["01111", "10000", "10000", "01110", "00001", "00001", "11110"],
    "T": ["11111", "00100", "00100", "00100", "00100", "00100", "00100"],
    "U": ["10001", "10001", "10001", "10001", "10001", "10001", "01110"],
    "V": ["10001", "10001", "10001", "10001", "10001", "01010", "00100"],
    "W": ["10001", "10001", "10001", "10101", "10101", "10101", "01010"],
    "X": ["10001", "10001", "01010", "00100", "01010", "10001", "10001"],
    "Y": ["10001", "10001", "01010", "00100", "00100", "00100", "00100"],
    "Z": ["11111", "00001", "00010", "00100", "01000", "10000", "11111"],
    "0": ["01110", "10001", "10011", "10101", "11001", "10001", "01110"],
    "1": ["00100", "01100", "00100", "00100", "00100", "00100", "01110"],
    "2": ["01110", "10001", "00001", "00010", "00100", "01000", "11111"],
    "3": ["11110", "00001", "00001", "01110", "00001", "00001", "11110"],
    "4": ["00010", "00110", "01010", "10010", "11111", "00010", "00010"],
    "5": ["11111", "10000", "10000", "11110", "00001", "00001", "11110"],
    "6": ["01110", "10000", "10000", "11110", "10001", "10001", "01110"],
    "7": ["11111", "00001", "00010", "00100", "01000", "01000", "01000"],
    "8": ["01110", "10001", "10001", "01110", "10001", "10001", "01110"],
    "9": ["01110", "10001", "10001", "01111", "00001", "00001", "01110"],
    "-": ["00000", "00000", "00000", "11111", "00000", "00000", "00000"],
    " ": ["00000"] * 7,
}

ALBUMS = [
    ("ORBIT", (18, 32, 48), (44, 205, 222), (242, 196, 92)),
    ("LUMEN", (45, 20, 38), (244, 91, 117), (255, 214, 153)),
    ("NIMBUS", (18, 42, 36), (80, 198, 145), (220, 240, 211)),
    ("QUARTZ", (38, 26, 55), (170, 125, 235), (242, 205, 255)),
    ("VELUM", (52, 30, 18), (230, 137, 55), (255, 226, 173)),
    ("ION", (15, 35, 52), (77, 151, 255), (157, 231, 255)),
    ("SABLE", (38, 38, 42), (184, 190, 202), (255, 239, 196)),
    ("ECHO", (45, 18, 24), (232, 74, 74), (255, 205, 178)),
]


class Sheet:
    def __init__(self):
        self.bytes = bytearray(SHEET_SIZE * SHEET_SIZE * 4)

    def pixel(self, x, y, color):
        if 0 <= x < SHEET_SIZE and 0 <= y < SHEET_SIZE:
            i = (y * SHEET_SIZE + x) * 4
            self.bytes[i:i + 4] = bytes((*color[:3], 255))

    def rect(self, x, y, w, h, color):
        for yy in range(y, y + h):
            for xx in range(x, x + w):
                self.pixel(xx, yy, color)

    def line(self, a, b, color, width=1):
        x0, y0 = a
        x1, y1 = b
        dx, sx = abs(x1 - x0), 1 if x0 < x1 else -1
        dy, sy = -abs(y1 - y0), 1 if y0 < y1 else -1
        error = dx + dy
        while True:
            self.rect(x0 - width // 2, y0 - width // 2, width, width, color)
            if x0 == x1 and y0 == y1:
                break
            twice = 2 * error
            if twice >= dy:
                error += dy
                x0 += sx
            if twice <= dx:
                error += dx
                y0 += sy

    def circle(self, cx, cy, radius, color, inner=0):
        for y in range(cy - radius, cy + radius + 1):
            for x in range(cx - radius, cx + radius + 1):
                d = (x - cx) ** 2 + (y - cy) ** 2
                if inner * inner <= d <= radius * radius:
                    self.pixel(x, y, color)

    def text(self, text, x, y, scale, color):
        for char in text:
            glyph = FONT[char]
            for row, bits in enumerate(glyph):
                for col, bit in enumerate(bits):
                    if bit == "1":
                        self.rect(x + col * scale, y + row * scale, scale, scale, color)
            x += 6 * scale


def paint_trim(sheet):
    colors = [
        (20, 25, 35), (190, 133, 55), (91, 52, 35), (232, 214, 176),
        (24, 174, 213), (255, 197, 92), (133, 157, 174), (10, 12, 20),
        (31, 45, 57), (49, 33, 45), (64, 43, 32), (19, 29, 43),
        (106, 65, 40), (24, 22, 28), (222, 190, 125), (44, 37, 33),
    ]
    for tile in range(32):
        x0, y0 = (tile % 8) * 64, 256 + (tile // 8) * 64
        base = colors[tile % len(colors)]
        sheet.rect(x0, y0, 64, 64, tuple(c // 3 for c in base))
        sheet.rect(x0 + 5, y0 + 5, 54, 54, base)
        for y in range(5, 59):
            for x in range(5, 59):
                value = ((x * 17 + y * 31 + tile * 13) % 19) - 9
                c = tuple(max(0, min(255, channel + value)) for channel in base)
                sheet.pixel(x0 + x, y0 + y, c)
        if tile == ACOUSTIC:
            for x in range(8, 60, 8):
                sheet.line((x0 + x, y0 + 7), (x0 + x, y0 + 56), (12, 18, 25), 2)
        elif tile in (CEDAR, CONSOLE, BIN):
            for y in range(9, 59, 9):
                sheet.line((x0 + 6, y0 + y), (x0 + 57, y0 + y + 3), (43, 27, 24))
        elif tile == FELT:
            for y in range(8, 58, 4):
                for x in range(8, 58, 4):
                    sheet.pixel(x0 + x, y0 + y, (101, 71, 82))
        elif tile == DISPLAY:
            sheet.rect(x0 + 9, y0 + 9, 46, 46, (8, 18, 29))
            sheet.rect(x0 + 12, y0 + 12, 40, 40, (22, 55, 72))
    # Reserve the complete padded rectangle of each wide trim island.
    # Use tile coordinates for every mark, including lettering.
    def panel(tile, span, color):
        x, y, width, height = trim_rect(tile, span)
        sheet.rect(x, y, width, height, color)
        return x, y

    dark = (10, 17, 27)
    gold = (253, 182, 80)
    aqua = (67, 214, 232)
    edge = (67, 79, 88)
    x, y = panel(ORBIT_SIGN, 4, dark)
    sheet.text("ORBIT", x + 15, y + 18, 4, aqua)
    sheet.text("RECORDS", x + 153, y + 21, 3, gold)
    x, y = panel(RAIL, 2, (36, 52, 68))
    sheet.rect(x + 6, y + 20, 116, 10, edge)
    x, y = panel(STATUS, 2, dark)
    sheet.text("PLAY", x + 17, y + 21, 3, aqua)
    sheet.circle(x + 103, y + 31, 8, gold)

    # Record crate, copper bands, product label.
    x, y = panel(BIN, 2, (74, 39, 27))
    for u in range(7, 121, 12):
        sheet.rect(x + u, y + 6, 2, 52, (36, 22, 21))
        sheet.rect(x + u + 2, y + 6, 1, 52, (130, 73, 44))
    for v in (9, 49):
        sheet.rect(x + 5, y + v, 118, 4, (165, 93, 49))
    sheet.rect(x + 30, y + 20, 68, 24, dark)
    sheet.text("45 RPM", x + 46, y + 29, 1, gold)

    # Stereo receiver with two recessed speakers and vertical VU meters.
    x, y = panel(AMP, 4, (36, 36, 42))
    for side in (53, 203):
        for r, color in [(26, dark), (23, edge), (22, dark), (18, (44, 48, 54)),
                         (16, (20, 24, 35)), (8, (99, 57, 40)), (6, gold)]:
            sheet.circle(x + side, y + 32, r, color)
    sheet.rect(x + 90, y + 10, 76, 44, dark)
    sheet.text("STEREO", x + 110, y + 15, 1, (192, 209, 213))
    for i in range(16):
        for v in range(1 + (i * 7 + i // 2) % 6):
            sheet.rect(x + 97 + i * 4, y + 46 - v * 3, 3, 2, gold if v > 3 else aqua)
    panel(STRIP, 1, (61, 173, 196))

    # Ribbed timber with a baked falloff towards floor and canopy.
    x, y = panel(SIDE, 1, dark)
    for u in range(64):
        for v in range(64):
            glow = 44 + min(24, v, 63 - v) * 3
            factor = [30, 125, 96, 84, 77, 71][u % 6]
            sheet.pixel(x + u, y + v, tuple(c * factor * glow // 10000 for c in (116, 65, 43)))

    # A grooved record. The centre label is a separate disc.
    x, y = panel(LABEL, 1, (13, 17, 25))
    for r in range(8, 27, 2):
        sheet.circle(x + 32, y + 32, r, (42, 49, 61), r - 1)


def paint_album(sheet, island, run):
    title, dark, accent, light = ALBUMS[island]
    if run == "B":
        dark = tuple(min(255, c + (18 if i == island % 3 else 7)) for i, c in enumerate(dark))
        accent, light = light, accent
    x0, y0 = (island % 4) * 128, (island // 4) * 128
    gutter = tuple(c // 3 for c in dark)
    sheet.rect(x0, y0, 128, 128, gutter)
    sheet.rect(x0 + 8, y0 + 8, 112, 112, dark)
    sheet.rect(x0 + 12, y0 + 12, 104, 104, tuple(min(255, c + 8) for c in dark))
    cx, cy = x0 + 64, y0 + 57
    if island == 0:
        sheet.circle(cx, cy, 31, accent, 23 if run == "A" else 27)
        sheet.circle(cx, cy, 8, light)
        sheet.line((x0 + 20, y0 + 88), (x0 + 108, y0 + 26), light, 3)
    elif island == 1:
        sheet.circle(cx, cy, 30, accent, 20)
        for dx in (-36, 0, 36):
            sheet.line((cx + dx, y0 + 25), (cx + dx, y0 + 89), light, 4)
    elif island == 2:
        for r in (12, 23, 34):
            sheet.circle(cx, cy, r, accent if r != 23 else light, r - 5)
        sheet.rect(x0 + 18, y0 + 54, 92, 8, dark)
    elif island == 3:
        for i in range(4):
            sheet.line((x0 + 20 + i * 8, y0 + 88 - i * 12),
                       (x0 + 68 + i * 8, y0 + 26 + i * 12), accent, 5)
        sheet.circle(cx + 20, cy - 12, 13, light)
    elif island == 4:
        for i in range(5):
            h = 18 + (i * 17) % 45
            sheet.rect(x0 + 22 + i * 17, y0 + 88 - h, 10, h, accent if i % 2 else light)
    elif island == 5:
        sheet.circle(cx, cy, 34, accent, 29)
        sheet.circle(cx, cy, 18, light, 13)
        sheet.circle(cx, cy, 6, accent)
    elif island == 6:
        for i in range(4):
            sheet.rect(x0 + 20 + i * 23, y0 + 25 + (i % 2) * 14, 18, 62 - (i % 2) * 28,
                       accent if i % 2 else light)
    else:
        for r in (12, 24, 36):
            sheet.circle(cx - 12, cy, r, accent, r - 4)
        sheet.rect(x0 + 72, y0 + 22, 8, 72, light)
    # Titles and catalogue ink stay inside the safe area, away from all gutters.
    sheet.text(title, x0 + 14, y0 + 14, 2, light)
    sheet.text(f"OB-{island + 1:02d}{run}", x0 + 14, y0 + 108, 1, light)
    if run == "B":
        sheet.line((x0 + 14, y0 + 101), (x0 + 112, y0 + 101), accent, 2)


def sheet(run):
    result = Sheet()
    paint_trim(result)
    for island in range(8):
        paint_album(result, island, run)
    return bytes(result.bytes)


def bounds(mesh):
    positions = [v[0] for v in mesh.vertices]
    return {
        "min": [min(p[i] for p in positions) for i in range(3)],
        "max": [max(p[i] for p in positions) for i in range(3)],
    }


def emission_report(mesh):
    """Independently compare intended fans, actual indices and recorded counts."""
    intended_groups = Counter()
    actual_groups = Counter()
    manifest_groups = Counter()
    vertex_cursor = 0
    index_cursor = 0
    complete = True
    for record in mesh.records:
        group = record["group"]
        count = len(record["points"])
        intended = count - 2
        actual = (record["index_end"] - record["index_start"]) // 3
        recorded = record["emitted_triangles"]
        intended_groups[group] += intended
        actual_groups[group] += actual
        manifest_groups[group] += recorded
        complete &= record["vertex_start"] == vertex_cursor
        complete &= record["index_start"] == index_cursor
        complete &= record["vertex_end"] - record["vertex_start"] == count
        complete &= len(record["uv"]) == count
        x, y, w, h = record["rect"]
        padding = record["padding"]
        complete &= all(
            x + padding <= s <= x + w - padding
            and y + padding <= t <= y + h - padding
            for s, t in record["uv"]
        )
        if count > 4:
            area = 0
            for i in range(1, count - 1):
                a, b, c = record["uv"][0], record["uv"][i], record["uv"][i + 1]
                area += ((b[0] - a[0]) * (c[1] - a[1])
                         - (b[1] - a[1]) * (c[0] - a[0]))
            drop = max(range(3), key=lambda axis: abs(record["normal"][axis]))
            complete &= area * record["normal"][drop] < 0
        complete &= actual == intended == recorded
        expected = []
        for i in range(1, count - 1):
            expected.extend((
                record["vertex_start"],
                record["vertex_start"] + i,
                record["vertex_start"] + i + 1,
            ))
        complete &= mesh.indices[record["index_start"]:record["index_end"]] == expected
        vertex_cursor = record["vertex_end"]
        index_cursor = record["index_end"]
    intended = sum(intended_groups.values())
    actual = len(mesh.indices) // 3
    manifest = sum(manifest_groups.values())
    actual_group_sum = sum(actual_groups.values())
    complete &= vertex_cursor == len(mesh.vertices)
    complete &= index_cursor == len(mesh.indices)
    complete &= actual == actual_group_sum
    complete &= intended == actual == manifest == actual_group_sum
    return {
        "intended_fan": intended,
        "actual_emitted": actual,
        "manifest_group_sum": manifest,
        "actual_group_sum": actual_group_sum,
        "missing_vs_intended": intended - actual,
        "manifest_minus_actual": manifest - actual,
        "polygonal_caps": sum(len(record["points"]) > 4 for record in mesh.records),
        "intended_groups": dict(sorted(intended_groups.items())),
        "actual_groups": dict(sorted(actual_groups.items())),
        "manifest_groups": dict(sorted(manifest_groups.items())),
        "complete": bool(complete),
    }


def validate_emission(mesh):
    report = emission_report(mesh)
    assert report["complete"], f"emission/manifest incompleteness: {report}"
    return report


def validate(mesh):
    emission = validate_emission(mesh)
    assert len(mesh.vertices) < 65536, "the established importer's u16 index domain"
    assert len(mesh.indices) % 3 == 0
    for record in mesh.records:
        points = record["points"]
        normal = record["normal"]
        for i in range(1, len(points) - 1):
            a, b, c = points[0], points[i], points[i + 1]
            n = cross(sub(b, a), sub(c, a))
            dot = sum(x * y for x, y in zip(n, normal))
            assert dot > 0, f"reversed or degenerate {record['group']} triangle"
    for position, normal, uv in mesh.vertices:
        assert all(0.0 <= c <= 1.0 for c in uv)
        assert abs(sum(c * c for c in normal) - 1.0) < 0.0001
    b = bounds(mesh)
    assert b["min"][0] >= -0.85 and b["max"][0] <= 0.85
    assert b["min"][1] >= 0.0 and b["max"][1] <= 2.62
    assert b["max"][2] <= 1.121
    # Wide trim allocations may never bleed onto another mesh surface.
    for record in mesh.records:
        rx, ry, rw, rh = record["rect"]
        for tile, span in [(ORBIT_SIGN, 4), (RAIL, 2), (BIN, 2), (STATUS, 2), (AMP, 4)]:
            x, y, w, h = trim_rect(tile, span)
            if rx < x + w and x < rx + rw and ry < y + h and y < ry + rh:
                assert record["rect"] == (x, y, w, h), record["group"]
    # The central entrance path is clear from the console to the street.
    for record in mesh.records:
        if record["group"] == "shell":
            continue
        for x, y, z in record["points"]:
            if record["group"] in ("headphones", "cables"):
                assert x < 762, "equipment intersects the side wall"
            if 420 < z <= 1120 and 80 < y < 2280:
                assert abs(x) >= 350, f"entrance obstruction {record['group']} at {(x, y, z)}"
    return emission


def geometry_summary(mesh, payload, emission):
    groups = emission["actual_groups"]
    assert sum(groups.values()) == len(mesh.indices) // 3
    return {
        "vertices": len(mesh.vertices),
        "triangles": len(mesh.indices) // 3,
        "glb_bytes": len(payload),
        "indexed_vertex_bytes": len(mesh.vertices) * 32,
        "index_bytes": len(mesh.indices) * 2,
        "flat_vertex_bytes_per_placement": len(mesh.indices) * 32,
        "group_triangles": dict(sorted(groups.items())),
        "covered_faces_omitted_at_emission": dict(sorted(mesh.omitted.items())),
        "bounds": bounds(mesh),
    }


def generate():
    full = Mesh()
    mid = Mesh(mid=True)
    full.build()
    mid.build()
    full_emission = validate(full)
    mid_emission = validate(mid)

    def shell(mesh):
        records = [record for record in mesh.records if record["group"] == "shell"]
        assert sum(record["emitted_triangles"] for record in records) == 92
        return [
            (
                record["points"], record["uv"],
                mesh.vertices[record["vertex_start"]:record["vertex_end"]],
                mesh.indices[record["index_start"]:record["index_end"]],
            )
            for record in records
        ]

    assert shell(full) == shell(mid), "the explicit mid option changed the emitted outer shell"
    full_glb, mid_glb = glb(full), glb(mid)
    sheet_a, sheet_b = sheet("A"), sheet("B")
    assert sheet_a[256 * SHEET_SIZE * 4:] == sheet_b[256 * SHEET_SIZE * 4:]
    assert sheet_a[:256 * SHEET_SIZE * 4] != sheet_b[:256 * SHEET_SIZE * 4]
    payloads = {
        "orbit_booth.glb": full_glb,
        "orbit_booth_mid.glb": mid_glb,
        "orbit_sheet_a.rgba": sheet_a,
        "orbit_sheet_b.rgba": sheet_b,
    }
    manifest = {
        "attribution": ATTRIBUTION,
        "source_sha256": sha256(Path(__file__).read_bytes()).hexdigest(),
        "coordinates": {
            "units": "metres in GLB; integer millimetres in source",
            "up": "+Y", "street": "+Z", "uv_origin": "top-left",
            "pivot": [0.0, 0.0, 0.0],
        },
        "layout": {
            "shop": "ORBIT", "lot": 0, "door_bay": 1,
            "non_door_bay_centres_x": PLACEMENT_X,
            "placement_album_island_rotation": PLACEMENT_ISLAND_ROTATION,
            "bay_pitch_m": 1.82, "maximum_width_m": 1.70,
            "canopy_underside_m": 2.71, "booth_max_y_m": 2.62,
            "canopy_clearance_m": 0.09,
            "authored_walk_min_z_m": 1.50,
            "booth_max_z_m": 1.121,
            "walk_lane_buffer_m": 0.379,
            "entrance_clear_x_m": [-0.35, 0.35],
            "entrance_clear_z_m": [0.42, 1.12],
            "entrance_clear_y_m": [0.08, 2.28],
        },
        "contact_shadows_relative_to_pivot": CONTACT_STAMPS,
        "uv": {
            "extent": [SHEET_SIZE, SHEET_SIZE],
            "album_region_px": [0, 0, 512, 256],
            "trim_region_px": [0, 256, 512, 256],
            "album_islands": 8, "album_island_px": [128, 128],
            "album_padding_px": ALBUM_PADDING, "trim_padding_px": TRIM_PADDING,
            "orientation": "geometry bottom maps to higher V; geometry top maps to lower V",
        },
        "print_runs": {
            "A": "orbit_sheet_a.rgba", "B": "orbit_sheet_b.rgba",
            "trim_bytes_identical": True, "album_bytes_differ": True,
            "selection": "existing ProjectService active sign reference; no material schema",
        },
        "geometry": {
            "full": geometry_summary(full, full_glb, full_emission),
            "mid_distance": geometry_summary(mid, mid_glb, mid_emission),
        },
        "assets": {
            name: {
                "bytes": len(payload), "sha256": sha256(payload).hexdigest(),
                "content_id": "sha256:" + sha256(payload).hexdigest(),
            }
            for name, payload in sorted(payloads.items())
        },
    }
    payloads["generation_manifest.json"] = (
        json.dumps(manifest, indent=2, sort_keys=True, allow_nan=False) + "\n"
    ).encode("utf-8")
    return payloads, full, mid


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="verify all artifacts without writing")
    args = parser.parse_args()
    payloads, full, mid = generate()
    for name, payload in payloads.items():
        output = ROOT / name
        if args.check:
            if not output.exists() or output.read_bytes() != payload:
                raise SystemExit(f"{name} differs from its deterministic source")
        else:
            output.write_bytes(payload)
    for name, mesh in (("full", full), ("mid_distance", mid)):
        payload = payloads["orbit_booth.glb" if name == "full" else "orbit_booth_mid.glb"]
        print(name, len(mesh.vertices), "vertices,", len(mesh.indices) // 3, "triangles,",
              len(payload), "bytes", sha256(payload).hexdigest())
    for name in ("orbit_sheet_a.rgba", "orbit_sheet_b.rgba"):
        payload = payloads[name]
        print(name, len(payload), "bytes", sha256(payload).hexdigest())
    print("byte-for-byte regeneration:", "PASS" if args.check else "WROTE")


if __name__ == "__main__":
    main()
