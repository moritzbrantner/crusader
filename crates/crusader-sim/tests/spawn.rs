//! Soldiers take the field on free ground: nobody inside a wall or another man, and so nobody
//! thrown out of one on the next tick.

use crusader_sim::battle::Event;
use crusader_sim::maps::MapId;
use crusader_sim::physics::{RIDER_RADIUS, SOLDIER_RADIUS};
use crusader_sim::{Battle, BattleConfig};
use glam::{Vec2, Vec3};

fn flat(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

/// Checks soldier `id`, who has just taken the field, against the walls and everyone else.
fn stands_free(b: &Battle, id: usize) {
    let map = b.config.map;
    let radius = |id: usize| match b.soldiers.at(id).saddle.mount {
        Some(_) => RIDER_RADIUS,
        None => SOLDIER_RADIUS,
    };
    let pos = b.soldiers.at(id).motion.pos;
    for wall in b.layout.blocks.iter().filter(|w| w.solid) {
        let beside = pos.y + 0.5 < wall.top() && pos.y + 1.8 > wall.center.y - wall.half.y;
        assert!(
            !beside || !wall.contains_xz(flat(pos), 0.0),
            "{map:?}: {id} in a {:?} at {pos}",
            wall.kind
        );
    }
    for other in &b.soldiers {
        let other_id = other.role.id as usize;
        let apart = other.motion.pos - pos;
        if other_id != id && other.vitals.alive && apart.y.abs() < 1.5 {
            assert!(
                flat(apart).length() > radius(id) + radius(other_id) - 0.01,
                "{map:?}: {id} and {other_id} {} m apart",
                flat(apart).length()
            );
        }
    }
}

#[test]
fn nobody_takes_the_field_inside_a_wall_or_another_man() {
    for map in MapId::ALL {
        let mut b = Battle::new(BattleConfig {
            map,
            army_size: 200,
            seed: 11,
            ..BattleConfig::default()
        });
        let deployed: Vec<usize> = (0..b.soldiers.len())
            .filter(|&id| b.soldiers.at(id).vitals.alive)
            .collect();
        for &id in &deployed {
            stands_free(&b, id);
        }
        let mut fresh = deployed;
        let mut waves = 0;
        for _ in 0..60 * 45 {
            b.tick();
            // The first tick only lets them down onto the ground.
            for id in fresh.drain(..) {
                let s = b.soldiers.at(id);
                let moved = s.motion.pos - s.motion.prev_pos;
                assert!(
                    !s.vitals.alive || moved.length() < 0.15,
                    "{map:?}: {id} thrown {moved} on his first tick"
                );
            }
            for e in b.events.drain(..) {
                if let Event::Spawn { soldier } = e {
                    fresh.push(soldier);
                }
            }
            waves += fresh.len();
            for &id in &fresh {
                stands_free(&b, id);
            }
        }
        assert!(waves > 0, "{map:?}: {waves} came back");
    }
}
