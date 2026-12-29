# The alpha sample area

To author a prop in Blender and import it into the editor, follow the [loading-ramp example](../examples/blender-loading-ramp/README.md).

The portable alpha's sample content (the M4M5 directive §1e — the
self-contained directory's first-run guide; see
[`docs/engineering-excellence/ALPHA-PORTABLE.md`](../docs/engineering-excellence/ALPHA-PORTABLE.md)
for the alpha's definition, copy list, and assembly recipe).

| File | Role |
|---|---|
| `crate-mesh.glb` | The crate-replacement mesh: a 1×1×1 box (the reference room's crate local bounds) authored to the M5 glTF subset — one static mesh, one material, triangles, u16 indices, every value exactly representable. This is the file the walkthrough imports and the file the sample project places. |
| `generate_crate_mesh.py` | The mesh's generator and byte-checker (the `assets/reference-room/generate_textures.py` precedent): `py -3 generate_crate_mesh.py` regenerates, `--check` verifies the committed bytes. |
| `FIRST-RUN.txt` | The user guide shipped in the alpha directory (copied beside the exe and the mesh at assembly). |
| `sample-project/` | NOT committed — and NOT shipped by default (the owner's 2026-12-02 ruling (a): the alpha carries no pre-generated project; FIRST-RUN's import-from-scratch path carries the first run). The in-crate generator remains the OPT-IN fixed-path form: an alpha resting at one path may generate the project there (the exact command in [ALPHA-PORTABLE.md](../docs/engineering-excellence/ALPHA-PORTABLE.md)'s generator section), so it always mints the current scene format. Location-bound: it opens only at the path it was generated at. |

## Pusher development fixture

[`pusher.glb`](pusher.glb) is the existing PostRust humanoid and one-second
push clip exported to an embedded glTF 2.0 file. Use the editor's K import
on a second box. See the [room walkthrough](../docs/MVP-PUSHER-INTEGRATION.md#9-play-the-pusher-room).
This fixture is separate from the portable alpha copy list. The import
battery compares the decoded joints and keys against
[`pusher_skin_asset`](../crates/engine-slice/src/admitted_skin.rs).

## What is pinned, where

Two batteries witness this area's content. The mesh-side legs live
in `crates/engine-slice/tests/sample_alpha.rs`: the import contract
(every field hand-computed), the double-run identity, the committed
file's hash and its admitted-mesh identity, and the failed-reimport
refusals. The identity is `0f1fdfa6…d8051` — the reference the
sample project's scene records. The project-level legs (the m5e
lane) live in the generator's own in-crate battery
(`cargo test -p engine-slice --lib app::sample`): the two-run
byte-identity over the honest save surfaces (the scene revision's
content identity `0d37828e…7ff3c` is a frozen pin), the reopen
round-trip, the missing-asset refusal through the generated
project, and the location binding.

## The optional fixed-path sample-project generator (the m5d stop-and-record resolved)

The sample PROJECT directory — born through `Project::create`, the
mesh placed through the landed import/place flow, saved — is
authored by the in-crate generator
`crates/engine-slice/src/app/sample.rs` (the m5e lane, Route A of
the m5d stop-and-record: the store seam is `pub(in crate::app)`, so
the generator lives inside the crate as a test-tier module — no
public API change; Route B stays the owner's call). The owner runs
it exactly as ALPHA-PORTABLE.md's generator section records — the
opt-in fixed-path form (the shipped alpha carries no sample-project,
the 2026-12-02 ruling (a)). It is NEVER committed (a committed copy
would freeze the scene format at commit time), and it is
LOCATION-BOUND: the campaign's write-once journal-root binding
names the absolute
creation path, so the project opens only where it was generated —
generate it in place at the alpha directory's own path, and see
ALPHA-PORTABLE.md's generator section for the shipped-project
question that raises for a relocated alpha (an owner decision,
flagged with the measured evidence).
