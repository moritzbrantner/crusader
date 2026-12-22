//! Feet: turning the soldiers' controls into motion. The one place that builds the movement
//! batch for the physics and applies what comes back: [`Battle::march`] is intent, then
//! [`crate::physics::Physics::move_soldiers`], then outcome.

use bevy_ecs::change_detection::Mut;
use glam::{Vec2, Vec3};

use crate::army::{MarchItem, Motion};
use crate::battle::{Battle, Event};
use crate::physics::MoveOutcome;
use crate::soldier::{Action, CANTER, Class, GALLOP, Mount, class_info};

const GRAVITY: f32 = 18.0;

/// One soldier's wanted motion for this tick.
#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub id: u32,
    pub desired: Vec3,
    /// On the ground, so it may step up onto a ledge.
    pub grounded: bool,
}

/// The movement batch and its outcomes, in the same order; kept between ticks for their memory.
#[derive(Default)]
pub(crate) struct Batch {
    steps: Vec<Step>,
    outcomes: Vec<MoveOutcome>,
}

impl Battle {
    /// Moves everyone by their controls, in one physics batch by ascending id.
    pub(crate) fn march(&mut self, dt: f32) {
        self.batch.steps.clear();
        for s in self.soldiers.marchers() {
            if s.vitals.alive {
                self.batch.steps.push(intend(s, dt, &mut self.events));
            }
        }
        self.physics
            .move_soldiers(&self.batch.steps, &mut self.batch.outcomes);
        let half = self.spec.play_half;
        // The batch is everyone alive, by ascending id, and so is this walk.
        let moved = self.soldiers.marchers().filter(|s| s.vitals.alive);
        for ((step, outcome), mut s) in self.batch.steps.iter().zip(&self.batch.outcomes).zip(moved)
        {
            debug_assert_eq!(step.id, s.role.id);
            if outcome.feet == Vec3::ZERO && outcome.moved == Vec3::ZERO {
                continue;
            }
            settle(&mut s.motion, s.saddle.mount.as_mut(), outcome, dt);
            // Keep everyone on the battlefield.
            let pos = s.motion.pos;
            let clamped = Vec3::new(pos.x.clamp(-half, half), pos.y, pos.z.clamp(-half, half));
            if clamped != pos || pos.y < self.terrain.height(pos.x, pos.z) - 2.0 {
                let ground = self.terrain.height(clamped.x, clamped.z);
                let p = Vec3::new(clamped.x, pos.y.max(ground), clamped.z);
                s.motion.pos = p;
                self.physics.place_soldier(step.id, p);
            }
        }
    }
}

/// Turns and paces one soldier by its controls: what it wants to move this tick.
fn intend(mut s: MarchItem, dt: f32, events: &mut Vec<Event>) -> Step {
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
        let fwd = Vec3::new(-horse.heading.sin(), 0.0, -horse.heading.cos());
        m.vel.x = fwd.x * horse.speed;
        m.vel.z = fwd.z * horse.speed;
        horse.gait += horse.speed.abs() * dt;
        return Step {
            id,
            desired: fall(m, dt),
            grounded: m.grounded,
        };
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
    let target = (m.right() * wish.x + m.forward() * wish.y) * speed;
    let accel = if m.grounded { 22.0 } else { 3.0 };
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
    Step {
        id,
        desired: fall(m, dt),
        grounded: m.grounded,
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

/// Takes over where the physics put one soldier.
fn settle(m: &mut Mut<Motion>, mount: Option<&mut Mount>, o: &MoveOutcome, dt: f32) {
    let m = &mut **m;
    let old = m.pos;
    m.pos = o.feet;
    m.grounded = o.grounded;
    if m.grounded && m.vel.y < 0.0 {
        m.vel.y = 0.0;
    }
    let actual = (m.pos - old) / dt;
    m.vel.x = actual.x;
    m.vel.z = actual.z;
    m.gait += Vec2::new(m.pos.x - old.x, m.pos.z - old.z).length() / 2.6;
    if let Some(horse) = mount {
        // A wall or a crowd stops the horse.
        let fwd = Vec3::new(-horse.heading.sin(), 0.0, -horse.heading.cos());
        let along = actual.dot(fwd);
        if horse.speed > 0.5 && along < horse.speed * 0.6 {
            horse.speed = along.max(0.0);
        }
    }
}
