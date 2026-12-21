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
            watched = (0..b.soldiers.len()).find(|&i| {
                b.soldiers[i].alive && b.brains[i].objective == k && !b.soldiers[i].is_player
            });
        }
        if let Some(i) = watched {
            let s = &b.soldiers[i];
            if !s.alive {
                println!("died");
                watched = None;
                continue;
            }
            if t % 60 == 0 {
                let p = b.points[k].pos;
                let d = Vec2::new(s.pos.x - p.x, s.pos.z - p.z).length();
                let dir = b
                    .nav
                    .direction(b.points[k].field, Vec2::new(s.pos.x, s.pos.z));
                let walk = b.nav.is_walkable(Vec2::new(s.pos.x, s.pos.z));
                println!(
                    "t {:>3}s pos ({:.0},{:.1},{:.0}) dist {:.1} vel {:.1} target {:?} move {:?} navdir {:?} walkable {walk} action {:?}",
                    t / 60,
                    s.pos.x,
                    s.pos.y,
                    s.pos.z,
                    d,
                    Vec2::new(s.vel.x, s.vel.z).length(),
                    b.brains[i].target,
                    s.controls.movement,
                    dir,
                    s.action
                );
            }
        }
    }
}
