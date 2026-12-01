#!/usr/bin/env python3
"""Regenerates ``crate-mesh.glb`` and checks the committed bytes.

The alpha sample's crate-replacement mesh: a 1 x 1 x 1 box (the
reference room's crate local bounds, bottom-centre pivot —
``crates/engine-slice/assets/reference-room/layout.json``'s
``crate.local_min``/``local_max``) authored to the M5 glTF SUBSET
(``crates/engine-slice/src/app/gltf.rs``'s module doc is the
contract): ONE static mesh, ONE material, TRIANGLES, POSITION +
NORMAL + TEXCOORD_0 as FLOAT, u16 indices, tightly-packed
bufferViews, no scene graphs / skins / images — every value exactly
representable, so the bytes are deterministic on every platform.

The committed file is the authority (the battery pins its import);
this script is the provenance — the ``assets/reference-room/
generate_textures.py`` precedent (regenerate + ``--check``):

    py -3 generate_crate_mesh.py          # rewrite crate-mesh.glb
    py -3 generate_crate_mesh.py --check  # verify the committed bytes
"""

import struct
import sys
from pathlib import Path

# The six faces in fixed order (top, bottom, right, left, front,
# back). Each face: four corners as a quad walk, the outward normal,
# and the (0,0)/(1,0)/(1,1)/(0,1) UV corner pattern. All coordinates
# are exact binary fractions, so the f32 payload bytes are stable.
FACES = [
    # top (+Y): the box's lid at y = 1.
    (
        [(-0.5, 1.0, -0.5), (0.5, 1.0, -0.5), (0.5, 1.0, 0.5), (-0.5, 1.0, 0.5)],
        (0.0, 1.0, 0.0),
    ),
    # bottom (-Y): the resting face at y = 0.
    (
        [(-0.5, 0.0, -0.5), (-0.5, 0.0, 0.5), (0.5, 0.0, 0.5), (0.5, 0.0, -0.5)],
        (0.0, -1.0, 0.0),
    ),
    # right (+X).
    (
        [(0.5, 0.0, -0.5), (0.5, 1.0, -0.5), (0.5, 1.0, 0.5), (0.5, 0.0, 0.5)],
        (1.0, 0.0, 0.0),
    ),
    # left (-X).
    (
        [(-0.5, 0.0, -0.5), (-0.5, 0.0, 0.5), (-0.5, 1.0, 0.5), (-0.5, 1.0, -0.5)],
        (-1.0, 0.0, 0.0),
    ),
    # front (+Z): the room's open side.
    (
        [(-0.5, 0.0, 0.5), (0.5, 0.0, 0.5), (0.5, 1.0, 0.5), (-0.5, 1.0, 0.5)],
        (0.0, 0.0, 1.0),
    ),
    # back (-Z).
    (
        [(-0.5, 0.0, -0.5), (-0.5, 1.0, -0.5), (0.5, 1.0, -0.5), (0.5, 0.0, -0.5)],
        (0.0, 0.0, -1.0),
    ),
]

FACE_UVS = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]

# The one material's PBR factors: a timber-tone base color, a fully
# dielectric metallic factor (the specular maps to the hand-provable
# [0.04; 3] F0), and the default roughness (the ladder's 8 rung).
BASE_COLOR_FACTOR = [0.6, 0.4, 0.2, 1.0]
METALLIC_FACTOR = 0.0
ROUGHNESS_FACTOR = 1.0


def payload():
    """The BIN chunk bytes: positions, normals, UVs, then the u16
    index tail (the m5a battery's payload order — little-endian)."""
    positions = []
    normals = []
    uvs = []
    indices = []
    for face, (corners, normal) in enumerate(FACES):
        base = face * 4
        positions.extend(corners)
        normals.extend([normal] * 4)
        uvs.extend(FACE_UVS)
        # Two triangles over the quad walk — [0, 1, 2, 0, 2, 3].
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3])
    bytes_ = b""
    for position in positions:
        bytes_ += struct.pack("<3f", *position)
    for normal in normals:
        bytes_ += struct.pack("<3f", *normal)
    for uv in uvs:
        bytes_ += struct.pack("<2f", *uv)
    for index in indices:
        bytes_ += struct.pack("<H", index)
    return bytes_


def document(bin_length):
    """The JSON chunk text: the m5a subset's admitted members only
    (the importer's unknown-member discipline refuses anything it
    does not read, so every member here is one the subset defines)."""
    position_count = len(FACES) * 4
    index_count = len(FACES) * 6
    position_bytes = position_count * 12
    normal_bytes = position_count * 12
    uv_bytes = position_count * 8
    index_bytes = index_count * 2
    views = [
        (0, position_bytes, 34962),
        (position_bytes, normal_bytes, 34962),
        (position_bytes + normal_bytes, uv_bytes, 34962),
        (position_bytes + normal_bytes + uv_bytes, index_bytes, 34963),
    ]
    view_lines = ",\n".join(
        f'    {{ "buffer": 0, "byteOffset": {offset}, "byteLength": {length}, "target": {target} }}'
        for offset, length, target in views
    )
    accessors = f"""\

  "accessors": [
    {{ "bufferView": 0, "componentType": 5126, "count": {position_count}, "type": "VEC3", "max": [0.5, 1.0, 0.5], "min": [-0.5, 0.0, -0.5] }},
    {{ "bufferView": 1, "componentType": 5126, "count": {position_count}, "type": "VEC3" }},
    {{ "bufferView": 2, "componentType": 5126, "count": {position_count}, "type": "VEC2" }},
    {{ "bufferView": 3, "componentType": 5123, "count": {index_count}, "type": "SCALAR" }}
  ]"""
    return f"""{{
  "asset": {{ "version": "2.0" }},
  "meshes": [
    {{
      "primitives": [
        {{
          "attributes": {{ "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2 }},
          "indices": 3,
          "material": 0,
          "mode": 4
        }}
      ]
    }}
  ],
  "materials": [
    {{
      "pbrMetallicRoughness": {{
        "baseColorFactor": [{BASE_COLOR_FACTOR[0]}, {BASE_COLOR_FACTOR[1]}, {BASE_COLOR_FACTOR[2]}, {BASE_COLOR_FACTOR[3]}],
        "metallicFactor": {METALLIC_FACTOR},
        "roughnessFactor": {ROUGHNESS_FACTOR}
      }}
    }}
  ],
  "buffers": [ {{ "byteLength": {bin_length} }} ],
  "bufferViews": [
{view_lines}
  ],{accessors}
}}"""


def container():
    """The GLB: space-padded JSON chunk, zero-padded BIN chunk,
    4-byte alignment everywhere (the m5a container discipline)."""
    bin_ = payload()
    json_ = document(len(bin_)).encode("utf-8")
    while len(json_) % 4:
        json_ += b" "
    while len(bin_) % 4:
        bin_ += b"\x00"
    total = 12 + 8 + len(json_) + 8 + len(bin_)
    out = b"glTF"
    out += struct.pack("<I", 2)
    out += struct.pack("<I", total)
    out += struct.pack("<I", len(json_))
    out += b"JSON"
    out += json_
    out += struct.pack("<I", len(bin_))
    out += b"BIN\x00"
    out += bin_
    return out


def main():
    here = Path(__file__).resolve().parent
    target = here / "crate-mesh.glb"
    if "--check" in sys.argv[1:]:
        committed = target.read_bytes()
        expected = container()
        if committed == expected:
            print(f"crate-mesh.glb: the committed bytes are current ({len(committed)} bytes)")
            return 0
        print(
            f"crate-mesh.glb: the committed bytes are stale "
            f"({len(committed)} bytes vs the generator's {len(expected)})"
        )
        return 1
    target.write_bytes(container())
    print(f"crate-mesh.glb: regenerated ({target.stat().st_size} bytes)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
