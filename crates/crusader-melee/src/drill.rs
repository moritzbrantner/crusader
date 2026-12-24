//! What a man has practised with a weapon: every stroke, guard and stance as poses of trunk and
//! arms, worked out beforehand ([`crate::upper::plan`]) and only played in the battle. Nothing is
//! searched for while he fights, so nothing can shake, bend too far or go through anything.

use crate::strokes::{Blow, STAB};
use crate::upper::{Arm, FREE, Upper};
use glam::{Quat, Vec2};

/// Poses along the winding, the striking and the way back.
pub const WIND: usize = 11;
pub const STRIKE: usize = 13;
pub const BACK: usize = 7;
/// The way back begins where the strike ends.
pub const MOVES: usize = WIND + STRIKE + BACK - 2;
/// Degrees from one practised side to the next, and guards round the circle.
pub const APART: f32 = 10.0;
pub const GUARDS: usize = 16;
/// Poses on the way up to a guard, itself the last.
pub const RAISES: usize = 5;
/// How long that takes, seconds.
pub const RAISING: f32 = 0.21;

/// Poses between which he passes without a kink.
type Row = [Upper; MOVES];

/// Stances besides the guards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stance {
    Rest,
    /// The weapon carried as he runs.
    Run,
    /// Struck, his arms thrown out.
    Reel,
    /// High before his own eyes.
    Raised,
}
pub const STANCES: [Stance; 4] = [Stance::Rest, Stance::Run, Stance::Reel, Stance::Raised];

#[derive(Clone, Debug)]
pub struct Drill {
    /// How long the strike takes, seconds.
    pub swing: f32,
    /// And the way back to rest.
    pub back: f32,
    pub stances: [Upper; STANCES.len()],
    pub guards: [[Upper; RAISES]; GUARDS],
    /// The first side practised, degrees; the others follow clockwise.
    pub first: f32,
    pub slashes: Vec<Row>,
    /// Low and high.
    pub stabs: Vec<Row>,
}

/// Between two poses.
pub fn mix(a: &Upper, b: &Upper, t: f32) -> Upper {
    if t <= 0.0 {
        *a
    } else if t >= 1.0 {
        *b
    } else {
        a.moved(&a.to(b).map(|x| x * t))
    }
}

/// The pose at `time` on the way through all of `poses`, each at its own time: smoothly, from rest
/// and to rest.
fn along(poses: &[Upper], time: f32, when: impl Fn(usize) -> f32) -> Upper {
    let last = poses.len() - 1;
    let n = (1..last).take_while(|n| when(*n) <= time).count();
    let (from, long) = (when(n), when(n + 1) - when(n));
    let t = ((time - from) / long).clamp(0.0, 1.0);
    let (a, b) = (&poses[n], &poses[n + 1]);
    let way = a.to(b);
    // How fast he goes at either end, by what lies on both sides of it.
    let joint = |d: &[f32; FREE], h: f32| -> [f32; FREE] {
        std::array::from_fn(|k| (way[k] / long * h + d[k] / h * long) / (h + long) * long)
    };
    let before = if n > 0 {
        joint(&poses[n - 1].to(a), from - when(n - 1))
    } else {
        [0.0; FREE]
    };
    let after = if n + 2 <= last {
        joint(&b.to(&poses[n + 2]), when(n + 2) - when(n + 1))
    } else {
        [0.0; FREE]
    };
    let (t2, t3) = (t * t, t * t * t);
    a.moved(&std::array::from_fn(|k| {
        way[k] * (3.0 * t2 - 2.0 * t3) + before[k] * (t3 - 2.0 * t2 + t) + after[k] * (t3 - t2)
    }))
}

/// At even times from 0 to 1.
fn evenly(poses: &[Upper], t: f32) -> Upper {
    let last = (poses.len() - 1) as f32;
    along(poses, t.clamp(0.0, 1.0), |n| n as f32 / last)
}

/// Where in a blow he is: winding, striking or on the way back, each 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Wind(f32),
    Strike(f32),
    Back(f32),
}

impl Drill {
    fn part(&self, row: &Row, part: Part) -> Upper {
        let time = match part {
            Part::Wind(t) => return evenly(&row[..WIND], t),
            Part::Strike(t) => t * self.swing,
            Part::Back(t) => self.swing + t * self.back,
        };
        // The strike sets out from rest, and goes over into the way back without a stop.
        let struck = STRIKE - 1;
        along(&row[WIND - 1..], time, |n| {
            if n <= struck {
                self.swing * n as f32 / struck as f32
            } else {
                self.swing + self.back * (n - struck) as f32 / (BACK - 1) as f32
            }
        })
    }

    /// The pose of a blow.
    pub fn blow(&self, b: &Blow, part: Part) -> Upper {
        if b.stroke >= STAB || self.slashes.is_empty() {
            return self.part(&self.stabs[b.stroke.saturating_sub(STAB).min(1)], part);
        }
        let deg = b.side.x.atan2(b.side.y).to_degrees().rem_euclid(360.0);
        let past = (deg - self.first).rem_euclid(360.0) / APART;
        let last = self.slashes.len() - 1;
        let (a, b, t) = if past <= last as f32 {
            let n = (past as usize).min(last.saturating_sub(1));
            (n, (n + 1).min(last), past - n as f32)
        } else {
            // Led round below, over what no one strikes from.
            (
                last,
                0,
                (past - last as f32) / (360.0 / APART - last as f32),
            )
        };
        mix(
            &self.part(&self.slashes[a], part),
            &self.part(&self.slashes[b], part),
            t,
        )
    }

    /// Which guard is nearest to this side.
    pub fn nearest(side: Vec2) -> usize {
        let turn = side.x.atan2(side.y) / std::f32::consts::TAU;
        (turn.rem_euclid(1.0) * GUARDS as f32).round() as usize % GUARDS
    }

    /// Guard `n` when it is up so far, 0..1.
    pub fn guard(&self, n: usize, up: f32) -> Upper {
        let mut way = [self.stances[0]; RAISES + 1];
        way[1..].copy_from_slice(&self.guards[n]);
        evenly(&way, up)
    }

    pub fn stance(&self, s: Stance) -> &Upper {
        &self.stances[STANCES.iter().position(|x| *x == s).unwrap_or(0)]
    }

    fn poses(&self) -> impl Iterator<Item = &Upper> {
        self.stances
            .iter()
            .chain(self.guards.iter().flatten())
            .chain(self.slashes.iter().chain(&self.stabs).flatten())
    }

    pub fn write(&self, to: &mut Vec<u8>) {
        let strapped = self.stances[0].strapped;
        to.extend([
            u8::from(strapped),
            self.slashes.len() as u8,
            self.stabs.len() as u8,
            (self.swing * 100.0).round() as u8,
            (self.back * 100.0).round() as u8,
        ]);
        to.extend((self.first as u16).to_le_bytes());
        for p in self.poses() {
            for x in numbers(p) {
                let x = (x * FINE).round().clamp(-32767.0, 32767.0) as i16;
                to.extend(x.to_le_bytes());
            }
        }
    }

    /// What [`Drill::write`] wrote, and how much of `from` it took.
    pub fn read(from: &[u8]) -> Option<(Self, usize)> {
        let [strapped, slashes, stabs, swing, back, a, b] = *from.first_chunk()?;
        let count =
            STANCES.len() + GUARDS * RAISES + (usize::from(slashes) + usize::from(stabs)) * MOVES;
        let body = from.get(7..7 + count * NUMBERS * 2)?;
        let mut poses = body.as_chunks::<{ NUMBERS * 2 }>().0.iter().map(|p| {
            let x = std::array::from_fn(|k| {
                f32::from(i16::from_le_bytes([p[k * 2], p[k * 2 + 1]])) / FINE
            });
            pose(&x, strapped != 0)
        });
        let mut next = || poses.next().unwrap_or_default();
        Some((
            Self {
                swing: f32::from(swing) / 100.0,
                back: f32::from(back) / 100.0,
                first: f32::from(u16::from_le_bytes([a, b])),
                stances: std::array::from_fn(|_| next()),
                guards: std::array::from_fn(|_| std::array::from_fn(|_| next())),
                slashes: (0..slashes)
                    .map(|_| std::array::from_fn(|_| next()))
                    .collect(),
                stabs: (0..stabs)
                    .map(|_| std::array::from_fn(|_| next()))
                    .collect(),
            },
            7 + count * NUMBERS * 2,
        ))
    }
}

/// Numbers a pose is written as, and how finely.
const NUMBERS: usize = 4 + 2 * 11 + 1;
const FINE: f32 = 10_000.0;

fn numbers(p: &Upper) -> [f32; NUMBERS] {
    let mut x = [0.0; NUMBERS];
    x[..4].copy_from_slice(&p.trunk.to_array());
    for (a, x) in p.arms.iter().zip(x[4..].as_chunks_mut::<11>().0) {
        x[..2].copy_from_slice(&a.collar);
        x[2..6].copy_from_slice(&a.shoulder.to_array());
        x[6..].copy_from_slice(&[a.flex, a.roll, a.bend, a.tilt, a.slant]);
    }
    x[NUMBERS - 1] = p.slide;
    x
}

fn pose(x: &[f32; NUMBERS], strapped: bool) -> Upper {
    let arm = |x: &[f32]| Arm {
        collar: [x[0], x[1]],
        shoulder: Quat::from_slice(&x[2..6]).normalize(),
        flex: x[6],
        roll: x[7],
        bend: x[8],
        tilt: x[9],
        slant: x[10],
    };
    Upper {
        trunk: Quat::from_slice(&x[..4]).normalize(),
        arms: [arm(&x[4..15]), arm(&x[15..26])],
        slide: x[NUMBERS - 1],
        strapped,
    }
}
