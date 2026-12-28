//! Eye-level navigation in the fixed street. Sweep one axis at a time so a
//! blocked forward step can still slide along the car or past a post.
use super::*;
use engine_core::player::{CollisionWorld, StaticCollider};

pub(crate) fn world() -> CollisionWorld {
    let mut world = CollisionWorld::new(0.).with_collider(StaticCollider {
        min: plus(coupe::ORIGIN, [-2.37, 0., -1.1]),
        max: plus(coupe::ORIGIN, [2.37, 1.5, 1.1]),
    });
    for x in street::POSTS {
        world = world.with_box([x, 0., street::POST_Z], 0.266, 4.54);
    }
    for lot in 0..paint::SHOPS.len() {
        for x in street::bollards(lot) {
            world = world.with_box([x, 0., street::BOLLARD_Z], 0.128, 0.705);
        }
    }
    for (base, direction, size, _, canopy) in crowd::WALKERS {
        world = world.with_box(base, 0.8 * size, 1.8 * size);
        if canopy.is_some() {
            let center = plus(base, [crowd::HUB[0] * size * direction, 1.65 * size, 0.]);
            world = world.with_box(center, 2. * crowd::RIM * size, 0.5 * size);
        }
    }
    world
}

fn body(view: View) -> StaticCollider {
    StaticCollider::from_base([view.x, 0., view.z], 0.42, 1.81)
}

pub(crate) fn step(view: &mut View, dx: f32, dz: f32, world: Option<&CollisionWorld>) {
    let sweep = |view, axis, delta| {
        let b = body(view);
        world.map_or(delta, |w| w.sweep_axis(b.min, b.max, axis, delta).0)
    };
    view.x = (view.x + sweep(*view, 0, dx)).clamp(-3.8, 35.8);
    // Keep the whole footprint outside even the forward-most stall stools.
    let curb = if world.is_some() { 1.68 } else { 1.5 };
    view.z = (view.z + sweep(*view, 2, dz)).clamp(curb, 11.5);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn street_shortcuts_land_clear_of_solid_props() {
        let world = world();
        for view in [
            ARRIVAL,
            COMMUTE,
            counter::MISO,
            counter::HACHI,
            cinema::PREMIERE,
            cinema::MATINEE,
            record_booth::VINYL,
            record_booth::CRATES,
        ] {
            let b = body(view);
            assert!(
                !world.box_overlaps(b.min, b.max),
                "blocked at {}, {}",
                view.x,
                view.z
            );
        }
    }

    #[test]
    fn swept_steps_stop_at_props_and_slide_along_the_coupe() {
        let world = world();
        for (x, near, far) in [
            (4.35, 2.55, 2.59),
            (7.23, 3.01, 3.04),
            (10.5, 5.55, 5.58),
            (13.55, 2.19, 2.23),
            (3.52, 2.41, 2.44),
        ] {
            let mut v = View { x, ..ARRIVAL };
            step(&mut v, 0., -20., Some(&world));
            assert!((near..far).contains(&v.z), "at x={x} stopped at {}", v.z);
            let stop = v.z;
            step(&mut v, if x == 10.5 { 1. } else { 0. }, -1., Some(&world));
            assert!((stop - v.z).abs() < 0.00001);
            if x == 10.5 {
                assert_eq!(v.x, 11.5);
            }
        }
    }
}
