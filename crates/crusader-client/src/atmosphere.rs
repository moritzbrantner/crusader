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

const ROCK: Lattice = Lattice::new(0x5ca1_d17e);

/// How far a range stands up at `p`, and its relief: 1 on a crest, 0 in a gully. Crests wander
/// and break up into spurs, finer ones only where the coarser stand high, as rain cuts them.
fn ranges(p: Vec2) -> (f32, f32) {
    let bend = Vec2::new(noise(&ROCK, p / 230.), noise(&ROCK, p.perp() / 230. + 7.3)) * 34.;
    let p = p + bend;
    let massif = (0.52 + 0.48 * noise(&ROCK, p / 390.)).clamp(0., 1.);
    let (mut sum, mut whole, mut above) = (0., 0., 1.0f32);
    for (size, share) in [(210., 1.0), (92., 0.52), (43., 0.27), (19., 0.12)] {
        // Rounded, not knife-edged: these are limestone hills, not alps.
        let crest = 1.12 - (noise(&ROCK, p / size).powi(2) + 0.0144).sqrt();
        sum += share * crest * above;
        whole += share;
        above = crest.clamp(0., 1.);
    }
    (massif * massif, sum / whole)
}

// Each nested square follows the last row of the heightfield. Extend submerged
// shores below sea level so the Mediterranean stays open in every direction.
pub fn foothills(t: &Terrain) -> MeshData {
    const ROWS: usize = 64;
    let half = t.half_size();
    let mut mesh = Builder::new();
    let width = t.n;
    // Bare rock, and the dry growth or scree that lies on gentler slopes.
    let (rock, slope) = match t.biome {
        Biome::Green => (Vec3::new(0.43, 0.42, 0.36), Vec3::new(0.27, 0.33, 0.17)),
        Biome::Coastal => (Vec3::new(0.52, 0.47, 0.38), Vec3::new(0.42, 0.39, 0.23)),
        _ => (Vec3::new(0.55, 0.51, 0.44), Vec3::new(0.66, 0.60, 0.46)),
    };
    let sides = [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y];
    let edge = |side: usize, i: usize| {
        sides[side] * half + sides[side].perp() * (i as f32 * t.cell - half)
    };
    // The heights round the field's edge, one side after the other, and their running sum.
    let ring: Vec<f32> = (0..4 * (width - 1))
        .map(|k| edge(k / (width - 1), k % (width - 1)))
        .map(|p| t.height(p.x, p.y))
        .collect();
    let mut sums = vec![0.0f64];
    for h in ring.iter().cycle().take(ring.len() * 3) {
        sums.push(sums[sums.len() - 1] + f64::from(*h));
    }
    // A bump on the edge must not run on outward as a pleat: the further out, the wider the
    // stretch of the edge whose mean goes on there.
    let mean = |k: usize, reach: f32| {
        let wide = ((reach / t.cell) as usize).min(ring.len() / 2);
        let k = k + ring.len();
        ((sums[k + wide + 1] - sums[k - wide]) / (2 * wide + 1) as f64) as f32
    };
    for side in 0..4 {
        let start = mesh.positions.len();
        for j in 0..=ROWS {
            let u = j as f32 / ROWS as f32;
            let distance = 640. * u.powf(1.7);
            for i in 0..width {
                let k = side * (width - 1) + i;
                let h = ring[k % ring.len()];
                let p = edge(side, i) * (1. + distance / half);
                let land = if t.has_sea {
                    ((h - WATER_LEVEL + 0.3) / 4.).clamp(0., 1.)
                } else {
                    1.
                };
                let smooth = mean(k, distance * 0.7);
                let h = if land > 0. { smooth } else { smooth.min(h) };
                let out = distance / 640.;
                let (massif, relief) = ranges(p);
                let rise = 6. + 30. * relief + 125. * massif * (0.3 + 0.7 * relief);
                let rise = rise * out.powf(0.62);
                let y = h * (1. - out) + land * rise - (1. - land) * distance * 0.22;
                // How deep in a gully it lies; the slopes are coloured once they are known.
                mesh.vertex(
                    Vec3::new(p.x, y, p.y),
                    Vec3::Y,
                    p / 30.,
                    Vec4::splat(relief),
                );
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
                let n = across.cross(out).normalize_or(Vec3::Y);
                let k = start + j * width + i;
                mesh.normals[k] = n;
                let (at, relief) = (mesh.positions[k], mesh.colors[k].x);
                let ground = Vec2::new(at.x, at.z);
                // Beds of rock crop out level along the steep faces.
                let bed = (at.y * 0.42 + 2.5 * noise(&ROCK, ground / 90.)).sin();
                let gentle = ((n.y - 0.80) / 0.13).clamp(0., 1.);
                let bare = rock * (0.94 + 0.10 * bed);
                let tint = bare.lerp(slope, gentle * (0.75 + 0.25 * noise(&ROCK, ground / 41.)));
                let shade = 0.62 + 0.42 * relief + 0.08 * noise(&ROCK, ground / 23.);
                mesh.colors[k] = (tint * shade).extend(1.);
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
