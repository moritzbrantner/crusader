//! Soldiers get where they walk to.

use crusader_sim::maps::MapId;
use crusader_sim::maths::Exact;
use crusader_sim::soldier::{Class, Controls};
use crusader_sim::{Battle, BattleConfig};
use glam::{Vec2, Vec3};

/// Places where a man on his way to a banner brushes along a wall, a trunk or a rock up a gentle
/// rise: the map, where he stands and the banner. He used to stop dead there.
const BESIDE_WALLS: [(MapId, Vec2, usize); 8] = [
    (MapId::Hattin, Vec2::new(40.425, 91.975), 2),
    (MapId::Arsuf, Vec2::new(25.916, 31.988), 0),
    (MapId::Acre, Vec2::new(-1.589, -119.823), 1),
    (MapId::Montgisard, Vec2::new(-93.437, 2.751), 3),
    (MapId::Kerak, Vec2::new(-149.880, -70.511), 3),
    (MapId::Jerusalem, Vec2::new(36.399, 89.320), 1),
    (MapId::Jaffa, Vec2::new(-95.735, -2.328), 1),
    (MapId::Beirut, Vec2::new(81.155, 26.638), 1),
];

/// A field with nobody on it but the player, standing at `at`.
fn alone(map: MapId, at: Vec2) -> Battle {
    let mut b = Battle::new(BattleConfig {
        map,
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
    b.next_wave = [f32::MAX; 2];
    assert!(b.spawn_player(Class::Knight, b.points.len()));
    let feet = Vec3::new(at.x, b.terrain.height(at.x, at.y) + 0.02, at.y);
    let mut you = b.soldiers.at_mut(b.player);
    you.motion.pos = feet;
    you.motion.prev_pos = feet;
    b.physics.place_soldier(you.role.id, feet);
    b
}

#[test]
fn a_man_walks_on_uphill_beside_a_wall() {
    let mut stopped = Vec::new();
    for (map, at, banner) in BESIDE_WALLS {
        let mut b = alone(map, at);
        let here = |b: &Battle| Vec2::new(b.player().motion.pos.x, b.player().motion.pos.z);
        for _ in 0..60 * 5 {
            let to = b.nav.direction(banner, here(&b)).unwrap_or(Vec2::ZERO);
            b.player_controls = Controls {
                yaw: (-to.x).angle(-to.y),
                movement: Vec2::Y,
                ..Controls::default()
            };
            b.tick();
        }
        let way = here(&b).distance(at);
        if way < 5.0 {
            stopped.push(format!("{map:?}: {way:.1} m in 5 s from {at}"));
        }
    }
    assert!(stopped.is_empty(), "{stopped:#?}");
}
