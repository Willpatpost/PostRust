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

fn world_agent_valid(world: &CollisionWorld, agent: &PlayerConfig) -> bool {
    let y = world.ground_y();
    !world.bounds_refused()
        && y.is_finite()
        && agent.radius.is_finite()
        && agent.height.is_finite()
        && agent.radius > 0.0
        && agent.height > 0.0
}

fn free_at(world: &CollisionWorld, agent: &PlayerConfig, y: f32, [x, z]: [f32; 2]) -> bool {
    let (min, max) = player_box([x, y, z], agent);
    (0..3).all(|i| {
        min[i].is_finite()
            && max[i].is_finite()
            && min[i] < max[i]
            && world
                .bounds()
                .is_none_or(|b| min[i] >= b.min[i] && max[i] <= b.max[i])
    }) && !world.box_overlaps(min, max)
}

/// Whether one cardinal ground step is clear for the agent's full volume.
///
/// Both endpoints and the swept edge are checked against the same collision
/// snapshot used by [`GroundRoutes::find`]. `from` and `to` are world XZ
/// coordinates and need not be lattice points. Diagonal, non-finite, invalid
/// agent/world, blocked, and out-of-bounds steps all return `false`.
pub fn step_is_clear(
    world: &CollisionWorld,
    agent: &PlayerConfig,
    from: [f32; 2],
    to: [f32; 2],
) -> bool {
    if !world_agent_valid(world, agent)
        || !from.into_iter().chain(to).all(|value| value.is_finite())
    {
        return false;
    }
    let dx = to[0] - from[0];
    let dz = to[1] - from[1];
    if !dx.is_finite() || !dz.is_finite() || (dx != 0.0 && dz != 0.0) {
        return false;
    }

    let y = world.ground_y();
    if !free_at(world, agent, y, from) || !free_at(world, agent, y, to) {
        return false;
    }
    if dx == 0.0 && dz == 0.0 {
        return true;
    }

    let (axis, distance) = if dx != 0.0 { (0, dx) } else { (2, dz) };
    let (min, max) = player_box([from[0], y, from[1]], agent);
    !world.sweep_axis(min, max, axis, distance).1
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
        if !world_agent_valid(world, agent) {
            return Err(RouteError::InvalidAgent);
        }
        let body = |[x, z]: [f32; 2]| player_box([x, y, z], agent);
        let free = |point| free_at(world, agent, y, point);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RotatedCollider, StaticCollider};

    const SIZE: [u16; 2] = [3, 3];

    fn point([x, z]: [u16; 2]) -> [f32; 2] {
        [f32::from(x), f32::from(z)]
    }

    fn blocked([x, z]: [u16; 2]) -> StaticCollider {
        let [x, z] = point([x, z]);
        StaticCollider {
            min: [x - 0.1, 0.0, z - 0.1],
            max: [x + 0.1, 1.0, z + 0.1],
        }
    }

    fn cell_free(world: &CollisionWorld, agent: &PlayerConfig, cell: [u16; 2]) -> bool {
        let [x, z] = point(cell);
        let (min, max) = player_box([x, 0.0, z], agent);
        !world.box_overlaps(min, max)
    }

    fn edge_free(
        world: &CollisionWorld,
        agent: &PlayerConfig,
        from: [u16; 2],
        to: [u16; 2],
    ) -> bool {
        let from = point(from);
        let to = point(to);
        let (min, max) = player_box([from[0], 0.0, from[1]], agent);
        let dx = to[0] - from[0];
        let dz = to[1] - from[1];
        let (axis, distance) = if dx != 0.0 { (0, dx) } else { (2, dz) };
        !world.sweep_axis(min, max, axis, distance).1
    }

    #[allow(clippy::too_many_arguments)]
    fn enumerate_paths(
        world: &CollisionWorld,
        agent: &PlayerConfig,
        cell: [u16; 2],
        goal: [u16; 2],
        visited: &mut [bool; 9],
        path: &mut Vec<[u16; 2]>,
        paths: &mut Vec<Vec<[u16; 2]>>,
    ) {
        if cell == goal {
            paths.push(path.clone());
            return;
        }
        let [x, z] = cell;
        for next in [
            [x, z.wrapping_sub(1)],
            [x.wrapping_sub(1), z],
            [x + 1, z],
            [x, z + 1],
        ] {
            if next[0] >= SIZE[0] || next[1] >= SIZE[1] {
                continue;
            }
            let index = usize::from(next[1] * SIZE[0] + next[0]);
            if visited[index]
                || !cell_free(world, agent, next)
                || !edge_free(world, agent, cell, next)
            {
                continue;
            }
            visited[index] = true;
            path.push(next);
            enumerate_paths(world, agent, next, goal, visited, path, paths);
            path.pop();
            visited[index] = false;
        }
    }

    fn all_paths(
        world: &CollisionWorld,
        agent: &PlayerConfig,
        start: [u16; 2],
        goal: [u16; 2],
    ) -> Vec<Vec<[u16; 2]>> {
        let mut visited = [false; 9];
        visited[usize::from(start[1] * SIZE[0] + start[0])] = true;
        let mut path = vec![start];
        let mut paths = Vec::new();
        enumerate_paths(
            world,
            agent,
            start,
            goal,
            &mut visited,
            &mut path,
            &mut paths,
        );
        paths
    }

    fn cells(path: &[[f32; 2]]) -> Vec<[u16; 2]> {
        path.iter()
            .map(|point| [point[0] as u16, point[1] as u16])
            .collect()
    }

    #[test]
    fn small_grid_routes_match_exhaustive_shortest_paths() {
        let agent = PlayerConfig::default();
        let open = CollisionWorld::new(0.0);
        let center = open.clone().with_collider(blocked([1, 1]));
        let partial = open
            .clone()
            .with_collider(blocked([0, 1]))
            .with_collider(blocked([1, 1]));
        let wall = (0..3).fold(open.clone(), |world, x| {
            world.with_collider(blocked([x, 1]))
        });
        let fixtures = [
            (open.clone(), [0, 0], [2, 2]),
            (open.clone(), [1, 1], [0, 0]),
            (open.clone(), [1, 1], [1, 1]),
            (center.clone(), [0, 0], [2, 2]),
            (center.clone(), [1, 2], [1, 0]),
            (partial, [0, 0], [2, 2]),
            (wall, [0, 0], [0, 2]),
        ];

        for (world, start, goal) in fixtures {
            let paths = all_paths(&world, &agent, start, goal);
            let mut routes = GroundRoutes::new([0.0; 2], 1.0, SIZE).unwrap();
            let result = routes.find(&world, &agent, start, goal).map(<[_]>::to_vec);
            let Some(shortest) = paths.iter().map(Vec::len).min() else {
                assert_eq!(result, Err(RouteError::Disconnected));
                continue;
            };
            let path = result.unwrap();
            assert_eq!(
                path.len(),
                shortest,
                "shortest length for {start:?} -> {goal:?}"
            );
            assert!(
                paths.contains(&cells(&path)),
                "returned path must be one of the exhaustive shortest paths"
            );
            let visited = routes.visited();
            let again = routes.find(&world, &agent, start, goal).unwrap();
            assert_eq!(again, path.as_slice(), "reused scratch is deterministic");
            assert_eq!(
                routes.visited(),
                visited,
                "reused scratch visits the same cells"
            );
        }
    }

    fn assert_route(
        world: &CollisionWorld,
        agent: &PlayerConfig,
        start: [u16; 2],
        goal: [u16; 2],
        expected: &[[u16; 2]],
    ) {
        let mut routes = GroundRoutes::new([0.0; 2], 1.0, SIZE).unwrap();
        let path = routes.find(world, agent, start, goal).unwrap();
        assert_eq!(cells(path), expected);
        let visited = routes.visited();
        let again = routes.find(world, agent, start, goal).unwrap();
        assert_eq!(cells(again), expected);
        assert_eq!(routes.visited(), visited);
    }

    #[test]
    fn fixed_ties_and_query_errors_are_deterministic() {
        let agent = PlayerConfig::default();
        let open = CollisionWorld::new(0.0);
        assert_route(&open, &agent, [1, 1], [0, 0], &[[1, 1], [1, 0], [0, 0]]);
        assert_route(&open, &agent, [1, 1], [2, 2], &[[1, 1], [2, 1], [2, 2]]);

        let center = open.clone().with_collider(blocked([1, 1]));
        assert_route(
            &center,
            &agent,
            [1, 2],
            [1, 0],
            &[[1, 2], [0, 2], [0, 1], [0, 0], [1, 0]],
        );
        assert_route(
            &center,
            &agent,
            [0, 1],
            [2, 1],
            &[[0, 1], [0, 0], [1, 0], [2, 0], [2, 1]],
        );

        let mut routes = GroundRoutes::new([0.0; 2], 1.0, SIZE).unwrap();
        assert_eq!(
            routes.find(&center, &agent, [1, 1], [0, 0]),
            Err(RouteError::StartBlocked)
        );
        assert_eq!(
            routes.find(&center, &agent, [0, 0], [1, 1]),
            Err(RouteError::GoalBlocked)
        );
        assert_eq!(
            routes.find(&open, &agent, [1, 1], [1, 1]).unwrap(),
            &[[1.0, 1.0]]
        );
        assert_eq!(routes.visited(), 1);
    }

    #[test]
    fn step_clearance_checks_cardinal_volume_sweep_and_overhead() {
        let agent = PlayerConfig::default();
        let open = CollisionWorld::new(0.0);
        assert!(step_is_clear(&open, &agent, [0.0, 0.0], [1.0, 0.0]));
        assert!(step_is_clear(&open, &agent, [0.0, 0.0], [0.0, 0.0]));
        assert!(!step_is_clear(&open, &agent, [0.0, 0.0], [1.0, 1.0]));
        assert!(!step_is_clear(&open, &agent, [0.0, 0.0], [f32::NAN, 0.0]));

        let rotated = open.clone().with_rotated_collider(RotatedCollider::new(
            [0.5, 1.0, 0.0],
            [0.01, 1.0, 1.0],
            0.3,
        ));
        assert!(!step_is_clear(&rotated, &agent, [0.0, 0.0], [1.0, 0.0]));

        for (min_y, max_y, expected) in [(1.8, 2.0, true), (1.5, 1.6, false)] {
            let world = open.clone().with_collider(StaticCollider {
                min: [0.4, min_y, -0.5],
                max: [0.6, max_y, 0.5],
            });
            assert_eq!(
                step_is_clear(&world, &agent, [0.0, 0.0], [1.0, 0.0]),
                expected,
                "overhead y={min_y}..{max_y}"
            );
        }

        let bounded = open.with_bounds([-1.0, 0.0, -1.0], [0.5, 3.0, 1.0]);
        assert!(!step_is_clear(&bounded, &agent, [0.0, 0.0], [1.0, 0.0]));
        let mut invalid = agent;
        invalid.radius = 0.0;
        assert!(!step_is_clear(&bounded, &invalid, [0.0, 0.0], [0.0, 0.0]));
    }
}
