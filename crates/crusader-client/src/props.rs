//! Procedural models of the battlefield's props: olive, palm, cypress, oak and acacia trees,
//! scrub, rocks, camp goods, wells, braziers, banners and siege engines. Each is a few parts,
//! one mesh per material, built once per battle and placed by many instances.

use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use render_engine::mesh::MeshData;
use render_engine::world::MaterialId;
use render_engine::world::{MeshId, World};

use crusader_sim::layout::PropKind;
use crusader_sim::maps::Biome;

use crate::content::Materials;
use crate::mesh::{Builder, along, cone, cuboid, lathe, limb, rock, srgb};

pub struct Part {
    pub mesh: MeshId,
    pub material: MaterialId,
    /// Whether it casts shadows (small scrub does not need to).
    pub shadow: bool,
    /// Dyed cloth (a stall's awning stripes): each prop tints it its own colour.
    pub dyed: bool,
}

pub struct Model {
    pub parts: Vec<Part>,
}

fn add(world: &mut World, mesh: Builder, material: MaterialId, shadow: bool) -> Option<Part> {
    if mesh.is_empty() {
        return None;
    }
    Some(Part {
        mesh: world.add_mesh(&mesh.build()),
        material,
        shadow,
        dyed: false,
    })
}

/// A sloping awning `w` wide from `front` down to `back` (local points on its centre line),
/// sagging a little, in `stripes` stripes across: the odd ones into `dyed`, the even ones
/// into `plain`; a scalloped valance hangs from the front edge.
fn awning(
    front: Vec3,
    back: Vec3,
    w: f32,
    stripes: usize,
    dyed: &mut Builder,
    plain: &mut Builder,
) {
    let rows = 6;
    let at = |u: f32, v: f32| {
        let p = front.lerp(back, v) + Vec3::X * (u - 0.5) * w;
        p - Vec3::Y * (0.12 * (std::f32::consts::PI * v).sin())
    };
    let n = (back - front).cross(Vec3::X).normalize_or(Vec3::Y);
    let n = if n.y < 0.0 { -n } else { n };
    for s in 0..stripes {
        let out = if s % 2 == 1 { &mut *dyed } else { &mut *plain };
        let (u0, u1) = (s as f32 / stripes as f32, (s + 1) as f32 / stripes as f32);
        for r in 0..rows {
            let (v0, v1) = (r as f32 / rows as f32, (r + 1) as f32 / rows as f32);
            let a = out.vertex(at(u0, v0), n, Vec2::new(u0, v0), Vec4::ONE);
            let b = out.vertex(at(u1, v0), n, Vec2::new(u1, v0), Vec4::ONE);
            let c = out.vertex(at(u1, v1), n, Vec2::new(u1, v1), Vec4::ONE);
            let d = out.vertex(at(u0, v1), n, Vec2::new(u0, v1), Vec4::ONE);
            out.quad(a, b, c, d);
        }
        // The valance: a flap with a scalloped hem.
        let fwd = (front - back).with_y(0.0).normalize_or(Vec3::Z);
        let top0 = at(u0, 0.0);
        let top1 = at(u1, 0.0);
        let mid = (top0 + top1) / 2.0 - Vec3::Y * 0.34;
        let a = out.vertex(top0, fwd, Vec2::ZERO, Vec4::ONE);
        let b = out.vertex(top1, fwd, Vec2::X, Vec4::ONE);
        let c = out.vertex(top1 - Vec3::Y * 0.22, fwd, Vec2::ONE, Vec4::ONE);
        let d = out.vertex(mid, fwd, Vec2::Y, Vec4::ONE);
        let e = out.vertex(top0 - Vec3::Y * 0.22, fwd, Vec2::Y, Vec4::ONE);
        out.tri(a, e, d);
        out.tri(a, d, b);
        out.tri(b, d, c);
    }
}

/// Standing grain on an 8 × 6 m patch: rows of serrated ridges, gold over darker stalks.
fn crops(biome: Biome) -> Builder {
    let (ear, stalk) = match biome {
        Biome::Green => (srgb(170, 160, 82), srgb(88, 96, 48)),
        Biome::Coastal => (srgb(206, 178, 96), srgb(110, 96, 54)),
        Biome::Arid | Biome::Desert => (srgb(226, 196, 120), srgb(120, 98, 58)),
    };
    let mut b = Builder::new();
    // Ploughed earth under the rows, dark between the pale straw.
    let soil = srgb(92, 66, 44);
    let up = Vec3::Y;
    let a = b.vertex(Vec3::new(-4.1, 0.17, -3.1), up, Vec2::ZERO, soil);
    let c = b.vertex(Vec3::new(4.1, 0.17, -3.1), up, Vec2::X, soil);
    let d = b.vertex(Vec3::new(4.1, 0.17, 3.1), up, Vec2::ONE, soil);
    let e = b.vertex(Vec3::new(-4.1, 0.17, 3.1), up, Vec2::Y, soil);
    b.quad(a, e, d, c);
    let rows = 10;
    let segs = 32;
    for r in 0..rows {
        let z = -3.0 + (r as f32 + 0.5) * 6.0 / rows as f32;
        for s in 0..segs {
            let x0 = -4.0 + s as f32 * 8.0 / segs as f32;
            let x1 = x0 + 8.0 / segs as f32;
            let hash = |k: u32| {
                let mut h = (r as u32 * 977 + k).wrapping_mul(0x9E37_79B1);
                h ^= h >> 15;
                (h % 1000) as f32 / 1000.0
            };
            let h0 = 0.62 + 0.3 * hash(s as u32);
            let h1 = 0.62 + 0.3 * hash(s as u32 + 1);
            let tint = 0.88 + 0.2 * hash(s as u32 * 3 + 7);
            for side in [-1.0f32, 1.0] {
                let n = Vec3::new(0.0, 0.45, side).normalize();
                let base = side * 0.24;
                let a = b.vertex(Vec3::new(x0, 0.0, z + base), n, Vec2::ZERO, stalk);
                let bb = b.vertex(Vec3::new(x1, 0.0, z + base), n, Vec2::X, stalk);
                let c = b.vertex(Vec3::new(x1, h1, z + side * 0.04), n, Vec2::ONE, ear * tint);
                let d = b.vertex(Vec3::new(x0, h0, z + side * 0.04), n, Vec2::Y, ear * tint);
                if side > 0.0 {
                    b.quad(a, bb, c, d);
                } else {
                    b.quad(a, d, c, bb);
                }
            }
        }
    }
    b
}

/// A leafy blob: a displaced sphere with darker underside.
fn blob(radius: f32, squash: f32, seed: u32, color: Vec4) -> Builder {
    let mut b = rock(radius, seed, color);
    for k in 0..b.positions.len() {
        let p = b.positions[k];
        b.positions[k] = Vec3::new(p.x, p.y * squash, p.z);
        let shade = 0.65 + 0.35 * ((p.y / radius) * 0.5 + 0.5).clamp(0.0, 1.0);
        b.colors[k] *= Vec4::new(shade, shade, shade, 1.0);
    }
    b
}

fn trunk(base: f32, top: f32, height: f32, lean: Vec3, color: Vec4) -> Builder {
    let mut b = Builder::new();
    b.append(
        &limb(base, top, height, 7, color),
        along(Vec3::ZERO, lean.normalize_or(Vec3::Y) * height),
    );
    b
}

pub struct Foliage {
    pub leaf: Vec4,
    pub dry: Vec4,
    pub olive: Vec4,
    pub dark: Vec4,
}

pub fn foliage_palette(biome: Biome) -> Foliage {
    match biome {
        Biome::Arid | Biome::Desert => Foliage {
            leaf: srgb(98, 104, 58),
            dry: srgb(140, 122, 74),
            olive: srgb(112, 122, 92),
            dark: srgb(58, 70, 40),
        },
        Biome::Coastal => Foliage {
            leaf: srgb(70, 96, 46),
            dry: srgb(128, 120, 70),
            olive: srgb(104, 118, 86),
            dark: srgb(40, 62, 34),
        },
        Biome::Green => Foliage {
            leaf: srgb(62, 98, 40),
            dry: srgb(110, 118, 64),
            olive: srgb(98, 116, 82),
            dark: srgb(34, 60, 30),
        },
    }
}

pub fn build(world: &mut World, m: &Materials, kind: PropKind, biome: Biome) -> Model {
    let pal = foliage_palette(biome);
    let bark = srgb(150, 130, 110);
    let mut parts = Vec::new();
    let mut push = |p: Option<Part>| {
        if let Some(p) = p {
            parts.push(p);
        }
    };
    match kind {
        PropKind::Olive => {
            let mut wood = Builder::new();
            // A gnarled, split trunk.
            wood.append(
                &trunk(0.28, 0.2, 1.3, Vec3::new(0.15, 1.0, 0.05), bark),
                Mat4::IDENTITY,
            );
            wood.append(
                &trunk(0.16, 0.08, 1.4, Vec3::new(0.6, 1.0, 0.2), bark),
                Mat4::from_translation(Vec3::new(0.15, 1.2, 0.05)),
            );
            wood.append(
                &trunk(0.15, 0.07, 1.3, Vec3::new(-0.5, 1.0, -0.3), bark),
                Mat4::from_translation(Vec3::new(0.15, 1.2, 0.05)),
            );
            push(add(world, wood, m.bark, true));
            let mut leaves = Builder::new();
            for (k, (o, r)) in [
                (Vec3::new(0.0, 2.6, 0.0), 1.5),
                (Vec3::new(1.0, 2.3, 0.4), 1.1),
                (Vec3::new(-0.9, 2.4, -0.5), 1.15),
                (Vec3::new(0.2, 2.2, -1.0), 1.0),
                (Vec3::new(-0.3, 2.2, 1.0), 1.0),
            ]
            .into_iter()
            .enumerate()
            {
                leaves.append(
                    &blob(r, 0.62, 11 + k as u32, pal.olive),
                    Mat4::from_translation(o),
                );
            }
            push(add(world, leaves, m.foliage, true));
        }
        PropKind::Palm => {
            let mut wood = Builder::new();
            // A curved trunk of stacked segments.
            let mut p = Vec3::ZERO;
            let mut dir = Vec3::new(0.12, 1.0, 0.0).normalize();
            for k in 0..8 {
                let next = p + dir * 0.9;
                let r0 = 0.2 - k as f32 * 0.012;
                wood.append(
                    &limb(
                        r0,
                        r0 - 0.012,
                        0.9,
                        7,
                        bark * if k % 2 == 0 { 1.0 } else { 0.85 },
                    ),
                    along(p, next),
                );
                p = next;
                dir = (dir + Vec3::new(0.05, 0.0, 0.0)).normalize();
            }
            push(add(world, wood, m.bark, true));
            let mut fronds = Builder::new();
            // New leaves stand upright. Older leaves arch outwards and hang
            // below the crown, with paired leaflets along each central rib.
            for k in 0..22 {
                let age = k as f32 / 21.;
                let a = k as f32 * 2.399963;
                let out = Vec3::new(a.cos(), 0., a.sin());
                let side = Vec3::new(-a.sin(), 0., a.cos());
                let length = 1.1 + 2.25 * (age * 2.).min(1.) - 0.8 * age;
                let center = |t: f32| {
                    p + out * (length * t)
                        + Vec3::Y * (t * (3.25 - 2.65 * age) - t * t * (0.95 + 1.86 * age))
                };
                let dye = pal
                    .leaf
                    .lerp(srgb(158, 116, 53), ((age - 0.7) * 2.6).max(0.));
                for j in 0..14 {
                    let t = j as f32 / 14.;
                    let root = center(t);
                    let end = center(t + 1. / 14.);
                    let normal = side.cross(end - root).normalize_or(Vec3::Y);
                    let w = side * (0.058 - 0.04 * t);
                    let col = (dye * (0.64 + 0.65 * t)).with_w(1.);
                    let mut vertex = |at| fronds.vertex(at, normal, Vec2::ZERO, col);
                    let a = vertex(root - w);
                    let b = vertex(root + w);
                    let c = vertex(end + w);
                    let d = vertex(end - w);
                    fronds.quad(a, b, c, d);
                    if j == 0 {
                        continue;
                    }
                    let span = 0.15 + 0.37 * (t * std::f32::consts::PI).sin();
                    for sign in [-1., 1.] {
                        let tip = root
                            + (side * sign + out * (0.55 + t) - Vec3::Y * (0.45 + age * 0.52))
                                * span;
                        let mid = root.lerp(tip, 0.55) + Vec3::Y * 0.09;
                        let tip_color = (col * 1.35).with_w(1.);
                        let i = fronds.vertex(root, normal, Vec2::ZERO, col);
                        let j = fronds.vertex(end, normal, Vec2::ZERO, col);
                        let m = fronds.vertex(mid, normal, Vec2::ZERO, col);
                        let n =
                            fronds.vertex(mid + (end - root) * 0.84, normal, Vec2::ZERO, tip_color);
                        let v = fronds.vertex(tip, normal, Vec2::ZERO, tip_color);
                        if sign > 0. {
                            fronds.quad(i, m, n, j);
                            fronds.tri(m, v, n);
                        } else {
                            fronds.quad(i, j, n, m);
                            fronds.tri(m, n, v);
                        }
                    }
                }
            }
            push(add(world, fronds, m.banner_like_foliage(), true));
        }
        PropKind::Cypress => {
            push(add(
                world,
                trunk(0.18, 0.1, 1.0, Vec3::Y, bark),
                m.bark,
                true,
            ));
            let profile = [
                (0.4, 0.6),
                (0.85, 1.6),
                (0.95, 3.0),
                (0.8, 5.0),
                (0.5, 6.6),
                (0.15, 7.8),
                (0.01, 8.3),
            ];
            let mut b = lathe(&profile, 9, pal.dark, true);
            for k in 0..b.positions.len() {
                let p = b.positions[k];
                let wob = 1.0 + 0.08 * ((p.y * 3.1).sin() + (p.x * 7.0 + p.z * 5.0).sin());
                b.positions[k] = Vec3::new(p.x * wob, p.y, p.z * wob);
            }
            push(add(world, b, m.foliage, true));
        }
        PropKind::Oak => {
            let mut wood = Builder::new();
            wood.append(
                &trunk(0.42, 0.3, 2.4, Vec3::new(0.05, 1.0, 0.0), bark),
                Mat4::IDENTITY,
            );
            wood.append(
                &trunk(0.2, 0.08, 2.2, Vec3::new(0.8, 1.0, 0.3), bark),
                Mat4::from_translation(Vec3::new(0.0, 2.2, 0.0)),
            );
            wood.append(
                &trunk(0.2, 0.08, 2.2, Vec3::new(-0.7, 1.0, -0.5), bark),
                Mat4::from_translation(Vec3::new(0.0, 2.2, 0.0)),
            );
            push(add(world, wood, m.bark, true));
            let mut leaves = Builder::new();
            for (k, (o, r)) in [
                (Vec3::new(0.0, 4.6, 0.0), 2.6),
                (Vec3::new(1.8, 4.0, 0.8), 1.8),
                (Vec3::new(-1.6, 4.1, -1.0), 1.9),
                (Vec3::new(0.6, 3.8, -1.8), 1.6),
                (Vec3::new(-0.6, 3.9, 1.8), 1.7),
                (Vec3::new(0.3, 5.8, 0.4), 1.6),
            ]
            .into_iter()
            .enumerate()
            {
                leaves.append(
                    &blob(r, 0.7, 31 + k as u32, pal.leaf),
                    Mat4::from_translation(o),
                );
            }
            push(add(world, leaves, m.foliage, true));
        }
        PropKind::Acacia => {
            let mut wood = Builder::new();
            wood.append(
                &trunk(0.18, 0.12, 2.0, Vec3::new(0.1, 1.0, 0.0), bark),
                Mat4::IDENTITY,
            );
            wood.append(
                &trunk(0.1, 0.05, 1.4, Vec3::new(0.9, 1.0, 0.2), bark),
                Mat4::from_translation(Vec3::new(0.15, 1.9, 0.0)),
            );
            wood.append(
                &trunk(0.1, 0.05, 1.4, Vec3::new(-0.8, 1.0, -0.3), bark),
                Mat4::from_translation(Vec3::new(0.15, 1.9, 0.0)),
            );
            push(add(world, wood, m.bark, true));
            let mut leaves = Builder::new();
            leaves.append(
                &blob(2.4, 0.22, 51, pal.leaf),
                Mat4::from_translation(Vec3::new(0.2, 3.1, 0.0)),
            );
            leaves.append(
                &blob(1.4, 0.25, 52, pal.leaf),
                Mat4::from_translation(Vec3::new(1.2, 2.9, 0.5)),
            );
            push(add(world, leaves, m.foliage, true));
        }
        PropKind::Scrub => {
            let mut leaves = Builder::new();
            for (k, (o, r)) in [
                (Vec3::new(0.0, 0.25, 0.0), 0.55),
                (Vec3::new(0.4, 0.2, 0.2), 0.4),
                (Vec3::new(-0.3, 0.18, -0.3), 0.38),
            ]
            .into_iter()
            .enumerate()
            {
                leaves.append(
                    &blob(r, 0.7, 61 + k as u32, pal.dry),
                    Mat4::from_translation(o),
                );
            }
            push(add(world, leaves, m.foliage, false));
        }
        PropKind::Thistle => {
            let mut b = Builder::new();
            for k in 0..7 {
                let a = k as f32 * 2.4;
                let tilt = Vec3::new(a.cos() * 0.4, 1.0, a.sin() * 0.4);
                b.append(
                    &cone(0.04, 0.55 + (k % 3) as f32 * 0.12, 4, pal.dry),
                    along(Vec3::ZERO, tilt),
                );
            }
            push(add(world, b, m.foliage, false));
        }
        PropKind::Rock => {
            push(add(world, rock(0.8, 7, Vec4::ONE), m.rock, true));
        }
        PropKind::Boulder => {
            push(add(world, rock(1.8, 13, Vec4::ONE), m.rock, true));
        }
        PropKind::Crate => {
            let mut b = Builder::new();
            b.append(
                &cuboid(Vec3::splat(0.45), Vec4::ONE, 1.0),
                Mat4::from_translation(Vec3::Y * 0.45),
            );
            push(add(world, b, m.wood, true));
        }
        PropKind::Barrel => {
            let profile = [
                (0.32, 0.0),
                (0.4, 0.25),
                (0.42, 0.45),
                (0.4, 0.65),
                (0.32, 0.9),
            ];
            push(add(
                world,
                lathe(&profile, 12, Vec4::ONE, true),
                m.wood,
                true,
            ));
        }
        PropKind::Haystack => {
            let profile = [
                (1.2, 0.0),
                (1.25, 0.5),
                (1.1, 1.1),
                (0.7, 1.6),
                (0.2, 1.9),
                (0.01, 1.95),
            ];
            push(add(
                world,
                lathe(&profile, 12, Vec4::ONE, true),
                m.hay,
                true,
            ));
        }
        PropKind::Well => {
            let ring = lathe(
                &[(1.1, 0.0), (1.1, 0.8), (0.85, 0.8), (0.85, 0.0)],
                16,
                Vec4::ONE,
                false,
            );
            push(add(world, ring, m.ashlar_like(), true));
            let mut wood = Builder::new();
            for s in [-1.0f32, 1.0] {
                wood.append(
                    &cuboid(Vec3::new(0.08, 1.1, 0.08), Vec4::ONE, 1.0),
                    Mat4::from_translation(Vec3::new(0.95 * s, 1.1, 0.0)),
                );
            }
            wood.append(
                &cuboid(Vec3::new(1.1, 0.07, 0.07), Vec4::ONE, 1.0),
                Mat4::from_translation(Vec3::new(0.0, 2.1, 0.0)),
            );
            push(add(world, wood, m.wood, true));
            push(add(
                world,
                lathe(&[(0.86, 0.5), (0.86, 0.55)], 16, Vec4::ONE, true),
                m.dark,
                false,
            ));
        }
        PropKind::Brazier => {
            let bowl = lathe(
                &[(0.05, 0.0), (0.08, 0.9), (0.35, 1.0), (0.4, 1.25)],
                10,
                Vec4::ONE,
                false,
            );
            push(add(world, bowl, m.dark, true));
            let mut coals = Builder::new();
            coals.append(
                &blob(0.28, 0.5, 71, Vec4::ONE),
                Mat4::from_translation(Vec3::Y * 1.18),
            );
            push(add(world, coals, m.fire, false));
        }
        PropKind::Banner(_) => {
            let mut pole = limb(0.04, 0.03, 5.5, 6, Vec4::ONE);
            pole.append(
                &limb(0.022, 0.022, 1.25, 5, Vec4::ONE),
                along(Vec3::new(-0.02, 5.3, 0.0), Vec3::new(1.22, 5.3, 0.0)),
            );
            push(add(world, pole, m.shaft, true));
            let mut finial = cone(0.07, 0.28, 6, Vec4::ONE);
            finial.append(
                &lathe(
                    &[(0.0, -0.08), (0.06, -0.04), (0.0, 0.0)],
                    8,
                    Vec4::ONE,
                    false,
                ),
                Mat4::IDENTITY,
            );
            push(add(
                world,
                {
                    let mut b = Builder::new();
                    b.append(&finial, Mat4::from_translation(Vec3::Y * 5.55));
                    b
                },
                m.brass,
                true,
            ));
        }
        PropKind::WeaponRack => {
            let mut wood = Builder::new();
            wood.append(
                &cuboid(Vec3::new(0.9, 0.05, 0.05), Vec4::ONE, 1.0),
                Mat4::from_translation(Vec3::new(0.0, 1.0, 0.0)),
            );
            for s in [-0.85f32, 0.85] {
                wood.append(
                    &cuboid(Vec3::new(0.05, 0.6, 0.25), Vec4::ONE, 1.0),
                    Mat4::from_translation(Vec3::new(s, 0.6, 0.0)),
                );
            }
            push(add(world, wood, m.wood, true));
            let mut spears = Builder::new();
            for k in 0..6 {
                let x = -0.7 + k as f32 * 0.28;
                spears.append(
                    &limb(0.02, 0.02, 2.4, 5, Vec4::ONE),
                    along(Vec3::new(x, 0.0, -0.25), Vec3::new(x, 2.4, 0.1)),
                );
            }
            push(add(world, spears, m.shaft, true));
        }
        PropKind::Cart => {
            let mut wood = Builder::new();
            wood.append(
                &cuboid(Vec3::new(0.8, 0.1, 1.3), Vec4::ONE, 1.0),
                Mat4::from_translation(Vec3::new(0.0, 0.75, 0.0)),
            );
            for s in [-1.0f32, 1.0] {
                wood.append(
                    &cuboid(Vec3::new(0.05, 0.25, 1.3), Vec4::ONE, 1.0),
                    Mat4::from_translation(Vec3::new(0.8 * s, 1.0, 0.0)),
                );
                let wheel = lathe(&[(0.55, -0.05), (0.55, 0.05)], 14, Vec4::ONE, true);
                wood.append(
                    &wheel,
                    Mat4::from_rotation_translation(
                        Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
                        Vec3::new(0.9 * s, 0.55, 0.0),
                    ),
                );
            }
            wood.append(
                &cuboid(Vec3::new(0.04, 0.04, 1.2), Vec4::ONE, 1.0),
                Mat4::from_translation(Vec3::new(0.0, 0.6, 2.2)),
            );
            push(add(world, wood, m.wood, true));
        }
        PropKind::Trebuchet => {
            let mut wood = Builder::new();
            // Frame, A-frames, throwing arm and counterweight box.
            for s in [-1.0f32, 1.0] {
                wood.append(
                    &cuboid(Vec3::new(0.15, 0.15, 3.0), Vec4::ONE, 1.0),
                    Mat4::from_translation(Vec3::new(1.2 * s, 0.15, 0.0)),
                );
                wood.append(
                    &limb(0.12, 0.1, 4.6, 6, Vec4::ONE),
                    along(Vec3::new(1.2 * s, 0.2, -2.0), Vec3::new(1.1 * s, 4.3, 0.0)),
                );
                wood.append(
                    &limb(0.12, 0.1, 4.6, 6, Vec4::ONE),
                    along(Vec3::new(1.2 * s, 0.2, 2.0), Vec3::new(1.1 * s, 4.3, 0.0)),
                );
            }
            wood.append(
                &cuboid(Vec3::new(1.3, 0.12, 0.12), Vec4::ONE, 1.0),
                Mat4::from_translation(Vec3::new(0.0, 4.3, 0.0)),
            );
            wood.append(
                &limb(0.13, 0.07, 9.0, 6, Vec4::ONE),
                along(Vec3::new(0.0, 2.6, -2.2), Vec3::new(0.0, 8.4, 4.8)),
            );
            wood.append(
                &cuboid(Vec3::new(0.7, 0.7, 0.7), Vec4::ONE, 1.0),
                Mat4::from_translation(Vec3::new(0.0, 2.2, -2.4)),
            );
            // Its sling hanging from the arm, and the ropes of the counterweight.
            wood.append(
                &limb(0.015, 0.015, 3.6, 4, Vec4::ONE),
                along(Vec3::new(0.0, 8.4, 4.8), Vec3::new(0.15, 4.9, 5.2)),
            );
            push(add(world, wood, m.wood, true));
            let mut iron = Builder::new();
            for s in [-1.0f32, 1.0] {
                iron.append(
                    &cuboid(Vec3::new(0.05, 0.16, 0.16), Vec4::ONE, 1.0),
                    Mat4::from_translation(Vec3::new(1.2 * s, 4.3, 0.0)),
                );
            }
            push(add(world, iron, m.dark, true));
        }
        PropKind::Mangonel => {
            // A traction engine: an A-framed tower, the beam pivoted on top, its short end
            // hung with the crew's pulling ropes, the long end with the sling.
            let mut wood = Builder::new();
            for s in [-1.0f32, 1.0] {
                wood.append(
                    &cuboid(Vec3::new(0.13, 0.13, 1.7), Vec4::ONE, 1.0),
                    Mat4::from_translation(Vec3::new(1.0 * s, 0.13, 0.0)),
                );
                wood.append(
                    &cuboid(Vec3::new(1.15, 0.12, 0.12), Vec4::ONE, 1.0),
                    Mat4::from_translation(Vec3::new(0.0, 0.13, 1.5 * s)),
                );
                for z in [-1.4f32, 1.4] {
                    wood.append(
                        &limb(0.1, 0.08, 4.1, 6, Vec4::ONE),
                        along(Vec3::new(1.0 * s, 0.2, z), Vec3::new(0.5 * s, 4.0, 0.0)),
                    );
                }
                // A brace across each frame.
                wood.append(
                    &limb(0.06, 0.06, 1.9, 5, Vec4::ONE),
                    along(
                        Vec3::new(0.85 * s, 1.6, -0.95),
                        Vec3::new(0.85 * s, 1.6, 0.95),
                    ),
                );
            }
            wood.append(
                &cuboid(Vec3::new(0.7, 0.1, 0.1), Vec4::ONE, 1.0),
                Mat4::from_translation(Vec3::new(0.0, 4.0, 0.0)),
            );
            // The beam at rest: the long arm down behind, the short arm up before.
            let pivot = Vec3::new(0.0, 4.0, 0.0);
            let long = pivot + Vec3::new(0.0, -2.9, -3.6);
            let short = pivot + Vec3::new(0.0, 0.95, 1.1);
            wood.append(
                &limb(0.13, 0.08, (long - short).length(), 6, Vec4::ONE),
                along(short, long),
            );
            push(add(world, wood, m.wood, true));
            let mut rope = Builder::new();
            for k in 0..6 {
                let x = -0.5 + k as f32 * 0.2;
                rope.append(
                    &limb(0.014, 0.014, 1.0, 4, Vec4::ONE),
                    along(short, Vec3::new(x, 0.9, 1.9 + (k % 2) as f32 * 0.3)),
                );
            }
            rope.append(
                &limb(0.014, 0.014, 1.0, 4, Vec4::ONE),
                along(long, long + Vec3::new(0.0, -0.9, 0.4)),
            );
            rope.append(
                &crate::mesh::rock(0.14, 5, Vec4::ONE),
                Mat4::from_translation(long + Vec3::new(0.0, -0.95, 0.45)),
            );
            push(add(world, rope, m.leather, true));
        }
        PropKind::Stall => {
            let mut wood = Builder::new();
            for (x, z, h) in [
                (-1.45, 0.95, 2.35),
                (1.45, 0.95, 2.35),
                (-1.45, -0.95, 2.05),
                (1.45, -0.95, 2.05),
            ] {
                wood.append(
                    &limb(0.05, 0.045, h, 5, Vec4::ONE),
                    Mat4::from_translation(Vec3::new(x, 0.0, z)),
                );
            }
            wood.append(
                &cuboid(Vec3::new(1.4, 0.42, 0.32), Vec4::ONE, 1.0),
                Mat4::from_translation(Vec3::new(0.0, 0.42, 0.62)),
            );
            wood.append(
                &cuboid(Vec3::new(1.5, 0.04, 0.42), Vec4::ONE, 1.0),
                Mat4::from_translation(Vec3::new(0.0, 0.86, 0.62)),
            );
            push(add(world, wood, m.wood, true));
            // Goods on the counter: heaps of fruit and spice, bowls, a jar or two.
            let mut goods = Builder::new();
            for (k, (x, c)) in [
                (-1.1, srgb(214, 120, 30)),
                (-0.55, srgb(160, 40, 30)),
                (0.0, srgb(200, 160, 60)),
                (0.55, srgb(90, 120, 40)),
                (1.1, srgb(120, 60, 30)),
            ]
            .into_iter()
            .enumerate()
            {
                goods.append(
                    &lathe(
                        &[(0.2, 0.0), (0.24, 0.07), (0.0, 0.08)],
                        10,
                        srgb(120, 80, 50),
                        false,
                    ),
                    Mat4::from_translation(Vec3::new(x, 0.9, 0.62)),
                );
                goods.append(
                    &blob(0.19, 0.55, 80 + k as u32, c),
                    Mat4::from_translation(Vec3::new(x, 0.97, 0.62)),
                );
            }
            for x in [-1.25f32, 1.2] {
                goods.append(
                    &lathe(
                        &[
                            (0.0, 0.0),
                            (0.12, 0.05),
                            (0.16, 0.25),
                            (0.08, 0.42),
                            (0.06, 0.48),
                        ],
                        10,
                        srgb(170, 92, 58),
                        true,
                    ),
                    Mat4::from_translation(Vec3::new(x, 0.0, -0.3)),
                );
            }
            push(add(world, goods, m.cloth, true));
            let (mut dyed, mut plain) = (Builder::new(), Builder::new());
            awning(
                Vec3::new(0.0, 2.38, 1.25),
                Vec3::new(0.0, 2.06, -1.0),
                3.3,
                9,
                &mut dyed,
                &mut plain,
            );
            // A cloth hung across the back.
            let mut back = Builder::new();
            back.append(
                &cuboid(Vec3::new(1.45, 0.75, 0.01), Vec4::ONE, 1.0),
                Mat4::from_translation(Vec3::new(0.0, 1.3, -0.96)),
            );
            dyed.append(&back, Mat4::IDENTITY);
            push(add(world, plain, m.canvas, true));
            push(add(world, dyed, m.canvas, true).map(|p| Part { dyed: true, ..p }));
        }
        PropKind::Jars => {
            let mut b = Builder::new();
            let amphora = [
                (0.0, 0.0),
                (0.07, 0.02),
                (0.17, 0.14),
                (0.21, 0.32),
                (0.19, 0.46),
                (0.09, 0.56),
                (0.055, 0.62),
                (0.07, 0.68),
                (0.0, 0.68),
            ];
            for (k, (x, z, s, c)) in [
                (0.0, 0.0, 1.0, srgb(176, 96, 60)),
                (0.42, 0.12, 0.85, srgb(160, 84, 52)),
                (-0.3, 0.35, 0.9, srgb(190, 150, 110)),
                (0.2, -0.4, 0.7, srgb(170, 100, 66)),
            ]
            .into_iter()
            .enumerate()
            {
                let mut jar = lathe(&amphora, 10, c, false);
                if k == 3 {
                    // One lies on its side.
                    let mut lying = Builder::new();
                    lying.append(
                        &jar,
                        Mat4::from_rotation_translation(
                            Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
                            Vec3::new(0.3, 0.18, 0.0),
                        ),
                    );
                    jar = lying;
                }
                b.append(
                    &jar,
                    Mat4::from_scale_rotation_translation(
                        Vec3::splat(s),
                        Quat::IDENTITY,
                        Vec3::new(x, 0.0, z),
                    ),
                );
            }
            push(add(world, b, m.cloth, true));
        }
        PropKind::Sacks => {
            let mut b = Builder::new();
            for (k, (x, y, z, r)) in [
                (0.0, 0.25, 0.0, 0.34),
                (0.55, 0.23, 0.1, 0.31),
                (0.25, 0.22, -0.5, 0.3),
                (0.3, 0.6, -0.15, 0.29),
                (-0.45, 0.2, -0.25, 0.27),
            ]
            .into_iter()
            .enumerate()
            {
                let c = srgb(150, 124, 86) * (0.85 + 0.05 * k as f32);
                b.append(
                    &blob(r, 0.8, 90 + k as u32, c),
                    Mat4::from_translation(Vec3::new(x, y, z)),
                );
            }
            push(add(world, b, m.cloth, true));
        }
        PropKind::Woodpile => {
            let mut b = Builder::new();
            for (layer, n) in [(0, 4), (1, 3), (2, 2)] {
                for k in 0..n {
                    let x = (k as f32 - (n - 1) as f32 / 2.0) * 0.27;
                    let y = 0.12 + layer as f32 * 0.22;
                    let len = 1.7 + ((k + layer) % 3) as f32 * 0.15;
                    b.append(
                        &limb(0.12, 0.11, len, 7, Vec4::ONE),
                        along(Vec3::new(x, y, -len / 2.0), Vec3::new(x, y, len / 2.0)),
                    );
                }
            }
            b.append(
                &limb(0.2, 0.19, 0.45, 8, Vec4::ONE),
                Mat4::from_translation(Vec3::new(1.0, 0.0, 0.3)),
            );
            push(add(world, b, m.bark, true));
        }
        PropKind::Crops => {
            push(add(world, crops(biome), m.foliage, false));
        }
    }
    Model { parts }
}

impl Materials {
    fn banner_like_foliage(&self) -> MaterialId {
        self.frond
    }
    fn ashlar_like(&self) -> MaterialId {
        self.ashlar
    }
}

/// A sheet of cloth over a `cols` × `rows` grid: `shape` places each (u, v) in 0..1 (u across
/// from the hoist, v down), the normals from its neighbours, the UVs fixed so a re-shaped copy
/// keeps the painted device.
fn sheet(cols: usize, rows: usize, shape: &dyn Fn(f32, f32) -> Vec3) -> MeshData {
    let mut b = Builder::new();
    let mut index = vec![0u32; (cols + 1) * (rows + 1)];
    let e = 0.01;
    for r in 0..=rows {
        for c in 0..=cols {
            let u = c as f32 / cols as f32;
            let v = r as f32 / rows as f32;
            let p = shape(u, v);
            let du = shape(u + e, v) - shape(u - e, v);
            let dv = shape(u, v + e) - shape(u, v - e);
            let n = dv.cross(du).normalize_or(Vec3::Z);
            index[r * (cols + 1) + c] = b.vertex(p, n, Vec2::new(u, v), Vec4::ONE);
        }
    }
    for r in 0..rows {
        for c in 0..cols {
            let a = index[r * (cols + 1) + c];
            let bb = index[r * (cols + 1) + c + 1];
            let cc = index[(r + 1) * (cols + 1) + c + 1];
            let d = index[(r + 1) * (cols + 1) + c];
            b.quad(a, d, cc, bb);
        }
    }
    b.build()
}

const FLAG_COLS: usize = 20;
const FLAG_ROWS: usize = 12;

/// Cloth topology and scratch streams live as long as the shared banner mesh.
pub struct Flag {
    pub mesh: MeshId,
    cloth: MeshData,
    phase: f32,
}

impl Flag {
    pub fn new(world: &mut World, phase: f32) -> Self {
        let cloth = sheet(FLAG_COLS, FLAG_ROWS, &|u, v| {
            flag_surface(u, v, 0.0, phase).0
        });
        Self {
            mesh: world.add_mesh(&cloth),
            cloth,
            phase,
        }
    }

    pub fn update(&mut self, world: &mut World, t: f32) {
        deform(&mut self.cloth, t, self.phase);
        world.set_mesh_positions_normals(self.mesh, &self.cloth.positions, &self.cloth.normals);
    }
}

fn deform(cloth: &mut MeshData, t: f32, phase: f32) {
    for (i, uv) in cloth.uvs.iter().enumerate() {
        (cloth.positions[i], cloth.normals[i]) = flag_surface(uv.x, uv.y, t, phase);
    }
}

/// Evaluate the cloth and its two tangents together. Neighbour differences across a
/// whole grid cell flatten the tight folds, particularly along the top and bottom hems.
fn flag_surface(u: f32, v: f32, t: f32, phase: f32) -> (Vec3, Vec3) {
    let (w, h) = (2.2, 1.3);
    let (wave, d_wave) = (u * 6.0 - t * 4.0 + phase).sin_cos();
    let (ripple, d_ripple) = (u * 13.0 - t * 6.7 + v * 2.5 + phase * 1.7).sin_cos();
    let (fold, d_fold) = (v * 19.0 + phase).sin_cos();
    let billow = (t * 0.9 + phase).sin() * 0.1;
    let sag = 0.1 + 0.04 * (t * 1.3 + phase).sin();
    let point = Vec3::new(
        u * w * (1.0 - 0.05 * u),
        -v * h - u * u * sag * (0.5 + 0.5 * v),
        wave * 0.2 * u + ripple * 0.07 * u + billow * u * u + fold * 0.06 * (1.0 - u).powi(2),
    );
    let du = Vec3::new(
        w * (1.0 - 0.1 * u),
        -u * sag * (1.0 + v),
        0.2 * (wave + 6.0 * u * d_wave) + 0.07 * (ripple + 13.0 * u * d_ripple) + 2.0 * billow * u
            - 0.12 * fold * (1.0 - u),
    );
    let dv = Vec3::new(
        0.0,
        -h - u * u * sag * 0.5,
        0.07 * u * 2.5 * d_ripple + 0.06 * 19.0 * d_fold * (1.0 - u).powi(2),
    );
    (point, dv.cross(du).normalize_or(Vec3::Z))
}

/// A camp's standard hanging still from its crossbar: 1.1 m wide, 1.8 m long, in loose
/// vertical folds, the foot cut in a swallowtail.
pub fn standard_mesh(phase: f32) -> MeshData {
    let (w, h) = (1.1, 1.8);
    sheet(12, 14, &|u, v| {
        let notch = 0.3 * (1.0 - (u * 2.0 - 1.0).abs());
        let y = v * (h - notch * v.powi(6).min(1.0));
        let fold = (u * std::f32::consts::TAU * 2.5 + phase).sin() * 0.05 * (0.4 + 0.6 * v);
        let swing = (v * v) * 0.08 * phase.sin();
        Vec3::new(u * w, -y, fold + swing)
    })
}

#[test]
fn waving_cloth_keeps_its_topology_and_tracks_the_surface() {
    let mut cloth = sheet(FLAG_COLS, FLAG_ROWS, &|u, v| flag_surface(u, v, 0.0, 0.0).0);
    for (time, phase) in [(0.8, 2.1), (2.3, 4.2)] {
        let reference = sheet(FLAG_COLS, FLAG_ROWS, &|u, v| {
            flag_surface(u, v, time, phase).0
        });
        deform(&mut cloth, time, phase);
        assert_eq!(cloth.indices, reference.indices);
        assert_eq!(cloth.positions, reference.positions);
        assert!(
            cloth
                .normals
                .iter()
                .zip(reference.normals)
                .all(|(a, b)| a.dot(b) > 0.999)
        );
    }
}
