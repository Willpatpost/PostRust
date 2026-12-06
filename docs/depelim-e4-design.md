# depelim E-4 — the rusqlite shape design note (rulings DE-2; TABLE ONLY)

Owner brief `OWNER-BRIEF-2026-12-05-DEPELIM.md` §8; ruling row
`docs/depelim-rulings.md` DE-2. This note tables the two ruled shapes
with measured surface numbers so the owner can rule. It is NOT an
implementation, NOT a lane dispatch, and nothing here moves until the
ruling lands in DE-2 — the E-4 register row stays owner-gated.

Every number below is measured: the E-0 baseline (`docs/depelim-baseline.md`
§B.5, §A.4–A.5) at the campaign base, re-verified by the relay lead at
main `44b8367` on 2026-12-06 (the persist SQLite surface is unmoved
through the E-1/E-3/E-2 landings — the E-3 sha2 swap touched no sqlite
file; the E-2 bytemuck elimination touched no persist file).

## The surface of record (measured)

- **Dep spec**: `crates/engine-persist/Cargo.toml` —
  `rusqlite = { version = "0.40.2", features = ["bundled", "limits",
  "backup"], optional = true }` behind the crate's `sqlite` feature;
  the default-features front door (presentation+SQLite) resolves it
  through engine-slice.
- **Production surface**: 6 files, 3,499 physical / 3,343 nonblank
  lines — the facade `src/sqlite.rs` 1,094; `src/sqlite/`
  reclaim_exec 1,168, meta 378, rows 380, backup 294, walks 185.
- **The behavior oracle**: 5,236 test lines — `src/sqlite/tests.rs`
  217, `c5b_sqlite_tests.rs` 459, `c5d_sqlite_tests.rs` 75,
  `exclusion_tests.rs` 4,485 (the brief's "~5,200" reconciled at E-0).
- **The typed API surface of record** (the E-0 occurrence census
  across the production surface): `Connection` 37, `OpenFlags` 4,
  `TransactionBehavior` 9, `params` 33 — plus, measured at `44b8367`,
  the qualified forms `rusqlite::Transaction` 14, `rusqlite::Error` 14,
  `rusqlite::ffi` 4, `rusqlite::limits` 3.
- **The load-bearing invariant** (identical under either shape): the
  transaction contract — `BEGIN IMMEDIATE`, the typed ROLLBACK path,
  the WAL snapshot read — with the 5,236 oracle lines as its teeth.
- **The census contribution** (measured at `44b8367` with the census
  script's own commands of record): default − presentation = the
  sqlite tree, exactly 8 — fallible-iterator,
  fallible-streaming-iterator, foldhash, hashbrown, hashlink,
  libsqlite3-sys, rusqlite, smallvec. Current main census
  15/7/0/51/70 (post-E-2; local-only is already the named ZERO).

## The shape table

| row | Shape A — delete the SQLite provider | Shape B — hand-rolled minimal sqlite3 C-API FFI over a vendored amalgamation |
|---|---|---|
| mechanism | the SQLite durability tier is removed; the local (file) provider becomes the only tier | the existing facade + `sqlite/` modules keep their contracts; the rusqlite calls re-point at an in-tree FFI over a pinned, statically linked, reviewed-once SQLite amalgamation (the SDL precedent — a second pinned-C asterisk, NOT a registry dependency) |
| product contracts | REVERSES the ratified front-door presentation+SQLite contract and D-EE-10 §4 (sqlite default-on) — a product change, the owner's alone | preserves every ratified product contract |
| capability parity | requires a local-provider capability-parity audit (backup/restore, SyncTier honesty, WAL snapshot semantics) before the deletion can be honest | none beyond the existing oracle — the facade is the contract |
| registry census | the sqlite tree 8 leaves the default shape (15→7); presentation 7 and local-only 0 unmoved | the same tree effect — the 8 leave every normal-tree shape (15→7) |
| lock census | loses the sqlite family plus the wasm32 sqlite stack (the 9 gated entries of §A.5, which exist only through rusqlite); hashbrown+foldhash survive via naga's indexmap | the same lock effect (§A.5's law holds under either shape — the exact per-shape deltas are the lane's own measurements, never extrapolated) |
| new in-tree surface | deletions only | `vendored/` amalgamation (license + reviewed-once record) + a minimal FFI module — the C subset: open_v2, prepare_v2, bind_*, step, column_*, finalize, exec, errmsg, extended_result_codes, busy_timeout, limit, backup_init/step/finish, close_v2, transcribed against a pinned public-domain SQLite release |
| teeth | the front-door contract tests are REWRITTEN, not re-run — a product change redefines the contract they pin | the existing 5,236-line oracle is the teeth, byte-identical, unweakened |
| gates | persist batteries re-run green post-deletion; the parity audit is a deliverable, not a formality | every persist SQLite battery green unregressed; the W5 paired-60Hz persistence harness re-run with the CD-18 budget unchanged or explained; front-door contract tests unregressed |
| brief §8 posture | tabled | RECOMMENDED (a recommendation is not a ruling — DE-2 decides) |

The census is NOT the difference between the shapes (both end the
registry dependency; the tree and lock effects are the same family
removal under the §A.5 survivor law). The ruling's real weight is
product truth: Shape A changes what the product is; Shape B changes
only where the C comes from.

## If the owner rules Shape B — the implementation scope (sketch, NOT dispatched)

- The FFI subset above is transcribed against a pinned public-domain
  SQLite release chosen by the ruling; the vendored amalgamation lands
  under `vendored/` with its license and the reviewed-once record
  (the SDL precedent's discipline).
- The transaction contract keeps its existing tests byte-identical:
  the `BEGIN IMMEDIATE` acquisition, the typed ROLLBACK path, and the
  WAL snapshot read are the load-bearing invariant.
- Expected census effect at the lane (hypothesis from the measured
  table, re-measured never extrapolated): default 15→7 (−8, the
  sqlite tree), presentation 7 unmoved, local-only 0 unmoved;
  build-deps and lock per the §A.5 survivor law (the brief's "−6-ish"
  list reconciles to the measured 8 — the two extra are rusqlite's
  hashlink→hashbrown→foldhash chain; hashbrown+foldhash survive the
  lock through naga's indexmap).
- The lane dispatches only after the ruling lands in DE-2; persist is
  single-writer (no other persist lane may run concurrently).

## What this note is not

No implementation, no branch, no dispatch. The ruling lands in
`docs/depelim-rulings.md` DE-2 — the owner's alone.
