#!/usr/bin/env bash
# ci-count-gate-selftest.sh — the T01 gate regression fixture.
#
# Deterministic, cargo-free regression test for the CI count-gate
# control plane (the class of defect repaired 2026-11-28: the heavy
# shard's echo printed 74 while its gate enforced 64 against an
# actual of 72 — three literals for one quantity, able to drift
# independently). Two halves:
#
#   1. Gate-semantics cases: the exact awk/grep parse expressions the
#      workflow uses, exercised against synthetic logs — a valid
#      summary passes; wrong passed/ignored/result-line counts each
#      fail; a FAILED result line is excluded from the passed sum
#      (so a failing suite cannot pass its own count gate); a missing
#      summary parses to zero and fails (compilation success is never
#      counted as coverage); pipefail propagates a nonzero cargo exit
#      through tee.
#   2. Workflow-agreement cases: the heavy shard, the three bc9
#      per-crate shard steps (core/persist/renderer) and the
#      renderer-release step in engine-ci.yml derive their printed
#      triples AND their enforced assertions from the same
#      centralized expectation variables — the drift that produced
#      74/64/72 cannot silently return.
#   3. (bc9, 2026-11-29) The per-crate sharding's decomposition
#      control: each shard step's tee target and its three parse
#      expressions read the SAME log file, and the three shards'
#      Linux pins sum to EXACTLY the superseded aggregate main-shard
#      pin (1935/2/48) — a shard pin cannot move without its
#      siblings reconciling.
#
# Runs locally and as a CI step (bash + awk + grep only; no bash-4
# constructs — the macOS bash 3.2 discipline).

set -u
cd "$(dirname "$0")/.."

failures=0
note()  { printf '  ok: %s\n' "$1"; }
failed() { printf '  FAIL: %s\n' "$1"; failures=$((failures + 1)); }

# The parse expressions, verbatim from the workflow's count gates.
parse_counts() { # $1 = log path; sets P (passed) IG (ignored) R (result lines)
  P=$(awk '/test result: ok/ {for(i=1;i<NF;i++) if($(i+1)=="passed;") s+=$i} END {print s+0}' "$1")
  IG=$(awk '/test result: ok/ {for(i=1;i<NF;i++) if($(i+1)=="ignored;") s+=$i} END {print s+0}' "$1")
  R=$(grep -c 'test result:' "$1" || true)
}

# The gate shape, verbatim from the workflow's assertion structure.
gate() { # $1=passed $2=ignored $3=results $4=e_passed $5=e_ignored $6=e_results
  [ "$1" -eq "$4" ] || return 1
  [ "$2" -eq "$5" ] || return 1
  [ "$3" -eq "$6" ] || return 1
  return 0
}

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

echo "gate semantics:"
# Case 1: a valid multi-binary summary (12 passed, 3 ignored, 3 lines).
cat > "$tmp/valid.log" <<'EOF'
running 6 tests
test result: ok. 5 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 0 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.00s
EOF
parse_counts "$tmp/valid.log"
if [ "$P" = 12 ] && [ "$IG" = 3 ] && [ "$R" = 3 ]; then note "valid summary parses to 12/3/3"; else failed "valid summary parsed to $P/$IG/$R (want 12/3/3)"; fi
if gate "$P" "$IG" "$R" 12 3 3; then note "correct counts pass the gate"; else failed "correct counts failed the gate"; fi

# Case 2: each wrong expectation fails the gate.
gate "$P" "$IG" "$R" 11 3 3 && failed "wrong passed expectation passed" || note "wrong passed expectation fails"
gate "$P" "$IG" "$R" 12 2 3 && failed "wrong ignored expectation passed" || note "wrong ignored expectation fails"
gate "$P" "$IG" "$R" 12 3 4 && failed "wrong result-line expectation passed" || note "wrong result-line expectation fails"

# Case 3: a FAILED result line is not an ok line — a failing suite
# cannot satisfy its own passed-count gate.
cat > "$tmp/failed.log" <<'EOF'
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
EOF
parse_counts "$tmp/failed.log"
if [ "$P" = 5 ] && [ "$R" = 2 ]; then note "FAILED line excluded from the passed sum (5/2)"; else failed "FAILED line miscounted: $P/$IG/$R"; fi
gate "$P" "$IG" "$R" 6 0 2 && failed "failed suite passed its count gate" || note "failed suite fails its count gate"

# Case 4: a missing/zero summary parses to zero, and zero fails the
# gate (an empty log — compile error, no execution — never passes).
: > "$tmp/empty.log"
parse_counts "$tmp/empty.log"
if [ "$P" = 0 ] && [ "$IG" = 0 ] && [ "$R" = 0 ]; then note "empty log parses to 0/0/0 (grep || true does not abort)"; else failed "empty log parsed to $P/$IG/$R"; fi
gate "$P" "$IG" "$R" 0 0 1 && failed "zero-result log passed a nonzero gate" || note "zero-result log fails a nonzero gate"

# Case 5: pipefail propagates a nonzero cargo exit through tee even
# when the log content would satisfy the parser.
set -o pipefail
printf 'test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n' > "$tmp/one.log"
if bash -c 'set -o pipefail; printf "x\n" | tee /dev/null; exit 3' > "$tmp/pipe.out" 2>&1; then
  failed "pipefail did not propagate the nonzero exit"
else
  note "pipefail propagates a nonzero cargo exit through tee"
fi
set +o pipefail

echo "workflow agreement (engine-ci.yml):"
wf=.github/workflows/engine-ci.yml

# The heavy echo line must print the centralized variables,
# not literals (a literal here is how 74 drifted from 64 and 72).
if grep -q 'echo "heavy shard: \$passed passed, \$ignored ignored, \$results test-result lines (expected \$expected / \$expected_ignored / \$expected_results)"' "$wf"; then
  note "heavy echo derives from the centralized variables"
else
  failed "heavy echo no longer derives from the centralized variables"
fi

# (bc9, 2026-11-29) The main-shard Tests step was sharded by crate
# into the tests-shard job's three per-shard steps (core / persist /
# renderer); each shard's echo must print the centralized variables
# (the same duplicate-literal drift class, now per shard).
for s in core persist renderer; do
  if grep -q "echo \"shard $s: \$passed passed, \$ignored ignored, \$results test-result lines (expected \$expected / \$expected_ignored / \$expected_results)\"" "$wf"; then
    note "shard-$s echo derives from the centralized variables"
  else
    failed "shard-$s echo no longer derives from the centralized variables"
  fi
done

# Every shard's ignored and result-line assertions must enforce the
# same variables the echo prints (heavy + the three bc9 shards x 2
# gates; the renderer-release shard pins no ignored count).
n=$(grep -c '\[ "\$ignored" -eq "\$expected_ignored" \]' "$wf")
[ "$n" -eq 4 ] && note "all four ignored gates enforce \$expected_ignored (heavy + three bc9 shards)" || failed "expected 4 ignored gates on \$expected_ignored (heavy + three bc9 shards), found $n"
n=$(grep -c '\[ "\$results" -eq "\$expected_results" \]' "$wf")
[ "$n" -eq 5 ] && note "all five result-line gates enforce \$expected_results (heavy/renderer-release/three bc9 shards)" || failed "expected 5 result-line gates on \$expected_results (heavy/renderer-release/three bc9 shards), found $n"

# The renderer-release shard derives its echo and gates from the
# centralized variables too (the T05 completion of the T01 class).
if grep -q 'echo "renderer release: \$passed passed, \$results test-result lines (expected \$expected / \$expected_results)"' "$wf"; then
  note "renderer-release echo derives from the centralized variables"
else
  failed "renderer-release echo no longer derives from the centralized variables"
fi
n=$(grep -c '\[ "\$passed" -eq "\$expected" \]' "$wf")
[ "$n" -eq 5 ] && note "all five passed gates enforce \$expected (heavy/renderer-release/three bc9 shards)" || failed "expected 5 passed gates on \$expected (heavy/renderer-release/three bc9 shards), found $n"

# The centralized variables must be defined exactly once per shard
# step, after the passed pin (the one-authoritative-set rule).
n=$(grep -c 'expected_ignored=' "$wf")
[ "$n" -eq 4 ] && note "expected_ignored defined once per shard (heavy + three bc9 shards)" || failed "expected 4 expected_ignored definitions, found $n"
n=$(grep -c 'expected_results=' "$wf")
[ "$n" -eq 5 ] && note "expected_results defined once per shard (heavy/renderer-release/three bc9 shards)" || failed "expected 5 expected_results definitions, found $n"

# (bc9, 2026-11-29) The per-crate sharding's structural checks, per
# shard step: the tee target and all three parse expressions must
# read the SAME log (a log-name drift would parse a stale or empty
# file and silently miscount), and the three shards' Linux pins must
# decompose the superseded aggregate main-shard pin EXACTLY (the sum
# control: core + persist + renderer = 1935 passed / 2 ignored / 48
# result lines — the P5-era aggregate pin at bca4c05, confirmed green
# by run 46308852852 at the bc9 base tree f2b5a94 and re-measured
# per shard on the dev pod with the workflow's own awk; a shard pin
# that moves without its siblings reconciling fails here — the same
# forced-touchpoint discipline as the workflow's own count gates).
aggregate_passed=1935
aggregate_ignored=2
aggregate_results=48
shard_sum_p=0
shard_sum_i=0
shard_sum_r=0
for s in core persist renderer; do
  blk=$(sed -n "/- name: Tests (shard $s /,/RESULT-LINE MISMATCH/p" "$wf")
  if [ -n "$blk" ]; then note "shard-$s step found"; else failed "shard-$s step not found"; continue; fi
  log=$(printf '%s\n' "$blk" | sed -n 's/.*tee \(tests-shard-[a-z]*\.log\).*/\1/p' | head -1)
  if [ -n "$log" ]; then
    n=$(printf '%s\n' "$blk" | grep -cF "$log" || true)
    [ "$n" -eq 4 ] && note "shard-$s tee and all three parses read $log" || failed "shard-$s log $log referenced $n times (want exactly 4: one tee + three parses)"
  else
    failed "shard-$s tee log not found"
  fi
  ep=$(printf '%s\n' "$blk" | sed -n 's/^ *expected=\([0-9][0-9]*\)$/\1/p' | head -1)
  ei=$(printf '%s\n' "$blk" | sed -n 's/^ *expected_ignored=\([0-9][0-9]*\)$/\1/p' | head -1)
  er=$(printf '%s\n' "$blk" | sed -n 's/^ *expected_results=\([0-9][0-9]*\)$/\1/p' | head -1)
  if [ -n "$ep" ] && [ -n "$ei" ] && [ -n "$er" ]; then
    note "shard-$s Linux pins: $ep passed / $ei ignored / $er result lines"
    shard_sum_p=$((shard_sum_p + ep))
    shard_sum_i=$((shard_sum_i + ei))
    shard_sum_r=$((shard_sum_r + er))
  else
    failed "shard-$s pin literals incomplete (passed='$ep' ignored='$ei' results='$er')"
  fi
done
[ "$shard_sum_p" -eq "$aggregate_passed" ] && note "the three shard passed pins sum to the superseded aggregate ($aggregate_passed)" || failed "shard passed pins sum to $shard_sum_p, the superseded aggregate pin is $aggregate_passed"
[ "$shard_sum_i" -eq "$aggregate_ignored" ] && note "the three shard ignored pins sum to the superseded aggregate ($aggregate_ignored)" || failed "shard ignored pins sum to $shard_sum_i, the superseded aggregate pin is $aggregate_ignored"
[ "$shard_sum_r" -eq "$aggregate_results" ] && note "the three shard result-line pins sum to the superseded aggregate ($aggregate_results)" || failed "shard result-line pins sum to $shard_sum_r, the superseded aggregate pin is $aggregate_results"

if [ "$failures" -ne 0 ]; then
  printf 'ci-count-gate-selftest: %d FAILURE(S)\n' "$failures"
  exit 1
fi
printf 'ci-count-gate-selftest: all cases green\n'
