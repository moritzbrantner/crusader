//! The training ground: an emptied battlefield with the player, a straw dummy to strike and a
//! sparring partner who joins in when called. Nothing bleeds tickets and no one reinforces; the
//! client's drill decides what is asked of the player and keeps everyone on their feet.

use glam::Vec3;

use crate::Battle;
use crate::soldier::{Action, Class, Wield};

/// Who stands on the training ground.
#[derive(Clone, Copy, Debug)]
pub struct Ground {
    pub dummy: usize,
    pub partner: usize,
    /// Where the player starts, facing the dummy.
    pub start: Vec3,
    /// Toward the field from the start, level and of unit length.
    pub toward: Vec3,
}

fn place(b: &mut Battle, i: usize, at: Vec3, yaw: f32) {
    let feet = Vec3::new(at.x, b.terrain.height(at.x, at.z) + 0.05, at.z);
    let s = &mut b.soldiers[i];
    s.pos = feet;
    s.prev_pos = feet;
    s.yaw = yaw;
    s.prev_yaw = yaw;
    s.vel = Vec3::ZERO;
    let id = s.id;
    b.physics.place_soldier(id, feet);
}

/// Clears `b` for training as `class` and stands up the dummy and the partner (who waits, as a
/// dummy, until [`wake_partner`]).
pub fn prepare(b: &mut Battle, class: Class) -> Ground {
    for s in &mut b.soldiers {
        if s.alive {
            b.physics.remove_soldier(s.id);
        }
        s.alive = false;
        s.respawn_at = f32::MAX;
        s.deaths = 1;
    }
    b.corpses.clear();
    b.projectiles.clear();
    b.stuck.clear();
    b.deadline = None;
    b.tickets = [100_000, 100_000];
    // Train in the player's own camp, away from every banner.
    let team = b.soldiers[b.player].team;
    let camp = b.spec.bases[crate::battle::team_index(team)];
    let toward = Vec3::new(-camp.x, 0.0, -camp.y).normalize_or(Vec3::NEG_Z);
    // A little way out of the camp toward the field, clear of tents and the camp's pole.
    let out = b
        .nav
        .nearest_walkable(camp + glam::Vec2::new(toward.x, toward.z) * 16.0);
    let centre = Vec3::new(out.x, b.terrain.height(out.x, out.y), out.y);
    let forward_yaw = f32::atan2(-toward.x, -toward.z);
    assert!(b.spawn_player(class, b.points.len()), "the player spawns");
    let p = b.player;
    let start = centre;
    place(b, p, start, forward_yaw);
    b.soldiers[p].mount = None;
    b.physics
        .set_soldier_radius(b.soldiers[p].id, crate::physics::SOLDIER_RADIUS);

    let enemy_team = team.enemy();
    let mut enemies = (0..b.soldiers.len()).filter(|&i| b.soldiers[i].team == enemy_team);
    let dummy = enemies.next().expect("an enemy soldier");
    let partner = enemies.next().expect("a second enemy soldier");
    let side = Vec3::new(toward.z, 0.0, -toward.x);
    let (straw, sparring) = match enemy_team {
        crate::Team::Saracens => (Class::Spearman, Class::Mamluk),
        crate::Team::Crusaders => (Class::Sergeant, Class::Knight),
    };
    for (i, at, class) in [
        (dummy, start + toward * 3.2, straw),
        (partner, start + toward * 7.0 + side * 4.0, sparring),
    ] {
        {
            let s = &mut b.soldiers[i];
            s.alive = true;
            s.dummy = true;
            s.class = class;
            s.health = 100.0;
            s.action = Action::Idle;
            s.wield = Wield::Melee;
            s.mount = None;
            s.shield_hp = crate::soldier::SHIELD_HP_ROUND;
        }
        b.physics.add_soldier(b.soldiers[i].id, at);
        b.physics
            .set_soldier_radius(b.soldiers[i].id, crate::physics::SOLDIER_RADIUS);
        place(b, i, at, forward_yaw + std::f32::consts::PI);
        b.brains[i].reset();
    }
    Ground {
        dummy,
        partner,
        start,
        toward,
    }
}

/// Re-arms the player as `class` (a horseman gets his horse), standing at the start.
pub fn rearm(b: &mut Battle, g: &Ground, class: Class) {
    let p = b.player;
    if b.soldiers[p].alive {
        let id = b.soldiers[p].id;
        b.physics.remove_soldier(id);
        b.soldiers[p].alive = false;
    }
    let deaths = b.soldiers[p].deaths;
    if b.spawn_player(class, b.points.len()) {
        let yaw = f32::atan2(-g.toward.x, -g.toward.z);
        place(b, p, g.start, yaw);
        if let Some(m) = &mut b.soldiers[p].mount {
            m.heading = yaw;
        }
    }
    b.soldiers[p].deaths = deaths;
}

/// Stands the straw man `distance` metres out from the start, facing it.
pub fn place_dummy(b: &mut Battle, g: &Ground, distance: f32) {
    let yaw = f32::atan2(g.toward.x, g.toward.z);
    place(b, g.dummy, g.start + g.toward * distance, yaw);
}

/// Calls `n` men of the player's side to stand beside the player, for orders. Returns them.
pub fn muster(b: &mut Battle, g: &Ground, n: usize) -> Vec<usize> {
    let team = b.soldiers[b.player].team;
    let men: Vec<usize> = (0..b.soldiers.len())
        .filter(|&i| i != b.player && b.soldiers[i].team == team && !b.soldiers[i].alive)
        .take(n)
        .collect();
    let side = Vec3::new(g.toward.z, 0.0, -g.toward.x);
    let yaw = f32::atan2(-g.toward.x, -g.toward.z);
    let here = b.player().pos;
    for (k, &i) in men.iter().enumerate() {
        let class = crate::soldier::classes(team)[k % 2];
        let at = here - g.toward * 3.0 + side * (k as f32 * 1.6 - 2.4);
        b.soldiers[i].class = class;
        {
            let s = &mut b.soldiers[i];
            s.alive = true;
            s.dummy = false;
            s.health = crate::soldier::class_info(class).health;
            s.action = Action::Idle;
            s.wield = Wield::Melee;
            s.mount = None;
        }
        b.physics.add_soldier(b.soldiers[i].id, at);
        b.physics
            .set_soldier_radius(b.soldiers[i].id, crate::physics::SOLDIER_RADIUS);
        place(b, i, at, yaw);
        b.brains[i].reset();
    }
    men
}

/// Sets the sparring partner fighting.
pub fn wake_partner(b: &mut Battle, g: &Ground) {
    let s = &mut b.soldiers[g.partner];
    s.dummy = false;
    s.health = 100.0;
    b.brains[g.partner].reset();
}

/// Keeps the dummy whole and the player alive, and stops the battle from ending or bleeding.
pub fn keep(b: &mut Battle, g: &Ground) {
    b.tickets = [100_000, 100_000];
    b.winner = None;
    let d = &mut b.soldiers[g.dummy];
    if d.alive {
        // Straw does not bleed: even a couched lance at the gallop leaves him standing.
        d.health = 1000.0;
        d.shield_hp = crate::soldier::SHIELD_HP_ROUND;
    }
    let p = b.player;
    let max = b.soldiers[p].info().health;
    if b.soldiers[p].alive && b.soldiers[p].health < max * 0.6 {
        b.soldiers[p].health = max;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BattleConfig;
    use crate::battle::Event;
    use crate::soldier::{AttackDir, Controls};

    #[test]
    fn the_dummy_stands_in_reach_and_the_partner_fights_when_woken() {
        let mut b = Battle::new(BattleConfig {
            army_size: 8,
            seed: 3,
            ..BattleConfig::default()
        });
        let g = prepare(&mut b, Class::Knight);
        let alive = b.soldiers.iter().filter(|s| s.alive).count();
        assert_eq!(alive, 3, "only the player, the dummy and the partner");
        let d = b.soldiers[g.dummy].pos - b.player().pos;
        assert!(d.length() < 4.0, "the dummy is {:.1} m away", d.length());

        // Walk up to the dummy and strike it.
        let mut hits = 0;
        for k in 0..400 {
            let to = b.soldiers[g.dummy].pos - b.player().pos;
            let yaw = f32::atan2(-to.x, -to.z);
            b.player_controls = Controls {
                yaw,
                movement: if to.length() > 1.15 {
                    glam::Vec2::Y
                } else {
                    glam::Vec2::ZERO
                },
                attack: k % 50 < 30,
                attack_dir: Some(AttackDir::Right),
                ..Controls::default()
            };
            b.tick();
            keep(&mut b, &g);
            for e in b.events.drain(..) {
                if let Event::Hit {
                    attacker, victim, ..
                } = e
                    && attacker == b.player
                    && victim == g.dummy
                {
                    hits += 1;
                }
            }
        }
        assert!(hits >= 2, "{hits} blows landed on the dummy");
        assert!(b.soldiers[g.dummy].alive, "the dummy is kept standing");

        // The partner comes for the player once woken.
        wake_partner(&mut b, &g);
        let mut attacked = false;
        for _ in 0..900 {
            b.player_controls = Controls::default();
            b.tick();
            keep(&mut b, &g);
            attacked |= b.soldiers[g.partner].action.attacking().is_some();
        }
        assert!(attacked, "the partner attacks");
        assert!(b.player().alive, "the player is kept alive");
        assert!(b.winner.is_none());
    }
}
