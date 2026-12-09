#!/usr/bin/env bash
# regenerate.sh — re-derive the vendored spec fixtures (PROVENANCE.md
# is the record; this script is the pipeline).
#
# Inputs (pinned, see PROVENANCE.md):
#   1. The official WebAssembly 1.0 spec test suite — spec repo at the
#      wg-1.0 ratification tag, test/core/*.wast (73 files).
#   2. wast2json from wabt 1.0.12 (the contemporaneous release that
#      parses the 1.0-era text grammar natively — later releases
#      refuse its old NaN-assertion commands and elem grammar).
#
# Usage: regenerate.sh <path-to-spec-repo-checkout> <path-to-wast2json>
# It rewrites this directory's contents; the committed artifacts are
# the CI corpus (no external tool at test time — the font8x8
# generated-const precedent).
set -eu
cd "$(dirname "$0")"
spec=$1
tool=$2
rm -rf ./*/ 2>/dev/null || true
for wast in "$spec"/test/core/*.wast; do
  name=$(basename "$wast" .wast)
  mkdir "$name"
  cp "$wast" "$name/$name.wast"
  (cd "$name" && "$tool" "$name.wast" -o "$name.json")
done
echo "regenerated $(ls -d */ | wc -l) fixture directories"
