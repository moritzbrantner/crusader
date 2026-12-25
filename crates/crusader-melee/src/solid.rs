//! What of a man is solid: helmet, trunk, legs, arms, what he strikes with and his shield, as thick
//! as the figures are drawn (measured on the models, sleeves and mail and all). The arms are moved
//! so that none of it goes into anything else ([`crate::upper`]), and the same shapes tell
//! afterwards whether it did.

use crate::body::{Body, FIST, PALM};
use glam::{Mat3, Quat, Vec3};

/// A shield as the figures carry it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Board {
    Kite,
    /// Its radius, metres.
    Round(f32),
}

/// What stands off the line of a weapon along its edge: a crossguard, or the head of an axe or a
/// mace. Metres; all 0 for nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Across {
    /// How far before the fist.
    at: f32,
    /// How far out toward the leading edge, and the other way.
    front: f32,
    back: f32,
    /// How far the cutting edge at its front runs up and down.
    edge: f32,
}

impl Across {
    pub const NONE: Self = Self::guard(0.0, 0.0);

    pub const fn guard(at: f32, half: f32) -> Self {
        Self {
            at,
            front: half,
            back: half,
            edge: 0.0,
        }
    }

    /// The head of an axe or mace, the middle of it so far before the fist.
    pub const fn head(at: f32, front: f32, back: f32, edge: f32) -> Self {
        Self {
            at,
            front,
            back,
            edge,
        }
    }

    /// Its lines in a fist that holds a weapon so.
    fn lines(self, fist: Vec3, blade: Vec3, lead: Vec3) -> [Option<(Vec3, Vec3)>; 2] {
        let (at, tip) = (fist + blade * self.at, lead * self.front);
        let up = blade * self.edge;
        [
            (self.front > 0.0).then(|| (at - lead * self.back, at + tip)),
            (self.edge > 0.0).then(|| (at + tip - up, at + tip + up)),
        ]
    }
}

/// A box or a disc with rounded edges.
#[derive(Clone, Copy, Debug)]
pub struct Solid {
    pub at: Vec3,
    pub turn: Quat,
    /// Half its size without the rounding; of a disc its radius and half its thickness (z).
    half: Vec3,
    round: f32,
    disc: bool,
}

impl Solid {
    pub fn block(at: Vec3, turn: Quat, half: Vec3, round: f32) -> Self {
        Self {
            at,
            turn,
            half,
            round,
            disc: false,
        }
    }

    pub fn rod(a: Vec3, b: Vec3, round: f32) -> Self {
        let turn = Quat::from_rotation_arc(Vec3::Y, (b - a).normalize_or(Vec3::Y));
        let half = Vec3::Y * (a.distance(b) * 0.5);
        Self::block((a + b) * 0.5, turn, half, round)
    }

    /// The same seen from `root` by one turned by `back`'s inverse.
    pub(crate) fn seen(&self, back: Quat, root: Vec3) -> Self {
        Self {
            at: back * (self.at - root),
            turn: (back * self.turn).normalize(),
            ..*self
        }
    }

    /// The same with everything behind it.
    fn and_behind(&self) -> Self {
        let far = 0.3;
        Self {
            at: self.at + self.turn * Vec3::Z * far,
            half: self.half + Vec3::Z * far,
            ..*self
        }
    }

    fn reach(&self) -> f32 {
        self.half.length() + self.round
    }

    /// How far outside a point of its own frame is; less than nothing inside.
    fn beyond(&self, p: Vec3) -> f32 {
        let q = if self.disc {
            Vec3::new(p.x.hypot(p.y) - self.half.x, p.z.abs() - self.half.z, -1.0)
        } else {
            p.abs() - self.half
        };
        q.max(Vec3::ZERO).length() + q.max_element().min(0.0) - self.round
    }

    /// The nearest a line from `a` to `b` comes: how far along it, how far outside, and the way out.
    fn near(&self, a: Vec3, b: Vec3) -> (f32, f32, Vec3) {
        let back = self.turn.inverse();
        let (a, b) = (back * (a - self.at), back * (b - self.at));
        // The distance from a convex thing has one lowest place along a line.
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        if a.distance_squared(b) > 1e-6 {
            for _ in 0..14 {
                let (l, r) = (lo + (hi - lo) * 0.382, lo + (hi - lo) * 0.618);
                if self.beyond(a.lerp(b, l)) < self.beyond(a.lerp(b, r)) {
                    hi = r;
                } else {
                    lo = l;
                }
            }
        }
        let t = [0.0, (lo + hi) * 0.5, 1.0]
            .into_iter()
            .min_by(|x, y| {
                self.beyond(a.lerp(b, *x))
                    .total_cmp(&self.beyond(a.lerp(b, *y)))
            })
            .unwrap_or(0.0);
        let p = a.lerp(b, t);
        let e = 1e-3;
        let slope = Vec3::new(
            self.beyond(p + Vec3::X * e) - self.beyond(p - Vec3::X * e),
            self.beyond(p + Vec3::Y * e) - self.beyond(p - Vec3::Y * e),
            self.beyond(p + Vec3::Z * e) - self.beyond(p - Vec3::Z * e),
        );
        (
            t,
            self.beyond(p),
            self.turn * slope.normalize_or(Vec3::NEG_Z),
        )
    }
}

/// How thick upper arm, forearm and hand are from the bone. Sleeves are wider and give.
const LIMB: [f32; 3] = [0.062, 0.05, 0.045];
/// Half a blade or a haft.
const STEEL: f32 = 0.016;
const GUARD: f32 = 0.009;

/// The trunk and what stands on it, in the frames that carry it.
pub fn head(neck: Vec3, bent: Quat, head: Quat) -> Solid {
    let at = neck + bent * crate::body::HEAD + head * Vec3::new(0.0, 0.035, -0.02);
    Solid::block(at, head, Vec3::Y * 0.055, 0.125)
}

pub fn chest(at: Vec3, trunk: Quat) -> Solid {
    let half = Vec3::new(0.08, 0.07, 0.03);
    Solid::block(
        at + trunk * Vec3::new(0.0, 0.004, -0.073),
        trunk,
        half,
        0.115,
    )
}

pub fn waist(pelvis: Vec3, chest: Vec3, bent: Quat) -> Solid {
    let at = (pelvis + chest) * 0.5 + bent * Vec3::new(0.0, -0.06, -0.05);
    Solid::block(at, bent, Vec3::new(0.065, 0.06, 0.025), 0.11)
}

pub fn hips(at: Vec3, hips: Quat) -> Solid {
    let half = Vec3::new(0.08, 0.02, 0.025);
    Solid::block(at + hips * Vec3::new(0.0, 0.0, -0.02), hips, half, 0.115)
}

/// A horse under a man whose feet would stand at `at`, looking `heading` its own way.
pub fn horse(at: Vec3, heading: Quat) -> [Solid; 2] {
    let rod = |a: Vec3, b: Vec3, r: f32| Solid::rod(at + heading * a, at + heading * b, r);
    [
        rod(Vec3::new(0.0, 1.1, 0.8), Vec3::new(0.0, 1.13, -0.5), 0.3),
        rod(
            Vec3::new(0.0, 1.35, -0.75),
            Vec3::new(0.0, 1.95, -1.2),
            0.12,
        ),
    ]
}

pub fn thigh(hip: Vec3, knee: Vec3) -> Solid {
    Solid::rod(hip, knee, 0.08)
}

/// How steeply a forearm lies across the back of its shield, radians.
const STRAPS: f32 = 0.6;

impl Board {
    /// How the board stands on a left hand whose fingers and thumb point so: the way it faces and
    /// its upward edge. The straps lead the forearm up across its back, elbow low.
    pub fn stands(finger: Vec3, thumb: Vec3) -> (Vec3, Vec3) {
        let (s, c) = STRAPS.sin_cos();
        (
            thumb.cross(finger).normalize_or(Vec3::NEG_Z),
            (thumb * c + finger * s).normalize_or(Vec3::Y),
        )
    }

    /// The way the thumb points under a board that faces so and stands upright.
    pub fn thumb(face: Vec3) -> Vec3 {
        let up = (Vec3::Y - face * face.y).normalize_or(Vec3::Y);
        let (s, c) = STRAPS.sin_cos();
        up * c - face.cross(up) * s
    }

    /// What it is made of, on a fist at `at`.
    pub fn solids(self, at: Vec3, face: Vec3, up: Vec3) -> ([Solid; 2], usize) {
        let z = -face;
        let x = up.cross(z).normalize_or(Vec3::X);
        let turn = Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z)).normalize();
        let put = |c: Vec3, half: Vec3, round: f32| Solid::block(at + turn * c, turn, half, round);
        match self {
            // Bowed about its length and pointed below.
            Board::Kite => (
                [
                    put(
                        Vec3::new(0.0, 0.17, -0.022),
                        Vec3::new(0.225, 0.17, 0.018),
                        0.03,
                    ),
                    put(
                        Vec3::new(0.0, -0.22, -0.035),
                        Vec3::new(0.1, 0.23, 0.005),
                        0.03,
                    ),
                ],
                2,
            ),
            Board::Round(r) => {
                let disc = Solid {
                    at: at + turn * Vec3::new(0.0, 0.0, -0.062),
                    turn,
                    half: Vec3::new(r - 0.03, 0.0, 0.008),
                    round: 0.03,
                    disc: true,
                };
                ([disc, disc], 1)
            }
        }
    }

    /// Places of its rim and middle, to keep it out of his own body.
    fn rim(self, at: Vec3, face: Vec3, up: Vec3) -> [Vec3; 9] {
        let right = face.cross(up);
        let local: [(f32, f32, f32); 9] = match self {
            Board::Kite => [
                (0.0, 0.38, 0.065),
                (0.25, 0.32, -0.03),
                (-0.25, 0.32, -0.03),
                (0.26, 0.1, -0.03),
                (-0.26, 0.1, -0.03),
                (0.17, -0.2, 0.02),
                (-0.17, -0.2, 0.02),
                (0.0, -0.49, 0.065),
                (0.0, -0.2, 0.065),
            ],
            Board::Round(r) => {
                let d = r * 0.707;
                [
                    (0.0, r, 0.03),
                    (d, d, 0.03),
                    (r, 0.0, 0.03),
                    (d, -d, 0.03),
                    (0.0, -r, 0.03),
                    (-d, -d, 0.03),
                    (-r, 0.0, 0.03),
                    (-d, d, 0.03),
                    (0.0, 0.0, 0.08),
                ]
            }
        };
        local.map(|(x, y, z)| at + right * x + up * y + face * z)
    }
}

/// What moves a thing: the trunk or legs, or an arm (right first) from its shoulder, elbow or
/// wrist on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    Body,
    /// Of the body, but not turned by the trunk's own freedoms.
    Legs,
    Arm(usize, usize),
    /// Of somebody else.
    Else,
}

/// Two things too near each other.
#[derive(Clone, Copy, Debug)]
pub struct Touch {
    pub what: (&'static str, &'static str),
    pub of: (Of, Of),
    pub at: (Vec3, Vec3),
    /// From the second to the first.
    pub way: Vec3,
    /// How far they are in each other, metres; less than nothing with room between.
    pub deep: f32,
}

/// Everything solid about a man at one moment.
#[derive(Clone, Copy, Debug)]
pub struct Figure {
    /// Shoulder, elbow, wrist and fist.
    pub arms: [[Vec3; 4]; 2],
    /// The butt, the fist's upper side and the point of what the right hand holds.
    pub weapon: Option<[Vec3; 2]>,
    /// The lines of its crossguard or head.
    pub across: [Option<(Vec3, Vec3)>; 2],
    /// The left hand is on it as well.
    pub both: bool,
    /// The shield: its fist, the way it faces and its upward edge.
    pub board: Option<(Board, Vec3, Vec3, Vec3)>,
    pub head: Solid,
    pub chest: Solid,
    pub waist: Solid,
    pub hips: Solid,
    pub thighs: [Solid; 2],
    /// The horse's barrel and neck.
    pub horse: Option<[Solid; 2]>,
}

const PARTS: [[&str; 3]; 2] = [
    ["right upper arm", "right forearm", "right hand"],
    ["left upper arm", "left forearm", "left hand"],
];

impl Figure {
    /// Tells `each` of everything nearer than `room`.
    pub fn touches(&self, room: f32, mut each: impl FnMut(Touch)) {
        // Past the knuckles.
        let part = |k: usize, n: usize| {
            let a = &self.arms[k];
            match n {
                2 => (a[2], a[3] + (a[3] - a[2]) * 0.2),
                _ => (a[n], a[n + 1]),
            }
        };
        let mut meets = |what: (&'static str, &'static str),
                         of: (Of, Of),
                         (a, b): (Vec3, Vec3),
                         thick: f32,
                         s: &Solid| {
            let far = (b - a).length() * 0.5 + thick + room + s.reach();
            if ((a + b) * 0.5).distance_squared(s.at) > far * far {
                return;
            }
            let (t, out, way) = s.near(a, b);
            let deep = thick - out;
            if deep > -room {
                let p = a.lerp(b, t);
                each(Touch {
                    what,
                    of,
                    at: (p, p - way * out),
                    way,
                    deep,
                });
            }
        };
        let trunk = [
            ("head", Of::Body, &self.head),
            ("chest", Of::Body, &self.chest),
            ("waist", Of::Body, &self.waist),
            ("hips", Of::Legs, &self.hips),
            ("right thigh", Of::Legs, &self.thighs[0]),
            ("left thigh", Of::Legs, &self.thighs[1]),
        ];
        let line = self.weapon.map(|[from, to]| (from, to));
        let [guard, edge] = self.across;
        let steel = [
            ("weapon", line, STEEL),
            ("its crossguard or head", guard, GUARD),
            ("its edge", edge, GUARD),
        ];
        let steel = || {
            steel
                .into_iter()
                .filter_map(|(name, line, thick)| Some((name, line?, thick)))
        };
        for (name, s) in self
            .horse
            .iter()
            .flat_map(|[barrel, neck]| [("horse", barrel), ("horse's neck", neck)])
        {
            for (k, names) in PARTS.iter().enumerate() {
                for n in 1..3 {
                    let of = (Of::Arm(k, n), Of::Legs);
                    meets((names[n], name), of, part(k, n), LIMB[n], s);
                }
            }
            for (what, line, thick) in steel() {
                meets((what, name), (Of::Arm(0, 2), Of::Legs), line, thick, s);
            }
        }
        for (name, of, s) in trunk {
            // What both hands hold is before him: pushed out behind his back it would never come
            // round again.
            let wide = if self.both && matches!(name, "chest" | "waist" | "hips") {
                s.and_behind()
            } else {
                *s
            };
            for (k, names) in PARTS.iter().enumerate() {
                for n in 0..3 {
                    let (mut a, b) = part(k, n);
                    if n == 0 && name != "head" {
                        // It grows out of the chest.
                        a = a.lerp(b, 0.6);
                    }
                    meets(
                        (names[n], name),
                        (Of::Arm(k, n), of),
                        (a, b),
                        LIMB[n],
                        if n == 2 { &wide } else { s },
                    );
                }
            }
            for (what, line, thick) in steel() {
                // The weapon's line keeps the rest of it before him.
                let s = if what == "weapon" { &wide } else { s };
                meets((what, name), (Of::Arm(0, 2), of), line, thick, s);
            }
        }
        // Arm and arm, and what the right one holds.
        let right = (0..3).map(|n| (n, part(0, n), LIMB[n], Of::Arm(0, n), PARTS[0][n]));
        let held = steel().map(|(name, line, thick)| (3, line, thick, Of::Arm(0, 2), name));
        for (n, line, thick, of, name) in right.chain(held) {
            for m in 0..3 {
                // Hands on one haft are where they should be.
                if self.both && n + m > 2 && !(n == 3 && m == 0) {
                    continue;
                }
                let (a, b) = part(1, m);
                let s = Solid::rod(a, b, LIMB[m]);
                meets((name, PARTS[1][m]), (of, Of::Arm(1, m)), line, thick, &s);
            }
            if n == 3 {
                let (a, b) = part(0, 0);
                let s = Solid::rod(a, b, LIMB[0]);
                meets((name, PARTS[0][0]), (of, Of::Arm(0, 0)), line, thick, &s);
            }
        }
        let Some((board, at, face, up)) = self.board else {
            return;
        };
        let (solids, count) = board.solids(at, face, up);
        for s in &solids[..count] {
            for n in 0..3 {
                let (mut a, b) = part(0, n);
                if n == 0 {
                    a = a.lerp(b, 0.3);
                }
                let of = (Of::Arm(0, n), Of::Arm(1, 2));
                meets((PARTS[0][n], "shield"), of, (a, b), LIMB[n], s);
            }
            for (what, line, thick) in steel() {
                let of = (Of::Arm(0, 2), Of::Arm(1, 2));
                meets((what, "shield"), of, line, thick, s);
            }
        }
        for p in board.rim(at, face, up) {
            for (name, of, s) in trunk {
                meets(("shield", name), (Of::Arm(1, 2), of), (p, p), 0.01, s);
            }
            for s in self.horse.iter().flatten() {
                let of = (Of::Arm(1, 2), Of::Legs);
                meets(("shield", "horse"), of, (p, p), 0.01, s);
            }
        }
    }

    /// What another man meets of him: trunk and thighs, shield, arms and weapon, and his horse.
    pub fn bulk(&self) -> Vec<(&'static str, Solid)> {
        let [a, b] = &self.arms;
        let mut all = vec![
            ("head", self.head),
            ("chest", self.chest),
            ("waist", self.waist),
            ("hips", self.hips),
            ("thigh", self.thighs[0]),
            ("thigh", self.thighs[1]),
        ];
        if let Some((board, at, face, up)) = self.board {
            let (solids, count) = board.solids(at, face, up);
            all.extend(solids[..count].iter().map(|s| ("shield", *s)));
        }
        for a in [a, b] {
            all.extend((0..3).map(|n| ("arm", Solid::rod(a[n], a[n + 1], LIMB[n]))));
        }
        if let Some([from, to]) = self.weapon {
            all.push(("weapon", Solid::rod(from, to, STEEL)));
        }
        all.extend(self.horse.iter().flatten().map(|s| ("horse", *s)));
        all
    }

    /// Tells `each` of what of his arms, weapon and shield is nearer than `room` to these things
    /// of others.
    pub fn meets(&self, others: &[(&'static str, Solid)], room: f32, mut each: impl FnMut(Touch)) {
        let mut lines: Vec<(&'static str, Of, (Vec3, Vec3), f32)> = vec![];
        for k in 0..2 {
            for n in 0..3 {
                let a = &self.arms[k];
                lines.push(("arm", Of::Arm(k, n), (a[n], a[n + 1]), LIMB[n]));
            }
        }
        if let Some([from, to]) = self.weapon {
            lines.push(("weapon", Of::Arm(0, 2), (from, to), STEEL));
        }
        if let Some((board, at, face, up)) = self.board {
            let [top, .., low, _] = board.rim(at, face, up);
            let rim = board.rim(at, face, up);
            // Its middle line and the ways across are enough against something as large as a man.
            for line in [(top, low), (rim[1], rim[2]), (rim[3], rim[4])] {
                lines.push(("shield", Of::Arm(1, 2), line, 0.02));
            }
        }
        for (name, s) in others {
            for (what, of, (a, b), thick) in &lines {
                let far = (*b - *a).length() * 0.5 + thick + room + s.reach();
                if ((*a + *b) * 0.5).distance_squared(s.at) > far * far {
                    continue;
                }
                let (t, out, way) = s.near(*a, *b);
                let deep = thick - out;
                if deep > -room {
                    let p = a.lerp(*b, t);
                    each(Touch {
                        what: (what, name),
                        of: (*of, Of::Else),
                        at: (p, p - way * out),
                        way,
                        deep,
                    });
                }
            }
        }
    }

    /// The deepest anything is in anything else, and what.
    pub fn worst(&self) -> Option<Touch> {
        let mut most: Option<Touch> = None;
        self.touches(0.0, |t| {
            if most.is_none_or(|m| t.deep > m.deep) {
                most = Some(t);
            }
        });
        most
    }
}

/// The butt and point of a weapon in a fist.
pub fn weapon(fist: Vec3, blade: Vec3, length: f32, butt: f32) -> Option<[Vec3; 2]> {
    (length > 0.0).then(|| [fist - blade * butt.max(0.06), fist + blade * length])
}

/// The lines of a weapon's crossguard or head; none without the weapon.
pub fn across(
    fist: Vec3,
    blade: Vec3,
    lead: Vec3,
    length: f32,
    across: Across,
) -> [Option<(Vec3, Vec3)>; 2] {
    if length > 0.0 {
        across.lines(fist, blade, lead)
    } else {
        [None; 2]
    }
}

/// The figure a posed body makes.
pub fn figure(
    body: &Body,
    length: f32,
    butt: f32,
    head_or_guard: Across,
    both: bool,
    board: Option<Board>,
) -> Figure {
    let (j, f) = (&body.joints, &body.frames);
    let arms = [0, 1].map(|k| [j.shoulder[k], j.elbow[k], j.wrist[k], j.hand[k]]);
    Figure {
        arms,
        weapon: weapon(j.hand[0], body.point[0], length, butt),
        across: across(j.hand[0], body.point[0], body.edge, length, head_or_guard),
        both,
        board: board
            .zip(body.held.shield)
            .map(|(b, (at, face, up))| (b, at, face, up)),
        head: head(j.neck, f.trunk.slerp(f.head, 0.5), f.head),
        chest: chest(j.chest, f.trunk),
        waist: waist(j.pelvis, j.chest, f.hips.slerp(f.trunk, 0.5)),
        hips: hips(j.pelvis, f.hips),
        thighs: [0, 1].map(|k| thigh(j.hip[k], j.knee[k])),
        horse: None,
    }
}

/// From a wrist to the middle of its fist, in the hand's frame. `side` is 1 for the right.
pub fn fist(side: f32) -> Vec3 {
    Vec3::new(-side * PALM, -FIST, 0.0)
}
