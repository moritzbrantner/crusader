//! How a man goes, falls and gets up, whatever the battle has him do.

use crate::body::Joints;
use crate::puppet::{Cue, Hold, LIES, Puppet, RISES, Show};
use crate::solid::{Across, Board};
use glam::{Quat, Vec3};

const TICK: f32 = 1.0 / 60.0;

fn man(hold: Hold, shield: Option<Board>) -> Cue {
    Cue {
        pos: Vec3::ZERO,
        vel: Vec3::ZERO,
        yaw: 0.0,
        pitch: 0.0,
        grounded: true,
        hold,
        length: 0.86,
        butt: 0.13,
        across: Across::guard(0.066, 0.095),
        shield,
        ranged: None,
        loaded: true,
        mount: None,
        drill: None,
        show: Show::Idle,
    }
}

/// The farthest any joint is from where it was.
fn gone(a: &Joints, b: &Joints) -> f32 {
    let pairs = a.all().into_iter().zip(b.all());
    pairs.map(|(a, b)| a.distance(b)).fold(0.0, f32::max)
}

/// Strides, not shuffling: about three steps a second at a jog, and planted feet do not slide.
#[test]
fn feet_step_at_a_human_pace_and_do_not_slide() {
    for (speed, least, most) in [(1.2, 1.2, 2.6), (3.0, 2.4, 3.6), (5.2, 2.6, 4.2)] {
        let mut p = Puppet::default();
        let mut c = man(Hold::One, None);
        c.vel = Vec3::NEG_Z * speed;
        let mut step = |p: &mut Puppet| {
            c.pos += c.vel * TICK;
            p.stand(&c, TICK);
            p.body.joints.toe
        };
        for _ in 0..60 {
            step(&mut p);
        }
        let begun = p.body.steps;
        let (mut slid, mut last) = (0.0f32, p.body.joints.toe);
        for _ in 0..180 {
            let toe = step(&mut p);
            for k in 0..2 {
                if toe[k].y < 0.012 && last[k].y < 0.012 {
                    slid = slid.max(toe[k].distance(last[k]) / TICK);
                }
            }
            last = toe;
        }
        let pace = (p.body.steps - begun) as f32 / 3.0;
        assert!(
            (least..most).contains(&pace),
            "{speed}: {pace} steps a second"
        );
        assert!(slid < 1.3, "{speed}: a planted foot slides at {slid} m/s");
    }
}

/// Whatever kills him, he comes to rest whole, on the ground, joints within their range.
#[test]
fn the_dead_come_to_rest_like_bodies() {
    for (n, (hold, shield)) in [
        (Hold::One, None),
        (Hold::One, Some(Board::Kite)),
        (Hold::Two, None),
        (Hold::Pole, Some(Board::Round(0.33))),
    ]
    .into_iter()
    .enumerate()
    {
        for blow in 0..6 {
            let mut p = Puppet::default();
            let mut c = man(hold, shield);
            c.yaw = 0.4 * n as f32;
            for _ in 0..30 {
                p.stand(&c, TICK);
            }
            let way = Quat::from_rotation_y(blow as f32 * 1.05) * Vec3::NEG_Z;
            let at = Vec3::new(0.1, 0.5 + 0.25 * blow as f32, 0.0);
            p.body.struck(at, way * (0.5 + 0.7 * blow as f32));
            let mut last = p.body.joints;
            for t in 0..240 {
                let t = t as f32 * TICK;
                c.show = Show::Dead { t, fall: way };
                p.stand(&c, TICK);
                let j = p.body.joints;
                let what = format!("{hold:?} blow {blow} at {t:.2} s");
                let far = gone(&last, &j);
                assert!(far < 0.28, "{what}: a joint jumps {far}\n{j:?}");
                assert!(j.all().iter().all(|b| b.y > -0.01), "{what}: {j:?}");
                for k in 0..2 {
                    let arm = j.shoulder[k].distance(j.elbow[k]);
                    let shin = j.knee[k].distance(j.foot[k]);
                    assert!((arm - 0.256).abs() < 0.05, "{what}: upper arm {arm}");
                    assert!((shin - 0.441).abs() < 0.06, "{what}: shin {shin}");
                }
                last = j;
            }
            let j = last;
            assert!(
                j.pelvis.y < 0.35 && j.head.y < 0.45,
                "{hold:?} still up: {j:?}"
            );
            for k in 0..2 {
                let bend = |a: Vec3, b: Vec3, c: Vec3| (b - a).angle_between(c - b);
                let knee = bend(j.hip[k], j.knee[k], j.foot[k]);
                let elbow = bend(j.shoulder[k], j.elbow[k], j.wrist[k]);
                assert!(knee < 2.3, "{hold:?} knee {knee}");
                assert!(elbow < 2.8, "{hold:?} elbow {elbow}");
            }
        }
    }
}

/// Thrown from a horse, standing or at the gallop, he lies, gets up, and stands where the battle
/// has him by then.
#[test]
fn a_rider_thrown_lies_and_gets_up() {
    for speed in [0.0, 5.0, 9.0] {
        let mut p = Puppet::default();
        let mut c = man(Hold::One, Some(Board::Kite));
        for t in 0..60 {
            c.vel = Vec3::NEG_Z * speed;
            c.pos += c.vel * TICK;
            c.mount = Some((0.0, speed, t as f32 * TICK * speed));
            p.stand(&c, TICK);
        }
        let from = c.pos;
        c.mount = None;
        c.vel = Vec3::new(2.0, 0.0, -speed * 0.85 - 0.5);
        let (mut low, mut last) = (9.0f32, p.body.joints);
        for t in 0..180 {
            let t = t as f32 * TICK;
            c.vel -= c.vel.clamp_length_max(8.0 * TICK);
            c.pos += c.vel * TICK;
            c.show = if t < LIES + RISES {
                Show::Down { t }
            } else {
                Show::Idle
            };
            p.stand(&c, TICK);
            let j = p.body.joints;
            low = low.min(j.chest.y);
            let far = gone(&last, &j);
            assert!(far < 0.32, "{speed} m/s at {t:.2} s: jumps {far} {j:?}");
            assert!(j.all().iter().all(|b| b.y > -0.03), "{speed}: {j:?}");
            last = j;
        }
        assert!(low < 0.35, "{speed}: he never lay down: {low}");
        assert!(last.head.y > 1.4, "{speed}: he never got up: {last:?}");
        assert!(last.pelvis.with_y(0.0).distance(c.pos) < 0.3);
        assert!(c.pos.distance(from) > 0.2);
    }
}
