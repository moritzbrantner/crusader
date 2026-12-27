//! The body as it stands: recorded motion for hips, trunk and legs ([`crate::motion`]), feet
//! that stay where they stand, and trunk and arms ([`crate::upper`]) that go after what the hands
//! are to do.
//! Joints are world positions with the figure's own proportions; the greybox draws them as sticks
//! and [`crate::rig`] dresses them.

use crate::motion::{Pose, moves};
use crate::ragdoll::{Blow, Ragdoll, Wall, clearance};
use crate::rig::Held;
use crate::solid::{Across, Board, Solid};
use crate::strokes::{BLOWS, STAB};
use crate::upper::{Errand, GRIPS, Limb, Moving, Planned, Stand, Task};
use glam::{Quat, Vec2, Vec3};
use std::f32::consts::PI;

// Lengths and offsets of the figure's skeleton (assets/figures/skeleton.json); a test holds
// them to it.
pub const UPPER_ARM: f32 = 0.256;
pub const FOREARM: f32 = 0.263;
pub const THIGH: f32 = 0.43;
pub const SHIN: f32 = 0.441;
/// From the wrist to the middle of the closed fist.
pub const FIST: f32 = 0.085;
/// How far off the hand's middle, on the palm's side, a held grip lies.
pub const PALM: f32 = 0.03;
const ANKLE: f32 = 0.073;
/// The ball of the foot over the ground, and how far the ankle is from it.
const BALL: f32 = 0.009;
const SOLE: f32 = 0.143;
/// The saddle lies a little behind the middle of the horse.
const SEAT_BACK: f32 = 0.19;
pub(crate) const CHEST: Vec3 = Vec3::new(0.0, 0.352, 0.053);
pub(crate) const NECK: Vec3 = Vec3::new(0.0, 0.209, -0.061);
pub(crate) const HEAD: Vec3 = Vec3::new(0.0, 0.096, -0.032);
pub(crate) const SHOULDER: Vec3 = Vec3::new(0.196, 0.105, -0.068);
const HIP: Vec3 = Vec3::new(0.11, -0.006, 0.011);

/// Right first in every pair.
#[derive(Clone, Copy, Debug, Default)]
pub struct Joints {
    pub pelvis: Vec3,
    pub chest: Vec3,
    pub neck: Vec3,
    /// The middle of the head.
    pub head: Vec3,
    pub shoulder: [Vec3; 2],
    pub elbow: [Vec3; 2],
    pub wrist: [Vec3; 2],
    /// The middle of the fist.
    pub hand: [Vec3; 2],
    pub hip: [Vec3; 2],
    pub knee: [Vec3; 2],
    pub foot: [Vec3; 2],
    pub toe: [Vec3; 2],
}

impl Joints {
    pub fn all(&self) -> [Vec3; 18] {
        [
            self.pelvis,
            self.chest,
            self.neck,
            self.head,
            self.shoulder[0],
            self.elbow[0],
            self.hand[0],
            self.shoulder[1],
            self.elbow[1],
            self.hand[1],
            self.hip[0],
            self.knee[0],
            self.foot[0],
            self.toe[0],
            self.hip[1],
            self.knee[1],
            self.foot[1],
            self.toe[1],
        ]
    }
}

/// Which way the big parts of the body are turned.
#[derive(Clone, Copy, Debug)]
pub struct Frames {
    pub hips: Quat,
    pub trunk: Quat,
    pub head: Quat,
    /// Toward the fingers, and square across the palm toward the thumb.
    pub fingers: [Vec3; 2],
    pub grip: [Vec3; 2],
}

impl Default for Frames {
    fn default() -> Self {
        Self {
            hips: Quat::IDENTITY,
            trunk: Quat::IDENTITY,
            head: Quat::IDENTITY,
            fingers: [Vec3::NEG_Y; 2],
            grip: [Vec3::NEG_Z; 2],
        }
    }
}

/// In the saddle: where the hips sit above the ground and which way the horse faces.
#[derive(Clone, Copy, Debug)]
pub struct Seat {
    pub height: f32,
    pub heading: f32,
    /// How hard it rides, 0 standing to 1 at the gallop, and the gait's phase in cycles.
    pub pace: f32,
    pub beat: f32,
}

/// What the body plays besides standing and going.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Play {
    #[default]
    Stand,
    /// This one of the recorded blows: stage 0 at rest, 1 drawn back, 2 at the crosshair,
    /// 3 followed through, 4 at rest again.
    Blow { stroke: usize, stage: f32 },
}

/// What the body is asked to do. Hands are in the fighter's own frame (x right, y up, -z
/// forward, feet at the origin).
#[derive(Clone, Copy, Debug)]
pub struct Intent {
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub hands: [Vec3; 2],
    /// The axis of what each hand holds, toward the thumb; none lets it hang open.
    pub holds: [Option<Vec3>; 2],
    /// The way the weapon's leading edge looks.
    pub edge: Option<Vec3>,
    /// Which way his right elbow points from the shoulder, and how much that matters.
    pub elbow: Option<(Vec3, f32)>,
    /// How firmly hands and blade are held to where they are asked, 0..1: a blow that is through
    /// runs out as the arm likes.
    pub firm: f32,
    /// How far what the right hand holds reaches, and sticks out behind it, metres.
    pub length: f32,
    pub butt: f32,
    /// Its crossguard or head.
    pub across: Across,
    /// The shield on his left arm, and the way it is to face.
    pub board: Option<(Board, Vec3)>,
    /// The pose of trunk and arms, if it is worked out: then nothing asked of the hands matters.
    pub plan: Option<Planned>,
    /// How far the left hand may slide down and up the haft both hold.
    pub slide: Option<(f32, f32)>,
    /// Turn of the trunk, radians, positive to the left.
    pub twist: f32,
    /// How far the hips sink into the stance, metres.
    pub sink: f32,
    /// The trunk's lean: (toward the right, forward), radians.
    pub lean: (f32, f32),
    /// 0..1 through a kick.
    pub kick: f32,
    /// Off the ground, metres a second upward.
    pub air: Option<f32>,
    /// How far the hips go ahead of the feet, metres.
    pub shift: f32,
    /// How far each hand goes with the body's own motion.
    pub sway: [f32; 2],
    /// Hands with nothing to do.
    pub loose: [bool; 2],
    pub play: Play,
    /// The blow he plays was stopped, and he recoils.
    pub stopped: bool,
    /// How low he stands for a fight, 0..1.
    pub ready: f32,
    /// No longer holding himself up.
    pub fallen: bool,
    /// Getting up again, 0..1. What he held he still holds.
    pub rising: Option<f32>,
    /// The height of the ground.
    pub ground: f32,
    pub seat: Option<Seat>,
}

impl Default for Intent {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            vel: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            hands: [Vec3::new(0.25, 0.95, -0.1), Vec3::new(-0.25, 0.95, -0.1)],
            holds: [None; 2],
            edge: None,
            elbow: None,
            stopped: false,
            plan: None,
            slide: None,
            firm: 1.0,
            length: 0.0,
            butt: 0.0,
            across: Across::NONE,
            board: None,
            twist: 0.0,
            sink: 0.0,
            lean: (0.0, 0.0),
            kick: 0.0,
            air: None,
            shift: 0.0,
            sway: [0.0; 2],
            loose: [false; 2],
            play: Play::Stand,
            ready: 0.4,
            fallen: false,
            rising: None,
            ground: 0.0,
            seat: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Foot {
    /// The ball of the foot, and the way it points along the ground.
    at: Vec3,
    face: Vec3,
    /// How far it is from where the recording has it, while it is brought there.
    off: Vec3,
    down: bool,
    /// Progress of a step to where he ought to stand.
    hop: Option<f32>,
}

/// The recorded blow the body follows.
#[derive(Clone, Copy, Debug, Default)]
struct Swing {
    stopped: bool,
    /// How much of the body it has, how far it is, and which recordings it is made of.
    share: f32,
    stage: f32,
    from: [f32; BLOWS],
    /// The blow before this one, while it fades.
    past: Option<(f32, Pose, f32)>,
}

#[derive(Clone, Debug, Default)]
pub struct Body {
    feet: [Foot; 2],
    /// The stride: its phase in cycles of both legs, and how much he is under way, 0..1.
    beat: f32,
    going: f32,
    /// Seconds, for breathing.
    clock: f32,
    ready: f32,
    swing: Swing,
    /// How he goes, without the jerks of whoever steers him, and the pose this all came to.
    pace: Vec2,
    pose: Option<Pose>,
    /// Where an empty hand is asked to be, eased.
    put: Option<[Vec3; 2]>,
    /// Where the recording's hands are on the whole, so their swing can be told from it.
    hung: Option<[Vec3; 2]>,
    sway: [f32; 2],
    loose: [f32; 2],
    was_vel: Vec3,
    surge: Vec3,
    /// How he left the saddle or his feet, if something threw him: speed and spin.
    thrown: Option<(Vec3, Vec3)>,
    /// How he lay when he began to get up.
    lay: Option<Limbs>,
    /// Last viable recovery phase when blocked by scenery.
    held_rise: Option<f32>,
    placed: bool,
    twist: f32,
    lean: (f32, f32),
    sink: f32,
    drop: f32,
    /// How far his legs are drawn up for being off the ground, 0..1.
    aloft: f32,
    /// A jolt from a blow, springing back.
    jolt: Vec3,
    jolt_v: Vec3,
    /// The trunk's turn from a blow, as axis times angle, and the knees giving under it.
    whip: Vec3,
    whip_v: Vec3,
    sag: f32,
    sag_v: f32,
    shift: f32,
    /// Trunk and arms, their joints and how they move.
    upper: Moving,
    /// What of others is near him.
    crowd: Vec<(&'static str, Solid)>,
    /// The way what each hand holds points, and the leading edge of the right one's.
    pub point: [Vec3; 2],
    pub edge: Vec3,
    /// How far each hand is closed on something, 0..1, and how that lies in the fist.
    pub clasp: [f32; 2],
    pub slant: [f32; 2],
    /// The last blow, and the joints a moment before the present ones: how he falls.
    blow: Blow,
    blow_age: f32,
    before: (Joints, f32),
    fall: Option<Box<Ragdoll>>,
    walls: Vec<Wall>,
    /// What is in his hands, for when they let go.
    pub held: Held,
    pub joints: Joints,
    pub frames: Frames,
    /// Counts footfalls, for their sound and dust.
    pub steps: u32,
}

/// The middle joint of a two-bone limb bending toward `pole`, and the end it can reach.
pub fn bend(a: Vec3, b: Vec3, upper: f32, lower: f32, pole: Vec3) -> (Vec3, Vec3) {
    let to = b - a;
    let far = to
        .length()
        .clamp((upper - lower).abs() + 0.03, (upper + lower) * 0.998);
    let dir = to.normalize_or(Vec3::NEG_Y);
    let along = (upper * upper - lower * lower + far * far) / (2.0 * far);
    let out = (upper * upper - along * along).max(0.0).sqrt();
    let side = (pole - dir * pole.dot(dir)).normalize_or(dir.any_orthonormal_vector());
    (a + dir * along + side * out, a + dir * far)
}

/// Where a leg from `hip` puts the ankle that is asked for at `to`: the nearer it is to straight,
/// the less it still gives, or the knee would snap as it gets there.
fn stretch(hip: Vec3, to: Vec3) -> Vec3 {
    const SOFT: f32 = 0.03;
    let (way, from) = (to - hip, (THIGH + SHIN) * 0.998 - SOFT);
    let far = way.length();
    if far <= from {
        return to;
    }
    let far = far.max(1e-3);
    hip + way * ((from + SOFT * (1.0 - (-(far - from) / SOFT).exp())) / far)
}

fn toward(current: f32, target: f32, rate: f32, dt: f32) -> f32 {
    current + (target - current) * (1.0 - (-rate * dt).exp())
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Body {
    /// Static scenery for the next fall or recovery. Never moves the soldier.
    pub fn walls(&mut self, walls: impl IntoIterator<Item = Wall>) {
        self.walls.clear();
        self.walls.extend(walls);
    }

    /// The shield on his arm: its fist, the way it faces and its upward edge.
    pub fn board(&self) -> (Vec3, Vec3, Vec3) {
        let (finger, thumb) = (self.frames.fingers[1], self.frames.grip[1]);
        let (face, up) = Board::stands(finger, thumb);
        (self.joints.hand[1], face, up)
    }

    /// A push to the whole trunk.
    pub fn jolt(&mut self, push: Vec3) {
        self.struck(self.joints.chest + Vec3::Y * 0.12, push);
    }

    /// A push at one place: it turns him about his middle as well, and shakes the knees.
    pub fn struck(&mut self, at: Vec3, push: Vec3) {
        self.jolt_v += push * 0.8;
        let arm = at - self.joints.pelvis - Vec3::Y * 0.2;
        self.whip_v += (arm.cross(push) * 7.0).clamp_length_max(6.0);
        self.sag_v += push.length().min(2.5) * 0.35;
        self.blow = Blow { at, push };
        self.blow_age = 0.0;
    }

    /// Off his feet or out of the saddle, at this speed and spinning so.
    pub fn throw(&mut self, speed: Vec3, spin: Vec3) {
        self.thrown = Some((speed, spin));
        self.fall = None;
    }

    /// Whether something struck him just now.
    pub fn smarting(&self) -> bool {
        self.blow_age < 0.2 && self.blow.push != Vec3::ZERO
    }

    /// The things that fell from his hands, once he has fallen himself.
    pub fn dropped(&self) -> Option<Held> {
        self.fall.as_ref().filter(|f| !f.alive).map(|f| f.held())
    }

    /// What the arms are asked for from now on is written down instead of done.
    pub(crate) fn rehearse(&mut self) {
        self.upper.tape = Some(vec![]);
    }

    pub(crate) fn rehearsed(&mut self) -> Vec<Task> {
        self.upper.tape.take().unwrap_or_default()
    }

    /// What of others stands about him, in the world: his arms and what they hold give way to it.
    pub fn beset(&mut self, by: impl Iterator<Item = (&'static str, Solid)>) {
        self.crowd.clear();
        self.crowd.extend(by);
    }

    /// Forgets where the feet stood: the body was put somewhere else.
    pub fn lift(&mut self) {
        self.placed = false;
    }

    /// How he would stand here if nothing were in his hands or on his mind: the recordings for
    /// his speed and for what he does, blended.
    fn perform(&mut self, i: &Intent, dt: f32) -> Pose {
        let m = moves();
        self.clock += dt;
        self.ready = toward(self.ready, i.ready, 8.0, dt);
        let s = &mut self.swing;
        if let Play::Blow { stroke, stage } = i.play {
            if stage < s.stage - 0.6 {
                // Another blow out of the last one.
                let (p, legs) = m.blow(s.from, s.stage);
                s.past = (s.share > 0.05).then_some((1.0, p, legs));
                s.stage = 0.0;
                s.from = [0.0; BLOWS];
            }
            let from: [f32; BLOWS] = std::array::from_fn(|k| f32::from(k == stroke));
            let fresh = s.from == [0.0; BLOWS];
            for (a, b) in s.from.iter_mut().zip(from) {
                *a = if fresh { b } else { toward(*a, b, 12.0, dt) };
            }
            // Drawn back as fast as a man can, then with the blade.
            let rate = if stage <= 1.0 { 5.5 } else { 40.0 };
            // Only a blow that was stopped goes back.
            s.stopped = i.stopped;
            let least = if s.stopped { -12.0 * dt } else { 0.0 };
            s.stage += (stage - s.stage).clamp(least, rate * dt);
            s.share = toward(s.share, 1.0, 16.0, dt);
        } else {
            // Through to the end, or back down if it was never let go.
            s.stage = if s.stage > 1.2 && !s.stopped {
                (s.stage + dt * 3.0).min(4.0)
            } else {
                (s.stage - dt * 5.0).max(0.0)
            };
            s.share = toward(s.share, 0.0, 7.0, dt);
        }
        if let Some((share, ..)) = &mut s.past {
            *share -= dt / 0.2;
            if *share <= 0.0 {
                s.past = None;
            }
        }

        let flat = Vec3::new(i.vel.x, 0.0, i.vel.z);
        let own = Quat::from_rotation_y(-i.yaw) * flat;
        self.pace += (Vec2::new(own.x, -own.z) - self.pace) * (1.0 - (-16.0 * dt).exp());
        let speed = self.pace.length();
        // A blow has its own footwork unless he runs into it.
        let busy = s.share;
        let going = smooth(0.25 + 0.9 * busy, 0.9 + 1.1 * busy, speed);
        if self.going < 0.05 && going > 0.0 {
            // The leg left behind goes first.
            let back = |k: usize| (self.feet[k].at - i.pos).dot(flat);
            self.beat = if back(0) < back(1) { 0.55 } else { 0.05 };
        }
        self.going = toward(self.going, going, 10.0, dt);

        let breath = |c: &crate::motion::Clip| (self.clock / c.seconds).fract();
        let easy = m.shield.at(breath(&m.shield));
        let mut pose = easy.toward(&m.guard.at(breath(&m.guard)), self.ready, self.ready);
        if self.going > 0.01 {
            let gait = m.gait(self.pace);
            self.beat = (self.beat + dt / gait.cycle).fract();
            let stride = m.stride(&gait, self.beat);
            pose = pose.toward(&stride, self.going, self.going);
        }
        let s = &self.swing;
        if s.share > 0.005 {
            let (mut blow, mut legs) = m.blow(s.from, s.stage);
            if let Some((share, past, had)) = &s.past {
                let t = share * share * (3.0 - 2.0 * share);
                blow = blow.toward(past, t, t);
                legs += (had - legs) * t;
            }
            pose = pose.toward(&blow, s.share * legs * (1.0 - 0.9 * self.going), s.share);
        }
        if let (Some(was), true) = (&self.pose, self.placed) {
            pose = was.follow(&pose, dt);
        }
        self.pose = Some(pose);
        pose
    }

    /// Feet stand where they came down until the recording lifts them, or until he has moved
    /// so far off them that he must step.
    fn step(&mut self, pose: &Pose, i: &Intent, dt: f32) {
        let turn = Quat::from_rotation_y(i.yaw);
        let goal = [0, 1].map(|k| i.pos + turn * pose.ball[k]);
        let face = pose
            .sole
            .map(|s| (turn * s).with_y(0.0).normalize_or(turn * Vec3::NEG_Z));
        let far = |f: &Foot| (f.at - i.pos).length() > 1.7;
        if !self.placed || self.feet.iter().any(far) {
            self.placed = true;
            for k in 0..2 {
                self.feet[k] = Foot {
                    at: goal[k],
                    face: face[k],
                    down: true,
                    ..Foot::default()
                };
            }
        }
        let off = [0, 1].map(|k| (goal[k] - self.feet[k].at).with_y(0.0).length());
        let worse = usize::from(off[1] > off[0]);
        let both = self.feet.iter().all(|f| f.down);
        let most = 0.13 + 0.25 * self.going;
        for k in 0..2 {
            let f = &mut self.feet[k];
            let on = pose.down[k] > if f.down { 0.35 } else { 0.6 };
            if f.down {
                let strays = off[k] > most && k == worse && both || off[k] > most + 0.3;
                if !on || strays {
                    f.down = false;
                    f.hop = (on && strays).then_some(0.0);
                    f.off = f.at - goal[k];
                } else {
                    let ground = i.pos.y + BALL;
                    f.at.y += (ground - f.at.y) * (1.0 - (-25.0 * dt).exp());
                    // A foot turns on its ball when the leg over it has turned too far.
                    let most = if f.face.angle_between(face[k]) > 0.7 {
                        5.0
                    } else {
                        0.0
                    };
                    f.face = crate::rotate_toward(f.face, face[k], most * dt);
                    continue;
                }
            }
            f.face = crate::rotate_toward(f.face, face[k], 11.0 * dt);
            if let Some(t) = f.hop {
                let t = (t + dt / 0.25).min(1.0);
                f.hop = Some(t);
                f.at = goal[k] + f.off.with_y(0.0) * (1.0 - smooth(0.0, 1.0, t));
                let high = 0.05 + 0.1 * f.off.length().min(0.5);
                f.at.y = i.pos.y + BALL + high * (t * PI).sin();
                f.down = t >= 1.0;
            } else {
                f.off *= (-13.0 * dt).exp();
                f.at = goal[k] + f.off;
                f.at.y = f.at.y.max(i.pos.y + BALL);
                f.down = on;
            }
            if f.down {
                f.hop = None;
                self.steps = self.steps.wrapping_add(1);
            }
        }
    }

    pub fn update(&mut self, i: &Intent, dt: f32) {
        let (last, shown) = (self.joints, self.frames);
        let turn = Quat::from_rotation_y(i.yaw);
        let fwd = turn * Vec3::NEG_Z;
        let right = turn * Vec3::X;
        self.twist = toward(self.twist, i.twist, 16.0, dt);
        self.lean.0 = toward(self.lean.0, i.lean.0, 12.0, dt);
        self.lean.1 = toward(self.lean.1, i.lean.1, 12.0, dt);
        self.sink = toward(self.sink, i.sink, 10.0, dt);
        let aloft = if i.air.is_some() { 1.0 } else { 0.0 };
        self.aloft = toward(self.aloft, aloft, 9.0, dt);
        // The spring is stiff; step it finely however long the frame.
        let n = (dt / 0.01).ceil().clamp(1.0, 10.0);
        for _ in 0..n as usize {
            self.jolt_v += (-self.jolt * 190.0 - self.jolt_v * 15.0) * dt / n;
            self.jolt += self.jolt_v * dt / n;
            self.whip_v += (-self.whip * 130.0 - self.whip_v * 13.0) * dt / n;
            self.whip += self.whip_v * dt / n;
            self.sag_v += (-self.sag * 110.0 - self.sag_v * 14.0) * dt / n;
            self.sag += self.sag_v * dt / n;
        }
        self.jolt = self.jolt.clamp_length_max(0.3);
        self.whip = self.whip.clamp_length_max(0.65);
        self.shift = toward(self.shift, i.shift, 9.0, dt);
        self.blow_age += dt;
        let whip = Quat::from_scaled_axis(self.whip);

        let flat = Vec3::new(i.vel.x, 0.0, i.vel.z);
        // Leaning into a start and back against a stop.
        let gain = ((flat - self.was_vel) / dt.max(1e-3)).clamp_length_max(14.0);
        self.was_vel = flat;
        self.surge += (gain * 0.014 - self.surge) * (1.0 - (-7.0 * dt).exp());
        let mut pose = self.perform(
            &Intent {
                vel: if i.seat.is_some() { Vec3::ZERO } else { i.vel },
                ..*i
            },
            dt,
        );
        let sway = if i.seat.is_some() {
            // In the saddle only the trunk takes part.
            pose.trunk = Quat::IDENTITY.slerp(pose.trunk, 0.6 * self.swing.share);
            Vec3::ZERO
        } else {
            self.step(&pose, i, dt);
            self.surge
        };
        let tilt = Quat::from_axis_angle(right, -(self.lean.1 + sway.dot(fwd)))
            * Quat::from_axis_angle(fwd, self.lean.0 + sway.dot(right));

        let (hips, mut pelvis);
        if let Some(seat) = i.seat {
            let bounce = (seat.beat * PI * 2.0).sin() * 0.035 * seat.pace;
            hips = Quat::from_rotation_y(seat.heading);
            pelvis = i.pos + hips * Vec3::new(0.0, seat.height + bounce, SEAT_BACK);
        } else {
            hips = Quat::from_rotation_y(self.twist * 0.45) * turn * pose.hips;
            pelvis = i.pos + turn * pose.pelvis + fwd * self.shift;
            // The weight hangs over the feet where they are, not where they ought to be.
            let off = |k: usize| (self.feet[k].at - i.pos - turn * pose.ball[k]).with_y(0.0);
            let hang = (off(0) + off(1)).clamp_length_max(0.5);
            pelvis += hang * (0.4 - 0.25 * self.going);
            pelvis.y -= self.sink + self.sag.clamp(0.0, 0.16);
        }
        pelvis += self.jolt * 0.35;
        let hips = whip.slerp(Quat::IDENTITY, 0.65) * tilt.slerp(Quat::IDENTITY, 0.6) * hips;

        // Ankles, soles and knees, before the hips settle on them.
        let mut legs = [(Vec3::ZERO, Vec3::ZERO, Vec3::ZERO); 2];
        for (k, side) in [1.0f32, -1.0].into_iter().enumerate() {
            legs[k] = if let Some(seat) = i.seat {
                // Knees round the barrel, heels down in the stirrups.
                let h = Quat::from_rotation_y(seat.heading);
                let swing = 0.05 * seat.pace * (seat.beat * PI * 2.0 + 0.6).sin();
                let ankle =
                    i.pos + h * Vec3::new(0.36 * side, seat.height - 0.7, SEAT_BACK - 0.14 + swing);
                let toe = ankle + h * Vec3::new(0.05 * side, -0.02, -0.14);
                (ankle, toe, h * Vec3::new(0.75 * side, 0.1, -1.0))
            } else {
                let f = &self.feet[k];
                let flat = pose.sole[k].with_y(0.0).length();
                let sole = f.face * flat + Vec3::Y * pose.sole[k].y;
                let mut toe = f.at;
                let mut ankle = toe - sole.normalize_or(Vec3::NEG_Z) * SOLE;
                let mut pole = (turn * pose.knee[k] + f.face * 0.35).normalize_or(fwd);
                if self.aloft > 0.01 {
                    let tuck = 0.1 + 0.05 * i.air.unwrap_or(0.0).clamp(-2.0, 2.0);
                    let up = Vec3::Y * (ANKLE + tuck);
                    let drawn = i.pos + right * side * 0.13 - fwd * side * 0.14 + up;
                    let point = drawn + pole * 0.12 - Vec3::Y * 0.09;
                    ankle = ankle.lerp(drawn, self.aloft);
                    toe = toe.lerp(point, self.aloft);
                }
                if k == 0 && i.kick > 0.0 {
                    let up = (i.kick * PI).sin();
                    let target = i.pos + fwd * 0.95 + Vec3::Y * 0.85;
                    ankle = ankle.lerp(target, up);
                    toe = toe.lerp(target + Vec3::Y * 0.13 + fwd * 0.05, up);
                    pole = pole.lerp(fwd + Vec3::Y * 0.6, up).normalize_or(fwd);
                }
                (ankle, toe, pole)
            };
        }
        if i.seat.is_none() {
            // Low enough for both legs to reach the feet that stand.
            let mut low = 0.0f32;
            for (k, side) in [1.0f32, -1.0].into_iter().enumerate() {
                if !self.feet[k].down || k == 0 && i.kick > 0.0 || i.air.is_some() {
                    continue;
                }
                let hip = pelvis + hips * (HIP * Vec3::new(side, 1.0, 1.0));
                let to = legs[k].0 - hip;
                let most = (THIGH + SHIN) * 0.995;
                let room = (most * most - to.with_y(0.0).length_squared())
                    .max(0.04)
                    .sqrt();
                low = low.max(-to.y - room);
            }
            self.drop = if low > self.drop {
                toward(self.drop, low.min(0.15), 25.0, dt)
            } else {
                toward(self.drop, low, 12.0, dt)
            };
            pelvis.y -= self.drop.min(0.15);
        }

        // What the recording's hands do about where they mostly are: the swing of the arms and
        // the going of the shoulders.
        if self.swing.share > 0.0 {
            // A free hand covers the chest: ahead as he draws back, by the ribs as he strikes.
            let struck = smooth(1.0, 2.0, self.swing.stage) * smooth(4.0, 3.0, self.swing.stage);
            // Where the sword arm is before the chest itself, it stays low by the ribs.
            let across = 1.0 - self.swing.from[STAB..].iter().sum::<f32>().min(1.0);
            let drawn = Vec3::new(-0.1, -0.25, -0.31).lerp(Vec3::new(0.03, -0.37, -0.17), across);
            for (k, side) in [1.0f32, -1.0].into_iter().enumerate() {
                let kept = drawn.lerp(Vec3::new(0.0, -0.31, -0.15), struck);
                let kept = kept * Vec3::new(side, 1.0, 1.0);
                pose.wrist[k] = pose.wrist[k].lerp(kept, self.swing.share);
            }
        }
        let hand = [0, 1].map(|k| pose.hand(k, CHEST, SHOULDER));
        let mid = self.hung.get_or_insert(hand);
        let mut swings = [0, 1].map(|k| {
            mid[k] = mid[k].lerp(hand[k], 1.0 - (-2.5 * dt).exp());
            hand[k] - mid[k]
        });
        if i.slide.is_some() {
            // Both hold one thing.
            swings = [(swings[0] + swings[1]) * 0.5; 2];
        }
        let was = *self.put.get_or_insert(i.hands);
        let hands = [0, 1].map(|k| {
            self.sway[k] = toward(self.sway[k], i.sway[k], 18.0, dt);
            let free = if i.loose[k] { 1.0 } else { 0.0 };
            self.loose[k] = toward(self.loose[k], free, 9.0, dt);
            let down = pose.trunk * pose.wrist[k].normalize_or(Vec3::NEG_Y);
            let hangs = hand[k] + down * FIST;
            let to = (i.hands[k] + swings[k] * self.sway[k]).lerp(hangs, self.loose[k]);
            if i.holds[k].is_some() {
                return to;
            }
            was[k] + ((to - was[k]) * (1.0 - (-30.0 * dt).exp())).clamp_length_max(6.0 * dt)
        });
        self.put = Some(hands);
        // Trunk and arms go after what the hands are to do, seen from how the trunk is asked to
        // stand: what he turns about with is no work for his arms.
        let base = whip * tilt * Quat::from_rotation_y(self.twist) * turn * pose.trunk;
        let back = base.inverse();
        let root = pelvis + self.jolt * 0.7;
        let axis = i.holds.map(|g| g.map(|g| back * turn * g));
        let errands = [0, 1].map(|k| Errand {
            hand: (k == 0 || i.slide.is_none()).then(|| {
                let at = i.pos + turn * hands[k] + self.jolt * 0.6;
                (
                    back * (at - root),
                    if axis[k].is_some() {
                        20.0 * i.firm
                    } else {
                        14.0
                    },
                )
            }),
            blade: axis[k].map(|a| {
                let left = if i.board.is_some() { 6.0 } else { 3.0 };
                (a, [7.0 * i.firm, left][k])
            }),
            edge: i
                .edge
                .filter(|_| k == 0)
                .map(|e| (back * turn * e, 1.3 * i.firm)),
            elbow: i
                .elbow
                .filter(|_| k == 0)
                .map(|(e, w)| (back * turn * e, w)),
            face: i
                .board
                .filter(|_| k == 1)
                .map(|(_, face)| (back * turn * face, 6.0)),
        });
        let knees = [1.0f32, -1.0].map(|side| {
            let k = usize::from(side < 0.0);
            let hip = pelvis + hips * (HIP * Vec3::new(side, 1.0, 1.0));
            let (knee, _) = bend(hip, stretch(hip, legs[k].0), THIGH, SHIN, legs[k].2);
            (back * (hip - root), back * (knee - root))
        });
        let look = Quat::from_rotation_y(i.yaw) * Quat::from_rotation_x(i.pitch * 0.6);
        let look = look.slerp(turn * pose.head, 0.3);
        let task = Task {
            errands,
            haft: i
                .slide
                .zip(i.holds[0])
                .map(|((down, up), g)| ((i.hands[0] - i.hands[1]).dot(g), down, up)),
            grips: GRIPS,
            length: i.length,
            butt: i.butt,
            across: i.across,
            board: i.board.map(|(b, _)| b),
            stand: Stand {
                hips: (back * hips).normalize(),
                look: (back * look).normalize(),
                thighs: knees,
                horse: i.seat.map(|seat| {
                    let h = Quat::from_rotation_y(seat.heading);
                    (back * (i.pos - root), (back * h).normalize())
                }),
            },
        };
        self.upper.crowd.clear();
        let seen = self.crowd.iter().map(|(n, s)| (*n, s.seen(back, root)));
        self.upper.crowd.extend(seen);
        match &i.plan {
            Some(plan) => self.upper.follow(plan, &task, back * right, dt),
            None => self.upper.go(&task, dt),
        }
        for k in 0..2 {
            let to = f32::from(i.holds[k].is_some());
            self.clasp[k] = toward(self.clasp[k], to, 18.0, dt);
            self.slant[k] = self.upper.at.arms[k].slant;
        }
        let shape = self.upper.at.shape();
        let trunk = base * self.upper.at.trunk;
        let j = &mut self.joints;
        j.pelvis = pelvis;
        j.chest = root + base * shape.chest;
        j.neck = j.chest + trunk * NECK + self.jolt * 0.2;
        j.head = j.neck + trunk * HEAD + look * Vec3::new(0.0, 0.055, -0.015);
        for (k, l) in shape.arms.iter().enumerate() {
            let at = |v: Vec3| root + base * v;
            (j.shoulder[k], j.elbow[k]) = (at(l.shoulder), at(l.elbow));
            (j.wrist[k], j.hand[k]) = (at(l.wrist), at(l.hand));
        }
        let ways = |f: &dyn Fn(&Limb) -> Vec3| [0, 1].map(|k| base * f(&shape.arms[k]));
        let fingers = ways(&|l| l.palm * Vec3::NEG_Y);
        let grips = ways(&|l| l.palm * Vec3::NEG_Z);
        (self.point, self.edge) = (ways(&|l| l.blade), base * shape.arms[0].edge);
        for (k, side) in [1.0f32, -1.0].into_iter().enumerate() {
            let hip = pelvis + hips * (HIP * Vec3::new(side, 1.0, 1.0));
            let (ankle, toe, pole) = legs[k];
            let (knee, end) = bend(hip, stretch(hip, ankle), THIGH, SHIN, pole);
            j.hip[k] = hip;
            j.knee[k] = knee;
            j.foot[k] = end;
            j.toe[k] = toe + end - ankle;
        }
        self.frames = Frames {
            hips,
            trunk,
            head: trunk.slerp(look, 0.75),
            fingers,
            grip: grips,
        };
        if !i.fallen {
            self.before = (last, dt);
            if let (Some(u), Some(_)) = (i.rising, &self.fall) {
                self.get_up(u, i, &last, &shown, dt);
            } else {
                self.fall = None;
                self.lay = None;
                self.held_rise = None;
            }
            return;
        }
        self.lay = None;
        self.held_rise = None;
        let (before, blow, held) = (self.before, self.blow, self.held);
        let thrown = self.thrown.take();
        let alive = i.rising.is_some();
        let fall = self.fall.get_or_insert_with(|| {
            Box::new(Ragdoll::new(&before.0, &last, before.1, blow, held, thrown))
        });
        fall.alive = alive;
        fall.against(&self.joints, i.ground, dt, &self.walls);
        let ease = (fall.age() / 0.16).min(1.0);
        fall.show(&mut self.joints, &mut self.frames, i.ground, dt);
        if ease < 1.0 {
            // Out of the pose he held into the one he falls in.
            let f = &mut self.frames;
            f.hips = shown.hips.slerp(f.hips, ease);
            f.trunk = shown.trunk.slerp(f.trunk, ease);
            f.head = shown.head.slerp(f.head, ease);
            for k in 0..2 {
                f.fingers[k] = shown.fingers[k]
                    .lerp(f.fingers[k], ease)
                    .normalize_or(Vec3::Y);
                f.grip[k] = shown.grip[k].lerp(f.grip[k], ease).normalize_or(Vec3::X);
            }
        }
    }

    /// From where he lies to how he stands, the way it was recorded: up on an elbow, a knee
    /// under him, and off the ground.
    fn get_up(&mut self, u: f32, i: &Intent, last: &Joints, shown: &Frames, dt: f32) {
        // Once clear, catch up with the requested action without jumping
        // straight from the floor into the middle of a stand.
        let previous = self
            .held_rise
            .unwrap_or((u - dt / crate::puppet::RISES).max(0.0));
        let requested = u;
        let u = requested.min(previous + 2.0 * dt);
        self.held_rise = (u < requested).then_some(u);
        let from = *self.lay.get_or_insert_with(|| Limbs::of(last, shown));
        let goal = Limbs::of(&self.joints, &self.frames);
        let clip = &moves().rise;
        let ground = goal.ankle[0].y.min(goal.ankle[1].y) - ANKLE;
        // He turns to face his foe as he rises.
        let lies = from.pelvis - from.head_at;
        let was = (-lies.x).atan2(-lies.z);
        let yaw = was + crate::wrap(i.yaw - was) * smooth(0.25, 0.95, u);
        let turn = Quat::from_rotation_y(yaw);
        let pose = clip.at(u);
        let end = clip.at(1.0).pelvis.with_y(0.0);
        let root = i.pos.with_y(ground) - turn * end * smooth(0.1, 0.9, u);
        let mut way = Limbs {
            pelvis: root + turn * pose.pelvis,
            hips: turn * pose.hips,
            trunk: turn * pose.trunk,
            head: turn * pose.head,
            slack: [Vec3::ZERO; 5],
            ..goal
        };
        for k in 0..2 {
            way.ankle[k] = root + turn * (pose.ball[k] - pose.sole[k]);
            way.sole[k] = turn * pose.sole[k];
            way.knee[k] = turn * pose.knee[k];
            let side = [1.0f32, -1.0][k];
            way.wrist[k] = root + turn * pose.hand(k, CHEST, SHOULDER);
            way.elbow[k] = way.trunk * Vec3::new(0.5 * side, -0.5, 0.7);
        }
        let mut limbs = from
            .toward(&way, smooth(0.0, 0.3, u))
            .toward(&goal, smooth(0.72, 1.0, u));
        // Elbows and knees come round no faster than they can.
        let now = Limbs::of(last, shown);
        for k in 0..2 {
            limbs.elbow[k] = crate::rotate_toward(now.elbow[k], limbs.elbow[k], 14.0 * dt);
            limbs.knee[k] = crate::rotate_toward(now.knee[k], limbs.knee[k], 14.0 * dt);
        }
        limbs.place(&mut self.joints, &mut self.frames, ground);
        if !self.walls.is_empty() {
            if let Some(shift) = clearance(&self.joints, &self.walls) {
                if shift != Vec3::ZERO {
                    limbs.pelvis += shift;
                    for k in 0..2 {
                        limbs.ankle[k] += shift;
                        limbs.wrist[k] += shift;
                    }
                    limbs.place(&mut self.joints, &mut self.frames, ground);
                }
            } else {
                self.held_rise = Some(previous);
                self.joints = *last;
                self.frames = *shown;
            }
        }
    }
}

/// A body by what decides it, so that two can be blended and stay whole.
#[derive(Clone, Copy, Debug)]
struct Limbs {
    pelvis: Vec3,
    hips: Quat,
    trunk: Quat,
    head: Quat,
    head_at: Vec3,
    /// How far a limp man's chest, neck, head and shoulders hang from where his trunk would
    /// hold them.
    slack: [Vec3; 5],
    ankle: [Vec3; 2],
    sole: [Vec3; 2],
    knee: [Vec3; 2],
    wrist: [Vec3; 2],
    elbow: [Vec3; 2],
    fingers: [Vec3; 2],
    grip: [Vec3; 2],
}

impl Limbs {
    /// Chest, neck, head and shoulders on a trunk turned so.
    fn spine(pelvis: Vec3, trunk: Quat, head: Quat) -> [Vec3; 5] {
        let chest = pelvis + trunk * CHEST;
        let neck = chest + trunk * NECK;
        let head = neck + trunk * HEAD + head * Vec3::new(0.0, 0.055, -0.015);
        let shoulder = |side: f32| chest + trunk * (SHOULDER * Vec3::new(side, 1.0, 1.0));
        [chest, neck, head, shoulder(1.0), shoulder(-1.0)]
    }

    fn of(j: &Joints, f: &Frames) -> Self {
        let two = |g: &dyn Fn(usize) -> Vec3| [g(0), g(1)];
        // Where the chest lies says more of the trunk than how it was turned.
        let line = (j.chest - j.pelvis).normalize_or(Vec3::Y);
        let trunk = Quat::from_rotation_arc((f.trunk * CHEST).normalize(), line) * f.trunk;
        let spine = Self::spine(j.pelvis, trunk, f.head);
        Self {
            pelvis: j.pelvis,
            hips: f.hips,
            trunk,
            head: f.head,
            head_at: j.head,
            slack: std::array::from_fn(|k| {
                [j.chest, j.neck, j.head, j.shoulder[0], j.shoulder[1]][k] - spine[k]
            }),
            ankle: j.foot,
            sole: two(&|k| j.toe[k] - j.foot[k]),
            knee: two(&|k| (j.knee[k] - (j.hip[k] + j.foot[k]) * 0.5).normalize_or(Vec3::Y)),
            wrist: j.wrist,
            elbow: two(&|k| {
                (j.elbow[k] - (j.shoulder[k] + j.wrist[k]) * 0.5).normalize_or(Vec3::NEG_Y)
            }),
            fingers: f.fingers,
            grip: f.grip,
        }
    }

    fn toward(&self, o: &Self, t: f32) -> Self {
        let two = |a: [Vec3; 2], b: [Vec3; 2]| [a[0].lerp(b[0], t), a[1].lerp(b[1], t)];
        // Directions go round, not through each other.
        let ways = |a: [Vec3; 2], b: [Vec3; 2]| {
            [0, 1].map(|k| {
                let (a, b) = (a[k].normalize_or(Vec3::Y), b[k].normalize_or(Vec3::Y));
                Quat::IDENTITY.slerp(Quat::from_rotation_arc(a, b), t) * a
            })
        };
        Self {
            pelvis: self.pelvis.lerp(o.pelvis, t),
            hips: self.hips.slerp(o.hips, t),
            trunk: self.trunk.slerp(o.trunk, t),
            head: self.head.slerp(o.head, t),
            head_at: self.head_at.lerp(o.head_at, t),
            slack: [0, 1, 2, 3, 4].map(|k| self.slack[k].lerp(o.slack[k], t)),
            ankle: two(self.ankle, o.ankle),
            sole: ways(self.sole, o.sole),
            knee: ways(self.knee, o.knee),
            wrist: two(self.wrist, o.wrist),
            elbow: ways(self.elbow, o.elbow),
            fingers: ways(self.fingers, o.fingers),
            grip: ways(self.grip, o.grip),
        }
    }

    fn place(&self, j: &mut Joints, f: &mut Frames, ground: f32) {
        j.pelvis = self.pelvis;
        let spine = Self::spine(self.pelvis, self.trunk, self.head);
        [j.chest, j.neck, j.head, j.shoulder[0], j.shoulder[1]] =
            [0, 1, 2, 3, 4].map(|k| spine[k] + self.slack[k]);
        (f.hips, f.trunk, f.head) = (self.hips, self.trunk, self.head);
        for (k, side) in [1.0f32, -1.0].into_iter().enumerate() {
            let hip = j.pelvis + self.hips * (HIP * Vec3::new(side, 1.0, 1.0));
            let mut ankle = self.ankle[k];
            ankle.y = ankle.y.max(ground + 0.05);
            let (mut knee, end) = bend(hip, ankle, THIGH, SHIN, self.knee[k]);
            knee.y = knee.y.max(ground + 0.06);
            (j.hip[k], j.knee[k], j.foot[k]) = (hip, knee, end);
            j.toe[k] = end + self.sole[k].normalize_or(Vec3::NEG_Z) * SOLE;
            j.toe[k].y = j.toe[k].y.max(ground + BALL);

            let shoulder = j.shoulder[k].with_y(j.shoulder[k].y.max(ground + 0.05));
            j.shoulder[k] = shoulder;
            let mut wrist = self.wrist[k];
            wrist.y = wrist.y.max(ground + 0.05);
            let (elbow, wrist) = bend(shoulder, wrist, UPPER_ARM, FOREARM, self.elbow[k]);
            (j.elbow[k], j.wrist[k]) = (elbow, wrist);
            j.elbow[k].y = j.elbow[k].y.max(ground + 0.04);
            f.fingers[k] = self.fingers[k].normalize_or(Vec3::NEG_Y);
            f.grip[k] = self.grip[k].normalize_or(Vec3::X);
            j.hand[k] = wrist + f.fingers[k] * FIST;
            j.hand[k].y = j.hand[k].y.max(ground + 0.025);
        }
    }
}
