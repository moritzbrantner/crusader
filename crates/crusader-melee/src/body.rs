//! The body as it stands: hips, trunk, head, arms reaching for the weapon and feet that step.
//! Joints are world positions with the figure's own proportions; the rules strike at these, the
//! greybox draws them as sticks and [`crate::rig`] dresses them.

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

    fn each(&mut self, f: impl Fn(Vec3) -> Vec3) {
        for p in [
            &mut self.pelvis,
            &mut self.chest,
            &mut self.neck,
            &mut self.head,
        ] {
            *p = f(*p);
        }
        for pair in [
            &mut self.shoulder,
            &mut self.elbow,
            &mut self.wrist,
            &mut self.hand,
            &mut self.hip,
            &mut self.knee,
            &mut self.foot,
            &mut self.toe,
        ] {
            *pair = pair.map(&f);
        }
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
    /// 0 standing to 1 on the ground.
    pub fallen: f32,
    pub fall: Vec3,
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
            twist: 0.0,
            sink: 0.0,
            lean: (0.0, 0.0),
            kick: 0.0,
            air: None,
            fallen: 0.0,
            fall: Vec3::X,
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
}

#[derive(Clone, Debug, Default)]
pub struct Body {
    feet: [Foot; 2],
    placed: bool,
    twist: f32,
    lean: (f32, f32),
    sink: f32,
    /// A jolt from a blow, springing back.
    jolt: Vec3,
    jolt_v: Vec3,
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

/// The way the fingers point when a fist on `forearm` holds something along `grip`: across it,
/// as far as a wrist and a slanting handle allow.
fn fist(forearm: Vec3, grip: Vec3) -> Vec3 {
    let angle = forearm.angle_between(grip);
    let to = angle.clamp(0.95, 2.1);
    if (to - angle).abs() < 1e-3 {
        return forearm;
    }
    let axis = grip
        .cross(forearm)
        .normalize_or(grip.any_orthonormal_vector());
    Quat::from_axis_angle(axis, to) * grip
}

impl Body {
    pub fn jolt(&mut self, push: Vec3) {
        self.jolt_v += push;
    }

    /// Forgets where the feet stood: the body was put somewhere else.
    pub fn lift(&mut self) {
        self.placed = false;
    }

    pub fn update(&mut self, i: &Intent, dt: f32) {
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
        }
        self.jolt = self.jolt.clamp_length_max(0.3);

        let flat = Vec3::new(i.vel.x, 0.0, i.vel.z);
        let speed = flat.length();
        let mut hips = Quat::from_rotation_y(i.yaw + self.twist * 0.45);
        let mut pelvis;
        if let Some(seat) = i.seat {
            let bounce = (seat.beat * PI * 2.0).sin() * 0.035 * seat.pace;
            hips = Quat::from_rotation_y(seat.heading);
            pelvis = i.pos + hips * Vec3::new(0.0, seat.height + bounce, SEAT_BACK);
        } else {
            self.step(i, fwd, right, dt);
            let mid = (self.feet[0].at + self.feet[1].at) * 0.5;
            // The weight hangs between the feet more than over the exact spot stood on.
            pelvis = i.pos.lerp(Vec3::new(mid.x, i.pos.y, mid.z), 0.35);
            let lift = self
                .feet
                .map(|f| (f.t * PI).sin())
                .into_iter()
                .fold(0.0, f32::max);
            // Long strides lower the hips.
            pelvis.y = i.pos.y + PELVIS - 0.025 - self.sink - 0.018 * speed.min(5.0) + 0.03 * lift;
        }
        pelvis += self.jolt * 0.35;

        let sway = if i.seat.is_some() {
            Vec3::ZERO
        } else {
            flat * 0.035
        };
        let tilt = Quat::from_axis_angle(right, -(self.lean.1 + sway.dot(fwd)))
            * Quat::from_axis_angle(fwd, self.lean.0 + sway.dot(right));
        let trunk = tilt * Quat::from_rotation_y(i.yaw + self.twist);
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
            let fist_at = i.pos + turn * i.hands[k] + self.jolt * 0.6;
            let root = j.chest + trunk * (SHOULDER * Vec3::new(side, 1.0, 1.0));
            // A shoulder reaches after its hand.
            let reach = (fist_at - root).length() - (UPPER_ARM + FOREARM + FIST) * 0.9;
            let root = root + (fist_at - root).normalize_or_zero() * reach.clamp(0.0, 0.1);
            let pole = trunk * Vec3::new(0.75 * side, -1.0, 0.4);
            // The wrist depends on the hand's turn, the hand's turn on the forearm: settle both.
            let mut finger = (fist_at - root).normalize_or(fwd);
            // The palm's side: the right hand's thumb, fingers and palm turn as the axes do.
            let palm = |finger: Vec3| {
                grip.map_or(Vec3::ZERO, |g| {
                    g.cross(finger).normalize_or_zero() * side * PALM
                })
            };
            let (mut elbow, mut wrist) = (root, fist_at);
            for _ in 0..3 {
                (elbow, wrist) = bend(
                    root,
                    fist_at - finger * FIST - palm(finger),
                    UPPER_ARM,
                    FOREARM,
                    pole,
                );
                let forearm = (wrist - elbow).normalize_or(fwd);
                finger = grip.map_or(forearm, |g| fist(forearm, g));
            }
            j.shoulder[k] = root;
            j.elbow[k] = elbow;
            j.wrist[k] = wrist;
            j.hand[k] = wrist + finger * FIST + palm(finger);
            fingers[k] = finger;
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
                let rise = (foot.t * PI).sin().max(0.0);
                let high = rise * (0.07 + 0.035 * speed.min(5.0));
                pole = Quat::from_rotation_y(i.yaw - 0.28 * side) * Vec3::NEG_Z;
                ankle = foot.at + Vec3::Y * (ANKLE + high);
                // The heel leaves the ground first and lands first.
                let dip = if foot.t < 1.0 {
                    (foot.t * PI * 2.0).sin() * 0.09 * speed.min(3.0) / 3.0
                } else {
                    0.0
                };
                toe = ankle + pole * 0.128 - Vec3::Y * (0.064 + dip);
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
        self.frames = Frames {
            hips: tilt.slerp(Quat::IDENTITY, 0.6) * hips,
            trunk,
            head: trunk.slerp(look, 0.75),
            fingers,
            grip: grips,
        };
        if i.fallen > 0.0 {
            self.lie_down(i);
        }
    }

    /// Feet stay planted until the body has moved off them, then swing to where it is going.
    fn step(&mut self, i: &Intent, fwd: Vec3, right: Vec3, dt: f32) {
        let flat = Vec3::new(i.vel.x, 0.0, i.vel.z);
        let speed = flat.length();
        // On the run the feet fall under the body, in a fight apart and staggered.
        let run = (speed / 4.0).min(1.0);
        let wide = 0.16 - 0.07 * run;
        let long = 0.17 * (1.0 - run);
        let home = |k: usize| {
            let side = if k == 0 { 1.0 } else { -1.0 };
            // Left foot leading, the weapon side drawn back.
            i.pos + right * side * wide - fwd * side * long
        };
        let far = self.feet.iter().any(|f| (f.at - i.pos).length() > 1.6);
        if !self.placed || far {
            self.placed = true;
            for (k, foot) in self.feet.iter_mut().enumerate() {
                *foot = Foot {
                    at: home(k),
                    from: home(k),
                    t: 1.0,
                };
            }
        }
        let time = (0.27 - 0.02 * speed).max(0.15);
        for (k, f) in self.feet.iter_mut().enumerate() {
            if f.t < 1.0 {
                f.t = (f.t + dt / time).min(1.0);
                let to = home(k) + flat * time * (0.75 + 0.35 * run);
                f.at = f.from.lerp(to, f.t * f.t * (3.0 - 2.0 * f.t));
                f.at.y = i.pos.y;
                if f.t >= 1.0 {
                    self.steps = self.steps.wrapping_add(1);
                }
            } else {
                f.at.y = i.pos.y;
            }
        }
        // At a run one foot leaves as the other lands; in a fight one is always down.
        let clear = 1.0 - 0.22 * run;
        if self.feet.iter().all(|f| f.t >= clear) {
            let off = [0, 1].map(|k| {
                if self.feet[k].t < 1.0 {
                    0.0
                } else {
                    (home(k) - self.feet[k].at).length()
                }
            });
            let k = usize::from(off[1] > off[0]);
            if off[k] > 0.13 + 0.035 * speed {
                let f = &mut self.feet[k];
                f.from = f.at;
                f.t = 0.0;
            }
        }
    }

    /// Knees give, then the body goes over the way it was struck.
    fn lie_down(&mut self, i: &Intent) {
        let ease = |t: f32| t * t * (3.0 - 2.0 * t);
        let give = ease((i.fallen * 2.2).min(1.0));
        let over = ease(((i.fallen - 0.12) / 0.88).clamp(0.0, 1.0));
        let axis = Vec3::Y.cross(i.fall).normalize_or(Vec3::X);
        let q = Quat::from_axis_angle(axis, over * over * 1.5);
        let base = i.pos + Vec3::Y * 0.02;
        let ground = i.pos.y;
        let drop = Vec3::Y * (0.24 * give * (1.0 - over));
        let lay = |p: Vec3, thick: f32| {
            let p = base + q * (p - drop - base);
            p.with_y(p.y.max(ground + thick))
        };
        let (pelvis, head) = (self.joints.pelvis, self.joints.head);
        self.joints.each(|p| {
            // The trunk is thicker than a limb lying on the ground.
            let trunk = (p - pelvis).length().min((p - head).length()) < 0.4;
            lay(p, if trunk { 0.11 } else { 0.055 })
        });
        // Arms fall away from the body.
        let j = &mut self.joints;
        for (k, side) in [1.0f32, -1.0].into_iter().enumerate() {
            let out = (self.frames.trunk * Vec3::X * side)
                .with_y(0.0)
                .normalize_or(Vec3::X);
            let to = j.shoulder[k] + out * 0.4 + i.fall.with_y(0.0) * 0.12 * side;
            let to = to.with_y(ground + 0.05);
            let wrist = j.wrist[k].lerp(to, over);
            let (elbow, wrist) = bend(
                j.shoulder[k],
                wrist,
                UPPER_ARM,
                FOREARM,
                out + Vec3::Y * 0.4,
            );
            j.elbow[k] = elbow.with_y(elbow.y.max(ground + 0.05));
            j.wrist[k] = wrist;
            let finger = (wrist - elbow).normalize_or(out);
            j.hand[k] = wrist + finger * FIST;
            self.frames.fingers[k] = finger;
            self.frames.grip[k] = q * self.frames.grip[k];
        }
        for f in [
            &mut self.frames.hips,
            &mut self.frames.trunk,
            &mut self.frames.head,
        ] {
            *f = q * *f;
        }
    }
}
