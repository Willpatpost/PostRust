# RIG SESSION 2026-12-01 — the device-bar closure record + the M3/M4/M5 chain

**What this is:** the owner-rig device session (RTX 5070 Ti + Windows, Vulkan,
release build, serial GPU discipline) at tree `ae6c6bf`, agent-assisted; the
owner reviewed the decision brief and ruled "I agree with all of your
recommendations." Provenance: `OWNER-DIRECTIVE-2026-12-01-evening.md` and
`OWNER-DIRECTIVE-2026-12-01-M4M5.md` (the campaign logs, verbatim). Raw
numbers below are the owner's rig measurements.

**Environment fact (recorded on IDEA-BOARD §1's preamble):** the rig's
NVIDIA Win32 driver does not implement `VK_EXT_headless_surface` — the
offscreen route is lavapipe/CI-only; the rig route is
`SDL_VIDEODRIVER=windows` (the real driver, real windows). All invocations
were the CI-verbatim forms except that driver routing.

## The battery arms (IDEA-BOARD §1 rows)

- **Row 17 (X2 git-worktree witness): CLOSED.** `build_provenance` 10/10
  GREEN (0.67 s) — linked-worktree resolution, branch-tip advance,
  packed-refs on git-for-windows.
- **Row 14 (S4 offscreen smoke + Windows count): CLOSED.**
  `history_retention` 9/9 GREEN (3.79 s); Windows count confirmed 9/0/0 =
  the CI pin.
- **Row 12 (P4 capture latency): CLOSED.** `pp_b4_frontiers` 10/10 GREEN +
  the rig rows: capture median 2.738–2.877 ms / p90 2.808–3.367 ms, FLAT
  across 8/32/128 publications (the JournalFrontier O(1)-handle claim
  on-device); frontier bytes 608/1888/7008 linear; 0 journal bytes
  classified per capture.
- **Row 19 (instanced_draws syncval): CLOSED.** `render_instanced` 8/8
  GREEN (18.09 s), real driver, validation ON, ZERO validation errors —
  byte-equal frames on the real GPU, skinning oracle max RGB error 1/255,
  zero per-frame allocs. The pod's 23 SYNC-HAZARD events are confirmed
  pod-load artifact.
- **Row 16 (E8 fixed-camera pixel compare + percentiles): CLOSED with PR
  #123.** `render_scene_separation` GREEN (validation 0, pixel readback
  through the real path); the encounter pixel phases GREEN. The A/B
  byte-equality gate was WIN32-BLOCKED (a second renderer on a live HWND →
  `ERROR_NATIVE_WINDOW_IN_USE_KHR`) — fixed the same session in PR #123
  (`ee/rig-e8-ab-win32`, merged 20/20 at main `da5b27d`, run 46575792270):
  the drop-then-create mirror of the scene_separation precedent. The gate
  is now GREEN on real hardware — [resident-statics] A/B byte comparison
  0 differing bytes of 1,920,000: the resident upload-once route is
  byte-equal to the batch path ON DEVICE. The row's remaining half (the
  GPU frame-time percentile comparison retained-vs-regenerated) becomes
  runnable post-#123 — scheduled as a follow-up rig item, not a lane. E8's
  CPU table recorded: at 128 adversaries × +240 boxes, prep p50
  0.0745 → 0.0257 ms / p95 0.0831 → 0.0295 ms; submitted bytes identical
  before=after at every row; the real authored frame 91,008 B, 3 draw
  calls.
- **Row 5 (G3 planar shadows + capture byte-identity): DEVICE-PROVEN.**
  `render_shadows` 4/4 GREEN (2.36 s) — captures byte-identical on device
  (262,144 B, 0 mismatches per slot, through the typed drop and the
  post-drop map). `try_cascade_for` is device-proven — the owner's
  pre-authorization condition is met: the legacy `cascade_for` wrapper
  retirement is AUTHORIZED (red witness = removing the wrapper).

## The rulings the session produced

The evening directive (M3 kickoff + dispatches) and its second pass (the
M4/M5 chain) are recorded verbatim in the campaign logs
(`OWNER-DIRECTIVE-2026-12-01-evening.md`,
`OWNER-DIRECTIVE-2026-12-01-M4M5.md`). In summary: M3 = inspector,
outliner, and undo with the in-memory reversible-op stack (one entry per
completed drag, cancelled drags none, redo cleared on new edit, no restart
survival at M3, the op-log shaped for the M4 journal adapter) + the
lit-material integration as the first renderer task + the pitch-limit fix
before the inspector exposes player configuration. The chain: M3's exit
demonstration green+merged → M4 (play = the PLAYER scenario;
journal-as-undo = inverse transactions through the existing commit
pipeline; the replay fixture = the first shareable deterministic
bug-report) → M5 (the glTF subset importer, hand-rolled, zero new deps;
assets as files under the project root with content-Hash identity; the
alpha as a self-contained portable directory). Hard stops per the
directives' §3/§4 — unchanged, owner-gated.
