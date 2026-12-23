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

/// A coat may be slit before and behind; cloth on either side goes its own way.
fn slit(fall: usize) -> bool {
    fall == 3 || fall == SKIRTS - 1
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
    hung: bool,
    /// Time not yet stepped, and all of it, for the breeze.
    left: f32,
    clock: f32,
    /// How long nothing has stirred.
    still: f32,
}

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
    /// The points of a fall, from where it is sewn on to its hem.
    pub fn fall(&self, i: usize) -> &[Vec3; NODES] {
        &self.at[i]
    }

    /// Moves the cloth along with the body, which has already been posed.
    pub fn update(&mut self, body: &Body, seat: Option<Seat>, ground: f32, dt: f32) {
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
        let gone = (0..FALLS)
            .map(|i| sewn[i].distance_squared(self.at[i][0]))
            .fold(0.0, f32::max);
        if !self.hung || gone > 0.7 * 0.7 || !gone.is_finite() {
            self.hung = true;
            self.at = hang;
            self.was = hang;
            self.still = 0.0;
        }
        if gone > 1e-8 {
            self.still = 0.0;
        } else if self.still > 0.6 {
            return;
        }

        // Legs, trunk, and the horse's barrel under the saddle.
        let leg = |k: usize| {
            let (h, n, a) = (j.hip[k], j.knee[k], j.foot[k]);
            [
                Limb::new(h.lerp(n, 0.22), n, 0.108, 0.074),
                Limb::new(n, a, 0.066, 0.046),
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
        // The trunk last: a coat goes round what is in it, only the cloak lies on the back.
        let limbs = match barrel {
            Some(barrel) => vec![a, b, c0, d, barrel, trunk],
            None => vec![a, b, c0, d, trunk],
        };

        self.left = (self.left + dt).min(STEP * 4.0);
        let steps = (self.left / STEP) as usize;
        self.left -= steps as f32 * STEP;
        let from: [Vec3; FALLS] = std::array::from_fn(|i| self.at[i][0]);
        for n in 1..=steps {
            let share = n as f32 / steps as f32;
            self.step(c, &sewn, &from, share, &hang, &limbs, ground);
        }
        if steps == 0 {
            for (fall, sewn) in self.at.iter_mut().zip(&sewn) {
                let by = *sewn - fall[0];
                fall[0] += by;
            }
        }
    }

    /// Out of the way of something, which gives the cloth no swing of its own.
    fn nudge(&mut self, i: usize, k: usize, by: Vec3) {
        self.at[i][k] += by;
        self.was[i][k] += by * 0.85;
    }

    #[allow(clippy::too_many_arguments)]
    fn step(
        &mut self,
        c: &Cut,
        sewn: &[Vec3; FALLS],
        from: &[Vec3; FALLS],
        share: f32,
        hang: &[[Vec3; NODES]; FALLS],
        limbs: &[Limb],
        ground: f32,
    ) {
        self.clock += STEP;
        let mut stirred = 0.0f32;
        let before = self.at;
        for i in 0..FALLS {
            self.at[i][0] = from[i].lerp(sewn[i], share);
            // Heavy cloth goes along with him and loses its own swing soon; the wind of his
            // going presses it back.
            let along = (self.at[i][0] - before[i][0]).clamp_length_max(0.2);
            let wind = (along / STEP).with_y(0.0).clamp_length_max(5.5) * -1.25;
            for k in 1..NODES {
                let p = self.at[i][k];
                let own = p - self.was[i][k] - along;
                let v = along + own.clamp_length_max(0.05) * (-6.0 * STEP).exp();
                // A breeze stirs the hem.
                let wave = (self.clock * 2.1 + i as f32 * 1.7 - k as f32 * 0.9).sin();
                let breeze = c.out[i] * wave * 0.25 * k as f32;
                let pull = (hang[i][k] - p) * 13.0;
                let a = Vec3::NEG_Y * 9.81 + breeze + pull + wind;
                self.was[i][k] = p;
                self.at[i][k] = p + v + a * STEP * STEP;
            }
        }
        for _ in 0..ROUNDS {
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
                    let by = (straight - self.at[i][k]) * 0.06;
                    self.at[i][k] += by;
                }
                if let Some(o) = beside(i) {
                    for k in 1..NODES {
                        // A slit opens more the further down, and gives way to the wind.
                        let (least, most, firm) = if slit(i) {
                            (0.15, 1.0 + 0.5 * k as f32, 0.1)
                        } else {
                            (0.6, 1.45, 0.5)
                        };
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
                let under = if i < SKIRTS {
                    &limbs[..limbs.len() - 1]
                } else {
                    limbs
                };
                for limb in under {
                    for k in 1..NODES {
                        self.nudge(i, k, limb.push(self.at[i][k], out));
                        let mid = (self.at[i][k] + self.at[i][k - 1]) * 0.5;
                        let by = limb.push(mid, out);
                        self.nudge(i, k, by);
                        if k > 1 {
                            self.nudge(i, k - 1, by);
                        }
                        let Some(o) = beside(i).filter(|_| !slit(i)) else {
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
}
