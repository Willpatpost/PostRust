# The alpha sample area

The portable alpha's sample content (the M4M5 directive §1e — the
self-contained directory's first-run guide; see
[`docs/engineering-excellence/ALPHA-PORTABLE.md`](../docs/engineering-excellence/ALPHA-PORTABLE.md)
for the alpha's definition, copy list, and assembly recipe).

| File | Role |
|---|---|
| `crate-mesh.glb` | The crate-replacement mesh: a 1×1×1 box (the reference room's crate local bounds) authored to the M5 glTF subset — one static mesh, one material, triangles, u16 indices, every value exactly representable. This is the file the walkthrough imports and the file the sample project places. |
| `generate_crate_mesh.py` | The mesh's generator and byte-checker (the `assets/reference-room/generate_textures.py` precedent): `py -3 generate_crate_mesh.py` regenerates, `--check` verifies the committed bytes. |
| `FIRST-RUN.txt` | The user guide shipped in the alpha directory (copied beside the exe and the sample project at assembly). |
| `sample-project/` | **PENDING** — the authored project directory (the born scene + the mesh placed through the hub's import form). See the stop-and-record below. |

## What is pinned, where

The battery `crates/engine-slice/tests/sample_alpha.rs` witnesses
this area's content: the mesh's import contract (every field
hand-computed), the double-run identity, the committed file's hash
and its admitted-mesh identity, and the failed-reimport refusals.
The identity is `0f1fdfa6…d8051` — the reference the sample
project's scene will record.

## The pending sample project (the m5d stop-and-record)

The sample PROJECT directory — born through `Project::create`, the
mesh placed through the hub's landed import form, saved — cannot be
generated from a new `tests/` binary: the import/place flow's store
seam (`Project::register_asset`/`attach_asset`) is
`pub(in crate::app)` and the hub's import-form state machine is
private to `app/hub.rs`, both fenced read-only for this lane. The
exact asks and the two completion routes are recorded in
`ALPHA-PORTABLE.md` §"The pending generator". Recorded choice for
the bytes themselves: generate-at-assembly (the project is minted
by the generator when the alpha is assembled, so it always carries
the current format), while the mesh file is committed (it is the
input, not a derived form).
