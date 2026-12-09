# depelim E-0 — the dependency-census baseline manifest

**Status:** E-0 EVIDENCE, staged on `ee/depelim-e0` (this lane's third commit);
PR-only — the lead merges on 20/20 CI; the owner is veto-holder.
**Base:** `bb80fe0` (= `origin/main` at E-0 start, fetch-verified before
branching; PR #188, the F-37 landing). Zero `Cargo.lock` delta vs the base
(verified in §D) — this lane changes no dependency, no Rust source, no
manifest.
**Register:** `depelim-campaign.md` (the lane table E-0..E-5 + the declared
`engine-ci.yml` pen order); rulings: `depelim-rulings.md` (the seeded gate
set + the divergence-reconciliation row).
**Session:** depelim E-0 execution session (odu/glm-5.3-w4a8), relay epoch 53,
dispatched 2026-12-05 ~23:56Z under `OWNER-BRIEF-2026-12-05-DEPELIM.md` (the
authority of record).
**Worktree:** `/home/coder/PostRust-worktrees/depelim-e0` (LF worktree; the
integration checkout `/home/coder/PostRust` is read-only for this campaign).
**Build dir:** `/tmp/opencode/depelim-e0-build` (fresh, lane-dedicated, never
a pool dir — the cache-replay remedy is standing law).

---

## Current truth (remeasured 2026-12-08, the wave-2d measurement lane)

**Status: IN FLIGHT — this section is the current-facing record; Parts A–D
below are the E-0 historical snapshot (tree `bb80fe0`, labeled as such and
never re-interpreted).** The campaign is NOT at its end state: E-1/E-2/E-3/E-4
have landed; **E-5 (the ash elimination) is in flight and `ash` remains
declared until it closes; E-6 (the hand-rolled WGSL shader compiler) begins
only after E-5 + DE-4 and `naga` remains until it closes; the SDL3 carve
(`sdl3`/`sdl3-sys`/`sdl3-src` + `bitflags`/`libc`/`windows-link` + the C build
toolchain) is the sole sanctioned registry surface** (the 2026-12-07
FUTURE-DEPS-AT-SCALE ruling).

### The census, remeasured at this tree

`bash scripts/dep-census.sh` at `983efa4` (the wave-2d branch head at Ergo
review — a reachable commit; re-confirmed 2026-12-09 after the review
fixes, none of which touch a manifest or lock, so the dependency graph is
unchanged), clean tree; the workflow's Linux target configuration —
x86_64-unknown-linux-gnu, the host resolution the pins describe — exit 0,
all five green:

| Shape | MEASURED (2026-12-08, ×1 run, gate exit 0) | E-0 snapshot (`bb80fe0`) |
|---|---|---|
| default (sqlite + presentation) | **7** | 30 |
| presentation, no sqlite | **7** | 22 |
| local-only (`--no-default-features`) | **0** | 15 |
| default incl. build-deps | **45** | 62 |
| Cargo.lock unique externals | **55** | 81 |

The gate's own pins (`scripts/dep-census.sh` `expected_*`: 7/7/0/45/55) match
the remeasurement — the E-4 re-pin held from `26498ea` through this tree.
Evidence: `~/.local/state/opencode/wave-2d-evidence/fa01-census-rerun.log`
and the Ergo-review re-run `fa01-ergo-census-rerun.log`.

### The feature graph, audited against the manifests (2026-12-08)

The seven default-shape externals and their referrers (`cargo tree -i`,
default shape; the presentation-no-sqlite shape resolves the IDENTICAL set —
E-4's "default equals the presentation tree" holds, the SQLite provider
carries zero registry crates):

| External | Referrer chain | Disposition |
|---|---|---|
| `ash` 0.38.0 | engine-renderer | **E-5's target — present until E-5 closes** |
| `libloading` 0.8.9 | ash | leaves with E-5 (the raw-handle seam) |
| `cfg-if` 1.0.5 | libloading, ash | leaves with E-5 (no other referrer in the graph) |
| `bitflags` 2.13.2 | sdl3 | the SDL3 carve |
| `libc` 0.2.191 | sdl3 (+ the C toolchain) | the SDL3 carve |
| `sdl3` 0.20.0 | engine-renderer, engine-shell | the SDL3 carve |
| `sdl3-sys` 0.7.2+SDL-3.4.18 | engine-renderer, engine-shell, sdl3 | the SDL3 carve |

- **local-only = 0** — the campaign's named ZERO, re-confirmed: the
  headless local-only product shape carries NO registry crates (the graph is
  the four engine crates alone).
- **build-deps delta over default = 38** — `naga` 29.0.4 + its tree (the
  shader compiler: `indexmap`, `hashbrown` ×2 resolved, `syn` ×2, `half`,
  `zerocopy`, ...) + the SDL3 C build tooling (`cmake`, `cc`, `pkg-config`,
  `vcpkg`, `sdl3-src`, ...). **`naga` is build-graph-only and remains until
  E-6 closes** (DE-6 reopened; sequenced after E-5 + DE-4).
- **engine-persist carries ZERO registry dependencies** post-E-4 (the
  vendored SQLite 3.54.1 amalgamation through its own zero-dependency FFI).
- Manifest cross-check: `engine-slice` `default = ["sqlite", "presentation"]`,
  `presentation = ["dep:engine-renderer", "dep:engine-shell"]` (the two
  graphics edges resolve only through it); `engine-renderer` declares `ash`,
  `sdl3`, `naga` (build) + `naga` (dev); `engine-shell` declares `sdl3`,
  `sdl3-sys`. No manifest declares a dependency the census does not see.

### Duplicate-version families, per removal (2026-12-08)

`cargo tree -d` (default shape and the build-inclusive graph resolve
identically) + the lock's multi-version name families, remeasured:

| Family | Present versions | Referrer chain | Leaves with |
|---|---|---|---|
| `hashbrown` ×3 | 0.16.1, 0.17.1, 0.15.5 | 0.16.1 ← naga (direct build-dep); 0.17.1 ← indexmap ← naga; 0.15.5 ← petgraph ← naga's OPTIONAL analysis path (lock-only, unresolved on this host) | **E-6 (all three)** |
| `foldhash` ×2 | 0.2.0, 0.1.5 | 0.2.0 ← hashbrown 0.16.1; 0.1.5 ← hashbrown 0.15.5 (the petgraph path, lock-only) | **E-6 (both)** |
| `syn` ×2 | 2.0.119, 3.0.9 | 2.0.119 ← zerocopy-derive ← zerocopy ← half ← naga; 3.0.9 ← thiserror-impl ← thiserror ← naga | **E-6 (both)** |

- **E-5 (ash) removes NO duplicate family** — ash's tree (`ash`,
  `libloading`, `cfg-if`) carries no duplicated name.
- **E-6 (naga) removes ALL THREE remaining families** — every referrer
  chain roots at naga (direct, via indexmap, or via the optional petgraph
  path). After E-6 the lock carries no multi-version family of these three.
- The rusqlite-side duplicates left with **E-4 (LANDED, PR #202, `26498ea`)**
  — confirmed: no rusqlite-side referrer remains in the lock (the wasm
  sqlite-wasm-rs stack and its support crates are gone; the lock census
  70→55 measured at that landing). The register's NOV29-SHELL-20 row
  ("syn 2/3, hashbrown ×3, foldhash ×2") is therefore accurate for the
  POST-E-4 tree, and its "most leave with E-4" half is complete: what
  remains is entirely naga-side, and E-6 takes all of it.
- `sdl3-sys` appears twice in the `cargo tree -d` output at the SAME version
  (0.7.2+SDL-3.4.18, reached via engine-renderer / engine-shell / sdl3 and
  sdl3's build-dep) — a multi-path listing, NOT a version duplicate; the
  lock carries exactly one `sdl3-sys`.

### The current-facing defect this section answers (FA-01)

`docs/engineering-excellence/README.md`'s engagement paragraph (lines
57-62 at this tree) still describes the campaign as "executed to its end
state: all five registry targets (`ash`, `rusqlite`, `sha2`, `bytemuck`,
`font8x8`) gone from the five engine crates" — while `ash` remains declared
(E-5 in flight) and `naga` until E-6. **The README correction is
orchestrator-owned** (README/register edits go through the orchestrator, per
the wave-2d brief); the prepared text for that landing:

> **GOVERNING ENGAGEMENT SINCE 2026-12-06 (depelim, at main `bb80fe0`):** the
> **dependency-elimination campaign** — the owner-ratified D-EE-13 ladder
> ([FUTURE-SCRIPTING-AND-DEPS.md](FUTURE-SCRIPTING-AND-DEPS.md)) — IN FLIGHT:
> `font8x8`, `bytemuck`, `sha2` and `rusqlite` are gone (E-1/E-2/E-3/E-4
> landed; the local-only product build is at ZERO external registry crates);
> **`ash` remains until E-5 closes and `naga` (build-graph-only) until E-6
> closes**; SDL3 is the one owner-carved exception. The measured census at
> the current tree is 7/7/0/45/55 (default / presentation / local-only /
> build-deps / lock — `scripts/dep-census.sh`, re-run 2026-12-08); the
> historical E-0 baseline (30/22/15/62/81 at `bb80fe0`) is labeled by tree
> in [depelim-baseline.md](../depelim-baseline.md). Owner brief of record:
> `OWNER-BRIEF-2026-12-05-DEPELIM.md`.

Every number in this section is a remeasured actual with its command, tree
and exit status; nothing is inherited from the E-0 table or the brief's
estimates. Evidence logs: `fa01-census-rerun.log`,
`fa01-feature-graph-audit.log`, `fa01-duplicate-families.log` (all under
`~/.local/state/opencode/wave-2d-evidence/`).

---

Every number below was MEASURED by this lane at this tree (the brief's §3
re-measure law: "never inherit this brief's numbers unmeasured"). Where the
brief's §2/§5 estimates diverge from the measurements, the divergence is
recorded with its reconciliation — never silently repined, never
reinterpreted. The census gate (`scripts/dep-census.sh`, wired into
`engine-ci.yml` by this lane) pins the §A values; the count-gate selftest
enforces the §A.4 arithmetic and the gate's structural shape.

---

## Part A — the five-shape dependency census (the pins of record)

### A.1 The commands of record and the extraction rule

The four `cargo tree` shapes run over the engine-slice composition (the
product surface — every crate this campaign touches resolves through it), plus
the lock census:

1. **default** (sqlite + presentation):
   `cargo tree -p engine-slice -e normal --prefix none`
2. **presentation, no sqlite**:
   `cargo tree -p engine-slice -e normal --prefix none --no-default-features --features presentation`
3. **local-only** (the headless local-only product shape):
   `cargo tree -p engine-slice -e normal --prefix none --no-default-features`
4. **default incl. build-deps** (the naga shader-compiler shape):
   `cargo tree -p engine-slice -e normal,build --prefix none`
5. **Cargo.lock unique externals**: every `name = "..."` field immediately
   following a `[[package]]` header in the committed `Cargo.lock`.

Extraction rule (deterministic, documented in the gate script): `--prefix
none` emits one package per line as `name vERSION [extras]`; the first
whitespace-delimited token of every line is the crate NAME (version, the
`(*)` dedup marker, and the workspace members' absolute paths never leak into
the projection); workspace members are excluded by exact-line match against
the run-time-derived `cargo metadata --no-deps` member list (never hardcoded
— a seventh workspace crate excludes itself); `sort -u` over the name-only
projection is the uniqueness set; the count is its line count. `grep -c .`
returns `0` (with exit 1) on an empty projection — a zero count is still
compared, and an empty tree can never pass a nonzero pin. A cargo failure
aborts before any count is taken.

### A.2 The measured table

| Shape | MEASURED (this lane, ×2 byte-identical) | Brief §2 | Disposition |
|---|---|---|---|
| default (sqlite + presentation) | **30** | 31 | pin = measured 30 (Linux) |
| presentation, no sqlite | **22** | 23 | pin = measured 22 (Linux) |
| local-only (`--no-default-features`) | **15** | 15 | match |
| default incl. build-deps | **62** | 63 | pin = measured 62 (Linux) |
| Cargo.lock unique externals | **81** | 81 | match |

Gate output (all five counts green), md5 `8a271ea2c72538512d2ab4ef8481f188`,
byte-identical across repeated runs at this tree.

### A.3 The divergence, RECONCILED — the brief's table is the Windows resolution

The brief's three tree-shape numbers (31/23/63) each exceed the Linux
measurements by exactly one. This lane reconciled the divergence before
recording it: **the brief's §2 table is the Windows-host resolution.**

| Host target | default | presentation | local-only | build-deps |
|---|---|---|---|---|
| x86_64-unknown-linux-gnu (the CI Linux leg — the pinned host) | 30 | 22 | 15 | 62 |
| x86_64-pc-windows-msvc | **31** | **23** | 15 | **63** |
| x86_64-pc-windows-gnu | **31** | **23** | 15 | **63** |
| x86_64-apple-darwin | 30 | 22 | 15 | 62 |
| aarch64-apple-darwin (the CI macOS leg) | 30 | 22 | **16** | 62 |

`windows-link` is the one target-gated external the Windows graphs add (the
owner's rig is Windows — the brief's numbers were measured there); local-only
and the lock census are platform-independent and match on both hosts, which is
exactly where the brief's table agrees with Linux. The one further platform
variance: **aarch64-apple-darwin local-only = 16** (sha2's `cpufeatures`
pulls `libc` on that target; on x86_64 it uses intrinsics) — no CI exposure,
because the census step is Linux-only by design (`cargo tree` resolves for
the host target; the pins describe exactly the x86_64-linux graph the Linux
leg runs, and the count-gate selftest pins that Linux-only gating).

Alternative extraction rules probed and RULED OUT before the reconciliation
(none reproduces the brief's row on any single host either):

| Variant (default shape unless noted) | default | presentation | local-only | build-deps |
|---|---|---|---|---|
| full-line uniqueness (no first-token projection) | 44 | 36 | 22 | 82 |
| `--target all` | 42 | 23 | 16 | 73 |
| `-e all` | 62 | 62 | 29 | — |
| `--all-features` | 30 | — | — | — |
| `-e normal,dev` | 30 | — | — | — |
| workspace union (`--workspace`) | 30 | — | — | 62 |

(The `--target all` presentation value 23 coincides with the brief's number,
but that rule fails every other shape on every host — it is not the brief's
rule; the Windows-target reconciliation above reproduces the brief's ENTIRE
row exactly.)

Disposition (the brief's own re-measure law + the tie-break law — pins only
from measured actuals): **the census gate pins the measured LINUX values**
(30/22/15/62/81), because its CI step runs on the Linux leg; the
reconciliation is recorded here and in `depelim-rulings.md`; the owner may
strike or correct any row. Nothing downstream depends on the brief's
unmeasured numbers.

### A.4 The shape decompositions (the arithmetic the selftest enforces)

- **presentation − local-only = 7** (the presentation/surface tree):
  `ash bitflags font8x8 libc libloading sdl3 sdl3-sys`
- **default − presentation = 8** (the sqlite tree):
  `fallible-iterator fallible-streaming-iterator foldhash hashbrown hashlink
  libsqlite3-sys rusqlite smallvec`
- **build-deps − default = 32** (the build tree — naga + its deps + the
  C build tooling):
  `arrayvec autocfg bit-set bit-vec cc cfg_aliases cmake
  codespan-reporting equivalent find-msvc-tools half hexf-parse indexmap libm
  log naga num-traits once_cell pkg-config pp-rs rpkg-config rustc-hash
  sdl3-src shlex spirv thiserror thiserror-impl unicode-width unicode-xid
  vcpkg zerocopy zerocopy-derive`
- **lock − build-deps = 19** (target- or feature-gated transitive
  resolutions, absent from every host graph the campaign pins — verified by
  `cargo tree -i` at this tree): the sdl3 crate's optional image/mixer/ttf
  stacks (`sdl3-image-src` `sdl3-image-sys` `sdl3-mixer-src` `sdl3-mixer-sys`
  `sdl3-ttf-src` `sdl3-ttf-sys`, 6); the wasm32 SQLite stack
  (`rusqlite → sqlite-wasm-rs → rsqlite-vfs → wasm-bindgen` + its macro
  support + `js-sys` `bumpalo` `rustversion`, 9); naga's optional petgraph
  analysis path (`petgraph` `fixedbitset`, 2); `half`'s gated `crunchy` (1);
  `windows-link` (the Windows targets, 1).
- **local-only = 15** = the bytemuck tree (6: `bytemuck bytemuck_derive
  proc-macro2 quote syn unicode-ident`) + the sha2 tree (9: `sha2 digest
  block-buffer crypto-common const-oid hybrid-array typenum cpufeatures
  cfg-if`) — the exact trees E-1/E-2 (bytemuck, −6) and E-3 (sha2, −9)
  eliminate; **E-3's landing takes local-only to ZERO — the campaign's named
  end-state census.**
- **default = 30** = the local-only 15 + the presentation tree 7 + the sqlite
  tree 8.

### A.5 The lock census (81)

Platform-independent (the lock carries every target's resolution), parsed
from the `[[package]]` name fields with the same member exclusion. 81 = the
62 Linux build-deps graph + the 19 gated resolutions above. The campaign's
landings move this count ONLY by removal, and each move is re-measured at
its lane — never extrapolated from this table. One law for the landings to
carry: a crate leaves a TREE shape when it leaves that graph, but leaves
the LOCK only when no remaining target/feature combo references it (e.g.
`hashbrown`/`foldhash` survive an E-4 landing while `indexmap` — naga's dep
— still references `hashbrown`); tree-shape deltas and lock deltas are
different measurements.

---

## Part B — the per-target elimination inventories (the scopes of record)

Every later lane re-measures its own inventory deltas against this section
(never inherits); the counts below are the E-0 scope of record.

### B.1 `sha2` (engine-persist; lane E-3 — REUSE, never a second implementation)

- **8 src files** carry `use sha2::{Digest, Sha256}` — 9 import sites
  (`residency.rs` has two: `:448` and `:603`):
  `ancestry_accounting.rs` (imports 1; `Sha256::new()` ×4),
  `batch_completion.rs` (1; ×1), `chain_walk.rs` (1; ×1), `checkpoint.rs`
  (1; ×2), `hash.rs` (1; ×1), `journal.rs` (1; ×4), `range_completion.rs`
  (1; ×2), `residency.rs` (2; ×2).
- Call surface across engine-persist src: `Sha256::new()` **17**,
  `.update(` **57**, `.finalize()` **17** (the crate's streaming shape —
  field-held state, not one-shot digests).
- Field-held streaming state: `mac: Sha256` at
  `ancestry_accounting.rs:1152`, `:1352`, `:1431` (maps 1:1 onto the reuse
  target's incremental API).
- **The reuse target** (brief §7; the in-tree asset of record):
  `engine-core/src/sha256.rs`, 227 lines — `pub(crate) fn digest(bytes:
  &[u8]) -> [u8; 32]` (`:13`), `Sha256::new()` (`:46`) / `update(&mut self,
  bytes: &[u8])` (`:60`) / `finish(mut self) -> [u8; 32]` (`:92`). The E-3
  shape: promote `pub(crate)`→`pub` (additive), a `finalize()` alias if the
  persist call sites need the name; NEVER a second implementation.
- Brief §7 said "~10 files" — measured **8** (recorded, not repined).
- Expected E-3 census effect: −9 (the sha2 tree, §A.4); **local-only → 0**.

### B.2 `bytemuck` (engine-renderer + engine-animation; lane E-2 — pre-ruled shape, rulings DE-1)

- **13 files** (0 test refs): `engine-animation/src/lib.rs` +
  12 engine-renderer files — `lit_mesh.rs`, `overlay.rs`, `proxy_mesh.rs`,
  `scene.rs`, `scene_description.rs`, `scene_culling.rs`,
  `vulkan/pipelines.rs`, `vulkan/passes/corner.rs`,
  `vulkan/passes/proxy_draw.rs`, `vulkan/frame.rs`, `vulkan/uploads.rs`,
  `vulkan/context.rs`.
- **6 derive types** (`#[derive(Pod, Zeroable)]` shapes):
  `SkinnedVertex` (engine-animation/src/lib.rs:624), `LitVertex`
  (lit_mesh.rs:13), `OverlayVertex` (overlay.rs:6), `ProxyVertex`
  (proxy_mesh.rs:24), `SceneVertex` (scene.rs:15), `FrameParams`
  (vulkan/passes/corner.rs:42, `pub(crate)`).
- **1 trait bound**: `vulkan/uploads.rs:148` —
  `pub(super) unsafe fn upload_layers<T: bytemuck::Pod>`.
- `cast_slice` **13 sites**: scene_description.rs:1184,1185;
  scene_culling.rs:796,797,916,917; vulkan/pipelines.rs:519,534;
  vulkan/passes/corner.rs:286; vulkan/passes/proxy_draw.rs:516,529,542;
  vulkan/context.rs:924.
- `bytes_of` **4 real sites** (the `retained_bytes_of` hits in journal.rs /
  orchestration.rs are unrelated identifiers): lit_mesh.rs:146;
  vulkan/frame.rs:2338,2750,2777.
- Brief §6 said "~30 files" — measured **13** (recorded, not repined).
- Expected E-2 census effect: −6 (the bytemuck tree, §A.4); local-only
  15 → 9 (the sha2 tree alone remains).

### B.3 `font8x8` (engine-renderer; lane E-1 — the first elimination)

- **3 `BASIC_LEGACY` code sites**: glyph_atlas.rs:81 (production),
  glyph_atlas.rs:190 (in-src `mod tests`, `:177`), overlay.rs:227
  (production).
- The overlay test-module font-literal pins derived from font8x8 0.3.1
  (overlay.rs `mod tests` at `:246`): the `'A'` row bytes `0x0C 0x1E 0x33
  0x33 0x3F 0x33 0x33 0x00` and their 28-set-pixel count at `:285`/`:312`/
  `:367` — E-1 must keep these witnesses byte-identical (the embedded table
  is the same data).
- Prose/comment mentions (no code effect): glyph_atlas.rs:1,16,29,37,76;
  overlay.rs:90,114,285,312,367; combat_demo.rs:1586,1605,1957;
  engine-slice/tests/combat_world.rs:1476,1484 (the 2 test-file refs —
  comments citing the vendored font).
- Brief §5's test-ref estimate ("2 test refs") matches the measurement
  exactly (the two combat_world.rs comment refs); the production-site
  count (3) also matches the brief. No divergence on this target.
- Expected E-1 census effect: −1 on every tree shape carrying the
  presentation tree (default 30→29, presentation 22→21, build-deps 62→61,
  lock 81→80; local-only unmoved at 15).

### B.4 `ash` (engine-renderer; lane E-5 — the long arc, owner-ratified design first)

- **The full `vk::` surface: 2,416 lines / 2,474 occurrences over 21 renderer
  src files** (line counts; occurrences = `grep -o | wc -l`):

  | file | lines | | file | lines |
  |---|---|---|---|---|
  | vulkan/passes/post_draw.rs | 405 | | vulkan/passes/proxy_draw.rs | 64 |
  | vulkan/pipelines.rs | 271 | | vulkan/swapchain.rs | 61 |
  | vulkan/passes/reflection_draw.rs | 258 | | vulkan/passes/corner.rs | 56 |
  | vulkan/passes/skinned_draw.rs | 219 | | vulkan/capture.rs | 51 |
  | vulkan/passes/shadow_draw.rs | 203 | | vulkan/passes/sky_draw.rs | 47 |
  | textures.rs | 186 | | config.rs | 35 |
  | vulkan/staging.rs | 163 | | descriptors.rs | 29 |
  | vulkan/frame.rs | 145 | | vulkan.rs | 25 |
  | vulkan/context.rs | 98 | | vulkan/passes/scene_record.rs | 19 |
  | vulkan/resources.rs | 73 | | scene_description.rs | 7 |
  | | | | renderer.rs | 1 |

- **The brief's "1,145 refs / 13 renderer src files" reconciles exactly** as
  the non-`passes/` subset: config 35 + descriptors 29 + renderer 1 +
  scene_description 7 + textures 186 + capture 51 + context 98 + frame 145 +
  pipelines 271 + resources 73 + staging 163 + swapchain 61 + vulkan.rs 25 =
  **1,145 over 13 files**. The E-5.0 inventory must carry the FULL 21-file
  surface, not the brief's subset.
- **Tests: 3 files, 57 lines / 59 occurrences** —
  capture_publication_witness.rs (19/21), color_contract.rs (36/36),
  scene_replacement.rs (2/2). Brief §2's test-ref estimate ("~32") is
  recorded as a divergence: the measured surface is 59 occurrences over 3
  renderer test files (recorded, not repined).
- **159 unique `vk::`-qualified symbols** (src; the test files introduce no
  new ones); `ash::` direct paths 38 occurrences in src (`ash::Device`,
  `ash::Entry`, `ash::ext`, `ash::khr`, `ash::vk`, `ash::vk::Handle`, the
  two `ash::vk::Format` literals).
- Import surface: `use ash::vk;` at 25+ sites (descriptors.rs:4,
  textures.rs:45 [a `pub use`], renderer.rs:5, config.rs:3/1628/1656,
  vulkan/resources.rs:21, pipelines.rs:15, capture.rs:14/740/795/834,
  swapchain.rs:9, the eight passes, frame.rs:49/3390, staging, context);
  `use ash::Entry` at vulkan/loader_stack.rs:92; `use ash::ext` / `use
  ash::khr` at vulkan/context.rs:13-14.
- The extension loaders (the E-5.1 FFI surface's first consumers):
  `khr::surface::Instance::new` (context.rs:568),
  `ext::debug_utils::Instance::new` (context.rs:569),
  `khr::swapchain::Device::new` (context.rs:760); the bundled-loader stack
  `vulkan/loader_stack.rs` is the loader record of record (the pp2c
  landing); the portability-subset / portability-enumeration probes appear
  in context/config.
- Expected census effect: measured at the E-5 lanes (ash removes `ash` +
  its `libloading` edge from every presentation-carrying shape; the
  sdl3 `ash`-feature re-point is part of the design).

### B.5 `rusqlite` (engine-persist; lane E-4 — OWNER-SHAPE-GATED, rulings DE-2)

- Dep spec: `crates/engine-persist/Cargo.toml:20` —
  `rusqlite = { version = "0.40.2", features = ["bundled", "limits",
  "backup"], optional = true }`, enabled by the crate's `sqlite` feature
  (`:32`); the default-features surface (the front-door
  presentation+SQLite contract) resolves it through engine-slice.
- **The surface** (physical / nonblank lines):
  facade `src/sqlite.rs` 1,094 / 1,027; `src/sqlite/backup.rs` 294 / 279;
  `meta.rs` 378 / 359; `reclaim_exec.rs` 1,168 / 1,147; `rows.rs` 380 /
  362; `walks.rs` 185 / 169 — total production 3,499 / 3,343.
- **The behavior oracle** (test modules, physical lines):
  `sqlite/c5b_sqlite_tests.rs` 459 + `c5d_sqlite_tests.rs` 75 +
  `exclusion_tests.rs` 4,485 + `sqlite/tests.rs` 217 = **5,236 lines** (the
  brief's "~5,200" estimate reconciles to this).
- API items used (occurrences across the production surface):
  `Connection` 37, `OpenFlags` 4, `TransactionBehavior` 9, `params` 33 —
  the typed surface a Shape-B FFI must preserve; the transaction contract
  (`BEGIN IMMEDIATE`, the typed ROLLBACK path, the WAL snapshot read) is
  the load-bearing invariant (brief §8).
- Expected census effect (measured at the lane, post-ruling): Shape A
  (delete the provider) removes the sqlite tree (8, §A.4) from the default
  shape; Shape B (vendored amalgamation + hand-rolled FFI) removes the
  same 8 from the default tree shape (`libsqlite3-sys`'s bundled C becomes
  a vendored snapshot — a second pinned-C asterisk, NOT a registry
  dependency) — the lock census shrinks by FEWER than 8 (the
  shared-with-naga's-indexmap crates `hashbrown`/`foldhash` survive;
  §A.5's law); the exact per-shape deltas are the lane's own measurements.

---

## Part C — the pin world at E-0 (what later lanes must not move silently)

- **The five census pins** (`scripts/dep-census.sh`, `expected_*`): default
  30 / presentation 22 / local-only 15 / build-deps 62 / lock 81 — the
  LINUX resolution (§A.3); a landing moves its pins AND the §A.4
  decomposition arithmetic together, from measured actuals, or the
  count-gate selftest fails (the shape-chain control).
- **The fingerprint/save content pins** (unchanged by this lane, re-verified
  in §D): `engine=6504123a47cab66f`, `state=937bd3b6f56f07e0`,
  `save-len=1209`, `save-fnv=c6c1b46c7d21843b`.
- **The heavy-shard test pins** (engine-ci.yml, unchanged by this lane):
  g1 700/48/59, g2 104/14/14, g3 257/7/20 — sum **1061/69/93**.
- **The count-gate selftest output md5 chain** (each move recorded with its
  landing; this lane's is the seventh move):
  `07c2a532 → b84b96d9 → 795fecce → 124c587b → f010bde4 → f5e249c0 →
  b4035c54` (E-0's, measured ×2 byte-identical — the dep-census cases join
  the enumeration).
- **The census gate output md5**: `8a271ea2c72538512d2ab4ef8481f188`
  (measured ×2 byte-identical at this tree) — moves only when a count
  moves.
- **Cargo.lock**: zero delta vs `bb80fe0` (this lane); every campaign
  landing moves it ONLY by removal, with the lock census re-measured.
- The E-0 workflow diff is purely additive: the 20-check CI job census is
  unchanged (the census step joins the existing `build-and-test` Linux leg;
  no existing step, pin, or leg touched).

---

## Part D — the E-0 gate evidence (the lane's final gate run, at the PR head)

All gates run at the lane worktree with the fresh build dir
`/tmp/opencode/depelim-e0-build`; the heavy shards and fp/save run the
workflow's own command shapes verbatim.

| Gate | Result |
|---|---|
| `cargo fmt --all -- --check` | **exit 0** (zero output) |
| `cargo clippy --workspace --all-targets -- -D warnings` | **exit 0, zero diagnostics** (fresh dir `/tmp/opencode/depelim-e0-build`) |
| docs gate (`bash scripts/ci-docs-gate.sh`) | **all cases green, exit 0** (the new depelim links resolve) |
| dependency census (`bash scripts/dep-census.sh`) | **green, exit 0** — 30/22/15/62/81, output md5 `8a271ea2c72538512d2ab4ef8481f188` ×2 byte-identical |
| census negative control | **RED, exit 1** at the doctored pin 30→31 — `CENSUS MISMATCH: default 30 != 31` + `dep-census: 1 MISMATCH(ES)`; restored → **green, exit 0** (the doctored fixture ran from `scripts/` so the repo-root `cd` could not mask the defect; the `/tmp`-copy variant that fails on `cd` instead of the census was diagnosed and discarded — wrong defect shape) |
| count-gate selftest (`bash scripts/ci-count-gate-selftest.sh`) | **all cases green, exit 0** ×2 — new standing output md5 `b4035c5483782ba8712e588807294e6b` ×2 byte-identical (the chain's seventh move) |
| fingerprint self-test ×2 | **byte-identical between runs, pins EXACT** — `engine=6504123a47cab66f`, `state=937bd3b6f56f07e0` |
| spine-save self-test ×2 | **byte-identical between runs, pins EXACT** — `save-len=1209`, `save-fnv=c6c1b46c7d21843b` |
| heavy shard g1 (the workflow's command pair incl. the `--doc` leg) | **exit 0 — 700 passed / 48 ignored / 59 result lines, PINS EXACT** |
| heavy shard g2 | **exit 0 — 104 passed / 14 ignored / 14 result lines, PINS EXACT** |
| heavy shard g3 | **exit 0 — 257 passed / 7 ignored / 20 result lines, PINS EXACT** (run 2 of the lane's gate sequence: the first runner was SIGTERM'd at its shell-tool 300s cap mid-g3 with g1/g2 already stood and recorded; the act-2 re-run from the warm build dir completed all 18 binaries) |
| `git status --porcelain` | **clean at the final tree** — exactly the lane's three commit-3 files during the run (`docs/depelim-campaign.md` + `docs/depelim-rulings.md` amended, `docs/depelim-baseline.md` new), zero strays after (the shard `tee` logs removed as in CI) |
| `git diff --check` (work + range vs `bb80fe0`) | **exit 0 both** (no whitespace errors) |
| `git diff bb80fe0 -- Cargo.lock` | **empty (zero delta)** — verified at every commit of this lane |
| new dependencies of any kind | **none** (the census tooling is bash + awk + grep + cargo tree/metadata) |

The lane's full tree vs the base: 7 files, +680/−2 — `scripts/dep-census.sh`
(new), `scripts/ci-count-gate-selftest.sh` (+264), `.github/workflows/engine-ci.yml`
(purely additive step + provenance comment), `docs/depelim-campaign.md`,
`docs/depelim-rulings.md`, `docs/depelim-baseline.md` (new),
`docs/README.md` + `docs/engineering-excellence/README.md` (the index
rows). Zero Rust source, zero manifests.
