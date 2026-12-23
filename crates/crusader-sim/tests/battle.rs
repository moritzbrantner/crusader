//! Whole battles run headless: the armies meet, fight, take banners and bleed tickets.

use crusader_sim::battle::{Event, TICK};
use crusader_sim::maps::MapId;
use crusader_sim::maths::Exact;
use crusader_sim::{Battle, BattleConfig, Team};

fn run(map: MapId, seconds: f32) -> (Battle, Stats) {
    let mut battle = Battle::new(BattleConfig {
        map,
        army_size: 40,
        seed: 3,
        ..BattleConfig::default()
    });
    let mut stats = Stats::default();
    let ticks = (seconds / TICK) as usize;
    let start = std::time::Instant::now();
    for _ in 0..ticks {
        battle.tick();
        for e in battle.events.drain(..) {
            match e {
                Event::Hit { ranged, .. } => {
                    if ranged {
                        stats.missile_hits += 1
                    } else {
                        stats.melee_hits += 1
                    }
                }
                Event::Blocked { .. } => stats.blocks += 1,
                Event::Death { .. } => stats.deaths += 1,
                Event::Captured { .. } => stats.captures += 1,
                Event::Shot { .. } => stats.shots += 1,
                Event::Swing { .. } => stats.swings += 1,
                _ => {}
            }
        }
        if battle.winner.is_some() {
            break;
        }
    }
    stats.ms_per_tick = start.elapsed().as_secs_f64() * 1000.0 / ticks as f64;
    eprintln!(
        "{map:?}: {stats:?} tickets {:?} alive {} / {}",
        battle.tickets,
        battle.alive_count(Team::Crusaders),
        battle.alive_count(Team::Saracens)
    );
    for p in &battle.points {
        eprintln!(
            "  {} owner {:?} progress {:.2}",
            p.name, p.owner, p.progress
        );
    }
    (battle, stats)
}

#[derive(Debug, Default)]
struct Stats {
    melee_hits: u32,
    missile_hits: u32,
    blocks: u32,
    deaths: u32,
    captures: u32,
    shots: u32,
    swings: u32,
    ms_per_tick: f64,
}

#[test]
fn armies_meet_and_fight() {
    let (battle, stats) = run(MapId::Hattin, 150.0);
    assert!(stats.swings > 50, "soldiers swing: {stats:?}");
    assert!(stats.melee_hits > 10, "blows land: {stats:?}");
    assert!(stats.shots > 10, "missiles fly: {stats:?}");
    assert!(stats.deaths > 5, "soldiers die: {stats:?}");
    assert!(stats.blocks > 3, "blows are blocked: {stats:?}");
    assert!(stats.captures > 0, "banners change hands: {stats:?}");
    assert!(
        battle.tickets[0] < battle.start_tickets[0] && battle.tickets[1] < battle.start_tickets[1]
    );
}

#[test]
fn every_map_builds_and_runs() {
    for map in MapId::ALL {
        let (battle, stats) = run(map, 40.0);
        assert!(
            battle.soldiers.iter().filter(|s| s.vitals.alive).count() > 40,
            "{map:?}"
        );
        assert!(stats.swings + stats.shots > 0, "{map:?} {stats:?}");
    }
}

#[test]
fn cavalry_charges() {
    let mut battle = Battle::new(BattleConfig {
        map: MapId::Arsuf,
        army_size: 48,
        seed: 9,
        ..BattleConfig::default()
    });
    let mounted = battle.soldiers.iter().filter(|s| s.saddle.mount.is_some());
    let riders = mounted.count();
    assert!(riders >= 10, "both armies field horsemen: {riders}");
    let mut lance_hits = 0;
    let mut horse_hits = 0;
    let mut max_speed = 0.0f32;
    for _ in 0..(120.0 / TICK) as usize {
        battle.tick();
        for s in &battle.soldiers {
            if let Some(m) = s.saddle.mount {
                max_speed = max_speed.max(m.speed);
            }
        }
        for e in battle.events.drain(..) {
            if let Event::Hit { attacker, part, .. } = e {
                if part == crusader_sim::soldier::BodyPart::Horse {
                    horse_hits += 1;
                }
                if battle.soldiers.at(attacker).saddle.mount.is_some() {
                    lance_hits += 1;
                }
            }
        }
    }
    eprintln!(
        "riders {riders}, top speed {max_speed:.1}, blows from horseback {lance_hits}, horses struck {horse_hits}"
    );
    assert!(max_speed > 6.0, "horses gallop");
    assert!(lance_hits > 3, "riders strike");
}

#[test]
fn men_follow_the_player() {
    let mut battle = Battle::new(BattleConfig {
        map: MapId::Montgisard,
        army_size: 32,
        seed: 4,
        ..BattleConfig::default()
    });
    let camp = battle.points.len();
    assert!(battle.spawn_player(crusader_sim::soldier::Class::Knight, camp));
    for _ in 0..60 {
        battle.tick();
    }
    let heard = battle.order(crusader_sim::ai::Order::FollowMe);
    assert!(heard > 0, "men in the camp hear the order");
    let followers: Vec<usize> = (0..battle.soldiers.len())
        .filter(|&i| battle.soldiers.at(i).brain.order.is_some())
        .collect();
    // The player walks off toward the middle of the field; his men come along.
    for _ in 0..(20.0 / TICK) as usize {
        let to = -battle.player().motion.pos;
        battle.player_controls = crusader_sim::soldier::Controls {
            yaw: (-to.x).angle(-to.z),
            movement: glam::Vec2::new(0.0, 1.0),
            ..Default::default()
        };
        battle.tick();
    }
    let leader = battle.player().motion.pos;
    let living = || {
        followers
            .iter()
            .map(|&i| battle.soldiers.at(i))
            .filter(|s| s.vitals.alive)
    };
    let near = living()
        .filter(|s| (s.motion.pos - leader).length() < 15.0)
        .count();
    let alive = living().count();
    eprintln!("{near} of {alive} followers within 15 m");
    assert!(
        near * 2 >= alive,
        "most followers keep up: {near} of {alive}"
    );
}

#[test]
fn every_banner_can_be_reached_from_both_camps() {
    for map in MapId::ALL {
        let b = Battle::new(BattleConfig {
            map,
            army_size: 4,
            ..BattleConfig::default()
        });
        for (k, p) in b.points.iter().enumerate() {
            for base in b.spec.bases {
                let d = b.nav.distance(p.field, base);
                assert!(
                    d.is_some(),
                    "{map:?}: {} unreachable from camp {base:?}",
                    p.name
                );
                let _ = k;
            }
        }
    }
}

/// `cargo test --release -p crusader-sim --test battle time_deployment -- --ignored --nocapture`
#[test]
#[ignore = "release benchmark"]
fn time_deployment() {
    for map in MapId::ALL {
        let config = BattleConfig {
            map,
            ..BattleConfig::default()
        };
        let best = (0..21)
            .map(|_| {
                let start = std::time::Instant::now();
                std::hint::black_box(Battle::new(config));
                start.elapsed()
            })
            .min()
            .unwrap();
        eprintln!("{map:?}: {best:.1?}");
    }
}
