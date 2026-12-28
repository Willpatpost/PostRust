# G01 — The source → offline cook → runtime boundary (design)

**Status: DESIGN DELIVERED + THE RENDERED FIXTURE + THE ONE-SHOP EXPERIMENT LANDED
(test-only, one PR); NOTHING PURCHASED, NO NEW CODEC, NO NEW DEPENDENCY, NO HARDWARE
COMMITMENT, NO FINAL BUDGET — owner ruling 6 "choose B" (the handoff's §D5 brief),
every enforcement step below RATIFICATION-GATED.**

> **Current-status reconciliation — 2026-12-28 (main `5e58d811`).** PR #332 later merged at `a0bd3ee2`, and ordinary `Renderer::attach_program` now selects `ExperimentalScenePolicy::PerMaterialSamplers` (`renderer.rs:1192`). References below to B as only a direction or to promotion as pending are therefore historical. The experimental cooked format is **PRCOOK02**, not PRCOOK01; its layout, public compatibility, live project wiring, and valuable-project rollout remain owner-gated. The original design and E3 comparator text is preserved below as dated evidence.

- The charter: `~/.local/state/opencode/g01-charter.md` (the owner's ruling 6).
- The rendered fixture (this PR): `crates/engine-slice/tests/render_mip_levels.rs`
  — both orders, the exact clamped-regime oracles, the strand law at every sweep
  pose, the one-shop measurement. Evidence:
  `~/.local/state/opencode/g01-evidence/` (the device log, the gates, this
  document's numbers).
- The report + the RETURN FORM: `~/.local/state/opencode/g01-evidence/G01-REPORT.md`.

## 1. The boundary as it exists today (measured facts, not proposals)

**SOURCE** — authored content today is generated, not acquired: the procedural
albedo set (`proc_texture.rs`, linear UNORM, single level, nearest — the D-G5-1
grandfather), the glTF lane's authored meshes, and the swatch class this fixture
introduces (test-only). A texture enters the renderer as one `TextureAsset`
(`bytes`, its own typed `extent`, a `TextureRole`) through
`Renderer::attach_program` / `attach_scene`.

**THE COOK THAT LIVES INSIDE THE RUNTIME** — at every attach the corner pass:

1. derives each asset's upload plan from its role and extent
   (`plan_texture_upload` — the semantics/format/chain-depth/filtering table),
2. **generates the full offline mip chain on the CPU at attach time**
   (`generate_mip_chain` — the 2×2 box filter in linear light for sRGB, the
   Vulkan floor rule `max(1, base >> k)` on odd extents),
3. uploads the chain per-level through the pooled staging batch
   (`Texture::upload_mip_chain_in` — ONE `TextureCopyMips` record per chain),
4. creates the scene's sampler pool and asks it for the FIRST asset's policy
   (`corner.rs`'s attach: `upload_plans.first()` → `SamplerPool::ensure_for`).

**THE SAMPLER BOUNDARY (the residual)** — binding 0 of the scene pass's
descriptor layout is ONE shared IMMUTABLE sampler (`p_immutable_samplers`,
`descriptor_count 1`), and its policy IS the first asset's plan. The pool's
trilinear sampler is created LAZILY on the first `Trilinear` request
(`max_lod VK_LOD_CLAMP_NONE`, the #292 fix); the nearest sampler keeps its
`[0, 0]` LOD clamp (the grandfathered single-level contract). **The rendered
consequence, demonstrated by this PR's fixture**: in a mixed-role scene the
first asset's policy governs EVERY material's sampling —

- a WORLD material first: every wall samples trilinear (the chains served; the
  census shows the third sampler; the deep pose samples the chain's 1×1 level
  `[61, 61, 61]`; the sweep shows 9 distinct served colors — real LOD
  transitions);
- the PIXEL ART first: every wall samples through the nearest sampler whose
  zero maxLod clamps LOD to 0 — **every uploaded chain is stranded at its base
  level at every distance** (the strand law: every sampled pixel is a base
  texel, best oracle distance 0–1 across all twelve sweep poses).

**THE COSTS TODAY (measured on this PR's fixture, software rasterizer —
correctness-class evidence)** — chain generation + upload ride the attach's
pooled batch: 2 upload submits, a 65,536 B staging pool, 0.13–0.24 ms of
blocking upload wait per attach; residency is the FULL chain at all times
(the fixture's three assets: 33,680 device bytes by the admission estimate;
the one-shop's five: 49,196); there is no streaming, no eviction, and no
per-asset budget — every attached chain stays resident until the scene is
replaced.

## 2. The boundary proposed (source → offline cook → runtime)

The design moves the cook OUT of the runtime without adding anything the
runtime does not already know how to do. **The cook is the runtime's own pure
functions relocated, not a new decoder** — the same
`generate_mip_chain` and the same `plan_texture_upload` table, run at authoring
time against the same source bytes, producing the same bytes the runtime would
produce (this equivalence is the design's central invariant and the fixture's
future RED).

```
SOURCE (authored, per asset)                OFFLINE COOK (deterministic)              RUNTIME (ingest only)
─────────────────────────                   ─────────────────────────────             ─────────────────────
authored RGBA8 base level        ──────▶   plan  = plan_texture_upload(role,    ──▶  admission (device-free):
+ typed extent (odd, rectangular             extent)                                · bytes/extent match
  admissible)                               chain = generate_mip_chain(             · chain matches the floor
+ role (WorldMaterial / PixelArt /           plan.semantics, extent, bytes)            rule + the plan's depth
  …)                                        artifact = base ‖ chain levels          · artifact digest == the
+ IDENTITY (name, licensing,                 + plan + digest                          manifest's digest
  source hashes) — NEVER part of the                                                  · residency budget from
  runtime artifact; lives in the                                                     the manifest
  SOURCE manifest only                     std-only, platform-independent,          upload (the existing
                                            byte-deterministic, no codec             per-level copies path —
                                                                                     the staged bytes and the
                                                                                     command sequence are the
                                                                                     retained form's own)
```

**What each side owns:**

- **The source manifest** carries identity, licensing and source hashes — the
  charter's law: licensing + hashes live OUTSIDE runtime data. The runtime
  artifact carries NO provenance beyond its content digest (the manifest's
  digest field is the runtime's only identity check).
- **The cook** is engine code (std-only, no dependency, no codec — RGBA8 stays
  the format; any codec is an owner decision explicitly DEFERRED). Its outputs
  are byte-identical on every platform because its inputs are bytes and its
  arithmetic is the already-portable generator (sRGB decode/encode, fixed
  tap order — the E6/E10 determinism discipline).
- **The runtime** never generates a chain at attach again: it reads the cooked
  artifact (bounded reads — the #293 law), validates it device-free at
  admission (the existing admission's own contracts, extended to the chain),
  and uploads the pre-packed levels through the existing per-level path.

**The migration ladder (each step its own lane, RED first, ratification-gated —
nothing in this PR implements any of them):**

1. `TextureAsset` gains an OPTIONAL pre-cooked chain (`None` = today's
   generate-at-attach grandfather, byte-identical — every existing attach
   unchanged by construction). The admission validates a present chain against
   the planner's own floor rule and the plan's depth (a mismatch refuses
   typed).
2. The corner attach consumes a present chain instead of generating one (the
   upload seam already takes a chain — `upload_mip_chain_in`; the generation
   call site is the single seam).
3. The cooked-artifact reader: the manifest + the packed levels, bounded
   reads, the digest check, fail-closed typed refusals (the D2-F-24 shape).
4. The sampler-policy boundary (§4) — its own decision, not smuggled in.

## 3. The boundary's invariants (the laws)

1. **Byte-determinism across the boundary**: for the same source bytes, the
   cooked artifact's levels are byte-identical to the chain the runtime
   generates today (the same function; the runtime admission's digest check
   pins it — a stale or corrupted artifact refuses, never renders wrong).
2. **Fail-closed at admission, device-free**: every contract (extent/bytes,
   chain floor rule, plan depth, digest) is checked BEFORE anything is built —
   the existing admission discipline, extended.
3. **Zero new dependencies, no codecs**: the cook is std-only engine code; a
   codec or a new crate is an owner decision (the AGENTS.md dependency law).
4. **Residency budgeted from the manifest, measured before adopted**: the
   admission's `resident_device_bytes` is the CPU-verifiable estimate; any
   enforced budget waits for measurements on real hardware (the charter's
   "measure before adopting").
5. **The original corner unchanged**: every step above is additive with the
   grandfather byte-identical; the corner battery and every legacy capture
   pin the proof (this PR's own gates: the corner + orientation batteries
   green at the fixture's tree).

## 4. The shared-sampler boundary — options for the owner (NOT implemented)

The fixture renders the residual: in a mixed-role scene, EVERY material
samples through the FIRST asset's policy (the immutable binding-0 sampler).
The three shapes considered, with their trades:

- **(a) Per-material immutable samplers** — the layout's binding 0 carries one
   immutable sampler per material (the count is known at attach — the
   descriptor families already size from the admitted material count, and the
   cook's manifest declares each material's policy). Exact per-material
   policy; the layout grows with the material table (bounded by the admitted
   count); the pool serves both policies exactly as it does today.
   **[E3 truth-up, 2026-12-19] NEVER IMPLEMENTED, and never the measured
   comparator: the comparison the COOK battery ran is option (b)'s
   prototype against the LANDED first-asset default, both in-tree. The
   owner's handoff-21814363 item-4 ruling names B the implementation
   DIRECTION with the default promotion a separate sign-off; (a) remains a
   design option only.**
- **(b) Non-immutable samplers** — binding 0 a sampled image, the sampler
   bound per material at write time. Same capability, more descriptor writes
   per frame, the immutable-sampler optimization lost. **[E3 truth-up,
   2026-12-19] THE OWNER'S CHOSEN DIRECTION at the time (B —
   `PerMaterialSamplers`, implemented as the experimental attach policy).
   #332 later made it the ordinary attach path. The E3 validation battery
   (DECISIONS `E3-SAMPLER-VALIDATION`) is its correctness + cost
   evidence.**
- **(c) Role-split pass families** — world materials and pixel art in
   separate passes/layouts. The most structural change (a second scene pass
   family, census growth); buys nothing (a) does not.

**Status (post-#332, current at 2026-12-28): B is no longer merely the
implementation DIRECTION.** #332 merged at `a0bd3ee2`, and ordinary attach
now selects `PerMaterialSamplers`; earlier deferred-promotion statements
elsewhere in this document are dated history. Option (a) was never implemented or
measured. The fixture remains the standing instrument: both orders stay in
the battery, and the strand law is evaluated against the per-material policy.
Public compatibility and any new cooked-format rollout remain separate owner
gates.

## 5. The rendered fixture (delivered in this PR)

`crates/engine-slice/tests/render_mip_levels.rs` — a NEW, isolated binary
(zero contact with the corner, its builder, or any production file; the
original corner is UNCHANGED and its batteries re-run green at this tree):

- **Generated swatches** (no acquired content), all ODD extents: 65×65 and the
  RECTANGULAR 45×27 world materials (full chains under the planner's
  `1 + ilog2(max axis)` law: 7 and 6 levels) + the 33×33 pixel art (single
  level). Each level's appearance is distinct by construction (the
  2×2-checker block mosaic over a 16-color two-band palette; the deep 1×1
  blend lands in the bands' gap — the pure battery pins the ≥8/255
  discriminator margin on the actual bytes).
- **Both orders** of the same three assets (`[world, world, pixel art]` vs
  `[pixel art, world, world]`) — the first-asset shared-sampler law exercised
  both ways.
- **The exact oracles at the clamped regimes** (where no LOD approximation
  can blur them): the close pose (LOD < 0, clamped to level 0 — bilinear under
  the trilinear sampler vs the exact texel under nearest, on boundary-safe
  pixels) and the deep pose (the whole chain clamped at its 1×1 level — the
  served order samples exactly `[61, 61, 61]`, the deepest texel).
- **The moving camera**: a twelve-pose log-spaced sweep (0.8 m → 100 m) with
  lateral drift; per pose per wall: the served law (inside the chain's lit
  envelope; 9 distinct served colors — real transitions) and the STRAND LAW
  (every sampled pixel a base texel — the chain never contributes under the
  pixel-art-first sampler).
- **The census laws**: 3 samplers world-first (atlas + scene nearest + the
  lazy trilinear) vs 2 pixel-art-first (the trilinear never created); equal
  `texture_bytes` (51,968) across orders — the same asset set.
- **The metrics** (§7).

## 6. The one-shop experiment (delivered in this PR)

The same file's second device test: a shop from five generated world-material
swatches (brick front 97×33, sign band 65×9, awning 33×17, door 17×33, ground
65×65 — a five-material generalized admission), one close-pose exact oracle on
the sign band, a forty-frame moving-camera dolly, and the cook-artifact
measurement: the packed base+chain blob written to a real file and stated on
disk.

**These numbers are correctness-class evidence on a software rasterizer
(llvmpipe, LLVM 20.1.2, Vulkan 1.4.318) — the CI's own lavapipe discipline:
they prove the boundary's MECHANISM, never owner-hardware performance.**

## 7. The measured metrics (this PR's evidence log)

| Metric | Fixture order A (world first) | Fixture order B (pixel art first) | One-shop |
| --- | --- | --- | --- |
| Sampled results | close/deep exact; 9 distinct served colors | close exact; every sweep sample a base texel (strand) | sign close pose exact |
| Disk bytes (cooked artifact) | 33,056 B (the same three assets) | 33,056 B | 48,156 B (5 assets, measured on a real file) |
| Peak upload (staging pool) | 65,536 B (0 growth events) | 65,536 B | 65,536 B |
| Residency (admission estimate) | 33,680 device bytes | 33,680 | 49,196 device bytes |
| texture_bytes (device census) | 51,968 | 51,968 | 75,520 |
| Samplers | 3 (trilinear created) | 2 (trilinear never created) | 3 |
| Upload submits / blocking wait | 2 / 179,423 ns | 2 / 241,313 ns | 2 / 130,456 ns |
| CPU frame ms p50/p99/max | 1.94 / 2.43 / 2.43 (sweep) | 1.95 / 4.00 / 4.00 | 2.02 / 4.49 / 4.49 (dolly) |
| GPU render ms p50/p95/p99/max | 1.18 / 14.20 / 14.20 / 14.20 | 1.08 / 10.35 / 10.35 / 10.35 | 1.39 / 3.67 / 10.74 / 10.74 |
| Stalls (arena growth / swapchain) | 0 / 0 | 0 / 0 | 0 / 0 |
| Validation errors | 0 | 0 | 0 |
| Hardware | llvmpipe (LLVM 20.1.2, 256 bits), cpu, Vulkan 1.4.318, B8G8R8A8_UNORM | (the same) | (the same) |

(The fixture's three cooked assets pack to 33,056 B on disk: 65×65 → 22,360 B
— the 16,900 B base plus 5,460 B of derived levels; 45×27 → 6,340 B — 4,860 +
1,480; 33×33 → 4,356 B, single level. All numbers from
`g01-evidence/fixture-device-lavapipe-final.log`, exit 0.)

## 8. The proposed 40 m street charter (a PROPOSAL for the owner's review —
separate authorization, NOT this PR's work)

1. **A separate ORIGINAL 40 m street, commissioned only after the fixture
   passes** (it has — on the software rasterizer; the owner may require a
   real-hardware pass first).
2. **Source licensing + hashes OUTSIDE runtime data** — the §2 manifest law;
   the street's sources and their licenses never enter the cooked artifacts.
3. **The street tests lighting, material response and motion on ACTUAL
   LOWER-TIER HARDWARE** — the owner's rig; the pod's lavapipe numbers are
   correctness evidence only and the earlier 256–1,536 MiB texture proposals
   and the 12 ms GPU / 10 ms CPU p99 targets are HYPOTHESES: measure before
   adopting (the one-shop's measured shape — five surfaces, 48 KB cooked, one
   pooled 64 KiB staging batch — is the calibration point the street scales
   from, NOT a budget).
4. **Prove streaming before scale**: drive away, reverse, teleport, return —
   correct collision + edits at each return — before extrapolating to a
   playable district (crowds, traffic, persistent history). The cook boundary
   is what makes streaming testable: the manifest's residency budget and the
   per-asset digests are the eviction/reload contract.
5. **DEFERRED (the charter's explicit list)**: asset purchases, new codecs,
   new dependencies, hardware commitments, final budgets — every one an owner
   decision on its own evidence.

## 9. Remaining owner decisions (this design creates none silently)

- The sampler-policy shape (§4 — **[E3 truth-up, 2026-12-19] B ruled the
  implementation DIRECTION, the default promotion a separate sign-off;
  option (a) never implemented**).
- The cooked-artifact FORMAT (the packed blob's layout beyond the digest —
  any format change returns to the owner BEFORE implementation, the #293 G
  law).
- Whether the migration ladder's steps dispatch (each its own lane, RED
  first).
- The street charter's authorization (§8).

## 10. The experimental implementation status (COOK, 2026-12-18 —
the Pod-brief item 4 slice; see DECISIONS `COOK-EXPERIMENT`)

The owner's "Graphics — B" authorization landed the first executable
slice of this design, EXPERIMENTAL and in-tree (nothing below is a
default change or a public contract):

- **The cook + load path** (the ladder's steps 1–2):
  `engine_renderer::cook` — the offline cook IS the runtime's own
  pure functions relocated (the central invariant pinned
  byte-for-byte through a real file, and by the device battery's
  loaded-vs-re-authored byte-equal captures); `TextureAsset`'s
  OPTIONAL pre-cooked chain (`None` = the generate-at-attach
  grandfather, byte-identical — every existing attach unchanged);
  the bounded fail-closed loader (the #293 law's shape:
  metadata-first ceiling, capped read, every structural contract
  typed, the digest + manifest identity checks). **The proposed
  on-disk layout (the module doc's full `PRCOOK02` specification —
  HARDENED to v2 by the E2 lane, 2026-12-18: the digest bound to
  the canonical metadata + level table + payload, one checked size
  calculation before costly work at every entry point, the same
  64 MiB ceiling on the writer AND both readers, noncanonical
  reserved bytes / duplicate manifest rows / incorrect source
  declarations refused; the seven defect controls pinned as
  permanent tests; the v1→v2 migration policy = re-cook from
  source, nothing ever persisted — see DECISIONS
  `E2-COOK-HARDENING`) is RETURNED FOR OWNER APPROVAL — nothing
  persisted as project data, no public contract until ratified**
  (§9's second decision, now concretely before the owner).
- **The per-material combined-sampler prototype** (§4's option-(b)
  shape): `Renderer::attach_program_experimental` with
  `ExperimentalScenePolicy::PerMaterialSamplers` — each material's
  set carrying its OWN texture's policy sampler, selected once at
  attachment from the material's texture index, every pass family
  (main/shadowed/reflection/skinned) following the same table; the
  landed design byte-identical under `ImmutableFirstAsset`
  (witnessed). The comparison vs the LANDED first-asset
  default (the actual comparator — option (a) was never implemented;
  descriptor counts identical, memory identical, timing within noise on
  the software rasterizer; the E3 truth-up: the WRITES and their payload
  are measured identical too — the sole structural delta is the
  binding-0 sampler field's VALUE, the non-immutable binding's per-draw
  resolution) + the residual it surfaced — **the sibling families'
  shared nearest sampler strands every chain under the LANDED
  design regardless of storage order** (§1's boundary, one level
  deeper than the first-asset law) — are the owner's evidence for
  the §4 ruling.
- The old failure reproduction (§5's order-B strand law) is
  PRESERVED whole and green; the legacy corner + orientation
  captures green at the cook tree; the cross-platform sRGB
  rounding-boundary byte pins now ride the CI's every-platform
  batteries (the color_contract byte-pin class).

**Post-#332 status:** the ordinary attach path now selects `PerMaterialSamplers`; `attach_program_experimental` remains available for explicit policy comparisons. PRCOOK02 and the tagged envelope remain experimental pending the owner gates named above.
