//! How well the fighters carry their arms: the share of a fight in which a joint is out of the
//! range of a real one, by weapon and by what they are doing.
//! cargo run --release -p crusader-melee --example poses
use crusader_melee::arm::Strain;
use crusader_melee::*;
use glam::Vec3;
use std::collections::BTreeMap;

const WHAT: [&str; 8] = [
    "overstretched",
    "folded",
    "forearm twist",
    "wrist",
    "behind back",
    "across chest",
    "in the trunk",
    "hand off grip",
];

fn faults(s: &Strain, off: f32) -> [bool; 8] {
    [
        s.stretch > 0.985,
        s.flex > 140.0,
        s.twist.abs() > 95.0,
        s.wrist > 45.0,
        s.behind > 50.0,
        s.across > 45.0,
        s.inside > 0.025,
        off > 0.02,
    ]
}

fn main() {
    let mut by: BTreeMap<String, ([f32; 8], f32, f32)> = BTreeMap::new();
    let mut quick: Vec<f32> = vec![];
    for (k, kit) in KITS.iter().enumerate() {
        if kit.lance {
            continue;
        }
        for seed in 0..6 {
            let man = |kit: Kit, team: usize, z: f32, yaw: f32| {
                let mind = Mind::new(Mode::Spars, 0.6, seed * 31 + team as u32 + 1);
                Fighter::new(kit, team, Vec3::new(0.0, 0.0, z), yaw, mind)
            };
            let foe = KITS[(k + 3 * seed as usize + 1) % 13];
            let men = vec![
                man(*kit, 0, 1.4, 0.0),
                man(foe, 1, -1.4, std::f32::consts::PI),
            ];
            let mut ring = Ring::new(men, Tuning::default());
            ring.revive = Some(0.1);
            let mut last = [Vec3::ZERO; 2];
            for t in 0..(25.0 / TICK) as usize {
                ring.tick();
                let f = &ring.fighters[0];
                if !f.alive() || f.bow_out {
                    continue;
                }
                let both = f.kit.shield.is_some() || f.kit.two_handed();
                let s = f.body.strain([true, both]);
                // At ease the arms swing with the stride.
                let easy = matches!(f.act, Act::Ready);
                let off = f.arms[0].distance(f.body.joints.hand[0]) * f32::from(!easy);
                let act = match f.act {
                    Act::Ready => "ready",
                    Act::Wind { thrust: true, .. } => "wind thrust",
                    Act::Wind { .. } => "wind slash",
                    Act::Cut(c) if c.thrust => "thrust",
                    Act::Cut(_) => "slash",
                    Act::Guard { .. } => "guard",
                    Act::Recover { .. } => "recover",
                    _ => "other",
                };
                let turn = f.turn().inverse();
                for (side, s) in s.iter().enumerate() {
                    let elbow = turn * (f.body.joints.elbow[side] - f.pos);
                    if t > 0 && side == 0 {
                        quick.push(elbow.distance(last[side]) / TICK);
                    }
                    last[side] = elbow;
                    let bad = faults(s, if side == 0 { off } else { 0.0 });
                    let hand = ["right", "left"][side];
                    if std::env::args()
                        .nth(1)
                        .is_some_and(|a| a == format!("{act} {hand}"))
                        && t % 23 == 0
                        && bad.iter().any(|b| *b)
                    {
                        println!(
                            "{:18} hand {:5.2} blade {:5.2} side {:5.2} off {off:.2} {s:.2?}",
                            kit.name, f.hand, f.blade, f.side
                        );
                    }
                    for key in [
                        format!("1 {hand}"),
                        format!("2 {act}, {hand}"),
                        format!("3 {}, {hand}", kit.name),
                    ] {
                        let e = by.entry(key).or_default();
                        for (n, b) in e.0.iter_mut().zip(bad) {
                            *n += f32::from(b);
                        }
                        e.1 += f32::from(bad.iter().any(|b| *b));
                        e.2 += 1.0;
                    }
                }
            }
        }
    }
    println!("{:32} any   {}", "", WHAT.join("  "));
    for (key, (n, any, all)) in by {
        let share = |x: f32| x / all * 100.0;
        let list: Vec<String> = n
            .iter()
            .zip(WHAT)
            .map(|(x, w)| format!("{:>w$.1}", share(*x), w = w.len()))
            .collect();
        println!("{:30} {:5.1}  {}", &key[2..], share(any), list.join("  "));
    }
    quick.sort_by(f32::total_cmp);
    let at = |q: f32| quick[(quick.len() as f32 * q) as usize];
    println!(
        "elbow speed: median {:.1}, 95% {:.1}, 99.9% {:.1} m/s",
        at(0.5),
        at(0.95),
        at(0.999)
    );
}
