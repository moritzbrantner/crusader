//! Follows one soldier making for banner `k` and prints where it goes and what it wants.
use crusader_sim::maps::MapId;
use crusader_sim::{Battle, BattleConfig};
use glam::Vec2;

fn main() {
    let k: usize = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(1);
    let mut b = Battle::new(BattleConfig {
        map: MapId::Hattin,
        army_size: 24,
        seed: 21,
        ..BattleConfig::default()
    });
    let mut watched: Option<usize> = None;
    for t in 0..(90.0 * 60.0) as usize {
        b.tick();
        b.events.clear();
        if watched.is_none() {
            watched = b
                .soldiers
                .iter()
                .position(|s| s.vitals.alive && s.brain.objective == k && !s.role.is_player);
        }
        if let Some(i) = watched {
            let s = b.soldiers.at(i);
            let pos = s.motion.pos;
            if !s.vitals.alive {
                println!("died");
                watched = None;
                continue;
            }
            if t % 60 == 0 {
                let p = b.points[k].pos;
                let d = Vec2::new(pos.x - p.x, pos.z - p.z).length();
                let dir = b.nav.direction(b.points[k].field, Vec2::new(pos.x, pos.z));
                let walk = b.nav.is_walkable(Vec2::new(pos.x, pos.z));
                println!(
                    "t {:>3}s pos ({:.0},{:.1},{:.0}) dist {:.1} vel {:.1} target {:?} move {:?} navdir {:?} walkable {walk} action {:?}",
                    t / 60,
                    pos.x,
                    pos.y,
                    pos.z,
                    d,
                    Vec2::new(s.motion.vel.x, s.motion.vel.z).length(),
                    s.brain.target,
                    s.controls.movement,
                    dir,
                    s.hands.action
                );
            }
        }
    }
}
