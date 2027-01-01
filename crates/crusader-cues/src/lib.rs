//! What a soldier of the battle does, told to the puppet that shows it: `crusader-sim`'s state and
//! events in, `crusader-melee`'s cues out. The desktop and the browser pose their figures from the
//! same cues, so a blow looks alike in both.

pub mod camp;
pub mod coach;
pub mod crowd;
pub mod drills;
pub mod engines;
pub mod figures;

use crusader_melee::puppet::{Cue, Hold, Show};
use crusader_melee::solid::Board;
use crusader_sim::Battle;
use crusader_sim::army::{Fighter, Soldier};
use crusader_sim::battle::Event;
use crusader_sim::soldier::*;
use glam::{Quat, Vec3};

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
    let shield = board(info).filter(|_| s.vitals.shield_hp > 0.0);
    Cue {
        pos: at.pos,
        vel: s.motion.vel,
        yaw: at.yaw,
        pitch: at.pitch,
        grounded: s.motion.grounded,
        hold,
        length,
        butt: s.melee().butt,
        across: s.melee().across,
        shield,
        ranged: (s.hands.wield == Wield::Ranged)
            .then(|| info.ranged == Some(RangedWeapon::Crossbow)),
        loaded: s.quiver.loaded,
        mount: s.saddle.mount.map(|m| (m.heading, m.speed, m.gait)),
        drill: drills::drill((info.melee, shield, s.saddle.mount.is_some())),
        show: show(s.fighter(), late),
    }
}

/// The shield men of this kind carry.
pub fn board(info: ClassInfo) -> Option<Board> {
    info.shield.map(|s| match s {
        ShieldKind::Kite => Board::Kite,
        ShieldKind::Round => Board::Round(0.33),
    })
}

/// How each weapon is held and how far it reaches from the fist.
pub fn hold(w: MeleeWeapon) -> (Hold, f32) {
    let stats = melee_stats(w);
    let hold = match w {
        MeleeWeapon::Spear | MeleeWeapon::Lance => Hold::Pole,
        _ if stats.two_handed => Hold::Two,
        _ => Hold::One,
    };
    (hold, stats.length)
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
            attacker,
            defender,
            broken,
            ..
        } => {
            let way = away(attacker, defender);
            let hard = if broken { 1.5 } else { 0.8 };
            [Some((defender, way * hard)), Some((attacker, way * -0.7))]
        }
        Event::Kick {
            attacker, victim, ..
        } => [Some((victim, away(attacker, victim) * 1.6)), None],
        _ => [None, None],
    };
    shaken.into_iter().flatten()
}

/// What he is doing, `late` seconds before the simulation's last word on it.
fn show(s: Fighter<'_>, late: f32) -> Show {
    let since = |t: f32| (t - late).max(0.0);
    if let Some((_, tip)) = s.lance_world() {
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
        Action::Down { t } => Show::Down { t: since(t) },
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
