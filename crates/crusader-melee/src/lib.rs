//! Hand-to-hand combat where the blade is a thing in the world.
//!
//! The mouse holds the weapon through a *dial*, a point in the unit disc of the fighter's view.
//! Winding up, the dial says from which side the blow will come, at any angle. Released, the
//! blade goes through the crosshair in the stroke of that side ([`strokes`]), and moving the mouse across its path
//! bends the arc while moving along it drives the blade faster. Guarding, the dial moves the
//! guard, and a blow is stopped only where the guarding blade or shield actually stands in its
//! way. A guard raised just in time, or swept into the blow, parries it and opens the striker.
//!
//! Frames: x right, y up, -z forward; yaw turns to the left. `local` is a fighter's own frame.

mod archery;
pub mod arms;
pub mod army;
pub mod body;
pub mod cloth;
pub mod drill;
mod fighter;
pub mod horse;
pub mod mind;
pub mod motion;
mod posture;
pub mod puppet;
pub mod ragdoll;
pub mod rig;
mod ring;
pub mod solid;
pub mod strokes;
pub mod tuning;
pub mod upper;

pub use archery::{Arrow, GRAVITY};
pub use arms::{Bow, Grip, KITS, Kit};
pub use body::{Body, Intent, Joints, Play};
pub use fighter::Fighter;
pub use horse::Horse;
pub use mind::{Mind, Mode};
pub use ring::{Ring, Threat};
pub use tuning::Tuning;

use glam::{Quat, Vec2, Vec3};

pub const TICK: f32 = 1.0 / 120.0;
pub const STAMINA: f32 = 100.0;
pub const HEALTH: f32 = 100.0;

/// One tick of a fighter's will.
#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    /// x strafes right, y forward.
    pub movement: Vec2,
    pub yaw: f32,
    pub pitch: f32,
    /// Held to wind up a cut, let go to strike.
    pub strike: bool,
    /// The same for a thrust.
    pub thrust: bool,
    pub guard: bool,
    pub kick: bool,
    pub dodge: bool,
    pub sprint: bool,
    /// Changes between bow and blade.
    pub swap: bool,
    /// The mouse this tick in dial units (1 moves the dial from its centre to its rim), y up.
    pub mouse: Vec2,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Ready,
    /// Bringing the weapon back; `held` counts from the moment it is there.
    /// `held` becomes the charge. A cut let go at once turns into a thrust.
    Wind {
        t: f32,
        held: f32,
        thrust: bool,
    },
    Cut(Cut),
    Recover {
        t: f32,
        dur: f32,
        chain: bool,
    },
    Guard {
        t: f32,
        fresh: bool,
    },
    Stagger {
        t: f32,
        dur: f32,
    },
    Kick {
        t: f32,
        done: bool,
    },
    Dodge {
        t: f32,
        way: Vec3,
    },
    Dead {
        t: f32,
        fall: Vec3,
    },
    /// Drawing a bow or levelling a crossbow.
    Draw {
        t: f32,
    },
    Load {
        t: f32,
        dur: f32,
    },
    Swap {
        t: f32,
    },
    /// The lance under the arm, at speed.
    Couch {
        t: f32,
    },
    /// Knocked off his feet or out of the saddle: down, then getting up.
    Thrown {
        t: f32,
    },
}

/// A blow under way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub t: f32,
    pub thrust: bool,
    /// The axis the blade turns about, local.
    pub axis: Vec3,
    pub swept: f32,
    /// Angle from the start of the arc to the crosshair.
    pub front: f32,
    pub bent: f32,
    /// How far the point of a thrust is led aside.
    pub aside: Vec2,
    pub drive: f32,
    pub charge: f32,
    /// Slowed after biting into someone.
    pub bite: f32,
    /// Fighters already struck by this blow, as bits; no ring holds more than 128.
    pub struck: u128,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Head,
    Trunk,
    Arm,
    Leg,
    Horse,
}

#[derive(Clone, Copy, Debug)]
pub enum Event {
    Swing {
        who: usize,
        heavy: bool,
    },
    /// A slash is wound up as far as it goes.
    Charged {
        who: usize,
    },
    Hit {
        by: usize,
        who: usize,
        at: Vec3,
        way: Vec3,
        damage: f32,
        zone: Zone,
        speed: f32,
        edge: bool,
        shot: bool,
    },
    Shot {
        who: usize,
        crossbow: bool,
    },
    /// A missile stops in a shield or the ground, coming along `way`.
    Stuck {
        at: Vec3,
        way: Vec3,
        on: Option<usize>,
    },
    Block {
        by: usize,
        who: usize,
        at: Vec3,
        shield: bool,
        cost: f32,
    },
    Parry {
        by: usize,
        who: usize,
        at: Vec3,
        swept: bool,
    },
    Clash {
        by: usize,
        who: usize,
        at: Vec3,
    },
    GuardBroken {
        who: usize,
    },
    Kick {
        by: usize,
        who: usize,
        at: Vec3,
    },
    Death {
        who: usize,
        by: usize,
    },
    /// A couched lance strikes home.
    Lance {
        by: usize,
        who: usize,
        at: Vec3,
        speed: f32,
    },
    /// A horse runs onto a spear held against it.
    Braced {
        by: usize,
        who: usize,
        at: Vec3,
    },
    Trampled {
        by: usize,
        who: usize,
        at: Vec3,
    },
    HorseDown {
        who: usize,
        by: usize,
    },
}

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

pub(crate) fn wrap(a: f32) -> f32 {
    let t = std::f32::consts::TAU;
    (a + t * 0.5).rem_euclid(t) - t * 0.5
}

/// Closest approach of segments `a` and `b`: distance and the place along each.
pub fn nearest(a0: Vec3, a1: Vec3, b0: Vec3, b1: Vec3) -> (f32, f32, f32) {
    let (d1, d2, r) = (a1 - a0, b1 - b0, a0 - b0);
    let (a, e, f) = (d1.dot(d1).max(1e-9), d2.dot(d2).max(1e-9), d2.dot(r));
    let (b, c) = (d1.dot(d2), d1.dot(r));
    let denom = a * e - b * b;
    let mut s = if denom > 1e-9 {
        ((b * f - c * e) / denom).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let mut t = (b * s + f) / e;
    if !(0.0..=1.0).contains(&t) {
        t = t.clamp(0.0, 1.0);
        s = ((b * t - c) / a).clamp(0.0, 1.0);
    }
    ((a0 + d1 * s - b0 - d2 * t).length(), s, t)
}

#[cfg(test)]
mod tests;
