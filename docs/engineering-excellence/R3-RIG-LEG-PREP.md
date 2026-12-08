# R3 RIG-LEG PREP — the M5 distribution gate's owner-rig checklist

**Status:** the dec2 R3 prep lane's docs artifact (branch `ee/dec2-r3-prep`,
dispatched by the relay lead under the standing overnight GO, lease epoch 53).
This file PREPARES the owner's two physical legs of the M5 distribution gate —
the clean-Windows walkthrough and the two semaphore-replacement branches on
the physical GPU — and records what the lane's POD-SIDE legs already verified
at the settled head. It is a checklist, not evidence of a passed gate:
**nothing here closes the M5 gate, and this lane never merges** (the lead
merges on 20/20 CI; distribution itself stays the §4 hard stop).

**Register row:** `dec2consolidated.md` §5 R3 (`:477`–`:479`): "Clean-Windows
walkthrough on the exact release tree; headless replay/sample checks; both
semaphore-replacement branches on the physical GPU; first-run sample authoring
only after the gate (CD-06)." The campaign log's R3 row
(`dec2campaign.md` `:32`) splits the lane exactly as this doc does: the
headless replay/sample checks are the pod's (verified below); the walkthrough
and the GPU branches are the owner-rig's (prepared below).

**Verification base:** `39a22c2` (the settled post-wave head, main at lane
start; worktree `/home/coder/PostRust-worktrees/dec2-r3prep`, clean, zero
source changes — every gate below ran at that tree). The Windows alpha's
DEFINITION stays pinned at `5c9d9d9` (`ALPHA-PORTABLE.md` `:13`–`:16`, the
pp1l §2 amendment); the walkthrough's "exact release tree" is whichever head
the owner rules at gate time (the pp chain's composed merge is the expected
candidate) — the recipe below is tree-parametric and names the record step
that freezes the ruling.

---

## 0. What this lane verified at `39a22c2` (the pod-side legs — DONE)

The M5 gate's headless replay/sample checks, run headless
(`--no-default-features --features sqlite`, the E10 composition) at the
settled head. Full evidence: the lane report
(`~/postrust-logs/review-campaign/reports/dec2-r3prep-39a22c2.md`) and the
raw logs (`/tmp/opencode/r3prep-*.log`, the campaign logs dir per the relay's
standing rule) — both dead paths from the previous pod; the tables below are
the surviving in-tree record. Every command exited 0; **no pin moved**.

| Check | Command (CI-verbatim where CI runs it) | Exit | Result |
|---|---|---:|---|
| E10 headless check | `cargo check -p engine-slice --no-default-features --features sqlite` | 0 | clean |
| E10 headless graph | `cargo tree -p engine-slice -e no-dev --no-default-features --features sqlite` + the CI grep | 0 | `HEADLESS_GRAPH=CLEAN` (no sdl3/ash/vulkan/naga/wayland/cmake-rs/engine-renderer/engine-shell) |
| E10 headless battery | `cargo test -p engine-slice --no-default-features --features sqlite --lib --bins --test presentation_feature --test headless_surface` | 0 | **lib 134/0** (the pin), main 12/0, headless_surface 5/0, presentation_feature 2/0 |
| E10 fingerprint parity | headless `--fingerprint-selftest` vs default | 0 | byte-identical, `engine=6504123a47cab66f` / `state=937bd3b6f56f07e0` |
| SHELL-15 headless clippy | `cargo clippy -p engine-slice --no-default-features --features sqlite --all-targets -- -D warnings` | 0 | clean |
| Replay fixture (headless) | `cargo test -p engine-slice --no-default-features --features sqlite --test replay_fixture` | 0 | 4/0 — the live checkpoint table prints and matches `PINNED_CHECKPOINTS` (`replay_fixture.rs:200`) through tick 210 |
| Sample identity (headless) | `cargo test -p engine-slice --no-default-features --features sqlite --test sample_alpha` | 0 | 1/0 — the headless-clean identity pin (`sample_alpha.rs:293`): file 2056 B, content hash `ddc12a3b…`, admitted-mesh identity `0f1fdfa6…` |
| Headless sibling demos | `--playable-headless`, `--combat-headless`, `--combat-failure-headless`, `--encounter-headless`, `--encounter-failure-headless`, `--encounter-wave-headless`, `--encounter-wave-failure-headless` | 0 | all exit 0, every double-run byte-IDENTICAL; outputs match the tree's pinned literals (`combat_world.rs:225` `e134e82fe6aea0b1`; `encounter_world.rs:693`/`:697` `5c2fb1529ab9b403` / `ba3d8b535353342c`) |
| corner in the headless build | `--corner` | 1 | the typed feature refusal (the E10 surface contract, pinned by `headless_surface.rs`'s refusal battery) — corner's authored content IS exercised headless through the lib battery's `corner_behavior`/`corner_routes` tests (inside the 134) |
| Bounded headless campaign | `--demo-persist <dir> --headless --ticks 3` | 0 | founded, closed clean (the journal-recovery replay path) |
| Graphical campaign form headless | `--demo-persist <dir>` (no `--headless`) | 1 | the typed `presentation` refusal directing to `--headless` |
| Fingerprint selftest (CI shape, double run) | `cargo run -q -p engine-slice -- --fingerprint-selftest` ×2 | 0 | both runs `engine=6504123a47cab66f` / `state=937bd3b6f56f07e0` — the standing pins hold EXACTLY |
| Save selftest (CI shape, double run) | `cargo run -q -p engine-slice -- --save-selftest` ×2 | 0 | both runs `save-len=1209` / `save-fnv=c6c1b46c7d21843b` — the standing pins hold EXACTLY |

FIRST-RUN.txt doc-truth spot checks (read-only, all verified at `39a22c2`):
the hub's button set New/Open/Recent/Settings/Guides/Quit
(`app/hub/view.rs:37`–`:79`); the project shortcuts S/C/P/I/Q
(`app/hub/view.rs:225`–`:262`); the play surface P pause / T "Step One Tick" /
Esc Stop / Q Quit (`app/hub/view.rs:282`–`:346`); movement WASD + Space jump +
Shift sprint + C camera toggle (`player_controls.rs:26`–`:33`,
`app/hub/run.rs:340`–`:341`); Ctrl+Z/Ctrl+Y undo/redo (`app/hub.rs:1154`–`:1155`);
the project files `store.db` / `journal.t1` (`app.rs:86`–`:87`); the per-user
preferences roots `%LOCALAPPDATA%\PostRust`, `~/.config/postrust`,
`~/Library/Application Support/PostRust` (`app/preferences.rs:145`–`:152`);
the relocated-copy refusal `journal-root/location-mismatch`
(`crossing.rs:3483`); the strict glTF subset — skins, animations, morph
targets, cameras, images, scene graphs all refuse typed (`app/gltf.rs:55`–`:60`).

**The replay surface the tree has TODAY** (the R3 gate language vs reality):
the M4 shareable deterministic bug-report fixture EXISTS and is headless-clean
(`tests/replay_fixture.rs` — `PlaySession::run_scripted` +
`PlaySession::fingerprint_hex`, the pinned checkpoint table, the two bite
controls, the sqlite-gated restart leg); the journal partial-replay machinery
(`engine-persist/src/envelope.rs`, `recovery.rs`) and the staging replay log
(`engine-renderer/src/vulkan/staging.rs`) are the persistence/renderer halves;
the R4 1a scripting-seam replay fixture is FUTURE work this lane did NOT
touch (its own register row, BLOCKED-ON-OWNER CD-11 adjacency). The gate's
"headless replay/sample checks" are therefore satisfied TODAY by the replay
fixture battery + the sample identity pin + the headless campaign replay —
all green above.

## 1. Owner leg 1 — the clean-Windows walkthrough (the exit demonstration)

The M5 exit demonstration (`EDITOR-ROADMAP.md:85`), in its ratified current
shape (the portable directory, §1e LAW — "install" = copy the directory; the
installer question is owner-gated post-alpha). The authoritative checklist is
`ALPHA-PORTABLE.md:221`–`:283` (items 1–7); this section is the R3-gate
cut of it — what to build, what to run, what evidence to capture.

### 1.1 What to build (on the rig, before the clean machine)

1. **Freeze the release tree.** Record `git rev-parse HEAD` FIRST — the
   walkthrough report is meaningless without it (the replay fixture's own
   recipe discipline). The expected candidate is the pp chain's composed
   merge head; the Windows alpha's recorded definition pin is `5c9d9d9`
   (`ALPHA-PORTABLE.md:13`–`:16`) — if the gate runs at a later head, the
   report says so explicitly and the delta is named.
2. `cargo build --release -p engine-slice` (exit 0; default features —
   `sqlite` + `presentation`, `crash-test-seams` stays OFF;
   `ALPHA-PORTABLE.md:146`–`:156`). No `--features` flag.
3. Assemble the alpha directory per `ALPHA-PORTABLE.md:158`–`:184`: the exe,
   `sample/crate-mesh.glb`, `sample/FIRST-RUN.txt` as `README.txt`, and
   `vcruntime140.dll` from the build machine's `System32` (Windows
   assemblies). NO sample-project step (the shipped default carries none —
   the 2026-12-02 ruling (a); see §3's gated list).
4. **Pre-flight the tree's own headless checks at the same head** (minutes,
   no GPU): the E10 battery, the replay fixture, and the sample identity pin
   (§0's commands) — the walkthrough's confidence that the tree it ships is
   the tree the pins describe.

### 1.2 What to run (on the clean Windows machine)

The machine: clean Windows 10/11, a Vulkan-capable GPU driver, no dev tools
(`ALPHA-PORTABLE.md:226`–`:228`, item 1). Then exactly FIRST-RUN.txt's flow —
the guide shipped in the directory IS the walkthrough script:

1. **First run**: run `engine-slice.exe` (double-click, no arguments). The
   project hub opens (New, Open, Recent, Settings, Guides, Quit). A missing
   runtime piece fails here, visibly — this step proves the shipped
   `vcruntime140.dll` and the driver's Vulkan loader on a machine that has
   neither dev tools nor anything else installed.
2. **The first project** (FIRST-RUN.txt "First run" step 2 + "Importing the
   mesh yourself"): New project → Import (`I`) → `crate-mesh.glb` → placed
   where the built-in crate was; then the authoring loop — select and move
   the crate (drag + the inspector's numeric X field), Save (`S`), Play
   (`P`) / move with WASD / jump / sprint / `C` camera toggle / Pause (`P`)
   / Step One Tick (`T`) / Stop (`Esc` — the authored room returns), Save,
   Quit (`Q`), reopen from the hub (same identity and transform), `Ctrl+Z`
   after the reopen (the undo history survived the restart).
3. **The two refusal legs** (FIRST-RUN.txt "Expected refusals"): delete the
   mesh inside the project's `assets\` → reopen → the typed missing-asset
   error with the built-in-crate fallback, edits still save, restore heals;
   corrupt `crate-mesh.glb` → import → the typed refusal, the import form
   stays live, the working asset untouched.

### 1.3 What evidence to capture (the E-8 discipline)

- The release-tree SHA (step 1.1.1) and the build exit/status line.
- Per walkthrough step: what was done, what appeared (the hub, the editor
  room with the crate, the typed refusal text verbatim), pass/fail.
- The reopen checks: the crate's identity/transform equality and the
  post-restart `Ctrl+Z` behavior (FIRST-RUN.txt's own claims, which the tree
  pins headlessly — §0).
- Archived logs at the campaign logs dir (the rig-session precedent:
  `RIG-SESSION-2026-11-30.md`, `RIG-SESSION-2026-12-01.md`).
- **Honest-failure rule**: a refusal that differs from FIRST-RUN.txt's text,
  a fallback that does not render, or a crash is a FINDING recorded verbatim
  — never papered over; the gate stays open and the finding routes through
  the lead as a new lane.

## 2. Owner leg 2 — both semaphore-replacement branches on the physical GPU

The frame-slot recovery's two replacement arms
(`ALPHA-PORTABLE.md:267`–`:279`, item 6), all anchors at `39a22c2`:

- **The ACQUIRE branch** — `crates/engine-renderer/src/vulkan/frame.rs:1805`–`:1810`:
  `!semaphore_trusted` (a FAILED direct release present,
  `frame.rs:1613`/`:1622`) may leave the acquire semaphore's signal
  unconsumed; the arm replaces `frames.image_available[slot]`
  ("release (acquire semaphore replacement)").
- **The PRESENT branch** — `crates/engine-renderer/src/vulkan/frame.rs:1811`–`:1817`:
  `replace_present_semaphore` (set when the first-use TRANSITION release's
  present is rejected — out-of-date at `frame.rs:1752`–`:1761`, the
  RENDER-13 hard-failure arm at `:1763`–`:1774`) replaces
  `frames.present_semaphores[image_index]` ("release (present semaphore
  replacement)") because the transition submit already consumed the acquire
  wait.
- **The shared mechanism** — both arms run only after the queue-idle drain
  proof (`frame.rs:1799`–`:1804`), allocate a fresh semaphore
  (`frame.rs:1828`–`:1831`), and swap through `replace_idle_semaphore`
  (`frame.rs:1851`–`:1862`): the slot is swapped FIRST, so a FAILED
  allocation leaves the old handle owned by frame teardown — never a
  dangling destroy.

**What is already proven (the automated halves, green at this tree):**

- The CPU-side regression `semaphore_replacement_retires_only_after_a_successful_allocation`
  (`frame.rs:3389`–`:3406`) pins the retire-only-after-success contract, and
  `out_of_date_present_requests_recreation_after_submission`
  (`frame.rs:3340`) pins the out-of-date latch — both in the engine-renderer
  lib, green in CI on every leg (the astra pair, first rig-validated in the
  2026-11-30 rig session).
- The CA-10 fault battery `post_acquire_failures_release_the_slot`
  (`engine-slice/tests/render_lifecycle_faults.rs:268`–`:347`) drives a
  failure at each post-acquire boundary — including the present-semaphore
  creation knob `LifecycleFaultSite::FramePresentSemaphore`
  (`frame.rs:501`, `config.rs:211`–`:212`) — asserting the slot never strands
  and the release stays validation-clean. `#[ignore]d`: rig/lavapipe only,
  the serial release form (`render_lifecycle_faults.rs:53`–`:56`).

**What the rig leg adds (the un-witnessed half):** the device-level behavior
of BOTH replacement arms under a real presentation failure on the physical
GPU — the arms' fresh `create_semaphore` succeeding or failing on a real
driver after a real rejected/failed release present, with the stale-handle
retire order and validation cleanliness witnessed on-device rather than
CPU-modeled. Until it is witnessed, the "renderer teardown handles failed
replacement cleanly" row of the roadmap's RELEASE DECISIONS table stays the
gate it is (`ALPHA-PORTABLE.md:276`–`:279`).

**The rig run form** (the E-8 discipline — release, serial, archived):

```text
cargo test -p engine-slice --test render_lifecycle_faults --release -- \
    --ignored --nocapture --test-threads=1
```

(the battery's own documented invocation; the rig's real-driver routing per
`RIG-SESSION-2026-12-01.md` — `SDL_VIDEODRIVER=windows`, the rig driver does
not implement `VK_EXT_headless_surface`). Evidence to capture: the per-site
CA-10 lines (failed, released, retried, elapsed), the validation counters,
and — for the two arms specifically — the route each branch was driven
through (an out-of-date at the direct release for the acquire arm; a
rejected transition-release present for the present arm), with the recovery's
typed error text if the fresh allocation itself fails. If neither arm can be
driven by any available route on the rig, that is itself the finding to
record (the gate language assumes both are reachable; the honest record
names what was reachable and how).

## 3. The GATED list — NOT in this prep, owner-gated

- **First-run sample authoring at the installed path** — CD-06: keep
  distribution closed until the M5 gates pass; the first-run authoring /
  bootstrap choice is made AFTER the gate. The in-crate sample-project
  generator (`app/sample.rs`, test-tier, presentation-gated) stays the
  in-place-assembly tooling record; the SHIPPED alpha carries no
  sample-project (the 2026-12-02 ruling (a)).
- **Installer/distribute** — the §4 hard stop (`ALPHA-PORTABLE.md` header):
  distributing the alpha is owner-gated; everything in this doc PREPARES it.
  No installer tooling, no packaging dependencies (the §1e dependency-pillar
  line).
- **The R4 1a scripting-seam replay fixture** — future work on its own
  register row (BLOCKED-ON-OWNER CD-11 adjacency); this lane did not
  implement it and no gameplay item is in scope here.
- **New dependencies of any kind** — CD-09/CD-10: an owner decision, never a
  lane's convenience; this prep adds none (docs-only lane, zero source
  changes).

## 4. Provenance

- Register: `docs/dec2consolidated.md` §5 R3 (`:477`); campaign log
  `docs/dec2campaign.md` `:32`; baseline pins `docs/dec2baseline.md` §B.3/B.4
  (the headless lib 134, the fingerprint/save literals — all reproduced
  exactly at `39a22c2`, §0).
- Walkthrough authority: `sample/FIRST-RUN.txt` (the shipped guide),
  `docs/engineering-excellence/ALPHA-PORTABLE.md` (the alpha record — layout
  `:33`, build `:146`, recipe `:158`, checklist `:221`, semaphore item `:267`).
- Roadmap gate language: `docs/EDITOR-ROADMAP.md:85`.
- Rig precedents: `RIG-SESSION-2026-11-30.md` (phase A/B, the battery sweep),
  `RIG-SESSION-2026-12-01.md` (the device-bar closure record).
- Lane evidence: the pod-side leg report
  `~/postrust-logs/review-campaign/reports/dec2-r3prep-39a22c2.md` (full
  commands, exits, raw log paths) — a dead previous-pod path; the §0 tables
  are the surviving in-tree record.
