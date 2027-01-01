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
#      pin (1937/2/48 - the astra integration merge moved the renderer shard 369 -> 371) — a shard pin cannot move without its
#      siblings reconciling.
#   4. (bc11, 2026-11-29) The heavy-suite sharding's decomposition
#      control: the ONE serial heavy Tests step became the
#      heavy-shard matrix's three per-group steps (g1/g2/g3) —
#      same log-agreement rule per group, the three groups' Linux
#      pins must sum to EXACTLY the superseded aggregate heavy pin
#      (958/68/92 after §3.1 + M2-C + na1 + na4 + na8 + na10 + na22
#      + na23: g3 +3 +1 + g1 lib +12 + g1 +2, then g1 +3 + g3 +1,
#      then g3 +2 (the SLICE-05 witnesses), then g1 lib +8 (the na22
#      slice-batch witnesses), then na23 g1 +4 + g3 +1 (the SHELL-10
#      pair pins, the SHELL-27 pair, the SHELL-10b corpus witness);
#      the A/B device phase merged into the existing framebuffer
#      test — the ignored count unchanged; then the 2026-12-01 §2d
#      res lane: g1 lib +1 (the build_anchor identity-bound
#      witness, na1's recorded residual) + g3 +1 (the --app
#      flag-shaped-root corpus witness, na4's recorded residual);
#      then the 2026-12-01 m3e lane (the M3 editor core): g1 lib
#      +12 (the op-stack/outliner/inspector/edit/hub witnesses);
#      then p17 +2 and m3r +1 — 572/931; then the 2026-12-01 m4a
#      lane (the M4 play mode core): g1 +16 (7 play-module + 4 hub
#      witnesses + 5 player_presentation interpolation witnesses,
#      RED-first) — 588/947/68/91; then the 2026-12-01 m4c
#      lane (the replay fixture, the M4M5 §2 replay leg): g1 +4
#      passed +1 result line (the replay_fixture binary joins the
#      g1 list, the census 79 -> 80; four pure-CPU witnesses incl.
#      the sqlite-gated restart leg) — 592/951/68/92; then the
#      2026-12-01 m4b lane (the journal-as-undo adapter, the §1b
#      OWNER-RATIFIED ruling): g1 lib +7 (3 hub witnesses — the
#      restart survival, the exit-demo undo/redo legs, the
#      unjournaled boundary; 2 journal + 2 ops witnesses; RED
#      first at f69c1c4) — 599/958/68/92; then the 2026-12-01
#      m5b lane (assets-as-files, the §1d OWNER-RATIFIED
#      ruling): g1 lib +9 (the 9-witness asset battery —
#      byte-identity, old-form reopen, the versioned fail-closed
#      section, dedup, reimport, preservation, missing/corrupt,
#      journal flatness; RED first at 421d99e) — 608/967/68/92;
#      then the 2026-12-01 m5a lane (the glTF subset importer, the
#      §1c LAW ruling): g1 lib +19 (the 19-witness importer battery,
#      presentation-gated; RED first at ff59112) — 627/986/68/92;
#      then the 2026-12-01 m5c lane (the import/place flow + the
#      crate-mesh replacement, the M5 chain's composition lane):
#      g1 lib +6 (the 6-witness flow battery incl. the journal
#      pair-diff fix, presentation-gated; RED first at 7096ee3) —
#      633/992/68/92; then the 2026-12-01 m5d lane (the portable
#      alpha's sample content, the M4M5 chain §1e): the NEW
#      tests/sample_alpha.rs binary joins the g1 --test list
#      (+4 passed, +1 result line; RED first at 203f1e1) —
#      637/996/68/93; then the 2026-12-01 m5e lane (the sample-
#      project generator, Route A of the m5d stop-and-record):
#      the in-crate test-tier module app/sample.rs (+7 lib
#      passed, +1 ignored — the #[ignore]d assembly entry; NO
#      new binary, the census stays 81; RED first at 20b803c) —
#      644/1003/69/93; then the 2026-12-01 imp1 lane (the importer
#      slice-bounds hardening, the owner's external-audit MATERIAL
#      defect: the unchecked count×element multiplied past the
#      usize domain at a crafted 2^62 accessor count — wrapped in
#      release past both bounds checks into the decode's capacity
#      overflow, panicked in debug; fixed w/ checked_mul → typed
#      Subset refusals at every user-declared magnitude feeding a
#      bound): g1 lib +1 (the count-domain witness refusing typed,
#      the 2^60 boundary neighbor keeping the honest runs-past
#      refusal; RED first at 76d367a; NO new binary, the census
#      stays 81, ignored/result lines unmoved) — 645/1004/69/93;
#      then the 2026-12-02 wf1 lane (the walkthrough findings,
#      both OWNER-RATIFIED: the front-door E11 CLI-contract change
#      [zero args → the hub; --stdin → the prompt; headless
#      zero-args refuses typed] + the vcruntime fourth-entry
#      records): g1 +2 (the main.rs test-mod witnesses) + g3 +2
#      (the corpus front-door witnesses, the deliberate
#      owner-authorized contract change re-pinned from actuals;
#      RED first at 623f1b7; NO new binaries, the census stays 81,
#      ignored/result lines unmoved) — 647/1008/69/93),
#      then the 2026-12-04 dec2 D1 lane (the R2-D0 §8 D1
#      deterministic authored scene document, OWNER-RATIFIED
#      under CD-04): g1 +36 (the engine-slice lib
#      authored-document battery; RED first at the permissive
#      draft, teeth x3; NO new binaries, the census stays 81,
#      ignored/result lines unmoved; the #169 conflict
#      resolution re-measure composes the flake corrective's
#      +1 with this lane's +36 — g1 648 -> 684, heavy
#      1009 -> 1045) — 684/1045/69/93),
#      then the 2026-12-05 dec2 R4-1a lane (the Rust-native
#      behavior seam): g1 +2 (the gatehouse captured-input replay's
#      double-run identity + the typed fail-visible divergence teeth)
#      — g1 684 -> 686, heavy 1045 -> 1047 — 686/1047/69/93),
#      then the 2026-12-05 dec2 D2 lane (the R2-D0 §8 D2 one
#      project/application service boundary): g1 +14 (the 12-witness
#      service battery — every operation/typed refusal, incl. the real
#      SQLite stale-parent and both real Unknown commit windows — plus
#      the service's v2 asset-byte witness and the recovery walk's
#      total-record-budget witness) — g1 686 -> 700, heavy 1047 ->
#      1061 — 700/1061/69/93),
#      and the three --test lists must partition the
#      battery (every metadata-enumerated target in exactly one
#      group; the lib/bins/doc-tests invocation in g1 alone).
#   5. (depelim E-0, 2026-12-06) The dependency-census control: the
#      dependency-elimination campaign's gate (scripts/dep-census.sh,
#      run by engine-ci.yml's Linux leg) pins the five dependency
#      counts its landings move (four cargo tree shapes + the
#      Cargo.lock unique-externals census). The fixture pins the
#      gate's structure (the verbatim commands of record, the
#      one-definition-per-expectation-variable rule, the
#      variable-derived echo/gate/message set, the cargo-metadata
#      member exclusion), the shape-chain arithmetic (the
#      presentation/sqlite/build-tree deltas — a census pin cannot
#      move without its siblings reconciling), and the extraction
#      rule's semantics on synthetic fixtures; negative controls
#      doctor one pin (the delta arithmetic bites, no-op seds are
#      detected) and substitute a literal for the enforced variable
#      (the 74/64/72 class).
#
#   6. (depelim E-6 E6-1, 2026-12-15) The workspace inventory guard
#      mirror: the guard's expected member count and authorized
#      package set are pinned here (the package set is the sharding
#      coverage contract), and a count-only doctoring must break it.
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
  # (the #119 CI incident 2, 2026-11-30) OCCURRENCE count, not
  # line count: child-process result summaries can merge onto one
  # physical line (a pipe-timing newline loss), and the awk's
  # field-scan already sums every entry on a merged line — this
  # now agrees with it.
  R=$(grep -o 'test result:' "$1" | wc -l)
  # BSD wc pads stdin counts. Keep the same pipeline and normalize only
  # its decimal output before comparing the synthetic fixtures as strings.
  R=${R//[[:space:]]/}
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

# Case 5 (the #119 CI incident 2, run 46533783158): two result
# summaries MERGED onto one physical line (a child process's
# pipe-timing newline loss — the g1 log carried 57 summaries on 56
# lines while the awk still summed both). The result count must
# count OCCURRENCES like the awk's field-scan, not physical lines;
# the old `grep -c` read 1 here (the incident's exact shape).
cat > "$tmp/merged.log" <<'MEOF'
running 1 test
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 14 filtered out; finished in 0.47stest result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
MEOF
parse_counts "$tmp/merged.log"
if [ "$P" = 8 ] && [ "$R" = 2 ]; then note "a merged double-result line parses to 8/0/2 (occurrence count)"; else failed "merged line parsed to $P/$IG/$R (want 8/0/2 — the occurrence count)"; fi
gate "$P" "$IG" "$R" 8 0 2 && note "the merged-line counts pass their gate" || failed "merged-line counts failed their gate"

# Case 5: pipefail propagates a nonzero cargo exit through tee even
# when the log content would satisfy the parser.
set -o pipefail
printf 'test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n' > "$tmp/one.log"
if (cat "$tmp/one.log"; exit 3) | tee "$tmp/pipe.out" >/dev/null; then
  failed "pipefail did not propagate the nonzero exit"
elif [ "$?" -ne 3 ]; then
  failed "pipefail did not preserve the producer exit code"
else
  parse_counts "$tmp/pipe.out"
  gate "$P" "$IG" "$R" 1 0 1 && note "pipefail propagates a nonzero cargo exit through tee" || failed "tee lost the passing summary"
fi
set +o pipefail

echo "workflow agreement (engine-ci.yml):"
wf=.github/workflows/engine-ci.yml

# (ci-repair, 2026-12-26 EST) Every active Cargo test occurrence must use the
# lockfile. Pin the occurrence count as well as the token so command removal
# cannot false-pass, and require the bounded env at top-level YAML scope.
locked_command_census() { # $1 = workflow file; prints occurrence count; 0 iff every occurrence is locked
  awk '
    /^[[:space:]]*#/ { next }
    {
      line = $0
      while (match(line, /cargo test /)) {
        total++
        line = substr(line, RSTART + RLENGTH)
        if (line !~ /^--locked([[:space:]]|$)/) bad++
      }
    }
    END {
      print total + 0
      if (total == 0) exit 2
      exit (bad > 0 ? 1 : 0)
    }
  ' "$1"
}
locked_command_gate() { # $1 = workflow file; 0 iff exactly 43 occurrences are all locked
  local result status
  result=$(locked_command_census "$1")
  status=$?
  [ "$status" -eq 0 ] && [ "$result" = 43 ]
}
if locked_command_gate "$wf"; then
  note "all 43 active workflow cargo test occurrences use --locked"
else
  failed "the 43-occurrence locked-command gate failed"
fi
locked_doctor="$tmp/unlocked-command-doctored.yml"
awk '{ if (!done && /cargo test --locked /) { sub(/cargo test --locked /, "cargo test "); done=1 } print }' "$wf" > "$locked_doctor"
if [ "$(cat "$wf")" = "$(cat "$locked_doctor")" ]; then
  failed "the unlocked-command negative control was a no-op"
elif locked_command_gate "$locked_doctor"; then
  failed "a workflow with one unlocked cargo test occurrence passed the locked-command control"
else
  note "one unlocked cargo test occurrence breaks the locked-command control"
fi
same_line_doctor="$tmp/same-line-unlocked-command-doctored.yml"
awk '{ if (!done && /cargo test --locked /) { print $0 "; cargo test -p engine-core"; done=1; next } print }' "$wf" > "$same_line_doctor"
if [ "$(cat "$wf")" = "$(cat "$same_line_doctor")" ]; then
  failed "the same-line negative control was a no-op"
elif locked_command_gate "$same_line_doctor"; then
  failed "a second unlocked occurrence on an already locked line passed the locked-command control"
else
  note "a same-line second unlocked occurrence breaks the locked-command control"
fi
removed_command_doctor="$tmp/removed-command-doctored.yml"
awk '{ if (!done && /cargo test --locked /) { done=1; next } print }' "$wf" > "$removed_command_doctor"
if [ "$(cat "$wf")" = "$(cat "$removed_command_doctor")" ]; then
  failed "the command-removal negative control was a no-op"
elif locked_command_gate "$removed_command_doctor"; then
  failed "removing one cargo test occurrence passed the 43-occurrence control"
else
  note "removing one cargo test occurrence breaks the 43-occurrence control"
fi
hosted_env_census() { # $1 = workflow file; 0 iff one top-level env block has both exact values
  awk '
    /^env:$/ { env_blocks++; in_env=1; next }
    in_env && /^[^[:space:]#]/ { in_env=0 }
    in_env && /^  CARGO_BUILD_JOBS: "4"[[:space:]]*$/ { jobs++ }
    in_env && /^  CARGO_INCREMENTAL: "0"[[:space:]]*$/ { incremental++ }
    END { exit !(env_blocks == 1 && jobs == 1 && incremental == 1) }
  ' "$1"
}
if hosted_env_census "$wf"; then
  note "one top-level YAML env block bounds hosted Cargo jobs and incremental artifacts"
else
  failed "the top-level bounded hosted Cargo environment is incomplete"
fi
env_doctor="$tmp/misplaced-env-doctored.yml"
awk '{ if (!done && /^env:$/) { sub(/^env:$/, "  env:"); done=1 } print }' "$wf" > "$env_doctor"
if [ "$(cat "$wf")" = "$(cat "$env_doctor")" ]; then
  failed "the environment-location negative control was a no-op"
elif hosted_env_census "$env_doctor"; then
  failed "a misplaced environment block passed the top-level YAML location control"
else
  note "a misplaced environment block breaks the top-level YAML location control"
fi

# (depelim E-6 E6-1) The workspace inventory guard's mirror: the
# package set is the sharding coverage contract, so the guard's
# expected count and authorized package list are pinned here exactly
# as the workflow holds them. A new workspace member must move BOTH
# (the guard's explicit inventory review) — this census is the
# selftest's half of that same-commit law.
echo "workspace inventory guard (7 -> 8, engine-wgslc):"
inventory_guard_census() { # $1 = workflow file; 0 iff the guard's count + set hold
  blk=$(sed -n '/- name: Workspace inventory guard/,/inventory guard: exactly/p' "$1")
  [ -n "$blk" ] || return 1
  printf '%s\n' "$blk" | grep -qF '[ "$count" -eq 8 ]' || return 1
  printf '%s\n' "$blk" | grep -qF 'for pkg in engine-core engine-persist engine-renderer engine-shell engine-slice engine-animation engine-wasm engine-wgslc; do' || return 1
  printf '%s\n' "$blk" | grep -qF 'echo "inventory guard: exactly the eight authorized packages"' || return 1
  return 0
}
if inventory_guard_census "$wf"; then
  note "the workspace inventory guard expects exactly the eight authorized packages"
else
  failed "the workspace inventory guard no longer expects the eight authorized packages"
fi
# Negative control: a count move without the package-set review must
# break the mirror (the guard cannot silently accept a ninth member).
inventory_doctor="$tmp/inventory-guard-doctored.yml"
sed 's/-eq 8/-eq 9/' "$wf" > "$inventory_doctor"
if inventory_guard_census "$inventory_doctor"; then
  failed "a count-only inventory-guard move passed the mirror (the review cannot bite)"
else
  note "a count-only inventory-guard move breaks the mirror (the review bites)"
fi

# The heavy echo line must print the centralized variables,
# not literals (a literal here is how 74 drifted from 64 and 72).
# (bc11, 2026-11-29) The ONE heavy step became the heavy-shard
# matrix's three per-group steps (g1/g2/g3); each group's echo
# must print the centralized variables (the same duplicate-literal
# drift class, now per group).
for g in g1 g2 g3; do
  if grep -q "echo \"heavy shard $g: \$passed passed, \$ignored ignored, \$results test-result lines (expected \$expected / \$expected_ignored / \$expected_results)\"" "$wf"; then
    note "heavy-shard $g echo derives from the centralized variables"
  else
    failed "heavy-shard $g echo no longer derives from the centralized variables"
  fi
done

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
# same variables the echo prints (the three bc11 heavy groups + the
# three bc9 shards x 2 gates; the renderer-release shard pins no
# ignored count).
n=$(grep -c '\[ "\$ignored" -eq "\$expected_ignored" \]' "$wf")
[ "$n" -eq 6 ] && note "all six ignored gates enforce \$expected_ignored (three bc11 heavy groups + three bc9 shards)" || failed "expected 6 ignored gates on \$expected_ignored (three bc11 heavy groups + three bc9 shards), found $n"
n=$(grep -c '\[ "\$results" -eq "\$expected_results" \]' "$wf")
[ "$n" -eq 7 ] && note "all seven result-line gates enforce \$expected_results (three bc11 heavy groups/renderer-release/three bc9 shards)" || failed "expected 7 result-line gates on \$expected_results (three bc11 heavy groups/renderer-release/three bc9 shards), found $n"

# The renderer-release shard derives its echo and gates from the
# centralized variables too (the T05 completion of the T01 class).
if grep -q 'echo "renderer release: \$passed passed, \$results test-result lines (expected \$expected / \$expected_results)"' "$wf"; then
  note "renderer-release echo derives from the centralized variables"
else
  failed "renderer-release echo no longer derives from the centralized variables"
fi
# (final-ci-pins, 2026-12-24 EST) Pin the measured release value as well as its variable wiring.
blk=$(sed -n "/- name: Isolated release engine-renderer battery/,/RENDERER RELEASE RESULT-LINE MISMATCH/p" "$wf")
for lit in 'expected=502' 'expected_results=13'; do
  if printf '%s\n' "$blk" | grep -qF "$lit"; then note "renderer-release measured pin literal present: $lit"
  else failed "renderer-release measured pin literal ABSENT: $lit"; fi
done
n=$(grep -c '\[ "\$passed" -eq "\$expected" \]' "$wf")
[ "$n" -eq 7 ] && note "all seven passed gates enforce \$expected (three bc11 heavy groups/renderer-release/three bc9 shards)" || failed "expected 7 passed gates on \$expected (three bc11 heavy groups/renderer-release/three bc9 shards), found $n"

# The centralized variables must be defined exactly once per shard
# step, after the passed pin (the one-authoritative-set rule).
# (bc10, 2026-11-29) The census now also counts the core shard's
# macOS (Darwin) leg: exactly ONE platform adjustment per variable,
# re-assigning the SAME centralized variables the echo and the gates
# read (never a second independent literal set able to drift from
# the enforced pins); every other macOS pin rides the base
# definitions (renderer platform-uniform, persist adjusting only
# the passed pin through its case statement).
# (bc11, 2026-11-29) The census now also counts the three heavy
# groups' pin definitions (one set per group step, same rule).
n=$(grep -c 'expected_ignored=' "$wf")
[ "$n" -eq 7 ] && note "all seven ignored-gate pin definitions accounted (three bc11 heavy groups + three bc9 shards + the bc10 Darwin leg)" || failed "expected 7 expected_ignored definitions (three bc11 heavy groups + three bc9 shards + the bc10 Darwin leg), found $n"
n=$(grep -c 'expected_results=' "$wf")
[ "$n" -eq 8 ] && note "all eight result-line pin definitions accounted (three bc11 heavy groups/renderer-release/three bc9 shards + the bc10 Darwin leg)" || failed "expected 8 expected_results definitions (three bc11 heavy groups/renderer-release/three bc9 shards + the bc10 Darwin leg), found $n"

# (bc9, 2026-11-29) The per-crate sharding's structural checks, per
# shard step: the tee target and all three parse expressions must
# read the SAME log (a log-name drift would parse a stale or empty
# file and silently miscount), and the three shards' Linux pins must
# decompose the superseded aggregate main-shard pin EXACTLY (the sum
# control: core + persist + renderer = the aggregate_passed /
# aggregate_ignored / aggregate_results variables defined below
# (each landing re-pins them from measured actuals); the bc9-base
# values were 1937/2/48 at bca4c05 (the astra integration
# merge: renderer 369 -> 371), confirmed green by run 46308852852 at
# the bc9 base tree f2b5a94 and re-measured per shard on the dev pod
# with the workflow's own awk; a shard pin that moves without its
# siblings reconciling fails here — the same forced-touchpoint
# discipline as the workflow's own count gates).
# (P2-macOS a1, 2026-12-03, the pp2c lane) +11 renderer: the
# loader-stack witness battery (10 platform-independent + the
# cfg-gate twin per platform; no new binary, ignored/result lines
# unmoved) — the shard sum moves 2033 -> 2044, MEASURED 409/0/9 at
# the lane tree 163e0ee (debug and release, the predicted +11).
# (dec2 CD-03, 2026-12-04, the audio non-finite hardening lane)
# +4 core: engine-core lib +3 (the audio_mix non-finite refusal
# battery) + engine-shell lib +1 (the listener-path
# counted-refusal witness) — the shard sum moves 2044 -> 2048,
# MEASURED 717/2/25 at the lane tree (the workflow's own awk,
# exit 0, zero failures; the core Darwin pin moves 647 -> 650 by
# the platform-uniform inference).
# (dec2 flake corrective, 2026-12-04, the temp-root counter
# lane) +1 persist: the concurrent-mint witness
# (concurrent_same_label_temp_roots_are_distinct) — the shard
# sum moves 2048 -> 2049, MEASURED 869/0/14 at the lane tree
# dc52dfa on the Windows other leg with the CI's exact command
# (exit 0, zero failures; Linux/Darwin +1 by the
# platform-uniform inference). The slice twin (+1) rides the
# HEAVY g1 control (1008 -> 1009), not this sum.
# (dec2 CD-11 §4.2/§4.3, 2026-12-05, the reclamation evidence
# lane) +5 persist on Linux/Darwin: the §4.2 SQLite C1 pair + the
# §4.3 accounting pair (composite a3) + the §4.3 /2 publication-
# boundary admission witness — the shard sum moves 2049 -> 2054,
# MEASURED 928/0/14 at the lane tree with the persist shard step's
# exact command and awk (exit 0, zero failures). The composite a3
# pair is cfg(unix)-gated with its store helper, so Windows gains
# the other three (869 -> 872). No engine-slice test count moved
# (the heavy pins stand).
# (dec2 R4-1a, 2026-12-05, the Rust-native behavior seam) +2 core:
# the engine-core behavior seam's replay/ticking and typed-divergence
# witnesses — the shard sum moves 2054 -> 2056, MEASURED 719/2/25
# at this tree with the shard core step's exact command (exit 0,
# zero failures, the workflow's own awk); the core Darwin pin moves
# 650 -> 652 by the platform-uniform inference (engine-core only,
# no cfg gates, no new binaries).
# (dec2 F-30, 2026-12-05, the seen-set hardening) +2 persist: the
# probe_confirmed and walk_chain cyclic-descent refusal witnesses —
# the shard sum moves 2056 -> 2058, MEASURED 930/0/14 at the lane
# tree with the shard persist step's exact command and awk (exit 0,
# zero failures); the persist Darwin pin moves 925 -> 927 and the
# Windows pin 872 -> 874 by the platform-uniform inference
# (local-medium-only witnesses, no cfg gates, no new binaries).
# (dec2 v1w, 2026-12-05, the v1 near-mask witness) +1 core: the v1
# near-mask gate-ordering witness in engine-core's lib — PR #176's
# bound at the read pinned ahead of the seven column walks (the
# typed refusal's exact vocabulary + the truncated-tail
# differential + the well-framed corrupt-column shape + the
# widest-legal-mask round-trip; teeth RED-first at the neutralized
# bound) — the shard sum moves 2058 -> 2059, MEASURED 720/2/25 at
# this tree with the shard core step's exact command (exit 0, zero
# failures, the workflow's own awk); the core Darwin pin moves
# 652 -> 653 by the platform-uniform inference (engine-core only,
# no cfg gates, no new binaries).
# (depelim E-1, 2026-12-06 — the campaign's first registry
# elimination) +2 renderer: the embedded BASIC_LEGACY font table's
# two capture witnesses in engine-renderer's new font module (the
# FNV-1a digest witness over the 1024 captured bytes + the
# 1999-set-bit census; font8x8 left the tree — the table embedded
# as generated data, provenance + regeneration in
# src/font_basic_legacy.rs and scripts/gen-font-basic-legacy.sh)
# — the shard sum moves 2059 -> 2061, MEASURED 411/0/9 at the E-1
# lane tree with the shard renderer step's exact command and awk
# (exit 0, zero failures; the release battery measured the same
# 411); platform-uniform (pure CPU witnesses, no cfg gates, no
# new binaries — result lines unmoved).
# (depelim E-3, 2026-12-06, the sha2 elimination lane) +1 persist:
# the journal-chain SHA-256 implementation-swap differential witness
# (the sha2-crate vectors captured at the lane base 1dfadd8 —
# transaction identities, per-group capture digests, the whole-file
# journal hash — pinned against the engine-core sha256 reuse after
# the sha2 registry dependency's retirement) — MEASURED 931/0/14
# at the folded tree (e-1 landed + this lane; e-1 touches no
# engine-persist surface) with the shard persist step's exact
# command and awk (exit 0, zero failures; the witness RED-doctored
# at an engine-core initial-state word, exit 101, restored green);
# the persist Darwin pin moves 927 -> 928 and the Windows pin
# 874 -> 875 by the platform-uniform inference (journal-only
# witness, no cfg gates, no new binaries); the shard sum at the
# folded tree is 2062 (2059 + e-1's +2 renderer + this lane's +1
# persist — the three workflow pins 720 core + 411 renderer +
# 931 persist, summed by this control below).
# (depelim E-2, 2026-12-06, the bytemuck elimination lane) +2
# animation: the new pod module's two byte-identity witnesses in
# engine-animation (bytes_of = the hand-built #[repr(C)] little-
# endian SkinnedVertex image; cast_slice's byte + length
# preservation — bytemuck left the tree for the in-tree module,
# ruling DE-1) — MEASURED 722/2/25 at the FOLDED tree (origin/main
# 384af46, e-1 + e-3 landed, + this lane) with the shard core
# step's exact command and awk (exit 0, zero failures; teeth
# RED-first x2 — bytes_of one byte short: BOTH pod witnesses RED
# AND the existing lit_mesh battery RED at the 32-byte key panic,
# exit 101; cast_slice one element short: the pod witness RED at
# the absolute byte length, exit 101 — measured finding: the
# existing cast oracles are differential by construction, the new
# witness is the absolute oracle); the core Darwin pin moves
# 653 -> 655 by the platform-uniform inference (pure-CPU animation
# witnesses, no cfg gates, no new binaries); the shard sum at the
# folded tree is 2064 (2062 + this lane's +2 animation — the three
# workflow pins 722 core + 411 renderer + 931 persist, summed by
# this control below).
# (wave-2b host-trig, 2026-12-08, the FA-04 / dec2 F-27 residual
# lane, the owner-authorized trig change with measured pin
# movement) +8 core: the hand-rolled bit-portable sin/cos battery
# in engine-core's new trig module (the FDLIBM coefficient bit
# images, the zero-angle exactness contract, the exact odd/even
# symmetry, the unit-circle envelope, the 13-row golden
# known-answer table) + the turned-movement trace pin and the
# look-direction composition goldens in player.rs + the
# spawn-position goldens and the 20-tick patrol world-fingerprint
# pin in adversary.rs — the five former host-trig sites now ride
# the engine's own trig (the cross-platform checkpoint constants
# the core shard enforces on Linux/Windows/macOS) — MEASURED
# 730/2/25 at the lane tree 0838a2b with the shard core step's
# exact command and awk (exit 0, zero failures; MEASURED
# bit-identical in release, 481 serial); the core Darwin pin moves
# 655 -> 663 by the platform-uniform inference (pure f32/f64
# tests, no cfg gates, no new binaries); the shard sum moves
# 2064 -> 2072 in step. Zero existing pin moved (the migration
# rationale and the full base-vs-candidate bit-diff evidence live
# in the lane's PR).
# (E-5 depelim L2 review fixes, 2026-12-09, orchestrator merge
# resolution) +6 renderer: the enumerate-semantics battery (the
# ash-exact retry-on-INCOMPLETE and truncate-to-written-count)
# and the scripted-GIPA failure-rungs battery — renderer 441 ->
# 447, MEASURED double-run at a809f26. The composed shard sum at
# this merge: 730 core (wave-2b) + 447 renderer (E-5) + 934
# persist (wave-1b) = 2111; the CI run on this merge head is the
# verifier of record.

# Three core/animation cases and one renderer comparison.
# (r4-1c, 2026-12-12) The dynamics core's 19 engine-core tests move
# the core shard pin 757 -> 776 (MEASURED at the lane tree be626b4,
# this step's exact command, the workflow's own awk); the Darwin leg
# composes 686 -> 705 by the platform-uniform inference (pure
# integer/f32 tests, no cfg gates, no new binaries); the shard sum
# control moves 2141 -> 2160 in step. REVIEW REMEDIATION: the
# bounds-restitution witness adds +1 (776 -> 777, Darwin 706; the
# shard sum control 2160 -> 2161, MEASURED at 3f7b21dc).
# (fa26, 2026-12-12) The npc-memory batteries' 5 engine-core tests
# move the core shard pin 777 -> 782 (Darwin 706 -> 711,
# platform-uniform); the shard sum control moves 2161 -> 2166 in
# step on this branch (MEASURED at 7b5c6006).
# (fa07, 2026-12-12) The locator's 3 sqlite-gated persist battery
# tests move the persist shard pin 934 -> 937 (Darwin 931 -> 934,
# Windows 878 -> 881, platform-uniform); the shard sum control
# moves 2161 -> 2164 in step (MEASURED at 0620be76).
# COMPOSED (2026-12-13, the #259 merge + this rebase): the fa07
# remediation then DELETED the advisory-form witness (-1 g1) and
# the probe batteries (-2 persist): core 782 + persist 935 +
# renderer 450 = 2167 — the merge-time composition of #257's
# rebase onto post-#259 main.
# (fa19, 2026-12-12) The adaptive sweep's 5 renderer tests move the
# renderer shard + release pins 450 -> 455 (both sites; result lines
# unchanged at 9); the shard sum control moves 2161 -> 2166 in step
# on this branch (MEASURED at 1606f9b9; composes to 2169 at the merge
# window behind #257's persist +3).
# COMPOSED (2026-12-13, the #259 merge): core 782 + persist 934 +
# renderer 455 = 2171 — the merge-time composition of #258's rebase
# onto post-#259 main.
# COMPOSED (2026-12-13, post-#257): core 782 + persist 935 + renderer 455 = 2172.
# RESIDUE-SWEEP COMPOSE (2026-12-13, delta-derived): main's 2179 + the parity battery +1 = 2180
# (renderer 456).
# (E-5 final removal, 2026-12-13) The parity battery RETIRES with ash:
# ffi/abi.rs's 19 in-file tests die with the module (renderer 456 ->
# 437, MEASURED on this tree); the shard sum control 2180 -> 2161.
# (rb residency hop, 2026-12-20) the renderer shard pin 468->472 composed at 22ec8a8d (the orchestrator-measured 472/6/10 BOTH gates, exit 0; the lane enumeration +4 passed/+5 ignored/+1 result-line digit-exact) moves the aggregate 2219->2223 in the SAME commit (the lease law; core 816 + persist 935 + renderer 472 = 2223; the ignored + result sums and the census UNMOVED — g1/g2/g3 no-delta measured).
# (d2a kind-2-gaps hop, 2026-12-20) composed at deda50e1: renderer 472->474 BOTH gates (+2 lib, ignored/results unmoved) — the aggregate 2223->2225 and the heavy-pass 1624->1628 move in the SAME commit (every follower enumerated — lease-COMPLETENESS; the ignored 9 + results 49 + heavy-i 97 + heavy-r 103 + census 91 UNMOVED). Orchestrator-measured (d2a-evidence/orch-measure.log); THE RUN IS THE PIN SOURCE.
# (after-rain candidate b7f986a0, 2026-12-21) renderer debug/release measured
# 476/8/10; core 816/3/25, persist 935/0/14, g1 1290/80/69, g2 104/14/14,
# g3 260/7/20 unchanged. Aggregate passed 2225 -> 2227 and ignored 9 -> 11;
# result, heavy-sum, and census families unchanged.
# Historical ORBIT shard composition: 816 + 935 + 498, with 14 renderer ignores and 13 summaries.
# Historical Foundations final-clamp increment de5b51ec: composed Linux core actual 817/3/26
# (exit 0), at that increment the Linux shard sums were 2250/17/53. Other platforms were not inferred.
# (final-ci-pins, 2026-12-24 EST) MEASURED Linux shard actuals: core 831/3/26, persist 935/0/14, renderer 499/14/13. Locked Linux and hosted Ubuntu agree; mirror sums are 2265/17/53. No other platform aggregate is inferred.
# Coverage bloom adds three platform-independent renderer tests (499 -> 502).
# M1 adds three SQLite provider tests to the persist shard.
aggregate_passed=2271
# (d2r re-hop-3 completion, 2026-12-20) the D2's renderer +3 composed on main 175894c5: 816 + 935 + 468 = 2219 — the CI actual across all three OSes (run 50590878305) + the lane postfix renderer gate green + the D2CONF fix directive; the release + shard sites move 465 -> 468 in the SAME commit (the lease law; core 816/3/25 + persist 935/0/14 + the renderer ignored 1 + results 9 all UNMOVED — the ignored aggregate 4 + the results aggregate 48 stand).
# (cook-storage B2+B7 phase 1, 2026-12-19) The overnight hardening
# controls renderer +4 composed on post-#318 main: 816 + 935 + 465 = 2216
# (MEASURED 465/0/9 at the hopped head; the log retained at
# cook2-evidence/tests-renderer-hopped.log).
# (e4 internal-integration, 2026-12-19) The integration witnesses renderer +2: 816 + 935 + 461 = 2212 (MEASURED at 93b537dd both profiles).
# (e2 cook-hardening, 2026-12-19) The hardening controls' renderer +9: 816 + 935 + 459 = 2210 (MEASURED 459/0/9 both profiles at 645d79e9).
# (cook further hop, 2026-12-18) The graphics-B first slice's renderer +11 composed on post-#309 main 76ce2c4b: 816 + 935 + 450 = 2201 (the renderer lease MEASURED 450/0/9 debug+release at 9704183e, re-verified at both hops; the renderer-release leg same lease; the core shard's inputdet 816/745 and persist 935 carried from main).
# (deauth combined repair, 2026-12-19) The core shard's +6: 807 + 935 + 439 = 2181.
# (d2f24 stage-2 sync onto post-#294 main, 2026-12-19) The COMPOSED
# pin, named per the accepted precedent: the lane's F3 core-shard +1
# (MEASURED at 0950c269) composed onto spineperf's 800 (their +3,
# MEASURED at 3e6dbf79) + persist 935 + renderer 439 (samplerlod's
# +2, MEASURED at acb6be55) = 801 + 935 + 439 = 2175.
# (replay2, 2026-12-16) The core shard's +3: 797 + 935 + 437 = 2169 (MEASURED at 877132b7).
# (p0play round-2, 2026-12-16) The core shard's +5: 794 + 935 + 437 = 2166 (MEASURED at 768bc1d5).
# (fa08, 2026-12-12) The slot-reuse witnesses' 6 engine-animation
# tests move the core shard pin 777 -> 783 (Darwin 706 -> 712,
# platform-uniform); the shard sum control moves 2161 -> 2167 in
# step on this branch (MEASURED at f665d6f1).
# COMPOSED (2026-12-13, corrected from the CI actual): core 789 + persist 935 + renderer 455 = 2179.
# (residue remediation, 2026-12-13) The parity battery +1:
# renderer 455 -> 456; the shard sum control 2172 -> 2173 on this
# branch (MEASURED at 7accdd5e).
# (rb hop completion, 2026-12-20) the shard ignored aggregate follows the renderer pin 1->6: core 3 + persist 0 + renderer 6 = 9 — caught at THIS gate on the first hop attempt (the family-completeness lesson applied to the orchestrator hop itself: the passed aggregate moved, the ignored and result aggregates must move WITH it — the selftest is the proof the gate works).
# Renderer ignored 6 -> 8; aggregate ignored 9 -> 11 (core 3 + persist 0 + renderer 8).
# Current measured Linux ignored mirror: 3 + 0 + 14 = 17.
aggregate_ignored=17
# (lane-0 fixup, 2026-12-20, the pr325 review's HIGH-1) The working branch's
# renderer expected_ignored 0->1 (the ignored device test; measured three
# ways — the desktop 465/1/9, the reviewer's pod lavapipe 465/0/1/9, the CI
# renderer shards x3) moves the shard ignored sum 3 -> 4 (core 3 + persist 0
# + renderer 1); the companion literal advanced in step — the lease law.
# (deauth combined repair, 2026-12-19) The core shard's ignored +1: 2 -> 3.
# (rb hop completion) the result-line aggregate follows the renderer pin 9->10 (the new residency_history binary adds one result line): 25 + 14 + 10 = 49.
# Current measured Linux result-line mirror: 26 + 14 + 13 = 53.
aggregate_results=53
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
  # (The CORE shard is EXCLUDED by design: its legitimate Darwin if/else override set
  # (expected=816 Linux / 745 Darwin) is a two-path structure — bash executes exactly one
  # (path per OS and a line-census cannot see branch semantics. The artifact class this
  # (census guards — the #328 both-keeps duplicate — is the SINGLE-assignment structure:
  # (the heavy groups and persist/renderer. The historical split-Darwin orphan-override
  # (pathology is a different class [bash syntax — recorded in the yml repair comment]
  # (and was never the census's target.)
  if [ "$s" != "core" ]; then
  nb=$(printf '%s\n' "$blk" | grep -cE '^ *expected=[0-9]+$' || true)
  ni=$(printf '%s\n' "$blk" | grep -cE '^ *expected_ignored=[0-9]+$' || true)
  nr=$(printf '%s\n' "$blk" | grep -cE '^ *expected_results=[0-9]+$' || true)
  nm=$(printf '%s\n' "$blk" | grep -cF 'MINGW*|MSYS*|CYGWIN*)' || true)
  if [ "$nb" -le 1 ] && [ "$ni" -le 1 ] && [ "$nr" -le 1 ] && [ "$nm" -le 1 ]; then
    note "shard-$s carries no duplicate gate literals (census $nb/$ni/$nr/$nm)"
  else
    failed "shard-$s DUPLICATE gate literals (bare expected=$nb ignored=$ni results=$nr MINGW=$nm — want <=1 each: bash last-assignment-wins vs the head -1 mirrors read GREEN while the live gate runs the stale duplicate)"
  fi
  fi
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

# (bc10, 2026-11-29) The macOS sharding census: macos-15 joined the
# tests-shard os matrix (the three per-crate legs now run on macOS)
# and the macos-arm64 job's serial workspace step became the
# engine-slice heavy step. Every case below pins a structural fact
# of that restructure; the per-shard macOS pins are checked as
# literals inside their step blocks (the same block extraction the
# sum control uses).
echo "macOS sharding (bc10):"
# The matrix: macos-15 appears in EXACTLY TWO os lists (tests-shard
# and, since cp2 2026-12-15, heavy-shard — the bc11 transfer) — the
# main and config-batteries matrices stay ubuntu/windows (no
# near-empty macOS jobs), and the macos-arm64 job keeps its own
# runner label.
n=$(grep -c 'os: \[ubuntu-latest, windows-latest, macos-15\]' "$wf")
[ "$n" -eq 2 ] && note "tests-shard and heavy-shard carry macos-15 in their os matrices" || failed "expected exactly 2 os matrix lines with macos-15 (tests-shard + heavy-shard), found $n"
n=$(grep -c 'runs-on: macos-15' "$wf")
# (E8 input-evidence CI legs, 2026-12-18) The macos-atan2-exhaustive job joins
# macos-arm64 as the second literal macos-15 runs-on (the DEAUTH protocol's
# macOS leg, separate from every other mac surface per the owner-adopted brief).
[ "$n" -eq 2 ] && note "the literal macos-15 runs-on jobs: macos-arm64 + the E8 atan2 exhaustive" || failed "expected exactly 2 runs-on macos-15 (macos-arm64 + the E8 exhaustive), found $n"

# The core shard's macOS leg: engine-shell EXCLUDED on Darwin (its
# battery stays in the macos-arm64 job — the SDL Apple thread
# assert), so the Darwin package set omits it while the Linux and
# Windows legs keep the full bc9 command, and the Darwin pins are
# 626/1/18 (measured core+animation decomposition of the 679/2/25
# aggregate minus engine-shell's 53/1/7). (nov29audit na2,
# 2026-11-30: the Darwin pins moved 626 -> 633 — the same +7
# platform-uniform witnesses.)
blk=$(sed -n "/- name: Tests (shard core /,/RESULT-LINE MISMATCH/p" "$wf")
if printf '%s\n' "$blk" | grep -qF 'shard_packages="-p engine-core -p engine-animation"'; then
  note "core Darwin leg omits engine-shell (SDL — macos-arm64 keeps it)"
else
  failed "core Darwin leg no longer excludes engine-shell"
fi
if printf '%s\n' "$blk" | grep -qF 'shard_packages="-p engine-core -p engine-animation -p engine-shell"'; then
  note "core Linux/Windows leg keeps the full bc9 package set"
else
  failed "core non-Darwin leg lost the full bc9 package set"
fi
mac_pins=0

# (d2f24 stage-2 sync onto post-#294 main, 2026-12-19) The COMPOSED
# Darwin pin: spineperf's 729 + the lane's F3 +1 = 730.
# (deauth combined repair, 2026-12-19) The atan2 battery: Darwin 730 -> 736, ignored 1 -> 2.
# (E8 input-evidence CI legs, 2026-12-18) The compose-together mirrors: the
# input-math leg-count pin + the two new job names + the cross-host diff literal.
for lit in 'INPUT-MATH LEG COUNT MISMATCH: $legs != 6' 'INPUT-MATH PROTOCOL LEGS DIFFER ACROSS HOSTS' 'input-math cross-host (the protocol legs diffed)' 'macos-15 atan2 exhaustive (the DEAUTH protocol' ; do
  if grep -qF "$lit" "$wf"; then note "the E8 CI-leg literal present: $lit"
  else failed "the E8 CI-leg literal ABSENT from the workflow: $lit"; fi
done
# (inputdet, 2026-12-18) The editor input-determinism witnesses +9: Darwin 736 -> 745 (MEASURED at 9ee202ef).
# Historical hosted run 51599633823 job 159484936250 measured Darwin core 746/2/19 at
# 4ae1ddd2; the log is preserved and no value is inferred from Linux.
# (final-ci-pins, 2026-12-24 EST) Hosted run 51726487716 job 159905242158 measured Darwin core 757/2/19 with matching occurrence counts.
for lit in 'expected=757' 'expected_ignored=2' 'expected_results=19'; do
  if printf '%s\n' "$blk" | grep -qF "$lit"; then mac_pins=$((mac_pins + 1)); fi
done
[ "$mac_pins" -eq 3 ] && note "core Darwin pins 757/2/19 present" || failed "core Darwin pin literals incomplete ($mac_pins/3)"
# COMPOSED (2026-12-13, corrected from the CI actual): core 789 + persist 935 + renderer 455 = 2179.

# The persist shard's macOS leg: a three-way case (Linux 906 kept /
# Darwin 903 / Windows 853 kept) — engine-persist's platform delta
# now has THREE values, and losing the Windows pin or the macOS pin
# here fails. (nov29audit na1, 2026-11-30: all three moved +1 — the
# PERSIST-01 envelope witness is platform-uniform.)
blk=$(sed -n "/- name: Tests (shard persist /,/RESULT-LINE MISMATCH/p" "$wf")
# (dec2 F-30, 2026-12-05, the seen-set hardening) both platform
# pins move +2 with Linux: the probe_confirmed and walk_chain
# cyclic-descent refusal witnesses are local-medium-only, no cfg
# gates, no new binary — Darwin 925 -> 927, Windows 872 -> 874 by
# the platform-uniform inference (Linux MEASURED 930/0/14 at the
# lane tree with the shard persist step's exact command and awk).
# (fa07, 2026-12-12) the persist Darwin/Windows literals move with the
# +3 sqlite-gated substrate tests (931 -> 934, 878 -> 881 — the same
# platform-uniform compose as the Linux pin's 934 -> 937).
persist_darwin_pin=935
if printf '%s\n' "$blk" | grep -qF "Darwin) expected=$persist_darwin_pin"; then
  note "persist Darwin pin $persist_darwin_pin present (931 minus the linux-gated trio, na18 +7 + the na24 +1 + the p17 +8 unix-gated + the dec2 flake-corrective concurrent-mint witness +1 + the CD-11 reclamation evidence pair-of-pairs +5 + the dec2 F-30 cyclic-descent witnesses +2 + the depelim E-3 sha-swap witness +1, platform-uniform)"
else
  failed "persist Darwin pin $persist_darwin_pin missing"
fi
persist_windows_pin=882
if printf '%s\n' "$blk" | grep -qF "*) expected=$persist_windows_pin"; then
  note "persist Windows pin $persist_windows_pin retained in the case statement (na18 +7 + the na24 +1 + the p17 +7 — the a12 witness unix-gated + the dec2 flake-corrective concurrent-mint witness +1 + the CD-11 reclamation evidence three + the dec2 F-30 cyclic-descent witnesses +2 + the depelim E-3 sha-swap witness +1, platform-uniform — the composite a3 accounting pair rides the same cfg(unix) gate as its store helper)"
else
  failed "persist Windows pin $persist_windows_pin lost from the case statement"
fi

# The renderer shard's macOS leg: PLATFORM-UNIFORM — the step must
# carry NO platform branch at all (371/0/9 everywhere - the astra merge +2 platform-independent unit tests, a uname/case
# here would be an undocumented platform claim).
blk=$(sed -n "/- name: Tests (shard renderer /,/RESULT-LINE MISMATCH/p" "$wf")
if printf '%s\n' "$blk" | grep -q 'uname'; then
  failed "renderer shard grew a platform branch (documented platform-uniform)"
else
  note "renderer shard stays platform-uniform (no uname branch)"
fi

# (nov29audit DOCS-10, 2026-11-30) The LOCAL-ONLY BATTERY census:
# the persist local-only step's exclusion-map gate is the most
# frequently edited count gate in the workflow (132 -> 146 -> 149 ->
# 151 across four lands) and the audit found it carrying the exact
# duplicate-literal T01 drift class — a platform-branched
# expected_excluded pair plus `12` hardcoded TWICE (the gate literal
# and the mismatch message's) — with NO selftest case. Pinned here:
# the echo and the gate derive from the ONE centralized variable,
# the platform branch re-assigns that same variable (never a second
# literal set), and the two hardcoded result-line literals agree.
echo "local-only battery (DOCS-10):"
# (cp2, 2026-12-15) The extraction's end anchor moved with the leg
# split: the integration-tier commands left this step's run block
# for the slice leg, so the block now ends at the step's own
# result-line assertion (the slice-leg presence checks below pin
# the moved commands' new home).
blk=$(sed -n "/- name: Local-only battery (engine-persist/,/LOCAL-ONLY RESULT-LINE MISMATCH/p" "$wf")
if [ -n "$blk" ]; then
  note "the local-only battery step found"
else
  failed "the local-only battery step not found"
  blk=""
fi
if [ -n "$blk" ] && printf '%s\n' "$blk" | grep -qF 'excluded $excluded (expected $expected_excluded)'; then
  note "the exclusion echo derives from the centralized variable"
else
  failed "the exclusion echo no longer derives from \$expected_excluded"
fi
if [ -n "$blk" ] && printf '%s\n' "$blk" | grep -qF '[ "$excluded" -eq "$expected_excluded" ]'; then
  note "the exclusion gate enforces the centralized variable"
else
  failed "the exclusion gate no longer enforces \$expected_excluded"
fi
# The platform branch shape: exactly ONE base definition plus ONE
# non-Linux adjustment, the adjustment re-assigning the SAME
# variable (the bc10 Darwin-leg rule applied to this gate).
n=$(printf '%s\n' "$blk" | grep -c 'expected_excluded=' || true)
[ "$n" -eq 2 ] && note "exactly one base + one platform adjustment of expected_excluded" || failed "expected 2 expected_excluded definitions (base + platform branch), found $n"
if printf '%s\n' "$blk" | grep -qF 'if [ "$(uname -s)" != "Linux" ]; then expected_excluded='; then
  note "the platform branch re-assigns the same variable (non-Linux)"
else
  failed "the expected_excluded platform branch shape changed"
fi
# The two hardcoded `12`s (the gate's comparison literal and the
# mismatch message's) must agree — the T01 duplicate-literal class.
gate12=$(printf '%s\n' "$blk" | sed -n 's/.*\[ "\$results" -eq \([0-9][0-9]*\) \].*/\1/p' | head -1)
msg12=$(printf '%s\n' "$blk" | sed -n 's/.*RESULT-LINE MISMATCH: \$results != \([0-9][0-9]*\).*/\1/p' | head -1)
if [ -n "$gate12" ] && [ "$gate12" = "$msg12" ]; then
  note "the two hardcoded result-line literals agree ($gate12)"
else
  failed "the hardcoded result-line literals diverge (gate '$gate12' vs message '$msg12')"
fi

# (cp2, 2026-12-15) The config-batteries leg split census: the bc8
# job became a two-leg matrix (persist: the feature-disabled
# production-path battery + the plain/local-only persist pair with
# its exclusion map — the pair and its delta stay in one step;
# slice: the integration-tier threading clauses moved
# byte-identical out of the local-only step's run block + the E10
# gate + both SHELL-15 clippy seats + the #163 witness). Zero pin
# literals move; the structural facts pinned here are the leg
# matrix itself, the if-condition census and the moved commands'
# presence in the slice leg.
echo "config-batteries leg split (cp2):"
n=$(grep -c 'leg: \[persist, slice\]' "$wf")
[ "$n" -eq 1 ] && note "the leg matrix appears exactly once" || failed "expected exactly 1 leg matrix line (config-batteries), found $n"
n=$(grep -c "if: matrix.leg == 'persist'" "$wf")
[ "$n" -eq 2 ] && note "the persist leg carries exactly two gated steps (production-path + local-only)" || failed "expected 2 persist-leg if-conditions, found $n"
n=$(grep -c "if: matrix.leg == 'slice'" "$wf")
[ "$n" -eq 5 ] && note "the slice leg carries exactly five gated steps (integration tier + E10 + both clippy seats + the witness)" || failed "expected 5 slice-leg if-conditions, found $n"
blk=$(sed -n "/- name: Local-only slice integration tier/,/store_selection_refuses_database_without_the_sqlite_feature/p" "$wf")
if [ -n "$blk" ]; then note "the slice-leg integration-tier step found"; else failed "the slice-leg integration-tier step not found"; blk=""; fi
if [ -n "$blk" ] && printf '%s\n' "$blk" | grep -qF 'cargo check -p engine-slice --no-default-features'; then
  note "the integration-tier threading clause rides the slice leg"
else
  failed "the integration-tier threading clause missing from the slice leg"
fi
if [ -n "$blk" ] && printf '%s\n' "$blk" | grep -qF 'cargo test --locked -p engine-slice --no-default-features --lib store_selection_refuses_database_without_the_sqlite_feature'; then
  note "the fail-visible refusal rides the slice leg"
else
  failed "the fail-visible refusal missing from the slice leg"
fi

# The macos-arm64 job: the serial engine-slice heavy battery is
# RETIRED (cp2, 2026-12-15 — the bc11 transfer executed: the
# coverage moved to the heavy-shard job's macos-15 legs, which pin
# the counts per group); the superseded whole-battery command, its
# macos-heavy.log tee target and the superseded aggregate command
# must be GONE everywhere; the shell-lib and E4 discovery steps
# must REMAIN (engine-shell's macOS coverage never leaves this
# job); the E4 accounting reads the shell logs only.
if grep -qF 'cargo test -p engine-slice --features engine-slice/crash-test-seams,engine-slice/test-support 2>&1 | tee macos-heavy.log' "$wf" || grep -qF 'cargo test --locked -p engine-slice --features engine-slice/crash-test-seams,engine-slice/test-support 2>&1 | tee macos-heavy.log' "$wf"; then
  failed "the retired macos-arm64 whole-battery heavy command still appears"
else
  note "the macos-arm64 whole-battery heavy command is gone (the bc11 transfer)"
fi
n=$(grep -c 'macos-heavy' "$wf" || true)
[ "$n" -eq 0 ] && note "the retired macos-heavy.log log name is gone everywhere" || failed "macos-heavy still referenced ($n occurrence(s))"
n=$(grep -c -- '--workspace --exclude engine-shell' "$wf" || true)
[ "$n" -eq 0 ] && note "the superseded macOS workspace command is gone" || failed "the superseded macOS workspace command still appears ($n occurrence(s))"
n=$(grep -c 'macos-workspace' "$wf" || true)
[ "$n" -eq 0 ] && note "the superseded macos-workspace log name is gone" || failed "macos-workspace still referenced ($n occurrence(s))"
if grep -qF 'logs="macos-shell-lib.log macos-shell-integration.log"' "$wf"; then
  note "the E4 accounting step reads the shell logs (relative gate intact)"
else
  failed "the E4 accounting step no longer reads the shell logs"
fi
if grep -q 'Tests (engine-shell library' "$wf" && grep -q 'one test per process, metadata-discovered' "$wf"; then
  note "engine-shell macOS coverage stays in macos-arm64 (shell-lib + E4 discovery)"
else
  failed "engine-shell macOS shell-lib/E4-discovery steps missing"
fi

# (bc11, 2026-11-29) The heavy-suite sharding census: the ONE serial
# heavy Tests step (measured 516s at run 46313263182) became the
# heavy-shard matrix (os x group g1/g2/g3, fail-fast: false), each
# group with its own tee log, its own centralized pin set and its
# own count gate. Every case below pins a structural fact of that
# restructure; the sum control and the partition control are the
# decomposition proofs (a group pin or a --test target that moves
# without its siblings reconciling fails here — the bc9 forced-
# touchpoint discipline).
echo "heavy-suite sharding (bc11):"
# The matrix: the group list appears in EXACTLY ONE matrix (the new
# heavy-shard job); the superseded heavy-tests job id and its
# aggregate log name are GONE; the macOS heavy step keeps the
# whole-battery command (bc10, untouched by bc11 — see the bc11
# note in that job for the documented rationale).
n=$(grep -c 'group: \[g1, g2, g3\]' "$wf")
[ "$n" -eq 1 ] && note "the heavy-shard group matrix appears exactly once" || failed "expected exactly 1 group matrix line (g1/g2/g3), found $n"
n=$(grep -c '^  heavy-shard:' "$wf" || true)
[ "$n" -eq 1 ] && note "the heavy-shard job id present exactly once" || failed "expected exactly 1 heavy-shard job id, found $n"
n=$(grep -c '^  heavy-tests:' "$wf" || true)
[ "$n" -eq 0 ] && note "the superseded heavy-tests job id is gone" || failed "the superseded heavy-tests job id still appears ($n occurrence(s))"
n=$(grep -cF 'tests-heavy.log' "$wf" || true)
[ "$n" -eq 0 ] && note "the superseded aggregate heavy log name is gone" || failed "tests-heavy.log still referenced ($n occurrence(s))"
if grep -qF "if: runner.os == 'Linux' && matrix.group == 'g1'" "$wf"; then
  note "the F-06 canary stays exactly once (Linux, g1 only)"
else
  failed "the F-06 canary lost its exactly-once gating (Linux && g1)"
fi

# Per group: the tee target and all three parse expressions read
# the SAME log (a log-name drift would parse a stale or empty file
# and silently miscount), and the Linux pins are extractable.
heavy_sum_p=0
heavy_sum_i=0
heavy_sum_r=0
for g in g1 g2 g3; do
  blk=$(sed -n "/- name: Tests (heavy shard $g /,/RESULT-LINE MISMATCH/p" "$wf")
  if [ -n "$blk" ]; then note "heavy-shard $g step found"; else failed "heavy-shard $g step not found"; continue; fi
  log=$(printf '%s\n' "$blk" | sed -n 's/.*tee \(tests-heavy-g[0-9]*\.log\).*/\1/p' | head -1)
  if [ -n "$log" ]; then
    # g1 tees TWICE (cargo refuses --doc mixed with the other target
    # selectors, so the doc-tests append via `tee -a` to the same
    # log): one tee + one tee -a + three parses = 5 references;
    # g2/g3 have no doc leg: one tee + three parses = 4.
    want=4
    if [ "$g" = "g1" ]; then want=5; fi
    n=$(printf '%s\n' "$blk" | grep -cF "$log" || true)
    [ "$n" -eq "$want" ] && note "heavy-shard $g tee and all three parses read $log" || failed "heavy-shard $g log $log referenced $n times (want exactly $want: tee(s) + three parses)"
  else
    failed "heavy-shard $g tee log not found"
  fi
  ep=$(printf '%s\n' "$blk" | sed -n 's/^ *expected=\([0-9][0-9]*\)$/\1/p' | head -1)
  ei=$(printf '%s\n' "$blk" | sed -n 's/^ *expected_ignored=\([0-9][0-9]*\)$/\1/p' | head -1)
  er=$(printf '%s\n' "$blk" | sed -n 's/^ *expected_results=\([0-9][0-9]*\)$/\1/p' | head -1)
  # (duplicate-expected census — the #328 light-confirmation's LOW-1 hardening:
  # bash honors the LAST assignment while this mirror reads head -1 (FIRST match),
  # so a duplicated gate literal inside a block reads GREEN here while the live
  # CI gate runs the stale value [measured: run 50548187392's two g1 reds — the
  # re-hop both-keeps artifact left expected=1152 under the correct 1173]. Each
  # gate block carries at most ONE bare expected=/expected_ignored=/
  # expected_results= assignment and at most ONE MINGW case arm. Both pin loops
  # carry it — the class is general.)
  nb=$(printf '%s\n' "$blk" | grep -cE '^ *expected=[0-9]+$' || true)
  ni=$(printf '%s\n' "$blk" | grep -cE '^ *expected_ignored=[0-9]+$' || true)
  nr=$(printf '%s\n' "$blk" | grep -cE '^ *expected_results=[0-9]+$' || true)
  nm=$(printf '%s\n' "$blk" | grep -cF 'MINGW*|MSYS*|CYGWIN*)' || true)
  if [ "$nb" -le 1 ] && [ "$ni" -le 1 ] && [ "$nr" -le 1 ] && [ "$nm" -le 1 ]; then
    note "heavy-shard $g carries no duplicate gate literals (census $nb/$ni/$nr/$nm)"
  else
    failed "heavy-shard $g DUPLICATE gate literals (bare expected=$nb ignored=$ni results=$nr MINGW=$nm — want <=1 each: bash last-assignment-wins vs the head -1 mirrors read GREEN while the live gate runs the stale duplicate)"
  fi
  er=$(printf '%s\n' "$blk" | sed -n 's/^ *expected_results=\([0-9][0-9]*\)$/\1/p' | head -1)
  if [ -n "$ep" ] && [ -n "$ei" ] && [ -n "$er" ]; then
    note "heavy-shard $g Linux pins: $ep passed / $ei ignored / $er result lines"
    heavy_sum_p=$((heavy_sum_p + ep))
    heavy_sum_i=$((heavy_sum_i + ei))
    heavy_sum_r=$((heavy_sum_r + er))
  else
    failed "heavy-shard $g pin literals incomplete (passed='$ep' ignored='$ei' results='$er')"
  fi
done
# (final-ci-pins, 2026-12-24 EST) The step title must agree with the actual group enumeration; the stale 49-vs-59 title drift was not covered by the census alone.
title_list_mismatch() { # $1 = workflow; $2 = group; returns 0 iff title/list disagree
  tc_blk=$(sed -n "/- name: Tests (heavy shard $2 /,/RESULT-LINE MISMATCH/p" "$1")
  tc_title=$(printf '%s\n' "$tc_blk" | grep -oE '[0-9]+ integration binaries' | head -1 | grep -oE '^[0-9]+' || true)
  tc_count=$(printf '%s\n' "$tc_blk" | grep -o -- '--test [A-Za-z0-9_-]*' | wc -l)
  if [ -z "$tc_title" ]; then return 0; fi
  [ "$tc_title" -ne "$tc_count" ]
}
for g in g1 g2 g3; do
  if title_list_mismatch "$wf" "$g"; then
    failed "heavy-shard $g title/list mismatch (title '$tc_title', listed $tc_count)"
  else
    note "heavy-shard $g title matches $tc_count listed integration binaries"
  fi
  if [ "$g" = g1 ]; then tc_g1_title=$tc_title; tc_g1_count=$tc_count; fi
done
sed "s/+ $tc_g1_title integration binaries/+ $((tc_g1_title + 1)) integration binaries/" "$wf" > "$tmp/title-doctored.yml"
if [ "$(cat "$wf")" = "$(cat "$tmp/title-doctored.yml")" ]; then
  failed "the g1 title negative control was a no-op"
elif title_list_mismatch "$tmp/title-doctored.yml" g1; then
  note "a stale g1 title breaks the title/list control ($tc_g1_count listed versus $((tc_g1_title + 1)) in the fixture)"
else
  failed "a stale g1 title passed the title/list control"
fi
# (final-ci-pins, 2026-12-24 EST) Directly mirror the measured shared-base and Windows g1 pins.
blk=$(sed -n "/- name: Tests (heavy shard g1 /,/RESULT-LINE MISMATCH/p" "$wf")
for lit in 'expected=1329' 'MINGW*|MSYS*|CYGWIN*) expected=1321 ;;' 'expected_results=72'; do
  if printf '%s\n' "$blk" | grep -qF "$lit"; then note "g1 measured platform pin present: $lit"
  else failed "g1 measured platform pin ABSENT: $lit"; fi
done
# (dec2 flake corrective, 2026-12-04) +1 g1 passed: the slice
# lib's concurrent-mint witness (the persist twin) — the heavy
# sum moves 1008 -> 1009 in step with the g1 pin (647 -> 648,
# MEASURED 648/48/59 at the lane tree dc52dfa with the CI's
# exact command pair incl. the --doc leg, exit 0, zero
# failures; ignored 48 and result lines 59 unmoved).
# (2026-12-04, the dec2 D1 #169 conflict resolution) this
# lane's +36 composed with the corrective's +1: g1 648 -> 684
# and the heavy sum 1009 -> 1045, RE-MEASURED at the resolved
# head (main 526f018 merged into ee/dec2-d1) with the CI's
# exact command pair incl. the --doc leg, exit 0, zero
# failures (ignored 69 and result lines 93 unmoved).
# (dec2 R4-1a, 2026-12-05, the Rust-native behavior seam) +2 g1:
# the gatehouse captured-input replay's double-run identity and the
# typed fail-visible divergence teeth — g1 684 -> 686 and the heavy
# sum 1045 -> 1047, MEASURED at this tree with the CI's exact
# command pair incl. the --doc leg, exit 0, zero failures (ignored
# 69 and result lines 93 unmoved).
# (dec2 D2, 2026-12-05, the R2-D0 §8 D2 one project/application
# service boundary) +14 g1: the 12-witness service battery (every
# operation/typed refusal, incl. the real SQLite stale-parent and
# both real Unknown commit windows), the service's v2 asset-byte
# witness, and the recovery walk's total-record-budget witness —
# g1 686 -> 700 and the heavy sum 1047 -> 1061, MEASURED at this
# tree with the CI's exact command pair incl. the --doc leg, exit 0,
# zero failures (ignored 69 and result lines 93 unmoved).
# (wave-1a schema step 2, 2026-12-11) +11 g1 lib tests: the
# rotation/scale value-op slice — 6 RED-at-base admission/seam
# witnesses (the absent-when-default bits law, the triples seam
# extension, documents_bit_identical over the new fields, the
# no-op + v1-head upgrade laws) + the inspector Move/Turn/Size
# full-UI battery — g1 838 -> 849 and the heavy sum 1201 -> 1212,
# MEASURED 849/53/61 at the lane tree 75b8825 with the CI's exact
# command pair incl. the --doc leg (exit 0, zero failures;
# ignored 53 and result lines 61 unmoved; Windows composes
# 835 -> 846 — crate-internal lib tests, no cfg gates, no new
# binaries).
# The UI adds 20 unconditional tests in g1, including four from its
# review. The Windows g1 result was 866/53/61 at tree 4e912cc0.
# (r4-1c, 2026-12-12) The play-seam dynamic crate's 13 engine-slice
# library tests (7 play + 5 physics_replay + 1 hub battery) move the
# g1 pin 875 -> 888, Windows composes 872 -> 885 (zero cfg gates);
# the heavy sum control moves 1238 -> 1251 in step.
# (wave-1a step 3, 2026-12-12) The parent-reference full slice moves
# the g1 pin 888 -> 906 (+18: schema-core 9 + UI 8 + the build
# witness 1; Windows composes 885 -> 903, zero cfg gates); the heavy
# sum control moves 1251 -> 1269 in step (MEASURED at the lane tree
# 6ef15657, the workflow's own command pair + awk).
# (fa07, 2026-12-12) The locator's 7 library tests move the g1 pin
# 906 -> 913, Windows composes 903 -> 910 (zero cfg gates); the heavy
# sum control moves 1269 -> 1276 in step (MEASURED at the lane tree
# 0620be76, the workflow's own command pair + awk).
# COMPOSED (2026-12-13, delta-derived): main's 1275 + PERSIST-RACE's +2 = 1277.
# (r4-debug, 2026-12-14) The replay_transfer binary joins g1 name-sorted (+9) + bins +1 + replay_fixture +1: g1 914 -> 925 / Win 911 -> 922, result lines 61 -> 62; the heavy sum control 1277 -> 1288 in step (MEASURED at 81c21c5a).
# (r4-debug remediation, 2026-12-14) +3 Linux (the fail-closed closures; +2 Windows — the symlink guard unix-only): g1 925 -> 928 / Win 922 -> 924; the heavy sum control 1288 -> 1291.
# (fa07x COMPOSED at the 2026-12-14 rebase onto post-#274 main) The index batteries +2: g1 928 -> 930 / Win 924 -> 926; the heavy sum control 1291 -> 1293.
# (fa07x remediation COMPOSED, 2026-12-14) The four review-equivalence witnesses +4: g1 930 -> 934 / Win 926 -> 930; the heavy sum control 1293 -> 1297 (measured at f7753094, slice-lib 536 -> 540).
# (p0edit, 2026-12-15) The repair witnesses +6: g1 934 -> 940 / Win 930 -> 936; the heavy sum control 1297 -> 1303.
# (p0play, 2026-12-15) The D3 witnesses +3 composed on main eda8bb1d: g1 940 -> 943 / Win 936 -> 939; the heavy sum 1303 -> 1306.
# (p0play remediation, 2026-12-15) The non-advanceable-counters witness +1: g1 943 -> 944 / Win 939 -> 940; the heavy sum 1306 -> 1307.
# (p0play round-2, 2026-12-16) The A1 horizon-rung witnesses: g1 944 -> 948 / Win 940 -> 944; the heavy sum 1307 -> 1311; shard-core 789 -> 794 (Darwin 718 -> 723, the aggregate 2161 -> 2166).
# (replay2, 2026-12-16) The replay increment: g1 948 -> 970 / Win 944 -> 966 (slice lib +12, bins +1, replay_seek +9 joins g1); the heavy sum 1311 -> 1333; shard-core 794 -> 797 (Darwin 723 -> 726, the aggregate 2166 -> 2169); result lines 62 -> 63.
# (author1, 2026-12-16) The Phase-1 authoring arc: g1 970 -> 985 / Win 966 -> 981 (slice lib +15: the six slices' +13 + the remediation's +2); the heavy sum 1333 -> 1348.
# (author1 round-2, 2026-12-16) The ancestor-arm witness +1: g1 985 -> 986 / Win 981 -> 982; the heavy sum 1348 -> 1349.
# (nav3, 2026-12-17) The Phase-3 navigation arc: g1 986 -> 1005 / Win 982 -> 1001 (+19 platform-uniform); the heavy sum 1349 -> 1368. The remediation +2 -> 1007/1003/1370.
# (gizmo2, 2026-12-17) The Phase-2 transform tooling composed on #288: g1 1007 -> 1026 / Win 1003 -> 1022 (+19 platform-uniform); the heavy sum 1370 -> 1389. The headless-sqlite battery rides the unpinned E10 leg (its +3 movement disclosed, no census home).
# (nav3 remediation, 2026-12-16) The pr288 review's two remediation witnesses: g1 1005 -> 1007 / Win 1001 -> 1003 (MEASURED 1007/53/63 at b4d4e75a, platform-uniform); the heavy sum 1368 -> 1370.
# (drift-check, 2026-12-17) The register-drift witness +1 composed on main 520e3d57: g1 1078 -> 1079 / Win 1074 -> 1075 (MEASURED 1079/55/64 at the lane head 89273efe, platform-uniform); the heavy sum 1441 -> 1442. The sqlite lib's +1 (324 -> 325) rides the unpinned E10 leg — disclosed movement, no census home.
# (rebound, 2026-12-17) The one-handle matrix +9 Linux / +7 Windows composed on main 520e3d57: g1 1078 + 9 -> the chain-hop composition below (MEASURED 1087/55/64 at ce08038a, the workflow's verbatim command + awk). The sqlite headless lib's +9 (324 -> 333) rides the unpinned E10 leg — disclosed movement, no census home.
# (rebound chain hop, 2026-12-18) The #305 merge composition on main 43942a54: the drift-check +1 composed with the rebound +9 — the heavy sum 1442 + 9 = 1451 (g1 1088 / Win 1082), MEASURED at the merged tree (the log retained at rebound-evidence/g1-measured-at-chainhop.log).
# (trsexp hop, 2026-12-18) The items-2+3 witnesses +4 (slice-lib, platform-uniform) composed onto post-#306 main at the hop aba98aee: g1 1088 -> 1092 / Win 1082 -> 1086; the heavy sum 1451 -> 1455 (MEASURED 1092/55/64 at the merged tree, the workflow's verbatim command + awk, the log retained at p0e2-evidence/trsexp-g1-at-merged-tree.log; the core shard + renderer unmoved).
# (inputdet chain hop, 2026-12-18) The editor input-determinism witnesses +9 composed onto post-#308 main 877c1353 at this hop: g1 1092 -> 1101 / Win 1086 -> 1095; the heavy sum 1455 -> 1464 (the lease-law MEASUREMENT at the merged tree, the command from the MERGED workflow file; the log retained at inputdet-evidence/g1-measured-at-chainhop.log); the core shard composes UNCHANGED at 816/745 (the shard aggregate 2190); renderer unmoved.
# (cook further hop, 2026-12-18) The graphics-B first slice composed on post-#309 main 76ce2c4b: +2 passed / +3 ignored (the lease MEASURED at base, head AND the first hop — 1090/58/64 exactly the composed prediction, the logs retained) — the heavy sum 1464 + 2 = 1466, the ignored sum 76 + 3 = 79 (g1 1103 / Win 1097, ignored 58) — measurement pending at that hop; later measured hops below supersede it (historical narrative).
# (e1 authored-repair, 2026-12-18) The three blockers' witnesses +14 platform-uniform: g1 1103 -> 1117 / Win 1097 -> 1111; the heavy sum 1466 -> 1480 (MEASURED 1117/58/64 at 64490447 off main 21814363; the core shard + renderer unmoved).
# (e6 reparent-redo, 2026-12-19) The redo witnesses +4: g1 1117 -> 1121 / Win 1111 -> 1115; the heavy sum 1480 -> 1484 (MEASURED 1121/58/64 at 3c5d3a02; the sqlite +3 rides the unpinned E10 leg).
# (cook2-p2, 2026-12-19) cook_storage joins g1 (+3p/+1i/+1r): g1 1133 -> 1136 / Win 1123 -> 1127; the heavy sum 1495 -> 1496; the ignored-sum 83 -> 84; the result-sum 99 -> 100; the census 87 -> 88 (MEASURED 1136/64/66 by the orchestrator at the list-edited tree).
# (a3 joined-path hop, 2026-12-19) The joined-path matrix inside the ALREADY-LISTED cook_storage binary: +2 passed / +1 ignored platform-uniform, result lines unmoved — g1 1150 -> 1152 / Win 1144 -> 1146; the heavy sum 1513 -> 1515; the ignored sum 88 -> 89; the result sum 101 unmoved (MEASURED 1152/68/67 at the lane head 2fde2bfd by the lane's verbatim-pair run, RUNNER-EXIT=0, the log retained at a3-evidence/g1-measured-at-a3-head.log; the lease law — the pin moves from the measured actuals; the orchestrator's pin commit at the hop carries the workflow mirrors in the SAME commit; CI + the review re-derive).
# (d3 reparent hop, 2026-12-19) the two diagnostic battery witnesses (+2 passed, lib, platform-uniform; ignored + result lines unmoved): g1 1150 -> 1152 / Win 1144 -> 1146; the heavy sum 1513 -> 1515 (MEASURED 1152/67/67 at d5119372 by the lane's verbatim pair, EXIT 0, ZERO FAILED-lines — raw log + scripts retained at d3-evidence/gates-final/; the record head 550f236b is docs-only — the #322 pin-exclusion precedent carries it mechanically; the orchestrator's pin commit at the hop moves the workflow mirrors in the SAME commit; CI + the review re-derive).
# (d3 composed hop, 2026-12-19) the re-hop measurement at the merged tree e539f93d (the orchestrator's re-run of the lane's verbatim pair; the stagger guard CLEAR — the contamination lesson): MEASURED 1154/68/67 FAILED 0 chain-exit 0 (d3-evidence/orch-hop-g1-composed.log) — main's 1152 + the D3's +2 platform-uniform: g1 1152 -> 1154 / Win 1146 -> 1148; the heavy sum 1515 -> 1517 (the ignored sum 89 + the result sum 101 UNMOVED — the measurement); the lease law: the measurement governs, never the arithmetic.
# (street-product re-hop, 2026-12-19) the composed LISTED measurement at a75494fe (the orchestrator's run of the verbatim pair; wall 230s; FAILED 0; the raw log at c-evidence/orch-hop-g1-composed.log): g1 1171/70/69 — the heavy sums 1517->1534 / 89->91 / 101->103 in the SAME commit as the workflow pins (the lease law; Win 1165 via the standing −6 delta — the CI windows leg empirical); the groups census 91 moved with the listing (a75494fe).
# (d2 storage re-hop, 2026-12-19) the composed measurement at the re-hop tree (the orchestrator's verbatim-pair run; wall 149s warm after the 88s full-surface compile; FAILED 0; d2-evidence/orch-hop-g1-composed.log): g1 1173/70/69 — the heavy sum 1534->1536 (the ignored 91 + result 103 sums UNMOVED) in the SAME commit as the workflow pins (the lease law; Win 1167 via the standing −6 delta — the CI windows leg empirical). THE DOC-TRUTH CORRECTION RIDES HERE: the street hop left this line a text chimera (-eq 1534 with the stale 1517 note/failed strings — cosmetic, CIgreen because the selftest validates structure not note text); the strings now match the check value.
# (b replay re-hop, 2026-12-19) the composed measurement at the re-hop tree 431b9f40 (the orchestrator's verbatim-pair run; wall 233s fresh target, sccache warm; FAILED 0; rb-evidence/orch-hop-g1-composed.log): g1 1208/70/69 — the heavy pass sum 1536->1571 (the ignored 91 + result 103 sums UNMOVED) in the SAME commit as the workflow pins (the lease law; Win 1202 via the standing −6 delta — the CI windows leg empirical).
# (r replay hop, 2026-12-20) the g1 pair re-run at the composed head 52cb525c (MEASURED 1220/71/69 FAILED 0, exit 0, the raw log at r-evidence/r-composed-g1-raw.log — the orchestrator's tee-target-guarded live extraction): g1 1213 -> 1220 / Win 1207 -> 1214 (standing −6 census delta: 1220−1214=6; zero platform cfgs — the CI windows leg empirical); the heavy pass sum 1576 -> 1583 (the ignored 92 + result 103 sums UNMOVED; the census 91 unmoved — no new binaries) in the SAME commit as the workflow pins (the lease law; the lane scaffold confirmed digit-exact; THE RUN IS THE PIN SOURCE).
# (d2r re-hop-3, 2026-12-20) the g1 pair re-run at the composed head 1ba930b6 (MEASURED 1227/71/69 FAILED 0 exit 0 — raw at d2r-evidence/orch-rehop3-g1-raw.log; the orchestrator's tee-target-guarded live extraction at the composed head, stagger-clear): g1 1220 -> 1227 / Win 1214 -> 1221 (the standing −6: 1227−1221=6; the lane's cfg lines (TWELVE in the contribution diff vs main — the initial 10-count was a CRATES/-ONLY count, and 12 = 10 code + 2 doc mentions vs main, per the D2R-RECONFIRM breakdown; clause corrected per that finding) ALL presentation-feature, zero platform cfgs — REVIEW-10 intake mechanical; the CI windows leg empirical, t01); the heavy pass sum 1583 -> 1590 (the ignored 92 + result 103 sums UNMOVED; the census 91 unmoved — no new binaries) moves in the SAME commit as the workflow pins (the lease law; the pre-registered scaffold 1227/71/69 + Win 1221 + heavy 1590 CONFIRMED DIGIT-EXACTLY — zero unregistered terms; THE RUN IS THE PIN SOURCE).
# (d3 re-hop, 2026-12-20) the g1 pair re-run at the composed head a889ae13 (MEASURED 1236/71/69 FAILED 0 exit 0 — raw at d3-rec-evidence/orch-rehop-g1-raw.log; the orchestrator's tee-target-guarded LIVE extraction, stagger-clear): g1 1227 -> 1236 / Win 1221 -> 1230 (the standing −6: the D3 contribution cfgs = 2× cfg(test) ONLY, zero platform gates — mechanical; the CI windows leg empirical, t01); the heavy pass sum 1590 -> 1599 (the ignored 92 + result 103 sums UNMOVED; the census 91 unmoved — the contribution adds NO listed test binaries); lease-COMPLETENESS enumeration: the renderer/core/persist families UNTOUCHED by D3's slice-lib-only surface. The pre-registered scaffold 1236/71/69 CONFIRMED DIGIT-EXACTLY; THE RUN IS THE PIN SOURCE.
# (r4 residency hop, 2026-12-20) the g1 pair re-run at the composed head eda4cc69 (MEASURED 1239/73/69 FAILED 0 exit 0 — raw at r4-evidence/orch-g1-raw.log; tee-target-guarded LIVE extraction, stagger-clear): g1 1236 -> 1239 / Win 1230 -> 1233 (the standing −6: zero platform cfgs in the lane diff — mechanical) + expected_ignored 71 -> 73 (the two R4 device legs join the LISTED render_street_product binary's ignored count — the SAME presentation-gated family the existing 3 ride; results 69 UNMOVED); the heavy pass sum 1599 -> 1602 AND the heavy ignored sum 92 -> 94 (the heavy result sum 103 + the census 91 UNMOVED — no new listed binaries) move in the SAME commit as the workflow pins (the lease law + lease-COMPLETENESS — the renderer family explicitly UNTOUCHED: 0 test-attribute additions in the renderer diff, the 468/1/9 pins STAND). The scaffold preview confirmed digit-exact; THE RUN IS THE PIN SOURCE.
# (pi product-integration hop, 2026-12-20) the g1 pair re-run at the composed head 1c243492 (MEASURED 1244/76/69 FAILED 0 exit 0 — raw at pi-evidence/orch-g1-raw.log; tee-target-guarded LIVE extraction, stagger-clear): g1 1239 -> 1244 / Win 1233 -> 1238 (the standing −6: platform-uniform additions) + expected_ignored 73 -> 76 (the device legs on the LISTED render_street_product binary); results 69 UNMOVED; the heavy pass sum 1602 -> 1607 AND the heavy ignored sum 94 -> 97 (the heavy result sum 103 + the census 91 UNMOVED — no new binaries) move in the SAME commit as the workflow pins (the lease law + lease-COMPLETENESS — the renderer family UNTOUCHED: the lane surface is slice-only). The lane's projection confirmed digit-exact; THE RUN IS THE PIN SOURCE.
# (sb session-bounds hop, 2026-12-20) the g1 pair re-run at the composed head 6a6aa201 (MEASURED 1246/76/69 FAILED 0 exit 0 — raw at sb-evidence/orch-g1-raw.log; tee-target-guarded LIVE extraction, stagger-clear): g1 1244 -> 1246 / Win 1238 -> 1240 (the standing −6); ignored 76 + results 69 UNMOVED (the separation added no ignored tests, no new result lines); the heavy pass sum 1607 -> 1609 (the ignored 97 + result 103 sums + the census 91 UNMOVED — no new binaries) move in the SAME commit as the workflow pins (the lease law + lease-COMPLETENESS — the lane surface is SLICE-ONLY: the renderer family + persist/core/census UNTOUCHED, zero renderer/pin bytes in the lane diff — orchestrator-verified). The lane's projection confirmed digit-exact; THE RUN IS THE PIN SOURCE.
# (ws workflow-strip hop, 2026-12-20) the g1 pair re-run at the composed head 08845706 (MEASURED 1255/76/69 FAILED 0 exit 0 — raw at ws-evidence/orch-g1-raw.log; tee-target-guarded LIVE extraction, stagger-clear; the compose = main 4b75dcd7 + the lane ca406d06, clean): g1 1246 -> 1255 / Win 1240 -> 1249 (the standing −6); ignored 76 + results 69 UNMOVED (lib +7 + bins-door +2 witnesses, NO new binaries — the census 91 stands); the heavy pass sum 1609 -> 1618 (the ignored 97 + result 103 sums UNMOVED) moves in the SAME commit as the workflow pins (the lease law + lease-COMPLETENESS — the renderer family UNTOUCHED: zero renderer bytes; the COMPLETIONS family carries NO pin — per-case expect-based battery, the completion-batteries CI job verifies it empirically, bash local-green + pwsh CI-empirical per the washer-correct lane labeling). The lane's rebased enumeration (1246+9) confirmed digit-exact; THE RUN IS THE PIN SOURCE.
# (rec replay-control-records hop, 2026-12-20) the g1 pair re-run at the composed head 0e580c9d (MEASURED 1261/76/69 FAILED 0 exit 0 — raw at rec-evidence/orch-g1-raw.log; tee-target-guarded LIVE extraction, stagger-aware): g1 1255 -> 1261 / Win 1249 -> 1255 (the standing −6); ignored 76 + results 69 UNMOVED (the +6 = 5 replay_checkpoint lib witnesses + 1 replay_seek order-independence witness — existing binaries, no new listings); the heavy pass sum 1618 -> 1624 (the ignored 97 + result 103 sums UNMOVED; census 91 unmoved) in the SAME commit as the workflow pins (lease law + lease-COMPLETENESS — the renderer family UNTOUCHED: zero renderer bytes in the lane diff). The lanes pre-registered +6 confirmed digit-exact; THE RUN IS THE PIN SOURCE.
# (c2 reparent-evidence hop, 2026-12-20) composed at 5d410eb8 (main 5e4fad07 = landing #130 + the C2 lane): g1 1261->1266 (ALL FIVE trsexp_c2_* ride — 1261+5 digit-exact; Win 1255->1260; ignored 76 + results 69 UNMOVED); the heavy pass sum 1624->1629 in the SAME commit (ignored 97 + result 103 + census 91 + renderer 474/6/10 UNMOVED — slice-lib-only family). Orchestrator-measured (c2-evidence/orch-g1-raw.log). THE RUN IS THE PIN SOURCE.
# (d2a re-hop-2, 2026-12-20) the UNION composed at 7a43f63d (main c4fe3c5e = landing #131 + the D2A lane + the 8f85f9b5 fold): g1 1266->1270 (Win 1260->1264) — the heavy pass sum 1629->1633 (+4) in the SAME commit; the renderer family MEASURES 474/6/10 UNMOVED BOTH GATES (the branch value carries the+2 — the orchestrator union projection double-counted; the run corrected it); aggregate 2225 stands (816+935+474); ignored 9 + results 49 + heavy-i 97 + heavy-r 103 + census 91 UNMOVED (measured). Orchestrator triple chain (d2a-evidence/orch-measure-rehop.log). THE RUN IS THE PIN SOURCE.
# (sig active-sign-coldstart hop, 2026-12-20) composed at da157be0 (main a587031d = landing #132 + the 1-test-file lane — production byte-zero): g1 1270->1281 / Win 1264->1275 (+11 passed on the LISTED render_street_product binary; ignored 76 + results 69 UNMOVED); the heavy pass sum 1633->1644 in the SAME commit (ignored 97 + results 103 + aggregate 2225 + renderer 474/6/10 + census 91 ALL UNMOVED — measured). Orchestrator tee-guarded chain (sig-evidence/orch-g1-raw.log). THE RUN IS THE PIN SOURCE.
# (exp experience-connect hop, 2026-12-20) composed at 2af0e8c1 (main 4d12dcce = landing #134 + the EXP lane c3369cee + the clean merge): g1 1281->1286 / Win 1275->1280 / ignored 76->77 (+1 the rsp device-leg ignore); heavy pass 1644->1650 (first-pass 1649 OMITTED the g3 +1 — the cli_corpus sixth leg rides the G3 list, invisible to the g1-only measurement; the completeness follower corrects with g3 259->260 in the same commit — LEASE-COMPLETENESS #2) + heavy ignored 97->98 (=77+14+7) IN THIS MIRROR-PAIR; heavy results 103 UNMOVED (=69+14+20 — g1's 69 measured a constant; existing-binary legs only); aggregate 2225 (shards 816+935+474) + ignore-9 + result-49 + census 91 UNMOVED (zero shard bytes). THE LANE'S +6 PROJECTION CORRECTED TO +5 BY THE RUN (one leg outside the measured composition — disclosed). Orchestrator tee-guarded chain (exp-evidence/orch-measure-compose.log). THE RUN IS THE PIN SOURCE.
# (desktop follow-up composed hop, 2026-12-21) g1 1286->1290 / Win 1280->1284;
# heavy pass sum 1650->1654 in the SAME commit. Measured 1290/80/69 at 390fa3c3;
# renderer shard/release 474/6/10 and all other families UNMOVED.
# (store-composed-stage-b, 2026-12-23) Historical identities (parent/pre-commit only):
# HUB base 1c69cbb20f914ca5d796c45780a2fffa8d8234a9 /
# 439dc2693375fb79c701740ddd0e4598a12bb177;
# store topic ec4aa6670e375fdd9987ceefd5b2bb4d42094cb7 /
# 7840e615d43693dc2d59ac855e85a330bdf1f367.
# Measured evidence is indexed in the EXTERNAL integration handoff supplied with
# STORE-ART-COMPOSED-PREPARATION-RELEASE-001; no clean-clone evidence path is claimed.
# Stage-B measured Linux actuals:
# g1 1300/0/80/69, g2 105/0/14/15, g3 260/0/7/20,
# heavy 1665/0/101/104, target census 92;
# core 816/0/3/25, persist 935/0/0/14, renderer debug/release 476/0/8/10,
# shard 2227/0/11/49 unchanged. Windows and macOS remain UNMEASURED;
# shared g2 candidate pins are not Windows actuals.
# (final-ci-pins, 2026-12-24 EST) MEASURED post-listing Linux groups: g1+doc 1326/80/72, g2 109/14/16, g3 260/7/20. Heavy mirrors are 1695/101/108; hosted Ubuntu agrees and every new target passes on every OS.
# Pusher adds three passing g1 tests (import, lifecycle, static proxy).
[ "$heavy_sum_p" -eq 1698 ] && note "the three heavy-group passed pins sum to the current aggregate (1698)" || failed "heavy-group passed pins sum to $heavy_sum_p, the current aggregate pin is 1698"
# (d2 storage hop, 2026-12-19) the +2 slice lib witnesses (the A1 registration-boundary refusal + the A2 bound/parse batteries; platform-uniform; ignored + result lines unmoved): g1 1150 -> 1152 / Win 1144 -> 1146; the heavy sum 1513 -> 1515 (MEASURED 1152/67/67 at 7bba86b9 by the lane's verbatim pair, Chain/Doc EXIT 0, ZERO FAILED-lines — raw log + summary retained at d2-evidence/; the orchestrator re-parsed at intake — digit-exact; the pin commit moves the workflow mirrors in the SAME commit per the lease law; CI + the review re-derive).
# (persist-race, 2026-12-13) The seam-gated witnesses +2: g1 906 -> 908 / Win 903 -> 905; the heavy sum control 1269 -> 1271 in step (MEASURED at f1d10888).
# (g01, 2026-12-19) g1's ignored +2 (the device tests): 74 -> 76.
# (exp experience-connect hop, 2026-12-20) composed at 2af0e8c1 (main 4d12dcce = landing #134 + the EXP lane c3369cee + the clean merge): g1 1281->1286 / Win 1275->1280 / ignored 76->77 (+1 the rsp device-leg ignore); heavy pass 1644->1650 (first-pass 1649 OMITTED the g3 +1 — the cli_corpus sixth leg rides the G3 list, invisible to the g1-only measurement; the completeness follower corrects with g3 259->260 in the same commit — LEASE-COMPLETENESS #2) + heavy ignored 97->98 (=77+14+7) IN THIS MIRROR-PAIR; heavy results 103 UNMOVED (=69+14+20 — g1's 69 measured a constant; existing-binary legs only); aggregate 2225 (shards 816+935+474) + ignore-9 + result-49 + census 91 UNMOVED (zero shard bytes). THE LANE'S +6 PROJECTION CORRECTED TO +5 BY THE RUN (one leg outside the measured composition — disclosed). Orchestrator tee-guarded chain (exp-evidence/orch-measure-compose.log). THE RUN IS THE PIN SOURCE.
# (use measure hop, 2026-12-21) composed at e374b2f28a (single lane commit off #135): the IGNORED axis only — g1 expected_ignored 77->80 (+3 the harness legs) -> heavy ignored-sum 98->101 (=80+14+7) in the SAME commit; heavy pass-sum 1650 + heavy result-sum 103 + everything else UNMOVED (MEASURED 1286/80/69 FAILED 0 exit 0 — use-evidence/orch-g1-raw.log; THE RUN IS THE PIN SOURCE).
[ "$heavy_sum_i" -eq 101 ] && note "the three heavy-group ignored pins sum to the current aggregate (101)" || failed "heavy-group ignored pins sum to $heavy_sum_i, the current aggregate pin is 101"
# (replay2, 2026-12-16) g1's result lines 62 -> 63 (the replay_seek entry): the heavy-group sum 96 -> 97.
# (g01, 2026-12-19) g1's result lines +1: 97 -> 98.
[ "$heavy_sum_r" -eq 108 ] && note "the three heavy-group result-line pins sum to the current aggregate (108)" || failed "heavy-group result-line pins sum to $heavy_sum_r, the current aggregate pin is 108"

# The mechanical partition control: the three groups' --test lists
# must partition the battery — every listed target in exactly one
# group, 83 in total (the cargo-metadata enumeration at the bc11
# base a7fbbb0, name-sorted; a new engine-slice test target
# requires re-deriving the groups and updating this census in the
# same change — the documented maintenance obligation), and the
# lib/bins/doc-tests invocation rides in g1 ALONE (the aggregate
# command's lib/bin/doc coverage, exactly once).
listed=$(for g in g1 g2 g3; do
  sed -n "/- name: Tests (heavy shard $g /,/RESULT-LINE MISMATCH/p" "$wf"
done | grep -o -- '--test [A-Za-z0-9_-]*' | sed 's/^--test //' | sort)
n=$(printf '%s\n' "$listed" | grep -c .)
# (r4-debug, 2026-12-14) replay_transfer joins g1: the groups list 84 --test targets.
# (replay2, 2026-12-16) replay_seek joins g1 name-sorted: the groups list 85 --test targets.
# (orchestrator pin, 2026-12-16) The wgslc leg joins the count census
# (E6-2's lease item, tracked since #282's review): 30/0/6 MEASURED at
# 51e6e861. The literals must stay present + aligned in the workflow.
# (E6-3, 2026-12-17) The emitter battery: 30 -> 39 passed, 6 -> 7 result lines.
# (E6-4 lease, 2026-12-17) The hash-order witness: 39 -> 40.
# (E6-5 lease, 2026-12-17) The div/rem refusal witness: 40 -> 41.
for lit in 'WGLSC COUNT MISMATCH: $passed != 41' 'WGLSC IGNORED MISMATCH: $ignored != 0' 'WGLSC RESULT-LINE MISMATCH: $results != 7'; do
  if grep -qF "$lit" "$wf"; then note "the wgslc census literal present: $lit"
  else failed "the wgslc census literal ABSENT from the workflow: $lit"; fi
done
# (g01, 2026-12-19) render_mip_levels joins g1: the census 85 -> 86.
# (e5 street-planning, 2026-12-19) render_street_module joins: the census 86 -> 87.
# (street demo, 2026-12-19) render_street_scene joins: the census 87 -> 88.

# (street-product hop, 2026-12-19) street_product + render_street_product join g1 NAME-SORTED: the groups list 89 -> 91 = the tree enumeration (the E5 listing — the orchestrator's re-hop commit; the lane-head selftest's unlisted-binary class CLEARS with it; the note text's historic '88'-vs-check-89 drift corrected to match the check — cosmetic, the check value is the functional literal; the pins + the heavy mirrors move separately from the composed MEASUREMENT per the lease law).

# (store-composed-stage-b) store_backed_art joins g2 name-sorted: the groups
# list 91 -> 92 = the tree enumeration; the target is the only added binary.
# (ci-companion-candidate, 2026-12-24 EST) collision_authoring, gameplay_editor, and play_performance join g1 at the reviewed positions; tree/listed census 93 -> 96. Final count pins derive from the locked Linux matrix and hosted run 51726487716 occurrence-validated actuals; no projected value is a pin.
[ "$n" -eq 96 ] && note "the three groups list 96 --test targets (the metadata enumeration)" || failed "the groups list $n --test targets (want 96)"
dups=$(printf '%s\n' "$listed" | uniq -d)
if [ -z "$dups" ]; then
  note "no test target appears in two groups"
else
  failed "test target(s) listed in more than one group: $dups"
fi
blk=$(sed -n "/- name: Tests (heavy shard g1 /,/RESULT-LINE MISMATCH/p" "$wf")
if grep -qF -- '--lib --bins' <<< "$blk" && grep -qF -- '--doc' <<< "$blk"; then
  note "g1 carries the lib/bins invocation plus the doc-tests leg"
else
  failed "g1 lost the lib/bins/doc-tests invocation"
fi
for g in g2 g3; do
  blk=$(sed -n "/- name: Tests (heavy shard $g /,/RESULT-LINE MISMATCH/p" "$wf")
  if printf '%s\n' "$blk" | grep -q -- '--lib\|--bins\|--doc'; then
    failed "heavy shard $g grew a lib/bins/doc flag (g1's alone)"
  else
    note "heavy shard $g is integration-binary-only (no lib/bins/doc flag)"
  fi
done

# Negative controls (the checks above must actually bite): a
# doctored workflow with ONE group's passed pin moved by one breaks
# the sum control; a doctored workflow with ONE g3 target also
# listed in g2 breaks the partition control.
# (dec2audit AUD-CI-01, 2026-12-03) The sum negative control now
# DERIVES its expectation from the live values. The original form
# compared the doctored sum against a frozen literal two re-pins
# stale (931; live 1008), so a normal doctoring (1009) AND a no-op
# doctoring that left the pins untouched (1008) both took the
# success branch — the control could not bite while reporting that
# it had. Now the doctored sum must differ from the live sum by
# EXACTLY one (a silent sed no-op — the hardcoded-indentation match
# failing — and a multi-match both fail loudly), which is precisely
# the off-by-one the real sum predicate (sum == heavy_sum_p,
# verified against the aggregate literal above) rejects; a no-op
# fixture additionally proves the no-op detection itself bites.
sum_control_bites() { # $1 = doctored workflow; 0 iff exactly one group pin moved by one
  dsum=0
  for g in g1 g2 g3; do
    dp=$(sed -n "/- name: Tests (heavy shard $g /,/RESULT-LINE MISMATCH/p" "$1" | sed -n 's/^ *expected=\([0-9][0-9]*\)$/\1/p' | head -1)
    dsum=$((dsum + dp))
  done
  if [ "$dsum" -eq "$heavy_sum_p" ]; then
    printf '  (sum control: the doctoring was a no-op - the sum is still %s)\n' "$dsum" >&2
    return 1
  fi
  if [ "$dsum" -ne $((heavy_sum_p + 1)) ]; then
    printf '  (sum control: broken fixture - the sum moved %s -> %s, want exactly +1)\n' "$heavy_sum_p" "$dsum" >&2
    return 1
  fi
  return 0
}
doctor="$tmp/bc11-doctored.yml"
ep1=$(sed -n "/- name: Tests (heavy shard g1 /,/RESULT-LINE MISMATCH/p" "$wf" | sed -n 's/^ *expected=\([0-9][0-9]*\)$/\1/p' | head -1)
sed "s/^          expected=$ep1\$/          expected=$((ep1 + 1))/" "$wf" > "$doctor"
if sum_control_bites "$doctor"; then
  note "a moved group pin breaks the sum control (sum $heavy_sum_p -> $((heavy_sum_p + 1)), off the aggregate the positive control verified)"
else
  failed "the heavy-sum negative control did not bite on a real pin move"
fi
# The no-op fixture: a doctoring whose sed pattern cannot match (the
# exact hardcoded-indentation hazard) must be DETECTED as a no-op,
# not reported as a biting control.
sed "s/^        expected=$ep1\$/        expected=$((ep1 + 1))/" "$wf" > "$doctor"
if sum_control_bites "$doctor"; then
  failed "a NO-OP doctoring passed the sum negative control (the cannot-bite detection is itself vacuous)"
else
  note "a no-op doctoring is caught (a silent sed match failure cannot masquerade as a biting control)"
fi
sed "s/ --test audit_f07_persistence/ --test audit_f07_persistence --test s6_soak/" "$wf" > "$doctor"
dlisted=$(for g in g1 g2 g3; do
  sed -n "/- name: Tests (heavy shard $g /,/RESULT-LINE MISMATCH/p" "$doctor"
done | grep -o -- '--test [A-Za-z0-9_-]*' | sed 's/^--test //' | sort | uniq -d)
if [ -n "$dlisted" ]; then
  note "a target listed in two groups breaks the partition control ($dlisted)"
else
  failed "a duplicated --test target was not detected by the partition control"
fi

# (DOCS-04, nov29audit 2026-11-30) The TREE-SIDE enumeration: bc11
# made the heavy commands on EVERY platform run ONLY their listed
# targets (bc11 later retired the macOS whole-battery leg), so a NEW
# tests/<name>.rs binary that no group lists would run on NO platform
# ALONE — silently, with every pin green (the audit's finding; the
# pre-DOCS-04 partition control was one-way: adding-without-updating
# failed, omitting passed). The enumeration closes the other
# direction on every OS — it is the SOLE guard post-bc11: every
# tree target listed in exactly one group, and every listed target
# present in the tree. Cargo-free (the ls glob names exactly the
# integration binaries; tests/common/ is a directory the glob skips).
tree_targets=$(ls crates/engine-slice/tests/*.rs 2>/dev/null | sed 's|.*/||; s|\.rs$||' | sort)
if [ -n "$tree_targets" ]; then
  tree_count=$(printf '%s\n' "$tree_targets" | grep -c .)
  listed_sorted=$(printf '%s\n' "$listed" | sort -u)
  unlisted_tree=$(comm -23 <(printf '%s\n' "$tree_targets") <(printf '%s\n' "$listed_sorted"))
  absent_tree=$(comm -13 <(printf '%s\n' "$tree_targets") <(printf '%s\n' "$listed_sorted"))
  [ -z "$unlisted_tree" ] && note "every tree test target is listed in a heavy group ($tree_count enumerated)" || failed "tree target(s) NO heavy group lists (would run on NO platform): $unlisted_tree"
  [ -z "$absent_tree" ] && note "every listed heavy target exists in the tree" || failed "listed target(s) absent from the tree: $absent_tree"
  [ "$tree_count" -eq "$n" ] && note "the tree enumeration matches the groups' census ($tree_count)" || failed "tree enumeration counts $tree_count but the groups list $n"
else
  failed "the tree-side enumeration found no engine-slice test targets (run from the repo root)"
fi
# Negative control BOTH ways: a doctored workflow DROPPING one g3
# target leaves it tree-side unlisted (the omission the old control
# could not see)...
sed "s/ --test playable_world//" "$wf" > "$doctor"
dlisted2=$(for g in g1 g2 g3; do
  sed -n "/- name: Tests (heavy shard $g /,/RESULT-LINE MISMATCH/p" "$doctor"
done | grep -o -- '--test [A-Za-z0-9_-]*' | sed 's/^--test //' | sort -u)
dunlisted=$(comm -23 <(printf '%s\n' "$tree_targets") <(printf '%s\n' "$dlisted2"))
if [ -n "$dunlisted" ]; then
  note "a dropped --test entry leaves its tree target unlisted (the omission control bites: $dunlisted)"
else
  failed "a dropped --test target was not caught by the tree-side enumeration"
fi
# ...and a doctored workflow ADDING a phantom target names a file the
# tree does not carry.
sed "s/ --test s6_soak/ --test s6_soak --test phantom_never_landed/" "$wf" > "$doctor"
dlisted3=$(for g in g1 g2 g3; do
  sed -n "/- name: Tests (heavy shard $g /,/RESULT-LINE MISMATCH/p" "$doctor"
done | grep -o -- '--test [A-Za-z0-9_-]*' | sed 's/^--test //' | sort -u)
dabsent=$(comm -13 <(printf '%s\n' "$tree_targets") <(printf '%s\n' "$dlisted3"))
if [ -n "$dabsent" ]; then
  note "a phantom --test target is absent from the tree (the phantom control bites: $dabsent)"
else
  failed "a phantom --test target was not caught by the tree-side enumeration"
fi

# (depelim E-0, 2026-12-06 — the dependency-elimination campaign's
# census gate; owner brief OWNER-BRIEF-2026-12-05-DEPELIM.md §4) The
# DEPENDENCY-CENSUS census: the campaign eliminates the five registry
# dependencies (ash, rusqlite, sha2, bytemuck, font8x8), and every
# landing moves a dependency count the new gate pins — the same
# forced-touchpoint discipline as the test-count gates above. Three
# case classes, cargo-free (the gate script itself runs cargo tree in
# its own CI step; this fixture pins its STRUCTURE and its extraction
# rule so neither can drift silently):
#   - workflow agreement: the engine-ci.yml step exists, runs the
#     script verbatim, and is Linux-only (cargo tree resolves for the
#     HOST target — target-gated deps differ per host, so the pins
#     describe exactly the x86_64-linux resolution the Linux leg
#     runs);
#   - script structure: the four commands of record appear verbatim
#     in scripts/dep-census.sh, each expectation variable is defined
#     exactly once and enforced by its gate (the T01 duplicate-
#     literal class), the member exclusion derives from cargo
#     metadata (never hardcoded), and the tree-shape pins carry the
#     shape-chain arithmetic (presentation − local = the presentation
#     tree, default − presentation = the sqlite tree, default+
#     build-deps − default = the build tree — a pin that moves
#     without its siblings reconciling fails here, exactly as a
#     shard pin moving without the sum control);
#   - extraction-rule semantics on synthetic input: the name-only
#     projection, the member exclusion, the (*)-marker dedup, and the
#     Cargo.lock [[package]] name parse replicated VERBATIM from
#     dep-census.sh against synthetic fixtures, with a zero-parse
#     failing a nonzero expectation (an empty tree can never pass a
#     populated gate).
# Negative controls: a doctored script with ONE pin moved by one
# breaks the delta arithmetic (derived from the live values — a
# silent sed no-op is itself detected, the AUD-CI-01 lesson); a
# doctored gate comparing a literal where the variable belongs (the
# 74/64/72 class) breaks the variable-enforcement census.
echo "dependency census (depelim E-4):"
depscript=scripts/dep-census.sh
if [ -f "$depscript" ]; then
  note "the census script is present"
else
  failed "scripts/dep-census.sh is missing (the census gate cannot run)"
fi
# Workflow agreement: exactly one invocation, verbatim, Linux-only.
n=$(grep -cF 'bash scripts/dep-census.sh' "$wf" || true)
[ "$n" -eq 1 ] && note "engine-ci.yml runs the census script exactly once (verbatim)" || failed "expected exactly 1 'bash scripts/dep-census.sh' in engine-ci.yml, found $n"
cblk=$(sed -n '/- name: Dependency census (depelim E-2/,/run: bash scripts\/dep-census.sh/p' "$wf")
if [ -n "$cblk" ]; then
  note "the dependency-census step found"
else
  failed "the dependency-census step not found"
  cblk=""
fi
if [ -n "$cblk" ] && printf '%s\n' "$cblk" | grep -qF "if: runner.os == 'Linux'"; then
  note "the census step is Linux-only (host-target resolution: the pins describe the x86_64-linux graph)"
else
  failed "the census step lost its Linux-only gating (a Windows leg would compare a different host graph)"
fi
if [ -n "$cblk" ] && printf '%s\n' "$cblk" | grep -qF 'run: bash scripts/dep-census.sh'; then
  note "the census step's command derives from the script (one-liner, no inline literals)"
else
  failed "the census step's run command shape changed"
fi
# Script structure: the four commands of record, verbatim.
for cmd in \
  'run_tree default -p engine-slice -e normal --prefix none' \
  'run_tree presentation -p engine-slice -e normal --prefix none --no-default-features --features presentation' \
  'run_tree local -p engine-slice -e normal --prefix none --no-default-features' \
  'run_tree builddeps -p engine-slice -e normal,build --prefix none'; do
  if grep -qF "$cmd" "$depscript"; then
    note "command of record present verbatim: $cmd"
  else
    failed "command of record drifted: $cmd"
  fi
done
# Each expectation variable: defined exactly ONCE, echoed from the
# variable, and enforced by its gate (the one-authoritative-set rule
# + the T01 duplicate-literal class).
for v in default presentation local builddeps lock; do
  n=$(grep -c "expected_$v=" "$depscript" || true)
  [ "$n" -eq 1 ] && note "expected_$v defined exactly once" || failed "expected $v pin defined exactly once, found $n"
done
if grep -qF 'note "default (sqlite + presentation): $default_count external crates (expected $expected_default)"' "$depscript"; then
  note "the default echo derives from the centralized variables"
else
  failed "the default echo no longer derives from the centralized variables"
fi
if grep -qF '[ "$default_count" -eq "$expected_default" ]' "$depscript"; then
  note "the default gate enforces the centralized variable"
else
  failed "the default gate no longer enforces \$expected_default"
fi
if grep -qF 'failed "default $default_count != $expected_default"' "$depscript"; then
  note "the default mismatch message derives from the same variables (no second literal set)"
else
  failed "the default mismatch message carries literals apart from the enforced variables"
fi
if grep -qF 'cargo metadata --no-deps --format-version 1' "$depscript"; then
  note "the member exclusion derives from cargo metadata (never hardcoded)"
else
  failed "the member exclusion no longer derives from cargo metadata"
fi
# The shape-chain arithmetic (the sum-control analog): the live pins
# extracted from the script, the deltas checked against the campaign's
# measured decomposition — presentation − local = the presentation
# tree (ash, libc, libloading, sdl3, sdl3-sys, bitflags),
# default − presentation = the sqlite tree, builddeps − default = the
# build tree (naga + tooling), lock ≥ builddeps (the lock carries
# every target's resolution). A landing moves its pins AND these
# deltas together, from measured actuals, or this control fails.
# (depelim E-1, 2026-12-06 — the campaign's first elimination)
# font8x8 left the presentation tree (embedded as a generated const
# in engine-renderer): the delta moved 7 -> 6, MEASURED 21 − 15 at
# the E-1 lane tree (font8x8 was never in the headless graph, so
# local-only and the sqlite/build deltas are unmoved).
# (depelim E-3, 2026-12-06, the sha2 elimination lane) cfg-if
# leaves the local-only tree with sha2's cpufeatures (the only
# local-only path to it) while the presentation tree retains it
# through the renderer's ash -> libloading chain, so cfg-if
# becomes presentation-only — MEASURED at the lane tree with the
# census script's own extraction (the presentation-only set there:
# ash, bitflags, cfg-if, font8x8, libc, libloading, sdl3,
# sdl3-sys); the sqlite delta (8) and the build delta (32) are
# UNMOVED (the departing family members sat inside both sides of
# each).
# Composed at the folded tree (e-1 + e-3) the two moves cancel in
# COUNT and differ in MEMBERSHIP: the delta is 7 again — 13 − 6
# MEASURED — but the set is ash, bitflags, cfg-if, libc,
# libloading, sdl3, sdl3-sys (font8x8 out via e-1, cfg-if in via
# e-3); the sqlite delta (8) and the build delta (32) are unmoved
# at every tree.
# (depelim E-2, 2026-12-06, the bytemuck elimination lane) bytemuck
# leaves every NORMAL-tree shape with its whole six-entry chain
# (bytemuck, bytemuck_derive, proc-macro2, quote, syn,
# unicode-ident), all six present in BOTH the presentation and the
# local-only trees — so the presentation delta stays 7 with its
# e-1 + e-3 composed membership UNCHANGED (7 − 0 MEASURED at the
# folded tree; the sqlite delta stays 8 the same way). The BUILD
# delta moves 32 -> 36: the four proc-macro crates survive the
# elimination through naga's build tree (the §A.5 law), so they
# leave the default shape (both-sides members) while remaining in
# the build-inclusive shape — they cross from outside the delta to
# inside it (36 = 32 + the four; 51 − 15 MEASURED at the folded
# tree, origin/main 384af46 + this lane).
# (depelim E-4, 2026-12-07, the rusqlite elimination lane, ruling
# DE-2 Shape B) the vendored SQLite 3.54.1 amalgamation + the
# zero-dependency compat FFI replace the rusqlite registry tree:
# the default tree loses all eight SQLite-family externals, so
# default − presentation moves 8 -> 0 (the SQLite provider adds NO
# registry crates; 7 − 7 MEASURED). The build-inclusive shape
# loses six of the eight — hashbrown and foldhash remain through
# the renderer's build tree — so builddeps − default moves
# 36 -> 38 (45 − 7 MEASURED), the two survivors widening the delta.
# The lock moves 70 -> 55 (the eight plus the wasm-side family).
# Local-only and the presentation-only tree are untouched.
census_default=$(sed -n 's/^expected_default=\([0-9][0-9]*\)$/\1/p' "$depscript" | head -1)
census_presentation=$(sed -n 's/^expected_presentation=\([0-9][0-9]*\)$/\1/p' "$depscript" | head -1)
census_local=$(sed -n 's/^expected_local=\([0-9][0-9]*\)$/\1/p' "$depscript" | head -1)
census_builddeps=$(sed -n 's/^expected_builddeps=\([0-9][0-9]*\)$/\1/p' "$depscript" | head -1)
census_lock=$(sed -n 's/^expected_lock=\([0-9][0-9]*\)$/\1/p' "$depscript" | head -1)
if [ -n "$census_default" ] && [ -n "$census_presentation" ] && [ -n "$census_local" ] && [ -n "$census_builddeps" ] && [ -n "$census_lock" ]; then
  note "census pins: default $census_default / presentation $census_presentation / local $census_local / builddeps $census_builddeps / lock $census_lock"
  census_delta_pres=$((census_presentation - census_local))
  census_delta_sqlite=$((census_default - census_presentation))
  census_delta_build=$((census_builddeps - census_default))
  # (E-5 final removal, 2026-12-13) ash + libloading + cfg-if left the
  # presentation normal tree (measured 4/4): the presentation delta is
  # libc, sdl3, sdl3-sys, bitflags.
  [ "$census_delta_pres" -eq 4 ] && note "presentation − local = $census_delta_pres (the presentation tree: libc, sdl3, sdl3-sys, bitflags — the e-1 + e-3 composed membership post-ash-removal, see the reconciliation note above)" || failed "presentation − local = $census_delta_pres (want 4 — the presentation-tree decomposition moved without reconciliation)"
  [ "$census_delta_sqlite" -eq 0 ] && note "default − presentation = $census_delta_sqlite (the vendored SQLite provider adds no registry crates — the depelim E-4 named zero)" || failed "default − presentation = $census_delta_sqlite (want 0 — the sqlite-tree decomposition moved without reconciliation)"
  # (E-5 final removal, 2026-12-13) cfg-if SURVIVES the build tree via
  # half->naga while leaving the default tree (measured 43/4): the
  # build-deps delta gains cfg-if — 39.
  # (e6-4 lease, 2026-12-17) naga retired from the build graph: the delta 39 -> 8
# (the build tree now the small engine-wgslc/std-only graph — the four
# naga-reached proc-macro crates + cfg-if left WITH naga; see dep-census.sh).
[ "$census_delta_build" -eq 8 ] && note "builddeps − default = $census_delta_build (the std-only build graph post-naga-retirement, see the reconciliation note above)" || failed "builddeps − default = $census_delta_build (want 8 — the build-tree decomposition moved without reconciliation)"
  [ "$census_lock" -ge "$census_builddeps" ] && note "lock ($census_lock) carries every target's resolution (≥ builddeps $census_builddeps)" || failed "lock ($census_lock) < builddeps ($census_builddeps) — the lock is a superset of any host graph by construction"
else
  failed "census pin literals incomplete (default='$census_default' presentation='$census_presentation' local='$census_local' builddeps='$census_builddeps' lock='$census_lock')"
fi
# Extraction-rule semantics, VERBATIM from dep-census.sh (the parse
# expressions the gate runs, exercised cargo-free on synthetic
# fixtures — the same law parse_counts follows for the workflow's
# awk).
dep_project() { # $1 = tree output -> name-only projection (verbatim: awk '{print $1}')
  awk '{print $1}' "$1"
}
dep_count_externals() { # $1 = projection, $2 = members file (verbatim: grep -vxF -f | sort -u | grep -c .)
  grep -vxF -f "$2" "$1" | sort -u | grep -c .
}
dep_lock_names() { # $1 = Cargo.lock-shaped input (verbatim: the [[package]] name parse)
  awk '
    /^\[\[package\]\]$/ { want = 1; next }
    want == 1 && /^name = / { print; want = 0; next }
    want == 1 { want = 0 }
  ' "$1" | sed 's/^name = "//; s/"$//'
}
cat > "$tmp/dep-members.txt" <<'EOF'
engine-slice
engine-core
EOF
cat > "$tmp/dep-tree.txt" <<'EOF'
engine-slice v0.1.0 (/repo/crates/engine-slice)
engine-core v0.1.0 (/repo/crates/engine-core)
bytemuck v1.25.2
bytemuck_derive v1.12.1 (proc-macro)
proc-macro2 v1.0.107
proc-macro2 v1.0.107 (*)
sha2 v0.10.9
libc v0.2.175
EOF
dep_project "$tmp/dep-tree.txt" > "$tmp/dep-proj.txt"
dep_count=$(dep_count_externals "$tmp/dep-proj.txt" "$tmp/dep-members.txt")
if [ "$dep_count" -eq 5 ]; then
  note "a synthetic tree parses to 5 externals (members excluded, (*) and repeats deduped)"
else
  failed "synthetic tree parsed to $dep_count externals (want 5 — members/dedup rule drifted)"
fi
if [ "$dep_count" -eq 6 ]; then
  failed "a wrong expectation passed the census count compare"
else
  note "a wrong expectation fails the census count compare ($dep_count != 6)"
fi
: > "$tmp/dep-empty.txt"
dep_project "$tmp/dep-empty.txt" > "$tmp/dep-empty-proj.txt"
empty_count=$(dep_count_externals "$tmp/dep-empty-proj.txt" "$tmp/dep-members.txt")
if [ "$empty_count" -eq 0 ]; then
  # (depelim E-2) local-only is now the measured NAMED ZERO (the
  # headless shape carries no registry crates), so the zero-parse
  # control proves itself against a pin that MUST be nonzero
  # (default), and the named zero gets its own guard: every OTHER
  # pin at zero is a vacuous lie, and the census script's run_tree
  # root-line check is what keeps the zero a measurement (an
  # empty-output artifact exits before any compare).
  [ "$empty_count" -eq "$census_default" ] && failed "an empty parse passed a nonzero pin" || note "the zero parse fails a nonzero pin ($census_default)"
  [ "$census_local" -eq 0 ] && note "local-only is the depelim E-2 named ZERO (measured: the headless shape carries no registry crates)" || note "local-only carries $census_local registry crates"
  for v in "$census_default" "$census_presentation" "$census_builddeps" "$census_lock"; do
    [ "$v" -eq 0 ] && failed "a populated shape pinned at zero (a vacuous zero pin — parse drift, never a measurement)"
  done
  note "every populated shape's pin is nonzero (the named zero is local-only alone)"
else
  failed "an empty tree parsed to $empty_count (want 0)"
fi
cat > "$tmp/dep-lock.txt" <<'EOF'
# This file is automatically @generated by Cargo.
version = 4

[[package]]
name = "arrayvec"
version = "0.7.8"

[[package]]
name = "engine-core"
version = "0.1.0"

[[package]]
name = "sha2"
version = "0.10.9"

[metadata]
name = "not-a-package-field"
EOF
dep_lock_count=$(dep_count_externals <(dep_lock_names "$tmp/dep-lock.txt") "$tmp/dep-members.txt")
if [ "$dep_lock_count" -eq 2 ]; then
  note "a synthetic lock parses to 2 externals (members excluded, non-package name fields ignored)"
else
  failed "synthetic lock parsed to $dep_lock_count externals (want 2 — the [[package]] name rule drifted)"
fi
# Negative controls (the censuses above must actually bite). The
# delta control DERIVES its values from the doctored script's live
# pins (the AUD-CI-01 rule: a frozen literal two re-pins stale could
# pass both a real and a no-op doctoring while reporting a bite).
census_deltas_bite() { # $1 = doctored script; 0 iff exactly the default pin moved by one
  ddef=$(sed -n 's/^expected_default=\([0-9][0-9]*\)$/\1/p' "$1" | head -1)
  dpres=$(sed -n 's/^expected_presentation=\([0-9][0-9]*\)$/\1/p' "$1" | head -1)
  if [ -z "$ddef" ] || [ -z "$dpres" ]; then
    printf '  (census delta control: broken fixture - a pin literal is missing)\n' >&2
    return 1
  fi
  dd=$((ddef - dpres))
  if [ "$dd" -eq "$census_delta_sqlite" ]; then
    printf '  (census delta control: the doctoring was a no-op - default - presentation is still %s)\n' "$dd" >&2
    return 1
  fi
  if [ "$dd" -ne $((census_delta_sqlite + 1)) ]; then
    printf '  (census delta control: broken fixture - the delta moved %s -> %s, want exactly +1)\n' "$census_delta_sqlite" "$dd" >&2
    return 1
  fi
  return 0
}
doctor="$tmp/dep-census-doctored.sh"
sed "s/^expected_default=$census_default\$/expected_default=$((census_default + 1))/" "$depscript" > "$doctor"
if census_deltas_bite "$doctor"; then
  note "a moved census pin breaks the delta arithmetic (default - presentation $census_delta_sqlite -> $((census_delta_sqlite + 1)), off the decomposition the positive control verified)"
else
  failed "the census delta negative control did not bite on a real pin move"
fi
sed "s/^        expected_default=$census_default\$/        expected_default=$((census_default + 1))/" "$depscript" > "$doctor"
if census_deltas_bite "$doctor"; then
  failed "a NO-OP census doctoring passed the delta negative control (the cannot-bite detection is itself vacuous)"
else
  note "a no-op census doctoring is caught (a silent sed match failure cannot masquerade as a biting control)"
fi
sed "s/\[ \"\$default_count\" -eq \"\$expected_default\" \]/[ \"\$default_count\" -eq $census_default ]/" "$depscript" > "$doctor"
n=$(grep -cF '[ "$default_count" -eq "$expected_default" ]' "$doctor" || true)
if [ "$n" -eq 0 ]; then
  note "a literal substituted for the enforced variable breaks the variable-enforcement census (the 74/64/72 class)"
else
  failed "a literal-for-variable doctoring was not caught (the gate still enforces the variable)"
fi

# (nov29audit DOCS-09 + the DOCS-16 remainder, 2026-11-30 — the
# evening owner directive §2/§3, which IS the "owner confirm first"
# the DOCS-09 finding required) The CONCURRENCY + macOS-fmt census,
# the structure-class shape pins with teeth: the top-level
# concurrency group must be EVENT-DISCRIMINATED (github.workflow +
# github.ref + github.event_name — a workflow_dispatch run's group
# is DISTINCT from any push/PR run's, so a push can never cancel a
# manual verification run) and cancel-in-progress must discriminate
# workflow_dispatch (the directive's non-negotiable carve-out:
# manual verification runs never cancel each other); and the
# macos-arm64 job must carry NO fmt step (rustfmt output is
# platform-deterministic for the same source; the build-and-test
# Linux leg gates it). The negative controls below doctor the
# workflow three ways — the carve-out dropped (cancel
# unconditional), the event name missing from the group, an fmt
# step re-added to macos-arm64 — and each must break its census
# (the DOCS-17 anchor-precedent teeth discipline).
echo "concurrency + macOS fmt (DOCS-09 + DOCS-16 remainder):"
concurrency_census() { # $1 = workflow file; 0 iff the DOCS-09 shape holds
  [ "$(grep -c '^concurrency:' "$1" 2>/dev/null || true)" -eq 1 ] || return 1
  grep -qF 'group: ${{ github.workflow }}-${{ github.ref }}-${{ github.event_name }}' "$1" || return 1
  grep -qF "cancel-in-progress: \${{ github.event_name != 'workflow_dispatch' }}" "$1" || return 1
  return 0
}
macos_fmt_census() { # $1 = workflow file; 0 iff the macos-arm64 job carries no fmt step
  blk=$(sed -n '/^  macos-arm64:/,/^  heavy-shard:$/p' "$1")
  printf '%s\n' "$blk" | grep -q 'runs-on: macos-15' || return 1
  n=$(printf '%s\n' "$blk" | grep -c 'cargo fmt' || true)
  m=$(printf '%s\n' "$blk" | grep -c 'name: Format check' || true)
  [ "$n" -eq 0 ] && [ "$m" -eq 0 ] || return 1
  return 0
}
if concurrency_census "$wf"; then
  note "the concurrency group is event-discriminated and cancel-in-progress spares workflow_dispatch"
else
  failed "the top-level concurrency block is missing or not event-discriminated (the DOCS-09 shape)"
fi
if macos_fmt_census "$wf"; then
  note "the macos-arm64 job carries no fmt step (the Linux leg gates fmt)"
else
  failed "the macos-arm64 job still carries an fmt step (the DOCS-16 remainder not landed)"
fi
# Negative controls (the censuses must bite): the carve-out dropped
# so cancel is unconditional — a dispatch run could be cancelled.
sed 's|^  cancel-in-progress: .*|  cancel-in-progress: true|' "$wf" > "$doctor"
if concurrency_census "$doctor"; then
  failed "an unconditional cancel-in-progress passed the census (the dispatch carve-out cannot bite)"
else
  note "dropping the dispatch carve-out (cancel unconditional) breaks the census"
fi
# The event name missing from the group — a push run would share a
# dispatch run's group and could cancel it.
sed 's|^  group: .*|  group: ${{ github.workflow }}-${{ github.ref }}|' "$wf" > "$doctor"
if concurrency_census "$doctor"; then
  failed "a group without the event name passed the census (a push could cancel a dispatch run)"
else
  note "the event name missing from the group breaks the census"
fi
# An fmt step re-added to the macos-arm64 job (inserted before the
# SECOND Clippy name line — build-and-test's is the first) — the
# dropped redundancy returning.
awk 'BEGIN{n=0}
/^      - name: Clippy \(deny warnings\)$/ {n++; if (n==2) {print "      - name: Format check"; print "        run: cargo fmt --all -- --check"}}
{print}' "$wf" > "$doctor"
if macos_fmt_census "$doctor"; then
  failed "a re-added macos fmt step passed the census (the drop cannot bite)"
else
  note "an fmt step re-added to macos-arm64 breaks the census"
fi

echo "vendored SQLite path filters:"
sqlite_filters() {
  awk '
    /^  [[:alnum:]_]+:/ { event=$1; paths=0 }
    /^    paths:/ { paths=1 }
    /^    [[:alnum:]_]+:/ && $1 != "paths:" { paths=0 }
    paths && $1 == "-" && $2 == "\"vendored/sqlite/**\"" { hits[event]++ }
    END { exit !(hits["push:"] == 1 && hits["pull_request:"] == 1) }
  ' "$1"
}
if sqlite_filters "$wf"; then
  note "SQLite source changes trigger both push and pull_request"
else
  failed "the vendored SQLite path must be in both event path filters"
fi
for event in push pull_request; do
  awk -v event="$event:" '
    /^  [[:alnum:]_]+:/ { current=$1 }
    current == event && $2 == "\"vendored/sqlite/**\"" { next }
    { print }
  ' "$wf" > "$tmp/sqlite-filter.yml"
  if sqlite_filters "$tmp/sqlite-filter.yml"; then
    failed "dropping the vendored SQLite path from $event passed"
  else
    note "dropping the vendored SQLite path from $event fails"
  fi
done

if [ "$failures" -ne 0 ]; then
  printf 'ci-count-gate-selftest: %d FAILURE(S)\n' "$failures"
  exit 1
fi
printf 'ci-count-gate-selftest: all cases green\n'
