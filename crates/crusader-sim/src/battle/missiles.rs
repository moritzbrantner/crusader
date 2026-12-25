//! Arrows and bolts, from the string to what they stick in.

use glam::Vec3;

use super::{Battle, Event, Projectile, StuckMissile};
use crate::soldier::*;

const MISSILE_GRAVITY: f32 = 9.81;
const MAX_STUCK: usize = 500;

impl Battle {
    pub(super) fn fire(&mut self, i: usize, r: RangedStats, draw: f32, held: f32) {
        let s = self.soldiers.at(i);
        if s.quiver.ammo == 0 {
            return;
        }
        let bolt = s.info().ranged == Some(RangedWeapon::Crossbow);
        let vel = s.motion.vel;
        let spread = r.aim_spread(held, vel);
        let dir = s.motion.look_dir();
        let right = s.motion.right();
        let up = right.cross(dir).normalize_or_zero();
        let dir = (dir + right * self.rng.normal() * spread + up * self.rng.normal() * spread)
            .normalize();
        let speed = r.speed * (0.45 + 0.55 * draw);
        let origin = s.fighter().eye() + right * 0.08 - Vec3::Y * 0.06 + dir * 0.4;
        self.projectiles.push(Projectile {
            pos: origin,
            vel: dir * speed + vel * 0.5,
            owner: i,
            team: s.role.team,
            damage: r.damage,
            launch_speed: speed,
            bolt,
            age: 0.0,
        });
        let mut s = self.soldiers.at_mut(i);
        s.quiver.ammo -= 1;
        s.quiver.loaded = false;
        self.events.push(Event::Shot {
            soldier: i,
            pos: origin,
            bolt,
        });
    }

    pub(super) fn fly_missiles(&mut self, dt: f32) {
        let mut k = 0;
        while k < self.projectiles.len() {
            let mut m = self.projectiles[k];
            m.age += dt;
            let from = m.pos;
            m.vel.y -= MISSILE_GRAVITY * dt;
            m.vel *= 1.0 - 0.012 * dt;
            let along = m.vel * dt;
            let to = from + along;
            let world = self.physics.ray(from, along);
            let world_t = world.map(|w| w.fraction).unwrap_or(2.0);
            // Soldiers along the path.
            let mut best: Option<(usize, BodyPart, f32, Vec3)> = None;
            let soldiers = &self.soldiers;
            let mid = from.lerp(to, 0.5);
            self.grid.near(mid, along.length() * 0.5 + 2.0, |o| {
                if o.role.team == m.team {
                    return;
                }
                let j = o.id();
                let v = soldiers.fighter(j);
                if !v.vitals.alive {
                    return;
                }
                for (part, q0, q1, r) in all_volumes(v.motion, v.saddle) {
                    let (d, s) = segment_distance(from, to, q0, q1);
                    if d < r && s < world_t && best.is_none_or(|(_, _, bs, _)| s < bs) {
                        best = Some((j, part, s, from.lerp(to, s)));
                    }
                }
            });
            if let Some((j, part, _, at)) = best {
                let dir = m.vel.normalize_or_zero();
                let v = self.soldiers.at(j);
                let from_front = v
                    .motion
                    .forward()
                    .dot(-Vec3::new(dir.x, 0.0, dir.z).normalize_or_zero())
                    > 0.35;
                let raise = v.info().shield.is_some()
                    && v.vitals.shield_hp > 0.0
                    && v.hands.wield == Wield::Melee
                    && from_front
                    && (matches!(v.hands.action, Action::Block { .. })
                        || (!v.role.is_player
                            && matches!(v.hands.action, Action::Idle)
                            && self.rng.chance(0.3 + 0.3 * v.brain.skill)));
                let armour = v.info().armour;
                // It sticks where it struck, in the soldier's own frame.
                let inv = v.motion.rotation().inverse();
                let on = Some((j, inv * (at - v.motion.pos), inv * dir));
                self.push_stuck(StuckMissile {
                    pos: at,
                    dir,
                    bolt: m.bolt,
                    on,
                    age: 0.0,
                });
                if raise {
                    self.events.push(Event::MissileStuck {
                        pos: at,
                        on_shield: true,
                        soldier: Some(j),
                    });
                    self.events.push(Event::Blocked {
                        attacker: m.owner,
                        defender: j,
                        pos: at,
                        shield: true,
                        parry: false,
                        broken: false,
                    });
                    self.wear_shield(j, if m.bolt { 28.0 } else { 14.0 }, at);
                } else {
                    let speed = m.vel.length() / m.launch_speed.max(1.0);
                    let (mult, arm) = match part {
                        BodyPart::Head => (1.6, armour.head),
                        BodyPart::Body => (1.0, armour.body),
                        BodyPart::Legs => (0.75, armour.legs),
                        BodyPart::Horse => (1.0, 0.2),
                    };
                    let dmg = m.damage
                        * (0.5 + 0.5 * speed.min(1.0))
                        * mult
                        * armour_factor(arm, DamageType::Pierce)
                        * self.rng.range(0.9, 1.1);
                    let weapon = if m.bolt {
                        "a crossbow bolt"
                    } else {
                        "an arrow"
                    };
                    self.damage(
                        j,
                        Some(m.owner),
                        dmg,
                        part,
                        DamageType::Pierce,
                        at,
                        dir,
                        true,
                        weapon,
                    );
                }
                self.projectiles.swap_remove(k);
                continue;
            }
            if let Some(w) = world {
                self.push_stuck(StuckMissile {
                    pos: w.point,
                    dir: m.vel.normalize_or_zero(),
                    bolt: m.bolt,
                    on: None,
                    age: 0.0,
                });
                self.events.push(Event::MissileStuck {
                    pos: w.point,
                    on_shield: false,
                    soldier: None,
                });
                self.projectiles.swap_remove(k);
                continue;
            }
            m.pos = to;
            if m.age > 8.0 || to.y < -20.0 {
                self.projectiles.swap_remove(k);
                continue;
            }
            self.projectiles[k] = m;
            k += 1;
        }
        // Missiles in living soldiers follow them.
        for m in &mut self.stuck {
            if let Some((j, lp, ld)) = m.on {
                let s = self.soldiers.fighter(j).motion;
                let r = s.rotation();
                m.pos = s.pos + r * lp;
                m.dir = r * ld;
            }
        }
    }

    pub(super) fn push_stuck(&mut self, m: StuckMissile) {
        self.stuck.push(m);
        if self.stuck.len() > MAX_STUCK {
            self.stuck.remove(0);
        }
    }
}
