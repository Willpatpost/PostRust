# ORBIT record booth — later integration wiring

Status: **not engine-integrated**. The two new Rust modules are currently
compiled only by the temporary external harness. This file is the exact hand-off
for the integration lane; no existing module root was edited to produce it.

## 1. Declare the modules

In `crates/engine-slice/examples/night_market/rain.rs`, beside `counter`:

```rust
pub mod record_booth;
```

In `crates/engine-slice/examples/night_market/project.rs`, beside `marquee`:

```rust
mod record_booth;
```

Those declarations include the new modules' existing unit tests in the real
`night_market` example target. Re-measure the resulting test count before moving
any pin; the external harness's 8 tests comprise 6 new tests plus 2 included
market baselines and are not an integrated-test-count claim.

## 2. Add an explicit composition path without changing existing output

Keep the current `rain::dress(scene, road, counter)` signature and byte behavior
as a wrapper. Add a separate composition entry point along these lines:

```rust
pub fn dress_orbit(
    scene: SceneProgram,
    road: Road,
    counter: Option<counter::Kit>,
    orbit: Option<record_booth::Kit>,
) -> SceneProgram
```
The existing `dress` calls `dress_orbit(scene, road, counter, None)`. Only the
new explicit ORBIT path supplies a booth. Composition remains in `rain.rs`;
neither renderer nor persistence learns example UV or layout semantics.

Before moving `orbit` into `Kit::attach`, call `orbit.contact_stamps()` so the
nine stamps use the actual stored pivots. `Kit::attach` already appends each
placement through `append_draw`, which adds the corresponding wet `GroundRole`.
Do not duplicate those roles in the integration root.

## 3. Extend the existing pavement baker, preserving its old arm byte-for-byte

`rain/street.rs` currently accepts counter seats as `Option<&[P; 6]>` through
`street::build` and `road`. Add a separate optional booth-stamp argument:

```rust
orbit_stamps: Option<&[[f32; 5]; 9]>
```
The old `dress` wrapper passes `None`. When stamps are present, stamp them with
the same fixed-order ellipse equation already used for counter/crowd contacts,
after the existing counter stamps and before crowd stamps. Each row is
`[world_x, world_z, radius_x, radius_z, strength]`. Full and compact pavement
must sample the same shaded coordinates as they do now. Add a regression proof
that `None` leaves current full/compact pavement bytes unchanged and that a
0.17 m booth/display move shifts only the corresponding booth stamps.

## 4. Wire explicit quality and project loading in `main.rs` / `project.rs`

Add an **opt-in** value such as `--orbit-booth full` or `--orbit-booth mid` to
the After Rain option parser. `None` remains the default and follows the current
`Look::apply` path unchanged. Reject repeated values, missing values, unknown
qualities, and placement after the command, as the existing option parser does.

- Fixture path: construct `record_booth::Kit::embedded(quality)` only when the
  flag is present and call `dress_orbit`.
- Stored path: call `project::record_booth::read(&project, quality)` and pass the
  resulting `Selection::kit` to `dress_orbit`. Never fall back to embedded bytes
  after a stored-source refusal.
- `read` deliberately refuses a booth whose stored definition does not match the
  requested quality. Selecting mid-distance requires an explicit definition
  change; it is not an automatic distance-driven or silent lossy replacement.
- Add a separate `--new-orbit-booth NEW_DIR` creation command calling
  `project::record_booth::install`. Do not alter `--new-marquee` or
  `--new-market` output. Creation retains the current multi-write/partial-
  creation limitation and must continue to refuse an existing directory.

The existing `engine-slice --app bind-sign DIR OBJECT HASH` command can select a
retained print by its cooked-texture identity. The example helper
`project::record_booth::set_print_run(project, display, PrintRun::{A,B})`
resolves only the named stored print definition and calls the same `bind_sign`.
It never publishes a fallback texture. Object and content identities are printed
by the external export's `project.json` for the hand-off.

## 5. Preserve layout and review contracts

- Use `record_booth::locations()` rather than duplicating bay coordinates. It
  filters the real `market::bays(0)` map: door bay 1 is excluded, leaving X =
  `[-2.73, 0.91, 2.73]`.
- Keep booth and display pivots equal. `read` refuses a booth-only move. Allowed
  slides remain upright, unparented, unit-scale, at Y = 0, within 3 cm of the
  authored X, and at Z = 0–0.20 m; contact shade follows the pair.
- Preserve the imported bounds `[-0.85, 0.004, -0.38]` /
  `[0.85, 2.62, 1.121]`, the 0.09 m canopy clearance, the central entrance, and
  the 0.379 m buffer to the authored 1.50 m walking-lane bound.
- Keep full and mid as separate typed `StaticMesh` assets and definitions. Their
  first 92 shell triangles are byte-identical; internal covered-face omissions
  are authored only in the mid source.
- Run the real example tests, fmt, strict Clippy, software-Vulkan captures, and
  desktop review after wiring. External-harness success is not a substitute for
  those integration gates or for physical-GPU/visual approval.

## Example semantics versus editor representation

The project stores only existing typed assets: admitted static-mesh envelopes,
cooked textures, shared definitions, object transforms, and active sign refs.
The general editor receives neutral geometry and textures. ORBIT's three-bay
layout, album-island rotation `[0, 3, 6]`, contact stamps, quality names, and
print-run meanings belong to this example module. No material fields, material
schema, fingerprint, sampler default, dependency, or retention rule is added.
