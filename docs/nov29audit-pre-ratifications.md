# nov29audit P2 pre-ratifications (delegated)

**Provenance:** written by the epoch-1 relay session at the owner's explicit permission
("i give you my permission to do 1 and 4", 2026-11-30 evening sign-off — item 4 was the
P2 pre-ratification pass). **Every item here is OVERRIDABLE by the owner at morning
review** — these are delegated directions, not owner verdicts; the overnight seat
proceeds on them tonight and the morning report lists them for confirmation. The audit
text itself (`docs/nov29audit.md`) remains the authority for finding detail; this file
only records the dispatch direction per finding.

**Standing rule for the seat:** each fix lands under the full standard protocol (red
witness first, AGENTS.md law, measured pins, verify-before-merge, 20/20 green) — a
pre-ratification authorizes the DIRECTION, never a shortcut around the gates.

## Per-finding directions

| Finding | Direction (pre-ratified, overridable) |
|---|---|
| **PERSIST-01** (rotation region panic) | PROCEED — the typed-refusal option (`SaveError::Integrity`/typed rotation error, fail-closed per house law), AND add the `region < REGION_COUNT` gate to `ConsequenceEnvelope::validate` (fixes the class once; feeds SLICE-01's region arm). |
| **PERSIST-02** (restage re-reads per identity) | PROCEED **NARROWLY ONLY**: the revision-grouping fix mirroring the already-landed recovery path, equivalence pinned by `residency_cold_differential`. **The broader restage-I/O redesign stays PARKED per P5 §4's ratified-as-parked boundaries** — this pre-ratification covers the audit's narrow scope and nothing beyond it. |
| **SLICE-01** (recovery npc panic) | PROCEED — mirror the plan transaction's own bound check exactly: typed `InstallIncompatible { detail: "recovery/envelope-npc-bound" }`, hand-crafted-envelope regression test. |
| **CORE-01** (overflowing trace endpoint) | PROCEED — the **saturation option** (each axis toward its sign's `f32::MAX`, correct tiny-`t`, near-infinite-ray semantics preserved), plus the non-finite-`d` guard in `segment_aabb_t`/`segment_box_hit` for the player twin. Rationale: saturation preserves the geometric contract where `Miss::Clear` would discard legitimate excludable geometry. |
| **CORE-02** (sample_pose NaN) | PROCEED — mirror `sample_into`: clamp alpha to [0,1], route non-finite/non-positive denominators to `zero_pose()`. Valid clips bit-unaffected; digest pins hold (verify). |
| **RENDER-01** (retain skips pose predicate) | PROCEED — the shared pure predicate factored across all three sites (the crate's one-implementation discipline), the borrowed path's typed refusal text. |
| **RENDER-02** (texel size vs role format) | PROCEED — both halves: `bytes_per_texel == texel_bytes(plan.format)` at `admit`, AND `generate_mip_chain` returns `Result` (no assert-panics on the public attach path). |
| **DOCS-01** (rust-cache phantom `engine/` workspace) | PROCEED — delete the `workspaces:` input in both jobs, CONFIRMING FIRST from a recent run log (expect `engine -> target` and a lockfile-hash-free key on macos-arm64/heavy-shard). This should also measurably drop the heavy-step wall-clock band — record before/after from the next green runs. |
| **DOCS-04** (new test binaries silently skip) | PROCEED — the selftest tree-side enumeration per the E4 precedent (every tree target in exactly one group, and vice versa; negative-tested both ways) + correct the "run automatically" comment. |
| **DOCS-03** (stale CI-pin snapshot) | PROCEED — refresh to the three per-crate main pins (sum 1937/2/48), three heavy-group pins (sum 860/68/91), renderer-release 371/0/9, naming the five jobs. |
| **DOCS-02** (README shows non-CI commands) | PROCEED — update to the three per-crate shard commands; note CI splits engine-slice into three `--test` groups (macOS whole). |
| **SHELL-01** (soak flags accept flag-shaped values) | PROCEED — this needs no delegation at all: E11 is OWNER-RATIFIED (D-1, strictness unified everywhere); this is a gap in a ratified contract. The shared `value_after` helper in both parsers + the two witness argvs. |

## Boundaries restated

- P5 §4's parked boundaries remain parked in full except the narrow PERSIST-02 scope
  above.
- P3/P4 findings: work them AFTER the P2s per the audit's own implementation order,
  same protocol; anything with a genuine design choice and no recorded direction gets
  a decision doc with an OWNER-RATIFICATION marker — never a silent choice, never a
  block.
- The morning report lists every pre-ratification exercised tonight for the owner's
  confirmation-or-overrule.
