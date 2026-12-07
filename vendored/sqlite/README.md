# Vendored SQLite 3.54.1 (the DE-2 pinned amalgamation)

This directory is the engine's second pinned, statically linked, reviewed-once
C snapshot (the SDL precedent). It exists so `engine-persist` can keep its
ratified SQLite provider without a registry dependency, under ruling DE-2
(Shape B).

## Provenance

- Release: **SQLite 3.54.1**, released 2026-10-16.
- Source: <https://sqlite.org/2026/sqlite-amalgamation-3540100.zip>
  (the official amalgamation entry on <https://sqlite.org/download.html>).
- The zip's published SHA3-256 (for the zip itself, as listed on the
  download page): `92281c86e2957f9b9305890f9ac04204caa7b677cc868dc326d942689df28e30`.
- `sqlite3.c` SHA3-256, verified at landing against
  <https://www.sqlite.org/releaselog/3_54_1.html>:
  `e2b869d3003b33c942b7dd7063604fbc53553e1b66609570df39b9b7b558ee81`.
- In-file `SQLITE_SOURCE_ID`, verified at landing:
  `2026-10-16 14:45:20 555e07ef33f69a0957d24d8e555b702464a131d6f1607f4c3c1e4551e8e6ca76`.
- Only `sqlite3.c` and `sqlite3.h` were taken from the archive. The shell,
  `sqlite3ext.h`, and all other archive members are deliberately absent.

## The opening gate (CVE-2026-50813)

Verified own-hand before this directory landed:

1. NVD's CVE-2026-50813 record (published 2026-07-08, status "Awaiting
   Analysis") describes an issue "before Fossil check-in 869a51ae84df" in
   the Session Extension changeset concat/changegroup merge path.
2. Upstream check-in <https://sqlite.org/src/info/869a51ae84df> is the
   2026-05-21 trunk fix for a session-module buffer overread on corrupt
   changesets.
3. The 3.54.1 release log records 2026-10-16, roughly five months after the
   fix check-in, with the hashes above. The advisory's affected range is
   *before* the fix check-in; **3.54.1 is not affected**.
4. The ruled C subset contains no session API. This build does not compile
   the session extension (`SQLITE_ENABLE_SESSION` is not defined), and the
   core backup API (`sqlite3_backup_*`) is distinct from the vulnerable
   changeset machinery.

## Review posture

"Reviewed-once" means exactly this: the pinned upstream amalgamation was
hash-verified at landing, and the engine's SQLite oracle runs against it.
It is **not** a line-by-line audit of SQLite's C source. The raw FFI
surface is the separate, small, auditable transcription in
`crates/engine-persist/src/sqlite/compat/ffi.rs` against the in-tree
`sqlite3.h`.