//! The advice on the screen is true: it names the danger that is there, and whoever does what it
//! says, and nothing else, gets the better of a seasoned foe.

use crusader_cues::coach::{Advice, Coach, Foe, Way, marks};
use crusader_sim::sandbox::{HALF, Round};
use crusader_sim::soldier::*;
use crusader_sim::{Battle, BattleConfig, Team};
use std::f32::consts::PI;

/// The player and one foe before him, `distance` apart.
fn duel(ours: Class, theirs: Class, distance: f32, passive: bool, seed: u64) -> Battle {
    Round {
        ours: vec![ours],
        theirs: vec![theirs],
        distance,
        passive,
        half: HALF,
        again: false,
    }
    .start(BattleConfig {
        player_team: Team::Crusaders,
        seed,
        difficulty: 0.55,
        ..BattleConfig::default()
    })
    .unwrap()
}

fn foe(b: &Battle) -> usize {
    b.soldiers
        .iter()
        .position(|s| s.vitals.alive && s.role.team != b.player().role.team)
        .unwrap()
}

/// What is marked and advised when the foe does this.
fn asked(b: &mut Battle, action: Action) -> (Foe, Option<Advice>) {
    let id = foe(b);
    b.soldiers.at_mut(id).hands.action = action;
    let mut coach = Coach::default();
    coach.watch(b, b.player);
    (coach.marks[0].foe, coach.advice)
}

#[test]
fn it_says_where_a_blow_comes_from() {
    let mut b = duel(Class::Hospitaller, Class::Mamluk, 2.0, true, 1);
    let blow = Action::Ready {
        dir: AttackDir::Slash(Side::RIGHT),
        t: 0.3,
    };
    // From his right it arrives on the player's left.
    let (foe, advice) = asked(&mut b, blow);
    let left = Foe::Strikes {
        guard: Side::LEFT,
        stab: false,
        now: true,
    };
    assert_eq!((foe, advice), (left, Some(Advice::Guard(Side::LEFT))));
    // Once the guard is there, nothing more is asked.
    let me = b.player;
    let guard = |dir| Action::Block { dir, t: 0.3 };
    b.soldiers.at_mut(me).hands.action = guard(Side::LEFT);
    assert_eq!(asked(&mut b, blow).1, None);
    b.soldiers.at_mut(me).hands.action = guard(Side::RIGHT);
    assert_eq!(asked(&mut b, blow).1, Some(Advice::Guard(Side::LEFT)));
    // No guard helps against a blow from behind.
    b.soldiers.at_mut(me).motion.yaw += PI;
    assert_eq!(asked(&mut b, blow).1, Some(Advice::Turn(Way::Behind)));
}

#[test]
fn it_shows_the_way_past_a_guard() {
    let guard = Action::Block {
        dir: Side::RIGHT,
        t: 0.3,
    };
    // A shield is kicked aside, a bare blade gone round.
    let mut b = duel(Class::Knight, Class::Mamluk, 2.0, true, 1);
    assert_eq!(asked(&mut b, guard).1, Some(Advice::Kick));
    let mut b = duel(Class::Hospitaller, Class::Ghulam, 2.0, true, 1);
    // Out of reach there is nothing to strike round yet.
    assert_eq!(asked(&mut b, guard).1, Some(Advice::Close));
    let (me, at) = (b.player, b.soldiers.at(foe(&b)).motion.pos);
    let from = b.soldiers.at(me).motion.pos;
    b.soldiers.at_mut(me).motion.pos = at + (from - at) * 0.75;
    let (_, advice) = asked(&mut b, guard);
    let Some(Advice::Around(side)) = advice else {
        panic!("{advice:?}");
    };
    assert!(!AttackDir::Slash(side).stopped_by(Side::RIGHT, b.rules.covers));
    let open = Action::Recover {
        t: 0.0,
        dur: 0.9,
        dir: AttackDir::Slash(Side::RIGHT),
        bounced: true,
    };
    assert_eq!(asked(&mut b, open), (Foe::Open, Some(Advice::Open)));
}

#[test]
fn an_archer_is_marked_only_while_he_aims_at_the_player() {
    let mut b = duel(Class::Knight, Class::Archer, 25.0, true, 1);
    let id = foe(&b);
    b.soldiers.at_mut(id).hands.action = Action::Aim { t: 0.5 };
    assert_eq!(marks(&b, b.player)[0].foe, Foe::Aims);
    b.soldiers.at_mut(id).motion.yaw += 0.3;
    assert!(marks(&b, b.player).is_empty());
}

/// Walks up to his man, faces him and does what he is told, but nothing else.
fn heed(b: &Battle, advice: Option<Advice>) -> Controls {
    let me = b.player();
    let to = b.soldiers.at(foe(b)).motion.pos - me.motion.pos;
    let mut c = Controls {
        yaw: (-to.x).atan2(-to.z),
        ..Controls::default()
    };
    if to.length() > me.melee().reach() * 0.9 {
        c.movement.y = 1.0;
    }
    match advice {
        Some(Advice::Guard(side)) => {
            c.block = true;
            c.block_dir = Some(side);
        }
        Some(Advice::Kick) => c.kick = true,
        Some(Advice::Around(side)) => {
            c.attack = true;
            c.attack_dir = Some(AttackDir::Slash(side));
        }
        Some(Advice::Answer | Advice::Open | Advice::Strike) => c.attack = true,
        Some(Advice::Breathe) => c.movement.y = -1.0,
        // Told nothing, he goes on with what he is at: a guard while the blow is still coming, a
        // blow until he is to let it go.
        None => match me.hands.action {
            Action::Block { dir, .. } => {
                c.block = b.threat(b.player).is_some();
                c.block_dir = Some(dir);
            }
            Action::Ready { .. } => c.attack = true,
            _ => {}
        },
        _ => {}
    }
    c
}

#[test]
fn whoever_heeds_it_wins() {
    let kits = [
        (Class::Knight, Class::Mamluk),
        (Class::Sergeant, Class::Spearman),
        (Class::Hospitaller, Class::Ghulam),
    ];
    let (mut won, mut lost) = (0, 0);
    for (ours, theirs) in kits {
        for seed in 0..12 {
            let mut b = duel(ours, theirs, 5.0, false, seed);
            let mut coach = Coach::default();
            while b.winner.is_none() && b.time < 60.0 {
                coach.watch(&b, b.player);
                b.player_controls = heed(&b, coach.advice);
                b.tick();
            }
            won += u32::from(b.winner == Some(Team::Crusaders));
            lost += u32::from(b.winner == Some(Team::Saracens));
        }
        println!("{ours:?}: won {won}, lost {lost} so far");
    }
    assert!(won >= 18 && won >= 3 * lost, "won {won}, lost {lost}");
}
