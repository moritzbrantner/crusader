//! The soldiers and their horses. Models and skeleton are made in art/figures; crusader-melee
//! poses every joint around the blade the simulation strikes with, and this hands the matrices to
//! the renderer: one skin a figure, the parts of its class by material, coarser with distance.

use crate::wgpu;
use std::collections::HashMap;

use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use render_engine::material::{
    DetailNormal, Sampler, SpecularAntiAliasing, StandardMaterial, TextureData,
};
use render_engine::mesh::MeshData;
use render_engine::world::{
    Appearance, Instance, MaterialId, MeshId, ShadowCasting, SkinId, World,
};

use crusader_melee::puppet::{self, Cue, Hold, Puppet, Show};
use crusader_sim::Battle;
use crusader_sim::army::{Fighter, Soldier};
use crusader_sim::battle::Corpse;
use crusader_sim::soldier::*;

use crate::mesh::{Builder, cone, cuboid, limb, srgb};
use crate::rigged::{self, Clip, Model, Rig, Trs};
use crate::textures::{Image, decode, texture_data};

macro_rules! asset {
    ($name:expr) => {
        include_bytes!(concat!("../assets/figures/", $name)) as &[u8]
    };
}
macro_rules! class {
    ($class:ident, $file:literal) => {
        (Class::$class, $file, asset!(concat!($file, ".glb")))
    };
}
macro_rules! tiled {
    ($name:literal) => {
        (
            $name,
            asset!(concat!($name, ".webp")),
            asset!(concat!($name, "_n.webp")),
            asset!(concat!($name, "_r.webp")),
        )
    };
}
macro_rules! livery {
    ($file:literal) => {
        ($file, asset!(concat!("livery-", $file, ".webp")))
    };
}

const CLASSES: [(Class, &str, &[u8]); 11] = [
    class!(Knight, "knight"),
    class!(Sergeant, "sergeant"),
    class!(Crossbowman, "crossbowman"),
    class!(Hospitaller, "hospitaller"),
    class!(Templar, "templar"),
    class!(Mamluk, "mamluk"),
    class!(Spearman, "spearman"),
    class!(Archer, "archer"),
    class!(Ghulam, "ghulam"),
    class!(HorseArcher, "horse-archer"),
    class!(CamelArcher, "camel-archer"),
];
/// A tiling surface: colour, normal and occlusion/roughness/metalness.
type Tiled = (&'static str, &'static [u8], &'static [u8], &'static [u8]);
const TILED: [Tiled; 8] = [
    tiled!("mail"),
    tiled!("cloth"),
    tiled!("quilt"),
    tiled!("leather"),
    tiled!("steel"),
    tiled!("lamellar"),
    tiled!("wood"),
    tiled!("hair"),
];
const LIVERIES: [(&str, &[u8]); 7] = [
    livery!("knight"),
    livery!("sergeant"),
    livery!("hospitaller"),
    livery!("templar"),
    livery!("mamluk"),
    livery!("spearman"),
    livery!("horse"),
];

/// Metres within which the finest models are drawn, and the middling ones.
const LOD: [f32; 2] = [9.0, 26.0];
/// Where a rider sits, in the frame of a joint of the horse's back.
const SADDLE: (&str, Vec3) = ("Torso2", Vec3::new(0.0, 0.000645, 0.010167));
/// Bay, dark bay, grey and chestnut, out of the model's own bay.
const COATS: [Vec3; 4] = [
    Vec3::ONE,
    Vec3::new(0.275, 0.242, 0.231),
    Vec3::new(3.4, 4.6, 6.6),
    Vec3::new(1.0, 0.571, 0.332),
];
/// How long the fallen take to come to rest, seconds.
const SETTLED: f32 = 3.0;

struct Part {
    mesh: MeshId,
    material: MaterialId,
    worn: Worn,
}

#[derive(Clone, Copy, PartialEq)]
enum Worn {
    Always,
    /// A horse's coat, tinted.
    Coat,
    /// The cloth over a brother's horse.
    Caparison,
}

/// A class or the horse, ready to be drawn many times.
struct Kit {
    levels: [Vec<Part>; 3],
    /// The finest level without head and helmet, for the eyes inside it.
    own: Vec<Part>,
    /// What casts the shadow, near and far.
    shade: [MeshId; 2],
}

struct Horse {
    kit: Kit,
    rig: Rig,
    clips: HashMap<String, Clip>,
    saddle: usize,
    /// Every fallen horse lies in the same pose.
    fallen: SkinId,
}

/// One soldier (or his body) between frames.
#[derive(Default)]
struct Actor {
    puppet: Puppet,
    cue: Option<Cue>,
    class: Option<Class>,
    palette: Vec<Mat4>,
    skin: Option<SkinId>,
    mount: Vec<Trs>,
    mount_palette: Vec<Mat4>,
    mount_skin: Option<SkinId>,
    /// Progress through the horse's gait, 0..1, and how far it lifts the rider now.
    beat: f32,
    lift: f32,
    /// Seen through his own eyes.
    own: bool,
    posed_at: f64,
    seen: u64,
}

/// A body on the field, by when and where it fell.
type Fell = (u32, u32, u32);

/// From where and when the field is seen.
pub struct View {
    pub eye: Vec3,
    pub dir: Vec3,
    /// How far between the last two ticks (`step` seconds apart) to draw.
    pub alpha: f32,
    pub step: f32,
    pub dt: f32,
    /// How much larger things appear than through a 60° lens on 900 lines.
    pub zoom: f32,
    /// The player's own yaw and pitch, ahead of the simulation's.
    pub look: (f32, f32),
    pub first_person: bool,
}

pub struct Figures {
    kits: HashMap<Class, Kit>,
    horse: Horse,
    missile: (MeshId, MaterialId),
    actors: Vec<Actor>,
    fallen: HashMap<Fell, Actor>,
    frame: u64,
    clock: f64,
}

fn flat(color: Vec4, roughness: f32, metallic: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: color,
        perceptual_roughness: roughness,
        metallic,
        ..StandardMaterial::default()
    }
}

/// A normal map with its slopes scaled by `by`, repeated `down` times along v.
fn relief(img: &Image, by: f32, down: u32) -> Image {
    let mut rgba = img.rgba.clone();
    for px in rgba.as_chunks_mut::<4>().0 {
        let at = |c: u8| f32::from(c) / 127.5 - 1.0;
        let n = Vec3::new(at(px[0]) * by, at(px[1]) * by, at(px[2])).normalize_or(Vec3::Z);
        for (c, v) in px.iter_mut().zip(n.to_array()) {
            *c = ((v + 1.0) * 127.5 + 0.5) as u8;
        }
    }
    Image {
        width: img.width,
        height: img.height * down,
        rgba: rgba.repeat(down as usize),
    }
}

/// The image with its contrast cut to `share`: a horse's coat is shorter than a beard.
fn even(mut img: Image, share: f32) -> Image {
    let texels = (img.rgba.len() / 4).max(1) as f32;
    for k in 0..3 {
        let channel = || img.rgba.iter().skip(k).step_by(4);
        let mean = channel().map(|&c| f32::from(c)).sum::<f32>() / texels;
        for c in img.rgba.iter_mut().skip(k).step_by(4) {
            *c = (mean + (f32::from(*c) - mean) * share + 0.5) as u8;
        }
    }
    img
}

/// Runs every job on its own thread, in order.
fn side_by_side<T: Send>(jobs: Vec<Box<dyn FnOnce() -> T + Send + '_>>) -> Vec<T> {
    std::thread::scope(|scope| {
        let running: Vec<_> = jobs.into_iter().map(|job| scope.spawn(job)).collect();
        running
            .into_iter()
            .map(|t| t.join().expect("a loading thread"))
            .collect()
    })
}

/// What the figures are made of, by material name; liveries as `livery-<file>`.
fn wardrobe(world: &mut World) -> HashMap<String, MaterialId> {
    type Job<'a> = Box<dyn FnOnce() -> TextureData + Send + 'a>;
    fn job<'a>(bytes: &'a [u8], srgb: bool) -> Job<'a> {
        Box::new(move || texture_data(&decode(bytes), srgb))
    }
    let mut jobs: Vec<Job> = Vec::new();
    for (_, color, normal, surface) in TILED {
        jobs.extend([job(color, true), job(normal, false), job(surface, false)]);
    }
    jobs.push(job(asset!("skin.webp"), true));
    jobs.push(Box::new(|| TextureData {
        sampler: Sampler {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Sampler::default()
        },
        ..texture_data(&decode(asset!("eye.webp")), true)
    }));
    jobs.push(Box::new(|| {
        texture_data(&relief(&decode(asset!("cloth_n.webp")), 1.0, 2), false)
    }));
    jobs.push(Box::new(|| {
        texture_data(&even(decode(asset!("hair.webp")), 0.4), true)
    }));
    jobs.push(Box::new(|| {
        texture_data(&relief(&decode(asset!("hair_n.webp")), 0.35, 1), false)
    }));
    for (_, bytes) in LIVERIES {
        jobs.push(job(bytes, true));
    }
    let mut textures = side_by_side(jobs).into_iter();
    let mut next = |world: &mut World| world.add_texture(&textures.next().expect("a texture"));

    let mut all = HashMap::new();
    for (name, ..) in TILED {
        let color = next(world);
        let normal = next(world);
        let surface = next(world);
        let material = StandardMaterial {
            base_color_texture: Some(color),
            normal_map_texture: Some(normal),
            occlusion_texture: Some(surface),
            metallic_roughness_texture: Some(surface),
            // Cloth and mail are seen from inside where a skirt opens.
            double_sided: matches!(name, "mail" | "cloth" | "quilt" | "lamellar"),
            specular_anti_aliasing: Some(SpecularAntiAliasing::default()),
            ..flat(Vec4::ONE, 1.0, 1.0)
        };
        all.insert(name.to_string(), world.add_material(&material));
    }
    let skin = StandardMaterial {
        base_color_texture: Some(next(world)),
        ..flat(Vec4::ONE, 0.58, 0.0)
    };
    all.insert("skin".into(), world.add_material(&skin));
    let eye = StandardMaterial {
        base_color_texture: Some(next(world)),
        ..flat(Vec4::ONE, 0.12, 0.0)
    };
    all.insert("eye".into(), world.add_material(&eye));
    let void = StandardMaterial {
        unlit: true,
        ..flat(Vec3::splat(0.0006).extend(1.0), 1.0, 0.0)
    };
    all.insert("void".into(), world.add_material(&void));
    let weave = next(world);
    let coat = StandardMaterial {
        base_color_texture: Some(next(world)),
        normal_map_texture: Some(next(world)),
        ..flat(Vec4::ONE, 0.62, 0.0)
    };
    all.insert("coat".into(), world.add_material(&coat));
    for (name, _) in LIVERIES {
        let livery = StandardMaterial {
            base_color_texture: Some(next(world)),
            detail_normal: Some(DetailNormal::new(weave, 8.0)),
            double_sided: true,
            ..flat(Vec4::ONE, 0.92, 0.0)
        };
        all.insert(format!("livery-{name}"), world.add_material(&livery));
    }
    all
}

/// Vertex colour tints; its alpha is baked occlusion, which the engine has no input for: it goes
/// into the colour, part way, since the sun reaches into folds the sky does not.
fn shade_folds(mesh: &mut MeshData) {
    for c in &mut mesh.colors {
        *c = (c.truncate() * (0.42 + 0.58 * c.w)).extend(1.0);
    }
}

/// A kit's meshes on the CPU: every level's parts by material, his own view, the shadows.
struct Cut {
    levels: [Vec<(String, MeshData)>; 3],
    own: Vec<(String, MeshData)>,
    shade: [MeshData; 2],
}

fn tailor(glb: &[u8]) -> Cut {
    let model = Model::read(glb).expect("the figure's file reads");
    let hidden: Vec<bool> = model
        .rig
        .names
        .iter()
        .map(|n| n == "head" || n == "neck")
        .collect();
    let mut cut = Cut {
        levels: Default::default(),
        own: Vec::new(),
        shade: Default::default(),
    };
    for p in model.primitives {
        let level = p.node.trim_start_matches("lod").parse().unwrap_or(0usize);
        let mut mesh = p.mesh;
        shade_folds(&mut mesh);
        // Without a normal map to turn, its tangents are of no use.
        if !matches!(p.material.as_str(), "skin" | "eye" | "void") {
            let _ = mesh.generate_tangents();
        }
        if level == 0 && p.material != "void" && p.material != "eye" {
            let body = rigged::cut(&mesh, |v| {
                (0..4).all(|k| mesh.weights[v][k] < 0.02 || !hidden[mesh.joints[v][k] as usize])
            });
            if !body.indices.is_empty() {
                cut.own.push((p.material.clone(), body));
            }
        }
        cut.levels[level.min(2)].push((p.material, mesh));
    }
    cut.shade = [1, 2].map(|k: usize| rigged::merged(cut.levels[k].iter().map(|(_, m)| m)));
    cut
}

fn hang(
    world: &mut World,
    parts: &[(String, MeshData)],
    material: &dyn Fn(&str) -> (MaterialId, Worn),
) -> Vec<Part> {
    parts
        .iter()
        .map(|(name, mesh)| {
            let (material, worn) = material(name);
            Part {
                mesh: world.add_mesh(mesh),
                material,
                worn,
            }
        })
        .collect()
}

impl Horse {
    fn new(world: &mut World, model: Model, materials: &mut HashMap<String, MaterialId>) -> Self {
        let mut levels: [Vec<(String, MeshData)>; 3] = Default::default();
        for p in model.primitives {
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
            levels[1].push((p.material.clone(), rigged::coarser(&mesh, 0.35, 0.01)));
            levels[2].push((p.material.clone(), rigged::coarser(&mesh, 0.1, 0.03)));
            levels[0].push((p.material, mesh));
        }
        let caparison = materials["livery-horse"];
        let of = |name: &str| match name {
            "coat" => (materials["coat"], Worn::Coat),
            "caparison" => (caparison, Worn::Caparison),
            _ => (materials[name], Worn::Always),
        };
        // The cloth hides no more of the light than the horse under it.
        let shade = [1, 2].map(|k: usize| {
            let worn = levels[k].iter().filter(|(name, _)| name != "caparison");
            world.add_mesh(&rigged::merged(worn.map(|(_, m)| m)))
        });
        let mut still = model.rig.rest.clone();
        if let Some(clip) = model.clips.get("Ride_Idle_Loop") {
            clip.sample(0.0, &mut still);
        }
        let still = model.rig.palette(&model.rig.frames(&still));
        Self {
            kit: Kit {
                levels: levels.map(|parts| hang(world, &parts, &of)),
                own: Vec::new(),
                shade,
            },
            fallen: world.add_skin(&still),
            saddle: model
                .rig
                .names
                .iter()
                .position(|n| n == SADDLE.0)
                .expect("the horse has a back"),
            rig: model.rig,
            clips: model.clips,
        }
    }

    /// Steps the horse under `actor` on by `dt` at `speed`.
    fn stride(&self, actor: &mut Actor, speed: f32, dt: f32) {
        let v = speed.abs();
        let (clip, pace) = match v {
            v if v < 0.35 => ("Ride_Idle_Loop", 0.0),
            v if v < 2.6 => ("Walk_Loop", 1.5),
            v if v < 4.4 => ("Trot_Loop", 3.4),
            v if v < 6.8 => ("Canter_Loop", 5.0),
            _ => ("Gallop_Loop", 8.0),
        };
        let mut pose = self.rig.rest.clone();
        if let Some(clip) = self.clips.get(clip) {
            // Hooves keep to the ground: the clip runs at the horse's own pace.
            let rate = if pace > 0.0 { v / pace } else { 1.0 } / clip.duration;
            actor.beat =
                (actor.beat + dt * rate * if speed < 0.0 { -1.0 } else { 1.0 }).rem_euclid(1.0);
            clip.sample(actor.beat * clip.duration, &mut pose);
        }
        if actor.mount.len() == pose.len() {
            let k = 1.0 - (-dt / 0.08).exp();
            for (now, next) in actor.mount.iter_mut().zip(&pose) {
                *now = now.lerp(next, k);
            }
        } else {
            actor.mount = pose;
        }
        let frames = self.rig.frames(&actor.mount);
        actor.lift = frames[self.saddle].transform_point3(SADDLE.1).y - puppet::SADDLE;
        actor.mount_palette = self.rig.palette(&frames);
    }
}

fn side(d: AttackDir) -> (Vec2, bool) {
    match d {
        AttackDir::Left => (Vec2::NEG_X, false),
        AttackDir::Right => (Vec2::X, false),
        AttackDir::Overhead => (Vec2::Y, false),
        AttackDir::Thrust => (Vec2::NEG_Y, true),
    }
}

/// How each weapon is held and how far it reaches from the fist; as modelled in
/// art/figures/dress.py.
fn hold(w: MeleeWeapon) -> (Hold, f32) {
    match w {
        MeleeWeapon::ArmingSword => (Hold::One, 0.86),
        MeleeWeapon::Falchion | MeleeWeapon::Mace => (Hold::One, 0.72),
        MeleeWeapon::Sabre => (Hold::One, 0.84),
        MeleeWeapon::Dagger => (Hold::One, 0.4),
        MeleeWeapon::GreatSword => (Hold::Two, 1.12),
        MeleeWeapon::BeardedAxe => (Hold::Two, 0.92),
        MeleeWeapon::Spear => (Hold::Pole, 1.55),
        MeleeWeapon::Lance => (Hold::Pole, 3.0),
    }
}

/// What a soldier is doing, `late` seconds before the simulation's last word on it.
fn show(s: Fighter<'_>, late: f32) -> Show {
    let stats = s.role.melee();
    let since = |t: f32| (t - late).max(0.0);
    if let Some((_, tip)) = s.lance_world() {
        let back = Quat::from_rotation_y(-s.motion.yaw);
        let tip = back * (tip - s.motion.pos) - Vec3::Y * s.saddle.rise();
        return Show::Couched { tip };
    }
    match s.hands.action {
        Action::Ready { dir, t } => {
            let u = (since(t) / stats.windup).min(1.0);
            let (hilt, tip) = blade(dir, BladePhase::Ready(u), stats.reach);
            let (side, thrust) = side(dir);
            Show::Wind {
                side,
                thrust,
                blade: (tip - hilt).normalize_or(Vec3::NEG_Z),
                tip,
            }
        }
        Action::Swing { dir, t, .. } => {
            let u = (since(t) / stats.swing).min(1.0);
            let (hilt, tip) = blade(dir, BladePhase::Swing(u), stats.reach);
            let (side, thrust) = side(dir);
            Show::Strike {
                side,
                thrust,
                blade: (tip - hilt).normalize_or(Vec3::NEG_Z),
                tip,
                u,
            }
        }
        Action::Recover { t, dur, .. } => Show::Recover { u: since(t) / dur },
        Action::Block { dir, .. } => Show::Guard {
            side: side(dir).0 * if dir == AttackDir::Thrust { 0.6 } else { 1.0 },
        },
        Action::Kick { t, .. } => Show::Kick { u: since(t) / 0.5 },
        Action::Stagger { t, dur } => Show::Stagger { u: since(t) / dur },
        Action::Aim { t } => Show::Aim {
            draw: s
                .role
                .info()
                .ranged
                .map_or(1.0, |r| (since(t) / ranged_stats(r).draw).min(1.0)),
        },
        Action::Reload { t, dur } => Show::Reload { u: since(t) / dur },
        Action::Idle | Action::Switch { .. } => Show::Idle,
    }
}

/// The cue for a living soldier, between the last two ticks.
fn cue(s: Soldier<'_>, v: &View, own: bool) -> Cue {
    let (m, info) = (s.motion, s.info());
    let turned = (m.yaw - m.prev_yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
        - std::f32::consts::PI;
    let (yaw, pitch) = if own {
        v.look
    } else {
        (m.prev_yaw + turned * v.alpha, m.pitch)
    };
    let (hold, length) = hold(info.melee);
    Cue {
        pos: m.prev_pos.lerp(m.pos, v.alpha),
        vel: m.vel,
        yaw,
        pitch,
        grounded: m.grounded,
        hold,
        length,
        shield: info.shield.is_some() && s.vitals.shield_hp > 0.0,
        ranged: (s.hands.wield == Wield::Ranged)
            .then(|| info.ranged == Some(RangedWeapon::Crossbow)),
        loaded: s.quiver.loaded,
        mount: s.saddle.mount.map(|m| (m.heading, m.speed, m.gait)),
        show: show(s.fighter(), (1.0 - v.alpha) * v.step),
    }
}

/// The cue for a body nobody saw fall.
fn lying(c: &Corpse) -> Cue {
    let info = class_info(c.class);
    let (hold, length) = hold(info.melee);
    Cue {
        pos: c.pos,
        vel: Vec3::ZERO,
        yaw: c.yaw,
        pitch: 0.0,
        grounded: true,
        hold,
        length,
        shield: info.shield.is_some(),
        ranged: None,
        loaded: false,
        mount: None,
        show: Show::Idle,
    }
}

impl Actor {
    /// Poses the figure for `self.cue` as of `clock`.
    fn pose(&mut self, horse: &Horse, clock: f64) {
        let Some(cue) = self.cue else { return };
        let mut dt = (clock - self.posed_at) as f32;
        if self.palette.is_empty() || dt > 0.35 {
            // Out of sight until now: whatever he did there, he starts afresh.
            self.puppet = Puppet::default();
            self.mount.clear();
            dt = 1.0 / 60.0;
        }
        self.puppet.raised = if self.own { 1.0 } else { 0.0 };
        self.palette = self.puppet.update(&cue, dt);
        self.lift = 0.0;
        if let Some((_, speed, gone)) = cue.mount {
            if self.class == Some(Class::CamelArcher) {
                // A camel has a mesh and a gait of its own.
                self.lift = crate::camel::bob(gone, speed);
            } else {
                horse.stride(self, speed, dt);
            }
        }
        self.posed_at = clock;
    }

    fn upload(&mut self, world: &mut World) {
        put(world, &mut self.skin, &self.palette);
        if !self.mount.is_empty() {
            put(world, &mut self.mount_skin, &self.mount_palette);
        }
    }

    fn retire(self, world: &mut World) {
        for skin in [self.skin, self.mount_skin].into_iter().flatten() {
            world.remove_skin(skin);
        }
    }
}

fn put(world: &mut World, skin: &mut Option<SkinId>, palette: &[Mat4]) {
    match skin {
        Some(id) => world.set_skin(*id, palette),
        None => *skin = Some(world.add_skin(palette)),
    }
}

/// How one figure is drawn this frame.
struct Draw {
    level: usize,
    /// How far off, for its shadow; none casts none.
    shadow: Option<f32>,
    fade: f32,
    tint: Vec3,
    caparison: bool,
}

impl Kit {
    fn draw(&self, out: &mut Vec<Instance>, parts: &[Part], skin: SkinId, at: Mat4, d: &Draw) {
        let mut shadow = d.shadow.map(|far| self.shade[usize::from(far > 14.0)]);
        for p in parts {
            if p.worn == Worn::Caparison && !d.caparison {
                continue;
            }
            out.push(Instance {
                mesh: p.mesh,
                material: p.material,
                world_from_local: at,
                skin: Some(skin),
                // One plain mesh casts for all of them.
                shadow: shadow
                    .take()
                    .map_or(ShadowCasting::NONE, ShadowCasting::proxy),
                appearance: Appearance {
                    tint: if p.worn == Worn::Coat {
                        d.tint
                    } else {
                        Vec3::ONE
                    },
                    fade: d.fade,
                },
                previous_world_from_local: None,
            });
        }
    }
}

/// An arrow or bolt, 0.8 m from its tail along +Y.
fn missile() -> MeshData {
    let mut b = Builder::new();
    b.append(
        &limb(0.007, 0.007, 0.74, 6, srgb(201, 171, 124)),
        Mat4::IDENTITY,
    );
    b.append(
        &cone(0.013, 0.07, 4, srgb(139, 143, 146)),
        Mat4::from_translation(Vec3::Y * 0.74),
    );
    for k in 0..3 {
        b.append(
            &cuboid(Vec3::new(0.001, 0.055, 0.011), srgb(205, 193, 168), 1.0),
            Mat4::from_rotation_y(k as f32 * std::f32::consts::TAU / 3.0)
                * Mat4::from_translation(Vec3::new(0.0, 0.07, 0.012)),
        );
    }
    b.build()
}

impl Figures {
    pub fn load(world: &mut World) -> Self {
        let mut materials = wardrobe(world);
        let (cuts, horse) = std::thread::scope(|scope| {
            let horse = scope.spawn(|| Model::read(asset!("horse.glb")));
            let cuts: Vec<_> = CLASSES
                .iter()
                .map(|(_, _, glb)| scope.spawn(|| tailor(glb)))
                .collect();
            let cuts: Vec<Cut> = cuts
                .into_iter()
                .map(|t| t.join().expect("a figure's thread"))
                .collect();
            (cuts, horse.join().expect("the horse's thread"))
        });
        let horse = Horse::new(
            world,
            horse.expect("the horse's file reads"),
            &mut materials,
        );
        let kits = CLASSES
            .iter()
            .zip(cuts)
            .map(|(&(class, file, _), cut)| {
                let of = |name: &str| {
                    let id = match name {
                        "livery" => materials.get(&format!("livery-{file}")),
                        name => materials.get(name),
                    };
                    (*id.expect("a known material"), Worn::Always)
                };
                let kit = Kit {
                    levels: cut.levels.map(|parts| hang(world, &parts, &of)),
                    own: hang(world, &cut.own, &of),
                    shade: cut.shade.map(|m| world.add_mesh(&m)),
                };
                (class, kit)
            })
            .collect();
        Self {
            kits,
            horse,
            missile: (
                world.add_mesh(&missile()),
                world.add_material(&flat(Vec4::ONE, 0.7, 0.0)),
            ),
            actors: Vec::new(),
            fallen: HashMap::new(),
            frame: 0,
            clock: 0.0,
        }
    }

    /// A blow lands on soldier `i`, pushing him along `way`.
    pub fn jolt(&mut self, i: usize, way: Vec3) {
        if let Some(a) = self.actors.get_mut(i) {
            a.puppet.jolt(way);
        }
    }

    /// Poses and draws everyone `v` may see, alive or fallen. `fade` is how much of a soldier to
    /// show, 0..1.
    pub fn draw(
        &mut self,
        world: &mut World,
        out: &mut Vec<Instance>,
        b: &Battle,
        v: &View,
        fade: impl Fn(usize, Soldier) -> f32,
    ) {
        self.frame += 1;
        self.clock += f64::from(v.dt);
        let (frame, clock) = (self.frame, self.clock);
        for actor in self.actors.drain(b.soldiers.len().min(self.actors.len())..) {
            actor.retire(world);
        }
        self.actors.resize_with(b.soldiers.len(), Actor::default);
        let far = |pos: Vec3| pos.distance(v.eye);
        let level = |far: f32| LOD.iter().filter(|&&l| far > l * v.zoom).count();
        // The far ones are posed by turns.
        let due = |actor: &Actor, turn: usize, far: f32| {
            let every = match far / v.zoom {
                f if f < LOD[1] => 1,
                f if f < 55.0 => 2,
                f if f < 110.0 => 3,
                _ => 5,
            };
            actor.palette.is_empty() || (frame + turn as u64).is_multiple_of(every)
        };

        // The fallen first: a body goes on from the pose its soldier died in.
        for c in b.corpses.iter().filter(|c| !c.horse) {
            if far(c.pos) > 90.0 {
                continue;
            }
            let key = fell(c);
            if !self.fallen.contains_key(&key) {
                let died = self.actors.iter_mut().zip(&b.soldiers).find(|(a, s)| {
                    !s.vitals.alive
                        && a.class == Some(c.class)
                        && a.seen + 1 == frame
                        && a.cue.is_some_and(|q| q.pos.distance(c.pos) < 1.0)
                });
                let actor = died.map(|(a, _)| std::mem::take(a)).unwrap_or_default();
                self.fallen.insert(key, actor);
            }
        }

        let mut work: Vec<&mut Actor> = Vec::new();
        for (i, (a, s)) in self.actors.iter_mut().zip(&b.soldiers).enumerate() {
            let own = i == b.player;
            let d = s.motion.pos - v.eye;
            let dist = d.length();
            let behind = dist > 8.0 && d.dot(v.dir) < -0.2 * dist;
            if !s.vitals.alive || (!(own && v.first_person) && (behind || dist > 220.0)) {
                continue;
            }
            let next = cue(s, v, own);
            let changed = a.class != Some(s.role.class)
                || a.cue.is_none_or(|q| {
                    q.pos.distance(next.pos) > 6.0 || (q.mount.is_none() && next.mount.is_some())
                });
            if changed {
                a.palette.clear();
                a.class = Some(s.role.class);
            }
            a.cue = Some(next);
            a.own = own && v.first_person;
            a.seen = frame;
            if due(a, i, dist) {
                work.push(a);
            }
        }
        for (k, c) in b.corpses.iter().filter(|c| !c.horse).enumerate() {
            let Some(a) = self.fallen.get_mut(&fell(c)) else {
                continue;
            };
            a.class = Some(c.class);
            a.own = false;
            a.seen = frame;
            let t = b.time - c.died_at;
            let rested = !a.palette.is_empty()
                && matches!(a.cue, Some(Cue { show: Show::Dead { t, .. }, .. }) if t > SETTLED);
            if rested || !due(a, k, far(c.pos)) {
                continue;
            }
            a.cue = Some(Cue {
                pos: c.pos,
                vel: Vec3::ZERO,
                grounded: true,
                mount: None,
                show: Show::Dead { t, fall: c.fall },
                ..a.cue.unwrap_or_else(|| lying(c))
            });
            a.posed_at = a.posed_at.max(clock - 0.3);
            a.pose(&self.horse, clock);
            a.upload(world);
        }

        let horse = &self.horse;
        let hands = std::thread::available_parallelism().map_or(1, |n| n.get().min(6));
        let share = work.len().div_ceil(hands).max(12);
        std::thread::scope(|scope| {
            let mut shares = work.chunks_mut(share);
            let mine = shares.next();
            for part in shares {
                scope.spawn(move || part.iter_mut().for_each(|a| a.pose(horse, clock)));
            }
            for a in mine.into_iter().flatten() {
                a.pose(horse, clock);
            }
        });
        for a in work {
            a.upload(world);
        }

        for (i, (a, s)) in self.actors.iter().zip(&b.soldiers).enumerate() {
            let (true, Some(cue), Some(skin)) = (a.seen == frame, a.cue, a.skin) else {
                continue;
            };
            let dist = far(cue.pos);
            let draw = Draw {
                level: level(dist),
                shadow: (dist < 100.0).then_some(dist),
                fade: fade(i, s),
                tint: COATS[s.persona.look as usize % COATS.len()],
                caparison: s.role.class == Class::Templar,
            };
            let kit = &self.kits[&s.role.class];
            let parts = if a.own {
                &kit.own
            } else {
                &kit.levels[draw.level]
            };
            let at = Mat4::from_translation(cue.pos + Vec3::Y * a.lift);
            kit.draw(out, parts, skin, at, &draw);
            if let (Some((heading, ..)), Some(skin)) = (cue.mount, a.mount_skin)
                && s.role.class != Class::CamelArcher
            {
                let kit = &horse.kit;
                let at = Mat4::from_translation(cue.pos)
                    * Mat4::from_rotation_y(heading + std::f32::consts::PI);
                kit.draw(out, &kit.levels[draw.level], skin, at, &draw);
            }
        }
        for c in &b.corpses {
            let dist = far(c.pos);
            if dist > 90.0 {
                continue;
            }
            let draw = Draw {
                level: level(dist),
                shadow: (dist < 40.0).then_some(dist),
                fade: 1.0,
                tint: COATS[c.look as usize % COATS.len()],
                caparison: c.class == Class::Templar,
            };
            if c.horse {
                if c.class == Class::CamelArcher {
                    continue;
                }
                // Down on its side: rolled about its length at the barrel's height.
                let k = ((b.time - c.died_at) / 0.7).clamp(0.0, 1.0);
                let k = k * k * (3.0 - 2.0 * k);
                let at = Mat4::from_translation(c.pos)
                    * Mat4::from_rotation_y(c.yaw + std::f32::consts::PI)
                    * Mat4::from_translation(Vec3::Y * (1.0 - 0.62 * k))
                    * Mat4::from_rotation_z(-1.45 * k)
                    * Mat4::from_translation(Vec3::NEG_Y);
                let kit = &horse.kit;
                kit.draw(out, &kit.levels[draw.level], horse.fallen, at, &draw);
            } else if let Some(Actor {
                skin: Some(skin), ..
            }) = self.fallen.get(&fell(c))
            {
                let kit = &self.kits[&c.class];
                let at = Mat4::from_translation(c.pos);
                kit.draw(out, &kit.levels[draw.level], *skin, at, &draw);
            }
        }
        // Bodies cleared away, or from another battle.
        let gone: Vec<Fell> = (self.fallen.iter())
            .filter(|(_, a)| a.seen + 120 < frame)
            .map(|(k, _)| *k)
            .collect();
        for key in gone {
            if let Some(actor) = self.fallen.remove(&key) {
                actor.retire(world);
            }
        }
    }

    /// An arrow or bolt from `tail` along `dir`, flying or stuck.
    pub fn missile(&self, out: &mut Vec<Instance>, tail: Vec3, dir: Vec3) {
        let (mesh, material) = self.missile;
        let turn = Quat::from_rotation_arc(Vec3::Y, dir.normalize_or(Vec3::Y));
        let at = Mat4::from_rotation_translation(turn, tail);
        out.push(crate::view::inst(mesh, material, at, Vec3::ONE, false));
    }
}

fn fell(c: &Corpse) -> Fell {
    (c.died_at.to_bits(), c.pos.x.to_bits(), c.look)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_class_fits_the_skeleton_the_puppets_pose() {
        let skeleton = crusader_melee::rig::rig();
        for (class, file, glb) in CLASSES {
            let model = Model::read(glb).unwrap();
            assert_eq!(model.rig.names, skeleton.names, "{file}");
            let livery = LIVERIES.iter().any(|(name, _)| *name == file);
            for level in ["lod0", "lod1", "lod2"] {
                let parts: Vec<_> = model
                    .primitives
                    .iter()
                    .filter(|p| p.node == level)
                    .collect();
                assert!(!parts.is_empty(), "{class:?} {level}");
                for p in parts {
                    assert!(p.material != "livery" || livery, "{file}");
                    // He stands on the ground, whatever the packing did to him.
                    for v in &p.mesh.positions {
                        assert!(v.y > -0.1 && v.y < 4.2, "{file} {level}: {v}");
                    }
                    for w in &p.mesh.weights {
                        assert!((w.element_sum() - 1.0).abs() < 0.03, "{file} {level}: {w}");
                    }
                }
            }
            let own = tailor(glb).own;
            assert!(!own.is_empty(), "{file} has a body to look down at");
        }
    }

    #[test]
    fn the_saddle_carries_its_rider() {
        let model = Model::read(asset!("horse.glb")).unwrap();
        let back = model.rig.names.iter().position(|n| n == SADDLE.0).unwrap();
        for clip in [
            "Ride_Idle_Loop",
            "Walk_Loop",
            "Trot_Loop",
            "Canter_Loop",
            "Gallop_Loop",
        ] {
            let clip = &model.clips[clip];
            for k in 0..8 {
                let mut pose = model.rig.rest.clone();
                clip.sample(clip.duration * k as f32 / 8.0, &mut pose);
                let seat = model.rig.frames(&pose)[back].transform_point3(SADDLE.1);
                assert!((seat.y - puppet::SADDLE).abs() < 0.3, "{seat}");
            }
        }
    }
}
