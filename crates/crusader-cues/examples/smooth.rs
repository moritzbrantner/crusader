//! How much a soldier trembles in every blow: what is left of the way of elbow, wrist and point
//! when the smooth part of it is taken off, and how often a joint turns back on itself.
//!
//! `cargo run --release -p crusader-cues --example smooth -- [Sword]`

use crusader_melee::puppet::{Cue, Puppet, Show};
use crusader_melee::solid::Board;
use crusader_sim::battle::TICK;
use crusader_sim::soldier::*;
use glam::{Quat, Vec3};

const WEAPONS: [(MeleeWeapon, Option<Board>); 6] = [
    (MeleeWeapon::ArmingSword, Some(Board::Kite)),
    (MeleeWeapon::ArmingSword, None),
    (MeleeWeapon::Sabre, Some(Board::Round(0.33))),
    (MeleeWeapon::GreatSword, None),
    (MeleeWeapon::BeardedAxe, None),
    (MeleeWeapon::Spear, Some(Board::Round(0.33))),
];
const PARTS: [&str; 6] = [
    "chest",
    "right elbow",
    "right wrist",
    "point",
    "left elbow",
    "left wrist",
];

fn main() {
    let only = std::env::args().nth(1).unwrap_or_default();
    for (weapon, board) in WEAPONS {
        let stats = melee_stats(weapon);
        if !format!("{weapon:?}").contains(&only) {
            continue;
        }
        println!("{weapon:?} {board:?}: tremble mm (mean of the worst tenth, worst), turns back");
        let haft = stats.haft(false, board.is_some());
        let going = |show, speed: f32| Cue {
            pos: Vec3::ZERO,
            vel: Vec3::NEG_Z * speed,
            yaw: 0.0,
            pitch: 0.0,
            grounded: true,
            hold: crusader_cues::hold(weapon).0,
            length: stats.length,
            butt: stats.butt,
            across: stats.across,
            shield: board,
            ranged: None,
            loaded: true,
            mount: None,
            drill: crusader_cues::drills::drill((weapon, board, false)),
            show,
        };
        let cue = |show| going(show, 0.0);
        rest(weapon, board, &going);
        let sides = (0..12).map(|k| AttackDir::Slash(Side::from_degrees(k as f32 * 30.0)));
        let stabs = [false, true].map(|high| AttackDir::Stab { high });
        for dir in sides.chain(stabs).filter(|d| stats.able(*d, false) == *d) {
            let mut p = Puppet::default();
            for _ in 0..60 {
                p.stand(&cue(Show::Idle), TICK);
            }
            let mut way: Vec<[Vec3; 6]> = vec![];
            let mut when: Vec<(&str, f32)> = vec![];
            let mut off: Vec<(f32, f32)> = vec![];
            for (part, seconds) in [
                ("wind", stats.windup),
                ("hold", 0.4),
                ("strike", stats.swing),
                ("recover", stats.recover),
                ("idle", 0.6),
            ] {
                let n = (seconds / TICK) as usize;
                for t in 0..n {
                    let u = t as f32 / n as f32;
                    p.stand(
                        &cue(match part {
                            "wind" => Show::Wind(blow(dir, BladePhase::Ready(u), haft)),
                            "hold" => Show::Wind(blow(dir, BladePhase::Ready(1.0), haft)),
                            "strike" => Show::Strike(blow(dir, BladePhase::Swing(u), haft)),
                            "recover" => Show::Recover { u },
                            _ => Show::Idle,
                        }),
                        TICK,
                    );
                    way.push(marks(&p, stats.length));
                    when.push((part, u));
                    let b = blow(dir, BladePhase::Swing(u), haft);
                    if part == "strike" && (0.1..1.3).contains(&b.stage) {
                        off.push((
                            p.body.point[0].angle_between(b.blade).to_degrees(),
                            p.body.joints.hand[0].distance(b.hand) * 100.0,
                        ));
                    }
                }
            }
            let name = match dir {
                AttackDir::Slash(s) => format!("{:4.0}°", s.degrees()),
                AttackDir::Stab { high } => if high { "high" } else { "low" }.into(),
            };
            print!("  {name:>5}");
            for (k, _) in PARTS.iter().enumerate() {
                let mut all: Vec<(f32, usize)> = (2..way.len() - 2)
                    .map(|t| (tremble(&way[t - 2..=t + 2], k), t))
                    .collect();
                // Going back on itself within a few frames, by more than a hair.
                let back = (3..way.len() - 3)
                    .filter(|t| {
                        let (a, b) = (way[*t][k] - way[t - 3][k], way[t + 3][k] - way[*t][k]);
                        a.length() > 0.004 && b.length() > 0.004 && a.angle_between(b) > 2.0
                    })
                    .count();
                all.sort_by(|a, b| b.0.total_cmp(&a.0));
                let n = all.len() / 10;
                let mean = all[..n].iter().map(|x| x.0).sum::<f32>() / n as f32;
                let (worst, t) = all[0];
                print!(
                    " | {mean:4.1} {worst:5.1} {:>4}{:.1} {back:2}",
                    &when[t].0[..4],
                    when[t].1
                );
            }
            let mean =
                |f: fn(&(f32, f32)) -> f32| off.iter().map(f).sum::<f32>() / off.len() as f32;
            let most = |f: fn(&(f32, f32)) -> f32| off.iter().map(f).fold(0.0, f32::max);
            print!(
                " | off the blow {:2.0}° {:2.0}° {:2.0} {:2.0} cm",
                mean(|o| o.0),
                most(|o| o.0),
                mean(|o| o.1),
                most(|o| o.1)
            );
            println!();
        }
    }
    println!("columns: {}", PARTS.join(", "));
}

/// Everything he does besides striking: the same measure over each.
fn rest(weapon: MeleeWeapon, board: Option<Board>, cue: &dyn Fn(Show, f32) -> Cue) {
    let _ = (weapon, board);
    let mut all: Vec<(String, Vec<(Show, f32, usize)>)> = vec![];
    for speed in [0.0, 1.4, 3.0, 5.0] {
        all.push((format!("go {speed}"), vec![(Show::Idle, speed, 150)]));
    }
    for k in 0..8 {
        let side = Side::from_degrees(k as f32 * 45.0).vec();
        all.push((
            format!("guard {}", k * 45),
            vec![(Show::Guard { side }, 0.0, 45), (Show::Idle, 0.0, 45)],
        ));
    }
    all.push((
        "kick".into(),
        vec![(Show::Kick { u: 0.5 }, 0.0, 30), (Show::Idle, 0.0, 40)],
    ));
    all.push((
        "reel".into(),
        vec![(Show::Stagger { u: 0.2 }, 0.0, 30), (Show::Idle, 0.0, 40)],
    ));
    for (name, plan) in all {
        let mut p = Puppet::default();
        let first = plan[0].1;
        for _ in 0..90 {
            p.stand(&cue(Show::Idle, first), TICK);
        }
        let mut way = vec![];
        for (show, speed, n) in plan {
            for _ in 0..n {
                p.stand(&cue(show, speed), TICK);
                way.push(marks(&p, melee_stats(weapon).length));
            }
        }
        print!("  {name:>9}");
        for k in 0..PARTS.len() {
            let mut left: Vec<f32> = way.windows(5).map(|x| tremble(x, k)).collect();
            left.sort_by(|a, b| b.total_cmp(a));
            let n = left.len() / 10;
            print!(
                " | {:4.1} {:5.1}",
                left[..n].iter().sum::<f32>() / n as f32,
                left[0]
            );
        }
        println!();
    }
}

fn marks(p: &Puppet, length: f32) -> [Vec3; 6] {
    let (j, b) = (&p.body.joints, &p.body);
    let back: Quat = b.frames.trunk.inverse();
    let at = |v: Vec3| back * (v - j.chest);
    [
        j.chest,
        at(j.elbow[0]),
        at(j.wrist[0]),
        at(j.hand[0] + b.point[0] * length),
        at(j.elbow[1]),
        at(j.wrist[1]),
    ]
}

/// What is left of five places in a row when the smooth part is taken off, millimetres.
fn tremble(x: &[[Vec3; 6]], k: usize) -> f32 {
    let left = x[0][k] - x[1][k] * 4.0 + x[2][k] * 6.0 - x[3][k] * 4.0 + x[4][k];
    left.length() * 1000.0 / 16.0
}
