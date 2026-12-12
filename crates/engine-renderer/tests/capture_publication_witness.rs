//! The G1 capture-publication and surface-negotiation witnesses
//! (review-audit R1 + R3, lane `ee/review-g1` @ base `310898d`).
//!
//! THE WITNESS DISCIPLINE (per the campaign rule: red first, committed
//! before the fix). Every witness below compiles at the literal base
//! `310898d` and FAILS there — the G4/G5/G9 pattern:
//!
//! - The WIRING witnesses read the real source files and assert the
//!   DESIRED contract's presence, each doc naming the base's held
//!   answer (R1: `vulkan/frame.rs` marks both capture handshakes
//!   ready INSIDE command recording, before the fallible
//!   end/reset/submit chain, and the recovery submission can signal
//!   the slot fence without any capture copy executing; R3:
//!   `vulkan/swapchain.rs` requests OPAQUE composite alpha
//!   unconditionally and enables clipping unconditionally).
//! - The RUNTIME witnesses exercise the pure decision tables this
//!   red commit introduces HOLDING TODAY'S ANSWERS (the G5
//!   `vulkan_format` precedent): `capture_publication` publishes a
//!   recorded copy regardless of the submission outcome (recording IS
//!   publication at the base), and `resolve_composite_alpha` answers
//!   OPAQUE regardless of the capabilities table (the unconditional
//!   request at the base). The implementation commit flips both.
//! - The GREEN reference pins hold at the base AND after the fix: the
//!   accepted-submission publication row, the deferred-frame request
//!   survival, the presentation-failure readback preservation, the
//!   OPAQUE-surface selection (the common path — today's answer IS
//!   the right one there), and the capture-surface preference's
//!   create-info mapping (introduced correct).
//!
//! The audit's own words (R1 + R3, `project-review-rendering.md`):
//! R1 — "Return the two recorded copy intents from command recording.
//! Publish the pending-to-ready transition, buffer identity and slot
//! only after the queue accepts that command buffer, before
//! presenting. A recovered pre-submit failure should preserve the
//! request for retry or report a typed drop. Preserve valid readbacks
//! if presentation alone fails." R3 — "Select the first supported
//! composite mode that satisfies the opaque-window policy and ensure
//! the output alpha matches it. Use an unclipped swapchain for
//! full-frame capture, or capture a renderer-owned final image before
//! presenting it. The latter adds storage/copy cost if used
//! continuously, so make the capture mode explicit. Test a
//! capabilities table where OPAQUE is absent." (The FrameSubmit-fault
//! device exercise, the exposed-vs-occluded window comparison, and
//! the driver variations are the owner rig's — the CPU-verifiable
//! half is this lane's bar.)

use engine_renderer::CaptureFrameEvent::{
    NotRecordedThisFrame, PresentFailedAfterPublish, RecordedAndSubmitted, RecordedButSubmitFailed,
};
use engine_renderer::CaptureHandshake;
use engine_renderer::CaptureSurfacePreference::{Clipped, Unclipped};
use engine_renderer::capture_publication;
use engine_renderer::config::{
    CompositeAlphaChoice,
    OutputAlphaObligation::{IgnoredByCompositor, MustBeOne},
    resolve_composite_alpha,
};
use engine_renderer::textures::vk;

fn source(relative: &str) -> String {
    let path = format!("{}/{}", env!("CARGO_MANIFEST_DIR"), relative);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {path}: {error}"))
}

/// One function's body, extracted by brace matching from the real
/// source (the ordering witnesses' currency — position within the
/// file is meaningless across refactors, position WITHIN the frame
/// flow's own function is the contract). Char-safe: the sources carry
/// multi-byte punctuation inside comments.
fn function_body(src: &str, signature: &str) -> String {
    let start = src
        .find(signature)
        .unwrap_or_else(|| panic!("the source carries `{signature}`"));
    let open = src[start..]
        .find('{')
        .expect("the function's opening brace")
        + start;
    let mut depth = 1usize;
    for (offset, ch) in src[open + 1..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return src[open..open + 1 + offset + ch.len_utf8()].to_string();
        }
    }
    panic!("`{signature}`'s body never closes");
}

// ═══════════════════ the RED witnesses (wiring) ═══════════════════

/// WITNESS (audit R1 — "Return the two recorded copy intents from
/// command recording"): command recording must RETURN the recorded
/// copy intents instead of publishing readiness itself — the
/// recording's return is the only channel the frame flow has for
/// what was recorded, and the publication moves to the post-submit
/// boundary. Red at base `310898d`: `record_command_buffer` returns
/// `Result<(), RendererError>` and flips both handshakes inline
/// (`frames.shadow_readback.ready = true;` at `:2573`,
/// `frames.capture.ready = true;` at `:2692`) — no intent exists to
/// return.
#[test]
fn command_recording_returns_its_copy_intents() {
    let frame = source("src/vulkan/frame.rs");
    assert!(
        frame.contains("RecordedCaptures"),
        "the recorded-copy intent type exists (the recording's return — R1's first change word)"
    );
    let record = source("src/vulkan/frame/record.rs");
    assert!(record.contains("struct RecordedCaptures"));
    let recording = function_body(&record, "fn record_command_buffer(");
    assert!(
        !recording.contains("frames.capture.ready = true;"),
        "the color capture's recording no longer publishes readiness itself \
         (the base's `:2692` flips ready INSIDE the recording, before the \
         fallible end/reset/submit chain)"
    );
    assert!(
        !recording.contains("frames.shadow_readback.ready = true;"),
        "the shadow readback's recording no longer publishes readiness itself \
         (the base's `:2573`)"
    );
}

/// WITNESS (audit R1 — "Publish the pending-to-ready transition,
/// buffer identity and slot only after the queue accepts that command
/// buffer, before presenting"): the publication must sit at the
/// submit SUCCESS boundary — after `submit_command_buffer`'s `?`
/// (queue_submit accepted the buffer) and before `present_image` —
/// so a pre-submit failure (end/reset/submit refused, or the CA-10
/// FrameSubmit fault knob) structurally CANNOT publish. Red at base:
/// no publication call exists anywhere; the publication is the
/// recording's inline flip instead.
#[test]
fn publication_happens_only_after_the_queue_accepts_the_command_buffer() {
    let frame = source("src/vulkan/frame.rs");
    let flow = function_body(&frame, "fn acquire_to_submit(");
    let submit = flow
        .find("submit_command_buffer(")
        .expect("the frame flow submits the recorded buffer");
    let publish = flow
        .find("publish_recorded_captures(")
        .expect("the frame flow publishes the recorded captures");
    assert!(
        publish > submit,
        "the publication runs only AFTER the submission accepted the command \
         buffer (the queue-acceptance boundary), never inside the recording"
    );
    // The recovery path must not publish either: a frame that failed
    // pre-submit releases the acquisition, heals the fence, and
    // leaves the request PENDING for retry.
    let disposal = function_body(&frame, "fn dispose_failed_acquisition(");
    assert!(
        !disposal.contains("publish_recorded_captures("),
        "the failed-frame disposition preserves the request for retry — it \
         never publishes the never-executed copy"
    );
}

/// WITNESS (audit R3 — "The Vulkan specification requires a supported
/// composite-alpha mode" / "Select the first supported composite mode
/// that satisfies the opaque-window policy"): swapchain creation must
/// route `compositeAlpha` through the pure selection over the
/// surface's capabilities table, refusing fail-visibly when the table
/// supports no mode. Red at base: `swapchain.rs:173` requests
/// `OPAQUE` unconditionally — the capabilities are never consulted.
#[test]
fn the_swapchain_negotiates_composite_alpha_against_the_capabilities() {
    let swapchain = source("src/vulkan/swapchain.rs");
    assert!(
        swapchain.contains("resolve_composite_alpha("),
        "swapchain creation routes composite alpha through the selection \
         (the capabilities table is consulted)"
    );
    assert!(
        !swapchain.contains(".composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)"),
        "the unconditional OPAQUE request is gone (the base's `:173` — a \
         capabilities table without OPAQUE made this an unsupported, \
         spec-violating request)"
    );
    assert!(
        swapchain.contains("no supported composite-alpha mode"),
        "an empty capabilities table refuses fail-visibly (the typed \
         refusal names the unusable surface)"
    );
}

/// WITNESS (audit R3 — "Use an unclipped swapchain for full-frame
/// capture ... so make the capture mode explicit"): the swapchain's
/// `clipped` flag must be the EXPLICIT capture-surface mode's
/// resolution (`CaptureSurfacePreference::present_clipped`), set
/// through the renderer's explicit entry — never the unconditional
/// `clipped(true)` the base pins at `:176`. Red at base: clipping is
/// hardcoded on and no mode exists.
#[test]
fn the_swapchains_clipping_is_an_explicit_capture_surface_mode() {
    let swapchain = source("src/vulkan/swapchain.rs");
    assert!(
        swapchain.contains("present_clipped()"),
        "the create-info's clipped flag routes through the capture-surface \
         preference's mapping"
    );
    assert!(
        !swapchain.contains(".clipped(true)"),
        "the unconditional clipping is gone (the base's `:176`)"
    );
    let renderer = source("src/renderer.rs");
    assert!(
        renderer.contains("pub fn set_capture_surface("),
        "the renderer carries the explicit capture-surface mode entry (the \
         audit's 'make the capture mode explicit')"
    );
    let policy = source("src/vulkan/frame.rs");
    assert!(
        policy.contains("capture_surface: CaptureSurfacePreference"),
        "the frame policy threads the live preference (every recreation \
         honors the mode)"
    );
}

// ═══════════════════ the RED witnesses (runtime, held answers) ═══════════════════

/// WITNESS (audit R3 — "Test a capabilities table where OPAQUE is
/// absent"): a surface whose table offers PRE_MULTIPLIED but not
/// OPAQUE must select a SUPPORTED mode — the first entry of the
/// opaque-window policy's preference order the table actually offers.
/// Red at the held answer: today's unconditional OPAQUE request,
/// lifted into the table, answers OPAQUE for a table that does not
/// offer it (the spec violation the audit names).
#[test]
fn a_capabilities_table_without_opaque_selects_a_supported_mode() {
    let choice = resolve_composite_alpha(vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED)
        .expect("a table with a supported mode selects");
    assert_ne!(
        choice.mode,
        vk::CompositeAlphaFlagsKHR::OPAQUE,
        "a table without OPAQUE must never request OPAQUE (the Vulkan spec \
         requires a SUPPORTED composite-alpha mode)"
    );
    assert_eq!(
        choice,
        CompositeAlphaChoice {
            mode: vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED,
            output_alpha: MustBeOne,
        },
        "the PRE_MULTIPLIED fallback carries the alpha-1.0 obligation (the \
         opaque-window policy holds through output alpha 1.0)"
    );
}

/// WITNESS (audit R3 — the empty table): a surface supporting NO
/// composite-alpha mode is unusable — the selection must refuse
/// (`None`), never guess. Red at the held answer: today's request is
/// OPAQUE even against the empty table.
#[test]
fn an_empty_composite_alpha_table_refuses() {
    assert!(
        resolve_composite_alpha(vk::CompositeAlphaFlagsKHR::empty()).is_none(),
        "no supported mode at all is a typed refusal, never a silent guess"
    );
}

/// WITNESS (audit R1 — "a recoverable submit failure can return bytes
/// belonging to a previous capture, or bytes never written by any
/// capture, while reporting success"): a request whose frame recorded
/// the copy but whose submission FAILED BEFORE the queue accepted the
/// buffer must NOT read ready — the copy never executed (the command
/// buffer was reset; the recovery's empty submission can signal the
/// slot fence without any copy running), so the destination holds a
/// previous capture's bytes or none. The request is preserved for
/// retry. Red at the held answer: today's recording IS publication —
/// the handshake flips ready at record time and stays ready through
/// the failed submission.
#[test]
fn a_request_whose_submit_failed_is_not_published() {
    let published = capture_publication(
        CaptureHandshake {
            pending: true,
            ready: false,
            slot: 0,
        },
        RecordedButSubmitFailed,
        3,
    );
    assert_eq!(
        published,
        CaptureHandshake {
            pending: true,
            ready: false,
            slot: 0,
        },
        "a pre-submit failure preserves the request for retry — NEVER \
         publishes the never-executed copy (the stale-bytes defect)"
    );
}

/// WITNESS (audit R1 — "A recovered pre-submit failure should
/// preserve the request for retry"): the RETRY SEQUENCE — a request
/// whose first frame failed before the queue accepted the buffer
/// stays pending, and the NEXT frame that records and submits
/// publishes THAT frame's slot. Red at the held answer: the failed
/// frame already published at record time (slot 3 — the fence the
/// recovery's EMPTY heal submission signals, with the copy never
/// executed), so the retrying frame finds nothing pending and the
/// take would wait a fence whose submission carried no copy.
#[test]
fn a_preserved_request_publishes_on_the_retrying_frame() {
    let pending = CaptureHandshake {
        pending: true,
        ready: false,
        slot: 0,
    };
    let preserved = capture_publication(pending, RecordedButSubmitFailed, 3);
    assert_eq!(
        preserved, pending,
        "the failed frame preserves the request — never publishes the never-executed copy"
    );
    let published = capture_publication(preserved, RecordedAndSubmitted, 5);
    assert_eq!(
        published,
        CaptureHandshake {
            pending: false,
            ready: true,
            slot: 5,
        },
        "the retrying frame publishes with ITS OWN recording slot (the fence \
         that actually proves the copy)"
    );
}

/// WITNESS (audit R3 — "Select the first supported composite mode
/// that satisfies the opaque-window policy"): the preference order's
/// remaining single-mode tables and mixed tables — POST_MULTIPLIED-
/// only and INHERIT-only select their own mode with the alpha-1.0
/// obligation; a mixed table without OPAQUE selects the EARLIEST
/// supported entry; a mixed table with OPAQUE selects OPAQUE. Red at
/// the held answer: today's unconditional OPAQUE request answers
/// OPAQUE for every one of these tables (the unsupported request).
#[test]
fn the_preference_order_selects_the_first_supported_entry() {
    assert_eq!(
        resolve_composite_alpha(vk::CompositeAlphaFlagsKHR::POST_MULTIPLIED),
        Some(CompositeAlphaChoice {
            mode: vk::CompositeAlphaFlagsKHR::POST_MULTIPLIED,
            output_alpha: MustBeOne,
        }),
        "a POST_MULTIPLIED-only table selects post-multiplied — never an \
         unsupported OPAQUE request"
    );
    assert_eq!(
        resolve_composite_alpha(vk::CompositeAlphaFlagsKHR::INHERIT),
        Some(CompositeAlphaChoice {
            mode: vk::CompositeAlphaFlagsKHR::INHERIT,
            output_alpha: MustBeOne,
        }),
        "an INHERIT-only table selects inherit, read conservatively as \
         blending (alpha 1.0)"
    );
    assert_eq!(
        resolve_composite_alpha(
            vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED
                | vk::CompositeAlphaFlagsKHR::POST_MULTIPLIED
                | vk::CompositeAlphaFlagsKHR::INHERIT
        ),
        Some(CompositeAlphaChoice {
            mode: vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED,
            output_alpha: MustBeOne,
        }),
        "the preference order is OPAQUE, then PRE_MULTIPLIED, then \
         POST_MULTIPLIED, then INHERIT (the first SUPPORTED entry wins)"
    );
    assert_eq!(
        resolve_composite_alpha(
            vk::CompositeAlphaFlagsKHR::OPAQUE | vk::CompositeAlphaFlagsKHR::POST_MULTIPLIED
        ),
        Some(CompositeAlphaChoice {
            mode: vk::CompositeAlphaFlagsKHR::OPAQUE,
            output_alpha: IgnoredByCompositor,
        }),
        "OPAQUE wins wherever the table offers it (the policy's first choice)"
    );
}

// ═══════════════════ the GREEN reference pins ═══════════════════

/// REFERENCE PIN (audit R1 — "Publish ... only after the queue
/// accepts that command buffer"): the accepted-submission row
/// publishes — pending clears, ready sets, the recording slot stamps.
/// Green at the base's held answer too (recording publishes): the row
/// the fix keeps, at a new boundary.
#[test]
fn publication_on_the_accepted_submission() {
    let published = capture_publication(
        CaptureHandshake {
            pending: true,
            ready: false,
            slot: 0,
        },
        RecordedAndSubmitted,
        3,
    );
    assert_eq!(
        published,
        CaptureHandshake {
            pending: false,
            ready: true,
            slot: 3,
        },
        "the queue accepted the buffer — the copy is real GPU work the \
         slot's fence will prove; publish with the recording slot stamped"
    );
}

/// REFERENCE PIN (audit R1 — "the request survives deferred frames"
/// and "Preserve valid readbacks if presentation alone fails"): the
/// non-publishing rows leave the handshake untouched — a request no
/// frame recorded yet stays pending (the deferred-frame survival,
/// today's landed semantics), and a PUBLISHED readback stays ready
/// through a later frame's non-publication and through a
/// presentation-only failure. Green at the base's held answer too.
#[test]
fn unrecorded_frames_and_presentation_failures_preserve_the_handshake() {
    let pending_request = CaptureHandshake {
        pending: true,
        ready: false,
        slot: 0,
    };
    assert_eq!(
        capture_publication(pending_request, NotRecordedThisFrame, 3),
        pending_request,
        "a frame that recorded no copy leaves the request pending (the \
         deferred-frame survival)"
    );
    let published = CaptureHandshake {
        pending: false,
        ready: true,
        slot: 2,
    };
    assert_eq!(
        capture_publication(published, PresentFailedAfterPublish, 3),
        published,
        "a presentation-only failure preserves the valid readback (the \
         submission's fence signals regardless of the present)"
    );
    assert_eq!(
        capture_publication(published, NotRecordedThisFrame, 3),
        published,
        "a later frame that records nothing leaves the published readback \
         intact for its take"
    );
}

/// REFERENCE PIN (audit R3 — "Select the first supported composite
/// mode"): the OPAQUE-offering surface selects OPAQUE with the
/// compositor-ignored obligation — the common path, where today's
/// unconditional request happens to be the right answer. Green at
/// the base's held answer too; the fix keeps it first in the
/// preference order.
#[test]
fn an_opaque_surface_selects_opaque() {
    assert_eq!(
        resolve_composite_alpha(
            vk::CompositeAlphaFlagsKHR::OPAQUE | vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED
        ),
        Some(CompositeAlphaChoice {
            mode: vk::CompositeAlphaFlagsKHR::OPAQUE,
            output_alpha: IgnoredByCompositor,
        }),
        "OPAQUE is the policy's first choice wherever the table offers it \
         (alpha ignored by the compositor — no output obligation)"
    );
    assert_eq!(
        resolve_composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE),
        Some(CompositeAlphaChoice {
            mode: vk::CompositeAlphaFlagsKHR::OPAQUE,
            output_alpha: IgnoredByCompositor,
        }),
        "OPAQUE alone selects OPAQUE"
    );
}

/// REFERENCE PIN (audit R3 — "make the capture mode explicit"): the
/// preference maps onto the create-info's `clipped` flag with the
/// DEFAULT preserving today's presentation behavior byte-for-byte
/// (Clipped), and the Unclipped opt-in resolving the deterministic
/// full-frame capture form. Introduced correct in the red commit —
/// pure mapping, green now and after the fix.
#[test]
fn the_capture_surface_preference_maps_to_the_create_info() {
    assert!(Clipped.present_clipped(), "Clipped is today's default");
    assert!(!Unclipped.present_clipped(), "Unclipped is the opt-in");
    assert_eq!(
        engine_renderer::CaptureSurfacePreference::default(),
        Clipped,
        "the default keeps today's clipped presentation (the additive \
         contract — every existing renderer byte-identical until the \
         explicit opt-in)"
    );
}
