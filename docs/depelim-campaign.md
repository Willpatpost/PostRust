# depelim campaign log — December 2026 dependency-elimination register execution

Resume-from-disk artifact for the depelim execution lanes (owner brief
`OWNER-BRIEF-2026-12-05-DEPELIM.md`, filed above the repo at the workspace root;
253 lines — the AUTHORITY OF RECORD, read in full before any lane starts). The
lead session reviews and merges every PR on the 20/20 CI census counted
own-hand; the owner is veto-holder; lanes never merge, never `--admin`. The
repo-root `AGENTS.md` law governs everything below; nothing here relaxes it.
Rulings: `depelim-rulings.md` — seeded at E-0 with every known owner gate, then
lead-maintained (remote sessions never edit it). Baseline of record:
`depelim-baseline.md` (the re-measured §2 table, the per-target inventories,
the pin world).

**Base at campaign start:** `origin/main` = `bb80fe0` (PR #188, the F-37
landing; fetch-verified at E-0 dispatch). Standing rule inherited from dec2:
re-check `origin/main` right before every landing and merge it into the lane
branch; the worktree law (one dedicated worktree per lane under
`/home/coder/PostRust-worktrees/depelim-<slug>`, one writer per file per lane,
`/home/coder/PostRust` never a write surface) is binding.

**Objective (brief §1):** the five crates `engine-core`/`engine-animation`/
`engine-persist`/`engine-renderer`/`engine-slice` end free of `ash`, `rusqlite`,
`sha2`, `bytemuck`, `font8x8`; the runtime registry set is the SDL3 family only
(the one owner-carved exception); the local-only product build
(`--no-default-features`) ends at ZERO external registry crates. OUT OF SCOPE:
SDL3, `naga` (§10, tabled unruled), any NEW dependency of any kind including
dev- and build-deps. CD-18 posture: dependency elimination is NOT an
optimization landing — no performance claims; any allocation-census effect is
measured and reported, never advertised.

## The declared pen order on `engine-ci.yml`

`engine-ci.yml` is one-writer. The pen order (brief §3.2 + §11), declared here
at E-0 and binding on every lane:

1. **E-0** — wires the dependency-census gate (the new
   `Dependency census` step + `scripts/dep-census.sh` + the count-gate
   selftest's dep-census cases). E-0 holds the pen FIRST, always.
2. Thereafter **only pin companions in landing order**: E-1, then E-2, then E-3
   (or E-3 before E-2 if E-1/E-2 lag — the {E-1→E-2}∥E-3 graph leaves the
   relative order of the parallel arms to the lead's dispatch), then E-4, then
   the E-5.x sublanes in their arc order. A lane touches the workflow ONLY to
   move its own census/test pin companions from measured actuals (plus the
   selftest literals that track them); any other workflow need is
   stop-and-record, never a unilateral edit.

Queued pen-adjacent item (NOT E-0's to do — recorded so it is not lost): the
`pull_request` paths filter carries `docs/dec2*.md` but no `docs/depelim*.md`
entry, so a future docs-only depelim PR (a settle-record pass) would fire no
required check — the dec2 precedent's exact problem, solved there by the
2026-12-03 filter entry. It needs the pen + the owner's visibility call; no
policy invented at E-0.

## Lane register

| Lane | Item (brief §) | Branch | PR | Evidence summary | Status |
|---|---|---|---|---|---|
| E-0 | Setup + the dependency-census gate + the baseline manifest (§4): `scripts/dep-census.sh` wired into `engine-ci.yml` + the count-gate selftest; `docs/depelim-baseline.md`; this register + the rulings seed + the control-plane housekeeping | `ee/depelim-e0` | open at the lane head (the PR number + merge state return in the lane report; the lead's settle record fills this cell — lanes never merge themselves) | the five census counts MEASURED at the lane tree (never inherited): default 30 / presentation-no-sqlite 22 / local-only 15 / default+build-deps 62 / Cargo.lock unique externals 81 — the brief's §2 table 31/23/15/63/81 RECONCILED as the WINDOWS-host resolution (`windows-link`, the one target-gated external the Windows graphs add; re-measured exact on x86_64-pc-windows-msvc AND -gnu — the owner's rig is Windows) while the gate pins the LINUX resolution its CI leg runs; local-only + the lock census are platform-independent and match on both hosts (the reconciliation + the ruled-out alternative extraction rules + the one further platform variance, aarch64-apple-darwin local-only 16 via sha2's cpufeatures→libc, live in `depelim-baseline.md` §A); per-target inventories: persist sha2 8 src files (9 import sites), bytemuck 13 files / 6 derived types + 1 trait bound / bytes_of 4 sites / cast_slice 13 sites / 0 test refs, font8x8 3 BASIC_LEGACY sites (2 production + 1 in-src test-module) + the overlay test-module font-literal pins + 2 engine-slice test comment refs, ash vk:: 2,416 lines / 2,474 occurrences over 21 renderer src files (the brief's 1,145/13 files = the non-`passes/` subset, reconciled exactly) + 59 test occurrences over 3 test files, rusqlite surface re-verified (facade 1,027 nonblank ln + the `sqlite/` module tree + API items Connection/OpenFlags/TransactionBehavior/params + crate features bundled/limits/backup); negative control: the doctored default pin 30→31 → gate RED exit 1 at the exact defect shape (`CENSUS MISMATCH: default 30 != 31` + `dep-census: 1 MISMATCH(ES)`; gate output md5 `8a271ea2c72538512d2ab4ef8481f188` byte-identical across runs), restored → green exit 0; the selftest's new standing output md5 `b4035c5483782ba8712e588807294e6b` measured ×2 byte-identical (the chain's ninth recorded event, the seventh move); fp ×2 + save ×2 EXACT; heavy g1 700/48/59, g2 104/14/14, g3 257/7/20 (sum 1061/69/93) measured with the workflow's own command shapes; Cargo.lock zero delta; fmt 0 / clippy 0 (fresh dir); docs gate green | open (lead merges on 20/20 CI) |
| E-1 | `font8x8` (renderer; trivial; the first elimination, §5): embed `BASIC_LEGACY` as a committed generated `const` (provenance header naming font8x8 0.3.1, public-domain data, the source revision); rewire the 3 sites + the test surface; delete the dep | `ee/depelim-e1` | — | scope of record: the E-0 font8x8 inventory (glyph_atlas.rs:81 production; overlay.rs:227 production; glyph_atlas.rs:190 in-src test-module; the overlay.rs test module's font8x8-0.3.1-derived row-byte literals at :285/:312/:367; engine-slice/tests/combat_world.rs:1476+1484 comments); teeth: the digest witness over the embedded table vs the captured crate table (doctor one byte → RED), the atlas-builder output digest unchanged, `render_glyph_atlas` witness unregressed, no shader change; expected cargo effect (re-measured at the lane): default 30→29, presentation 22→21, build-deps 62→61, lock 81→80; local-only unmoved at 15 | queued (after E-0) |
| E-2 | `bytemuck` (renderer + animation, §6): hand-written `unsafe impl Pod/Zeroable` per type with per-type SAFETY comments; the traits + `cast_slice`/`bytes_of` live in engine-animation (the scoped documented `unsafe_code` exception there, the SHELL-15 precedent shape); rewire the 13 files; delete the dep from both manifests | `ee/depelim-e2` | — | DESIGN NOTE FIRST (the pre-ruled recommendation — see `depelim-rulings.md` DE-1; confirm row before implementation); type census of record: the E-0 inventory (6 derived types: SkinnedVertex, LitVertex, OverlayVertex, ProxyVertex, SceneVertex, FrameParams + the `upload_layers<T: bytemuck::Pod>` bound); teeth: byte-identity on every cast path (pose bytes, the 396-vertex mesh pin, the instance FNV, GPU upload bytes) + a doctor-the-cast witness RED; expected cargo effect (re-measured at the lane): −6 on every tree shape (the bytemuck tree leaves all of them; the lock effect is smaller — the proc-macro crates survive via naga's build tree, the baseline §A.5 law); local-only 15→9 (the sha2 tree alone remains) | queued (after E-1) |
| E-3 | `sha2` (engine-persist, §7): REUSE `engine-core/src/sha256.rs` (promote `pub(crate)`→`pub`, additive; a `finalize()` alias if needed) — never a second implementation; rewire the 8 persist files (the E-0 inventory is the scope of record); the `mac: Sha256` field-held streaming state maps 1:1 | `ee/depelim-e3` | — | may run PARALLEL with E-1/E-2 (disjoint crates); teeth: the crate's NIST/streaming tests stay + a RED-first differential witness pinning journal-chain digests captured from the sha2 path BEFORE the swap; every persist battery byte-identical; expected cargo effect (re-measured at the lane): −9 on every tree shape; **local-only 15→ZERO — record that census as a named landing** | queued (parallel-eligible with E-1/E-2) |
| E-4 | `rusqlite` (engine-persist, §8): OWNER-SHAPE-GATED — the design note tables Shape A (delete the SQLite provider) vs Shape B (hand-rolled minimal sqlite3 C-API FFI over a vendored amalgamation, the SDL precedent) with measured surface numbers; the ruling lands in `depelim-rulings.md` DE-2 BEFORE any implementation | `ee/depelim-e4` | — | SHAPE-GATED PENDING (the owner's alone; brief §8 records Shape B as RECOMMENDED — preserves every ratified product contract — but the ruling is not made by the brief); after E-3 (persist single-writer); the E-0 rusqlite inventory + the ~5,236 test lines are the behavior oracle; the C-subset inventory list rides the design note if Shape B | queued (owner-gated) |
| E-5 | `ash` (engine-renderer; the long arc; a subcampaign, §9): E-5.0 read-only inventory (may start any time after E-0); E-5.1 design doc → OWNER RATIFICATION before any implementation (rulings DE-3; the FFI core, function-pointer tables, `repr(C)` transcription from the Khronos registry, the extension loaders, the Entry/Instance/Device wrappers, module-by-module migration order, coexistence, the sdl3 `ash`-feature re-point); E-5.2..n implementation lanes | `ee/depelim-e5*` | — | after E-2; E-5.0's scope of record: the E-0 vk histogram (all 21 files, 2,416 lines — NOT just the brief's 13-file/1,145 non-`passes/` subset), the loader records first (the pp2c bundled-loader stack `vulkan/loader_stack.rs`, `macos-molvk-research.yml`); the FINAL ash-removal landing carries the named owner-rig gate (rulings DE-4; capture-publication byte-equality, GPU timestamps live, the Vulkan allocation census byte-identical, the CD-05 corner route re-run on the physical GPU) — **no merge before the rig session**; SPIR-V pins untouched throughout (naga unchanged) | queued (E-5.0 read-only may start after E-0; implementation after E-2 + ratification) |
| §10 | `naga` (build+dev dep, outside the five): TABLED UNRULED — the owner's call, NO lane without a ruling | — | — | tabled in `depelim-rulings.md` (DE-6); the feasible mechanism if ruled: commit the precompiled SPIR-V blobs (already byte-pinned) with a checksum gate, keep naga as a dev-only regeneration tool; do not act unruled | tabled (owner's call) |

## Found, not in register (unrelated defects)

None yet. The E-0 measurement pass found NO code defects (read-only; zero Rust
source changes). Measurement divergences against the brief's §2 table are
campaign records, not defects — they live in `depelim-baseline.md` §A with the
stop-and-record disposition. The paths-filter gap for `docs/depelim*.md` is
recorded in the pen-order section above (queued, pen + owner visibility call).

## Session routing and events

- **Worktree isolation (binding, the dec2 precedent):** one dedicated worktree
  per lane under `/home/coder/PostRust-worktrees/depelim-<slug>` created before
  any writes or gate runs; `/home/coder/PostRust` is never a write surface; one
  writer per file per lane; measurement serialization stands; file-disjoint
  lanes run in parallel ({E-1→E-2}∥E-3 is disjoint by crate).
- **Sync checkpoints:** E-0 branched at `bb80fe0` (fetch-verified
  `origin/main`); every later lane re-checks `origin/main` before its landing
  and folds it (the dec2 fold discipline: no-content-change folds carry their
  own gate re-run).
- **Build dirs:** fresh per lane under `/tmp/opencode/depelim-<slug>-build`,
  never shared, never a pool dir (E-0 used `/tmp/opencode/depelim-e0-build`).
- **Settle record (E-0, 2026-12-06):** the lane's three commits — (1) the
  housekeeping commit (this register + the rulings seed + the control-plane
  index rows + the `docs/README.md` pointer); (2) the census gate
  (`scripts/dep-census.sh` + the workflow step + the count-gate selftest's
  dep-census cases); (3) the baseline manifest (the re-measured table, the
  inventories, the pin world, the divergence record). The full gate evidence is
  in the E-0 row above and in the lane report
  (`~/postrust-logs/review-campaign/reports/depelim-e0-<sha7>.md`).

## Cross-references (never edited here)

- Rulings: `depelim-rulings.md` (lead-maintained; owner rulings arrive as
  commits on main — pull before acting on a gated item).
- Baseline of record: `depelim-baseline.md` (E-0's measurement; every later
  lane re-measures its own deltas against it, never inheriting).
- The dec2 precedent: `dec2campaign.md`, `dec2rulings.md`,
  `dec2consolidated.md` (the register/rulings/settle shapes this campaign
  mirrors), and the ladder of record
  `engineering-excellence/FUTURE-SCRIPTING-AND-DEPS.md` (D-EE-13).
- Relay-orchestrator state: `~/postrust-logs/review-campaign/STATE.md`,
  `LOG.md`, lane reports.
