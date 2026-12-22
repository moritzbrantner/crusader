//! Dromedary in the mount's local frame (+Z forward). The two legs on each side
//! advance together. Meshes are shared by all riders and by fallen mounts.
use crate::mesh::{Builder, along, limb, loft, srgb};
use glam::{Mat4, Vec3, Vec4};
use render_engine::world::{Instance, MaterialId, MeshId, World};

pub struct Camel {
    body: MeshId,
    leg: MeshId,
}

fn oval(b: &mut Builder, center: Vec3, extent: Vec3, color: Vec4) {
    let shape = loft(
        &[
            (-1., 0., 0., 0.),
            (-0.75, 0.66, 0.66, 0.),
            (-0.35, 0.94, 0.94, 0.),
            (0., 1., 1., 0.),
            (0.5, 0.87, 0.87, 0.),
            (0.85, 0.53, 0.53, 0.),
            (1., 0., 0., 0.),
        ],
        12,
        |_| color,
    );
    b.append(
        &shape,
        Mat4::from_translation(center) * Mat4::from_scale(extent),
    );
}

fn rod(b: &mut Builder, a: Vec3, z: Vec3, r: f32, end: f32, color: Vec4) {
    b.append(&limb(r, end, a.distance(z), 8, color), along(a, z));
}

/// How far a camel steps out at `speed`, 0..1, and where in its stride it is.
fn step(travel: f32, speed: f32) -> (f32, f32) {
    let stride = (speed.abs() * 0.13).min(1.);
    (stride, travel * std::f32::consts::TAU / 3.6)
}

/// How far its back lifts with the stride.
pub fn bob(travel: f32, speed: f32) -> f32 {
    let (stride, phase) = step(travel, speed);
    0.035 * stride * (phase * 2.).cos()
}

impl Camel {
    pub fn new(world: &mut World) -> Self {
        let v = Vec3::new;
        let coat = srgb(193, 139, 82);
        let mane = srgb(133, 83, 45);
        let dark = srgb(49, 31, 23);
        let red = srgb(134, 35, 22);
        let gold = srgb(235, 174, 70);
        let mut b = Builder::new();
        oval(&mut b, v(0., 1.32, 0.), v(0.39, 0.44, 0.96), coat);
        oval(&mut b, v(0., 1.64, -0.39), v(0.32, 0.39, 0.43), mane);
        b.append(
            &loft(
                &[
                    (1.05, 0.12, 0.15, 0.62),
                    (1.22, 0.24, 0.35, 0.78),
                    (1.41, 0.21, 0.34, 0.96),
                    (1.57, 0.16, 0.23, 1.14),
                    (1.72, 0.13, 0.16, 1.23),
                    (1.88, 0.12, 0.15, 1.3),
                    (2.0, 0.095, 0.13, 1.33),
                ],
                12,
                |_| coat,
            ),
            Mat4::IDENTITY,
        );
        // The archer rides with the animal's head below the line of sight.
        let mut head = Builder::new();
        oval(&mut head, v(0., 2.34, 1.39), v(0.15, 0.155, 0.24), coat);
        oval(
            &mut head,
            v(0., 2.27, 1.59),
            v(0.13, 0.105, 0.18),
            srgb(173, 117, 65),
        );
        oval(&mut head, v(0., 2.28, 1.58), v(0.14, 0.119, 0.024), red);
        oval(&mut b, v(0., 1.47, 0.08), v(0.412, 0.34, 0.54), red);
        oval(&mut b, v(0., 1.38, 0.08), v(0.418, 0.045, 0.55), gold);
        for x in [-1., 1.] {
            oval(
                &mut head,
                v(x * 0.134, 2.38, 1.44),
                Vec3::splat(0.027),
                dark,
            );
            oval(
                &mut head,
                v(x * 0.078, 2.309, 1.727),
                v(0.013, 0.016, 0.019),
                dark,
            );
            rod(
                &mut head,
                v(x * 0.082, 2.4, 1.31),
                v(x * 0.14, 2.55, 1.24),
                0.05,
                0.014,
                mane,
            );
            rod(
                &mut head,
                v(x * 0.13, 2.29, 1.58),
                v(x * 0.18, 2.10, 0.25),
                0.012,
                0.014,
                dark,
            );
            for z in [-0.25, 0., 0.25] {
                let edge = v(x * 0.398, 1.42, z);
                rod(&mut b, edge, edge - Vec3::Y * 0.20, 0.013, 0.018, gold);
                oval(&mut b, edge - Vec3::Y * 0.20, v(0.026, 0.055, 0.026), red);
            }
            for z in [-0.62, 0.62] {
                oval(&mut b, v(x * 0.206, 1.21, z), v(0.161, 0.32, 0.229), coat);
            }
        }
        rod(
            &mut b,
            v(0., 1.53, -0.84),
            v(0., 0.78, -1.03),
            0.05,
            0.018,
            mane,
        );
        oval(&mut b, v(0., 0.73, -1.03), v(0.042, 0.15, 0.048), dark);
        b.append(&head, Mat4::from_translation(Vec3::new(0., -0.36, 0.035)));
        let mut l = Builder::new();
        rod(&mut l, Vec3::ZERO, v(0., -0.58, 0.04), 0.116, 0.062, coat);
        oval(&mut l, v(0., -0.58, 0.04), Vec3::splat(0.079), mane);
        rod(
            &mut l,
            v(0., -0.58, 0.04),
            v(0., -1.11, 0.),
            0.055,
            0.045,
            coat,
        );
        oval(&mut l, v(0., -1.13, 0.05), v(0.081, 0.07, 0.146), mane);
        Self {
            body: world.add_mesh(&b.build()),
            leg: world.add_mesh(&l.build()),
        }
    }

    pub fn draw(
        &self,
        out: &mut Vec<Instance>,
        mat: MaterialId,
        root: Mat4,
        travel: f32,
        speed: f32,
        shadow: bool,
    ) {
        let (stride, phase) = step(travel, speed);
        let body = root * Mat4::from_translation(Vec3::Y * bob(travel, speed));
        out.push(crate::game::inst(self.body, mat, body, Vec3::ONE, shadow));
        for x in [-1., 1.] {
            for z in [-1., 1.] {
                let angle = 0.46 * stride * x * (phase + z * 0.28).sin();
                let leg = root
                    * Mat4::from_translation(Vec3::new(x * 0.206, 1.2, z * 0.62))
                    * Mat4::from_rotation_x(angle);
                out.push(crate::game::inst(self.leg, mat, leg, Vec3::ONE, shadow));
            }
        }
    }
}
