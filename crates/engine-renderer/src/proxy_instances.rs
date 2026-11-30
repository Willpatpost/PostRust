//! The instanced-draw deterministic core (the Cycle 6-E scaffold —
//! see `docs/CYCLE6-6E-BRIEF.md`, swept 2026-11-28, recoverable at
//! `ba46501`): the per-instance transform math,
//! the byte-exact instance-buffer packing, and the capacity
//! discipline for proxy instancing — ONE draw call for N proxies
//! instead of N vertex rebuilds (the O(entities) CPU ceiling from
//! the original renderer audit).
//!
//! THE 6-A PATTERN, APPLIED AGAIN: everything deterministic and pure
//! lives here, fully tested — the transform model, the packing
//! format, and the overflow refusal. The implementer wires the GPU
//! side (the instance-rate vertex input, the instance buffer, the
//! single indexed/instanced draw) and proves output equivalence
//! against the un-instanced path through the capture harness.
//!
//! DETERMINISM CONTRACT: the packed instance bytes are byte-identical
//! on every platform. This is why orientation is a `u16` TURN FRACTION
//! (1/65536 of a full rotation) through [`sin_cos_turn`] — a
//! fixed-order fixed-constant Taylor series over pure IEEE f32
//! arithmetic — and NOT an `f32` radian through `f32::sin`/`cos`:
//! the system libm's trig bits vary across platforms (the repo's
//! standing libm-free discipline), which would make the packed bytes
//! platform-dependent. All packing uses `f32::to_bits` — the exact
//! IEEE bit patterns, little-endian, in a FIXED field order.
//!
//! CAPACITY DISCIPLINE (the D2 ratified policy applied to instances):
//! no partial instance buffers — an over-capacity pack is a TYPED
//! refusal produced BEFORE any byte exists, never a truncated write.

/// The per-draw instance bound. The sustained-load matrix's
/// demonstrated entity range is 1,000–5,000; 4,096 is the initial
/// per-draw bound (one power-of-two above the demonstrated midpoint).
/// Revisitable only with rig evidence, never silently.
pub const MAX_INSTANCES: usize = 4096;

/// One instance's packed size: 24 little-endian f32s — four matrix
/// columns (64 B), one tint vec4 (16 B), and one params vec4 (16 B:
/// x = the POSE BLOCK INDEX — the Era-2 skinning claim on the
/// former forward-compatibility slot, a versioned layout change
/// documented here and in the packed-bytes pin's history; y/z/w stay
/// reserved zeros, claimed only by another versioned change).
pub const INSTANCE_STRIDE: usize = 96;

/// One proxy's placement: a world position, a yaw as a turn fraction
/// (`turn` = units of 1/65536 of a full rotation; 0 faces +X, 16384
/// faces −Z per the pinned convention below), and a uniform scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InstanceTransform {
    /// The instance origin in world space (the proxy mesh's local
    /// origin — the feet for the humanoid proxy, the ground-center
    /// for the vehicle proxy).
    pub pos: [f32; 3],
    /// The yaw as a turn fraction (see the struct docs).
    pub turn: u16,
    /// The uniform scale (must be finite and strictly positive — a
    /// degenerate zero-scale instance is a validation refusal, not a
    /// silently invisible proxy).
    pub scale: f32,
}

/// One drawable proxy instance: the transform plus a per-instance
/// albedo tint (multiplied into the sampled albedo BEFORE the
/// lighting equation — the composition that keeps the 6-B CPU
/// oracle [`crate::lit_scene::lit_surface_color`] directly
/// applicable with `albedo * tint` as its albedo argument).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProxyInstance {
    pub transform: InstanceTransform,
    /// The per-instance albedo tint, each channel in [0, 1].
    pub tint: [f32; 3],
    /// The per-instance ALPHA — the tint vec4's `.a` slot, formerly
    /// the packing's hard-coded 1.0. A VERSIONED-LAYOUT claim of the
    /// Era-2 package C (rain) stage, documented here and in the
    /// packed-bytes pins' history: 1.0 for every OPAQUE kind (the
    /// existing npc/vehicle populations' bytes UNCHANGED — the
    /// re-run byte gates re-verify), the translucent rain kind's
    /// per-streak coverage otherwise. Validated in [0, 1] (never
    /// negative, never non-finite).
    pub alpha: f32,
    /// The instance's POSE BLOCK INDEX into the frame's pose buffer
    /// (the Era-2 skinning path): npc instance i's skin matrices
    /// live at `pose_index * POSE_STRIDE`. Sequential for the
    /// shipped population (one pose block per NPC); the INDEX form
    /// is what makes pose-block DEDUP a later non-breaking change
    /// (several instances sharing one evaluated pose). Vehicles
    /// carry 0 — the plain vehicle pipeline never reads the slot.
    /// Validated at the renderer's populated submit against the
    /// supplied pose bytes (a typed refusal, never a silent clamp).
    pub pose_index: u32,
}

/// The typed pack refusal (the D2 no-partial-overflow discipline).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstancePackError {
    /// More instances than the capacity allows. No bytes were
    /// produced.
    Capacity { capacity: usize, requested: usize },
    /// An instance failed validation at `index`. No bytes were
    /// produced. `field` names the refusing field.
    Invalid { index: usize, field: &'static str },
}

/// The dirty-generation protocol's gate decision (P5 §3.3, A18/R2):
/// whether a generation-gated repack REGENERATED the retained
/// buffer's bytes or REUSED them because the caller declared the
/// population byte-identical to the generation the buffer already
/// holds. The write-side twin (the per-frame-slot stamp gate,
/// [`generation_write_needed`]) consumes the same declared
/// generation independently — the two levels never consult each
/// other, which is exactly why both can be reasoned about (and
/// tested) alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenerationDecision {
    /// The gate missed (or the caller declared generation 0,
    /// always-dirty): the full repack ran and the buffer now holds
    /// the declared generation's bytes.
    Repacked,
    /// The gate hit: the caller's generation equals the buffer's
    /// recorded generation at the same packed byte count, so the
    /// retained bytes ARE the declared bytes — nothing was
    /// regenerated. The debug verify mode
    /// ([`verify_population_generation`]) re-packs and byte-compares
    /// on this arm in debug/test builds, making a missed bump loud.
    Reused,
}

/// T05 (strict audit IV) — the INSTANCE population's source
/// identity: the cheap content-class token the renderer checks
/// BESIDE the generation (the audit's "pointer-derived or
/// caller-declared identity" — this is the pointer-derived form,
/// DERIVED AND RECORDED BY THE RENDERER so no caller convention
/// exists to get wrong). The token is the three kind slices'
/// storage addresses plus their per-kind counts: the provenance
/// evidence of WHO owns the generation space the submission
/// declares into.
///
/// THE COLLISION CONTRACT (what the token makes unrepresentable):
/// two LIVE sources — two independently owned populations
/// interleaving submissions to one renderer, the audit's exact
/// scenario — cannot present the same token, because live
/// allocations occupy distinct addresses. A source that MOVES its
/// storage (growth past capacity, a rebuild into a fresh Vec)
/// presents a new token and is re-admitted: one redundant repack,
/// the safe direction, never a stale skip. The only token two
/// sources can share is the ALL-EMPTY token (every empty slice of
/// the same element type dangles at the same alignment address) —
/// and its packed payload is zero bytes, so a reuse against it is
/// vacuously correct.
///
/// THE LIFETIME SCOPE BESIDE THE TOKEN (R1, D-EE-11 — the recycling
/// residual CLOSED): allocator address recycling — source A dropped,
/// source B's Vecs later allocated at A's exact addresses with the
/// same counts and a colliding generation — can still present A's
/// token; a pointer-derived token alone cannot see a lifetime end.
/// The renderer's records therefore hold, beside each generation
/// record, the population's CONTENT DIGEST
/// ([`population_digest`] — FNV-1a over the same byte stream the
/// packing writes), and a would-reuse at a matching token and
/// generation must ALSO match the recorded digest, else the half's
/// record resets to unknown and re-admits (fail-safe: one redundant
/// repack, the safe direction, never a stale skip). A recycled
/// address thus cannot inherit a prior source's VALIDATED GENERATION
/// whenever the content differs — the only case that matters; a
/// recycled source with byte-identical content reuses
/// vacuously-correctly (the retained bytes ARE its bytes). This also
/// closes the T05-documented missed-bump release trade (an in-place
/// content change at a stable generation now re-admits instead of
/// rendering stale). The remaining theoretical residual is a 64-bit
/// FNV collision between different contents (~2⁻⁶⁴ per comparison;
/// the debug/test missed-bump verify still byte-compares every reuse
/// as the exact backstop); the audit's revision-scoped population
/// handle (a renderer-minted, caller-held key) remains the future
/// hardening for callers that want identity with no content scan at
/// all.
///
/// The token never enters packed bytes, digests, or pins — it is
/// gate-only metadata (plain `usize` addresses, no pointers, no
/// unsafe).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InstanceSourceToken {
    /// The npc kind slice's storage address (0 only in the default
    /// record — a real slice's address, empty or not, is nonzero).
    npc: usize,
    /// The vehicle kind slice's storage address.
    vehicle: usize,
    /// The rain kind slice's storage address.
    rain: usize,
    /// The per-kind counts — the draw-shape facts the indirect
    /// command block is a pure function of (folded here so a
    /// partition change at a stable total is a re-admission, not a
    /// byte-length-invisible skip).
    npc_count: usize,
    vehicle_count: usize,
    rain_count: usize,
}

impl InstanceSourceToken {
    /// Derives the token from a submission's borrowed kind slices —
    /// the one construction path (the renderer's adapter is its
    /// only caller; the fields stay private so no caller can forge
    /// or guess a token).
    pub fn of(npc: &[ProxyInstance], vehicle: &[ProxyInstance], rain: &[ProxyInstance]) -> Self {
        Self {
            npc: npc.as_ptr() as usize,
            vehicle: vehicle.as_ptr() as usize,
            rain: rain.as_ptr() as usize,
            npc_count: npc.len(),
            vehicle_count: vehicle.len(),
            rain_count: rain.len(),
        }
    }
}

/// The dirty-generation protocol's WRITE gate (P5 §3.3, A18/R2):
/// whether a frame slot's mapped region must receive this frame's
/// bytes. The slot's stamp records the generation whose bytes it
/// last consumed — written ONLY together with those bytes — so a
/// matching nonzero generation PROVES the region already holds
/// byte-identical bytes (the ping-pong hazard is why the stamps are
/// PER-SLOT: with FRAMES_IN_FLIGHT = 2 a stable population pays one
/// write per slot per generation and then zero). Generation 0 is
/// ALWAYS-DIRTY (today's behavior for every caller that has not
/// opted in) and therefore always writes.
///
/// Pure — the frame flow's upload site and the census's write leg
/// both consume this ONE decision function (the upload-policy unit
/// class; the oracle harness in `vulkan/frame.rs` pins it against
/// the always-write path).
pub fn generation_write_needed(stamp: u64, generation: u64) -> bool {
    // 0 = always-dirty: no stamp can vouch for it, and a generation-0
    // write RESETS the stamp to 0 so a later opted-in generation can
    // never skip against a slot holding some other caller's bytes.
    generation == 0 || stamp != generation
}

/// T02 (strict audit IV, §2.3 of the lifecycle design): the
/// EXTENDED pure decision function — the per-slot population write
/// gate with the carve's ALLOCATION EPOCH beside the generation.
/// Write iff `generation == 0` (always-dirty), OR the stamp's EPOCH
/// differs from the live carve's epoch (a REPLACED carve — growth
/// commit or pipeline replacement — can never inherit a previous
/// identity's stamp: the minted epochs never repeat, and the stamps'
/// 0 means unknown), OR the generations differ (the bare rule). The
/// carve comparison happens at the call site where the live epoch is
/// readable; THIS function is the pure decision both consume (the
/// oracle harness in `vulkan/frame.rs` pins it against the
/// always-write path, epoch arms included).
///
/// Composes with T05's submission-time clears (the identity window —
/// a repacked buffer clears the stamps) and the frame flow's
/// growth-delta belt: the epoch is the RESOURCE-window correctness
/// bearer, the clears close the identity window, and the belt is
/// defense-in-depth.
pub fn population_write_needed(
    stamp_epoch: u64,
    stamp_generation: u64,
    carve_epoch: u64,
    generation: u64,
) -> bool {
    generation == 0 || stamp_epoch != carve_epoch || stamp_generation != generation
}

/// The deterministic sine/cosine of a turn fraction (the libm-free
/// turn trigonometry — quadrant reduction plus fixed-order
/// fixed-constant Taylor series, pure IEEE f32 arithmetic; the
/// determinism contract in this module's header leans on it).
/// MOVED to the engine-animation crate at E-S1 (the animation
/// core's rotations and this module's instance packing share the
/// ONE implementation — the convention exists exactly once; its
/// known-answer tests moved with it) and re-exported here to hold
/// the existing `engine_renderer::proxy_instances::sin_cos_turn`
/// import path (the slice's test oracles among the consumers).
pub use engine_animation::sin_cos_turn;

/// The instance transform as four COLUMN-MAJOR matrix columns (the
/// WGSL `mat4x4` constructor's order — the same convention the
/// shader's `mat4x4<f32>(i_col0, i_col1, i_col2, i_col3)` consumes).
/// The composition is T·R·S: scale first, then the yaw about +Y,
/// then the translation. THE PINNED CONVENTION: at a quarter turn
/// (turn = 16384), +X maps to −Z (right-handed, Y-up; the known-
/// answer test pins it).
pub fn instance_columns(transform: &InstanceTransform) -> [[f32; 4]; 4] {
    // sin_cos_turn returns (sin, cos) — mind the binding order.
    let (s, c) = sin_cos_turn(transform.turn);
    let k = transform.scale;
    [
        [c * k, 0.0, -s * k, 0.0],
        [0.0, k, 0.0, 0.0],
        [s * k, 0.0, c * k, 0.0],
        [transform.pos[0], transform.pos[1], transform.pos[2], 1.0],
    ]
}

impl ProxyInstance {
    /// The R4-style input contract: finite position/scale, strictly
    /// positive scale, tint channels in [0, 1], alpha finite in
    /// [0, 1]. Returns the refusing field name, or `None` when
    /// valid.
    pub fn validate(&self) -> Option<&'static str> {
        let t = &self.transform;
        if !t.pos.iter().all(|v| v.is_finite()) {
            return Some("pos");
        }
        if !t.scale.is_finite() || t.scale <= 0.0 {
            return Some("scale");
        }
        if !self
            .tint
            .iter()
            .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
        {
            return Some("tint");
        }
        if !self.alpha.is_finite() || !(0.0..=1.0).contains(&self.alpha) {
            return Some("alpha");
        }
        None
    }
}

/// Emits one instance's bytes in the fixed field order (the four
/// matrix columns, tint rgb + the instance alpha, then the params
/// vec4: the pose block index as an f32 bit pattern followed by
/// three reserved zero f32s — the Era-2 claim on the former
/// all-zero slot, a versioned layout change never a silent reuse).
/// THE ONE FIELD ORDER both the packing and the R1 content digest
/// consume — written once here so [`population_digest`] can never
/// drift from the packed bytes (a field the packing writes is a
/// field the digest sees, by construction, not by duplication).
fn emit_instance_bytes(mut write: impl FnMut(&[u8]), instance: &ProxyInstance) {
    for column in instance_columns(&instance.transform) {
        for value in column {
            write(&value.to_bits().to_le_bytes());
        }
    }
    for value in [
        instance.tint[0],
        instance.tint[1],
        instance.tint[2],
        instance.alpha,
    ] {
        write(&value.to_bits().to_le_bytes());
    }
    // The params vec4: x = the pose index (exact in f32 up to 2^24
    // blocks — far beyond MAX_INSTANCES), y/z/w reserved zeros.
    let pose_index = instance.pose_index as f32;
    write(&pose_index.to_bits().to_le_bytes());
    write(&[0u8; 12]);
}

/// Appends one instance's bytes (the packing's sink — see
/// [`emit_instance_bytes`] for the field order; the byte layout
/// exists exactly once).
fn append_instance_bytes(bytes: &mut Vec<u8>, instance: &ProxyInstance) {
    emit_instance_bytes(|chunk| bytes.extend_from_slice(chunk), instance);
}

/// The FNV-1a 64-bit constants (the repo's standard — the packed-
/// bytes pin below and the pose sequence digest use the same pair).
/// R7: crate-visible — the pose half's fold (animation.rs) and the
/// adapter's standalone pose digest (submission.rs) share this ONE
/// home (the pair existed twice before; a third copy would drift).
pub(crate) const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
pub(crate) const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// R1 (D-EE-11) — the INSTANCE population's content digest: FNV-1a
/// over the SAME byte stream [`repack_populations`] writes (through
/// [`emit_instance_bytes`]'s one field order — the digest equals the
/// FNV of the population's packed bytes by construction). This is
/// the lifetime-scoped half of the population identity: the renderer
/// records it beside each generation record
/// ([`crate::submission`]'s adapter) and re-admits on divergence, so
/// a recycled address (or any missed bump) cannot inherit a prior
/// source's validated generation — see
/// [`InstanceSourceToken`]'s docs for the full contract. Pure,
/// deterministic, platform-independent; gate-only metadata that
/// never enters the packed bytes or the capture pins. Validation is
/// NOT this function's business (the repack's own typed refusals
/// own it) — a digest may be taken of a population that later
/// refuses.
pub fn population_digest(
    npc: &[ProxyInstance],
    vehicle: &[ProxyInstance],
    rain: &[ProxyInstance],
) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    for instance in npc.iter().chain(vehicle).chain(rain) {
        emit_instance_bytes(
            |chunk| {
                for &byte in chunk {
                    hash ^= byte as u64;
                    hash = hash.wrapping_mul(FNV_PRIME);
                }
            },
            instance,
        );
    }
    hash
}

/// Packs `instances` into the instance-buffer bytes (little-endian
/// f32 bit patterns, the fixed field order: column 0, 1, 2, 3, tint
/// rgb + the instance alpha, then the params vec4 — pose index +
/// three reserved zero f32s). Byte-identical on
/// every platform for the same input — the packing is pure IEEE
/// arithmetic and `to_bits`. Validation and capacity refusal happen
/// BEFORE any byte exists (no partial buffers, ever).
pub fn pack_instances(instances: &[ProxyInstance]) -> Result<Vec<u8>, InstancePackError> {
    pack_instances_bounded(instances, MAX_INSTANCES)
}

/// The bounded form: the caller-supplied capacity is the draw's
/// instance-buffer capacity (a typed refusal above it, never a
/// truncation).
pub fn pack_instances_bounded(
    instances: &[ProxyInstance],
    capacity: usize,
) -> Result<Vec<u8>, InstancePackError> {
    if instances.len() > capacity {
        return Err(InstancePackError::Capacity {
            capacity,
            requested: instances.len(),
        });
    }
    for (index, instance) in instances.iter().enumerate() {
        if let Some(field) = instance.validate() {
            return Err(InstancePackError::Invalid { index, field });
        }
    }
    let mut bytes = Vec::with_capacity(instances.len() * INSTANCE_STRIDE);
    for instance in instances {
        append_instance_bytes(&mut bytes, instance);
    }
    Ok(bytes)
}

/// Repacks the three proxy populations — `npc` then `vehicle` then
/// `rain`, the FIXED per-frame buffer order (the Era-2 package C
/// rain kind appends LAST, after vehicle, never between) — INTO
/// `buffer` in place (the F-05 retained-buffer discipline applied to
/// the instance bytes: the Vec is cleared and refilled, so its
/// capacity from the first populated frames is reused every frame —
/// no per-frame allocation or growth; the byte content is identical
/// to the allocating form concatenated in the same order). All three
/// populations are validated BEFORE the clear: a typed refusal
/// leaves the previous frame's bytes intact — an atomic repack,
/// never a partial buffer.
///
/// The bound is [`MAX_INSTANCES`] TOTAL across all three kinds (the
/// sustained-load entity range the constant documents: one frame's
/// whole population, not per kind), because one slot region of the
/// GPU instance buffer holds exactly that many packed instances.
/// The total is hand-summed over the FIXED kind set (`npc` +
/// `vehicle` + `rain`): adding a new kind to this repack means
/// extending the sum AND re-deriving the sustained-load total
/// against [`MAX_INSTANCES`] — the slot region does not grow with
/// the kind count, so a fourth kind consumes the same fixed budget,
/// and only the capacity refusal (fired once the new sum exceeds
/// the bound) catches the overcommit.
pub fn repack_populations(
    buffer: &mut Vec<u8>,
    npc: &[ProxyInstance],
    vehicle: &[ProxyInstance],
    rain: &[ProxyInstance],
) -> Result<(), InstancePackError> {
    repack_populations_bounded(buffer, npc, vehicle, rain, MAX_INSTANCES)
}

/// The bounded form (P5 §1.3, A11/R1): the caller-supplied cap is
/// the CONFIGURED budget ([`crate::config::InstanceCapacity`] —
/// the renderer's construction-time config, default
/// [`MAX_INSTANCES`]), the typed refusal's boundary. The refusal
/// itself is byte-identical to the constant-bounded form at the
/// same cap — same error shape, same payloads — because the CAP,
/// never the current carve, is the boundary: the GPU instance
/// carve grows toward this cap on demand (the overlay's reserve
/// pattern), so an in-cap population always fits the carve by the
/// time the bytes are written.
pub fn repack_populations_bounded(
    buffer: &mut Vec<u8>,
    npc: &[ProxyInstance],
    vehicle: &[ProxyInstance],
    rain: &[ProxyInstance],
    capacity: usize,
) -> Result<(), InstancePackError> {
    let total = validate_population(npc, vehicle, rain, capacity)?;
    buffer.clear();
    buffer.reserve(total * INSTANCE_STRIDE);
    for instance in npc.iter().chain(vehicle).chain(rain) {
        append_instance_bytes(buffer, instance);
    }
    Ok(())
}

/// R6 — the instance half's capacity preflight: the typed refusal
/// the full repack and the generation-gated form share (via
/// [`validate_population`]), extracted as ONE construction so the
/// submission adapter can run it BEFORE any digest, identity record,
/// or buffer byte is touched (the transactional admission — see
/// `submission.rs`'s adapter). The bound is the CONFIGURED cap
/// ([`crate::config::InstanceCapacity`]), never the current carve.
pub(crate) fn ensure_instance_capacity(
    capacity: usize,
    requested: usize,
) -> Result<(), InstancePackError> {
    if requested > capacity {
        return Err(InstancePackError::Capacity {
            capacity,
            requested,
        });
    }
    Ok(())
}

/// R7 — writes one instance's bytes at `offset` (the sparse-update
/// path's element replacement): the SAME emission the packing, the
/// content digest, and [`write_instance_bytes_at`]'s span accounting
/// consume — the byte layout exists exactly once. The caller
/// guarantees `offset + INSTANCE_STRIDE <= buffer.len()` (the
/// snapshot's packed halves are pre-sized).
pub fn write_instance_bytes_at(buffer: &mut [u8], offset: usize, instance: &ProxyInstance) {
    let mut cursor = offset;
    emit_instance_bytes(
        |chunk| {
            buffer[cursor..cursor + chunk.len()].copy_from_slice(chunk);
            cursor += chunk.len();
        },
        instance,
    );
}

/// The shared validation half (P5 §3.3, A18/R2): the capacity check
/// plus the per-instance field validation, in the repack's own fixed
/// chained order (npc then vehicle then rain — the refusal payloads'
/// index arithmetic crosses the kind boundaries exactly the way the
/// full repack's does). Extracted so the full repack and the
/// generation-gated form validate through ONE implementation — the
/// "byte layout exists exactly once" discipline applied to the
/// refusal contract.
fn validate_population(
    npc: &[ProxyInstance],
    vehicle: &[ProxyInstance],
    rain: &[ProxyInstance],
    capacity: usize,
) -> Result<usize, InstancePackError> {
    let total = npc.len() + vehicle.len() + rain.len();
    ensure_instance_capacity(capacity, total)?;
    for (index, instance) in npc.iter().chain(vehicle).chain(rain).enumerate() {
        if let Some(field) = instance.validate() {
            return Err(InstancePackError::Invalid { index, field });
        }
    }
    Ok(total)
}

/// The dirty-generation protocol's CPU half (P5 §3.3, A18/R2 — the
/// design's caller-owned generation): the full validation ALWAYS
/// runs (the typed refusals stay per-frame — a declared-identical
/// population that no longer validates still refuses, fail-visible),
/// and the byte REGENERATION is gated on the caller's declared
/// `generation`. `buffer_generation` records which generation's
/// bytes the retained `buffer` holds (0 = unknown — every
/// generation-0 submission resets it, so an opted-in caller can
/// never reuse a buffer holding some other population's bytes). The
/// count guard (`buffer.len() == total * INSTANCE_STRIDE`) is the
/// packed-byte footprint of the declared population — a same-count
/// collision between two distinct opted-in populations remains the
/// documented ownership hazard (the generation space belongs to the
/// population source), caught in debug/test by
/// [`verify_population_generation`].
///
/// THE FULL-REPACK FALLBACK is [`repack_populations_bounded`] —
/// unchanged, byte-identical, and exactly what this function runs on
/// every gate miss. Generation 0 delegates to it unconditionally
/// (today's behavior).
pub fn repack_populations_generation(
    buffer: &mut Vec<u8>,
    npc: &[ProxyInstance],
    vehicle: &[ProxyInstance],
    rain: &[ProxyInstance],
    capacity: usize,
    generation: u64,
    buffer_generation: &mut u64,
) -> Result<GenerationDecision, InstancePackError> {
    repack_populations_generation_combined(
        buffer,
        npc,
        vehicle,
        rain,
        capacity,
        generation,
        buffer_generation,
        None,
    )
}

/// R7 — the combined fallback: the generation-gated repack with the
/// content digest FOLDED into the same emit pass. `digest` is the
/// sink: `Some(&mut u64)` folds the FNV-1a over the packed bytes as
/// they are emitted (the digest equals [`population_digest`] of the
/// same inputs by construction — one pass, not two); `None` packs
/// exactly like the plain form (no digest work — the census's
/// packing leg stays the packing alone, and the adapter supplies
/// `None` whenever it already computed the digest this frame or the
/// generation-zero admission omitted it). Validation, capacity
/// refusal, the reuse gate, and the emitted bytes are IDENTICAL to
/// [`repack_populations_generation`] — the one implementation the
/// plain form delegates to.
#[allow(clippy::too_many_arguments)]
pub fn repack_populations_generation_combined(
    buffer: &mut Vec<u8>,
    npc: &[ProxyInstance],
    vehicle: &[ProxyInstance],
    rain: &[ProxyInstance],
    capacity: usize,
    generation: u64,
    buffer_generation: &mut u64,
    digest: Option<&mut u64>,
) -> Result<GenerationDecision, InstancePackError> {
    let total = validate_population(npc, vehicle, rain, capacity)?;
    if generation != 0
        && *buffer_generation == generation
        && buffer.len() == total * INSTANCE_STRIDE
    {
        return Ok(GenerationDecision::Reused);
    }
    buffer.clear();
    buffer.reserve(total * INSTANCE_STRIDE);
    match digest {
        Some(sink) => {
            // The fold: the same chunks the packing writes feed the
            // hash — the digest of the packed bytes, one pass.
            let mut hash = FNV_OFFSET_BASIS;
            for instance in npc.iter().chain(vehicle).chain(rain) {
                emit_instance_bytes(
                    |chunk| {
                        buffer.extend_from_slice(chunk);
                        for &byte in chunk {
                            hash ^= byte as u64;
                            hash = hash.wrapping_mul(FNV_PRIME);
                        }
                    },
                    instance,
                );
            }
            *sink = hash;
        }
        None => {
            for instance in npc.iter().chain(vehicle).chain(rain) {
                append_instance_bytes(buffer, instance);
            }
        }
    }
    *buffer_generation = generation;
    Ok(GenerationDecision::Repacked)
}

/// THE MISSED-BUMP DEBUG VERIFY (P5 §3.3's mandated mitigation — the
/// independent reference path): re-packs `npc`/`vehicle`/`rain`
/// through the FULL-REPACK fallback and byte-compares against
/// `buffer`, panicking loudly on divergence. This is the
/// stale-generation hazard made audible: a caller that changed its
/// population without bumping the generation renders the prior
/// population in release — this function is what catches it in
/// debug and test builds (the submission adapter invokes it on every
/// reuse under `cfg(any(debug_assertions, test))`, never in a
/// release production frame). Always compiled so the red-then-green
/// witness can run in every test profile.
pub fn verify_population_generation(
    buffer: &[u8],
    npc: &[ProxyInstance],
    vehicle: &[ProxyInstance],
    rain: &[ProxyInstance],
    capacity: usize,
) -> Result<(), InstancePackError> {
    let mut reference = Vec::with_capacity(buffer.len());
    repack_populations_bounded(&mut reference, npc, vehicle, rain, capacity)?;
    assert_eq!(
        reference, buffer,
        "MISSED BUMP (P5 §3.3): a population declared unchanged \
         (generation reuse) repacked to different bytes — bump the \
         population's generation when its inputs change"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pinned matrix convention: identity at zero turn/scale 1;
    /// the quarter turn maps +X to −Z (the documented right-handed
    /// Y-up convention); scale multiplies; translation adds.
    #[test]
    fn instance_columns_identity_quarter_scale_translate() {
        let identity = InstanceTransform {
            pos: [0.0, 0.0, 0.0],
            turn: 0,
            scale: 1.0,
        };
        let cols = instance_columns(&identity);
        assert_eq!(cols[0], [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(cols[1], [0.0, 1.0, 0.0, 0.0]);
        assert_eq!(cols[2], [0.0, 0.0, 1.0, 0.0]);
        assert_eq!(cols[3], [0.0, 0.0, 0.0, 1.0]);

        // The quarter turn: +X -> -Z, +Z -> +X (columns are the
        // basis images; tolerance covers the Taylor truncation).
        let quarter = InstanceTransform {
            pos: [0.0; 3],
            turn: 16384,
            scale: 1.0,
        };
        let cols = instance_columns(&quarter);
        assert!(cols[0][0].abs() < 1e-5, "col0.x ~ 0");
        assert!(
            (cols[0][2] + 1.0).abs() < 1e-5,
            "+X maps to -Z: {:?}",
            cols[0]
        );
        assert!(
            (cols[2][0] - 1.0).abs() < 1e-5,
            "+Z maps to +X: {:?}",
            cols[2]
        );

        // Scale doubles the basis columns; translation lands in
        // column 3 untouched.
        let scaled = InstanceTransform {
            pos: [10.0, 20.0, 30.0],
            turn: 0,
            scale: 2.0,
        };
        let cols = instance_columns(&scaled);
        assert_eq!(cols[0], [2.0, 0.0, 0.0, 0.0]);
        assert_eq!(cols[3], [10.0, 20.0, 30.0, 1.0]);
    }

    /// Determinism and order sensitivity: the same list packs
    /// byte-identically; a reordered list packs differently (the
    /// buffer order IS the draw order — caller-owned, documented).
    #[test]
    fn pack_instances_deterministic_and_order_sensitive() {
        let a = ProxyInstance {
            transform: InstanceTransform {
                pos: [1.0, 0.0, 2.0],
                turn: 1000,
                scale: 1.0,
            },
            tint: [0.5, 0.5, 0.5],
            alpha: 1.0,
            pose_index: 7,
        };
        let b = ProxyInstance {
            transform: InstanceTransform {
                pos: [-3.0, 0.0, 4.0],
                turn: 40000,
                scale: 2.0,
            },
            tint: [1.0, 0.0, 0.0],
            alpha: 1.0,
            pose_index: 0,
        };
        let first = pack_instances(&[a, b]).unwrap();
        let second = pack_instances(&[a, b]).unwrap();
        assert_eq!(first, second, "byte-identical across calls");
        assert_eq!(first.len(), 2 * INSTANCE_STRIDE);
        let reordered = pack_instances(&[b, a]).unwrap();
        assert_ne!(first, reordered, "the instance order is significant");
    }

    /// The capacity discipline: at-capacity packs; over-capacity is
    /// the TYPED refusal (never truncation); an invalid instance is
    /// the typed per-field refusal. Both refusals produce zero bytes.
    #[test]
    fn pack_instances_bounded_typed_refusals() {
        let valid = ProxyInstance {
            transform: InstanceTransform {
                pos: [0.0; 3],
                turn: 0,
                scale: 1.0,
            },
            tint: [1.0; 3],
            alpha: 1.0,
            pose_index: 0,
        };
        let at_capacity: Vec<_> = vec![valid; 8];
        assert!(pack_instances_bounded(&at_capacity, 8).is_ok());
        let over: Vec<_> = vec![valid; 9];
        assert_eq!(
            pack_instances_bounded(&over, 8),
            Err(InstancePackError::Capacity {
                capacity: 8,
                requested: 9
            })
        );
        let mut invalid = valid;
        invalid.tint = [f32::NAN, 0.0, 0.0];
        assert_eq!(
            pack_instances(&[valid, invalid]),
            Err(InstancePackError::Invalid {
                index: 1,
                field: "tint"
            })
        );
        let mut zero_scale = valid;
        zero_scale.transform.scale = 0.0;
        assert_eq!(
            pack_instances(&[zero_scale]),
            Err(InstancePackError::Invalid {
                index: 0,
                field: "scale"
            })
        );
        // The Era-2 package C alpha claim: the per-instance alpha is
        // validated like the tint channels — outside [0, 1] and
        // non-finite are typed refusals, never a silent clamp.
        let mut alpha_high = valid;
        alpha_high.alpha = 1.5;
        assert_eq!(
            pack_instances(&[alpha_high]),
            Err(InstancePackError::Invalid {
                index: 0,
                field: "alpha"
            })
        );
        let mut alpha_nan = valid;
        alpha_nan.alpha = f32::NAN;
        assert_eq!(
            pack_instances(&[alpha_nan]),
            Err(InstancePackError::Invalid {
                index: 0,
                field: "alpha"
            })
        );
    }

    /// The alpha slot's own pin (the Era-2 package C claim on the
    /// tint vec4's `.a`): a NON-1.0 alpha lands in the packed bytes
    /// at the former hard-coded-1.0 offset (76..80 — the tint vec4's
    /// tail), two instances differing ONLY in alpha pack
    /// differently, and the opaque 1.0 default reproduces the
    /// former bytes exactly (the existing populations' pin).
    #[test]
    fn alpha_packs_into_the_tint_slot() {
        let instance = |alpha: f32| ProxyInstance {
            transform: InstanceTransform {
                pos: [0.0; 3],
                turn: 0,
                scale: 1.0,
            },
            tint: [1.0; 3],
            alpha,
            pose_index: 0,
        };
        let bytes = pack_instances(&[instance(0.5)]).unwrap();
        let packed_alpha = f32::from_le_bytes(bytes[76..80].try_into().unwrap());
        assert_eq!(packed_alpha, 0.5, "the alpha rides the tint vec4's .a");
        assert_eq!(
            bytes[80..INSTANCE_STRIDE].len(),
            16,
            "the params vec4 tail is untouched by the claim"
        );
        assert_ne!(
            pack_instances(&[instance(0.5)]).unwrap(),
            pack_instances(&[instance(0.25)]).unwrap(),
            "the alpha is significant in the bytes"
        );
        // The opaque default: alpha 1.0 reproduces the former
        // hard-coded slot bit-for-bit.
        assert_eq!(
            f32::from_le_bytes(
                pack_instances(&[instance(1.0)]).unwrap()[76..80]
                    .try_into()
                    .unwrap()
            ),
            1.0
        );
    }

    /// THE CROSS-PLATFORM BYTE PIN: a fixed instance list packs to a
    /// byte sequence whose FNV-1a hash is this pinned u64 (measured
    /// actual; Linux/macOS CI asserting the same value IS the
    /// cross-platform determinism proof — the fingerprint-pin
    /// discipline applied to the instance buffer). Spot-bytes pin
    /// the field layout for diagnosability.
    #[test]
    fn packed_bytes_fnv_pin() {
        let instances = [
            ProxyInstance {
                transform: InstanceTransform {
                    pos: [12.5, 0.0, -7.25],
                    turn: 16384,
                    scale: 1.0,
                },
                tint: [0.9, 0.8, 0.7],
                alpha: 1.0,
                pose_index: 3,
            },
            ProxyInstance {
                transform: InstanceTransform {
                    pos: [-1.0, 0.0, 3.0],
                    turn: 49152,
                    scale: 2.0,
                },
                tint: [0.1, 0.2, 0.3],
                alpha: 1.0,
                pose_index: 1,
            },
            ProxyInstance {
                transform: InstanceTransform {
                    pos: [0.0, 0.0, 0.0],
                    turn: 0,
                    scale: 0.5,
                },
                tint: [1.0, 1.0, 1.0],
                alpha: 1.0,
                pose_index: 0,
            },
        ];
        let bytes = pack_instances(&instances).unwrap();
        // FNV-1a over the packed bytes.
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for &byte in &bytes {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        assert_eq!(
            hash, PINNED_FNV,
            "the packed-bytes hash moved: a packing or math change — an \
             investigation, never a silent repin"
        );
        // The layout spot-check: instance 0's column 3 (translation)
        // sits at offset 48..60; the tint alpha is 1.0 at offset
        // 76..80 (tint rgb + alpha occupy 64..80); the params vec4's
        // x is the pose index (3.0f for this fixture) at 80..84 and
        // the remaining 12 bytes stay reserved zeros.
        let pos_x = f32::from_le_bytes(bytes[48..52].try_into().unwrap());
        assert_eq!(pos_x, 12.5);
        let alpha = f32::from_le_bytes(bytes[76..80].try_into().unwrap());
        assert_eq!(alpha, 1.0);
        let pose_index = f32::from_le_bytes(bytes[80..84].try_into().unwrap());
        assert_eq!(pose_index, 3.0, "the params vec4's x is the pose index");
        assert!(
            bytes[84..96].iter().all(|&b| b == 0),
            "the params vec4's y/z/w stay reserved zeros"
        );
    }

    /// The measured-actual FNV-1a of the pinned instance list above.
    /// History: the original placeholder-pin run caught the swapped
    /// sin/cos binding and the quadrant-1 sign bug before any of it
    /// landed; the value 14524014449239426066 carried the all-zero
    /// reserved slot. REPINNED in the Era-2 skinning package (the
    /// documented versioned claim: the params vec4's x now carries
    /// the pose block index — 3/1/0 for this fixture — and the pin
    /// fired on the change exactly as designed, the cause traced to
    /// the claim, not an accident). UNCHANGED through the Era-2
    /// package C (rain) alpha claim: this fixture's instances carry
    /// `alpha: 1.0`, which packs to the identical bits the former
    /// hard-coded 1.0 produced — the pin re-ran green on the claim's
    /// first test, the opaque populations' byte-compatibility proof.
    const PINNED_FNV: u64 = 9913137345556047595;

    /// Three small fixture populations (varied turns, scales, tints
    /// — enough shape to make an ordering or field bug visible in
    /// the bytes). The rain population carries NON-1.0 alphas (the
    /// translucent kind's own claim on the tint vec4's .a).
    fn fixture_populations() -> (Vec<ProxyInstance>, Vec<ProxyInstance>, Vec<ProxyInstance>) {
        let instance =
            |pos: [f32; 3], turn: u16, scale: f32, tint: [f32; 3], alpha: f32, pose_index: u32| {
                ProxyInstance {
                    transform: InstanceTransform { pos, turn, scale },
                    tint,
                    alpha,
                    pose_index,
                }
            };
        (
            vec![
                instance([1.0, 0.0, -2.0], 0, 1.0, [0.9, 0.9, 0.9], 1.0, 0),
                instance([-3.0, 0.0, 4.0], 16384, 1.1, [0.8, 0.6, 0.5], 1.0, 1),
            ],
            vec![
                instance([7.0, 0.0, 1.0], 40000, 1.0, [0.2, 0.4, 0.9], 1.0, 0),
                instance([-8.0, 0.0, -1.0], 8192, 0.9, [0.9, 0.2, 0.2], 1.0, 0),
            ],
            vec![
                instance([2.0, 6.0, 0.0], 0, 1.0, [0.6, 0.7, 0.8], 0.5, 0),
                instance([-4.0, 5.0, 3.0], 16384, 1.0, [0.5, 0.6, 0.75], 0.35, 0),
                instance([0.0, 7.0, -3.0], 32768, 1.0, [0.55, 0.65, 0.85], 0.65, 0),
            ],
        )
    }

    /// The retained repack produces byte-identical content to the
    /// allocating form concatenated in the fixed per-frame order (npc
    /// first, vehicle after, rain LAST — the Era-2 package C fixed
    /// kind order), at the pinned stride math — the F-05 reuse
    /// changes WHERE the bytes live, never WHAT they are.
    #[test]
    fn repack_matches_allocating_form_in_kind_order() {
        let (npc, vehicle, rain) = fixture_populations();
        let mut buffer = Vec::new();
        repack_populations(&mut buffer, &npc, &vehicle, &rain).unwrap();
        let mut expected = pack_instances(&npc).unwrap();
        expected.extend_from_slice(&pack_instances(&vehicle).unwrap());
        expected.extend_from_slice(&pack_instances(&rain).unwrap());
        assert_eq!(buffer, expected);
        assert_eq!(
            buffer.len(),
            (npc.len() + vehicle.len() + rain.len()) * INSTANCE_STRIDE
        );
    }

    /// The repack refusal is ATOMIC: an over-capacity or invalid
    /// input leaves the previous frame's bytes untouched (a failed
    /// frame never corrupts the buffer content; the chained index
    /// crosses the kind boundaries — npc.len() + vehicle.len() + 0
    /// for the rain kind's first instance).
    #[test]
    fn repack_refusal_preserves_the_prior_frame() {
        let (npc, vehicle, rain) = fixture_populations();
        let mut buffer = Vec::new();
        repack_populations(&mut buffer, &npc, &vehicle, &rain).unwrap();
        let prior = buffer.clone();
        let mut bad = rain.clone();
        bad[0].alpha = 2.0; // outside [0, 1]
        assert_eq!(
            repack_populations(&mut buffer, &npc, &vehicle, &bad),
            Err(InstancePackError::Invalid {
                index: npc.len() + vehicle.len(),
                field: "alpha"
            })
        );
        assert_eq!(buffer, prior, "the refusal left the prior bytes intact");
        let over: Vec<_> = vec![npc[0]; MAX_INSTANCES];
        assert_eq!(
            repack_populations(&mut buffer, &over, &vehicle, &rain),
            Err(InstancePackError::Capacity {
                capacity: MAX_INSTANCES,
                requested: MAX_INSTANCES + vehicle.len() + rain.len()
            })
        );
        assert_eq!(buffer, prior);
    }

    /// P5 §1.3 (A11/R1): the CONFIGURED cap is the typed refusal's
    /// boundary — a smaller budget refuses at exactly that budget
    /// with the same error shape and payloads (the CAP, never the
    /// current carve, is the boundary; the carve grows toward the
    /// cap, so an in-budget population always fits it).
    #[test]
    fn repack_refusal_boundary_is_the_configured_cap() {
        let (npc, vehicle, rain) = fixture_populations();
        let total = npc.len() + vehicle.len() + rain.len();
        let mut buffer = Vec::new();
        // At the configured cap: packs (the demand-sized carve holds
        // it by construction — the ensure grows first).
        repack_populations_bounded(&mut buffer, &npc, &vehicle, &rain, total).unwrap();
        assert_eq!(buffer.len(), total * INSTANCE_STRIDE);
        let prior = buffer.clone();
        // One past the configured cap: the SAME typed refusal, with
        // the configured capacity in the payload.
        assert_eq!(
            repack_populations_bounded(&mut buffer, &npc, &vehicle, &rain, total - 1),
            Err(InstancePackError::Capacity {
                capacity: total - 1,
                requested: total
            })
        );
        assert_eq!(buffer, prior, "the refusal left the prior bytes intact");
        // The default (constant-bounded) form is the bounded form at
        // MAX_INSTANCES — byte-identical delegation.
        let mut bounded = Vec::new();
        repack_populations_bounded(&mut bounded, &npc, &vehicle, &rain, MAX_INSTANCES).unwrap();
        let mut constant = Vec::new();
        repack_populations(&mut constant, &npc, &vehicle, &rain).unwrap();
        assert_eq!(bounded, constant);
    }

    /// The retained buffer reuses its capacity across frames (the
    /// F-05 discipline made assertable): repacking the same or a
    /// smaller population never reallocates once warmed.
    #[test]
    fn repack_reuses_capacity_without_growth() {
        let (npc, vehicle, rain) = fixture_populations();
        let mut buffer = Vec::new();
        repack_populations(&mut buffer, &npc, &vehicle, &rain).unwrap();
        let warmed = buffer.capacity();
        assert!(warmed >= (npc.len() + vehicle.len() + rain.len()) * INSTANCE_STRIDE);
        for _ in 0..3 {
            repack_populations(&mut buffer, &npc, &vehicle, &rain).unwrap();
            assert_eq!(buffer.capacity(), warmed, "no reallocation once warmed");
        }
        repack_populations(&mut buffer, &npc, &vehicle, &[]).unwrap();
        assert_eq!(
            buffer.capacity(),
            warmed,
            "a smaller population keeps the capacity"
        );
        assert_eq!(buffer.len(), (npc.len() + vehicle.len()) * INSTANCE_STRIDE);
    }

    /// P5 §3.3 (A18/R2) — THE GATE DECISION TABLE: generation 0
    /// always writes (today's behavior — no stamp can vouch for it);
    /// a nonzero generation writes unless the stamp already records
    /// exactly it; a stamp of 0 (unknown — the initial state, and
    /// what every generation-0 write resets to) always writes. This
    /// is the write-side half the frame flow's upload site and the
    /// census's write leg consume.
    #[test]
    fn generation_write_gate_decision_table() {
        use crate::proxy_instances::generation_write_needed;
        assert!(generation_write_needed(0, 0), "generation 0 always writes");
        assert!(
            generation_write_needed(7, 0),
            "generation 0 ignores the stamp"
        );
        assert!(generation_write_needed(0, 7), "an unknown stamp writes");
        assert!(generation_write_needed(3, 7), "a different stamp writes");
        assert!(
            !generation_write_needed(7, 7),
            "the stamp vouching for this generation skips"
        );
    }

    /// P5 §3.3 (A18/R2) — THE GATED REPACK: the decision sequence
    /// over a stable opted-in population. The first submission
    /// repacks (unknown buffer generation) and records the
    /// generation; same-generation resubmissions REUSE the retained
    /// bytes byte-identically (the between-tick frame's shape — the
    /// regeneration cost is gone, validation stays); a bumped
    /// generation repacks the changed bytes; a generation-0
    /// submission (an un-opted caller interleaved) always repacks
    /// AND resets the buffer generation so the next opted-in
    /// submission cannot reuse against it.
    #[test]
    fn generation_gated_repack_decision_sequence() {
        let (npc, vehicle, rain) = fixture_populations();
        let capacity = MAX_INSTANCES;
        let mut buffer = Vec::new();
        let mut buffer_generation = 0_u64;
        // First opted-in submission: full repack, generation recorded.
        assert_eq!(
            repack_populations_generation(
                &mut buffer,
                &npc,
                &vehicle,
                &rain,
                capacity,
                5,
                &mut buffer_generation
            )
            .unwrap(),
            GenerationDecision::Repacked
        );
        let first = buffer.clone();
        assert_eq!(buffer_generation, 5);
        // Same generation, same population: REUSED, bytes untouched.
        for _ in 0..3 {
            assert_eq!(
                repack_populations_generation(
                    &mut buffer,
                    &npc,
                    &vehicle,
                    &rain,
                    capacity,
                    5,
                    &mut buffer_generation
                )
                .unwrap(),
                GenerationDecision::Reused
            );
            assert_eq!(buffer, first, "the retained bytes are the declared bytes");
        }
        // A bumped generation with changed bytes: repacked.
        let mut moved = npc.clone();
        moved[0].transform.pos[0] += 3.0;
        assert_eq!(
            repack_populations_generation(
                &mut buffer,
                &moved,
                &vehicle,
                &rain,
                capacity,
                6,
                &mut buffer_generation
            )
            .unwrap(),
            GenerationDecision::Repacked
        );
        assert_eq!(buffer_generation, 6);
        let mut expected = Vec::new();
        repack_populations(&mut expected, &moved, &vehicle, &rain).unwrap();
        assert_eq!(buffer, expected, "the repacked bytes are the fallback's");
        // The count guard: the SAME generation with a different
        // population SIZE repacks (the packed footprint no longer
        // matches — two populations colliding at one generation is
        // the ownership hazard, never a silent reuse).
        assert_eq!(
            repack_populations_generation(
                &mut buffer,
                &moved,
                &vehicle,
                &[],
                capacity,
                6,
                &mut buffer_generation
            )
            .unwrap(),
            GenerationDecision::Repacked
        );
        // Generation 0 (an un-opted caller): always repacks and
        // resets the buffer generation to unknown.
        assert_eq!(
            repack_populations_generation(
                &mut buffer,
                &npc,
                &vehicle,
                &rain,
                capacity,
                0,
                &mut buffer_generation
            )
            .unwrap(),
            GenerationDecision::Repacked
        );
        assert_eq!(buffer_generation, 0, "generation 0 resets the record");
        assert_eq!(
            repack_populations_generation(
                &mut buffer,
                &npc,
                &vehicle,
                &rain,
                capacity,
                5,
                &mut buffer_generation
            )
            .unwrap(),
            GenerationDecision::Repacked,
            "the re-opted submission cannot reuse the 0-caller's bytes"
        );
    }

    /// P5 §3.3 — the gated path's refusals are the fallback's own
    /// (validation always runs, atomically): an invalid instance and
    /// an over-capacity population refuse with the exact typed
    /// payloads, leaving the prior generation's bytes and the buffer
    /// generation intact — a refused frame never corrupts the
    /// protocol's records.
    #[test]
    fn generation_gated_repack_refusals_are_atomic() {
        let (npc, vehicle, rain) = fixture_populations();
        let mut buffer = Vec::new();
        let mut buffer_generation = 0_u64;
        repack_populations_generation(
            &mut buffer,
            &npc,
            &vehicle,
            &rain,
            MAX_INSTANCES,
            9,
            &mut buffer_generation,
        )
        .unwrap();
        let prior = buffer.clone();
        let mut bad = npc.clone();
        bad[1].tint = [1.5, 0.0, 0.0];
        assert_eq!(
            repack_populations_generation(
                &mut buffer,
                &bad,
                &vehicle,
                &rain,
                MAX_INSTANCES,
                9,
                &mut buffer_generation
            ),
            Err(InstancePackError::Invalid {
                index: 1,
                field: "tint"
            })
        );
        assert_eq!(buffer, prior, "the refusal left the prior bytes intact");
        assert_eq!(buffer_generation, 9, "the refusal left the record intact");
        assert_eq!(
            repack_populations_generation(
                &mut buffer,
                &npc,
                &vehicle,
                &rain,
                3,
                9,
                &mut buffer_generation
            ),
            Err(InstancePackError::Capacity {
                capacity: 3,
                requested: npc.len() + vehicle.len() + rain.len()
            })
        );
        assert_eq!(buffer, prior);
        assert_eq!(buffer_generation, 9);
    }

    /// P5 §3.3 — THE MISSED-BUMP RED WITNESS (the B04 pattern's
    /// red half; the green half is every reuse above): a population
    /// that CHANGED without a bump, verified against the retained
    /// bytes, panics with the loud message — the stale-generation
    /// hazard is audible in every test profile (the verify function
    /// is always compiled; production release frames never call it).
    #[test]
    #[should_panic(expected = "MISSED BUMP")]
    fn missed_bump_panics_the_verify() {
        let (npc, vehicle, rain) = fixture_populations();
        let mut buffer = Vec::new();
        repack_populations(&mut buffer, &npc, &vehicle, &rain).unwrap();
        let mut moved = npc.clone();
        moved[0].transform.pos[2] -= 8.0;
        // The declared-unchanged population is NOT what the buffer
        // holds: the verify re-packs the reference and fails loudly.
        verify_population_generation(&buffer, &moved, &vehicle, &rain, MAX_INSTANCES).unwrap();
    }

    /// P5 §3.3 — the verify's green half: an honestly-declared
    /// population verifies clean, and a population that no longer
    /// VALIDATES under a stale generation surfaces the typed refusal
    /// through the same reference path (a missed bump that also
    /// broke the input contract refuses instead of panicking).
    #[test]
    fn verify_green_and_invalid_refuses() {
        let (npc, vehicle, rain) = fixture_populations();
        let mut buffer = Vec::new();
        repack_populations(&mut buffer, &npc, &vehicle, &rain).unwrap();
        verify_population_generation(&buffer, &npc, &vehicle, &rain, MAX_INSTANCES)
            .expect("an honestly-declared population verifies clean");
        let mut invalid = npc.clone();
        invalid[0].alpha = 2.0;
        assert_eq!(
            verify_population_generation(&buffer, &invalid, &vehicle, &rain, MAX_INSTANCES),
            Err(InstancePackError::Invalid {
                index: 0,
                field: "alpha"
            }),
            "the missed bump that broke validation refuses loudly"
        );
    }
}
