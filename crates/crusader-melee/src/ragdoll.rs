//! A body that no longer holds itself up. After Lincoln Margison's "Improving ragdolls forever":
//! joints slow down as they near the end of their range instead of hitting it, every one is
//! drawn a little toward the posture a body takes with no weight on it (NASA's neutral body
//! posture), a blow turns shoulders and hips as well as pushing them, and life leaves from the
//! top down: the trunk goes limp first while the legs still try to stay under it.
//!
//! Points and lengths, stepped at a fixed rate. What was in the hands falls by itself.

use crate::body::{FIST, Frames, Joints};
use crate::rig::Held;
use crate::rotate_toward;
use glam::{Mat3, Quat, Vec3};

const STEP: f32 = 1.0 / 120.0;
const ROUNDS: usize = 8;
const GRAVITY: f32 = 9.81;

// The points. Right before left.
const PELVIS: usize = 0;
const CHEST: usize = 1;
const NECK: usize = 2;
const HEAD: usize = 3;
const SHOULDER: usize = 4;
const ELBOW: usize = 6;
const WRIST: usize = 8;
const HIP: usize = 10;
const KNEE: usize = 12;
const ANKLE: usize = 14;
const POINTS: usize = 16;

/// How thick the body is at each point, lying on the ground.
const THICK: [f32; POINTS] = [
    0.11, 0.125, 0.09, 0.115, 0.08, 0.08, 0.05, 0.05, 0.045, 0.045, 0.1, 0.1, 0.065, 0.065, 0.055,
    0.055,
];
/// Heavy parts move less when two pull at each other.
const LIGHT: [f32; POINTS] = [
    0.25, 0.25, 0.45, 0.8, 0.5, 0.5, 1.0, 1.0, 1.3, 1.3, 0.3, 0.3, 0.7, 0.7, 1.0, 1.0,
];
/// Points that keep their distance, by the body's own measure.
const BONES: [(usize, usize); 17] = [
    (PELVIS, CHEST),
    (CHEST, NECK),
    (NECK, HEAD),
    (CHEST, SHOULDER),
    (CHEST, SHOULDER + 1),
    (NECK, SHOULDER),
    (NECK, SHOULDER + 1),
    (SHOULDER, SHOULDER + 1),
    (PELVIS, HIP),
    (PELVIS, HIP + 1),
    (HIP, HIP + 1),
    (SHOULDER, ELBOW),
    (SHOULDER + 1, ELBOW + 1),
    (ELBOW, WRIST),
    (ELBOW + 1, WRIST + 1),
    (HIP, KNEE),
    (HIP + 1, KNEE + 1),
];
const SHINS: [(usize, usize); 2] = [(KNEE, ANKLE), (KNEE + 1, ANKLE + 1)];
/// Flesh keeps these at least so far apart.
const APART: [(usize, usize, f32); 21] = [
    (WRIST, SHOULDER, 0.16),
    (WRIST + 1, SHOULDER + 1, 0.16),
    (ANKLE, HIP, 0.3),
    (ANKLE + 1, HIP + 1, 0.3),
    (ELBOW, CHEST, 0.2),
    (ELBOW + 1, CHEST, 0.2),
    (WRIST, CHEST, 0.17),
    (WRIST + 1, CHEST, 0.17),
    (WRIST, PELVIS, 0.17),
    (WRIST + 1, PELVIS, 0.17),
    (WRIST, HEAD, 0.15),
    (WRIST + 1, HEAD, 0.15),
    (WRIST, WRIST + 1, 0.09),
    (HEAD, SHOULDER, 0.19),
    (HEAD, SHOULDER + 1, 0.19),
    (KNEE, KNEE + 1, 0.15),
    (ANKLE, ANKLE + 1, 0.13),
    (KNEE, CHEST, 0.32),
    (KNEE + 1, CHEST, 0.32),
    (ANKLE, PELVIS, 0.24),
    (ANKLE + 1, PELVIS, 0.24),
];

/// A stiff thing on its own: three points a fixed distance from each other.
#[derive(Clone, Copy, Debug)]
struct Loose {
    at: [Vec3; 3],
    was: [Vec3; 3],
    long: [f32; 3],
    /// The rest frame against that of the points.
    turn: Quat,
    middle: Vec3,
    thick: f32,
    first: Quat,
}

fn basis(p: &[Vec3; 3]) -> Quat {
    let x = (p[1] - p[0]).normalize_or(Vec3::X);
    let z = x
        .cross(p[2] - p[0])
        .normalize_or(x.any_orthonormal_vector());
    Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z))
}

impl Loose {
    /// A thing at `pos` with axes `along` and `face`, held at `points` in that frame.
    fn new(
        pos: Vec3,
        along: Vec3,
        face: Vec3,
        points: [Vec3; 3],
        thick: f32,
        speed: impl Fn(Vec3) -> Vec3,
    ) -> Self {
        let y = along.normalize_or(Vec3::Y);
        let z = (face - y * face.dot(y)).normalize_or(y.any_orthonormal_vector());
        let first = Quat::from_mat3(&Mat3::from_cols(y.cross(z), y, z));
        let at = points.map(|p| pos + first * p);
        let pair = |a: usize, b: usize| at[a].distance(at[b]);
        Self {
            was: at.map(|p| p - speed(p) * STEP),
            long: [pair(0, 1), pair(1, 2), pair(2, 0)],
            turn: basis(&at),
            middle: pos - (at[0] + at[1] + at[2]) / 3.0,
            at,
            thick,
            first,
        }
    }

    fn step(&mut self, ground: f32, strap: Option<Vec3>) {
        for k in 0..3 {
            let v = (self.at[k] - self.was[k]) * 0.995;
            self.was[k] = self.at[k];
            self.at[k] += v - Vec3::Y * GRAVITY * STEP * STEP;
        }
        if let Some(hand) = strap {
            let off = self.pose().0 - hand;
            let far = (off.length() - 0.1).max(0.0);
            let pull = off.normalize_or_zero() * far * 0.7;
            self.at.iter_mut().for_each(|p| *p -= pull);
        }
        for _ in 0..4 {
            for (k, (a, b)) in [(0, 1), (1, 2), (2, 0)].into_iter().enumerate() {
                let d = self.at[b] - self.at[a];
                let off = d * (0.5 * (1.0 - self.long[k] / d.length().max(1e-4)));
                self.at[a] += off;
                self.at[b] -= off;
            }
            for p in &mut self.at {
                p.y = p.y.max(ground + self.thick);
            }
        }
        for k in 0..3 {
            if self.at[k].y < ground + self.thick + 0.004 {
                let slide = (self.at[k] - self.was[k]).with_y(0.0);
                self.was[k] += slide * 0.3;
                self.was[k].y = self.at[k].y;
            }
        }
    }

    /// Where it is, and its turn as a frame of (across, along, face).
    fn pose(&self) -> (Vec3, Quat) {
        let turn = basis(&self.at) * self.turn.inverse();
        let mid = (self.at[0] + self.at[1] + self.at[2]) / 3.0;
        (mid + turn * self.middle, turn * self.first)
    }
}

/// The blow a man falls to: where, and the push it gives.
#[derive(Clone, Copy, Debug, Default)]
pub struct Blow {
    pub at: Vec3,
    pub push: Vec3,
}

#[derive(Clone, Debug)]
pub struct Ragdoll {
    /// Knocked down but alive: he keeps hold of what he has.
    pub alive: bool,
    /// Thrown, so his legs hold nothing up.
    tossed: bool,
    p: [Vec3; POINTS],
    was: [Vec3; POINTS],
    bones: [f32; 17],
    shins: [f32; 2],
    /// The trunk's bracing across, and how long it is at rest.
    ribs: [f32; 4],
    age: f32,
    behind: f32,
    still: f32,
    /// The way hands and feet hang, which follow what carries them a little late.
    grip: [Vec3; 2],
    finger: [Vec3; 2],
    toe: [Vec3; 2],
    weapon: Option<Loose>,
    shield: Option<Loose>,
    bow: Option<Loose>,
    held: Held,
    /// A little of each man's own: which leg gives first.
    lame: usize,
}

/// The trunk's braces: what keeps shoulders over hips, within how much.
const RIBS: [(usize, usize); 4] = [
    (SHOULDER, HIP),
    (SHOULDER + 1, HIP + 1),
    (SHOULDER, HIP + 1),
    (SHOULDER + 1, HIP),
];

fn points(j: &Joints) -> [Vec3; POINTS] {
    [
        j.pelvis,
        j.chest,
        j.neck,
        j.head,
        j.shoulder[0],
        j.shoulder[1],
        j.elbow[0],
        j.elbow[1],
        j.wrist[0],
        j.wrist[1],
        j.hip[0],
        j.hip[1],
        j.knee[0],
        j.knee[1],
        j.foot[0],
        j.foot[1],
    ]
}

/// The turn that brings `up0` to `up`, and x as near to `right` as that allows.
fn frame(right: Vec3, up: Vec3, up0: Vec3) -> Quat {
    let make = |x: Vec3, y: Vec3| {
        let y = y.normalize_or(Vec3::Y);
        let z = x.cross(y).normalize_or(y.any_orthonormal_vector());
        Mat3::from_cols(y.cross(z), y, z)
    };
    Quat::from_mat3(&(make(right, up) * make(Vec3::X, up0).transpose())).normalize()
}

impl Ragdoll {
    /// From how he stood a moment ago and stands now, `dt` apart.
    pub fn new(
        before: &Joints,
        now: &Joints,
        dt: f32,
        blow: Blow,
        held: Held,
        thrown: Option<(Vec3, Vec3)>,
    ) -> Self {
        let p = points(now);
        let old = points(before);
        let size = |(a, b): (usize, usize)| p[a].distance(p[b]);
        let push = blow.push.clamp_length_max(6.0);
        let arm = blow.at - p[PELVIS];
        // A blow off the middle turns him; high ones throw the trunk back over the feet.
        let spin = (arm.cross(push) * 2.6).clamp_length_max(7.0);
        let mut was = p;
        for k in 0..POINTS {
            let mut v = ((p[k] - old[k]) / dt.max(1e-3)).clamp_length_max(9.0);
            let near = (-(p[k] - blow.at).length_squared() / 0.09).exp();
            let leg = k >= KNEE;
            v += push * (0.25 + 0.75 * near) * if leg { 0.25 } else { 1.0 };
            // The feet stand and resist, so the legs turn the other way.
            v += spin.cross(p[k] - p[PELVIS]) * if leg { 0.12 } else { 0.7 };
            if let Some((speed, turn)) = thrown {
                v = speed + turn.cross(p[k] - p[PELVIS]) + v.clamp_length_max(1.0) * 0.3;
            }
            was[k] = p[k] - v * STEP;
        }
        let speed = |k: usize| {
            let v = (p[k] - was[k]) / STEP;
            let pivot = p[k];
            move |at: Vec3| v + spin.cross(at - pivot) * 0.4
        };
        let weapon = held.weapon.map(|(at, along, edge)| {
            // Points on the haft: by the hand, near the tip, and one off it for the roll.
            let long = 0.75;
            let shape = [
                Vec3::new(0.0, -0.12, 0.0),
                Vec3::new(0.0, long, 0.0),
                Vec3::new(0.0, 0.0, 0.06),
            ];
            Loose::new(at, along, edge, shape, 0.02, speed(WRIST))
        });
        let shield = held.shield.map(|(at, face, up)| {
            let shape = [
                Vec3::new(-0.2, 0.26, 0.0),
                Vec3::new(0.2, 0.26, 0.0),
                Vec3::new(0.0, -0.34, 0.0),
            ];
            Loose::new(at, up, face, shape, 0.035, speed(WRIST + 1))
        });
        let bow = held.bow.map(|b| {
            let side = if b.crossbow { 0.3 } else { 0.55 };
            let shape = [
                Vec3::new(0.0, -side, 0.0),
                Vec3::new(0.0, side, 0.0),
                Vec3::new(0.0, 0.0, 0.2),
            ];
            let up = if b.crossbow { b.aim.cross(b.up) } else { b.up };
            Loose::new(b.at, up, b.aim, shape, 0.025, speed(WRIST + 1))
        });
        Self {
            alive: false,
            tossed: thrown.is_some(),
            p,
            was,
            bones: BONES.map(size),
            shins: SHINS.map(size),
            ribs: RIBS.map(size),
            age: 0.0,
            behind: 0.0,
            still: 0.0,
            grip: [Vec3::NEG_Z; 2],
            finger: [0, 1].map(|k| (now.hand[k] - now.wrist[k]).normalize_or(Vec3::NEG_Y)),
            toe: [0, 1].map(|k| (now.toe[k] - now.foot[k]).normalize_or(Vec3::NEG_Z)),
            weapon,
            shield,
            bow,
            held,
            lame: usize::from(push.dot(p[HIP] - p[HIP + 1]) < 0.0),
        }
    }

    pub fn age(&self) -> f32 {
        self.age
    }

    /// Lets `dt` go by over level ground. `goal` is how he would stand if he still could.
    pub fn update(&mut self, goal: &Joints, ground: f32, dt: f32) {
        self.behind = (self.behind + dt).min(0.1);
        let goal = points(goal);
        while self.behind >= STEP {
            self.behind -= STEP;
            self.age += STEP;
            if self.still < 0.5 {
                self.step(&goal, ground);
            }
        }
    }

    /// 0 falling to 1 lying still.
    fn down(&self) -> f32 {
        ((self.age - 0.7) / 0.9).clamp(0.0, 1.0)
    }

    fn step(&mut self, goal: &[Vec3; POINTS], ground: f32) {
        let before = self.p;
        // Flesh damps what a loose chain of bones would keep swinging, once he is down.
        let down = self.down();
        let keep = 0.9965 - 0.09 * down * down;
        for k in 0..POINTS {
            let v = (self.p[k] - self.was[k]).clamp_length_max(10.0 * STEP) * keep;
            self.was[k] = self.p[k];
            self.p[k] += v - Vec3::Y * GRAVITY * STEP * STEP;
        }
        // The legs go on holding for a moment, one longer than the other.
        for (k, to) in goal.iter().enumerate().skip(HIP) {
            let lasts = if k % 2 == self.lame { 0.2 } else { 0.36 };
            let hold = if self.tossed {
                0.0
            } else {
                (1.0 - self.age / lasts).max(0.0)
            };
            let rate = if k >= ANKLE { 34.0 } else { 15.0 };
            self.p[k] = self.p[k].lerp(*to, 1.0 - (-rate * hold * hold * STEP).exp());
        }
        self.limits();
        for _ in 0..ROUNDS {
            for (k, &(a, b)) in BONES.iter().enumerate() {
                self.hold(a, b, self.bones[k], self.bones[k]);
            }
            for (k, &(a, b)) in SHINS.iter().enumerate() {
                self.hold(a, b, self.shins[k], self.shins[k]);
            }
            for (k, &(a, b)) in RIBS.iter().enumerate() {
                // The back bends and twists, not far.
                self.hold(a, b, self.ribs[k] * 0.8, self.ribs[k] * 1.08);
            }
            for &(a, b, least) in &APART {
                self.hold(a, b, least, f32::MAX);
            }
            for (p, r) in self.p.iter_mut().zip(THICK) {
                p.y = p.y.max(ground + r);
            }
        }
        let mut quick = 0.0f32;
        for k in 0..POINTS {
            if self.p[k].y < ground + THICK[k] + 0.006 {
                // Ground takes the bounce and most of the slide.
                let slide = (self.p[k] - self.was[k]).with_y(0.0);
                let grip = if self.age < 0.35 && k >= ANKLE {
                    0.6
                } else {
                    0.16
                };
                self.was[k] += slide * grip;
                self.was[k].y += (self.p[k].y - self.was[k].y) * 0.85;
            }
            quick = quick.max(self.p[k].distance(before[k]) / STEP);
        }
        // A body at rest stays so.
        self.still = if quick < 0.12 && self.age > 0.8 || self.age > 3.4 {
            self.still + STEP
        } else {
            0.0
        };
        if let Some(w) = &mut self.weapon {
            w.step(ground, None);
        }
        if let Some(s) = &mut self.shield {
            s.step(ground, Some(self.p[WRIST + 1]));
        }
        if let Some(b) = &mut self.bow {
            b.step(ground, None);
        }
    }

    fn hold(&mut self, a: usize, b: usize, least: f32, most: f32) {
        let d = self.p[b] - self.p[a];
        let l = d.length().max(1e-4);
        let off = l - l.clamp(least, most);
        if off == 0.0 {
            return;
        }
        let (wa, wb) = (LIGHT[a], LIGHT[b]);
        let push = d * (off / l / (wa + wb));
        self.p[a] += push * wa;
        self.p[b] -= push * wb;
    }

    fn hips(&self) -> Quat {
        frame(
            self.p[HIP] - self.p[HIP + 1],
            self.p[CHEST] - self.p[PELVIS],
            Vec3::new(0.0, 0.352, 0.053),
        )
    }
    fn trunk(&self) -> Quat {
        frame(
            self.p[SHOULDER] - self.p[SHOULDER + 1],
            self.p[NECK] - self.p[CHEST],
            Vec3::new(0.0, 0.209, -0.061),
        )
    }

    /// Every joint's range and its own rest. Angles are after the neutral body posture.
    fn limits(&mut self) {
        let (hips, trunk) = (self.hips(), self.trunk());
        // Life goes out of the muscles, never quite all of it.
        let tone = if self.alive {
            1.6
        } else {
            0.35 + 0.65 * (-self.age * 1.6).exp()
        };
        let dir = |fwd: f32, out: f32, side: f32| {
            // Hanging down, brought forward and out.
            let (f, o) = (fwd.to_radians(), out.to_radians());
            Vec3::new(o.sin() * side, -f.cos() * o.cos(), -f.sin() * o.cos())
        };
        // Back and neck, slightly bowed.
        self.cone(
            CHEST,
            NECK,
            hips * Vec3::new(0.0, 0.96, -0.42),
            24.0,
            52.0,
            5.0 * tone,
        );
        self.cone(
            NECK,
            HEAD,
            trunk * Vec3::new(0.0, 0.88, -0.48),
            22.0,
            48.0,
            5.0 * tone,
        );
        for (k, side) in [1.0f32, -1.0].into_iter().enumerate() {
            let (s, e, w) = (SHOULDER + k, ELBOW + k, WRIST + k);
            let (h, n, a) = (HIP + k, KNEE + k, ANKLE + k);
            self.cone(s, e, trunk * dir(36.0, 32.0, side), 52.0, 95.0, 5.0 * tone);
            self.cone(h, n, hips * dir(48.0, 12.0, side), 46.0, 78.0, 6.0 * tone);
            // Elbow and knee are hinges: the lower bone in the frame of the upper.
            let upper = (self.p[e] - self.p[s]).normalize_or(Vec3::NEG_Y);
            let along = Quat::from_rotation_arc((trunk * Vec3::NEG_Y).normalize(), upper) * trunk;
            let bent = 78f32.to_radians();
            let to = along * Vec3::new(-0.35 * side * bent.sin(), -bent.cos(), -bent.sin());
            self.cone(e, w, to.normalize(), 48.0, 76.0, 5.0 * tone);
            let thigh = (self.p[n] - self.p[h]).normalize_or(Vec3::NEG_Y);
            let along = Quat::from_rotation_arc((hips * Vec3::NEG_Y).normalize(), thigh) * hips;
            let bent = 52f32.to_radians();
            let to = along * Vec3::new(0.0, -bent.cos(), bent.sin());
            self.cone(n, a, to.normalize(), 38.0, 60.0, 6.0 * tone);
        }
    }

    /// Bone `a`-`b` about `rest`: free near it but for a slight pull (`tension`, radians per
    /// second squared for every radian), slowed past `soft` degrees and stopped by `hard`.
    fn cone(&mut self, a: usize, b: usize, rest: Vec3, soft: f32, hard: f32, tension: f32) {
        let bone = self.p[b] - self.p[a];
        let long = bone.length();
        let (dir, rest) = (bone.normalize_or(rest), rest.normalize());
        let angle = dir.angle_between(rest);
        if angle < 0.02 {
            return;
        }
        let axis = dir.cross(rest).normalize_or(dir.any_orthonormal_vector());
        let turn = |by: f32| Quat::from_axis_angle(axis, by) * dir * long - bone;
        let (wa, wb) = (0.3 * LIGHT[a], LIGHT[b]);
        let share = 1.0 / (wa + wb);
        // The pull is a force: it builds up speed.
        let pull = turn(tension * angle * STEP * STEP) * share;
        self.p[b] += pull * wb;
        self.p[a] -= pull * wa;
        let (soft, hard) = (soft.to_radians(), hard.to_radians());
        let over = angle - soft;
        if over > 0.0 {
            // The stretch takes speed away rather than throwing the bone back.
            let u = (over / (hard - soft)).min(1.0);
            // Where he lies the ground has the last word.
            let firm = 1.0 - 0.85 * self.down();
            let back = turn((over * (0.02 + 0.5 * u * u * u)).min(0.12) * firm) * share;
            self.p[b] += back * wb;
            self.p[a] -= back * wa;
            self.was[b] += back * wb * 0.92;
            self.was[a] -= back * wa * 0.92;
            let moving = (self.p[b] - self.was[b]) - (self.p[a] - self.was[a]);
            let outward = -moving.dot(axis.cross(dir));
            if outward > 0.0 {
                self.was[b] -= axis.cross(dir) * outward * 0.35 * u;
            }
        }
    }

    /// The joints and the way the parts are turned, for skin and clothes.
    pub fn show(&mut self, j: &mut Joints, f: &mut Frames, ground: f32, dt: f32) {
        let p = &self.p;
        let (hips, trunk) = (self.hips(), self.trunk());
        (j.pelvis, j.chest, j.neck, j.head) = (p[PELVIS], p[CHEST], p[NECK], p[HEAD]);
        f.hips = hips;
        f.trunk = trunk;
        f.head = frame(
            trunk * Vec3::X,
            p[HEAD] - p[NECK],
            Vec3::new(0.0, 0.151, -0.047),
        );
        for (k, side) in [1.0f32, -1.0].into_iter().enumerate() {
            j.shoulder[k] = p[SHOULDER + k];
            j.elbow[k] = p[ELBOW + k];
            j.wrist[k] = p[WRIST + k];
            j.hip[k] = p[HIP + k];
            j.knee[k] = p[KNEE + k];
            j.foot[k] = p[ANKLE + k];
            // A slack hand hangs on from the forearm, down if there is room.
            let fore = (p[WRIST + k] - p[ELBOW + k]).normalize_or(Vec3::NEG_Y);
            let slack = (fore + Vec3::NEG_Y * 0.35).normalize_or(fore);
            let mut finger = rotate_toward(self.finger[k], slack, 16.0 * dt);
            self.finger[k] = finger;
            let tip = p[WRIST + k].y + finger.y * 0.17 - ground - 0.025;
            if tip < 0.0 {
                finger = (finger - Vec3::Y * tip / 0.17).normalize_or(fore);
            }
            f.fingers[k] = finger;
            let grip = trunk * Vec3::new(-0.5 * side, 0.2, -0.8);
            let grip = (grip - finger * grip.dot(finger)).normalize_or(self.grip[k]);
            self.grip[k] = grip;
            f.grip[k] = grip;
            j.hand[k] = p[WRIST + k] + finger * FIST;
            j.hand[k].y = j.hand[k].y.max(ground + 0.025);
            // The foot points on from the shin as a relaxed one does.
            let shin = (p[ANKLE + k] - p[KNEE + k]).normalize_or(Vec3::NEG_Y);
            let ahead = hips * Vec3::NEG_Z;
            let ahead = (ahead - shin * ahead.dot(shin)).normalize_or(ahead);
            let rest = (ahead * 0.82 + shin * 0.57).normalize_or(shin);
            self.toe[k] = rotate_toward(self.toe[k], rest, 14.0 * dt);
            let mut toe = p[ANKLE + k] + self.toe[k] * 0.14;
            toe.y = toe.y.max(ground + 0.025);
            j.toe[k] = toe;
        }
    }

    /// Where the things he held lie now.
    pub fn held(&self) -> Held {
        let mut h = self.held;
        h.dropped = true;
        if let (Some(loose), Some(w)) = (&self.weapon, &mut h.weapon) {
            let (at, q) = loose.pose();
            *w = (at, q * Vec3::Y, q * Vec3::Z);
        }
        if let (Some(loose), Some(s)) = (&self.shield, &mut h.shield) {
            let (at, q) = loose.pose();
            *s = (at, q * Vec3::Z, q * Vec3::Y);
        }
        if let (Some(loose), Some(b)) = (&self.bow, &mut h.bow) {
            let (at, q) = loose.pose();
            b.at = at;
            b.aim = q * Vec3::Z;
            b.up = if b.crossbow {
                (q * Vec3::Y).cross(b.aim)
            } else {
                q * Vec3::Y
            };
            b.draw = 0.0;
            b.arrow = false;
            b.nock = at + b.aim * crate::rig::string_rest(b.crossbow, 0.0);
        }
        h
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Fighter, KITS, Mind, Mode, Ring, Tuning};

    /// Whatever kills him, he comes to rest whole, on the ground, joints within their range.
    #[test]
    fn the_dead_come_to_rest_like_bodies() {
        for (n, kit) in KITS.iter().enumerate() {
            for blow in 0..6 {
                let mind = Mind::new(Mode::Still, 0.5, 1);
                let man = Fighter::new(*kit, 0, Vec3::ZERO, 0.4 * n as f32, mind);
                let mut ring = Ring::new(vec![man], Tuning::default());
                ring.revive = None;
                for _ in 0..60 {
                    ring.tick();
                }
                let way = Quat::from_rotation_y(blow as f32 * 1.05) * Vec3::NEG_Z;
                let at = Vec3::new(0.1, 0.5 + 0.25 * blow as f32, 0.0);
                ring.slay(0, at, way * (0.5 + 0.7 * blow as f32));
                let mut last = ring.fighters[0].body.joints;
                for t in 0..480 {
                    ring.tick();
                    let j = ring.fighters[0].body.joints;
                    let what = format!("{} blow {blow} tick {t}", kit.name);
                    for (a, b) in last.all().into_iter().zip(j.all()) {
                        assert!(b.is_finite(), "{what}");
                        assert!(
                            a.distance(b) < 0.14,
                            "{what}: a joint jumps {}: {a} {b}\n{j:?}",
                            a.distance(b)
                        );
                        assert!(b.y > -0.01, "{what}: under the ground");
                    }
                    for k in 0..2 {
                        let arm = j.shoulder[k].distance(j.elbow[k]);
                        let shin = j.knee[k].distance(j.foot[k]);
                        assert!((arm - 0.256).abs() < 0.05, "{what}: upper arm {arm}");
                        assert!((shin - 0.441).abs() < 0.06, "{what}: shin {shin}");
                    }
                    last = j;
                }
                let j = last;
                assert!(
                    j.pelvis.y < 0.35 && j.head.y < 0.45,
                    "{} still up: {j:?}",
                    kit.name
                );
                for k in 0..2 {
                    let bend = |a: Vec3, b: Vec3, c: Vec3| (b - a).angle_between(c - b);
                    let knee = bend(j.hip[k], j.knee[k], j.foot[k]);
                    let elbow = bend(j.shoulder[k], j.elbow[k], j.wrist[k]);
                    assert!(knee < 2.3, "{} knee {knee}", kit.name);
                    assert!(elbow < 2.8, "{} elbow {elbow}", kit.name);
                }
                let far = |a: &Joints, b: &Joints| {
                    let pairs = a.all().into_iter().zip(b.all());
                    pairs.map(|(a, b)| a.distance(b)).fold(0.0, f32::max)
                };
                for _ in 0..60 {
                    ring.tick();
                }
                let creep = far(&ring.fighters[0].body.joints, &j);
                assert!(creep < 0.08, "{} creeps {creep}", kit.name);
            }
        }
    }
}
