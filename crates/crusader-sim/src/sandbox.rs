//! Single-life combat rounds on a level patch of the chosen battlefield.
//! Prepare the ring before constructing physics and navigation so the rails
//! and cleared ground agree in every client.
use crate::battle::Event;
use crate::layout::{Block, BlockKind, Layout, Stone};
use crate::maths::Exact;
use crate::soldier::{Class, class_info};
use crate::terrain::{Ground, Terrain};
use crate::{Battle, BattleConfig, Team};
use glam::{Vec2, Vec3};

/// Half the width of the lists a round is fought in.
pub const HALF: f32 = 19.;
#[derive(Clone, Copy)]
pub struct Round {
    pub fighter: Class,
    pub opponent: Class,
    pub allies: usize,
    pub enemies: usize,
    pub distance: f32,
    pub passive: bool,
}

impl Round {
    pub fn start(self, mut config: BattleConfig) -> Result<Battle, &'static str> {
        config.player_team = class_info(self.fighter).team;
        if class_info(self.opponent).team == config.player_team
            || self.allies > 7
            || !(1..=8).contains(&self.enemies)
            || !(2.0..=28.).contains(&self.distance)
        {
            return Err("Invalid combatants or starting distance");
        }
        config.army_size = (self.allies + 1).max(self.enemies);
        Ok(Battle::build(config, Some(self)))
    }

    pub(crate) fn deploy(self, b: &mut Battle) {
        b.player_class = self.fighter;
        for i in 0..b.soldiers.len() {
            let friendly = b.soldiers.at(i).role.team == b.config.player_team;
            let count = if friendly {
                self.allies + 1
            } else {
                self.enemies
            };
            let slot = i % b.config.army_size;
            if slot >= count {
                continue;
            }
            let side = if friendly { 1. } else { -1. };
            let x = (slot as f32 - (count - 1) as f32 * 0.5) * 2.2;
            let z = side * self.distance * 0.5;
            let at = Vec3::new(x, b.terrain.height(x, z) + 0.04, z);
            b.soldiers.at_mut(i).role.class = if friendly {
                self.fighter
            } else {
                self.opponent
            };
            b.spawn(i, at);
            let yaw = if friendly { 0. } else { std::f32::consts::PI };
            let mut s = b.soldiers.at_mut(i);
            s.role.dummy = !friendly && self.passive;
            s.motion.yaw = yaw;
            s.motion.prev_yaw = yaw;
            if let Some(m) = &mut s.saddle.mount {
                m.heading = yaw;
            }
        }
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
    pub(crate) fn finish_round(&mut self) {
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
            fighter,
            opponent,
            allies: 1,
            enemies: 3,
            distance: 6.,
            passive: false,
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
