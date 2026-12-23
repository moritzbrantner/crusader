//! Fighting from the saddle. The horse has a pace and a heading of its own: forward and back set
//! its pace, left and right turn it, and the rider looks where he likes. Its weight does the
//! rest: a couched lance strikes with the speed of the charge, men in the way are ridden down,
//! and a spear held against it brings all that speed to a point.

use crate::arms::{Grip, KITS, Kit};
use crate::puppet::SADDLE;
use crate::{Act, Event, Fighter, Ring, STAMINA, Tuning, Zone, nearest, rotate_toward, wrap};
use glam::{Quat, Vec2, Vec3};

/// How far the saddle lifts a rider over a man afoot.
pub const RISE: f32 = SADDLE - 0.944;
pub const CANTER: f32 = 5.5;
pub const GALLOP: f32 = 9.0;
pub const HEALTH: f32 = 180.0;
/// Slower than this a lance is only a long spear.
pub const COUCH: f32 = 3.8;
/// Slower than this men step out of the way.
const RUNS_DOWN: f32 = 3.0;
/// How far a rider turns in the saddle, radians.
const TWIST: f32 = 1.9;

#[derive(Clone, Copy, Debug)]
pub struct Horse {
    pub pos: Vec3,
    /// Radians, like a fighter's yaw.
    pub heading: f32,
    /// Metres a second along the heading.
    pub speed: f32,
    /// Metres gone, for the gait.
    pub gait: f32,
    pub health: f32,
    /// Seconds since it last ran into someone.
    pub since: f32,
    /// Someone sits on it.
    pub ridden: bool,
    /// Seconds since it fell.
    pub down: Option<f32>,
    /// The side it falls on: 1 right, -1 left.
    pub side: f32,
}

impl Horse {
    pub fn new(pos: Vec3, heading: f32) -> Self {
        Self {
            pos,
            heading,
            speed: 0.0,
            gait: 0.0,
            health: HEALTH,
            since: 9.0,
            ridden: true,
            down: None,
            side: 1.0,
        }
    }
    pub fn forward(&self) -> Vec3 {
        Quat::from_rotation_y(self.heading) * Vec3::NEG_Z
    }
    /// (from, to, radius) of barrel, neck and legs.
    pub fn volumes(&self) -> [(Vec3, Vec3, f32); 4] {
        let (p, f, y) = (self.pos, self.forward(), Vec3::Y);
        [
            (p + y * 1.13 - f * 0.75, p + y * 1.18 + f * 0.6, 0.36),
            (p + y * 1.4 + f * 0.8, p + y * 1.9 + f * 1.2, 0.19),
            (p + y * 0.1 + f * 0.6, p + y * 0.8 + f * 0.6, 0.15),
            (p + y * 0.1 - f * 0.7, p + y * 0.8 - f * 0.75, 0.15),
        ]
    }
    /// The place on its back line nearest to `at`, on the ground.
    pub fn flank(&self, at: Vec3) -> Vec3 {
        let f = self.forward();
        self.pos + f * (at - self.pos).dot(f).clamp(-0.85, 1.0)
    }
}

impl Fighter {
    /// The same man on a horse.
    pub fn mounted(mut self) -> Self {
        self.horse = Some(Horse::new(self.pos, self.yaw));
        if self.kit.shoots.is_some() {
            // A knife does not reach the ground from up there: he wears a sabre.
            self.kit = Kit {
                name: self.kit.name,
                shoots: self.kit.shoots,
                ..KITS[6]
            };
        }
        (self.hand, self.blade) = self.rest_pose();
        self.place();
        self.arms_before = self.arms;
        self
    }

    pub fn rides(&self) -> bool {
        self.horse.is_some_and(|h| h.ridden)
    }

    /// The horse under him, or nothing if it is gone.
    pub fn steed(&self) -> Option<&Horse> {
        self.horse.as_ref().filter(|h| h.ridden)
    }

    /// Where the feet of a man this high would be.
    pub fn base(&self) -> Vec3 {
        self.pos + Vec3::Y * if self.rides() { RISE } else { 0.0 }
    }

    /// The nearest part of him or his horse to `at`, on the ground.
    pub fn nearest_to(&self, at: Vec3) -> Vec3 {
        self.steed().map_or(self.pos, |h| h.flank(at))
    }

    /// Whether a lance can be laid under the arm now.
    pub fn couches(&self) -> bool {
        self.kit.lance && self.steed().is_some_and(|h| h.speed > COUCH)
    }

    /// A levelled pole arm held still against a charge.
    pub fn braced(&self) -> bool {
        self.kit.grip == Grip::Pole
            && !self.rides()
            && matches!(self.act, Act::Guard { .. } | Act::Wind { thrust: true, .. })
            && self.vel.with_y(0.0).length() < 1.3
    }

    /// How far a rider can turn from the way his horse goes.
    pub(crate) fn turn_in_saddle(&self, yaw: f32) -> f32 {
        let Some(h) = self.steed() else { return yaw };
        let most = if matches!(self.act, Act::Couch { .. }) {
            0.4
        } else {
            TWIST
        };
        h.heading + wrap(yaw - h.heading).clamp(-most, most)
    }

    /// The lance under the arm, its point where the eye rests a few metres on.
    pub(crate) fn couch_pose(&self) -> (Vec3, Vec3) {
        let hand = Vec3::new(0.27, 1.06, 0.02);
        let at = Vec3::new(0.0, 1.42, 0.0) + self.tilt() * Vec3::NEG_Z * 5.5;
        (hand, (at - hand).normalize())
    }

    /// One tick in the saddle.
    pub(crate) fn ride(&mut self, tune: &Tuning, half: f32, dt: f32) {
        let c = self.controls;
        let Some(h) = &mut self.horse else { return };
        let throttle = c.movement.y;
        let top = if c.sprint { GALLOP } else { CANTER } * tune.horse_speed;
        let want = if throttle > 0.1 {
            top * throttle.min(1.0)
        } else if throttle < -0.1 {
            -1.2
        } else {
            0.0
        };
        let rate = if want > h.speed { 3.2 } else { 5.5 };
        h.speed += (want - h.speed).clamp(-rate * dt, rate * dt);
        h.since += dt;
        let turn = (2.3 - 0.13 * h.speed.abs()).max(0.9);
        h.heading -= c.movement.x.clamp(-1.0, 1.0) * turn * dt;
        self.vel = h.forward() * h.speed;
        self.pos += self.vel * dt;
        let edge = half - 0.8;
        let kept = self
            .pos
            .clamp(Vec3::new(-edge, 0.0, -edge), Vec3::new(edge, 0.0, edge));
        if kept != self.pos {
            // Along the rail, and slower.
            h.speed *= 1.0 - 2.5 * dt;
            self.pos = kept;
        }
        h.gait += h.speed.abs() * dt;
        h.pos = self.pos;
    }

    /// A horse nobody sits on: it falls where it was struck down, or runs on and comes to rest.
    pub(crate) fn stray(&mut self, half: f32, dt: f32) {
        let Some(h) = self.horse.as_mut().filter(|h| !h.ridden) else {
            return;
        };
        if let Some(t) = &mut h.down {
            *t += dt;
            h.speed = (h.speed - 11.0 * dt).max(0.0);
        } else {
            h.speed = (h.speed - 1.1 * dt).max(0.0);
            let next = h.pos + h.forward() * 5.0;
            if next.x.abs().max(next.z.abs()) > half {
                let home = (h.pos.x).atan2(h.pos.z);
                h.heading += wrap(home - h.heading).clamp(-2.0 * dt, 2.0 * dt);
            }
        }
        h.pos += h.forward() * h.speed * dt;
        h.pos.x = h.pos.x.clamp(-half, half);
        h.pos.z = h.pos.z.clamp(-half, half);
        h.gait += h.speed * dt;
    }

    /// The lance is thrown down and the sword drawn, for close work.
    pub(crate) fn drop_lance(&mut self) {
        self.kit = KITS[1];
        (self.hand, self.blade) = self.rest_pose();
    }

    /// Out of the saddle, on his feet if he lives.
    pub(crate) fn unhorse(&mut self) {
        let Some(h) = self.horse.as_mut().filter(|h| h.ridden) else {
            return;
        };
        h.ridden = false;
        // Over the shoulder of a horse that falls at speed, off its side when it only sinks down.
        let (f, up) = (h.forward(), Vec3::Y);
        let aside = f.cross(up) * h.side;
        let speed = f * (h.speed * 0.85 + 0.5) + aside * 2.3 + up * 1.5;
        let spin = up.cross(aside) * 2.6 + up.cross(f) * (0.4 * h.speed).min(3.2);
        self.body.throw(speed, spin);
        self.vel = Vec3::ZERO;
        self.body.lift();
        if self.kit.lance {
            // Nobody fights on foot with that: the sword comes out.
            self.kit = KITS[1];
        }
        if self.alive() {
            self.act = Act::Thrown { t: 0.0 };
        }
        (self.hand, self.blade) = self.rest_pose();
    }

    /// Lance under the arm for as long as it is held and the horse keeps its pace.
    pub(crate) fn hold_lance(&mut self, t: f32, dt: f32) {
        let (hand, blade) = self.couch_pose();
        self.hand += (hand - self.hand) * (1.0 - (-10.0 * dt).exp());
        let gap = self.blade.angle_between(blade);
        let turn = 7.0 * dt * (gap * 3.0).clamp(0.12, 1.0);
        self.blade = rotate_toward(self.blade, blade, turn);
        let c = self.controls;
        self.act = if (c.strike || c.thrust) && self.couches() && !c.guard {
            Act::Couch { t: t + dt }
        } else {
            Act::Ready
        };
    }
}

impl Ring {
    /// How soon a rider will run `i` down if both go on as they do: (seconds, who).
    pub fn charged(&self, i: usize) -> Option<(f32, usize)> {
        let me = &self.fighters[i];
        self.fighters
            .iter()
            .enumerate()
            .filter(|(_, f)| f.team != me.team && f.alive())
            .filter_map(|(k, f)| {
                let h = f.steed().filter(|h| h.speed > RUNS_DOWN)?;
                let to = me.pos - f.pos;
                let along = to.dot(h.forward());
                let off = (to - h.forward() * along).length();
                let t = (along - 1.2) / h.speed;
                (along > 0.0 && off < 1.0 + 0.1 * along && t < 1.8).then_some((t.max(0.0), k))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// The couched lance of `i` this tick: the first thing its point meets.
    pub(crate) fn tilt_at(&mut self, i: usize, dt: f32) {
        let me = &self.fighters[i];
        let (Act::Couch { t }, Some(h)) = (me.act, me.steed()) else {
            return;
        };
        if t < 0.25 || h.speed < COUCH {
            return;
        }
        let ([_, p0, _], [h1, p1, _]) = (me.arms_before, me.arms);
        let neck = h1.lerp(p1, 0.72);
        let mut best: Option<(f32, usize, Zone, Vec3)> = None;
        for (j, v) in self.fighters.iter().enumerate() {
            if v.team == me.team || !v.alive() || v.pos.distance(me.pos) > me.kit.blade + 3.0 {
                continue;
            }
            for (zone, a, b, r) in v.targets() {
                for (s, e) in [(p0, p1), (neck, p1)] {
                    let (d, u, _) = nearest(s, e, a, b);
                    let far = v.pos.distance(me.pos);
                    // The man before his horse.
                    let far = far + if zone == Zone::Horse { 0.8 } else { 0.0 };
                    if d < r + 0.03 && best.is_none_or(|b| far < b.0) {
                        best = Some((far, j, zone, s.lerp(e, u)));
                    }
                }
            }
        }
        let Some((_, j, zone, at)) = best else { return };
        let way = (p1 - h1).normalize_or(h.forward());
        let v = &self.fighters[j];
        let speed = ((p1 - p0) / dt - v.vel).dot(way).clamp(0.0, 20.0);
        if speed < 2.5 {
            return;
        }
        let facing = (v.turn() * Vec3::NEG_Z).dot(way) < -0.3;
        let factor = match zone {
            Zone::Head => 1.35,
            Zone::Trunk | Zone::Horse => 1.0,
            Zone::Arm | Zone::Leg => 0.75,
        };
        let mut damage = speed * 12.0 * factor * self.tuning.damage * self.tuning.lance;
        // A shield only carried still takes the worst of it, if the lance goes through it.
        let carried = zone != Zone::Horse && v.covered(h1, p1 + way * 0.35, 1.0);
        if carried {
            damage *= 0.4;
        }
        let lancer = &mut self.fighters[i];
        lancer.act = Act::Recover {
            t: 0.0,
            dur: 0.9,
            chain: false,
        };
        lancer.body.jolt(-way * 0.8);
        if let Some(h) = &mut lancer.horse {
            h.speed *= 0.88;
        }
        self.events.push(Event::Lance {
            by: i,
            who: j,
            at,
            speed,
        });
        let v = &mut self.fighters[j];
        if let (Act::Guard { t, fresh }, true) = (v.act, facing && zone != Zone::Horse)
            && (v.kit.shield.is_some() || fresh && t <= self.tuning.parry_window)
        {
            let window = self.tuning.parry_window * 1.2;
            if fresh && t <= window {
                // Turned aside at the last moment.
                v.riposte = 0.8;
                v.stamina = (v.stamina + 10.0).min(STAMINA);
                self.fighters[i].body.jolt(-way * 1.2);
                self.events.push(Event::Parry {
                    by: i,
                    who: j,
                    at,
                    swept: false,
                });
                return;
            }
            // The shield holds, the man behind it does not stand.
            v.spend(speed * 5.5);
            v.vel += way.with_y(0.0) * 0.45 * speed;
            v.body.jolt(way * 1.8);
            v.act = Act::Stagger { t: 0.0, dur: 0.85 };
            self.events.push(Event::Block {
                by: i,
                who: j,
                at,
                shield: true,
                cost: speed * 5.5,
            });
            self.wound(i, j, at, way * speed, damage * 0.14, zone, true, false);
            return;
        }
        self.wound(i, j, at, way * speed, damage, zone, true, false);
        if self.fighters[j].alive() && zone != Zone::Horse && damage > 40.0 {
            self.fighters[j].unhorse();
        }
    }

    /// Horses at speed run down men afoot, unless a spear is held against them.
    pub(crate) fn run_down(&mut self) {
        for i in 0..self.fighters.len() {
            let me = &self.fighters[i];
            let Some(h) = me.steed().copied() else {
                continue;
            };
            if !me.alive() || h.speed < RUNS_DOWN || h.since < 0.3 {
                continue;
            }
            let (f, team, chest) = (h.forward(), me.team, h.pos + h.forward() * 0.9);
            // Points first: they reach further than hooves.
            let spear = self.fighters.iter().position(|v| {
                let to = (v.pos - chest).with_y(0.0);
                let d = to.length();
                v.team != team
                    && v.alive()
                    && v.braced()
                    && d < v.kit.blade + 0.45
                    && f.dot(to) > 0.72 * d
                    && v.forward().dot(-f) > 0.7
            });
            if let Some(j) = spear {
                let at = self.fighters[j].arms[1].lerp(chest + Vec3::Y * 1.2, 0.7);
                let damage = h.speed * 11.0 * self.tuning.brace;
                if let Some(h) = &mut self.fighters[i].horse {
                    h.speed *= 0.3;
                    h.since = 0.0;
                }
                let v = &mut self.fighters[j];
                v.spend(12.0);
                v.vel += f * 1.4;
                v.body.jolt(f * 0.8);
                self.events.push(Event::Braced { by: j, who: i, at });
                self.wound(j, i, at, -f * h.speed, damage, Zone::Horse, true, false);
                continue;
            }
            let under = self.fighters.iter().position(|v| {
                let to = (v.pos - h.pos).with_y(0.0);
                let along = to.dot(f);
                v.team != team
                    && v.alive()
                    && !v.rides()
                    // A horse steps over a man who lies before it.
                    && !matches!(v.act, Act::Dodge { .. } | Act::Thrown { .. })
                    && (0.2..1.75).contains(&along)
                    && (to - f * along).length() < 0.62
            });
            if let Some(j) = under {
                if let Some(h) = &mut self.fighters[i].horse {
                    h.speed *= 0.74;
                    h.since = 0.0;
                }
                let v = &mut self.fighters[j];
                let at = v.pos + Vec3::Y;
                let aside = (v.pos - h.pos - f * (v.pos - h.pos).dot(f)).normalize_or_zero();
                v.vel += (f * 0.55 + aside * 0.3) * h.speed;
                v.act = Act::Stagger { t: 0.0, dur: 1.0 };
                v.steady = 0.0;
                self.events.push(Event::Trampled { by: i, who: j, at });
                let damage = (4.0 + h.speed * 3.6) * self.tuning.trample;
                self.wound(i, j, at, f * h.speed, damage, Zone::Trunk, false, false);
                let v = &mut self.fighters[j];
                if h.speed > 5.0 {
                    // Bowled over.
                    let up = Vec3::Y;
                    let speed = f * h.speed * 0.6 + aside * 1.8 + up * 1.3;
                    v.body
                        .throw(speed, up.cross(f) * 3.4 + up.cross(aside) * 2.0);
                    if v.alive() {
                        v.act = Act::Thrown { t: 0.0 };
                    }
                }
            }
        }
    }

    /// Hurts the horse under `j`. Falling, it takes its rider down with it.
    pub(crate) fn wound_horse(&mut self, i: usize, j: usize, at: Vec3, v: Vec3, damage: f32) {
        let rider = &mut self.fighters[j];
        let way = v.normalize_or(Vec3::X);
        let Some(h) = rider.horse.as_mut().filter(|h| h.ridden) else {
            return;
        };
        h.health -= damage;
        h.speed *= 1.0 - (damage / 90.0).min(0.6);
        let falls = h.health <= 0.0;
        if falls {
            h.down = Some(0.0);
            let right = h.forward().cross(Vec3::Y);
            h.side = if way.dot(right) > 0.0 { 1.0 } else { -1.0 };
        }
        let speed = h.speed;
        self.events.push(Event::Hit {
            by: i,
            who: j,
            at,
            way,
            damage,
            zone: Zone::Horse,
            speed: v.length(),
            edge: true,
            shot: false,
        });
        if falls {
            self.events.push(Event::HorseDown { who: j, by: i });
            self.fighters[j].unhorse();
            let hurt = 6.0 + 2.0 * speed;
            let at = self.fighters[j].pos + Vec3::Y;
            self.wound(i, j, at, Vec3::X * 0.1, hurt, Zone::Trunk, false, false);
            if self.fighters[j].alive() {
                self.fighters[j].act = Act::Thrown { t: 0.0 };
            }
        }
    }

    /// The circles a man and his horse take up on the ground, and how hard they are to move.
    pub(crate) fn ground(f: &Fighter) -> ([(Vec3, f32); 3], usize, f32) {
        match f.horse {
            Some(h) if h.ridden => {
                let a = h.forward();
                (
                    [
                        (f.pos + a * 0.75, 0.4),
                        (f.pos, 0.42),
                        (f.pos - a * 0.75, 0.4),
                    ],
                    3,
                    6.0,
                )
            }
            // His stance, and his chest where he leans.
            _ => {
                let chest = f.body.joints.chest.with_y(f.pos.y);
                let lean = (chest - f.pos).clamp_length_max(0.4);
                ([(f.pos, 0.34), (f.pos + lean, 0.27), (f.pos, 0.34)], 2, 1.0)
            }
        }
    }

    /// Moves two bodies apart, the lighter one more. A horse that is held up loses its pace.
    pub(crate) fn shove(&mut self, i: usize, j: usize) {
        let ((a, na, ma), (b, nb, mb)) = (
            Self::ground(&self.fighters[i]),
            Self::ground(&self.fighters[j]),
        );
        let mut push = Vec3::ZERO;
        for (p, r) in &a[..na] {
            for (q, s) in &b[..nb] {
                let d = (*p - *q).with_y(0.0);
                let gap = r + s - d.length();
                if gap > push.length() {
                    push = d.normalize_or(Vec3::X) * gap;
                }
            }
        }
        if push == Vec3::ZERO {
            return;
        }
        for (k, by) in [(i, push * (mb / (ma + mb))), (j, -push * (ma / (ma + mb)))] {
            let f = &mut self.fighters[k];
            f.pos += by;
            if let Some(h) = f.horse.as_mut().filter(|h| h.ridden) {
                h.pos = f.pos;
                let against = -by.dot(h.forward()) * h.speed.signum();
                h.speed *= 1.0 - (against * 9.0).clamp(0.0, 0.4);
            }
        }
    }
}

/// Which way to turn the horse to ride toward `want`, as the player's left and right.
pub fn steer(h: &Horse, want: Vec2) -> f32 {
    (-wrap((-want.x).atan2(-want.y) - h.heading) * 2.4).clamp(-1.0, 1.0)
}
