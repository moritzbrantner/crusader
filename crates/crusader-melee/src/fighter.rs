//! One man in the ring: his kit, his hands on the weapon, and his feet.

use crate::arms::{Grip, Kit};
use crate::body::Body;
use crate::solid::Board;
use crate::strokes::{self, Haft, STABS, STROKES, Stroke};
use crate::{
    Act, Controls, Cut, Event, GRAVITY, HEALTH, Horse, Mind, STAMINA, Tuning, cloth, puppet, rig,
    rotate_toward, smooth,
};
use glam::{Quat, Vec2, Vec3};

/// The fastest a hand moves between blows, metres a second.
const HASTE: f32 = 6.0;
/// How long a man knocked down lies, and how long he takes to be up again.
pub(crate) const LIES: f32 = 0.95;
pub(crate) const RISES: f32 = 1.25;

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
    /// Which of [`strokes::STABS`] a stab is.
    pub stab: usize,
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
    pub(crate) steady: f32,
    /// Strike pressed while the hands were busy.
    pub(crate) pressed: f32,
    pressed_thrust: bool,
    pub(crate) was: Controls,
    pub body: Body,
    pub cloth: cloth::Cloth,
    /// The bow is in hand rather than the blade.
    pub bow_out: bool,
    pub loaded: bool,
    pub ammo: u32,
    pub(crate) puppet: puppet::Puppet,
    pub(crate) bow_held: rig::Held,
    /// Hilt, point and shield centre in the world, now and a tick ago.
    pub arms: [Vec3; 3],
    pub arms_before: [Vec3; 3],
    pub mind: Mind,
    /// How far his shoulder is from where it mostly is.
    pub(crate) reel: Vec3,
    /// His body stands somewhere.
    pub(crate) posed: bool,
    /// The blow he is recovering from was a thrust, or a cut.
    pub(crate) struck_out: Option<bool>,
    /// The foe being fought, by index.
    pub target: Option<usize>,
    pub controls: Controls,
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
            stab: 0,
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
    pub(crate) fn tilt(&self) -> Quat {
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
    pub(crate) fn socket(&self) -> Vec3 {
        let at = if self.kit.two_handed() {
            Vec3::new(0.07, 1.34, -0.03)
        } else {
            Vec3::new(0.17, 1.38, 0.0)
        };
        at + self.reel
    }

    pub(crate) fn rest_pose(&self) -> (Vec3, Vec3) {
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
    pub(crate) fn butt_end(&self) -> Vec3 {
        self.arms[0] - (self.arms[1] - self.arms[0]) / self.kit.blade * self.kit.butt
    }

    /// Hand and blade drawn back to strike from the dial's side.
    fn chamber(&self, thrust: bool) -> (Vec3, Vec3) {
        if thrust {
            let (hand, blade, _) = self.thrust(0.0);
            return (hand, blade);
        }
        let blade = self.tilt() * strokes::blade(self.stroke().back(self.kit.way), self.side);
        (self.fist(0.0).0, blade)
    }

    fn stroke(&self) -> &'static Stroke {
        &STROKES[self.kind]
    }

    /// Where the fist of the stroke he makes is and the way his elbow points, at this stage of it:
    /// 0 drawn back, 1 at the crosshair, 2 followed through.
    pub(crate) fn fist(&self, stage: f32) -> (Vec3, Vec3) {
        let (fist, elbow) = self.stroke().held(stage, self.side, self.haft());
        (self.tilted(fist), self.tilt() * elbow)
    }

    fn haft(&self) -> Haft {
        Haft {
            length: self.kit.blade,
            two_handed: self.kit.two_handed(),
            pole: self.kit.grip == Grip::Pole,
            riding: self.rides(),
            // His shield arm drops out of the way of a backhand.
            shielded: false,
            way: self.kit.way,
        }
    }

    /// Where a hand goes that would be here if he looked straight ahead.
    fn tilted(&self, fist: Vec3) -> Vec3 {
        let from = Vec3::new(0.13, 1.38, 0.0);
        from + self.tilt() * (fist - from) + self.reel
    }

    /// Fist, blade and elbow of the stab he makes when it is `out` so far, 0..1.
    pub(crate) fn thrust(&self, out: f32) -> (Vec3, Vec3, Vec3) {
        let (fist, blade, elbow) = STABS[self.stab].at(out, self.haft());
        let tilt = self.tilt();
        (self.tilted(fist), tilt * blade, tilt * elbow)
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
            Act::Wind { thrust: false, .. } | Act::Cut(Cut { thrust: false, .. })
                if self.kind == strokes::LEVEL_BACKHAND =>
            {
                Vec3::new(-0.42, 0.84, -0.1)
            }
            Act::Wind { .. } | Act::Cut(_) => Vec3::new(-0.42, 1.2, -0.19),
            Act::Stagger { .. } | Act::Kick { .. } => Vec3::new(-0.44, 0.98, -0.1),
            _ => Vec3::new(-0.27, 1.12, -0.26),
        }
    }

    /// How far round its middle the shield covers: what is seen is what stops a blow. Only a
    /// man on the ground has it nowhere useful.
    pub(crate) fn shield_cover(&self) -> Option<f32> {
        self.kit
            .shield
            .filter(|_| !matches!(self.act, Act::Thrown { .. } | Act::Dead { .. }))
    }

    /// Whether the way from `a` to `b` goes in through the front of his shield, its size times
    /// `large`.
    pub(crate) fn covered(&self, a: Vec3, b: Vec3, large: f32) -> bool {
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

    /// The way the shield faces, local: as his arm holds it.
    pub fn shield_facing(&self) -> Vec3 {
        if self.posed && self.kit.shield.is_some() && !self.bow_out {
            self.turn().inverse() * self.body.board().1
        } else {
            self.facing()
        }
    }

    /// The shield on his arm: the first side is dressed with kites, the other with round ones.
    pub fn board(&self) -> Option<Board> {
        let r = self.kit.shield?;
        Some(if self.team.is_multiple_of(2) {
            Board::Kite
        } else {
            Board::Round(r)
        })
    }

    /// The way he means it to face.
    pub(crate) fn facing(&self) -> Vec3 {
        let ahead = if self.shield.z > -0.2 { -0.55 } else { -1.0 };
        Vec3::new(self.shield.x * 1.5, (self.shield.y - 1.2) * 0.6, ahead).normalize()
    }

    pub(crate) fn place(&mut self) {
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

    pub(crate) fn spend(&mut self, amount: f32) {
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
        // Pulled up, a stab comes down over the shoulder.
        self.stab = usize::from(self.flick.y > 0.12 && self.flick.y > self.flick.x.abs());
        self.dial = self.side;
        self.pressed = 0.0;
        self.act = Act::Wind {
            t: 0.0,
            held: 0.0,
            thrust,
        };
    }

    /// Hands, weapon and stamina for one tick.
    pub(crate) fn wield(&mut self, i: usize, tune: &Tuning, dt: f32, events: &mut Vec<Event>) {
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
                let thrust = self.pressed_thrust || kit.only_stabs();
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
                if kit.only_stabs() {
                    // Held up it goes over the shoulder.
                    self.stab = usize::from(self.dial.length() > 0.2 && self.side.y > 0.86);
                }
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
                if there && held < full && held + dt >= full && (!thrust || kit.only_stabs()) {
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
                let holding = if kit.only_stabs() {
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
                        aside: Vec2::ZERO,
                        drive: 0.0,
                        charge: if thrust && !kit.only_stabs() {
                            0.0
                        } else {
                            (held / full).min(1.0)
                        },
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
    pub(crate) fn leap(&mut self) {
        let c = self.controls;
        self.spend(16.0);
        let way = if c.movement.length() > 0.2 {
            self.turn() * Vec3::new(c.movement.x, 0.0, -c.movement.y).normalize()
        } else {
            -self.forward()
        };
        self.act = Act::Dodge { t: 0.0, way };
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
            * (1.0 - 0.6 * smooth((past / self.kit.way.through - 0.55) / 0.45))
            * cut.bite;
        self.blade = (Quat::from_axis_angle(cut.axis, speed * dt) * self.blade).normalize();
        cut.swept += speed * dt;
        let past = cut.swept - cut.front;
        // Bent aside, the hand goes round with the blade.
        let turn = Quat::from_axis_angle(self.tilt() * Vec3::NEG_Z, cut.bent);
        let from = self.socket();
        let hand = from + turn * (self.fist(self.kit.way.stage(past, cut.front)).0 - from);
        self.hand += (hand - self.hand) * (1.0 - (-60.0 * dt).exp());
        past >= self.kit.way.through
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
        let m = (mouse * 0.8 * tune.steer).clamp_length_max(5.0 * dt);
        cut.aside = (cut.aside + m).clamp_length_max(0.2);
        let dur = 0.14 / (tune.swing_speed * tired) * (0.7 + 0.3 * self.kit.weight);
        let u = cut.t / dur;
        let s = if u < 1.0 {
            u * u * (1.6 - 0.6 * u)
        } else {
            1.0
        };
        let (hand, blade, _) = self.thrust(s * cut.bite.max(0.8));
        self.hand += (hand - self.hand) * (1.0 - (-60.0 * dt).exp());
        let blade = (blade + self.tilt() * cut.aside.extend(0.0)).normalize();
        self.blade = rotate_toward(self.blade, blade, 14.0 * dt);
        cut.swept = u.min(1.0);
        u > 1.5
    }

    pub(crate) fn walk(&mut self, tune: &Tuning, half: f32, dt: f32) {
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
        let whole = front + self.kit.way.through;
        (0..=20)
            .map(|k| {
                let go = (whole - done).max(0.0) * k as f32 / 20.0;
                let blade = Quat::from_axis_angle(axis, go) * blade;
                let hand = self.fist(self.kit.way.stage(done + go - front, front)).0;
                self.base() + self.turn() * (hand + blade * self.kit.blade)
            })
            .collect()
    }
}
