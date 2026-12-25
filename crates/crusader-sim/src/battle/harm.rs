//! What a blow leaves: wounds, broken shields, fallen horses and the dead.

use glam::Vec3;

use super::{Battle, Corpse, Event, KillEntry, RESPAWN, team_index};
use crate::maths::Exact;
use crate::soldier::*;

impl Battle {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn damage(
        &mut self,
        j: usize,
        by: Option<usize>,
        damage: f32,
        part: BodyPart,
        kind: DamageType,
        at: Vec3,
        dir: Vec3,
        ranged: bool,
        weapon: &'static str,
    ) {
        if part == BodyPart::Horse {
            let mut fell = false;
            if let Some(m) = &mut self.soldiers.at_mut(j).saddle.mount {
                m.health -= damage;
                fell = m.health <= 0.0;
            }
            if let Some(a) = by {
                self.events.push(Event::Hit {
                    attacker: a,
                    victim: j,
                    pos: at,
                    damage,
                    part,
                    kind,
                    ranged,
                });
            }
            if fell {
                self.dismount(j, dir);
            }
            return;
        }
        let mut v = self.soldiers.at_mut(j);
        v.vitals.health -= damage;
        v.vitals.hurt_t = 0.0;
        v.motion.vel += Vec3::new(dir.x, 0.0, dir.z) * (damage * 0.03).min(2.0);
        // A blow well on its way is not taken back, and nobody is struck to his feet.
        let goes_on = match v.hands.action {
            Action::Swing { t, .. } => t > 0.15,
            Action::Down { .. } => true,
            _ => false,
        };
        let dur = (0.22 + (damage / 160.0).min(0.35)) * self.rules.stagger;
        if damage > 14.0 && !goes_on && dur > 0.0 {
            v.hands.action = Action::Stagger { t: 0.0, dur };
        }
        let dead = v.vitals.health <= 0.0;
        if let Some(a) = by {
            self.events.push(Event::Hit {
                attacker: a,
                victim: j,
                pos: at,
                damage,
                part,
                kind,
                ranged,
            });
        }
        if dead {
            self.kill(j, by, dir, part, weapon);
        }
    }

    pub(super) fn kill(
        &mut self,
        j: usize,
        by: Option<usize>,
        dir: Vec3,
        part: BodyPart,
        weapon: &'static str,
    ) {
        let mut v = self.soldiers.at_mut(j);
        if !v.vitals.alive {
            return;
        }
        v.vitals.alive = false;
        v.vitals.health = 0.0;
        v.vitals.respawn_at = self.time + RESPAWN;
        v.record.deaths += 1;
        v.hands.action = Action::Idle;
        v.brain.order = None;
        let role = *v.role;
        let team = role.team;
        let ti = team_index(team);
        let pos = v.motion.pos;
        self.physics.remove_soldier(role.id);
        let corpse = Corpse {
            team,
            class: role.class,
            look: v.persona.look,
            pos,
            yaw: v.motion.yaw,
            fall: Vec3::new(dir.x, 0.0, dir.z).normalize_or(Vec3::X),
            died_at: self.time,
            horse: false,
        };
        if let Some(m) = v.saddle.mount.take() {
            self.corpses.push(Corpse {
                yaw: m.heading,
                fall: Vec3::X,
                horse: true,
                ..corpse
            });
        }
        self.corpses.push(corpse);
        let victim = (v.persona.name.clone(), team);
        // Missiles in the body fall with it.
        self.stuck.retain(|m| m.on.is_none_or(|(s, _, _)| s != j));
        if role.is_player {
            self.dismiss(j);
        }
        self.tickets[ti] -= 1;
        self.stats[ti].deaths += 1;
        let killer = by.map(|k| {
            let mut k = self.soldiers.at_mut(k);
            k.record.kills += 1;
            self.stats[team_index(k.role.team)].kills += 1;
            (k.persona.name.clone(), k.role.team)
        });
        self.events.push(Event::Death {
            victim: j,
            killer: by,
            pos,
        });
        self.kill_feed.push(KillEntry {
            killer,
            victim,
            weapon,
            headshot: part == BodyPart::Head,
            time: self.time,
            by_player: by == Some(self.player),
            of_player: j == self.player,
        });
        if self.kill_feed.len() > 30 {
            self.kill_feed.remove(0);
        }
    }

    /// A rider whose horse falls: thrown down, afoot from now on.
    fn dismount(&mut self, j: usize, dir: Vec3) {
        let mut s = self.soldiers.at_mut(j);
        let Some(m) = s.saddle.mount.take() else {
            return;
        };
        let pos = s.motion.pos;
        self.corpses.push(Corpse {
            team: s.role.team,
            class: s.role.class,
            look: s.persona.look,
            pos,
            yaw: m.heading,
            fall: Vec3::X,
            died_at: self.time,
            horse: true,
        });
        s.hands.action = Action::Down { t: 0.0 };
        // On over the horse's shoulder, and off to the side he was struck to.
        let ahead = Vec3::new(-m.heading.sine(), 0.0, -m.heading.cosine());
        let right = ahead.cross(Vec3::Y);
        let aside = right * if dir.dot(right) < 0.0 { -1.0 } else { 1.0 };
        s.motion.vel = ahead * (m.speed.max(0.0) * 0.85 + 0.5) + aside * 2.0;
        s.vitals.health -= 12.0;
        s.vitals.hurt_t = 0.0;
        let dead = s.vitals.health <= 0.0;
        // A lance is no weapon afoot: the rider draws a sword.
        let id = s.role.id;
        self.physics
            .set_soldier_radius(id, crate::physics::SOLDIER_RADIUS);
        self.physics.place_soldier(id, pos);
        self.events.push(Event::Dismounted { soldier: j, pos });
        if dead {
            self.kill(j, None, dir, BodyPart::Body, "a fall");
        }
    }

    /// A shield takes a blow's wear; at nothing left it splinters and its bearer fights without.
    pub(super) fn wear_shield(&mut self, j: usize, wear: f32, at: Vec3) {
        let mut s = self.soldiers.at_mut(j);
        if s.vitals.shield_hp <= 0.0 {
            return;
        }
        s.vitals.shield_hp -= wear;
        if s.vitals.shield_hp <= 0.0 {
            s.vitals.shield_hp = 0.0;
            if matches!(s.hands.action, Action::Block { .. }) {
                s.hands.action = Action::Stagger { t: 0.0, dur: 0.5 };
            }
            // Missiles stuck in it fall with it.
            self.stuck.retain(|m| m.on.is_none_or(|(o, _, _)| o != j));
            self.events.push(Event::ShieldBroken {
                soldier: j,
                pos: at,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BattleConfig;
    use crate::battle::MAX_CORPSES;

    #[test]
    fn the_fallen_stay_within_their_number_however_many_ride() {
        let mut b = Battle::new(BattleConfig::default());
        let riders: Vec<usize> = (0..b.soldiers.len())
            .filter(|&i| b.soldiers.at(i).role.class.mounted())
            .collect();
        for _ in 0..40 {
            for &i in &riders {
                let at = b.points[0].pos;
                b.spawn(i, at);
                b.dismount(i, Vec3::X);
                b.kill(i, None, Vec3::X, BodyPart::Body, "test");
            }
            b.tick();
        }
        assert_eq!(b.corpses.len(), MAX_CORPSES);
        assert!(b.corpses.is_sorted_by_key(|c| c.died_at));
    }
}
