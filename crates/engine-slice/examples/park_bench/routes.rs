//! Shortest path distances on the active plaza. Closed crossings
//! are impassable in both directions. Equal-length paths compete on
//! current crowding, then cell number, at the moment of the decision.

pub const CELLS: usize = 64;
pub const RIDES: usize = 8;
pub const GATE: u8 = 0;
const DESTINATIONS: [u8; RIDES + 1] = [7, 27, 54, 56, 63, 12, 33, 22, GATE];

#[derive(Debug, PartialEq, Eq)]
pub struct Routes {
    distance: [[u8; CELLS]; RIDES + 1],
    closed: bool,
}

fn neighbors(pos: u8, closed: bool) -> impl Iterator<Item = u8> {
    [pos.wrapping_sub(8), pos + 8, pos.wrapping_sub(1), pos + 1]
        .into_iter()
        .filter(move |&n| {
            n < 64
                && (n % 8).abs_diff(pos % 8) <= 1
                && !(closed
                    && pos.min(n) % 8 == 3
                    && n.abs_diff(pos) == 1
                    && (1..7).contains(&(pos / 8)))
        })
}

impl Routes {
    pub fn build(closed: bool) -> Self {
        let distance = DESTINATIONS.map(|goal| {
            let mut dist = [u8::MAX; CELLS];
            let mut fringe = [goal; CELLS];
            let (mut head, mut tail) = (0, 1);
            dist[goal as usize] = 0;
            while head < tail {
                let pos = fringe[head];
                head += 1;
                for n in neighbors(pos, closed) {
                    if dist[n as usize] == u8::MAX {
                        dist[n as usize] = dist[pos as usize] + 1;
                        fringe[tail] = n;
                        tail += 1;
                    }
                }
            }
            dist
        });
        Self { distance, closed }
    }

    // Independent relaxation oracle for both topology states.
    pub fn check(&self) {
        for (i, goal) in DESTINATIONS.into_iter().enumerate() {
            let mut dist = [u8::MAX; CELLS];
            dist[goal as usize] = 0;
            loop {
                let old = dist;
                for p in 0..64 {
                    for n in neighbors(p, self.closed) {
                        dist[p as usize] = dist[p as usize].min(old[n as usize].saturating_add(1));
                    }
                }
                if old == dist {
                    break;
                }
            }
            assert!(!dist.contains(&u8::MAX));
            assert_eq!(self.distance[i], dist);
        }
    }

    pub fn step(&self, pos: u8, target: usize, crowd: &[u32; CELLS]) -> u8 {
        let d = &self.distance[target];
        if d[pos as usize] == 0 {
            return pos;
        }
        neighbors(pos, self.closed)
            .min_by_key(|&n| (d[n as usize], crowd[n as usize], n))
            .unwrap()
    }

    pub fn arrived(pos: u8, target: usize) -> bool {
        pos == DESTINATIONS[target]
    }
}
