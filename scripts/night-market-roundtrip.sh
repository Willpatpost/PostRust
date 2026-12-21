#!/usr/bin/env bash
# Disposable Night Market CLI roundtrip. Requires bash, cargo and python3;
# no Python packages or new project dependencies are used.
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: $0 NEW_OUTPUT_DIRECTORY" >&2
  exit 2
fi
OUT=$1
if [ -e "$OUT" ]; then
  echo "refusing to reuse an existing output directory: $OUT" >&2
  exit 2
fi
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"

export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/opencode/target-night-market-roundtrip}
case "$CARGO_TARGET_DIR" in
  /*) ;;
  *) CARGO_TARGET_DIR="$ROOT/$CARGO_TARGET_DIR" ;;
esac
export CARGO_INCREMENTAL=0
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-4}

# Match the representative-use device policy: an ambient ICD wins; the
# vendored software stack is used only when the caller did not choose one.
if [ -z "${VK_ICD_FILENAMES:-}" ] && [ -d /tmp/opencode/vulkan-trixie ]; then
  export LD_LIBRARY_PATH="/tmp/opencode/vulkan-trixie/root/usr/lib/x86_64-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
  export VK_ICD_FILENAMES=/tmp/opencode/vulkan-trixie/lvp-local-icd.json
  export VK_LAYER_PATH="${VK_LAYER_PATH:-}:/tmp/opencode/vulkan-trixie/root/usr/share/vulkan/explicit_layer.d"
fi
if [ -d /tmp/opencode/vulkan-trixie ] && [ -z "${SDL_VIDEODRIVER:-}" ]; then
  export SDL_VIDEODRIVER=offscreen
fi

PROJECT="$OUT/project"
BACKUP="$OUT/backup"
INITIAL="$OUT/initial"
AFTER="$OUT/after"
RESTORED="$OUT/restored"

cargo build --locked --release -p engine-slice --bin engine-slice --example night_market \
  >"$OUT/build.log" 2>&1
CLI="$CARGO_TARGET_DIR/release/engine-slice"
MARKET="$CARGO_TARGET_DIR/release/examples/night_market"
test -x "$CLI"
test -x "$MARKET"

# Every invocation below is a fresh OS process. The project is closed before
# the backup is copied and before it is moved aside for restoration.
"$MARKET" --new-market "$PROJECT" >"$OUT/create.json" 2>"$OUT/create.log"
read -r OBJECT KITE PULSE < <(python3 - "$OUT/create.json" <<'PY'
import json, sys
with open(sys.argv[1], encoding="utf-8") as stream:
    row = json.load(stream)
print(row["object"], row["kite"], row["pulse"])
PY
)

"$MARKET" --capture "$PROJECT" "$INITIAL" >"$OUT/initial.log" 2>&1
"$CLI" --app active-sign "$PROJECT" "$OBJECT" >"$OUT/initial-assignment.json" 2>"$OUT/initial-assignment.log"
cp -a "$PROJECT" "$BACKUP"

"$CLI" --app bind-sign "$PROJECT" "$OBJECT" "$PULSE" >"$OUT/bind.log" 2>&1
"$CLI" --app active-sign "$PROJECT" "$OBJECT" >"$OUT/after-assignment.json" 2>"$OUT/after-assignment.log"
"$MARKET" --capture "$PROJECT" "$AFTER" >"$OUT/after.log" 2>&1

python3 - "$OUT" "$OBJECT" "$KITE" "$PULSE" <<'PY'
import json
from pathlib import Path
import sys
root = Path(sys.argv[1])
object_id = int(sys.argv[2])
kite, pulse = sys.argv[3:5]
header = b"P6\n1280 720\n255\n"
def assignment(name):
    row = json.loads((root / name).read_text(encoding="utf-8"))
    assert row["object"] == object_id and row["active"] is True, row
    return row
def pixels(path):
    data = path.read_bytes()
    assert data.startswith(header), path
    payload = data[len(header):]
    assert len(payload) == 1280 * 720 * 3, path
    return payload
initial = assignment("initial-assignment.json")
after = assignment("after-assignment.json")
assert initial["sign"] == kite, initial
assert after["sign"] == pulse, after
for name in ("capture.ppm", "capture-wet.ppm"):
    before = pixels(root / "initial" / name)
    edited = pixels(root / "after" / name)
    changed = sum(before[i:i+3] != edited[i:i+3] for i in range(0, len(before), 3))
    assert changed > 0, f"{name} did not change"
    print(f"{name}: {changed} changed RGB pixels")
print("assignment and separate-process image checks passed")
PY

# Preserve the edited project as evidence and restore the backup by copy,
# never by deleting valuable data or reusing an arbitrary capture directory.
mv "$PROJECT" "$OUT/edited-project"
cp -a "$BACKUP" "$PROJECT"
"$CLI" --app active-sign "$PROJECT" "$OBJECT" >"$OUT/restored-assignment.json" 2>"$OUT/restored-assignment.log"
"$MARKET" --capture "$PROJECT" "$RESTORED" >"$OUT/restored.log" 2>&1

python3 - "$OUT" "$OBJECT" "$KITE" <<'PY'
import json
from pathlib import Path
import sys
root = Path(sys.argv[1])
object_id = int(sys.argv[2])
kite = sys.argv[3]
row = json.loads((root / "restored-assignment.json").read_text(encoding="utf-8"))
assert row["object"] == object_id and row["active"] is True and row["sign"] == kite, row
for name in ("capture.ppm", "capture-wet.ppm"):
    assert (root / "initial" / name).read_bytes() == (root / "restored" / name).read_bytes(), name
print("backup restoration restored the original assignment and both images byte-for-byte")
PY

printf 'ROUNDTRIP_OK output=%s object=%s kite=%s pulse=%s\n' "$OUT" "$OBJECT" "$KITE" "$PULSE"
