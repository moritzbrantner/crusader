//! Plays a soldier through everything he does with a weapon and watches what touches what.

use crusader_melee::puppet::{Cue, Puppet, Show};
use crusader_melee::solid::{Board, figure};
use crusader_melee::upper::Arm;
use crusader_sim::battle::TICK;
use crusader_sim::soldier::*;
use glam::Vec3;
use std::collections::BTreeMap;

const WEAPONS: [(MeleeWeapon, Option<Board>); 10] = [
    (MeleeWeapon::ArmingSword, None),
    (MeleeWeapon::ArmingSword, Some(Board::Kite)),
    (MeleeWeapon::Falchion, None),
    (MeleeWeapon::Sabre, Some(Board::Round(0.33))),
    (MeleeWeapon::Mace, Some(Board::Kite)),
    (MeleeWeapon::Dagger, None),
    (MeleeWeapon::GreatSword, None),
    (MeleeWeapon::BeardedAxe, None),
    (MeleeWeapon::Spear, Some(Board::Kite)),
    (MeleeWeapon::Spear, Some(Board::Round(0.33))),
];
/// How deep anything may be in anything else, metres: less than a coat of mail gives.
const GIVES: f32 = 0.012;

/// An upper arm does not turn faster than this, radians a second.
const FLICK: f32 = 30.0;

struct Worst {
    deep: f32,
    ticks: u32,
    when: String,
}

/// `what` was in what, how deep, for how long and when at worst.
#[derive(Default)]
struct Watch {
    seen: BTreeMap<(&'static str, &'static str), Worst>,
    ticks: u32,
    clear: u32,
    wrung: f32,
    /// The fastest an upper arm turned, radians a second, and when; and how often it flicked.
    whip: (f32, String),
    flicks: u32,
    was: Option<[Vec3; 2]>,
    /// How far the shield was from lying along the arm that carries it, radians.
    askew: f32,
}

impl Watch {
    fn look(&mut self, p: &Puppet, weapon: MeleeWeapon, board: Option<Board>, when: &str) {
        let (stats, b) = (melee_stats(weapon), &p.body);
        let mut touched = false;
        figure(b, stats.length, 0.0, stats.two_handed, board).touches(0.0, |t| {
            touched |= t.deep > GIVES;
            let w = self.seen.entry(t.what).or_insert(Worst {
                deep: 0.0,
                ticks: 0,
                when: String::new(),
            });
            w.ticks += u32::from(t.deep > GIVES);
            if t.deep > w.deep {
                (w.deep, w.when) = (t.deep, when.to_string());
            }
        });
        self.ticks += 1;
        self.clear += u32::from(!touched);
        let (j, f) = (&b.joints, &b.frames);
        let now = [0, 1].map(|k| {
            let side = [1.0, -1.0][k];
            let at = [j.shoulder[k], j.elbow[k], j.wrist[k]];
            let arm = Arm::read(side, f.trunk, j.chest, at, f.fingers[k], f.grip[k]);
            self.wrung = arm.wrung(side).into_iter().fold(self.wrung, f32::max);
            (at[1] - at[0]).normalize()
        });
        if let Some(was) = self.was {
            for k in 0..2 {
                let by = was[k].angle_between(now[k]) / TICK;
                self.flicks += u32::from(by > FLICK);
                if by > self.whip.0 {
                    self.whip = (by, when.to_string());
                }
            }
        }
        self.was = Some(now);
        if let (Some((_, face, _)), Some(_)) = (b.held.shield, board) {
            let along = (j.wrist[1] - j.elbow[1]).normalize();
            self.askew = self.askew.max(face.dot(along).abs().min(1.0).asin());
        }
    }
}

fn watch(weapon: MeleeWeapon, board: Option<Board>) -> Watch {
    let stats = melee_stats(weapon);
    let haft = stats.haft(false);
    let cue = |show, vel: Vec3| Cue {
        pos: Vec3::ZERO,
        vel,
        yaw: 0.0,
        pitch: 0.0,
        grounded: true,
        hold: crusader_cues::hold(weapon).0,
        length: stats.length,
        shield: board,
        ranged: None,
        loaded: true,
        mount: None,
        show,
    };
    let mut w = Watch::default();
    let sides = (0..24).map(|k| AttackDir::Slash(Side::from_degrees(k as f32 * 15.0)));
    let stabs = [false, true].map(|high| AttackDir::Stab { high });
    for dir in sides.chain(stabs).filter(|d| stats.able(*d, false) == *d) {
        let name = match dir {
            AttackDir::Slash(s) => format!("{:.0}°", s.degrees()),
            AttackDir::Stab { high } => format!("stab {}", if high { "high" } else { "low" }),
        };
        let mut p = Puppet::default();
        w.was = None;
        for _ in 0..40 {
            p.stand(&cue(Show::Idle, Vec3::ZERO), TICK);
        }
        let mut play = |part: &str, seconds: f32, show: &dyn Fn(f32) -> Show| {
            let n = (seconds / TICK) as usize;
            for t in 0..n {
                let u = t as f32 / n as f32;
                p.stand(&cue(show(u), Vec3::ZERO), TICK);
                w.look(&p, weapon, board, &format!("{name} {part} {u:.2}"));
            }
        };
        // Wound up, held a moment, struck, recovered, and off again at once.
        for _ in 0..2 {
            play("wind", stats.windup, &|u| {
                Show::Wind(blow(dir, BladePhase::Ready(u), haft))
            });
            play("hold", 0.2, &|_| {
                Show::Wind(blow(dir, BladePhase::Ready(1.0), haft))
            });
            play("strike", stats.swing, &|u| {
                Show::Strike(blow(dir, BladePhase::Swing(u), haft))
            });
            play("recover", stats.recover, &|u| Show::Recover { u });
        }
        play("after", 0.5, &|_| Show::Idle);
    }
    for k in 0..12 {
        let side = Side::from_degrees(k as f32 * 30.0);
        let mut p = Puppet::default();
        w.was = None;
        for (part, show) in [
            ("idle", Show::Idle),
            ("guard", Show::Guard { side: side.vec() }),
            ("struck", Show::Stagger { u: 0.2 }),
            ("idle", Show::Idle),
        ] {
            for t in 0..30 {
                p.stand(&cue(show, Vec3::ZERO), TICK);
                w.look(
                    &p,
                    weapon,
                    board,
                    &format!("{part} {:.0}° {t}", side.degrees()),
                );
            }
        }
    }
    for speed in [1.4, 3.0, 5.0] {
        let mut p = Puppet::default();
        w.was = None;
        for t in 0..120 {
            p.stand(&cue(Show::Idle, Vec3::NEG_Z * speed), TICK);
            if t > 20 {
                w.look(&p, weapon, board, &format!("going {speed} {t}"));
            }
        }
    }
    w
}

/// Everything wrong with every weapon whose name has `only` in it, printed as it goes.
pub fn all(only: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    for (weapon, board) in WEAPONS {
        let name = format!("{weapon:?} {board:?}");
        if !name.contains(only) {
            continue;
        }
        let w = watch(weapon, board);
        println!(
            "{name}: clear {:.1}%, wrung {:.2}, whips {:.0} rad/s ({}), {} flicks, shield askew {:.0}°",
            100.0 * w.clear as f32 / w.ticks as f32,
            w.wrung,
            w.whip.0,
            w.whip.1,
            w.flicks,
            w.askew.to_degrees()
        );
        let mut all: Vec<_> = w.seen.iter().collect();
        all.sort_by(|a, b| b.1.deep.total_cmp(&a.1.deep));
        for ((a, b), t) in all.into_iter().filter(|x| x.1.deep > GIVES) {
            let share = 100.0 * t.ticks as f32 / w.ticks as f32;
            let deep = t.deep * 100.0;
            println!("   {deep:4.1} cm {share:4.1}%  {a} in {b}, {}", t.when);
            wrong.push(format!("{name}: {a} {deep:.1} cm in {b}, {}", t.when));
        }
        if w.wrung > 0.03 {
            wrong.push(format!("{name}: a joint {:.2} beyond its range", w.wrung));
        }
        if w.flicks > 0 {
            wrong.push(format!(
                "{name}: an arm flicks {} times, at worst {:.0} rad/s, {}",
                w.flicks, w.whip.0, w.whip.1
            ));
        }
        if w.askew > 0.45 {
            wrong.push(format!(
                "{name}: the shield is off its arm by {:.2}",
                w.askew
            ));
        }
    }
    wrong
}
