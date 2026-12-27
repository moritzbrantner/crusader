//! Cheaper feet for soldiers nobody stands near.
//!
//! Moving a capsule through the world is most of a tick's cost. A soldier far from every person
//! therefore moves in strides: the physics sweeps its capsule once for [`STRIDE`] ticks of
//! walking, against the same walls, ground and soldiers as any other move, and the soldier then
//! glides to where the capsule stands. At the end of a stride it stands exactly there, and only
//! there does it take up full movement again, so nothing jumps and nobody ends up in a wall or
//! in another soldier.
//!
//! The glide is a straight line, so strides are only for [`Open`] ground with no enemy in reach;
//! everywhere else a far soldier moves in full like the rest.
//!
//! Who strides follows from the simulation alone: where the people's soldiers are, the tick and
//! the soldier's id. A battle without people in the field is far from everyone, so all of it
//! may stride. That is deliberate: a hosted field that waits for players costs its host less, and
//! the headless battles exercise this path. A demo's leading soldier counts as a person.

use bevy_ecs::component::Component;
use glam::{Vec2, Vec3};

use crate::army::Army;
use crate::battle::Grid;
use crate::layout::Layout;
use crate::nav::{NAV_CELL, Nav};
use crate::terrain::Terrain;

/// Soldiers this near a person move in full, metres.
pub const NEAR: f32 = 45.0;
/// A soldier moving in full strides again beyond this, metres.
pub const FAR: f32 = 55.0;
/// Ticks a far soldier walks on one sweep.
pub const STRIDE: u32 = 4;
/// An enemy this close ends the strides, metres.
pub const CONTACT: f32 = 6.0;
/// How far open ground keeps from walls, steps and great rocks, metres: the longest stride (a
/// gallop's 0.6), a rider's girth and the rounding to a navigation cell. A trunk or a crate does
/// not close the ground: the sweep stops at it or slides round, and the glide cuts that corner
/// by a few centimetres.
const CLEARANCE: f32 = 2.7;
/// Props wider than this close the ground, as they do for navigation, metres.
const GREAT: f32 = 0.9;
/// The gentlest slope that is no open ground, as its normal's height. The controller follows the
/// ground 0.45 down a move; much steeper than this a galloping stride would leave it.
const LEVEL: f32 = 0.83;
/// The steepest climb a man afoot strides up, rise over run. Full movement slows him on every
/// tick of a climb, and on a steep one a stride would outrun it.
pub const CLIMB: f32 = 0.15;
/// Feet this far off the terrain stand on something else.
const ON_GROUND: f32 = 0.3;

/// A soldier's strides.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct Stride {
    pub far: bool,
    /// Ticks until it stands where its capsule does.
    pub left: u32,
    /// Ticks in a row that something it does not stand on has kept it from falling.
    pub held: u8,
}

/// How the last tick moved the living.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Paces {
    /// In full, near a person.
    pub near: u32,
    /// In full, far from everyone: in contact, off open ground or waiting for their turn.
    pub far_full: u32,
    /// Striding.
    pub striding: u32,
}

/// Ground a stride may cross: level, walkable and clear of walls.
pub(crate) struct Open {
    cells: Vec<bool>,
}

impl Open {
    pub fn new(terrain: &Terrain, layout: &Layout, nav: &Nav) -> Self {
        let n = nav.n;
        let at = |i: usize, j: usize| nav.origin + Vec2::new(i as f32, j as f32) * NAV_CELL;
        let mut cells: Vec<bool> = (0..n * n)
            .map(|k| {
                let p = at(k % n, k / n);
                nav.walkable[k] && terrain.normal(p.x, p.y).y > LEVEL
            })
            .collect();
        let mut close = |centre: Vec2, reach: f32, covers: &dyn Fn(Vec2) -> bool| {
            let first = (centre - reach - nav.origin) / NAV_CELL;
            let end = ((centre + reach - nav.origin) / NAV_CELL).ceil() + 1.0;
            for j in first.y as usize..(end.y as usize).min(n) {
                for i in first.x as usize..(end.x as usize).min(n) {
                    if covers(at(i, j)) {
                        cells[j * n + i] = false;
                    }
                }
            }
        };
        for b in layout.blocks.iter().filter(|b| b.solid) {
            let reach = Vec2::new(b.half.x, b.half.z).length() + CLEARANCE * 1.5;
            close(Vec2::new(b.center.x, b.center.z), reach, &|p| {
                b.contains_xz(p, CLEARANCE)
            });
        }
        for prop in &layout.props {
            if let Some(r) = prop.collision_radius().filter(|r| *r > GREAT) {
                let (centre, reach) = (Vec2::new(prop.pos.x, prop.pos.z), r + CLEARANCE);
                close(centre, reach, &|p| p.distance(centre) < reach);
            }
        }
        Self { cells }
    }

    /// Whether feet at `pos` stand on open ground.
    pub fn holds(&self, terrain: &Terrain, nav: &Nav, pos: Vec3) -> bool {
        nav.cell_of(Vec2::new(pos.x, pos.z))
            .is_some_and(|(i, j)| self.cells[j * nav.n + i])
            && (pos.y - terrain.height(pos.x, pos.z)).abs() < ON_GROUND
    }
}

/// What a man afoot would walk in a stride's ticks moving in full, and his speed at the end of it
/// over his speed on the way. `vel` is his velocity now, `target` the one he works up to by `gain`
/// a tick, `climb` how steeply the ground rises before him.
///
/// Full movement leaves him the slope's share of his speed on every tick, and he wins some back
/// by `gain`. Walking the ticks out keeps a stride no faster than that.
pub(crate) fn way(vel: Vec3, target: Vec3, gain: f32, climb: f32) -> (Vec3, f32) {
    let share = 1.0 / (1.0 + climb.max(0.0).powi(2));
    let mut v = vel.with_y(0.0);
    let (mut way, mut last) = (Vec3::ZERO, Vec3::ZERO);
    for _ in 0..STRIDE {
        way += v;
        last = v * share;
        v = last + (target - last).clamp_length_max(gain);
    }
    let mean = way.length() * share / STRIDE as f32;
    let carry = if mean > 1e-3 {
        last.length() / mean
    } else {
        1.0
    };
    (way, carry)
}

/// How steeply the ground rises before a man at `pos` making for `target`, rise over run.
pub(crate) fn climb(terrain: &Terrain, pos: Vec3, target: Vec3) -> f32 {
    let ahead = pos + target.normalize_or_zero() * 0.5;
    (terrain.height(ahead.x, ahead.z) - terrain.height(pos.x, pos.z)) / 0.5
}

/// Where the people's soldiers are, or lie: someone who fell watches from there. One who has not
/// taken the field yet is nowhere.
pub(crate) fn people(soldiers: &Army, out: &mut Vec<Vec3>) {
    out.clear();
    out.extend(
        soldiers
            .stands()
            .filter(|s| s.role.is_player && (s.vitals.alive || s.vitals.age > 0.0))
            .map(|s| s.motion.pos),
    );
}

/// Whether a soldier at `pos` is far from all `people`, having been `far` until now.
pub(crate) fn far(people: &[Vec3], pos: Vec3, far: bool) -> bool {
    let radius = if far { NEAR } else { FAR };
    people
        .iter()
        .all(|p| p.distance_squared(pos) > radius * radius)
}

/// Whether an enemy of `team` stands within reach of `pos`.
pub(crate) fn contact(grid: &Grid, team: crate::Team, pos: Vec3) -> bool {
    let mut met = false;
    grid.near(pos, CONTACT, |o| {
        met |= o.role.team != team && o.pos.distance_squared(pos) < CONTACT * CONTACT;
    });
    met
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::Event;
    use crate::maps::MapId;
    use crate::physics::SOLDIER_RADIUS;
    use crate::{Battle, BattleConfig};

    fn battle(map: MapId) -> Battle {
        Battle::new(BattleConfig {
            map,
            army_size: 60,
            seed: 11,
            ..BattleConfig::default()
        })
    }

    /// Everyone alive: id, feet, the way of the last tick, ticks left of
    /// its stride, mounted.
    fn living(b: &mut Battle) -> Vec<(u32, Vec3, Vec3, u32, bool)> {
        b.soldiers
            .marchers()
            .filter(|s| s.vitals.alive)
            .map(|s| {
                let (m, mounted) = (&*s.motion, s.saddle.mount.is_some());
                (s.role.id, m.pos, m.pos - m.prev_pos, s.stride.left, mounted)
            })
            .collect()
    }

    /// Nobody in the field is a person, so the whole battle may stride; it stays out of the walls
    /// and the ground, moves without a jump, and ends every stride on its capsule.
    #[test]
    fn strides_stay_out_of_walls_and_ground_and_end_where_the_capsule_stands() {
        for map in MapId::ALL {
            let mut b = battle(map);
            let (mut strides, mut ended) = (0, 0);
            let mut before = vec![0; b.soldiers.len()];
            for _ in 0..60 * 40 {
                b.tick();
                b.events.clear();
                assert_eq!(b.paces().near, 0, "nobody to be near to");
                strides += b.paces().striding;
                for (id, pos, way, left, _) in living(&mut b) {
                    let striding = left > 0 || before[id as usize] > 0;
                    let had = std::mem::replace(&mut before[id as usize], left);
                    if !striding {
                        continue;
                    }
                    let level = Vec2::new(way.x, way.z).length();
                    assert!(level < 0.25, "{map:?}: {id} jumped {level} m");
                    assert!(way.y.abs() < 0.3, "{map:?}: {id} jumped {} m up", way.y);
                    let ground = b.terrain.height(pos.x, pos.z);
                    assert!(pos.y > ground - 0.05, "{map:?}: {id} in the ground");
                    let p = Vec2::new(pos.x, pos.z);
                    let inside = b.layout.blocks.iter().any(|w| {
                        w.solid && w.top() > pos.y + 0.5 && w.contains_xz(p, SOLDIER_RADIUS - 0.02)
                    });
                    assert!(!inside, "{map:?}: {id} in a wall at {pos}");
                    if had == 1 && left == 0 {
                        // The capsule keeps its middle: down to the feet again rounds.
                        let feet = b.physics.feet(id).expect("a capsule");
                        assert!(feet.distance(pos) < 1e-5, "{map:?}: {id} {feet} {pos}");
                        ended += 1;
                    }
                }
            }
            assert!(strides > 60 * 40 * 20 && ended > 1000, "{map:?}: {strides}");
        }
    }

    /// Soldiers at the end of their strides stand clear of each other.
    #[test]
    fn strides_do_not_end_in_one_another() {
        let mut b = battle(MapId::Hattin);
        for _ in 0..60 * 60 {
            b.tick();
            b.events.clear();
            let standing: Vec<_> = living(&mut b)
                .into_iter()
                .filter(|s| s.3 == 0 && !s.4)
                .collect();
            for (k, a) in standing.iter().enumerate() {
                for c in &standing[k + 1..] {
                    let d = a.1 - c.1;
                    let apart = Vec2::new(d.x, d.z).length();
                    assert!(
                        d.y.abs() > 1.0 || apart > 2.0 * SOLDIER_RADIUS - 0.05,
                        "{} and {} stand {apart} m apart",
                        a.0,
                        c.0
                    );
                }
            }
        }
    }

    /// Around a person everyone moves in full, once the stride they came with is walked.
    #[test]
    fn soldiers_near_a_person_move_in_full() {
        let mut b = battle(MapId::Arsuf);
        let class = b.player_class;
        assert!(b.spawn_player(class, b.points.len()));
        let mut near_for = vec![0; b.soldiers.len()];
        let (mut near, mut striding) = (0, 0);
        for _ in 0..60 * 40 {
            b.player_controls.movement = Vec2::Y;
            b.player_controls.yaw = b.player().motion.yaw;
            b.tick();
            for e in b.events.drain(..) {
                if let Event::Spawn { soldier } = e {
                    near_for[soldier] = 0;
                }
            }
            let person = b.player().motion.pos;
            for (id, pos, _, left, _) in living(&mut b) {
                let count = &mut near_for[id as usize];
                *count = if pos.distance(person) < NEAR {
                    *count + 1
                } else {
                    0
                };
                assert!(
                    *count <= STRIDE + 1 || left == 0,
                    "{id} strides by a person"
                );
            }
            near += b.paces().near;
            striding += b.paces().striding;
        }
        assert!(near > 0 && striding > 0, "{near} near, {striding} striding");
    }

    /// A lone man walks as far in strides as moving in full, from many places on hilly ground,
    /// up and down.
    #[test]
    fn strides_are_as_fast_as_full_movement() {
        use crate::rng::hash01;
        use crate::soldier::Controls;
        const WALKER: usize = 1;
        for map in [MapId::Montgisard, MapId::Kerak, MapId::Hattin] {
            let mut b = battle(map);
            for id in 0..b.soldiers.len() {
                b.soldiers.at_mut(id).vitals.alive = id == WALKER;
                if id != WALKER {
                    b.physics.remove_soldier(id as u32);
                }
            }
            b.next_wave = [f32::MAX; 2];
            let person = b.player;
            let (mut walks, mut walked) = (0, [0.0; 2]);
            for k in 0..400 {
                let place = |salt| hash01(5, k, salt) * 260.0 - 130.0;
                let (x, z, yaw) = (place(1), place(2), place(3));
                let start = Vec3::new(x, b.terrain.height(x, z) + 0.02, z);
                if !b.open.holds(&b.terrain, &b.nav, start) {
                    continue;
                }
                walks += 1;
                for full in [false, true] {
                    let mut s = b.soldiers.at_mut(WALKER);
                    s.motion.pos = start;
                    s.motion.vel = Vec3::ZERO;
                    s.seat.human = true;
                    s.seat.controls = Controls {
                        yaw,
                        movement: Vec2::Y,
                        ..Controls::default()
                    };
                    b.physics.place_soldier(WALKER as u32, start);
                    for _ in 0..120 {
                        // A person looking on from beside him keeps him to full movement.
                        let at = b.soldiers.at(WALKER).motion.pos;
                        let mut s = b.soldiers.at_mut(person);
                        s.vitals.age = if full { 1.0 } else { 0.0 };
                        s.motion.pos = at;
                        b.tick();
                    }
                    let way = b.soldiers.at(WALKER).motion.pos - start;
                    walked[usize::from(full)] += way.with_y(0.0).length();
                }
            }
            let ratio = walked[0] / walked[1];
            assert!(walks > 50, "{map:?}: {walks} walks");
            assert!(
                (0.97..1.03).contains(&ratio),
                "{map:?}: {ratio} of full movement"
            );
        }
    }

    #[test]
    fn far_and_near_do_not_flicker_at_the_edge() {
        let person = [Vec3::ZERO];
        let between = Vec3::X * (NEAR + FAR) * 0.5;
        assert!(far(&person, between, true) && !far(&person, between, false));
        assert!(!far(&person, Vec3::X * (NEAR - 1.0), true));
        assert!(far(&person, Vec3::X * (FAR + 1.0), false));
        assert!(far(&[], Vec3::ZERO, false), "no person, nobody near");
    }
}
