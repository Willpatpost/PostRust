# D2-F-24 — the production restore-limits inventory, measured proposal, and implementation plan

**Status: RATIFIED WITH AMENDMENTS (the owner directive of 2026-12-18, §3 —
choice (b); the full text preserved at
`~/.local/state/opencode/owner-directive-2026-12-18.txt`). THE STAGE-2
ENFORCEMENT HAS LANDED** for L1, L2, G, and the owner's Finding 3 (the
follow-up PR on `ee/restore-limits-enforcement`, RED-first, per §4's
ratified plan — see the DECISIONS enforcement record). L3 still binds the
v2-anchor crossing landing.

**Later reconciliation (current at 2026-12-28):** the L5/L6 follow-up
inventory is delivered in `L5L6-REPLAY-PACKAGE-LIMITS.md`. L5(a) added the
16 MiB report ceiling and L6(a) added streaming digests; the later AliasFlood
rule bounds 64 total loose-parsable names, not merely owned names. REBOUND
then replaced the metadata-versus-read sequence with a one-handle capped
read, closing the allocation TOCTOU while preserving typed failures. Any
future checkpoint format evolution stays EXPLICIT — a versioned contract,
never a silent widening.

This document is the charter's whole deliverable (the 2026-12-15 standing ruling:
"explicit production restore limits are the selected policy; authorize the
restore-path inventory, measured limit proposal and implementation plan; bring the
proposed numerical limits and compatibility evidence back for ratification before
enforcement"). The ORIGINAL delivery (PR #287) was docs-only — zero behavior
change; the ratification gate was MET before any enforcement. The Stage-2
enforcement (the follow-up PR on `ee/restore-limits-enforcement`) then landed
exactly §4's ratified plan for L1, L2, G, and Finding 3.

**Provenance.** Tree `ed5588b1` (worktree `/home/coder/PostRust-d2f24`, branch
`ee/restore-limits-inventory`), rustc 1.99.1, `CARGO_TARGET_DIR=/tmp/opencode/target-d2f24`,
`CARGO_BUILD_JOBS=4`. Every measurement carries its command; the raw outputs are
retained verbatim under `~/.local/state/opencode/d2f24-evidence/` (the probe
sources too — scratch integration tests, deliberately NOT part of this PR).

---

## 1. The restore-path inventory

Every production path that restores state from bytes this build did not itself
hold in memory at the moment of the call. Six paths; the editor document (P4) is
the already-ruled anchor the others are measured against.

### P1 — the play-session dynamics restore (PR #278's settled boundary)

| | |
| --- | --- |
| Entry seams | `PlaySession::restore_dynamics_state` (`engine-slice/src/app/play.rs:842`) and `PlaySession::restore_checkpoint_sections` (`play.rs:901`, `pub(crate)` — the checkpoint door's twin, riding the SAME admission) |
| Production callers | The `physics_replay` battery (`physics_replay.rs:397`, the mid-course save/restore witness) and the replay-checkpoint seek chain (§P2). The editor hub has NO dynamics-restore door today: play-start re-derives the crate from the authored document (`play.rs:500`), so the mid-course restore is a replay/tooling surface, not a hub surface |
| Inputs | A byte slice: the `engine-core/dynamics-save/1` wire form. `restore_dynamics_state` receives the caller's `&[u8]` with NO byte-length admission; the checkpoint door reads its blob with `read_bytes(engine_core::wire::MAX_BYTE_LEN, …)` (`play.rs:907`) — the wire's own 4 GiB maximum, the only budget |
| Admission seams | (1) the house decoder's own gates — domain, version, finite floats, ascending unique ids below the watermark, 0/1 flags, trailing refusal (`engine-core/src/dynamics.rs:1096-1183`, `wire.rs:287-351`); (2) `admitted_restored_state` (`play.rs:241-276`): `NonAdvanceable` (tick/refused_steps == u64::MAX), `ZeroBodies`, `MultipleBodies{count}`, `IncompatibleCrate` (bit-exact geometry/material); (3) prepare-before-install — `player_world_with_crate` then two infallible assignments (`play.rs:846-850`), so a refusal is never a partial install |
| Failure modes TODAY | All typed (`RestoreDynamicsError`, `play.rs:337-353`); prior session preserved byte-for-byte (SessionWitness batteries). No panic path from input; allocation inside decode is bounded by the wire's count-vs-remaining law (below) |
| Wire structure | domain tag (35 B) + version u32 + next_id u32 + tick u64 + refused_steps u64 + bodies count u64 + **57 B per body** (id, half/center/velocity 3×f32 bits each, mass/restitution/friction f32, asleep u8, slow_ticks u32) |

### P2 — the replay-checkpoint restore (PR #279's settled boundary)

| | |
| --- | --- |
| Entry seams | `restore_checkpoint` (`engine-slice/src/replay_checkpoint.rs:330`) ← `seek_anchor` (`:300`) ← `verify_seek` (`:573`) — the CLI door `Command::ReplaySeek` (`engine-slice/src/main.rs:1808`) |
| Inputs | `checkpoints/checkpoint-<tick>.bin` files inside a replay package (one per retained cadence boundary; the listing sorts by tick, directory iteration order never trusted) |
| Admission seams | Domain + version (`CHECKPOINT_DOMAIN`/`FORMAT_VERSION`, refusal `UnsupportedVersion`); the file name vs carried tick (`TickMismatch`); the cadence vs the session's own (`Cadence`); the blob read under `MAX_BYTE_LEN` (`play.rs:907`); then #278's full one-crate admission + the driver's fail-closed restore (`PlayerDriver::restore_replay_checkpoint`, `engine-core/src/player.rs:1197-1295`: trace count ≤ remaining/26 BEFORE `Vec::with_capacity`, the accounting invariants `trace ≤ executed ∧ refused ≤ executed ∧ headless ≤ executed`, the state-IS-last-trace-entry gate); finally the restored counter must equal the boundary (`Counters`, `replay_checkpoint.rs:388-396`) |
| Failure modes TODAY | All typed (`CheckpointRefusal`, `replay_checkpoint.rs:258-286` — five variants, each a schema-class verdict, never an I/O escape); out-of-range seek targets refuse typed naming the report's own range (`exit 3`, measured below) |
| Wire structure | domain (42 B) + version u32 + boundary tick u64 + tick_hz u32 + the length-prefixed dynamics blob (8 + 124 B) + the player section (domain 38 B + version + two player states + flags/counters + the trace: **26 B per executed tick**). Measured closed form: **`342 + 26·tick` bytes, exactly** |

### P3 — the session-snapshot crossings (the game session)

| | |
| --- | --- |
| Entry seams | `restore_session` (`engine-slice/src/crossing/snapshot.rs:37`) ← the crossing doors `crossing/session.rs:1509/:1697/:2549` and the recovery doors `crossing/session/recovery.rs:737/:817`; the rotation anchor walk `engine-persist/src/session_anchor.rs:197` (`Spine::<NpcSaveWorld>::restore` — validation only, `MAX_DESCENT = 2^20` at `:64`) |
| Inputs | One content object: the session-snapshot container (domain + length-prefixed spine blob + length-prefixed director blob), read hash-verified from the medium |
| Admission seams | The container's shared single interpretation (`read_snapshot_container`); the spine's §5.2 integrity gates (`engine-core/src/spine/codec.rs:121-386`: dense allocation, conservation, frontier, clock coherence, ledger-count, counter bounds); the world section — today always the **v1** `NpcSaveWorld` walk (fixed 1,000-record interpretation, `npc_world_save.rs:196-210`: a 56,000-byte-nominal CONSTANT transient, reserved fallibly `try_reserve` → typed `Overflow`, needing no limits type by the CA-02 decision); the director's section-local gates (`region.rs:1495-1685`: center/state/entry counts pinned to REGION_COUNT=8 / NPC_COUNT=1000, position bounds, lane disjointness, frontier rule, finite-f64) |
| Failure modes TODAY | All typed (`SaveError`/`TransitionError::…`/`AnchorError`); the walk ceilings (2^20 descent, 2^20 discovery) refuse typed |
| The open seam (this charter's subject) | The **v2** codec `NpcWorldSectionV2` — designed with `SectionDecodeLimits` (the type + `WIRE_MAXIMUM` at `npc_world_save.rs:514-570`; `for_config` at `:592`; `restore_with_limits` at `:904`) — has **zero production consumers** today (recorded at `npc_world_save.rs:436-439`); its plain entry decodes under `WIRE_MAXIMUM` (`max_reserve_bytes = u64::MAX`, the register's own F-24/CD-14 item). When the v2 anchor lands at a crossing, the budget decision is owed there |

### P4 — the editor document save/open (the ruled v2 anchor — the pattern, not a gap)

`ProjectService::load_document` (`engine-slice/src/app/service.rs:471`) → the
FA-07 walk-anchored `load_latest_document` → `SceneDocument::decode` under
`DOCUMENT_DECODE_LIMITS`. **Already mandatory by construction**
(`scene/document.rs:206-230`): `DocumentDecodeLimits` has one explicit
constructor, no `Default`, no `u64::MAX` escape hatch; the composition boundary
owns the production number `DOCUMENT_DECODE_RESERVE_BYTES = 64 MiB`
(`service.rs:52`). Collection ceilings: objects 2^16, definitions 2^16, the
derived asset union 2^20 (`document.rs:185-204`), scene assets 4,096 and object
name 256 B (`scene.rs:165-171`), history walk 129 contents × 4 records
(`scene.rs:1245-1256`). Every value-producing seam re-applies the same rules
(FA-05). **No proposal changes any of these numbers** — they are the landed
pattern this document measures the other paths against.

### P5 — the replay/report package (D2-R4-debug's transferable bug report)

`verify_package` (`engine-slice/src/replay_report.rs:1100`, CLI
`Command::ReplayVerify`, `main.rs:1795`) and `verify_seek` (§P2). The admission
ladder runs FIRST (format → build identity → assets, each a typed verdict with a
pinned exit code: 3/4/5) and includes the path-escape guard — asset names must
be safe package-relative paths, lexically first, with a no-symlink walk
(`replay_report.rs:1056`, refusal `UnsafeAssetName`); every read failure is a
verdict, never an I/O escape. The report's tick rows must ascend contiguously to
the stated total (the strict parse, `replay_report.rs:705`); the digest table is
linear in ticks. The seek target outside the report's own tick range refuses
typed. Checkpoint files retained: at most `CHECKPOINT_RETENTION = 5`
(`replay_checkpoint.rs:106`), cadence `CHECKPOINT_CADENCE_TICKS = 30` (`:100`) —
both MEASURED choices with their DECISIONS entry.

### P6 — the asset admission (glTF/skin import)

`MAX_SKIN_MESH_VERTICES = 65,536` and `MAX_SKIN_CLIP_KEYFRAMES = 4,096`
(`engine-animation/src/gltf_skin.rs:105/:114`) — enforced at `SkinAsset::admit`
AND consumed by the source form's `read_count` (one bound, both doors; PR #229's
settled shape). Non-skin static meshes and textures are admitted through the
document's asset references (bounded by P4's union/name rules); the glTF parse
itself feeds only these admitted forms.

---

## 2. The limits that exist TODAY — measured, not guessed

### 2.1 The wire's own global maxima (engine-core/src/wire.rs)

| Constant | Value | Where it bites |
| --- | --- | --- |
| `MAX_BYTE_LEN` | 2^32 B | every length-prefixed byte array/string read (`wire.rs:59`) |
| `MAX_COLLECTION_COUNT` | 2^32 | every collection count, **additionally bounded by the bytes remaining** (`wire.rs:66`, `read_count` at `:287-312` — a corrupted count is never used to reserve memory) |
| `MAX_TAG_LEN` | 2^16 | domain tags (`wire.rs:69`) |

### 2.2 The per-path structural bounds (the "no element smaller than one byte" law)

| Path | Minimum wire size per element | Effective count bound from an input of N bytes |
| --- | --- | --- |
| dynamics bodies | 57 B | `(N−67)/57` (`dynamics.rs:1109`, count under `MAX_COLLECTION_COUNT` + remaining) |
| player trace entries | 26 B | `remaining/26`, checked BEFORE `Vec::with_capacity` (`player.rs:1228-1230`) |
| spine lane/blocked/held entries | 38 B (`ENTRY_MIN_BYTES`) | `remaining/38` (`spine/codec.rs:776-784`) |
| spine ledger records | 31 B (`RECORD_BYTES`) | `remaining/31` (`spine/codec.rs:851-859`) |
| spine dependency ids | 8 B (`DEP_BYTES`) | `remaining/8` (`spine/codec.rs:691-699`) |
| npc v2 identities (all-dormant minimum) | 35 B + 10 B block framing | the whole-input minimum-size gate (T21; refused pre-reservation, `npc_world_save.rs` tests pin 290 vs 30) |
| envelope sub-spans / dependencies | — | explicit 2^16 caps each (`engine-persist/src/envelope.rs:79-82`) |
| record idempotency/campaign/hash-list | — | explicit 2^16 caps (`engine-persist/src/record.rs:27-29`) |

### 2.3 The measured legitimate sizes (the compatibility baseline)

Commands (all at tree `ed5588b1`, outputs in
`~/.local/state/opencode/d2f24-evidence/`):

```
CARGO_TARGET_DIR=/tmp/opencode/target-d2f24 CARGO_BUILD_JOBS=4 \
  cargo test -p engine-slice --test d2f24_probe  -- --nocapture   # probe1: play snapshot + checkpoint wire/files
  cargo test -p engine-slice --test d2f24_probe2 -- --nocapture   # probe2: npc v2 section + session snapshot
  cargo test -p engine-slice --test d2f24_probe2b -- --nocapture  # probe2b: session snapshot growth in ticks
  cargo test -p engine-slice --test d2f24_probe3 -- --nocapture   # probe3: document wire across populations
  cargo test -p engine-slice --test d2f24_probe4 -- --nocapture   # probe4: replay package sizes + verdicts
```

| Surface | Measured value | Evidence |
| --- | --- | --- |
| play dynamics snapshot (one crate, any tick 0–150) | **124 B, constant** (35 domain + 4 version + 4 next_id + 8 tick + 8 refused + 8 count + 57 body) | probe1 |
| replay checkpoint wire/file | **`342 + 26·tick` exactly** (342 B at tick 0 → 5,802 B at tick 210); slope 26.0 B/tick over 0–90 and 0–150; capture byte-identical on re-capture | probe1, probe4 |
| checkpoint retention (the package bound) | 5 files after prune (boundaries 90..210 of a 210-tick run) | probe1, probe4 |
| replay `report.txt` (210 ticks canonical) | 13,540 B, 229 lines, 210 tick rows → **64.5 B/row** | probe4 |
| npc v2 section (1,000-identity workload, active/dormant) | active **44,880 B wire / 48,576 B reservation ledger**; dormant 35,130 / 38,592 | probe2 |
| `SectionDecodeLimits::for_config(V1_FORMAT)` | **1,000 identities / 67,760 B reserve** → margin 19,184 B over the active ledger | probe2 |
| session snapshot container | **198,354 B** at 150 headless ticks (spine blob 197,866 B — the 197,858 B spine save + its 8 B length prefix; director blob + container framing 488 B) | probe2 |
| session snapshot growth | 198,354 → 517,747 → 1,146,985 B at 150/600/1500 ticks → **~700 B/tick, linear**; dormancy does not shrink it (only `spine-history/2` compaction does) | probe2b |
| editor document wire | 51 B (empty) → 681 B (6 obj) → 11,626 B (100 obj) → **115,435 B (1,000 obj)** ≈ 115 B/object; round-trip identity asserted at every population | probe3 |
| largest standing session-class artifact in the control plane | 4,260,269 B (the #252 review's sustained-load digest cell `a120bb3d2feb62ba`) — the review record, not re-derived here | review-pr252 (state.md) |
| verify/seek on a fresh canonical package | verify `Match` exit 0; seeks at retained boundaries exit 0 (`from-checkpoint 90/150/210, replayed-ticks 0`); target 0 (outside `1..=210`) refuses typed exit 3 | probe4 |

Baseline batteries (the existing saves/restores, green at this tree — the set
the proposal must keep valid): `cargo test -p engine-core --lib` → **518 passed,
0 failed, 1 ignored**; `cargo test -p engine-slice --test replay_seek --test
replay_transfer --test replay_fixture` → **26 passed, 0 failed**
(replay_fixture 5 + replay_seek 9 + replay_transfer 12; full counts in
`baseline-*.log`).

---

## 3. The measured limit proposal

Each item: the numerical limit, what it protects, and the trade recorded.
Nothing here lands without the owner's ratification of the numbers.

### L1 — the play dynamics snapshot's byte-length admission

**RATIFIED (amended): refuse input longer than 124 bytes at both play-restore
doors, typed, BEFORE decode.** The owner's amendments (directive §3.L1):

- **[RATIFIED-AMENDED] The two-body test conflict, resolved:** the current
  two-body witness crafts an over-budget snapshot (two bodies = 181 wire
  bytes) and expects `MultipleBodies` — under the ceiling it refuses
  `OverBudget` FIRST at the public boundary. The ruling: **the byte ceiling
  takes precedence at the public boundary**; the specific multiple-body
  validation is **preserved directly at the admission layer**
  (`admitted_restored_state` over a constructed multi-body world — the arm
  keeps its exact-variant teeth without the wire round-trip); the public
  refusal is **independently proven session-unchanged** (the SessionWitness
  battery extended to the over-budget class); and **the diagnostic change is
  documented** (below, §5). Every existing safety assertion is preserved.

- Rationale: the one-crate session's snapshot is a deterministic 124-byte value
  (measured constant across 150 ticks; the wire arithmetic closes exactly). Any
  longer input is not this session's `/1` form — the decode would refuse it
  anyway (trailing/count), but only after walking the bytes; the limit makes the
  affordability decision the boundary's own, fail-closed and fail-FAST.
  **[RATIFIED-AMENDED] Shorter malformed inputs stay with the existing
  validation** — the ceiling never short-circuits a length a legitimate form
  could carry.
- What it protects: the seam's decode transients are bounded by the wire's
  count-vs-remaining law (≤ input length) — the limit adds the boundary's
  explicit contract "this door restores exactly this form," so a future wire
  accident cannot silently widen it.
- Trade RECORDED AND RESOLVED BY THE OWNER: the exact value (124) over a
  headroom value — the exact form is ratified; wire evolution stays
  version-gated by design (a `/2` is a new contract with its own explicit
  migration, `dynamics.rs:1088-1095`).

### L2 — the checkpoint file's boundary-consistent byte bound

**RATIFIED (amended): at `restore_checkpoint`, refuse a checkpoint file whose
byte length exceeds `342 + 26·boundary` — typed, before the blob read.** The
owner's amendments (directive §3.L2):

- **[RATIFIED-AMENDED] Checked arithmetic + typed overflow refusal:** the
  closed form `342 + 26·boundary` is computed with checked arithmetic and an
  overflow refusal of its own (a boundary tick near u64::MAX cannot wrap the
  budget into an accepting value).
- **[RATIFIED-AMENDED] A BOUNDED FILE READ before full allocation — and the
  noted DEFECT:** `seek_anchor` (the whole-file read at
  `replay_checkpoint.rs:317`) currently
  reads the WHOLE file into memory before `restore_checkpoint` sees a single
  byte — an unbounded read on the seek path (the whole-file read's site:
  `replay_checkpoint.rs:317`). The enforcement stage lands the
  bounded read (the file's size is known from metadata before any read; the
  ceiling is decided from `342 + 26·boundary` FIRST, and only an in-budget
  file is read). Recorded here as the defect the ratification requires the
  enforcement lane to close.
- **[RATIFIED-AMENDED] The test obligations:** the exact limit, one byte over,
  the overflow arm, truncation, and a valid earlier package — each a RED-first
  witness.
- Cadence 30 and retention 5 KEPT (the measured choices stand).
- Rationale: the restored session's counters must equal the boundary (the
  `Counters` refusal, `replay_checkpoint.rs:388-396`) and the trace cannot exceed
  the executed ticks (the driver's accounting gate, `player.rs:1257-1264`), so a
  checkpoint filed at boundary T is at most `342 + 26·T` bytes — the closed form
  the recorder's own five retained files match EXACTLY (measured: 2,682..5,802 B
  at boundaries 90..210). Today the only budget is the wire's 4 GiB
  `MAX_BYTE_LEN` (`play.rs:907`).
- What it protects: fail-fast affordability at the file door (a padded or
  foreign blob refuses before any walk or any full-file allocation), and the
  package's growth story stays what the DECISIONS entry measured (retention 5 ×
  linear-per-file).
- Trade RECORDED AND RESOLVED BY THE OWNER: the `≤` form over `==` — the `≤`
  form is ratified (a trace-off checkpoint, wire-valid but never produced,
  stays restorable).

### L3 — the session crossings' world-section budget (the v2 anchor's numbers)

**RATIFIED (amended): when a crossing restores session-snapshot bytes it did
not author through the v2 world codec, it passes
`SectionDecodeLimits::for_config(<its own authored WorldConfig>)` — never
`WIRE_MAXIMUM`.** The owner's amendments (directive §3.L3): **entry-point
prevalidation on the same bytes** (the crossing validates the world section
under its budget before the spine restore consumes it); **the 67,760 B figure
is configuration-specific** (the demo's `V1_FORMAT` derivation — each
crossing's budget derives from ITS authored config); **v1 behavior stays
intact** (the fixed 1,000-record walk needs no limits type — the CA-02
record).

- Rationale: this is the register's own standing note ("composition boundaries
  must remember `restore_with_limits`; make limits mandatory at the crossing
  once the v2 anchor lands"). The mechanism is DESIGNED and tested
  (`npc_world_save.rs:514-570` the type + `WIRE_MAXIMUM`, `for_config` at `:592`,
  `restore_with_limits` at `:904`; the budget-battery gates); what is owed is the
  numbers at the crossing. Measured: the active 1,000-identity section's ledger
  charge is 48,576 B — the budget covers it with 19,184 B margin, and every
  over-budget input refuses typed BEFORE any reservation.
- What it protects: the reservation-abort shape — a wire-valid section whose
  column reservations exceed the boundary's affordability (the transient
  arithmetic under `WIRE_MAXIMUM` is ~1.8× the input plus ~54 KiB; `for_config`
  caps it at the authored workload's closed-form worst case).
- Today's crossings decode the **v1** walk (fixed 1,000-record interpretation,
  constant 56,000 B nominal transient, `try_reserve`-fallible) — affordable by
  definition, NO change proposed there. The v2 obligation binds the future
  anchor landing (P3's open seam).
- Trade recorded (the routing question for §4): the CA-02 owner decision fixed
  `SaveWorld::restore`'s signature without a limits parameter — affordability
  belongs to the entry that owns the bytes. Options: (a) the crossing
  pre-validates the world section with `restore_with_limits` before the spine
  restore (a second structural walk of the section; measured section sizes make
  this cheap — 44,880 B); (b) a limits-carrying spine entry
  (`restore_with_world_limits`) as new API surface. (a) is recommended: it
  honors CA-02 (the budget decision stays at the entry), needs no engine-core
  API change, and the cost is one bounded re-walk of the smallest section.

### L4 — NO flat byte cap on the session snapshot container (explicitly rejected — CONFIRMED by the owner)

- Rationale: the legitimate session snapshot grows LINEARLY with campaign
  history (~700 B/tick measured; 1,146,985 B at 1,500 ticks) and the sanctioned
  control is `spine-history/2` compaction (the authenticated prefix summary) —
  a flat cap would over-refuse legitimate long campaigns, exactly the class
  D2-F-25's "keep the bound until evidence warrants" ruling warns against. The
  affordability that IS owed at the container: the spine's structural
  remaining-bytes bounds (§2.2 — transients ≤ ~input) and L3's world-section
  budget. **The owner CONFIRMED the rejection (directive §3.L4): retain
  compaction and the structural budgets.**

### L5/L6 — keep the ruled document and package numbers (no change; a follow-up inventory duty)

P4's numbers stand: 64 MiB reserve, 2^16 objects, 2^16 definitions, 2^20 asset
union, 4,096 scene assets, 256 B names. Measured headroom: the 1,000-object
document's wire is 115,435 B — 0.17% of the reserve. The package bounds stand
(cadence 30, retention 5, the contiguous-ascending tick rows, the path-escape +
no-symlink guard, the typed out-of-range seek refusal). **[RATIFIED-AMENDED] The owner's added duty (directive §3.L5/L6): inventory the FULL-REPORT reads,
the ASSET reads, and the CHECKPOINT-DIRECTORY growth separately — measured
proposals BEFORE any new numerical restrictions land on those surfaces.** The
starting material is the observations §1 P5 already records (the report's
per-tick-row reads and the asset digest reads, each verified by a package
verdict) and the observation §1 P2 records (the checkpoint directory listing
enumerating every `checkpoint-*.bin` file — unbounded in file count, with only
the nearest boundary's file then read); the unbounded-listing detail is carried
into the Stage-2 inventory's own section rather than folded into this
document's numbers.

---

## 4. The implementation plan (post-ratification; NO code in this PR)

| Limit | Seam (where it lands) | Typed refusal | Witnesses (RED-first) | Compatibility evidence |
| --- | --- | --- | --- | --- |
| L1 (RATIFIED-AMENDED) | `play.rs:842` `restore_dynamics_state` head + `play.rs:906` the checkpoint door's blob read — BEFORE decode; shorter malformed inputs stay with the existing validation | `RestoreDynamicsError::OverBudget { len, max }` (new variant; additive to the enum, `Error::source` arm `None`) | (1) RED: a 125+ B input refuses `OverBudget` BEFORE decode (assert the decode-side error class never fires); (2) the at-limit 124 B valid snapshot restores (SessionWitness identical); (3) **[RATIFIED-AMENDED] the two-body witness re-pointed at the admission layer** (a constructed multi-body world through `admitted_restored_state`, the exact `MultipleBodies` variant preserved) + the public two-body snapshot (181 B) refusing `OverBudget` w/ **the public refusal independently proven session-unchanged**; (4) the existing 3 D3 witnesses + play battery stay green — every existing safety assertion preserved | Every legitimate snapshot is exactly 124 B (probe1, 151 samples); the physics_replay mid-course round-trip battery re-run green; enum addition is additive (existing exact-variant assertions unaffected — they assert the refusing variant); the accepted set is UNCHANGED (the 181 B two-body input was already decode-refused — only its diagnostic class changes, documented in §5) |
| L2 (RATIFIED-AMENDED) | `replay_checkpoint.rs:330` `restore_checkpoint` head (before `read_domain`) + **the bounded file read in `seek_anchor`** (decide the ceiling from `342 + 26·boundary` w/ checked arithmetic + typed overflow BEFORE any full-file read — today `seek_anchor` reads the whole file first, the noted defect) | `CheckpointRefusal::OverBudget { file, len, max }` (new variant; schema-class, exit-code family unchanged) + the overflow arm of the closed form | **[RATIFIED-AMENDED] the full matrix:** (1) the exact limit (a checkpoint at exactly `342+26·T` restores); (2) one byte over refuses typed; (3) the overflow arm (a boundary tick that would wrap the closed form refuses typed, never accepts); (4) truncation refuses (the existing decode arms); (5) a valid earlier package restores; (6) `seek`/`verify_seek` black-box verdicts byte-identical on the canonical package | The recorder's five files match `342+26·T` exactly (probe4); the replay batteries re-run green (baseline: 26/0 — fixture 5, seek 9, transfer 12); cadence 30 / retention 5 unchanged |
| L3 (RATIFIED-AMENDED) | The v2-anchor crossing door (the future landing; today: `crossing/snapshot.rs:37` stays v1) — **entry-point prevalidation on the same bytes**: `NpcWorldSectionV2::restore_with_limits(dec, &SectionDecodeLimits::for_config(config))` before `Spine::<…>::restore`; the budget is CONFIGURATION-SPECIFIC (each crossing's own authored config; the 67,760 B figure is the demo's `V1_FORMAT` derivation); v1 intact | The existing `SaveError::Limit` (section/kind/value/max) — no new type | (1) RED: a wire-valid over-budget section (config-budget +1 column) refuses at the crossing; (2) the authored workload's own snapshot restores; (3) the budget-battery gates in `npc_world_save.rs` already pin the five pre-reservation gates (the at/below-budget arms) | Measured: for_config(V1) 67,760 B ≥ active ledger 48,576 B (margin 19,184 B); every existing v1 crossing unchanged (v1 needs no limits — the CA-02 record); the world_config_boundary round-trip battery re-run green |
| L4 | — (rejected; CONFIRMED — retain compaction + the structural budgets) | — | — | — |
| L5/L6 | — (ruled; stands) + **the follow-up inventory duty: the full-report reads, the asset reads, the checkpoint-dir growth — measured proposals before new numbers** | — | — | probe3's populations all round-trip under the standing limits; probe4's verdicts; the existing package batteries |

**Stage 2's scope (the enforcement lane, AUTHORIZED following this document's
landing — the directive's §3 closing):** L1+L2 as one engine-slice lane, RED-first,
under the directive's coordination rule **one writer with PROBE G** (the
checkpoint anchor-integrity hole: a changed anchor — yaw 0→1 — reports `Match`
at seek 90 and first-diverging 91; the requirement: verify the CONTINUATION
STATE at the anchor incl. every execution-affecting field; a changed anchor is
REJECTED or reported divergent AT 90; fingerprints/valid packages preserved;
**any format change — a versioned integrity scheme or verified reconstruction —
goes BACK TO THE OWNER BEFORE IMPLEMENTATION**). G's reproduction lives in the
codex probe patch (`~/.local/state/opencode/codex-probes-f30aeea0.patch`).
Future checkpoint format evolution stays EXPLICIT (versioned, never silent).

**STAGE 2 LANDED** (the follow-up PR on `ee/restore-limits-enforcement`,
RED-first, no format change anywhere): L1 (the 124-byte ceiling at both doors,
`RestoreDynamicsError::OverBudget`, the two-body witness re-pointed per the
owner's precedence ruling with the admission-layer arm preserved); L2 (the
`342 + 26·boundary` ceiling with checked arithmetic and the typed overflow
refusal at `restore_checkpoint`'s head, plus the BOUNDED FILE READ in
`seek_anchor` — the whole-file-read defect closed); G (the anchor's
continuation-state validation: the verified reconstruction from the report's
own segment table, the `driver-look` divergence domain reporting AT the
boundary — format-free, exactly the directive's sanctioned option); Finding 3
(the dense-identity admission gates in `DynamicsWorld::decode` — the gapped
counter and the holed id refuse typed, the appended body can no longer be
minted unretrievable). The RED captures at the pre-lane base
(`d5295106`) are retained in the lane's evidence directory.

Sequencing: L1+L2+G are one lane on the shared `replay_checkpoint.rs`/`play.rs`
surfaces (the one-writer rule); L3 binds the v2-anchor landing (its own brief,
engine-core untouched per the entry-point-prevalidation routing); the L5/L6
follow-up inventory is its own measured-proposal document before any numbers.
Every landing re-measures with this document's probe commands (the probes are
retained in the evidence directory) and updates §2.3's table.

---

## 5. The measured compatibility argument

For each ratified limit, the set of existing valid saves/restores that must stay
valid is exactly the measured baseline:

1. **L1 (124 B):** every legitimate play snapshot IS 124 bytes — the limit
   refuses nothing any production path writes (probe1: constant across 151
   sampled ticks; the recorder's `dynamics_state()` is the same encoding). The
   over-limit inputs it refuses are precisely the inputs the decode already
   refused (trailing bytes / count-vs-remaining) — the accepted set is
   UNCHANGED. **[RATIFIED-AMENDED] The one diagnostic change, documented:** the
   public two-body witness's crafted snapshot (181 wire bytes) previously
   surfaced `MultipleBodies` from the admission walk; under the ceiling it
   surfaces `OverBudget` at the public boundary FIRST — same refusal either
   way (the input was never accepted), different typed class. The
   `MultipleBodies` validation itself is PRESERVED at the admission layer (a
   constructed multi-body world, the exact variant asserted), so the invariant
   keeps its teeth; only the public door's first-firing arm changes, per the
   owner's precedence ruling.
2. **L2 (342+26·boundary):** the recorder's five retained files match the bound
   exactly (probe4); a trace-off checkpoint (wire-valid, never produced) stays
   restorable under the `≤` form. The seek/verify verdicts on the canonical
   package are byte-identical before/after (the verdict surfaces are pinned by
   the black-box batteries). The bounded file read changes NO accepted input —
   it only refuses (and never allocates) earlier on the seek path.
3. **L3 (for_config):** the authored workload's sections measure 48,576 B
   ledger against the 67,760 B budget — every section a legitimate
   V1_FORMAT-configured composition writes is inside the budget by construction
   (the closed-form worst case IS the budget's derivation). The v1 crossings
   (all of today's production) are untouched.
4. **L4/L5/L6:** no change to any ruled number; the batteries that pin them ran
   green at this tree (§2.3's baseline). The follow-up inventory duty (the
   report/asset reads, the checkpoint-dir growth) produces measured proposals
   BEFORE any new number — nothing there changes by this ratification.

The one behavioral surface an implementer must watch: the two new enum variants
(L1/L2) are additive, but any consumer matching exhaustively without a wildcard
recompiles — within this workspace that is the batteries themselves, which
assert exact variants and are updated in the same lane (no test weakened: the
existing assertions keep their variants verbatim — the L1 two-body witness's
re-pointing is the owner-directed resolution above, preserving the exact
`MultipleBodies` assertion at the admission layer while the public arm gains
its own exact `OverBudget` witness; the new witnesses add theirs).

---

## 6. Evidence index

`~/.local/state/opencode/d2f24-evidence/` (all at tree `ed5588b1`):

| File | What it proves |
| --- | --- |
| `probe1-play-checkpoint.log` | the 124 B snapshot constant; `342+26·tick`; capture determinism; retention 5 |
| `probe2-npc-session.log` | the v2 section wire/ledger sizes; `for_config(V1)` numbers; the session snapshot container |
| `probe2b-session-growth.log` | the ~700 B/tick linear growth; dormancy's non-effect |
| `probe3-document.log` | the document wire across 0–1,000 objects; round-trip identity |
| `probe4-replay-package.log` | the package's report/checkpoint sizes; verify/seek verdicts incl. the typed out-of-range refusal |
| `baseline-engine-core-lib.log` | 518/0/1 at this tree |
| `baseline-replay-batteries.log` | the replay batteries green at this tree |
| `d2f24-probe*.rs` (sources) | the probes themselves — the reproducible commands' inputs |
