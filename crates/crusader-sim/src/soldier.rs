//! Soldiers: the two armies' classes, their arms and armour, the melee action state machine
//! every soldier (player or not) runs, and the geometry of a blow.
//!
//! A blow follows an arc fixed by its direction (from the left, from the right, overhead or
//! a thrust) in the striker's own frame: [`blade`] gives the weapon's hilt and point at any
//! moment of the wind-up and swing. The simulation sweeps that segment against the other
//! soldiers' hit volumes, and the client poses the striking arm along the same arc, so what
//! is seen is what hits.

use glam::{Quat, Vec2, Vec3};

use crate::Team;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AttackDir {
    Left,
    Right,
    Overhead,
    Thrust,
}

impl AttackDir {
    pub const ALL: [AttackDir; 4] = [
        AttackDir::Left,
        AttackDir::Right,
        AttackDir::Overhead,
        AttackDir::Thrust,
    ];
    /// The side a defender facing the striker sees this blow come from (and blocks toward):
    /// a blow from the striker's right arrives on his left.
    pub fn mirrored(self) -> AttackDir {
        match self {
            AttackDir::Left => AttackDir::Right,
            AttackDir::Right => AttackDir::Left,
            d => d,
        }
    }

    pub fn index(self) -> usize {
        match self {
            AttackDir::Left => 0,
            AttackDir::Right => 1,
            AttackDir::Overhead => 2,
            AttackDir::Thrust => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamageType {
    Cut,
    Pierce,
    Blunt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MeleeWeapon {
    ArmingSword,
    Falchion,
    Sabre,
    Spear,
    Mace,
    GreatSword,
    BeardedAxe,
    Dagger,
    Lance,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RangedWeapon {
    Crossbow,
    CompositeBow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShieldKind {
    Kite,
    Round,
}

#[derive(Clone, Copy, Debug)]
pub struct MeleeStats {
    pub name: &'static str,
    /// From the shoulder pivot to the point, metres.
    pub reach: f32,
    /// Shortest wind-up before a blow can be released, seconds.
    pub windup: f32,
    /// Duration of the blow itself.
    pub swing: f32,
    pub recover: f32,
    /// Damage per direction (left, right, overhead, thrust); 0 where the weapon cannot strike so.
    pub damage: [f32; 4],
    pub kind: [DamageType; 4],
    pub two_handed: bool,
}

pub fn melee_stats(w: MeleeWeapon) -> MeleeStats {
    use DamageType::*;
    match w {
        MeleeWeapon::ArmingSword => MeleeStats {
            name: "Arming sword",
            reach: 1.4,
            windup: 0.30,
            swing: 0.34,
            recover: 0.28,
            damage: [34.0, 34.0, 38.0, 28.0],
            kind: [Cut, Cut, Cut, Pierce],
            two_handed: false,
        },
        MeleeWeapon::Falchion => MeleeStats {
            name: "Falchion",
            reach: 1.27,
            windup: 0.28,
            swing: 0.30,
            recover: 0.26,
            damage: [36.0, 36.0, 40.0, 0.0],
            kind: [Cut, Cut, Cut, Pierce],
            two_handed: false,
        },
        MeleeWeapon::Sabre => MeleeStats {
            name: "Sabre",
            reach: 1.38,
            windup: 0.26,
            swing: 0.30,
            recover: 0.24,
            damage: [33.0, 33.0, 35.0, 22.0],
            kind: [Cut, Cut, Cut, Pierce],
            two_handed: false,
        },
        MeleeWeapon::Spear => MeleeStats {
            name: "Spear",
            reach: 2.2,
            windup: 0.30,
            swing: 0.32,
            recover: 0.32,
            damage: [0.0, 0.0, 30.0, 36.0],
            kind: [Blunt, Blunt, Pierce, Pierce],
            two_handed: false,
        },
        MeleeWeapon::Mace => MeleeStats {
            name: "Flanged mace",
            reach: 0.95,
            windup: 0.32,
            swing: 0.34,
            recover: 0.30,
            damage: [30.0, 30.0, 34.0, 0.0],
            kind: [Blunt, Blunt, Blunt, Blunt],
            two_handed: false,
        },
        MeleeWeapon::GreatSword => MeleeStats {
            name: "Great sword",
            reach: 1.66,
            windup: 0.42,
            swing: 0.42,
            recover: 0.38,
            damage: [50.0, 50.0, 56.0, 36.0],
            kind: [Cut, Cut, Cut, Pierce],
            two_handed: true,
        },
        MeleeWeapon::BeardedAxe => MeleeStats {
            name: "Bearded axe",
            reach: 1.46,
            windup: 0.40,
            swing: 0.40,
            recover: 0.36,
            damage: [48.0, 48.0, 58.0, 0.0],
            kind: [Cut, Cut, Cut, Blunt],
            two_handed: true,
        },
        MeleeWeapon::Dagger => MeleeStats {
            name: "Dagger",
            reach: 0.95,
            windup: 0.2,
            swing: 0.24,
            recover: 0.18,
            damage: [20.0, 20.0, 24.0, 26.0],
            kind: [Cut, Cut, Pierce, Pierce],
            two_handed: false,
        },
        MeleeWeapon::Lance => MeleeStats {
            name: "Lance",
            reach: 2.9,
            windup: 0.35,
            swing: 0.34,
            recover: 0.4,
            damage: [0.0, 0.0, 30.0, 34.0],
            kind: [Blunt, Blunt, Pierce, Pierce],
            two_handed: false,
        },
    }
}

/// A soldier's horse.
#[derive(Clone, Copy, Debug)]
pub struct Mount {
    pub health: f32,
    /// Where the horse faces (the rider may look elsewhere), radians like `Soldier::yaw`.
    pub heading: f32,
    /// Forward speed along the heading, m/s.
    pub speed: f32,
    /// Seconds since the horse last ran a man down (it stumbles a moment after).
    pub trample_t: f32,
    /// The gait phase in cycles.
    pub gait: f32,
}

pub const HORSE_HEALTH: f32 = 160.0;
pub const SHIELD_HP_KITE: f32 = 260.0;
pub const SHIELD_HP_ROUND: f32 = 220.0;
/// How far a rider's seat rises above standing: blows and hit volumes ride this much higher.
pub const SEAT_RISE: f32 = 0.72;
/// A galloping horse's top speed.
pub const GALLOP: f32 = 9.0;
pub const CANTER: f32 = 5.5;

#[derive(Clone, Copy, Debug)]
pub struct RangedStats {
    pub name: &'static str,
    /// Time to full draw (bow) or to raise and aim (crossbow).
    pub draw: f32,
    /// Time to nock the next arrow / span the crossbow.
    pub reload: f32,
    /// Launch speed at full draw, m/s.
    pub speed: f32,
    pub damage: f32,
    /// Standard deviation of the aim at full draw, radians.
    pub spread: f32,
    pub fatigue_rate: f32,
    pub ammo: u32,
}

pub const GUARD_START: f32 = 0.05;
/// A matching melee guard deflects a blow during its opening quarter second.
pub const PARRY_WINDOW: f32 = 0.25;

impl RangedStats {
    /// Angular deviation shared by the shot and the aiming reticle.
    pub fn aim_spread(self, held: f32, velocity: Vec3) -> f32 {
        let draw = (held / self.draw).clamp(0.0, 1.0);
        let speed = Vec2::new(velocity.x, velocity.z).length();
        let fatigue = (held - self.draw - 2.5).max(0.0) * self.fatigue_rate;
        self.spread * (1.0 + 2.5 * (1.0 - draw)) + speed * 0.003 + fatigue
    }
}

pub fn ranged_stats(w: RangedWeapon) -> RangedStats {
    match w {
        RangedWeapon::Crossbow => RangedStats {
            name: "Crossbow",
            draw: 0.35,
            reload: 2.9,
            speed: 78.0,
            damage: 62.0,
            spread: 0.006,
            fatigue_rate: 0.0,
            ammo: 24,
        },
        RangedWeapon::CompositeBow => RangedStats {
            name: "Composite bow",
            draw: 0.75,
            reload: 0.55,
            speed: 60.0,
            damage: 52.0,
            spread: 0.012,
            fatigue_rate: 0.004,
            ammo: 36,
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Class {
    /// Crusaders.
    Knight,
    Sergeant,
    Crossbowman,
    Hospitaller,
    /// Saracens.
    Mamluk,
    Spearman,
    Archer,
    Ghulam,
    /// Mounted: a Templar knight with lance and kite shield.
    Templar,
    /// Mounted: a Turkoman horse archer with composite bow and sabre.
    HorseArcher,
    CamelArcher,
}

impl Class {
    pub fn mounted(self) -> bool {
        matches!(
            self,
            Class::Templar | Class::HorseArcher | Class::CamelArcher
        )
    }
    pub fn mount_health(self) -> f32 {
        if self == Self::CamelArcher {
            210.0
        } else {
            HORSE_HEALTH
        }
    }
}

/// Fractions of damage armour stops at the head, body and legs, before the damage type.
#[derive(Clone, Copy, Debug)]
pub struct Armour {
    pub head: f32,
    pub body: f32,
    pub legs: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct ClassInfo {
    pub class: Class,
    pub team: Team,
    pub name: &'static str,
    pub role: &'static str,
    pub melee: MeleeWeapon,
    pub ranged: Option<RangedWeapon>,
    pub shield: Option<ShieldKind>,
    pub armour: Armour,
    pub speed: f32,
    pub health: f32,
}

pub fn class_info(c: Class) -> ClassInfo {
    use Class::*;
    let (team, name, role, melee, ranged, shield, armour, speed, health) = match c {
        Knight => (
            Team::Crusaders,
            "Knight",
            "Sword and kite shield, heavy mail and great helm",
            MeleeWeapon::ArmingSword,
            None,
            Some(ShieldKind::Kite),
            Armour {
                head: 0.6,
                body: 0.5,
                legs: 0.4,
            },
            3.0,
            110.0,
        ),
        Sergeant => (
            Team::Crusaders,
            "Sergeant",
            "Spear and shield, long reach, mail hauberk",
            MeleeWeapon::Spear,
            None,
            Some(ShieldKind::Kite),
            Armour {
                head: 0.45,
                body: 0.38,
                legs: 0.25,
            },
            3.2,
            100.0,
        ),
        Crossbowman => (
            Team::Crusaders,
            "Crossbowman",
            "Crossbow and falchion, padded gambeson",
            MeleeWeapon::Falchion,
            Some(RangedWeapon::Crossbow),
            None,
            Armour {
                head: 0.35,
                body: 0.25,
                legs: 0.15,
            },
            3.3,
            90.0,
        ),
        Hospitaller => (
            Team::Crusaders,
            "Hospitaller",
            "Great sword, no shield, heavy mail",
            MeleeWeapon::GreatSword,
            None,
            None,
            Armour {
                head: 0.55,
                body: 0.5,
                legs: 0.4,
            },
            3.05,
            110.0,
        ),
        Mamluk => (
            Team::Saracens,
            "Mamluk",
            "Sabre and round shield, lamellar and spangenhelm",
            MeleeWeapon::Sabre,
            None,
            Some(ShieldKind::Round),
            Armour {
                head: 0.52,
                body: 0.47,
                legs: 0.33,
            },
            3.25,
            110.0,
        ),
        Spearman => (
            Team::Saracens,
            "Spearman",
            "Spear and round shield, quilted coat",
            MeleeWeapon::Spear,
            None,
            Some(ShieldKind::Round),
            Armour {
                head: 0.38,
                body: 0.34,
                legs: 0.22,
            },
            3.35,
            100.0,
        ),
        Archer => (
            Team::Saracens,
            "Archer",
            "Composite bow and dagger, light and quick",
            MeleeWeapon::Dagger,
            Some(RangedWeapon::CompositeBow),
            None,
            Armour {
                head: 0.28,
                body: 0.24,
                legs: 0.12,
            },
            3.5,
            92.0,
        ),
        Ghulam => (
            Team::Saracens,
            "Ghulam",
            "Bearded axe, mail and lamellar, no shield",
            MeleeWeapon::BeardedAxe,
            None,
            None,
            Armour {
                head: 0.5,
                body: 0.48,
                legs: 0.35,
            },
            3.1,
            110.0,
        ),
        Templar => (
            Team::Crusaders,
            "Templar",
            "Warhorse, lance and kite shield: couch the lance at the gallop",
            MeleeWeapon::Lance,
            None,
            Some(ShieldKind::Kite),
            Armour {
                head: 0.6,
                body: 0.5,
                legs: 0.45,
            },
            3.0,
            115.0,
        ),
        HorseArcher | CamelArcher => (
            Team::Saracens,
            if c == CamelArcher {
                "Camel archer"
            } else {
                "Horse archer"
            },
            if c == CamelArcher {
                "Hardy dromedary, slower pace, composite bow and sabre"
            } else {
                "Turkoman horse and composite bow, sabre at need"
            },
            MeleeWeapon::Sabre,
            Some(RangedWeapon::CompositeBow),
            None,
            Armour {
                head: 0.35,
                body: 0.3,
                legs: 0.2,
            },
            3.4,
            95.0,
        ),
    };
    ClassInfo {
        class: c,
        team,
        name,
        role,
        melee,
        ranged,
        shield,
        armour,
        speed,
        health,
    }
}

pub fn classes(team: Team) -> &'static [Class] {
    match team {
        Team::Crusaders => &[
            Class::Knight,
            Class::Sergeant,
            Class::Crossbowman,
            Class::Hospitaller,
            Class::Templar,
        ],
        Team::Saracens => &[
            Class::Mamluk,
            Class::Spearman,
            Class::Archer,
            Class::Ghulam,
            Class::HorseArcher,
            Class::CamelArcher,
        ],
    }
}

/// What a soldier does with its hands, ticked by [`crate::Battle`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Idle,
    /// Winding up a blow; held until released.
    Ready {
        dir: AttackDir,
        t: f32,
    },
    /// The blow; `hit` once it struck something.
    Swing {
        dir: AttackDir,
        t: f32,
        hit: bool,
    },
    /// After a blow; `bounced` when it was blocked or struck a wall.
    Recover {
        t: f32,
        dur: f32,
        dir: AttackDir,
        bounced: bool,
    },
    Block {
        dir: AttackDir,
        t: f32,
    },
    Stagger {
        t: f32,
        dur: f32,
    },
    Kick {
        t: f32,
        done: bool,
    },
    /// Drawing a bow or levelling a crossbow.
    Aim {
        t: f32,
    },
    Reload {
        t: f32,
        dur: f32,
    },
    /// Changing between the melee weapon and the missile weapon.
    Switch {
        t: f32,
    },
}

impl Action {
    /// How fast the soldier can move while doing this.
    pub fn move_factor(&self) -> f32 {
        match self {
            Action::Idle | Action::Switch { .. } => 1.0,
            Action::Ready { .. } => 0.75,
            Action::Swing { .. } => 0.6,
            Action::Recover { .. } => 0.7,
            Action::Block { .. } => 0.7,
            Action::Stagger { .. } => 0.3,
            Action::Kick { .. } => 0.3,
            Action::Aim { .. } => 0.45,
            Action::Reload { .. } => 0.55,
        }
    }

    pub fn attacking(&self) -> Option<AttackDir> {
        match *self {
            Action::Ready { dir, .. } | Action::Swing { dir, .. } => Some(dir),
            _ => None,
        }
    }
}

/// A soldier's intent for one tick, from the player's input or a brain.
#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    /// Local: x strafes right, y forward; length up to 1.
    pub movement: Vec2,
    pub sprint: bool,
    pub jump: bool,
    pub yaw: f32,
    pub pitch: f32,
    /// Held: wind up (melee) or draw (missile).
    pub attack: bool,
    /// The direction a new blow is wound up in.
    pub attack_dir: Option<AttackDir>,
    pub block: bool,
    pub block_dir: Option<AttackDir>,
    pub kick: bool,
    pub switch_weapon: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wield {
    Melee,
    Ranged,
}

#[derive(Clone, Debug)]
pub struct Soldier {
    pub id: u32,
    pub team: Team,
    pub class: Class,
    pub name: String,
    pub alive: bool,
    /// When a dead soldier may come back (battle time).
    pub respawn_at: f32,
    /// Feet position.
    pub pos: Vec3,
    pub prev_pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub prev_yaw: f32,
    pub pitch: f32,
    pub grounded: bool,
    pub health: f32,
    pub action: Action,
    pub wield: Wield,
    pub ammo: u32,
    pub loaded: bool,
    /// Gait phase in cycles, advanced by distance walked.
    pub gait: f32,
    /// The latest controls applied.
    pub controls: Controls,
    pub is_player: bool,
    /// Battle statistics.
    pub kills: u32,
    pub deaths: u32,
    pub captures: u16,
    /// Variation for looks (beard, colours).
    pub look: u32,
    /// Seconds since this soldier last took damage (for the client's flinch).
    pub hurt_t: f32,
    /// What is left of the shield; it splinters at zero.
    pub shield_hp: f32,
    /// The horse a mounted soldier rides.
    pub mount: Option<Mount>,
    /// A training dummy: no brain, it stands and holds whatever action it is given.
    pub dummy: bool,
    /// Seconds since spawning.
    pub age: f32,
}

pub struct Command {
    pub title: &'static str,
    pub capacity: usize,
    pub range: f32,
}

impl Soldier {
    /// Rank lasts for this battle, including redeployments.
    pub fn command(&self) -> Command {
        match self.kills + 3 * u32::from(self.captures) {
            0..=2 => Command {
                title: "Corporal",
                capacity: 6,
                range: 45.,
            },
            3..=8 => Command {
                title: "Sergeant",
                capacity: 12,
                range: 55.,
            },
            _ => Command {
                title: "Captain",
                capacity: 20,
                range: 65.,
            },
        }
    }

    pub fn info(&self) -> ClassInfo {
        class_info(self.class)
    }

    pub fn melee(&self) -> MeleeStats {
        melee_stats(self.info().melee)
    }

    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_y(self.yaw)
    }

    /// Plant a spear by standing still under guard long enough to settle it.
    pub fn braced(&self) -> bool {
        self.mount.is_none()
            && self.grounded
            && self.vel.length_squared() < 0.25
            && matches!(self.action, Action::Block{t,..} if t>=0.45)
            && self.info().melee == MeleeWeapon::Spear
    }

    pub fn forward(&self) -> Vec3 {
        Vec3::new(-self.yaw.sin(), 0.0, -self.yaw.cos())
    }

    pub fn right(&self) -> Vec3 {
        Vec3::new(self.yaw.cos(), 0.0, -self.yaw.sin())
    }

    pub fn eye(&self) -> Vec3 {
        self.pos + Vec3::Y * (EYE_HEIGHT + self.rise())
    }

    /// Where the soldier looks, including pitch.
    pub fn look_dir(&self) -> Vec3 {
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(-self.yaw.sin() * cp, sp, -self.yaw.cos() * cp)
    }

    pub fn has_shield(&self) -> bool {
        self.info().shield.is_some()
            && self.shield_hp > 0.0
            && self.wield == Wield::Melee
            && !self.melee().two_handed
    }

    /// The blade's hilt and point in world space now, if a blow is being wound or struck.
    pub fn blade_world(&self) -> Option<(Vec3, Vec3)> {
        let stats = self.melee();
        let (dir, phase) = match self.action {
            Action::Ready { dir, t } => (dir, BladePhase::Ready((t / stats.windup).min(1.0))),
            Action::Swing { dir, t, .. } => (dir, BladePhase::Swing((t / stats.swing).min(1.0))),
            _ => return None,
        };
        let (h, p) = blade(dir, phase, stats.reach);
        let r = self.rotation();
        let lift = Vec3::Y * self.rise();
        Some((self.pos + lift + r * h, self.pos + lift + r * p))
    }
}

pub const EYE_HEIGHT: f32 = 1.66;

/// Where a blow is: winding up (0..1 of the wind-up) or striking (0..1 of the blow).
#[derive(Clone, Copy, Debug)]
pub enum BladePhase {
    Ready(f32),
    Swing(f32),
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The shoulder the blow turns about, in the soldier's frame (x right, y up, -z forward).
pub const SHOULDER: Vec3 = Vec3::new(0.2, 1.42, 0.0);

/// The weapon's hilt and point in the soldier's local frame (feet at the origin, x right,
/// y up, -z forward) during a blow from `dir` at `phase`.
pub fn blade(dir: AttackDir, phase: BladePhase, reach: f32) -> (Vec3, Vec3) {
    // Arcs as (start angle, end angle) about the pivot; the wind-up moves from a rest pose to
    // the start of the arc.
    let (u, ready) = match phase {
        BladePhase::Ready(t) => (0.0, ease(t)),
        BladePhase::Swing(t) => (ease(t), 1.0),
    };
    let rest_dir = Vec3::new(0.15, 0.35, -1.0).normalize();
    let hilt_len = 0.32;
    match dir {
        AttackDir::Right | AttackDir::Left => {
            let side = if dir == AttackDir::Right { 1.0 } else { -1.0 };
            // From the side and behind, across the front to the other side.
            let a0 = 115f32.to_radians();
            let a1 = -75f32.to_radians();
            let a = a0 + (a1 - a0) * u;
            let pivot = Vec3::new(0.18 * side, 1.38, 0.05);
            let height = 0.12 - 0.22 * u;
            let swing_dir = Vec3::new(a.sin() * side, height, -a.cos()).normalize();
            let d = rest_dir.lerp(swing_dir, ready).normalize();
            let pivot = SHOULDER.lerp(pivot, ready);
            (pivot + d * hilt_len, pivot + d * reach)
        }
        AttackDir::Overhead => {
            // Raised above and behind the head, brought down in front.
            let a0 = 125f32.to_radians();
            let a1 = -25f32.to_radians();
            let a = a0 + (a1 - a0) * u;
            let pivot = Vec3::new(0.12, 1.5, 0.0);
            let swing_dir = Vec3::new(-0.08, a.sin(), -a.cos()).normalize();
            let d = rest_dir.lerp(swing_dir, ready).normalize();
            let pivot = SHOULDER.lerp(pivot, ready);
            (pivot + d * hilt_len, pivot + d * reach)
        }
        AttackDir::Thrust => {
            // Drawn back at the hip, driven forward.
            let d = Vec3::new(-0.06, -0.08, -1.0).normalize();
            let back = Vec3::new(0.22, 1.25, 0.45);
            let fore = Vec3::new(0.08, 1.32, -0.25);
            let pivot = back.lerp(fore, u);
            let pivot = SHOULDER.lerp(pivot, ready);
            let d = rest_dir.lerp(d, ready).normalize();
            let length = reach * (0.55 + 0.45 * u);
            (pivot + d * hilt_len, pivot + d * length)
        }
    }
}

/// The part of the body a blow or a missile struck.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyPart {
    Head,
    Body,
    Legs,
    /// A rider's horse.
    Horse,
}

/// A soldier's hit volumes in world space: (part, segment start, end, radius).
pub fn hit_volumes(s: &Soldier) -> [(BodyPart, Vec3, Vec3, f32); 3] {
    let p = s.pos + Vec3::Y * s.rise();
    let f = s.forward() * 0.05;
    [
        (
            BodyPart::Head,
            p + Vec3::Y * 1.6 + f,
            p + Vec3::Y * 1.68 + f,
            0.13,
        ),
        (BodyPart::Body, p + Vec3::Y * 0.98, p + Vec3::Y * 1.4, 0.24),
        (BodyPart::Legs, p + Vec3::Y * 0.12, p + Vec3::Y * 0.92, 0.18),
    ]
}

/// Closest distance between segments `p1q1` and `p2q2`, and the parameter on the first.
pub fn segment_distance(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> (f32, f32) {
    let d1 = q1 - p1;
    let d2 = q2 - p2;
    let r = p1 - p2;
    let a = d1.dot(d1);
    let e = d2.dot(d2);
    let f = d2.dot(r);
    let (s, t);
    if a <= 1e-9 && e <= 1e-9 {
        return ((p1 - p2).length(), 0.0);
    }
    if a <= 1e-9 {
        s = 0.0;
        t = (f / e).clamp(0.0, 1.0);
    } else {
        let c = d1.dot(r);
        if e <= 1e-9 {
            t = 0.0;
            s = (-c / a).clamp(0.0, 1.0);
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut ss = if denom > 1e-9 {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut tt = (b * ss + f) / e;
            if tt < 0.0 {
                tt = 0.0;
                ss = (-c / a).clamp(0.0, 1.0);
            } else if tt > 1.0 {
                tt = 1.0;
                ss = ((b - c) / a).clamp(0.0, 1.0);
            }
            s = ss;
            t = tt;
        }
    }
    let c1 = p1 + d1 * s;
    let c2 = p2 + d2 * t;
    ((c1 - c2).length(), s)
}

/// How much of a blow armour lets through.
pub fn armour_factor(armour: f32, kind: DamageType) -> f32 {
    let effective = match kind {
        DamageType::Cut => armour,
        DamageType::Pierce => armour * 0.7,
        DamageType::Blunt => armour * 0.35,
    };
    1.0 - effective
}

pub const CRUSADER_NAMES: &[&str] = &[
    "Guillaume",
    "Raymond",
    "Baldwin",
    "Hugh",
    "Godfrey",
    "Reynald",
    "Tancred",
    "Gerard",
    "Odo",
    "Amalric",
    "Walter",
    "Roger",
    "Geoffrey",
    "Robert",
    "Eustace",
    "Joscelin",
    "Humphrey",
    "Balian",
    "Aimery",
    "Thierry",
    "Arnulf",
    "Bertrand",
    "Conrad",
    "Gilbert",
    "Henry",
    "Jacques",
    "Lambert",
    "Manasses",
    "Payen",
    "Renaud",
];
pub const CRUSADER_PLACES: &[&str] = &[
    "of Tyre",
    "of Jaffa",
    "of Ramla",
    "of Toulouse",
    "of Lusignan",
    "of Blois",
    "of Chartres",
    "of Nablus",
    "of Sidon",
    "of Caesarea",
    "of Flanders",
    "of Champagne",
    "of Burgundy",
    "of Acre",
    "of Beirut",
    "the Breton",
];
pub const SARACEN_NAMES: &[&str] = &[
    "Yusuf",
    "Ahmad",
    "Ali",
    "Umar",
    "Khalil",
    "Mahmud",
    "Hasan",
    "Husam",
    "Qaraqush",
    "Ibrahim",
    "Sulayman",
    "Isa",
    "Nasir",
    "Rashid",
    "Tughtakin",
    "Bahram",
    "Karim",
    "Mansur",
    "Zayd",
    "Faris",
    "Jamal",
    "Talib",
];
pub const SARACEN_PLACES: &[&str] = &[
    "al-Halabi",
    "al-Dimashqi",
    "al-Misri",
    "ibn Rashid",
    "al-Kurdi",
    "ibn Yahya",
    "al-Mawsili",
    "ibn Faris",
    "al-Asadi",
    "ibn Mansur",
    "al-Hims",
    "ibn Talal",
];

impl Soldier {
    /// How high the soldier sits above its feet's standing height: a rider's seat.
    pub fn rise(&self) -> f32 {
        if self.mount.is_some() { SEAT_RISE } else { 0.0 }
    }

    /// Where the horse faces: the mount's heading, or the soldier's own yaw afoot.
    pub fn heading(&self) -> f32 {
        self.mount.map(|m| m.heading).unwrap_or(self.yaw)
    }

    /// Whether a rider holds the lance couched: wound up at speed with a lance.
    pub fn couched(&self) -> bool {
        self.mount.is_some_and(|m| m.speed > 4.0)
            && self.info().melee == MeleeWeapon::Lance
            && self.wield == Wield::Melee
            && matches!(self.action, Action::Ready { .. })
    }

    /// The couched lance's butt and point in world space.
    pub fn lance_world(&self) -> Option<(Vec3, Vec3)> {
        if !self.couched() {
            return None;
        }
        let h = self.heading();
        let fwd = Vec3::new(-h.sin(), 0.0, -h.cos());
        let right = Vec3::new(h.cos(), 0.0, -h.sin());
        let grip = self.pos + Vec3::Y * (1.25 + SEAT_RISE) + right * 0.22;
        let dir = (fwd - Vec3::Y * 0.12 - right * 0.06).normalize();
        Some((grip - dir * 0.6, grip + dir * 3.0))
    }
}

/// A rider's horse as hit volumes (segment start, end, radius): its barrel along the heading,
/// its neck and head forward and up.
pub fn horse_volumes(s: &Soldier) -> Option<[(Vec3, Vec3, f32); 2]> {
    let m = s.mount?;
    let fwd = Vec3::new(-m.heading.sin(), 0.0, -m.heading.cos());
    let p = s.pos;
    Some([
        (
            p + Vec3::Y * 1.15 - fwd * 0.75,
            p + Vec3::Y * 1.2 + fwd * 0.55,
            0.42,
        ),
        (
            p + Vec3::Y * 1.45 + fwd * 0.8,
            p + Vec3::Y * 1.85 + fwd * 1.15,
            0.2,
        ),
    ])
}

/// Every volume a blow or missile can strike: the soldier's, and its horse's.
pub fn all_volumes(s: &Soldier) -> Vec<(BodyPart, Vec3, Vec3, f32)> {
    let mut v: Vec<_> = hit_volumes(s).to_vec();
    if let Some(h) = horse_volumes(s) {
        v.extend(h.into_iter().map(|(a, b, r)| (BodyPart::Horse, a, b, r)));
    }
    v
}
