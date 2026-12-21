//! Painted devices: the arms on kite and round shields and the cloth of banners, painted
//! procedurally into small textures once at load. Kite shields bear the crosses of the Temple
//! and the Hospital or simple knightly heraldry (chevrons, bends, quarters, fesses in a few
//! tinctures); round shields radial, whirling and concentric patterns; banners the red cross on
//! white, a green field in a gold border of pseudo-script and lozenges, or undyed linen.

use glam::{Vec2, Vec3, Vec4};
use render_engine::material::StandardMaterial;
use render_engine::world::{MaterialId, World};

use crusader_sim::Team;
use crusader_sim::soldier::Class;

use crate::textures::{Image, texture_data};

// Tinctures, sRGB.
const ARGENT: Vec3 = Vec3::new(0.88, 0.86, 0.80);
const OR: Vec3 = Vec3::new(0.84, 0.63, 0.18);
const GULES: Vec3 = Vec3::new(0.64, 0.08, 0.06);
const AZURE: Vec3 = Vec3::new(0.12, 0.23, 0.52);
const VERT: Vec3 = Vec3::new(0.09, 0.38, 0.20);
const SABLE: Vec3 = Vec3::new(0.08, 0.075, 0.07);
const TURQUOISE: Vec3 = Vec3::new(0.12, 0.47, 0.52);
const LINEN: Vec3 = Vec3::new(0.86, 0.82, 0.72);
/// Bare wood where the paint has worn off.
const WOOD: Vec3 = Vec3::new(0.42, 0.29, 0.17);

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8DA6_B343)
        ^ (y as u32).wrapping_mul(0xD816_3841)
        ^ seed.wrapping_mul(0xCB1A_B31F);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5BD1_E995);
    h ^= h >> 15;
    (h & 0xFFFF) as f32 / 65535.0
}

fn noise(p: Vec2, seed: u32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let s = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let (x, y) = (i.x as i32, i.y as i32);
    let a = hash(x, y, seed);
    let b = hash(x + 1, y, seed);
    let c = hash(x, y + 1, seed);
    let d = hash(x + 1, y + 1, seed);
    let top = a + (b - a) * s.x;
    let bottom = c + (d - c) * s.x;
    top + (bottom - top) * s.y
}

fn fbm(p: Vec2, seed: u32) -> f32 {
    noise(p, seed) * 0.55 + noise(p * 2.1, seed + 1) * 0.3 + noise(p * 4.3, seed + 2) * 0.15
}

/// How the painted surface ages.
#[derive(Clone, Copy)]
enum Finish {
    /// Paint on planks: grain, seams, chipped where it is struck.
    Shield,
    /// Dyed or painted cloth: a weave, faint blotches and a stitched hem.
    Cloth,
}

/// Paints `size` texels of a surface `dims` metres across: `design` gives the colour (sRGB) at
/// a point in metres from the top-left corner.
fn paint(
    size: (u32, u32),
    dims: Vec2,
    seed: u32,
    finish: Finish,
    design: &dyn Fn(Vec2) -> Vec3,
) -> Image {
    let (w, h) = size;
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    let texel = dims / Vec2::new(w as f32, h as f32);
    for y in 0..h {
        for x in 0..w {
            // 2×2 supersampling keeps the edges of the charges clean.
            let mut c = Vec3::ZERO;
            for (sx, sy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                c += design(Vec2::new(x as f32 + sx, y as f32 + sy) * texel);
            }
            let mut c = c / 4.0;
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * texel;
            match finish {
                Finish::Shield => {
                    // Vertical planks under the paint, their grain and seams.
                    let grain = noise(Vec2::new(p.x * 90.0, p.y * 6.0), seed);
                    let seam = ((p.x / 0.125).fract() - 0.5).abs() > 0.47;
                    c *= 0.93 + 0.1 * grain - if seam { 0.12 } else { 0.0 };
                    // Chips and scuffs.
                    let wear = fbm(p * 14.0, seed + 7);
                    if wear > 0.74 {
                        let k = ((wear - 0.74) * 9.0).min(1.0);
                        c = c.lerp(WOOD * (0.8 + 0.3 * grain), k);
                    }
                    let grime = fbm(p * 5.0, seed + 11);
                    c *= 0.88 + 0.14 * grime;
                }
                Finish::Cloth => {
                    let weave = hash(x as i32, y as i32, seed) - 0.5;
                    let blotch = fbm(p * 3.0, seed + 3);
                    c *= 0.96 + 0.05 * weave + 0.06 * (blotch - 0.5);
                    // A stitched hem round the edge.
                    let edge = p.min(dims - p).min_element();
                    if edge < 0.02 {
                        c *= 0.82;
                    } else if (edge - 0.03).abs() < 0.004 && ((p.x + p.y) * 90.0).fract() < 0.5 {
                        c *= 0.86;
                    }
                }
            }
            for v in c.to_array() {
                rgba.push((v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            }
            rgba.push(255);
        }
    }
    Image {
        width: w,
        height: h,
        rgba,
    }
}

/// A band of `half` width about the line through `a` and `b`.
fn band(p: Vec2, a: Vec2, b: Vec2, half: f32) -> bool {
    let d = (b - a).normalize();
    (p - a).perp_dot(d).abs() < half
}

/// The kite shields: a face 0.5 m wide and 0.94 m tall (the asset-tooling shield's paint), in
/// metres from its top-left corner.
fn kite_design(k: usize, p: Vec2) -> Vec3 {
    let w = 0.5;
    let x = p.x - w / 2.0;
    let cross = |field: Vec3, charge: Vec3| {
        if x.abs() < 0.055 || (p.y - 0.3).abs() < 0.055 {
            charge
        } else {
            field
        }
    };
    let chevron = |y0: f32| (p.y - (y0 + 0.75 * x.abs())).abs() < 0.06;
    match k {
        0 => cross(ARGENT, GULES),
        1 => cross(GULES, ARGENT),
        2 => cross(SABLE, ARGENT),
        3 => {
            if x < 0.0 {
                GULES
            } else {
                ARGENT
            }
        }
        4 => {
            if chevron(0.22) {
                GULES
            } else {
                OR
            }
        }
        5 => {
            if band(p, Vec2::new(0.0, 0.02), Vec2::new(w, 0.62), 0.06) {
                OR
            } else {
                AZURE
            }
        }
        6 => {
            if (x < 0.0) ^ (p.y < 0.33) {
                GULES
            } else {
                OR
            }
        }
        7 => {
            if x < 0.0 {
                ARGENT
            } else {
                AZURE
            }
        }
        8 => {
            if (p.y - 0.36).abs() < 0.085 {
                ARGENT
            } else {
                VERT
            }
        }
        9 => {
            let c = Vec2::new(w / 2.0, 0.4);
            if band(p, c, c + Vec2::new(0.25, 0.42), 0.04)
                || band(p, c, c + Vec2::new(-0.25, 0.42), 0.04)
            {
                GULES
            } else {
                ARGENT
            }
        }
        10 => {
            if chevron(0.16) || chevron(0.4) {
                OR
            } else {
                GULES
            }
        }
        11 => {
            let i = ((p.x / (w / 4.0)).floor() + (p.y / 0.125).floor()) as i32;
            if i % 2 == 0 { OR } else { AZURE }
        }
        12 => {
            if p.y < 0.26 {
                AZURE
            } else {
                ARGENT
            }
        }
        _ => {
            if (p.y - 0.36).abs() < 0.085 {
                OR
            } else {
                GULES
            }
        }
    }
}

const KITES: usize = 14;
/// The kites a knight may bear (after the orders' crosses and the sergeants' plain arms).
const KNIGHTS: std::ops::Range<usize> = 4..KITES;

/// The round shields: a disc 0.54 m across, in metres from its top-left corner. No symbols:
/// rings, rays, whirls, zigzags and an eight-pointed rosette.
fn round_design(k: usize, p: Vec2) -> Vec3 {
    let c = (p - Vec2::splat(0.27)) / 0.27;
    let r = c.length();
    let a = c.y.atan2(c.x);
    let sector = |n: f32, twist: f32| {
        let t = (a + twist) / std::f32::consts::TAU * n;
        (t.floor() as i32).rem_euclid(2) == 0
    };
    let zigzag = |r0: f32, r1: f32, n: f32| {
        let t = (a / std::f32::consts::TAU * n).rem_euclid(1.0);
        let tri = (t * 2.0 - 1.0).abs();
        r > r0 && r < r1 && (r - r0) / (r1 - r0) > tri
    };
    let dots = |r0: f32, n: f32, size: f32| {
        let step = std::f32::consts::TAU / n;
        let near = ((a / step).round()) * step;
        (c - Vec2::new(near.cos(), near.sin()) * r0).length() < size
    };
    match k {
        0 => {
            if r < 0.24 {
                OR
            } else if r < 0.48 {
                GULES
            } else if r < 0.72 {
                if dots(0.6, 12.0, 0.06) { GULES } else { ARGENT }
            } else if r < 0.88 {
                VERT
            } else if zigzag(0.88, 1.0, 18.0) {
                SABLE
            } else {
                OR
            }
        }
        1 => {
            if r > 0.88 {
                SABLE
            } else if r < 0.24 {
                OR
            } else if sector(12.0, 0.0) {
                GULES
            } else {
                OR
            }
        }
        2 => {
            if r > 0.88 {
                OR
            } else if sector(8.0, r * 2.6) {
                VERT
            } else {
                ARGENT
            }
        }
        3 => {
            if r > 0.9 || (0.55..0.75).contains(&r) && !dots(0.65, 16.0, 0.05) {
                OR
            } else if r < 0.3 {
                GULES
            } else {
                SABLE
            }
        }
        4 => {
            let ring = [0.36, 0.6, 0.86].iter().any(|q| (r - q).abs() < 0.025);
            let tick = (0.6..0.86).contains(&r) && sector(32.0, 0.0) && sector(16.0, 0.0);
            if ring || tick { ARGENT } else { TURQUOISE }
        }
        5 => {
            if r > 0.9 {
                SABLE
            } else if r < 0.26 || zigzag(0.52, 0.76, 12.0) {
                ARGENT
            } else {
                GULES
            }
        }
        _ => {
            let star = |s: f32| {
                c.x.abs().max(c.y.abs()) < s
                    || (c.x.abs() + c.y.abs()) < s * std::f32::consts::SQRT_2
            };
            if r > 0.9 || star(0.28) {
                GULES
            } else if star(0.5) {
                SABLE
            } else {
                OR
            }
        }
    }
}

const ROUNDS: usize = 7;

/// What a banner shows.
#[derive(Clone, Copy)]
enum Device {
    /// Mostly white linen with a pale border of lozenges: the capture points' flag, which the
    /// game tints by the side holding it (the tint multiplies, so the field takes the side's
    /// colour and the border stays a lighter and a darker shade of it).
    Tinted,
    /// A red cross on white.
    Cross,
    /// A green field in a gold border of pseudo-script, a gold rosette in the middle.
    Green,
    /// Plain undyed cloth.
    Undyed,
}

/// A banner `dims` metres across (fly × drop), hoisted at x = 0, in metres from its top-left.
fn banner_design(device: Device, dims: Vec2, p: Vec2) -> Vec3 {
    let edge = Vec2::new(dims.x - p.x, p.y.min(dims.y - p.y)).min_element();
    let sleeve = p.x < 0.08;
    match device {
        Device::Undyed => LINEN * if sleeve { 0.85 } else { 1.0 },
        Device::Tinted => {
            let border = 0.16;
            if sleeve {
                Vec3::splat(0.8)
            } else if edge < border {
                // Lozenges along the border.
                let along = if edge == dims.x - p.x { p.y } else { p.x };
                let t = ((along / 0.16).fract() - 0.5).abs() * 2.0;
                let depth = (edge / border - 0.5).abs() * 2.0;
                if t + depth < 0.8 {
                    Vec3::splat(1.0)
                } else {
                    Vec3::splat(0.58)
                }
            } else if (edge - border - 0.03).abs() < 0.012 {
                Vec3::splat(0.6)
            } else {
                Vec3::splat(0.97)
            }
        }
        Device::Cross => {
            let at = Vec2::new(dims.x * 0.42, dims.y * 0.46);
            let arm = dims.min_element() * 0.09;
            if (p.x - at.x).abs() < arm || (p.y - at.y).abs() < arm {
                GULES
            } else if sleeve {
                ARGENT * 0.9
            } else {
                ARGENT
            }
        }
        Device::Green => {
            let field = Vec3::new(0.06, 0.30, 0.15);
            let border = 0.17;
            if sleeve {
                return field * 0.8;
            }
            if edge < border {
                // A band of pseudo-script: upright strokes of varying height on a baseline,
                // with the odd loop, in dark green on gold.
                let horizontal = edge != dims.x - p.x;
                let along = if horizontal { p.x } else { p.y };
                let across = if horizontal {
                    if p.y < dims.y / 2.0 {
                        border - p.y
                    } else {
                        p.y - (dims.y - border)
                    }
                } else {
                    p.x - (dims.x - border)
                };
                let t = across / border;
                let cell = (along / 0.045).floor() as i32;
                let f = (along / 0.045).fract();
                let tall = 0.35 + 0.5 * hash(cell, 3, 17);
                let stroke =
                    hash(cell, 5, 17) > 0.35 && (f - 0.5).abs() < 0.16 && t > 0.2 && t < 0.2 + tall;
                let base = (t - 0.22).abs() < 0.045;
                let loop_ = hash(cell, 9, 17) > 0.7
                    && (Vec2::new(f - 0.5, (t - 0.45) * 2.0)).length() < 0.32
                    && (Vec2::new(f - 0.5, (t - 0.45) * 2.0)).length() > 0.18;
                let rule = t < 0.08 || t > 0.9;
                if rule {
                    OR * 0.85
                } else if stroke || base || loop_ {
                    field * 0.7
                } else {
                    OR
                }
            } else if (edge - border - 0.035).abs() < 0.012 {
                OR
            } else {
                // A gold rosette of two squares in the middle.
                let c = (p - Vec2::new(dims.x * 0.5, dims.y * 0.5)) / (dims.min_element() * 0.2);
                let square = c.x.abs().max(c.y.abs());
                let diamond = (c.x.abs() + c.y.abs()) / std::f32::consts::SQRT_2;
                let s = square.min(diamond);
                if s < 1.0 && !(0.62..0.75).contains(&s) {
                    OR
                } else {
                    field
                }
            }
        }
    }
}

/// The painted materials.
pub struct Arms {
    kites: Vec<MaterialId>,
    rounds: Vec<MaterialId>,
    /// The capture points' flags as painted (drawn untinted): each side's and an unclaimed one.
    pub flags: [MaterialId; 3],
    /// The camps' hanging standards, Crusaders and Saracens.
    pub standards: [MaterialId; 2],
}

impl Arms {
    pub fn new(world: &mut World) -> Self {
        let mut material = |img: &Image, roughness: f32| {
            let tex = world.add_texture(&texture_data(img, true));
            world.add_material(&StandardMaterial {
                base_color: Vec4::ONE,
                base_color_texture: Some(tex),
                perceptual_roughness: roughness,
                double_sided: true,
                ..StandardMaterial::default()
            })
        };
        // Paint in parallel: a few million samples in all.
        let (kite_imgs, round_imgs, cloth_imgs) = std::thread::scope(|s| {
            let kites = s.spawn(|| {
                (0..KITES)
                    .map(|k| {
                        paint(
                            (256, 512),
                            Vec2::new(0.5, 0.94),
                            100 + k as u32,
                            Finish::Shield,
                            &|p| kite_design(k, p),
                        )
                    })
                    .collect::<Vec<_>>()
            });
            let rounds = s.spawn(|| {
                (0..ROUNDS)
                    .map(|k| {
                        paint(
                            (256, 256),
                            Vec2::splat(0.54),
                            200 + k as u32,
                            Finish::Shield,
                            &|p| round_design(k, p),
                        )
                    })
                    .collect::<Vec<_>>()
            });
            let flag = Vec2::new(2.2, 1.3);
            let standard = Vec2::new(1.1, 1.8);
            let cloth = [
                (Device::Tinted, flag),
                (Device::Cross, flag),
                (Device::Green, flag),
                (Device::Undyed, flag),
                (Device::Cross, standard),
                (Device::Green, standard),
            ]
            .into_iter()
            .enumerate()
            .map(|(k, (device, dims))| {
                let size = if dims.x > dims.y {
                    (512, 256)
                } else {
                    (256, 512)
                };
                paint(size, dims, 300 + k as u32, Finish::Cloth, &|p| {
                    banner_design(device, dims, p)
                })
            })
            .collect::<Vec<_>>();
            (
                kites.join().expect("paint thread"),
                rounds.join().expect("paint thread"),
                cloth,
            )
        });
        let kites = kite_imgs.iter().map(|i| material(i, 0.55)).collect();
        let rounds = round_imgs.iter().map(|i| material(i, 0.5)).collect();
        let cloth: Vec<MaterialId> = cloth_imgs.iter().map(|i| material(i, 0.9)).collect();
        Self {
            kites,
            rounds,
            flags: [cloth[1], cloth[2], cloth[3]],
            standards: [cloth[4], cloth[5]],
        }
    }

    /// The painted face of `class`'s kite shield, by the soldier's look.
    pub fn kite(&self, class: Class, look: u32) -> MaterialId {
        let pick = (look >> 6) as usize;
        let k = match class {
            Class::Templar => 0,
            Class::Hospitaller => 1,
            // Sergeants of the orders and of the lords, in plain arms.
            Class::Sergeant => [1, 2, 3, 0, 6, 12][pick % 6],
            _ => KNIGHTS.start + pick % KNIGHTS.len(),
        };
        self.kites[k]
    }

    /// The painted face of a round shield, by the soldier's look.
    pub fn round(&self, look: u32) -> MaterialId {
        self.rounds[(look >> 6) as usize % self.rounds.len()]
    }

    /// A capture point's banner as painted, by who holds it (draw it untinted).
    pub fn flag_of(&self, owner: Option<Team>) -> MaterialId {
        match owner {
            Some(Team::Crusaders) => self.flags[0],
            Some(Team::Saracens) => self.flags[1],
            None => self.flags[2],
        }
    }

    /// A camp's standard, as painted.
    pub fn standard(&self, team: Team) -> MaterialId {
        match team {
            Team::Crusaders => self.standards[0],
            Team::Saracens => self.standards[1],
        }
    }
}
