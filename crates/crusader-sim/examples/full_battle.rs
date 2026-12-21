//! Fights a whole battle headless and reports its course minute by minute:
//! `cargo run --release -p crusader-sim --example full_battle -- [map] [army]`.

use crusader_sim::battle::{Event, TICK};
use crusader_sim::maps::MapId;
use crusader_sim::{Battle, BattleConfig};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let map = match args.get(1).map(String::as_str) {
        Some("arsuf") => MapId::Arsuf,
        Some("acre") => MapId::Acre,
        Some("montgisard") => MapId::Montgisard,
        Some("kerak") => MapId::Kerak,
        Some("jerusalem") => MapId::Jerusalem,
        _ => MapId::Hattin,
    };
    let army = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(48);
    let mut b = Battle::new(BattleConfig {
        map,
        army_size: army,
        seed: 21,
        ..BattleConfig::default()
    });
    b.autopilot = true;
    let camp = b.points.len();
    let class = b.player_class;
    b.spawn_player(class, camp);
    let (mut deaths, mut captures) = (0, 0);
    let start = std::time::Instant::now();
    let mut minute = 0;
    while b.winner.is_none() && b.time < 40.0 * 60.0 {
        b.tick();
        for e in b.events.drain(..) {
            match e {
                Event::Death { .. } => deaths += 1,
                Event::Captured { .. } => captures += 1,
                _ => {}
            }
        }
        if !b.player().alive && b.player().respawn_at < b.time {
            let class = b.player_class;
            b.spawn_player(class, camp);
        }
        if b.time >= (minute + 1) as f32 * 60.0 {
            minute += 1;
            let held: Vec<String> = b
                .points
                .iter()
                .map(|p| {
                    format!(
                        "{:?}",
                        p.owner.map(|t| t.name().chars().next().unwrap_or('?'))
                    )
                })
                .collect();
            println!(
                "{minute:2} min: tickets {:?}, {deaths} dead, {captures} captures, banners {}",
                b.tickets,
                held.join(" ")
            );
            let mut wanted = vec![0; b.points.len() + 1];
            for (i, s) in b.soldiers.iter().enumerate() {
                if s.alive {
                    wanted[b.brains[i].objective.min(b.points.len())] += 1;
                }
            }
            let nearest: Vec<String> = b
                .points
                .iter()
                .map(|p| {
                    format!(
                        "{:.0}",
                        b.soldiers
                            .iter()
                            .filter(|s| s.alive)
                            .map(|s| (s.pos - p.pos).length())
                            .fold(f32::MAX, f32::min)
                    )
                })
                .collect();
            println!(
                "        objectives {wanted:?}, nearest soldier {}",
                nearest.join(" ")
            );
        }
    }
    println!(
        "{:?} won after {:.1} min ({:.0} s to simulate), player {} kills {} deaths",
        b.winner,
        b.time / 60.0,
        start.elapsed().as_secs_f32(),
        b.player().kills,
        b.player().deaths
    );
    let _ = TICK;
}
