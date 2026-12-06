#!/usr/bin/env bash
# dep-census.sh — the dependency-elimination campaign's census gate
# (depelim E-0, 2026-12-06; owner brief OWNER-BRIEF-2026-12-05-DEPELIM.md §4).
#
# Runs the campaign's four `cargo tree` shapes of record plus the
# Cargo.lock unique-externals census, extracts the unique EXTERNAL
# crates from each, and pins each count as a CI expectation variable
# — the same forced-touchpoint discipline as the workflow's test-count
# gates: a dependency that enters or leaves any shape of the engine
# moves a measured count and FAILS this gate until a lane re-pins it
# from a measured actual with its rationale (a pin never moves
# silently; the register's declared pen order governs who moves it).
#
# The five measurements (brief §2, the commands of record — the
# engine-slice composition is the product surface; every crate any
# lane of this campaign touches resolves through it):
#
#   1. default (sqlite + presentation):
#      cargo tree -p engine-slice -e normal --prefix none
#   2. presentation, no sqlite:
#      cargo tree -p engine-slice -e normal --prefix none \
#        --no-default-features --features presentation
#   3. local-only (the headless local-only product shape):
#      cargo tree -p engine-slice -e normal --prefix none \
#        --no-default-features
#   4. default incl. build-deps (the naga shader-compiler shape):
#      cargo tree -p engine-slice -e normal,build --prefix none
#   5. Cargo.lock unique externals (every platform's resolution —
#      the lock is the registry footprint of record).
#
# The extraction rule (DETERMINISTIC, documented — the count is a
# function of the tree alone, never of the environment):
#   - tree shapes: `--prefix none` emits one package per line as
#     `name vERSION [extras]`; the first whitespace-delimited token
#     of every line is the crate NAME (the version, the `(*)` dedup
#     marker, and the workspace members' absolute paths never leak
#     into the projection). Workspace members are excluded by
#     EXACT-LINE match against the cargo-metadata member list —
#     derived at run time, never hardcoded, so a seventh workspace
#     crate excludes itself. `sort -u` over the name-only projection
#     is the uniqueness set; the count is its line count.
#   - lock shape: every `name = "..."` field immediately following a
#     `[[package]]` header (Cargo.lock v4 always writes name first),
#     the same member exclusion and `sort -u`.
#
# The expectation pins below are the MEASURED actuals at the base of
# record `bb80fe0` (2026-12-06, this lane's own measurement with the
# commands above — never inherited from the brief's table). The
# brief's §2 numbers 31/23/15/63/81 are the WINDOWS-host resolution,
# RECONCILED exact by this lane: x86_64-pc-windows-msvc and -gnu both
# resolve 31/23/15/63 (windows-link is the one target-gated external
# the Windows graphs add; the owner's rig is Windows), while these
# pins are the LINUX resolution this gate's CI leg runs (30/22/15/62).
# local-only (15) and the lock census (81) are platform-independent
# and match on both hosts. The full reconciliation record — the
# alternative extraction rules probed and ruled out, plus the one
# further platform variance (aarch64-apple-darwin local-only 16, via
# sha2's cpufeatures pulling libc there) — lives in
# docs/depelim-baseline.md §A. Every future pin move cites its
# measured actual + the landing that caused it.
#
# Platform scope: `cargo tree` resolves for the HOST target, and
# target-specific dependencies (unix/windows/arm gates) resolve
# differently per host — so the CI step runs this gate on the Linux
# leg only (x86_64-unknown-linux-gnu, the resolution the pins
# measure); a Windows or macOS leg would compare a different graph
# against these pins by construction. The lock census is
# platform-independent (the lock carries every target's crates).
#
# Failure shape: a mismatch prints
#   `CENSUS MISMATCH: <shape> <measured> != <expected>`
# per divergent shape and exits 1 (all five are checked — one report,
# not a first-mismatch abort); a cargo failure aborts with its own
# message BEFORE any count is taken (an unresolvable tree must never
# parse as a zero count that could pass a zero-expectation gate).
#
# bash + awk + grep + sort + cargo (tree/metadata) only; no bash-4
# constructs (the macOS bash 3.2 discipline). Needs a populated
# Cargo.lock (present in the tree) and, on a cold cache, registry
# index access — the same requirement every cargo command has.

set -u
cd "$(dirname "$0")/.."

failures=0
note()  { printf '  %s\n' "$1"; }
failed() { printf 'CENSUS MISMATCH: %s\n' "$1"; failures=$((failures + 1)); }

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# The workspace-member exclusion set — derived, never hardcoded
# (the same enumeration ci-docs-gate.sh uses for the README crate
# inventory; a new workspace crate joins the exclusion automatically).
cargo metadata --no-deps --format-version 1 \
  | grep -oE '"workspace_members":\[[^]]*\]' \
  | grep -oE '[A-Za-z0-9_-]+#[0-9][0-9.]*' | sed 's/#.*//' | sort -u \
  > "$tmp/members.txt"
if [ ! -s "$tmp/members.txt" ]; then
  echo "dep-census: cargo metadata produced no workspace members (parse drift?)"
  exit 1
fi

# count_externals <projection-file>: unique external crate names.
# grep -c . returns 1 (with output "0") on an empty projection — the
# count is still taken, and a zero against a nonzero pin fails below
# (an empty tree can never pass a populated expectation).
count_externals() { # $1 = file, one crate name per line
  grep -vxF -f "$tmp/members.txt" "$1" | sort -u | grep -c .
}

# The four tree shapes of record, captured raw so a cargo failure is
# ITS OWN failure (never a silently-empty projection).
run_tree() { # $1 = tag, $2... = cargo tree arguments (the verbatim commands of record)
  tag=$1; shift
  if ! cargo tree "$@" > "$tmp/tree-$tag.txt" 2> "$tmp/tree-$tag.err"; then
    echo "dep-census: cargo tree failed for the $tag shape:"
    cat "$tmp/tree-$tag.err"
    exit 1
  fi
  awk '{print $1}' "$tmp/tree-$tag.txt" > "$tmp/proj-$tag.txt"
  count_externals "$tmp/proj-$tag.txt"
}

default_count=$(run_tree default -p engine-slice -e normal --prefix none)
presentation_count=$(run_tree presentation -p engine-slice -e normal --prefix none --no-default-features --features presentation)
local_count=$(run_tree local -p engine-slice -e normal --prefix none --no-default-features)
builddeps_count=$(run_tree builddeps -p engine-slice -e normal,build --prefix none)

# The Cargo.lock unique-externals census (platform-independent).
awk '
  /^\[\[package\]\]$/ { want = 1; next }
  want == 1 && /^name = / { print; want = 0; next }
  want == 1 { want = 0 }
' Cargo.lock | sed 's/^name = "//; s/"$//' > "$tmp/lock-names.txt"
lock_count=$(count_externals "$tmp/lock-names.txt")

# The expectation pins — ONE definition per shape, read by both the
# echo and the gate below (the T01 duplicate-literal drift class: a
# literal in the message that is not the enforced variable is how
# 74/64/72 happened). Moves only from measured actuals, with the
# landing cited; the current values were measured at bb80fe0 by this
# lane (see the header's divergence note).
# (depelim E-3, 2026-12-06, the sha2 elimination lane) engine-persist
# retired its `sha2` registry dependency (reusing engine-core's own
# sha256): the local-only tree loses all nine family members (sha2,
# digest, block-buffer, crypto-common, const-oid, hybrid-array,
# typenum, cpufeatures, cfg-if) 15 -> 6; the default / presentation /
# builddeps shapes and the lock lose eight of the nine (cfg-if
# remains — the renderer's ash -> libloading chain keeps it):
# 30 -> 22 / 22 -> 14 / 62 -> 54 / 81 -> 73 — MEASURED at the lane
# tree with this script's own commands (the pre-move run raised all
# five mismatches, exit 1; the post-move runs are green). The
# bb80fe0 aarch64-apple-darwin local-only 16 variance (sha2's
# cpufeatures pulling libc there) is RETIRED with cpufeatures.
expected_default=22
expected_presentation=14
expected_local=6
expected_builddeps=54
expected_lock=73

echo "dependency census (depelim E-0):"
note "default (sqlite + presentation): $default_count external crates (expected $expected_default)"
note "presentation, no sqlite: $presentation_count external crates (expected $expected_presentation)"
note "local-only: $local_count external crates (expected $expected_local)"
note "default incl. build-deps: $builddeps_count external crates (expected $expected_builddeps)"
note "Cargo.lock unique externals: $lock_count (expected $expected_lock)"

[ "$default_count" -eq "$expected_default" ] \
  || failed "default $default_count != $expected_default"
[ "$presentation_count" -eq "$expected_presentation" ] \
  || failed "presentation, no sqlite $presentation_count != $expected_presentation"
[ "$local_count" -eq "$expected_local" ] \
  || failed "local-only $local_count != $expected_local"
[ "$builddeps_count" -eq "$expected_builddeps" ] \
  || failed "default incl. build-deps $builddeps_count != $expected_builddeps"
[ "$lock_count" -eq "$expected_lock" ] \
  || failed "Cargo.lock unique externals $lock_count != $expected_lock"

if [ "$failures" -ne 0 ]; then
  printf 'dep-census: %d MISMATCH(ES)\n' "$failures"
  exit 1
fi
printf 'dep-census: all five counts green\n'
