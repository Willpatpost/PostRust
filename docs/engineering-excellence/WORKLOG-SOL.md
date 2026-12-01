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
- [x] **PR 3 desktop acceptance.** New and Open are reachable from the desktop hub.
  Two Windows release processes demonstrated creation, close and reopen with the same
  authored ID and edited transform. Terminal and headless commands stay available.
- [ ] **M1 remainder.** Land Recent Projects with missing-entry recovery, separate local
  preferences and Settings, Guides, the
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
  ignored. No count-pin change. Logs are `pr1-*.log` in the log directory above.
  [PR #82] merged at `6f0f563` after all 20 required contexts passed on exact head
  `9c780ed` in [run 46354496462]. The Windows temp directory was verified case-insensitive.
- PR 3 is in flight on `ee/editor-hub` from `79ffeb1`, worktree
  `C:\Users\Willp\AppData\Local\Temp\opencode\ee\editor-hub`. It uses the existing
  shell, text overlay, and crossing. The chosen path entry uses SDL text events and paste.
  The pinned SDL wrapper's safe folder picker retains its callback allocation, and New
  needs a path that does not exist yet. The branch remains scoped to New/Open and a
  session that holds one project until Close or Quit. Continue there with disposable
  projects, leaving the PR 2 safety gate open.
- The reference content is authored at `1f9aed5` and pushed in `ee/editor-reference-assets`
  (linked worktree at
  `C:\Users\Willp\AppData\Local\Temp\opencode\ee\editor-reference-assets`). It uses
  an 8 × 8 m Y-up room, a camera at `[5, 4, 7]`, ID 1 with a bottom-center crate pivot,
  and original 64 × 64 sRGB concrete and crate-wood tiles. Both byte-regeneration checks
  passed, and all eight crate corners are visible at the start and edit positions.
  Apply the asset commit when M2 consumes it. The in-asset walkthrough keeps the dry M2
  scene and the rain/ripple comparison separate and preserves the existing 320 default.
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

### PR 3 implementation and verification

`97d8f5e` adds the SDL/Vulkan desktop front door under `--app` with New Project,
Open Project, Close Project, and Quit. It preserves the terminal helpers and their
SQLite headless availability. The UI keeps a refused path editable, accepts text and
paste in event order, and keeps one bound campaign open until close or quit. Unicode
paths are stored exactly and shown with escapes where the existing ASCII atlas has no
glyph. The contender gets an actionable writer-lock refusal.

- Windows formatting, touched-crate Clippy and full batteries, workspace all-targets,
  and the E10 headless graph/check/tests passed on the implementation commit. The E10
  fingerprint parity was `6504123a47cab66f` / `937bd3b6f56f07e0`. Logs are
  `hub-final-*.log`. After the base update, formatting and workspace checks passed
  again. The 300-tick SQLite headless simulation executed 45,717 events and reproduced
  `5591d3eb05643e78` / `9d90cb3bbd45b032` in `pr3-headless-sim.log`.
- Windows heavy g1 measured 511 passed, 47 ignored, 57 summaries. The only count move
  was the engine-slice lib from 190 to 191. The pin companion `4d16051` records
  (510 + 1 = 511) in g1 and (860 + 1 = 861) in the heavy sum. The count-gate selftest
  passed. Shell input dispatch and the CLI corpus retained their counts.
- Windows release on the RTX 5070 Ti, driver 617.42, passed serial physical
  `render_glyph_atlas` 1/1 and `render_lifecycle_faults` 10/10 without an SDL driver
  override, one battery per process. The attempted physical run of
  `render_scene_separation` stopped at its mandatory software-Vulkan/offscreen
  precondition before it rendered. The existing Ubuntu CI leg owns that smoke.
- In the release GUI, created a disposable Unicode project, saw object 1 at the
  starter transform, and proved a second process got the writer-lock correction.
  Quit exited successfully. A terminal move saved object 1 at `[3.5, 0.0, -2.0]`.
  A second GUI process opened the same path and displayed that ID and transform.
  Close Project returned to the hub and Quit exited successfully. Rig and walkthrough
  logs are `pr3-rig-*.log`.
- The PR 3 branch is `ee/editor-hub`, now based on the landed restore verification.
  Open the code-bearing PR and require all 20 exact-head checks before merging.
  M1 is staged on `ee/editor-m1` in the corresponding linked worktree under
  `C:\Users\Willp\AppData\Local\Temp\opencode\ee`. At `23e81d6` it wires local
  preferences, recent projects and missing-entry recovery, Settings, Guides, and the
  second-project exit witness. Its full Windows battery passed with 866 passed,
  68 ignored and 91 result lines. Reconcile it onto landed PR 3 before its own pin
  companion, physical walkthrough, and CI. The standalone preference preparation is
  `dde0c3b` on `ee/editor-local-preferences`.

### A06 history and M2 follow-through

Both A06 follow-ups are ancestors of the handoff SHA. E-S3 merged at `fcecedd` and
removed the public moved-symbol shim while keeping root paths stable. The retained
`engine-renderer/src/animation.rs` owns GPU pose packing and private aliases. E-S4
merged at `915e09c`. Restore the archived evidence with
`git show 915e09c:docs/engineering-excellence/FOOTPRINT.md`. The historical Linux
standalone consumer measured eight crates including the consumer and reproduced
`2_694_074_108_253_436_588` in both profiles. The current Windows workspace tree
enumerated engine-animation plus the six bytemuck-chain crates, and the animation tests
passed 38/38, including the digest pin. Their logs are `a06-current-*.log`.

For M2, attach the admitted unlit room's immutable vertices via an upload-once,
device-local buffer retained through swapchain/pipeline replacement. The existing
region shader and depth/camera order are the comparison path. The authored room has
144 static vertices, or 3,456 bytes per frame to remove from dynamic uploads. Compare
fixed-camera pixels and upload counts before and after attach and replacement. Then
adopt the same resident path for E8 with its ordered box/body/cover/marking/VFX draws
preserved. The full encounter comparator is 546 vertices, or 13,104 bytes per frame.
Keep the mixed texture-filtering case gated on material sampler support and its
GPU witness. M2 still needs the viewport edit, interrupted-save and physical resize
demonstrations. The capture-surface comparison remains a separate rig lane.

[PR #75]: https://github.com/Willpatpost/PostRust/pull/75
[PR #82]: https://github.com/Willpatpost/PostRust/pull/82
[run 46354496462]: https://github.com/Willpatpost/PostRust/actions/runs/46354496462
[engine review]: ../ENGINE-REVIEW-2026-11-29.md#fixes-and-verification

## 2026-11-30 overnight (UTC) — the overnight seat relay: orchestrator-review-15 (glm-5.3-w4a8, base `a76b5ba`) → orchestrator-review-16 (glm-5.3-w4a8, lease epoch 16, from main `0fdf9a7`/`d578750`) → orchestrator-review-17 (glm-5.3-w4a8, lease epoch 17, from main `9cece6d` — the P3 wave)

Working the owner's evening sign-off directive (`OVERNIGHT-DIRECTIVE-2026-11-30.md`, the
campaign logs). Morning summary first; dated entries below; the owner decision list is
the pre-ratification ledger (`docs/nov29audit-pre-ratifications.md`, branch
`nov29audit-pre-rat` @ `05d98e7`) plus the named rig legs.

**Morning summary (final, maintained through the night):**
- **Landed tonight (every PR 20/20 green, seat-verified w/ teeth + composed-MEASURED
  pins):** the overnight directive's items 1-5 are ALL DONE — #88 (item 1: the PR-2
  source-validation fix), #90 (item 2: the `s6_soak` store-open journal_mode race
  closed at the source), #89 + #91 + #94 (item 3: M2 stages A/B/C — the editor-room
  viewport, the shell input extensions, the interactive durable edit; M2's CPU half
  COMPLETE, the rig legs named below), #93 (item 5: IDEA-BOARD §3.1, the unlit-material
  kind + the E8 resident upload-once route, with two CI correctives root-caused from
  run logs); item 4 (the A06 remainder) verified + skipped at 06:00Z; #85 (the M2
  reference room), #87 (the scratch-nonce flake fix), #86 (the repo-root AGENTS.md
  law, owner-authored).
- **The nov29audit engagement's P2 PHASE IS COMPLETE — ALL TWELVE P2s LANDED:**
  #92 (DOCS-01 rust-cache phantom workspace — the wall-clock WIN MEASURED: macOS
  whole-battery 9m10s→5m04s −45%, windows heavy −25-35%, ubuntu g2/g3 −35%), #95
  (order 1: PERSIST-01 + SLICE-01), #96 (order 2: RENDER-01 + RENDER-02), #97 (order
  3: CORE-01 + CORE-02), #98 (DOCS-04, the selftest's tree-side enumeration), #99
  (order 5: SHELL-01), #100 (orders 6-7: PERSIST-02 narrow + DOCS-03 + DOCS-02). The
  register (`docs/nov29audit` branch) carries the full per-finding record + the P3
  runway.
- **The nov29audit P3 waves 1+2 are COMPLETE — 16 of 33 landed** (every PR 20/20
  green, seat-verified w/ teeth + composed-MEASURED pins): #101 (na6: CORE-06/04/07 +
  RENDER-06, the input-edge guards), #102 (na8: SLICE-02/03/04, the anchor-coverage
  cost), #103 (na7: PERSIST-03/04/05, the maintenance-walk I/O — the reclaim walk
  77×; plus the #102 stray-log cleanup), #104 (na11: CORE-03/05 — the blocked-index
  102.9 µs→189 ns/query FLAT at 10k parked + the per-frame crowd tick
  (192,135,168)→(0,0) allocations), #105 (na10: SLICE-05/06 — the event-log bound w/
  the folded fingerprint length, all four D5 digests UNMOVED), #106 (na9:
  PERSIST-06/07 — the rotation batch, the 4096-tx rotation 18.05 s→0.996 s on the
  real disk, 18.1×). TWO OWNER-RATIFICATION items filed on the register
  (PERSIST-03's witness-form waiver + SLICE-05's fold-vs-field paragraph).
- **Waves 3–4 (landed through this PR):** #107 (na12: PERSIST-08/09 — the persist
  API residuals), #108 (na13: RENDER-03/04/05/08 — the renderer truth pass),
  #109 (na14: SHELL-02/04 — the shell edge pair; **wave 3 complete**), #110
  (na16: RENDER-09 — the src/vulkan SAFETY pass, comments-only, no pin
  movement), **this PR** (na15: RENDER-07 the cohort-gated would-reuse digest +
  the docs batch DOCS-05/06/07/08/10) — every PR 20/20 green, seat-verified w/
  teeth + composed-MEASURED pins. **P3 scoreboard: 32 of 33 complete (SHELL-03
  landed #112 — na17, the dangling-citation recoverability pass); remaining:
  DOCS-09 (owner-confirm-first, never landed unconfirmed).** TWO
  OWNER-RATIFICATION items ride the na15 landing's register row (DOCS-05's
  ENTRY_DOCS inventory edit + DOCS-06's future-side-branch push-CI rule),
  beside the two filed at wave 2 (PERSIST-03's witness-form waiver +
  SLICE-05's fold-vs-field paragraph).
- **The nov29audit P4 wave 1 is COMPLETE — 38 of 64 landed through this PR**
  (every PR 20/20 green, seat-verified w/ teeth + composed-MEASURED pins):
  #113 (na20: RENDER-10..19, the renderer truth pass — renderer 394 both legs
  + release 394/9), #114 (na19: CORE-08..13 — core 708/2/25, Darwin 645),
  #115 (na18: PERSIST-10..15,17 — persist 913/910/860 + local-only
  820/667/12/153), #116 (na21: the benchmark.rs citation remainder,
  count-neutral), #117 (na22: SLICE-07..18 + SHELL-23, the slice batch —
  heavy g1 552, sum 909; LANDED). PERSIST-16 held for its own incremental
  lane (SLICE-14 owns tests/common); wave 2 in flight (na23-r2: SHELL-05..14,
  24..27 + the build/CI surface + the DOCS-11..18 riders). After those the
  engagement is at its owner-gated ceiling: DOCS-09 + the na15 ratification
  items on the decision list.
- **P4 scoreboard RECOUNTED at this landing (per-finding, from the audit's
  own tables): the roster is 64 = persist 8 + slice 12 + core 6 + renderer
  10 + shell/build 20 + docs 8; closed through #117 = 36 (na18 7 + na19 6 +
  na20 10 + na22 13) — the prior chain's "38 of 64" carried +2 (the na21
  SHELL-03 remainder is P3 material, and the wave-2 opening arithmetic
  pre-counted one); THIS PR (na23) closes 27 more (SHELL-05 superseded with
  commit evidence + 18 actioned shell findings + the 6 build items +
  DOCS-11..18) → **63 of 64**; na24 (PERSIST-16, returned and verified)
  completes the roster at 64.**
- **Deliberately not done:** rig-device legs (no GPU on this workspace — the E8
  fixed-camera compare, M2's physical resize/minimize/restore demonstration, the
  physical focus-loss demos, every GPU-gated battery stay owner-rig); **DOCS-09** (the
  CI `concurrency:` group) is audit-marked owner-confirm-first — recorded on the
  decision list, NOT landed unconfirmed; the P5 §4 parked boundaries;
  scripting/physics (the FUTURE-SCRIPTING-AND-DEPS gates).
- **Owner decision list (confirm-or-overrule):** every nov29audit P2 fix tonight cites
  the pre-ratification file (`docs/nov29audit-pre-ratifications.md`, branch
  `nov29audit-pre-rat` @ `05d98e7`) — each exercised item appears in the dated
  entries; the three recorded residuals (the `build_anchor` npc arm, the `--app`
  flag-shaped values [verified seat-side], the instance-specific store-create bytes
  ~651 @ 8101); the three load-flaky failures (t09 slope `46366469854` / macOS audio
  `46383671692` / Windows exclusion `46400506576` — the last rerun-GREEN 10:53Z,
  single occurrence, no recurrence; a recurrence in any of them makes it a new audit
  item); DOCS-09 (owner confirm first); the M2 + per-lane rig legs due.

### Dated entries

- **05:31Z** — seat opened per the directive; STEP 0 reconcile: lease → OVERNIGHT SEAT;
  the AGENTS.md law read + internalized; WORKLOG-SOL / EDITOR-ROADMAP / NEXT-STEPS /
  the seven RATIFIED decision blocks read.
- **05:41–05:53Z** — PR #86 made protection-fresh (`129221c`) and merged (main
  `a76b5ba`); #85/#87 freshness-merged; **PR #85 merged on 20/20** (`a92b28a` — the
  reference room: layout.json's four static boxes + crate + camera, both 64×64 sRGB
  tiles, the regeneration script; textures defer to the lit-material integration).
- **06:00Z** — **queue item 4 (A06 remainder) VERIFIED + SKIPPED**: E-S3 `fcecedd`
  (public shim removal) and E-S4 `915e09c` (B15 re-measure) are ancestors of main;
  `engine-renderer/src/animation.rs` retains the GPU pose packing
  (`repack_poses*`/`ensure_pose_capacity`/`verify_pose_generation`); `engine-animation`
  38/38 incl. the pose digest pin green in every CI tests-shard core leg tonight. No
  remainder; nothing for M2 to want.
- **06:15Z** — **queue item 1 LANDED (this PR): the PR-2 source-validation fix.**
  Lane `ee/pr2-source-validation` @ `439a489` (witness `ad0efb8` RED → fix `bbe6b2d` →
  evidence `439a489`), seat-verified against the tree: the stop record's witness
  reproduced public-API (the database pathname = the journal's `<journal>.lock`
  sidecar — RED at the base on both arms: the refusal came from the guard's own
  zero-byte alias, `op "verify journal_mode"` on Linux vs the probe's
  `op "open read-only"` on Windows, the same ordering defect); the fix moves the
  read-only open + chain validation BEFORE `JournalGuard::try_acquire` (no sidecar
  until the source is proven; held-lock Quiescence contention, pointer refusals, and
  the racing-writer oracle preserved; the valid path byte-identical — store.db
  1,003,520 B + journal.t1 55,127 B, 0 differing bytes, only `captured_at_nanos`
  differs in the MANIFEST). Evidence: the unrelated populated WAL database refuses
  TYPED (`op "read meta row"`) with its bytes, schema text, 3-row table, and journal
  mode read back through SQLite and standing untouched, no sidecar, no output. Gates
  seat-rerun: fmt 0, clippy `-D warnings` 0, pp_b1_backup **17/17** (16+1), pp_b3_rotation
  14/14, cli_corpus 22/22 (lane), workspace all-targets check 0. **Pin companion (this
  commit): heavy g1 expected 516→517** (MEASURED at `439a489`, the workflow awk
  verbatim, zero failures — `reports/pr2-heavy-g1-439a489.log` in the campaign logs),
  aggregate 866→867, selftest literals + header moved and **all selftest cases green**
  (the doctored-sum control bites at 868≠867). This closes the roadmap's "use backup
  on valuable data" release-decision row's last open witness.
- **06:50Z** — **queue item 3 stage A LANDED (this PR): the M2 editor-room viewport.**
  Lane `ee/m2-editor-room` @ `fb7ca37` (witness `de8a8f3` compile-RED → impl), seat-verified
  against the tree: the room = an attach-once `SceneDescription` (four layout-order full
  boxes = 144 static vertices, one concrete draw range, floor-top ground receiver named
  honestly for the dry viewport, procedural albedo standing in until the lit-material
  lane); the crate = a per-frame world layer (`push_box`'s 36-vertex box from local
  bounds + the current authored translation — rendering and selection share the
  contract); the camera = the layout pose (eye [5,4,7], target [0,0.5,0], 50° vfov);
  unlit = `light_color` 0 / `ambient` 1 (the lit equation collapses to exact albedo —
  test-pinned); dry = light-only `SceneFrame`. NO renderer change needed (consumed via
  the public `attach_scene`/`submit_frame` API — nothing to flag). Seat teeth: the
  witness compile-RED reproduced (50 errors at `de8a8f3`), battery 10/10 + lib 206/196+10,
  fmt/clippy/workspace-check 0, the no-default E10 composition check green. **The M2
  restart check reproduced by the seat in separate processes**: `--app new` →
  `--app move 1 1.25 0 -1.5` → `--app open` recovers `object 1 "Crate" at
  [1.25, 0.0, -1.5]` (stable ID + translation across restart — the exit demo's CPU half;
  the physical resize/minimize/restore half is the owner-rig remainder, as is any
  GPU-gated room battery). **Pin companion (this commit): heavy g1 expected 517→527**
  (the lane measured 526/47/57 at its `a92b28a` base with the workflow awk — log
  `reports/m2a-heavy-g1-fb7ca37.log`; composed with PR #88's measured +1 on the merged
  tree; the PR CI run confirms), aggregate 867→877, selftest literals moved, all cases
  green. Remainders: `crate_world_bounds`/`ray_hits_crate` test-pinned awaiting stage
  B's pointer ray (`expect(dead_code)` fails the build once used — the honest hand-off);
  the hub-internal save wiring is stage C.
- **07:05Z** — **queue item 2 LANDED (this PR): the s6 store-open journal_mode race.**
  Lane `ee/s6-store-open-race` @ `1fed33e` (witnesses `99c5433` RED → fix), seat-verified
  against the tree: the mechanism MEASURED (the rollback→WAL transition's EXCLUSIVE-lock
  acquisition bypasses SQLite's busy handler — the deadlock carve-out — so the founding
  open lost the race to the s6_soak anchor-poll probe on a fresh database, CI run
  46350118056); the fix = a deadline-capped retry around the transition in
  `configure_writable` (per-attempt busy wait ZERO — the asymmetry that resolves two
  racing founding opens; budget = the configured busy timeout; 10ms cadence, the journal
  lock handoff's own shape), the session busy timeout restored post-transition, and a
  lock persisting past the deadline = the TYPED `Contention` refusal — never a hang,
  never unbounded, never success. Seat teeth: both witnesses RED at `99c5433`
  (deterministic, 0.00s, the exact CI error shape via a channel-ordered competing
  `BEGIN IMMEDIATE` connection) → GREEN at the tip (0.42s/0.17s); fmt/clippy 0;
  s6_soak 34/34 spot (the lane ran 6x consecutive). **Pin companion (this commit):
  tests-shard persist 887→889 Linux / 884→886 Darwin / 834→836 Windows** (SEAT-measured
  889/0/14 with the workflow awk verbatim — `logs/s6race-persist-1fed33e.log` in the
  campaign logs; the +2 witnesses are platform-uniform), the local-only exclusion map
  149→151 (Linux) / 148→150, the selftest aggregate 1937→1939 with its persist-pin
  literals moved — all selftest cases green. No fingerprint/save byte moved. The CI
  run 46350118056's root cause is now closed at the source.
- **07:15Z** — **queue item 3 stage B LANDED (this PR): the M2 shell input extensions.**
  Lane `ee/m2-shell-input` @ `78615b8` (witnesses `c0e8eee` compile-RED → impl),
  seat-verified against the tree: the four roadmap-named intents in
  `engine-shell/src/input.rs` — **absolute pointer position** (every positioned event's
  window coordinates, carried across polls, never clamped — a drag beyond the viewport
  keeps honest coordinates; the consumer converts through its own extent/logical ratio),
  **text entry** (SDL text-input events accumulate in event order, drain per poll,
  beside the hub's raw-event path), **focus ownership** (the `FocusOwner` token —
  exclusive, transferable, consumer-minted; the shell arbitrates, never interprets;
  displacing an owner abandons its pending interaction), and **cancellation** (one
  exactly-once cancel edge per aborted interaction — fresh Esc, focus loss,
  minimization, or focus transfer; focus loss and minimization also discard pending
  text exactly as they discard unconsumed look deltas). Seat teeth: compile-RED
  reproduced (58 errors at `c0e8eee`); the 8 witnesses green (six lib + two pump);
  fmt/clippy/workspace 0; the hub compiles unchanged (`cargo check -p engine-slice` 0);
  fixed-order dispatch unchanged, no fingerprint/save byte moved. **Pin companion (this
  commit): tests-shard core 679→687** (MEASURED 687/2/25 at `78615b8`, the workflow awk
  verbatim; the Darwin leg unchanged at 626 — engine-shell does not run under the
  default macOS harness), the selftest aggregate 1939→1947 — all selftest cases green.
  Remainders: stage C needs three one-line `ShellApp` passthroughs in `app.rs` to DRIVE
  `set_focus_owner`/`begin_interaction`/`end_interaction` (the READ side is fully
  pump-delivered now); the physical focus-loss/beyond-viewport/resize legs are the
  owner-rig remainder (CPU-side simulations landed).

- **07:21–07:35Z (orchestrator-review-16)** — seat rotated in at the wave-clean
  boundary (lease epoch 16; the epoch-15 seat's timer retired, one heartbeat re-armed).
  PR #91 merged by the seat's watcher on 20/20 green (`d578750`); the post-#90 main run
  `46371512093` verified SUCCESS. Lanes dispatched from the settled main: `ee/
  m2c-interactive-edit` (M2 stage C) and `ee/na1-durable-input-bounds` (nov29audit
  order 1, PERSIST-01 + SLICE-01 per the pre-ratifications); the engagement register
  opened on `docs/nov29audit` (`30aa7c3` — all twelve P2s reconciled against the
  current tree, none settled by the evening landings). The unexplained failed main run
  `46366469854` @ `d02e3f1` root-caused: the documented load-flaky spine class (t09
  slope measurement wobble, macOS core only, rerun-green on the next main run) — no
  action, recorded.
- **07:35Z (orchestrator-review-16) — this PR: nov29audit DOCS-01, the rust-cache
  phantom workspace (P2, order 4, pre-ratified).** CONFIRMED FIRST from the live run
  log (`46371512093` @ `0fdf9a7`): the macos-15 ARM64 job's Rust build cache step
  prints `workspaces: engine -> target`, throws the action's cleanup error trace, and
  "restores" a **778-byte** cache (vs 203–447 MB on the correctly-configured jobs) —
  `engine/` does not exist at the repo root, so cargo artifacts were never cached or
  restored on 7 of 20 runners (full dependency rebuild incl. vendored SDL3 cmake each
  run, and Cargo.lock/Cargo.toml dropped out of those jobs' cache keys). The fix: the
  `with: workspaces:` input deleted in both affected jobs (macos-15 ARM64 + the
  heavy-shard matrix) — the default repo-root workspace applies, matching the three
  healthy jobs; the macos stanza's design comment corrected to the current truth (it
  claimed "identical configuration as the matrix job" while carrying the divergent
  input). Count-gate selftest green at the changed tree (all cases). **Before-band
  recorded for the morning comparison** (run `46371595829`, all-cold as always on
  these jobs): heavy g1/g2/g3 ubuntu 3m48s/2m35s/2m55s, windows 5m18s/4m45s/3m59s,
  macos-15 ARM64 (the whole 79-target battery) 9m10s. The fix's own PR run stays cold
  (as before); the **second** run onward restores warm — the wall-clock drop lands in
  the runs after the merge and goes to the morning report. No Rust changes, no pin
  movement (the cache never affects test execution).

- **07:25–07:49Z (orchestrator-review-16) — queue item 5 LANDED (this PR): IDEA-BOARD
  §3.1, the unlit-material scene-contract kind + the E8 resident upload-once route.**
  Lane `ee/s31-unlit-resident` @ `870738e` (witness `80c1bb5` compile-RED → impl),
  base `ba08daf`, freshness-merged with main through `bb89a5a` (#90/#91/#92 — clean
  auto-merge, no overlap). Seat verification against the tree: **diff read complete**
  (12 files +1340/−451: the `RegionStatics` kind with the full typed admission beside
  every other kind; the context-held device-local route — the corner/skinned retention
  precedent, atomic install, fence-drained replacement, teardown release; the resident
  draw in the region branch; both consumers switched; the deleted stage-A lit route's
  four tests each carried into stronger region forms — the battery holds 10/10, the
  layout-oracle drift gate now EXPLICIT; `hub.rs`/`render_encounter.rs` beyond the
  brief's named files = the named consumers' own wiring, scrutinized). **Teeth x2
  seat-run**: the route neutralized (legacy interleaved assembly restored) → the
  upload-count witness RED at exactly `left: 3660, right: 3336`; the admission's
  alignment check neutralized → BOTH ragged-refusal tests RED; restored green.
  **Gates seat-run**: fmt 0, clippy 0, the fingerprint selftest double-run
  byte-identical (pinned values), save pins green in g1. **Measurements seat-run with
  the workflow's own awk (every one exact)**: renderer debug 375/0/9 + release
  375/0/9 (371+4, platform-uniform, BOTH shards per AUDIT-5), heavy g1 527/47/57
  (the A/B device phase MERGED into the existing framebuffer test — see the
  corrective below; passed/results unchanged), heavy g3 249/7/20 (encounter_static_range
  4→7). **The measured prize**: the encounter's statics 13,104 bytes/frame → 0 (uploaded
  once at attach; full frame 104,112 → 91,008; base-only 12,096 → 4,320), the M2 room
  3,456 once (the stage-A latent defect — the crate never drew on the corner path —
  fixed by the unification). **Pin companion (this commit)**: tests-shard renderer
  371→375 + renderer-release 371→375 + heavy g3 246→249; the selftest aggregate
  1947→1951, the heavy sum 877→880 / ignored 68 unchanged — all selftest cases green.
  **Remainders (owner)**: the E8 fixed-camera pixel
  compare + GPU frame-time percentiles (§1 row 16 — the rig half; the CI half = the
  A/B lavapipe phase on this PR's run); the lit-material integration's route choice
  (facet-shaded concrete stand-in today); base-only reference frames now draw the
  markings (recorded, the resident range attaches whole).

- **08:05–08:20Z (orchestrator-review-16) — the PR #93 CI corrective (this commit):
  the A/B device gate's SDL thread race.** The first PR run `46376751265` failed
  19/20 (the `ubuntu-latest` job's enforced Linux Vulkan step):
  `the_resident_statics_render_pixel_identical_to_the_batch_path` panicked at SDL
  initialization — `Cannot initialize Sdl from a thread other than the main thread`.
  Root cause (from the vendored sdl3 0.20.0 wrapper's source, `sdl.rs:71-84`): the
  FIRST `Sdl::init()` in a process declares ITS thread "main" via a thread-local +
  a global flag; every OTHER thread's init errors. The lane had added a SECOND
  SDL-initializing test to the `render_encounter` binary — on CI's default
  multi-threaded harness the two tests race and the loser fails — violating the
  repo's own documented rule ("ONE `#[ignore]d Vulkan framebuffer regression" per
  binary; the render_orientation precedent merged the H4/H5 proof into the existing
  test for exactly this reason). The lane could not have caught it locally (no
  Vulkan ICD on the pod — the A/B never ran there; the seat's local verification
  shared that blind spot). **The corrective**: the A/B merged into
  `encounter_camera_weapons_cover_and_resize_reach_pixels` as its final phase
  (`resident_statics_ab_compare(&mut app)` — the caller's window, one SDL init per
  process thread, every A/B assertion kept verbatim); the g1 ignored pin reverts to
  47 (one device test, two phases) with the g1 RE-MEASURED 527/47/57 exact at the
  corrected tree; selftest + fmt + clippy green.
- **08:05–08:20Z (orchestrator-review-16) — queue item 3 COMPLETE (this PR): M2 stage C,
  the interactive durable edit.** Lane `ee/m2c-interactive-edit` @ `60c6ff7` (witness
  `1bb06a2` compile-RED, 60 errors → impl), base `d578750`. Seat verification against
  the tree: **diff read complete** (7 files +1324/−41: `app/edit.rs` NEW 693 — the
  selection/drag/cancel/dirty machine, pure CPU, fixed-order, the anchor-derived
  ground-plane drag with the finiteness guard; `viewport.rs` the pointer→ray
  unprojection through the projection's own basis + the `expect(dead_code)` hand-offs
  REMOVED (consumed); `hub.rs` the ProjectScreen{project,edit}, `Action::Save` through
  `Project::move_object`, the m2b ownership drive + the machine stepping before the
  minimized guard; `view.rs` the Save button + dirty indicator; engine-shell's three
  named passthroughs + the `FocusOwner` re-export). **Teeth x2 seat-run**: the cancel
  restore neutralized → 4/8 edit witnesses RED; the anchor derivation swapped for
  accumulation → the no-drift witness RED (A→B→C ≠ A→C); restored green. **Gates
  seat-run**: fmt/clippy 0, lib 218/0, the fingerprint + save selftests byte-identical
  (pinned values), m2b unregressed (36 + 17). **The byte-identity bar's witness
  correction verified seat-side**: two identical `--app new` campaigns differ at
  ~651 bytes from byte ~8101 (per-process iteration order in the create snapshot —
  PRE-EXISTING, invisible to every pin; a candidate nov29-audit item for the morning
  list) — the honest deterministic surface is the scene revision's content object,
  which the witness compares byte-identically across the interactive path vs the
  scaffold twin. **Measurement seat-run with the workflow's own awk — exact**:
  heavy g1 **539/47/57** (527 + 12 = the lib line 206→218 only; platform-uniform;
  tests-shard core UNMOVED — no engine-shell tests). **Pin companion (this commit)**:
  heavy g1 527→539, the heavy sum 880→892 in step (the tests-shard aggregate
  UNMOVED — engine-slice lib tests ride the heavy shard); all selftest cases green,
  MEASURED 539/47/57 again on the freshness-merged tree (the s31 landing moved no
  g1 passed count; the merge's two conflicts — the viewport module doc and the
  hub room declaration — resolved to the region-route truth + the edit-machine
  semantics, verified by the full re-run). **M2's remaining legs (owner)**: the rig session's physical
  focus-loss/beyond-viewport demonstrations + the Windows resize/minimize/restore
  exit-demo leg; the gizmo form (ground-plane XZ) + close-discards-unsaved + the
  M3 selection visual are the morning list's recorded choices.
- **08:10–08:25Z (orchestrator-review-16) — the nov29audit engagement's first landing
  (this PR): order 1, PERSIST-01 + SLICE-01, the durable-input bounds.** Lane
  `ee/na1-durable-input-bounds` @ `ddc17ec` (tests + fix as one commit — the red
  evidence recorded from the unmodified base tree), base `d578750`, per the
  pre-ratified directions. Seat verification against the tree: **diff read complete**
  (6 files: `envelope.rs` the class-once `region < REGION_COUNT` gate in `validate` —
  encode AND decode reject once; `rotation.rs` the use-site typed mirror at the
  classification; `crossing.rs` the npc bound at `envelope_milestones` mirroring
  `DeactivationPlan::restore`'s own check; the b3_matrix fixture regions moved
  in-layout 8→0 — region-orthogonal discriminators, count unmoved 13, NOT a
  weakening; the three corrupt-journal batteries). **Teeth x3 seat-run**: all three
  guards neutralized together → all three witnesses RED, the two panic shapes the
  EXACT audit defects (`index out of bounds: the len is 8 but the index is 8` at the
  rotation classification; `the len is 1000 but the index is 1000` at recovery);
  restored green, no panic in debug or release (the lane's release runs + the seat's
  debug runs). **Gates seat-run**: fmt/clippy 0. **Measurements seat-run with the
  workflow's own awk — exact**: tests-shard persist **890/0/14** (889 + 1, the
  envelope in-module witness), heavy g1 **529/47/57** (527 + 2: crossing +1,
  pp_b3_rotation parent +1); s6_soak 34/34 undisturbed. **Pin companion (this
  commit)**: persist 889→890, heavy g1 →541 composed, the aggregates in step — all
  selftest cases green. **The residual (recorded, NOT fixed — beyond the
  pre-ratified scope)**: the npc arm at `build_anchor` (crossing.rs ~4522) remains
  reachable for a plan-less confirmed corrupt-npc identity over a compacted ledger —
  the same class at a site the audit did not cite; the morning decision list carries
  it with the lane's reachability analysis (a 3-line mirror when ratified).

- **08:44–08:56Z (orchestrator-review-16) — the nov29audit engagement's renderer landing
  (this PR): order 2, RENDER-01 + RENDER-02, the public-path panics.** Lane
  `ee/na3-public-path-panics` @ `2adcbc4` (witnesses `bb35c40` RED committed separately
  → fix `0443a14` → the s31 freshness merge `2adcbc4`, auto-merge zero conflicts —
  the admission path disjoint from `RegionStatics` exactly as briefed), per the
  pre-ratified directions. Seat verification against the tree: **diff read complete**
  (7 files: `population_snapshot.rs` the ONE shared `pose_index_beyond_blocks`
  predicate consumed at all three sites; `scene_description.rs` the per-asset
  texel-size cross-check against the ROLE's planned format, device-free before
  anything is built; `textures.rs` `generate_mip_chain` → `Result` — no assert left
  on any public path; corner.rs's two attach sites; the three witnesses in the
  existing batteries). **Teeth x3 seat-run**: the retain guard neutralized → the
  witness RED (the missing refusal); the texel cross-check neutralized → the
  admission witness RED; the chain byte-check neutralized → the witness RED with a
  downstream panic at textures.rs:412 (the refusal genuinely protects); restored
  green. **Gates seat-run**: fmt/clippy 0. **Measurements seat-run with the
  workflow's own awk — exact at the merged tip**: shard renderer **378/0/9** +
  renderer-release **378/0/9** (375 + 3: lib +1, population_sparse +1,
  color_contract +1; platform-uniform, BOTH shards per AUDIT-5; the s31
  `RegionStatics` battery unregressed inside the merged lib). **Pin companion (this
  commit)**: renderer 375→378 ×2 + the aggregate in step — all selftest cases
  green. **Design note for the morning list**: the shared predicate reports the
  HIGHEST-pose offender (update's refusal can name a different npc than the old
  first-offender when multiple offend — identical accept/reject set, no pinned
  text existed); witness 3's catch_unwind core stays permanently guarding the
  no-assert-panic property.
- **08:15–08:30Z (orchestrator-review-16) — the nov29audit engagement's second landing
  (this PR): order 3, CORE-01 + CORE-02, the exact-arithmetic edges.** Lane
  `ee/na2-exact-arithmetic-edges` @ `9395b8f` (red witnesses `6f44843` committed
  separately → fixes), base `d578750`, per the pre-ratified directions. Seat
  verification against the tree: **diff read complete** (3 files:
  `combat.rs` `saturate_trace_endpoint` — the per-axis sign's `f32::MAX` saturation
  (a pure copysign, libm-free) applied in `resolve_attack_over` + the ±inf-`d`
  out-of-slab guards in `segment_box_hit`; `player.rs` the same guard in
  `segment_aabb_t` mirroring the `d == 0.0` branch; `lib.rs` `sample_pose`'s
  denominator admitted before the division + the alpha clamp — the `sample_into`
  mirror; the comments current-truth at six sites). **Teeth x7 seat-run**: the three
  mechanisms neutralized → ALL SEVEN witnesses RED at the exact defect shapes (the
  invented `Hit { target: 1, distance: 0.0 }` for a behind-origin box reproduced;
  the equal-times `-inf` alpha; the late-first-key backwards extrapolation);
  restored green. **Gates seat-run**: fmt/clippy 0; the determinism digest pins
  byte-identical (the valid-input proof). **Measurement seat-run with the workflow's
  own awk — exact**: tests-shard core **694/2/25** (687 + 7: engine-core lib
  456→460, engine-animation lib 38→41; platform-uniform, macOS inference
  626→633). **Pin companion (this commit)**: core 687→694 + the macOS leg +
  the selftest aggregate in step — all selftest cases green.

- **09:46–09:55Z (orchestrator-review-16) — this PR: nov29audit DOCS-04, the selftest's
  tree-side enumeration (P2, order 4, seat-executed — workflow + selftest are seat
  ownership).** The audit's finding: bc11 made the Linux/Windows heavy commands run
  ONLY their listed `--test` targets, so a NEW `tests/<name>.rs` binary that no group
  lists would run on the macOS whole-battery leg ALONE — silently, with every
  Linux/Windows pin green (the partition control was one-way:
  adding-without-updating failed, omitting passed; the inventory-guard comment
  asserted the opposite). The fix: the selftest's tree-side enumeration
  (`ls crates/engine-slice/tests/*.rs`, cargo-free — the glob names exactly the 79
  integration binaries) diffed against the three groups' union BOTH ways — every
  tree target listed in exactly one group (79 = 79, the census), every listed
  target present in the tree; negative controls BOTH ways (a doctored workflow
  dropping `playable_world` from g3 leaves its tree target unlisted — the omission
  the old control could not see; a phantom `--test phantom_never_landed` names a
  file the tree does not carry). The workflow's inventory-guard comment corrected
  to the current truth (the five tests-shard crates run automatically; an
  engine-slice binary needs a group listing since bc11). All selftest cases green
  at the changed tree.

- **10:05–10:25Z (orchestrator-review-16) — the nov29audit engagement's SHELL-01
  landing (this PR): order 5, the soak-flag strictness residual.** Lane
  `ee/na4-soak-flag-strictness` @ `08dac5a` (witness `f694a75` RED → fix `dda41d8`
  → two mid-lane freshness merges through #97 and #98, both clean), per the
  pre-ratified direction (E11 OWNER-RATIFIED — a gap in a ratified contract, no
  design choice). Seat verification against the tree: **diff read complete** (3
  files: the ONE shared `value_after` in the lib — the brief said main.rs but the
  lib parser cannot consume a bin helper; the ONE-implementation discipline holds;
  the skip arm's peek-through + the five takes); **teeth seat-run** (the
  flag-shape check neutralized → the corpus witness RED); gates fmt/clippy 0 +
  the selftest green at the final tip (DOCS-04's tree-side enumeration included).
  **Measurement seat-run with the workflow's own awk — exact**: heavy g3
  **250/7/20** at the final tip (249 + 1: cli_corpus 22→23 the only mover; g1
  541/47/57 unmoved). **Pin companion (this commit)**: g3 249→250 + the heavy sum
  894→895 in step. **The recorded residual (verified seat-side, NOT fixed — the
  audit's detailed fix scopes the five soak flags only)**: `--app new
  --no-overlay` creates a project literally named `--no-overlay` (exit 0) — the
  same class at `parse_app`; a 2-line pattern guard when the owner dispatches it.
  Two deliberate text unifications recorded (the missing-value refusals onto the
  plain house shape — no test pinned the rich parentheticals; D-1 "strictness
  unified everywhere").
- **10:25–10:45Z (orchestrator-review-16) — the nov29audit engagement's PERSIST-02
  landing (this PR): order 6 NARROW, the revision-grouped restage; plus the
  engagement's LAST two P2s, DOCS-03 + DOCS-02 (batched here — the last code PR).
  Lane `ee/na5-restage-grouping` @ `0f85e3c` (witness `d4b3508` RED → fix `8221aa6`
  → two mid-lane freshness merges through #97 and #98, both clean), per the
  pre-ratified NARROW direction (the broader redesign stays PARKED per P5 §4).
  Seat verification against the tree: **diff read complete** (residency.rs only —
  `restage_verified_grouped`, the recovery restore's exact shape: BTreeMap grouping
  by confirming revision, one record read + one decode pass per distinct revision,
  the recovery's epoch/claim/refusal semantics, emission in WALK ORDER — the
  grouping moves reads, never the bytes; the three equivalence subtleties each the
  recovery's own semantics on unreachable-by-honest-writers shapes, recorded);
  **teeth seat-run** (the per-row form restored at the call site → the cost witness
  RED at exactly `left: 160, right: 4`); gates fmt/clippy 0 + the selftest green
  (DOCS-04's enumeration included). **Measurements seat-run with the workflow's own
  awk — exact at the final tip**: persist shard **891/0/14** (890 + 1: the lib
  771→772); `residency_cold_differential` **21/21 green** (the equivalence oracle,
  172s); the measured prize: **K=160 identities over R=4 revisions — 4 record
  reads + 5 object reads, was 160 + 161** (the K× → R× collapse the audit priced).
  **Pin companion (this commit)**: persist 890→891 / Darwin 887→888 / Windows
  837→838 + the aggregate in step. **DOCS-03 + DOCS-02 (this commit, the seat's)**:
  the control-plane README's pin snapshot refreshed to the current three-per-crate
  + three-heavy-group + renderer-release topology (1963 / 895 / 378 at this tree,
  naming the five pin-carrying jobs and the macOS legs' own pins) and the
  contributor README's local-run recipe updated to the three per-crate shard
  commands + the heavy-groups note — closing the engagement's last two P2s.

- **10:52–11:45Z (orchestrator-review-17) — THE nov29audit P3 WAVE OPENS (this PR):
  na6, the input-edge guards (CORE-06 + CORE-04 + CORE-07 + RENDER-06, audit orders
  2/3).** Lane `ee/na6-input-edge-guards` @ `2801225` (witness `efc854b` RED 5/1 →
  fix `2801225`; base `9cece6d`, main unmoved through the lane — no freshness
  merge), dispatched per the audit's implementation order (the P2 wave's own
  ordering) at cap 3 with na7/na8. Seat verification against the tree: **diff read
  complete** (3 files +350/-18, all additive — no test weakened, no API removed);
  **teeth x2 seat-run** (the CORE-04 accumulation sanitize reverted → the nan_look
  witness RED at the exact poisoned-buffer shape `0 vs 0.5-bits`; the RENDER-06
  nonfinite arm reverted → the sky witness RED at `[NaN,0,0]`; both restored green,
  tree byte-identical at tip); **gates seat-rerun** fmt 0 / clippy 3 crates
  `-D warnings` 0 / workspace all-targets check 0. **Measurements seat-run with the
  workflow's own awk — ALL THREE EXACT**: tests-shard core **699/2/25** (694+5:
  engine-core lib 460→463, engine-animation lib 41→43), tests-shard renderer
  **379/0/9** + renderer-release **379/0/9** (378+1: engine-renderer lib 298→299 in
  BOTH shards, the AUDIT-5 lesson); Darwin inference 633→638 platform-uniform (pure
  f32/bool, zero cfg gates). The arms: CORE-06 the documented-contract arm (the
  mesh-admission surface lives renderer-side per the census — the compat
  `skin_vertex` carries the admitted wrapper's informative bounded-palette check;
  the renderer-side typed mesh admission is recorded as follow-up material); CORE-04
  `finite_or_zero` at accumulation (the two consumers' own discipline, defense in
  depth preserved — counters unchanged); CORE-07 the composed refusal
  (`with_bounds` validates in `RotatedCollider::new`'s shape + fail-closed
  `StepOutcome::bounds_invalid` before any state mutation — NaN no longer fails
  open, inverted no longer phantom-walls); RENDER-06 the zero-vector arm extended
  to non-finite length (the documented `[0,1,0]` unit — the always-draws pass's
  form of the overlay's nonfinite discipline). **Pin companion (this commit):**
  core 694→699 / Darwin 633→638, renderer 378→379, renderer-release 378→379,
  selftest aggregate 1963→1969 (selftest all green at the changed tree). **The
  morning summary block refreshed to the final night state (this commit)** — the
  #92-era block replaced with the full P2-phase-close + P3-wave-open state above.

- **11:40–11:55Z (orchestrator-review-17) — the P3 wave's second landing (this PR):
  na8, the anchor-coverage cost + the slice edge guards (SLICE-02 + SLICE-03 +
  SLICE-04, audit orders 3/6).** Lane `ee/na8-anchor-coverage-cost` @ `badf82e`
  (witness/fix pairs: `5ddf7b6`→`b5f39d3` SLICE-02, `c6d4126`→`c6f7ab1` SLICE-03,
  `f7db9f1`→`badf82e` SLICE-04; base `9cece6d`), freshness-merged through post-#101
  main as `f79ba97` (zero engine-slice overlap with na6 — the g1/g3 measurements
  re-verified composed at the merge). Seat verification against the tree: **diff
  read complete** (crossing.rs +413, encounter_demo.rs +290/−134 — the `route_shot`
  extraction is verbatim code motion, committed in the witness commit BEFORE the
  fix; tests/encounter_world.rs +108; **engine-persist UNTOUCHED** —
  `apply_durable_span` already existed at base, the brief's stale line reconciled);
  **teeth x3 seat-run** (the span end sabotaged → the end-to-end anchor oracle RED —
  the identity pin protects the production path; `checked_add` reverted to `+=` →
  the overflow witness RED at the debug panic; `checked_sub` reverted → the
  below-base witness RED; all restored green, tree byte-identical at `badf82e`);
  **gates seat-rerun** fmt 0 / clippy engine-slice+engine-persist `-D warnings` 0 /
  workspace all-targets check 0. **Measurements seat-run with the workflow's own
  awk — exact, composed at the merged tip**: heavy g1 **544/47/57** (541+3:
  engine-slice lib 218→221), g3 **251/7/20** (250+1: encounter_world 31→32), g2
  104/14/14 unmoved; heavy sum 895→899. **The measured prize** (recorded, never
  gated): the soak-scale recovery anchor (8 identities × amount 50,000) —
  `build_anchor` median **116.6 ms → 38.5 µs**, the `AwardState` construction
  123.6 ms → 2.77 µs (the per-occurrence path paid `amount` × Vec+sort per
  identity; the aggregate pays one insert — O(1) in amount). The arms: SLICE-02
  `awarded_through(amount)` — one aggregate span (0, amount] per identity, the
  W1 oracle GREEN through the swap (the reference side stays the legacy loop);
  SLICE-03 the CHECKED arm (`InstallIncompatible { "applied-amounts-overflow" }` —
  a saturated sum could forged-match a `u64::MAX` credits snapshot at the
  conservation equality gate; documented in place); SLICE-04 `checked_sub` → the
  refused shape (`impact = None`, the existing `blocked` accounting, an honest
  line — never a clamp). **Pin companion (this commit)**: g1 541→544, g3 250→251,
  the heavy sum 895→899 in step (selftest all green at the changed tree).

- **11:20–12:10Z (orchestrator-review-17) — the P3 wave's third landing (this PR):
  na7, the maintenance-walk I/O cost residuals (PERSIST-03 + PERSIST-04 + PERSIST-05,
  audit order 6) + the #102 stray-log cleanup.** Lane `ee/na7-reclaim-composite-cost`
  @ `1229258` (RED witnesses `eb55bb7` → fix), the seat's PERSIST-03 amendment
  `78c10c1`, freshness-merged through post-#102 main (`c565ef8`). Seat verification
  against the tree: **diff read complete** (5 files +786/−104, exactly the owned set;
  `consequence.rs` untouched); **teeth x2 + the amendment's own** (the `RecordObjects`
  cache bypassed → the read-count witness RED at the 38-vs-18 shape; the `to_vec` copy
  restored → the allocation-census witness RED; the binary-search comparator sabotaged
  → the PERSIST-03 differential RED; all restored, tree byte-identical); **gates
  seat-rerun** fmt 0 / clippy plain + featured `-D warnings` 0 / workspace check 0.
  **Measurements seat-run with the workflow's own awk — exact, composed at the merged
  tip**: persist shard **895/0/14** (891+4). **The landed fixes**: PERSIST-04 the
  lazy per-record `RecordObjects` buffer (each object read ONCE at the exact position
  of the uncached walk's first read — the error surfaces unmoved; 2N+1 → N reads per
  record; the counting-medium witness 38→18 object reads); PERSIST-05 the copy-free
  `verify_chunk_content_identity` (framing probe + hash over the BORROWED slice — the
  8-MiB-class `to_vec` gone; the allocation census 12,194,137 bytes → 0 linear /
  2,640 indexed) + the borrowed `ChunkEntryIndex` (one O(entries) build per manifest,
  O(1) per-chunk lookups at the closure-scale sites; the linear-vs-indexed differential
  green across every refusal class); PERSIST-03 the seat amendment — the lane honestly
  STOPPED at the brief's no-honest-seam clause (a pure function has no countable cost
  observable; every seam invention restructured production for the test), and the seat
  landed it under the law's own bar: `binary_search_by` on the decode-enforced
  ascending-unique index (the `discovery.rs` precedent), the identity differential
  (test-side verbatim linear reference, the na8 W1 pattern — which caught its own
  first corpus bug: the index must be hash-sorted, the decode invariant) + the recorded
  wall-clock (135.076 ms → 1.753 ms at 4096×4096, 77×, the lane's scratch A/B).
  **WITNESS-FORM WAIVER recorded for the owner's morning review** (the register
  carries it): the red COST witness was impossible for this pure function; the bar
  substituted is AGENTS.md priority 5's own (bit-compare differential + measurement).
  Wall-clock (recorded, never gated): the survivor walk 120-record corpus 46.1 ms →
  28.0 ms; the 4096-chunk indexed admission 257.1 ms → 124.4 ms. **The #102 stray-log
  cleanup (this PR)**: the seat's own `git add -A` in the na8 companion caught the
  workflow's relative tee outputs (`tests-heavy-g1/g3.log`, 939+393 lines) — removed
  from the tree + `.gitignore` now covers every workflow tee target (the lesson is in
  the campaign log). **Pin companion (this commit)**: persist 891→895 Linux / 888→892
  Darwin / 838→842 Windows, selftest aggregate 1969→1973 (all cases green).

- **12:20–13:05Z (orchestrator-review-17) — the P3 wave's fourth landing (this PR):
  na11, the per-frame cost residuals (CORE-03 + CORE-05, audit order 6).** Lane
  `ee/na11-perframe-cost` @ `dc0de33` (witness `3c92b2f` RED → fix `dd46b51` → the
  post-#103 freshness merge), seat-verified against the tree: **diff read complete**
  (spine.rs +387, asset.rs +406, the two allocation-census files truth-updated);
  **teeth seat-run** (the production blocked arm reverted to the scan → the
  consult-counter witness RED at `left: 0, right: 64`; restored green, tree clean);
  gates fmt 0 / clippy core+animation `-D warnings` 0 / workspace check 0.
  **Measurements seat-run with the workflow's own awk — exact, composed at the merged
  tip**: tests-shard core **703/2/25** (699+4: engine-core lib 463→465,
  engine-animation lib 43→45); Darwin 638→642. **The landed fixes**: CORE-03 the
  `blocked_index` BTreeSet<(Tick, u64)> at every park/release/requeue site (the
  `held_index` discipline) — `min_pending_due`'s blocked arm O(1): **102.9 µs →
  189 ns per query at 1k parked, 194 ns at 10k (FLAT)**; the `spine_allocations`
  cold pin repinned (18,6880)→(19,7072) from the measured actual WITH the rationale
  in the pin file (the B-tree root node at the spine's first park, +1 event/+192 B)
  — warm UNCHANGED (9,3024): the steady-state park/release allocation-free property
  HOLDS; CORE-05 the `*_into` twins (`sample_into` precedent: clear + refill,
  capacity retained) + the allocating wrappers as delegation forms — the admitted
  crowd tick **(192, 135,168) → (0, 0) allocations** after the first frame, the
  pinned FNV digest riding the twins bit-for-bit (the strongest end-to-end identity
  proof) + the direct bit-identity differential. **Pin companion (this commit)**:
  core 699→703 / Darwin 638→642, selftest aggregate 1973→1977 (all cases green).

- **12:30–13:15Z (orchestrator-review-17) — the P3 wave's fifth landing (this PR):
  na10, the demo-battery residuals (SLICE-05 + SLICE-06).** Lane
  `ee/na10-demo-battery-residuals` @ `f0b3d68` (witness `b2004a1` RED → fix
  `41b8fd9` SLICE-05 → fix `bbfd3c6` SLICE-06 → the post-#103 freshness merge → the
  post-#104 freshness merge), seat-verified against the tree: **diff read complete**
  (the cap + the counter + the ONE `log_event` writer behind both push sites; the
  fold `write_usize(len + dropped)`; the SLICE-06 deletion compiler-witnessed + the
  stale-doc cluster closed at all three sites); **teeth seat-run** (the cap
  neutralized → BOTH SLICE-05 witnesses RED; restored green, tree clean); gates
  fmt/clippy/check 0. **Measurements seat-run with the workflow's own awk — exact,
  composed at the post-#104 merge**: heavy g3 **253/7/20** (251+2:
  `encounter_world` 31→33), g1 544 + g2 104 unmoved. **SLICE-05's arm (the audit's
  primary, ONE owner-ratification item)**: `EVENT_LOG_CAPACITY = 128` (the measured
  corpus max 61 → the next power of two; the D5 pins are the cap's tripwire), the
  NEWEST-window retention (the presentation stream's own end), the saturating
  `dropped_events` counter FOLDED into the fingerprinted length — **measured NO
  repin**: all four pinned D5 scenario digests green at their ORIGINAL literals
  (the fold is the identity when the cap never bites; a test-local verbatim legacy
  oracle pins it permanently); the stalled-consumer battery (4,098 emissions
  through the cap) green. The full decision paragraph (the fold-vs-field trade +
  the capacity arithmetic + both rejected alternatives) is filed verbatim on the
  register for the owner's morning confirm-or-overrule. **SLICE-06**: the dead
  `step_accumulator` + `#[allow(dead_code)]` + both inits deleted; the doc
  substance moved onto the free-look local; the same stale story corrected at
  `step()`'s doc + the scripted-run comment. **Pin companion (this commit)**: g3
  251→253, heavy sum 899→901 in step (selftest all green).

- **12:25–13:35Z (orchestrator-review-17) — the P3 wave's sixth landing (this PR):
  na9, the rotation batch (PERSIST-06 + PERSIST-07, audit order 6).** Lane
  `ee/na9-rotation-batch` @ `cac4385` (witness `cda8d5f` RED x2 → fix `66dce5e` → the
  post-#103 + post-#105 freshness merges), seat-verified against the tree: **diff read
  complete** (rotation.rs +777 incl. the crash-matrix extension; journal.rs's surgical
  `begin/finish_batched_reanchor` seam — the append paths skip ONLY `sync_commit` + the
  `AfterSync` fault check while armed, every capture-phase window + state transition
  verbatim; `SYNC_CENSUS` is cfg(test)-only); **teeth seat-run** (the batched skip
  reverted → the barrier witness RED at the 4-barrier shape; restored green, tree
  clean); gates fmt 0 / clippy plain + featured 0 / workspace check 0. **Measurements
  seat-run with the workflow's own awk — exact, composed at both freshness merges**:
  persist shard **905/0/14** (895+10). The flagged `v2w_f4_bound_lifecycle` first-run
  failure NOT reproduced (18/18 clean seat-run — the load-flake class, recorded).
  **The landed fixes**: PERSIST-06 the probe's decoded answer carries the location —
  the second chain descent + the `.expect` GONE (the descent witness 4 → 3); PERSIST-07
  the batched re-anchor — ONE pre-flip fsync for the whole retained batch (the barrier
  witness 1+K+C → 2; the byte-identity differential green — NO format change; the
  crash matrix extended with THREE real-abort kill/resume twins: death between records
  = inert valid-prefix + converging resume; death post-barrier pre-flip = complete
  durable inert successor; death mid-frame = the inert tail the scan REFUSES — the
  audit's exact claim, teeth-checked by the lane on the mode-2 abort). **The measured
  prize** (recorded, never gated): the 4096-tx rotation — 2.70 s → 0.91 s on the
  scratch overlay (3.0×), **18.05 s → 0.996 s on the real disk (18.1×)** — the
  fsync-per-record cost the audit priced, dominated exactly as claimed on a real
  medium. **Pin companion (this commit)**: persist 895→905 / 892→902 / 842→852,
  selftest aggregate 1977→1987 (all cases green).

- **14:40–14:55Z (orchestrator-review-19) — the P3 wave's seventh landing (this PR,
  wave 3 opens): na12, the persist API residuals (PERSIST-08 + PERSIST-09, audit
  order 6).** Lane `ee/na12-persist-api-residuals` @ `3ed8bc5` (witness `0558dda`
  RED → fixes `4b3cf63`/`3ed8bc5`; base `3cbcde6`, origin/main unmoved — no
  freshness merge), seat-verified against the tree: **diff read complete**
  (journal.rs doc-lines + the `#[doc(hidden)]` attribute ONLY; worker_stats.rs the
  two `.expect`→`unwrap_or_else(|poison| poison.into_inner())` swaps + the poison
  battery); the PERSIST-08 no-production-caller claim grep-verified (only the
  colocated inert-tail test at `journal.rs:4336` — `pipeline.rs` rides the indexed
  `transaction_position` family); **teeth seat-run** (the fix reverted in place →
  the poison witness RED at the same `worker_stats.rs:393` PoisonError shape;
  restored green, tree clean); gates fmt 0 / clippy 0 / workspace check 0.
  **Measurements seat-run with the workflow's own awk — exact**: persist shard
  **906/0/14** (905+1, platform-uniform — the poison battery carries no cfg gates);
  local-only plain **813** / nodefault **662**, both gated literals (excluded 151 /
  12 result lines) HOLD. **The landed fixes**: PERSIST-09 the stats lock recovers
  poison, never propagates it (the observability class must not AMPLIFY a reader's
  failure into the worker's recording path — the guarded state is plain counters);
  PERSIST-08 arm (b) — `identity_status` hidden for its O(committed × envelopes)
  scan cost (measured at the audit base: ~46 µs median for ONE query at 256×16,
  ~139× the indexed lookup; the A/B recorded in the lane report), the cost note
  naming the indexed `TransactionId` family + the earning rule for a future map
  (the AGENTS.md lightweight-source law: the map buys K×M-entry residency +
  admission-site writes for a caller that does not exist today). **Pin companion
  (this commit)**: persist 905→906 / 892→903 / 842→853, selftest aggregate
  1987→1988 (all cases green); the morning-summary block refreshed to the
  wave-2-complete state.

- **15:10–15:11Z (orchestrator-review-19) — the P3 wave's eighth landing (this PR):
  na13, the renderer truth pass (RENDER-03 + RENDER-04 + RENDER-05 + RENDER-08).**
  Lane `ee/na13-renderer-truth` @ `99dc5c7` (witnesses `e122bc3`/`bbe4fc6` RED →
  fixes `79f3cf0`/`e43db92`/`e50365a`/`99dc5c7` → the post-#107 freshness merge
  `0c8c0c3`), seat-verified against the tree: **diff read complete** (6 files; the
  negotiated pick extracted pure into `config::negotiate_depth_format`, the
  healthy-path value byte-identical for any device supporting ≥1 format; selection
  fail-closed `Result<Option<..>>` threading all four swallowed queries; the
  manifest truth doc-only; the SAFETY comments name the ctx-outlives-self invariant
  AND the destruction-order guarantor); **teeth seat-run x2** (the refusal
  neutralized to the pre-fix unchecked D16 → the matrix battery RED; the
  DeviceSelection Display flattened to the NoDevice masquerade → the witness RED;
  both restored, tree clean); gates fmt 0 / clippy 0 / workspace check 0.
  **Measurements seat-run with the workflow's own awk — exact, composed at the
  freshness merge**: renderer shard **382/0/9** on BOTH the tests-shard and
  renderer-release legs (379+3 platform-uniform). **The landed fixes**: RENDER-03
  the none-supported depth refusal is typed (`RendererError::NoDepthFormat`,
  naming the three probed formats, the caller on the finding-G destroy ladder);
  RENDER-04 a failed selection query surfaces typed as
  `RendererError::DeviceSelection { step, error }` — never masquerading as the
  no-qualifying-device case, an ICD crashing one query no longer silently drops
  an otherwise-fine GPU; RENDER-05 the indirect-command manifest tells the
  48-byte/three-kinds truth citing `proxy_indirect`'s constants; RENDER-08 both
  scoped owners' Drop derefs + owning fields carry the SAFETY invariant + the
  guarantor (the teardown nonce skipped w/ rationale — machinery, the
  lightweight-source law). **Pin companion (this commit)**: renderer 379→382
  both legs, selftest aggregate 1988→1991 (all cases green).

- **15:23–15:26Z (orchestrator-review-19) — the P3 wave's ninth landing (this PR):
  na14, the shell edge pair (SHELL-02 + SHELL-04).** Lane `ee/na14-shell-edge` @
  `0c62467` (witnesses `d5416ab`/`0f23c76` RED → fixes `0a8bbc4`/`0c62467` → the
  post-#107 + post-#108 freshness merge `5584ad2`), seat-verified against the tree:
  **diff read complete** (app.rs the audit's exact init line + the witness through
  the production dispatch route w/ the documented SDL single-init discipline;
  platform.rs both dummy hints CHECKED, the cfg(test) rejection-injection seam
  joining via complementary cfg lets — production builds carry exactly the real
  `SDL_SetHint` return); **teeth seat-run x2** (the init reverted to `Callback` →
  the witness RED left Callback/right Requested; the seam consult inverted to
  swallow the rejection → the witness RED "returned Ok" — the audit's exact
  defect; both restored, tree clean); gates fmt 0 / clippy 0 / workspace check 0.
  **Measurements seat-run with the workflow's own awk — exact, composed at the
  freshness merge**: core shard **705/2/25** (703+2 platform-uniform lib tests;
  Darwin 642 UNMOVED — bc10 keeps engine-shell on the macos-arm64 shell-lib step,
  whose stale SDL-free comment this companion corrects). **The landed fixes**:
  SHELL-02 a rejected dummy-driver hint fails `Platform::init` typed naming
  key+value (the CI-evidence foundation's dummy path can no longer silently
  collect real-driver evidence; the fail-closed arm, NOT debug_assert — the
  vendored SDL 3.4.18 semantics leave no SDL-rejects-but-honors behavior); SHELL-04
  a quit requested before the loop answers `Requested`/frames 0 (the soak-harness
  shape no longer misreports `Callback`). **Pin companion (this commit)**: core
  703→705 Linux+Windows, selftest aggregate 1991→1993 (all cases green). **This
  closes P3 wave 3 — 19 of 33; wave 4 (na15 RENDER-07 + the docs batch, na16
  RENDER-09) is dispatched and running.**

- **16:05–16:22Z (orchestrator-review-20) — the P3 wave's tenth landing (this PR):
  na16, RENDER-09 the src/vulkan SAFETY pass (COMMENTS ONLY).** Lane
  `ee/na16-vulkan-safety` @ `cd0f1ec` (the five pass commits `cedd6f4`/`5d81398`/
  `5ab3d03`/`2e0ee32`/`429a937` + the post-#109 freshness merge), seat-verified
  against the tree: **zero-behavior proof re-run** — the whole-branch vulkan/
  diff's non-comment lines are exactly the two disclosed pairs (the post_draw
  `check_target_fault` verbatim move; the frame.rs `.map_err` whitespace-only
  re-indent, `git diff -w` empty); **census re-run with the report's awk** —
  335 blocks at both trees, covered 161 → 335 (the audit's drifted 327/142
  reconciled in the lane report); **comment-truth spot-reads** — context.rs's
  creation ladder + the six partial-init arms (reverse creation order, exactly
  once, immediate error return — verified against the destroy bodies), frame.rs's
  record cascade + the CA-10 acquire-semaphore citation, resources.rs's
  exactly-one-binding + the ScopedMappedBuffer CA-11 never-installed-replacement
  argument, capture.rs's single-flight proof, skinned_draw.rs's `ensure_capacity`
  header corrected to the landed R10 growth-window drain (the lane's one
  disclosed deviation, verified the current truth); **one seat corrective
  (`0694a51`, comments-only)**: the destruction-order manifest's frame-state
  list reordered to the code's actual teardown sequence — the pre-existing text
  enumerated the reverse category order, which na16's new frame.rs destroy
  citation surfaced as a false attribution (behavior identical: post-idle
  category order is immaterial). Gates fmt 0 / clippy-renderer 0 / workspace
  check 0. **Measurements seat-run with the workflow's own cmd+awk — renderer
  shard 382/0/9, renderer-release 382/9: pins UNCHANGED as predicted;
  fingerprint selftest ×2 byte-identical at the campaign pins**
  (engine=6504123a47cab66f, state=937bd3b6f56f07e0). **No pin movement (this
  commit is the landing record): a comment-only diff moves no count, no
  fingerprint, no literal.** Full report:
  ~/postrust-logs/review-campaign/reports/na16-cd0f1ec.md.

- **17:30–18:0xZ (orchestrator seats 20→21, the watchdog relay) — the P3 wave's
  eleventh landing (this PR): na15, RENDER-07 the cohort-gated would-reuse
  digest + the docs batch (DOCS-05/06/07/08/10).** Lane `ee/na15-reuse-digest`
  @ `72c70e2` (RED witness `44936f1` — the per-reuse-frame digest cost census,
  MEASURED RED at base `3d87840`: frame-1 instance digest work 9216 B vs the
  3072 B bound, exit 101 → fix `453ea18` (submission.rs only, +811/-35) → the
  docs batch `be7250a` → the post-#109 freshness merge `72c70e2` → the
  post-#110 freshness merge `8b1c791`). **The landed fix**: the missed-bump
  detector digests its fixed packing-order prefix cohort (32 instances / 4 pose
  blocks, ~3 KB) on every reuse frame and the full population every 64th (the
  admission-tick cadence retained in PopulationGenerations — deterministic, no
  wall-clock/random); fail-safe unchanged (divergence always re-admits, never a
  stale skip; test/debug builds loud every divergent reuse frame); populations
  at-or-under the cohort keep exact pre-fix semantics (census corner 26×96,
  population_sparse 6×96 unmoved). **The docs batch**: DOCS-05 EDITOR-ROADMAP +
  ENGINE-REVIEW join the docs gate's ENTRY_DOCS; DOCS-06 the push-filter
  comment restated to the real branch inventory; DOCS-07 the closure-gate
  runbook rewritten to the five current job ids; DOCS-08 the AUTHORITATIVE
  STATUS block reconciled; DOCS-10 the selftest's local-only census case
  documented; DOCS-09 NOT touched (owner-confirm-first). Seat-verified by
  epoch-20 (teeth x2: the cohort gating + the cadence neutralized → the
  cost-census + missed-bump witnesses RED, restored clean; the full suite:
  fmt/clippy/check 0) and re-measured by the epoch-21 relief at BOTH trees:
  renderer shard **387/0/9** + renderer-release **387/9** (the workflow's own
  cmd+awk, exit 0) — prediction exact; fingerprint byte-identical at the
  campaign pins (engine=6504123a47cab66f, state=937bd3b6f56f07e0). **Pin
  companion (this commit)**: renderer 382→387 BOTH legs, selftest aggregate
  1993→1998 (all cases green), the README pin block refreshed to the landing
  state. **P3 scoreboard: 31 of 33 (recounted this wave — see the register);
  remaining SHELL-03 (na17 in flight) + DOCS-09 (owner-gated).** Full report:
  ~/postrust-logs/review-campaign/reports/na15-72c70e2.md.

- **17:36–18:0xZ (orchestrator seat 21) — the P3 wave's thirteenth landing
  (this PR): na17, SHELL-03 the citation-recoverability pass (COMMENTS
  ONLY).** Lane `ee/na17-citation-pass` @ `7004738` (base `d419a65` + the
  post-#111 freshness merge `1b1d766`), seat-verified against the tree:
  **comment-only proof** — the whole 58-file diff's non-comment lines =
  ZERO (the relief's own `-U0` filter, re-run). **The census (the audit's
  ~15-file list was a measured undercount): 76 dangling citation sites /
  58 files BEFORE → 0 dangling comment sites AFTER** — 74 fixed: 69×
  "(swept 2026-11-28; recoverable at `ba46501`)" for the 11-28 sweep
  (`9012f4a`; `ba46501` = its parent, every cited path `git cat-file`
  verified by the lane AND spot-re-checked by the seat) + 5× "(swept
  2026-11-29; recoverable at `8760724`)" for the docs removed by the later
  11-29 reconciliation `b2e8b3d` (`8760724` = `b2e8b3d^`, the
  last-carrying tree; all three paths resolve —
  designs/P2-simulation-spatial, designs/P5-resource-residency,
  INVESTIGATION-R07). **Excluded, recorded**: `benchmark.rs:798/1119`
  (println STRING LITERALS — runtime output, out of the comment-only bar;
  THE NAMED REMAINDER for the owner/micro-lane) + the 8 DECISION-A06
  name-form sites (recoverability already carried by the live AGENTS.md
  historical-artifact note). Gates fmt 0 / clippy (shell+core+renderer, +
  persist+slice supplementary) 0 / workspace check 0 — lane-run AND
  relief-re-run. **Measurements — core shard 705/2/25 UNCHANGED** (the
  workflow's own cmd+awk over the lane's tests-shard-core.log, relief-awked:
  705/2/25 exact): pins UNCHANGED as predicted; **no pin companion: no
  count, no fingerprint, no literal moved.** Full report:
  ~/postrust-logs/review-campaign/reports/na17-7004738.md.

- **18:19Z** — (epoch-22 seat) P4 wave opened at cap 3: na18 (engine-persist,
  inherited) + na19 (engine-core + engine-animation CORE-08..13) + na20
  (engine-renderer RENDER-10..19) dispatched from main `3f76940`; slice batch
  held for na18's engine-slice test ripple. Board verified: post-#112 main run
  46481716673 all 21 green.
- **18:44Z** — **na21 (the benchmark.rs println-citation remainder, seat-run
  micro-lane)**: the two runtime-output citations of swept docs
  (`PP-B3-RETENTION-RECORD.md` :798, `STAGE5-B5-LIFECYCLE-RECORD.md` :1119)
  gain the na17 recoverability form — "swept 2026-11-28, recoverable at
  `ba46501`" — closing na17's named remainder. Count-neutral by construction
  (two string literals in a bin's stdout; no test target touched; grep-verified
  zero stdout pinning of the "interpretation:" lines); the PR run's 20 checks
  gate every pin literal. Register row on docs/nov29audit follows the merge.
- **19:05Z** — **na20 RETURNED + SEAT-VERIFIED (RENDER-10..19, all ten)**: lane
  `ee/na20-renderer-p4` tip `9e025d3` (witnesses `a69eaaf` RED 4-failed at the
  defect tree → fixes). Seat verification: full 10-file diff read (matches the
  report; no weakened tests, no new deps, FFI SAFETY comments on the two new
  unsafe blocks); teeth ×2 seat-executed (RENDER-13 present-latch neutralized →
  witness RED; RENDER-10 census marker neutralized → witness RED; both restored,
  `git diff` clean); gates fmt 0 / clippy-renderer 0 / workspace check 0
  seat-re-run; MEASURED both legs with the workflow's own awk — debug shard
  394/0/9, release 394/9 (the lane's +7 prediction exact; lib 307→314,
  everything else unchanged). D-G8-2 boundary held (per-carve precision +
  proof-carrying `adopt_drained`, policy direction untouched). Companion: shard
  + release literals 387→394, selftest aggregate 1998→2005, selftest green.
  Owner-rig rows filed (RENDER-10 flooded/poisoned queue, RENDER-11 rig layer
  advertisement, RENDER-12 real query-pool failure, RENDER-13 real SURFACE_LOST
  cycle, RENDER-16 loader, RENDER-18 validation-On mask). Full report:
  ~/postrust-logs/review-campaign/reports/na20-9e025d3.md.

- **19:20Z** — **PR #113 merged 20/20** (`34aa379`): na20 RENDER-10..19 landed
  (all ten; teeth ×2 seat-verified; 394/0/9 both legs measured).
- **19:22Z** — **na19 companion + freshness**: ee/na19-core-p4 merged through
  post-#113 main (check 0 at the merged tip); core shard 705→708 / Darwin
  642→645 (+3 engine-animation lib witnesses), selftest aggregate 2005→2008 +
  the selftest's Darwin mirror in step — selftest green. Full lane record:
  the 19:05Z-style seat verification (teeth ×2: CORE-09 canonical-order,
  CORE-11 typed refusal; measured 708/2/25; byte-frozen ripple batteries
  22/7+1i/33 green). Report: ~/postrust-logs/review-campaign/reports/na19-c1618af.md.

- **19:35Z** — **PR #114 merged 20/20** (`74467b2`): na19 CORE-08..13 landed
  (core 708/2/25, Darwin 645; aggregate 2008).
- **19:40Z** — **na18 RETURNED + SEAT-VERIFIED (PERSIST-10..15,17; PERSIST-16
  scoped out per the audit)**: lane `ee/na18-persist-p4`, 12 commits, tip
  `af38de4` + the freshness merges through post-#112 and post-#114. Seat
  verification: critical hunks read (pipeline's mem::take with intact-restore
  on every error path; journal's drain-on-success; medium.rs's two disclosed
  deviations — the read_object_unlocked trait default + from_written_domain,
  both sound); the two adapted journal tests confirmed NOT weakenings
  (expected-id/envelopes snapshotted before the consumed append, assertion
  strength unchanged); teeth ×2 seat-executed (PERSIST-11 mapping → Io
  masquerade RED; PERSIST-17 override re-locked → 4-locking-reads RED;
  restored clean); gates fmt/clippy 0; MEASURED persist shard 913/0/14 at
  the lane tip AND the post-#114 merged tip (prediction exact 906+7),
  local-only 820/667/12/153 exact, E10 composition green + fingerprint
  parity, the five touched heavy binaries 32/15/35/34/18 green, fingerprint
  pins byte-identical (engine=6504123a47cab66f state=937bd3b6f56f07e0).
  Companion: persist 906→913 / Darwin 903→910 / Windows 853→860, local-only
  excluded 151→153 / 150→152, aggregate 2008→2015 + selftest mirrors in step
  (incl. the stale 837 message typo corrected), selftest green. FLAGS filed
  for the owner: PERSIST-14's remaining classification copy (live-handle
  semantics, owner call if the second elimination is wanted); PERSIST-12's
  disclosed third arm (totality-by-construction); PERSIST-17's mechanical
  follow-up set (wrapper media + out-of-set cores + read_record twin).
  Full report: ~/postrust-logs/review-campaign/reports/na18-a011b69.md.


- **20:31Z** — **na22 RETURNED + SEAT-VERIFIED (SLICE-07..18 + SHELL-23, 13
   findings; the P4 wave 1 complete)**: lane `ee/na22-slice-p4`, witnesses
   `132a3fd` (RED at base) → fixes `cf57267` (17 files, all engine-slice) →
   freshness merges `000bce6` (post-#115) + `08b5a03` (post-#116, already
   through current main at return). Seat verification: diff read COMPLETE
   (matches the report claim-for-claim — the SLICE-14 hoist preserves every
   per-site path string verbatim, `audit_f07`'s file-path `temp_db`
   deliberately not hoisted, no test weakened anywhere); teeth ×3
   seat-executed (SLICE-08's f64 form restored → the measured k=251,662,741
   1ns divergence RED; SLICE-10's guards dropped → the NaN fraction RED;
   SLICE-12's assert dropped → the should_panic RED; restored → 3× GREEN,
   diff empty); gates fmt 0 / clippy 0 / check 0 at the merged tip; MEASURED
   heavy g1 552/47/57 + g2 104/14/14 + g3 253/7/20 (sum 909 = base 901 + the
   8 lib witnesses) at `08b5a03` with the workflow's own awk, zero failures —
   prediction exact; the fingerprint/digest batteries (cli_corpus 23,
   sim_determinism 8, crossing_locality byte-identity, the campaign digests,
   s6_soak 34 incl. both flake-watch names) all green through the run.
   Dispositions: SLICE-07/13 behavior-identical allocation removals (the
   pinned batteries are the differential); SLICE-08 integer-nanos drop
   accounting (the exhaustive ≤2^21 equivalence MEASURED, first divergence
   k=251,662,741 — the red witness); SLICE-11 the DOCUMENT arm (the bound
   trade priced in world.rs — the ring arm would move the pinned cli_corpus
   state literal without bounding the REPL); SLICE-18 counter-not-panicked
   with the reachability proof (teeth-impossible, recorded honestly).
   Companion (this PR): heavy g1 544→552 + sum 901→909 + the selftest mirrors
   in step; the README pin block refreshed to the landing state (it had
   lagged at the na15 era through the na18-21 companions — core 708 / persist
   913 / renderer 394 / aggregate 2015 / renderer-release 394/9 / local-only
   153/152 restated). Full report:
   ~/postrust-logs/review-campaign/reports/na22-08b5a03.md.


- **21:29Z** — **na23-r2 RETURNED + SEAT-VERIFIED (SHELL-05..17, 19, 20, 24..27
   + the build/CI surface + DOCS-11..18; 27 findings)**: lane
   `ee/na23-shell-build-p4` (the r2 REDISPATCH — the original session died
   silently at birth), witnesses `83d8533` (6 RED at base: SHELL-07 Ok-on-zero,
   SHELL-08 the exact 100.005228 ms paced exit, SHELL-10b present=Auto,
   SHELL-27 x2 unrecognized) → fixes `01596d8` + `300b1c3` → freshness merge
   `e4e3389` (post-#117, zero conflicts). Seat verification: diff read
   COMPLETE (28 files; no pin literal touched; the one modified corpus test
   STRENGTHENED; Cargo.lock untouched by the resolver bump — proven
   resolution-identical; the MSRV measured 1.91 red/green at 1.85-1.93);
   teeth x2 seat-executed (the SHELL-07 refusal neutralized → the witness RED
   at the silent Ok; the SHELL-12 HELP row re-split → the corpus RED on the
   dangling-pipe assertion; restored 2x GREEN, diff empty); gates fmt 0 /
   clippy --workspace 0 / check 0 / selftest 82 cases / docs gate green;
   MEASURED core 711/2/25 (shell-lib 38→40 + input_dispatch 17→18; Darwin
   645 unmoved — engine-shell excluded there) + heavy g1 556/47/57 (lib +2
   SHELL-10a pins, bins +2 SHELL-27 pair) + g2 104/14/14 + g3 254/7/20
   (cli_corpus 23→24, SHELL-10b) at `e4e3389`, the workflow's own awk, zero
   failures — predictions exact. Dispositions: SHELL-05 SUPERSEDED (bare
   `--app` → the AppHub window since `97d8f5e`, pre-base — evidence
   recorded); SHELL-16 resolver 2→3 lock-neutral; SHELL-17 MSRV
   rust-version = 1.91 inherited by all six crates; SHELL-15 the animation
   lints line + the clippy-headless CI step (check count UNCHANGED at 20 —
   step surface only); DOCS-16 the OS-independent gates conditioned to
   Linux (fmt 3x→2x). FLAGS for the owner: SHELL-10's map-to-Fifo arm (a
   renderer acceptance-map change both enums must take together,
   DECISION-E10 D-6 — the lane pinned the current historical pair instead);
   the [workspace.lints.clippy] baseline measured green but DEFERRED (its
   last ripple site was na22's active tests/common/mod.rs — the
   five-site inventory is in the workspace Cargo.toml note; landable as a
   one-comment sweep now that na22/na24 have landed). Companion (this PR):
   core 708→711, aggregate 2015→2018, heavy g1 552→556 + g3 253→254, sum
   909→914 + the selftest mirrors in step; the README pin block + the P4
   scoreboard recount (63 of 64 through this PR; the prior chain's 38 was
   +2 — the recount names the drift). Full report:
   ~/postrust-logs/review-campaign/reports/na23-e4e3389.md.


- **22:08Z** — **na24 RETURNED + SEAT-VERIFIED (PERSIST-16 — the P4 roster
   COMPLETE at 64 of 64)**: lane `ee/na24-persist16` from main @ `843a0a9`,
   one commit `491e22a` (33 files: tests/common/mod.rs + 32 test binaries,
   +126/−317) → freshness merge `c7d05eb` (post-#118, clean — the
   cli_corpus/headless_surface hunks distinct regions, both lanes' content
   verified present). The migration: the 37 inline temp-path uniqueness
   stamps onto the shared helpers — `temp_path` (the non-creating form the
   F-07 `temp_db` class earns) with `temp_root` delegating to it (one
   stamp, two forms, cannot drift); every caller keeps its OWN prefix
   (composed at the call site); the 31 nanos-only and 3 pid+counter stamps
   unified onto pid+nanos (equal-or-stronger uniqueness; scratch paths feed
   no fingerprints — the byte-identity batteries green); the
   `AtomicU64` counter statics deleted; npc_memory_lane's provably-dead
   pre-clean dropped (pid+nanos can never re-enter a stale path);
   `FORCED_SCRATCH_NAME`'s fixed-name collision site untouched. Seat
   verification: diff read COMPLETE (mechanical, matches the census table
   claim-for-claim); no honest red exists (PERSIST-12 precedent — the
   differential IS the batteries); gates fmt 0 / clippy 0 / check 0 at
   BOTH `491e22a` and the freshness tip; MEASURED WORKFLOW-VERBATIM at
   `491e22a` (552/47/57 + 104/14/14 + 253/7/20 — count-neutral vs the
   #117 base, exact) AND at the post-#118 freshness tip `c7d05eb`
   (**556/47/57 + 104/14/14 + 254/7/20 — exactly the #118 pins,
   count-neutral through the freshness, zero failures**). No pin
   companion (workflow diff empty). **P4 scoreboard: 64 of 64 — the
   nov29audit engagement's finding work is COMPLETE at its owner-gated
   ceiling** (P2 12/12, P3 32/33 — DOCS-09 owner-confirm-first, P4 64/64).
   Full report:
   ~/postrust-logs/review-campaign/reports/na24-491e22a.md.

- **22:55Z** — **THE #119 CI INCIDENT, ROOT-CAUSED + CORRECTED (the racing-seam
   parallel isolation)**: PR #119's first run (46524009949) failed 19/20 —
   `tests-shard (persist, ubuntu)`,
   `migrate_tests::contradictory_archive_provenance_is_refused` panicked at
   its SECOND migration with `AlreadySealed`. ROOT CAUSE (from the run log +
   the source, reproduced deterministically): the PERSIST-11 racing-seal
   witness arms the PROCESS-GLOBAL `RACING_SEAL_ARMED` injection seam around
   its own same-thread cutover — but libtest runs the battery's tests on
   parallel threads, so ANY concurrently-running cutover test's
   `write_tombstone` published the marker early and read its own publication
   as the `AlreadySealed` refusal (the same binary was green on the
   post-#118 main run 8 minutes prior; NOT na24's diff — the persist shard
   does not compile engine-slice). THE FIX: the seam is THREAD-LOCAL
   (`Cell<bool>`; every witness arms and cuts over same-thread by
   construction — the thread-local IS the isolation) + the new isolation
   witness `the_racing_seal_seam_stays_on_the_arming_thread` (armed on one
   thread, a cutover on a spawned thread must proceed normally). TEETH, the
   honest sequence: the transitional global-form witness RED locally at the
   EXACT incident shape (the early-publication `AlreadySealed`), the fix
   GREEN ×3 (the isolation witness, the original racing-seal witness, the
   incident's victim). Companion: persist 913→914 / Darwin 910→911 /
   Windows 860→861, local-only excluded 153→154 / 152→153, aggregate
   2018→2019 — MEASURED 914/0/14 + plain 821 / nodefault 667 / excluded
   154 at the corrective tree (the workflow's own awk, exit 0, zero
   failures across the full 793-test parallel run). This is the s6race
   class CLOSED AT THE SOURCE, not rerun-and-watched.

- **23:30Z** — **THE #119 CI INCIDENT 2, ROOT-CAUSED + THE GATE HARDENED (the
   result-line count's merge fragility)**: the corrective re-run (46533783158)
   failed 19/20 on a DIFFERENT shape — heavy-shard(g1, ubuntu) `HEAVY SHARD G1
   RESULT-LINE MISMATCH: 56 != 57` with the passed/ignored gates GREEN (556/47
   both held). ROOT CAUSE (the run log's line 689, byte evidence): the g1
   log's 57 result summaries include CHILD-PROCESS lines
   (pp_b3_rotation's seven crash-window children + window_presentation's
   twin) — on that run two of them MERGED onto one physical line
   (`...finished in 0.47stest result: ok.` — a pipe-timing newline loss),
   so the LINE-counting `grep -c` read 56 while the awk's field-scan
   still summed every entry. THE FIX: every result-line gate (the three
   heavy groups, the three bc9 shards, renderer-release, and the
   local-only battery's nodefault leg — 8 sites) now counts
   OCCURRENCES (`grep -o 'test result:' | wc -l`) — merge-robust exactly
   like the awk it feeds; the E4 macos accounting already used the awk
   form. The selftest's `parse_counts` mirrors it and a NEW Case 5 pins
   the incident's exact shape (a merged double-result line parses to
   8/0/2; the old `grep -c` read 1 — reproduced RED before the fix,
   GREEN after). No pin moves (occurrences == lines in the normal
   case); selftest all cases green; docs gate green.

- **23:56Z** — **THE OWNER'S EVENING RATIFICATION PASS — all eight rulings
   recorded** (provenance: `OWNER-DIRECTIVE-2026-11-30-evening.md` in the
   campaign logs — the owner reviewed the evening owner-items report and the
   Category-A decision brief on the rig machine and ruled "I agree with all
   8"; RECORD ONLY, no code; the register row is
   docs/nov29audit @ `321bf38`): **(a)** the twelve P2 pre-ratifications
   CONFIRMED as executed (PERSIST-01/02, SLICE-01, CORE-01/02, RENDER-01/02,
   DOCS-01/02/03/04, SHELL-01 — including CORE-01's saturation arm and
   PERSIST-02's narrow scope, the P5 §4 parked boundaries stay parked in
   full); **(b)** SHELL-10's documented-pair choice CONFIRMED, the fifo→Fifo
   unification REJECTED for now (an M3-era presentation-options fold if
   ever wanted, never a standalone lane); **(c)** PERSIST-03's
   witness-form waiver CONFIRMED (briefs specify evidence GOALS, not
   evidence FORMS — the substitute evidence exceeds the requested form);
   **(d)** SLICE-05's fold CONFIRMED (capacity 128 stands; the D5 pins are
   the tripwire); **(e)** the M2 design rulings — the gizmo KEEPS the
   anchor-derived ground-plane drag through M3 (a 3-axis gizmo earns itself
   only when vertical placement editing demands it; presentation-layer over
   the same edit machine), close DISCARDS unsaved edits (the confirm dialog
   deferred to the valuable-data release gate), and the room's lit material
   composes on the ADMITTED LIT-TEXTURED LitVertex pipeline (RegionStatics
   stays the unlit/static specialist — no second lighting contract; the
   M2 stage-C and §3.1 landing records carry the decided notes, and
   IDEA-BOARD §3.1's sentence now records the decision). The same
   directive APPROVED + DISPATCHED: DOCS-09 (the CI concurrency group with
   the non-negotiable dispatch-run carve-out — the last P3), DOCS-16's
   macOS-fmt drop (foldable with DOCS-09), and the measured clippy-lints
   baseline (undocumented_unsafe_blocks = "warn" incl. the tests/common
   ripple — exactly the measured candidate). Explicitly NOT authorized:
   M3 kickoff, PERSIST-17's mechanical follow-ups, the combat-twin scratch
   arm, IDEA-BOARD §3.2+ — all stop at the owner's door.

## 2026-12-01 (UTC) — the rig session's device-bar closures, PR #123, and the M3→M4→M5 chain kickoff

The owner ran the 2026-12-01 rig session on the Windows rig (RTX 5070 Ti,
release, serial GPU discipline, tree `ae6c6bf`, agent-assisted) and ruled
"I agree with all of your recommendations" on the decision brief —
provenance `OWNER-DIRECTIVE-2026-12-01-evening.md` +
`OWNER-DIRECTIVE-2026-12-01-M4M5.md` (the campaign logs, verbatim); the
full session record with every measured row is
[ENGINEERING-EXCELLENCE/RIG-SESSION-2026-12-01.md](engineering-excellence/RIG-SESSION-2026-12-01.md).
IDEA-BOARD §1's device bars closed: rows 12 (P4 capture latency FLAT
on-device), 14 (S4 smoke + Windows count), 17 (X2 git-worktree), 19
(instanced_draws syncval — the pod artifact confirmed), and 16 (E8 — with
**PR #123**, the same-session WIN32 fix for the A/B gate's
`ERROR_NATIVE_WINDOW_IN_USE_KHR`: drop-then-create, merged 20/20 at main
`da5b27d`, run 46575792270; the resident upload-once route byte-equal to
the batch path on device, 0 differing bytes of 1,920,000); row 5's
`try_cascade_for` is DEVICE-PROVEN (byte-identical captures), which meets
the owner's pre-authorization condition for the legacy `cascade_for`
wrapper retirement. The environment fact recorded on the board's §1
preamble: the rig's NVIDIA Win32 driver does not implement
VK_EXT_headless_surface — offscreen is lavapipe/CI-only; the rig route is
SDL_VIDEODRIVER=windows. The directives then returned the relay to ACTIVE
MODE: the M3 kickoff (the pitch-limit fix first; the in-memory
reversible-op stack per the owner's rulings; outliner; inspector; the
lit-material integration as the first renderer task), the §2 dispatches
(this landing's `--app` flag-shaped-root refusal + the build_anchor
identity bound among them), and the chained M4/M5 authorization (M4 play
= the player scenario; journal-as-undo = inverse transactions through the
existing commit pipeline; M5 = the hand-rolled glTF subset importer, zero
new deps, assets as content-hash-addressed files, the alpha as a
self-contained portable directory). The engagement register carries the
full row set on `docs/nov29audit` @ `6aa413e`.

## 2026-12-01 (UTC) — THE MORNING REPORT: the M3→M4→M5 chain COMPLETE through main `c8fd15c` (the relay seats epoch 26–29, the §5 handoff)

The chained authorization (OWNER-DIRECTIVE-2026-12-01-M4M5.md) is EXECUTED
to its source-level completion. Every landing below: 20/20 CI, seat-verified
against the tree (diff read + seat teeth + the gates + the seat's own
workflow-verbatim measurements), measured pin companions, register rows on
`docs/nov29audit` @ `e137817` (the per-landing detail lives there — this is
the summary the directive's §5 asks for).

### M3/M4/M5 status against the exit demonstrations

- **M3 (the editor core) — COMPLETE, the exit demonstration GREEN+MERGED**
  (PR #125's battery): the pitch-limit fix (RED-first), the in-memory
  reversible op-stack per your rulings, the outliner, the inspector, the
  lit-material integration (m3r, register rows through `5671be6`).
- **M4 (play) — COMPLETE, the exit demonstration GREEN+MERGED** (the
  register row @ `b229b22`): the PLAYER scenario per §1a, runtime isolation,
  pause/step/stop + the readout, the translation-interpolation fix RED-first,
  the journal-as-undo adapter §1b (#133 — the m3e reopen assertions
  UNMODIFIED), and the replay fixture (#132 — the first shareable
  deterministic bug report: 4 witnesses over 9 pinned tick-fingerprint
  digests, tests-only). Edit→play→pause→step-one-tick→stop returns the
  authored room; undo×2/redo×2/save/quit/reopen survives the restart; the
  same scripted input twice compares fingerprints equal — all on main.
- **M5 (the imported asset + the portable alpha) — COMPLETE at the source
  level; the exit demonstration is PREPARED, not executed** (it is yours:
  the clean-Windows walkthrough): m5b assets-as-files §1d (#134), m5a the
  glTF subset importer §1c hand-rolled zero-deps (#135), m5c the
  import/place flow + the crate-mesh replacement + the M2-authoring-session
  repeat (#136 — including the journal pair-diff fix both lanes flagged),
  m5d the alpha's sample content + the §1e record + the verified runtime
  enumeration (#137 — beside itself the release exe needs ZERO shipped
  files: SDL3 static, SQLite bundled, shaders embedded), m5e the
  sample-project generator Route A (#138 — the m5d stop-and-record
  resolved). The walkthrough checklist, the assembly recipe, and the copy
  list are `ALPHA-PORTABLE.md`; the headless deterministic legs are green
  on main. **DISTRIBUTING the alpha remains closed (§4).**

### Every ratified decision exercised

§1a PLAYER scenario (m4a) · §1b journal-as-undo through the existing commit
pipeline, no second journal, no rebuild-by-replay (m4b) · §1c the hand-rolled
subset importer, ZERO new dependencies — the STOP-and-file route was never
needed (m5a) · §1d assets as files under the project root, content-hash
identity, dedup/reimport by source-hash, failed reimport preserves the
working asset (m5b/m5c) · §1e the self-contained portable directory — no
installer tooling, no packaging dependencies, no CI packaging surface (m5d/m5e).

### Every hard stop filed (none crossed)

The RELEASE DECISIONS table items untouched (FIRST-RUN.txt's honest-limits
section names the backup/restore gate); DISTRIBUTING not done; zero new
dependencies across the whole chain; no packaging tooling (the recipe is a
documented copy list); the parked P5 §4 boundaries, the D-G1-2 flip, and the
judgment rig arms untouched; public API/format commitments only the ratified
versioned subset-scoped shapes (`postrust/editor-scene/assets/1`,
`postrust/admitted-mesh/1`).

### Pins moved, with their measured companions (all MEASURED, seat-verified)

Heavy g1 `599→608→627→633→637→644` (m5b→m5a→m5c→m5d→m5e), heavy sum
`958→967→986→992→996→1003`, ignored `47→48` (m5e's assembly entry), result
lines `58→59` (m5d's new binary), census `80→81`; the shards unmoved through
M5 (core 713/2/25 [Darwin 647] · persist 922/0/14 [919/868] · renderer
398/0/9 both legs · shard sum 2033). Every companion from the seat's own
workflow-verbatim runs; the selftest run before every push — it caught two
seat slips this chain (a phantom-target comment phrase; one lane's stale
sum arithmetic, corrected from actuals before landing: the designed catch
working on the seat itself, both recorded in the register rows).

### The open decision list (yours)

1. **The shipped-sample-project question (m5e's measured finding — the one
   product-level decision the chain surfaced):** projects are bound to
   their creation path (the write-once journal-root binding, a landed
   PERSIST contract). A pre-generated sample project inside a MOVED alpha
   refuses typed `journal-root/location-mismatch`. The M5 exit
   demonstration is unaffected (its legs create a project on the machine);
   the exposure is the first-run guide's shipped-project step. Options
   recorded in `ALPHA-PORTABLE.md` §the generator: (a) ship no
   pre-generated project (the current interim — the guide walks
   import-from-scratch), (b) a first-run bootstrap in the hub, (c) a
   relocation/rebind feature (a PERSIST-contract change). FIRST-RUN.txt's
   false "works on any copy" sentence was measured and FIXED (#138).
2. **The t09 macos-15 timing flake — THIRD occurrence** (PR #138's first
   run, rerun-green, root-caused from the run log, the engine-core diff
   empty): the audit item on your list gains urgency; a timing-arm
   stabilization or a load-tolerance re-baseline is your call, never a
   silent weakening.
3. **Owner-rig before the alpha is distributable:** the semaphore-replacement
   validation BOTH branches (the walkthrough's step 7) and the Windows CRT
   check (the one runtime piece the pod cannot witness — step 2's first
   run covers it).
4. **The M5 walkthrough itself** (clean Windows 10/11, from the assembled
   alpha directory — `ALPHA-PORTABLE.md`'s checklist, eight steps).
5. **Smaller follow-ups recorded, none M5-blocking:** the per-frame
   lit-mesh renderer route (m5c's flag — the box gizmo covers the live
   drag), the m3e-era surface tests' scratch-path pattern (a hardening
   candidate), the audio-flake audit item, the m3r on-device look, row
   16's GPU-percentile half, the §3.2/§3.3 device-local compares, and the
   m5a/m5b/m5c pixel-level device compares (the lavapipe legs ride CI).

The relay is in SUPPORT MODE from here: the board is clean at `c8fd15c`
(the post-#138 main run's verdict is the standing watch), the register is
current, your word governs anything further.

## 2026-12-01/02 (UTC) — the external audit of the overnight chain, the imp1 hardening, and the two audit rulings

**The verification event.** The owner's personal-machine opencode session
audited the overnight chain (2026-12-02 morning, his-local; the record and
the rulings live in the campaign logs as
`OWNER-DIRECTIVE-2026-12-02-audit-rulings.md` and the forwarded audit
dispatch). Verdict: **TRUTHFUL** — every load-bearing claim of the M3→M4→M5
chain verified adversarially, including the auditor's own Windows runs of
the landed tree. ONE MATERIAL DEFECT found, plus minors, plus the m5e
recommendation held at the owner's door. This is the AUDIT-1..11 /
rig-session class of independent verification event, recorded here per
house style.

**The material defect — closed before the owner's walkthrough.** The glTF
importer's accessor slice-bounds check multiplied `count × element`
unchecked (`app/gltf.rs` :1822 inside `data_at.checked_add(...)`, and
:1837/:1841 in the view-pairing comparison and its message): a crafted GLB
declaring an accessor count near 2^62 over a 12-byte element wraps the
product to 0 in release builds, passes both bounds checks, and panics the
release editor at `Vec::with_capacity` (capacity overflow). Debug builds
panic at the multiply itself — which is why CI's debug legs and the 19
m5a witnesses never saw it: no test had ever fed counts near the domain.
With user-chosen file bytes this violated the importer's own never-panic
contract (the na3 law), which admits no exception.

**The fix (PR #139, 20/20, run 46690447277, main `768a97b`).** Lane imp1,
fast-dispatched on the owner's word: `span = count.checked_mul(element)`
→ typed `ImportRefusal::Subset`, computed once and reused at both
consuming sites and in every message; the offset adds and the view check
closed with the same checked treatment; bounded-upstream proofs recorded
for every other magnitude site. RED-first witness (the crafted 2^62
count-domain GLB, hermetic in-test), the 2^60 boundary neighbor keeping
the honest runs-past-buffer refusal, seat teeth digit-for-digit at the
exact panic shape, all gates separate-and-green, the E10 headless gate
verbatim (headless lib 134 unmoved, parity byte-identical), and the
seat's own workflow-verbatim measurement: heavy g1 **645/48/59** (was
644; the heavy sum 1003→1004; ignored, result lines, census, headless
counts all unmoved). The count-gate selftest caught one seat slip
pre-commit (the aggregate mirror) — the third recorded instance of the
designed catch firing on the seat itself. Full record: the imp1 register
row; lane report `reports/imp1-4323017.md` (campaign logs).

**The two audit rulings (record-only, both OWNER-RATIFIED).**
1. **The m5e location-binding question:** (a) ship no pre-generated
   project — in force for the alpha (status quo; FIRST-RUN.txt's
   import-from-scratch path carries the first run); (b) the first-run
   bootstrap — ruled a post-alpha product feature, added to the
   EDITOR-ROADMAP later-work table (queued behind the distribute gate);
   (c) rebind — REFUSED until project exchange between machines becomes
   a real product requirement (the write-once binding's trusted-admission
   guarantees are not traded for alpha convenience; the legitimate copy
   case stays the backup tool's isolated-provenance join). ALPHA-PORTABLE's
   shipped-project section now records the ruling where the options stood.
2. **The journal/ops presentation-gating question:** ruled a post-alpha
   cleanup lane, queued not dispatched — un-gate `app/journal.rs` and
   `app/ops.rs` (the `play.rs` always-compiled class), keep
   inspector/outliner/hub screen-tier gated; the E10 headless gate
   re-pins from measured actuals at that lane. The considered choice and
   the audit-named asymmetry (commit-side eviction capped, redo-side
   combined cap 256) are recorded alongside, unchanged, in
   DECISION-M4-journal-as-undo.md.

**The board after the landing.** Main `768a97b` (post-#139), every pin
green: heavy g1 645 / g2 104 / g3 255 (sum 1004 / 69 / 93), census 81,
shard sum 2033, renderer 398/0/9 both legs. The relay remains in support
mode — the owner's word governs anything further; his clean-machine
walkthrough (ALPHA-PORTABLE.md's checklist) proceeds on the FIXED exe.
Queued behind the distribute gate per the rulings: the first-run
bootstrap feature and the journal/ops un-gating cleanup lane.

## 2026-12-02 (UTC) — the walkthrough findings landed: the front door + the vcruntime fourth entry (wf1, PR #140)

The owner's LIVE alpha walkthrough (the rig, 2026-12-02) produced its first
double-catch: a bare double-click of the alpha exe fell into the workbench
stdin CLI — printing the stale "Sektor7 original engine" banner — while
FIRST-RUN.txt step 1 promised the project hub. The runtime question
resolved in the same session (the rig's import-table scan: exactly one
non-in-box piece, `vcruntime140.dll`). Both findings OWNER-RATIFIED
(`OWNER-DIRECTIVE-2026-12-02-walkthrough-findings.md`, campaign logs);
lane wf1 landed both as one PR (the seat's composition call: the crates
half carries the CI paths filter for the docs half; FIRST-RUN single-
writer), 20/20, main `5c9d9d9`, seat-verified end to end (teeth
digit-for-digit at the neutralized dispatch; g1 647 / g3 257 measured by
the seat's own workflow-verbatim runs; the E10 headless counts 12 bins /
5 surface — measured, never workflow-pinned; the parity byte-identical).

**The front door (an owner-ruled E11 CLI-contract change):** zero
arguments opens the project hub in presentation builds; `--stdin` carries
the workbench prompt behind its explicit flag; a headless build refuses
a no-mode launch typed (the E10 vocabulary, never silent stdin). The
user-facing Sektor7 surfaces corrected to PostRust (the banner, the
help/usage — every other occurrence dispositioned in the lane report's
classification table per the recoverable-by-SHA rule). The console
subsystem kept — a considered choice recorded at `main()`;
GUI-subsystem is a post-alpha owner decision on file. FIRST-RUN step 1
became true with no edit: the point of the ruling.

**The vcruntime fourth entry (ruled ship-it beside the exe):** the
alpha's copy list gains `vcruntime140.dll` (the loader's documented
application-directory-before-System32 search order; no toolchain
change); the CRT paragraph resolved with the licensing note (a
Microsoft redistributable file under the VC++ Redistributable terms,
recorded beside the MIT/Apache tree) and the honest verification
boundary (documented search order, no System32-absent claim); the
shipped alpha carries no sample-project (the m5e ruling (a) — the
generator stays as the opt-in fixed-path tooling record); FIRST-RUN's
directory map reconciled.

**Both findings closed: the alpha re-assembles rig-side** (the owner's
session — never the relay's, no packaging automation per §1e), and the
front-door leg re-verifies on the rebuilt four-entry alpha as the
walkthrough's closing step. The board: main `5c9d9d9`, heavy g1 647 /
g2 104 / g3 255→257 (sum 1008 / 69 / 93), census 81, shard sum 2033,
renderer 398/0/9 both legs. The relay stays in support mode — the
owner's word governs anything further.
