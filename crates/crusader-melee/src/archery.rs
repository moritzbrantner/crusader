//! Bows and crossbows: drawing, loosing, and the arrow until it stops in a man, a shield or the
//! ground.

use crate::arms::Bow;
use crate::{Act, Event, Fighter, Ring, Zone, nearest};
use glam::Vec3;

/// An arrow or bolt in the air.
#[derive(Clone, Copy, Debug)]
pub struct Arrow {
    pub pos: Vec3,
    pub vel: Vec3,
    pub by: usize,
    pub team: usize,
    pub damage: f32,
    pub full: f32,
    pub crossbow: bool,
    pub age: f32,
}

pub const GRAVITY: f32 = 9.81;
/// Where an archer looks along his arrow, over his feet.
const SIGHT: f32 = 1.5;

impl Fighter {
    /// Bow in hand: hold to draw, let go to loose. The ring takes the arrow from `loosed`.
    pub(crate) fn archery(&mut self) {
        let Some(bow) = self.kit.shoots else { return };
        let c = self.controls;
        let kick = c.kick && !self.was.kick && !self.rides();
        if c.dodge
            && !self.was.dodge
            && !self.rides()
            && self.stamina > 12.0
            && matches!(self.act, Act::Ready | Act::Draw { .. } | Act::Load { .. })
        {
            return self.leap();
        }
        match self.act {
            Act::Ready => {
                if kick {
                    self.spend(10.0);
                    self.act = Act::Kick {
                        t: 0.0,
                        done: false,
                    };
                } else if !self.loaded && self.ammo > 0 {
                    self.act = Act::Load {
                        t: 0.0,
                        dur: bow.reload,
                    };
                } else if !self.loaded {
                    self.act = Act::Swap { t: 0.0 };
                } else if self.pressed > 0.0 || c.strike {
                    self.pressed = 0.0;
                    self.act = Act::Draw { t: 0.0 };
                }
            }
            // Lowered again without shooting.
            Act::Draw { .. } if c.guard => self.act = Act::Ready,
            _ => {}
        }
    }

    /// How far the bow is drawn, 0..1.
    pub fn drawn(&self) -> f32 {
        match (self.act, self.kit.shoots) {
            (Act::Draw { t }, Some(b)) => (t / b.draw).min(1.0),
            _ => 0.0,
        }
    }

    /// The arrow as it would leave now: from where, and how fast.
    pub(crate) fn aimed(&self) -> Option<(Vec3, Vec3, Bow)> {
        let bow = self.kit.shoots?;
        let way = self.turn() * self.tilt() * Vec3::NEG_Z;
        let power = if bow.crossbow {
            1.0
        } else {
            0.4 + 0.6 * self.drawn()
        };
        // Sighted in for twenty metres.
        let speed = bow.speed * power;
        let rise = 0.5 * GRAVITY * 20.0 / (bow.speed * bow.speed);
        let way = (way + Vec3::Y * rise).normalize();
        let from = self.base() + Vec3::Y * SIGHT + way * 0.45;
        // The gallop goes into the arrow.
        Some((from, way * speed + self.vel.with_y(0.0) * 0.6, bow))
    }

    /// The arrow let go this tick, before its scatter.
    pub(crate) fn loosed(&mut self) -> Option<(Vec3, Vec3, Bow, f32)> {
        let Act::Draw { t } = self.act else {
            return None;
        };
        let bow = self.kit.shoots?;
        let least = if bow.crossbow {
            bow.draw
        } else {
            bow.draw * 0.35
        };
        if self.controls.strike || t < least {
            return None;
        }
        let (from, vel, _) = self.aimed()?;
        let sway = if self.rides() { 0.22 } else { 0.5 };
        let shaky = 1.0 + 2.5 * (1.0 - self.drawn()) + self.vel.length() * sway;
        self.ammo -= 1;
        self.loaded = false;
        self.act = Act::Ready;
        Some((from, vel, bow, bow.spread * shaky))
    }
}

impl Ring {
    pub(crate) fn loose(
        &mut self,
        by: usize,
        team: usize,
        pos: Vec3,
        vel: Vec3,
        bow: Bow,
        spread: f32,
    ) {
        let side = vel.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = side.cross(vel).normalize_or(Vec3::Y);
        let off = (side * self.normal() + up * self.normal()) * spread * vel.length();
        self.arrows.push(Arrow {
            pos,
            vel: vel + off,
            by,
            team,
            damage: bow.damage,
            full: bow.speed,
            crossbow: bow.crossbow,
            age: 0.0,
        });
        self.events.push(Event::Shot {
            who: by,
            crossbow: bow.crossbow,
        });
    }

    /// Arrows stop in the first man, shield or the ground, whoever's side he is on.
    pub(crate) fn fly(&mut self, dt: f32) {
        let mut flying = std::mem::take(&mut self.arrows);
        let friendly = self.tuning.friendly > 0.5;
        flying.retain_mut(|a| {
            let from = a.pos;
            a.vel.y -= GRAVITY * dt;
            a.vel *= 1.0 - 0.06 * dt;
            a.pos += a.vel * dt;
            a.age += dt;
            let way = a.vel.normalize_or(Vec3::NEG_Y);
            let mut first: Option<(f32, usize, Option<Zone>, Vec3)> = None;
            for (j, v) in self.fighters.iter().enumerate() {
                if (v.team == a.team && (!friendly || j == a.by))
                    || !v.alive()
                    || nearest(from, a.pos, v.pos, v.base() + Vec3::Y * 1.8).0
                        > if v.rides() { 1.9 } else { 1.1 }
                {
                    continue;
                }
                let facing = v.turn() * v.shield_facing();
                // Held up against arrows a man gathers himself behind it.
                let raised = matches!(v.act, Act::Guard { .. });
                if let Some(r) = v
                    .shield_cover()
                    .map(|r| r * if raised { 1.35 } else { 1.0 })
                    && facing.dot(way) < -0.15
                {
                    let (d0, d1) = (
                        (from - v.arms[2]).dot(facing),
                        (a.pos - v.arms[2]).dot(facing),
                    );
                    if d0 >= -0.02 && d1 < 0.04 {
                        let u = (d0 / (d0 - d1).max(1e-4)).clamp(0.0, 1.0);
                        let at = from.lerp(a.pos, u);
                        if (at - v.arms[2]).length() < r && first.is_none_or(|f| u < f.0) {
                            first = Some((u, j, None, at));
                        }
                    }
                }
                for (zone, p, q, r) in v.targets() {
                    let (d, u, _) = nearest(from, a.pos, p, q);
                    if d < r + 0.015 && first.is_none_or(|f| u < f.0) {
                        first = Some((u, j, Some(zone), from.lerp(a.pos, u)));
                    }
                }
            }
            match first {
                Some((_, j, None, at)) => {
                    let power = (a.vel.length() / a.full).min(1.0) * a.damage / 30.0;
                    self.fighters[j].spend(5.0 * power);
                    self.fighters[j].body.struck(at, way * 0.35 * power);
                    self.events.push(Event::Stuck {
                        at,
                        way,
                        on: Some(j),
                    });
                    false
                }
                Some((_, j, Some(zone), at)) => {
                    let factor = match zone {
                        Zone::Head => 1.7,
                        Zone::Trunk => 1.0,
                        Zone::Leg => 0.7,
                        Zone::Arm => 0.55,
                        Zone::Horse => 0.6,
                    };
                    let force = (a.vel.length() / a.full).clamp(0.2, 1.0).powf(1.3);
                    let damage = a.damage * force * factor * self.tuning.arrows;
                    self.wound(a.by, j, at, a.vel, damage, zone, true, true);
                    false
                }
                None if a.pos.y <= 0.0 => {
                    let at = from.lerp(a.pos, from.y / (from.y - a.pos.y).max(1e-4));
                    self.events.push(Event::Stuck { at, way, on: None });
                    false
                }
                None => a.age < 6.0,
            }
        });
        self.arrows = flying;
    }

    /// Whether nobody of his own side stands where `i` would shoot to hit `j`.
    pub fn clear_shot(&self, i: usize, j: usize) -> bool {
        let (me, foe) = (&self.fighters[i], &self.fighters[j]);
        let from = me.base() + Vec3::Y * SIGHT;
        let to = foe.body.joints.chest;
        self.fighters.iter().enumerate().all(|(k, f)| {
            k == i || f.team != me.team || !f.alive() || {
                let (d, u, _) = nearest(from, to, f.pos + Vec3::Y * 0.4, f.base() + Vec3::Y * 1.75);
                // The nearer the friend is to the foe, the more a stray may miss by.
                d > 0.3 + 0.35 * u
            }
        })
    }

    /// Whether arrows are about to come down on `i`.
    pub fn under_fire(&self, i: usize) -> bool {
        let me = &self.fighters[i];
        let chest = me.base() + Vec3::Y * 1.2;
        self.arrows.iter().any(|a| {
            let to = chest - a.pos;
            let t = to.dot(a.vel) / a.vel.length_squared().max(1.0);
            a.team != me.team
                && (0.0..0.6).contains(&t)
                && (to - a.vel * t + Vec3::Y * 0.5 * GRAVITY * t * t).length() < 1.0
        })
    }
}
