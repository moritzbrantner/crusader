//! Single-life combat rounds on a level patch of the chosen battlefield.
//! Prepare the ring before constructing physics and navigation so the rails
//! and cleared ground agree in every client.
use crate::battle::Event;
use crate::battle::RESPAWN;
use crate::layout::{Block, BlockKind, Layout, Stone};
use crate::maths::Exact;
use crate::soldier::Class;
use crate::terrain::{Ground, Terrain};
use crate::{Battle, BattleConfig, Team};
use glam::{Vec2, Vec3};

/// Half the width of the lists a round is mostly fought in.
pub const HALF: f32 = 19.;
/// Men abreast in a rank, and how far apart they and the ranks stand, metres.
const ABREAST: usize = 9;
const APART: f32 = 2.2;
/// Seconds until the fallen stand up again where they do.
const AGAIN: f32 = 2.4;

#[derive(Clone, Debug)]
pub struct Round {
    /// The player's side, himself first, and the other: anybody may fight anybody.
    pub ours: Vec<Class>,
    pub theirs: Vec<Class>,
    /// Between the front ranks, metres.
    pub distance: f32,
    /// The others only stand there.
    pub passive: bool,
    /// Half the width of the lists.
    pub half: f32,
    /// The fallen stand up again at their place, and nobody ever wins.
    pub again: bool,
}

impl Round {
    pub fn start(self, mut config: BattleConfig) -> Result<Battle, &'static str> {
        let fits = |side: &[Class]| (1..=64).contains(&side.len());
        if !fits(&self.ours)
            || !fits(&self.theirs)
            || !(2.0..=self.half * 1.6).contains(&self.distance)
        {
            return Err("Invalid combatants or starting distance");
        }
        config.army_size = self.ours.len().max(self.theirs.len());
        Ok(Battle::build(config, Some(self)))
    }

    /// Where the man in this place of a side of `count` stands, and as what: the first in the
    /// middle of the front rank, the rest beside and behind him.
    fn place(&self, ours: bool, slot: usize) -> Option<(Class, Vec2)> {
        let side = if ours { &self.ours } else { &self.theirs };
        let class = *side.get(slot)?;
        let rank = slot / ABREAST;
        let abreast = (side.len() - rank * ABREAST).min(ABREAST);
        let k = slot % ABREAST;
        let out = k.div_ceil(2) as f32 * if k % 2 == 1 { 1.0 } else { -1.0 };
        let middle = if abreast.is_multiple_of(2) { 0.5 } else { 0.0 };
        let back = self.distance * 0.5 + rank as f32 * APART * 1.2;
        let z = if ours { back } else { -back };
        Some((class, Vec2::new((out - middle) * APART, z)))
    }
}

/// Levels a square `half` metres to each side of the middle and rails it in.
pub fn prepare_ring(t: &mut Terrain, layout: &mut Layout, half: f32) {
    let level = t.height(0., 0.).max(1.);
    for (i, h) in t.heights.iter_mut().enumerate() {
        let pos = t.origin + Vec2::new((i % t.n) as f32, (i / t.n) as f32) * t.cell;
        let edge = pos.abs().max_element() - half;
        *h += (level - *h) * ((12. - edge) / 9.).clamp(0., 1.);
        if edge < 3. {
            t.ground[i] = Ground::Sand;
        }
    }
    layout
        .blocks
        .retain(|b| !b.contains_xz(Vec2::ZERO, half + 13.));
    layout
        .props
        .retain(|p| p.pos.x.abs().max(p.pos.z.abs()) > half + 4.);
    for i in 0..4 {
        let yaw = std::f32::consts::FRAC_PI_2 * i as f32;
        layout.blocks.push(Block {
            center: Vec3::new(yaw.sine() * half, level + 0.78, yaw.cosine() * half),
            half: Vec3::new(half + 0.15, 0.82, 0.15),
            yaw,
            stone: Stone::Wood,
            kind: BlockKind::Palisade,
            solid: true,
        });
    }
}

impl Battle {
    /// Half the width of the ground they fight on.
    pub fn half(&self) -> f32 {
        self.round.as_ref().map_or(self.spec.play_half, |r| r.half)
    }

    /// Everyone of the round at his place.
    pub(crate) fn draw_up(&mut self) {
        for i in 0..self.soldiers.len() {
            self.take_place(i);
        }
        self.player_class = self.player().role.class;
    }

    fn take_place(&mut self, i: usize) {
        let ours = self.soldiers.at(i).role.team == self.config.player_team;
        let slot = i % self.config.army_size;
        let Some(round) = &self.round else { return };
        let (Some((class, at)), passive) = (round.place(ours, slot), round.passive) else {
            return;
        };
        self.soldiers.at_mut(i).role.class = class;
        let feet = self.terrain.height(at.x, at.y) + 0.04;
        self.spawn(i, Vec3::new(at.x, feet, at.y));
        let yaw = if ours { 0. } else { std::f32::consts::PI };
        let mut s = self.soldiers.at_mut(i);
        s.role.dummy = !ours && passive;
        s.motion.yaw = yaw;
        s.motion.prev_yaw = yaw;
        if let Some(m) = &mut s.saddle.mount {
            m.heading = yaw;
        }
    }

    pub(crate) fn finish_round(&mut self) {
        if self.round.as_ref().is_some_and(|r| r.again) {
            for i in 0..self.soldiers.len() {
                let v = self.soldiers.at(i).vitals;
                // He may come back five seconds after his death.
                if !v.alive && v.respawn_at > 0.0 && self.time > v.respawn_at - RESPAWN + AGAIN {
                    self.take_place(i);
                }
            }
            return;
        }
        for team in [Team::Crusaders, Team::Saracens] {
            if self.alive_count(team) == 0 {
                self.winner = Some(team.enemy());
                self.events.push(Event::Victory { team: team.enemy() });
                return;
            }
        }
    }
}

#[test]
fn rounds_deploy_only_requested_sides_and_finish_without_reinforcing() {
    for (fighter, opponent) in [
        (Class::Knight, Class::Mamluk),
        (Class::Archer, Class::Sergeant),
    ] {
        let round = Round {
            ours: vec![fighter; 2],
            theirs: vec![opponent; 3],
            distance: 6.,
            passive: false,
            half: HALF,
            again: false,
        };
        let mut b = round.start(BattleConfig::default()).unwrap();
        let team = b.player().role.team;
        assert_eq!(b.alive_count(team), 2);
        assert_eq!(b.alive_count(team.enemy()), 3);
        b.autopilot = true;
        for _ in 0..60 * 90 {
            b.tick();
            if b.winner.is_some() {
                break;
            }
        }
        assert!(b.winner.is_some());
        assert!(b.time < 90.);
    }
}
