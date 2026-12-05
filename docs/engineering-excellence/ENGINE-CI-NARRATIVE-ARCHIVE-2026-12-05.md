# engine-ci narrative archive — 2026-12-05 (dec2 F-37)

Frozen evidence (the engineering-excellence record set). This file carries,
verbatim, the provenance narratives that lived as YAML comments inside
`.github/workflows/engine-ci.yml` until the dec2 F-37 externalization
(register row F-37, `docs/dec2consolidated.md` §2.6 P3: "CI carries valuable
executable gates mixed with very long historical measurement narratives;
externalize prose to a dated archive only after proving the executable
projection unchanged"). The move landed from base
`98ce99c2d74bce557b8e563acf2dcbe80ad7f470` (`98ce99c`) on branch `ee/dec2-f37` (PR "dec2 f37: the CI
prose externalization", through the lead-review channel; the owner is
veto-holder, the lead merges).

**This file is never edited.** The fenced text below is the removed bytes,
preserved byte-for-byte; a correction to history is a new dated note, never
an edit of a fence. (The `CA-14` relocation in `designs/` is the precedent:
the record moves, the provenance section explains, the moved text stays
frozen.)

## What moved, and the proof it moved losslessly

The register row named three comment envelopes at the dec2-audit head
`5c9d9d9b7988` (`5c9d9d9`): workflow lines 1306–2235, 3070–4194,
and 4202–4533. At the landing base `98ce99c` those are:

| Envelope (audit head) | This archive | At `98ce99c` | Disposition |
|---|---|---|---|
| 1306–2235 (930 lines) | [The tests-shard narrative](#the-tests-shard-narrative) | lines 1405–2334, a pure comment run | MOVED verbatim (930 lines) |
| 3070–4194 (1125 lines) | [The heavy-shard narrative](#the-heavy-shard-narrative) | lines 3267–4404, a pure comment run | MOVED verbatim (1138 lines — the pin-companion annotations added since the audit ride along) |
| 4202–4533 (332 lines) | [Envelope 3 — the g1 run-block prose](#envelope-3--the-g1-run-block-prose-not-moved) | the comment prose inside the g1 step's `run: |` block | NOT MOVED (an executable change; see the section) |

The acceptance proof, measured at the landing tree (the lane report
`reports/dec2-f37-<sha7>.md` carries the full transcript):

- **The executable projection is unchanged.** Normalizer (defined in the
  lane brief): strip comment-only lines (`^\s*#`), strip trailing comments
  (cut at the first ` #`), strip blank lines — applied to the workflow
  before and after. The normalized outputs are byte-identical (diff
  empty); normalized sha256, old:
  `f776d9df71170b330902b2c303c6862a64fbbd595b9dd03d1a60cea60bdc59c8`
  normalized new:
  `f776d9df71170b330902b2c303c6862a64fbbd595b9dd03d1a60cea60bdc59c8`
- **The YAML parses identically.** `pyyaml 6.0.4` `safe_load`
  on the old and new workflow files: deeply equal (every job, step, name,
  if, uses, and every run-block scalar — the run scripts' bytes included).
- **The run-block interiors are byte-identical.** The block-scalar content
  lines (the `run: |` interiors, where inline `#` lines are script data,
  not YAML comments) extracted from old and new: identical
  (1696 lines).
- **The move is lossless.** The tests-shard fences below, concatenated,
  equal `sed -n '1405,2334p'` of the base workflow byte-for-byte, and the
  heavy-shard fences equal `sed -n '3267,4404p'` (`cmp` exit 0 each; the
  generator's acceptance gate, re-run from the lane report's transcript).

The two pointer lines now standing at the moved sites (one line each, the
archive path plus the section anchor):

```text
# (dec2 F-37, 2026-12-05) Provenance moved verbatim (930 lines) to docs/engineering-excellence/ENGINE-CI-NARRATIVE-ARCHIVE-2026-12-05.md#the-tests-shard-narrative
# (dec2 F-37, 2026-12-05) Provenance moved verbatim (1138 lines) to docs/engineering-excellence/ENGINE-CI-NARRATIVE-ARCHIVE-2026-12-05.md#the-heavy-shard-narrative
```

## The tests-shard narrative

930 comment lines (workflow lines 1405–2334 at `98ce99c`), moved
2026-12-05. They lived in the `tests-shard` job, immediately after the
`Rust build cache` step and immediately before the step
`- name: Tests (shard core — engine-core, engine-animation, engine-shell)`
— every block below maps to that site. The register's audit-head envelope
is 1306–2235 at `5c9d9d9`. The blocks are in original order; each heading
carries the block's original workflow line range.

### Workflow lines 1405-1415 — (CI-C2, the owner's 2026-11-11 GO — the F1-corrected package

```text
      # (CI-C2, the owner's 2026-11-11 GO — the F1-corrected package
      # sharding) The workspace feature battery is split by package:
      # this job runs every package EXCEPT engine-slice; the parallel
      # heavy-tests job runs the COMPLETE engine-slice battery. The
      # command is the F1-verified form — composite-test-fixture
      # explicitly for engine-persist (which also selects its two
      # required-features integration binaries composite_append and
      # composite_reader), engine-slice excluded here and carrying
      # crash-test-seams only in its own job, where its
      # dev-dependency edge enables engine-persist/composite-test-
      # fixture (cargo tree -f '{p} {f}' verified both sides).
```

### Workflow lines 1416-1450 — (nov29audit DOCS-12, 2026-11-30) SUPERSESSION: the

```text
      # (nov29audit DOCS-12, 2026-11-30) SUPERSESSION: the
      # "heavy-tests job" this paragraph names is GONE — bc11 split
      # it into the heavy-shard matrix (three per-group --test
      # lists) and the macos-arm64 job carries the whole-battery
      # command; the package partition this comment documents (the
      # five non-slice crates here, engine-slice in the heavy
      # job's successors) is unchanged. The
      # partition is exact at the CYCLE-3 CONSOLIDATED tree (the
      # cycle-2 main 2ea7622, plus Agent A's C5d discovered-range-
      # observation AND Agent B's B-R1a4 witness-degradation matrix,
      # both from that baseline; recomputed from executed runs —
      # never estimates): this shard executes 955 tests on Linux /
      # 904 on Windows (the cycle-3 consolidated 947 / 896 plus the
      # F-01 audit-hardening package's 3 FULLY CROSS-PLATFORM
      # engine-persist lib tests — the malformed-epoch regression +
      # the two try_regular tests, no cfg gates — plus the
      # POST-AUDIT REMEDIATION F-14 package's 5 FULLY CROSS-PLATFORM
      # engine-persist lib tests, the maximum-epoch construction-
      # boundary regressions: four plain (the v1 ledger publication,
      # the witness object publication, the MK publication, the
      # commit pipeline) and one feature-gated (the plan
      # publication); the Linux count MEASURED at this exact shard
      # command on the remediation worktree: 955 passed / 1 ignored
      # / 30 result lines, rc=0; the Windows count the exact uniform
      # delta 899 + 5); heavy supplies 455 /
      # 454 (the cycle-3 448 / 447 plus the F-07 package's six
      # platform-uniform harness suites AND the F-02
      # geometry-equivalence test; see the heavy job's comment for
      # the measured provenance); the two shards sum to the
      # remediation-integration battery (1422 / 1370 expected — main
      # 955 / 904 = the audit-cycle 950 / 899 + the F-14 five
      # engine-persist lib tests; heavy the composed 467 / 466 = the
      # audit-cycle 455 / 454 + the F-11 one + the F-09 eleven; EVERY
      # count re-MEASURED at this integrated tree before the commit —
      # never the branch arithmetic).
```

### Workflow lines 1451-1457 — MAINTENANCE OBLIGATION (the F2 exact-count gates): adding

```text
      # MAINTENANCE OBLIGATION (the F2 exact-count gates): adding
      # legitimate tests to any package requires updating the pinned
      # counts in this step and the heavy job's step in the same
      # change — a deliberate reviewed touchpoint, never a silent
      # pass-through. The main job's later simulation, Vulkan, and
      # integrated-soak commands are separate acceptance checks, not
      # duplicated test suites, and remain mandatory.
```

### Workflow lines 1458-1468 — (bc9 addendum, 2026-11-29) The partition this comment records

```text
      # (bc9 addendum, 2026-11-29) The partition this comment records
      # is refined one level further at the bc9 restructure: the
      # non-slice battery it describes was, from CI-C2 through the
      # bc8 split, ONE serial aggregate command on the main matrix
      # job (the Tests step this comment originally introduced — the
      # comment moved here with the battery). The package partition
      # itself is UNCHANGED — exactly the five non-slice crates,
      # engine-slice still the heavy job's alone — only the
      # execution is now split by crate (core+animation+shell /
      # persist / renderer) into the three parallel shard steps
      # below.
```

### Workflow lines 1469-1484 — (bc9 SUPERSESSION, 2026-11-29) The aggregate pin the history

```text
      # (bc9 SUPERSESSION, 2026-11-29) The aggregate pin the history
      # chain below culminates in — 1935 passed (non-Linux 1882) /
      # 2 ignored / 48 result lines, the P5-era pin at bca4c05,
      # confirmed green by run 46308852852 (the post-bc8 run at this
      # restructure's base tree f2b5a94) — is SUPERSEDED here by the
      # three per-shard pins in the steps below. The chain is
      # preserved verbatim (the bc1 discipline: provenance history
      # is never lost at a restructure); every count it records was
      # the AGGREGATE over exactly what the three shards now pin
      # separately. The control, MEASURED at f2b5a94 on the dev pod
      # (Linux, --locked --offline, the workflow's own awk, the raw
      # logs archived in the campaign logs dir): the per-shard Linux
      # pins sum to EXACTLY 1935 / 2 / 48, and
      # scripts/ci-count-gate-selftest.sh enforces that sum (the bc9
      # decomposition control) — a shard pin can no longer move
      # without its siblings reconciling.
```

### Workflow lines 1485-1491 — Cycle 2 (2026-11-16, C2-P1-R corrective): adds the R2

```text
      # Cycle 2 (2026-11-16, C2-P1-R corrective): adds the R2
      # interaction-validity tests to this shard on top of the
      # C2-P1 17 (51 platform-uniform, no cfg gates). Linux 1006
      # MEASURED at the corrective-merged tree with this step's
      # own awk; Windows 955 = 904 + the same 51 (inference,
      # confirmed by this candidate run — a mismatch is corrected
      # from actuals, never by weakening a test).
```

### Workflow lines 1492-1496 — Orientation corrective (2026-11-17): +1 engine-renderer

```text
      # Orientation corrective (2026-11-17): +1 engine-renderer
      # lib test (the A4 generated-SPIR-V adjustment pin,
      # platform-uniform, no cfg gates). Linux 1007 MEASURED at
      # the corrective candidate with this step's own awk;
      # Windows 956 = the prior 955 + the same 1.
```

### Workflow lines 1497-1501 — Post-orientation hardening (2026-11-17): +2 engine-renderer

```text
      # Post-orientation hardening (2026-11-17): +2 engine-renderer
      # lib tests (the H3 capture format-contract and checked-sizing
      # units, platform-uniform). Linux 1009 MEASURED at the
      # hardening candidate with this step's own awk; Windows 958 =
      # the prior 956 + the same 2.
```

### Workflow lines 1502-1511 — Final cache-validation corrective (2026-11-17): +2

```text
      # Final cache-validation corrective (2026-11-17): +2
      # engine-renderer lib tests (the cache-reuse full-extent and
      # transfer-source-capability regressions, platform-uniform).
      # Linux 1050 MEASURED at the Cycle-3 integrated candidate
      # (a0d3f93) with this step's own awk — the Cycle-3 deltas over
      # the prior 1011: combat +21 (A) + adversary +13 (B) + audio
      # +3 (C) + scene +1 (D) + the exclusion-witness +1 (E);
      # ignored 1→2 and result lines 30→31 measured with it.
      # Windows 999 = the prior 960 + the same 39 (platform-uniform
      # inference — this run confirms it).
```

### Workflow lines 1512-1520 — Cycle 4 batch 2 (a10a157): Linux 1062/2/31 MEASURED at the

```text
      # Cycle 4 batch 2 (a10a157): Linux 1062/2/31 MEASURED at the
      # integrated tree with this step's own awk (B's capability-B
      # adds 10 engine-core lib tests — the weapons battery;
      # platform-uniform, no new result lines; the local integration
      # gates at a10a157: main 1062/2/31, heavy 521/6/53 unchanged,
      # zero failures, every selftest pin byte-identical —
      # /var/tmp/s7-cycle4-targets/int-gates-run2.log). Windows 1011
      # = the prior 1001 + the same 10 (platform-uniform inference —
      # the candidate CI run confirms it).
```

### Workflow lines 1521-1530 — Cycle 4 batch 3 (bafd067): Linux 1073/2/31 MEASURED at the

```text
      # Cycle 4 batch 3 (bafd067): Linux 1073/2/31 MEASURED at the
      # integrated tree with this step's own awk (A's capability-A
      # adds 11 engine-core lib tests — the H31-1 reconciliation +
      # multi-adversary battery; platform-uniform, no new result
      # lines; the local integration gates at bafd067: main
      # 1073/2/31, heavy 521/6/53 unchanged, zero failures, every
      # selftest pin byte-identical —
      # /var/tmp/s7-cycle4-targets/int-gates-run3.log). Windows 1022
      # = the prior 1011 + the same 11 (platform-uniform inference —
      # the candidate CI run confirms it).
```

### Workflow lines 1531-1539 — Cycle 4 batch 8 (the C merge 3f8a5eb): Linux 1096/2/31 MEASURED

```text
      # Cycle 4 batch 8 (the C merge 3f8a5eb): Linux 1096/2/31 MEASURED
      # at the integrated tree with this step's own awk (C's
      # capability-C adds 23 engine-core lib tests — the rotated
      # collision battery across the four milestones; platform-uniform,
      # no new result lines; the local integration gates: main
      # 1096/2/31, heavy 545/6/54 unchanged, zero failures, every
      # selftest pin byte-identical —
      # /var/tmp/s7-cycle4-targets/int-gates-run8.log; the prior pin
      # 1073/1022 preserved above).
```

### Workflow lines 1540-1545 — Cycle 4 corrective combined (c58eecf): Linux 1100/2/31 MEASURED

```text
      # Cycle 4 corrective combined (c58eecf): Linux 1100/2/31 MEASURED
      # at the combined tip with this step's own awk (C4-R1's margin
      # broad-phase corrective adds 4 engine-core lib regressions; the
      # combined gates: main 1100/2/31 + zero failures + every selftest
      # pin byte-identical per int-gates-run11.log; Windows 1049 =
      # the prior 1045 + the same 4, platform-uniform).
```

### Workflow lines 1546-1554 — Cycle 5 Codex handoff (7144f4bd, 2026-11-20): Linux 1102/2/31

```text
      # Cycle 5 Codex handoff (7144f4bd, 2026-11-20): Linux 1102/2/31
      # MEASURED at the candidate with this step's own awk (Codex's
      # presentation work adds 2 engine-renderer lib tests, both
      # platform-uniform, no new binaries: overlay.rs
      # positioned_rectangles_and_text_share_resized_pixel_coordinates
      # + vulkan.rs
      # layered_upload_preserves_order_truncation_and_neighboring_slots;
      # local verification per the C CI-counts delivery; Windows 1051 =
      # the prior 1049 + the same 2).
```

### Workflow lines 1555-1565 — Perf-hardening batch 1 (s7-perf-hardening, 2026-11-20): +2

```text
      # Perf-hardening batch 1 (s7-perf-hardening, 2026-11-20): +2
      # engine-core tests platform-uniform — the Diagnostics::would_log
      # unit + the spine main-path allocation gate (a NEW integration
      # binary, spine_allocations, so result lines 31->32). MEASURED
      # at the perf candidate (Windows 1051/2/32 there; the branch's
      # own five-job CI runs 44821585225 + 44823508081 confirmed all
      # pins on Linux and macOS ARM64); heavy unchanged by the perf
      # branch. The allocation gate's pinned values (harness v3:
      # cold 18 events / 6880 bytes, warm 9 / 3024, pre-batch
      # baseline 87 / 12990 on the same scenario) were confirmed on
      # all three platforms by run 44823508081.
```

### Workflow lines 1566-1584 — COMBINED INTEGRATION (s7-perf-integration, 2026-11-20): main

```text
      # COMBINED INTEGRATION (s7-perf-integration, 2026-11-20): main
      # 1104/1053/2/32 = Cycle 5's 1102/1051/2/31 + the perf branch's
      # same 2 platform-uniform engine-core tests, and result lines
      # 31->32 (the new spine_allocations binary). NOTE: both parents
      # independently measured 1102 (different +2s) — the union is
      # 1104, NOT the auto-merged 1102. Heavy carries Cycle 5's
      # 565/564 (+7 ignored, 55 lines) UNCHANGED (the perf branch
      # adds no engine-slice tests). Windows MEASURED locally at this
      # combined tree with this step's own counting; Linux = the same
      # +2 platform-uniform, confirmed by this candidate's own run —
      # a mismatch is corrected from actuals, never by weakening a
      # test.
      # a4eb372 added six main tests. The combined candidate adds one
      # surface-probe test and three journal regressions. The
      # wrap-window file-level regression (the audit's outstanding
      # acceptance item) adds one more engine-persist lib test:
      # Windows 1064/2/32 MEASURED locally with this step's own
      # counting; Linux 1115 = the prior 1114 + the same 1,
      # platform-uniform, confirmed by this candidate's own run.
```

### Workflow lines 1585-1586 — Cycle 6-A: the three platform-uniform atlas layout/UV/metric

```text
      # Cycle 6-A: the three platform-uniform atlas layout/UV/metric
      # pins add three passes; ignored and result-line counts stay fixed.
```

### Workflow lines 1587-1587 — Cycle 6-B: eight platform-uniform scene/oracle and texture tests.

```text
      # Cycle 6-B: eight platform-uniform scene/oracle and texture tests.
```

### Workflow lines 1588-1594 — Cycle 6-E scaffold: +9 engine-renderer unit tests

```text
      # Cycle 6-E scaffold: +9 engine-renderer unit tests
      # (proxy_instances: the turn-fraction sin/cos, the column
      # convention, the packing determinism, the typed refusals,
      # the FNV cross-platform byte pin; proxy_mesh: the pinned
      # counts and validity). Windows 1087/2/33 MEASURED
      # locally; Linux 1138 = 1129 + the same 9, platform-
      # uniform (the new core is pure IEEE arithmetic).
```

### Workflow lines 1595-1601 — Cycle 6-E implementation: +4 platform-uniform

```text
      # Cycle 6-E implementation: +4 platform-uniform
      # engine-renderer tests (proxy_instances: the retained
      # repack's byte-equality with the allocating form, the
      # atomic typed refusals, the capacity-reuse pin; vulkan
      # policy_tests: the per-kind instance ranges and the
      # draw-call count model). Linux 1142 = 1138 + the same 4;
      # Windows 1091 = 1087 + the same 4.
```

### Workflow lines 1602-1610 — Cycle 6-E2 indirect draws: +4 platform-uniform

```text
      # Cycle 6-E2 indirect draws: +4 platform-uniform
      # engine-renderer tests (proxy_indirect: the command
      # packing determinism with the pinned wire layout, the
      # command-bytes FNV cross-platform pin, the empty-kind
      # zero-count commands, the slot-region/offset math — pure
      # integer packing, no cfg gates; the policy test's
      # draw-call model gains the Indirect mode's cases within
      # its existing count). Linux 1146 = 1142 + the same 4;
      # Windows 1095 = 1091 + the same 4.
```

### Workflow lines 1611-1617 — Cycle 6-F: +8 platform-uniform engine-renderer tests

```text
      # Cycle 6-F: +8 platform-uniform engine-renderer tests
      # (shadows: the basis, the matrix coverage, the synthetic
      # cube, the corner census, the raycaster's synthetic and
      # corner pins, the texel round-trip, the bias model — pure
      # IEEE). The combined tree carries ALL THREE additions:
      # Linux 1154 = 1138 + 4 (6-E) + 4 (6-E2) + 8 (6-F);
      # Windows 1103 = 1087 + the same 16.
```

### Workflow lines 1618-1619 — Era 1 scaffold (PR #12): +19 engine-renderer tests —

```text
      # Era 1 scaffold (PR #12): +19 engine-renderer tests —
      # 1173 / 1122 (the scaffold's own measured pins).
```

### Workflow lines 1620-1628 — Era 1 package 2 (soft shadows, 2026-11-23): +3

```text
      # Era 1 package 2 (soft shadows, 2026-11-23): +3
      # platform-uniform engine-renderer lib tests (the
      # shadow_filter point-oracle battery: the step-map
      # projection pin, the OOB corner at point level, the
      # corner-scene bias-discipline sweep). Linux 1176/2/33
      # MEASURED locally with this step's own awk; Windows 1125
      # = 1122 + the same 3 (platform-uniform — pure f32
      # arithmetic, no cfg gates). Package 1 (free-look) adds
      # only engine-slice tests — this shard is untouched by it.
```

### Workflow lines 1629-1632 — Era 1 package 3 (the sky, 2026-11-23): +2 platform-uniform

```text
      # Era 1 package 3 (the sky, 2026-11-23): +2 platform-uniform
      # engine-renderer lib tests (the mat4_inverse contract and
      # ray property). Linux 1178/2/33 MEASURED locally with this
      # step's own awk; Windows 1127 = 1125 + the same 2.
```

### Workflow lines 1633-1637 — Era 1 package 4 (day/night, 2026-11-23): +1 platform-uniform

```text
      # Era 1 package 4 (day/night, 2026-11-23): +1 platform-uniform
      # engine-renderer lib test (the cycle clock's triangle wave
      # and endpoint composition). Linux 1179/2/33 MEASURED
      # locally with this step's own awk; Windows 1128 = 1127 +
      # the same 1.
```

### Workflow lines 1638-1644 — Era 1 package 6 (post, 2026-11-23): +8 platform-uniform

```text
      # Era 1 package 6 (post, 2026-11-23): +8 platform-uniform
      # engine-renderer lib tests (post.rs's chain reference —
      # the bright-pass zero contract, the mip extent, the
      # downsample box, the knee feed, the blur taps, the
      # bilinear weights, the composite, the hand-computed 8x8
      # chain). Linux 1187/2/33 MEASURED locally with this
      # step's own awk; Windows 1136 = 1128 + the same 8.
```

### Workflow lines 1645-1650 — Era 1 package 7 (wet reflection, 2026-11-23): +1

```text
      # Era 1 package 7 (wet reflection, 2026-11-23): +1
      # platform-uniform engine-renderer lib test (planar.rs's
      # mirrored-view-projection contract — the planar
      # property: the ground plane fixed bit-equal). Linux
      # 1188/2/33 MEASURED locally; Windows 1137 = 1136 + the
      # same 1.
```

### Workflow lines 1651-1659 — Era 1 corrective/frame-preparation (2026-11-24, findings

```text
      # Era 1 corrective/frame-preparation (2026-11-24, findings
      # 4+7+8): +7 platform-uniform engine-renderer lib tests
      # (the depth_aspect aspect-mask contract ×4 — D32/D16
      # DEPTH, D24_S8 DEPTH|STENCIL, color COLOR; the
      # resolve_depth_format battery ×3 — Auto always the
      # negotiated pick, forced-honored, forced-unsupported
      # fallback — pure f32-free enum logic, no cfg gates).
      # Linux 1195/2/33 MEASURED locally with this step's own
      # awk; Windows 1144 = 1137 + the same 7.
```

### Workflow lines 1660-1665 — Era-1 corrective recursive phase (2026-11-24, findings 3+8

```text
      # Era-1 corrective recursive phase (2026-11-24, findings 3+8
      # on corrective/frame-preparation): +4 engine-renderer lib
      # tests (the target-fault seam's plan-advance battery —
      # fires-once, ordinal, the error variant, unarmed), the
      # same +4 platform-uniform in the renderer-release step.
      # MEASURED locally with this step's own awk.
```

### Workflow lines 1666-1676 — Era 1 corrective/allocations-geometry-gates (2026-11-24,

```text
      # Era 1 corrective/allocations-geometry-gates (2026-11-24,
      # findings 10+11): +1 platform-uniform engine-renderer lib
      # test (the wheel normal-agreement contract — every wheel
      # triangle's geometric normal dots positively with its
      # authored normals; pure f32 arithmetic, no cfg gates).
      # Linux 1189/2/33 MEASURED locally with this step's own
      # awk; Windows 1138 = 1137 + the same 1. MERGE-ORDER
      # ARITHMETIC: corrective/frame-preparation (#22)
      # independently adds +7 — with both landed the count is
      # 1196/1145; whichever lands second re-measures and takes
      # the actuals.
```

### Workflow lines 1677-1683 — Era 1 corrective/allocations-geometry-gates run 2

```text
      # Era 1 corrective/allocations-geometry-gates run 2
      # (2026-11-24, finding 12): +2 platform-uniform
      # engine-renderer lib tests (the full-vertex FNV-1a digest
      # pins, one per v2 mesh — pure f32-bit serialization).
      # Linux 1191/2/33 MEASURED locally with this step's own
      # awk; Windows 1140 = 1138 + the same 2. With #22 landed
      # too: 1198/1147 — whichever lands last takes the actuals.
```

### Workflow lines 1684-1689 — Run 4 (findings 16+17+18): +5 platform-uniform

```text
      # Run 4 (findings 16+17+18): +5 platform-uniform
      # engine-renderer lib tests (post.rs's edge-case battery —
      # the tonemap nonpositive guard, the bright-pass zero
      # contract, the OOB-tap zero-fill at 1×N/2×N extents).
      # Linux 1196/2/33 MEASURED locally with this step's own
      # awk; Windows 1145 = 1140 + the same 5.
```

### Workflow lines 1690-1699 — Run 5 (finding 19): +1 platform-uniform engine-renderer

```text
      # Run 5 (finding 19): +1 platform-uniform engine-renderer
      # lib test (the wet-EQUAL pipelines' Invariant-decoration
      # pin — the emitted SPIR-V words of lit_scene,
      # lit_scene_shadowed, and ground_reflect re-parsed through
      # the pinned naga and raw-matched for the Invariant
      # decoration on the Position output, with the instanced
      # proxy and sky as negative controls; pure CPU word
      # matching, no cfg gates). Linux 1197/2/33 MEASURED
      # locally with this step's own awk; Windows 1146 = 1145 +
      # the same 1.
```

### Workflow lines 1700-1707 — UNION REHEARSAL (2026-11-24, the overnight session's

```text
      # UNION REHEARSAL (2026-11-24, the overnight session's
      # seven-PR merge rehearsal): #21 + #22 + #23 landed
      # together = 1188 + 11 (#22's 7 format + 4 seam) + 9
      # (#23's 1 wheel + 2 digest + 5 edge-case + 1 invariant)
      # = 1208 Linux / 1157 Windows — the same union value the
      # wet-depth-coverage merge (#26) measured on its own
      # #22+#23 tree. Confirmed below from this rehearsal's own
      # measured actuals.
```

### Workflow lines 1708-1719 — Era-1 corrective recursive phase, the wet-depth-coverage

```text
      # Era-1 corrective recursive phase, the wet-depth-coverage
      # stack (2026-11-24): this branch merges
      # corrective/frame-preparation (db7ae45 - findings 3-9,
      # +7 depth/format batteries, +4 target-fault seam tests)
      # into corrective/allocations-geometry-gates (1e1ed00 -
      # findings 10-19, its own engine-renderer additions), so
      # the counts are the UNION: main 1208/2/33 (1197 + 11),
      # renderer release 131/2 (120 + 11), heavy 588/24/62
      # (ignored 19 + the fault gate's... see below) - ALL
      # MEASURED locally on the merged tree with this step's
      # own awk; Windows 1157 = 1146 + the same 11
      # (platform-uniform).
```

### Workflow lines 1720-1743 — ERA 2 PACKAGE 1 (the animation + skinning + proxy-shadows

```text
      # ERA 2 PACKAGE 1 (the animation + skinning + proxy-shadows
      # branch, 2026-11-24): the Era-1 union's 1208 + the
      # package's MAIN-SHARD additions, every one a
      # platform-uniform pure-IEEE engine-renderer lib test:
      # stage 1 (b675377 + the 6b95875 repair) +22 (animation.rs
      # — the rotation/interpolation/gait/digest battery);
      # stages 2a+2b (862e003) +0 (the pose-index claim repins
      # values inside existing tests; the five WGSL modules
      # carry no Rust tests); stages 2c+4a (036d88a) +7 (the
      # populated raycaster oracle battery); stage 3 (16ec1a5)
      # +0 here (the corner_population module's tests are
      # engine-slice — the HEAVY shard's); stage 4b (ba58c96)
      # +0 (wiring only). 1208 + 29 = 1237 Linux MEASURED with
      # this step's own awk at the stage-4b tip AND by CI run
      # 45478600773 (1237/2/33 — the run red ONLY on this
      # step's then-stale 1208 pin, every test passing); Windows
      # 1186 = 1157 + the same 29, CI-measured on the same run.
      # STAGE 5 (the gates + this reconciliation): +0 — all
      # four new gates are #[ignore]d engine-slice lavapipe
      # gates (the heavy shard's ignored count carries them);
      # this shard's non-ignored battery is untouched.
      # 1237/2/33 re-MEASURED with this step's own awk on the
      # stage-5 tree.
      #
```

### Workflow lines 1744-1754 — Era 2 package A part 1 (the NPC AI deterministic cores,

```text
      # Era 2 package A part 1 (the NPC AI deterministic cores,
      # 2026-11-25, PR #37, the owner's GO): +26 platform-uniform
      # engine-core lib tests (npc_behavior 7, npc_schedule 10,
      # npc_perception 9); the first push failed this gate with
      # the then-pin 1237 (run 45528096205) and the correction
      # commit re-pinned from the measured actual — the count
      # corrected, never a test weakened (the record: d104094,
      # runs 45528096205 red / 45529070104 green / the merge run
      # 45530057475 green). 1237 + 26 = 1263 Linux / 1186 + 26 =
      # 1212 Windows, both measured by that candidate's own runs.
      #
```

### Workflow lines 1755-1774 — Era 2 package A part 2 (the NPC AI spine integration,

```text
      # Era 2 package A part 2 (the NPC AI spine integration,
      # 2026-11-25, PR era2/npc-ai-spine-integration):
      # +14 platform-uniform engine-core lib tests (npc_execution:
      # 9 machinery tests — the codec round-trips/refusals, the
      # lazy-decay exact-f32 known answer, the re-arm anchoring,
      # the corrupted-index refusal, the witness selection, the
      # census geometry with the inclusive boundary and the
      # Dormant exclusion, the fail-closed radii, the retention
      # eviction, the digest sensitivity; 5 integration tests —
      # the seeded double-run byte-identity, the stream digest
      # pin, the E-10 synchrony cluster absorbed by the near
      # reservation, the late-arrival honest skip, the witness
      # census with depends_on causality). Pure spine/IEEE
      # arithmetic, no cfg gates, no Vulkan. 1263 + 14 = 1277
      # Linux MEASURED with this step's own awk on the package
      # tree; Windows 1212 + 14 = 1226 = the same platform-
      # uniform delta (to be confirmed by this candidate's CI
      # run — a mismatch is corrected from actuals, never by
      # weakening a test).
      #
```

### Workflow lines 1775-1797 — Era 2 package A part 3 (the locomotion batch,

```text
      # Era 2 package A part 3 (the locomotion batch,
      # 2026-11-25, PR era2/npc-ai-locomotion-batch):
      # +18 platform-uniform engine-core lib tests (npc_locomotion:
      # the construction geometry/refusals, the start_route known
      # state with the draw-reconstruction proof and its refusals,
      # the exact-binary advance known answer, the crossing
      # remainder carry, the destination arrival snap-and-stand,
      # the loop wrap cycle, the set_destination semantics, the
      # shortest-way turn blend with the wrap case, the lateral
      # fade window's exact smoothstep values and the
      # corner-continuity proof, the pinned-blocked collision
      # idempotence with the frozen phase and the counterfactual,
      # the committed-cell known answers, the clip bands, the
      # digest purity/sensitivity, the batch skip semantics, and
      # the two campaign gates over a real spine — the double-run
      # byte-identity and the locomotion digest pin). Pure IEEE
      # arithmetic, no cfg gates, no Vulkan. 1277 + 18 = 1295
      # Linux MEASURED with this step's own awk on the package
      # tree; Windows 1226 + 18 = 1244 = the same platform-
      # uniform delta (to be confirmed by this candidate's CI
      # run — a mismatch is corrected from actuals, never by
      # weakening a test).
      #
```

### Workflow lines 1798-1818 — Era 2 package A part 7 (the capture-lane gates,

```text
      # Era 2 package A part 7 (the capture-lane gates,
      # 2026-11-25, PR era2/npc-ai-capture-lane):
      # +18 platform-uniform engine-core lib tests (npc_memory:
      # the key/delta/record canonical byte layouts hand-computed
      # and pinned, the key order, the kind/observer validation
      # refusals, the capture idempotence with first-wins, the
      # confirm move byte-identical, the phase-interleave pin,
      # the exactly-once event path, the inactive-witness gate,
      # the retention-bounded rebuild, the checked relationship
      # accumulation, the byte-identical deactivate/activate
      # rebuild, rebuild-never-invents, the classification's
      # exactly-once and durability, the shared-reputation
      # accepted-only fold (the 8.4-item-4 gate), the
      # conservation, the digest purity/order sensitivity, and
      # the digest pin. Pure integer/BTree arithmetic, no cfg
      # gates, no Vulkan, no I/O. 1295 + 18 = 1313 Linux
      # MEASURED with this step's own awk on the package tree;
      # Windows 1244 + 18 = 1262 = the same platform-uniform
      # delta (to be confirmed by this candidate's CI run — a
      # mismatch is corrected from actuals, never by weakening a
      # test).
```

### Workflow lines 1819-1842 — ERA 2 PACKAGE C (2026-11-25, the stages 3-5 landing on

```text
      # ERA 2 PACKAGE C (2026-11-25, the stages 3-5 landing on
      # era2/particles-weather): the count reconciliation the
      # red run 45693271859 demanded — stage 3 (dc7eadc, the
      # rain kind) added 28 platform-uniform tests (the
      # populated_meshes rain-streak battery, the proxy_instances
      # alpha-claim pins, the indirect third-command core) that
      # the then-pin 1339 never absorbed, and stage 4 (this
      # commit, the demo + gates) adds the Emitter::set_volume
      # battery's 2 platform-uniform engine-core tests:
      # 1339 + 28 + 2 = 1369 Linux MEASURED with this step's
      # own awk on this exact tree; Windows 1288 + 30 = 1318 =
      # the same platform-uniform delta (to be confirmed by
      # this candidate's CI run; a mismatch is corrected from
      # actuals, never by weakening a test). The final main
      # merge (fa61c13, the package B audio demo integration —
      # engine-slice wiring only) moves no main-shard count;
      # re-measured on the merged tree by the implementation
      # seat: 1369 Linux, unchanged. The strengthening fold-ins
      # add 2 platform-uniform engine-core lib tests (the
      # N-emitter composition equivalence gate and the validated
      # intensity refusal battery): 1369 + 2 = 1371 Linux
      # MEASURED with this step's own awk on this exact tree;
      # Windows 1318 + 2 = 1320 (the platform-uniform
      # inference, to be confirmed by this candidate's run).
```

### Workflow lines 1843-1852 — ERA 2 AUDIT R4 (2026-11-26): the camera-correct ripple

```text
      # ERA 2 AUDIT R4 (2026-11-26): the camera-correct ripple
      # displacement adds 6 platform-uniform engine-renderer
      # lib tests (the five projection/oracle known-answer
      # pins + round 6's headless-surface selection unit
      # test): 1400 + 6 = 1406 Linux / 1349 + 6 = 1355
      # Windows, BOTH MEASURED by this candidate's own run
      # 45877898296 (zero test failures; the sole red was the
      # first-strike pin 1405/1354, which had absorbed only
      # the +5 — corrected from actuals here, never a test
      # weakened).
```

### Workflow lines 1853-1862 — ERA 2 AUDIT R6 (2026-11-26): the polish package (the

```text
      # ERA 2 AUDIT R6 (2026-11-26): the polish package (the
      # witness matcher, the identity wire seam, the versioned
      # diagnostics, the paired E-09, the census identities,
      # the validation refusals) adds 12 platform-uniform
      # engine-core lib tests: 1406 + 12 = 1418 Linux / 1355 +
      # 12 = 1367 Windows (Windows MEASURED locally with this
      # step's own awk on the exact tree; Linux the
      # platform-uniform inference, to be confirmed by this
      # candidate's run — a mismatch is corrected from
      # actuals, never a test weakened).
```

### Workflow lines 1863-1870 — ERA 2 SIGN-OFF R8 (2026-11-27, stacked on R7): the

```text
      # ERA 2 SIGN-OFF R8 (2026-11-27, stacked on R7): the
      # allocation-truth corrective (the sign-off review's
      # finding 22) adds 1 platform-uniform engine-shell lib
      # test (the audio seam's realloc self-test): 1418 + 1 =
      # 1419 Linux / 1367 + 1 = 1368 Windows (Windows main
      # MEASURED locally — engine-shell lib 17 passed, zero
      # failures; Linux the platform-uniform inference, to be
      # confirmed by this candidate's run).
```

### Workflow lines 1871-1881 — ENGINEERING EXCELLENCE P1-B09 (2026-11-26, the

```text
      # ENGINEERING EXCELLENCE P1-B09 (2026-11-26, the
      # refactor/engineering-excellence branch): the
      # platform-surface literal corrective adds 1
      # platform-uniform engine-renderer lib test (the macOS
      # windowed metal list never gets the headless fallback —
      # pure string/vec logic, no cfg gates): 1419 + 1 =
      # 1420 Linux / 1368 + 1 = 1369 Windows (Windows main
      # MEASURED locally on the integrated tree 3439633 with
      # this step's own awk — 1369/2/33, zero failures; Linux
      # the platform-uniform inference, to be confirmed by the
      # candidate's own run).
```

### Workflow lines 1882-1892 — ENGINEERING EXCELLENCE P1-A21 (2026-11-26, the

```text
      # ENGINEERING EXCELLENCE P1-A21 (2026-11-26, the
      # refactor/engineering-excellence branch): the bounded
      # diagnostic retention adds 3 platform-uniform
      # engine-core lib tests (the half-drain eviction with
      # the dropped counter surviving clear, the capacity-one
      # max(1) eviction guard, off staying empty): 1420 + 3 =
      # 1423 Linux / 1369 + 3 = 1372 Windows (Windows main
      # MEASURED locally on the integrated tree a213563 with
      # this step's own awk — 1372/2/33, exit 0, zero
      # failures; Linux the platform-uniform inference, to be
      # confirmed by the candidate's run).
```

### Workflow lines 1893-1915 — ENGINEERING EXCELLENCE P1-B05 (2026-11-26, the

```text
      # ENGINEERING EXCELLENCE P1-B05 (2026-11-26, the
      # refactor/engineering-excellence branch): the particle
      # domain contract adds 3 platform-uniform engine-core
      # lib tests (the combined-Y parts-finite refusal, the
      # velocity-gate life-under-one refusal with the
      # corrected witness, the kill-plane totality guard):
      # 1423 + 3 = 1426 Linux / 1372 + 3 = 1375 Windows
      # (Windows main MEASURED locally on the integrated tree
      # bceb3fa with this step's own awk — 1375/2/33, exit 0
      # on the documented-flake rerun: the first run's one
      # failure was local::exclusion_tests::
      # the_v2_f4_direct_first_binding_requires_the_fresh_
      # bootstrap_shape, an engine-persist test the B05 diff
      # does not touch, green in every prior run of the same
      # code and green on the single protocol rerun — a
      # one-time parallel-test race in the fresh-bootstrap
      # check, occurrence and diff-relevance analysis
      # recorded — IA-08 CORRECTION 2026-11-27: the
      # race is a HYPOTHESIS, not a verified cause;
      # the raw logs establish only the bootstrap
      # refusal and the successful rerun; Linux the
      # platform-uniform inference, to
      # be confirmed by the candidate's run).
```

### Workflow lines 1916-1927 — ENGINEERING EXCELLENCE P3-L2 (2026-11-26, the

```text
      # ENGINEERING EXCELLENCE P3-L2 (2026-11-26, the
      # refactor/engineering-excellence branch): the reclaim
      # dedupe corrective adds 1 platform-uniform
      # engine-persist lib test (closure_entries_are_all_
      # collected — the manifest-closure collection
      # discriminating test, proven to fail on the inverted
      # form): 1426 + 1 = 1427 Linux / 1375 + 1 = 1376
      # Windows (Windows main MEASURED locally on the
      # integrated tree with this step's own awk —
      # 1376/2/33, exit 0, zero failures; Linux the
      # platform-uniform inference, to be confirmed by the
      # candidate's run).
```

### Workflow lines 1928-1938 — ENGINEERING EXCELLENCE P2-L1 (2026-11-26, the

```text
      # ENGINEERING EXCELLENCE P2-L1 (2026-11-26, the
      # refactor/engineering-excellence branch): the interaction
      # tie conformance fix adds 2 platform-uniform
      # engine-core lib tests (zero_distance_ties_break_by_
      # lowest_id — the discriminating case; zero_distance_
      # ties_with_clamped_surface_by_lowest_id): 1427 + 2 =
      # 1429 Linux / 1376 + 2 = 1378 Windows (Windows main
      # MEASURED locally on the integrated tree with this
      # step's own awk — 1378/2/33, exit 0, zero failures;
      # Linux the platform-uniform inference, to be
      # confirmed by the candidate's run).
```

### Workflow lines 1939-1949 — ENGINEERING EXCELLENCE P4-S1 (2026-11-27, the

```text
      # ENGINEERING EXCELLENCE P4-S1 (2026-11-27, the
      # refactor/engineering-excellence branch): the submission
      # contract adds 1 platform-uniform engine-renderer lib
      # test (the framesubmission-to-render_corner parameter
      # equivalence pin, both the all-off plain frame and the
      # sticky-on sky+post+wet frame): 1429 + 1 = 1430 Linux /
      # 1378 + 1 = 1379 Windows (Windows main MEASURED
      # locally on the integrated tree with this step's own
      # awk — 1379/2/33, exit 0, zero failures; Linux the
      # platform-uniform inference, to be confirmed by the
      # candidate's run).
```

### Workflow lines 1950-1960 — ENGINEERING EXCELLENCE P3-L3 (2026-11-27, the

```text
      # ENGINEERING EXCELLENCE P3-L3 (2026-11-27, the
      # refactor/engineering-excellence branch): the pipeline
      # clone reduction adds 1 platform-uniform
      # engine-persist lib test (readback_failure_retains_
      # the_single_pending_copy over the readback-losing-
      # medium seam): 1430 + 1 = 1431 Linux / 1379 + 1 =
      # 1380 Windows (Windows main MEASURED locally on the
      # integrated tree with this step's own awk —
      # 1380/2/33, exit 0, zero failures; Linux the
      # platform-uniform inference, to be confirmed by the
      # candidate's run).
```

### Workflow lines 1961-1975 — ENGINEERING EXCELLENCE P2-L2 (2026-11-27, the

```text
      # ENGINEERING EXCELLENCE P2-L2 (2026-11-27, the
      # refactor/engineering-excellence branch): the spine
      # bulk-partition adds 3 platform-uniform engine-core
      # lib tests (the layout-independence pin, the
      # partition equivalence, and the empty and
      # single-entry lane shapes — IA-08 correction
      # 2026-11-27: the third test exercises lane
      # shapes, not allocations; the allocation
      # observations were separate):
      # 1431 + 3 = 1434 Linux / 1380 + 3 = 1383 Windows
      # (Windows main MEASURED locally on the integrated
      # tree with this step's own awk — 1383/2/33, exit 0,
      # zero failures; Linux the platform-uniform
      # inference, to be confirmed by the candidate's
      # run).
```

### Workflow lines 1976-1989 — ENGINEERING EXCELLENCE IA-03+04 FIX (2026-11-27,

```text
      # ENGINEERING EXCELLENCE IA-03+04 FIX (2026-11-27,
      # the refactor/engineering-excellence branch):
      # the particle finite-survivor checked update
      # adds 2 platform-uniform engine-core lib tests
      # (the five-tick infinite-survivor witness, the
      # already-below spawn impact totality — both
      # the independent audit's exact fixtures,
      # verified red on the old code and green on
      # the fix): 1434 + 2 = 1436 Linux / 1383 + 2 =
      # 1385 Windows (Windows main MEASURED locally
      # on the integrated tree with this step's own
      # awk — 1385/2/33, exit 0, zero failures;
      # Linux the platform-uniform inference, to be
      # confirmed by the candidate's run).
```

### Workflow lines 1990-2003 — ENGINEERING EXCELLENCE IA-02 FIX (2026-11-27,

```text
      # ENGINEERING EXCELLENCE IA-02 FIX (2026-11-27,
      # the refactor/engineering-excellence branch):
      # the canonical predicate visitation fix adds 2
      # platform-uniform engine-core lib tests (the
      # suspension and reclassification canonical-order
      # witnesses on live AND save-restored spines —
      # the audit's decisive divergence fixtures,
      # verified red on the old code and green on the
      # fix): 1436 + 2 = 1438 Linux / 1385 + 2 = 1387
      # Windows (Windows main MEASURED locally on the
      # integrated tree with this step's own awk —
      # 1387/2/33, exit 0, zero failures; Linux the
      # platform-uniform inference, to be confirmed by
      # the candidate's run).
```

### Workflow lines 2004-2027 — ENGINEERING EXCELLENCE IA-06 FIX (2026-11-27,

```text
      # ENGINEERING EXCELLENCE IA-06 FIX (2026-11-27,
      # the refactor/engineering-excellence branch):
      # the spine reconstruction validation adds 4
      # platform-uniform engine-core lib tests (the
      # typed-refusal witness asserting SurvivingIdentity
      # pre-mutation with a clean save restore, the
      # repeated-replacement refusal, the loud-surface
      # should_panic, the valid-replacement install):
      # 1438 + 4 = 1442 Linux / 1387 + 4 = 1391 Windows
      # (Windows main MEASURED locally on the integrated
      # tree with this step's own awk — 1391/2/33,
      # exit 0, zero failures; the crossing battery
      # 31/31 at integration; Linux the platform-uniform
      # inference, to be confirmed by the candidate's
      # run).
      # T19+T04 pin batch (2026-11-28): 1629 -> 1633 Linux /
      # 1578 -> 1582 Windows — the +4 the T04 admission tests
      # (config net +2, uploads +2) joining the main shard;
      # MEASURED by confirming run 46129831117 (ubuntu 1633,
      # windows the platform-uniform +4). The first correction
      # commit a03f6fb claimed this edit but only applied the
      # result-lines and renderer-release literals — the passed
      # gate caught the omission (the system working as
      # designed); recorded honestly here.
```

### Workflow lines 2028-2038 — P2 batch (2026-11-29, review-p2 merged a7657e5): +12

```text
      # P2 batch (2026-11-29, review-p2 merged a7657e5): +12
      # engine-persist lib tests (the PERSIST-04/06/07 migrate
      # battery, platform-uniform) + 2 Linux-only residency-witness
      # tests (tests/p2_migration_residency.rs, cfg sqlite+linux)
      # and +1 result line (the new binary — empty off Linux, its
      # result line platform-uniform). Linux 1726/2/39 MEASURED on
      # the merged tree with this step's own awk; Windows 1673 =
      # 1661 + the same 12 platform-uniform lib tests (the
      # residency pair executes only on Linux) — inference, to be
      # confirmed by this candidate's CI run; a mismatch is
      # corrected from actuals, never by weakening a test.
```

### Workflow lines 2039-2049 — S3 (project-review campaign, 2026-11-29): the E7 trace-

```text
      # S3 (project-review campaign, 2026-11-29): the E7 trace-
      # policy carry adds 1 platform-uniform engine-core lib test
      # (the session-policy read-back seam the reset inherits).
      # MEASURED on the merged tree 403390b (Linux, --locked
      # --offline, this step's own awk, exit 0, zero failures,
      # the raw log archived in the campaign logs dir):
      # 1726 -> 1727 passed, ignored 2 and result lines 39
      # unchanged. Windows 1674 = the same +1 platform-uniform —
      # inference, to be confirmed by this candidate's CI run; a
      # mismatch is corrected from actuals, never by weakening a
      # test.
```

### Workflow lines 2050-2072 — X3 (project-review campaign, 2026-11-29): the E2+E6

```text
      # X3 (project-review campaign, 2026-11-29): the E2+E6
      # shell battery — MEASURED on the merged tree 7e89def
      # (Linux, --locked --offline, this step's own awk, exit 0,
      # zero failures, the raw log archived in the campaign logs
      # dir): 1727 -> 1734 passed and 39 -> 40 result lines
      # (+2 engine-shell lib tests for the persistent window
      # state, the NEW window_state binary's 5 tests + its result
      # line), ignored 2 unchanged. Windows 1681 = 1674 + the
      # same +7 platform-uniform — inference, to be confirmed by
      # this candidate's CI run.
      # AUDIT-5 corrective (project-review campaign, 2026-11-29):
      # G3's +17 engine-renderer lib tests ALSO run in this shard
      # (the main command is --workspace --exclude engine-slice,
      # which INCLUDES engine-renderer — the renderer's tests move
      # BOTH this shard and renderer-release; G2's own comment
      # records the precedent). f207baf moved only renderer-release
      # — the shard-enumeration miss (AUDIT-4's "check every
      # literal" applied without per-crate shard enumeration).
      # MEASURED on the merged tree f207baf (this step's own awk,
      # exit 0, zero failures, the raw log archived): 1734 -> 1751
      # Linux; non-Linux 1681 -> 1698 (the same +17
      # platform-uniform, inference pending CI). ignored 2 and
      # result lines 40 unchanged.
```

### Workflow lines 2073-2085 — G6 (project-review campaign, 2026-11-29): the R8

```text
      # G6 (project-review campaign, 2026-11-29): the R8
      # animation-admission battery — MEASURED on the merged tree
      # 54ecce7 (Linux, --locked --offline, this step's own awk,
      # exit 0, zero failures, the raw log archived in the
      # campaign logs dir): 1751 -> 1768 passed (the
      # engine-animation lib's owned-asset battery + refusal and
      # totality contracts, 21 -> 38), ignored 2 and result lines
      # 40 unchanged (the lib result line already existed). The
      # per-binary log diff proves this shard moved ONLY
      # engine-animation (shard enumeration per the AUDIT-5
      # lesson). non-Linux 1698 -> 1715 = the same +17
      # platform-uniform (pure-arithmetic tests, no cfg gates) —
      # inference, to be confirmed by this candidate's CI run.
```

### Workflow lines 2086-2101 — P4 (project-review campaign, 2026-11-29): the PERSIST-03

```text
      # P4 (project-review campaign, 2026-11-29): the PERSIST-03
      # frontier battery — MEASURED on the merged tree f34bfaa
      # (Linux, --locked --offline, this step's own awk, exit 0,
      # zero failures, the raw log archived in the campaign logs
      # dir): 1768 -> 1772 Linux (+4 the engine-persist lib's
      # frontier-segment witnesses: the shared-prefix stability,
      # the committed-then-canceled membership, the
      # file-disagreement reread, the ambiguous-window service),
      # ignored 2 and result lines 40 unchanged (lib-internal, no
      # new binaries). The per-binary log diff vs the G6-era main
      # log proves this shard moved ONLY engine-persist (743 ->
      # 747; shard enumeration per the AUDIT-5 lesson — the heavy
      # shard carries P4's pp_b4_frontiers binary). non-Linux
      # 1715 -> 1719 = the same +4 platform-uniform (pure
      # SQLite/file-fixture arithmetic, no cfg gates) —
      # inference, to be confirmed by this candidate's CI run.
```

### Workflow lines 2102-2115 — G5 (project-review campaign, 2026-11-29): the R2 color

```text
      # G5 (project-review campaign, 2026-11-29): the R2 color
      # and sampling contract battery — MEASURED on the merged
      # tree 53216d8 (Linux, --locked --offline, this step's own
      # awk, exit 0, zero failures, the raw log archived in the
      # campaign logs dir): 1772 -> 1786 passed and 40 -> 41
      # result lines (the NEW color_contract binary: 14 tests, 0
      # ignored — engine-renderer's integration battery, which
      # the main shard's workspace command carries alongside the
      # renderer-release shard per the AUDIT-5 shard-enumeration
      # lesson; the per-binary log diff vs the P4-tree main log
      # proves this shard moved ONLY the new binary). Ignored 2
      # unchanged. non-Linux 1719 -> 1733 = the same +14
      # platform-uniform (pure arithmetic) — inference, to be
      # confirmed by this candidate's CI run.
```

### Workflow lines 2116-2131 — G4 (project-review campaign, 2026-11-29): the R4

```text
      # G4 (project-review campaign, 2026-11-29): the R4
      # replaceable-scenes battery — MEASURED on the merged tree
      # bcc27bf (Linux, --locked --offline, this step's own awk,
      # exit 0, zero failures, the raw log archived in the
      # campaign logs dir): 1786 -> 1809 passed and 41 -> 42
      # result lines (the lib's 252 -> 264, the R4 generalized
      # tier's +12 in-file battery, plus the NEW
      # scene_replacement binary: 11 tests, 0 ignored — both
      # engine-renderer surfaces this shard's workspace command
      # carries alongside the renderer-release shard per the
      # AUDIT-5 shard-enumeration lesson; the per-binary log
      # diff vs the G5-tree main log proves this shard moved
      # ONLY those two surfaces). Ignored 2 unchanged. non-Linux
      # 1733 -> 1756 = the same +23 platform-uniform (pure
      # source-reading and arithmetic witnesses — no cfg gates)
      # — inference, to be confirmed by this candidate's CI run.
```

### Workflow lines 2132-2146 — S5 (project-review campaign, 2026-11-29): the SIM-04

```text
      # S5 (project-review campaign, 2026-11-29): the SIM-04
      # crossing-locality battery — MEASURED on the merged tree
      # e878bf6 (Linux, --locked --offline, this step's own awk,
      # exit 0, zero failures, the raw log archived in the
      # campaign logs dir): 1809 -> 1819 passed and 42 -> 43
      # result lines (the NEW spine_staged_class_operations
      # binary: 9 tests + the engine-core lib's +1 SIM-04 census
      # test, 448 -> 449 — engine-core lib tests are the main
      # shard's per the AUDIT-5 shard-enumeration lesson; the
      # per-binary log diff vs the G4-tree main log proves this
      # shard moved ONLY those two surfaces). Ignored 2
      # unchanged. non-Linux 1756 -> 1766 = the same +10
      # platform-uniform (pure arithmetic witnesses — no cfg
      # gates) — inference, to be confirmed by this candidate's
      # CI run.
```

### Workflow lines 2147-2157 — G7 (project-review campaign, 2026-11-29): the R7 sparse

```text
      # G7 (project-review campaign, 2026-11-29): the R7 sparse
      # submission battery — MEASURED on the merged tree 50c8fa3
      # (Linux, --locked --offline, this step's own awk, exit 0,
      # zero failures, the raw log archived in the campaign logs
      # dir): 1819 -> 1833 passed and 43 -> 44 result lines (the
      # NEW population_sparse binary: 14 tests, 0 ignored; engine
      # lib 449 and every other binary unmoved; the per-binary
      # log diff vs the s5-tree main log proves the shard moved
      # ONLY the new binary). Windows/non-Linux 1780 = the same
      # +14 platform-uniform — inference, to be confirmed by this
      # candidate's CI run.
```

### Workflow lines 2158-2170 — S6 (project-review campaign, 2026-11-29): the SIM-08

```text
      # S6 (project-review campaign, 2026-11-29): the SIM-08
      # coarse-oversized batteries — MEASURED on the merged tree
      # 64f35c3 (Linux, --locked --offline, this step's own awk,
      # exit 0, zero failures, the raw log archived in the
      # campaign logs dir): 1833 -> 1840 passed (the engine-core
      # lib's seven two-level-oversized witnesses: fanout,
      # second-level structure, canonical order, K-slope — on
      # both index sites; the per-binary log diff vs the g7-tree
      # main log proves the shard moved ONLY the engine-core lib
      # line 449 -> 456). Windows/non-Linux 1787 = the same +7
      # platform-uniform (pure arithmetic witnesses, no cfg
      # gates) — inference, to be confirmed by this candidate's
      # CI run.
```

### Workflow lines 2171-2180 — G8 (project-review campaign, 2026-11-29): the R10

```text
      # G8 (project-review campaign, 2026-11-29): the R10
      # resource-growth batteries — MEASURED on the final
      # combined tree 11366d1 (Linux, --locked --offline, this
      # step's own awk, exit 0, zero failures, raw log archived
      # in the campaign logs dir): the engine-renderer lib's
      # +10 (resource_growth model tests) and the NEW
      # resource_growth_witness binary (11 tests, +1 result
      # line). The per-binary log diff vs the s6-tree main log
      # proves the shard moved ONLY those two surfaces (with
      # S7's movement below in the same tree).
```

### Workflow lines 2181-2189 — S7 (project-review campaign, 2026-11-29): the E9

```text
      # S7 (project-review campaign, 2026-11-29): the E9
      # interpolation battery — MEASURED on the same final tree
      # 11366d1: the NEW engine-core integration binary
      # player_interpolation (12 tests, +1 result line; the
      # engine-core lib line UNCHANGED at 456/0/1). Together:
      # 1840 -> 1873 passed, 44 -> 46 result lines, ignored 2
      # unchanged. Windows/non-Linux 1820 = the same +33
      # platform-uniform (pure CPU witnesses, no cfg gates) —
      # inference, to be confirmed by this candidate's CI run.
```

### Workflow lines 2190-2202 — G9 (project-review campaign, 2026-11-29): the R11

```text
      # G9 (project-review campaign, 2026-11-29): the R11
      # indexed-geometry battery — MEASURED on the merged tree
      # 4720f6f (Linux, --locked --offline, this step's own
      # awk, exit 0, zero failures, the raw log archived in the
      # campaign logs dir): 1873 -> 1901 passed (the
      # engine-renderer lib's 274 -> 291: +10 scene_culling,
      # +6 scene_description, +1 lit_mesh; plus the NEW
      # indexed_culling_witness binary: 11 tests, +1 result
      # line; the per-binary log diff vs the g8s7-tree main log
      # proves the shard moved ONLY those two surfaces).
      # Windows/non-Linux 1848 = the same +28 platform-uniform
      # (pure CPU witnesses, no cfg gates) — inference, to be
      # confirmed by this candidate's CI run.
```

### Workflow lines 2203-2215 — G1 (project-review campaign, 2026-11-29): the R1+R3

```text
      # G1 (project-review campaign, 2026-11-29): the R1+R3
      # capture-publication battery — MEASURED on the merged tree
      # 136c8cc (Linux, --locked --offline, this step's own awk,
      # exit 0, zero failures, the raw log archived in the
      # campaign logs dir): 1901 -> 1914 passed (the NEW
      # capture_publication_witness binary: 13 tests, +1 result
      # line; the per-binary log diff vs the g9-tree main log
      # proves the shard moved ONLY that surface — the lib 291
      # and every other binary unmoved).
      # Windows/non-Linux 1861 = the same +13 platform-uniform
      # (a pure CPU source-reading + decision-table witness, no
      # cfg gates) — inference, to be confirmed by the exact-head
      # CI run.
```

### Workflow lines 2216-2227 — P5 PERSIST-05 (project-review campaign, 2026-11-29, THE

```text
      # P5 PERSIST-05 (project-review campaign, 2026-11-29, THE
      # LAST FINDING): the idempotent-ledger-publication battery
      # — MEASURED on the merged tree bca4c05 (Linux, --locked
      # --offline, this step's own awk, exit 0, zero failures):
      # 1914 -> 1935 passed (+21 in EXISTING binaries — the
      # engine-persist lib's cold-differential + convergence
      # arms and the witness additions inside the standing
      # binaries; NO new result lines, ignored 2 unchanged).
      # Windows/non-Linux 1882 = the same +21 platform-uniform
      # (pure persist-side tests, no cfg gates) — inference, to
      # be confirmed by this candidate's own push-triggered CI
      # run (the 82b94b7 discipline).
```

### Workflow lines 2228-2235 — G2 (project-review campaign, 2026-11-29): the R6 admission

```text
      # G2 (project-review campaign, 2026-11-29): the R6 admission
      # battery joins the shard — MEASURED on the merged tree 7d88941
      # (Linux, --locked --offline, this step's own awk, exit 0):
      # 1709 -> 1712 Linux (+3 the renderer lib transaction/slot
      # witnesses), result lines 38 and ignored 2 unchanged (the new
      # tests are lib-internal, no new binaries). Windows the
      # platform-uniform +3 inference (1658 -> 1661), to be confirmed
      # by the exact-head CI run.
```

### Workflow lines 2236-2241 — T01 (2026-11-28): the main-shard pins centralized the same

```text
      # T01 (2026-11-28): the main-shard pins centralized the same
      # way as the heavy shard's — the sibling defect here was the
      # echo printing a stale 33 while the gate enforced 34 (green
      # in run 46125284171 only because the actual IS 34; the
      # printed expectation was wrong, the same duplicate-literal
      # drift class).
```

### Workflow lines 2242-2245 — X3 (project-review campaign, 2026-11-29): 39 -> 40 main

```text
      # X3 (project-review campaign, 2026-11-29): 39 -> 40 main
      # result lines (the NEW window_state binary's line; MEASURED
      # at 7e89def — all three literals checked against the awk
      # actuals: passed 1734, ignored 2, results 40).
```

### Workflow lines 2246-2249 — G5 (project-review campaign, 2026-11-29): 40 -> 41 main

```text
      # G5 (project-review campaign, 2026-11-29): 40 -> 41 main
      # result lines (the NEW color_contract binary's line;
      # MEASURED at 53216d8 — all three literals checked against
      # the awk actuals: passed 1786, ignored 2, results 41).
```

### Workflow lines 2250-2253 — G4 (project-review campaign, 2026-11-29): 41 -> 42 main

```text
      # G4 (project-review campaign, 2026-11-29): 41 -> 42 main
      # result lines (the NEW scene_replacement binary's line;
      # MEASURED at bcc27bf — all three literals checked against
      # the awk actuals: passed 1809, ignored 2, results 42).
```

### Workflow lines 2254-2258 — S5 (project-review campaign, 2026-11-29): 42 -> 43 main

```text
      # S5 (project-review campaign, 2026-11-29): 42 -> 43 main
      # result lines (the NEW spine_staged_class_operations
      # binary's line; MEASURED at e878bf6 — all three literals
      # checked against the awk actuals: passed 1819, ignored 2,
      # results 43).
```

### Workflow lines 2259-2263 — G7 (project-review campaign, 2026-11-29): 43 -> 44 main

```text
      # G7 (project-review campaign, 2026-11-29): 43 -> 44 main
      # result lines (the NEW population_sparse binary's line;
      # MEASURED at 50c8fa3 — ALL literals checked against the
      # awk actuals per the AUDIT-4 lesson: passed 1833, ignored
      # 2, results 44).
```

### Workflow lines 2264-2273 — S6 (project-review campaign, 2026-11-29): 44 unchanged

```text
      # S6 (project-review campaign, 2026-11-29): 44 unchanged
      # (in-module engine-core lib tests only, no new binaries);
      # MEASURED at 64f35c3 — ALL literals checked against the
      # awk actuals: passed 1840, ignored 2, results 44.
      # G8+S7 (project-review campaign, 2026-11-29): 44 -> 46
      # main result lines (the NEW resource_growth_witness and
      # player_interpolation binaries' lines); MEASURED at the
      # final combined tree 11366d1 — ALL literals checked
      # against the awk actuals: passed 1873, ignored 2,
      # results 46.
```

### Workflow lines 2274-2278 — G9 (project-review campaign, 2026-11-29): 46 -> 47 main

```text
      # G9 (project-review campaign, 2026-11-29): 46 -> 47 main
      # result lines (the NEW indexed_culling_witness binary's
      # line); MEASURED at the merged tree 4720f6f — ALL
      # literals checked against the awk actuals: passed 1901,
      # ignored 2, results 47.
```

### Workflow lines 2279-2283 — G1 (project-review campaign, 2026-11-29): 47 -> 48 main

```text
      # G1 (project-review campaign, 2026-11-29): 47 -> 48 main
      # result lines (the NEW capture_publication_witness
      # binary's line); MEASURED at the merged tree 136c8cc —
      # ALL literals checked against the awk actuals: passed
      # 1914, ignored 2, results 48.
```

### Workflow lines 2284-2301 — (bc9, the per-crate sharding) SHARD CORE — engine-core +

```text
      # (bc9, the per-crate sharding) SHARD CORE — engine-core +
      # engine-animation + engine-shell, DEFAULT features: the exact
      # crate subset of the superseded aggregate command, with the
      # feature set verified identical per crate (engine-core and
      # engine-animation carry NO features at all; engine-shell's
      # dependency graph reaches neither engine-persist nor any
      # feature it could unify — cargo tree verified; and the
      # per-binary result lines MEASURED byte-identical between the
      # aggregate --workspace run and this -p form at the base tree
      # f2b5a94). Pin MEASURED at f2b5a94 (Linux, --locked
      # --offline, this step's own awk, exit 0, zero failures, the
      # raw log archived in the campaign logs dir): 679 passed /
      # 2 ignored / 25 result lines. Non-Linux inference: the
      # SAME values — grep-verified ZERO cfg-gated tests in all
      # three crates (engine-shell's cfg(target_os = "linux")
      # resident_set_kib helper is production code, not a test); to
      # be confirmed by this candidate's own CI run; a mismatch is
      # corrected from actuals, never by weakening a test.
```

### Workflow lines 2302-2334 — (bc10, 2026-11-29, the owner-directed macOS sharding) THE

```text
      # (bc10, 2026-11-29, the owner-directed macOS sharding) THE
      # macOS LEG of this shard runs engine-core + engine-animation
      # ONLY. The SDL constraint the macos-arm64 job documents at its
      # shell steps (vendored SDL's Apple-only assert that every
      # video (re)init in a process happens on the thread that first
      # initialized SDL, while the libtest harness runs each test on
      # a fresh thread) means engine-shell's integration binaries
      # cannot run under the default harness on macOS (run
      # 39510757458, signal 6) — they keep executing one-test-per-
      # process in the macos-arm64 job (the E4 discovery loop), and
      # the shell's LIBRARY battery keeps its own macos-arm64 step;
      # both stay byte-identical there. engine-shell was NEVER part
      # of the macOS battery this shard's macos-15 entry replaces
      # (the superseded macos workspace command was --workspace
      # --exclude engine-shell), so this is a pure placement move —
      # ZERO coverage loss, ZERO duplication, the same tests on the
      # same runner. macOS pin MEASURED on the dev pod at this tree
      # (Linux, --locked --offline, this step's own awk, exit 0,
      # zero failures, the raw log archived as bc10-core-anim.log in
      # the campaign logs dir): 626 passed / 1 ignored / 18 result
      # lines for exactly `cargo test -p engine-core -p
      # engine-animation`; the decomposition control re-measured in
      # the same session (bc10-shell.log): engine-shell alone =
      # 53 / 1 / 7, and 626+53 / 1+1 / 18+7 = the full-shard Linux
      # pin 679/2/25. macOS inference: the SAME 626/1/18 values —
      # grep-verified ZERO cfg(unix/windows/target_os)-gated tests
      # in engine-core and engine-animation (both crates
      # featureless, so the workspace feature unification of the
      # superseded macOS command is a no-op for them), and every one
      # of these tests ran green on macOS through the superseded
      # workspace step at the base tree (run 46308852852). To be
      # confirmed by this candidate's own CI run; a mismatch is
      # corrected from actuals, never by weakening a test.
```

## The heavy-shard narrative

1138 comment lines (workflow lines 3267–4404 at `98ce99c`), moved
2026-12-05. They lived in the `heavy-shard` job, immediately after the
`Workspace inventory guard` step's run block and immediately before the
step `- name: Tests (heavy shard g1 — lib/bins/doc-tests + 49 integration
binaries)` — every block below maps to that site. The register's audit-head
envelope is 3070–4194 at `5c9d9d9`. The blocks are in original order; each
heading carries the block's original workflow line range.

### Workflow lines 3267-3319 — (CI-C2 F2) The heavy-shard battery and its exact-count gates.

```text
      # (CI-C2 F2) The heavy-shard battery and its exact-count gates.
      # Expected executed totals (established at the accepted CI-C1
      # baseline from real inventories — locally executed AND parsed
      # from run 42934990684): 442 Linux / 441 Windows passed, 3
      # ignored, 44 cargo test-result lines (the slice lib + bin +
      # the 42 integration binaries + the doc section) — UNCHANGED at
      # the integrated Stage 6 tree (engine-slice untouched by the
      # A/B lines; locally re-executed at the integrated tree).
      # RECOMPUTED at the C5c completion-crossing-recognition branch
      # (the new-main f3f03bb + the six platform-uniform
      # crossing::c5c_reader_tests): 448 Linux MEASURED with this
      # shard's own command (448 passed / 0 failed / 3 ignored / 44
      # result lines, the workflow's own awk); 447 Windows = the
      # prior 441 + the same six platform-uniform tests (no cfg
      # gates). UNCHANGED through C5d, B-R1a4, and the F-01 audit
      # hardening; RECOMPUTED at the audit-F-07 persistence-throughput
      # branch (the main 3d43075 + the six platform-uniform
      # audit_f07_persistence benchmark suites): 454 Linux MEASURED
      # with this shard's own command (454 passed / 0 failed / 3
      # ignored / 45 result lines — the new integration binary adds
      # one result line); 453 Windows = the prior 447 + the same six
      # platform-uniform tests (no cfg gates); the audit-C F-02
      # package adds one further cross-platform geometry-equivalence
      # test (455 / 454 at the final consolidated tree). RECOMPUTED at
      # the post-audit-remediation F-09 branch
      # (s6-remediation-c-renderer-docs from main a4fe0ec: the --fps 0
      # CLI refusal + the presentation-limitation classification):
      # 466 Linux MEASURED with this shard's own command
      # (466 passed / 0 failed / 3 ignored / 46 result lines, the
      # workflow's own awk — the four parse_fps unit tests in the bin
      # target's already-counted result line + the five
      # presentation_limitation_line unit tests in the lib target's
      # already-counted result line + the new two-test
      # cli_fps_rejection integration binary, +1 result line); 465
      # Windows = the prior 454 + the same eleven platform-uniform
      # tests (no cfg gates). Together
      # with the main shard's 955 / 904 (the F-14 five engine-persist
      # lib tests on the audit-cycle 950 / 899) these sum to the
      # remediation-integration battery (1422 / 1370 expected; every
      # count re-MEASURED at this integrated tree before the commit).
      # The branch provenance: the F-11 branch recomputed 456 / 455
      # (the §6a deterministic queue-ordering proof, ONE
      # platform-uniform test added to the audit_f07_persistence
      # binary, no cfg gates — MEASURED with this shard's own command
      # at that tree); the F-09 branch recomputed 466 / 465 with the
      # 46-line gate (the eleven CLI/presentation tests + the new
      # cli_fps_rejection integration binary); the INTEGRATED pins
      # below carry the measurement at THIS tree (the composed
      # expectation 467 / 466 with 46 result lines). MAINTENANCE
      # OBLIGATION:
      # legitimate new tests require updating these pins in the same
      # change. A shard that unexpectedly executes no tests fails
      # here — compilation success is never counted as coverage.
```

### Workflow lines 3320-3335 — (bc11 SUPERSESSION, 2026-11-29) The aggregate pin the history

```text
      # (bc11 SUPERSESSION, 2026-11-29) The aggregate pin the history
      # chain below culminates in — 858 passed / 68 ignored / 91 result
      # lines, the P5-era pin at bca4c05, platform-uniform (expected=858 /
      # non-Linux 858) and confirmed by run 46313263182 (heavy-win 9m5s,
      # the Tests step 516s — the owner's sharding ask) — is SUPERSEDED
      # here by the three per-group pins in the steps below. The chain is
      # preserved verbatim (the bc1/bc9 discipline: provenance history is
      # never lost at a restructure); every count it records was the
      # AGGREGATE over exactly what the three groups now pin separately.
      # The control, MEASURED at this restructure's base a7fbbb0 on the
      # dev pod (Linux, --locked --offline, the workflow's own awk, the
      # raw logs archived in the campaign logs dir): the three groups'
      # Linux pins sum to EXACTLY 858 / 68 / 91, and
      # scripts/ci-count-gate-selftest.sh enforces that sum (the bc11
      # decomposition control, the bc9 precedent) — a group pin can no
      # longer move without its siblings reconciling.
```

### Workflow lines 3336-3342 — Cycle 2 (2026-11-16, C2-P1-R2 closeout): adds the connected

```text
      # Cycle 2 (2026-11-16, C2-P1-R2 closeout): adds the connected
      # live-frame route regression to the playable_world binary
      # (27 platform-uniform tests total). Linux 494/4/50 MEASURED
      # at the closeout-merged tree with this step's own awk;
      # Windows 493 = 466 + the same 27 (inference, confirmed by
      # this candidate run — a mismatch is corrected from actuals,
      # never by weakening a test).
```

### Workflow lines 3343-3351 — Orientation corrective (2026-11-17): +1 engine-slice lib

```text
      # Orientation corrective (2026-11-17): +1 engine-slice lib
      # test (the A3 projection-orientation regression,
      # platform-uniform) and the new render_orientation
      # integration binary (one #[ignore]d lavapipe smoke — the
      # same class as render_overflow: executed by the ENFORCED
      # Linux step, ignored in the plain run). Linux 495/5/51
      # MEASURED at the corrective candidate with this step's own
      # awk; Windows 494 = the prior 493 + the same 1 passed (the
      # ignored test and the result line are platform-uniform).
```

### Workflow lines 3352-3362 — Post-orientation hardening (2026-11-17): +3 platform-uniform

```text
      # Post-orientation hardening (2026-11-17): +3 platform-uniform
      # tests (the H2 mouse-look direction regressions: the
      # engine-slice lib free-flight mapping unit, the
      # player_movement real-mapping/driver test, and the
      # playable_world advance_frame test). The H4/H5 capture
      # lifecycle proof merged INTO the existing render_orientation
      # test (SDL's main-thread rule: one SDL-initializing test per
      # binary), so the ignored count and result lines are
      # unchanged. Linux 498/5/51 MEASURED at the hardening
      # candidate with this step's own awk; Windows 497 = the prior
      # 494 + the same 3.
```

### Workflow lines 3363-3371 — Cycle 3 (a0d3f93): Linux 512/6/53 MEASURED at the

```text
      # Cycle 3 (a0d3f93): Linux 512/6/53 MEASURED at the
      # integrated candidate — the deltas over 498/5/51: the
      # combat_world battery (F, +12 passed +1 line at its tree)
      # + the scene-separation battery (D, +2 passed +1
      # lavapipe-gated ignored +1 line). Windows 511 = the prior
      # 497 + F's 14 platform-uniform — MEASURED by this candidate
      # run (the 513 inference was corrected from actuals: one of
      # D's +2 does not pass on Windows; never by weakening a
      # test).
```

### Workflow lines 3372-3376 — Cycle 3.1 (e24ac9b): Linux 517/6/53 MEASURED at the

```text
      # Cycle 3.1 (e24ac9b): Linux 517/6/53 MEASURED at the
      # corrective candidate (the encounter-lifecycle battery adds 3
      # combat_world tests — the five regression classes). Windows
      # 516 = the prior 513 + the same 3 (platform-uniform
      # inference — this run confirms it).
```

### Workflow lines 3377-3385 — Cycle 4 (8c7164a): Linux 521/6/53 MEASURED at the integrated

```text
      # Cycle 4 (8c7164a): Linux 521/6/53 MEASURED at the integrated
      # tree with this step's own awk (E's capability-E Phase-0 adds
      # 4 engine-slice lib tests — the perf-sweep battery;
      # platform-uniform, no new result lines; the local integration
      # gates at 8c7164a: main 1052/2/31 unchanged, heavy 521/6/53,
      # zero failures, every selftest pin byte-identical —
      # /var/tmp/s7-cycle4-targets/int-gates-run1.log). Windows 520 =
      # the prior 516 + the same 4 (platform-uniform inference — the
      # candidate CI run confirms it).
```

### Workflow lines 3386-3393 — Cycle 4 batch 4 (the D merge): Linux+Windows 533/6/54 MEASURED

```text
      # Cycle 4 batch 4 (the D merge): Linux+Windows 533/6/54 MEASURED
      # at the integrated tree with this step's own awk (D's
      # capability-D interim adds the encounter_world integration
      # binary — 12 passed, platform-uniform, +1 result line; the
      # local integration gates: main 1073/2/31 unchanged, heavy
      # 533/6/54, zero failures, every selftest pin byte-identical —
      # /var/tmp/s7-cycle4-targets/int-gates-run4.log; the prior pin
      # 521/6/53 preserved in the comment chain above).
```

### Workflow lines 3394-3401 — Cycle 4 batch 5 (the F merge e7d5d8e): Linux+Windows 535/6/54

```text
      # Cycle 4 batch 5 (the F merge e7d5d8e): Linux+Windows 535/6/54
      # MEASURED at the integrated tree with this step's own awk (F's
      # capability-F adds 2 combat_world tests — the health_bar helper
      # + the overlay_ascii sanitizer; platform-uniform, no new result
      # lines; the local integration gates: main 1073/2/31 unchanged,
      # heavy 535/6/54, zero failures, every selftest pin
      # byte-identical — /var/tmp/s7-cycle4-targets/int-gates-run5.log;
      # the prior pin 533/6/54 preserved above).
```

### Workflow lines 3402-3410 — Cycle 4 batch 6 (the E-Phase-1 merge e885b02): Linux+Windows

```text
      # Cycle 4 batch 6 (the E-Phase-1 merge e885b02): Linux+Windows
      # 539/6/54 MEASURED at the integrated tree with this step's own
      # awk (E's capability-E Phase-1 adds 4 engine-slice lib tests —
      # the k-of-N cell semantic proofs + the strengthened contract
      # assertions; platform-uniform, no new result lines; the local
      # integration gates: main 1073/2/31 unchanged, heavy 539/6/54,
      # zero failures, every selftest pin byte-identical —
      # /var/tmp/s7-cycle4-targets/int-gates-run6.log; the prior pin
      # 535/6/54 preserved above).
```

### Workflow lines 3411-3419 — Cycle 4 batch 7 (the D-follow-up merge b129c9a): Linux+Windows

```text
      # Cycle 4 batch 7 (the D-follow-up merge b129c9a): Linux+Windows
      # 545/6/54 MEASURED at the integrated tree with this step's own
      # awk (D's follow-up increment grows the encounter_world battery
      # 12 -> 18 within its existing result line — the weapons-wiring
      # + wave-staging tests; platform-uniform; the local integration
      # gates: main 1073/2/31 unchanged, heavy 545/6/54, zero
      # failures, every selftest pin byte-identical —
      # /var/tmp/s7-cycle4-targets/int-gates-run7.log; the prior pin
      # 539/6/54 preserved above).
```

### Workflow lines 3420-3428 — Cycle 4 batch 9 (the rotated-cover merge 002b0b7): Linux+Windows

```text
      # Cycle 4 batch 9 (the rotated-cover merge 002b0b7): Linux+Windows
      # 549/6/54 MEASURED at the integrated tree with this step's own
      # awk (D's rotated-cover increment grows the encounter_world
      # battery 18 -> 22 within its existing result line — the cover
      # discriminator + protective-effect tests; platform-uniform; the
      # local integration gates: main 1096/2/31 unchanged, heavy
      # 549/6/54, zero failures, every selftest pin byte-identical —
      # /var/tmp/s7-cycle4-targets/int-gates-run9.log; the prior pin
      # 545/6/54 preserved above).
```

### Workflow lines 3429-3435 — Cycle 4 corrective combined (c58eecf): Linux 553/6/54 MEASURED

```text
      # Cycle 4 corrective combined (c58eecf): Linux 553/6/54 MEASURED
      # at the combined tip (C4-R2/R3's encounter corrective grows the
      # encounter_world battery 22 -> 26 within its existing result
      # line — the dormant-wave + zero-adversary regressions;
      # platform-uniform; the combined gates: heavy 553/6/54 + zero
      # failures + every selftest pin byte-identical per
      # int-gates-run11.log; Windows 552 = the prior 548 + the same 4).
```

### Workflow lines 3436-3449 — Cycle 5 Codex handoff (7144f4bd, 2026-11-20): Linux 565/7/55

```text
      # Cycle 5 Codex handoff (7144f4bd, 2026-11-20): Linux 565/7/55
      # MEASURED at the candidate with this step's own awk (Codex's
      # presentation work adds 12 platform-uniform passed tests — the
      # encounter_frame lib pair one_spread_trigger_plays_one_fire... +
      # shoulder_view_centers_real_contact..., the 6-test
      # encounter_visuals::tests battery, and the 4-test typed-event
      # encounter_world growth 26 -> 30 — plus the NEW
      # tests/render_encounter.rs integration binary carrying ONE
      # #[ignore]d Vulkan framebuffer regression
      # (encounter_camera_weapons_cover_and_resize_reach_pixels, the
      # render_orientation/render_overflow lavapipe class): +12
      # passed, +1 ignored, +1 result line; local verification per
      # the C CI-counts delivery; Windows 564 = the prior 552 + the
      # same 12, platform-uniform).
```

### Workflow lines 3450-3460 — Perf batch 2 corrections (perf-batch2-demo-loops, 2026-11-21):

```text
      # Perf batch 2 corrections (perf-batch2-demo-loops, 2026-11-21):
      # +1 combat_world test platform-uniform — the fire-line cache
      # consistency regression (the review's P1: the public marker
      # path through log_public now routes through the centralized
      # helper, and the regression pins every write path plus the
      # reset). Windows 565/7/55 MEASURED locally with this step's
      # own counting (cargo exit 0, zero non-ok lines); Linux 566 =
      # the prior 565 + the same 1, platform-uniform, confirmed by
      # this candidate's own run; result lines unchanged (the same
      # combat_world binary). The main shard is untouched (every
      # batch-2 change is engine-slice).
```

### Workflow lines 3461-3461 — Audit fixes add three platform-uniform tests in existing binaries

```text
      # Audit fixes add three platform-uniform tests in existing binaries (Windows 568/7/55 measured locally).
```

### Workflow lines 3462-3463 — Cycle 6-A adds one separate ignored graphical test binary,

```text
      # Cycle 6-A adds one separate ignored graphical test binary,
      # executed in the Linux Vulkan step: +1 ignored / +1 result line.
```

### Workflow lines 3464-3464 — Cycle 6-B: full-route camera pin plus one ignored capture binary.

```text
      # Cycle 6-B: full-route camera pin plus one ignored capture binary.
```

### Workflow lines 3465-3469 — Cycle 6-E implementation: the new tests/render_instanced.rs

```text
      # Cycle 6-E implementation: the new tests/render_instanced.rs
      # binary carries ONE #[ignore]d lavapipe gate (the N-vs-1
      # pixel-equivalence + draw-call + allocation pins, executed
      # by the dedicated Linux Vulkan step): +1 ignored / +1
      # result line, passed counts unchanged.
```

### Workflow lines 3470-3487 — Cycle 6-E ladder package 3 (corner-scene population,

```text
      # Cycle 6-E ladder package 3 (corner-scene population,
      # 2026-11-23): the new engine-slice corner_population
      # module's six-test placement battery (counts/heights/
      # scales/turns, sidewalk-or-crosswalk membership, the lane
      # and clearance rules, camera-route clearance, overlap
      # freedom, the packed-bytes FNV pin) grows the lib binary's
      # passed count within its existing result line, and the
      # SECOND #[ignore]d render_instanced gate (the full
      # 24-NPC + 2-vehicle table's N-vs-1) adds +1 ignored
      # (10 -> 11), result lines unchanged (the same binary —
      # its two SDL tests serialize on the sdl_lock pattern, so
      # this step's command is unchanged). Linux 576/11/58
      # MEASURED locally with this step's own awk; Windows 575
      # = the prior 569 + the same 6, platform-uniform (the
      # battery's pins are margin-based comparisons; the byte
      # pin is pure-IEEE packing — to be confirmed by this
      # candidate's CI run; a mismatch is corrected from
      # actuals, never by weakening a test).
```

### Workflow lines 3488-3497 — Cycle 6-E2 indirect draws (2026-11-23): the THIRD

```text
      # Cycle 6-E2 indirect draws (2026-11-23): the THIRD
      # #[ignore]d render_instanced gate (the indirect
      # submission's three-way byte-equality with the direct
      # and per-object paths, the one-time command-buffer
      # allocation pin, the oracle wall through the indirect
      # submission) adds +1 ignored (11 -> 12) in the same
      # binary, passed counts and result lines unchanged.
      # Linux 576/12/58 MEASURED locally with this step's own
      # awk; Windows 575/12/58 = the same platform-uniform +1
      # ignored.
```

### Workflow lines 3498-3506 — Cycle 6-F: the new tests/render_shadows.rs binary carries ONE

```text
      # Cycle 6-F: the new tests/render_shadows.rs binary carries ONE
      # #[ignore]d lavapipe gate (the map known-answer + the pixel
      # oracles, executed by the dedicated Linux Vulkan step): +1
      # ignored / +1 result line, passed counts unchanged. The
      # combined tree carries BOTH new binaries and ALL gate
      # additions: ignored 9 -> 13 (the three render_instanced
      # gates + the render_shadows gate), result lines 57 -> 59;
      # passed counts stay the population package's (6-F adds no
      # engine-slice test).
```

### Workflow lines 3507-3517 — Era 1 package 1 (free-look, 2026-11-23): the corner_demo

```text
      # Era 1 package 1 (free-look, 2026-11-23): the corner_demo
      # camera battery grows the lib binary's passed count by 6
      # platform-uniform tests (the route-entry matrix identity,
      # the world-AABB/eye-band clamp, the Stage-2-speed movement
      # along the camera basis, the runaway-input clamp, the
      # shared look-mapping composition, the pitch pin) within
      # its existing result line. Linux 582/13/59 MEASURED
      # locally with this step's own awk; Windows 581 = the
      # prior 575 + the same 6 (platform-uniform — pure f32
      # arithmetic and struct equality, no cfg gates); ignored
      # and result lines unchanged.
```

### Workflow lines 3518-3526 — Era 1 corrective/allocations-geometry-gates run 3

```text
      # Era 1 corrective/allocations-geometry-gates run 3
      # (2026-11-24, findings 14+15): +5 NON-ignored CPU
      # self-checks in the existing render_shadows binary (the
      # comparator's NaN/out-of-range/damaged-depth rejection and
      # the PCF boundary's unexposed-axis/diagonal discipline —
      # pure CPU, headless, executed in THIS shard's plain run).
      # Linux 587/17/62 MEASURED locally with this step's own
      # awk; Windows 586 = 581 + the same 5. No ignored or
      # result-line changes.
```

### Workflow lines 3527-3530 — Run 4 (findings 16+17+18): +1 non-ignored CPU test in

```text
      # Run 4 (findings 16+17+18): +1 non-ignored CPU test in
      # render_post (the slice-side tonemap/bright-pass edge
      # cases) — 587 -> 588 Linux MEASURED locally (Windows 587
      # = 586 + 1).
```

### Workflow lines 3531-3538 — Run 5 (finding 19): NO count change — the near/far

```text
      # Run 5 (finding 19): NO count change — the near/far
      # oblique wet-coverage bands extend the EXISTING
      # #[ignore]d render_reflection gate (its result line and
      # ignored count unchanged; the bands run only under the
      # enforced Linux Vulkan step below, where the
      # reflection-gates run measured them at 2619 far + 5551
      # near known-answer pixels, 2594 of them self-
      # discriminating against an EQUAL rejection).
```

### Workflow lines 3539-3555 — Run 6 (2026-11-24, the ~15:00 re-check cycle's package,

```text
      # Run 6 (2026-11-24, the ~15:00 re-check cycle's package,
      # corrective/shadow-comparator-coverage): NO count change —
      # the five run-3 CPU self-checks were VACUOUS (they never
      # invoked the comparator or the gate's anchor enumeration;
      # they asserted arithmetic facts about constants they
      # constructed) and are replaced IN PLACE by real negative
      # controls (the same five names, the same result line):
      # compare_map fed a CPU-synthesized map with NaN in every
      # texel of every class (mismatches == compared — the
      # original NaN-passes-through defect reports 0 and fails),
      # above-ceiling and below-zero plants (exactly 2), and a
      # wrong-but-in-range half-depth at a deep-interior ground
      # texel (exactly 1); the PCF gate's anchor enumeration
      # factored to pcf_reachable_anchors (the gate calls it)
      # and exercised by the two boundary tests. Linux
      # 588/27/62 MEASURED locally with this step's own awk;
      # Windows 587/27 unchanged (platform-uniform — pure CPU).
```

### Workflow lines 3556-3584 — Run 7 (2026-11-24, the next re-check cycle's package,

```text
      # Run 7 (2026-11-24, the next re-check cycle's package,
      # corrective/wet-fallback-recreate-coverage): NO count
      # change — finding 4's check distributes create/render/
      # RESIZE/capture over post-only, wet-only, and combined
      # cells; the post-only cell already resized at both
      # fallbacks (render_post's lifecycle gate) but the
      # wet-only cells never recreated and the combined cell
      # recreated only at the negotiated format — no gate
      # anywhere exercised a WET-TARGET REBUILD at a forced
      # fallback (wet targets are prepared lazily only when a
      # wet camera is supplied, so the post cells' fallback
      # resizes never built one; a rebuild regressing to a D32
      # assumption is finding 4's own defect class). The
      # existing wet depth-format gate is EXTENDED IN PLACE
      # (same name, same result line): per fallback [D24_S8,
      # D16] — wet-only render+capture at 256; resize to 264
      # (recreated, the reported format STILL the forced name);
      # the wet-redrew differential (34848 lower-half pixels,
      # the whole half at this pose); warmed constancy +
      # byte-identical repeats; then the COMBINED (post+wet)
      # cell with a second resize to 272 and both layer
      # differentials (post 73984 = every pixel; wet 36251) —
      # all under ValidationPreference::On with
      # validation_active asserted. Executed by the unchanged
      # reflection-gates Linux Vulkan step below. Linux
      # 588/27/62 MEASURED locally with this step's own awk;
      # Windows 587/27 unchanged (the gate runs only in the
      # Linux Vulkan step; the plain-run counts are
      # platform-uniform).
```

### Workflow lines 3585-3606 — ERA 2 PACKAGE 1 (2026-11-24): stage 3 (16ec1a5) grows the

```text
      # ERA 2 PACKAGE 1 (2026-11-24): stage 3 (16ec1a5) grows the
      # engine-slice lib battery +3 (the corner_population
      # module's phase pin, the determinism/period pin, the
      # digest pins — within the existing lib result line):
      # 588 + 3 = 591 Linux, 587 + 3 = 590 Windows, ignored 28
      # and result lines 62 UNCHANGED. MEASURED with this step's
      # own awk AND by CI run 45478600773 (591/28/62 Linux,
      # 590/28/62 Windows — the run red ONLY on the then-stale
      # 588/587 pins, every test passing; the earlier runs
      # 45472428113 and 45471375791 measured the same deltas at
      # the stage-3 and stage-2c+4a tips). STAGE 5 (the gates +
      # this reconciliation): +3 IGNORED, passed counts and
      # result lines unchanged — three new #[ignore]d lavapipe
      # gates in EXISTING binaries (render_instanced's
      # skinned_pose_matches_the_cpu_oracle and
      # animated_population_matches_per_object_pixels;
      # render_shadows's populated_shadow_map_matches_the_
      # raycaster; the full-table gate's animated regime EXTENDS
      # an existing test, no count): ignored 28 -> 31 (the
      # binaries' own lines: render_instanced 4 -> 6 ignored,
      # render_shadows 3 -> 4). 591/31/62 MEASURED with this
      # step's own awk on the stage-5 tree, zero failures.
```

### Workflow lines 3607-3627 — ERA 2 PACKAGE A PART 4 (the rendering bridge,

```text
      # ERA 2 PACKAGE A PART 4 (the rendering bridge,
      # 2026-11-25, PR era2/npc-ai-rendering-bridge): the
      # corner_routes module lands its 8-test battery (the
      # WIP commit's own count, restructured in place: the
      # route construction + tag pins, the population
      # construction pin with the waiter byte-identity proof,
      # the construction determinism over every field, the
      # sweep battery's measured margins, the 663-frame
      # locomotion campaign (double-run + digest pins +
      # pairwise clearance), the instances/into forms, the
      # phase-column byte-compatibility, and the pose-FNV
      # pins) within the existing lib result line: 591 + 8 =
      # 599 Linux MEASURED with this step's own awk on the
      # package tree; Windows 590 + 8 = 598 = the same
      # platform-uniform delta (pure f32 arithmetic and struct
      # equality, no cfg gates, no Vulkan — to be confirmed by
      # this candidate's CI run; a mismatch is corrected from
      # actuals, never by weakening a test). Ignored 31 and
      # result lines 62 UNCHANGED (the three re-pinned
      # render_instanced gates extend in place; no new
      # binaries).
```

### Workflow lines 3628-3645 — ERA 2 PACKAGE A PART 5 (the composed gates,

```text
      # ERA 2 PACKAGE A PART 5 (the composed gates,
      # 2026-11-25, PR era2/npc-ai-composed-gates): the
      # corner_behavior module's 4-test lib battery (the
      # schedule pins, the composed campaign double-run with
      # the digest pins and the 99-wake cadence-arithmetic
      # pin, the seam's known answers on the real function,
      # the arrival mirror + the composed pairwise clearance)
      # within the existing lib result line: 599 + 4 = 603
      # Linux MEASURED with this step's own awk on the package
      # tree; Windows 598 + 4 = 602 = the same platform-uniform
      # delta (pure spine/IEEE arithmetic, no cfg gates, no
      # Vulkan — to be confirmed by this candidate's CI run).
      # The NEW #[ignore]d render_instanced gate
      # (composed_population_matches_per_object_pixels — the
      # composed N-vs-1 byte equality + the allocation-counting
      # gate with the spine-churn attribution clause) adds +1
      # ignored: 31 -> 32, result lines unchanged (the same
      # binary).
```

### Workflow lines 3646-3663 — ERA 2 PACKAGE A PART 6 (the measurement surface,

```text
      # ERA 2 PACKAGE A PART 6 (the measurement surface,
      # 2026-11-25, PR era2/npc-ai-measurement-surface): the
      # behavior_measurement module's 5-test lib battery (the
      # matrix workload's double-run + the baked stream-digest
      # pin, the witness census digest pin with the tier-gating
      # known answer, the activation re-arm arithmetic, the skip
      # conservation with the exact executed/re-arm-tail counts,
      # the memory accounting's monotonicity and component sums)
      # within the existing lib result line: 603 + 5 = 608 Linux
      # MEASURED with this step's own awk on the package tree;
      # Windows 602 + 5 = 607 = the same platform-uniform delta
      # (pure spine/IEEE arithmetic, no cfg gates, no Vulkan — to
      # be confirmed by this candidate's CI run; a mismatch is
      # corrected from actuals, never by weakening a test).
      # Ignored 32 and result lines 62 UNCHANGED (lib tests only,
      # no new binaries; the benchmark flag is test-free harness
      # code).
      #
```

### Workflow lines 3664-3688 — Era 2 package A part 7 (the capture-lane gates,

```text
      # Era 2 package A part 7 (the capture-lane gates,
      # 2026-11-25, PR era2/npc-ai-capture-lane):
      # +10 platform-uniform passed (the npc_memory_lane lib
      # battery's three — the codec round-trip/refusal, the
      # tag-collision proof, the population layout with the
      # measured adjacency minimums; and the new
      # tests/npc_memory_lane.rs binary's seven — the driven
      # census known answers, the I2 dormant gate, the held
      # lane, the byte-identical rebuild with the C2 duplicate,
      # the composed pending-until-classified reputation, the
      # real pipeline ride with the dropped-ack fault and the
      # recovery read, and the S6 fuzz gate — 2x200 seeded ops
      # over the real spine/census/CommitPipeline, the per-op
      # conservations, the C1 rebuild checks, the C2 faults, the
      # independent oracle, and the double-run byte-identity;
      # NO #[ignore] — 310 ms measured on the pod, tmpfs-backed
      # temp dirs). Ignored 33 UNCHANGED (no new ignored gates);
      # result lines 62 -> 63 (the new binary). 608 + 10 = 618
      # Linux MEASURED with this step's own awk on the package
      # tree; Windows 607 + 10 = 617 = the same platform-uniform
      # delta (the tests are std-fs + spine + pipeline
      # arithmetic, no cfg gates, no Vulkan; to be confirmed by
      # this candidate's CI run — a mismatch is corrected from
      # actuals, never by weakening a test).
      #
```

### Workflow lines 3689-3709 — Era 2 package A part 8 (the composed-crowd camera

```text
      # Era 2 package A part 8 (the composed-crowd camera
      # crossing, 2026-11-25, PR era2/npc-ai-composed-crowd,
      # stacked on the part-7 tip): the two TEMPORAL CAMERA GATES
      # as platform-uniform lib tests (corner_routes'
      # full_crossings_clear_the_camera_on_the_shared_clock — the
      # plain crowd's 1280-step window against the camera's
      # same-frame position under the demo's own warmup-lead
      # pairing, the measured minimum 1.8529123 at step 178 and
      # both crossers' line-crossing steps pinned; and
      # corner_behavior's composed_crossings_clear_the_camera_
      # on_the_shared_clock — the composed campaign's 663 ticks
      # against the same pairing, measuring the PLAIN gate's own
      # minimum as its cross-check): 618 + 2 = 620 Linux
      # MEASURED with this step's own awk on the package tree;
      # Windows 617 + 2 = 619 = the same platform-uniform delta
      # (pure spine/IEEE arithmetic + the route_poses f32 lerp,
      # no cfg gates, no Vulkan — to be confirmed by this
      # candidate's CI run; a mismatch is corrected from
      # actuals, never by weakening a test). Ignored 33 and
      # result lines 63 UNCHANGED (lib tests only, no new
      # binaries; the demo wiring is route-agnostic).
```

### Workflow lines 3710-3731 — ERA 2 PACKAGE C stage 4+5 (2026-11-25, this commit —

```text
      # ERA 2 PACKAGE C stage 4+5 (2026-11-25, this commit —
      # the demo layer + the weather gates): +4 platform-uniform
      # engine-slice lib tests (corner_weather: the campaign
      # digest pin 2833298087568370423 with the double-run, the
      # census conservation over the layer's WHOLE lifetime
      # including the warm start, the billboard-turn known
      # answers, the tint endpoints) and the NEW
      # tests/render_weather.rs binary (+1 normal test — the
      # packer's typed capacity refusal; +5 #[ignore]d lavapipe
      # gates — the ink-count, the warmed both-counter
      # allocation constancy, the double-run byte-equality, the
      # rain-kind N-vs-1, the composition smoke; +1 result
      # line): 620 + 5 = 625 Linux MEASURED with this step's
      # own awk on this exact tree; Windows 619 + 5 = 624 = the
      # same platform-uniform delta (to be confirmed by this
      # candidate's CI run; a mismatch is corrected from
      # actuals, never by weakening a test). Ignored 33 -> 38;
      # result lines 63 -> 64. The strengthening fold-ins
      # (b6b3f1b's successor, 2026-11-25) add the broadside
      # ink gate: ignored 38 -> 39 (the #[ignore]d lavapipe
      # class, riding the existing render_weather binary);
      # passed counts and result lines unchanged.
```

### Workflow lines 3732-3740 — ERA 2 SIGN-OFF R8 (2026-11-27, stacked on R7): the

```text
      # ERA 2 SIGN-OFF R8 (2026-11-27, stacked on R7): the
      # allocation-truth corrective adds 2 platform-uniform
      # engine-slice integration tests (the host seam's realloc
      # self-test and the differential's deliberate-allocation
      # negative control): 649 + 2 = 651 Linux / 648 + 2 = 650
      # Windows (Windows MEASURED locally with this step's own
      # awk on the exact tree — 650/46/64, zero failures; Linux
      # the platform-uniform inference, to be confirmed by this
      # candidate's run).
```

### Workflow lines 3741-3751 — ENGINEERING EXCELLENCE P1-B04 (2026-11-26, the

```text
      # ENGINEERING EXCELLENCE P1-B04 (2026-11-26, the
      # refactor/engineering-excellence branch): the
      # classification-flush retry-lifecycle corrective adds 2
      # platform-uniform engine-slice integration tests (the
      # journaled flush completes without a duplicate; the
      # unjournaled flush retries the same identity): 651 + 2 =
      # 653 Linux / 650 + 2 = 652 Windows (Windows MEASURED
      # locally on the integrated tree e31dc61 with this step's
      # own awk — 652/46/64, exit 0, zero failures; Linux the
      # platform-uniform inference, to be confirmed by the
      # candidate's run).
```

### Workflow lines 3752-3763 — ENGINEERING EXCELLENCE P2-A24 (2026-11-26, the

```text
      # ENGINEERING EXCELLENCE P2-A24 (2026-11-26, the
      # refactor/engineering-excellence branch): the
      # fixed-timestep decoupling adds the 12-test
      # corner_timing lib battery (the accumulator shapes,
      # the cap semantics, the 60fps equivalence, the
      # dt bit-identity pin, the minimized accrual):
      # 653 + 12 = 665 Linux / 652 + 12 = 664 Windows
      # (Windows MEASURED locally on the integrated tree
      # 1884582 with this step's own awk — 664/46/64,
      # exit 0, zero failures; Linux the platform-uniform
      # inference, to be confirmed by the candidate's
      # run).
```

### Workflow lines 3764-3781 — ENGINEERING EXCELLENCE IA-01+05 FIX

```text
      # ENGINEERING EXCELLENCE IA-01+05 FIX
      # (2026-11-27, the refactor/engineering-excellence
      # branch): the memory-lane retry-lifecycle rework
      # adds 3 platform-uniform engine-slice
      # integration tests (the indeterminate-write
      # exact-attempt reconciliation ending in a cold
      # reopen that succeeds — the audit's verbatim
      # blocker fault sequence; the live-handle
      # uncertain-commit completion; the fresh-pipeline
      # lookup-hit path — all verified red on the old
      # code and green on the fix): 665 + 3 = 668
      # Linux / 664 + 3 = 667 Windows (Windows heavy
      # MEASURED locally on the integrated tree with
      # this step's own awk — 667/47/64, exit 0, zero
      # failures; the fuzz campaign values measured
      # unchanged pre-fix vs post-fix; Linux the
      # platform-uniform inference, to be confirmed by
      # the candidate's run).
```

### Workflow lines 3782-3794 — ENGINEERING EXCELLENCE P3-L4 (2026-11-27, the

```text
      # ENGINEERING EXCELLENCE P3-L4 (2026-11-27, the
      # refactor/engineering-excellence branch): the
      # recovery single-decode adds 2 platform-uniform
      # engine-slice lib tests (the rotation-invariant
      # open-then-derive witness and the
      # CorruptCommitted remap arm, verified
      # red-then-green): 668 + 2 = 670 Linux / 667 + 2
      # = 669 Windows (Windows heavy MEASURED locally
      # on the integrated tree with this step's own awk
      # — 669/47/64, exit 0, zero failures, every
      # recovery call site gated; Linux the
      # platform-uniform inference, to be confirmed by
      # the candidate's run).
```

### Workflow lines 3795-3810 — ENGINEERING EXCELLENCE R03+04 FIX (2026-11-27, the

```text
      # ENGINEERING EXCELLENCE R03+04 FIX (2026-11-27, the
      # refactor/engineering-excellence branch): the timing
      # coherence adds 4 platform-uniform engine-slice lib
      # tests (the o(1) accumulator equivalence against the
      # deleted iterating loop as oracle, the saturation
      # domain, the deferred-frame lockstep ledger, the
      # real-crowd-and-rain lockstep): 670 + 4 = 674 Linux /
      # 669 + 4 = 673 Windows (Windows heavy MEASURED on
      # the protocol rerun — the first run failed
      # the_concurrent_creation_is_race_safe, the SAME
      # race-timing test the S1g lane recorded flaking once
      # in three runs, in a binary the diff cannot reach;
      # the isolated rerun and the full protocol rerun both
      # green — the SECOND recorded occurrence, a third
      # makes it a register investigation; the weather rig
      # battery 11/11 in the same first run).
```

### Workflow lines 3811-3824 — S1 batch (2026-11-29, review-s1 merged 441136d): the

```text
      # S1 batch (2026-11-29, review-s1 merged 441136d): the
      # SIM-01 FixedStepClock adds 6 platform-uniform engine-slice
      # lib tests (the rate clamp, the 2^32 grant/retain, the
      # domain clamp+report, the 2^32 chunked headless
      # consumption, the before-accounting refusal, the
      # per-commit settlement) and the NEW sim_time_debt
      # integration binary adds 6 platform-uniform acceptance
      # tests (+1 result line). Linux 748/66/76 MEASURED on the
      # merged tree with this step's own awk; Windows 748 = the
      # same +12 platform-uniform tests (both batteries are pure
      # arithmetic + a deterministic SQLite campaign — no cfg
      # gates) — inference, to be confirmed by this candidate's
      # CI run; a mismatch is corrected from actuals, never by
      # weakening a test.
```

### Workflow lines 3825-3837 — P3 (project-review campaign, 2026-11-29): the PERSIST-02

```text
      # P3 (project-review campaign, 2026-11-29): the PERSIST-02
      # bound-backup battery — MEASURED on the merged tree 8906331
      # (Linux, --locked --offline, this step's own awk, exit 0,
      # zero failures, the raw log archived in the campaign logs
      # dir): 748 -> 752 passed (+4: the four new pp_b1_backup
      # acceptance tests — the unrotated bound witness, the
      # rotated selected-generation capture, the foreign-root
      # rejection, the clean twin), ignored 66 and result lines 76
      # unchanged (the binary pre-existed at 11 tests). Windows
      # 752 = the same +4 platform-uniform tests (pure SQLite +
      # file I/O through the pre-existing CA-20 arms) — inference,
      # to be confirmed by this candidate's CI run; a mismatch is
      # corrected from actuals, never by weakening a test.
```

### Workflow lines 3838-3851 — S3 (project-review campaign, 2026-11-29): the SIM-07+E7

```text
      # S3 (project-review campaign, 2026-11-29): the SIM-07+E7
      # battery — MEASURED on the merged tree 403390b (Linux,
      # --locked --offline, this step's own awk, exit 0, zero
      # failures, the raw log archived in the campaign logs
      # dir): 752 -> 758 passed and 76 -> 78 result lines (the
      # NEW frame_grouping binary's 4 platform-uniform tests + its
      # result line, and the NEW trace_session_policy binary's 2
      # + its result line — the engine-core lib half of E7 lands
      # in the main shard's +1), ignored 66 unchanged. Windows
      # 758 = the same +6 platform-uniform tests (pure arithmetic
      # + deterministic SQLite/file fixtures — no cfg gates) —
      # inference, to be confirmed by this candidate's CI run; a
      # mismatch is corrected from actuals, never by weakening a
      # test.
```

### Workflow lines 3852-3863 — X3 (project-review campaign, 2026-11-29): the E2 window-

```text
      # X3 (project-review campaign, 2026-11-29): the E2 window-
      # presentation battery — MEASURED on the merged tree 7e89def
      # (Linux, --locked --offline, this step's own awk, exit 0,
      # zero failures, the raw log archived in the campaign logs
      # dir): 758 -> 761 passed and 78 -> 79 result lines (the
      # NEW window_presentation binary's 3 platform-uniform tests
      # + its result line; the E2 shell half lands in the main
      # shard), ignored 66 unchanged. Windows 761 = the same +3
      # platform-uniform (pure arithmetic + the deterministic
      # frame-split shapes) — inference, to be confirmed by this
      # candidate's CI run; a mismatch is corrected from actuals,
      # never by weakening a test.
```

### Workflow lines 3864-3873 — G6 (project-review campaign, 2026-11-29): the R8 crowd

```text
      # G6 (project-review campaign, 2026-11-29): the R8 crowd
      # measurement battery — MEASURED on the merged tree 54ecce7
      # (Linux, --locked --offline, this step's own awk, exit 0,
      # zero failures, the raw log archived in the campaign logs
      # dir): 761 -> 764 passed (the NEW skeletal_assets binary:
      # 3 tests, 0 ignored), ignored 66 unchanged. The per-binary
      # log diff proves this shard moved ONLY the new binary
      # (shard enumeration per the AUDIT-5 lesson).
      # Platform-uniform on both runners — inference, to be
      # confirmed by this candidate's CI run.
```

### Workflow lines 3874-3889 — S4 (project-review campaign, 2026-11-29): the SIM-03

```text
      # S4 (project-review campaign, 2026-11-29): the SIM-03
      # battery — MEASURED on the merged tree 3ce83cb (Linux,
      # --locked --offline, this step's own awk, exit 0, zero
      # failures, the raw log archived in the campaign logs dir):
      # 764 -> 774 passed and 80 -> 81 result lines (the NEW
      # history_retention binary: 9 tests, 0 ignored, +1 result
      # line; +1 engine-slice lib test — the corner crowd's
      # bounded-history identical-gameplay control). The
      # per-binary log diff vs the G6-era heavy log proves this
      # shard moved ONLY those two (shard enumeration per the
      # AUDIT-5 lesson); ignored 66 unchanged. Main shard
      # structurally unchanged (the diff touches only
      # engine-slice files, excluded from the main command).
      # Platform-uniform on both runners (pure sim arithmetic +
      # deterministic drivers — no cfg gates) — inference, to be
      # confirmed by this candidate's CI run.
```

### Workflow lines 3890-3902 — P4 (project-review campaign, 2026-11-29): the SIM-03 S4

```text
      # P4 (project-review campaign, 2026-11-29): the SIM-03 S4
      # companion's heavy literals superseded by the composed
      # tree — MEASURED on the P4-merged tree f34bfaa (Linux,
      # --locked --offline, this step's own awk, exit 0, zero
      # failures, the raw log archived in the campaign logs dir):
      # 774 -> 784 passed and 81 -> 82 result lines (the NEW
      # pp_b4_frontiers binary: 10 tests, 0 ignored, +1 result
      # line; every other binary byte-identical in count — the
      # per-binary log diff vs the S4-tree heavy log proves ONLY
      # the new binary moved). Ignored 66 unchanged. Windows 784
      # = the same +10 platform-uniform (deterministic
      # SQLite/file fixtures + spine arithmetic — no cfg gates)
      # — inference, to be confirmed by this candidate's CI run.
```

### Workflow lines 3903-3917 — X5 (project-review campaign, 2026-11-29): the E11 typed

```text
      # X5 (project-review campaign, 2026-11-29): the E11 typed
      # CLI battery — MEASURED on the merged tree 1b03876 (Linux,
      # --locked --offline, this step's own awk, exit 0, zero
      # failures, the raw log archived in the campaign logs dir):
      # 784 -> 813 passed and 82 -> 83 result lines (the NEW
      # cli_corpus binary: 21 tests, 0 ignored, +1 result line,
      # spawn-the-real-binary, GPU-free; +8 engine-slice bin
      # unittests 6 -> 14 — the typed parser's unit battery). The
      # per-binary log diff vs the P4-tree heavy log proves this
      # shard moved ONLY those two surfaces. Ignored 66 unchanged.
      # Main/renderer-release structurally unchanged (an
      # engine-slice-only diff plus docs). Windows 813 = the same
      # +29 platform-uniform (pure argv parsing + deterministic
      # spawned runs) — inference, to be confirmed by this
      # candidate's CI run.
```

### Workflow lines 3918-3931 — X2 (project-review campaign, 2026-11-29): the E5 build

```text
      # X2 (project-review campaign, 2026-11-29): the E5 build
      # provenance battery — MEASURED on the merged tree f258e66
      # (Linux, --locked --offline, this step's own awk, exit 0,
      # zero failures, the raw log archived in the campaign logs
      # dir): 813 -> 823 passed and 83 -> 84 result lines (the
      # NEW build_provenance binary: 10 tests, 0 ignored — real
      # temporary repositories, git available). The per-binary
      # log diff vs the X5-tree heavy log proves this shard
      # moved ONLY the new binary. Ignored 66 unchanged. Main
      # and renderer-release structurally unchanged (an
      # engine-slice-only diff). Windows 823 = the same +10
      # platform-uniform (pure file/git arithmetic — no cfg
      # gates) — inference, to be confirmed by this candidate's
      # CI run.
```

### Workflow lines 3932-3943 — S5 (project-review campaign, 2026-11-29): the SIM-04

```text
      # S5 (project-review campaign, 2026-11-29): the SIM-04
      # crossing-locality battery — MEASURED on the merged tree
      # e878bf6 (Linux, --locked --offline, this step's own awk,
      # exit 0, zero failures, the raw log archived in the
      # campaign logs dir): 823 -> 828 passed and 84 -> 85 result
      # lines (the NEW crossing_locality binary: 5 tests, 0
      # ignored — the engine-slice half of the SIM-04 witnesses;
      # the per-binary log diff vs the X2-tree heavy log proves
      # this shard moved ONLY the new binary). Ignored 66
      # unchanged. Windows 828 = the same +5 platform-uniform
      # (pure spine/crossing arithmetic — no cfg gates) —
      # inference, to be confirmed by this candidate's CI run.
```

### Workflow lines 3944-3958 — X6 (project-review campaign, 2026-11-29): the E10

```text
      # X6 (project-review campaign, 2026-11-29): the E10
      # presentation-feature witnesses — MEASURED on the merged
      # tree e388f40 (Linux, --locked --offline, this step's own
      # awk, exit 0, zero failures, the raw log archived in the
      # campaign logs dir): 828 -> 833 passed and 85 -> 87 result
      # lines (the NEW presentation_feature binary: 2 tests — the
      # manifest feature-graph pins; the NEW headless_surface
      # binary: 3 default-config tests — the E11-refusal + mirror
      # parity + feature-independent DemoOptions arms; the
      # per-binary log diff vs the s5-tree heavy log proves this
      # shard moved ONLY the two new binaries). Ignored 66
      # unchanged. Windows/non-Linux 833 = the same +5
      # platform-uniform (manifest reads, parser refusals and
      # enum parity — no GPU, no cfg gates) — inference, to be
      # confirmed by this candidate's CI run.
```

### Workflow lines 3959-3972 — X4 (project-review campaign, 2026-11-29): the E3+E12

```text
      # X4 (project-review campaign, 2026-11-29): the E3+E12
      # witnesses — MEASURED on the merged tree 519da67 (Linux,
      # --locked --offline, this step's own awk, exit 0, zero
      # failures, the raw log archived in the campaign logs
      # dir): 833 -> 842 passed. Result lines 87 and ignored 66
      # UNCHANGED — the +9 are LIB tests (E12 differential
      # oracles at helper/driver/director level + cache/count
      # contracts + the E3 series harness and budget-row
      # discriminator; no new test binaries, no new ignores).
      # The per-binary log diff vs the x6-tree heavy log proves
      # this shard moved ONLY the lib count. Windows/non-Linux
      # 842 = the same +9 platform-uniform (deterministic sim
      # driving + synthetic instants — no cfg gates, no GPU) —
      # inference, to be confirmed by this candidate's CI run.
```

### Workflow lines 3973-3984 — G7 (project-review campaign, 2026-11-29): the R7 census

```text
      # G7 (project-review campaign, 2026-11-29): the R7 census
      # gate tests — MEASURED on the merged tree 50c8fa3 (Linux,
      # --locked --offline, this step's own awk, exit 0, zero
      # failures, the raw log archived in the campaign logs
      # dir): 842 -> 844 passed and 66 -> 67 ignored, result
      # lines 87 UNCHANGED (the census_repack binary: 2 -> 4
      # passed, 1 -> 2 ignored — the new sparse-matrix admission
      # gates + the ignored measurement leg; no new binaries).
      # The per-binary log diff vs the x4-tree heavy log proves
      # this shard moved ONLY census_repack. Windows/non-Linux
      # 844 = the same +2 platform-uniform — inference, to be
      # confirmed by this candidate's CI run.
```

### Workflow lines 3985-3998 — S7 (project-review campaign, 2026-11-29): the E9

```text
      # S7 (project-review campaign, 2026-11-29): the E9
      # presentation batteries — MEASURED on the final combined
      # tree 11366d1 (Linux, --locked --offline, this step's own
      # awk, exit 0, zero failures, the raw log archived in the
      # campaign logs dir): 844 -> 848 passed and 87 -> 88 result
      # lines (the NEW player_presentation binary: 3 tests, 0
      # ignored — the 240/144 Hz distinctness probes + the
      # spacing pin; the engine-slice lib 189 -> 190, the
      # encounter seam's camera-interpolates-while-the-ray-stays-
      # tick-tied witness; the per-binary log diff vs the
      # g7-tree heavy log proves the shard moved ONLY those two
      # surfaces). Windows/non-Linux 848 = the same +4
      # platform-uniform (pure CPU probes, no cfg gates) —
      # inference, to be confirmed by this candidate's CI run.
```

### Workflow lines 3999-4024 — E8 (project-review campaign, 2026-11-29): the static-

```text
      # E8 (project-review campaign, 2026-11-29): the static-
      # architecture battery — MEASURED on the merged tree
      # 444d395 (Linux, --locked --offline, this step's own
      # awk, exit 0, zero failures, the raw log archived in the
      # campaign logs dir): 848 -> 852 passed (the NEW
      # encounter_static_range binary: 4 tests + 1 #[ignore]d
      # measurement leg; the per-binary log diff vs the
      # g8s7-tree heavy log proves the shard moved ONLY that
      # binary — the engine-slice lib stays 190). Windows/
      # non-Linux 852 = the same +4 platform-uniform (pure CPU
      # tests, the file-level presentation gate the shard
      # always carries) — inference, to be confirmed by this
      # candidate's CI run.
      # CI corrective a1dbd3f (project-review campaign, 2026-11-29,
      # runs 46289941811/46290146926/46290176293): 852 -> 850 —
      # window_presentation's three #[test]s merged into ONE
      # (minimized_state_presentation_decision_scenarios) for the
      # macOS SDL video-init thread contract (SDL on Apple asserts
      # VideoThreadID == MainThreadID at the subsystem's 0->1
      # transition and MainThreadID is process-sticky; three
      # harness threads each re-initializing tripped the assert —
      # run 46289941811's SIGABRT). Every assertion verbatim, no
      # skip; MEASURED at the corrective tree with this step's
      # own awk: 850 passed / 68 ignored / 89 result lines (the
      # binary keeps its result line; main + renderer-release
      # pins unmoved).
```

### Workflow lines 4025-4035 — P5 PERSIST-05 (project-review campaign, 2026-11-29, THE

```text
      # P5 PERSIST-05 (project-review campaign, 2026-11-29, THE
      # LAST FINDING): 850 -> 858 passed, 89 -> 91 result lines —
      # MEASURED on the merged tree bca4c05 with this step's own
      # command + awk (exit 0, zero failures; +8 passed in the
      # existing engine-slice binaries incl. the counted-children
      # arithmetic for the spawned death-retry twins, +2 result
      # lines for the residency_cold_differential battery's new
      # lib-arms surface and the persist-demo's ring adoption;
      # ignored 68 unchanged — the lavapipe/rig gates stay
      # ignored-counted). The G1-era 850 pin (a1dbd3f's
      # window_presentation merge) is the base this moves from.
```

### Workflow lines 4036-4043 — S2 (project-review campaign, 2026-11-29): the SIM-02/06/05

```text
      # S2 (project-review campaign, 2026-11-29): the SIM-02/06/05
      # battery — MEASURED on the merged tree 1e9df3f (Linux,
      # --locked --offline, this step's own awk, exit 0, the stage4
      # pin assertions green in the same run): 725 -> 736 passed
      # (+11: npc_lod +3, region_save +8, both pre-existing
      # binaries so result lines 75 and ignored 66 unchanged).
      # Windows the platform-uniform +11 inference, to be confirmed
      # by the exact-head CI run.
```

### Workflow lines 4044-4054 — P1 (project-review campaign, 2026-11-29): the PERSIST-01 rebind

```text
      # P1 (project-review campaign, 2026-11-29): the PERSIST-01 rebind
      # battery joins the heavy shard — MEASURED on the merged tree
      # 0e816b1 (Linux, --locked --offline, this step's own awk, raw log
      # archived): 720 -> 725 passed and 72 -> 75 result lines, ignored
      # unchanged. The +5 = the binary's own line +2 (the child entry
      # passing trivially when not env-driven + the parent) and the
      # parent's three child spawns (one per probe mode) each printing a
      # counted "1 passed" result line (+3 passed, +3 lines) — the same
      # counted-children arithmetic the t01 census established. Windows
      # the platform-uniform inference, to be confirmed by the exact-head
      # CI run on the candidate.
```

### Workflow lines 4055-4063 — T01 (2026-11-28): the three heavy-shard pins centralized as

```text
      # T01 (2026-11-28): the three heavy-shard pins centralized as
      # ONE authoritative variable set — the echo, the assertions and
      # the failure messages all derive from these, so they can no
      # longer drift apart (the defect this repairs: the 057e72f
      # correction updated ignored 59 -> 60 but typo'd the echo's
      # result-line literal to 74 while leaving the result-line gate
      # at the era-8128ae2 64; the dual-platform CI actual at the
      # exact head a2e6e86 — run 46125284171, both heavy jobs —
      # measured 720 / 60 / 72 IDENTICAL on ubuntu and windows).
```

### Workflow lines 4064-4064 — G7 (2026-11-29): census_repack measurement leg +1 ignored (66 -> 67;

```text
      # G7 (2026-11-29): census_repack measurement leg +1 ignored (66 -> 67; MEASURED at 50c8fa3).
```

### Workflow lines 4065-4073 — E8 (2026-11-29): encounter_static_range measurement leg +1 ignored (67

```text
      # E8 (2026-11-29): encounter_static_range measurement leg +1 ignored (67 -> 68; MEASURED at 444d395).
      # S3 corrective (AUDIT-4 finding, 2026-11-29): b662ad8 moved
      # the heavy passed literal 752 -> 758 but MISSED this
      # result-lines literal — its own message, comment, register
      # and LOG all said "76 -> 78" while the gate kept 76 (the
      # 057e72f echo-vs-gate drift class; the selftest checks
      # internal agreement only, not against reality). MEASURED
      # actual at 403390b: 78 (frame_grouping + trace_session_policy
      # each add a result line). 76 -> 78.
```

### Workflow lines 4074-4078 — X3 (project-review campaign, 2026-11-29): 76 -> 79 heavy

```text
      # X3 (project-review campaign, 2026-11-29): 76 -> 79 heavy
      # result lines (the NEW window_presentation binary's line;
      # MEASURED at 7e89def — ALL literals checked against the
      # awk actuals per the AUDIT-4 lesson: passed 761, ignored
      # 66, results 79).
```

### Workflow lines 4079-4083 — G6 (project-review campaign, 2026-11-29): 79 -> 80 heavy

```text
      # G6 (project-review campaign, 2026-11-29): 79 -> 80 heavy
      # result lines (the NEW skeletal_assets binary's line;
      # MEASURED at 54ecce7 — ALL literals checked against the
      # awk actuals per the AUDIT-4 lesson: passed 764, ignored
      # 66, results 80).
```

### Workflow lines 4084-4088 — S4 (project-review campaign, 2026-11-29): 80 -> 81 heavy

```text
      # S4 (project-review campaign, 2026-11-29): 80 -> 81 heavy
      # result lines (the NEW history_retention binary's line;
      # MEASURED at 3ce83cb — ALL literals checked against the
      # awk actuals per the AUDIT-4 lesson: passed 774, ignored
      # 66, results 81).
```

### Workflow lines 4089-4093 — P4 (project-review campaign, 2026-11-29): 81 -> 82 heavy

```text
      # P4 (project-review campaign, 2026-11-29): 81 -> 82 heavy
      # result lines (the NEW pp_b4_frontiers binary's line;
      # MEASURED at f34bfaa — ALL literals checked against the
      # awk actuals per the AUDIT-4 lesson: passed 784, ignored
      # 66, results 82).
```

### Workflow lines 4094-4098 — X5 (project-review campaign, 2026-11-29): 82 -> 83 heavy

```text
      # X5 (project-review campaign, 2026-11-29): 82 -> 83 heavy
      # result lines (the NEW cli_corpus binary's line; MEASURED
      # at 1b03876 — ALL literals checked against the awk
      # actuals per the AUDIT-4 lesson: passed 813, ignored 66,
      # results 83).
```

### Workflow lines 4099-4103 — X2 (project-review campaign, 2026-11-29): 83 -> 84 heavy

```text
      # X2 (project-review campaign, 2026-11-29): 83 -> 84 heavy
      # result lines (the NEW build_provenance binary's line;
      # MEASURED at f258e66 — ALL literals checked against the
      # awk actuals per the AUDIT-4 lesson: passed 823, ignored
      # 66, results 84).
```

### Workflow lines 4104-4108 — S5 (project-review campaign, 2026-11-29): 84 -> 85 heavy

```text
      # S5 (project-review campaign, 2026-11-29): 84 -> 85 heavy
      # result lines (the NEW crossing_locality binary's line;
      # MEASURED at e878bf6 — ALL literals checked against the
      # awk actuals per the AUDIT-4 lesson: passed 828, ignored
      # 66, results 85).
```

### Workflow lines 4109-4113 — X6 (project-review campaign, 2026-11-29): 85 -> 87 heavy

```text
      # X6 (project-review campaign, 2026-11-29): 85 -> 87 heavy
      # result lines (the NEW presentation_feature and
      # headless_surface binaries' lines; MEASURED at e388f40 —
      # ALL literals checked against the awk actuals per the
      # AUDIT-4 lesson: passed 833, ignored 66, results 87).
```

### Workflow lines 4114-4118 — S7 (project-review campaign, 2026-11-29): 87 -> 88 heavy

```text
      # S7 (project-review campaign, 2026-11-29): 87 -> 88 heavy
      # result lines (the NEW player_presentation binary's line;
      # MEASURED at the final combined tree 11366d1 — ALL
      # literals checked against the awk actuals: passed 848,
      # ignored 67, results 88).
```

### Workflow lines 4119-4123 — E8 (project-review campaign, 2026-11-29): 88 -> 89 heavy

```text
      # E8 (project-review campaign, 2026-11-29): 88 -> 89 heavy
      # result lines (the NEW encounter_static_range binary's
      # line; MEASURED at the merged tree 444d395 — ALL
      # literals checked against the awk actuals: passed 852,
      # ignored 68, results 89).
```

### Workflow lines 4124-4128 — P5 PERSIST-05 (project-review campaign, 2026-11-29): the

```text
      # P5 PERSIST-05 (project-review campaign, 2026-11-29): the
      # +2 result lines at the merged tree bca4c05 (MEASURED with
      # this step's own awk; the counted-children arithmetic —
      # the death-retry children never print result lines, the
      # clean-exiting child's line counts once).
```

### Workflow lines 4129-4138 — Era 1 package 2 (soft shadows, 2026-11-23): the SECOND

```text
      # Era 1 package 2 (soft shadows, 2026-11-23): the SECOND
      # #[ignore]d render_shadows gate (the PCF penumbra
      # pixel-equivalence against the CPU filter over the same
      # captured map bytes — executed by the unchanged
      # Directional-shadow-gates Linux Vulkan step below) adds
      # +1 ignored (13 -> 14) in the same binary; passed counts
      # and result lines unchanged (the package's other tests
      # are engine-renderer lib tests — the main shard's).
      # Linux 582/14/59 MEASURED locally with this step's own
      # awk; Windows 581/14/59 platform-uniform.
```

### Workflow lines 4139-4146 — Era 1 package 3 (the sky, 2026-11-23): the NEW

```text
      # Era 1 package 3 (the sky, 2026-11-23): the NEW
      # tests/render_sky.rs binary carries ONE #[ignore]d
      # lavapipe gate (the sky's known-answer pixels, the
      # composition proof, the allocation delta - executed by
      # the dedicated Linux Vulkan step below): +1 ignored
      # (14 -> 15) AND +1 result line (59 -> 60); passed counts
      # unchanged. Linux 582/15/60 MEASURED locally with this
      # step's own awk.
```

### Workflow lines 4147-4156 — Era 1 package 6 (post, 2026-11-23): the NEW

```text
      # Era 1 package 6 (post, 2026-11-23): the NEW
      # tests/render_post.rs binary carries ONE #[ignore]d
      # lavapipe gate (the known-answer pixels vs post.rs's
      # chain — MEASURED 0/255 — the bloom-ring lift, the
      # postless byte-identity, the allocation delta, the
      # composition smokes; executed by the dedicated
      # Post-gates Linux Vulkan step below): +1 ignored
      # (15 -> 16) AND +1 result line (60 -> 61); passed counts
      # unchanged. Linux 582/16/61 MEASURED locally with this
      # step's own awk.
```

### Workflow lines 4157-4165 — Era 1 package 7 (wet reflection, 2026-11-23): the NEW

```text
      # Era 1 package 7 (wet reflection, 2026-11-23): the NEW
      # tests/render_reflection.rs binary carries ONE #[ignore]d
      # lavapipe gate (the mirror chain's known-answer pixels at
      # 1/255, the dry byte-identity, the allocation delta, the
      # composition smokes; executed by the dedicated
      # reflection-gates Linux Vulkan step below): +1 ignored
      # (16 -> 17) AND +1 result line (61 -> 62); passed counts
      # unchanged. Linux 582/17/62 MEASURED locally with this
      # step's own awk.
```

### Workflow lines 4166-4176 — Era 1 corrective/capture-trust (2026-11-24): the THIRD

```text
      # Era 1 corrective/capture-trust (2026-11-24): the THIRD
      # #[ignore]d render_shadows gate (the review's finding-1/2
      # verification — the shadow readback belongs to the
      # shadowed frame and its buffer generation; executed by the
      # unchanged Directional-shadow-gates Linux Vulkan step
      # below) adds +1 ignored (17 -> 18) in the SAME binary;
      # passed counts and result lines unchanged. 582/18/62
      # MEASURED by this run's own awk on both platforms (run
      # 45315072299 — the failed candidate that caught the
      # missed pin update; every test passed, only the count
      # moved).
```

### Workflow lines 4177-4191 — Era 1 corrective/frame-preparation (2026-11-24, findings

```text
      # Era 1 corrective/frame-preparation (2026-11-24, findings
      # 3-9): FOUR new #[ignore]d lavapipe gates in EXISTING
      # binaries — render_reflection carries three (the
      # first-frame-after-replacement layer-presence gate, the
      # wet-only negotiated-depth-format gate, and the
      # shadowed+wet current-camera gate) and render_post one
      # (the depth-fallback matrix + the post lifecycle); all
      # executed by the unchanged reflection/post Linux Vulkan
      # steps below: +4 ignored (17 -> 21) on THIS branch's base
      # (main); passed counts and result lines unchanged (582/62
      # MEASURED locally with this step's own awk). MERGE-ORDER
      # NOTE: corrective/capture-trust (#21) independently moves
      # 17 -> 18; with both landed the count is 22 (18 + these
      # 4) — whichever lands second re-measures with this awk
      # and takes the actuals, never a guess.
```

### Workflow lines 4192-4200 — Era-1 corrective recursive phase (2026-11-24, findings

```text
      # Era-1 corrective recursive phase (2026-11-24, findings
      # 3+8): the fault-injection gate adds ONE #[ignore]d
      # engine-slice test (render_post's
      # injected_target_failures... — executed by the unchanged
      # post-gates Linux Vulkan step below; ignored in this plain
      # run): 21 -> 22. Passed and result lines unchanged.
      # MEASURED locally with this step's own awk (582/22/62).
      # With #21 also landed the count is 23 — the merge-order
      # note above applies unchanged.
```

### Workflow lines 4201-4215 — Era-1 corrective recursive phase (2026-11-24, findings

```text
      # Era-1 corrective recursive phase (2026-11-24, findings
      # 11+18, run 8/n): TWO new #[ignore]d engine-slice tests —
      # render_instanced's oblique wheel fixture and
      # render_reflection's specular-eye swing gate (both executed
      # by the unchanged instanced/reflection Linux Vulkan steps
      # below; ignored in this plain run): 17 -> 19. Passed and
      # result lines unchanged. MEASURED locally with this step's
      # own awk (588/19/62). MERGE-ORDER: #22 independently holds
      # 22 and the wet-depth-coverage stack 24 — whichever lands
      # last re-measures and takes the actuals.
      # The wet-depth-coverage merge (see the main shard's note): the
      # union of both branches' ignored gates - 24 MEASURED
      # locally on the merged tree (19 on allocations-geometry-
      # gates + the fault gate and capture gates from
      # frame-preparation) with this step's own awk.
```

### Workflow lines 4216-4229 — Era-1 corrective recursive phase, post-edge-coverage

```text
      # Era-1 corrective recursive phase, post-edge-coverage
      # (2026-11-24): findings 16+17's check-halves add TWO
      # #[ignore]d render_post gates (the asymmetric off-center
      # disc at the odd rectangular 121×75 extent under the true
      # aspect — the horizontal-mirror discriminator — and the
      # tiny-extent + ambient-feed cells: 1×256, 2×256 through
      # the actual safe_load guards, the negative/zero/midtone/
      # over-one HDR through the real composite) — executed by
      # the unchanged post-gates Linux Vulkan step below; ignored
      # in this plain run: 24 -> 26. Passed counts and result
      # lines unchanged (the wet D16 cell rides inside the
      # existing reflection gate). MEASURED locally on this
      # branch's tree with this step's own awk (588/26/62, zero
      # failures); platform-uniform (no cfg gates).
```

### Workflow lines 4230-4238 — UNION REHEARSAL FINAL (2026-11-24, the overnight

```text
      # UNION REHEARSAL FINAL (2026-11-24, the overnight
      # session's seven-PR merge rehearsal): the full union of
      # all seven corrective PRs = #26's measured 26 + #21's
      # capture-trust gate (absent from #26's tree) = 17 + 1
      # (#21) + 4 (#22 gates) + 1 (the fault gate) + 2 (#23 run
      # 8/n) + 2 (#27's post-edge gates) = 27. The pin below is
      # that union value, to be confirmed from this rehearsal's
      # own measured actuals (the awk above) — the established
      # discipline, never a guess.
```

### Workflow lines 4239-4253 — Era-1 corrective recursive phase, acquire-out-of-date

```text
      # Era-1 corrective recursive phase, acquire-out-of-date
      # (2026-11-24): finding 6's out-of-date half — the ONE
      # #[ignore]d render_reflection gate
      # first_frame_after_out_of_date_recreation_keeps_every_layer
      # (the driver-forced VK_ERROR_OUT_OF_DATE_KHR acquire path
      # exercised through the one-shot diagnostic injection; the
      # first presented frame after that recreation proven to
      # carry sky/wet/post by the same differential presence
      # proofs as the pending-recreate sibling, plus the one-shot
      # consumption proof) — executed by the unchanged
      # reflection-gates Linux Vulkan step below; ignored in this
      # plain run: 26 -> 27. Passed counts and result lines
      # unchanged. MEASURED locally on this branch's tree with
      # this step's own awk (588/27/62, zero failures);
      # platform-uniform (no cfg gates).
```

### Workflow lines 4254-4260 — UNION REHEARSAL 8/8 (2026-11-24, the follow-on cycle's

```text
      # UNION REHEARSAL 8/8 (2026-11-24, the follow-on cycle's
      # extension): #30's acquire-out-of-date gate joins the
      # union — the seven-PR rehearsal's measured 27 + this one
      # gate (absent from that tree) = 28. The pin below is that
      # eight-PR union value, to be confirmed from this
      # rehearsal's own measured actuals (the awk above) — the
      # established discipline, never a guess.
```

### Workflow lines 4261-4267 — ERA 2 PACKAGE 1 (2026-11-24): the union's 28 ignored

```text
      # ERA 2 PACKAGE 1 (2026-11-24): the union's 28 ignored
      # holds through stages 1-4b (every Era-2 test until stage 5
      # is a non-ignored lib/main test). STAGE 5 adds the three
      # new #[ignore]d lavapipe gates (see the expected= block's
      # arithmetic above): 28 -> 31, MEASURED with this step's
      # own awk on the stage-5 tree (render_instanced 6 ignored,
      # render_shadows 4, and the rest unchanged).
```

### Workflow lines 4268-4285 — ERA 2 PACKAGE A PART 5 (2026-11-25, PR

```text
      # ERA 2 PACKAGE A PART 5 (2026-11-25, PR
      # era2/npc-ai-composed-gates): the NEW #[ignore]d composed
      # gate (composed_population_matches_per_object_pixels in
      # render_instanced) moves the ignored count 31 -> 32 —
      # MEASURED by this candidate's own CI run 45578151682 (both
      # platforms 32; the run red ONLY on this then-stale 31, the
      # passed counts 602/603 and result lines 62 CORRECT — the
      # pin corrected from the run's actuals, the d104094
      # discipline).
      # THE SHADOWED-HDR POPULATED VARIANT (2026-11-25, PR
      # era2/shadowed-hdr-populated, Era-2 package 1's documented
      # follow-up landed): the NEW #[ignore]d composition gate
      # (shadowed_populated_composes_through_the_hdr_chain in
      # render_post — executed by the unchanged Post-gates Linux
      # Vulkan step below) moves the ignored count 32 -> 33; the
      # passed counts (608/607) and result lines (62) UNCHANGED
      # (the gate rides the existing render_post binary). 608/33/62
      # MEASURED with this step's own awk on the package tree.
```

### Workflow lines 4286-4292 — ERA 2 PACKAGE C stage 4+5 (2026-11-25, this commit): the

```text
      # ERA 2 PACKAGE C stage 4+5 (2026-11-25, this commit): the
      # NEW tests/render_weather.rs binary's five #[ignore]d
      # lavapipe gates move the ignored count 33 -> 38 (the
      # ink-count, the warmed both-counter constancy, the
      # double-run, the rain-kind N-vs-1, the composition smoke —
      # executed by the NEW weather-gates Linux Vulkan step).
      # MEASURED with this step's own awk on this exact tree.
```

### Workflow lines 4293-4306 — ERA 2 AUDIT R6 (2026-11-26): the polish package adds 2

```text
      # ERA 2 AUDIT R6 (2026-11-26): the polish package adds 2
      # platform-uniform engine-slice lib tests (the footstep
      # projection family's pair — see the R6 commit): 643 + 2
      # = 645 Linux / 642 + 2 = 644 Windows (Windows MEASURED
      # locally with this step's own awk on the exact tree —
      # 644 passed / 46 ignored / 64 result lines; Linux the
      # platform-uniform inference, to be confirmed by this
      # candidate's run). The ignored count (46) and the
      # result lines (64) are UNCHANGED. The failure messages
      # below now name the actual pins (the audit's stale-note
      # class: the echo said 40 and the mismatch message 39
      # while the predicate correctly required 46 — the same
      # stale-163 correction the renderer release battery got
      # at R4).
```

### Workflow lines 4307-4316 — ENGINEERING EXCELLENCE P4-S1G (2026-11-27, the

```text
      # ENGINEERING EXCELLENCE P4-S1G (2026-11-27, the
      # refactor/engineering-excellence branch): the gpu-level
      # submit_frame equivalence gate adds 1 #[ignore]d
      # render_post test (submit_frame_matches_render_corner_
      # bytes_plain_and_composed — RIG-VERIFIED on the RTX
      # 5070 Ti: both byte-equality proofs green, the
      # composed frame 190668 differing bytes from plain,
      # allocations constant): ignored 46 -> 47 (measured on
      # the lane tree with this step's own parse — 664/47/64
      # Windows, passed and result lines unchanged).
```

### Workflow lines 4317-4330 — Cycle 4 close-out corrective (run 44478936088, 2026-11-19):

```text
      # Cycle 4 close-out corrective (run 44478936088, 2026-11-19):
      # the result-line check missed the batch-4 companion update
      # (D's encounter_world binary added the 54th line — the local
      # gates script got it, this workflow check did not); corrected
      # from the run's actuals (ubuntu 549/6/54 — the counts and
      # lines CORRECT; the ubuntu job failed ONLY on this stale
      # 53). The Windows count is 548/6/54 — the PRE-EXISTING -1
      # platform divergence at the baseline (the Cycle-3.1 pin:
      # Linux 517 / Windows 516) was carried wrong through the
      # batches 4-9 platform-uniform inferences; corrected from
      # the actuals (516 + the 32 platform-uniform Cycle-4
      # additions = 548), never by weakening a test — zero test
      # failures on either platform (the three main jobs + macOS
      # all green).
```

### Workflow lines 4331-4335 — Cycle 5 Codex handoff (7144f4bd): 54 -> 55 — the new

```text
      # Cycle 5 Codex handoff (7144f4bd): 54 -> 55 — the new
      # tests/render_encounter.rs integration binary adds the 55th
      # result line (its single framebuffer test is #[ignore]d in
      # the plain run and executed by the dedicated framebuffer
      # step; MEASURED at the candidate with the local heavy pass).
```

### Workflow lines 4336-4340 — Cycle 6-E implementation: 57 -> 58 — the new

```text
      # Cycle 6-E implementation: 57 -> 58 — the new
      # tests/render_instanced.rs binary adds the 58th result
      # line (its single equivalence-gate test is #[ignore]d in
      # the plain run and executed by the dedicated Linux Vulkan
      # step).
```

### Workflow lines 4341-4344 — Cycle 6-E ladder package 3: 58 unchanged, MEASURED with

```text
      # Cycle 6-E ladder package 3: 58 unchanged, MEASURED with
      # this step's local twin (the second render_instanced gate
      # lives in the existing binary; the six placement tests
      # live in the existing lib binary).
```

### Workflow lines 4345-4346 — Cycle 6-E2 indirect draws: 58 unchanged (the third

```text
      # Cycle 6-E2 indirect draws: 58 unchanged (the third
      # render_instanced gate lives in the same binary).
```

### Workflow lines 4347-4350 — Cycle 6-F: the new tests/render_shadows.rs binary adds

```text
      # Cycle 6-F: the new tests/render_shadows.rs binary adds
      # its own result line on the combined tree (58 -> 59; its
      # single gate test is #[ignore]d in the plain run and
      # executed by the dedicated Linux Vulkan step).
```

### Workflow lines 4351-4354 — Era 2 package A part 7 (the capture-lane gates,

```text
      # Era 2 package A part 7 (the capture-lane gates,
      # 2026-11-25): 62 -> 63 — the new tests/npc_memory_lane.rs
      # binary adds the 63rd result line (MEASURED with this
      # step's own awk on the package tree).
```

### Workflow lines 4355-4357 — ERA 2 PACKAGE C stage 4+5 (2026-11-25, this commit): the

```text
      # ERA 2 PACKAGE C stage 4+5 (2026-11-25, this commit): the
      # NEW tests/render_weather.rs binary adds the 64th result
      # line. MEASURED with this step's own awk on this tree.
```

### Workflow lines 4358-4364 — T01 (2026-11-28): this gate reads the centralized pin above —

```text
      # T01 (2026-11-28): this gate reads the centralized pin above —
      # 72 at this tree (the 8 result lines added since the 64 era:
      # mapped by the dual-platform run 46125284171 and the local
      # reproduction; the census: the slice lib + bin + the
      # integration binaries incl. the crash-seams children + the
      # doctest). The echo and this assertion now share
      # $expected_results by construction.
```

### Workflow lines 4365-4391 — (bc11) GROUP g1 — the lib/bins group: the engine-slice lib +

```text
      # (bc11) GROUP g1 — the lib/bins group: the engine-slice lib +
      # bin unittests + the doc-tests + 49 of the 81 integration
      # binaries (the near-free #[ignore]d lavapipe-gated render_*
      # binaries land here — measured ~0.00s each in the archived
      # heavy logs; the child-twin pp_b3_rotation battery rides here:
      # 8 result lines = 1 parent + 7 counted crash-seam children).
      # The doc-tests ride a SECOND cargo invocation appending to
      # the same log — cargo refuses --doc mixed with the other
      # target selectors (measured: "error: can't mix --doc with
      # other target selecting options"), and the aggregate's
      # Doc-tests result line (0 tests) must stay in exactly one
      # group's log for the 93-line sum control.
      # Measured group test-time 136.96s (LPT-balanced against the
      # archived per-binary durations). Pin MEASURED at the base
      # a7fbbb0 (Linux, --locked --offline, this step's own awk,
      # exit 0, zero failures, raw log archived: bc11-g1.log):
      # 509 passed / 47 ignored / 57 result lines. PLATFORM-UNIFORM
      # (no uname branch, the renderer-shard precedent): g1 owns the
      # ONLY count-divergent gates in the whole battery — the lib's
      # cfg(unix) crossing witness (Linux+macOS, absent on Windows)
      # and the lib's cfg(windows) backup twin (Windows only), one
      # each way, net zero (grep-enumerated at a7fbbb0; the indented
      # #[cfg(windows)] sites in pp_b3_reclaim / pp_b4_maintenance
      # are body-level early-return guards, not count gates), so the
      # Windows pin is the same 510 (the astra merge adds the +1 platform-independent pp_b1_backup backup-source refusal test to this group). To be confirmed by this
      # candidate's own CI run; a mismatch is corrected from
      # actuals, never by weakening a test.
```

### Workflow lines 4392-4404 — (dec2-f31, 2026-12-05, the CD-03 `test-support` feature —

```text
      # (dec2-f31, 2026-12-05, the CD-03 `test-support` feature —
      # the F-31 row) The worker's fault-control machinery
      # (WorkerFaultControl/ParkLatch/WorkerFault, the loop's fault
      # arms, spawn_with_faults/fault_control) is now compile-time
      # isolated behind engine-slice's default-off test-support
      # feature — the crash-test-seams precedent applied to the
      # worker seams (the production binary carries none of it; the
      # default build excludes the symbols). The arming tests carry
      # the matching cfg, so this command adds the feature alongside
      # crash-test-seams and the SAME tests run: pins UNMOVED
      # (700/48/59 re-MEASURED at the lane tree with this step's own
      # awk, exit 0, zero failures) — zero tests dropped from any
      # leg.
```

## Envelope 3 — the g1 run-block prose (not moved)

The register's third envelope (audit-head lines 4202–4533) is NOT YAML
comment prose: it is the comment lines interleaved with the pin arithmetic
INSIDE the `Tests (heavy shard g1 ...)` step's `run: |` block — shell
comments that are part of the run scalar, the executed script's own bytes
(the count-gate histories: the astra-merge note, the `expected=` pin
derivations, the sum-control movements). At `98ce99c` the same prose
is 388 comment lines within workflow lines 4412–4799.

Externalizing it would change the run scalar — an executable change, which
the F-37 landing forbids ("NO command changes … if the design seems to need
any executable change, STOP-AND-RECORD with the measured alternative"). The
measured alternative is what shipped: the prose stays inline at the g1 step,
byte-identical (the P3 run-block-interior proof covers it), and this section
is the stop-and-record. The register row's own caveat — the envelopes "are
not deletion ranges" — names exactly this hazard.

---

Archive assembled mechanically (block segmentation grammar + fence emission
in one deterministic pass; the reassembly proof above is its acceptance
gate). Lane record: `reports/dec2-f37-<sha7>.md` in the campaign logs;
register `docs/dec2consolidated.md` §2.6 F-37; rulings `docs/dec2rulings.md`.
