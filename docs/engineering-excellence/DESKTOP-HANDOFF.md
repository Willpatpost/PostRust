# PostRust · Remote pod handoff · 19 December 2026

> **Historical handoff — not a current dispatch.** This December 19 package is preserved for its technical reproducers and evidence requirements. Many D1–D9 items subsequently merged or were superseded; use [PROGRAM-REGISTER](PROGRAM-REGISTER.md#historical-status--2026-12-28-main-5e58d811) and [RULINGS](RULINGS.md) for current authority. The D8 model-routing preparation is explicitly superseded below and authorizes no routing change.

Will adopted the D1–D9 desktop recommendations. Resume implementation under
[AGENTS.md](../../AGENTS.md), the [rulings](RULINGS.md), the standing
orchestration charter and existing review and merge authority. This replaces
the proposed reply that accompanied the earlier `5e287380` review.
The target is a generated street that can survive edits, selective unloading,
restart, restore and deterministic replay.

## Start here

1. Check your clock, provider notice and active writer first. See D8 below.
   Read the relay state and register current assignments. Reconcile current
   main, open PRs and unpushed work before assigning files.
2. Both desktop branches start at `5e287380a95051db2363d145271f967813e4124c`.
   Fetch `codex/desktop-street-and-samplers` for the worktree and
   `codex/per-material-candidate` for the **held** D1 change. The working
   branch includes code through `74397edd` plus this handoff. Verify the
   revisions and [device record](DECISIONS.md#night-market-device-checks).
   Review the working branch against live main, exercise Linux lavapipe,
   open the normal PR and follow the charter. Keep D1 separate.
3. If working from the ZIP, `PostRust/` is the tracked source snapshot.
   `desktop-evidence/` is supplemental and stays outside the checkout.
   Check its manifest. Use the bundled Git history against the common base
   if remote fetch is unavailable. Never overwrite local orchestration or
   a newer checkout. Use the diagnostic patch only in a disposable export
   of `5e287380`. Port its failures to current main as small permanent tests.
   The diagnostics include deliberate failures. See the enclosed review guide.
4. Start D2, D4, D6 and D3 independently where staffing permits. Give each
   file one writer. Serialize changes to shared CI, docs and counts. Keep
   one reviewer independent from each author. If a decision blocks one
   item, preserve its reproducer and continue another authorized item.
   Do not treat the next point of owner approval as a stop for the whole pod.

## Desktop work already done

- `6dbd8117` added a runnable five-shop Night Market, repaired GPU report
  fields and qualified the unused shader pair in a focused fixture. D7 is
  covered on current hardware. Leave production text on the atlas.
- `7c9cf945` added actual GPU draws and same-device frame equality in two
  fresh processes around clean restore. The valid raw-swatch path passes.
  Keep this integration test through D2 repairs.
- `74397edd` fixed a surface occluding the reflected camera. The new
  brightness test failed on that exact regression. Both cards now pass.
  The frozen #322 scene is still separate. Its 20 saved views per card
  matched the old captures, and all three result files parse on each card.
- `645cff7f6cb5f65d9343285687a511b3e18757d8` is the **other branch**.
  It stages ordinary per-material selection. The desktop ran 14 device
  tests per card, including both orders, four pass families, nine unchanged
  corner frames and cooked recovery. In a disposable composition with the
  example using ordinary attach, all eight views per GPU matched explicit B.
  No further sibling sampler fix is justified without a failing witness.

The physical results are specific to the measured trees. A software device
can check correctness. Leave physical performance and visual sign-off to
the desktop after relevant changes. Never require equal pixels across GPUs.

## A. Protect project data first · D2

**A1. Reproduce and close the publication bypass.** Kind 2 already exists in
the normal scene and backup codecs. Trace typed and generic registration,
direct artifact and manifest writing, attachment, readback and restore.
On the baseline the application acknowledged and attached four unusable
references. Reproduce the changed payload, one-byte artifact, mismatched
pair and 4,440-byte manifest against the 4,096-byte limit. Also reject a
65×65 artifact declared as 2×1 and a digest-only manifest. Require the
complete defined fields, consistent provenance, dimensions, role, digest,
version, levels and lengths. Validate before publishing or acknowledging.
Test unchanged references, old-reader refusal, failure ordering, interrupted
writes, undo, existing valid saves and last-good recovery.

**A2. Bound memory.** Apply the checked aggregate bound before allocating
for the envelope. Measure bytes retained, transient peak and CPU at several
sizes. At 2048² the original split allocated another 22,370,338 bytes while
parsing a 22,369,980-byte artifact. Remove the extra full copy where safe
and correct remaining zero-copy claims. Preserve 64 MiB for the artifact,
separate object and inner identities and current dependency boundaries.
Headless builds must remain independent of the renderer.

**A3. Prove the joined path.** Retain the new fresh draw test. Extend the
disposable-project matrix to the actual authoring path, multiple textures,
missing original files, edited shared materials and backup recovery.
Keep PRCOOK02. Reserve `postrust/cook-texture/1` as the candidate envelope.
Use a new domain for incompatible changes. Return the exact layout, risks to
already-written kind-2 projects, migration and rollback plan for ratification.
No valuable projects, automatic migrations or public format promises.

## B. Make replay reliable and usable · D4 and D5

1. Apply the approved 16 MiB limit to writer and reader. A valid
   16,790,733-byte whitespace-expanded report passed before. Record this
   acceptance change. Bound the actual read under growth on the same handle.
   Test the exact edge, one over, many short lines, typed errors and error
   priority. Measure parser indexing separately.
2. Stream asset digests through the existing incremental API. Prove byte,
   digest and error equivalence plus bounded peak across file sizes. Keep
   existing admissible asset sizes. Defer additional file and aggregate caps.
3. Use exact writer spellings consistently for discovery, seek and cleanup.
   Ignore and preserve aliases such as `checkpoint-0090.bin` and
   `checkpoint-+90.bin`, detect ambiguity, never delete unrelated files.
   Test alias-only and mixed directories, large unrelated populations and
   repeated seeks. Avoid unbounded sorting and repeated full enumeration.
4. Build a shared, read-only replay session with a batch CLI. Admit a
   coherent immutable generation or explicitly invalidate on change. An
   asset swap previously gave cached success and fresh exit 5. Keep all
   data sources on the same generation and expose its identity.
5. Fix the timeline controller before live integration. Current 90 must not
   hide a failure at 91 in the same cell. A matching window at 120 cannot
   advance verified progress through known failure 91. A later failure at
   121 must retain 91. Reject out-of-range and `u64::MAX` requests before
   layout. Derive length from the report. Exercise in-flight cancellation,
   late completions, rapid direction changes and zero package writes.
6. Wire CLI and keyboard-accessible timeline to that one verdict path.
   Distinguish requested, displayed and verified ticks. Provide readable
   markers, focus, cancellation, progress and precise refusal text. Return
   fixed-size captures and machine-checkable state for desktop review.

## C. Turn the visual study into an engine workload · D6

Run `cargo run --release --locked -p engine-slice --example night_market`.
WASD moves, arrows look, Space toggles reflections, Home resets, Esc exits.
The camera is bounded. There is no gameplay collision, per-lot streaming,
durable editing or simulation replay in the example yet. All lots use one
retained scene and generated uploads. Keep it as the visual reference.

1. Preserve the 40 m footprint, names, palette, entry and return poses and
   shared textures. Record a deterministic fixed-tick route with stops,
   reversal, departure, teleport and return. Connect actual player collision
   to the shop fronts and props. Keep presentation interpolation separate.
2. Build a measured lane for independent lot residency. Start with one
   removable lot and shared resources, then five. Count actual uploads,
   descriptor writes, peak allocation, retirement lag and resident bytes.
   A single departure must release the unique lot after safe retirement
   without rebuilding the entire row. Test failed replacement, last-good
   retention and rapid reverse travel. Compare against an all-resident
   reference at identical visibility. If the renderer requires an interface
   change, document its smallest viable contract before crossing layers.
3. After A1, prove one sign edit survives reopen on disposable data. Verify
   neighbors and shared assets by identity and pixels. Exercise undo, redo,
   backup, clean restore and an unloaded lot. Do not freeze new project data.
4. Preserve the name, reflection and repeated-entry tests. Add checks for
   occluding props, door access and adjacent visible lots. Emit structured
   counters grouped by pose and quality, and PPMs for the desktop. Keep
   timings separate from validation and readback. No purchases, codecs,
   new dependencies, binding hardware targets or larger district.

## D. Independent work and decisions

- **D1.** Obtain independent review of the existing candidate. Keep the
  immutable comparator and all original negative controls. Return exact
  commit, diff and CI status for final approval. Do not merge the default
  switch, even if green. Requalify if integration changes behavior.
- **D3.** Keep live reparent behavior. Add the scale-1,000 parent with
  child roll 0.00001 rad to diagnostics. Local shear near 0.01 produced
  orientation component error 0.995 and scale error 9.05 despite zero
  translation error. Reject the proposed 0.1–0.3 and ratio guards. Measure
  saved-form reconstruction at bounds and descendants. Preserve translation
  tolerance, winding, finite and singular checks, atomic refusal and history.
  Return a measured rule before enforcement.
- **Editor follow-up.** Finish the scoped multi-selection design if missing.
  Cover stable IDs, mixed hierarchy transforms, selection order, gizmo
  cancellation, atomic history and equivalent agent commands. Keep broad
  implementation separate. Browser hosting and checkpoint v2 stay deferred.
- **D8.** Confirm the provider notice, UTC cutoff and local times. Desktop
  reported Dec 19 Eastern. The pod reported a Dec 21 transfer and Dec 22
  retirement. Avoid relative dates. Prepare the rehearsed qwen fallback,
  recovery checkpoint, rollback, single writer and independent review.
  Report Ergo health. No routing change or takeover without Will's explicit
  authorization.
  **[SUPERSEDED — 2026-12-20, Lane REC record (`DECISIONS.md#desktop-wave-2-records--the-9a36ce5c-adoptions-2026-12-20-lane-rec-flash-on-ee-replay-control-records-off-main-9a36ce5c-lane-rec-flash-on-ee-replay-control-records-off-main-9a36ce5c`).**
  The owners' 2026-12-20 ruling: "Confirm the reported D8 takeover in the
  pod administrative record before marking the earlier preparation
  superseded. If the migration is recorded, mark the obsolete prep
  superseded." The migration IS recorded:
  `~/.local/state/opencode/model-switch-runbook.md` — STATUS EXECUTED
  2026-12-19T19:55Z, variant "FULL QWEN", owner-directed GLM 5.3 →
  odu/qwen4-35b-a3b#high (Ergo deferral: re-incorporation "a LATER owner
  decision"; the ergo-hard slot kept INACTIVE); review-lead v2 (GLM) →
  v3 (qwen) succession registered 19:52Z (the runbook item 4, corroborated
  by `~/.local/state/opencode/v3-wake-qwen.log`). The takeover itself rode
  the owner's explicit authorization — the D8 clause it needed was
  exercised, not bypassed. This marking records the PREP's disposition:
  the fallback rehearsal, the Dec-21/22 date discipline and the Ergo
  health-report duty are obsolete (the switch happened 2026-12-19). NO
  ROUTING CHANGE rides this marking and none of the durable law above is
  amended.**]
- **D9.** No rebaseline. Keep workload v1, `294d41058f3de5f8`, engine,
  state, save and dependency pins. Record any unexpected drift immediately.

## Evidence and return

Each lane starts with a failing control or measured baseline. Preserve the
command, exit, platform, commit and tree. Run the separate fmt and strict
Clippy gates, relevant feature builds, batteries, dependency census, register
and docs checks. Remeasure counts on the composed head. Use normal review
and CI rules. Keep the control plane current.

For software Vulkan, use the existing Linux CI setup and a new output
directory. Run the desktop commands in [the evidence record](DECISIONS.md#night-market-device-checks)
with `SDL_VIDEODRIVER=offscreen`. Use `--check` for image assertions. Return
the evidence directory, logs, device identifier and exact revision. Label
software timings as such. Preserve first failures and do not relax an oracle
for a particular driver.

Return one board of merged changes, reviewed candidates, remaining work,
failures, launch commands, measured actuals, owners and decisions needing Will.
Continue other authorized tasks while review or owner decisions are pending.
