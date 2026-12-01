# D-R9-CFR — The legacy `cascade_for` retirement and its forced write set (owner directive §2e, lane cfr)

Date: 2026-12-01 · Lane: `ee/cascade-for-retire` @ base `29a1963` (post-#126 main) ·
Status: **OWNER-RATIFIED 2026-12-01** — the owner's evening directive §2e (verbatim
in `OWNER-DIRECTIVE-2026-12-01-evening.md` §2): "The legacy cascade_for retirement —
AUTHORIZED (row 5's device proof, §1 above). Red witness = removing the wrapper." The
pre-authorization condition it cites was met on the rig
(`RIG-SESSION-2026-12-01.md` §1 row 5: render_shadows 4/4 GREEN, captures
byte-identical on device, `try_cascade_for` DEVICE-PROVEN). This document records the
ONE trade the retirement forced beyond the lane brief's named file set — the
stop-and-record law (`AGENTS.md`, the modularity priority's one-writer rule).

## The decision

**The retirement is COMPLETE, not wrapper-only.** Deleting `cascade_for`
(`shadows.rs`) leaves every remaining referent compile-RED or stale, so the lane
migrates ALL of them to the total constructor `try_cascade_for`:

| Referent (base `29a1963`) | Disposition |
|---|---|
| `shadows.rs:383-404` the wrapper + its doc | DELETED (the directive's red witness) |
| `shadows.rs:406-437` `refused_cascade` (the silent-fallback placeholder) | DELETED — dead after the migration (its only referents were the wrapper and the wrapper's own contract test) |
| `shadows.rs:2625-2661` `the_compatibility_cascade_form_is_total_and_finite` | DELETED with its subject; every invariant it pinned retains a dedicated battery (point-scene `a_point_sized_scene_yields_a_finite_cascade`, planar `planar_scenes_yield_finite_cascades`, extreme/unrepresentable `extreme_finite_coordinates_stay_representable`, light refusal `invalid_light_vectors_are_refused`, bounds refusal `invalid_bounds_are_refused_at_the_constructor`, bit-identity `sound_cascades_stay_bit_identical_to_the_legacy_computation`) |
| `shadow_filter.rs:148` import + `:249`/`:292`/`:330` call sites | MIGRATED to `try_cascade_for(...).expect(...)` — the existing message discipline ("the synthetic vertical cascade is valid" / "the corner scene's day-preset cascade is valid"), all valid synthetic inputs |
| `engine-slice/tests/render_shadows.rs:92` `corner_cascade` | MIGRATED (`.expect("the corner scene's cascade is valid under this light")`) |
| `engine-slice/tests/render_garage.rs:49` import + `:327` | MIGRATED (`.expect("the garage scene's cascade is valid over its authored bounds")`) |
| `engine-slice/tests/render_post.rs:3577-3578` | MIGRATED (same corner-scene message) |
| `scene_description.rs:9`/`:561`/`:695`/`:3005`, `submission.rs:2962`/`:3197` — comment mentions of the dead symbol | TRUTHED-UP to `try_cascade_for` / the generic "the shadow cascade constructor" (no code change; `submission.rs:3197` was stale at BASE — the wiring pin already called `try_cascade_for`) |

Production code was already entirely on the total constructor
(`submission.rs:1108`/`:3279`) — the retirement removes the last silently-refusing
fallback shape from the public surface; no production caller ever moves onto or off
one.

## The trade (why the write set exceeds the lane brief's ownership list)

The lane brief names `shadows.rs` + `shadow_filter.rs` as YOURS and lists
engine-slice and the other renderer files as NOT YOURS — but the SAME brief commands
"grep the whole workspace for any other `cascade_for(` referent — the retirement
must be COMPLETE, no stragglers" and "truth-up every comment." The workspace grep
(the brief's own first instruction) finds three engine-slice TEST consumers and six
comment mentions; the RED witness proves them real (compile-RED at
render_shadows.rs:92, render_garage.rs:49, render_post.rs:3578). The retirement is
impossible inside the named set: a half-retirement that leaves the workspace RED is
not a landing, and keeping the wrapper is what §2e authorizes removing.

**Options considered.** (a) Stop and queue an engine-slice lane for the three test
migrations — rejected: the owner directive authorizes the retirement NOW, the
migrations are mechanical (test-only, zero production engine-slice code), and the
operating rules forbid blocking the queue on ratification that already exists.
(b) Retire only the renderer-side consumers and leave the wrapper for the
engine-slice fixtures — rejected: that is the straggler shape the brief forbids and
the defect class (a silent fallback) the retirement exists to remove.
(c) Migrate the forced set inside this lane with the trade recorded here — TAKEN.

**One-writer check (2026-12-01):** the running lanes' diffs were verified
conflict-free — `ct` (engine-core cell_grid/combat + engine-slice combat_adoption)
and `m3r` (engine-slice viewport/hub + renderer vulkan/frame.rs) touch ZERO files in
this set; the m3r brief's landed territory (frame.rs) has no `cascade_for` referent.

**OWNER-RATIFICATION markers:** the owner's §2e authorization (the retirement
itself) + the brief's verbatim completeness and truth-up commands (the orchestrator
staging the owner's directive). The deviation is flagged in the lane report and the
campaign LOG for the seat's verification; the forced touches are minimal and
enumerated in the table above.
