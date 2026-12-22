//! Tallies AI bouts, by skill and for every pair of weapons:
//! cargo run -p crusader-melee --example bouts
use crusader_melee::*;
use glam::Vec3;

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

fn main() {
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
        println!("\nskill {skill}: row beats column, % (seconds a bout)");
        print!("{:17}", "");
        for k in KITS {
            print!("{:>17}", k.name);
        }
        println!("     all");
        for a in 0..KITS.len() {
            print!("{:17}", KITS[a].name);
            let mut sum = 0.0;
            for b in 0..KITS.len() {
                let t = fight([a, b], [skill; 2], 16.0);
                print!("{:>10.0} ({:>3.0})", t.first, t.seconds);
                if a != b {
                    sum += t.first;
                }
            }
            println!("{:>8.0}", sum / (KITS.len() - 1) as f32);
        }
    }
}
