//! The cloth of banners, painted procedurally into small textures once at load: the red cross on
//! white, a green field in a gold border of pseudo-script and lozenges, or undyed linen.

use glam::{Vec2, Vec3, Vec4};
use render_engine::material::StandardMaterial;
use render_engine::world::{MaterialId, World};

use crusader_sim::Team;

use crate::textures::{Image, texture_data};

// Tinctures, sRGB.
const ARGENT: Vec3 = Vec3::new(0.88, 0.86, 0.80);
const OR: Vec3 = Vec3::new(0.84, 0.63, 0.18);
const GULES: Vec3 = Vec3::new(0.64, 0.08, 0.06);
const LINEN: Vec3 = Vec3::new(0.86, 0.82, 0.72);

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

/// Paints `size` texels of a surface `dims` metres across: `design` gives the colour (sRGB) at
/// a point in metres from the top-left corner.
fn paint(size: (u32, u32), dims: Vec2, seed: u32, design: &dyn Fn(Vec2) -> Vec3) -> Image {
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
            // The weave, faint blotches and a stitched hem round the edge.
            let weave = hash(x as i32, y as i32, seed) - 0.5;
            let blotch = fbm(p * 3.0, seed + 3);
            c *= 0.96 + 0.05 * weave + 0.06 * (blotch - 0.5);
            let edge = p.min(dims - p).min_element();
            if edge < 0.02 {
                c *= 0.82;
            } else if (edge - 0.03).abs() < 0.004 && ((p.x + p.y) * 90.0).fract() < 0.5 {
                c *= 0.86;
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

/// What a banner shows.
#[derive(Clone, Copy)]
enum Device {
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
    /// The capture points' flags as painted (drawn untinted): each side's and an unclaimed one.
    pub flags: [MaterialId; 3],
    /// The camps' hanging standards, Crusaders and Saracens.
    pub standards: [MaterialId; 2],
}

impl Arms {
    pub fn new(world: &mut World) -> Self {
        let mut seed = 300;
        let mut cloth = |device: Device, size: (u32, u32), dims: Vec2| {
            seed += 1;
            let image = paint(size, dims, seed, &|p| banner_design(device, dims, p));
            let texture = world.add_texture(&texture_data(&image, true));
            world.add_material(&StandardMaterial {
                base_color: Vec4::ONE,
                base_color_texture: Some(texture),
                perceptual_roughness: 0.9,
                double_sided: true,
                ..StandardMaterial::default()
            })
        };
        Self {
            flags: [Device::Cross, Device::Green, Device::Undyed]
                .map(|d| cloth(d, (512, 256), Vec2::new(2.2, 1.3))),
            standards: [Device::Cross, Device::Green]
                .map(|d| cloth(d, (256, 512), Vec2::new(1.1, 1.8))),
        }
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
