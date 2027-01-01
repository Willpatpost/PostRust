#!/usr/bin/env bash
# register-drift-check.sh — the register-vs-tree drift check (Tier 1,
# the DRIFT-CHECK proposal ratified by the owner's 2026-12-19 brief
# item 6; the enforcement lane's landing, RED-first per the D2-F-24
# precedent: proposal → owner ratification → this staged lane).
#
# WHAT THIS ANSWERS (the M01 evidence): while every code gate stayed
# green, the control plane's current-truth claims drifted from the
# tree across four surfaces at once (the census figures, the crate
# graph's classification, the worst-seek span, the TRS labels). In
# every case a producing command exists and is cheap; what did not
# exist was the comparison. This check is that comparison, per-site:
# a marked claim is verified against the measurement that produces
# it, on every PR that touches code, manifests, the lockfile,
# scripts, or the marked docs (the docs gate's own trigger surface —
# this script is appended to ci-docs-gate.sh, so it rides a step
# that already runs on every qualifying PR; the workflow's
# pull_request paths carry the coverage, and the docs gate's check 3
# enforces that path set stays classified).
#
# THE MARKER GRAMMAR (the proposal's convention, made precise):
#   <!-- drift-check: KIND -->
# A marker is INLINE when other text shares its line — then the
# claim is the text AFTER the marker on that same line. A marker is
# ALONE on its line when nothing but whitespace shares it — then the
# claim is the block that follows (a fenced ```text graph, or a
# Markdown table). Only CURRENT-truth claims are marked; dated
# historical records (figures pinned to a tree SHA in the same
# sentence) are never marked — that is the dated-history law, not a
# blind spot. Branch-side candidate figures are excluded the same
# way (dated to their candidate heads).
#
# KINDS (Tier 1 — metadata-derived, verified HERE, no build):
#   census            the claim line's first five-figure token
#                     (d/p/l/b/lock) after the marker must equal the
#                     five counts scripts/dep-census.sh measures at
#                     THIS tree.
#   crate-graph       the marked ```text block in the root README:
#                     one line per workspace member, the member's
#                     DIRECT REGISTRY dependencies classified
#                     production/build/dev against the member
#                     manifest's [dependencies] /
#                     [build-dependencies] / [dev-dependencies]
#                     sections (target-gated sections count as
#                     normal). Workspace path edges are deliberately
#                     NOT checked here (they are prose in the graph;
#                     the docs gate's crate inventory already covers
#                     crate existence) — the drift class this owns
#                     is the REGISTRY classification (the retired
#                     `ash` and `naga`, the unix-gated
#                     `sdl3-sys`).
#   crate-table       the marked Markdown table in the engineering
#                     index: the "direct normal registry
#                     dependencies" column must equal the derived
#                     per-member normal registry set.
#   worst-seek-below / worst-seek-in-window
#                     Tier 2 (measured, needs the built product):
#                     HERE only the grammar is checked (the claim
#                     line carries an integer after the marker); the
#                     VALUE comparison lives in the replay battery's
#     witness (engine-slice src/replay_checkpoint.rs,
#     the_worst_seek_windows_match_the_marked_documented_claims),
#     which sweeps EVERY target of the canonical fixture and
#     compares the derived worst windows against these marked
#     claims — the marked docs are the claims table; the figures
#     live in the docs, never in the witness. NEVER a machine
#     timing: this check pins no performance figure, and the TRS
#     measurement figures are deliberately NOT a marked kind (their
#     tolerances sit unratified with the owner; unapproved numbers
#     are never tests).
#
# THE ENUMERATION (the ENTRY_DOCS discipline: losing a marked claim
# is a failure, not a silent pass). The expected (doc, kind, count)
# multiset is explicit below; a MISSING marker on an enumerated
# site fails, a DUPLICATE fails, an UNKNOWN kind fails, and a claim
# token that is absent or malformed fails. Markers in docs outside
# the marked set are invisible to this check (disclosed blind spot,
# the same class as unmarked prose); extending the set is a
# reviewed edit of this enumeration.
#
# THE FAILURE SHAPE (the dep-census gate's): one report, every
# claim checked, `DRIFT MISMATCH: <doc>:<line> claim <x> !=
# derived <y>`, exit 1; a failed or missing tool (cargo tree,
# cargo metadata, dep-census itself) aborts BEFORE any comparison
# — an unmeasurable claim can never parse as a pass. Every
# failure line is APPENDED to one report file (never a pipeline
# counter — a subshell would lose it, the docs gate's own law) and
# the exit gate counts the report exactly once.
#
# DISCLOSED BLIND SPOTS (the proposal's §5, carried): unmarked
# prose; dated historical records (excluded by law); AGENTS.md
# (owner-owned, excluded); branch-side candidate figures (dated to
# their heads); the marker grammar itself — a claim rewritten so
# the figure moves out of the marked line's claim position passes
# vacuously until the enumeration is re-checked, and a claim line
# that carries the derived figure inside a DATED sentence passes
# the same way (the review discipline covers this class).
#
# bash + awk + grep + sed + sort + cargo (tree/metadata) only; no
# bash-4 constructs (the macOS bash 3.2 discipline, the dep-census/
# docs-gate law). Runs locally and as the tail of the docs-gate CI
# step on the Linux leg (the census pins are the Linux resolution).

set -u
cd "$(dirname "$0")/.."

report=$(mktemp)
trap 'rm -f "$report"' EXIT
drift() { printf 'DRIFT MISMATCH: %s\n' "$1" >> "$report"; }
note()  { printf '  %s\n' "$1"; }
abort() { printf 'register-drift-check: %s\n' "$1"; exit 1; }

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"; rm -f "$report"' EXIT

# Rolling branch tips belong in Git. Entry documents share one live status
# link so an old measured baseline cannot silently replace that pointer.
for doc in README.md docs/EDITOR-ROADMAP.md docs/MVP-PUSHER-INTEGRATION.md \
    docs/engineering-excellence/README.md docs/engineering-excellence/ENGINE-READINESS.md; do
    if [ "$(head -n 5 "$doc" | grep -Fc 'PROGRAM-REGISTER.md#product-status)')" != 1 ]; then
        drift "$doc: expected one product status link in the opening five lines"
    fi
done
if [ "$(grep -Fxc '## Product status' docs/engineering-excellence/PROGRAM-REGISTER.md)" != 1 ]; then
    drift "expected one Product status heading in the register"
fi

# The marked documents (the enumeration's scope — extend by
# reviewed edit, never silently).
MARKED_DOCS="README.md
docs/engineering-excellence/README.md
docs/engineering-excellence/PROGRAM-REGISTER.md
docs/engineering-excellence/DECISIONS.md"

# The expected (doc|kind|count) multiset — the ENTRY_DOCS
# discipline for markers: a site lost from a doc fails here even
# though every surviving claim still verifies.
expected_markers="README.md|census|1
README.md|crate-graph|1
docs/engineering-excellence/README.md|census|1
docs/engineering-excellence/README.md|crate-table|1
docs/engineering-excellence/PROGRAM-REGISTER.md|census|3
docs/engineering-excellence/DECISIONS.md|worst-seek-below|2
docs/engineering-excellence/DECISIONS.md|worst-seek-in-window|2"

known_kinds="census crate-graph crate-table worst-seek-below worst-seek-in-window"

# ------------------------------------------------------------------
# Derivation 1: the workspace members (cargo metadata; the same
# extraction rule the docs gate and dep-census use — a failed or
# tool-less cargo aborts, never a zero-member pass).
# ------------------------------------------------------------------
if ! cargo metadata --no-deps --format-version 1 > "$tmp/meta.json" 2> "$tmp/meta.err"; then
  abort "cargo metadata failed (the tree is unmeasurable — never a pass):
$(cat "$tmp/meta.err")"
fi
grep -oE '"workspace_members":\[[^]]*\]' "$tmp/meta.json" \
  | grep -oE '[A-Za-z0-9_-]+#[0-9][0-9.]*' | sed 's/#.*//' | sort -u \
  > "$tmp/members.txt"
[ -s "$tmp/members.txt" ] || abort "cargo metadata produced no workspace members (parse drift?)"
member_count=$(wc -l < "$tmp/members.txt" | tr -d ' ')

# ------------------------------------------------------------------
# Derivation 2: the five-scope census at THIS tree (dep-census's
# own commands of record, run as a child; its pins gate it exit-wise
# and its note lines carry the counts). A dep-census failure aborts
# BEFORE any comparison (an unmeasurable census is never a pass —
# and a moved census must re-pin its own gate and the marked docs
# in the same PR, the forced-touchpoint law).
# ------------------------------------------------------------------
if ! bash scripts/dep-census.sh > "$tmp/dep-census.out" 2>&1; then
  abort "dep-census failed — the five counts are unmeasurable (never a pass):
$(cat "$tmp/dep-census.out")"
fi
c_default=$(sed -n 's/^  default (sqlite + presentation): \([0-9][0-9]*\) external crates.*/\1/p' "$tmp/dep-census.out")
c_presentation=$(sed -n 's/^  presentation, no sqlite: \([0-9][0-9]*\) external crates.*/\1/p' "$tmp/dep-census.out")
c_local=$(sed -n 's/^  local-only: \([0-9][0-9]*\) external crates.*/\1/p' "$tmp/dep-census.out")
c_builddeps=$(sed -n 's/^  default incl\. build-deps: \([0-9][0-9]*\) external crates.*/\1/p' "$tmp/dep-census.out")
c_lock=$(sed -n 's/^  Cargo\.lock unique externals: \([0-9][0-9]*\) (expected.*/\1/p' "$tmp/dep-census.out")
for value in "$c_default" "$c_presentation" "$c_local" "$c_builddeps" "$c_lock"; do
  case "$value" in
    ''|*[!0-9]*) abort "the dep-census output did not parse (a count is missing — never a pass)" ;;
  esac
done
derived_census="$c_default/$c_presentation/$c_local/$c_builddeps/$c_lock"
note "census at this tree: $derived_census (dep-census, exit 0)"

# ------------------------------------------------------------------
# Derivation 3: the per-member DIRECT REGISTRY dependencies,
# production / build / dev distinguished (the member manifests'
# own sections; target-gated sections are normal-scope). Path
# (workspace) edges are recorded separately and are NOT claims this
# check verifies — the registry classification is.
# ------------------------------------------------------------------
: > "$tmp/registry-deps.tsv"
while IFS= read -r member; do
  [ -n "$member" ] || continue
  [ -f "crates/$member/Cargo.toml" ] \
    || abort "crates/$member/Cargo.toml is missing (a member without a manifest is unmeasurable)"
  awk -v member="$member" '
    BEGIN { kind = "" }
    /^\[dependencies\]$/                  { kind = "normal"; next }
    /^\[build-dependencies\]$/            { kind = "build"; next }
    /^\[dev-dependencies\]$/              { kind = "dev"; next }
    /^\[target\.[^]]*\.dependencies\]$/   { kind = "normal"; next }
    /^\[/                                 { kind = ""; next }
    kind != "" && /^[A-Za-z0-9_-]+[[:space:]]*=/ {
      line = $0
      if (line ~ /path[[:space:]]*=/) next    # a workspace edge, not registry
      print member, kind, $1
    }
  ' "crates/$member/Cargo.toml" >> "$tmp/registry-deps.tsv"
done < "$tmp/members.txt"

# The lock's external-name universe (the same extraction rule
# dep-census uses — the phantom check needs the names a doc line
# could wrongly mention).
awk '
  /^\[\[package\]\]$/ { want = 1; next }
  want == 1 && /^name = / { print; want = 0; next }
  want == 1 { want = 0 }
' Cargo.lock | sed 's/^name = "//; s/"$//' > "$tmp/lock-names.txt"
[ -s "$tmp/lock-names.txt" ] || abort "Cargo.lock produced no package names (parse drift?)"
grep -vxF -f "$tmp/members.txt" "$tmp/lock-names.txt" | sort -u > "$tmp/lock-external.txt"

# ------------------------------------------------------------------
# The marker census: every (doc, kind) occurrence against the
# expected multiset — missing, duplicate, and unknown all fail.
# ------------------------------------------------------------------
echo "marker census (the enumerated sites):"
: > "$tmp/actual-markers.tsv"
for doc in $MARKED_DOCS; do
  [ -f "$doc" ] || abort "$doc is missing (a marked document is a required input)"
  grep -no '<!-- drift-check: [a-z-]* -->' "$doc" \
    | sed 's/<!-- drift-check: //; s/ -->//' \
    | awk -v doc="$doc" -F: '{ print doc, $2, $1 }' >> "$tmp/actual-markers.tsv"
done
# actual-markers.tsv: doc kind lineno
awk '{ print $1 "|" $2 }' "$tmp/actual-markers.tsv" | sort | uniq -c \
  | awk '{ print $2 "|" $1 }' | sort > "$tmp/actual-counts.tsv"
printf '%s\n' "$expected_markers" | sort > "$tmp/expected-counts.tsv"
# (both count files carry doc|kind|count; the reads below take all
# three fields explicitly — a two-variable read would fold the kind
# into the count, the exact literal-drift class this gate exists to
# catch)
while IFS='|' read -r doc kind count; do
  [ -n "$doc" ] || continue
  key="$doc|$kind"
  case " $known_kinds " in
    *" $kind "*) ;;
    *) drift "$key carries UNKNOWN marker kind (the grammar is closed)" ;;
  esac
  actual=$(awk -F'|' -v k="$key" '$1 "|" $2 == k { print $3 }' "$tmp/actual-counts.tsv")
  actual=${actual:-0}
  if [ "$actual" -lt "$count" ]; then
    drift "$key is MISSING at $count enumerated site(s) (found $actual — a lost claim is a failure, never a silent pass)"
  elif [ "$actual" -gt "$count" ]; then
    drift "$key is DUPLICATED (found $actual, expected $count — one marker per claim site)"
  fi
done < "$tmp/expected-counts.tsv"
while IFS='|' read -r doc kind count; do
  [ -n "$doc" ] || continue
  if awk -F'|' -v k="$doc|$kind" '$1 "|" $2 == k { found = 1 } END { exit !found }' "$tmp/expected-counts.tsv"; then
    :
  else
    drift "$doc|$kind is NOT in the enumeration (extend the expected set by reviewed edit or remove the marker)"
  fi
done < "$tmp/actual-counts.tsv"
note "$(wc -l < "$tmp/actual-markers.tsv" | tr -d ' ') marker occurrence(s) across $(printf '%s\n' $MARKED_DOCS | wc -l | tr -d ' ') marked documents"

# ------------------------------------------------------------------
# The claim reader: one marker occurrence's claim line. INLINE
# markers (text shares the line) claim their own line; ALONE
# markers claim the following block (graph/table readers below
# start at the returned line).
# ------------------------------------------------------------------
claim_lineno() { # $1 doc, $2 marker lineno
  local text bare
  text=$(sed -n "$2p" "$1")
  bare=$(printf '%s' "$text" | sed 's/<!-- drift-check: [a-z-]* -->//' | tr -d '[:space:]')
  if [ -z "$bare" ]; then
    printf '%s\n' "$(( $2 + 1 ))"
  else
    printf '%s\n' "$2"
  fi
}

# The text AFTER one marker on its claim line (the inline claim).
claim_after_marker() { # stdin: the claim line; $1: the marker text
  awk -v marker="$1" '
    BEGIN { m = length(marker) }
    {
      pos = index($0, marker)
      if (pos > 0) print substr($0, pos + m)
    }'
}

# ---- census -------------------------------------------------------
echo "census claims (Tier 1, dep-census at this tree: $derived_census):"
awk '$2 == "census" { print $1, $3 }' "$tmp/actual-markers.tsv" > "$tmp/census-sites.tsv"
while IFS=' ' read -r doc lineno; do
  [ -n "$doc" ] || continue
  cl=$(claim_lineno "$doc" "$lineno")
  claim=$(sed -n "${cl}p" "$doc" | claim_after_marker '<!-- drift-check: census -->' \
    | grep -oE '[0-9]+/[0-9]+/[0-9]+/[0-9]+/[0-9]+' | head -1)
  if [ -z "$claim" ]; then
    drift "$doc:$cl claim NONE != derived $derived_census (the marked line carries no five-figure census token)"
  elif [ "$claim" != "$derived_census" ]; then
    drift "$doc:$cl claim $claim != derived $derived_census"
  else
    note "$doc:$cl census claim $claim verified"
  fi
done < "$tmp/census-sites.tsv"

# ---- crate-graph (the root README's measured graph block) --------
echo "crate-graph claims (Tier 1, the member manifests' registry sections):"
graph_doc=$(awk '$2 == "crate-graph" { print $1; exit }' "$tmp/actual-markers.tsv")
graph_line=$(awk '$2 == "crate-graph" { print $3; exit }' "$tmp/actual-markers.tsv")
if [ -z "$graph_doc" ]; then
  drift "README.md|crate-graph has no marker (the enumeration above already failed; recorded here too)"
else
  claim_next=$(claim_lineno "$graph_doc" "$graph_line")
  sed -n "${claim_next},\$p" "$graph_doc" | awk '
    BEGIN { intext = 0 }
    /^```text$/ { intext = 1; next }
    /^```$/     { if (intext) exit }
    intext      { print }
  ' > "$tmp/graph-block.txt"
  if [ -s "$tmp/graph-block.txt" ]; then
    graph_before=$(wc -l < "$report" | tr -d ' ')
    awk -v memfile="$tmp/members.txt" -v extfile="$tmp/lock-external.txt" \
        -v depfile="$tmp/registry-deps.tsv" '
      BEGIN {
        while ((getline line < memfile) > 0) { is_member[line] = 1; members[++nm] = line }
        while ((getline line < extfile) > 0) { is_external[line] = 1 }
        # Retired dependencies disappear from Cargo.lock. Keep detecting a
        # stale claim in the current graph even after the last edge is gone.
        is_external["ash"] = is_external["naga"] = 1
        while ((getline line < depfile) > 0) {
          split(line, f, " ")
          derived[f[1], f[2], f[3]] = 1
        }
      }
      {
        line = $0
        # The line'"'"'s crate: the member whose name appears FIRST on
        # the line (the tree prefixes are multibyte UTF-8; a
        # name-scan, never a locale-dependent regex).
        best = 0
        for (i = 1; i <= nm; i++) {
          pos = index(line, members[i])
          if (pos > 0 && (best == 0 || pos < best)) { best = pos; crate = members[i] }
        }
        if (best == 0) next                     # a header or stray line
        if (++seen[crate] > 1) {
          printf "DRIFT MISMATCH: the crate graph carries a SECOND line for %s\n", crate
          next
        }
        prose = substr(line, best + length(crate))
        # Segments on ";", each classified by its kind parenthesis
        # (a segment without one is production — the graph'"'"'s own
        # convention; workspace path edges are prose the check
        # deliberately does not verify).
        nseg = split(prose, segs, ";")
        for (s = 1; s <= nseg; s++) {
          kind = "normal"
          if (index(segs[s], "(build") > 0) kind = "build"
          if (index(segs[s], "(dev") > 0)   kind = "dev"
          nwords = split(segs[s], words, /[^A-Za-z0-9_-]+/)
          for (w = 1; w <= nwords; w++) {
            word = words[w]
            if (word == "") continue
            if (is_external[word]) {
              if (!((crate, kind, word) in derived)) {
                printf "DRIFT MISMATCH: the graph line for %s mentions registry crate %s in a %s segment the manifests do not derive (phantom or misclassified)\n", crate, word, kind
              } else {
                found[crate, kind, word] = 1
              }
            }
          }
        }
      }
      END {
        for (i = 1; i <= nm; i++) {
          m = members[i]
          if (!(m in seen)) {
            printf "DRIFT MISMATCH: the crate graph has NO line for workspace member %s\n", m
            continue
          }
        }
        for (key in derived) {
          split(key, kf, SUBSEP)
          if (!(kf[1] in seen)) continue
          if (!found[kf[1], kf[2], kf[3]]) {
            printf "DRIFT MISMATCH: the graph line for %s omits its derived %s registry dependency %s\n", kf[1], kf[2], kf[3]
          }
        }
      }
    ' "$tmp/graph-block.txt" >> "$report"
    graph_after=$(wc -l < "$report" | tr -d ' ')
    if [ "$graph_after" -eq "$graph_before" ]; then
      note "crate graph: every member line derives from the manifests ($member_count members, registry classification verified)"
    fi
  else
    drift "$graph_doc:$claim_next the marked crate-graph claim has no fenced text block (a lost graph is a failure)"
  fi
fi

# ---- crate-table (the engineering index's registry column) -------
echo "crate-table claims (Tier 1, the member manifests' normal registry sets):"
table_doc=$(awk '$2 == "crate-table" { print $1; exit }' "$tmp/actual-markers.tsv")
table_line=$(awk '$2 == "crate-table" { print $3; exit }' "$tmp/actual-markers.tsv")
if [ -z "$table_doc" ]; then
  drift "docs/engineering-excellence/README.md|crate-table has no marker (the enumeration above already failed; recorded here too)"
else
  claim_next=$(claim_lineno "$table_doc" "$table_line")
  sed -n "${claim_next},\$p" "$table_doc" | awk '
    BEGIN { intable = 0 }
    /^\|/ { intable = 1; print; next }
    intable { exit }
  ' > "$tmp/table-block.txt"
  if [ -s "$tmp/table-block.txt" ]; then
    table_before=$(wc -l < "$report" | tr -d ' ')
    awk -v memfile="$tmp/members.txt" -v extfile="$tmp/lock-external.txt" \
        -v depfile="$tmp/registry-deps.tsv" '
      BEGIN {
        while ((getline line < memfile) > 0) { is_member[line] = 1; members[++nm] = line }
        while ((getline line < extfile) > 0) { is_external[line] = 1 }
        while ((getline line < depfile) > 0) {
          split(line, f, " ")
          if (f[2] == "normal") normal_set[f[1], f[3]] = 1
        }
      }
      /^\| *Crate/ { next }
      /^\|[- ]+\|/ { next }
      /^\|/ {
        n = split($0, cols, "|")
        if (n < 5) next
        crate = cols[2]
        gsub(/^ +| +$/, "", crate)
        if (!is_member[crate]) {
          printf "DRIFT MISMATCH: the crate table carries a row for %s, not a workspace member (phantom row)\n", crate
          next
        }
        if (++seen[crate] > 1) {
          printf "DRIFT MISMATCH: the crate table carries a SECOND row for %s\n", crate
          next
        }
        column = cols[4]
        nwords = split(column, words, /[^A-Za-z0-9_-]+/)
        mentioned = 0
        for (w = 1; w <= nwords; w++) {
          word = words[w]
          if (word == "") continue
          if (word == "None") continue
          if (is_external[word]) {
            mentioned++
            if (!normal_set[crate, word]) {
              printf "DRIFT MISMATCH: the crate table row for %s names registry crate %s the manifests do not derive as its direct normal dependency\n", crate, word
            } else {
              found[crate, word] = 1
            }
          }
        }
        if (mentioned == 0) {
          # the column claims no registry dependency — the derived
          # set must be empty too
          for (key in normal_set) {
            split(key, kf, SUBSEP)
            if (kf[1] == crate) {
              printf "DRIFT MISMATCH: the crate table row for %s claims no direct normal registry dependency but the manifests derive %s\n", crate, kf[2]
            }
          }
        }
      }
      END {
        for (i = 1; i <= nm; i++) {
          m = members[i]
          if (!(m in seen)) {
            printf "DRIFT MISMATCH: the crate table has NO row for workspace member %s\n", m
          }
        }
        for (key in normal_set) {
          split(key, kf, SUBSEP)
          if ((kf[1] in seen) && !found[kf[1], kf[2]]) {
            printf "DRIFT MISMATCH: the crate table row for %s omits its derived direct normal registry dependency %s\n", kf[1], kf[2]
          }
        }
      }
    ' "$tmp/table-block.txt" >> "$report"
    table_after=$(wc -l < "$report" | tr -d ' ')
    if [ "$table_after" -eq "$table_before" ]; then
      note "crate table: every member row's registry column derives from the manifests ($member_count members)"
    fi
  else
    drift "$table_doc:$claim_next the marked crate-table claim has no table (a lost table is a failure)"
  fi
fi

# ---- worst-seek grammar (Tier 2 values are the battery witness's) -
echo "worst-seek claims (Tier 2 — grammar here, the VALUE in the replay battery witness):"
for kind in worst-seek-below worst-seek-in-window; do
  awk -v k="$kind" '$2 == k { print $1, $3 }' "$tmp/actual-markers.tsv" > "$tmp/seek-sites.tsv"
  while IFS=' ' read -r doc lineno; do
    [ -n "$doc" ] || continue
    cl=$(claim_lineno "$doc" "$lineno")
    claim=$(sed -n "${cl}p" "$doc" \
      | claim_after_marker "<!-- drift-check: $kind -->" \
      | grep -oE '[0-9]+' | head -1)
    if [ -z "$claim" ]; then
      drift "$doc:$cl $kind claim NONE (the marked line carries no integer — the battery witness would fail to read it)"
    else
      note "$doc:$cl $kind claim $claim (verified by the replay battery witness against the all-target sweep)"
    fi
  done < "$tmp/seek-sites.tsv"
done

# ------------------------------------------------------------------
# The exit gate: ONE report, counted ONCE (every failure path above
# appended to it — including the subshell-piped readers, which is
# exactly why the report is a file and the counter is not).
# ------------------------------------------------------------------
total=$(wc -l < "$report" | tr -d ' ')
if [ "$total" -ne 0 ]; then
  cat "$report"
  printf 'register-drift-check: %d FAILURE(S)\n' "$total"
  exit 1
fi
printf 'register-drift-check: all marked claims green\n'
