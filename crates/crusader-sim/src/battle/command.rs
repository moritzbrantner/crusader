//! Orders: who hears them and who follows.

use glam::Vec2;

use super::Battle;
use crate::ai;

impl Battle {
    pub(super) fn dismiss(&mut self, leader: usize) {
        for mut s in &mut self.soldiers {
            if s.brain.leader == leader {
                s.brain.order = None;
            }
        }
    }

    pub fn order(&mut self, order: ai::Order) -> usize {
        self.order_by(self.player, order)
    }

    /// Keep a detachment together between orders, filling vacancies from the
    /// nearest unassigned allies. Another player's troops stay under their command.
    pub fn order_by(&mut self, p: usize, order: ai::Order) -> usize {
        let leader = self.soldiers.at(p);
        if !leader.vitals.alive || self.winner.is_some() {
            return 0;
        }
        let (at, team, command) = (leader.motion.pos, leader.role.team, leader.command());
        let order = match order {
            ai::Order::Hold(_) => ai::Order::Hold(Vec2::new(at.x, at.z)),
            o => o,
        };
        let mut candidates = Vec::new();
        for (i, s) in self.soldiers.iter().enumerate() {
            if i == p
                || !s.vitals.alive
                || s.role.team != team
                || s.role.dummy
                || s.seat.human
                || (i == self.player && !self.autopilot)
                || (s.brain.order.is_some() && s.brain.leader != p)
            {
                continue;
            }
            let distance = s.motion.pos.distance_squared(at);
            if distance < command.range.powi(2) {
                candidates.push((s.brain.order.is_none(), distance, i));
            }
        }
        candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
        candidates.truncate(command.capacity);
        if candidates.is_empty() {
            return 0;
        }
        self.dismiss(p);
        for &(_, _, i) in &candidates {
            let mut s = self.soldiers.at_mut(i);
            s.brain.order = Some(order);
            s.brain.leader = p;
        }
        candidates.len()
    }

    /// How many of the player's men follow an order, and which.
    pub fn following(&self) -> Option<(crate::ai::Order, usize)> {
        let team = self.player().role.team;
        let mut first = None;
        let mut n = 0;
        for s in &self.soldiers {
            if s.vitals.alive
                && s.role.team == team
                && s.brain.leader == self.player
                && let Some(o) = s.brain.order
            {
                first.get_or_insert(o);
                n += 1;
            }
        }
        first.map(|o| (o, n))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BattleConfig;
    use crate::battle::TICK;
    use crate::soldier::BodyPart;
    use glam::Vec3;

    #[test]
    fn captures_expand_command_without_taking_another_leaders_troops() {
        let mut b = Battle::new(BattleConfig::default());
        let p = b.player;
        let team = b.player().role.team;
        let at = b.points[0].pos;
        b.points[0].owner = None;
        b.points[0].progress = 0.9999;
        for mut s in &mut b.soldiers {
            s.vitals.alive = s.role.team == team;
            s.motion.pos = at;
        }
        b.soldiers.at_mut(1).seat.human = true;
        assert_eq!(b.order(ai::Order::FollowMe), 6);
        assert_eq!(b.order_by(1, ai::Order::Charge), 6);
        assert_eq!(b.following(), Some((ai::Order::FollowMe, 6)));
        b.capture(TICK);
        assert_eq!(b.player().record.captures, 1);
        assert_eq!(b.order(ai::Order::Hold(Vec2::ZERO)), 12);
        b.soldiers.at_mut(p).record.kills = 6;
        assert_eq!(b.order(ai::Order::Charge), 20);
        assert_eq!(
            b.soldiers
                .iter()
                .filter(|s| s.brain.order.is_some() && s.brain.leader == 1)
                .count(),
            6
        );
        b.release_human(1);
        assert_eq!(b.following(), Some((ai::Order::Charge, 20)));
        b.kill(p, None, Vec3::Z, BodyPart::Head, "test");
        assert_eq!(b.following(), None);
    }
}
