//! Posed pedestrians. The canopy has separate ribs, a dipped hem and
//! a hand grip, so the silhouette reads even in reflection.
use super::*;

pub(super) const HUB: P = [0.045, 2.081, 0.];
const RADIUS: f32 = 0.679;
pub(super) const RIM: f32 = RADIUS + 0.009;
type Pose = (P, f32, f32, Rgb, Option<Rgb>);
pub(super) const WALKERS: [Pose; 8] = [
    ([2.48, 0., 2.07], 1., 1., STEEL, Some(RED)),
    ([7.23, 0., 2.14], -1., 0.98, GUNMETAL, Some([248, 88, 38])),
    ([13.55, 0., 1.58], 1., 1.05, [137, 64, 53], None),
    (
        [15.7, 0., 2.03],
        -1.,
        0.97,
        [201, 126, 41],
        Some([26, 132, 160]),
    ),
    ([18.8, 0., 1.45], 1., 1., GUNMETAL, None),
    ([22.5, 0., 1.96], -1., 0.93, STEEL, Some([201, 60, 91])),
    ([23.5, 0., 1.42], -1., 1.04, [68, 64, 101], None),
    ([29.58, 0., 2.15], 1., 1., GUNMETAL, Some(WARM)),
];

pub(super) fn build(mesh: &mut Finish, shops: bool) {
    for (id, (pos, direction, size, shell, canopy)) in WALKERS.into_iter().enumerate() {
        let start = mesh.vertices.len();
        pedestrian(mesh, shell, canopy, shops.then_some(id));
        for v in &mut mesh.vertices[start..] {
            for axis in [0, 2] {
                v.pos[axis] *= direction;
                v.normal[axis] *= direction;
            }
            v.pos = plus(pos, scale(v.pos, size));
        }
    }
}
fn pedestrian(m: &mut Finish, coat: Rgb, canopy: Option<Rgb>, shopper: Option<usize>) {
    let skin = [144, 86, 66];
    for s in [-1., 1.] {
        let z = 0.099 * s;
        let knee = [0.05 + 0.108 * s, 0.515, z];
        let ankle = [-0.06 + 0.226 * s, 0.104, z];
        m.tube([0., 0.92, z], knee, [0.105, 0.074], GUNMETAL, 9);
        m.tube(knee, ankle, [0.083, 0.053], GUNMETAL, 9);
        let heel = plus(ankle, [-0.055, -0.04, 0.]);
        let toe = plus(heel, [0.208, -0.023, 0.]);
        m.tube(heel, toe, [0.067, 0.044], BLACK, 9);
        m.rod(
            plus(heel, [0., -0.043, 0.]),
            plus(toe, [0., -0.025, 0.]),
            0.017,
            STEEL,
        );
        let elbow = [-0.058, 0.996, s * 0.22];
        let hand = if canopy.is_some() && s == 1. {
            [0.204, 1.14, 0.166]
        } else {
            [-0.18 * s, 0.76, s * 0.224]
        };
        m.tube([0.025, 1.342, s * 0.174], elbow, [0.082, 0.069], coat, 10);
        m.tube(
            [0.025, 1.342, s * 0.174],
            [0.025, 1.405, s * 0.163],
            [0.082, 0.043],
            coat,
            10,
        );
        m.rod(
            plus(elbow, [0., -0.012, 0.]),
            plus(elbow, [0., 0.034, 0.]),
            0.08,
            coat,
        );
        m.tube(elbow, hand, [0.079, 0.051], coat, 10);
        if shopper.is_some() {
            rainwear::glove(m, elbow, hand, s, canopy.is_some() && s == 1.);
        } else {
            m.rod(hand, plus(hand, [0.024, -0.055, 0.]), 0.044, skin);
        }
        m.tube(
            toe,
            plus(toe, [0.044, -0.011, 0.]),
            [0.044, 0.023],
            BLACK,
            9,
        );
        m.rod(heel, ankle, 0.057, BLACK);
    }
    if let Some(id) = shopper {
        rainwear::outfit(m, id, coat);
    } else {
        coat_and_pack(m, coat, skin);
    }
    let Some(color) = canopy else { return };
    let pole = [0.204, 1.14, 0.166];
    let hub = HUB;
    if shopper.is_some() {
        m.rod(
            plus(pole, [0., -0.11, 0.]),
            plus(pole, [0., 0.053, 0.]),
            0.021,
            BLACK,
        );
    }
    m.rod(pole, hub, 0.011, STEEL);
    m.rod(hub, plus(hub, [0., 0.067, 0.]), 0.016, BLACK);
    for i in 0..24 {
        let point = |j, r: f32| {
            let (s, c) = circle(j, 24);
            plus(
                hub,
                [
                    c * r * RADIUS,
                    -0.305 * r * r - 0.074 * r * c - if j % 3 == 0 { 0.045 * r * r } else { 0. },
                    s * r * RADIUS,
                ],
            )
        };
        for band in 0..4 {
            let r = (band as f32 * 0.25).max(0.006);
            let q = (band + 1) as f32 * 0.25;
            let rim = point(i, q);
            let other = point(i + 1, q);
            let points = [point(i, r), rim, other, point(i + 1, r)];
            m.face(
                points,
                [0., 1., 0.],
                color,
                [1. - r * 0.45, 1. - q * 0.45, 1. - q * 0.45, 1. - r * 0.45],
            );
            // Separate inward winding for the lining. Both views keep
            // back-face culling and the same diagonal through each panel.
            let lining = |t: f32| 0.34 + 0.42 * t;
            m.face(
                points,
                [0., -1., 0.],
                color,
                [lining(r), lining(q), lining(q), lining(r)],
            );
            if i % 3 == 0 {
                m.rod(point(i, r), rim, 0.006, GUNMETAL);
                if band == 1 {
                    let runner = plus(hub, scale(diff(pole, hub), 0.25));
                    m.rod(runner, rim, 0.005, STEEL);
                }
            }
            if band == 3 {
                m.rod(rim, other, 0.009, color);
            }
        }
    }
}

fn coat_and_pack(m: &mut Finish, coat: Rgb, skin: Rgb) {
    // Hip hem, waist, shoulder yoke, high collar, chin and hood.
    for (y, x, rx, rz, h, dx, wx, wz, tint) in [
        (0.695, -0.043, 0.213, 0.24, 1.057, 0.015, 0.141, 0.159, coat),
        (1.057, 0.015, 0.141, 0.159, 1.328, 0.032, 0.148, 0.223, coat),
        (1.328, 0.032, 0.148, 0.223, 1.436, 0.04, 0.108, 0.135, coat),
        (1.417, 0.036, 0.139, 0.154, 1.52, 0.024, 0.142, 0.14, BLACK),
        (1.467, 0.079, 0.077, 0.079, 1.618, 0.077, 0.109, 0.096, skin),
        (1.50, 0.015, 0.089, 0.112, 1.664, 0.057, 0.134, 0.123, BLACK),
        (
            1.664, 0.057, 0.134, 0.123, 1.742, 0.049, 0.079, 0.074, BLACK,
        ),
        (1.742, 0.049, 0.079, 0.074, 1.763, 0.05, 0.006, 0.006, BLACK),
    ] {
        for i in 0..12 {
            let section = |j, x: f32, y, rx: f32, rz: f32| {
                let (s, c) = circle(j, 12);
                [x + rx * c, y, rz * s]
            };
            let (s, c) = circle(i, 12);
            m.face(
                [
                    section(i, x, y, rx, rz),
                    section(i + 1, x, y, rx, rz),
                    section(i + 1, dx, h, wx, wz),
                    section(i, dx, h, wx, wz),
                ],
                [c, 0., s],
                tint,
                [0.44, 0.44, 1., 1.],
            );
        }
    }
    m.rod([-0.12, 1.29, -0.15], [-0.12, 1.29, 0.15], 0.012, STEEL);
    // A small commuter pack, carry straps and reflective sleeve trim.
    for side in [-1., 1.] {
        m.rod(
            [-0.167, 1.25, 0.121 * side],
            [0.044, 1.4, 0.127 * side],
            0.021,
            BLACK,
        );
        m.rod(
            [-0.017, 1.178, 0.143 * side],
            [-0.023, 1.151, 0.23 * side],
            0.014,
            STEEL,
        );
    }
    m.tube(
        [-0.166, 0.974, 0.],
        [-0.142, 1.298, 0.],
        [0.142, 0.125],
        GUNMETAL,
        10,
    );
    m.tube(
        [-0.142, 1.298, 0.],
        [-0.125, 1.35, 0.],
        [0.125, 0.04],
        BLACK,
        10,
    );
    m.rod([-0.292, 1.15, -0.064], [-0.292, 1.15, 0.064], 0.012, WARM);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn posed_canopies_clear_every_post_and_lantern() {
        for ([x, _, z], dir, size, _, canopy) in WALKERS {
            if canopy.is_none() {
                continue;
            }
            let center = x + dir * size * HUB[0];
            for post in street::POSTS {
                let dx = post - center;
                let dz = street::POST_Z - z;
                let clearance = RIM * size + 0.076;
                assert!(
                    dx * dx + dz * dz > clearance * clearance,
                    "umbrella at {x} intersects post {post}"
                );
            }
            for lot in crate::market::FOOD_LOTS {
                for cx in street::lanterns(lot) {
                    let dx = cx - center;
                    let dz = street::LANTERN_Z - z;
                    let clearance = RIM * size + 0.196;
                    assert!(
                        dx * dx + dz * dz > clearance * clearance,
                        "umbrella at {x} touches lantern at {cx}"
                    );
                }
            }
        }
    }

    #[test]
    fn every_panel_has_a_darker_inward_face_with_the_same_seam() {
        let mut mesh = Finish::default();
        pedestrian(&mut mesh, STEEL, Some(RED), None);
        let red = mesh.colors.iter().position(|&c| c == RED).unwrap() as f32 + 0.5;
        let mut count = 0;
        for pair in mesh.vertices.as_chunks::<6>().0.windows(2) {
            let [a, b] = pair else { unreachable!() };
            if a[0].uv[1] != red
                || a[0].normal[1] <= 0.
                || a[0].pos != b[0].pos
                || a[2].pos != b[2].pos
            {
                continue;
            }
            assert_eq!(b[0].normal, scale(a[0].normal, -1.));
            for (i, j) in [0, 5, 2, 3, 4, 1].into_iter().enumerate() {
                assert_eq!(a[i].pos, b[j].pos);
            }
            assert!(b[0].uv[0] < a[0].uv[0]);
            count += 1;
        }
        assert_eq!(count, 24 * 4);
    }
}
