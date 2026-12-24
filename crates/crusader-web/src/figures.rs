//! What the browser draws of every soldier: his skeleton's matrices, posed by crusader-melee
//! from what the battle says he is doing.
use crusader_cues::{Stand, cue};
use crusader_melee::puppet::{Puppet, Show};
use crusader_melee::rig::rig;
use crusader_sim::Battle;
use crusader_sim::soldier::Class;
use glam::Vec3;

/// Numbers before each soldier's matrices: shown, x, y, z, footsteps taken, and the root of the
/// neck relative to x, y, z.
pub const HEAD: usize = 8;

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
}

impl Figures {
    /// A blow lands on soldier `i`, pushing him along `way`.
    pub fn jolt(&mut self, i: usize, way: Vec3) {
        if let Some(f) = self.all.get_mut(i) {
            f.puppet.jolt(way);
        }
    }

    /// Poses everyone within `far` of `eye`.
    pub fn pose(&mut self, b: &Battle, dt: f32, eye: Vec3, far: f32) -> Vec<f32> {
        let joints = rig().names.len();
        let block = HEAD + joints * 16;
        self.all.resize_with(b.soldiers.len(), Figure::default);
        let mut out = vec![0.0; block * b.soldiers.len()];
        for ((s, f), out) in b
            .soldiers
            .iter()
            .zip(&mut self.all)
            .zip(out.chunks_exact_mut(block))
        {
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
                let t = f.fallen.map_or(0.0, |x| x.0 + dt);
                let fall = f.fallen.map_or_else(
                    || {
                        b.corpses
                            .iter()
                            .rev()
                            .find(|c| !c.horse && c.pos.distance_squared(motion.pos) < 0.01)
                            .map_or(Vec3::X, |c| c.fall)
                    },
                    |x| x.1,
                );
                f.fallen = Some((t, fall));
            }
            if motion.pos.distance_squared(eye) > far * far {
                f.puppet.body.lift();
                continue;
            }
            let at = Stand {
                pos: motion.pos,
                yaw: motion.yaw,
                pitch: motion.pitch,
            };
            let mut cue = cue(s, at, 0.0);
            if let Some((t, fall)) = f.fallen {
                cue.show = Show::Dead { t, fall };
            }
            let m = f.puppet.update(&cue, dt);
            out[0] = 1.0;
            out[1..4].copy_from_slice(&motion.pos.to_array());
            out[4] = (f.puppet.body.steps % 4096) as f32;
            out[5..8].copy_from_slice(&(f.puppet.body.joints.neck - motion.pos).to_array());
            for (m, o) in m.iter().zip(out[HEAD..].as_chunks_mut::<16>().0) {
                o.copy_from_slice(&m.to_cols_array());
            }
        }
        out
    }
}
