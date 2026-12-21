//! The soldiers drawn as asset-tooling's humanoid: per-class outfits and arms, clips chosen and
//! timed from the simulation's state, and one GPU joint palette per drawn soldier.
//!
//! Locomotion plays on the whole body, timed by distance walked so feet do not slide; blows,
//! blocks and draws layer over it while moving. Planted strikes use the authored footwork.
//! A blow's clip is timed to the simulation. Its wind-up spans the soldier's wind-up.
//! Its fastest moment (where the hand moves quickest, found when the clips load)
//! falls in the middle of the simulation's blow.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use glam::{Mat4, Quat, Vec3, Vec4};
use render_engine::world::{Appearance, Instance, MeshId, ShadowCasting, SkinId, World};

use crusader_sim::Team;
use crusader_sim::soldier::*;

use crate::content::{Materials, team_color};
use crate::humanoid::{self, Clip, Part, Rig, Socket, Textures, Trs};
use crate::mesh::{Builder, cuboid, lathe};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Outfit {
    KnightLight,
    Knight,
    SoldierLight,
    Soldier,
    Monk,
    MonkLight,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Item {
    Arming,
    Falchion,
    Sabre,
    Great,
    Spear,
    Axe,
    Dagger,
    Kite,
    Round,
    Crossbow,
    Bow,
    Quiver,
    Arrow,
}

impl Item {
    fn file(self) -> &'static str {
        match self {
            Item::Arming => "sword.arming",
            Item::Falchion => "sword.falchion",
            Item::Sabre => "sword.sabre",
            Item::Great => "sword.great",
            Item::Spear => "spear.leaf",
            Item::Axe => "axe.bearded",
            Item::Dagger => "dagger.plain",
            Item::Kite => "shield.kite",
            Item::Round => "shield.round",
            Item::Crossbow => "crossbow",
            Item::Bow => "bow.short",
            Item::Quiver => "quiver.back",
            Item::Arrow => "arrow",
        }
    }
}

/// Rigid pieces are authored in the Ranger's rest space. Resolve their published
/// attachment frames once. Keep the existing headgear and cloth silhouettes.
struct Armour {
    part: Part,
    socket: Socket,
    detail: bool,
}

fn armour_socket(node: &str) -> Option<(String, bool)> {
    let (_, piece) = node.split_once('.')?;
    if piece == "belt" {
        return Some(("pelvis.armor".into(), false));
    }
    let (piece, side) = piece.rsplit_once('_')?;
    if !matches!(side, "l" | "r") {
        return None;
    }
    let (joint, detail) = match piece {
        "spaulder" => ("clavicle", false),
        "pauldron" => ("upperarm", false),
        "cuff" | "couter" => ("lowerarm", true),
        "gauntlet" => ("hand", true),
        "greave" => ("calf", false),
        _ => return None,
    };
    Some((format!("{joint}_{side}.armor"), detail))
}

fn load_armour(
    world: &mut World,
    fig: &Path,
    textures: &mut Textures,
    sockets: &HashMap<String, Socket>,
    kit: &str,
) -> Vec<Armour> {
    let path = fig.join(format!("armor.{kit}.default.gltf"));
    let parts = match humanoid::load_rigid(world, &path, textures) {
        Ok(parts) => parts,
        Err(e) => {
            eprintln!("crusader: optional {kit} armour unavailable ({e})");
            return vec![];
        }
    };
    parts
        .into_iter()
        .filter_map(|part| {
            let (id, detail) = armour_socket(&part.name)?;
            let socket = *sockets.get(&id)?;
            Some(Armour {
                part,
                socket,
                detail,
            })
        })
        .collect()
}

fn shield_guard(dir: AttackDir) -> &'static str {
    match dir {
        AttackDir::Overhead => "Shield_Guard_High_Loop",
        AttackDir::Thrust => "Shield_Guard_Low_Loop",
        AttackDir::Left | AttackDir::Right => "Shield_Guard_Mid_Loop",
    }
}

fn grip_layers(
    weapon: MeleeWeapon,
    shield: bool,
    ranged: Option<RangedWeapon>,
) -> [Option<&'static str>; 2] {
    match ranged {
        Some(RangedWeapon::Crossbow) => [Some("Grip_Crossbow_R"), Some("Grip_Crossbow_L")],
        Some(_) => [None, Some("Grip_Bow_L")],
        None => {
            let shaft = matches!(weapon, MeleeWeapon::Spear | MeleeWeapon::Lance);
            let right = if shaft {
                "Grip_Staff_R"
            } else {
                "Grip_Weapon_R"
            };
            let left = if shield {
                Some("Grip_Shield_L")
            } else if melee_stats(weapon).two_handed {
                Some(if shaft {
                    "Grip_Staff_L"
                } else {
                    "Grip_Weapon_L"
                })
            } else {
                None
            };
            [Some(right), left]
        }
    }
}

/// Keep the grip anchored to the animated palm while matching the simulated
/// point through the horse's gait. The lance mesh extends three metres from grip.
fn lance_frame(hand: Mat4, tip: Option<Vec3>) -> Mat4 {
    let Some(tip) = tip else {
        return hand;
    };
    let grip = hand.w_axis.truncate();
    let delta = tip - grip;
    let Some(axis) = delta.try_normalize() else {
        return hand;
    };
    Mat4::from_scale_rotation_translation(
        Vec3::new(1., delta.length() / 3., 1.),
        Quat::from_rotation_arc(Vec3::Y, axis),
        grip,
    )
}

struct Timing {
    windup: f32,
    strike: f32,
}

/// Procedural headgear over the rig's head (helmets and turbans are not in the figure).
struct Headgear {
    great: MeshId,
    slit: MeshId,
    nasal: MeshId,
    spike: MeshId,
    turban: MeshId,
    coif: MeshId,
    cross: MeshId,
}

pub struct Troops {
    rig: Rig,
    clips: HashMap<String, Clip>,
    timing: HashMap<String, Timing>,
    sockets: HashMap<String, Socket>,
    outfits: HashMap<Outfit, Vec<Part>>,
    items: HashMap<Item, (Vec<Part>, Mat4)>,
    knight_armour: Vec<Armour>,
    soldier_armour: Vec<Armour>,
    lance: [MeshId; 2],
    gear: Headgear,
    skins: Vec<SkinId>,
    used: usize,
    states: HashMap<u64, Anim>,
    head: usize,
    spine3: usize,
    hand_r: usize,
    scratch: Vec<Trs>,
    globals: Vec<Mat4>,
    palette: Vec<Mat4>,
    bind_globals: Vec<Mat4>,
    horse: Option<Horse>,
}

#[derive(Clone)]
struct Anim {
    /// Locomotion phase in cycles.
    phase: f32,
    /// The horse's pose, smoothed like the rider's.
    horse_pose: Vec<Trs>,
    pose: Vec<Trs>,
    seen: bool,
}

pub fn assets_dir() -> PathBuf {
    std::env::var_os("CRUSADER_ASSETS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("assets")
                .join("humanoid")
        })
}

/// Rolled edges and overlapping wraps are baked into the gear, without extra draw calls.
fn band(mesh: &mut Builder, radius: f32, y: f32, half_height: f32, tilt: f32, color: Vec4) {
    let edge = lathe(
        &[
            (radius - 0.012, -half_height),
            (radius, -half_height * 0.68),
            (radius + 0.003, 0.0),
            (radius, half_height * 0.68),
            (radius - 0.012, half_height),
        ],
        24,
        color,
        false,
    );
    mesh.append(
        &edge,
        Mat4::from_translation(Vec3::Y * y) * Mat4::from_rotation_z(tilt),
    );
}

fn headgear(world: &mut World) -> Headgear {
    let white = Vec4::ONE;
    let add = |world: &mut World, b: Builder| world.add_mesh(&b.build());
    let mut great = lathe(
        &[
            (0.0, -0.17),
            (0.125, -0.17),
            (0.13, -0.05),
            (0.128, 0.08),
            (0.11, 0.13),
            (0.0, 0.14),
        ],
        14,
        white,
        false,
    );
    let bronze = Vec4::new(0.94, 0.59, 0.23, 1.0);
    band(&mut great, 0.131, 0.076, 0.009, 0.0, bronze);
    band(&mut great, 0.13, -0.151, 0.008, 0.0, bronze);
    great.append(
        &cuboid(Vec3::new(0.009, 0.111, 0.005), bronze, 1.0),
        Mat4::from_translation(Vec3::new(0.0, -0.036, -0.13)),
    );
    // Two recessed-looking eye slits and rows of breaths follow the curvature of the face.
    let mut slit = Builder::new();
    for side in [-1.0, 1.0] {
        let visor = cuboid(Vec3::new(0.037, 0.008, 0.003), white, 1.0);
        let around = |angle: f32, y: f32| {
            Mat4::from_rotation_y(side * angle) * Mat4::from_translation(Vec3::new(0.0, y, -0.13))
        };
        slit.append(&visor, around(0.37, 0.02));
        let vent = cuboid(Vec3::new(0.004, 0.007, 0.002), white, 1.0);
        for row in 0..3 {
            for col in 0..4 {
                slit.append(
                    &vent,
                    around(0.18 + 0.145 * col as f32, -0.04 - 0.026 * row as f32),
                );
            }
        }
    }
    let mut nasal = lathe(
        &[
            (0.112, -0.02),
            (0.116, 0.03),
            (0.1, 0.09),
            (0.05, 0.14),
            (0.0, 0.17),
        ],
        14,
        white,
        false,
    );
    nasal.append(
        &cuboid(Vec3::new(0.012, 0.06, 0.01), white, 1.0),
        Mat4::from_translation(Vec3::new(0.0, -0.06, -0.116)),
    );
    band(&mut nasal, 0.119, 0.003, 0.012, 0.0, bronze);
    let mut spike = lathe(
        &[
            (0.112, -0.02),
            (0.115, 0.04),
            (0.08, 0.13),
            (0.03, 0.2),
            (0.008, 0.27),
        ],
        12,
        white,
        false,
    );
    band(&mut spike, 0.047, 0.18, 0.008, 0.0, bronze);
    let mut turban = lathe(
        &[
            (0.105, -0.0),
            (0.132, 0.02),
            (0.142, 0.06),
            (0.128, 0.1),
            (0.1, 0.13),
            (0.05, 0.15),
            (0.0, 0.155),
        ],
        14,
        white,
        false,
    );
    for (r, y, h, tilt, shade) in [
        (0.139, 0.032, 0.026, 0.12, 0.74),
        (0.146, 0.057, 0.023, -0.17, 0.98),
        (0.138, 0.081, 0.022, 0.16, 0.84),
        (0.125, 0.105, 0.019, -0.11, 1.0),
        (0.097, 0.13, 0.014, -0.08, 0.86),
    ] {
        band(
            &mut turban,
            r,
            y,
            h,
            tilt,
            Vec4::new(shade, shade, shade, 1.0),
        );
    }
    let coif = lathe(
        &[
            (0.1, -0.16),
            (0.116, -0.1),
            (0.118, 0.0),
            (0.11, 0.06),
            (0.07, 0.115),
            (0.0, 0.13),
        ],
        14,
        white,
        false,
    );
    let mut cross = Builder::new();
    cross.append(
        &cuboid(Vec3::new(0.035, 0.16, 0.004), white, 1.0),
        Mat4::IDENTITY,
    );
    cross.append(
        &cuboid(Vec3::new(0.11, 0.035, 0.004), white, 1.0),
        Mat4::from_translation(Vec3::new(0.0, 0.05, 0.0)),
    );
    Headgear {
        great: add(world, great),
        slit: add(world, slit),
        nasal: add(world, nasal),
        spike: add(world, spike),
        turban: add(world, turban),
        coif: add(world, coif),
        cross: add(world, cross),
    }
}

impl Troops {
    /// Loads the figure; `None` (with the reason printed) when its files are missing, and the
    /// game falls back to its procedural soldiers.
    pub fn load(world: &mut World, weave: render_engine::world::TextureId) -> Option<Self> {
        let dir = assets_dir();
        match Self::try_load(world, &dir, weave) {
            Ok(t) => Some(t),
            Err(e) => {
                eprintln!(
                    "crusader: humanoid soldiers unavailable ({e}); run scripts/fetch-humanoid.sh. Drawing procedural soldiers."
                );
                None
            }
        }
    }

    fn try_load(
        world: &mut World,
        dir: &Path,
        weave: render_engine::world::TextureId,
    ) -> Result<Self, String> {
        let fig = dir.join("figure");
        let eq = dir.join("equipment");
        let rig_doc = humanoid::Doc::open(&fig.join("humanoid.ranger.male.outfit.knight.gltf"))?;
        let rig = Rig::from_doc(&rig_doc)?;
        drop(rig_doc);
        let mut textures = Textures::new(weave);
        let mut outfits = HashMap::new();
        for (o, file) in [
            (
                Outfit::KnightLight,
                "humanoid.ranger.male.outfit.knight.skin.light.gltf",
            ),
            (Outfit::Knight, "humanoid.ranger.male.outfit.knight.gltf"),
            (
                Outfit::SoldierLight,
                "humanoid.ranger.male.outfit.soldier.skin.light.gltf",
            ),
            (Outfit::Soldier, "humanoid.ranger.male.outfit.soldier.gltf"),
            (Outfit::Monk, "humanoid.ranger.male.outfit.monk.gltf"),
            (
                Outfit::MonkLight,
                "humanoid.ranger.male.outfit.monk.skin.light.gltf",
            ),
        ] {
            outfits.insert(
                o,
                humanoid::load_outfit(world, &rig, &fig.join(file), &mut textures)?,
            );
        }
        let mut clips = HashMap::new();
        for family in [
            "base",
            "combat",
            "sword",
            "strike",
            "defend",
            "bow-upper",
            "crossbow",
            "hit",
            "ready",
            "guard",
            "raid",
            "ride",
        ] {
            humanoid::load_clips(
                &rig,
                &fig.join(format!("humanoid.ranger.male.clips.{family}.glb")),
                &mut clips,
            )?;
        }
        let sockets = humanoid::load_sockets(
            &rig,
            &fig.join("humanoid.ranger.male.default.humanoid-sockets.json"),
        );
        let mut items = HashMap::new();
        for item in [
            Item::Arming,
            Item::Falchion,
            Item::Sabre,
            Item::Great,
            Item::Spear,
            Item::Axe,
            Item::Dagger,
            Item::Kite,
            Item::Round,
            Item::Crossbow,
            Item::Bow,
            Item::Quiver,
            Item::Arrow,
        ] {
            let parts = humanoid::load_rigid(
                world,
                &eq.join(format!("equipment.{}.default.gltf", item.file())),
                &mut textures,
            )?;
            let grip = humanoid::load_grip(&eq.join(format!(
                "equipment.{}.default.humanoid-item.json",
                item.file()
            )));
            items.insert(item, (parts, grip));
        }
        let head = rig.joint("Head").ok_or("no Head joint")?;
        let spine3 = rig.joint("spine_03").ok_or("no spine_03 joint")?;
        let hand_r = rig.joint("hand_r").ok_or("no hand_r joint")?;
        let mut bind_globals = Vec::new();
        rig.globals(&rig.rest, &mut bind_globals);
        let mut troops = Self {
            timing: HashMap::new(),
            knight_armour: load_armour(world, &fig, &mut textures, &sockets, "knight"),
            soldier_armour: load_armour(world, &fig, &mut textures, &sockets, "soldier"),
            lance: [
                world.add_mesh(
                    &lathe(
                        &[
                            (0.026, -0.6),
                            (0.023, -0.15),
                            (0.018, 0.12),
                            (0.024, 0.15),
                            (0.014, 2.77),
                        ],
                        10,
                        Vec4::ONE,
                        true,
                    )
                    .build(),
                ),
                world.add_mesh(
                    &lathe(
                        &[(0.018, 2.68), (0.018, 2.78), (0.035, 2.83), (0., 3.)],
                        8,
                        Vec4::ONE,
                        true,
                    )
                    .build(),
                ),
            ],
            gear: headgear(world),
            scratch: rig.rest.clone(),
            globals: Vec::new(),
            palette: Vec::new(),
            bind_globals,
            horse: Horse::load(world, &mut textures),
            rig,
            clips,
            sockets,
            outfits,
            items,
            skins: Vec::new(),
            used: 0,
            states: HashMap::new(),
            head,
            spine3,
            hand_r,
        };
        troops.measure_strikes();
        Ok(troops)
    }

    /// Finds each blow clip's fastest moment of the weapon hand.
    fn measure_strikes(&mut self) {
        let names: Vec<String> = self.clips.keys().cloned().collect();
        let mut pose = self.rig.rest.clone();
        let mut g = Vec::new();
        for name in names {
            pose.clone_from(&self.rig.rest);
            let clip = &self.clips[&name];
            let steps = 60;
            let mut prev: Option<Vec3> = None;
            let mut best = (0.0f32, 0.0f32);
            for k in 0..=steps {
                let t = clip.duration * k as f32 / steps as f32;
                clip.sample(t, &mut pose, |_| true);
                self.rig.globals(&pose, &mut g);
                let hand = g[self.hand_r].w_axis.truncate();
                if let Some(p) = prev {
                    let v = (hand - p).length();
                    if v > best.1 {
                        best = (t, v);
                    }
                }
                prev = Some(hand);
            }
            let peak = best.0;
            let windup = (peak - 0.12).max(0.0).min(clip.duration * 0.8);
            let strike = (peak + 0.12).min(clip.duration);
            self.timing.insert(name, Timing { windup, strike });
        }
    }

    pub fn begin_frame(&mut self) {
        self.used = 0;
        for a in self.states.values_mut() {
            a.seen = false;
        }
    }

    pub fn end_frame(&mut self) {
        self.states.retain(|_, a| a.seen);
    }

    fn clip(&self, name: &str) -> Option<&Clip> {
        self.clips.get(name)
    }

    /// Draws one soldier (or corpse when `dead_for` is set).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        world: &mut World,
        out: &mut Vec<Instance>,
        mats: &Materials,
        key: u64,
        s: &DrawSoldier,
        dt: f32,
        first_person: bool,
        shadows: bool,
    ) {
        let info = class_info(s.class);
        let stats = melee_stats(info.melee);
        let rig_len = self.rig.names.len();
        let mut anim = self.states.remove(&key).unwrap_or_else(|| Anim {
            phase: 0.0,
            pose: self.rig.rest.clone(),
            horse_pose: Vec::new(),
            seen: true,
        });
        anim.seen = true;

        // Locomotion.
        let rot = Quat::from_rotation_y(s.yaw);
        let local = rot.inverse() * Vec3::new(s.vel.x, 0.0, s.vel.z);
        let speed = local.length();
        let ranged = s.wield == Wield::Ranged;
        let shield = s.shield && info.shield.is_some() && !ranged && !stats.two_handed;
        let idle = match (ranged, info.ranged, info.melee) {
            (true, Some(RangedWeapon::Crossbow), _) => "Crossbow_Idle_Loop",
            (true, _, _) => "Bow_Idle_Loop",
            (false, _, MeleeWeapon::Spear) => "Spear_Idle_Loop",
            (false, _, _) if stats.two_handed => "TwoHand_Idle_Loop",
            _ if shield => "Idle_Shield_Loop",
            _ => "Sword_Idle",
        };
        let riding = s
            .mount
            .filter(|_| self.horse.is_some() && s.dead_for.is_none());
        // A rider's gait is its horse's: (rider clip, horse clip, the horse clip's speed).
        let gait = riding.map(|m| {
            let v = m.speed.abs();
            if v < 0.3 {
                ("Ride_Idle_Loop", "Ride_Idle_Loop", 0.0)
            } else if v < 2.6 {
                ("Ride_Walk_Loop", "Walk_Loop", 1.5)
            } else if v < 4.4 {
                ("Ride_Trot_Loop", "Trot_Loop", 3.4)
            } else if v < 6.8 {
                ("Ride_Canter_Loop", "Canter_Loop", 5.0)
            } else {
                ("Ride_Gallop_Loop", "Gallop_Loop", 8.0)
            }
        });
        let (loco, nominal) = if let Some((rider, _, v)) = gait {
            (rider, v)
        } else if !s.grounded && s.dead_for.is_none() {
            ("Jump_Loop", 1.0)
        } else if speed < 0.25 {
            (idle, 1.0)
        } else {
            let fwd = -local.z;
            let side = local.x;
            if fwd.abs() >= side.abs() {
                if fwd > 0.0 {
                    if speed > 5.0 {
                        ("Sprint_Loop", 6.2)
                    } else if speed > 2.2 {
                        ("Jog_Fwd_Loop", 3.6)
                    } else {
                        ("Walk_Loop", 1.45)
                    }
                } else if speed > 2.2 {
                    ("Jog_Bwd_Loop", 3.0)
                } else {
                    ("Walk_Bwd_Loop", 1.3)
                }
            } else if side > 0.0 {
                if speed > 2.2 {
                    ("Jog_Strafe_Right_Loop", 3.3)
                } else {
                    ("Walk_Strafe_Right_Loop", 1.4)
                }
            } else if speed > 2.2 {
                ("Jog_Strafe_Left_Loop", 3.3)
            } else {
                ("Walk_Strafe_Left_Loop", 1.4)
            }
        };
        let mut pose = std::mem::take(&mut self.scratch);
        pose.clone_from(&self.rig.rest);
        let loco_speed = riding.map(|m| m.speed.abs()).unwrap_or(speed);
        if let Some(c) = self.clip(loco) {
            let rate = if loco_speed < 0.25 || nominal <= 0.0 {
                1.0 / c.duration
            } else {
                loco_speed / nominal / c.duration
            };
            anim.phase = (anim.phase + dt * rate).fract();
            c.sample(anim.phase * c.duration, &mut pose, |_| true);
        }

        // Actions over it.
        let blow = |dir: AttackDir| -> &'static str {
            match info.melee {
                MeleeWeapon::Dagger if dir == AttackDir::Thrust => "Dagger_Stab_R",
                MeleeWeapon::Spear | MeleeWeapon::Lance => match dir {
                    AttackDir::Overhead => "Spear_Thrust_B",
                    _ => "Spear_Thrust_A",
                },
                MeleeWeapon::GreatSword | MeleeWeapon::BeardedAxe => match dir {
                    AttackDir::Right => "TwoHand_Swing_A",
                    AttackDir::Left => "TwoHand_Swing_B",
                    AttackDir::Overhead => "TwoHand_Swing_C",
                    AttackDir::Thrust => "Spear_Thrust_A",
                },
                MeleeWeapon::Mace => match dir {
                    AttackDir::Right => "Mace_Swing_A",
                    AttackDir::Left => "Mace_Swing_B",
                    _ => "Mace_Swing_C",
                },
                _ => match dir {
                    AttackDir::Right => "Sword_Slash_Mid_R",
                    AttackDir::Left => "Sword_Slash_Mid_L",
                    AttackDir::Overhead => "Sword_Slash_High_C",
                    AttackDir::Thrust => "Sword_Regular_B",
                },
            }
        };
        let parry = match info.melee {
            MeleeWeapon::Spear => "Spear_Parry",
            MeleeWeapon::GreatSword | MeleeWeapon::BeardedAxe => "TwoHand_Parry",
            MeleeWeapon::Mace => "Mace_Parry",
            MeleeWeapon::Dagger => "Dagger_Parry",
            _ => "Sword_Parry",
        };
        // (clip, time, full body)
        let action: Option<(&str, f32, bool)> = if let Some((t, _)) = s.dead_for {
            Some(("Death01", t, true))
        } else {
            match s.action {
                Action::Ready { .. } if s.lance_tip.is_some() => None,
                Action::Ready { dir, t } => {
                    let name = blow(dir);
                    let w = self.timing.get(name).map(|x| x.windup).unwrap_or(0.3);
                    Some((name, (t / stats.windup).min(1.0) * w, false))
                }
                Action::Swing { dir, t, .. } => {
                    let name = blow(dir);
                    let (w, k) = self
                        .timing
                        .get(name)
                        .map(|x| (x.windup, x.strike))
                        .unwrap_or((0.3, 0.6));
                    Some((name, w + (t / stats.swing).min(1.0) * (k - w), false))
                }
                Action::Recover {
                    t,
                    dur,
                    dir,
                    bounced,
                } => {
                    if bounced {
                        Some(("Hit_Upper_Front", t / dur * 0.5, false))
                    } else {
                        let name = blow(dir);
                        let k = self.timing.get(name).map(|x| x.strike).unwrap_or(0.6);
                        let d = self.clip(name).map(|c| c.duration).unwrap_or(1.0);
                        Some((name, k + (t / dur).min(1.0) * (d - k) * 0.6, false))
                    }
                }
                Action::Block { dir, t } => {
                    if shield {
                        Some((shield_guard(dir), t, false))
                    } else {
                        let d = self.clip(parry).map(|c| c.duration).unwrap_or(1.0);
                        Some((parry, (t * 2.0).min(d * 0.3), false))
                    }
                }
                Action::Stagger { t, .. } => Some(("Hit_Chest", t, true)),
                Action::Kick { t, .. } => {
                    let d = self.clip("Kick_Front").map(|c| c.duration).unwrap_or(1.0);
                    Some(("Kick_Front", t / 0.5 * d * 0.8, true))
                }
                Action::Aim { t } => match info.ranged {
                    Some(RangedWeapon::Crossbow) => Some(("Crossbow_Aim_Loop", t, false)),
                    _ => {
                        let r = ranged_stats(RangedWeapon::CompositeBow);
                        let d = self
                            .clip("Bow_Draw_Upper")
                            .map(|c| c.duration)
                            .unwrap_or(1.0);
                        if t < r.draw {
                            Some(("Bow_Draw_Upper", t / r.draw * d, false))
                        } else {
                            Some(("Bow_Hold_Upper_Loop", t - r.draw, false))
                        }
                    }
                },
                Action::Reload { t, dur } => match info.ranged {
                    Some(RangedWeapon::Crossbow) => {
                        let d = self
                            .clip("Crossbow_Reload")
                            .map(|c| c.duration)
                            .unwrap_or(1.0);
                        if t < 0.3 {
                            Some(("Crossbow_Fire", t, false))
                        } else {
                            Some((
                                "Crossbow_Reload",
                                (t - 0.3) / (dur - 0.3).max(0.1) * d,
                                true,
                            ))
                        }
                    }
                    _ => {
                        if t < 0.2 {
                            Some(("Bow_Release_Upper", t, false))
                        } else {
                            let d = self
                                .clip("Bow_Recovery_Upper")
                                .map(|c| c.duration)
                                .unwrap_or(1.0);
                            Some((
                                "Bow_Recovery_Upper",
                                (t - 0.2) / (dur - 0.2).max(0.1) * d,
                                false,
                            ))
                        }
                    }
                },
                Action::Switch { t } => Some(("Sword_Draw", t * 1.5, false)),
                Action::Idle => {
                    if ranged && info.ranged == Some(RangedWeapon::Crossbow) {
                        Some((
                            "Crossbow_Idle_Loop",
                            anim.phase * self.clip("Crossbow_Idle_Loop").map_or(1., |c| c.duration),
                            false,
                        ))
                    } else {
                        None
                    }
                }
            }
        };
        if let Some((name, t, full)) = action
            && let Some(c) = self.clips.get(name)
        {
            let looped = name.ends_with("_Loop");
            let t = if looped {
                t % c.duration
            } else {
                t.min(c.duration)
            };
            let upper = &self.rig.upper;
            let planted = riding.is_none()
                && s.grounded
                && speed < 0.25
                && matches!(
                    s.action,
                    Action::Ready { .. }
                        | Action::Swing { .. }
                        | Action::Recover { bounced: false, .. }
                );
            let whole = (full && riding.is_none()) || planted;
            c.sample(t, &mut pose, |j| whole || upper[j]);
        }
        // Grip clips key fingers only. Keep the drawing hand free for the string.
        if s.dead_for.is_none() {
            for name in grip_layers(info.melee, shield, info.ranged.filter(|_| ranged))
                .into_iter()
                .flatten()
            {
                if let Some(grip) = self.clip(name) {
                    grip.sample(0., &mut pose, |_| true);
                }
            }
        }

        // Smooth toward the target pose: clip switches blend over a few frames.
        let k = if s.dead_for.is_some() {
            1.0
        } else {
            1.0 - (-dt / 0.06).exp()
        };
        if anim.pose.len() != rig_len {
            anim.pose.clone_from(&pose);
        }
        for j in 0..rig_len {
            anim.pose[j] = anim.pose[j].lerp(&pose[j], k);
        }
        self.scratch = pose;

        // Globals, the look's pitch bending the spine, and the palette.
        let mut globals = std::mem::take(&mut self.globals);
        self.rig.globals(&anim.pose, &mut globals);
        if s.dead_for.is_none() {
            let pitch = s.pitch * 0.8;
            let pivot = globals[self.spine3].w_axis.truncate();
            // A rider turns in the saddle toward where he looks.
            let twist = riding.map(|m| {
                let mut d = s.yaw - m.heading;
                while d > std::f32::consts::PI {
                    d -= std::f32::consts::TAU;
                }
                while d < -std::f32::consts::PI {
                    d += std::f32::consts::TAU;
                }
                d.clamp(-1.4, 1.4)
            });
            // The figure faces +Z: its right is -X; looking up turns the chest back about it.
            let bend = Mat4::from_translation(pivot)
                * Mat4::from_quat(
                    Quat::from_rotation_y(twist.unwrap_or(0.0))
                        * Quat::from_axis_angle(Vec3::NEG_X, -pitch),
                )
                * Mat4::from_translation(-pivot);
            for j in 0..rig_len {
                if self.descends(j, self.spine3) {
                    globals[j] = bend * globals[j];
                }
            }
        }
        if first_person {
            // Hide the head: the camera is inside it.
            let pivot = globals[self.head].w_axis.truncate();
            let squash = Mat4::from_translation(pivot)
                * Mat4::from_scale(Vec3::splat(0.001))
                * Mat4::from_translation(-pivot);
            for j in 0..rig_len {
                if self.descends(j, self.head) {
                    globals[j] = squash * globals[j];
                }
            }
        }
        self.palette.clear();
        for j in 0..rig_len {
            self.palette.push(globals[j] * self.rig.inv_bind[j]);
        }
        let skin = if self.used < self.skins.len() {
            let id = self.skins[self.used];
            world.set_skin(id, &self.palette);
            id
        } else {
            let id = world.add_skin(&self.palette);
            self.skins.push(id);
            id
        };
        self.used += 1;

        // The body: the figure faces +Z, the soldier -Z. A rider sits on his horse's saddle.
        let mut body = Mat4::from_rotation_translation(
            rot * Quat::from_rotation_y(std::f32::consts::PI),
            s.pos,
        );
        if let (Some(m), Some((_, horse_clip, _))) = (riding, gait)
            && let Some(seat) =
                self.draw_horse(world, out, &mut anim, s, m, horse_clip, dt, shadows, None)
        {
            body = seat;
        }
        let (outfit, tint) = self.dress(s.class, s.team, s.look);
        let shadow = if shadows {
            ShadowCasting::ALL
        } else {
            ShadowCasting::NONE
        };
        if let Some(parts) = self.outfits.get(&outfit) {
            for p in parts {
                out.push(Instance {
                    mesh: if s.distant { p.far_mesh } else { p.mesh },
                    material: p.material,
                    world_from_local: body,
                    skin: Some(skin),
                    shadow,
                    appearance: Appearance {
                        tint: if p.tintable { tint } else { Vec3::ONE },
                        fade: 1.0,
                    },
                    previous_world_from_local: None,
                });
            }
        }
        // Headgear and the cross on the chest.
        let delta = |g: &Mat4, b: &Mat4| {
            let (_, rg, _) = g.to_scale_rotation_translation();
            let (_, rb, _) = b.to_scale_rotation_translation();
            rg * rb.inverse()
        };
        let head_rot = delta(&globals[self.head], &self.bind_globals[self.head]);
        let head_pos = globals[self.head].w_axis.truncate();
        let gear_m = |off: Vec3| {
            body * Mat4::from_rotation_translation(head_rot, head_pos + head_rot * off)
                * Mat4::from_rotation_y(std::f32::consts::PI)
        };
        let headm = gear_m(Vec3::new(0.0, 0.085, 0.015));
        let g = &self.gear;
        let plain = |mesh, material, m, tint: Vec3, shadow: bool| Instance {
            mesh,
            material,
            world_from_local: m,
            skin: None,
            shadow: if shadow {
                ShadowCasting::ALL
            } else {
                ShadowCasting::NONE
            },
            appearance: Appearance { tint, fade: 1.0 },
            previous_world_from_local: None,
        };
        let armour = match outfit {
            Outfit::KnightLight | Outfit::Knight => self.knight_armour.as_slice(),
            Outfit::SoldierLight | Outfit::Soldier => self.soldier_armour.as_slice(),
            _ => &[],
        };
        for Armour {
            part,
            socket,
            detail,
        } in armour
        {
            if s.distant && *detail {
                continue;
            }
            let m = body * globals[socket.joint] * socket.offset;
            out.push(plain(
                if s.distant { part.far_mesh } else { part.mesh },
                part.material,
                m,
                Vec3::ONE,
                shadows,
            ));
        }
        if !first_person {
            match s.class {
                Class::Knight | Class::Hospitaller | Class::Templar => {
                    if s.look.is_multiple_of(3) && s.class == Class::Knight {
                        out.push(plain(g.coif, mats.mail, headm, Vec3::ONE, false));
                        out.push(plain(g.nasal, mats.plate, headm, Vec3::ONE, shadows));
                    } else {
                        out.push(plain(g.great, mats.plate, headm, Vec3::ONE, shadows));
                        out.push(plain(g.slit, mats.dark, headm, Vec3::ONE, false));
                    }
                }
                Class::Sergeant | Class::Crossbowman => {
                    out.push(plain(g.coif, mats.mail, headm, Vec3::ONE, false));
                    out.push(plain(
                        g.nasal,
                        mats.plate,
                        headm,
                        Vec3::splat(0.85),
                        shadows,
                    ));
                }
                Class::Mamluk | Class::Ghulam => {
                    out.push(plain(
                        g.spike,
                        mats.plate,
                        headm,
                        Vec3::new(0.95, 0.88, 0.75),
                        shadows,
                    ));
                    let t = if s.class == Class::Ghulam {
                        Vec3::new(0.05, 0.2, 0.08)
                    } else {
                        Vec3::splat(0.9)
                    };
                    out.push(plain(
                        g.turban,
                        mats.cloth,
                        headm * Mat4::from_scale(Vec3::new(1.03, 0.45, 1.03)),
                        t,
                        false,
                    ));
                }
                Class::Spearman | Class::Archer | Class::HorseArcher | Class::CamelArcher => {
                    let t = [
                        Vec3::splat(0.92),
                        Vec3::new(0.9, 0.85, 0.6),
                        Vec3::new(0.15, 0.35, 0.2),
                        Vec3::new(0.6, 0.15, 0.1),
                    ][(s.look >> 4) as usize % 4];
                    out.push(plain(g.turban, mats.cloth, headm, t, shadows));
                }
            }
        }
        if matches!(s.class, Class::Knight | Class::Hospitaller | Class::Templar) {
            let chest_rot = delta(&globals[self.spine3], &self.bind_globals[self.spine3]);
            let chest_pos = globals[self.spine3].w_axis.truncate();
            let color = if s.class == Class::Hospitaller {
                Vec3::splat(0.9)
            } else {
                Vec3::new(0.6, 0.03, 0.03)
            };
            for (off, flip) in [
                (Vec3::new(0.0, 0.02, 0.165), false),
                (Vec3::new(0.0, 0.02, -0.17), true),
            ] {
                let m = body
                    * Mat4::from_rotation_translation(chest_rot, chest_pos + chest_rot * off)
                    * if flip {
                        Mat4::from_rotation_y(std::f32::consts::PI)
                    } else {
                        Mat4::IDENTITY
                    };
                out.push(plain(g.cross, mats.cloth, m, color, false));
            }
        }

        // Arms in the hands.
        let socket = |id: &str| {
            self.sockets
                .get(id)
                .map(|s| body * globals[s.joint] * s.offset)
        };
        if info.melee == MeleeWeapon::Lance
            && !ranged
            && let Some(hand) = socket("hand_r.staff")
        {
            let m = lance_frame(hand, s.lance_tip);
            for (mesh, material) in self.lance.into_iter().zip([mats.shaft, mats.steel]) {
                out.push(plain(mesh, material, m, Vec3::ONE, shadows));
            }
        }
        let mut hold = |item: Item, at: Option<Mat4>, tint: Vec3| {
            if let (Some(m), Some((parts, grip))) = (at, self.items.get(&item)) {
                let m = m * grip.inverse();
                for p in parts {
                    out.push(Instance {
                        mesh: if s.distant { p.far_mesh } else { p.mesh },
                        material: p.material,
                        world_from_local: m,
                        skin: None,
                        shadow: if shadows {
                            ShadowCasting::ALL
                        } else {
                            ShadowCasting::NONE
                        },
                        appearance: Appearance {
                            tint: if p.tintable { tint } else { Vec3::ONE },
                            fade: 1.0,
                        },
                        previous_world_from_local: None,
                    });
                }
            }
        };
        let melee_item = match info.melee {
            MeleeWeapon::ArmingSword => Item::Arming,
            MeleeWeapon::Falchion => Item::Falchion,
            MeleeWeapon::Sabre => Item::Sabre,
            MeleeWeapon::GreatSword => Item::Great,
            MeleeWeapon::Spear => Item::Spear,
            MeleeWeapon::BeardedAxe => Item::Axe,
            MeleeWeapon::Dagger => Item::Dagger,
            MeleeWeapon::Lance => Item::Spear,
            MeleeWeapon::Mace => Item::Arming,
        };
        if ranged {
            match info.ranged {
                Some(RangedWeapon::Crossbow) => {
                    hold(Item::Crossbow, socket("hand_r.crossbow"), Vec3::ONE)
                }
                _ => {
                    hold(Item::Bow, socket("hand_l.bow"), Vec3::ONE);
                    if matches!(s.action, Action::Aim { .. }) {
                        hold(Item::Arrow, socket("hand_r.arrow"), Vec3::ONE);
                    }
                }
            }
            hold(melee_item, socket("hip_l.stowed"), Vec3::ONE);
        } else if info.melee != MeleeWeapon::Lance {
            let frame = if melee_item == Item::Spear {
                "hand_r.staff"
            } else {
                "hand_r.weapon"
            };
            hold(melee_item, socket(frame), Vec3::ONE);
        }
        if info.ranged.is_some() && !first_person {
            hold(Item::Quiver, socket("back.quiver"), Vec3::ONE);
        }
        if let Some(kind) = info.shield.filter(|_| s.shield) {
            let item = if kind == ShieldKind::Kite {
                Item::Kite
            } else {
                Item::Round
            };
            // The face takes the soldier's painted arms; the kite's raised cross is painted
            // into them.
            let face = if kind == ShieldKind::Kite {
                mats.arms.kite(s.class, s.look)
            } else {
                mats.arms.round(s.look)
            };
            let at = if shield {
                socket("hand_l.shield")
            } else if !first_person {
                socket("back.stowed")
            } else {
                None
            };
            if let (Some(m), Some((parts, grip))) = (at, self.items.get(&item)) {
                let m = m * grip.inverse();
                for p in parts {
                    let material = match (kind, p.surface.as_str()) {
                        (ShieldKind::Kite, "paint") | (ShieldKind::Round, "paint.red") => face,
                        (ShieldKind::Kite, "paint.red") => continue,
                        _ => p.material,
                    };
                    out.push(Instance {
                        mesh: if s.distant { p.far_mesh } else { p.mesh },
                        material,
                        world_from_local: m,
                        skin: None,
                        shadow: if shadows {
                            ShadowCasting::ALL
                        } else {
                            ShadowCasting::NONE
                        },
                        appearance: Appearance::DEFAULT,
                        previous_world_from_local: None,
                    });
                }
            }
        }
        self.globals = globals;
        self.states.insert(key, anim);
    }

    fn descends(&self, mut j: usize, ancestor: usize) -> bool {
        loop {
            if j == ancestor {
                return true;
            }
            match self.rig.parent[j] {
                Some(p) => j = p,
                None => return false,
            }
        }
    }

    /// The outfit and the tint of its tabard, coat or robe.
    fn dress(&self, class: Class, team: Team, look: u32) -> (Outfit, Vec3) {
        let pick = |opts: &[Vec3]| opts[(look as usize >> 3) % opts.len()];
        let lin = |r: u8, g: u8, b: u8| crate::mesh::srgb(r, g, b).truncate();
        let _ = team;
        match class {
            Class::Knight => (Outfit::KnightLight, lin(236, 232, 220)),
            Class::Hospitaller => (Outfit::KnightLight, lin(26, 24, 24)),
            Class::Sergeant => (
                Outfit::SoldierLight,
                pick(&[
                    lin(70, 60, 50),
                    lin(40, 50, 90),
                    lin(110, 40, 30),
                    lin(60, 80, 50),
                    lin(130, 110, 75),
                ]),
            ),
            Class::Crossbowman => (
                Outfit::SoldierLight,
                pick(&[lin(170, 150, 110), lin(150, 130, 95), lin(120, 95, 70)]),
            ),
            Class::Mamluk => (
                Outfit::Soldier,
                pick(&[
                    lin(150, 30, 25),
                    lin(190, 140, 40),
                    lin(30, 70, 110),
                    lin(30, 90, 50),
                ]),
            ),
            Class::Spearman => (
                if look.is_multiple_of(3) {
                    Outfit::MonkLight
                } else {
                    Outfit::Monk
                },
                pick(&[
                    lin(200, 170, 90),
                    lin(60, 110, 60),
                    lin(170, 80, 40),
                    lin(210, 200, 170),
                ]),
            ),
            Class::Archer => (
                Outfit::Monk,
                pick(&[
                    lin(230, 225, 205),
                    lin(60, 80, 130),
                    lin(160, 130, 80),
                    lin(40, 110, 90),
                ]),
            ),
            Class::Ghulam => (
                Outfit::Knight,
                pick(&[lin(25, 60, 35), lin(30, 30, 35), lin(90, 25, 25)]),
            ),
            Class::Templar => (Outfit::KnightLight, lin(238, 236, 228)),
            Class::HorseArcher | Class::CamelArcher => (
                if look.is_multiple_of(2) {
                    Outfit::Soldier
                } else {
                    Outfit::Monk
                },
                pick(&[
                    lin(170, 120, 60),
                    lin(120, 40, 30),
                    lin(60, 90, 120),
                    lin(200, 180, 130),
                ]),
            ),
        }
    }
}

/// What the troops renderer needs of a soldier or a corpse.
pub struct DrawSoldier {
    pub distant: bool,
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub vel: Vec3,
    pub action: Action,
    pub class: Class,
    pub team: Team,
    pub look: u32,
    pub wield: Wield,
    pub grounded: bool,
    pub dead_for: Option<(f32, Vec3)>,
    pub mount: Option<Mount>,
    pub lance_tip: Option<Vec3>,
    /// Whether the shield (if the class bears one) is still whole.
    pub shield: bool,
}

/// The warhorse of greyhaven-mounts: its rig, tack and gaits, and the saddle a rider sits in.
pub struct Horse {
    rig: Rig,
    parts: Vec<Part>,
    clips: HashMap<String, Clip>,
    seat: Socket,
    scratch: Vec<Trs>,
    globals: Vec<Mat4>,
}

impl Horse {
    fn load(world: &mut World, textures: &mut Textures) -> Option<Self> {
        let dir = assets_dir().parent()?.join("kits").join("greyhaven-mounts");
        let path = dir
            .join("scenes")
            .join("greyhaven.mount.horse")
            .join("default.gltf");
        let mut load = || -> Result<Self, String> {
            let doc = humanoid::Doc::open(&path)?;
            let rig = Rig::from_doc(&doc)?;
            drop(doc);
            let parts = humanoid::load_outfit(world, &rig, &path, textures)?;
            let mut clips = HashMap::new();
            humanoid::load_clips(&rig, &path, &mut clips)?;
            let descriptor: serde_json::Value = serde_json::from_slice(
                &std::fs::read(dir.join("descriptor.json")).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            let socket = descriptor["assets"][0]["sockets"]
                .as_array()
                .and_then(|s| s.iter().find(|s| s["id"] == "saddle.seat"))
                .ok_or("no saddle.seat socket")?;
            let num = |v: &serde_json::Value| v.as_f64().unwrap_or(0.0) as f32;
            let joint = socket["joint"]
                .as_str()
                .and_then(|j| rig.joint(j))
                .ok_or("saddle joint")?;
            let t = &socket["translation"];
            let r = &socket["rotation"];
            let offset = Mat4::from_rotation_translation(
                Quat::from_xyzw(num(&r[0]), num(&r[1]), num(&r[2]), num(&r[3])).normalize(),
                Vec3::new(num(&t[0]), num(&t[1]), num(&t[2])),
            );
            Ok(Self {
                rig,
                parts,
                clips,
                seat: Socket { joint, offset },
                scratch: Vec::new(),
                globals: Vec::new(),
            })
        };
        match load() {
            Ok(h) => Some(h),
            Err(e) => {
                eprintln!(
                    "crusader: warhorse unavailable ({e}); run scripts/fetch-humanoid.sh. Riders are drawn afoot."
                );
                None
            }
        }
    }
}

impl Troops {
    /// Poses and draws a horse; returns the saddle's world frame for its rider. `dead` lays it
    /// on its side over that many seconds' fall.
    #[allow(clippy::too_many_arguments)]
    fn draw_horse(
        &mut self,
        world: &mut World,
        out: &mut Vec<Instance>,
        anim: &mut Anim,
        s: &DrawSoldier,
        m: Mount,
        clip: &str,
        dt: f32,
        shadows: bool,
        dead: Option<f32>,
    ) -> Option<Mat4> {
        let horse = self.horse.as_mut()?;
        let n = horse.rig.names.len();
        let pose = &mut horse.scratch;
        pose.clone_from(&horse.rig.rest);
        if let Some(c) = horse.clips.get(clip) {
            c.sample(anim.phase * c.duration, pose, |_| true);
        }
        if anim.horse_pose.len() != n || dead.is_some() {
            anim.horse_pose.clone_from(pose);
        }
        let k = 1.0 - (-dt / 0.08).exp();
        for j in 0..n {
            anim.horse_pose[j] = anim.horse_pose[j].lerp(&pose[j], k);
        }
        let globals = &mut horse.globals;
        horse.rig.globals(&anim.horse_pose, globals);
        let turn = Quat::from_rotation_y(m.heading + std::f32::consts::PI);
        let mut body = Mat4::from_rotation_translation(turn, s.pos);
        if let Some(t) = dead {
            // Down on its side: rolled about its length at the barrel's height.
            let k = (t / 0.7).clamp(0.0, 1.0);
            let k = k * k * (3.0 - 2.0 * k);
            body = body
                * Mat4::from_translation(Vec3::new(0.0, 1.0 - 0.62 * k, 0.0))
                * Mat4::from_rotation_z(-1.45 * k)
                * Mat4::from_translation(Vec3::new(0.0, -1.0, 0.0));
        }
        // The horse's bone frames carry its armature's scale: the seat keeps only place and turn.
        let (_, seat_rot, seat_pos) =
            (body * globals[horse.seat.joint] * horse.seat.offset).to_scale_rotation_translation();
        let seat = Mat4::from_rotation_translation(seat_rot.normalize(), seat_pos);
        // A camel uses the rider animation's seat, but has its own mesh and gait.
        if s.class == Class::CamelArcher {
            return Some(seat);
        }
        self.palette.clear();
        for j in 0..n {
            self.palette.push(globals[j] * horse.rig.inv_bind[j]);
        }
        let skin = if self.used < self.skins.len() {
            let id = self.skins[self.used];
            world.set_skin(id, &self.palette);
            id
        } else {
            let id = world.add_skin(&self.palette);
            self.skins.push(id);
            id
        };
        self.used += 1;
        let tint = team_color(s.team) * 1.3 + Vec3::splat(0.1);
        for p in &horse.parts {
            out.push(Instance {
                mesh: if s.distant { p.far_mesh } else { p.mesh },
                material: p.material,
                world_from_local: body,
                skin: Some(skin),
                shadow: if shadows {
                    ShadowCasting::ALL
                } else {
                    ShadowCasting::NONE
                },
                appearance: Appearance {
                    tint: if p.tintable { tint } else { Vec3::ONE },
                    fade: 1.0,
                },
                previous_world_from_local: None,
            });
        }
        Some(seat)
    }

    /// A fallen horse.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_dead_horse(
        &mut self,
        world: &mut World,
        out: &mut Vec<Instance>,
        key: u64,
        pos: Vec3,
        heading: f32,
        team: Team,
        since: f32,
        distant: bool,
    ) {
        let mut anim = self.states.remove(&key).unwrap_or(Anim {
            phase: 0.0,
            pose: Vec::new(),
            horse_pose: Vec::new(),
            seen: true,
        });
        anim.seen = true;
        let s = DrawSoldier {
            distant,
            pos,
            yaw: heading,
            pitch: 0.0,
            vel: Vec3::ZERO,
            action: Action::Idle,
            class: Class::Templar,
            team,
            look: 0,
            wield: Wield::Melee,
            grounded: true,
            dead_for: Some((since, Vec3::X)),
            shield: false,
            mount: None,
            lance_tip: None,
        };
        let m = Mount {
            health: 0.0,
            heading,
            speed: 0.0,
            trample_t: 0.0,
            gait: 0.0,
        };
        self.draw_horse(
            world,
            out,
            &mut anim,
            &s,
            m,
            "Ride_Idle_Loop",
            0.0,
            true,
            Some(since),
        );
        self.states.insert(key, anim);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn armour_uses_the_matching_limb_and_retains_the_existing_helmet() {
        for (piece, socket, detail) in [
            ("knight.spaulder_l", "clavicle_l.armor", false),
            ("knight.cuff_r", "lowerarm_r.armor", true),
            ("soldier.greave_r", "calf_r.armor", false),
            ("soldier.belt", "pelvis.armor", false),
        ] {
            assert_eq!(armour_socket(piece), Some((socket.to_owned(), detail)));
        }
        assert_eq!(armour_socket("knight.bascinet"), None);
        assert_eq!(armour_socket("soldier.kettle-hat"), None);
    }

    #[test]
    fn lance_grip_and_point_follow_separate_frames() {
        let hand = Mat4::from_translation(Vec3::new(1.0, 1.9, -1.));
        assert_eq!(lance_frame(hand, None), hand);
        for tip in [Vec3::new(0.9, 1.7, -4.), Vec3::new(4., 1.5, -1.)] {
            let frame = lance_frame(hand, Some(tip));
            assert_eq!(frame.transform_point3(Vec3::ZERO), hand.w_axis.truncate());
            assert!(frame.transform_point3(Vec3::Y * 3.).distance(tip) < 1e-5);
        }
    }

    #[test]
    fn grips_follow_weapon_and_shield_state() {
        assert_eq!(
            grip_layers(MeleeWeapon::Spear, true, None),
            [Some("Grip_Staff_R"), Some("Grip_Shield_L")]
        );
        assert_eq!(
            grip_layers(MeleeWeapon::ArmingSword, false, None),
            [Some("Grip_Weapon_R"), None]
        );
        assert_eq!(
            grip_layers(MeleeWeapon::Dagger, false, Some(RangedWeapon::CompositeBow)),
            [None, Some("Grip_Bow_L")]
        );
        assert_ne!(
            shield_guard(AttackDir::Thrust),
            shield_guard(AttackDir::Overhead)
        );
    }
}
