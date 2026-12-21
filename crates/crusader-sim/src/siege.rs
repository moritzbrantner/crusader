//! Camp control gates a battery. Once launched, a stone cannot follow a moving target.
use crate::{
    Team,
    battle::{CapturePoint, team_index},
    layout::{Layout, PropKind},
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
        operator: &crate::soldier::Soldier,
        yaw: f32,
    ) -> Option<Aim> {
        if !operator.alive
            || operator.mount.is_some()
            || operator.team != self.team
            || !points[self.camp].secure_for(self.team)
        {
            return None;
        }
        let distance = |(from, heavy): &(Vec3, bool)| {
            operator
                .pos
                .distance_squared(*from - Vec3::Y * if *heavy { 6. } else { 3. })
        };
        let &(from, heavy) = self
            .engines
            .iter()
            .filter(|e| distance(e) < 36.)
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
        let forward = Vec3::new(-yaw.sin(), 0., -yaw.cos());
        let (point, _) = points
            .iter()
            .enumerate()
            .filter(|(_, p)| in_range(from, heavy, p.pos) && p.owner != Some(self.team))
            .map(|(i, p)| {
                (
                    i,
                    (p.pos - operator.pos)
                        .with_y(0.)
                        .normalize_or_zero()
                        .dot(forward),
                )
            })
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
