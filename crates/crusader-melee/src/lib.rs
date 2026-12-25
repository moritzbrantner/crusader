//! What a man looks like who fights hand to hand: the strokes of every weapon, his skeleton, how
//! he stands, strikes, falls and rises, and that nothing of him goes through anything else of him.
//!
//! The rules of the fight are in `crusader-sim`. It strikes with the blows of [`strokes`], and
//! [`puppet`] poses a soldier from what the battle says he is doing, his arms by movements worked
//! out beforehand ([`drill`]).
//!
//! Frames: x right, y up, -z forward; yaw turns to the left. `local` is a man's own frame.

pub mod body;
pub mod cloth;
pub mod drill;
pub mod motion;
pub mod puppet;
pub mod ragdoll;
pub mod rig;
pub mod solid;
pub mod strokes;
pub mod upper;

use glam::{Quat, Vec3};

fn rotate_toward(from: Vec3, to: Vec3, most: f32) -> Vec3 {
    let angle = from.angle_between(to);
    if angle <= most || angle < 1e-4 {
        return to;
    }
    // Half a turn has no way of its own: bring the blade round overhead.
    let axis = if angle > 2.4 {
        from.cross(Vec3::Y + to * 0.3)
    } else {
        from.cross(to)
    };
    (Quat::from_axis_angle(axis.normalize_or(Vec3::X), most) * from).normalize()
}

pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn wrap(a: f32) -> f32 {
    let t = std::f32::consts::TAU;
    (a + t * 0.5).rem_euclid(t) - t * 0.5
}

#[cfg(test)]
mod tests;
