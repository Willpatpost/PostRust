# dec2 campaign log — December 2026 register execution

Resume-from-disk artifact for the dec2 execution session (owner brief
`OWNER-BRIEF-2026-12-03-DEC2-EXECUTION.md`, filed at
`~/postrust-logs/review-campaign/`). The lead session reviews and merges every PR;
the owner is veto-holder; this session never merges. Register of record:
`docs/dec2consolidated.md` (on `origin/docs/dec2audit` @ `85e7f24` until PR #142
lands). Rulings: `docs/dec2rulings.md` — never edited here.

**Base at C0 start:** `origin/main` = `1aef8bbf54bd0e325ac53b24ed90b58ed23fec14`.
**Landing constraint (resolved):** PR #142 MERGED 21:29:55Z (`dacde49`) and
PR #143 (the rig-lead-owned `docs/GLM*Dec2*.md` glob fix) MERGED 23:10:30Z
(`164f9dd`). The sequencing condition is MET — docs-only dec2 PRs now fire the
full CI matrix from `main`. Standing rule remains: re-check `origin/main` right
before every landing and merge it into the lane branch; the workflow file is
never touched here (`.github/workflows/engine-ci.yml` is one-writer,
rig-lead-owned). C0 landed as **PR #144** from tree `a4baaae` (carrying
`164f9dd`).

## Lane register

| Lane | Item (register row) | Branch | PR | Evidence summary | Status |
|---|---|---|---|---|---|
| C0 | Completeness sweep + baseline manifest (`docs/dec2baseline.md`) | `ee/dec2-c0-baseline` | **#144** (open; lead merges) | Sweep S-01..S-07; fmt/clippy/selftest/docs-gate 0; shards 2,033/2/48 + heavy 1,008/69/93 + renderer release 398/0/9 + headless E10 all match pins; fingerprint/save double-runs identical; forced dead-code census; physical/nonblank census | PR open |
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

## Session routing and events

- **Owner routing ruling (23:29Z, future spawned agents only):** lane agents that
  would have run Ergo (normal or hard) run `odu/glm-5.3-w4a8#max` explicitly;
  explore/read-only agents stay `odu/glm-5.3-w4a8#high`. The lead session stays
  Ergo#high. Per-lane start/end timestamps go in `[dec2]` LOG lines where
  convenient (the next hard lane doubles as a GLM#max vs pp2c A/B).
- **Worktree isolation (owner relay, binding):** one dedicated worktree per lane
  under `/home/coder/PostRust-worktrees/dec2-<slug>` created before any writes or
  gate runs; `/home/coder/PostRust` is never a write surface; one writer per file;
  measurement serialization stands; file-disjoint lanes run in parallel.
- **Sync checkpoints:** C0 branch merged `dacde49` at `8a8109f` and `164f9dd` at
  `0a80739`; landing tree `a4baaae` (tree `deb571d`).

## Cross-references (never edited here)

- pp program: `~/postrust-logs/review-campaign/STATE.md`, `LOG.md`, lane reports;
  pp2c live in `/home/coder/PostRust-worktrees/pp2m` on `ee/pp2m-mac-stack`.
- Rulings: `docs/dec2rulings.md` (lead-maintained). Owner rulings arrive as
  commits on main — pull before acting on a gated item.