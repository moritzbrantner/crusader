//! Poses a soldier of the battle: from what he is doing to where every joint is. The weapon
//! follows the blade the battle strikes with, so what is seen is what hits.

use crate::body::{Body, Intent, Play};
use crate::cloth::{Cloth, Detail, Seams};
use crate::drill::{Drill, Part, RAISING, Stance, mix};
use crate::rig::{Held, HeldBow, palette, seat, string_rest};
use crate::solid::{Across, Board};
use crate::strokes::{Blow, ELBOW, LUNGE, STAB};
use crate::upper::{Planned, Task, Upper, settled};
use crate::{rotate_toward, smooth, wrap};
use glam::{Mat4, Quat, Vec2, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// A sword, sabre or knife in the right hand.
    One,
    /// A great sword or axe.
    Two,
    /// A spear with the shield, or a lance in the saddle.
    Pole,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Show {
    Idle,
    Wind(Blow),
    Strike(Blow),
    Recover {
        u: f32,
    },
    Guard {
        side: Vec2,
    },
    Kick {
        u: f32,
    },
    Stagger {
        u: f32,
    },
    /// Drawing a bow or levelling a crossbow, 0..1.
    Aim {
        draw: f32,
    },
    Reload {
        u: f32,
    },
    /// Lance under the arm, its point in the soldier's own frame.
    Couched {
        tip: Vec3,
    },
    /// Thrown to the ground `t` seconds ago, alive: he lies for [`LIES`] and gets up.
    Down {
        t: f32,
    },
    /// Fallen `t` seconds ago the way of `fall` (world).
    Dead {
        t: f32,
        fall: Vec3,
    },
}

/// One soldier as the battle knows him.
#[derive(Clone, Copy, Debug)]
pub struct Cue {
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub grounded: bool,
    pub hold: Hold,
    /// From the fist to the point, and to the end behind it, metres.
    pub length: f32,
    pub butt: f32,
    /// Its crossguard or head.
    pub across: Across,
    /// The shield on his left arm.
    pub shield: Option<Board>,
    /// A missile weapon in hand: true for a crossbow.
    pub ranged: Option<bool>,
    pub loaded: bool,
    /// The horse's heading, speed and distance gone.
    pub mount: Option<(f32, f32, f32)>,
    /// What he has practised with what he holds; without it his arms find their own way.
    pub drill: Option<&'static Drill>,
    pub show: Show,
}

/// The saddle's height, and how far it lifts a rider over a man afoot.
pub const SADDLE: f32 = 1.6;
const RISE: f32 = SADDLE - 0.944;

/// How long a man thrown to the ground lies, and how long he takes to be up again, seconds.
pub const LIES: f32 = 0.95;
pub const RISES: f32 = 1.25;

#[derive(Clone, Debug)]
pub struct Puppet {
    pub body: Body,
    cloth: Cloth,
    hands: [Vec3; 2],
    blade: Vec3,
    edge: Vec3,
    shield: Vec3,
    facing: Vec3,
    aim: Vec3,
    draw: f32,
    fresh: bool,
    /// The last blow, from which he recovers.
    struck: Option<usize>,
    /// The side his blow is drawn from, radians, and how fast it is led round.
    led: Option<(f32, f32)>,
    /// How his horse went when he last sat on it: its heading and speed.
    rode: Option<(f32, f32)>,
    /// How far from where the battle has him he has fallen.
    astray: Vec3,
    /// Where he is in what he has practised.
    act: Act,
    /// Counts the movements that did not begin where the last one was.
    movement: u32,
    /// The swing of his arms as he walks, and how far up he aims.
    stride: f32,
    run: f32,
    aims: f32,
    /// He is still coming to rest after a blow that was stopped.
    settles: bool,
    /// How high he carries his arms before his own eyes, 0..1: for a view from inside the head,
    /// which the common stance leaves empty. The blows stay where they are.
    pub raised: f32,
}

impl Default for Puppet {
    fn default() -> Self {
        Self {
            body: Body::default(),
            cloth: Cloth::default(),
            hands: [Vec3::new(0.24, 1.05, -0.3), Vec3::new(-0.24, 1.05, -0.3)],
            blade: Vec3::new(-0.2, 0.72, -0.62).normalize(),
            edge: Vec3::NEG_Z,
            shield: Vec3::new(-0.27, 1.14, -0.26),
            facing: Vec3::NEG_Z,
            aim: Vec3::NEG_Z,
            draw: 0.0,
            fresh: true,
            struck: None,
            led: None,
            rode: None,
            astray: Vec3::ZERO,
            act: Act::Stand,
            movement: 0,
            stride: 0.0,
            run: 0.0,
            aims: 0.0,
            settles: false,
            raised: 0.0,
        }
    }
}

/// Where the shield goes while he strikes, and the way it faces: out of the way of his own blow.
const ASIDE: (Vec3, Vec3) = (Vec3::new(-0.4, 1.22, -0.28), Vec3::new(-0.75, 0.0, -0.65));

/// How quickly his arms follow a blow that is led round, a second.
const LED: f32 = 40.0;

/// How long a stopped weapon recoils, seconds.
const RECOIL: f32 = 0.18;
/// How long it takes to draw a stopped stab all the way back.
const DRAWN: f32 = 0.32;

/// How far through its strike a blow is that was stopped `t` seconds ago: it bites a little deeper
/// and goes back the way it came, a stab all of it.
fn recoil(b: &Blow, over: f32, fast: f32, t: f32) -> f32 {
    let back = if b.stroke >= STAB { 1.0 } else { 0.6 };
    let deeper = fast * t * (-t / 0.022).exp();
    (over * (1.0 - back * smooth(t / RECOIL)) + deeper).clamp(0.0, 1.0)
}

/// What he is in the middle of.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Stand,
    Wind,
    /// How much of the strike is over, and how much of it a tick took.
    Strike(Blow, f32, f32),
    /// Stopped by shield or blade so far through the strike, how fast it went, a second, and how
    /// long ago.
    Bounced(Blow, f32, f32, f32),
    /// A stab drawn back the way it was wound up, 1 to 0.
    Drawn(Blow, f32),
    /// On the way back from a blow, 0..1.
    Back(Blow, f32),
    /// Which guard, and how far up it is; going down again if he no longer wants it.
    Guard(usize, f32),
    Lower(usize, f32),
    Reel,
}

/// The arms swung with the stride: the right one forward when the left foot is.
pub fn swung(rest: &Upper, stride: f32, hold: Hold) -> Upper {
    let mut o = *rest;
    // A long shaft is carried stiller.
    let right = stride * if hold == Hold::Pole { 0.6 } else { 1.1 };
    let by = if hold == Hold::Two {
        [stride * 0.35; 2]
    } else if rest.strapped {
        [right, -stride * 0.35]
    } else {
        [right, -stride * 1.7]
    };
    for (a, by) in o.arms.iter_mut().zip(by) {
        a.shoulder = (Quat::from_rotation_x(by) * a.shoulder).normalize();
    }
    o
}

fn near(a: Vec3, b: Vec3, rate: f32, dt: f32) -> Vec3 {
    a + (b - a) * (1.0 - (-rate * dt).exp())
}

impl Puppet {
    /// Choose a garment and simulation cost without changing the combat pose.
    pub fn dress(&mut self, seams: Seams, detail: Detail) {
        self.cloth.configure(seams, detail);
    }

    /// A visible actor stays continuous across changes of camera distance.
    pub fn dress_for_view(&mut self, seams: Seams, detail: Detail, mounted: bool, dt: f32) {
        self.cloth.transition(seams, detail, mounted, dt);
    }

    pub fn jolt(&mut self, push: Vec3) {
        self.body.jolt(push);
    }

    /// Every joint's matrix relative to the soldier's feet.
    pub fn update(&mut self, c: &Cue, dt: f32) -> Vec<Mat4> {
        let held = self.stand(c, dt);
        let seat = c
            .mount
            .map(|(heading, speed, gait)| seat(SADDLE, heading, speed, gait));
        self.cloth.update(&self.body, seat, c.pos.y, dt);
        palette(&self.body, &held, &self.cloth, c.pos)
    }

    /// What is asked of the arms while he does these things one after the other, a tick each.
    /// With it goes how far his stride swings them.
    pub fn rehearse(&mut self, cues: impl Iterator<Item = Cue>, dt: f32) -> Vec<(Task, f32)> {
        self.body.rehearse();
        let mut strides = vec![];
        for c in cues {
            self.stand(&Cue { drill: None, ..c }, dt);
            strides.push(self.stride);
        }
        // Whatever else he does, he holds his weapon.
        let held = |t| Task { grips: 220.0, ..t };
        self.body
            .rehearsed()
            .into_iter()
            .map(held)
            .zip(strides)
            .collect()
    }

    /// The pose of what he has practised, for what he does now.
    fn practised(&mut self, c: &Cue, run: f32, stride: f32, dt: f32) -> Option<Planned> {
        self.stride += (stride - self.stride) * (1.0 - (-14.0 * dt).exp());
        let d = c.drill.filter(|_| c.ranged.is_none());
        let (Some(d), false) = (d, matches!(c.show, Show::Couched { .. })) else {
            self.act = Act::Stand;
            return None;
        };
        let still = d.stance(Stance::Rest);
        self.run += (run - self.run) * (1.0 - (-6.0 * dt).exp());
        let mut rest = mix(still, d.stance(Stance::Run), smooth(self.run));
        rest = swung(&rest, self.stride, c.hold);
        rest = mix(&rest, d.stance(Stance::Raised), self.raised);
        let was = self.act;
        let mut haste = 20.0;
        // The way back goes on whatever he is told next, unless he does something else.
        let on = |b: Blow, t: f32| {
            if t < 1.0 { Act::Back(b, t) } else { Act::Stand }
        };
        let lower = |n: usize, up: f32| {
            let up = up - dt / (RAISING * 1.3);
            if up > 0.0 {
                Act::Lower(n, up)
            } else {
                Act::Stand
            }
        };
        self.act = match (c.show, was) {
            (Show::Wind(_), _) => Act::Wind,
            (Show::Strike(b), Act::Strike(_, was, _)) if b.over > was => {
                Act::Strike(b, b.over, b.over - was)
            }
            (Show::Strike(b), _) => Act::Strike(b, b.over, b.over),
            (Show::Guard { side }, Act::Guard(_, up) | Act::Lower(_, up)) => {
                Act::Guard(Drill::nearest(side), (up + dt / RAISING).min(1.0))
            }
            (Show::Guard { side }, _) => Act::Guard(Drill::nearest(side), 0.0),
            // His guard is beaten down.
            (Show::Stagger { .. }, Act::Guard(n, up) | Act::Lower(n, up)) => match lower(n, up) {
                Act::Stand => Act::Reel,
                down => down,
            },
            (Show::Stagger { .. }, _) => Act::Reel,
            (Show::Recover { .. }, Act::Strike(b, over, tick)) if over > 0.7 => {
                // What is left of this tick once the strike was through.
                let left = 1.0 - (1.0 - over) / tick.max(1e-3);
                on(b, left.clamp(0.0, 1.0) * dt / d.back)
            }
            (Show::Recover { .. }, Act::Strike(b, over, tick)) => {
                Act::Bounced(b, over, tick / dt, dt)
            }
            (Show::Recover { .. } | Show::Idle, Act::Bounced(b, over, fast, t)) => {
                if t < RECOIL {
                    Act::Bounced(b, over, fast, t + dt)
                } else if b.stroke >= STAB {
                    Act::Drawn(b, 1.0 - dt / DRAWN)
                } else {
                    Act::Stand
                }
            }
            (Show::Recover { .. } | Show::Idle, Act::Drawn(b, t)) if t > dt / DRAWN => {
                Act::Drawn(b, t - dt / DRAWN)
            }
            (Show::Recover { .. } | Show::Idle, Act::Back(b, t)) => on(b, t + dt / d.back),
            (Show::Idle, Act::Guard(n, up) | Act::Lower(n, up)) => lower(n, up),
            _ => Act::Stand,
        };
        let goes_on = match (was, self.act) {
            (Act::Wind, Act::Wind | Act::Strike(..)) | (Act::Strike(..), Act::Back(..)) => true,
            (Act::Strike(_, a, _), Act::Strike(_, b, _)) => b >= a,
            (Act::Back(..), Act::Back(..) | Act::Stand) => true,
            (Act::Stand, Act::Wind | Act::Guard(..)) => true,
            (Act::Guard(a, _) | Act::Lower(a, _), Act::Guard(b, _) | Act::Lower(b, _)) => a == b,
            (Act::Lower(..) | Act::Drawn(..), Act::Stand) => true,
            (Act::Strike(..), Act::Bounced(..)) | (Act::Bounced(..), Act::Drawn(..)) => true,
            (a, b) => std::mem::discriminant(&a) == std::mem::discriminant(&b),
        };
        if !goes_on {
            self.movement += 1;
        }
        if matches!(was, Act::Bounced(..)) || matches!(self.act, Act::Stand) && self.settles {
            // From there he takes his time.
            haste = 13.0;
        }
        self.settles = haste < 20.0;
        // Planned from standing still: what he is away from that he brings along or takes up.
        let away = still.to(&rest);
        let bring = |pose: Upper, much: f32| pose.moved(&away.map(|x| x * much));
        let reel = |show| match show {
            Show::Stagger { u } => mix(d.stance(Stance::Reel), &rest, smooth(u)),
            _ => rest,
        };
        let pose = match (self.act, c.show) {
            (Act::Wind, Show::Wind(b)) => {
                bring(d.blow(&b, Part::Wind(b.over)), 1.0 - smooth(b.over * 1.5))
            }
            (Act::Strike(b, over, _), _) => d.blow(&b, Part::Strike(over)),
            (Act::Bounced(b, over, fast, t), _) => {
                d.blow(&b, Part::Strike(recoil(&b, over, fast, t)))
            }
            (Act::Drawn(b, t), _) => bring(d.blow(&b, Part::Wind(smooth(t))), 1.0 - t),
            (Act::Back(b, t), _) => bring(d.blow(&b, Part::Back(t)), smooth(t * 1.6 - 0.6)),
            (Act::Guard(n, up) | Act::Lower(n, up), _) => {
                haste = 28.0;
                bring(d.guard(n, up), 1.0 - smooth(up))
            }
            (Act::Reel, _) => reel(c.show),
            _ => rest,
        };
        let pitch = if matches!(self.act, Act::Wind | Act::Strike(..)) {
            c.pitch.clamp(-0.7, 0.7)
        } else {
            0.0
        };
        self.aims += (pitch - self.aims) * (1.0 - (-18.0 * dt).exp());
        Some(Planned {
            pose,
            aim_point: match c.show {
                // Mounted reach is bounded by the horse's neck, especially on recoil.
                Show::Strike(b) if c.mount.is_none() => {
                    smooth(b.over / 0.18) * smooth((1.0 - b.over) / 0.1)
                }
                _ => 0.0,
            },
            movement: self.movement,
            haste,
            pitch: self.aims,
            easy: matches!(self.act, Act::Stand) && !self.settles,
        })
    }

    /// The blow as it is drawn: the battle leads it round in steps, his arms do so smoothly.
    fn eased(&mut self, mut b: Blow, dt: f32) -> Blow {
        if b.stroke >= STAB {
            self.led = None;
            return b;
        }
        let to = b.side.to_angle();
        let (at, mut speed) = self.led.unwrap_or((to, 0.0));
        let mut off = wrap(at - to);
        settled(&mut off, &mut speed, LED, dt);
        self.led = Some((to + off, speed));
        b.side = Vec2::from_angle(to + off);
        b
    }

    /// Off his horse as it falls: over its shoulder if it went fast, off its side if it stood.
    fn thrown(&mut self, c: &Cue) {
        let Some((heading, speed)) = self.rode.take() else {
            return;
        };
        let ahead = Quat::from_rotation_y(heading) * Vec3::NEG_Z;
        let right = ahead.cross(Vec3::Y);
        let aside = right * if c.vel.dot(right) < 0.0 { -1.0 } else { 1.0 };
        let way = ahead * (speed * 0.85 + 0.5) + aside * 2.0 + Vec3::Y * 1.5;
        let spin = Vec3::Y.cross(aside) * 2.6 + Vec3::Y.cross(ahead) * (0.4 * speed).min(3.2);
        self.body.throw(way, spin);
        self.body.lift();
    }

    /// Poses the body and says how what it holds lies in the world.
    pub fn stand(&mut self, c: &Cue, dt: f32) -> Held {
        let show = match c.show {
            Show::Wind(b) => Show::Wind(self.eased(b, dt)),
            Show::Strike(b) => Show::Strike(self.eased(b, dt)),
            show => {
                self.led = None;
                show
            }
        };
        let c = &Cue { show, ..*c };
        let mut rising = None;
        match c.show {
            Show::Down { t } => {
                self.thrown(c);
                let up = ((t - LIES) / RISES).clamp(0.0, 1.0);
                rising = Some(up);
                if t < LIES {
                    self.astray = (self.body.joints.pelvis - c.pos).with_y(0.0);
                } else {
                    // Where the battle has him he is by the time he stands.
                    let left = 1.0 - smooth(up);
                    self.astray *= (left / (1.0 - smooth(up - dt / RISES)).max(1e-3)).min(1.0);
                }
            }
            _ => {
                self.astray = Vec3::ZERO;
                self.rode = c.mount.map(|(heading, speed, _)| (heading, speed));
            }
        }
        let turn = Quat::from_rotation_y(c.yaw);
        let fwd = turn * Vec3::NEG_Z;
        let look = Quat::from_rotation_x(c.pitch) * Vec3::NEG_Z;
        let flat = c.vel.with_y(0.0);
        let speed = flat.length();
        let riding = c.mount.is_some();
        // The leading foot carries the opposite arm forward.
        let stride = if riding || self.fresh {
            0.0
        } else {
            let j = &self.body.joints;
            ((j.foot[1] - j.foot[0]).dot(fwd) * 0.55).clamp(-0.35, 0.35) * (speed / 3.0).min(1.0)
        };
        let run = ((speed - 2.6) / 2.0).clamp(0.0, 1.0) * if riding { 0.0 } else { 1.0 };

        let (rest_hand, rest_blade) = match c.hold {
            Hold::Pole if riding => (Vec3::new(0.36, 1.1, -0.26), Vec3::new(0.05, 1.0, -0.14)),
            Hold::Pole => (
                Vec3::new(0.3, 1.02 + 0.06 * run, -0.24),
                Vec3::new(-0.04, 0.86 - 0.5 * run, -0.5),
            ),
            Hold::Two => (
                Vec3::new(0.16, 1.03 + 0.08 * run, -0.32),
                Vec3::new(-0.1 - 0.35 * run, 0.8, -0.6 + 0.5 * run),
            ),
            Hold::One => (
                Vec3::new(0.27 + 0.03 * run, 1.03, -0.32 + 0.12 * run),
                Vec3::new(-0.16 + 0.1 * run, 0.66 - 0.3 * run, -0.68),
            ),
        };
        let rest_hand = rest_hand
            + Vec3::new(
                0.0,
                0.25 * stride.abs(),
                -stride * if c.hold == Hold::Two { 0.3 } else { 0.8 },
            );
        let rest_hand = rest_hand + Vec3::new(0.0, 0.33, -0.18) * self.raised;
        let mut hand = rest_hand;
        let mut blade = rest_blade.normalize();
        let mut lead = Vec3::new(0.0, -0.35, -1.0);
        let (mut rate, mut spin) = (11.0, 8.0);
        let mut left = None;
        let mut shield = Vec3::new(-0.27, 1.12, -0.24 + stride * 0.35)
            + Vec3::new(-0.06, 0.06, -0.09) * self.raised;
        let mut facing = Vec3::new(-0.42, 0.0, -0.9);
        let mut twist = 0.0;
        let mut lean = (0.0, 0.0);
        let mut sink = 0.0;
        let mut kick = 0.0;
        let mut fallen = false;
        let mut shift = 0.0;
        let mut ready = 0.25;
        let mut play = Play::Stand;
        let mut firm = 1.0;
        let mut elbow = None;
        let mut draw = if c.ranged == Some(true) && c.loaded {
            1.0
        } else {
            0.0
        };
        let mut aim = look;
        let mut bow_at = None;
        let mut nocked = c.loaded;
        match c.show {
            Show::Idle => {}
            Show::Wind(b) => {
                (shield, facing) = ASIDE;
                (hand, blade, lead) = (b.hand, b.blade, b.edge);
                elbow = b.elbow.map(|e| (e, ELBOW));
                play = Play::Blow {
                    stroke: b.stroke,
                    stage: 1.0,
                };
                (rate, spin) = (18.0, 16.0);
            }
            Show::Strike(b) => {
                (shield, facing) = ASIDE;
                (hand, blade, lead) = (b.hand, b.blade, b.edge);
                elbow = b.elbow.map(|e| (e, ELBOW));
                firm = 1.0 - 0.75 * smooth((b.stage - 1.0) * 2.7);
                shift = if riding { 0.0 } else { LUNGE * smooth(b.stage) };
                self.struck = Some(b.stroke);
                play = Play::Blow {
                    stroke: b.stroke,
                    stage: 1.0 + b.stage,
                };
                // The blow itself is smooth.
                (rate, spin) = (240.0, 240.0);
            }
            Show::Recover { u } => {
                (rate, spin) = (4.0 + 6.0 * u, 4.0 + 5.0 * u);
                if let Some(stroke) = self.struck {
                    play = Play::Blow {
                        stroke,
                        stage: 3.0 + 0.6 * u,
                    };
                }
            }
            Show::Guard { side } => {
                lean = (0.0, 0.04);
                ready = 0.9;
                if c.shield.is_some() {
                    shield = Vec3::new(-0.04 + 0.17 * side.x, 1.24 + 0.24 * side.y, -0.45);
                    facing = Vec3::new(0.25 * side.x, 0.22 * side.y.max(0.0), -1.0);
                    hand = Vec3::new(0.3, 1.12, -0.12);
                    twist = -0.3;
                } else {
                    let mut along = Vec2::new(-side.y, side.x);
                    if along.y - 0.6 * along.x < 0.0 {
                        along = -along;
                    }
                    blade = Vec3::new(along.x, along.y, -0.18).normalize();
                    let centre = Vec3::new(0.03 + 0.27 * side.x, 1.27 + 0.33 * side.y, -0.5);
                    hand = centre - blade * (c.length * 0.45).min(0.5);
                    lead = Vec3::NEG_Z;
                    (rate, spin) = (24.0, 20.0);
                }
            }
            Show::Kick { u } => {
                kick = u.clamp(0.01, 1.0);
                lean = (0.0, -0.2);
            }
            Show::Stagger { u } => {
                lean = (0.0, -0.3 * (1.0 - u));
                sink = 0.08;
                hand += Vec3::new(0.12, 0.05, 0.12) * (1.0 - u);
                shield += Vec3::new(-0.1, 0.05, 0.1) * (1.0 - u);
            }
            Show::Couched { tip } => {
                hand = Vec3::new(0.27, 1.06, 0.02);
                blade = (tip - hand).normalize_or(Vec3::NEG_Z);
                lean = (0.04, 0.24);
                (rate, spin) = (10.0, 7.0);
            }
            Show::Down { t } => fallen = t < LIES,
            Show::Dead { fall, .. } => {
                if self.body.dropped().is_none() && !self.body.smarting() {
                    // The way he was struck, if nothing said so before.
                    self.body.jolt(fall * 0.8);
                }
                fallen = true;
            }
            Show::Aim { .. } | Show::Reload { .. } => {}
        }

        if let Some(crossbow) = c.ranged {
            let (at, right_at, left_at);
            (rate, spin) = (13.0, 9.0);
            match (c.show, crossbow) {
                (Show::Aim { draw: d }, false) => {
                    draw = smooth(d);
                    nocked = true;
                    twist = -0.85;
                    sink = 0.03;
                    at = Vec3::new(-0.06, 1.44, -0.05) + look * 0.62;
                    right_at = at + look * string_rest(false, draw) + Vec3::new(0.02, -0.01, 0.0);
                    left_at = at;
                    rate = 20.0;
                }
                (Show::Reload { u }, false) => {
                    // Back to the quiver over the shoulder, and on to the string.
                    aim = Vec3::new(-0.35, -0.25, -0.9).normalize();
                    at = Vec3::new(-0.24, 1.16, -0.42);
                    let quiver = Vec3::new(0.2, 1.56, 0.12);
                    let string = at + aim * string_rest(false, 0.0);
                    right_at = if u < 0.45 {
                        quiver
                    } else {
                        quiver.lerp(string, smooth((u - 0.45) / 0.45))
                    };
                    left_at = at;
                    twist = -0.35;
                    nocked = u > 0.5;
                    draw = 0.0;
                }
                (_, false) => {
                    aim = Vec3::new(-0.3, -0.5 + 0.2 * run, -0.8).normalize();
                    let up = Vec3::new(0.05, 0.32, -0.24) * self.raised;
                    at = Vec3::new(-0.29, 1.0, -0.26 + stride * 0.6) + up;
                    left_at = at;
                    right_at = Vec3::new(0.24, 1.0, -0.2 - stride * 0.8) + up;
                    draw = 0.0;
                    twist = -0.15;
                }
                (Show::Aim { .. }, true) => {
                    twist = -0.45;
                    sink = 0.03;
                    at = Vec3::new(0.12, 1.45, -0.06) + look * 0.32;
                    right_at = at - look * 0.06 - Vec3::Y * 0.045;
                    left_at = at + look * 0.24 - Vec3::Y * 0.045;
                    rate = 20.0;
                }
                (Show::Reload { u }, true) => {
                    // Foot in the stirrup, both hands on the string, then the bolt.
                    aim = Vec3::new(0.0, -0.95, -0.3).normalize();
                    draw = smooth((u - 0.2) / 0.4);
                    nocked = u > 0.88;
                    let up = smooth((u - 0.68) / 0.2);
                    aim = aim.lerp(Vec3::new(-0.2, -0.1, -1.0), up).normalize();
                    at = Vec3::new(0.05, 0.72, -0.34).lerp(Vec3::new(0.1, 1.12, -0.26), up);
                    let string = at + aim * string_rest(true, draw);
                    let apart = Vec3::X * 0.07 * (1.0 - up);
                    right_at = (string + apart).lerp(at + aim * 0.02 + Vec3::Y * 0.04, up);
                    left_at = (string - apart).lerp(at + aim * 0.24 - Vec3::Y * 0.04, up);
                    lean = (0.0, 0.5 * (1.0 - up));
                    sink = 0.12 * (1.0 - up);
                    rate = 16.0;
                }
                (_, true) => {
                    aim = Vec3::new(-0.5, 0.12, -0.85).normalize();
                    at = Vec3::new(0.1, 1.08, -0.27) + Vec3::new(0.04, 0.2, -0.12) * self.raised;
                    right_at = at - aim * 0.05 - Vec3::Y * 0.04;
                    left_at = at + aim * 0.24 - Vec3::Y * 0.04;
                    twist = -0.12;
                }
            }
            hand = right_at;
            left = Some(left_at);
            bow_at = Some(at);
        }

        // Ease everything toward the pose.
        let rate = if self.fresh { 1e3 } else { rate };
        let spin = if self.fresh { 1e3 } else { spin };
        self.hands[0] = near(self.hands[0], hand, rate, dt);
        let gap = self.blade.angle_between(blade);
        self.blade = rotate_toward(self.blade, blade, spin * dt * (gap * 3.0).clamp(0.15, 1.0));
        let lead = (lead - self.blade * lead.dot(self.blade)).normalize_or(self.edge);
        self.edge = rotate_toward(self.edge, lead, 20.0 * dt);
        self.shield = near(self.shield, shield, 17.0, dt);
        self.facing = near(self.facing, facing, 14.0, dt);
        self.aim = rotate_toward(self.aim, aim, 12.0 * dt);
        self.draw = if matches!(c.show, Show::Aim { .. } | Show::Reload { .. }) {
            draw
        } else {
            near(Vec3::splat(self.draw), Vec3::splat(draw), 40.0, dt).x
        };
        let off_hand = left.unwrap_or(if c.shield.is_some() {
            self.shield
        } else if c.hold == Hold::Two {
            self.hands[0] - self.blade * 0.21
        } else if riding {
            // The reins.
            Vec3::new(-0.06, 1.12, -0.3)
        } else {
            Vec3::new(-0.27, 1.0, -0.16 + stride * 0.9) + Vec3::Y * 0.3 * stride.abs()
        });
        let off_rate = if c.hold == Hold::Two && left.is_none() {
            1e3
        } else if left.is_some() {
            rate
        } else {
            14.0
        };
        self.hands[1] = near(self.hands[1], off_hand, off_rate, dt);
        let up_in_saddle = Vec3::Y * if riding { RISE } else { 0.0 };
        let grip = |on: bool, a: Vec3| on.then_some(a);
        let bow_up = Vec3::new(0.12, 1.0, 0.0);
        let seat = c
            .mount
            .map(|(heading, speed, gait)| seat(SADDLE, heading, speed, gait));
        let plan = self.practised(c, run, stride, dt);
        // Hips and legs go back with the blow that was stopped.
        let stopped = match self.act {
            Act::Bounced(b, over, fast, t) => {
                let left = recoil(&b, over, fast, t) / over.max(0.1);
                Some((b, b.stage * left.min(1.1)))
            }
            Act::Drawn(b, _) => Some((b, 0.0)),
            _ => None,
        };
        if let Some((b, stage)) = stopped {
            // It was not carried through, so there is nothing to come back from.
            self.struck = None;
            play = Play::Blow {
                stroke: b.stroke,
                stage: 1.0 + stage,
            };
        }
        let intent = Intent {
            plan,
            stopped: stopped.is_some(),
            pos: c.pos + self.astray,
            vel: c.vel,
            yaw: c.yaw,
            pitch: c.pitch,
            hands: self.hands.map(|h| h + up_in_saddle),
            holds: match c.ranged {
                // Fingers on the string point along it.
                Some(false) => [
                    grip(matches!(c.show, Show::Aim { .. }), Vec3::Y),
                    Some(bow_up.normalize()),
                ],
                Some(true) => [Some(Vec3::new(0.0, 0.8, -0.5).normalize()), Some(self.aim)],
                None => [
                    Some(self.blade),
                    if c.shield.is_some() {
                        Some(Board::thumb(self.facing.normalize_or(Vec3::NEG_Z)))
                    } else if c.hold == Hold::Two {
                        Some(self.blade)
                    } else {
                        grip(riding, Vec3::new(0.5, 0.6, -0.3).normalize())
                    },
                ],
            },
            edge: c.ranged.is_none().then_some(self.edge),
            elbow,
            firm,
            length: if c.ranged.is_none() { c.length } else { 0.0 },
            butt: c.butt,
            across: c.across,
            board: c
                .shield
                .filter(|_| c.ranged.is_none())
                .map(|b| (b, self.facing.normalize_or(Vec3::NEG_Z))),
            slide: (c.hold == Hold::Two && left.is_none()).then_some((0.0, 0.07)),
            twist,
            sink,
            lean,
            kick,
            air: (!c.grounded && !riding).then_some(c.vel.y),
            shift,
            sway: if matches!(c.show, Show::Idle) && !riding {
                [0.4; 2]
            } else {
                [0.0; 2]
            },
            loose: [
                false,
                c.shield.is_none()
                    && c.hold != Hold::Two
                    && c.ranged.is_none()
                    && !riding
                    && !matches!(c.show, Show::Guard { .. }),
            ],
            play,
            ready,
            rising,
            fallen,
            ground: c.pos.y,
            seat,
        };
        self.body.update(&intent, dt);
        self.fresh = false;
        if let Some(held) = self.body.dropped() {
            return held;
        }

        let j = &self.body.joints;
        let world = |v: Vec3| turn * v;
        let mut weapon = (j.hand[0], self.body.point[0], self.body.edge);
        let mut board = self.body.board();
        if rising.is_some() {
            // As it lies in his fist, out of the ground, and the shield strapped to his arm.
            let f = &self.body.frames;
            let mut point = f.grip[0];
            point.y = point
                .y
                .max((c.pos.y + 0.03 - j.hand[0].y) / c.length.max(0.1));
            let point = point.normalize_or(Vec3::NEG_Z);
            weapon = (
                j.hand[0],
                point,
                f.fingers[0].reject_from(point).normalize_or(Vec3::Y),
            );
            board = (
                j.hand[1],
                f.trunk * Vec3::new(-0.45, 0.0, -0.9),
                f.trunk * Vec3::Y,
            );
        }
        let held = Held {
            dropped: false,
            weapon: c.ranged.is_none().then_some(weapon),
            shield: (c.shield.is_some() && c.ranged.is_none()).then_some(board),
            bow: c.ranged.map(|crossbow| {
                let aim = world(self.aim);
                let at = match (crossbow, bow_at) {
                    (true, Some(_)) => (j.hand[0] + j.hand[1]) * 0.5 - aim * 0.09 + Vec3::Y * 0.042,
                    _ => j.hand[1],
                };
                HeldBow {
                    at,
                    aim,
                    up: if crossbow { Vec3::Y } else { world(bow_up) },
                    nock: at
                        + aim * string_rest(crossbow, self.draw)
                        + if crossbow {
                            Vec3::Y * 0.012
                        } else {
                            Vec3::ZERO
                        },
                    draw: self.draw,
                    arrow: nocked,
                    crossbow,
                }
            }),
        };
        self.body.held = held;
        held
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soldiers_stay_whole_whatever_they_do() {
        let base = fighter();
        let shows = [
            Show::Idle,
            Show::Guard { side: Vec2::X },
            Show::Aim { draw: 1.0 },
            Show::Reload { u: 0.5 },
            Show::Couched {
                tip: Vec3::new(0.0, 1.0, -3.0),
            },
            Show::Stagger { u: 0.2 },
            Show::Kick { u: 0.4 },
            Show::Dead {
                t: 2.0,
                fall: Vec3::X,
            },
        ];
        for ranged in [None, Some(false), Some(true)] {
            for mount in [None, Some((0.5, 6.0, 12.0))] {
                for hold in [Hold::One, Hold::Two, Hold::Pole] {
                    let mut p = Puppet::default();
                    for show in shows {
                        for _ in 0..40 {
                            let m = p.update(
                                &Cue {
                                    ranged,
                                    mount,
                                    hold,
                                    show,
                                    ..base
                                },
                                1.0 / 60.0,
                            );
                            assert!(m.iter().all(Mat4::is_finite), "{show:?} {ranged:?}");
                            let far = p
                                .body
                                .joints
                                .all()
                                .iter()
                                .map(|j| j.distance(base.pos))
                                .fold(0.0, f32::max);
                            assert!(far < 3.3, "{show:?} {ranged:?} {mount:?}: {far}");
                        }
                    }
                }
            }
        }
    }

    fn fighter() -> Cue {
        Cue {
            pos: Vec3::new(5.0, 2.0, 5.0),
            vel: Vec3::ZERO,
            yaw: 1.0,
            pitch: 0.2,
            grounded: true,
            hold: Hold::One,
            length: 0.86,
            butt: 0.13,
            across: Across::guard(0.066, 0.095),
            shield: Some(Board::Kite),
            ranged: None,
            loaded: true,
            mount: None,
            drill: None,
            show: Show::Idle,
        }
    }

    #[test]
    fn falling_and_rising_beside_a_wall() {
        let dt = 1.0 / 60.0;
        for force in [-0.4f32, 1.] {
            let sign = force.signum();
            let mut p = Puppet::default();
            let cue = Cue {
                pos: Vec3::ZERO,
                yaw: 0.0,
                pitch: 0.0,
                ..fighter()
            };
            for _ in 0..28 {
                p.update(&cue, dt);
            }
            p.body.struck(p.body.joints.chest, Vec3::Z * force * 4.8);
            p.body.walls([
                crate::ragdoll::Wall::beside(Vec3::Z * sign * 0.82, -Vec3::Z * sign).unwrap(),
            ]);
            let mut worst = 0f32;
            let mut face = 0.;
            let mut step = 0f32;
            for k in 0..=132 {
                let t = k as f32 * dt;
                let last = p.body.joints.pelvis;
                let pose = p.update(
                    &Cue {
                        show: Show::Down { t },
                        ..cue
                    },
                    dt,
                );
                assert!(pose.iter().all(Mat4::is_finite));
                let j = &p.body.joints;
                step = step.max(last.distance(j.pelvis));
                if k == 55 {
                    face = (p.body.frames.trunk * Vec3::NEG_Z).y;
                }
                worst = worst.max(j.head.z * sign + 0.115 - 0.82);
            }
            eprintln!(
                "push {sign}, face {face}, worst {worst}, step {step}, height {}",
                p.body.joints.pelvis.y
            );
            assert!(p.body.joints.pelvis.y > 0.75);
            assert!(worst < 0.001);
            assert!(face * sign > 0.4);
            assert!(step < 0.1);
        }
    }

    #[test]
    fn recovery_waits_for_room_and_keeps_the_action_clock() {
        use crate::ragdoll::Wall;
        let mut p = Puppet::default();
        let mut cue = fighter();
        let dt = 1.0 / 60.0;
        for _ in 0..25 {
            p.update(&cue, dt);
        }
        p.jolt(Vec3::Z * 4.8);
        for k in 0..57 {
            cue.show = Show::Down { t: k as f32 * dt };
            p.update(&cue, dt);
        }
        let down = p.body.joints.pelvis;
        p.body.walls(
            [-1., 1.].map(|s| Wall::beside(cue.pos + Vec3::X * s * 0.05, -Vec3::X * s).unwrap()),
        );
        for k in 57..97 {
            cue.show = Show::Down { t: k as f32 * dt };
            p.update(&cue, dt);
            assert_eq!(p.body.joints.pelvis, down);
        }
        p.body.walls([]);
        for k in 97..=132 {
            let before = p.body.joints.pelvis;
            cue.show = Show::Down { t: k as f32 * dt };
            p.update(&cue, dt);
            assert!(before.distance(p.body.joints.pelvis) < 0.14);
        }
        assert!(p.body.joints.pelvis.y > cue.pos.y + 0.75);
    }
}
