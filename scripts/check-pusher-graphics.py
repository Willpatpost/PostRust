"""Independently check raw Pusher depth pairs or compare two Marquee captures."""

import argparse
import csv
import hashlib
import math
from pathlib import Path
import re
import struct


def depth(bits):
    if not re.fullmatch(r"[0-9a-f]{8}", bits):
        raise ValueError(f"invalid f32 bits {bits!r}")
    value, = struct.unpack(">f", bytes.fromhex(bits))
    if not math.isfinite(value) or not 0 <= value <= 1:
        raise ValueError(f"invalid depth {bits}")
    return value


def check_depth(log, report=None):
    rows = []
    pairs = {}
    coverage = hashlib.sha256()
    text = log.read_text(encoding="utf-8")
    for line in text.splitlines():
        if not line.startswith("texel,"):
            continue
        _, x, y, pose, cpu, gpu = line.split(",")
        coverage.update(f"{x},{y},{pose}\n".encode("ascii"))
        pixel = int(x), int(y)
        samples = pairs.setdefault(pixel, {})
        if pose not in ("rest", "push") or pose in samples:
            raise ValueError(f"unexpected {pose} at {pixel}")
        expected, actual = depth(cpu), depth(gpu)
        samples[pose] = expected, actual
        rows.append((*pixel, pose, cpu, gpu, expected, actual, abs(expected - actual)))
    # The fixed room moves 76 samples in each map. Reject missing,
    # repeated and stationary samples even when their error is zero.
    if len(pairs) != 76:
        raise ValueError(f"expected 76 moved texels, got {len(pairs)}")
    # Hash only the CPU-selected coordinates and poses in scan order.
    # Independent of either side's depth values (M0 cd0d2847).
    if coverage.hexdigest() != "2d981e939bb7dd519ca1d759b210e0061a51e9be4ffa9557966946b96b843bcf":
        raise ValueError("Pusher comparison coordinates or poses changed")
    summaries = [line for line in text.splitlines() if line.startswith("r4-1b shadow device leg:")]
    if len(summaries) != 1 or not re.fullmatch(
        r"r4-1b shadow device leg: 76 CPU-moved texels, 76 GPU-differing texels, "
        r"152 depth comparisons, max [|]Δdepth[|] [0-9]\.[0-9]{2}e-?[0-9]+", summaries[0]
    ):
        raise ValueError("missing, repeated or inconsistent full-map coverage")
    validation = [line for line in text.splitlines() if " validation warnings," in line]
    if len(validation) != 1 or not validation[0].endswith(": 0 validation warnings, 0 errors"):
        raise ValueError("expected one clean validation report")
    for pixel, samples in pairs.items():
        if samples.keys() != {"rest", "push"}:
            raise ValueError(f"missing pose at {pixel}")
        if any(a == b for a, b in zip(samples["rest"], samples["push"])):
            raise ValueError(f"stationary sample at {pixel}")
    if report:
        with report.open("x", newline="", encoding="utf-8") as stream:
            writer = csv.writer(stream)
            writer.writerow(("x", "y", "pose", "cpu_bits", "gpu_bits", "cpu", "gpu", "abs_error"))
            writer.writerows(rows)
    x, y, pose, _, _, cpu, gpu, error = max(rows, key=lambda row: row[-1])
    print(f"{len(rows)} depths, max {error} at ({x}, {y}) {pose}, CPU {cpu}, GPU {gpu}")
    if float(summaries[0].split()[-1]) != float(f"{error:.2e}"):
        raise ValueError("reported maximum disagrees with raw depth pairs")
    return error <= 3e-7


def check_views(left, right):
    views = "arcade arrival commute crossing dry entry hachi kiosk lamps lining matinee miso premiere return"
    names = {f"{view}.ppm" for view in views.split()}
    for directory in (left, right):
        if names != {p.name for p in directory.glob("*.ppm")}:
            raise ValueError(f"expected the 14 Marquee views in {directory}")
        if (directory / "arrival.ppm").read_bytes() == (directory / "dry.ppm").read_bytes():
            raise ValueError(f"wet and dry arrivals identical in {directory}")
    differing = 0
    header = b"P6\n1280 720\n255\n"
    for name in sorted(names):
        a, b = ((directory / name).read_bytes() for directory in (left, right))
        for frame in a, b:
            if not frame.startswith(header) or len(frame) != len(header) + 1280 * 720 * 3:
                raise ValueError(f"invalid PPM {name}")
        if a == b:
            continue
        differing += 1
        count = 0
        for i in range(len(header), len(a), 3):
            if a[i:i+3] != b[i:i+3]:
                if not count:
                    y, x = divmod((i - len(header)) // 3, 1280)
                    print(f"{name} first ({x},{y}) {a[i:i+3].hex()} != {b[i:i+3].hex()}", end=" ")
                count += 1
        print(f"{count} differing pixels")
    print(f"{differing} of {len(names)} views differ")
    return not differing


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--depth", type=Path, metavar="SHADOW_LOG")
    mode.add_argument("--views", type=Path, nargs=2, metavar=("LEFT", "RIGHT"))
    parser.add_argument("--csv", type=Path, metavar="NEW_DEPTH_REPORT")
    args = parser.parse_args()
    if args.csv and not args.depth:
        parser.error("--csv requires --depth")
    passed = check_depth(args.depth, args.csv) if args.depth else check_views(*args.views)
    raise SystemExit(0 if passed else 1)
