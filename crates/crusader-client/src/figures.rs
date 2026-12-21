//! The soldiers as drawn: bodies, mail, surcoats with their crosses, helmets and turbans,
//! shields and arms, modelled procedurally once and posed every frame.
//!
//! A pose is computed from the soldier's state: the legs step with its gait by two-bone IK,
//! the torso leans and turns with its blow, the weapon hand follows the blade arc the
//! simulation sweeps for hits ([`crusader_sim::soldier::blade`]), the shield arm raises the
//! shield to block, and the dead fall.

use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use render_engine::world::MaterialId;
use render_engine::world::{Appearance, Instance, MeshId, ShadowCasting, World};

use crusader_sim::Team;
use crusader_sim::battle::Corpse;
use crusader_sim::soldier::*;

use crate::content::Materials;
use crate::mesh::{Builder, along, cone, cuboid, extrude, lathe, limb, loft, srgb};

pub const UPPER_ARM: f32 = 0.29;
pub const FOREARM: f32 = 0.27;
pub const THIGH: f32 = 0.45;
pub const SHIN: f32 = 0.44;

pub struct Meshes {
    torso: MeshId,
    surcoat: MeshId,
    cross: MeshId,
    lamellar: MeshId,
    head: MeshId,
    beard: MeshId,
    great_helm: MeshId,
    great_helm_slit: MeshId,
    nasal_helm: MeshId,
    kettle_hat: MeshId,
    spike_helm: MeshId,
    aventail: MeshId,
    turban: MeshId,
    coif: MeshId,
    upper_arm: MeshId,
    forearm: MeshId,
    hand: MeshId,
    thigh: MeshId,
    shin: MeshId,
    foot: MeshId,
    belt: MeshId,
    kite: MeshId,
    kite_face: MeshId,
    round: MeshId,
    round_face: MeshId,
    round_boss: MeshId,
    quiver: MeshId,
    pub weapons: Weapons,
}

pub struct Weapons {
    pub sword_blade: MeshId,
    pub sword_hilt: MeshId,
    pub falchion_blade: MeshId,
    pub sabre_blade: MeshId,
    pub great_blade: MeshId,
    pub great_hilt: MeshId,
    pub dagger_blade: MeshId,
    pub spear_shaft: MeshId,
    pub spear_head: MeshId,
    pub mace_shaft: MeshId,
    pub mace_head: MeshId,
    pub axe_haft: MeshId,
    pub axe_head: MeshId,
    pub crossbow_stock: MeshId,
    pub crossbow_prod: MeshId,
    pub bow: MeshId,
    pub string: MeshId,
    pub arrow_shaft: MeshId,
    pub arrow_head: MeshId,
    pub fletching: MeshId,
}

fn add(world: &mut World, b: Builder) -> MeshId {
    world.add_mesh(&b.build())
}

/// A blade along +Y from the hilt (y = 0) to the point (y = len), flat in Z.
fn blade_mesh(len: f32, width: f32, taper: f32, curve: f32) -> Builder {
    let segs = 8;
    let mut left = Vec::new();
    let mut right = Vec::new();
    for k in 0..=segs {
        let t = k as f32 / segs as f32;
        let w = width * (1.0 - t * taper) * if t > 0.85 { (1.0 - t) / 0.15 } else { 1.0 };
        let bend = curve * t * t;
        left.push(Vec2::new(-w / 2.0 + bend, t * len));
        right.push(Vec2::new(w / 2.0 + bend, t * len));
    }
    let mut outline: Vec<Vec2> = right.clone();
    outline.extend(left.iter().rev());
    outline.reverse();
    let steel = Vec4::ONE;
    extrude(&outline, 0.006, steel, steel)
}

fn kite_outline() -> Vec<Vec2> {
    let mut pts = Vec::new();
    // Rounded top, tapering to a point at the bottom (CCW seen from +Z).
    for k in 0..=10 {
        let a = std::f32::consts::PI * (k as f32 / 10.0);
        pts.push(Vec2::new(a.cos() * 0.27, 0.32 + a.sin() * 0.12));
    }
    pts.push(Vec2::new(-0.25, 0.1));
    pts.push(Vec2::new(-0.17, -0.25));
    pts.push(Vec2::new(0.0, -0.62));
    pts.push(Vec2::new(0.17, -0.25));
    pts.push(Vec2::new(0.25, 0.1));
    pts.reverse();
    pts.reverse();
    pts
}

impl Meshes {
    pub fn new(world: &mut World) -> Self {
        let white = Vec4::ONE;
        // Torso in mail: hips to neck.
        let torso = loft(
            &[
                (0.9, 0.15, 0.11, 0.0),
                (1.02, 0.16, 0.115, 0.0),
                (1.15, 0.165, 0.12, -0.01),
                (1.3, 0.185, 0.13, -0.015),
                (1.42, 0.17, 0.11, 0.0),
                (1.5, 0.08, 0.07, 0.0),
                (1.54, 0.05, 0.05, 0.0),
            ],
            14,
            |_| white,
        );
        // Surcoat / coat: shoulders to mid-thigh, flaring.
        let surcoat = loft(
            &[
                (0.5, 0.23, 0.2, 0.01),
                (0.72, 0.205, 0.17, 0.0),
                (0.95, 0.172, 0.125, 0.0),
                (1.15, 0.177, 0.13, -0.01),
                (1.3, 0.195, 0.138, -0.015),
                (1.43, 0.175, 0.115, 0.0),
                (1.47, 0.1, 0.08, 0.0),
            ],
            16,
            |_| white,
        );
        // A cross on the chest and back.
        let mut cross = Builder::new();
        for (z, flip) in [(-0.142f32, false), (0.142, true)] {
            let r = if flip {
                Quat::from_rotation_y(std::f32::consts::PI)
            } else {
                Quat::IDENTITY
            };
            let _ = r;
            cross.append(
                &cuboid(Vec3::new(0.03, 0.15, 0.006), white, 1.0),
                Mat4::from_translation(Vec3::new(0.0, 1.2, z)),
            );
            cross.append(
                &cuboid(Vec3::new(0.1, 0.03, 0.006), white, 1.0),
                Mat4::from_translation(Vec3::new(0.0, 1.25, z)),
            );
        }
        // Lamellar: a banded cuirass.
        let mut lam = Builder::new();
        for k in 0..6 {
            let y = 0.95 + k as f32 * 0.085;
            let band = loft(
                &[(y, 0.183, 0.142, 0.0), (y + 0.075, 0.188, 0.145, 0.0)],
                14,
                |_| white,
            );
            lam.append(&band, Mat4::IDENTITY);
        }
        let head = lathe(
            &[
                (0.0, -0.11),
                (0.07, -0.1),
                (0.1, -0.04),
                (0.105, 0.02),
                (0.09, 0.08),
                (0.05, 0.11),
                (0.0, 0.12),
            ],
            10,
            white,
            false,
        );
        let beard = lathe(
            &[(0.0, -0.13), (0.06, -0.11), (0.09, -0.05), (0.095, -0.0)],
            8,
            white,
            false,
        );
        let great_helm = lathe(
            &[
                (0.0, -0.17),
                (0.125, -0.17),
                (0.13, -0.05),
                (0.128, 0.08),
                (0.11, 0.13),
                (0.0, 0.14),
            ],
            12,
            white,
            false,
        );
        let mut slit = Builder::new();
        slit.append(
            &cuboid(Vec3::new(0.1, 0.008, 0.01), white, 1.0),
            Mat4::from_translation(Vec3::new(0.0, 0.02, -0.128)),
        );
        slit.append(
            &cuboid(Vec3::new(0.008, 0.06, 0.01), white, 1.0),
            Mat4::from_translation(Vec3::new(0.0, -0.03, -0.129)),
        );
        let mut nasal = lathe(
            &[
                (0.115, -0.02),
                (0.118, 0.03),
                (0.1, 0.09),
                (0.05, 0.14),
                (0.0, 0.17),
            ],
            12,
            white,
            false,
        );
        nasal.append(
            &cuboid(Vec3::new(0.012, 0.06, 0.01), white, 1.0),
            Mat4::from_translation(Vec3::new(0.0, -0.06, -0.118)),
        );
        let kettle = lathe(
            &[
                (0.2, -0.0),
                (0.21, 0.01),
                (0.12, 0.02),
                (0.118, 0.07),
                (0.09, 0.13),
                (0.0, 0.15),
            ],
            12,
            white,
            false,
        );
        let spike = lathe(
            &[
                (0.115, -0.02),
                (0.117, 0.04),
                (0.08, 0.13),
                (0.03, 0.2),
                (0.008, 0.27),
            ],
            10,
            white,
            false,
        );
        let aventail = lathe(
            &[(0.135, -0.16), (0.12, -0.05), (0.118, 0.0)],
            12,
            white,
            false,
        );
        let turban = lathe(
            &[
                (0.11, -0.0),
                (0.135, 0.02),
                (0.145, 0.06),
                (0.13, 0.1),
                (0.1, 0.13),
                (0.05, 0.15),
                (0.0, 0.155),
            ],
            12,
            white,
            false,
        );
        let coif = lathe(
            &[
                (0.1, -0.16),
                (0.118, -0.1),
                (0.12, 0.0),
                (0.112, 0.06),
                (0.07, 0.115),
                (0.0, 0.13),
            ],
            12,
            white,
            false,
        );
        let upper_arm = limb(0.058, 0.05, UPPER_ARM, 8, white);
        let forearm = limb(0.05, 0.04, FOREARM, 8, white);
        let hand = {
            let mut b = Builder::new();
            b.append(
                &cuboid(Vec3::new(0.045, 0.05, 0.025), white, 1.0),
                Mat4::from_translation(Vec3::new(0.0, 0.04, 0.0)),
            );
            b
        };
        let thigh = limb(0.088, 0.063, THIGH, 8, white);
        let shin = limb(0.062, 0.045, SHIN, 8, white);
        let foot = {
            let mut b = Builder::new();
            b.append(
                &cuboid(Vec3::new(0.05, 0.045, 0.13), white, 1.0),
                Mat4::from_translation(Vec3::new(0.0, 0.045, -0.06)),
            );
            b
        };
        let belt = loft(
            &[(0.93, 0.178, 0.135, 0.0), (0.98, 0.176, 0.133, 0.0)],
            14,
            |_| white,
        );
        // Shields: face toward +Z of their frame (the soldier turns it outward).
        let kite = extrude(&kite_outline(), 0.03, white, srgb(80, 60, 40));
        // The painted face, just proud of the planks, its UVs over the outline's bounds.
        let kite_face = {
            let outline = kite_outline();
            let (lo, hi) = outline.iter().fold(
                (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)),
                |(lo, hi), p| (lo.min(*p), hi.max(*p)),
            );
            let uv =
                |p: Vec2| Vec2::new((p.x - lo.x) / (hi.x - lo.x), (hi.y - p.y) / (hi.y - lo.y));
            let mut b = Builder::new();
            let center = outline.iter().copied().sum::<Vec2>() / outline.len() as f32;
            let c = b.vertex(center.extend(0.0157), Vec3::Z, uv(center), white);
            let first = b.positions.len() as u32;
            for p in &outline {
                b.vertex(p.extend(0.0157), Vec3::Z, uv(*p), white);
            }
            let n = outline.len() as u32;
            for k in 0..n {
                b.tri(c, first + k, first + (k + 1) % n);
            }
            b
        };
        // Round shield: a shallow dome with painted rings.
        let mut round = Builder::new();
        let ring = |r0: f32, r1: f32, z0: f32, z1: f32, c: Vec4| {
            let l = lathe(&[(r0, z0), (r1, z1)], 18, c, false);
            let mut b = Builder::new();
            b.append(&l, Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2));
            b
        };
        round.append(
            &ring(0.001, 0.1, 0.05, 0.045, srgb(220, 200, 150)),
            Mat4::IDENTITY,
        );
        round.append(&ring(0.1, 0.2, 0.045, 0.03, white), Mat4::IDENTITY);
        round.append(
            &ring(0.2, 0.3, 0.03, 0.005, srgb(220, 200, 150)),
            Mat4::IDENTITY,
        );
        round.append(
            &ring(0.3, 0.32, 0.005, -0.01, srgb(90, 70, 40)),
            Mat4::IDENTITY,
        );
        round.append(
            &ring(0.32, 0.001, -0.01, -0.012, srgb(90, 70, 40)),
            Mat4::IDENTITY,
        );
        // Its painted face over the dome, UVs straight across it.
        let round_face = {
            let profile = [(0.001, 0.0515), (0.1, 0.0465), (0.2, 0.0315), (0.3, 0.0065)];
            let mut b = Builder::new();
            b.append(
                &lathe(&profile, 32, white, false),
                Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            );
            for k in 0..b.positions.len() {
                let p = b.positions[k];
                b.uvs[k] = Vec2::new(0.5 + p.x / 0.6, 0.5 - p.y / 0.6);
            }
            b
        };
        let round_boss = {
            let l = lathe(
                &[(0.07, 0.0), (0.065, 0.03), (0.035, 0.06), (0.0, 0.065)],
                10,
                white,
                false,
            );
            let mut b = Builder::new();
            b.append(
                &l,
                Mat4::from_translation(Vec3::Z * 0.045)
                    * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2),
            );
            b
        };
        let quiver = {
            let mut b = lathe(
                &[(0.0, 0.0), (0.05, 0.0), (0.055, 0.55), (0.06, 0.6)],
                8,
                srgb(110, 70, 40),
                true,
            );
            for k in 0..5 {
                let a = k as f32 * 1.3;
                b.append(
                    &cone(0.012, 0.09, 4, srgb(230, 230, 220)),
                    Mat4::from_translation(Vec3::new(a.cos() * 0.025, 0.6, a.sin() * 0.025)),
                );
            }
            b
        };
        let hilt = |guard: f32, grip: f32| {
            let mut b = Builder::new();
            b.append(
                &cuboid(Vec3::new(guard, 0.012, 0.015), white, 1.0),
                Mat4::IDENTITY,
            );
            b.append(
                &limb(0.016, 0.016, grip, 6, srgb(60, 40, 25)),
                Mat4::from_translation(Vec3::new(0.0, -grip, 0.0)),
            );
            b.append(
                &lathe(
                    &[(0.0, -0.03), (0.028, -0.01), (0.028, 0.01), (0.0, 0.03)],
                    8,
                    white,
                    false,
                ),
                Mat4::from_translation(Vec3::new(0.0, -grip - 0.02, 0.0)),
            );
            b
        };
        let spear_head = {
            let outline = vec![
                Vec2::new(0.0, 0.0),
                Vec2::new(0.035, 0.08),
                Vec2::new(0.0, 0.3),
                Vec2::new(-0.035, 0.08),
            ];
            let mut b = extrude(&outline, 0.008, white, white);
            b.append(
                &limb(0.018, 0.014, 0.08, 6, white),
                Mat4::from_translation(Vec3::new(0.0, -0.06, 0.0)),
            );
            b
        };
        let mace_head = {
            let mut b = Builder::new();
            for k in 0..6 {
                let a = k as f32 / 6.0 * std::f32::consts::TAU;
                b.append(
                    &cuboid(Vec3::new(0.005, 0.07, 0.035), white, 1.0),
                    Mat4::from_rotation_translation(
                        Quat::from_rotation_y(a),
                        Vec3::new(a.cos() * 0.03, 0.0, -a.sin() * 0.03),
                    ),
                );
            }
            b.append(
                &lathe(
                    &[(0.0, -0.08), (0.025, -0.07), (0.03, 0.06), (0.0, 0.09)],
                    8,
                    white,
                    false,
                ),
                Mat4::IDENTITY,
            );
            b
        };
        let axe_head = {
            let outline = vec![
                Vec2::new(0.0, -0.05),
                Vec2::new(0.06, -0.04),
                Vec2::new(0.16, -0.13),
                Vec2::new(0.2, -0.1),
                Vec2::new(0.19, 0.08),
                Vec2::new(0.06, 0.04),
                Vec2::new(0.0, 0.05),
            ];
            extrude(&outline, 0.012, white, white)
        };
        let crossbow_stock = {
            let mut b = Builder::new();
            b.append(
                &cuboid(Vec3::new(0.025, 0.035, 0.38), white, 1.0),
                Mat4::from_translation(Vec3::new(0.0, 0.0, -0.18)),
            );
            b.append(
                &cuboid(Vec3::new(0.03, 0.05, 0.12), white, 1.0),
                Mat4::from_translation(Vec3::new(0.0, -0.03, 0.16)),
            );
            b
        };
        let crossbow_prod = {
            let mut b = Builder::new();
            for s in [-1.0f32, 1.0] {
                b.append(
                    &limb(0.014, 0.01, 0.33, 5, white),
                    along(Vec3::new(0.0, 0.0, -0.52), Vec3::new(s * 0.32, 0.0, -0.44)),
                );
            }
            b
        };
        let bow = {
            let mut b = Builder::new();
            let pts = [
                Vec3::new(0.0, -0.62, 0.06),
                Vec3::new(0.0, -0.5, -0.02),
                Vec3::new(0.0, -0.25, -0.06),
                Vec3::new(0.0, 0.0, -0.05),
                Vec3::new(0.0, 0.25, -0.06),
                Vec3::new(0.0, 0.5, -0.02),
                Vec3::new(0.0, 0.62, 0.06),
            ];
            for w in pts.windows(2) {
                b.append(
                    &limb(0.014, 0.012, (w[1] - w[0]).length(), 5, white),
                    along(w[0], w[1]),
                );
            }
            b
        };
        let string = limb(0.003, 0.003, 1.0, 3, white);
        let arrow_shaft = limb(0.005, 0.005, 0.78, 4, srgb(170, 140, 100));
        let arrow_head = cone(0.012, 0.05, 4, white);
        let fletching = {
            let mut b = Builder::new();
            for k in 0..3 {
                let a = k as f32 / 3.0 * std::f32::consts::TAU;
                b.append(
                    &cuboid(Vec3::new(0.001, 0.06, 0.012), white, 1.0),
                    Mat4::from_rotation_translation(
                        Quat::from_rotation_y(a),
                        Vec3::new(a.sin() * 0.008, 0.06, a.cos() * 0.008),
                    ),
                );
            }
            b
        };
        let weapons = Weapons {
            sword_blade: add(world, blade_mesh(0.78, 0.05, 0.45, 0.0)),
            sword_hilt: add(world, hilt(0.1, 0.11)),
            falchion_blade: add(world, blade_mesh(0.66, 0.065, -0.4, 0.0)),
            sabre_blade: add(world, blade_mesh(0.78, 0.04, 0.3, -0.09)),
            great_blade: add(world, blade_mesh(1.05, 0.055, 0.45, 0.0)),
            great_hilt: add(world, hilt(0.15, 0.24)),
            dagger_blade: add(world, blade_mesh(0.3, 0.035, 0.5, 0.0)),
            spear_shaft: add(world, limb(0.017, 0.015, 2.3, 6, white)),
            spear_head: add(world, spear_head),
            mace_shaft: add(world, limb(0.016, 0.016, 0.6, 6, white)),
            mace_head: add(world, mace_head),
            axe_haft: add(world, limb(0.02, 0.018, 1.15, 6, white)),
            axe_head: add(world, axe_head),
            crossbow_stock: add(world, crossbow_stock),
            crossbow_prod: add(world, crossbow_prod),
            bow: add(world, bow),
            string: add(world, string),
            arrow_shaft: add(world, arrow_shaft),
            arrow_head: add(world, arrow_head),
            fletching: add(world, fletching),
        };
        Self {
            torso: add(world, torso),
            surcoat: add(world, surcoat),
            cross: add(world, cross),
            lamellar: add(world, lam),
            head: add(world, head),
            beard: add(world, beard),
            great_helm: add(world, great_helm),
            great_helm_slit: add(world, slit),
            nasal_helm: add(world, nasal),
            kettle_hat: add(world, kettle),
            spike_helm: add(world, spike),
            aventail: add(world, aventail),
            turban: add(world, turban),
            coif: add(world, coif),
            upper_arm: add(world, upper_arm),
            forearm: add(world, forearm),
            hand: add(world, hand),
            thigh: add(world, thigh),
            shin: add(world, shin),
            foot: add(world, foot),
            belt: add(world, belt),
            kite: add(world, kite),
            kite_face: add(world, kite_face),
            round: add(world, round),
            round_face: add(world, round_face),
            round_boss: add(world, round_boss),
            quiver: add(world, quiver),
            weapons,
        }
    }
}

/// How a class dresses.
#[derive(Clone, Copy)]
struct Dress {
    helm: Helm,
    coat: Vec3,
    cross: Option<Vec3>,
    lamellar: bool,
    mail_arms: bool,
    mail_legs: bool,
    turban: Option<Vec3>,
    trousers: Vec3,
}

#[derive(Clone, Copy, PartialEq)]
enum Helm {
    Great,
    Nasal,
    Kettle,
    Spike,
    Turban,
}

fn lin(r: u8, g: u8, b: u8) -> Vec3 {
    srgb(r, g, b).truncate()
}

fn dress(class: Class, look: u32) -> Dress {
    let pick = |opts: &[Vec3]| opts[(look as usize >> 3) % opts.len()];
    match class {
        Class::Knight | Class::Templar => Dress {
            helm: if look.is_multiple_of(3) {
                Helm::Nasal
            } else {
                Helm::Great
            },
            coat: pick(&[lin(232, 228, 214), lin(222, 216, 200), lin(236, 232, 222)]),
            cross: Some(lin(170, 20, 18)),
            lamellar: false,
            mail_arms: true,
            mail_legs: true,
            turban: None,
            trousers: lin(60, 50, 40),
        },
        Class::Sergeant => Dress {
            helm: Helm::Nasal,
            coat: pick(&[
                lin(70, 60, 50),
                lin(40, 50, 90),
                lin(110, 40, 30),
                lin(60, 80, 50),
                lin(120, 100, 70),
            ]),
            cross: Some(lin(190, 30, 25)),
            lamellar: false,
            mail_arms: true,
            mail_legs: false,
            turban: None,
            trousers: lin(80, 70, 55),
        },
        Class::Crossbowman => Dress {
            helm: Helm::Kettle,
            coat: pick(&[lin(170, 150, 110), lin(150, 130, 95), lin(120, 95, 70)]),
            cross: Some(lin(170, 25, 20)),
            lamellar: false,
            mail_arms: false,
            mail_legs: false,
            turban: None,
            trousers: lin(90, 75, 60),
        },
        Class::Hospitaller => Dress {
            helm: Helm::Great,
            coat: lin(22, 20, 20),
            cross: Some(lin(235, 232, 225)),
            lamellar: false,
            mail_arms: true,
            mail_legs: true,
            turban: None,
            trousers: lin(30, 30, 30),
        },
        Class::Mamluk => Dress {
            helm: Helm::Spike,
            coat: pick(&[
                lin(150, 30, 25),
                lin(190, 140, 40),
                lin(30, 70, 110),
                lin(30, 90, 50),
            ]),
            cross: None,
            lamellar: true,
            mail_arms: true,
            mail_legs: false,
            turban: Some(lin(235, 230, 215)),
            trousers: lin(150, 120, 80),
        },
        Class::Spearman => Dress {
            helm: Helm::Turban,
            coat: pick(&[
                lin(200, 170, 90),
                lin(60, 110, 60),
                lin(170, 80, 40),
                lin(210, 200, 170),
            ]),
            cross: None,
            lamellar: false,
            mail_arms: false,
            mail_legs: false,
            turban: Some(pick(&[
                lin(240, 238, 228),
                lin(40, 90, 60),
                lin(200, 60, 40),
            ])),
            trousers: lin(200, 190, 160),
        },
        Class::Archer | Class::HorseArcher | Class::CamelArcher => Dress {
            helm: Helm::Turban,
            coat: pick(&[
                lin(230, 225, 205),
                lin(60, 80, 130),
                lin(160, 130, 80),
                lin(40, 110, 90),
            ]),
            cross: None,
            lamellar: false,
            mail_arms: false,
            mail_legs: false,
            turban: Some(pick(&[lin(240, 238, 228), lin(220, 200, 120)])),
            trousers: lin(190, 180, 150),
        },
        Class::Ghulam => Dress {
            helm: Helm::Spike,
            coat: pick(&[lin(25, 60, 35), lin(20, 20, 25), lin(90, 25, 25)]),
            cross: None,
            lamellar: true,
            mail_arms: true,
            mail_legs: true,
            turban: Some(lin(30, 80, 45)),
            trousers: lin(60, 55, 50),
        },
    }
}

/// The skeleton of one posed soldier, world space.
pub struct Pose {
    pub chest: Mat4,
    pub head: Mat4,
    pub shoulders: [Vec3; 2],
    pub elbows: [Vec3; 2],
    pub hands: [Vec3; 2],
    pub hips: [Vec3; 2],
    pub knees: [Vec3; 2],
    pub feet: [Vec3; 2],
    pub yaw: f32,
    /// The weapon: hilt and point.
    pub weapon: (Vec3, Vec3),
    /// The shield's frame (its face toward local +Z).
    pub shield: Mat4,
    /// A missile weapon's frame and draw (bow: string pull 0..1).
    pub bow: Option<(Mat4, f32)>,
    pub crossbow: Option<Mat4>,
}

/// Two-bone IK: the middle joint for a chain from `a` reaching `target` with lengths `l1`,
/// `l2`, bending toward `pole`.
pub fn two_bone(a: Vec3, target: Vec3, l1: f32, l2: f32, pole: Vec3) -> (Vec3, Vec3) {
    let to = target - a;
    let dist = to.length().clamp(0.01, l1 + l2 - 0.001);
    let dir = to.normalize_or(Vec3::NEG_Y);
    let end = a + dir * dist;
    // Law of cosines.
    let x = (l1 * l1 - l2 * l2 + dist * dist) / (2.0 * dist);
    let h = (l1 * l1 - x * x).max(0.0).sqrt();
    let side = (pole - dir * pole.dot(dir)).normalize_or(Vec3::X);
    (a + dir * x + side * h, end)
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Inputs for posing.
pub struct PoseInput {
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub vel: Vec3,
    pub gait: f32,
    pub action: Action,
    pub class: Class,
    pub wield: Wield,
    pub hurt_t: f32,
    pub grounded: bool,
    /// Seconds since death, for corpses.
    pub dead_for: Option<(f32, Vec3)>,
}

impl PoseInput {
    pub fn of(s: &Soldier, alpha: f32) -> Self {
        let pos = s.prev_pos.lerp(s.pos, alpha);
        let mut dyaw = s.yaw - s.prev_yaw;
        if dyaw > std::f32::consts::PI {
            dyaw -= std::f32::consts::TAU;
        }
        if dyaw < -std::f32::consts::PI {
            dyaw += std::f32::consts::TAU;
        }
        Self {
            pos,
            yaw: s.prev_yaw + dyaw * alpha,
            pitch: s.pitch,
            vel: s.vel,
            gait: s.gait,
            action: s.action,
            class: s.class,
            wield: s.wield,
            hurt_t: s.hurt_t,
            grounded: s.grounded,
            dead_for: None,
        }
    }

    pub fn corpse(c: &Corpse, now: f32) -> Self {
        Self {
            pos: c.pos,
            yaw: c.yaw,
            pitch: 0.0,
            vel: Vec3::ZERO,
            gait: 0.0,
            action: Action::Idle,
            class: c.class,
            wield: Wield::Melee,
            hurt_t: 10.0,
            grounded: true,
            dead_for: Some((now - c.died_at, c.fall)),
        }
    }
}

pub fn pose(p: &PoseInput) -> Pose {
    let info = class_info(p.class);
    let stats = melee_stats(info.melee);
    let rot = Quat::from_rotation_y(p.yaw);
    let fwd = rot * Vec3::NEG_Z;
    let right = rot * Vec3::X;
    let local_vel = rot.inverse() * Vec3::new(p.vel.x, 0.0, p.vel.z);
    let speed = local_vel.length();
    let stride = (speed / 3.2).min(1.6);
    let phase = p.gait * std::f32::consts::TAU;
    // The body as a whole: upright, or falling to the ground when dead.
    let mut root = Mat4::from_rotation_translation(rot, p.pos);
    let mut limp = 0.0;
    if let Some((t, fall)) = p.dead_for {
        // Fall away from the blow: rotate about the horizontal axis across the fall.
        let k = ease((t / 0.75).min(1.0));
        let bounce = if t > 0.75 {
            0.0
        } else {
            (t / 0.75 * std::f32::consts::PI).sin() * 0.05
        };
        let axis = Vec3::Y.cross(fall).normalize_or(Vec3::X);
        let tip = Quat::from_axis_angle(axis, k * 1.48);
        root = Mat4::from_translation(p.pos + Vec3::Y * (0.12 * k + bounce))
            * Mat4::from_quat(tip)
            * Mat4::from_quat(rot);
        limp = k;
    }
    let local = |v: Vec3| root.transform_point3(v);
    let ldir = |v: Vec3| root.transform_vector3(v);

    // Torso lean and turn with the blow.
    let mut twist = 0.0f32;
    let mut lean = (speed / 6.0).min(0.25);
    match p.action {
        Action::Ready { dir, t } => {
            let k = ease(t / stats.windup);
            match dir {
                AttackDir::Right => twist = -0.45 * k,
                AttackDir::Left => twist = 0.35 * k,
                AttackDir::Overhead => lean -= 0.15 * k,
                AttackDir::Thrust => twist = -0.25 * k,
            }
        }
        Action::Swing { dir, t, .. } => {
            let u = ease(t / stats.swing);
            match dir {
                AttackDir::Right => twist = -0.45 + 0.85 * u,
                AttackDir::Left => twist = 0.35 - 0.75 * u,
                AttackDir::Overhead => lean += -0.15 + 0.4 * u,
                AttackDir::Thrust => {
                    twist = -0.25 + 0.4 * u;
                    lean += 0.2 * u;
                }
            }
        }
        Action::Stagger { t, dur } => lean -= 0.3 * (1.0 - t / dur),
        _ => {}
    }
    if p.hurt_t < 0.25 {
        lean -= 0.2 * (1.0 - p.hurt_t / 0.25);
    }
    let bob = if p.dead_for.is_none() {
        -(phase.sin().abs()) * 0.035 * stride.min(1.0)
    } else {
        0.0
    };
    let pelvis = Vec3::new(0.0, 0.93 + bob, 0.0);
    let chest_rot = Quat::from_rotation_y(twist) * Quat::from_rotation_x(-lean);
    let chest =
        root * Mat4::from_rotation_translation(chest_rot, pelvis) * Mat4::from_translation(-pelvis);
    let chest_pt = |v: Vec3| chest.transform_point3(v);
    let head = chest
        * Mat4::from_translation(Vec3::new(0.0, 1.62, 0.0))
        * Mat4::from_quat(
            Quat::from_rotation_y(-twist * 0.6)
                * Quat::from_rotation_x(if p.dead_for.is_some() {
                    0.0
                } else {
                    p.pitch * 0.6
                }),
        );
    let shoulders = [
        chest_pt(Vec3::new(-0.2, 1.42, 0.0)),
        chest_pt(Vec3::new(0.2, 1.42, 0.0)),
    ];

    // Legs: feet step along the local velocity.
    let mut feet = [Vec3::ZERO; 2];
    let mut knees = [Vec3::ZERO; 2];
    let hips = [
        local(Vec3::new(-0.1, pelvis.y, 0.0)),
        local(Vec3::new(0.1, pelvis.y, 0.0)),
    ];
    let move_dir = if speed > 0.1 {
        local_vel / speed
    } else {
        Vec3::NEG_Z
    };
    for side in 0..2 {
        let ph = phase + side as f32 * std::f32::consts::PI;
        let swing = ph.sin() * 0.36 * stride;
        let lift = ph.cos().max(0.0) * 0.16 * stride.min(1.0);
        let x = if side == 0 { -0.11 } else { 0.11 };
        let mut foot = Vec3::new(x, 0.0 + lift, 0.0) + move_dir * swing;
        if !p.grounded && p.dead_for.is_none() {
            foot.y += 0.25;
            foot.z -= 0.1 * if side == 0 { 1.0 } else { -1.0 };
        }
        if side == 1
            && let Action::Kick { t, .. } = p.action
        {
            let k = (t / 0.2).min(1.0) * (1.0 - ((t - 0.3) / 0.2).clamp(0.0, 1.0));
            foot = foot.lerp(Vec3::new(0.1, 0.55, -0.6), k);
        }
        if limp > 0.0 {
            foot = foot.lerp(Vec3::new(x * 2.2, 0.0, 0.05 * side as f32), limp);
        }
        let target = local(foot);
        let pole = ldir(Vec3::new(0.0, 0.0, -1.0));
        let (knee, end) = two_bone(hips[side], target, THIGH, SHIN, pole);
        knees[side] = knee;
        feet[side] = end;
    }

    // Arms.
    let reach = stats.reach;
    let two_handed = stats.two_handed;
    let shield = info.shield.is_some() && p.wield == Wield::Melee && !two_handed;
    let rest_hand = Vec3::new(0.24, 1.02, -0.22);
    let rest_dir = Vec3::new(0.05, 0.55, -1.0).normalize();
    let (mut hand_r, mut wdir) = (rest_hand, rest_dir);
    let spear = info.melee == MeleeWeapon::Spear;
    if spear {
        hand_r = Vec3::new(0.24, 1.08, 0.05);
        wdir = Vec3::new(-0.02, 0.12, -1.0).normalize();
    }
    let mut bow = None;
    let mut crossbow = None;
    let mut hand_l = Vec3::new(-0.27, 1.08, -0.18);
    let mut shield_out = 0.0f32;
    match p.action {
        Action::Ready { dir, t } => {
            let (h, pt) = blade(dir, BladePhase::Ready((t / stats.windup).min(1.0)), reach);
            hand_r = h;
            wdir = (pt - h).normalize();
        }
        Action::Swing { dir, t, .. } => {
            let (h, pt) = blade(dir, BladePhase::Swing((t / stats.swing).min(1.0)), reach);
            hand_r = h;
            wdir = (pt - h).normalize();
        }
        Action::Recover {
            t,
            dur,
            dir,
            bounced,
        } => {
            let (h, pt) = blade(
                dir,
                BladePhase::Swing(if bounced { 0.4 } else { 1.0 }),
                reach,
            );
            let k = ease(t / dur);
            hand_r = h.lerp(hand_r, k);
            wdir = (pt - h).normalize().lerp(wdir, k).normalize();
        }
        Action::Block { dir, t } => {
            let k = ease(t / 0.12);
            if shield {
                shield_out = k;
            } else {
                let (h, d) = match dir {
                    AttackDir::Overhead => {
                        (Vec3::new(0.22, 1.72, -0.38), Vec3::new(-1.0, 0.15, 0.0))
                    }
                    AttackDir::Left => (Vec3::new(-0.1, 1.3, -0.42), Vec3::new(-0.25, 1.0, -0.1)),
                    AttackDir::Right => (Vec3::new(0.32, 1.3, -0.38), Vec3::new(0.2, 1.0, -0.1)),
                    AttackDir::Thrust => (Vec3::new(0.12, 1.2, -0.42), Vec3::new(-0.3, -0.6, -0.5)),
                };
                hand_r = hand_r.lerp(h, k);
                wdir = wdir.lerp(d.normalize(), k).normalize();
            }
        }
        Action::Stagger { t, dur } => {
            let k = 1.0 - t / dur;
            hand_r = hand_r.lerp(Vec3::new(0.35, 1.25, 0.1), k * 0.6);
        }
        _ => {}
    }
    if p.wield == Wield::Ranged {
        match info.ranged {
            Some(RangedWeapon::CompositeBow) => {
                let (draw, aiming) = match p.action {
                    Action::Aim { t } => ((t / 0.75).min(1.0), 1.0),
                    Action::Reload { t, dur } => (0.0, 1.0 - (t / dur).min(1.0) * 0.5),
                    _ => (0.0, 0.0),
                };
                let up = Vec3::Y;
                let aim_pitch = p.pitch * aiming;
                let look = Vec3::new(0.0, aim_pitch.sin(), -aim_pitch.cos());
                let held = Vec3::new(-0.12, 1.45, 0.0) + look * 0.62;
                let lowered = Vec3::new(-0.3, 1.05, -0.2);
                hand_l = lowered.lerp(held, ease(aiming.max(draw)));
                let string = hand_l - look * (0.12 + 0.5 * draw) + Vec3::new(0.12, 0.0, 0.0) * draw;
                hand_r = if aiming > 0.0 {
                    string
                } else {
                    Vec3::new(0.25, 1.0, -0.1)
                };
                let bow_rot =
                    Quat::from_rotation_arc(Vec3::NEG_Z, look) * Quat::from_rotation_z(0.15);
                let frame = Mat4::from_rotation_translation(bow_rot, hand_l);
                let _ = up;
                bow = Some((frame, draw));
                wdir = Vec3::new(0.0, -1.0, 0.0);
            }
            Some(RangedWeapon::Crossbow) => {
                let aiming = match p.action {
                    Action::Aim { t } => (t / 0.3).min(1.0),
                    _ => 0.0,
                };
                let reloading = matches!(p.action, Action::Reload { .. });
                let aim_pitch = p.pitch * aiming;
                let look = Vec3::new(0.0, aim_pitch.sin(), -aim_pitch.cos());
                let shoulder_pos = Vec3::new(0.12, 1.52, -0.05);
                let hip_pos = Vec3::new(0.15, 1.1, -0.15);
                let (base, d) = if reloading {
                    (
                        Vec3::new(0.1, 0.75, -0.35),
                        Vec3::new(0.0, -0.9, -0.3).normalize(),
                    )
                } else {
                    (
                        hip_pos.lerp(shoulder_pos, aiming),
                        Vec3::new(0.0, 0.15, -1.0)
                            .normalize()
                            .lerp(look, aiming)
                            .normalize(),
                    )
                };
                let frame =
                    Mat4::from_rotation_translation(Quat::from_rotation_arc(Vec3::NEG_Z, d), base);
                hand_r = frame.transform_point3(Vec3::new(0.0, -0.05, 0.12));
                hand_l = frame.transform_point3(Vec3::new(0.0, -0.03, -0.25));
                crossbow = Some(frame);
                wdir = Vec3::new(0.0, -1.0, 0.0);
            }
            None => {}
        }
    }
    if two_handed && p.wield == Wield::Melee {
        hand_l = hand_r - wdir * 0.14 + Vec3::new(-0.02, 0.0, 0.0);
    } else if shield {
        let block = Vec3::new(-0.08, 1.38, -0.42);
        hand_l = hand_l.lerp(block, shield_out);
    }
    if limp > 0.0 {
        hand_r = hand_r.lerp(Vec3::new(0.55, 1.3, 0.1), limp);
        hand_l = hand_l.lerp(Vec3::new(-0.55, 1.3, 0.1), limp);
    }
    // Hands in the body frame (positions above are root-relative, before the torso's twist).
    let hands_w = [local(hand_l), local(hand_r)];
    let mut elbows = [Vec3::ZERO; 2];
    let mut hands = [Vec3::ZERO; 2];
    for side in 0..2 {
        let s = if side == 0 { -1.0 } else { 1.0 };
        let pole = ldir(Vec3::new(s * 0.6, -0.6, 0.4));
        let (e, h) = two_bone(shoulders[side], hands_w[side], UPPER_ARM, FOREARM, pole);
        elbows[side] = e;
        hands[side] = h;
    }
    let wdir_w = ldir(wdir).normalize_or(fwd);
    let weapon = (hands[1], hands[1] + wdir_w * reach);
    // The shield rides the left forearm, its face turned out.
    let face_rest = ldir(Vec3::new(-0.75, 0.0, -0.65).normalize());
    let face_block = ldir(Vec3::new(-0.05, 0.1, -1.0).normalize());
    let face = face_rest.lerp(face_block, shield_out).normalize_or(fwd);
    let shield_rot = Quat::from_rotation_arc(Vec3::Z, face);
    // Keep the shield's top up.
    let up_now = shield_rot * Vec3::Y;
    let roll = {
        let want = (Vec3::Y - face * Vec3::Y.dot(face)).normalize_or(Vec3::Y);
        let angle = up_now.cross(want).dot(face).atan2(up_now.dot(want));
        Quat::from_axis_angle(face, angle)
    };
    let shield_frame = Mat4::from_rotation_translation(
        roll * shield_rot,
        hands[0] + face * 0.06 + ldir(Vec3::Y) * 0.05,
    );
    let _ = right;
    Pose {
        chest,
        head,
        shoulders,
        elbows,
        hands,
        hips,
        knees,
        feet,
        yaw: p.yaw,
        weapon,
        shield: shield_frame,
        bow: bow.map(|(f, d)| (root * f, d)),
        crossbow: crossbow.map(|f| root * f),
    }
}

fn inst(mesh: MeshId, material: MaterialId, m: Mat4, tint: Vec3, shadow: bool) -> Instance {
    Instance {
        mesh,
        material,
        world_from_local: m,
        skin: None,
        shadow: if shadow {
            ShadowCasting::ALL
        } else {
            ShadowCasting::NONE
        },
        appearance: Appearance { tint, fade: 1.0 },
        previous_world_from_local: None,
    }
}

/// Which parts to emit.
#[derive(Clone, Copy, PartialEq)]
pub enum Detail {
    /// Everything.
    Full,
    /// Far away: no hands, feet, beards or slits.
    Far,
    /// The player's own body in first person: arms, weapon and shield only.
    FirstPerson,
}

pub fn emit(
    out: &mut Vec<Instance>,
    meshes: &Meshes,
    mats: &Materials,
    pose: &Pose,
    class: Class,
    team: Team,
    look: u32,
    wield: Wield,
    detail: Detail,
    shadows: bool,
) {
    let d = dress(class, look);
    let info = class_info(class);
    let w = &meshes.weapons;
    let one = Vec3::ONE;
    let fp = detail == Detail::FirstPerson;
    let near = detail == Detail::Full;
    let skin_tone = match team {
        Team::Crusaders => [
            Vec3::new(1.05, 0.95, 0.9),
            Vec3::new(0.95, 0.85, 0.78),
            Vec3::new(1.1, 1.0, 0.95),
        ][(look % 3) as usize],
        Team::Saracens => [
            Vec3::new(0.85, 0.72, 0.62),
            Vec3::new(0.7, 0.58, 0.48),
            Vec3::new(0.95, 0.82, 0.7),
        ][(look % 3) as usize],
    };
    if !fp {
        // Torso.
        if d.lamellar {
            out.push(inst(
                meshes.surcoat,
                mats.cloth,
                pose.chest,
                d.coat,
                shadows,
            ));
            out.push(inst(
                meshes.lamellar,
                mats.plate,
                pose.chest,
                Vec3::new(0.9, 0.85, 0.8),
                false,
            ));
        } else {
            out.push(inst(meshes.torso, mats.mail, pose.chest, one, false));
            out.push(inst(
                meshes.surcoat,
                mats.cloth,
                pose.chest,
                d.coat,
                shadows,
            ));
        }
        out.push(inst(meshes.belt, mats.leather, pose.chest, one, false));
        if let Some(c) = d.cross
            && near
        {
            out.push(inst(meshes.cross, mats.cloth, pose.chest, c, false));
        }
        // Head and helmet.
        out.push(inst(meshes.head, mats.skin, pose.head, skin_tone, shadows));
        if near && !look.is_multiple_of(4) {
            out.push(inst(
                meshes.beard,
                mats.cloth,
                pose.head,
                Vec3::splat(0.05 + (look % 5) as f32 * 0.03),
                false,
            ));
        }
        match d.helm {
            Helm::Great => {
                out.push(inst(meshes.great_helm, mats.plate, pose.head, one, shadows));
                if near {
                    out.push(inst(
                        meshes.great_helm_slit,
                        mats.dark,
                        pose.head,
                        one,
                        false,
                    ));
                }
            }
            Helm::Nasal => {
                out.push(inst(meshes.coif, mats.mail, pose.head, one, false));
                out.push(inst(meshes.nasal_helm, mats.plate, pose.head, one, shadows));
            }
            Helm::Kettle => {
                out.push(inst(
                    meshes.coif,
                    mats.cloth,
                    pose.head,
                    Vec3::new(0.7, 0.62, 0.5),
                    false,
                ));
                out.push(inst(
                    meshes.kettle_hat,
                    mats.plate,
                    pose.head,
                    Vec3::splat(0.8),
                    shadows,
                ));
            }
            Helm::Spike => {
                out.push(inst(meshes.aventail, mats.mail, pose.head, one, false));
                out.push(inst(
                    meshes.spike_helm,
                    mats.plate,
                    pose.head,
                    Vec3::new(0.95, 0.9, 0.8),
                    shadows,
                ));
                if let Some(t) = d.turban {
                    out.push(inst(
                        meshes.turban,
                        mats.cloth,
                        pose.head * Mat4::from_scale(Vec3::new(1.0, 0.5, 1.0)),
                        t,
                        false,
                    ));
                }
            }
            Helm::Turban => {
                out.push(inst(
                    meshes.turban,
                    mats.cloth,
                    pose.head,
                    d.turban.unwrap_or(one),
                    shadows,
                ));
            }
        }
        // Legs.
        for s in 0..2 {
            let leg_mat = if d.mail_legs { mats.mail } else { mats.cloth };
            let leg_tint = if d.mail_legs { one } else { d.trousers };
            out.push(inst(
                meshes.thigh,
                leg_mat,
                along(pose.hips[s], pose.knees[s]),
                leg_tint,
                shadows,
            ));
            out.push(inst(
                meshes.shin,
                mats.leather,
                along(pose.knees[s], pose.feet[s]),
                Vec3::splat(1.2),
                shadows,
            ));
            if near {
                let foot =
                    Mat4::from_rotation_translation(Quat::from_rotation_y(pose.yaw), pose.feet[s]);
                out.push(inst(meshes.foot, mats.leather, foot, one, false));
            }
        }
        // Quiver on the back.
        if info.ranged.is_some() {
            let q = pose.chest
                * Mat4::from_rotation_translation(
                    Quat::from_rotation_z(0.35),
                    Vec3::new(0.12, 0.85, 0.17),
                );
            out.push(inst(
                meshes.quiver,
                mats.leather,
                q,
                Vec3::splat(2.0),
                false,
            ));
        }
    }
    // Arms.
    for s in 0..2 {
        let arm_mat = if d.mail_arms { mats.mail } else { mats.cloth };
        let arm_tint = if d.mail_arms { one } else { d.coat };
        out.push(inst(
            meshes.upper_arm,
            arm_mat,
            along(pose.shoulders[s], pose.elbows[s]),
            arm_tint,
            shadows && !fp,
        ));
        out.push(inst(
            meshes.forearm,
            arm_mat,
            along(pose.elbows[s], pose.hands[s]),
            arm_tint,
            shadows && !fp,
        ));
        if near || fp {
            let dir = (pose.hands[s] - pose.elbows[s]).normalize_or(Vec3::NEG_Y);
            let hm = Mat4::from_rotation_translation(
                Quat::from_rotation_arc(Vec3::Y, dir),
                pose.hands[s],
            );
            out.push(inst(meshes.hand, mats.leather, hm, Vec3::splat(1.3), false));
        }
    }
    // Weapon.
    let (hilt, point) = pose.weapon;
    let wdir = (point - hilt).normalize_or(Vec3::Y);
    // Blades lie flat across the swing: their face's normal is the swing plane's normal.
    let flat = Quat::from_rotation_arc(Vec3::Y, wdir);
    let at = |off: f32| Mat4::from_rotation_translation(flat, hilt + wdir * off);
    if wield == Wield::Melee || info.ranged.is_none() {
        match info.melee {
            MeleeWeapon::ArmingSword => {
                out.push(inst(w.sword_blade, mats.steel, at(0.03), one, shadows));
                out.push(inst(w.sword_hilt, mats.steel, at(0.03), one, false));
            }
            MeleeWeapon::Falchion => {
                out.push(inst(w.falchion_blade, mats.steel, at(0.03), one, shadows));
                out.push(inst(
                    w.sword_hilt,
                    mats.steel,
                    at(0.03),
                    Vec3::new(0.7, 0.6, 0.5),
                    false,
                ));
            }
            MeleeWeapon::Sabre => {
                out.push(inst(w.sabre_blade, mats.steel, at(0.03), one, shadows));
                out.push(inst(w.sword_hilt, mats.brass, at(0.03), one, false));
            }
            MeleeWeapon::GreatSword => {
                out.push(inst(w.great_blade, mats.steel, at(0.1), one, shadows));
                out.push(inst(w.great_hilt, mats.steel, at(0.1), one, false));
            }
            MeleeWeapon::Dagger => {
                out.push(inst(w.dagger_blade, mats.steel, at(0.02), one, false));
                out.push(inst(
                    w.sword_hilt,
                    mats.steel,
                    at(0.02) * Mat4::from_scale(Vec3::splat(0.6)),
                    one,
                    false,
                ));
            }
            MeleeWeapon::Spear | MeleeWeapon::Lance => {
                out.push(inst(w.spear_shaft, mats.shaft, at(-0.55), one, shadows));
                out.push(inst(w.spear_head, mats.steel, at(1.75), one, false));
            }
            MeleeWeapon::Mace => {
                out.push(inst(w.mace_shaft, mats.shaft, at(-0.1), one, shadows));
                out.push(inst(w.mace_head, mats.steel, at(0.5), one, false));
            }
            MeleeWeapon::BeardedAxe => {
                out.push(inst(w.axe_haft, mats.shaft, at(-0.12), one, shadows));
                out.push(inst(w.axe_head, mats.steel, at(0.95), one, false));
            }
        }
    }
    if let Some((frame, draw)) = pose.bow {
        out.push(inst(
            w.bow,
            mats.shaft,
            frame,
            Vec3::new(1.4, 1.1, 0.8),
            shadows && !fp,
        ));
        // The string, pulled back by the draw.
        let top = frame.transform_point3(Vec3::new(0.0, 0.62, 0.06));
        let bottom = frame.transform_point3(Vec3::new(0.0, -0.62, 0.06));
        let nock = pose.hands[1];
        let mid = if draw > 0.01 {
            nock
        } else {
            (top + bottom) * 0.5
        };
        out.push(inst(
            w.string,
            mats.cloth,
            along(top, mid) * Mat4::from_scale(Vec3::new(1.0, (mid - top).length(), 1.0)),
            Vec3::splat(0.9),
            false,
        ));
        out.push(inst(
            w.string,
            mats.cloth,
            along(mid, bottom) * Mat4::from_scale(Vec3::new(1.0, (bottom - mid).length(), 1.0)),
            Vec3::splat(0.9),
            false,
        ));
        if draw > 0.01 {
            let dir = (frame.transform_point3(Vec3::new(0.0, 0.0, -0.05)) - nock)
                .normalize_or(Vec3::NEG_Z);
            arrow(out, meshes, mats, nock - dir * 0.05, dir);
        }
    }
    if let Some(frame) = pose.crossbow {
        out.push(inst(
            w.crossbow_stock,
            mats.shaft,
            frame,
            one,
            shadows && !fp,
        ));
        out.push(inst(
            w.crossbow_prod,
            mats.steel,
            frame,
            Vec3::splat(0.6),
            false,
        ));
    }
    // Shield.
    if info.shield.is_some() && (wield == Wield::Melee || info.ranged.is_none()) {
        // Planks and rim in wood, the face in the soldier's painted arms.
        let wood = Vec3::new(0.42, 0.3, 0.2);
        match info.shield {
            Some(ShieldKind::Kite) => {
                out.push(inst(meshes.kite, mats.cloth, pose.shield, wood, shadows));
                out.push(inst(
                    meshes.kite_face,
                    mats.arms.kite(class, look),
                    pose.shield,
                    one,
                    false,
                ));
            }
            Some(ShieldKind::Round) => {
                out.push(inst(meshes.round, mats.cloth, pose.shield, wood, shadows));
                out.push(inst(
                    meshes.round_face,
                    mats.arms.round(look),
                    pose.shield,
                    one,
                    false,
                ));
                out.push(inst(meshes.round_boss, mats.brass, pose.shield, one, false));
            }
            None => {}
        }
    }
}

/// An arrow from `tail` along `dir` (stuck or flying).
pub fn arrow(out: &mut Vec<Instance>, meshes: &Meshes, mats: &Materials, tail: Vec3, dir: Vec3) {
    let w = &meshes.weapons;
    let rot = Quat::from_rotation_arc(Vec3::Y, dir.normalize_or(Vec3::Y));
    out.push(inst(
        w.arrow_shaft,
        mats.shaft,
        Mat4::from_rotation_translation(rot, tail),
        Vec3::new(1.6, 1.4, 1.2),
        false,
    ));
    out.push(inst(
        w.arrow_head,
        mats.steel,
        Mat4::from_rotation_translation(rot, tail + dir * 0.78),
        Vec3::ONE,
        false,
    ));
    out.push(inst(
        w.fletching,
        mats.cloth,
        Mat4::from_rotation_translation(rot, tail),
        Vec3::splat(0.9),
        false,
    ));
}
