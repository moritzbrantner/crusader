//! What a battle is fought for: banners, tickets, waves and who has won.

use super::{Battle, Event, team_index};
use crate::Team;
use crate::maths::Exact;
use crate::soldier::*;

impl Battle {
    pub(super) fn capture(&mut self, dt: f32) {
        for p in &mut self.points {
            p.counts = [0, 0];
        }
        for s in self.soldiers.stands() {
            if !s.vitals.alive {
                continue;
            }
            for p in &mut self.points {
                if p.contains(s.motion.pos) {
                    p.counts[team_index(s.role.team)] += 1;
                }
            }
        }
        for (k, p) in self.points.iter_mut().enumerate() {
            let diff = p.counts[0] as f32 - p.counts[1] as f32;
            if diff == 0.0 {
                continue;
            }
            let rate = 0.05 * diff.abs().min(4.0).power(0.8) * diff.signum();
            let before = p.owner;
            p.progress = (p.progress + rate * dt).clamp(-1.0, 1.0);
            if p.progress >= 1.0 {
                p.owner = Some(Team::Crusaders);
            } else if p.progress <= -1.0 {
                p.owner = Some(Team::Saracens);
            } else if (p.owner == Some(Team::Crusaders) && p.progress <= 0.0)
                || (p.owner == Some(Team::Saracens) && p.progress >= 0.0)
            {
                p.owner = None;
            }
            if p.owner != before {
                self.events.push(Event::Captured {
                    point: k,
                    team: p.owner,
                });
                if let Some(t) = p.owner {
                    self.stats[team_index(t)].captures += 1;
                    for mut s in &mut self.soldiers {
                        if s.vitals.alive && s.role.team == t && p.contains(s.motion.pos) {
                            s.record.captures = s.record.captures.saturating_add(1);
                        }
                    }
                }
            }
        }
        // Holding most banners bleeds the enemy's reinforcements.
        self.objective_t += dt;
        if self.objective_t >= 4.0 {
            self.objective_t -= 4.0;
            // Each supply pulse gives at most one round, even in overlapping zones.
            for mut s in &mut self.soldiers {
                if s.vitals.alive
                    && let Some(weapon) = class_info(s.role.class).ranged
                    && s.quiver.ammo < ranged_stats(weapon).ammo
                    && self
                        .points
                        .iter()
                        .any(|p| p.secure_for(s.role.team) && p.contains(s.motion.pos))
                {
                    s.quiver.ammo += 1;
                }
            }
            let held = [
                self.points
                    .iter()
                    .filter(|p| p.owner == Some(Team::Crusaders))
                    .count(),
                self.points
                    .iter()
                    .filter(|p| p.owner == Some(Team::Saracens))
                    .count(),
            ];
            let n = self.points.len();
            for t in 0..2 {
                if held[t] * 2 > n {
                    self.tickets[1 - t] -= 1;
                }
            }
        }
    }

    fn result(&self) -> Option<Team> {
        use std::cmp::Ordering;
        let [a, b] = self.tickets;
        if a > 0 && b > 0 && self.deadline.is_none_or(|end| self.time < end) {
            return None;
        }
        // Compare fractions without rounding on asymmetric siege maps. A true
        // tie continues until the next lead in reserves, banners or kills.
        let held = |team| self.points.iter().filter(|p| p.owner == Some(team)).count();
        let lead = (i64::from(a) * i64::from(self.start_tickets[1]))
            .cmp(&(i64::from(b) * i64::from(self.start_tickets[0])))
            .then_with(|| held(Team::Crusaders).cmp(&held(Team::Saracens)))
            .then_with(|| self.stats[0].kills.cmp(&self.stats[1].kills));
        match lead {
            Ordering::Greater => Some(Team::Crusaders),
            Ordering::Less => Some(Team::Saracens),
            Ordering::Equal => None,
        }
    }

    pub(super) fn reinforce(&mut self) {
        if self.winner.is_some() {
            return;
        }
        if let Some(team) = self.result() {
            self.tickets = self.tickets.map(|n| n.max(0));
            self.winner = Some(team);
            self.events.push(Event::Victory { team });
            return;
        }
        if self.tickets.iter().all(|n| *n <= 0) {
            // Simultaneous exhaustion with identical scores needs a playable tiebreak.
            self.tickets = [1, 1];
        }
        for (t, team) in [Team::Crusaders, Team::Saracens].into_iter().enumerate() {
            if self.time < self.next_wave[t] {
                continue;
            }
            let interval = if self.spec.attacker == Some(team) {
                9.0
            } else {
                11.0
            };
            self.next_wave[t] = self.time + interval;
            let mut any = false;
            for i in 0..self.soldiers.len() {
                let s = self.soldiers.at(i);
                if s.role.team != team
                    || s.vitals.alive
                    || (i == self.player && !self.autopilot)
                    || s.seat.human
                    || self.tickets[t] <= 0
                {
                    continue;
                }
                if s.vitals.respawn_at <= self.time && s.record.deaths > 0 {
                    let mounted = s.role.class.mounted();
                    let camp = mounted.then_some(self.points.len());
                    let spot = self.pick_spawn(team, camp, mounted);
                    self.spawn(i, spot);
                    any = true;
                }
            }
            if any {
                self.events.push(Event::Wave { team });
            }
        }
    }

    /// The seconds until the next reinforcement wave of `team`.
    pub fn wave_in(&self, team: Team) -> f32 {
        (self.next_wave[team_index(team)] - self.time).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BattleConfig;
    use crate::battle::MATCH_SECONDS;

    #[test]
    fn deadline_compares_fractions_then_control_and_only_awards_one_victory() {
        let mut b = Battle::new(BattleConfig::default());
        b.start_tickets = [1000, 800];
        b.tickets = [500, 400];
        for p in &mut b.points {
            p.owner = None;
        }
        b.time = MATCH_SECONDS - 1.;
        b.points[0].owner = Some(Team::Saracens);
        assert_eq!(b.result(), None);
        b.time = MATCH_SECONDS;
        assert_eq!(b.result(), Some(Team::Saracens));
        b.points[0].owner = None;
        assert_eq!(b.result(), None);
        b.tickets[1] += 1;
        b.reinforce();
        b.tick();
        assert_eq!(b.winner, Some(Team::Saracens));
        assert_eq!(
            b.events
                .iter()
                .filter(|e| matches!(e, Event::Victory { .. }))
                .count(),
            1
        );
        assert_eq!(b.time, MATCH_SECONDS);
    }

    #[test]
    fn simultaneous_exhaustion_gives_a_tied_field_one_more_ticket_each() {
        let mut b = Battle::new(BattleConfig::default());
        for point in &mut b.points {
            point.owner = None;
        }
        b.tickets = [0, 0];
        b.reinforce();
        assert_eq!(b.tickets, [1, 1]);
        assert_eq!(b.winner, None);
        b.tickets[0] -= 1;
        b.reinforce();
        assert_eq!(b.winner, Some(Team::Saracens));
    }
}
