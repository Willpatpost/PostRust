#!/usr/bin/env bash
# ci-docs-gate.sh — the E1 docs gate (project review, 2026-11-29).
#
# Two checks on the contributor's first route into the engine:
#
#   1. Link check: every LOCAL Markdown link in the maintained entry
#      documents resolves to a file in the tree (http(s)/mailto and
#      same-page anchors are out of scope — the acceptance is that a
#      fresh checkout can follow each active link), and a `#Lnnn`
#      line-anchor fragment is verified against the target file's
#      line count (nov29audit DOCS-17: a deep anchor past the file's
#      end fails instead of silently resolving; heading-name anchors
#      and the parser's other blind spots — fenced code, link
#      titles, reference-style definitions — remain out of scope,
#      disclosed).
#   2. Crate inventory: the root README's crate list covers EXACTLY
#      the cargo-metadata workspace members — no omission (a crate
#      silently missing from the contributor map) and no phantom (a
#      removed crate still advertised).
#
# Deliberately limited to the maintained ENTRY documents. The
# program's evidence records (docs/engineering-excellence/audits/,
# DECISIONS.md, FINDINGS.md, EVIDENCE.md, OVERNIGHT-LOG.md, the
# registers) legitimately reference historical paths swept on
# 2026-11-28 (commit 9012f4a; final shapes at ba46501) — their
# meaning is archival and this gate must never force a rewrite of
# evidence. A new entry document joins ENTRY_DOCS by an explicit,
# reviewed edit of this list (mirroring the workspace inventory
# guard's philosophy: an omission is an inventory review, never a
# silent pass-through).
#
# bash + grep + awk + cargo metadata only (runs locally and as a CI
# step on every OS; no build required — cargo metadata --no-deps
# parses manifests without compiling).

set -u
cd "$(dirname "$0")/.."

failures=0
note()  { printf '  ok: %s\n' "$1"; }
failed() { printf '  FAIL: %s\n' "$1"; failures=$((failures + 1)); }

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
tab=$(printf '\t')

# The maintained entry documents (see the header comment).
# (nov29audit DOCS-05, 2026-11-30) EDITOR-ROADMAP.md and
# ENGINE-REVIEW-2026-11-29.md join the inventory: the tree's most
# link-heavy maintained documents (20+ deep #L anchors into the
# crates), previously covered by neither this gate nor the
# workflow's PR path filter. The inventory edit is owner-ratified
# material - the register row carries the ratification item.
# (2026-12-07 consolidation) ENGINE-REVIEW-2026-11-29.md leaves the
# inventory: the superseded review was removed at the owner-ruled
# docs consolidation (readable at a4ed3fb, the pre-consolidation
# main).
ENTRY_DOCS="README.md docs/README.md docs/PLAYER-INPUT.md docs/engineering-excellence/README.md docs/EDITOR-ROADMAP.md"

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

if [ "$failures" -ne 0 ]; then
  printf 'ci-docs-gate: %d FAILURE(S)\n' "$failures"
  exit 1
fi
printf 'ci-docs-gate: all cases green\n'
