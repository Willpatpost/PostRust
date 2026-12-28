//! Static, artist-tuned footprints in road space. Accumulate in a squared
//! intensity domain so overlapping pools mix without clipping to white.
//! Two scanlines serve both full resolution and the compact 2x2 filter.
use super::*;
use crate::market::{FOOD_LOTS, bays};

pub(super) struct Pool {
    x: f32,
    z: f32,
    rx: f32,
    rz: f32,
    energy: P,
}

pub(super) fn fixtures(seats: Option<&[P; 6]>, booths: Option<&[[f32; 5]; 9]>) -> Vec<Pool> {
    let mut lights = Vec::new();
    let mut add = |x, z, rx, rz, rgb: Rgb, gain: f32| {
        lights.push(Pool {
            x,
            z,
            rx,
            rz,
            energy: rgb.map(|c| {
                let a = f32::from(c) * gain;
                a * a
            }),
        });
    };
    for x in POSTS {
        add(x, LENS_Z, 4.1, 4.65, LENS, 0.46);
        add(x, LENS_Z, 1.85, 2.3, LENS, 0.34);
    }
    for (lot, (_, _, accent)) in paint::SHOPS.into_iter().enumerate() {
        let x = 8. * lot as f32;
        // Fascia, projecting blade and two vertical edge strips.
        add(x, 1.26, 5.1, 3.35, accent, 0.29);
        add(x + 3.56, 1.22, 1.76, 2.38, accent, 0.28);
        for dx in [-3.83, 3.83] {
            add(x + dx, 0.67, 0.66, 1.66, accent, 0.34);
        }
        for (bx, door) in bays(lot) {
            if !door
                && ((seats.is_some() && FOOD_LOTS.contains(&lot)) || (booths.is_some() && lot == 0))
            {
                continue;
            }
            add(bx, 0., 1.52, 2.35, WARM, 0.23);
            if lot == 3 && !door {
                add(bx, 0.32, 1.16, 2.42, accent, 0.41);
            }
            if FOOD_LOTS.contains(&lot) && !door {
                add(bx, 0.53, 1.35, 1.9, WARM, 0.3);
            }
        }
        for cx in lanterns(lot) {
            add(cx, LANTERN_Z, 1.39, 1.97, PAPER, 0.38);
        }
    }
    for &[x, _, z] in seats.into_iter().flatten() {
        add(x, z + 0.75, 1.45, 1.69, WARM, 0.27);
    }
    if let Some(stamps) = booths {
        for booth in stamps.as_chunks::<3>().0 {
            let [x, z, rx, rz, _] = booth[0];
            add(x, z, rx, rz, paint::SHOPS[0].2, 0.36);
        }
    }
    let [x, _, z] = coupe::ORIGIN;
    for side in [-1., 1.] {
        let lane = z + side * 0.56;
        add(x - 2.55, lane, 1.71, 0.93, RED, 0.59);
        add(x + 3.78, lane, 3.07, 1.04, ICE, 0.56);
    }
    lights
}

pub(super) fn row(lights: &[Pool], j: u32, strip: &mut [P]) {
    strip.fill([0.; 3]);
    let z = j as f32 * 12. / HEIGHT as f32;
    for pool in lights {
        let v = (z - pool.z) / pool.rz;
        if v.abs() >= 1. {
            continue;
        }
        let start = column(pool.x - pool.rx);
        let end = column(pool.x + pool.rx).min(WIDTH - 1);
        for i in start..=end {
            let u = (world_x(i) - pool.x) / pool.rx;
            let t = (1. - u * u - v * v).max(0.);
            let weight = t * t * t;
            for (dst, src) in strip[i as usize].iter_mut().zip(pool.energy) {
                *dst += weight * src;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_lamp_reaches_the_road_and_fades_outside_its_footprint() {
        let seats = counter::locations();
        let booths = record_booth::contact_stamps();
        let lights = fixtures(Some(&seats), Some(&booths));
        let mut strip = vec![[0.; 3]; WIDTH as usize];
        let mut sample = |x, z: f32| {
            row(&lights, (z * HEIGHT as f32 / 12.) as u32, &mut strip);
            strip[column(x) as usize]
        };
        for x in POSTS {
            let center = sample(x, LENS_Z);
            assert!(center[2] > 130. * 130. && center[2] > center[0]);
            assert!(center[2] > sample(x, LENS_Z + 2.)[2]);
            assert_eq!(sample(x, 9.), [0.; 3]);
        }
        for lot in FOOD_LOTS {
            for x in lanterns(lot) {
                let light = sample(x, LANTERN_Z);
                assert!(light[0] > 90. * 90. && light[0] > light[2]);
            }
        }
        for lot in 0..paint::SHOPS.len() {
            assert!(
                sample(8. * lot as f32, 1.26)
                    .into_iter()
                    .any(|v| v > 45. * 45.)
            );
        }
        let [x, _, z] = coupe::ORIGIN;
        for dz in [-0.56, 0.56] {
            assert!(sample(x - 2.55, z + dz)[0] > 140. * 140.);
            assert!(sample(x + 3.78, z + dz)[2] > 130. * 130.);
        }
    }
}
