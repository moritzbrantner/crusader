//! Army against army, over and over: who wins, how long it lasts, what each weapon does and
//! what the archers are worth. cargo run --release -p crusader-melee --example armies
use crusader_melee::army::{HOSTS, Man, battle, kit_named};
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
    /// Riders apart: how many, killed by them, fallen, and horses lost.
    riders: [f32; 4],
    lances: f32,
    trampled: f32,
    braced: f32,
}

fn run(arms: [Vec<Man>; 2], rounds: u32) -> Sum {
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
        riders: [0.0; 4],
        lances: 0.0,
        trampled: 0.0,
        braced: 0.0,
    };
    for seed in 0..rounds {
        let mut ring = battle([&arms[0], &arms[1]], [0.6; 2], seed);
        // As they set out: a lancer out of the saddle carries a sword.
        let kits: Vec<usize> = ring
            .fighters
            .iter()
            .map(|f| kit_named(f.kit.name))
            .collect();
        let rode: Vec<bool> = ring.fighters.iter().map(|f| f.rides()).collect();
        for (i, &k) in kits.iter().enumerate() {
            if rode[i] {
                s.riders[0] += 1.0;
            } else {
                s.men[k] += 1.0;
            }
        }
        let begun = Instant::now();
        let (mut ticks, mut blood) = (0, None);
        while ring.winner().is_none() && ring.time < 300.0 {
            ring.tick();
            ticks += 1;
            for e in std::mem::take(&mut ring.events) {
                match e {
                    Event::Death { who, by } => {
                        if rode[by] {
                            s.riders[1] += 1.0;
                        } else {
                            s.kills[kits[by]] += 1.0;
                        }
                        if rode[who] {
                            s.riders[2] += 1.0;
                        } else {
                            s.deaths[kits[who]] += 1.0;
                        }
                    }
                    Event::Shot { .. } => s.shots += 1.0,
                    Event::HorseDown { .. } => s.riders[3] += 1.0,
                    Event::Lance { .. } => s.lances += 1.0,
                    Event::Trampled { .. } => s.trampled += 1.0,
                    Event::Braced { .. } => s.braced += 1.0,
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

fn tell(what: &str, s: &Sum, arms: bool) -> String {
    let mut out = String::new();
    let n = s.wins[0] + s.wins[1];
    out += &format!(
        "{what:38} {:3.0}% : {:3.0}%  {:4.0} s, blades meet after {:2.0} s, {:4.1} left standing, {} undecided, {:4.0} us a tick\n",
        s.wins[0] / n.max(1.0) * 100.0,
        s.wins[1] / n.max(1.0) * 100.0,
        s.seconds,
        s.first,
        s.left,
        s.undecided,
        s.cost,
    );
    if s.shots > 0.0 {
        out += &format!(
            "{:38} of every 100 arrows {:.0} hit a man ({:.0} of them a friend) and {:.0} stop in a shield\n",
            "",
            s.struck / s.shots * 100.0,
            s.friends / s.shots * 100.0,
            s.shielded / s.shots * 100.0
        );
    }
    if s.riders[0] > 0.0 {
        let each = |x: f32| x / s.riders[0];
        out += &format!(
            "  each rider: {:.2} kills, {:.0}% fall, {:.0}% lose the horse, {:.1} lances home, {:.1} men ridden down, {:.1} spears run onto\n",
            each(s.riders[1]),
            each(s.riders[2]) * 100.0,
            each(s.riders[3]) * 100.0,
            each(s.lances),
            each(s.trampled),
            each(s.braced)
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
        out += &format!("  kills a man: {}\n", list.join(", "));
    }
    out
}

type Fight = (String, [Vec<Man>; 2], u32, bool);

fn main() {
    let only = std::env::args().nth(1);
    let part = |name: &str| only.as_deref().is_none_or(|o| o == name);
    let [cross, moon] = &HOSTS;
    let men = |k: &str, n: usize, rides: bool| {
        let kit = kit_named(k);
        vec![Man { kit, rides }; n]
    };
    let mut fights: Vec<Fight> = vec![];
    if part("armies") {
        // A second word gives a share of the battles, for a quick look.
        let share = std::env::args()
            .nth(2)
            .and_then(|s| s.parse().ok())
            .unwrap_or(1.0f32);
        for (n, rounds) in [(20, 80), (40, 60), (60, 20)] {
            let rounds = (rounds as f32 * share).ceil() as u32;
            for riders in [0.0, 0.2] {
                let what = format!("Crusaders v Saracens, {n}, {:.0}% ride", riders * 100.0);
                let sides = [cross.arms(n, 0.25, riders), moon.arms(n, 0.25, riders)];
                fights.push((what, sides, rounds, true));
            }
        }
    }
    if part("horse") {
        for host in &HOSTS {
            for share in [0.2, 0.4] {
                let what = format!("{}: {:.0}% ride v none", host.name, share * 100.0);
                let sides = [host.arms(20, 0.0, share), host.arms(20, 0.0, 0.0)];
                fights.push((what, sides, 40, false));
            }
        }
        for k in ["Lance", "Sabre", "Mace and shield", "Bow"] {
            for foe in [
                "Sword and shield",
                "Spear",
                "Spear and shield",
                "Great sword",
                "Bow",
            ] {
                let what = format!("10 mounted {k} v 20 {foe}");
                let sides = [men(k, 10, true), men(foe, 20, false)];
                fights.push((what, sides, 20, false));
            }
        }
        for foe in ["Sabre", "Bow"] {
            let what = format!("10 Lance v 10 {foe}, all mounted");
            let sides = [men("Lance", 10, true), men(foe, 10, true)];
            fights.push((what, sides, 20, false));
        }
    }
    if part("archers") {
        for host in &HOSTS {
            for share in [0.25, 0.5, 0.75, 1.0] {
                let what = format!("{}: {:.0}% archers v none", host.name, share * 100.0);
                let sides = [host.arms(20, share, 0.0), host.arms(20, 0.0, 0.0)];
                fights.push((what, sides, 30, false));
            }
        }
        for (a, b) in [
            ("Bow", "Crossbow"),
            ("Bow", "Sword and shield"),
            ("Bow", "Great sword"),
            ("Crossbow", "Sword and shield"),
            ("Crossbow", "Great sword"),
        ] {
            let sides = [men(a, 20, false), men(b, 20, false)];
            fights.push((format!("20 {a} v 20 {b}"), sides, 20, false));
        }
    }
    // Every core fights one; the answers come in order.
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::Mutex::new(vec![None; fights.len()]);
    std::thread::scope(|s| {
        for _ in 0..cores {
            s.spawn(|| {
                loop {
                    let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((what, sides, rounds, arms)) = fights.get(k) else {
                        return;
                    };
                    let told = tell(what, &run(sides.clone(), *rounds), *arms);
                    done.lock().unwrap()[k] = Some(told);
                }
            });
        }
    });
    for told in done.into_inner().unwrap().into_iter().flatten() {
        print!("{told}");
    }
}
