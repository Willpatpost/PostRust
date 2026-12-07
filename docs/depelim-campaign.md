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

Landed pen-adjacent item (2026-12-06, the E-4 design-note PR): the
`pull_request` paths filter now carries `docs/depelim*.md` (the dec2
precedent's 2026-12-03 entry, same reason — branch protection demands a
green run on every PR; docs-only depelim PRs must be verifiable). It
needed the pen + the owner's visibility call as recorded below; the
entry landed with the E-4 design note so that PR itself was the first
beneficiary; no policy invented beyond the precedent's shape. The
original E-0 record: the `pull_request` paths filter carried
`docs/dec2*.md` but no `docs/depelim*.md` entry, so a future docs-only
depelim PR (a settle-record pass) would fire no required check — the
dec2 precedent's exact problem, solved there by the 2026-12-03 filter
entry. It needed the pen + the owner's visibility call; no policy
invented at E-0.

## Lane register

| Lane | Item (brief §) | Branch | PR | Evidence summary | Status |
|---|---|---|---|---|---|
| E-0 | Setup + the dependency-census gate + the baseline manifest (§4): `scripts/dep-census.sh` wired into `engine-ci.yml` + the count-gate selftest; `docs/depelim-baseline.md`; this register + the rulings seed + the control-plane housekeeping | `ee/depelim-e0` | open at the lane head (the PR number + merge state return in the lane report; the lead's settle record fills this cell — lanes never merge themselves) | the five census counts MEASURED at the lane tree (never inherited): default 30 / presentation-no-sqlite 22 / local-only 15 / default+build-deps 62 / Cargo.lock unique externals 81 — the brief's §2 table 31/23/15/63/81 RECONCILED as the WINDOWS-host resolution (`windows-link`, the one target-gated external the Windows graphs add; re-measured exact on x86_64-pc-windows-msvc AND -gnu — the owner's rig is Windows) while the gate pins the LINUX resolution its CI leg runs; local-only + the lock census are platform-independent and match on both hosts (the reconciliation + the ruled-out alternative extraction rules + the one further platform variance, aarch64-apple-darwin local-only 16 via sha2's cpufeatures→libc, live in `depelim-baseline.md` §A); per-target inventories: persist sha2 8 src files (9 import sites), bytemuck 13 files / 6 derived types + 1 trait bound / bytes_of 4 sites / cast_slice 13 sites / 0 test refs, font8x8 3 BASIC_LEGACY sites (2 production + 1 in-src test-module) + the overlay test-module font-literal pins + 2 engine-slice test comment refs, ash vk:: 2,416 lines / 2,474 occurrences over 21 renderer src files (the brief's 1,145/13 files = the non-`passes/` subset, reconciled exactly) + 59 test occurrences over 3 test files, rusqlite surface re-verified (facade 1,027 nonblank ln + the `sqlite/` module tree + API items Connection/OpenFlags/TransactionBehavior/params + crate features bundled/limits/backup); negative control: the doctored default pin 30→31 → gate RED exit 1 at the exact defect shape (`CENSUS MISMATCH: default 30 != 31` + `dep-census: 1 MISMATCH(ES)`; gate output md5 `8a271ea2c72538512d2ab4ef8481f188` byte-identical across runs), restored → green exit 0; the selftest's new standing output md5 `b4035c5483782ba8712e588807294e6b` measured ×2 byte-identical (the chain's ninth recorded event, the seventh move); fp ×2 + save ×2 EXACT; heavy g1 700/48/59, g2 104/14/14, g3 257/7/20 (sum 1061/69/93) measured with the workflow's own command shapes; Cargo.lock zero delta; fmt 0 / clippy 0 (fresh dir); docs gate green | open (lead merges on 20/20 CI) |
| E-1 | `font8x8` (renderer; trivial; the first elimination, §5): embed `BASIC_LEGACY` as a committed generated `const` (provenance header naming font8x8 0.3.1, public-domain data, the source revision); rewire the 3 sites + the test surface; delete the dep | `ee/depelim-e1` | #190 | **LANDED 2026-12-06** (merged at main `5b24da4`, run 47603386966 20/20; report `reports/depelim-e1-8ce8faa.md`; renderer 411/0/9 both profiles; census 29/21/15/61/80 at the landing) | landed |
| E-2 | `bytemuck` (renderer + animation, §6): hand-written `unsafe impl Pod/Zeroable` per type with per-type SAFETY comments; the traits + `cast_slice`/`bytes_of` live in engine-animation (the scoped documented `unsafe_code` exception there, the SHELL-15 precedent shape); rewire the 13 files; delete the dep from both manifests | `ee/depelim-e2` | #192 | **LANDED 2026-12-06 — THE NAMED ZERO** (merged at main `44b8367`; report `reports/depelim-e2-b919f76.md`; engine-animation now zero-dep; census 15/7/0/51/70 — local-only ZERO registry crates, the campaign's first legitimate zero, guarded both sides) | landed |
| E-3 | `sha2` (engine-persist, §7): REUSE `engine-core/src/sha256.rs` (promote `pub(crate)`→`pub`, additive; a `finalize()` alias if needed) — never a second implementation; rewire the 8 persist files (the E-0 inventory is the scope of record); the `mac: Sha256` field-held streaming state maps 1:1 | `ee/depelim-e3` | #191 | **LANDED 2026-12-06** (merged at main `384af46`; census on main 21/13/6/53/72 at the landing; report `reports/depelim-e3-3e6e1b2.md`; the persist shard pins 931/928/875, aggregate 2062) | landed |
| E-4 | `rusqlite` (engine-persist, §8): OWNER-SHAPE-GATED — the design note tables Shape A (delete the SQLite provider) vs Shape B (hand-rolled minimal sqlite3 C-API FFI over a vendored amalgamation, the SDL precedent) with measured surface numbers; the ruling lands in `depelim-rulings.md` DE-2 BEFORE any implementation | `ee/depelim-e4` | #202 MERGED at `26498ea` (2026-12-07 12:18:43Z; 20/20 at the exact head `f769f0e`, run 47815111817, and the merge-push run 47818762188 green on main) | **RULED 2026-12-06 (DE-2: Shape B)** → **LANDED 2026-12-07 — THE RUSQLITE ELIMINATION** ([design note](depelim-e4-design.md)): the CVE-2026-50813 opening gate PASS against NVD + the upstream record (fix check-in 2026-05-21, 3.54.1 released 2026-10-16, session extension not compiled); public-domain vendored SQLite 3.54.1 (`sqlite3.c` SHA3-256 `e2b869d3…`, `SQLITE_SOURCE_ID` `555e07ef…`) with a std-only `engine-persist` build script (ZERO new dependencies; `sqlite = []`; local-only returns before C-compiler discovery) and the bounded `sqlite::compat` rusqlite-0.40.2-compatible surface (10 modules / 3,002 lines, the `ffi`-only scoped unsafe exception after independent-review corrective, per-block SAFETY, every test edit mechanical); census **7/7/0/45/55** (default − presentation **0**, build delta **38**, lock − builddeps **10**; `dep-census.sh` green all five; count selftest **122 ok / 0 fail** incl. the no-op-sed control); persist composite **931/0/14**, local-only **835 / 679 / 12 result lines / 156 excluded** (Linux, zero ignored), focused engine-slice **7/14/17/34**, front-door **392/1/4**, headless composition **203** + graphics-graph grep empty, no-C-compiler local-only check green with `MediumError::SqliteNotBuilt` intact; W5 paired-60Hz **11/11 exits 0, every per-run gate PASS**, campaign **3 files / 5,294,832 B** (journal hash identical; `campaign.db` differs only in the two SQLite version-number bytes — schema + all table dumps identical), evidence **18 files** (timing-text deltas only), frame/latency/RSS distributions measured with NO optimization claim; RED-first doctors (wrong `SQLITE_OPEN_READWRITE` and wrong `SQLITE_BUSY` mapping each RED, restored byte-identical) + open-flags/busy-timeout/error-offset/backup/transaction behavior pinned by the 5,236-line oracle; fp/save double-run + headless parity EXACT (`6504123a47cab66f`, `937bd3b6f56f07e0`, `1209`, `c6c1b46c7d21843b`); cold-package compile median **15,860 → 14,074 ms** (−11.3%, `OPT_LEVEL`-matched); fmt / workspace + composition clippy / docs gates green at the folded tree | **LANDED 2026-12-07 (lead-verified first-hand, zero discrepancies): census re-measured 7/7/0/45/55 on the Windows host as 7/7/0/46/55 — the documented `windows-link` ↔ `cfg-if` swap, both hosts 7 in the default shape; lock −15 exactly with the predicted survivor set (`hashbrown`/`foldhash` via naga's `indexmap`); amalgamation `3.54.1` + LICENSE/README in-tree; CVE-2026-50813 gate PASS in the PR body (affects check-ins before 2026-05-21, 3.54.1 is 2026-10-16, the session-extension machinery not compiled); the four determinism pins of record asserted in the committed selftests and CI-green at the head; the unsafe exception scoped to `sqlite/compat/ffi.rs` (module-level allow; journal.rs's unsafe is pre-existing crash-seam, E-4's delta on it empty); E-4's file set fully disjoint from the backup-binding lane's surface. 4 of 5 targets eliminated; ash is the sole remaining registry dependency** |
| E-5 | `ash` (engine-renderer; the long arc; a subcampaign, §9): E-5.0 read-only inventory (may start any time after E-0); E-5.1 design doc → OWNER RATIFICATION before any implementation (rulings DE-3; the FFI core, function-pointer tables, `repr(C)` transcription from the Khronos registry, the extension loaders, the Entry/Instance/Device wrappers, module-by-module migration order, coexistence, the sdl3 `ash`-feature re-point); E-5.2..n implementation lanes | `ee/depelim-e5*` | #199 (E-5.2 L1) | after E-2; E-5.0's scope of record: the E-0 vk histogram (all 21 files, 2,416 lines — NOT just the brief's 13-file/1,145 non-`passes/` subset), the loader records first (the pp2c bundled-loader stack `vulkan/loader_stack.rs`, `macos-molvk-research.yml`); the FINAL ash-removal landing carries the named owner-rig gate (rulings DE-4; capture-publication byte-equality, GPU timestamps live, the Vulkan allocation census byte-identical, the CD-05 corner route re-run on the physical GPU) — **no merge before the rig session**; SPIR-V pins untouched throughout (naga unchanged) | queued (E-5.0 read-only may start after E-0; implementation after E-2 + ratification) — **E-5.0 LANDED 2026-12-06** ([depelim-e5-inventory.md](depelim-e5-inventory.md): the surface re-measured at `2482eea`, unmoved through E-1/E-2/E-3; loader records consumed; the bounded sdl3 re-point surface recorded); **E-5.1 design doc TABLED** ([depelim-e5-design.md](depelim-e5-design.md), 2026-12-06 — awaiting the DE-3 ratification); E-5.2..n after the ruling — **E-5.1 RATIFIED 2026-12-06 (DE-3: the design as tabled, §1–§10, with two pinned expectations — the L2 wrapper Drop/destroy-semantics verification a named gate artifact, and the sdl3 re-point call form delegated to the lane: smaller measured surface, choice + rationale recorded)**; E-5.2 (the design's L1, the sdl3 re-point) dispatchable on the ruling commit; later landings per the design's migration order (§8); the final ash-removal landing carries DE-4 (the owner rig session) unchanged; **E-5.2 L1 (the sdl3 re-point) LANDED 2026-12-06 at PR #199 (this lane, open — never merged by the lane; the lead merges on 20/20)**: sdl3's `ash` feature dropped, `context.rs:353` source-identical, `:575` on the raw-handle call form (a) chosen by measurement (both forms compiled: 11 vs 37 changed lines), `Cargo.lock` losing only the `sdl3-sys`→`ash` feature edge, census **15/7/0/51/70 UNMOVED** (output byte-identical to base), renderer **411/0/9 BOTH profiles**, Vulkan 1.1 + SPIR-V pins unmoved, RED-first seam doctor (fake offscreen loader: the silent-success doctor RED exit 101, restored GREEN with the garbage handle failing visibly) |
| §10 | `naga` (build+dev dep, outside the five): TABLED UNRULED — the owner's call, NO lane without a ruling | — | — | tabled in `depelim-rulings.md` (DE-6); the feasible mechanism if ruled: commit the precompiled SPIR-V blobs (already byte-pinned) with a checksum gate, keep naga as a dev-only regeneration tool; do not act unruled | **DEFERRED 2026-12-06 (DE-6, explicit disposition)** - no lane, no preparation; the local-only product-shape ZERO is the campaign's delivered end state; reopening is the owner's alone (the precompiled-blob mechanism stays the feasible shape if ever ruled) - **REOPENED + RULED 2026-12-07: the full hand-rolled WGSL shader compiler** (rulings doc's dated 2026-12-07 section; charter `docs/engineering-excellence/FUTURE-DEPS-AT-SCALE.md` section 4; register row E-6 below; no blob interim; queued strictly after E-5 + the DE-4 rig gate) |
| E-6 | `naga` elimination - the hand-rolled WGSL shader compiler subcampaign (rulings 2026-12-07, DE-6 reopened): WGSL-only (migrate the four legacy GLSL pairs as the arc's first step), the SPIR-V backend + the WGSL layouter + the coordinate-convention epilogue, byte-identity by construction (fixed ID allocation, fixed instruction order), every SPIR-V pin moves with measured rationale, closing owner-rig pixel-identity gate | `ee/depelim-e6*` | - | **QUEUED - dispatchable only after E-5 completes + the DE-4 rig gate closes** (one writer on the SPIR-V pin field); brief written at dispatch time (the charter is the record); census drops the naga tree at the landing |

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
