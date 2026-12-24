//! What a soldier of the battle does, told to the puppet that shows it: `crusader-sim`'s state and
//! events in, `crusader-melee`'s cues out. The desktop and the browser pose their figures from the
//! same cues, so a blow looks alike in both.

use crusader_melee::puppet::{Cue, Hold, Show};
use crusader_sim::Battle;
use crusader_sim::army::{Fighter, Soldier};
use crusader_sim::battle::Event;
use crusader_sim::soldier::*;
use glam::{Quat, Vec2, Vec3};

/// Where a soldier is drawn, and which way he looks.
#[derive(Clone, Copy, Debug)]
pub struct Stand {
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
}

/// The cue for a soldier in the field standing at `at`, `late` seconds before the simulation's
/// last word on him.
pub fn cue(s: Soldier<'_>, at: Stand, late: f32) -> Cue {
    let info = s.info();
    let (hold, length) = hold(info.melee);
    Cue {
        pos: at.pos,
        vel: s.motion.vel,
        yaw: at.yaw,
        pitch: at.pitch,
        grounded: s.motion.grounded,
        hold,
        length,
        shield: info.shield.is_some() && s.vitals.shield_hp > 0.0,
        ranged: (s.hands.wield == Wield::Ranged)
            .then(|| info.ranged == Some(RangedWeapon::Crossbow)),
        loaded: s.quiver.loaded,
        mount: s.saddle.mount.map(|m| (m.heading, m.speed, m.gait)),
        show: show(s.fighter(), late),
    }
}

/// How each weapon is held and how far it reaches from the fist; as modelled in
/// art/figures/dress.py.
pub fn hold(w: MeleeWeapon) -> (Hold, f32) {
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

/// Whom `e` shakes, and which way it pushes him.
pub fn jolts(b: &Battle, e: &Event) -> impl Iterator<Item = (usize, Vec3)> {
    let away = |from: usize, to: usize| {
        let at = |i: usize| b.soldiers.at(i).motion.pos;
        (at(to) - at(from)).normalize_or_zero()
    };
    let shaken = match *e {
        Event::Hit {
            attacker,
            victim,
            damage,
            part,
            ..
        } if part != BodyPart::Horse => {
            let push = away(attacker, victim) * (damage * 0.045).min(2.2);
            [Some((victim, push)), None]
        }
        Event::Blocked {
            attacker, defender, ..
        } => {
            let way = away(attacker, defender);
            [Some((defender, way * 0.8)), Some((attacker, way * -0.7))]
        }
        Event::Kick {
            attacker, victim, ..
        } => [Some((victim, away(attacker, victim) * 1.6)), None],
        _ => [None, None],
    };
    shaken.into_iter().flatten()
}

fn side(d: AttackDir) -> (Vec2, bool) {
    match d {
        AttackDir::Left => (Vec2::NEG_X, false),
        AttackDir::Right => (Vec2::X, false),
        AttackDir::Overhead => (Vec2::Y, false),
        AttackDir::Thrust => (Vec2::NEG_Y, true),
    }
}

/// What a soldier is doing, `late` seconds before the simulation's last word on it.
fn show(s: Fighter<'_>, late: f32) -> Show {
    let stats = s.role.melee();
    let since = |t: f32| (t - late).max(0.0);
    if let Some((_, tip)) = s.lance_world() {
        let back = Quat::from_rotation_y(-s.motion.yaw);
        let tip = back * (tip - s.motion.pos) - Vec3::Y * s.saddle.rise();
        return Show::Couched { tip };
    }
    match s.hands.action {
        Action::Ready { dir, t } => {
            let u = (since(t) / stats.windup).min(1.0);
            let (hilt, tip) = blade(dir, BladePhase::Ready(u), stats.reach);
            let (side, thrust) = side(dir);
            Show::Wind {
                side,
                thrust,
                blade: (tip - hilt).normalize_or(Vec3::NEG_Z),
                tip,
            }
        }
        Action::Swing { dir, t, .. } => {
            let u = (since(t) / stats.swing).min(1.0);
            let (hilt, tip) = blade(dir, BladePhase::Swing(u), stats.reach);
            let (side, thrust) = side(dir);
            Show::Strike {
                side,
                thrust,
                blade: (tip - hilt).normalize_or(Vec3::NEG_Z),
                tip,
                u,
            }
        }
        Action::Recover { t, dur, .. } => Show::Recover { u: since(t) / dur },
        Action::Block { dir, .. } => Show::Guard {
            side: side(dir).0 * if dir == AttackDir::Thrust { 0.6 } else { 1.0 },
        },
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
        Action::Idle | Action::Switch { .. } => Show::Idle,
    }
}
