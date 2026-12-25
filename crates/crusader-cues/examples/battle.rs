//! Poses everyone in a real battle of bots tick by tick, as the games draw them, and says how much
//! their arms tremble while they do what: `cargo run --release -p crusader-cues --example battle`.

use crusader_cues::{Stand, cue, jolts};
use crusader_melee::puppet::{Puppet, Show};
use crusader_melee::solid::figure;
use crusader_sim::battle::TICK;
use crusader_sim::{Battle, BattleConfig};
use glam::Vec3;
use std::collections::BTreeMap;

/// What was seen of men doing one thing: how much they trembled and who, and in how many ticks
/// something was deeper in something than 2 cm.
#[derive(Default)]
struct Seen {
    all: Vec<(f32, String)>,
    deep: usize,
}

fn name(s: &Show) -> &'static str {
    match s {
        Show::Idle => "idle",
        Show::Wind(_) => "wind",
        Show::Strike(_) => "strike",
        Show::Recover { .. } => "recover",
        Show::Guard { .. } => "guard",
        Show::Kick { .. } => "kick",
        Show::Stagger { .. } => "stagger",
        Show::Down { .. } => "down",
        Show::Aim { .. } => "aim",
        Show::Reload { .. } => "reload",
        Show::Couched { .. } => "couched",
        Show::Dead { .. } => "dead",
    }
}

fn main() {
    let mut b = Battle::new(BattleConfig {
        army_size: 24,
        seed: 7,
        ..BattleConfig::default()
    });
    b.autopilot = true;
    b.soldiers.at_mut(b.player).role.is_player = false;
    let class = b.player_class;
    b.spawn_player(class, b.points.len());
    let mut men: BTreeMap<usize, (Puppet, Vec<[Vec3; 4]>)> = BTreeMap::new();
    let mut seen: BTreeMap<&str, Seen> = BTreeMap::new();
    for tick in 0..(180.0 / TICK) as usize {
        b.tick();
        let events = std::mem::take(&mut b.events);
        if (tick as f32) * TICK < 60.0 {
            continue;
        }
        for e in &events {
            for (i, way) in jolts(&b, e) {
                if let Some((p, _)) = men.get_mut(&i) {
                    p.jolt(way);
                }
            }
        }
        for i in 0..b.soldiers.len() {
            let s = b.soldiers.at(i);
            if !s.vitals.alive {
                men.remove(&i);
                continue;
            }
            let at = Stand {
                pos: s.motion.pos,
                yaw: s.motion.yaw,
                pitch: s.motion.pitch,
            };
            let c = cue(b.soldiers.at(i), at, 0.0);
            let both = s.melee().two_handed;
            let (p, past) = men.entry(i).or_default();
            p.stand(&c, TICK);
            let j = &p.body.joints;
            let back = p.body.frames.trunk.inverse();
            past.push(
                [j.elbow[0], j.wrist[0], j.elbow[1], j.wrist[1]].map(|v| back * (v - j.chest)),
            );
            if past.len() > 5 {
                past.remove(0);
            }
            let Seen { all, deep } = seen.entry(name(&c.show)).or_default();
            if let [a, b, c, d, e] = &past[..] {
                let most = (0..4)
                    .map(|k| (a[k] - b[k] * 4.0 + c[k] * 6.0 - d[k] * 4.0 + e[k]).length() / 0.016)
                    .fold(0.0, f32::max);
                all.push((most, format!("{:?} {tick}", s.role.info().class)));
            }
            if c.ranged.is_none() {
                let f = figure(&p.body, c.length, c.butt, c.across, both, c.shield);
                *deep += usize::from(f.worst().is_some_and(|t| t.deep > 0.02));
            }
        }
    }
    println!("tremble in mm: mean, 99 of 100, 999 of 1000, most; deeper than 2 cm in % of ticks");
    for (what, Seen { mut all, deep }) in seen {
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let n = all.len();
        let at = |q: f32| all[((n as f32 * q) as usize).min(n - 1)].0;
        println!(
            "{what:>8} {n:7}: {:5.2} {:5.1} {:5.1} {:5.1} ({}); {:.2} %",
            all.iter().map(|a| a.0).sum::<f32>() / n as f32,
            at(0.99),
            at(0.999),
            all[n - 1].0,
            all[n - 1].1,
            100.0 * deep as f32 / n as f32
        );
    }
}
