//! Distant scenery in world space, beyond the simulation's playable terrain.
use crate::{
    mesh::Builder,
    textures::{Image, texture_data},
};
use crusader_sim::{
    maps::Biome,
    terrain::{Terrain, WATER_LEVEL},
};
use glam::{Mat4, Vec2, Vec3, Vec4};
use noise_kernels::{Lattice, simplex2};
use render_engine::{
    material::{AlphaMode, StandardMaterial},
    mesh::MeshData,
    world::{Instance, MaterialId, MeshId, World},
};

fn noise(field: &Lattice, p: Vec2) -> f32 {
    simplex2(field, p.x as f64, p.y as f64) as f32
}

// Each nested square follows the last row of the heightfield. Extend submerged
// shores below sea level so the Mediterranean stays open in every direction.
pub fn foothills(t: &Terrain) -> MeshData {
    const ROCK: Lattice = Lattice::new(0x5ca1_d17e);
    const ROWS: usize = 36;
    let half = t.half_size();
    let mut mesh = Builder::new();
    let width = t.n;
    let rock = match t.biome {
        Biome::Green => Vec3::new(0.35, 0.38, 0.29),
        Biome::Coastal => Vec3::new(0.50, 0.44, 0.33),
        _ => Vec3::new(0.66, 0.50, 0.36),
    };
    for side in [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y] {
        let start = mesh.positions.len();
        for j in 0..=ROWS {
            let u = j as f32 / ROWS as f32;
            let distance = 640. * u.powf(1.35);
            for i in 0..width {
                let edge = side * half + side.perp() * (i as f32 * t.cell - half);
                let h = t.height(edge.x, edge.y);
                let p = edge * (1. + distance / half);
                let land = if t.has_sea {
                    ((h - WATER_LEVEL + 0.3) / 4.).clamp(0., 1.)
                } else {
                    1.
                };
                let fold = noise(&ROCK, p / 144.)
                    + 0.43 * noise(&ROCK, p / 63.)
                    + 0.12 * noise(&ROCK, p / 30.);
                let relief = (1. - fold.abs()).max(0.);
                let massif = (0.54 + 0.46 * noise(&ROCK, p / 350.)).max(0.);
                let rise = (12. + 144. * massif * massif + 37. * relief) * u.powf(0.78);
                let y = h * (1. - u) + land * rise - (1. - land) * distance * 0.22;
                let tint = rock * (0.66 + 0.38 * relief + 0.18 * noise(&ROCK, p / 36.));
                mesh.vertex(Vec3::new(p.x, y, p.y), Vec3::Y, p / 30., tint.extend(1.));
                if i > 0 && j > 0 {
                    let k = (mesh.positions.len() - 1) as u32;
                    let w = width as u32;
                    mesh.quad(k - w - 1, k - w, k, k - 1);
                }
            }
        }
        for j in 0..=ROWS {
            for i in 0..width {
                let at = |x: usize, y: usize| mesh.positions[start + y * width + x];
                let across = at((i + 1).min(width - 1), j) - at(i.saturating_sub(1), j);
                let out = at(i, (j + 1).min(ROWS)) - at(i, j.saturating_sub(1));
                mesh.normals[start + j * width + i] = across.cross(out).normalize_or(Vec3::Y);
            }
        }
    }
    mesh.build()
}

// A shallow cap projects cloud banks into the distance. The physical sky
// remains visible through the gaps and still supplies reflections and skylight.
pub struct CloudBank {
    mesh: MeshId,
    material: MaterialId,
}
fn cloud_texel(p: Vec2) -> [u8; 4] {
    const AIR: Lattice = Lattice::new(0x8319_61cf);
    let mut q = p * Vec2::new(6., 8.);
    let mut density = 0.;
    let mut weight = 0.62;
    for _ in 0..7 {
        density += weight * noise(&AIR, q);
        q = Vec2::new(1.73 * q.x - 1.11 * q.y, 1.11 * q.x + 1.73 * q.y);
        weight *= 0.54;
    }
    let cover = ((density + 0.02) * 3.3).clamp(0., 1.);
    let light = (1. - (density - 0.18).max(0.) * 0.54).clamp(0.60, 1.);
    let sky = Vec3::new(34., 115., 185.);
    let cloud = Vec3::new(252., 249., 241.) * light;
    let rgb = sky.lerp(cloud, cover);
    [
        rgb.x as u8,
        rgb.y as u8,
        rgb.z as u8,
        (183. + 68. * cover) as u8,
    ]
}
impl CloudBank {
    pub fn new(world: &mut World) -> Self {
        const N: u32 = 1024;
        let mut rgba = Vec::with_capacity((N * N * 4) as usize);
        for y in 0..N {
            for x in 0..N {
                let p = Vec2::new(x as f32, y as f32) / N as f32;
                rgba.extend_from_slice(&cloud_texel(p));
            }
        }
        let tex = world.add_texture(&texture_data(
            &Image {
                width: N,
                height: N,
                rgba,
            },
            true,
        ));
        let material = world.add_material(&StandardMaterial {
            base_color_texture: Some(tex),
            unlit: true,
            double_sided: true,
            alpha_mode: AlphaMode::Blend,
            ..Default::default()
        });
        let mut cap = Builder::new();
        const GRID: u32 = 48;
        for j in 0..=GRID {
            for i in 0..=GRID {
                let uv = Vec2::new(i as f32, j as f32) / GRID as f32;
                let p = uv * 2. - Vec2::ONE;
                let r = p.length();
                let alpha = ((1. - r) * 3.2).clamp(0., 1.);
                let k = cap.vertex(
                    Vec3::new(p.x * 1450., 330. - 290. * r * r, p.y * 1450.),
                    -Vec3::Y,
                    uv,
                    Vec4::new(1., 1., 1., alpha),
                );
                if i > 0 && j > 0 && r < 1.08 {
                    cap.quad(k - GRID - 2, k - 1, k, k - GRID - 1);
                }
            }
        }
        Self {
            mesh: world.add_mesh(&cap.build()),
            material,
        }
    }
    pub fn instance(&self, eye: Vec3, elevation: f32, time: f32) -> Instance {
        let tint = Vec3::new(1.16, 0.60, 0.34).lerp(
            Vec3::new(0.94, 1.05, 1.22),
            ((elevation - 3.) / 26.).clamp(0., 1.),
        );
        let transform = Mat4::from_translation(eye) * Mat4::from_rotation_y(time * 0.0007);
        crate::view::inst(self.mesh, self.material, transform, tint, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crusader_sim::maps::{MapId, spec};

    #[test]
    fn horizon_meets_the_map_and_leaves_open_water() {
        for id in [MapId::Hattin, MapId::Acre] {
            let terrain = Terrain::generate(&spec(id));
            let hills = foothills(&terrain);
            let side_len = hills.positions.len() / 4;
            let mut water = false;
            for side in hills.positions.chunks_exact(side_len) {
                for (i, p) in side[..terrain.n].iter().enumerate() {
                    assert!((p.y - terrain.height(p.x, p.z)).abs() < 0.001);
                    if terrain.has_sea && p.y < WATER_LEVEL - 0.31 {
                        water = true;
                        assert!(
                            side.iter()
                                .skip(i)
                                .step_by(terrain.n)
                                .all(|v| v.y < WATER_LEVEL)
                        );
                    }
                }
            }
            assert_eq!(water, terrain.has_sea);
            assert!(hills.normals.iter().all(|n| n.is_normalized() && n.y > 0.));
            assert!(
                hills
                    .indices
                    .iter()
                    .all(|&i| (i as usize) < hills.positions.len())
            );
        }
    }

    #[test]
    fn sky_has_clear_and_cloudy_regions() {
        let opacity = (0..64).flat_map(|x| {
            (0..64).map(move |y| cloud_texel(Vec2::new(x as f32, y as f32) / 64.)[3])
        });
        assert!(opacity.clone().any(|a| a < 190));
        assert!(opacity.clone().any(|a| a > 240));
    }
}
