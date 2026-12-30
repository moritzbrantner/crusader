//! Feet: turning the soldiers' controls into motion. The one place that builds the movement
//! batch for the physics and applies what comes back: [`Battle::march`] is intent, then
//! [`crate::physics::Physics::move_soldiers`], then outcome.

use glam::{Vec2, Vec3};

use crate::army::{MarchItem, Motion, Role};
use crate::battle::{Battle, Event, Grid};
use crate::maths::Exact;
use crate::physics::{MoveOutcome, RIDER_RADIUS, SOLDIER_RADIUS};
use crate::soldier::{Action, CANTER, Class, GALLOP, class_info};
use crate::stride::{self, Paces, STRIDE};

const GRAVITY: f32 = 18.0;
/// How fast a man on his feet changes his velocity, m/s².
const ACCELERATION: f32 = 22.0;
/// A fall of less than this in a tick is none, metres.
const STILL: f32 = 5e-4;
/// Ticks in a row that something has to keep a man from falling before he stands on it. To the
/// physics only walkable ground under him is ground: not the edges of two crates he came down
/// between, nor another man's shoulders. What carries him he can push off from all the same.
const HELD: u8 = 12;
/// This far beyond the battlefield's edge, or under its ground, nobody got on his feet, metres.
const LOST: f32 = 2.0;
/// How fast whoever was pushed over the battlefield's edge is brought back, m/s: a walk, and more
/// than one man or horse pushes him by.
const BACK: f32 = 3.0;

/// The room a man afoot keeps to a foe and to a friend, metres, and how fast he gives way at most
/// to keep it, m/s: nearer than that nobody can swing a weapon without having it in the other.
const ROOM: [(f32, f32); 2] = [(1.25, 3.5), (0.82, 1.5)];

/// How he gives way to those who stand too near him.
fn room(grid: &Grid, me: &Role, pos: Vec3) -> Vec3 {
    let mut away = Vec3::ZERO;
    // With a short weapon he has to get under the other's guard.
    let own = me.melee().reach() * 0.9;
    grid.near(pos, ROOM[0].0, |o| {
        let (off, d) = {
            let off = pos - o.pos;
            (off.with_y(0.0), off.with_y(0.0).length())
        };
        let (keeps, fast) = ROOM[usize::from(o.role.team == me.team)];
        let keeps = keeps.min(own);
        if o.role.id == me.id || d >= keeps || d < 1e-3 || (pos.y - o.pos.y).abs() > 1.5 {
            return;
        }
        away += off / d * ((1.0 - d / keeps) * 20.0).min(fast);
    });
    away.clamp_length_max(ROOM[0].1)
}

/// One soldier's wanted motion for this tick.
#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub id: u32,
    pub desired: Vec3,
    /// On the ground, so it may step up onto a ledge.
    pub grounded: bool,
    /// The ticks of walking it covers.
    pub ticks: u32,
    /// The speed at its end over the speed on the way.
    pub carry: f32,
}

/// The movement batch and its outcomes, in the same order; kept between ticks for their memory.
#[derive(Default)]
pub(crate) struct Batch {
    steps: Vec<Step>,
    outcomes: Vec<MoveOutcome>,
    people: Vec<Vec3>,
    paces: Paces,
}

impl Battle {
    /// How the last tick moved the living.
    pub fn paces(&self) -> Paces {
        self.batch.paces
    }

    /// Moves everyone by their controls: whoever is not in mid-stride in one physics batch by
    /// ascending id, the rest along their stride.
    pub(crate) fn march(&mut self, dt: f32) {
        let batch = &mut self.batch;
        batch.steps.clear();
        batch.paces = Paces::default();
        stride::people(&self.soldiers, &mut batch.people);
        for mut s in self.soldiers.marchers() {
            if !s.vitals.alive {
                continue;
            }
            let away = if s.saddle.mount.is_none() && s.stride.left == 0 {
                room(&self.grid, s.role, s.motion.pos)
            } else {
                Vec3::ZERO
            };
            let (mut step, target) = intend(&mut s, away, dt, &mut self.events);
            // A ledge is stepped onto from the ground, not from whatever else carries him.
            step.grounded &= s.motion.held == 0;
            if s.stride.left > 0 {
                batch.paces.striding += 1;
                continue;
            }
            let (m, team) = (&*s.motion, s.role.team);
            // A horse keeps its pace up a slope.
            let climb = match s.saddle.mount {
                Some(_) => 0.0,
                None => stride::climb(&self.terrain, m.pos, target),
            };
            s.stride.far = stride::far(&batch.people, m.pos, s.stride.far);
            if !s.stride.far {
                batch.paces.near += 1;
            } else if (self.ticks + u64::from(step.id)).is_multiple_of(u64::from(STRIDE))
                && m.grounded
                && m.held == 0
                && m.vel.y <= 0.0
                // Somebody flung faster than any horse is out of his own control.
                && Vec2::new(m.vel.x, m.vel.z).length() < GALLOP * 1.01
                && climb < stride::CLIMB
                && self.open.holds(&self.terrain, &self.nav, m.pos)
                && !stride::contact(&self.grid, team, m.pos)
            {
                let (way, carry) = stride::way(m.vel, target, ACCELERATION * dt, climb);
                step.desired = Vec3::new(way.x * dt, step.desired.y, way.z * dt);
                step.carry = carry;
                step.ticks = STRIDE;
                batch.paces.striding += 1;
            } else {
                batch.paces.far_full += 1;
            }
            let back = BACK * dt * step.ticks as f32;
            step.desired = within(self.spec.play_half, back, s.motion.pos, step.desired);
            batch.steps.push(step);
        }
        self.physics
            .move_soldiers(&batch.steps, &mut batch.outcomes);

        let half = self.spec.play_half + LOST;
        let mut lost = Vec::new();
        // The batch is by ascending id, and so is this walk over the living.
        let mut moved = batch.steps.iter().zip(&batch.outcomes).peekable();
        for mut s in self.soldiers.marchers() {
            if !s.vitals.alive {
                continue;
            }
            let id = s.role.id;
            let from = s.motion.pos;
            if let Some((step, outcome)) = moved.next_if(|(step, _)| step.id == id) {
                if outcome.feet == Vec3::ZERO && outcome.moved == Vec3::ZERO {
                    continue;
                }
                settle(&mut s, step, outcome, dt * step.ticks as f32);
                let pos = s.motion.pos;
                if pos.x.abs().max(pos.z.abs()) > half
                    || pos.y < self.terrain.height(pos.x, pos.z) - LOST
                {
                    lost.push(id as usize);
                    continue;
                }
                if step.ticks == 1 {
                    s.motion.gait += cycles(outcome.feet - from);
                    continue;
                }
                s.motion.vel.x *= step.carry;
                s.motion.vel.z *= step.carry;
                s.stride.left = step.ticks;
            }
            // Along the stride to wherever the capsule stands by now: others may have pushed it.
            let Some(feet) = self.physics.feet(id) else {
                continue;
            };
            let p = if s.stride.left > 1 {
                let p = from.lerp(feet, 1.0 / s.stride.left as f32);
                p.with_y(p.y.max(self.terrain.height(p.x, p.z)))
            } else {
                feet
            };
            s.motion.pos = p;
            s.motion.gait += cycles(p - from);
            s.stride.left = s.stride.left.saturating_sub(1);
        }
        for i in lost {
            self.recover(i);
        }
    }

    /// Stands a soldier who fell out of the world on the nearest free ground of the battlefield.
    fn recover(&mut self, i: usize) {
        let s = self.soldiers.at(i);
        let (id, pos) = (s.role.id, s.motion.pos);
        let radius = if s.saddle.mount.is_some() {
            RIDER_RADIUS
        } else {
            SOLDIER_RADIUS
        };
        let half = self.spec.play_half - radius;
        let inside = Vec2::new(pos.x, pos.z).clamp(Vec2::splat(-half), Vec2::splat(half));
        let feet = self.free_ground(inside, radius);
        let mut s = self.soldiers.at_mut(i);
        s.motion.pos = feet;
        s.motion.prev_pos = feet;
        s.motion.vel = Vec3::ZERO;
        s.motion.grounded = false;
        s.motion.held = 0;
        if let Some(horse) = &mut s.saddle.mount {
            horse.speed = 0.0;
        }
        self.physics.place_soldier(id, feet);
    }
}

/// The part of a move from `pos` that stays on a battlefield `half` wide to each side. Whoever was
/// pushed over its edge comes back in by `back` a move at least.
fn within(half: f32, back: f32, pos: Vec3, desired: Vec3) -> Vec3 {
    let keep = |at: f32, by: f32| by.max((-half - at).min(back)).min((half - at).max(-back));
    Vec3::new(keep(pos.x, desired.x), desired.y, keep(pos.z, desired.z))
}

/// How far a way goes in gait cycles.
fn cycles(way: Vec3) -> f32 {
    Vec2::new(way.x, way.z).length() / 2.6
}

/// Turns and paces one soldier by its controls and `away` from who is too near: what it wants to
/// move this tick, and the velocity it works up to.
fn intend(s: &mut MarchItem, away: Vec3, dt: f32, events: &mut Vec<Event>) -> (Step, Vec3) {
    let id = s.role.id;
    let class = s.role.class;
    let c = *s.controls;
    s.vitals.age += dt;
    s.vitals.hurt_t += dt;
    let m = &mut *s.motion;
    m.prev_pos = m.pos;
    m.prev_yaw = m.yaw;
    m.yaw = c.yaw;
    m.pitch = c.pitch.clamp(-1.45, 1.45);
    if let Some(horse) = &mut s.saddle.mount {
        // The horse: W and S its pace, A and D turn it; Shift gallops.
        let throttle = c.movement.y;
        let top = if c.sprint { GALLOP } else { CANTER }
            * if class == Class::CamelArcher {
                0.8
            } else {
                1.0
            };
        let target = if throttle > 0.1 {
            top * throttle.min(1.0)
        } else if throttle < -0.1 {
            -1.2
        } else {
            0.0
        };
        let accel = if target > horse.speed { 3.0 } else { 5.5 };
        horse.speed += (target - horse.speed).clamp(-accel * dt, accel * dt);
        horse.trample_t += dt;
        if horse.trample_t < 0.35 {
            horse.speed *= 1.0 - 1.5 * dt;
        }
        let turn = (2.3 - 0.13 * horse.speed.abs()).max(0.9);
        horse.heading -= c.movement.x.clamp(-1.0, 1.0) * turn * dt;
        let fwd = Vec3::new(-horse.heading.sine(), 0.0, -horse.heading.cosine());
        m.vel.x = fwd.x * horse.speed;
        m.vel.z = fwd.z * horse.speed;
        horse.gait += horse.speed.abs() * dt;
        return (whole(id, m, dt), m.vel);
    }
    let action = s.hands.action;
    let mut wish = Vec2::new(c.movement.x, c.movement.y);
    if wish.length() > 1.0 {
        wish = wish.normalize();
    }
    let back = wish.y < -0.1;
    let sprinting =
        c.sprint && wish.y > 0.3 && matches!(action, Action::Idle | Action::Switch { .. });
    let mut speed = class_info(class).speed * action.move_factor();
    if sprinting {
        speed *= 1.75;
    }
    if back {
        speed *= 0.7;
    }
    let target = (m.right() * wish.x + m.forward() * wish.y) * speed + away;
    if s.stride.left > 0 {
        // In mid-stride: the way to its end is decided, and so is the speed there.
        return (whole(id, m, dt), target);
    }
    let accel = match action {
        _ if !m.grounded => 3.0,
        // Thrown from the saddle he slides on.
        Action::Down { .. } => 8.0,
        _ => ACCELERATION,
    };
    let horiz = Vec3::new(m.vel.x, 0.0, m.vel.z);
    let delta = target - horiz;
    let step = (accel * dt).min(delta.length());
    let horiz = horiz + delta.normalize_or_zero() * step;
    m.vel.x = horiz.x;
    m.vel.z = horiz.z;
    if m.grounded
        && c.jump
        && matches!(
            action,
            Action::Idle | Action::Block { .. } | Action::Ready { .. }
        )
    {
        m.vel.y = 4.8;
        m.grounded = false;
        events.push(Event::Jump {
            soldier: id as usize,
        });
    }
    (whole(id, m, dt), target)
}

/// One tick's move in full.
fn whole(id: u32, m: &mut Motion, dt: f32) -> Step {
    Step {
        id,
        desired: fall(m, dt),
        grounded: m.grounded,
        ticks: 1,
        carry: 1.0,
    }
}

/// The tick's displacement. On the ground a man presses lightly into it and the controller
/// follows the slope; only off it does he fall.
fn fall(m: &mut Motion, dt: f32) -> Vec3 {
    if m.grounded && m.vel.y <= 0.0 {
        m.vel.y = 0.0;
        Vec3::new(m.vel.x * dt, -0.004, m.vel.z * dt)
    } else {
        m.vel.y = (m.vel.y - GRAVITY * dt).max(-30.0);
        m.vel * dt
    }
}

/// Takes over where the physics put one soldier, and the speed he really went at.
fn settle(s: &mut MarchItem, step: &Step, o: &MoveOutcome, dt: f32) {
    let m = &mut *s.motion;
    m.pos = o.feet;
    let held = !o.grounded && step.desired.y < -STILL && o.walked.y > -STILL;
    m.held = if held { m.held.saturating_add(1) } else { 0 };
    m.grounded = o.grounded || m.held >= HELD;
    let actual = o.walked / dt;
    // What stops a fall or a leap takes its speed: he goes on from the speed he had left.
    m.vel.y = if m.grounded && m.vel.y < 0.0 {
        0.0
    } else if m.vel.y < 0.0 {
        m.vel.y.max(actual.y.min(0.0))
    } else {
        m.vel.y.min(actual.y.max(0.0))
    };
    m.vel.x = actual.x;
    m.vel.z = actual.z;
    if let Some(horse) = &mut s.saddle.mount {
        // A wall or a crowd stops the horse.
        let fwd = Vec3::new(-horse.heading.sine(), 0.0, -horse.heading.cosine());
        let along = actual.dot(fwd);
        if horse.speed > 0.5 && along < horse.speed * 0.6 {
            horse.speed = along.max(0.0);
        }
    }
}
