//! How the fighters carry their arms: the share of a fight in which a joint is out of the range
//! of a real one, how far the weapon is from where the rules send it, and how fast hands turn.
//! cargo run --release -p crusader-melee --example poses -- [Sword]
use crusader_melee::solid::figure;
use crusader_melee::upper::Arm;
use crusader_melee::*;
use glam::{Quat, Vec3};

fn main() {
    println!(
        "                          shoulder elbow forearm wrist | late (deg, cm)  | hand rad/s"
    );
    let only = std::env::args().nth(1).unwrap_or_default();
    for kit in KITS.iter().filter(|k| !k.lance && k.name.contains(&only)) {
        let mut out = [[0.0f32; 4]; 2];
        let mut all = 0.0f32;
        let mut through: Vec<f32> = vec![];
        let mut worst = (0.0f32, String::new());
        let (mut late, mut astray, mut quick) = (vec![], vec![], [vec![], vec![]]);
        for seed in 0..4 {
            let man = |team: usize, z: f32, yaw: f32| {
                let mind = Mind::new(Mode::Spars, 0.6, seed * 31 + team as u32 + 1);
                Fighter::new(*kit, team, Vec3::new(0.0, 0.0, z), yaw, mind)
            };
            let men = vec![man(0, 1.4, 0.0), man(1, -1.4, std::f32::consts::PI)];
            let mut ring = Ring::new(men, Tuning::default());
            ring.revive = Some(0.1);
            let mut last: Option<[Quat; 2]> = None;
            for _ in 0..(20.0 / TICK) as usize {
                ring.tick();
                let f = &ring.fighters[0];
                if !f.alive() || matches!(f.act, Act::Thrown { .. }) {
                    last = None;
                    continue;
                }
                all += 1.0;
                let (j, w) = (&f.body.joints, &f.body.frames);
                let mut now = [Quat::IDENTITY; 2];
                for (k, side) in [1.0f32, -1.0].into_iter().enumerate() {
                    let at = [j.shoulder[k], j.elbow[k], j.wrist[k]];
                    let a = Arm::read(side, w.trunk, j.chest, at, w.fingers[k], w.grip[k]);
                    for (n, by) in a.wrung(side).into_iter().enumerate() {
                        out[k][n] += f32::from(by > 0.03);
                    }
                    let z = w.fingers[k].cross(w.grip[k]);
                    now[k] = w.trunk.inverse()
                        * Quat::from_mat3(&glam::Mat3::from_cols(w.fingers[k], w.grip[k], z));
                    if let Some(l) = last {
                        quick[k].push(l[k].angle_between(now[k]) / TICK);
                    }
                }
                let board = f.board();
                let length = if f.bow_out { 0.0 } else { kit.blade };
                let touch = figure(
                    &f.body,
                    length,
                    kit.butt,
                    kit.across,
                    kit.two_handed(),
                    board,
                )
                .worst();
                through.push(touch.map_or(0.0, |t| t.deep * 100.0));
                if let Some(t) = touch.filter(|t| t.deep > worst.0) {
                    worst = (t.deep, format!("{} in {}, {:?}", t.what.0, t.what.1, f.act));
                }
                last = Some(now);
                if !f.bow_out && f.busy() {
                    late.push(
                        (f.turn() * f.blade)
                            .angle_between(f.body.point[0])
                            .to_degrees(),
                    );
                    astray.push((f.pos + f.turn() * f.hand).distance(j.hand[0]) * 100.0);
                }
            }
        }
        let of = |v: &mut Vec<f32>, p: f32| {
            v.sort_by(f32::total_cmp);
            v.get((v.len() as f32 * p) as usize).copied().unwrap_or(0.0)
        };
        let share = through.iter().filter(|x| **x > 1.2).count() as f32 / all;
        let deep = of(&mut through, 0.999);
        println!(
            "{:18} through {:5.1}% deeper than 1.2 cm, 999 in 1000 {deep:4.1} cm, worst {:4.1} cm {}",
            kit.name,
            share * 100.0,
            worst.0 * 100.0,
            worst.1
        );
        for k in 0..2 {
            let [a, b, c, d] = out[k].map(|x| 100.0 * x / all);
            print!(
                "{:18} {} {a:6.1}% {b:5.1}% {c:6.1}% {d:5.1}% |",
                kit.name,
                ["right", "left "][k]
            );
            if k == 0 {
                let [m, h] = [&mut late, &mut astray].map(|v| (of(v, 0.5), of(v, 0.95)));
                print!(" {:3.0} {:3.0}  {:3.0} {:3.0} |", m.0, m.1, h.0, h.1);
            } else {
                print!("                  |");
            }
            println!(
                " {:3.0} {:3.0}",
                of(&mut quick[k], 0.99),
                of(&mut quick[k], 0.9999)
            );
        }
    }
}
