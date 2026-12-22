//! Tallies AI fights: duels by skill and for every pair of weapons, team battles and
//! free-for-alls with mixed arms. Run with --release:
//! cargo run --release -p crusader-melee --example bouts [duels|battles]
use crusader_melee::*;
use glam::Vec3;

/// The blades; bows and crossbows are tried in armies.rs.
fn melee() -> usize {
    KITS.iter().take_while(|k| k.shoots.is_none()).count()
}

struct Tally {
    first: f32,
    seconds: f32,
    n: [f32; 7],
}

fn fight(kits: [usize; 2], skill: [f32; 2], minutes: f32) -> Tally {
    let mut t = Tally {
        first: 0.0,
        seconds: 0.0,
        n: [0.0; 7],
    };
    let (mut kills, rounds) = ([0.0f32; 2], 4);
    for seed in 0..rounds {
        let f = |team: usize, z: f32, yaw: f32| {
            let mind = Mind::new(Mode::Spars, skill[team], 3 + team as u32 + seed * 17);
            Fighter::new(KITS[kits[team]], team, Vec3::Z * z, yaw, mind)
        };
        let mut ring = Ring::new(
            vec![f(0, 2.0, 0.0), f(1, -2.0, std::f32::consts::PI)],
            Tuning::default(),
        );
        for _ in 0..(minutes * 60.0 / TICK) as usize / rounds as usize {
            ring.tick();
            for e in ring.events.drain(..) {
                let k = match e {
                    Event::Hit { .. } => 0,
                    Event::Block { .. } => 1,
                    Event::Parry { .. } => 2,
                    Event::Clash { .. } => 3,
                    Event::Kick { .. } => 4,
                    Event::GuardBroken { .. } => 5,
                    Event::Charged { .. } => 6,
                    Event::Death { by, .. } => {
                        kills[by] += 1.0;
                        continue;
                    }
                    _ => continue,
                };
                t.n[k] += 1.0;
            }
        }
    }
    let bouts = (kills[0] + kills[1]).max(1.0);
    t.n = t.n.map(|x| x / bouts);
    t.first = kills[0] / bouts * 100.0;
    t.seconds = minutes * 60.0 / bouts;
    t
}

/// Battles of mixed arms until one side stands; `teams` 0 means everyone for himself.
fn battles(size: usize, teams: usize, rounds: u32) {
    let kits = melee();
    let mut kills = vec![0.0f32; kits];
    let mut deaths = vec![0.0f32; kits];
    let (mut wins, mut seconds, mut undecided, mut quiet, mut worst) = ([0; 2], 0.0, 0, 0.0f32, 0);
    let (mut beset, mut mobbed) = (0.0f32, 0.0f32);
    for round in 0..rounds {
        let n = if teams == 0 { size } else { size * 2 };
        let fighters = (0..n)
            .map(|k| {
                // Both sides carry the same arms.
                let kit = if teams == 0 {
                    k + round as usize
                } else {
                    k / 2 + round as usize * 5
                };
                let team = if teams == 0 { k } else { k % 2 };
                let mind = Mind::new(Mode::Spars, 0.6, 1 + k as u32 + round * 101);
                let (at, yaw) = if teams == 0 {
                    let a = k as f32 / n as f32 * std::f32::consts::TAU;
                    (Vec3::new(a.sin(), 0.0, a.cos()) * 6.0, a)
                } else {
                    let side = if team == 0 { 1.0 } else { -1.0 };
                    let x = ((k / 2) as f32 - (size - 1) as f32 * 0.5) * 1.6;
                    (
                        Vec3::new(x, 0.0, 4.0 * side),
                        if team == 0 { 0.0 } else { std::f32::consts::PI },
                    )
                };
                Fighter::new(KITS[kit % kits], team, at, yaw, mind)
            })
            .collect();
        let mut ring = Ring::new(fighters, Tuning::default());
        ring.revive = None;
        ring.half = 14.0;
        let name = |ring: &Ring, i: usize| {
            KITS.iter()
                .position(|k| k.name == ring.fighters[i].kit.name)
                .unwrap_or(0)
        };
        let (mut last, mut longest) = (0.0, 0.0f32);
        while ring.winner().is_none()
            && ring.time < 240.0
            && ring.fighters.iter().any(|f| f.alive())
        {
            ring.tick();
            for j in 0..ring.fighters.len() {
                let at_once = ring
                    .fighters
                    .iter()
                    .filter(|f| {
                        f.alive()
                            && f.target == Some(j)
                            && matches!(f.act, Act::Wind { .. } | Act::Cut(_))
                    })
                    .count();
                worst = worst.max(at_once);
                beset += f32::from(at_once > 0);
                mobbed += f32::from(at_once > 2);
            }
            for e in std::mem::take(&mut ring.events) {
                match e {
                    Event::Death { who, by } => {
                        kills[name(&ring, by)] += 1.0;
                        deaths[name(&ring, who)] += 1.0;
                    }
                    Event::Swing { .. } => {
                        longest = longest.max(ring.time - last);
                        last = ring.time;
                    }
                    _ => {}
                }
            }
        }
        match ring.winner() {
            Some(t) if teams != 0 => wins[t] += 1,
            Some(_) => {}
            None => undecided += 1,
        }
        seconds += ring.time;
        quiet = quiet.max(longest);
    }
    let what = if teams == 0 {
        format!("{size} for themselves")
    } else {
        format!("{size} v {size}")
    };
    println!(
        "\n{what}: {rounds} battles, {:.0} s each, {undecided} undecided, longest lull {quiet:.0} s, at most {worst} striking at one man ({:.1}% of the time more than two){}",
        seconds / rounds as f32,
        mobbed / beset.max(1.0) * 100.0,
        if teams == 0 {
            String::new()
        } else {
            format!(", sides {} : {}", wins[0], wins[1])
        }
    );
    let mut order: Vec<usize> = (0..kits).collect();
    order.sort_by(|&a, &b| {
        (kills[b] / deaths[b].max(1.0)).total_cmp(&(kills[a] / deaths[a].max(1.0)))
    });
    for k in order {
        print!("  {} {:.2}", KITS[k].name, kills[k] / deaths[k].max(1.0));
    }
    println!();
}

fn main() {
    let what = std::env::args().nth(1).unwrap_or_default();
    if what != "duels" {
        println!("kills for each death, by weapon");
        battles(3, 2, 200);
        battles(8, 2, 120);
        battles(8, 0, 150);
    }
    if what == "battles" {
        return;
    }
    println!();
    println!("skill       hits blocks parries clashes kicks broken charged  secs | first wins");
    for s in [[0.2, 0.2], [0.5, 0.5], [0.9, 0.9], [0.7, 0.4], [0.9, 0.3]] {
        let t = fight([0, 0], s, 20.0);
        print!("{:.1} v {:.1} ", s[0], s[1]);
        for n in t.n {
            print!("{n:7.1}");
        }
        println!("{:7.1} | {:.0}%", t.seconds, t.first);
    }
    for skill in [0.4, 0.8] {
        println!("\nskill {skill}: row beats column, %");
        print!("{:17}", "");
        for k in KITS.iter().take(melee()) {
            print!(
                "{:>6}",
                k.name.split(' ').map(|w| &w[..1]).collect::<String>()
            );
        }
        println!("   all");
        let mut table = vec![vec![50.0f32; melee()]; melee()];
        for a in 0..melee() {
            for b in 0..a {
                let t = fight([a, b], [skill; 2], 16.0);
                table[a][b] = t.first;
                table[b][a] = 100.0 - t.first;
            }
        }
        for (a, row) in table.iter().enumerate() {
            print!("{:17}", KITS[a].name);
            for x in row {
                print!("{x:>6.0}");
            }
            println!(
                "{:>6.0}",
                (row.iter().sum::<f32>() - 50.0) / (melee() - 1) as f32
            );
        }
    }
}
