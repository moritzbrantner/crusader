//! One battle: two armies on a map, fighting over its banners until one side's reinforcements
//! run out or the battle clock expires.
//!
//! This file holds the battle's state and the order of a tick; each step of it has a file of its
//! own beside it.

mod blows;
mod command;
mod deploy;
mod grid;
mod hands;
mod harm;
mod missiles;
mod objectives;

pub use grid::{Grid, Neighbour};

use glam::{Vec2, Vec3};

use crate::Team;
use crate::ai::{self, Brain};
use crate::army::{Army, Persona, Recruit, Soldier};
use crate::layout::{self, Layout};
use crate::maps::{self, MapId, MapSpec};
use crate::march::Batch;
use crate::nav::Nav;
use crate::physics::Physics;
use crate::rng::Rng;
use crate::rules::Rules;
use crate::sandbox::Round;
use crate::soldier::*;
use crate::stride::Open;
use crate::terrain::Terrain;

pub const TICK: f32 = 1.0 / 60.0;
pub const MATCH_SECONDS: f32 = 30. * 60.;
pub const POINT_RADIUS: f32 = 11.0;
/// Seconds the dead stay away at least.
pub(crate) const RESPAWN: f32 = 5.0;
const MAX_CORPSES: usize = 220;

#[derive(Clone, Copy, Debug)]
pub struct BattleConfig {
    pub map: MapId,
    /// Soldiers per army fielded at once.
    pub army_size: usize,
    pub player_team: Team,
    /// 0 (green levies) .. 1 (veterans): how well the enemy fights.
    pub difficulty: f32,
    pub seed: u64,
}

impl Default for BattleConfig {
    fn default() -> Self {
        Self {
            map: MapId::Hattin,
            army_size: 48,
            player_team: Team::Crusaders,
            difficulty: 0.5,
            seed: 7,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CapturePoint {
    pub name: &'static str,
    pub pos: Vec3,
    pub owner: Option<Team>,
    /// -1 (Saracens) .. 1 (Crusaders).
    pub progress: f32,
    /// Living soldiers of each team inside.
    pub counts: [u32; 2],
    /// Its flow field in [`Nav`].
    pub field: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct Projectile {
    pub pos: Vec3,
    pub vel: Vec3,
    pub owner: usize,
    pub team: Team,
    pub damage: f32,
    pub launch_speed: f32,
    pub bolt: bool,
    pub age: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct StuckMissile {
    pub pos: Vec3,
    pub dir: Vec3,
    pub bolt: bool,
    /// Stuck in a living soldier: its index and the hit point and direction in its frame.
    pub on: Option<(usize, Vec3, Vec3)>,
    pub age: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Corpse {
    pub team: Team,
    pub class: Class,
    pub look: u32,
    pub pos: Vec3,
    pub yaw: f32,
    /// The direction the body is thrown.
    pub fall: Vec3,
    pub died_at: f32,
    /// A fallen horse (its heading in `yaw`) rather than a man.
    pub horse: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    StoneImpact {
        pos: Vec3,
    },
    Swing {
        soldier: usize,
        pos: Vec3,
        heavy: bool,
    },
    Hit {
        attacker: usize,
        victim: usize,
        pos: Vec3,
        damage: f32,
        part: BodyPart,
        kind: DamageType,
        ranged: bool,
    },
    Blocked {
        attacker: usize,
        defender: usize,
        pos: Vec3,
        shield: bool,
        parry: bool,
        /// The guard gave way: he had no breath left to hold it.
        broken: bool,
    },
    Clang {
        soldier: usize,
        pos: Vec3,
    },
    Kick {
        attacker: usize,
        victim: usize,
        pos: Vec3,
    },
    Shot {
        soldier: usize,
        pos: Vec3,
        bolt: bool,
    },
    MissileStuck {
        pos: Vec3,
        on_shield: bool,
        soldier: Option<usize>,
    },
    Death {
        victim: usize,
        killer: Option<usize>,
        pos: Vec3,
    },
    Spawn {
        soldier: usize,
    },
    Captured {
        point: usize,
        team: Option<Team>,
    },
    Wave {
        team: Team,
    },
    Victory {
        team: Team,
    },
    Jump {
        soldier: usize,
    },
    Dismounted {
        soldier: usize,
        pos: Vec3,
    },
    ShieldBroken {
        soldier: usize,
        pos: Vec3,
    },
}

#[derive(Clone, Debug)]
pub struct KillEntry {
    pub killer: Option<(String, Team)>,
    pub victim: (String, Team),
    pub weapon: &'static str,
    pub headshot: bool,
    pub time: f32,
    pub by_player: bool,
    pub of_player: bool,
}

pub struct Battle {
    pub config: BattleConfig,
    pub rules: Rules,
    pub spec: MapSpec,
    pub hour: maps::Hour,
    /// Fought in the lists rather than over banners.
    pub(crate) round: Option<Round>,
    pub terrain: Terrain,
    pub layout: Layout,
    pub physics: Physics,
    pub nav: Nav,
    /// Where a far soldier may stride.
    pub(crate) open: Open,
    pub soldiers: Army,
    /// Living attackers per target, valid during this tick’s decision pass.
    pub(crate) attackers: Vec<usize>,
    pub points: Vec<CapturePoint>,
    pub tickets: [i32; 2],
    /// The tickets each side began with.
    pub start_tickets: [i32; 2],
    /// Training has no deadline.
    pub(crate) deadline: Option<f32>,
    pub(crate) battery: Option<crate::siege::Battery>,
    pub stone: Option<crate::siege::Stone>,
    pub projectiles: Vec<Projectile>,
    pub stuck: Vec<StuckMissile>,
    pub corpses: Vec<Corpse>,
    pub events: Vec<Event>,
    pub kill_feed: Vec<KillEntry>,
    pub time: f32,
    /// Ticks fought.
    pub(crate) ticks: u64,
    pub rng: Rng,
    /// The player's soldier.
    pub player: usize,
    pub player_controls: Controls,
    /// The class the player respawns as.
    pub player_class: Class,
    /// The player's soldier fights by its own brain (demos, captures, tests).
    pub autopilot: bool,
    pub winner: Option<Team>,
    pub grid: Grid,
    /// Next reinforcement wave per team.
    pub next_wave: [f32; 2],
    objective_t: f32,
    pub(crate) batch: Batch,
    /// Nav field indices of each team's camp.
    pub base_fields: [usize; 2],
    pub stats: [TeamStats; 2],
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TeamStats {
    pub kills: u32,
    pub deaths: u32,
    pub captures: u32,
}

pub fn team_index(t: Team) -> usize {
    match t {
        Team::Crusaders => 0,
        Team::Saracens => 1,
    }
}

fn team_sign(t: Team) -> f32 {
    match t {
        Team::Crusaders => 1.0,
        Team::Saracens => -1.0,
    }
}

impl CapturePoint {
    pub fn contains(&self, pos: Vec3) -> bool {
        let d = pos - self.pos;
        d.y.abs() < 5.0 && d.x * d.x + d.z * d.z < POINT_RADIUS * POINT_RADIUS
    }

    pub fn secure_for(&self, team: Team) -> bool {
        self.owner == Some(team) && self.counts[1 - team_index(team)] == 0
    }
}

impl Battle {
    pub fn new(config: BattleConfig) -> Self {
        Self::build(config, None)
    }

    pub(crate) fn build(config: BattleConfig, round: Option<Round>) -> Self {
        let spec = maps::spec(config.map);
        let mut terrain = Terrain::generate(&spec);
        let mut layout = layout::build(&spec, &terrain);
        if let Some(round) = &round {
            crate::sandbox::prepare_ring(&mut terrain, &mut layout, round.half);
        }
        let physics = Physics::new(&terrain, &layout);
        let mut destinations: Vec<Vec2> = spec.points.iter().map(|p| p.at).collect();
        destinations.extend(spec.bases);
        let nav = Nav::new(&terrain, &layout, spec.play_half, &destinations);
        let points: Vec<_> = spec
            .points
            .iter()
            .enumerate()
            .map(|(k, p)| CapturePoint {
                name: p.name,
                pos: Vec3::new(p.at.x, terrain.height(p.at.x, p.at.y), p.at.y),
                owner: p.owner,
                progress: p.owner.map(team_sign).unwrap_or(0.0),
                counts: [0, 0],
                field: k,
            })
            .collect();
        let np = spec.points.len();
        let mut rng = Rng::new(config.seed ^ spec.seed);
        let mut recruits = Vec::new();
        for team in [Team::Crusaders, Team::Saracens] {
            for k in 0..config.army_size {
                let classes = classes(team);
                // Army make-up: mostly line infantry, a quarter missile troops.
                let class = match k % 8 {
                    0 | 4 => classes[0],
                    1 | 5 => classes[1],
                    2 | 6 => classes[2],
                    3 => classes[3],
                    _ if team == Team::Saracens && k % 16 == 15 => Class::CamelArcher,
                    _ => classes[4],
                };

                let persona = Persona {
                    name: soldier_name(&mut rng, team),
                    look: rng.next_u64() as u32,
                };
                let skill = match team == config.player_team {
                    true => 0.45 + rng.range(-0.1, 0.15),
                    false => 0.25 + config.difficulty * 0.55 + rng.range(-0.1, 0.1),
                };
                recruits.push(Recruit {
                    team,
                    class,
                    persona,
                    brain: Brain::new(&mut rng, skill.clamp(0.1, 0.95), np),
                });
            }
        }
        let n = recruits.len();
        let mut soldiers = Army::enlist(recruits);
        let player = match config.player_team {
            Team::Crusaders => 0,
            Team::Saracens => config.army_size,
        };
        let mut you = soldiers.at_mut(player);
        you.role.is_player = true;
        you.persona.name = "You".to_string();
        let player_class = you.role.class;
        let mut battle = Self {
            config,
            // Casualties scale with army size, banner pressure costs a fixed
            // ticket every four seconds. Keep each map's relative reserves.
            tickets: spec
                .tickets
                .map(|weight| ((20 * config.army_size + 260) * weight as usize / 220) as i32),
            deadline: Some(MATCH_SECONDS),
            hour: maps::Hour::Own,
            rules: Rules::default(),
            round,
            base_fields: [np, np + 1],
            battery: crate::siege::Battery::new(&layout, &points),
            stone: None,
            grid: Grid::new(spec.play_half + 10.0),
            spec,
            open: Open::new(&terrain, &layout, &nav),
            terrain,
            layout,
            physics,
            nav,
            soldiers,
            attackers: vec![0; n],
            points,
            projectiles: Vec::new(),
            stuck: Vec::new(),
            corpses: Vec::new(),
            events: Vec::new(),
            kill_feed: Vec::new(),
            time: 0.0,
            ticks: 0,
            rng,
            player,
            player_controls: Controls::default(),
            player_class,
            autopilot: false,
            winner: None,
            next_wave: [12.0, 12.0],
            objective_t: 0.0,
            batch: Batch::default(),
            stats: [TeamStats::default(); 2],
            start_tickets: [0, 0],
        };
        if battle.round.is_some() {
            battle.battery = None;
            battle.deadline = None;
            battle.start_tickets = battle.tickets;
            battle.draw_up();
            battle.events.clear();
            return battle;
        }
        // Deploy both armies (the player waits for the spawn screen).
        for i in 0..n {
            if i != battle.player {
                let role = *battle.soldiers.at(i).role;
                let camp = role.class.mounted().then_some(battle.points.len());
                let spot = battle.pick_spawn(role.team, camp, role.class.mounted());
                battle.spawn(i, spot);
            }
        }
        battle.start_tickets = battle.tickets;
        battle.events.clear();
        battle
    }

    pub fn player(&self) -> Soldier<'_> {
        self.soldiers.at(self.player)
    }

    /// Advances the battle by one tick.
    pub fn tick(&mut self) {
        if self.winner.is_some() {
            return;
        }
        let dt = TICK;
        self.time += dt;
        self.ticks += 1;
        self.grid.rebuild(&self.soldiers);

        // Preserve sequential targeting: later soldiers see earlier decisions this tick.
        self.attackers.fill(0);
        for j in self.soldiers.targets() {
            self.attackers[j] += 1;
        }
        // Brains and the player decide.
        for i in 0..self.soldiers.len() {
            let s = self.soldiers.at(i);
            if !s.vitals.alive {
                continue;
            }
            let mut thought = None;
            let controls = if s.role.dummy {
                let held = match s.hands.action {
                    Action::Block { dir, .. } => Some(dir),
                    _ => None,
                };
                Controls {
                    yaw: s.motion.yaw,
                    block: held.is_some(),
                    block_dir: held,
                    ..Controls::default()
                }
            } else if s.seat.human {
                s.seat.controls
            } else if i == self.player && !self.autopilot {
                self.player_controls
            } else {
                if let Some(j) = s.brain.target {
                    self.attackers[j] -= 1;
                }
                let mut rng = self.rng.clone();
                let (brain, controls) = ai::think(self, s, &mut rng);
                self.rng = rng;
                if let Some(j) = brain.target {
                    self.attackers[j] += 1;
                }
                thought = Some(brain);
                controls
            };
            let mut mind = self.soldiers.mind(i);
            *mind.controls = controls;
            if let Some(brain) = thought {
                *mind.brain = brain;
            }
        }

        // Hands: blows, blocks, missiles.
        for i in 0..self.soldiers.len() {
            self.act(i, dt);
        }

        self.march(dt);
        // Drowning in the sea.
        if self.terrain.has_sea {
            for i in 0..self.soldiers.len() {
                let s = self.soldiers.fighter(i);
                if s.vitals.alive && s.motion.pos.y < crate::terrain::WATER_LEVEL - 1.2 {
                    self.kill(i, None, Vec3::Y, BodyPart::Body, "the sea");
                }
            }
        }

        self.grid.rebuild(&self.soldiers);
        // Blows land after everyone moved.
        for i in 0..self.soldiers.len() {
            self.resolve_blow(i);
        }
        self.trample();
        self.fly_missiles(dt);
        if self.round.is_some() {
            self.finish_round();
        } else {
            self.capture(dt);
            self.bombard();
            self.reinforce();
        }
        self.age_debris(dt);
    }

    fn age_debris(&mut self, dt: f32) {
        for m in &mut self.stuck {
            m.age += dt;
        }
        self.stuck.retain(|m| m.age < 90.0);
        // The oldest go first; a rider leaves two, and a horse may die alone.
        let over = self.corpses.len().saturating_sub(MAX_CORPSES);
        self.corpses.drain(..over);
    }

    pub fn alive_count(&self, team: Team) -> usize {
        self.soldiers
            .iter()
            .filter(|s| s.vitals.alive && s.role.team == team)
            .count()
    }
}

fn soldier_name(rng: &mut Rng, team: Team) -> String {
    match team {
        Team::Crusaders => format!("{} {}", rng.pick(CRUSADER_NAMES), rng.pick(CRUSADER_PLACES)),
        Team::Saracens => format!("{} {}", rng.pick(SARACEN_NAMES), rng.pick(SARACEN_PLACES)),
    }
}
