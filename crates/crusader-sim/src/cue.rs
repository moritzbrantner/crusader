//! What a soldier is seen to do, told to crusader-melee's puppets. Every client poses its figures
//! by this, and the blow in it is the one the battle strikes with.

use crusader_melee::puppet::{Cue, Hold, Show};
use glam::{Quat, Vec3};

use crate::army::{Fighter, Soldier};
use crate::soldier::*;

impl MeleeWeapon {
    pub fn hold(self) -> Hold {
        match self {
            MeleeWeapon::Spear | MeleeWeapon::Lance => Hold::Pole,
            w if melee_stats(w).two_handed => Hold::Two,
            _ => Hold::One,
        }
    }
}

/// What he is doing, `late` seconds before the simulation's last word on it.
fn show(s: Fighter<'_>, late: f32) -> Show {
    let since = |t: f32| (t - late).max(0.0);
    if let Some((_, tip)) = s.lance_world() {
        #[allow(clippy::disallowed_methods)] // Only drawn.
        let tip = Quat::from_rotation_y(-s.motion.yaw).mul_vec3(tip - s.motion.pos);
        return Show::Couched {
            tip: tip - Vec3::Y * s.saddle.rise(),
        };
    }
    if let Some(blow) = s.blow(late) {
        return match s.hands.action {
            Action::Swing { .. } => Show::Strike(blow),
            _ => Show::Wind(blow),
        };
    }
    match s.hands.action {
        Action::Recover { t, dur, .. } => Show::Recover { u: since(t) / dur },
        Action::Block { dir, .. } => Show::Guard { side: dir.vec() },
        Action::Kick { t, .. } => Show::Kick { u: since(t) / 0.5 },
        Action::Stagger { t, dur } => Show::Stagger { u: since(t) / dur },
        Action::Aim { t } => Show::Aim {
            draw: s
                .role
                .info()
                .ranged
                .map_or(1.0, |r| (since(t) / ranged_stats(r).draw).min(1.0)),
        },
        Action::Reload { t, dur } => Show::Reload { u: since(t) / dur },
        _ => Show::Idle,
    }
}

/// The cue for a living soldier where the simulation has him, doing what he did `late` seconds
/// before.
pub fn cue(s: Soldier<'_>, late: f32) -> Cue {
    let (m, info) = (s.motion, s.info());
    Cue {
        pos: m.pos,
        vel: m.vel,
        yaw: m.yaw,
        pitch: m.pitch,
        grounded: m.grounded,
        hold: info.melee.hold(),
        length: s.melee().length,
        shield: info.shield.is_some() && s.vitals.shield_hp > 0.0,
        ranged: (s.hands.wield == Wield::Ranged)
            .then(|| info.ranged == Some(RangedWeapon::Crossbow)),
        loaded: s.quiver.loaded,
        mount: s.saddle.mount.map(|m| (m.heading, m.speed, m.gait)),
        show: show(s.fighter(), late),
    }
}
