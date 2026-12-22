#!/usr/bin/env bash
# use-route.sh — the representative-use RELEASE ROUTE runner (WAVE-4
# SECOND BATCH ITEM 3, 2026-12-20).
#
# WHAT THIS IS. The scripted, repeatable release route: the release
# profile build of the product, then the named frame-class legs —
# STATIONARY, WALKING, REVERSAL, TELEPORT, EDIT — through the
# representative-use harness riding the LISTED render_street_product
# binary (the device-leg convention: #[ignore]d measurement legs,
# the same standing-measurement-rule shape as census_repack and the
# 60 s shell soak). TWO pass classes per run: WARM (steady state —
# per-class warmup, then measured frames) and COLD (fresh process,
# NO warmup — the first sampled frame is the session's first present;
# the cold boundary is restated in every record). The configuration
# is scripts/use-route.env, pinned ONCE and exported for every pass;
# the leg prints its effective knobs and the runner FAILS on any
# drift against the file. The correctness leg (validation ON, PPM
# captures, the edit's reopen survival) runs ONCE — captures and
# validation live there, never inside a timing leg.
#
# THE FOUR AXES (never merged, per the charter): CPU frame-work
# p50/p99, GPU render-pass p50/p99, frame-deadline misses against the
# documented budget (CPU misses and GPU misses counted SEPARATELY),
# and transfer bytes (per-frame dynamic uploads + the scene-attach /
# edit-swap texture transfers), plus bounded residency as a fifth
# reported surface (allocation census + residency trace when present
# + the process high-water mark). scripts/use-route-summary.py turns
# the retained raw samples into the four-axis summary.
#
# THE DEVICE LABEL. The pod has NO physical GPU: with no ambient
# VK_ICD_FILENAMES the runner applies the pod's vendored SOFTWARE
# ICD (llvmpipe via VK_ICD_FILENAMES) and records it; every pod-side
# GPU-axis number is a SOFTWARE-Icd measurement, labeled as such in
# every record (device_note). On the owner's rig the ambient
# environment carries the real driver: run WITHOUT setting
# VK_ICD_FILENAMES (and unset SDL_VIDEODRIVER for a real window) and
# the same script becomes the physical rerun kit. W6/W7-style rig
# conventions: RELEASE profile, SERIAL execution, ARCHIVED evidence
# directory (raw retained, never summarized away).
#
# WHAT THIS IS NOT. Not a CI gate (never added to engine-ci.yml), not
# a budget claim: every number is a measured denominator under the
# recorded environment. A/B comparisons run this script once per
# tree, then scripts/use-route-summary.py --pair (the comparison
# protocol: same content, same camera — enforced by the records'
# camera_digest + view equality, serial legs, paired per class).
#
# USAGE
#   scripts/use-route.sh --out DIR [--trials N] [--cold-trials N]
#                        [--profile release|debug] [--skip-build]
#   (run from the tree being measured; for A/B, run inside tree A and
#    tree B separately into separate --out dirs, then --pair)
#
# bash + python3 stdlib only (the ci-* house discipline). Wall time is
# read from bash 5's EPOCHREALTIME; /proc facts are recorded raw; the
# environment capture is the curated allowlist (no secret-shaped
# names). Serial execution always (the D-EE-03 measurement rule).

set -u
failures=0
die() { printf 'use-route: FATAL: %s\n' "$1" >&2; exit 2; }
note() { printf '  ok: %s\n' "$1"; }
bad()  { printf '  FAIL: %s\n' "$1"; failures=$((failures + 1)); }

usage() {
  cat <<'EOF'
usage: scripts/use-route.sh --out DIR [--trials N] [--cold-trials N]
                            [--profile release|debug] [--skip-build]
EOF
  exit 2
}

OUT=""
TRIALS=10
COLD_TRIALS=3
PROFILE=release
SKIP_BUILD=0
while [ $# -gt 0 ]; do
  case "$1" in
    --out) OUT=${2:-}; [ -n "$OUT" ] || usage; shift 2 ;;
    --trials) TRIALS=${2:-}; shift 2 ;;
    --cold-trials) COLD_TRIALS=${2:-}; shift 2 ;;
    --profile) PROFILE=${2:-}; shift 2 ;;
    --skip-build) SKIP_BUILD=1; shift ;;
    -h|--help) usage ;;
    *) usage ;;
  esac
done
[ -n "$OUT" ] || usage
case "$TRIALS" in (*[!0-9]*|'') die "--trials must be a positive integer";; esac
case "$COLD_TRIALS" in (*[!0-9]*|'') die "--cold-trials must be a positive integer";; esac
case "$PROFILE" in (release|debug) ;; (*) die "--profile is release or debug";; esac
[ "$PROFILE" = release ] && PROFILE_FLAG=--release || PROFILE_FLAG=

cd "$(dirname "$0")/.." || die "the script lives in the measured tree"
REPO=$PWD
[ -f scripts/use-route.env ] || die "scripts/use-route.env is the single fixed config and it is missing"

TREE_SHA=$(git rev-parse HEAD 2>/dev/null || echo unknown)
TREE_OBJECT=$(git rev-parse 'HEAD^{tree}' 2>/dev/null || echo unknown)
DIRTY=$(git status --porcelain 2>/dev/null | head -c 200 | tr '\n' '|')
case "$TREE_SHA" in (*unknown*) note "tree SHA unavailable (not a git checkout — recorded as unknown)";; esac
case "$TREE_SHA:$TREE_OBJECT" in
  (*unknown*) unset POSTRUST_SOURCE_REVISION POSTRUST_SOURCE_TREE ;;
  (*) export POSTRUST_SOURCE_REVISION="$TREE_SHA" POSTRUST_SOURCE_TREE="$TREE_OBJECT" ;;
esac

mkdir -p "$OUT/build" "$OUT/environment" || die "the out dir creates"
OUT=$(realpath "$OUT")

# ---- the pinned configuration (the ONE config, exported every pass) ----
set -a
# shellcheck disable=SC1091
. scripts/use-route.env
set +a

# ---- the device environment policy -------------------------------------
# Ambient VK_ICD_FILENAMES wins untouched (the rig's real driver, or a
# host deliberately pointing elsewhere). Only when NOTHING is set does
# the pod's vendored software stack apply, verbatim, and it is RECORDED.
DEVICE_LABEL=""
if [ -n "${VK_ICD_FILENAMES:-}" ]; then
  DEVICE_LABEL="ambient VK_ICD_FILENAMES=${VK_ICD_FILENAMES} (the caller owns the device choice)"
elif [ -d /tmp/opencode/vulkan-trixie ]; then
  export LD_LIBRARY_PATH=${LD_LIBRARY_PATH:-}:/tmp/opencode/vulkan-trixie/root/usr/lib/x86_64-linux-gnu
  export VK_ICD_FILENAMES=/tmp/opencode/vulkan-trixie/lvp-local-icd.json
  export VK_LAYER_PATH=${VK_LAYER_PATH:-}:/tmp/opencode/vulkan-trixie/root/usr/share/vulkan/explicit_layer.d
  DEVICE_LABEL="vendored SOFTWARE ICD applied (llvmpipe via VK_ICD_FILENAMES) — every GPU-axis number is a software measurement, never GPU performance"
else
  DEVICE_LABEL="ambient environment, no ICD override — the system loader resolves the device"
fi
# Preserve the native window driver on the desktop.
if [ -d /tmp/opencode/vulkan-trixie ] && [ -z "${SDL_VIDEODRIVER:-}" ]; then
  export SDL_VIDEODRIVER=offscreen
fi
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/opencode/target-use}
export CARGO_INCREMENTAL=0
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-4}

# ---- the environment manifest (raw facts, curated env) -----------------
{
  date -u +%Y-%m-%dT%H:%M:%SZ
  uname -a
  echo "cpu: $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2- | sed 's/^ //')"
  echo "cores online: $(nproc)"
  grep -E '^(MemTotal|MemAvailable)' /proc/meminfo
  echo "loadavg: $(cut -d' ' -f1-3 /proc/loadavg)"
  echo "tree: $TREE_SHA dirty='${DIRTY}'"
  if [ "$TREE_OBJECT" != unknown ]; then
    echo "source_tree: $TREE_OBJECT"
  fi
  echo "profile: $PROFILE  trials: warm=$TRIALS cold=$COLD_TRIALS"
  echo "device policy: $DEVICE_LABEL"
  cargo --version; rustc --version
  echo "-- pinned config (scripts/use-route.env) --"
  env | grep '^USE_' | sort
} > "$OUT/environment/manifest.txt" 2>&1
# The curated environment capture (the perf-baseline hygiene rule: an
# allowlist, never a dump; secret-shaped names never enter the record).
env | grep -E '^(PATH|HOME|CARGO_HOME|RUSTFLAGS|CARGO_TARGET_DIR|CARGO_BUILD_JOBS|CARGO_INCREMENTAL|SDL_VIDEODRIVER|SDL_AUDIODRIVER|VK_ICD_FILENAMES|VK_LAYER_PATH|LD_LIBRARY_PATH)=' \
  | sort > "$OUT/environment/curated-env.txt"
echo "$DEVICE_LABEL" > "$OUT/environment/device-policy.txt"

# ---- phase 1: the release-profile build (the product's own shape) -------
if [ "$SKIP_BUILD" -eq 0 ]; then
  echo "== building ($PROFILE): product binary + the route legs"
  cargo build --locked $PROFILE_FLAG -p engine-slice > "$OUT/build/01-product.txt" 2>&1 \
    || die "cargo build -p engine-slice ($PROFILE) failed"
  note "product binary built ($PROFILE)"
  cargo test --locked $PROFILE_FLAG -p engine-slice --test render_street_product --no-run \
    > "$OUT/build/02-route-legs.txt" 2>&1 \
    || die "cargo test --no-run (render_street_product) failed"
  note "route legs built ($PROFILE)"
fi

# ---- the run loop (fresh process per trial; serial, always) -------------
now_us() {
  # bash 5's EPOCHREALTIME (µs, no subprocess); python3 fallback for
  # older shells (the perf-baseline pattern).
  if [ -n "${EPOCHREALTIME:-}" ]; then
    python3 -c 'import sys; print(int(float(sys.argv[1])*1e6))' "$EPOCHREALTIME"
  else
    python3 -c 'import time; print(int(time.time()*1e6))'
  fi
}

run_leg() { # run_leg <route-dir> <label> <test-fn> -> fills RUN_* globals
  local route_dir=$1 label=$2 test_fn=$3
  mkdir -p "$route_dir/$label"
  local run_dir=$route_dir/$label
  export STREET_EVIDENCE_DIR=$run_dir/evidence
  mkdir -p "$STREET_EVIDENCE_DIR"
  local start end
  start=$(now_us)
  cargo test --locked $PROFILE_FLAG -p engine-slice --test render_street_product \
    -- --ignored --nocapture --test-threads=1 --exact \
    "representative_use::$test_fn" > "$run_dir/stdout.txt" 2>&1
  RUN_EXIT=$?
  end=$(now_us)
  RUN_WALL_MS=$(( (end - start) / 1000 ))
  echo "cargo test ... --exact representative_use::$test_fn ($PROFILE) exit=$RUN_EXIT wall_ms=$RUN_WALL_MS" \
    > "$run_dir/command.txt"
  unset STREET_EVIDENCE_DIR
}

warm_pass() { # $1 = run label
  run_leg "$OUT/warm" "$1" representative_use_warm_pass
  local run_dir=$OUT/warm/$1
  if [ $RUN_EXIT -ne 0 ]; then bad "$1 warm leg exit $RUN_EXIT"; return; fi
  if ! grep -q 'test result: ok' "$run_dir/stdout.txt"; then bad "$1 warm leg did not run (no result line)"; return; fi
  [ -f "$run_dir/evidence/result-use-warm.json" ] || { bad "$1 warm record missing"; return; }
  # Drift gate: every pinned knob must stand effective in the record's
  # own run (the leg read the env the file exported).
  if ! grep -q "\"view\":\"${USE_WIDTH}x${USE_HEIGHT}\"" "$run_dir/evidence/result-use-warm.json"; then
    bad "$1 warm record disagrees with the pinned resolution"
  fi
  printf 'warm\t%s\t%d\t%d\n' "$1" "$RUN_EXIT" "$RUN_WALL_MS" >> "$OUT/warm/runs.tsv"
  note "$1 warm pass (exit 0, ${RUN_WALL_MS} ms)"
}

cold_pass() { # $1 = run label
  run_leg "$OUT/cold" "$1" representative_use_cold_pass
  local run_dir=$OUT/cold/$1
  if [ $RUN_EXIT -ne 0 ]; then bad "$1 cold leg exit $RUN_EXIT"; return; fi
  if ! grep -q 'test result: ok' "$run_dir/stdout.txt"; then bad "$1 cold leg did not run (no result line)"; return; fi
  [ -f "$run_dir/evidence/result-use-cold.json" ] || { bad "$1 cold record missing"; return; }
  printf 'cold\t%s\t%d\t%d\n' "$1" "$RUN_EXIT" "$RUN_WALL_MS" >> "$OUT/cold/runs.tsv"
  note "$1 cold pass (exit 0, ${RUN_WALL_MS} ms)"
}

echo "== device policy: $DEVICE_LABEL"
echo "== warm pass x$TRIALS"
for i in $(seq 1 "$TRIALS"); do warm_pass "$(printf 'run-%02d' "$i")"; done
echo "== cold pass x$COLD_TRIALS"
for i in $(seq 1 "$COLD_TRIALS"); do cold_pass "$(printf 'run-%02d' "$i")"; done

echo "== correctness leg (validation ON, captures — OUT of every timing sample)"
run_leg "$OUT/correctness" run-01 representative_use_correctness_leg
if [ $RUN_EXIT -ne 0 ]; then
  bad "correctness leg exit $RUN_EXIT"
else
  if ! grep -q 'test result: ok' "$OUT/correctness/run-01/stdout.txt"; then
    bad "correctness leg did not run"
  else
    python3 - "$OUT/correctness/run-01/evidence" <<'PY' || bad "correctness report failed the strict parse"
import json, pathlib, sys
root = pathlib.Path(sys.argv[1])
data = json.loads((root / "result-use-correctness.json").read_text(), parse_constant=lambda n: (_ for _ in ()).throw(AssertionError(n)))
assert data["workload"] == "representative-use-correctness", data
assert data["validation_errors"] == 0, data
assert data["edit_survives_reopen"] == "true", data
PY
    note "correctness leg green (strict JSON, validation 0, edit survives reopen)"
  fi
fi

# ---- phase 3: the four-axis summary ------------------------------------
echo "== summarizing (four axes; cold and warm never mixed)"
python3 scripts/use-route-summary.py "$OUT" > "$OUT/summary.log" 2>&1 \
  || bad "the summarizer found defects (see $OUT/summary.log)"

{
  echo "representative-use release route — tree $TREE_SHA (dirty: ${DIRTY:-no})"
  echo "device policy: $DEVICE_LABEL"
  echo "warm trials: $TRIALS; cold trials: $COLD_TRIALS; serial; profile $PROFILE"
  echo "axes: cpu_p50_p99 | gpu_p50_p99 | deadline_misses(cpu|gpu separate) | transfer_bytes | residency — never merged"
  echo "hygiene: validation+captures live in the correctness leg only"
  echo "cold boundary: first frame sampled without warmup. Setup through first present tracked separately, excluding process launch"
  echo "failures: $failures"
} > "$OUT/README.txt"

if [ "$failures" -ne 0 ]; then
  echo "use-route: $failures failure(s)"
  exit 1
fi
echo "use-route: route green (warm x$TRIALS + cold x$COLD_TRIALS + correctness; four axes in $OUT/summary.json)"
