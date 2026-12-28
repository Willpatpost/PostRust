# D2-S-07 — evidence retention, custody, and retrieval

**Status: DELIVERED 2026-12-28 as an owner-authorized documentation repair.** This guide defines the evidence manifest, custody and retention rules, and the procedure for a fresh reviewer. It does not recreate, replace, or certify historical raw evidence that is no longer present. Missing packages remain explicitly missing.

## 1. Scope and evidence classes

Apply this guide to raw logs, command sidecars, capture files, JSON results, review packages, device reports, fixture outputs, and the manifests that identify them. Every evidence package has one of these states:

- **PRESENT — verified:** the package exists and its manifest hash and identity were checked.
- **PUBLIC RECORD ONLY:** the source, pull request, commit, or hosted CI record is available, but the original raw package is not.
- **ABSENT — not recovered:** the original package was directly checked and is absent. No substitute is claimed.
- **NOT ASSESSED:** presence has not been checked; no inference is allowed.
- **REGENERATED — new evidence:** a new run created new evidence. It is not the historical package and must have a new identity and timestamp.

A green test, a document quoting a result, and a hosted CI success are different evidence classes. None may silently stand in for another.

## 2. Required package manifest

Every retained package includes a machine-readable `manifest.json` with:

1. `package_id`, `evidence_class`, `claim_id`, and `status` from §1.
2. Source `commit`, `tree`, branch, and dirty state; base and candidate identities where compared.
3. Exact command, working directory, features, profile, seed, workload, and numeric exit status.
4. OS, architecture, CPU/GPU and driver, Vulkan/validation layers, display and present mode, toolchain, and concurrent load.
5. Warmup, sample count, percentile method, actual work performed, and every skipped or unavailable leg.
6. Ordered file list with byte counts and SHA-256 for every artifact, plus the manifest's own SHA-256 stored beside it.
7. Producer/custodian, creation and retention timestamps, custody location, public URL or sealed location, and retrieval instructions.
8. Redaction review, license/provenance, related decision/ruling, and supersession links. Failed runs and superseded packages are retained, not erased.

A package without identity, command, exit, environment, and artifact hashes is **incomplete evidence**, not a verified package.

## 3. Current recovery manifest

The following original pod-local paths were directly checked on 2026-12-28 and are **ABSENT — not recovered**. Public links below are research starting points, not claims that the original raw packages survive or that their contents were re-verified.

| Evidence | Original reference | Public starting point | Required action |
|---|---|---|---|
| E65 pixel identity | `~/.local/state/opencode/wave-e6-evidence/e65-qualification/` | [PR #291](https://github.com/Willpatpost/PostRust/pull/291), [RULINGS](RULINGS.md), [DECISIONS](DECISIONS.md#e-6-completion--the-hand-rolled-wgsl-shader-compiler-naga-deleted-2026-12-18-the-arc-e60e65-merged-40c77918-the-98th-landing) | Request the owner/custodian package if independent raw capture review is required; verify its recorded outer and inner SHA-256 values on receipt. |
| E-5 final removal | `~/.local/state/opencode/wave-e5-evidence/` | [PR #266](https://github.com/Willpatpost/PostRust/pull/266), [FUTURE-SCRIPTING-AND-DEPS](FUTURE-SCRIPTING-AND-DEPS.md#the-e-5-completion-record-2026-12-14--the-arc-closed-at-57fc375) | Retrieve the DE-4 archive through the owner; do not treat the completion prose as the archive. |
| Desktop evidence `5a89be96` | `~/.local/state/opencode/desktop-evidence-5a89be96/` | [Commit](https://github.com/Willpatpost/PostRust/commit/5a89be96), [PR #331](https://github.com/Willpatpost/PostRust/pull/331), [CI 50556530407](https://github.com/Willpatpost/PostRust/actions/runs/50556530407) | Use hosted records for CI facts; request original adapter logs/captures for device-level review. |
| Desktop evidence `9a36ce5c` | `~/.local/state/opencode/desktop-evidence-9a36ce5c/` | [Commit](https://github.com/Willpatpost/PostRust/commit/9a36ce5c), [PR #341](https://github.com/Willpatpost/PostRust/pull/341) | Request the review ZIP and verify its recorded package hash on receipt. |
| Foundations WIP | `/home/coder/orchestration/foundations/` and `/tmp/opencode/foundations-*` | [WIP branch](https://github.com/Willpatpost/PostRust/tree/ee/foundations-wip), [hosted run 52022214082](https://github.com/Willpatpost/PostRust/actions/runs/52022214082), [PR #358](https://github.com/Willpatpost/PostRust/pull/358) | Use the frozen report for history; request lane evidence for independent raw-log review. |
| D2-F-24 probes | `~/.local/state/opencode/d2f24-evidence/` | [PR #287](https://github.com/Willpatpost/PostRust/pull/287), [D2-F-24 record](D2-F-24-RESTORE-LIMITS.md) | Recreate probes only as **new** evidence with new identities; request originals for historical comparison. |
| D2R / D2A kind-2 repair | `~/.local/state/opencode/d2r-evidence/`, `~/.local/state/opencode/d2a-evidence/` | [PR #336](https://github.com/Willpatpost/PostRust/pull/336), [D2R record](D2R-KIND2-STORAGE-REPAIR.md) | Request original gate logs and golden cross-checks; do not infer them from the specification. |
| Documentation reconciliation | `~/.local/state/opencode/docsrecon-evidence/` | [PR #298](https://github.com/Willpatpost/PostRust/pull/298), [DRIFT-CHECK proposal](DRIFT-CHECK-PROPOSAL.md) | Re-run the census/drift checks for current facts; request original measurement logs for historical facts. |
| Replay L5/L6 and C2 | `~/.local/state/opencode/replayl5-evidence/` | [PR #330](https://github.com/Willpatpost/PostRust/pull/330), [L5/L6 record](L5L6-REPLAY-PACKAGE-LIMITS.md), [C2 record](C2-REPLAY-TIMELINE.md) | Re-run named batteries for new evidence; request original cold/warm logs for historical comparisons. |
| FA-07 / FA-07X | `~/.local/state/opencode/fa07x-evidence/` | [DECISIONS FA-07X](DECISIONS.md#fa-07x-crossing-recovery-session-index-2026-12-14-pr-pending-base-45d01f24) | Request the instrumented open logs; do not infer current scaling from the old PR-pending label. |
| Persistence race | `~/.local/state/opencode/persist-race-evidence/` | [DECISIONS PERSIST-RACE](DECISIONS.md#persist-race--the-bound-journal-creation-serialization-2026-12-12) | Request deterministic RED/GREEN logs; recreate the interleaving only as new evidence. |
| Asset GC design | `~/.local/state/opencode/assetgc-evidence/` | [DECISIONS ASSET-GC](DECISIONS.md#asset-gc--the-non-destructive-asset-inventory-and-retention-policy-design-2026-12-15) | Request the deletion/domain censuses; no destructive collection is authorized by this guide. |
| NAV3 editor navigation | `~/.local/state/opencode/nav3-evidence/` | [DECISIONS NAV3](DECISIONS.md#nav3-phase-3--the-8-editor-navigation-rulings-2026-12-17-at-693fd5e7317dadbd-on-eenav-editor-navigation) | Request RED/GREEN camera witnesses; recreate only with new identities. |
| Authored-work E1 | `~/.local/state/opencode/e1-evidence/`, `~/.local/state/opencode/e1-teeth/` | [DECISIONS E1](DECISIONS.md#e1-authored-work-repair--the-baseline-reconciliation--the-history-durability-propagation--the-zoom-clamp-restoration-2026-12-18-lane-recorded-on-eeauthored-repair-off-main-21814363-the-owner-adopted-handoff-21814363s-first-lane-brief-first-protect-authored-work) | Request mutation-probe logs and exact base/candidate trees. |
| Cook hardening E2 | `~/.local/state/opencode/e2-evidence/` | [DECISIONS E2](DECISIONS.md#e2-cook-hardening--the-experimental-cook-formats-v2-hardening-2026-12-18-lane-recorded-on-eecook-hardening-off-main-40c77918-the-owner-adopted-handoff-21814363s-item-3-ruling-prcook01-stays-experimental-the-hardening-authorized-now) | Request RED controls, golden vectors, and residency logs; PRCOOK02 remains experimental. |
| Sampler validation E3 | `~/.local/state/opencode/e3-evidence/` | [DECISIONS E3](DECISIONS.md#e3-sampler-validation--b-as-the-direction-the-comparator-relabeled-the-pass-specific-expected-sampling-the-forced-nearest-negative-controls-the-cooked-reload-and-the-separately-measured-costs-2026-12-19-lane-recorded-on-eesampler-validation-the-owners-handoff-21814363-item-4-ruling) | Request per-family captures and cost rows; current ordinary attach is per-material, but original evidence is still absent. |
| Internal integration E4 | `~/.local/state/opencode/e4-evidence/` | [DECISIONS E4](DECISIONS.md#e4-internal-integration--the-migration-ladders-internal-step-manifest-from-disk--evict--reload--compare-rendered-through-sampler-policy-b-2026-12-19-lane-recorded-on-eeinternal-integration-off-main-1bd9fd6f-the-owner-adopted-handoff-21814363s-item-5-ruling--the-internal-integration-experiment-dispatched-now-only-project-saveload-compatibility-and-public-persistence-staying-gated) | Request evict/reload captures and residency measurements; outer compatibility remains gated. |
| Street planning E5 | `~/.local/state/opencode/e5-evidence/` | [STREET-PLANNING](STREET-PLANNING.md), [DECISIONS E5](DECISIONS.md#e5-street-planning--the-40-m-street-planning-package--the-generated-one-shop-street-module-fixture-2026-12-18-lane-recorded-on-eestreet-planning-off-main-40c77918-the-owner-adopted-handoff-21814363-item-6) | Request fixture logs and generated captures; scaled figures remain hypotheses. |
| Benchmark generator E7 | `~/.local/state/opencode/e7-evidence/` | [DECISIONS E7](DECISIONS.md#e7-benchmark-generator--the-portable-benchmark-input-generator--the-per-tick-aim-fingerprint-2026-12-18-lane-recorded-on-eebenchmark-generator-off-main-40c77918-the-owner-adopted-handoff-21814363-item-8--the-e7-lane) | Request aim-chain and native benchmark logs; software timings are not hardware evidence. |
| Input evidence E8 / DEAUTH | `~/.local/state/opencode/atan2-evidence/` | [CI 50556530407](https://github.com/Willpatpost/PostRust/actions/runs/50556530407), [DECISIONS E8](DECISIONS.md#e8-input-evidence--the-case-33-native-closure--the-216-byte-literal-document--the-marker-scoping--the-macos-exhaustive-ci-leg-spec-2026-12-18-lane-recorded-on-eeinput-evidence-off-main-40c77918-the-owner-adopted-handoff-21814363s-item-9) | Use hosted native legs for CI facts; request exhaustive local logs for independent analysis. |
| Vulkan trixie tooling | `/tmp/opencode/vulkan-trixie/` | [STREET-PLANNING §8.5](STREET-PLANNING.md#85-one-command-launch-the-deliverable) | Rebuild only from the documented Debian package recipe when needed; record new package hashes and do not claim the old stack is present. |

**No package above is marked PRESENT or REGENERATED by this review.** Public commits, pull requests, and hosted CI runs are useful independent records, but they do not prove the contents of an absent local package.

## 4. Custody and retention rules

1. **Immutable originals:** retain original logs and captures read-only. Corrections create new packages with `supersedes` links; they never rewrite history.
2. **Two failure domains:** keep the primary package and an independent backup in separate storage failure domains. Record both locations and custodians in the manifest.
3. **Integrity checks:** verify every artifact hash and the manifest hash on ingest, annually, and before every citation or retrieval. Record check time, result, and checker identity.
4. **Retention periods:** the owner sets periods by evidence class and legal/regulatory need. Do not invent a period in this guide. Legal holds override routine deletion.
5. **Deletion authority:** no automated or lane-level deletion. Destruction requires separate owner authorization, a retention review, and a deletion manifest; shared or uncertain packages are preserved.
6. **Privacy and secrets:** redact credentials, tokens, private configuration, personal data, and licensed content that may not be redistributed. Record redaction without exposing the removed values.
7. **Public versus sealed evidence:** use public packages when license and privacy permit. Otherwise use an access-controlled custodian and record the request procedure; do not publish sealed evidence merely to make a claim reproducible.
8. **Software tooling:** recording a compiler, driver, ICD, or validation stack requires its own package manifest and hashes. A rebuilt stack is new evidence, not the historical environment.

## 5. Fresh-reviewer retrieval procedure

1. **Identify the claim and its exact tree.** Write down the claim ID, source commit/tree, and whether the question is historical or current. Do not use an old measurement as a current denominator.
2. **Start with in-tree evidence.** Inspect the named test, fixture, command, and current source. Run the smallest relevant locked command and record its new identity and exit.
3. **Check public records.** Use the commit, pull request, and hosted CI links in §3 for public facts. Record exactly which legs ran and which were unavailable.
4. **Verify package identity before content.** For a retrieved package, validate `manifest.json`, every file hash, the manifest hash, source tree, command, environment, and custody chain. Quarantine mismatches.
5. **Classify the result.** Mark the package PRESENT, PUBLIC RECORD ONLY, ABSENT, NOT ASSESSED, or REGENERATED. Never silently upgrade a public record into raw evidence.
6. **Request missing originals.** Send the custodian the package ID, required legs, and intended review question. Do not pressure the reviewer to accept a substitute.
7. **Regenerate only when authorized and useful.** A new run receives a new package ID and timestamp. Compare it with the historical claim explicitly; never label it as the original run.
8. **Record limitations.** If originals remain unavailable, mark the affected claim **not independently re-verified**. Do not fail it or pass it by inference, and do not fabricate logs, hashes, measurements, or owner sign-off.

## 6. Closure and remaining work

D2-S-07 is satisfied procedurally by this manifest and retrieval policy. Historical recovery remains open for every package marked ABSENT above. The owner/custodian must decide which packages justify retrieval or regulated retention, then execute §4 and record the result in this manifest. New evidence produced after this guide must follow §2 and §5 from creation onward.

See [PROGRAM-REGISTER](PROGRAM-REGISTER.md#audit-inventory) for the finding inventory and [DEVELOPMENT-PLAN](DEVELOPMENT-PLAN.md#remaining-persistence-and-cross-cutting-decisions) for the surrounding owner-decision queue.
