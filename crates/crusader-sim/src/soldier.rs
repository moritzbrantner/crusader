//! Soldiers: the two armies' classes, their arms and armour, the melee action state machine
//! every soldier (player or not) runs, and the geometry of a blow.
//!
//! A blow is a thrust or a slash from any side of the circle, each part of which has a stroke of
//! its own in [`crusader_melee::strokes`]: [`blow`] gives hand and weapon at any moment of the
//! wind-up and swing. The simulation sweeps the weapon against the other soldiers' hit volumes,
//! and the client poses the figure by the same blow, so what is seen is what hits.

use bevy_ecs::component::Component;
pub use crusader_melee::puppet::{LIES, RISES};
use crusader_melee::solid::Across;
use crusader_melee::strokes::{Blow, Haft, Way, possible};
use glam::{Vec2, Vec3};

use crate::Team;
use crate::army::{Fighter, Motion, Role, Saddle, Soldier};
use crate::maths::{Exact, Turn};

/// A side of the view, clockwise from above as whoever strikes or guards sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Side(u8);

impl Side {
    /// So many steps make the circle.
    pub const STEPS: u8 = 240;
    /// One of them in degrees.
    pub const STEP: f32 = 360.0 / Self::STEPS as f32;
    pub const ABOVE: Side = Side(0);
    pub const RIGHT: Side = Side(60);
    pub const BELOW: Side = Side(120);
    pub const LEFT: Side = Side(180);

    pub fn of_step(step: u8) -> Option<Side> {
        (step < Self::STEPS).then_some(Side(step))
    }

    pub fn step(self) -> u8 {
        self.0
    }

    pub fn from_degrees(d: f32) -> Side {
        let steps = f32::from(Self::STEPS);
        let k = (d / 360.0 * steps).round().rem_euclid(steps);
        Side(k as u8 % Self::STEPS)
    }

    pub fn degrees(self) -> f32 {
        f32::from(self.0) * 360.0 / f32::from(Self::STEPS)
    }

    /// The side this points to, x right and y up.
    pub fn toward(v: Vec2) -> Side {
        Self::from_degrees(v.x.angle(v.y).to_degrees())
    }

    pub fn vec(self) -> Vec2 {
        let (s, c) = self.degrees().to_radians().sine_cosine();
        Vec2::new(s, c)
    }

    /// The same side as a man face to face sees it.
    pub fn mirrored(self) -> Side {
        Side((Self::STEPS - self.0) % Self::STEPS)
    }

    /// Steps from here round to `o` the short way, clockwise more than nothing.
    pub fn round(self, o: Side) -> i16 {
        let n = i16::from(Self::STEPS);
        (i16::from(o.0) - i16::from(self.0) + n / 2).rem_euclid(n) - n / 2
    }

    /// Degrees between the two.
    pub fn apart(self, o: Side) -> f32 {
        f32::from(self.round(o).abs()) * 360.0 / f32::from(Self::STEPS)
    }

    /// Turned toward `o`, by so many steps at most.
    pub fn turned(self, o: Side, most: i16) -> Side {
        let n = i16::from(Self::STEPS);
        Side((i16::from(self.0) + self.round(o).clamp(-most, most)).rem_euclid(n) as u8)
    }
}

/// How a blow comes: a slash from any side, or a stab from the hip or from over the shoulder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AttackDir {
    Slash(Side),
    Stab { high: bool },
}

impl AttackDir {
    /// Where a man facing the striker holds his guard against it: a blow from the striker's
    /// right arrives on his left, a high stab is beaten up and a low one down.
    pub fn guard(self) -> Side {
        match self {
            AttackDir::Slash(s) => s.mirrored(),
            AttackDir::Stab { high: true } => Side::ABOVE,
            AttackDir::Stab { high: false } => Side::BELOW,
        }
    }

    /// Whether a guard toward this side, reaching so far round (degrees), stops it.
    pub fn stopped_by(self, guard: Side, covers: f32) -> bool {
        self.guard().apart(guard) <= covers
    }

    /// The stab of a weapon held toward this side.
    pub fn stab(side: Side) -> Self {
        AttackDir::Stab {
            high: side.apart(Side::ABOVE) <= 30.0,
        }
    }

    pub fn slash(self) -> Option<Side> {
        match self {
            AttackDir::Slash(s) => Some(s),
            AttackDir::Stab { .. } => None,
        }
    }
}

/// Where the mouse holds the weapon: moved a little before the button goes down it says from
/// which side to strike or guard, and while the button is held it leads the weapon round.
#[derive(Clone, Copy, Debug)]
pub struct Dial {
    at: Vec2,
    busy: bool,
    pub side: Side,
}

impl Default for Dial {
    fn default() -> Self {
        Self {
            at: Vec2::ZERO,
            busy: false,
            side: Side::from_degrees(45.0),
        }
    }
}

impl Dial {
    /// How much of the mouse's movement sideways still turns the view while it leads the weapon; up and
    /// down it does not tilt it.
    pub const VIEW: f32 = 0.35;

    /// Takes in the mouse's movement in pixels (y down); `busy` while it leads the weapon
    /// ([`Fighter::steers`]).
    pub fn lead(&mut self, mouse: Vec2, busy: bool, dt: f32) {
        let mouse = Vec2::new(mouse.x, -mouse.y) * 0.0085;
        if !busy {
            // Only the last moment's movement counts.
            self.at = self.at * (-dt / 0.12).exponential() + mouse;
        } else if !self.busy {
            self.side = if (self.at + mouse).length() > 0.05 {
                Side::toward(self.at + mouse)
            } else {
                Self::default().side
            };
            self.at = self.side.vec();
        } else {
            self.at = (self.at + mouse).clamp_length_max(1.0);
            if self.at.length() > 0.2 {
                self.side = Side::toward(self.at);
            }
        }
        self.busy = busy;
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
    /// From the fist to the point, metres; as modelled in art/figures/dress.py.
    pub length: f32,
    /// How far it sticks out behind the hand, as modelled.
    pub butt: f32,
    /// Its crossguard or head, as modelled.
    pub across: Across,
    /// Shortest wind-up before a blow can be released, seconds.
    pub windup: f32,
    /// Duration of the blow itself.
    pub swing: f32,
    pub recover: f32,
    /// Damage of a slash from the side and from above, and of a thrust; 0 where the weapon
    /// cannot strike so.
    pub cut: f32,
    pub above: f32,
    pub thrust: f32,
    /// What a slash does, and how the weapon goes through it.
    pub kind: DamageType,
    pub way: Way,
    pub two_handed: bool,
}

impl MeleeStats {
    /// From the middle of the body to the point at full stretch.
    pub fn reach(&self) -> f32 {
        self.length + 0.54
    }

    pub fn damage(&self, dir: AttackDir) -> (f32, DamageType) {
        match dir {
            AttackDir::Slash(side) => {
                let up = side.vec().y.max(0.0);
                (self.cut + (self.above - self.cut) * up * up, self.kind)
            }
            AttackDir::Stab { .. } => (self.thrust, DamageType::Pierce),
        }
    }

    pub fn haft(&self, riding: bool, shielded: bool) -> Haft {
        Haft {
            length: self.length,
            two_handed: self.two_handed,
            riding,
            shielded,
            way: self.way,
        }
    }

    /// The blow he makes when he wants this one.
    pub fn able(&self, want: AttackDir, riding: bool) -> AttackDir {
        match want {
            AttackDir::Stab { .. } if self.thrust <= 0.0 => AttackDir::Slash(Side::ABOVE),
            AttackDir::Stab { .. } => want,
            AttackDir::Slash(side) if self.cut <= 0.0 => AttackDir::stab(side),
            AttackDir::Slash(side) => {
                AttackDir::Slash(Side::from_degrees(possible(side.degrees(), riding)))
            }
        }
    }
}

pub fn melee_stats(w: MeleeWeapon) -> MeleeStats {
    use DamageType::*;
    match w {
        MeleeWeapon::ArmingSword => MeleeStats {
            name: "Arming sword",
            length: 0.86,
            butt: 0.13,
            across: Across::guard(0.066, 0.095),
            windup: 0.30,
            swing: 0.34,
            recover: 0.28,
            cut: 34.0,
            above: 38.0,
            thrust: 28.0,
            kind: Cut,
            way: Way::SWORD,
            two_handed: false,
        },
        MeleeWeapon::Falchion => MeleeStats {
            name: "Falchion",
            length: 0.72,
            butt: 0.12,
            across: Across::guard(0.062, 0.06),
            windup: 0.28,
            swing: 0.30,
            recover: 0.26,
            cut: 36.0,
            above: 40.0,
            thrust: 0.0,
            kind: Cut,
            way: Way::SWORD,
            two_handed: false,
        },
        MeleeWeapon::Sabre => MeleeStats {
            name: "Sabre",
            length: 0.84,
            butt: 0.11,
            across: Across::guard(0.064, 0.062),
            windup: 0.26,
            swing: 0.30,
            recover: 0.24,
            cut: 33.0,
            above: 35.0,
            thrust: 22.0,
            kind: Cut,
            way: Way::SABRE,
            two_handed: false,
        },
        MeleeWeapon::Spear => MeleeStats {
            name: "Spear",
            length: 1.55,
            butt: 1.00,
            across: Across::NONE,
            windup: 0.30,
            swing: 0.32,
            recover: 0.32,
            cut: 0.0,
            above: 0.0,
            thrust: 36.0,
            kind: Blunt,
            way: Way::SWORD,
            two_handed: false,
        },
        MeleeWeapon::Mace => MeleeStats {
            name: "Flanged mace",
            length: 0.72,
            butt: 0.14,
            across: Across::head(0.66, 0.045, 0.045, 0.0),
            windup: 0.32,
            swing: 0.34,
            recover: 0.30,
            cut: 30.0,
            above: 34.0,
            thrust: 0.0,
            kind: Blunt,
            way: Way::AXE,
            two_handed: false,
        },
        MeleeWeapon::GreatSword => MeleeStats {
            name: "Great sword",
            length: 1.12,
            butt: 0.29,
            across: Across::guard(0.066, 0.125),
            windup: 0.42,
            swing: 0.42,
            recover: 0.38,
            cut: 50.0,
            above: 56.0,
            thrust: 36.0,
            kind: Cut,
            way: Way::GREAT_SWORD,
            two_handed: true,
        },
        MeleeWeapon::BeardedAxe => MeleeStats {
            name: "Bearded axe",
            length: 0.92,
            butt: 0.42,
            across: Across::head(0.83, 0.15, 0.02, 0.115),
            windup: 0.40,
            swing: 0.40,
            recover: 0.36,
            cut: 48.0,
            above: 58.0,
            thrust: 0.0,
            kind: Cut,
            way: Way::GREAT_AXE,
            two_handed: true,
        },
        MeleeWeapon::Dagger => MeleeStats {
            name: "Dagger",
            length: 0.40,
            butt: 0.09,
            across: Across::guard(0.055, 0.042),
            windup: 0.2,
            swing: 0.24,
            recover: 0.18,
            cut: 20.0,
            above: 24.0,
            thrust: 26.0,
            kind: Cut,
            way: Way::DAGGER,
            two_handed: false,
        },
        MeleeWeapon::Lance => MeleeStats {
            name: "Lance",
            length: 3.00,
            butt: 0.66,
            across: Across::NONE,
            windup: 0.35,
            swing: 0.34,
            recover: 0.4,
            cut: 0.0,
            above: 0.0,
            thrust: 34.0,
            kind: Blunt,
            way: Way::SWORD,
            two_handed: false,
        },
    }
}

/// A soldier's horse.
#[derive(Clone, Copy, Debug)]
pub struct Mount {
    pub health: f32,
    /// Where the horse faces (the rider may look elsewhere), radians like `Motion::yaw`.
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

/// A guard only just raised stops nothing yet.
pub const GUARD_START: f32 = 0.05;
/// How fast a blow let go is still led round, steps a tick.
pub const LEADS: i16 = 3;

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
            120.0,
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
            109.0,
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
            120.0,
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
    /// Winding up a blow; held until released, and the harder the longer.
    Ready {
        dir: AttackDir,
        t: f32,
    },
    /// The blow, how far it was charged (0..1), and how many steps it has been led round since it
    /// was let go.
    Swing {
        dir: AttackDir,
        t: f32,
        charge: f32,
        led: i8,
    },
    /// After a blow; `bounced` when it was blocked or struck a wall.
    Recover {
        t: f32,
        dur: f32,
        dir: AttackDir,
        bounced: bool,
    },
    Block {
        dir: Side,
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
    /// Thrown to the ground, and getting up again.
    Down {
        t: f32,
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
            Action::Down { .. } => 0.0,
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

    /// Flat on the ground, where nothing swung at a standing man finds him.
    pub fn lying(&self) -> bool {
        matches!(self, Action::Down { t } if *t < LIES)
    }
}

/// A soldier's intent for one tick, from the player's input or a brain.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Controls {
    /// Local: x strafes right, y forward; length up to 1.
    pub movement: Vec2,
    pub sprint: bool,
    pub jump: bool,
    pub yaw: f32,
    pub pitch: f32,
    /// Held: wind up (melee) or draw (missile).
    pub attack: bool,
    /// How to strike. A slash is led round to this side while it is wound up, and a little still
    /// once it is let go; the button let go at once makes it a thrust.
    pub attack_dir: Option<AttackDir>,
    pub block: bool,
    pub block_dir: Option<Side>,
    pub kick: bool,
    pub switch_weapon: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wield {
    Melee,
    Ranged,
}

pub struct Command {
    pub title: &'static str,
    pub capacity: usize,
    pub range: f32,
}

impl Role {
    pub fn info(&self) -> ClassInfo {
        class_info(self.class)
    }

    pub fn melee(&self) -> MeleeStats {
        melee_stats(self.info().melee)
    }
}

impl Motion {
    pub fn rotation(&self) -> Turn {
        Turn::by(self.yaw)
    }

    pub fn forward(&self) -> Vec3 {
        Vec3::new(-self.yaw.sine(), 0.0, -self.yaw.cosine())
    }

    pub fn right(&self) -> Vec3 {
        Vec3::new(self.yaw.cosine(), 0.0, -self.yaw.sine())
    }

    /// Where the soldier looks, including pitch.
    pub fn look_dir(&self) -> Vec3 {
        let (sp, cp) = self.pitch.sine_cosine();
        Vec3::new(-self.yaw.sine() * cp, sp, -self.yaw.cosine() * cp)
    }
}

impl Saddle {
    /// How high the soldier sits above its feet's standing height: a rider's seat.
    pub fn rise(&self) -> f32 {
        if self.mount.is_some() { SEAT_RISE } else { 0.0 }
    }
}

impl Soldier<'_> {
    /// Rank lasts for this battle, including redeployments.
    pub fn command(&self) -> Command {
        match self.record.kills + 3 * u32::from(self.record.captures) {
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
        self.role.info()
    }

    pub fn melee(&self) -> MeleeStats {
        self.role.melee()
    }
}

impl Fighter<'_> {
    /// Plant a spear by standing still under guard long enough to settle it.
    pub fn braced(&self) -> bool {
        self.saddle.mount.is_none()
            && self.motion.grounded
            && self.motion.vel.length_squared() < 0.25
            && matches!(self.hands.action, Action::Block{t,..} if t>=0.45)
            && self.role.info().melee == MeleeWeapon::Spear
    }

    pub fn eye(&self) -> Vec3 {
        self.motion.pos + Vec3::Y * (EYE_HEIGHT + self.saddle.rise())
    }

    /// Whether the mouse leads his weapon rather than turning the view: while he presses to strike
    /// or to guard, and until a blow let go is through.
    pub fn steers(&self, pressing: bool) -> bool {
        self.hands.wield == Wield::Melee
            && (pressing || matches!(self.hands.action, Action::Swing { .. }))
    }

    pub fn has_shield(&self) -> bool {
        self.role.info().shield.is_some()
            && self.vitals.shield_hp > 0.0
            && self.hands.wield == Wield::Melee
            && !self.role.melee().two_handed
    }

    /// The blow being wound or struck, `late` seconds before now, in the soldier's own frame.
    pub fn blow(&self, late: f32) -> Option<Blow> {
        let stats = self.role.melee();
        let since = |t: f32, whole: f32| ((t - late).max(0.0) / whole).min(1.0);
        let (dir, phase) = match self.hands.action {
            Action::Ready { dir, t } => (dir, BladePhase::Ready(since(t, stats.windup))),
            Action::Swing { dir, t, .. } => (dir, BladePhase::Swing(since(t, stats.swing))),
            _ => return None,
        };
        Some(self.aimed(dir, phase))
    }

    /// A blow of his as he would strike it from where he stands, in his own frame.
    pub fn aimed(&self, dir: AttackDir, phase: BladePhase) -> Blow {
        let stats = self.role.melee();
        let haft = stats.haft(self.saddle.mount.is_some(), self.has_shield());
        let mut b = blow(dir, phase, haft);
        // It goes where he looks, up and down as well.
        let (s, c) = self.motion.pitch.clamp(-0.7, 0.7).sine_cosine();
        let tilt = |v: Vec3| Vec3::new(v.x, c * v.y - s * v.z, s * v.y + c * v.z);
        let from = Vec3::new(0.13, 1.38, 0.0);
        b.hand = from + tilt(b.hand - from);
        b.blade = tilt(b.blade);
        b.edge = tilt(b.edge);
        b.elbow = b.elbow.map(tilt);
        b
    }

    /// Hilt and point of the weapon in world space, in the middle of this blow.
    pub fn placed(&self, b: &Blow) -> (Vec3, Vec3) {
        let r = self.motion.rotation();
        let feet = self.motion.pos + Vec3::Y * self.saddle.rise();
        let point = b.hand + b.blade * self.role.melee().length;
        (feet + r * b.hand, feet + r * point)
    }

    /// The weapon's hilt and point in world space `late` seconds ago, if a blow is being wound or
    /// struck.
    pub fn blade_world(&self, late: f32) -> Option<(Vec3, Vec3)> {
        Some(self.placed(&self.blow(late)?))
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

/// A blow of `dir` at `phase` in the soldier's own frame, feet at the origin.
pub fn blow(dir: AttackDir, phase: BladePhase, haft: Haft) -> Blow {
    let done = match phase {
        BladePhase::Ready(_) => 0.0,
        BladePhase::Swing(t) => ease(t),
    };
    let (BladePhase::Ready(over) | BladePhase::Swing(over)) = phase;
    let mut b = match dir {
        AttackDir::Slash(side) => Blow::slash(side.vec(), done, haft),
        AttackDir::Stab { high } => Blow::stab(high, done, haft),
    };
    b.over = over.clamp(0.0, 1.0);
    if let BladePhase::Ready(t) = phase {
        // From where the weapon is carried.
        let t = ease(t);
        let rest = Vec3::new(if haft.two_handed { 0.16 } else { 0.27 }, 1.03, -0.32);
        b.hand = rest.lerp(b.hand, t);
        b.blade = Vec3::new(-0.16, 0.68, -0.7)
            .lerp(b.blade, t)
            .normalize_or(b.blade);
    }
    b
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
pub fn hit_volumes(s: &Motion, saddle: &Saddle) -> [(BodyPart, Vec3, Vec3, f32); 3] {
    let p = s.pos + Vec3::Y * saddle.rise();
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

impl Fighter<'_> {
    /// Where the horse faces: the mount's heading, or the soldier's own yaw afoot.
    pub fn heading(&self) -> f32 {
        self.saddle
            .mount
            .map(|m| m.heading)
            .unwrap_or(self.motion.yaw)
    }

    /// Whether a rider holds the lance couched: wound up at speed with a lance.
    pub fn couched(&self) -> bool {
        self.saddle.mount.is_some_and(|m| m.speed > 4.0)
            && self.role.info().melee == MeleeWeapon::Lance
            && self.hands.wield == Wield::Melee
            && matches!(self.hands.action, Action::Ready { .. })
    }

    /// The couched lance's butt and point in world space.
    pub fn lance_world(&self) -> Option<(Vec3, Vec3)> {
        if !self.couched() {
            return None;
        }
        let h = self.heading();
        let fwd = Vec3::new(-h.sine(), 0.0, -h.cosine());
        let right = Vec3::new(h.cosine(), 0.0, -h.sine());
        let grip = self.motion.pos + Vec3::Y * (1.25 + SEAT_RISE) + right * 0.22;
        let dir = (fwd - Vec3::Y * 0.12 - right * 0.06).normalize();
        Some((grip - dir * 0.6, grip + dir * 3.0))
    }
}

/// A rider's horse as hit volumes (segment start, end, radius): its barrel along the heading,
/// its neck and head forward and up.
pub fn horse_volumes(s: &Motion, saddle: &Saddle) -> Option<[(Vec3, Vec3, f32); 2]> {
    let m = saddle.mount?;
    let fwd = Vec3::new(-m.heading.sine(), 0.0, -m.heading.cosine());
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
pub fn all_volumes(s: &Motion, saddle: &Saddle) -> Vec<(BodyPart, Vec3, Vec3, f32)> {
    let mut v: Vec<_> = hit_volumes(s, saddle).to_vec();
    if let Some(h) = horse_volumes(s, saddle) {
        v.extend(h.into_iter().map(|(a, b, r)| (BodyPart::Horse, a, b, r)));
    }
    v
}
