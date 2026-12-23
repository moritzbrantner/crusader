//! What an arm can do. A weapon goes where the rules send it; this finds the elbow, and says how
//! hard a pose is on shoulder, forearm and wrist, so that the trunk can help.

use crate::body::{FIST, FOREARM, PALM, UPPER_ARM, bend};
use crate::rotate_toward;
use glam::{Quat, Vec3};

/// How an arm stands, in degrees and shares.
#[derive(Clone, Copy, Debug, Default)]
pub struct Strain {
    /// From the shoulder to the wrist, of the arm's length.
    pub stretch: f32,
    /// The elbow's bend.
    pub flex: f32,
    /// The forearm's twist from thumb up: positive palm down.
    pub twist: f32,
    /// How far the hand bends off the line of the forearm.
    pub wrist: f32,
    /// How far the upper arm goes behind the back, and across the chest.
    pub behind: f32,
    pub across: f32,
    /// How deep the elbow or forearm runs into the trunk, metres.
    pub inside: f32,
}

/// The trunk an arm hangs on.
#[derive(Clone, Copy, Debug)]
pub struct Trunk {
    pub turn: Quat,
    pub pelvis: Vec3,
    pub neck: Vec3,
}

/// An arm from the shoulder to a fist closed on `grip`, or hanging open.
#[derive(Clone, Copy, Debug)]
pub struct Arm {
    pub shoulder: Vec3,
    pub elbow: Vec3,
    pub wrist: Vec3,
    pub finger: Vec3,
}

/// The palm's side of the hand: `side` is 1 for the right, -1 for the left.
fn palm(grip: Vec3, finger: Vec3, side: f32) -> Vec3 {
    grip.cross(finger).normalize_or_zero() * side
}

/// The way the fingers point when a fist closes on `grip`: about across it, as far as a wrist and
/// a haft lying slantwise in the palm allow, and round it toward `hint`.
fn fist(forearm: Vec3, grip: Vec3, hint: Vec3) -> Vec3 {
    let round = hint - grip * hint.dot(grip);
    let round = round.normalize_or(grip.any_orthonormal_vector());
    // Between 0.45 and 2.35 radians off the haft.
    let along = forearm.dot(grip).clamp(-0.70, 0.90);
    grip * along + round * (1.0 - along * along).sqrt()
}

impl Arm {
    /// The arm that brings a fist to `at` with the elbow toward `out` and the fingers round the
    /// grip toward `hint`.
    pub fn new(
        shoulder: Vec3,
        at: Vec3,
        grip: Option<Vec3>,
        out: Vec3,
        hint: Vec3,
        side: f32,
        rounds: usize,
    ) -> Self {
        let mut finger = grip.map_or((at - shoulder).normalize_or(Vec3::NEG_Y), |g| {
            fist((at - shoulder).normalize_or(g), g, hint)
        });
        let (mut elbow, mut wrist) = (shoulder, at);
        // The wrist depends on the hand's turn, the hand's turn on the forearm: settle both.
        for _ in 0..rounds {
            let hold = grip.map_or(Vec3::ZERO, |g| palm(g, finger, side) * PALM);
            (elbow, wrist) = bend(shoulder, at - finger * FIST - hold, UPPER_ARM, FOREARM, out);
            let forearm = (wrist - elbow).normalize_or(finger);
            finger = grip.map_or(forearm, |g| fist(forearm, g, hint));
        }
        Self {
            shoulder,
            elbow,
            wrist,
            finger,
        }
    }

    /// The middle of what the fist closes on.
    pub fn hand(&self, grip: Option<Vec3>, side: f32) -> Vec3 {
        let hold = grip.map_or(Vec3::ZERO, |g| palm(g, self.finger, side) * PALM);
        self.wrist + self.finger * FIST + hold
    }

    pub fn strain(&self, grip: Option<Vec3>, trunk: &Trunk, side: f32) -> Strain {
        let upper = (self.elbow - self.shoulder).normalize_or(Vec3::NEG_Y);
        let fore = (self.wrist - self.elbow).normalize_or(Vec3::NEG_Y);
        let flex = upper.angle_between(fore);
        let hinge = upper.cross(fore).normalize_or_zero();
        let twist = grip.map_or(0.0, |g| {
            // Thumb up with the elbow bent, the palm looks inward along the hinge.
            let p = palm(g, self.finger, side);
            let p = (p - fore * p.dot(fore)).normalize_or_zero();
            let zero = -hinge * side;
            zero.cross(p).dot(fore).atan2(zero.dot(p)) * -side
        });
        let local = trunk.turn.inverse() * upper;
        let depth = [self.elbow, self.elbow.lerp(self.wrist, 0.5), self.wrist]
            .into_iter()
            .map(|p| {
                let line = trunk.neck - trunk.pelvis;
                let u = ((p - trunk.pelvis).dot(line) / line.length_squared()).clamp(0.0, 0.86);
                let d = trunk.turn.inverse() * (p - trunk.pelvis - line * u);
                // Wider than deep.
                (0.115 - Vec3::new(d.x * 0.74, d.y, d.z).length()).max(0.0)
            })
            .fold(0.0, f32::max);
        Strain {
            stretch: self.shoulder.distance(self.wrist) / (UPPER_ARM + FOREARM),
            flex: flex.to_degrees(),
            twist: if flex > 0.2 { twist.to_degrees() } else { 0.0 },
            wrist: fore.angle_between(self.finger).to_degrees(),
            // Near enough to the angle where it matters.
            behind: local.z.max(0.0) * 61.0,
            across: (-local.x * side).max(0.0) * 61.0,
            inside: depth,
        }
    }
}

fn over(x: f32, from: f32, by: f32) -> f32 {
    ((x - from).max(0.0) / by).powi(2)
}

impl Strain {
    /// How uncomfortable that is: about nought for an arm at ease, one and more at the end of
    /// a joint's range.
    pub fn cost(&self) -> f32 {
        let bent = self.flex.to_radians().sin().max(0.15);
        over(self.stretch, 0.9, 0.07)
            + over(self.flex, 112.0, 24.0)
            + over(self.twist.abs(), 48.0, 36.0) * bent
            + over(self.wrist, 18.0, 17.0)
            + over(self.behind, 26.0, 20.0)
            + over(self.across, 26.0, 18.0)
            + over(self.inside, 0.0, 0.03)
    }
}

/// What both hands are to do, in the world.
#[derive(Clone, Copy, Debug)]
pub struct Reach {
    /// Where each fist goes, and the axis it closes on.
    pub at: [Vec3; 2],
    pub grip: [Option<Vec3>; 2],
    /// The way the leading edge looks: the knuckles lie behind it.
    pub edge: Option<Vec3>,
    /// The left hand may slide this far down and up the haft from where it is put.
    pub slide: Option<(f32, f32)>,
}

/// The trunk before it helps: its turn, joint offsets and the shoulders' place on it.
#[derive(Clone, Copy, Debug)]
pub struct Stand {
    pub pelvis: Vec3,
    pub base: Quat,
    pub fwd: Vec3,
    pub right: Vec3,
    pub chest: Vec3,
    pub neck: Vec3,
    pub shoulder: Vec3,
    /// What a blow just now does to the shoulders.
    pub push: Vec3,
}

/// The freedom a body has while its hands are held: elbows, trunk and the left hand's place.
/// It feels its way from where it was toward comfort, so nothing ever jumps.
#[derive(Clone, Copy, Debug)]
pub struct Ease {
    /// The way each elbow points and the fingers lie round the grip, in the trunk's frame.
    elbow: [Vec3; 2],
    round: [Vec3; 2],
    /// More turn, lean forward and lean aside than asked for, radians.
    trunk: [f32; 3],
    slide: f32,
    fresh: bool,
    /// Takes the wider looks by turns.
    beat: usize,
}

impl Default for Ease {
    fn default() -> Self {
        Self {
            elbow: [Vec3::new(0.42, -1.0, 0.22), Vec3::new(-0.42, -1.0, 0.22)],
            round: [Vec3::new(-0.5, 0.0, -1.0), Vec3::new(0.5, 0.0, -1.0)],
            trunk: [0.0; 3],
            slide: 0.0,
            fresh: true,
            beat: 0,
        }
    }
}

/// The least from the shoulder to the fist.
const CLOSE: f32 = 0.24;

/// How far the trunk may go to help: turn, forward, aside.
const HELP: [f32; 3] = [0.75, 0.3, 0.24];

impl Ease {
    pub fn trunk(&self, s: &Stand) -> Trunk {
        let [turn, fore, aside] = self.trunk;
        let turn = Quat::from_axis_angle(s.right, -fore)
            * Quat::from_axis_angle(s.fwd, aside)
            * Quat::from_rotation_y(turn)
            * s.base;
        Trunk {
            turn,
            pelvis: s.pelvis,
            neck: s.pelvis + turn * (s.chest + s.neck),
        }
    }

    pub fn arm(&self, s: &Stand, t: &Trunk, r: &Reach, k: usize) -> Arm {
        self.bent(s, t, r, k, 4)
    }

    /// The same, its elbow no further from where it was a moment ago, `before` its shoulder and
    /// elbow, than an arm swings in `dt`.
    pub fn arm_after(
        &self,
        s: &Stand,
        t: &Trunk,
        r: &Reach,
        k: usize,
        before: (Vec3, Vec3),
        dt: f32,
    ) -> Arm {
        let arm = self.arm(s, t, r, k);
        let line = (arm.wrist - arm.shoulder).normalize_or(Vec3::NEG_Y);
        let across = |v: Vec3| v - line * v.dot(line);
        let (was, now) = (
            across(before.1 - before.0),
            across(arm.elbow - arm.shoulder),
        );
        let most = 22.0 * dt;
        if was.length() < 0.04 || now.length() < 0.02 || was.angle_between(now) <= most {
            return arm;
        }
        let mut e = *self;
        let out = rotate_toward(was.normalize(), now.normalize(), most);
        e.elbow[k] = t.turn.inverse() * out;
        e.arm(s, t, r, k)
    }

    /// The arm, settled as often as asked: twice is enough to compare poses.
    fn bent(&self, s: &Stand, t: &Trunk, r: &Reach, k: usize, rounds: usize) -> Arm {
        let side = [1.0, -1.0][k];
        let mut at = r.at[k];
        if let (1, Some(_), Some(g)) = (k, r.slide, r.grip[1]) {
            at += g * self.slide;
        }
        let root = s.chest + s.shoulder * Vec3::new(side, 1.0, 1.0);
        let root = t.pelvis + s.push + t.turn * root;
        // The shoulder goes after its hand: forward and up a good way, back hardly.
        let mut to = at - root;
        // No fist gets into its own shoulder.
        let near = t.turn * Vec3::new(0.15 * side, -0.35, -1.0).normalize();
        let gap = to.length();
        if gap < CLOSE {
            to = (to + near * (CLOSE - gap)).normalize_or(near) * CLOSE;
            at = root + to;
        }
        let far = (to.length() - (UPPER_ARM + FOREARM + FIST) * 0.8).clamp(0.0, 0.11);
        let lift = (t.turn.inverse() * to).y.max(0.0) * 0.1;
        let root = root + to.normalize_or_zero() * far + t.turn * Vec3::Y * lift.min(0.05);
        let (out, round) = (t.turn * self.elbow[k], t.turn * self.round[k]);
        Arm::new(root, at, r.grip[k], out, round, side, rounds)
    }

    /// What an arm costs with its elbow where it is, or turned by `by` about the line from
    /// shoulder to hand.
    fn price(&self, s: &Stand, t: &Trunk, r: &Reach, k: usize) -> f32 {
        let side = [1.0f32, -1.0][k];
        let arm = self.bent(s, t, r, k, 2);
        let strain = arm.strain(r.grip[k], t, side);
        let upper = t.turn.inverse() * (arm.elbow - arm.shoulder) / UPPER_ARM;
        // At rest an elbow hangs a little out and forward.
        let ease = Vec3::new(0.4 * side, -0.85, -0.25).normalize();
        let behind = match (r.edge, r.grip[k]) {
            (Some(edge), Some(g)) if k == 0 => {
                let round = t.turn * self.round[k];
                let round = (round - g * round.dot(g)).normalize_or_zero();
                0.45 * (1.0 - round.dot(edge))
            }
            _ => 0.0,
        };
        strain.cost() + behind + 0.3 * (1.0 - upper.dot(ease)) + 0.5 * upper.y.max(0.0).powi(2)
    }

    fn whole(&self, s: &Stand, r: &Reach) -> f32 {
        let t = self.trunk(s);
        let [turn, fore, aside] = self.trunk;
        let trunk = 0.55 * turn * turn
            + if fore < 0.0 { 9.0 } else { 2.2 } * fore * fore
            + 3.2 * aside * aside;
        self.price(s, &t, r, 0) + self.price(s, &t, r, 1) + trunk + 0.35 * self.slide * self.slide
    }

    /// The line from the shoulder to the wrist, which the elbow turns about.
    fn line(&self, s: &Stand, t: &Trunk, r: &Reach, k: usize) -> Vec3 {
        let arm = self.bent(s, t, r, k, 1);
        (arm.wrist - arm.shoulder).normalize_or(Vec3::NEG_Y)
    }

    fn turned(&self, line: Vec3, t: &Trunk, k: usize, by: f32) -> Self {
        let mut e = *self;
        let out = t.turn * self.elbow[k];
        let out = (out - line * out.dot(line)).normalize_or(line.any_orthonormal_vector());
        e.elbow[k] = t.turn.inverse() * (Quat::from_axis_angle(line, by) * out);
        e
    }

    /// The fist turned on its grip.
    fn rolled(&self, t: &Trunk, r: &Reach, k: usize, by: f32) -> Self {
        let mut e = *self;
        if let Some(g) = r.grip[k] {
            let round = t.turn * self.round[k];
            let round = (round - g * round.dot(g)).normalize_or(g.any_orthonormal_vector());
            e.round[k] = t.turn.inverse() * (Quat::from_axis_angle(g, by) * round);
        }
        e
    }

    /// This, `dt` on the way to `to`: most of it at once, but no elbow faster than an arm is.
    pub fn toward(&self, to: &Self, dt: f32) -> Self {
        let share = 1.0 - (-60.0 * dt).exp();
        let near = |a: Vec3, b: Vec3, most: f32| {
            let (a, b) = (a.normalize_or(b), b.normalize_or(a));
            rotate_toward(a, b, (a.angle_between(b) * share).min(most * dt))
        };
        let mut e = *to;
        for k in 0..2 {
            e.elbow[k] = near(self.elbow[k], to.elbow[k], 16.0);
            e.round[k] = near(self.round[k], to.round[k], 32.0);
        }
        for n in 0..3 {
            e.trunk[n] = self.trunk[n] + (to.trunk[n] - self.trunk[n]) * share;
        }
        e.slide = self.slide + (to.slide - self.slide) * share;
        e
    }

    /// One moment's search for a better pose.
    pub fn seek(&mut self, s: &Stand, r: &Reach, dt: f32) {
        if self.fresh {
            self.fresh = false;
            for _ in 0..3 {
                let t = self.trunk(s);
                for k in 0..2 {
                    let line = self.line(s, &t, r, k);
                    let best = (0..256)
                        .map(|n| {
                            let (a, b) = (n % 16, n / 16);
                            self.turned(line, &t, k, a as f32 * 0.393).rolled(
                                &t,
                                r,
                                k,
                                b as f32 * 0.393,
                            )
                        })
                        .map(|e| (e.price(s, &t, r, k), e))
                        .min_by(|a, b| a.0.total_cmp(&b.0));
                    if let Some((_, e)) = best {
                        *self = e;
                    }
                }
                for _ in 0..12 {
                    self.settle_trunk(s, r, 0.05, &[0, 1, 2, 3]);
                }
            }
            return;
        }
        let t = self.trunk(s);
        for k in 0..2 {
            // A quick look near by, and one further on over a small rise.
            let line = self.line(s, &t, r, k);
            let mut best = (self.price(s, &t, r, k) - 1e-4, 0.0, false);
            let wide = [0.4, 1.1, 2.2, 0.7][self.beat / 2 % 4];
            for (n, by) in [0.1, -0.1, wide, -wide].into_iter().enumerate() {
                for hand in [false, true] {
                    if n > 1 && hand != self.beat.is_multiple_of(2) {
                        continue;
                    }
                    let e = if hand {
                        self.rolled(&t, r, k, by)
                    } else {
                        self.turned(line, &t, k, by)
                    };
                    let c = e.price(s, &t, r, k) + 0.02 * by.abs();
                    if c < best.0 {
                        // A wrist is quicker than an elbow.
                        let step = if hand { 24.0 } else { 11.0 } * dt;
                        best = (c, by.clamp(-step, step), hand);
                    }
                }
            }
            *self = match best {
                (_, 0.0, _) => *self,
                (_, by, true) => self.rolled(&t, r, k, by),
                (_, by, false) => self.turned(line, &t, k, by),
            };
        }
        // One freedom of the trunk each time, the turn twice as often.
        self.beat += 1;
        self.settle_trunk(s, r, 13.0 * dt, &[[0, 1, 0, 2, 0, 3][self.beat % 6]]);
    }

    fn settle_trunk(&mut self, s: &Stand, r: &Reach, step: f32, which: &[usize]) {
        let mut now = self.whole(s, r);
        for &n in which {
            let step = step * [0.6, 0.6, 0.5, 0.6][n];
            for by in [step, -step] {
                let mut e = *self;
                if n < 3 {
                    e.trunk[n] = (e.trunk[n] + by).clamp(-HELP[n], HELP[n]);
                } else if let Some((down, up)) = r.slide {
                    e.slide = (e.slide + by).clamp(-down, up);
                } else {
                    e.slide = 0.0;
                }
                let c = e.whole(s, r);
                if c < now - 1e-4 {
                    now = c;
                    *self = e;
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_forearm_knows_its_twist() {
        let t = Trunk {
            turn: Quat::IDENTITY,
            pelvis: Vec3::Y,
            neck: Vec3::Y * 1.5,
        };
        let at = |grip: Vec3| {
            let shoulder = Vec3::new(0.2, 1.4, 0.0);
            let hand = Vec3::new(0.2, 1.14, -0.33);
            let arm = Arm::new(shoulder, hand, Some(grip), Vec3::NEG_Y, Vec3::NEG_Z, 1.0, 4);
            arm.strain(Some(grip), &t, 1.0).twist
        };
        // Thumb up, thumb inward with the palm down, thumb outward with the palm up.
        assert!(at(Vec3::Y).abs() < 8.0, "{}", at(Vec3::Y));
        assert!(at(Vec3::NEG_X) > 70.0, "{}", at(Vec3::NEG_X));
        assert!(at(Vec3::X) < -70.0, "{}", at(Vec3::X));
    }
}
