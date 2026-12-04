# Engine review at `d2e8fdc`

Reviewed on 2026-11-29 after PR #73 merged. This review found eight issues in project backup and restore, player presentation, and Vulkan frame handling. Five were reproduced through public APIs on Windows. Three follow from source inspection and have a specific test proposed below. The earlier engineering campaign has its own [review register](engineering-excellence/REVIEW-REGISTER.md).

> **Anchor note (2026-12-04, dec2 F-17):** links marked **(current tree)** were
> re-pointed by symbol inspection after line drift; they are navigational repairs,
> not new evidence. The review's original anchors remain in git history and in
> the dec2 audit's Appendix B repair table.

**Development decision.** Start editor work with disposable projects. Fix the two destructive file-handling paths before running backup or restore on valuable data. Gate Unix power-loss durability on the directory publication fix. The [editor roadmap](EDITOR-ROADMAP.md) schedules the presentation work against the milestones that exercise it.

## Backup and restore

### 1. P1 — Restore can overwrite its own database

**Reproduced on Windows.** Restoring a verified backup to `CopY.db` and `copy.DB` on a case-insensitive volume returned `Ok(())`. Both names passed the initial existence checks. The second call to `File::create` truncated the database written by the first. The sole resulting file matched the journal bytes.

**Fix and acceptance.** Claim both destinations with exclusive creation before copying either payload. Write through the claimed handles. If the second claim fails, release the first claim and clean up only the file created by this attempt. Test the case-only alias, a pre-existing destination, and a successful restore that ordinary recovery can open. [Copy helper — `copy_file_synced` (current tree)](../crates/engine-slice/src/backup.rs#L397) · [Restore operation — `restore_backup` (current tree)](../crates/engine-slice/src/backup.rs#L1407)

### 2. P1 — A rejected backup modifies the source

**Reproduced on Windows.** Backing up an unrelated SQLite database containing one table returned an unfounded-chain error. The database then contained four tables. The backup uses the writable project constructor, which installs the engine schema and seeds metadata before chain validation.

**Fix and acceptance.** Validate the existing source without writing, then checkpoint it through an existing-database open that cannot initialize a project. Verify that an unrelated database retains its contents, schema, and journal mode, a missing source stays absent, and a valid campaign still checkpoints and verifies. [Backup source open — read-only validate before the journal lock (current tree)](../crates/engine-slice/src/backup.rs#L870) · [SQLite constructor — `SqliteMedium::open_with` (current tree)](../crates/engine-persist/src/sqlite.rs#L298)

### 3. P1 — Backup publication omits the parent-directory flush

**Source finding, Unix.** Capture creates a new output directory. After the manifest rename, it syncs that directory, which covers the entries inside it. The output directory’s own name lives in its parent. The function can report durable completion before that parent entry has been flushed. A subsequent power loss can lose the name of the entire backup set.

**Fix and acceptance.** Sync the parent before returning durable success. Test the order of artifact flushes, manifest rename, output-directory sync, and parent-directory sync. Inject failure at the last boundary and verify the reported durability error. The review did not include a physical power-loss test. [Directory creation/sync (current tree)](../crates/engine-slice/src/backup.rs#L870) · [Manifest publication — `write_manifest` / `sync_manifest_directories` (current tree)](../crates/engine-slice/src/backup.rs#L1541)

### 4. P2 — Restoring to bare filenames fails after both copies complete

**Reproduced on Windows.** Restoring to `bare.db` and `bare.t1` in the current directory wrote both files and then returned a directory-sync error. For a single-component filename, `Path::parent()` yields an empty path. The sync attempts to open that path. A retry then encounters the two existing files.

**Fix and acceptance.** Resolve an empty parent to the current directory. Restore a valid backup to bare filenames and run ordinary recovery on the result. [Restore destination sync — `containing_directory` (current tree)](../crates/engine-slice/src/backup.rs#L1499)

## Player and renderer

### 5. P2 — A moving player appears to reverse between ticks

**Reproduced through the CPU player API.** At 60 simulation ticks per second with forward held, displayed Z reached −0.0667 at a tick boundary and returned to −0.0333 half a tick later. Simulation Z held at −0.0667 throughout that half tick. Presentation uses alpha 1 at the boundary, then alpha 0.5 over the same pair of poses.

**Fix and acceptance.** Choose a continuous translation timeline across exact and fractional boundaries. Test monotonic displayed motion under constant input and compare authoritative fingerprints across render cadences. Update the exact-boundary expectation in the presentation decision alongside the code. Preserve immediate local look, authoritative interaction rays, and explicit snaps on discontinuities. [Alpha policy — `presentation_state` (current tree)](../crates/engine-core/src/player.rs#L2286) · [Presentation decision](engineering-excellence/DECISION-E9-interpolated-presentation.md)

### 6. P2 — First-person presentation panics after a rejected simulation step

**Reproduced through the CPU player API.** With `pitch_limit = -1`, the driver counted one refused step. The next `presentation_state()` call panicked when the first-person pitch clamp received reversed bounds.

**Fix and acceptance.** Enforce valid bounds when admitting the configuration or make presentation handle a rejected configuration consistently with simulation. Test the sequence from invalid input through refusal to the next presentation read. [First-person pitch clamp (current tree)](../crates/engine-core/src/player.rs#L1628)

### 7. P2 — A resize can terminate the garage and free-look demos

**Source finding.** When present returns `ERROR_OUT_OF_DATE_KHR`, the renderer requests swapchain recreation. The returned frame has both `presented` and `deferred` false. Garage and corner free-look interpret that combination as fatal and exit before the next frame can recreate the swapchain.

**Fix and acceptance.** Give callers a retryable result for an out-of-date present after submission. Test that disposition and each caller’s retry. On a Vulkan device, resize, minimize, restore, and confirm the same session continues presenting. [Present result — out-of-date handling (current tree)](../crates/engine-renderer/src/vulkan/frame.rs#L3229) · [Garage caller (current tree)](../crates/engine-slice/src/garage_demo.rs#L192) · [Free-look caller (current tree)](../crates/engine-slice/src/corner_demo.rs#L1633)

### 8. P2 — Failed semaphore replacement leaves a destroyed handle in frame state

**Source finding.** The recovery path destroys an existing semaphore before allocating its replacement. If creation fails, frame state still holds the old handle. Renderer teardown visits the slot and destroys it again. Both acquire and present semaphore replacement use this ordering.

**Fix and acceptance.** Allocate the replacement before retiring the old handle, or explicitly transfer the old handle out of the slot before destroying it. Exercise allocation failure for each branch and verify that teardown destroys every owned handle exactly once. [Acquire replacement — semaphore replacement (current tree)](../crates/engine-renderer/src/vulkan/frame.rs#L1805) · [Present replacement (current tree)](../crates/engine-renderer/src/vulkan/frame.rs#L1838) · [Frame teardown — `destroy` (current tree)](../crates/engine-renderer/src/vulkan/frame.rs#L520)

## Verification at the reviewed revision

| Check | Observed result |
|---|---|
| Both documented Windows test shards | Passed. The engine-slice shard reported 858 passed and 68 ignored. |
| Formatting, entry-document checks, CI count-gate self-test | Passed. |
| Two 300-tick simulation runs at cadence 60 | Identical output. Each executed 45,717 events with engine fingerprint `5591d3eb05643e78` and state fingerprint `9d90cb3bbd45b032`. |
| Save self-test | 1,209 bytes, FNV digest `c6c1b46c7d21843b`. |

The reproduction probes used temporary fixtures. The results below cover the fixes developed after the review.

## Fixes and verification

| Finding | Fix and verification |
|---|---|
| 1. Restore destinations alias | Restore exclusively creates both files before copying. The backup suite checks case aliases on Windows, equivalent paths, preservation of existing destinations, and cleanup after a failed second claim. |
| 2. A rejected backup changes the source | The capture validates the existing database read-only before opening it for the checkpoint. The backup suite verifies that a missing database stays absent and an unrelated WAL database retains its bytes. |
| 3. Backup publication omits the parent sync | Capture flushes the finished SQLite file after closing the connection. Publication syncs the output directory and then its parent on Unix. The Unix regression injects a failure at the parent sync and verifies the typed durability error and call order. |
| 4. Bare restore filenames fail | Restore and Unix journal recovery resolve empty parent paths to the current directory. The backup suite restores to two bare filenames in a child process and opens the result through ordinary recovery. |
| 5. Live interpolation reverses movement | Exact live tick boundaries start at the previous pose in the new window. The player suite checks monotonic movement across boundaries and when catch-up debt clears. Scripted steps still present the completed pose immediately. |
| 6. Invalid pitch bounds panic on presentation | The presentation read applies the simulation configuration guard before using the pitch clamp. The player suite checks presentation immediately after refused simulation steps. |
| 7. Out-of-date present terminates demos | The renderer reports a retryable post-submit outcome that garage and free-look consume. The CPU test checks the outcome and recreation request. The Vulkan rig test resizes, minimizes, and restores the same renderer, then verifies resumed presentation. |
| 8. Failed semaphore replacement leaves a destroyed handle | Both recovery branches retain the original handle until allocation succeeds. The ownership regression verifies retention on failure and one retirement on success. The Vulkan rig also exposed a first-use release barrier that could run before acquisition. Its submission now waits at the barrier's source stage. |

The Windows rig recorded one swapchain recreation and zero validation errors through the resize and restore test on the RTX 5070 Ti. Both garage and corner free-look completed a separate 60-frame smoke with zero validation errors. [Backup tests](../crates/engine-slice/tests/pp_b1_backup.rs) · [Player tests](../crates/engine-core/tests/player_interpolation.rs) · [Vulkan lifecycle test](../crates/engine-slice/tests/render_lifecycle_faults.rs)

Ubuntu 24.04 under WSL passed four backup unit tests and all 16 backup integration tests. A syscall trace confirmed that the final database, journal, and temporary manifest were flushed before the manifest rename. The backup directory and its parent were flushed in that order after the rename.

The Windows main shard passed 1,884 tests with two ignored. The integration shard passed 860 tests with 68 ignored. The release renderer shard passed 371 tests. Formatting, workspace Clippy, and the docs and test-count gates passed.
