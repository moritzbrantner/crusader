//! Camp control gates a battery. Once launched, a stone cannot follow a moving target.
use crate::maths::Exact;
use crate::{
    Team,
    battle::{Battle, CapturePoint, Event, team_index},
    layout::{Layout, PropKind},
    soldier::{BodyPart, DamageType},
};
use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stone {
    pub from: Vec3,
    pub target: Vec3,
    pub launched: f32,
    pub heavy: bool,
}

impl Stone {
    pub fn flight(self) -> f32 {
        if self.heavy { 5.5 } else { 4.0 }
    }
    pub fn radius(self) -> f32 {
        if self.heavy { 8.0 } else { 6.0 }
    }
    pub fn remaining(self, time: f32) -> f32 {
        self.launched + self.flight() - time
    }
    pub fn position(self, time: f32) -> Vec3 {
        let t = (time - self.launched).clamp(0., self.flight());
        self.from.lerp(self.target, t / self.flight()) + Vec3::Y * (4.905 * t * (self.flight() - t))
    }
}

/// The same solution drives the local prompt and the authoritative release.
pub struct Aim {
    pub point: usize,
    pub heavy: bool,
    pub wait: f32,
    from: Vec3,
}

fn in_range(from: Vec3, heavy: bool, target: Vec3) -> bool {
    let distance = target.distance(from);
    distance > 35. && distance <= if heavy { 240. } else { 145. }
}

pub(crate) struct Battery {
    engines: Vec<(Vec3, bool)>,
    camp: usize,
    team: Team,
    next: usize,
    pub(crate) ready: f32,
    auto_after: f32,
}

impl Battery {
    pub fn new(layout: &Layout, points: &[CapturePoint]) -> Option<Self> {
        let engines: Vec<_> = layout
            .props
            .iter()
            .filter_map(|p| match p.kind {
                PropKind::Trebuchet => Some((p.pos + Vec3::Y * 6., true)),
                PropKind::Mangonel => Some((p.pos + Vec3::Y * 3., false)),
                _ => None,
            })
            .collect();
        let origin = engines.first()?.0;
        let (camp, p) = points.iter().enumerate().min_by(|(_, a), (_, b)| {
            a.pos
                .distance_squared(origin)
                .total_cmp(&b.pos.distance_squared(origin))
        })?;
        Some(Self {
            engines,
            camp,
            team: p.owner?,
            next: 0,
            ready: 0.,
            auto_after: 12.,
        })
    }

    pub fn aim(
        &self,
        time: f32,
        points: &[CapturePoint],
        operator: crate::army::Soldier<'_>,
        yaw: f32,
    ) -> Option<Aim> {
        if !operator.vitals.alive
            || operator.saddle.mount.is_some()
            || operator.role.team != self.team
            || !points[self.camp].secure_for(self.team)
        {
            return None;
        }
        let at = operator.motion.pos;
        let distance = |(from, heavy): &(Vec3, bool)| {
            at.distance_squared(*from - Vec3::Y * if *heavy { 6. } else { 3. })
        };
        let &(from, heavy) = self
            .engines
            .iter()
            .filter(|e| distance(e) < 36.)
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
        let forward = Vec3::new(-yaw.sine(), 0., -yaw.cosine());
        let (point, _) = points
            .iter()
            .enumerate()
            .filter(|(_, p)| in_range(from, heavy, p.pos) && p.owner != Some(self.team))
            .map(|(i, p)| (i, (p.pos - at).with_y(0.).normalize_or_zero().dot(forward)))
            .filter(|(_, dot)| *dot > 0.85)
            .max_by(|a, b| a.1.total_cmp(&b.1))?;
        Some(Aim {
            point,
            from,
            heavy,
            wait: (self.ready - time).max(0.),
        })
    }

    pub fn launch(&mut self, time: f32, points: &[CapturePoint], aim: Aim) -> Stone {
        self.ready = time + if aim.heavy { 16. } else { 10. };
        // Give a nearby player first choice of target after reloading.
        self.auto_after = self.ready + 3.;
        Stone {
            from: aim.from,
            target: points[aim.point].pos,
            heavy: aim.heavy,
            launched: time,
        }
    }

    pub fn fire(&mut self, time: f32, points: &[CapturePoint]) -> Option<Stone> {
        if time < self.auto_after {
            return None;
        }
        self.auto_after = time + 1.;
        if !points[self.camp].secure_for(self.team) {
            return None;
        }
        let (from, heavy) = self.engines[self.next];
        self.next = (self.next + 1) % self.engines.len();
        let enemy = 1 - team_index(self.team);
        let (point, _) = points
            .iter()
            .enumerate()
            .filter(|(_, p)| p.counts[enemy] > 0 && in_range(from, heavy, p.pos))
            .max_by_key(|(_, p)| p.counts[enemy])?;
        Some(self.launch(
            time,
            points,
            Aim {
                point,
                from,
                heavy,
                wait: 0.,
            },
        ))
    }
}

impl Battle {
    pub fn has_battery(&self) -> bool {
        self.battery.is_some()
    }

    pub fn siege_aim(&self, soldier: usize, yaw: f32) -> Option<Aim> {
        self.battery
            .as_ref()?
            .aim(self.time, &self.points, self.soldiers.get(soldier)?, yaw)
    }

    pub fn fire_engine(&mut self, soldier: usize, yaw: f32) {
        if self.stone.is_none()
            && self.winner.is_none()
            && let Some(aim) = self.siege_aim(soldier, yaw)
            && aim.wait == 0.
            && let Some(battery) = &mut self.battery
        {
            self.stone = Some(battery.launch(self.time, &self.points, aim));
        }
    }

    pub(crate) fn bombard(&mut self) {
        if let Some(stone) = self.stone {
            if stone.remaining(self.time) > 0. {
                return;
            }
            self.stone = None;
            self.events.push(Event::StoneImpact { pos: stone.target });
            for i in 0..self.soldiers.len() {
                let soldier = self.soldiers.at(i);
                let pos = soldier.motion.pos;
                let delta = pos - stone.target;
                let scale = 1. - delta.length() / stone.radius();
                if soldier.vitals.alive && scale > 0. {
                    self.damage(
                        i,
                        None,
                        scale * if stone.heavy { 155. } else { 115. },
                        BodyPart::Body,
                        DamageType::Blunt,
                        pos,
                        delta.normalize_or(Vec3::Y),
                        true,
                        if stone.heavy { "trebuchet" } else { "mangonel" },
                    );
                }
            }
        } else if let Some(battery) = &mut self.battery {
            self.stone = battery.fire(self.time, &self.points);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BattleConfig;
    use crate::maps::MapId;

    #[test]
    fn siege_fire_needs_a_secure_camp_and_hits_only_the_marked_ground() {
        for map in [MapId::Acre, MapId::Jerusalem, MapId::Beirut, MapId::Kerak] {
            let mut b = Battle::new(BattleConfig {
                map,
                ..Default::default()
            });
            let camp = b
                .points
                .iter()
                .position(|p| p.name.contains("Camp"))
                .unwrap();
            let enemy = 1 - team_index(b.points[camp].owner.unwrap());
            b.points[camp].counts[enemy] = 1;
            b.points[1].counts[enemy] = 2;
            b.time = 20.;
            b.bombard();
            assert!(b.stone.is_none());
            b.points[camp].counts[enemy] = 0;
            b.time += 2.;
            b.bombard();
            let stone = b.stone.unwrap_or_else(|| panic!("no battery on {map:?}"));
            assert_eq!(stone.target, b.points[1].pos);
            assert!(stone.position(b.time + 2.).y > stone.target.y);
            b.soldiers.at_mut(1).motion.pos = stone.target;
            b.soldiers.at_mut(2).motion.pos = stone.target + Vec3::X * 10.;
            let safe = b.soldiers.at(2).vitals.health;
            b.time += stone.flight();
            b.bombard();
            assert!(b.stone.is_none());
            assert!(b.soldiers.at(1).vitals.hurt_t == 0.);
            assert_eq!(b.soldiers.at(2).vitals.health, safe);
        }
    }

    #[test]
    fn operating_an_engine_requires_a_nearby_crew_and_respects_the_reload() {
        let mut b = Battle::new(BattleConfig {
            map: MapId::Acre,
            ..Default::default()
        });
        let operator = 1;
        for kind in [PropKind::Trebuchet, PropKind::Mangonel] {
            let engine = b.layout.props.iter().find(|p| p.kind == kind).unwrap().pos;
            let target = b.points[1].pos;
            let offset = engine - target;
            let yaw = offset.x.angle(offset.z);
            b.soldiers.at_mut(operator).motion.pos = engine + Vec3::X * 12.;
            assert!(b.siege_aim(operator, yaw).is_none());
            b.soldiers.at_mut(operator).motion.pos = engine + Vec3::X * 2.;
            b.fire_engine(operator, yaw);
            let stone = b.stone.take().expect("within reach and aimed at breach");
            assert_eq!(stone.heavy, kind == PropKind::Trebuchet);
            assert_eq!(stone.target, target);
            b.fire_engine(operator, yaw);
            assert!(b.stone.is_none());
            b.time += 20.;
        }
    }
}
