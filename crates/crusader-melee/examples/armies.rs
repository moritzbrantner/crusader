//! Army against army, over and over: who wins, how long it lasts, what each weapon does and
//! what the archers are worth. cargo run --release -p crusader-melee --example armies
use crusader_melee::army::{HOSTS, battle, kit_named};
use crusader_melee::*;
use std::time::Instant;

struct Sum {
    wins: [f32; 2],
    left: f32,
    seconds: f32,
    first: f32,
    kills: Vec<f32>,
    deaths: Vec<f32>,
    men: Vec<f32>,
    shots: f32,
    struck: f32,
    shielded: f32,
    friends: f32,
    undecided: usize,
    cost: f32,
}

fn run(arms: [Vec<usize>; 2], rounds: u32) -> Sum {
    let zero = || vec![0.0; KITS.len()];
    let mut s = Sum {
        wins: [0.0; 2],
        left: 0.0,
        seconds: 0.0,
        first: 0.0,
        kills: zero(),
        deaths: zero(),
        men: zero(),
        shots: 0.0,
        struck: 0.0,
        shielded: 0.0,
        friends: 0.0,
        undecided: 0,
        cost: 0.0,
    };
    for seed in 0..rounds {
        let mut ring = battle([&arms[0], &arms[1]], [0.6; 2], seed);
        let kit = |ring: &Ring, i: usize| kit_named(ring.fighters[i].kit.name);
        for i in 0..ring.fighters.len() {
            s.men[kit(&ring, i)] += 1.0;
        }
        let begun = Instant::now();
        let (mut ticks, mut blood) = (0, None);
        while ring.winner().is_none() && ring.time < 300.0 {
            ring.tick();
            ticks += 1;
            for e in std::mem::take(&mut ring.events) {
                match e {
                    Event::Death { who, by } => {
                        s.kills[kit(&ring, by)] += 1.0;
                        s.deaths[kit(&ring, who)] += 1.0;
                    }
                    Event::Shot { .. } => s.shots += 1.0,
                    Event::Hit { shot, by, who, .. } => {
                        s.struck += f32::from(shot);
                        let own = ring.fighters[by].team == ring.fighters[who].team;
                        s.friends += f32::from(own);
                        if !shot {
                            blood.get_or_insert(ring.time);
                        }
                    }
                    Event::Stuck { on: Some(_), .. } => s.shielded += 1.0,
                    _ => {}
                }
            }
        }
        s.cost += begun.elapsed().as_secs_f32() * 1e6 / ticks as f32 / rounds as f32;
        match ring.winner() {
            Some(t) => {
                s.wins[t] += 1.0;
                s.left += ring.fighters.iter().filter(|f| f.alive()).count() as f32 / rounds as f32;
            }
            None => s.undecided += 1,
        }
        s.seconds += ring.time / rounds as f32;
        s.first += blood.unwrap_or(ring.time) / rounds as f32;
    }
    s
}

fn tell(what: &str, s: &Sum, arms: bool) {
    let n = s.wins[0] + s.wins[1];
    println!(
        "{what:38} {:3.0}% : {:3.0}%  {:4.0} s, blades meet after {:2.0} s, {:4.1} left standing, {} undecided, {:4.0} us a tick",
        s.wins[0] / n.max(1.0) * 100.0,
        s.wins[1] / n.max(1.0) * 100.0,
        s.seconds,
        s.first,
        s.left,
        s.undecided,
        s.cost,
    );
    if s.shots > 0.0 {
        println!(
            "{:38} of every 100 arrows {:.0} hit a man ({:.0} of them a friend) and {:.0} stop in a shield",
            "",
            s.struck / s.shots * 100.0,
            s.friends / s.shots * 100.0,
            s.shielded / s.shots * 100.0
        );
    }
    if arms {
        let mut k: Vec<usize> = (0..KITS.len()).filter(|&k| s.men[k] > 0.0).collect();
        k.sort_by(|&a, &b| (s.kills[b] / s.men[b]).total_cmp(&(s.kills[a] / s.men[a])));
        let list: Vec<String> = k
            .iter()
            .map(|&k| {
                format!(
                    "{} {:.2} ({:.0}% fall)",
                    KITS[k].name,
                    s.kills[k] / s.men[k],
                    s.deaths[k] / s.men[k] * 100.0
                )
            })
            .collect();
        println!("  kills a man: {}", list.join(", "));
    }
}

fn main() {
    let [cross, moon] = &HOSTS;
    for (n, rounds) in [(20, 80), (40, 60), (60, 20)] {
        let s = run([cross.arms(n, 0.25), moon.arms(n, 0.25)], rounds);
        tell(&format!("Crusaders v Saracens, {n} a side"), &s, true);
    }
    println!();
    for host in &HOSTS {
        for share in [0.25, 0.5, 0.75, 1.0] {
            let s = run([host.arms(20, share), host.arms(20, 0.0)], 30);
            tell(
                &format!("{}: {:.0}% archers v none", host.name, share * 100.0),
                &s,
                false,
            );
        }
    }
    println!();
    let one = |k: &str| vec![kit_named(k); 20];
    for (a, b) in [
        ("Bow", "Crossbow"),
        ("Bow", "Sword and shield"),
        ("Bow", "Great sword"),
        ("Crossbow", "Sword and shield"),
        ("Crossbow", "Great sword"),
    ] {
        tell(
            &format!("20 {a} v 20 {b}"),
            &run([one(a), one(b)], 20),
            false,
        );
    }
}
