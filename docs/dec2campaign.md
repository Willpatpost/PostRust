# dec2 campaign log — December 2026 register execution

Resume-from-disk artifact for the dec2 execution session (owner brief
`OWNER-BRIEF-2026-12-03-DEC2-EXECUTION.md`, filed at
`~/postrust-logs/review-campaign/`). The lead session reviews and merges every PR;
the owner is veto-holder; this session never merges. Register of record:
`docs/dec2consolidated.md` (on `origin/docs/dec2audit` @ `85e7f24` until PR #142
lands). Rulings: `docs/dec2rulings.md` — never edited here.

**Base at C0 start:** `origin/main` = `1aef8bbf54bd0e325ac53b24ed90b58ed23fec14`.
**Landing constraint:** PR #142 (dec2 docs set + CI paths entries) is OPEN/HELD on
the `docs/GLM*Dec2.md` coverage finding. Until it merges, a docs-only PR touching
only `docs/dec2*.md` fires zero required checks from `main` and is unmergeable
(PR #120 class). C0 work is done now and staged on the lane branch; the first
docs-only landing is sequenced behind #142's resolution. Re-check #142 before
every landing.

## Lane register

| Lane | Item (register row) | Branch | PR | Evidence summary | Status |
|---|---|---|---|---|---|
| C0 | Completeness sweep + baseline manifest (`docs/dec2baseline.md`) | `ee/dec2-c0-baseline` | pending #142 | Sweep S-01..S-07 (register-completeness findings); fmt/clippy/shards/selftest/fingerprint/save/census in `dec2baseline.md` Part B | in-flight |
| C1 | Current-truth docs F-04..F-17 (persist boundary, batch-domain prose, front door, roadmap, renderer prose, audio/asset headers, control plane, anchors) + standing destructive-path doc-vs-code sweeps | `ee/dec2-c1-doctruth` (planned) | — | — | pending |
| C2 | Dead surface F-18/F-19/F-21 + C0 compiler-confirmed items | `ee/dec2-c2-dead-surface` (planned) | — | — | pending |
| C3 | Lint/suppression narrowing: F-03, F-20, F-30 seen-sets, F-31 test-support, F-27 wording, v1 near-mask ordering | `ee/dec2-c3-lint` (planned) | — | coordinate with pp2c (`ee/pp2m-mac-stack`, engine-renderer): no shared-file interleave; if F-03 lands first, new renderer code carries SAFETY comments | pending |
| C4 | Structural splits in CD-02 order: `engine-shell/src/audio.rs` (+CUES generation, F-28/CD-13), `crossing.rs`, `app/hub.rs`, remaining §2.4 candidates, `spine.rs` last | per-split branches (planned) | — | ownership map per file before each split; pure-move + byte-identity proof | pending |
| C5 | Control-plane/presentation hygiene: F-16, F-36 (incl. sweep S-01/S-02), F-37, F-38 | `ee/dec2-c5-hygiene` (planned) | — | — | pending |
| Harnesses | Unified baseline runner/manifest; editor cold-start; input-to-present; audio-callback timing | `ee/dec2-harness-*` (planned) | — | then CPU W1–W5/W8/W9 (+W10/W11 as harnesses allow) under the 10-process trial protocol | pending |
| R2 | Editor data model D0–D3 | `ee/dec2-r2-d0` (planned) | — | D0 design doc first; **BLOCKED-ON-OWNER CD-04** after D0 | pending |
| R3 | M5 distribution gate beyond the pp chain: headless replay/sample checks; owner-rig leg prep | `ee/dec2-r3-prep` (planned) | — | pp chain owns pp1l/pp2m/pp1m/composed PR (cross-reference only) | pending |
| R4–R6 | Gameplay triad / measured optimization / breadth | — | — | **BLOCKED-ON-OWNER** CD-11 (R4), CD-18 (R5 budgets), per-item gates (R6) | blocked-on-owner |

## Found, not in register (unrelated defects)

None yet. The C0 sweep findings S-01..S-07 are *register-completeness* findings
(routed to C5/F-36 or named lanes), recorded in `docs/dec2baseline.md` Part A —
they are not unrelated code defects.

## Cross-references (never edited here)

- pp program: `~/postrust-logs/review-campaign/STATE.md`, `LOG.md`, lane reports;
  pp2c live in `/home/coder/PostRust-worktrees/pp2m` on `ee/pp2m-mac-stack`.
- Rulings: `docs/dec2rulings.md` (lead-maintained). Owner rulings arrive as
  commits on main — pull before acting on a gated item.