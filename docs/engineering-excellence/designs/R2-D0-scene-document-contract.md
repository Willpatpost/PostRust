# R2 D0 — The Authored-Document Contract (the scene document): Design

**Author:** dec2 R2 D0 design lane — architect subagent (glm-5.3-w4a8, session
`ses_dc122ef95ffeoXEyfUd6PrSUEA`), subordinate to the dec2 campaign lead
(relay epoch 53).
**Status:** PROPOSED-FOR-OWNER-RATIFICATION. This file is the D0 design
artifact only — nothing in it is implemented, and nothing was landed by the
authoring lane. CD-04 ("Scene-document migration: authorize the D0 design +
compatibility/migration contract before implementation"; recommendation
"Approve D0 as specified") authorizes *writing this contract*; **D1
implementation stays owner-gated on the owner's ratification of THIS text.**
The lane never self-ratifies: every open choice appears in §9 with options and
a one-line recommendation, decided by no one but the owner.
**Read base:** `90e5026` (main at dispatch — the PR #145 merge commit, tree
`6bad967`). Every `file:line` citation below resolves at that tree, read
through GitHub raw at the exact SHA with the `pp1m` worktree (`e52c181`,
tree-identical to `6bad967`, lead-verified at the #145 merge) as the
line-numbered index. The stale local integration checkout was NOT used (its
line numbers drift — verified: the `scene.rs` consts sit at `:6/:7` there vs
`:11/:12` at the base).
**Scope:** `dec2audit.md` §7.1 (`:589`–`:602`, the eight-item D0
specification list), grounded in §7.2–§7.4 (the D1–D3 staircase) and the
current code truth. The audit is the source spec, cited section-by-section;
this design is the concrete contract the audit asks D0 to write.
**Constraints honored:** DESIGN ONLY — no file under `crates/` touched; the
authoring seat is write-blocked (no shell/edit/git; the sweep1 precedent), so
every gate is recorded in the lane report as NOT RUN BY THIS LANE with the
exact commands for the lead's own hand. Size/cost statements are labeled
[predict] (derivable from the cited wire fields) or [measured] (an existing
pinned record); nothing is presented as measured that is not.

---

## 0. Provenance and evidence discipline

**The source spec** is `dec2audit.md` §7 (Editor/persistence data-model
correction, `:585`) and its stages §7.1–§7.4 (`:589`–`:644`), read at the base
tree. The register of record is `dec2consolidated.md` (PROPOSED register,
pending owner ratification): its §5 R2 row names D0 "contract-first
(owner-ratified schema, identity, ordering, migration, bounded decode)"; its
§6 CD-04 row carries the recommendation "Approve D0 as specified". **Ruling
honesty:** the CD-04 ruling lives in the campaign relay channel ([relay-53]
2026-12-04T02:23:52Z; STATE 0s-36) as the overnight GO's named non-gated work
item; the maintained rulings file's own row integration is dec2-exec's C1
surface (`docs/dec2*` is exclusively its) — this doc cites the relay record
and does not claim the rulings file already carries it.

**Code truth at `90e5026`** (every anchor re-read this session):

- `crates/engine-slice/src/app/scene.rs` — the v1 authored-scene wire, save,
  and load (§1 below).
- `crates/engine-slice/src/app/scene/assets.rs` — the asset store rules and
  the pinned golden witnesses.
- `crates/engine-slice/src/app.rs` — the `Project` surface and today's
  entanglement.
- `crates/engine-slice/src/app/hub/battery.rs:283` — the M4 journal-as-undo adapter's
  family-prefix filter (test side).
- `crates/engine-slice/src/app/gltf.rs` — the typed import-refusal pattern.
- `crates/engine-persist/src/reclaim/ledger.rs` — the journal-root binding
  (the identity semantics D0 must reconcile with).
- `crates/engine-core/src/wire.rs` — the house codec discipline every bound
  here inherits.
- `crates/engine-core/src/npc_world_save.rs:505`–`:534` — the
  `SectionDecodeLimits`/`WIRE_MAXIMUM` pair (the F-24 citation).

**CA-14 note (relocation):** the scene contract's generalization design
record — the renderer-side admission contract this document's asset half
sits beside — is cited at its NEW path
`docs/engineering-excellence/designs/CA-14-scene-contract.md` (landed through
PR #147, F-21: relocated verbatim from
`crates/engine-renderer/src/scene_contract_design.rs` with source-SHA
provenance). At the read base itself the record still lives at the old crate
path; line citations to it in this doc are to the base-tree location.

**D0 traceability** — each §7.1 specification item (`:591`–`:600`) and where
this contract answers it:

| §7.1 item | Section |
|---|---|
| authored document schema and canonical ordering | §2, §4 |
| stable object identity allocation and reuse rules | §3.1 |
| asset-reference ownership and garbage/retention policy | §3.3 |
| project/document/runtime/preference boundaries | §3.4 |
| migration and refusal behavior for unknown schema versions | §5.1–§5.2 |
| exact old-byte compatibility and new-byte determinism | §5.3–§5.4 |
| save interruption, recovery, undo, redo, conflict semantics | §6 |
| maximum object/name/asset counts and bounded decode | §7 |

---

## 1. What exists at the base (the contract's starting truth)

The authored scene today is **one object per project**, saved as one content
object per journal revision:

- `Project` holds the scene object BY VALUE beside the campaign machinery:
  `pub struct Project { root, name, spine: Spine<NpcWorld>, director:
  RegionDirector, object: SceneObject, crossing: SessionCrossing }`
  (`app.rs:63`–`:71`) — "One open project. The crossing holds the campaign's
  journal lock." This entanglement is exactly what §7 (`:587`) names: authored
  state has not yet separated from the campaign/session machinery.
- `SceneObject { id: u64, name: String, translation: [f32; 3], assets:
  Vec<AssetRef> }` (`scene.rs:88`–`:101`); the born default is the built-in
  crate: id 1, "Crate", zero translation, no assets (`:103`–`:112`).
- The v1 wire (`scene.rs:115`–`:135`): length-prefixed domain tag
  `postrust/editor-scene/1` (`:12`), id, name, three `u32` translation bit
  patterns, then — **only when at least one reference exists** — the asset
  section `postrust/editor-scene/assets/1` (`:29`): count, then per reference
  the `u64` kind discriminant (0 = `StaticMesh`, `:43`–`:56`) and the 32
  content-identity bytes. An assetless object encodes **byte-identically to
  the pre-asset format** (the section is absent, never empty — `:93`–`:94`,
  `:123`–`:125`).
- Decode (`:151`–`:206`): domain gate, id, name (`read_str(256)`), three
  `f32::from_bits`, the trailing section if bytes remain (unknown-section
  bytes refuse typed via the base decoder's `Trailing` — a reader that does
  not know the section never guesses across versions, `:26`–`:28`), the
  count bounded by `MAX_SCENE_ASSETS = 4096` (`:36`) and the bytes remaining,
  the reference set **strictly ascending by hash — one comparison enforces
  both the order and the no-duplicate rule** (`:146`–`:148`), a zero-reference
  section rejected as noncanonical (`:148`–`:150`), then `finish()` and the
  integrity gate: id 0, blank name, or a non-finite translation refuse as
  `editor-scene/invalid-object` (`:196`–`:199`).
- Save (`:233`–`:268`): one content object per revision; the idempotency key
  is the domain bytes + `0x00` + parent hash + content hash (`:247`–`:250`);
  the append outcomes are honest — `RejectedStaleParent` → "the project
  changed during the edit. Reopen it before retrying" (`:261`–`:263`);
  `Unknown` → "the scene save outcome is uncertain (…). Reopen the project to
  recover it" (`:264`–`:266`).
- Load (`:209`–`:231`): walks the journal head filtering records whose
  idempotency key starts with the family prefix `postrust/editor-scene/`
  (`SCENE_FAMILY`, `:11`), requires exactly one content reference per scene
  revision (`:218`–`:220`), decodes through the one decoder (`:137`–`:140`:
  "one decoder for one format — never re-derived in two places"). The same
  family filter drives the M4 journal-as-undo recovery walk (`battery.rs:283`).
- The asset store (`assets.rs`): references are the persistence store's own
  content `Hash` (SHA-256 over the admitted bytes, **reused, never
  re-derived**, `scene.rs:71`–`:86`); files live at
  `<project root>/assets/<identity hex>` (`:146`–`:151`); registration writes
  only the asset file while the scene records only the fixed-size reference —
  persistence growth stays **flat in art volume** (`:63`–`:67`, AGENTS.md
  priority 3); reads verify the hash and refuse typed — `Missing` (the
  project stays usable; restoring the file heals) or `Corrupt` (never
  repaired, never deleted) (`:56`–`:62`, `:250`–`:270`).
- The golden witnesses already exist: `PINNED_BASE_BORN_FORM` and
  `PINNED_BASE_MOVED_FORM` (the 64-byte v1 born/moved content objects) and
  `PINNED_BASE_BORN_HASH`
  `1aef432ed1022949b385249f46250788237471f595477d48389c7150a2055284`
  (the born revision's content identity) — [measured] at `1e9e721, the pin
  comments' own provenance (`assets.rs:292`–`:325`).

The gap D0 exists to close (§7 `:585`–`:587`): no multi-object document, no
stable selection/outliner identity, `move_object` the only edit
(`app.rs:157`), the glTF importer authoring into the renderer's
`SceneProgram` rather than the project (`gltf.rs:242`–`:248`), and the asset
store's hub-side import flow still a declared future consumer
(`assets.rs:153`–`:158` — the register's F-15 stale-prose row).

---

## 2. SCHEMA — the authored document, field by field

**PROPOSED (owner-ratification pending).** The v2 authored document is a
versioned `SceneDocument`: a canonically ordered object collection plus the
asset-reference data, replacing the overload of `SceneObject` as the saved
unit (§7.2 `:606` names this shape as the likely one; the container choice
follows the wire, §4).

### 2.1 The wire form

| # | Field | Wire form | Admission rule (decode) |
|---|---|---|---|
| 1 | document domain | length-prefixed tag `postrust/editor-scene/2` | `read_domain` gate — any other tag refuses `Domain` |
| 2 | schema version | `u32` = 2 | must equal 2 — refuses `Version { observed, supported }` (the root-binding dual gate, `ledger.rs:1160`–`:1165`) |
| 3 | id watermark | `u64` `next_id` | every object id `< next_id` (see §3.1) |
| 4 | object count | `u64` | `read_count(MAX_DOCUMENT_OBJECTS, …)` + remaining-bytes bound (§7) |
| 5 | objects | ×count | **strictly ascending by id** — one comparison enforces order and no-duplicate (the v1 reference rule lifted one level, `scene.rs:146`–`:148`); per object: |
| 5a | object domain | tag `postrust/editor-scene/1` | the v1 tag **verbatim** — the embed property (§5.3) |
| 5b | id | `u64` | nonzero, unique, ascending |
| 5c | name | length-prefixed string | ≤ 256 bytes, nonblank after trim (v1 `:155`, `:197`) |
| 5d | translation | 3 × `u32` (f32 bits) | finite (v1 `:197`) |
| 5e | asset section | **only if ≥ 1 reference** | tag `postrust/editor-scene/assets/1`, count ≤ 4096, per reference the `u64` kind discriminant (only 0 defined; `SaveError::Enum` otherwise) + 32 identity bytes, strictly ascending by hash, never empty (v1 `:126`–`:133`, `:161`–`:165`) |
| 6 | end | — | `finish()`: trailing bytes refuse `Trailing` |

All integers little-endian `u64`/`u32` through the house `Encoder`/`Decoder`
(`wire.rs`); every length/count is bounded before any allocation trusts it
(`wire.rs:283`–`:312`). [predict] A one-object assetless v2 document is
51 header bytes + the exact 64-byte v1 object = **115 bytes** (§5.5 pins it).

### 2.2 The Rust surface

- `SceneDocument` is a **value type**: it exposes decode/encode and read-only
  views; edits produce a new document value through the D2 service. This
  satisfies §7.2's `:615` requirement — **the runtime never receives mutable
  access to the authored document** — by construction rather than by
  convention. The derived play instance is owned data produced by the
  service's `derive` (§8 D2).
- The **asset table** (§7.2 `:606`) is the *derived* deduplicated union of
  the per-object reference sets, computed at decode, bounded by
  `MAX_DOCUMENT_ASSETS` (§7). The wire carries per-object references only —
  one canonical form, no table-vs-refs consistency field to validate (the
  explicit-table alternative is OD-2).
- `SceneObject` remains the per-object value; its v1 encoder/decoder is
  reused as the per-object form **split into parse-without-finish and the
  document-level finish** — one parse implementation, two callers, preserving
  the "one decoder for one format" law (`scene.rs:137`–`:140`).

---

## 3. IDENTITY

### 3.1 Object identity — allocation and reuse [PROPOSED]

- Ids are positive `u64`s, unique within a revision, allocated by the edit
  service as `next_id` then `next_id += 1`.
- `next_id` is **persisted in the document** (field 3): O(1) allocation, no
  history scan (costs must stay flat in history — AGENTS.md priority 3), and
  **never-reuse by construction**: deleting the highest-id object does not
  lower the watermark, so a later create cannot collide with an object an
  undo may restore (the selection/outliner stability D3 depends on).
- Per-revision decode invariant: every object id `< next_id`. Lineage
  invariant (journal-enforced, not per-revision decodable): `next_id` never
  decreases across the revision chain — a decreasing watermark is a
  noncanonical lineage, refused at the service boundary, never repaired.
- The v1 born object (id 1) migrates to `next_id = 2` (§5.6).
- The alternative (derive `max+1` at encode, no field) is OD-3.

### 3.2 The root binding — reconciled with the ledger's semantics

The document **carries no location identity of its own**. Location is owned
by exactly one record: the canonical journal-root binding
(`engine-persist/journal-root/1`, `ledger.rs:1121`–`:1122`) — the
owner-ratified Option A contract: ONE authoritative binding per newly bound
campaign, strictly versioned, deterministic, **write-once**
(`:1100`–`:1118`); installable only through the trusted in-crate admission,
with the generic append refusing the whole binding family
(`journal-root/generic-append-refused`, `:1224`–`:1233`); root id a stable
nonzero identity distinct from the filesystem path; the location descriptor
the normalized absolute path, and **a relocated root is a contradictory
binding, never a silent rebind** (`:1191`–`:1192`).

Consequences this contract adopts:

1. A scene document's identity is `(the root binding's lineage, the
   revision's content hash)` — nothing else. The document never duplicates
   founding/root/location data (single source of truth; a second location
   field would create exactly the contradictory-binding class the ledger
   refuses).
2. Relocating a project directory is the **root binding's** refusal path,
   not a document concern; the document contract adds no relocation
   semantics and must not soften the ledger's.
3. Revision identity is the idempotency-key law already in force: the key is
   domain bytes + `0x00` + parent + content hash (`scene.rs:247`–`:250`) —
   v2 mints the same shape with the `/2` domain string. The family prefix
   `postrust/editor-scene/` is UNCHANGED, so `load`'s filter
   (`scene.rs:216`) and the M4 undo adapter's filter (`battery.rs:283`) keep
   matching both versions.

### 3.3 Asset references — ownership and retention [PROPOSED]

- Ownership: a reference is **content identity + admitted pipeline**
  (`AssetRef`, `scene.rs:71`–`:86`) — the store's own SHA-256, reused, never
  re-derived. The document owns *references*; the store owns *bytes*; the
  renderer owns *admission* (the importer carries the renderer's admission
  message verbatim, `gltf.rs:206`–`:209`, `:244`–`:246` — D2/D3 keep that
  separation).
- The retention floor is today's law, kept verbatim: an unreferenced-in-head
  asset file is **not deleted** (history revisions may still reference it);
  a missing file refuses `Missing` at read with the project usable; a
   corrupt file refuses `Corrupt`, never repaired, never deleted
  (`assets.rs:56`–`:62`, `:250`–`:270`).
- **No garbage collection in D1** (OD-7): "referenced = alive" with the
  files-never-deleted floor. A bounded sweep is a separate owner decision —
  it touches destructive persistence policy, the same class as the
  unratified CD-11 items (F-23), and does not ride a data-model lane.
- Journal flatness is preserved by construction: asset bytes never enter
  scene content (`scene.rs:77`–`:79`; `assets.rs:63`–`:67`); a revision's
  content object is metadata-sized — [predict] ~115 bytes for the born
  document, ~59–100 bytes per additional object, bounded by §7's ceilings.

### 3.4 Project / document / runtime / preference boundaries

| Boundary | Owns | Today's truth at the base |
|---|---|---|
| **project** | the directory: journal (`store.db`), the `assets/` store, the preferences file | `Project::create/open/close` (`app.rs:75`, `:115`, `:186`); `asset_path` (`assets.rs:149`–`:151`) |
| **document** | the authored scene revision chain: `SceneDocument` revisions + their content objects | `scene::save/load` (`scene.rs:233`, `:209`) — currently one object per revision |
| **runtime** | the derived play instance + campaign machinery (spine, director, crossing) | held *inside* `Project` (`app.rs:67`–`:70`) — the entanglement D2 separates; the runtime receives no `&mut` document (§2.2) |
| **preference** | shell/editor preferences (recent projects, window state) — never serialized into the document | the hub's preferences surface; no document field touches it |

---

## 4. ORDERING — deterministic bytes

- **Canonical orders**: objects strictly ascending by id; each object's
  references strictly ascending by hash. The encoder emits only the canonical
  order; the decoder **refuses noncanonical order** (§7.2 `:614`) — one
  comparison per collection enforces both order and no-duplicates, the v1
  pattern (`scene.rs:146`–`:148`) lifted to both levels. Re-encoding a
  decoded document is the identity function on bytes.
- **Container vs wire** (§7.2 `:606`): `BTreeMap<id, _>` or a kept-sorted
  `Vec` are both acceptable in-memory shapes because their iteration order
  *is* the canonical wire order; the decision follows the wire/determinism
  requirements, not container fashion. The contract fixes the WIRE; the D1
  lane picks the container that makes the invariant locally provable.
- **Platform determinism**: fixed field order; `f32` bit patterns with the
  finiteness gate excluding NaN payloads (v1 `:197`); no map-iteration-order
  or environment dependence anywhere in the encode path (the store's own
  determinism precedent, `assets.rs:69`–`:72`). Identical logical documents
  encode byte-identically on every platform — the new-byte determinism
  promise of §5.4.
- **Revision determinism**: the idempotency key derives from parent + content
  hash (`scene.rs:247`–`:250`), so the same edit against the same parent is
  idempotent at the journal (the chain's duplicate-key rule).

---

## 5. MIGRATION — from `postrust/editor-scene/1`

### 5.1 Unknown schema versions

Typed refusal, never a guess: the document version gate refuses
`Version { observed, supported }` (the root-binding form,
`ledger.rs:1160`–`:1165`); an unknown *section* inside a known version
refuses through the base decoder's `Trailing`/`Domain` (the v1
unknown-section law, `scene.rs:26`–`:28`). A future `/3` is a new contract
with its own explicit migration — version bumps are never interpreted
across.

### 5.2 Never partial accept

Decode is all-or-nothing on the house law: "decoding is fail-closed — none
is silently repaired and none yields a success-shaped value for corrupted
state" (`wire.rs:71`–`:73`). A document that refuses anywhere refuses
whole: no object subset, no "best-effort" table, no field defaults. The
failed-migration **non-destructive** requirement (§7.4 `:644`): the refusing
revision's bytes are untouched, the prior good revision still loads, the
project reopens usable — the `Missing`/`Corrupt` discipline's shape
(`assets.rs:56`–`:62`).

### 5.3 The exact old-byte compatibility promise [PROPOSED]

1. Every existing `postrust/editor-scene/1` revision **remains decodable
   forever** — the v1 decoder is retained, not replaced (§7.2 `:610`).
2. **No existing revision's bytes are ever rewritten** — the journal is
   append-only; migration never rewrites history.
3. **The per-object encoding inside a v2 document is byte-identical to the
   v1 encoding of the same object** (field order, section rules, tags
   verbatim — §2.1 rows 5a–5e). This is where §7.2's `:611` "assetless old
   content remains byte-identical" bites: the assetless object form stays
   byte-identical to the pre-asset form exactly as §1d established
   (`scene.rs:93`–`:94`), now inside the document.
4. A one-object assetless v2 document encodes as the v2 header + **the exact
   v1 bytes of that object** — [predict] 51 + 64 = 115 bytes for the born
   document. The document-level content hash necessarily differs from v1's
   (the header is new bytes): a v2 save is a NEW revision, honestly stated;
   the v1 born/moved pins remain the object-level witnesses inside it.
5. A v2 revision carrying N objects decodes the object stream with the same
   per-object parse the v1 decoder uses — a v1 reader meeting a v2 body
   decodes the first object and refuses the rest as `Trailing`: fail-closed,
   never partial (§5.2).

### 5.4 New-byte determinism

Identical logical documents → identical bytes on every platform (§4); every
revision's content hash derives only from those bytes; the idempotency key
from parent + hash. Golden fixtures pin the forms (§5.5) and the D1 gates
re-encode decoded fixtures and byte-compare (the round-trip identity).

### 5.5 Golden witnesses

- **Existing (v1, [measured])**: `PINNED_BASE_BORN_FORM`,
  `PINNED_BASE_MOVED_FORM`, `PINNED_BASE_BORN_HASH`
  (`assets.rs:292`–`:325`) — unchanged, still the v1 witnesses.
- **New (v2, to be [measured] by D1)**: the born-document bytes (the
  115-byte form above, containing the pinned 64-byte v1 born form
  **verbatim at a fixed offset** — the embed witness, the strongest form of
  promise 3); the moved-document bytes; the migrated v1→v2 round-trip; and
  the **refusal corpus**: unknown version (both gates), noncanonical order
  (descending/duplicate ids; descending/duplicate hashes), excessive counts
  (objects, per-object assets, table union), non-finite translation, blank
  name, zero id, id ≥ `next_id`, empty asset section, trailing bytes.
- Each corpus entry is a RED-able test (the house teeth discipline): the D1
  lane writes the refusals as failing tests against the unmodified base
  first.

### 5.6 Upgrade-on-next-save [PROPOSED]

A v1 project opened after D1 loads through the v1 decoder; its **next save**
mints a v2 revision (watermark initialized to `max(id)+1`, i.e. 2 for the
born crate). The journal now holds both forms under the one family prefix;
`load` and the M4 recovery walk decode each record by **its own** domain tag
— two formats, two decoders, one walk (the `:137`–`:140` law). No dual-write
window, no rewrite pass (the alternative is OD-8).

---

## 6. DURABILITY — interruption, recovery, undo, redo, conflict

- **Interruption**: a save is one atomic journal append of one content
  object with a deterministic idempotency key (`scene.rs:246`–`:258`) —
  v2 inherits the transaction shape verbatim. An interrupted save leaves the
  chain at the parent revision; an uncertain outcome is reported honestly
  (`Unknown` → "Reopen the project to recover it", `:264`–`:266`) — never
  guessed, never silently retried.
- **Recovery**: reopen-and-walk — `load` from the head; the M4
  journal-as-undo recovery walk decodes the whole family chain through the
  same seam (`:137`–`:140`; `battery.rs:283`).
- **Undo/redo**: the journal IS the undo log — undo granularity at D2 is
  **the revision** (a saved document state); redo walks the DAG forward.
  Object-level/command-level undo is D3 presentation, not a persistence
  semantic (OD-10).
- **Conflict**: two writers on one parent → `RejectedStaleParent` with the
  reopen message (`:261`–`:263`). The document carries **no merge
  semantics** — the journal's revision DAG is the only conflict authority;
  divergence is resolved by the operator reopening, never by silent merge.
- **Honest durability reporting** is a D2 service obligation (§7.3 `:628`),
  carried as the typed append outcomes above — the service reports
  `Accepted`/`RejectedStaleParent`/`Unknown` as-is.

---

## 7. BOUNDED DECODE — enforced budgets

| Budget | Value [PROPOSED] | Enforcement |
|---|---|---|
| document objects | `MAX_DOCUMENT_OBJECTS = 2^16` | `read_count` at field 4: documented max **and** remaining-bytes bound (`wire.rs:283`–`:312`) |
| name length | 256 bytes (unchanged, v1 `:155`) | `read_str` cap |
| per-object asset references | 4096 (unchanged, `scene.rs:36`) | `read_count` per section |
| document asset table (derived union) | `MAX_DOCUMENT_ASSETS = 2^20` | decode refuses when the union exceeds it (the F-25 ceiling class) |
| reserved bytes | a `max_reserve_bytes` parameter | the T21 form (`npc_world_save.rs:505`–`:522`): every transient charged at requested capacity; **mandatory, no `u64::MAX` default** |

**The F-24 citation, honestly**: `WIRE_MAXIMUM = u64::MAX` at
`npc_world_save.rs:531`–`:534` is **documented-but-unenforced** (register
F-24; CD-14's ruling is "leave open until the v2 anchor lands; then
mandatory"). This contract is a v2-family anchor landing — it therefore
ships its limits **mandatory at its own decode from day one** (the
`read_count` + ceiling + reserve-budget pattern above), and explicitly does
NOT decide CD-14 for the npc-world side (§10). The 2^20 table ceiling
follows the register's F-25 class (fail-closed, typed, watch-item ceilings)
rather than any unenforced convention.

Corrupted length fields are rejected, never reserved (`wire.rs:283`–`:286`);
the decode reserve is charged against `max_reserve_bytes` passed by the D2
composition boundary — the lesson of F-24 applied to the new anchor.

---

## 8. The D1–D3 staircase — gates and evidence per stage

**D1 — the deterministic authored document** (§7.2 `:604`–`:615`). The six
audit requirements, each with its gate:

| §7.2 requirement | Gate / evidence |
|---|---|
| old `/1` content remains decodable | the v1 battery unregressed; the v1 pins still hash to their identities |
| assetless old content byte-identical | the embed witness: the pinned 64-byte v1 form verbatim inside the v2 document bytes |
| new domain/version only with explicit migration + golden fixtures | the §5.5 fixture set, byte-compared; round-trip re-encode identity |
| deterministic iteration/ID allocation/duplicate handling/failure | the refusal corpus (each RED-able first — the teeth discipline); allocation determinism tests |
| decoder refuses noncanonical order/unknown versions/excessive counts/non-finite/trailing | the corpus above, one test per refusal class |
| runtime never receives mutable access | the value-type surface (§2.2) + a compile-boundary check in the owning crate's battery |

Plus: bounded-decode budgets enforced (§7); old-project migration fixture +
failed-migration non-destructive test (§7.4 `:644` applies to every stage);
fmt/clippy/owning-crate battery; fingerprint/save double-runs byte-identical
for untouched surfaces; count companions per the pin discipline.

**D2 — one project/application service boundary** (§7.3 `:617`–`:630`). The
eight operations verbatim: create/open/close; load/save authored document;
register/read/verify asset; apply a validated edit operation; undo/redo;
derive a play instance; recover from interruption; report
durability/confirmation honestly. Consumers: `hub.rs`, CLI commands, and
tests — all through the boundary, no direct journal+campaign composition
(the audit's `:630`; today's `Project` surface `app.rs:75`/`:115`/`:157`/`:186`
and the asset store surface `assets.rs:158`+ fold into it). Gates: the
service battery (each operation, each typed refusal); the hub rewire with
the hotspot delta recorded (`hub.rs` is 4,880 physical lines — register
§2.4); W11 (editor-cold-interactive) gains its stable workload; the F-15
`assets.rs:153`–`:158` future-consumer prose corrected (the service IS the
consumer — a C1-class doc truth fix that rides D2's lane, recorded here so
it is not lost).

**D3 — product features onto the document** (§7.4 `:632`–`:644`), only
after D1/D2: multiple objects + stable selection/outliner identity;
generalized transform/inspector operations; reusable asset instances vs
definitions; richer scene/component data; first-run sample bootstrap
(owner-gated via CD-06); scripting/behavior attachment (owner-gated via
CD-09's ladder); deterministic project-revision bug reports + timeline
tooling (rides the journal's replay — the determinism pillar). **Every step**
carries: an old-project migration fixture, a failed-migration
non-destructive test, save/reopen equivalence, undo/recovery evidence
(`:644`).

---

## 9. Open decisions — OWNER-GATED (options + one-line recommendation)

| # | Decision | Options | Recommendation |
|---|---|---|---|
| OD-1 | zero-object documents | allow (the D3 empty-project state) / refuse (strict v1 shape) | **allow** — deletion-to-empty is a product necessity; the born fixture stays one-object |
| OD-2 | asset table wire form | derived-only / explicit table section | **derived-only** — one canonical form; no refs-vs-table consistency hazard |
| OD-3 | id allocation | persisted `next_id` watermark / `max+1` at encode | **watermark** — O(1), never-reuse by construction; `max+1` reuses after delete and collides with undo |
| OD-4 | per-object v1 tag in v2 | keep verbatim / strip (−31 bytes/object) | **keep** — the embed/byte-identity witness and per-object versioning; the bytes are metadata-sized |
| OD-5 | budget numbers | 2^16 objects / 2^20 table / 4096 per-object / 256-byte names (as §7) / other | **as proposed** — each independently ratchetable later only via a versioned migration, never silently |
| OD-6 | revision content shape | one content object per revision / per-object refs | **one object** — the v1 single-ref invariant the load/undo walks assume (`scene.rs:218`–`:220`); revisit only if D3 scale demands |
| OD-7 | asset retention/GC | none in D1 (files never deleted) / bounded sweep | **none in D1** — destructive-path policy is CD-11-adjacent and owner-gated |
| OD-8 | migration timing | upgrade-on-next-save / dual-write window | **upgrade-on-next-save** — history immutable, one writer form at a time |
| OD-9 | version gates | dual (domain string + `u32` field, the root-binding form) / string-only (the consequence-batch form) | **dual** — the redundant explicit gate caught by both readers; precedented at `ledger.rs:1121`–`:1122` |
| OD-10 | undo granularity at D2 | revision-level / command-level | **revision-level** — the journal IS the undo log; commands are D3 presentation |

---

## 10. The ratification boundary

Ratifying THIS text authorizes: the D1 lane dispatch (non-gated under the
standing overnight GO once the owner ratifies), bounded to this contract —
schema, identity, ordering, migration, bounded decode as specified in
§2–§7, with §9's open items resolved by the owner's rulings (or taken as
recommended where the owner says "as proposed").

It does NOT decide or authorize: the npc-world `WIRE_MAXIMUM`/CD-14 ruling
(stays open per its own row); asset retention/GC (OD-7 stays owner-gated);
the first-run sample authoring (CD-06); scripting hosts or any new
dependency (CD-09/CD-10 — the dependency-free pillar); D2's service
internals or D3's feature designs (each gets its own brief against this
contract); any change to the root-binding contract (owned by the ledger,
§3.2).

**Acceptance for D0 itself**: this document filed at
`docs/engineering-excellence/designs/R2-D0-scene-document-contract.md`,
indexed by exactly one README file-map row, landed through the lead-review
channel (the lane never merges), with the docs gate green at the landed
tree — and the owner's ratification recorded before any D1 work dispatches.
