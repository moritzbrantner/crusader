//! The kinds of slash. A sword coming from below is not one from above turned round: every sector
//! of the circle has a stroke of its own, with its own backswing, way of the hand, elbow and body,
//! forehand on the right and backhand on the left. They are taken from a swordsman's recorded
//! strokes (`art/motion`); within its sector a stroke is turned to the exact side asked for.

use glam::{Quat, Vec2, Vec3};

pub const OVERHEAD: usize = 0;
pub const LEVEL_FOREHAND: usize = 2;
pub const LEVEL_BACKHAND: usize = 5;
/// After the slashes among the recorded blows.
pub const STAB: usize = 7;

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
    pub back: f32,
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

/// The side of the view a blow comes from (x right, y up), degrees clockwise from above.
pub fn clock(side: Vec2) -> f32 {
    side.x.atan2(side.y).to_degrees().rem_euclid(360.0)
}

/// From `a` round to `b` the short way, degrees.
fn round(a: f32, b: f32) -> f32 {
    (b - a + 180.0).rem_euclid(360.0) - 180.0
}

impl Stroke {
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
        let turn = Quat::from_rotation_z(-(round(self.side, clock(side)) * 0.6).to_radians());
        let about = Vec3::new(0.13, 1.28, 0.0);
        (
            about + turn * (way(&self.fist) - about),
            turn * way(&self.elbow).normalize_or(Vec3::NEG_Y),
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
