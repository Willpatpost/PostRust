# D2-R — the kind-2 storage repair + the byte-accurate kind-2 specification

**Lane record** (the orchestrator folds §9 into the DECISIONS record at
intake). Branch `ee/d2-kind2-repair` off main `5a89be96` (tree
`37bee0b5`, verified equal to `origin/main` at lane start); owner lifted
the gate 2026-12-20 and adopted the desktop handoff
(`~/.local/state/opencode/desktop-evidence-5a89be96/`). Verdict:
**REPAIR DELIVERED + SPEC RETURNED — ratification, live-caller exposure
and rollout are NOT decided here** (they stay owner-gated; the brief's
"Finish D2 before ratification" is satisfied by this record + the
committed repair). Wave-1 sibling: lane S runs the street fixture fix on
the flash side (stagger observed: two sibling cargo legs deferred behind
the probe driver and three gate legs; every heavy leg probed
`pgrep -fa "cargo (test|build)"` first).

Evidence: `~/.local/state/opencode/d2r-evidence/` (PVC) — raw logs of
every run named below.

**D2A AMENDMENT (2026-12-20, branch `ee/d2a-kind2-gaps` off main `9a36ce5c` —
the #341 merge)**: the NEW desktop-handoff wave (package
`PostRust-review-9a36ce5c`, owner-adopted 2026-12-20T17:39Z; archive
`~/.local/state/opencode/desktop-evidence-9a36ce5c/`) owner-adjudicated the
kind-2 gaps inside this record's scope, rerunning the missing-reference case
through public project calls + a fresh service: EVERY saved reference in its
table came back unreadable (attach refused only on the desktop default;
`save_document` and the definition seam accepted-and-persisted on BOTH
compositions), a swapped NONZERO source digest passed every seam (this
record's §9.3 "the base travels nowhere / the publication seams cannot
re-derive it" claim is STALE — the current cook preserves RGBA8 level zero
exactly), and §9.2's minimum-artifact figure omitted the 4 B texel floor
(100 B, not 96 B). D2A closes the three gaps (validation-only + the commit
policy — ZERO format-byte motion, the KEEP list intact at §5), amends §9.2 /
§9.3 and every affected table, recovery case and compatibility claim, and
returns the DECISION LIST to the owners (ratified-ask material stays the
owners'; this record is amended only). Evidence:
`~/.local/state/opencode/d2a-evidence/` (PVC).

---

## 1. The reproduced base behavior (probe recon, this tree)

`d2-refusal-probe.patch` applied ONLY to a disposable copy
(`/tmp/opencode/d2r-probe`, tree `b606ac2c5057695fb5a280b1d2e44be930c168d9`
— equal to `verification.txt`'s declared probe tree exactly; the patch
NEVER touched the lane branch). Run at this Linux pod
(Rust/Cargo 1.99.1, `CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4`, after
stagger-deferring behind the sibling lane's g1 measurement):

    cargo test --locked --offline -p engine-slice --lib \
      desktop_audit_kind_two_publication -- --nocapture
    → exit 101 BY DESIGN (11 failure groups; log
    `probe-recon-run.log`)

Case-separated observations (the log's aggregate count is illustrative,
never a production pin):

| Case | Observed at base (this tree = the reviewed tree) |
|---|---|
| false `source-sha256` (all-zero) | typed + generic + attach + reopen + decode ALL passed |
| `cook-version: 99` | same — passed everything |
| `role: PixelArt` (WorldMaterial header) | same — passed everything |
| `levels: 999` | same — passed everything |
| `artifact-bytes: 1` | same — passed everything |
| changed public `CookedAsset.digest` only | typed PASSED (field outside the envelope) |
| 65×65 declared 2×1 | typed refused; GENERIC persisted; attached; **readback decoded** |
| digest-only manifest | typed refused; GENERIC persisted; attached; **readback decoded** |
| one-byte artifact | typed refused; GENERIC persisted; attached; read failed to decode |
| constructed never-registered reference | attached + persisted; reopened read failed |
| direct 4,443-B manifest write | SUCCEEDED past the 4,096-B contract; changed values displaced a good destination |

## 2. The repair — every production hunk, named

Production seam policy (charter step 10): minimal production seams at
the anchors the review named; tests + docs are the bulk. Six hunks:

1. **`engine-renderer/src/cook.rs` — `validate_cook_manifest_values`
   (new, pub).** The VALUE laws the closed-shape parser never checked:
   `cook-version` names this build's format, `role` names the artifact's
   header role, `levels` names the header count AND the plan's own depth,
   `artifact-bytes` names the actual length, `source-sha256` is 64 hex
   and never the all-zero placeholder class, `extent` cross-checked (the
   existing validator re-run so the function is self-contained). Closes:
   the five wrong values.
2. **`engine-renderer/src/cook.rs` — `validate_cooked_pair` (new,
   pub).** ONE kitchen: bound + closed shape + nine fields + value laws
   + the hardened artifact structure + the identity check + the PUBLIC
   digest contract (`CookedAsset.digest` documented as the artifact's
   identity == embedded == manifest row — a divergence refuses). Zero
   full-artifact copies (every check borrows; no chain
   materialization). Closes: the divergent public digest; makes the
   law one code path everywhere.
3. **`engine-renderer/src/cook.rs` — `write_cooked_manifest` (hardened,
   signature unchanged).** Revalidates the whole triple through the
   kitchen BEFORE touching the destination (the same law
   `write_cooked_artifact` already carried). Closes: the 4,443-B direct
   write and the displaced good destination.
4. **`engine-slice/src/app/scene/assets.rs` — `register_cooked_texture`
   (typed path rerouted onto the kitchen).** The four-call subset stack
   becomes one `validate_cooked_pair(manifest, artifact,
   Some(cooked.digest))` before the store is touched — same classes,
   same preservation, plus the value laws and the public-digest
   contract.
5. **`engine-slice/src/app/scene/assets.rs` — `read_cooked_texture`
   (readback law completed).** Field completeness + value agreement now
   run on readback (base "decoded" the false-extent and digest-only
   pairs). The failure CLASSES stay typed and distinct: `Store(Missing)`
   = the recoverable historical-asset class; envelope/cook refusals =
   structural (never repaired, never silently rewritten). The hardened
   structure pass folds into the load the read owes anyway (one
   structural pass per read — no double hashing).
6. **`engine-slice/src/app/scene/assets.rs` — `attach_asset` +
   `validate_kind_two_commit` (THE PROTECTION POINT).** A NEW kind-2
   reference commits to the authored scene only after its STORED
   envelope exists, hashes to its identity, parses, and passes the
   whole kind-2 text law — ahead of any mutation (document, journal and
   every existing reference preserved on refusal; the service-layer
   `Refusal` vocabulary carries the class name: recoverable
   missing-asset vs structural failure).
   *(D2A AMENDMENT: the protection point MOVED UP to the COMPOSITION
   BOUNDARY — `validate_revision_references`, run by
   `append_under_authority` before ANY journal work — because the owner
   reproduced the gap on doors this hunk did not cover: the raw
   `save_document` and the definition seam persisted a new reference on
   BOTH compositions, every saved reference came back unreadable. The
   boundary is the one journal path EVERY write rides, so ONE policy now
   guards every revision door; the attach-local arm was removed as
   redundant (the boundary covers it), and the kind-substitution naming
   law stays at the door. See §2a.)*

**Deliberately untouched (the preserved contracts):**
`register_asset` (the generic store stays domain-agnostic — its opaque
acceptance is the deliberate low-level contract the existing batteries
pin); `parse_cook_texture_envelope` + `CookedTextureEnvelope` (the
borrowed zero-copy parser — preserved as-is per the brief);
`write_cooked_artifact` (already revalidated at publication, including
the public-digest identity); `CookError`/`CookTextureError`/`AssetError`
enum shapes (byte-identical — every new refusal rides the existing
structural class with a named detail; no API surface change);
`cook_asset`/`cook_texture_envelope`/the artifact builder (zero format
bytes — validation-only repair, the A1 precedent's shape).

**Feature boundary (AMENDED by D2A — recorded):** the kind-2 CONTENT surface
(`CookTextureError`, the envelope builder/parser, typed register/read) stays
`#[cfg(feature = "presentation")]` — exactly the E10 split already on main.
The headless composition (`--no-default-features --features sqlite`) still
compiles no renderer edge (the workflow's own graph guard pins it). What
D2A CHANGED: the kind-2 COMMIT policy is no longer presentation-conditional —
the composition boundary guards EVERY newly introduced kind-2 reference in
EVERY composition. Where the renderer is compiled the gate runs the whole
text law; where it is not, the boundary runs the FEATURE-INDEPENDENT FLOOR:
the named envelope must be reachable in the store and hash to its identity
(the same recoverable/structural classes), and its leading domain tag must
be the `postrust/cook-texture/1` reservation (a foreign kind's bytes under a
texture reference refuse — the recorded naming, never silently reinterpreted;
the tag read is the store's own bounded first-word read — no duplicated
parser, no new renderer edge). The floor guards REACHABILITY and KIND-DOMAIN;
the cook's content law belongs to the renderer compositions. An
already-committed headless record keeps the store's inert-bytes behavior
(the opaque contract), and can never read as usable ANYWHERE (the typed read
gate in every renderer build refuses what the floor did not law-check — and
the headless surface refuses every presentation mode with its typed message).
No new renderer dependency enters any headless build.

### 2a. D2A — the publication-gap repair (the owner's D2 ruling, every hunk named)

The owner's rerun (public project calls, close, fresh service) reproduced
three gaps this record predates; D2A closes them OWNER-SCOPE — the committed
reference must be readable where it is committed, the source claim must be
checkable where it is published, and the spec figures must be right. Seven
production hunks (validation-only + commit policy; the builder, the envelope
format and the store contract carry ZERO bytes):

1. **`engine-renderer/src/cook.rs` — `manifest_source_digest` (new, pub).**
   The manifest's `source-sha256` row through the SAME bounded, closed,
   duplicate-free table parse `manifest_artifact_digest` carries (a manifest
   without the row refuses). One text law per function; the manifest is
   ≤ 4 KiB, so the parse is a bounded text walk — no artifact byte touched.
2. **`engine-renderer/src/cook.rs` — `validate_source_claim` (new, pub).**
   THE SOURCE-CLAIM LAW: the row must equal SHA-256 over the artifact's
   RGBA8 LEVEL ZERO — the generator's own base passthrough makes level zero
   the authored base byte-for-byte AT EVERY ROLE (witnessed: all four roles
   × 1×1/8×8/33×17/45×27, `the_level_zero_preserves_the_source_base_at_every_role_and_pins_the_spec_table`),
   so the claim is re-derivable at every seam that validates the pair. The
   bytes are BORROWED (the caller's own buffer); ONE hash pass over
   the level-zero span; no copy, no whole-artifact re-read. WHAT IT PROVES:
   the claimed pixel content is CONSISTENT with the stored pixels. WHAT IT
   CANNOT PROVE: the author, the license, the source's real identity — a
   consistent claim can still be somebody else's true digest of other
   content (authentication stays an owner decision; the error text says so).
3. **`engine-renderer/src/cook.rs` — `validate_cooked_pair` (kitchen, step 5
   added).** The claim runs INSIDE the one kitchen, after the artifact's
   structure pass has bounded the level table (the level-zero slice comes
   from the validated rows — no second structural pass anywhere). Every
   validate-only seam therefore gains the law at once: typed registration
   (`register_cooked_texture`), the PAIRED WRITER (`write_cooked_manifest`),
   the composition boundary's commit gate, and the read seam's text law.
   The all-zero placeholder class still refuses EARLIER (the values law) —
   the classes stay distinct. `write_cooked_artifact` carries no manifest
   and is unchanged (artifact-side only, per the intake fold).
4. **`engine-slice/src/app/scene/assets.rs` — the boundary
   (`validate_revision_references`, new; `append_under_authority` calls it).**
   The ONE policy for newly introduced references: before ANY journal work,
   the candidate's asset union (objects AND definitions — `asset_table()`,
   the deduplicated canonical union) is merged against the held value's; a
   NEW kind-2 reference (present in the candidate, absent from the held —
   only the CHANGED references are ever validated; a no-op save never
   reaches the boundary) commits only through the composition's kind-2
   gate. The merge walk is linear in the held union, allocation-free beyond
   the two derived tables, no store read for an unchanged reference.
   REOPEN is NEVER gated — an old damaged project stays openable and
   repairable; re-introduction (the restore/duplicate seams carry a held
   reference back as NEW) passes the gate again, so the heal runs BEFORE
   the reference re-enters a revision.
5. **`engine-slice/src/app/scene/assets.rs` — `validate_kind_two_commit`
   split by composition.** The presentation arm is the whole law unchanged
   (envelope exists + identity + parse + kitchen). The headless arm is the
   FEATURE-INDEPENDENT FLOOR (the charter's viable-check branch: no new
   renderer edge, no duplicated parser): reachability + identity via the
   store's own read (the same two classes named), then the leading domain
   tag through the store's bounded first-word read (`engine_core::Decoder`,
   `MAX_TAG_LEN`) against the reservation — `COOK_TEXTURE_DOMAIN` un-cfg'd
   as the store-side naming law every composition shares. The narrower
   alternative (refuse EVERY newly introduced kind-2 reference headless as
   an unsupported operation) is a STRICTER tightening, offered to the owners
   in the decision list — the floor is the implemented, least-privilege
   shape: a headless-committed pair still never reads as usable anywhere.
6. **`engine-slice/src/app/scene/assets.rs` — `attach_asset` door + removed
   local arm.** The attach-local gate is REMOVED as redundant (the boundary
   covers every append this door makes); the kind-substitution refusal
   (the recorded naming) stays at the door, ordered before the boundary's
   law; empty-scene and unknown-id refusals unchanged.
7. **`engine-slice/src/app/scene/assets.rs` — `read_cooked_texture` +
   `assets.rs` comment/message corrections.** The typed read now runs the
   source-claim law AFTER the load, against the level-zero bytes the load
   ALREADY MATERIALIZED (one hash pass; no copy; the structure pass stays
   exactly once). The reader's minimum-length message and the class-2 test
   comment name the true floor: 100 B (72 + 24 + 4 — a payloadless
   artifact is never admissible; the pre-amendment text carried §9.2's
   96 B figure; no behavioral refusal class moved: a 96–99 B artifact
   already refused at the level-packing law).

**Deliberately untouched by D2A (the preserved contracts):** `cook_asset`
and the whole builder (the authoring law already verifies the row against
the actual base — and the level-zero identity makes the published claim
re-derivable WITHOUT it re-checking anything new); `register_asset` (the
opaque store contract — the generic seam STILL publishes doctored envelopes,
deliberately); `parse_cook_texture_envelope`/`CookedTextureEnvelope` (the
borrowed zero-copy parser); `CookError`/`CookTextureError`/`AssetError`
enum shapes (every new refusal rides the existing classes); the §5 KEEP list
layout/version/64-MiB/manifest-limit/low-level-store — ALL stand; the #332
sampler surface (`renderer.rs`, `corner.rs`, `render_corner.rs`,
`render_mip_levels.rs`) — ZERO bytes; pins, selftest mirrors and workflow
files — ZERO bytes; `render_street_product.rs` — ZERO bytes (one-writer).

**The D2A test map (observation → permanent test):**

| Owner observation (the rerun) | Permanent test |
|---|---|
| missing reference: attach refused only on desktop default; document + definition accepted on BOTH; unreadable after reopen | `every_revision_door_guards_a_newly_introduced_texture_reference` (assets.rs — every door × four content classes × clean projects; honest control commits + reads at every door) |
| refusal must leave the project whole | `a_refused_publication_leaves_memory_journal_backup_and_store_untouched` (assets.rs — memory, journal, store, assets, PRIOR BACKUP byte-identical; restore trace) |
| ordinary edits; damaged-project recovery | `ordinary_edits_validate_only_changed_references_and_damaged_projects_stay_repairable` (assets.rs — changed-only validation; open ungated; re-introduction gated; heal + restore witnessed) |
| swapped NONZERO source digest accepted end to end | `a_swapped_nonzero_source_digest_refuses_at_every_project_seam` (assets.rs) + `a_swapped_nonzero_source_digest_refuses_at_the_pair_seams_and_preserves_the_destination` (cook.rs — kitchen + paired writer + destination preserved + class order + 512² panel) |
| headless doors accepted-and-persisted everything | `the_headless_composition_guards_newly_introduced_texture_references` + `the_headless_floor_keeps_damaged_projects_openable_and_repairable` (assets.rs — cfg(not(presentation)); floor classes + floor pass + heal) |
| §9.2 figures (100 B floor; role/shape bytes) | `the_level_zero_preserves_the_source_base_at_every_role_and_pins_the_spec_table` (cook.rs — prints the corrected panel; asserts the exact figures) |

## 3. Behavior definitions (the charter's step 5)

- **Malformed pre-existing objects — never silently rewritten.** A
  malformed pair persisted before the repair (the base's generic
  persistence — deliberately preserved) reopens on the repaired build
  carrying its identity and file EXACTLY as written. Every seam that
  would USE it refuses typed: commit (structural class), readback
  (structural class), the direct writers (refuse to publish it again).
  Nothing rewrites, deletes, or "repairs" the bytes; the evidence
  stands. The witnessed behavior: the file's bytes are asserted
  unchanged after every refusal and after the re-cook beside it
  (`a_pre_existing_malformed_pair_is_refused_and_never_rewritten`).
- **Recoverable missing historical asset — distinct class.** A
  referenced identity the store does not hold refuses the commit typed,
  named as the RECOVERABLE missing-asset class (restore the file at its
  identity, retry; content addressing heals); the read surface carries
  the same distinction (`AssetError::Missing` vs the structural
  classes). The heal is demonstrated end to end: registering the same
  identity republishes it and the SAME reference then commits + reads
  (`attaching_a_missing_historical_asset_refuses_recoverable_and_heals_on_registration`).
- **Dedup.** Re-registration of the same cooked pair = ONE asset
  (`Reused`, same reference, the receipt recorded); re-attachment of a
  recorded reference is the pipeline's no-op. Pinned at the commit gate
  (`dedup_and_kind_substitution_hold_at_the_commit_gate`) on top of the
  existing round-trip/dedup matrices.
- **Kind substitution.** The same identity under a different kind
  refuses ("already referenced as a different kind" — the recorded
  naming, never reinterpreted); a kind-2 reference never reads under a
  mesh kind and vice versa (the existing kind-mismatch pins hold). The
  substitution refusal fires BEFORE the kind-2 gate (the recorded-naming
  law orders first).
- **Preservation on refusal.** Every refusal path in the repair was
  tested with the preservation rule: no identity name written, no scene
  record, no journal append, the good destination (manifest writer) and
  every existing reference untouched; the honest control accepted
  beside the refusals in the same project.
- **No extra full-artifact copy on the relevant paths.** The kitchen
  consumes borrowed slices only (`&str` manifest ≤ 4 KiB, `&[u8]`
  artifact = the caller's own buffer); the registration/commit gates
  add NO second whole-artifact copy — the containment witness
  (`the_kind_two_gates_add_no_full_artifact_copy`, 1024² rung) re-pins
  the A2 zero-copy law against the kitchen primitives and PRINTS the
  window's VmHWM (printed, never asserted — the E2 residency
  discipline). The attach gate's file read is the existing `read_asset`
  buffer (the decode caller's own contract), not an added copy. The
  read path validates the artifact structure EXACTLY ONCE (the load it
  owes).
- **Structural failure vs recoverable missing** — named in every
  refusal's own message (service seam) and in the typed error classes
  (store seam): structural = "fail closed, never repaired, never
  silently rewritten"; recoverable = "restore the asset file and retry
  (content addressing heals)".

## 4. Probe case → permanent test map (each case, focused)

| Probe case | Permanent test (file) |
|---|---|
| five wrong values past typed | `the_five_contradicting_manifest_values_refuse_typed_registration` (assets.rs) + `the_pair_kitchen_refuses_each_contradicting_row_and_keeps_the_honest_pair` (cook.rs, unit seam) |
| changed public digest | `the_divergent_public_digest_refuses_typed_registration` (assets.rs) + the public-contract arm of the cook.rs kitchen test + the writer-seal arm of `a_refused_manifest_write_preserves_the_existing_destination` |
| false extent / digest-only (generic persisted + decoded) | `generic_publication_cannot_commit_an_unusable_kind_two_reference` (assets.rs — typed refuses, generic persists inert, commit refuses, readback refuses, file never rewritten) |
| one-byte artifact | the third pair of `generic_publication_cannot_commit_an_unusable_kind_two_reference` (+ the existing A1 class-2 pin) |
| constructed never-registered reference | `attaching_a_missing_historical_asset_refuses_recoverable_and_heals_on_registration` (assets.rs) |
| 4,443-B direct manifest write + displaced destination | `a_refused_manifest_write_preserves_the_existing_destination` (cook.rs — oversize + every doctored row + digest-only + mutated artifact, destination asserted unchanged each time) |
| dedup + kind substitution at the gate | `dedup_and_kind_substitution_hold_at_the_commit_gate` (assets.rs) |
| pre-existing malformed, never rewritten + re-cook | `a_pre_existing_malformed_pair_is_refused_and_never_rewritten` (assets.rs) |
| no extra copy | `the_kind_two_gates_add_no_full_artifact_copy` (assets.rs) |
| authoring-text golden | `the_manifest_text_pins_the_authoring_golden` (cook.rs — the nine-row pin; pre-change golden, see §9.10) |

Coverage checklist (charter step 5): missing object ✓, one-byte
artifact ✓, incomplete fields (digest-only) ✓, false extent ✓, the five
wrong values ✓, divergent public digest ✓, oversized direct manifest ✓,
good destination preserved on refusal ✓, existing references preserved
✓, no extra full-artifact copy ✓, structural vs recoverable named ✓,
dedup ✓, kind substitution ✓.

## 5. KEEP / HOLD ledger (owner-adopted, non-negotiable)

KEPT (all re-verified by the gates below): PRCOOK02 + `COOK_VERSION`
2; the existing 64 MiB WHOLE-ARTIFACT budget (header + level table +
payload — unchanged constant `COOK_ARTIFACT_MAX_BYTES`, unchanged
enforcement points); the 4,096-byte manifest limit (now enforced AT the
manifest writer too — the limit itself unchanged); no full 4096² RGBA8
admission (the 64 MiB ceiling excludes it arithmetically — the budget
control's asserts unchanged); v1 re-cook (the repair demonstrates
regeneration-is-migration); separate whole-object and artifact
identities (the two-identity law pinned unchanged); the
`postrust/cook-texture/1` reservation (the domain tag untouched — the
envelope format is BYTE-UNCHANGED by this repair: validation-only).

HELD (no ratification attempted): public compatibility promises; live
import / live caller exposure; automatic migrations; valuable projects.
The acceptance tightening (base-accepted doctored pairs now refuse) is
RECORDED here for the ratification package — the migration-free shape
the A1 repair established ("nothing to migrate: validation-only").

## 6. Gates (measured at the lane head; pins are the orchestrator's per
the lease law)

All from THIS pod (Linux x86_64, Rust/Cargo 1.99.1 per the pinned
toolchain; `CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4` on every heavy leg;
stagger: `pgrep -fa "cargo (test|build)"` probed before every leg — two
sibling legs honored: the D1 hop's g1 measurement before the probe
recon, the D1 review's render_corner/render_mip_levels runs before the
gate chain; raw logs in `~/.local/state/opencode/d2r-evidence/`, each
named below):

- **fmt** — `cargo fmt --all -- --check` → exit 0 (`gate-fmt-postfix.log`
  + the final batch; two formatting passes folded — one on the new test
  code, none outstanding at the delivery head).
- **clippy workspace** — `cargo clippy --locked --workspace --all-targets
  -- -D warnings` → exit 0 at the delivery head
  (`gate-final-batch.log`; the intermediate run `gate-clippy-workspace-full.log`
  caught TWO findings in my own new code, both fixed here: (1) one
  `clippy::err_expect` in the new renderer test — `.err().expect(…)` →
  `expect_err`, test-only; (2) seven `clippy::doc_lazy_continuation`
  errors from one doc line starting with `+` (rustdoc reads it as an
  unordered-list marker) — the doc rewrapped. The pre-fix workspace run
  had masked (2) behind the renderer failure — disclosed; both were
  found by THIS lane's own gates, not by review). The other two
  workflow-verbatim clippy legs: slice `--no-default-features
  --features sqlite --all-targets` → 0 (`gate-clippy-headless.log`);
  slice `--no-default-features --features presentation --lib --bins`
  → 0 (`gate-clippy-pres-nosqlite.log`).
- **count selftest** — `bash scripts/ci-count-gate-selftest.sh
  all-cases-green` → "all cases green", exit 0 (`gate-selftest.log`;
  this lane touches NO pin and NO selftest mirror — lease law).
- **slice lib (default composition)** → **767 passed / 0 failed /
  3 ignored**, exit 0 (`gate-slice-lib-final.log` + the final batch;
  total 770 = base 763 + the lane's 7, name-verified by the same-day
  `--list` comm diff — see §7).
- **renderer lib** → **386 passed / 0 failed / 1 ignored** (base 383 +
  the lane's 3; `golden-head-and-crosscheck.log`); **renderer package**
  (`--all-targets`) → **468 passed / 0 failed / 1 ignored**
  (`gate-final-batch.log`: lib 386 + the 82 integration tests — the
  base package 465 + this lane's 3, EXACTLY; the SPV pin oracle 20/20
  in the same run. The #325-era "465/0/1/9" pin's result-line count is
  not re-derived here — the PASS total is the figure of record; the
  orchestrator's verbatim awk governs at the hop).
- **feature matrix — default**: `cook_storage` 5/0/2i, `replay_fixture`
  5/0, `replay_seek` 17/0, `replay_transfer` 14/0, `street_product` 12/0
  — every leg exit 0 (`gate-matrix-default.log`).
- **feature matrix — headless** (`--no-default-features --features
  sqlite`): compile check 0; **the graph guard CLEAN** (no
  engine-renderer/engine-shell/sdl node in the headless composition —
  the workflow's own guard shape); every leg GREEN exit 0
  (`gate-final-batch.log`): lib **382/0/2** (the headless lib count is
  unmoved by construction — the lane's tests are presentation-gated),
  bins 17/0, `headless_surface` 5/0, `presentation_feature` 2/0,
  `replay_fixture` 5/0, `replay_seek` 17/0, `replay_transfer` 14/0,
  `street_product` 12/0; **fingerprint parity** headless == default OK.
- **feature matrix — presentation without sqlite**
  (`--no-default-features --features presentation`): the typed
  backend-refusal battery 1/0, exit 0 (`gate-matrix-pres-nosqlite.log`).
- **doc legs ×2** (`RUSTDOCFLAGS="-D warnings"`, headless shape +
  default) → both exit 0, zero warnings (`gate-docs.log`; the pr330
  HIGH-1 bare-`-D` fault class checked — the quoting is correct).
- **ci-docs-gate** → all cases green; **register-drift** → all marked
  claims green; **dep-census** → 4/4/0/12/18 ALL FIVE green (zero new
  dependencies — the pillar intact) (`gate-docs.log`).
- **devices (lavapipe — SOFTWARE device class, never a physical
  claim)**: the pod's user-local stack (the street-evidence launch
  kit's env: `VK_ICD_FILENAMES` → lvp-local-icd.json, the trixie
  loader/LLVM-19 tree, the Khronos validation layer, SDL offscreen):
  `cook_storage --ignored` → **2 passed / 0 failed / 5 filtered out**,
  exit 0 (`gate-devices-lavapipe.log`; the first attempt failed
  0.30s for a GATE-WIRING reason only — the env was missing from my
  first driver; fixed to the launch kit's env, re-run green — the
  failed log `gate-devices.log` retained beside the green one).

**(D2A gates — 2026-12-20, this lane head `ee/d2a-kind2-gaps`; this pod,
Rust/Cargo 1.99.1, `CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4`, every heavy
leg stagger-probed — one sibling cargo residency observed, deferred/
retried per the lease; raw logs under
`~/.local/state/opencode/d2a-evidence/`, each named below):**

- **reproduction** — the owner's `storage-diagnostics.patch` applied
  (`git apply --check` then apply) ONLY to a disposable export of
  `9a36ce5c` (`/tmp/opencode/d2a-repro`; the patch NEVER touched the lane
  branch): default + headless runs print the owner's own table exactly
  (`ai-reproduce.log` — attach refused only on the desktop default;
  document + definition accepted on BOTH; the swapped nonzero digest
  accepted end to end; the printed spec panel: every role 1×1 → 100 B,
  WorldMaterial 8×8 → 4 levels/508 B, single-level roles 8×8 → 352 B,
  base_identical=true at every rung).
- **fmt** — `cargo fmt --all -- --check` → exit 0 (the new code went
  through one format pass; no outstanding diff).
- **clippy ×3** — workspace `--locked --all-targets -D warnings` → 0;
  headless (`--no-default-features --features sqlite --all-targets`) → 0;
  presentation-without-sqlite (`--no-default-features --features
  presentation --lib --bins`) → 0 (`gate-clippy.log`).
- **slice lib** — default **799 passed / 0 failed / 3 ignored**; headless
  **409 passed / 0 failed / 2 ignored** (`aii-slice-lib-both.log`).
- **slice --all-targets (default)** — every target green, exit 0
  (`gate-slice-alltargets.log`; the cook_storage ladder, the cli_corpus
  joint acceptance, the street-product batteries, the hub corpus, the
  replay/seek/transfer legs and the census shards all included).
- **renderer package** — lib **388 passed / 0 failed / 1 ignored** + the
  integration shards green, exit 0 (`gate-renderer-package.log`).
- **E10 headless gate (the workflow's own clauses, run verbatim)** —
  compile 0; GRAPH GUARD CLEAN (no engine-renderer/engine-shell/sdl/ash/
  vulkan/naga/cmake node in the headless composition); lib + bins +
  `presentation_feature` (5) + `headless_surface` (2) green; FINGERPRINT
  PARITY headless == default (`gate-e10-matrix.log`); the headless matrix
  legs: replay_fixture 5, replay_seek 20, replay_transfer 14,
  street_product 14 — all exit 0; the presentation-only typed
  backend-refusal battery 1/0.
- **scripts** — `ci-count-gate-selftest.sh all-cases-green` → "all cases
  green", exit 0; `register-drift-check.sh` → "all marked claims green";
  `dep-census.sh` → "all five counts green" (`gate-scripts.log` —
  re-run after the final record amendments, same exit-0 trio).
- **golden witnesses** — head goldens green in the renderer lib run
  (zero builder bytes); the base-tree cross-check GREEN on `9a36ce5c`
  (`golden-base-crosscheck.log`, `GOLDEN-EXIT=0`; §9.10).
- **devices** — UNCHANGED from §6's lavapipe leg (D2A moves no device
  code; the cook_storage ladder re-ran in the all-targets leg above).

## 7. Count deltas (the lease law — recorded, never pinned here)

New permanent tests — the measured deltas the composed head will carry
(the orchestrator measures + pins; this lane touched NO expected= pin,
NO selftest mirror, NO workflow file):

- **slice lib**: default composition **+7 passed** (763 → 770 total,
  the 3 ignored unmoved; the seven names: the five-values battery, the
  divergent-public-digest battery, the generic-publication battery, the
  missing-historical heal, the pre-existing-malformed-never-rewritten,
  the dedup+kind-substitution battery, the no-extra-copy witness —
  comm-diff name-verified against the base tree's `--list`). **HEADLESS
  shape +0** — every new test is `#[cfg(feature = "presentation")]` (the
  E10 boundary holds; the headless lib count is unmoved by
  construction, re-proven by the graph guard + the headless matrix run).
- **renderer lib**: **+3 passed** (383 → 386, 1 ignored unmoved — the
  pair-kitchen battery, the manifest-writer preservation battery, the
  authoring-text golden). Renderer package projection: +3 on the
  #325-era 465/0/1/9 pin (the final-batch measurement is the figure of
  record; the pin itself is the orchestrator's at the hop).
- **test binaries**: UNMOVED (no new test binaries — the ten tests join
  the two existing batteries' binaries); **g1 result lines**: UNMOVED
  (the listed-binary set unchanged; the heavy passed/ignored sums MOVE
  by the same +7 (lib) / the renderer leg carries its own +3);
  **Windows**: platform-uniform additions (no platform cfgs).
- The count selftest's structural cases stay green at this head
  (measured — §6); the pin literals themselves are untouched.

**(D2A count deltas — 2026-12-20, recorded, never pinned here; the
orchestrator measures + pins the composed head):**

- **slice lib, default composition: +4 passed** (the four D2A batteries —
  the door matrix, the refusal-invariance witness, the changed-references/
  recovery law, the digest-swap project seams; the diagnostic patch's own
  two tests NEVER landed — disposable copies only, per the lease law).
- **slice lib, headless shape: +2 passed** (the floor's door battery + the
  floor's recovery law; the E10 boundary holds — no renderer edge entered,
  the graph guard re-proved clean).
- **renderer lib: +2 passed** (the source-claim law battery + the
  level-zero/spec-table witness); renderer package projection: the same +2
  on the lib shard (the integration shards carry no new tests).
- **test binaries UNMOVED** (no new listed binaries); **g1 result-line
  set UNMOVED**; Windows legs: platform-uniform additions (no platform
  cfgs). Expected-count literals, the selftest mirrors and the workflow
  files: ZERO bytes moved by this lane.

---

## 8. (reserved for the orchestrator's intake record)

## 9. THE KIND-2 SPECIFICATION — the ratification package
(byte-accurate; every figure source-verified at the lane head; the
design answers the brief's "byte order, lengths, required values,
rollback-reader behavior, recovery from already-written kind 2,
pre-change golden files, and a compatibility matrix")

### 9.1 The envelope — `postrust/cook-texture/1`

The stored-object form the persistence store admits (the raw-artifact
refusal at admission — no leading domain tag — is the motivating
finding that made the envelope necessary; pinned by
`a_raw_prcook_artifact_refuses_admission`). Byte layout, ALL integers
little-endian, every section length-prefixed by a u64 byte count
(the house wire discipline; `write_str` = `write_bytes` = u64 count +
raw bytes):

| Offset | Width | Field | Value / bound |
|---|---|---|---|
| 0 | 8 | domain-tag length | 23 (u64 LE) |
| 8 | 23 | domain tag bytes | `postrust/cook-texture/1` (ASCII; the trailing `1` is the envelope's format version — ANY envelope change bumps it to a NEW domain) |
| 31 | 8 | manifest length | `m` (u64 LE), `m ≤ 4096` (`COOK_MANIFEST_MAX_BYTES`) |
| 39 | m | manifest text | UTF-8; §9.3 |
| 39+m | 8 | artifact length | `a` (u64 LE), `a ≤ 67,108,864` (`COOK_ARTIFACT_MAX_BYTES` = 64 MiB, WHOLE-artifact incl. header + level table) |
| 47+m | a | PRCOOK02 artifact | §9.2, LAST (load-path economy: the reader extracts it as a zero-copy slice) |

Hard rules enforced at parse (`parse_cook_texture_envelope` — the
borrowed parser, preserved): the domain tag must equal the reservation
exactly (a foreign kind's bytes under a texture reference refuse typed);
the manifest length is bounded BEFORE any byte is read; the artifact
length is bounded BEFORE any section work; the declared artifact length
must consume the remainder EXACTLY (no trailing bytes, no truncation);
the artifact is a BORROWED slice inside the caller's buffer and the
manifest a borrowed `&str` (zero-copy — the A2 repair; the 22,370,338 B
`split_off` re-allocation is gone and stays gone). Envelope total
length = `47 + m + a` (three u64 prefixes = 24 B + the 23-byte tag).
Worked example (65×65 fixture, measured): the round-trip battery pins
`envelope_len == 8 + 23 + 8 + m + 8 + a`.

### 9.2 The artifact — PRCOOK02 (v2)

`COOK_MAGIC = "PRCOOK02"` (8 B; the trailing `02` moves in lockstep
with `COOK_VERSION = 2`). Header 72 B fixed:

| Offset | Width | Field | Required value |
|---|---|---|---|
| 0 | 8 | magic | `PRCOOK02` |
| 8 | 4 | version | `2` (u32 LE) |
| 12 | 1 | role discriminant | 0 WorldMaterial / 1 PixelArt / 2 GlyphAtlas / 3 ProceduralSceneAlbedo (any other value refuses) |
| 13 | 3 | reserved | canonical zero (nonzero refuses — noncanonical) |
| 16 | 4 | width | u32 LE, `1..=16384` (`COOK_MAX_EXTENT`) |
| 20 | 4 | height | u32 LE, `1..=16384` |
| 24 | 4 | levels | u32 LE, `1..=`; must equal the role's plan depth `1 + ilog2(max(w,h))` (the planner is the single source; floor-rule extents `(w>>k).max(1)` per level) |
| 28 | 4 | texel bytes | exactly `4` (RGBA8 — any codec is an owner decision, none exists) |
| 32 | 8 | payload length | u64 LE, = sum of the level lengths |
| 40 | 32 | digest | SHA-256 over `header[0..40] ‖ level table ‖ payload` (the v2 domain — the digest row itself excluded; metadata AND bytes are bound: a doctored role/extent/level row cannot ride a foreign digest) |

Then the level table: `levels` rows × 24 B (LE: width u32, height u32,
offset u64, length u64), floor-rule extents against the BASE, tight
4-B/texel lengths, contiguous ascending offsets from 0, no gaps/overlap.
Then the payload: the levels' RGBA8 texels concatenated in chain order.
**Smallest admissible artifact: 100 B (D2A correction — the 72 B header +
one 24 B level row + the 4 B RGBA8 texel floor: a payloadless artifact is
never admissible; the pre-amendment text carried 96 B, omitting the texel;
the reader's minimum-length message names the true floor).** The 64 MiB
whole-artifact ceiling (incl. header + table) — KEPT unchanged (owner:
"Keep that ceiling") — still bounds the largest square CHAIN-bearing extent
at **3547²**; a 2048² chain packs
22,369,980 B total (72 + 288 + 22,369,620; 12 levels — charter-exact,
re-derived at the A2 repair); a full 4096² RGBA8 chain does NOT fit
(89,478,484 B payload) and neither does its single level (67,108,960 B)
— no full 4096² admission exists at any entry point (the same cap at
writer + both readers, enforced identically; the budget control's
asserted refusal totals pin it). The whole-file golden: the 45×27
fixture's artifact digest pins format-level cross-platform
(`27eee991…60d43`, `the_artifact_bytes_pin_a_format_level_golden_digest`).

**The role/shape table (D2A correction — MEASURED at the D2A lane head; the
panel prints from `the_level_zero_preserves_the_source_base_at_every_role_and_pins_the_spec_table`)**:
ONLY WorldMaterial carries the full chain today — the other three roles are
single-level (the generator derives the full chain; the role's plan says how
much of it the runtime uploads, and the cook emits what the runtime consumes):

| Role | 1×1 | 8×8 | 33×17 | 45×27 |
|---|---|---|---|---|
| WorldMaterial | 1 level, 100 B | 4 levels, 508 B | 6 levels, 3144 B | 6 levels, 6556 B |
| PixelArt | 1 level, 100 B | 1 level, 352 B | 1 level, 2340 B | 1 level, 4956 B |
| GlyphAtlas | 1 level, 100 B | 1 level, 352 B | 1 level, 2340 B | 1 level, 4956 B |
| ProceduralSceneAlbedo | 1 level, 100 B | 1 level, 352 B | 1 level, 2340 B | 1 level, 4956 B |

(All sixteen rungs: base_identical=true — level zero IS the source base at
every role and shape; the 45×27 WorldMaterial rung IS the golden fixture's
6556 B; the 65×65 fixture the review reran: 7 levels, 22,600 B artifact [fold at intake, D2AREV LOW-1: the 22,772 figure was WRONG — measured 22,600 = 72 header + 168 level rows + 22,360 payload (desktop rtx/main.log:87/90 + composed:114; the envelope figure 22,990 is the separate row); zero behavioral load].)

### 9.3 The manifest (the authoring text inside the envelope)

UTF-8, LF-terminated, `≤ 4096` B, header row + NINE key rows from a
CLOSED table (unknown keys, duplicate rows and non-row lines refuse);
one line per value (a line break inside name/license refuses at
authoring — no row injection/shadowing). Row order as emitted by the
cook (row ORDER carries no parse law — the closed-table parser is
order-free; the writer's order is deterministic, and the golden pins
it):

```text
postrust-cook-manifest v1
name: <authored name, one line>
license: <license text, one line>
source-sha256: <64 lowercase hex — SHA-256 over the SOURCE RGBA8 base>
cook-version: 2
role: <WorldMaterial|PixelArt|GlyphAtlas|ProceduralSceneAlbedo>
extent: <W>x<H>
levels: <plan depth>
artifact-bytes: <artifact byte length>
artifact-sha256: <64 lowercase hex — the artifact's v2 digest>
```

REQUIRED VALUES (the D2-R value laws, enforced at EVERY seam that
publishes or reads a pair — `validate_cook_manifest_values` +
`validate_cooked_pair`): `cook-version` == 2 == the artifact's header
version (one contract, never three); `role` == the header role's name
(the discriminant is the runtime's table); `levels` == the header's
level count == the plan's depth for that role+extent; `artifact-bytes`
== the artifact's actual length; `source-sha256` == 64 hex characters
AND never the all-zero digest (the placeholder class: the authoring
boundary verifies the row against the actual base — `cook_asset`
refuses a stale/placeholder/conflicting provenance there — and the
publication seams refuse the zero signature because a zero digest names
no source); `extent` == the header's `WxH`. Completeness: all nine rows
present (a digest-only manifest refuses). (D2A) The source row also passes the
SOURCE-CLAIM LAW at BOTH the publication and the read seams
(`validate_source_claim`, kitchen step 5): the row must equal SHA-256
over the artifact's RGBA8 LEVEL ZERO — the bytes every role's generator
passes through from the authored base (level zero == the source bytes at
every role and shape, witnessed), so the claim is re-derivable from the
stored artifact alone. The law's scope, stated exactly: it verifies the
CONSISTENCY of the claimed pixel content against the stored pixels; it
CANNOT certify the license, the author, or the source's real identity (a
consistent claim can still be somebody else's true digest of other
content — authentication of provenance stays an owner decision). The
authoring law is unchanged (`identity.source_sha256 ==
sha256(source.bytes)` is checked before any artifact exists); what D2A
corrects is the disclosure: the base DOES travel inside the envelope —
as level zero, exactly preserved — so the publication seams CAN and now
DO re-derive the claim there (content consistency only).

### 9.4 The three identities (+ the public field)

| Identity | Domain | Where it lives | Who checks it |
|---|---|---|---|
| store identity (`AssetRef::hash`) | SHA-256 over the WHOLE stored envelope (length prefixes + tag + manifest + artifact) | the scene record's 32 B + the store file name (`assets/<64 lowercase hex>`) | the store (stat/hash/verify/dedup/reimport) |
| embedded cook digest (`artifact-sha256` row == header digest) | SHA-256 over the artifact's canonical v2 domain (header[0..40] ‖ table ‖ payload) | the manifest row + the artifact header | the hardened reader (identity check), the kitchen |
| source SHA-256 | SHA-256 over the authored RGBA8 SOURCE base | the manifest's `source-sha256` row (authoring-side; the RUNTIME never reads it) | the authoring boundary (`cook_asset`); **(D2A)** the publication AND read seams re-derive it against the artifact's RGBA8 level zero (`validate_source_claim` — content consistency only, never author/license certification) |

NEVER CONFLATED (the round-trip battery pins the distinctness: the
whole-envelope identity ≠ the embedded digest — different domains,
different values). THE PUBLIC FIELD CONTRACT (the desktop review's
struct-digest resolution): `CookedAsset.digest` is documented and now
ENFORCED as the artifact's identity — equal to the embedded digest and
the manifest's row at every seam that holds the pair (typed
registration; both direct writers). The field itself travels OUTSIDE
the serialized envelope (the envelope carries manifest + artifact only);
a divergence between the public field and the bytes refuses typed with
its own detail. The store's identity is never the cook digest, and the
cook digest is never the file name.

### 9.5 The scene record (the versioned authored scene)

Per object, the asset-reference section (`postrust/editor-scene/assets/1`,
written only when references exist — absent is the assetless form,
byte-identical to the pre-asset format): u64 count, then per reference
`u64 kind discriminant` + `u64 32` + the 32 identity bytes (48 B per
reference). `AssetKind::CookedTexture` == discriminant **2** (0
StaticMesh, 1 SkinnedMesh), fail-closed BOTH ways: a reader that does
not know the discriminant refuses typed; this build refuses every value
past 2. The collection is canonical: strictly ascending by identity, one
reference per identity (§7 of the scene law; a section with zero
references refuses — the empty form is ABSENT). Document cap:
`MAX_SCENE_ASSETS` = 4096 references per object. The document is
`postrust/editor-scene/2` (version 2, dual version gate); the born/moved
object pins remain inside it (the embed property). KIND 2 IS UNDERSTOOD
BY THE NORMAL SCENE CODEC — a project may already carry kind-2 records
(§9.9 recovery; assuming none exist is unsafe).

### 9.6 Byte order + limits summary

All integers little-endian (the house wire discipline — no platform
byte-order variance; identical inputs produce identical bytes on every
platform). Counts/lengths: u64. Limits: manifest ≤ 4,096 B; artifact ≤
67,108,864 B (64 MiB, whole); extent axes ≤ 16,384; envelope domain tag
≤ 65,536 B (`MAX_TAG_LEN`); asset payload ≤ `MAX_BYTE_LEN` (4 GiB —
the store's bound, above the envelope's own ceilings). Determinism: the
cook is pure + fixed-order (the generator, the digest, the manifest
text, the packing — no hash-map iteration, no clocks, no randomness;
the golden pins prove it cross-platform).

### 9.7 The validation law per seam (post-repair)

| Seam | Runs |
|---|---|
| `cook_asset` (authoring) | extent domain; one-line identity fields; source-digest == base's actual hash; checked size budget BEFORE chain generation; RGBA8 source law; tight packing; generator/plan agreement; manifest ceiling; emits digest-bound v2 artifact + deterministic manifest |
| `write_cooked_artifact` | artifact-side revalidation BEFORE the destination is touched (public digest identity included — PRE-EXISTING at base; the §2 untouched-list seam; runs NO manifest-text laws) — folded per review LOW-1 at intake 2026-12-20: the original cell read "whole-pair revalidation (kitchen)"; this seam runs the artifact side only |
| `write_cooked_manifest` | whole-pair revalidation (kitchen) BEFORE the destination is touched (D2-R; the PAIRED WRITER — **(D2A)** the kitchen now carries the source-claim law, step 5) |
| `register_cooked_texture` (typed) | envelope aggregate bound → parse → kitchen(incl. public digest + **(D2A)** source claim) → staged/verified/atomic publication (A1) |
| `register_asset` (generic) | the store's bound + admission (domain-agnostic by contract — opaque bytes are its deliberate low-level surface; a kind-2-CLAIMED envelope is not validated here: see the protection point) |
| the COMPOSITION BOUNDARY (every revision door: attach, raw save, value + structural edits, definition create/remove/restore, object remove/restore/duplicate) **(D2A)** | NEW kind-2 references only (changed-references merge walk; no-op saves never reach it): presentation = stored envelope exists + identity + parse + whole kitchen text law incl. the source claim; headless = the FEATURE-INDEPENDENT FLOOR (reachability + identity + the domain-tag reservation); structural vs recoverable classes named; REOPEN NEVER GATED |
| `read_cooked_texture` | store integrity → envelope shape → field completeness + value laws (D2-R) → hardened structure + identity (one structural pass) → **(D2A)** source claim against the load's own level-zero bytes (one hash pass, no copy) → runtime asset |
| `load_cooked_artifact(_bytes)` | the hardened reader (structure + v2 digest + identity) — unchanged |

### 9.8 Rollback-reader behavior

The envelope surface is additive; kind-2 bytes already published remain
inert raw bytes on a rollback build: a rollback (pre-kind-2) build
refuses a texture-bearing SAVE TYPED at the discriminant (fail-closed —
build rollout must sequence); a build that knows kind 2 but lacks this
repair reads honest pairs byte-identically and refuses the doctored
classes its own law allowed (the tightening is ONE-DIRECTIONAL: the new
build accepts a subset of what the old build accepted — no stranded
bytes, because the FORMAT is unchanged). The publication law (no
destructive overwrite on any landing path) means a rollback cannot
strand bytes: they hash-verify or refuse typed. (The A3 record's §9/§11
analysis stands; this repair adds no format motion to it.)

### 9.9 Recovery from already-written kind-2

Three classes, all typed, none rewritten silently:
1. **Honest pair** — reads and commits exactly as before (the repair
   accepts every pair the old build accepted that was honest).
2. **Malformed pair the old build accepted** (the probe's classes) —
   commit refuses (structural), readback refuses (structural), file
   bytes never rewritten; the evidence stands. The v1 re-cook policy is
   the migration: regeneration IS the migration (identical source bytes
   + identity → identical artifact → identical envelope identity →
   identical reference); the inert object stays beside the new honest
   one (witnessed: `a_pre_existing_malformed_pair_is_refused_and_never_rewritten`).
3. **Missing identity** — the recoverable class: restore the file at
   its identity and the reference heals (content addressing; witnessed
   end to end incl. the commit path).

**(D2A) The boundary's recovery law extends the three classes to every
revision door:**

- **New vs held.** The gate runs on NEWLY INTRODUCED kind-2 references
   only (the candidate-vs-held union merge — `validate_revision_references`);
   held references are never re-validated on an ordinary edit, and REOPEN
   is never gated — an old damaged project stays openable whatever its
   store holds. A held damaged reference refuses at USE (the read/commit
   seams, named class) until the heal, exactly as class 3 above.
- **Re-introduction is gated; the heal precedes it.** Removing the holder
   (object or definition) retires its references from the held union; the
   restore seam then re-introduces them as NEW — fail-closed (recoverable
   class named) until the identity is republished (re-registration /
   content-addressed re-cook), after which the SAME restoration commits
   and the pair reads (witnessed both compositions:
   `ordinary_edits_validate_only_changed_references_and_damaged_projects_stay_repairable`,
   `the_headless_floor_keeps_damaged_projects_openable_and_repairable`).
- **Structural refusal vs recoverable error** — named at every seam, both
   compositions: recoverable = "restore the asset file at its identity and
   retry (content addressing heals the reference)"; structural = "fail
   closed, never repaired, never silently rewritten; the evidence stands,
   the project stays usable, and every existing reference and the good
   destination are preserved".
- **OLD RECORDS NEWLY REFUSED (D2A audit):** the only class the
   source-claim law newly refuses is the DOCTORED/STALE-SOURCE-ROW one (a
   manifest row that does not describe the stored pixels — the owner's
   swapped-digest case). No honest record can be: every record `cook_asset`
   ever published carries the row of its actual base, and level zero
   preserves that base exactly (witnessed at every role/shape; every
   pre-existing battery and golden stays green at this head; the base-tree
   cross-check reproduces the goldens byte-for-byte — §9.10). Such a
   refused old record follows class 2: commit refuses, readback refuses,
   its bytes are NEVER rewritten, and the v1 re-cook policy finishes the
   story (regeneration IS the migration).
- A reference a HEADLESS build committed under the floor that later fails
   the text law (in any renderer build) refuses at the typed read —
   structural class — with its bytes standing beside the honest re-cook
   (the class-2 path). Nothing is deleted by any of these paths.

Backup law: the FA-11 asset-inclusive set rides envelopes as opaque
content-addressed bytes; a restore from any backup reproduces the `/1`
form EXACTLY (no silent rewrite exists on any path); a damaged store
heals via the backup chain (the A3 recovery leg demonstrates; the
cook_storage ladder re-pins it). A refused publication additionally leaves
the PRIOR BACKUP byte-identical (witnessed:
`a_refused_publication_leaves_memory_journal_backup_and_store_untouched` —
journal, store, assets and the backup tree hashed before/after; the
restore trace reopens the baseline reference set). Journal replay: recorded references are read back through the codec
(the gate NEVER re-runs on replayed history — it applies at COMMIT — the
boundary, before any journal work — and at USE; a replay cannot turn a
refused commit into a committed one — the refused append never reached
the journal).

### 9.10 Pre-change golden files (+ the old-build check)

- The artifact's whole-file golden digest (45×27 fixture):
  `27eee9912b0de1a32b8c7663731702dec474db65d8c19cd87e329ea678360d43`
  (pre-existing pin; UNMOVED by this repair — the builder code is
  untouched).
- THE AUTHORING-TEXT GOLDEN (new, this repair): the 45×27 fixture's
  ENTIRE nine-row manifest text pins — 333 B, measured at the lane head
  (`the_manifest_text_pins_the_authoring_golden`; the print shows the
  text beside the assertion):
  - `name: fixture swatch`,
    `license: generated — no acquired content`
    (the two rows added at the intake fold 2026-12-20 per INFO-1 — the
    rows above are copied byte-exact from the authoring golden test's
    GOLDEN_MANIFEST literal at head; the initial enumeration carried 7
    of 9)
  - `source-sha256: bc525c0c5ed721b65980b64b9111c7fc36c4ee44c417e91d2fa45f5378940583`
  - `cook-version: 2`, `role: WorldMaterial`, `extent: 45x27`,
    `levels: 6`, `artifact-bytes: 6556`
  - `artifact-sha256: 22a95946fd1bc1fa044d5988c128df3d32764822a319ffd4e8dbafb94ec81796`
  (the v2 embedded digest == the public field == the row — the
  contract, one value, three statements).
- **Old-build check (practical, run):** the SAME constants asserted on
  the PRE-CHANGE base tree's OWN code (`5a89be96`, the disposable
  probe worktree — `tests/d2r_golden_crosscheck.rs` THERE, never on the
  branch): the base tree's `cook_asset` on the identical fixture
  arithmetic reproduces the whole-file golden AND the full manifest
  text byte-for-byte — `the_base_tree_produces_the_head_goldens_byte_identically`
  GREEN, exit 0 (log
  `~/.local/state/opencode/d2r-evidence/golden-head-and-crosscheck.log`;
  2026-12-20). The envelope format is BYTE-UNCHANGED by the repair
  (validation-only — the builder/envelope/parse surfaces carry zero
  production hunks), so no golden moved.
- The desktop evidence's own retained golden figures stay valid: the
  2048² envelope 22,370,385 B / artifact 22,369,980 B (charter-exact,
  the A2 record's digits).
- **D2A witness re-run (2026-12-20, this lane):** the builder carries ZERO
  bytes from D2A (validation-only + the commit policy), so both golden pins
  stand UNMOVED and green at this head (`the_artifact_bytes_pin_a_format_level_golden_digest`,
  `the_manifest_text_pins_the_authoring_golden` — the renderer lib run). The
  old-build cross-check re-ran in the D2-R pattern: the base tree `9a36ce5c`
  in a disposable worktree with `tests/d2a_golden_crosscheck.rs` THERE
  (never landed): the base tree's OWN code reproduces both goldens
  byte-for-byte — `the_base_tree_produces_the_head_goldens_byte_identically`
  GREEN, exit 0 (log
  `~/.local/state/opencode/d2a-evidence/golden-base-crosscheck.log`,
  2026-12-20). The same test witnesses the source-claim law's consistency
  premise on BASE-produced bytes (level zero == the base; the golden source
  row re-derives from the level-zero span). Old-reader equivalence is
  transitive through byte identity: the format did not move, so a base
  reader reads this head's bytes identically.

### 9.11 Compatibility matrix

| Old (base ≤ 5a89be96) | New (this head) |
|---|---|
| typed register honest pair → ✓ | ✓ identical bytes + identity (format unchanged) |
| generic register doctored envelope → persisted (probe) | persisted STILL (the opaque store's contract — preserved); but commit refuses, readback refuses, re-publication refuses |
| typed register doctored pair (five values / digest-only / false extent / one-byte) → mixed (probe: five PASSED) | ALL refuse typed (A1 classes unchanged + the value laws + the public digest) |
| attach constructed/missing reference → persisted (probe) | refuses, recoverable class named; heal demonstrated |
| direct manifest write oversize/doctored → succeeded + displaced destination (probe) | refuses, destination preserved |
| readback false-extent / digest-only → DECODED (probe) | refuses, structural class |
| read honest pair → ✓ | ✓ byte-identical |
| attach same-hash different-kind → refuses | refuses (ordering preserved: naming law before the kind-2 gate) |
| re-attach recorded reference → no-op | no-op |
| re-register same pair → `Reused` | `Reused` |
| **(D2A — owner rerun at 9a36ce5c)** `save_document` carrying a new kind-2 reference → persisted, unreadable after reopen | refuses unless the law passes — EVERY composition (the boundary) |
| **(D2A)** `create_definition` / `set_object_definition` carrying a new kind-2 reference → accepted + persisted on BOTH | refuses unless the law passes (the definition introduction is the gate; the assignment door carries no new asset reference) |
| **(D2A)** headless attach of a never-registered reference → accepted + persisted | refuses, recoverable class named (the floor) |
| **(D2A)** headless attach of foreign-kind bytes under a texture kind → accepted + persisted | refuses, structural class (the domain-tag reservation) |
| **(D2A)** swapped NONZERO source row (artifact intact) → manifest write + typed registration + attach + reopen + typed decode ALL succeeded (owner rerun) | refuses at the kitchen (typed registration, paired writer), at the boundary (every commit door), and at the typed read; the generic store STILL publishes the opaque envelope (its contract); never rewritten |
| **(D2A)** honest records (every pre-existing battery + golden + the street art) | UNCHANGED — green at this head (no honest record is newly refused) |
| **(D2A)** damaged-project open / heal path | UNCHANGED — reopen never gated; re-introduction gated until the heal (witnessed both compositions) |

### 9.12 What the ratification is asked to decide (NOT decided here)

The envelope specification §9.1–9.7 as the ratified candidate record
(the `postrust/cook-texture/1` reservation, the version-bump law, the
v1 re-cook policy, the two-identity law, the public-digest contract, the
value-laws table); the acceptance tightening recorded in §9.11 (the new
build's acceptance ⊂ the old build's — nothing to migrate); live-caller
exposure (the editor's import gesture) and the public compatibility
promise (discriminant 2 as a surface) — BOTH still owner-gated and HELD;
valuable-project rollout — HELD. **(D2A adds, for the owners' separate
DECISION LIST — delivered beside this record, ratified-ask material stays
the owners'; this lane amended the record only):**

1. The COMPOSITION-BOUNDARY policy as the ONE kind-2 commit law (every
   revision door; new-references-only validation; reopen never gated) —
   replacing the attach-local protection point.
2. The HEADLESS FLOOR (reachability + identity + domain-tag reservation) as
   the feature-independent check — versus the NARROWER alternative the
   charter allowed (refusing every newly introduced kind-2 reference in the
   headless composition as an unsupported operation). The floor is the
   implemented, least-privilege shape; the broader refusal is the owners'
   call to direct.
3. The SOURCE-CLAIM law (`validate_source_claim`) as a content-CONSISTENCY
   commitment — explicitly NOT an author/license certification (the error
   text and §9.3 say so).
4. The §9.2/§9.3 corrections as the ratified spec: the 100-B minimum
   (72 + 24 + 4 — payloadless never admissible), the role/shape table
   (only WorldMaterial carries the full chain today), and the level-zero
   scope disclosure.
5. Confirmation that the KEEP list stands: layout, version, 64-MiB
   whole-artifact ceiling, manifest limit and the low-level opaque store —
   all unmoved by D2A (zero format bytes; §9.10 witnesses).

No envelope byte, no domain tag, no discriminant, no constant moved by
this lane's repair.

---

*Commands + exit statuses + trees for every figure: the relay + the
evidence directory. This record is disposable-scratch-only: no user
projects, no live wire, no ratification.*