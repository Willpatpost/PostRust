"""Review aid for direct source references and the slice's Cargo feature graph."""

from collections import Counter
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
SLICE = ROOT / "crates/engine-slice"

# Keep exceptions visible as presentation lifetime moves into one owner.
# Device tests in tests/ deliberately exercise native constructors directly.
PAIRS = {
    "src/presentation.rs",
    "src/app/hub/pusher_device.rs",
    "src/census/composition.rs",
    "src/encounter_benchmark.rs",
    "src/persist_demo/presentation.rs",
    "examples/night_market/main.rs",
    "examples/night_market/packing.rs",
    *{f"src/{mode}_demo.rs" for mode in (
        "combat", "corner", "encounter", "garage", "playable", "player"
    )},
}
PRODUCT = {
    "src/app.rs", "src/project_cli.rs", "src/physics_replay.rs",
    "src/replay_checkpoint.rs", "src/replay_report.rs",
    "src/presentation.rs", "src/movement.rs", "src/lighting.rs", "src/player_controls.rs",
}


def check_sources():
    expected = {path: Counter(ShellApp=1, Renderer=1) for path in PAIRS}
    expected["src/window_demo.rs"] = Counter(ShellApp=2)
    constructors = re.compile(r"\b(ShellApp|Renderer)\s*::\s*new\w*\s*\(")
    for folder in ("src", "examples"):
        for file in sorted((SLICE / folder).rglob("*.rs")):
            path = file.relative_to(SLICE).as_posix()
            source = re.sub(r"//[^\n]*", "", file.read_text(encoding="utf-8"))
            found = Counter(constructors.findall(source))
            allowed = expected.pop(path, Counter())
            if found != allowed:
                raise SystemExit(f"{path}: review native constructors {found}, expected {allowed}")
            if path in PRODUCT or path.startswith("src/app/"):
                # The controls test deliberately exercises the encounter demo.
                if path == "src/player_controls.rs":
                    source = source.partition("#[cfg(test)]\nmod tests {")[0]
                for line, text in enumerate(source.splitlines(), 1):
                    if re.search(r"\b\w+_demo\b", text):
                        raise SystemExit(f"{path}:{line}: review demo dependency {text.strip()}")
    if expected:
        raise SystemExit(f"missing constructor owners: {sorted(expected)}")


def check_graph():
    presentation = {"engine-renderer", "engine-shell"}
    for features in (None, "", "sqlite", "presentation"):
        args = ["cargo", "tree", "--locked", "-p", "engine-slice", "-e", "normal", "--prefix", "none"]
        if features is not None:
            args.append("--no-default-features")
            if features:
                args.extend(["--features", features])
        tree = subprocess.check_output(args, cwd=ROOT, text=True)
        names = {line.split()[0] for line in tree.splitlines() if line.strip()}
        expected = presentation if features in (None, "presentation") else set()
        if "engine-slice" not in names or names & presentation != expected:
            raise SystemExit(f"{args}: unexpected presentation dependencies {names & presentation}")


if __name__ == "__main__":
    check_sources()
    check_graph()
    print("Slice policy imports, native constructors and presentation dependencies checked")
