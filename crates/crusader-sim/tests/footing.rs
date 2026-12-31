//! Nobody hangs in the air: at the edge of the battlefield, between things and on other men a
//! soldier comes to stand, keeps a speed he could have walked at and gets away again.

use crusader_sim::battle::Event;
use crusader_sim::layout::{Block, BlockKind, Stone};
use crusader_sim::maps::MapId;
use crusader_sim::maths::Exact;
use crusader_sim::physics::Physics;
use crusader_sim::sandbox::{HALF, Round};
use crusader_sim::soldier::{Class, Controls, GALLOP, class_info};
use crusader_sim::{Battle, BattleConfig, Team};
use glam::{Vec2, Vec3};

/// What a second is in ticks.
const SECOND: usize = 60;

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
    /// How often he leapt, and how far his feet rose over where they were.
    jumps: usize,
    rise: f32,
}

fn span(b: &mut Battle, ticks: usize, controls: impl Fn(usize) -> Controls) -> Span {
    let mut span = Span::default();
    let from = b.player().motion.pos.y;
    for k in 0..ticks {
        b.player_controls = controls(k);
        b.tick();
        let you = b.player;
        span.jumps += b
            .events
            .drain(..)
            .filter(|e| matches!(e, Event::Jump { soldier } if *soldier == you))
            .count();
        let m = b.player().motion;
        span.rise = span.rise.max(m.pos.y - from);
        span.grounded += usize::from(m.grounded);
        span.fastest = span.fastest.max(Vec2::new(m.vel.x, m.vel.z).length());
        span.fall = span.fall.max(-m.vel.y);
        span.out = span.out.max(m.pos.x.abs().max(m.pos.z.abs()));
    }
    span
}

/// Standing still but for one leap.
fn leap(k: usize) -> Controls {
    Controls {
        jump: k < 2,
        ..Controls::default()
    }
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
    (MapId::Montgisard, Vec2::new(-162.0, 12.0), Vec2::NEG_X),
    (MapId::Jerusalem, Vec2::new(157.0, 110.0), Vec2::X),
    (MapId::Hattin, Vec2::new(-63.0, -162.0), Vec2::NEG_Y),
    (MapId::Beirut, Vec2::new(94.0, -157.0), Vec2::NEG_Y),
];

/// How far the player is beyond the edge that lies `out` of him, metres.
fn beyond(b: &Battle, out: Vec2) -> f32 {
    level(b).dot(out) - b.spec.play_half
}

/// Puts the player `by` beyond that edge from `at`, his feet `up` over the ground there.
fn put_beyond(b: &mut Battle, at: Vec2, out: Vec2, by: f32, up: f32) {
    let to = at + out * (b.spec.play_half - at.dot(out) + by);
    let feet = Vec3::new(to.x, b.terrain.height(to.x, to.y) + up, to.y);
    put(b, feet);
}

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
        let leaps = span(&mut b, SECOND, leap);
        // Whatever he presses: leaping against it too.
        let hops = span(&mut b, 4 * SECOND, |_| toward(out, true));
        span(&mut b, SECOND, |_| Controls::default());
        let from = level(&b);
        let back = span(&mut b, 10 * SECOND, |_| toward(-out, false));
        let way = (level(&b) - from).dot(-out);
        if against.out.max(hops.out) > half + 0.05
            || against.fastest.max(hops.fastest) > walks
            || rests.grounded < SECOND
            || rests.fastest > 1.0
            || leaps.jumps != 1
            || leaps.rise < 0.4
            || hops.jumps < 3
            || back.grounded < 10 * SECOND - 5
            || back.fastest > walks
            || way < 3.0
        {
            wrong.push(format!(
                "{map:?}: against the edge {against:?}, at rest {rests:?}, one leap {leaps:?}, \
                 leaping against it {hops:?}, back {way:.1} m {back:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Only a push takes a man over the edge, a hand's breadth. Wherever he is beyond it he comes
/// back at a walk, and from where nobody walks back he is stood on the field.
#[test]
fn a_man_beyond_the_edge_comes_back_at_a_walk() {
    let walks = class_info(Class::Knight).speed + 1.0;
    let mut wrong = Vec::new();
    for (map, at, out) in EDGES {
        for by in [0.3, 1.0, 1.9] {
            let mut b = alone(map, at);
            put_beyond(&mut b, at, out, by, 0.02);
            let back = span(&mut b, 2 * SECOND, |_| Controls::default());
            let rests = span(&mut b, SECOND, |_| Controls::default());
            if beyond(&b, out) > 0.01
                || back.fastest > walks
                || rests.grounded < SECOND
                || rests.fastest > 1.0
            {
                wrong.push(format!(
                    "{map:?}, {by} m beyond: ends {:+.2} m beyond after {back:?}, then {rests:?}",
                    beyond(&b, out)
                ));
            }
        }
        let mut b = alone(map, at);
        put_beyond(&mut b, at, out, 6.0, 0.5);
        let first = span(&mut b, 1, |_| Controls::default());
        let (stood, still) = (beyond(&b, out), *b.player().motion);
        let rests = span(&mut b, SECOND, |_| Controls::default());
        if stood > 0.0
            || still.vel != Vec3::ZERO
            || still.prev_pos != still.pos
            || first.fastest.max(rests.fastest) > 1.0
            || !b.player().motion.grounded
        {
            wrong.push(format!(
                "{map:?}, 6 m beyond: {stood:+.2} m beyond after a tick, {still:?}, then {rests:?}"
            ));
        }
        let mut b = alone(map, at);
        {
            let id = b.player().role.id;
            b.physics.remove_soldier(id);
            b.soldiers.at_mut(b.player).vitals.alive = false;
        }
        assert!(b.spawn_player(Class::Templar, b.points.len()));
        put_beyond(&mut b, at, out, 6.0, 0.5);
        let you = b.player;
        if let Some(horse) = &mut b.soldiers.at_mut(you).saddle.mount {
            horse.speed = GALLOP;
        }
        span(&mut b, 1, |_| Controls::default());
        let (stood, horse) = (beyond(&b, out), b.player().saddle.mount.map(|h| h.speed));
        let rests = span(&mut b, SECOND, |_| Controls::default());
        if stood > 0.0 || horse != Some(0.0) || rests.fastest > 1.0 {
            wrong.push(format!(
                "{map:?}, a rider 6 m beyond: {stood:+.2} m beyond after a tick, his horse at \
                 {horse:?} m/s, then {rests:?}"
            ));
        }
        let mut b = alone(map, at);
        put_beyond(&mut b, at, out, -10.0, -4.0);
        let first = span(&mut b, 3, |_| Controls::default());
        let stood = over(&b);
        let rests = span(&mut b, SECOND, |_| Controls::default());
        if !(-0.01..0.3).contains(&stood)
            || first.fastest.max(rests.fastest) > 1.0
            || !b.player().motion.grounded
        {
            wrong.push(format!(
                "{map:?}, 4 m under the ground: {stood:+.2} m over it after {first:?}, then {rests:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Riding at `to`: a horse is turned by its reins.
fn ride(b: &Battle, i: usize, to: Vec2) -> Controls {
    let yaw = (-to.x).angle(-to.y);
    let rein = b.soldiers.at(i).saddle.mount.map_or(0.0, |horse| {
        let off = yaw - horse.heading;
        let off = off - std::f32::consts::TAU * (off / std::f32::consts::TAU).round();
        (-off * 2.0).clamp(-1.0, 1.0)
    });
    Controls {
        movement: Vec2::new(rein, 1.0),
        sprint: true,
        yaw,
        ..Controls::default()
    }
}

/// A friend's horse ridden into a man who stands at the edge pushes him over it, a little on
/// every tick (a foe's would trample him, and that throws him up). He stays on his feet, is
/// pushed along no faster than the horse came, and comes back when it lets him.
#[test]
fn a_man_shoved_at_the_edge_stays_on_his_feet() {
    let mut wrong = Vec::new();
    for (map, at, out) in EDGES {
        let mut b = alone(map, at);
        span(&mut b, 3 * SECOND, |_| toward(out, false));
        span(&mut b, SECOND, |_| Controls::default());
        let rider = b.claim_human(Team::Crusaders).expect("a second man");
        assert!(b.spawn_as(rider, Class::Templar, b.points.len()));
        {
            let from = level(&b) - out * 9.0;
            let feet = Vec3::new(from.x, b.terrain.height(from.x, from.y) + 0.05, from.y);
            let mut o = b.soldiers.at_mut(rider);
            o.motion.pos = feet;
            o.motion.prev_pos = feet;
            o.motion.vel = Vec3::ZERO;
            b.physics.place_soldier(o.role.id, feet);
        }
        let (mut furthest, mut fastest, mut air) = (f32::MIN, 0f32, 0);
        for k in 0..10 * SECOND {
            let at_him = {
                let o = b.soldiers.at(rider).motion.pos;
                level(&b) - Vec2::new(o.x, o.z)
            };
            let c = ride(&b, rider, if k < 5 * SECOND { at_him } else { -out });
            b.soldiers.at_mut(rider).seat.controls = c;
            b.player_controls = Controls::default();
            b.tick();
            b.events.clear();
            let m = b.player().motion;
            furthest = furthest.max(beyond(&b, out));
            fastest = fastest.max(Vec2::new(m.vel.x, m.vel.z).length());
            air += usize::from(!m.grounded);
        }
        let rests = span(&mut b, SECOND, |_| Controls::default());
        if !b.player().vitals.alive
            || furthest > 0.5
            || fastest > GALLOP
            || air > 0
            || beyond(&b, out) > 0.01
            || rests.fastest > 1.0
        {
            wrong.push(format!(
                "{map:?}: at most {furthest:+.2} m beyond the edge at up to {fastest:.1} m/s, \
                 {air} ticks in the air, ends {:+.2} m beyond, then {rests:?}",
                beyond(&b, out)
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The edge stops a horse like a wall, and a soldier far from everybody, who walks in strides.
#[test]
fn a_rider_and_a_striding_man_stop_at_the_edge() {
    let mut wrong = Vec::new();
    for (map, at, out) in EDGES {
        let mut b = alone(map, at);
        {
            let id = b.player().role.id;
            b.physics.remove_soldier(id);
            b.soldiers.at_mut(b.player).vitals.alive = false;
        }
        assert!(b.spawn_player(Class::Templar, b.points.len()));
        put_beyond(&mut b, at, out, -12.0, 0.05);
        let half = b.spec.play_half;
        let you = b.player;
        let mut against = Span::default();
        for _ in 0..8 * SECOND {
            let c = ride(&b, you, out);
            let one = span(&mut b, 1, |_| c);
            against.grounded += one.grounded;
            against.out = against.out.max(one.out);
        }
        let horse = b.player().saddle.mount.map_or(f32::MAX, |h| h.speed);
        let rests = span(&mut b, SECOND, |_| Controls::default());
        let from = level(&b);
        for _ in 0..10 * SECOND {
            let c = ride(&b, you, -out);
            span(&mut b, 1, |_| c);
        }
        let way = (level(&b) - from).dot(-out);
        if against.out > half + 0.05
            || against.grounded < 8 * SECOND - 5
            || horse > 1.0
            || rests.fastest > 1.0
            || way < 20.0
        {
            wrong.push(format!(
                "{map:?}, riding: {against:?}, the horse at {horse:.1} m/s there, \
                 at rest {rests:?}, back {way:.1} m"
            ));
        }

        let mut b = alone(map, at - out * 3.0);
        b.soldiers.at_mut(b.player).role.is_player = false;
        let (mut strode, mut walked) = (0, Span::default());
        for _ in 0..8 * SECOND {
            let one = span(&mut b, 1, |_| toward(out, false));
            strode += b.paces().striding;
            walked.grounded += one.grounded;
            walked.fastest = walked.fastest.max(one.fastest);
            walked.out = walked.out.max(one.out);
        }
        if strode == 0
            || walked.out > half + 0.05
            || walked.grounded < 8 * SECOND - 5
            || walked.fastest > class_info(Class::Knight).speed + 1.0
        {
            wrong.push(format!("{map:?}, striding on {strode} ticks: {walked:?}"));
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
    let leaps = span(&mut b, SECOND, leap);
    assert!(
        leaps.jumps == 1 && leaps.rise > 0.4 && b.player().motion.grounded,
        "{leaps:?}"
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

/// Who comes down on another man slides off him, unless he lands on the very middle of his head:
/// there the physics holds him and calls it no ground either. Wherever he comes to rest, up there
/// or beside him, he stands, can leap and walks away.
#[test]
fn a_man_who_comes_down_on_another_steps_off() {
    for beside in [Vec2::new(0.15, 0.02), Vec2::ZERO] {
        comes_down_on_another(beside);
    }
}

fn comes_down_on_another(beside: Vec2) {
    let mut b = lists(|_| Vec::new());
    let foe = b
        .soldiers
        .iter()
        .find(|s| s.vitals.alive && s.role.id as usize != b.player)
        .map(|s| s.motion.pos)
        .expect("the foe of the round");
    put(&mut b, foe + Vec3::new(beside.x, 2.6, beside.y));
    let lands = span(&mut b, 2 * SECOND, |_| Controls::default());
    // From 2.6 m a free fall ends at 9.7 m/s.
    assert!(lands.fall < 11.0, "{lands:?}");
    let on = over(&b);
    let rests = span(&mut b, SECOND, |_| Controls::default());
    assert!(
        rests.grounded == SECOND && rests.fall < 0.5,
        "{on:.2} m up: {lands:?}, then {rests:?}"
    );
    let leaps = span(&mut b, SECOND, leap);
    assert!(
        leaps.jumps == 1 && leaps.rise > 0.4 && b.player().motion.grounded,
        "{on:.2} m up: {leaps:?}"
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

/// One wall of two that meet at `at` under `angle` and open towards -x, the one on `side` (-1 or
/// 1): its middle, its yaw and the way square into its face.
fn side_of_a_corner(at: Vec2, angle: f32, side: f32) -> (Vec2, f32, Vec2) {
    let (sin, cos) = (side * angle / 2.0).sine_cosine();
    let along = Vec2::new(-cos, -sin);
    let into = Vec2::new(-along.y, along.x) * side;
    (
        at + along * 1.5 + into * 0.3,
        (-along.y).angle(along.x),
        into,
    )
}

/// In a narrow corner of two walls a man in the air stayed up there for as long as he pressed
/// against one of them. He falls like anywhere else, whichever wall he presses against.
#[test]
fn a_man_who_presses_against_a_wall_in_a_corner_comes_down() {
    let corner = Vec2::new(10.0, 0.0);
    let angle = 45f32.to_radians();
    let mut b = lists(|ground| {
        [-1.0, 1.0]
            .map(|side| {
                let (middle, yaw, _) = side_of_a_corner(corner, angle, side);
                wall(
                    Vec3::new(middle.x, ground + 1.0, middle.y),
                    Vec3::new(1.5, 2.0, 0.3),
                    yaw,
                )
            })
            .to_vec()
    });
    let ground = b.terrain.height(corner.x, corner.y);
    // He walks in until both walls stop him.
    put(&mut b, Vec3::new(8.0, ground + 0.03, 0.0));
    span(&mut b, 2 * SECOND, |_| toward(Vec2::X, false));
    span(&mut b, SECOND / 3, |_| Controls::default());
    let stood = b.player().motion.pos;
    assert!(
        level(&b).distance(corner) < 0.9 && over(&b) < 0.05,
        "not in the corner: at {}, {:.2} m up",
        level(&b),
        over(&b)
    );
    for side in [-1.0, 1.0] {
        let (_, _, into) = side_of_a_corner(corner, angle, side);
        put(&mut b, stood + Vec3::Y * 1.5);
        // From 1.5 m a free fall takes 23 ticks and ends at 6.9 m/s.
        let falls = span(&mut b, SECOND, |_| toward(into, false));
        assert!(
            over(&b) < 0.05 && b.player().motion.grounded && falls.fall > 6.0,
            "pressing against the wall on side {side}: {:.2} m up after {falls:?}",
            over(&b)
        );
        assert!(
            level(&b).distance(corner) < 0.9,
            "out of the corner: at {}",
            level(&b)
        );
    }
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
    let leaps = span(&mut b, SECOND / 2, leap);
    // Up 0.2 m to the beam and down again; a free leap takes 32 ticks.
    let air = SECOND / 2 - leaps.grounded;
    assert!((4..=16).contains(&air), "{air} ticks in the air: {leaps:?}");
    assert!(over(&b) < 0.05, "{:.2} m up after {leaps:?}", over(&b));
}
