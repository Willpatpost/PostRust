# D-G1 — Capture publication and the negotiated surface (review-audit R1 + R3, lane G1)

Date: 2026-11-29 · Lane: `ee/review-g1` @ base `310898d` (recovered session; RED `3007ac5`) ·
Status: **OWNER-RATIFIED 2026-11-30** — D-G1-1 (retry on a recovered pre-submit failure),
D-G1-2 (option (A), the unclipped-swapchain opt-in), and D-G1-3 (the composite-alpha
preference order) all ACCEPTED AS IMPLEMENTED on the owner's rig-session review. D-G1-2's
option-(B) fallback STANDS until the owner-rig exposed-vs-occluded comparison runs, and the
four owner-rig bars below remain open device legs — the ratification closes the design
choice, not the device evidence. The campaign rule's overrule clause stays available: a
restated clause is a localized revert with the pinned batteries as the safety net.

The rendering audit (`audits/project-review-rendering.md` §R1 + §R3) names two genuine
choices this lane had to make: where the capture publication boundary sits relative to the
submission (R1's rule is directive — only the retry-vs-typed-drop arm is a choice), and
*which* of the audit's two deterministic full-frame capture modes to build (R3's explicit
fork). This document records both. The executable halves live in
`engine_renderer::capture_publication` (the publication state machine),
`engine_renderer::resolve_composite_alpha` + `CompositeAlphaChoice` (the surface
negotiation), and `CaptureSurfacePreference` (the explicit capture mode); the witnesses
are `crates/engine-renderer/tests/capture_publication_witness.rs`.

## D-G1-1 — The publication boundary (R1)

**Decision.** Command recording *returns* its copy intents (`RecordedCaptures`) and never
marks a destination ready. The pending→ready transition, buffer identity and slot publish
in `acquire_to_submit` **only after `queue_submit` accepts the command buffer and before
presenting** (`publish_recorded_captures`). A pre-submit failure preserves the request for
retry (the audit's first arm — the disposition's command-buffer reset and empty heal
submission can no longer fake a fence-proven copy); the record-time destination mismatch
keeps its typed drop (the landed refusal precedent — it records no copy, so it consumes
the request at record time). A presentation-only failure cannot un-run the submission:
the published readback stays valid.

This is the audit's rule restated, not a trade-off; the one choice inside it — retry vs
typed drop on a recovered pre-submit failure — is **retry** (the request survives; the
next frame that records and submits publishes with its own slot). Rationale: the failure
is recoverable by construction (the disposition heals the slot), the destination is still
prepared and matching, and a drop would discard evidence the caller explicitly asked for.
A typed drop remains reachable through the two honest paths: the record-time mismatch and
the preparation-time refusals (`CaptureState::ensure`).

**What this does NOT change.** The take-side fence discipline is untouched — a published
capture still waits the recording slot's fence, which the *real* submission signaled.
`ShadowMapReadback`'s replacement-drop contract (the buffer-generation pin) is untouched;
the shadow family's buffer identity now publishes from the recording's returned intent at
the same boundary as its slot (the audit names buffer identity explicitly).

## D-G1-2 — The deterministic full-frame capture mode (R3's fork)

The audit's two options:

- **(A) An unclipped swapchain for capture** — `clipped = false` at swapchain creation.
  With clipping enabled the presentation engine MAY discard obscured pixels and reads of
  them return undefined values; with it disabled the application takes on the obligation
  to write every pixel, which this renderer satisfies *by construction* (its passes are
  full-frame: the sky/clear covers the target, the post chain's final store covers the
  composite target).
- **(B) A renderer-owned final image before presenting** — render to a private
  attachment, copy to the capture destination, then blit/present. Driver-independent
  (works even where the surface's images are clipped-only or lack `TRANSFER_SRC`), but
  adds a full-extent image + a copy **every frame it is enabled**, and a second source of
  truth for "the exact image the display receives" (the presented swapchain image).

**Decision: (A), as an explicit opt-in** (`CaptureSurfacePreference::Unclipped` through
`Renderer::set_capture_surface`; the default `Clipped` is today's presentation
byte-for-byte). Rationale:

1. Zero steady-state cost — the flag rides the existing swapchain creation; no new
   image, no new copy, no new pass. The audit itself prices (B) as "storage/copy cost if
   used continuously".
2. The obligation (A) imposes on the application is one this renderer already meets —
   full-frame writes are its shape (the plain path's sky/scene clears, the composed
   path's post final store).
3. Byte-identity is preserved by construction: the captured image *is* the presented
   image (the same swapchain texels the display receives), whereas (B) introduces a
   second image whose contents must be proven equal to the presented one.
4. The residual risk of (A) is driver behavior (an implementation *may* still return
   undefined texels for obscured regions of an unclipped swapchain in edge cases the
   spec permits) — that is exactly the owner-rig's exposed-vs-occluded comparison bar,
   not a CPU-verifiable property. If the rig finds a driver that misbehaves, (B) is the
   named fallback and this decision flips; the `CaptureSurfacePreference` surface does
   not change shape (a future `PrivateImage` variant threads the same setter).

**The mode is explicit, never ambient**: `Clipped` default, `set_capture_surface` for the
opt-in, one probe-gated swapchain recreation honors a change (the clipped flag is
create-time state; the recreation rides the existing `needs_recreate` → probe → recreate
flow, never an inline device-idle inside the setter).

**Ruled out:** a `RenderConfig` field for the mode — `RenderConfig` carries four
exhaustive construction literals in engine-slice (`render_orientation`,
`render_overflow`, `census_vram`, `render_lifecycle_faults`) that this crate does not own;
a field addition would break another package's exhaustiveness. The setter +
`FramePolicy` threading (beside the present-mode preference it mirrors) is the additive
form.

## D-G1-3 — The composite-alpha negotiation and the output-alpha obligation (R3)

The selection is pure and table-driven (`resolve_composite_alpha`): the FIRST mode in the
opaque-window policy's preference order the capabilities table supports — `OPAQUE`
(the compositor ignores alpha), then `PRE_MULTIPLIED`, then `POST_MULTIPLIED` (both: the
opaque window holds through output alpha 1.0; premultiplied first, the safer blend
semantics if a fragment ever leaks alpha below 1), then `INHERIT` (the native window's
mode decides; read conservatively as blending). An empty table is a typed refusal (the
spec requires a supported mode — an unusable surface is never a silent guess).

**The obligation's CPU-side status (source-verified at this lane's base):** every
full-frame write the renderer issues already carries alpha 1.0 — the plain path's three
clear sites (`[r, g, b, 1.0]`: corner `FrameParams::clear_color`, shadowed
`ShadowFrameParams::clear_color`, the postless default `[0.02, 0.02, 0.04, 1.0]`), the
opaque fragment kinds (`sky.wgsl`, `lit_scene.wgsl`, `instanced_proxy.wgsl` all return
`vec4(color, 1.0)`), and the composed path's post final store (`post.wgsl` returns
`vec4(displayed, 1.0)` — the D-G5-3 encode rides the RGB channels only). The `MustBeOne`
obligation is therefore satisfied by construction on the paths this renderer draws. The
device-side residual — the translucent kinds' (rain, wet reflection, overlay) blend-state
alpha-channel ops and any driver's actual compositing — is the owner-rig's comparison
bar; no shader or clear was changed in this lane (zero byte movement on the OPAQUE
surfaces that are today's and tomorrow's common case).

## Owner-rig bars (not this lane's — CPU-verifiable half only)

1. **The R1 device exercise (the audit's acceptance, verbatim):** on a validation-enabled
   device, prefill both capture destinations with a known frame, request both on a
   visibly different frame, and exercise the existing `FrameSubmit` fault knob — both
   takes must report pending (post-fix they do: the failed frame never publishes), and
   after retry both must return the new frame. Exercise the independent color-only,
   shadow-only, and submit-success/present-deferred paths.
2. **The exposed-vs-occluded comparison (R3):** captures of the same fixed scene with the
   window exposed and partly occluded, `Clipped` vs `Unclipped` — the (A)-vs-(B) decision
   evidence.
3. **Driver variations:** the composite-alpha capabilities tables across the rig's
   drivers (incl. any without OPAQUE — the negotiation's fallback order), and unclipped
   swapchain creation behavior per driver.
4. **The D-G5-3 composed-path re-baselining bars (binding carried flag):** every
   capture-byte expectation authored on the COMPOSED path (sky+post+wet) must derive
   against `color::srgb_encode_unit` (linear 0.5 → byte 188, linear 0.18 → byte 118) —
   the post chain's final store carries the linear→sRGB encode. This lane moves no
   composed-path bytes (no shader, clear, or pass change), but any future re-baseline of
   the R1 acceptance's "visibly different frame" comparisons on the composed path must
   use the encoded-value arithmetic, never raw linear dumps. The plain path is untouched.

## Files (all engine-renderer; `~/PostRust` untouched)

`src/vulkan/frame.rs` (RecordedCaptures + the publication boundary + FramePolicy's
capture_surface), `src/vulkan/capture.rs` (the pure publication table), `src/config.rs`
(the composite-alpha selection + obligation + the capture-surface preference + the mode
name), `src/vulkan/swapchain.rs` (the negotiation + the clipped mapping + the negotiated
row), `src/renderer.rs` (the setter, the policy threading, the run-summary field),
`tests/capture_publication_witness.rs` (the 13-test battery), this document.
