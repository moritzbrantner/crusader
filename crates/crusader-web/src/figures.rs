//! What the browser draws of every soldier: his skeleton's matrices, posed by crusader-melee
//! from what the battle says he is doing.
use crusader_melee::puppet::{Cue, Hold, Puppet, Show};
use crusader_melee::rig::rig;
use crusader_sim::Battle;
use crusader_sim::army::Fighter;
use crusader_sim::soldier::*;
use glam::{Quat, Vec2, Vec3};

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

fn side(d: AttackDir) -> (Vec2, bool) {
    match d {
        AttackDir::Left => (Vec2::NEG_X, false),
        AttackDir::Right => (Vec2::X, false),
        AttackDir::Overhead => (Vec2::Y, false),
        AttackDir::Thrust => (Vec2::NEG_Y, true),
    }
}

/// How each weapon is held and how far it reaches from the fist; as modelled in
/// art/figures/dress.py.
fn hold(w: MeleeWeapon) -> (Hold, f32) {
    match w {
        MeleeWeapon::ArmingSword => (Hold::One, 0.86),
        MeleeWeapon::Falchion | MeleeWeapon::Mace => (Hold::One, 0.72),
        MeleeWeapon::Sabre => (Hold::One, 0.84),
        MeleeWeapon::Dagger => (Hold::One, 0.4),
        MeleeWeapon::GreatSword => (Hold::Two, 1.12),
        MeleeWeapon::BeardedAxe => (Hold::Two, 0.92),
        MeleeWeapon::Spear => (Hold::Pole, 1.55),
        MeleeWeapon::Lance => (Hold::Pole, 3.0),
    }
}

fn show(s: Fighter<'_>) -> Show {
    let stats = s.role.melee();
    let back = Quat::from_rotation_y(-s.motion.yaw);
    let own = |p: Vec3| back * (p - s.motion.pos) - Vec3::Y * s.saddle.rise();
    if let Some((_, tip)) = s.lance_world() {
        return Show::Couched { tip: own(tip) };
    }
    match s.hands.action {
        Action::Ready { dir, .. } | Action::Swing { dir, .. } => {
            let Some((hilt, tip)) = s.blade_world() else {
                return Show::Idle;
            };
            let (side, thrust) = side(dir);
            let (hilt, tip) = (own(hilt), own(tip));
            let blade = (tip - hilt).normalize_or(Vec3::NEG_Z);
            match s.hands.action {
                Action::Swing { t, .. } => Show::Strike {
                    side,
                    thrust,
                    blade,
                    tip,
                    u: (t / stats.swing).min(1.0),
                },
                _ => Show::Wind {
                    side,
                    thrust,
                    blade,
                    tip,
                },
            }
        }
        Action::Recover { t, dur, .. } => Show::Recover { u: t / dur },
        Action::Block { dir, .. } => Show::Guard {
            side: side(dir).0 * if dir == AttackDir::Thrust { 0.6 } else { 1.0 },
        },
        Action::Kick { t, .. } => Show::Kick { u: t / 0.5 },
        Action::Stagger { t, dur } => Show::Stagger { u: t / dur },
        Action::Aim { t } => Show::Aim {
            draw: s
                .role
                .info()
                .ranged
                .map_or(1.0, |r| (t / ranged_stats(r).draw).min(1.0)),
        },
        Action::Reload { t, dur } => Show::Reload { u: t / dur },
        Action::Idle | Action::Switch { .. } => Show::Idle,
    }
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
            let info = s.info();
            let (hold, length) = hold(info.melee);
            let ranged = (s.hands.wield == Wield::Ranged)
                .then(|| info.ranged == Some(RangedWeapon::Crossbow));
            let cue = Cue {
                pos: motion.pos,
                vel: motion.vel,
                yaw: motion.yaw,
                pitch: motion.pitch,
                grounded: motion.grounded,
                hold,
                length,
                shield: info.shield.is_some() && vitals.shield_hp > 0.0,
                ranged,
                loaded: s.quiver.loaded,
                mount: s.saddle.mount.map(|m| (m.heading, m.speed, m.gait)),
                show: match f.fallen {
                    Some((t, fall)) => Show::Dead { t, fall },
                    None => show(s.fighter()),
                },
            };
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
