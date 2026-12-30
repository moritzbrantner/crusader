//! In the press of a fight nobody stands with another man's weapon in him, and nobody trembles for
//! giving way.

use crusader_cues::crowd::Crowd;
use crusader_cues::{Stand, cue};
use crusader_melee::puppet::{Hold, Puppet};
use crusader_melee::solid::figure;
use crusader_sim::battle::TICK;
use crusader_sim::sandbox::{HALF, Round};
use crusader_sim::soldier::Class;
use crusader_sim::{BattleConfig, Team};
use glam::Vec3;

/// How often a weapon is in somebody is one fight's number, and fights differ: over two dozen
/// seeds it lay between 2.6 and 4.7 %. So several are fought and counted together.
const FIGHTS: u64 = 16;

#[test]
fn men_in_a_press_keep_their_weapons_out_of_each_other() {
    let fights: Vec<(usize, usize, f32)> = std::thread::scope(|s| {
        let fights: Vec<_> = (0..FIGHTS)
            .map(|seed| s.spawn(move || fight(seed)))
            .collect();
        fights.into_iter().map(|f| f.join().unwrap()).collect()
    });
    let (all, pierced) = fights
        .iter()
        .fold((0, 0), |(all, pierced), f| (all + f.0, pierced + f.1));
    let share = 100.0 * pierced as f32 / all as f32;
    assert!(
        share < 4.0,
        "{share:.1} % of the time a weapon is in somebody"
    );
    let most = fights.iter().map(|f| f.2).fold(0.0, f32::max);
    assert!(most < 7.0, "wrists tremble by {most:.1} mm");
    println!("{share:.2} % pierced, {most:.2} mm");
}

/// One fight of six a side: how often a man was asked, how often a weapon was in him, and
/// how much the wrists trembled at their worst but for a hundredth of the time.
fn fight(seed: u64) -> (usize, usize, f32) {
    let mut b = Round {
        ours: [Class::Knight, Class::Sergeant, Class::Hospitaller].repeat(2),
        theirs: [Class::Mamluk, Class::Ghulam, Class::Spearman].repeat(2),
        distance: 5.0,
        passive: false,
        half: HALF,
        again: true,
    }
    .start(BattleConfig {
        player_team: Team::Crusaders,
        seed,
        ..BattleConfig::default()
    })
    .unwrap();
    b.autopilot = true;
    let mut men: Vec<(Puppet, Vec<Vec3>)> = vec![Default::default(); b.soldiers.len()];
    let mut crowd = Crowd::default();
    let (mut all, mut pierced, mut trembles) = (0, 0, vec![]);
    for _ in 0..(45.0 / TICK) as usize {
        b.tick();
        b.events.clear();
        crowd.turn();
        let mut figures = vec![];
        for (i, s) in b.soldiers.iter().enumerate() {
            let (p, way) = &mut men[i];
            if !s.vitals.alive {
                (*p, *way) = Default::default();
                continue;
            }
            let at = Stand {
                pos: s.motion.pos,
                yaw: s.motion.yaw,
                pitch: s.motion.pitch,
            };
            let c = cue(s, at, 0.0);
            crowd.beset(i, s.role.team, &c, &mut p.body);
            p.stand(&c, TICK);
            crowd.stands(i, s.role.team, &c, &p.body);
            let both = c.hold == Hold::Two;
            figures.push(figure(&p.body, c.length, c.butt, c.across, both, c.shield));
            let j = &p.body.joints;
            way.push(p.body.frames.trunk.inverse() * (j.wrist[0] - j.chest));
            if let [.., a, b, c, d, e] = way[..] {
                trembles.push((a - b * 4.0 + c * 6.0 - d * 4.0 + e).length() / 0.016);
            }
        }
        let bulks: Vec<_> = figures.iter().map(|f| f.bulk()).collect();
        for (k, f) in figures.iter().enumerate() {
            let mut deep = 0.0f32;
            for (_, bulk) in bulks.iter().enumerate().filter(|(n, _)| *n != k) {
                f.meets(bulk, 0.0, |t| {
                    if t.what.0 == "weapon" && matches!(t.what.1, "head" | "chest" | "waist") {
                        deep = deep.max(t.deep);
                    }
                });
            }
            all += 1;
            pierced += usize::from(deep > 0.03);
        }
    }
    trembles.sort_by(f32::total_cmp);
    (all, pierced, trembles[trembles.len() * 99 / 100])
}
