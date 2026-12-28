//! Hand-shaped electric fastback. The body runs along +X. Each station
//! gives half-width, shoulder height and crown height in metres.
use super::*;
pub(super) const ORIGIN: P = [10.5, 0., 4.25];
const BODY: Rgb = [114, 172, 201];
const PEARL: Rgb = [186, 219, 229];
const GLASS: Rgb = [37, 64, 93];
const TIRE: Rgb = [17, 19, 25];
const LAMP: Rgb = [238, 250, 255];
const REAR: f32 = -1.43;
const FRONT: f32 = 1.45;

pub(super) fn build(mesh: &mut Finish) {
    let start = mesh.vertices.len();
    let stations = [
        [-2.3, 0.76, 0.75, 0.88],
        [-2.22, 0.88, 0.79, 0.9],
        [-2.05, 0.98, 0.82, 0.91],
        [-1.75, 1., 0.85, 0.91],
        [-1.4, 1., 0.86, 0.91],
        [-1.1, 0.97, 0.83, 0.9],
        [-0.84, 0.94, 0.80, 0.87],
        [0.48, 0.94, 0.78, 0.84],
        [0.94, 0.97, 0.8, 0.86],
        [1.38, 1., 0.82, 0.87],
        [1.7, 0.99, 0.8, 0.84],
        [1.98, 0.94, 0.71, 0.76],
        [2.2, 0.89, 0.62, 0.67],
        [2.31, 0.78, 0.56, 0.61],
    ];
    for pair in stations.windows(2) {
        let bottom = |[x, w, _, _]: P4, side: f32| [x, 0.15, side * (w - 0.1)];
        mesh.panel(
            [
                bottom(pair[0], -1.),
                bottom(pair[0], 1.),
                bottom(pair[1], 1.),
                bottom(pair[1], -1.),
            ],
            [0., -1., 0.],
            BLACK,
        );
    }
    for side in [-1., 1.] {
        let outward = [0., 0., side];
        for pair in stations.windows(2) {
            let section = |[x, w, y, h]: P4| {
                [
                    [x, 0.15, side * (w - 0.1)],
                    [x, 0.24, side * w],
                    [x, 0.38, side * (w - 0.06)],
                    [x, y - 0.12, side * w],
                    [x, y - 0.055, side * (w + 0.012)],
                    [x, y, side * (w - 0.02)],
                    [x, h, side * (w - 0.23)],
                    [x, h + 0.018, 0.],
                ]
            };
            let [a, b] = [section(pair[0]), section(pair[1])];
            for (i, (tone, lo, hi)) in [
                (BLACK, 0.6, 1.),
                (GUNMETAL, 1., 0.4),
                (BODY, 0.18, 0.55),
                (GLASS, 1., 0.6),
                (PEARL, 0.36, 0.94),
                (BODY, 0.95, 0.56),
                (BODY, 0.56, 0.78),
            ]
            .into_iter()
            .enumerate()
            {
                mesh.face(
                    [a[i], b[i], b[i + 1], a[i + 1]],
                    [0., 0.25, side],
                    tone,
                    [lo, lo, hi, hi],
                );
            }
        }
        // The windscreen, tinted side glazing and roof follow separate
        // arcs. A thin bright bead marks the rain gutter.
        let canopy = [
            [-1.88, 0.911, 0.72],
            [-1.45, 1.04, 0.69],
            [-0.93, 1.265, 0.646],
            [-0.67, 1.32, 0.635],
            [-0.20, 1.338, 0.63],
            [0.10, 1.31, 0.644],
            [0.32, 1.23, 0.676],
            [0.93, 0.858, 0.78],
        ];
        for (i, pair) in canopy.windows(2).enumerate() {
            let edge = |[x, y, w]: P| [x, y, side * w];
            let lower = |[x, _, _]: P| [x, 0.815 - 0.022 * x, 0.904 * side];
            let (p, q) = (edge(pair[0]), edge(pair[1]));
            let (l, r) = (lower(pair[0]), lower(pair[1]));
            let pillar = i < 2;
            mesh.face(
                [l, r, q, p],
                outward,
                if pillar { BODY } else { GLASS },
                [0.38, 0.38, 0.98, 0.98],
            );
            mesh.rod(p, q, 0.017, PEARL);
            mesh.rod(l, r, 0.022, BLACK);
            for t in [0., 0.45] {
                let crown = |[x, y, w]: P, t: f32| [x, y + 0.04 * t, side * w * (1. - t)];
                let u = if t == 0. { 0.45 } else { 1. };
                let color = if (2..=4).contains(&i) {
                    GUNMETAL
                } else {
                    GLASS
                };
                mesh.face(
                    [
                        crown(pair[0], t),
                        crown(pair[1], t),
                        crown(pair[1], u),
                        crown(pair[0], u),
                    ],
                    [0., 1., 0.],
                    color,
                    [1. - t * 0.45, 1. - t * 0.45, 1. - u * 0.45, 1. - u * 0.45],
                );
            }
        }
        for [x, y, w] in [canopy[2], canopy[6]] {
            mesh.rod(
                [x, y, side * w],
                [if x > 0. { 0.89 } else { -0.77 }, 0.817, 0.912 * side],
                0.035,
                BLACK,
            );
        }
        for x in [-0.78, 0.85] {
            mesh.rod(
                [x, 0.765, 0.966 * side],
                [x - 0.04, 0.27, 0.931 * side],
                0.007,
                BLACK,
            );
        }
        mesh.rod(
            [-0.57, 0.657, 0.951 * side],
            [-0.34, 0.657, 0.951 * side],
            0.018,
            BLACK,
        );
        mesh.rod(
            [-0.99, 0.252, 0.979 * side],
            [0.97, 0.252, 0.979 * side],
            0.009,
            ICE,
        );
        mesh.rod(
            [0.68, 0.815, 0.91 * side],
            [0.62, 0.916, 1.04 * side],
            0.023,
            BLACK,
        );
        mesh.tube(
            [0.53, 0.93, 1.058 * side],
            [0.72, 0.95, 1.068 * side],
            [0.063, 0.016],
            BODY,
            12,
        );
        for axle in [REAR, FRONT] {
            wheel(mesh, axle, side);
        }
    }
    // Bumper fascias, recessed light bars, cooling slots and diffuser.
    for (x, w, y, sign) in [(-2.3, 0.76, 0.88, -1.), (2.31, 0.78, 0.61, 1.)] {
        let plate =
            |mesh: &mut Finish, z: f32, width: f32, low: f32, high: f32, depth: f32, c: Rgb| {
                let x = x + depth * sign;
                mesh.face(
                    [
                        [x, low, z - width],
                        [x, low, z + width],
                        [x, high, z + width],
                        [x, high, z - width],
                    ],
                    [sign, 0., 0.],
                    c,
                    [0.48, 0.48, 1., 1.],
                );
            };
        plate(mesh, 0., w, 0.15, y, 0., BODY);
        mesh.panel(
            [
                [x, y, -w],
                [x, y, w],
                [x, y + 0.018, w - 0.23],
                [x, y + 0.018, 0.23 - w],
            ],
            [sign, 0., 0.],
            BODY,
        );
        plate(mesh, 0., w, 0.155, 0.438, 0.013, BLACK);
        plate(mesh, 0., w, y - 0.21, y - 0.035, 0.015, BLACK);
        for i in -8..=8 {
            plate(mesh, i as f32 * 0.081, 0.013, 0.14, 0.30, 0.035, GUNMETAL);
        }
        let color = if sign < 0. { RED } else { LAMP };
        if sign > 0. {
            plate(mesh, 0., 0.36, 0.42, 0.438, 0.031, ICE);
        }
        for side in [-1., 1.] {
            if sign > 0. {
                plate(mesh, side * 0.645, 0.083, 0.281, 0.303, 0.032, LAMP);
            }
            for i in 0..7 {
                plate(
                    mesh,
                    side * (0.42 + i as f32 * 0.05),
                    0.021,
                    y - 0.155,
                    y - 0.078,
                    0.027,
                    color,
                );
            }
            mesh.rod(
                [x, y - 0.08, w * side],
                [x - sign * 0.25, y - 0.035, 0.978 * side],
                0.021,
                color,
            );
        }
        if sign < 0. {
            plate(mesh, 0., 0.74, 0.758, 0.79, 0.032, RED);
            plate(mesh, 0., 0.62, 0.473, 0.605, 0.023, GUNMETAL);
            for z in [-0.58, 0.58] {
                plate(mesh, z, 0.095, 0.238, 0.308, 0.04, STEEL);
                plate(mesh, z, 0.08, 0.253, 0.297, 0.043, BLACK);
                plate(mesh, z, 0.077, 0.44, 0.463, 0.025, RED);
            }
            plate(mesh, 0., 0.185, 0.36, 0.468, 0.034, [167, 186, 199]);
            for i in -4..=4 {
                plate(mesh, i as f32 * 0.034, 0.008, 0.38, 0.434, 0.036, BLACK);
            }
            mesh.rod([x, 0.918, -0.76], [x, 0.918, 0.76], 0.023, BLACK);
        }
    }
    for side in [-1., 1.] {
        mesh.rod(
            [1.02, 0.876, side * 0.585],
            [1.67, 0.85, side * 0.59],
            0.009,
            GLASS,
        );
        mesh.rod(
            [1.67, 0.85, side * 0.59],
            [2.18, 0.69, side * 0.56],
            0.009,
            GLASS,
        );
        mesh.rod(
            [-1.9, 0.936, side * 0.54],
            [-2.19, 0.919, side * 0.54],
            0.016,
            GUNMETAL,
        );
        mesh.rod(
            [-2.16, 0.9, side * 0.54],
            [-2.186, 1., side * 0.54],
            0.024,
            BLACK,
        );
    }
    mesh.panel(
        [
            [-2.29, 1.024, -0.825],
            [-2.29, 1.024, 0.825],
            [-2.104, 0.988, 0.785],
            [-2.104, 0.988, -0.785],
        ],
        [0., 1., 0.],
        GUNMETAL,
    );
    mesh.rod([-2.29, 1.024, -0.825], [-2.29, 1.024, 0.825], 0.017, BLACK);
    for v in &mut mesh.vertices[start..] {
        v.pos = plus(v.pos, ORIGIN);
    }
}

type P4 = [f32; 4];
fn wheel(m: &mut Finish, x: f32, side: f32) {
    let point = |i, r: f32, z: f32| {
        let (s, c) = circle(i, 40);
        [x + r * c, 0.364 + r * s, side * z]
    };
    let out = [0., 0., side];
    for i in 0..40 {
        m.panel(
            [
                point(i, 0.364, 0.814),
                point(i + 1, 0.364, 0.814),
                point(i + 1, 0.004, 0.814),
                point(i, 0.004, 0.814),
            ],
            [0., 0., -side],
            TIRE,
        );
        // Cross-section of tire shoulder, sidewall, machined rim and brake.
        for (r, z, r2, z2, col) in [
            (0.363, 0.8, 0.363, 1.003, TIRE),
            (0.363, 1.003, 0.33, 1.035, GUNMETAL),
            (0.33, 1.035, 0.273, 1.039, TIRE),
            (0.273, 1.039, 0.26, 1.042, PEARL),
            (0.26, 1.042, 0.23, 1.031, GUNMETAL),
            (0.23, 1.031, 0.084, 1.023, BLACK),
            (0.087, 1.045, 0.004, 1.048, STEEL),
        ] {
            let radial = diff(point(i, 1., 0.), [x, 0.364, 0.]);
            let face = if r == r2 { radial } else { out };
            m.face(
                [
                    point(i, r, z),
                    point(i + 1, r, z),
                    point(i + 1, r2, z2),
                    point(i, r2, z2),
                ],
                face,
                col,
                [0.6, 0.6, 1., 1.],
            );
        }
        if i % 4 == 0 {
            m.panel(
                [
                    point(i, 0.077, 1.046),
                    point(i + 2, 0.077, 1.046),
                    point(i + 3, 0.245, 1.043),
                    point(i + 2, 0.245, 1.043),
                ],
                out,
                STEEL,
            );
            m.rod(
                point(i, 0.09, 1.047),
                point(i + 2, 0.24, 1.044),
                0.006,
                PEARL,
            );
        }
        if i <= 22 || i >= 37 {
            m.panel(
                [
                    point(i, 0.35, 1.016),
                    point(i + 1, 0.35, 1.016),
                    point(i + 1, 0.422, 1.012),
                    point(i, 0.422, 1.012),
                ],
                out,
                BLACK,
            );
            m.rod(
                point(i, 0.424, 1.016),
                point(i + 1, 0.424, 1.016),
                0.017,
                BODY,
            );
        }
    }
}
