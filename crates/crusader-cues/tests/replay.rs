//! Run with --nocapture to inspect the sweep and target at the worst presented point.
use crusader_cues::figures::Figures;
use crusader_melee::rig::rig;
use crusader_sim::battle::{Event, TICK};
use crusader_sim::sandbox::{HALF, Round};
use crusader_sim::soldier::{Action, AttackDir, Class, Controls, Side, hit_volumes};
use crusader_sim::wire::encode_snapshot;
use crusader_sim::{BattleConfig, Team};
use glam::{Vec2, Vec3};

fn replay(class: Class, every: usize, distance: f32) -> Vec<Vec<u8>> {
    let mut battle = Round {
        ours: vec![class],
        theirs: vec![Class::Mamluk],
        distance: 2.0,
        passive: true,
        half: HALF,
        again: true,
    }
    .start(BattleConfig {
        seed: 5,
        player_team: Team::Crusaders,
        ..BattleConfig::default()
    })
    .unwrap();
    let mut figures = Figures::default();
    let mut snapshots = Vec::new();
    let mut previous = None;
    let (mut ready, mut feinted, mut hits, mut turns) = (false, false, 0, 0);
    let mut samples = Vec::new();
    let mut worst = None;
    let mut maximum = 0.0;
    for tick in 0..210 {
        let turn = class.mounted() && tick >= 125;
        battle.player_controls = Controls {
            attack: (15..24).contains(&tick) || (55..95).contains(&tick),
            attack_dir: Some(AttackDir::Slash(Side::RIGHT)),
            block: (24..45).contains(&tick),
            block_dir: Some(Side::RIGHT),
            movement: if turn {
                Vec2::new(1.0, 1.0)
            } else if (31..43).contains(&tick) {
                Vec2::Y
            } else {
                Vec2::ZERO
            },
            yaw: if turn { 1.1 } else { 0.0 },
            ..Controls::default()
        };
        battle.tick();
        let events = std::mem::take(&mut battle.events);
        snapshots.push(encode_snapshot(&battle, tick as u64, &[], &events));
        hits += events
            .iter()
            .filter(|e| matches!(e, Event::Hit { .. }))
            .count();
        let player = battle.player();
        let action = player.hands.action;
        if tick < 45 {
            feinted |= ready && matches!(action, Action::Block { .. });
            ready = matches!(action, Action::Ready { .. });
            assert!(!matches!(action, Action::Swing { .. }));
        }
        if turn && player.saddle.mount.is_some_and(|m| m.heading.abs() > 0.1) {
            turns += 1;
        }
        let blade = player.fighter().blade_world(0.0);
        for event in &events {
            figures.feel(&battle, event);
        }
        if tick % every == 0 {
            let eye = player.motion.pos + Vec3::Z * distance;
            figures.pose(
                &battle,
                TICK * every as f32,
                0.0,
                (eye, 100.0),
                |i, at, _, palette| {
                    if i != battle.player {
                        return;
                    }
                    let (Action::Swing { t, .. }, Some((hilt, tip)), Some(before)) =
                        (action, blade, previous)
                    else {
                        return;
                    };
                    let stats = player.melee();
                    if !(0.18..=0.9).contains(&(t / stats.swing)) {
                        return;
                    }
                    let rig = rig();
                    let weapon = palette[rig.weapon];
                    let drawn = at.pos + weapon.transform_point3(rig.rest[rig.weapon]);
                    let end = drawn + weapon.transform_vector3(Vec3::Y) * stats.length;
                    let error = end.distance(tip);
                    assert!(error.is_finite() && drawn.is_finite());
                    samples.push((drawn.distance(hilt), error));
                    if error > maximum {
                        maximum = error;
                        let target = battle.soldiers.at(1 - battle.player);
                        worst = Some((
                            tick,
                            before,
                            (hilt, tip),
                            (drawn, end),
                            hit_volumes(target.motion, target.saddle),
                        ));
                    }
                },
            );
        }
        previous = blade;
    }
    assert!(feinted, "{class:?} did not cancel into guard");
    assert!(
        !samples.is_empty(),
        "{class:?} missed the whole active window"
    );
    assert!(!class.mounted() || turns > 0);
    let mean = samples
        .iter()
        .copied()
        .fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
    let n = samples.len() as f32;
    println!(
        "{class:?} every {every}, distance {distance}, {hits} hits, {n} samples, mean hilt {:.3} tip {:.3} m, worst {maximum:.3} m {worst:?}",
        mean.0 / n,
        mean.1 / n
    );
    if !class.mounted() {
        assert!(hits > 0);
        // Keep the gain over the original mean errors of 78 and 124 mm.
        let limit = if battle.player().melee().two_handed {
            0.09
        } else {
            0.07
        };
        assert!(mean.1 / n < limit, "{class:?} point strays too far");
    }
    snapshots
}

#[test]
fn the_same_feint_guard_and_swing_land_at_every_detail_and_cadence() {
    for class in [Class::Knight, Class::Hospitaller, Class::Templar] {
        let near = replay(class, 1, 2.0);
        for (every, distance) in [(2, 32.0), (3, 60.0)] {
            let other = replay(class, every, distance);
            for (tick, (a, b)) in near.iter().zip(&other).enumerate() {
                assert!(a == b, "{class:?}, first different snapshot at {tick}");
            }
        }
    }
}

#[test]
fn the_same_knockdown_along_a_rotated_wall() {
    use crusader_cues::figures::surroundings;
    use crusader_melee::puppet::{Puppet, Show};
    use crusader_sim::layout::{Block, BlockKind, Stone};
    use glam::Quat;

    let battle = Round {
        ours: vec![Class::Sergeant],
        theirs: vec![Class::Archer],
        distance: 3.0,
        passive: true,
        half: HALF,
        again: true,
    }
    .start(BattleConfig::default())
    .unwrap();
    let before = encode_snapshot(&battle, 0, &[], &[]);
    for yaw in [0.0, 0.8] {
        let turn = Quat::from_rotation_y(yaw);
        let normal = turn * Vec3::Z;
        let mut puppet = Puppet::default();
        let mut cue = crusader_cues::cue(
            battle.player(),
            crusader_cues::Stand {
                pos: Vec3::ZERO,
                yaw,
                pitch: 0.0,
            },
            0.0,
        );
        cue.show = Show::Idle;
        for _ in 0..28 {
            puppet.update(&cue, 1.0 / 60.0);
        }
        puppet.jolt(normal * 4.8);
        let block = Block {
            center: normal * 0.92 + Vec3::Y,
            half: Vec3::new(4.0, 1.0, 0.1),
            stone: Stone::Ashlar,
            kind: BlockKind::Wall,
            solid: true,
            yaw,
        };
        let mut deepest = 0.0f32;
        for tick in 0..=132 {
            cue.show = Show::Down {
                t: tick as f32 / 60.0,
            };
            surroundings(&[block], &cue, &mut puppet.body);
            puppet.update(&cue, 1.0 / 60.0);
            let joints = &puppet.body.joints;
            deepest = deepest.max(joints.head.dot(normal) + 0.115 - 0.82);
        }
        assert!(deepest < 0.001, "{yaw} {deepest}");
        assert!(puppet.body.joints.pelvis.y > 0.75);
    }
    assert_eq!(before, encode_snapshot(&battle, 0, &[], &[]));
}
