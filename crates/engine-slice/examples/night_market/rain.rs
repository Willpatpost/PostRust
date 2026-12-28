//! After Rain. A static art study over the original five shop reference.
//! All meshes and swatches are built before attachment. No simulation data.
mod backdrop;
pub mod cinema;
pub mod counter;
mod coupe;
mod crowd;
mod rainwear;
pub mod record_booth;
mod street;
pub(super) mod walk;

use crate::{
    View,
    paint::{self, Rgb},
};
use engine_renderer::{
    GroundRole, LitVertex, SceneProgram, lit_scene::Material, textures::TextureRole,
};

pub const ARRIVAL: View = View {
    x: 5.0,
    z: 9.78,
    yaw: -0.772,
    pitch: 0.002,
};
pub const CROSSING: View = View {
    x: 15.1,
    z: 8.25,
    yaw: 0.69,
    pitch: -0.06,
};
pub const COMMUTE: View = View {
    x: 15.1,
    z: 3.06,
    yaw: 0.87,
    pitch: -0.23,
};
pub const ARCADE: View = View {
    x: 11.5,
    z: 3.35,
    yaw: -1.12,
    pitch: 0.08,
};

#[derive(Clone, Copy)]
pub enum Road {
    Full,
    Compact,
}

type P = [f32; 3];
const BLACK: Rgb = [9, 11, 19];
const GUNMETAL: Rgb = [35, 43, 60];
const STEEL: Rgb = [100, 129, 149];
const ICE: Rgb = [85, 211, 250];
const RED: Rgb = [249, 30, 32];
const WARM: Rgb = [246, 152, 68];

fn plus(p: P, q: P) -> P {
    std::array::from_fn(|i| p[i] + q[i])
}
fn diff(p: P, q: P) -> P {
    std::array::from_fn(|i| p[i] - q[i])
}
fn scale(p: P, k: f32) -> P {
    p.map(|v| v * k)
}
fn cross(a: P, b: P) -> P {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn unit(p: P) -> P {
    let len = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
    assert!(len > 0.);
    scale(p, 1. / len)
}
fn circle(i: usize, n: usize) -> (f32, f32) {
    engine_core::sin_cos((i % n) as f32 * std::f32::consts::TAU / n as f32)
}

// A row is a continuous tone ramp for one finish. UVs interpolate shade
// across curved panels without a material or draw per part.
#[derive(Default)]
struct Finish {
    colors: Vec<Rgb>,
    vertices: Vec<LitVertex>,
}
impl Finish {
    fn face(&mut self, points: [P; 4], toward: P, color: Rgb, shade: [f32; 4]) {
        let mut normal = unit(cross(
            diff(points[1], points[0]),
            diff(points[3], points[0]),
        ));
        let reverse = normal[0] * toward[0] + normal[1] * toward[1] + normal[2] * toward[2] < 0.;
        if reverse {
            normal = scale(normal, -1.);
        }
        let row = self
            .colors
            .iter()
            .position(|c| *c == color)
            .unwrap_or_else(|| {
                self.colors.push(color);
                self.colors.len() - 1
            });
        for i in if reverse {
            [0, 3, 2, 0, 2, 1]
        } else {
            [0, 1, 2, 0, 2, 3]
        } {
            self.vertices.push(LitVertex {
                pos: points[i],
                normal,
                uv: [(0.5 + 127. * shade[i]) / 128., row as f32 + 0.5],
            });
        }
    }
    fn panel(&mut self, points: [P; 4], toward: P, color: Rgb) {
        self.face(points, toward, color, [1.; 4]);
    }
    // A tapered round section. End caps go inside adjoining pieces.
    fn tube(&mut self, a: P, b: P, radii: [f32; 2], color: Rgb, sides: usize) {
        let axis = unit(diff(b, a));
        let u = unit(cross(
            axis,
            if axis[1].abs() < 0.9 {
                [0., 1., 0.]
            } else {
                [1., 0., 0.]
            },
        ));
        let v = cross(axis, u);
        let radial = |i| {
            let (s, c) = circle(i, sides);
            plus(scale(u, c), scale(v, s))
        };
        for i in 0..sides {
            let (p, q) = (radial(i), radial(i + 1));
            self.face(
                [
                    plus(a, scale(p, radii[0])),
                    plus(a, scale(q, radii[0])),
                    plus(b, scale(q, radii[1])),
                    plus(b, scale(p, radii[1])),
                ],
                p,
                color,
                [0.68, 0.68, 1., 1.],
            );
        }
    }
    fn rod(&mut self, a: P, b: P, r: f32, color: Rgb) {
        self.tube(a, b, [r, r], color, 6);
    }
    fn attach(mut self, scene: &mut SceneProgram, specular: P) {
        let mut pixels = Vec::with_capacity(self.colors.len() * 128 * 4);
        for rgb in &self.colors {
            for i in 0..128 {
                pixels.extend(rgb.map(|c| ((u32::from(c) * i + 63) / 127) as u8));
                pixels.push(255);
            }
        }
        for v in &mut self.vertices {
            v.uv[1] /= self.colors.len() as f32;
        }
        let mut paint = paint::texture(128, self.colors.len() as u32, pixels);
        paint.role = TextureRole::PixelArt;
        append_draw(
            scene,
            self.vertices,
            paint,
            Material {
                texture: 0,
                specular,
                shininess: 64,
            },
        );
    }
}

// Every added opaque part has the same role in the wet pass.
fn append_draw(
    scene: &mut SceneProgram,
    mut vertices: Vec<LitVertex>,
    texture: engine_renderer::TextureAsset,
    mut material: Material,
) {
    let start = scene.mesh.vertices.len() as u32;
    scene.mesh.vertices.append(&mut vertices);
    material.texture = scene.textures.len() as u32;
    scene.textures.push(texture);
    finish_draw(scene, start, material);
}

fn finish_draw(scene: &mut SceneProgram, start: u32, material: Material) {
    let range = start..scene.mesh.vertices.len() as u32;
    scene.ground.as_mut().unwrap().reflected.push(GroundRole {
        primitive: scene.mesh.draws.len() as u32,
        range: range.clone(),
    });
    scene.mesh.draws.push(range);
    scene.materials.push(material);
}

/// Apply only to the five-shop layout, after resolving the five active
/// textures. This preserves the actual store contents on a project reload.
pub fn dress(scene: SceneProgram, road: Road, kit: Option<counter::Kit>) -> SceneProgram {
    dress_with_booths(scene, road, kit, None)
}

pub fn dress_with_booths(
    mut scene: SceneProgram,
    road: Road,
    kit: Option<counter::Kit>,
    booths: Option<record_booth::Kit>,
) -> SceneProgram {
    let mut street = Finish::default();
    street::build(
        &mut street,
        &mut scene,
        road,
        kit.as_ref().map(|k| &k.locations),
        booths
            .as_ref()
            .map(record_booth::Kit::contact_stamps)
            .as_ref(),
    );
    backdrop::bake(&mut scene);
    backdrop::towers(&mut street);
    backdrop::opposite(&mut street);
    crowd::build(&mut street, kit.is_some());
    street.attach(&mut scene, [0.; 3]);
    let mut metal = Finish::default();
    coupe::build(&mut metal);
    metal.attach(&mut scene, [0.16, 0.23, 0.35]);
    if let Some(kit) = kit {
        kit.attach(&mut scene);
    }
    if let Some(booths) = booths {
        booths.attach(&mut scene);
    }
    scene
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dressing_keeps_signs_and_attaches_the_same_reflected_geometry() {
        let reference = crate::market::program(false);
        let base = reference.mesh.draws.len();
        let mut edited = reference.clone();
        edited.textures.swap(1, 3);
        let scene = dress(edited.clone(), Road::Full, None);
        let repeat = dress(edited.clone(), Road::Full, None);
        scene.admit().expect("valid detail mesh");
        assert_eq!(scene.mesh.draws.len(), base + 2);
        assert_eq!(scene.mesh.draws, repeat.mesh.draws);
        assert_eq!(scene.mesh.vertices, repeat.mesh.vertices);
        assert_eq!(scene.textures.len(), repeat.textures.len());
        for (a, b) in scene.textures.iter().zip(&repeat.textures) {
            assert_eq!(a.bytes, b.bytes);
        }
        for i in 1..=paint::SHOPS.len() {
            assert_eq!(scene.textures[i].bytes, edited.textures[i].bytes);
        }
        let block_material = &scene.materials[base - 1];
        assert_eq!(
            scene.textures[block_material.texture as usize].role,
            TextureRole::PixelArt,
            "the baked block atlas must preserve its authored role"
        );
        let ground = scene.ground.as_ref().unwrap();
        assert_eq!(ground.reflected.len() + 1, scene.mesh.draws.len());
        for (index, role) in std::iter::once(&ground.receiver)
            .chain(&ground.reflected)
            .enumerate()
        {
            assert_eq!(role.primitive as usize, index);
            assert_eq!(role.range, scene.mesh.draws[index]);
        }
        let added = &scene.mesh.vertices[scene.mesh.draws[base].start as usize..];
        for tri in added.as_chunks::<3>().0 {
            let [a, b, c] = *tri;
            let n = cross(diff(b.pos, a.pos), diff(c.pos, a.pos));
            let dot = n[0] * a.normal[0] + n[1] * a.normal[1] + n[2] * a.normal[2];
            assert!(dot > 0., "degenerate or reversed triangle at {:?}", a.pos);
            assert!(
                tri.iter()
                    .all(|v| v.uv.iter().all(|u| (0.0..1.0).contains(u)))
            );
        }
    }
}
