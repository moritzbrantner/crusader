//! Coats and cloaks as cloth: falls of weighted points hung from the waist and the shoulders that
//! swing, drag behind, lie over knees and saddle and settle on the ground. The figure's skirt
//! and cape joints follow them ([`crate::rig`]).

use crate::body::{Body, Seat};
use crate::rig::rig;
use glam::{Quat, Vec3};
use std::sync::OnceLock;

/// Falls round the waist, falls of the cloak, and points on each, its hem the last.
pub const SKIRTS: usize = 8;
pub const CAPES: usize = 3;
pub const NODES: usize = 4;
const FALLS: usize = SKIRTS + CAPES;
const STEP: f32 = 1.0 / 60.0;
const ROUNDS: usize = 4;
/// Cloth lies this far off the limb under it: hose, mail and its own thickness.
const OFF: f32 = 0.038;

/// Where cloth hangs when nothing moves it, from the pelvis or the chest.
struct Cut {
    rest: [[Vec3; NODES]; FALLS],
    /// Away from the body, along the ground.
    out: [Vec3; FALLS],
}

fn cut() -> &'static Cut {
    static CUT: OnceLock<Cut> = OnceLock::new();
    CUT.get_or_init(|| {
        let r = rig();
        let falls: Vec<[usize; 3]> = r.skirts.iter().chain(&r.capes).copied().collect();
        let mut c = Cut {
            rest: [[Vec3::ZERO; NODES]; FALLS],
            out: [Vec3::Z; FALLS],
        };
        for (i, fall) in falls.iter().enumerate() {
            let root = r.rest[r.spine[if i < SKIRTS { 0 } else { 3 }]];
            for (k, &joint) in fall.iter().enumerate() {
                c.rest[i][k] = r.rest[joint] - root;
            }
            // The hem is as far again.
            c.rest[i][3] = c.rest[i][2] * 2.0 - c.rest[i][1];
            c.out[i] = if i < SKIRTS {
                (c.rest[i][3] * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::Z)
            } else {
                Vec3::Z
            };
        }
        c
    })
}

/// Edges cut through the skirt, in the same order as the falls in the rig.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Seams {
    Closed,
    Front,
    #[default]
    Riding,
    Sides,
    Four,
}

impl Seams {
    fn neighbour(self, i: usize) -> Option<usize> {
        let open = match self {
            Self::Closed => false,
            Self::Front => i == 7,
            Self::Riding => matches!(i, 3 | 7),
            Self::Sides => matches!(i, 1 | 5),
            Self::Four => matches!(i, 1 | 3 | 5 | 7),
        };
        beside(i).filter(|_| !open)
    }
}

/// How much of the silhouette to solve. Skin follows the body without stored momentum.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Detail {
    #[default]
    Full,
    /// Live share, fading into the skinned silhouette.
    Silhouette(f32),
    Skin,
}

impl Detail {
    fn share(self) -> f32 {
        match self {
            Self::Full => 1.0,
            Self::Silhouette(share) => share.clamp(0.0, 1.0),
            Self::Skin => 0.0,
        }
    }
}

/// The fall beside this one, going round.
fn beside(fall: usize) -> Option<usize> {
    if fall < SKIRTS {
        Some((fall + 1) % SKIRTS)
    } else {
        (fall + 1 < FALLS).then_some(fall + 1)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Cloth {
    at: [[Vec3; NODES]; FALLS],
    was: [[Vec3; NODES]; FALLS],
    seams: Seams,
    detail: Detail,
    displayed: Option<f32>,
    last: Option<Contacts>,
    /// Last integrated anchors, independent of the display rate.
    anchors: [Vec3; FALLS],
    /// Time not yet stepped, and all of it, for the breeze.
    left: f32,
    clock: f32,
    /// How long nothing has stirred.
    still: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Contacts {
    legs: [Limb; 4],
    trunk: Limb,
    barrel: Option<Limb>,
    cushion: Option<Limb>,
    ground: f32,
}

/// Rounded bench cushion in world metres. The endpoints describe the centre
/// line across the seat, below the top by its radius.
#[derive(Clone, Copy, Debug)]
pub struct Cushion {
    pub left: Vec3,
    pub right: Vec3,
    pub radius: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Limb {
    a: Vec3,
    ab: Vec3,
    /// One over its length squared.
    per: f32,
    ra: f32,
    more: f32,
}

impl Limb {
    fn new(a: Vec3, b: Vec3, ra: f32, rb: f32) -> Self {
        let ab = b - a;
        Self {
            a,
            ab,
            per: 1.0 / ab.length_squared().max(1e-6),
            ra: ra + OFF,
            more: rb - ra,
        }
    }

    fn between(self, to: Self, t: f32) -> Self {
        let a = self.a.lerp(to.a, t);
        let b = (self.a + self.ab).lerp(to.a + to.ab, t);
        Self::new(a, b, self.ra - OFF, self.ra + self.more - OFF)
    }

    /// How far a point has to go to be outside, and which way.
    fn push(&self, p: Vec3, out: Vec3) -> Vec3 {
        let from = p - self.a;
        let t = (from.dot(self.ab) * self.per).clamp(0.0, 1.0);
        let r = self.ra + self.more * t;
        let d = from - self.ab * t;
        let far = d.length_squared();
        if far >= r * r {
            return Vec3::ZERO;
        }
        // Out the way the fall hangs, should it be deep inside.
        let way = (d + out * 0.05).normalize_or(out);
        way * (r - far.sqrt())
    }
}

impl Cloth {
    /// Changing the garment or returning from skinning starts at the current pose.
    pub fn configure(&mut self, seams: Seams, detail: Detail) {
        if self.seams != seams || (self.detail == Detail::Skin) != (detail == Detail::Skin) {
            self.last = None;
        }
        self.seams = seams;
        self.detail = detail;
        self.displayed = None;
    }

    /// Blend camera-driven changes over 150 ms. A deliberate reset or outfit
    /// change starts at the requested detail. Riders always need saddle contact.
    pub fn transition(&mut self, seams: Seams, detail: Detail, mounted: bool, dt: f32) {
        let wanted = detail.share();
        let mut next = detail;
        if let Some(old) = self.displayed
            && seams == self.seams
            && !mounted
            && (0.0..=0.25).contains(&dt)
        {
            let change = dt / 0.15;
            if (wanted - old).abs() > change {
                next = Detail::Silhouette(old + (wanted - old).clamp(-change, change));
            }
        }
        self.configure(seams, next);
        self.displayed = Some(next.share());
    }

    pub(crate) fn live_share(&self) -> f32 {
        self.detail.share()
    }

    /// The points of a fall, from where it is sewn on to its hem.
    pub fn fall(&self, i: usize) -> &[Vec3; NODES] {
        &self.at[i]
    }

    /// Moves the cloth along with the body, which has already been posed.
    pub fn update(&mut self, body: &Body, seat: Option<Seat>, ground: f32, dt: f32) {
        self.update_seated(body, seat, None, ground, dt);
    }

    /// A bench or stool can support the panels independently of a mount.
    pub fn update_seated(
        &mut self,
        body: &Body,
        seat: Option<Seat>,
        cushion: Option<Cushion>,
        ground: f32,
        dt: f32,
    ) {
        let cushion = cushion
            .filter(|c| {
                c.radius.is_finite() && c.radius > 0.0 && c.left.is_finite() && c.right.is_finite()
            })
            .map(|c| Limb::new(c.left, c.right, c.radius, c.radius));
        let c = cut();
        let (j, f) = (&body.joints, &body.frames);
        // Cloth hangs plumb from hips and shoulders, whichever way they lean.
        let level = |q: Quat| {
            let up = (q * Vec3::Y).y;
            let ahead = q * Vec3::NEG_Z;
            let flat = Quat::from_rotation_y((-ahead.x).atan2(-ahead.z));
            flat.slerp(q, 1.0 - ((up - 0.2) / 0.4).clamp(0.0, 1.0))
        };
        let (hips, back) = (level(f.hips), level(f.trunk));
        let mut sewn = [Vec3::ZERO; FALLS];
        let mut hang = [[Vec3::ZERO; NODES]; FALLS];
        for i in 0..FALLS {
            let (root, turn, plumb) = if i < SKIRTS {
                (j.pelvis, f.hips, hips)
            } else {
                (j.chest, f.trunk, back)
            };
            sewn[i] = root + turn * c.rest[i][0];
            for (k, h) in hang[i].iter_mut().enumerate() {
                *h = sewn[i] + plumb * (c.rest[i][k] - c.rest[i][0]);
            }
        }
        if self.detail == Detail::Skin {
            self.at = hang;
            self.last = None;
            return;
        }
        // Legs, trunk, and the horse's barrel under the saddle.
        // A split panel can pass inside the proxy at the knee between chains.
        let padding = if self.seams == Seams::Closed {
            -0.016
        } else {
            0.006
        };
        let leg = |k: usize| {
            let (h, n, a) = (j.hip[k], j.knee[k], j.foot[k]);
            [
                Limb::new(h.lerp(n, 0.22), n, 0.108, 0.074 + padding),
                Limb::new(n, a, 0.066 + padding, 0.046),
            ]
        };
        let ([a, b], [c0, d]) = (leg(0), leg(1));
        let top = j.chest + (j.neck - j.chest) * 0.6;
        let trunk = Limb::new(j.pelvis, top, 0.135, 0.125);
        let barrel = seat.map(|seat| {
            let along = Quat::from_rotation_y(seat.heading) * Vec3::NEG_Z;
            let middle = j.pelvis - Vec3::Y * 0.36;
            Limb::new(middle - along * 0.7, middle + along * 0.6, 0.3, 0.29)
        });
        let contacts = Contacts {
            legs: [a, b, c0, d],
            barrel,
            cushion,
            trunk,
            ground,
        };
        let gone = (0..FALLS)
            .map(|i| sewn[i].distance_squared(self.anchors[i]))
            .fold(0.0, f32::max);
        let reset = self.last.is_none_or(|old| {
            old.barrel.is_some() != barrel.is_some() || old.cushion.is_some() != cushion.is_some()
        }) || gone > 0.7 * 0.7
            || !gone.is_finite()
            || !(0.0..=0.25).contains(&dt);
        if reset {
            self.at = hang;
            self.was = hang;
            self.anchors = sewn;
            self.clock = 0.0;
            self.left = 0.0;
            self.last = Some(contacts);
            self.still = 0.0;
        }
        if gone > 1e-8 || self.last != Some(contacts) {
            self.still = 0.0;
        } else if self.still > 0.6 {
            return;
        }

        let dt = if reset && !(0.0..=0.25).contains(&dt) {
            STEP
        } else {
            dt
        };
        self.left = (self.left + dt).min(STEP * 4.0);
        let steps = (self.left / STEP) as usize;
        self.left -= steps as f32 * STEP;
        let from = self.anchors;
        let old = self.last.unwrap_or(contacts);
        let mut previous = old;
        for n in 1..=steps {
            let share = n as f32 / steps as f32;
            let mut swept = contacts;
            if n < steps {
                for (limb, before) in swept.legs.iter_mut().zip(old.legs) {
                    *limb = before.between(*limb, share);
                }
                swept.trunk = old.trunk.between(trunk, share);
                swept.barrel = old.barrel.zip(barrel).map(|(a, b)| a.between(b, share));
                swept.cushion = old.cushion.zip(cushion).map(|(a, b)| a.between(b, share));
                swept.ground = old.ground + (ground - old.ground) * share;
            }
            let target = std::array::from_fn(|i| from[i].lerp(sewn[i], share));
            // An endpoint test can miss a fast kick or a sliding cushion entirely.
            // Project through the intervening poses before the final constraint pass.
            for (a, b) in previous
                .legs
                .into_iter()
                .zip(swept.legs)
                .chain(previous.cushion.zip(swept.cushion))
                .chain(previous.barrel.zip(swept.barrel))
                .chain([(previous.trunk, swept.trunk)])
            {
                let travel = a.a.distance(b.a).max((a.a + a.ab).distance(b.a + b.ab));
                let count = (travel / (a.ra + a.more.min(0.0))).ceil().min(12.0) as usize;
                if count > 1 {
                    self.sweep(a, b, count);
                }
            }
            previous = swept;
            self.step(c, target, &hang, swept);
        }
        if steps > 0 {
            self.last = Some(contacts);
        }
        for (fall, anchor) in self.at.iter_mut().zip(sewn) {
            fall[0] = anchor;
        }
    }

    fn sweep(&mut self, from: Limb, to: Limb, count: usize) {
        for t in 1..count {
            let limb = from.between(to, t as f32 / count as f32);
            let dir = (to.a - from.a).normalize_or(Vec3::Y);
            for i in 0..FALLS {
                for k in 1..NODES {
                    let by = limb.push(self.at[i][k], dir);
                    self.nudge(i, k, by);
                }
            }
        }
    }

    /// Out of the way of something, which gives the cloth no swing of its own.
    fn nudge(&mut self, i: usize, k: usize, by: Vec3) {
        self.at[i][k] += by;
        self.was[i][k] += by * 0.85;
    }

    fn step(
        &mut self,
        c: &Cut,
        target: [Vec3; FALLS],
        hang: &[[Vec3; NODES]; FALLS],
        contacts: Contacts,
    ) {
        let ground = contacts.ground;
        // Fitted with the stop trajectory in examples/fabric. Leave cloak motion alone.
        let (stiffness, drag) = match self.seams {
            Seams::Closed => (55.0, 6.0),
            _ => (55.0, 12.0),
        };
        self.clock += STEP;
        let mut stirred = 0.0f32;
        let before = self.at;
        for i in 0..FALLS {
            self.at[i][0] = target[i];
            // Heavy cloth goes along with him and loses its own swing soon; the wind of his
            // going presses it back.
            let along = (self.at[i][0] - self.anchors[i]).clamp_length_max(0.2);
            let (spring, damping) = if i < SKIRTS {
                (stiffness, drag)
            } else {
                (13.0, 6.0)
            };
            let wind = (along / STEP).with_y(0.0).clamp_length_max(5.5) * -1.25;
            for k in 1..NODES {
                let p = self.at[i][k];
                let own = p - self.was[i][k] - along;
                let v = along + own.clamp_length_max(0.05) * (-damping * STEP).exp();
                // A breeze stirs the hem.
                let wave = (self.clock * 2.1 + i as f32 * 1.7 - k as f32 * 0.9).sin();
                let breeze = c.out[i] * wave * 0.25 * k as f32;
                let pull = (hang[i][k] - p) * spring;
                let a = Vec3::NEG_Y * 9.81 + breeze + pull + wind;
                self.was[i][k] = p;
                self.at[i][k] = p + v + a * STEP * STEP;
            }
        }
        self.anchors = target;
        let rounds = if matches!(self.detail, Detail::Silhouette(_)) {
            2
        } else {
            ROUNDS
        };
        for _ in 0..rounds {
            for i in 0..FALLS {
                for k in 1..NODES {
                    let long = c.rest[i][k].distance(c.rest[i][k - 1]);
                    let d = self.at[i][k] - self.at[i][k - 1];
                    let now = d.length().max(1e-5);
                    let by = d * ((now - long) / now);
                    if k == 1 {
                        self.at[i][k] -= by;
                    } else {
                        self.at[i][k - 1] += by * 0.35;
                        self.at[i][k] -= by * 0.65;
                    }
                }
                // Heavy cloth bends in curves, it does not fold up like paper.
                for k in 2..NODES {
                    let straight = self.at[i][k - 1] * 2.0 - self.at[i][k - 2];
                    let by = (straight - self.at[i][k]) * if i < SKIRTS { 0.03 } else { 0.06 };
                    self.at[i][k] += by;
                }
                // The slits start below a continuous yoke, about 30% down the garment.
                // Keep the panels together at the seam end only.
                if let Some(o) = beside(i).filter(|_| self.seams.neighbour(i).is_none()) {
                    let end = |fall: &[Vec3; NODES]| fall[0].lerp(fall[1], 0.75);
                    let width = end(&c.rest[i]).distance(end(&c.rest[o]));
                    let d = end(&self.at[o]) - end(&self.at[i]);
                    let stretch = d.length() - width * 1.05;
                    if stretch > 0.0 {
                        let by = d.normalize() * stretch * 0.5;
                        self.at[i][1] += by;
                        self.at[o][1] -= by;
                    }
                }
                if let Some(o) = self.seams.neighbour(i) {
                    for k in 1..NODES {
                        let (least, most, firm) = (0.6, 1.45, 0.5);
                        let wide = c.rest[i][k].distance(c.rest[o][k]);
                        let d = self.at[o][k] - self.at[i][k];
                        let now = d.length().max(1e-5);
                        let want = now.clamp(wide * least, wide * most);
                        let by = d * ((now - want) / now * firm);
                        self.at[i][k] += by;
                        self.at[o][k] -= by;
                    }
                }
            }
            // Out of the limbs: the points, and the cloth between them.
            for i in 0..FALLS {
                let out = hang[i][3] - hang[i][0];
                let out = out.with_y(0.0).normalize_or(Vec3::Z);
                let trunk = (i >= SKIRTS).then_some(&contacts.trunk);
                for limb in contacts
                    .legs
                    .iter()
                    .chain(&contacts.barrel)
                    .chain(&contacts.cushion)
                    .chain(trunk)
                {
                    for k in 1..NODES {
                        self.nudge(i, k, limb.push(self.at[i][k], out));
                        let mid = (self.at[i][k] + self.at[i][k - 1]) * 0.5;
                        let by = limb.push(mid, out);
                        self.nudge(i, k, by);
                        if k > 1 {
                            self.nudge(i, k - 1, by);
                        }
                        let Some(o) = self.seams.neighbour(i) else {
                            continue;
                        };
                        let mid = (self.at[i][k] + self.at[o][k]) * 0.5;
                        let by = limb.push(mid, out);
                        self.nudge(i, k, by);
                        self.nudge(o, k, by);
                    }
                }
                for k in 1..NODES {
                    // It never stands up by itself.
                    let above = self.at[i][k - 1].y - 0.03;
                    if self.at[i][k].y > above {
                        self.nudge(i, k, Vec3::Y * (above - self.at[i][k].y));
                    }
                    let y = &mut self.at[i][k].y;
                    if *y < ground + 0.02 {
                        *y = ground + 0.02;
                        // Lying on the ground it does not slide.
                        let p = self.at[i][k];
                        self.was[i][k] = self.was[i][k].lerp(p, 0.4);
                    }
                }
            }
        }
        for (now, was) in self.at.iter().zip(&before) {
            for (a, b) in now.iter().zip(was) {
                stirred = stirred.max(a.distance_squared(*b));
            }
        }
        self.still = if stirred < 4e-7 {
            self.still + STEP
        } else {
            0.0
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::Intent;

    /// Runs a man and his coat for a while.
    fn wears(vel: Vec3, seat: Option<Seat>, seconds: f32) -> (Body, Cloth) {
        let (mut body, mut cloth) = (Body::default(), Cloth::default());
        let mut pos = Vec3::ZERO;
        for _ in 0..(seconds * 60.0) as usize {
            let dt = 1.0 / 60.0;
            pos += vel * dt;
            let i = Intent {
                pos,
                vel,
                seat,
                ..Intent::default()
            };
            body.update(&i, dt);
            cloth.update(&body, seat, 0.0, dt);
        }
        (body, cloth)
    }

    /// The deepest a fall's points lie in a leg, metres.
    fn deep(body: &Body, cloth: &Cloth) -> f32 {
        let j = &body.joints;
        let mut most = 0.0f32;
        for i in 0..SKIRTS {
            for p in &cloth.fall(i)[1..] {
                for k in 0..2 {
                    for (a, b, r) in [(j.hip[k], j.knee[k], 0.075), (j.knee[k], j.foot[k], 0.055)] {
                        let ab = b - a;
                        let t = ((*p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
                        most = most.max(r - p.distance(a + ab * t));
                    }
                }
            }
        }
        most
    }

    #[test]
    fn a_coat_hangs_round_the_legs_and_never_through_them() {
        for speed in [0.0, 1.3, 3.1, 5.2] {
            for frames in 60..90 {
                let (body, cloth) = wears(Vec3::new(0.0, 0.0, -speed), None, frames as f32 / 60.0);
                let d = deep(&body, &cloth);
                assert!(d < 0.012, "at {speed} m/s a leg is {d:.3} m through");
                if speed == 0.0 {
                    break;
                }
            }
        }
        let (_, still) = wears(Vec3::ZERO, None, 2.0);
        let hem = still.fall(1)[3];
        assert!((0.3..0.55).contains(&hem.y), "the hem hangs at {hem}");
    }

    /// A heavy coat swings about the knees; it does not fly up or flap about a man at rest.
    #[test]
    fn a_coat_keeps_down_and_comes_to_rest() {
        for (speed, high) in [(0.0, 0.5), (1.3, 0.6), (3.1, 0.75), (5.2, 0.95)] {
            for frames in 90..130 {
                let (_, cloth) = wears(Vec3::new(0.0, 0.0, -speed), None, frames as f32 / 60.0);
                for i in 0..SKIRTS {
                    let hem = cloth.fall(i)[3].y;
                    assert!(hem < high, "at {speed} m/s fall {i} hangs at {hem:.2}");
                }
                if speed == 0.0 {
                    break;
                }
            }
        }
        let (body, mut cloth) = wears(Vec3::ZERO, None, 3.0);
        let before = cloth.clone();
        cloth.update(&body, None, 0.0, 1.0 / 60.0);
        for i in 0..SKIRTS {
            let went = cloth.fall(i)[3].distance(before.fall(i)[3]) * 60.0;
            assert!(went < 0.12, "at rest fall {i} goes {went:.2} m/s");
        }
    }

    #[test]
    fn a_runner_s_coat_streams_behind_him_and_closes_when_he_stands() {
        let gone = |speed: f32| {
            let mut all = 0.0;
            for frames in 100..150 {
                let vel = Vec3::new(0.0, 0.0, -speed);
                let (body, cloth) = wears(vel, None, frames as f32 / 60.0);
                all += cloth.fall(3)[3].z + cloth.fall(4)[3].z - 2.0 * body.joints.pelvis.z;
            }
            all / 100.0
        };
        let (still, running) = (gone(0.0), gone(5.2));
        assert!(
            running > still + 0.05,
            "standing it hangs {still:.2} m behind him, running {running:.2}"
        );
        let (_, cloth) = wears(Vec3::ZERO, None, 3.0);
        let gape = cloth.fall(0)[3].distance(cloth.fall(SKIRTS - 1)[3]);
        assert!(gape < 0.4, "standing the coat gapes {gape:.2} m");
    }

    #[test]
    fn only_sewn_panels_share_a_lower_edge() {
        for (seams, gaps) in [
            (Seams::Closed, vec![]),
            (Seams::Front, vec![7]),
            (Seams::Riding, vec![3, 7]),
            (Seams::Sides, vec![1, 5]),
            (Seams::Four, vec![1, 3, 5, 7]),
        ] {
            for i in 0..SKIRTS {
                assert_eq!(seams.neighbour(i).is_none(), gaps.contains(&i));
            }
            assert_eq!(seams.neighbour(SKIRTS), Some(SKIRTS + 1));
            assert_eq!(seams.neighbour(FALLS - 1), None);
        }
    }

    #[test]
    fn a_sleeping_coat_wakes_for_the_ground_or_a_knee_without_a_waist_change() {
        let (mut body, mut cloth) = wears(Vec3::ZERO, None, 2.0);
        cloth.still = 1.0;
        body.joints.knee[0] += Vec3::NEG_Z * 0.12;
        cloth.update(&body, None, 0.0, STEP);
        assert!(cloth.still <= STEP);
        cloth.still = 1.0;
        cloth.update(&body, None, 0.46, STEP);
        assert!(cloth.at.iter().all(|points| points[3].y >= 0.48));
    }

    #[test]
    fn changes_of_mount_clothes_and_visibility_keep_no_old_velocity() {
        let (mut body, mut cloth) = wears(Vec3::NEG_Z * 3.0, None, 1.0);
        let riding = Some(crate::rig::seat(1.6, 0.1, 4.0, 0.3));
        for (seat, detail, seams, dt) in [
            (riding, Detail::Full, Seams::Riding, STEP),
            (None, Detail::Full, Seams::Riding, STEP),
            (None, Detail::Full, Seams::Front, STEP),
            (None, Detail::Skin, Seams::Front, STEP),
            (None, Detail::Silhouette(1.0), Seams::Front, STEP),
            (None, Detail::Full, Seams::Front, 0.8),
            (None, Detail::Full, Seams::Front, STEP),
        ] {
            let pos = if dt == 0.8 {
                Vec3::X * 100.0
            } else {
                Vec3::ZERO
            };
            body.update(
                &Intent {
                    pos,
                    seat,
                    ..Intent::default()
                },
                STEP,
            );
            cloth.configure(seams, detail);
            cloth.update(&body, seat, 0.0, dt);
            let mut fresh = Cloth::default();
            fresh.configure(seams, detail);
            fresh.update(&body, seat, 0.0, STEP);
            assert_eq!(cloth.at, fresh.at);
            assert!(cloth.at.iter().flatten().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn sliding_cushion_and_kick_do_not_skip_the_hem() {
        let start = Vec3::NEG_X * 0.25;
        let end = -start;
        let mut cloth = Cloth::default();
        let collider = |at| Limb::new(at, at + Vec3::Y * 0.1, 0.07, 0.07);
        assert_eq!(collider(end).push(Vec3::ZERO, Vec3::X), Vec3::ZERO);
        cloth.sweep(collider(start), collider(end), 5);
        assert!(cloth.at[0][3].x > 0.2);
        assert_eq!(cloth.at[0][0], Vec3::ZERO);

        let (body, mut cloth) = wears(Vec3::ZERO, None, 1.0);
        let centre = cloth.fall(3)[3] - Vec3::Y * 0.04;
        let cushion = Cushion {
            left: centre - Vec3::X * 0.22,
            right: centre + Vec3::X * 0.22,
            radius: 0.105,
        };
        for _ in 0..60 {
            cloth.update_seated(&body, None, Some(cushion), 0.0, STEP);
        }
        let p = cloth.fall(3)[3] - centre;
        assert!(p.with_x(0.0).length() >= cushion.radius);
        cloth.update(&body, None, 0.0, STEP);
        let mut clean = Cloth::default();
        clean.update(&body, None, 0.0, STEP);
        assert_eq!(cloth.at, clean.at);
    }

    #[test]
    fn camera_cuts_fade_only_the_cloth_and_never_delay_a_mount() {
        for rate in [30, 60, 120] {
            let mut cloth = Cloth::default();
            let dt = 1.0 / rate as f32;
            cloth.transition(Seams::Riding, Detail::Full, false, dt);
            for (target, end) in [(Detail::Skin, 0.0), (Detail::Full, 1.0)] {
                for _ in 0..rate / 5 {
                    let before = cloth.live_share();
                    cloth.transition(Seams::Riding, target, false, dt);
                    assert!((cloth.live_share() - before).abs() <= dt / 0.15 + 1e-6);
                }
                assert_eq!(cloth.live_share(), end);
                assert_eq!(cloth.detail, target);
            }
            cloth.transition(Seams::Front, Detail::Skin, false, dt);
            assert_eq!(cloth.live_share(), 0.0);
            cloth.transition(Seams::Front, Detail::Silhouette(1.0), true, dt);
            assert_eq!(cloth.live_share(), 1.0);
            cloth.configure(Seams::Front, Detail::Skin);
            cloth.transition(Seams::Front, Detail::Full, false, dt);
            assert_eq!(cloth.live_share(), 1.0);
        }
    }

    #[test]
    fn intermediate_displays_do_not_consume_half_the_anchor_motion() {
        let (mut body, mut normal) = wears(Vec3::ZERO, None, 1.0);
        let mut fast = normal.clone();
        for _ in 0..60 {
            for _ in 0..2 {
                body.joints.pelvis.x += 0.005;
                body.joints.chest.x += 0.005;
                fast.update(&body, None, 0.0, STEP * 0.5);
            }
            normal.update(&body, None, 0.0, STEP);
            assert_eq!(normal.at, fast.at);
        }
    }
}
