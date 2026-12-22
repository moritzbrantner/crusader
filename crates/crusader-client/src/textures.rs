//! The surfaces: Poly Haven sets imported from asset-tooling (`scripts/import-textures.py`),
//! decoded and mip-mapped into render-engine textures, and the terrain's layer library (two
//! texture arrays the layered ground material blends).

use crate::wgpu;
use std::collections::HashMap;

use render_engine::material::{Sampler, TextureData};
use render_engine::world::TextureId;
use render_engine::world::World;

macro_rules! tex {
    ($name:literal) => {
        (
            $name,
            include_bytes!(concat!("../assets/textures/", $name, ".jpg")) as &[u8],
        )
    };
}

const COLORS: &[(&str, &[u8])] = &[
    tex!("sand"),
    tex!("trail"),
    tex!("scree"),
    tex!("rock"),
    tex!("grass"),
    tex!("drygrass"),
    tex!("mud"),
    tex!("boulder"),
    tex!("ashlar"),
    tex!("rubble"),
    tex!("planks"),
    tex!("tiles"),
];

const NORMALS: &[(&str, &[u8])] = &[
    tex!("sand_n"),
    tex!("trail_n"),
    tex!("scree_n"),
    tex!("rock_n"),
    tex!("grass_n"),
    tex!("drygrass_n"),
    tex!("mud_n"),
    tex!("ashlar_n"),
    tex!("rubble_n"),
    tex!("planks_n"),
    tex!("tiles_n"),
];

const HEIGHTS: &[(&str, &[u8])] = &[
    tex!("sand_h"),
    tex!("trail_h"),
    tex!("scree_h"),
    tex!("rock_h"),
    tex!("grass_h"),
    tex!("drygrass_h"),
    tex!("mud_h"),
];

/// The terrain's layers, in the order of the layer library (and of [`crate::content`]'s masks).
pub const TERRAIN_LAYERS: [&str; 7] =
    ["trail", "sand", "drygrass", "grass", "mud", "scree", "rock"];

pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn decode(bytes: &[u8]) -> Image {
    let img = image::load_from_memory(bytes)
        .expect("embedded texture decodes")
        .to_rgba8();
    Image {
        width: img.width(),
        height: img.height(),
        rgba: img.into_raw(),
    }
}

fn to_linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0 + 0.5) as u8
}

/// A full mip chain by 2×2 box filtering (in linear light for sRGB colour channels).
pub fn mips(img: &Image, srgb: bool) -> Vec<Vec<u8>> {
    let mut levels = vec![img.rgba.clone()];
    let (mut w, mut h) = (img.width as usize, img.height as usize);
    let lut: Vec<f32> = (0..=255u8).map(to_linear).collect();
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let prev = levels.last().expect("a level");
        let mut next = vec![0u8; nw * nh * 4];
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let mut sum = 0.0f32;
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let sx = (x * 2 + dx).min(w - 1);
                        let sy = (y * 2 + dy).min(h - 1);
                        let v = prev[(sy * w + sx) * 4 + c];
                        sum += if srgb && c < 3 {
                            lut[v as usize]
                        } else {
                            v as f32 / 255.0
                        };
                    }
                    let avg = sum / 4.0;
                    next[(y * nw + x) * 4 + c] = if srgb && c < 3 {
                        to_srgb(avg)
                    } else {
                        (avg * 255.0 + 0.5) as u8
                    };
                }
            }
        }
        levels.push(next);
        w = nw;
        h = nh;
    }
    levels
}

pub fn texture_data(img: &Image, srgb: bool) -> TextureData {
    TextureData {
        width: img.width,
        height: img.height,
        format: if srgb {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        },
        levels: mips(img, srgb),
        sampler: Sampler {
            anisotropy_clamp: Some(16),
            ..Sampler::default()
        },
    }
}

fn find<'a>(set: &'a [(&str, &[u8])], name: &str) -> Option<&'a [u8]> {
    set.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}

/// Puts the height map (half size) into the colour's alpha.
fn with_height(mut color: Image, height: Option<&[u8]>) -> Image {
    if let Some(h) = height {
        let h = decode(h);
        for y in 0..color.height {
            for x in 0..color.width {
                let sx = (x * h.width / color.width).min(h.width - 1);
                let sy = (y * h.height / color.height).min(h.height - 1);
                color.rgba[((y * color.width + x) * 4 + 3) as usize] =
                    h.rgba[((sy * h.width + sx) * 4) as usize];
            }
        }
    }
    color
}

pub struct Library {
    pub color: HashMap<&'static str, TextureId>,
    pub normal: HashMap<&'static str, TextureId>,
    pub terrain_colors: TextureId,
    pub terrain_normals: TextureId,
    /// A soft round spot for particles.
    pub puff: TextureId,
    pub weave: TextureId,
}

impl Library {
    pub fn load(world: &mut World) -> Self {
        world.set_texture_anisotropy(16);
        // Decode in parallel: the JPEGs and mip chains are the slowest part of loading.
        let decoded: Vec<(&'static str, Image)> = std::thread::scope(|scope| {
            let handles: Vec<_> = COLORS
                .iter()
                .map(|&(name, bytes)| {
                    scope.spawn(move || (name, with_height(decode(bytes), find(HEIGHTS, name))))
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("decode thread"))
                .collect()
        });
        let normals: Vec<(&'static str, Image)> = std::thread::scope(|scope| {
            let handles: Vec<_> = NORMALS
                .iter()
                .map(|&(name, bytes)| {
                    scope.spawn(move || (name.trim_end_matches("_n"), decode(bytes)))
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("decode thread"))
                .collect()
        });
        let datas: Vec<(&'static str, TextureData)> = std::thread::scope(|scope| {
            let handles: Vec<_> = decoded
                .iter()
                .map(|(n, img)| scope.spawn(move || (*n, texture_data(img, true))))
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("mip thread"))
                .collect()
        });
        let ndatas: Vec<(&'static str, TextureData)> = std::thread::scope(|scope| {
            let handles: Vec<_> = normals
                .iter()
                .map(|(n, img)| scope.spawn(move || (*n, texture_data(img, false))))
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("mip thread"))
                .collect()
        });
        let mut color = HashMap::new();
        let mut normal = HashMap::new();
        for (n, d) in &datas {
            color.insert(*n, world.add_texture(d));
        }
        for (n, d) in &ndatas {
            normal.insert(*n, world.add_texture(d));
        }
        let layer = |set: &[(&'static str, TextureData)], name: &str| {
            set.iter()
                .find(|(n, _)| *n == name)
                .map(|(_, d)| d.clone())
                .expect("terrain layer texture")
        };
        let colors: Vec<TextureData> = TERRAIN_LAYERS.iter().map(|n| layer(&datas, n)).collect();
        let normals_arr: Vec<TextureData> =
            TERRAIN_LAYERS.iter().map(|n| layer(&ndatas, n)).collect();
        let terrain_colors = world.add_texture_array(&colors);
        let terrain_normals = world.add_texture_array(&normals_arr);
        let puff = world.add_texture(&puff_texture());
        Self {
            weave: crate::textile::weave(world),
            color,
            normal,
            terrain_colors,
            terrain_normals,
            puff,
        }
    }
}

fn puff_texture() -> TextureData {
    let size = 64u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let dx = (x as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            let dy = (y as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            let r = (dx * dx + dy * dy).sqrt();
            let a = (1.0 - r).clamp(0.0, 1.0).powf(1.5);
            let k = ((y * size + x) * 4) as usize;
            rgba[k..k + 4].copy_from_slice(&[255, 255, 255, (a * 255.0) as u8]);
        }
    }
    let img = Image {
        width: size,
        height: size,
        rgba,
    };
    TextureData {
        width: size,
        height: size,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        levels: mips(&img, true),
        sampler: Sampler::default(),
    }
}
