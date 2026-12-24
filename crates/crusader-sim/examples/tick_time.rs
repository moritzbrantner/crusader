//! Times the tick and fingerprints the battle, to compare builds:
//! `cargo run --release -p crusader-sim --example tick_time -- [map|all] [army] [ticks] [runs] [demo|human|empty] [threads]`.
//! Without `threads` soldiers move on the pool the game itself uses.
//!
//! The fingerprint covers every host snapshot along the way, so two builds that print the same
//! one fought the same battle to the bit. The player's soldier fights by its own brain, as in a
//! demo; with `human` a person walks it to the first banner and fights there, and with `empty`
//! nobody in the field is a person, as on a host waiting for players.

use std::collections::hash_map::DefaultHasher;
use std::hash::Hasher;
use std::time::Instant;

use crusader_sim::maps::MapId;
use crusader_sim::maths::Exact;
use crusader_sim::soldier::{AttackDir, Controls, Side};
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
    let who = args.get(5).map_or("demo", String::as_str);
    let threads = number(6, 0);
    for map in maps {
        let mut best = f64::MAX;
        let mut prints = Vec::new();
        let mut paces = [0.0; 3];
        for _ in 0..runs {
            let (ms, moved, print) = on(threads, || fight(map, army, ticks, who));
            best = best.min(ms);
            paces = moved;
            prints.push(print);
        }
        assert!(prints.iter().all(|p| *p == prints[0]), "{map:?} diverged");
        let [near, far, striding] = paces;
        println!(
            "{map:?}: {best:.3} ms a tick, near {near:.0} far {far:.0} striding {striding:.0}, {:016x}",
            prints[0]
        );
    }
}

/// Runs `work` on a pool of `threads`, or as it is with none given.
#[cfg(not(target_arch = "wasm32"))]
fn on<R: Send>(threads: usize, work: impl FnOnce() -> R + Send) -> R {
    if threads == 0 {
        return work();
    }
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build();
    pool.expect("a pool of threads").install(work)
}

#[cfg(target_arch = "wasm32")]
fn on<R>(_: usize, work: impl FnOnce() -> R) -> R {
    work()
}

fn fight(map: MapId, army_size: usize, ticks: usize, who: &str) -> (f64, [f64; 3], u64) {
    let human = who == "human";
    let mut b = Battle::new(BattleConfig {
        map,
        army_size,
        seed: 21,
        ..BattleConfig::default()
    });
    b.autopilot = !human;
    b.soldiers.at_mut(b.player).role.is_player = who != "empty";
    let mut hash = DefaultHasher::new();
    let mut spent = 0.0;
    let mut paces = [0.0; 3];
    for tick in 0..ticks {
        if !b.player().vitals.alive && tick % 300 == 0 {
            let class = b.player_class;
            b.spawn_player(class, b.points.len());
        }
        if human {
            let to = b.points[0].pos - b.player().motion.pos;
            b.player_controls = Controls {
                yaw: (-to.x).angle(-to.z),
                movement: if to.length() > 4.0 {
                    Vec2::Y
                } else {
                    Vec2::ZERO
                },
                sprint: true,
                attack: tick % 50 < 30,
                attack_dir: Some(AttackDir::Slash(Side::RIGHT)),
                ..Controls::default()
            };
        }
        let start = Instant::now();
        b.tick();
        spent += start.elapsed().as_secs_f64();
        let p = b.paces();
        for (sum, n) in paces.iter_mut().zip([p.near, p.far_full, p.striding]) {
            *sum += f64::from(n);
        }
        let events = std::mem::take(&mut b.events);
        hash.write(&encode_snapshot(&b, tick as u64, &[], &events));
        if b.winner.is_some() {
            break;
        }
    }
    let ran = (b.time / crusader_sim::battle::TICK).round().max(1.0) as f64;
    let paces = paces.map(|n| n / ran);
    (spent * 1000.0 / ran, paces, hash.finish())
}
