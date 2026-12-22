//! The body as it stands: hips, trunk, head, arms reaching for the weapon and feet that step.
//! Joints are world positions with the figure's own proportions; the rules strike at these, the
//! greybox draws them as sticks and [`crate::rig`] dresses them.

use crate::arm::{Arm, Ease, Reach, Stand, Strain, Trunk};
use crate::ragdoll::{Blow, Ragdoll};
use crate::rig::Held;
use glam::{Quat, Vec3};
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
/// Seconds between two looks for an easier pose.
const SEEK: f32 = 1.0 / 60.0;
const REST: f32 = 1.0 / 12.0;
const PELVIS: f32 = 0.944;
const ANKLE: f32 = 0.073;
/// The saddle lies a little behind the middle of the horse.
const SEAT_BACK: f32 = 0.19;
const CHEST: Vec3 = Vec3::new(0.0, 0.352, 0.053);
const NECK: Vec3 = Vec3::new(0.0, 0.209, -0.061);
const HEAD: Vec3 = Vec3::new(0.0, 0.096, -0.032);
const SHOULDER: Vec3 = Vec3::new(0.196, 0.105, -0.068);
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
    /// Toward the fingers, and the axis of what each fist holds.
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
    /// How far each hand swings with the stride.
    pub sway: [f32; 2],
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
            slide: None,
            twist: 0.0,
            sink: 0.0,
            lean: (0.0, 0.0),
            kick: 0.0,
            air: None,
            shift: 0.0,
            sway: [0.0; 2],
            fallen: false,
            rising: None,
            ground: 0.0,
            seat: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Foot {
    at: Vec3,
    from: Vec3,
    /// Progress of a step, or 1 when planted.
    t: f32,
    /// How far the toes point down, radians: up on them as the foot leaves, heel first as it lands.
    dip: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Body {
    feet: [Foot; 2],
    /// The stride: its phase in cycles of both legs, and how much he is under way, 0..1.
    beat: f32,
    going: f32,
    was_vel: Vec3,
    surge: Vec3,
    /// How he left the saddle or his feet, if something threw him: speed and spin.
    thrown: Option<(Vec3, Vec3)>,
    /// How he lay when he began to get up.
    lay: Option<(Joints, Frames)>,
    placed: bool,
    twist: f32,
    lean: (f32, f32),
    sink: f32,
    /// A jolt from a blow, springing back.
    jolt: Vec3,
    jolt_v: Vec3,
    /// The trunk's turn from a blow, as axis times angle, and the knees giving under it.
    whip: Vec3,
    whip_v: Vec3,
    sag: f32,
    sag_v: f32,
    shift: f32,
    /// Where the arms are at ease, sought a few dozen times a second, and how they stand now.
    sought: Ease,
    ease: Ease,
    seek_in: f32,
    eased: bool,
    /// The joints have been somewhere before.
    moving: bool,
    /// Hands, grips and twist at the last look.
    seen: ([Vec3; 2], [Vec3; 2], f32),
    /// The last blow, and the joints a moment before the present ones: how he falls.
    blow: Blow,
    blow_age: f32,
    before: (Joints, f32),
    fall: Option<Box<Ragdoll>>,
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

fn toward(current: f32, target: f32, rate: f32, dt: f32) -> f32 {
    current + (target - current) * (1.0 - (-rate * dt).exp())
}

impl Body {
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

    /// How his arms stand, right and left; `held` says which of them hold something.
    pub fn strain(&self, held: [bool; 2]) -> [Strain; 2] {
        let j = &self.joints;
        let trunk = Trunk {
            turn: self.frames.trunk,
            pelvis: j.pelvis,
            neck: j.neck,
        };
        [0, 1].map(|k| {
            let arm = Arm {
                shoulder: j.shoulder[k],
                elbow: j.elbow[k],
                wrist: j.wrist[k],
                finger: self.frames.fingers[k],
            };
            let grip = held[k].then_some(self.frames.grip[k]);
            arm.strain(grip, &trunk, [1.0, -1.0][k])
        })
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

    /// Forgets where the feet stood: the body was put somewhere else.
    pub fn lift(&mut self) {
        self.placed = false;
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
        let speed = flat.length();
        // Leaning into a start and back against a stop.
        let gain = ((flat - self.was_vel) / dt.max(1e-3)).clamp_length_max(14.0);
        self.was_vel = flat;
        self.surge += (gain * 0.014 - self.surge) * (1.0 - (-7.0 * dt).exp());
        if i.seat.is_none() {
            self.step(i, fwd, right, dt);
        }
        let run = ((speed - 1.4) / 2.6).clamp(0.0, 1.0);
        // The hip goes forward with its leg, the shoulder against it.
        let swing =
            (self.beat * PI * 2.0).cos() * self.going * if i.seat.is_some() { 0.0 } else { 1.0 };
        let ahead = if flat.dot(fwd) < -0.2 { -swing } else { swing };
        let mut hips =
            Quat::from_rotation_y(i.yaw + self.twist * 0.45 + ahead * (0.1 + 0.08 * run));
        let mut pelvis;
        if let Some(seat) = i.seat {
            let bounce = (seat.beat * PI * 2.0).sin() * 0.035 * seat.pace;
            hips = Quat::from_rotation_y(seat.heading);
            pelvis = i.pos + hips * Vec3::new(0.0, seat.height + bounce, SEAT_BACK);
        } else {
            let mid = (self.feet[0].at + self.feet[1].at) * 0.5;
            // Standing, the weight hangs between the feet; under way it rides over the steps.
            let hang = 0.4 * (1.0 - self.going);
            pelvis = i.pos.lerp(Vec3::new(mid.x, i.pos.y, mid.z), hang);
            // Walking he is highest over the standing leg, running he sinks into it.
            let over = ((self.beat - duty(speed) * 0.5) * PI * 4.0).cos();
            let bob = over * (0.014 - 0.042 * run) * self.going;
            let low = self.sink + self.sag.clamp(0.0, 0.16) + (0.02 + 0.035 * run) * self.going;
            pelvis.y = i.pos.y + PELVIS - 0.025 - low + bob;
            // And his weight goes over to it.
            let onto = ((self.beat - duty(speed) * 0.5) * PI * 2.0).cos() * self.going;
            pelvis += right * onto * 0.022 * (1.0 - 0.5 * run);
            pelvis += fwd * self.shift;
        }
        pelvis += self.jolt * 0.35;
        hips = whip.slerp(Quat::IDENTITY, 0.65) * hips;

        let sway = if i.seat.is_some() {
            Vec3::ZERO
        } else {
            // Into the way he goes, but hardly backwards.
            let along = (flat * 0.03 + self.surge).dot(fwd);
            let aside = (flat * 0.018 + self.surge * 0.7).dot(right);
            fwd * if along < 0.0 { along * 0.3 } else { along } + right * aside
        };
        let tilt = Quat::from_axis_angle(right, -(self.lean.1 + sway.dot(fwd)))
            * Quat::from_axis_angle(fwd, self.lean.0 + sway.dot(right));
        let hands = [0, 1].map(|k| {
            let side = [1.0, -1.0][k];
            // Each arm against the leg on its side, higher the faster.
            let go = ahead * side * i.sway[k] * (0.1 + 0.09 * run);
            i.hands[k] + Vec3::new(-0.25 * go.abs(), 0.35 * (-go).max(0.0), go)
        });
        // Hands first: elbows and trunk find where they are at ease with them.
        let reach = Reach {
            at: hands.map(|h| i.pos + turn * h + self.jolt * 0.6),
            grip: i.holds.map(|g| g.map(|g| turn * g)),
            edge: i.edge.map(|e| turn * e),
            slide: i.slide,
        };
        let stand = Stand {
            pelvis,
            yaw: i.yaw + self.twist - ahead * (0.09 + 0.07 * run),
            tilt: whip * tilt,
            fwd,
            right,
            chest: CHEST,
            neck: NECK,
            shoulder: SHOULDER,
            push: self.jolt * 0.7,
        };
        if !i.fallen {
            self.seek_in -= dt;
            let since = REST - self.seek_in;
            // Busy hands are looked after closely, idle ones now and then.
            let moved = (0..2)
                .map(|k| {
                    let axis = |h: Option<Vec3>| h.unwrap_or(Vec3::ZERO);
                    i.hands[k].distance(self.seen.0[k])
                        + 0.3 * axis(i.holds[k]).distance(self.seen.1[k])
                })
                .fold((i.twist - self.seen.2).abs() * 0.2, f32::max);
            if self.seek_in <= 0.0 || since >= SEEK && moved > 0.012 {
                let first = !self.eased;
                // Not everyone in the same tick.
                let odd = (i.pos.x * 7.3 + i.pos.z * 3.1).fract().abs();
                self.seek_in = if first { odd * REST } else { REST };
                self.seen = (i.hands, i.holds.map(|h| h.unwrap_or(Vec3::ZERO)), i.twist);
                self.sought
                    .seek(&stand, &reach, if first { SEEK } else { since.min(REST) });
                if first {
                    self.eased = true;
                    self.ease = self.sought;
                }
            }
            self.ease = self.ease.toward(&self.sought, dt);
        }
        let hung = self.ease.trunk(&stand);
        let trunk = hung.turn;
        let look = Quat::from_rotation_y(i.yaw) * Quat::from_rotation_x(i.pitch * 0.6);
        let j = &mut self.joints;
        j.pelvis = pelvis;
        j.chest = pelvis + trunk * CHEST + self.jolt * 0.7;
        j.neck = j.chest + trunk * NECK + self.jolt * 0.2;
        j.head = j.neck + trunk * HEAD + look * Vec3::new(0.0, 0.055, -0.015);
        let mut fingers = [Vec3::ZERO; 2];
        let mut grips = [Vec3::ZERO; 2];
        for (k, side) in [1.0f32, -1.0].into_iter().enumerate() {
            let grip = i.holds[k].map(|g| turn * g);
            let arm = if self.moving {
                let before = (last.shoulder[k], last.elbow[k]);
                self.ease.arm_after(&stand, &hung, &reach, k, before, dt)
            } else {
                self.ease.arm(&stand, &hung, &reach, k)
            };
            j.shoulder[k] = arm.shoulder;
            j.elbow[k] = arm.elbow;
            j.wrist[k] = arm.wrist;
            j.hand[k] = arm.hand(grip, side);
            fingers[k] = arm.finger;
            // An idle hand hangs with its thumb forward.
            grips[k] = grip.unwrap_or(turn * Vec3::new(-0.3 * side, 0.35, -1.0).normalize());
        }
        for (k, side) in [1.0f32, -1.0].into_iter().enumerate() {
            let hip = pelvis + hips * (HIP * Vec3::new(side, 1.0, 1.0));
            let (mut ankle, mut toe, mut pole);
            if let Some(seat) = i.seat {
                // Knees round the barrel, heels down in the stirrups.
                let h = Quat::from_rotation_y(seat.heading);
                let swing = 0.05 * seat.pace * (seat.beat * PI * 2.0 + 0.6).sin();
                ankle =
                    i.pos + h * Vec3::new(0.36 * side, seat.height - 0.7, SEAT_BACK - 0.14 + swing);
                toe = ankle + h * Vec3::new(0.05 * side, -0.02, -0.14);
                pole = h * Vec3::new(0.75 * side, 0.1, -1.0);
            } else {
                let foot = &self.feet[k];
                // Toes out on guard, straight ahead on the march.
                let out = 0.3 - 0.22 * self.going;
                pole = Quat::from_rotation_y(i.yaw - out * side) * Vec3::NEG_Z;
                // On the ground the foot turns about its toes, in the air about its ankle.
                let (sin, cos) = foot.dip.sin_cos();
                let up = Vec3::Y * (0.128 * sin.max(0.0)) + pole * (0.128 * (1.0 - cos));
                ankle = foot.at + Vec3::Y * ANKLE + up;
                toe = ankle + pole * (0.128 * cos) - Vec3::Y * (0.064 + 0.128 * sin);
                if let Some(rising) = i.air {
                    let tuck = 0.1 + 0.05 * rising.clamp(-2.0, 2.0);
                    ankle =
                        i.pos + right * side * 0.13 - fwd * side * 0.14 + Vec3::Y * (ANKLE + tuck);
                    toe = ankle + pole * 0.12 - Vec3::Y * 0.09;
                }
                if k == 0 && i.kick > 0.0 {
                    let up = (i.kick * PI).sin();
                    let target = i.pos + fwd * 0.95 + Vec3::Y * 0.85;
                    ankle = ankle.lerp(target, up);
                    toe = toe.lerp(target + Vec3::Y * 0.13 + fwd * 0.05, up);
                    pole = pole.lerp(fwd + Vec3::Y * 0.6, up).normalize_or(fwd);
                }
            }
            let (knee, end) = bend(hip, ankle, THIGH, SHIN, pole);
            toe += end - ankle;
            j.hip[k] = hip;
            j.knee[k] = knee;
            j.foot[k] = end;
            j.toe[k] = toe;
        }
        self.moving = true;
        self.frames = Frames {
            hips: tilt.slerp(Quat::IDENTITY, 0.6) * hips,
            trunk,
            head: trunk.slerp(look, 0.75),
            fingers,
            grip: grips,
        };
        if !i.fallen {
            self.before = (last, dt);
            if let (Some(u), Some(_)) = (i.rising, &self.fall) {
                self.get_up(u, last, shown);
            } else {
                self.fall = None;
                self.lay = None;
            }
            return;
        }
        self.lay = None;
        let (before, blow, held) = (self.before, self.blow, self.held);
        let thrown = self.thrown.take();
        let alive = i.rising.is_some();
        let fall = self.fall.get_or_insert_with(|| {
            Box::new(Ragdoll::new(&before.0, &last, before.1, blow, held, thrown))
        });
        fall.alive = alive;
        fall.update(&self.joints, i.ground, dt);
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

    /// From where he lies to how he stands: he gathers his legs under him, pushes off the ground
    /// with the free hand and comes up bowed.
    fn get_up(&mut self, u: f32, last: Joints, shown: Frames) {
        let (from, frames) = *self.lay.get_or_insert((last, shown));
        let ease = |a: f32, b: f32| {
            let t = ((u - a) / (b - a)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let (goal, to) = (self.joints, self.frames);
        let (turned, upright) = (ease(0.0, 0.7), ease(0.15, 1.0));
        let right = to.hips * Vec3::X;
        let bow = Quat::from_axis_angle(right, -0.75 * (u * PI).sin());
        let hips = frames.hips.slerp(to.hips, turned);
        let trunk = frames.trunk.slerp(bow * to.trunk, turned);
        let j = &mut self.joints;
        j.pelvis = from.pelvis.lerp(goal.pelvis, turned);
        j.pelvis.y = from.pelvis.y + (goal.pelvis.y - from.pelvis.y) * upright;
        j.chest = j.pelvis + trunk * CHEST;
        j.neck = j.chest + trunk * NECK;
        let look = frames.head.slerp(to.head, ease(0.1, 0.6));
        j.head = j.neck + trunk * HEAD + look * Vec3::new(0.0, 0.055, -0.015);
        let ground = goal.foot[0].y.min(goal.foot[1].y) - ANKLE;
        for (k, side) in [1.0f32, -1.0].into_iter().enumerate() {
            // One foot under him first, then the other.
            let step = if k == 1 {
                ease(0.05, 0.45)
            } else {
                ease(0.3, 0.8)
            };
            let mut ankle = from.foot[k].lerp(goal.foot[k], step);
            ankle.y = ankle.y.max(ground + ANKLE) + 0.1 * (step * PI).sin();
            let hip = j.pelvis + hips * (HIP * Vec3::new(side, 1.0, 1.0));
            let was = (from.knee[k] - (from.hip[k] + from.foot[k]) * 0.5).normalize_or(Vec3::Y);
            let ahead = hips * Vec3::new(0.35 * side, 0.4, -1.0);
            let (mut knee, end) = bend(hip, ankle, THIGH, SHIN, was.lerp(ahead, turned));
            knee.y = knee.y.max(ground + 0.06);
            (j.hip[k], j.knee[k], j.foot[k]) = (hip, knee, end);
            let toe = (from.toe[k] - from.foot[k]).lerp(goal.toe[k] - goal.foot[k], step);
            j.toe[k] = end + toe.normalize_or(Vec3::NEG_Z) * 0.14;
            j.toe[k].y = j.toe[k].y.max(ground + 0.01);

            let shoulder = j.chest + trunk * (SHOULDER * Vec3::new(side, 1.0, 1.0));
            let lift = ease(0.35, 1.0);
            let mut hand = from.hand[k].lerp(goal.hand[k], lift);
            if k == 1 {
                // The hand that pushes.
                let prop = (shoulder + trunk * Vec3::new(-0.12, -0.3, -0.12)).with_y(ground + 0.05);
                let press = ease(0.0, 0.25) * (1.0 - ease(0.4, 0.7));
                hand = hand.lerp(prop, press);
            }
            hand.y = hand.y.max(ground + 0.05);
            let grip = frames.grip[k]
                .lerp(to.grip[k], lift)
                .normalize_or(to.grip[k]);
            let hint = frames.fingers[k].lerp(to.fingers[k], lift);
            let was = from.elbow[k] - (from.shoulder[k] + from.wrist[k]) * 0.5;
            let out = trunk * Vec3::new(0.6 * side, -0.8, 0.45);
            let out = was.normalize_or(out).lerp(out, ease(0.05, 0.5));
            let arm = Arm::new(shoulder, hand, Some(grip), out, hint, side, 4);
            (j.shoulder[k], j.elbow[k], j.wrist[k]) = (arm.shoulder, arm.elbow, arm.wrist);
            j.elbow[k].y = j.elbow[k].y.max(ground + 0.04);
            j.hand[k] = arm.hand(Some(grip), side);
            self.frames.fingers[k] = arm.finger;
            self.frames.grip[k] = grip;
        }
        self.frames.hips = hips;
        self.frames.trunk = trunk;
        self.frames.head = look;
    }

    /// Under way each leg goes through its cycle: on the ground while the body passes over it,
    /// then off the toes, through behind him with the heel high, and down again ahead. Standing,
    /// the feet stay where they are until the body has moved off them.
    fn step(&mut self, i: &Intent, fwd: Vec3, right: Vec3, dt: f32) {
        let flat = Vec3::new(i.vel.x, 0.0, i.vel.z);
        let speed = flat.length();
        let run = (speed / 4.0).min(1.0);
        let place = |k: usize, wide: f32, long: f32| {
            let side = if k == 0 { 1.0 } else { -1.0 };
            i.pos + right * side * wide - fwd * side * long
        };
        // On guard the feet stand apart, the left leading and the weapon side drawn back.
        let home = |k: usize| place(k, 0.16, 0.17);
        let far = self.feet.iter().any(|f| (f.at - i.pos).length() > 1.6);
        if !self.placed || far {
            self.placed = true;
            for (k, foot) in self.feet.iter_mut().enumerate() {
                *foot = Foot {
                    at: home(k),
                    from: home(k),
                    t: 1.0,
                    dip: 0.0,
                };
            }
        }
        let marching = speed > if self.going > 0.1 { 0.55 } else { 0.8 };
        let going = if marching { 1.0 } else { 0.0 };
        if marching && self.going < 0.05 && self.feet.iter().all(|f| f.t >= 1.0) {
            // The leg left behind goes first.
            let back = |k: usize| (self.feet[k].at - i.pos).dot(flat);
            let first = if back(0) < back(1) { 0.0 } else { 0.5 };
            self.beat = (duty(speed) + first).fract();
        }
        self.going += (going - self.going) * (1.0 - (-9.0 * dt).exp());
        if !marching {
            self.shuffle([home(0), home(1)], i.pos.y, dt);
            return;
        }
        // Steps go shorter to the side and back than ahead.
        let ahead = flat.dot(fwd) / speed;
        let step = (0.4 + 0.2 * speed) * (0.76 + 0.24 * ahead);
        let cycle = 2.0 * step / speed;
        let on = duty(speed);
        self.beat = (self.beat + dt / cycle).fract();
        for (k, f) in self.feet.iter_mut().enumerate() {
            let at = (self.beat + 0.5 * k as f32).fract();
            if at < on {
                if f.t < 1.0 {
                    f.t = 1.0;
                    self.steps = self.steps.wrapping_add(1);
                }
                let u = at / on;
                // Flat at once, and up on the toes over the last third.
                let off = ((u - 0.62) / 0.38).clamp(0.0, 1.0);
                f.dip = -0.22 * (1.0 - u * 7.0).max(0.0) * ahead.max(0.0)
                    + off * off * (0.5 + 0.45 * run) * ahead.max(0.25);
                f.at.y = i.pos.y;
            } else {
                if f.t >= 1.0 {
                    f.from = f.at;
                }
                let u = (at - on) / (1.0 - on);
                f.t = u.min(0.999);
                let left = (1.0 - u) * (1.0 - on) * cycle + on * cycle * 0.4;
                let to = place(k, 0.115 - 0.045 * run, 0.0) + flat * left;
                let go = u * u * (3.0 - 2.0 * u);
                f.at = f.from.lerp(to, go);
                // Heel up behind him, then the knee brings it through.
                let high = (u.powf(0.75) * PI).sin();
                f.at.y = i.pos.y
                    + high
                        * (0.045 + (0.05 + 0.03 * run * run) * speed.min(5.0))
                        * (0.55 + 0.45 * ahead.max(0.0));
                let full = (0.5 + 0.45 * run) * ahead.max(0.25);
                f.dip = full * (1.0 - u * 1.25).max(0.0)
                    - 0.22 * ((u - 0.7) / 0.3).max(0.0) * ahead.max(0.0);
            }
        }
    }

    /// Small steps on the spot, one foot always down.
    fn shuffle(&mut self, home: [Vec3; 2], ground: f32, dt: f32) {
        for (f, home) in self.feet.iter_mut().zip(home) {
            f.dip *= (-12.0 * dt).exp();
            if f.t < 1.0 {
                f.t = (f.t + dt / 0.27).min(1.0);
                f.at = f.from.lerp(home, f.t * f.t * (3.0 - 2.0 * f.t));
                f.at.y = ground + 0.07 * (f.t * PI).sin();
                if f.t >= 1.0 {
                    self.steps = self.steps.wrapping_add(1);
                }
            } else {
                f.at.y += (ground - f.at.y) * (1.0 - (-25.0 * dt).exp());
            }
        }
        if self.feet.iter().all(|f| f.t >= 1.0) {
            let off = [0, 1].map(|k| (home[k] - self.feet[k].at).with_y(0.0).length());
            let k = usize::from(off[1] > off[0]);
            if off[k] > 0.14 {
                self.feet[k].from = self.feet[k].at;
                self.feet[k].t = 0.0;
            }
        }
    }
}

/// The share of its cycle a foot is on the ground: more than half walking, less running.
fn duty(speed: f32) -> f32 {
    let t = ((speed - 1.2) / 2.4).clamp(0.0, 1.0);
    0.62 - 0.25 * t * t * (3.0 - 2.0 * t)
}
