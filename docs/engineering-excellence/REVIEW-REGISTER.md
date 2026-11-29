# Project-review campaign register

Compact per-finding rows per the [implementation plan](PROJECT-REVIEW-IMPLEMENTATION-PLAN.md).
Audit base `a21f625` (the four `audits/project-review-*` reports); campaign base `62e4f69`
(docs-only between audit base and campaign base — every audit line reference valid at base).
First dispatch 2026-11-29: **P1, S1, G2** per the plan.

Statuses: OPEN → RUNNING → LANDED (awaiting review) → VERIFIED-CLOSED, or PARKED.
Orchestrator: the ODU integration session (glm-5.3-w4a8, main checkout `~/PostRust`).

## Baseline (day one, this host)

- Platform: Linux x64 (ODU cloud workspace), Rust 1.99.1 per `rust-toolchain.toml`, `--locked --offline`.
- Main shard (`cargo test --workspace --exclude engine-slice --features engine-persist/composite-test-fixture`):
  pins 1709 passed / 2 ignored / 38 result lines (Linux). Local baseline run at `62e4f69`:
  **MEASURED 1709 passed / 2 ignored / 38 result lines, exit 0, zero failures** (raw log
  `/tmp/opencode/tests-main-baseline-62e4f69.log`; matches the CI pins — the starting tree is
  count-gate clean on this host).
- Heavy shard and persist battery: confirmed by the exact-head CI run on the integration
  branch (heavy 720 / 66 ignored / 72 result lines; persist exclusion 132 local-only).
- GPU/validation layers: none on this host (software-Vulkan presence unverified). Device
  bars (G1/G2 capture/retry) are rig-pending and land as FIXED-AWAITING-RIG per the
  established pattern.

## Per-finding rows

| Finding | Package | Owner / worktree | Status | Evidence / next unverified check |
|---|---|---|---|---|
| PERSIST-01 | P1 | lane-review-p1, `ee/review-p1` | LANDED (VERIFIED + AUDIT-1 ACCEPT) | Lane `ef238bf` → merged `0e816b1`; teeth-checked by orchestrator; heavy pin 725/66/75 measured; AUDIT-1: conformance + acceptance + pins MATCH (report in campaign logs); remaining: owner's Windows MediumSource re-run + exact-head CI |
| PERSIST-02 | P3 | lane-review-p3, `ee/review-p3` | LANDED (VERIFIED + AUDIT-3 ACCEPT) | Lane `d4d02b5`/`73b795b`/`bf53c7e` → merged `8906331`; teeth-checked (scanner dispatch neutralized → the audit's Incoherent domain-tag refusal red; both isolated-provenance gates neutralized → the foreign-provenance panic red); pp_b1_backup 15/15, pp_b3_rotation unregressed, lib 179/179; heavy pin 752/66/76 MEASURED; report `reports/review-p3-bf53c7e.md`; Windows public-API re-run = owner-rig; AUDIT-3: all four prescription halves, gates 15/15 + 12/12, pins recomputed MATCH (`reports/audit-3.md`) |
| PERSIST-03 | P4 | unassigned | OPEN | Derived residency arithmetic; next: publication workload baseline |
| PERSIST-04 | P2 | lane-review-p2, `ee/review-p2` | LANDED (VERIFIED) | Lane `d972b79` → merged `a7657e5`; teeth-checked (provenance gate neutralized → 2 wrong-campaign tests red); absent target leaves FS byte-identical; report `reports/review-p2-520bf05.md`; AUDIT-3 spot ACCEPT (04/06/07: wrong-campaign witness shape exact, migrate battery 26/26) |
| PERSIST-05 | P5 | unassigned | OPEN | T13/T14 revert `74328f0` convergence blocker; next: reproduce death-retry vs clean-twin divergence first |
| PERSIST-06 | P2 | lane-review-p2, `ee/review-p2` | LANDED (VERIFIED) | Lane `654fc7b` → merged `a7657e5`; teeth-checked (bound removed → +44928 KiB red, restored → +3840 KiB green); CompactedSource typed refusal before target creation; main 1726/2/39 + persist exclusion 146 MEASURED |
| PERSIST-07 | P2 | lane-review-p2, `ee/review-p2` | LANDED (VERIFIED) | Lane `520bf05` → merged `a7657e5`; teeth-checked (rename-publication → the no-overwrite test red); staged+synced MIGRATED.tmp, atomic hard-link publication, classified durability; Windows owner-rig arm named |
| SIM-01 | S1 | lane-review-s1, `ee/review-s1` | LANDED (VERIFIED + AUDIT-3 ACCEPT) | Lane `440f196` (rebased onto 665d6c7) → merged `441136d`; teeth-checked (u32 narrowing restored → 2³² battery+unit red; settle_one no-op → double-charge red); selftests byte-identical to base; heavy pin 748/66/76 MEASURED; report `reports/review-s1-440f196.md`; X2 deferrals flagged; AUDIT-3: gates re-run 179/179 + 6/6 + 10/10 + 11/11 + 8/8, selftests byte-identical, pins recomputed MATCH (`reports/audit-3.md`) |
| SIM-02 | S2 | lane-review-s2, `ee/review-s2` | LANDED (VERIFIED + AUDIT-2 ACCEPT) | Lane `64a200a` → merged `1e9df3f`; teeth-checked (raw conversion → 2 red); heavy pin 736/66/75 MEASURED; report `reports/s2-d5752c9.md`; AUDIT-2: prescription character-for-character, gates re-run 173/173 + 10/10 + 11/11, pins recomputed MATCH (`reports/audit-2.md`) |
| SIM-03 | S4 | lane-review-s4, `ee/review-s4` | LANDED (VERIFIED) | Lane `56d97a4`/`72f689a`/`369d42e` → merged `3ce83cb`; teeth-checked x3 (arm_history no-op → the bounded-live-world differential oracle RED; the corner's direct set_retention_policy disabled → the corner identical-gameplay witness RED; the compacted-arm port reverted to the full-history domain → the regions consequence oracle RED; all restored green, battery 9/9, hour test 86.4s); HistoryRequirement chosen at composition (default Full — every pinned short-run digest preserved, no-silent-default pinned), live_world(budget)=max(budget,4096) both SimDriver constructors, corner crowd 256/256, the exit summary ported to compact-aware domains BEFORE live compaction (Full arm byte-identical, compacted arm the versioned stage4-state-compacted/1 domain over existing fingerprints); the differential oracle proves control-compact fingerprint AND save-byte agreement + twin continuation; the literal 36,000-tick hour bound holds peak 8,192 records ≈ 256 KiB vs control ~5.5M ≈ 176 MiB; pin companion MEASURED: heavy 774/66/81 (+9 history_retention +1 slice lib, +1 result line, per-binary diff vs the G6-era log proves ONLY those moved; main structurally unchanged — engine-slice-only diff, excluded from the main command); report `reports/review-s4-369d42e.md`; owner-rig: offscreen render smoke, Windows count confirmation |
| SIM-04 | S5 | unassigned | OPEN | Source-derived O(N log N); next: canonical-plan baseline |
| SIM-05 | S2 | lane-review-s2, `ee/review-s2` | LANDED (VERIFIED + AUDIT-2 ACCEPT) | Additive config digests (npc-config/1, region-config/1, stage4-config/1); state domains + CI stage4 pins byte-identical; the dormant-pair discriminant proven; AUDIT-2: digest coverage verified field-for-field vs both save codecs (`reports/audit-2.md`) |
| SIM-06 | S2 | lane-review-s2, `ee/review-s2` | LANDED (VERIFIED + AUDIT-2 ACCEPT) | `RegionConfig::validated` boundary for construction+restore with typed region/axis errors; accepted-config corpus round-trips; AUDIT-2: NaN/±inf refused with offender named, wire format unchanged (`reports/audit-2.md`) |
| SIM-07 | S3 | lane-review-s3, `ee/review-s3` | LANDED (VERIFIED) | Lane `30bdc24`/`490492b` → merged `403390b`; teeth-checked (frame-boundary evaluation restored → the eight-tick witness red at the audit's exact defect; restored → green); the per-tick interleaved composition via advance_observed_with_world (world changes between batch steps, E-edge latch, focus-loss clear); heavy pin 758/66/78 MEASURED (+6/+2); report `reports/review-s3-490492b.md`; AUDIT-4 ACCEPT-WITH-NOTES — caught b662ad8's missed result-lines literal (76 vs measured 78), corrected in the follow-up pin commit (`reports/audit-4.md`) |
| SIM-08 | S6 | unassigned | OPEN | Measured 65→2,941 ns (0→1,024 oversized); next: authored distribution census |
| R1 | G1 | unassigned | OPEN | Source-traced; device test pending; next: validation-enabled device witness |
| R2 | G5 | unassigned | OPEN | Source-verified constraints; next: color swatches + transfer references |
| R3 | G1 | unassigned | OPEN | Spec-verified; next: capabilities-table + occlusion test |
| R4 | G4 | unassigned | OPEN | Source-confirmed; next: admitted-primitives design |
| R5 | G3 | lane-review-g3, `ee/review-g3` | LANDED (VERIFIED) | Lane `a9b66bd`/`7cd230f` → merged `937a571`; teeth-checked (draws[0] revert → the audit's exact index-out-of-bounds panic red; restored → green); first() + the material_count>=1 domain, u32::try_from narrowing, finite admission, power-of-two shininess + the exact binary-decomposition oracle (bit-identical on powers of two, digests pinned); renderer-release 256/3 MEASURED (+17); report `reports/review-g3-7cd230f.md`; AUDIT-5 ACCEPT-WITH-NOTES — the +17 also moves the MAIN shard (engine-renderer runs in both; 1751/1698 MEASURED and corrected per the audit's finding) |
| R6 | G2 | lane-review-g2, `ee/review-g2` | LANDED (VERIFIED + AUDIT-1 ACCEPT-WITH-NOTES) | Lane `5a385c7` → merged `7d88941`; teeth-checked by orchestrator; main 1712/2/38 + renderer-release 239/3 measured; AUDIT-1: conformance + acceptance + pins MATCH, notes immaterial (line-count drift in the report); remaining: owner-rig device witness + exact-head CI |
| R7 | G7 | unassigned | OPEN | Operation count (3.28 MB hashed/submission @ 4k+4k); next: adapter benchmark |
| R8 | G6 | lane-review-g6, `ee/review-g6` | LANDED (VERIFIED) | Lane `14354b2`/`3cbddb5` → merged `54ecce7`; teeth-checked x3 (compose guard neutralized → refusal witness red "did not panic"; totality guard neutralized → the zero-duration witness red at the audit's exact "joint 0 axis 0: NaN"; corner retention reverted → the crowd measurement red "no inverse-bind reconstruction across 240 crowd ticks", 243-vs-3); the owned/admitted asset module (typed admission refusals, retained computed-or-imported binds, import_sorted topological remap, the binary-search sampler over the shared pinned interpolation core, SkeletalArena, the process-retained humanoid rig); the compat composer refuses parent-after-child before any indexing, the compat sampler stays total; both corner loops borrow the retained rig (0 binds per batch, outputs byte-identical — FNV + digest pins incl. the 2694074108253436588 bridge); pin companion MEASURED: heavy 764/66/80 (+3/+1 skeletal_assets) + main 1768/2/40 (+17 animation lib) w/ per-binary shard-enumeration diffs; report `reports/review-g6-3cbddb5.md`; owner-rig: GPU skinned-vertex color/shadow comparison, variable-stride palette adoption (G4/G7), census_composition rig run |
| R9 | G3 | lane-review-g3, `ee/review-g3` | LANDED (VERIFIED) | try_cascade_for (validated light/bounds, f64 spans, flat-span padding, unrepresentable refusal); the submission preflight ahead of the population commit (teeth-checked: the legacy-form swap → the refusal witness red); legacy cascade_for kept as the documented wrapper; planar shadow-depth device bar = owner-rig; AUDIT-5 ACCEPT-WITH-NOTES (the same main-shard corrective note, `reports/audit-5.md`) |
| R10 | G8 | unassigned | OPEN | Source-traced sync/bound; next: staging-pressure baseline |
| R11 | G9 | unassigned | OPEN | Source census; next: indexed-geometry + cull comparison |
| E1 | X1 | lane-review-x1, `ee/review-x1` | LANDED (VERIFIED) | Lane `da6f327`/`0c675f8` → merged `3334b02`; teeth-checked (dead-link + phantom-crate sabotages → docs gate red with doc:line, restored → green); six-crate map + measured crate graph + ba46501 permalinks; PLAYER-INPUT.md recreated source-verified; docs gate wired into the matrix job + path filters repaired; no pin movement (no Rust changes); report `reports/review-x1-7610b27.md`; AUDIT-4 ACCEPT — the no-pin-movement claim verified airtight (per-binary log diffs prove zero main-shard movement) |
| E2 | X3 | lane-review-x3, `ee/review-x3` | LANDED (VERIFIED) | Lane `fc9310c`/`20fcef9` → merged `7e89def`; teeth-checked (snapshot reverted to edge-as-state → 3 window_state witnesses red; restored → green); the persistent window_minimized state in event order, edges preserved, 4 demo decisions + the encounter cue gate; main 1734/2/40 + heavy 761/66/79 MEASURED; report `reports/review-x3-3223121.md`; remaining edge-as-state readers flagged for follow-up; AUDIT-5 ACCEPT (literals all landed and correct, `reports/audit-5.md`) |
| E3 | X4 | unassigned | OPEN | Source-traced benchmark routing; next: which-series-move harness |
| E4 | X1 | lane-review-x1, `ee/review-x1` | LANDED (VERIFIED) | Lane `7610b27` → merged `3334b02`; the Apple job runs the SDL-free shell lib battery, metadata-discovers all four integration suites (audio included; empty-suite + executed==discovered teeth), and classifies every ignored test (rig-only / software-Vulkan / pod-only) with accounting equality the gate; discovery re-verified on-tree; no pins (classification, not a count gate); first real macOS run = CI candidate |
| E5 | X2 | unassigned | OPEN | Source-traced provenance defect; next: Cargo-env change tracking |
| E6 | X3 | lane-review-x3, `ee/review-x3` | LANDED (VERIFIED) | Lane `3223121`: the steal victim search skips looping voices (bed survives one-shot pressure; no-bed halves unchanged); teeth-checked (the looping-skip removed → the bed-pressure witness red, neighbors green); included in the X3 pin companions; AUDIT-5 ACCEPT (`reports/audit-5.md`) |
| E7 | S3 | lane-review-s3, `ee/review-s3` | LANDED (VERIFIED) | The session trace policy inherited over combat_demo's reset (interactive retention flat across rounds; scripted full-trace mode byte-identical); main pin 1727/2/39 MEASURED (+1 core lib); teeth-checked (the silent re-enable neutralized → the retention test red); report `reports/review-s3-490492b.md`; AUDIT-4 ACCEPT-WITH-NOTES (the same corrective note) |
| E8 | G9 | unassigned | OPEN | Source-traced per-frame rebuild; next: static-range cache comparison |
| E9 | S7 | unassigned | OPEN | Native probe (24 frames→7 positions); next: presentation interpolation design |
| E10 | X6 | unassigned | OPEN | Cargo-metadata confirmed unconditional deps; next: presentation feature |
| E11 | X5 | unassigned | OPEN | Observed (`--ticks invalid` → 600 ticks, exit 0); next: typed command enum |
| E12 | X4 | unassigned | OPEN | Derived byte counts (9.6 KB/tick shifts); next: ring + cached ranks |

## Coordination notes

- `persist_demo.rs` is shared between S1 (clock accounting) and X2 (evidence schema, E5) — S1 makes the minimal SIM-01 correction and flags the file for X2.
- `sim.rs`/`region.rs` shared between S1/S2 and X4 (statistics) — X4 adjusts only after S1/S2 release.
- The stale pre-handover `lane-t19-animation` RUNNING row in `AGENTS.md` is an open owner
  question (integrate the lane's work or retire it under the clean-slate plan); no action
  taken by the orchestrator without direction.
