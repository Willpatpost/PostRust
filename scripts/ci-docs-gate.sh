#!/usr/bin/env bash
# ci-docs-gate.sh — the E1 docs gate (project review, 2026-11-29).
#
# Run five checks on the maintained documentation and its CI trigger.
#
#   1. Link check: every LOCAL Markdown link in the maintained entry
#      documents resolves to a file in the tree (http(s)/mailto and
#      same-page anchors are out of scope — the acceptance is that a
#      fresh checkout can follow each active link), and a `#Lnnn`
#      line-anchor fragment is verified against the target file's
#      line count (nov29audit DOCS-17: a deep anchor past the file's
#      end fails instead of silently resolving). Semantic heading
#      targets are checked separately below; fenced code, link
#      titles, and reference-style definitions remain parser-limited.
#   2. Semantic heading and line anchors: scripts/check-doc-anchors.py
#      checks every Markdown file target, normalized heading target,
#      and #Lnnn line target, with negative controls for missing files,
#      missing headings, and past-EOF lines. This is a semantic check,
#      not a claim to reproduce every GitHub renderer detail.
#   3. Crate inventory: the root README's crate list covers EXACTLY
#      the cargo-metadata workspace members — no omission (a crate
#      silently missing from the contributor map) and no phantom (a
#      removed crate still advertised).
#   4. Pull-request trigger inventory: every ENTRY_DOCS path is
#      watched, and every other pull_request path must be on the
#      reviewed NON_ENTRY_TRIGGER_PATHS allowlist. An unclassified path
#      or glob (CONTRIBUTING.md, **/*.md, docs/**, a retired docs glob,
#      ...) fails rather than silently broadening the trigger. This is
#      the #230/#264 no-checks class: the docs gate already treated a
#      consolidated guide as an entry document while the workflow
#      filter still named retired paths, so a docs-only PR could
#      arrive with no required checks. The push filter deliberately
#      stays docs-free (the PR run validates the tree).
#   5. Register drift check (2026-12-20, the owner's 2026-12-19 brief
#      item 6 ratifying the DRIFT-CHECK proposal): the marked
#      current-truth claims in the entry documents are verified
#      against the tree (the census figures against dep-census at
#      this tree; the crate graph's and the index table's registry
#      classification against the member manifests; the worst-seek
#      markers' grammar — their VALUES are the replay battery
#      witness's). scripts/register-drift-check.sh owns the whole
#      check; appended here so it rides the surface that already
#      runs on every PR touching code, manifests, the lockfile,
#      scripts, or the marked docs (this gate's own trigger law,
#      check 3) — no new workflow leg, no scheduler.
#
# Check the full maintained collection. Retired records are addressed
# by their immutable GitHub links in the engineering index.
#
# bash + grep + awk + sort + cargo metadata only (runs locally and as
# a CI step on every OS; no build required — cargo metadata --no-deps
# parses manifests without compiling).

set -u
cd "$(dirname "$0")/.."

failures=0
note()  { printf '  ok: %s\n' "$1"; }
failed() { printf '  FAIL: %s\n' "$1"; failures=$((failures + 1)); }

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
tab=$(printf '\t')

# Keep the expected paths explicit so losing a guide is a failure too.
ENTRY_DOCS="README.md AGENTS.md docs/README.md docs/PLAYER-INPUT.md docs/BLENDER-AUTHORING-WALKTHROUGH.md
docs/EDITOR-ROADMAP.md docs/engineering-excellence/README.md
docs/engineering-excellence/ALPHA-PORTABLE.md docs/engineering-excellence/DECISIONS.md
docs/engineering-excellence/DEVELOPMENT-PLAN.md docs/engineering-excellence/DRIFT-CHECK-PROPOSAL.md
docs/engineering-excellence/FUTURE-SCRIPTING-AND-DEPS.md docs/engineering-excellence/G01-COOK-BOUNDARY.md
docs/engineering-excellence/PROGRAM-REGISTER.md docs/engineering-excellence/RULINGS.md
docs/engineering-excellence/STREET-PLANNING.md
docs/depelim-e6-brief.md
docs/engineering-excellence/EVIDENCE-RETENTION.md docs/MVP-PUSHER-INTEGRATION.md
docs/PostRust-architecture-and-product-plan.md docs/engineering-excellence/ENGINE-READINESS.md"
# Reviewed NON-ENTRY pull_request triggers (code, build, and fixture
# inputs). Every path outside ENTRY_DOCS must appear here or the
# trigger check fails closed.
NON_ENTRY_TRIGGER_PATHS="crates/** build/** vendored/sqlite/** .cargo/** Cargo.toml
Cargo.lock rust-toolchain.toml .github/workflows/engine-ci.yml scripts/**
sample/crate-mesh.glb
sample/pusher.glb
examples/night-counter/build.py
examples/night-counter/counter.glb
examples/night-counter/record_booth/**
.gitattributes"

echo "entry-document link check:"
for doc in $ENTRY_DOCS; do
  if [ ! -f "$doc" ]; then
    failed "entry document $doc is missing"
    continue
  fi
  dir=$(dirname "$doc")
  # Every markdown link in the doc, one "lineno<TAB>target" per hit
  # (written to a file so the reader loop below is NOT a pipeline —
  # a subshell would lose the failure count).
  awk '{
    line = $0
    while (match(line, /\]\([^)]+\)/)) {
      tgt = substr(line, RSTART + 2, RLENGTH - 3)
      print NR "\t" tgt
      line = substr(line, RSTART + RLENGTH)
    }
  }' "$doc" > "$tmp/links.tsv"
  before=$failures
  while IFS="$tab" read -r lineno target; do
    [ -n "${target:-}" ] || continue
    case "$target" in
      http://*|https://*|mailto:*) continue ;;   # external, out of scope
      '#'*) continue ;;                          # same-page anchor
    esac
    path=${target%%#*}                           # strip the file fragment
    [ -n "$path" ] || continue
    case "$path" in
      /*) resolved="$path" ;;
      *)  resolved="$dir/$path" ;;
    esac
    [ -e "$resolved" ] || failed "$doc:$lineno -> $target (no such path)"
    # (nov29audit DOCS-17, 2026-11-30) Line-anchor verification: a
    # `#Lnnn` (or `#Lnnn-Lnnn` range) fragment must not point past
    # the target file's last line. Heading-name fragments and
    # non-file targets stay out of scope.
    frag=${target#*#}
    if [ -n "$frag" ] && [ -f "$resolved" ]; then
      case "$frag" in
        L*)
          end=${frag#*-}                        # a range's END line governs
          case "$end" in
            L*) line=${end#L} ;;
            *)  line=${frag#L} ;;
          esac
          case "$line" in
            *[!0-9]*|"") ;;                     # not the plain Lnnn form
            *)
              total=$(awk 'END {print NR}' "$resolved")
              if [ "$line" -gt "$total" ]; then
                failed "$doc:$lineno -> $target (anchor L$line exceeds the file's $total lines)"
              fi
              ;;
          esac
          ;;
      esac
    fi
  done < "$tmp/links.tsv"
  if [ "$failures" -eq "$before" ]; then
    note "$doc: local links resolve"
  fi
done

echo "semantic heading and line anchors (all Markdown files):"
if ! python3 scripts/check-doc-anchors.py; then
  failures=$((failures + 1))
fi
if ! python3 scripts/check-doc-anchors.py --self-test; then
  failures=$((failures + 1))
fi

# The pull_request filter's doc paths, one per line, unquoted. YAML
# permits both quote styles, so both are stripped (a single-quoted
# docs/** is exactly as over-broad as a double-quoted one).
# (Event/paths state is tracked explicitly so a job key or a later event
# cannot leak into the result.)
pull_request_paths() {
  awk '
    BEGIN { sq = sprintf("%c", 39) }
    /^  [[:alnum:]_-]+:/ {
      in_pr = ($0 == "  pull_request:")
      in_paths = 0
    }
    in_pr && /^    paths:/ { in_paths = 1; next }
    in_paths && /^    [[:alnum:]_-]+:/ { in_paths = 0 }
    in_paths && /^[[:space:]]*-[[:space:]]*/ {
      path = $0
      sub(/^[[:space:]]*-[[:space:]]*/, "", path)
      sub(/[[:space:]]+$/, "", path)
      if (substr(path, 1, 1) == "\"") path = substr(path, 2)
      if (substr(path, length(path), 1) == "\"") path = substr(path, 1, length(path) - 1)
      if (substr(path, 1, 1) == sq) path = substr(path, 2)
      if (substr(path, length(path), 1) == sq) path = substr(path, 1, length(path) - 1)
      print path
    }
  ' .github/workflows/engine-ci.yml
}

echo "pull_request entry-document path filter:"
before=$failures
printf '%s\n' $ENTRY_DOCS | sort -u > "$tmp/entry-doc-paths"
( set -f; printf '%s\n' $NON_ENTRY_TRIGGER_PATHS ) | sort -u > "$tmp/non-entry-paths"
if [ ! -f .github/workflows/engine-ci.yml ]; then
  failed ".github/workflows/engine-ci.yml is missing (the entry-document trigger cannot be checked)"
  : > "$tmp/watched-paths"
else
  pull_request_paths | sort -u > "$tmp/watched-paths"
fi
while IFS= read -r doc; do
  [ -n "$doc" ] || continue
  if ! grep -qxF "$doc" "$tmp/watched-paths"; then
    failed "$doc is in ENTRY_DOCS but is not a pull_request path (a docs-only PR would get no checks)"
  fi
done < "$tmp/entry-doc-paths"
while IFS= read -r path; do
  [ -n "$path" ] || continue
  if grep -qxF "$path" "$tmp/entry-doc-paths"; then
    continue
  fi
  if grep -qxF "$path" "$tmp/non-entry-paths"; then
    continue
  fi
  failed ".github/workflows/engine-ci.yml has unclassified pull_request path $path (add an entry doc to ENTRY_DOCS or a reviewed non-entry input to NON_ENTRY_TRIGGER_PATHS)"
done < "$tmp/watched-paths"
if [ "$failures" -eq "$before" ]; then
  note "pull_request paths classified: $(awk 'END {print NR}' "$tmp/entry-doc-paths") entry docs watched; every other path is a reviewed non-entry trigger"
fi

echo "README crate inventory (cargo metadata):"
members=$(cargo metadata --no-deps --format-version 1 \
  | grep -oE '"workspace_members":\[[^]]*\]' \
  | grep -oE '[A-Za-z0-9_-]+#[0-9][0-9.]*' | sed 's/#.*//' | sort -u)
if [ -z "$members" ]; then
  failed "cargo metadata produced no workspace members (parse drift?)"
else
  member_count=$(printf '%s\n' "$members" | wc -l | tr -d ' ')
  echo "  workspace members ($member_count): $(printf '%s\n' "$members" | tr '\n' ' ')"
  before=$failures
  for member in $members; do
    if ! grep -q "crates/$member" README.md; then
      failed "README.md does not mention crates/$member (the contributor map is missing a crate)"
    fi
  done
  for mentioned in $(grep -oE 'crates/[A-Za-z0-9_-]+' README.md | sort -u); do
    name=${mentioned#crates/}
    found=0
    for member in $members; do
      [ "$member" = "$name" ] && found=1
    done
    if [ "$found" != "1" ]; then
      failed "README.md mentions $mentioned, which is not a workspace member (a phantom crate)"
    fi
  done
  if [ "$failures" -eq "$before" ]; then
    note "README.md crate list covers exactly the workspace members"
  fi
fi

# (drift-check, 2026-12-20 — the owner's 2026-12-19 brief item 6,
# ratifying the DRIFT-CHECK proposal; the D2-F-24 precedent's
# enforcement lane) The register drift check rides this gate's step:
# the marked current-truth claims in the entry documents are
# compared against the tree's own measurements (Tier 1,
# metadata-only — no build; the worst-seek VALUES are the replay
# battery witness's, never this script's). Appending it here gives
# it the every-PR coverage the proposal designs: this gate runs on
# every PR that touches code, manifests, the lockfile, scripts, or
# an entry document (check 3's classified trigger set). The child
# script owns its own failure accounting and aborts its whole run
# on an unmeasurable input (a failed cargo or dep-census is never a
# pass); one failure here counts once in this gate's total.
echo "register drift check (the marked current-truth claims vs the tree):"
if ! bash scripts/register-drift-check.sh; then
  failures=$((failures + 1))
fi

if [ "$failures" -ne 0 ]; then
  printf 'ci-docs-gate: %d FAILURE(S)\n' "$failures"
  exit 1
fi
printf 'ci-docs-gate: all cases green\n'
