# The vendored spec fixtures — provenance

**What this is:** the official WebAssembly 1.0 spec test suite,
vendored as committed test data, in two layers:

1. **The sources**: `test/core/*.wast` — 73 files — from the
   WebAssembly specification repository at the `wg-1.0` ratification
   tag, commit `977f97014c962f7bd1291fcc6d28b41a924882bf`
   (https://github.com/WebAssembly/spec, cloned 2026-12-08). This is
   the exact dialect this crate admits (DIALECT.md §1): the 1.0
   suite predates every post-MVP proposal, so the classic files are
   MVP-clean — later-era suites mix refused proposals into the same
   file names (the wg-1.0 tag is the versioned, dialect-faithful
   choice).
2. **The derived artifacts**: per fixture, `<name>.json` (the command
   list) and the `.wasm` module binaries, produced by `wast2json`
   from **wabt 1.0.12**
   (https://github.com/WebAssembly/wabt/releases/tag/1.0.12), the
   contemporaneous release that parses the 1.0-era text grammar
   natively — later releases refuse the suite's old
   `assert_return_canonical_nan`/`assert_return_arithmetic_nan`
   commands and its elem table-name grammar, so 1.0.12 converts every
   file unmodified.

**Why committed artifacts:** CI runs the corpus with NO external tool
and no network — committed data is not a registry dependency (the
SDL3/SQLite vendored-snapshot and font8x8 generated-const
precedents). The conversion is deterministic from the pinned inputs.

**Regeneration:** `./regenerate.sh <spec-repo-checkout>
<path-to-wast2json-1.0.12>` re-derives this directory (review the
diff — a regeneration is a fixture-version change, never silent).

**Layout:** one directory per `.wast` file, containing the source,
the JSON command list, and the referenced `.wasm`/`.wat` files (the
`.wat` files are the text-format malformed cases — out of dialect
for a binary-only engine, accounted in `ACCOUNTING.md`).

**The accounting law** (DIALECT.md §6): every fixture is accounted
as PASSED, DELIBERATELY UNSUPPORTED, or UNRESOLVED — the runner
(`tests/spec_mvp.rs`) enforces the manifest in `ACCOUNTING.md`
against every measured run, so the corpus cannot silently drift.
