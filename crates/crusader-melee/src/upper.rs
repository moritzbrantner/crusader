//! Trunk and arms as joints with a range of their own: collarbone, shoulder, elbow, forearm,
//! wrist, and the weapon's slant in the fist. Nothing puts a hand anywhere. It is asked to go
//! somewhere, and every joint turns as far and as fast as it can without leaving its range, the
//! trunk or the weapon being in the way. So there is no pose here that a man could not stand in,
//! only things he does not reach.
//!
//! All of it is seen from his hips, with the trunk as he is asked to hold it: x to the right, y
//! up it, -z ahead.

use crate::body::{CHEST, FOREARM, HEAD, NECK, SHOULDER, UPPER_ARM};
use crate::solid::{self, Across, Board, Figure, Of, Solid, Touch};
use glam::{Quat, Vec3};
use std::f32::consts::PI;

pub mod plan;

/// Freedoms: three of the trunk, ten of each arm, and the left hand's place on a haft.
pub const TRUNK: usize = 3;
pub const ARM: usize = 10;
pub const SLIDE: usize = TRUNK + 2 * ARM;
pub const FREE: usize = SLIDE + 1;

// An arm's freedoms, in order.
const RAISE: usize = 0;
const FORTH: usize = 1;
const SWING: usize = 2;
const TWIST: usize = 3;
const ASIDE: usize = 4;
const FLEX: usize = 5;
const ROLL: usize = 6;
const BEND: usize = 7;
const TILT: usize = 8;
const SLANT: usize = 9;

/// How easily a freedom gives way to what presses on it.
fn ease(n: usize) -> f32 {
    match n {
        0..TRUNK => 0.12,
        SLIDE => 0.05,
        _ => [0.35, 0.35, 1.0, 1.0, 1.0, 1.0, 0.8, 0.5, 0.5, 0.3][(n - TRUNK) % ARM],
    }
}

const fn deg(d: f32) -> f32 {
    d * PI / 180.0
}

/// The ranges of the joints that only turn one way and back, radians: the collarbone's rise and
/// reach, the elbow's bend, the forearm's roll from thumb up (positive palm down), the wrist's
/// bend toward the palm and tilt toward the thumb, and the blade's slant in the fist from square
/// across the palm toward in line with the fingers.
const RANGE: [(f32, f32); ARM] = [
    (deg(-6.0), deg(32.0)),
    (deg(-18.0), deg(28.0)),
    (0.0, 0.0),
    (0.0, 0.0),
    (0.0, 0.0),
    (deg(4.0), deg(138.0)),
    (deg(-78.0), deg(74.0)),
    (deg(-52.0), deg(48.0)),
    (deg(-30.0), deg(20.0)),
    (deg(-6.0), deg(48.0)),
];
/// A wrist under the straps of a shield bends little.
const STRAPPED: [(f32, f32); 2] = [(deg(-10.0), deg(16.0)), (deg(-12.0), deg(12.0))];
/// The upper arm's turn about itself: inward, and outward hanging.
const INWARD: f32 = deg(82.0);
const OUTWARD: f32 = deg(52.0);
/// How far the trunk turns, bends forward and back, and aside to help the hands.
const TURN: f32 = deg(42.0);
const FORE: f32 = deg(18.0);
const BACK: f32 = deg(6.0);
const OVER: f32 = deg(13.0);

/// How fast each freedom turns at most, radians a second, and how quickly it gets there.
const FAST: [f32; ARM] = [5.0, 5.0, 17.0, 20.0, 17.0, 21.0, 24.0, 18.0, 14.0, 16.0];
const KICK: f32 = 2500.0;

/// The fastest any freedom turns.
fn fast(n: usize) -> f32 {
    match n {
        0..TRUNK => 6.5,
        SLIDE => 2.5,
        _ => FAST[(n - TRUNK) % ARM],
    }
}

/// The fastest an upper arm turns all in all, radians a second.
const ARM_TURNS: f32 = 21.0;

/// How quickly he answers what he is asked, a second.
const SNAP: f32 = 25.0;

/// Where a joint is at ease.
const EASE: [f32; ARM] = [0.0, 0.0, 0.0, 0.0, 0.0, 1.2, 0.1, -0.2, -0.1, 0.3];
/// How much it minds being elsewhere, a radian. A hand that has a weapon to itself keeps its
/// wrist from its ends; two on one haft have to go there.
const MINDS: [f32; ARM] = [1.6, 1.3, 0.0, 0.22, 0.0, 0.1, 0.7, 0.8, 0.8, 0.45];
const MINDS_BOTH: [f32; ARM] = [1.6, 1.3, 0.0, 0.22, 0.0, 0.1, 0.3, 0.55, 0.5, 0.45];

fn minds(t: &Task) -> &'static [f32; ARM] {
    if t.haft.is_some() {
        &MINDS_BOTH
    } else {
        &MINDS
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arm {
    /// The collarbone's rise and reach.
    pub collar: [f32; 2],
    /// The upper arm from hanging straight down the trunk, its elbow bending ahead.
    pub shoulder: Quat,
    pub flex: f32,
    pub roll: f32,
    pub bend: f32,
    pub tilt: f32,
    pub slant: f32,
}

impl Default for Arm {
    fn default() -> Self {
        Self {
            collar: [0.0; 2],
            shoulder: Quat::IDENTITY,
            flex: 1.0,
            roll: 0.0,
            bend: -0.2,
            tilt: 0.0,
            slant: 0.25,
        }
    }
}

/// How the upper body stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Upper {
    pub trunk: Quat,
    /// Right first.
    pub arms: [Arm; 2],
    /// How far up the haft the left hand is from where it is put.
    pub slide: f32,
    /// The left arm is in the straps of a shield.
    pub strapped: bool,
}

impl Default for Upper {
    fn default() -> Self {
        Self {
            trunk: Quat::IDENTITY,
            arms: [Arm::default(); 2],
            slide: 0.0,
            strapped: false,
        }
    }
}

/// A turn as axis times angle, the short way.
fn log(q: Quat) -> Vec3 {
    let q = if q.w < 0.0 { -q } else { q };
    q.to_scaled_axis()
}

impl Upper {
    /// The range of one of arm `k`'s joints.
    fn range(&self, k: usize, n: usize) -> (f32, f32) {
        match n {
            BEND | TILT if k == 1 && self.strapped => STRAPPED[n - BEND],
            SLANT if k == 1 && self.strapped => (0.0, 0.0),
            _ => RANGE[n],
        }
    }

    /// What it takes to get from here to `o`, freedom by freedom.
    pub fn to(&self, o: &Self) -> [f32; FREE] {
        let mut d = [0.0; FREE];
        let t = log(o.trunk * self.trunk.inverse());
        d[..3].copy_from_slice(&t.to_array());
        for k in 0..2 {
            let (a, b) = (&self.arms[k], &o.arms[k]);
            let s = log(a.shoulder.inverse() * b.shoulder);
            d[TRUNK + ARM * k..][..ARM].copy_from_slice(&[
                b.collar[0] - a.collar[0],
                b.collar[1] - a.collar[1],
                s.x,
                s.y,
                s.z,
                b.flex - a.flex,
                b.roll - a.roll,
                b.bend - a.bend,
                b.tilt - a.tilt,
                b.slant - a.slant,
            ]);
        }
        d[SLIDE] = o.slide - self.slide;
        d
    }

    /// Moved by so much in each freedom.
    pub fn moved(&self, d: &[f32; FREE]) -> Self {
        let mut o = *self;
        o.trunk = (Quat::from_scaled_axis(Vec3::from_slice(&d[..3])) * self.trunk).normalize();
        for k in 0..2 {
            let d = &d[TRUNK + ARM * k..][..ARM];
            let a = &mut o.arms[k];
            a.collar[0] += d[RAISE];
            a.collar[1] += d[FORTH];
            let turn = Quat::from_scaled_axis(Vec3::from_slice(&d[SWING..SWING + 3]));
            a.shoulder = (a.shoulder * turn).normalize();
            a.flex += d[FLEX];
            a.roll += d[ROLL];
            a.bend += d[BEND];
            a.tilt += d[TILT];
            a.slant += d[SLANT];
        }
        o.slide += d[SLIDE];
        o
    }
}

/// An arm as it stands: joints, and what each turns about.
#[derive(Clone, Copy, Debug, Default)]
pub struct Limb {
    collar: Vec3,
    pub shoulder: Vec3,
    pub elbow: Vec3,
    pub wrist: Vec3,
    /// The middle of what the fist closes on.
    pub hand: Vec3,
    /// The upper arm, the forearm before it rolls, the hand.
    pub upper: Quat,
    pub fore: Quat,
    pub palm: Quat,
    /// The way the thumb's side of what he holds points, and its leading edge.
    pub blade: Vec3,
    pub edge: Vec3,
    axes: [Vec3; ARM],
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Shape {
    pub chest: Vec3,
    pub neck: Vec3,
    pub head: Vec3,
    pub arms: [Limb; 2],
}

const COLLAR: Vec3 = Vec3::new(0.03, 0.075, -0.1);

impl Upper {
    pub fn shape(&self) -> Shape {
        let t = self.trunk;
        let chest = t * CHEST;
        let neck = chest + t * NECK;
        let head = neck + t * (HEAD + Vec3::new(0.0, 0.055, -0.015));
        let arms = [0, 1].map(|k| {
            let side = [1.0f32, -1.0][k];
            let flip = Vec3::new(side, 1.0, 1.0);
            let a = &self.arms[k];
            let collar = chest + t * (COLLAR * flip);
            let raise = Quat::from_rotation_z(side * a.collar[0]);
            let girdle = raise * Quat::from_rotation_y(side * a.collar[1]);
            let shoulder = collar + t * (girdle * ((SHOULDER - COLLAR) * flip));
            let upper = t * a.shoulder;
            let elbow = shoulder + upper * Vec3::NEG_Y * UPPER_ARM;
            let fore = upper * Quat::from_rotation_x(a.flex);
            let wrist = elbow + fore * Vec3::NEG_Y * FOREARM;
            let rolled = fore * Quat::from_rotation_y(side * a.roll);
            let bent = rolled * Quat::from_rotation_z(-side * a.bend);
            let palm = bent * Quat::from_rotation_x(a.tilt);
            let hand = wrist + palm * solid::fist(side);
            let held = palm * Quat::from_rotation_x(-a.slant);
            Limb {
                collar,
                shoulder,
                elbow,
                wrist,
                hand,
                upper,
                fore,
                palm,
                blade: held * Vec3::NEG_Z,
                edge: held * Vec3::NEG_Y,
                axes: [
                    t * Vec3::Z * side,
                    t * (raise * Vec3::Y) * side,
                    upper * Vec3::X,
                    upper * Vec3::Y,
                    upper * Vec3::Z,
                    upper * Vec3::X,
                    fore * Vec3::Y * side,
                    rolled * Vec3::Z * -side,
                    bent * Vec3::X,
                    palm * Vec3::NEG_X,
                ],
            }
        });
        Shape {
            chest,
            neck,
            head,
            arms,
        }
    }
}

impl Arm {
    /// The arm that stands like this: shoulder, elbow and wrist on a trunk turned so, the fingers
    /// and the thumb's side of the palm. `side` is 1 for the right.
    pub fn read(
        side: f32,
        trunk: Quat,
        chest: Vec3,
        at: [Vec3; 3],
        finger: Vec3,
        thumb: Vec3,
    ) -> Self {
        let flip = Vec3::new(side, 1.0, 1.0);
        let back = trunk.inverse();
        // A frame whose -y and -z lie so.
        let frame = |y: Vec3, z: Vec3| {
            let y = -y.normalize_or(Vec3::NEG_Y);
            let z = -(z - y * z.dot(y)).normalize_or(y.any_orthonormal_vector());
            Quat::from_mat3(&glam::Mat3::from_cols(y.cross(z), y, z)).normalize()
        };
        let root = back * (at[0] - chest) * flip - COLLAR;
        let was = SHOULDER - COLLAR;
        let (up, low) = (at[1] - at[0], at[2] - at[1]);
        let upper = frame(up, low);
        let flex = up.angle_between(low);
        let palm = (upper * Quat::from_rotation_x(flex)).inverse() * frame(finger, thumb);
        let (roll, bend, tilt) = palm.to_euler(glam::EulerRot::YZX);
        Self {
            collar: [
                root.y.atan2(root.x) - was.y.atan2(was.x),
                (-root.z).atan2(root.x) - (-was.z).atan2(was.x),
            ],
            shoulder: back * upper,
            flex,
            roll: side * roll,
            bend: -side * bend,
            tilt,
            slant: 0.0,
        }
    }

    /// By how much shoulder, elbow, forearm and wrist are out of their range, radians.
    pub fn wrung(&self, side: f32) -> [f32; 4] {
        let out = |x: f32, n: usize| (RANGE[n].0 - x).max(x - RANGE[n].1).max(0.0);
        let astray = beyond(self.shoulder * Vec3::NEG_Y, side);
        let (turned, least, most) = twist(self.shoulder, side);
        [
            astray
                .iter()
                .fold(0.0f32, |m, a| m.max(a.1))
                .max(least - turned)
                .max(turned - most)
                .max(0.0),
            out(self.flex, FLEX),
            out(self.roll, ROLL),
            out(self.bend, BEND).max(out(self.tilt, TILT)),
        ]
    }
}

/// How the parts of a limb depend on its freedoms.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
enum Part {
    Elbow,
    Fore,
    Hand,
}

impl Limb {
    /// The way the back of the hand looks.
    fn back(&self, k: usize) -> Vec3 {
        self.palm * Vec3::X * [1.0, -1.0][k]
    }

    /// How a point fixed to `part` moves with each of the arm's freedoms.
    fn moves(&self, part: Part, p: Vec3) -> [Vec3; ARM] {
        let mut d = [Vec3::ZERO; ARM];
        for n in 0..ARM {
            let (about, needs) = match n {
                RAISE | FORTH => (self.collar, Part::Elbow),
                SWING..=ASIDE => (self.shoulder, Part::Elbow),
                FLEX => (self.elbow, Part::Fore),
                ROLL => (self.elbow, Part::Hand),
                BEND | TILT => (self.wrist, Part::Hand),
                _ => (self.hand, Part::Hand),
            };
            if part >= needs {
                // The collarbone carries the arm without turning it.
                let at = if n <= FORTH { self.shoulder } else { p };
                d[n] = self.axes[n].cross(at - about);
            }
        }
        d
    }

    /// How a direction fixed to what the hand holds turns with each freedom.
    fn turns(&self, v: Vec3) -> [Vec3; ARM] {
        let mut d = [Vec3::ZERO; ARM];
        for (d, axis) in d[SWING..].iter_mut().zip(&self.axes[SWING..]) {
            *d = axis.cross(v);
        }
        d
    }
}

/// How much a second hand minds being off the haft as he finds his way.
pub const GRIPS: f32 = 34.0;
/// How much an elbow above a low hand is minded.
const LOW: f32 = 3.0;
/// The room things that could touch keep, metres, and from how far they are watched.
const APART: f32 = 0.006;
const WATCH: f32 = 0.12;
/// How much it takes to press one thing into another, a metre: more than anything pulls.
const HARD: f32 = 320.0;

/// What a hand is to do, and how much it matters: a metre, a radian.
#[derive(Clone, Copy, Debug, Default)]
pub struct Errand {
    pub hand: Option<(Vec3, f32)>,
    pub blade: Option<(Vec3, f32)>,
    pub edge: Option<(Vec3, f32)>,
    /// The way the upper arm goes from the shoulder.
    pub elbow: Option<(Vec3, f32)>,
    /// The way the back of the hand looks, and the shield on it.
    pub face: Option<(Vec3, f32)>,
}

impl Errand {
    /// What is asked between the last time and `to`.
    fn on_the_way(&self, to: &Errand, part: f32) -> Errand {
        let between = |a: Option<(Vec3, f32)>, b: Option<(Vec3, f32)>| match (a, b) {
            (Some((a, _)), Some((b, much))) => Some((a.lerp(b, part), much)),
            _ => b,
        };
        let way = |a, b| between(a, b).map(|(v, much)| (v.normalize_or(Vec3::NEG_Z), much));
        Errand {
            hand: between(self.hand, to.hand),
            blade: way(self.blade, to.blade),
            edge: way(self.edge, to.edge),
            elbow: way(self.elbow, to.elbow),
            face: way(self.face, to.face),
        }
    }
}

/// Everything the upper body is asked for at one moment.
#[derive(Clone, Copy, Debug)]
pub struct Task {
    pub errands: [Errand; 2],
    /// The left hand closes on what the right one holds, this far behind it, and may slide so far
    /// down and up it.
    pub haft: Option<(f32, f32, f32)>,
    /// How much that matters, a metre.
    pub grips: f32,
    /// How far what the right hand holds goes past it either way, so that it is not drawn
    /// through himself.
    pub length: f32,
    pub butt: f32,
    /// Its crossguard or head.
    pub across: Across,
    pub board: Option<Board>,
    pub stand: Stand,
}

/// What he stands on, for his arms to keep clear of.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stand {
    pub hips: Quat,
    /// The way his head is turned.
    pub look: Quat,
    /// Hip and knee of each leg.
    pub thighs: [(Vec3, Vec3); 2],
    /// The horse under him: where he would stand without it, and the way it faces.
    pub horse: Option<(Vec3, Quat)>,
}

/// The square system the freedoms are found from, and what they may do.
struct Sum {
    a: [[f64; FREE]; FREE],
    b: [f64; FREE],
}

impl Sum {
    fn new() -> Self {
        Self {
            a: [[0.0; FREE]; FREE],
            b: [0.0; FREE],
        }
    }

    /// One freedom should move by `by`.
    fn one(&mut self, n: usize, by: f32, weight: f32) {
        let w = f64::from(weight * weight);
        self.a[n][n] += w;
        self.b[n] += w * f64::from(by);
    }

    /// Something that moves by `d` with these freedoms should move by `by`.
    fn all(&mut self, d: &[(usize, Vec3)], by: Vec3, weight: f32) {
        let w = weight * weight;
        for (i, &(n, x)) in d.iter().enumerate() {
            let x = x * w;
            self.b[n] += f64::from(x.dot(by));
            for &(m, y) in &d[..=i] {
                self.a[n][m] += f64::from(x.dot(y));
            }
        }
    }

    /// The least of it all with every freedom between its bounds and nothing pressed into anything:
    /// each of `apart` opens by at least so much.
    fn solve_apart(
        &mut self,
        low: &[f32; FREE],
        high: &[f32; FREE],
        apart: &[([f32; FREE], f32)],
    ) -> [f32; FREE] {
        let mut x = self.solve(low, high);
        let mut held = vec![false; apart.len()];
        for _ in 0..5 {
            let mut more = false;
            for ((d, least), held) in apart.iter().zip(&mut held) {
                let opens: f32 = d.iter().zip(&x).map(|(a, b)| a * b).sum();
                if *held || opens > least - 2e-4 {
                    continue;
                }
                (*held, more) = (true, true);
                let w = f64::from(HARD * HARD);
                for n in 0..FREE {
                    let dn = w * f64::from(d[n]);
                    self.b[n] += dn * f64::from(*least);
                    for m in 0..=n {
                        self.a[n][m] += dn * f64::from(d[m]);
                    }
                }
            }
            if !more {
                break;
            }
            x = self.solve(low, high);
        }
        x
    }

    /// The least of it all with every freedom between its bounds.
    fn solve(&self, low: &[f32; FREE], high: &[f32; FREE]) -> [f32; FREE] {
        let (low, high) = (low.map(f64::from), high.map(f64::from));
        let mut x = [0.0f64; FREE];
        let mut held: [bool; FREE] = std::array::from_fn(|n| high[n] - low[n] < 1e-7);
        for _ in 0..4 {
            // What is held moves to the other side.
            let mut free = [0usize; FREE];
            let mut n = 0;
            for (i, held) in held.iter().enumerate() {
                if !held {
                    free[n] = i;
                    n += 1;
                }
            }
            let mut l = [[0.0f64; FREE]; FREE];
            let mut y = [0.0f64; FREE];
            for i in 0..n {
                let fi = free[i];
                let mut v = self.b[fi];
                for j in 0..FREE {
                    if held[j] {
                        v -= if fi > j { self.a[fi][j] } else { self.a[j][fi] } * x[j];
                    }
                }
                for j in 0..=i {
                    let mut s = self.a[fi][free[j]];
                    for (p, q) in l[i][..j].iter().zip(&l[j][..j]) {
                        s -= p * q;
                    }
                    if i == j {
                        l[i][i] = (s + 1e-4).max(1e-6).sqrt();
                    } else {
                        l[i][j] = s / l[j][j];
                    }
                }
                for j in 0..i {
                    v -= l[i][j] * y[j];
                }
                y[i] = v / l[i][i];
            }
            let mut over = false;
            for i in (0..n).rev() {
                let mut v = y[i];
                for j in i + 1..n {
                    v -= l[j][i] * x[free[j]];
                }
                x[free[i]] = v / l[i][i];
            }
            for &i in &free[..n] {
                if x[i] < low[i] || x[i] > high[i] {
                    x[i] = x[i].clamp(low[i], high[i]);
                    held[i] = true;
                    over = true;
                }
            }
            if !over {
                break;
            }
        }
        for i in 0..FREE {
            x[i] = x[i].clamp(low[i], high[i]);
        }
        x.map(|x| x as f32)
    }
}

/// How far the upper arm, pointing along `d` in the trunk, is out of its range: ways it should not
/// go and by how much. `side` is 1 for the right.
fn beyond(d: Vec3, side: f32) -> [(Vec3, f32); 3] {
    // Behind: a good way hanging, less raised.
    let back = 0.6 - 0.27 * (d.y + 0.8).clamp(0.0, 1.8);
    // Across the chest: far in front, not at all at the side where the trunk is.
    let front = (-d.z * 1.6).clamp(0.0, 1.0);
    let across = 0.06 + 0.56 * front - 0.25 * d.y.max(0.0);
    [
        (Vec3::Z, d.z - back),
        (Vec3::X * -side, -d.x * side - across),
        // Straight up only with the shoulder blade's and the trunk's help.
        (Vec3::Y, d.y - 0.85),
    ]
}

/// The upper arm's turn about itself, and its range where it now points.
fn twist(shoulder: Quat, side: f32) -> (f32, f32, f32) {
    let d = shoulder * Vec3::NEG_Y;
    let swing = Quat::from_rotation_arc(Vec3::NEG_Y, d);
    let t = swing.inverse() * shoulder * Vec3::NEG_Z;
    let out = (d.x * side).clamp(0.0, 1.0);
    (
        (-t.x * side).atan2(-t.z),
        -OUTWARD - deg(38.0) * out,
        INWARD,
    )
}

/// The trunk: turned to the left, bent forward and aside to the right.
fn stoop(q: Quat) -> [f32; 3] {
    let up = q * Vec3::Y;
    let ahead = Quat::from_rotation_arc(up, Vec3::Y) * (q * Vec3::NEG_Z);
    [
        (-ahead.x).atan2(-ahead.z),
        (-up.z).atan2(up.y),
        up.x.atan2(up.y),
    ]
}

const LEAST: [f32; 3] = [-TURN, -BACK, -OVER];
const MOST: [f32; 3] = [TURN, FORE, OVER];

impl Upper {
    /// Whatever is out of its range is put back to the end of it.
    pub fn held(&self) -> Self {
        let mut o = *self;
        let s = stoop(o.trunk);
        if (0..3).any(|n| s[n] < LEAST[n] - 1e-3 || s[n] > MOST[n] + 1e-3) {
            let [turn, fore, over] = [0, 1, 2].map(|n| s[n].clamp(LEAST[n], MOST[n]));
            let up = Vec3::new(over.tan(), 1.0, -fore.tan()).normalize();
            o.trunk = Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(turn);
        }
        for k in 0..2 {
            let side = [1.0, -1.0][k];
            let a = &mut o.arms[k];
            let [raise, forth] = &mut a.collar;
            for (n, x) in [
                (RAISE, raise),
                (FORTH, forth),
                (FLEX, &mut a.flex),
                (ROLL, &mut a.roll),
                (BEND, &mut a.bend),
                (TILT, &mut a.tilt),
                (SLANT, &mut a.slant),
            ] {
                let (least, most) = self.range(k, n);
                *x = x.clamp(least, most);
            }
            // Where one end gives way to another, they are found by turns.
            for _ in 0..12 {
                let d = a.shoulder * Vec3::NEG_Y;
                let worst = beyond(d, side)
                    .into_iter()
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .filter(|(_, by)| *by > 1e-3);
                let Some((way, by)) = worst else { break };
                let along = (way - d * way.dot(d)).normalize_or_zero();
                let most = (1.0 - way.dot(d).powi(2)).max(0.05).sqrt();
                let to = (d - along * (by / most)).normalize_or(Vec3::NEG_Y);
                a.shoulder = (Quat::from_rotation_arc(d, to) * a.shoulder).normalize();
            }
            let (t, least, most) = twist(a.shoulder, side);
            let by = t.clamp(least, most) - t;
            if by != 0.0 {
                a.shoulder = (a.shoulder * Quat::from_rotation_y(side * by)).normalize();
            }
        }
        o
    }

    /// Everything asked of him, as weights on what each freedom should do from here.
    fn asks(&self, t: &Task, s: &Shape, sum: &mut Sum) {
        let trunk_turns = |v: Vec3| [Vec3::X.cross(v), Vec3::Y.cross(v), Vec3::Z.cross(v)];
        let row = |k: usize, trunk: [Vec3; 3], arm: [Vec3; ARM]| {
            let mut d = [(0usize, Vec3::ZERO); TRUNK + ARM];
            for n in 0..3 {
                d[n] = (n, trunk[n]);
            }
            for n in 0..ARM {
                d[TRUNK + n] = (TRUNK + ARM * k + n, arm[n]);
            }
            d
        };
        for k in 0..2 {
            let l = &s.arms[k];
            let e = &t.errands[k];
            if let Some((at, w)) = e.hand {
                let d = row(k, trunk_turns(l.hand), l.moves(Part::Hand, l.hand));
                // What is far off pulls no harder than what is near.
                sum.all(&d, (at - l.hand).clamp_length_max(0.35), w);
            }
            let back = l.back(k);
            for (now, want) in [(l.blade, e.blade), (l.edge, e.edge), (back, e.face)] {
                if let Some((to, w)) = want {
                    let d = row(k, trunk_turns(now), l.turns(now));
                    let angle = now.angle_between(to);
                    let axis = now.cross(to).normalize_or(l.axes[FLEX]);
                    sum.all(&d, axis.cross(now) * angle.min(1.0), w);
                }
            }
        }
        if let Some((gap, ..)) = t.haft {
            // Both fists on one haft.
            let (r, l) = (&s.arms[0], &s.arms[1]);
            let on = self.slide - gap;
            let at = r.hand + r.blade * on;
            let (rm, rt, lm) = (
                r.moves(Part::Hand, r.hand),
                r.turns(r.blade),
                l.moves(Part::Hand, l.hand),
            );
            let mut d = [(0usize, Vec3::ZERO); FREE];
            for (n, x) in trunk_turns(l.hand - at).into_iter().enumerate() {
                d[n] = (n, x);
            }
            for n in 0..ARM {
                d[TRUNK + n] = (TRUNK + n, -(rm[n] + rt[n] * on));
                d[TRUNK + ARM + n] = (TRUNK + ARM + n, lm[n]);
            }
            d[SLIDE] = (SLIDE, -r.blade);
            sum.all(&d, (at - l.hand).clamp_length_max(0.3), t.grips);
            let (lt, gap) = (l.turns(l.blade), r.blade - l.blade);
            for n in 0..ARM {
                d[TRUNK + n].1 = -rt[n];
                d[TRUNK + ARM + n].1 = lt[n];
            }
            for d in &mut d[..3] {
                d.1 = Vec3::ZERO;
            }
            d[SLIDE].1 = Vec3::ZERO;
            sum.all(&d, gap.clamp_length_max(0.8), 5.0);
        }
        self.minds(t, s, sum);
    }

    /// Everything solid about him in this pose.
    fn figure(&self, t: &Task, s: &Shape) -> Figure {
        let half = t.stand.hips.slerp(self.trunk, 0.5);
        let face = self.trunk.slerp(t.stand.look, 0.75);
        let (r, l) = (&s.arms[0], &s.arms[1]);
        Figure {
            arms: [r, l].map(|l| [l.shoulder, l.elbow, l.wrist, l.hand]),
            weapon: solid::weapon(r.hand, r.blade, t.length, t.butt),
            across: solid::across(r.hand, r.blade, r.edge, t.length, t.across),
            both: t.haft.is_some(),
            board: t.board.map(|b| {
                let (face, up) = Board::stands(l.palm * Vec3::NEG_Y, l.palm * Vec3::NEG_Z);
                (b, l.hand, face, up)
            }),
            head: solid::head(s.neck, self.trunk.slerp(face, 0.5), face),
            chest: solid::chest(s.chest, self.trunk),
            waist: solid::waist(Vec3::ZERO, s.chest, half),
            hips: solid::hips(Vec3::ZERO, t.stand.hips),
            thighs: t.stand.thighs.map(|(hip, knee)| solid::thigh(hip, knee)),
            horse: t.stand.horse.map(|(at, way)| solid::horse(at, way)),
        }
    }

    /// How fast two things come apart with each freedom.
    fn parting(&self, t: &Task, s: &Shape, touch: &Touch) -> [f32; FREE] {
        let mut d = [0.0; FREE];
        for (of, p, sign) in [
            (touch.of.0, touch.at.0, 1.0),
            (touch.of.1, touch.at.1, -1.0),
        ] {
            if matches!(of, Of::Legs | Of::Else) {
                continue;
            }
            for (n, axis) in Vec3::AXES.into_iter().enumerate() {
                d[n] += sign * axis.cross(p).dot(touch.way);
            }
            if let Of::Arm(k, part) = of {
                let part = [Part::Elbow, Part::Fore, Part::Hand][part];
                let moves = s.arms[k].moves(part, p);
                // The board is strapped on: it does not slant in the fist.
                let last = if k == 1 && t.board.is_some() {
                    SLANT
                } else {
                    ARM
                };
                for n in 0..last {
                    d[TRUNK + ARM * k + n] += sign * moves[n].dot(touch.way);
                }
            }
        }
        d
    }

    /// Pushes out whatever is in anything else, by the least turn of the joints that does it, and
    /// no further from where he was than `reach` allows.
    fn part(&mut self, t: &Task, crowd: &[(&'static str, Solid)], from: Option<(&Upper, f32)>) {
        for _ in 0..4 {
            let s = self.shape();
            let mut rows: Vec<([f32; FREE], f32, f32)> = Vec::new();
            let mut opens = |touch: Touch| {
                if touch.deep > 0.002 {
                    let d = self.parting(t, &s, &touch);
                    let gives: f32 = d.iter().enumerate().map(|(n, x)| x * x * ease(n)).sum();
                    if gives > 1e-4 {
                        rows.push((d, touch.deep, gives));
                    }
                }
            };
            let figure = self.figure(t, &s);
            figure.touches(0.0, &mut opens);
            if !crowd.is_empty() {
                figure.meets(crowd, 0.0, &mut opens);
            }
            if rows.is_empty() {
                return;
            }
            let (mut low, mut high) = self.room(t);
            if let Some((was, dt)) = from {
                for (n, gone) in was.to(self).into_iter().enumerate() {
                    let most = fast(n) * dt;
                    low[n] = low[n].max((-most - gone).min(0.0));
                    high[n] = high[n].min((most - gone).max(0.0));
                }
            }
            let mut x = [0.0f32; FREE];
            let mut pressed = vec![0.0f32; rows.len()];
            for _ in 0..16 {
                for ((d, deep, gives), p) in rows.iter().zip(&mut pressed) {
                    let gone: f32 = d.iter().zip(&x).map(|(a, b)| a * b).sum();
                    let more = ((deep - gone) / gives).max(-*p);
                    *p += more;
                    for n in 0..FREE {
                        x[n] = (x[n] + d[n] * ease(n) * more).clamp(low[n], high[n]);
                    }
                }
            }
            *self = self.moved(&x.map(|x| x.clamp(-0.35, 0.35))).held();
        }
    }

    /// What is comfortable, and the ends of the joints' ranges.
    fn minds(&self, t: &Task, s: &Shape, sum: &mut Sum) {
        let stoop = stoop(self.trunk);
        // The trunk as asked.
        let up = log(self.trunk.inverse());
        for (n, by) in up.to_array().into_iter().enumerate() {
            sum.one(n, by, [2.6, 1.1, 2.6][n]);
        }
        for (n, axis) in [Vec3::Y, Vec3::NEG_X, Vec3::NEG_Z].into_iter().enumerate() {
            let by = stoop[n].clamp(LEAST[n], MOST[n]) - stoop[n];
            if by != 0.0 {
                let d = [(0, axis * axis.x), (1, axis * axis.y), (2, axis * axis.z)];
                sum.all(&d, axis * by, 14.0);
            }
        }
        for k in 0..2 {
            let side = [1.0f32, -1.0][k];
            let (a, l, at) = (&self.arms[k], &s.arms[k], TRUNK + ARM * k);
            let now = [
                a.collar[0],
                a.collar[1],
                0.0,
                0.0,
                0.0,
                a.flex,
                a.roll,
                a.bend,
                a.tilt,
                a.slant,
            ];
            let d = a.shoulder * Vec3::NEG_Y;
            let (turned, ..) = twist(a.shoulder, side);
            for n in 0..ARM {
                let mut ease = EASE[n] - now[n];
                match n {
                    // The shoulder blade goes with the arm.
                    RAISE => ease += 0.42 * (d.y + 0.35).max(0.0),
                    FORTH => ease += 0.3 * (-d.z - 0.5).max(0.0) - 0.25 * d.z.max(0.0),
                    TWIST => ease = -turned * side,
                    // An empty hand turns its palm in and down and hangs from the wrist.
                    ROLL if t.errands[k].blade.is_none() && t.haft.is_none() => ease += 0.5,
                    BEND if t.errands[k].blade.is_none() && t.haft.is_none() => ease += 0.15,
                    _ => {}
                }
                sum.one(at + n, ease, minds(t)[n]);
            }
            // The upper arm hangs, a little out and forward.
            let hang = self.trunk * Vec3::new(0.32 * side, -0.9, -0.25).normalize();
            let now = l.upper * Vec3::NEG_Y;
            let turns = |v: Vec3| [0, 1, 2].map(|n| (at + SWING + n, l.axes[SWING + n].cross(v)));
            sum.all(&turns(now), (hang - now) * 0.6, 0.42);
            if let Some((to, w)) = t.errands[k].elbow {
                sum.all(&turns(now), (to - now).clamp_length_max(0.8), w);
            }
            // An elbow over the shoulder is for a hand that is up there.
            let low = t.errands[k].hand.map_or(0.0, |(at, _)| l.shoulder.y - at.y);
            let up = (now.y + 0.1).max(0.0) * (low * 8.0).clamp(0.0, 1.0);
            if up > 0.0 {
                let d = turns(now).map(|(n, x)| (n, Vec3::Y * x.y));
                sum.all(&d, Vec3::NEG_Y * up.min(0.3), LOW);
            }
            for (way, by) in beyond(d, side) {
                if by > -0.02 {
                    let way = self.trunk * way;
                    let d = turns(now).map(|(n, x)| (n, way * x.dot(way)));
                    sum.all(&d, -way * (by + 0.02), 16.0);
                }
            }
        }
        if t.haft.is_some() {
            sum.one(SLIDE, -self.slide, 0.8);
        } else {
            sum.one(SLIDE, -self.slide, 10.0);
        }
    }

    /// How far each freedom may go from here before its range ends.
    fn room(&self, t: &Task) -> ([f32; FREE], [f32; FREE]) {
        let (mut low, mut high) = ([-0.6f32; FREE], [0.6f32; FREE]);
        for k in 0..2 {
            let a = &self.arms[k];
            let at = TRUNK + ARM * k;
            for (n, x) in [
                (RAISE, a.collar[0]),
                (FORTH, a.collar[1]),
                (FLEX, a.flex),
                (ROLL, a.roll),
                (BEND, a.bend),
                (TILT, a.tilt),
                (SLANT, a.slant),
            ] {
                let (least, most) = self.range(k, n);
                low[at + n] = low[at + n].max(least - x).min(0.0);
                high[at + n] = high[at + n].min(most - x).max(0.0);
            }
            let side = [1.0f32, -1.0][k];
            let (now, least, most) = twist(a.shoulder, side);
            let (l, h) = ((least - now).min(0.0), (most - now).max(0.0));
            let (l, h) = if side > 0.0 { (l, h) } else { (-h, -l) };
            low[at + TWIST] = low[at + TWIST].max(l);
            high[at + TWIST] = high[at + TWIST].min(h);
        }
        let (down, up) = t.haft.map_or((0.0, 0.0), |h| (h.1, h.2));
        low[SLIDE] = (-down - self.slide).min(0.0);
        high[SLIDE] = (up - self.slide).max(0.0);
        (low, high)
    }

    /// Settles as well as he can with all the time in the world.
    fn settle(&mut self, t: &Task, rounds: usize) {
        for _ in 0..rounds {
            let s = self.shape();
            let mut sum = Sum::new();
            self.asks(t, &s, &mut sum);
            for n in 0..FREE {
                sum.one(n, 0.0, 0.25);
            }
            let (low, high) = self.room(t);
            let mut d = sum.solve_apart(&low, &high, &self.apart(t, &s, 0.05));
            let most = d.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            if most > 0.4 {
                d = d.map(|x| x * 0.4 / most);
            }
            *self = self.moved(&d).held();
        }
        self.part(t, &[], None);
    }

    /// No joint further from where it was than it turns in `dt`, wherever its range or a push
    /// would have sent it.
    fn unhurried(&mut self, was: &Upper, dt: f32) {
        for (a, was) in self.arms.iter_mut().zip(&was.arms) {
            let turn = log(was.shoulder.inverse() * a.shoulder);
            let most = ARM_TURNS * dt;
            if turn.length() > most {
                let turn = Quat::from_scaled_axis(turn.clamp_length_max(most));
                a.shoulder = (was.shoulder * turn).normalize();
            }
        }
    }

    /// What must not come nearer, or has to open: by how much, no more than `most` at once.
    fn apart(&self, t: &Task, s: &Shape, most: f32) -> Vec<([f32; FREE], f32)> {
        let mut rows = Vec::new();
        self.figure(t, s).touches(WATCH, |touch| {
            let opens = (touch.deep + APART).min(most);
            rows.push((self.parting(t, s, &touch), opens));
        });
        rows
    }

    /// How far this is from all he is asked and from comfort: less is better.
    fn cost(&self, t: &Task) -> f32 {
        let s = self.shape();
        let mut c = 0.0;
        for k in 0..2 {
            let (l, e, a) = (&s.arms[k], &t.errands[k], &self.arms[k]);
            if let Some((at, w)) = e.hand {
                c += (w * at.distance(l.hand)).powi(2);
            }
            for (now, want) in [(l.blade, e.blade), (l.edge, e.edge), (l.back(k), e.face)] {
                if let Some((to, w)) = want {
                    c += (w * now.angle_between(to)).powi(2);
                }
            }
            let (turned, ..) = twist(a.shoulder, [1.0, -1.0][k]);
            for (n, x) in [
                (TWIST, turned),
                (FLEX, a.flex),
                (ROLL, a.roll),
                (BEND, a.bend),
                (TILT, a.tilt),
                (SLANT, a.slant),
            ] {
                c += (minds(t)[n] * (x - EASE[n])).powi(2);
            }
            let hang = Vec3::new(0.32 * [1.0, -1.0][k], -0.9, -0.25).normalize();
            c += (0.42 * (a.shoulder * Vec3::NEG_Y - hang).length()).powi(2);
        }
        if let Some((gap, ..)) = t.haft {
            let (r, l) = (&s.arms[0], &s.arms[1]);
            c += (t.grips * (r.hand + r.blade * (self.slide - gap)).distance(l.hand)).powi(2);
            c += (5.0 * r.blade.angle_between(l.blade)).powi(2);
        }
        self.figure(t, &s)
            .touches(0.0, |touch| c += (120.0 * touch.deep.max(0.0)).powi(2));
        c
    }
}

/// A pose worked out beforehand, and which movement it is of.
#[derive(Clone, Copy, Debug)]
pub struct Planned {
    pub pose: Upper,
    /// How firmly to aim the actual point during this part of a blow.
    pub aim_point: f32,
    /// Another number for every movement that does not begin where the last one is.
    pub movement: u32,
    /// How quickly he comes over from the last one, a second.
    pub haste: f32,
    /// How far up he aims, radians.
    pub pitch: f32,
    /// He only walks or stands: his arms give way to his legs without haste.
    pub easy: bool,
}

/// The upper body as it is seen: on its way through a planned movement, or after what the joints
/// find for themselves where nothing is planned. It never jumps: whatever it was off when a
/// movement began it loses smoothly, with the speed it had.
#[derive(Clone, Debug, Default)]
pub struct Moving {
    pub at: Upper,
    seeking: Seeking,
    speed: [f32; FREE],
    /// How far he still is from the movement, and how fast that goes.
    off: ([f32; FREE], [f32; FREE]),
    was: Upper,
    /// Residual point adjustment and its velocity, including interrupted attacks.
    aiming: Option<([f32; FREE], [f32; FREE])>,
    /// What keeps him out of himself where nothing is planned for it, between one movement and
    /// the next, and how fast that goes.
    clear: ([f32; FREE], [f32; FREE]),
    /// What keeps him out of others.
    makes_room: ([f32; FREE], [f32; FREE]),
    movement: Option<u32>,
    placed: bool,
    /// What of others stands about him, for his arms to give way to.
    pub(crate) crowd: Vec<(&'static str, Solid)>,
    /// Only writes down what is asked.
    pub(crate) tape: Option<Vec<Task>>,
}

/// How quickly he goes after a pose that he has to find as he goes, a second.
const SOFT: f32 = 36.0;
/// No planned movement turns a joint faster, radians a second: this is another pose.
const LEAP: f32 = 45.0;

/// How quickly he gives way to what he would touch, a second, and how much more so when he has
/// far to go, a radian.
const GIVES: (f32, f32) = (80.0, 280.0);
/// And as he walks.
const GIVES_WALKING: (f32, f32) = (26.0, 0.0);

/// And to others: they move as well, so he makes room for them slowly, or both would shake.
const GIVES_OTHERS: f32 = 16.0;

/// `off` and its speed `dt` later, drawn to nothing without swinging over.
pub(crate) fn settled(off: &mut f32, v: &mut f32, haste: f32, dt: f32) {
    let k = *v + haste * *off;
    let fades = (-haste * dt).exp();
    *off = (*off + k * dt) * fades;
    *v = (k - haste * (*off / fades)) * fades;
}

impl Moving {
    /// Nothing planned: the joints find their way to what is asked, and he comes softly after
    /// them, without a tremble.
    pub fn go(&mut self, t: &Task, dt: f32) {
        if let Some(tape) = &mut self.tape {
            tape.push(*t);
            return;
        }
        if self.placed && self.movement.is_some() {
            self.seeking.take(&self.at, self.speed);
        }
        self.seeking.go(t, dt);
        if !self.placed {
            self.at = self.seeking.at;
            self.placed = true;
        }
        self.movement = None;
        self.aiming = None;
        let was = self.at;
        let mut off = self.seeking.at.to(&was);
        let mut v = self.speed;
        for (off, v) in off.iter_mut().zip(&mut v) {
            settled(off, v, SOFT, dt);
        }
        let mut goes = self.seeking.at.moved(&off).held();
        goes.strapped = t.board.is_some();
        self.at = self.cleared(goes, t, GIVES, dt);
        self.speed = was.to(&self.at).map(|x| x / dt.max(1e-4));
    }

    /// Out of whatever he would touch, softly.
    fn cleared(&mut self, goes: Upper, t: &Task, gives: (f32, f32), dt: f32) -> Upper {
        let mut aside = goes;
        if !self.crowd.is_empty() {
            aside.part(t, &self.crowd, None);
        }
        let want = goes.to(&aside);
        for n in 0..FREE {
            let (off, v) = (&mut self.makes_room.0[n], &mut self.makes_room.1[n]);
            let mut left = *off - want[n];
            settled(&mut left, v, GIVES_OTHERS, dt);
            *off = left + want[n];
        }
        let goes = goes.moved(&self.makes_room.0).held();
        let mut apart = goes;
        apart.part(t, &[], None);
        let want = goes.to(&apart);
        let far = (0..FREE).fold(0.0f32, |m, n| m.max((self.clear.0[n] - want[n]).abs()));
        let haste = gives.0 + gives.1 * far.min(0.25);
        for n in 0..FREE {
            let mut off = self.clear.0[n] - want[n];
            settled(&mut off, &mut self.clear.1[n], haste, dt);
            self.clear.0[n] = off + want[n];
        }
        goes.moved(&self.clear.0).held()
    }

    /// On through a planned movement. `right` is his right hand's side as he aims.
    pub fn follow(&mut self, p: &Planned, t: &Task, right: Vec3, dt: f32) {
        let pose = p.pose.aimed(right, p.pitch);
        let dt = dt.max(1e-4);
        if !self.placed {
            (self.at, self.was, self.placed) = (pose, pose, true);
            self.at.part(t, &[], None);
            self.clear.0 = pose.to(&self.at);
            self.movement = Some(p.movement);
            return;
        }
        let leap = self
            .was
            .to(&pose)
            .iter()
            .any(|x| x.abs() > LEAP * dt + 0.02);
        if self.movement != Some(p.movement) || leap {
            self.off = (pose.to(&self.at), self.speed);
            self.clear = Default::default();
            self.movement = Some(p.movement);
        }
        for n in 0..FREE {
            settled(&mut self.off.0[n], &mut self.off.1[n], p.haste, dt);
        }
        let was = self.at;
        let mut goes = pose.moved(&self.off.0).held();
        if p.aim_point > 0.0 || self.aiming.is_some() {
            let mut aligned = goes;
            if p.aim_point > 0.0 {
                aligned.aim_point(t, p.aim_point);
            }
            let desired = goes.to(&aligned);
            let (offset, speed) = self.aiming.get_or_insert_with(Default::default);
            for (n, want) in desired.iter().enumerate() {
                let mut off = offset[n] - want;
                settled(&mut off, &mut speed[n], 42.0, dt);
                offset[n] = off + want;
            }
            goes = goes.moved(offset).held();
            if p.aim_point == 0.0 && offset.iter().chain(speed.iter()).all(|x| x.abs() < 1e-5) {
                self.aiming = None;
            }
        }
        if let Some((gap, down, up)) = t.haft {
            goes.grasp(gap, down, up);
        }
        let gives = if p.easy { GIVES_WALKING } else { GIVES };
        self.at = self.cleared(goes, t, gives, dt);
        self.speed = was.to(&self.at).map(|x| x / dt);
        self.was = pose;
    }
}

impl Upper {
    /// Correct the tip through the arm, so the fingers and the weapon stay together.
    /// The existing clearance and two-hand constraints still get the final say.
    fn aim_point(&mut self, task: &Task, weight: f32) {
        let Errand {
            hand: Some((hand, _)),
            blade: Some((blade, _)),
            ..
        } = task.errands[0]
        else {
            return;
        };
        let limb = self.shape().arms[0];
        let tip = limb.hand + limb.blade * task.length;
        let error = hand + blade * task.length - tip;
        if error.length_squared() < 0.02 * 0.02 {
            return;
        }
        let mut sum = Sum::new();
        for n in 0..FREE {
            sum.one(n, 0.0, 0.18);
        }
        for (point, by, importance) in [(tip, error, 1.0), (limb.hand, hand - limb.hand, 1.5)] {
            let moves = limb.moves(Part::Hand, point);
            let d: [_; ARM] = std::array::from_fn(|i| (TRUNK + i, moves[i]));
            sum.all(&d, by, importance);
        }
        let (low, high) = self.room(task);
        let change = sum
            .solve_apart(&low, &high, &self.apart(task, &self.shape(), 0.02))
            .map(|x| x.clamp(-0.06, 0.06) * weight);
        *self = self.moved(&change).held();
    }

    /// The left hand to its place on the haft, by shoulder and elbow: between two poses that both
    /// hold it, it would let go a little.
    fn grasp(&mut self, gap: f32, down: f32, up: f32) {
        self.slide = self.slide.clamp(-down, up);
        for _ in 0..4 {
            let s = self.shape();
            let (r, l) = (&s.arms[0], &s.arms[1]);
            let off = r.hand + r.blade * (self.slide - gap) - l.hand;
            // As planned it holds well enough.
            let off = off * crate::smooth((off.length() - 0.015) / 0.03);
            let moves = l.moves(Part::Hand, l.hand);
            let arm = &moves[SWING..=FLEX];
            // The least turn of these joints that does it.
            let mut m = glam::Mat3::from_diagonal(Vec3::splat(4e-4));
            for d in arm {
                m += glam::Mat3::from_cols(*d * d.x, *d * d.y, *d * d.z);
            }
            let by = m.inverse() * off;
            let mut d = [0.0; FREE];
            for (n, x) in arm.iter().enumerate() {
                d[TRUNK + ARM + SWING + n] = x.dot(by).clamp(-0.5, 0.5);
            }
            *self = self.moved(&d);
            let flex = &mut self.arms[1].flex;
            *flex = flex.clamp(RANGE[FLEX].0, RANGE[FLEX].1);
        }
    }

    /// The same, aiming so far up: half with the back, and all of it with the arms.
    fn aimed(&self, right: Vec3, pitch: f32) -> Self {
        if pitch.abs() < 1e-3 {
            return *self;
        }
        let mut o = *self;
        o.trunk = (Quat::from_axis_angle(right, pitch * 0.4) * self.trunk).normalize();
        let up = o.trunk.inverse() * Quat::from_axis_angle(right, pitch) * self.trunk;
        for (k, a) in o.arms.iter_mut().enumerate() {
            if k == 0 || !self.strapped {
                a.shoulder = (up * a.shoulder).normalize();
            }
        }
        o
    }
}

/// Joints that find a pose for themselves: they have speed, and gather and lose it only so fast.
#[derive(Clone, Copy, Debug, Default)]
struct Seeking {
    at: Upper,
    speed: [f32; FREE],
    placed: bool,
    /// How long what he holds has not been where he wants it, seconds, and the way of holding it
    /// he unwinds to when he has got himself into a knot.
    amiss: f32,
    way_out: Option<Upper>,
    /// What was last asked of the hands.
    asked: Option<[Errand; 2]>,
}

/// Of a few ways to begin, the easiest.
fn easiest(t: &Task, rounds: usize) -> Upper {
    starts()
        .into_iter()
        .map(|mut u| {
            u.strapped = t.board.is_some();
            u.settle(t, rounds);
            u
        })
        .min_by(|a, b| a.cost(t).total_cmp(&b.cost(t)))
        .unwrap_or_default()
}

impl Seeking {
    /// Goes on from another pose and speed.
    fn take(&mut self, at: &Upper, speed: [f32; FREE]) {
        *self = Self {
            at: *at,
            speed,
            placed: true,
            ..Self::default()
        };
    }

    /// Going the shortest way can end with the elbow in the air and every joint at its end, the
    /// blade upside down, and no small step better. Then he looks for another way to hold it.
    fn unwind(&mut self, t: &Task, s: &Shape, dt: f32) {
        let (r, e) = (&s.arms[0], &t.errands[0]);
        let (Some((at, _)), Some((blade, firm))) = (e.hand, e.blade) else {
            (self.amiss, self.way_out) = (0.0, None);
            return;
        };
        let off = r.blade.angle_between(blade) > 0.6 || r.hand.distance(at) > 0.14;
        if let Some(to) = &mut self.way_out {
            to.settle(t, 1);
            let left = self
                .at
                .to(to)
                .into_iter()
                .fold(0.0f32, |m, x| m.max(x.abs()));
            self.amiss += dt;
            if left < 0.35 || self.amiss > 0.5 {
                (self.amiss, self.way_out) = (0.0, None);
            }
        } else if !off || firm < 5.0 {
            self.amiss = (self.amiss - dt).clamp(-0.3, 0.0);
        } else {
            self.amiss += dt;
            if self.amiss > 0.1 {
                let best = easiest(t, 10);
                // Not to be tried again at once if there is nothing better.
                self.amiss = if best.cost(t) < self.at.cost(t) * 0.6 {
                    self.way_out = Some(best);
                    0.0
                } else {
                    -0.3
                };
            }
        }
    }

    /// `dt` on, in steps no longer than the joints stay steady in: at sixty a second a fast blow
    /// throws them out of their way.
    fn go(&mut self, t: &Task, dt: f32) {
        if !self.placed {
            self.at = easiest(t, 12);
            self.at.settle(t, 40);
            self.placed = true;
            return;
        }
        // A redraw on resume can have the same timestamp as the previous pose.
        // Keep the joint speeds until there is an interval to measure them over.
        if dt <= 0.0 {
            return;
        }
        let steps = if dt < 0.009 {
            1.0
        } else {
            (dt * 179.0).ceil().min(6.0)
        };
        let from = self.asked.replace(t.errands).unwrap_or(t.errands);
        for n in 1..=steps as usize {
            let part = n as f32 / steps;
            let errands = [0, 1].map(|k| from[k].on_the_way(&t.errands[k], part));
            self.step(&Task { errands, ..*t }, dt / steps);
        }
    }

    fn step(&mut self, t: &Task, dt: f32) {
        self.at.strapped = t.board.is_some();
        let s = self.at.shape();
        let mut sum = Sum::new();
        self.unwind(t, &s, dt);
        if let Some(to) = &self.way_out {
            // Joint by joint, whatever the hand does meanwhile.
            let idly = Task {
                errands: t.errands.map(|e| Errand {
                    hand: e.hand.map(|(at, w)| (at, w * 0.15)),
                    blade: e.blade.map(|(to, w)| (to, w * 0.15)),
                    edge: None,
                    elbow: e.elbow,
                    face: e.face,
                }),
                ..*t
            };
            self.at.asks(&idly, &s, &mut sum);
            for (n, by) in self.at.to(to).into_iter().enumerate() {
                sum.one(n, by, 5.0);
            }
        } else {
            self.at.asks(t, &s, &mut sum);
        }
        let (mut low, mut high) = self.at.room(t);
        // What moves wants to go on moving.
        let slow = 1.0 / (dt * SNAP);
        for n in 0..FREE {
            let part = if n < TRUNK || n == SLIDE {
                5.0
            } else {
                [3.0, 3.0, 2.4, 1.0, 2.4, 1.6, 0.7, 0.8, 0.8, 0.5][(n - TRUNK) % ARM]
            };
            sum.one(n, self.speed[n] * dt * 0.94, part * slow * 0.55);
            let kick = match n {
                0..TRUNK => 300.0,
                SLIDE => 60.0,
                _ => KICK,
            };
            let fast = fast(n);
            let v = self.speed[n];
            let l = (v - kick * dt).max(-fast).min(v.max(0.0)) * dt;
            let h = (v + kick * dt).min(fast).max(v.min(0.0)) * dt;
            // The end of a joint's range stops it however fast it comes.
            if high[n] - low[n] < 1e-7 {
                continue;
            }
            low[n] = l.clamp(low[n], high[n].max(low[n]));
            high[n] = h.clamp(low[n], high[n].max(low[n]));
        }
        let apart = self.at.apart(t, &s, 2.0 * dt);
        let d = sum.solve_apart(&low, &high, &apart);
        let was = self.at;
        self.at = self.at.moved(&d).held();
        self.at.part(t, &[], Some((&was, dt)));
        self.at.unhurried(&was, dt);
        // Better a quick jerk than a blade through a leg.
        let mut deep = 0.0f32;
        let shape = self.at.shape();
        self.at
            .figure(t, &shape)
            .touches(0.0, |touch| deep = deep.max(touch.deep));
        if deep > 0.01 {
            self.at.part(t, &[], Some((&was, 2.5 * dt)));
        }
        self.speed = was.to(&self.at).map(|x| x / dt);
    }
}

/// Ways to begin looking for a pose: arms low, before the chest, raised, across.
fn starts() -> Vec<Upper> {
    let mut all = vec![];
    for (x, z) in [(0.2, 0.3), (0.3, 1.1), (1.2, 0.6), (0.5, 2.2), (-0.4, 1.4)] {
        for turn in [-0.7, 0.2, 1.0] {
            let arm = |side: f32| Arm {
                shoulder: Quat::from_rotation_z(side * x)
                    * Quat::from_rotation_x(z)
                    * Quat::from_rotation_y(side * turn),
                flex: 1.3,
                ..Arm::default()
            };
            all.push(
                Upper {
                    arms: [arm(1.0), arm(-1.0)],
                    ..Upper::default()
                }
                .held(),
            );
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(hand: Vec3, blade: Vec3) -> Task {
        Task {
            errands: [
                Errand {
                    hand: Some((hand, 18.0)),
                    blade: Some((blade.normalize(), 5.0)),
                    ..Errand::default()
                },
                Errand::default(),
            ],
            haft: None,
            grips: GRIPS,
            length: 0.86,
            butt: 0.0,
            across: Across::guard(0.066, 0.095),
            board: None,
            stand: Stand {
                thighs: [1.0, -1.0].map(|x| {
                    let hip = Vec3::new(0.11 * x, 0.0, 0.0);
                    (hip, hip + Vec3::new(0.02 * x, -0.42, -0.06))
                }),
                ..Stand::default()
            },
        }
    }

    #[test]
    fn an_arm_is_read_back_as_it_stands() {
        let mut u = Upper {
            trunk: Quat::from_rotation_y(0.4),
            ..Upper::default()
        };
        for (k, a) in u.arms.iter_mut().enumerate() {
            let side = [1.0, -1.0][k];
            a.shoulder = Quat::from_rotation_z(0.4 * side) * Quat::from_rotation_x(0.6);
            (a.roll, a.bend, a.tilt, a.slant) = (0.5, -0.3, 0.1, 0.3);
        }
        let s = u.shape();
        for (k, side) in [1.0, -1.0].into_iter().enumerate() {
            let l = &s.arms[k];
            let (finger, thumb) = (l.palm * Vec3::NEG_Y, l.palm * Vec3::NEG_Z);
            let at = [l.shoulder, l.elbow, l.wrist];
            let o = Arm::read(side, u.trunk, s.chest, at, finger, thumb);
            assert!(o.wrung(side).iter().all(|x| *x < 0.01), "{o:?}");
            let a = &u.arms[k];
            assert!(a.shoulder.angle_between(o.shoulder) < 0.01, "{a:?} {o:?}");
            let off = [
                a.flex - o.flex,
                a.roll - o.roll,
                a.bend - o.bend,
                a.tilt - o.tilt,
            ];
            assert!(off.iter().all(|x| x.abs() < 0.01), "{a:?} {o:?}");
        }
    }

    #[test]
    fn joints_move_things_the_way_they_say() {
        let mut u = Upper::default();
        for a in &mut u.arms {
            a.shoulder = Quat::from_euler(glam::EulerRot::XYZ, 0.7, 0.3, 0.4);
            a.roll = 0.5;
            a.bend = 0.3;
        }
        let s = u.shape();
        for k in 0..2 {
            let l = &s.arms[k];
            let (m, t) = (l.moves(Part::Hand, l.hand), l.turns(l.blade));
            for n in 0..ARM {
                let mut d = [0.0; FREE];
                d[TRUNK + ARM * k + n] = 1e-3;
                let o = &u.moved(&d).shape().arms[k];
                assert!(((o.hand - l.hand) / 1e-3 - m[n]).length() < 0.02, "{k} {n}");
                assert!(
                    ((o.blade - l.blade) / 1e-3 - t[n]).length() < 0.02,
                    "{k} {n}"
                );
            }
        }
    }

    #[test]
    fn a_hand_reaches_what_an_arm_can_and_never_wrings_itself_for_the_rest() {
        let mut m = Moving::default();
        let t = task(Vec3::new(0.25, 0.18, -0.35), Vec3::new(-0.2, 0.7, -0.6));
        for _ in 0..120 {
            m.go(&t, 1.0 / 120.0);
        }
        let l = m.at.shape().arms[0];
        assert!(l.hand.distance(t.errands[0].hand.unwrap().0) < 0.03);
        // Behind his own neck, blade into his back: he goes as far as he can.
        let t = task(Vec3::new(-0.3, 0.48, 0.3), Vec3::new(0.3, -1.0, 0.0));
        for _ in 0..240 {
            m.go(&t, 1.0 / 120.0);
            assert_eq!(m.at.held().to(&m.at).map(|x| x.abs() < 0.02), [true; FREE]);
        }
    }
}
