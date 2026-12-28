# Editor reference room

> **Status note:** the M2/M4/M5 labels below are historical milestone markers, not the current roadmap. Ordinary attach currently selects per-material samplers; use `ENGINE-READINESS.md` and `PROGRAM-REGISTER.md` for current capabilities and open work.

`layout.json` is the development layout for the editor walkthrough. It uses metres
and Y-up coordinates. Three walls enclose an 8 × 8 m room with a floor at
`y = 0`. The open +Z side lets the editor camera see the crate and its translation
handles. The crate uses the existing authored object ID `1` and a bottom-centre
pivot. Its starting translation is `[0, 0, 0]`.

## M2 viewport

Build the four fixed boxes in layout order and render them in the dry viewport
as unlit geometry. Full box faces give 144 static vertices. Build the crate as a
separate 36-vertex box. Use its local bounds plus its current translation for
rendering and selection. The camera pose in the layout frames both the starter
crate and the M2 restart check at `[1.25, 0, -1.5]`. Save that edit, quit and
reopen, then check that object `1` has the saved translation.

The spawn and Inspect target are prepared for M4. Use the spawn as the character
controller's foot position and the crate's translated local interaction point for
targeting. Keep the interaction result in the running session.

## Material swatches

`concrete.png` is a sealed concrete tile with control joints and aggregate
specks. `crate-wood.png` uses timber boards, a diagonal brace and four dark
fasteners to make rotation and scale legible on a cube. Both original patterns
are authored as opaque 64 × 64 sRGB RGBA8. From this directory, Python 3
regenerates the PNGs and checks their exact bytes:

```powershell
py -3 generate_textures.py
py -3 generate_textures.py --check
```

At the lit-material integration, load the level-zero RGBA8 bytes into a
`TextureAsset` with `TextureRole::WorldMaterial`. Each tile then has seven levels
and accounts for 21,844 texel bytes. Use the two tiles together in a scene with
trilinear filtering. Ordinary attach now selects per-material samplers
(`ExperimentalScenePolicy::PerMaterialSamplers`), rather than sharing the first
asset's sampler across materials. A mixed filtering scene still needs a device
check before adoption. M5 can replace the built-in cube mesh with an imported
crate while keeping the same walkthrough.

## Rain and floor review

Compare a dry concrete floor and a wet floor from the same camera before
evaluating rain density. The current wet pass reflects across a planar receiver
at floor height. A localized puddle treatment needs its own mask and receiver
evidence.

For the existing Windows corner rig comparison, run the accepted composition
at a fixed window extent, surface format and view. Use `320`, `640` and `1280`
in the final flag on separate runs:

```powershell
cargo run --release -p engine-slice -- --corner --free-look --populated --shadows --sky --post --wet --weather rain --day-night 240 --audio --fps uncapped --ripple-decimation 320
```

Record matched-view captures and the diagnostic exit census for ring births,
live rings and capacity refusals. At full rain rate, the three settings
nominally admit 1.5, 0.75 and 0.375 rings per second. The measured comparison
can inform the owner's density or puddle decision. The shipped default is
`320`, with a 2.5 s ring lifetime.
