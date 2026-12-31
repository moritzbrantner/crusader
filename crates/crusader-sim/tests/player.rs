//! The player's soldier obeys its controls by the same rules as everyone: blows wound and
//! released in the chosen direction land on an enemy before it, a shield stops them, a kick
//! staggers, and missiles fly where the soldier looks.

use crusader_sim::Battle;
use crusader_sim::BattleConfig;
use crusader_sim::battle::Event;
use crusader_sim::maths::Exact;
use crusader_sim::soldier;
use crusader_sim::soldier::{Action, AttackDir, Class, Controls, Side, Wield};
use glam::Vec3;

/// A battle with only the player and one enemy training dummy standing face to face.
fn duel(player: Class, enemy: Class) -> (Battle, usize) {
    let mut b = Battle::new(BattleConfig {
        army_size: 8,
        seed: 1,
        ..BattleConfig::default()
    });
    for mut s in &mut b.soldiers {
        if s.vitals.alive {
            b.physics.remove_soldier(s.role.id);
        }
        s.vitals.alive = false;
        s.vitals.respawn_at = f32::MAX;
        s.record.deaths = 1;
    }
    let at = b.points[2].pos;
    assert!(b.spawn_player(player, b.points.len()));
    let p = b.player;
    let feet = Vec3::new(at.x, b.terrain.height(at.x, at.z) + 0.05, at.z);
    let mut you = b.soldiers.at_mut(p);
    you.motion.pos = feet;
    you.motion.prev_pos = feet;
    b.physics.place_soldier(you.role.id, feet);
    let e = b.config.army_size;
    let efeet = Vec3::new(at.x, b.terrain.height(at.x, at.z - 1.1) + 0.05, at.z - 1.1);
    let mut s = b.soldiers.at_mut(e);
    s.role.class = enemy;
    s.role.dummy = true;
    s.vitals.alive = true;
    s.vitals.health = 100.0;
    s.motion.pos = efeet;
    s.motion.prev_pos = efeet;
    s.motion.yaw = std::f32::consts::PI;
    s.hands.action = Action::Idle;
    s.hands.wield = Wield::Melee;
    b.physics.add_soldier(s.role.id, efeet);
    b.tickets = [1000, 1000];
    // The scripts below count ticks at full speed.
    b.rules.pace = 1.0;
    (b, e)
}

fn run(b: &mut Battle, ticks: usize, c: Controls, events: &mut Vec<Event>) {
    for _ in 0..ticks {
        b.player_controls = c;
        b.tick();
        events.append(&mut b.events);
    }
}

fn blow(b: &mut Battle, dir: AttackDir) -> Vec<Event> {
    let mut events = Vec::new();
    run(
        b,
        25,
        Controls {
            attack: true,
            attack_dir: Some(dir),
            ..Controls::default()
        },
        &mut events,
    );
    assert!(
        matches!(b.player().hands.action, Action::Ready { dir: d, .. } if d == dir),
        "{:?}",
        b.player().hands.action
    );
    run(b, 40, Controls::default(), &mut events);
    events
}

#[test]
fn blows_from_every_side_land() {
    let slashes = (0..24).map(|k| AttackDir::Slash(Side::from_degrees(k as f32 * 15.0)));
    let sword = soldier::melee_stats(soldier::MeleeWeapon::ArmingSword);
    let all = slashes.chain([false, true].map(|high| AttackDir::Stab { high }));
    for dir in all.filter(|d| sword.able(*d, false) == *d) {
        let (mut b, e) = duel(Class::Knight, Class::Archer);
        let events = blow(&mut b, dir);
        assert!(
            events.iter().any(|ev| matches!(ev, Event::Hit { attacker, victim, .. } if *attacker == b.player && *victim == e)),
            "{dir:?}: {events:?}"
        );
        let struck = b.soldiers.at(e).vitals;
        assert!(struck.health < 85.0 || !struck.alive, "{dir:?}");
    }
}

#[test]
fn a_blow_from_straight_below_comes_from_beside_it() {
    let (mut b, _) = duel(Class::Knight, Class::Archer);
    let mut events = Vec::new();
    for (wanted, comes) in [(170.0, 160.0), (185.0, 200.0)] {
        let up = Controls {
            attack: true,
            attack_dir: Some(AttackDir::Slash(Side::from_degrees(wanted))),
            ..Controls::default()
        };
        run(&mut b, 30, up, &mut events);
        run(&mut b, 2, Controls::default(), &mut events);
        let Action::Swing { dir, .. } = b.player().hands.action else {
            panic!("{:?}", b.player().hands.action);
        };
        assert_eq!(dir, AttackDir::Slash(Side::from_degrees(comes)));
        run(&mut b, 60, Controls::default(), &mut events);
    }
}

#[test]
fn a_raised_shield_stops_a_blow() {
    let (mut b, e) = duel(Class::Knight, Class::Knight);
    b.soldiers.at_mut(e).hands.action = Action::Block {
        dir: Side::ABOVE,
        t: 0.5,
    };
    let events = blow(&mut b, AttackDir::Slash(Side::ABOVE));
    assert!(
        events
            .iter()
            .any(|ev| matches!(ev, Event::Blocked { shield: true, .. })),
        "{events:?}"
    );
    let left = b.soldiers.at(e).vitals.health;
    assert!(left >= 100.0, "the shield took the blow");
    assert!(
        matches!(
            b.player().hands.action,
            Action::Recover { bounced: true, .. } | Action::Idle
        ),
        "the blow rebounds"
    );
}

#[test]
fn a_parry_must_match_the_blow() {
    // Without a shield, a block toward the wrong side does not stop the blow.
    let (mut b, e) = duel(Class::Knight, Class::Ghulam);
    b.soldiers.at_mut(e).hands.action = Action::Block {
        dir: Side::ABOVE,
        t: 0.5,
    };
    let events = blow(&mut b, AttackDir::Slash(Side::RIGHT));
    assert!(
        events
            .iter()
            .any(|ev| matches!(ev, Event::Hit { victim, .. } if *victim == e)),
        "{events:?}"
    );
}

#[test]
fn a_kick_staggers() {
    let (mut b, e) = duel(Class::Knight, Class::Knight);
    b.soldiers.at_mut(e).hands.action = Action::Block {
        dir: Side::ABOVE,
        t: 0.5,
    };
    let mut events = Vec::new();
    run(
        &mut b,
        1,
        Controls {
            kick: true,
            ..Controls::default()
        },
        &mut events,
    );
    run(&mut b, 15, Controls::default(), &mut events);
    assert!(
        events
            .iter()
            .any(|ev| matches!(ev, Event::Kick { victim, .. } if *victim == e)),
        "{events:?}"
    );
}

#[test]
fn a_crossbow_bolt_flies_where_the_soldier_looks() {
    let (mut b, e) = duel(Class::Crossbowman, Class::Archer);
    // Step the dummy back out of reach, then aim at its chest and loose.
    let back = b.soldiers.at(e).motion.pos - Vec3::Z * 14.0;
    let back = Vec3::new(back.x, b.terrain.height(back.x, back.z) + 0.05, back.z);
    let mut dummy = b.soldiers.at_mut(e);
    dummy.motion.pos = back;
    b.physics.place_soldier(dummy.role.id, back);
    let mut events = Vec::new();
    let eye = b.player().fighter().eye();
    let chest = back + Vec3::Y * 1.2;
    let d = chest - eye;
    let pitch = d.y.angle(d.with_y(0.0).length()) + 0.01;
    run(
        &mut b,
        30,
        Controls {
            pitch,
            attack: true,
            ..Controls::default()
        },
        &mut events,
    );
    run(
        &mut b,
        40,
        Controls {
            pitch,
            ..Controls::default()
        },
        &mut events,
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Shot { bolt: true, .. })),
        "{events:?}"
    );
    assert!(
        events
            .iter()
            .any(|ev| matches!(ev, Event::Hit { victim, ranged: true, .. } if *victim == e)),
        "{events:?}"
    );
}

#[test]
fn a_parry_toward_the_side_the_blow_comes_from_stops_it() {
    // The player swings from his right; the blow arrives on the defender's left, and a parry
    // to the left stops it (no shield).
    let (mut b, e) = duel(Class::Knight, Class::Ghulam);
    b.soldiers.at_mut(e).hands.action = Action::Block {
        dir: Side::LEFT,
        t: 0.5,
    };
    let events = blow(&mut b, AttackDir::Slash(Side::RIGHT));
    assert!(
        events.iter().any(
            |ev| matches!(ev, Event::Blocked { defender, shield: false, .. } if *defender == e)
        ),
        "{events:?}"
    );
    assert!(
        !events
            .iter()
            .any(|ev| matches!(ev, Event::Hit { victim, .. } if *victim == e)),
        "{events:?}"
    );
}

#[test]
fn a_guard_covers_an_eighth_of_the_circle_to_each_side() {
    for (off, stops) in [(0.0, true), (40.0, true), (-40.0, true), (55.0, false)] {
        let (mut b, e) = duel(Class::Knight, Class::Ghulam);
        let from = Side::from_degrees(130.0);
        b.soldiers.at_mut(e).hands.action = Action::Block {
            dir: Side::from_degrees(from.mirrored().degrees() + off),
            t: 0.5,
        };
        let events = blow(&mut b, AttackDir::Slash(from));
        let stopped = events.iter().any(|e| matches!(e, Event::Blocked { .. }));
        assert_eq!(stopped, stops, "{off}° beside the blow: {events:?}");
    }
}

#[test]
fn a_shield_stops_blows_on_its_side_only() {
    let from = Side::from_degrees(90.0);
    for (off, stops) in [
        (0.0, true),
        (70.0, true),
        (-70.0, true),
        (85.0, false),
        (180.0, false),
    ] {
        let (mut b, e) = duel(Class::Knight, Class::Knight);
        b.soldiers.at_mut(e).hands.action = Action::Block {
            dir: Side::from_degrees(from.mirrored().degrees() + off),
            t: 0.5,
        };
        let events = blow(&mut b, AttackDir::Slash(from));
        let stopped = events
            .iter()
            .any(|e| matches!(e, Event::Blocked { shield: true, .. }));
        assert_eq!(stopped, stops, "{off}° beside the blow: {events:?}");
    }
}

#[test]
fn a_blow_drives_the_shield_aside_and_it_comes_back_slowly() {
    let (mut b, e) = duel(Class::Knight, Class::Knight);
    let at = Side::LEFT;
    b.soldiers.at_mut(e).hands.action = Action::Block { dir: at, t: 0.5 };
    let mut events = Vec::new();
    let wind = Controls {
        attack: true,
        attack_dir: Some(AttackDir::Slash(Side::RIGHT)),
        ..Controls::default()
    };
    run(&mut b, 25, wind, &mut events);
    while !events.iter().any(|ev| matches!(ev, Event::Blocked { .. })) {
        run(&mut b, 1, Controls::default(), &mut events);
    }
    let guard = b.soldiers.at(e).hands;
    let Action::Block { dir, .. } = guard.action else {
        panic!("{:?}", guard.action);
    };
    assert_eq!(dir.apart(at), b.rules.aside);
    assert!(guard.driven > 1.0);
}

#[test]
fn a_tap_stabs_and_a_wound_blow_is_led_round() {
    let (mut b, _) = duel(Class::Knight, Class::Archer);
    let mut events = Vec::new();
    let hold = |deg: f32| Controls {
        attack: true,
        attack_dir: Some(AttackDir::Slash(Side::from_degrees(deg))),
        ..Controls::default()
    };
    run(&mut b, 4, hold(90.0), &mut events);
    run(&mut b, 17, Controls::default(), &mut events);
    assert!(
        matches!(
            b.player().hands.action,
            Action::Swing {
                dir: AttackDir::Stab { high: false },
                ..
            }
        ),
        "{:?}",
        b.player().hands.action
    );
    run(&mut b, 60, Controls::default(), &mut events);
    run(&mut b, 25, hold(90.0), &mut events);
    run(&mut b, 3, hold(270.0), &mut events);
    let Action::Ready {
        dir: AttackDir::Slash(side),
        ..
    } = b.player().hands.action
    else {
        panic!("{:?}", b.player().hands.action);
    };
    assert!(side.apart(Side::RIGHT) > 10.0 && side.apart(Side::LEFT) > 90.0);
    run(&mut b, 20, hold(270.0), &mut events);
    assert!(matches!(
        b.player().hands.action,
        Action::Ready {
            dir: AttackDir::Slash(Side::LEFT),
            ..
        }
    ));
}

#[test]
fn an_axe_splinters_a_shield() {
    let (mut b, e) = duel(Class::Ghulam, Class::Knight);
    b.soldiers.at_mut(e).vitals.health = 1000.0;
    let mut broke = false;
    for _ in 0..8 {
        b.soldiers.at_mut(e).hands.action = Action::Block {
            dir: Side::ABOVE,
            t: 0.5,
        };
        let events = blow(&mut b, AttackDir::Slash(Side::ABOVE));
        if events
            .iter()
            .any(|ev| matches!(ev, Event::ShieldBroken { soldier, .. } if *soldier == e))
        {
            broke = true;
            break;
        }
    }
    assert!(
        broke,
        "the shield gave way: {} left",
        b.soldiers.at(e).vitals.shield_hp
    );
    assert!(!b.soldiers.fighter(e).has_shield());
}

#[test]
fn a_fresh_directional_guard_opens_a_counterattack() {
    for class in [Class::Knight, Class::Ghulam] {
        let (mut b, e) = duel(Class::Knight, class);
        let mut events = Vec::new();
        run(
            &mut b,
            30,
            Controls {
                attack: true,
                attack_dir: Some(AttackDir::Slash(Side::ABOVE)),
                ..Controls::default()
            },
            &mut events,
        );
        run(&mut b, 6, Controls::default(), &mut events);
        b.soldiers.at_mut(e).hands.action = Action::Block {
            dir: Side::ABOVE,
            t: 0.05,
        };
        let hp = b.soldiers.at(e).vitals.shield_hp;
        for _ in 0..25 {
            run(&mut b, 1, Controls::default(), &mut events);
            if events.iter().any(|ev| matches!(ev, Event::Blocked { .. })) {
                break;
            }
        }
        assert!(
            matches!(b.player().hands.action, Action::Recover { bounced:true, dur, .. } if dur > 0.8),
            "{class:?} {events:?}"
        );
        let guard = b.soldiers.at(e);
        assert!(matches!(guard.hands.action, Action::Block { .. }));
        assert_eq!(guard.vitals.shield_hp, hp);
    }
}

#[test]
fn switch_to_melee_interrupts_reloading() {
    let (mut b, _) = duel(Class::Crossbowman, Class::Ghulam);
    b.soldiers.at_mut(b.player).quiver.loaded = false;
    let mut events = Vec::new();
    run(&mut b, 2, Controls::default(), &mut events);
    assert!(matches!(b.player().hands.action, Action::Reload { .. }));
    run(
        &mut b,
        1,
        Controls {
            switch_weapon: true,
            ..Controls::default()
        },
        &mut events,
    );
    run(&mut b, 40, Controls::default(), &mut events);
    assert_eq!(b.player().hands.wield, Wield::Melee);
    assert!(!b.player().quiver.loaded);
}

#[test]
fn only_secure_banners_replenish_ammunition() {
    for class in [Class::Crossbowman, Class::Archer] {
        let (mut b, e) = duel(class, Class::Ghulam);
        let team = b.player().role.team;
        let capacity = b.player().quiver.ammo;
        b.points[2].owner = Some(team);
        b.points[2].progress = 1.0;
        b.soldiers.at_mut(b.player).quiver.ammo -= 1;
        let mut events = Vec::new();
        run(&mut b, 250, Controls::default(), &mut events);
        assert_eq!(b.player().quiver.ammo, capacity - 1);
        b.soldiers.at_mut(e).vitals.alive = false;
        b.physics.remove_soldier(e as u32);
        run(&mut b, 500, Controls::default(), &mut events);
        assert_eq!(b.player().quiver.ammo, capacity);
    }
}

#[test]
fn movement_widens_both_weapons_but_only_bows_tire() {
    use crusader_sim::soldier::{RangedWeapon, ranged_stats};
    for weapon in [RangedWeapon::CompositeBow, RangedWeapon::Crossbow] {
        let r = ranged_stats(weapon);
        let still = r.aim_spread(r.draw, Vec3::ZERO);
        assert!(r.aim_spread(0.0, Vec3::ZERO) > still);
        assert!(r.aim_spread(r.draw, Vec3::X) > still);
        assert_eq!(
            r.aim_spread(r.draw + 4.0, Vec3::ZERO) > still,
            weapon == RangedWeapon::CompositeBow
        );
    }
}

#[test]
fn capture_zone_rejects_high_floors_and_the_outer_edge() {
    let (b, _) = duel(Class::Knight, Class::Archer);
    let point = &b.points[2];
    assert!(point.contains(point.pos));
    assert!(!point.contains(point.pos + 5.0 * Vec3::Y));
    assert!(!point.contains(point.pos + crusader_sim::battle::POINT_RADIUS * Vec3::X));
}
