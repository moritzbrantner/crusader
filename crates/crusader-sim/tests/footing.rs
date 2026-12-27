//! Nobody hangs in the air: at the edge of the battlefield, between things and on other men a
//! soldier comes to stand, keeps a speed he could have walked at and gets away again.

use crusader_sim::battle::TICK;
use crusader_sim::layout::{Block, BlockKind, Stone};
use crusader_sim::maps::MapId;
use crusader_sim::maths::Exact;
use crusader_sim::physics::Physics;
use crusader_sim::sandbox::{HALF, Round};
use crusader_sim::soldier::{Class, Controls, class_info};
use crusader_sim::{Battle, BattleConfig};
use glam::{Vec2, Vec3};

/// What a second is in ticks.
const SECOND: usize = (1.0 / TICK) as usize;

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
    put(&mut b, feet);
    b
}

/// The player and a foe who only stands there, on level ground with `blocks` built on it: they
/// are given the height of the ground.
fn lists(blocks: impl Fn(f32) -> Vec<Block>) -> Battle {
    let mut b = Round {
        ours: vec![Class::Knight],
        theirs: vec![Class::Sergeant],
        distance: 8.0,
        passive: true,
        half: HALF,
        again: false,
    }
    .start(BattleConfig::default())
    .unwrap();
    let mut layout = b.layout.clone();
    layout.blocks.extend(blocks(b.terrain.height(0.0, 0.0)));
    b.physics = Physics::new(&b.terrain, &layout);
    let standing: Vec<_> = b
        .soldiers
        .iter()
        .filter(|s| s.vitals.alive)
        .map(|s| (s.role.id, s.motion.pos))
        .collect();
    for (id, feet) in standing {
        b.physics.place_soldier(id, feet);
    }
    b
}

fn wall(center: Vec3, half: Vec3, yaw: f32) -> Block {
    Block {
        center,
        half,
        yaw,
        stone: Stone::Ashlar,
        kind: BlockKind::Wall,
        solid: true,
    }
}

/// Puts the player with his feet at `feet`, at rest and in the air.
fn put(b: &mut Battle, feet: Vec3) {
    let mut you = b.soldiers.at_mut(b.player);
    you.motion.pos = feet;
    you.motion.prev_pos = feet;
    you.motion.vel = Vec3::ZERO;
    you.motion.grounded = false;
    b.physics.place_soldier(you.role.id, feet);
}

/// Walking towards `to`.
fn toward(to: Vec2, jump: bool) -> Controls {
    Controls {
        yaw: (-to.x).angle(-to.y),
        movement: Vec2::Y,
        jump,
        ..Controls::default()
    }
}

/// What the player did over some ticks.
#[derive(Debug, Default)]
struct Span {
    /// Ticks he stood.
    grounded: usize,
    /// His highest speed over the ground and his fastest fall, m/s.
    fastest: f32,
    fall: f32,
    /// The furthest he was out along either axis, metres.
    out: f32,
}

fn span(b: &mut Battle, ticks: usize, controls: impl Fn(usize) -> Controls) -> Span {
    let mut span = Span::default();
    for k in 0..ticks {
        b.player_controls = controls(k);
        b.tick();
        b.events.clear();
        let m = b.player().motion;
        span.grounded += usize::from(m.grounded);
        span.fastest = span.fastest.max(Vec2::new(m.vel.x, m.vel.z).length());
        span.fall = span.fall.max(-m.vel.y);
        span.out = span.out.max(m.pos.x.abs().max(m.pos.z.abs()));
    }
    span
}

fn level(b: &Battle) -> Vec2 {
    let p = b.player().motion.pos;
    Vec2::new(p.x, p.z)
}

/// How far the player's feet are over the ground.
fn over(b: &Battle) -> f32 {
    let p = b.player().motion.pos;
    p.y - b.terrain.height(p.x, p.z)
}

/// Places where the ground falls away outward at the battlefield's edge: the map, a spot 3 m
/// inside and the way out. A man who walked against the edge there was put back into the slope
/// on every tick, which the physics undid; that became speed, hundreds of metres a second, and he
/// never stood again whatever he pressed.
const EDGES: [(MapId, Vec2, Vec2); 5] = [
    (MapId::Kerak, Vec2::new(-114.0, 157.0), Vec2::Y),
    (MapId::Montgisard, Vec2::new(-162.0, -91.0), Vec2::NEG_X),
    (MapId::Jerusalem, Vec2::new(157.0, 110.0), Vec2::X),
    (MapId::Hattin, Vec2::new(-63.0, -162.0), Vec2::NEG_Y),
    (MapId::Beirut, Vec2::new(94.0, -157.0), Vec2::NEG_Y),
];

#[test]
fn a_man_at_the_edge_of_the_battlefield_stands_and_walks_back() {
    let walks = class_info(Class::Knight).speed + 1.0;
    let mut wrong = Vec::new();
    for (map, at, out) in EDGES {
        let mut b = alone(map, at);
        let half = b.spec.play_half;
        let against = span(&mut b, 4 * SECOND, |_| toward(out, false));
        span(&mut b, SECOND, |_| Controls::default());
        let rests = span(&mut b, SECOND, |_| Controls::default());
        let from = level(&b);
        let back = span(&mut b, 10 * SECOND, |_| toward(-out, true));
        let way = (level(&b) - from).dot(-out);
        if against.out > half + 0.05
            || against.fastest > walks
            || rests.grounded < SECOND - 5
            || rests.fastest > 1.0
            || back.fastest > walks
            || way < 20.0
        {
            wrong.push(format!(
                "{map:?}: against the edge {against:?}, at rest {rests:?}, back {way:.1} m {back:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Two walls along z whose faces are `gap` apart about `x`, their tops `top` over `ground`.
fn slot(x: f32, ground: f32, gap: f32, top: f32) -> Vec<Block> {
    let half = Vec3::new(0.3, top / 2.0 + 0.5, 3.0);
    [-1.0, 1.0]
        .map(|side| {
            wall(
                Vec3::new(
                    x + side * (gap / 2.0 + half.x),
                    ground + top / 2.0 - 0.5,
                    0.0,
                ),
                half,
                0.0,
            )
        })
        .to_vec()
}

/// Narrower than he is, a slot between two walls catches a man who comes down on it by the round
/// of his feet, on both edges. The physics calls that no ground; he stands there all the same,
/// and walks to its end and down.
#[test]
fn a_man_caught_between_two_walls_stands_and_walks_out() {
    let mut b = lists(|ground| slot(10.0, ground, 0.6, 3.0));
    let ground = b.terrain.height(10.0, 0.0);
    put(&mut b, Vec3::new(10.0, ground + 3.6, 0.1));
    let falls = span(&mut b, SECOND, |_| Controls::default());
    let rests = span(&mut b, SECOND, |_| Controls::default());
    assert!(over(&b) > 2.0, "he fell through: {:.2} m up", over(&b));
    assert_eq!(rests.grounded, SECOND, "caught: {falls:?}, then {rests:?}");
    assert!(
        falls.fall < 8.0 && rests.fall < 0.5,
        "{falls:?}, then {rests:?}"
    );
    let out = span(&mut b, 6 * SECOND, |_| toward(Vec2::Y, false));
    assert!(
        over(&b) < 0.1 && b.player().motion.grounded && level(&b).y > 3.0,
        "{:.2} m up at {} after {out:?}",
        over(&b),
        level(&b)
    );
    assert!(
        out.fastest < class_info(Class::Knight).speed + 1.0,
        "{out:?}"
    );
}

/// On another man's shoulders the physics holds a man and calls it no ground either. He steps
/// off like off anything else, at a walk.
#[test]
fn a_man_who_comes_down_on_another_steps_off() {
    let mut b = lists(|_| Vec::new());
    let foe = b
        .soldiers
        .iter()
        .find(|s| s.vitals.alive && s.role.id as usize != b.player)
        .map(|s| s.motion.pos)
        .expect("the foe of the round");
    put(&mut b, foe + Vec3::new(0.15, 2.6, 0.02));
    let lands = span(&mut b, 2 * SECOND, |_| Controls::default());
    assert!(lands.fall < 6.0, "{lands:?}");
    let on = over(&b);
    let rests = span(&mut b, SECOND, |_| Controls::default());
    assert!(
        rests.grounded == SECOND && rests.fall < 0.5,
        "{on:.2} m up: {lands:?}, then {rests:?}"
    );
    let off = span(&mut b, 2 * SECOND, |_| toward(Vec2::X, false));
    assert!(
        over(&b) < 0.1 && b.player().motion.grounded,
        "{:.2} m up after {off:?}",
        over(&b)
    );
    assert!(
        off.fastest < class_info(Class::Knight).speed + 1.0,
        "{off:?}"
    );
}

/// What stops a leap takes its speed: under a low beam he does not stay up against it.
#[test]
fn a_man_who_leaps_under_a_beam_comes_straight_down() {
    let mut b = lists(|ground| {
        vec![wall(
            Vec3::new(10.0, ground + 2.3, 0.0),
            Vec3::new(1.5, 0.3, 1.5),
            0.0,
        )]
    });
    let ground = b.terrain.height(10.0, 0.0);
    put(&mut b, Vec3::new(10.0, ground + 0.03, 0.0));
    span(&mut b, SECOND / 2, |_| Controls::default());
    let jump = |k| Controls {
        jump: k < 3,
        ..Controls::default()
    };
    let leaps = span(&mut b, SECOND / 2, jump);
    // Up 0.2 m to the beam and down again; a free leap takes 32 ticks.
    let air = SECOND / 2 - leaps.grounded;
    assert!((4..=16).contains(&air), "{air} ticks in the air: {leaps:?}");
    assert!(over(&b) < 0.05, "{:.2} m up after {leaps:?}", over(&b));
}
