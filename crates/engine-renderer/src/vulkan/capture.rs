//! Capture and diagnostics (P4 S4 — design §5.1's capture row): the
//! bounded frame-capture readback (types, destination state, and the
//! single-flight request/take handshake), the shadow-map readback
//! handshake, and the validation-diagnostics queue with its drain (the
//! run summary's environment channel). The production frame path
//! records the readback passes only when the frame state's handshake
//! says so. Pure move from vulkan.rs (stage S4); no logic changed —
//! only location and visibility.

use std::ffi::CStr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use ash::vk;
// L3n: the `ash::vk::Handle` import DIED with its last reader — the
// interior seams' ash→ffi conversions it served (the readback
// identity + fence edges) collapsed at shadow_draw's own migration
// (the ffi side's `from_raw`/`as_raw` are inherent on the
// transcriptions; the remaining `vk::` reads — the refusal message's
// format render + seam 9's Result normalization — are the
// transcriptions'/vk's own inherent paths, no trait needed).

use super::RendererError;
use super::WAIT_TIMEOUT_NS;
use super::context::VulkanContext;
use super::ffi::types;
use super::frame::FrameState;
use super::pipelines::PipelineState;
use super::resources::create_mapped_buffer;
use super::swapchain::SwapchainState;

/// Validation messages from the driver callback: (class, text) where
/// class 2 = error, 1 = warning, 0 = info. Bounded; drained by
/// [`crate::Renderer`] each frame.
static VALIDATION_QUEUE: Mutex<Vec<(u8, String)>> = Mutex::new(Vec::new());

/// Environment messages dropped at the queue's 256-entry bound
/// (RENDER-10's census): counted here, surfaced as ONE synthesized
/// marker by the next drain — a drop at the bound is never silent.
static ENVIRONMENT_DROPPED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Updates to the hint are serialized with queue mutations. An inactive
/// renderer can skip the queue mutex when no environment message is pending.
static ENVIRONMENT_PENDING: AtomicBool = AtomicBool::new(false);

/// Whether the queue holds environment diagnostics awaiting a drain
/// (cheap atomic read — the per-frame drain gate consults this).
pub(crate) fn environment_pending() -> bool {
    ENVIRONMENT_PENDING.load(Ordering::Relaxed)
}

/// Takes the queued messages and clears their hint under the same lock.
/// A nonzero drop census at the bound surfaces here as ONE trailing
/// marker message (RENDER-10): the drain is the run summary's channel,
/// so the bounded queue's losses are diagnosable, never silent.
pub(crate) fn drain_validation_messages() -> Vec<(u8, String)> {
    let mut queue = VALIDATION_QUEUE
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    ENVIRONMENT_PENDING.store(false, Ordering::Relaxed);
    let mut messages = std::mem::take(&mut *queue);
    let dropped = ENVIRONMENT_DROPPED.swap(0, Ordering::Relaxed);
    if dropped > 0 {
        messages.push((
            1,
            format!(
                "{dropped} environment message(s) dropped at the diagnostics \
                 queue's 256-entry bound"
            ),
        ));
    }
    messages
}

/// Records a renderer-observed environment limitation into the
/// validation diagnostics queue (class 1 = warning) — the existing
/// channel every run summary drains, so the limitation is explicitly
/// diagnosable without new architecture (Mac 2 review follow-up B).
/// RENDER-10: neither failure arm is silent — a poisoned mutex
/// recovers the queue (the drain's own `into_inner` discipline: the
/// data is intact, only the locking thread died), a full bound
/// counts into the drop census the next drain surfaces, and the
/// pending hint latches on EVERY arm so an inactive renderer still
/// drains.
pub(super) fn queue_environment_message(text: String) {
    let mut queue = VALIDATION_QUEUE
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if queue.len() < 256 {
        queue.push((1, text));
    } else {
        ENVIRONMENT_DROPPED.fetch_add(1, Ordering::Relaxed);
    }
    ENVIRONMENT_PENDING.store(true, Ordering::Relaxed);
}

pub(super) unsafe extern "system" fn validation_callback(
    severity: types::DebugUtilsMessageSeverityFlagsEXT,
    _types: types::DebugUtilsMessageTypeFlagsEXT,
    data: *const types::DebugUtilsMessengerCallbackDataEXT,
    _user_data: *mut core::ffi::c_void,
) -> types::Bool32 {
    // SAFETY: the debug-utils callback contract — the layer passes
    // a valid `data` pointer for the duration of the call; the null
    // check guards the spec's reserved-null edge before the read.
    if let Some(record) = (!data.is_null()).then(|| unsafe { &*data }) {
        // SAFETY: `p_message` is a spec-guaranteed NUL-terminated
        // string the layer owns for the duration of the callback.
        let text = unsafe { CStr::from_ptr(record.p_message) }
            .to_string_lossy()
            .into_owned();
        let class = if severity.contains(types::DebugUtilsMessageSeverityFlagsEXT::ERROR) {
            2
        } else if severity.contains(types::DebugUtilsMessageSeverityFlagsEXT::WARNING) {
            1
        } else {
            0
        };
        if let Ok(mut queue) = VALIDATION_QUEUE.lock()
            && queue.len() < 256
        {
            queue.push((class, text));
        }
    }
    types::FALSE
}

/// The capture API's supported swapchain formats (the
/// post-orientation hardening's format contract): the 4-byte-per-
/// pixel RGBA8/BGRA8 family — UNORM and sRGB variants share the byte
/// footprint and channel order semantics. Returns the per-pixel byte
/// footprint, or `None` for every format outside the family: a
/// fallback surface format such as `R16G16B16A16_SFLOAT` (8 bytes per
/// pixel) must be REFUSED before any copy command is recorded, never
/// under-allocated and overwritten. The ordinary renderer's
/// surface-format fallback behavior is untouched — only capture
/// refuses.
///
/// L3l (the frame band — the face's own record named this landing):
/// the parameter is the ffi transcription now (the state's format
/// field reads value-identically — the L3e-era interior seam's vk
/// round-trips at the ensure's call sites are same-typed handoffs,
/// DELETED not accumulated; the L3b truth-up law).
pub(crate) fn capture_format_footprint(format: types::Format) -> Option<usize> {
    match format {
        types::Format::B8G8R8A8_UNORM
        | types::Format::B8G8R8A8_SRGB
        | types::Format::R8G8B8A8_UNORM
        | types::Format::R8G8B8A8_SRGB => Some(4),
        _ => None,
    }
}

/// The capture destination's byte length, via checked arithmetic —
/// `None` when the width × height × footprint product overflows
/// usize (the typed [`RendererError::CaptureSizingOverflow`] refusal).
pub(crate) fn capture_byte_len(width: u32, height: u32, footprint: usize) -> Option<usize> {
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(footprint))
}

/// One captured frame's readback (the bounded capture path — the
/// orientation corrective's visual-evidence route).
///
/// The bytes are the swapchain image's texels as presented: tightly
/// packed rows, TOP row first (the framebuffer origin), one pixel per
/// 4 bytes in the swapchain's channel order (`format`). The capture
/// is taken AFTER the frame's render pass and BEFORE presentation —
/// exactly the image the display receives.
#[derive(Debug, Clone)]
pub struct CapturedFrame {
    /// Pixel width.
    pub width: u32,
    /// Pixel height.
    pub height: u32,
    /// Tightly packed RGBA8-family texel rows, top row first.
    pub bytes: Vec<u8>,
    /// The swapchain format the bytes were copied in.
    pub format: CaptureFormat,
}

/// The capture's channel order (the swapchain's picked format).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureFormat {
    /// Byte order B, G, R, A — the renderer's preferred
    /// `B8G8R8A8_UNORM` surface.
    Bgra8,
    /// Byte order R, G, B, A.
    Rgba8,
    /// Any other format: the raw bytes are returned, but
    /// [`CapturedFrame::pixel_rgba`] refuses to interpret them.
    Other,
}

impl CapturedFrame {
    /// The RGBA tuple at pixel `(x, y)` — row 0 is the TOP row, x from
    /// the left (the framebuffer convention; the projection-orientation
    /// regressions assert against this). Panics for `Other` formats.
    pub fn pixel_rgba(&self, x: u32, y: u32) -> [u8; 4] {
        assert!(
            x < self.width && y < self.height,
            "pixel ({x}, {y}) outside the {width}×{height} capture",
            width = self.width,
            height = self.height
        );
        let index = (y * self.width + x) as usize * 4;
        match self.format {
            CaptureFormat::Bgra8 => [
                self.bytes[index + 2],
                self.bytes[index + 1],
                self.bytes[index],
                self.bytes[index + 3],
            ],
            CaptureFormat::Rgba8 => [
                self.bytes[index],
                self.bytes[index + 1],
                self.bytes[index + 2],
                self.bytes[index + 3],
            ],
            CaptureFormat::Other => {
                panic!(
                    "the captured format is not an RGBA8-family format — refusing to guess the channel order"
                )
            }
        }
    }
}

/// The lazily-allocated frame-capture readback state (the orientation
/// corrective): a persistently mapped host-visible destination buffer
/// plus the one-shot request handshake. Allocated on first request and
/// reallocated when the swapchain extent changes; a capture records a
/// layout barrier pair and a CopyImageToBuffer into the frame's own
/// command buffer, so the slot's submission fence proves completion.
pub(crate) struct CaptureState {
    pub(super) buffer: types::Buffer,
    memory: types::DeviceMemory,
    mapped: *mut core::ffi::c_void,
    pub(super) byte_len: usize,
    width: u32,
    height: u32,
    format: types::Format,
    /// A capture was requested for the next recorded frame (survives
    /// deferred frames — retried until a frame actually records).
    pub(super) pending: bool,
    /// A capture was recorded; `take_capture` waits the slot's fence.
    pub(super) ready: bool,
    pub(super) slot: usize,
    /// The most recent refusal or drop (None in the ordinary path) —
    /// set when a pending request is refused or dropped so the frame
    /// can render normally; observable through
    /// [`Renderer::last_capture_refusal`].
    pub(super) last_refusal: Option<RendererError>,
}

impl CaptureState {
    pub(super) fn dead() -> Self {
        Self {
            buffer: types::Buffer::null(),
            memory: types::DeviceMemory::null(),
            mapped: core::ptr::null_mut(),
            byte_len: 0,
            width: 0,
            height: 0,
            format: types::Format::UNDEFINED,
            pending: false,
            ready: false,
            slot: 0,
            last_refusal: None,
        }
    }

    pub(super) fn destroy(&mut self, ctx: &VulkanContext) {
        // Owned by this state — the readback destination's ONE
        // destruction owner (the L2 artifact §2's exactly-once
        // discipline): both destroy sites run only while the device is
        // idle — the frame-state teardown runs after the owning
        // Renderer's device idle (the manifest's ladder), and the
        // ensure reallocation runs only under the single-flight policy
        // (a pending request implies no published capture, and the
        // last take waited its recording slot's fence), so no pending
        // copy reads the mapping. The ORDER is the ash-era order exactly
        // (guarded unmap — then the pointer NULLED — buffer destroy,
        // memory free, handles null; null resets make the destroy
        // exactly-once); the ffi Device wrapper carries the unsafe
        // inside, the contract above is its precondition (the
        // corner.rs/proxy_draw release's exact form).
        if self.buffer != types::Buffer::null() {
            if !self.mapped.is_null() {
                ctx.ffi_device().unmap_memory(self.memory);
            }
            ctx.ffi_device().destroy_buffer(self.buffer);
            self.buffer = types::Buffer::null();
        }
        if self.memory != types::DeviceMemory::null() {
            ctx.ffi_device().free_memory(self.memory);
            self.memory = types::DeviceMemory::null();
        }
        self.mapped = core::ptr::null_mut();
        self.ready = false;
    }

    /// (Re)allocates for the current swapchain extent, OUTSIDE command
    /// recording (the same discipline as the lazy region buffer). A
    /// no-op when the existing buffer already matches. The FORMAT
    /// CONTRACT and the checked sizing run FIRST — pure refusals that
    /// touch no GPU state, so an unsupported surface format (e.g. an
    /// 8-byte-per-pixel fallback) is refused with a typed error before
    /// any allocation or copy command, and the byte length can never
    /// exceed what the format actually requires. The TRANSFER-SOURCE
    /// capability is validated INDEPENDENTLY of destination
    /// reusability (the cache-validation corrective's defect 2): a
    /// recreated swapchain without TRANSFER_SRC is refused even when
    /// the cached destination would otherwise be reused — and the
    /// refusal stays pure (no GPU state is touched). The cache reuse
    /// itself validates the FULL extent (the corrective's defect 1):
    /// width AND height, never just the byte count — 1280×720 and
    /// 960×960 share a pixel count but not a shape, and the reported
    /// capture dimensions must always correspond to the image
    /// actually copied.
    pub(super) fn ensure(
        &mut self,
        ctx: &VulkanContext,
        swapchain: &SwapchainState,
    ) -> Result<(), RendererError> {
        let footprint = capture_format_footprint(swapchain.format).ok_or_else(|| {
            // L3l: the state's format field is the ffi transcription now;
            // the refusal message renders the SAME registry bits through
            // the vk face (the Debug form the message has always used —
            // the error surface's own migration is the final landing's,
            // seam 9's name).
            RendererError::CaptureUnsupportedFormat(format!(
                "{:?}",
                vk::Format::from_raw(swapchain.format.as_raw())
            ))
        })?;
        let width = swapchain.extent.width;
        let height = swapchain.extent.height;
        let needed = capture_byte_len(width, height, footprint)
            .ok_or(RendererError::CaptureSizingOverflow)?;
        if !swapchain.transfer_src_supported {
            return Err(RendererError::NoDevice(
                "the surface's swapchain images do not support TRANSFER_SRC — frame \
                 capture unavailable"
                    .into(),
            ));
        }
        // L3l: the format term compares the cached ffi format against the
        // state's ffi field — same-typed handoff (the L3e-recorded
        // interior seam's from_raw round-trip DELETED, not accumulated —
        // the L3b truth-up law).
        if self.buffer != types::Buffer::null()
            && self.width == width
            && self.height == height
            && self.format == swapchain.format
        {
            return Ok(());
        }
        self.destroy(ctx);
        // resources.rs is migrated (L3g) — the usage flag and the
        // returned handles are this module's currency: the assignment
        // below is a same-typed handoff (the seam collapsed at
        // resources.rs's own landing — the L3d-1 row's designated
        // collapse point, the L3b truth-up law).
        let (buffer, memory, mapped) = create_mapped_buffer(
            ctx,
            // The destination only ever holds the HOST copy the take
            // reads back — TRANSFER_DST is what the copy-into command
            // demands of it (the validation layer's bind contract).
            types::BufferUsageFlags::TRANSFER_DST,
            needed as types::DeviceSize,
        )?;
        self.buffer = buffer;
        self.memory = memory;
        self.mapped = mapped;
        self.byte_len = needed;
        self.width = width;
        self.height = height;
        self.format = swapchain.format;
        Ok(())
    }

    /// The record-time guard predicate (the cache-validation
    /// corrective): the prepared destination may serve the image
    /// being recorded ONLY when the FULL extent (width AND height —
    /// never just the byte count), the format, AND the current
    /// swapchain's TRANSFER-SOURCE capability all match — a
    /// mid-frame swapchain recreation may change the shape, the
    /// format, or the capability between the pre-acquire preparation
    /// and the recording.
    pub(super) fn matches(
        &self,
        width: u32,
        height: u32,
        format: types::Format,
        transfer_src: bool,
    ) -> bool {
        // L3l: the parameter is the ffi transcription now (the face's own
        // record named this landing — the state's format field and the
        // caller's arrays speak it value-identically); the format term is
        // a same-typed comparison (the L3e-era interior conversion
        // DELETED, not accumulated — the L3b truth-up law).
        self.buffer != types::Buffer::null()
            && transfer_src
            && self.width == width
            && self.height == height
            && self.format == format
    }
}

/// Requests that the NEXT recorded frame be copied back to the host.
/// ONE capture outstanding at a time (the bounded single-flight
/// lifecycle policy): refused with a typed error while an earlier
/// request is pending (not yet recorded) or ready-but-unconsumed — a
/// second copy could otherwise overwrite the earlier readback's
/// destination while it is still unconsumed.
pub(crate) fn request_capture(frames: &mut FrameState) -> Result<(), RendererError> {
    if frames.capture.pending || frames.capture.ready {
        return Err(RendererError::CaptureOutstanding);
    }
    frames.capture.last_refusal = None;
    frames.capture.pending = true;
    Ok(())
}

/// Requests the NEXT shadowed frame's shadow-map readback (the 6-F
/// known-answer path): the depth-only pass's map is copied to a host
/// buffer inside that frame's command buffer. Single-flight like the
/// color capture. The handshake lives in the frame state, so the
/// request survives pipeline replacements; the shadow STATE itself
/// must exist (the renderer's request path ensures it). A plain frame
/// (no `shadowed` params) does NOT consume the request — it survives
/// until the next SHADOWED frame runs the depth pass.
pub(crate) fn request_shadow_readback(frames: &mut FrameState) -> Result<(), RendererError> {
    if frames.shadow_readback.pending || frames.shadow_readback.ready {
        return Err(RendererError::CaptureOutstanding);
    }
    frames.shadow_readback.pending = true;
    Ok(())
}

/// Takes the completed shadow-map readback, if one is ready: waits
/// the recording slot's fence (the color capture's take discipline)
/// and returns the map's depths (row-major, row 0 first, one f32 per
/// texel — the D32_SFLOAT bits as written by the depth-only pass).
/// Propagates fence-wait errors; on error `ready` stays true so the
/// caller may retry (exactly `take_capture`'s discipline). Returns
/// `CaptureDropped` if the shadow state (or its buffer) was replaced
/// after the readback recorded — the recording buffer was destroyed
/// with it.
pub(crate) fn take_shadow_readback(
    ctx: &VulkanContext,
    pipes: &mut PipelineState,
    frames: &mut FrameState,
) -> Result<Option<Vec<f32>>, RendererError> {
    if !frames.shadow_readback.ready {
        return Ok(None);
    }
    // If the shadow state was replaced after the readback recorded,
    // the buffer handle changed — the old buffer is gone, and reading
    // the new one's fresh allocation would return undefined data.
    let shadows = match pipes.shadows.as_ref() {
        Some(shadows) => {
            // Interior seam: COLLAPSED at L3n (the L3e-1/L3c-7
            // record's named hold — shadow_draw's own migration) —
            // `readback_buffer()` is the ffi transcription's currency
            // on both sides now (the handshake state's recorded-buffer
            // field is ffi too): a same-typed compare (the era's
            // round-trip DELETED, not accumulated — the L3b truth-up
            // law).
            if shadows.readback_buffer() != frames.shadow_readback.buffer {
                frames.shadow_readback.ready = false;
                return Err(RendererError::CaptureDropped(
                    "the shadow state was replaced after the readback recorded — the recording buffer was destroyed with it".into(),
                ));
            }
            shadows
        }
        None => {
            // The state was replaced after the readback recorded: the
            // buffer holding the copy is gone — a typed drop (the color
            // capture's mismatch path), reported rather than silently
            // empty.
            frames.shadow_readback.ready = false;
            return Err(RendererError::CaptureDropped(
                "the shadow state was replaced before the readback was taken".into(),
            ));
        }
    };
    let slot = frames.shadow_readback.slot;
    // The fence is the recording frame's own — the same fence the next
    // frame on that slot waits. L3n (the L3l-3 record's named hold —
    // shadow_draw's own migration): the frame state's fences and
    // shadow_draw's readback face are the ffi transcription's both —
    // a same-typed handoff (the era's conversion DELETED, not
    // accumulated — the L3b truth-up law).
    let depths = unsafe {
        // SAFETY: the fence is the recording frame's own (the frame
        // state's table entry — a slot fence the recording's submission
        // signaled; the next frame on that slot waits the same handle);
        // `ctx` is the live context (the manifest's Lifetime
        // invariant); the staging fence is this state's own (the
        // callee's documented contract).
        shadows.readback_depths(ctx, frames.in_flight[slot])
    }?;
    // Only clear ready after a successful copy; on error the caller
    // may retry.
    frames.shadow_readback.ready = false;
    Ok(Some(depths))
}

/// The most recent capture refusal or drop, if any — observable for
/// diagnosis; a refused capture never poisons frame synchronization.
pub(crate) fn last_capture_refusal(frames: &FrameState) -> Option<&RendererError> {
    frames.capture.last_refusal.as_ref()
}

/// Takes the completed capture: waits the recording slot's fence (the
/// same fence the next frame waits — a later submission on that slot
/// can only have started after this capture's fence signaled), copies
/// the mapped bytes out, and clears the handshake. `Ok(None)` when no
/// capture is ready.
pub(crate) fn take_capture(
    ctx: &VulkanContext,
    frames: &mut FrameState,
) -> Result<Option<CapturedFrame>, RendererError> {
    if !frames.capture.ready {
        return Ok(None);
    }
    let slot = frames.capture.slot;
    let (byte_len, width, height, captured_format) = {
        let capture = &frames.capture;
        (
            capture.byte_len,
            capture.width,
            capture.height,
            capture.format,
        )
    };
    // The fence is the recording slot's own (the take discipline's
    // wait, the same fence the next frame on that slot waits); the wait
    // is bounded by WAIT_TIMEOUT_NS and proves the recorded copy
    // complete before the read below. COLLAPSED (the review's LOW —
    // L3l flipped frame.rs's `in_flight` to the ffi currency, so the
    // L3l-era raw round-trip here became a NO-OP same-typed
    // conversion; this comment and the direct handoff are the truth):
    // the slot's fence passes straight through. The fence-face census
    // (the review's completion): the consumers of the slot-fence face
    // are capture (here) + frame.rs's acquire/present edges + the
    // swapchain.rs:767 GrowthWindow read (type-correct through the
    // ffi currency — named, no conversion).
    let fences = [frames.in_flight[slot]];
    ctx.ffi_device()
        .wait_for_fences(&fences, true, WAIT_TIMEOUT_NS)
        .map_err(|error| {
            // Interior seam (L2b artifact's seam #9 shape): the wrapper
            // returns the ffi Result; `RendererError::vk` still types
            // the ash Result (the error surface's own migration is the
            // final landing's). The conversion is the registry's own
            // i32 code — value-identical both chains (the L2a parity
            // battery pins the variant values).
            RendererError::vk(
                vk::Result::from_raw(error.as_raw()),
                "wait_for_fences (capture)",
            )
        })?;
    let mut bytes = vec![0u8; byte_len];
    // SAFETY: the fence wait above proved this capture's copy
    // complete, so the mapping holds the frame's bytes; the source
    // is the destination's own live mapping and the read is
    // exactly `byte_len` — the destination's checked size (the
    // ensure ladder's footprint arithmetic).
    unsafe {
        std::ptr::copy_nonoverlapping(
            frames.capture.mapped as *const u8,
            bytes.as_mut_ptr(),
            byte_len,
        );
    }
    frames.capture.ready = false;
    let format = match captured_format {
        types::Format::B8G8R8A8_UNORM | types::Format::B8G8R8A8_SRGB => CaptureFormat::Bgra8,
        types::Format::R8G8B8A8_UNORM | types::Format::R8G8B8A8_SRGB => CaptureFormat::Rgba8,
        _ => CaptureFormat::Other,
    };
    Ok(Some(CapturedFrame {
        width,
        height,
        bytes,
        format,
    }))
}

/// The shadow-map readback's single-flight handshake (the color
/// capture's shape; lives in `FrameState` so a request survives
/// pipeline replacements — the shadow STATE is rebuilt, the request
/// is not). The buffer field pins the producing generation: the
/// readback records with that buffer's handle; `take` returns
/// `CaptureDropped` if the buffer was destroyed (a replacement
/// installed after the recording but before the take).
/// The Debug derive is NOT carried: the handle transcription implements
/// deliberately no Debug (types.rs), and ZERO consumers format this
/// state (verified — the frame-state's fields are read by value, no
/// formatter reaches through) — the L3d proxy bind structs' exact class.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ShadowReadbackState {
    pub(super) pending: bool,
    pub(super) ready: bool,
    pub(super) slot: usize,
    pub(super) buffer: types::Buffer,
}

/// R1 (review-audit, lane `ee/review-g1`): one capture family's
/// publication-visible handshake — the `(pending, ready)` pair plus
/// the recording slot a published capture must stamp. The pure
/// transition below operates on this value; the frame state's two
/// handshakes (`CaptureState`'s inline trio,
/// [`ShadowReadbackState`]) map through it at the publication
/// boundary.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CaptureHandshake {
    /// A capture was requested for a future frame (survives deferred
    /// frames — retried until a frame actually records).
    pub pending: bool,
    /// A recorded copy was PUBLISHED: the queue accepted the command
    /// buffer that carries it, so the slot's fence will prove the
    /// copy complete before the take reads.
    pub ready: bool,
    /// The recording slot of the published capture (whose fence the
    /// take waits).
    pub slot: usize,
}

/// R1: what happened to the frame that a capture family's copy intent
/// rode on — the publication decision's event input. The frame flow's
/// CONTROL FLOW fixes which events can reach the publication boundary
/// (only the accepted-submission arm calls it); the failure events
/// exist so the table they govern is differentially testable and the
/// contract is explicit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureFrameEvent {
    /// The frame recorded this family's copy AND the queue accepted
    /// the command buffer (the submission fence will signal with the
    /// copy complete).
    RecordedAndSubmitted,
    /// The frame recorded this family's copy but the frame FAILED
    /// BEFORE the queue accepted the buffer — `end_command_buffer`,
    /// the slot-fence reset, or `queue_submit` itself refused (or the
    /// CA-10 fault knob fired at the submit boundary). The recorded
    /// commands NEVER execute: the destination buffer still holds a
    /// PREVIOUS capture's bytes, or bytes no capture ever wrote.
    RecordedButSubmitFailed,
    /// This frame recorded no copy for the family — a plain frame
    /// (the shadow request survives until a shadowed frame), a
    /// deferred frame, or the record-time destination-mismatch drop
    /// (which consumes the request itself, with the typed refusal
    /// recorded).
    NotRecordedThisFrame,
    /// The frame submitted and the publication already happened, then
    /// PRESENTATION alone failed (a hard `queue_present` error — the
    /// deferred out-of-date arm is not an error at all): the
    /// submission's readback is valid regardless of what the
    /// presentation engine did with the image.
    PresentFailedAfterPublish,
}

/// R1 — the capture publication transition (the pure state machine):
/// whether a frame's outcome publishes a pending request's recorded
/// copy. The audit's rule: "Publish the pending-to-ready transition,
/// buffer identity and slot ONLY after the queue accepts that command
/// buffer" — so ONLY [`CaptureFrameEvent::RecordedAndSubmitted`]
/// publishes; a pre-submit failure PRESERVES the request for retry
/// (never published, never silently dropped — the recording's copy
/// never executed, so the destination still holds a previous
/// capture's bytes or bytes no capture ever wrote), and a
/// presentation-only failure leaves a published readback intact
/// (the submission's fence signals regardless of what the
/// presentation engine did with the image).
///
/// The wiring contract: the frame flow's CONTROL FLOW guarantees
/// only the accepted-submission arm reaches this table with a
/// recorded intent ([`acquire_to_submit`][super::frame::acquire_to_submit]
/// publishes after `queue_submit` accepted the buffer, before
/// presenting); the failure rows exist so the table they govern is
/// differentially testable and the contract explicit.
pub fn capture_publication(
    handshake: CaptureHandshake,
    event: CaptureFrameEvent,
    slot: usize,
) -> CaptureHandshake {
    match (event, handshake.pending) {
        // The queue accepted the command buffer that carries the
        // copy — the copy is real GPU work this slot's fence will
        // prove complete before the take reads. Publish: the request
        // consumes, readiness lands, the recording slot stamps.
        (CaptureFrameEvent::RecordedAndSubmitted, true) => CaptureHandshake {
            pending: false,
            ready: true,
            slot,
        },
        // Every other outcome preserves the handshake exactly: a
        // pre-submit failure keeps the request PENDING for retry
        // (the copy never executed — publishing would report stale
        // or never-written bytes as success), a frame that recorded
        // nothing for the family leaves a pending request pending
        // (the deferred-frame survival) and a published readback
        // ready (its fence already proves it), and a
        // presentation-only failure cannot un-run the submission.
        _ => handshake,
    }
}

#[cfg(test)]
mod policy_tests {
    use super::*;

    /// The diagnostics queue is a process-global static: every test
    /// that records or drains it serializes here, so their counts
    /// cannot interleave (the tests stay order-independent). The
    /// recover form: a failing queue test's assertion panic must not
    /// poison this lock and cascade into the others.
    static QUEUE_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn environment_enumeration_failure_is_queued_as_a_warning() {
        let _guard = QUEUE_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        // Mac 2 review follow-up B: a loader-enumeration failure must
        // be explicitly diagnosable — it rides the existing validation
        // diagnostics queue the run summary drains.
        drain_validation_messages();
        queue_environment_message("enumeration probe".to_string());
        assert!(environment_pending());
        let queued = drain_validation_messages();
        assert!(!environment_pending());
        assert_eq!(queued, vec![(1, String::from("enumeration probe"))]);
    }

    /// RENDER-10's bound arm: the diagnostics queue is bounded at 256
    /// entries; a message that arrives at the full bound must never
    /// vanish silently — the pending hint stays latched and the next
    /// drain surfaces ONE synthesized census marker naming the count
    /// (the run summary's environment channel stays honest about what
    /// it could not keep).
    #[test]
    fn environment_messages_dropped_at_the_bound_surface_a_census_marker() {
        let _guard = QUEUE_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        drain_validation_messages();
        assert!(!environment_pending());
        for index in 0..256 {
            queue_environment_message(format!("environment message {index}"));
        }
        assert!(environment_pending());
        queue_environment_message("the one past the bound".to_string());
        assert!(
            environment_pending(),
            "a drop at the bound must keep the drain hint latched"
        );
        let drained = drain_validation_messages();
        assert_eq!(
            drained.len(),
            257,
            "the 256 bounded entries plus the overflow census marker"
        );
        assert_eq!(
            drained[256],
            (
                1,
                String::from(
                    "1 environment message(s) dropped at the diagnostics queue's 256-entry bound"
                )
            )
        );
        assert!(!environment_pending());
        // The census cleared with the drain — nothing carries over.
        let again = drain_validation_messages();
        assert!(again.is_empty());
    }

    /// RENDER-10's poison arm: a panic in some other thread while
    /// holding the diagnostics queue's mutex must not silence the
    /// renderer's environment channel — the queue's data is intact
    /// (only the locking thread died), so recording recovers exactly
    /// like the drain already does (`into_inner`), never a silent
    /// drop. Measured std semantics (probed locally): the poison
    /// flag PERSISTS past `into_inner` — every later queue user in
    /// this process locks a poisoned mutex, which the fixed
    /// record/drain pair absorbs by always recovering; at the defect
    /// tree the pre-existing enumeration test goes red alongside
    /// this witness, which is the finding's own blast radius (the
    /// poisoned mutex silences the channel it pins).
    #[test]
    fn a_poisoned_queue_mutex_never_drops_environment_messages() {
        let _guard = QUEUE_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        drain_validation_messages();
        let _ = std::panic::catch_unwind(|| {
            let _guard = VALIDATION_QUEUE.lock().unwrap();
            panic!("poison the diagnostics queue's mutex");
        });
        queue_environment_message("recorded under poison".to_string());
        let drained = drain_validation_messages();
        assert_eq!(
            drained,
            vec![(1, String::from("recorded under poison"))],
            "a poisoned mutex must recover the queue, not drop the message"
        );
    }

    /// The post-orientation hardening's H3 format contract: the
    /// supported set is EXACTLY the 4-byte-per-pixel RGBA8/BGRA8
    /// family; everything else — including the audited 8-byte
    /// fallbacks that would overflow a `width × height × 4`
    /// destination — is refused (typed, before any copy command).
    ///
    /// L3l wiring flip (the DISCLOSED test edit's only movement in
    /// this file): the literals are the ffi transcription's named
    /// constants — the SAME registry codes the vk spellings named (the
    /// constant table's own bytes); the assertion VALUES are unchanged;
    /// the messages render the registry code (the transcription types
    /// carry no Debug — the established ffi-type pattern, L3h-6).
    #[test]
    fn capture_formats_are_the_four_byte_family_only() {
        use super::capture_format_footprint;
        use super::types as ftypes;

        for format in [
            ftypes::Format::B8G8R8A8_UNORM,
            ftypes::Format::B8G8R8A8_SRGB,
            ftypes::Format::R8G8B8A8_UNORM,
            ftypes::Format::R8G8B8A8_SRGB,
        ] {
            assert_eq!(
                capture_format_footprint(format),
                Some(4),
                "the supported family: {}",
                format.as_raw()
            );
        }
        for format in [
            ftypes::Format::R16G16B16A16_SFLOAT,
            ftypes::Format::R16G16B16A16_UNORM,
            ftypes::Format::R32G32B32A32_SFLOAT,
            ftypes::Format::B8G8R8A8_SNORM,
            ftypes::Format::R5G6B5_UNORM_PACK16,
            ftypes::Format::A8B8G8R8_UNORM_PACK32,
        ] {
            assert_eq!(
                capture_format_footprint(format),
                None,
                "outside the family — refused, never under-allocated: {}",
                format.as_raw()
            );
        }
    }

    /// The post-orientation hardening's H3 checked sizing: real
    /// extents fit; the u32-extreme product overflows usize and
    /// refuses rather than wrapping.
    #[test]
    fn capture_sizing_is_checked() {
        use super::capture_byte_len;
        assert_eq!(capture_byte_len(1920, 1080, 4), Some(1920 * 1080 * 4));
        assert_eq!(
            capture_byte_len(u32::MAX, u32::MAX, 4),
            None,
            "u32-extreme extents must refuse instead of wrapping"
        );
    }

    /// The final cache-validation corrective's defect-1 regression: a
    /// cached 1280×720 destination must NOT be reused for a 960×960
    /// swapchain even though the two extents share EXACTLY the same
    /// pixel count (and therefore byte length) — the reported capture
    /// dimensions must always correspond to the image actually
    /// copied. Fail-first at the held candidate: the reuse predicate
    /// compared only the byte length and the format, so this
    /// FAILED before the fix (log cc-failfirst-defect1.log).
    #[test]
    fn capture_cache_reuse_validates_the_full_extent() {
        use super::types as ftypes;
        use super::{CaptureState, capture_byte_len};

        let cached = CaptureState {
            // The state's handle/format fields are the ffi transcriptions
            // since the L3e migration — the same handle value (1) and the
            // same format code as the ash era wrote; L3l: the matches()
            // argument speaks the SAME ffi face now (the interior seam's
            // face flipped with the state's format field — the same
            // registry code, the L3f-4 record's collapse).
            buffer: ftypes::Buffer::from_raw(1),
            byte_len: capture_byte_len(1280, 720, 4).expect("the cached size"),
            width: 1280,
            height: 720,
            format: ftypes::Format::B8G8R8A8_UNORM,
            ..CaptureState::dead()
        };
        // The defect's exact shape: same pixel count, different
        // dimensions — must be rejected.
        assert!(
            !cached.matches(960, 960, ftypes::Format::B8G8R8A8_UNORM, true),
            "a 1280×720 cache must not serve a 960×960 swapchain (same \
             byte count, different shape)"
        );
        // The matching extent still reuses (the positive control —
        // the hot path does not reallocate).
        assert!(cached.matches(1280, 720, ftypes::Format::B8G8R8A8_UNORM, true));
        // A format change is likewise rejected even at the same
        // extent.
        assert!(!cached.matches(1280, 720, ftypes::Format::B8G8R8A8_SRGB, true));
    }

    /// The final cache-validation corrective's defect-2 regression:
    /// the record-time guard requires the CURRENT swapchain's
    /// transfer-source capability even when the destination is
    /// otherwise a perfect match — a recreated swapchain without
    /// TRANSFER_SRC must never reach the image-to-buffer copy. The
    /// same predicate drives `ensure()`'s reuse decision, with the
    /// capability checked FIRST and independently (the refusal stays
    /// pure). Fail-first: with the capability term disabled (the
    /// pre-fix defect form), this test fails (log
    /// cc-failfirst-defect2.log).
    #[test]
    fn capture_record_guard_requires_transfer_source() {
        use super::CaptureState;
        use super::types as ftypes;

        let cached = CaptureState {
            // Same wiring adaptation as the defect-1 witness above: the
            // ffi state fields carry the same handle value and format
            // code; L3l: the matches() argument speaks the same ffi face
            // (the interior seam's face flipped with the state's format
            // field — the same registry code).
            buffer: ftypes::Buffer::from_raw(1),
            byte_len: super::capture_byte_len(1280, 720, 4).expect("the cached size"),
            width: 1280,
            height: 720,
            format: ftypes::Format::B8G8R8A8_UNORM,
            ..CaptureState::dead()
        };
        // The capability loss with an otherwise perfect match: the
        // guard must refuse.
        assert!(
            !cached.matches(1280, 720, ftypes::Format::B8G8R8A8_UNORM, false),
            "a swapchain without TRANSFER_SRC must never be served from the \
             cache, however well it matches"
        );
        // With the capability present, the same match serves (the
        // positive control).
        assert!(cached.matches(1280, 720, ftypes::Format::B8G8R8A8_UNORM, true));
    }
}
