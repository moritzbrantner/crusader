//! Times the tick and fingerprints the battle, to compare builds:
//! `cargo run --release -p crusader-sim --example tick_time -- [map|all] [army] [ticks] [runs] [human]`.
//!
//! The fingerprint covers every host snapshot along the way, so two builds that print the same
//! one fought the same battle to the bit. With `human` the player's soldier is a person who
//! walks to the first banner and fights there; without it nobody on the field is one.

use std::collections::hash_map::DefaultHasher;
use std::hash::Hasher;
use std::time::Instant;

use crusader_sim::maps::MapId;
use crusader_sim::soldier::{AttackDir, Controls};
use crusader_sim::wire::encode_snapshot;
use crusader_sim::{Battle, BattleConfig};
use glam::Vec2;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let number = |k: usize, or: usize| args.get(k).and_then(|a| a.parse().ok()).unwrap_or(or);
    let maps: Vec<MapId> = match args.get(1).and_then(|s| MapId::named(s)) {
        Some(map) => vec![map],
        None => MapId::ALL.to_vec(),
    };
    let (army, ticks, runs) = (number(2, 200), number(3, 3600), number(4, 3));
    let human = args.get(5).is_some_and(|a| a == "human");
    for map in maps {
        let mut best = f64::MAX;
        let mut prints = Vec::new();
        for _ in 0..runs {
            let (ms, print) = fight(map, army, ticks, human);
            best = best.min(ms);
            prints.push(print);
        }
        assert!(prints.iter().all(|p| *p == prints[0]), "{map:?} diverged");
        println!("{map:?}: {best:.3} ms a tick, {:016x}", prints[0]);
    }
}

fn fight(map: MapId, army_size: usize, ticks: usize, human: bool) -> (f64, u64) {
    let mut b = Battle::new(BattleConfig {
        map,
        army_size,
        seed: 21,
        ..BattleConfig::default()
    });
    b.autopilot = !human;
    let mut hash = DefaultHasher::new();
    let mut spent = 0.0;
    for tick in 0..ticks {
        if !b.player().vitals.alive && tick % 300 == 0 {
            let class = b.player_class;
            b.spawn_player(class, b.points.len());
        }
        if human {
            let to = b.points[0].pos - b.player().motion.pos;
            b.player_controls = Controls {
                yaw: (-to.x).atan2(-to.z),
                movement: if to.length() > 4.0 {
                    Vec2::Y
                } else {
                    Vec2::ZERO
                },
                sprint: true,
                attack: tick % 50 < 30,
                attack_dir: Some(AttackDir::Right),
                ..Controls::default()
            };
        }
        let start = Instant::now();
        b.tick();
        spent += start.elapsed().as_secs_f64();
        let events = std::mem::take(&mut b.events);
        hash.write(&encode_snapshot(&b, tick as u64, &[], &events));
        if b.winner.is_some() {
            break;
        }
    }
    let ran = (b.time / crusader_sim::battle::TICK).round().max(1.0) as f64;
    (spent * 1000.0 / ran, hash.finish())
}
