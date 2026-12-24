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
    pub const AXE: Way = Way::new(1.0, 1.1, 0.12);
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
    /// Levelled with the left hand leading, the right one by the hip.
    pub pole: bool,
    pub riding: bool,
    /// A shield on the left arm.
    pub shielded: bool,
    pub way: Way,
}

/// A blow in the striker's own frame, as it is wound or struck.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    /// Which of [`STROKES`], or [`STAB`].
    pub stroke: usize,
    /// The side a slash comes from, x right and y up.
    pub side: Vec2,
    /// How much of the winding or the striking is over in time, 0..1.
    pub over: f32,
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
            side: Vec2::Y,
            over: 0.0,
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
        let front = back(side, haft);
        let swept = done * (front + haft.way.through);
        let stage = haft.way.stage(swept - front, front);
        let (hand, elbow) = held(stage, side, haft);
        let (sin, cos) = libm::sincosf(front - swept);
        Self {
            stroke: pick(side, None),
            side,
            over: 0.0,
            stage,
            hand,
            blade: blade(front - swept, side),
            edge: (side * -cos).extend(-sin),
            elbow: Some(elbow),
        }
    }
}

/// The lowest side a man on foot can strike from, degrees from straight above: past it he would
/// have to cut upward between his own feet, with an arm that has nowhere to go.
pub const LOWEST: f32 = 160.0;
/// And a rider, over his horse.
pub const LOWEST_RIDING: f32 = 100.0;

/// The nearest side he can strike from to one at `at` degrees clockwise from above.
pub fn possible(at: f32, riding: bool) -> f32 {
    let lowest = if riding { LOWEST_RIDING } else { LOWEST };
    round(0.0, at).clamp(-lowest, lowest).rem_euclid(360.0)
}

/// The two strokes a side lies between and how far it is from the first to the second, 0..1:
/// from one to the next there is no jump. Between the two that rise there is no way across.
fn between(side: Vec2) -> (usize, usize, f32) {
    let at = clock(side);
    let n = STROKES.len();
    for (a, one) in STROKES.iter().enumerate() {
        let b = (a + 1) % n;
        let (from, wide) = (one.side, round(one.side, STROKES[b].side));
        let past = round(from, at);
        if past < 0.0 || past >= wide {
            continue;
        }
        return if wide > 60.0 {
            let one = if past < wide * 0.5 { a } else { b };
            (one, one, 0.0)
        } else {
            (a, b, smooth(past / wide))
        };
    }
    (LEVEL_FOREHAND, LEVEL_FOREHAND, 0.0)
}

/// How far a man draws back a low or level backhand beside a shield, degrees: further, the blade
/// would have to go where the shield is.
const BESIDE_SHIELD: f32 = 58.0;

/// How far behind the crosshair such a weapon is drawn for a slash from this side, radians.
pub fn back(side: Vec2, haft: Haft) -> f32 {
    let (a, b, t) = between(side);
    let deg = STROKES[a].back + (STROKES[b].back - STROKES[a].back) * t;
    let mut deg = deg * haft.way.back;
    if haft.shielded {
        // Over the shoulder, from 320 degrees on, there is room again.
        let low = smooth((320.0 - clock(side)) / 40.0) * smooth((clock(side) - 180.0) / 20.0);
        deg += (BESIDE_SHIELD.min(deg) - deg) * low;
    }
    deg.to_radians()
}

/// The blade's direction when it is still so many radians from the crosshair.
pub fn blade(before: f32, side: Vec2) -> Vec3 {
    let (s, c) = libm::sincosf(before);
    (side * s).extend(-c)
}

/// Fist and elbow of a slash from `side` for a man with this in his hands, at `stage`: 0 drawn
/// back, 1 at the crosshair, 2 followed through.
pub fn held(stage: f32, side: Vec2, haft: Haft) -> (Vec3, Vec3) {
    let (a, b, t) = between(side);
    let (one, two) = (
        STROKES[a].held(stage, side, haft),
        STROKES[b].held(stage, side, haft),
    );
    (
        one.0.lerp(two.0, t),
        one.1.lerp(two.1, t).normalize_or(Vec3::NEG_Y),
    )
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
    one: Hands<4>,
    /// The same with both hands on it.
    both: Hands<4>,
}

/// The way of the right fist and elbow.
#[derive(Clone, Copy, Debug)]
pub struct Hands<const N: usize> {
    pub fist: [Vec3; N],
    pub elbow: [Vec3; N],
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
        one: Hands {
            fist: [
                v(0.10, 1.77, -0.20),
                v(0.17, 1.61, -0.52),
                v(0.14, 1.12, -0.63),
                v(0.12, 0.71, -0.41),
            ],
            elbow: [
                v(0.06, 0.97, -0.77),
                v(-0.02, 0.23, -1.33),
                v(0.05, -0.68, -1.03),
                v(0.70, -1.03, 0.20),
            ],
        },
        both: Hands {
            fist: [
                v(0.21, 1.71, -0.34),
                v(0.10, 1.60, -0.53),
                v(-0.03, 1.11, -0.68),
                v(-0.07, 0.63, -0.52),
            ],
            elbow: [
                v(0.53, -0.03, -1.25),
                v(0.24, -0.24, -0.78),
                v(0.02, -0.58, -0.37),
                v(-0.63, -2.32, -0.63),
            ],
        },
    },
    Stroke {
        name: "Falling forehand",
        from: 20.0,
        to: 65.0,
        side: 45.0,
        back: 104.0,
        one: Hands {
            fist: [
                v(0.57, 1.41, -0.12),
                v(0.35, 1.35, -0.32),
                v(0.14, 1.06, -0.40),
                v(-0.14, 0.84, -0.26),
            ],
            elbow: [
                v(0.54, -1.24, 0.42),
                v(0.63, -0.95, 0.16),
                v(0.68, -1.15, 0.08),
                v(0.56, -0.51, -0.20),
            ],
        },
        both: Hands {
            fist: [
                v(0.39, 1.39, -0.21),
                v(0.30, 1.37, -0.41),
                v(-0.02, 1.12, -0.56),
                v(-0.32, 0.88, -0.46),
            ],
            elbow: [
                v(0.37, -1.40, -0.71),
                v(-0.03, -0.91, -0.46),
                v(-0.39, -0.65, 0.01),
                v(-0.69, -0.78, -0.21),
            ],
        },
    },
    Stroke {
        name: "Level forehand",
        from: 65.0,
        to: 115.0,
        side: 90.0,
        back: 109.0,
        one: Hands {
            fist: [
                v(0.55, 1.12, -0.06),
                v(0.45, 1.15, -0.33),
                v(0.07, 1.08, -0.52),
                v(-0.28, 1.34, -0.50),
            ],
            elbow: [
                v(0.30, -0.98, 0.24),
                v(0.29, -0.92, 0.10),
                v(0.49, -1.59, -0.43),
                v(-0.49, -0.72, -0.25),
            ],
        },
        both: Hands {
            fist: [
                v(0.72, 1.09, -0.07),
                v(0.49, 1.23, -0.25),
                v(0.06, 1.21, -0.62),
                v(-0.40, 1.35, -0.57),
            ],
            elbow: [
                v(-0.35, -0.69, 0.38),
                v(-0.13, -1.30, -1.53),
                v(-0.43, -1.81, -0.97),
                v(0.18, -1.23, -0.04),
            ],
        },
    },
    Stroke {
        name: "Rising forehand",
        from: 115.0,
        to: 180.0,
        side: 135.0,
        back: 78.0,
        one: Hands {
            fist: [
                v(0.44, 0.79, 0.21),
                v(0.42, 0.80, -0.13),
                v(0.14, 0.99, -0.52),
                v(-0.28, 1.46, -0.68),
            ],
            elbow: [
                v(-0.08, -0.29, 0.40),
                v(0.69, -1.16, 0.25),
                v(0.77, -1.10, -0.67),
                v(-0.41, -0.51, -0.78),
            ],
        },
        both: Hands {
            fist: [
                v(0.33, 0.83, -0.01),
                v(0.24, 0.82, -0.17),
                v(-0.06, 0.99, -0.48),
                v(-0.29, 1.46, -0.51),
            ],
            elbow: [
                v(0.01, -1.30, 0.37),
                v(0.78, -0.47, -0.88),
                v(0.01, -1.46, 0.08),
                v(-0.10, -0.84, -0.76),
            ],
        },
    },
    Stroke {
        name: "Rising backhand",
        from: 180.0,
        to: 245.0,
        side: 225.0,
        back: 88.0,
        one: Hands {
            fist: [
                v(0.01, 0.91, -0.36),
                v(0.19, 1.01, -0.49),
                v(0.48, 1.17, -0.44),
                v(0.80, 1.42, -0.16),
            ],
            elbow: [
                v(0.12, -0.60, 0.43),
                v(0.47, -0.95, 0.41),
                v(0.96, -1.21, -0.10),
                v(1.07, -0.50, 0.07),
            ],
        },
        both: Hands {
            fist: [
                v(-0.05, 0.91, -0.35),
                v(0.06, 0.94, -0.44),
                v(0.34, 0.99, -0.50),
                v(0.59, 1.51, -0.24),
            ],
            elbow: [
                v(-0.08, 0.79, 0.58),
                v(-0.14, -1.04, -0.07),
                v(0.03, -0.50, -0.01),
                v(0.59, -1.44, -0.62),
            ],
        },
    },
    Stroke {
        name: "Level backhand",
        from: 245.0,
        to: 295.0,
        side: 270.0,
        back: 115.0,
        one: Hands {
            fist: [
                v(-0.22, 1.12, -0.49),
                v(-0.07, 1.20, -0.53),
                v(0.33, 1.24, -0.43),
                v(0.78, 1.33, -0.14),
            ],
            elbow: [
                v(-0.97, -0.05, -0.43),
                v(-0.66, -0.66, -0.38),
                v(0.85, -0.51, -1.07),
                v(0.50, -0.27, 0.10),
            ],
        },
        both: Hands {
            fist: [
                v(-0.08, 1.40, -0.68),
                v(-0.01, 1.33, -0.42),
                v(0.07, 1.42, -0.67),
                v(0.63, 1.14, -0.32),
            ],
            elbow: [
                v(-0.72, -0.77, -0.27),
                v(-0.27, -0.88, -0.33),
                v(-0.41, -0.25, -1.13),
                v(2.08, 1.41, -0.34),
            ],
        },
    },
    Stroke {
        name: "Falling backhand",
        from: 295.0,
        to: 340.0,
        side: 315.0,
        back: 117.0,
        one: Hands {
            fist: [
                v(-0.11, 1.59, -0.46),
                v(0.17, 1.49, -0.54),
                v(0.36, 1.12, -0.53),
                v(0.57, 0.80, -0.19),
            ],
            elbow: [
                v(-0.50, 0.01, -0.42),
                v(-0.26, -1.96, -0.54),
                v(0.76, -1.09, -0.40),
                v(0.50, -0.70, 0.45),
            ],
        },
        both: Hands {
            fist: [
                v(-0.02, 1.59, -0.23),
                v(-0.05, 1.62, -0.59),
                v(0.12, 1.16, -0.77),
                v(0.45, 0.82, -0.55),
            ],
            elbow: [
                v(-1.89, -1.40, -0.11),
                v(-1.20, -0.84, -0.60),
                v(-0.23, -0.67, -1.04),
                v(0.62, -1.36, -0.02),
            ],
        },
    },
];

/// Hand and elbow of a stab drawn back, half way and out, as in [`Stroke`].
pub struct Stab {
    pub name: &'static str,
    one: Hands<3>,
    both: Hands<3>,
}

pub const STABS: [Stab; 2] = [
    Stab {
        name: "Stab from the hip",
        one: Hands {
            fist: [
                v(0.27, 1.06, 0.06),
                v(0.19, 1.2, -0.28),
                v(0.08, 1.29, -0.56),
            ],
            elbow: [
                v(0.54, -0.95, 0.76),
                v(0.95, -0.71, -0.29),
                v(0.99, -0.68, -0.62),
            ],
        },
        both: Hands {
            fist: [
                v(0.34, 0.98, -0.20),
                v(0.27, 1.12, -0.36),
                v(0.12, 1.27, -0.56),
            ],
            elbow: [v(0.6, -0.7, 0.4), v(0.7, -0.7, 0.0), v(0.55, -0.45, -0.6)],
        },
    },
    Stab {
        name: "Stab from the shoulder",
        one: Hands {
            fist: [
                v(0.32, 1.47, -0.06),
                v(0.34, 1.52, -0.35),
                v(0.18, 1.41, -0.52),
            ],
            elbow: [
                v(0.32, 0.03, 0.81),
                v(1.25, 0.50, -0.93),
                v(0.68, -0.00, -1.35),
            ],
        },
        both: Hands {
            fist: [
                v(0.29, 1.51, -0.29),
                v(0.29, 1.40, -0.46),
                v(0.13, 1.30, -0.42),
            ],
            elbow: [
                v(0.50, -0.59, 0.51),
                v(1.83, 0.60, -0.48),
                v(0.88, -0.23, -0.78),
            ],
        },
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
        let hands = if haft.two_handed && !haft.pole {
            &self.both
        } else {
            &self.one
        };
        let mut fist = way(&hands.fist);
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
            way(&hands.elbow).normalize_or(Vec3::NEG_Y),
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

    /// Fist and elbow as [`Stroke::at`], for a man with this in his hands.
    pub fn held(&self, stage: f32, side: Vec2, haft: Haft) -> (Vec3, Vec3) {
        let hands = if haft.two_handed {
            &self.both
        } else {
            &self.one
        };
        let (mut fist, elbow) = self.at(hands, haft.way.hand(stage).max(0.0), side);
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
    fn at(&self, hands: &Hands<4>, stage: f32, side: Vec2) -> (Vec3, Vec3) {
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
            about + turn(way(&hands.fist) - about),
            turn(way(&hands.elbow).normalize_or(Vec3::NEG_Y)),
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
    fn a_little_further_round_is_nearly_the_same_blow() {
        for two_handed in [false, true] {
            let haft = Haft {
                length: 0.86,
                two_handed,
                pole: false,
                riding: false,
                shielded: false,
                way: Way::SWORD,
            };
            for d in (0..360).filter(|d| !(178..=181).contains(d)) {
                let side = |d: i32| {
                    let a = (d as f32).to_radians();
                    Vec2::new(a.sin(), a.cos())
                };
                for n in 0..=20 {
                    let done = n as f32 / 20.0;
                    let (a, b) = (
                        Blow::slash(side(d), done, haft),
                        Blow::slash(side(d + 1), done, haft),
                    );
                    assert!(a.hand.distance(b.hand) < 0.03, "{d}: {} {}", a.hand, b.hand);
                    assert!(a.blade.distance(b.blade) < 0.06, "{d}");
                }
            }
        }
    }

    #[test]
    fn nobody_strikes_upward_between_his_feet() {
        assert_eq!(possible(45.0, false), 45.0);
        assert_eq!(possible(175.0, false), 160.0);
        assert_eq!(possible(185.0, false), 200.0);
        assert_eq!(possible(200.0, true), 260.0);
    }

    #[test]
    fn a_stroke_goes_through_its_moments_without_a_jump() {
        for s in &STROKES {
            let a = s.side.to_radians();
            let side = Vec2::new(a.sin(), a.cos());
            for hands in [&s.one, &s.both] {
                for (stage, k) in [(0.0, 0), (0.5, 1), (1.0, 2), (2.0, 3)] {
                    assert!(
                        s.at(hands, stage, side).0.distance(hands.fist[k]) < 1e-3,
                        "{}",
                        s.name
                    );
                }
                for n in 0..200 {
                    let (a, b) = (n as f32 / 100.0, (n + 1) as f32 / 100.0);
                    assert!(
                        s.at(hands, a, side).0.distance(s.at(hands, b, side).0) < 0.02,
                        "{}",
                        s.name
                    );
                }
            }
        }
    }
}
