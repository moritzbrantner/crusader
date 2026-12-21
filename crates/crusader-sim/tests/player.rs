//! The player's soldier obeys its controls by the same rules as everyone: blows wound and
//! released in the chosen direction land on an enemy before it, a shield stops them, a kick
//! staggers, and missiles fly where the soldier looks.

use crusader_sim::Battle;
use crusader_sim::BattleConfig;
use crusader_sim::battle::Event;
use crusader_sim::soldier::{Action, AttackDir, Class, Controls, Wield};
use glam::Vec3;

/// A battle with only the player and one enemy training dummy standing face to face.
fn duel(player: Class, enemy: Class) -> (Battle, usize) {
    let mut b = Battle::new(BattleConfig {
        army_size: 8,
        seed: 1,
        ..BattleConfig::default()
    });
    for s in &mut b.soldiers {
        if s.alive {
            b.physics.remove_soldier(s.id);
        }
        s.alive = false;
        s.respawn_at = f32::MAX;
        s.deaths = 1;
    }
    let at = b.points[2].pos;
    assert!(b.spawn_player(player, b.points.len()));
    let p = b.player;
    let feet = Vec3::new(at.x, b.terrain.height(at.x, at.z) + 0.05, at.z);
    b.soldiers[p].pos = feet;
    b.soldiers[p].prev_pos = feet;
    b.physics.place_soldier(b.soldiers[p].id, feet);
    let e = b.config.army_size;
    let efeet = Vec3::new(at.x, b.terrain.height(at.x, at.z - 1.1) + 0.05, at.z - 1.1);
    {
        let s = &mut b.soldiers[e];
        s.class = enemy;
        s.alive = true;
        s.dummy = true;
        s.health = 100.0;
        s.pos = efeet;
        s.prev_pos = efeet;
        s.yaw = std::f32::consts::PI;
        s.action = Action::Idle;
        s.wield = Wield::Melee;
    }
    b.physics.add_soldier(b.soldiers[e].id, efeet);
    b.tickets = [1000, 1000];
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
        matches!(b.player().action, Action::Ready { dir: d, .. } if d == dir),
        "{:?}",
        b.player().action
    );
    run(b, 40, Controls::default(), &mut events);
    events
}

#[test]
fn blows_from_every_side_land() {
    for dir in AttackDir::ALL {
        let (mut b, e) = duel(Class::Knight, Class::Archer);
        let events = blow(&mut b, dir);
        assert!(
            events.iter().any(|ev| matches!(ev, Event::Hit { attacker, victim, .. } if *attacker == b.player && *victim == e)),
            "{dir:?}: {events:?}"
        );
        assert!(
            b.soldiers[e].health < 85.0 || !b.soldiers[e].alive,
            "{dir:?}"
        );
    }
}

#[test]
fn a_raised_shield_stops_a_blow() {
    let (mut b, e) = duel(Class::Knight, Class::Knight);
    b.soldiers[e].action = Action::Block {
        dir: AttackDir::Overhead,
        t: 0.5,
    };
    let events = blow(&mut b, AttackDir::Overhead);
    assert!(
        events
            .iter()
            .any(|ev| matches!(ev, Event::Blocked { shield: true, .. })),
        "{events:?}"
    );
    assert!(b.soldiers[e].health >= 100.0, "the shield took the blow");
    assert!(
        matches!(
            b.player().action,
            Action::Recover { bounced: true, .. } | Action::Idle
        ),
        "the blow rebounds"
    );
}

#[test]
fn a_parry_must_match_the_blow() {
    // Without a shield, a block toward the wrong side does not stop the blow.
    let (mut b, e) = duel(Class::Knight, Class::Ghulam);
    b.soldiers[e].action = Action::Block {
        dir: AttackDir::Overhead,
        t: 0.5,
    };
    let events = blow(&mut b, AttackDir::Right);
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
    b.soldiers[e].action = Action::Block {
        dir: AttackDir::Overhead,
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
    let back = b.soldiers[e].pos - Vec3::Z * 14.0;
    let back = Vec3::new(back.x, b.terrain.height(back.x, back.z) + 0.05, back.z);
    b.soldiers[e].pos = back;
    b.physics.place_soldier(b.soldiers[e].id, back);
    let mut events = Vec::new();
    let eye = b.player().eye();
    let chest = back + Vec3::Y * 1.2;
    let d = chest - eye;
    let pitch = (d.y / d.length()).asin() + 0.01;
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
    b.soldiers[e].action = Action::Block {
        dir: AttackDir::Left,
        t: 0.5,
    };
    let events = blow(&mut b, AttackDir::Right);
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
fn an_axe_splinters_a_shield() {
    let (mut b, e) = duel(Class::Ghulam, Class::Knight);
    b.soldiers[e].health = 1000.0;
    let mut broke = false;
    for _ in 0..8 {
        b.soldiers[e].action = Action::Block {
            dir: AttackDir::Overhead,
            t: 0.5,
        };
        let events = blow(&mut b, AttackDir::Overhead);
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
        b.soldiers[e].shield_hp
    );
    assert!(!b.soldiers[e].has_shield());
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
                attack_dir: Some(AttackDir::Overhead),
                ..Controls::default()
            },
            &mut events,
        );
        run(&mut b, 6, Controls::default(), &mut events);
        b.soldiers[e].action = Action::Block {
            dir: AttackDir::Overhead,
            t: 0.05,
        };
        let hp = b.soldiers[e].shield_hp;
        for _ in 0..25 {
            run(&mut b, 1, Controls::default(), &mut events);
            if events.iter().any(|ev| matches!(ev, Event::Blocked { .. })) {
                break;
            }
        }
        assert!(
            matches!(b.player().action, Action::Recover { bounced:true, dur, .. } if dur > 0.8),
            "{class:?} {events:?}"
        );
        assert!(matches!(b.soldiers[e].action, Action::Block { .. }));
        assert_eq!(b.soldiers[e].shield_hp, hp);
    }
}

#[test]
fn switch_to_melee_interrupts_reloading() {
    let (mut b, _) = duel(Class::Crossbowman, Class::Ghulam);
    b.soldiers[b.player].loaded = false;
    let mut events = Vec::new();
    run(&mut b, 2, Controls::default(), &mut events);
    assert!(matches!(b.player().action, Action::Reload { .. }));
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
    assert_eq!(b.player().wield, Wield::Melee);
    assert!(!b.player().loaded);
}

#[test]
fn only_secure_banners_replenish_ammunition() {
    for class in [Class::Crossbowman, Class::Archer] {
        let (mut b, e) = duel(class, Class::Ghulam);
        let team = b.player().team;
        let capacity = b.player().ammo;
        b.points[2].owner = Some(team);
        b.points[2].progress = 1.0;
        b.soldiers[b.player].ammo -= 1;
        let mut events = Vec::new();
        run(&mut b, 250, Controls::default(), &mut events);
        assert_eq!(b.player().ammo, capacity - 1);
        b.soldiers[e].alive = false;
        b.physics.remove_soldier(b.soldiers[e].id);
        run(&mut b, 500, Controls::default(), &mut events);
        assert_eq!(b.player().ammo, capacity);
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
