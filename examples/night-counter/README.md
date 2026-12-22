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
GPU instancing, live asset editing or production streaming.
