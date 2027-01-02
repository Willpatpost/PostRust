# Program register

Use [live lanes](#live-lanes) for current assignments and [rulings](RULINGS.md)
for authority. Add work here. Keep an item's original ID when it crosses campaigns.

- [Audit inventory](#audit-inventory)
- [Implementation and acceptance](#implementation-and-acceptance)
- [Deferred engineering](#deferred-engineering)
- [Product direction](#product-direction)
- [December campaign and workloads](#december-campaign-and-workloads)

The original dates, proposals and dispositions below the lane table belong
to their recorded baselines. Check subsequent landings before treating an item
as open. The December 7 inventory reconciles the two foundation audits at
`a61422b`, updated through `26498ea`. Later work includes asset-inclusive backup
(FA-11), unchanged saves (FA-24), schema step 2 (#242) and the [review of
FA-02, FA-07, FA-08, FA-19, FA-26 and FA-27](DECISIONS.md#ten-priorities).
Merge history can be checked with `git log --merges --oneline 4d0fd299`
(exit 0, tree `c4436af4eedb4faf618b23f243df6d21722eb2aa`).

**Integration protocol** the lead reviews and merges every PR on
all required CI checks verified; the owner is veto-holder; lanes never merge, never
`--admin`; one dedicated worktree per lane (the integration checkout never a
write surface); one writer per file per lane; `origin/main` re-checked and
folded before every landing; the `engine-ci.yml` pen order for pin
companions stands; rulings arrive as commits on main — pull before acting on
a gated item.

## Product status

The owner approved the [full architecture and product plan](../PostRust-architecture-and-product-plan.md)
and milestone pushes on `mvp/pusher-integration`. Follow [PR #363](https://github.com/Willpatpost/PostRust/pull/363)
for the rolling head. Older entries below retain their original scope.
The reference to “current main” in owner-maintained AGENTS.md dates to #359.

### M1 implementation and remaining gates

The [M0 commit](https://github.com/Willpatpost/PostRust/commit/cd0d28473c54c0c3b15f8d928c854345c52d716e)
passed [28/28 hosted jobs](https://github.com/Willpatpost/PostRust/actions/runs/53063990990).
The following M1 changes are ready for review. The milestone stays open
until the required physical and independent evidence is accepted.

| Boundary | Witness | Outstanding |
| --- | --- | --- |
| Checked Play | [Hub tests](../../crates/engine-slice/src/app/hub/battery.rs) compare a working parent and child against saved transforms through Stop, save and reopen. Pusher compares individual ticks, batched frames without audio and scripted inputs including jump, look, focus cancellation and recontact. [Play and swapchain tests](../MVP-PUSHER-INTEGRATION.md#m1-play-and-swapchain-replacement) cover outstanding ticks, a paused step and frozen-pose replacement. [Focus recovery](../MVP-PUSHER-INTEGRATION.md#m1-focus-recovery) covers queued presses and relative motion across inactive polls. | Physical focus and pointer recovery across platforms. |
| SQLite | [Configuration and commit decisions](DECISIONS.md#m1-sqlite-configuration-and-transaction-outcomes) cover typed refusal before file creation, cleanup semantics and SQL extension denial. | Other hosts verify their platform counts in CI. |
| Recovery | [Interruption and retention tests](../MVP-PUSHER-INTEGRATION.md#m1-interruption-and-retention-checks) cover import, backup, restore, the oldest of 128 undo steps, the next eviction and an active reader spanning SQLite reclamation. [Restore ownership](DECISIONS.md#m1-restore-directory-ownership) covers linked destinations, exclusive claims and rollback with borrowed directories. [Backup isolation](DECISIONS.md#m1-backup-isolation) checks the pair without adjacent SQLite files. | Long-duration disk and memory recovery, real power interruption and valuable-data approval remain separate. Use disposable projects only. |
| Graphics | [Device protocol and comparisons](../MVP-PUSHER-INTEGRATION.md#architecture-milestone-m1-graphics-comparison) retain raw depth and exact color comparisons. [Linux CI evidence](../MVP-PUSHER-INTEGRATION.md#m1-linux-graphics-evidence) separates Pusher color, shadow and verification exits and checks Marquee indexing and culling separately. | [Filtered packing](../MVP-PUSHER-INTEGRATION.md#m1-filtered-panel-correction) matches the 14 original Apple M1 debug views locally. Independent review, physical depth, listening and merge remain pending. |

### M2 application behavior

The owner authorized starting M2 after the M1 implementation pass.
The [movement policy](../../crates/engine-slice/src/movement.rs) and
[interactive mapping](../../crates/engine-slice/src/player_controls.rs)
follow the [application ownership decision](DECISIONS.md#m2-movement-policy).
M1 physical and independent acceptance remain open. See the
[scope and verification notes](../MVP-PUSHER-INTEGRATION.md#m2-movement-and-controls)
and the [constructor inventory](../MVP-PUSHER-INTEGRATION.md#m2-presentation-ownership-inventory).
Preview lighting shares the original bias with corner and garage.
[Shared presentation lifetime](DECISIONS.md#m2-presentation-lifetime)
covers the [migrated production modes](../MVP-PUSHER-INTEGRATION.md#m2-presentation-migration).
The public census tuple remains available to device tests. CI and native
device results remain separate from the source inventory.
[Checked Play startup](DECISIONS.md#m2-checked-play-startup) now resolves
editor and saved poses through the same admission path and checks the
collision world before creating the runtime. The viewport keeps the checked
proxies. The [derivation workload](../MVP-PUSHER-INTEGRATION.md#m2-checked-play-derivation)
and [paired tick checks](DECISIONS.md#m2-paired-play-tick) ran locally.
The campaign comparison covers elapsed-time debt, region changes,
publication, recovery and retry. No new recording API was added.

#### M2D verification candidate

[Run 53205895833](https://github.com/Willpatpost/PostRust/actions/runs/53205895833)
failed on `cbe1cc84`. The two exact regressions exited 101 on tree
`5503a8af8d28540f95e5c4c3193c1e752b0e9ca0` and 0 on test-only tree
`bb4838bea966460a8eeb67588e522fd88796101b`. The Play control now
distinguishes pitch. The journal test checks the recovered epoch-2
covering against the live state after refusal and compares the schedule
again after retry. The [commands, exits and run lookup](../MVP-PUSHER-INTEGRATION.md#m2d-verification-candidate)
include the macOS SDL harness rerun. Both heavy shards matched their
existing pins. Match [PR checks](https://github.com/Willpatpost/PostRust/pull/363/checks)
to the exact candidate SHA before citing a hosted result.

Physical, independent-review, valuable-data, distribution and merge
holds remain open. Next is PERSIST-01 (literal SQLite backup destinations),
then CORE-01/02 restore integrity and WGSL-01/02 compiler correctness.

### M0 baseline

On 2026-12-31, `git rev-parse origin/main origin/main^{tree} HEAD HEAD^{tree}`
identified main #362 `0c7e6c72` (tree `3f6eca58553ce08f0dcc525ecb95a1d8c948b797`)
and MVP `f8212515` (tree `43f89745cf726b8b050656543c82a39e4cc584fd`).
`git merge-base --is-ancestor origin/main HEAD` exited 0.
[Hosted run 53018902185](https://github.com/Willpatpost/PostRust/actions/runs/53018902185)
passed 28/28 on that MVP commit. GitHub's [main branch summary](https://api.github.com/repos/Willpatpost/PostRust/branches/main)
listed 25 required contexts (three platform jobs, nine tests shards, nine heavy shards,
four configuration jobs). The full protection endpoint returned 403. No settings changed.

| Surface | Current owner and scope |
| --- | --- |
| Product | `engine-slice/src/app/hub/run.rs` owns the desktop shell and renderer. The hub uses working transforms. `project_cli.rs` and `app/pusher_replay.rs` use saved inputs. Both reach checked `ProjectService` derivation. |
| Movement | `app/play.rs` owns paired movement and dynamics. `player_demo` still supplies defaults and input mapping. Preview uses `corner_demo` shadow bias. M2 owns extraction. |
| Campaign | `sim.rs` schedules elapsed work. `orchestration.rs` gates durable progress. Preserve these distinct clocks. |
| Other assemblies | Render, corner, garage, encounter, combat, playable, player and persistence demos construct presentation locally. Window demo uses shell only. Census, encounter benchmark and Pusher device probes have their own measurement boundaries. Inventory with `git grep -nE 'ShellApp::new|Renderer::new' -- crates/engine-slice/src` (exit 0 at the MVP baseline). |

### Reproduction and holds

Use the [monitored setup](../MVP-PUSHER-INTEGRATION.md#resource-limits). Save each
binary before rebuilding at the same path. On macOS the following commands
exited 0 with the M0 probe against the baseline binaries. CI repeats the
comparison on Linux and Windows. This exercises CLI processes only.

```bash
pusher_run cargo build --locked -p engine-slice
cp "$CARGO_TARGET_DIR/debug/engine-slice" "$d/base-default"
pusher_run cargo build --locked -p engine-slice --no-default-features --features sqlite
cp "$CARGO_TARGET_DIR/debug/engine-slice" "$d/base-sqlite"
pusher_run python3 -X utf8 scripts/verify-pusher.py "$d/base-default" "$d/base-sqlite"
```

| Evidence | Disposition |
| --- | --- |
| Plain room and selection | `python3 -X utf8 scripts/verify-foundations.py` on each binary, exit 0 and identical stdout (`cmp`, exit 0). |
| Pusher | `verify-pusher.py` pins the 150-tick bytes and challenges selection, missing collider, edited spawn, a changed impact and corrupt skin and collider files. |
| Broader corpus | Existing hub tests cover empty scenes, reparenting, blocked spawn and failed import. `pp_b1_backup` and `cli_corpus` cover asset recovery. Extend these in M1 before changing application structure. |
| Independent source review | Pending for the milestone changes. Collect exact diff, base, candidate and reviewer verdict. |
| Physical graphics | **HOLD** for independent Pusher depth at 3 × 10⁻⁷. The 2.38 × 10⁻⁷ figure is owner-reported. See the M1 follow-up above for separate Marquee evidence. |
| Listening and sustained hardware | Pending listening review and controlled native-panel qualification. |
| Valuable projects, distribution and merge | Separate owner decisions remain on hold. Use disposable projects. |


## Marquee street merge #362

Merged at `0c7e6c72` after #361 (`7845514a`). [Marquee street](DECISIONS.md#marquee-street)
records the free look controls, fixed contact geometry, pavement lighting,
4K evidence and the original MoltenVK comparison. The changes live in
`crates/engine-slice/examples/night_market`.

## Coverage bloom

Based on #360 (`87d87aa0`). [Coverage bloom](DECISIONS.md#coverage-bloom)
records the optional After Rain filter, shader and test pins, capture
comparisons and device timings. Existing projects keep centre sampling.

## MVP pusher integration

Based on `0c7e6c72ac710c649bb766569095e48bc15e4556` (`origin/main` at branch
creation). [The MVP plan](../MVP-PUSHER-INTEGRATION.md) records the pusher
walking skeleton, renderer correctness work, subsystem MVP order, orchestrator
rules, and M1 baseline runbook. Branch: `mvp/pusher-integration`. Status:
**Independent physical acceptance and merge remain on hold.** The
[follow-up to `55b05b2c`](DECISIONS.md#public-bootstrap-and-the-error-contract)
protects the crossing's pre-binding read, shares the creation deadline
and preserves the primary journal failure through the standard error
chain. The [resource runbook](../MVP-PUSHER-INTEGRATION.md#resource-limits)
separates Mac settings from the pod allocation. The owner authorized
committing and pushing these corrections for CI. The latest prior
[hosted run](https://github.com/Willpatpost/PostRust/actions/runs/53012495181)
succeeded on `55b05b2c` only. Follow PR #363 for the new head.

The [room and evidence](../MVP-PUSHER-INTEGRATION.md#9-play-the-pusher-room)
cover the bounded GLB importer (`14bebff7`), collider assignment, Play,
impact and replay (`74508238`), native device legs (`b188539e`) and saved
room capture plus cross-host pins (`8de68bc3`). The
[editor and shadow checks](../MVP-PUSHER-INTEGRATION.md#editor-and-shadow-verification)
at `839775ce` cover redo, selection, duplicate and repair behavior, preview
limits and the owner-reported M1 measurements. The independent review of
`5ceaf01b` requested changes. The [local candidate](../MVP-PUSHER-INTEGRATION.md#local-review-candidate)
at source tree `b23fb836b15185142da27997b6c9d105c7359ece` addresses the
reported gaps with regenerated local evidence; local focused exact-diff
sessions reported closure in the sealed review report, not fresh-root
integration acceptance. The local `engine-persist` creation-gate correction
uses bounded acquisition and explicit owner-directed manual recovery; sealed
stress records report 1,800 parallel and 100 sequential attempts with zero
failures. The complete patch, including the new shader test module, and its
fresh-archive reproduction are recorded in
`/Users/willpatpost/.local/state/opencode/pusher-review-candidate/manifest.json`.
The Git commit alone does not contain the raw local evidence or intermediate
Git objects; independent verification requires the sealed package and access
to those objects. The owner authorized the branch push on 2026-12-31. Code head
`c97f7efe0d0a1d71dd671d7aef63b3d7a80786e6` passed hosted run `52901704234`
with 28/28 checks and PR #363 reported `clean`; exact-head results for later
heads are tracked by [PR #363](https://github.com/Willpatpost/PostRust/pull/363).
No independent physical acceptance or merge approval is claimed. See the
decisions for [Pusher corrections](DECISIONS.md#pusher-review-corrections)
and [creation-gate recovery](DECISIONS.md#persist-race-creation-gate-and-manual-recovery)
for guard behavior and custody limitations.

## Historical status — 2026-12-28 (main `5e58d811`)

- The PR **#359** baseline is merge `5e58d811dcb99f08fedda78cf0ad98317afde77c` (tree `494295b886722edbb14b32c16cde8f58e76d308d`), with parents `f59c8c67` (#358) and `d02207bc`. Git ancestry checks confirm #357, #358, `04d3ebf4`, and `86de0172` are ancestors of this HEAD.
- E-6 is **complete**: #291 merged at `40c77918`, naga is removed, and `bash scripts/dep-census.sh` re-measured **4/4/0/12/18** at #359 on 2026-12-28. The completion record is in [DECISIONS](DECISIONS.md#e-6-completion--the-hand-rolled-wgsl-shader-compiler-naga-deleted-2026-12-18-the-arc-e60e65-merged-40c77918-the-98th-landing) and [FUTURE-SCRIPTING-AND-DEPS](FUTURE-SCRIPTING-AND-DEPS.md#the-e-6-completion-record-2026-12-18--the-arc-closed-at-40c77918).
- Ordinary attach selects `PerMaterialSamplers` (#332); PRCOOK02 is the experimental cooked format. The accepted AliasFlood bound is 64 total loose-parsable names, and Rotate/Scale have recoverable undo ops. D2-F-24 stage 2, L5(a)/L6(a), REBOUND, the E65 PASS, and the later legacy-overlay closure are all recorded below; older contrary text is dated history.
- The lane table below is an append-only campaign record. Dated OPEN/CANDIDATE text is historical; the latest truth-up on each row and the product status above govern present work.

## Earlier landings

- **depelim E-0..E-4** (#189–#195, #202): the census gate + baseline;
  `font8x8`, `bytemuck`, `sha2`, `rusqlite` eliminated — **4 of 5 targets**;
  census pinned **7/7/0/45/55**; local-only ZERO since E-2; E-4 lead-verified
  first-hand 2026-12-07, zero discrepancies
- **depelim E-5 consumer migration** (L1 #199; the L2–L3q landing series
  through #260 `9e9a2eb6`; residue sweep #263 `03fad870`; final-removal prep
  #264 `729bee36` + #265 `45d01f24`): **all 21 consumer modules on the
  hand-rolled FFI chain, residue swept** — the final ash + libloading
  removal **MERGED as #266 at `57fc375f`** (2026-12-14; DE-4 sign-off
  received; `ash` + `libloading` retired)
- **dec2 C0–C5, Harnesses, R2-D0/D1/D2, R3 prep, R4-1a, CD-11** (#144–#184):
  the audit-consolidation campaign's landed waves ([campaign findings](#december-campaign-and-workloads), the six-audit view in
  [the inventory](#audit-inventory))
- **The 2026-12-07 dependency end-state rulings** (#201):
  [Dependency rulings](FUTURE-SCRIPTING-AND-DEPS.md#dependency-rulings) — the hand-rolled WASM
  interpreter + the hand-rolled WGSL shader compiler, the SDL3-carve-only
  ledger
- **The docs consolidation** (pass 1 = #205, 62 files removed, permalinked at
  `a4ed3fb`; pass 2 = December 7, the register/rulings merges, the four
  source files permalinked at `79d5b04`)

## Live lanes

**Engine foundations.** [PR #357](https://github.com/Willpatpost/PostRust/pull/357)
merged at `d586dc7c4b542cb24aa002d30074633c5217de64`.
[PR #358](https://github.com/Willpatpost/PostRust/pull/358) merged at
`f59c8c67d077d8d412c03a282ed284409e2757c8` with the
[checked Play and pointer changes](ENGINE-READINESS.md#checked-play-and-routing).
On `ee/marquee-neighbourhood`, [scripted scene editing](ENGINE-READINESS.md#scripted-scene-editing)
at `04d3ebf4` adds saved object inspection, box creation and route selection.
[Presentation-only verification](ENGINE-READINESS.md#presentation-without-sqlite)
at `86de0172` extends Clippy to integration targets.
Physical pointer recovery and GPU validation remain open.
Play collision snapshots, shadow casters, room routes, P5 segment construction
and public-command parity are implemented. Mesh shapes, multi-body Play,
project replay and live streaming remain open. No release sign-off.

| Lane | Item | Branch | PR | Status |
|---|---|---|---|---|
| ORBIT and districts | [Desktop evidence and limits](DECISIONS.md#orbit-and-districts) | `ee/marquee-neighbourhood` | [#357](https://github.com/Willpatpost/PostRust/pull/357) | **MERGED at `d586dc7c4b542cb24aa002d30074633c5217de64` (2026-12-24T05:47:41Z)** after 28/28 successful checks at `34b2e4a69c0e3bb0d5cd34b420b38d62b0c9385e`; normal merge parents `5b3bdc9891aca0fc48b9470e9934944bce99ed73` and `34b2e4a…`, tree `12901ba2f2decc6875d8bee124080971d11d0f0a` unchanged. Continuation in [#358](https://github.com/Willpatpost/PostRust/pull/358). Will owns subsequent merges. |
| Desktop graphics | [Marquee](DECISIONS.md#marquee), [Night counter](DECISIONS.md#night-counter-asset-study) and [compact pavement](DECISIONS.md#compact-after-rain-pavement) | `codex/marquee` | #356 | Merged at `5b3bdc9891aca0fc48b9470e9934944bce99ed73` (tree `e4df3e19115985ee6ba968927ed1c892c8d1c856`, `git rev-parse '5b3bdc98^{tree}'` exit 0). |
| Desktop | Sign safety, release tests and [After Rain](DECISIONS.md#after-rain-and-desktop-review-corrections) | `ee/after-rain-candidate` (includes `ee/desktop-followup-20261221` and `codex/rain-street`) | #351 | **MERGED #351 at `e1d25f8b9742f0a6eb8b1b5f8a0b0137eacc9b27` (2026-12-22, 02:16Z)** — exact head `a4c88b9abe5ea2683eeb4e1945d9f6a36fa76596`; fresh independent review (NANO-3) APPROVE; hosted CI run `50912633772` 28/28 success. The earlier `eb55377a` / `d5851b5e` candidate wording is historical. [Retain failed upload history](DECISIONS.md#failed-upload-history). Broader performance and visual qualification remain separate. |
| Ten-priority review | [Acceptance criteria and measurements](DECISIONS.md#ten-priorities) | — | #250 | Merged at `4d0fd299` |
| Follow-up audit | [Results, checks and remaining decision](DECISIONS.md#follow-up-on-the-five-partial-assessments) | `codex/docs-and-scalability` (merged) | #252 | **MERGED at `64766cfb`** — four findings closed on the measured paths. Fresh-open integrity still scales with retained history. |
| Scheduler and audit | [Measured changes and grades](DECISIONS.md#scheduler-results-and-final-audit) | `codex/docs-and-scalability` (merged) | #252 | **MERGED at `64766cfb`** — phases 6–8 complete. Cold validation and mixed-load capacity remain open. |
| Editor, renderer and scheduler | [Editor ownership and simulation costs](DECISIONS.md#editor-ownership-and-simulation-costs) | `codex/docs-and-scalability` (merged) | #252 | **MERGED at `64766cfb`** — phases 3–5, including the Boardwalk benchmark. Physical frame checks remain open. |
| Sustained workload and C4 splits | [Workload admission and module boundaries](DECISIONS.md#workload-admission-and-module-boundaries) | `codex/docs-and-scalability` (merged) | #252 | **MERGED at `64766cfb`** — workload admission + the C4 splits landed. |
| Editor saves and documentation | [Session verification and tests](DECISIONS.md#session-writes) | `codex/docs-and-scalability` (merged) | #252 | **MERGED at `64766cfb`** |
| E-5 (L2..n) | the ash elimination arc, per the ratified design §8 migration order; the FINAL ash-removal landing carries DE-4 (the owner-rig gate: capture-publication byte-equality, GPU timestamps live, the Vulkan allocation census byte-identical, the CD-05 corner route re-run on the physical GPU) — **no merge before the rig session**; SPIR-V pins untouched throughout | `ee/depelim-e5*` | #199 + the E-5 series through #260, #263–#265 | **CONSUMER MIGRATION + RESIDUE COMPLETE** — all 21 consumer modules on the hand-rolled FFI chain (L3q #260 `9e9a2eb6`); residue sweep #263 `03fad870`; final-removal prep #264 `729bee36` + #265 `45d01f24`. **THE ARC IS COMPLETE — the final ash + libloading removal MERGED as #266 at `57fc375f`** (2026-12-14; DE-4 sign-off received; `ash` + `libloading` retired) ([design and inventory](FUTURE-SCRIPTING-AND-DEPS.md#vulkan-migration)) |
| E-6 | the naga elimination — the hand-rolled WGSL shader compiler (DE-6 reopened 2026-12-07; charter [Dependency rulings](FUTURE-SCRIPTING-AND-DEPS.md#dependency-rulings) §4): WGSL-only (the four legacy GLSL pairs migrate first), the SPIR-V backend + WGSL layouter + coordinate epilogue, byte-identity by construction, every SPIR-V pin moves with measured rationale, closing owner-rig pixel-identity gate | `ee/depelim-e6` | #275, #280, #282, #284, #285, #290, **#291 MERGED `40c77918` (the 98th landing — the official naga deletion; the owner's signed pixel-identity verdict PASS, the decision package `5a9d9bfb5c37875d1a606ed11b1896e0cb1c13e2b79f5d245134a5a877343ade`)** | **COMPLETE — the arc E6-0..E6-5 landed** (the `engine-wgslc` crate on main: the WGSL corpus, the frontend, the layouter, the emitter, the E6-4 byte-identity qualification — the emitter byte-identical to naga's, the build switched — and E6-5's naga removal at #291 `40c77918`, gated through by the owner's signed rig verdict [the E-6 completion record in DECISIONS]). The census at the merged tree: <!-- drift-check: census --> **4/4/0/12/18** (measured at `40c77918` by the standing orchestrator; the dated `4/4/0/12/50 at 7bc43b19` history rows stay dated) |
| D7 · Legacy overlay pair | [Focused legacy draw](DECISIONS.md#legacy-overlay-and-street-reports) | `codex/desktop-street-and-samplers` | #325 | **MERGED #325 at `3f6d7ff1` (2026-12-19, 19:44Z)** — the focused legacy overlay shipped with the #325 batch. **THE OPEN COVERAGE ITEM IS CLOSED (2026-12-20, the E-6 named residual — the legacy overlay pair never drawn on physical adapters; [the E-6 completion record](DECISIONS.md#e-6-completion--the-hand-rolled-wgsl-shader-compiler-naga-deleted-2026-12-18-the-arc-e6-0e6-5-merged-40c77918-the-98th-landing) carries the closure note):** the owner's Windows rerun drew the focused `legacy_overlay_draws` leg (the test-only selection of the original overlay pair) on BOTH physical adapters at main `5a89be96` — `rtx/legacy exit=0` + `amd/legacy exit=0` (`cargo test --offline --locked -p engine-renderer --lib legacy_overlay_draws -- --ignored --nocapture`; RTX 5070 Ti + integrated Radeon; retained witnesses `commands.txt` + `START-HERE.md` + `REVIEW.md` in `~/.local/state/opencode/desktop-evidence-5a89be96/` — the package's earlier `*/overlay` exit-101 legs were setup retries, excluded from the measured set per the package's own note). Production stays on the atlas; the signed E65 scope unchanged (the rerun review's own words: "Keep production text on the atlas. Leave the signed E65 scope unchanged"). Historical #291 scope unchanged. |
| D2 and D6 · Desktop | [Fresh restore and draw](DECISIONS.md#fresh-restore-and-draw) and [Night Market](DECISIONS.md#night-market-device-checks) | `codex/desktop-street-and-samplers` | #325 | **MERGED #325 at `3f6d7ff1` (2026-12-19, 19:44Z)** — the former "feature branch awaiting review" note truthed to its actual disposition (the desktop review's maintenance item): Night Market, the GPU restore comparison and the focused legacy overlay shipped. [Publication, streaming and replay follow-up](DESKTOP-HANDOFF.md) remains open; the review's per-PR remaining items ride the #326–#334 rows and the retained package review. |
| D1 · Sampler candidate | [Ordinary versus explicit B](DECISIONS.md#held-sampler-candidate) | `ee/sampler-default` (head `c7133f9d`; the candidate `645cff7f`, R1-corrected; formerly `codex/per-material-candidate`) | #332 | **MERGED #332 at `a0bd3ee2b8c39b5d1cdbbe4e0f08a692a3ac9074` (merged `2026-12-21T19:09:12Z`; head `e49f8fbea6e8ea4dfa03b84524c94b1064889b18`) — CURRENT STATUS 2026-12-23, re-verified by `gh pr view 332` exit 0. Source base/head `5b3bdc9891aca0fc48b9470e9934944bce99ed73`, tree `e4df3e19115985ee6ba968927ed1c892c8d1c856`; evidence `/home/coder/orchestration/campaign/evidence/docs-truth/CLAIMS.md` and `pr-332-initial.json` (exit 0).** *The earlier OPEN assessment and subsequent truth-up are preserved as history:* **OPEN — the merge is reserved to the OWNER; this row records NOTHING about a merge until one actually happens** (re-verified at the 2026-12-20 desktop-wave record: `gh pr view 332` → state OPEN, `mergedAt` null, head `c7133f9db79cf9becc087357e94b19f00605aef1`). Review verdict APPROVE (the orchestrator's review lane, per the 2026-12-20 dispatch); CI 28/28 green at the head (hosted checks, verified 2026-12-20 via `gh pr checks 332`; the desktop package's `ci.json` retains both 28-job runs — candidate head `c7133f9d` run `50582659016` + the #341 head run `50611209930`). THE DESKTOP PACKAGE'S COMPOSED CHECK (2026-12-20, owners' D1 technical-go row): `git merge-tree --write-tree 9a36ce5c c7133f9d` exited **0** with composed tree **`4b49de35685ba75cf7d7214df635ab46baeb2a09`** (the desktop's run, REPRODUCED ON THE POD at this record with the identical exit and tree); its four files are renderer.rs, corner.rs, render_corner.rs and render_mip_levels.rs — no workflow conflict, no count edit; G1 on a clean full rerun of the composed tree: **1,249 passed, 0 failed, 76 ignored, 69 summaries** (package `~/.local/state/opencode/desktop-evidence-9a36ce5c/` REVIEW.md §D1 — the first local G1 attempt failed ONE SDL dummy-driver hint check, passed alone and on the clean rerun; recorded as stated, not re-measured on the pod). On EACH Windows adapter the composed tree's ordinary attachment matched explicit PerMaterialSamplers 8/8 in both orders across plain/shadowed/wet/populated scenes, the nine corner views matched the immutable control, and all 65 street captures matched that adapter's main run byte-for-byte (the retained package). The earlier evidence base stays cited where it lives: the retained desktop review §1 + `verification.txt`, `~/.local/state/opencode/desktop-evidence-5a89be96/`; the [held-sampler record](DECISIONS.md#held-sampler-candidate) for `645cff7f`. Nothing here ratifies the default flip — the promotion decision is the owner's, and a rewritten head needs its own review and CI. **TRUTH-UP 2026-12-21:** Will merged #332 at `a0bd3ee2b8c39b5d1cdbbe4e0f08a692a3ac9074` from head `e49f8fbea6e8ea4dfa03b84524c94b1064889b18`; the earlier OPEN text is historical. Ordinary attachment now selects `PerMaterialSamplers`; this records the merged implementation, not a new public compatibility promise. |
| Docs reconciliation (M01) | [the DOCS-RECON record](DECISIONS.md#docs-recon--the-2026-12-19-documentation-reconciliation-m01) — the dependency-census truths (production/build/dev distinguished: **4/4/0/12/50** at main `7bc43b19`, **4/4/0/12/18** at the #291 candidate), the 29-tick worst-seek claim scoped (**89** replayed below the retained window), the two TRS measurement figures renamed as correctly-named controls, the [drift-check proposal](DRIFT-CHECK-PROPOSAL.md) (ratified 2026-12-19 — the enforcement landed as [DRIFT-CHECK](DECISIONS.md#drift-check--the-register-drift-enforcement--the-agentsmd-priority-10-correction-2026-12-20-lane-recorded-on-eedrift-check-the-owners-2026-12-19-brief-items-68)) | `ee/docs-reconcile` | #298 | **DELIVERED** — docs only, zero code; the dated history preserved (corrections append as event-time annotations; the pre-e6-4 figures stay dated by tree) |
| Drift-check enforcement | [the DRIFT-CHECK record](DECISIONS.md#drift-check--the-register-drift-enforcement--the-agentsmd-priority-10-correction-2026-12-20-lane-recorded-on-eedrift-check-the-owners-2026-12-19-brief-items-68) — the owner's brief items 6+8: `scripts/register-drift-check.sh` (the marked current-truth claims vs the tree: census ×5 sites, the crate graph + the index table vs the manifests, the worst-seek grammar) riding the docs gate's tail; the worst-seek witness sweeping ALL 210 canonical targets against the marked claims; the proposal + G01 design added to the watch inventory; the residual TRS labels corrected (the TRS figure check NOT implemented — unapproved numbers never tests); AGENTS.md priority 10's stale count corrected to the checked source | `ee/drift-check` | #305 | **MERGED #305 at `43942a54c37308d477906e84fce35c4ff250ae30` (merged `2026-12-18T00:38:33Z`; head `efa9f22356ded448a84340f53c1a0c0c8fc3f0e0`) — CURRENT STATUS 2026-12-23, re-verified by `gh pr view 305` exit 0; the landed script and docs-gate wiring were also inspected (exit 0). Source base/head `5b3bdc9891aca0fc48b9470e9934944bce99ed73`, tree `e4df3e19115985ee6ba968927ed1c892c8d1c856`; evidence `/home/coder/orchestration/campaign/evidence/docs-truth/CLAIMS.md`, `pr-305-initial.json`, and `pr-305-332-source-initial.log`.** *The pre-merge OPEN assessment is preserved as history:* **OPEN — RED-first (doctored census / deleted marker / doctored worst-seek all fail, restored green); the check's first run caught the index crate table's missing `engine-wgslc` row (landed with the check); g1 measured 1079/55/64 (main's 1078 + the +1 witness) + sqlite lib +1 (324→325) — the lease relayed, the pin the orchestrator's; the merge holds on green + CLEAN + the review verdict** |
| Input determinism (INPUTDET) | [the INPUTDET-INPUTDETERMINISM record](DECISIONS.md#inputdet-inputdeterminism--the-whole-editor-input-path-on-portable-arithmetic--case-33-closed--the-encounter-look-at-investigation-the-owners-dec-17-handoff-brief-item-5-choose-b-lane-recorded-on-eeinput-determinism) — the editor input path (aim/projection/picking/pan/orbit/framing/fractional zoom) on matching portable arithmetic (engine-core `tan`/`hypot`/`powf` + the `editor_aim`/`editor_half_fov`/`editor_perspective` seams), CASE 33 closed at the document level (the Windows-measured bytes pinned as the literal; the native Win/macOS legs MARKED OPEN), the comparison battery (literal camera+pointer bits, unsnapped free drags, inverted snap, both half-step-tie neighbors, encoded documents across save/reopen/undo), the fixture preserved, the encounter look-at investigated (camera look-at presentation-only; the benchmark intent mirror reaches state — the runtime program's question, no change proposed) | `ee/input-determinism` | #309 | **DELIVERED** — the Windows/Linux fixture authored bits unmoved; the case-33 class closed by construction on every platform. **[DEAUTH truth-up, 2026-12-20 — the item cell's "native Win/macOS legs MARKED OPEN" is superseded, the dated history preserved: the owner's Windows rerun of the DEAUTH surfaces passed 15 input tests and printed the six protocol lines (the retained `protocol.log` + `commands.txt` protocol leg exit 0 at tree `37bee0b5`/main `5a89be96`, `~/.local/state/opencode/desktop-evidence-5a89be96/`); the input-math cross-host job (156000502570) and the macOS atan2 exhaustive job — the protocol's macOS leg (155997143951) — both passed in CI run [`50556530407`](https://github.com/Willpatpost/PostRust/actions/runs/50556530407) (the retained `ci-331.json`, same package); the DECISIONS brackets — DEAUTH-ATAN2 ruling 4 + the INPUTDET out-of-scope note — carry the same truth.]** **SEPARATELY — the encounter look-at boundary keeps its OWN entry (this pass record does not fold it, per the earlier rulings): the camera look-at is presentation-only and never reaches authoritative state; the benchmark's intent mirror DOES reach state — the runtime determinism program's question; INPUTDET ruling 5 and the DEAUTH-ATAN2 boundary note stand unchanged, no runtime change proposed.** |
| Wave-1a scene-boundary | **LANDED 2026-12-09–12** — PRs #211 (admission/no-op/publication/structural core), #221 (schema ladder step 1: definitions shared by instances), #226 (the bit-exact unification), #242 (schema step 2: rotation/scale + inspector, integrated by #249), #248 (schema step 3: the per-object parent + the inspector/outliner hierarchy) | `ee/wave-1a-*` (merged) | #211, #221, #226, #242, #248 | **DELIVERED** (schema ladder steps 1–3 landed; step 3 merge `9a2e820d`; the briefs were consolidated into DEVELOPMENT-PLAN §2 — see the brief-citation note below) |
| Wave-1b backup-binding | **LANDED 2026-12-09–10** — PRs #210 (format limits/binding/restore staging; the FA-20 equivalence owner-ruled and delivered), #217 (FA-11 asset-inclusive backup + the JOINT ACCEPTANCE TEST — the first integration cycle complete), #225 (the owner's P1 staged-asset ownership fix + the Blender loading-ramp example) | `ee/wave-1b-*` (merged) | #210, #217, #225 | **DELIVERED** (the empty-assets-dir created-bool note tracked as follow-up) |
| Wave-2a interpreter | **LANDED 2026-12-09** — PR #215 (engine-wasm: zero-dep, hostile-input hardened through 4 review rounds, corpus in CI via the Linux-leg step, the workspace's 7th member through the inventory guard's explicit review) | `ee/wave-2a-interpreter` (merged) | #215 | **DELIVERED** (the post-alpha host binding is the next consumer) |
| Wave-2b trig (F04) | **LANDED 2026-12-09–10** — PR #214 (the hand-rolled sin/cos at the five sites, ZERO pin movement on exercised paths) + PR #223 (the residual engine-slice sites; sky.rs rode E-5's arc, complete through #265); FA-17's finite-interpolation fallback landed as PR #220 | `ee/wave-2b-*`, `ee/trig-*`, `ee/fa17-*` (merged) | #214, #223, #220 | **DELIVERED** (the residual host tan/atan2/hypot documented at the sites) |
| Wave-2c import/M5-prep | FA-14, FA-23, FA-16 and FA-18 | — | #218 | Merged at `b07f553c` |
| Wave-2d measurement-credibility | **LANDED 2026-12-09** — PR #212 (the summarizer's route-spec verification, the build-stamp provenance, the harness locks, the worker enumeration, the census current-truth; FA-10's CI paths + FA-12's W5 worker-fault leg landed with it) | `ee/wave-2d-measurement` (merged) | #212 | **DELIVERED** (FA-02/03/10/12 resolved; the NOV29-DOCS-09 forced-pair evidence remains an orchestrator action) |
| R4-1b/1c | Skin and animation admission after FA-17 (#229) + deterministic physics v0 (#251). The next interaction is push-the-crate. | — | #220, #229, #251 | **DELIVERED** — R4-1b admission merged at `3c27fafb`; R4-1c physics merged at `b7677fcc` (2026-12-12) |
| R3/M5 | the M5 distribution gate: the Windows clean-machine walkthrough + the physical-GPU legs ([Windows and GPU checklist](ALPHA-PORTABLE.md#windows-and-gpu-checklist) checklist) | — | — | OWNER-RIG (the batched rig session) |
| C4 remainder | `spine.rs` last, after the other C4 work | `codex/docs-and-scalability` (merged) | #252 | **DELIVERED** — the C4 splits (glTF, persist-demo, spine, lane-storage, player, hub, encounter + the vulkan frame split) landed at `64766cfb`; remaining S-01 candidates ride feature work (§2.C) |
| G01 cook boundary | the source → offline cook → runtime design + the rendered mip fixture + the one-shop experiment (the owner's ruling 6 "choose B": design + test-only fixture, nothing purchased, every enforcement ratification-gated) | `ee/g01-cook` | (this PR) | **DELIVERED** — the design ([G01 cook boundary](G01-COOK-BOUNDARY.md), [the rulings](DECISIONS.md#g01-cook-boundary--the-sourceoffline-cookruntime-design--the-rendered-mip-fixture--the-one-shop-experiment-2026-12-17-lane-recorded-on-eeg01-cook-the-owners-ruling-6-choose-b)) + the fixture (both orders of the first-asset shared-sampler law, the strand law rendered, the exact clamped-regime oracles, the metrics) + the one-shop; the original corner unchanged |
| REBOUND replay file bound | the one-handle capped read at `seek_anchor` (the owner's ratified item 7 "Replay file bound → A": handle metadata checked, checked-arithmetic bound, capped read, one-extra-byte detection, no unchecked-length allocation; the format/typed failures/fast refusal preserved; the full matrix — exact fit, growth, replacement, truncation, overflow, valid continuation, peak allocation) | `ee/replay-bound` | (this PR) | **DELIVERED** — [the rulings](DECISIONS.md#rebound-replay-one-handle--the-replay-checkpoint-readers-one-handle-capped-read-2026-12-17-at-354ba6ab2076810c-on-eereplay-bound-the-owners-ratified-item-7-replay-file-bound-a-dispatching-r02s-ruling-5-toctou-spec): RED `354ba6ab` (the stat→read escape witnessed: the refusal's observed length 60,000 vs the capped 2,683; 98,407 peak live bytes vs the 5,878 ceiling-derived bound) → the fix `2076810c` (R02's ruling-5 spec dispatched); the live-bytes watermark added to the `test_allocations` census; gates green at the head, the count lease relayed for the orchestrator's pins |
| COOK experiment | the owner's Pod-brief item 4 (graphics-B first slice): the EXPERIMENTAL in-tree RGBA8 cook + load path (the G01 ladder's steps 1–2; the on-disk layout PROPOSED for owner approval, nothing persisted) + the per-material combined-sampler prototype vs the immutable design (the four passes compared) | `ee/graphics-cook` | (this PR) | **DELIVERED (experimental)** — the cook module (the runtime's own pure functions relocated; the bounded fail-closed loader; the manifest law), the load+draw device battery (source access removed; loaded == re-authored, byte-equal captures), the sRGB rounding-boundary cross-platform pins, the prototype + the comparison (descriptor counts identical, the writes' sampler payload the sole delta, the sibling-families nearest residual surfaced + corrected; the old strand reproduction preserved); [the rulings](DECISIONS.md#cook-experiment--the-experimental-rgba8-cook--load-path--the-per-material-combined-sampler-prototype-2026-12-18-lane-recorded-on-eegraphics-cook-the-pod-brief-item-4--graphics-b-first-slice-the-owners-graphics--b-the-first-cook-and-sampler-slice-authorization) |
| Harnesses remainder | the W11 physical editor-cold/input-to-present legs + the 144/240 Hz qualification tiers + the W6/W7 remaining legs | — | — | OWNER-RIG (the batched session) |
| E1 authored-work repair | the owner-adopted handoff-21814363's FIRST lane ("First protect authored work"): N1 the baseline-skip release blocker (affected-field baseline reconciliation on accepted history updates) + N2 the uncertain-commit blocker (durability propagated through ALL history ops; advance only on confirmed acceptance or verified no-op; unknown → stop writes + reconcile on reopen + explicit uncertainty) + N3 the zoom-clamp test-strength restoration (exact clamped-parameter pins + post-placement pose/separation + both neighbors of 0.5 — SUPERSEDES pr309's "no teeth lost") | `ee/authored-repair` | (this PR) | **DELIVERED** — [the rulings](DECISIONS.md#e1-authored-work-repair--the-baseline-reconciliation--the-history-durability-propagation--the-zoom-clamp-restoration-2026-12-18-lane-recorded-on-eeauthored-repair-off-main-21814363-the-owner-adopted-handoff-21814363s-first-lane-brief-first-protect-authored-work): RED `74fd06a3` (the diagnostics patch's three witnesses failing at `21814363` — reopened x=0 vs 1.5; durable [0,1,1] vs [2.5,1,1]; Ok(true) + depth 1→0 under the armed commit fault) → the fix (the per-field `mark_*_saved` reconciles at the hub absorb; the advancement law + the Rotate/Scale/structural receipt threading; the zoom return + the three-pin witness); the teeth mutation-probed both directions; the three superseded dirty-flag assertions truthed (ruling 4); gates green, the count lease relayed for the orchestrator's pins |
| E2 cook hardening | the owner-adopted handoff-21814363's item-3 ruling (**PRCOOK01 stays EXPERIMENTAL; the hardening authorized NOW**): the digest bound to canonical metadata + bytes; noncanonical/duplicate/ambiguous/incorrect-source rejections; one checked size calculation before costly work at EVERY entry point; the same cap + declared support range on the writer AND both readers (the 4096² budget divergence closed); the read cap kept until measured residency/peak justify change; the 22.4 MiB comment truthed (89,478,484 B chain payload + 384 B overhead); the seven independent controls pinned as permanent tests; the format change VERSIONED (golden vectors + migration policy); NOTHING persists as project data — the layout ratification stays owner-gated | `ee/cook-hardening` | (this PR) | **DELIVERED** — [the rulings](DECISIONS.md#e2-cook-hardening--the-experimental-cook-formats-v2-hardening-2026-12-18-lane-recorded-on-eecook-hardening-off-main-40c77918-the-owner-adopted-handoff-21814363s-item-3-ruling-prcook01-stays-experimental-the-hardening-authorized-now): RED `414f3a0d` (7 failed / 9 passed at `40c77918`, the log retained; the diagnostics patch's own two witnesses re-derived failing at the same base) → the v2 fix (magic `PRCOOK02`/version 2; the digest over header[0..40] ‖ level table ‖ payload; the writer's checked budget pre-calculation + source admission + identity canonicality; the memory reader's ceiling; the canonical reserved row; the parser's duplicate-row refusal); the golden whole-artifact digest re-pinned (`27eee991…`, v1's retained); renderer 450→459 both profiles (+9 name-exact); g1 UNMOVED 1117/58/64 zero failures; the residency evidence measured (18,432→98,776 KiB peak against the 37.3 MiB live chain); gates green at the head; the renderer pins the ORCHESTRATOR's from the relayed numbers |

| E7 benchmark input generator | the owner-adopted handoff-21814363 item 8: the portable benchmark input generator on `engine_core::atan2`/`hypot` (the INPUTDET ruling-5b closure at the benchmark aim-script mirror) + the LABELED legacy host-math comparison + the per-tick aim fingerprint chain (raw look/fire/yaw/pitch/counters every tick — the cross-host comparison artifact the world digest's zero-camera-field scope cannot provide) + the versioned workload (v1; the bump law: results differing = a new version, recorded, never a silent re-baseline) | `ee/benchmark-generator` | (this PR) | **DELIVERED** — [the rulings](DECISIONS.md#e7-benchmark-generator--the-portable-benchmark-input-generator--the-per-tick-aim-fingerprint-2026-12-18-lane-recorded-on-eebenchmark-generator-off-main-40c77918-the-owner-adopted-handoff-21814363-item-8--the-e7-lane): RED `caeb3e3b` (the aim script's host dependence — 806/1,354/0/0/0 over the full 4,800 ticks on Linux glibc, digit-exact the handoff's motivating substitution) → the generator + the battery (the reproducibility+chain pin `294d41058f3de5f8`, the structural ulp-substitution blindness witness that also guards the world digest's scope, the labeled legacy census); the world digests unchanged on this host (measured); slice lib 701→704; the count lease relayed for the orchestrator's pins |

| E5 street planning | the owner-adopted handoff-21814363 item 6: the street PLANNING package (the 40 m production scene's design doc — layout, asset inventory, LOD/mip budget, measurement plan; all figures HYPOTHESES, nothing purchased, no codecs, no hardware commitments) + the GENERATED ONE-SHOP street-module fixture (the G01 one-shop pattern at street scale: generated swatches, the drawn verification on the pod lavapipe, the measured disk/residency figures — correctness-class only); the corner FROZEN as the reference scene (the legacy batteries re-run green at the fixture's tree) | `ee/street-planning` | (this PR) | **DELIVERED** — [the plan](STREET-PLANNING.md) + [the rulings](DECISIONS.md#e5-street-planning--the-40-m-street-planning-package--the-generated-one-shop-street-module-fixture-2026-12-18-lane-recorded-on-eestreet-planning-off-main-40c77918-the-owner-adopted-handoff-21814363-item-6): the fixture `render_street_module` at `f0bb1c1d` (eight generated world-material swatches — the two-band signage/structure split; the sign + road-centerline close-pose exact oracles; the 40 m far-pose served law; the census laws; the measured calibration: disk 96,508 B on a real file, residency 98,172 B, staging pool 131,072 B); the 5-module 40 m figures stay HYPOTHESES scaled from the calibration; the corner + G01 + orientation batteries green at the tree; the pod's lavapipe stack rebuilt (the G01 one-shop re-measured byte-identical); the docs-watch wiring rides the landing; gates green (g1 1117/58/64 UNMOVED — the binary unlisted by design), the count lease relayed (g1 → 1119/58/65 when the orchestrator lists `render_street_module`) |

| D3 reparent diagnostics | the owner-adopted bigzip handoff's D3 ruling (keep live reparent behavior; the owner's scale-1,000 + roll-0.00001 falsification of the REJECTED 0.1–0.3 shear window + ratio guards reproduced digit-exact — shear 9.999489e-3 → ori 9.9502665e-1 / scale 9.048876e0 / translation 0e0; saved-form reconstruction measured at bounds [the legitimate corridor worst 1.7881393e-7 at every unit + the position class's units-dependence finding: 1.048576e6 at k=2⁴⁰] and descendants [the Y-offset grandchild: 4.999495e0 macroscopic displacement from the child's zero-measured breakage]; the amplification law x = shear×R; **the MEASURED RULE RETURNED for ratification — the same-frame saved-form world reconstruction over the subtree's dimensionless figures at the ratified 1e-3 class, position relatively bound; NOTHING enforced, zero production bytes**): two `cfg(test)`-only batteries in scene.rs + the DECISIONS record; the existing doors preserved (1e-3 descendant tolerance, sign-winding, singular, non-finite, atomic refusal, history) | `ee/d3-reparent` | #327 | **DELIVERED** — [the record + the returned rule](DECISIONS.md#d3-reparent-diagnostics--the-owners-scale-1000-falsification--the-measured-rule-return-2026-12-19-lane-recorded-on-eed3-reparent-off-main-3f6d7ff1-the-owner-adopted-bigzip-handoffs-d3-ruling--keep-live-reparent-behavior-add-the-scale-1000-parent-with-child-roll-000001-rad-to-diagnostics--reject-the-proposed-0103-and-ratio-guards-measure-saved-form-reconstruction-at-bounds-and-descendants-preserve-translation-tolerance-winding-finite-and-singular-checks-atomic-refusal-and-history-return-a-measured-rule-before-enforcement): the owner's witness + the grid + the descendants + the corridor, debug≡release bit-identical; the helper pinned ulp-exact against BOTH recorded panels (the uniform control + the (2,1,1)×45° boundary to 1e-6 — the pins caught one real methodology fork en route: the tree's TWO same-frame shear-difference forms; the D3 helper uses the recorded per-pair form); gates at `d5119372`: fmt 0, clippy ×3 verbatim 0/0/0, slice lib 726/0/3 + headless sqlite 350/0/2, trs family 20/0, doc legs 0, docs-gate/census 4/4/0/12/18/drift/selftest 0, g1 verbatim **1152/67/67** zero failures (+2 platform-uniform; the pin the orchestrator's); any threshold a LATER owner ruling **LANDED — MERGED #327 at `fdc0ca85` (2026-12-19, 22:03Z)** |
| B3 editor-numerics repair | the owner-adopted overnight handoff's §3 B3 ("repair the diagnostic before proposing any live rule" — test/diagnostic corrections ONLY): the reparent experiment's three scale-dependence defects (the f32 squared-norm product reading 0/∞ shear at k=2⁻³⁴/2⁴⁰; the raw-determinant winding losing the reflected axis at 2⁻⁵⁵; the k-invariant 0.26 world residue witnessed as the T·R·S boundary) repaired RED-first onto max-abs-normalized arithmetic with explicit non-finite/degenerate checks, the same-frame world shear figure added, the i2 closures unified — **diagnostic only, NOTHING enforced, zero production bytes** | `ee/editor-numerics` | #319 | **DELIVERED** — [the rulings + the returned options](DECISIONS.md#b3-editor-numerics--the-reparent-diagnostics-scale-safe-repair-2026-12-19-lane-recorded-on-eeeditor-numerics-off-main-1bd9fd6f-the-owner-adopted-overnight-handoff-handoffmd-3-b3--repair-the-diagnostic-before-proposing-any-live-rule-testdiagnostic-corrections-only-no-new-live-threshold-hierarchy-semantics-storage-change-or-scale-ratio-cutoff): RED `70310e10` (4 misses, exit 101 both profiles, digit-exact the desktop's figures) → the fix `b5bfca26` (shear 0.6 at every k; the reflected axis kept at 2⁻⁵⁵/2⁵⁵; the full-path reflected parent at 2⁻⁵⁵ world-preserved exactly; the controls 0.5/1/0.6 unchanged; compose census 1280/253952 B over 256 calls == the desktop's 1,280); g1 measured 1127/59/65 UNMOVED (the arms extend the existing test — no pin move); any threshold a LATER owner ruling |
| E6 reparent-experiment redo | the owner-adopted handoff-21814363's E6 (the item-7 ruling: the ratio stays diagnostic, the condition-based cutoff NOT ratified — the experiment REDONE with correct methodology): the actual saved-Euler + signed-scale decomposition replacing the discarded identity rebuild, the candidate-local shear before recomposition, the same-frame original-vs-reconstructed comparison, the owner's three analytic controls (0.5 / 1 / 0.6), reflected signs, actual pitch singularities, width/depth p50/p99, allocations, the drafts/atomic-refusal/reopen-reversibility witnesses — **diagnostic only, NOTHING enforced** | `ee/reparent-redo` | (this PR) | **DELIVERED** — [the rulings](DECISIONS.md#reparent-redo--the-reparent-experiments-methodology-redo-diagnostic-only-2026-12-19-lane-recorded-on-eereparent-redo-off-main-40c77918-the-owner-adopted-handoff-21814363s-e6-the-briefs-item-7-ruling-the-ratio-stays-diagnostic-the-condition-based-cutoff-not-ratified--the-experiment-redone-with-correct-methodology): RED `6452b038` (the owner's shear control reading 0.0 through the prior mixed-frame metric) → the redo (the controls 0.5/1/0.6 EXACT; the dominant-entry sign rule's spurious −1 caught + superseded by the determinant rule; the actual pitch singularities measured benign — the wrong-branch cancellation); g1 measured 1121/58/64 (main's 1117 + 4 platform-uniform), the lease relayed, the pin the orchestrator's; any threshold a LATER owner ruling |
| E4 internal integration experiment | the owner-adopted handoff-21814363's item-5 ruling — the migration ladder's INTERNAL step dispatched NOW (only project save/load compatibility + public persistence stay owner-gated): manifest-from-DISK → source access removed → validated cooked assets (the E2-hardened PRCOOK02 reader, the manifest's digest row the only identity input) → **render via B** (PerMaterialSamplers, the direction — the default promotion still gated) → **evict** (the ledger's fence-waited replacement retirement of the drawn generation) → **reload** (a second disk generation) → **byte-exact compare**; safe refusal (typed DigestMismatch/IdentityMismatch) + last-good retention; the host-peak/staging/device-residency measurements **incl. the duplicate chain copies** (the parsed base twice for chain-bearing assets, the staging batch, the device image — enumerated + asserted where structural); NOTHING persists as project data | `ee/internal-integration` | (this PR) | **DELIVERED** — [the rulings](DECISIONS.md#e4-internal-integration--the-migration-ladders-internal-step-manifest-from-disk--evict--reload--compare-rendered-through-sampler-policy-b-2026-12-19-lane-recorded-on-eeinternal-integration-off-main-1bd9fd6f-the-owner-adopted-handoff-21814363s-item-5-ruling--the-internal-integration-experiment-dispatched-now-only-project-saveload-compatibility-and-public-persistence-staying-gated): **no RED — no defect shape at the base** (the scratch probe ran the whole ladder green at `1bd9fd6f`, the log retained); the device ladder in `render_mip_levels` (no new binary — g1 result lines unmoved) + two pure cook-reader witnesses; renderer lib 377→379 (package pins compose 459→461); g1 ignored 59→60 (passed/result-lines/heavy aggregate unmoved); the lease relayed, the pins the orchestrator's; the OUTER rungs + the sampler default + any residency budget stay owner-gated |

| E3 sampler-B validation | the owner-adopted handoff-21814363's item-4 ruling (**B as the implementation DIRECTION; the default promotion DEFERRED + separate**): the comparator relabeled (B vs the LANDED first-asset default — option (a) named unimplemented, never the measured comparator); pass-specific expected sampling for plain/shadowed/reflected/skinned; stable assignments across reordered asset tables; forced-nearest NEGATIVE CONTROLS; a real cooked reload under B; descriptor writes / live table storage / attachment cost / CPU+GPU frame tails measured SEPARATELY; ruling 6's sibling-strand residual dispositioned under B | `ee/sampler-validation` | (this PR) | **DELIVERED** — [the rulings](DECISIONS.md#e3-sampler-validation--b-as-the-direction-the-comparator-relabeled-the-pass-specific-expected-sampling-the-forced-nearest-negative-controls-the-cooked-reload-and-the-separately-measured-costs-2026-12-19-lane-recorded-on-eesampler-validation-the-owners-handoff-21814363-item-4-ruling): the measurement surface (the descriptor-write census at the device wrapper's choke point + the live-table census, both MEASURED `AllocationStats` rows) → RED `487a7148` (the forced-nearest mutation — every APPLICABLE test fails: the 3 existing per-material teeth + the 3 new E3 witnesses, 5 failed / 3 passed exit 101; the same probe at base `1bd9fd6f` failing the existing pair — both logs retained) → the fix (the pre-RED corner.rs byte-identical, all 8 device + 8 pure tests green on the pod lavapipe stack); the four families' pass-specific witnesses (the plain exact own-policy oracle + the coincide-control; the shadowed served/stranded pair 9-vs-0; the reflected Schlick-weighted discrimination + the pixel-wall control; the populated straddle + the flat-vs-varying structural control); the four-leg reordered-table byte-identity; the cooked reload byte-identical across two fresh disk loads; the costs each its own measured row (writes identical 10/240 at attach + 25/600 + 26/624 + 12/288 per leg; the table B-only 3 entries/24 B; attachment 12.68 vs 11.92 ms; CPU 1.50/2.00 vs 1.50/1.96; GPU 0.98/14.39 vs 1.04/12.66 over 12 samples); g1 measured 1128/62/65 (main's 1127 + 1 pure), the lease relayed, the pins the ORCHESTRATOR's; the default promotion sign-off + the physical evidence class stay owner-gated |

| COOK-STORAGE hardening (overnight B2+B7 phase 1) | the owner-adopted overnight handoff (2026-12-19) at its stated boundaries (PRCOOK02 canonical, the 64 MiB cap KEPT incl. header + level table, NO 4096-squared admission, the v1 re-cook policy preserved): the desktop's three observed behaviors converted to failing assertions BEFORE fixing — (a) the resized public byte vector publishing clean where the reader refuses → the publication seam revalidates through the readers' OWN validation core BEFORE touching the destination (the same budget on cook, WRITE and both readers; the good file SURVIVES every refusal); (b) the stale all-zero source digest cooking clean → the cook VERIFIES the provenance row against the actual RGBA8 base, and the manifest parser becomes a CLOSED bounded contract (header, known keys, no duplicate rows of ANY key, the 4096-byte ceiling on writer AND parser); (c) the substituted-artifact identity CONTRACT witnessed + documented (a matched pair passes under its own digest, a held identity refuses `IdentityMismatch`, reassignment is an EXPLICIT edit; the content digest ≠ the whole-file hash) | `ee/cook-storage` | (this PR) | **DELIVERED (phase 1)** — [the rulings](DECISIONS.md#cook-storage-hardening--the-overnight-b2b7-phase-1-the-publication-seam-the-provenance-row-and-the-manifest-contract-2026-12-19-lane-recorded-on-eecook-storage-off-main-1bd9fd6f-the-owner-adopted-overnight-handoffs-b2b7-ruling-at-its-stated-boundaries-prcook02-canonical-the-64-mib-cap-kept-including-header-and-level-table-no-4096-squared-admission-the-v1-re-cook-migration-policy-preserved): the probes reproduced on the pod (digit-matching the desktop logs) → RED `2e53033a` (3 failing assertions — the resized vector publishing `Ok(67108865)`, the all-zero digest cooking, the doctored manifest parsing; the case-c witness GREEN at base, no defect shape, disclosed) → the fix (the shared `validate_cooked_artifact` core; the provenance verification; the closed manifest contract); the golden artifact digest `27eee991…` UNMOVED; renderer package measured 463/0/0/9 pre-hop (base 459 + 4 platform-uniform) → the composition hop onto post-#318 main `230a9a82` RE-MEASURED 465/0/0/9 (main's 461 + 4; renderer lib 383; the #317 `source_identity()` call sites take the asset argument — the mechanical both-keep; the hopped battery 22/22) with the renderer pins 461→465 + the shard aggregate 2212→2216 landed in the hop; g1 takes main's 1128/63 composition (no g1 target touched); gates green at both heads; phase 2 (the tagged-envelope round-trip prototype) NEXT on the stacked branch, owner-gated live-wire items named |

| Replay L5/L6 inventory (RL5) | the owner's 2026-12-19 overnight handoff §4's C4 charter: the L5/L6 follow-up measured inventory the D2-F-24 ratification named — report ingestion (`load_and_admit`'s whole-file read + the strict parse), asset digest reads (whole-file `fs::read` + the hand-rolled SHA-256 per manifest row), and the checkpoint directory's enumeration/sort over its WHOLE population — lengths/sizes/counts/names/unrelated entries varied INDEPENDENTLY, missing/malformed/truncated/growing inputs witnessed, bytes + peak + cold/warm latency + scaling recorded; **the proposal RETURNED BEFORE any limit imposed** (L1/L2/anchor checks/compaction untouched; NO accepted package silently capped; zero production bytes) | `ee/replay-l5l6` | (this PR) | **DELIVERED** — [the record](DECISIONS.md#rl5-l56-replay-inventory--the-l5l6-follow-up-measured-inventory--the-returned-proposal-no-limit-imposed-2026-12-19-lane-recorded-on-eereplay-l5l6-off-main-1bd9fd6f-the-owners-2026-12-19-overnight-handoff-%C2%A74s-c4-charter--measure--return-a-separate-l5l6-proposal-before-imposing-any-limits-keep-l1-l2-the-anchor-checks-and-compaction-behavior-do-not-silently-cap-accepted-packages) + [the proposal](L5L6-REPLAY-PACKAGE-LIMITS.md): RED `aa7c1435` (the three candidate bounds failing with measured evidence — the 64 MiB padded report read whole before its typed refusal; the 80 MiB asset read+hashed+admitted; the crowded listing 59-64x the empty cost; 5P/3F exit 101, the log retained) → the head battery (7 tests, the closed-form row arithmetic, the flipped-last-byte whole-file coverage teeth, the failure-class floor, the seek repeated-work bridge, the duplicate-tick observation); the +7 lib lease measured for the orchestrator's pins; C2 (the read-only timeline design) queued next on this lane |

| B4 street demo | the owner-adopted overnight directive's B4 (approved for landing): the generated FIVE-SHOP street as a separate runnable scene — the identical-content control (40 repeated vs 8 shared-surface vs 7 shared-cooked-identity texture entries, byte-for-byte on 46 views, the 40-distinct residency stress), the varied art (five original generated storefronts, edit-isolated per lot, the control preserved separately), the fixed traversal (the canonical 40-pose path; reload/evict/return; the failed-reload last-good law), the separate reporting + machine-readable result + one-command launch — explicit per-material sampling ONLY (no default flip), the corner FROZEN, nothing persists, PRCOOK02 files through the landed experimental cook | `ee/street-demo` | (this PR) | **DELIVERED** — [the rulings](DECISIONS.md#b4-street-demo--the-generated-five-shop-street-the-sharing-control-the-varied-art-the-fixed-traversal-the-separate-reporting-2026-12-19-lane-recorded-on-eestreet-demo-off-main-1bd9fd6f-the-owner-adopted-overnight-directive-handoffmds-b4--approved-for-landing-a-separate-runnable-scene-using-generated-assets-and-explicit-per-material-sampling-the-corner-frozen-no-global-sampler-flip-no-live-project-schema-change): NO base defect (both desktop probes re-run green at `1bd9fd6f`, logs retained; the battery converts the observations into assertions) + two in-tree test-machinery fixes the battery's teeth caught (the bilinear oracle's left-edge REPEAT-wrap overflow; the varied oracles lighting with the per-lot material) + the STREET-PLANNING 96,508-vs-98,380 raw/cooked label truth-up (§3.1); the sharing laws byte-exact (artifact arithmetic 491,900 = 5×98,380; identity 95,100 = 98,380 − the marking's artifact; staging 524,288 for the independent sets); the traversal's reload byte-identical + typed DigestMismatch last-good; the count lease relayed (g1 → 1131/62/66 expected at the pre-#317/318 composition; +4 platform-uniform passed, +3 ignored, +1 result line) |

| COOK-STORAGE phase 2 (the envelope prototype) | the overnight B2+B7 "approved as an isolated prototype" ruling: the TAGGED ENVELOPE (`postrust/cook-texture/1` — domain + bounded manifest + artifact LAST, moved out by split_off; the cook's own ceilings on the envelope's members) + the texture kind (`AssetKind::CookedTexture`, discriminant 2, fail-closed, NOT a mesh kind; the FA-11 backup mirror completed compile-forced) + the round trip DRAWN END TO END on disposable projects (import → cook → acknowledge → source out of reach → a FRESH PROCESS loads from the store alone → draw via B (lavapipe, validation 0) → evict + reload + byte-identical compare → backup → restore into the clean root → a second fresh process reloads byte-identically) + the failure matrix (raw-PRCOOK002 admission refusal PINNED; swapped pair → IdentityMismatch; corrupt/missing/kind/domain/truncation/over-ceiling typed; interrupted publication + retry; the device leg's last-good retention + heal) + the migration choices RETURNED (the manifest's membership, the discriminant-2 compatibility surface, the version-bump law, the PRCOOK02 ratification unchanged) — the live wire, public compatibility and valuable-project rollout OWNER-GATED | `ee/cook-storage-p2` | (this PR) | **DELIVERED (the prototype)** — [the rulings](DECISIONS.md#cook-storage-p2--the-tagged-envelope--the-texture-kind--the-isolated-project-round-trip-2026-12-19-lane-recorded-on-eecook-storage-p2-off-the-phase-1-head-870d5e4b-the-overnight-handoffs-b2b7-approved-as-an-isolated-prototype-ruling--disposable-projects-only-the-live-wire-public-compatibility-and-valuable-project-rollout-owner-gated): the envelope is presentation-gated (the graphics edges ride that feature; the KIND stays renderer-free/ungated); the two identities pinned distinct; slice lib measured 714/0/3 (main's 709 + 5 platform-uniform), renderer package 465/0/0/9 + core 537/0/2 UNMOVED, g1 MEASURED verbatim+awk 1133/63/65 zero failures (main's 1128 + the 5; Win 1127 / heavy 1496 composing); the NEW cook_storage binary UNLISTED by design (the E5 precedent — the selftest's standing 2-failure unlisted class, exit 1, the listing + pins the ORCHESTRATOR's: g1 → 1136/64/66 when listed); gates green at the head (fmt, clippy ×3 both compositions, the lib matrix, the ladder, both doc legs, docs gate, dep census 4/4/0/12/18, drift); the device ladder green on the pod lavapipe (byte-identical reload, typed tamper refusal, last-good byte-exact, heal) |

| Replay timeline design (RL5-C2) | the owner's 2026-12-19 overnight handoff §4's second Replay row: the READ-ONLY timeline over the same seek + divergence surface the CLI exposes to agents — the design + a `#[cfg(test)]` disposable prototype (the `TimelineMockup`: keyboard map, current/requested ticks, checkpoint markers, visible progress, cancellation by coalescing + Esc, the first-divergence marker with its never-advance law), the scrubbing-leaves-the-package-UNCHANGED proof (byte-identical tree across a full both-door sweep), the cold/warm seek measurements, and the repeated-work answer (the session-cache prototype, verdict-identical to the real door on both the Match and Execution paths) — **returned BEFORE any live UI work; zero production bytes** | `ee/replay-timeline` | (this PR) | **DELIVERED** — [the design](C2-REPLAY-TIMELINE.md) + [the rulings](DECISIONS.md#rl5-c2-timeline--the-read-only-replay-timeline-design--the-disposable-prototype-2026-12-19-lane-recorded-on-eereplay-timeline-off-the-c4-head-fcb9ba00-the-owners-2026-12-19-overnight-handoff-%C2%A74s-second-replay-row--return-the-design--integration-plan-before-broad-live-ui-work): the three-witness battery green (the interaction script; the read-only law; the divergence marker + the anti-drift pins); cold sweep 494→353 ms / warm median 1.77→1.09 ms (door vs session cache; ~99.8% at large assets per the C4 bridge); the ReplaySession production seam + the live UI owner-gated; the +3 lib lease (716→719) measured at the branch base |
| Replay reliability D4+D5 (RB) | the bigzip handoff's owner-adopted D4+D5 rulings (ANALYSIS.md §2 Lane B's charter): B1 the 16 MiB report ceiling writer+reader (the L5(a) one-handle shape; the acceptance change RECORDED — the valid 16,790,733-B whitespace-expanded report passed before, refuses typed now; the exact-edge/one-over/many-short-lines/typed/priority matrix); B2 the streaming asset digests (the EXISTING incremental SHA-256 API, bit-identical, NO acceptance change, no cap deferred-caps; the whole-file residency removed — measured peak 8,420,517 B → the chunk footprint); B3 the exact spellings + alias preservation + ambiguity detection + bounded enumeration (the duplicate-tick sub-item resolved; the owned-name bound 64); B4 the shared read-only ReplaySession + the batch CLI (the coherent-immutable-generation arm — the identity exposed, zero disk contact after open, the anti-drift verdict-equality pins; the invalidation arm's trade recorded); B5 the timeline controller's laws (90/91/120/121; u64::MAX before layout; length from the report; cancellation/late-completion/direction/zero-writes); B6 the CLI + keyboard door on the one verdict path (requested/displayed/verified distinguished; the fixed-width captures + machine-checkable state) | `ee/replay-reliability` | #330 | **DELIVERED** — [the rulings](DECISIONS.md#rb-d4d5-replay-reliability--the-adopted-d4d5-landings-the-16-mib-ceiling-the-streaming-digests-the-exact-spellings--aliases-the-shared-read-only-session--the-batch-door-the-timeline-controllers-laws-and-the-keyboard-door-on-the-one-verdict-path-2026-12-20-lane-recorded-on-eereplay-reliability-off-main-5e287380-the-bigzip-handoffs-owner-adopted-d4d5-rulings--analysismd-§2-lane-bs-charter-verbatim-the-c4l5l6-proposal--the-c2-designstate-this-lane-converts): RED-first (`1b02fe02` — 11 candidates, 3P/11F exit 101, the log retained; each converted by its item's landing, zero teeth lost); the C2 prototype converted (TimelineMockup + cached_seek removed; the batteries carried onto the production surface); the count lease measured (slice lib 724 → 751/0/3; bins 22 → 25; the trio 5/12/14 → 5/17/14); gates green at the lane head (fmt, clippy ×3 = 0/0/0, headless check clean) **LANDED — MERGED #330 at `46aa22e7` (2026-12-19, 23:46Z)** |
| dec2 F-31 | the worker-fault machinery's `test-support` gating | — | #187 | **RESOLVED** — merged `98ce99c2`; `WorkerFaultControl`/`ParkLatch` are out of production binaries (`crates/engine-slice/Cargo.toml:52-65`, `worker.rs`) |
| Lane A3 (the bigzip D2 joined-path item) | the owner-adopted bigzip handoff D2 A3 charter: retain the fresh-draw test; extend the disposable-project matrix to the ACTUAL authoring path, multiple textures, missing original files, edited shared materials, backup recovery; keep PRCOOK02 + `postrust/cook-texture/1` the CANDIDATE envelope; a new domain for incompatible changes; return layout + risks + migration + rollback for ratification — no valuable projects, no automatic migrations, no public format promises | `ee/a3-joinedpath` | #326 | **DELIVERED** — [the rulings](DECISIONS.md#a3-joined-path-matrix--the-joined-path-matrix-on-the-actual-authoring-path--the-ratification-return-2026-12-19-lane-recorded-on-eea3-joinedpath-off-main-3f6d7ff1-the-bigzip-handoffs-d2-a3-charter--disposable-projects-only-no-valuable-projects-no-automatic-migrations-no-public-format-promises): the APPEND-ONLY matrix (827 lines) on `tests/cook_storage.rs` — the p2 ladder + the #325 fresh-draw tests byte-UNTOUCHED (the branch rebased onto `3f6d7ff1`, the fresh-draw test IN the base); the_authoring_path_matrix_survives_missing_originals_edits_and_recovery + the fresh child + the joined-path device leg; ZERO production bytes after the teeth probes (A: the canonical insert broken → FAIL exit 101, caught at the document admission door "noncanonical collection order" + the matrix legend; B: dedup disabled → FAIL exit 101 on the `Reused` assertion; git diff empty both). Device (lavapipe, software class): 3→4 textures across the authoring/edit/restore path — post-edit frame == restored frame BYTE-IDENTICAL, initial != post-edit (the respray visible), validation 0 every attach, texture bytes 54,272→82,432/floor 8,192, samplers 3, staging 65,536 B; the p2 fresh-draw leg re-ran green beside it (262,144 B fresh-child match). Backup recovery: 13 records/12 content objects → typed `AssetError::Corrupt` → verify → clean-root restore → healed reload across three fresh processes vs SOURCE oracles; originals DELETED (missing-original leg). Gates: fmt 0; clippy ×3 0/0/0 (workflow verbatim legs); slice lib 724/0/3 UNMOVED; renderer 465/0/9 pins UNMOVED; doc legs ×2 0 (a lane quoting fault disclosed + corrected); docs gate 0; dep census 4/4/0/12/18; drift 0; selftest 0. **COUNT LEASE (measured, the workflow VERBATIM pair + its own awk): g1 1152/68/67, zero FAILED, exit 0 — main's 1150/67/67 + the +2/+1 platform-uniform (Win 1144→1146; result lines UNMOVED — cook_storage's listing absorbs the tests); the pins are the ORCHESTRATOR's **LANDED — MERGED #326 at `f53e0aa2` (2026-12-19, 20:40Z)**
| D6 street product (Lane C) | [the bigzip intake's ANALYSIS.md §2 Lane C + DESKTOP-HANDOFF §C](DECISIONS.md#street-product--the-d6-production-street-fixed-tick-route--collision-the-residency-ladder--the-interface-contract-the-check-expansion-2026-12-20-lane-c-off-main-3f6d7ff1): the four items — C1 the production street play core (the recorded 1082-tick route: approach/stop/reversal/departure/teleport/return/entry-restore; the collision layout with the seven generated props as the single source of truth; the E9 interpolation separation; RED-first witnessed), C2 the measured lot-residency ladder (12 unique identities cooked to real PRCOOK02 files; the departures measured — 126,720 B released per unique lot, whole-row re-upload measured as the gap; identical-visibility byte law; rapid reverse; failed replacement + last-good + heal; two passes equal) + THE RENDERER-INTERFACE CONTRACT documented BEFORE any crossing (options a/b/c, (b) recommended, owner-gated, zero renderer bytes moved), C3 sign-edit survival DELIVERED post-A1 on the sequenced follow-up branch (off the A1-landing main: the disposable-data matrix — reopen survival with a fresh-process witness, neighbour/shared isolation, the dedup law at the envelope truth; the structural truth pinned — a durable attachment is a revision, never an op-stack entry, so the edit SURVIVES the undo/redo walk while the journal tail steps the authored moves, and real rollback belongs to backup/clean-restore, proven in BOTH directions at the write-once absolute-path restore shape; the never-loaded lot registers, survives reopen and renders when seen; device: 425 changed pixels contained EXACTLY to the two edited sign bands, neighbour signs byte-identical, the restored frame byte-identical, validation 0), C4 the check expansion (261 occluded pixels / 7 on the sign band / the bbox law / door access / adjacent lots / counters by pose+quality / PPMs / timings separate) | `ee/street-product` + `ee/street-c3-signedit` | #329 + #331 | **DELIVERED** — generated assets only; the reserved list untouched; the sampler default unflipped (explicit B only); nothing persists; the frozen demo batteries unmoved; gates at the lane head + the delivery-head matrix in the record §5, the C3 gates/counts in §5a (g1 MEASURED 1178/71/69 zero FAILED exit 0 = main 1173/70/69 + 5p/1i/0r; slice lib 733/0/3 unchanged — test-only; selftest all green) **LANDED — #329 MERGED at `45b33fbf` (2026-12-19, 22:23Z); the C3 sign-edit sequenced follow-up #331 MERGED at `5a89be96` (2026-12-20, 00:14Z). THE #331 CI-JOB RECORD (owed to the register from the earlier gap; the retained witness `ci-331.json` in `~/.local/state/opencode/desktop-evidence-5a89be96/`): hosted run [`50556530407`](https://github.com/Willpatpost/PostRust/actions/runs/50556530407) at the PR head `3df16a88` (tree `37bee0b5` — identical to the merge `5a89be96`'s tree) — RESULT success, ALL 28 JOBS SUCCESS: the ubuntu-latest and windows-latest legs, macos-15 ARM64, the core/persist/renderer tests-shards over the three hosts (9), the g1/g2/g3 heavy-shards over the three hosts (9), the slice/persist config-batteries over two hosts (4), completion-batteries (ubuntu), the "macos-15 atan2 exhaustive (the DEAUTH protocol's macOS leg)" job and the "input-math cross-host (the protocol legs diffed)" job — every leg passed, zero failures.** |
| D2-storage repair (bigzip A1+A2) | [the bigzip intake's ANALYSIS.md §2 lanes A1+A2 + DESKTOP-HANDOFF §A](DECISIONS.md#d2-storage-repair--bigzip-a1-publication-bypass--a2-memory-bound-validate-before-store--the-zero-copy-envelope-parse-2026-12-19-lane-d2-recorded-on-ee-d2-storage-the-328-re-hop--orchestrator-records-fold-at-the-hop): the owner-authorized repair lanes under the D2 ruling — **A1** the publication bypass closed at the registration boundary (validate-before-store; 6 refusal classes tested with measured preservation; the 9-field + extent-cross-check validators; the mutation teeth P1/P4; the W1 lying-extent envelope REGISTERED at base — refuses typed at head; the acceptance tightening RECORDED, the envelope format UNCHANGED), **A2** the memory bound enforced (zero-copy &[u8] borrowed parse — the split_off 22,370,338 B removed; VmHWM +23,040 → +1,536 KiB, 93% collapse from identical starts; the 2048² artifact 22,369,980 B charter-exact) | `ee/d2-storage` | #328 | **DELIVERED + re-hop composed** — APPROVE (ZERO BLOCKER/HIGH/MEDIUM; child ses_rev_pr328; 2 LOW + 3 INFO record-side; LOW-1 folded here by the orchestrator-record; LOW-2 witness-precision carried); the composed full-surface compile clean with ZERO ADAPTATION (the A3-matrix API hazard theoretical for the actual call-set — the recorded one-writer exception UNUSED); composed g1 MEASURED **1173/70/69** FAILED 0 (wall 149s warm; the fresh-target full-surface compile 88s — the sccache production evidence); the pins 1173/1167/70/69 + the heavy mirrors 1536/91/103 same-commit; the envelope-format ratification remains the OWNER's gate **LANDED — MERGED #328 at `1794810f` (2026-12-19, 22:57Z)** |
| Street Windows fixture (the #333 repair) | the desktop review's Windows street-fixture findings (package `~/.local/state/opencode/desktop-evidence-5a89be96/`): on main the two device fixtures requested a second renderer while the first swapchain was still live on the same window (NVIDIA `ERROR_NATIVE_WINDOW_IN_USE_KHR`, AMD `ERROR_FORMAT_NOT_SUPPORTED` — two of three physical tests failed per card) and the sign-edit fixture emitted the bare token `law` as its JSON value; the TEST-ONLY repair sequences the independent renderer lifetimes, checks validation before drop, reports the actual device class and the missing host peak, repairs the JSON and adds write/upload counters — zero production bytes (the retained `street-windows.patch`; patched trees `65540a51` reviewed-main + `73f8c0ec` composed-candidate) | `ee/street-windows-fix` | #333 | **MERGED at `a51a2d8a` (2026-12-20, 05:16Z — main's head at this record)** — the landing commit `3447bdf8`: sequence swapchain lifetimes, repair signedit JSON, gate product reports in CI; both patched trees passed the device legs on BOTH physical adapters and the pure legs per tree (the retained `commands.txt`: `rtx/fixed`, `amd/fixed`, `rtx/audit`, `amd/audit`, `rtx/candidate`, `amd/candidate`, `rtx/final-audit`, `amd/final-audit`, `rtx/final-candidate`, `amd/final-candidate` + the pure/fmt/clippy legs — all exit 0); all 16 final JSON reports parse; the product images matched between trees on each GPU (`verification.txt`: per adapter 10/10 product images, 23/23 original street outputs, 8/8 ordinary + 9/9 corner byte comparisons) |
| Replay accuracy (the replay-progress semantics item) | the review's remaining replay items: the contiguous-VERIFIED prefix vs the checkpoint WINDOW (a matching checkpoint window labelled as continuous verified history misleads UI and automation — the retained probe: a fresh 210-tick package, tick-91 divergence → full verification exit 6 at 91; asking the timeline for 120 first reported `displayed=120 verified=120 divergence=-` before the frontier capped correctly at 90); the stale-checkpoint identity (contents-only change to a stale checkpoint named 240 → advertised as a marker + generation change though the report ends at 210 — `replay_checkpoint.rs`); the bounded scan (`inspect_checkpoint_dir` collects names before the length test and sorts a separate loose-alias population) | `ee/replay-accuracy` | #334 | **MERGED at `175894c5` (2026-12-20, 06:19Z — landing #122, the landing count derived from the `98th landing` anchor at `40c77918` plus first-parent merges since)** — the full arc, dated: feature + bounds at `c3092fa9` (05:16Z, "distinguish verified windows from contiguous prefixes; refuse stale beyond-range checkpoints; bound the alias-claim scan"); the composed-head pin hop MEASURED 1220/71/69 at `26200e8e` (05:23Z) with the census-guard comment fix `40f70aa8`; **REVIEW verdict REQUEST-CHANGES (BLOCKER-1: the public-const doc's intra-doc link to the PRIVATE `inspect_checkpoint_dir` failed rustdoc on both cargo-doc legs — the docs-gate red at `40f70aa8`)** → the completion-hop fix `63b978b1` (05:33Z, doc-comment text only — plain span, hazard note in the text; the three doc legs re-run exit 0 unmasked) → **the light-confirm APPROVE** (the review lead endorsed the fix as sufficient-for-light-confirm) → merge. THE ALIASFLOOD LIMIT SHIPPED WITH THIS PR **BEFORE the owner decision** — the disclosure and the adoption ride the dated record (`DECISIONS.md#desktop-wave-2-records--the-9a36ce5c-adoptions-2026-12-20-lane-rec-flash-on-ee-replay-control-records-off-main-9a36ce5c`); the owners' 2026-12-20 ruling ACCEPTS the existing 64-total rule (no new limit). The desktop review's kept boundary — "Keep the admission scan distinct from recording and cleanup. Audit the recorder and cleanup uses separately" (REVIEW.md §Replay + table row #334/#340/#341) — is witnessed by the three-way measurement battery added 2026-12-20 (`the_retained_set_is_measured_at_record_cleanup_and_inspection_separately`, `the_ambiguous_diagnostic_survives_reversed_creation_order`, `the_total_claim_bound_decides_on_mixed_spellings`, `the_owned_overflow_and_the_alias_flood_are_distinct_paths`, `beyond_report_names_count_for_inspection_and_never_serve` in `replay_checkpoint.rs`; `the_tick_91_first_failure_cap_is_order_independent_at_the_timeline_door` in `tests/replay_seek.rs`). |
| Docs truth (the #335 register refresh) | the #325–#334 dispositions + the owed #331 CI-job record + the DEAUTH native-legs refresh + the legacy-overlay coverage closure (docs only, zero crate/workflow/test bytes) | `ee/docs-truth-register` | #335 | **MERGED at `c60a778b` (2026-12-20, 05:47Z — landing #121)** — its own dispositions were themselves refreshed by the 2026-12-20 desktop-wave row refresh (the point of landing a docs-truth PR: the register keeps moving; this row is current). |
| D2R kind-2 storage repair | the bigzip D2R arc's typed storage repair + the byte-accurate kind-2 spec (lane D2R record: [D2R-KIND2-STORAGE-REPAIR.md](D2R-KIND2-STORAGE-REPAIR.md)) + the measured re-hop pin hop | `ee/d2-kind2-repair` | #336 | **MERGED at `dbc7c13d` (2026-12-20, 06:53Z — landing #123)**. THE DESKTOP RECHECK RETURNED IT FOR AMENDMENT (owners 2026-12-20, package `~/.local/state/opencode/desktop-evidence-9a36ce5c/` REVIEW.md "D2 · Amend before ratification"): newly introduced unpublished references persist through `save_document`/`create_definition`+`set_object_definition` (and SQLite-without-presentation `attach_asset`); a swapped-but-real source digest survives the typed round-trip; the §9.2/§9.3 tables need the corrected numbers (smallest artifact 100 B; WorldMaterial the only full-chain role today — 508 B at 8×8, the three one-level roles 352 B; the 64 MiB ceiling and 3,547² stand). The amendment lane owns the record + the guards (dispatched 2026-12-20); NOTHING ratified — envelope ratification remains the OWNER's gate. |
| D3 scoped saved-transform reconstruction | the R3 trial: the independent comparator + the repeatable false-refusal witness + the measured re-hop pin hop | `ee/d3-reconstruction` | #337 | **MERGED at `3bfa8b92` (2026-12-20, 07:23Z — landing #124)**. Desktop recheck (REVIEW.md "D3 · Fund the next experiment, keep the current rule"): all nine isolated reconstruction tests passed; the 2^40 false refusal stands as evidence for studying another position metric (genuine errors at that scale first); live transform policy UNCHANGED; the six-calls-at-both-sizes count supports a bounded COMPOSITION claim only — the parent-edge read growth (10 → 4,106) is the scan's own item (AGENTS priority 3). |
| R4 residency prototype | content-addressed re-bind closing the C2 re-upload gap (bounded single-scene, counters-proven) + the measured hop | `ee/residency-prototype` | #338 | **MERGED at `649eb3f3` (2026-12-20, 08:23Z — landing #125)**. Desktop measurement (REVIEW.md "What the cards showed" table): five-lot allocations legacy 1,062,912 B vs shared 253,952 B (RTX 5070 Ti) and 740,352 B vs 186,368 B (AMD integrated), zero retained recopies on return on both. THE LONG-SESSION RISK IS OPEN AND THE OPTIMIZATION STAYS OPT-IN (owners): over 128 re-attaches, records rose 13 → 141, cumulative descriptor sets 41 → 5,161, cumulative writes 121 → 15,481 with constant texture bytes and zero validation errors — CPU history + repeated descriptor work (`residency.rs:222–224,289–296,329`), no GPU leak or frame-time claim established. |
| Product integration (wave-3) | the recorded route as witness poses through the same controller — the full cycle, one door digest across four phases (+ measured hop) | `ee/product-integration` | #339 | **MERGED at `34284ff5` (2026-12-20, 09:09Z — landing #126)**. Desktop recheck (REVIEW.md): the 1,082-tick route with ten captured poses, departure, restart and restore checks passed on both cards; THE PERSISTENCE GAP IS OPEN: the binding probe found the edited hash stored, yet reopening with the original lot descriptors and no override selected the ORIGINAL pixels (the harness supplies `respray.reference` again — `render_street_product.rs:2237–2254,3900–3926,4133,4181`); the next proof recovers the active assignment from the project alone and undoes the sign edit itself. |
| Session bounds (wave-3) | the listing/serving separation, the audited payload horizon, the 10× RSS measurement (+ measured hop) | `ee/session-bounds` | #340 | **MERGED at `4b75dcd7` (2026-12-20, 09:53Z — landing #127)**. The owners ACCEPTED the precise AliasFlood rule this surface ships (2026-12-20 — the adoption record `DECISIONS.md#desktop-wave-2-records--the-9a36ce5c-adoptions-2026-12-20-lane-rec-flash-on-ee-replay-control-records-off-main-9a36ce5c`, including the disclosure that #334 shipped the limit before the decision); the kept boundary from the same ruling: inspection counts the full directory, retains at most 65 per list, decides owned flood → alias flood → ambiguity; the recorder and cleanup audit rides the three-way battery on the #334 row. |
| Workflow strip (wave-3) | the keyboard view layer over the ONE session — focus, requested/displayed, proven ranges, named failure/cancel events (+ measured hop) | `ee/workflow-strip` | #341 | **MERGED at `9a36ce5c` (2026-12-20, 10:19Z — landing #128, the reviewed head of the desktop package `PostRust-review-9a36ce5c.zip`, SHA-256 `b722bf2b…4d83cfcc`, tree `639ab19d`)**. It is a terminal interface: the desktop ruling keeps "test the same commands in an interactive scene" open (REVIEW.md table). The tick-91 traversal batteries (both orders, byte-identical caps) ride the #334 row's witness set. |
| Desktop market | [Sign recovery and presentation](DECISIONS.md#desktop-market-recovery-and-presentation--2026-12-21) and [After Rain](DECISIONS.md#after-rain-and-desktop-review-corrections) | `ee/after-rain-candidate` (includes `ee/desktop-followup-20261221` and `codex/rain-street`) | #351 MERGED at `e1d25f8b9742f0a6eb8b1b5f8a0b0137eacc9b27`; #350 head `32c92db23fc07f8ae90f81972b8b3dd395d823db` is an ancestor and GitHub therefore marked #350 MERGED | **LANDED (2026-12-22):** #332, #350, and After Rain are represented by merge `e1d25f8b`; fresh independent review APPROVED and hosted CI run `50912633772` passed 28/28 at exact head `a4c88b9abe5ea2683eeb4e1945d9f6a36fa76596`. The earlier 2026-12-21 `CANDIDATE, NOT LANDED` wording is historical; no rollout or new public compatibility promise is implied. |

**Owner-brief citation convention (the 2026-12-07 set).** The dispatch
briefs `OWNER-BRIEF-2026-12-07-SCENE-BOUNDARY.md`,
`OWNER-BRIEF-2026-12-07-BACKUP-BINDING.md` and
`OWNER-BRIEF-2026-12-07-WASM-INTERPRETER.md` were dispatch artifacts and
were never committed to this repository (no such path exists at any
commit). Their operative content was consolidated into
[DEVELOPMENT-PLAN.md](DEVELOPMENT-PLAN.md) (landed as `ad5dc141`, PR #209,
on the `2732a70` consolidation base): Wave-1a → [§2 Editor data](DEVELOPMENT-PLAN.md#2-editor-data),
Wave-1b → [§2 Editor data](DEVELOPMENT-PLAN.md#2-editor-data), Wave-2a →
[§5 Dependencies and gameplay](DEVELOPMENT-PLAN.md#5-dependencies-and-gameplay).
The pre-consolidation register rows that named them are preserved at
[0804e667](https://github.com/Willpatpost/PostRust/blob/0804e667/docs/engineering-excellence/PROGRAM-REGISTER.md)
(the commit that added the register; the campaign records at
[a4ed3fb](https://github.com/Willpatpost/PostRust/tree/a4ed3fb/docs));
the bare citations were retired by `93fdceb4` (the 2026-12-10 register
truth-up, which marked them historical). Cite the plan section, never the
phantom filename.

## Standing rules (inherited, in force)

- The worktree law: one dedicated worktree per lane; the integration checkout
  is never a write surface; one writer per file per lane.
- The fold discipline: re-check `origin/main` before every landing; merge it
  into the lane branch; no-content-change folds carry their own gate re-run.
- The pen order: a lane touches `engine-ci.yml` ONLY to move its own census/
  test pin companions from measured actuals (plus the selftest literals that
  track them); anything else is stop-and-record, never a unilateral edit.
- CD-18: dependency and optimization landings make NO performance claims;
  allocation-census effects are measured and reported, never advertised.
- The determinism pins of record (move only with measured rationale):
  `engine=6504123a47cab66f`, `state=937bd3b6f56f07e0`, save-len 1209,
  save-fnv `c6c1b46c7d21843b`; <!-- drift-check: census --> census **4/4/0/12/18** at E-6 completion (#291, merged at `40c77918`; re-measured at current main `5e58d811` on 2026-12-28). The earlier 4/4/0/12/50 at `7bc43b19` is dated pre-merge history.
  (2026-12-19, the [DOCS-RECON](DECISIONS.md#docs-recon--the-2026-12-19-documentation-reconciliation-m01)
  re-measure; e6-4 moved the build-inclusive shape 43→12 — naga retired
  from build-dependencies, dev-side only — and the lock 52→50); the
  post-E-5 `4/4/0/43/52` at `57fc375f` and `7/7/0/45/55` through #265
  stay dated history.

## Device follow-ups

Reconcile the [device list](#deferred-engineering) with the dated runs before
scheduling hardware. The November 30 session left the exposed/occluded capture
comparison, matched P4 latency, X4 real runs, P5 bloom and cadence, G8 R10,
G7 pose spans, synchronization validation under load and S4 offscreen smoke.
The December 1 session records the editor sequence and the lighting and pitch
decisions. The December 4 CD-05 run leaves free-look with audio and frame
limits to the owner. The [release checklist](ALPHA-PORTABLE.md#windows-and-gpu-checklist)
and DE-4 physical-device evidence remain separate gates. See the
[session records](README.md#document-history) for measurements.

## Audit inventory

Find the [foundation findings](#2a-the-foundation-audit--fa-01fa-27-at-the-december-7-baseline),
[closed-audit residuals](#2b-qualified-remainders-from-closed-audits-counted-closed-recorded-residual-work)
and [deferred December items](#2c-dec2-program-leftovers--owner-gated--parked--queued).

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/REMAINING-AUDIT-ITEMS-2026-12-07.md)

### 1. The audit inventory — what each audit was, and what happened to it

| Audit | When / tree | Items | Final state |
|---|---|---|---|
| Pre-handover programs (strict-audit-IV `096f8d9`, INDEPENDENT-AUDIT `be910bf`, the per-crate sweeps) | Nov 27–28 | ~172 register rows (A/B/Q/CA/T/NEW) | **Retired by the owner's clean-slate handover 2026-11-28/29** — closed by owner decision, not by completion. ~100 rows were frozen short of closure ("dispositioned" ≠ closed) and were never re-adjudicated; the two later full-project audits (Nov 29/30, Dec 6) re-covered the same surfaces at later trees, so the frozen rows are superseded-as-record. Only T13/T14 were subsequently closed (via project-review PERSIST-05). **Live descendants carried in §2.E** (rig bars, parked boundaries, deferred ideas, the lane-t19 question). |
| Project review ([`audits/project-review.md`](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/engineering-excellence/audits/project-review.md) + [REVIEW-REGISTER.md](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/engineering-excellence/REVIEW-REGISTER.md)) | Nov 28, `a21f625` | 38 findings | **38/38 LANDED (VERIFIED), zero open.** AUDIT-1..11 all ACCEPT/ACCEPT-WITH-NOTES, every material audit note corrected in-tree. Open tail is not findings: the rig bars and parked boundaries (→ §2.E). |
| nov29audit (`docs/nov29audit.md`, branch-only) | Nov 29–30, `8572b3d` | 109 findings (12 P2 / 33 P3 / 64 P4) | **109/109 closed at the owner ceiling** (108 landed + SHELL-05 superseded-by-CLI-evolution). Closed by: 2 seat-executed CI/docs PRs, na1–na5 (10), P3 waves na6–na17 (32), na25 (1), P4 waves na18–na24 (64). **12 qualified remainders → §2.B** (counted closed, recorded residual work). **Branch deleted 2026-12-07** after the item-by-item cross-reference verification — every remaining item captured; the CA-14 design record that rode the branch restored to the repo at `crates/engine-renderer/src/scene_contract_design.rs` |
| dec2 trio → [`dec2consolidated.md`](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/dec2consolidated.md) (CD-07 ADOPT; maintained home = [the December campaign](#december-campaign-and-workloads)) | Dec 2, `5c9d9d9` → executed to Dec 5 | 82 canonical rows (39 F / 18 CD / 6 C / 12 W / 7 R) | **61 resolved** (33 findings via PRs #141–#188 or ratified record; 10 CD decisions; C0–C3+C5; W1–W10+W12; D0/D1/D2; R4-1a; R0/R1). Register-lag closures verified via merge history: #166 (CD-03), #183 (F-38), #187 (F-31), #188 (F-37). **Not resolved: 21 rows → §2.B/§2.C.** |
| Foundation audit + continuation (F01–F21 + F22–F27) | Dec 6, `41bb7d6` / `3dab8db` | 27 findings | **27 open at the December 7 snapshot** — the historical code-side list → §2.A. (E-4, in flight, absorbs parts of FA-01/FA-09/FA-12.) |
| [Dependency rulings](FUTURE-SCRIPTING-AND-DEPS.md#dependency-rulings) (#201) | Dec 7, `d91d06a` | rulings, not findings | Governs §2.D (the dependency end-state). Also **closes dec2's CD-09 scripting-ladder gate by ruling** (rhai removed from the ladder; `wasmi` never a dependency). |
| Review-campaign AUDIT-1..10 (process audits of landings) | Nov 28–29 | verdict registers | All ACCEPT-class; pin-recompute/per-binary audits of the landing chain — no remaining items. |

---

### 2. THE REMAINING ITEMS

#### 2.A The foundation audit — FA-01…FA-27 at the December 7 baseline

Grouped by the audit's own readiness table ("when this must be fixed").

| ID | One-line (from the audit) | Severity/status | Notes |
|---|---|---|---|
| **FA-05** | A successful document save can make the project fail to reopen — admission (constructor/`with_object`) omits the reader's 4,096-reference limit and 65,536-object cap; an accepted journal revision the next open refuses | High, **reproduced** | **RESOLVED by Wave-1a** (PR #211, merge `a05ba513`: one admission rule per invariant from construction through save, `f2f4e4ef`). Original gate: before relying on authored data |
| **FA-06** | Interrupted asset publication can permanently block reimport — bytes written directly to the final hash name; a prefix there reads as `Corrupt` on retry | High | **RESOLVED by Wave-1a** (PR #211, merge `a05ba513`: staged, verified, atomically published asset registration, `184c2049`). Original gate: before valuable data |
| **FA-11** | A verified campaign backup omits imported asset files — `assets/<hash>` payloads not captured; restore yields `AssetError::Missing` | High for editor projects, **reproduced** | **RESOLVED by Wave-1b** (PR #217, merge `29bf37d1`: asset-inclusive manifest v5 + the joint acceptance test). Original gate: before valuable data |
| **FA-20** | Restoring an editor project to its original folder can be refused as relocation on Windows (extended-length/verbatim path-spelling mismatch in the binding comparison) | High on Windows, **reproduced** | **SOURCE DELIVERED by Wave-1b** (PR #210, merge `9723eb4b`: the owner-ruled ordinary/verbatim equivalence at comparison, `c8a5bad8`); the Windows verbatim-spelling leg stays owner-rig with the §2.E device queue |
| **FA-21** | The durable root descriptor loses native path information (`to_string_lossy`) — distinct roots can acquire the same stored spelling | Confirmed from source | **RESOLVED by Wave-1b** (PR #210, merge `9723eb4b`: the native-path descriptor policy at every creation/open/restore site, `9f0680f8`/`97310fc6`); the Windows verbatim-spelling leg stays owner-rig |
| **FA-22** | Some valid campaigns cannot produce a verified backup — manifest reader caps the campaign ID at 1,024 bytes vs the canonical 65,536 | Backup compat, **reproduced** | **RESOLVED by Wave-1b** (PR #210, merge `9723eb4b`: the manifest cap aligned to the canonical bound, `5dfe183f`/`97310fc6`) |
| **FA-14** | Mesh import ceiling applied after the allocation — the whole user-selected file is read synchronously before the 64 MiB length check | High for editor responsiveness | **RESOLVED by Wave-2c** (PR #218, merge `b07f553c`: the opened handle's metadata is checked before any whole-file allocation; the read is capped at 64 MiB + 1, `9dfd029b`). Original gate: before expanding import/viewport |
| **FA-15** | Local HEAD and backup manifests read without a byte bound — a damaged store consumes memory ∝ a stray file | Confirmed from source | **RESOLVED by Wave-1b** (PR #210, merge `9723eb4b`: bounded manifest reads, `9f0680f8`). Original gate: before expanding import/viewport |
| **FA-16** | Asset verification allocates a second full copy (whole-file read to hash, even on verify-only/reimport paths) | Confirmed from source | **RESOLVED by Wave-2c** (PR #218, merge `b07f553c`: bounded incremental SHA-256 verification for verify-only/reimport/staged publication, `9dfd029b`). Original gate: before expanding import/viewport |
| **FA-18** | Viewport drags depend on how SDL groups events into frames — press+release in one poll leaves `drag_in_flight=true`; same sequence split differently commits different edits | Confirmed, **replayed** | **RESOLVED by Wave-2c** (PR #218, merge `b07f553c`: ordered positioned input edges; partition-independent in the integrated shell/hub path, `9dfd029b`/`ad078b22`; the live-router battery re-ported by #249, `89bcde50`). Original gate: before expanding import/viewport |
| **FA-23** | Duplicate-name checking scans all preceding JSON members — O(N²) before subset admission (28/120/496 comparisons at 8/16/32 names) | Import scalability, **measured** | **RESOLVED by Wave-2c** (PR #218, merge `b07f553c`: per-object `HashSet` membership with identical key equality, duplicate refusal and error ordering; acceptance corpus bit-identical, `9dfd029b`). ≡ noted-but-deferred at imp1 (Dec 1) — see §3 |
| **FA-04** | Replay portability — host sin/cos in player/adversary patrol; ordinary turned movement lacks the byte-identity guarantee | Known, open at the house-principle level | **RESOLVED by Wave-2b** (PR #214, merge `2a03ea3d`: the hand-rolled bit-portable sin/cos at the five sites; PR #223, merge `167a6f46`: the residual engine-slice sites; the residual host tan/atan2/hypot documented at the sites). ≡ dec2 F-27's resolved finding; FA-04 was its live residual — see §3 |
| **FA-17** | An admitted animation clip can return NaN at its own authored keyframe — `p0 + (p1−p0)·α` overflows before the multiply (±f32::MAX keys) | **Reproduced** | **RESOLVED by the FA-17 lane** (PR #220, merge `cf774348`: finite translation interpolation, `c34e34ff`; the interior α=1 twin closed in review round 2, `d5b80b19`). Original gate: before portable-replay/finite-output claims |
| **FA-02** | Performance evidence can pass without a run — the summarizer exempts double-run routes; a header-only TSV certifies "no defects" | Confirmed (verifier defect) | **RESOLVED by Wave-2d** (PR #212, merge `35240211`: the summarizer verifies the route protocol before folding, `d9c9dd15`). Original gate: before new measurements justify optimization |
| **FA-03** | Stale build provenance — the stamp watches the slice package + git refs, so an unstaged edit in engine-core changes the binary while the stamp reads clean | **Reproduced** | **RESOLVED by Wave-2d** (PR #212, merge `35240211`: the stamp watches the inputs actually used, `03fa2455`). Original gate: before new measurements |
| **FA-09** | Two measurement packages have stale lockfiles (`perf-w2-10k-cell`, `perf-w5-paired-60hz` fail `--locked`; built without it) | **Reproduced** | **RESOLVED by E-4** (#202: the W5 regen in-lane + the standalone W2 re-resolution `8ee2d3b`) |
| **FA-12** | The W5 persistence baseline silently skips its worker fault tests — `pp_b4_worker` invoked with `crash-test-seams` only; the fault cases need `test-support` | Confirmed | **RESOLVED by Wave-2d** (PR #212, merge `35240211`: the W5 `w5-pp` route runs `crash-test-seams,test-support`; 20/20 fault cases measured, `be883277`) |
| **FA-07** | Opening a document scales with unrelated history — the parent-record walk from the campaign head (1/17/257 reads at 0/16/256 unrelated records) | Confirmed, **measured** | **RESOLVED by the latest-scene locator lane (PR #257, 2026-12-12, remediated per its first review: measured K+3/4/5 at base, the RED witness [4/20/260], the session-anchored flat lookup — a constant ≤2 reads, walk-proven facts + head-equality + hash re-verification, the advisory row and absence probe DELETED — see DECISIONS "FA-07 latest-scene locator")** |
| **FA-08** | Skeletal asset slots accumulate after release — N admit/release pairs can leave N retained slots at zero occupancy | Confirmed from source | **RESOLVED by the slot-churn lane** (PR #261, merge `f55d4ca3`: generation-safe LIFO slot reuse, `68749549` + the free-capacity reserve remediation `cb1b3c27`). Original gate: before scaling |
| **FA-19** | The frame visibility planner compares every material range × every surviving span (2,048/32,768/524,288 checks at 64/256/1,024 groups for 32/128/512 outputs) | **Measured** (CPU) | **RESOLVED by the frame-visibility lane** (PR #258, merge `ada57ec3`: the adaptive range×span sweep, `92172eb1`; bit-identical to the exhaustive oracle). Original gate: before scaling grouped rendering |
| **FA-24** | Repeated saves of an unchanged document add durable history — 129 unchanged saves kill undo-after-reopen (the bounded recovery walk's revision allowance) | **Reproduced** | **RESOLVED by Wave-1a** (PR #211, merge `a05ba513`: the unchanged-save no-op at the writable service boundary, `08bb9cd3`) |
| **FA-25** | Rotation can publish an ownership manifest its own reader refuses — serialization/publish without checking the 1 MiB / 65,536-name caps | Confirmed from source | **RESOLVED by Wave-1b** (PR #210, merge `9723eb4b`: ownership-list pre-publication validation, `97310fc6`) |
| **FA-26** | A dormant NPC can still expose a stale live memory view — `capture_dormant` leaves the `live` entry (mixed is_dormant/is_active/live-score state) | **Reproduced** | **RESOLVED by the npc-memory lane** (PR #259, merge `8ac0aa6e`: the dormant-witness transition pinned through every public view, `32751847`) |
| **FA-27** | Reading shared reputation inspects unrelated NPC history — 0/64/1,024/4,096 records visited per query with zero candidates | **Measured** | **RESOLVED by the npc-memory lane** (PR #259, merge `8ac0aa6e`: the shared-reputation fold's flatness measured and pinned, `7b5c6006`) |
| **FA-01** | The status page describes the dependency campaign as executed to its end state (incl. `ash`/`rusqlite` removal) while both remain declared | Confirmed | **E-4 + E-5 RESOLVED** (`rusqlite` gone since #202; the final ash removal MERGED as #266 at `57fc375f`); completes with E-6 + the README truth-up |
| **FA-10** | Sample-only changes bypass the tests that consume them — `sample/**` absent from both CI paths filters; `sample_alpha` runs only in heavy g1 | Confirmed from source | **RESOLVED by Wave-2d** (PR #212, merge `35240211`: the consumed sample path joined both trigger filters, `19a2cc60`) |
| **FA-13** | Redundant public names for one editor operation — two enum variants, three type names, two equivalent apply methods, no distinct consumer | Low | **RESOLVED by Wave-1a** (PR #211, merge `a05ba513`: the redundant editor-operation names retired, `34cecda3`) |

#### 2.B Qualified remainders from closed audits (counted closed; recorded residual work)

**From nov29audit (all counted within 109/109):**

| ID | Recorded remainder | Status |
|---|---|---|
| NOV29-PERSIST-02 | The broader "literal chain-reads streaming restage" stays **PARKED, owner-dispatch only** | ≡ IDEA-BOARD §2 P5 boundary #3 — one item, see §2.E |
| NOV29-PERSIST-17 | The `read_record` twin was **not converted** — an unlocked record-read surface is an owner decision | Owner decision pending |
| NOV29-PERSIST-14 | The rotation classification copy remains (the journal stays the live handle until the flip); eliminating it is an owner call | Owner call |
| NOV29-PERSIST-08 | The index-map arm not taken — a future map must be earned by a production caller | Informational |
| NOV29-PERSIST-12 | One fixture helper is total by construction rather than `Result` (rationale recorded) | Informational |
| NOV29-SLICE-11 | `DemoWorld` log/counters **unbounded by design**; a ring needs a versioned domain bump + accepted repin | Parked-by-design |
| NOV29-CORE-06 | Renderer-side typed mesh admission recorded as follow-up material (compat path keeps the bounded-palette check) | Follow-up material |
| NOV29-SHELL-10 | fifo→Fifo unification **owner-rejected-for-now**; would ride DECISION-E10 D-6 in a future presentation-options cleanup | Rejected-for-now |
| NOV29-SHELL-20 | Duplicate transitive version families (syn 2/3, hashbrown ×3, foldhash ×2) still present; "re-check at the next dep touch" | ≡ §2.D — most leave with E-4 (rusqlite tree) and E-6 (naga's indexmap) |
| NOV29-DOCS-09 | The superseded-push-cancels half: the forced-pair evidence collection plan never executed | → §2.F |
| NOV29-RENDER-10/-11/-12/-13/-16/-18 | Source fixes landed; the **device legs remain owner-rig**, never explicitly closed (CD-05 plausibly exercised some, unrecorded) | ≡ §2.E rig-bars family |
| NOV29/m5a — image decode / the WorldMaterial route | Image decode (PNG/JPEG) is OUT of the glTF subset **by recorded choice** — typed refusals; "the dependency question correctly routed to a future lane/owner decision if authored images are ever wanted"; the WorldMaterial route is the image-decode lane's | Deferred product/dependency decision (m5a, PR #135) |
| NOV29/m5c — the per-frame lit-mesh route | "An engine-renderer follow-up for the owner's list (the box gizmo covers the live drag — NOT M5-blocking)" | Renderer follow-up, unassigned |

**From dec2 (unassigned standing risks — no lane, gate, or remedy ever assigned):**

| ID | One-line | Status |
|---|---|---|
| D2-F-26 | Panic surfaces on public paths: four pipeline `expect`s (`pipeline.rs:2311/2377/2517/2863`), the spine's deliberate loud panics (with `try_*` mirrors), animation pub-path asserts (by design) | Open, unassigned (GLM §13.5 standing risk) |
| D2-F-32 | [Snapshot classification](DECISIONS.md#session-snapshot-classification) shares the decoded predicate and preserves the raw recovery recognizer | Merged #353 at `7e1a35cb` |
| D2-R4-debug | The deterministic-debugging fixtures line (capture project revision, scripted input, tick fingerprints, repro metadata) — named in the roadmap, never assigned a lane | **PARTIALLY DELIVERED — CURRENT STATUS 2026-12-23:** the canonical replay-record/verify CLI landed in #274 at `dbcca4dec1b9c6dc313685d97a1e703c52662a2e`; the terminal timeline/workflow strip landed in #330 at `46aa22e7e56f9ff56bbc773882c113ce3192e470` and #341 at `9a36ce5c22b8cabf7fd8300de197a7e33a2e19dd`. Arbitrary-user-project capture remains a distinct open gap, and live editor-hub scrub UI remains absent and owner-gated; the whole deterministic-debugging concern is **not complete**. Source base/head `5b3bdc9891aca0fc48b9470e9934944bce99ed73`, tree `e4df3e19115985ee6ba968927ed1c892c8d1c856`; evidence `/home/coder/orchestration/campaign/evidence/docs-truth/CLAIMS.md`, `replay-source-initial.log` (exit 0), and `app-live-replay-search-initial.log` (expected no-match exit 1). *Original status preserved as history:* Open, unassigned |
| D2-CD-08 | Goal posture: confirm "most optimized" stays within the tie-break law (determinism/correctness outrank speed) — executed as recommended, never formally ruled | Unruled confirmation |
| D2-CD-16 | Phase ordering (cleanup → data model → triad → breadth → differentiators → platforms) — executed as recommended, never formally ruled | Unruled confirmation |
| D2-S-03…S-06 | Baseline adjuncts never dispositioned: S-03 product/diagnostic binary separation; S-04 persist public-surface API tiers; S-05 protocol-literal documentation check; S-06 legacy overlay builders as oracles | Undispositioned |
| D2-S-07 | External evidence-retention policy | **DELIVERED 2026-12-28** — [EVIDENCE-RETENTION](EVIDENCE-RETENTION.md) defines the package manifest, custody/retention rules, absent-package register, and fresh-reviewer retrieval procedure. Missing historical packages are marked unavailable, never fabricated. | Owner/custodian decides which original packages justify retrieval or regulated retention and records the outcome in the guide's manifest. |

#### 2.C dec2 program leftovers — owner-gated / parked / queued

| ID | One-line | Held by | Resolving looks like |
|---|---|---|---|
| D2-F-24 / CD-14 | `WIRE_MAXIMUM = u64::MAX` documented-but-unenforced; composition boundaries must remember `restore_with_limits` | **RATIFIED + STAGE-2 ENFORCED** ([D2-F-24-RESTORE-LIMITS.md](D2-F-24-RESTORE-LIMITS.md), PR #287 merged + the Stage-2 enforcement PR on `ee/restore-limits-enforcement`: L1 the 124 B ceiling at both play doors; L2 the 342+26·boundary checkpoint ceiling + checked arithmetic + the bounded file read; G the anchor continuation-state validation (verified reconstruction, format-free, the driver-look domain); FINDING 3 the dense-identity admission gates. RED-first, no format change; L3 binds the v2-anchor crossing landing. **R02 extension landed** ([DECISIONS.md](DECISIONS.md), the R02-REPLAY-NAN-ANCHOR entry, `ee/replay-nan-anchor`: the nonfinite admission at the parse both replay doors share + the trace-recording policy byte joining G's compared continuation; the L2 metadata-vs-read TOCTOU REVIEWED + reported — the owner-named single-handle capped read awaiting their word) | The L5/L6 follow-up inventory (the report/asset reads + the checkpoint-dir growth) as its own measured-proposal document; L3 at the v2-anchor landing; the TOCTOU fix on the owner's word |
| D2-F-25 / CD-15 | 2²⁰ traversal ceilings on walks/discovery/descents — fail-closed, typed | Parked watch item | Raise/configure only with measured rationale at first long-campaign symptom |
| D2-F-29 / R4-1b | R8 admission tier with zero in-tree consumers (staged for glTF skinning) | **RESOLVED by R4-1b** (PR #229, merge `3c27fafb`: the bounded glTF skin/animation admission, `e4f170b2`; the FA-05 ceiling closure `00f615e1`) | The glTF skinning subset (bounded skin/animation import, CPU-oracle equivalence, pose digests pinned cross-crate) — also closes NOV29-CORE-06's follow-up |
| D2-C4-glTF | `app/gltf.rs` natural-seams split (container / JSON+base64 / validation / mesh / mapping / fixtures) | **LANDED in #252** (merge `64766cfb`; [workload admission and module boundaries](DECISIONS.md#workload-admission-and-module-boundaries)) | One public import entry and typed refusal vocabulary, baseline comparison recorded |
| D2-C4-carriage | [Player queries, camera and batch codec](DECISIONS.md#follow-up-on-the-five-partial-assessments), [persistence demo](DECISIONS.md#workload-admission-and-module-boundaries) and [Vulkan upload and recording](DECISIONS.md#editor-ownership-and-simulation-costs) splits | **LANDED in #252** (merge `64766cfb`). Remaining candidates: `ancestry_accounting.rs`, `encounter_demo.rs`, `main.rs` + the seven S-01 census rows | Per-file ownership maps when a feature lane touches the file |
| D2-C4-spine | Lane storage, transitions, retention, codec, fingerprints and batteries | **LANDED in #252** (merge `64766cfb`; [scheduler results and final audit](DECISIONS.md#scheduler-results-and-final-audit)) | 73 spine tests and 48 cross-commit comparisons passed locally; the merged tree's CI is the cross-platform record |
| D2-D3 | Multi-object/selection/asset-instance features onto the D2 editor core | **PARTIALLY DELIVERED — CURRENT STATUS 2026-12-23:** shared definitions/instances landed in #221 at `b2bbca8000bb47117e51820dbbef200e57f7d38e`; parent/hierarchy landed in #248 at `9a2e820d3180a5f4d105e9a6efffe23ade006867`; create/duplicate/delete landed in #283 at `c72b1fd18d8ee5a9de8c4687da85eaea70c2e267`. The general shared-art inspector (asset type, identity, user count, and unavailable content) and simultaneous multi-selection remain **absent**; sign-specific bind presets and sequential draft stashing do not close those gaps. Source base/head `5b3bdc9891aca0fc48b9470e9934944bce99ed73`, tree `e4df3e19115985ee6ba968927ed1c892c8d1c856`; evidence `/home/coder/orchestration/campaign/evidence/docs-truth/CLAIMS.md`, `editor-source-initial.log` (exit 0), `shared-art-inspector-search-initial.log` (expected no-match exit 1), and `multi-selection-code-search-initial.log` (expected no-match exit 1). *Earlier assessment preserved as history:* **PARTIALLY DELIVERED** — the parent/hierarchy step landed as #248 (merge `9a2e820d`: schema-core `a50bb2d3` + the held inspector/outliner UI `1d757fb1`); the remaining multi-object/selection/asset-instance features stay owner-gated at the R2 staircase gate (D2 landed as #184) | The D0 contract's steps, each with migration fixture + failed-migration non-destructive test + save/reopen equivalence + undo/recovery evidence |
| D2-R4-1c | Deterministic physics v0 seeded from `collision.rs` + the character controller (fixed-order, integer-first, sqrt-only) | **RESOLVED** (PR #251, merge `b7677fcc`: the deterministic dynamics core, `64812e0f`; 32 tests) | Rigid prisms + impulses, sleeping islands, fixed-tick inside the spine fingerprint perimeter |
| D2-R5 | Measured optimization — selection from W1–W12 only; renderer arc A → bindless, multithreaded recording, GPU-driven culling | Queued (no landing recorded); CD-18 budgets bind every landing | One mechanism at a time behind a differential oracle, bit-compared, under the CD-18 gates |
| D2-R5-arc-A | Parked renderer follow-ons: the R7 span writes (parked behind the G4 fence) and the R4 whole-object clamp (parked, re-open condition recorded) | Parked | Complete arc-A's four-step material-count migration first, then reopen under the recorded conditions |
| D2-R6 | Asset pipeline (BCn first), UI toolkit, renderer arc B, 2D pass family, editor hardening; then the determinism cash-ins (lockstep/rollback, time-travel debug UX, server-side replay verification) and platform breadth | Per-item owner-gated | Each item needs its own owner approval + demonstrated project requirement (+ CD-09/CD-10-class approvals where applicable) |
| D2-F-35 / CD-06 / R3 | Location-bound projects as a UX cliff (recovery-path wording never surveyed end-to-end) + the alpha prepared-not-released | CD-06 closed-until-M5-gates; R3's Windows-walkthrough + physical-GPU legs owner-rig | The clean-Windows walkthrough on the exact release tree + both semaphore branches on the physical GPU; then the distribution decision; then first-run sample authoring |
| D2-CD-12 | Scratch-key entropy (F-11's doc half landed; the entropy-source strengthening parked) | Parked | Strengthen within the zero-dep pillar only if scratch transport crosses a trust boundary |
| D2-OD-7 | Asset retention/GC — none in D1 (files never deleted); the bounded-sweep policy | **DESIGN DELIVERED 2026-12-15** ([Asset GC design](DECISIONS.md#asset-gc--the-non-destructive-asset-inventory-and-retention-policy-design-2026-12-15): the non-destructive inventory + reachability map + the mark-only/advisory/owner-confirmed policy ladder, per the owner's standing ruling — ZERO destructive code; collection stays gated on a separate owner authorization) | The owner reviews the design; any collection lane is separately authorized from it |

#### 2.D The dependency end-state — ruled 2026-12-07, in flight ([FUTURE-SCRIPTING-AND-DEPS.md](FUTURE-SCRIPTING-AND-DEPS.md))

The end state: every crate hand-rolled or path-internal **except the SDL3
carve** (`sdl3`/`sdl3-sys`/`sdl3-src` + `bitflags`/`libc`/`windows-link` + the
C build toolchain).

| Item | Status | What remains |
|---|---|---|
| **E-4 — the rusqlite elimination (Shape B)** | **LANDED** — PR #202 merged 12:18:43Z at `26498ea`, CI 20/20 on the final head `f769f0e` (run 47815111817) + the merge-push run 20/20 on main (47818762188); lane closed clean at 13:0xZ (zero unresolved stop-and-records; report `depelim-e4-f769f0e.md`); an independent two-reviewer loop produced the corrective `172bf08` (+142/−109, 7 files) narrowing the `unsafe_code` exception to the FFI module only + backup parity | Resolved: the rusqlite tree (8 crates; lock 70→55), NOV29-SHELL-20's rusqlite-side duplication, FA-09 (both lockfiles), FA-01's rusqlite half. **Census was 7/7/0/45/55 at that landing** — the default shape then equaled the no-sqlite shape: SQLite functionality at zero registry-crate cost; the E-5 removal moves it to **4/4/0/43/52** at `57fc375f` |
| **E-5 — the ash elimination** | **COMPLETE** — L1 #199 (the sdl3 re-point); L2–L3q through #260 `9e9a2eb6`; residue sweep #263 `03fad870`; final-removal prep #264 `729bee36` + #265 `45d01f24`; final removal **MERGED as #266 at `57fc375f`** (2026-12-14) | The arc is closed: DE-4 closed by the 2026-12-14 sign-off (capture byte-equality, GPU timestamps, allocation census, and the CD-05 corner route on the physical GPU); the post-qualification cleanup ledger is a separate owner-called follow-up |
| **E-6 — the hand-rolled WGSL shader compiler** (DE-6 reopened) | **COMPLETE** — the arc E6-0..E6-5 landed (#280 the WGSL corpus, #282 the frontend, #284 the layouter, #285 the emitter, #290 the E6-4 byte-identity qualification, **#291 `40c77918` the E6-5 naga removal** — the owner's signed pixel-identity verdict PASS the gate; the census **4/4/0/12/18** at the merged tree) | The E65 rig dossier + runbook landed with #291 ([E65-PIXEL-IDENTITY-RIG.md](E65-PIXEL-IDENTITY-RIG.md); the [depelim-e6-brief](../depelim-e6-brief.md) the plan of record); the lock dropped 50→18 (the 32-crate naga oracle chain left; the SDL3 carve + its C toolchain + six lock-side satellite source crates remain); the [E-6 completion record](DECISIONS.md) carries the four rig SHAs, the leg results, and the named residual |
| **The house WASM interpreter (Wave-2)** | **DELIVERED** (PR #215, merge `462fbc2f`; ruling: never `wasmi`; `rhai` removed from the ladder) | The post-alpha host binding is the next consumer; the official spec suite is committed test data + differential fuzzing against the `wasmi` dev-only oracle; **this ruling closes dec2's CD-09 scripting-ladder gate** |
| The SDL3 carve | RULED (the sole sanctioned registry surface) | Nothing — standing |

#### 2.E The inherited owner-side queues (from the frozen/review eras — still live)

**The open owner-rig bars** (IDEA-BOARD §1; the rig is the authority):

| Row | Bar | Note |
|---|---|---|
| 1 | G2/R6 FrameSubmit-fault witness — end-to-end transactional-admission witness on a validation-enabled device | Also settles two ratifications' device legs (D-G1-2) |
| 2 | G1 FrameSubmit-fault exercise + surface bars — against the landed capture-publication boundary | — |
| 6 | G4 replacement-peak + palette census — device scene-replacement peak vs `resident_device_bytes` | — |
| 7 | G6 skinned-vertex GPU comparison + `census_composition` | — |
| 8 | G7 pose-half span writes — the G4 F-2 fence (`skinned_draw.rs` MATERIAL_COUNT territory) | ≡ D2-R5-arc-A's parked span-write family |
| 9 | G8/R10 acceptance battery on device — three-arena growth, slow slot, >64 MiB stream, error-between-chunks retry | — |
| 10 | P1 Windows MediumSource re-run — real-I/O injection on the rig | — |
| 11 | P3 Windows public-API re-run — the bound-backup/restore arm | — |
| 13 | P5 bloom/cadence calibration — pod-measured only, `[ASSUMPTION]` label standing | ≡ P5 parked boundary #4 |
| 18 | X4 populated-route real-run series — the four-quantity RouteSeries split | — |
| **+W11** | dec2's `editor-cold-interactive` physical sessions (first usable frame, input-to-present, steady-state, VRAM + the offered maximal free-look run) | The harness + pod session landed (#180); the physical legs remain owner-rig |
| residuals | Row 3 (receding-checkerboard capture), row 4 (device world-material chain), row 16 (GPU frame-time percentiles — the retained-vs-regenerated half) | Partial |
| family | The NOV29-RENDER-10/-11/-12/-13/-16/-18 device legs | Same owner-rig class; never explicitly closed |

**Parked boundaries (decisions proceed; ratification may extend, never silently):**
- **P5's five** (DECISION-P5 §4): the generic-append family gate; ledger tiering past segment/sketch budgets; **the literal chain-reads streaming restage (≡ NOV29-PERSIST-02 — one item)**; the bloom/segment/cadence calibration (≡ rig row 13); the journal decoded-history generational bound.
- **G8's two revisitable parameters**: D-G8-1 (the 16 MiB growth budget), D-G8-4 (the scene-swap family boundary).

**Deferred engine ideas** (IDEA-BOARD §3): §3.2–3.9, §3.12 open as future work (§3.1 lit-material and §3.10 landed).

**The lane-t19-animation question**: the stale pre-handover RUNNING row — integrate the lane's preserved work or retire it under the clean-slate plan; no action without owner direction.

#### 2.F CI health / watch items

| Item | Status |
|---|---|
| The audio-flake load-sensitivity battery | Candidate audit item (2 recorded occurrences, rerun-green both) — "a load-sensitivity battery on the CI runners; never a test weakening" |
| Known flake classes (rerun-once, never weaken) | macOS contention (6 occurrences — most recently #193); macOS spine-flatness timing; the Windows config-batteries filesystem-state gate |
| NOV29-DOCS-09's forced-pair evidence | The superseded-push-cancels half of the concurrency ruling — the collection plan (forced-pair run logs) never executed |

---

### 3. The dedupe map — repeats consolidated (the same item across audits)

1. **The parked streaming restage**: NOV29-PERSIST-02's broader scope = IDEA-BOARD §2 P5 boundary #3. One item (§2.E).
2. **Device-leg verification**: NOV29-RENDER-10/-11/-12/-13/-16/-18's owner-rig legs = the IDEA-BOARD §1 rig-bars family = W11's physical sessions. One class (§2.E).
3. **Replay portability**: dec2's F-27 was resolved; FA-04 is its live residual (the foundation audit itself cites F-27). One item (§2.A).
4. **The O(N²) duplicate-name scan**: FA-23 = the imp1 riding-minor noted at its site (Dec 1, "bounded O(n²) duplicate-member scan noted at its site"). One item (§2.A).
5. **Duplicate transitive families**: NOV29-SHELL-20 = the dependency end-state — hashbrown/foldhash leave with E-4 (the rusqlite tree) and naga's indexmap with E-6; syn 2/3 is build-graph only. One item (§2.D).
6. **The scripting ladder**: dec2's CD-09 gate is **closed by the 2026-12-07 rulings** (rhai removed; wasmi never a dependency) — its remaining work IS the interpreter arc (§2.D), not a separate decision.
7. **The distribution/installer question**: D2-F-35/CD-06/R3 is the standing "installer/Windows-alpha" queue item — one program (§2.C).
8. **Span-write parking**: rig row 8 (G7 pose-half) = D2-R5-arc-A's parked R7 span writes (the G4 fence). One family.
9. **The bloom/cadence calibration**: rig row 13 = P5 parked boundary #4. One item.

---

### 4. What was resolved and dropped (the accounting)

| Audit | Resolved | How |
|---|---|---|
| Project review | 38/38 | 27 packages + the bc1–bc7 bonus wave; AUDIT-1..11 all ACCEPT-class |
| nov29audit | 109/109 | 108 landed (2 seat PRs + na1–na24 waves) + SHELL-05 superseded; 10 qualified remainders extracted to §2.B |
| dec2 | 61/82 rows | PRs #141–#188 (+#166/#183/#187/#188 verified via merge history); C0–C3+C5; W1–W10/W12; D0/D1/D2; R4-1a; R0/R1; 10 CD decisions |
| Frozen pre-handover | retired by owner handover | ~100 rows frozen short of closure, superseded-as-record; T13/T14 closed via PERSIST-05; live descendants in §2.E |
| The ratification queue (NEXT-STEPS §4) | **complete** | All seven DECISION docs OWNER-RATIFIED 2026-11-30 — dropped from remaining |
| Dependency elimination | **5 of 5 targets + the ZERO** | E-0–E-3 + E-5 (complete through #266 `57fc375f`) + **E-4** landed (#189–#195, #199, **#202**); local-only registry crates = 0 since E-2; census 15/7/0/51/70 → 7/7/0/45/55 → 4/4/0/43/52 at `57fc375f` → **4/4/0/12/50 at main `7bc43b19`** (e6-4: naga retired from build-dependencies — dev-side only; [DOCS-RECON](DECISIONS.md#docs-recon--the-2026-12-19-documentation-reconciliation-m01)) → <!-- drift-check: census --> **4/4/0/12/18 at main `40c77918`** (e6-5: the official naga deletion at #291's merge, the owner's signed rig verdict the gate; measured at the merged tree by the standing orchestrator); **`ash` + `libloading` + `naga` retired — the SDL3 carve is the sole remaining registry surface** (every other crate hand-rolled or path-internal) |

---

### 5. Epistemic notes

- This is a **records consolidation, not a fresh audit** — dispositions are
  taken from the maintained registers, cross-checked against `origin/main`
  where the registers lag (the four dec2 register-lag closures were verified
  via merge history; the nov29audit 109/109 is the register's own closing
  reconciliation, which dec2 expressly declined to re-certify locally).
- The foundation F01–F27 states were re-verified against current main
  (2026-12-07): zero production landings since the audit trees; FA-09's W5
  half and the branch's census/pin companions are in E-4's committed tree.
- The ID collision is real: foundation `F24–F27` and dec2 `F-24/F-25/F-26`
  are **different items** — hence the FA-/D2- prefixes throughout.
- Sources: [the December campaign](#december-campaign-and-workloads)
  (originally `docs/dec2consolidated.md` at
  [4d0fd29](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/dec2consolidated.md))
  + `dec2campaign.md` + `dec2rulings.md` (the pre-pass-2 registers at
  [79d5b04](https://github.com/Willpatpost/PostRust/tree/79d5b04/docs)) + [`GLMForwardPlanDec2.md`](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/GLMForwardPlanDec2.md);
  the nov29audit trio (branch `docs/nov29audit` — **deleted 2026-12-07 after
  the item-by-item cross-reference verification**; its remaining-item content
  is captured herein, and the main-referenced CA-14 design record that rode
  the branch is restored to the repo at `crates/engine-renderer/src/scene_contract_design.rs`);
  [FINDINGS.md](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/engineering-excellence/FINDINGS.md)
  + [REVIEW-REGISTER.md](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/engineering-excellence/REVIEW-REGISTER.md),
  [IDEA-BOARD.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/IDEA-BOARD.md),
  [NEXT-STEPS.md](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/engineering-excellence/NEXT-STEPS.md),
  the FOUNDATION-AUDIT files (indexed as FA-01…FA-27 in
  [the audit inventory](#audit-inventory)), and
  [FUTURE-DEPS-AT-SCALE.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/FUTURE-DEPS-AT-SCALE.md)
  (maintained home: [FUTURE-SCRIPTING-AND-DEPS.md](FUTURE-SCRIPTING-AND-DEPS.md));
  `docs/depelim-{campaign,rulings}.md` (the pre-pass-2 records at
  [79d5b04](https://github.com/Willpatpost/PostRust/tree/79d5b04/docs)).

## Implementation and acceptance

The [development plan](DEVELOPMENT-PLAN.md) covers sequencing, tests and
handoffs. Check [live lanes](#live-lanes) for current assignments before
following the [dispatch guide](DEVELOPMENT-PLAN.md#1-dispatch-and-integration).

## Deferred engineering

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/IDEA-BOARD.md)

### 1. Owner-rig device bars — the rig is the authority

Device behavior that cannot be verified on the pod (no physical GPU here; a
software-Vulkan lavapipe stack was installed mid-campaign solely for CI-parity
verification of named batteries). THE BAR for every entry in this section is
the owner's rig (RTX 5070 Ti + Windows) — the campaign landed the source-level halves
and named these bars; nothing below was chased in-campaign. Environment
fact (the 2026-12-01 rig session): the rig's NVIDIA Win32 driver does not
implement `VK_EXT_headless_surface` — the offscreen route is
lavapipe/CI-only; the rig route is `SDL_VIDEODRIVER=windows` (the real
driver, real windows).

| # | Item | WHAT / WHY | THE BAR (owner rig) | POINTERS |
|---|---|---|---|---|
| 1 | G2/R6 FrameSubmit-fault witness | End-to-end transactional-admission witness on a validation-enabled device: prefilled capture destinations, request both on a visibly different frame, exercise the `FrameSubmit` fault knob — both takes pending, then the new frame after retry; color-only / shadow-only / submit-success/present-deferred arms. | Validation-enabled device run, both takes' dispositions observed; the audit's acceptance verbatim. | Register R6; `reports/review-g2-5a385c7.md`; AUDIT-1 notes |
| 2 | G1 FrameSubmit-fault exercise + surface bars | The same fault exercise against the landed capture-publication boundary, plus the exposed-vs-occluded capture comparison (`Clipped` vs `Unclipped`, the D-G1-2 A-vs-B evidence) and composite-alpha capability tables across drivers (incl. any without `OPAQUE`). | The D-G1 owner-rig bars 1–4; if the rig finds a driver misbehaving unclipped reads, decision D-G1-2 flips to option (B) as the named fallback. | Register R1/R3; [DECISION-G1](DECISIONS.md#g1-capture-publication) "Owner-rig bars"; `reports/review-g1-bcfe042.md` |
| 3 | G1 D-G5-3 composed-path visual calibration | The composed path's presentation encode re-baseline was EXECUTED CPU-side (`c205fb8`, six oracle sites + the OETF arithmetic verified by AUDIT-11); the rig remains the calibration authority for the on-device VISUAL delta itself (mid-tones brighten: linear 0.5 → byte 188, 0.18 → 118). | On-device confirmation of the intended delta **OWNER-CONFIRMED 2026-11-30** (the rig session's maximal-composition `--post` free-look run, 16,157 frames validation-clean — [RIG-SESSION-2026-11-30](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-11-30.md)); the receding-checkerboard capture during subpixel motion (G5's bar, next row) remains open. | Register R2/R1; [DECISION-G5](DECISIONS.md#g5-color-and-sampling) D-G5-3; `reports/audit-11.md` |
| 4 | G5 display/sampling device bars | The display delta on a live surface; a device world-material chain (sRGB decode-once at sample, trilinear + offline mips); the sRGB-attachment post generation (§3.3); the receding-checkerboard capture. | Visual confirmation on the rig **OWNER-CONFIRMED 2026-11-30** (the same run — [RIG-SESSION-2026-11-30](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-11-30.md)); the world-material chain and the sRGB-attachment post generation remain asset/future-gated; the receding-checkerboard capture remains open; capture/digest comparisons per the ratified contract. | Register R2; [DECISION-G5](DECISIONS.md#g5-color-and-sampling); `reports/review-g5-b65c133.md` |
| 5 | G3 planar shadow depth + capture byte-identity + `cascade_for` retirement + `Option<SceneBounds>` evolution | The shadow-bounds half's device legs: planar shadow-depth behavior, capture byte-identity of the shadow path, retiring the legacy `cascade_for` wrapper once `try_cascade_for` is device-proven, and the bounds-type evolution. | Device-proven `try_cascade_for` before the legacy wrapper retires; byte-identity captures. **DEVICE-PROVEN 2026-12-01** (render_shadows 4/4 in 2.36 s; captures byte-identical on device — 262,144 B, 0 mismatches per slot, through the typed drop and the post-drop map — [RIG-SESSION-2026-12-01](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-12-01.md)); the legacy `cascade_for` retirement is thereby AUTHORIZED. | Register R5/R9; `reports/review-g3-7cd230f.md`; AUDIT-5 notes |
| 6 | G4 replacement-peak + palette census | A device scene-replacement peak run against `resident_device_bytes` (the SceneLedger publish/retire/reap cycle under real fence timing), and the variable-stride palette census interactions (§3.5). | Measured peak bytes ≤ the ledger's bound (old + new ≤ 2 generations); the census rows. | Register R4; `reports/review-g4-9034cd9.md`; AUDIT-7 notes |
| 7 | G6 skinned-vertex GPU comparison + census_composition | GPU skinned-vertex color/shadow comparison vs the CPU oracles; the `census_composition` rig run; Windows count confirmation. | GPU/CPU agreement on the rig; the census battery green. | Register R8; `reports/review-g6-3cbddb5.md` |
| 8 | G7 pose-half span writes | The G4 F-2 fence: `skinned_draw.rs`'s compiled `MATERIAL_COUNT` descriptor-family territory. G7 shipped revision-gated whole-region writes (span machinery recorded + measured, never engaged). | Engaging the pose carve's span writes is renderer-side work gated on rig evidence (descriptor-family rebuild). | Register R7; `reports/review-g7-e85ddd4.md` |
| 9 | G8 R10 acceptance battery on device | Three-arena growth, slow slot, >64 MiB stream, error-between-chunks retry; p99 / worst-frame / GPU idle / peak bytes; validation-layers runs; the rig ink gates (incl. the `census_attach` 2→1 re-pin, D-G8-5). | The audit's acceptance battery, run on the rig; the D-G8-1 chunk budget revisitable with rig evidence, never silently. | Register R10; [DECISION-G8](DECISIONS.md#g8-resource-growth); `reports/review-g8-d2c38cf.md` |
| 10 | P1 Windows MediumSource re-run | Real-I/O injection re-run against the integrated tree (the Linux seam is source-level; the Windows arm is the rig's). | The P1 battery green on Windows real I/O. | Register PERSIST-01; `reports/review-p1-ef238bf.md` |
| 11 | P3 Windows public-API re-run | The bound-backup/restore public-API arm on Windows. | The P3 gates green on the Windows rig. | Register PERSIST-02; `reports/review-p3-bf53c7e.md` |
| 12 | P4 matched-workload capture latency | Capture-latency confirmation on the rig at a matched workload (the JournalFrontier O(1)-handle half's device leg). | Latency rows recorded on the rig; no threshold was gated in-campaign. **CLOSED 2026-12-01** (capture median 2.738–2.877 ms / p90 2.808–3.367 ms FLAT across 8/32/128 publications; frontier bytes 608/1888/7008 linear; 0 journal bytes per capture — [RIG-SESSION-2026-12-01](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-12-01.md)). | Register PERSIST-03; `reports/review-p4-4fcb6eb.md` |
| 13 | P5 bloom/cadence calibration | The bloom/segment/cadence calibration is pod-measured only — the `[ASSUMPTION: pod-measured, rig calibration pending]` label; part of the five parked boundaries (§2). | Rig data point; may restate or extend the parked boundaries, never silently. | Register PERSIST-05; [DECISION-P5](DECISIONS.md#p5-rotation-ledger) §4; `reports/review-p5-137d0bc.md` |
| 14 | S4 offscreen render smoke + Windows count | SIM-03's device legs: offscreen render smoke of the compacted-history domains; Windows count confirmation. | Smoke green on the rig; counts confirmed. **CLOSED 2026-12-01** (history_retention 9/9 in 3.79 s; Windows count 9/0/0 = the CI pin — [RIG-SESSION-2026-12-01](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-12-01.md)). | Register SIM-03; `reports/review-s4-369d42e.md` |
| 15 | S7 input-to-photon latency + smoothness | E9's display-run bar: input-to-photon latency on the target display (mouse-look and movement channels separately — the CPU half proves the look channel adds zero presentation delay by construction) and perceptual smoothness of the chase camera at 144/240 Hz (human check). | Perceptual confirmation **OWNER-CONFIRMED 2026-11-30** (the free-look run at the display's native cadence, uncapped — mouse-look same-frame, smooth — [RIG-SESSION-2026-11-30](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-11-30.md)); formal input-to-photon numbers not instrumented (no end-to-end latency tooling exists; the CPU half carries the by-construction proof). | Register E9; [DECISION-E9](DECISIONS.md#e9-presentation-interpolation) "Owner-rig items"; `reports/review-s7-857e2f9.md` |
| 16 | E8 fixed-camera pixel compare + frame-time percentiles | The static-range reuse is byte-identical by differential pin ⇒ pixel-identical expectation; GPU frame-time percentiles for the retained-vs-regenerated comparison; the resident route's device confirmation (§3.1). | Fixed-camera pixel compare on the rig; GPU-side percentile rows. **CLOSED 2026-12-01** (pixel compare + the encounter phases GREEN; the A/B byte-equality gate WIN32-fixed same-session in PR #123 — 0 differing bytes of 1,920,000, merged 20/20 at `da5b27d`; the GPU frame-time percentile half (retained-vs-regenerated) remains the follow-up rig item — [RIG-SESSION-2026-12-01](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-12-01.md)). | Register E8; `reports/review-e8-b2dd08d.md`; AUDIT-10 |
| 17 | X2 Windows git-worktree witness battery | The build-provenance watch set (linked worktrees, per-worktree HEAD, packed-refs) on git-for-windows — path comparisons through the canonicalizing helper, symlink/junction tolerant. | The 10-test battery green on the Windows rig. **CLOSED 2026-12-01** (build_provenance 10/10 in 0.67 s — linked-worktree resolution, branch-tip advance, packed-refs — [RIG-SESSION-2026-12-01](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-12-01.md)). | Register E5; `reports/review-x2-7d98fcb.md` §8 |
| 18 | X4 populated-route real-run series | The RouteSeries four-quantity split (poll-to-present / post-present / whole-iteration / paced interval) on a populated real route — no Vulkan on the pod; plus the delay-injection bias size on device. | Real-run series + bias rows from the rig. | Register E3/E12; `reports/review-x4-c0f57e0.md` |
| 19 | instanced_draws syncval under load (pod artifact) | The 23 syncval SYNC-HAZARD events in `instanced_draws` exist ONLY under pod load (P5 + measurements concurrent); the gate PASSED on the dedicated runner (run `46293900492`); present at base `74328f0` on the identical package set — NOT a campaign regression. | Owner-rig confirmation that the dedicated-runner behavior holds on real hardware. **CLOSED 2026-12-01** (render_instanced 8/8 in 18.09 s, real driver, validation ON, zero errors, byte-equal frames, skinning oracle max RGB error 1/255 — the pod's 23 SYNC-HAZARD events confirmed pod-load artifact — [RIG-SESSION-2026-12-01](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-12-01.md)). | LOG.md epoch-11 entries (defect D); `reports/audit-11.md` |

### 2. Parked boundaries (decision docs — ratification may extend, never silently)

The campaign rule: decisions proceed on the recorded choice and NEVER block on
ratification; the owner may restate or extend any boundary below. The one-line
what-needs-ratifying list lives in [NEXT-STEPS.md](https://github.com/Willpatpost/PostRust/blob/a4ed3fbf706e6159b6d555faa66875a865a1cf90/docs/engineering-excellence/NEXT-STEPS.md) §4 (the ratification
queue).

- **P5's five parked owner boundaries** (preserved from the t13/t14 design, unchanged,
  still parked — [DECISION-P5](DECISIONS.md#p5-rotation-ledger) §4):
  1. the generic-append family gate for the confirmed-ledger domain;
  2. ledger tiering past the segment/sketch budgets (saturation REPORTED in stats,
     never silently accepted);
  3. the literal chain-reads streaming restage;
  4. the bloom/segment/cadence calibration
     (`[ASSUMPTION: pod-measured, rig calibration pending]` — §1 row 13);
  5. the journal decoded-history generational bound.
- **G8's revisitable parameters** ([DECISION-G8](DECISIONS.md#g8-resource-growth)):
  the 16 MiB chunk budget (D-G8-1, marked **Revisitable** — with rig evidence, never
  silently) and the scene-swap family boundary (D-G8-4, likewise **Revisitable** — the
  dynamic-count rebuild removes blockers one family at a time; §3.6).

### 3. Deferred engine ideas — determinism pins / wire bytes are the bar

Optimizations and contract extensions the record flags as future engine work. Per owner
directive 7: **the bar for any optimization is determinism pins / wire bytes** (device
bars = owner rig, §1). Each entry names its natural landing surface as the record does.

- **3.1 The unlit-material scene-contract kind + the E8 resident upload-once route.**
  LANDED (2026-11-30, the s31 lane, PR #93): `RegionStatics` — the unlit
  vertex-colored kind with the full typed admission (empty/nonfinite/ragged
  refusals) — plus the context-held resident upload-once route (retained
  through swapchain/pipeline replacement, fence-drained replacement, atomic
  install); both consumers switched (the E8 encounter + the M2 room).
  MEASURED: the encounter's statics 13,104 bytes/frame → 0 (once at attach;
  full frame 104,112 → 91,008), the room 3,456 once. The pixel-identity bar's
  CPU half (triangle-set differential) + CI half (the NEW A/B byte-equality
  lavapipe gate in `render_encounter`) landed; the rig half stays §1 row 16.
  The room's look is the facet-shaded concrete stand-in until the
  lit-material integration — DECIDED 2026-11-30 (the owner's evening
  ratification pass): the room's lit material composes on the ADMITTED
  LIT-TEXTURED LitVertex pipeline (RegionStatics stays the unlit/static
  specialist — no second lighting contract; the lit pipeline is the
  teeth-proven route with shadow/skinning composition and is where M5's
  imported glTF meshes ride anyway, so the room integrated through it
  survives asset import unchanged). Provenance:
  OWNER-DIRECTIVE-2026-11-30-evening.md (the campaign logs).
  WHAT (the original entry): an unlit vertex-colored material kind in the
  R4/G4 scene contract (admission
  admits lit textured Blinn-Phong `LitVertex` meshes only; the encounter's statics are
  per-vertex-colored `SceneVertex` through the unlit region pipeline) AND/OR a retained
  region-static range (today `render_layers` copies `world` into a per-frame mapped
  buffer every frame). WHY: the E8 resident route's measured prize — the statics still
  ride the per-frame submitted batch; the CPU-computed resident column shows the
  expected saving (13,104 bytes/frame at the authored scale — the statics drop out of
  the per-frame batch entirely). THE BAR: pixel-identity
  vs the byte-identical batch path (E8's fixed-camera compare, §1 row 16), capture/digest
  pins preserved, admission consumed never bypassed. POINTERS: register E8 + R4;
  `reports/review-e8-b2dd08d.md` (the flagged route + the resident-comparison table);
  `reports/s31-870738e.md` (the landing report, campaign logs).
- **3.2 G5 `staging.rs` pooled per-level mip copies.** WHAT: a per-level
  `StagingRecord::TextureCopy` extension (mip level + per-level offsets) so mip chains
  ride the pooled batched upload; today the chain form uses the retained per-object
  shape (own submit + inline wait — the census records the wait) and nothing reaches it
  (the grandfathered plan is single-level). THE BAR: byte-identical device contents vs
  the retained shape; census counters only from measured actuals. POINTERS: register R2
  follow-ups; `reports/review-g5-b65c133.md` flags; the G4 texture-role integration is
  the natural landing point.
- **3.3 G5 `build.rs`/`post_draw.rs` `_SRGB` post generation.** WHAT: a second,
  no-encode post shader generation selected at pipeline build, so `*_SRGB` swapchain
  attachments can be supported (hardware encodes on write; the shader must stay
  linear). WHY: the surface ladder currently REFUSES sRGB-attachment-only surfaces
  fail-visibly rather than double-encode. THE BAR: the D-G5 contract item 3 (exactly
  one display transfer per pair); swatch/accounting witnesses; no double-encode.
  POINTERS: [DECISION-G5](DECISIONS.md#g5-color-and-sampling) contract item 3;
  `reports/review-g5-b65c133.md` flags.
- **3.4 G5 `scene.frag` direct-path encode.** WHAT: the postless diagnostic path's
  display transfer (shader-side encode, same as post) — defined in the ratified
  contract but not landed (its capture baselines are today's "plain" byte-equality
  surfaces). THE BAR: a deliberate, capture-re-baselined movement (the D-G5-3
  precedent: reference calculation + matched capture before any golden moves).
  POINTERS: [DECISION-G5](DECISIONS.md#g5-color-and-sampling) contract item 3 (direct
  rendering); the composed-path overlay draw is the same item's other flagged half.
- **3.5 Variable-stride palette adoption (G4/G6/G7).** WHAT: the renderer's skinned
  shader computes per-instance offsets at a fixed 11-matrix stride (`* 11u` in
  `skinning.wgsl`); adopting per-skeleton strides (shader stride, carve sizing,
  `SkinnedVertex` palette bound on the GPU path). The animation-side data is in place
  (`joint_count()`, `pose_block_stride()`, `pack_pose_block()`, `MAX_PALETTE_JOINTS`,
  the bounded-palette joint-index refusal). THE BAR: the compatibility shape stays
  byte-identical until the adoption lands as one coordinated change; GPU/CPU
  skinning oracles agree (§1 row 7); G4/G7 census interactions measured. POINTERS:
  register R4/R7/R8 owner-rig fields; `reports/review-g6-3cbddb5.md` (the documented
  palette boundary); `reports/review-g7-e85ddd4.md`.
- **3.6 G8 scene-swap family generalization + the pose tier's versioned descriptor
  sets.** WHAT: the D-G8-4 boundary — `attach_scene` replacement currently keeps a
  typed refusal while any scene-binding pass family is live; the dynamic-count rebuild
  (the CA-14 design record's migration plan step 1,
  [CA-14 scene contract](DECISIONS.md#ca-14-scene-contract), original at
  [4d0fd29](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/designs/CA-14-scene-contract.md)) removes blockers one
  family at a time. And D-G8-3's follow-up — versioned DESCRIPTOR SETS for the pose
  tier (new pools/sets per pose generation, the shadowed family's binding-5 sets
  included; the pure `VersionedBackings` model already carries the contract). THE BAR:
  rig ink gates pin the current set topology; retirement provable per-slot; the
  audit's "version backing buffers AND THEIR DESCRIPTOR SETS". POINTERS: register R10
  flags F-G8-1/F-G8-2; [DECISION-G8](DECISIONS.md#g8-resource-growth) D-G8-3/D-G8-4.
- **3.7 X2 CI archival wiring + the runbook `/2` vocabulary.** WHAT: the archival
  mechanism is available but unwired — a release pipeline can stamp
  `S7_BUILD_REVISION` / `S7_BUILD_TREE_STATUS` for archival artifacts; wiring it into a
  workflow is an owner/orchestrator call (CI files were outside X2's ownership). The
  hardware runbook's summary-field documentation (if ever written) should carry the
  `s6-soak-summary/2` vocabulary (git_dirty trichotomy + git_provenance disclosure).
  THE BAR: additive workflow steps only; the s6-evidence/2 package layouts untouched.
  POINTERS: register E5 follow-ups; `reports/review-x2-7d98fcb.md` §8.
- **3.8 S6 `STRATA=8` re-pinnability.** WHAT: the coarse grid's stratum count is
  re-pinnable as a one-const change (`GRID_OVERSIZED_CELL_STRATA`; the 16 m coarse
  cell = STRATA × the 2 m fine cell, power-of-two exact division). WHY: tuning
  the coarse/residual split against real roster distributions. THE BAR: the lane's
  matrix re-run (authored census FIRST — every shipped world under the base 128 gate,
  no authored result changes), differential results vs the linear path bit-compared,
  pins only from measured actuals. POINTERS: register SIM-08 flags;
  `reports/review-s6-f30c7ea.md`.
- **3.9 G4 F-5 receiver-material coherence doc.** WHAT: the receiver-material
  coherence documentation flag carried from the R4 landing (the material-resolution
  chain's documented contract). POINTERS: register R4 follow-ups;
  `reports/review-g4-9034cd9.md`. (F-1 verified clean, F-3 LANDED by G8, F-2's
  revision-gated half shipped with G7 — §1 row 8 is what remains of F-2.)
- **3.10 X3 remaining edge-as-state readers.** WHAT: the four demo files' readers still
  deriving state from transient edge conditions — **LANDED by this wave's bc2 lane**
  (merged `0684942`: 7 readers migrated to the `window_minimized` carry; 4 documented
  skips — the semantics X3 itself keeps edge-based, pinned by counted tests).
  POINTERS: register E2/E6 + BONUS-WAVE; `reports/review-x3-3223121.md`;
  `reports/bc2-b2f8661.md`.
- **3.11 P5 confirmation segments** completed on the candidate at `83ad782f`.
  See [the measured construction boundary](ENGINE-READINESS.md#persistence).
  History retention and recovery pricing remain independent.
- **3.12 The F-1 combat twin (the alloc-pin discriminator).** WHAT: bc6 landed F-1's
  static half (the movement tick's entire priced win — merged `8c19f01`); the combat
  twin (`CombatantGrid::candidates`) is blocked BY DESIGN: engine-slice
  `combat_adoption::fire_roster_fallback_arms` pins the combat grid arm's per-query
  alloc count > 0 as its fallback-arm discriminator, and the path has no production
  call site (the Q04 seam). IF a production combat-grid query path ever appears: apply
  the same RefCell scratch discipline AND re-pin the adoption test's discriminator to a
  non-alloc signal in the same change (a deliberate, documented pin movement — never a
  silent weakening). THE BAR: candidate sequences byte-identical + the re-pinned
  discriminator demand-equivalent. POINTERS: `reports/bc6-082b4e7.md` (the blocker
  analysis); register SIM-08 + BONUS-WAVE.

### 4. Recorded limitations the campaign accepted (context, not promises)

- **S6 known costs:** two pre-existing machine-speed flaky tests at base under load
  (`npc_perception` census, spine class-index — green in isolation; the diff touches
  neither), and combat rebuild +2.9 ms/revision at K=1,024 megastructure churn (bounded
  by the coarse cap; no authored roster has oversized hitboxes). Register SIM-08 flags.
- **P4 documented tightenings:** the generation-mismatch refusal is a deliberate
  documented tightening (an untested external-pointer window), and the thread-local
  classification instrument is parallel-test-isolated by design. Register PERSIST-03
  flags; `reports/review-p4-4fcb6eb.md`.
- **E9 out-of-file camera reads:** the playable/combat/encounter demos' own camera
  reads were left authoritative (out-of-file adoption surface; the mode-mismatch snap
  covers their toggles). Register E9 flags; `reports/review-s7-857e2f9.md`.
- **The open `lane-t19-animation` owner question:** the stale pre-handover RUNNING row
  in [AGENTS.md](https://github.com/Willpatpost/PostRust/blob/a4ed3fbf706e6159b6d555faa66875a865a1cf90/docs/engineering-excellence/AGENTS.md) (worktree t19, branch `ee/overnight-t19-animation` —
  integrate the preserved lane work or retire it under the clean-slate plan) — an open
  owner question the orchestrator never acted on without direction. Register
  coordination notes.

## Product direction

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/FUTURE-APP.md)

### The product

A **game-development engine editor** distributed as a standard desktop application:
download from the internet, run the installer, open the installed GUI. Not a shipped
game — the app IS the editor (the Unity Hub / Godot Project Manager class of product).

### The front door (the industry-standard hub)

Open to a start menu: **new game development · load saved development progress ·
settings · guides/how-tos · quit to desktop.** This is the exact convention of every
major engine (Godot's Project Manager, Unity's Hub, Unreal's project browser).

**Multiple games simultaneously:** many projects exist; **one project open per editor
instance** (the universal convention — no engine edits two projects in tabs in one
process). The hub lists all projects; opening a second project launches a second
instance. Build hub + one-project-per-instance first; multiple instances comes free.

### Projects map onto existing machinery

| Menu item | Existing engine concept |
|---|---|
| New game development | **A campaign root** — the persist layer's core concept (directory + journal + chain + founding identity) |
| Load saved development progress | `recover_at` — the most crash-tested path in the codebase |
| Multiple projects / instances | Campaign roots are identity-isolated; concurrent-writer safety is audited (head locks, typed stale refusals) |
| Project import/export (share a .zip) | The backup system (PERSIST-02) |
| Settings | A small prefs file — a different durability class than the journal; do NOT route prefs through engine-persist |
| Guides / how-tos | Rendered on the existing overlay/text stack |
| Quit | Clean close — and the journal makes even a crash quit safely |

The hub itself: a directory scan of campaign roots + a recent-projects list.

### Architecture (the staged discipline — the A06/E10 precedents)

1. **Grow the product layer IN PLACE first**: a module (`src/app/`) in the composition
   crate — menu state machine, prefs, save-slot browser, an `app` entry mode on the
   binary. Feature-gate workbench modes vs product mode (the E10 presentation-feature
   pattern).
2. **Extract a thin `engine-app` crate only when the boundary earns itself** (the
   A06/D-EE-10 rule): the trigger is the workbench and the product fighting over the
   crate — build times, feature sprawl, shard weight.
3. **Rename the composition crate at a quiet boundary** (never during in-flight lanes)
   to an honest name (`engine-game` class) once the product layer exists and the
   shapes are visible.
4. **engine-slice is NOT disposable** (recorded correction): it holds the save system
   (crossing), the NPC world (sim/region/npc), the playable content (encounter/player
   worlds), and the composition the app consumes. What does not ship is the workbench
   BINARY (CLI modes, benchmarks, census) and the tests — not the crate.

Dependency shape: `engine-app → engine-slice (default features) → {core, persist,
renderer, shell, animation}` — one direction, no new edges.

### Editor feature inventory (tiered)

**Historical product inventory (original D-EE-13), not current status.** Use [live lanes](#live-lanes) and [ENGINE-READINESS](ENGINE-READINESS.md) for implemented capabilities and open work.

**EXISTS / strong base:** windowed shell (SDL, E2-hardened); renderer with overlay +
glyph atlas + text metrics (the menu draws in-engine on this stack); shadows/post/sky;
skeletal animation core + admission (R8); positional audio (bounded, audit-hardened);
scene admission/replacement (R4 SceneDescription — the editor's data path);
WorldConfig/RegionConfig (the inspector's data-model seed); save/journal/backup
with extensive test and recovery evidence; determinism + replay.

**PARTIAL:** particles (rain exists; no editor); benchmarks/frame stats (no live HUD);
WGSL composition (shader hot-reload base).

**NEW — cheap (days–weeks):** project hub; prefs; save-slot browser; guides rendering;
command palette; themes/docking.

**NEW — the editor core (months):** scene hierarchy/outliner; viewport camera rigs;
**gizmos** (move/rotate/scale, snapping, grid — the classic first hard feature);
inspector panel; **undo/redo** (see wedge 2); multi-select/prefabs; asset browser +
thumbnails; play/pause/step in editor (wiring over the existing player/encounter
worlds); live inspection while playing; collision/AI debug overlays.

**NEW — large (quarters+):** asset import (glTF first); hot reload (assets + code);
timeline/animation editor; cinematics; terrain/vegetation; 2D sprite/tilemap stack;
visual scripting UI; plugin API; localization; input-rebinding UI; export presets.

**DEFERRED:** networking (replication/rollback — the determinism wedge makes this
easier than for competitors); console/mobile/web targets.

### The wedges (product hypotheses to validate, not verified market claims)

1. **Time-travel debugging + deterministic bug reports** — scrub the game backward;
   a user submits save+journal and the dev replays the exact bug bit-identically.
   This is a differentiating goal, not a verified market-uniqueness claim.
2. **Crash-oriented recoverability + project-level undo** — preserve acknowledged
   work within the documented process-crash and OS-sync durability tiers; this is
   not an absolute guarantee against every corruption or power-loss class. Undo
   uses the engine's operation history.
3. **Bounded footprint goals** — measure artifact size, cold start, and dependency
   closure on the exact candidate. The historical ~15 MB class is not a current
   guarantee or a substitute for measurement.

### Build order

Hub → viewport + gizmos → inspector + undo → play mode → asset import. Each stage
enables testing the next. **The content gap is the largest non-engineering item** (the
audit was explicitly pre-asset-production); asset authoring runs alongside editor
construction, not after it.

### Packaging / installer

Windows: Inno Setup or cargo-wix (the code-signing cert is the real-world friction —
unsigned triggers SmartScreen). Linux: AppImage. macOS: a portable-directory recipe
exists with a bundled Vulkan stack; installer signing and distribution remain
owner-gated. CI builds all three platforms, but installer artifact publication and
signing are separate owner release work, not an assumed single step. Any installer
ships the engine-app binary + assets only, never the workbench.

## December campaign and workloads

The original finding IDs are retained for cross-reference. Jump to the
[cleanup program](#3-consolidated-cleanup-program), [workload portfolio](#4-workload-portfolio-the-w-union)
or [owner decisions](#6-owner-decision-register-merged-rulings-fold-in-as-event-time-row-annotations).

[Original record](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/dec2consolidated.md)

### 2. Consolidated findings register

Every finding from all three sources, deduplicated where independently corroborated.
Source IDs: `AUD-*` = [`dec2audit.md`](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/dec2audit.md) §5;
`GLM §n` = [`GLMDec2Audit.md`](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/GLMDec2Audit.md);
`09`/`08` = the
Ergo verification/cleanup subagents (`ergo-archive/reports/`).

#### 2.1 P1 — verification and safety controls

**F-01 — the count-gate selftest's heavy-sum negative control is vacuous.** (BOTH —
found independently by the GLM audit as its P1 and by Ergo 08 as CI-01; the highest-
confidence cleanup item.) `scripts/ci-count-gate-selftest.sh:511-513` correctly checks
the declared heavy aggregate 1,008; the negative control at `:549-565` doctors one group
pin and tests only `dsum == 931` — a literal two re-pins stale (931 → 947 → 1,008). A
normally-doctored sum is 1,009, so the `else` branch reports success; a **no-op
doctoring** that leaves 1,008 also reports success. GLM addition: the doctoring sed
relies on hardcoded indentation, so a failed match silently no-ops. The positive pin is
not wrong; the selftest's proof of rejection is. Fix (both audits converge): derive the
original sum and the accepted predicate from the live values, assert the mutation
changes the sum by exactly one and that the same predicate rejects it, add a
no-op-doctoring fixture that must fail, prefer variables over hardcoded diagnostics,
keep the partition negative control (a distinct property) and the docs gate separate.
Exit evidence: `bash scripts/ci-count-gate-selftest.sh` passes and both mutation and
no-op fixtures bite. [V]

**F-02 — the selftest's maintenance diagnostics are stale.** (ERGO — 08 CI-02.)
Darwin diagnostics at `:352-361` mention old pins 887/860 while checking 919/868;
Windows message 860 vs check 868; aggregate commentary at `:261-274` mixes the
historical 1,937 with the current 2,033/2/48 variables. Fix: interpolate from the same
variables the checks use. Same landing as F-01. [V]

**F-03 — the renderer's SAFETY-comment lint is not enabled.** (BOTH — GLM §13.6,
AUD-SAFE-01; 09 supplied the mechanism.) The workspace enables
`clippy::undocumented_unsafe_blocks` (root `Cargo.toml:44-45`), but
`crates/engine-renderer/Cargo.toml` has no `[lints]` table, so the lint is never
inherited — and `-D warnings` cannot enable an allow-by-default lint that was never
enabled for that crate. The crate holding ~401 unsafe blocks (all in the `vulkan`
subtree; containment itself is real and source-visible) therefore has SAFETY-comment
parity maintained by convention only (≈393 comments; several files below parity — not
proven defects, but unproven coverage). Fix: enable that specific lint crate-locally,
inspect actual diagnostics before remediation, do not blindly inherit every workspace
lint. [V]

#### 2.2 P1 — documentation and contract truth

**F-04 — `engine-persist` understates its actual boundary.** (ERGO — AUD-DOC-01; also
found by the main chat's own 04:09 report.) `crates/engine-persist/src/lib.rs:27-31`
denies housing the commit pipeline, encounter journals, compaction/retention; the same
file exports them (`:63-109`, re-exports from `:132`). Fix: rewrite the header around
the current boundary with explicit non-goals; preserve the historical provenance link. [V]

**F-05 — `consequence-batch/1` prose describes a `/2` implementation.** (ERGO — found
twice: main chat 04:09 report, 09 §2; consolidated as AUD-DOC-02. See the §0
erratum of [`dec2consolidated.md`](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/dec2consolidated.md)
— removed at the 2026-12-11 consolidation, readable at `4d0fd29` (the
[document-history](README.md#document-history) row maps it): the GLM audit did not find this and its §8 repeated the stale
name.)
`pipeline.rs:204` defines `CONSEQUENCE_BATCH_DOMAIN` as
`sektor7/engine-persist/consequence-batch/2` (schema value 2); stale `/1` prose at
`:17`, `:30`, `:1613`, `:2614`, `:2885`. `crossing.rs:3321` already names `/2`
correctly. Fix: correct the prose to `/2`, retain genuinely historical `/1` migration
explanation; never change the constant in a comment landing. [V]

**F-06 — CLI front-door documentation is stale.** (ERGO — AUD-DOC-03; also in the main
chat's 04:09 report.) `engine-slice/src/lib.rs:3-7` still calls the stdin prompt the
no-mode fallback; the parser (`main.rs:534-570`) selects the hub for zero arguments in
presentation+SQLite builds and makes `--stdin` explicit; `README.md:114-120` omits the
contract. Fix: state all three branches (hub / typed headless refusal / explicit
`--stdin`) in source and root README together. [V]

**F-07 — footstep-attack doc says 4 ms; the constant implements ~10 ms.** (BOTH — GLM
defect 1, AUD-DOC-04 row 1, 09-verified.) `engine-core/src/audio_synth.rs:94` vs the
divisor 100 at `:74-78` (≈10 ms at 48 kHz; the constant's own comment records the
rig-walk corrective 250→100 the fn doc never caught). Doc-only fix. [V]

**F-08 — public non-finite audio inputs can produce NaN against "never a NaN"
contracts.** (BOTH — GLM defect 2, AUD-AUD-01; 09 sharpened it to a real contained
behavior/documentation mismatch with the propagation paths.) `pan_gains(NaN)`
propagates through `clamp`, the float→index conversion (NaN as usize = 0), both
interpolation guards (compare false on NaN), and the lerp (`audio_mix.rs:140-157`);
`attenuation` with NaN distance reaches a NaN result (`:172-184`);
`pan_from_listener` can form `inf − inf` / `inf/inf` (`:201-222`). Contained:
presentation-only, never fingerprinted; `to_i16` saturates NaN to 0 at the device
boundary — but the mix can transiently poison. Severity: P1 contract truth, P2
behavioral remedy. Fix: an explicit deterministic non-finite policy per public function
plus direct NaN/±inf and listener-path tests, or a tested caller-side finiteness
boundary — decision CD-03. [V]

**F-09 — the SceneLedger "wiring boundary" paragraph predates the landed retirement
gate.** (BOTH — GLM defect 3, AUD-DOC-04 row 2, 09.) `scene_description.rs:2260-2270`
describes retirement as awaiting a follow-up; it landed (`renderer.rs:1131-1226`,
`:1321-1406`; `resource_growth.rs:49-52` says so). 09's boundary note: scene
**replacement** is still refused while resource families bind the live scene — the
corrected prose should state both the landed lifetime protocol and the remaining
family-specific replacement refusals. [V]

**F-10 — dangling `corner_content.rs` pointers.** (BOTH — GLM defect 4, AUD-DOC-04
row 3, 09.) `proc_texture.rs:116-119` (GLM anchor `:118`), `scene_description.rs:11-22`,
and `engine-slice/src/corner_scene.rs:11` present the deleted migration shim as a
current path. GLM refinement: the `scene_description.rs:22` mention is past-tense
historical narration and defensible. Fix: point each statement at its surviving module;
preserve the migration history. [V]

**F-11 — scratch-key entropy overclaim.** (BOTH — GLM defect 5, AUD-DOC-04 row 4, 09.)
`ancestry_accounting.rs:809-829` claims "two independent OS-seeded hasher states";
current std derives both `RandomState` finishes from one thread-local OS-seeded key
plus per-state counter variation. Contained: a transport MAC over spill/merge scratch
bytes; never a classification input, never serialized. Fix: correct the doc (a
transport guard, not cryptographic); any strengthening is CD-12 under the zero-dep
pillar. [V]

**F-12 — glyph-atlas scaffold language describes live machinery as future work.**
(ERGO — AUD-DOC-04 row 5.) `glyph_atlas.rs:14-23`, `:124-134`. Fix: replace
scaffold/future-tense language with the current CPU-atlas/Vulkan-ownership and
equivalence invariants. [V]

**F-13 — post-extraction animation prose still describes the deleted compatibility
shim.** (ERGO — AUD-DOC-04 row 6, 08 SC-01.) `engine-animation/src/lib.rs:6-12`,
`:378-387`; `engine-renderer/src/animation.rs:271-275`; `engine-renderer/Cargo.toml:21-25`.
Truth: `engine-animation` is canonical; the renderer owns GPU packing and internal
aliases; selected stable paths are root re-exports. [V]
**dec2-s2repairs event-time annotation (2026-12-04, this PR):** the
`engine-renderer/Cargo.toml` dependency comment is repaired to the E-S3 truth —
`engine-animation` canonical, the renderer's `animation` module the GPU packing
layer with crate-internal aliases, the stable public paths the
`engine_renderer::` root re-exports. The other F-13 sites were already healed on
the settled head `39a22c2` (sweep2 W8, file:line: `engine-animation/src/lib.rs:1-20`;
`engine-renderer/src/animation.rs:1-11`, `:271-277`).

**F-14 — the editor roadmap keeps a closed safety gate and a drifted anchor; the
backup/restore status needs three-state wording.** (ERGO — AUD-DOC-05 + AUD-SAFE-02;
09.) `docs/EDITOR-ROADMAP.md` (“M1 — Project hub and project contract”, line 91 at the audited baseline) keeps the valuable-data gate open on the
missing-source/journal-lock alias, but `backup.rs:857-874` validates the read-only
source before the lock and `pp_b1_backup.rs:423-480` carries the regression
(WORKLOG-SOL 17/17); the restore link targets `backup.rs#L1355` while `restore_backup`
is at `:1407` (bound-root authorization `:1420-1434`). Fix: "source/test-closed; exact-
HEAD execution and the owner's valuable-data decision still required" — not "unfixed",
not "unconditionally safe"; power-loss durability remains a separate evidence class. [V]

**F-15 — additional confirmed stale integration prose.** (ERGO — AUD-DOC-06.)
`composite_final.rs:10-13` (claims no fixture activation; calls it repeatedly);
`populated_meshes.rs:202-210` (nonexistent compatibility export);
`encounter_demo.rs:5-41` (implemented mechanisms as future integration);
`app/scene/assets.rs:153-158` (import flow as future consumer);
`combat_demo.rs:1980-1998` (blurs single-adversary vs wave-capable paths). [V]

**F-16 — the control plane contradicts landed history.** (ERGO — AUD-DOC-07 +
AUD-CTRL-01.) `engineering-excellence/README.md:36-44` still shows the campaign "at the
na15 landing" while `3f76940` (PR #112) and `0bb0780` (PR #121) merged;
`engineering-excellence/AGENTS.md:74` says E-S3/E-S4 are future work while `fcecedd`/
`915e09c` landed them; the README's M5 pin snapshot (`:47-83`) predates later landings;
the session registry retains historical `RUNNING` rows and a deleted checkout name; the
census at `:120-121` is explicitly pre-campaign (`1d4ecc9`). Fix: one dated
current-status snapshot; historical rows marked event-time with closure annotations;
A06 corrected by erratum with the two landing SHAs; pin reconciliation only from
measured actuals. [V]

**F-17 — deep links can pass the docs gate while pointing at the wrong symbol.**
(ERGO — AUD-DOC-08 + Appendix B.) `ci-docs-gate.sh` proves link existence and
line-anchor bounds, not semantic identity. Confirmed repair set:
[`dec2audit.md`](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/dec2audit.md)
Appendix B (nine drifted targets in
[`ENGINE-REVIEW-2026-11-29.md`](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/ENGINE-REVIEW-2026-11-29.md) and one in
`EDITOR-ROADMAP.md`, with the verified-correct anchors listed). Fix: symbol name beside
each repaired link; commit-pinned permalinks preserved for provenance. [V]

#### 2.3 P2 — dead, superseded, and suppressed surface

**F-18 — `authenticate_audit_tx_unused`** (ERGO — AUD-DEAD-01): a ~107-line private
`#[allow(dead_code)]` duplicate of security-sensitive authentication logic
(`engine-persist/src/sqlite/reclaim_exec.rs:659-765`); the active path is the wrapper at
`:645-657`. The strongest deletion candidate: private, named unused, drift-prone.
Delete only it and its suppression, after reference confirmation. [V]
**C2 event-time annotation (`4572362`, PR #147):** deleted exactly; the forced
`dead_code` diagnostic is gone while the active wrapper and `authenticate_audit_on`
remain.

**F-19 — `ArchiveSeal.path` is written but never read** (ERGO — AUD-DEAD-02):
`migrate.rs:706-710` (rationale), `:746-753` (populate); only `head` participates in
the report. Remove the field or add a tested diagnostic consumer; do not touch seal
validation. [V]
**C2 event-time annotation (`4572362`, PR #147):** the private in-memory field was
confirmed unserialized and removed with its initializer/suppression; the seal's
`entry.path()` validation reads and bounded `MIGRATED` decoding remain.

**F-20 — suppression candidates** (ERGO — AUD-DEAD-03): `reclaim/discovery.rs:1294-1305`
`discover_keyed_set` under `cfg_attr(not(test), allow(dead_code))` (production uses
`_via`); `app/scene/assets.rs:158` blankets the now-consumed asset impl. Narrow across
all three feature configurations; compiler output, not textual search. [V]
**C2 event-time annotation (`4572362`, PR #147):** after F-18/F-19 removal,
`discover_keyed_set` is the sole remaining engine-persist default-row forced
diagnostic. It remains F-20/C3's live narrowing lane, not C2-deleted surface.

**F-21 — a design record is compiled as a private production module** (ERGO —
AUD-DEAD-04, 08): `engine-renderer/src/scene_contract_design.rs` (145 lines) is
included via `lib.rs:67` though it is a design record, and live comments navigate
through it. Relocate verbatim to the design/archive area with source-SHA provenance;
remove the module declaration; repair links (compiler check proves no executable
consumers). [V]
**C2 event-time annotation (`4572362`, PR #147):** relocation COMPLETE on that lane
to [CA-14 scene contract](DECISIONS.md#ca-14-scene-contract) (the original
`docs/engineering-excellence/designs/CA-14-scene-contract.md` at
[4d0fd29](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/designs/CA-14-scene-contract.md)) — the original
8,014 bytes are byte-identical, followed by a marked provenance section; the private
module declaration is removed and the renderer compiles. Historical old-path
mentions in this register are preserved as event-time citations, not live navigation.

**Retain list (explicit non-candidates — both audits):** wire/domain strings and legacy
compatibility readers; crash-test seams and composite activation barriers; test-common
and platform-gated allowances; loader-lifetime fields whose ownership matters when
unread (Vulkan `entry`, audio `stream`); reserved lifecycle/resource variants; frozen
audits, recovery notes, measured-count provenance, supersession records. [V]

#### 2.4 P2 — integration hotspots (merged census)

**Re-measured at `5c9d9d9` by this consolidation (2026-12-03; pwsh line enumeration of
the clean working tree — physical and nonblank per file, nonblank = at least one
non-whitespace character).** This is the census of record and resolves the variance
between the source censuses: the delivered doc's §5.5 numbers are physical **except
`vulkan/frame.rs`** (its 4,557 is the nonblank count); the GLM audit mixed conventions
(`crossing.rs` 7,336 physical quoted beside `player.rs` 5,945 and `vulkan/frame.rs`
4,557 nonblank); the main chat's 04:09 report and subagent 08 used nonblank counts
(spine 16,015, crossing 7,176). Comparisons must still name their convention.

| File | Physical | Nonblank | Assessment (merged) |
|---|---:|---:|---|
| `engine-core/src/spine.rs` | 16,539 | 16,015 | Scheduler/admission/dependency core + ~90 batteries; split last, behind pure-move and byte-identity proof (BOTH) |
| `engine-slice/src/crossing.rs` | 7,336 | 7,176 | Six concerns in the production half (zero unwraps, lines 1–4677 [V GLM]); high-value boundary candidate (BOTH) |
| `engine-core/src/player.rs` | 6,221 | 5,945 | Five change reasons; **warning: the `cell_grid` grid constants must move with the grid family or the `cell_grid`→`player` import inverts** (GLM §4.3) |
| `engine-slice/src/app/hub.rs` | 4,880 | 4,693 | Editor decomposition candidate (ERGO names it first; GLM lists it second-tier) — CD-02 |
| `engine-persist/src/pipeline.rs` | 5,942 | 5,729 | High-consequence confirmation/retention; split only with differential + recovery evidence (ERGO) |
| `engine-persist/src/ancestry_accounting.rs` | 5,848 | 5,696 | Reclamation accounting; preserve its evidence vocabulary (ERGO) |
| `engine-slice/src/persist_demo.rs` | 4,085 | 3,964 | Separate product-independent lifecycle from demo presentation (ERGO) |
| `engine-slice/src/app/gltf.rs` | 3,790 | 3,676 | Natural seams: container / JSON+base64 / validation / mesh / mapping / fixtures (BOTH) |
| `engine-slice/src/encounter_demo.rs` | 2,880 | 2,760 | Clarify scope before splitting (ERGO) |
| `engine-slice/src/main.rs` | 2,690 | 2,609 | Keep one parse authority (ERGO) |
| `engine-renderer/src/vulkan/frame.rs` | 4,666 | 4,557 | Internally phased; split only if feature work touches it (GLM) |
| `engine-shell/src/audio.rs` | 2,448 | 2,338 | Two surfaces, independent consumers — consumer-justified split under the second-consumer rule (GLM) — CD-02/CD-13 |
| `engine-renderer/src/scene_description.rs` | 4,603 | 4,467 | S-01 union row: source-listed second-tier candidate; census alone assigns no C4 home and implies no split (GLM §15) |
| `engine-renderer/src/submission.rs` | 4,031 | 3,984 | S-01 union row: source-listed second-tier candidate; census alone assigns no C4 home and implies no split (GLM §15) |
| `engine-core/src/npc_memory.rs` | 3,240 | 2,993 | S-01 union row: C4 seam via GLM P0.5; the ONE retention order must stay in exactly one place |
| `engine-persist/src/journal.rs` | 5,759 | 5,477 | S-01 union row: census carried; no structural home assigned and no split implied |
| `engine-persist/src/recovery_classification.rs` | 8,072 | 7,847 | S-01 union row: census carried; no structural home assigned and no split implied |
| `engine-persist/src/ancestry_witness.rs` | 7,533 | 7,340 | S-01 union row: census carried; no structural home assigned and no split implied |
| `engine-persist/src/local/exclusion_tests.rs` | 9,251 | 9,161 | S-01 union row: census carried; no structural home assigned and no split implied |

**D2 hotspot delta (2026-12-05, the R2-D0 §8 D2 gate, recorded without
re-basing the event-time census above).** The hub split (#178) had already
re-shaped the original `app/hub.rs` row into `hub.rs` 1,522 / 1,454 +
`hub/battery.rs` 2,895 / 2,776 + `hub/run.rs` 508 / 499 (physical / nonblank at
`origin/main` `ee93a1b`). D2's service rewire measured **1,503 / 1,435**,
**2,923 / 2,804**, and **508 / 499** respectively at this tree: the composition
root's journal/campaign surface moved behind `ProjectService` (−19 physical /
−19 nonblank in `hub.rs`), the consumer battery followed (+28 / +28), and
`run.rs` stayed byte-identical — **net +9 physical / +9 nonblank across the
hub surface**. The old 4,880-line hotspot remains an event-time row, not a
live count.

**S-01 completeness correction (C5 packet, adjudicated C1).** The original 12
rows above were the AUD §5.5 list plus `vulkan/frame.rs` and `audio.rs` — not
the union of the three source censuses. The final seven rows are the
source-listed omissions, measured at the C0 tree and already recorded in
[`dec2baseline.md`](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/dec2baseline.md)
B.5; this register now carries the same complete 19-row union.
Only `npc_memory` gains a structural-home pointer (the existing GLM P0.5 seam);
the other rows are census carriage, not new split commitments.

Invariant warnings that travel with any split (GLM §13.1): the ONE retention order in
`npc_memory` must stay in exactly one place; each wire-invisible rebuild rule stays
single; the `cell_grid` constants above.

#### 2.5 P2/R — policy, evidence, and contained-risk register (GLM §13 unless noted)

| ID | Risk | Source / disposition |
|---|---|---|
| F-22 | No current-HEAD performance denominator; historical numbers name older trees (`263532f`, `df508da`), some raw artifacts absent, 5k/20k entity-scale rows withdrawn, lavapipe is correctness-not-speed | ALL3 (GLM, 07, 10; AUD-EVID-01) → §4 baseline program |
| F-23 | Two unratified policy behaviors already operating on destructive persistence paths: deletion-prefix resume (Option A/B/C pending) and prior-batch premise trust | GLM §13.2 → CD-11 |
| F-24 | `WIRE_MAXIMUM = u64::MAX` (`npc_world_save.rs:531-534`): documented-but-unenforced; composition boundaries must remember `restore_with_limits` | GLM §13.3 → CD-14 |
| F-25 | 2²⁰ traversal ceilings on walks/discovery/descents: fail-closed and typed; long-campaign watch item | GLM §13.4 → CD-15 |
| F-26 | Panic surfaces on public paths: four pipeline `expect`s (`pipeline.rs:2311, 2377, 2517, 2863` [V]); spine's deliberate loud panics (with `try_*` mirrors); animation pub-path asserts (by design, unreachable in-tree) | GLM §13.5 |
| F-27 | Two libm sin/cos sites without the player's documented carve-out (`collision.rs:126-127`, `adversary.rs:872-879`): construction-time, reset-reconstructs; a 1-ulp cross-platform difference would move fingerprints | GLM §13.7 → wording fix in C3 |
| F-28 | Hand-synced `CUES` table held shut by one test (SHELL-09); dual audio surface in one file | GLM §13.9 → CD-13, CD-02 |
| F-29 | R8 admission tier with zero in-tree consumers (staged for glTF skinning; the m5a importer is static-only) | GLM §13.10 → R4/skinning consumes it |
| F-30 | Cycle-check asymmetry: `probe_confirmed`/`pipeline::walk_chain` descents have no seen-set (termination emergent; destructive path protected by the cycle-checked survivor walk) | GLM §13.11 → cheap seen-set in C3 |
| F-31 | `WorkerFaultControl`/`ParkLatch` ship `#[doc(hidden)]` but un-gated in production binaries | GLM §13.13 → `test-support` feature in C3 |
| F-32 | Family-prefix triplication in persist (`composite_manifest.rs:66`, `session_anchor.rs:60`, `dark_reachability.rs:88`): pinned, fail-closed, drift test-caught only | GLM §13.14 |
| F-33 | Windows directory-sync no-op (ratified limitation; mitigated by `ProcessCrashOnly` tier honesty and the OC-P2 reclamation refusal) | GLM §13.15 |
| F-34 | Dark modules `pub` in production builds (documented inert; dangerous halves feature-gated) | GLM §13.16 |
| F-35 | Location-bound projects as a UX cliff (owner-ruled design consequence; recovery-path wording not surveyed end-to-end) + alpha prepared-not-released | BOTH (GLM §13.12, AUD-PROD-01) → CD-06 |
| F-36 | Record-vs-tree minor discrepancies (m2c "three passthroughs" vs four; shader 21/9 note vs 23/11/91; pipeline expects 3→4). Census variance resolved by the §2.4 re-measure: spine 16,015 and player.rs 5,945 were nonblank counts against physical 16,539/6,221; `vulkan/frame.rs` recorded as 4,557 in both source docs is the nonblank count — physical is 4,666 | GLM §15 + §2.4 re-measure → C5 reconciliation (PR #146); C1 integration: the seven S-01 rows are now carried above, GLM's variance records remain historical evidence, and C5's whole-tree snapshot at `90e5026` is 349 tracked Rust files / 413,654 physical lines (earlier 348 / 412,786 retained as event-time) |

#### 2.6 P3 — hygiene

- F-37: CI carries valuable executable gates mixed with very long historical
  measurement narratives; externalize prose to a dated archive only after proving the
  executable projection unchanged (comment envelopes workflow lines 1306–2235,
  3070–4194, 4202–4533 are **not deletion ranges**). (ERGO §5.7/C5.)
- F-38: product-facing `Sektor7` branding cleanable without touching any `sektor7/...`
  wire domain or the CLI negative regression. (ERGO §5.7.)
- F-39: do not spend early effort on cosmetic test-window titles, line-count reduction
  for its own sake, or historical file deletion. (ERGO §5.7; GLM plan §P0.5 discipline.)

---

### 3. Consolidated cleanup program

The phase skeleton is [§3's C0–C5](#3-consolidated-cleanup-program) (originally
[`dec2audit.md`](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/dec2audit.md)
§6, the more detailed of the two plans; the GLM plan's P0.1–P0.6 items slot
inside it). Program risk table of record: [§2.5](#25-p2r--policy-evidence-and-contained-risk-register-glm-13-unless-noted)
(originally `dec2audit.md` §10). Cleanup law (both plans, unchanged): one concern per landing; one writer per file
per lane; no test weakening — count movement is a stop condition; no wire/domain/
fingerprint/save-byte/journal/migration changes by cleanup; pure moves proved
(token/structural multiset evidence, stable re-exports); history preserved, never
erased; `cargo fmt --check` and `clippy -D warnings` as separate chained gates; every
landing records command + exit status + tree SHA + count/pin effects.

- **C0 — baseline.** Record base SHA/toolchain/features/OS; **repair F-01/F-02 first**
  (both audits independently made the selftest repair item #1 — the negative control
  must bite before it is cited as a witness); run and archive the standard gates;
  per-binary counts; fingerprint/save double-runs; file/line census with convention
  named; compiler-confirmed dead code (not textual search); register unrelated defects
  rather than drive-by fixing. Exit: a reproducible baseline manifest; mutation and
  no-op fixtures prove both controls bite.
- **C1 — current-truth documentation.** F-04 through F-17, in
  [§2.2's](#22-p1--documentation-and-contract-truth) order (originally
  `dec2audit.md` §6.3 at
  [a4ed3fb](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/dec2audit.md)):
  persist boundary and batch-domain prose first, then front door, roadmap,
  renderer prose, audio/asset headers, control plane, anchors). The GLM plan's P0.2
  adversarial doc-vs-code sweep of destructive paths continues after C1 as a standing
  lane type (each sweep lands a fix or an "explicitly checked and found sound" row).
- **C2 — confirmed dead surface.** F-18, F-19, F-21, plus compiler-confirmed items from
  C0. Never combined with behavior changes.
- **C3 — lint and suppression narrowing.** F-03 (renderer SAFETY lint: enable, capture
  diagnostics, then remediate); F-20; plus the GLM P0.6 small hardenings: seen-sets for
  F-30, `test-support` feature for F-31, libm carve-out wording for F-27, v1 near-mask
  gate ordering (mask check before the 1,000-element column walks — wasted-work-on-
  corrupt-input only).
- **C4 — structural splits by change reason, after ownership maps.** First split is
  **CD-02** (the one genuine ordering conflict: Ergo names `app/hub.rs` — editor
  decomposition value, `app.rs` stays the composition point; GLM names
  `engine-shell/src/audio.rs` — consumer-justified dual surface — then `crossing.rs`).
  Both plans agree: `crossing.rs` qualifies now; `spine.rs` last; splits otherwise ride
  along with feature work (GLM P0.5 discipline). Carry §2.4's invariant warnings.
  Candidate seams per file:
  [`dec2audit.md`](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/dec2audit.md)
  §6.6 (hub, crossing, gltf) and
  [`GLMForwardPlanDec2.md`](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/GLMForwardPlanDec2.md)
  P0.5 (audio cue/device; crossing seven-way; player five-way; npc_memory three-way).
- **C5 — control-plane and presentation hygiene.** F-16 reconciliation; F-36 register
  corrections; F-37 CI prose externalization; F-38 branding; pin/census reconciliation
  only from measured actuals.

Acceptance matrix per class:
[`dec2audit.md`](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/dec2audit.md)
§6.8. Per-class verification gate commands
(the G1–G6 sets with exact cargo invocations): `ergo-archive/reports/
06-inventory-cleanup-debt.md` §4 — restored by this register after the delivered doc
compressed them. No cleanup landing may claim a performance improvement because code
became smaller.

---

### 4. Workload portfolio (the W-union)

[`dec2audit.md`](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/dec2audit.md)
§8.5's W1–W12 is the canonical numbering (the delivered doc adopted
subagent 10's portfolio). Subagent 07 independently designed W1–W11 around existing
routes and GPU-tail closure; the two never saw each other. This section restores 07's
material as required modes/variants rather than renumbering — **ratify the folds as
CD-17** (RULED 2026-12-04, the night set: CONFIRMED as tabled — no new rows; the
table above is the settled portfolio shape).

| ID | Named workload (primary question) | 07-origin fold |
|---|---|---|
| W1 | `spine-small-typical` — idle/small/active/local-transition cost as unrelated population grows | 07-W1 population/activity folds here (typical mix) |
| W2 | `spine-10k-active` — 10,000 genuinely active NPCs, not admitted identities | 07-W2 entity-lod-scale and 07-W5 locomotion-batch fold here as variants |
| W3 | `overload-stall-recovery` — below/at/beyond budget through burst, stall, drain | 07-W3 = this; 07-W4 behavior-witness-activation folds as a variant |
| W4 | `spatial-scaling` — build/update/query scaling, small-set vs indexed crossover | — |
| W5 | `persistence-roundtrip-60hz` — save/load/publication latency under a 60 Hz workload | 07-W6 persistence-lifecycle = this |
| W6 | `populated-corner-frame` — physical-rig end-to-end frame latency, maximal composition | 07-W11 maximal-composition folds here and into W12 |
| W7 | `render-scaling-residency` — scaling and lifetime costs across population/effects kinds | 07-W8 render-cpu-derived-path folds as the CPU-side sub-case |
| W8 | `allocation-census` — hot-path allocation/reallocation and structural churn | 07-W10 = this |
| W9 | `history-retention-boundedness` — bounded resident memory without deleting authority | — |
| W10 | `audio-callback-input` — real callback timing, locks, bursts, saturation | new harness required |
| W11 | `editor-cold-interactive` — cold start, first usable frame, input-to-present | new harness required |
| W12 | `integrated-soak-determinism` — composed optimizations over time/recovery/backpressure | shares 07-W11 |

**Cross-cutting modes restored from 07 (required on the runs they apply to):**

- **Instrumentation A/B** (07-W7): every W1–W5 run reports disabled/enabled pairs with
  fingerprint equality — the cost of measurement itself is a workload.
- **Paired real-GPU protocol** (07-W9): W6/W7 rig sessions run paired A/B on the
  physical GPU; CI/lavapipe stays correctness-only.
- **Active-work proof** (both): W2 must prove actual active chains/executions, not
  admitted identities; W3 must distinguish sustainable progress from a bounded backlog
  that merely delays failure; W5's local and SQLite providers reported separately.

**Missing harnesses (subagent 10; the delivered doc's §8.2):** a unified baseline
manifest/runner, cold editor startup, editor input-to-present latency, a standalone
audio callback timing benchmark. **Manifest discipline** (what every run records) and the universal acceptance gates:
[`dec2audit.md`](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/dec2audit.md)
§8.4 and `ergo-archive/reports/10-design-baseline-program.md` §3; the
trial-count protocol (10 independent measured CPU processes per workload, 5 independent
GPU runs, every run retained): `ergo-archive/reports/07-define-optimization-strategy.md`
§6. **07's proposed budgets** (correctness gate, 60 Hz frame budget, 5% screening
threshold, simulation/backlog, allocation/residency, persistence, audio budgets) were
dropped by the delivered doc's `[P]` markers — **ratify or reject as CD-18** at
`ergo-archive/reports/07-define-optimization-strategy.md` §7 (**RULED 2026-12-04,
the night set: RATIFIED as acceptance gates** — §6 CD-18 carries the full ruled
content; the budgets bind every R5 optimization landing).

**Claim law (both plans, identical):** a result is inconclusive within noise, under
differing actual work, on an unavailable platform route, or with raw evidence missing.
No historical number is a denominator; reuse methodology, not the number. Optimization
order: baseline/oracle layer → measurement corrections → redundant-work elimination →
algorithmic/index improvements → renderer/resource topology → startup/editor tuning →
tail qualification — one mechanism at a time behind a differential oracle, every
landing bit-compared against the slower path.

---

### 5. Consolidated roadmap (R0–R6 spine; GLM phases slotted)

- **R0 — ratify.** This register's §6 is the instrument; the boundaries in
  [`dec2audit.md`](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/dec2audit.md)
  §1 (no wire changes without ratified migration, no test weakening, no
  optimization without a current-HEAD denominator, no bundled landings) are inherited.
- **R1 — bounded cleanup + baseline.** §3's C0–C5 in small landings, in parallel with
  the §4 manifest and current-HEAD CPU baselines. No production optimization in this
  stage; unavailable routes marked, never fabricated.
- **R2 — editor data-model correction (D0–D3).** The authored-document contract
  ([`dec2audit.md`](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/dec2audit.md)
  §7.1–7.4): D0 contract-first (owner-ratified schema, identity,
  ordering, migration, bounded decode); D1 versioned deterministic `SceneDocument`
  with old-`postrust/editor-scene/1` decode and golden migrations; D2 one project/
  application service boundary; D3 multi-object/selection/asset-instance features onto
  it. *Reconciliation note:* the GLM plan ordered cleanup → triad directly; the
  consolidated order places R2 before the triad because 1b's glTF skinning authors
  into the document. 1a scripting step 1 may start in parallel (no file overlap).
- **R3 — close the M5 distribution gate.** Clean-Windows walkthrough on the exact
  release tree; headless replay/sample checks; both semaphore-replacement branches on
  the physical GPU; first-run sample authoring only after the gate (CD-06).
- **R4 — gameplay foundation ("can make a real game" triad), driven by one real
  interaction.** 1a Rust-native behavior seam (scripting ladder step 1; replay fixture
  is the first consumer, the sample project the second; scripted logic inside the
  determinism perimeter); 1b glTF skinning subset consuming the R8 admission tier
  (closes its second-consumer requirement and F-29); 1c deterministic physics v0
  seeded from `collision.rs` + the character controller (fixed-order, integer-first,
  sqrt-only with rationale); deterministic debugging fixtures. Scripting hosts and new
  dependencies stay owner-gated (CD-09/CD-10).
- **R5 — measured optimization.** Selection from W1–W12 only; renderer arc A (the
  four-step material-count migration recorded in `scene_contract_design.rs` at the
  audited tree — C2 event-time `4572362`/PR #147 relocated the CA-14 record to
  [CA-14 scene contract](DECISIONS.md#ca-14-scene-contract) (original at
  [4d0fd29](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/designs/CA-14-scene-contract.md))
  — then bindless,
  multithreaded recording, GPU-driven culling) with W6/W7 evidence first.
- **R6 — breadth and differentiators.** Asset pipeline (BCn first — the rig is
  NVIDIA), UI toolkit, renderer arc B, 2D pass family, editor hardening; then the
  determinism cash-ins (lockstep/rollback networking, time-travel debugging UX,
  server-side replay verification) and platform breadth, each owner-gated. Pulled by
  demonstrated project requirements, not incumbent checklists.

Exit criteria per stage:
[`dec2audit.md`](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/dec2audit.md)
§9.2–9.7 and Appendix D (definition of done).

---

### 6. Owner decision register (merged; rulings fold in as event-time row annotations)

Their = [`dec2audit.md`](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/dec2audit.md)
§12 (1–7); GLM = [`GLMForwardPlanDec2.md`](https://github.com/Willpatpost/PostRust/blob/a4ed3fb/docs/GLMForwardPlanDec2.md)
§11 (D-1..D-10);
NEW = created by this consolidation. Ruled outcomes fold onto their rows as
event-time **RULED** annotations quoting [RULINGS.md](RULINGS.md) (the
pre-consolidation `dec2rulings.md`, readable at
[79d5b04](https://github.com/Willpatpost/PostRust/blob/79d5b04/docs/dec2rulings.md)),
the lead-maintained owner ruling log (the 2026-12-04 morning set + its contact-session supplement + the
CD-11 §4.2/§4.3 delta resolutions + the out-of-channel forensic record + the
night set, relay-delivered 22:05:22Z and folded at the queue flush); unruled
rows keep their tabled recommendations at their natural gates.

| # | Decision | Recommendation | Source |
|---|---|---|---|
| CD-01 | Cleanup authorization: C0–C5 as behavior-preserving, separately reviewed landings | Approve | Their 1 + GLM P0 |
| CD-02 | **First structural split** — the one ordering conflict: `app/hub.rs` (editor decomposition; `app.rs` stays composition point) vs `engine-shell/src/audio.rs` (consumer-justified dual surface) then `crossing.rs` | Either is evidence-supported; audio.rs is the smaller/risk-lighter first landing, hub.rs the higher-product-value one; `crossing.rs` qualifies now under both; `spine.rs` last | Their 2 vs GLM P0.5 (NEW framing) |
| CD-03 | Audio non-finite policy (F-08): deterministic guarded fallback + counted refusal on the three entry points, or tested caller-side finiteness boundary | The hardening (matches the crate's fail-visible pattern). **RULED 2026-12-04 — the hardening:** deterministic guarded fallback + counted refusal at the three entry points (`pan_from_listener`'s `inf/inf`, `attenuation`'s NaN distance, the mixer guards), the crate's fail-visible pattern; **LANDED as #166** (merge `bddc23ee`) | Their 3 = GLM D-7 + dec2rulings 2026-12-04 |
| CD-04 | Scene-document migration: authorize the D0 design + compatibility/migration contract before implementation | Approve D0 as specified. **RULED 2026-12-04 — RATIFIED AS LANDED:** D0 (PR #150, [R2 scene document](DECISIONS.md#r2-scene-document); original at [4d0fd29](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/designs/R2-D0-scene-document-contract.md)) with OD-1..OD-10 as recommended; D1 authorized — and LANDED 2026-12-04 as #168 → main `d9ce2be` (the versioned deterministic `SceneDocument`, its 36-witness battery, the g1 684/heavy_sum 1045 re-pins); D2/D3 at their natural staircase gates, **the staircase CONFIRMED 2026-12-04 (the night set):** D2 dispatches now that #168 has landed, sequenced AFTER the hub split (one writer per file on `app/hub.rs`; D2 builds on the decomposed shape), D3 follows D2 at its gate (D2 landed as #184, merge `7e873b39`; the D3 parent/hierarchy step landed as #248, merge `9a2e820d`); the ruling stands on its own today — the overnight row's content stands through this ratification alone (corrected 2026-12-04: never "doubly" ratified; its 02:23:52Z provenance was fabricated — no owner ruling existed there, the record-truth finding) | Their 4 + dec2rulings 2026-12-04 (+ the night set) |
| CD-05 | Performance evidence cadence: current-HEAD baseline capture + owner-rig W6/W7/W11 sessions before any optimization claim | Approve; schedule the first rig session after C0. **RULED 2026-12-04 (the morning supplement) — GO, EXECUTED same day:** the CD-05 owner-rig session ran W6 (the populated maximal corner, 11/11 serial legs green) + W7 + the K-slope release curve, every leg green — record [RIG-SESSION-2026-12-04-CD05.md](https://github.com/Willpatpost/PostRust/blob/4d0fd299029c55745345a6d52e1cba863f8639bb/docs/engineering-excellence/RIG-SESSION-2026-12-04-CD05.md) (PR #172; completed measurements indexed at [device follow-ups](#device-follow-ups); raw artifacts in the ergo archive, 57 files); with the `d81f120` pod session these form the standing denominator set CD-18 names; W11's maximal free-look run stays owner-gated (offered) | Their 5 + GLM 1e + dec2rulings 2026-12-04 |
| CD-06 | Alpha sequence: keep distribution closed until the M5 gates pass; choose first-run sample authoring vs fixed-path tooling post-alpha | Keep closed; first-run authoring at the installed path. **RULED 2026-12-04 (the morning set's contact-session supplement): stays closed until the M5 gates pass — no action**; the post-alpha first-run authoring choice stays at its gate | Their 6 + GLM Phase 2 + dec2rulings 2026-12-04 |
| CD-07 | Control-plane adoption: make this register the maintained entry document (docs-gate/CI coverage) with the three sources as provenance, or keep everything as dated snapshots | Adopt on ratification; then the control-plane pointer + DECISIONS rows land as the first housekeeping commit. **RULED 2026-12-04 — ADOPT:** this register becomes the maintained control-plane entry doc; the `docs/README.md` pointer + these §6 folds are the adoption's first housekeeping step (this commit); the three source audits remain provenance, unchanged | Their 7 (generalized) + NEW + dec2rulings 2026-12-04 |
| CD-08 | Goal posture: "most optimized" pursued within the tie-break law (determinism/correctness outrank speed) — the law is the moat, not the brake | Keep the law | GLM D-1 |
| CD-09 | Scripting ladder timing: Rust-native step 1 now; Rhai/wasmi gate only on measured external need | As stated | GLM D-2 |
| CD-10 | Dependency additions under breadth pressure (fonts, physics sub-features, netcode transport): each against the elimination ladder | Hand-roll-first, case-by-case | GLM D-3 |
| CD-11 | The two unratified policies on destructive persistence paths (F-23): deletion-prefix resume Option A/B/C; prior-batch premise trust. **Evidence note (dec2-sweep1 at `90e5026`, behavior only):** the SQLite provider's pass 1 deletes inside ONE transaction (`sqlite/reclaim_exec.rs:496-498`), so a genuine interruption rolls back to all-present; a deletion-prefix-shaped absence on SQLite is therefore always external degradation, yet the provider accepts it under the same pending Option A/B/C tolerance (`:499-504`). The local provider's genuine-interruption rationale does not transfer to SQLite. This records the accepted current shape and does not ratify or recommend an option | Ratify before Phase R4 grows the write surface; the owner decision must account for the SQLite atomic-rollback nuance. **RULED 2026-12-04 — IN SHAPE, implementation guarded:** the SQLite provider refuses a deletion-prefix-shaped absence, typed as external degradation; the local provider's tolerance is evidence-gated — accepted only where the hash-chained journal proves the interruption at exactly that point; prior-batch premises are trusted only where the journal chain proves them; the implementing lane tables the source audit's verbatim Option A/B/C mapped to this shape BEFORE implementing; any divergence is stop-and-record, never silent reinterpretation | GLM D-4 + dec2-sweep1 §4 + dec2rulings 2026-12-04 |
| CD-12 | Scratch-key (F-11): corrected doc now, or strengthen the entropy source within the zero-dep pillar | Corrected doc; revisit only if scratch transport crosses a trust boundary | GLM D-5 |
| CD-13 | `CUES` table (F-28): keep pinned or generate during the audio.rs split (removing the hazard class) | Generate during the split — if CD-02 picks audio.rs first; otherwise a standalone landing | GLM D-6 (conditioned by CD-02) |
| CD-14 | `WIRE_MAXIMUM` (F-24): leave documented default + convention-enforced `restore_with_limits`, or make limits mandatory at the crossing | Leave open until the v2 anchor lands; then mandatory | GLM D-8 |
| CD-15 | 2²⁰ traversal ceilings (F-25): watch item or raise/configure with measured rationale | Watch item; revisit at first long-campaign symptom | GLM D-9 |
| CD-16 | Phase ordering: cleanup → data model → triad → breadth → differentiators → platforms; networking may pull forward one phase if a co-development partner appears | As ordered (R2 before the triad per §5's reconciliation note) | GLM D-10 + Their R0 |
| CD-17 | The W-union folds (§4): confirm 07's six workload questions enter as modes/variants of W1–W12 rather than separate rows | Confirm the folds as tabled. **RULED 2026-12-04 (the night set) — CONFIRMED as tabled:** 07's six workload questions enter as modes/variants of W1–W12; no new rows (§4's table is the settled portfolio shape) | NEW (Part 4 §4.3) + dec2rulings 2026-12-04 |
| CD-18 | 07's proposed budget numbers (§4 pointer): ratify as acceptance gates or reject | Ratify-or-reject after the first baseline session (they become gates only with measured denominators). **RULED 2026-12-04 (the night set) — RATIFIED as acceptance gates:** subagent 07's budgets (`docs/ergo-archive/reports/07-define-optimization-strategy.md` §7.2–7.8) bind every R5 optimization landing — the correctness gate on every performance landing (zero unexplained fingerprint/trace/canonical-save/packed-byte/approved-pixel differences, zero new validation errors, zero omitted vertices in W9, exact conservation, no test weakening); the 60 Hz interactive frame budget (CPU p99 ≤ 16.667 ms AND GPU p99 ≤ 16.667 ms on the named W9 route; complete GPU timestamps and presented cadence reported separately); 5% a screening threshold never proof, every optimization beating observed run-to-run noise with no guardrail metric regressing materially; the simulation/backlog budget (low demand = zero backlog growth; near-saturation = bounded/oscillating; overload reported as overload, never converted into a favorable throughput claim); the allocation/residency budget (zero-alloc contracts stay exactly zero; no unexplained post-warmup growth; peak AND end-state reported); the persistence budget (frontier capture O(1) in publication count; any sync op whose p99 approaches the frame reference flagged as frame-boundary risk); the audio budget (zero write rejections, zero dropped triggers on the maximal route; the absolute callback threshold only after the distribution is established); 144/240 Hz remain qualification tiers until separately ratified as product requirements. Denominator set: the `d81f120` pod session + the 2026-12-04 CD-05 rig session; no historical number is a denominator | NEW (Part 4 §4.4) + dec2rulings 2026-12-04 |

---
