# PostRust implementation handoff for the pre-asset audit

**Scope:** 38 current-tree findings, organized into 27 implementation packages. **Integration branch:** `refactor/engineering-excellence`. **Audited commit:** `a21f6259fdad2ec51ec72e4023c818c0f99eaba1`. The plan is for the agent implementing the audit. At handoff the packages are proposals. The audit's measured failures and baseline counts describe the audited commit.

**Campaign close status (2026-11-29, status-only update): 38/38 findings LANDED VERIFIED across the 27 packages.** Every landing followed the campaign protocol (red witness committed first, orchestrator teeth check on the merged content, shard-enumerated pin companions from measured actuals, a register row); the recursive audit chain **AUDIT-1..11** returned all ACCEPT or ACCEPT-WITH-NOTES with every material finding corrected in-tree (zero open correctives). Integration HEAD `aad7bf3` (== `origin/refactor/engineering-excellence`, the AUDIT-11 register-verdicts commit; the last finding — P5/PERSIST-05 — merged `bca4c05`, steer fold `137d0bc`, companion `b27414b`, its wave CI-verified by run `46297191422` with all five engine-ci jobs green). The master index is the [review register](REVIEW-REGISTER.md). **Closure pending:** the final CI closure run on the final SHA (all five jobs green — the closure gate), then the owner's final integration GO (merge-to-main is the owner's alone) — protocol in [NEXT-STEPS.md](NEXT-STEPS.md); deferred items indexed in [IDEA-BOARD.md](IDEA-BOARD.md).

**First dispatch.** Put one persistence engineer on P1, one simulation engineer on S1, and one Vulkan engineer on G2. If more workers are available, give P2 to a second storage engineer, X1 to a CI engineer, and the G1 capture witness to a graphics test engineer. Give a read-only reviewer the rotation and GPU retry invariants. Start the narrow fixes while other workers gather baseline evidence for the larger changes.

## Orientation for a new orchestrator

Read the [audit index](audits/project-review.md) first. Each package below cites the original finding IDs. The [persistence report](audits/project-review-persistence.md), [simulation report](audits/project-review-simulation.md), and [rendering report](audits/project-review-rendering.md) contain the exact source lines, triggering inputs, observations and limitations. Use the ID together with the report name. This plan's P1, S1, G1 and X1 labels are dispatch codes local to this document. Historical P0–P7, R01, T01 and similar codes in the program register refer to earlier work.

| Area | Entry point and responsibility |
|---|---|
| `engine-core` | Deterministic events, fixed-step player movement, collision, simulation spine, fingerprints and wire utilities. Authoritative logic depends on logical ticks. Rendering, device clocks and diagnostics must stay outside its state. |
| `engine-slice` | Application composition and normal executable. Start at `src/main.rs`, then follow the selected demo. `sim.rs` and `region.rs` run NPCs. `crossing.rs`, `orchestration.rs`, `worker.rs` and `persist_demo.rs` connect live authority to storage. Many bugs arise only after these consumers compose the lower-level crates. |
| `engine-persist` | Journal and confirmation pipeline, revisions, local and SQLite providers, migration, reclamation and recovery. Follow both the write and reopen paths. |
| `engine-renderer` | Public scene admission and frame submission, CPU packing, Vulkan resources, queue submission and readback. Check primary, shadow, reflection, post, overlay and failure paths. |
| `engine-animation` | Pure skeleton, clip and pose evaluation. GPU packing stays in the renderer. The 11-joint procedural rig is a compatibility fixture. |
| `engine-shell` | SDL window state, event pump and audio devices. Keep allocation and blocking behavior of the audio callback bounded. |

The [program charter](DIRECTIVE.md), [decision record](DECISIONS.md) and [program index](README.md) describe the repo's standing invariants and branch discipline. D-EE-09 covers worktree ownership. D-EE-10 covers renderer resources, animation, SDL and default-on SQLite. D-EE-11 covers scheduler locality, historical persistence and trust in summaries. Check the actual tree and the [latest integration log](OVERNIGHT-LOG.md) when an older status description disagrees. The existing integration branch and baseline tag are already established. The rotation-ledger eviction was reverted at `74328f0` after crash/resume and clean histories diverged. P5 starts by reproducing that divergence.

### Day one and resumption after an interruption

1. From the repository root run `git rev-parse --show-toplevel`, `git status --short --branch`, `git rev-parse HEAD`, `git worktree list`, and `cargo metadata --locked --no-deps --format-version 1`. Read `rust-toolchain.toml` (1.99.1 at the audit). If HEAD has advanced, use `git diff --stat a21f625..HEAD`, inspect the affected callers and run the witness on the new base before reopening a finding.
2. Confirm this plan and the four audit reports are available to all workers. They were local documents at authoring time. A fresh Git worktree only receives committed files. The integration owner can checkpoint just these five project documents on the authorized branch or give workers read access to their paths in the integration checkout. Preserve other uncommitted work.
3. Record the starting SHA, platform, available GPU/validation layers and initial test results. The audit ran 815 selected tests on Windows. One separate shell-only vendored SDL build failed, while the combined shell/renderer build and tests passed. Use the current workflow and exact starting revision for count gates. The 815 figure is the audit sample.
4. Resume the existing [finding register](FINDINGS.md), [agent registry](AGENTS.md) and [evidence manifest](EVIDENCE.md). For this campaign, keep a compact row per finding with package, owner, worktree, tested base, status, integration SHA, command or artifact and next unverified check. The table below seeds the assignments. After a merge, check the branch and evidence before updating status. After a restart, recover from these rows and worktrees.
5. Run targeted witnesses first. Persist each red case or baseline, then the smallest working fix, then integrated verification. A quota-limited session should leave a reviewable commit or clearly labeled partial state and the exact next test. Never exhaust the budget producing a new inventory of already-reviewed code.

### Dispatch and integration

The orchestrator owns the integration checkout and creates each lane worktree at an identified base before assigning it. One possible command from the integration checkout is `git worktree add -b ee/review-p1 ../PostRust-review-p1 HEAD`, after checking the branch and path are free. Give the worker the **absolute worktree path**. Have it confirm its root, branch and HEAD before editing. Keep existing worktrees intact. The implementation destination for this handoff is the engineering-excellence branch. Promotion to main follows the owner's separate integration decision.

Use as many independent workers as the host and review capacity support. One writer owns any shared source file at a time. Others can independently implement non-overlapping tests, design a fixture, measure a clean baseline or review a diff. Run performance measurements serially per device, and bound concurrent native builds to available RAM and disk. Use the existing integration gate and count-update discipline. The coordinator owns shared workflow pins, program ledgers and conflict resolution.

| Package | Finding IDs owned | Earliest productive work and integration dependency | Status at campaign close |
|---|---|---|---|
| P1 | PERSIST-01 | Start now. Establish the durable-pointer/rebind authority rule. | **LANDED VERIFIED** — merged `0e816b1`; AUDIT-1 ACCEPT |
| P2 | PERSIST-04, PERSIST-06, PERSIST-07 | Start now in migration code. Deliver identity, atomic seal and streaming copy in independently reviewable commits. | **LANDED VERIFIED** — merged `a7657e5`; AUDIT-3 spot ACCEPT |
| P3 | PERSIST-02 | Capture failing bound backup now. Integrate any shared recovery or rebinding changes after P1. | **LANDED VERIFIED** — merged `8906331`; AUDIT-3 ACCEPT |
| P4 | PERSIST-03 | Establish publication workload now. Agree generation lifetime with P1 and the worker consumer before changing snapshot storage. | **LANDED VERIFIED** — merged `f34bfaa`; AUDIT-6 ACCEPT |
| P5 | PERSIST-05 | Start the historical crash/retry witness now. Land eviction after P1 and agreement with P4 on pins and retention. | **LANDED VERIFIED** — merged `bca4c05` + steer fold `137d0bc` + companion `b27414b`; AUDIT-11 ACCEPT |
| S1 | SIM-01 | Start now. Publish the time/debt contract for S3 and S7. Coordinate `persist_demo.rs` with X2. | **LANDED VERIFIED** — merged `441136d`; AUDIT-3 ACCEPT |
| S2 | SIM-02, SIM-05, SIM-06 | Start now in region/NPC code. Land input admission and arithmetic before the versioned fingerprint comparison. | **LANDED VERIFIED** — merged `1e9df3f`; AUDIT-2 ACCEPT |
| S3 | SIM-07, E7 | Start the frame-grouping and reset witnesses now. Integrate tick-observer changes against S1's driver contract. | **LANDED VERIFIED** — merged `403390b`; AUDIT-4 ACCEPT-WITH-NOTES |
| S4 | SIM-03 | Inventory consumers and take baseline now. Coordinate `spine.rs` with S5 and `sim.rs` with S1. | **LANDED VERIFIED** — merged `3ce83cb`; AUDIT-6 ACCEPT |
| S5 | SIM-04 | Capture the canonical plan and unrelated-work baseline now. Reserve `crossing.rs` after P1 and scheduler ownership with S4. | **LANDED VERIFIED** — merged `e878bf6`; AUDIT-8 ACCEPT |
| S6 | SIM-08 | Baseline the actual collider distribution now. Serialize edits to `player.rs` with the player-driver lanes. | **LANDED VERIFIED** — merged `64f35c3`; AUDIT-9 ACCEPT |
| S7 | E9 | Design presentation snapshots now. Integrate after S1/S3 supply time and reset semantics and X3 supplies persistent visibility. | **LANDED VERIFIED** — merged `11366d1`; AUDIT-9 ACCEPT |
| G1 | R1, R3 | Capture and surface-capability tests can start now. Reserve frame/slot code alongside G2. Establish reliable readback before using captures to revise pixel oracles. | **LANDED VERIFIED** — merged `136c8cc`; AUDIT-11 ACCEPT |
| G2 | R6 | Start now. Fix rejected population updates before G7 changes caching. | **LANDED VERIFIED** — merged `7d88941`; AUDIT-1 ACCEPT-WITH-NOTES |
| G3 | R5, R9 | Public admission and shadow-math witnesses can start now. Land before G4 broadens accepted scenes. | **LANDED VERIFIED** — merged `937a571`; AUDIT-5 ACCEPT-WITH-NOTES |
| G4 | R4 | Design admitted primitives now. Land after G3, coordinate scene generations and retirement with G8. First support the new scene shapes, then replacement. | **LANDED VERIFIED** — merged `bcc27bf` + touchup `5c95c7e`; AUDIT-7 ACCEPT-WITH-NOTES |
| G5 | R2 | Start color swatches and transfer references now. Integrate texture roles with G4 and capture verification with G1. | **LANDED VERIFIED** — merged `53216d8`; AUDIT-7 ACCEPT |
| G6 | R8 | Pure animation admission can start now. Reserve renderer palette changes with G4/G7 and keep CPU/GPU layout in sync. | **LANDED VERIFIED** — merged `54ecce7`; AUDIT-6 ACCEPT |
| G7 | R7 | Baseline the real adapter now. Land after G2. Coordinate skin palette representation with G6 and buffer lifetimes with G8. | **LANDED VERIFIED** — merged `50c8fa3` + companion `726a573` (orchestrator teeth x2, three shards MEASURED; the audits used its logs as baseline, not scope) |
| G8 | R10 | Baseline staging pressure now. Share one resource-retirement contract with G4. Serialize Vulkan arena edits with G7. | **LANDED VERIFIED** — merged `7223f9d`; AUDIT-9 ACCEPT-WITH-NOTES |
| G9 | R11, E8 | Measure static rebuilds now. Land against G4's primitive contract and G1's capture oracle. | **LANDED VERIFIED** — R11 merged `4720f6f` (AUDIT-10 ACCEPT); E8 merged `444d395` + corrective `8760724` (AUDIT-10 ACCEPT-WITH-NOTES, AUDIT-11 ACCEPT) |
| X1 | E1, E4 | Start now. Own maintained docs and shared workflow edits. Refresh examples once X5/X6 settle. | **LANDED VERIFIED** — merged `3334b02`; AUDIT-4 ACCEPT |
| X2 | E5 | Start now. Share evidence schema and `persist_demo.rs` ownership with S1 and persistence lanes. | **LANDED VERIFIED** — merged `f258e66`; AUDIT-7 ACCEPT |
| X3 | E2, E6 | Start now. Shell input and audio can use different workers. Coordinate the slice loop edits with S3/S7. | **LANDED VERIFIED** — merged `7e89def`; AUDIT-5 ACCEPT |
| X4 | E3, E12 | Start baseline measurements now. Adjust statistics after S1/S2 release `sim.rs`/`region.rs`; preserve comparable before/after data. | **LANDED VERIFIED** — merged `519da67`; AUDIT-8 ACCEPT |
| X5 | E11 | Start the CLI compatibility corpus now. Merge parser changes before X6 changes feature-dependent dispatch. | **LANDED VERIFIED** — merged `1b03876`; AUDIT-7 ACCEPT |
| X6 | E10 | Inventory dependencies now. Land default-on presentation and headless-only routes after X5, coordinating any moves of files still owned by other packages. | **LANDED VERIFIED** — merged `e388f40`; AUDIT-8 ACCEPT-WITH-NOTES |

When a worker finishes early, assign the next dependency-ready package or an independent review. The table allows preparatory work before a dependency lands. It does not require waiting for a whole wave.

### Worker brief and return format

Copy this brief into the assigned worker's context and fill in the brackets. Include only the relevant package, audit section and adjacent prerequisite decisions.

```text
Implement [package and finding IDs] at [absolute worktree] on [branch/base SHA].
Read [audit section], the package specification, direct callers, and named tests.
You own [paths/symbols]. Coordinate shared-file changes with [owner].
Reproduce [failure or baseline]. Implement the normal public/application path.
Preserve [ordering, wire, pixel, lifetime or admission invariants].
Run [targeted tests] and capture [expected result and workload].
Commit reviewable changes on your lane. Return the base and commit, files,
before/after witness, exact commands and statuses, measurements, tradeoffs,
and the next check that requires the integration tree or target hardware.
```

For integration, inspect the diff, reproduce the decisive witness, check affected callers and re-run the relevant gates on the merged tree. Have a different agent review changes to authority, persisted formats, Vulkan lifetime, shader/color baselines and fixed-step semantics. Where an existing corpus is supposed to be byte-identical, keep the old oracle until a differential test proves parity. For intentional changes such as corrected display transfer, record the reference calculation, expected visual delta and matched capture before updating a golden.
