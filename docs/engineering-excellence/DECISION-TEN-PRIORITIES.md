# Ten engineering priorities · remediation and acceptance

Review base `0dbb61c3`, implementation tree `8896ff3796954f33562dbff47fb98bcca5073dc3`.
The implementation tree includes the tests, scripts and CI changes. The
follow-up documentation describes the same source. The baseline is the
December 11 audit. An individual green test cannot substitute for the
other evidence in its row.

## Plan and acceptance criteria

| # | Acceptance criterion | Implementation and remaining verification |
|---|---|---|
| 1 | Formatting and warning-free lint across supported builds, current comments | Removed a stale constructor note. Ran the build matrix below. |
| 2 | Core independent, renderer isolated from persistence, one composition root | Verified all seven manifests. Moved allocation measurement out of combat into shared test support. |
| 3 | Unrelated work eliminated, end-to-end costs bounded by measured ladders | The document lookup reuses validation. The cold integrity walk still depends on chain length. Culling and reputation have separate scaling batteries. |
| 4 | Current decisions, register, test and pin provenance | Linked this record from DECISIONS and the program register. The December 7 inventory is dated historical evidence. |
| 5 | Named workloads, median and p99, exact output comparisons | Release results below. The summary verifies both raw runs and rejects missing or contradictory evidence. |
| 6 | Warm builds allocate zero, lifetime storage tracks live assets, explicit resource limits | Six overlays enforce zero allocations. Arena churn covers skeletons and clips. CI runs isolated Linux VmHWM collection. Host Wasm constructors now return Result. |
| 7 | Current graph, accurate behavior and traceable claims | Corrected graph, translation-only undo documentation and dated status. Commands and tree below. |
| 8 | Retain abstractions only with real callers and remove obsolete modes | Removed the unpinned Wasm measurement branch. The allocation helper has three callers. The former scene reader remains a test oracle. |
| 9 | No unrelated writes or stale active state, byte-identical replay and saves across platforms | Regression cases and both self-test pins below. Cross-platform verification belongs to the branch CI run. |
| 10 | Dependency-free core and local-only build, no new direct dependency | Unchanged manifests and lock. Verified the existing Linux census. |

## Decisions

- **History.** Keep the object ID on the undo and redo receipts. A recovered
  edit can legitimately target a surviving object other than the visible one.
  Discarding all prior moves on a reorder would lose that history. A deletion
  removes the target from both stacks and the recovered tail. Recovery requires
  continuous presence and stops at an empty document. Save refuses an in-flight
  drag. A numeric commit reports both definite refusal and uncertainty.
- **Repair.** A verified existing content identity adds no new reference.
  Allow each missing source to be restored independently. Keep the per-source
  budget, the full budget for new references and complete validation during
  composition. Requiring a complete preview before each repair deadlocks when
  two files are missing.
- **FA-07.** Select the first matching revision during the mandatory verified
  SQLite walk. Expose the selection only on successful open. Refuse a gap
  preceding a match. A separate latest-row query could select an orphan.
  No schema, checkpoint or save format changed. Cold validation still visits
  all required records. Skipping integrity checks to claim constant open time
  would violate the correctness priority.
- **FA-08.** Monotonic handles and ordered live maps preserve stale-handle
  invalidation without tombstones. This trades vector indexing for logarithmic
  lookup in the live set. Reusing plain indices could alias a later admission.
- **FA-19.** Seek into sorted disjoint visible spans separately for every
  material, retaining support for unsorted material tables. The exhaustive
  oracle compares every ordered draw range.
- **FA-26/27.** Dormancy uses the same eviction transition as deactivation.
  The score folds the ordered classification map. A derived ordered candidate
  index also keeps the public listing independent of unrelated history.
  A mixed-phase differential test reconstructs both from canonical records.
- **FA-02.** A verdict alone is insufficient. Check process labels, require
  the runner's success verdict, compare raw oracle bytes or the runner's
  selected logical lines and exclude defective routes from protocol coverage.
  Empty input and stale-success controls run alongside valid examples.
- **Resource admission.** Host and guest memory/table creation share admission
  before mutating the store. Host callers must handle the fallible API. A
  grayed-out or silently truncated resource would change execution semantics.

## Windows release measurements

The command below exited 0. Times are nanoseconds. Empty-candidate scores use
1,024 evaluations per sample to avoid timer-resolution artifacts. Scene times
exclude mandatory cold validation. The exhaustive culling column times only
intersections. The candidate column includes visibility planning.

```text
cargo test --locked --release -p engine-core -p engine-slice -p engine-renderer -p engine-animation --lib -- verified_projection reputation_cost_ alternating_visibility editor_layout_reuses the_crate_is_a_separate_box released_skeletons --nocapture --test-threads=1
```

| Workload | Median | p99 | Reference median / p99 |
|---|---:|---:|---:|
| Scene, 0 unrelated revisions | 6,200 | 10,900 | 19,000 / 19,300 |
| Scene, 16 | 6,500 | 10,800 | 124,900 / 130,200 |
| Scene, 256 | 5,000 | 10,700 | 1,302,700 / 1,723,300 |
| Alternating visibility, 64 materials | 600 | 800 | 1,400 / 1,700 |
| Alternating visibility, 256 | 3,200 | 3,300 | 23,400 / 26,900 |
| Alternating visibility, 1,024 | 15,300 | 18,900 | 341,300 / 404,100 |
| Reputation, 0 / 64 / 1,024 / 4,096 unrelated records | 3,000 | 3,100 | Canonical scan checked separately |
| Editor 780×460 | 4,000 | 6,100 | Cold and warm vertex bytes equal |
| Compact 560×320 | 3,600 | 3,900 | Cold and warm vertex bytes equal |
| Compact selected | 4,100 | 4,300 | Cold and warm vertex bytes equal |
| Retained gizmo | 200 | 200 | 300 / 300 |

The three scene inputs required 4, 20 and 260 validated records respectively.
All 101 samples per size re-encoded to the original bytes. The culling test
compares 128 samples per size. The editor, compact, compact selected, home,
import-error and paused views each allocated zero times over 256 warmed builds.
Gizmo allocations were 256 fresh and zero retained. Arena occupancy returned to
zero after 1, 64, 1,024 and 4,096 release cycles. Slot counts alone cannot
establish a process high-water mark.

## Reproduction and CI counts

The following checks exited 0 on the implementation sources. Git Bash ran the
shell gates. On Windows set `CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu` for
the Linux-only dependency census. It returned 7/7/0/45/55. The native Windows
census exits 1 against those Linux pins because the build graph also resolves
`windows-link` (46). This is why CI runs that gate on Linux.

```text
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo clippy --locked -p engine-slice --no-default-features --lib --bins -- -D warnings
cargo clippy --locked -p engine-slice --no-default-features --features sqlite --all-targets -- -D warnings
cargo clippy --locked -p engine-slice --no-default-features --features presentation --lib --bins -- -D warnings
cargo test --locked -p engine-wasm
cargo test --locked -p engine-slice --lib -- app:: --test-threads=4
cargo metadata --locked --offline --no-deps --format-version 1
python -X utf8 scripts/test-perf-double-run.py
bash scripts/ci-count-gate-selftest.sh
CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu bash scripts/dep-census.sh
```

Editor tests reported 270 passed and 3 ignored. Each of the following commands
ran twice with identical stdout and exit 0. The fingerprints were
`6504123a47cab66f` and `937bd3b6f56f07e0`. The save length was 1,209 and
the FNV was `c6c1b46c7d21843b`.

```text
cargo run --locked -q -p engine-slice -- --fingerprint-selftest
cargo run --locked -q -p engine-slice -- --save-selftest
```

The Windows commands in `.github/workflows/engine-ci.yml` measured
757/2/25 for core, animation and shell combined, 450/0/9 for the renderer
in both profiles and 872/53/61 for heavy g1 (passed/ignored/result lines).
All exited 0. The three additional core/animation tests, one renderer test
and six g1 tests have no OS restriction. The Linux g1 projection is 875 and
Darwin core without shell is 686. CI verifies those projections. The Wasm
battery adds one host-limit case. No ignored count, result-line pin,
manifest count, save pin or fingerprint was relaxed.

An additional `cargo clippy -p engine-slice --no-default-features --all-targets -- -D warnings`
probe exited 101 because replay_fixture, cli_corpus and pp_b3_rotation import
SQLite-only modules. The supported local-only library and binary checks above
remain separate. No tests were disabled to make that probe pass.

The in-progress workspace run (`cargo test --locked --workspace --features engine-slice/crash-test-seams,engine-slice/test-support --no-fail-fast`) exited
101. A concurrent normal build replaced the shared executable and the
late-window child reported that the park hook was unavailable. The complete
target ran separately with `cargo test --locked -p engine-slice --features engine-slice/crash-test-seams,engine-slice/test-support --test s6_soak`, exit 0, 34 passed.
Keep differently featured binary builds out of a running integration suite.
