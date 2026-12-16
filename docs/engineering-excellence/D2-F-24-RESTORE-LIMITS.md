# D2-F-24 — the production restore-limits inventory, measured proposal, and implementation plan

**Status: PROPOSED — awaiting the owner's ratification. NO enforcement has landed.**
This document is the charter's whole deliverable (the 2026-12-15 standing ruling:
"explicit production restore limits are the selected policy; authorize the
restore-path inventory, measured limit proposal and implementation plan; bring the
proposed numerical limits and compatibility evidence back for ratification before
enforcement"). Nothing in this PR changes a single byte of behavior — the tree is
docs-only. Every enforcement item below is a PROPOSAL the owner ratifies or amends;
the ratification gate is explicit and the follow-up lane carries this document's
§4 as its brief.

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

**Proposed: refuse input longer than 124 bytes at both play-restore doors,
typed, BEFORE decode.**

- Rationale: the one-crate session's snapshot is a deterministic 124-byte value
  (measured constant across 150 ticks; the wire arithmetic closes exactly). Any
  longer input is not this session's `/1` form — the decode would refuse it
  anyway (trailing/count), but only after walking the bytes; the limit makes the
  affordability decision the boundary's own, fail-closed and fail-FAST.
- What it protects: the seam's decode transients are bounded by the wire's
  count-vs-remaining law (≤ input length) — the limit adds the boundary's
  explicit contract "this door restores exactly this form," so a future wire
  accident cannot silently widen it.
- Trade recorded: the exact value (124) vs a headroom value (e.g. 4 KiB). The
  exact value is recommended: wire evolution is version-gated by design (a `/2`
  is a new contract with its own explicit migration, `dynamics.rs:1088-1095`),
  so headroom buys nothing and blurs the contract. The owner may prefer headroom
  for tooling freedom; recorded as the alternative.

### L2 — the checkpoint file's boundary-consistent byte bound

**Proposed: at `restore_checkpoint`, refuse a checkpoint file whose byte length
exceeds `342 + 26·boundary` — typed, before the blob read.**

- Rationale: the restored session's counters must equal the boundary (the
  `Counters` refusal, `replay_checkpoint.rs:388-396`) and the trace cannot exceed
  the executed ticks (the driver's accounting gate, `player.rs:1257-1264`), so a
  checkpoint filed at boundary T is at most `342 + 26·T` bytes — the closed form
  the recorder's own five retained files match EXACTLY (measured: 2,682..5,802 B
  at boundaries 90..210). Today the only budget is the wire's 4 GiB
  `MAX_BYTE_LEN` (`play.rs:907`).
- What it protects: fail-fast affordability at the file door (a padded or
  foreign blob refuses before any walk), and the package's growth story stays
  what the DECISIONS entry measured (retention 5 × linear-per-file).
- Trade recorded: an equality form (`== 342 + 26·boundary`) would additionally
  refuse a trace-off checkpoint (record policy `false`) — no production recorder
  writes one (the recorder's sessions construct with `record_trace: true`,
  `player.rs:752`), but the wire admits the shape; the `≤` form is proposed to
  keep every wire-valid checkpoint restorable. The owner may prefer `==` as a
  stricter package contract; recorded as the alternative.

### L3 — the session crossings' world-section budget (the v2 anchor's numbers)

**Proposed: when a crossing restores session-snapshot bytes it did not author
through the v2 world codec, it passes
`SectionDecodeLimits::for_config(<its own authored WorldConfig>)` — for the
demo's `V1_FORMAT`: 1,000 identities / 67,760 B reserve — never `WIRE_MAXIMUM`.**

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

### L4 — NO flat byte cap on the session snapshot container (explicitly rejected)

- Rationale: the legitimate session snapshot grows LINEARLY with campaign
  history (~700 B/tick measured; 1,146,985 B at 1,500 ticks) and the sanctioned
  control is `spine-history/2` compaction (the authenticated prefix summary) —
  a flat cap would over-refuse legitimate long campaigns, exactly the class
  D2-F-25's "keep the bound until evidence warrants" ruling warns against. The
  affordability that IS owed at the container: the spine's structural
  remaining-bytes bounds (§2.2 — transients ≤ ~input) and L3's world-section
  budget. Recorded as a rejection with reasons, so the follow-up lane cannot
  "discover" it as an omission.

### L5 — keep the ruled document numbers (no change)

P4's numbers stand: 64 MiB reserve, 2^16 objects, 2^16 definitions, 2^20 asset
union, 4,096 scene assets, 256 B names. Measured headroom: the 1,000-object
document's wire is 115,435 B — 0.17% of the reserve. The inventory records them
as the pattern; no ratification question is owed beyond confirmation.

### L6 — keep the package bounds (no change, recorded)

Checkpoint cadence 30 / retention 5 / the report's contiguous-ascending tick
rows / the path-escape + no-symlink guard / the typed out-of-range seek
refusal — all measured and pinned by the existing batteries (probe4's verdict
lines are the live demonstration). The one recorded observation: the checkpoint
directory LISTING is unbounded in file count (a hostile package with many
`checkpoint-*.bin` files lists them all) — the work stays O(listing) and only
the nearest boundary's file is READ; noted for the follow-up lane's judgment,
no number proposed.

---

## 4. The implementation plan (post-ratification; NO code in this PR)

| Limit | Seam (where it lands) | Typed refusal | Witnesses (RED-first) | Compatibility evidence |
| --- | --- | --- | --- | --- |
| L1 | `play.rs:842` `restore_dynamics_state` head + `play.rs:906` the checkpoint door's blob read | `RestoreDynamicsError::OverBudget { len, max }` (new variant; additive to the enum, `Error::source` arm `None`) | (1) RED: a 125+ B input refuses `OverBudget` BEFORE decode (assert the decode-side error class never fires); (2) the at-limit 124 B valid snapshot restores (SessionWitness identical); (3) the existing 3 D3 witnesses + play battery stay green | Every legitimate snapshot is exactly 124 B (probe1, 151 samples); the physics_replay mid-course round-trip battery re-run green; enum addition is additive (existing exact-variant assertions unaffected — they assert the refusing variant) |
| L2 | `replay_checkpoint.rs:330` `restore_checkpoint` head (before `read_domain`) | `CheckpointRefusal::OverBudget { file, len, max }` (new variant; schema-class, exit-code family unchanged) | (1) RED: a padded checkpoint file (342+26·T+1) refuses typed; (2) all five retained package files restore (the `≤` form); (3) `seek`/`verify_seek` black-box verdicts byte-identical on the canonical package | The recorder's five files match `342+26·T` exactly (probe4); the replay batteries re-run green (baseline: 26/0 — fixture 5, seek 9, transfer 12) |
| L3 | The v2-anchor crossing door (the future landing; today: `crossing/snapshot.rs:37` stays v1) — pre-validate via `NpcWorldSectionV2::restore_with_limits(dec, &SectionDecodeLimits::for_config(config))` before `Spine::<…>::restore` | The existing `SaveError::Limit` (section/kind/value/max) — no new type | (1) RED: a wire-valid over-budget section (config-budget +1 column) refuses at the crossing; (2) the authored workload's own snapshot restores; (3) the budget-battery gates in `npc_world_save.rs` already pin the five pre-reservation gates (the at/below-budget arms) | Measured: for_config(V1) 67,760 B ≥ active ledger 48,576 B (margin 19,184 B); every existing v1 crossing unchanged (v1 needs no limits — the CA-02 record); the world_config_boundary round-trip battery re-run green |
| L4 | — (rejected; recorded) | — | — | — |
| L5 | — (ruled; stands) | — | — | probe3's populations all round-trip under the standing limits |
| L6 | — (ruled; stands) | — | — | probe4's verdicts; the existing package batteries |

Sequencing: L1+L2 are one small lane (engine-slice only, both doors are
#278/#279 surfaces, the witnesses ride the existing batteries); L3 binds the
v2-anchor landing (its own brief, engine-core untouched per option (a)); L5/L6
need no lane. Every landing re-measures with this document's probe commands
(the probes are retained in the evidence directory) and updates §2.3's table.

---

## 5. The measured compatibility argument

For each proposed limit, the set of existing valid saves/restores that must stay
valid is exactly the measured baseline:

1. **L1 (124 B):** every legitimate play snapshot IS 124 bytes — the limit
   refuses nothing any production path writes (probe1: constant across 151
   sampled ticks; the recorder's `dynamics_state()` is the same encoding). The
   over-limit inputs it refuses are precisely the inputs the decode already
   refused (trailing bytes / count-vs-remaining) — the observable difference is
   the refusal's speed and type, not the accepted set.
2. **L2 (342+26·boundary):** the recorder's five retained files match the bound
   exactly (probe4); a trace-off checkpoint (wire-valid, never produced) stays
   restorable under the `≤` form. The seek/verify verdicts on the canonical
   package are byte-identical before/after (the verdict surfaces are pinned by
   the black-box batteries).
3. **L3 (for_config):** the authored workload's sections measure 48,576 B
   ledger against the 67,760 B budget — every section a legitimate
   V1_FORMAT-configured composition writes is inside the budget by construction
   (the closed-form worst case IS the budget's derivation). The v1 crossings
   (all of today's production) are untouched.
4. **L4/L5/L6:** no change to any ruled number; the batteries that pin them ran
   green at this tree (§2.3's baseline).

The one behavioral surface an implementer must watch: the two new enum variants
(L1/L2) are additive, but any consumer matching exhaustively without a wildcard
recompiles — within this workspace that is the batteries themselves, which
assert exact variants and are updated in the same lane (no test weakened: the
existing assertions keep their variants verbatim, the new witnesses add theirs).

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
