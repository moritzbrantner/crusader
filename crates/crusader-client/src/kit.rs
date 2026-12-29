//! The pieces of `assets/scenery/kit.glb`, which `art/scenery` models for the desktop and the
//! browser alike: tents, goods, siege engines, palisade logs, trees. A piece has up to three
//! levels of detail and one mesh per surface. Every vertex names its surface in its colour's
//! alpha and carries baked occlusion in its colour; cloth in a side's dye is drawn apart, tinted
//! by its instance.

use std::collections::HashMap;

use glam::{Mat4, Vec2, Vec3, Vec4};
use render_engine::material::{AlphaMode, ParallaxFade, StandardMaterial, TextureData};
use render_engine::mesh::MeshData;
use render_engine::wind::{FoliageWind, WindWeights};
use render_engine::world::{
    Appearance, Instance, InstanceId, MaterialId, MeshId, ShadowCasting, World,
};
use serde_json::Value;

use crate::packed;
use crate::rigged::{Trs, cut};
use crate::textures::{Image, decode, texture_data};

const GLB: &[u8] = include_bytes!("../assets/scenery/kit.glb");
const LEAVES: &[u8] = include_bytes!("../assets/scenery/foliage.webp");

/// A surface of the kit: its files, metres a repeat, roughness and metalness.
struct Surface {
    color: &'static [u8],
    detail: &'static [u8],
    metres: f32,
    roughness: f32,
    metallic: f32,
}

macro_rules! surface {
    ($name:literal, $metres:literal, $roughness:literal, $metallic:literal) => {
        Surface {
            color: include_bytes!(concat!("../assets/scenery/", $name, ".webp")),
            detail: include_bytes!(concat!("../assets/scenery/", $name, "_d.webp")),
            metres: $metres,
            roughness: $roughness,
            metallic: $metallic,
        }
    };
}

/// In the order of `meshlib.LAYERS` and `manifest.json`.
const SURFACES: [Surface; 16] = [
    surface!("ashlar", 2.4, 0.9, 0.0),
    surface!("smallstone", 2.4, 0.9, 0.0),
    surface!("basalt", 2.4, 0.82, 0.0),
    surface!("rubble", 2.2, 0.93, 0.0),
    surface!("plaster", 3.2, 0.94, 0.0),
    surface!("mudbrick", 2.4, 0.96, 0.0),
    surface!("planks", 1.5, 0.86, 0.0),
    surface!("timber", 1.2, 0.84, 0.0),
    surface!("canvas", 0.5, 0.93, 0.0),
    surface!("straw", 1.1, 0.88, 0.0),
    surface!("iron", 1.0, 0.5, 0.8),
    surface!("rock", 2.2, 0.92, 0.0),
    surface!("clay", 1.0, 0.74, 0.0),
    surface!("roof", 2.4, 0.97, 0.0),
    surface!("bark", 1.2, 0.95, 0.0),
    surface!("palmbark", 1.4, 0.94, 0.0),
];

/// What a vertex's alpha adds to its surface where the cloth takes its instance's dye.
const DYE: usize = 64;

struct Part {
    mesh: MeshId,
    material: MaterialId,
    dyed: bool,
}

struct Piece {
    levels: Vec<Vec<Part>>,
    center: Vec3,
    radius: f32,
}

pub struct Kit {
    pieces: Vec<Piece>,
    index: HashMap<String, usize>,
    pub leaf: MaterialId,
    /// One tuft of standing wheat, to sow fields with.
    pub wheat: MeshData,
    /// Cut stones to lay into walls, by name, each with its surface.
    stones: HashMap<String, (usize, MeshData)>,
    looks: Vec<Looks>,
}

/// One surface's materials.
struct Looks {
    /// On the kit's pieces.
    piece: MaterialId,
    /// On walls laid in courses: photographed stone in relief.
    wall: MaterialId,
    /// On masses without uvs of their own, mapped from the field: roofs, domes, field walls.
    mass: MaterialId,
}

/// Surfaces walls are built of, as indices into [`SURFACES`].
pub const ASHLAR: usize = 0;
pub const SMALLSTONE: usize = 1;
pub const BASALT: usize = 2;
pub const RUBBLE: usize = 3;
pub const PLASTER: usize = 4;
pub const MUDBRICK: usize = 5;
pub const EARTH: usize = 13;

/// How many metres of a wall one picture of a surface shows.
pub fn metres(surface: usize) -> f32 {
    SURFACES[surface].metres
}

/// The pieces walls are built of in one mesh with their courses.
const STONES: [&str; 5] = ["quoin0", "quoin1", "quoin2", "string_slab", "voussoir"];

/// The surface's normal map: `detail` holds normal x, normal y and height side by side.
fn normals(detail: &Image) -> Image {
    let (w, h) = (detail.width / 3, detail.height);
    let at = |x: u32, y: u32| detail.rgba[((y * detail.width + x) * 4) as usize];
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (nx, ny) = (at(x, y), at(x + w, y));
            let n = Vec2::new(f32::from(nx), f32::from(ny)) / 127.5 - 1.0;
            let z = (1.0 - n.length_squared()).max(0.0).sqrt();
            rgba.extend_from_slice(&[nx, ny, ((z * 0.5 + 0.5) * 255.0) as u8, 255]);
        }
    }
    Image {
        width: w,
        height: h,
        rgba,
    }
}

/// How deep the surface lies under its highest stones, white the deepest.
fn depths(detail: &Image) -> Image {
    let (w, h) = (detail.width / 3, detail.height);
    let deep = |x: u32, y: u32| 255 - detail.rgba[((y * detail.width + x + 2 * w) * 4) as usize];
    let rgba = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .flat_map(|(x, y)| [deep(x, y); 3].into_iter().chain([255]))
        .collect();
    Image {
        width: w,
        height: h,
        rgba,
    }
}

/// The leaf atlas, 4 × 4 cells. Averaging thins leaves out from afar until a palm is bare, so
/// every coarser copy of a cell gets back the share of it that its leaves cover.
fn leaf_atlas() -> TextureData {
    const CELLS: usize = 4;
    let mut atlas = texture_data(&decode(LEAVES), true);
    let (width, height) = (atlas.width as usize, atlas.height as usize);
    let mut covered = [0.0; CELLS * CELLS];
    for (level, texels) in atlas.levels.iter_mut().enumerate() {
        let (w, h) = ((width >> level).max(1), (height >> level).max(1));
        if w < CELLS * 2 || h < CELLS * 2 {
            break;
        }
        for (cell, full) in covered.iter_mut().enumerate() {
            let (x0, y0) = (cell % CELLS * w / CELLS, cell / CELLS * h / CELLS);
            let alphas: Vec<usize> = (0..h / CELLS)
                .flat_map(|y| (0..w / CELLS).map(move |x| ((y0 + y) * w + x0 + x) * 4 + 3))
                .collect();
            let share = |texels: &[u8], lift: f32| {
                let seen = |&&i: &&usize| f32::from(texels[i]) * lift > 127.0;
                alphas.iter().filter(seen).count() as f32 / alphas.len() as f32
            };
            if level == 0 {
                *full = share(texels, 1.0);
                continue;
            }
            let (mut low, mut high) = (1.0, 6.0);
            for _ in 0..12 {
                let lift = (low + high) * 0.5;
                if share(texels, lift) < *full {
                    low = lift;
                } else {
                    high = lift;
                }
            }
            for &i in &alphas {
                texels[i] = (f32::from(texels[i]) * high).min(255.0) as u8;
            }
        }
    }
    atlas
}

/// The surfaces' materials.
fn surfaces(world: &mut World) -> Vec<Looks> {
    let read = std::thread::scope(|scope| {
        let threads: Vec<_> = SURFACES
            .iter()
            .enumerate()
            .map(|(k, s)| {
                scope.spawn(move || {
                    let detail = decode(s.detail);
                    // Coursed stone is close enough to a player to want its joints sunk.
                    let relief = k <= BASALT;
                    (
                        texture_data(&decode(s.color), true),
                        texture_data(&normals(&detail), false),
                        relief.then(|| texture_data(&depths(&detail), false)),
                    )
                })
            })
            .collect();
        threads
            .into_iter()
            .map(|t| t.join().expect("a surface's thread"))
            .collect::<Vec<_>>()
    });
    SURFACES
        .iter()
        .zip(read)
        .map(|(s, (color, normal, depth))| {
            let plain = StandardMaterial {
                base_color_texture: Some(world.add_texture(&color)),
                normal_map_texture: Some(world.add_texture(&normal)),
                perceptual_roughness: s.roughness,
                metallic: s.metallic,
                double_sided: true,
                ..StandardMaterial::default()
            };
            let wall = StandardMaterial {
                double_sided: false,
                depth_map: depth.map(|d| world.add_texture(&d)),
                // Joints 3 cm deep.
                parallax_depth_scale: 0.03 / s.metres,
                max_parallax_layer_count: 10.0,
                parallax_fade: Some(ParallaxFade {
                    start: 7.0,
                    end: 22.0,
                }),
                ..plain
            };
            let mass = StandardMaterial {
                double_sided: false,
                sampling: crate::content::triplanar(s.metres),
                ..plain
            };
            Looks {
                piece: world.add_material(&plain),
                wall: world.add_material(&wall),
                mass: world.add_material(&mass),
            }
        })
        .collect()
}

/// A primitive's vertices in metres, as the file stores them otherwise.
fn read(
    json: &Value,
    buffers: &[Vec<u8>],
    primitive: &Value,
    place: Mat4,
) -> Result<MeshData, String> {
    let of = |accessor: &Value| {
        let accessor = accessor.as_u64().ok_or("a missing accessor")?;
        packed::numbers(json, buffers, accessor as usize)
    };
    let stream = |name: &str| of(&primitive["attributes"][name]);
    let turn = place.inverse().transpose();
    Ok(MeshData {
        positions: stream("POSITION")?
            .as_chunks::<3>()
            .0
            .iter()
            .map(|v| place.transform_point3(Vec3::from_array(*v)))
            .collect(),
        normals: stream("NORMAL")?
            .as_chunks::<3>()
            .0
            .iter()
            .map(|v| turn.transform_vector3(Vec3::from_array(*v)))
            .map(|n| n.normalize_or(Vec3::Y))
            .collect(),
        uvs: stream("TEXCOORD_0")?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|v| Vec2::from_array(*v))
            .collect(),
        colors: stream("COLOR_0")?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|v| Vec4::from_array(*v))
            .collect(),
        indices: of(&primitive["indices"])?
            .into_iter()
            .map(|i| i as u32)
            .collect(),
        ..MeshData::default()
    })
}

/// `mesh`'s share in the surface `tag` names, ready to draw.
fn solid(mesh: &MeshData, tag: usize) -> MeshData {
    let mut part = cut(mesh, |i| (mesh.colors[i].w * 255.0).round() as usize == tag);
    let metres = SURFACES[tag % DYE].metres;
    for uv in &mut part.uvs {
        // Metres over 64, so that they pack; the images' rows run downward.
        *uv = (*uv - 0.5) * 64.0 / metres * Vec2::new(1.0, -1.0);
    }
    for c in &mut part.colors {
        let shade = c.truncate();
        *c = if tag >= DYE {
            Vec3::splat(shade.dot(Vec3::splat(0.41)))
        } else {
            shade * 1.25
        }
        .extend(1.0);
    }
    part.generate_tangents().expect("a kit piece's uvs");
    part
}

/// `mesh`, leaf cards, with their colour's alpha as how far the wind moves them.
fn leaf(mut mesh: MeshData) -> MeshData {
    mesh.wind = mesh
        .colors
        .iter()
        .zip(&mesh.positions)
        .map(|(c, p)| {
            let sway = (c.w * 255.0) as u8;
            let phase = (p.x * 1.7 + p.z * 2.3).rem_euclid(1.0);
            [sway, sway, (phase * 255.0) as u8, 0]
        })
        .collect();
    for c in &mut mesh.colors {
        *c = (c.truncate() * 1.25).extend(1.0);
    }
    mesh
}

impl Kit {
    pub fn load(world: &mut World) -> Self {
        Self::read(world).expect("the scenery kit reads")
    }

    fn read(world: &mut World) -> Result<Self, String> {
        let looks = surfaces(world);
        let leaves = world.add_texture(&leaf_atlas());
        let leaf_material = world.add_material(
            &StandardMaterial {
                base_color_texture: Some(leaves),
                alpha_mode: AlphaMode::Mask(0.4),
                perceptual_roughness: 0.82,
                ..StandardMaterial::default()
            }
            .foliage_card(Some(FoliageWind {
                sway: 0.08,
                height: 8.0,
                branch: 0.05,
                flutter: 0.03,
                weights: WindWeights::Attribute,
            })),
        );
        let (json, buffers) = packed::open(GLB)?;
        let nodes = json["nodes"].as_array().map_or(&[][..], Vec::as_slice);
        // Reading and unpacking the pieces is most of the work, and theirs alone.
        let (json, buffers) = (&json, &buffers);
        let read = std::thread::scope(|scope| {
            let threads: Vec<_> = nodes
                .chunks(nodes.len().div_ceil(8).max(1))
                .map(|nodes| scope.spawn(move || pieces(json, buffers, nodes)))
                .collect();
            threads
                .into_iter()
                .map(|t| t.join().expect("a piece's thread"))
                .collect::<Result<Vec<_>, String>>()
        })?;
        let mut kit = Self {
            pieces: Vec::new(),
            index: HashMap::new(),
            leaf: leaf_material,
            wheat: MeshData::default(),
            stones: HashMap::new(),
            looks,
        };
        for Read { name, level, parts } in read.into_iter().flatten() {
            let at = *kit.index.entry(name.clone()).or_insert_with(|| {
                kit.pieces.push(Piece {
                    levels: Vec::new(),
                    center: Vec3::ZERO,
                    radius: 0.0,
                });
                kit.pieces.len() - 1
            });
            let piece = &mut kit.pieces[at];
            if level == 0 {
                let points = || parts.iter().flat_map(|(_, m)| &m.positions);
                let low = points().copied().reduce(Vec3::min).unwrap_or_default();
                let high = points().copied().reduce(Vec3::max).unwrap_or_default();
                piece.center = (low + high) * 0.5;
                piece.radius = (high - low).length() * 0.5;
            }
            if name == "wheat"
                && let Some((None, tuft)) = parts.first()
            {
                kit.wheat = tuft.clone();
            }
            if STONES.contains(&name.as_str())
                && let Some((Some(surface), stone)) = parts.first()
            {
                kit.stones.insert(name, (*surface, stone.clone()));
            }
            while piece.levels.len() <= level {
                piece.levels.push(Vec::new());
            }
            piece.levels[level] = parts
                .iter()
                .map(|(tag, mesh)| Part {
                    mesh: world.add_mesh(mesh),
                    material: tag.map_or(leaf_material, |t| kit.looks[t % DYE].piece),
                    dyed: tag.is_some_and(|t| t >= DYE),
                })
                .collect();
        }
        Ok(kit)
    }

    /// One of the cut stones walls are built of, and its surface.
    pub fn stone(&self, name: &str) -> (usize, &MeshData) {
        let (surface, stone) = &self.stones[name];
        (*surface, stone)
    }

    /// What a wall of `surface` is drawn with.
    pub fn wall(&self, surface: usize) -> MaterialId {
        self.looks[surface].wall
    }

    /// What a roof, a dome or a heap of `surface` is drawn with.
    pub fn mass(&self, surface: usize) -> MaterialId {
        self.looks[surface].mass
    }

    /// The piece `name` standing at `at` for this frame, as fine as `eye` sees it.
    pub fn at_distance(
        &self,
        name: &str,
        at: Mat4,
        eye: Vec3,
    ) -> impl Iterator<Item = Instance> + '_ {
        let piece = &self.pieces[self.at(name)];
        let distance = at.transform_point3(piece.center).distance(eye);
        // What moves is seen from further than its size alone would ask.
        let level = piece.level(distance, piece.radius.max(1.2));
        level
            .into_iter()
            .flat_map(move |level| piece.instances(level, at, Vec3::ONE, Vec3::ONE))
    }

    fn at(&self, name: &str) -> usize {
        *self
            .index
            .get(name)
            .unwrap_or_else(|| panic!("the scenery kit has no {name}"))
    }
}

/// One level of a piece out of the file, a mesh per surface tag (none for leaves).
struct Read {
    name: String,
    level: usize,
    parts: Vec<(Option<usize>, MeshData)>,
}

fn pieces(json: &Value, buffers: &[Vec<u8>], nodes: &[Value]) -> Result<Vec<Read>, String> {
    let mut out = Vec::new();
    for node in nodes {
        let (Some((name, level)), Some(mesh)) = (
            node["name"].as_str().and_then(|n| n.rsplit_once('.')),
            node["mesh"].as_u64(),
        ) else {
            continue;
        };
        let place = Trs::read(node).matrix();
        let mut parts = Vec::new();
        for primitive in json["meshes"][mesh as usize]["primitives"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let mesh = read(json, buffers, primitive, place)?;
            let material = primitive["material"].as_u64().unwrap_or(0) as usize;
            if json["materials"][material]["name"] == "leaf" {
                parts.push((None, leaf(mesh)));
                continue;
            }
            let mut tags: Vec<usize> = mesh
                .colors
                .iter()
                .map(|c| (c.w * 255.0).round() as usize)
                .collect();
            tags.sort_unstable();
            tags.dedup();
            parts.extend(tags.into_iter().map(|t| (Some(t), solid(&mesh, t))));
        }
        out.push(Read {
            name: name.to_string(),
            level: level.parse().map_err(|_| format!("a level {level}"))?,
            parts,
        });
    }
    Ok(out)
}

impl Piece {
    /// The level to draw at `distance`, or none where it is too small to see.
    fn level(&self, distance: f32, radius: f32) -> Option<usize> {
        if distance > 100.0 + radius * 230.0 {
            return None;
        }
        let near = 12.0 + radius * 8.0;
        let level = if distance < near {
            0
        } else if distance < near * 3.6 {
            1
        } else {
            2
        };
        Some(level.min(self.levels.len() - 1))
    }

    /// Its parts at `level`, standing at `at`; `dye` colours the cloth, `wear` the rest.
    fn instances(
        &self,
        level: usize,
        at: Mat4,
        dye: Vec3,
        wear: Vec3,
    ) -> impl Iterator<Item = Instance> + '_ {
        self.levels[level].iter().map(move |part| Instance {
            mesh: part.mesh,
            material: part.material,
            world_from_local: at,
            skin: None,
            shadow: ShadowCasting {
                sun_cascades: [4, 3, 2][level],
                ..ShadowCasting::ALL
            },
            appearance: Appearance {
                tint: if part.dyed { dye } else { wear },
                fade: 1.0,
            },
            previous_world_from_local: None,
        })
    }
}

/// A piece standing on the field.
struct Stand {
    piece: usize,
    at: Mat4,
    center: Vec3,
    radius: f32,
    dye: Vec3,
    wear: Vec3,
    level: Option<usize>,
    drawn: Vec<InstanceId>,
}

/// Everything of the kit that stands still on a field, each at the level of detail its distance
/// asks for.
#[derive(Default)]
pub struct Stands {
    list: Vec<Stand>,
    eye: Option<Vec3>,
}

impl Stands {
    /// Stands a piece of the kit at `at`, its cloth in `dye`.
    pub fn add(&mut self, kit: &Kit, name: &str, at: Mat4, dye: Vec3) {
        self.stand(kit, name, at, dye, Vec3::ONE);
    }

    /// Stands a piece whose stone or wood is of another colour.
    pub fn add_tinted(&mut self, kit: &Kit, name: &str, at: Mat4, tint: Vec3) {
        self.stand(kit, name, at, Vec3::ONE, tint);
    }

    fn stand(&mut self, kit: &Kit, name: &str, at: Mat4, dye: Vec3, tint: Vec3) {
        let piece = kit.at(name);
        let p = &kit.pieces[piece];
        let scale = at
            .x_axis
            .length()
            .max(at.y_axis.length())
            .max(at.z_axis.length());
        // No two of a kind are weathered alike.
        let spot = (at.w_axis.x * 3.17 + at.w_axis.z * 5.3).rem_euclid(1.0);
        self.list.push(Stand {
            piece,
            at,
            center: at.transform_point3(p.center),
            radius: p.radius * scale,
            dye,
            wear: tint * (0.86 + 0.26 * spot),
            level: None,
            drawn: Vec::new(),
        });
    }

    /// Draws each piece at the level it has seen from `eye`. Cheap while the eye stays put.
    pub fn update(&mut self, world: &mut World, kit: &Kit, eye: Vec3) {
        if self.eye.is_some_and(|e| e.distance_squared(eye) < 0.5) {
            return;
        }
        self.eye = Some(eye);
        for s in &mut self.list {
            let piece = &kit.pieces[s.piece];
            let distance = s.center.distance(eye);
            let level = piece.level(distance, s.radius);
            // A little further before a coarser one, so a level does not flicker.
            let coarser = level.unwrap_or(usize::MAX) > s.level.unwrap_or(usize::MAX);
            if level == s.level || (coarser && piece.level(distance * 0.96, s.radius) == s.level) {
                continue;
            }
            for id in s.drawn.drain(..) {
                world.remove_instance(id);
            }
            s.level = level;
            if let Some(level) = level {
                s.drawn.extend(
                    piece
                        .instances(level, s.at, s.dye, s.wear)
                        .map(|i| world.add_instance(i)),
                );
            }
        }
    }

    pub fn remove(self, world: &mut World) {
        for id in self.list.into_iter().flat_map(|s| s.drawn) {
            world.remove_instance(id);
        }
    }
}
