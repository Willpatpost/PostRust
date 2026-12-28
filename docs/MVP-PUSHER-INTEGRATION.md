# MVP pusher integration and M1 baseline

> **Status: ACTIVE PLAN / ORCHESTRATOR HANDOFF.** This document records the
> implementation sequence and evidence requirements. It is not a claim that the
> MVP or the integrated game slice is complete.

## 1. Baseline and authority

- **Work branch:** `mvp/pusher-integration`.
- **Baseline commit:** `0c7e6c72ac710c649bb766569095e48bc15e4556`.
- **Baseline tree:** `3f6eca58553ce08f0dcc525ecb95a1d8c948b797`.
- **Baseline authority:** `origin/main` at the time the branch was created.
- **Implementation authority:** the owner will dispatch an orchestrator. Every
  implementer, reviewer, and debugger must read [the engineering law](../AGENTS.md)
  and this plan before changing files.
- **Plan date:** 2026-12-28, Eastern Standard Time.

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
- The latest Marquee record retains an open MoltenVK flat-versus-culled capture
  divergence: 10 of 14 views differed.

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
- Change only `POSTRUST_REPO` below to the path of an existing clone on the Mac.
  The script creates a fresh detached worktree at `origin/main` and writes all
  evidence outside that worktree.

### Copy-paste script

Save the following as `m1-baseline.sh`, edit `POSTRUST_REPO`, then run
`bash m1-baseline.sh`. The script uses Bash 3.2-compatible constructs available
on macOS.

```bash
#!/usr/bin/env bash

# Change this one line to an existing clone on the Mac.
export POSTRUST_REPO="$HOME/PostRust"
export POSTRUST_BASE="$HOME/postrust-m1-baseline-$(date +%Y%m%d-%H%M%S)"
export POSTRUST_EVIDENCE="$HOME/postrust-m1-evidence-$(date +%Y%m%d-%H%M%S)"
export CARGO_BUILD_JOBS=2
export CARGO_INCREMENTAL=0

mkdir -p "$POSTRUST_EVIDENCE" || exit 1
export POSTRUST_LOG="$POSTRUST_EVIDENCE/commands.log"
failures=0

run() {
  command_name="$1"
  shift
  {
    printf '\n>>> %s\n' "$command_name"
    printf 'COMMAND'
    printf ' %q' "$@"
    printf '\n'
  } | tee -a "$POSTRUST_LOG"
  "$@" 2>&1 | tee -a "$POSTRUST_LOG"
  rc=${PIPESTATUS[0]}
  printf 'EXIT=%d COMMAND=%s\n' "$rc" "$command_name" | tee -a "$POSTRUST_LOG"
  if [ "$rc" -ne 0 ]; then
    failures=$((failures + 1))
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
run target/release/engine-slice --fingerprint-selftest
run target/release/engine-slice --sim --ticks 300

# Graphical checks require the documented MoltenVK ICD.
export VK_DRIVER_FILES=/usr/local/share/vulkan/icd.d/MoltenVK_icd.json
if [ -f "$VK_DRIVER_FILES" ]; then
  run printenv VK_DRIVER_FILES
  run cargo test --locked --release -p engine-slice --example night_market
  market=target/release/examples/night_market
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
run du -sh "$POSTRUST_BASE" "$POSTRUST_EVIDENCE"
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
/usr/bin/time -l target/release/examples/night_market \
  --marquee --compact-road --cull --smooth --bench-rain-size 2560 1600
```

That command is a **future interface requirement**, not a command supported by
the baseline binary.

## 7. Evidence to return to the orchestrator

Return the complete evidence directory, especially:

- `commands.log` with every command and exit status.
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
