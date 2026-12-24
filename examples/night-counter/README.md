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

Omit `--check` only after an intentional source edit. The full GLB has
2,312 vertices and 1,130 triangles. Mid has 1,294 vertices and 622
triangles. The first 92 triangles of the outer shell remain identical.
The [manifest](record_booth/generation_manifest.json) records source and
asset digests, byte counts and emitted geometry by group. The generator
checks cap fans, outward disc faces, hardware clearance and trim allocation.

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

The [example guide](record_booth/INTEGRATION.md) covers project creation,
print selection, validation, saved captures and district experiments.
See [ORBIT measurements](../../docs/engineering-excellence/DECISIONS.md#orbit-and-districts).
