//! Recorded motion: how people stand, walk, run and strike, cut from motion capture and a CC0
//! animation library by art/motion/build.py. The body plays it by speed and direction; where
//! the feet stand and what the hands hold is [`crate::body`]'s to keep.

use crate::strokes::STAB;
use glam::{Quat, Vec2, Vec3};
use std::sync::OnceLock;

/// A body from its place on the ground, facing -z.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub pelvis: Vec3,
    pub hips: Quat,
    pub trunk: Quat,
    pub head: Quat,
    /// The ball of each foot, and from the ankle to it. Right first in every pair.
    pub ball: [Vec3; 2],
    pub sole: [Vec3; 2],
    /// The way each knee points.
    pub knee: [Vec3; 2],
    /// From the shoulder to the wrist, in the trunk's frame.
    pub wrist: [Vec3; 2],
    /// How surely each foot is on the ground.
    pub down: [f32; 2],
}

/// How far hips and chest turn from the foe in a blow, the chest from the hips, and how far he
/// leans aside, radians and the sine of one.
const HIPS: f32 = 0.7;
const CHEST: f32 = 0.95;
const SPINE: f32 = 0.6;
const ASIDE: f32 = 0.13;

fn near(a: Quat, b: Quat, t: f32) -> Quat {
    let b = if a.dot(b) < 0.0 { -b } else { b };
    (a * (1.0 - t) + b * t).normalize()
}

impl Pose {
    fn read(v: &[f32]) -> Self {
        let p = |i: usize| Vec3::new(v[i], v[i + 1], v[i + 2]);
        let q = |i: usize| Quat::from_xyzw(v[i], v[i + 1], v[i + 2], v[i + 3]).normalize();
        Self {
            pelvis: p(0),
            hips: q(3),
            trunk: q(7),
            head: q(11),
            ball: [p(15) + p(18), p(24) + p(27)],
            sole: [p(18), p(27)],
            knee: [p(21), p(30)],
            wrist: [p(33), p(36)],
            down: [v[39], v[40]],
        }
    }

    /// The library's fighters whirl about in their blows, chest far past what the hips allow. A man
    /// who means to strike again keeps his front to the foe: hips and chest turn only so far, the
    /// chest not much further than the hips, and he does not fall over his own blow. The feet go
    /// round with the hips.
    fn sober(&self) -> Self {
        let soft = |x: f32, most: f32| most * (x / most).tanh();
        let turn = |q: Quat| {
            let up = q * Vec3::Y;
            let ahead = Quat::from_rotation_arc(up, Vec3::Y) * (q * Vec3::NEG_Z);
            (up, (-ahead.x).atan2(-ahead.z))
        };
        let (_, hips) = turn(self.hips);
        let (up, chest) = turn(self.trunk);
        let to = soft(hips, HIPS);
        let back = Quat::from_rotation_y(to - hips);
        let twist = soft(crate::wrap(chest - hips), SPINE);
        let up = Vec3::new(soft(up.x, ASIDE), up.y, up.z).normalize();
        Self {
            pelvis: back * self.pelvis,
            hips: back * self.hips,
            trunk: Quat::from_rotation_arc(Vec3::Y, up)
                * Quat::from_rotation_y(soft(to + twist, CHEST)),
            head: self.head,
            ball: self.ball.map(|v| back * v),
            sole: self.sole.map(|v| back * v),
            knee: self.knee.map(|v| back * v),
            ..*self
        }
    }

    /// `t` of the way to `o`: hips and legs, and what is above them.
    pub fn toward(&self, o: &Self, legs: f32, above: f32) -> Self {
        let mut p = *self;
        p.pelvis = p.pelvis.lerp(o.pelvis, legs);
        p.hips = near(p.hips, o.hips, legs);
        p.trunk = near(p.trunk, o.trunk, above);
        p.head = near(p.head, o.head, above);
        for k in 0..2 {
            p.ball[k] = p.ball[k].lerp(o.ball[k], legs);
            p.sole[k] = p.sole[k].lerp(o.sole[k], legs);
            p.knee[k] = p.knee[k].lerp(o.knee[k], legs);
            p.wrist[k] = p.wrist[k].lerp(o.wrist[k], above);
            p.down[k] += (o.down[k] - p.down[k]) * legs;
        }
        p
    }

    /// `o`, or as near it as a body gets from here in `dt`: blends can turn about in an instant,
    /// a man cannot.
    pub fn follow(&self, o: &Self, dt: f32) -> Self {
        let turn = |a: Quat, b: Quat, most: f32| {
            let b = if a.dot(b) < 0.0 { -b } else { b };
            let gap = a.angle_between(b);
            a.slerp(b, (most * dt / gap.max(1e-4)).min(1.0))
        };
        let go = |a: Vec3, b: Vec3, most: f32| a + (b - a).clamp_length_max(most * dt);
        let two =
            |a: [Vec3; 2], b: [Vec3; 2], most: f32| [go(a[0], b[0], most), go(a[1], b[1], most)];
        Self {
            pelvis: go(self.pelvis, o.pelvis, 2.2),
            hips: turn(self.hips, o.hips, 10.0),
            trunk: turn(self.trunk, o.trunk, 13.0),
            head: turn(self.head, o.head, 10.0),
            ball: two(self.ball, o.ball, 11.0),
            sole: two(self.sole, o.sole, 2.5),
            knee: two(self.knee, o.knee, 14.0),
            wrist: two(self.wrist, o.wrist, 7.0),
            down: o.down,
        }
    }

    /// Left for right.
    fn mirrored(&self) -> Self {
        let v = |p: Vec3| Vec3::new(-p.x, p.y, p.z);
        let q = |q: Quat| Quat::from_xyzw(q.x, -q.y, -q.z, q.w);
        let two = |a: [Vec3; 2]| [v(a[1]), v(a[0])];
        Self {
            pelvis: v(self.pelvis),
            hips: q(self.hips),
            trunk: q(self.trunk),
            head: q(self.head),
            ball: two(self.ball),
            sole: two(self.sole),
            knee: two(self.knee),
            wrist: two(self.wrist),
            down: [self.down[1], self.down[0]],
        }
    }

    /// Where a hand is, from the man's place on the ground.
    pub fn hand(&self, k: usize, chest: Vec3, shoulder: Vec3) -> Vec3 {
        let side = Vec3::new([1.0, -1.0][k], 1.0, 1.0);
        self.pelvis + self.trunk * (chest + shoulder * side + self.wrist[k])
    }
}

#[derive(Debug)]
pub struct Clip {
    pub seconds: f32,
    /// How fast it goes to the right and ahead, metres a second.
    pub speed: Vec2,
    /// A loop begins as the right foot comes down; this is when the left one does.
    left_falls: f32,
    /// Of a blow: at rest, drawn back, at the crosshair, followed through, at rest again.
    marks: [f32; 5],
    /// How much of a blow's footwork is kept.
    pub legs: f32,
    poses: Vec<Pose>,
}

impl Clip {
    /// `u` 0..1 through the clip.
    pub fn at(&self, u: f32) -> Pose {
        let last = self.poses.len() - 1;
        let x = u.clamp(0.0, 1.0) * last as f32;
        let i = (x as usize).min(last.saturating_sub(1));
        let (a, b) = (&self.poses[i], &self.poses[(i + 1).min(last)]);
        a.toward(b, x - i as f32, x - i as f32)
    }

    /// A stride's phase, its left foot falling at `left` rather than where it does here.
    fn stride(&self, beat: f32, left: f32) -> Pose {
        let f = self.left_falls;
        self.at(if beat < left {
            beat / left * f
        } else {
            f + (beat - left) / (1.0 - left) * (1.0 - f)
        })
    }

    /// A blow's stage: 0 at rest, 1 drawn back, 2 at the crosshair, 3 followed through, 4 at rest.
    pub fn stage(&self, s: f32) -> Pose {
        let s = s.clamp(0.0, 4.0);
        let i = (s as usize).min(3);
        self.at(self.marks[i] + (self.marks[i + 1] - self.marks[i]) * (s - i as f32))
    }
}

#[derive(Debug)]
pub struct Moves {
    pub guard: Clip,
    pub shield: Clip,
    /// Ahead, from slow to fast.
    ahead: [Clip; 4],
    back: Clip,
    aside: Clip,
    /// The slashes, as [`crate::strokes`] has them, and a thrust.
    pub blows: [Clip; 8],
    pub rise: Clip,
}

/// Everything recorded, read once.
pub fn moves() -> &'static Moves {
    static MOVES: OnceLock<Moves> = OnceLock::new();
    MOVES.get_or_init(|| {
        read(include_bytes!(
            "../../crusader-client/assets/figures/motion.bin"
        ))
    })
}

fn read(bytes: &[u8]) -> Moves {
    let size = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let doc: serde_json::Value =
        serde_json::from_slice(&bytes[4..4 + size]).expect("motion.bin begins with JSON");
    let scale = doc["scale"].as_f64().unwrap_or(1.0) as f32;
    let fields = doc["fields"].as_u64().unwrap_or(0) as usize;
    let numbers: Vec<f32> = bytes[4 + size..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b) as f32 / scale)
        .collect();
    let clip = |name: &str| {
        let c = doc["clips"]
            .as_array()
            .and_then(|all| all.iter().find(|c| c["name"] == name))
            .unwrap_or_else(|| panic!("motion.bin has no clip {name}"));
        let number = |v: &serde_json::Value| v.as_f64().map(|x| x as f32);
        let at = c["at"].as_u64().unwrap_or(0) as usize;
        let frames = c["frames"].as_u64().unwrap_or(0) as usize;
        let mut marks = [0.0, 0.25, 0.5, 0.75, 1.0];
        for (i, m) in marks.iter_mut().enumerate() {
            *m = number(&c["marks"][i]).unwrap_or(*m);
        }
        Clip {
            seconds: number(&c["seconds"]).unwrap_or(1.0),
            speed: Vec2::new(
                number(&c["speed"][0]).unwrap_or(0.0),
                -number(&c["speed"][1]).unwrap_or(0.0),
            ),
            left_falls: number(&c["fall"][1]).unwrap_or(0.5).clamp(0.1, 0.9),
            marks,
            legs: number(&c["legs"]).unwrap_or(1.0),
            poses: numbers[at..at + frames * fields]
                .chunks_exact(fields)
                .map(Pose::read)
                .collect(),
        }
    };
    Moves {
        guard: clip("guard"),
        shield: clip("shield"),
        ahead: ["walk", "stride", "jog", "run"].map(clip),
        back: clip("back"),
        aside: clip("aside"),
        blows: [
            "overhead",
            "falling forehand",
            "level forehand",
            "rising forehand",
            "rising backhand",
            "level backhand",
            "falling backhand",
            "thrust",
        ]
        .map(clip),
        rise: clip("rise"),
    }
}

/// Going somewhere: which recordings, how much of each, and how they are fitted to the speed.
#[derive(Clone, Copy, Debug)]
pub struct Gait {
    parts: [(f32, usize); 4],
    /// Seconds a stride of both legs takes, and how much longer it is than recorded.
    pub cycle: f32,
    long: f32,
    way: Vec2,
    left_falls: f32,
}

impl Moves {
    fn part(&self, i: usize) -> (&Clip, bool) {
        match i {
            0..=3 => (&self.ahead[i], false),
            4 => (&self.back, false),
            5 => (&self.aside, false),
            _ => (&self.aside, true),
        }
    }

    /// The gait for a speed to the right and ahead, metres a second.
    pub fn gait(&self, v: Vec2) -> Gait {
        let speed = v.length().max(0.05);
        let way = v / speed;
        let mut parts = [(0.0, 0); 4];
        // Of ahead or back and of aside, as much as he goes that way.
        let along = way.y * way.y;
        if way.y >= 0.0 {
            let paces = self.ahead.each_ref().map(|c| c.speed.y);
            let i = (1..3).rfind(|&i| paces[i] < speed).unwrap_or(0);
            let t = ((speed - paces[i]) / (paces[i + 1] - paces[i])).clamp(0.0, 1.0);
            parts[0] = (along * (1.0 - t), i);
            parts[1] = (along * t, i + 1);
        } else {
            parts[0] = (along, 4);
        }
        parts[2] = (1.0 - along, if way.x >= 0.0 { 5 } else { 6 });
        let (mut pace, mut seconds, mut left_falls) = (0.0, 0.0, 0.0);
        for (w, i) in parts {
            let (c, turned) = self.part(i);
            pace += w * c.speed.length();
            seconds += w * c.seconds;
            left_falls += w * if turned {
                1.0 - c.left_falls
            } else {
                c.left_falls
            };
        }
        // Faster than recorded he takes both longer and quicker steps.
        let more = speed / pace;
        Gait {
            parts,
            cycle: seconds / more.powf(0.55),
            long: more.powf(0.45),
            way,
            left_falls,
        }
    }

    /// The body `beat` 0..1 through its stride.
    pub fn stride(&self, g: &Gait, beat: f32) -> Pose {
        let mut sum: Option<(f32, Pose)> = None;
        for (w, i) in g.parts {
            if w < 1e-3 {
                continue;
            }
            let (c, turned) = self.part(i);
            let p = if turned {
                // Its other foot begins it.
                let beat = (beat + 1.0 - g.left_falls).fract();
                c.stride(beat, 1.0 - g.left_falls).mirrored()
            } else {
                c.stride(beat, g.left_falls)
            };
            sum = Some(match sum {
                None => (w, p),
                Some((had, was)) => {
                    let t = w / (had + w);
                    (had + w, was.toward(&p, t, t))
                }
            });
        }
        let mut p = sum.map_or_else(|| self.guard.at(0.0), |(_, p)| p);
        let way = Vec3::new(g.way.x, 0.0, -g.way.y);
        for b in &mut p.ball {
            *b += way * b.dot(way) * (g.long - 1.0);
        }
        p
    }

    /// The body at this stage of a blow; `from` says how much of each it is.
    pub fn blow(&self, from: [f32; 8], stage: f32) -> (Pose, f32) {
        let mut sum: Option<(f32, Pose)> = None;
        let mut legs = 0.0;
        for (k, (w, c)) in from.into_iter().zip(&self.blows).enumerate() {
            if w < 1e-3 {
                continue;
            }
            let p = c.stage(stage);
            // Only the thrust is not a swordsman's own.
            let p = if k == STAB { p.sober() } else { p };
            legs += w * c.legs;
            sum = Some(match sum {
                None => (w, p),
                Some((had, was)) => {
                    let t = w / (had + w);
                    (had + w, was.toward(&p, t, t))
                }
            });
        }
        sum.map_or_else(
            || (self.guard.at(0.0), 0.0),
            |(had, p)| (p, (legs / had).min(1.0)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standing_feet_stay_where_they_are() {
        let m = moves();
        for v in [
            Vec2::new(0.0, 1.2),
            Vec2::new(0.0, 2.2),
            Vec2::new(0.0, 3.1),
            Vec2::new(0.0, 5.2),
            Vec2::new(0.0, -1.9),
            Vec2::new(3.1, 0.0),
            Vec2::new(-3.1, 0.0),
            Vec2::new(-1.8, 1.8),
        ] {
            let g = m.gait(v);
            let n = 240;
            let dt = g.cycle / n as f32;
            let mut slides = [0.0f32; 2];
            let mut stood = [0.0f32; 2];
            let mut was = m.stride(&g, 0.0);
            for i in 1..=n {
                let p = m.stride(&g, (i as f32 / n as f32).fract());
                for k in 0..2 {
                    if p.down[k] > 0.6 && was.down[k] > 0.6 {
                        let gone = Vec3::new(v.x, 0.0, -v.y) * dt;
                        slides[k] += (p.ball[k] - was.ball[k] + gone).with_y(0.0).length();
                        stood[k] += dt;
                    }
                }
                was = p;
            }
            for k in 0..2 {
                assert!(stood[k] > 0.08, "{v}: foot {k} stands {:.2} s", stood[k]);
                // What is left the body takes out by holding the foot where it came down.
                let slip = slides[k] / stood[k] / v.length();
                assert!(slip < 0.45, "{v}: foot {k} slips {slip:.2} of the way");
            }
        }
    }

    #[test]
    fn a_blow_drives_from_the_hips() {
        let m = moves();
        let ahead = |q: Quat| {
            let f = q * Vec3::NEG_Z;
            (-f.x).atan2(-f.z).to_degrees()
        };
        // A forehand turns him to the left, a backhand to the right.
        for k in 1..STAB {
            let mut from = [0.0; 8];
            from[k] = 1.0;
            let turned = |s: f32| ahead(m.blow(from, s).0.trunk);
            let by = (turned(3.0) - turned(1.0)) * if k < 4 { 1.0 } else { -1.0 };
            assert!(by > 40.0, "blow {k} turns the trunk {by:.0} degrees");
            for n in 0..=20 {
                let (p, _) = m.blow(from, 1.0 + n as f32 * 0.1);
                let (chest, hips) = (ahead(p.trunk), ahead(p.hips));
                assert!(chest.abs() < 80.0, "blow {k}: his chest is {chest:.0} away");
                assert!(
                    (chest - hips).abs() < 45.0,
                    "blow {k}: a spine cannot do that"
                );
            }
        }
    }
}
