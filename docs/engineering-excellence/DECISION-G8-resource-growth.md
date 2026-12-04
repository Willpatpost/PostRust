# D-G8 — Resource growth, upload chunking, and scene retirement (review-audit R10 + G4's F-3, lane G8)

Date: 2026-11-29 · Lane: `ee/review-g8` @ base `726a573` · Status: **OWNER-RATIFIED
2026-11-30** — all six sub-decisions accepted on the owner's rig-session review:
D-G8-1 the 16 MiB chunk budget with the engagement rule (chunking ONLY past the 64 MiB
pool cap; everything under keeps the single-batch path byte-identically) — ratified
WITH THE REVISIT CLAUSE STANDING (rig p99/worst-frame evidence, never silently);
D-G8-2 the one-retiring-generation pressure policy (the targeted classified drain,
typed stuck-fence/pressure refusals, never `device_wait_idle`); D-G8-3 the pose tier's
shared-window drain — RATIFIED AS A NAMED DEFERRAL (full pose versioning needs
versioned descriptor sets, the parked IDEA-BOARD §3.6 follow-up; the audit's
device-wide-idle complaint is fixed regardless); D-G8-4 the scene-swap family
boundary — ratified WITH THE REVISIT CLAUSE STANDING (the dynamic-count rebuild
removes blockers one family at a time); D-G8-5 the census consolidation (final
capacity identical, the rig literal already re-pinned 2→1 in tree); D-G8-6 the
whole-row tiling grain (block-row-ready). The R10 acceptance battery (IDEA-BOARD
row 9) remains an open owner-rig device leg — the ratification closes the design
choice, not the device evidence. The overrule clause stays available: the named
baseline movements become the override's responsibility.

The rendering audit (`audits/project-review-rendering.md` §R10) demands growth planning,
versioned backings with retirement-after-last-fence, an explicit old+new memory bound,
bounded upload chunks with aggregated tickets, row-boundary tiling for oversized
textures, and the retained retry/quarantine guarantees — plus G4's flagged F-3 (the
`SceneLedger` retirement wired into `Renderer::attach_scene`). Several of those leave
genuine parameter and policy choices to the implementer. This document is those
choices. The executable contract lives in `engine_renderer::resource_growth` (the pure
model) and its device wiring at the audit's named sites; the witnesses are
`crates/engine-renderer/tests/resource_growth_witness.rs` plus the model's in-crate
battery.

## D-G8-1 — The chunk budget and when chunking engages

**Decision.** `STAGING_CHUNK_BUDGET_BYTES = 16 MiB` (a quarter of the pool's 64 MiB
cap). The chunked arm engages ONLY when the attach's JOINT staging demand (mesh + every
single-level albedo, alignment-rounded — the pure `attach_staging_total`) exceeds the
pool cap: every demand at or under the cap keeps today's single-batch path, its staged
byte layout and recorded copies unchanged (byte-identical device contents; the capture
and digest pins hold). A chunk is one batch, flushed and waited INLINE — the region
recycles between chunks, so the backing settles at the chunk budget's power of two and
never at the joint demand.

**Rationale.** The audit's scenario is precisely "several individually admissible
resources jointly exceed the configured staging footprint" — the >cap refusal. Demands
under the cap already succeed in one batch; re-chunking them would change census
counters (`upload_submits`) for zero benefit. The inline-per-chunk wait is required by
the pool's own readiness discipline: a DEFERRED chunk keeps its region bound, so
sequential deferred chunks would grow the backing toward the joint demand and hit the
same cap.

**Revisitable.** With rig evidence (p99/worst-frame on a >64 MiB stream), never
silently. An owner may prefer a smaller budget (more, smaller chunks — smoother waits,
more submits) or a two-chunks-in-flight overlap once the pool learns partial retirement.

## D-G8-2 — The pressure policy (the old+new bound)

**Decision.** At most ONE retiring generation per versioned arena (region, instance)
and ONE retiring scene generation per renderer, at any time. A growth that would
install beside an unadopted retirement does NOT stall and does NOT grow memory
silently: it drains EXACTLY the pending retirement's unadopted slots' fences (the
targeted, bounded, classified wait through the shared growth window — never
`device_wait_idle`), reaps, and installs. A fence that never signals surfaces as the
typed stuck-fence refusal (the existing vocabulary); the structurally-unreachable
post-drain residue refuses typed with the byte numbers (`PressureRefused`'s device
form). The scene replacement's bound is the ledger's own: `resident_generations() ≤ 2`
(the swap holds old + new), enforced structurally by the swap's hold-out shape.

**Rationale.** The audit's "bound old-plus-new memory and handle pressure explicitly
(refusal/quarantine vocabulary, never a silent stall)". With `FRAMES_IN_FLIGHT = 2`, one
retiring generation is the maximum a healthy frame loop can leave unadopted for one
frame; a second would mean a stuck slot, which the typed refusal names honestly.

## D-G8-3 — The pose tier keeps a (shared, targeted) drain; region/instance go versioned

**Decision.** The region and instance arenas' growth is fully versioned (zero frame-path
drains in the steady ramp; per-slot adoption at the Phase-3 fence wait). The pose tier's
growth still drains before its binding-5 set rewrite — but through the shared window
over the FRAME SLOTS' fences (every pending submission that binds the retained sets is
a frame-slot submission; the staging pool's batches and the captures bind no scene
sets), not the device-wide `device_wait_idle`. When pose grows together with either
versioned arena in the same frame, the pressure arms share the window's already-drained
slots.

**Rationale.** Versioning the pose tier requires versioned DESCRIPTOR SETS (the audit's
own "version backing buffers AND THEIR DESCRIPTOR SETS") — new pools/sets per pose
generation, the shadowed family's binding-5 sets included. That is a verified-change
budget beyond this lane (the rig ink gates pin the current set topology); the pure
model (`VersionedBackings`) already carries the full contract, and the pose tier is its
named consumer for the follow-up. The shared window still removes the device-wide idle
from the pose growth — the audit's actual complaint.

## D-G8-4 — The scene-swap family boundary (F-3's honest edge, the F-2 tie)

**Decision.** A second `attach_scene` on a renderer whose scene is live is a
REPLACEMENT through the landed `SceneLedger` (begin → publish → retire-on-last-fence →
reap) WHEN no scene-binding pass family exists (shadow depth, skinned retained, main
skinned, shadowed-populated, wet reflection, post — the families that bind the live
scene's buffers or the corner group's layouts). If any exists, the attach keeps a typed
refusal naming the blockers: those families need the dynamic-count rebuild against the
new scene (the CA-14 design record's migration plan step 1 — the flagged
generalization, `docs/engineering-excellence/designs/CA-14-scene-contract.md`). The
swappable shape (attach-only renderer, no scene-backed frame drew)
covers the CI/test composition and the author-then-replace flow.

**Rationale.** G4 landed the ledger as the data contract with the retirement wiring
flagged (F-3); the wiring is honest only where the release is provable. The
retirement's fence proof is per-slot (the frame stamps name the referencing slots; the
wait is the growth window's classified drain — no device-wide idle). Retained
population snapshots stay SAFE across a swap: the snapshot submission validates its
material indices against the LIVE table every frame (the typed per-frame refusal, not a
memory hazard).

**Revisitable.** The family list is exactly `PipelineState::scene_binding_families_live`;
the dynamic-count rebuild removes blockers one family at a time.

## D-G8-5 — The reserve's census movement (a named baseline change)

**Decision.** The monolithic attach batch reserves its backing ONCE from the scene
counts (the pure `attach_staging_total`) instead of growing per staged item. The staged
byte layout, the recorded copies, and the device-local contents are UNCHANGED; the
observable movement is the census's `staging_pool_growth_events`: a fresh-pool attach
that took two or three growth events now takes ONE (the same final power-of-two
capacity — the model's `reserve_capacity_for_attach` oracle proves the equality).

**Rationale.** The audit's "reserve from scene counts where possible". The final backing
capacity is IDENTICAL; only the event count consolidates. The rig census batteries that
assert `staging_pool_growth_events` after an attach must move by exactly this
delta (−1 or −2 per fresh-pool attach; unchanged on a pre-grown pool) — listed in the
lane report's owner-rig section for the re-pin.

## D-G8-6 — Tiling granularity

**Decision.** A texture larger than the chunk budget tiles on WHOLE-ROW boundaries
(`plan_tiled_copies`; the grain is the row's bytes — width × texel, which is the
block-row bytes for a future block-compressed format via the same parameter). The
image stays in `TRANSFER_DST_OPTIMAL` across the intermediate chunks (the first chunk's
pre-barrier transitions `UNDEFINED→TRANSFER_DST`, the last's post-barrier
`TRANSFER_DST→SHADER_READ_ONLY`); each chunk's inline fence wait orders its tiles after
the previous chunk's copies. The tiled-vs-linear differential (the model's oracle)
proves the reassembly byte-equal.

**Rationale.** Row granularity is the minimum the spec's tightly packed
`cmd_copy_buffer_to_image` requires (a partial row cannot split); the audit's
"row/block boundaries" is exactly this parameterized grain.
