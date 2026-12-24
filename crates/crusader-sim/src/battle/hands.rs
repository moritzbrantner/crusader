//! What a soldier's hands do from tick to tick: winding, striking, guarding, drawing, loading.

use glam::Vec3;

use super::{Battle, Event};
use crate::soldier::*;

impl Battle {
    /// The action state machine of soldier `i`.
    pub(super) fn act(&mut self, i: usize, dt: f32) {
        let riding = self.soldiers.at(i).saddle.mount.is_some();
        let mut s = self.soldiers.arms(i);
        if !s.vitals.alive {
            return;
        }
        let c = *s.controls;
        let info = s.role.info();
        let stats = s.role.melee();
        let mut action = s.hands.action;
        let wield = s.hands.wield;
        let pos = s.motion.pos;
        let mut quiver = *s.quiver;
        let mut fire = None;
        let mut start_swing = None;
        let mut kick_now = false;
        let mut switch_to = None;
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
                        dir: c.block_dir.unwrap_or(Side::ABOVE),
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
                *t += dt;
                if c.block && *t < stats.windup * 0.9 {
                    // A feint: abandon the blow and block.
                    action = Action::Block {
                        dir: c.block_dir.unwrap_or(Side::ABOVE),
                        t: 0.0,
                    };
                } else if !c.attack && *t < TAP && stats.thrust > 0.0 {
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
                    start_swing = Some(*dir);
                }
            }
            Action::Swing { dir, t, .. } => {
                *t += dt;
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
                *t += dt;
                if *t >= *dur {
                    action = Action::Idle;
                }
            }
            Action::Block { dir, t } => {
                *t += dt;
                if let Some(d) = c.block_dir {
                    *dir = d;
                }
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
                }
                if *t >= 0.5 {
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
        if let Some(dir) = start_swing {
            action = Action::Swing {
                dir,
                t: 0.0,
                hit: false,
            };
            self.events.push(Event::Swing {
                soldier: i,
                pos: pos + Vec3::Y * 1.4,
                heavy: stats.two_handed || dir.slash().is_some_and(|s| s.apart(Side::ABOVE) < 30.0),
            });
        }
        s.hands.action = action;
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
