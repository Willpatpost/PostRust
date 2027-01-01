# Engineering index

> [Current product status](PROGRAM-REGISTER.md#product-status) · [Approved development plan](../PostRust-architecture-and-product-plan.md)

[Engine readiness](ENGINE-READINESS.md) maps the workspace to product entry points, verification and gaps. Start there for cross-system work.

Read [AGENTS.md](../../AGENTS.md) before changing the engine. Consult the
[engineering charter](DECISIONS.md#engineering-charter) for the original
mandate, standards and acceptance criteria. The [original directive](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DIRECTIVE.md)
also preserves the historical setup and orchestration instructions.

| Question | Record |
| --- | --- |
| What moved into shared application policy in M2? | [Application behavior and remaining work](PROGRAM-REGISTER.md#m2-application-behavior) |
| Which M1 tests cover Play, SQLite, backup and the GPU? | [Implementation and open gates](PROGRAM-REGISTER.md#m1-implementation-and-remaining-gates) |
| How does journal creation handle contention or an abandoned gate? | [Bootstrap and recovery](DECISIONS.md#persist-race-creation-gate-and-manual-recovery) and [resource limits for reproduction](../MVP-PUSHER-INTEGRATION.md#resource-limits) |
| How do I play the Pusher room and reproduce the M1 checks? | [Controls, replay and the M1 acceptance hold](../MVP-PUSHER-INTEGRATION.md#9-play-the-pusher-room) |
| How do I inspect the street lights, walk collision and 4K frame times? | [Marquee street](DECISIONS.md#marquee-street) |
| How does bloom handle thin lights and odd-sized windows? | [Coverage filter and GPU timings](DECISIONS.md#coverage-bloom) |
| How can a script add a box, inspect saved objects and check a route? | [Room example](../../README.md#build-and-check-a-room-from-the-command-line), [contract and verification](ENGINE-READINESS.md#scripted-scene-editing) |
| How do I run ORBIT and compare bounded district loads? | [Guide](../../examples/night-counter/record_booth/INTEGRATION.md) and [desktop results](DECISIONS.md#orbit-and-districts) |
| Where are the shared counter project, packing, HDR filter and visibility results? | [Marquee](DECISIONS.md#marquee) and [walkthrough](../../README.md#night-market) |
| Where is the imported counter example? | [Asset source](../../examples/night-counter/README.md) and [desktop comparisons](DECISIONS.md#night-counter-asset-study) |
| How do I walk or measure the optional After Rain street? | [Example and controls](DECISIONS.md#after-rain-and-desktop-review-corrections) and [compact pavement measurements](DECISIONS.md#compact-after-rain-pavement) |
| What is active and what has landed? | [Live lanes](PROGRAM-REGISTER.md#live-lanes) and [implementation plan](DEVELOPMENT-PLAN.md) |
| Where is the historical December 19 handoff? | [December 19 handoff](DESKTOP-HANDOFF.md) and [Night Market device checks](DECISIONS.md#night-market-device-checks) |
| Where are the findings and workloads? | [Audit inventory](PROGRAM-REGISTER.md#audit-inventory), [December campaign](PROGRAM-REGISTER.md#december-campaign-and-workloads) and [deferred items](PROGRAM-REGISTER.md#deferred-engineering) |
| What remains after the follow-up audit? | [Five assessments and cold validation decision](DECISIONS.md#follow-up-on-the-five-partial-assessments) |
| How do the ten priorities stand after phase 8? | [Scheduler results, grades and local verification](DECISIONS.md#scheduler-results-and-final-audit) |
| How do I run the park benchmark? | [Boardwalk results and reproduction](DECISIONS.md#boardwalk) |
| What changed after the audit? | [Editor ownership and simulation costs](DECISIONS.md#editor-ownership-and-simulation-costs), [Workload admission and module boundaries](DECISIONS.md#workload-admission-and-module-boundaries), [Ten priorities](DECISIONS.md#ten-priorities) and [editor save measurements](DECISIONS.md#session-writes) |
| Why does a subsystem work this way? | [Decisions and design contracts](DECISIONS.md) |
| What did the owner authorize? | [Dated rulings](RULINGS.md) |
| What could a non-destructive asset collector do, and what may it never touch? | [Asset GC design](DECISIONS.md#asset-gc--the-non-destructive-asset-inventory-and-retention-policy-design-2026-12-15) |
| Where does the source → offline cook → runtime boundary stand, and what did the rendered mip fixture measure? | [G01 cook boundary](G01-COOK-BOUNDARY.md) and [its rulings](DECISIONS.md#g01-cook-boundary--the-sourceoffline-cookruntime-design--the-rendered-mip-fixture--the-one-shop-experiment-2026-12-17-lane-recorded-on-eeg01-cook-the-owners-ruling-6-choose-b) |
| What did the experimental cook + load path and the per-material sampler prototype deliver, and what is their current status? | [G01 cook boundary §10](G01-COOK-BOUNDARY.md), [the COOK-EXPERIMENT rulings](DECISIONS.md#cook-experiment--the-experimental-rgba8-cook--load-path--the-per-material-combined-sampler-prototype-2026-12-18-lane-recorded-on-eegraphics-cook-the-pod-brief-item-4--graphics-b-first-slice-the-owners-graphics--b-the-first-cook-and-sampler-slice-authorization), and [After Rain corrections](DECISIONS.md#after-rain-and-desktop-review-corrections). #332 merged at `a0bd3ee2`; #351 merged at `e1d25f8b`, including the superseded #350 and After Rain candidates. [Desktop follow-up](DECISIONS.md#desktop-decisions-after-pr-353) records the two-device tests and decision to keep attempt history. |
| What is the 40 m street plan, and what does its generated one-shop calibration fixture measure? | [E5 street planning](STREET-PLANNING.md) and [its rulings](DECISIONS.md#e5-street-planning--the-40-m-street-planning-package--the-generated-one-shop-street-module-fixture-2026-12-18-lane-recorded-on-eestreet-planning-off-main-40c77918-the-owner-adopted-handoff-21814363-item-6) |
| Which dependencies may change? | [Elimination order, census and Vulkan migration](FUTURE-SCRIPTING-AND-DEPS.md) |
| How do we qualify a build? | [Portable distribution](ALPHA-PORTABLE.md) and [hardware checklist](ALPHA-PORTABLE.md#windows-and-gpu-checklist) |
| How do I use the editor? | [Editor roadmap](../EDITOR-ROADMAP.md) and [user guides](../README.md) |
| How is historical evidence retained and retrieved? | [D2-S-07 evidence retention](EVIDENCE-RETENTION.md), including the package manifest, absent-package register and fresh-reviewer procedure |

## Foundations review

[Checked Play and routing](ENGINE-READINESS.md#checked-play-and-routing) covers
the saved-project contract, focus handling, and reproducible CPU measurements.
[Decision record](DECISIONS.md#checked-play-consumers) explains the compatibility
boundary. Use the [local commands](../../README.md#running) for macOS SDL isolation.

## Package DAG

The [audit evidence](DECISIONS.md#ten-priorities) records the workspace graph
and its reproduction commands. The [workflow](../../.github/workflows/engine-ci.yml)
and [count self-test](../../scripts/ci-count-gate-selftest.sh) own CI counts.

<!-- drift-check: crate-table -->
| Crate | Normal workspace edges | Direct normal registry dependencies across targets |
|---|---|---|
| engine-core | None | None |
| engine-animation | None | None |
| engine-wasm | None | None |
| engine-wgslc | None (a build-dependency of engine-renderer) | None |
| engine-persist | engine-core | None |
| engine-renderer | engine-core, engine-animation | sdl3, sdl3-sys on Unix |
| engine-shell | engine-core | sdl3, sdl3-sys on Unix |
| engine-slice | engine-core, engine-animation, engine-persist, optional engine-renderer and engine-shell | None |

The renderer's shader build uses the in-tree `engine-wgslc` compiler (its
build-dependency); `naga` is REMOVED entirely (E-6 complete at #291's
merge — the byte-identity proof retired its last graph role, the
dev-side oracle). The direct declarations
and the transitive registry census use different counting rules. The
measured census at main `40c77918` (2026-12-18, #291's merge):
<!-- drift-check: census --> 4/4/0/12/18 — default /
presentation / local-only / build-inclusive / Cargo.lock unique
externals (the E6-5 naga deletion; the dated pre-merge figures stay
in the register's history rows)
([census and elimination order](FUTURE-SCRIPTING-AND-DEPS.md#census-baseline)).

## Verification

Run `cargo fmt --all -- --check` and then strict workspace Clippy as
separate commands. Run the [feature and save checks](DECISIONS.md#feature-coverage-and-reproduction)
and `bash scripts/ci-docs-gate.sh`. Avoid launching differently featured
builds against an executable used by a running integration test. Only the
owner's physical rig can qualify the device-specific checks. The owner
authorized the side-branch CI push on 2026-12-31; exact-head hosted results
are tracked by [PR #363](https://github.com/Willpatpost/PostRust/pull/363) and
the [local review candidate](../MVP-PUSHER-INTEGRATION.md#local-review-candidate).

## Document history

Each original path links to the last version before this consolidation.
Use the right column to find the maintained content or the reason for
retiring a record. Verify the source list with `git ls-tree -r --name-only
4d0fd299 docs` (exit 0, tree `c4436af4eedb4faf618b23f243df6d21722eb2aa`).
Earlier closed records remain available at [the first consolidation](https://github.com/Willpatpost/PostRust/tree/a4ed3fb/docs)
and [the register consolidation](https://github.com/Willpatpost/PostRust/tree/79d5b04/docs).

| Original path within `docs/` | Destination or disposition |
| --- | --- |
| [BLENDER-AUTHORING-WALKTHROUGH.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/BLENDER-AUTHORING-WALKTHROUGH.md) | Retained as [BLENDER-AUTHORING-WALKTHROUGH](../BLENDER-AUTHORING-WALKTHROUGH.md). |
| [EDITOR-ROADMAP.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/EDITOR-ROADMAP.md) | Retained as [EDITOR-ROADMAP](../EDITOR-ROADMAP.md). |
| [EDITOR-UI-UX-PLAN.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/EDITOR-UI-UX-PLAN.md) | [Layout and keyboard operation](../EDITOR-ROADMAP.md#layout-and-keyboard-operation) |
| [EDITOR-VISUAL-REVIEW.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/EDITOR-VISUAL-REVIEW.md) | [Desktop verification](../EDITOR-ROADMAP.md#desktop-verification) |
| [PLAYER-INPUT.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/PLAYER-INPUT.md) | Retained as [PLAYER-INPUT](../PLAYER-INPUT.md). |
| [README.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/README.md) | Retained as [README](../README.md). |
| [WORKBENCH-BASH.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/WORKBENCH-BASH.md) | [Bash completion](../README.md#bash-completion) |
| [WORKBENCH-POWERSHELL.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/WORKBENCH-POWERSHELL.md) | [PowerShell completion](../README.md#powershell-completion) |
| [authoring/import-refused.jpg](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/authoring/import-refused.jpg) | Archived screenshot. The walkthroughs describe the checks in text. |
| [authoring/platform-dpi-175.jpg](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/authoring/platform-dpi-175.jpg) | Archived screenshot. The walkthroughs describe the checks in text. |
| [authoring/quarter-turn-edited.jpg](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/authoring/quarter-turn-edited.jpg) | Archived screenshot. The walkthroughs describe the checks in text. |
| [authoring/quarter-turn-original.jpg](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/authoring/quarter-turn-original.jpg) | Archived screenshot. The walkthroughs describe the checks in text. |
| [authoring/transform-compact.jpg](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/authoring/transform-compact.jpg) | Archived screenshot. The walkthroughs describe the checks in text. |
| [dec2consolidated.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/dec2consolidated.md) | [December campaign and workloads](PROGRAM-REGISTER.md#december-campaign-and-workloads) |
| [depelim-baseline.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/depelim-baseline.md) | [Census baseline](FUTURE-SCRIPTING-AND-DEPS.md#census-baseline) Superseded E-0 counts remain in the original. |
| [depelim-e5-design.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/depelim-e5-design.md) | [Vulkan migration](FUTURE-SCRIPTING-AND-DEPS.md#vulkan-migration) |
| [depelim-e5-inventory.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/depelim-e5-inventory.md) | [Vulkan inventory](FUTURE-SCRIPTING-AND-DEPS.md#vulkan-inventory) |
| [depelim-e5-l2-bootstrap.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/depelim-e5-l2-bootstrap.md) | [Vulkan ownership and seams](FUTURE-SCRIPTING-AND-DEPS.md#vulkan-ownership-and-seams) Raw failure runs and review transcripts remain in the original. |
| [engineering-excellence/ALPHA-PORTABLE.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/ALPHA-PORTABLE.md) | Retained as [ALPHA-PORTABLE](ALPHA-PORTABLE.md). |
| [engineering-excellence/CD-11-F-23-RULED-SHAPE-MAPPING.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/CD-11-F-23-RULED-SHAPE-MAPPING.md) | [CD-11 shape mapping](DECISIONS.md#cd-11-shape-mapping) |
| [engineering-excellence/DECISION-E10-headless-presentation.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-E10-headless-presentation.md) | [E10 headless builds](DECISIONS.md#e10-headless-builds) |
| [engineering-excellence/DECISION-E11-cli-strictness.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-E11-cli-strictness.md) | [E11 command line](DECISIONS.md#e11-command-line) |
| [engineering-excellence/DECISION-E9-interpolated-presentation.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-E9-interpolated-presentation.md) | [E9 presentation interpolation](DECISIONS.md#e9-presentation-interpolation) |
| [engineering-excellence/DECISION-EDITOR-PREVIEW-BUDGET.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-EDITOR-PREVIEW-BUDGET.md) | [Editor preview budget](DECISIONS.md#editor-preview-budget) |
| [engineering-excellence/DECISION-G1-capture-publication-and-surface.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-G1-capture-publication-and-surface.md) | [G1 capture publication](DECISIONS.md#g1-capture-publication) |
| [engineering-excellence/DECISION-G5-color-and-sampling.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-G5-color-and-sampling.md) | [G5 color and sampling](DECISIONS.md#g5-color-and-sampling) |
| [engineering-excellence/DECISION-G8-resource-growth.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-G8-resource-growth.md) | [G8 resource growth](DECISIONS.md#g8-resource-growth) |
| [engineering-excellence/DECISION-M4-journal-as-undo.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-M4-journal-as-undo.md) | [M4 journal undo](DECISIONS.md#m4-journal-undo) |
| [engineering-excellence/DECISION-P2-macos-runtime-stack.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-P2-macos-runtime-stack.md) | [P2 macOS runtime](DECISIONS.md#p2-macos-runtime) |
| [engineering-excellence/DECISION-P5-idempotent-ledger-publication.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-P5-idempotent-ledger-publication.md) | [P5 rotation ledger](DECISIONS.md#p5-rotation-ledger) |
| [engineering-excellence/DECISION-R9-cascade-for-retirement.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-R9-cascade-for-retirement.md) | [R9 cascade retirement](DECISIONS.md#r9-cascade-retirement) |
| [engineering-excellence/DECISION-TEN-PRIORITIES.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISION-TEN-PRIORITIES.md) | [Ten priorities](DECISIONS.md#ten-priorities) |
| [engineering-excellence/DECISIONS.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DECISIONS.md) | Retained as [DECISIONS](DECISIONS.md). |
| [engineering-excellence/DEVELOPMENT-PLAN.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DEVELOPMENT-PLAN.md) | [Development plan](DEVELOPMENT-PLAN.md) |
| [engineering-excellence/DIRECTIVE.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/DIRECTIVE.md) | [Engineering charter](DECISIONS.md#engineering-charter) Historical orchestration steps remain in the original. |
| [engineering-excellence/FOUNDATION-AUDIT-2026-12-06-CONTINUATION.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/FOUNDATION-AUDIT-2026-12-06-CONTINUATION.md) | Findings and follow-ups indexed as FA-01 through FA-27 in the [audit inventory](PROGRAM-REGISTER.md#audit-inventory). |
| [engineering-excellence/FOUNDATION-AUDIT-2026-12-06.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/FOUNDATION-AUDIT-2026-12-06.md) | Findings and follow-ups indexed as FA-01 through FA-27 in the [audit inventory](PROGRAM-REGISTER.md#audit-inventory). |
| [engineering-excellence/FUTURE-APP.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/FUTURE-APP.md) | [Product direction](PROGRAM-REGISTER.md#product-direction) |
| [engineering-excellence/FUTURE-DEPS-AT-SCALE.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/FUTURE-DEPS-AT-SCALE.md) | [Dependency rulings](FUTURE-SCRIPTING-AND-DEPS.md#dependency-rulings) |
| [engineering-excellence/FUTURE-SCRIPTING-AND-DEPS.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/FUTURE-SCRIPTING-AND-DEPS.md) | Retained as [FUTURE-SCRIPTING-AND-DEPS](FUTURE-SCRIPTING-AND-DEPS.md). |
| [engineering-excellence/IDEA-BOARD.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/IDEA-BOARD.md) | [Deferred engineering](PROGRAM-REGISTER.md#deferred-engineering) |
| [engineering-excellence/PROGRAM-REGISTER.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/PROGRAM-REGISTER.md) | Retained as [PROGRAM-REGISTER](PROGRAM-REGISTER.md). |
| [engineering-excellence/R3-RIG-LEG-PREP.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/R3-RIG-LEG-PREP.md) | [Windows and GPU checklist](ALPHA-PORTABLE.md#windows-and-gpu-checklist) |
| [engineering-excellence/README.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/README.md) | Maintained here. |
| [engineering-excellence/REMAINING-AUDIT-ITEMS-2026-12-07.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/REMAINING-AUDIT-ITEMS-2026-12-07.md) | [Audit inventory](PROGRAM-REGISTER.md#audit-inventory) |
| [engineering-excellence/RIG-SESSION-2026-11-30.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-11-30.md) | Completed measurements. See [device follow-ups](PROGRAM-REGISTER.md#device-follow-ups) for outstanding checks. |
| [engineering-excellence/RIG-SESSION-2026-12-01.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-12-01.md) | Completed measurements. See [device follow-ups](PROGRAM-REGISTER.md#device-follow-ups) for outstanding checks. |
| [engineering-excellence/RIG-SESSION-2026-12-04-CD05.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-12-04-CD05.md) | Completed measurements. See [device follow-ups](PROGRAM-REGISTER.md#device-follow-ups) for outstanding checks. |
| [engineering-excellence/RULINGS.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RULINGS.md) | Retained as [RULINGS](RULINGS.md). |
| [engineering-excellence/designs/CA-14-scene-contract.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/designs/CA-14-scene-contract.md) | [CA-14 scene contract](DECISIONS.md#ca-14-scene-contract) |
| [engineering-excellence/designs/R2-D0-scene-document-contract.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/designs/R2-D0-scene-document-contract.md) | [R2 scene document](DECISIONS.md#r2-scene-document) |
| [engineering-excellence/designs/T10-oversized-lane.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/designs/T10-oversized-lane.md) | [T10 oversized objects](DECISIONS.md#t10-oversized-objects) |
