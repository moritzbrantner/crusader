//! Poses everyone in a real battle of bots tick by tick, as the games draw them, and says how much
//! their arms tremble while they do what: `cargo run --release -p crusader-cues --example battle`.

use crusader_cues::crowd::Crowd;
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
#[allow(clippy::type_complexity)]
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
    let mut about = Crowd::default();
    let near = |a: Vec3, b: Vec3| a.distance_squared(b) < 9.0;
    let mut beside: BTreeMap<&str, usize> = BTreeMap::new();
    let mut through: BTreeMap<(&str, &str, &str, &str), (usize, f32)> = BTreeMap::new();
    let mut apart = [[0usize; 16]; 2];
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
        let mut crowd = vec![];
        about.turn();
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
            about.beset(i, s.role.team, &c, &mut p.body);
            p.stand(&c, TICK);
            about.stands(i, s.role.team, &c, &p.body);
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
                crowd.push((s.role.team, c.pos, name(&c.show), f.bulk(), f));
            }
        }
        for (k, (team, at, does, _, me)) in crowd.iter().enumerate() {
            if crowd
                .iter()
                .enumerate()
                .any(|(n, o)| n != k && near(*at, o.1))
            {
                *beside.entry(does).or_default() += 1;
            }
            for (n, (side, there, _, bulk, _)) in crowd.iter().enumerate() {
                if n == k || !near(*at, *there) {
                    continue;
                }
                let mut worst: BTreeMap<(&str, &str), f32> = BTreeMap::new();
                me.meets(bulk, 0.0, |t| {
                    let most = worst.entry(t.what).or_default();
                    *most = most.max(t.deep);
                });
                for ((mine, his), deep) in worst.into_iter().filter(|x| x.1 > 0.02) {
                    let whose = if team == side { "friend's" } else { "foe's" };
                    let seen = through.entry((mine, whose, his, *does)).or_default();
                    seen.0 += 1;
                    seen.1 += deep;
                }
            }
            for (o, (_, there, ..)) in crowd.iter().enumerate().take(k) {
                let d = at.distance(*there);
                if o != k && d < 1.6 {
                    apart[usize::from(*team != crowd[o].0)][(d * 10.0) as usize] += 1;
                }
            }
        }
    }
    println!("in another man deeper than 2 cm, % of the ticks somebody is near, and cm on average");
    let mut all: Vec<_> = through.into_iter().collect();
    all.sort_by_key(|x| std::cmp::Reverse(x.1.0));
    for ((mine, whose, his, does), (n, deep)) in all.iter().take(24) {
        let share = 100.0 * *n as f32 / beside[does] as f32;
        println!(
            "  {mine:>7} in {whose:>8} {his:7} as he does {does:8}: {share:5.2} % {:4.1} cm",
            100.0 * deep / *n as f32
        );
    }
    let any = |does: &str| {
        all.iter()
            .filter(|x| x.0.3 == does)
            .map(|x| x.1.0)
            .sum::<usize>()
    };
    for (does, n) in &beside {
        println!(
            "  {does:>8}: {:.1} touches in 100 ticks",
            100.0 * any(does) as f32 / *n as f32
        );
    }
    for (who, n) in ["friends", "foes"].iter().zip(apart) {
        println!("pairs of {who} by distance, decimetres from 0: {n:?}");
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
