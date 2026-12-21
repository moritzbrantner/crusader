//! A battlefield in the render world: the terrain in chunks under the layered ground material
//! (its splat masks from the simulation's ground kinds), the sea, the masonry and domes merged
//! per material and area, tents and palisades, and every prop as a retained instance (market
//! awnings each in their own dye, standing grain laid along its slope, camp standards in their
//! side's painted arms).

use std::collections::HashMap;

use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use noise_kernels::{Lattice, simplex2};
use render_engine::mesh::MeshData;
use render_engine::world::MaterialId;
use render_engine::world::{Appearance, Instance, InstanceId, MeshId, ShadowCasting, World};

use crusader_sim::Team;
use crusader_sim::layout::{Block, BlockKind, Layout, PropKind, Stone};
use crusader_sim::terrain::{Ground, Terrain, WATER_LEVEL};

use crate::content::Materials;
use crate::mesh::{Builder, cuboid, lathe, srgb};
use crate::props::{self, Model};

pub struct Scenery {
    pub instances: Vec<InstanceId>,
    meshes: Vec<MeshId>,
    grass: Vec<render_engine::world::GrassTileId>,
    /// Prop models by kind, for dynamic banners and debug.
    pub models: HashMap<PropKind, Model>,
}

fn instance(mesh: MeshId, material: MaterialId, m: Mat4, shadow: bool) -> Instance {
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
        appearance: Appearance::DEFAULT,
        previous_world_from_local: None,
    }
}

/// The layer a ground kind is drawn with (index into textures::TERRAIN_LAYERS).
fn layer_of(g: Ground) -> usize {
    match g {
        Ground::Dirt => 0,
        Ground::Sand | Ground::Beach => 1,
        Ground::DryGrass => 2,
        Ground::Grass => 3,
        Ground::Field => 4,
        Ground::Scree => 5,
        Ground::Rock => 6,
    }
}

const CHUNK: usize = 32;

fn terrain_chunks(world: &mut World, terrain: &Terrain) -> Vec<MeshId> {
    let n = terrain.n;
    // Per-sample layer weights, softened over the neighbours.
    let mut weights = vec![[0.0f32; 7]; n * n];
    for j in 0..n {
        for i in 0..n {
            let mut w = [0.0f32; 7];
            for dj in -1i32..=1 {
                for di in -1i32..=1 {
                    let (x, y) = (
                        (i as i32 + di).clamp(0, n as i32 - 1) as usize,
                        (j as i32 + dj).clamp(0, n as i32 - 1) as usize,
                    );
                    let k = if di == 0 && dj == 0 { 2.0 } else { 1.0 };
                    w[layer_of(terrain.ground[y * n + x])] += k;
                }
            }
            let sum: f32 = w.iter().sum();
            for v in &mut w {
                *v /= sum;
            }
            weights[j * n + i] = w;
        }
    }
    let mut meshes = Vec::new();
    let cells = n - 1;
    let chunks = cells.div_ceil(CHUNK);
    for cj in 0..chunks {
        for ci in 0..chunks {
            let (i0, j0) = (ci * CHUNK, cj * CHUNK);
            let (i1, j1) = ((i0 + CHUNK).min(cells), (j0 + CHUNK).min(cells));
            let w = i1 - i0 + 1;
            let mut mesh = MeshData::default();
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let p = terrain.sample_pos(i, j);
                    let h = terrain.at(i, j);
                    mesh.positions.push(Vec3::new(p.x, h, p.y));
                    mesh.normals.push(terrain.normal(p.x, p.y));
                    mesh.uvs.push(p / 3.0);
                    const SOIL: Lattice = Lattice::new(0x6719);
                    let patch =
                        |scale: f64| simplex2(&SOIL, p.x as f64 / scale, p.y as f64 / scale) as f32;
                    let shade = 0.86 + 0.21 * patch(26.) + 0.14 * patch(7.);
                    mesh.colors.push(Vec4::new(shade, shade, shade, 1.));
                    let wt = weights[j * n + i];
                    // Sequential covers: each overlay covers what is below by its share of
                    // everything up to it.
                    let mut acc = wt[0];
                    let mut cover = [0u8; 7];
                    for k in 1..7 {
                        acc += wt[k];
                        cover[k] = if acc > 1e-5 {
                            ((wt[k] / acc) * 255.0).round() as u8
                        } else {
                            0
                        };
                    }
                    mesh.surface_mask
                        .push([cover[1], cover[2], cover[3], cover[4]]);
                    mesh.surface_mask_1.push([cover[5], cover[6], 0, 0]);
                }
            }
            for j in 0..(j1 - j0) {
                for i in 0..(i1 - i0) {
                    let a = (j * w + i) as u32;
                    let b = a + 1;
                    let c = a + w as u32;
                    let d = c + 1;
                    // The B–C diagonal, as physics-engine splits cells: ACB and BCD.
                    mesh.indices.extend_from_slice(&[a, c, b, b, c, d]);
                }
            }
            meshes.push(world.add_mesh(&mesh));
        }
    }
    meshes
}

fn stone_material(m: &Materials, s: Stone) -> MaterialId {
    match s {
        Stone::Ashlar => m.ashlar,
        Stone::Basalt => m.basalt,
        Stone::Plaster => m.plaster,
        Stone::MudBrick => m.mudbrick,
        Stone::Wood => m.wood,
        Stone::Canvas(_) => m.canvas,
        Stone::Rubble => m.rubble,
        Stone::Lead => m.lead,
    }
}

fn block_matrix(b: &Block) -> Mat4 {
    Mat4::from_rotation_translation(Quat::from_rotation_y(b.yaw), b.center)
}

/// A dome over a roof: a drum (octagonal under a great dome) and the cupola, its box `b`
/// (`half.x` the radius, the cupola a hemisphere over whatever height the drum leaves). The
/// drum goes into `drum`, the cupola into `cupola`, both in world space.
fn dome(b: &Block, drum: &mut Builder, cupola: &mut Builder) {
    let r = b.half.x;
    let bottom = b.center.y - b.half.y;
    let drum_h = (b.half.y * 2.0 - r).max(0.05);
    let at = Vec3::new(b.center.x, bottom, b.center.z);
    let great = r > 4.0;
    let sides = if great { 8 } else { 20 };
    let lip = r * 1.04;
    drum.append(
        &lathe(
            &[(r, 0.0), (r, drum_h), (lip, drum_h), (lip, drum_h + 0.08)],
            sides,
            Vec4::ONE,
            false,
        ),
        Mat4::from_translation(at),
    );
    // A hemisphere, a touch pointed at the crown as the Levant builds them.
    let rings = 10;
    let profile: Vec<(f32, f32)> = (0..=rings)
        .map(|k| {
            let a = k as f32 / rings as f32 * std::f32::consts::FRAC_PI_2;
            let rad = (r * a.cos()).max(0.001);
            let y = drum_h + 0.08 + r * a.sin() * (1.0 + 0.12 * a.sin().powi(4));
            (rad, y)
        })
        .collect();
    cupola.append(
        &lathe(&profile, 24, Vec4::ONE, false),
        Mat4::from_translation(at),
    );
    if great {
        // A finial on the crown.
        cupola.append(
            &lathe(
                &[
                    (0.25, 0.0),
                    (0.18, 0.4),
                    (0.3, 0.7),
                    (0.05, 1.5),
                    (0.001, 1.6),
                ],
                8,
                Vec4::ONE,
                false,
            ),
            Mat4::from_translation(at + Vec3::Y * (drum_h + 0.08 + r * 1.12 - 0.1)),
        );
    }
}

/// The dye of a market stall's awning, by where it stands.
fn awning_dye(p: Vec3) -> Vec3 {
    const DYES: [Vec3; 5] = [
        Vec3::new(0.62, 0.1, 0.06),
        Vec3::new(0.12, 0.22, 0.55),
        Vec3::new(0.14, 0.42, 0.2),
        Vec3::new(0.85, 0.55, 0.12),
        Vec3::new(0.42, 0.14, 0.34),
    ];
    let h = ((p.x * 12.9898 + p.z * 78.233).sin() * 43758.545)
        .fract()
        .abs();
    DYES[(h * DYES.len() as f32) as usize % DYES.len()]
}

/// A ridge tent over a block's footprint, striped in its team's colours.
fn tent(b: &Block, team: Team) -> Builder {
    let mut out = Builder::new();
    let h = b.half;
    let (stripe, base) = match team {
        Team::Crusaders => (srgb(150, 22, 20), srgb(232, 226, 210)),
        Team::Saracens => (srgb(30, 90, 50), srgb(214, 196, 140)),
    };
    let wall = 0.55;
    let ground = -h.y;
    let top = h.y;
    // Low walls.
    for side in [-1.0f32, 1.0] {
        let n = Vec3::new(side, 0.0, 0.0);
        let a = out.vertex(Vec3::new(side * h.x, ground, -h.z), n, Vec2::ZERO, stripe);
        let bb = out.vertex(Vec3::new(side * h.x, ground, h.z), n, Vec2::X, stripe);
        let c = out.vertex(
            Vec3::new(side * h.x, ground + wall, h.z),
            n,
            Vec2::ONE,
            stripe,
        );
        let d = out.vertex(
            Vec3::new(side * h.x, ground + wall, -h.z),
            n,
            Vec2::Y,
            stripe,
        );
        if side > 0.0 {
            out.quad(a, d, c, bb)
        } else {
            out.quad(a, bb, c, d)
        }
        // Sag between sewn panels, with a tighter seam over each rope.
        let panels = 6;
        let height = top - ground - wall;
        let slope = Vec3::new(side * height, h.x, 0.).normalize();
        for panel in 0..panels {
            let first = out.positions.len() as u32;
            for row in 0..=6 {
                let t = row as f32 / 6.;
                for col in 0..=6 {
                    let u = col as f32 / 6.;
                    let z = h.z * (2. * (panel as f32 + u) / panels as f32 - 1.);
                    let bow = (std::f32::consts::PI * t).sin();
                    let sag = bow
                        * (0.095 + 0.065 * (std::f32::consts::PI * u).sin())
                        * (1. - (z / h.z).powi(8));
                    let pos = Vec3::new(side * h.x * (1. - t), ground + wall + height * t, z)
                        - slope * sag;
                    let n = (slope + Vec3::Z * (0.18 * bow * (std::f32::consts::PI * u).cos()))
                        .normalize();
                    let dye = if row == 0 || row == 6 {
                        stripe
                    } else if col == 0 || col == 6 {
                        base * 0.68
                    } else {
                        base
                    };
                    let idx = out.vertex(pos, n, Vec2::new(z, t * height), dye.with_w(1.));
                    if row > 0 && col > 0 {
                        if side > 0. {
                            out.quad(idx - 8, idx - 1, idx, idx - 7)
                        } else {
                            out.quad(idx - 8, idx - 7, idx, idx - 1)
                        }
                    }
                }
            }
            debug_assert_eq!(out.positions.len() as u32 - first, 49);
        }
        let cord = srgb(148, 116, 75);
        for z in [-h.z, 0., h.z] {
            let peg = Vec3::new(side * (h.x + 0.65), ground, z);
            let edge = Vec3::new(side * h.x, ground + wall, z);
            out.append(
                &crate::mesh::limb(0.018, 0.018, peg.distance(edge), 5, cord),
                crate::mesh::along(edge, peg),
            );
            out.append(
                &cuboid(Vec3::new(0.033, 0.13, 0.033), srgb(87, 57, 38), 1.),
                Mat4::from_translation(peg),
            );
        }
    }
    // Gable ends (one with a dark doorway).
    for end in [-1.0f32, 1.0] {
        let n = Vec3::new(0.0, 0.0, end);
        let z = end * h.z;
        let pts = [
            Vec3::new(-h.x, ground, z),
            Vec3::new(h.x, ground, z),
            Vec3::new(h.x, ground + wall, z),
            Vec3::new(0.0, top, z),
            Vec3::new(-h.x, ground + wall, z),
        ];
        let center = out.vertex(Vec3::new(0.0, (ground + top) * 0.5, z), n, Vec2::ZERO, base);
        let ids: Vec<u32> = pts
            .iter()
            .map(|p| out.vertex(*p, n, p.truncate(), base))
            .collect();
        for k in 0..5 {
            let (i, j) = (ids[k], ids[(k + 1) % 5]);
            if end > 0.0 {
                out.tri(center, i, j)
            } else {
                out.tri(center, j, i)
            }
        }
        // Doorway flap.
        let dark = Vec4::new(0.08, 0.06, 0.05, 1.0);
        let dz = z + end * 0.02;
        let a = out.vertex(Vec3::new(-0.45, ground, dz), n, Vec2::ZERO, dark);
        let bb = out.vertex(Vec3::new(0.45, ground, dz), n, Vec2::ZERO, dark);
        let c = out.vertex(
            Vec3::new(0.0, ground + (top - ground) * 0.7, dz),
            n,
            Vec2::ZERO,
            dark,
        );
        if end > 0.0 {
            out.tri(a, bb, c)
        } else {
            out.tri(a, c, bb)
        }
    }
    let oak = srgb(104, 71, 41);
    out.append(
        &cuboid(Vec3::new(0.043, 0.049, h.z + 0.18), oak, 1.),
        Mat4::from_translation(Vec3::Y * top),
    );
    out
}

/// Doors, windows and a parapet for a flat-roofed house.
fn house_details(b: &Block, dark: &mut Builder, trim: &mut Builder, seed: u32) {
    let m = block_matrix(b);
    let h = b.half;
    let ground = -h.y;
    // Parapet.
    for (c, s) in [
        (
            Vec3::new(0.0, h.y + 0.2, h.z - 0.12),
            Vec3::new(h.x, 0.2, 0.12),
        ),
        (
            Vec3::new(0.0, h.y + 0.2, -h.z + 0.12),
            Vec3::new(h.x, 0.2, 0.12),
        ),
        (
            Vec3::new(h.x - 0.12, h.y + 0.2, 0.0),
            Vec3::new(0.12, 0.2, h.z),
        ),
        (
            Vec3::new(-h.x + 0.12, h.y + 0.2, 0.0),
            Vec3::new(0.12, 0.2, h.z),
        ),
    ] {
        trim.append(&cuboid(s, Vec4::ONE, 1.0), m * Mat4::from_translation(c));
    }
    // A door on the front, windows around.
    let door_x = ((seed % 5) as f32 / 4.0 - 0.5) * (h.x - 1.0).max(0.0);
    let door_y = ground + 0.6 + 1.0;
    dark.append(
        &cuboid(Vec3::new(0.5, 1.0, 0.05), Vec4::ONE, 1.0),
        m * Mat4::from_translation(Vec3::new(door_x, door_y, h.z + 0.02)),
    );
    let wy = (ground + 0.6 + 2.0).min(h.y - 0.6);
    if h.y * 2.0 > 2.8 {
        for (k, x) in [-0.6f32, 0.6].into_iter().enumerate() {
            if (seed >> k) & 1 == 1 {
                dark.append(
                    &cuboid(Vec3::new(0.25, 0.35, 0.05), Vec4::ONE, 1.0),
                    m * Mat4::from_translation(Vec3::new(x * h.x, wy, -h.z - 0.02)),
                );
            }
            if (seed >> (k + 2)) & 1 == 1 {
                dark.append(
                    &cuboid(Vec3::new(0.05, 0.35, 0.25), Vec4::ONE, 1.0),
                    m * Mat4::from_translation(Vec3::new(h.x + 0.02, wy, x * h.z)),
                );
            }
        }
    }
}

fn palisade(b: &Block, out: &mut Builder) {
    let m = block_matrix(b);
    let n = (b.half.x * 2.0 / 0.32).ceil() as usize;
    for k in 0..n {
        let x = -b.half.x + (k as f32 + 0.5) * b.half.x * 2.0 / n as f32;
        let tall = b.half.y * 2.0 + 0.3 + ((k * 7) % 5) as f32 * 0.08;
        let log = crate::mesh::lathe(
            &[(0.15, 0.0), (0.15, tall - 0.35), (0.01, tall)],
            6,
            Vec4::ONE,
            false,
        );
        out.append(
            &log,
            m * Mat4::from_translation(Vec3::new(x, -b.half.y - 0.3, 0.0)),
        );
    }
}

impl Scenery {
    pub fn build(
        world: &mut World,
        m: &Materials,
        terrain: &Terrain,
        layout: &Layout,
        skip: &dyn Fn(PropKind) -> bool,
        houses: Option<&crate::houses::HouseKit>,
    ) -> Self {
        let mut instances = Vec::new();
        let mut meshes = Vec::new();
        // Terrain.
        for mesh in terrain_chunks(world, terrain) {
            meshes.push(mesh);
            instances.push(world.add_instance(instance(mesh, m.terrain, Mat4::IDENTITY, true)));
        }
        let ridges = world.add_mesh(&crate::atmosphere::foothills(terrain));
        meshes.push(ridges);
        instances.push(world.add_instance(instance(ridges, m.rock, Mat4::IDENTITY, false)));
        // The sea, out to the horizon.
        if terrain.has_sea {
            let mut sea = MeshData::shape(render_engine::mesh::Shape::Plane(Vec2::splat(24000.0)));
            sea.colors.clear();
            let mesh = world.add_mesh(&sea);
            meshes.push(mesh);
            instances.push(world.add_instance(instance(
                mesh,
                m.water,
                Mat4::from_translation(Vec3::Y * WATER_LEVEL),
                false,
            )));
        }
        // Masonry merged per material and 64 m area.
        let mut groups: HashMap<(MaterialId, i32, i32), Builder> = HashMap::new();
        let mut canvas: HashMap<(i32, i32), Builder> = HashMap::new();
        let mut dark = Builder::new();
        let area = |p: Vec3| ((p.x / 64.0).floor() as i32, (p.z / 64.0).floor() as i32);
        for (k, b) in layout.blocks.iter().enumerate() {
            let key = area(b.center);
            match (b.kind, b.stone) {
                (BlockKind::Tent, Stone::Canvas(team)) => {
                    canvas
                        .entry(key)
                        .or_default()
                        .append(&tent(b, team), block_matrix(b));
                }
                (BlockKind::Palisade, _) => {
                    palisade(b, groups.entry((m.wood, key.0, key.1)).or_default());
                }
                (BlockKind::Dome, stone) => {
                    let (mut drum, mut cupola) = (Builder::new(), Builder::new());
                    dome(b, &mut drum, &mut cupola);
                    let (drum_mat, cupola_mat) = match stone {
                        Stone::Lead => (m.ashlar, m.lead),
                        s => (stone_material(m, s), stone_material(m, s)),
                    };
                    groups
                        .entry((drum_mat, key.0, key.1))
                        .or_default()
                        .append(&drum, Mat4::IDENTITY);
                    groups
                        .entry((cupola_mat, key.0, key.1))
                        .or_default()
                        .append(&cupola, Mat4::IDENTITY);
                }
                _ => {
                    let mat = stone_material(m, b.stone);
                    if let Some(hk) = houses.filter(|_| crate::houses::HouseKit::fits(b)) {
                        let roofs = groups.entry((mat, key.0, key.1)).or_default();
                        hk.build(world, terrain, b, k as u32, roofs, &mut instances, mat);
                        continue;
                    }
                    let g = groups.entry((mat, key.0, key.1)).or_default();
                    g.append(&cuboid(b.half, Vec4::ONE, 1.0), block_matrix(b));
                    if b.kind == BlockKind::House && b.half.y > 1.0 {
                        let mut trim = Builder::new();
                        house_details(b, &mut dark, &mut trim, k as u32 * 2654435761);
                        groups
                            .entry((mat, key.0, key.1))
                            .or_default()
                            .append(&trim, Mat4::IDENTITY);
                    }
                }
            }
        }
        for ((mat, _, _), b) in groups {
            let mesh = world.add_mesh(&b.build());
            meshes.push(mesh);
            instances.push(world.add_instance(instance(mesh, mat, Mat4::IDENTITY, true)));
        }
        for (_, b) in canvas {
            let mesh = world.add_mesh(&b.build());
            meshes.push(mesh);
            instances.push(world.add_instance(instance(mesh, m.canvas, Mat4::IDENTITY, true)));
        }
        if !dark.is_empty() {
            let mesh = world.add_mesh(&dark.build());
            meshes.push(mesh);
            instances.push(world.add_instance(instance(mesh, m.dark, Mat4::IDENTITY, false)));
        }
        // Props.
        let mut models: HashMap<PropKind, Model> = HashMap::new();
        for prop in layout.props.iter().filter(|p| !skip(p.kind)) {
            let kind = match prop.kind {
                PropKind::Banner(_) => PropKind::Banner(Team::Crusaders),
                k => k,
            };
            let model = models
                .entry(kind)
                .or_insert_with(|| props::build(world, m, kind, terrain.biome));
            // Standing grain follows the slope it grows on, sunk a little so no edge floats.
            let lie = if prop.kind == PropKind::Crops {
                Quat::from_rotation_arc(Vec3::Y, terrain.normal(prop.pos.x, prop.pos.z))
            } else {
                Quat::IDENTITY
            };
            let sink = if prop.kind == PropKind::Crops {
                Vec3::Y * 0.12
            } else {
                Vec3::ZERO
            };
            let mat = Mat4::from_scale_rotation_translation(
                Vec3::splat(prop.scale),
                lie * Quat::from_rotation_y(prop.yaw),
                prop.pos - sink,
            );
            for part in &model.parts {
                let mut inst = instance(part.mesh, part.material, mat, part.shadow);
                if part.dyed {
                    inst.appearance.tint = awning_dye(prop.pos);
                }
                instances.push(world.add_instance(inst));
            }
            if let PropKind::Banner(team) = prop.kind {
                // A camp standard hanging from its crossbar in the side's painted arms.
                let phase = prop.pos.x * 0.37 + prop.pos.z * 0.11;
                let cloth = world.add_mesh(&props::standard_mesh(phase));
                meshes.push(cloth);
                instances.push(world.add_instance(instance(
                    cloth,
                    m.arms.standard(team),
                    mat * Mat4::from_translation(Vec3::new(0.06, 5.28, 0.0)),
                    true,
                )));
            }
        }
        let grass = grass_field(world, terrain, layout);
        Self {
            instances,
            meshes,
            models,
            grass,
        }
    }

    pub fn remove(self, world: &mut World) {
        for id in self.instances {
            world.remove_instance(id);
        }
        for tile in self.grass {
            world.remove_grass_tile(tile);
        }
        for mesh in self.meshes {
            world.remove_mesh(mesh);
        }
        for (_, model) in self.models {
            for part in model.parts {
                world.remove_mesh(part.mesh);
            }
        }
    }
}

/// The grass the engine grows on the GPU over the playable ground: green meadow on grassland,
/// tall dry grass on the dry slopes, short grass in the fields, by the ground kinds.
fn grass_field(
    world: &mut World,
    terrain: &Terrain,
    layout: &Layout,
) -> Vec<render_engine::world::GrassTileId> {
    use render_engine::grass::{GrassSpecies, GrassTile, TileSplit};
    let arid = matches!(
        terrain.biome,
        crusader_sim::maps::Biome::Arid | crusader_sim::maps::Biome::Desert
    );
    let dry = GrassSpecies {
        height: if arid { [0.25, 0.6] } else { [0.35, 0.8] },
        density: if arid { 160.0 } else { 260.0 },
        clumping: 0.48,
        cover_clumping: 0.54,
        ..GrassSpecies::TALL_DRY
    };
    let meadow = GrassSpecies {
        dryness: 0.38,
        tip_color: Vec3::new(0.20, 0.29, 0.073),
        dry_color: Vec3::new(0.41, 0.30, 0.12),
        root_occlusion: 0.72,
        height: [0.18, 0.52],
        broad_blades: 0.13,
        clumping: 0.38,
        cover_clumping: 0.44,
        ..GrassSpecies::MEADOW
    };
    let short = GrassSpecies {
        cover_clumping: 0.34,
        ..GrassSpecies::SHORT
    };
    world.set_grass_species(&[meadow, dry, short]);
    let n = terrain.n;
    let share = |i: usize, j: usize| -> [f32; 3] {
        let mut w = [0.0f32; 3];
        for dj in -1i32..=1 {
            for di in -1i32..=1 {
                let (x, y) = (
                    (i as i32 + di).clamp(0, n as i32 - 1) as usize,
                    (j as i32 + dj).clamp(0, n as i32 - 1) as usize,
                );
                match terrain.ground[y * n + x] {
                    Ground::Grass => w[0] += 1.0,
                    Ground::DryGrass => w[1] += 1.0,
                    Ground::Field => w[2] += 1.0,
                    _ => {}
                }
            }
        }
        w.map(|v| v / 9.0)
    };
    let half = layout_extent(layout).max(150.0);
    let cells_per_tile = 16usize;
    let tile = terrain.cell * cells_per_tile as f32;
    let first = ((terrain.half_size() - half) / terrain.cell)
        .floor()
        .max(0.0) as usize;
    let last = (((terrain.half_size() + half) / terrain.cell).ceil() as usize).min(n - 1);
    let mut tiles = Vec::new();
    let mut tj = first;
    while tj + cells_per_tile <= last {
        let mut ti = first;
        while ti + cells_per_tile <= last {
            let samples = cells_per_tile + 1;
            let mut heights = Vec::with_capacity(samples * samples);
            let mut coverage = Vec::with_capacity(samples * samples);
            let mut any = false;
            for j in tj..tj + samples {
                for i in ti..ti + samples {
                    heights.push(terrain.at(i, j));
                    let w = share(i, j);
                    let c = grass_cover(terrain.sample_pos(i, j), w, arid);
                    any |= c.iter().any(|&v| v > 0);
                    coverage.push([c[0], c[1], c[2], 0]);
                }
            }
            if any {
                tiles.push(world.add_grass_tile(&GrassTile {
                    origin: terrain.sample_pos(ti, tj),
                    size: tile,
                    samples: samples as u32,
                    heights,
                    coverage,
                    coverage_1: Vec::new(),
                    scatter: Vec::new(),
                    split: TileSplit::AntiDiagonal,
                }));
            }
            ti += cells_per_tile;
        }
        tj += cells_per_tile;
    }
    tiles
}

/// How far from the centre the battlefield's grass needs to reach.
fn layout_extent(_layout: &Layout) -> f32 {
    190.0
}

/// Two scales of growth break up the grass without moving roads or changing collisions.
/// Sample in metres so adjacent tiles agree and the patches stay fixed as the camera moves.
fn grass_cover(p: Vec2, shares: [f32; 3], arid: bool) -> [u8; 3] {
    if shares == [0.0; 3] {
        return [0; 3];
    }
    const FIELD: Lattice = Lattice::new(0x6772_6173_7301);
    let sample = |q: Vec2| simplex2(&FIELD, q.x as f64, q.y as f64) as f32;
    let swath = sample(p / 13.0);
    let detail = sample(Vec2::new(0.8 * p.x - 0.6 * p.y, 0.6 * p.x + 0.8 * p.y) / 5.3);
    let growth = (0.90 + 0.42 * swath + 0.24 * detail).clamp(0.25, 1.0);
    [
        shares[0] * 0.95,
        shares[1] * if arid { 0.6 } else { 0.85 },
        shares[2] * 0.8,
    ]
    .map(|v| (v * growth * 255.0).round() as u8)
}

#[test]
fn grass_breaks_up_within_meadows_and_dry_slopes_without_spilling_onto_roads() {
    for (species, arid) in [(0, false), (1, true), (2, false)] {
        let mut shares = [0.0; 3];
        shares[species] = 1.0;
        let mut low = u8::MAX;
        let mut high = 0;
        for i in -32..32 {
            let at = Vec2::new(i as f32 * 2.0, 12.0);
            let coverage = grass_cover(at, shares, arid);
            assert_eq!(grass_cover(at, [0.0; 3], arid), [0; 3]);
            assert_eq!(coverage[(species + 1) % 3], 0);
            low = low.min(coverage[species]);
            high = high.max(coverage[species]);
        }
        assert!(low > 0 && high - low > 40);
    }
}
