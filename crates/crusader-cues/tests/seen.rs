//! What is seen is what hits: the weapon in a figure's hands stays by the one the battle strikes
//! with, whatever the weapon and from whichever side the blow comes, and no arm is wrung.

use crusader_melee::puppet::{Cue, Puppet, Show};
use crusader_melee::solid::Board;
use crusader_melee::upper::Arm;
use crusader_sim::battle::TICK;
use crusader_sim::soldier::*;
use glam::Vec3;

const WEAPONS: [(MeleeWeapon, bool); 9] = [
    (MeleeWeapon::ArmingSword, false),
    (MeleeWeapon::ArmingSword, true),
    (MeleeWeapon::Falchion, false),
    (MeleeWeapon::Sabre, true),
    (MeleeWeapon::Mace, true),
    (MeleeWeapon::Dagger, false),
    (MeleeWeapon::GreatSword, false),
    (MeleeWeapon::BeardedAxe, false),
    (MeleeWeapon::Spear, true),
];

#[test]
fn the_drawn_weapon_is_where_it_strikes() {
    let mut worst = Vec::new();
    for (weapon, shield) in WEAPONS {
        let stats = melee_stats(weapon);
        let sides = (0..24).map(|k| AttackDir::Slash(Side::from_degrees(k as f32 * 15.0)));
        for dir in sides.chain([false, true].map(|high| AttackDir::Stab { high })) {
            if stats.able(dir, false) != dir {
                continue;
            }
            let cue = |show| Cue {
                pos: Vec3::ZERO,
                vel: Vec3::ZERO,
                yaw: 0.0,
                pitch: 0.0,
                grounded: true,
                hold: crusader_cues::hold(weapon).0,
                length: stats.length,
                butt: stats.butt,
                across: stats.across,
                shield: shield.then_some(Board::Kite),
                ranged: None,
                loaded: true,
                mount: None,
                show,
            };
            let mut p = Puppet::default();
            for _ in 0..60 {
                p.stand(&cue(Show::Idle), TICK);
            }
            let wound = (stats.windup * 1.3 / TICK) as usize;
            for t in 0..wound {
                let u = (t as f32 * TICK / stats.windup).min(1.0);
                p.stand(
                    &cue(Show::Wind(blow(
                        dir,
                        BladePhase::Ready(u),
                        stats.haft(false),
                    ))),
                    TICK,
                );
            }
            let (mut off, mut wrung, mut ticks) = (0.0f32, 0.0f32, 0.0f32);
            let mut most = 0.0f32;
            for t in 0..(stats.swing / TICK) as usize {
                let u = t as f32 * TICK / stats.swing;
                let b = blow(dir, BladePhase::Swing(u), stats.haft(false));
                p.stand(&cue(Show::Strike(b)), TICK);
                let (j, f) = (&p.body.joints, &p.body.frames);
                for (k, side) in [1.0f32, -1.0].into_iter().enumerate() {
                    let limb = [j.shoulder[k], j.elbow[k], j.wrist[k]];
                    let arm = Arm::read(side, f.trunk, j.chest, limb, f.fingers[k], f.grip[k]);
                    wrung = arm.wrung(side).into_iter().fold(wrung, f32::max);
                }
                // While it can strike.
                if (0.18..=0.6).contains(&u) {
                    let tip = b.hand + b.blade * stats.length;
                    let d = tip.distance(j.hand[0] + p.body.point[0] * stats.length);
                    off += d;
                    ticks += 1.0;
                    most = most.max(d);
                }
            }
            worst.push((off / ticks, most, wrung, weapon, shield, dir));
        }
    }
    let mean = worst.iter().map(|w| w.0).sum::<f32>() / worst.len() as f32;
    assert!(mean < 0.07, "{mean:.3} m off on the whole");
    for (off, most, wrung, weapon, shield, dir) in worst {
        let what = format!("{weapon:?}, shield {shield}, {dir:?}: {off:.2} m, at most {most:.2}");
        // His own shield is in the way of some cuts, and two hands on one haft reach the ends of
        // their wrists far to the side.
        let (off_most, at_most) = if melee_stats(weapon).two_handed {
            (0.32, 0.6)
        } else {
            (0.25, 0.45)
        };
        assert!(off < off_most && most < at_most, "{what}");
        assert!(wrung < 0.02, "{what}, wrung {wrung:.2}");
    }
}
