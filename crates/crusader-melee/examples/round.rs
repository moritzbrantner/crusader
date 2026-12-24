//! A slash from every side round the circle: how far the blade in the hand is from the line the rules
//! steer it on, whether an arm is wrung or in the other, and how the trunk goes with it.
//! cargo run --release -p crusader-melee --example round -- "Great sword"
use crusader_melee::solid::figure;
use crusader_melee::upper::Arm;
use crusader_melee::*;
use glam::*;
fn main() {
    let kit = KITS[army::kit_named(&std::env::args().nth(1).unwrap_or("Sword".into()))];
    println!(
        "From the right 0, from above 90. Late in degrees (typical, most), off and through in cm."
    );
    for n in 0..24 {
        let a = n as f32 * std::f32::consts::TAU / 24.0;
        let me = Fighter::new(kit, 0, Vec3::ZERO, 0.0, Mind::new(Mode::Player, 0.5, 1));
        let mut ring = Ring::new(vec![me], Tuning::default());
        let (mut late, mut off, mut wrung) = (vec![], 0.0f32, 0.0f32);
        let mut through = (0.0f32, String::new());
        let (mut turn, mut lean) = ((0.0f32, 0.0f32), [0.0f32; 2]);
        let mut at = (0.0f32, 0.0f32);
        let mut cut = 0;
        for t in 0..264 {
            ring.fighters[0].controls = Controls {
                strike: (36..108).contains(&t),
                mouse: if t >= 36 {
                    Vec2::from_angle(a) * 0.3
                } else {
                    Vec2::ZERO
                },
                ..Controls::default()
            };
            ring.tick();
            let f = &ring.fighters[0];
            let (j, w) = (&f.body.joints, &f.body.frames);
            if t < 36 {
                continue;
            }
            for (k, side) in [1.0f32, -1.0].into_iter().enumerate() {
                let arm = Arm::read(
                    side,
                    w.trunk,
                    j.chest,
                    [j.shoulder[k], j.elbow[k], j.wrist[k]],
                    w.fingers[k],
                    w.grip[k],
                );
                wrung = arm.wrung(side).into_iter().fold(wrung, f32::max);
            }
            let board = f.board();
            let touch = figure(
                &f.body,
                kit.blade,
                kit.butt,
                kit.across,
                kit.two_handed(),
                board,
            )
            .worst();
            if let Some(t) = touch.filter(|t| t.deep > through.0) {
                through = (t.deep, format!("{} in {}", t.what.0, t.what.1));
            }
            cut += i32::from(matches!(f.act, Act::Cut(_)));
            let l = (f.turn() * f.blade)
                .angle_between(f.body.point[0])
                .to_degrees();
            if matches!(f.act, Act::Cut(c) if c.swept < c.front) || (100..108).contains(&t) {
                late.push(l);
                if l > at.0 {
                    at = (l, t as f32);
                }
                off = off.max((f.pos + f.turn() * f.hand).distance(j.hand[0]) * 100.0);
            }
            let u = w.trunk * Vec3::Y;
            let h = Quat::from_rotation_arc(u, Vec3::Y) * (w.trunk * Vec3::NEG_Z);
            let y = (-h.x).atan2(-h.z).to_degrees();
            turn = (turn.0.min(y), turn.1.max(y));
            lean = [
                lean[0].max((-u.z).atan2(u.y).to_degrees()),
                lean[1].max(u.x.atan2(u.y).to_degrees().abs()),
            ];
        }
        late.sort_by(f32::total_cmp);
        println!(
            "{:4} late {:3.0} {:3.0} (tick {:3.0}) off {:4.1} wrung {:.2} through {:4.1} {} turn {:4.0}..{:3.0} lean {:3.0} {:3.0} cut {cut}",
            n * 15,
            late[late.len() / 2],
            at.0,
            at.1,
            off,
            wrung,
            through.0 * 100.0,
            through.1,
            turn.0,
            turn.1,
            lean[0],
            lean[1]
        );
    }
}
