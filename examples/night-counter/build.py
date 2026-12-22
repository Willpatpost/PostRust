"""Build the original Night Market counter. Only Python's standard library is needed."""
import argparse
from hashlib import sha256
import json
from math import isqrt
from pathlib import Path
from struct import pack


# Millimetres. +Z faces the street. The UV sheet has eight columns, four rows.
# The two finishes share UV islands. The example selects the half at placement.
IRON, BRASS, CEDAR, PAPER, LACQUER, LIGHT, CHROME, INK = range(8)
TILES, FLUTES, PORCELAIN, STONE, SOY, CHILLI, TEA, MILK = range(8, 16)
MENU, SPECIAL, CURTAIN, LOGO, STRIPE, RICE, SAUCE = 16, 20, 22, 24, 26, 28, 29
vertices = []
indices = []


def face(points, tile, span=1):
    # Fixed-point normalization keeps the offline output independent of libm.
    u, v = ([b - a for a, b in zip(points[0], p)] for p in (points[1], points[-1]))
    n = [u[i-2] * v[i-1] - u[i-1] * v[i-2] for i in range(3)]
    length = isqrt(sum(c*c for c in n) << 48)
    if not length:
        raise ValueError(f"degenerate face {points}")
    normal = tuple((c << 24) / length for c in n)
    x, y = (tile % 8) * 64, (tile // 8) * 64
    left, right = x + 5, x + 64 * span - 5
    uv = [(left, y+59), (right, y+59), (right, y+5), (left, y+5)]
    first = len(vertices)
    for p, (s, t) in zip(points, uv):
        vertices.append((tuple(c / 1000 for c in p), normal, (s / 512, t / 256)))
    indices.extend((first, first+1, first+2))
    if len(points) == 4:
        indices.extend((first, first+2, first+3))


def front(x, y, z, w, h, tile, span=1):
    a, b = x - w // 2, x + w // 2
    face([(a,y,z), (b,y,z), (b,y+h,z), (a,y+h,z)], tile, span)


def box(x, y, z, w, h, depth, tile, cap=None):
    a, b = x - w // 2, x + w // 2
    c, d = z - depth // 2, z + depth // 2
    top = y + h
    foot = [(a,y,d), (b,y,d), (b,y,c), (a,y,c)]
    lid = [(a,top,d), (b,top,d), (b,top,c), (a,top,c)]
    for i in range(4):
        face([foot[i-1], foot[i], lid[i], lid[i-1]], tile)
    face(lid, tile if cap is None else cap)
    face(foot[::-1], tile)


# Circle in thousandths, ordered for an upward-facing cap.
RING = [(1000,0), (866,-500), (500,-866), (0,-1000), (-500,-866), (-866,-500),
        (-1000,0), (-866,500), (-500,866), (0,1000), (500,866), (866,500)]


def turn(x, z, y, radius, bands, lid=None):
    """Lathed profile. Each next ring supplies the finish below it."""
    def ring(height, r):
        return [(x + round(u*r/1000), height, z + round(v*r/1000)) for u, v in RING]
    lower = ring(y, radius)
    for height, radius, tile in bands:
        upper = ring(height, radius)
        for i in range(len(RING)):
            face([lower[i-1], lower[i], upper[i], upper[i-1]], tile)
        lower = upper
    if lid is not None:
        for i in range(len(RING)):
            face([lower[i-1], lower[i], (x, height, z)], lid)


def build():
    # Tiled recess and reeded posts with brass collars.
    box(0, 90, -354, 1740, 2520, 80, IRON)
    front(0, 965, -308, 1660, 1360, TILES)
    for side in (-1, 1):
        box(side*834, 90, -23, 68, 2540, 620, CEDAR)
        front(side*834, 155, 289, 54, 2380, FLUTES)
        for y in (115, 875, 2110, 2510):
            box(side*834, y, 285, 78, 24, 24, BRASS)
        box(side*780, 972, -205, 24, 1180, 28, LIGHT)

    # A row of lit bottles, inset order boards and split fabric banners.
    box(0, 1480, -164, 1596, 44, 288, CEDAR)
    box(0, 1460, -35, 1520, 18, 22, LIGHT)
    for i in range(9):
        x = (i-4)*156
        h = 1690 + [58, 0, 35, 10][i % 4]
        color = (SOY, CHILLI, TEA, MILK)[i % 4]
        turn(x, -122, 1524, 46, [(h,46,color), (h+42,19,INK), (h+79,19,BRASS)], BRASS)
        front(x, 1566, -74, 62, 82, PAPER)
        front(x, 1576, -73, 20, 62, color)
    box(0, 1870, -45, 1580, 380, 98, BRASS)
    front(-250, 1889, 6, 1040, 342, MENU, 4)
    front(531, 1889, 6, 478, 342, SPECIAL, 2)
    box(0, 2560, 80, 1680, 72, 740, INK)
    box(0, 2530, 353, 1480, 29, 40, LIGHT)
    for x in (-584, 0, 584):
        box(x, 2246, 398, 552, 325, 12, INK)
        front(x, 2252, 406, 548, 315, CURTAIN, 2)

    # A stone worktop. Tile 30 bakes the contact shade of the objects below.
    box(0, 91, 37, 1580, 746, 510, IRON)
    front(0, 150, 294, 1540, 662, FLUTES)
    front(0, 199, 298, 384, 376, LOGO, 2)
    box(0, 824, 173, 1632, 46, 674, LIGHT)
    box(0, 870, 224, 1740, 94, 948, STONE, cap=30)
    box(0, 894, 698, 1736, 10, 6, BRASS)
    front(0, 742, 297, 1520, 44, STRIPE, 2)
    for x in (-622, 622):
        turn(x, 88, 964, 73, [(1180, 73, PORCELAIN)], INK)
        for k in range(5):
            left = x-38+k*17
            lean = (k-2)*12
            face([(left,1178,100), (left+8,1178,100),
                  (left+8+lean,1340+k*6,100), (left+lean,1340+k*6,100)], CEDAR)
    turn(-175, 422, 967, 74, [(985,74,INK), (1085,154,PORCELAIN),
                               (1108,158,LACQUER), (1118,156,PAPER)], RICE)
    turn(155, 435, 967, 48, [(1068,62,PORCELAIN), (1080,62,BRASS)], SAUCE)
    for k in range(2):
        box(357+k*24, 964, 448, 12, 9, 306, CEDAR)
    # The split bamboo mat on the counter stops at the condiment cups.
    box(-60, 964, 428, 626, 3, 362, 31)
    # Swivel stool with a profiled foot, turned stem and upholstered rim.
    turn(0, 1030, 4, 172, [(25,172,IRON), (48,89,CHROME), (56,39,INK),
                           (212,32,CHROME), (222,108,IRON), (240,108,BRASS),
                           (250,32,IRON), (512,32,CHROME), (550,184,IRON),
                           (566,202,BRASS), (622,206,LACQUER), (642,179,LACQUER)], LACQUER)


def glb():
    data = bytearray()
    views, accessors = [], []

    def stream(rows, fmt, kind, component):
        start = len(data)
        for row in rows:
            data.extend(pack("<" + fmt, *row))
        views.append(dict(buffer=0, byteOffset=start, byteLength=len(data)-start))
        accessors.append(dict(bufferView=len(views)-1, count=len(rows),
                              type=kind, componentType=component))

    positions, normals, uvs = zip(*vertices)
    stream(positions, "3f", "VEC3", 5126)
    accessors[0].update(min=list(map(min, zip(*positions))), max=list(map(max, zip(*positions))))
    stream(normals, "3f", "VEC3", 5126)
    stream(uvs, "2f", "VEC2", 5126)
    stream([(i,) for i in indices], "H", "SCALAR", 5123)
    primitive = dict(attributes=dict(POSITION=0, NORMAL=1, TEXCOORD_0=2), indices=3, material=0)
    surface = dict(baseColorFactor=[1,1,1,1], metallicFactor=0, roughnessFactor=0.45)
    doc = dict(asset=dict(version="2.0"), buffers=[dict(byteLength=len(data))],
               bufferViews=views, accessors=accessors, meshes=[dict(primitives=[primitive])],
               materials=[dict(pbrMetallicRoughness=surface)])
    header = json.dumps(doc, separators=(",", ":"), allow_nan=False).encode("ascii")
    header += b" " * (-len(header) % 4)
    data += bytes(-len(data) % 4)
    return (pack("<4sIII4s", b"glTF", 2, 28+len(header)+len(data), len(header), b"JSON")
            + header + pack("<I4s", len(data), b"BIN\0") + data)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="verify without writing")
    args = parser.parse_args()
    build()
    output = Path(__file__).with_name("counter.glb")
    payload = glb()
    if args.check:
        if output.read_bytes() != payload:
            raise SystemExit("counter.glb differs from its source")
    else:
        output.write_bytes(payload)
    print(len(vertices), "vertices,", len(indices)//3, "triangles,", len(payload), "bytes",
          sha256(payload).hexdigest())
