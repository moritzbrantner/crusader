//! The bodies of everyone in a battle, kept from picture to picture. The browser's game and the
//! greybox both draw from these.

use crusader_melee::puppet::{Puppet, Show};
use crusader_sim::Battle;
use crusader_sim::battle::{Event, TICK};
use crusader_sim::soldier::Class;
use glam::{Mat4, Vec3};

use crate::crowd::{BESIDE, Crowd};
use crate::{Stand, cue, jolts};

#[derive(Default)]
struct Figure {
    puppet: Puppet,
    /// Seconds since he fell, and which way.
    fallen: Option<(f32, Vec3)>,
    class: Option<Class>,
    mounted: bool,
}

#[derive(Default)]
pub struct Figures {
    all: Vec<Figure>,
    crowd: Crowd,
}

/// Where soldier and picture are when the picture is `late` seconds behind the last tick.
pub fn stand(m: &crusader_sim::army::Motion, late: f32) -> Stand {
    let part = (1.0 - late / TICK).clamp(0.0, 1.0);
    let turn = m.yaw - m.prev_yaw;
    let turn = turn - (turn / std::f32::consts::TAU).round() * std::f32::consts::TAU;
    Stand {
        pos: m.prev_pos.lerp(m.pos, part),
        yaw: m.prev_yaw + turn * part,
        pitch: m.pitch,
    }
}

impl Figures {
    /// What an event does to those it touches.
    pub fn feel(&mut self, b: &Battle, e: &Event) {
        for (i, way) in jolts(b, e) {
            if let Some(f) = self.all.get_mut(i) {
                f.puppet.jolt(way);
            }
        }
    }

    /// The body of soldier `i`, once posed.
    pub fn puppet(&self, i: usize) -> Option<&Puppet> {
        self.all.get(i).map(|f| &f.puppet)
    }

    /// Poses everyone within `far` of `eye`, `dt` after the last time and `late` seconds before
    /// the battle's last tick, and hands on whose joints are where, relative to his feet.
    pub fn pose(
        &mut self,
        b: &Battle,
        dt: f32,
        late: f32,
        (eye, far): (Vec3, f32),
        mut each: impl FnMut(usize, &Stand, &Puppet, &[Mat4]),
    ) {
        self.all.resize_with(b.soldiers.len(), Figure::default);
        self.crowd.turn();
        for (i, (s, f)) in b.soldiers.iter().zip(&mut self.all).enumerate() {
            let (class, motion, vitals) = (s.role.class, s.motion, s.vitals);
            let mounted = s.saddle.mount.is_some();
            let reborn = vitals.alive && f.fallen.is_some();
            if reborn || f.class != Some(class) || (mounted && !f.mounted) {
                *f = Figure {
                    class: Some(class),
                    ..Figure::default()
                };
            }
            f.mounted = mounted;
            if !vitals.alive {
                if vitals.age == 0.0 {
                    continue; // never took the field
                }
                let (t, fall) = f.fallen.unwrap_or_else(|| {
                    let fell = b
                        .corpses
                        .iter()
                        .rev()
                        .find(|c| !c.horse && c.pos.distance_squared(motion.pos) < 0.01);
                    (0.0, fell.map_or(Vec3::X, |c| c.fall))
                });
                f.fallen = Some((t + dt, fall));
            }
            if motion.pos.distance_squared(eye) > far * far {
                f.puppet.body.lift();
                continue;
            }
            let at = stand(motion, late);
            let mut cue = cue(s, at, late);
            if let Some((t, fall)) = f.fallen {
                cue.show = Show::Dead { t, fall };
            }
            let team = s.role.team;
            let seen = motion.pos.distance_squared(eye) < BESIDE * BESIDE;
            if seen {
                self.crowd.beset(i, team, &cue, &mut f.puppet.body);
            } else {
                f.puppet.body.beset([].into_iter());
            }
            let joints = f.puppet.update(&cue, dt);
            if seen {
                self.crowd.stands(i, team, &cue, &f.puppet.body);
            }
            each(i, &at, &f.puppet, &joints);
        }
    }
}
