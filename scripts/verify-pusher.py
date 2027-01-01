"""Recreate the saved room with the desktop CLI and challenge both verifiers."""

import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile


# The canonical 150-tick fixture predates the architecture campaign.
TRACE = "fd5fa4339f89af6e8ff2c21bd057425a117102e0d022ec416351822c85a7121e"


def require(condition, detail):
    if not condition:
        raise SystemExit(f"Pusher check failed: {detail}")


def exercise(desktop, headless, root):
    room = root / "saved room"
    report = root / "desktop.trace"

    def app(binary, command, *args, expected=0):
        result = subprocess.run([binary, "--app", command, room, *args],
                                capture_output=True, encoding="utf-8", timeout=90)
        require(result.returncode == expected,
                (binary, command, args, result.returncode, result.stdout, result.stderr))
        return result.stdout + result.stderr

    app(desktop, "new")
    app(desktop, "add-box", "Player", "0", "0", "2.5")
    app(desktop, "import-pusher", "2", "sample/pusher.glb")
    app(desktop, "pusher-record", "1", report, expected=1)
    require(not report.exists(), "missing collider published a report")
    app(desktop, "collider", "2")
    app(desktop, "pusher-record", "1", report)
    canonical = report.read_bytes()
    digest = hashlib.sha256(canonical).hexdigest()
    require(digest == TRACE, digest)

    for binary in desktop, headless:
        route = json.loads(app(binary, "route", "0", "-2.5", "1"))
        path = route["path"]
        require(route["reachable"] and len(path) == 29 and path[0] == [0, 2.5]
                and path[-1] == [0, -2.5], route)
        app(binary, "pusher-verify", "1", report)
        app(binary, "pusher-verify", "2", report, expected=1)
        lines = canonical.splitlines(keepends=True)
        lines[55] = lines[55].replace(b"impacts=1", b"impacts=0")
        changed = root / "changed.trace"
        changed.write_bytes(b"".join(lines))
        error = app(binary, "pusher-verify", "1", changed, expected=1)
        require("mismatch at tick 55" in error, error)

    copy = root / "headless.trace"
    app(headless, "pusher-record", "1", copy)
    require(copy.read_bytes() == canonical, "headless recording differs")
    app(desktop, "move", "2", "1", "0", "2.5")
    error = app(headless, "pusher-verify", "1", report, expected=1)
    require("mismatch at tick 0" in error, error)
    app(desktop, "move", "2", "0", "0", "2.5")

    # Corrupt each real payload separately, including the collider.
    assets = list((room / "assets").glob("?" * 64))
    require(len(assets) == 2, assets)
    for asset in sorted(assets):
        data = asset.read_bytes()
        asset.write_bytes(data[:-1] + bytes([data[-1] ^ 1]))
        app(headless, "pusher-verify", "1", report, expected=1)
        asset.write_bytes(data)
        app(headless, "pusher-verify", "1", report)
    print("Pusher replay and negative controls passed", digest)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="postrust-pusher-") as directory:
        exercise(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), Path(directory))
