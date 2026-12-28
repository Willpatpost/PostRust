"""Exercise public engine contracts on a disposable project. Stdout is comparable across builds."""

import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile


def require(ok, context):
    if not ok:
        raise SystemExit(f"foundations check failed: {context}")


def exercise(binary, root):
    def run(*args, expected=0):
        result = subprocess.run(
            [binary, *args], capture_output=True, encoding="utf-8", timeout=90
        )
        output = result.stdout + result.stderr
        require(result.returncode == expected,
                f"{args} exited {result.returncode}, expected {expected}\n{output}")
        return output

    def signature(*args, pattern):
        values = []
        for _ in range(2):
            output = run(*args)
            matches = re.findall(pattern, output)
            require(len(matches) == 1, output)
            values.append(matches[0])
        require(values[0] == values[1], (args, values))
        print(args[0], values[0])
        return values[0]

    signature("--fingerprint-selftest", pattern=r"state=[0-9a-f]{16}\b")
    signature("--save-selftest", pattern=r"save-fnv=[0-9a-f]{16}\b")
    signature("--sim", "--ticks", "360", "--presence", "tour",
              pattern=r"conservation true[\s\S]*?stage4=([a-f0-9]{16}) . held=([a-f0-9]{16}) . cfg=([a-f0-9]{16})")
    for mode, goal in (("player", ""), ("playable", "goal: COMPLETE"),
                       ("combat", "outcome: WON"), ("encounter", "outcome: WON")):
        signature(f"--{mode}-headless",
                  pattern=rf"{goal}[\s\S]*?movement ticks executed=([1-9]\d*) outstanding=0 "
                          r"due=\1 refused=0[\s\S]*?player-trace=([0-9a-f]{16})\b")

    room = root / "Route check"
    run("--app", "new", room)

    def route(length):
        result = json.loads(run("--app", "route", room, "0", "-2.5"))
        path = result["path"]
        require(result["reachable"] is True and len(path) == length, result)
        require(path[0] == [0, 2.5] and path[-1] == [0, -2.5], path)
        for (x, z), (u, v) in zip(path, path[1:]):
            require((abs(x - u), abs(z - v)) in ((0.25, 0), (0, 0.25)), path)
        print("route", path)

    route(29)
    blocked = json.loads(run("--app", "route", room, "0", "0"))
    require(blocked == {"reachable": False, "reason": "goal_blocked"}, blocked)
    run("--app", "move", room, "1", "2", "0", "0")
    route(21)
    run("--app", "move", room, "1", "8", "0", "0")
    refused = run("--app", "route", room, "0", "-2.5", expected=1)
    require("object 1 lies outside the Play room bounds" in refused
            and '"reachable"' not in refused, refused)
    run("--app", "move", room, "1", "0", "0", "0")
    require(json.loads(run("--app", "route", room, "0", "0")) == blocked,
            "route refusal did not preserve a recoverable project")

    # Exercise the public JSON contract across processes, including a name
    # that cannot be emitted as a Rust debug string or interpolated verbatim.
    name = 'Café "east"\\stand\t\n\x01'
    starter = {"id": 1, "name": "Crate", "parent": None, "translation": [0, 0, 0],
               "rotation": [0, 0, 0], "scale": [1, 1, 1], "geometry": "box"}
    added = json.loads(run("--app", "add-box", room, name, "2", "0", "0"))
    require(added == dict(starter, id=2, name=name, translation=[2, 0, 0]), added)
    listing = run("--app", "objects", room)
    require(json.loads(listing) == [starter, added], listing)
    selected = run("--app", "route", room, "0", "-2.5", "2")
    require(selected == run("--app", "route", room, "0", "-2.5"), selected)
    require(json.loads(run("--app", "route", room, "2", "0", "2")) == blocked, selected)
    missing = run("--app", "route", room, "0", "0", "3", expected=1)
    require("no object with ID 3" in missing and '"reachable"' not in missing, missing)
    require(run("--app", "objects", room) == listing, "inspection changed the scene")
    print("objects", listing.strip())

    report = root / "Replay check"
    run("--replay-record", report)
    for targets, expected in [(("210", "1", "91", "45", "91"), 0),
                              (("90", "0", "45", "90"), 3)]:
        batch = run("--replay-batch", report, *targets, expected=expected)
        require(re.findall(r"replay-batch: target (\d+)", batch) == list(targets), batch)
        verdicts = re.findall(r"replay-verify: verdict (\w+)", batch)
        require(verdicts == ["target" if t == "0" else "match" for t in targets], batch)
        print("batch", verdicts)
    layout = report / "inputs/reference-room/layout.json"
    original = layout.read_bytes()
    layout.write_bytes(original + b" ")
    mismatch = run("--replay-verify", report, expected=5)
    require("first-divergent-tick 0" in mismatch, mismatch)
    layout.write_bytes(original)
    verified = run("--replay-verify", report)
    require("verdict match" in verified, verified)
    print("replay divergence at 0, restored match")


if __name__ == "__main__":
    exe = Path(sys.argv[1]).resolve()
    if sys.platform == "win32" and not exe.suffix:
        exe = exe.with_suffix(".exe")
    with tempfile.TemporaryDirectory(prefix="postrust ") as directory:
        exercise(exe, Path(directory))
