//! Close-range rainwear for the stall walk. All dimensions are metres
//! in the pedestrian's local frame, facing +X. Share the existing clothing draw.
use super::*;

const TRIM: Rgb = [204, 189, 154];
const NAVY: Rgb = [19, 31, 53];
const RUBBER: Rgb = [23, 19, 31];

/// A garment or head profile runs from the lower seam to the crown.
/// Stations give height, forward offset and the two horizontal radii.
/// The fabric value changes continuously around the body and up the seam.
fn loft(m: &mut Finish, color: Rgb, stations: &[[f32; 5]]) {
    for pair in stations.windows(2) {
        let at = |[y, x, rx, rz, value]: [f32; 5], j| {
            let (s, c) = circle(j, 12);
            ([x + c * rx, y, s * rz], value * (0.86 + 0.14 * c))
        };
        for j in 0..12 {
            let (a, lo) = at(pair[0], j);
            let (b, low) = at(pair[0], j + 1);
            let (c, high) = at(pair[1], j + 1);
            let (d, hi) = at(pair[1], j);
            let (sin, cos) = circle(j, 12);
            m.face([a, b, c, d], [cos, 0., sin], color, [lo, low, high, hi]);
        }
    }
}

pub(super) fn glove(m: &mut Finish, elbow: P, hand: P, side: f32, gripping: bool) {
    let along = unit(diff(hand, elbow));
    let at = |d| plus(hand, scale(along, d));
    m.tube(at(-0.045), at(0.002), [0.064, 0.057], RUBBER, 10);
    let palm = if gripping { hand } else { at(0.056) };
    let tip = plus(palm, [0.016, -0.054, 0.]);
    m.tube(at(-0.017), palm, [0.047, 0.053], NAVY, 9);
    m.tube(palm, tip, [0.053, 0.034], NAVY, 9);
    m.tube(
        tip,
        plus(tip, [0.006, -0.013, 0.]),
        [0.034, 0.002],
        RUBBER,
        9,
    );
    let thumb = plus(palm, [0.037, -0.002, side * 0.031]);
    m.rod(plus(hand, [0., 0., side * 0.024]), thumb, 0.021, NAVY);
    m.rod(thumb, plus(thumb, [0., -0.032, 0.]), 0.019, RUBBER);
}

pub(super) fn outfit(m: &mut Finish, id: usize, coat: Rgb) {
    let accent = [ICE, WARM, [80, 227, 210], [228, 104, 40]][id % 4];
    let skin = [[164, 98, 62], [217, 147, 105], [162, 98, 77], [108, 69, 51]][id % 4];
    let hair = [BLACK, [54, 27, 30], [46, 34, 51], NAVY][id % 4];
    let hem = if id.is_multiple_of(2) { 0.859 } else { 0.697 };
    loft(
        m,
        coat,
        &[
            [hem, -0.049, 0.212, 0.238, 0.65],
            [hem + 0.045, -0.047, 0.209, 0.233, 0.87],
            [0.947, -0.012, 0.164, 0.194, 0.46],
            [1.026, 0.011, 0.163, 0.178, 0.73],
            [1.053, 0.017, 0.143, 0.169, 0.42],
            [1.249, 0.032, 0.155, 0.206, 0.91],
            [1.342, 0.037, 0.143, 0.223, 0.78],
            [1.404, 0.034, 0.119, 0.183, 1.],
            [1.44, 0.039, 0.097, 0.109, 0.42],
        ],
    );
    loft(
        m,
        RUBBER,
        &[
            [1.037, 0.014, 0.164, 0.186, 0.59],
            [1.087, 0.019, 0.155, 0.181, 1.],
        ],
    );
    for (a, b) in [(0.99, 1.083), (1.086, 1.26), (1.26, 1.362)] {
        let point = |y| [if y < 1.2 { 0.182 } else { 0.192 }, y, 0.];
        m.rod(point(a), point(b), 0.009, BLACK);
    }
    // A raised collar and an asymmetric shoulder closure.
    loft(
        m,
        NAVY,
        &[
            [1.353, 0.026, 0.171, 0.216, 0.54],
            [1.424, 0.036, 0.135, 0.159, 0.99],
            [1.477, 0.019, 0.131, 0.132, 0.72],
            [1.489, 0.028, 0.103, 0.102, 0.93],
        ],
    );
    m.rod([0.198, 1.354, 0.], [0.147, 1.423, 0.086], 0.012, accent);
    for s in [-1., 1.] {
        m.tube(
            [0.024, 1.382, s * 0.174],
            [0.026, 1.419, s * 0.164],
            [0.065, 0.009],
            coat,
            10,
        );
        // Double sleeve tape and a pocket sloping into the waist.
        let shoulder = [0.025, 1.342, s * 0.174];
        let elbow = [-0.058, 0.996, s * 0.22];
        let line = |t| plus(shoulder, scale(diff(elbow, shoulder), t));
        for t in [0.25, 0.35] {
            m.tube(line(t), line(t + 0.053), [0.084, 0.083], accent, 10);
        }
        m.rod(
            [0.127, 1.02, s * 0.133],
            [0.09, 0.927, s * 0.179],
            0.011,
            RUBBER,
        );
    }

    // Under the helmet, taper the jaw into a visible ear and cheek plane.
    loft(
        m,
        skin,
        &[
            [1.417, 0.05, 0.066, 0.064, 0.56],
            [1.475, 0.083, 0.065, 0.061, 0.71],
            [1.493, 0.096, 0.078, 0.071, 0.9],
            [1.561, 0.078, 0.108, 0.098, 1.],
            [1.653, 0.065, 0.109, 0.099, 0.84],
            [1.708, 0.047, 0.07, 0.068, 0.5],
        ],
    );
    let hood = id % 3 == 1;
    loft(
        m,
        if hood { coat } else { hair },
        &[
            [1.446, -0.017, 0.059, 0.098, 0.65],
            [1.545, -0.001, 0.083, 0.118, 0.92],
            [1.637, 0.035, 0.14, 0.123, 0.75],
            [1.69, 0.047, 0.127, 0.113, 1.],
            [1.735, 0.047, 0.091, 0.076, 0.9],
            [1.754, 0.044, 0.045, 0.046, 0.73],
            [1.756, 0.044, 0.003, 0.003, 0.8],
        ],
    );
    // The visor wraps the brow. Give the glass a dark lower rim, with a
    // narrow reflected light along the top. A respirator covers the jaw.
    loft(
        m,
        RUBBER,
        &[
            [1.466, 0.116, 0.047, 0.061, 0.37],
            [1.487, 0.119, 0.071, 0.079, 0.8],
            [1.551, 0.118, 0.084, 0.088, 0.99],
            [1.575, 0.12, 0.074, 0.076, 0.47],
        ],
    );
    for side in [-1., 1.] {
        m.tube(
            [0.036, 1.572, side * 0.079],
            [0.036, 1.572, side * 0.125],
            [0.055, 0.046],
            BLACK,
            12,
        );
        m.tube(
            [0.036, 1.572, side * 0.125],
            [0.036, 1.572, side * 0.133],
            [0.043, 0.03],
            accent,
            12,
        );
        m.rod(
            [0.041, 1.591, side * 0.116],
            [0.136, 1.603, side * 0.088],
            0.014,
            NAVY,
        );
        m.rod(
            [0.118, 1.509, side * 0.079],
            [0.177, 1.526, side * 0.063],
            0.007,
            STEEL,
        );
        let mut previous = [0.204, 0., 0.];
        for next in [
            [0.191, 0., side * 0.059],
            [0.146, 0., side * 0.095],
            [0.068, 0., side * 0.111],
        ] {
            for (bottom, top, color) in [(1.571, 1.625, NAVY), (1.625, 1.633, accent)] {
                let point = |p: P, y: f32| [p[0] - (y - 1.571) * 0.15, y, p[2]];
                m.face(
                    [
                        point(previous, bottom),
                        point(next, bottom),
                        point(next, top),
                        point(previous, top),
                    ],
                    [1., 0., side],
                    color,
                    [0.2, 0.32, 1., 1.],
                );
            }
            previous = next;
        }
    }
    if !hood {
        // Weatherstrip above the visor and a short projecting peak.
        loft(
            m,
            coat,
            &[
                [1.635, 0.057, 0.137, 0.127, 0.59],
                [1.665, 0.054, 0.137, 0.126, 0.94],
            ],
        );
        m.panel(
            [
                [0.101, 1.661, -0.119],
                [0.236, 1.643, -0.08],
                [0.236, 1.643, 0.08],
                [0.101, 1.661, 0.119],
            ],
            [0., 1., 0.],
            RUBBER,
        );
    }
    pack(m, accent, hood);
}

fn pack(m: &mut Finish, accent: Rgb, hood: bool) {
    for s in [-1., 1.] {
        m.rod(
            [-0.174, 1.295, s * 0.098],
            [0.045, 1.412, s * 0.136],
            0.027,
            RUBBER,
        );
        m.rod(
            [0.045, 1.412, s * 0.136],
            [0.139, 1.27, s * 0.149],
            0.026,
            RUBBER,
        );
        m.rod(
            [0.139, 1.27, s * 0.149],
            [0.002, 1.085, s * 0.179],
            0.025,
            RUBBER,
        );
    }
    let fabric = if hood { [67, 74, 104] } else { NAVY };
    loft(
        m,
        fabric,
        &[
            [0.98, -0.164, 0.049, 0.111, 0.35],
            [1.02, -0.173, 0.105, 0.146, 0.81],
            [1.25, -0.157, 0.108, 0.159, 0.71],
            [1.312, -0.153, 0.099, 0.14, 0.99],
            [1.348, -0.146, 0.057, 0.109, 0.59],
            [1.35, -0.146, 0.004, 0.005, 0.62],
        ],
    );
    for s in [-1., 1.] {
        m.rod(
            [-0.251, 1.025, s * 0.105],
            [-0.232, 1.31, s * 0.104],
            0.013,
            RUBBER,
        );
        m.rod(
            [-0.248, 1.17, s * 0.104],
            [-0.241, 1.26, s * 0.104],
            0.014,
            accent,
        );
        m.rod(
            [-0.259, 1.23, s * 0.072],
            [-0.237, 1.23, s * 0.109],
            0.008,
            TRIM,
        );
        m.rod(
            [-0.273, 1.134, 0.],
            [-0.251, 1.204, s * 0.105],
            0.012,
            accent,
        );
    }
    m.rod([-0.283, 1.098, -0.053], [-0.283, 1.098, 0.053], 0.008, TRIM);
}
