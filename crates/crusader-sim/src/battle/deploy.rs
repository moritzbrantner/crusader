//! Taking the field: where a soldier may spawn, his fresh state, and whose he is, a person's or his own.

use glam::{Vec2, Vec3};

use super::{Battle, Event, soldier_name, team_index};
use crate::Team;
use crate::army::{Hands, Motion, Quiver, Record, Seat, Vitals};
use crate::maths::Exact;
use crate::physics::{RIDER_RADIUS, SOLDIER_RADIUS};
use crate::soldier::*;

impl Battle {
    /// Local spectator choices. Never displace a network player or a training target.
    pub fn can_take_over(&self, i: usize) -> bool {
        self.winner.is_none()
            && !self.player().seat.human
            && self
                .soldiers
                .get(i)
                .is_some_and(|s| s.vitals.alive && !s.role.dummy && !s.seat.human)
    }

    /// Move control, leaving each soldier's body, equipment and record on the field.
    pub fn take_over(&mut self, i: usize) -> bool {
        if !self.can_take_over(i) {
            return false;
        }
        if i != self.player {
            self.dismiss(self.player);
            self.soldiers.at_mut(self.player).role.is_player = false;
            self.player = i;
        }
        let mut s = self.soldiers.at_mut(i);
        s.role.is_player = true;
        s.brain.reset();
        self.player_class = s.role.class;
        self.player_controls = Controls {
            yaw: s.motion.yaw,
            pitch: s.motion.pitch,
            ..Controls::default()
        };
        self.autopilot = false;
        true
    }

    /// Places where `team` may spawn: its camp (index `points.len()`) and every banner it
    /// holds that no enemy stands near.
    pub fn spawn_options(&self, team: Team) -> Vec<(usize, Vec3, &'static str)> {
        let ti = team_index(team);
        let base = self.spec.bases[ti];
        let mut out = vec![(
            self.points.len(),
            Vec3::new(base.x, self.terrain.height(base.x, base.y), base.y),
            "Camp",
        )];
        for (k, p) in self.points.iter().enumerate() {
            if p.secure_for(team) {
                out.push((k, p.pos, p.name));
            }
        }
        out
    }

    pub(super) fn pick_spawn(&mut self, team: Team, choice: Option<usize>, mounted: bool) -> Vec3 {
        let options = self.spawn_options(team);
        let (_, at, _) = match choice.and_then(|c| options.iter().find(|o| o.0 == c)) {
            Some(o) => *o,
            None => {
                // The front: prefer held banners closest to the enemy, otherwise the camp.
                if options.len() > 1 && self.rng.chance(0.65) {
                    options[1 + self.rng.below(options.len() - 1)]
                } else {
                    options[0]
                }
            }
        };
        let jitter = Vec2::new(self.rng.range(-7.0, 7.0), self.rng.range(-7.0, 7.0));
        let p = self.nav.nearest_walkable(Vec2::new(at.x, at.z) + jitter);
        self.free_ground(
            p,
            if mounted {
                RIDER_RADIUS
            } else {
                SOLDIER_RADIUS
            },
        )
    }

    /// The nearest place to `p` where somebody of `radius` can stand and walk away from.
    pub(crate) fn free_ground(&self, p: Vec2, radius: f32) -> Vec3 {
        // On a slope the round foot of a capsule touches uphill of its middle.
        let feet = |p: Vec2| {
            let slope = self.terrain.normal(p.x, p.y).y.max(0.5);
            let clear = radius * (1.0 / slope - 1.0) + 0.03;
            Vec3::new(p.x, self.terrain.height(p.x, p.y) + clear, p.y)
        };
        let free = |p: Vec2| {
            // Every banner and camp can be reached from one another, a walled-in yard cannot.
            // The field's edge would put him back inside on his first step.
            p.abs().max_element() < self.spec.play_half
                && self.nav.is_walkable(p)
                && self.nav.distance(self.base_fields[0], p).is_some()
                && self.physics.is_free(feet(p), radius)
                // In mid-stride a soldier is still behind his capsule.
                && self.soldiers.stands().all(|s| {
                    let theirs = if s.role.class.mounted() { RIDER_RADIUS } else { SOLDIER_RADIUS };
                    let apart = s.motion.pos - feet(p);
                    !s.vitals.alive
                        || apart.y.abs() > crate::physics::SOLDIER_HEIGHT
                        || Vec2::new(apart.x, apart.z).length() > radius + theirs
                })
        };
        // Ring after ring outward, a man's width apart.
        const WIDTH: f32 = 0.7;
        let ring = |k: usize| {
            let around = (6 * k).max(1);
            (0..around).map(move |n| {
                let turn = n as f32 / around as f32 * std::f32::consts::TAU;
                p + Vec2::from_angle(turn) * (k as f32 * WIDTH)
            })
        };
        let spot = (0..60).flat_map(ring).find(|p| free(*p));
        feet(spot.unwrap_or(p))
    }

    pub(crate) fn spawn(&mut self, i: usize, at: Vec3) {
        let mut s = self.soldiers.at_mut(i);
        let id = s.role.id;
        let class = s.role.class;
        let info = class_info(class);
        // Face the enemy's camp.
        let enemy_base = self.spec.bases[1 - team_index(s.role.team)];
        let to = Vec2::new(enemy_base.x - at.x, enemy_base.y - at.z);
        let yaw = (-to.x).angle(-to.y);
        *s.motion = Motion {
            pos: at,
            prev_pos: at,
            vel: Vec3::ZERO,
            yaw,
            prev_yaw: yaw,
            pitch: 0.0,
            held: 0,
            ..*s.motion
        };
        *s.vitals = Vitals {
            alive: true,
            health: info.health,
            shield_hp: match info.shield {
                Some(ShieldKind::Kite) => SHIELD_HP_KITE,
                Some(ShieldKind::Round) => SHIELD_HP_ROUND,
                None => 0.0,
            },
            hurt_t: 10.0,
            age: 0.0,
            ..*s.vitals
        };
        *s.hands = Hands::fresh(if info.ranged.is_some() {
            Wield::Ranged
        } else {
            Wield::Melee
        });
        *s.quiver = Quiver {
            ammo: info.ranged.map(|r| ranged_stats(r).ammo).unwrap_or(0),
            loaded: info.ranged == Some(RangedWeapon::Crossbow),
        };
        s.saddle.mount = class.mounted().then_some(Mount {
            health: class.mount_health(),
            heading: yaw,
            speed: 0.0,
            trample_t: 1.0,
            gait: 0.0,
        });
        s.brain.reset();
        self.physics.set_soldier_radius(
            id,
            if class.mounted() {
                RIDER_RADIUS
            } else {
                SOLDIER_RADIUS
            },
        );
        self.physics.add_soldier(id, at);
        self.events.push(Event::Spawn { soldier: i });
    }

    /// Respawns the player as `class` at spawn option `choice` (see [`Self::spawn_options`]).
    pub fn spawn_player(&mut self, class: Class, choice: usize) -> bool {
        let p = self.player;
        if self.spawn_as(p, class, choice) {
            self.player_class = class;
            true
        } else {
            false
        }
    }

    /// Deploys soldier `p` (a player's, local or remote) as `class` at spawn option `choice`.
    pub fn spawn_as(&mut self, p: usize, class: Class, choice: usize) -> bool {
        let s = self.soldiers.at(p);
        let team = s.role.team;
        if s.vitals.alive || self.tickets[team_index(team)] <= 0 || self.winner.is_some() {
            return false;
        }
        self.soldiers.at_mut(p).role.class = class;
        // Horses are kept in the camp.
        let choice = if class.mounted() {
            self.points.len()
        } else {
            choice
        };
        let at = self.pick_spawn(team, Some(choice), class.mounted());
        self.spawn(p, at);
        true
    }

    /// Gives a person soldier `i` of `team`: the bot who held it leaves the field (no ticket is
    /// spent, nobody is credited) and the person deploys when they choose. Returns the soldier,
    /// or `None` when every soldier of `team` is already someone's.
    pub fn claim_human(&mut self, team: Team) -> Option<usize> {
        // Prefer a bot waiting to deploy, then one on the field farthest from any fight.
        let (i, _) = self
            .soldiers
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                s.role.team == team
                    && !s.seat.human
                    && !s.role.dummy
                    && !(*i == self.player && !self.autopilot)
            })
            .min_by_key(|(_, s)| (s.vitals.alive, s.record.kills))?;
        let mut s = self.soldiers.at_mut(i);
        if s.vitals.alive {
            self.physics.remove_soldier(s.role.id);
            s.vitals.alive = false;
            s.saddle.mount = None;
            s.hands.action = Action::Idle;
            // What stuck in the bot leaves with him.
            self.stuck.retain(|m| m.on.is_none_or(|(o, _, _)| o != i));
        }
        s.brain.reset();
        *s.seat = Seat {
            human: true,
            controls: Controls::default(),
        };
        s.role.is_player = true;
        *s.record = Record::default();
        s.vitals.respawn_at = self.time;
        Some(i)
    }

    /// Hands soldier `i` back to its brain, under a name of its own: it deploys with the next
    /// wave.
    pub fn release_human(&mut self, i: usize) {
        if !self.soldiers.get(i).is_some_and(|s| s.seat.human) {
            return;
        }
        self.dismiss(i);
        let mut s = self.soldiers.at_mut(i);
        *s.seat = Seat::default();
        s.role.is_player = false;
        s.persona.name = soldier_name(&mut self.rng, s.role.team);
        // A bot needs a death to be sent in with a wave.
        s.record.deaths = s.record.deaths.max(1);
        s.vitals.respawn_at = s.vitals.respawn_at.min(self.time);
        s.brain.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BattleConfig;
    use crate::battle::StuckMissile;

    #[test]
    fn takeover_rechecks_the_seat_and_battle_before_releasing_control() {
        let mut b = Battle::new(BattleConfig::default());
        let original = b.player;
        assert!(!b.can_take_over(original)); // waiting to deploy
        let bot = b.config.army_size;
        assert!(b.can_take_over(bot));
        b.soldiers.at_mut(bot).seat.human = true;
        assert!(!b.take_over(bot));
        b.soldiers.at_mut(bot).seat.human = false;
        b.winner = Some(Team::Saracens);
        assert!(!b.take_over(bot));
        assert_eq!(b.player, original);
        assert!(b.player().role.is_player);
    }

    #[test]
    fn a_person_taking_over_a_bot_is_not_stuck_with_its_arrows() {
        let mut b = Battle::new(BattleConfig::default());
        b.autopilot = true;
        for i in 0..b.soldiers.len() {
            b.push_stuck(StuckMissile {
                pos: Vec3::ZERO,
                dir: Vec3::X,
                bolt: false,
                on: Some((i, Vec3::ZERO, Vec3::X)),
                age: 0.0,
            });
        }
        b.soldiers.at_mut(b.player).vitals.alive = true;
        let i = b.claim_human(Team::Crusaders).unwrap();
        assert!(b.stuck.iter().all(|m| m.on.is_none_or(|(o, _, _)| o != i)));
    }
}
