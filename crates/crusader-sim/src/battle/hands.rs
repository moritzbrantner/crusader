//! What a soldier's hands do from tick to tick: winding, striking, guarding, drawing, loading.

use glam::Vec3;

use super::{Battle, Event};
use crate::army::Hands;
use crate::soldier::*;

impl Battle {
    /// The action state machine of soldier `i`.
    pub(super) fn act(&mut self, i: usize, dt: f32) {
        let riding = self.soldiers.at(i).saddle.mount.is_some();
        let rules = self.rules;
        let shielded = self.soldiers.fighter(i).has_shield();
        let mut s = self.soldiers.arms(i);
        if !s.vitals.alive {
            return;
        }
        s.hands.breathe(dt);
        let c = *s.controls;
        let info = s.role.info();
        let stats = s.role.melee();
        // Out of breath he strikes slowly.
        let pace = if s.hands.breath < Hands::TIRED {
            0.78
        } else {
            1.0
        } * rules.pace;
        let mut spent = 0.0;
        let mut action = s.hands.action;
        let wield = s.hands.wield;
        let pos = s.motion.pos;
        let mut quiver = *s.quiver;
        let mut fire = None;
        let mut start_swing = None;
        let mut kick_now = false;
        let mut switch_to = None;
        // A shield driven aside comes up where it hangs.
        let hangs = (shielded && s.hands.driven > 0.0).then_some(s.hands.board);
        let raised = hangs.or(c.block_dir).unwrap_or(Side::ABOVE);
        match &mut action {
            Action::Idle => {
                if c.switch_weapon && info.ranged.is_some() {
                    action = Action::Switch { t: 0.0 };
                } else if wield == Wield::Ranged {
                    if !quiver.loaded && quiver.ammo == 0 {
                        action = Action::Switch { t: 0.0 };
                    } else if !quiver.loaded {
                        let r = ranged_stats(info.ranged.unwrap_or(RangedWeapon::CompositeBow));
                        action = Action::Reload {
                            t: 0.0,
                            dur: r.reload,
                        };
                    } else if c.attack {
                        action = Action::Aim { t: 0.0 };
                    } else if c.kick {
                        action = Action::Kick {
                            t: 0.0,
                            done: false,
                        };
                    }
                } else if c.block {
                    action = Action::Block {
                        dir: raised,
                        t: 0.0,
                    };
                } else if c.attack {
                    let dir = stats.able(
                        c.attack_dir.unwrap_or(AttackDir::Slash(Side::RIGHT)),
                        riding,
                    );
                    action = Action::Ready { dir, t: 0.0 };
                } else if c.kick {
                    action = Action::Kick {
                        t: 0.0,
                        done: false,
                    };
                }
            }
            Action::Ready { dir, t } => {
                // After a parry the weapon is back at once.
                let quick = if s.hands.riposte > 0.0 && *t < stats.windup {
                    2.0
                } else {
                    1.0
                };
                *t += dt * pace * quick;
                if c.block && *t < stats.windup * 0.9 {
                    // A feint: abandon the blow and block.
                    spent = 0.04;
                    action = Action::Block {
                        dir: raised,
                        t: 0.0,
                    };
                } else if !c.attack && *t < rules.tap * quick && stats.thrust > 0.0 {
                    *dir = AttackDir::stab(match (*dir, c.attack_dir) {
                        (_, Some(AttackDir::Slash(side))) | (AttackDir::Slash(side), _) => side,
                        _ => Side::BELOW,
                    });
                } else if let (AttackDir::Slash(from), Some(want)) = (*dir, c.attack_dir)
                    && let AttackDir::Slash(to) = stats.able(want, riding)
                    && from != to
                {
                    // Half the circle takes as long as winding up.
                    let most = f32::from(Side::STEPS / 2) * dt / stats.windup;
                    *dir = AttackDir::Slash(from.turned(to, most.ceil() as i16));
                } else if c.attack
                    && let (AttackDir::Stab { .. }, Some(want @ AttackDir::Slash(_))) =
                        (*dir, c.attack_dir)
                    && let led @ AttackDir::Stab { .. } = stats.able(want, riding)
                {
                    // A spear stabs from above or below, as it is held.
                    *dir = led;
                } else if !c.attack && *t >= stats.windup {
                    // Led round below he may be where nobody strikes from.
                    *dir = stats.able(*dir, riding);
                    let charge = ((*t - stats.windup) / rules.charging).min(1.0);
                    start_swing = Some((*dir, charge));
                }
            }
            Action::Swing { dir, t, led, .. } => {
                *t += dt * pace;
                // On its way to the crosshair it can still be led round a little.
                if let (AttackDir::Slash(from), Some(AttackDir::Slash(to))) = (*dir, c.attack_dir)
                    && *t < stats.swing * 0.5
                {
                    let next = from.turned(to, LEADS);
                    let round = i16::from(*led) + from.round(next);
                    if f32::from(round.abs()) * Side::STEP <= rules.led
                        && stats.able(AttackDir::Slash(next), riding) == AttackDir::Slash(next)
                    {
                        *dir = AttackDir::Slash(next);
                        *led = round as i8;
                    }
                }
                if *t >= stats.swing {
                    action = Action::Recover {
                        t: 0.0,
                        dur: stats.recover,
                        dir: *dir,
                        bounced: false,
                    };
                }
            }
            Action::Recover { t, dur, .. } => {
                *t += dt * pace;
                if *t >= *dur {
                    action = Action::Idle;
                }
            }
            Action::Block { dir, t } => {
                *t += dt;
                if let Some(want) = c.block_dir {
                    // A blade is there at once, a board has to be carried round.
                    *dir = if shielded {
                        let slow = if hangs.is_some() { 0.3 } else { 1.0 };
                        let most = rules.turning * slow * dt / Side::STEP;
                        dir.turned(want, most.round().max(1.0) as i16)
                    } else {
                        want
                    };
                }
                s.hands.board = *dir;
                if !c.block {
                    action = Action::Idle;
                } else if c.attack && *t > 0.15 {
                    let d = stats.able(
                        c.attack_dir.unwrap_or(AttackDir::Slash(Side::RIGHT)),
                        riding,
                    );
                    action = Action::Ready { dir: d, t: 0.0 };
                }
            }
            Action::Stagger { t, dur } => {
                *t += dt;
                if *t >= *dur {
                    action = Action::Idle;
                }
            }
            Action::Kick { t, done } => {
                *t += dt;
                if *t >= 0.16 && !*done {
                    *done = true;
                    kick_now = true;
                    spent = 0.1;
                }
                if *t >= 0.5 {
                    action = Action::Idle;
                }
            }
            Action::Down { t } => {
                *t += dt;
                if *t >= LIES + RISES {
                    action = Action::Idle;
                }
            }
            Action::Aim { .. } | Action::Reload { .. } if c.switch_weapon => {
                action = Action::Switch { t: 0.0 };
            }
            Action::Aim { t } => {
                *t += dt;
                let r = ranged_stats(info.ranged.unwrap_or(RangedWeapon::CompositeBow));
                let min = match info.ranged {
                    Some(RangedWeapon::Crossbow) => r.draw,
                    _ => r.draw * 0.35,
                };
                if !c.attack {
                    if *t >= min {
                        let draw = (*t / r.draw).min(1.0);
                        fire = Some((r, draw, *t));
                        action = Action::Reload {
                            t: 0.0,
                            dur: r.reload,
                        };
                    } else {
                        action = Action::Idle;
                    }
                } else if c.block {
                    action = Action::Idle;
                }
            }
            Action::Reload { t, dur } => {
                *t += dt;
                if *t >= *dur {
                    action = Action::Idle;
                    quiver.loaded |= quiver.ammo > 0;
                }
            }
            Action::Switch { t } => {
                *t += dt;
                if *t >= 0.55 {
                    action = Action::Idle;
                    switch_to = Some(match wield {
                        Wield::Melee => Wield::Ranged,
                        Wield::Ranged => Wield::Melee,
                    });
                }
            }
        }
        if let Some((dir, charge)) = start_swing {
            action = Action::Swing {
                dir,
                t: 0.0,
                charge,
                led: 0,
            };
            spent = if stats.two_handed { 0.12 } else { 0.09 };
            s.hands.riposte = 0.0;
            self.events.push(Event::Swing {
                soldier: i,
                pos: pos + Vec3::Y * 1.4,
                heavy: stats.two_handed
                    || charge > 0.6
                    || dir.slash().is_some_and(|s| s.apart(Side::ABOVE) < 30.0),
            });
        }
        s.hands.action = action;
        if spent > 0.0 {
            s.hands.spend(spent * rules.breath);
        }
        *s.quiver = quiver;
        if let Some(w) = switch_to {
            s.hands.wield = w;
        }
        if let Some((r, draw, held)) = fire {
            self.fire(i, r, draw, held);
        }
        if kick_now {
            self.kick(i);
        }
    }
}
