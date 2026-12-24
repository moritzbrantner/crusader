//! Blows hand to hand: kicks, blades, couched lances and the hooves.

use glam::{Vec2, Vec3};

use super::{Battle, Event};
use crate::maths::Exact;
use crate::soldier::*;

impl Battle {
    /// The blow most about to land on soldier `i`, and how far it has come: up to 0.6 while it is
    /// wound up, 1 as it is struck.
    pub fn threat(&self, i: usize) -> Option<(AttackDir, f32)> {
        let me = self.soldiers.at(i);
        let mut most = None;
        for o in &self.soldiers {
            if !o.vitals.alive || o.role.team == me.role.team {
                continue;
            }
            let Some(dir) = o.hands.action.attacking() else {
                continue;
            };
            let (d, stats) = (me.motion.pos - o.motion.pos, o.melee());
            if d.length() > stats.reach() + 1.0
                || o.motion.forward().dot(d.normalize_or_zero()) < 0.6
            {
                continue;
            }
            let near = match o.hands.action {
                Action::Ready { t, .. } => (t / stats.windup).min(1.0) * 0.6,
                _ => 1.0,
            };
            if most.is_none_or(|(_, k)| near > k) {
                most = Some((dir, near));
            }
        }
        most
    }

    pub(super) fn kick(&mut self, i: usize) {
        let a = self.soldiers.at(i);
        let (pos, fwd, team) = (a.motion.pos, a.motion.forward(), a.role.team);
        let mut best: Option<(usize, f32)> = None;
        self.grid.near(pos, 2.0, |o| {
            if o.role.team == team {
                return;
            }
            let d = o.pos - pos;
            let dist = Vec2::new(d.x, d.z).length();
            if dist < 1.45
                && d.y.abs() < 1.0
                && fwd.dot(d.normalize_or_zero()) > 0.6
                && best.is_none_or(|(_, bd)| dist < bd)
                && self.soldiers.fighter(o.id()).vitals.alive
            {
                best = Some((o.id(), dist));
            }
        });
        if let Some((j, _)) = best {
            let mut v = self.soldiers.at_mut(j);
            let blocking = matches!(v.hands.action, Action::Block { .. });
            v.hands.action = Action::Stagger {
                t: 0.0,
                dur: if blocking { 0.95 } else { 0.55 },
            };
            v.motion.vel += fwd * 3.0;
            v.vitals.health -= 4.0;
            v.vitals.hurt_t = 0.0;
            self.events.push(Event::Kick {
                attacker: i,
                victim: j,
                pos: v.motion.pos + Vec3::Y * 1.0,
            });
            if v.vitals.health <= 0.0 {
                self.kill(j, Some(i), fwd, BodyPart::Body, "a kick");
            }
        }
    }

    /// Sweeps soldier `i`'s blade from its last pose to its current one.
    pub(super) fn resolve_blow(&mut self, i: usize) {
        let a = self.soldiers.fighter(i);
        let couched = a.couched();
        let now = if !a.vitals.alive {
            None
        } else if couched {
            a.lance_world()
        } else {
            a.blade_world()
        };
        let prev = a.hands.prev_blade;
        if now.is_some() || prev.is_some() {
            self.soldiers.arms(i).hands.prev_blade = now;
        }
        if couched {
            if let (Some(now), Some(prev)) = (now, prev) {
                self.resolve_lance(i, prev, now);
            }
            return;
        }

        let (Some((h1, p1)), Some((h0, p0))) = (now, prev) else {
            return;
        };
        let a = self.soldiers.fighter(i);
        let Action::Swing { dir, t, hit } = a.hands.action else {
            return;
        };
        let stats = a.role.melee();
        let u = t / stats.swing;
        if hit || !(0.18..=0.9).contains(&u) {
            return;
        }
        let attacker_pos = a.motion.pos;
        let team = a.role.team;
        // A blade striking a wall glances off.
        if u < 0.75
            && let Some(w) = self.physics.ray(p0, p1 - p0)
            && w.normal.y < 0.7
        {
            self.events.push(Event::Clang {
                soldier: i,
                pos: w.point,
            });
            self.soldiers.at_mut(i).hands.action = Action::Recover {
                t: 0.0,
                dur: 0.55,
                dir,
                bounced: true,
            };
            return;
        }
        let mut best: Option<(usize, BodyPart, Vec3, f32)> = None;
        let soldiers = &self.soldiers;
        self.grid.near(attacker_pos, stats.reach() + 2.5, |o| {
            if o.role.team == team {
                return;
            }
            let j = o.id();
            let v = soldiers.fighter(j);
            if !v.vitals.alive {
                return;
            }
            let vols = all_volumes(v.motion, v.saddle);
            let dist = (v.motion.pos - attacker_pos).length();
            for k in 0..5 {
                let s = 0.35 + 0.65 * k as f32 / 4.0;
                let a = h0.lerp(p0, s);
                let b = h1.lerp(p1, s);
                for &(part, q0, q1, r) in &vols {
                    let (d, along) = segment_distance(a, b, q0, q1);
                    if d < r + 0.03 {
                        let point = a.lerp(b, along);
                        if best.is_none_or(|(_, _, _, bd)| dist < bd) {
                            best = Some((j, part, point, dist));
                        }
                    }
                }
            }
            // The blade's whole length now, for close blows.
            for &(part, q0, q1, r) in &vols {
                let (d, along) = segment_distance(h1, p1, q0, q1);
                if d < r && best.is_none_or(|(_, _, _, bd)| dist < bd) {
                    best = Some((j, part, h1.lerp(p1, along), dist));
                }
            }
        });
        let Some((j, part, point, _)) = best else {
            return;
        };
        // Blocked?
        if let Some(shield) = self.blocks(j, attacker_pos, Some(dir)) {
            let mut v = self.soldiers.at_mut(j);
            let parry = matches!(v.hands.action, Action::Block { dir: guard, t }
                if dir.stopped_by(guard) && t <= PARRY_WINDOW);
            if !shield && !parry {
                v.hands.action = Action::Stagger { t: 0.0, dur: 0.12 };
            }
            let push = (v.motion.pos - attacker_pos).normalize_or_zero();
            v.motion.vel += push * if stats.two_handed { 2.5 } else { 1.0 };
            self.soldiers.at_mut(i).hands.action = Action::Recover {
                t: 0.0,
                dur: if parry { 0.95 } else { 0.6 },
                dir,
                bounced: true,
            };
            self.events.push(Event::Blocked {
                attacker: i,
                defender: j,
                pos: point,
                shield,
                parry,
            });
            if shield && !parry {
                // Axes, maces and great swords hew shields apart.
                let heavy = matches!(
                    self.soldiers.at(i).info().melee,
                    MeleeWeapon::BeardedAxe | MeleeWeapon::Mace | MeleeWeapon::GreatSword
                );
                let wear = stats.damage(dir).0 * if heavy { 2.2 } else { 0.9 };
                self.wear_shield(j, wear, point);
            }
            return;
        }
        let a = self.soldiers.at(i);
        let v = self.soldiers.at(j);
        let to_v = (v.motion.pos - a.motion.pos).normalize_or_zero();
        let rel = (a.motion.vel - v.motion.vel).dot(to_v);
        let speed_bonus = 1.0 + (rel * 0.09).clamp(-0.2, 0.5);
        let timing = if u < 0.3 { 0.7 } else { 1.0 };
        let armour = v.info().armour;
        let (mult, arm) = match part {
            BodyPart::Head => (1.5, armour.head),
            BodyPart::Body => (1.0, armour.body),
            BodyPart::Legs => (0.8, armour.legs),
            BodyPart::Horse => (1.0, 0.2),
        };
        let (base, kind) = stats.damage(dir);
        let damage = base
            * speed_bonus
            * timing
            * mult
            * armour_factor(arm, kind)
            * self.rng.range(0.9, 1.1);
        self.soldiers.at_mut(i).hands.action = Action::Recover {
            t: 0.0,
            dur: stats.recover,
            dir,
            bounced: false,
        };
        self.damage(
            j,
            Some(i),
            damage,
            part,
            kind,
            point,
            to_v,
            false,
            stats.name,
        );
    }

    /// Whether `j` stops a blow from `from` (shield or matching parry); `Some(true)` with the
    /// shield.
    fn blocks(&self, j: usize, from: Vec3, dir: Option<AttackDir>) -> Option<bool> {
        let v = self.soldiers.fighter(j);
        let Action::Block { dir: bdir, t } = v.hands.action else {
            return None;
        };
        if t < GUARD_START {
            return None;
        }
        let to = (from - v.motion.pos).normalize_or_zero();
        let facing = v
            .motion
            .forward()
            .dot(Vec3::new(to.x, 0.0, to.z).normalize_or_zero());
        if v.has_shield() {
            (facing > 0.2).then_some(true)
        } else if facing > 0.45 && dir.is_none_or(|d| d.stopped_by(bdir)) {
            Some(false)
        } else {
            None
        }
    }

    /// A couched lance: its point swept from its last place, striking with the horse's speed.
    fn resolve_lance(&mut self, i: usize, prev: (Vec3, Vec3), now: (Vec3, Vec3)) {
        let a = self.soldiers.at(i);
        let team = a.role.team;
        let from = a.motion.pos;
        let (_, p0) = prev;
        let (h1, p1) = now;
        let mut best: Option<(usize, BodyPart, Vec3, f32)> = None;
        let soldiers = &self.soldiers;
        self.grid.near(from, 5.0, |o| {
            if o.role.team == team {
                return;
            }
            let j = o.id();
            let v = soldiers.fighter(j);
            if !v.vitals.alive {
                return;
            }
            for (part, q0, q1, r) in all_volumes(v.motion, v.saddle) {
                // The point's path this tick, and the last metre of the shaft.
                for (s0, s1) in [(p0, p1), (h1.lerp(p1, 0.7), p1)] {
                    let (d, along) = segment_distance(s0, s1, q0, q1);
                    if d < r {
                        let dist = (v.motion.pos - from).length();
                        if best.is_none_or(|(_, _, _, bd)| dist < bd) {
                            best = Some((j, part, s0.lerp(s1, along), dist));
                        }
                    }
                }
            }
        });
        let Some((j, part, point, _)) = best else {
            return;
        };
        let a = self.soldiers.at(i);
        let v = self.soldiers.at(j);
        let to = (v.motion.pos - a.motion.pos).normalize_or_zero();
        let closing = (a.motion.vel - v.motion.vel).dot(to).max(0.0);
        let damage_base = 16.0 + closing * 8.5;
        let armour = v.info().armour;
        self.soldiers.at_mut(i).hands.action = Action::Recover {
            t: 0.0,
            dur: 0.9,
            dir: AttackDir::Stab { high: false },
            bounced: false,
        };
        if part != BodyPart::Horse && self.blocks(j, from, None).is_some() {
            // A shield takes the lance, and its bearer is thrown back.
            let mut v = self.soldiers.at_mut(j);
            v.hands.action = Action::Stagger { t: 0.0, dur: 0.8 };
            v.motion.vel += to * 3.0;
            v.vitals.health -= damage_base * 0.15;
            self.wear_shield(j, damage_base * 0.8, point);
            self.events.push(Event::Blocked {
                attacker: i,
                defender: j,
                pos: point,
                shield: true,
                parry: false,
            });
            return;
        }
        let (mult, arm) = match part {
            BodyPart::Head => (1.4, armour.head),
            BodyPart::Body => (1.0, armour.body),
            BodyPart::Legs => (0.7, armour.legs),
            BodyPart::Horse => (1.0, 0.2),
        };
        let damage =
            damage_base * mult * armour_factor(arm, DamageType::Pierce) * self.rng.range(0.9, 1.1);
        self.damage(
            j,
            Some(i),
            damage,
            part,
            DamageType::Pierce,
            point,
            to,
            false,
            "a couched lance",
        );
    }

    /// Riders at speed run down the enemy's men afoot.
    pub(super) fn trample(&mut self) {
        for i in 0..self.soldiers.len() {
            let a = self.soldiers.fighter(i);
            let Some(m) = a.saddle.mount else { continue };
            if !a.vitals.alive || m.speed < 3.0 || m.trample_t < 0.5 {
                continue;
            }
            let fwd = Vec3::new(-m.heading.sine(), 0.0, -m.heading.cosine());
            let (pos, team, speed) = (a.motion.pos, a.role.team, m.speed);
            let mut victim = None;
            self.grid.near(pos, 2.0, |o| {
                let d = o.pos - pos;
                if o.role.team == team
                    || Vec2::new(d.x, d.z).length() >= 1.5
                    || d.y.abs() >= 1.5
                    || fwd.dot(d.normalize_or_zero()) <= 0.4
                {
                    return;
                }
                let v = self.soldiers.fighter(o.id());
                if v.vitals.alive && v.saddle.mount.is_none() {
                    victim = Some(o.id());
                }
            });
            if let Some(j) = victim {
                let defender = self.soldiers.fighter(j);
                if defender.braced() && defender.motion.forward().dot(-fwd) > 0.7 {
                    if let Some(m) = &mut self.soldiers.at_mut(i).saddle.mount {
                        m.speed = 0.;
                        m.trample_t = 0.;
                    }
                    self.damage(
                        i,
                        Some(j),
                        speed * 12.,
                        BodyPart::Horse,
                        DamageType::Pierce,
                        pos + Vec3::Y,
                        -fwd,
                        false,
                        "braced spear",
                    );
                    continue;
                }
                if let Some(m) = &mut self.soldiers.at_mut(i).saddle.mount {
                    m.trample_t = 0.0;
                    m.speed *= 0.7;
                }
                let mut v = self.soldiers.at_mut(j);
                v.hands.action = Action::Stagger { t: 0.0, dur: 1.0 };
                v.motion.vel += fwd * (speed * 0.6) + Vec3::Y * 1.5;
                let damage = 6.0 + speed * 4.0;
                let at = v.motion.pos + Vec3::Y * 1.0;
                self.damage(
                    j,
                    Some(i),
                    damage,
                    BodyPart::Body,
                    DamageType::Blunt,
                    at,
                    fwd,
                    false,
                    "the hooves",
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BattleConfig;

    #[test]
    fn planted_spears_stop_a_frontal_charge_but_leave_the_flank_open() {
        let mut b = Battle::new(BattleConfig::default());
        let rider = 7;
        let foot = b.config.army_size + 1;
        for mut s in &mut b.soldiers {
            s.vitals.alive = false;
        }
        let mut lancer = b.soldiers.at_mut(rider);
        lancer.vitals.alive = true;
        lancer.motion.pos = Vec3::ZERO;
        let mut defender = b.soldiers.at_mut(foot);
        defender.vitals.alive = true;
        defender.motion.grounded = true;
        defender.motion.pos = Vec3::NEG_Z;
        defender.motion.vel = Vec3::ZERO;
        defender.motion.yaw = std::f32::consts::PI;
        defender.hands.action = Action::Block {
            t: 0.6,
            dir: Side::BELOW,
        };
        let health = defender.vitals.health;
        b.grid.rebuild(&b.soldiers);
        for front in [true, false] {
            let mut lancer = b.soldiers.at_mut(rider);
            let mount = lancer.saddle.mount.as_mut().unwrap();
            mount.heading = 0.;
            mount.speed = 8.;
            mount.trample_t = 1.;
            b.trample();
            let left = b.soldiers.at(foot).vitals.health;
            if front {
                assert_eq!(left, health);
                let mount = b.soldiers.at(rider).saddle.mount.unwrap();
                assert_eq!(mount.speed, 0.);
                assert!(mount.health < HORSE_HEALTH);
                b.soldiers.at_mut(foot).motion.yaw = 0.;
            } else {
                assert!(left < health);
            }
        }
    }
}
