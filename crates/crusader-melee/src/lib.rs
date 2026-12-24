//! Hand-to-hand combat where the blade is a thing in the world.
//!
//! The mouse holds the weapon through a *dial*, a point in the unit disc of the fighter's view.
//! Winding up, the dial says from which side the blow will come, at any angle. Released, the
//! blade goes through the crosshair in the stroke of that side ([`strokes`]), and moving the mouse across its path
//! bends the arc while moving along it drives the blade faster. Guarding, the dial moves the
//! guard, and a blow is stopped only where the guarding blade or shield actually stands in its
//! way. A guard raised just in time, or swept into the blow, parries it and opens the striker.
//!
//! Frames: x right, y up, -z forward; yaw turns to the left. `local` is a fighter's own frame.

pub mod arms;
pub mod army;
pub mod body;
pub mod cloth;
pub mod horse;
pub mod mind;
pub mod motion;
pub mod puppet;
pub mod ragdoll;
pub mod rig;
pub mod strokes;
pub mod tuning;
pub mod upper;

pub use arms::{Bow, Grip, KITS, Kit};
pub use body::{Body, Intent, Joints, Play};
pub use horse::Horse;
pub use mind::{Mind, Mode};
pub use tuning::Tuning;

use glam::{Quat, Vec2, Vec3};
use strokes::{STAB, STROKES, Stroke};

pub const TICK: f32 = 1.0 / 120.0;
const SUBSTEPS: usize = 4;
pub const STAMINA: f32 = 100.0;
pub const HEALTH: f32 = 100.0;
/// How far past the crosshair a cut carries, radians.
const FOLLOW: f32 = 1.35;
/// How far his weight goes into a slash, metres.
const LUNGE: f32 = 0.12;
/// How much the elbow keeps to its stroke.
const ELBOW: f32 = 2.5;
/// The fastest a hand moves between blows, metres a second.
const HASTE: f32 = 6.0;
/// How long a man knocked down lies, and how long he takes to be up again.
const LIES: f32 = 0.95;
const RISES: f32 = 1.25;

/// One tick of a fighter's will.
#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    /// x strafes right, y forward.
    pub movement: Vec2,
    pub yaw: f32,
    pub pitch: f32,
    /// Held to wind up a cut, let go to strike.
    pub strike: bool,
    /// The same for a thrust.
    pub thrust: bool,
    pub guard: bool,
    pub kick: bool,
    pub dodge: bool,
    pub sprint: bool,
    /// Changes between bow and blade.
    pub swap: bool,
    /// The mouse this tick in dial units (1 moves the dial from its centre to its rim), y up.
    pub mouse: Vec2,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Ready,
    /// Bringing the weapon back; `held` counts from the moment it is there.
    /// `held` becomes the charge. A cut let go at once turns into a thrust.
    Wind {
        t: f32,
        held: f32,
        thrust: bool,
    },
    Cut(Cut),
    Recover {
        t: f32,
        dur: f32,
        chain: bool,
    },
    Guard {
        t: f32,
        fresh: bool,
    },
    Stagger {
        t: f32,
        dur: f32,
    },
    Kick {
        t: f32,
        done: bool,
    },
    Dodge {
        t: f32,
        way: Vec3,
    },
    Dead {
        t: f32,
        fall: Vec3,
    },
    /// Drawing a bow or levelling a crossbow.
    Draw {
        t: f32,
    },
    Load {
        t: f32,
        dur: f32,
    },
    Swap {
        t: f32,
    },
    /// The lance under the arm, at speed.
    Couch {
        t: f32,
    },
    /// Knocked off his feet or out of the saddle: down, then getting up.
    Thrown {
        t: f32,
    },
}

/// An arrow or bolt in the air.
#[derive(Clone, Copy, Debug)]
pub struct Arrow {
    pub pos: Vec3,
    pub vel: Vec3,
    pub by: usize,
    pub team: usize,
    pub damage: f32,
    pub full: f32,
    pub crossbow: bool,
    pub age: f32,
}

pub const GRAVITY: f32 = 9.81;
/// Where an archer looks along his arrow, over his feet.
const SIGHT: f32 = 1.5;

/// A blow under way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub t: f32,
    pub thrust: bool,
    /// The axis the blade turns about, local.
    pub axis: Vec3,
    pub swept: f32,
    /// Angle from the start of the arc to the crosshair.
    pub front: f32,
    pub bent: f32,
    pub drive: f32,
    pub charge: f32,
    /// Slowed after biting into someone.
    pub bite: f32,
    /// Fighters already struck by this blow, as bits; no ring holds more than 128.
    pub struck: u128,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Head,
    Trunk,
    Arm,
    Leg,
    Horse,
}

#[derive(Clone, Copy, Debug)]
pub enum Event {
    Swing {
        who: usize,
        heavy: bool,
    },
    /// A slash is wound up as far as it goes.
    Charged {
        who: usize,
    },
    Hit {
        by: usize,
        who: usize,
        at: Vec3,
        way: Vec3,
        damage: f32,
        zone: Zone,
        speed: f32,
        edge: bool,
        shot: bool,
    },
    Shot {
        who: usize,
        crossbow: bool,
    },
    /// A missile stops in a shield or the ground, coming along `way`.
    Stuck {
        at: Vec3,
        way: Vec3,
        on: Option<usize>,
    },
    Block {
        by: usize,
        who: usize,
        at: Vec3,
        shield: bool,
        cost: f32,
    },
    Parry {
        by: usize,
        who: usize,
        at: Vec3,
        swept: bool,
    },
    Clash {
        by: usize,
        who: usize,
        at: Vec3,
    },
    GuardBroken {
        who: usize,
    },
    Kick {
        by: usize,
        who: usize,
        at: Vec3,
    },
    Death {
        who: usize,
        by: usize,
    },
    /// A couched lance strikes home.
    Lance {
        by: usize,
        who: usize,
        at: Vec3,
        speed: f32,
    },
    /// A horse runs onto a spear held against it.
    Braced {
        by: usize,
        who: usize,
        at: Vec3,
    },
    Trampled {
        by: usize,
        who: usize,
        at: Vec3,
    },
    HorseDown {
        who: usize,
        by: usize,
    },
}

#[derive(Clone, Debug)]
pub struct Fighter {
    pub kit: Kit,
    /// Under him, or where he lost it.
    pub horse: Option<Horse>,
    /// Someone rides at him and his spear is held against it.
    pub levelled: bool,
    pub team: usize,
    pub home: Vec3,
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,
    pub stamina: f32,
    winded: f32,
    pub act: Act,
    /// Where the mouse holds the weapon, in the unit disc.
    pub dial: Vec2,
    /// Which of [`STROKES`] a slash from there is.
    pub kind: usize,
    /// The dial's last clear direction.
    pub side: Vec2,
    flick: Vec2,
    /// The weapon hand and the blade's direction, local.
    pub hand: Vec3,
    pub blade: Vec3,
    /// The way the leading edge looks, local.
    pub edge: Vec3,
    pub shield: Vec3,
    /// Seconds left to answer a parry with a quick blow.
    pub riposte: f32,
    guard_rest: f32,
    /// Seconds in which a further blow staggers less.
    steady: f32,
    /// Strike pressed while the hands were busy.
    pressed: f32,
    pressed_thrust: bool,
    was: Controls,
    pub body: Body,
    pub cloth: cloth::Cloth,
    /// The bow is in hand rather than the blade.
    pub bow_out: bool,
    pub loaded: bool,
    pub ammo: u32,
    puppet: puppet::Puppet,
    bow_held: rig::Held,
    /// Hilt, point and shield centre in the world, now and a tick ago.
    pub arms: [Vec3; 3],
    pub arms_before: [Vec3; 3],
    pub mind: Mind,
    /// How far his shoulder is from where it mostly is.
    reel: Vec3,
    /// His body stands somewhere.
    posed: bool,
    /// The blow he is recovering from was a thrust, or a cut.
    struck_out: Option<bool>,
    /// The foe being fought, by index.
    pub target: Option<usize>,
    pub controls: Controls,
}

fn rotate_toward(from: Vec3, to: Vec3, most: f32) -> Vec3 {
    let angle = from.angle_between(to);
    if angle <= most || angle < 1e-4 {
        return to;
    }
    // Half a turn has no way of its own: bring the blade round overhead.
    let axis = if angle > 2.4 {
        from.cross(Vec3::Y + to * 0.3)
    } else {
        from.cross(to)
    };
    (Quat::from_axis_angle(axis.normalize_or(Vec3::X), most) * from).normalize()
}

/// Where in its stroke a blade is that is `past` radians beyond the crosshair, having begun `front`
/// before it.
fn stage(past: f32, front: f32) -> f32 {
    if past < 0.0 {
        1.0 + past / front
    } else {
        1.0 + past / FOLLOW
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(crate) fn wrap(a: f32) -> f32 {
    let t = std::f32::consts::TAU;
    (a + t * 0.5).rem_euclid(t) - t * 0.5
}

impl Fighter {
    pub fn new(kit: Kit, team: usize, home: Vec3, yaw: f32, mind: Mind) -> Self {
        let mut f = Self {
            kit,
            horse: None,
            levelled: false,
            team,
            home,
            pos: home,
            vel: Vec3::ZERO,
            yaw,
            pitch: 0.0,
            health: HEALTH,
            stamina: STAMINA,
            winded: 0.0,
            act: Act::Ready,
            dial: Vec2::ZERO,
            kind: strokes::LEVEL_FOREHAND,
            side: Vec2::new(0.8, 0.6),
            flick: Vec2::ZERO,
            hand: Vec3::ZERO,
            blade: Vec3::Y,
            edge: Vec3::NEG_Z,
            shield: Vec3::ZERO,
            riposte: 0.0,
            guard_rest: 1.0,
            steady: 0.0,
            pressed: 0.0,
            pressed_thrust: false,
            was: Controls::default(),
            body: Body::default(),
            cloth: cloth::Cloth::default(),
            bow_out: kit.shoots.is_some(),
            loaded: kit.shoots.is_some(),
            ammo: kit.shoots.map_or(0, |b| b.ammo),
            puppet: puppet::Puppet::default(),
            bow_held: rig::Held::default(),
            arms: [Vec3::ZERO; 3],
            arms_before: [Vec3::ZERO; 3],
            mind,
            reel: Vec3::ZERO,
            posed: false,
            struck_out: None,
            target: None,
            controls: Controls {
                yaw,
                ..Controls::default()
            },
        };
        (f.hand, f.blade) = f.rest_pose();
        f.shield = f.shield_pose();
        f.place();
        f.arms_before = f.arms;
        f
    }

    pub fn alive(&self) -> bool {
        !matches!(self.act, Act::Dead { .. })
    }
    pub fn turn(&self) -> Quat {
        Quat::from_rotation_y(self.yaw)
    }
    pub fn forward(&self) -> Vec3 {
        self.turn() * Vec3::NEG_Z
    }
    fn tilt(&self) -> Quat {
        Quat::from_rotation_x(self.pitch)
    }
    pub fn busy(&self) -> bool {
        matches!(self.act, Act::Wind { .. } | Act::Cut(_) | Act::Guard { .. })
    }
    /// From the middle of the body to the point at full stretch.
    pub fn reach(&self) -> f32 {
        self.kit.blade + 0.62
    }
    /// What the blade turns about: the shoulder, which goes some way with the body.
    fn socket(&self) -> Vec3 {
        let at = if self.kit.two_handed() {
            Vec3::new(0.07, 1.34, -0.03)
        } else {
            Vec3::new(0.17, 1.38, 0.0)
        };
        at + self.reel
    }

    fn rest_pose(&self) -> (Vec3, Vec3) {
        if self.kit.grip == Grip::Pole && self.rides() {
            (
                Vec3::new(0.36, 1.1, -0.26),
                Vec3::new(0.05, 1.0, -0.14).normalize(),
            )
        } else if self.kit.grip == Grip::Pole {
            (
                Vec3::new(0.2, 1.08, -0.2),
                Vec3::new(-0.12, 0.12, -1.0).normalize(),
            )
        } else if self.kit.two_handed() {
            (
                Vec3::new(0.12, 1.02, -0.34),
                Vec3::new(-0.12, 0.8, -0.62).normalize(),
            )
        } else {
            (
                Vec3::new(0.24, 1.08, -0.34),
                Vec3::new(-0.2, 0.72, -0.62).normalize(),
            )
        }
    }

    /// The far end of what sticks out behind the hand, in the world.
    fn butt_end(&self) -> Vec3 {
        self.arms[0] - (self.arms[1] - self.arms[0]) / self.kit.blade * self.kit.butt
    }

    /// Hand and blade drawn back to strike from the dial's side.
    fn chamber(&self, thrust: bool) -> (Vec3, Vec3) {
        let f = self.tilt() * Vec3::NEG_Z;
        if thrust {
            // The fist by the ribs, the elbow behind it.
            let hand = if self.kit.grip == Grip::Pole {
                Vec3::new(0.27, 1.1, -0.02)
            } else {
                Vec3::new(0.24, 1.13, -0.13)
            };
            // Toward the crosshair, from beside the eye's line.
            let at = Vec3::Y * 1.32 + f * 1.9;
            return (hand, (at - hand).normalize());
        }
        let s = self.tilt() * self.side.extend(0.0);
        let back = self.stroke().back.to_radians();
        let blade = f * back.cos() + s * back.sin();
        (self.fist(0.0).0, blade)
    }

    fn stroke(&self) -> &'static Stroke {
        &STROKES[self.kind]
    }

    /// Where the fist of the stroke he makes is and the way his elbow points, at this stage of it:
    /// 0 drawn back, 1 at the crosshair, 2 followed through.
    fn fist(&self, stage: f32) -> (Vec3, Vec3) {
        let (mut fist, elbow) = self.stroke().at(stage, self.side);
        if self.kit.two_handed() {
            // The left hand has to reach the haft as well.
            fist.x = 0.08 + (fist.x - 0.08) * 0.6;
            fist.z = fist.z.min(-0.04);
        }
        if !self.rides() {
            fist.z -= LUNGE * smooth(stage);
        }
        // Long weapons keep off the ground, and all of them off the horse.
        let least = if self.rides() { 1.05 } else { 0.0 };
        let reach = (self.kit.blade - 0.9).max(0.0) * 0.4 * smooth((1.3 - fist.y) * 3.0);
        fist.y = (fist.y + reach).max(least);
        let from = Vec3::new(0.13, 1.38, 0.0);
        (
            from + self.tilt() * (fist - from) + self.reel,
            self.tilt() * elbow,
        )
    }

    /// The side he strikes or guards from, and with it the kind of stroke.
    fn turn_to(&mut self, side: Vec2) {
        self.side = side;
        let now = matches!(self.act, Act::Wind { .. }).then_some(self.kind);
        self.kind = strokes::pick(side, now);
    }

    /// Hand and blade covering the dial's side: the blade stands across the line from the
    /// chest to that side.
    fn guard_pose(&self) -> (Vec3, Vec3) {
        let u = self.side;
        let mut along = Vec2::new(-u.y, u.x);
        if along.y - 0.6 * along.x < 0.0 {
            along = -along;
        }
        let out = self.dial.length().clamp(0.0, 1.0);
        let centre = Vec3::new(-0.04 + 0.3 * u.x * out, 1.27 + 0.33 * u.y * out, -0.5);
        let blade = Vec3::new(along.x, along.y, -0.18).normalize();
        let grip = ((self.kit.blade - self.kit.butt) * 0.48).clamp(0.05, 0.5);
        (centre - blade * grip, blade)
    }

    fn shield_pose(&self) -> Vec3 {
        match self.act {
            Act::Guard { .. } => {
                let d = self.dial;
                Vec3::new(-0.03 + 0.2 * d.x, 1.24 + 0.27 * d.y, -0.46)
            }
            // Out of the way of his own blow: that is his opening.
            Act::Wind { .. } | Act::Cut(_) => Vec3::new(-0.46, 1.04, -0.06),
            Act::Stagger { .. } | Act::Kick { .. } => Vec3::new(-0.44, 0.98, -0.1),
            _ => Vec3::new(-0.27, 1.12, -0.26),
        }
    }

    /// How far round its middle the shield covers: what is seen is what stops a blow. Only a
    /// man on the ground has it nowhere useful.
    fn shield_cover(&self) -> Option<f32> {
        self.kit
            .shield
            .filter(|_| !matches!(self.act, Act::Thrown { .. } | Act::Dead { .. }))
    }

    /// Whether the way from `a` to `b` goes in through the front of his shield, its size times
    /// `large`.
    fn covered(&self, a: Vec3, b: Vec3, large: f32) -> bool {
        let Some(r) = self.shield_cover() else {
            return false;
        };
        let facing = self.turn() * self.shield_facing();
        let (d0, d1) = (
            (a - self.arms[2]).dot(facing),
            (b - self.arms[2]).dot(facing),
        );
        d0 > 0.0 && d1 < 0.0 && {
            let at = a.lerp(b, d0 / (d0 - d1));
            at.distance(self.arms[2]) < r * large
        }
    }

    /// The way the shield faces, local.
    pub fn shield_facing(&self) -> Vec3 {
        let ahead = if self.shield.z > -0.2 { -0.55 } else { -1.0 };
        Vec3::new(self.shield.x * 1.5, (self.shield.y - 1.2) * 0.6, ahead).normalize()
    }

    fn place(&mut self) {
        self.arms_before = self.arms;
        let t = self.turn();
        let at = self.base();
        self.arms = [
            at + t * self.hand,
            at + t * (self.hand + self.blade * self.kit.blade),
            at + t * self.shield,
        ];
        if self.posed && !self.bow_out && !matches!(self.act, Act::Thrown { .. }) {
            // He strikes and wards with what his arms made of it.
            let j = &self.body.joints;
            self.arms[0] = j.hand[0];
            self.arms[1] = j.hand[0] + self.body.point[0] * self.kit.blade;
            if self.kit.shield.is_some() {
                self.arms[2] = j.hand[1];
            }
        }
    }

    fn spend(&mut self, amount: f32) {
        self.stamina = (self.stamina - amount).max(0.0);
        self.winded = 0.55;
    }

    fn hold_dial(&mut self, mouse: Vec2) {
        self.dial = (self.dial + mouse).clamp_length_max(1.0);
        if self.dial.length() > 0.2 {
            self.turn_to(self.dial.normalize());
        }
    }

    fn begin_wind(&mut self, thrust: bool) {
        let chained = matches!(self.act, Act::Recover { chain: true, .. });
        if self.flick.length() > 0.12 {
            self.turn_to(self.flick.normalize());
        } else if chained {
            // The blade already lies on this side: go again from here.
            let b = Vec2::new(self.blade.x, self.blade.y);
            self.turn_to(b.normalize_or(self.side));
        }
        self.dial = self.side;
        self.pressed = 0.0;
        self.act = Act::Wind {
            t: 0.0,
            held: 0.0,
            thrust,
        };
    }

    /// Hands, weapon and stamina for one tick.
    fn wield(&mut self, i: usize, tune: &Tuning, dt: f32, events: &mut Vec<Event>) {
        let c = self.controls;
        let mouse = c.mouse * tune.dial_speed;
        self.flick = self.flick * (-dt * 8.0).exp() + mouse;
        self.riposte -= dt;
        self.pressed -= dt;
        self.winded -= dt;
        self.guard_rest += dt;
        self.steady -= dt;
        if (c.strike && !self.was.strike) || (c.thrust && !self.was.thrust) {
            self.pressed = 0.28;
            self.pressed_thrust = c.thrust;
        }
        if self.winded <= 0.0 {
            let rate = if matches!(self.act, Act::Guard { .. }) {
                9.0
            } else {
                26.0
            };
            self.stamina = (self.stamina + rate * dt).min(STAMINA);
        }
        if c.swap
            && !self.was.swap
            && (self.kit.shoots.is_some() || self.kit.lance)
            && matches!(
                self.act,
                Act::Ready | Act::Draw { .. } | Act::Load { .. } | Act::Guard { .. }
            )
        {
            self.act = Act::Swap { t: 0.0 };
        }
        if self.bow_out {
            self.archery();
            self.clocks(dt);
            self.was = c;
            return;
        }
        let tired = if self.stamina < 15.0 { 0.78 } else { 1.0 };
        let kit = self.kit;
        let riding = self.rides();
        let kick = c.kick && !self.was.kick && !riding;
        let dodge = c.dodge && !self.was.dodge && self.stamina > 12.0 && !riding;

        // Free hands take up whatever is asked.
        let free = match self.act {
            Act::Ready => true,
            Act::Recover { chain, .. } => chain,
            // Reeling, the guard comes up before anything else does.
            Act::Stagger { t, dur } => t > dur * 0.55 && c.guard && t > 0.12,
            _ => false,
        };
        if free || matches!(self.act, Act::Guard { .. }) {
            if dodge {
                self.leap();
            } else if kick {
                self.spend(10.0);
                self.act = Act::Kick {
                    t: 0.0,
                    done: false,
                };
            } else if (c.strike || c.thrust) && self.couches() && !c.guard {
                self.act = Act::Couch { t: 0.0 };
            } else if self.pressed > 0.0 {
                let thrust = self.pressed_thrust || kit.lance;
                self.begin_wind(thrust);
            } else if free && c.guard {
                let fresh = self.guard_rest > 0.3;
                self.dial = self.flick.clamp_length_max(1.0);
                if self.flick.length() > 0.12 {
                    self.turn_to(self.flick.normalize());
                    self.dial = self.side;
                }
                self.act = Act::Guard { t: 0.0, fresh };
            }
        }

        let (rest_hand, rest_blade) = self.rest_pose();
        let bring = kit.ready * tune.windup_speed * tired;
        match self.act {
            Act::Couch { t } => self.hold_lance(t, dt),
            // The body says where hand and blade are.
            Act::Thrown { .. } => {}
            Act::Ready
            | Act::Dodge { .. }
            | Act::Stagger { .. }
            | Act::Kick { .. }
            | Act::Draw { .. }
            | Act::Load { .. }
            | Act::Swap { .. } => {
                self.settle(rest_hand, rest_blade, bring * 0.7, 11.0, dt);
            }
            Act::Dead { .. } => self.settle(
                rest_hand,
                Vec3::new(0.3, -0.8, -0.5).normalize(),
                5.0,
                5.0,
                dt,
            ),
            Act::Recover { ref mut t, dur, .. } => {
                *t += dt;
                let over = *t >= dur;
                self.settle(rest_hand, rest_blade, bring * 0.45, 6.0, dt);
                if over {
                    self.act = Act::Ready;
                }
            }
            Act::Wind { t, held, thrust } => {
                self.hold_dial(mouse);
                // One button: a tap stabs, a hold winds up a slash.
                let tapping = !thrust && t < tune.tap_time;
                let thrust = thrust || tapping && !c.strike;
                let quick = if self.riposte > 0.0 { 2.0 } else { 1.0 };
                // The time a foe has to read the blow.
                let read = if thrust { 0.85 } else { 1.0 };
                let least = tune.windup_time * kit.weight.sqrt() * read / quick;
                let (hand, blade) = self.chamber(thrust);
                // Until it is clear which, the weapon only starts back.
                let keen = if tapping && !thrust { 0.45 } else { 1.0 } * quick;
                self.settle(hand, blade, bring * keen, 15.0 * keen, dt);
                let there = self.blade.angle_between(blade) < 0.25 && t > least;
                let full = tune.charge_time;
                if there && held < full && held + dt >= full && !thrust {
                    events.push(Event::Charged { who: i });
                }
                let held = if there { held + dt } else { held };
                if held > full + 0.5 {
                    self.spend(14.0 * dt);
                }
                self.act = Act::Wind {
                    t: t + dt,
                    held,
                    thrust,
                };
                let holding = if kit.lance {
                    c.thrust || c.strike
                } else if thrust {
                    c.thrust
                } else {
                    c.strike
                };
                if c.guard && !self.was.guard {
                    // A feint.
                    self.spend(4.0);
                    self.act = Act::Guard {
                        t: 0.0,
                        fresh: self.guard_rest > 0.3,
                    };
                } else if self.couches() && holding {
                    self.act = Act::Couch { t: 0.0 };
                } else if there && !holding {
                    let aim = self.tilt() * Vec3::NEG_Z;
                    self.spend(if thrust { 8.0 } else { 9.0 } * kit.weight.sqrt());
                    self.act = Act::Cut(Cut {
                        t: 0.0,
                        thrust,
                        axis: self.blade.cross(aim).normalize_or(Vec3::Y),
                        swept: 0.0,
                        front: self.blade.angle_between(aim).max(0.3),
                        bent: 0.0,
                        drive: 0.0,
                        charge: if thrust { 0.0 } else { (held / full).min(1.0) },
                        bite: 1.0,
                        struck: 0,
                    });
                    events.push(Event::Swing {
                        who: i,
                        heavy: kit.weight > 1.3 || held > 0.4,
                    });
                }
            }
            Act::Cut(mut cut) => {
                cut.t += dt;
                let over = if cut.thrust {
                    self.push_point(&mut cut, mouse, tune, tired, dt)
                } else {
                    self.turn_blade(&mut cut, mouse, tune, tired, dt)
                };
                self.struck_out = Some(cut.thrust);
                self.act = if over {
                    // A thrust into the air leaves the arm out longer.
                    let late = if cut.thrust && cut.struck == 0 {
                        0.16
                    } else {
                        0.0
                    };
                    Act::Recover {
                        t: 0.0,
                        dur: 0.24 + 0.1 * kit.weight + late,
                        chain: true,
                    }
                } else {
                    Act::Cut(cut)
                };
            }
            Act::Guard { t, fresh } => {
                self.hold_dial(mouse);
                if self.levelled {
                    // The butt low by the hip, the point at the horse's breast.
                    let hand = Vec3::new(0.24, 0.98, -0.12);
                    let at = Vec3::new(0.0, 1.32, -2.2);
                    self.settle(hand, (at - hand).normalize(), bring * 1.6, 14.0, dt);
                } else if kit.shield.is_none() {
                    let (hand, blade) = self.guard_pose();
                    self.settle(hand, blade, bring * 1.9, 24.0, dt);
                } else {
                    self.settle(rest_hand, rest_blade, bring * 0.7, 11.0, dt);
                }
                self.act = Act::Guard { t: t + dt, fresh };
                if !c.guard {
                    self.guard_rest = 0.0;
                    self.act = Act::Ready;
                }
            }
        }
        let to = self.shield_pose();
        let go = (to - self.shield) * (1.0 - (-18.0 * dt).exp());
        self.shield += go.clamp_length_max(HASTE * dt);

        self.clocks(dt);
        self.was = c;
    }

    /// Clocks of what the hands do not decide.
    fn clocks(&mut self, dt: f32) {
        match &mut self.act {
            Act::Stagger { t, dur } => {
                *t += dt;
                if *t >= *dur {
                    self.act = Act::Ready;
                }
            }
            Act::Kick { t, .. } => {
                *t += dt;
                if *t >= 0.52 {
                    self.act = Act::Ready;
                }
            }
            Act::Dodge { t, .. } => {
                *t += dt;
                if *t >= 0.26 {
                    self.act = Act::Ready;
                }
            }
            Act::Dead { t, .. } => *t += dt,
            Act::Thrown { t } => {
                *t += dt;
                if *t >= LIES + RISES {
                    self.act = Act::Ready;
                }
            }
            Act::Draw { t } => *t += dt,
            Act::Load { t, dur } => {
                *t += dt;
                if *t >= *dur {
                    self.loaded = true;
                    self.act = Act::Ready;
                }
            }
            Act::Swap { t } => {
                *t += dt;
                if *t >= 0.5 {
                    if self.kit.lance {
                        self.drop_lance();
                    } else {
                        self.bow_out = !self.bow_out;
                    }
                    self.act = Act::Ready;
                }
            }
            _ => {}
        }
    }

    /// Out of the way of something, the way the feet were going.
    fn leap(&mut self) {
        let c = self.controls;
        self.spend(16.0);
        let way = if c.movement.length() > 0.2 {
            self.turn() * Vec3::new(c.movement.x, 0.0, -c.movement.y).normalize()
        } else {
            -self.forward()
        };
        self.act = Act::Dodge { t: 0.0, way };
    }

    /// Bow in hand: hold to draw, let go to loose. The ring takes the arrow from `loosed`.
    fn archery(&mut self) {
        let Some(bow) = self.kit.shoots else { return };
        let c = self.controls;
        let kick = c.kick && !self.was.kick && !self.rides();
        if c.dodge
            && !self.was.dodge
            && !self.rides()
            && self.stamina > 12.0
            && matches!(self.act, Act::Ready | Act::Draw { .. } | Act::Load { .. })
        {
            return self.leap();
        }
        match self.act {
            Act::Ready => {
                if kick {
                    self.spend(10.0);
                    self.act = Act::Kick {
                        t: 0.0,
                        done: false,
                    };
                } else if !self.loaded && self.ammo > 0 {
                    self.act = Act::Load {
                        t: 0.0,
                        dur: bow.reload,
                    };
                } else if !self.loaded {
                    self.act = Act::Swap { t: 0.0 };
                } else if self.pressed > 0.0 || c.strike {
                    self.pressed = 0.0;
                    self.act = Act::Draw { t: 0.0 };
                }
            }
            // Lowered again without shooting.
            Act::Draw { .. } if c.guard => self.act = Act::Ready,
            _ => {}
        }
    }

    /// How far the bow is drawn, 0..1.
    pub fn drawn(&self) -> f32 {
        match (self.act, self.kit.shoots) {
            (Act::Draw { t }, Some(b)) => (t / b.draw).min(1.0),
            _ => 0.0,
        }
    }

    /// The arrow as it would leave now: from where, and how fast.
    fn aimed(&self) -> Option<(Vec3, Vec3, Bow)> {
        let bow = self.kit.shoots?;
        let way = self.turn() * self.tilt() * Vec3::NEG_Z;
        let power = if bow.crossbow {
            1.0
        } else {
            0.4 + 0.6 * self.drawn()
        };
        // Sighted in for twenty metres.
        let speed = bow.speed * power;
        let rise = 0.5 * GRAVITY * 20.0 / (bow.speed * bow.speed);
        let way = (way + Vec3::Y * rise).normalize();
        let from = self.base() + Vec3::Y * SIGHT + way * 0.45;
        // The gallop goes into the arrow.
        Some((from, way * speed + self.vel.with_y(0.0) * 0.6, bow))
    }

    /// The arrow let go this tick, before its scatter.
    fn loosed(&mut self) -> Option<(Vec3, Vec3, Bow, f32)> {
        let Act::Draw { t } = self.act else {
            return None;
        };
        let bow = self.kit.shoots?;
        let least = if bow.crossbow {
            bow.draw
        } else {
            bow.draw * 0.35
        };
        if self.controls.strike || t < least {
            return None;
        }
        let (from, vel, _) = self.aimed()?;
        let sway = if self.rides() { 0.22 } else { 0.5 };
        let shaky = 1.0 + 2.5 * (1.0 - self.drawn()) + self.vel.length() * sway;
        self.ammo -= 1;
        self.loaded = false;
        self.act = Act::Ready;
        Some((from, vel, bow, bow.spread * shaky))
    }

    fn settle(&mut self, hand: Vec3, blade: Vec3, turn: f32, rate: f32, dt: f32) {
        let go = (hand - self.hand) * (1.0 - (-rate * dt).exp());
        self.hand += go.clamp_length_max(HASTE * dt);
        // Quick at first, easing onto the line.
        let gap = self.blade.angle_between(blade);
        // From point up to point down it goes forward, not over his head and through his back.
        let way = if gap > 2.0 && blade.y < -0.5 {
            Vec3::new(0.25, -0.2, -0.95).normalize()
        } else {
            blade
        };
        self.blade = rotate_toward(self.blade, way, turn * dt * (gap * 3.0).clamp(0.15, 1.0));
    }

    /// A cut: the blade turns through the crosshair while the hand goes the way of its stroke.
    fn turn_blade(
        &mut self,
        cut: &mut Cut,
        mouse: Vec2,
        tune: &Tuning,
        tired: f32,
        dt: f32,
    ) -> bool {
        // The mouse along and across the blade's motion, as seen.
        let going = cut.axis.cross(self.blade);
        let e = Vec2::new(going.x, going.y).normalize_or_zero();
        let along = mouse.dot(e) / dt / 7.0;
        cut.drive += (along.clamp(-0.6, 1.0) - cut.drive) * (1.0 - (-25.0 * dt).exp());
        let bend = -mouse.dot(e.perp()) * 1.5 * tune.steer;
        let most = tune.steer_limit.to_radians();
        let bend = bend
            .clamp(-8.0 * dt, 8.0 * dt)
            .clamp(-most - cut.bent, most - cut.bent);
        cut.bent += bend;
        cut.axis = (Quat::from_axis_angle(self.blade, bend) * cut.axis).normalize();

        let past = cut.swept - cut.front;
        let speed = self.kit.swing
            * tune.swing_speed
            * tired
            * (0.92 + 0.12 * cut.charge)
            * (0.12 + 0.88 * smooth(cut.t / 0.12))
            * (1.0 + tune.pull * cut.drive)
            * (1.0 - 0.6 * smooth((past - 0.75) / (FOLLOW - 0.75)))
            * cut.bite;
        self.blade = (Quat::from_axis_angle(cut.axis, speed * dt) * self.blade).normalize();
        cut.swept += speed * dt;
        let past = cut.swept - cut.front;
        // Bent aside, the hand goes round with the blade.
        let turn = Quat::from_axis_angle(self.tilt() * Vec3::NEG_Z, cut.bent);
        let from = self.socket();
        let hand = from + turn * (self.fist(stage(past, cut.front)).0 - from);
        self.hand += (hand - self.hand) * (1.0 - (-60.0 * dt).exp());
        past >= FOLLOW
    }

    /// A thrust: the hand drives the point out along the blade, the mouse leading it aside.
    fn push_point(
        &mut self,
        cut: &mut Cut,
        mouse: Vec2,
        tune: &Tuning,
        tired: f32,
        dt: f32,
    ) -> bool {
        let limit = 0.2f32;
        let m = (mouse * 0.8 * tune.steer).clamp_length_max(5.0 * dt);
        let aim = self.tilt() * Vec3::NEG_Z;
        let blade = (self.blade + Vec3::new(m.x, m.y, 0.0)).normalize();
        if blade.angle_between(aim) < limit {
            self.blade = blade;
        }
        let dur = 0.14 / (tune.swing_speed * tired) * (0.7 + 0.3 * self.kit.weight);
        let u = cut.t / dur;
        let back = self.chamber(true).0;
        // Straight along its own line, which goes through the crosshair.
        let fore = back + self.blade * 0.54;
        let s = if u < 1.0 {
            u * u * (1.6 - 0.6 * u)
        } else {
            1.0
        };
        self.hand = back.lerp(fore, s * cut.bite.max(0.8));
        cut.swept = u.min(1.0);
        u > 1.5
    }

    fn walk(&mut self, tune: &Tuning, half: f32, dt: f32) {
        self.stray(half, dt);
        if self.rides() {
            return self.ride(tune, half, dt);
        }
        let c = self.controls;
        let mut wish = c.movement.clamp_length_max(1.0);
        let mut speed = 3.1 * tune.move_speed;
        speed *= match self.act {
            Act::Ready => 1.0,
            Act::Wind { .. } => 0.8,
            Act::Cut(_) => 0.75,
            Act::Guard { .. } => 0.68,
            Act::Recover { .. } => 0.7,
            Act::Stagger { .. } | Act::Kick { .. } => 0.15,
            Act::Dodge { .. } => 0.0,
            Act::Dead { .. } | Act::Thrown { .. } => 0.0,
            Act::Draw { .. } => 0.45,
            Act::Load { .. } => 0.4,
            Act::Swap { .. } => 0.8,
            Act::Couch { .. } => 0.5,
        };
        if c.sprint && wish.y > 0.3 && self.act == Act::Ready && self.stamina > 5.0 {
            speed *= 1.7;
            self.spend(9.0 * dt);
        }
        // Slower back and aside than ahead.
        if wish.y < 0.0 {
            wish.y *= 0.74;
        }
        wish.x *= 0.87;
        let want = self.turn() * Vec3::new(wish.x, 0.0, -wish.y) * speed;
        let grip = match self.act {
            Act::Stagger { .. } => 7.0,
            Act::Cut(_) => 9.0,
            // Thrown from the saddle he slides on.
            Act::Dead { .. } => 9.0,
            _ => 20.0,
        };
        let change = (want - self.vel).with_y(0.0);
        self.vel += change.clamp_length_max(grip * dt);
        if let Act::Dodge { t, way } = self.act {
            self.vel = way * 5.6 * (1.0 - 0.6 * smooth(t / 0.26));
        }
        self.pos += self.vel.with_y(0.0) * dt;
        self.pos.x = self.pos.x.clamp(-half, half);
        self.pos.z = self.pos.z.clamp(-half, half);
    }

    /// With the bow in hand the body is posed as an archer's.
    fn pose_bow(&mut self, dt: f32) {
        use puppet::{Cue, Hold, Show};
        let Some(bow) = self.kit.shoots else { return };
        let cue = Cue {
            pos: self.pos,
            vel: self.vel,
            yaw: self.yaw,
            pitch: self.pitch,
            grounded: true,
            hold: Hold::One,
            length: self.kit.blade,
            shield: false,
            ranged: Some(bow.crossbow),
            loaded: self.loaded,
            mount: self.steed().map(|h| (h.heading, h.speed, h.gait)),
            show: match self.act {
                Act::Draw { .. } => Show::Aim { draw: self.drawn() },
                Act::Load { t, dur } => Show::Reload { u: t / dur },
                Act::Stagger { t, dur } => Show::Stagger { u: t / dur },
                Act::Kick { t, .. } => Show::Kick { u: t / 0.52 },
                Act::Dead { t, fall } => Show::Dead { t, fall },
                _ => Show::Idle,
            },
        };
        // The same body all along: only who moves its arms changes.
        std::mem::swap(&mut self.body, &mut self.puppet.body);
        self.bow_held = self.puppet.stand(&cue, dt);
        std::mem::swap(&mut self.body, &mut self.puppet.body);
    }

    /// The bow in hand, for drawing it.
    pub fn bow(&self) -> Option<rig::HeldBow> {
        self.bow_held.bow.filter(|_| self.bow_out)
    }

    fn seat(&self) -> Option<body::Seat> {
        self.steed()
            .map(|h| rig::seat(puppet::SADDLE, h.heading, h.speed, h.gait))
    }

    fn pose(&mut self, dt: f32) {
        let thrown = matches!(self.act, Act::Thrown { .. });
        if self.bow_out && !thrown {
            self.pose_bow(dt);
            return;
        }
        if thrown {
            // Up again he will stand at ease.
            (self.hand, self.blade) = self.rest_pose();
        }
        if !self.rides() && !thrown {
            let j = &self.body.joints;
            let at = if self.kit.two_handed() {
                (j.shoulder[0] + j.shoulder[1]) * 0.5
            } else {
                j.shoulder[0]
            };
            let local = self.turn().inverse() * (at - self.base());
            let mid = self.socket() - self.reel;
            let off = ((local - mid) * 0.5).clamp_length_max(0.12);
            self.reel += (off - self.reel) * (1.0 - (-20.0 * dt).exp());
        }
        let hold = self.hand;
        let mut slide = None;
        let free = self.kit.shield.is_none() && !self.kit.two_handed();
        let left = if self.kit.shield.is_some() {
            self.shield + Vec3::new(0.0, 0.0, 0.07)
        } else if self.kit.two_handed() {
            let gap = match self.kit.grip {
                Grip::Pole => -0.5,
                // As far down the haft as there is haft to hold.
                _ => (self.kit.butt * 0.75).clamp(0.2, 0.42),
            };
            // The leading hand lets the shaft run through it, the other is held by the pommel.
            slide = Some(if gap < 0.0 {
                (0.36, 0.3)
            } else {
                ((self.kit.butt - gap - 0.04).max(0.0), gap - 0.12)
            });
            hold - self.blade * gap
        } else {
            // The reins, or before his ribs.
            if self.rides() {
                Vec3::new(-0.06, 1.12, -0.3)
            } else {
                Vec3::new(-0.24, 1.14, -0.24)
            }
        };
        let mut lean = (0.0, 0.0);
        let mut sink = 0.0;
        let mut shift = 0.0;
        let mut kick = 0.0;
        let mut ready = 0.45;
        let mut play = Play::Stand;
        let mut firm = 1.0;
        let blow = |thrust: bool, stage: f32| Play::Blow {
            stroke: if thrust { STAB } else { self.kind },
            stage,
        };
        // The elbow of a slash, while he makes it.
        let elbow = match self.act {
            Act::Wind { thrust: false, .. } => Some((self.fist(0.0).1, ELBOW)),
            Act::Cut(c) if !c.thrust => {
                Some((self.fist(stage(c.swept - c.front, c.front)).1, ELBOW))
            }
            _ => None,
        };
        match self.act {
            Act::Wind { thrust, .. } => play = blow(thrust, 1.0),
            Act::Cut(c) => {
                let stage = if c.thrust {
                    shift = 0.09 * c.swept;
                    1.0 + c.swept + ((c.t - 0.16) * 6.0).clamp(0.0, 1.0)
                } else if c.swept < c.front {
                    1.0 + c.swept / c.front
                } else {
                    firm = 1.0 - 0.75 * smooth((c.swept - c.front) / 0.5);
                    2.0 + (c.swept - c.front) / FOLLOW
                };
                if !c.thrust {
                    shift = LUNGE * smooth(stage - 1.0);
                }
                play = blow(c.thrust, stage);
            }
            Act::Recover { t, dur, .. } => {
                // The body comes back slower than the hands are free.
                if let Some(thrust) = self.struck_out {
                    play = blow(thrust, 3.0 + 0.6 * (t / dur).min(1.0));
                }
            }
            Act::Guard { .. } => ready = 0.9,
            Act::Stagger { t, dur } => {
                lean = (0.0, -0.28 * (1.0 - t / dur));
                sink = 0.04;
            }
            Act::Kick { t, .. } => {
                kick = (t / 0.52).min(1.0);
                lean = (0.0, -0.2);
            }
            Act::Couch { .. } => lean = (0.04, 0.24),
            _ => {}
        }
        let lying = matches!(self.act, Act::Thrown { t } if t < LIES);
        let rising = match self.act {
            Act::Thrown { t } => Some(((t - LIES) / RISES).clamp(0.0, 1.0)),
            _ => None,
        };
        let fallen = !self.alive() || lying;
        // Hands with nothing to do swing with the stride.
        let easy = if matches!(self.act, Act::Ready) {
            1.0
        } else {
            0.0
        };
        let sway = if free {
            [0.6 * easy, 0.0]
        } else if self.kit.shield.is_some() {
            [0.55 * easy, 0.5]
        } else {
            [0.45 * easy; 2]
        };
        // The edge leads the cut and otherwise looks at the foe.
        let lead = match self.act {
            Act::Cut(c) if !c.thrust => c.axis.cross(self.blade),
            Act::Wind { thrust: false, .. } => self
                .blade
                .cross(self.tilt() * Vec3::NEG_Z)
                .cross(self.blade),
            _ => Vec3::new(0.0, -0.35, -1.0),
        };
        let lead = (lead - self.blade * lead.dot(self.blade)).normalize_or(self.edge);
        self.edge = rotate_toward(self.edge, lead, 22.0 * dt);
        let off = if self.kit.shield.is_some() {
            Some(Vec3::Y)
        } else if self.kit.two_handed() {
            Some(self.blade)
        } else {
            self.rides().then(|| Vec3::new(0.5, 0.6, -0.3).normalize())
        };
        let up = self.base() - self.pos;
        let intent = Intent {
            pos: self.pos,
            vel: self.vel,
            yaw: self.yaw,
            pitch: self.pitch,
            hands: [hold + up, left + up],
            holds: [Some(self.blade), off],
            edge: Some(self.edge),
            elbow,
            slide,
            firm,
            length: self.kit.blade,
            twist: 0.0,
            sink,
            lean,
            kick,
            shift,
            fallen,
            ground: 0.0,
            air: None,
            sway,
            loose: [
                false,
                free && !self.rides() && !matches!(self.act, Act::Guard { .. }),
            ],
            play,
            ready,
            rising,
            seat: self.seat(),
        };
        self.body.update(&intent, dt);
        self.posed = true;
        if thrown {
            // The weapon stays in his fist and out of the ground, and he where he fell.
            let (j, f) = (&self.body.joints, &self.body.frames);
            let mut blade = f.grip[0];
            let room = 0.03 - j.hand[0].y;
            blade.y = blade.y.max(room / self.kit.blade);
            let back = self.turn().inverse();
            self.blade = (back * blade).normalize_or(Vec3::NEG_Z);
            self.hand = back * (j.hand[0] - self.pos);
            self.shield = back * (j.hand[1] - self.pos);
            if lying {
                self.pos = j.pelvis.with_y(0.0);
                self.vel = Vec3::ZERO;
            }
        }
        if !fallen {
            self.body.held = self.held();
        }
    }

    /// Lets his clothes follow him, `dt` since the last time. Only drawing needs it.
    pub fn dress(&mut self, dt: f32) {
        self.cloth.update(&self.body, self.seat(), 0.0, dt);
    }

    /// The figure's joints, as [`rig::palette`], in the world.
    pub fn palette(&self) -> Vec<glam::Mat4> {
        let held = match self.body.dropped() {
            Some(held) => held,
            None if self.bow_out && !matches!(self.act, Act::Thrown { .. }) => self.bow_held,
            None => self.held(),
        };
        rig::palette(&self.body, &held, &self.cloth, Vec3::ZERO)
    }

    /// Blade and shield as he holds them.
    fn held(&self) -> rig::Held {
        let (j, t) = (&self.body.joints, self.turn());
        rig::Held {
            dropped: false,
            weapon: Some(if matches!(self.act, Act::Thrown { .. }) {
                (j.hand[0], t * self.blade, t * self.edge)
            } else {
                (j.hand[0], self.body.point[0], self.body.edge)
            }),
            shield: self.kit.shield.map(|_| match self.act {
                // Strapped to the arm of a man who lies or rises.
                Act::Thrown { .. } => {
                    let q = self.body.frames.trunk;
                    (j.hand[1], q * Vec3::new(-0.45, 0.0, -0.9), q * Vec3::Y)
                }
                _ => (j.hand[1], t * self.shield_facing(), Vec3::Y),
            }),
            bow: None,
        }
    }

    /// Where the point will go if the slash is let go now, or what is left of one under way.
    pub fn path(&self) -> Vec<Vec3> {
        if matches!(self.act, Act::Draw { .. })
            && let Some((from, vel, _)) = self.aimed()
        {
            return (0..=20)
                .map(|k| {
                    let t = k as f32 * 0.035;
                    from + vel * t - Vec3::Y * 0.5 * GRAVITY * t * t
                })
                .collect();
        }
        let aim = self.tilt() * Vec3::NEG_Z;
        let (blade, axis, front, done) = match self.act {
            Act::Wind { thrust: false, .. } => {
                let blade = self.chamber(false).1;
                let axis = blade.cross(aim).normalize_or(Vec3::Y);
                (blade, axis, blade.angle_between(aim).max(0.3), 0.0)
            }
            Act::Cut(c) if !c.thrust => (self.blade, c.axis, c.front, c.swept),
            _ => return vec![],
        };
        let whole = front + FOLLOW;
        (0..=20)
            .map(|k| {
                let go = (whole - done).max(0.0) * k as f32 / 20.0;
                let blade = Quat::from_axis_angle(axis, go) * blade;
                let hand = self.fist(stage(done + go - front, front)).0;
                self.base() + self.turn() * (hand + blade * self.kit.blade)
            })
            .collect()
    }

    /// Everything of him and his horse a blade can bite.
    pub fn targets(&self) -> impl Iterator<Item = (Zone, Vec3, Vec3, f32)> {
        let horse = self.steed().map(Horse::volumes);
        self.volumes().into_iter().chain(
            horse
                .into_iter()
                .flatten()
                .map(|(a, b, r)| (Zone::Horse, a, b, r)),
        )
    }

    /// (zone, from, to, radius) of his own body.
    pub fn volumes(&self) -> [(Zone, Vec3, Vec3, f32); 10] {
        let j = &self.body.joints;
        [
            (
                Zone::Head,
                j.neck + (j.head - j.neck) * 0.6,
                j.head + Vec3::Y * 0.05,
                0.115,
            ),
            (Zone::Trunk, j.pelvis, j.neck - Vec3::Y * 0.07, 0.165),
            (Zone::Arm, j.shoulder[0], j.elbow[0], 0.055),
            (Zone::Arm, j.shoulder[1], j.elbow[1], 0.055),
            (Zone::Arm, j.elbow[0], j.hand[0], 0.05),
            (Zone::Arm, j.elbow[1], j.hand[1], 0.05),
            (Zone::Leg, j.hip[0], j.knee[0], 0.085),
            (Zone::Leg, j.hip[1], j.knee[1], 0.085),
            (Zone::Leg, j.knee[0], j.foot[0], 0.07),
            (Zone::Leg, j.knee[1], j.foot[1], 0.07),
        ]
    }
}

/// Closest approach of segments `a` and `b`: distance and the place along each.
pub fn nearest(a0: Vec3, a1: Vec3, b0: Vec3, b1: Vec3) -> (f32, f32, f32) {
    let (d1, d2, r) = (a1 - a0, b1 - b0, a0 - b0);
    let (a, e, f) = (d1.dot(d1).max(1e-9), d2.dot(d2).max(1e-9), d2.dot(r));
    let (b, c) = (d1.dot(d2), d1.dot(r));
    let denom = a * e - b * b;
    let mut s = if denom > 1e-9 {
        ((b * f - c * e) / denom).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let mut t = (b * s + f) / e;
    if !(0.0..=1.0).contains(&t) {
        t = t.clamp(0.0, 1.0);
        s = ((b * t - c) / a).clamp(0.0, 1.0);
    }
    ((a0 + d1 * s - b0 - d2 * t).length(), s, t)
}

enum Contact {
    Shield {
        who: usize,
        at: Vec3,
        s: f32,
    },
    Blade {
        who: usize,
        at: Vec3,
        s: f32,
    },
    Flesh {
        who: usize,
        at: Vec3,
        s: f32,
        zone: Zone,
    },
}

/// A blow aimed at someone.
#[derive(Clone, Copy, Debug)]
pub struct Threat {
    pub who: usize,
    /// Where it comes from in the defender's view; the middle for a thrust.
    pub side: Vec2,
    /// Whether it is already on its way.
    pub loose: bool,
}

pub struct Ring {
    pub fighters: Vec<Fighter>,
    pub tuning: Tuning,
    pub events: Vec<Event>,
    pub time: f32,
    /// Seconds after which the fallen stand up again at their place; none leaves them.
    pub revive: Option<f32>,
    /// Half the ring's width, metres.
    pub half: f32,
    pub arrows: Vec<Arrow>,
    seed: u32,
    ticks: usize,
}

impl Ring {
    pub fn new(fighters: Vec<Fighter>, tuning: Tuning) -> Self {
        let mut r = Self {
            fighters,
            tuning,
            events: vec![],
            time: 0.0,
            revive: Some(2.2),
            half: 9.0,
            arrows: vec![],
            seed: 0x2545_F491,
            ticks: 0,
        };
        for f in &mut r.fighters {
            f.pose(TICK);
        }
        r
    }

    /// The foe `i` is fighting, or the nearest there is.
    pub fn foe(&self, i: usize) -> Option<usize> {
        let me = &self.fighters[i];
        let hostile = |j: usize| self.fighters[j].team != me.team && self.fighters[j].alive();
        me.target.filter(|&j| hostile(j)).or_else(|| {
            (0..self.fighters.len())
                .filter(|&j| hostile(j))
                .min_by(|&a, &b| {
                    let d = |k: usize| self.fighters[k].pos.distance_squared(me.pos);
                    d(a).total_cmp(&d(b))
                })
        })
    }

    /// Everyone chooses whom to fight: someone near, not already beset by others, and whoever
    /// is striking at him before anyone else. A player's foe is the one he looks at.
    fn pick_foes(&mut self) {
        let n = self.fighters.len();
        let mut beset = vec![0.0f32; n];
        for f in self.fighters.iter().filter(|f| f.alive() && !f.bow_out) {
            if let Some(j) = f.target {
                beset[j] += 1.0;
            }
        }
        for i in 0..n {
            let me = &self.fighters[i];
            let gone = me.target.is_none_or(|j| !self.fighters[j].alive());
            if !me.alive() || n > 12 && !(i + self.ticks).is_multiple_of(8) && !gone {
                continue;
            }
            let archer = me.bow_out;
            let ahead = me.steed().map(Horse::forward);
            let player = me.mind.mode == Mode::Player;
            let striking = self.threat(i).filter(|t| t.loose).map(|t| t.who);
            let score = |j: usize| {
                let to = self.fighters[j].pos - me.pos;
                let turn = wrap((-to.x).atan2(-to.z) - me.yaw).abs();
                if player {
                    return to.length() + 1.6 * turn - 0.3 * f32::from(me.target == Some(j));
                }
                let mine = f32::from(me.target == Some(j));
                let foe = &self.fighters[j];
                if let (Some(ahead), false) = (ahead, archer) {
                    // Someone in front, best an archer or one in the open, never onto spears.
                    let far = to.length();
                    let off = 1.0 - ahead.dot(to) / far.max(0.1);
                    let spear = foe.kit.grip == Grip::Pole
                        && !foe.rides()
                        && foe.forward().dot(to) < -0.3 * far;
                    return far + 9.0 * off + 5.0 * (beset[j] - mine) - 6.0 * mine
                        + 14.0 * f32::from(spear)
                        - 5.0 * f32::from(foe.bow_out && !foe.rides())
                        - 8.0 * f32::from(foe.rides());
                }
                // Afoot nobody chases a horse.
                let gallops = foe.rides() && ahead.is_none() && to.length() > 4.0;
                if archer {
                    // Someone not yet hand to hand with a friend, near, and in the open.
                    let busy = beset[j].min(2.0) * 9.0;
                    let big = 5.0 * f32::from(foe.rides());
                    return to.length() - 2.0 * mine + busy - big;
                }
                to.length() * if gallops { 1.8 } else { 1.0 } + 0.35 * turn + 1.3 * (beset[j] - mine)
                    - 1.1 * mine
                    - 2.5 * f32::from(striking == Some(j))
                    // Archers left to themselves are worth running down.
                    - 5.0 * f32::from(self.fighters[j].bow_out && beset[j] - mine < 1.0)
            };
            // In the middle of a blow there is no choosing.
            let bound = matches!(me.act, Act::Cut(_) | Act::Wind { .. } | Act::Couch { .. })
                && me.target.is_some_and(|j| self.fighters[j].alive());
            if bound {
                continue;
            }
            let best = (0..n)
                .filter(|&j| self.fighters[j].team != me.team && self.fighters[j].alive())
                .min_by(|&a, &b| score(a).total_cmp(&score(b)));
            let old = self.fighters[i].target;
            if best != old {
                if let Some(j) = old {
                    beset[j] -= 1.0;
                }
                if let Some(j) = best {
                    beset[j] += 1.0;
                }
                self.fighters[i].target = best;
            }
        }
    }

    /// How many others stand closer to `i`'s foe with the same mind.
    pub fn queue(&self, i: usize) -> usize {
        let me = &self.fighters[i];
        let Some(j) = me.target else { return 0 };
        let at = self.fighters[j].pos;
        let near = at.distance(me.pos);
        self.fighters
            .iter()
            .enumerate()
            .filter(|(k, f)| {
                *k != i
                    && f.alive()
                    && f.target == Some(j)
                    && f.mind.mode != Mode::Player
                    && !f.bow_out
                    && f.pos.distance(at) + 0.01 * *k as f32 <= near + 0.01 * i as f32
            })
            .count()
    }

    /// The only side left standing.
    pub fn winner(&self) -> Option<usize> {
        let mut alive = self.fighters.iter().filter(|f| f.alive());
        let team = alive.next()?.team;
        alive.all(|f| f.team == team).then_some(team)
    }

    /// How far a player's view should turn this tick to keep facing the foe while the mouse is
    /// on the weapon: (yaw, pitch).
    pub fn facing_help(&self, i: usize, dt: f32) -> (f32, f32) {
        let me = &self.fighters[i];
        let Some(foe) = self.foe(i).map(|j| &self.fighters[j]) else {
            return (0.0, 0.0);
        };
        let to = foe.body.joints.chest - (me.base() + Vec3::Y * 1.38);
        let flat = Vec2::new(to.x, to.z).length();
        if !me.busy() || flat > 5.0 {
            return (0.0, 0.0);
        }
        let yaw = wrap((-to.x).atan2(-to.z) - me.yaw);
        if yaw.abs() > 1.7 {
            return (0.0, 0.0);
        }
        let pitch = (to.y / flat.max(0.5)).atan() - me.pitch;
        let k = (1.0 - (-14.0 * self.tuning.face_assist * dt).exp()) * self.tuning.face_assist;
        (yaw * k, pitch * k * 0.5)
    }

    /// Advances by [`TICK`]. Fighters with a mind of their own overwrite their controls.
    pub fn tick(&mut self) {
        let dt = TICK;
        self.time += dt;
        self.ticks += 1;
        self.pick_foes();
        for i in 0..self.fighters.len() {
            if let Some(c) = mind::think(self, i, dt) {
                self.fighters[i].controls = c;
            }
        }
        if self.tuning.guard_assist > 0.0 {
            for i in 0..self.fighters.len() {
                self.help_guard(i, dt);
            }
        }
        let tune = self.tuning.clone();
        let half = self.half;
        for i in 0..self.fighters.len() {
            self.fighters[i].levelled = self.fighters[i].braced() && self.charged(i).is_some();
            let foe = self.foe(i).map(|j| self.fighters[j].pos);
            let f = &mut self.fighters[i];
            if !f.alive() {
                f.controls = Controls {
                    yaw: f.yaw,
                    ..Controls::default()
                };
            }
            f.yaw = f.turn_in_saddle(f.controls.yaw);
            f.pitch = f.controls.pitch.clamp(-1.2, 1.2);
            let was_cut = matches!(f.act, Act::Cut(_));
            f.wield(i, &tune, dt, &mut self.events);
            if !was_cut
                && matches!(f.act, Act::Cut(_))
                && let Some(foe) = foe
                && !f.rides()
            {
                // Step into a foe just out of reach.
                let gap = (foe - f.pos).length() - (f.reach() - 0.25);
                if gap > -0.3 && gap < 1.3 && f.controls.movement.y > -0.1 {
                    f.vel += (foe - f.pos).normalize_or_zero()
                        * (1.2 + gap).clamp(0.0, 2.4)
                        * tune.lunge;
                }
            }
            if let Some((from, vel, bow, spread)) = f.loosed() {
                let team = f.team;
                self.loose(i, team, from, vel, bow, spread);
            }
            self.fighters[i].walk(&tune, half, dt);
        }
        self.part();
        for f in &mut self.fighters {
            f.pose(dt);
            f.place();
        }
        for i in 0..self.fighters.len() {
            self.kick(i);
            self.strike(i, dt);
            self.tilt_at(i, dt);
        }
        self.run_down();
        self.fly(dt);
        if let Some(wait) = self.revive {
            for f in &mut self.fighters {
                if matches!(f.act, Act::Dead { t, .. } if t > wait) {
                    let mind = f.mind.clone();
                    let (kit, rode) = (f.kit, f.horse.is_some());
                    *f = Fighter::new(kit, f.team, f.home, f.yaw, mind);
                    if rode {
                        *f = f.clone().mounted();
                    }
                    f.pose(dt);
                }
            }
        }
    }

    fn normal(&mut self) -> f32 {
        let mut roll = || {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 17;
            self.seed ^= self.seed << 5;
            (self.seed >> 8) as f32 / (1u32 << 24) as f32
        };
        (0..6).map(|_| roll()).sum::<f32>() * 1.414 - 4.243
    }

    fn loose(&mut self, by: usize, team: usize, pos: Vec3, vel: Vec3, bow: Bow, spread: f32) {
        let side = vel.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = side.cross(vel).normalize_or(Vec3::Y);
        let off = (side * self.normal() + up * self.normal()) * spread * vel.length();
        self.arrows.push(Arrow {
            pos,
            vel: vel + off,
            by,
            team,
            damage: bow.damage,
            full: bow.speed,
            crossbow: bow.crossbow,
            age: 0.0,
        });
        self.events.push(Event::Shot {
            who: by,
            crossbow: bow.crossbow,
        });
    }

    /// Arrows stop in the first man, shield or the ground, whoever's side he is on.
    fn fly(&mut self, dt: f32) {
        let mut flying = std::mem::take(&mut self.arrows);
        let friendly = self.tuning.friendly > 0.5;
        flying.retain_mut(|a| {
            let from = a.pos;
            a.vel.y -= GRAVITY * dt;
            a.vel *= 1.0 - 0.06 * dt;
            a.pos += a.vel * dt;
            a.age += dt;
            let way = a.vel.normalize_or(Vec3::NEG_Y);
            let mut first: Option<(f32, usize, Option<Zone>, Vec3)> = None;
            for (j, v) in self.fighters.iter().enumerate() {
                if (v.team == a.team && (!friendly || j == a.by))
                    || !v.alive()
                    || nearest(from, a.pos, v.pos, v.base() + Vec3::Y * 1.8).0
                        > if v.rides() { 1.9 } else { 1.1 }
                {
                    continue;
                }
                let facing = v.turn() * v.shield_facing();
                // Held up against arrows a man gathers himself behind it.
                let raised = matches!(v.act, Act::Guard { .. });
                if let Some(r) = v
                    .shield_cover()
                    .map(|r| r * if raised { 1.35 } else { 1.0 })
                    && facing.dot(way) < -0.15
                {
                    let (d0, d1) = (
                        (from - v.arms[2]).dot(facing),
                        (a.pos - v.arms[2]).dot(facing),
                    );
                    if d0 >= -0.02 && d1 < 0.04 {
                        let u = (d0 / (d0 - d1).max(1e-4)).clamp(0.0, 1.0);
                        let at = from.lerp(a.pos, u);
                        if (at - v.arms[2]).length() < r && first.is_none_or(|f| u < f.0) {
                            first = Some((u, j, None, at));
                        }
                    }
                }
                for (zone, p, q, r) in v.targets() {
                    let (d, u, _) = nearest(from, a.pos, p, q);
                    if d < r + 0.015 && first.is_none_or(|f| u < f.0) {
                        first = Some((u, j, Some(zone), from.lerp(a.pos, u)));
                    }
                }
            }
            match first {
                Some((_, j, None, at)) => {
                    let power = (a.vel.length() / a.full).min(1.0) * a.damage / 30.0;
                    self.fighters[j].spend(5.0 * power);
                    self.fighters[j].body.struck(at, way * 0.35 * power);
                    self.events.push(Event::Stuck {
                        at,
                        way,
                        on: Some(j),
                    });
                    false
                }
                Some((_, j, Some(zone), at)) => {
                    let factor = match zone {
                        Zone::Head => 1.7,
                        Zone::Trunk => 1.0,
                        Zone::Leg => 0.7,
                        Zone::Arm => 0.55,
                        Zone::Horse => 0.6,
                    };
                    let force = (a.vel.length() / a.full).clamp(0.2, 1.0).powf(1.3);
                    let damage = a.damage * force * factor * self.tuning.arrows;
                    self.wound(a.by, j, at, a.vel, damage, zone, true, true);
                    false
                }
                None if a.pos.y <= 0.0 => {
                    let at = from.lerp(a.pos, from.y / (from.y - a.pos.y).max(1e-4));
                    self.events.push(Event::Stuck { at, way, on: None });
                    false
                }
                None => a.age < 6.0,
            }
        });
        self.arrows = flying;
    }

    /// Whether nobody of his own side stands where `i` would shoot to hit `j`.
    pub fn clear_shot(&self, i: usize, j: usize) -> bool {
        let (me, foe) = (&self.fighters[i], &self.fighters[j]);
        let from = me.base() + Vec3::Y * SIGHT;
        let to = foe.body.joints.chest;
        self.fighters.iter().enumerate().all(|(k, f)| {
            k == i || f.team != me.team || !f.alive() || {
                let (d, u, _) = nearest(from, to, f.pos + Vec3::Y * 0.4, f.base() + Vec3::Y * 1.75);
                // The nearer the friend is to the foe, the more a stray may miss by.
                d > 0.3 + 0.35 * u
            }
        })
    }

    /// Whether arrows are about to come down on `i`.
    pub fn under_fire(&self, i: usize) -> bool {
        let me = &self.fighters[i];
        let chest = me.base() + Vec3::Y * 1.2;
        self.arrows.iter().any(|a| {
            let to = chest - a.pos;
            let t = to.dot(a.vel) / a.vel.length_squared().max(1.0);
            a.team != me.team
                && (0.0..0.6).contains(&t)
                && (to - a.vel * t + Vec3::Y * 0.5 * GRAVITY * t * t).length() < 1.0
        })
    }

    /// Kills the horse under a man, for trying how he falls.
    pub fn kill_horse(&mut self, i: usize, by: usize, at: Vec3, push: Vec3) {
        self.wound(by, i, at, push, 1e3, Zone::Horse, true, false);
    }

    /// Strikes a man dead, for trying how he falls.
    pub fn slay(&mut self, i: usize, at: Vec3, push: Vec3) {
        let f = &mut self.fighters[i];
        f.health = 0.0;
        f.body.struck(at, push);
        let fall = push.normalize_or(Vec3::X);
        f.act = Act::Dead { t: 0.0, fall };
        f.unhorse();
    }

    /// Bodies keep out of each other.
    fn part(&mut self) {
        for i in 0..self.fighters.len() {
            for j in 0..i {
                let lies =
                    |f: &Fighter| !f.alive() || matches!(f.act, Act::Thrown { t } if t < LIES);
                if lies(&self.fighters[i]) || lies(&self.fighters[j]) {
                    continue;
                }
                let d = self.fighters[i].pos - self.fighters[j].pos;
                if d.length_squared() < 9.0 {
                    self.shove(i, j);
                }
            }
        }
    }

    /// Turns a guard toward the blow coming at it, as much as the tuning helps.
    fn help_guard(&mut self, i: usize, dt: f32) {
        if !matches!(self.fighters[i].act, Act::Guard { .. }) {
            return;
        }
        if let Some(Threat { side, .. }) = self.threat(i) {
            let f = &mut self.fighters[i];
            let k = 1.0 - (-14.0 * self.tuning.guard_assist * dt).exp();
            f.dial = f.dial.lerp(side, k).clamp_length_max(1.0);
        }
    }

    /// The blow winding up or coming at `i` that is nearest to landing.
    pub fn threat(&self, i: usize) -> Option<Threat> {
        let me = &self.fighters[i];
        let mut best: Option<(f32, Threat)> = None;
        for (who, f) in self.fighters.iter().enumerate() {
            if let (Act::Couch { .. }, Some(h)) = (f.act, f.steed()) {
                // A lance coming: over the shield's middle, and sooner than it looks.
                let to = me.pos - f.pos;
                let d = to.length();
                let eta = (d - f.kit.blade) / h.speed.max(1.0);
                if f.team != me.team
                    && eta < 1.1
                    && f.arms[1].distance(f.arms[0]) > 0.0
                    && (f.arms[1] - f.arms[0]).normalize().dot(to) > 0.93 * d
                {
                    let loose = eta < 0.35;
                    let near = d - if loose { 4.0 } else { 0.0 };
                    if best.is_none_or(|b| near < b.0) {
                        let side = Vec2::ZERO;
                        best = Some((near, Threat { who, side, loose }));
                    }
                }
                continue;
            }
            let loose = match f.act {
                Act::Cut(c) if c.thrust || c.swept < c.front + 0.35 => true,
                Act::Wind { .. } => false,
                _ => continue,
            };
            let to = me.pos - f.pos;
            let d = to.length();
            if f.team == me.team || d > f.reach() + 1.4 || f.forward().dot(to) < 0.5 * d {
                continue;
            }
            let thrust = matches!(
                f.act,
                Act::Wind { thrust: true, .. } | Act::Cut(Cut { thrust: true, .. })
            );
            let side = if thrust {
                Vec2::ZERO
            } else {
                // Where the point is now, seen from the defender's chest.
                let at = f.arms[1].lerp(f.arms[0], 0.35) - (me.base() + Vec3::Y * 1.3);
                let local = me.turn().inverse() * at;
                let seen = Vec2::new(local.x, local.y).normalize_or_zero();
                let mirrored = Vec2::new(-f.side.x, f.side.y);
                if loose {
                    seen.lerp(mirrored, 0.35)
                } else {
                    mirrored
                }
            };
            // One on its way counts before one still held back.
            let near = d - if loose { 2.0 } else { 0.0 };
            if best.is_none_or(|b| near < b.0) {
                best = Some((near, Threat { who, side, loose }));
            }
        }
        best.map(|b| b.1)
    }

    fn kick(&mut self, i: usize) {
        let Act::Kick { t, done: false } = self.fighters[i].act else {
            return;
        };
        if t < 0.2 {
            return;
        }
        self.fighters[i].act = Act::Kick { t, done: true };
        let (pos, fwd, team) = {
            let f = &self.fighters[i];
            (f.pos, f.forward(), f.team)
        };
        let hit = (0..self.fighters.len()).find(|&j| {
            let v = &self.fighters[j];
            let d = v.pos - pos;
            v.team != team && v.alive() && d.length() < 1.35 && fwd.dot(d.normalize_or_zero()) > 0.7
        });
        if let Some(j) = hit {
            let v = &mut self.fighters[j];
            let guarding = matches!(v.act, Act::Guard { .. });
            v.vel += fwd * 3.2;
            v.body.jolt(fwd * 1.6);
            v.spend(if guarding { 28.0 } else { 12.0 });
            if !matches!(v.act, Act::Thrown { .. }) {
                v.act = Act::Stagger {
                    t: 0.0,
                    dur: if guarding { 0.85 } else { 0.45 },
                };
            }
            let at = v.pos + Vec3::Y * 0.95;
            self.events.push(Event::Kick { by: i, who: j, at });
        }
    }

    /// Sweeps `i`'s weapon through this tick and settles the first thing it meets.
    fn strike(&mut self, i: usize, dt: f32) {
        let me = &self.fighters[i];
        let Act::Cut(cut) = me.act else { return };
        if !cut.thrust && cut.swept < 0.35 {
            return;
        }
        if cut.thrust && !(0.15..1.0).contains(&cut.swept) {
            return;
        }
        let [h0, p0, _] = me.arms_before;
        let [h1, p1, _] = me.arms;
        let mut found = None;
        for k in 1..=SUBSTEPS {
            let u = k as f32 / SUBSTEPS as f32;
            let (h, p) = (h0.lerp(h1, u), p0.lerp(p1, u));
            found = self.meet(i, &cut, h, p);
            if found.is_some() {
                break;
            }
        }
        let Some(contact) = found else { return };
        let speed_at = |s: f32| (h1.lerp(p1, s) - h0.lerp(p0, s)) / dt;
        let kit = me.kit;
        // Full force is a sword's edge at speed: about 12 m/s near the point.
        let force = |v: f32| {
            if cut.thrust {
                (v / 5.0).clamp(0.0, 1.5)
            } else {
                (v / 12.0).clamp(0.0, 1.6)
            }
        };
        match contact {
            Contact::Shield { who, at, s } | Contact::Blade { who, at, s } => {
                let shield = matches!(contact, Contact::Shield { .. });
                let v = speed_at(s);
                let power = force(v.length()) * kit.weight * (1.0 + 0.6 * cut.charge);
                self.stopped(i, who, at, shield, v, power);
            }
            Contact::Flesh { who, at, s, zone } => {
                let v = speed_at(s) - self.fighters[who].vel;
                let edge = s >= kit.edge_from;
                let base = if cut.thrust { kit.thrust } else { kit.cut };
                let zone_factor = match zone {
                    Zone::Head => 1.7,
                    Zone::Trunk => 1.0,
                    Zone::Leg => 0.75,
                    Zone::Arm => 0.65,
                    Zone::Horse => 0.7,
                };
                // A horse running into the blade does not cut itself in two.
                let most = if zone == Zone::Horse { 1.0 } else { 9.0 };
                let damage = base
                    * force(v.length()).min(most).powf(1.4)
                    * (0.9 + self.tuning.charge * cut.charge)
                    * if edge { 1.0 } else { 0.3 }
                    * zone_factor
                    * self.tuning.damage;
                if let Act::Cut(c) = &mut self.fighters[i].act {
                    c.struck |= 1 << who;
                    c.bite *= if cut.thrust { 0.8 } else { 0.55 };
                }
                self.wound(i, who, at, v, damage, zone, edge, false);
            }
        }
    }

    fn meet(&self, i: usize, cut: &Cut, h: Vec3, p: Vec3) -> Option<Contact> {
        let me = &self.fighters[i];
        let size = self.tuning.guard_size;
        let foes = || {
            self.fighters.iter().enumerate().filter(move |(j, v)| {
                v.team != me.team
                    && v.alive()
                    && cut.struck & (1 << j) == 0
                    && v.pos.distance(me.pos) < me.reach() + if v.rides() { 2.6 } else { 1.5 }
            })
        };
        for (who, v) in foes() {
            let facing = v.turn() * v.shield_facing();
            // From the front; coming round behind it a blade meets no wood.
            let front = (me.pos - v.arms[2]).dot(facing) > 0.0;
            if let Some(r) = v.shield_cover().filter(|_| front) {
                for k in 0..=12 {
                    let s = 0.16 + 0.84 * k as f32 / 12.0;
                    let at = h.lerp(p, s);
                    let off = at - v.arms[2];
                    let depth = off.dot(facing);
                    if (-0.1..0.05 + size).contains(&depth) && (off - facing * depth).length() < r {
                        return Some(Contact::Shield { who, at, s });
                    }
                }
            }
            let crossing = match v.act {
                Act::Guard { .. } => v.kit.shield.is_none(),
                Act::Cut(c) => c.swept > 0.35,
                _ => false,
            };
            if crossing {
                let (d, s, t) = nearest(h, p, v.butt_end(), v.arms[1]);
                let wide = if cut.thrust { 1.35 } else { 1.0 };
                if d < 0.02 + size * wide && s > 0.08 {
                    return Some(Contact::Blade {
                        who,
                        at: v.butt_end().lerp(v.arms[1], t),
                        s,
                    });
                }
            }
        }
        for (who, v) in foes() {
            let from = if cut.thrust {
                h.lerp(p, 0.7)
            } else {
                h.lerp(p, 0.06)
            };
            let mut best: Option<(f32, f32, Zone)> = None;
            for (zone, a, b, r) in v.targets() {
                let (d, s, _) = nearest(from, p, a, b);
                if d < r && best.is_none_or(|x| d - r < x.0) {
                    best = Some((d - r, s, zone));
                }
            }
            if let Some((_, s, zone)) = best {
                let at = from.lerp(p, s);
                let s = (at - h).length() / me.kit.blade;
                return Some(Contact::Flesh { who, at, s, zone });
            }
        }
        None
    }

    /// Steel or shield in the way.
    fn stopped(&mut self, i: usize, j: usize, at: Vec3, shield: bool, v: Vec3, power: f32) {
        let push = (self.fighters[j].pos - self.fighters[i].pos)
            .with_y(0.0)
            .normalize_or_zero();
        let guard = &self.fighters[j];
        let Act::Guard { t, fresh } = guard.act else {
            if shield {
                // A shield merely carried still stops what runs into it.
                self.fighters[j].spend(power * 14.0 * self.tuning.block_cost);
                self.rebound(i, 0.45, false);
                self.events.push(Event::Block {
                    by: i,
                    who: j,
                    at,
                    shield,
                    cost: power * 14.0,
                });
            } else {
                // Two blows meeting: the harder one carries on in the other's opening.
                self.rebound(i, 0.3, true);
                self.rebound(j, 0.3, true);
                self.fighters[i].body.jolt(-push * 0.6);
                self.fighters[j].body.jolt(push * 0.6);
                self.events.push(Event::Clash { by: i, who: j, at });
            }
            return;
        };
        let k = if shield { 2 } else { 1 };
        let moved = (guard.arms[k] - guard.arms_before[k]) / TICK - guard.vel;
        let swept = moved.length() > self.tuning.sweep_parry
            && t > self.tuning.parry_window
            && moved.dot(v) < 0.4 * moved.length() * v.length();
        // A shield is slower to turn a blow than a blade.
        let window = self.tuning.parry_window * if shield { 0.55 } else { 1.0 };
        if (fresh && t <= window) || swept {
            let open = self.tuning.parry_opening;
            self.rebound(i, open, false);
            self.fighters[i].act = Act::Stagger { t: 0.0, dur: open };
            self.fighters[i].spend(12.0);
            self.fighters[i].body.jolt(-push * 1.3);
            let d = &mut self.fighters[j];
            d.riposte = open;
            d.stamina = (d.stamina + 10.0).min(STAMINA);
            self.events.push(Event::Parry {
                by: i,
                who: j,
                at,
                swept,
            });
            return;
        }
        let cost = power
            * if shield {
                20.0 * self.fighters[i].kit.splits
            } else {
                18.0
            }
            * self.tuning.block_cost;
        self.rebound(i, 0.42, false);
        let d = &mut self.fighters[j];
        d.vel += push * 1.1 * power;
        d.body.jolt(push * 0.9 * power);
        // The blow drives the guard aside.
        let local = d.turn().inverse() * v.normalize_or_zero();
        if shield {
            d.shield += local * 0.07 * power;
        } else {
            d.hand += local * 0.09 * power;
        }
        if d.stamina <= cost {
            d.spend(cost);
            d.act = Act::Stagger { t: 0.0, dur: 0.9 };
            self.events.push(Event::GuardBroken { who: j });
        } else {
            d.spend(cost);
        }
        self.events.push(Event::Block {
            by: i,
            who: j,
            at,
            shield,
            cost,
        });
    }

    /// The striker's weapon thrown back the way it came.
    fn rebound(&mut self, i: usize, dur: f32, chain: bool) {
        let f = &mut self.fighters[i];
        if let Act::Cut(c) = f.act {
            if c.thrust {
                f.hand += Vec3::new(0.05, 0.0, 0.16);
            } else {
                f.blade = Quat::from_axis_angle(c.axis, -0.3) * f.blade;
            }
        }
        f.act = Act::Recover { t: 0.0, dur, chain };
    }

    #[allow(clippy::too_many_arguments)]
    fn wound(
        &mut self,
        i: usize,
        j: usize,
        at: Vec3,
        v: Vec3,
        damage: f32,
        zone: Zone,
        edge: bool,
        shot: bool,
    ) {
        if zone == Zone::Horse {
            return self.wound_horse(i, j, at, v, damage);
        }
        let way = v.normalize_or(Vec3::X);
        let stuns = if shot {
            0.7
        } else {
            self.fighters[i].kit.stuns
        };
        let d = &mut self.fighters[j];
        d.health -= damage;
        let shove = damage / 34.0;
        if !d.rides() {
            d.vel += way.with_y(0.0) * 1.5 * shove.min(1.6);
        }
        d.body.struck(at, way * 1.7 * shove.min(1.8));
        // A blow already well on its way is not taken back: both land.
        let committed =
            matches!(d.act, Act::Cut(c) if c.swept > c.front * 0.55 || c.thrust && c.swept > 0.5);
        // Nor does one stand a man up who is down or getting to his feet.
        let down = matches!(d.act, Act::Thrown { .. });
        if damage > 7.0 && !committed && !down {
            let steady = if d.steady > 0.0 { 0.45 } else { 1.0 };
            let dur = (0.17 + damage / 170.0) * self.tuning.stagger * steady * stuns;
            if dur > 0.02 {
                d.steady = dur + 0.7;
                d.act = Act::Stagger { t: 0.0, dur };
            }
        }
        let dead = d.health <= 0.0;
        if dead {
            d.health = 0.0;
            let fall = (way.with_y(0.0) + d.vel.with_y(0.0) * 0.2).normalize_or(Vec3::X);
            d.act = Act::Dead { t: 0.0, fall };
            d.unhorse();
        }
        self.events.push(Event::Hit {
            by: i,
            who: j,
            at,
            way,
            damage,
            zone,
            speed: v.length(),
            edge,
            shot,
        });
        if dead {
            self.events.push(Event::Death { who: j, by: i });
        }
    }
}

#[cfg(test)]
mod tests;
