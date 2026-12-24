//! Bounded ground-plane path queries against a collision snapshot.
//! Four equal-cost moves, north then west then east then south. No
//! diagonal corner cutting, step-up, jumping or prediction of moving
//! bodies. Callers must recheck a path after the world changes.

use crate::{CollisionWorld, PlayerConfig, player_box};

const UNSEEN: u16 = u16::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteError {
    InvalidGrid,
    InvalidAgent,
    OutsideGrid,
    StartBlocked,
    GoalBlocked,
    Disconnected,
}

/// A reusable lattice. Cell ids and predecessors are 16-bit, with
/// one reserved sentinel. A full queue and path fit at construction.
#[derive(Debug)]
pub struct GroundRoutes {
    origin: [f32; 2],
    spacing: f32,
    size: [u16; 2],
    parent: Vec<u16>,
    queue: Vec<u16>,
    path: Vec<[f32; 2]>,
}

impl GroundRoutes {
    /// Adjacent coordinates must be exactly one spacing apart.
    /// Refuse grids whose world coordinates alias or round unevenly.
    pub fn new(origin: [f32; 2], spacing: f32, size: [u16; 2]) -> Result<Self, RouteError> {
        let cells = usize::from(size[0]) * usize::from(size[1]);
        if cells == 0 || cells > usize::from(UNSEEN) || !spacing.is_finite() || spacing <= 0.0 {
            return Err(RouteError::InvalidGrid);
        }
        for (base, count) in origin.into_iter().zip(size) {
            let mut previous = base;
            if !base.is_finite() {
                return Err(RouteError::InvalidGrid);
            }
            for i in 1..count {
                let point = base + f32::from(i) * spacing;
                if point - previous != spacing {
                    return Err(RouteError::InvalidGrid);
                }
                previous = point;
            }
        }
        Ok(Self {
            origin,
            spacing,
            size,
            parent: vec![UNSEEN; cells],
            queue: Vec::with_capacity(cells),
            path: Vec::with_capacity(cells),
        })
    }

    fn id(&self, [x, z]: [u16; 2]) -> Result<u16, RouteError> {
        if x >= self.size[0] || z >= self.size[1] {
            return Err(RouteError::OutsideGrid);
        }
        Ok(z * self.size[0] + x)
    }

    fn point(&self, id: u16) -> [f32; 2] {
        let x = id % self.size[0];
        let z = id / self.size[0];
        [
            self.origin[0] + f32::from(x) * self.spacing,
            self.origin[1] + f32::from(z) * self.spacing,
        ]
    }

    /// Cells reached in the most recent search, including the start.
    pub fn visited(&self) -> usize {
        self.queue.len()
    }

    /// Shortest cardinal path in cells, returned as world XZ coordinates
    /// including both endpoints. Scratch is retained across queries.
    pub fn find(
        &mut self,
        world: &CollisionWorld,
        agent: &PlayerConfig,
        from: [u16; 2],
        to: [u16; 2],
    ) -> Result<&[[f32; 2]], RouteError> {
        for id in self.queue.drain(..) {
            self.parent[usize::from(id)] = UNSEEN;
        }
        self.path.clear();
        let start = self.id(from)?;
        let goal = self.id(to)?;
        let y = world.ground_y();
        if world.bounds_refused()
            || !y.is_finite()
            || !agent.radius.is_finite()
            || !agent.height.is_finite()
            || agent.radius <= 0.0
            || agent.height <= 0.0
        {
            return Err(RouteError::InvalidAgent);
        }
        let body = |[x, z]: [f32; 2]| player_box([x, y, z], agent);
        let free = |point| {
            let (min, max) = body(point);
            (0..3).all(|i| {
                min[i].is_finite()
                    && max[i].is_finite()
                    && min[i] < max[i]
                    && world
                        .bounds()
                        .is_none_or(|b| min[i] >= b.min[i] && max[i] <= b.max[i])
            }) && !world.box_overlaps(min, max)
        };
        if !free(self.point(start)) {
            return Err(RouteError::StartBlocked);
        }
        if !free(self.point(goal)) {
            return Err(RouteError::GoalBlocked);
        }

        self.parent[usize::from(start)] = start;
        self.queue.push(start);
        let mut cursor = 0;
        while let Some(&id) = self.queue.get(cursor) {
            if id == goal {
                let mut at = goal;
                loop {
                    self.path.push(self.point(at));
                    if at == start {
                        break;
                    }
                    at = self.parent[usize::from(at)];
                }
                self.path.reverse();
                return Ok(&self.path);
            }
            cursor += 1;
            let width = self.size[0];
            let x = id % width;
            let z = id / width;
            let (min, max) = body(self.point(id));
            for (cell, axis, distance) in [
                ([x, z.wrapping_sub(1)], 2, -self.spacing),
                ([x.wrapping_sub(1), z], 0, -self.spacing),
                ([x + 1, z], 0, self.spacing),
                ([x, z + 1], 2, self.spacing),
            ] {
                let Ok(next) = self.id(cell) else { continue };
                if self.parent[usize::from(next)] != UNSEEN || !free(self.point(next)) {
                    continue;
                }
                // Free endpoints alone can miss a thin intervening wall.
                if world.sweep_axis(min, max, axis, distance).1 {
                    continue;
                }
                self.parent[usize::from(next)] = id;
                self.queue.push(next);
            }
        }
        Err(RouteError::Disconnected)
    }
}
