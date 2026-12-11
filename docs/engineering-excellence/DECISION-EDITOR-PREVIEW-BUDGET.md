# Editor preview geometry budget

The editor limits the reference room and expanded imported triangles to 64 MiB
of CPU vertex data (2,097,152 32-byte lit vertices). An indexed mesh counts by its
index stream length because the current editor expands it into vertex order.
The check runs before storing a new import or appending its reference. The
same check and a fallible reservation guard composition when opening existing
projects. A preview that cannot compose displays the room and editable crate
with the refusal in the editor. Its saved references remain available for
recovery.

A per-file limit alone permits multiple individually valid meshes, or a compact
index stream, to overrun the expanded preview. A persistence-level cap would
couple the authored document format to the current renderer-facing layout.
The editor uses the same 64 MiB scale as the existing single-source limit and
applies it to the expanded vertex buffer. Individual asset sources retain
their own admission rules. Import uses the last verified preview's vertex
count when available. When opening a project without a current preview, it
sizes the admitted sources under their recorded identities. Reimporting the
same identity consumes its size only once, including when restoring a
missing stored copy. Composition still verifies and decodes stored assets.
The cap concerns one CPU preview vertex buffer. The importer, temporary
copies during scene replacement, other scene tables, and GPU residency have
their own costs.

## Verification

Implementation commit `b53222419116f3894ebb366885fe630dfbf16762`, tree
`c29d8ebf606bc934e6ead6dbde5498f15cbf4a87`.

The editor battery exercises hard refusal before asset publication with a
warm and cold preview, exact-limit acceptance, same-identity reimport, and
byte-preserving expansion of the indexed sample mesh. The project-switch
case keeps an earlier scene resident and verifies that a project with a
missing asset submits the room. It also covers a corrupt asset, retries and
successful healing.

`cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets
-- -D warnings`, `bash scripts/ci-count-gate-selftest.sh`, and
`bash scripts/ci-docs-gate.sh` each exited 0 on Windows. The CI filter
self-test removes the vendor path from each event separately and verifies
that both omissions are caught.

The two Windows heavy g1 test commands in [engine-ci.yml](../../.github/workflows/engine-ci.yml)
exited 0 and reported 866 passed, 53 ignored, and 61 result summaries,
matching the workflow's count gate. The targeted
`cargo test --locked -p engine-slice --test cli_corpus --test sample_alpha --test replay_fixture`
also exited 0 with 39 passing tests. The
`cargo test --locked -p engine-shell --test input_dispatch` command exited 0
with 18 passing tests.

### Crate gizmo rebuilds

`cargo test --locked -p engine-slice --lib the_crate_is_a_separate_box_at_its_authored_translation -- --nocapture --test-threads=1`
exited 0 on Windows in the debug test profile at the same tree. Both routes
emitted identical vertex bytes at all 256 translations. The retained path
also reused its allocation after the gizmo was hidden and shown again.

| Crate gizmo route | Allocations across 256 rebuilds | Median | p99 |
| --- | ---: | ---: | ---: |
| Fresh buffer | 256 | 800 ns | 800 ns |
| Retained buffer | 0 | 600 ns | 600 ns |
