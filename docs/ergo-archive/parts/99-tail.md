
---

# Part 4 — Synthesis (compiler's analysis; not verbatim Ergo material)

Written by the GLM session that built this archive. Claims below were verified against the transcripts in Parts 1–3 and against `docs/dec2audit.md` in the repository (grep-anchored where cited).

## 4.1 What `dec2audit.md` kept, and what it dropped

**Kept (grep-verified in the delivered document):** the count-gate negative-control defect (§5 finding 5 + AUD-CI-01); the stale selftest diagnostics (compressed to one line citing old pins 887/860); the `consequence-batch/1` drift (AUD-DOC-02); the `scene_contract_design.rs` relocation (with checklist items); the scratch-key entropy overclaim; the backup/roadmap stale-gate drift; the 109/109 closure qualification caveat; the W1–W12 portfolio (§8.5); cleanup phases C0–C5; editor stages D0–D3; roadmap R0–R6; seven owner decisions (§12).

**Dropped or compressed below recoverable resolution — recover each from the section cited:**

1. **07's entire W1–W11 workload portfolio** (spine-population-activity, entity-lod-scale, sustained-demand-recovery, behavior-witness-activation, locomotion-batch, persistence-lifecycle, instrumentation-overhead, render-cpu-derived-path, gpu-encounter-paired, allocation-residency-census, maximal-composition-soak). The delivered document adopted 10's W1–W12 silently; nothing records that two independent designs collided (see 4.3). → Part 3, subagent 07, §5.
2. **07's historical evidence tables**: the `263532f` persistence distributions (snapshot publication median 14.46 ms / p99 19.80 ms — exceeding the 16.667 ms 60 Hz reference; compaction 1.16 ms at 150 ticks; ~230,747 B per snapshot growth), the `ae6c6bf` rig-session numbers (frontier capture flat at 2.7–2.9 ms median; E8 preparation 0.0745→0.0257 ms; 1,920,000 bytes identical in the resident-static A/B), and the `318b7a9`→`d4c9806` maximal-composition run (16,157 presented frames, zero validation errors, worst audio callback 184.9 µs). Only the boundary statement ("older trees, including `263532f` and `df508da`, not this HEAD") survived. → Part 3, subagent 07, §8.
3. **07's proposed budgets** (§7.2–7.8: correctness gate, 60 Hz interactive frame budget, 5% screening threshold, simulation/backlog budget, allocation/residency budget, persistence budget, audio/instrumentation budget) — reduced to `[P]` proposal markers without the numbers. → Part 3, subagent 07, §7.
4. **06's G1–G6 per-class verification gates** — the exact cargo command sets per cleanup class (G1 dead-code removal through G6 module splits), replaced by the coarser §6.8 acceptance matrix. → Part 3, subagent 06, §4.
5. **09's qualification nuances**: `pp_b1_backup`'s 17 tests are "source-verified with recorded test success, not independently execution-verified"; the audio-NaN finding is "a real contained behavior/documentation mismatch, not merely stale prose"; M5 distribution remains gated on four named conditions; `undocumented_unsafe_blocks` totals from line-oriented scans "are not syntax-aware executable-block counts". → Part 3, subagent 09, §1–§6.
6. **10's missing-surfaces list and manifest protocol**: editor cold start, editor interactive latency, standalone audio timing benchmark, unified baseline runner/manifest — plus the full manifest schema and the "10 independent measured CPU processes per workload and 5 independent GPU runs" trial discipline. → Part 3, subagent 10, §1.6 and §3.
7. **The crate-dive depth of 01–05** (947 lines of final reports) — compressed into the delivered document's §3 architecture summary. → Part 2 in full.

Also note a **counting-method variance** the delivered document inherits silently: the main chat's own 04:09 report and subagent 08 used nonblank-line counts (spine.rs 16,015; crossing.rs 7,176), while subagents 05/06 and the delivered document use physical lines including blanks (spine.rs 16,539; crossing.rs 7,336). Same HEAD (`5c9d9d9`), different census. Neither is wrong; comparisons must pick one and say which.

## 4.2 Corroboration matrix — three independent audits, one tree

| Finding | GLM audit (`docs/GLMDec2Audit.md`) | Ergo wave | Verdict |
|---|---|---|---|
| Five doc-precision defects: audio_synth 4 ms→~10 ms; audio NaN contract; scene-retirement prose; deleted `corner_content.rs` pointer; scratch-key entropy overclaim | found, lead-verified | 09 independently verified all five; sharpened the NaN item to a contained behavior mismatch with propagation paths (`pan_gains`, `attenuation`, `pan_from_listener`); added the boundary note that scene replacement is still refused while resource families bind the live scene | confirmed twice, independently |
| `consequence-batch/1` prose drift | found (anchors `pipeline.rs:2311,2377,2517,2863`) | main chat's own 04:09 report §4.4 (`pipeline.rs:17`) and 09 §2 (anchors `:17, :30, :1613, :2614, :2885`) | found three times with **partially disjoint anchor sets** — the cleanup lane should sweep the union |
| Count-gate selftest negative control vacuous (checks doctored sum against frozen `931` while the live aggregate is `1008`) | found (P1), plus the sed-indentation failure mode (doctoring can silently no-op) and the 931→947→1008 re-pin history | 08 CI-01 found it independently, plus CI-02's stale diagnostics (Darwin 919 vs message 887; Windows 868 vs 860; comment 1937 vs variables 2033) | **doubly confirmed — the highest-confidence cleanup item**; both converge on the same durable fix: derive the control from the live aggregate |
| Renderer SAFETY-lint gap | found | 09 confirmed with the precise mechanism: `engine-renderer/Cargo.toml` has no `[lints]` table, so the workspace `undocumented_unsafe_blocks` config is never inherited, and `-D warnings` cannot enable an allow-by-default lint | confirmed, mechanism sharpened |
| No current-HEAD performance baseline; historical evidence not transferable to HEAD | found (risk register) | 07 (executive finding 1) and 10 (§2: tree mismatch, raw artifacts absent, IA-12's withdrawal of the 5k/20k entity-scale rows) | all three audits agree |
| Editor data model is the next architectural boundary | found (forward plan) | main chat 04:09 P1 → D0–D3 stages in the delivered document | agreed; two stage-numberings exist (D0–D3 vs the GLM plan's phases) |
| Large-module splits needed, by change reason not line count | found (cleanup-2: `audio.rs` 2,448 ln and `crossing.rs` 7,336 ln first) | 06 K07 and 08 §8 (`hub.rs` named the "strong application-orchestration candidate"; spine.rs explicitly highest-inspection-priority but not-first) | agreed on principle; first-split order differs (see 4.4) |

No verified finding is contradicted by any of the three audits. The differences are emphasis, anchors, and ordering — not fact.

## 4.3 The W-portfolio collision (silent supersession)

07 (optimizer, finished 15:39) designed W1–W11 around existing routes and GPU-tail closure. 10 (optimizer, finished 17:56) designed W1–W12 around missing harnesses and the Phase-1e 10k-active denominator. They never saw each other's output. The delivered document adopted 10's numbering without recording that 07's existed — the clearest single example of the information loss this archive repairs.

Union needed before any W-lane work:

- **Only in 07's portfolio:** entity-lod-scale, behavior-witness-activation, locomotion-batch, instrumentation-overhead (disabled/enabled A/B with fingerprint equality), gpu-encounter-paired (paired real-GPU A/B), render-cpu-derived-path.
- **Only in 10's portfolio:** spatial-scaling, history-retention-boundedness, audio-callback-input, editor-cold-interactive, and the 10k-active framing of the spine denominator (W2).
- **Roughly overlapping:** spine population/activity (07-W1 ≈ 10-W1/W2), sustained demand/recovery (07-W3 ≈ 10-W3), persistence lifecycle (07-W6 ≈ 10-W5), allocation census (07-W10 ≈ 10-W8), maximal composition (07-W11 ≈ 10-W6/W12).

Both agree on the ordering law: measurement first; no optimization claim without a current-HEAD denominator and equivalence gates; already-landed optimizations (spine bulk partition, witness index, combat broad phase, resident static geometry, scratch reuse) must not be re-attempted without a fresh profile.

## 4.4 What still needs an owner ruling (reconciliation pointers)

1. **Merge the decision registers.** The delivered document's §12 (seven decisions) and `GLMForwardPlanDec2.md` §11 (D-1..D-10) overlap but do not coincide. The durable fix is one ratified register.
2. **First-split order.** GLM plan: `audio.rs` (2,448 ln; interacts with the unresolved NEW-SHELL-3 two-audio-surface consolidation) and `crossing.rs` (7,336 ln) first. Ergo C4/08 §8: `hub.rs` (4,693 ln physical) named the strong candidate. The evidence supports either; the owner picks the sequence.
3. **The W-union** (4.3), and whether W2's 10k-active denominator lands before or after the editor D-stages.
4. **07's budget numbers** (dropped per 4.1 item 3) deserve explicit ratify-or-reject, since they would become acceptance gates.

## 4.5 Recommended next actions (compiler's view)

1. **cleanup-1 item #1 remains the selftest negative-control fix** — now doubly confirmed (GLM P1 = 08 CI-01) and extended with 08's CI-02 diagnostics repair in the same lane.
2. Ratify the merged decision register and the W-union; then 10's first execution slice (§6) is the correct first landing: measurement-only, optimization-free, marking unavailable routes rather than manufacturing values.
3. Keep `docs/dec2audit.md` as the repo-facing compression and this archive as its full-fidelity source of record. When cleanup lanes cite a finding, cite the subagent report here or the repo doc — not memory.

## 4.6 Fidelity limits of this archive

- Point-in-time snapshot (2026-12-03 13:52). The main chat has been idle since 20:47 on 12-02; if it resumes, re-run `tools/extract_ergo.py` to capture newer output.
- Reasoning traces and tool payloads are in `raw/`, not re-embedded here.
- The two afternoon optimizers (07, 10) designed their portfolios independently; neither is a reviewed consensus.
- Nothing in this archive was executed: every report is read-only source inspection at `5c9d9d9`. Test pins quoted are declared workflow expectations, not reproduced results (09 §4).
