//! Houses walled with asset-tooling's sandstone kit: 2 m wall, window and door modules around
//! the footprint, corner piers, a door leaf, under a flat Levantine roof with a parapet. The
//! kit's atlas is recoloured once at load (its red brick infill to limestone and lime wash) and
//! each house tinted for its stone: plaster, ashlar, mud brick or basalt. The simulation lays
//! every house block on the kit's grid; a block that does not falls back to masonry.

use glam::{Mat4, Quat, Vec3, Vec4};
use render_engine::material::StandardMaterial;
use render_engine::world::{Appearance, Instance, InstanceId, MaterialId, ShadowCasting, World};
use render_engine_kits::{Dir, Kit, Loader, Model};

use crusader_sim::layout::{Block, BlockKind, HOUSE_STOREY, Stone};
use crusader_sim::terrain::Terrain;

use crate::mesh::{Builder, cuboid};

pub struct HouseKit {
    wall: Model,
    window: Model,
    door_wall: Model,
    corner: Model,
    door: Model,
    /// The kit's atlas with its brick infill turned to Levantine limestone and lime plaster
    /// (its dressed-stone quoins, arches and sills kept), if the atlas could be read.
    limestone: Option<MaterialId>,
}

/// Recolours the kit's atlas: the red brick infill becomes pale coursed limestone under lime
/// wash, the warm sandstone dressings a lighter, greyer limestone. Colours are sRGB bytes.
fn levantine(img: &mut crate::textures::Image) {
    for px in img.rgba.as_chunks_mut::<4>().0 {
        let [r, g, b] = [px[0] as f32, px[1] as f32, px[2] as f32].map(|v| v / 255.0);
        let lum = 0.3 * r + 0.59 * g + 0.11 * b;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let sat = if max > 0.0 { (max - min) / max } else { 0.0 };
        // Brick: red well above green and blue.
        let brick = ((r - g) / r.max(1e-3) - 0.18).clamp(0.0, 0.25) / 0.25 * (sat * 3.0).min(1.0);
        let stone = glam::Vec3::new(0.86, 0.8, 0.68) * (0.45 + 0.75 * lum);
        let keep = glam::Vec3::new(r, g, b).lerp(glam::Vec3::splat(lum), 0.35) * 1.08;
        let out = keep.lerp(stone, brick);
        for (k, v) in out.to_array().into_iter().enumerate() {
            px[k] = (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
    }
}

/// The kit's colour atlas, recoloured by [`levantine`], as a material like the kit's own.
fn limestone_material(world: &mut World, dir: &std::path::Path, kit: &Model) -> Option<MaterialId> {
    let gltf = dir
        .join("scenes")
        .join("sandstone.kit.wall")
        .join("default.gltf");
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&gltf).ok()?).ok()?;
    let uri = json["images"]
        .as_array()?
        .iter()
        .find(|i| i["name"].as_str().is_some_and(|n| n.ends_with("-color")))?["uri"]
        .as_str()?
        .to_string();
    let bytes = std::fs::read(gltf.parent()?.join(uri)).ok()?;
    let data = render_engine_kits::texture::decode(
        &bytes,
        true,
        Default::default(),
        render_engine_kits::texture::Encoding::Rgba8,
    )
    .ok()?;
    let mut img = crate::textures::Image {
        width: data.width,
        height: data.height,
        rgba: data.levels.first()?.clone(),
    };
    levantine(&mut img);
    let tex = world.add_texture(&crate::textures::texture_data(&img, true));
    let standard = kit.parts.first()?.standard;
    Some(world.add_material(&StandardMaterial {
        base_color_texture: Some(tex),
        ..standard
    }))
}

impl HouseKit {
    pub fn load(world: &mut World) -> Option<Self> {
        let dir = crate::troops::assets_dir()
            .parent()?
            .join("kits")
            .join("sandstone-kit");
        let kit = match Kit::open(Dir(dir.clone())) {
            Ok(k) => k,
            Err(e) => {
                eprintln!("crusader: sandstone kit unavailable ({e:?}); houses are plain masonry.");
                return None;
            }
        };
        let mut loader = Loader::new(render_engine_kits::texture::Encoding::Rgba8);
        let mut get = |key: &str| loader.model(world, &kit, key, "default").ok();
        let wall = get("sandstone.kit.wall")?;
        let window = get("sandstone.kit.wall-window")?;
        let door_wall = get("sandstone.kit.wall-door")?;
        let corner = get("sandstone.kit.corner")?;
        let door = get("sandstone.kit.door")?;
        let limestone = limestone_material(world, &dir, &wall);
        Some(Self {
            wall,
            window,
            door_wall,
            corner,
            door,
            limestone,
        })
    }

    /// Whether `b` is a house on the kit's grid.
    pub fn fits(b: &Block) -> bool {
        b.kind == BlockKind::House
            && !matches!(b.stone, Stone::Canvas(_) | Stone::Wood | Stone::Rubble)
            && b.half.x.fract() == 0.0
            && b.half.z.fract() == 0.0
            && b.half.x >= 1.0
            && b.half.z >= 1.0
            && b.half.y >= HOUSE_STOREY / 2.0 - 0.01
    }

    /// Places `b`'s walls as retained instances; its flat roof and parapet go into `roofs`.
    pub fn build(
        &self,
        world: &mut World,
        terrain: &Terrain,
        b: &Block,
        seed: u32,
        roofs: &mut Builder,
        out: &mut Vec<InstanceId>,
        surface: render_engine::world::MaterialId,
    ) {
        let frame = Mat4::from_rotation_translation(Quat::from_rotation_y(b.yaw), b.center);
        let bottom = b.center.y - b.half.y;
        let ground = terrain.height(b.center.x, b.center.z);
        // A ground floor sinks into the terrain by the masonry's footing; an upper storey sits on
        // the floor below.
        let upper = bottom > ground + 1.0;
        let y0 = if upper { -b.half.y } else { -b.half.y + 0.6 };
        // Each house a slightly different stone or wash, the same up its storeys.
        let jitter = {
            let cell = (b.center.x / 6.0).floor() * 31.0 + (b.center.z / 6.0).floor() * 17.0;
            ((cell * 12.9898).sin() * 43758.545).fract().abs() - 0.5
        };
        let tint = match b.stone {
            Stone::Plaster => Vec3::new(1.14, 1.12, 1.08) + Vec3::splat(0.08 * jitter),
            Stone::MudBrick => Vec3::new(0.95, 0.78, 0.62) * (1.0 + 0.12 * jitter),
            Stone::Basalt => Vec3::new(0.45, 0.43, 0.42) * (1.0 + 0.15 * jitter),
            _ => Vec3::new(1.02 + 0.06 * jitter, 0.98, 0.9 - 0.08 * jitter),
        };
        let tint = if self.limestone.is_some() {
            tint
        } else {
            Vec3::ONE
        };
        // The recoloured atlas keeps the kit's carved openings and dressings; without it the
        // map's own masonry covers the modules.
        let material = self.limestone.unwrap_or(surface);
        let (w, d) = (b.half.x, b.half.z);
        let hash = |k: u32| {
            let mut x = seed.wrapping_mul(0x9E37_79B1) ^ k.wrapping_mul(0x85EB_CA77);
            x ^= x >> 13;
            x = x.wrapping_mul(0xC2B2_AE3D);
            x ^ (x >> 16)
        };
        let mut place = |model: &Model, at: Vec3, yaw_deg: f32| {
            let m = frame
                * Mat4::from_rotation_translation(Quat::from_rotation_y(yaw_deg.to_radians()), at);
            for part in &model.parts {
                out.push(world.add_instance(Instance {
                    mesh: part.mesh,
                    material,
                    world_from_local: m,
                    skin: None,
                    shadow: ShadowCasting::ALL,
                    appearance: Appearance { tint, fade: 1.0 },
                    previous_world_from_local: None,
                }));
            }
        };
        let n_front = (w as i32).max(1);
        let door_at = if upper {
            -1
        } else {
            (hash(1) % n_front as u32) as i32
        };
        // Front (+z) and back (-z).
        for k in 0..n_front {
            let x = -w + 1.0 + 2.0 * k as f32;
            let front = if k == door_at {
                &self.door_wall
            } else if hash(10 + k as u32) % 3 == 0 {
                &self.window
            } else {
                &self.wall
            };
            place(front, Vec3::new(x, y0, d), 0.0);
            if k == door_at {
                place(&self.door, Vec3::new(x - 0.68, y0 + 0.02, d - 0.24), 0.0);
            }
            let back = if hash(30 + k as u32) % 3 == 0 {
                &self.window
            } else {
                &self.wall
            };
            place(back, Vec3::new(-x, y0, -d), 180.0);
        }
        // Sides.
        for k in 0..(d as i32).max(1) {
            let z = d - 1.0 - 2.0 * k as f32;
            let right = if hash(50 + k as u32) % 3 == 0 {
                &self.window
            } else {
                &self.wall
            };
            place(right, Vec3::new(w, y0, z), 90.0);
            let left = if hash(70 + k as u32) % 3 == 0 {
                &self.window
            } else {
                &self.wall
            };
            place(left, Vec3::new(-w, y0, -z), -90.0);
        }
        // Corner piers.
        for (x, z, yaw) in [(w, d, 0.0), (-w, d, -90.0), (-w, -d, -180.0), (w, -d, 90.0)] {
            place(&self.corner, Vec3::new(x, y0, z), yaw);
        }
        // The flat roof and its parapet.
        let top = y0 + HOUSE_STOREY;
        let white = Vec4::ONE;
        roofs.append(
            &cuboid(Vec3::new(w + 0.12, 0.16, d + 0.12), white, 1.0),
            frame * Mat4::from_translation(Vec3::new(0.0, top + 0.12, 0.0)),
        );
        for (c, s) in [
            (
                Vec3::new(0.0, top + 0.45, d - 0.05),
                Vec3::new(w + 0.12, 0.22, 0.17),
            ),
            (
                Vec3::new(0.0, top + 0.45, -d + 0.05),
                Vec3::new(w + 0.12, 0.22, 0.17),
            ),
            (
                Vec3::new(w - 0.05, top + 0.45, 0.0),
                Vec3::new(0.17, 0.22, d + 0.12),
            ),
            (
                Vec3::new(-w + 0.05, top + 0.45, 0.0),
                Vec3::new(0.17, 0.22, d + 0.12),
            ),
        ] {
            roofs.append(&cuboid(s, white, 1.0), frame * Mat4::from_translation(c));
        }
    }
}
