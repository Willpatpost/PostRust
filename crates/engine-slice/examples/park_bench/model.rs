//! Boardwalk benchmark rules. All time, money and choices are integral.
use crate::routes::{CELLS, GATE, RIDES, Routes};
use engine_core::{Encoder, Event, ExecCtx, Fingerprinter, SaveWorld, World};
use std::collections::VecDeque;

pub const EVACUATE: u32 = 128;
pub const END: u32 = 224;
pub const CONTROL: u16 = 1;
pub const DECISION: u16 = 2;
const FLOAT: u32 = 100;
const PRICE: u8 = 3;
const WALLET: u8 = 30;
const CYCLE: u32 = 8;
const PATIENCE: u32 = 16;
const CREW: usize = 2;
// Targets include the exit. Wallets only decrease from WALLET.
const _: () = assert!(RIDES <= u8::MAX as usize);
mod checkpoint;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Walking,
    Waiting,
    Riding,
    Gone,
}

#[derive(Debug, PartialEq, Eq)]
struct Guest {
    pos: u8,
    target: u8,
    wallet: u8,
    joined: u32,
    mode: Mode,
}
#[derive(Debug, PartialEq, Eq)]
struct Ride {
    queue: VecDeque<usize>,
    riders: Vec<usize>,
    ready: u32,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub boarded: u32,
    pub completed: u32,
    pub abandoned: u32,
    pub exited: u32,
    pub wages: u32,
    pub cash: u32,
    pub max_wait: u32,
    pub route_reads: u32,
    pub edits: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Park {
    pub tick: u32,
    // The world is a sparse square of districts. Only district zero
    // has scheduled work. Closed districts keep their authored reserves.
    side: u32,
    dormant: Vec<(u32, u32)>,
    edit_every: u32,
    guests: Vec<Guest>,
    rides: [Ride; RIDES],
    crew: [u32; CREW],
    pub totals: Totals,
    // Derived from the current topology and walker positions.
    routes: Routes,
    crowd: [u32; CELLS],
}

// Scatter the dormant districts across the map in canonical order.
fn district_id(side: u32, count: u32, ordinal: u32) -> u32 {
    ((u64::from(side * side - 1) * u64::from(ordinal)) / u64::from(count)) as u32
}

fn seats(n: usize) -> usize {
    n.div_ceil(160)
}
fn choice(id: usize, tick: u32) -> usize {
    let key = (id as u64) ^ (u64::from(tick) << 32) ^ 0x2e71_9945;
    (key.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 61) as usize
}

impl Park {
    pub fn new(n: usize, side: u32, dormant: u32, edit_every: u32) -> Self {
        assert!(dormant < side * side);
        let guests = (0..n)
            .map(|id| Guest {
                pos: GATE,
                target: choice(id, 0) as u8,
                wallet: WALLET,
                joined: 0,
                mode: Mode::Walking,
            })
            .collect();
        let mut crowd = [0; CELLS];
        crowd[GATE as usize] = n as u32;
        Self {
            tick: 0,
            side,
            dormant: (1..=dormant)
                .map(|id| (district_id(side, dormant, id), 100 + id % 100))
                .collect(),
            edit_every,
            guests,
            rides: std::array::from_fn(|_| Ride {
                queue: VecDeque::with_capacity(n),
                riders: Vec::with_capacity(seats(n)),
                ready: 0,
            }),
            crew: [0; CREW],
            totals: Totals {
                cash: FLOAT,
                ..Totals::default()
            },
            routes: Routes::build(false),
            crowd,
        }
    }

    pub fn service(&mut self) {
        self.tick += 1;
        let now = self.tick;
        if now.is_multiple_of(self.edit_every) && now < EVACUATE {
            self.totals.edits += 1;
            self.routes = Routes::build(self.totals.edits % 2 == 1);
        }
        let capacity = seats(self.guests.len());
        for (i, ride) in self.rides.iter_mut().enumerate() {
            let cycle = now.is_multiple_of(CYCLE);
            if cycle {
                for id in ride.riders.drain(..) {
                    let guest = &mut self.guests[id];
                    guest.mode = Mode::Walking;
                    guest.target = ((i + 1 + choice(id, now) % 7) % RIDES) as u8;
                    self.crowd[guest.pos as usize] += 1;
                    self.totals.completed += 1;
                }
            }
            while let Some(&id) = ride.queue.front() {
                let guest = &mut self.guests[id];
                let wait = now - guest.joined;
                if wait < PATIENCE && now < EVACUATE {
                    break;
                }
                ride.queue.pop_front();
                guest.mode = Mode::Walking;
                guest.target = ((i + 1 + choice(id, now) % 7) % RIDES) as u8;
                self.crowd[guest.pos as usize] += 1;
                self.totals.max_wait = self.totals.max_wait.max(wait);
                self.totals.abandoned += 1;
            }
            if !cycle || now >= EVACUATE || ride.ready > now {
                continue;
            }
            // Staggered inspections compete for two technicians. A ride
            // remains shut through its scheduled maintenance interval.
            if (now / CYCLE + i as u32).is_multiple_of(5) {
                let worker = self.crew.iter_mut().min().unwrap();
                *worker = now.max(*worker) + 10;
                ride.ready = *worker;
                self.totals.wages += 1;
                self.totals.cash -= 1;
                continue;
            }
            for _ in 0..capacity {
                let Some(id) = ride.queue.pop_front() else {
                    break;
                };
                let guest = &mut self.guests[id];
                self.totals.max_wait = self.totals.max_wait.max(now - guest.joined);
                guest.wallet -= PRICE;
                self.totals.cash += u32::from(PRICE);
                self.totals.boarded += 1;
                guest.mode = Mode::Riding;
                ride.riders.push(id);
            }
        }
    }

    /// Relative offset of the guest record read by a scheduled decision.
    pub fn decision_address(&self, id: usize) -> Option<usize> {
        (self.guests[id].mode != Mode::Gone).then_some(id * std::mem::size_of::<Guest>())
    }

    pub fn decide(&mut self, id: usize) -> bool {
        let guest = &mut self.guests[id];
        if guest.mode != Mode::Walking {
            return guest.mode != Mode::Gone;
        }
        if self.tick >= EVACUATE || guest.wallet < PRICE {
            guest.target = RIDES as u8;
        }
        let target = usize::from(guest.target);
        self.crowd[guest.pos as usize] -= 1;
        guest.pos = self.routes.step(guest.pos, target, &self.crowd);
        self.totals.route_reads += 1;
        if !Routes::arrived(guest.pos, target) {
            self.crowd[guest.pos as usize] += 1;
        } else if target == RIDES {
            guest.mode = Mode::Gone;
            self.totals.exited += 1;
            return false;
        } else {
            self.rides[target].queue.push_back(id);
            guest.mode = Mode::Waiting;
            guest.joined = self.tick;
        }
        true
    }

    pub fn check(&self) {
        let mut seen = vec![false; self.guests.len()];
        let mut onboard = 0;
        for (i, ride) in self.rides.iter().enumerate() {
            assert!(ride.riders.len() <= seats(self.guests.len()));
            onboard += ride.riders.len();
            for (&id, mode) in ride
                .queue
                .iter()
                .map(|id| (id, Mode::Waiting))
                .chain(ride.riders.iter().map(|id| (id, Mode::Riding)))
            {
                assert!(!std::mem::replace(&mut seen[id], true));
                let g = &self.guests[id];
                assert_eq!(g.mode, mode);
                assert_eq!(usize::from(g.target), i);
                assert!(Routes::arrived(g.pos, i));
            }
        }
        let mut crowd = [0; CELLS];
        let mut cash = self.totals.cash + self.totals.wages;
        let mut gone = 0;
        for (id, g) in self.guests.iter().enumerate() {
            cash += u32::from(g.wallet);
            assert_eq!(seen[id], matches!(g.mode, Mode::Riding | Mode::Waiting));
            if g.mode == Mode::Walking {
                crowd[g.pos as usize] += 1;
            }
            if g.mode == Mode::Gone {
                gone += 1;
                assert_eq!(g.pos, GATE);
            }
        }
        assert_eq!(self.crowd, crowd);
        assert_eq!(self.totals.exited, gone);
        assert_eq!(cash, FLOAT + u32::from(WALLET) * self.guests.len() as u32);
        assert_eq!(self.totals.boarded, self.totals.completed + onboard as u32);
    }
}

impl World for Park {
    fn execute(&mut self, event: &Event, ctx: &mut ExecCtx) {
        let delay = match event.class.0 {
            CONTROL => {
                self.service();
                1
            }
            DECISION if self.decide(event.payload as usize) => 4,
            _ => return,
        };
        if self.tick < END {
            ctx.follow_up(delay, event.class, event.payload, Vec::new());
        }
    }
    fn fingerprint(&self, fp: &mut Fingerprinter) {
        let mut enc = Encoder::new();
        self.save(&mut enc);
        fp.write_str(Self::SAVE_DOMAIN);
        fp.write_bytes(&enc.into_bytes());
    }
}
