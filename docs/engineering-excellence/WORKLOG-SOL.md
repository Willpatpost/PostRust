# PostRust implementation work log

## 2026-11-29 Eastern time — editor handoff survey

Surveyed clean Windows `main` at `79ffeb104246a96f4293f0c2bee5f15247b49352` against the
November 30 directive, [editor roadmap](../EDITOR-ROADMAP.md), review, seven ratification
blocks, program decisions, idea board, and rig record. The remote matched the local base.
The restore and backup production fixes already landed in `189c755` through [PR #75].

### Acceptance checklist

- [x] **PR 1 — exclusive restore claims.** `backup::restore_backup` uses `create_new`
  for both destinations before copying and releases its first claim if the second fails.
  The legacy backup fixture in `tests/pp_b1_backup.rs` exercises Windows case aliases on a
  case-insensitive volume, an equivalent path, existing destination bytes, a missing
  second parent, SQLite/journal sidecars, and ordinary recovery of the restored pair.
- [x] **PR 1 release companion — bare filenames.** That fixture restores `bare.db` and
  `bare.t1` in a child with an isolated working directory and recovers through
  `SessionCrossing::recover_at`. Bound sets still restore only at their recorded logical root.
- [x] **PR 1 direct acceptance evidence.** Commit `0ca0995` compares both successful
  destination files to the backup payloads before recovery and checks each filesystem
  alias's typed `AlreadyExists` second-claim refusal and cleanup. The existing fixture
  retains the ordinary-recovery, existing-file, bare-filename, and missing-parent checks.
- [x] **PR 2 — ordinary source paths.** `backup::backup_campaign` validates with
  `SqliteMedium::open_read_only`, then opens an existing database without schema creation
  for checkpoint and capture. The current fixture checks that a distinct missing source
  stays absent, an unrelated WAL database retains its bytes, and neither creates a backup
  output. The valid fixture verifies the captured chain and reopens the source.
- [ ] **PR 2 follow-up — stopped on a shipped defect.** Windows reproduction below.
  The remaining evidence also needs typed refusals and explicit checks of the unrelated
  database's populated table, schema, and journal mode.
- [x] **Unix publication companion.** Backup flushes captured artifacts, renames the
  manifest, then flushes the output directory and its parent on Unix. The existing test
  asserts directory call order and a typed final-sync failure. The [engine review] records
  the Ubuntu 24.04 syscall trace for the full sequence.
- [x] **PR 3 scaffold.** `--app new/open/move` exercises `Project::create`, `Project::open`,
  and authored edits from distinct CLI processes. The CLI corpus checks a missing root,
  duplicate creation, second-writer refusal, invalid edits, repeated values, and durable
  crate ID and translation after reopen and bound restore. Bare `--app` prints help.
- [x] **M1 scaffold contract.** The canonical campaign root and crossing provide identity
  and locking. `app/scene.rs` encodes v1 authored ID, name, and translation as deterministic
  content in parent-keyed SQLite revisions. Runtime spine/region state is separate. The
  v1 asset is the implicit built-in crate. Loading an older project with only the runtime
  snapshot supplies the documented starter.
- [ ] **PR 3 and M1 remainder.** Build the desktop New/Open hub and close/relaunch path.
  Keep the terminal commands and headless simulation usable. Finish Recent Projects with
  missing-entry recovery, separate local preferences and Settings, Guides and Quit, the
  authored/runtime/preferences contract, and the two-project and specific writer-refusal
  demonstration. Retain v1 compatibility and measure hub launch, reopen, and save on the
  same reference project.
- [ ] **M2 remainder.** The terminal save/reopen witness is reusable. The renderer and the
  two demo callers already handle retryable out-of-date present. Build the editor room,
  viewport, selection, translation drag/cancel and dirty/save path. Add absolute pointer,
  text and focus input as required. Verify save interruption, stable ID/translation, and
  resumed editing after physical resize, minimize, and restore. Track frame times and
  memory on the reference room.

### Evidence and resume

- `cargo fmt --all -- --check` passed on the base. Windows debug with `crash-test-seams`
  reproduced `cli_corpus` 22/22 and `pp_b1_backup` 16/16. Raw logs live under
  `~/postrust-logs/sol-2026-11-30/`. The prior rig archive independently records the
  Windows release public-API backup battery at 16/16. It has zero ignored cases.
- PR 1 on `ee/editor-restore-destinations` from `79ffeb1` is locally verified. Formatting,
  `cargo clippy -p engine-slice --all-targets -- -D warnings`, and
  `cargo check --workspace --all-targets` passed. The affected test binary was 16/16
  before and after. The full Windows `cargo test -p engine-slice --features
  crash-test-seams` measured 860 passed, 68 ignored, and 91 result lines with no failures,
  matching the recorded base total. Windows release `pp_b1_backup` ran in one process,
  serially with no `SDL_VIDEODRIVER` override, and passed 16/16. None of its cases are
  ignored. No count-pin change. Logs are `pr1-*.log` in the log directory above. Push and
  open the code-bearing PR, then verify all 20 required checks before merging.
- PR 3 is in flight on `ee/editor-hub` from `79ffeb1`, worktree
  `C:\Users\Willp\AppData\Local\Temp\opencode\ee\editor-hub`. It uses the existing
  shell, text overlay, and crossing. The chosen path entry uses SDL text events and paste.
  The pinned SDL wrapper's safe folder picker retains its callback allocation, and New
  needs a path that does not exist yet. The branch remains scoped to New/Open and a
  session that holds one project until Close or Quit. Continue there with disposable
  projects, leaving the PR 2 safety gate open.
- Reference content is in flight in `ee/editor-reference-assets` (linked worktree at
  `C:\Users\Willp\AppData\Local\Temp\opencode\ee\editor-reference-assets`). It uses
  an 8 × 8 m Y-up room, a camera at `[5, 4, 7]`, ID 1 with a bottom-center crate pivot,
  and deterministic original sRGB tiles. The room and textures can be authored before
  the renderer adopts the assets. Keep the dry M2 demonstration independent of the
  rain/ripple comparison, with the existing 320 default and the rig's density control.
- After M1, coordinate M2 with the A06 E-S3/E-S4 staged plan where it serves the roadmap,
  then the unlit scene contract and resident upload-once route needed by the room. Keep the
  occluded-vs-exposed capture harness on its own rig PR. The remaining idea-board items
  follow their recorded start conditions and owner boundaries.

### PR 2 stop record — a missing source aliases the journal lock

On Windows, linked a standalone API probe against the existing `engine-slice` debug
library with `rustc`. In a fresh disposable directory, the database (`campaign.t1.lock`),
journal (`campaign.t1`), and output (`backup-set`) started absent. `backup_campaign`
returned `BackupError::Medium(MediumError::Sqlite { op: "open read-only", .. })`. The
database pathname then existed as a zero-byte regular file. The journal and backup output
were still absent. The probe removed its own file and directory, then exited 101 on the
assertion that the database must stay absent. Probe source and transcript are
`backup-source-lock-alias.rs` and `backup-source-lock-alias-repro.log` in the log directory
above. This required no concurrent filesystem activity.

`backup::backup_campaign` resolves the active journal and takes its lock before opening
the source read-only. `JournalGuard::try_acquire` creates the sidecar at the supplied
database pathname in this case. Dropping the guard unlocks the rendezvous file and keeps
its name. PR 2 stopped at reproduction. No PR 2 branch or fix exists. Resume from the
landed `main` with this public-API witness, preserve the held-lock validation and typed
contention for valid campaigns, and verify the read-only boundary before sidecar creation.
Until the witness passes, the source-path acceptance row for valuable data remains open.

[PR #75]: https://github.com/Willpatpost/PostRust/pull/75
[engine review]: ../ENGINE-REVIEW-2026-11-29.md#fixes-and-verification
