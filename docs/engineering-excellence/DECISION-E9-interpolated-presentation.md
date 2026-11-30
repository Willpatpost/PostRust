# DECISION-E9 — Interpolated presentation between authoritative ticks

Status: **IMPLEMENTED** (lane-review-s7, E9 — "Render motion smoothly
between authoritative ticks", CPU half) — **OWNER-RATIFIED
2026-11-30**: D-1 (Option B first-person — the freshest orientation
plus unconsumed pending look, zero presentation-added latency; Option
A interpolation for the third-person follow), D-2 (the
authoritative-ray reticle), and the ASTRA-AMENDED exact-boundary
semantics (the plain fractional remainder INCLUDING zero — continuous
windows, no sub-tick backward jump — with the scripted
present-and-hold rule carrying the headless zero-lag reads the old
boundary special case once served) all accepted on the owner's
rig-session review, the amendment explicitly in ratification scope.
The owner-rig display bars (input-to-photon latency, mouse-look and
movement separately; 144/240 Hz perceptual chase-camera smoothness)
remain open device legs — the ratification closes the design choice,
not the device evidence. The overrule clause stays available: a
localized revert with the witness corpus and the pinned batteries as
the safety net.

The project-review audit (E9) prescribes: "Keep previous and current
render transforms and expose the fractional remainder of the
fixed-step accumulator. Interpolate translation and shortest-arc
rotation for remote actors and camera follow. Local first-person
look needs its own latency choice because ordinary interpolation adds
up to a tick of presentation delay. Compare applying pending look to
the presentation camera against interpolation alone. Keep
authoritative interaction rays and replay input tied to ticks and
define reticle behavior explicitly. Snap both poses on teleports,
reset, camera-mode changes and restore."

## The implemented shape

`PlayerDriver` keeps the PREVIOUS completed tick's post-step state
beside the current one (snapshotted at the top of every executed
tick) and exposes the accumulator's fractional remainder
(`interpolation_fraction`). The pure presentation read
`engine_core::player::interpolate_player_state(previous, current,
alpha)` lerps translation, takes the shortest arc on rotation, and
snaps on a camera-mode mismatch; `PlayerDriver::presentation_state`
applies it at `render_alpha`. Live frames use the fractional remainder,
including zero at the start of each tick window. Each window starts where
the previous one ends, so a sub-tick read after an exact boundary does not
jump backward. Outstanding ticks still present the current pose. Explicit
scripted steps also present the current pose and hold it until another live
tick opens a new interpolation window. The demos'
presentation seams — `player_demo::presented_player_state` (the
camera AND the third-person body proxy) and `EncounterFrame::camera`
— read it; the authoritative simulation, traces, fingerprints,
saves, replay, and interaction rays never do (pinned: equal final
states and trace fingerprints under 60/144/240 Hz rendering with the
presentation read executed every frame).

## D-1 — the first-person look latency choice (OWNER-RATIFICATION REQUESTED)

The audit asks to compare two options for the local first-person
camera, because plain interpolation renders the instant up to one
movement tick behind the accumulator (the standard no-extrapolation
trade — the audit's own observation):

- **Option A — interpolation alone**: the presented orientation is
  `lerp(previous yaw, current yaw, alpha)`. Smooth, but the view
  lags the mouse by up to one full tick (16.7 ms at the 60 Hz
  movement tick) — on the perceptually dominant latency channel.
  At an exact 1:1 render/tick cadence the lag is a constant full
  tick (alpha pins to the boundary rule), which would be a strict
  latency REGRESSION against the base behavior at 60 Hz displays.
- **Option B — the freshest orientation plus the unconsumed pending
  look (CHOSEN)**: the presented orientation is `state.yaw/pitch`
  (the last completed tick — the newest authoritative orientation)
  plus everything buffered in `pending_look` since, pitch-clamped
  exactly as the tick clamps it. The view responds the SAME FRAME
  the mouse moves (the driver already buffers per-frame look for
  the next tick); when the tick consumes the pending look, the
  presented orientation carries across the boundary BIT-EXACTLY
  (the consumed pending becomes the new authoritative orientation —
  no double-apply, no snap; pinned by test). Zero presentation-added
  latency at every cadence, and smoothness driven by the input
  cadence (the sum updates on every frame that delivers a mouse
  delta).

Chosen: **Option B for first person** (the audit's stated concern is
latency; B is the only option that does not add any), **Option A for
the third-person follow camera** (the audit's "camera follow"
wording: the chase camera and the body proxy interpolate — smooth
follow, at most one tick of presentation lag, the accepted
camera-follow trade; pending look is NOT applied ahead of the tick
there). The boundary continuity of B is exact, not approximate: at
the tick, `state.yaw_new = state.yaw_old + pending`, so
`state.yaw_old + pending == state.yaw_new + 0` bit-for-bit.

Presentation-transient caveat (documented): the pending look is
discarded on focus loss (`clear_pending_input`) alongside the sim's
own discard, so the view's lead snaps back with it — no presented
frame shows that discontinuity (focus-lost frames do not present).

## D-2 — the reticle definition (explicit, as the audit demands)

The reticle marks the AUTHORITATIVE interaction ray, never the
interpolated view ray. In the encounter's third-person sight: the
pre-fire ray's origin is `EncounterDemo::eye()` (the tick pose) and
its aim is `look_direction(state.yaw, state.pitch)` — the same
values a fired ray uses — so the `SightKey` changes only on logical
ticks and the geometry query runs once per changed key exactly as
before; the camera then re-aims AT the ray's contact, so the drawn
reticle sits on the authoritative contact while the camera position
interpolates (pinned by the encounter-frame test: mid-fraction the
presented orientation differs from the ray's aim, and the key holds
the authoritative one). In first person the reticle is the view
center, which under D-1 leads the authoritative aim by at most the
unconsumed pending look (bounded by one tick's look delta, zero at
tick boundaries). Fired rays, hitscan, and replay input remain
tick-tied in all modes.

## Snap rules (both poses, per the audit)

Constructor/rebuild (restore) starts snapped (`previous == current`)
— the encounter's full-round reset rebuilds the driver and inherits
this. `snap_presentation()` pins both poses and is called at the
demo sites the driver cannot see: the camera-mode toggle (whose
presentation effect the pure read also snaps via its mode-mismatch
rule — the safety net for toggle sites outside this lane's files)
and the encounter-frame tests' teleports. `set_world` is NOT a snap
site (the swap never teleports the player — the existing invariant;
pinned for the presentation endpoints too).

## Owner-rig items (listed, not chased — the audit's display-run bar)

- Input-to-photon latency on the target display (mouse-look and
  movement separately; the CPU half proves the look channel adds
  zero presentation delay by construction, but the end-to-end
  number needs the rig).
- Perceptual smoothness of the chase camera at 144/240 Hz vs the
  base tick-quantized render (the CPU probe proves distinct
  per-frame poses; the perceptual check is human).
