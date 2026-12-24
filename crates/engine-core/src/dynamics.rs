//! R4-1c — the dynamics ladder's first rung: deterministic
//! translation-only rigid prisms against the static world and the
//! character controller (plan §5 R4-1c; the D2-R4-1c row: "rigid
//! prisms + impulses, sleeping islands, fixed-tick inside the spine
//! fingerprint perimeter"). Everything here is hand-rolled under
//! engine-core's zero-external-dependency pillar (the collision core
//! and the character controller are the seed surfaces this module
//! composes with — the ladder's own premise).
//!
//! ## The scope ruling (mirrors the collision core's own)
//!
//! A dynamic body is an **axis-aligned vertical prism in translation
//! only**: center + half extents + linear velocity. No angular state,
//! no yaw-rotated dynamic boxes. This is the same scope decision
//! `collision.rs` records for its static prisms: arbitrary
//! orientations require a contact-manifold/torque resolution model —
//! the physics-engine rewrite the owner's GO explicitly prefers
//! against — and the engine's proven vertical model (ground plane,
//! gravity, terminal clamp, standing on tops) carries over unchanged.
//! Contact normals are therefore always unit coordinate axes, which
//! is what keeps the solver's arithmetic exact-shape-simple (below).
//! Rotation-aware dynamic prisms, joints/constraints, continuous
//! collision detection and ragdolls are the ladder's LATER rungs,
//! each gated on a real scene exercising it (the plan's own rule).
//!
//! ## The determinism law (the house pillar, binding)
//!
//! **Fixed order.** Every loop walks bodies in ascending [`BodyId`]
//! order (insertion order IS id order — ids are allocated ascending
//! and never reused). Contacts sort by the total integer key
//! (owner id, other rank, other index, axis, sign) — no
//! floating-point value participates in ordering. The solver runs a
//! fixed iteration count ([`SOLVER_ITERATIONS`]) and solves each
//! contact's normal before its tangents, tangents in ascending axis
//! order. Position integration sweeps axes in the character
//! controller's own fixed Y→X→Z order. Two identical step sequences
//! produce bit-identical state on every platform, in debug and
//! release — pinned by this module's battery and the engine-slice
//! behavior seam.
//!
//! **Integer-first.** The accounting and ordering domains are
//! integers: tick counters, sleep timers, ids, iteration indices,
//! axis indices, contact keys. The sleep decision compares SQUARED
//! speed against a squared threshold (the `lod` discipline — no sqrt
//! on decision paths). No collection's iteration order derives from a
//! hash structure; the retained scratch buffers are walked by index.
//!
//! **The ruled sqrt-only allowance, with rationale.** The continuous
//! arithmetic palette is IEEE-754 `+ - * /` and — where a unit
//! vector's length is genuinely needed — `sqrt`, the ONE libm
//! primitive IEEE 754 defines as correctly rounded, hence bit-portable
//! on every platform without a hand-rolled route (this is why the
//! engine hand-rolls `sin`/`cos` but never needed to hand-roll
//! `sqrt`: the standard already pins its bits). No other libm call
//! may appear on a dynamics path. **v0 uses no sqrt at all**: contact
//! normals are unit axes (±X/±Y/±Z), friction tangents are the other
//! two coordinate axes, masses are scalar, and the sleep gate is a
//! squared compare — so the allowance is recorded for the ladder's
//! next rung (rotated dynamic prisms, whose face normals need
//! normalizing a diagonal) while this rung deliberately stays under
//! it. A `sqrt` appearing in this module's diff is a review finding.
//!
//! ## The model (v0)
//!
//! Per step (the authoritative tick; `dt` is the caller's fixed
//! value — the same `1/hz` derivation the player driver uses):
//!
//! 1. **Admission** — a non-finite or non-positive `dt`, or any
//!    non-finite body state, refuses the WHOLE step fail-closed
//!    before any mutation (the `step_player` discipline), counted in
//!    [`DynamicsWorld::refused_steps`].
//! 2. **Wake pre-pass** — a sleeping body wakes, together with its
//!    whole island (the band-adjacency closure over ALL bodies), when
//!    a pusher or an awake body sits within the contact band of it
//!    with relative normal speed at or beyond [`WAKE_SPEED`] —
//!    "sleeping islands waking on impulse". The pre-pass runs before
//!    velocity integration so a woken body receives this tick's
//!    gravity, and it applies the wake immediately so the woken
//!    participate in this tick's contact set.
//! 3. **Velocity integration** — awake bodies only: gravity, clamped
//!    at the terminal fall (the caller authors both; the play seam
//!    authors the room's values equal to the player configuration's
//!    — the room's ONE gravity). Sleeping bodies integrate nothing
//!    (cost, and correctness: sleep means "no forces act").
//! 4. **Contact detection** — awake bodies, in id order, against the
//!    ground plane, every static collider (list order — the linear
//!    walk below the collision core's grid gate; the room-scale
//!    discipline), the movement bounds' six faces, every other body
//!    (a pair is detected ONCE: by the awake body against a sleeping
//!    one, by the lower id when both are awake), and every kinematic
//!    pusher. A contact exists when the least-separation axis is
//!    within [`CONTACT_BAND`] of touching and every other axis
//!    overlaps by more than [`crate::player::SKIN`] (the sweep's own
//!    resting-never-blocks gate, mirrored: knife-edge footprint
//!    overlaps are not contacts).
//! 5. **The impulse solver** — [`SOLVER_ITERATIONS`] passes over the
//!    sorted contact list. Per contact: the normal impulse
//!    accumulates monotonically (clamped ≥ 0 — unilateral), driving
//!    the relative normal velocity to the restitution target (zero
//!    below [`RESTITUTION_SPEED`] — resting contact never
//!    micro-bounces); then the two tangent friction impulses
//!    accumulate under the Coulomb clamp |j_t| ≤ μ·j_n. Kinematic
//!    pushers solve FIRST and the static world LAST (the contact
//!    sort's rank order): when constraints are incompatible — a body
//!    squeezed between a pusher and a wall — the immovable world
//!    gets the final word, so a squeezed body ends the tick at rest,
//!    and the swept integration pins its position regardless.
//! 6. **Position integration** — awake bodies, in id order, axes in
//!    the fixed Y→X→Z order, by SWEPT resolution: the static world
//!    through the collision core's own grid-aware
//!    [`CollisionWorld::sweep_axis`] (bit-frozen, rotated-aware), the
//!    bodies and pushers through the same skin-short clamp arithmetic
//!    inlined here (the `sweep_aabb_face` twin). A sweep that clamps
//!    against the STATIC world applies the thresholded restitution
//!    outcome on the axis — zero for the dead material or a speed at
//!    or below [`RESTITUTION_SPEED`], else −e·v (the character
//!    controller's own landing rule, extended to carry the bounce
//!    AT the geometric arrest so band-skipping impacts cannot pump
//!    energy); body and pusher clamps never touch velocity —
//!    momentum exchange between movers is the solver's job, one
//!    contact-tick later. A pre-pass depenetrates
//!    spawned-in-geometry states along the minimal-penetration axis
//!    to the near face, SKIN clear (the collision core's
//!    spawned-inside discipline; the static side reuses the player
//!    surface's own [`CollisionWorld::depenetration`]). The movement
//!    bounds clamp the body into the interior afterwards (the
//!    player's own backstop form).
//! 7. **Sleep accounting** — awake bodies whose squared speed stays
//!    at or below [`SLEEP_SPEED_SQ`] accumulate `slow_ticks`;
//!    anything faster resets. An island (the band-adjacency closure
//!    over all bodies, sleeping or not — a stack sleeps as one unit)
//!    sleeps when EVERY member has been slow for
//!    [`SLEEP_DELAY_TICKS`] consecutive ticks.
//!
//! The step's observability is [`DynamicsReport`]; the state's
//! comparison surfaces are [`DynamicsWorld::write_fingerprint`]
//! (every future-influencing body state — the live contact set is a
//! derived per-step view, read through the accessor for checkpoint
//! comparisons) and the house wire form
//! ([`DynamicsWorld::encode`]/[`DynamicsWorld::decode`], domain
//! [`DYNAMICS_SAVE_DOMAIN`]) — decode re-admits every body through
//! the same typed admission as construction (the FA-05 one-rule-set
//! law) and refuses noncanonical id order, duplicate ids, a watermark
//! regression, non-finite fields, noncanonical 0/1 flag
//! discriminants, and trailing bytes.
//!
//! ## Cost (the census discipline, honestly)
//!
//! Per step the module is O(awake·(statics + bodies + pushers)) for
//! detection and O(contacts·iterations) for the solve. The wake
//! pre-pass is O(bodies) — one linear awake-source rebuild — plus
//! O(sleepers·(pushers + awake)) genuine candidate pairs, and a
//! settled world with no pusher pays no pair work at all (the
//! ordered awake-source set; the finding-6 fix — the original
//! per-sleeper scan over every body was sleepers × population even
//! with nothing awake). The island closure is O(component × bodies)
//! and runs only when a wake fires or a body first reaches the
//! sleep delay. The sleeper × awake pair work is the contract until
//! a broad phase replaces it (the recorded next rung, gated on a
//! scene whose populations make the pair count measurable). All
//! scratch is retained (cleared and refilled in place — after the
//! first step nothing allocates; the engine-animation crowd-tick
//! precedent). The static walk is the collision core's own
//! below-grid-gate linear discipline; the spatially-indexed
//! dynamics rung is recorded for the first scene whose populations
//! make the linear walk measurable (the same gate law the static
//! broad phase rode).
//!
//! The per-step wake work is observable in deterministic units
//! through [`DynamicsReport::wake_candidate_visits`] — the
//! population-ladder witnesses read it (never wall clock).
//!
//! The engine-slice play session is the consumer (the behavior
//! seam's R4-1c leg): the authored crate becomes one dynamic prism
//! stepped at the player driver's authoritative tick, with the player
//! as a kinematic pusher — see `engine-slice/src/app/play.rs` and
//! `engine-slice/src/physics_replay.rs`.

use std::fmt;

use crate::Fingerprinter;
use crate::player::{CollisionWorld, SKIN};
use crate::wire::{Decoder, Encoder, SaveError};

/// The dynamics save's domain tag (wire-format spec §sections): the
/// byte stream's schema identity. New and separate — it reinterprets
/// no historical save or fingerprint domain.
pub const DYNAMICS_SAVE_DOMAIN: &str = "engine-core/dynamics-save/1";

/// The dynamics save's format version. Readers reject every other
/// value; migration is a ratified future mechanism, never silent.
pub const DYNAMICS_SAVE_VERSION: u32 = 1;

/// The contact-detection band (m): a contact exists while the
/// least-separation axis sits within this distance of touching.
/// Twice the character controller's [`SKIN`] so the sweep's
/// skin-short landing (an f32 sum, within an ulp of SKIN) sits
/// comfortably inside the band and resting contact never flickers.
pub const CONTACT_BAND: f32 = 2.0 * SKIN;

/// The sequential-impulse solver's fixed iteration count per step.
/// Eight converges the v0 contact chains to a residual an order
/// below the sleep threshold (the two-body stack chain halves its
/// relative velocity per iteration: g·dt/2⁸ ≈ 0.0016 m/s, speed²
/// ≈ 2.7e-6 « 1e-4 — the stack battery pins the sleep); the count is
/// a constant, never tuned per scene.
pub const SOLVER_ITERATIONS: u32 = 8;

/// A body is "slow" when its squared speed is at or below this
/// (m²/s²) — 0.01 m/s. The resting solver residual is exactly zero
/// or an ulp of the working magnitudes, far below the threshold.
pub const SLEEP_SPEED_SQ: f32 = 1e-4;

/// Consecutive slow ticks before an island may sleep (0.5 s at the
/// 60 Hz authoritative tick).
pub const SLEEP_DELAY_TICKS: u32 = 30;

/// A sleeping island wakes when a pusher or awake body contacts it
/// with at least this relative normal speed (m/s) — a touch slower
/// than this is a brush, not an impulse; standing still against a
/// sleeping body never wakes it.
pub const WAKE_SPEED: f32 = 0.05;

/// Restitution applies only when the contact's initial approach
/// speed exceeds this (m/s) — below it the target is zero, so
/// resting contact never micro-bounces (the standard threshold; the
/// authored crate's restitution is 0 regardless).
pub const RESTITUTION_SPEED: f32 = 1.0;

/// A dynamic body's stable identity. Allocated ascending at
/// construction, never reused within a world, carried on the wire —
/// the ordering domain for every fixed-order walk over bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BodyId(u32);

impl BodyId {
    /// The identity's raw value (the wire and fingerprint form).
    pub fn as_u32(self) -> u32 {
        self.0
    }
}

impl fmt::Display for BodyId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "body#{}", self.0)
    }
}

/// The authored spawn form of one dynamic prism. [`DynamicsWorld::add_body`]
/// validates it once at admission. Wire decoding applies the same validation
/// (the FA-05 one-rule-set law).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodySpec {
    /// Half extents from the center (m). Strictly positive and
    /// finite on every axis.
    pub half: [f32; 3],
    /// The spawn center (m).
    pub center: [f32; 3],
    /// The spawn velocity (m/s). Finite (zero for a resting spawn).
    pub velocity: [f32; 3],
    /// Mass (kg). Strictly positive and finite.
    pub mass: f32,
    /// Coefficient of restitution in [0, 1). Zero is the dead,
    /// resting-contact material.
    pub restitution: f32,
    /// Coulomb friction coefficient μ ≥ 0.
    pub friction: f32,
}

/// A body admission refusal — typed, exhaustive, never repaired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyAdmissionError {
    /// A geometry, spawn or velocity field was non-finite.
    NonFinite,
    /// A half extent was zero or negative.
    DegenerateHalf { axis: usize },
    /// The mass was zero, negative or non-finite.
    NonPositiveMass,
    /// Restitution outside [0, 1).
    RestitutionOutOfRange,
    /// A negative friction coefficient.
    NegativeFriction,
}

impl fmt::Display for BodyAdmissionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::NonFinite => write!(f, "a body field was non-finite"),
            Self::DegenerateHalf { axis } => {
                write!(f, "half extent on axis {axis} was zero or negative")
            }
            Self::NonPositiveMass => write!(f, "the mass was not positive and finite"),
            Self::RestitutionOutOfRange => write!(f, "restitution outside [0, 1)"),
            Self::NegativeFriction => write!(f, "a negative friction coefficient"),
        }
    }
}

impl std::error::Error for BodyAdmissionError {}

/// One dynamic rigid prism (translation-only, axis-aligned).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DynamicBody {
    id: BodyId,
    half: [f32; 3],
    center: [f32; 3],
    velocity: [f32; 3],
    mass: f32,
    inv_mass: f32,
    restitution: f32,
    friction: f32,
    /// Sleeping bodies integrate nothing and act as static geometry
    /// in contacts until their island wakes.
    asleep: bool,
    /// Consecutive ticks at or below the sleep speed threshold.
    slow_ticks: u32,
}

impl DynamicBody {
    /// The typed admission: validates every field BEFORE any state
    /// exists (a refused spec constructs nothing — the boundary
    /// discipline every admission in this engine follows).
    fn admit(id: BodyId, spec: &BodySpec) -> Result<Self, BodyAdmissionError> {
        for axis in 0..3 {
            if !spec.half[axis].is_finite()
                || !spec.center[axis].is_finite()
                || !spec.velocity[axis].is_finite()
            {
                return Err(BodyAdmissionError::NonFinite);
            }
        }
        for axis in 0..3 {
            if spec.half[axis] <= 0.0 {
                return Err(BodyAdmissionError::DegenerateHalf { axis });
            }
        }
        if !spec.mass.is_finite() || spec.mass <= 0.0 {
            return Err(BodyAdmissionError::NonPositiveMass);
        }
        if !spec.restitution.is_finite() || !(0.0..1.0).contains(&spec.restitution) {
            return Err(BodyAdmissionError::RestitutionOutOfRange);
        }
        if !spec.friction.is_finite() || spec.friction < 0.0 {
            return Err(BodyAdmissionError::NegativeFriction);
        }
        Ok(Self {
            id,
            half: spec.half,
            center: spec.center,
            velocity: spec.velocity,
            mass: spec.mass,
            inv_mass: 1.0 / spec.mass,
            restitution: spec.restitution,
            friction: spec.friction,
            asleep: false,
            slow_ticks: 0,
        })
    }

    /// The body's stable identity.
    pub fn id(&self) -> BodyId {
        self.id
    }

    /// The body's half extents from its center (m) — the authored
    /// geometry a consumer can compare against its own fixed shape.
    pub fn half(&self) -> [f32; 3] {
        self.half
    }

    /// The center position (m).
    pub fn center(&self) -> [f32; 3] {
        self.center
    }

    /// The linear velocity (m/s).
    pub fn velocity(&self) -> [f32; 3] {
        self.velocity
    }

    /// The mass (kg).
    pub fn mass(&self) -> f32 {
        self.mass
    }

    /// The coefficient of restitution.
    pub fn restitution(&self) -> f32 {
        self.restitution
    }

    /// The Coulomb friction coefficient μ.
    pub fn friction(&self) -> f32 {
        self.friction
    }

    /// The world-space box (min, max) — the mirror form the player's
    /// collision world and any renderer read.
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        (
            [
                self.center[0] - self.half[0],
                self.center[1] - self.half[1],
                self.center[2] - self.half[2],
            ],
            [
                self.center[0] + self.half[0],
                self.center[1] + self.half[1],
                self.center[2] + self.half[2],
            ],
        )
    }

    /// Whether the body is asleep.
    pub fn asleep(&self) -> bool {
        self.asleep
    }

    /// Consecutive slow ticks (the sleep timer — behavior state).
    pub fn slow_ticks(&self) -> u32 {
        self.slow_ticks
    }
}

/// One kinematic pusher: a solid box with a velocity that
/// participates in contacts with INFINITE mass — it imparts
/// momentum, never receives it, and its position is authoritative
/// (the character controller's player, post-step, is the seam's
/// pusher: the controller owns the player's position, so the solver
/// never moves it). A pusher's contacts use the body's material.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KinematicPusher {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub velocity: [f32; 3],
}

/// The world's authored physical constants.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DynamicsConfig {
    /// Downward acceleration (m/s²).
    pub gravity: f32,
    /// Maximum downward speed (m/s).
    pub terminal_fall: f32,
}

/// The other side of a contact. The variant order IS the solver's
/// rank (kinematic first, the static world last — the immovable gets
/// the final word when constraints are incompatible), and the sort
/// key's second component.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ContactOther {
    /// A kinematic pusher (the pushers slice index).
    Pusher(u32),
    /// Another dynamic body (the bodies-vec index — id order).
    Body(u32),
    /// A static axis-aligned collider (the collider-list index).
    Static(u32),
    /// The ground plane.
    Ground,
    /// The movement bounds' min face on the axis.
    BoundsMin(u8),
    /// The movement bounds' max face on the axis.
    BoundsMax(u8),
}

/// One solved contact — the (owner, other) pair's single
/// least-separation-axis face contact with its accumulated impulses.
/// The tuple (owner id, other, axis, sign) is the STABLE CONTACT ID:
/// it persists across ticks for as long as the geometric
/// relationship does, and it never contains a floating-point value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    /// The owning body's index in the world's bodies vec.
    pub owner: u32,
    /// The other side.
    pub other: ContactOther,
    /// The contact axis (0 = X, 1 = Y, 2 = Z) — the least-separation
    /// axis; ties resolve to the lowest axis index (the collision
    /// core's own law).
    pub axis: u8,
    /// The normal's sign on the axis: the normal is the unit vector
    /// pointing from the other side toward the owner (the direction
    /// that separates them).
    pub sign: i8,
    /// The least-axis separation (m): positive = overlap depth,
    /// negative = gap. Resting contact sits near −SKIN.
    pub separation: f32,
    /// The restitution target for the relative normal velocity
    /// (computed ONCE at detection from the initial approach speed;
    /// zero below [`RESTITUTION_SPEED`]).
    pub target_vn: f32,
    /// The accumulated normal impulse this step (≥ 0).
    pub j_n: f32,
    /// The accumulated tangent impulses, on the two non-contact
    /// axes in ascending axis order.
    pub j_t: [f32; 2],
}

impl Contact {
    /// The two tangent axes for a contact axis, in ascending order
    /// (the fixed friction solve order).
    fn tangent_axes(axis: u8) -> [u8; 2] {
        match axis {
            0 => [1, 2],
            1 => [0, 2],
            _ => [0, 1],
        }
    }
}

/// A refused step's reason (fail-closed, before any mutation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepRefusal {
    /// `dt` was non-finite or non-positive.
    InvalidDt,
    /// A body's state was non-finite.
    NonFiniteState,
    /// The tick horizon (the owner's 2026-12-15 D3 round-2 ruling):
    /// the world has executed u64::MAX steps and cannot advance.
    /// Terminal — every further step refuses identically, before any
    /// simulation mutation; never saturation (distinct histories
    /// must never collide), never wrap.
    TickExhausted,
    /// The refused-step accounting itself is exhausted (u64::MAX
    /// refused steps): the step is refused, but the counter cannot
    /// advance. The terminal accounting is named explicitly so the
    /// refusal mechanism itself never overflows (a refused step at
    /// this boundary still refuses — nothing mutates, nothing wraps).
    RefusedStepsExhausted,
}

/// One step's observability.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DynamicsReport {
    /// Contacts in this step's solved set.
    pub contacts: usize,
    /// Bodies awake at step end.
    pub awake: usize,
    /// Bodies woken by the impulse pre-pass.
    pub woken: usize,
    /// Bodies that fell asleep this step (whole islands).
    pub slept: usize,
    /// The summed normal impulse (N·s), accumulated in contact order.
    pub normal_impulse_sum: f32,
    /// Candidate-source loop iterations the wake pre-pass paid this
    /// step — every pusher and awake-body candidate each scanned
    /// sleeper examined. The complexity instrument, never behavior:
    /// the population-ladder witnesses read it to bound the settled
    /// world's per-tick wake work in deterministic work units
    /// instead of wall-clock noise (Astra's finding 6 ladder).
    pub wake_candidate_visits: usize,
    /// The refusal, when the step was refused fail-closed.
    pub refused: Option<StepRefusal>,
}

/// The dynamics world: the bodies, the identity watermark, the tick
/// accounting, and the retained scratch (the allocation discipline —
/// nothing allocates after the first step).
#[derive(Debug)]
pub struct DynamicsWorld {
    bodies: Vec<DynamicBody>,
    next_id: u32,
    tick: u64,
    refused_steps: u64,
    config: DynamicsConfig,
    /// The per-step contact set (sorted by the stable key).
    contacts: Vec<Contact>,
    /// The island-closure scratch: the visited marks and the
    /// membership queue (cleared and refilled in place).
    island_marks: Vec<bool>,
    island_queue: Vec<u32>,
    /// The wake pre-pass's ordered awake-source set (indices in id
    /// order — the only bodies a sleeping body can be woken by
    /// besides the pushers; cleared and refilled in place each
    /// pass, the retained-scratch discipline).
    wake_sources: Vec<u32>,
}

impl DynamicsWorld {
    /// An empty world under the authored physical constants.
    pub fn new(config: DynamicsConfig) -> Self {
        Self {
            bodies: Vec::new(),
            next_id: 0,
            tick: 0,
            refused_steps: 0,
            config,
            contacts: Vec::new(),
            island_marks: Vec::new(),
            island_queue: Vec::new(),
            wake_sources: Vec::new(),
        }
    }

    /// The authored physical constants.
    pub fn config(&self) -> DynamicsConfig {
        self.config
    }

    /// Admits one body at its authored spawn form, assigning the next
    /// stable identity. The typed refusal constructs nothing.
    pub fn add_body(&mut self, spec: &BodySpec) -> Result<BodyId, BodyAdmissionError> {
        let id = BodyId(self.next_id);
        let body = DynamicBody::admit(id, spec)?;
        // Ids are allocated ascending and never reused, so insertion
        // order IS id order — the fixed-order walk's guarantee.
        self.bodies.push(body);
        self.next_id += 1;
        self.island_marks.resize(self.bodies.len(), false);
        Ok(id)
    }

    /// The body by identity.
    pub fn body(&self, id: BodyId) -> Option<&DynamicBody> {
        self.bodies
            .get(id.as_u32() as usize)
            .filter(|b| b.id() == id)
    }

    /// Every body, in ascending id order.
    pub fn bodies(&self) -> &[DynamicBody] {
        &self.bodies
    }

    /// The last step's solved contact set, in the stable sort order —
    /// the checkpoint comparison material (with accumulated
    /// impulses).
    pub fn contacts(&self) -> &[Contact] {
        &self.contacts
    }

    /// Steps executed since construction (or since the wire restore).
    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// Steps refused fail-closed by the input-validity contracts.
    pub fn refused_steps(&self) -> u64 {
        self.refused_steps
    }

    /// Advances exactly one fixed step (the authoritative tick). See
    /// the module docs for the fixed phase order; a refused step
    /// mutates nothing and counts itself. The admission ladder is
    /// fail-closed in a fixed order — the input contracts first
    /// (`dt`, then body state), then the ADVANCEMENT CAPACITY: a
    /// world at the tick horizon (u64::MAX executed steps) refuses
    /// every further step typed as [`StepRefusal::TickExhausted`]
    /// before any simulation mutation (the owner's 2026-12-15 D3
    /// round-2 ruling — never saturation, never wrap, never a
    /// deferred panic).
    pub fn step(
        &mut self,
        statics: &CollisionWorld,
        pushers: &[KinematicPusher],
        dt: f32,
    ) -> DynamicsReport {
        // 1. Admission — fail-closed before any mutation.
        if !dt.is_finite() || dt <= 0.0 {
            return self.refuse(StepRefusal::InvalidDt);
        }
        for body in &self.bodies {
            let finite = body
                .center
                .iter()
                .chain(body.velocity.iter())
                .all(|v| v.is_finite());
            if !finite {
                return self.refuse(StepRefusal::NonFiniteState);
            }
        }
        // The tick horizon: advancement AT exhaustion refuses before
        // any simulation mutation (the admission above guarantees
        // `tick < u64::MAX` on every advancing path, so the closing
        // increment cannot overflow).
        if self.tick == u64::MAX {
            return self.refuse(StepRefusal::TickExhausted);
        }

        // 2. The wake pre-pass (before velocity integration, so a
        //    woken body receives this tick's gravity and joins this
        //    tick's contact set).
        let (woken, wake_candidate_visits) = self.wake_pass(pushers);

        // 3. Velocity integration — awake bodies, id order.
        for body in &mut self.bodies {
            if !body.asleep {
                body.velocity[1] =
                    (body.velocity[1] - self.config.gravity * dt).max(-self.config.terminal_fall);
            }
        }

        // 4. Contact detection — awake owners, id order.
        self.detect_contacts(statics, pushers);

        // 5. The impulse solver — fixed iterations over the sorted
        //    contact list, accumulators carried across iterations
        //    (sequential impulses).
        let Self {
            bodies, contacts, ..
        } = self;
        for _ in 0..SOLVER_ITERATIONS {
            for contact in contacts.iter_mut() {
                solve_contact(bodies, pushers, contact);
            }
        }
        let mut normal_impulse_sum = 0.0;
        for contact in contacts.iter() {
            normal_impulse_sum += contact.j_n;
        }

        // 6. Position integration — awake bodies, id order.
        for index in 0..self.bodies.len() {
            if !self.bodies[index].asleep() {
                integrate_body(&mut self.bodies, index, statics, pushers, dt);
            }
        }

        // 7. Sleep accounting — timers, then whole-island sleep.
        let slept = self.sleep_accounting();

        // The horizon admission above refused at u64::MAX, so this
        // increment cannot overflow (the owner's D3 round-2 ruling:
        // the last legitimate step advances the tick TO the horizon,
        // and the step after it refuses typed).
        self.tick += 1;
        let awake = self.bodies.iter().filter(|b| !b.asleep()).count();
        DynamicsReport {
            contacts: self.contacts.len(),
            awake,
            woken,
            slept,
            normal_impulse_sum,
            wake_candidate_visits,
            refused: None,
        }
    }

    /// Records one refused step and builds its report. The refusal's
    /// own accounting never overflows: at u64::MAX refused steps the
    /// counter cannot advance, so the outcome names the TERMINAL
    /// accounting instead — the step still refuses, nothing mutates,
    /// nothing wraps (the owner's D3 round-2 ruling, requirement: the
    /// refusal mechanism itself must not overflow).
    fn refuse(&mut self, refusal: StepRefusal) -> DynamicsReport {
        if self.refused_steps == u64::MAX {
            return DynamicsReport {
                refused: Some(StepRefusal::RefusedStepsExhausted),
                ..DynamicsReport::default()
            };
        }
        self.refused_steps += 1;
        DynamicsReport {
            refused: Some(refusal),
            ..DynamicsReport::default()
        }
    }

    /// The wake pre-pass: for each sleeping body (id order), any
    /// pusher or awake body within the contact band with relative
    /// normal speed at or beyond [`WAKE_SPEED`] wakes the body's
    /// whole island (the band-adjacency closure over all bodies).
    /// The wake applies immediately — the woken participate in this
    /// tick's contact set. The awake sources ride the ordered
    /// [`Self::wake_sources`] set (id order, one linear rebuild) —
    /// a sleeping body can only be woken by a pusher or an AWAKE
    /// body, so the candidate set is the awake bodies, never the
    /// whole population: the original per-sleeper scan over every
    /// body was sleepers × population of pure skip work with a
    /// settled world (Astra's finding 6 quadratic ladder), and a
    /// settled world with no pusher pays no pair work at all.
    ///
    /// The set is decision-equal to the original live scan by
    /// construction, in two steps. (1) The scan order cannot change
    /// a wake decision: the decision is an existential — "some
    /// candidate triggers" — and the loop's break only short-
    /// circuits the same disjunction. (2) The only candidates the
    /// live scan could evaluate beyond the prebuilt set are bodies
    /// woken earlier in the same pass, and those are provably
    /// redundant: a wake source must be band-adjacent to its
    /// sleeper, band-adjacency is symmetric
    /// ([`prism_contact`]'s gates are order-symmetric in its two
    /// boxes), and the island flood closes over band-adjacency
    /// regardless of sleep — so any sleeper a just-woken body could
    /// reach is already flooded awake in that body's own wake event
    /// and never reaches the scan. The oracle witness pins this
    /// equivalence against the original algorithm, body for body.
    ///
    /// Returns the bodies woken and the count of candidate-source
    /// loop iterations paid (the
    /// [`DynamicsReport::wake_candidate_visits`] instrument).
    fn wake_pass(&mut self, pushers: &[KinematicPusher]) -> (usize, usize) {
        let Self {
            bodies,
            island_marks,
            island_queue,
            wake_sources,
            ..
        } = self;
        island_marks.iter_mut().for_each(|m| *m = false);
        island_queue.clear();
        // The ordered awake-source set, rebuilt in one linear scan
        // (id order — the fixed-order walk's guarantee).
        wake_sources.clear();
        for (index, body) in bodies.iter().enumerate() {
            if !body.asleep() {
                wake_sources.push(index as u32);
            }
        }
        // The no-source fast path: with no pusher and no awake body
        // nothing can wake a sleeper — the settled world's step pays
        // no pair work at all.
        if pushers.is_empty() && wake_sources.is_empty() {
            return (0, 0);
        }
        let mut woken = 0;
        let mut candidate_visits = 0;
        for sleeper in 0..bodies.len() {
            if !bodies[sleeper].asleep() || island_marks[sleeper] {
                continue;
            }
            let (s_min, s_max) = bodies[sleeper].bounds();
            let mut wake = false;
            'sources: for pusher in pushers {
                candidate_visits += 1;
                if let Some((axis, sign, _)) = prism_contact(s_min, s_max, pusher.min, pusher.max) {
                    // The normal points from the pusher toward the
                    // sleeper; approaching is v_n < 0.
                    let v_n = sign as f32
                        * (bodies[sleeper].velocity()[axis as usize]
                            - pusher.velocity[axis as usize]);
                    if v_n <= -WAKE_SPEED {
                        wake = true;
                        break 'sources;
                    }
                }
            }
            if !wake {
                // The sleeper is asleep, so it never sits in the
                // awake-source set — every entry is a genuine
                // candidate, in id order.
                'awake: for other in wake_sources.iter() {
                    candidate_visits += 1;
                    let other = *other as usize;
                    let (o_min, o_max) = bodies[other].bounds();
                    if let Some((axis, sign, _)) = prism_contact(s_min, s_max, o_min, o_max) {
                        let v_n = sign as f32
                            * (bodies[sleeper].velocity()[axis as usize]
                                - bodies[other].velocity()[axis as usize]);
                        if v_n <= -WAKE_SPEED {
                            wake = true;
                            break 'awake;
                        }
                    }
                }
            }
            if wake {
                island_marks[sleeper] = true;
                let component_start = island_queue.len();
                island_queue.push(sleeper as u32);
                flood_island(bodies, island_marks, island_queue, component_start);
                for member in &island_queue[component_start..] {
                    let body = &mut bodies[*member as usize];
                    if body.asleep() {
                        body.asleep = false;
                        body.slow_ticks = 0;
                        woken += 1;
                    }
                }
            }
        }
        island_marks.iter_mut().for_each(|m| *m = false);
        island_queue.clear();
        (woken, candidate_visits)
    }

    /// Contact detection (phase 4): awake owners in id order against
    /// ground, statics, bounds, other bodies and pushers; the
    /// restitution targets snapshot at detection; the stable sort.
    fn detect_contacts(&mut self, statics: &CollisionWorld, pushers: &[KinematicPusher]) {
        self.contacts.clear();
        let bounds = statics.bounds();
        for owner in 0..self.bodies.len() {
            if self.bodies[owner].asleep() {
                continue;
            }
            let (min, max) = self.bodies[owner].bounds();
            let restitution = self.bodies[owner].restitution;

            // The ground plane: one-sided (the floor's walking
            // surface — the collision core's own model); the body's
            // bottom within the band above (or sunk into) it.
            let gap = min[1] - statics.ground_y();
            if gap <= CONTACT_BAND {
                let v_n = self.bodies[owner].velocity()[1];
                self.contacts.push(Contact {
                    owner: owner as u32,
                    other: ContactOther::Ground,
                    axis: 1,
                    sign: 1,
                    separation: -gap,
                    target_vn: restitution_target(restitution, v_n),
                    j_n: 0.0,
                    j_t: [0.0; 2],
                });
            }

            // The static axis-aligned colliders, in list order.
            // Two bands round outwards past the subtraction used by
            // prism_contact. Keep the exact narrow phase and stable IDs.
            statics.visit_static_boxes(
                min.map(|v| v - 2.0 * CONTACT_BAND),
                max.map(|v| v + 2.0 * CONTACT_BAND),
                |index, collider| {
                    if let Some((axis, sign, separation)) =
                        prism_contact(min, max, collider.min, collider.max)
                    {
                        let v_n = contact_vn(&self.bodies[owner].velocity(), &[0.0; 3], axis, sign);
                        self.contacts.push(Contact {
                            owner: owner as u32,
                            other: ContactOther::Static(index as u32),
                            axis,
                            sign,
                            separation,
                            target_vn: restitution_target(restitution, v_n),
                            j_n: 0.0,
                            j_t: [0.0; 2],
                        });
                    }
                },
            );

            // The movement bounds' faces: the interior box's six
            // faces as containment contacts (the authored room's
            // extent — nothing beyond is authored content). The
            // normal convention is the solver's own, shared with
            // the ground and static forms above: the normal points
            // from the face toward the owner, so approaching is
            // negative and the restitution target is −e·v_n.
            if let Some(bounds) = bounds {
                for axis in 0..3 {
                    let gap_min = min[axis] - bounds.min[axis];
                    if gap_min <= CONTACT_BAND {
                        let v_n =
                            contact_vn(&self.bodies[owner].velocity(), &[0.0; 3], axis as u8, 1);
                        self.contacts.push(Contact {
                            owner: owner as u32,
                            other: ContactOther::BoundsMin(axis as u8),
                            axis: axis as u8,
                            sign: 1,
                            separation: -gap_min,
                            target_vn: restitution_target(restitution, v_n),
                            j_n: 0.0,
                            j_t: [0.0; 2],
                        });
                    }
                    let gap_max = bounds.max[axis] - max[axis];
                    if gap_max <= CONTACT_BAND {
                        let v_n =
                            contact_vn(&self.bodies[owner].velocity(), &[0.0; 3], axis as u8, -1);
                        self.contacts.push(Contact {
                            owner: owner as u32,
                            other: ContactOther::BoundsMax(axis as u8),
                            axis: axis as u8,
                            sign: -1,
                            separation: -gap_max,
                            target_vn: restitution_target(restitution, v_n),
                            j_n: 0.0,
                            j_t: [0.0; 2],
                        });
                    }
                }
            }

            // Other bodies: a pair is detected once — by the awake
            // body against a sleeping one, by the lower id when both
            // are awake. A sleeping other acts as static geometry
            // (zero inverse mass in the solve).
            for other in 0..self.bodies.len() {
                if other == owner {
                    continue;
                }
                let both_awake = !self.bodies[owner].asleep() && !self.bodies[other].asleep();
                if both_awake && other < owner {
                    continue;
                }
                let (o_min, o_max) = self.bodies[other].bounds();
                if let Some((axis, sign, separation)) = prism_contact(min, max, o_min, o_max) {
                    let v_n = contact_vn(
                        &self.bodies[owner].velocity(),
                        &self.bodies[other].velocity(),
                        axis,
                        sign,
                    );
                    self.contacts.push(Contact {
                        owner: owner as u32,
                        other: ContactOther::Body(other as u32),
                        axis,
                        sign,
                        separation,
                        target_vn: restitution_target(restitution, v_n),
                        j_n: 0.0,
                        j_t: [0.0; 2],
                    });
                }
            }

            // The kinematic pushers, in slice order.
            for (index, pusher) in pushers.iter().enumerate() {
                if let Some((axis, sign, separation)) =
                    prism_contact(min, max, pusher.min, pusher.max)
                {
                    let v_n =
                        contact_vn(&self.bodies[owner].velocity(), &pusher.velocity, axis, sign);
                    self.contacts.push(Contact {
                        owner: owner as u32,
                        other: ContactOther::Pusher(index as u32),
                        axis,
                        sign,
                        separation,
                        target_vn: restitution_target(restitution, v_n),
                        j_n: 0.0,
                        j_t: [0.0; 2],
                    });
                }
            }
        }
        // The stable sort: (owner id, other rank, other index, axis,
        // sign) — the integer contact ID, ascending. No float value
        // participates.
        self.contacts.sort_by(|a, b| {
            (a.owner, a.other, a.axis, a.sign).cmp(&(b.owner, b.other, b.axis, b.sign))
        });
    }

    /// Sleep accounting (phase 7): timers in id order, then the
    /// whole-island sleep (the band-adjacency closure over all
    /// bodies — a stack sleeps as one unit). Returns the number of
    /// bodies that fell asleep.
    fn sleep_accounting(&mut self) -> usize {
        for body in &mut self.bodies {
            if body.asleep() {
                continue;
            }
            let v = body.velocity();
            let speed_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
            if speed_sq <= SLEEP_SPEED_SQ {
                body.slow_ticks = body.slow_ticks.saturating_add(1);
            } else {
                body.slow_ticks = 0;
            }
        }
        if !self
            .bodies
            .iter()
            .any(|b| !b.asleep() && b.slow_ticks() >= SLEEP_DELAY_TICKS)
        {
            return 0;
        }
        let Self {
            bodies,
            island_marks,
            island_queue,
            ..
        } = self;
        island_marks.iter_mut().for_each(|m| *m = false);
        island_queue.clear();
        let mut slept = 0;
        for start in 0..bodies.len() {
            if bodies[start].asleep() || island_marks[start] {
                continue;
            }
            island_marks[start] = true;
            let component_start = island_queue.len();
            island_queue.push(start as u32);
            flood_island(bodies, island_marks, island_queue, component_start);
            let component = &island_queue[component_start..];
            let all_slow = component.iter().all(|i| {
                let body = &bodies[*i as usize];
                body.asleep() || body.slow_ticks() >= SLEEP_DELAY_TICKS
            });
            if all_slow {
                for member in component {
                    let body = &mut bodies[*member as usize];
                    if !body.asleep() {
                        body.asleep = true;
                        body.slow_ticks = 0;
                        slept += 1;
                    }
                }
            }
        }
        island_marks.iter_mut().for_each(|m| *m = false);
        island_queue.clear();
        slept
    }

    /// Writes the complete comparison state: the domain, the tick
    /// and refusal accounting, and every body (id, geometry, state,
    /// sleep). The live contact set is deliberately NOT here: it is
    /// a per-step DERIVED view, rebuilt identically from the same
    /// body state on every step (wire-invisible and fingerprint-
    /// invisible — the spine's class-index precedent), so
    /// fingerprinting it would false-diverge equal states (a
    /// restored world's contact set is empty until its next step
    /// rebuilds it). Checkpoint comparisons that want the contacts
    /// read them through [`DynamicsWorld::contacts`] at matched
    /// steps, where they are reproducible.
    pub fn write_fingerprint(&self, fp: &mut Fingerprinter) {
        fp.write_str(DYNAMICS_SAVE_DOMAIN);
        fp.write_u64(self.tick);
        fp.write_u64(self.refused_steps);
        fp.write_usize(self.bodies.len());
        for body in &self.bodies {
            fp.write_u32(body.id.as_u32());
            for component in body.half {
                fp.write_u32(component.to_bits());
            }
            for component in body.center {
                fp.write_u32(component.to_bits());
            }
            for component in body.velocity {
                fp.write_u32(component.to_bits());
            }
            fp.write_u32(body.mass.to_bits());
            fp.write_u32(body.inv_mass.to_bits());
            fp.write_u32(body.restitution.to_bits());
            fp.write_u32(body.friction.to_bits());
            fp.write_u8(u8::from(body.asleep));
            fp.write_u32(body.slow_ticks);
        }
    }

    /// Encodes the world's state to the house wire form (domain
    /// [`DYNAMICS_SAVE_DOMAIN`], version
    /// [`DYNAMICS_SAVE_VERSION`]): the identity watermark, the tick
    /// and refusal accounting, and every body in ascending id order
    /// (the authored spawn form plus the live state and sleep).
    /// Floats ride as IEEE bit patterns (`f32::to_bits`) — the
    /// Encoder's own cross-platform law.
    pub fn encode(&self, dst: &mut Encoder) {
        dst.write_str(DYNAMICS_SAVE_DOMAIN);
        dst.write_u32(DYNAMICS_SAVE_VERSION);
        dst.write_u32(self.next_id);
        dst.write_u64(self.tick);
        dst.write_u64(self.refused_steps);
        dst.write_count(self.bodies.len());
        for body in &self.bodies {
            dst.write_u32(body.id.as_u32());
            for component in body.half {
                dst.write_u32(component.to_bits());
            }
            for component in body.center {
                dst.write_u32(component.to_bits());
            }
            for component in body.velocity {
                dst.write_u32(component.to_bits());
            }
            dst.write_u32(body.mass.to_bits());
            dst.write_u32(body.restitution.to_bits());
            dst.write_u32(body.friction.to_bits());
            dst.write_u8(u8::from(body.asleep));
            dst.write_u32(body.slow_ticks);
        }
    }

    /// Decodes a world from the house wire form under the given
    /// authored constants. Fail-closed: the domain and version gate,
    /// every body re-admits through the same typed admission as
    /// construction (the FA-05 law), ids must ascend strictly (no
    /// duplicates, no noncanonical order), the watermark must sit
    /// above every body id (ids never reuse), the identity
    /// allocation must be DENSE — `bodies[i].id == i` with
    /// `next_id == bodies.len()` exactly, the live writer's own
    /// invariant (a gapped counter would otherwise mint an appended
    /// body at a mismatched index, where the id-based lookup could
    /// never retrieve it — the owner's finding-3 class), every
    /// float field must be finite, the asleep flag is a 0/1 boolean
    /// (every other discriminant refuses), and trailing bytes
    /// refuse.
    pub fn decode(src: &mut Decoder, config: DynamicsConfig) -> Result<Self, SaveError> {
        const SECTION: &str = "dynamics-save";
        src.read_domain(DYNAMICS_SAVE_DOMAIN)?;
        let version = src.read_u32()?;
        if version != DYNAMICS_SAVE_VERSION {
            return Err(SaveError::Version {
                observed: version,
                supported: DYNAMICS_SAVE_VERSION,
            });
        }
        let next_id = src.read_u32()?;
        let tick = src.read_u64()?;
        let refused_steps = src.read_u64()?;
        let count = src.read_count(crate::wire::MAX_COLLECTION_COUNT, SECTION, "bodies")?;
        let mut bodies = Vec::new();
        let mut last_id: Option<u32> = None;
        for _ in 0..count {
            let raw_id = src.read_u32()?;
            let mut half = [0.0f32; 3];
            for component in &mut half {
                *component = read_f32(src)?;
            }
            let mut center = [0.0f32; 3];
            for component in &mut center {
                *component = read_f32(src)?;
            }
            let mut velocity = [0.0f32; 3];
            for component in &mut velocity {
                *component = read_f32(src)?;
            }
            let mass = read_f32(src)?;
            let restitution = read_f32(src)?;
            let friction = read_f32(src)?;
            let asleep = match src.read_u8()? {
                0 => false,
                1 => true,
                // The flag is a 0/1 boolean on the wire — every
                // other discriminant is corruption, never a truthy
                // "sleeping" (the house fail-closed flag rule;
                // `npc_world_save::read_flag` is the canonical form).
                discriminant => {
                    return Err(SaveError::Enum {
                        section: SECTION,
                        discriminant: u64::from(discriminant),
                    });
                }
            };
            let slow_ticks = src.read_u32()?;
            if let Some(last) = last_id {
                if raw_id == last {
                    return Err(SaveError::Duplicate {
                        section: SECTION,
                        seq: u64::from(raw_id),
                    });
                }
                if raw_id < last {
                    return Err(SaveError::Order { section: SECTION });
                }
            }
            if raw_id >= next_id {
                return Err(SaveError::Integrity(
                    "dynamics-save/body-id-at-or-above-the-watermark",
                ));
            }
            // The dense-identity allocation (the live writer's own
            // invariant, the owner's finding-3 class): ids mint
            // ascending from zero with no holes, so this body's id
            // must equal the index it is about to occupy. A hole
            // would otherwise leave `body(id)`'s index-based lookup
            // unable to retrieve the bodies after it.
            if u64::from(raw_id) != bodies.len() as u64 {
                return Err(SaveError::Integrity(
                    "dynamics-save/non-dense-identity-allocation",
                ));
            }
            let spec = BodySpec {
                half,
                center,
                velocity,
                mass,
                restitution,
                friction,
            };
            let mut body = DynamicBody::admit(BodyId(raw_id), &spec)
                .map_err(|_| SaveError::Integrity("dynamics-save/body-failed-admission"))?;
            body.asleep = asleep;
            body.slow_ticks = slow_ticks;
            bodies.push(body);
            last_id = Some(raw_id);
        }
        // The identity counter must sit exactly at the dense frontier
        // (`next_id == bodies.len()`): the live writer mints
        // `next_id` as the next INDEX, so a counter above the dense
        // expectation is a gap — `add_body` would mint an appended
        // body at a mismatched index, where the id-based lookup
        // could never retrieve it (the owner's finding-3 class).
        if u64::from(next_id) != bodies.len() as u64 {
            return Err(SaveError::Integrity(
                "dynamics-save/identity-counter-not-dense",
            ));
        }
        src.finish()?;
        let mut world = Self::new(config);
        world.bodies = bodies;
        world.next_id = next_id;
        world.tick = tick;
        world.refused_steps = refused_steps;
        world.island_marks.resize(world.bodies.len(), false);
        Ok(world)
    }
}

/// Reads one `f32` in the house wire's fail-closed form: the bits
/// must be finite — a non-finite field is corruption, never a state.
fn read_f32(src: &mut Decoder) -> Result<f32, SaveError> {
    let bits = src.read_u32()?;
    let value = f32::from_bits(bits);
    if !value.is_finite() {
        return Err(SaveError::Integrity("dynamics-save/non-finite-field"));
    }
    Ok(value)
}

/// The restitution target for one contact, computed ONCE at
/// detection: −e·v_n_init when the approach speed exceeds
/// [`RESTITUTION_SPEED`], else zero (resting contact never
/// micro-bounces).
fn restitution_target(restitution: f32, v_n: f32) -> f32 {
    if v_n < -RESTITUTION_SPEED {
        -restitution * v_n
    } else {
        0.0
    }
}

/// The relative normal velocity for a contact: the normal points
/// from the other side toward the owner, so approaching is negative.
fn contact_vn(owner: &[f32; 3], other: &[f32; 3], axis: u8, sign: i8) -> f32 {
    sign as f32 * (owner[axis as usize] - other[axis as usize])
}

/// The prism-pair contact probe — the module's one geometric
/// primitive. Per-axis separation `d_i = min(a.max[i], b.max[i]) −
/// max(a.min[i], b.min[i])` (positive = overlap, negative = gap),
/// computed in axis order X, Y, Z with pure `+`/`−`/`min`/`max`. A
/// contact exists iff the LEAST-separation axis (the largest gap,
/// the axis whose faces are nearest touching — for intersecting
/// boxes, the minimal-penetration axis) is within [`CONTACT_BAND`]
/// of touching and every other axis overlaps by more than [`SKIN`]
/// (the sweep's own resting-never-blocks gate, mirrored —
/// knife-edge footprint overlaps are not contacts, and corner
/// touches within a skin of closing are not contacts either).
/// Ties for the least-separation axis resolve to the LOWEST axis
/// index (the collision core's law). The normal's sign: the owner
/// sits on the positive side of the other when its center there is
/// greater; an exact center tie takes the positive side (the
/// documented constant law — deterministic everywhere).
fn prism_contact(
    a_min: [f32; 3],
    a_max: [f32; 3],
    b_min: [f32; 3],
    b_max: [f32; 3],
) -> Option<(u8, i8, f32)> {
    let mut axis = 0usize;
    let mut separation = f32::INFINITY;
    for candidate in 0..3 {
        let d = a_max[candidate].min(b_max[candidate]) - a_min[candidate].max(b_min[candidate]);
        // Strictly-smaller wins; ties keep the lower axis (fixed).
        if d < separation {
            separation = d;
            axis = candidate;
        }
    }
    // No contact when the least-separation axis is a gap beyond the
    // band (the boxes are not touching).
    if separation < -CONTACT_BAND {
        return None;
    }
    for other in 0..3 {
        if other == axis {
            continue;
        }
        let d = a_max[other].min(b_max[other]) - a_min[other].max(b_min[other]);
        if d <= SKIN {
            return None;
        }
    }
    let a_center = 0.5 * (a_min[axis] + a_max[axis]);
    let b_center = 0.5 * (b_min[axis] + b_max[axis]);
    let sign: i8 = if a_center >= b_center { 1 } else { -1 };
    Some((axis as u8, sign, separation))
}

/// Floods the band-adjacency island reachable from the queue's
/// `component_start` member onward: every unmarked body
/// prism-contacting a queued member joins (in id order — fixed).
/// The marks are the visited set; components processed within one
/// pass are disjoint, so no body floods twice.
fn flood_island(
    bodies: &[DynamicBody],
    marks: &mut [bool],
    queue: &mut Vec<u32>,
    component_start: usize,
) {
    let mut head = component_start;
    while head < queue.len() {
        let current = queue[head];
        head += 1;
        let (c_min, c_max) = bodies[current as usize].bounds();
        for candidate in 0..bodies.len() {
            if marks[candidate] {
                continue;
            }
            let (n_min, n_max) = bodies[candidate].bounds();
            if prism_contact(c_min, c_max, n_min, n_max).is_some() {
                marks[candidate] = true;
                queue.push(candidate as u32);
            }
        }
    }
}

/// One solver iteration over one contact: the normal impulse
/// (accumulating, unilateral — the accumulator persists across the
/// iteration passes, the sequential-impulse law) then the two
/// tangent friction impulses (accumulating, Coulomb-clamped against
/// the accumulated normal impulse), tangents in ascending axis
/// order. All fixed-order f32 arithmetic — no sqrt, no libm.
fn solve_contact(bodies: &mut [DynamicBody], pushers: &[KinematicPusher], contact: &mut Contact) {
    let owner = contact.owner as usize;
    let (other_velocity, other_inv_mass, other_index): ([f32; 3], f32, Option<usize>) =
        match contact.other {
            ContactOther::Pusher(index) => (pushers[index as usize].velocity, 0.0, None),
            ContactOther::Body(index) => {
                let other = index as usize;
                // A sleeping other acts as static geometry.
                let inv = if bodies[other].asleep() {
                    0.0
                } else {
                    bodies[other].inv_mass
                };
                (bodies[other].velocity(), inv, Some(other))
            }
            _ => ([0.0; 3], 0.0, None),
        };
    let owner_inv_mass = bodies[owner].inv_mass;
    let k = owner_inv_mass + other_inv_mass;
    if k <= 0.0 {
        return;
    }
    let axis = contact.axis as usize;
    let sign = contact.sign as f32;

    // The normal impulse: drive v_n toward the target, accumulate
    // unilaterally (j ≥ 0).
    let v_n = sign * (bodies[owner].velocity()[axis] - other_velocity[axis]);
    let delta_j = (contact.target_vn - v_n) / k;
    let j_new = (contact.j_n + delta_j).max(0.0);
    let applied = j_new - contact.j_n;
    if applied != 0.0 {
        bodies[owner].velocity[axis] += sign * applied * owner_inv_mass;
        if let Some(other) = other_index {
            bodies[other].velocity[axis] -= sign * applied * other_inv_mass;
        }
    }

    // The tangent friction impulses under the Coulomb clamp, in
    // ascending axis order. The two tangents are distinct axes, so
    // computing both against the pre-friction velocities and then
    // applying is identical to interleaving them.
    let mu = bodies[owner].friction;
    let clamp = mu * j_new;
    let mut j_t_new = contact.j_t;
    for (slot, tangent) in Contact::tangent_axes(contact.axis).iter().enumerate() {
        let t = *tangent as usize;
        let v_t = bodies[owner].velocity()[t] - other_velocity[t];
        let delta_j = -v_t / k;
        j_t_new[slot] = (contact.j_t[slot] + delta_j).clamp(-clamp, clamp);
    }
    for (slot, tangent) in Contact::tangent_axes(contact.axis).iter().enumerate() {
        let t = *tangent as usize;
        let applied = j_t_new[slot] - contact.j_t[slot];
        if applied != 0.0 {
            bodies[owner].velocity[t] += applied * owner_inv_mass;
            if let Some(other) = other_index {
                bodies[other].velocity[t] -= applied * other_inv_mass;
            }
        }
    }

    // Persist the accumulators for the next iteration pass (the
    // sequential-impulse law: accumulation carries across passes).
    contact.j_n = j_new;
    contact.j_t = j_t_new;
}

/// Position integration for one awake body (phase 6): the
/// spawned-overlap depenetration pre-pass, then the per-axis swept
/// resolution in the character controller's fixed Y→X→Z order, then
/// the movement-bounds backstop.
fn integrate_body(
    bodies: &mut [DynamicBody],
    index: usize,
    statics: &CollisionWorld,
    pushers: &[KinematicPusher],
    dt: f32,
) {
    // The depenetration pre-pass: the static side through the
    // player surface's own minimal-axis push (bit-frozen); the body
    // and pusher sides through the same discipline inlined (the
    // body yields to a pusher — the pusher's position is
    // authoritative).
    let (mut min, mut max) = bodies[index].bounds();
    let mut shift = [0.0f32; 3];
    if let Some(push) = statics.depenetration(min, max) {
        for (component, delta) in shift.iter_mut().zip(push) {
            *component += delta;
        }
    }
    for (other, body) in bodies.iter().enumerate() {
        if other == index {
            continue;
        }
        let (o_min, o_max) = body.bounds();
        if let Some(push) = box_depenetration(min, max, o_min, o_max) {
            for (component, delta) in shift.iter_mut().zip(push) {
                *component += delta;
            }
        }
    }
    for pusher in pushers {
        if let Some(push) = box_depenetration(min, max, pusher.min, pusher.max) {
            for (component, delta) in shift.iter_mut().zip(push) {
                *component += delta;
            }
        }
    }
    if shift != [0.0; 3] {
        for axis in 0..3 {
            min[axis] += shift[axis];
            max[axis] += shift[axis];
        }
        bodies[index].center = [
            0.5 * (min[0] + max[0]),
            0.5 * (min[1] + max[1]),
            0.5 * (min[2] + max[2]),
        ];
    }

    // The per-axis swept resolution, Y→X→Z (the player controller's
    // fixed order). The static side rides the collision core's own
    // grid-aware sweep; the body and pusher sides use the inlined
    // skin-short clamp (the `sweep_aabb_face` twin).
    for axis in [1usize, 0, 2] {
        let delta = bodies[index].velocity()[axis] * dt;
        if delta == 0.0 {
            continue;
        }
        let (min, max) = bodies[index].bounds();
        let (mut allowed, mut static_owns_clamp) = statics.sweep_axis(min, max, axis, delta);
        for (other, body) in bodies.iter().enumerate() {
            if other == index {
                continue;
            }
            let (o_min, o_max) = body.bounds();
            if let Some(face) = sweep_box_face(min, max, axis, delta, o_min, o_max)
                && clamps(face, allowed, delta)
            {
                allowed = face;
                static_owns_clamp = false;
            }
        }
        for pusher in pushers {
            if let Some(face) = sweep_box_face(min, max, axis, delta, pusher.min, pusher.max)
                && clamps(face, allowed, delta)
            {
                allowed = face;
                static_owns_clamp = false;
            }
        }
        // Only a strict later replacement transfers ownership; an equal face
        // leaves the static owner in place.
        bodies[index].center[axis] += allowed;
        // THE VELOCITY RULE AT STATIC-OWNED CLAMPS. The clamp applies the
        // thresholded restitution outcome ITSELF: zero at or below
        // [`RESTITUTION_SPEED`] (and always for the dead material,
        // restitution 0), else −e·v. This is exactly what the
        // contact's solver does for an impact it sees — but a fast
        // fall can cross the whole contact band inside one tick, so
        // the clamp is the backstop that catches band-skipping
        // impacts. Doing it HERE, at the moment of geometric arrest,
        // also closes the discrete energy pump: keeping the full
        // tick's gravity velocity while the position travelled only
        // a fraction would add energy every cycle and sustain
        // micro-bounces forever (measured: a 0.5-restitution prism
        // held a two-tick contactless oscillation at ±g·dt/3). The
        // two mechanisms cannot double-bounce: after a clamp bounce
        // the body separates, and the unilateral contact impulse
        // (j ≥ 0) never opposes separation. Ballistic flight is
        // conservative, so clamp bounces decay geometrically by e
        // and die under the threshold. Mover clamps NEVER touch
        // velocity — momentum exchange between movers is the
        // solver's, one contact-tick later.
        if static_owns_clamp {
            let v = bodies[index].velocity[axis];
            bodies[index].velocity[axis] = if v.abs() <= RESTITUTION_SPEED {
                0.0
            } else {
                -bodies[index].restitution * v
            };
        }
    }

    // The movement-bounds backstop (the player's own clamp form):
    // the body box stays inside the authored interior.
    if let Some(bounds) = statics.bounds() {
        let (mut min, mut max) = bodies[index].bounds();
        for axis in 0..3 {
            if min[axis] < bounds.min[axis] {
                let shift = bounds.min[axis] - min[axis];
                min[axis] += shift;
                max[axis] += shift;
            }
            if max[axis] > bounds.max[axis] {
                let shift = bounds.max[axis] - max[axis];
                min[axis] += shift;
                max[axis] += shift;
            }
        }
        bodies[index].center = [
            0.5 * (min[0] + max[0]),
            0.5 * (min[1] + max[1]),
            0.5 * (min[2] + max[2]),
        ];
    }
}

/// Whether a sweep face actually clamps the allowed delta (the
/// strictly-better rule of `apply_sweep_face`, inlined for the mover
/// targets so mathematical ties keep the earlier candidate — the
/// determinism law).
fn clamps(face: f32, allowed: f32, delta: f32) -> bool {
    if delta > 0.0 {
        face < allowed
    } else {
        face > allowed
    }
}

/// The box-pair depenetration: the smallest axis-aligned push that
/// clears box a from box b, to the NEAR face, [`SKIN`] clear — the
/// collision core's spawned-inside discipline, inlined for the
/// body-body and body-pusher pairs. Only an axis with real overlap
/// on the other two can depenetrate; strictly-smaller pushes win;
/// ties keep the lowest axis; a down/up tie takes the down face (the
/// documented constant law). The push moves `a` only.
fn box_depenetration(
    a_min: [f32; 3],
    a_max: [f32; 3],
    b_min: [f32; 3],
    b_max: [f32; 3],
) -> Option<[f32; 3]> {
    let mut best_axis = 0usize;
    let mut best_push = f32::INFINITY;
    let mut best_sign = -1.0f32;
    for axis in 0..3 {
        let mut overlaps = true;
        for other in 0..3 {
            if other == axis {
                continue;
            }
            let d = a_max[other].min(b_max[other]) - a_min[other].max(b_min[other]);
            if d <= 0.0 {
                overlaps = false;
                break;
            }
        }
        if !overlaps {
            continue;
        }
        let down = a_max[axis] - b_min[axis];
        let up = b_max[axis] - a_min[axis];
        let (push, sign) = if down <= up { (down, -1.0) } else { (up, 1.0) };
        if push < best_push {
            best_push = push;
            best_axis = axis;
            best_sign = sign;
        }
    }
    if !best_push.is_finite() || best_push <= 0.0 {
        return None;
    }
    let mut push = [0.0f32; 3];
    push[best_axis] = best_sign * (best_push + SKIN);
    Some(push)
}

/// The skin-short axis sweep against one box — the `sweep_aabb_face`
/// twin for body and pusher targets: the perpendicular axes must
/// overlap by more than [`SKIN`] (resting never blocks), and the
/// clamp lands the moving box [`SKIN`] short of the target face.
fn sweep_box_face(
    min: [f32; 3],
    max: [f32; 3],
    axis: usize,
    delta: f32,
    t_min: [f32; 3],
    t_max: [f32; 3],
) -> Option<f32> {
    for other in 0..3 {
        if other == axis {
            continue;
        }
        if min[other] >= t_max[other] - SKIN || max[other] <= t_min[other] + SKIN {
            return None;
        }
    }
    if delta > 0.0 && max[axis] <= t_min[axis] {
        Some(t_min[axis] - SKIN - max[axis])
    } else if delta < 0.0 && min[axis] >= t_max[axis] {
        Some(t_max[axis] + SKIN - min[axis])
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::StaticCollider;

    /// The room-shaped static world the matrix runs against: the
    /// ground plane at y = 0, one 0.2 m wall on −Z, and the room's
    /// interior as the movement bounds (the play seam's own shape,
    /// in miniature).
    fn room() -> CollisionWorld {
        CollisionWorld::new(0.0)
            .with_collider(StaticCollider {
                min: [-4.2, 0.0, -4.2],
                max: [4.2, 3.0, -4.0],
            })
            .with_bounds([-4.0, 0.0, -4.0], [4.0, 3.0, 4.0])
    }

    /// The room's physical constants (the player configuration's own
    /// values — the room's one gravity).
    fn config() -> DynamicsConfig {
        DynamicsConfig {
            gravity: 25.0,
            terminal_fall: 50.0,
        }
    }

    /// The authored crate: the 1 m cube, 30 kg, dead material with
    /// μ = 0.4.
    fn crate_spec(center: [f32; 3], velocity: [f32; 3]) -> BodySpec {
        BodySpec {
            half: [0.5, 0.5, 0.5],
            center,
            velocity,
            mass: 30.0,
            restitution: 0.0,
            friction: 0.4,
        }
    }

    /// One pusher shaped like the player (radius 0.35, height 1.7)
    /// walking at the given speed toward −Z, its box held a SKIN
    /// short of the crate's +Z face — the exact resting-contact form
    /// the player's own swept obstruction produces.
    fn walking_player(z_of_box_min: f32, speed: f32) -> KinematicPusher {
        KinematicPusher {
            min: [-0.35, 0.0, z_of_box_min],
            max: [0.35, 1.7, z_of_box_min + 0.7],
            velocity: [0.0, 0.0, -speed],
        }
    }

    const DT: f32 = 1.0 / 60.0;

    /// One body's wire record: id, half[3], center[3], velocity[3],
    /// mass, restitution, friction, asleep, slow_ticks.
    const BODY_RECORD: usize = 4 + 12 + 12 + 12 + 4 + 4 + 4 + 1 + 4;
    /// The asleep flag's offset inside a body record.
    const BODY_RECORD_ASLEEP: usize = 4 + 12 + 12 + 12 + 4 + 4 + 4;

    /// The wire form's field offsets, derived from the format (the
    /// layout knowledge the corruption corpus doctors against):
    /// `write_str` is an 8-byte length prefix plus content, then the
    /// fixed-width scalars in encode order.
    #[derive(Clone, Copy)]
    enum WireField {
        Version,
        Watermark,
        Tick,
        RefusedSteps,
        Body0CenterX,
        Body0Asleep,
        Body1Id,
    }

    /// FINDING 3 (the owner's 2026-12-18 authorization, the
    /// physics-identity defect): the identity allocation must be
    /// DENSE — `bodies[i].id == i` with `next_id == bodies.len()`
    /// exactly, the live writer's own invariant. A gapped counter or
    /// a holed id otherwise decodes cleanly and `add_body` mints an
    /// appended body at a mismatched index, where the id-based
    /// lookup (`body(id)`) can never retrieve it — the reproduced
    /// defect (the Astra probe's watermark shape; the scratch
    /// reproduction retained in the lane's evidence as
    /// `f3-red-repro-at-f0191204.log`: honest next=1 retrieves, the
    /// gapped next=2/3 leave the appended body unretrievable).
    #[test]
    fn the_identity_allocation_must_be_dense() {
        let mut world = DynamicsWorld::new(config());
        world
            .add_body(&crate_spec([0.0, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        world
            .add_body(&crate_spec([2.0, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        let mut encoder = Encoder::new();
        world.encode(&mut encoder);
        let good = encoder.into_bytes();

        // The gapped counter: the watermark raised above the dense
        // frontier (2 bodies → the honest counter 2; 3 claims a gap
        // the live writer never mints).
        let mut gapped = good.clone();
        let at = wire_offset(WireField::Watermark);
        gapped[at..at + 4].copy_from_slice(&3u32.to_le_bytes());
        let mut decoder = Decoder::new(&gapped);
        assert!(
            matches!(
                DynamicsWorld::decode(&mut decoder, config()),
                Err(SaveError::Integrity(
                    "dynamics-save/identity-counter-not-dense"
                ))
            ),
            "the gapped counter refuses typed (the appended body it would mint is \
             unretrievable by id)"
        );

        // The holed id: body 1's id raised to 5 with the watermark
        // raised to cover it — ascending, unique, below the
        // watermark, but not dense.
        let mut holed = good.clone();
        let id_at = wire_offset(WireField::Body1Id);
        holed[id_at..id_at + 4].copy_from_slice(&5u32.to_le_bytes());
        let wm_at = wire_offset(WireField::Watermark);
        holed[wm_at..wm_at + 4].copy_from_slice(&6u32.to_le_bytes());
        let mut decoder = Decoder::new(&holed);
        assert!(
            matches!(
                DynamicsWorld::decode(&mut decoder, config()),
                Err(SaveError::Integrity(
                    "dynamics-save/non-dense-identity-allocation"
                ))
            ),
            "the holed id refuses typed"
        );

        // The honest dense form round-trips and every appended body
        // stays retrievable by its id — the retrieval invariant the
        // gates protect (the index the next append occupies is
        // exactly the id it mints).
        let mut decoder = Decoder::new(&good);
        let mut restored = DynamicsWorld::decode(&mut decoder, config()).unwrap();
        for expected in 2..5u32 {
            let id = restored
                .add_body(&crate_spec([expected as f32 * 2.0, 0.5, 0.0], [0.0; 3]))
                .unwrap();
            assert_eq!(id.as_u32(), expected);
            assert!(
                restored.body(id).is_some(),
                "the appended body {expected} is retrievable by its id"
            );
        }
    }

    fn wire_offset(field: WireField) -> usize {
        let domain = 8 + DYNAMICS_SAVE_DOMAIN.len();
        match field {
            WireField::Version => domain,
            WireField::Watermark => domain + 4,
            WireField::Tick => domain + 4 + 4,
            WireField::RefusedSteps => domain + 4 + 4 + 8,
            WireField::Body0CenterX => domain + 4 + 4 + 8 + 8 + 8 + 4 + 12,
            WireField::Body0Asleep => domain + 4 + 4 + 8 + 8 + 8 + 4 + 12 + 12 + 12 + 4 + 4 + 4,
            WireField::Body1Id => domain + 4 + 4 + 8 + 8 + 8 + BODY_RECORD,
        }
    }

    /// A settled one-crate world doctored to the given world-level
    /// counters (the wire round trip's evil twin — the only way in,
    /// the same doctoring discipline the corruption corpus uses).
    fn world_at_counters(tick: u64, refused_steps: u64) -> DynamicsWorld {
        let mut world = DynamicsWorld::new(config());
        world
            .add_body(&crate_spec([0.0, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        let mut encoder = Encoder::new();
        world.encode(&mut encoder);
        let mut bytes = encoder.into_bytes();
        let tick_at = wire_offset(WireField::Tick);
        bytes[tick_at..tick_at + 8].copy_from_slice(&tick.to_le_bytes());
        let refused_at = wire_offset(WireField::RefusedSteps);
        bytes[refused_at..refused_at + 8].copy_from_slice(&refused_steps.to_le_bytes());
        let mut decoder = Decoder::new(&bytes);
        DynamicsWorld::decode(&mut decoder, config()).unwrap()
    }

    fn fingerprint_of(world: &DynamicsWorld) -> u64 {
        let mut fp = Fingerprinter::new();
        world.write_fingerprint(&mut fp);
        fp.finish()
    }

    /// ADMISSION — the typed refusals construct nothing: non-finite
    /// fields, degenerate half extents, non-positive mass,
    /// out-of-range restitution, negative friction. The one valid
    /// crate admits and carries the stable ascending identity.
    #[test]
    fn admission_refuses_every_invalid_body_typed() {
        let mut world = DynamicsWorld::new(config());
        let id = world
            .add_body(&crate_spec([0.0, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        assert_eq!(id.as_u32(), 0, "the first identity is 0");

        let mut bad = crate_spec([0.0, 0.5, 0.0], [0.0; 3]);
        bad.center[0] = f32::NAN;
        assert_eq!(
            world.add_body(&bad),
            Err(BodyAdmissionError::NonFinite),
            "a non-finite center refuses"
        );
        let mut bad = crate_spec([0.0, 0.5, 0.0], [0.0; 3]);
        bad.half[2] = 0.0;
        assert_eq!(
            world.add_body(&bad),
            Err(BodyAdmissionError::DegenerateHalf { axis: 2 })
        );
        let mut bad = crate_spec([0.0, 0.5, 0.0], [0.0; 3]);
        bad.mass = 0.0;
        assert_eq!(
            world.add_body(&bad),
            Err(BodyAdmissionError::NonPositiveMass)
        );
        let mut bad = crate_spec([0.0, 0.5, 0.0], [0.0; 3]);
        bad.restitution = 1.0;
        assert_eq!(
            world.add_body(&bad),
            Err(BodyAdmissionError::RestitutionOutOfRange),
            "restitution 1 perpetuates; the domain is [0, 1)"
        );
        let mut bad = crate_spec([0.0, 0.5, 0.0], [0.0; 3]);
        bad.friction = -0.1;
        assert_eq!(
            world.add_body(&bad),
            Err(BodyAdmissionError::NegativeFriction)
        );
        assert_eq!(world.bodies().len(), 1, "every refusal constructed nothing");
        let second = world
            .add_body(&crate_spec([2.0, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        assert_eq!(second.as_u32(), 1, "identities ascend");
    }

    /// A refused step (non-finite or non-positive dt, non-finite
    /// state) mutates NOTHING and counts itself — the step_player
    /// discipline.
    #[test]
    fn refused_steps_fail_closed_and_count() {
        let mut world = DynamicsWorld::new(config());
        let id = world
            .add_body(&crate_spec([0.0, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        let before = *world.body(id).unwrap();

        let report = world.step(&room(), &[], 0.0);
        assert_eq!(report.refused, Some(StepRefusal::InvalidDt));
        let report = world.step(&room(), &[], f32::NAN);
        assert_eq!(report.refused, Some(StepRefusal::InvalidDt));
        assert_eq!(world.tick(), 0, "a refused step advances no tick");
        assert_eq!(*world.body(id).unwrap(), before, "no mutation");

        // A non-finite state is refused the same way (the state is
        // doctored through the wire round trip's evil twin — the
        // only way in, since admission refuses it).
        let mut encoder = Encoder::new();
        world.encode(&mut encoder);
        let mut bytes = encoder.into_bytes();
        let center_x_at = wire_offset(WireField::Body0CenterX);
        bytes[center_x_at..center_x_at + 4].copy_from_slice(&f32::NAN.to_bits().to_le_bytes());
        let mut decoder = Decoder::new(&bytes);
        let doctored = DynamicsWorld::decode(&mut decoder, config());
        assert!(
            matches!(doctored, Err(SaveError::Integrity(_))),
            "a non-finite field is corruption: {doctored:?}"
        );
    }

    /// D3 ROUND 2 — THE TICK HORIZON (the owner's 2026-12-15 ruling:
    /// advancement refuses AT exhaustion — typed, before any
    /// simulation mutation; never saturation, never wrap, never a
    /// deferred panic): a world one step below u64::MAX executes
    /// that last legitimate step, and then every further step
    /// refuses typed.
    #[test]
    fn a_max_minus_one_world_advances_once_then_refuses_at_the_horizon() {
        let mut world = world_at_counters(u64::MAX - 1, 0);
        // The last legitimate step: it advances the tick to the
        // horizon and reports no refusal.
        let report = world.step(&room(), &[], DT);
        assert!(report.refused.is_none(), "the last legitimate step runs");
        assert_eq!(world.tick(), u64::MAX);

        // The horizon: the next step refuses typed, before any
        // mutation — the very panic the round-2 RED pinned
        // (`attempt to add with overflow` in debug, silent wrap to 0
        // in release) is now a named refusal in BOTH profiles.
        let report = world.step(&room(), &[], DT);
        assert_eq!(report.refused, Some(StepRefusal::TickExhausted));
        assert_eq!(world.tick(), u64::MAX, "a refused step advances no tick");
        assert_eq!(world.refused_steps(), 1, "the refusal counts itself");
        assert_eq!(report.contacts, 0, "the refused step solved nothing");
    }

    /// D3 ROUND 2 — MAX: a world already at the horizon refuses
    /// every step typed, before any mutation, and the refusals
    /// count themselves exactly (repeated refusal).
    #[test]
    fn a_max_tick_world_refuses_every_step_typed_before_any_mutation() {
        let mut world = world_at_counters(u64::MAX, 0);
        let before_bodies = world.bodies().to_vec();

        for expected_refused in 1..=3u64 {
            let report = world.step(&room(), &[], DT);
            assert_eq!(
                report.refused,
                Some(StepRefusal::TickExhausted),
                "repeated refusal {expected_refused}"
            );
            assert_eq!(world.tick(), u64::MAX);
            assert_eq!(world.refused_steps(), expected_refused);
        }

        // The refusals are the ONLY mutation: the body state is
        // exactly what it was (the refusal bookkeeping aside,
        // nothing moved).
        assert_eq!(world.bodies(), before_bodies.as_slice());
    }

    /// D3 ROUND 2 — MAX−k: a world k steps below the horizon
    /// advances EXACTLY k more steps (every one legitimate) and then
    /// refuses — the panic the confirmation traced to k+1 frames is
    /// a typed refusal at frame k+1.
    #[test]
    fn a_max_minus_k_world_advances_exactly_k_steps_then_refuses() {
        const K: u64 = 3;
        let mut world = world_at_counters(u64::MAX - K, 0);
        for advanced in 1..=K {
            let report = world.step(&room(), &[], DT);
            assert!(
                report.refused.is_none(),
                "step {advanced} of {K} is legitimate"
            );
            assert_eq!(world.tick(), u64::MAX - K + advanced);
        }
        let report = world.step(&room(), &[], DT);
        assert_eq!(report.refused, Some(StepRefusal::TickExhausted));
        assert_eq!(world.tick(), u64::MAX, "exactly K steps advanced");
    }

    /// D3 ROUND 2 — THE REFUSAL MECHANISM ITSELF: a world whose
    /// refused-step accounting is already at u64::MAX refuses typed
    /// without overflowing the accounting (the counter neither wraps
    /// nor saturates), a VALID step still advances normally (the
    /// accounting exhaustion never blocks legitimate advancement),
    /// and a world exhausted on BOTH counters refuses with the whole
    /// state byte-identical.
    #[test]
    fn refused_steps_exhaustion_is_typed_and_never_overflows_the_accounting() {
        // An input-invalid step at the accounting horizon: the
        // terminal accounting is NAMED (not the dt reason) and the
        // counter does not move.
        let mut world = world_at_counters(5, u64::MAX);
        let report = world.step(&room(), &[], 0.0);
        assert_eq!(report.refused, Some(StepRefusal::RefusedStepsExhausted));
        assert_eq!(world.refused_steps(), u64::MAX, "no overflow, no wrap");
        assert_eq!(world.tick(), 5, "the refused step advances no tick");

        // A VALID step at the accounting horizon still advances: the
        // exhausted accounting only governs the refusal bookkeeping.
        let report = world.step(&room(), &[], DT);
        assert!(
            report.refused.is_none(),
            "legitimate advancement is unaffected"
        );
        assert_eq!(world.tick(), 6);

        // Both counters exhausted: the typed terminal accounting,
        // and NOTHING mutates (the whole world byte-identical).
        let mut world = world_at_counters(u64::MAX, u64::MAX);
        let mut encoder = Encoder::new();
        world.encode(&mut encoder);
        let before = encoder.into_bytes();
        let report = world.step(&room(), &[], DT);
        assert_eq!(report.refused, Some(StepRefusal::RefusedStepsExhausted));
        let mut encoder = Encoder::new();
        world.encode(&mut encoder);
        assert_eq!(
            encoder.into_bytes(),
            before,
            "the exhausted refusal mutates nothing at all"
        );
    }

    /// RESTING CONTACT — the matrix's first cell: the crate spawned
    /// resting on the ground holds its position and velocity
    /// bit-stably, its ground contact alive every tick (the impulse
    /// cancelling gravity exactly), and it SLEEPS after the fixed
    /// delay — whole islands, so one body sleeps at tick 30.
    #[test]
    fn resting_contact_holds_bit_stable_and_sleeps_on_the_delay() {
        let mut world = DynamicsWorld::new(config());
        let id = world
            .add_body(&crate_spec([0.0, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        let mut last_report = None;
        for _ in 0..SLEEP_DELAY_TICKS - 1 {
            last_report = Some(world.step(&room(), &[], DT));
        }
        let body = world.body(id).unwrap();
        assert_eq!(body.center(), [0.0, 0.5, 0.0], "the position never drifts");
        assert_eq!(body.velocity(), [0.0, 0.0, 0.0], "gravity cancels exactly");
        assert!(!body.asleep(), "one tick before the delay");
        // Two contacts: the ground plane AND the movement bounds'
        // min-Y face share the floor's plane — the documented
        // redundancy (the second solve is a provable no-op: the
        // impulse it would apply is already applied).
        assert_eq!(
            last_report.unwrap().contacts,
            2,
            "the ground contact is alive"
        );
        let report = world.step(&room(), &[], DT);
        assert!(world.body(id).unwrap().asleep(), "sleeps on the delay tick");
        assert_eq!(report.slept, 1);

        // Sleeping is quiet: no contacts, no work, no drift — the
        // cost claim and the correctness claim in one.
        for _ in 0..100 {
            let report = world.step(&room(), &[], DT);
            assert_eq!(report.contacts, 0, "a sleeping body detects nothing");
            assert_eq!(report.awake, 0);
        }
        assert_eq!(world.body(id).unwrap().center(), [0.0, 0.5, 0.0]);
    }

    /// GRAVITY — the closed form: one tick imparts exactly
    /// g·dt downward, the accumulation is the per-tick expression,
    /// and the terminal fall clamps.
    #[test]
    fn gravity_integrates_the_closed_form_and_clamps_at_terminal() {
        let mut world = DynamicsWorld::new(config());
        // High enough that no contact forms for a few ticks.
        let id = world
            .add_body(&crate_spec([0.0, 10.5, 0.0], [0.0; 3]))
            .unwrap();
        world.step(&room(), &[], DT);
        assert_eq!(world.body(id).unwrap().velocity()[1], -(25.0f32 * DT));
        let mut expected = -(25.0f32 * DT);
        for _ in 0..9 {
            world.step(&room(), &[], DT);
            expected = (expected - 25.0 * DT).max(-50.0);
        }
        assert_eq!(world.body(id).unwrap().velocity()[1], expected);

        let mut world = DynamicsWorld::new(config());
        let id = world
            .add_body(&crate_spec([0.0, 10.5, 0.0], [0.0, -60.0, 0.0]))
            .unwrap();
        world.step(&room(), &[], DT);
        assert_eq!(
            world.body(id).unwrap().velocity()[1],
            -50.0,
            "the terminal fall clamps the integration"
        );
    }

    /// THE LANDING — a body falling onto the ground plane lands with
    /// its bottom EXACTLY on the plane (the ground arm's clamp is
    /// the exact f32 identity x + (0 − x)), keeps no velocity (the
    /// dead material's landing rule), and rests.
    #[test]
    fn a_falling_body_lands_exactly_on_the_plane_and_rests() {
        let mut world = DynamicsWorld::new(config());
        let id = world
            .add_body(&crate_spec([0.0, 5.5, 0.0], [0.0; 3]))
            .unwrap();
        for _ in 0..60 {
            world.step(&room(), &[], DT);
            let body = world.body(id).unwrap();
            if body.velocity()[1] == 0.0 {
                assert_eq!(body.center()[1], 0.5, "resting center after the landing");
                let (min, _) = body.bounds();
                assert_eq!(min[1], 0.0, "the bottom lands EXACTLY on the plane");
                break;
            }
        }
        let body = world.body(id).unwrap();
        assert_eq!(
            body.velocity(),
            [0.0, 0.0, 0.0],
            "the landing zeroed the fall"
        );
        assert_eq!(body.center()[1], 0.5);
    }

    /// THE PUSH — the matrix's engagement cell: a pusher within the
    /// contact band imparts its normal velocity through the impulse
    /// (the infinite-mass kinematic transfer), and the ground
    /// friction decelerates at exactly μ·g per tick (the Coulomb
    /// clamp on the gravity-cancelling normal impulse).
    #[test]
    fn the_pusher_impulse_matches_the_pusher_velocity_and_friction_decelerates_at_mu_g() {
        let mut world = DynamicsWorld::new(config());
        let id = world
            .add_body(&crate_spec([0.0, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        // The player's box a SKIN short of the crate's +Z face
        // (z = 0.5), walking at 4 m/s into it.
        let pusher = walking_player(0.5 + SKIN, 4.0);
        world.step(&room(), &[pusher], DT);
        let body = world.body(id).unwrap();
        assert!(
            (body.velocity()[2] + 4.0).abs() < 1e-6,
            "the pusher's normal velocity transfers (got {})",
            body.velocity()[2]
        );
        // While PUSHED the crate holds the pusher's speed exactly:
        // the pusher contact's normal IS the push axis (its friction
        // never opposes the push), and its impulse re-imparts the
        // ground friction's Coulomb-clamped deficit inside the same
        // solve. The μ·g deceleration law belongs to the RELEASED
        // crate (its own battery below).
        let mut pusher = pusher;
        for _ in 0..3 {
            pusher.min[2] -= 4.0 * DT;
            pusher.max[2] -= 4.0 * DT;
            world.step(&room(), &[pusher], DT);
            let v = world.body(id).unwrap().velocity()[2];
            assert!(
                (v + 4.0).abs() < 1e-5,
                "the pushed crate holds the pusher's speed (got {v})"
            );
        }

        // The sustained push: the pusher advances with its velocity
        // and the crate keeps its pace exactly.
        let mut pushed_distance = 3.0 * 4.0 * DT;
        for _ in 0..10 {
            let report = world.step(&room(), &[pusher], DT);
            assert!(report.contacts >= 2, "ground + pusher contacts stay alive");
            pusher.min[2] -= 4.0 * DT;
            pusher.max[2] -= 4.0 * DT;
            pushed_distance += 4.0 * DT;
        }
        let body = world.body(id).unwrap();
        assert!(
            body.center()[2] < -0.3,
            "the crate moved across the floor (got {})",
            body.center()[2]
        );
        assert!(
            (body.center()[2] + pushed_distance).abs() < 0.05,
            "the crate keeps the pusher's pace (crate {} vs pusher {})",
            body.center()[2],
            -pushed_distance
        );
    }

    /// THE SQUEEZE — opposing pushes: the player driving the crate
    /// into the wall. The static world solves LAST (the rank law),
    /// so the squeezed body ends every tick at rest with its
    /// velocity exactly zero, its position pinned at the wall face a
    /// SKIN clear, and the steady squeeze is a fixed point: further
    /// pushed ticks leave the state fingerprint identical.
    #[test]
    fn opposing_pushes_end_stationary_at_the_wall_as_a_fixed_point() {
        let mut world = DynamicsWorld::new(config());
        // The crate near the back wall (the wall's inner face at
        // z = −4.0; the crate's −Z face reaches it).
        let id = world
            .add_body(&crate_spec([0.0, 0.5, -3.2], [0.0; 3]))
            .unwrap();
        let mut pusher = walking_player(-2.7 + SKIN, 4.0);
        for _ in 0..20 {
            world.step(&room(), &[pusher], DT);
            // The FOLLOWING pusher: the seam's player is stopped at
            // the crate's face by its own world mirror, so the
            // module-level drive holds the pusher a skin short of
            // the crate's current face — it never penetrates (an
            // over-driven pusher jammed into a wall-pinned body
            // would eventually eject it along the minimal-push
            // axis: the honest resolution of an over-constrained
            // drive, and a situation the play seam cannot produce).
            let crate_face = world.body(id).unwrap().bounds().1[2];
            pusher.min[2] = crate_face + SKIN;
            pusher.max[2] = pusher.min[2] + 0.7;
        }
        let body = world.body(id).unwrap();
        assert_eq!(
            body.velocity(),
            [0.0, 0.0, 0.0],
            "the wall gets the last word"
        );
        let (min, _) = body.bounds();
        assert!(
            (min[2] - (-4.0 + SKIN)).abs() < 1e-6,
            "pinned at the wall face a skin clear (got {})",
            min[2]
        );
        assert!(min[2] > -4.0, "never through the wall");

        // The fixed point: keep pushing; the body's STATE never
        // moves (the contact separation's growth is the pusher's own
        // jam depth — an artifact of driving a pusher into a
        // wall-pinned body at the module level; the seam's player
        // never penetrates, its own world mirror stops it at the
        // face).
        let pinned = (
            world.body(id).unwrap().center(),
            world.body(id).unwrap().velocity(),
        );
        // The fixed point: keep pushing — the pusher FOLLOWS (holds
        // the skin contact, exactly what the seam's player does via
        // its own world mirror) — and the body's state never moves.
        for _ in 0..10 {
            world.step(&room(), &[pusher], DT);
            let crate_face = world.body(id).unwrap().bounds().1[2];
            pusher.min[2] = crate_face + SKIN;
            pusher.max[2] = pusher.min[2] + 0.7;
        }
        assert_eq!(
            (
                world.body(id).unwrap().center(),
                world.body(id).unwrap().velocity()
            ),
            pinned,
            "the steady squeeze changes no body state"
        );
    }

    /// TIES — equal penetration on two axes resolves to the LOWEST
    /// axis (the collision core's law): a body spawned straddling a
    /// collider's corner with exactly equal X and Y overlap
    /// depenetrates along X, leaving Y untouched.
    #[test]
    fn contact_axis_ties_resolve_to_the_lowest_axis() {
        let statics = CollisionWorld::new(0.0).with_collider(StaticCollider {
            min: [0.0, 0.0, 0.0],
            max: [2.0, 2.0, 2.0],
        });
        let mut world = DynamicsWorld::new(config());
        // Half extents 1: the box [1.5..3.5] on X and Y overlaps the
        // collider's [0..2] by exactly 0.5 on both axes (the crate
        // spec's 0.5 halves would merely touch — no depenetration).
        let straddler = BodySpec {
            half: [1.0; 3],
            center: [2.5, 2.5, 1.0],
            velocity: [0.0; 3],
            mass: 30.0,
            restitution: 0.0,
            friction: 0.4,
        };
        let id = world.add_body(&straddler).unwrap();
        world.step(&statics, &[], DT);
        let body = world.body(id).unwrap();
        let expected_x = 2.5 + (0.5 + SKIN);
        assert!(
            (body.center()[0] - expected_x).abs() < 1e-6,
            "the X tie wins: pushed out on X (got {})",
            body.center()[0]
        );
        assert!(
            body.center()[1] < 2.5,
            "Y is left to the integration (gravity), not the tie"
        );
    }

    /// THE FAST BODY — the reference trace: a prism at 60 m/s
    /// (one full metre per tick) toward a wall 0.2 m thick never
    /// tunnels: the swept integration stops it at the wall's face a
    /// SKIN clear on the FIRST tick, the landing rule kills the
    /// velocity, and the body rests and sleeps. The per-tick
    /// fingerprint sequence is pinned.
    #[test]
    fn the_fast_body_sweeps_the_thin_wall_the_pinned_reference_trace() {
        let mut world = DynamicsWorld::new(config());
        // Spawn with the −Z face 0.6 m from the wall's inner face:
        // one tick's travel (1.0 m) would bury it 0.4 m PAST the
        // wall's outer face if integration teleported.
        let id = world
            .add_body(&crate_spec([0.0, 0.5, -2.9], [0.0, 0.0, -60.0]))
            .unwrap();
        world.step(&room(), &[], DT);
        let body = world.body(id).unwrap();
        assert_eq!(
            body.velocity()[2],
            0.0,
            "the landing rule killed the 60 m/s"
        );
        let (min, _) = body.bounds();
        assert!(
            (min[2] - (-4.0 + SKIN)).abs() < 1e-6,
            "stopped at the wall face a skin clear (got {})",
            min[2]
        );
        assert!(min[2] > -4.0, "NO TUNNEL through the 0.2 m wall");
        // The reference trace: the per-tick fingerprints from spawn
        // through rest and sleep, pinned.
        let mut trace = vec![fingerprint_of(&world)];
        for _ in 0..SLEEP_DELAY_TICKS as usize + 5 {
            world.step(&room(), &[], DT);
            trace.push(fingerprint_of(&world));
        }
        assert!(
            world.body(id).unwrap().asleep(),
            "the fast body comes to rest and sleeps"
        );
        let mut fp = Fingerprinter::new();
        fp.write_str("r41c-fast-body-reference/1");
        for step in trace {
            fp.write_u64(step);
        }
        assert_eq!(
            fp.finish_hex(),
            "dc683a332cd732e7",
            "the pinned reference trace (measured at this tree; the              position asserts above carry the physics)"
        );
    }

    /// MOMENTUM — the exchange between movers conserves momentum
    /// and splits it by mass: two equal crates, one sliding into the
    /// other at 6 m/s, end with equal velocities (the equal-mass
    /// split), the total momentum preserved.
    #[test]
    fn the_body_body_exchange_splits_momentum_by_mass() {
        let mut world = DynamicsWorld::new(config());
        // Frictionless crates: the clean exchange known-answer (the
        // ground friction's own deceleration law has its dedicated
        // battery below).
        let mut slick = crate_spec([0.0, 0.5, 1.0], [0.0, 0.0, -6.0]);
        slick.friction = 0.0;
        let moving = world.add_body(&slick).unwrap();
        let mut slick = crate_spec([0.0, 0.5, 0.0], [0.0; 3]);
        slick.friction = 0.0;
        let resting = world.add_body(&slick).unwrap();
        // Tick 1: the bodies spawn touching, so the contact exists
        // immediately and the impulse splits the spawned approach on
        // the exchange tick itself.
        world.step(&room(), &[], DT);
        let (a, b) = (
            world.body(moving).unwrap().velocity()[2],
            world.body(resting).unwrap().velocity()[2],
        );
        assert!(
            (a - b).abs() < 1e-5,
            "equal masses split the approach equally (got {a} vs {b})"
        );
        assert!(
            (a + 3.0).abs() < 1e-5 && (b + 3.0).abs() < 1e-5,
            "each carries half the approach (got {a} and {b})"
        );
        let total = 30.0 * a + 30.0 * b;
        assert!(
            (total - (-180.0)).abs() < 1e-3,
            "momentum is conserved through the exchange (got {total})"
        );
        assert!(a < 0.0 && b < 0.0, "both move on toward −Z");
    }

    /// RESTITUTION — a bouncy prism (e = 0.5) dropped from height
    /// bounces (the impact velocity reverses scaled by e, surviving
    /// the landing through the restitution-gated landing rule),
    /// decays below the restitution threshold, rests, and sleeps.
    #[test]
    fn a_bouncy_prism_bounces_decays_and_sleeps() {
        let mut world = DynamicsWorld::new(config());
        let mut spec = crate_spec([0.0, 2.5, 0.0], [0.0; 3]);
        spec.restitution = 0.5;
        let id = world.add_body(&spec).unwrap();
        let mut bounces = 0;
        let mut was_rising = false;
        for _ in 0..600 {
            world.step(&room(), &[], DT);
            let v_y = world.body(id).unwrap().velocity()[1];
            if v_y > 0.0 {
                was_rising = true;
            } else if was_rising && v_y <= 0.0 {
                bounces += 1;
                was_rising = false;
            }
            if world.body(id).unwrap().asleep() {
                break;
            }
        }
        assert!(
            bounces >= 2,
            "the prism bounced at least twice (got {bounces})"
        );
        assert!(
            world.body(id).unwrap().asleep(),
            "it comes to rest and sleeps"
        );
        let body = world.body(id).unwrap();
        assert_eq!(
            body.center(),
            [0.0, 0.5, 0.0],
            "resting on the floor at the end"
        );
    }

    /// THE BOUNDS REBOUND — the matrix's restitution cell against
    /// the MOVEMENT BOUNDS (the authored interior's faces, not a
    /// static collider): a lively prism (e = 0.5) arriving at either
    /// face at 5 m/s reflects at −e·v = ∓2.5 m/s — the contact's
    /// restitution target rides the SOLVER'S normal convention (the
    /// normal points from the face toward the owner; approaching is
    /// negative), exactly the static-collider and ground forms. The
    /// dead material (e = 0, the play crate) targets zero either
    /// way, so this cell is invisible to the authored course — it
    /// needed its own witness.
    #[test]
    fn a_rebounding_prism_reflects_off_the_movement_bounds_at_e_times_v() {
        let mut world = DynamicsWorld::new(config());
        let mut toward_max = crate_spec([3.5, 1.5, 0.0], [5.0, 0.0, 0.0]);
        toward_max.restitution = 0.5;
        let mut toward_min = crate_spec([-3.5, 1.5, 0.0], [-5.0, 0.0, 0.0]);
        toward_min.restitution = 0.5;
        let at_max = world.add_body(&toward_max).unwrap();
        let at_min = world.add_body(&toward_min).unwrap();
        // Both boxes sit flush at their face (a zero gap is within
        // the contact band; the bounds backstop shifts nothing), far
        // from the floor, the walls and each other — the bounds
        // faces are the ONLY contacts.
        world.step(&room(), &[], DT);
        let v_max = world.body(at_max).unwrap().velocity()[0];
        let v_min = world.body(at_min).unwrap().velocity()[0];
        assert!(
            (v_max + 2.5).abs() < 1e-5,
            "the max-face arrival at +5 reflects at −e·v (got {v_max})"
        );
        assert!(
            (v_min - 2.5).abs() < 1e-5,
            "the min-face arrival at −5 reflects at −e·v (got {v_min})"
        );
        // The rebound separates: the second tick's position moves
        // AWAY from each face (the dead-stop failure mode pins the
        // box at the face with the velocity gone).
        world.step(&room(), &[], DT);
        let away_from_max = world.body(at_max).unwrap().center()[0];
        let away_from_min = world.body(at_min).unwrap().center()[0];
        assert!(
            away_from_max < 3.5,
            "the max-face body separates from the face (got {away_from_max})"
        );
        assert!(
            away_from_min > -3.5,
            "the min-face body separates from the face (got {away_from_min})"
        );
    }

    /// THE STACK — the matrix's stacked-bodies cell: two crates
    /// stacked settle together and sleep as ONE island on the same
    /// tick; a gentle push wakes BOTH (the island law) and moves the
    /// stack as a unit (the pair friction holds the top on the
    /// bottom at the gentle speed).
    #[test]
    fn a_stack_sleeps_as_one_island_and_wakes_and_moves_together() {
        let mut world = DynamicsWorld::new(config());
        let bottom = world
            .add_body(&crate_spec([0.0, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        let top = world
            .add_body(&crate_spec([0.0, 1.5, 0.0], [0.0; 3]))
            .unwrap();
        let mut reports = Vec::new();
        let mut island_slept = 0;
        for _ in 0..SLEEP_DELAY_TICKS + 10 {
            let report = world.step(&room(), &[], DT);
            reports.push(report.contacts);
            if report.slept > 0 {
                island_slept = report.slept;
                break;
            }
        }
        assert_eq!(island_slept, 2, "the whole island sleeps on one tick");
        assert!(world.body(bottom).unwrap().asleep() && world.body(top).unwrap().asleep());
        let resting_y = 1.5 + SKIN;
        assert!(
            (world.body(top).unwrap().center()[1] - resting_y).abs() < 1e-6,
            "the top rests a skin clear on the bottom (got {})",
            world.body(top).unwrap().center()[1]
        );
        assert_eq!(world.body(bottom).unwrap().center(), [0.0, 0.5, 0.0]);
        // The reports carried the stack's contact chain.
        assert!(
            reports.iter().any(|contacts| *contacts >= 2),
            "ground + pair contacts stay alive while settling"
        );

        // The gentle push (0.5 m/s — above the wake speed, below the
        // friction transfer that would shear the stack): both wake,
        // the stack translates together.
        let pusher = walking_player(0.5 + SKIN, 0.5);
        let report = world.step(&room(), &[pusher], DT);
        assert_eq!(report.woken, 2, "the island wakes as one unit");
        let mut pusher = pusher;
        for _ in 0..30 {
            world.step(&room(), &[pusher], DT);
            pusher.min[2] -= 0.5 * DT;
            pusher.max[2] -= 0.5 * DT;
        }
        let (bottom_z, top_z) = (
            world.body(bottom).unwrap().center()[2],
            world.body(top).unwrap().center()[2],
        );
        assert!(
            (bottom_z - top_z).abs() < 1e-3,
            "the stack translated together (bottom {bottom_z} vs top {top_z})"
        );
        assert!(bottom_z < -0.1, "it actually moved (got {bottom_z})");
    }

    /// SLEEPING ISLANDS WAKING ON IMPULSE — the wake gate: a pusher
    /// brushing a sleeping body BELOW the wake speed never wakes it;
    /// at or beyond the speed the island wakes. The wake needs the
    /// contact band, not overlap.
    #[test]
    fn the_wake_gate_is_the_impulse_speed() {
        let mut world = DynamicsWorld::new(config());
        let id = world
            .add_body(&crate_spec([0.0, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        for _ in 0..SLEEP_DELAY_TICKS + 1 {
            world.step(&room(), &[], DT);
        }
        assert!(world.body(id).unwrap().asleep());

        // A brush (0.04 m/s < WAKE_SPEED): no wake.
        let brush = walking_player(0.5 + SKIN, WAKE_SPEED - 0.01);
        let report = world.step(&room(), &[brush], DT);
        assert_eq!(report.woken, 0, "a brush is not an impulse");
        assert!(world.body(id).unwrap().asleep());

        // An impulse (≥ WAKE_SPEED): the wake.
        let push = walking_player(0.5 + SKIN, WAKE_SPEED);
        let report = world.step(&room(), &[push], DT);
        assert_eq!(report.woken, 1);
        assert!(!world.body(id).unwrap().asleep());
    }

    /// THE SLIDE AND SLEEP — release: a crate given 4 m/s across
    /// the floor decelerates at μ·g, stops, and sleeps; the
    /// deceleration matches the closed form within the discrete
    /// accumulation.
    #[test]
    fn the_released_crate_decelerates_at_mu_g_and_sleeps() {
        let mut world = DynamicsWorld::new(config());
        let id = world
            .add_body(&crate_spec([0.0, 0.5, 0.0], [0.0, 0.0, 4.0]))
            .unwrap();
        let decel = 0.4 * 25.0 * DT;
        let mut ticks = 0;
        while !world.body(id).unwrap().asleep() {
            ticks += 1;
            world.step(&room(), &[], DT);
            let v = world.body(id).unwrap().velocity()[2];
            let expected = (4.0 - decel * ticks as f32).max(0.0);
            assert!(
                (v - expected).abs() < 1e-3,
                "tick {ticks}: μ·g deceleration (got {v}, expected {expected})"
            );
            assert!(ticks < 200, "the crate comes to rest");
        }
        assert!(
            ticks >= SLEEP_DELAY_TICKS as usize,
            "sleep follows rest by the delay"
        );
        assert_eq!(world.body(id).unwrap().velocity(), [0.0, 0.0, 0.0]);
    }

    /// SAVE MID-CONTACT AND RESTART — the matrix's restart cell: a
    /// mid-push world encodes to the wire form, decodes to the same
    /// state, and the restored continuation is bit-identical per
    /// tick to the uninterrupted run (the checkpoint comparison at
    /// every tick, not just the end state).
    #[test]
    fn the_state_round_trips_and_continues_identically_mid_contact() {
        const COURSE_TICKS: usize = 15 + 40;
        let course = |world: &mut DynamicsWorld| -> Vec<u64> {
            let mut pusher = walking_player(0.5 + SKIN, 4.0);
            let mut fingerprints = Vec::new();
            for _ in 0..COURSE_TICKS {
                world.step(&room(), &[pusher], DT);
                pusher.min[2] -= 4.0 * DT;
                pusher.max[2] -= 4.0 * DT;
                fingerprints.push(fingerprint_of(world));
            }
            fingerprints
        };

        let mut uninterrupted = DynamicsWorld::new(config());
        uninterrupted
            .add_body(&crate_spec([0.0, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        let whole = course(&mut uninterrupted);
        // The continuation from the snapshot point (tick 15) onward.
        let expected = &whole[15..];

        // The mid-contact snapshot: 15 ticks in, mid-push (velocity
        // nonzero, contacts live).
        let mut original = DynamicsWorld::new(config());
        original
            .add_body(&crate_spec([0.0, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        let mut pusher = walking_player(0.5 + SKIN, 4.0);
        for _ in 0..15 {
            original.step(&room(), &[pusher], DT);
            pusher.min[2] -= 4.0 * DT;
            pusher.max[2] -= 4.0 * DT;
        }
        assert!(
            original.contacts().len() >= 2,
            "mid-contact: contacts are live"
        );
        assert!(
            original.body(BodyId(0)).unwrap().velocity()[2] < 0.0,
            "mid-push"
        );

        let mut encoder = Encoder::new();
        original.encode(&mut encoder);
        let bytes = encoder.into_bytes();
        let mut decoder = Decoder::new(&bytes);
        let mut restored = DynamicsWorld::decode(&mut decoder, config()).unwrap();
        assert_eq!(
            restored.bodies(),
            original.bodies(),
            "the decoded state equals the encoded state"
        );
        assert_eq!(restored.tick(), original.tick());

        // The continuation: re-derive the pusher's mid-course
        // position (the deterministic prefix — the replay pillar),
        // then compare every tick.
        let mut pusher = walking_player(0.5 + SKIN, 4.0);
        for _ in 0..15 {
            pusher.min[2] -= 4.0 * DT;
            pusher.max[2] -= 4.0 * DT;
        }
        let mut fingerprints = Vec::new();
        for _ in 0..40 {
            restored.step(&room(), &[pusher], DT);
            pusher.min[2] -= 4.0 * DT;
            pusher.max[2] -= 4.0 * DT;
            fingerprints.push(fingerprint_of(&restored));
        }
        assert_eq!(
            fingerprints, expected,
            "the restored continuation is identical at EVERY checkpoint"
        );

        // And the encode is a pure function: re-encoding the
        // restored world reproduces the same bytes.
        let mut encoder = Encoder::new();
        restored.encode(&mut encoder);
        // (The restored world has advanced 40 more ticks than the
        // snapshot; re-encode the snapshot world instead.)
        let mut encoder = Encoder::new();
        original.encode(&mut encoder);
        assert_eq!(encoder.into_bytes(), bytes, "the encoding is deterministic");
    }

    /// THE WIRE'S FAIL-CLOSED CORPUS — the house discipline: wrong
    /// domain, wrong version, truncation at every boundary,
    /// noncanonical id order, duplicate ids, a watermark
    /// regression, and trailing bytes all refuse typed, never
    /// repair.
    #[test]
    fn the_wire_refuses_every_malformed_stream() {
        let mut world = DynamicsWorld::new(config());
        world
            .add_body(&crate_spec([0.0, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        world
            .add_body(&crate_spec([2.0, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        world.step(&room(), &[], DT);
        let mut encoder = Encoder::new();
        world.encode(&mut encoder);
        let good = encoder.into_bytes();

        // Truncation at every byte boundary.
        for cut in 0..good.len() {
            let mut decoder = Decoder::new(&good[..cut]);
            assert!(
                DynamicsWorld::decode(&mut decoder, config()).is_err(),
                "truncation at {cut} refuses"
            );
        }
        // Trailing bytes.
        let mut trailing = good.clone();
        trailing.push(0);
        let mut decoder = Decoder::new(&trailing);
        assert!(matches!(
            DynamicsWorld::decode(&mut decoder, config()),
            Err(SaveError::Trailing { .. })
        ));
        // Wrong version.
        let mut versioned = good.clone();
        let at = wire_offset(WireField::Version);
        versioned[at..at + 4].copy_from_slice(&2u32.to_le_bytes());
        let mut decoder = Decoder::new(&versioned);
        assert!(matches!(
            DynamicsWorld::decode(&mut decoder, config()),
            Err(SaveError::Version { .. })
        ));
        // A doctored watermark (the id at or above it).
        let mut watermark = good.clone();
        let at = wire_offset(WireField::Watermark);
        watermark[at..at + 4].copy_from_slice(&0u32.to_le_bytes());
        let mut decoder = Decoder::new(&watermark);
        assert!(matches!(
            DynamicsWorld::decode(&mut decoder, config()),
            Err(SaveError::Integrity(_))
        ));
        // Body 1's id doctored to 0 duplicates body 0's.
        let mut descending = good.clone();
        let at = wire_offset(WireField::Body1Id);
        descending[at..at + 4].copy_from_slice(&0u32.to_le_bytes());
        let mut decoder = Decoder::new(&descending);
        assert!(matches!(
            DynamicsWorld::decode(&mut decoder, config()),
            Err(SaveError::Duplicate { .. }) | Err(SaveError::Order { .. })
        ));
        // A noncanonical asleep discriminant: the flag is a 0/1
        // boolean on the wire — every other byte is corruption,
        // never a truthy "sleeping" (the house fail-closed flag
        // rule; `npc_world_save::read_flag` is the canonical form).
        for discriminant in [2u8, 255u8] {
            let mut noncanonical = good.clone();
            let at = wire_offset(WireField::Body0Asleep);
            noncanonical[at] = discriminant;
            let mut decoder = Decoder::new(&noncanonical);
            assert!(
                matches!(
                    DynamicsWorld::decode(&mut decoder, config()),
                    Err(SaveError::Enum { .. })
                ),
                "asleep discriminant {discriminant} refuses fail-closed"
            );
        }
    }

    /// THE CHECKPOINT COMPARISON — identical step sequences produce
    /// bit-identical state AND contact fingerprints at every
    /// checkpoint, and a changed input diverges them (the
    /// fail-visible teeth): the determinism pillar at the module's
    /// own surface, measured on this platform and composed to every
    /// platform by construction (fixed-order integer-keyed IEEE
    /// arithmetic with no libm, no cfg, no platform type — the
    /// cfg-gate law's platform-uniform inference).
    #[test]
    fn identical_sequences_fingerprint_identically_and_inputs_diverge() {
        let run = |speed: f32| -> Vec<u64> {
            let mut world = DynamicsWorld::new(config());
            world
                .add_body(&crate_spec([0.0, 0.5, 0.0], [0.0; 3]))
                .unwrap();
            let mut pusher = walking_player(0.5 + SKIN, speed);
            let mut fingerprints = Vec::new();
            for _ in 0..60 {
                world.step(&room(), &[pusher], DT);
                pusher.min[2] -= speed * DT;
                pusher.max[2] -= speed * DT;
                fingerprints.push(fingerprint_of(&world));
            }
            fingerprints
        };
        let first = run(4.0);
        let second = run(4.0);
        assert_eq!(first, second, "identical inputs, identical checkpoints");
        let changed = run(4.1);
        assert_ne!(first, changed, "a changed input diverges the checkpoints");
        assert!(
            first.iter().zip(changed.iter()).any(|(a, b)| a != b),
            "the divergence is observable at some checkpoint"
        );
    }

    /// THE STABLE IDS AND CONTACT ORDER — the contact identities
    /// are the integer tuples, sorted, with no float participation:
    /// a resting crate's ground contact carries the same key every
    /// tick, and a second body adds its pair contact in the sorted
    /// order.
    #[test]
    fn contact_ids_are_stable_integer_tuples_in_sorted_order() {
        // Exact static contacts across the grid gate. The local box
        // straddles a cell boundary. Unrelated boxes cannot alter IDs,
        // impulses or serialized state, even during impact and sleep.
        let local = room().with_box([0.0, 0.0, -0.5], 1.0, 1.0);
        for n in [126, 127, 4096] {
            let mut large = local.clone();
            for i in 0..n {
                large = large.with_box([20.0 + i as f32 * 2.0, 0.0, 0.0], 1.0, 1.0);
            }
            let mut reference = DynamicsWorld::new(config());
            let mut actual = DynamicsWorld::new(config());
            let spec = crate_spec([0.0, 0.5, 1.25], [0.0, 0.0, -4.0]);
            reference.add_body(&spec).unwrap();
            actual.add_body(&spec).unwrap();
            let mut hit = false;
            for _ in 0..90 {
                reference.step(&local, &[], DT);
                actual.step(&large, &[], DT);
                hit |= actual
                    .contacts()
                    .iter()
                    .any(|c| c.other == ContactOther::Static(1));
                assert_eq!(actual.contacts(), reference.contacts());
                assert_eq!(fingerprint_of(&actual), fingerprint_of(&reference));
            }
            assert!(hit);
        }
        let mut world = DynamicsWorld::new(config());
        world
            .add_body(&crate_spec([0.0, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        world
            .add_body(&crate_spec([2.0, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        for _ in 0..3 {
            world.step(&room(), &[], DT);
        }
        let contacts = world.contacts();
        // Two per body: the ground plane and the floor's bounds face
        // (the documented redundancy — the same physical plane).
        assert_eq!(contacts.len(), 4, "two contacts per resting body");
        for owner in 0..2u32 {
            let own = contacts
                .iter()
                .filter(|c| c.owner == owner)
                .collect::<Vec<_>>();
            assert_eq!(own.len(), 2, "two contacts for body {owner}");
            assert!(own.iter().any(|c| c.other == ContactOther::Ground));
            assert!(own.iter().any(|c| c.other == ContactOther::BoundsMin(1)));
            for contact in own {
                assert_eq!(contact.axis, 1);
                assert_eq!(contact.sign, 1);
            }
        }
        // The sorted order is total: the key sequence ascends.
        for pair in contacts.windows(2) {
            assert!(
                (pair[0].owner, pair[0].other) < (pair[1].owner, pair[1].other),
                "the contact list is sorted by the stable key"
            );
        }
    }

    /// THE ALLOCATION DISCIPLINE — after the first step nothing
    /// allocates: the contact set and the island scratch are
    /// retained, cleared and refilled in place (the crowd-tick
    /// precedent). Measured as the retained capacities' stability
    /// over a sustained run — bounded by the population, never
    /// growing with tick count.
    #[test]
    fn sustained_steps_reuse_the_retained_scratch() {
        let mut world = DynamicsWorld::new(config());
        for index in 0..6 {
            world
                .add_body(&crate_spec([-3.0 + 1.2 * index as f32, 0.5, 0.0], [0.0; 3]))
                .unwrap();
        }
        world.step(&room(), &[], DT);
        let contacts_capacity = world.contacts.capacity();
        let marks_capacity = world.island_marks.capacity();
        let sources_capacity = world.wake_sources.capacity();
        for _ in 0..1000 {
            world.step(&room(), &[], DT);
        }
        assert_eq!(world.contacts.capacity(), contacts_capacity);
        assert_eq!(world.island_marks.capacity(), marks_capacity);
        assert_eq!(
            world.wake_sources.capacity(),
            sources_capacity,
            "the awake-source set is retained scratch too"
        );
        assert!(
            contacts_capacity <= 64,
            "the retained scratch is bounded by the population (got {contacts_capacity})"
        );
        assert!(
            world.contacts.len() <= 2 * 6,
            "two contacts per resting body (ground + the floor bounds face), got {}",
            world.contacts.len()
        );
    }

    /// The finding-6 ladder shape: `population` separated 1 m crates
    /// at 3 m spacing on the open ground plane (no statics, no
    /// bounds, no pushers), settled asleep — Astra's probe verbatim
    /// (the same geometry, constants and tick cadence its measured
    /// ladder rode).
    fn settled_ladder(statics: &CollisionWorld, population: usize) -> DynamicsWorld {
        let mut world = DynamicsWorld::new(config());
        for index in 0..population {
            world
                .add_body(&crate_spec([3.0 * index as f32, 0.5, 0.0], [0.0; 3]))
                .unwrap();
        }
        for _ in 0..64 {
            world.step(statics, &[], DT);
        }
        assert!(
            world.bodies().iter().all(|body| body.asleep()),
            "the ladder must settle asleep before it is measured"
        );
        world
    }

    /// Settles a small world asleep the stack battery's own way:
    /// step until an island sleeps, bounded by the delay plus slack.
    fn settle(world: &mut DynamicsWorld, statics: &CollisionWorld) {
        for _ in 0..SLEEP_DELAY_TICKS + 10 {
            if world.step(statics, &[], DT).slept > 0 {
                break;
            }
        }
        assert!(
            world.bodies().iter().all(|body| body.asleep()),
            "the scenario must settle asleep before it is measured"
        );
    }

    /// An authored world with every body forced asleep on the wire —
    /// the only way in to an asleep body HOLDING authored velocity
    /// (a legitimate decoded state; the corpus's own doctoring
    /// discipline).
    fn asleep_on_the_wire(world: DynamicsWorld) -> DynamicsWorld {
        let mut encoder = Encoder::new();
        world.encode(&mut encoder);
        let mut bytes = encoder.into_bytes();
        let domain = 8 + DYNAMICS_SAVE_DOMAIN.len();
        let header = 4 + 4 + 8 + 8 + 8;
        for index in 0..world.bodies().len() {
            let asleep_at = domain + header + index * BODY_RECORD + BODY_RECORD_ASLEEP;
            bytes[asleep_at] = 1;
        }
        let mut decoder = Decoder::new(&bytes);
        DynamicsWorld::decode(&mut decoder, config()).unwrap()
    }

    /// THE FINDING-6 LADDER (Astra's sleeping-body curve): the
    /// settled world's per-tick wake work must be NEAR-LINEAR in
    /// population — asserted in deterministic work units (the wake
    /// pre-pass's candidate-source loop iterations), never wall
    /// clock. The quadratic base scanned EVERY body for EVERY
    /// sleeper — population² pure skip iterations with nothing awake
    /// at all, the measured 31/114/436 µs at 256/512/1024 — so the
    /// bound the fix must hold is a small multiple of the population
    /// per settled step.
    #[test]
    fn the_settled_ladders_wake_work_stays_near_linear_in_population() {
        let statics = CollisionWorld::new(0.0);
        for population in [16, 64, 256] {
            let mut world = settled_ladder(&statics, population);
            let report = world.step(&statics, &[], DT);
            assert_eq!(report.awake, 0, "the ladder stays settled");
            assert_eq!(report.woken, 0, "nothing wakes a separated world");
            assert!(
                report.wake_candidate_visits <= 4 * population,
                "population {population}: {} wake candidate visits is not near-linear",
                report.wake_candidate_visits
            );
        }
    }

    /// THE PAIR LAW — the wake pre-pass pays only the genuine
    /// candidate pairs, sleepers × (pushers + awake + woken +
    /// slept), never sleepers × population: a settled ladder beside
    /// movers in their own lanes must examine each sleeper against
    /// each mover (40 × 8 here), not against all 48 bodies. This is
    /// the pair contract until a broad phase replaces it (the
    /// finding-6 action's own boundary).
    #[test]
    fn the_wake_scan_pays_only_the_awake_pair_candidates() {
        let statics = CollisionWorld::new(0.0);
        const SLEEPERS: usize = 40;
        const MOVERS: usize = 8;
        let mut world = DynamicsWorld::new(config());
        for index in 0..SLEEPERS {
            world
                .add_body(&crate_spec([3.0 * index as f32, 0.5, 0.0], [0.0; 3]))
                .unwrap();
        }
        // The movers spawn beyond the ladder, high, with horizontal
        // speed — awake through the whole settle (falling never
        // accumulates slow ticks) and far from every sleeper's band.
        for index in 0..MOVERS {
            world
                .add_body(&crate_spec(
                    [3.0 * (SLEEPERS + 2 + 2 * index) as f32, 10.5, 0.0],
                    [2.0, 0.0, 0.0],
                ))
                .unwrap();
        }
        for _ in 0..64 {
            world.step(&statics, &[], DT);
        }
        assert_eq!(
            world.bodies().iter().filter(|b| !b.asleep()).count(),
            MOVERS,
            "the movers never sleep inside the settle"
        );
        let report = world.step(&statics, &[], DT);
        assert_eq!(report.woken, 0, "no mover reaches a sleeper's band");
        let sleepers = SLEEPERS + MOVERS - report.awake;
        assert_eq!(sleepers, SLEEPERS, "the ladder stays settled");
        let sources = report.awake + report.woken + report.slept;
        assert!(
            report.wake_candidate_visits <= sleepers * sources,
            "{} candidate visits exceeds the pair law sleepers × sources = {sleepers} × {sources}",
            report.wake_candidate_visits
        );
    }

    /// THE BIT-IDENTITY SEAM (the tie-break law: determinism and
    /// correctness outrank speed) — the wake pass must wake EXACTLY
    /// what the original full scan woke. The reference below IS the
    /// original algorithm, verbatim; every scenario runs the
    /// production pass and the reference against wire-cloned
    /// identical worlds, and the two must agree body for body.
    #[test]
    fn the_wake_pass_wakes_exactly_what_the_full_scan_wakes() {
        for (mut production, pushers) in wake_oracle_scenarios() {
            let mut encoder = Encoder::new();
            production.encode(&mut encoder);
            let mut reference =
                DynamicsWorld::decode(&mut Decoder::new(&encoder.into_bytes()), config()).unwrap();
            let (production_woken, _) = production.wake_pass(&pushers);
            let reference_woken = reference_wake_full_scan(&mut reference, &pushers);
            assert_eq!(
                production_woken, reference_woken,
                "the production pass must wake the same count the full scan wakes"
            );
            for (produced, expected) in production.bodies().iter().zip(reference.bodies()) {
                assert_eq!(
                    produced.asleep(),
                    expected.asleep(),
                    "body {}: the sleep flags must agree",
                    produced.id().as_u32()
                );
                assert_eq!(
                    produced.slow_ticks(),
                    expected.slow_ticks(),
                    "body {}: the wake must reset the same timers",
                    produced.id().as_u32()
                );
                assert_eq!(
                    produced.center(),
                    expected.center(),
                    "body {}: the wake moves nothing",
                    produced.id().as_u32()
                );
            }
        }
    }

    /// The oracle battery: a dense pile woken by a fast body, the
    /// brush below the wake speed, the pusher impulse, the
    /// flood-redundancy arm (a pusher-woken body whose band neighbor
    /// wakes through the ISLAND FLOOD — the reason a prebuilt awake
    /// set needs no intra-pass growth: a wake source must be
    /// band-adjacent to its sleeper, and band-adjacency is symmetric,
    /// so any sleeper a just-woken body could reach is already in its
    /// flooded island), asleep bodies holding authored velocity, the
    /// movers-beside-sleepers mix, and the settled ladder — every
    /// shape the wake decision's equivalence must survive (the
    /// finding-6 action's own list: dense piles and mixed
    /// sleep/moving worlds against the original solver).
    fn wake_oracle_scenarios() -> Vec<(DynamicsWorld, Vec<KinematicPusher>)> {
        let statics = CollisionWorld::new(0.0);
        let mut scenarios = Vec::new();

        // A dense sleeping pile — the stack battery's own two-crate
        // island, settled by its own discipline — with a fast body
        // band-contacting the base: the whole island wakes.
        let mut pile = DynamicsWorld::new(config());
        pile.add_body(&crate_spec([0.0, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        pile.add_body(&crate_spec([0.0, 1.5, 0.0], [0.0; 3]))
            .unwrap();
        settle(&mut pile, &statics);
        pile.add_body(&crate_spec([1.0 + SKIN, 0.5, 0.0], [-3.0, 0.0, 0.0]))
            .unwrap();
        scenarios.push((pile, Vec::new()));

        // The brush: the same shape below the wake speed — no wake.
        let mut brush = DynamicsWorld::new(config());
        brush
            .add_body(&crate_spec([0.0, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        brush
            .add_body(&crate_spec([0.0, 1.5, 0.0], [0.0; 3]))
            .unwrap();
        settle(&mut brush, &statics);
        brush
            .add_body(&crate_spec([1.0 + SKIN, 0.5, 0.0], [-0.01, 0.0, 0.0]))
            .unwrap();
        scenarios.push((brush, Vec::new()));

        // The pusher impulse against a settled crate (the wake-gate
        // test's own pusher form).
        let mut pushed = DynamicsWorld::new(config());
        pushed
            .add_body(&crate_spec([0.0, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        settle(&mut pushed, &statics);
        scenarios.push((pushed, vec![walking_player(0.5 + SKIN, WAKE_SPEED)]));

        // The flood-redundancy arm: asleep X (id 0) holding authored
        // velocity, band-adjacent asleep Y (id 1), and a pusher
        // approaching X — X wakes by the pusher, Y by the flood.
        let mut chained = DynamicsWorld::new(config());
        chained
            .add_body(&crate_spec([0.0, 0.5, 0.0], [0.1, 0.0, 0.0]))
            .unwrap();
        chained
            .add_body(&crate_spec([1.0 + SKIN, 0.5, 0.0], [0.0; 3]))
            .unwrap();
        let chained = asleep_on_the_wire(chained);
        assert!(chained.bodies().iter().all(|body| body.asleep()));
        scenarios.push((
            chained,
            vec![KinematicPusher {
                min: [-1.2 - SKIN, 0.0, -0.35],
                max: [-0.5 - SKIN, 1.0, 0.35],
                velocity: [0.3, 0.0, 0.0],
            }],
        ));

        // The mix: a settled ladder beside two fast movers in their
        // own lanes — sources exist, nothing wakes.
        let mut mixed = settled_ladder(&statics, 10);
        mixed
            .add_body(&crate_spec([100.0, 0.5, 0.0], [2.0, 0.0, 0.0]))
            .unwrap();
        mixed
            .add_body(&crate_spec([110.0, 0.5, 0.0], [2.0, 0.0, 0.0]))
            .unwrap();
        scenarios.push((mixed, Vec::new()));

        // The settled ladder itself: no source at all.
        scenarios.push((settled_ladder(&statics, 12), Vec::new()));
        scenarios
    }

    /// The original wake pre-pass, verbatim: each sleeping body scans
    /// EVERY body for an awake band-contacting source — the
    /// per-sleeper full scan the quadratic ladder measured (Astra's
    /// finding 6). Retired from the step path; kept as the reference
    /// oracle the production pass is bit-compared against (the
    /// tie-break law: an optimization that cannot prove identity
    /// against the slower path does not land).
    fn reference_wake_full_scan(world: &mut DynamicsWorld, pushers: &[KinematicPusher]) -> usize {
        let DynamicsWorld {
            bodies,
            island_marks,
            island_queue,
            ..
        } = world;
        island_marks.iter_mut().for_each(|m| *m = false);
        island_queue.clear();
        let mut woken = 0;
        for sleeper in 0..bodies.len() {
            if !bodies[sleeper].asleep() || island_marks[sleeper] {
                continue;
            }
            let (s_min, s_max) = bodies[sleeper].bounds();
            let mut wake = false;
            'sources: for pusher in pushers {
                if let Some((axis, sign, _)) = prism_contact(s_min, s_max, pusher.min, pusher.max) {
                    let v_n = sign as f32
                        * (bodies[sleeper].velocity()[axis as usize]
                            - pusher.velocity[axis as usize]);
                    if v_n <= -WAKE_SPEED {
                        wake = true;
                        break 'sources;
                    }
                }
            }
            if !wake {
                'awake: for other in 0..bodies.len() {
                    if other == sleeper || bodies[other].asleep() {
                        continue;
                    }
                    let (o_min, o_max) = bodies[other].bounds();
                    if let Some((axis, sign, _)) = prism_contact(s_min, s_max, o_min, o_max) {
                        let v_n = sign as f32
                            * (bodies[sleeper].velocity()[axis as usize]
                                - bodies[other].velocity()[axis as usize]);
                        if v_n <= -WAKE_SPEED {
                            wake = true;
                            break 'awake;
                        }
                    }
                }
            }
            if wake {
                island_marks[sleeper] = true;
                let component_start = island_queue.len();
                island_queue.push(sleeper as u32);
                flood_island(bodies, island_marks, island_queue, component_start);
                for member in &island_queue[component_start..] {
                    let body = &mut bodies[*member as usize];
                    if body.asleep() {
                        body.asleep = false;
                        body.slow_ticks = 0;
                        woken += 1;
                    }
                }
            }
        }
        island_marks.iter_mut().for_each(|m| *m = false);
        island_queue.clear();
        woken
    }
}
