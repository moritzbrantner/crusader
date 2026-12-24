//! Works out what the soldiers have practised: for every weapon and shield each stroke, stab,
//! guard and stance as one movement that bends no joint too far and goes through nothing, and
//! writes it to `src/drills.bin`. To be run again whenever strokes, bodies or weapons change.
//!
//! `cargo run --release -p crusader-cues --example drill [-- Sabre]` (only kits so named; the
//! others stay as they are)

use crusader_cues::drills::{KITS, Kit, read};
use crusader_melee::drill::*;
use crusader_melee::puppet::{Cue, Puppet, Show, swung};
use crusader_melee::strokes::{LOWEST, LOWEST_RIDING};
use crusader_melee::upper::plan::{Moment, better, ideas, steady};
use crusader_melee::upper::{Task, Upper};
use crusader_sim::battle::TICK;
use crusader_sim::soldier::*;
use glam::{Vec2, Vec3};
use std::sync::atomic::{AtomicUsize, Ordering};

/// How long he stands wound up in the rehearsal, ticks: what hangs back catches up.
const HOLD: usize = 8;
/// How much longer than the soldier is helpless his arms take to come back, seconds.
const AFTER: f32 = 0.27;
const ROUNDS: usize = 45;
/// How he goes with his weapon carried at rest, and as he runs, the fastest last; metres a second,
/// x right and -z ahead.
const WALKS: [Vec3; 11] = [
    Vec3::new(2.2, 0.0, 0.0),
    Vec3::new(-2.2, 0.0, 0.0),
    Vec3::new(0.0, 0.0, -1.4),
    Vec3::new(0.0, 0.0, -3.0),
    Vec3::new(1.2, 0.0, 0.0),
    Vec3::new(2.8, 0.0, 0.0),
    Vec3::new(-1.2, 0.0, 0.0),
    Vec3::new(-2.8, 0.0, 0.0),
    Vec3::new(0.0, 0.0, 1.8),
    Vec3::new(2.0, 0.0, -2.0),
    Vec3::new(-2.0, 0.0, -2.0),
];
const RUNS: [Vec3; 4] = [
    Vec3::new(3.0, 0.0, -3.0),
    Vec3::new(-3.0, 0.0, -3.0),
    Vec3::new(0.0, 0.0, -5.0),
    Vec3::new(0.0, 0.0, -6.0),
];

fn cue((weapon, board, rides): Kit, show: Show) -> Cue {
    let stats = melee_stats(weapon);
    Cue {
        pos: Vec3::ZERO,
        vel: Vec3::ZERO,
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
        mount: rides.then_some((0.0, 5.0, 3.0)),
        drill: None,
        show,
    }
}

/// What is asked at the end of standing so for a while.
fn asked(c: Cue, raised: f32) -> Task {
    let mut p = Puppet::default();
    p.raised = raised;
    let all = p.rehearse(std::iter::repeat_n(c, 90), TICK);
    all[all.len() - 1].0
}

/// Two strides' worth of going so fast (x right, -z ahead), each with how it swings his arms.
fn going(kit: Kit, vel: Vec3) -> Vec<(Task, f32)> {
    let speed = vel.length();
    let c = |t: usize| Cue {
        vel: if kit.2 { Vec3::ZERO } else { vel },
        mount: kit.2.then_some((0.0, speed, t as f32 * TICK * speed)),
        ..cue(kit, Show::Idle)
    };
    let all = Puppet::default().rehearse((0..240).map(c), TICK);
    all[40..].iter().step_by(5).copied().collect()
}

/// How he stands as he goes: like this, whatever his legs do.
fn carried(kit: Kit, ways: &[Vec3], first: Option<Upper>) -> Upper {
    let still = asked(cue(kit, Show::Idle), 0.0);
    let mut all = vec![(still, 0.0)];
    all.extend(ways.iter().flat_map(|v| going(kit, *v)));
    // The hands are where they are on the whole.
    let fastest = ways[ways.len() - 1].length();
    let from = if fastest > 3.0 && !kit.2 {
        &all[1..]
    } else {
        &all[..1]
    };
    let mut errands = still.errands;
    for (k, e) in errands.iter_mut().enumerate() {
        let mean = |f: &dyn Fn(&Task) -> Option<(Vec3, f32)>| {
            let mut sum = Vec3::ZERO;
            for (t, _) in from {
                sum += f(t)?.0;
            }
            Some((sum / from.len() as f32, f(&from[0].0)?.1))
        };
        let way = |v: Option<(Vec3, f32)>| v.map(|(v, w)| (v.normalize(), w));
        e.hand = mean(&|t| t.errands[k].hand);
        e.blade = way(mean(&|t| t.errands[k].blade));
        e.face = way(mean(&|t| t.errands[k].face));
    }
    let tasks: Vec<Task> = all.iter().map(|(t, _)| Task { errands, ..*t }).collect();
    let easy = Upper::standing(&tasks[0]);
    let firsts = [
        first.unwrap_or(easy),
        easy,
        easy.stood(&tasks[0]),
        held(&tasks[0], &[easy]).0,
    ];
    let hold = cue(kit, Show::Idle).hold;
    steady(&tasks, &firsts, &|u, k| swung(u, all[k].1, hold))
}

/// Standing like this for a moment, from the best of these poses on.
fn held(task: &Task, from: &[Upper]) -> (Upper, f64) {
    let moments = [Moment {
        task: *task,
        minds: [1.0; 2],
        pin: None,
    }; 6];
    from.iter()
        .map(|u| better(&moments, vec![*u; moments.len()], None, 90))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(way, cost)| (way[way.len() / 2], cost))
        .unwrap_or_default()
}

/// The easiest guard toward every side, and the way up to it.
fn guard(kit: Kit, side: Vec2, rest: &Upper) -> [Upper; RAISES] {
    let still = asked(cue(kit, Show::Idle), 0.0);
    let up = asked(cue(kit, Show::Guard { side }), 0.0);
    let n = 14;
    let raised = |from: Upper| {
        let (there, ill) = held(&up, &[from]);
        let moments: Vec<Moment> = (0..=n)
            .map(|t| Moment {
                task: if t * 2 < n { still } else { up },
                minds: [0.05; 2],
                pin: match t {
                    0 | 1 => Some(*rest),
                    t if t + 1 >= n => Some(there),
                    _ => None,
                },
            })
            .collect();
        let straight = (0..=n)
            .map(|t| mix(rest, &there, crusader_melee::smooth(t as f32 / n as f32)))
            .collect();
        let (way, hard) = better(&moments, straight, None, ROUNDS);
        (way, ill + hard)
    };
    // As easy to hold as to get to.
    let (way, _) = [*rest, rest.stood(&up), Upper::standing(&up)]
        .map(raised)
        .into_iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or_default();
    std::array::from_fn(|k| {
        let at = ((k + 1) * n) as f32 / RAISES as f32;
        let a = (at as usize).min(n - 1);
        mix(&way[a], &way[a + 1], at - a as f32)
    })
}

/// A blow from standing at rest until he stands so again, and how many moments it winds up and
/// strikes.
fn rehearsal(kit: Kit, dir: AttackDir, rest: &Upper, back: f32) -> (Vec<Moment>, usize, usize) {
    let stats = melee_stats(kit.0);
    let haft = stats.haft(kit.2, kit.1.is_some());
    let ticks = |s: f32| (s / TICK).round() as usize;
    let (wind, strike, back) = (ticks(stats.windup), ticks(stats.swing), ticks(back));
    let free = ticks(stats.recover);
    let shows =
        (0..60)
            .map(|_| Show::Idle)
            .chain((0..=wind + HOLD).map(|t| {
                let u = (t as f32 / wind as f32).min(1.0);
                Show::Wind(blow(dir, BladePhase::Ready(u), haft))
            }))
            .chain((1..=strike).map(|t| {
                Show::Strike(blow(dir, BladePhase::Swing(t as f32 / strike as f32), haft))
            }))
            .chain((1..=back).map(|t| match t as f32 / free as f32 {
                u if u < 1.0 => Show::Recover { u },
                _ => Show::Idle,
            }));
    let tasks = Puppet::default().rehearse(shows.map(|s| cue(kit, s)), TICK);
    let tasks = &tasks[60..];
    let wound = wind + HOLD;
    let moments = tasks
        .iter()
        .enumerate()
        .map(|(t, (task, _))| {
            // On the way there and back the hands go as they like.
            let sword = if t <= wound {
                0.2 + 0.8 * crusader_melee::smooth(t as f32 / wind as f32 * 1.6 - 0.6)
            } else if t <= wound + strike {
                1.0
            } else {
                0.1
            };
            let shield = if t > wound && t <= wound + strike {
                0.35
            } else {
                0.15
            };
            let ends = t < 2 || t + 2 >= tasks.len();
            Moment {
                task: *task,
                minds: [sword, shield],
                pin: ends.then_some(*rest),
            }
        })
        .collect();
    (moments, wound, strike)
}

/// The poses kept of a whole movement.
fn kept(way: &[Upper], wound: usize, strike: usize) -> [Upper; MOVES] {
    std::array::from_fn(|n| {
        let at = if n < WIND {
            (n * wound) as f32 / (WIND - 1) as f32
        } else if n < WIND + STRIKE - 1 {
            wound as f32 + ((n + 1 - WIND) * strike) as f32 / (STRIKE - 1) as f32
        } else {
            let past = (n + 2 - WIND - STRIKE) as f32 / (BACK - 1) as f32;
            let struck = wound + strike;
            struck as f32 + past * (way.len() - 1 - struck) as f32
        };
        let a = (at as usize).min(way.len() - 2);
        mix(&way[a], &way[a + 1], at - a as f32)
    })
}

fn practise(kit: Kit) -> Drill {
    let stats = melee_stats(kit.0);
    let back = stats.recover + AFTER;
    let rest = carried(kit, &WALKS, None);
    let stances = STANCES.map(|s| match s {
        Stance::Rest => rest,
        Stance::Run => carried(kit, &RUNS, Some(rest)),
        Stance::Raised => held(&asked(cue(kit, Show::Idle), 1.0), &[rest]).0,
        Stance::Reel => held(&asked(cue(kit, Show::Stagger { u: 0.0 }), 0.0), &[rest]).0,
    });
    let guards = std::array::from_fn(|n| {
        let a = n as f32 / GUARDS as f32 * std::f32::consts::TAU;
        guard(kit, Vec2::new(a.sin(), a.cos()), &rest)
    });
    let learn = |dir: AttackDir, beside: Option<&Vec<Upper>>| {
        let (moments, wound, strike) = rehearsal(kit, dir, &rest, back);
        let mut first = ideas(&moments, rest, wound);
        first.extend(beside.cloned());
        let beside = beside.map(|b| &b[..]);
        let ideas = first.len();
        // The last idea is the movement beside this one: another way only if that is far better.
        let likes = |k: usize| {
            if beside.is_some() && k + 1 == ideas {
                0.35
            } else {
                1.0
            }
        };
        let (way, cost) = first
            .into_iter()
            .enumerate()
            .map(|(k, f)| (likes(k), better(&moments, f, beside, ROUNDS)))
            .min_by(|a, b| (a.0 * a.1.1).total_cmp(&(b.0 * b.1.1)))
            .unwrap_or_default()
            .1;
        // Two that go different ways cannot be blended.
        let gap = beside.map_or(0.0, |b| {
            let most =
                |(a, b): (&Upper, &Upper)| a.to(b).iter().fold(0.0f32, |m, x| m.max(x.abs()));
            way.iter().zip(b).map(most).fold(0.0, f32::max)
        });
        println!("{kit:?} {dir:?}: {cost:.0}, {gap:.2} from the one beside");
        (kept(&way, wound, strike), way)
    };
    let able = |d: AttackDir| stats.able(d, kit.2) == d;
    let lowest = if kit.2 { LOWEST_RIDING } else { LOWEST };
    let each = (lowest / APART) as i32;
    let mut slashes = vec![];
    if able(AttackDir::Slash(Side::ABOVE)) {
        // From an easy one outward to both ends, each like the one before it.
        let slash = |n: i32| AttackDir::Slash(Side::from_degrees(n as f32 * APART));
        let easy = 4;
        let (row, way) = learn(slash(easy), None);
        let mut rows = vec![(easy, row)];
        for step in [1, -1] {
            let (mut n, mut near) = (easy, way.clone());
            while (n + step).abs() <= each {
                n += step;
                let (row, way) = learn(slash(n), Some(&near));
                rows.push((n, row));
                near = way;
            }
        }
        rows.sort_by_key(|r| r.0);
        slashes = rows.into_iter().map(|r| r.1).collect();
    }
    let stabs = [false, true]
        .map(|high| AttackDir::Stab { high })
        .into_iter()
        .filter(|d| able(*d))
        .map(|d| learn(d, None).0)
        .collect();
    Drill {
        swing: stats.swing,
        back,
        stances,
        guards,
        first: (-each as f32 * APART).rem_euclid(360.0),
        slashes,
        stabs,
    }
}

fn main() {
    let only = std::env::args().nth(1).unwrap_or_default();
    // As it is on disk now, not as it was when this was built.
    let to = concat!(env!("CARGO_MANIFEST_DIR"), "/src/drills.bin");
    let had = std::fs::read(to)
        .ok()
        .and_then(|b| read(&b))
        .unwrap_or_default();
    let next = AtomicUsize::new(0);
    let mut all: Vec<(usize, Drill)> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..6)
            .map(|_| {
                s.spawn(|| {
                    let mut done = vec![];
                    loop {
                        let n = next.fetch_add(1, Ordering::Relaxed);
                        let Some(kit) = KITS.get(n) else { break done };
                        let had = had
                            .get(n)
                            .filter(|_| had.len() == KITS.len())
                            .filter(|_| !format!("{kit:?}").contains(&only));
                        done.push((n, had.cloned().unwrap_or_else(|| practise(*kit))));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap())
            .collect()
    });
    all.sort_by_key(|d| d.0);
    let mut out = vec![];
    for (_, d) in &all {
        d.write(&mut out);
    }
    std::fs::write(to, &out).unwrap();
    println!("{} kits, {} kB", all.len(), out.len() / 1000);
}
