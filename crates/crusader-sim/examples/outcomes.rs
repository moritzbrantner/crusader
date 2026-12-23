//! Fights many battles and sums up how they go, to compare builds whose battles differ:
//! `cargo run --release -p crusader-sim --example outcomes -- [army] [minutes] [seeds] [threads]`.
//! Every map is fought once a seed, by bots only, until it is won or the minutes are over.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

use crusader_sim::battle::TICK;
use crusader_sim::maps::MapId;
use crusader_sim::{Battle, BattleConfig, Team};

struct Outcome {
    map: MapId,
    winner: Option<Team>,
    minutes: f64,
    deaths: f64,
    captures: f64,
    /// The Crusaders' share of the tickets both sides lost.
    lost: f64,
}

fn fight(map: MapId, army_size: usize, minutes: usize, seed: u64) -> Outcome {
    let mut b = Battle::new(BattleConfig {
        map,
        army_size,
        seed,
        ..BattleConfig::default()
    });
    b.autopilot = true;
    // Nobody is a person here: the first soldier fights as one of the bots.
    b.soldiers.at_mut(b.player).role.is_player = false;
    let class = b.player_class;
    b.spawn_player(class, b.points.len());
    for _ in 0..(minutes as f32 * 60.0 / TICK) as usize {
        b.tick();
        b.events.clear();
        if b.winner.is_some() {
            break;
        }
    }
    let lost = |t: usize| f64::from(b.start_tickets[t] - b.tickets[t]);
    Outcome {
        map,
        winner: b.winner,
        minutes: f64::from(b.time) / 60.0,
        deaths: b.stats.iter().map(|s| f64::from(s.deaths)).sum(),
        captures: b.stats.iter().map(|s| f64::from(s.captures)).sum(),
        lost: lost(0) / (lost(0) + lost(1)).max(1.0),
    }
}

/// The mean and its standard error.
fn mean(of: &[&Outcome], f: impl Fn(&Outcome) -> f64) -> String {
    let n = of.len() as f64;
    let m = of.iter().map(|o| f(o)).sum::<f64>() / n;
    let var = of.iter().map(|o| (f(o) - m).powi(2)).sum::<f64>() / (n - 1.0).max(1.0);
    format!("{m:.2} ± {:.2}", (var / n).sqrt())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let number = |k: usize, or: usize| args.get(k).and_then(|a| a.parse().ok()).unwrap_or(or);
    let (army, minutes, seeds, threads) =
        (number(1, 24), number(2, 31), number(3, 8), number(4, 4));
    let next = AtomicUsize::new(0);
    let (send, receive) = mpsc::channel();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let (send, next) = (send.clone(), &next);
            scope.spawn(move || {
                loop {
                    let k = next.fetch_add(1, Ordering::Relaxed);
                    if k >= seeds * MapId::ALL.len() {
                        break;
                    }
                    let map = MapId::ALL[k % MapId::ALL.len()];
                    let seed = 100 + (k / MapId::ALL.len()) as u64;
                    send.send(fight(map, army, minutes, seed)).unwrap();
                }
            });
        }
    });
    drop(send);
    let all: Vec<Outcome> = receive.iter().collect();
    let report = |name: String, of: Vec<&Outcome>| {
        let won = |t| of.iter().filter(|o| o.winner == Some(t)).count();
        println!(
            "{name:<11} won {:>2} : {:<2} | minutes {} | deaths {} | captures {} | crusader losses {}",
            won(Team::Crusaders),
            won(Team::Saracens),
            mean(&of, |o| o.minutes),
            mean(&of, |o| o.deaths),
            mean(&of, |o| o.captures),
            mean(&of, |o| o.lost),
        );
    };
    for map in MapId::ALL {
        report(
            format!("{map:?}"),
            all.iter().filter(|o| o.map == map).collect(),
        );
    }
    report("all".into(), all.iter().collect());
}
