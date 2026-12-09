"""Prepare a single, untransformed Blender mesh for PostRust's static importer."""

import argparse
import json
from pathlib import Path
import struct


def prepare_mesh(raw):
    if len(raw) < 20 or struct.unpack_from("<4sII", raw) != (b"glTF", 2, len(raw)):
        raise ValueError("Expected a complete Blender glTF 2.0 binary (.glb).")
    json_size, kind = struct.unpack_from("<I4s", raw, 12)
    end = 20 + json_size
    if kind != b"JSON" or json_size % 4 or end + 8 > len(raw):
        raise ValueError("Expected a padded JSON chunk followed by a BIN chunk.")
    bin_size, kind = struct.unpack_from("<I4s", raw, end)
    if kind != b"BIN\0" or bin_size % 4 or end + 8 + bin_size != len(raw):
        raise ValueError("Expected one complete BIN chunk.")
    doc = json.loads(raw[20:end])

    # Removing this wrapper preserves placement only for one root at identity.
    scenes = doc["scenes"]
    nodes = doc["nodes"]
    if not (
        doc["scene"] == 0
        and len(scenes) == 1
        and set(scenes[0]) <= {"nodes", "name"}
        and scenes[0]["nodes"] == [0]
        and len(nodes) == 1
        and set(nodes[0]) <= {"mesh", "name"}
        and nodes[0]["mesh"] == 0
        and len(doc["meshes"]) == 1
    ):
        raise ValueError(
            "Export only the ramp mesh. Apply object transforms in Blender "
            "and remove parenting before exporting."
        )
    del doc["scene"], doc["scenes"], doc["nodes"]
    doc["asset"].pop("generator", None)
    encoded = json.dumps(doc, separators=(",", ":"), allow_nan=False).encode("utf-8")
    encoded += b" " * (-len(encoded) % 4)
    binary_chunk = raw[end:]
    return (
        struct.pack("<4sII", b"glTF", 2, 20 + len(encoded) + len(binary_chunk))
        + struct.pack("<I4s", len(encoded), b"JSON")
        + encoded
        + binary_chunk
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="Blender's stock GLB export")
    parser.add_argument("output", type=Path, help="a new GLB path for import")
    args = parser.parse_args()
    try:
        with args.source.open("rb") as source:
            # The editor's admitted-mesh envelope accepts at most 64 MiB.
            raw = source.read(64 * 1024 * 1024 + 1)
        if len(raw) > 64 * 1024 * 1024:
            raise ValueError("This example accepts stock GLBs up to 64 MiB.")
        prepared = prepare_mesh(raw)
        output = args.output.open("xb")
        try:
            with output:
                output.write(prepared)
        except OSError:
            args.output.unlink(missing_ok=True)
            raise
    except (OSError, ValueError, KeyError, IndexError, TypeError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")
