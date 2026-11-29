> **FROZEN RECORD (2026-11-29):** this document belongs to the completed pre-handover
> program (closed at the owner's clean-slate handover, 2026-11-28/29). All findings are
> dispositioned in `FINDINGS.md`. The governing campaign mandate is now the
> project-review audit (`audits/project-review.md`) with its live register
> (`REVIEW-REGISTER.md`). Preserved verbatim as program evidence.

# Independent engineering audit of PostRust

**Audited implementation** `95408c97657d86e6ed286f749f85041b52fb1f9e`, tree `208a3a968e9815d46a6575f689c43bbb225356ab`. This includes the B08 change on integration base `8d4c3a3570f0824fad7bda103499aa7bfa748a3e`. Source citations refer to that immutable revision. Review branch `codex/full-engine-audit`. The original program baseline is `5b93167`.

## Checkpoint status

First source traces cover input reuse, scheduler accounting, canonical NPC decoding, confirmation retention, scene attachment and CI count enforcement. The five crates, shader/build surface, consumers, tests, experiments, workflow, documentation and prior finding register are in scope. Later checkpoints record results by subsystem. Production changes after B08 belong to the relevant implementation lanes.

## Reading the evidence

Paths in the subsystem records are relative to the repository root unless a crate prefix is stated. A source finding identifies a reachable path, a consequence, a proposed correction and an acceptance test. A design obligation calls for measurement or an owner decision. Passing an ordinary success-path test establishes only the behavior it exercises.

## Findings verified in the first pass

| ID | Severity | Source and observed consequence | Proposed fix and discriminating test |
|---|---|---|---|
| F01 | High, renderer lifecycle (Q10) | `crates/engine-renderer/src/renderer.rs:485–489,730–747` installs context resources before pipeline preparation and publishes the scene handle afterward. `vulkan/context.rs:539–547` refuses a second attach once resources exist. `vulkan/pipelines.rs:1435–1442` also treats the first lit pipeline as evidence that the group is ready. A pipeline error can leave a renderer reporting no scene while a retry is refused. | Stage the resources and all dependent pipelines in rollback guards. Publish both and the handle together. Inject a failure after each allocation/creation on an initialized renderer, compare live handles and old scene state, retry the same description, submit and validate the frame. |
| F02 | High, admission (Q07) | `crates/engine-core/src/world_config.rs:44–51` bounds identity width. `npc_world_save.rs:494–526,564–567,636–638` admits each region against the declared world total, reserves a vector before reading the records and checks the cumulative equality after decoding all regions. Several columns allocate against the same count. Valid wire ranges and affordable decoder work are different contracts. | Supply caller-configurable memory/record limits, check the remaining identity budget and minimum remaining bytes before reservation, use checked arithmetic and fallible reserve. Exercise small configured limits with a counting allocator, include aggregate-over-budget and truncated inputs, and round-trip existing v1/v2 bytes. Preserve scoped/global identity policy as a separate owner decision. |
| F03 | High, scheduler work (Q03/B01) | `crates/engine-core/src/spine.rs:2498–2519,2538–2543,2663–2669` charges a parent only after iterating all its waiters. A blocked move charges one even when it registers multiple dependency edges. In both cases the phase can perform more bookkeeping than suggested by the counter. | Count dependency registrations, visited waiters and releases separately. Decide the atomic release/order contract before introducing a resumable cursor. Compare existing execution histories and canonical saves under high fan-in, partial release, BOTH lanes and save/restore at each phase boundary. Publish worst per-tick work and backlog slope. |
| F04 | High, CI evidence | `.github/workflows/engine-ci.yml:747–755` requires 33 main result lines. The integration commit `8d4c3a3` itself records 34. At lines 1712–1713 the heavy job sets 549/548, while line 2095 puts the newer Linux assignment inside a comment. Line 2096 updates only the non-Linux value. | Give each shard one executable platform-specific assignment, keep count and line checks independent, and reconcile from exact per-platform log parses. Exercise the actual workflow shell on Linux and Windows. Preserve the exact comparisons and explain every count delta. |
