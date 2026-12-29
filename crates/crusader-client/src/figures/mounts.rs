//! What the riders sit on: the warhorse of art/figures and the dromedary of asset-tooling's
//! `levant-mounts` kit, each a skinned model that keeps its own gait and carries its rider along.

use std::collections::HashMap;

use glam::{Mat4, Vec3};
use render_engine::material::StandardMaterial;
use render_engine::mesh::MeshData;
use render_engine::world::{MaterialId, SkinId, World};
use render_engine_kits::{Dir, Loader, scene, texture};

use crusader_melee::puppet;
use crusader_sim::soldier::Class;

use super::{Actor, Kit, Worn, flat, hang, shade_folds};
use crate::environment::ENVIRONMENT;
use crate::rigged::{self, Clip, Model, Rig};

const CAMEL: (&str, &str) = ("levant-mounts", "levant-mounts.dromedary");
/// A rider's hips over what they sit on, and how far behind the soldier's place they are.
const HIPS: f32 = 0.1;
const BEHIND: f32 = 0.19;
/// Bay, dark bay, grey and chestnut, out of the horse's own bay.
const HORSES: [Vec3; 4] = [
    Vec3::ONE,
    Vec3::new(0.275, 0.242, 0.231),
    Vec3::new(3.4, 4.6, 6.6),
    Vec3::new(1.0, 0.571, 0.332),
];
/// Sand, brown, pale and red dromedaries.
const CAMELS: [Vec3; 4] = [
    Vec3::ONE,
    Vec3::new(0.62, 0.5, 0.42),
    Vec3::new(1.25, 1.32, 1.45),
    Vec3::new(0.92, 0.72, 0.56),
];
/// Metres per second up to which it stands, walks, trots and canters.
const PACES: [f32; 4] = [0.35, 2.6, 4.4, 6.8];

struct Gait {
    clip: Clip,
    /// The speed its feet go at; none for an animal that stands.
    pace: f32,
}

pub(super) struct Mount {
    pub kit: Kit,
    pub coats: [Vec3; 4],
    rig: Rig,
    /// Standing, walking, trotting (a camel paces), cantering and galloping.
    gaits: Vec<Gait>,
    /// The joint that bears the saddle, and the hips' place over it at rest, in the model.
    saddle: (usize, Vec3),
    /// How far ahead of the soldier's place the model stands.
    ahead: f32,
    /// How much of the saddle's rolling the rider goes along with.
    sway: f32,
    /// How it falls; without it, it is rolled over as it stands.
    death: Option<Clip>,
    /// Every one that lies still does so in the same pose.
    fallen: SkinId,
}

/// Every animal a soldier can ride.
pub(super) struct Stable {
    horse: Mount,
    /// None where the kit is not fetched: its riders take a horse.
    pub camel: Option<Mount>,
}

impl Stable {
    pub fn load(
        world: &mut World,
        horse: Model,
        materials: &mut HashMap<String, MaterialId>,
    ) -> Self {
        let camel = Mount::camel(world);
        if let Err(e) = &camel {
            eprintln!(
                "crusader: no camels ({e}); run scripts/fetch-kits.sh. Their riders take horses."
            );
        }
        Self {
            horse: Mount::horse(world, horse, materials),
            camel: camel.ok(),
        }
    }

    pub fn of(&self, class: Class) -> &Mount {
        match &self.camel {
            Some(camel) if class == Class::CamelArcher => camel,
            _ => &self.horse,
        }
    }
}

type Levels = [Vec<(String, MeshData)>; 3];

/// A model's parts by material, and coarser ones of `shares` of its triangles.
fn levels(parts: Vec<(String, MeshData)>, shares: [f32; 2]) -> Levels {
    let coarser = |share, error| {
        let parts = parts.iter();
        parts
            .map(|(name, mesh)| (name.clone(), rigged::coarser(mesh, share, error)))
            .collect()
    };
    let (middling, far) = (coarser(shares[0], 0.01), coarser(shares[1], 0.03));
    [parts, middling, far]
}

/// The camel's model as the kit has it, and what the kit says of it.
fn dromedary() -> Result<(Model, render_engine_kits::Kit<Dir>), String> {
    let (name, key) = CAMEL;
    let kit = render_engine_kits::Kit::open(Dir(ENVIRONMENT.kits.join(name)))
        .map_err(|e| format!("{e:?}"))?;
    let path = kit.scene_path(key, "default").ok_or("not in its kit")?;
    let read = |path: &str| kit.read(path).map_err(|e| format!("{e:?}"));
    // The file names its buffer relative to itself, the kit by where it lies.
    let files = kit.files_of(key, "default");
    let model = Model::read_with(&read(path)?, |uri| {
        let file = uri.rsplit('/').next().unwrap_or(uri);
        let path = files.iter().find(|p| p.ends_with(file)).ok_or(uri)?;
        Ok(read(path)?.into_owned())
    })?;
    Ok((model, kit))
}

impl Mount {
    fn horse(
        world: &mut World,
        mut model: Model,
        materials: &mut HashMap<String, MaterialId>,
    ) -> Self {
        let mut parts = Vec::new();
        for p in std::mem::take(&mut model.primitives) {
            let mut mesh = p.mesh;
            if matches!(p.material.as_str(), "coat" | "caparison") {
                let _ = mesh.generate_tangents();
                shade_folds(&mut mesh);
            }
            materials.entry(p.material.clone()).or_insert_with(|| {
                world.add_material(&StandardMaterial {
                    double_sided: true,
                    ..flat(p.base_color, p.roughness, p.metallic)
                })
            });
            parts.push((p.material, mesh));
        }
        let caparison = materials["livery-horse"];
        let of = |name: &str| match name {
            "coat" => (materials["coat"], Worn::Coat),
            "caparison" => (caparison, Worn::Caparison),
            _ => (materials[name], Worn::Always),
        };
        let gaits = [
            ("Ride_Idle_Loop", 0.0),
            ("Walk_Loop", 1.5),
            ("Trot_Loop", 3.4),
            ("Canter_Loop", 5.0),
            ("Gallop_Loop", 8.0),
        ]
        .map(|(clip, pace)| (clip.to_string(), pace));
        let frames = model.rig.frames(&model.rig.rest);
        let back = model.rig.joint("Torso2").expect("the horse has a back");
        let saddle = frames[back].transform_point3(Vec3::new(0.0, 0.000645, 0.010167));
        let shape = Shape {
            levels: levels(parts, [0.35, 0.1]),
            gaits: &gaits,
            saddle: (back, saddle),
            ahead: 0.0,
            sway: 0.0,
            coats: HORSES,
        };
        Self::new(world, model, shape, &of).expect("the horse has its clips")
    }

    fn camel(world: &mut World) -> Result<Self, String> {
        let (mut model, kit) = dromedary()?;
        let path = kit.scene_path(CAMEL.1, "default").unwrap_or_default();
        let mut loader = Loader::new(texture::Encoding::Rgba8);
        let mut materials = HashMap::new();
        for m in scene::read_materials(kit.files(), path).map_err(|e| format!("{e:?}"))? {
            let standard = loader.material(world, &kit, &m);
            let standard = standard.map_err(|e| format!("{e:?}"))?;
            materials.insert(m.name, world.add_material(&standard));
        }
        let mut parts = Vec::new();
        for p in std::mem::take(&mut model.primitives) {
            let mut mesh = p.mesh;
            let _ = mesh.generate_tangents();
            if !materials.contains_key(&p.material) {
                return Err(format!("no material {:?}", p.material));
            }
            parts.push((p.material, mesh));
        }
        let of = |name: &str| {
            let worn = if name.starts_with("animal") {
                Worn::Coat
            } else {
                Worn::Always
            };
            (materials[name], worn)
        };
        let about = kit.piece(CAMEL.1).ok_or("not in the descriptor")?.json;
        let number = |v: &serde_json::Value| v.as_f64().map(|v| v as f32);
        let mut gaits = vec![("Idle".to_string(), 0.0)];
        for name in ["Walk", "Trot", "Canter", "Gallop"] {
            let gait = about["gaits"].as_array().into_iter().flatten();
            let pace = gait
                .filter(|g| g["name"] == name)
                .find_map(|g| number(&g["metresPerSecond"]));
            gaits.push((name.to_string(), pace.ok_or("a gait without a speed")?));
        }
        let seat = &about["sockets"]["seat"];
        let joint = seat["joint"].as_str().and_then(|j| model.rig.joint(j));
        let mut at = [0.0; 3];
        for (to, from) in at
            .iter_mut()
            .zip(seat["at"].as_array().into_iter().flatten())
        {
            *to = number(from).unwrap_or(0.0);
        }
        let seat = Vec3::from_array(at);
        let shape = Shape {
            levels: levels(parts, [0.45, 0.14]),
            gaits: &gaits,
            saddle: (joint.ok_or("no seat")?, seat + Vec3::Y * HIPS),
            ahead: -BEHIND - seat.z,
            sway: 0.7,
            coats: CAMELS,
        };
        Self::new(world, model, shape, &of)
    }

    fn new(
        world: &mut World,
        mut model: Model,
        shape: Shape<'_>,
        material: &dyn Fn(&str) -> (MaterialId, Worn),
    ) -> Result<Self, String> {
        let mut gaits = Vec::new();
        for (name, pace) in shape.gaits {
            let clip = model.clips.remove(name).ok_or(format!("no clip {name}"))?;
            gaits.push(Gait { clip, pace: *pace });
        }
        let death = model.clips.remove("Death");
        // How it lies in the end; one without a death of its own as it stands.
        let last = death
            .as_ref()
            .map_or((&gaits[0].clip, 0.0), |d| (d, d.duration));
        let fallen = world.add_skin(&pose(&model.rig, last.0, last.1));
        // The cloth hides no more of the light than the horse under it.
        let shade = [1, 2].map(|k: usize| {
            let worn = shape.levels[k]
                .iter()
                .filter(|(name, _)| name != "caparison");
            world.add_mesh(&rigged::merged(worn.map(|(_, m)| m)))
        });
        Ok(Self {
            kit: Kit {
                levels: shape.levels.map(|parts| hang(world, &parts, material)),
                own: Vec::new(),
                shade,
            },
            coats: shape.coats,
            gaits,
            saddle: shape.saddle,
            ahead: shape.ahead,
            sway: shape.sway,
            death,
            fallen,
            rig: model.rig,
        })
    }

    /// Steps the animal under `actor` on by `dt` at `speed`.
    pub fn stride(&self, actor: &mut Actor, speed: f32, dt: f32) {
        let v = speed.abs();
        let Gait { clip, pace } = &self.gaits[PACES.iter().filter(|&&p| v >= p).count()];
        let mut pose = self.rig.rest.clone();
        // Feet keep to the ground: the clip runs at the animal's own pace.
        let rate = if *pace > 0.0 { v / pace } else { 1.0 } / clip.duration;
        actor.beat =
            (actor.beat + dt * rate * if speed < 0.0 { -1.0 } else { 1.0 }).rem_euclid(1.0);
        clip.sample(actor.beat * clip.duration, &mut pose);
        if actor.mount.len() == pose.len() {
            let k = 1.0 - (-dt / 0.08).exp();
            for (now, next) in actor.mount.iter_mut().zip(&pose) {
                *now = now.lerp(next, k);
            }
        } else {
            actor.mount = pose;
        }
        actor.mount_palette = self.rig.palette(&self.rig.frames(&actor.mount));
        // The rider's back stays the straighter for the eyes that look out of it.
        let sway = if actor.own { 0.4 } else { 1.0 } * self.sway;
        actor.carried = self.carry(&actor.mount_palette, sway);
    }

    /// How the saddle moves a rider posed on one that stands still, in the soldier's frame with
    /// +Z ahead: up and down with it, and `sway` of its way to the side and its roll.
    fn carry(&self, palette: &[Mat4], sway: f32) -> Mat4 {
        let (joint, at) = self.saddle;
        let hips = palette[joint].transform_point3(at);
        let across = palette[joint].transform_vector3(Vec3::X);
        let roll = across.y.atan2(across.x) * sway;
        let still = Vec3::new(0.0, puppet::SADDLE, -BEHIND);
        Mat4::from_translation(still + Vec3::new(hips.x * sway, hips.y - puppet::SADDLE, 0.0))
            * Mat4::from_rotation_z(roll)
            * Mat4::from_translation(-still)
    }

    /// Where the model stands for a soldier at `pos` whose animal looks along `turned` (+Z).
    pub fn stands(&self, pos: Vec3, turned: Mat4) -> Mat4 {
        Mat4::from_translation(pos) * turned * Mat4::from_translation(Vec3::Z * self.ahead)
    }

    /// The skin and the place of one that fell `t` seconds ago; `falling` holds the skin while
    /// it goes down.
    pub fn falls(
        &self,
        world: &mut World,
        falling: &mut Option<SkinId>,
        t: f32,
        at: Mat4,
    ) -> (SkinId, Mat4) {
        let Some(death) = &self.death else {
            // Down on its side: rolled about its length at the barrel's height.
            let k = (t / 0.7).clamp(0.0, 1.0);
            let k = k * k * (3.0 - 2.0 * k);
            let down = Mat4::from_translation(Vec3::Y * (1.0 - 0.62 * k))
                * Mat4::from_rotation_z(-1.45 * k)
                * Mat4::from_translation(Vec3::NEG_Y);
            return (self.fallen, at * down);
        };
        if t >= death.duration {
            if let Some(skin) = falling.take() {
                world.remove_skin(skin);
            }
            return (self.fallen, at);
        }
        super::put(world, falling, &pose(&self.rig, death, t.max(0.0)));
        (falling.expect("it was just put there"), at)
    }
}

/// What tells one animal from another.
struct Shape<'a> {
    levels: Levels,
    /// Its clips from standing to galloping with their speeds.
    gaits: &'a [(String, f32)],
    saddle: (usize, Vec3),
    ahead: f32,
    sway: f32,
    coats: [Vec3; 4],
}

fn pose(rig: &Rig, clip: &Clip, t: f32) -> Vec<Mat4> {
    let mut pose = rig.rest.clone();
    clip.sample(t, &mut pose);
    rig.palette(&rig.frames(&pose))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every animal there is, none of its riders' places more than a stride can move them.
    #[test]
    fn the_saddle_carries_its_rider() {
        let mut world = World::mirrored();
        let mut materials = ["coat", "livery-horse"]
            .map(|name| {
                let plain = world.add_material(&StandardMaterial::default());
                (name.to_string(), plain)
            })
            .into();
        let horse = Model::read(include_bytes!("../../assets/figures/horse.glb")).unwrap();
        let mut mounts = vec![Mount::horse(&mut world, horse, &mut materials)];
        if ENVIRONMENT.kits.join(CAMEL.0).exists() {
            mounts.push(Mount::camel(&mut world).unwrap());
        }
        for mount in mounts {
            for Gait { clip, .. } in &mount.gaits {
                for k in 0..8 {
                    let palette = pose(&mount.rig, clip, clip.duration * k as f32 / 8.0);
                    let still = Vec3::new(0.0, puppet::SADDLE, -BEHIND);
                    let hips = mount.carry(&palette, 1.0).transform_point3(still) - still;
                    assert!(hips.y.abs() < 0.3 && hips.x.abs() < 0.2, "{hips}");
                }
            }
            // The one that fell lies on the ground.
            if let Some(death) = &mount.death {
                let palette = pose(&mount.rig, death, death.duration);
                let hips = palette[mount.saddle.0].transform_point3(mount.saddle.1);
                assert!(hips.y < 0.9 && hips.y > 0.0, "{hips}");
            }
        }
    }
}
