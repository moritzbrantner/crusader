//! The same seed and the same inputs fight the same battle, to the bit.

use std::collections::hash_map::DefaultHasher;
use std::hash::Hasher;

use crusader_sim::battle::Event;
use crusader_sim::maps::MapId;
use crusader_sim::maths::Exact;
use crusader_sim::soldier::{AttackDir, Controls, Side};
use crusader_sim::wire::encode_snapshot;
use crusader_sim::{Battle, BattleConfig};
use glam::Vec2;

/// Fights `ticks` of a battle with a person in it, who walks to the first banner swinging, and
/// fingerprints every snapshot along the way.
fn fingerprint(map: MapId, ticks: u64) -> u64 {
    let mut b = Battle::new(BattleConfig {
        map,
        army_size: 60,
        seed: 5,
        ..BattleConfig::default()
    });
    let class = b.player_class;
    b.spawn_player(class, b.points.len());
    let mut hash = DefaultHasher::new();
    for tick in 0..ticks {
        let to = b.points[0].pos - b.player().motion.pos;
        b.player_controls = Controls {
            yaw: (-to.x).angle(-to.z),
            movement: Vec2::Y,
            sprint: true,
            attack: tick % 50 < 30,
            attack_dir: Some(AttackDir::Slash(Side::RIGHT)),
            ..Controls::default()
        };
        b.tick();
        let events = std::mem::take(&mut b.events);
        hash.write(&encode_snapshot(&b, tick, &[], &events));
    }
    hash.finish()
}

#[test]
fn the_same_battle_twice_is_the_same_to_the_bit() {
    for map in [MapId::Hattin, MapId::Jerusalem] {
        assert_eq!(fingerprint(map, 1500), fingerprint(map, 1500), "{map:?}");
    }
}

/// Soldiers move on several threads; how many makes no difference.
#[test]
fn any_number_of_threads_fights_the_same_battle() {
    let shared = fingerprint(MapId::Kerak, 900);
    for threads in [1, 2, 4, 8] {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build();
        let print = pool.unwrap().install(|| fingerprint(MapId::Kerak, 900));
        assert_eq!(print, shared, "{threads} threads");
    }
}

/// Battles fought at once share the threads that move soldiers, and nothing else.
#[test]
fn battles_side_by_side_come_out_like_one_alone() {
    let alone = fingerprint(MapId::Acre, 900);
    for threads in [2, 7] {
        let together: Vec<u64> = std::thread::scope(|scope| {
            let fights: Vec<_> = (0..threads)
                .map(|_| scope.spawn(|| fingerprint(MapId::Acre, 900)))
                .collect();
            fights.into_iter().map(|f| f.join().unwrap()).collect()
        });
        assert!(together.iter().all(|f| *f == alone), "{threads} threads");
    }
}

/// A soldier's id is its place among the enlisted for the whole battle, through every death
/// and return: nobody else ever takes it.
#[test]
fn a_soldier_keeps_its_id_through_death_and_return() {
    let mut b = Battle::new(BattleConfig {
        army_size: 40,
        seed: 3,
        ..BattleConfig::default()
    });
    let enlisted = |b: &Battle| -> Vec<_> {
        b.soldiers
            .iter()
            .map(|s| (s.role.id, s.role.team, s.persona.name.clone()))
            .collect()
    };
    let before = enlisted(&b);
    assert!(before.iter().zip(0..).all(|(s, k)| s.0 == k));
    let mut back = 0;
    for _ in 0..60 * 120 {
        b.tick();
        for e in b.events.drain(..) {
            if let Event::Spawn { soldier } = e {
                assert!(b.soldiers.at(soldier).record.deaths > 0);
                back += 1;
            }
        }
    }
    assert!(back > 10, "{back} came back");
    assert_eq!(enlisted(&b), before);
}
