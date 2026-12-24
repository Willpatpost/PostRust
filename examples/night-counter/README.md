# Night counter

An original static mesh for the five-shop Night Market example. Everything
comes from the millimetre dimensions and profiles in build.py. No downloads,
third-party assets, Blender installation or Python packages are required.
The Rust example embeds the committed GLB, so Python is only needed to edit
or verify the source.

```sh
python3 examples/night-counter/build.py --check
cargo test --locked -p engine-slice --example night_market
cargo run --locked --release -p engine-slice --example night_market -- --shops --rain
```

Regenerate by omitting `--check` after an intentional edit. Inspect the
changed geometry and remeasure the dimensions and triangle counts before
updating tests. Use 1 and 2 to inspect the noodle bar and café, 3 for
the street. Try `--shops --compact-road --rain` to keep the same stalls
and use the lower resolution pavement.

The pivot is on the pavement at the shop bay centre. One exported unit
is one metre. Y points up and +Z faces the street. The one-primitive,
indexed GLB carries split vertices, normals, a single UV set and a scalar
material. It targets PostRust's static subset without a scene graph or
images. Viewers requiring a root node will need a scene wrapper.
The example assigns colour after import. Opening the GLB by itself only
shows the neutral material.

The source addresses 64-texel cells in a 512 by 256 trim sheet. Keep
each island five texels from the edge. The example stacks two paint
schemes vertically into one 512-square texture. The small illuminated
panel can point to tiles 20–21, 22–23 or 24–25. Tile 30 carries the
worktop contact shade and 31 the placemat. Keep their layout in sync
with `crates/engine-slice/examples/night_market/rain/counter/sheet.rs`.

The importer runs once per scene load. The example expands the index
stream into the street's flat draw list in placement order. Six placements
share a single material and texture. Their translated vertices still take
space six times. This is a fixed five-shop composition, with no claim of
GPU instancing or production streaming. `--indexed` packs repeated panel
corners after placement. `--cull` includes that step.

With `--new-marquee DIR` the example writes one shared kit definition
and six objects. Their translations drive the counters and baked stool
shading. Preserve object names and the shared definition. Keep each
upright and unparented with unit scale, within 3 cm of its original X,
at Y = 0 and Z between 0 and 20 cm. Use `--marquee --rain DIR` to
read these objects and the cinema art from storage. The example maps
the two finishes by food lot. The general editor imports neutral mesh
geometry and does not interpret the example's trim mapping.

## ORBIT record listening booth

`record_booth/build.py` authors an original ORBIT booth with a turntable,
tilted sleeve bin, headphone stand and sliding display. Attribution and all
coordinates are in the source and `generation_manifest.json`; no downloaded,
paid, protected or third-party art is used. Verify every committed artifact
byte-for-byte with:

```sh
python3 examples/night-counter/record_booth/build.py --check
```

Omit `--check` only after an intentional source edit. The current full mesh has
2,312 vertices and 1,130 triangles (81,616-byte GLB, SHA-256
`bb91747a1d43b3b652e1e608e1969183b12147f70dbbce4655488e06402a2b15`).
The separate explicit mid-distance mesh has 1,294 vertices and 622 triangles
(45,992 bytes, SHA-256
`cc57cc74ef4d224c8aa119210dd7473c02781b62834ae91a4234241388253b1d`).
Their first 92 outer-shell triangles are identical. Mid-distance covered faces
are omitted during emission, with counts recorded in the manifest; it is not a
silent replacement for the full mesh.

Every polygonal cap now emits its complete `n−2` fan with one padded, projected
UV per vertex. Manifest groups come from actual index ranges, and an independent
cursor/index/UV completeness invariant refuses missing fans or falsified counts.
This pre-integration correction replaces the defective earlier full artifact
(2,264 vertices, 1,062 triangles, 79,672 bytes, SHA-256
`7d0669a438c6ca2e484e78dc537a165c51664d9ef1ca5cc4ee8d5cb43c257671`), which had
20 under-emitted caps and 68 missing triangles with a manifest sum of 1,082.
It is not a live-main fingerprint migration; the mid GLB remains byte-identical.

One exported unit is one metre, Y points up and +Z faces the street. The pivot
is on the pavement at the bay centre. Bounds are `[-0.85, 0.004, -0.38]` to
`[0.85, 2.62, 1.121]`, leaving 9 cm below the existing canopy and a 0.379 m
buffer to the authored 1.50 m walking-lane bound. The real ORBIT door map
excludes bay 1; the three non-door centres are X = -2.73, 0.91 and 2.73 m.
Nine contact stamps follow the stored booth/display pivot.

Each 512-square RGBA print run has eight original 128-square album islands in
its top half, with 8-texel padding. The bottom half carries the shared 64-texel
trim cells with 5-texel padding. Trim bytes are identical between runs A and B;
album bytes and large shapes differ. Placement rotates whole islands by
`[0, 3, 6]` without rotating local UV axes, so placements do not receive
identical art. UVs have a top-left origin: geometry bottoms map to higher V.
Run B is selected through the existing stored active-sign reference, not a new
material field. The general editor receives neutral typed mesh/texture assets;
ORBIT layout, print meanings and UV rotation remain example semantics.

The new Rust modules are **not yet declared by the existing example roots**.
The temporary external harness exercises the real glTF importer, typed project
store, texture cooker and software renderer. Its `stored-full` variant reopens
the generated project and renders `Selection::kit`; all eight view/wet frames
are byte-identical to the embedded reference, while corrupted stored sources
still refuse without an embedded fallback. This is not a claim of engine
integration or visual approval. See `record_booth/INTEGRATION.md` for the exact
later module declarations, explicit quality wiring and contact-shadow path.
