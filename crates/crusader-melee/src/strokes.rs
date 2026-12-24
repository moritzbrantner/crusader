//! The kinds of slash. A sword coming from below is not one from above turned round: every sector
//! of the circle has a stroke of its own, with its own backswing, way of the hand, elbow and body,
//! forehand on the right and backhand on the left. They are taken from a swordsman's recorded
//! strokes (`art/motion`); within its sector a stroke is turned to the exact side asked for.
//!
//! The battles strike with these too and must come out alike everywhere, so nothing here uses the
//! standard library's trigonometry.

use crate::smooth;
use glam::{Vec2, Vec3};

pub const OVERHEAD: usize = 0;
pub const LEVEL_FOREHAND: usize = 2;
pub const LEVEL_BACKHAND: usize = 5;
/// The stabs come after the slashes among the recorded blows: from the hip, and from over the
/// shoulder.
pub const STAB: usize = 7;
pub const HIGH_STAB: usize = 8;
pub const BLOWS: usize = 9;

/// How far past the crosshair a sword's cut carries, radians.
pub const FOLLOW: f32 = 1.35;
/// How far his weight goes into a slash, metres.
pub const LUNGE: f32 = 0.12;
/// And into a stab.
pub const LONG_LUNGE: f32 = 0.2;
/// How much the elbow keeps to its stroke.
pub(crate) const ELBOW: f32 = 2.5;

/// How a kind of weapon goes through a stroke that was recorded with a sword.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    /// Its share of the backswing.
    pub back: f32,
    /// How far past the crosshair it carries, radians.
    pub through: f32,
    /// How far the hand is ahead of a heavy head, as a share of the backswing: the head hangs
    /// back and then comes round all at once.
    pub lead: f32,
}

impl Way {
    pub const SWORD: Way = Way::new(1.0, FOLLOW, 0.0);
    /// Drawn through the foe.
    pub const SABRE: Way = Way::new(1.0, 1.55, 0.04);
    pub const GREAT_SWORD: Way = Way::new(1.0, 1.5, 0.08);
    /// Head-heavy: it bites and stays.
    pub const AXE: Way = Way::new(1.0, 1.1, 0.2);
    pub const GREAT_AXE: Way = Way::new(0.95, 1.2, 0.18);
    /// Short and quick, near the body.
    pub const DAGGER: Way = Way::new(0.7, 0.95, 0.0);
    /// Turned about its middle with both hands.
    pub const STAFF: Way = Way::new(0.75, 1.05, 0.0);
    pub const GLAIVE: Way = Way::new(0.9, 1.3, 0.1);

    const fn new(back: f32, through: f32, lead: f32) -> Self {
        Self {
            back,
            through,
            lead,
        }
    }
}

/// What a stroke is made with, as far as it changes the way of the hand.
#[derive(Clone, Copy, Debug)]
pub struct Haft {
    /// From the fist to the point, metres.
    pub length: f32,
    pub two_handed: bool,
    pub riding: bool,
    pub way: Way,
}

/// A blow in the striker's own frame, as it is wound or struck.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    /// Which of [`STROKES`], or [`STAB`].
    pub stroke: usize,
    /// 0 drawn back, 1 at the crosshair, 2 followed through.
    pub stage: f32,
    pub hand: Vec3,
    /// The weapon's direction from the hand to the point.
    pub blade: Vec3,
    /// The way the edge goes.
    pub edge: Vec3,
    /// The way the elbow points from the shoulder, if the stroke says so.
    pub elbow: Option<Vec3>,
}

impl Blow {
    /// The stab when the point has gone `done` of its way, 0..1, and stayed out.
    pub fn stab(high: bool, done: f32, haft: Haft) -> Self {
        let long = 0.7;
        let out = done / long;
        let (hand, blade, elbow) = STABS[usize::from(high)].at(out, haft);
        Self {
            stroke: STAB + usize::from(high),
            stage: if out < 1.0 {
                out
            } else {
                1.0 + (done - long) / (1.0 - long)
            },
            hand,
            blade,
            edge: Vec3::NEG_Y,
            elbow: Some(elbow),
        }
    }

    /// The slash from `side` when the blade has gone `done` of its way, 0..1.
    pub fn slash(side: Vec2, done: f32, haft: Haft) -> Self {
        let stroke = pick(side, None);
        let s = &STROKES[stroke];
        let front = s.back(haft.way);
        let swept = done * (front + haft.way.through);
        let stage = haft.way.stage(swept - front, front);
        let (hand, elbow) = s.held(stage, side, haft);
        let (sin, cos) = libm::sincosf(front - swept);
        Self {
            stroke,
            stage,
            hand,
            blade: s.blade(front - swept, side),
            edge: (side * -cos).extend(-sin),
            elbow: Some(elbow),
        }
    }
}

/// Hand and elbow at four moments: drawn back, half way, at the crosshair and followed through.
/// The fist is in the fighter's own frame (x right, y up, -z ahead, feet at the origin), the elbow
/// is the way it points from the shoulder.
pub struct Stroke {
    pub name: &'static str,
    /// Where its sector begins and ends and what side it was made for, degrees clockwise from
    /// above as the striker sees it.
    pub from: f32,
    pub to: f32,
    side: f32,
    /// How far behind the crosshair the blade is drawn, degrees.
    back: f32,
    fist: [Vec3; 4],
    elbow: [Vec3; 4],
}

const fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

pub const STROKES: [Stroke; 7] = [
    Stroke {
        name: "Overhead",
        from: 340.0,
        to: 20.0,
        side: 0.0,
        back: 121.0,
        fist: [
            v(0.14, 1.74, -0.18),
            v(0.19, 1.63, -0.44),
            v(0.16, 1.13, -0.61),
            v(0.03, 0.89, -0.35),
        ],
        elbow: [
            v(0.15, 0.4, -0.85),
            v(0.05, 0.1, -0.95),
            v(-0.1, -0.45, -0.85),
            v(-0.1, -0.95, 0.0),
        ],
    },
    Stroke {
        name: "Falling forehand",
        from: 20.0,
        to: 65.0,
        side: 45.0,
        back: 104.0,
        fist: [
            v(0.53, 1.51, 0.06),
            v(0.43, 1.43, -0.28),
            v(0.14, 1.14, -0.48),
            v(-0.22, 1.0, -0.24),
        ],
        elbow: [
            v(0.75, -0.05, 0.4),
            v(0.65, -0.45, -0.35),
            v(0.15, -0.7, -0.65),
            v(-0.4, -0.85, -0.35),
        ],
    },
    Stroke {
        name: "Level forehand",
        from: 65.0,
        to: 115.0,
        side: 90.0,
        back: 109.0,
        fist: [
            v(0.59, 1.15, 0.09),
            v(0.47, 1.12, -0.24),
            v(0.01, 1.3, -0.62),
            v(-0.31, 1.49, -0.39),
        ],
        elbow: [
            v(0.65, -0.55, 0.45),
            v(0.6, -0.62, -0.45),
            v(0.0, -0.5, -0.85),
            v(-0.92, -0.1, -0.35),
        ],
    },
    Stroke {
        name: "Rising forehand",
        from: 115.0,
        to: 180.0,
        side: 135.0,
        back: 78.0,
        fist: [
            v(0.46, 0.81, 0.24),
            v(0.32, 0.82, -0.21),
            v(0.03, 0.92, -0.55),
            v(-0.31, 1.47, -0.46),
        ],
        elbow: [
            v(0.25, -0.7, 0.65),
            v(0.25, -0.95, -0.05),
            v(0.0, -0.8, -0.55),
            v(-0.9, -0.05, -0.4),
        ],
    },
    Stroke {
        name: "Rising backhand",
        from: 180.0,
        to: 245.0,
        side: 225.0,
        back: 88.0,
        fist: [
            v(-0.14, 0.92, -0.3),
            v(0.11, 0.99, -0.44),
            v(0.39, 1.17, -0.53),
            v(0.67, 1.46, -0.05),
        ],
        elbow: [
            v(-0.45, -0.82, -0.35),
            v(-0.05, -0.95, -0.3),
            v(0.35, -0.8, -0.45),
            v(0.8, -0.2, -0.1),
        ],
    },
    Stroke {
        name: "Level backhand",
        from: 245.0,
        to: 295.0,
        side: 270.0,
        back: 115.0,
        fist: [
            v(-0.3, 1.41, -0.26),
            v(-0.06, 1.28, -0.4),
            v(0.36, 1.34, -0.53),
            v(0.7, 1.35, -0.1),
        ],
        elbow: [
            v(-0.8, -0.2, -0.5),
            v(-0.35, -0.42, -0.82),
            v(0.35, -0.42, -0.82),
            v(0.92, -0.25, 0.1),
        ],
    },
    Stroke {
        name: "Falling backhand",
        from: 295.0,
        to: 340.0,
        side: 315.0,
        back: 117.0,
        fist: [
            v(-0.18, 1.66, -0.24),
            v(-0.01, 1.54, -0.45),
            v(0.4, 1.1, -0.58),
            v(0.51, 0.93, -0.15),
        ],
        elbow: [
            v(-0.75, 0.05, -0.6),
            v(-0.5, -0.3, -0.75),
            v(0.15, -0.8, -0.55),
            v(0.55, -0.75, 0.3),
        ],
    },
];

/// Hand and elbow of a stab drawn back, half way and out, as in [`Stroke`].
pub struct Stab {
    pub name: &'static str,
    fist: [Vec3; 3],
    elbow: [Vec3; 3],
}

pub const STABS: [Stab; 2] = [
    Stab {
        name: "Stab from the hip",
        fist: [v(0.27, 1.06, 0.1), v(0.24, 1.2, -0.24), v(0.09, 1.31, -0.6)],
        elbow: [
            v(0.3, -0.45, 0.85),
            v(0.45, -0.9, 0.05),
            v(0.2, -0.45, -0.85),
        ],
    },
    Stab {
        name: "Stab from the shoulder",
        fist: [
            v(0.33, 1.62, 0.06),
            v(0.27, 1.6, -0.3),
            v(0.11, 1.44, -0.58),
        ],
        elbow: [
            v(0.85, -0.05, 0.4),
            v(0.75, 0.0, -0.6),
            v(0.35, -0.1, -0.95),
        ],
    },
];

impl Stab {
    /// Fist, blade and elbow when it is `out` so far, 0..1.
    pub fn at(&self, out: f32, haft: Haft) -> (Vec3, Vec3, Vec3) {
        let t = out.clamp(0.0, 1.0);
        // Through the middle one.
        let way = |k: &[Vec3; 3]| {
            k[0] * ((1.0 - t) * (1.0 - 2.0 * t))
                + k[1] * (4.0 * t * (1.0 - t))
                + k[2] * (t * (2.0 * t - 1.0))
        };
        let mut fist = way(&self.fist);
        if haft.two_handed {
            // Both hands hold it, before the body.
            fist.x = 0.06 + (fist.x - 0.06) * 0.8;
            fist.y = fist.y.min(1.46);
        }
        if haft.riding {
            fist.y = fist.y.max(1.05);
        } else {
            fist.z -= LONG_LUNGE * smooth(t);
        }
        // At the crosshair, wherever the hand is.
        let mark = Vec3::new(0.0, 1.32, -1.1 - haft.length);
        (
            fist,
            (mark - fist).normalize(),
            way(&self.elbow).normalize_or(Vec3::NEG_Y),
        )
    }
}

/// The side of the view a blow comes from (x right, y up), degrees clockwise from above.
pub fn clock(side: Vec2) -> f32 {
    libm::atan2f(side.x, side.y).to_degrees().rem_euclid(360.0)
}

/// From `a` round to `b` the short way, degrees.
fn round(a: f32, b: f32) -> f32 {
    (b - a + 180.0).rem_euclid(360.0) - 180.0
}

impl Way {
    /// Where in its stroke a blade is that is `past` radians beyond the crosshair, having begun
    /// `front` before it.
    pub fn stage(self, past: f32, front: f32) -> f32 {
        if past < 0.0 {
            1.0 + past / front
        } else {
            1.0 + past / self.through
        }
    }

    /// The part of the recorded stroke the hand is in at this stage of this weapon's.
    fn hand(self, stage: f32) -> f32 {
        let s = stage.clamp(0.0, 2.0);
        if s < 1.0 {
            1.0 - (1.0 - s) * self.back + self.lead * 4.0 * s * (1.0 - s)
        } else {
            1.0 + (s - 1.0) * (self.through / FOLLOW).min(1.0)
        }
    }
}

impl Stroke {
    /// How far behind the crosshair such a weapon is drawn, radians.
    pub fn back(&self, way: Way) -> f32 {
        self.back.to_radians() * way.back
    }

    /// The blade's direction when it is still so many radians from the crosshair.
    pub fn blade(&self, before: f32, side: Vec2) -> Vec3 {
        let (s, c) = libm::sincosf(before);
        (side * s).extend(-c)
    }

    /// Fist and elbow as [`Stroke::at`], for a man with this in his hands.
    pub fn held(&self, stage: f32, side: Vec2, haft: Haft) -> (Vec3, Vec3) {
        let (mut fist, elbow) = self.at(haft.way.hand(stage).max(0.0), side);
        if haft.two_handed {
            // The left hand has to reach the haft as well.
            fist.x = 0.08 + (fist.x - 0.08) * 0.6;
            fist.z = fist.z.min(-0.04);
        }
        if !haft.riding {
            fist.z -= LUNGE * smooth(stage);
        }
        // Long weapons keep off the ground, and all of them off the horse.
        let least = if haft.riding { 1.05 } else { 0.0 };
        let reach = (haft.length - 0.9).max(0.0) * 0.4 * smooth((1.3 - fist.y) * 3.0);
        fist.y = (fist.y + reach).max(least);
        (fist, elbow)
    }

    fn middle(&self) -> f32 {
        self.from + (self.to - self.from).rem_euclid(360.0) * 0.5
    }

    /// How far a side is outside this sector, degrees; less than nothing within.
    fn outside(&self, at: f32) -> f32 {
        round(self.middle(), at).abs() - (self.to - self.from).rem_euclid(360.0) * 0.5
    }

    /// Fist and elbow at `stage`: 0 drawn back, 1 at the crosshair, 2 followed through; turned to a
    /// blow from `side`.
    pub fn at(&self, stage: f32, side: Vec2) -> (Vec3, Vec3) {
        let s = stage.clamp(0.0, 2.0);
        // The first two parts take half a stage each.
        let (n, t) = if s < 1.0 {
            ((s * 2.0) as usize, (s * 2.0).fract())
        } else {
            (2, s - 1.0)
        };
        let slope = |k: &[Vec3; 4], i: usize| match i {
            0 | 3 => Vec3::ZERO,
            1 => k[2] - k[0],
            // Between parts of unlike length, in units of the shorter.
            _ => (k[3] - k[1]) / 1.5,
        };
        let way = |k: &[Vec3; 4]| {
            let long = if n == 2 { 2.0 } else { 1.0 };
            let (a, b) = (slope(k, n) * 0.5 * long, slope(k, n + 1) * 0.5 * long);
            let (t2, t3) = (t * t, t * t * t);
            k[n] * (2.0 * t3 - 3.0 * t2 + 1.0)
                + a * (t3 - 2.0 * t2 + t)
                + k[n + 1] * (3.0 * t2 - 2.0 * t3)
                + b * (t3 - t2)
        };
        // Clockwise as he sees it is a turn about his line of sight.
        let (sin, cos) = libm::sincosf(-(round(self.side, clock(side)) * 0.6).to_radians());
        let turn = |v: Vec3| Vec3::new(cos * v.x - sin * v.y, sin * v.x + cos * v.y, v.z);
        let about = Vec3::new(0.13, 1.28, 0.0);
        (
            about + turn(way(&self.fist) - about),
            turn(way(&self.elbow).normalize_or(Vec3::NEG_Y)),
        )
    }
}

/// The stroke for a blow from this side. One already begun is kept a little past its sector's end.
pub fn pick(side: Vec2, now: Option<usize>) -> usize {
    let at = clock(side);
    if let Some(k) = now
        && STROKES[k].outside(at) < 7.0
    {
        return k;
    }
    (0..STROKES.len())
        .min_by(|&a, &b| STROKES[a].outside(at).total_cmp(&STROKES[b].outside(at)))
        .unwrap_or(LEVEL_FOREHAND)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_side_has_the_stroke_of_its_sector() {
        let of = |d: f32| {
            let a = d.to_radians();
            STROKES[pick(Vec2::new(a.sin(), a.cos()), None)].name
        };
        for (d, name) in [
            (0.0, "Overhead"),
            (45.0, "Falling forehand"),
            (90.0, "Level forehand"),
            (150.0, "Rising forehand"),
            (210.0, "Rising backhand"),
            (270.0, "Level backhand"),
            (320.0, "Falling backhand"),
        ] {
            assert_eq!(of(d), name);
        }
        // Not from one to the other and back at the edge of a sector.
        let edge = |d: f32| Vec2::new(d.to_radians().sin(), d.to_radians().cos());
        assert_eq!(pick(edge(119.0), Some(LEVEL_FOREHAND)), LEVEL_FOREHAND);
        assert_eq!(pick(edge(130.0), Some(LEVEL_FOREHAND)), 3);
    }

    #[test]
    fn a_stroke_goes_through_its_moments_without_a_jump() {
        for s in &STROKES {
            let a = s.side.to_radians();
            let side = Vec2::new(a.sin(), a.cos());
            for (stage, k) in [(0.0, 0), (0.5, 1), (1.0, 2), (2.0, 3)] {
                assert!(s.at(stage, side).0.distance(s.fist[k]) < 1e-3, "{}", s.name);
            }
            for n in 0..200 {
                let (a, b) = (n as f32 / 100.0, (n + 1) as f32 / 100.0);
                assert!(
                    s.at(a, side).0.distance(s.at(b, side).0) < 0.02,
                    "{}",
                    s.name
                );
            }
        }
    }
}
