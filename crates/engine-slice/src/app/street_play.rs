//! The STREET PLAY CORE (the D6 production street — bigzip intake,
//! ANALYSIS.md §2 Lane C / DESKTOP-HANDOFF §C item 1): the one
//! authoritative production surface for the five-lot street's
//! PHYSICAL layout, its deterministic fixed-tick route, its player
//! collision world, and its presentation separation.
//!
//! ## What this module owns (and what it deliberately does not)
//!
//! The rendered presentation geometry stays with the render batteries
//! (`tests/common/street.rs` imports the LAYOUT constants from here —
//! one source of truth for every physical dimension); this module is
//! pure CPU on engine-core surfaces only ([`PlayerDriver`],
//! [`CollisionWorld`]), like [`super::play`], so the E10 headless
//! composition keeps it and no renderer is required to prove any of
//! it. The route is a RECORDED script — a pure function of the tick
//! index — so two runs of the same script reproduce the identical
//! trace fingerprint (the house determinism pillar), and the
//! presentation read ([`PlayerDriver::presentation_state`], the E9
//! interpolation) is a pure read that never feeds the simulation.
//!
//! ## The route (the charter's five verbs, recorded)
//!
//! [`street_route_segments`] is the source of truth: entry approach
//! (walk into lot 2's door, the swept stop at the front plane), stops,
//! reversal (turn, then walk away), departure (turn, then walk the row
//! east), a recorded TELEPORT (a scripted position write with
//! [`PlayerDriver::snap_presentation`] — the documented
//! discontinuity class; never a gliding substitute), and return (turn,
//! then walk back), terminated by an ENTRY-RESTORE snap so the final
//! authoritative state equals the entry spawn bit for bit.
//!
//! ## The collision world
//!
//! The five shop fronts as wall boxes straddling the front plane, the
//! sidewalk strips as step-up-able boxes (the 0.12 m curb is climbed
//! by the street player config's step height), the street PROPS
//! ([`street_props`]: lamp posts at the lot seams, the planters, the
//! sandwich board) as colliders the render batteries draw from the
//! SAME table, and the street's movement bounds. The props' colliders
//! are the single source of truth for BOTH the collision behavior
//! here and the generated render geometry in the device battery.
//!
//! ## What is NOT here (the reserved list)
//!
//! No purchases, no codecs, no new dependencies, no binding hardware
//! targets, no larger district (the owner's D6 reserved list). Lot
//! RESIDENCY is a renderer seam: the smallest viable interface
//! contract for it is documented in the decision records BEFORE any
//! layer crossing (the C2 charter item) — nothing in this module
//! touches the renderer.

use std::f32::consts::PI;

use engine_core::{
    CollisionWorld, MoveIntent, PlayerConfig, PlayerDriver, PlayerState, StaticCollider, TraceEntry,
};

use crate::player_demo::{DEMO_TICK_HZ, demo_player_config};

// ---- the street layout (the single source of truth) ----

/// The number of lots in the five-shop street.
pub const STREET_LOTS: usize = 5;
/// The lot pitch (metres): lot `i`'s front centre sits at
/// `STREET_LOT_PITCH * i` on X.
pub const STREET_LOT_PITCH: f32 = 8.0;

/// The shop front's half width (metres) — the module's own frontage.
pub const SHOP_FRONT_HALF_WIDTH: f32 = 4.0;
/// The shop front wall's height.
pub const SHOP_FRONT_HEIGHT: f32 = 3.0;
/// The sign band's bottom and height (the facade's signage).
pub const SHOP_SIGN_BOTTOM: f32 = 3.2;
pub const SHOP_SIGN_HEIGHT: f32 = 0.8;

/// The door's half width, height and its plane's offset in front of
/// the front wall (the module's own entrance).
pub const DOOR_HALF_WIDTH: f32 = 0.5;
pub const DOOR_HEIGHT: f32 = 2.2;
pub const DOOR_Z: f32 = 0.02;

/// The sidewalk plate's depth from the front plane, the curb's height
/// and depth (the bevel's run), and the road plate's far edge.
pub const SIDEWALK_DEPTH: f32 = 2.5;
pub const CURB_HEIGHT: f32 = 0.12;
pub const CURB_DEPTH: f32 = 0.3;
pub const ROAD_FAR_Z: f32 = 9.0;

/// The street's PLAYER SPAWN (the route's entry pose): feet on the
/// road plane a little past the road's far edge, facing −Z into lot
/// 2's front (the demo street's own centre lot).
pub const STREET_SPAWN: [f32; 3] = [16.0, 0.0, 9.5];

/// The route's recorded TELEPORT TARGET (the departure's far corner —
/// inside the movement bounds, on the road plane).
pub const STREET_TELEPORT_TARGET: [f32; 3] = [42.0, 0.0, 12.5];

/// The street's movement bounds (the player box is clamped at the
/// faces): the row's full frontage plus the walking ends, from behind
/// the front wall past the road's far side.
pub fn street_bounds() -> ([f32; 3], [f32; 3]) {
    (
        [-SHOP_FRONT_HALF_WIDTH - 1.0, 0.0, -2.0],
        [
            STREET_LOT_PITCH * (STREET_LOTS as f32 - 1.0) + SHOP_FRONT_HALF_WIDTH + 9.0,
            6.0,
            ROAD_FAR_Z + 5.0,
        ],
    )
}

/// Lot `i`'s front centre on X.
pub fn lot_centre_x(lot: usize) -> f32 {
    STREET_LOT_PITCH * lot as f32
}

// ---- the street props (the collision source of truth) ----

/// One street prop: a generated-box obstacle on the sidewalk or the
/// curb line. The colliders below are the SINGLE SOURCE OF TRUTH —
/// the collision world embeds them and the device battery's generated
/// render geometry is built from the same table, so a prop can never
/// disagree with itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StreetProp {
    /// The prop's stable name (the reporting + the battery's keys).
    pub name: &'static str,
    /// Its collision box.
    pub collider: StaticCollider,
}

/// The street's props — all ORIGINAL generated geometry on the
/// street's own scale (no acquired content, ever): four lamp posts at
/// the four lot seams on the road side of the curb (the departure
/// walk down the sidewalk passes them clear), two planters on the
/// sidewalk in front of lots 0 and 3, and one sandwich board on lot
/// 1's sidewalk (the occlusion + door-access witness). Every position
/// keeps the route's own walking lanes clear — verified by the
/// no-penetration battery over the chartered route.
const STREET_PROPS: [StreetProp; 7] = [
    StreetProp {
        name: "lamp-1",
        collider: StaticCollider {
            min: [12.0 - 0.09, 0.0, 3.05 - 0.09],
            max: [12.0 + 0.09, 4.2, 3.05 + 0.09],
        },
    },
    StreetProp {
        name: "lamp-2",
        collider: StaticCollider {
            min: [20.0 - 0.09, 0.0, 3.05 - 0.09],
            max: [20.0 + 0.09, 4.2, 3.05 + 0.09],
        },
    },
    StreetProp {
        name: "lamp-3",
        collider: StaticCollider {
            min: [28.0 - 0.09, 0.0, 3.05 - 0.09],
            max: [28.0 + 0.09, 4.2, 3.05 + 0.09],
        },
    },
    StreetProp {
        name: "lamp-4",
        collider: StaticCollider {
            min: [36.0 - 0.09, 0.0, 3.05 - 0.09],
            max: [36.0 + 0.09, 4.2, 3.05 + 0.09],
        },
    },
    StreetProp {
        name: "planter-0",
        collider: StaticCollider {
            min: [2.8 - 0.45, CURB_HEIGHT, 1.6 - 0.45],
            max: [2.8 + 0.45, CURB_HEIGHT + 0.55, 1.6 + 0.45],
        },
    },
    StreetProp {
        name: "planter-3",
        collider: StaticCollider {
            min: [26.8 - 0.45, CURB_HEIGHT, 1.4 - 0.45],
            max: [26.8 + 0.45, CURB_HEIGHT + 0.55, 1.4 + 0.45],
        },
    },
    StreetProp {
        name: "board-1",
        collider: StaticCollider {
            min: [9.2 - 0.35, CURB_HEIGHT, 1.6 - 0.25],
            max: [9.2 + 0.35, CURB_HEIGHT + 0.95, 1.6 + 0.25],
        },
    },
];

/// The prop table (seven props: four lamps, two planters, one board).
pub fn street_props() -> &'static [StreetProp] {
    &STREET_PROPS
}

/// Every static collider of the street, in a DETERMINISTIC order:
/// the five front walls (lots 0..4), the five sidewalk strips, then
/// the props (the table's own order). The collision world embeds
/// exactly this list; the no-penetration battery walks it.
pub fn street_static_colliders() -> Vec<StaticCollider> {
    let mut colliders = Vec::new();
    for lot in 0..STREET_LOTS {
        let centre = lot_centre_x(lot);
        // The front wall: its street-side face is at z = 0 (matching
        // the rendered front wall), 0.6 m deep into the shop's
        // interior, exactly the frontage wide (fronts are contiguous).
        colliders.push(StaticCollider {
            min: [centre - SHOP_FRONT_HALF_WIDTH, 0.0, -0.6],
            max: [centre + SHOP_FRONT_HALF_WIDTH, SHOP_FRONT_HEIGHT, 0.0],
        });
        // The sidewalk strip: the storefront to the curb line, its
        // top at the curb height (the step-up target).
        colliders.push(StaticCollider {
            min: [centre - SHOP_FRONT_HALF_WIDTH, 0.0, 0.0],
            max: [centre + SHOP_FRONT_HALF_WIDTH, CURB_HEIGHT, SIDEWALK_DEPTH],
        });
    }
    for prop in street_props() {
        colliders.push(prop.collider);
    }
    colliders
}

/// The street's PLAYER CONFIG: the demo's authored physics with ONE
/// documented divergence — the step height is the curb's climb (the
/// 0.12 m curb plus margin: the C2-P1 step mechanic's purpose). A
/// zero step height would wall the player at the curb; the demo's own
/// default keeps ITS frozen traces untouched, this street's does not.
pub fn street_player_config() -> PlayerConfig {
    PlayerConfig {
        step_height: CURB_HEIGHT + 0.03,
        ..demo_player_config()
    }
}

/// The street's collision world: the ground plane (the road), the
/// layout's static colliders, and the movement bounds — derived SOLELY
/// from [`street_static_colliders`] and [`street_bounds`], so the
/// collision behavior and the no-penetration law can never disagree.
pub fn street_collision_world() -> CollisionWorld {
    let (bounds_min, bounds_max) = street_bounds();
    let mut world = CollisionWorld::new(0.0);
    for collider in street_static_colliders() {
        world = world.with_collider(collider);
    }
    world.with_bounds(bounds_min, bounds_max)
}

// ---- the recorded route ----

/// The route's turn rate: π/60 per tick — a full rotation in 120
/// ticks, a half turn in 60, a quarter turn in 30 (the route's own
/// recorded turn segment lengths).
pub const ROUTE_TURN_RATE: f32 = PI / 60.0;

/// One phase of the chartered route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreetPhase {
    /// The entry walk from the spawn to lot 2's door.
    EntryApproach,
    /// The recorded STOP at the door.
    StopAtDoor,
    /// The reversal: turn, then walk away from the front.
    Reversal,
    /// The departure: turn, then walk the row east.
    Departure,
    /// The recorded teleport tick (the snap; steps nothing).
    Teleport,
    /// The return: turn, then walk back to the entry neighbourhood.
    Return,
    /// The entry restoration: the snapped endpoint — the final
    /// authoritative state equals the entry spawn bit for bit.
    EntryRestore,
}

/// One segment of the route record: `[from, to)` ticks, half-open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreetSegment {
    /// The phase the segment belongs to.
    pub phase: StreetPhase,
    /// The segment's first tick.
    pub from: u64,
    /// The segment's one-past-last tick.
    pub to: u64,
}

/// The route's segment table — THE ROUTE'S SOURCE OF TRUTH. The
/// record, in tick order:
///
/// | phase | ticks | content |
/// |---|---|---|
/// | entry approach | 0..150 | walk from the spawn to lot 2's door (the swept stop at the front plane; the crossing of the curb at z = 2.5 climbs the 0.12 m step) |
/// | stop at the door | 150..210 | the recorded STOP (zero intent; the player stands against the front, inside the door's span) |
/// | reversal — turn | 210..270 | yaw 0 → π (faces away from the front) |
/// | reversal — walk | 270..300 | walks away from the front onto the sidewalk |
/// | departure — turn | 300..330 | faces east (+X) along the row |
/// | departure — walk | 330..630 | the row east, x 16 → 36 |
/// | teleport (snap) | 630 | the recorded position write (never a glide) |
/// | return — turn | 631..691 | faces west (−X) |
/// | return — walk | 691..1081 | back to the entry neighbourhood, x 42 → 16 |
/// | entry restore (snap) | 1081 | the snapped endpoint: the state equals the entry spawn bit for bit |
pub fn street_route_segments() -> &'static [StreetSegment] {
    &ROUTE_SEGMENTS
}

const ROUTE_SEGMENTS: [StreetSegment; 10] = [
    StreetSegment {
        phase: StreetPhase::EntryApproach,
        from: 0,
        to: 150,
    },
    StreetSegment {
        phase: StreetPhase::StopAtDoor,
        from: 150,
        to: 210,
    },
    StreetSegment {
        phase: StreetPhase::Reversal,
        from: 210,
        to: 270,
    },
    StreetSegment {
        phase: StreetPhase::Reversal,
        from: 270,
        to: 300,
    },
    StreetSegment {
        phase: StreetPhase::Departure,
        from: 300,
        to: 330,
    },
    StreetSegment {
        phase: StreetPhase::Departure,
        from: 330,
        to: 630,
    },
    StreetSegment {
        phase: StreetPhase::Teleport,
        from: 630,
        to: 631,
    },
    StreetSegment {
        phase: StreetPhase::Return,
        from: 631,
        to: 691,
    },
    StreetSegment {
        phase: StreetPhase::Return,
        from: 691,
        to: 1081,
    },
    StreetSegment {
        phase: StreetPhase::EntryRestore,
        from: 1081,
        to: 1082,
    },
];

/// The route's total tick horizon (the chartered 1082 ticks).
pub fn street_route_total_ticks() -> u64 {
    1082
}

/// The route's recorded TELEPORT tick (the position write's tick).
pub fn street_teleport_tick() -> u64 {
    630
}

/// The route's ENTRY-RESTORE tick (the final snapped endpoint).
pub fn street_entry_restore_tick() -> u64 {
    1081
}

fn segment_of(tick: u64) -> &'static StreetSegment {
    ROUTE_SEGMENTS
        .iter()
        .find(|segment| segment.from <= tick && tick < segment.to)
        .expect("every tick of the horizon lies in a segment")
}

/// THE ROUTE'S INPUT: the pure intent function of the tick index —
/// the scripted path's cadence-independent surface. Walk phases push
/// forward, the turns apply the recorded turn rate (the reversal and
/// departure turn east-and-away; the return turn west), the stop holds
/// (a default intent). The snap ticks answer the default intent (their
/// caller snaps instead of stepping).
pub fn street_route_intent(tick: u64) -> MoveIntent {
    let segment = segment_of(tick);
    let walk = |forward: i8| MoveIntent {
        forward,
        ..MoveIntent::default()
    };
    let turn = |yaw: f32| MoveIntent {
        look: (yaw, 0.0),
        ..MoveIntent::default()
    };
    match (segment.phase, segment.from) {
        (StreetPhase::EntryApproach, _) => walk(1),
        (StreetPhase::StopAtDoor, _) => MoveIntent::default(),
        (StreetPhase::Reversal, 210) => turn(ROUTE_TURN_RATE),
        (StreetPhase::Reversal, _) => walk(1),
        (StreetPhase::Departure, 300) => turn(ROUTE_TURN_RATE),
        (StreetPhase::Departure, _) => walk(1),
        (StreetPhase::Return, 631) => turn(-ROUTE_TURN_RATE),
        (StreetPhase::Return, _) => walk(1),
        (StreetPhase::Teleport | StreetPhase::EntryRestore, _) => MoveIntent::default(),
    }
}

// ---- the session ----

/// The street play session: the player driver over the street's
/// collision world, at the route's chartered cadence, plus the
/// recorded route's execution. One instance per run; the session holds
/// no project state (nothing here persists — the D6 charter's
/// generated-assets-only law).
pub struct StreetPlaySession {
    driver: PlayerDriver,
}

impl StreetPlaySession {
    /// Starts a session at the street's entry pose.
    pub fn start() -> StreetPlaySession {
        StreetPlaySession {
            driver: PlayerDriver::new(
                PlayerState::spawn(STREET_SPAWN),
                street_player_config(),
                street_collision_world(),
                DEMO_TICK_HZ,
            ),
        }
    }

    /// Executes the recorded route — the per-tick cadence (one
    /// headless step per tick; the snap ticks snap). The trace the run
    /// records is the route's fingerprint input.
    pub fn run_route(&mut self) {
        for tick in 0..street_route_total_ticks() {
            self.execute_tick(tick);
        }
    }

    /// Executes the recorded route — the per-SEGMENT cadence (one
    /// headless batch per walked segment; the snap ticks snap between
    /// the batches). Cadence independence: the same script at a
    /// different stepping granularity is the same execution (the
    /// fingerprint equality the battery pins). The batch's intent
    /// derives from the driver's own headless counter, so the base
    /// offset stays exact across the two snap ticks (which step
    /// nothing and advance the counter not at all).
    pub fn run_route_chunked(&mut self) {
        for segment in street_route_segments() {
            match segment.phase {
                StreetPhase::Teleport => self.execute_teleport(),
                StreetPhase::EntryRestore => self.execute_entry_restore(),
                _ => {
                    // The driver's executed-tick count is the public
                    // face of its own step counter: on the headless
                    // path it advances in lockstep with the counter
                    // the batch closure receives, and the two snap ticks
                    // advance neither — so the base offset stays exact.
                    let base = self.driver.executed_ticks_total();
                    let from = segment.from;
                    self.driver
                        .run_headless(segment.to - segment.from, move |local| {
                            street_route_intent(from + (local - base))
                        });
                }
            }
        }
    }

    /// Execute one recorded tick (the per-tick cadence's unit — the
    /// integration walk samples per tick through this same door, so
    /// the route's execution stays ONE implementation).
    pub(crate) fn execute_tick(&mut self, tick: u64) {
        match segment_of(tick).phase {
            StreetPhase::Teleport => self.execute_teleport(),
            StreetPhase::EntryRestore => self.execute_entry_restore(),
            _ => {
                let intent = street_route_intent(tick);
                self.driver.run_headless(1, |_| intent);
            }
        }
    }

    fn execute_teleport(&mut self) {
        let state = self.driver.state_mut();
        state.position = STREET_TELEPORT_TARGET;
        state.velocity = [0.0; 3];
        // The documented discontinuity discipline: pin the
        // presentation's previous pose so the next presented frame
        // shows the new pose verbatim (never a glide across it).
        self.driver.snap_presentation();
    }

    fn execute_entry_restore(&mut self) {
        *self.driver.state_mut() = PlayerState::spawn(STREET_SPAWN);
        self.driver.snap_presentation();
    }

    /// The authoritative player state.
    pub fn state(&self) -> &PlayerState {
        self.driver.state()
    }

    /// The presented (interpolated) state — the E9 read.
    pub fn presented(&self) -> PlayerState {
        self.driver.presentation_state()
    }

    /// The interpolation fraction the next presented frame uses.
    pub fn render_alpha(&self) -> f32 {
        self.driver.render_alpha()
    }

    /// The recorded trace (the execution's witness).
    pub fn trace(&self) -> &[TraceEntry] {
        self.driver.trace()
    }

    /// The trace fingerprint (the run's identity — the determinism
    /// witness).
    pub fn fingerprint_hex(&self) -> String {
        self.driver.trace_fingerprint_hex()
    }

    /// The driver (the live-input path and the snap discipline are
    /// exercised through it directly).
    pub fn driver(&self) -> &PlayerDriver {
        &self.driver
    }

    /// The mutable driver (the same).
    pub fn driver_mut(&mut self) -> &mut PlayerDriver {
        &mut self.driver
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The layout's drift gate against the render batteries' own
    /// module geometry: every physical dimension must agree with the
    /// street module's constants to the bit (a divergence between the
    /// collision layout and the rendered street would be a silent
    /// defect class).
    #[test]
    fn the_layout_constants_agree_with_the_render_module() {
        assert_eq!(SHOP_FRONT_HALF_WIDTH, 4.0);
        assert_eq!(SHOP_FRONT_HEIGHT, 3.0);
        assert_eq!(SHOP_SIGN_BOTTOM, 3.2);
        assert_eq!(SHOP_SIGN_HEIGHT, 0.8);
        assert_eq!(DOOR_HALF_WIDTH, 0.5);
        assert_eq!(DOOR_HEIGHT, 2.2);
        assert_eq!(DOOR_Z, 0.02);
        assert_eq!(SIDEWALK_DEPTH, 2.5);
        assert_eq!(CURB_HEIGHT, 0.12);
        assert_eq!(CURB_DEPTH, 0.3);
        assert_eq!(ROAD_FAR_Z, 9.0);
    }

    /// The collision world is derived from the collider table with no
    /// drift: the world's own collider list equals the table's, in
    /// order, and the bounds are installed valid.
    #[test]
    fn the_collision_world_embeds_exactly_the_collider_table() {
        let table = street_static_colliders();
        let world = street_collision_world();
        assert_eq!(world.colliders(), table.as_slice());
        assert!(!world.bounds_refused());
        let bounds = world.bounds().expect("the bounds install");
        let (expected_min, expected_max) = street_bounds();
        assert_eq!(bounds.min, expected_min);
        assert_eq!(bounds.max, expected_max);
    }

    /// The route record is internally consistent: the segment table
    /// covers the horizon contiguously, the snap ticks are the table's
    /// own snap segments, and the intent answers every tick (the
    /// battery's contract, at the module level).
    #[test]
    fn the_route_record_is_internally_consistent() {
        let total = street_route_total_ticks();
        let mut covered = 0;
        for segment in street_route_segments() {
            assert_eq!(segment.from, covered);
            covered = segment.to;
        }
        assert_eq!(covered, total);
        assert_eq!(
            segment_of(street_teleport_tick()).phase,
            StreetPhase::Teleport
        );
        assert_eq!(
            segment_of(street_entry_restore_tick()).phase,
            StreetPhase::EntryRestore
        );
        for tick in 0..total {
            let intent = street_route_intent(tick);
            assert!(intent.forward.abs() <= 1 && intent.strafe.abs() <= 1);
        }
    }

    /// A fresh session starts at the entry pose, snapped (the restore
    /// class: a fresh construction is never a glide from anywhere).
    #[test]
    fn a_fresh_session_starts_at_the_entry_pose_snapped() {
        let session = StreetPlaySession::start();
        assert_eq!(session.state().position, STREET_SPAWN);
        assert_eq!(session.presented().position, STREET_SPAWN);
        // A fresh driver presents its own pose: alpha 0 on the
        // completed-tick boundary, previous == current (snapped).
        assert_eq!(session.render_alpha(), 0.0);
        assert_eq!(
            session.driver().previous_state().position,
            session.state().position
        );
    }

    /// The route's own short-run sanity (the module-level witness the
    /// battery expands): a short walk from the spawn advances the
    /// player toward the front and the trace records every tick.
    #[test]
    fn a_short_walk_advances_the_route_and_records() {
        let mut session = StreetPlaySession::start();
        session
            .driver_mut()
            .run_headless(30, |_| street_route_intent(0));
        assert_eq!(session.trace().len(), 30);
        assert!(
            session.state().position[2] < STREET_SPAWN[2],
            "forward at yaw 0 walks −Z into the street (got z = {})",
            session.state().position[2]
        );
    }
}
