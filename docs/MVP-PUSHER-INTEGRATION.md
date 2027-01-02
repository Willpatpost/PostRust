# MVP pusher integration and M1 baseline

> [Current product status](engineering-excellence/PROGRAM-REGISTER.md#product-status) · [Approved development plan](PostRust-architecture-and-product-plan.md)

> **The first playable Pusher room is on the MVP branch.** See
> [section 9](#9-play-the-pusher-room) for controls, replay, M1 measurements
> and the [local review candidate](#local-review-candidate). The physical
> 3×10⁻⁷ acceptance and merge holds remain in force. Sections 1–8 retain
> the plan and pre-implementation evidence.

## 1. Baseline and authority

- **Work branch:** `mvp/pusher-integration`.
- **Baseline commit:** `0c7e6c72ac710c649bb766569095e48bc15e4556`.
- **Baseline tree:** `3f6eca58553ce08f0dcc525ecb95a1d8c948b797`.
- **Baseline authority:** `origin/main` at the time the branch was created.
- **Implementation authority:** the owner dispatched a replacement orchestrator on
  2026-12-29. Every implementer, reviewer, and debugger must read
  [the engineering law](../AGENTS.md) and this plan before changing files.
- **Plan date:** 2026-12-28, Eastern Standard Time.
- **Evidence addendum:** 2026-12-29, Eastern Standard Time; see section 8.

The branch was created after the older non-baseline worktrees were removed. The
old checkout's local refs were preserved in `/tmp/opencode/pre-mvp-cleanup.bundle`
and restored into the independent clone. No remote branch or pull request was
changed by that cleanup.

### Verified starting evidence

These results describe the baseline, not this plan commit or any later work:

| Check | Baseline result |
| --- | --- |
| `git ls-remote origin refs/heads/main` and `git rev-parse origin/main` | Both `0c7e6c72ac710c649bb766569095e48bc15e4556` |
| Hosted `engine-ci` run `52374022826` | Completed successfully; 28/28 jobs |
| `cargo fmt --all -- --check` | Exit 0 |
| `cargo test --locked -p engine-core -p engine-animation` | Core 548 passed / 0 failed / 2 ignored; animation 76 passed / 0 failed; integration result lines green |
| `cargo test --locked -p engine-slice --test skin_admission --test render_skin_admission --test collision_authoring` | Collision 9 passed; skin 7 passed; renderer-skin 2 passed and 2 device legs ignored |
| `cargo test --locked -p engine-shell --lib audio` | 25 passed / 0 failed |

The review also covered approximately 602,000 lines of Rust including tests.
Small, independently reviewed increments are therefore required; generated
volume is not evidence of correctness.

### Source facts that shape the plan

- The roadmap names **push the crate** as the next integrated product checkpoint.
- Typed skin assets, canonical `postrust/skin-source/1` storage, project asset
  registration, CPU pose evaluation, and renderer palette-digest tests exist.
- The real glTF importer still refuses skins, animations, images, and scene
  graphs. A real glTF skin/clip parse remains import-path work.
- Play refuses `SkinnedMesh` because it has no authored collision shape.
- Dynamics currently provides deterministic translation-only prisms, impulses,
  sleeping, and save/replay, with linear broad-phase walks. Rotated static
  colliders exist; rotated dynamics, joints, CCD, vehicles, and ragdolls are
  later rungs.
- Audio already has deterministic triggers, procedural cues, a bounded mixer
  and voice pool, spatial pan/attenuation, and allocation/contention tests.
  Imported project PCM and physical device qualification remain open.
- The general frame declares a directional light. General scene attachment is
  compiled for three materials, and the shipped GPU skin palette uses a fixed
  11-joint stride.
- Residency, content-addressed texture reuse, chunked upload, and retirement
  prototypes exist, but continuous open-world streaming is not established.
- The historical Marquee flat-versus-culled difference on MoltenVK has a
  [local correction and exact image comparison](#m1-filtered-panel-correction).

## 2. Target hardware and acceptance order

Owner-supplied target:

- **Machine:** MacBook Air M1 (2020).
- **Memory:** 8 GiB.
- **Built-in display:** 13.3-inch, 2560×1600 Retina.
- **Disk:** 245.11 GB Macintosh HD.

Qualification order:

1. Native 2560×1600 panel at an explicitly selected 30 or 60 fps target.
2. Sustained memory, thermal, power, and frame-pacing qualification on the
   physical machine.
3. External or upscaled 4K output and higher quality tiers.
4. Native 4K ultra only as a later stretch goal.

The exact GPU core count, macOS version, loader/MoltenVK versions, power mode,
and background load must be recorded on the owner machine. The existing Apple
M1 benchmark is not a controlled qualification of this specific Air. Numerical
memory and frame budgets will be ratified from the baseline rather than invented
from the 8 GiB total.

## 3. Implementation sequence

### Phase 0 — Baseline and acceptance contract

1. The owner runs the M1 runbook in §6 while implementation proceeds
   independently.
2. Record the baseline commit/tree, hardware, driver, clean-user conditions,
   actual presented cadence, CPU/GPU/pass timings, validation output, peak and
   sustained memory, storage use, thermals/power, and long-run frame tails.
3. Convert the results into an acceptance matrix covering correctness,
   determinism, memory, frame time, thermals, storage, and authoring usability.
4. The owner ratifies numerical budgets before optimization. Follow the
   [evidence retention procedure](engineering-excellence/EVIDENCE-RETENTION.md)
   for raw logs and reviewer retrieval; do not fabricate missing evidence.

### Phase 1 — Finish the push-the-crate walking skeleton

This is a thin integration smoke, **not the final game slice**. It exposes the
contracts that every subsystem MVP must satisfy.

Implementation tasks:

1. Implement the real glTF skin and animation-clip importer while preserving
   the current fail-closed parser and dependency policy.
2. Add explicit authored collision proxies for skinned and static artwork,
   initially boxes or capsules rather than automatic arbitrary-mesh collision.
3. Wire one animated skin instance through editor placement, Play, renderer
   pose submission, save/reopen, and deterministic replay. Keep the existing
   11-joint path initially.
4. Connect the player/crate interaction to the existing dynamics world and one
   existing audio cue.
5. Complete import → assign collider → place → play → save → reopen in the
   editor.

Acceptance evidence:

- Positive and negative importer cases.
- No fallback or duplicate geometry.
- CPU and renderer pose bytes match.
- Deterministic save bytes and fingerprints across supported hosts.
- Correct collision behavior and no missing animation.
- Actual M1 color, shadow, and audio behavior, with commands, exit statuses,
  device identity, and tree SHA recorded.

### Phase 2 — Close renderer correctness gaps before scaling

1. Diagnose and fix the open MoltenVK flat-versus-culled divergence.
2. Execute the currently ignored skin color and shadow device legs on real
   hardware.
3. Validate alpha, moving and skinned receivers, bounds, and resource
   retirement.
4. Generalize the three-material and 11-joint limits only when a real second
   consumer needs them, preserving byte/pixel equivalence evidence.

Correctness and portability take priority over GI, ray tracing, or additional
post-processing.

### Phase 3 — Subsystem MVPs in dependency order

| Subsystem | MVP acceptance | Deliberately deferred |
| --- | --- | --- |
| Contracts and persistence | Versioned mesh/collider/animation/audio/game-state schemas, stable IDs, migrations, typed refusals, and deterministic replay | A persistence rewrite |
| Physics | Character controller, static/dynamic prisms, spatial broad phase, fixed-tick determinism, sleeping, and one complete dynamic scene | Joints, vehicles, ragdolls, arbitrary-mesh dynamics |
| Animation and assets | Real skin/clip import, one transition and attachment, correct bounds and save/replay | Retargeting and a complete animation editor |
| Renderer | One general textured/alpha material and one dynamic point/spot light with shadows, plus full frame profiling | GI, ray tracing, and a complete AAA post stack |
| Audio | Imported PCM one-shots and loops, gain buses, positional playback, voice stealing, pause/focus/device-loss handling, zero callback allocations, and measured drop/write counters on the M1 | Middleware and a complete DAW |
| AI and navigation | One NPC follows a GroundRoutes path with actual actor movement and deterministic replanning after collider changes | Crowds, traffic, and a complete navmesh stack |
| World streaming | Two to four chunks load, evict, and re-enter asynchronously with shared residency, bounded old+new memory, and no frame-blocking uploads | Galaxy-scale worlds |
| Editor and gameplay | Every new asset type supports import → assign → place → play → save → reopen, followed by one complete interaction/encounter | Broad editor tooling not required by the slice |
| Platform and QA | Portable M1 package, memory/thermal/soak qualification, native-panel performance, then external/upscaled 4K and quality tiers | Signing and store distribution before the separate safety gates |

Some work may proceed in parallel after contracts stabilize, but file ownership
and integration order remain explicit.

### Phase 4 — Integrated slice only after the MVPs compose

Build one small authored level with a complete game loop and every MVP active.
Measure correctness, determinism, actual presented performance, memory,
thermals, and authoring usability on the physical Air. Only then expand world
size, rendering fidelity, content volume, and 4K quality.

## 4. Orchestrator operating rules

1. Work only on `mvp/pusher-integration` unless the owner explicitly authorizes
   another branch. Do not push `main`, merge, delete branches/PRs, force-push,
   or use `--admin` without a separate owner gate.
2. Use one dedicated worktree per lane and one writer per file. Re-check
   `origin/main` before every landing and fold it before integration.
3. Keep commits small and independently reviewable. Run formatting and strict
   Clippy as separate gates, then the affected tests and full required CI.
4. Preserve deterministic ordering, canonical save bytes, typed refusals, and
   the dependency policy. A new dependency requires an owner decision.
5. Never weaken a test or move a count/performance pin without measured actuals
   and a recorded rationale. Never claim speed, memory, flatness, or visual
   quality without representative evidence.
6. Keep [the program register](engineering-excellence/PROGRAM-REGISTER.md), the
   engineering index, and this plan synchronized with actual behavior. Mark
   proposals, prototypes, measurements, and limitations distinctly.
7. Physical M1 runs remain owner-run evidence. Record the exact command, exit
   status, tree SHA, device/driver, power mode, and raw output. LLM acceleration
   does not replace hardware evidence, licensed content, human judgment,
   thermals, or integration review.

## 5. First implementation ticket

On `mvp/pusher-integration`, implement the real glTF skin/clip importer plus
explicit collider authoring and wire the existing pusher fixture through Play,
rendering, save/replay, and one audio cue. Start with contract tests, then the
smallest complete implementation. The owner captures the physical M1 baseline
in parallel.

Do not begin with open-world streaming, a new AAA renderer, or new dependencies.

## 6. M1 baseline runbook

### Prerequisites

- Use a Mac with the project's normal Rust/CMake build prerequisites.
- Close unrelated applications and connect power. Run Cargo commands
  sequentially; do not run concurrent benchmarks.
- The graphical commands expect MoltenVK at
  `/usr/local/share/vulkan/icd.d/MoltenVK_icd.json`. If it is absent, the script
  records a blocked graphical baseline instead of silently selecting another
  driver. Do not change machine-wide driver registration during this baseline.
- Set `POSTRUST_REPO` to the MVP checkout containing the
  [resource monitor](../scripts/pusher-budget.py). The monitor runs from
  this checkout even when the baseline predates it. Record its digest.
  The example Mac stop limits are described under [resource limits](#resource-limits).
  The script creates a fresh detached worktree at `origin/main` and writes all
  evidence outside that worktree.

### Copy-paste script

Save the following as `m1-baseline.sh`, edit `POSTRUST_REPO`, then run
`bash m1-baseline.sh`. The script uses Bash 3.2-compatible constructs available
on macOS.

```bash
#!/usr/bin/env bash

# Change this one line to an existing clone on the Mac.
export POSTRUST_REPO="$HOME/PostRust-pusher"
export POSTRUST_BASE="$HOME/postrust-m1-baseline-$(date +%Y%m%d-%H%M%S)"
export POSTRUST_EVIDENCE="$HOME/postrust-m1-evidence-$(date +%Y%m%d-%H%M%S)"
export CARGO_BUILD_JOBS=2
export CARGO_INCREMENTAL=0

mkdir "$POSTRUST_EVIDENCE" || exit 1
export CARGO_TARGET_DIR="$POSTRUST_EVIDENCE/target"
mkdir "$CARGO_TARGET_DIR" || exit 1
export POSTRUST_TARGET_MIB=12288 POSTRUST_FREE_MIB=20480 POSTRUST_MEMORY_MIB=4096
monitor="$POSTRUST_REPO/scripts/pusher-budget.py"
shasum -a 256 "$monitor" >"$POSTRUST_EVIDENCE/monitor.sha256" || exit 1
export POSTRUST_LOG="$POSTRUST_EVIDENCE/commands.log"
failures=0

run() {
  command_name="$1"
  {
    printf '\n>>> %s\n' "$command_name"
    printf 'COMMAND'
    printf ' %q' "$@"
    printf '\n'
  } | tee -a "$POSTRUST_LOG"
  python3 "$monitor" "$@" 2>&1 | tee -a "$POSTRUST_LOG"
  codes=("${PIPESTATUS[@]}")
  rc=${codes[0]}
  if [ "${codes[1]}" -ne 0 ]; then exit 1; fi
  printf 'EXIT=%d COMMAND=%s\n' "$rc" "$command_name" | tee -a "$POSTRUST_LOG"
  if [ "$rc" -ne 0 ]; then
    exit "$rc"
  fi
  return 0
}

run git -C "$POSTRUST_REPO" fetch origin main
run git -C "$POSTRUST_REPO" worktree add --detach "$POSTRUST_BASE" origin/main
if [ ! -e "$POSTRUST_BASE/.git" ]; then
  printf 'Baseline worktree creation failed: %s\n' "$POSTRUST_BASE" | tee -a "$POSTRUST_LOG"
  exit 1
fi
cd "$POSTRUST_BASE" || exit 1

baseline=$(git rev-parse origin/main)
remote=$(git ls-remote origin refs/heads/main | awk '{print $1}')
if [ "$baseline" != "$remote" ]; then
  printf 'Baseline mismatch: local=%s remote=%s\n' "$baseline" "$remote" | tee -a "$POSTRUST_LOG"
  exit 1
fi
if [ -n "$(git status --porcelain=v1 --untracked-files=all)" ]; then
  printf 'Baseline worktree is not clean\n' | tee -a "$POSTRUST_LOG"
  exit 1
fi

# Hardware, OS, repository, and toolchain identity.
run date '+%Y-%m-%dT%H:%M:%S%z'
run date -u '+%Y-%m-%dT%H:%M:%SZ'
run uname -a
run sw_vers
run system_profiler SPHardwareDataType SPDisplaysDataType
run sysctl -n hw.memsize
run sysctl -n hw.ncpu
run vm_stat
run df -h .
run pmset -g batt
run git rev-parse HEAD
run git rev-parse 'HEAD^{tree}'
run git rev-parse origin/main
run git ls-remote origin refs/heads/main
run git status --short --branch --untracked-files=all
run rustc --version --verbose
run cargo --version
run cmake --version
run python3 --version
run bash -c 'for f in /usr/local/share/vulkan/icd.d/MoltenVK_icd.json /usr/local/lib/libvulkan.1.dylib /usr/local/lib/libMoltenVK.dylib; do if [ -f "$f" ]; then ls -l "$f"; else printf "MISSING %s\n" "$f"; fi; done'

# Build and static/test gates, sequentially to bound memory use.
run cargo fmt --all -- --check
run cargo clippy --locked --workspace --all-targets -- -D warnings
run cargo clippy --locked -p engine-slice --no-default-features --features presentation --all-targets -- -D warnings
run cargo test --locked -p engine-core -p engine-animation
run cargo test --locked -p engine-slice --test skin_admission --test render_skin_admission --test collision_authoring
run cargo test --locked -p engine-shell --lib audio
run bash scripts/ci-docs-gate.sh
run bash scripts/dep-census.sh
run bash scripts/ci-count-gate-selftest.sh
run cargo build --locked --release -p engine-slice --bin engine-slice --example night_market

# Deterministic headless checks do not require a graphical driver.
run "$CARGO_TARGET_DIR/release/engine-slice" --fingerprint-selftest
run "$CARGO_TARGET_DIR/release/engine-slice" --sim --ticks 300

# Graphical checks require the documented MoltenVK ICD.
export VK_DRIVER_FILES=/usr/local/share/vulkan/icd.d/MoltenVK_icd.json
if [ -f "$VK_DRIVER_FILES" ]; then
  run printenv VK_DRIVER_FILES
  run cargo test --locked --release -p engine-slice --example night_market
  market="$CARGO_TARGET_DIR/release/examples/night_market"
  run /usr/bin/time -l "$market" --marquee --compact-road --cull --smooth --check-rain "$POSTRUST_EVIDENCE/captures"
  run /usr/bin/time -l "$market" --marquee --compact-road --cull --smooth --bench-rain
  run /usr/bin/time -l "$market" --marquee --compact-road --cull --smooth --bench-rain-4k
else
  printf 'GRAPHICAL_BASELINE_BLOCKED: missing %s\n' "$VK_DRIVER_FILES" | tee -a "$POSTRUST_LOG"
  failures=$((failures + 1))
fi

# Optional power sample: uncomment only if you accept the sudo prompt.
# run sudo powermetrics --samplers cpu_power,gpu_power -n 1 -i 1000

run git status --short --branch --untracked-files=all
run du -sh "$POSTRUST_BASE" "$POSTRUST_EVIDENCE" "$CARGO_TARGET_DIR"
printf '\nBASELINE_FAILURES=%d\nEVIDENCE_DIR=%s\nBASELINE_WORKTREE=%s\n' \
  "$failures" "$POSTRUST_EVIDENCE" "$POSTRUST_BASE" | tee -a "$POSTRUST_LOG"
exit "$failures"
```

### Current benchmark-size limitation

The baseline binary supports `--bench-rain` at **1280×720** and
`--bench-rain-4k` at **3840×2160**. It has no 2560×1600 timing option, so the
script does not claim a native-panel benchmark.

The first small renderer-tooling ticket should add a verified
`--bench-rain-size <width> <height>` option, including an actual-drawable
assertion and tests. Only after that lands should the native-panel command be:

```bash
/usr/bin/time -l "$CARGO_TARGET_DIR/release/examples/night_market" \
  --marquee --compact-road --cull --smooth --bench-rain-size 2560 1600
```

That command is a **future interface requirement**, not a command supported by
the baseline binary.

## 7. Evidence to return to the orchestrator

Return the complete evidence directory, especially:

- `commands.log` with every command and exit status, `monitor.sha256` and
  `resources.jsonl`. Exclude the generated target directory from the archive.
- Hardware/display and driver identity.
- Build, test, docs, dependency, and count-gate results.
- Fingerprint and simulation results.
- Capture results and both benchmark logs, including `/usr/bin/time -l` maximum
  resident-size output.
- The final `BASELINE_FAILURES` count, baseline worktree path, and evidence path.
- Any optional `powermetrics` output, clearly labeled with its collection time
  and conditions.

Do not summarize away failures or ignored device legs. The orchestrator must be
able to distinguish measured facts, owner observations, assumptions, and work
that remains unverified.

## 8. Post-baseline evidence and dispatch addendum — 2026-12-29

> **Status: EVIDENCE CURRENT THROUGH THE RECOVERY ARCHIVE; FINAL RECOVERY RESULTS
> PENDING.** This section adds evidence received after the original plan commit. It
> does not rewrite the baseline results above, mark the MVP complete, or ratify the
> proposed parallel implementation lane in §8.5.

### 8.1 Starting repository and orchestration state

The following read-only checks ran at 2026-12-29T13:20:27-05:00 and exited 0:

| Check | Recorded result |
| --- | --- |
| `git status --short --branch --untracked-files=all` | Clean `mvp/pusher-integration`, one commit ahead of `origin/main` |
| `git rev-parse HEAD` | `2980285e5eb95900917416daea581c05e63cc63e` |
| `git rev-parse 'HEAD^{tree}'` | `0277c8784ac0df2aa2caf794a53ec6fe8c91f02d` |
| `git rev-parse origin/main` and `git ls-remote origin refs/heads/main` | Both `0c7e6c72ac710c649bb766569095e48bc15e4556` |
| `git worktree list --porcelain` | Sole worktree `/home/coder/PostRust-mvp-pusher-integration` |
| `git log --oneline --decorate --graph -15` and `git merge-base --is-ancestor 5c2c72bd06acc08524753934501f97439f30d33c HEAD` | Current history includes PR #360 documentation repair, PR #361 coverage/bloom, and PR #362 Marquee street |

At the same review point, `opencode api get /api/session/active` exited 0 and showed
only replacement orchestrator `ses_d3cf93206ffeISnoE3SCpgmycw` running. Prior session
`ses_d44c69057ffeiEZKJDVarWqGaR` was idle with outcome `succeeded`; neither transcript
was authorized for deletion. `tools.automation.list` returned an empty list at
2026-12-29T18:20:27.292Z.

The branch contained the original plan only: no real glTF skin/clip importer,
collider integration, or pusher walking-skeleton implementation had landed. This
addendum is a documentation-only change.

### 8.2 Evidence identity and custody

All measurements in §§8.3–8.4 describe baseline commit
`0c7e6c72ac710c649bb766569095e48bc15e4556`, tree
`3f6eca58553ce08f0dcc525ecb95a1d8c948b797`, not this documentation addendum.
The owner-supplied raw archives remain outside the repository. Their identities were
rechecked with `sha256sum /tmp/opencode/uploads/*/*.tar.gz` (exit 0):

| Evidence | Archive SHA-256 | Workspace inspection point |
| --- | --- | --- |
| `postrust-m1-graphics-fixed-20261228-203259.tar.gz` | `dea299da00fccf410e0f839d819614f3399dd9bf03913bc27ef98bec4d7e7616` | `/tmp/opencode/m1-graphics-fixed-review/SUMMARY.md` |
| `postrust-m1-full-20261228-204749.tar.gz` | `bfa597f28152a762b48d448af75b91d062857335a042bbe451ac7b2b33c37895` | `/tmp/opencode/m1-full-review/commands.log` and capture diffs |
| `postrust-m1-recovery-20261228-210343.tar.gz` | `355373e6fb6e609a0a746a874b5032d3c2b8bc5976c95249169777b892d89976` | `/tmp/opencode/m1-recovery-review/` |

These hashes bind the summaries below to the supplied archives; they do not turn the
summary into a substitute for the raw logs, captures, and resource samples.

### 8.3 Later measured evidence

#### Graphical smoke

The initial `NoLoader` failure and the copied manifest's invalid relative library path
were resolved with an executable-adjacent bundle and `./libMoltenVK.dylib`. The fixed
archive records `GRAPHICS_FAILURES=0`, 11 zero command exits,
`RAIN_CHECK wet return identical`, and 14 validated 1280×720 PPM captures.

| Drawable | Leg | GPU p50 / p99 ms | Interval p50 / p99 ms |
| --- | --- | ---: | ---: |
| 1280×720 | Dry | 1.3361 / 1.5790 | 16.6478 / 17.7915 |
| 1280×720 | Wet | 1.6311 / 1.8614 | 16.6535 / 17.6515 |
| 3840×2160 | Dry | 4.3144 / 12.0096 | 16.6688 / 17.7707 |
| 3840×2160 | Wet | 8.2165 / 12.6562 | 16.6633 / 17.7253 |

The 4K process reported maximum RSS `199,720,960` bytes and a distinct peak memory
footprint of `615,941,128` bytes; those metrics are not additive. The fixed scene has
approximately 70,734 triangles and 11 authored draws. Median cadence approaches 60 Hz,
but every interval p99 exceeds 16.67 ms. These short runs do not establish strict
60 fps, 120 Hz, sustained performance, native-panel performance, or AAA workload
performance. Older M1 records must not be compared with these numbers without matched
conditions.

#### Comparisons, audio, device legs, and soak

| Evidence | Measured result | Interpretation limit |
| --- | --- | --- |
| Flat versus culled | `DIFF_EXIT=1`; 10 captures differ | Correctness divergence remains open |
| Culled embedded versus culled reopened | `DIFF_EXIT=0`; empty diff | Byte identity for this tested comparison only |
| Physical audio | Core Audio opened MacBook Air Speakers; 477 callbacks, 0 write rejections, 0 dropped triggers | A 600-frame smoke pass, not complete PCM/device-loss qualification; the same run reported 0/0 validation warnings/errors |
| Continuous 720p soak | 1,800.881 seconds; one process; return code 0; `completed: true` | Completed, but not a controlled powered thermal run |
| Repeated 4K | 1,800.479 seconds; 104 complete benchmarks plus final intentional cancellation | The old controller incorrectly recorded final exit 2 as failure and `completed: false`; completed benchmarks did not fail, but the controller result is not a pass |
| Resource conditions | Battery power, 47% → 37%; 13,120 additional swapouts; 122,735 additional compressor-stored pages | Memory pressure and power conditions confound thermal and performance conclusions |
| Ignored device legs | Skin color failed with `No available video device`; its paired shadow test then reported secondary `PoisonError`; the opt-in Night Market run recorded 3 passed and 2 failed | No ignored device leg is claimed as passing. The repository documents one-test-per-process for macOS SDL integration tests, but its applicability to these `engine-slice` legs is unverified |
| Native panel and power | `NATIVE_2560x1600_BLOCKED`; `POWERMETRICS_UNAVAILABLE` | Both qualification items remain open |

The recovery controller's expected and actual SHA-256 both equaled
`87ea9d2f8f462e07a9e95b80dac8717e7ce4873c93f352f97f248add4b4801e7`, and its
`python3 -m py_compile` check exited 0. This verifies the controller file, not the
engine's correctness or thermal behavior.

The prior session's final message at 2026-12-29T13:08:23-05:00 supplied a newer
recovery block using one test per process and timeout-aware soak handling. No result
archive for that block has been returned. Its device-test and repeated-4K results are
therefore **pending**, and the earlier failed attempts remain preserved as failures.

### 8.4 Qualification matrix after the new evidence

| Item | Current status |
| --- | --- |
| Baseline CPU/build/targeted tests | Green at the named baseline |
| Fixed-scene graphical smoke | Green at the named baseline |
| Strict 60 fps or 120 Hz | Not established |
| Native 2560×1600 | Blocked pending the verified size option and physical run |
| Flat-versus-culled correctness | Open; 10 differences |
| Embedded-versus-reopened comparison | Passed for the supplied captures only |
| Physical audio smoke | Passed for the supplied 600-frame run; broader audio MVP remains open |
| Continuous soak | Completed for 1,800.881 seconds under uncontrolled battery/memory conditions |
| Repeated 4K | Time budget ran with 104 complete benchmarks; controller classification is defective and controlled repetition remains open |
| Sustained thermal/power qualification | Open; no usable `powermetrics` evidence and confounded resource conditions |
| Ignored skin/Night Market device legs | Open; no passing qualification claimed |
| Final per-process/timeout-aware recovery | Results pending |

### 8.5 Proposed dispatch refinement — OWNER RATIFICATION REQUIRED

The product roadmap in §§1–7 is unchanged. The following is a proposed orchestration
refinement, not a claim that implementation has been dispatched:

1. **Product track:** preserve §5 as the first product ticket. Start with contract
   tests for real glTF skin/clip import, explicit collider authoring, and one animated
   pusher through editor placement, Play, rendering, save/reopen, deterministic
   replay, and one audio cue. Add no dependency.
2. **Proposed parallel M1 tooling/correctness track:** where explicit file ownership
   permits, add the verified `--bench-rain-size <width> <height>` option, evaluate the
   documented macOS SDL one-test-per-process pattern for these device legs, and
   diagnose the 10 flat-versus-culled differences. Implement a device runner only if
   the evidence supports that model. Correctness blocks performance and scaling claims.
   This parallel lane requires owner ratification because §3 originally placed renderer
   correctness after the walking skeleton.
3. **Owner evidence sequence:** do not repeat the completed continuous soak, A/B
   captures, or physical-audio demo. Run the proposed isolated per-process device tests
   as a diagnostic first; do not treat them as qualification until the process model is
   validated. Only if they pass, run any necessary repeated 4K leg on AC power with
   background load controlled and `powermetrics` explicitly authorized. Native
   2560×1600 waits for the verified size option.
4. Convert the consolidated evidence into an owner-ratified acceptance matrix before
   optimization. Then close renderer correctness, complete subsystem MVPs in dependency
   order, and only afterward build the integrated vertical slice.
5. Do not begin with open-world streaming, a new AAA renderer, or new dependencies.
   This addendum does not authorize a direct `main` push, merge, branch/PR deletion,
   or implementation dispatch. Its separate remote authority is limited to pushing the
   documentation update on `mvp/pusher-integration`.

### 8.6 Evidence-harness and control-plane corrections

- Large inline zsh/Base64 blocks caused a helper `shift` bug, literal `\n` paste
  corruption, and the soak timeout-classification bug. Subsequent harnesses must be
  small, versioned, hash-verified, tested end-to-end, and split into independent
  device-test and soak stages. Failed harness evidence must remain visible.
- Every owner archive must promptly update one consolidated evidence matrix. Short
  smoke runs, repeated soaks, controlled powered runs, and historical records must stay
  distinct.
- Generated volume is not progress evidence. Small independently reviewed increments
  and explicit file ownership remain required.
- CI watch item: the macOS T09 wall-clock assertion remains unchanged and can recur.
  PR #362's original failure, diagnostic rerun, and post-merge green run are preserved
  under `/tmp/opencode/postrust-pr362/`; no permanent de-flake change was made.

## 9. Play the Pusher room

**2026-12-29.** The first interaction runs on `mvp/pusher-integration`.
The owner authorized branch implementation, M1 checks and a PR after the
section 8 handoff. The [follow-up M1 result](#editor-and-shadow-verification)
is owner-reported. Independent physical acceptance, listening review and
sustained performance qualification remain open.

### Editor walkthrough

1. From this checkout, run `cargo run --locked -p engine-slice -- --app`
   with the normal desktop prerequisites. On the M1, use the adjacent
   Vulkan libraries described [below](#m1-checks) if the loader is missing.
   Create a fresh project and keep the original crate at the origin.
2. Press **N** for a second box. Select the second outliner row. Press **K**,
   enter the absolute path to [sample/pusher.glb](../sample/pusher.glb)
   and press Enter. **I** still imports static artwork.
3. Use the translation inspector to set X to 0, Y to 0 and Z to 2.5.
   Commit each changed field with Enter. Press **S** and **G** to save the
   placement and assign the player controller. The status line should
   show the player collider. On a static mesh, **G** assigns a fixed
   bottom-centred unit box. Import and assignment persist immediately.
4. Select the **original crate**. Press **P** to play and hold **W**.
   The player starts in third person. The crate moves on contact, the
   pose changes and the first positive horizontal impulse requests the
   existing Impact cue. Sustained contact does not repeat the cue.
   **F8** toggles shadow preview, **P** pauses or resumes, **T** steps
   while paused and **Esc** stops. Play leaves the saved layout intact.
5. Close and reopen the project. Select the crate and repeat. Start with
   a disposable project because older builds reject the collider kind.

**G** requires a current selection. **D** refuses to duplicate a player.
After undoing creation, redo restores the object's saved artwork and collider.
Reimporting the same static mesh can restore a missing file even after **G**.
Press **G** again to restore missing collider bytes. A different mesh requires
a separate object once collision is assigned. Repair refuses to overwrite a
corrupt file. The preview budget counts each placement of a shared mesh.

Checked Play requires one moving box. The optional single player must
stand on the floor on the quarter-metre grid, inside the room and clear
of other colliders. Checked transforms are translation-only. The importer
accepts embedded glTF 2.0 or GLB with the resident non-indexed NPC mesh,
matching eleven joints and inverse binds, and one looping LINEAR clip.
Its translation and X-rotation channels share a timeline. The final
key repeats the starting pose. This preserves the renderer's fixed
palette and prevents a different mesh being silently substituted.
See the [contract and alternatives](engineering-excellence/DECISIONS.md#pusher-room-contract).

### Resource limits

Run the following blocks in one Bash shell from a clean MVP checkout.
Use a new directory on the home volume for every run. Keep the project
closed in the GUI. Run one workload at a time, with two Cargo jobs,
incremental compilation disabled and no concurrent benchmarks.

**Linux pod.** Confirm the mount and available space with
`findmnt -T "$HOME"` and `df -h "$HOME"`. Stop if home is not the assigned
persistent volume. Export the following positive integer limits in MiB
from the current pod allocation and its stop rules. Leave room for
logs, other processes, filesystem growth and the sampling interval.
Do not proceed without the assigned budget or substitute Mac limits.

- `POSTRUST_TARGET_MIB` is the dedicated target allocation.
- `POSTRUST_FREE_MIB` is the minimum remaining space on the volume.
- `POSTRUST_MEMORY_MIB` is the stop level for total cgroup memory, below
  the effective limit including any tighter ancestor or operating rule.
- Set `POSTRUST_CGROUP` to the calling process's cgroup v2 directory.
  Verify `/proc/self/cgroup`, `memory.current`, `memory.max` and membership
  before starting. Use the pod for build, test and replay checks only.

**Mac.** The example below uses local diagnostic stops of 12 GiB for the
target, 20 GiB free space, 4 GiB process-group RSS and 10% system free
memory. These settings do not establish performance or acceptance budgets.

[The monitor](../scripts/pusher-budget.py) records actual target usage,
volume space and memory before launch, during execution at roughly one-second
intervals and after exit. A reached ceiling or floor stops the command
group and fails the run. Sampling cannot enforce a hard quota or capture
every transient peak. Preserve the log on a stop and reassess the allocation
before retrying. Use only a disposable project for these runs.

```bash
set -euo pipefail
if [ "$(uname -s)" = Darwin ]; then
  export POSTRUST_TARGET_MIB=12288 POSTRUST_FREE_MIB=20480 POSTRUST_MEMORY_MIB=4096
else
  : "${POSTRUST_TARGET_MIB:?}" "${POSTRUST_FREE_MIB:?}" "${POSTRUST_MEMORY_MIB:?}" "${POSTRUST_CGROUP:?}"
fi
test -z "$(git status --porcelain)"
d=$(mktemp -d "$HOME/postrust-pusher.XXXXXXXX")
export CARGO_TARGET_DIR="$d/target" CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0
mkdir "$CARGO_TARGET_DIR"
git rev-parse HEAD 'HEAD^{tree}' | tee "$d/source"
printf 'Evidence directory %s\n' "$d"
pusher_run() { python3 scripts/pusher-budget.py "$@"; }
```

For the creation race, retain the raw output alongside `source` and
`resources.jsonl`. The test-only seams must be enabled.

```bash
pusher_run cargo test --locked -p engine-persist --lib \
  journal::tests::contended_writer_returns_busy_then_reopens_after_release \
  -- --exact --nocapture 2>&1 | tee "$d/writer.log"
pusher_run cargo test --locked -p engine-slice --no-default-features \
  --features sqlite,crash-test-seams,test-support --test v2w_f4_bound_lifecycle \
  -- --test-threads=2 --nocapture 2>&1 | tee "$d/lifecycle.log"
```

### Reproduce from the command line

Use the [resource setup](#resource-limits) above. The recorder refuses to
overwrite an existing file. Keep the same shell for both builds.

```bash
r="$d/room"
e="$CARGO_TARGET_DIR/debug/engine-slice"
pusher_run cargo build --locked -p engine-slice
pusher_run python3 -X utf8 scripts/verify-foundations.py "$e" >"$d/desktop"
pusher_run "$e" --app new "$r"
pusher_run "$e" --app add-box "$r" Player 0 0 2.5
pusher_run "$e" --app import-pusher "$r" 2 sample/pusher.glb
pusher_run "$e" --app collider "$r" 2
pusher_run "$e" --app objects "$r"
pusher_run "$e" --app pusher-record "$r" 1 "$d/default.trace"
pusher_run "$e" --app pusher-verify "$r" 1 "$d/default.trace"
pusher_run cargo build --locked -p engine-slice --no-default-features --features sqlite
pusher_run python3 -X utf8 scripts/verify-foundations.py "$e" >"$d/headless"
cmp "$d/headless" "$d/desktop"
pusher_run "$e" --app pusher-verify "$r" 1 "$d/default.trace"
pusher_run "$e" --app pusher-record "$r" 1 "$d/headless.trace"
cmp "$d/default.trace" "$d/headless.trace"
shasum -a 256 "$d/"*.trace
```

The report binds the canonical document, its asset identities and the
selected crate to a fixed input script at 60 Hz. It runs 90 forward ticks
and 60 idle ticks. Each line covers the player fingerprint, dynamics,
packed pose digest and cumulative impacts. Verification reopens the same
saved room and reports the first different tick. Tick 0 denotes the
header. Live input recording and arbitrary actor checkpoint restore are
outside this version. Import requires the presentation build. The
SQLite-only build can replay stored artwork.

### M1 checks

Use the same shell and project. This machine has the loader and MoltenVK
under `/usr/local/lib`. Use executable-adjacent copies and a local ICD
with a relative path. Leave system registration intact. Run each leg as
a separate process on the main thread. A single libtest worker still
failed with `No available video device` (exit 101 for each isolated leg).

```bash
pusher_run cargo build --locked -p engine-slice --features test-support --example pusher_device
cp "$CARGO_TARGET_DIR/debug/examples/pusher_device" /usr/local/lib/lib{vulkan.1,MoltenVK}.dylib "$d/"
sed 's|../../../lib/libMoltenVK.dylib|./libMoltenVK.dylib|' \
  /usr/local/share/vulkan/icd.d/MoltenVK_icd.json >"$d/MoltenVK_icd.json"
export VK_DRIVER_FILES="$d/MoltenVK_icd.json"
pusher_run "$d/pusher_device" room "$r" "$d/captures"
pusher_run "$d/pusher_device" color
pusher_run "$d/pusher_device" shadow
pusher_run "$d/pusher_device" populated-shadow
```

To open the interactive editor with those same libraries, rebuild the
desktop binary using `pusher_run cargo build --locked -p engine-slice`, then run
`cp "$e" "$d/"` and `"$d/engine-slice" --app` in the
same shell. Open the project at `$r` after the room leg exits.

The room leg opens a saved project with the first object as the crate,
advances Play through the editor frame and audio path and writes PPMs at
ticks 0 and 55. It also [replaces the swapchain three times](#m1-play-and-swapchain-replacement)
at tick 55. It requires different images and shadow maps, one proxy
draw per capture, one impact, active audio, no refused cues and clean
validation. The color and depth legs use the separate controlled skin
fixture. The depth leg now explicitly enables the shadow pass and puts
the figure at X = 10.5 m on the east road. At the origin a building
occluded the entire cast. A missing pass or an unchanged map cannot pass.

### Evidence for the first interaction

Implementation commit `8de68bc337d1c4056631cb58a015218c8c2d7308`, tree
`6deb144aa7ea4ca58f3026d5ba1a98b549c2c25c`. Commands and results below
refer to that code tree. Apple M1 MacBook Air, macOS 27.2.1 (26B131),
aarch64 Rust 1.99.1, AC power, low power mode off. The device build was
debug with Vulkan validation active, MoltenVK SHA-256
`583db6b034852823ad40c0c80fe0f5f145bd55b031310d356c29d685efe8d61c`.
The M1 evidence was collected locally with owner permission. No timing
or acoustic measurement was taken.

| Command or workload | Exit | Observation |
| --- | --- | --- |
| CLI sequence above including both foundation checks and both `cmp` calls | 0 | First impact at tick 25. Both reports hashed to `fd5fa4339f89af6e8ff2c21bd057425a117102e0d022ec416351822c85a7121e`. |
| `pusher-verify` after changing tick 55 to `impacts=0`, then separately after `--app move "$r" 2 1 0 2.5` | 1, 1 | Mismatches at ticks 55 and 0 respectively. Returning X to 0 restored the original match (exit 0). |
| Device build and `pusher_device room` above | 0, 0 | CoreAudio active on MacBook Air Speakers. Two presented 800×500 frames, one impact and zero refused cues. |
| `pusher_device color` | 0 | 57,600 comparison pixels, maximum RGB error 1/255. 65,536 pixels changed from rest. |
| `pusher_device shadow` | **101** | 76 changed texels on each side. 89 of 152 depths exceeded 3×10⁻⁷. Worst at (442, 528), GPU 0.62387156 and CPU 0.6238685, absolute difference 3.04×10⁻⁶. |
| `cargo fmt --all -- --check` and `cargo clippy --locked --workspace --all-targets -- -D warnings` | 0, 0 | Strict all-target Clippy also passed for engine-slice with crash-test-seams and test-support, and separately without defaults with sqlite, presentation or neither. |
| `cargo test --locked -p engine-slice --features crash-test-seams,test-support --test cli_corpus` | 0 | 30 passed. |
| Both heavy g1 Cargo invocations in [engine CI](../.github/workflows/engine-ci.yml), including doctests | 0 | macOS 1,329 passed, 80 ignored, 72 result lines. Three added cases cover importer rejection and fidelity, the editor lifecycle and the static box. Hosted platform confirmation remains separate. |

The original three device legs in this historical result logged zero validation
warnings and errors. The
editor test drives the import form, inspector, save, assignment, Play,
pause, step, stop and reopen through hub handlers. It pins the document
and full report hashes for CI. The UI-created box and CLI-named Player
have different names and therefore different scene identities. The
remaining work at that revision included hosted cross-platform confirmation,
the depth discrepancy and listening review. No threshold was changed.

### Editor and shadow verification

**Owner-reported device result.** The independent review of `5ceaf01b`
lacked raw M1 logs and per-texel samples. The reported recovery below has
no independent physical sign-off. The original failure above remains part
of the record.

2026-12-31 UTC, Apple M1, debug builds. The owner-reported rows below used
three Cargo jobs; they are historical diagnostic evidence, not compliance with
the §6 two-job baseline runbook or the current reproduction protocol. The baseline
`b052c84b` (tree `2682b8d892052c671dc532103fa55c4e1d971c8e`) reproduced the
failure with `pusher_device shadow` above, exit 101. There were 89 failures
in 152 comparisons, with the same worst texel at (442, 528).

The following local results were reported for commit `839775ce75a89622e5278fd3830e7d17cd72ec95`,
tree `710a9cf0542450fd42b7867c94b80a9577c9f9a2`. The [decision record](engineering-excellence/DECISIONS.md#pusher-editing-and-shadow-depth)
explains the editor history and rendering changes. The fixture, raycaster,
coverage requirement and 3×10⁻⁷ tolerance are unchanged.

| Command or workload | Exit | Result |
| --- | --- | --- |
| [CLI sequence](#reproduce-from-the-command-line) including both foundation checks and both byte comparisons | 0 | Both traces retain SHA-256 `fd5fa4339f89af6e8ff2c21bd057425a117102e0d022ec416351822c85a7121e`. |
| [M1 build and the original three device commands](#m1-checks) | 0 each | Room presented two 800×500 frames, one impact, CoreAudio active, zero refused cues. Color compared 57,600 pixels with maximum error 1/255. Shadow moved 76 texels on each side. The owner reported a maximum error of 2.38×10⁻⁷ across 152 comparisons. Two further `pusher_device shadow` runs repeated those results, both exit 0. Zero validation warnings or errors. The current script adds a fourth, separate `populated-shadow` leg documented below. |
| `cargo test --locked -p engine-wgslc -p engine-renderer` | 0 | 543 passed, 14 ignored. All 22 SPIR-V pins passed. The corpus now covers 50 files and 44 entry points. |
| `spirv-val --target-env vulkan1.1 "$file"` for each generated module in the device build | 0 each | 22 modules validated, including the new world entry. |
| `cargo test --locked -p engine-slice --features crash-test-seams,test-support --test cli_corpus --test render_shadows` | 0 | 35 passed, four ignored. |
| `cargo fmt --all -- --check`, then `cargo clippy --locked --workspace --all-targets -- -D warnings` | 0 each | Strict all-target Clippy also passed for `-p engine-slice` with `--features crash-test-seams,test-support` and separately with `--no-default-features` alone, with `--features sqlite` and with `--features presentation`. |
| `bash scripts/dep-census.sh` | 0 | 4/4/0/12/18. |
| `cargo test --locked -p engine-slice --lib` | 0 | 840 passed, three ignored. |
| `bash scripts/ci-count-gate-selftest.sh` | 0 | All count gate cases passed. |
| Both heavy g1 Cargo commands in [engine CI](../.github/workflows/engine-ci.yml), including doctests | 0 each | 1,329 passed, 80 ignored, 72 result lines. |

The [hub tests](../crates/engine-slice/src/app/hub/battery.rs) compare the saved
document bytes through creation undo and redo, including a creation recovered
after reopening. They cover deselection before **G**, refusing a duplicate
without advancing the ID, and importing a different player after undo. They
also check missing and corrupt payloads, mixed inherited art, and the exact
preview limit with warm and cold caches. Hosted platforms and subjective
audio quality remain outside this local run.

### Local review candidate

The independent review of `5ceaf01b` requested changes. The previous
correction process was parked at count three with no technical reassessment.
Local exact-diff sessions subsequently reported closure of the earlier specified
findings in the sealed local review report. That report is custodial local
evidence, not fresh-root independent integration acceptance; at that review
point no owner acceptance or hosted verdict was claimed. The physical 3×10⁻⁷
and merge holds remain in force. The earlier hosted CI result applies only to
the reviewed commit.

**Push authorization update (2026-12-31 UTC).** The owner authorized committing
and pushing this branch to `origin` for hosted CI. Exact-head hosted results
are tracked by [PR #363](https://github.com/Willpatpost/PostRust/pull/363);
independent physical acceptance and merge holds are unchanged.

The [save and shader decisions](engineering-excellence/DECISIONS.md#pusher-review-corrections)
cover restoration, reference changes, instanced casters and input guards. The
local candidate addresses the independent `engine-persist` creation race with
bounded acquisition and explicit owner-directed manual recovery. The sealed
local stress records report 1,800 parallel and 100 sequential attempts with
zero failures; they are not a fresh-root reproduction in every review
environment. A later diagnostic also identified the dual lock/cleanup
error-contract issue. See the revised error chain, public bootstrap and
evidence limits in the
[creation-gate decision](engineering-excellence/DECISIONS.md#persist-race-creation-gate-and-manual-recovery).
The following commands use frozen source tree
`b23fb836b15185142da27997b6c9d105c7359ece`, based on
`5ceaf01bf74cfe55a1180f8989cca46d87e787f9`, before documentation edits. These
regenerated local runs used three Cargo jobs and sequential device legs. They
are historical diagnostic evidence, **not compliance with the two-job baseline
runbook or the current reproduction protocol above**. Device observations are
**regenerated local M1 evidence, not owner acceptance**.

The complete review patch includes
`crates/engine-renderer/tests/shadow_plane/mod.rs`; a tracked-only diff that
omits that new module is incomplete. The final source-plus-docs tree, complete
patch, and fresh-archive reproduction are recorded in the sealed manifest at
`/Users/willpatpost/.local/state/opencode/pusher-review-candidate/manifest.json`.
The manifest also records command exits, artifact hashes, failed drivers, and
custody limitations. The Git commit alone does not contain the raw local logs,
intermediate Git trees, or sealed review report. Independent verification of
those historical claims requires the sealed package and access to the cited Git
objects; hosted CI does not substitute for them. The exits below describe the
historical three-job diagnostic runs only, not resource-protocol compliance.

| Command or workload | Exit | Local result |
| --- | --- | --- |
| `cargo fmt --all -- --check` and strict workspace/feature Clippy | 0 each | Workspace all-target Clippy and all four engine-slice feature configurations passed. |
| `bash scripts/dep-census.sh` | 0 | 4/4/0/12/18. |
| `cargo test --locked -p engine-renderer -p engine-wgslc` | 0 | 543 passed, 14 ignored. All 22 digest pins and the typed-IR guard, off-grid snapping, returned-position, normal-transform and position-only checks passed. |
| `cargo test --locked -p engine-slice --lib` | 0 | 840 passed, three ignored, including direct/inherited restoration and transactional redo coverage. |
| SQLite-only `the_service_validates_edits_and_keeps_no_ops_honest` | 0 | The feature-independent reference/restoration checks passed. |
| `cargo test --locked -p engine-slice --features crash-test-seams,test-support --test cli_corpus --test render_shadows` | 0 | 35 passed, four ignored. |
| Heavy G1 / G2 / G3 | 0 each | 1,329/80/72, 109/14/16 and 260/7/20 passed/ignored/result lines; zero failed lines. |
| [Desktop and headless CLI sequence](#reproduce-from-the-command-line) | 0 | Identical foundation reports and identical replay traces with SHA-256 `fd5fa4339f89af6e8ff2c21bd057425a117102e0d022ec416351822c85a7121e`. |
| [Device build, room and color](#m1-checks) | 0 each | One impact, active CoreAudio, no refused cues, maximum color error 1/255, zero validation warnings or errors. |
| `POSTRUST_SHADOW_TEXELS=1 "$d/pusher_device" shadow` | 0 | 76 moved texels on both sides and 152 raw rows. Maximum error `2.384185791015625e-07`; zero validation warnings or errors. |
| `"$d/pusher_device" populated-shadow` | 0 | Transformed vehicles: 811 compared, zero mismatches, maximum error `1.79e-07`, 1,597 texels changed from rest. The older rest/walk regimes retained their existing `1e-5` tolerance and reported maximum `1.60e-06`; this is distinct from the Pusher `3e-7` hold. |
| `spirv-val --target-env vulkan1.1 "$file"` on each device build module | 0 each | 22 validated. |
| `bash scripts/ci-count-gate-selftest.sh` and `bash scripts/ci-docs-gate.sh` | 0 each | Count inventory and documentation checks passed. |

To retain per-texel evidence, use the [M1 setup](#m1-checks) and run
`POSTRUST_SHADOW_TEXELS=1 pusher_run "$d/pusher_device" shadow >"$d/shadow.log" 2>&1`.
Record the exit code and retain the full log. Each `texel` row contains X, Y,
pose, CPU bits and GPU bits. Interpret each eight-digit hexadecimal value as
an IEEE 754 binary32 bit pattern. Compare both poses at each coordinate.

In the sealed local evidence, the same command on a logging-only variant of
`5ceaf01b` (tree `08bc53384e49d62dd8a530643dac3a3f4872bb55`, exit 0) produced
bit-identical rows for all 152 comparisons. The packaged standalone checker
recomputed maximum error `2.384185791015625e-07` for both logs and rejected a
flipped-bit negative control with exit 1. These claims require the packaged
logs, checker, and cited Git object; hosted CI did not independently regenerate
them. Earlier aggregate logs cannot supply individual samples retroactively.
No tolerance or pinned rest/walk fixture changed.

For code head `c97f7efe0d0a1d71dd671d7aef63b3d7a80786e6`, hosted `engine-ci`
run `52901704234` completed successfully with 28/28 checks, including all 25
required contexts, and PR #363 reported `clean`. That result is hosted CI only,
not independent source review, physical acceptance, integration acceptance, or
merge approval. Exact-head results for every later fix or documentation head
remain tracked by PR #363. Subjective listening review, sustained thermal/power
qualification and independent physical acceptance remain open. Only one
physical storage device is available, so the second custody copy is same-device
backup, **not independent failure-domain protection**. Original Astra raw-log
custody is NOT ASSESSED; the baseline and candidate evidence here was
regenerated locally.

## Architecture milestone M1 graphics comparison

Use [resource limits](#resource-limits) and [M1 checks](#m1-checks) above.
Run the shadow device command with raw samples enabled. Keep the device
exit and the verifier exit separately. The verifier pins the CPU-selected
coordinates, both poses and the original 3 × 10⁻⁷ threshold.

```bash
export POSTRUST_SHADOW_TEXELS=1
pusher_run "$d/pusher_device" shadow >"$d/shadow.log" 2>&1
python3 scripts/check-pusher-graphics.py --depth "$d/shadow.log" --csv "$d/depths.csv"
pusher_run cargo build --locked -p engine-slice --features test-support --example night_market
cp "$CARGO_TARGET_DIR/debug/examples/night_market" "$d/"
pusher_run "$d/night_market" --new-marquee "$d/project"
for mode in flat cull indexed flat2 cull2; do
  opts=(--marquee --compact-road --smooth)
  case "$mode" in
    cull*) opts+=(--cull) ;;
    indexed) opts+=(--indexed) ;;
  esac
  pusher_run "$d/night_market" "${opts[@]}" --capture-rain "$d/project" "$d/$mode"
done
python3 scripts/check-pusher-graphics.py --views "$d/flat" "$d/flat2"
python3 scripts/check-pusher-graphics.py --views "$d/cull" "$d/cull2"
```

Then run each cross-mode comparison separately, retaining failures.
`python3 scripts/check-pusher-graphics.py --views LEFT RIGHT` requires
14 complete 1280 × 720 PPMs and compares every RGB byte. The first reported
coordinate is zero-based from the top left. All three comparisons must
match for equivalence. They isolate indexing from visibility planning.

### M1 Linux graphics evidence

The Linux workflow runs `bash scripts/ci-pusher-graphics.sh` with software
Vulkan. Each device invocation starts a separate process. The shadow check
validates every rest and push depth in both maps and requires the same 76
moving coordinates on CPU and GPU. The original 152 comparisons and
3 × 10⁻⁷ absolute limit still apply. The separate verifier checks the
coordinate and pose digest, validation counts and rounded maximum against
the raw samples. Give `--csv` a fresh destination for each run.

Download **pusher-graphics-lavapipe** even when the step fails. From the
unpacked directory run `sha256sum -c SHA256SUMS`. Check the source SHA
and the actual checkout commit and tree in `manifest.txt` before attributing
a result to a revision. A PR checkout can be a synthetic merge. Require
zero exits for color, shadow and verification separately. Inspect the raw
logs and `depths.csv` for both bit patterns, decoded values and absolute
error at each pose. An incomplete run may have only partial logs. A CSV
alone cannot establish a pass.

The street step compares the 14 named views in order from embedded flat
to saved flat, saved indexed and saved culled. It also retains the direct
directory comparison between embedded flat and saved culled. A mismatch
reports the view and first differing RGB pixel. Software Vulkan cannot
clear the physical Apple M1 depth or merge holds.

### Local graphics observations

On the M0 binaries (tree `502c0375c90ac05fe2cce2f815ea93e9e48c61ca`),
Apple M1, 8 GiB, macOS 27.3.1, debug with validation, MoltenVK
`583db6b034852823ad40c0c80fe0f5f145bd55b031310d356c29d685efe8d61c`,
the above device commands and within-mode comparisons exited 0.
The separate color and populated-shadow commands also exited 0.
The raw Pusher comparison found 152 values, maximum absolute difference
2.384185791015625 × 10⁻⁷ at (447, 527), push pose. This new local device
run cannot establish independent acceptance or recover the historic log.

| LEFT | RIGHT | Exit | Different views |
| --- | --- | --- | --- |
| flat | indexed | 1 | 10/14 |
| indexed | cull | 1 | 2/14 (Hachi and Lamps) |
| flat | cull | 1 | 10/14 |

The identical repeated captures isolate a repeatable difference on this
device. Dry Arrival already differs without wet reflections. Indexing alone
reproduces a difference. Do not attribute every discrepancy to frustum
rejection. Preserve the flat reference and exact comparison during diagnosis.

### M1 local test record

On the same Mac, tree `2699ba72fd8bd70db70493595801e1330dbf6b26`,
build both examples with `cargo build --locked -p engine-slice --features test-support --example pusher_device --example night_market`
(exit 0). The shadow, color and populated-shadow commands and the depth
verifier exited 0 again. The maximum of 152 differences was unchanged.
The [desktop and SQLite replay comparison](engineering-excellence/PROGRAM-REGISTER.md#reproduction-and-holds)
also exited 0. Running `pusher_device room` on the same authored input
as the replay test (before tampering) exited 0 with CoreAudio active, two
frames, one impact, no refused cues and no validation warnings or errors.
This only checks the reported events. Human listening remains outstanding.

Using the M0 project, the three capture commands above exited 0 on this
build both normally and with `MVK_CONFIG_FAST_MATH_ENABLED=0` in the
process environment. In both runs the flat-to-indexed and flat-to-cull
comparisons each exited 1 with 10/14 differing views. For example, in the
ordinary flat-to-cull comparison the first difference in `arcade.ppm`
is at (846, 380), RGB `220c17` versus `210c17`. These observations do
not establish the driver setting's effect or the cause of the discrepancy.

Use the resource wrapper for each command below. The second tree
`61ad5e92cd96698cdf4ad258763f386ec282d697` includes the CI count
self-test update. Both are intermediate trees with reconstruction patches
against M0 in the local evidence archive. The final feature-aware Clippy
configuration and documentation are separate from these runs.

| Tree | Command | Exit | Passed | Ignored |
| --- | --- | --- | --- | --- |
| `2699ba72` | `cargo test --locked -p engine-slice --features crash-test-seams,test-support --test cli_corpus --test pp_b1_backup --test render_shadows --test render_skin_admission --test collision_authoring --test v2w_f4_bound_lifecycle -- --test-threads=2` | 0 | 100 | 6 |
| `61ad5e92` | `cargo test --locked -p engine-slice --no-default-features --features sqlite,crash-test-seams,test-support --test v2w_f4_bound_lifecycle -- --test-threads=2` | 0 | 20 | 0 |
| `61ad5e92` | `cargo test --locked -p engine-slice --lib` | 0 | 840 | 3 |

The ignored cases have their own prerequisites. Neither these counts nor
the device commands above clear the complete hardware matrix.

### M1 filtered-panel correction

The [packing decision](engineering-excellence/DECISIONS.md#m1-filtered-quad-packing)
records the isolated device failure and the extra vertex per trilinear
pair. Keep the historical failures above. The following is a new local
comparison with the original physical Apple M1 debug captures from
`8a7d5f3d` (tree `ae6cb87190671dc14ac4c5fd0053d21297a77b4e`).

On tree `f2cbfae91b80d4ca9a5819143e68f77b017222bf`, repeat the
[three capture commands](#architecture-milestone-m1-graphics-comparison)
on that same project with fresh destinations (exit 0 each).
Run `python3 scripts/check-pusher-graphics.py --views LEFT RIGHT`
for each row using the saved pre-change flat images as the reference.
The count covers every RGB byte in 14 separate 1280 × 720 images.

| LEFT | RIGHT | Exit | Different views |
| --- | --- | --- | --- |
| Original flat | New flat | 0 | 0/14 |
| Original flat | New indexed | 0 | 0/14 |
| Original flat | New culled | 0 | 0/14 |
| New indexed | New culled | 0 | 0/14 |

The capture logs report 70,734 triangles with 11 materials in each case.
The filtered fix changes indexed vertex payload from 4,559,232 to
4,707,552 bytes. Indices remain 848,808 bytes. The flat vertex payload
is 6,790,464 bytes. No frame-time or general device guarantee follows
from this test. Keep independent review and the separate Pusher shadow
acceptance pending.

### M1 interruption and retention checks

The [recovery test](../crates/engine-slice/tests/cli_corpus/pusher_recovery.rs)
closes each disposable source before starting a child. An exit code of
86 marks a selected interruption without running Rust destructors. These
controls require `crash-test-seams`. Run the parent through Cargo. Never
arm a child against a real project.

| Child exits | Required state on reopen |
| --- | --- |
| Immediately before asset rename | No file at the skin identity. Previous document and head. |
| After rename or before scene append | Complete skin file. Previous document and head. |
| After accepted append, before or after the caller sees success | Complete skin and new head. Repeating the import preserves that head. |
| Either side of manifest publication | Refuse a set without its manifest. Verify the complete set after removing the original project. |
| Before or after the first restore asset rename | Both pair files are empty claims. Only the first staged or published asset has bytes. |
| Before or after copying the database | All three assets have their exact original bytes. Only the second case has the captured database. The journal claim is empty. |
| Before or after final restore directory sync | The database and journal match the capture. The post-sync case must reopen and reproduce the replay. |

The parent checks every claim before and after a refused retry at each
restore interruption. It moves each interrupted project aside and retries
at the same logical root. The final uninterrupted child also checks undo,
redo and a new save. Use an offline disposable destination for all cases.

The removal of the only object using the static art now precedes 127
player moves. The restored project must undo all 128 edits, verify the
oldest object's asset and redo back to identical scene and replay bytes.
One further move in a separate restore evicts that asset from the backup
inventory while leaving its file alone. This test grants no authority
to delete unreachable files.

The [SQLite reclamation test](../crates/engine-slice/tests/pp_b3_reclaim.rs)
pins a read transaction before checkpoint reclamation. It checks the same
record and content identities through the old and new snapshots. After
release the original connection must observe the retirement too.

Use the monitored wrapper. Both local intermediate trees below have
patches against `bf6120b8` in the review archive.

| Tree | Command | Exit | Result |
| --- | --- | --- | --- |
| `ef7cde106ef0ffd68eb3eec19b6055de4ac19136` | `cargo test --locked -p engine-slice --features crash-test-seams,test-support --test pp_b3_reclaim --test cli_corpus --test pp_b1_backup -- --test-threads=2` | 0 | Retention and reader changes, 30 + 34 + 34 passed, 0 ignored |
| `4a7ab007d2b35b102c995ee451df4b12cf7ceac8` | `cargo test --locked -p engine-slice --features crash-test-seams,test-support --test cli_corpus the_joint_acceptance_oracle -- --nocapture` | 0 | Expanded import, backup, restore and retention case passed |

Process exit and concurrent visibility cannot establish power-loss
durability, sustained disk recovery or permission to use valuable data.

### M1 Play and swapchain replacement

The [room diagnostic](../crates/engine-slice/src/app/hub/pusher_device.rs)
still writes only the original two poses. At tick 55 it holds the player,
crate, animation and simulation fixed. It forces an out-of-date acquire
at the original extent, resizes to 803 × 503 and restores the original
extent. Each replacement must recreate the swapchain and present a
nonempty first frame with one player draw. Verify actual drawable pixels
on scaled displays. A drawable with even dimensions cannot prove this
odd-extent case. Each replacement checks the complete shadow map bitwise.
Both original-size replacements also check the color bytes. A synthetic
acquire failure does not exercise a real presentation failure.

On the same Apple M1 setup, intermediate tree
`32255a69edc65a83141ede11a43391ee70ad2c28` (patch against `5297d46b`),
run these through the [monitored setup](#resource-limits). Use the
[disposable room and library setup](#m1-checks).

| Command | Exit | Local result |
| --- | --- | --- |
| `cargo test --locked -p engine-slice --lib -- pusher_import_place_play_stop_reopen_and_replay app::play::tests:: --test-threads=2` | 0 | 25 passed, including pause, step, outstanding ticks, grouped trace comparison and tick horizon |
| `cargo build --locked -p engine-slice --example pusher_device --features test-support` | 0 | Debug build |
| `"$d/pusher_device" room "$r" "$d/new-room"` | 0 | Five frames, three replacements, one impact, zero refused cues and zero validation warnings or errors |
| `cmp "$base/tick-$tick.ppm" "$d/new-room/tick-$tick.ppm"` for ticks 0 and 55 | 0 each | Both original-size captures identical to the local `8a7d5f3d` baseline |

The trace comparison enables recording only in a bounded test session.
Live preview continues with recording off. The ten-tick case executes
eight ticks, retains two through a paused single step, then drains both
on a zero-time frame after resuming. An eleven-tick script independently
specifies the direction changes and jump. Compare the player fingerprint,
authoritative readout, crate state and pose bytes.

### M1 focus recovery

Focus and minimization are independent. The shell discards new key presses
and relative motion while either condition blocks input, even before the
hub releases capture. A restore alone cannot undo focus loss. A focus gain
alone cannot undo minimization. Fresh input after both recover can enter
the same poll. Play also checks that the shell accepted a key before
acting on a raw shortcut.

Use the [monitored setup](#resource-limits) for these synthetic regressions.
Record the tree, separate exits and logs. Physical checks remain open.

```bash
pusher_run cargo test --locked -p engine-shell --test input_dispatch focus_regain_requires_a_fresh_press -- --exact
pusher_run cargo test --locked -p engine-slice --lib the_authoring_state_survives_play_pause_step_and_stop
```

For the physical check, hold forward and move the mouse during Play.
Switch away, release the key outside the window and return. Repeat with
minimize and restore. Check for a stationary view after releasing input,
no queued jump or pause, and responsive fresh movement. Verify that
pausing releases the pointer and resuming captures it again. Record the
OS, window system, input device and observed capture transitions.

## M2 movement and controls

The first M2 change starts from `3b6f325f` (tree
`0d6c17f90fa201fbaacf321359bf8fb82741950b`). The owner authorized M2
after the M1 implementation pass. This part depends on CPU characterization
of Play and replay. It leaves hardware validation and independent review
open and makes no decision on the physical depth or merge holds.

| Consumer | Policy |
| --- | --- |
| Project Play, saved services and CLI | Shared 60 Hz movement and zero step height. Room dynamics use the same gravity and tick duration. |
| Street | Same base, with step height set to curb height plus 0.03 m. |
| Pusher and replay | Pose seconds, replay headers and checkpoint cadence use the movement rate. Preserve existing encodings and rejection of other checkpoint rates. |
| Player demo | Existing public imports re-export the shared values, configuration and interactive mapper. |
| Gatehouse, combat and encounter | Gatehouse overrides step height to 0.55 m. Combat and encounter keep consuming that configuration. |
| Campaign | `SimConfig` owns the default 10 Hz schedule and its own accumulator. |

The existing `sim_determinism` equal-tick case now also advances three
independent clocks over 100 ms. Expect one campaign tick at 10 Hz and
three at 30 Hz, six project ticks in both cases, and two ticks for a
separate player configured at 20 Hz. Use CI's movement, Play, replay,
checkpoint, street and CLI fixtures to check compatibility. Keep the
original fingerprint and byte pins. No new runtime result is claimed here.

### M2 presentation ownership inventory

At `02d4c9a9` (tree `f99ad92ca2da54ba981e106c945c5aa4bdc9be59`),
`git grep -nE '(ShellApp|Renderer)::new[[:alnum:]_]*\(' 02d4c9a9 -- crates/engine-slice/src crates/engine-slice/examples`
exited 0. The following rows group the direct calls by responsibility.
Paths are relative to `crates/engine-slice`.

| Route | Owners and constraints |
| --- | --- |
| Supported desktop | `src/app/hub/run.rs` owns the shell, renderer and editor loop. Project CLI and headless replay require neither constructor. |
| Mode-specific loops | `src/{render,player,playable,combat,encounter,corner,garage}_demo.rs` and `src/persist_demo/presentation.rs` each acquire one shell and one renderer. Preserve mode settings and the persistence loop's ownership of its session. |
| Window and soak | `src/window_demo.rs` has two shell-only paths. Neither needs a renderer. |
| Measurements | `src/census/composition.rs` and `src/encounter_benchmark.rs` each have one pair. Preserve timing boundaries and measured work. |
| Device checks | `src/app/hub/pusher_device.rs` and `examples/night_market/packing.rs` each have one pair. Standalone device batteries under `tests/` retain direct native access. |
| Night Market | `examples/night_market/main.rs` supplies post filters at renderer creation. |

The editor preview, garage and corner share the bias in `src/lighting.rs`.
The preview test compares the original f32 bit patterns. Scene bounds,
shader code and physical acceptance criteria stay unchanged.

Linux CI runs `python3 scripts/check-slice-ownership.py` alongside the
dependency census. It checks presentation dependencies in four Cargo
configurations, direct demo references in product modules and the named
constructor sites. The gatehouse behavior replay is a demo fixture. The
controls test intentionally exercises encounter remapping. Review aliases,
macros and indirect imports separately. When extracting shared lifetime
management, update the constructor list in the same reviewed change.

### M2 presentation migration

The inventory above describes the pre-migration baseline. Production
window and renderer construction now lives in
[`presentation.rs`](../crates/engine-slice/src/presentation.rs).
Window and soak runs stop after shell creation. The desktop and each
graphical mode still choose their own settings and drive their own loops.
The [lifetime decision](engineering-excellence/DECISIONS.md#m2-presentation-lifetime)
records the shutdown order and error contract.

| Startup path | Behavior to verify in CI |
| --- | --- |
| Hub and Pusher check | No initial relative capture. A failed loop still closes the project. The room check keeps validation on. |
| Render and graphical persistence | Capture before renderer startup. The evidence collector starts after the renderer and before campaign open. |
| Player and gatehouse | Load bindings before capture. Only the player includes the original demo geometry. |
| Combat and encounter | Prepare controls and audio before creating graphics. Missing audio keeps the silent status. |
| Corner and garage | Attach authored content after renderer creation. Corner free-look retains its own capture decision. |
| Benchmark and census | Create outside timed loops. Keep requested extents, validation, warmups and measurement order. |

The public `corner_renderer_at` census helper still transfers both owned
resources to direct device tests. Callers must release the renderer before
the window. The composition run retains the scoped owner. Standalone
Night Market and native integration tests continue to construct their own
devices. The source census is a review aid for direct calls.

### M2 checked Play derivation

The [startup decision](engineering-excellence/DECISIONS.md#m2-checked-play-startup)
covers selection, transforms, asset provenance, collision admission and
the checked viewport snapshot. Refusals return to the editor. The tests
for unchecked legacy sessions continue to exercise their fallback path.

The service isolation battery emits `PLAY_START` rows for 8, 32 and 64
children. Compare siblings with a chain of the same size, then compare a
shared visual definition with repeated direct references to one visual
asset. These art cases measure classification without disk reads for
collider verification. Each row collects 101 checked starts after warmup,
reports median and p99 nanoseconds, and counts allocations and requested
bytes in a separate start. Writes, result comparison and session drop
are outside the timer. Collider coordinates are compared by bit pattern
to the legacy translation-only derivation.

To collect results within the resource controls above, use
`cargo test --locked -p engine-slice --lib the_service_derives_an_isolated_play_instance -- --nocapture`.
Retain the tree, output and exit status. The [local verification](#m2d-verification-candidate) includes the
headless run. A cache decision still requires an isolated comparison.

### M2 tick comparisons

The [paired tick decision](engineering-excellence/DECISIONS.md#m2-paired-play-tick)
keeps the input buffer in the driver. The scripted replay battery checks
buffered look and jump across a three-tick frame. The Pusher schedule
comparison also checks packed poses, impact counts and catch-up debt.

The healthy case in `pp_b4_orchestrated` compares the Stage 4 fingerprint
and clock with a separately scheduled simulation. The reference reaches
tick 150 through 140 headless ticks, eight elapsed-time ticks and a
two-tick debt drain. The comparison spans deactivation, confirmation,
reactivation, snapshot recovery and the next crossing. Fault cases cover
retry after a journal refusal, stale publication and an uncertain worker
outcome. The latter requires `test-support`. Local results follow.

### M2D verification candidate

The [starting run](https://github.com/Willpatpost/PostRust/actions/runs/53205895833)
on `cbe1cc8474f1fe25015622bed5a190ab977104c8` (tree
`5503a8af8d28540f95e5c4c3193c1e752b0e9ca0`) failed in Play and campaign
recovery. Both commands below exited 101 locally on that tree. Both
exited 0 on test-only tree `bb4838bea966460a8eeb67588e522fd88796101b`,
before the two status files changed.

```bash
cargo test --locked -p engine-slice --lib app::play::tests::the_scripted_surface_replays_the_same_input_identically -- --exact
cargo test --locked -p engine-slice --test pp_b4_orchestrated a_journal_failure_prevents_the_clock_advance -- --exact
```

- Both input paths yield yaw 0.1875. The negative control compares pitch
  and keeps the separate jump-height check.
- Running the recovery command with `--nocapture` appended exited 0.
  At tick 150 the original, directly restored, scheduled and published
  snapshots matched (Stage 4 `16207153026214821683`, 220,438 bytes).
  Earlier region transitions completed before the journal refusal. The
  live state after refusal and the recovered state matched in clock,
  lane, held, spatial, region and Stage 4 fingerprints, serialized bytes
  and content identity. The epoch-2 covering held the same 216,046
  bytes (Stage 4 `7503401195280620056`, object
  `921c4142c8d47b2865af4f03a5d99abefea4e1684a578fcf170dbbf7a26768d2`).
  There were zero committed journal transactions. After retry the test
  again compares with the uninterrupted schedule.

#### Local verification

The following rows refer to the same test-only tree on macOS arm64,
using two Cargo jobs, incremental compilation off and a dedicated
home-volume target. Step names refer to the executable commands in
[engine-ci.yml](../.github/workflows/engine-ci.yml), executed with
`bash -e` and the workflow's pipefail setting.

| Command or workflow step | Exit | Observed result |
| --- | --- | --- |
| Tests (heavy shard g1), lines 2798–3539 | 0 | 1,329 passed, 80 ignored, 72 result lines |
| Input-math protocol legs, lines 3557–3561 | 0 | Six protocol records |
| Tests (heavy shard g2), lines 3599–3614 | 0 | 109 passed, 14 ignored, 16 result lines including 26 passing tests in `pp_b4_orchestrated` |
| Local-only slice integration tier, lines 1573–1578 | 0 | Database refusal passed |
| Headless composition gate, lines 1596–1620, with `RUST_TEST_NOCAPTURE=1` | 0 | 447 passed, two ignored, desktop parity and Pusher verification passed |
| Clippy on the headless composition, lines 1636–1637 | 0 | SQLite without presentation |
| `cargo fmt --all -- --check` | 0 | Formatting |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | 0 | Workspace lint |
| `cargo test --locked --workspace --lib` | 0 | 2,773 passed, six ignored |
| `cargo test --locked --workspace --bins --test '*' --examples` | 101 | SDL aborted in `input_dispatch` on the video thread assertion |
| macOS engine-shell integration, lines 2536–2569 | 0 | One process per test, 29 passed, one ignored |
| `cargo test --locked --workspace --exclude engine-shell --bins --test '*' --examples` | 0 | 1,219 passed, 116 ignored |
| `cargo test --locked --workspace --doc` | 0 | One passed |

The last two integration runs split the workspace at the macOS SDL
process boundary. The shell's ignored test is the 60-second soak.
The headless log includes all 12 `PLAY_START` rows. They were collected
during a test suite and do not establish a performance budget.

The candidate changes two tests and two status files. Count pins,
production behavior, dependencies, public APIs and save formats are
unchanged. Use [PR #363 checks](https://github.com/Willpatpost/PostRust/pull/363/checks)
and the [engine-ci runs](https://github.com/Willpatpost/PostRust/actions/workflows/engine-ci.yml?query=branch%3Amvp%2Fpusher-integration+event%3Apull_request).
Match the run to the candidate SHA. From the candidate checkout use
`git rev-parse HEAD 'HEAD^{tree}'` and
`gh run list --workflow engine-ci.yml --event pull_request --commit "$(git rev-parse HEAD)" --json databaseId,headSha,status,conclusion,url`.
The hosted run ID and final tree belong in the separate post-push
evidence. Physical, independent-review, valuable-data, distribution and
merge holds remain in force.
