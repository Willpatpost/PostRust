#!/usr/bin/env bash
# perf-baseline.sh — the unified current-HEAD W-baseline runner/manifest
# (dec2 CD-05 stage 1: dec2audit.md §8.4/§8.5/§8.6-1/§9.2, the common
# qualification protocol at docs/ergo-archive/reports/
# 10-design-baseline-program.md §3, the trial discipline at
# docs/ergo-archive/reports/07-define-optimization-strategy.md §6.3,
# and the W-union at docs/engineering-excellence/PROGRAM-REGISTER.md §4).
#
# WHAT THIS IS. The pod-side half of the W-portfolio's baseline layer:
# one runner that orchestrates the EXISTING measurement routes — the
# engine-slice benchmark CLI modes and the census/oracle test
# batteries, each in the shape CI itself uses (engine-slice test
# batteries under crash-test-seams in the debug test profile exactly
# like the heavy shards; engine-core/engine-animation/engine-shell/
# engine-persist batteries plain debug like the core/persist shards;
# the product binary and the two ignored measurement legs —
# census_repack and the 60 s shell soak — in release, the standing
# measurement rule; the profile per route is recorded in its
# command.txt). No engine source is changed, no route is added. Per
# run it captures the full §8.4 manifest: tree SHA + dirty state, exact
# command/cwd/environment/exit status, raw stdout+stderr, the pod's
# honestly-recorded platform facts (uname, /proc CPU+RAM/loadavg, the
# cpufreq governor; NO physical GPU — lavapipe is correctness-only),
# toolchain/profile/features, the routes' own workload parameters
# (seeds, budgets, populations, horizons — printed by the routes,
# never re-declared here), requested-vs-actual logical work (the
# routes' own executed/scheduled/pending counters), warm-up/measured
# sample counts, the percentile estimators, allocation-census route
# cross-references, sampled RSS/VmHWM, and the fingerprints/digests/
# save digests the routes already print.
#
# WHAT THIS IS NOT. It is not a CI gate (never added to
# engine-ci.yml), not an optimization, and not a budget claim (CD-18
# unratified): every number here is a measured denominator, pod-
# observational. W6/W7 are owner-rig legs and are NEVER run here;
# W10/W11's real-device/interactive arms remain owner-rig (recorded
# as named absences in the manifests). The W2 exactly-10k-active
# cell and the W5 paired-60 Hz runner ARE in this runner (the dec2
# w2w5 lane): the two measurement wrappers the audit named —
# standalone packages under scripts/ (deliberately NOT workspace
# members; the root member list and the CI census stay untouched),
# built by phase 1 into the lane-local target dir and executed as
# the w2-10k-active / w5-paired-60hz routes through the same public
# engine entry points the existing routes use. The W10 audio-
# callback harness (the dec2 w10w11 lane, the same standalone-
# package shape: scripts/perf-w10-audio-callback — the REAL mixer's
# callback body through the engine-shell measurement surface, plus
# the projection oracle, the submit/deferral arms, the host-alloc
# allocation windows, and both device arms) and the W11 editor-cold
# arm battery (the dec2 w10w11 lane: four fresh-process arms over
# FIXED cleared dirs — --app new/open/move and the release --ignored
# sample-project generator — with per-run path-stripped artifact
# digests as the project/save-equivalence oracle) are in this runner
# the same way. Since R2-D2 (2026-12-05) those arms are also the
# STABLE SERVICE-BOUNDARY workload: new/open/move create, open,
# edit, and save through the same ProjectService the hub consumes,
# and the sample arm composes its document/asset operations there.
# The boundary's semantic/durability evidence is the D2 service
# battery; W11 stays a process/RSS/artifact-identity route. No
# timing-delta or interactive-latency claim follows from the
# boundary itself (the interactive fields remain owner-rig).
# See AVAILABILITY.md (written by the summarizer).
#
# TRIAL PROTOCOL (07 §6.3, referenced by consolidated §4): timing
# routes run ONE retained cold/warm-up entry (run-00 — the first
# process execution of that argv in this session; binary-page
# coldness applies to the first route executed after the build, and
# the harnesses' OWN internal warm-ups are separate and stated in
# their outputs) plus TEN independent measured processes (run-01..
# run-10; the default, --trials overrides it for smoke runs),
# serially, every run's raw output retained. Census/oracle
# routes are deterministic count/pin evidence and run ONCE (or, for
# the pin oracles, twice with byte comparison — the audit's
# "fingerprint/save double runs"); their own internal double-runs
# provide the determinism proofs. That protocol choice is recorded in
# each manifest. Across-run dispersion — the noise floor — is
# reported as median/min/max by scripts/perf-baseline-summary.py
# using the house estimator (sort + upper median, the same shape
# benchmark::report uses). Component medians are never added to
# fabricate an end-to-end median; cold and steady-state entries are
# never mixed.
#
# ARTIFACT LAYOUT (the 07 §6.5 proposal, instantiated; committed
# raw, never summarized away — note the repo's .gitignore excludes
# *.log, so every retained file name here avoids the .log suffix):
#   <out>/
#     build/               cargo build + cargo test --no-run logs
#     environment/         raw platform/toolchain/tree facts
#     <route-id>/
#       command.txt        the exact invocation (one line)
#       context.txt        cwd + the route-relevant environment note
#       runs.tsv           label, file, exit, wall_ms, rss, vmhwm
#       run-NN-<label>.stdout.txt   raw stdout+stderr, retained
#       correctness.txt / campaign digests where applicable
#     README.md, index.json, environment.json, AVAILABILITY.md
#       (all written by scripts/perf-baseline-summary.py)
#
# USAGE
#   scripts/perf-baseline.sh --out <dir> [--trials N] [--routes 'id ...']
#   scripts/perf-baseline.sh --out <dir> --skip-build   (reuse a built dir)
#
# bash + python3 stdlib only (the ci-* house discipline). Wall time
# is read from bash 5's EPOCHREALTIME (microsecond wall clock, no
# subprocess inside the measured window) with a python3 fallback.
# The pod has no physical GPU: the two device-needing routes (the
# S6-C3 integrated soak smoke and the Stage-1 --soak --real loop)
# run under the lavapipe software ICD for CORRECTNESS ONLY — never
# recorded as timing evidence.

set -u
cd "$(dirname "$0")/.."

failures=0
note()    { printf '  ok: %s\n' "$1"; }
failed()  { printf '  FAIL: %s\n' "$1"; failures=$((failures + 1)); }
die()     { printf 'perf-baseline: FATAL: %s\n' "$1" >&2; exit 2; }

usage() {
  cat <<'EOF'
usage: scripts/perf-baseline.sh --out DIR [--trials N] [--routes 'id ...'] [--skip-build]
  --out DIR      artifact root (required)
  --trials N     measured processes per timing route (default 10)
  --routes IDS   space-separated route ids (default: every route)
  --skip-build   reuse the existing CARGO_TARGET_DIR artifacts
EOF
}

# --------------------------------------------------------------------------
# Options
# --------------------------------------------------------------------------
OUT=""
TRIALS=10
ROUTE_SEL=""
SKIP_BUILD=0
while [ $# -gt 0 ]; do
  case "$1" in
    --out)        [ $# -ge 2 ] || die "--out needs a directory"; OUT=$2; shift 2 ;;
    --trials)     [ $# -ge 2 ] || die "--trials needs a count"; TRIALS=$2; shift 2 ;;
    --routes)     [ $# -ge 2 ] || die "--routes needs a list"; ROUTE_SEL=$2; shift 2 ;;
    --skip-build) SKIP_BUILD=1; shift ;;
    -h|--help)    usage; exit 0 ;;
    *)            usage; die "unrecognized option $1" ;;
  esac
done
[ -n "$OUT" ] || { usage; die "--out is required"; }
case "$TRIALS" in *[!0-9]*|'') die "--trials must be a positive integer" ;; esac
[ "$TRIALS" -ge 1 ] || die "--trials must be >= 1"
mkdir -p "$OUT" || die "cannot create $OUT"
OUT=$(cd "$OUT" && pwd)

# The documented pool cache-replay hazard: cargo replays stale
# binaries from the shared pool dir. This runner refuses it outright
# and keeps a lane-local default target dir unless the caller provides
# their OWN lane dir.
case "${CARGO_TARGET_DIR:-}" in
  /tmp/opencode/dec2-pool-build)
    die "CARGO_TARGET_DIR=$CARGO_TARGET_DIR is the documented pool cache-replay dir — refused" ;;
esac
if [ -z "${CARGO_TARGET_DIR:-}" ]; then
  CARGO_TARGET_DIR=/tmp/opencode/perf-baseline-build
  export CARGO_TARGET_DIR
fi
BIN="$CARGO_TARGET_DIR/release/engine-slice"
# The two measurement wrappers (dec2 w2w5 lane): standalone packages
# under scripts/, built by phase 1 into the same lane-local target
# dir. NOT workspace members — see each package's Cargo.toml.
W2_BIN="$CARGO_TARGET_DIR/release/perf-w2-10k-cell"
W5_BIN="$CARGO_TARGET_DIR/release/perf-w5-paired-60hz"
W10_BIN="$CARGO_TARGET_DIR/release/perf-w10-audio-callback"

command -v python3 >/dev/null 2>&1 || die "python3 is required (stdlib only)"
command -v git       >/dev/null 2>&1 || die "git is required"
[ -x "$BIN" ] || [ "$SKIP_BUILD" -eq 0 ] || die "--skip-build but $BIN is missing"
# A selected wrapper route with --skip-build needs its built binary
# (the same honest refusal as the product binary above).
if printf '%s\n' "$ROUTE_SEL" | grep -qw w2-10k-active; then
  [ -x "$W2_BIN" ] || [ "$SKIP_BUILD" -eq 0 ] || die "--skip-build but $W2_BIN is missing (the w2-10k-active route needs it)"
fi
if printf '%s\n' "$ROUTE_SEL" | grep -qw w5-paired-60hz; then
  [ -x "$W5_BIN" ] || [ "$SKIP_BUILD" -eq 0 ] || die "--skip-build but $W5_BIN is missing (the w5-paired-60hz route needs it)"
fi
if printf '%s\n' "$ROUTE_SEL" | grep -qw w10-audio-callback; then
  [ -x "$W10_BIN" ] || [ "$SKIP_BUILD" -eq 0 ] || die "--skip-build but $W10_BIN is missing (the w10-audio-callback route needs it)"
fi

# The lavapipe environment for the two device-needing correctness
# routes (the pod has no physical GPU; a software rasterizer is
# correctness evidence only, never timing evidence). The leading
# `env` is required: assignment-words produced by variable expansion
# are NOT recognized as assignments by bash (they would be executed
# as the command name), so the prefix must start with a real command
# word. Applied ONLY to those invocations — the CPU routes run under
# the ambient pod environment, unmodified.
VULKAN_LOCAL=/tmp/opencode/vulkan-local
LAVAPIPE_PREFIX="env SDL_VIDEODRIVER=offscreen LD_LIBRARY_PATH=$VULKAN_LOCAL/usr/lib/x86_64-linux-gnu VK_ICD_FILENAMES=$VULKAN_LOCAL/usr/share/vulkan/icd.d/lvp_icd.json VK_LAYER_PATH=$VULKAN_LOCAL/usr/share/vulkan/explicit_layer.d"

# --------------------------------------------------------------------------
# The route table. One id per artifact directory.
#   kind timing     — cold entry + TRIALS measured processes, serial
#   kind correctness — single execution (deterministic count/pin
#                      battery) or a bespoke double-run block below
# Every command is the EXISTING route; the W tags map to dec2audit
# §8.5 (10-report numbering; the CD-17 fold is unratified).
# --------------------------------------------------------------------------
TIMING_ROUTES="w1-entity-scale w2-locomotion w2-sustained-demo w2-matrix w2-envelope w2-10k-active w3-behavior w3-queued-0 w3-queued-100 w3-queued-1000 w3-queued-10000 w3-queued-100000 w4-collide-1 w4-collide-8 w4-collide-64 w4-collide-512 w4-collide-4096 w5-persistence w5-paired-60hz w10-audio-callback w11-editor-cold instr-ab w12-shell-soak"
CORRECTNESS_ROUTES="oracle-fingerprint oracle-save w1-sim-double w1-sim-determinism w3-sustained-test w4-core-spatial w5-pp w5-persist-demo w8-core-alloc w8-animation-alloc w8-shell-audio w8-census-repack w9-history w9-residency w9-retention-model w12-s6 w12-e10-parity w12-real-soak w12-soak-loop"
ALL_ROUTES="$TIMING_ROUTES $CORRECTNESS_ROUTES"
[ -z "$ROUTE_SEL" ] && ROUTE_SEL=$ALL_ROUTES
for r in $ROUTE_SEL; do
  found=0
  for a in $ALL_ROUTES; do [ "$r" = "$a" ] && found=1; done
  [ "$found" = "1" ] || die "unknown route id $r"
done

route_kind() {
  case "$1" in
    w1-entity-scale|w2-*|w3-behavior|w3-queued-*|w4-collide-*|w5-persistence|w5-paired-60hz|w10-audio-callback|w11-editor-cold|instr-ab|w12-shell-soak) echo timing ;;
    *) echo correctness ;;
  esac
}

# The exact command per route. Workload parameters (seeds, budgets,
# populations, horizons) are fixed INSIDE each route and printed in
# its own output; the manifest records them from that output, never
# re-declared here. Feature + profile shapes mirror CI: engine-slice
# batteries under crash-test-seams in the DEBUG test profile (the
# heavy shards' exact shape); the other crates' batteries plain debug
# (the core/persist shards' shape); the product binary and the two
# ignored measurement legs (census_repack, the 60 s shell soak) in
# RELEASE — the standing measurement rule; the two wrapper routes
# (w2-10k-active via $W2_BIN, w5-paired-60hz via the bespoke block
# below — it needs fresh campaign/evidence dirs per run) in RELEASE —
# the same standing rule. The debug shape for the
# correctness batteries is a measured decision, not convenience: the
# engine-core K-slope battery (witness_query_cost_is_flat_in_ledger_
# size) asserts scan-growth ratios calibrated for the unoptimized
# test profile — its own comment reserves the release curve to the
# rig lane — and in release on this pod its smallest-size leg carries
# a ~100 µs floor (schedutil ramp + measurement floor) that fails the
# ratio assertion even on an idle pod (verified twice, isolated).
route_cmd() {
  case "$1" in
    w1-entity-scale)   printf '%s\n' "$BIN --benchmark-entity-scale" ;;
    w2-locomotion)     printf '%s\n' "$BIN --benchmark-locomotion" ;;
    w2-sustained-demo) printf '%s\n' "$BIN --benchmark-sustained-load" ;;
    w2-matrix)         printf '%s\n' "$BIN --sustained-load-full-matrix" ;;
    w2-envelope)       printf '%s\n' "$BIN --sustained-load-capacity-envelope" ;;
    w3-behavior)       printf '%s\n' "$BIN --benchmark-behavior" ;;
    w3-queued-0)       printf '%s\n' "$BIN --benchmark-perf-sweep queued-0" ;;
    w3-queued-100)     printf '%s\n' "$BIN --benchmark-perf-sweep queued-100" ;;
    w3-queued-1000)    printf '%s\n' "$BIN --benchmark-perf-sweep queued-1000" ;;
    w3-queued-10000)   printf '%s\n' "$BIN --benchmark-perf-sweep queued-10000" ;;
    w3-queued-100000)  printf '%s\n' "$BIN --benchmark-perf-sweep queued-100000" ;;
    w4-collide-1)      printf '%s\n' "$BIN --benchmark-perf-sweep collide-1" ;;
    w4-collide-8)      printf '%s\n' "$BIN --benchmark-perf-sweep collide-8" ;;
    w4-collide-64)     printf '%s\n' "$BIN --benchmark-perf-sweep collide-64" ;;
    w4-collide-512)    printf '%s\n' "$BIN --benchmark-perf-sweep collide-512" ;;
    w4-collide-4096)   printf '%s\n' "$BIN --benchmark-perf-sweep collide-4096" ;;
    w5-persistence)    printf '%s\n' "$BIN --benchmark-persistence" ;;
    w2-10k-active)     printf '%s\n' "$W2_BIN" ;;
    w10-audio-callback) printf '%s\n' "$W10_BIN" ;;
    instr-ab)          printf '%s\n' "$BIN --benchmark-instrumentation" ;;
    w12-shell-soak)    printf '%s\n' "cargo test --release -p engine-shell --test soak -- --ignored --nocapture" ;;
    w1-sim-determinism) printf '%s\n' "cargo test -p engine-slice --features engine-slice/crash-test-seams --test sim_determinism -- --nocapture" ;;
    w3-sustained-test)  printf '%s\n' "cargo test -p engine-slice --features engine-slice/crash-test-seams --test sustained_load -- --nocapture" ;;
    w4-core-spatial)    printf '%s\n' "cargo test -p engine-core --lib -- --nocapture" ;;
    w5-pp)              printf '%s\n' "cargo test -p engine-slice --features engine-slice/crash-test-seams,engine-slice/test-support --test pp_b1_backup --test pp_b1_migration --test pp_b1_sqlite_lifecycle --test pp_b2_compaction --test pp_b3_checkpoint --test pp_b3_reclaim --test pp_b3_rotation --test pp_b4_frontiers --test pp_b4_maintenance --test pp_b4_orchestrated --test pp_b4_pending --test pp_b4_seam --test pp_b4_worker -- --nocapture" ;;
    w8-core-alloc)      printf '%s\n' "cargo test -p engine-core --test spine_allocations --test spatial_query_allocations --test spine_queued_transition_allocations -- --nocapture" ;;
    w8-animation-alloc) printf '%s\n' "cargo test -p engine-animation -- --nocapture" ;;
    w8-shell-audio)     printf '%s\n' "cargo test -p engine-shell --lib --test audio -- --nocapture" ;;
    w8-census-repack)   printf '%s\n' "cargo test --release -p engine-slice --features engine-slice/crash-test-seams --test census_repack -- --ignored --nocapture --test-threads=1" ;;
    w9-history)         printf '%s\n' "cargo test -p engine-slice --features engine-slice/crash-test-seams --test history_retention -- --nocapture" ;;
    w9-residency)       printf '%s\n' "cargo test -p engine-persist --test p2_migration_residency -- --nocapture" ;;
    w9-retention-model) printf '%s\n' "cargo test -p engine-persist --test retirement_model --test pp_b3_membership -- --nocapture" ;;
    w12-s6)             printf '%s\n' "cargo test -p engine-slice --features engine-slice/crash-test-seams --test s6_soak --test s6_burst -- --nocapture" ;;
    w12-e10-parity)     printf '%s\n' "cargo test -p engine-slice --features engine-slice/crash-test-seams --test headless_surface --test presentation_feature -- --nocapture" ;;
    *) die "route_cmd: $1 has no command (bespoke route)" ;;
  esac
}

# The route-relevant environment note (the full measurement-relevant
# ambient env is captured once, curated, in environment/).
route_env_note() {
  case "$1" in
    w2-10k-active) echo "ambient pod environment; headless CPU route (the perf-w2-10k-cell wrapper binary — the sustained-load cell machinery via its public entry points); the /proc sampler observes the wrapper process itself" ;;
    w5-paired-60hz) echo "ambient pod environment; headless CPU route (the perf-w5-paired-60hz wrapper binary — the campaign machinery via its public entry points, SQLite provider; the frame side is the harness's own deadline-paced loop, no device); the /proc sampler observes the wrapper process itself" ;;
    w10-audio-callback) echo "ambient pod environment; headless CPU route (the perf-w10-audio-callback harness binary — the REAL mixer's callback body through the boolean-sink seam, no device needed for the cells; the device arms at the end run Platform::init Real-then-Dummy in one process, the platform module's documented sequential-switch lifecycle); the /proc sampler observes the harness process itself" ;;
    w11-editor-cold) echo "ambient pod environment; headless fresh-process arms (the --app CLI routes over a FIXED project dir cleared per invocation — the sqlite store embeds the project path in its bytes, so cross-process byte-identity needs the stable path — + the cargo-spawned release --ignored sample-project generator — for that arm the /proc sampler observes the cargo parent, and the wall includes cargo's own spawn: disclosed, a coarse record, never a candidate number); the interactive fields (first usable frame, input-to-present, steady-state interactive, VRAM) are owner-rig — no GPU, no window, no input surface on this pod" ;;
    w12-real-soak) echo "$LAVAPIPE_PREFIX — lavapipe software ICD, CORRECTNESS ONLY, never timing evidence; the external watchdog wraps the engine process so the /proc sampler observes the watchdog, not the engine" ;;
    w12-soak-loop) echo "$LAVAPIPE_PREFIX — lavapipe software ICD, CORRECTNESS ONLY, never timing evidence (the Stage-1 SDL loop soak's frame pacing on a software rasterizer is not GPU evidence)" ;;
    w12-shell-soak) echo "ambient pod environment; SDL dummy driver forced in-test; the /proc sampler observes the cargo parent — the battery's own printed rss lines are the memory evidence" ;;
    cargo-*) echo "ambient pod environment; the /proc sampler observes the cargo parent process — the battery's own printed evidence lines are the memory source of truth" ;;
    *) echo "ambient pod environment; headless CPU route, no device route; the /proc sampler observes the engine-slice process itself" ;;
  esac
}
route_env_note_for() {
  case "$1" in
    w1-sim-determinism|w3-sustained-test|w5-pp|w8-census-repack|w9-history|w12-s6|w12-e10-parity) route_env_note cargo-slice ;;
    w4-core-spatial|w8-core-alloc|w8-animation-alloc|w9-residency|w9-retention-model) route_env_note cargo-other ;;
    w8-shell-audio) route_env_note w12-shell-soak ;;
    *) route_env_note "$1" ;;
  esac
}

now_us() {
  if [ -n "${EPOCHREALTIME:-}" ]; then
    local t=$EPOCHREALTIME
    printf '%s\n' "${t/./}"
  else
    python3 -c 'import time; print(time.time_ns() // 1000)'
  fi
}

# --------------------------------------------------------------------------
# Phase 1 — build. Lane-local target dir (never the pool dir); each
# log's Compiling lines are the liveness witness (no cargo -q here).
# --------------------------------------------------------------------------
mkdir -p "$OUT/build" "$OUT/environment"
if [ "$SKIP_BUILD" -ne 1 ]; then
  echo "phase 1: build (CARGO_TARGET_DIR=$CARGO_TARGET_DIR)"
  # RELEASE legs (the measured product binary + the two ignored
  # measurement batteries — the standing measurement rule):
  # 1. The measured product binary: default features (sqlite +
  #    presentation), release profile — the shape CI's cargo run
  #    routes and the product both use.
  if cargo build --release -p engine-slice > "$OUT/build/01-cargo-build.txt" 2>&1; then
    note "cargo build --release -p engine-slice (Compiling lines: $(grep -c 'Compiling' "$OUT/build/01-cargo-build.txt"))"
  else
    cat "$OUT/build/01-cargo-build.txt" >&2
    die "cargo build --release -p engine-slice failed"
  fi
  # 2. The census_repack ignored measurement legs, release, seams.
  if cargo test --release -p engine-slice --features engine-slice/crash-test-seams \
      --test census_repack --no-run \
      > "$OUT/build/02-census-repack-release.txt" 2>&1; then
    note "census_repack release measurement binary built (Compiling lines: $(grep -c 'Compiling' "$OUT/build/02-census-repack-release.txt"))"
  else
    cat "$OUT/build/02-census-repack-release.txt" >&2
    die "cargo test --no-run (census_repack release) failed"
  fi
  # 3. The engine-shell ignored 60 s soak leg, release.
  if cargo test --release -p engine-shell --test soak --no-run \
      > "$OUT/build/03-shell-soak-release.txt" 2>&1; then
    note "engine-shell soak release measurement binary built (Compiling lines: $(grep -c 'Compiling' "$OUT/build/03-shell-soak-release.txt"))"
  else
    cat "$OUT/build/03-shell-soak-release.txt" >&2
    die "cargo test --no-run (engine-shell soak release) failed"
  fi
  # DEBUG legs (the correctness batteries in the CI shards' exact
  # shape — debug test profile, so no route's wall time pays a
  # compile and the K-slope ratio assertions see their calibrated
  # magnitudes):
  # 4. The engine-slice seams batteries (heavy shards' shape).
  if cargo test -p engine-slice --features engine-slice/crash-test-seams \
      --test sim_determinism --test sustained_load \
      --test history_retention --test s6_soak --test s6_burst \
      --test headless_surface --test presentation_feature \
      --test pp_b1_backup --test pp_b1_migration --test pp_b1_sqlite_lifecycle \
      --test pp_b2_compaction --test pp_b3_checkpoint --test pp_b3_reclaim \
      --test pp_b3_rotation --test pp_b4_frontiers --test pp_b4_maintenance \
      --test pp_b4_orchestrated --test pp_b4_pending --test pp_b4_seam \
      --test pp_b4_worker --no-run \
      > "$OUT/build/04-slice-batteries-debug.txt" 2>&1; then
    note "engine-slice seams debug batteries built (Compiling lines: $(grep -c 'Compiling' "$OUT/build/04-slice-batteries-debug.txt"))"
  else
    cat "$OUT/build/04-slice-batteries-debug.txt" >&2
    die "cargo test --no-run (engine-slice seams debug) failed"
  fi
  # 4b. The W5 pp batteries with the CI-true feature shape (dec2 F-31
  # / FA-12, 2026-12-08): the worker's fault-control machinery is
  # compile-time isolated behind `test-support` — the heavy shards
  # (g1/g2/g3) and the macOS whole-battery leg all run engine-slice
  # with crash-test-seams AND test-support. The w5-pp route matches
  # that shape, so its worker fault cases are MEASURED, never silently
  # filtered (the old invocation listed 10 of the battery's 20 cases:
  # the ten test-support-gated fault witnesses were compiled out).
  # The other seams routes keep the crash-test-seams-only shape —
  # their batteries and their pins are unchanged — so their step-4
  # binaries stay as they were (cargo keys artifacts by feature set;
  # the two shapes coexist in the target dir).
  if cargo test -p engine-slice --features engine-slice/crash-test-seams,engine-slice/test-support \
      --test pp_b1_backup --test pp_b1_migration --test pp_b1_sqlite_lifecycle \
      --test pp_b2_compaction --test pp_b3_checkpoint --test pp_b3_reclaim \
      --test pp_b3_rotation --test pp_b4_frontiers --test pp_b4_maintenance \
      --test pp_b4_orchestrated --test pp_b4_pending --test pp_b4_seam \
      --test pp_b4_worker --no-run \
      > "$OUT/build/04b-slice-batteries-seams-test-support.txt" 2>&1; then
    note "engine-slice seams+test-support debug batteries built (Compiling lines: $(grep -c 'Compiling' "$OUT/build/04b-slice-batteries-seams-test-support.txt"))"
  else
    cat "$OUT/build/04b-slice-batteries-seams-test-support.txt" >&2
    die "cargo test --no-run (engine-slice seams+test-support debug) failed"
  fi
  # 5. engine-core: the lib battery (W4) + the three allocation tests (W8).
  if cargo test -p engine-core --lib \
      --test spine_allocations --test spatial_query_allocations \
      --test spine_queued_transition_allocations --no-run \
      > "$OUT/build/05-core-tests-debug.txt" 2>&1; then
    note "engine-core debug test binaries built (Compiling lines: $(grep -c 'Compiling' "$OUT/build/05-core-tests-debug.txt"))"
  else
    cat "$OUT/build/05-core-tests-debug.txt" >&2
    die "cargo test --no-run (engine-core debug) failed"
  fi
  # 6. engine-animation: the lib battery (the CORE-05 allocation witnesses).
  if cargo test -p engine-animation --no-run \
      > "$OUT/build/06-animation-tests-debug.txt" 2>&1; then
    note "engine-animation debug test binaries built (Compiling lines: $(grep -c 'Compiling' "$OUT/build/06-animation-tests-debug.txt"))"
  else
    cat "$OUT/build/06-animation-tests-debug.txt" >&2
    die "cargo test --no-run (engine-animation debug) failed"
  fi
  # 7. engine-shell: the lib battery (the host-alloc/audio witnesses)
  #    + the audio integration test.
  if cargo test -p engine-shell --lib --test audio --no-run \
      > "$OUT/build/07-shell-tests-debug.txt" 2>&1; then
    note "engine-shell debug test binaries built (Compiling lines: $(grep -c 'Compiling' "$OUT/build/07-shell-tests-debug.txt"))"
  else
    cat "$OUT/build/07-shell-tests-debug.txt" >&2
    die "cargo test --no-run (engine-shell debug) failed"
  fi
  # 8. engine-persist: the migration-residency, retirement-model and
  #    membership batteries (default features: sqlite on).
  if cargo test -p engine-persist \
      --test p2_migration_residency --test retirement_model --test pp_b3_membership --no-run \
      > "$OUT/build/08-persist-tests-debug.txt" 2>&1; then
    note "engine-persist debug test binaries built (Compiling lines: $(grep -c 'Compiling' "$OUT/build/08-persist-tests-debug.txt"))"
  else
    cat "$OUT/build/08-persist-tests-debug.txt" >&2
    die "cargo test --no-run (engine-persist debug) failed"
  fi
  # 9. The W2 exact-10k-cell wrapper (dec2 w2w5 lane): the standalone
  #    measurement package under scripts/perf-w2-10k-cell — its own
  #    workspace root (never a workspace member), path-dep on the
  #    tree's crates, RELEASE per the standing measurement rule. The
  #    committed Cargo.lock pins the resolution — ENFORCED with
  #    --locked (FA-09: the stale-lock defect class was measurement
  #    packages built WITHOUT --locked; the lock must never be able
  #    to drift silently under a baseline run).
  if cargo build --locked --release --manifest-path scripts/perf-w2-10k-cell/Cargo.toml \
      > "$OUT/build/09-w2-10k-cell-wrapper.txt" 2>&1; then
    note "perf-w2-10k-cell wrapper built (Compiling lines: $(grep -c 'Compiling' "$OUT/build/09-w2-10k-cell-wrapper.txt"))"
  else
    cat "$OUT/build/09-w2-10k-cell-wrapper.txt" >&2
    die "cargo build (perf-w2-10k-cell wrapper) failed"
  fi
  # 10. The W5 paired-60 Hz runner wrapper (dec2 w2w5 lane): the
  #     standalone package under scripts/perf-w5-paired-60hz — the
  #     DOCUMENTED headless composition (sqlite, no presentation).
  if cargo build --locked --release --manifest-path scripts/perf-w5-paired-60hz/Cargo.toml \
      > "$OUT/build/10-w5-paired-60hz-wrapper.txt" 2>&1; then
    note "perf-w5-paired-60hz wrapper built (Compiling lines: $(grep -c 'Compiling' "$OUT/build/10-w5-paired-60hz-wrapper.txt"))"
  else
    cat "$OUT/build/10-w5-paired-60hz-wrapper.txt" >&2
    die "cargo build (perf-w5-paired-60hz wrapper) failed"
  fi
  # 11. The W10 audio-callback harness (dec2 w10w11 lane): the
  #     standalone package under scripts/perf-w10-audio-callback —
  #     the REAL device-layer mixer's callback body through the
  #     engine-shell measurement surface, RELEASE per the standing
  #     measurement rule. The committed Cargo.lock pins the
  #     resolution.
  if cargo build --locked --release --manifest-path scripts/perf-w10-audio-callback/Cargo.toml \
      > "$OUT/build/11-w10-audio-callback-harness.txt" 2>&1; then
    note "perf-w10-audio-callback harness built (Compiling lines: $(grep -c 'Compiling' "$OUT/build/11-w10-audio-callback-harness.txt"))"
  else
    cat "$OUT/build/11-w10-audio-callback-harness.txt" >&2
    die "cargo build (perf-w10-audio-callback harness) failed"
  fi
fi
[ -x "$BIN" ] || die "$BIN is missing (build first, or fix CARGO_TARGET_DIR)"

# --------------------------------------------------------------------------
# Phase 2 — environment capture (raw; the summarizer folds these into
# environment.json). Everything honestly recorded: what the pod
# exposes, and the explicit absence of what it does not.
# --------------------------------------------------------------------------
echo "phase 2: environment capture"
ENVDIR="$OUT/environment"
git rev-parse HEAD > "$ENVDIR/git-sha.txt" 2>&1
git status --porcelain > "$ENVDIR/git-status.txt" 2>&1
git log -1 --format='%H %ci %s' > "$ENVDIR/git-head.txt" 2>&1
# The tree-identity guarantee this runner captures under: no tracked
# file under crates/ may be modified (the measured binaries must
# equal the clean-HEAD build). Untracked files are recorded, not
# refused.
if git status --porcelain -- crates | grep -v '^??' | grep -q . 2>/dev/null; then
  die "tracked files under crates/ are modified — the baseline would not be the HEAD tree"
fi
date -u +%Y-%m-%dT%H:%M:%SZ > "$ENVDIR/run-start-utc.txt"
uname -a > "$ENVDIR/uname.txt" 2>&1
cat /etc/os-release > "$ENVDIR/os-release.txt" 2>&1 || printf 'no /etc/os-release\n' > "$ENVDIR/os-release.txt"
cat /proc/cpuinfo > "$ENVDIR/cpuinfo.txt" 2>&1
{
  printf 'nproc: '; nproc
  for f in /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor \
           /sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_min_freq \
           /sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq; do
    if [ -r "$f" ]; then printf '%s: %s\n' "$f" "$(cat "$f")"; else printf '%s: (not exposed)\n' "$f"; fi
  done
  printf 'power-mode interfaces beyond cpufreq: '
  if [ -r /sys/power/state ]; then printf '/sys/power/state=%s ' "$(cat /sys/power/state)"; fi
  printf '(a container pod exposes no host power-mode control; recorded honestly)\n'
  printf 'physical GPU: NONE (a container pod; the only Vulkan ICD available is the lavapipe software rasterizer — correctness-only, never timing evidence)\n'
} > "$ENVDIR/cpufreq-power-gpu.txt" 2>&1
head -5 /proc/meminfo > "$ENVDIR/meminfo.txt" 2>&1
cat /proc/loadavg > "$ENVDIR/loadavg-at-start.txt" 2>&1
{ printf 'CLK_TCK: '; getconf CLK_TCK; } > "$ENVDIR/clk-tck.txt" 2>&1
rustc -Vv > "$ENVDIR/rustc.txt" 2>&1
cargo --version > "$ENVDIR/cargo.txt" 2>&1
cp rust-toolchain.toml "$ENVDIR/rust-toolchain.toml" 2>/dev/null || printf '(no rust-toolchain.toml)\n' > "$ENVDIR/rust-toolchain.toml"
{
  printf 'workspace [profile.release] overrides: '
  if grep -q '^\[profile.release\]' Cargo.toml; then echo 'PRESENT (see Cargo.toml)'; else echo 'none (cargo default release profile)'; fi
  printf 'engine-slice default features: '
  sed -n 's/^default = \[\(.*\)\]$/\1/p' crates/engine-slice/Cargo.toml | head -1
  printf 'engine-persist default features: '
  sed -n 's/^default = \[\(.*\)\]$/\1/p' crates/engine-persist/Cargo.toml | head -1
} > "$ENVDIR/profile-features.txt" 2>&1
sha256sum "$BIN" > "$ENVDIR/binary.sha256" 2>&1
# The measurement-relevant ambient environment, CURATED: only the
# variables that can affect builds or routes, and never a
# token/key/secret-bearing name (secret hygiene — the full ambient
# env is deliberately NOT retained).
{
  printf 'curated ambient environment (secret-hygiene policy: names matching TOKEN/KEY/SECRET/PASSWORD are excluded and were not recorded)\n'
  for v in PATH LANG LC_ALL LC_CTYPE HOME TMPDIR SHELL USER LOGNAME TERM \
           CARGO_HOME RUSTUP_HOME RUSTFLAGS RUSTDOCFLAGS CARGO_BUILD_JOBS \
           CARGO_TARGET_DIR SDL_VIDEODRIVER SDL_AUDIODRIVER \
           VK_ICD_FILENAMES VK_LAYER_PATH LD_LIBRARY_PATH \
           XDG_RUNTIME_DIR DISPLAY WAYLAND_DISPLAY CI GITHUB_ACTIONS; do
    eval "val=\${$v:-}"
    [ -n "$val" ] && printf '%s=%s\n' "$v" "$val"
  done
} > "$ENVDIR/env-curated.txt" 2>&1
# The practical wall-clock resolution this host exposes to a
# userspace clock (the routes time with std::time::Instant, i.e.
# CLOCK_MONOTONIC; this probe measures the observable tick of the
# python equivalent — the manifest's timer-resolution evidence,
# never a claim about the harness's internal clocks).
python3 - > "$ENVDIR/timer-resolution.txt" 2>&1 <<'PYEOF'
import time
best = None
for _ in range(200000):
    a = time.perf_counter_ns()
    b = time.perf_counter_ns()
    d = b - a
    if d > 0 and (best is None or d < best):
        best = d
print(f"observed min nonzero perf_counter_ns delta: {best} ns over 200000 back-to-back reads")
print("routes time with std::time::Instant (Linux CLOCK_MONOTONIC); this is the host's userspace monotonic granularity probe")
PYEOF
note "environment captured in $ENVDIR"

# --------------------------------------------------------------------------
# The run primitive: launch, sample /proc RSS/VmHWM while the process
# lives (Linux-only /proc facts), capture raw stdout+stderr, record
# exit + wall. A process shorter than the 100 ms poll interval gets
# no sample — recorded as '-', never as zero.
# --------------------------------------------------------------------------
run_sampled() { # $1=command-string  $2=stdout file  $3=tsv file  $4=label
  local cmd=$1 out_file=$2 tsv=$3 label=$4 pid rc s e state rss vmhwm
  local peak_rss="" vmhwm_last="" sampled=0
  s=$(now_us)
  # shellcheck disable=SC2086  # command words are route-controlled, never user input
  $cmd > "$out_file" 2>&1 &
  pid=$!
  while :; do
    kill -0 "$pid" 2>/dev/null || break
    set -- $(awk '/^State:/{st=$2} /^VmRSS:/{r=$2} /^VmHWM:/{v=$2} END{print st, r+0, v+0}' "/proc/$pid/status" 2>/dev/null)
    state=${1:-}; rss=${2:-0}; vmhwm=${3:-0}
    # A reaped-pending zombie has State: Z and no VmRSS lines — that
    # is the exit signal. A TRANSIENT unreadable status (observed once
    # on a live cargo process during the smoke) must NOT abandon
    # sampling: keep polling, the next probe recovers.
    [ "$state" = "Z" ] && break
    if [ "$rss" != "0" ] || [ "$vmhwm" != "0" ]; then
      sampled=1
      case "$rss" in *[!0-9]*|"") rss=0 ;; esac
      case "$vmhwm" in *[!0-9]*|"") vmhwm=0 ;; esac
      if [ -z "$peak_rss" ] || [ "$rss" -gt "$peak_rss" ]; then peak_rss=$rss; fi
      vmhwm_last=$vmhwm
    fi
    sleep 0.1
  done
  wait "$pid"; rc=$?
  e=$(now_us)
  if [ "$sampled" = "1" ]; then
    printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$label" "$(basename "$out_file")" "$rc" \
      "$(( (e - s) / 1000 ))" "$peak_rss" "$vmhwm_last" >> "$tsv"
  else
    printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$label" "$(basename "$out_file")" "$rc" \
      "$(( (e - s) / 1000 ))" '-' '-' >> "$tsv"
  fi
  return "$rc"
}

init_route_dir() { # $1=route  $2=command-for-display
  local route=$1 dir
  dir="$OUT/$route"
  mkdir -p "$dir"
  printf '%s\n' "$2" > "$dir/command.txt"
  printf 'cwd\t%s\nenv\t%s\n' "$(pwd)" "$(route_env_note_for "$route")" > "$dir/context.txt"
  printf 'label\tfile\texit\twall_ms\tpeak_rss_kib\tvmhwm_kib\n' > "$dir/runs.tsv"
}

# --------------------------------------------------------------------------
# Phase 3 — timing routes. Serial, one process per run; run-00 the
# retained cold/warm-up entry, run-01..N the measured set.
# --------------------------------------------------------------------------
echo "phase 3: timing routes ($TRIALS measured processes each, serial)"
cat /proc/loadavg > "$ENVDIR/loadavg-before-timing.txt" 2>&1
for route in $ROUTE_SEL; do
  [ "$(route_kind "$route")" = "timing" ] || continue
  # w5-paired-60hz is timing-kind but bespoke: it needs fresh
  # campaign/evidence dirs per run (the w5-persist-demo convention) —
  # the dedicated block after this loop runs it with the same
  # cold + measured protocol.
  [ "$route" = "w5-paired-60hz" ] && continue
  # w11-editor-cold is timing-kind but bespoke: its four arms run
  # over a fixed cleared project dir (the cold-start shape at the
  # stable path byte-identity needs) and the sample arm is
  # cargo-spawned — the dedicated block after this loop runs the
  # arms with the same cold + measured protocol.
  [ "$route" = "w11-editor-cold" ] && continue
  echo "  route $route"
  cmd=$(route_cmd "$route")
  init_route_dir "$route" "$cmd"
  i=0
  while [ "$i" -le "$TRIALS" ]; do
    if [ "$i" -eq 0 ]; then label=cold; else label=measured; fi
    idx=$(printf '%02d' "$i")
    if run_sampled "$cmd" "$OUT/$route/run-$idx-$label.stdout.txt" "$OUT/$route/runs.tsv" "$label"; then :; else
      failed "$route run-$idx-$label exited nonzero (see $route/run-$idx-$label.stdout.txt)"
    fi
    i=$((i + 1))
  done
  note "$route: $((TRIALS + 1)) runs captured (1 cold + $TRIALS measured)"
done

# w5-paired-60hz — the W5 paired 60 Hz integrated runner (dec2 w2w5
# lane): the wrapper binary over a FRESH campaign + evidence dir pair
# per run (the w5-persist-demo convention — the collector refuses a
# pre-existing package and the campaign must never be reused across
# processes), the timing protocol (cold + measured, serial), each
# run's campaign and evidence digests + sizes retained beside its raw
# output, and ONE measured run's evidence packages retained as a
# size-bounded raw witness (the w12-real-soak convention — the S6-C1
# streams are this route's primary measurement artifact, kept
# auditable against the harness's family parse). The wrapper's own
# output carries the equivalence gates
# (recovery/roundtrip/close/conservation) and the S6-C1 latency
# families; a nonzero exit is the failure signal.
if printf '%s\n' "$ROUTE_SEL" | grep -qw w5-paired-60hz; then
  route=w5-paired-60hz
  echo "  route $route (the paired 60 Hz integrated runner — fresh dirs per run)"
  W5_RUNS_ROOT=/tmp/opencode/perf-baseline-w5-paired
  init_route_dir "$route" "$W5_BIN <campaign-dir> <evidence-dir>  (cold + $TRIALS measured, fresh dirs per run)"
  i=0
  while [ "$i" -le "$TRIALS" ]; do
    if [ "$i" -eq 0 ]; then label=cold; else label=measured; fi
    idx=$(printf '%02d' "$i")
    camp="$W5_RUNS_ROOT/run-$idx/campaign"
    evid="$W5_RUNS_ROOT/run-$idx/evidence"
    rm -rf "$camp" "$evid"
    if run_sampled "$W5_BIN $camp $evid" \
        "$OUT/$route/run-$idx-$label.stdout.txt" "$OUT/$route/runs.tsv" "$label"; then :; else
      failed "$route run-$idx-$label exited nonzero (see $route/run-$idx-$label.stdout.txt)"
    fi
    find "$camp" -type f | LC_ALL=C sort | xargs sha256sum > "$OUT/$route/run-$idx-campaign.sha256" 2>/dev/null
    du -sk "$camp" > "$OUT/$route/run-$idx-campaign.size" 2>/dev/null
    find "$evid" -type f | LC_ALL=C sort | xargs sha256sum > "$OUT/$route/run-$idx-evidence.sha256" 2>/dev/null
    du -sk "$evid" > "$OUT/$route/run-$idx-evidence.size" 2>/dev/null
    i=$((i + 1))
  done
  # The S6-C1 packages are this route's primary measurement artifact
  # (the latency families' raw per-sample streams): retain ONE
  # measured run's evidence root as a size-bounded raw witness (the
  # w12-real-soak convention — the first measured run, never the cold
  # entry), so the harness's jsonl family parse stays auditable
  # against raw bytes in-tree. Above the bound, digests only (named).
  evi_witness="$W5_RUNS_ROOT/run-01/evidence"
  if [ -d "$evi_witness" ]; then
    size_kb=$(awk '{print $1}' "$OUT/$route/run-01-evidence.size")
    if [ "$size_kb" -le 5120 ] 2>/dev/null; then
      cp -r "$evi_witness" "$OUT/$route/run-01-evidence"
      note "$route: run-01 evidence packages retained as the raw witness ($size_kb KiB)"
    else
      note "$route: run-01 evidence too large to copy ($size_kb KiB) — digests recorded only"
    fi
  fi
  note "$route: $((TRIALS + 1)) runs captured (1 cold + $TRIALS measured; per-run campaign/evidence digests + sizes retained)"
fi

# w11-editor-cold — the W11 editor-cold-interactive harness (dec2
# w10w11 lane): everything measurable OUTSIDE the hub on this
# deviceless pod. Four arms, each invocation a FRESH PROCESS (the
# cold-start shape itself) over ONE FIXED directory per arm, CLEARED
# per invocation (run-00 the retained first-touch cold entry,
# run-01..N the measured set, serial, one arm at a time):
#   new    — $BIN --app new <dir>                   (cold create + the first save)
#   open   — $BIN --app open <the same dir>         (cold open; verified non-mutating —
#                                                    the open arm's digest must equal the new arm's)
#   move   — $BIN --app move <dir> 1 1.5 0.0 0.25   (the edit/save gesture: open + move + save)
#   sample — the documented release --ignored sample-project generator (the m5e
#            assembly: glTF import, mesh admission, register/attach, the Save
#            gesture, graceful close — the heaviest cold-authoring equivalent),
#            cargo-spawned: the /proc sampler observes the cargo parent and the
#            wall includes cargo's own spawn — disclosed in the context note, a
#            coarse record, never a candidate number.
# The FIXED path is load-bearing, not style: the sqlite store embeds
# the project path in its bytes, so saved-project byte-identity
# across processes holds ONLY at a stable path (the lane's probe
# verified same-path double-runs byte-identical and different-path
# runs diverging through the embedded path string alone — no
# timestamps, no per-create identifiers). Clearing per invocation
# keeps the cold-start truth: the collector still refuses a
# pre-existing package, the process still performs the full create.
# Each arm's saved artifacts are digested per run (files / KiB /
# digest of PATH-STRIPPED per-file hashes — the sha256sum output's
# path column is dropped before the final digest, so the oracle
# compares FILE BYTES, never path spelling) — the W11 project/save-
# equivalence oracle: the saved project must be BYTE-IDENTICAL across
# processes (the sqlite store included). The release binary's size +
# sha256 are retained route-locally (the W11 executable-size field;
# the full hash also lives in
# environment/binary.sha256). The interactive fields this pod CANNOT
# measure — first usable frame, input-to-present, steady-state
# interactive, VRAM (no GPU, no window, no input surface) — are
# OWNER-RIG manifest fields, recorded as named absences, never
# fabricated.
if printf '%s\n' "$ROUTE_SEL" | grep -qw w11-editor-cold; then
  route=w11-editor-cold
  echo "  route $route (the editor-cold arms — fresh process per arm, fixed cleared dir)"
  W11_ROOT=/tmp/opencode/perf-baseline-w11
  init_route_dir "$route" "4 arms × (1 cold + $TRIALS measured): \$BIN --app new|open|move <fixed-dir> [id x y z] · POSTRUST_SAMPLE_PROJECT=<fixed-dir> cargo test --release -p engine-slice --lib -- --ignored --nocapture generate_the_sample_project"
  { printf 'engine-slice release binary: '; stat -c '%s bytes' "$BIN"
    sha256sum "$BIN" | awk '{print "sha256 " $1}'
  } > "$OUT/$route/binary.txt" 2>&1
  # One directory's saved-artifact facts: file count, KiB, and the
  # digest of the per-file sha256 list with the PATH COLUMN STRIPPED
  # (digest-of-hashes in path-sorted order — the byte-identity
  # oracle's key, path-spelling-independent). xargs -r: a failed
  # arm's empty dir must produce a record, not a stdin-reading hang.
  artifact_digest() { # $1=dir
    printf 'files\t%s\n' "$(find "$1" -type f 2>/dev/null | wc -l)"
    du -sk "$1" 2>/dev/null | awk '{printf "kib\t%s\n", $1}'
    find "$1" -type f 2>/dev/null | LC_ALL=C sort | xargs -r sha256sum 2>/dev/null \
      | awk '{print $1}' | sha256sum | awk '{printf "digest\t%s\n", $1}'
  }
  i=0
  while [ "$i" -le "$TRIALS" ]; do
    if [ "$i" -eq 0 ]; then label=cold; else label=measured; fi
    idx=$(printf '%02d' "$i")
    # The FIXED per-arm directories, cleared per invocation: `--app
    # new` creates the project directory itself but NOT its parent,
    # and the cleared-then-recreated shape is the fresh-dir cold
    # start at the STABLE path byte-identity requires (see the block
    # comment above).
    proj="$W11_ROOT/project"
    samp="$W11_ROOT/sample"
    rm -rf "$proj" "$samp"
    mkdir -p "$W11_ROOT"
    if run_sampled "$BIN --app new $proj" \
        "$OUT/$route/run-$idx-new-$label.stdout.txt" "$OUT/$route/runs.tsv" "new-$label"; then :; else
      failed "$route run-$idx new-$label exited nonzero (see $route/run-$idx-new-$label.stdout.txt)"
    fi
    artifact_digest "$proj" > "$OUT/$route/run-$idx-new.artifacts.txt"
    if run_sampled "$BIN --app open $proj" \
        "$OUT/$route/run-$idx-open-$label.stdout.txt" "$OUT/$route/runs.tsv" "open-$label"; then :; else
      failed "$route run-$idx open-$label exited nonzero (see $route/run-$idx-open-$label.stdout.txt)"
    fi
    artifact_digest "$proj" > "$OUT/$route/run-$idx-open.artifacts.txt"
    if run_sampled "$BIN --app move $proj 1 1.5 0.0 0.25" \
        "$OUT/$route/run-$idx-move-$label.stdout.txt" "$OUT/$route/runs.tsv" "move-$label"; then :; else
      failed "$route run-$idx move-$label exited nonzero (see $route/run-$idx-move-$label.stdout.txt)"
    fi
    artifact_digest "$proj" > "$OUT/$route/run-$idx-move.artifacts.txt"
    if run_sampled "env POSTRUST_SAMPLE_PROJECT=$samp cargo test --release -p engine-slice --lib -- --ignored --nocapture generate_the_sample_project" \
        "$OUT/$route/run-$idx-sample-$label.stdout.txt" "$OUT/$route/runs.tsv" "sample-$label"; then :; else
      failed "$route run-$idx sample-$label exited nonzero (see $route/run-$idx-sample-$label.stdout.txt)"
    fi
    artifact_digest "$samp" > "$OUT/$route/run-$idx-sample.artifacts.txt"
    i=$((i + 1))
  done
  # The project/save-equivalence oracle, runner-side: the measured
  # runs' artifact digests must be byte-identical per arm (the
  # summarizer re-checks across every measured run; this block
  # records the verdict the manifest carries).
  if [ "$TRIALS" -ge 2 ]; then
    : > "$OUT/$route/artifact-identity.txt"
    for arm in new open move sample; do
      a=$(awk -F'\t' '$1=="digest"{print $2}' "$OUT/$route/run-01-$arm.artifacts.txt" 2>/dev/null)
      b=$(awk -F'\t' '$1=="digest"{print $2}' "$OUT/$route/run-02-$arm.artifacts.txt" 2>/dev/null)
      if [ -n "$a" ] && [ "$a" = "$b" ]; then
        printf 'arm %s: measured-run artifact digests IDENTICAL (%s)\n' "$arm" "$a" >> "$OUT/$route/artifact-identity.txt"
      else
        printf 'arm %s: measured-run artifact digests DIVERGED (%s vs %s)\n' "$arm" "$a" "$b" >> "$OUT/$route/artifact-identity.txt"
        failed "$route: the $arm arm's saved artifacts diverged across measured runs (the project/save-equivalence oracle)"
      fi
    done
  fi
  note "$route: 4 arms × $((TRIALS + 1)) runs captured (per-run artifact digests retained; the equivalence oracle compared)"
fi
cat /proc/loadavg > "$ENVDIR/loadavg-after-timing.txt" 2>&1

# --------------------------------------------------------------------------
# Phase 4 — correctness / census / oracle routes. Uniform routes run
# once (deterministic count/pin batteries; their own internal
# double-runs are the determinism proof); the pin oracles and the
# durable-demo routes run TWICE with comparison; the two device
# routes run under lavapipe (correctness only).
# --------------------------------------------------------------------------
echo "phase 4: correctness/census routes"
for route in $ROUTE_SEL; do
  [ "$(route_kind "$route")" = "correctness" ] || continue
  case "$route" in
    oracle-fingerprint|oracle-save|w1-sim-double|w5-persist-demo|w12-real-soak|w12-soak-loop) continue ;;
  esac
  echo "  route $route"
  cmd=$(route_cmd "$route")
  init_route_dir "$route" "$cmd"
  if run_sampled "$cmd" "$OUT/$route/run-01.stdout.txt" "$OUT/$route/runs.tsv" "single"; then :; else
    failed "$route exited nonzero (see $route/run-01.stdout.txt)"
  fi
  note "$route captured"
done

# The pin oracles, doubled (the audit W12 family's "fingerprint/save
# double runs"): two fresh processes, outputs byte-compared. Both
# routes print only pins — no timing lines — so byte comparison is
# exact.
for route in oracle-fingerprint oracle-save; do
  if printf '%s\n' "$ROUTE_SEL" | grep -qw "$route"; then
    echo "  route $route (double run)"
    case "$route" in
      oracle-fingerprint) cmd="$BIN --fingerprint-selftest" ;;
      oracle-save)        cmd="$BIN --save-selftest" ;;
    esac
    init_route_dir "$route" "$cmd  (twice; outputs byte-compared)"
    ok=1
    for i in 1 2; do
      if run_sampled "$cmd" "$OUT/$route/run-0$i.stdout.txt" "$OUT/$route/runs.tsv" "run-0$i"; then :; else
        failed "$route run-0$i exited nonzero"; ok=0
      fi
    done
    if [ "$ok" = "1" ]; then
      if cmp -s "$OUT/$route/run-01.stdout.txt" "$OUT/$route/run-02.stdout.txt"; then
        printf 'double-run outputs BYTE-IDENTICAL (the pins are stable across processes)\n' > "$OUT/$route/correctness.txt"
        note "$route: outputs byte-identical"
      else
        printf 'double-run outputs DIVERGED\n' > "$OUT/$route/correctness.txt"
        failed "$route: outputs diverged between the two runs"
      fi
    fi
  fi
done

# w1-sim-double — the --sim route run twice; the logical digest lines
# (campaign/backlog/lanes/watermark/fingerprints) must be identical.
# The route prints none of its own timings, so the digest-line
# comparison is the honest logical-equality check.
if printf '%s\n' "$ROUTE_SEL" | grep -qw w1-sim-double; then
  route=w1-sim-double
  echo "  route $route"
  init_route_dir "$route" "$BIN --sim  (twice; logical digest lines compared)"
  ok=1
  for i in 1 2; do
    if run_sampled "$BIN --sim" "$OUT/$route/run-0$i.stdout.txt" "$OUT/$route/runs.tsv" "run-0$i"; then :; else
      failed "$route run-0$i exited nonzero"; ok=0
    fi
  done
  if [ "$ok" = "1" ]; then
    a=$(grep -E '^(  campaign:|  backlog:|  lanes:|  watermark:|  npc:|  fingerprints:)' "$OUT/$route/run-01.stdout.txt")
    b=$(grep -E '^(  campaign:|  backlog:|  lanes:|  watermark:|  npc:|  fingerprints:)' "$OUT/$route/run-02.stdout.txt")
    if [ -z "$a" ] || [ -z "$b" ]; then
      printf 'sim double-run: NO logical digest lines found (route output format changed) — refusing to declare a vacuous pass\n' > "$OUT/$route/correctness.txt"
      failed "$route: no logical digest lines in the outputs (the comparison would be vacuous)"
    elif [ "$a" = "$b" ]; then
      printf 'sim double-run logical digest lines IDENTICAL across the two runs\n' > "$OUT/$route/correctness.txt"
      note "$route: digest lines identical"
    else
      printf 'sim double-run logical digest lines DIVERGED\n' > "$OUT/$route/correctness.txt"
      failed "$route: digest lines diverged between runs"
    fi
  fi
fi

# w5-persist-demo — the durable demo, headless, twice (fresh campaign
# dirs); the logical outcome lines must match, and each campaign
# dir's per-file digests are retained (the save/equivalence evidence).
if printf '%s\n' "$ROUTE_SEL" | grep -qw w5-persist-demo; then
  route=w5-persist-demo
  echo "  route $route"
  init_route_dir "$route" "$BIN --demo-persist <dir> --headless --ticks 150  (twice, fresh dirs)"
  ok=1
  for i in 1 2; do
    camp="/tmp/opencode/perf-baseline-persist-demo-$i"
    rm -rf "$camp"
    if run_sampled "$BIN --demo-persist $camp --headless --ticks 150" \
        "$OUT/$route/run-0$i.stdout.txt" "$OUT/$route/runs.tsv" "run-0$i"; then :; else
      failed "$route run-0$i exited nonzero"; ok=0
    fi
    find "$camp" -type f | LC_ALL=C sort | xargs sha256sum > "$OUT/$route/campaign-$i.sha256" 2>/dev/null
    du -sk "$camp" > "$OUT/$route/campaign-$i.size" 2>/dev/null
  done
  if [ "$ok" = "1" ]; then
    a=$(grep -E '^(  recovery anchor:|  closed at tick|  close:)' "$OUT/$route/run-01.stdout.txt")
    b=$(grep -E '^(  recovery anchor:|  closed at tick|  close:)' "$OUT/$route/run-02.stdout.txt")
    if [ -z "$a" ] || [ -z "$b" ]; then
      printf 'persist-demo double-run: NO logical outcome lines found (route output format changed) — refusing to declare a vacuous pass\n' > "$OUT/$route/correctness.txt"
      failed "$route: no logical outcome lines in the outputs (the comparison would be vacuous)"
    elif [ "$a" = "$b" ]; then
      printf 'persist-demo double-run logical outcome lines IDENTICAL\n' > "$OUT/$route/correctness.txt"
      note "$route: logical outcomes identical"
    else
      printf 'persist-demo double-run logical outcome lines DIVERGED\n' > "$OUT/$route/correctness.txt"
      failed "$route: logical outcomes diverged between runs"
    fi
  fi
fi

# w12-real-soak — the S6-C3 integrated soak protocol over the REAL
# binary under lavapipe (SDL offscreen + validation on), then the
# fresh-process recovery relaunch — the CI soak smoke's protocol
# (window + drain + close + evidence + recovery), run here on the
# release binary where CI runs it on the debug cargo-run shape.
# CORRECTNESS EVIDENCE ONLY: the pod has no physical GPU.
if printf '%s\n' "$ROUTE_SEL" | grep -qw w12-real-soak; then
  route=w12-real-soak
  echo "  route $route (lavapipe — correctness only, never timing evidence)"
  soak_root="/tmp/opencode/perf-baseline-real-soak"
  evi_root="/tmp/opencode/perf-baseline-real-soak-evidence"
  rm -rf "$soak_root" "$evi_root"
  init_route_dir "$route" "$LAVAPIPE_PREFIX timeout 300 $BIN --demo-persist $soak_root --soak-wall-seconds 40 --scenario stage6-v1-short --evidence-dir $evi_root --validation on  (then the recovery relaunch)"
  if run_sampled "$LAVAPIPE_PREFIX timeout 300 $BIN --demo-persist $soak_root --soak-wall-seconds 40 --scenario stage6-v1-short --evidence-dir $evi_root --validation on" \
      "$OUT/$route/run-01-soak-window.stdout.txt" "$OUT/$route/runs.tsv" "soak-window"; then :; else
    failed "$route soak window exited nonzero (see $route/run-01-soak-window.stdout.txt)"
  fi
  if run_sampled "$BIN --demo-persist $soak_root --headless --ticks 30" \
      "$OUT/$route/run-02-recovery.stdout.txt" "$OUT/$route/runs.tsv" "recovery"; then :; else
    failed "$route recovery relaunch exited nonzero (see $route/run-02-recovery.stdout.txt)"
  fi
  # The evidence package is this run's raw artifact: retain a
  # size-bounded copy plus per-file digests either way.
  if [ -d "$evi_root" ]; then
    find "$evi_root" -type f | LC_ALL=C sort | xargs sha256sum > "$OUT/$route/evidence-package.sha256" 2>/dev/null
    du -sk "$evi_root" > "$OUT/$route/evidence-package.size" 2>/dev/null
    size_kb=$(awk '{print $1}' "$OUT/$route/evidence-package.size")
    if [ "$size_kb" -le 5120 ] 2>/dev/null; then
      cp -r "$evi_root" "$OUT/$route/evidence-package"
      note "$route: evidence package retained ($size_kb KiB)"
    else
      note "$route: evidence package too large to copy ($size_kb KiB) — digests recorded only"
    fi
  fi
  note "$route captured (correctness evidence; never timing evidence)"
fi

# w12-soak-loop — the Stage-1 SDL loop soak (--soak <seconds>
# --real), W12's named real-loop route, under lavapipe/offscreen.
# CORRECTNESS EVIDENCE ONLY (software rasterizer; the frame pacing
# numbers are not GPU evidence).
if printf '%s\n' "$ROUTE_SEL" | grep -qw w12-soak-loop; then
  route=w12-soak-loop
  echo "  route $route (lavapipe — correctness only, never timing evidence)"
  init_route_dir "$route" "$LAVAPIPE_PREFIX timeout 90 $BIN --soak 5 --real"
  if run_sampled "$LAVAPIPE_PREFIX timeout 90 $BIN --soak 5 --real" \
      "$OUT/$route/run-01.stdout.txt" "$OUT/$route/runs.tsv" "single"; then :; else
    failed "$route exited nonzero (see $route/run-01.stdout.txt)"
  fi
  note "$route captured (correctness evidence; never timing evidence)"
fi
cat /proc/loadavg > "$ENVDIR/loadavg-at-end.txt" 2>&1
date -u +%Y-%m-%dT%H:%M:%SZ > "$ENVDIR/run-end-utc.txt"

# --------------------------------------------------------------------------
# Phase 5 — summarize. The python summarizer parses the raw logs,
# emits per-route manifests + summaries, the shared environment.json,
# the index, the availability table and the artifact README; it
# re-checks every run's exit status and the cross-run logical-line
# identity. bash + python3 stdlib only.
# --------------------------------------------------------------------------
echo "phase 5: summarize"
# shellcheck disable=SC2086  # ROUTE_SEL is a controlled space-separated list
if python3 scripts/perf-baseline-summary.py "$OUT" "$TRIALS" $ROUTE_SEL; then
  note "summaries + manifests written"
else
  failed "the summarizer reported defects (see its output above)"
fi

if [ "$failures" -ne 0 ]; then
  printf 'perf-baseline: %d FAILURE(S)\n' "$failures"
  exit 1
fi
printf 'perf-baseline: all routes green — artifacts in %s\n' "$OUT"
