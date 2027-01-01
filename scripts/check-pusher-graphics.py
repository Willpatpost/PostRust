"""Independently check raw Pusher depth pairs or compare two Marquee captures."""

import argparse
import hashlib
import math
from pathlib import Path
import struct


def depth(bits):
    value, = struct.unpack(">f", bytes.fromhex(bits))
    if not math.isfinite(value) or not 0 <= value <= 1:
        raise ValueError(f"invalid depth {bits}")
    return value


def check_depth(log):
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
        samples[pose] = depth(cpu), depth(gpu)
    # The fixed room moves 76 samples in each map. Reject missing,
    # repeated and stationary samples even when their error is zero.
    if len(pairs) != 76:
        raise ValueError(f"expected 76 moved texels, got {len(pairs)}")
    # Hash only the CPU-selected coordinates and poses in scan order.
    # Independent of either side's depth values (M0 cd0d2847).
    if coverage.hexdigest() != "2d981e939bb7dd519ca1d759b210e0061a51e9be4ffa9557966946b96b843bcf":
        raise ValueError("Pusher comparison coordinates or poses changed")
    if "76 CPU-moved texels, 76 GPU-differing texels, 152 depth comparisons" not in text:
        raise ValueError("missing or inconsistent full-map coverage")
    errors = []
    for pixel, samples in pairs.items():
        if samples.keys() != {"rest", "push"}:
            raise ValueError(f"missing pose at {pixel}")
        if any(a == b for a, b in zip(samples["rest"], samples["push"])):
            raise ValueError(f"stationary sample at {pixel}")
        for pose, (cpu, gpu) in samples.items():
            errors.append((abs(cpu - gpu), pixel, pose, cpu, gpu))
    error, pixel, pose, cpu, gpu = max(errors)
    print(f"{len(errors)} depths, max {error} at {pixel} {pose}, CPU {cpu}, GPU {gpu}")
    return error <= 3e-7


def check_views(left, right):
    names = {p.name for p in left.glob("*.ppm")}
    if len(names) != 14 or names != {p.name for p in right.glob("*.ppm")}:
        raise ValueError("expected the same 14 Marquee views")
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
    args = parser.parse_args()
    passed = check_depth(args.depth) if args.depth else check_views(*args.views)
    raise SystemExit(0 if passed else 1)
