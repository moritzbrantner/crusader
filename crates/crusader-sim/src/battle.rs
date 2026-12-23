//! One battle: two armies on a map, fighting over its banners until one side's reinforcements
//! run out or the battle clock expires.

use glam::{Vec2, Vec3};

use crate::Team;
use crate::ai::{self, Brain};
use crate::army::{
    Army, Hands, Motion, Persona, Quiver, Record, Recruit, Role, Seat, Soldier, Vitals,
};
use crate::layout::{self, Layout};
use crate::maps::{self, MapId, MapSpec};
use crate::march::Batch;
use crate::maths::Exact;
use crate::nav::Nav;
use crate::physics::{Physics, RIDER_RADIUS, SOLDIER_RADIUS};
use crate::rng::Rng;
use crate::soldier::*;
use crate::stride::Open;
use crate::terrain::Terrain;

pub const TICK: f32 = 1.0 / 60.0;
pub const MATCH_SECONDS: f32 = 30. * 60.;
const MISSILE_GRAVITY: f32 = 9.81;
pub const POINT_RADIUS: f32 = 11.0;
const MAX_CORPSES: usize = 220;
const MAX_STUCK: usize = 500;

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

/// A living soldier as the grid holds it. Nobody moves between two rebuilds, so `pos` is where
/// the soldier still stands; whether it still lives is the army's to say.
#[derive(Clone, Copy, Debug)]
pub struct Neighbour {
    pub role: Role,
    pub pos: Vec3,
}

impl Neighbour {
    pub fn id(&self) -> usize {
        self.role.id as usize
    }
}

/// Uniform grid of soldiers for neighbourhood queries. Each cell holds them by ascending id.
pub struct Grid {
    origin: Vec2,
    cell: f32,
    n: usize,
    cells: Vec<Vec<Neighbour>>,
    occupied: Vec<usize>,
}

impl Grid {
    fn new(half: f32) -> Self {
        let cell = 6.0;
        let n = (half * 2.0 / cell) as usize + 3;
        Self {
            origin: Vec2::splat(-half - cell),
            cell,
            n,
            cells: vec![Vec::new(); n * n],
            occupied: Vec::new(),
        }
    }

    fn key(&self, p: Vec3) -> (usize, usize) {
        let f = (Vec2::new(p.x, p.z) - self.origin) / self.cell;
        (
            (f.x.max(0.0) as usize).min(self.n - 1),
            (f.y.max(0.0) as usize).min(self.n - 1),
        )
    }

    fn rebuild(&mut self, soldiers: &Army) {
        for index in self.occupied.drain(..) {
            self.cells[index].clear();
        }
        for s in soldiers.stands() {
            if s.vitals.alive {
                let pos = s.motion.pos;
                let (x, z) = self.key(pos);
                let index = z * self.n + x;
                if self.cells[index].is_empty() {
                    self.occupied.push(index);
                }
                self.cells[index].push(Neighbour { role: *s.role, pos });
            }
        }
    }

    /// Calls `f` with every soldier in the cells overlapping the disc.
    pub fn near(&self, p: Vec3, r: f32, mut f: impl FnMut(&Neighbour)) {
        let (x0, z0) = self.key(p - Vec3::new(r, 0.0, r));
        let (x1, z1) = self.key(p + Vec3::new(r, 0.0, r));
        for z in z0..=z1 {
            for x in x0..=x1 {
                for neighbour in &self.cells[z * self.n + x] {
                    f(neighbour);
                }
            }
        }
    }
}

pub struct Battle {
    pub config: BattleConfig,
    pub spec: MapSpec,
    pub hour: maps::Hour,
    pub(crate) sandbox: bool,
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

    pub(crate) fn build(config: BattleConfig, round: Option<crate::sandbox::Round>) -> Self {
        let spec = maps::spec(config.map);
        let mut terrain = Terrain::generate(&spec);
        let mut layout = layout::build(&spec, &terrain);
        if round.is_some() {
            crate::sandbox::prepare_ring(&mut terrain, &mut layout, crate::sandbox::HALF);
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
            sandbox: round.is_some(),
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
        if let Some(round) = round {
            battle.battery = None;
            battle.deadline = None;
            battle.start_tickets = battle.tickets;
            round.deploy(&mut battle);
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

    /// Places where `team` may spawn: its camp (index `points.len()`) and every banner it
    /// holds that no enemy stands near.
    pub fn spawn_options(&self, team: Team) -> Vec<(usize, Vec3, &'static str)> {
        let ti = team_index(team);
        let base = self.spec.bases[ti];
        let mut out = vec![(
            self.points.len(),
            Vec3::new(base.x, self.terrain.height(base.x, base.y), base.y),
            "Camp",
        )];
        for (k, p) in self.points.iter().enumerate() {
            if p.secure_for(team) {
                out.push((k, p.pos, p.name));
            }
        }
        out
    }

    fn pick_spawn(&mut self, team: Team, choice: Option<usize>, mounted: bool) -> Vec3 {
        let options = self.spawn_options(team);
        let (_, at, _) = match choice.and_then(|c| options.iter().find(|o| o.0 == c)) {
            Some(o) => *o,
            None => {
                // The front: prefer held banners closest to the enemy, otherwise the camp.
                if options.len() > 1 && self.rng.chance(0.65) {
                    options[1 + self.rng.below(options.len() - 1)]
                } else {
                    options[0]
                }
            }
        };
        let jitter = Vec2::new(self.rng.range(-7.0, 7.0), self.rng.range(-7.0, 7.0));
        let p = self.nav.nearest_walkable(Vec2::new(at.x, at.z) + jitter);
        self.free_ground(
            p,
            if mounted {
                RIDER_RADIUS
            } else {
                SOLDIER_RADIUS
            },
        )
    }

    /// The nearest place to `p` where somebody of `radius` can stand and walk away from.
    fn free_ground(&self, p: Vec2, radius: f32) -> Vec3 {
        // On a slope the round foot of a capsule touches uphill of its middle.
        let feet = |p: Vec2| {
            let slope = self.terrain.normal(p.x, p.y).y.max(0.5);
            let clear = radius * (1.0 / slope - 1.0) + 0.03;
            Vec3::new(p.x, self.terrain.height(p.x, p.y) + clear, p.y)
        };
        let free = |p: Vec2| {
            // Every banner and camp can be reached from one another, a walled-in yard cannot.
            // The field's edge would put him back inside on his first step.
            p.abs().max_element() < self.spec.play_half
                && self.nav.is_walkable(p)
                && self.nav.distance(self.base_fields[0], p).is_some()
                && self.physics.is_free(feet(p), radius)
                // In mid-stride a soldier is still behind his capsule.
                && self.soldiers.stands().all(|s| {
                    let theirs = if s.role.class.mounted() { RIDER_RADIUS } else { SOLDIER_RADIUS };
                    let apart = s.motion.pos - feet(p);
                    !s.vitals.alive
                        || apart.y.abs() > crate::physics::SOLDIER_HEIGHT
                        || Vec2::new(apart.x, apart.z).length() > radius + theirs
                })
        };
        // Ring after ring outward, a man's width apart.
        const WIDTH: f32 = 0.7;
        let ring = |k: usize| {
            let around = (6 * k).max(1);
            (0..around).map(move |n| {
                let turn = n as f32 / around as f32 * std::f32::consts::TAU;
                p + Vec2::from_angle(turn) * (k as f32 * WIDTH)
            })
        };
        let spot = (0..60).flat_map(ring).find(|p| free(*p));
        feet(spot.unwrap_or(p))
    }

    pub(crate) fn spawn(&mut self, i: usize, at: Vec3) {
        let mut s = self.soldiers.at_mut(i);
        let id = s.role.id;
        let class = s.role.class;
        let info = class_info(class);
        // Face the enemy's camp.
        let enemy_base = self.spec.bases[1 - team_index(s.role.team)];
        let to = Vec2::new(enemy_base.x - at.x, enemy_base.y - at.z);
        let yaw = (-to.x).angle(-to.y);
        *s.motion = Motion {
            pos: at,
            prev_pos: at,
            vel: Vec3::ZERO,
            yaw,
            prev_yaw: yaw,
            pitch: 0.0,
            ..*s.motion
        };
        *s.vitals = Vitals {
            alive: true,
            health: info.health,
            shield_hp: match info.shield {
                Some(ShieldKind::Kite) => SHIELD_HP_KITE,
                Some(ShieldKind::Round) => SHIELD_HP_ROUND,
                None => 0.0,
            },
            hurt_t: 10.0,
            age: 0.0,
            ..*s.vitals
        };
        *s.hands = Hands {
            action: Action::Idle,
            wield: if info.ranged.is_some() {
                Wield::Ranged
            } else {
                Wield::Melee
            },
            prev_blade: None,
        };
        *s.quiver = Quiver {
            ammo: info.ranged.map(|r| ranged_stats(r).ammo).unwrap_or(0),
            loaded: info.ranged == Some(RangedWeapon::Crossbow),
        };
        s.saddle.mount = class.mounted().then_some(Mount {
            health: class.mount_health(),
            heading: yaw,
            speed: 0.0,
            trample_t: 1.0,
            gait: 0.0,
        });
        s.brain.reset();
        self.physics.set_soldier_radius(
            id,
            if class.mounted() {
                RIDER_RADIUS
            } else {
                SOLDIER_RADIUS
            },
        );
        self.physics.add_soldier(id, at);
        self.events.push(Event::Spawn { soldier: i });
    }

    /// Respawns the player as `class` at spawn option `choice` (see [`Self::spawn_options`]).
    pub fn spawn_player(&mut self, class: Class, choice: usize) -> bool {
        let p = self.player;
        if self.spawn_as(p, class, choice) {
            self.player_class = class;
            true
        } else {
            false
        }
    }

    /// Deploys soldier `p` (a player's, local or remote) as `class` at spawn option `choice`.
    pub fn spawn_as(&mut self, p: usize, class: Class, choice: usize) -> bool {
        let s = self.soldiers.at(p);
        let team = s.role.team;
        if s.vitals.alive || self.tickets[team_index(team)] <= 0 || self.winner.is_some() {
            return false;
        }
        self.soldiers.at_mut(p).role.class = class;
        // Horses are kept in the camp.
        let choice = if class.mounted() {
            self.points.len()
        } else {
            choice
        };
        let at = self.pick_spawn(team, Some(choice), class.mounted());
        self.spawn(p, at);
        true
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
        if self.sandbox {
            self.finish_round();
        } else {
            self.capture(dt);
            self.bombard();
            self.reinforce();
        }
        self.age_debris(dt);
    }

    pub fn has_battery(&self) -> bool {
        self.battery.is_some()
    }

    pub fn siege_aim(&self, soldier: usize, yaw: f32) -> Option<crate::siege::Aim> {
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

    fn bombard(&mut self) {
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

    /// The action state machine of soldier `i`.
    fn act(&mut self, i: usize, dt: f32) {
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
                        dir: c.block_dir.unwrap_or(AttackDir::Overhead),
                        t: 0.0,
                    };
                } else if c.attack {
                    let dir = valid_dir(stats, c.attack_dir.unwrap_or(AttackDir::Right));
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
                        dir: c.block_dir.unwrap_or(AttackDir::Overhead),
                        t: 0.0,
                    };
                } else if !c.attack && *t >= stats.windup {
                    start_swing = Some(*dir);
                }
            }
            Action::Swing { t, .. } => {
                *t += dt;
                if *t >= stats.swing {
                    action = Action::Recover {
                        t: 0.0,
                        dur: stats.recover,
                        dir: AttackDir::Right,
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
                    let d = valid_dir(stats, c.attack_dir.unwrap_or(AttackDir::Right));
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
                heavy: stats.two_handed || dir == AttackDir::Overhead,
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

    fn fire(&mut self, i: usize, r: RangedStats, draw: f32, held: f32) {
        let s = self.soldiers.at(i);
        if s.quiver.ammo == 0 {
            return;
        }
        let bolt = s.info().ranged == Some(RangedWeapon::Crossbow);
        let vel = s.motion.vel;
        let spread = r.aim_spread(held, vel);
        let dir = s.motion.look_dir();
        let right = s.motion.right();
        let up = right.cross(dir).normalize_or_zero();
        let dir = (dir + right * self.rng.normal() * spread + up * self.rng.normal() * spread)
            .normalize();
        let speed = r.speed * (0.45 + 0.55 * draw);
        let origin = s.fighter().eye() + right * 0.08 - Vec3::Y * 0.06 + dir * 0.4;
        self.projectiles.push(Projectile {
            pos: origin,
            vel: dir * speed + vel * 0.5,
            owner: i,
            team: s.role.team,
            damage: r.damage,
            launch_speed: speed,
            bolt,
            age: 0.0,
        });
        let mut s = self.soldiers.at_mut(i);
        s.quiver.ammo -= 1;
        s.quiver.loaded = false;
        self.events.push(Event::Shot {
            soldier: i,
            pos: origin,
            bolt,
        });
    }

    fn kick(&mut self, i: usize) {
        let a = self.soldiers.at(i);
        let (pos, fwd, team) = (a.motion.pos, a.motion.forward(), a.role.team);
        let mut best: Option<(usize, f32)> = None;
        self.grid.near(pos, 2.0, |o| {
            if o.role.team == team {
                return;
            }
            let d = o.pos - pos;
            let dist = Vec2::new(d.x, d.z).length();
            if dist < 1.45
                && d.y.abs() < 1.0
                && fwd.dot(d.normalize_or_zero()) > 0.6
                && best.is_none_or(|(_, bd)| dist < bd)
                && self.soldiers.fighter(o.id()).vitals.alive
            {
                best = Some((o.id(), dist));
            }
        });
        if let Some((j, _)) = best {
            let mut v = self.soldiers.at_mut(j);
            let blocking = matches!(v.hands.action, Action::Block { .. });
            v.hands.action = Action::Stagger {
                t: 0.0,
                dur: if blocking { 0.95 } else { 0.55 },
            };
            v.motion.vel += fwd * 3.0;
            v.vitals.health -= 4.0;
            v.vitals.hurt_t = 0.0;
            self.events.push(Event::Kick {
                attacker: i,
                victim: j,
                pos: v.motion.pos + Vec3::Y * 1.0,
            });
            if v.vitals.health <= 0.0 {
                self.kill(j, Some(i), fwd, BodyPart::Body, "a kick");
            }
        }
    }

    /// Sweeps soldier `i`'s blade from its last pose to its current one.
    fn resolve_blow(&mut self, i: usize) {
        let a = self.soldiers.fighter(i);
        let couched = a.couched();
        let now = if !a.vitals.alive {
            None
        } else if couched {
            a.lance_world()
        } else {
            a.blade_world()
        };
        let prev = a.hands.prev_blade;
        if now.is_some() || prev.is_some() {
            self.soldiers.arms(i).hands.prev_blade = now;
        }
        if couched {
            if let (Some(now), Some(prev)) = (now, prev) {
                self.resolve_lance(i, prev, now);
            }
            return;
        }

        let (Some((h1, p1)), Some((h0, p0))) = (now, prev) else {
            return;
        };
        let a = self.soldiers.fighter(i);
        let Action::Swing { dir, t, hit } = a.hands.action else {
            return;
        };
        let stats = a.role.melee();
        let u = t / stats.swing;
        if hit || !(0.18..=0.9).contains(&u) {
            return;
        }
        let attacker_pos = a.motion.pos;
        let team = a.role.team;
        // A blade striking a wall glances off.
        if u < 0.75
            && let Some(w) = self.physics.ray(p0, p1 - p0)
            && w.normal.y < 0.7
        {
            self.events.push(Event::Clang {
                soldier: i,
                pos: w.point,
            });
            self.soldiers.at_mut(i).hands.action = Action::Recover {
                t: 0.0,
                dur: 0.55,
                dir,
                bounced: true,
            };
            return;
        }
        let mut best: Option<(usize, BodyPart, Vec3, f32)> = None;
        let soldiers = &self.soldiers;
        self.grid.near(attacker_pos, stats.reach + 2.5, |o| {
            if o.role.team == team {
                return;
            }
            let j = o.id();
            let v = soldiers.fighter(j);
            if !v.vitals.alive {
                return;
            }
            let vols = all_volumes(v.motion, v.saddle);
            let dist = (v.motion.pos - attacker_pos).length();
            for k in 0..5 {
                let s = 0.35 + 0.65 * k as f32 / 4.0;
                let a = h0.lerp(p0, s);
                let b = h1.lerp(p1, s);
                for &(part, q0, q1, r) in &vols {
                    let (d, along) = segment_distance(a, b, q0, q1);
                    if d < r + 0.03 {
                        let point = a.lerp(b, along);
                        if best.is_none_or(|(_, _, _, bd)| dist < bd) {
                            best = Some((j, part, point, dist));
                        }
                    }
                }
            }
            // The blade's whole length now, for close blows.
            for &(part, q0, q1, r) in &vols {
                let (d, along) = segment_distance(h1, p1, q0, q1);
                if d < r && best.is_none_or(|(_, _, _, bd)| dist < bd) {
                    best = Some((j, part, h1.lerp(p1, along), dist));
                }
            }
        });
        let Some((j, part, point, _)) = best else {
            return;
        };
        // Blocked?
        if let Some(shield) = self.blocks(j, attacker_pos, Some(dir)) {
            let mut v = self.soldiers.at_mut(j);
            let parry = matches!(v.hands.action, Action::Block { dir: guard, t }
                if guard == dir.mirrored() && t <= PARRY_WINDOW);
            if !shield && !parry {
                v.hands.action = Action::Stagger { t: 0.0, dur: 0.12 };
            }
            let push = (v.motion.pos - attacker_pos).normalize_or_zero();
            v.motion.vel += push * if stats.two_handed { 2.5 } else { 1.0 };
            self.soldiers.at_mut(i).hands.action = Action::Recover {
                t: 0.0,
                dur: if parry { 0.95 } else { 0.6 },
                dir,
                bounced: true,
            };
            self.events.push(Event::Blocked {
                attacker: i,
                defender: j,
                pos: point,
                shield,
                parry,
            });
            if shield && !parry {
                // Axes, maces and great swords hew shields apart.
                let heavy = matches!(
                    self.soldiers.at(i).info().melee,
                    MeleeWeapon::BeardedAxe | MeleeWeapon::Mace | MeleeWeapon::GreatSword
                );
                let wear = stats.damage[dir.index()] * if heavy { 2.2 } else { 0.9 };
                self.wear_shield(j, wear, point);
            }
            return;
        }
        let a = self.soldiers.at(i);
        let v = self.soldiers.at(j);
        let to_v = (v.motion.pos - a.motion.pos).normalize_or_zero();
        let rel = (a.motion.vel - v.motion.vel).dot(to_v);
        let speed_bonus = 1.0 + (rel * 0.09).clamp(-0.2, 0.5);
        let timing = if u < 0.3 { 0.7 } else { 1.0 };
        let armour = v.info().armour;
        let (mult, arm) = match part {
            BodyPart::Head => (1.5, armour.head),
            BodyPart::Body => (1.0, armour.body),
            BodyPart::Legs => (0.8, armour.legs),
            BodyPart::Horse => (1.0, 0.2),
        };
        let kind = stats.kind[dir.index()];
        let base = stats.damage[dir.index()];
        let damage = base
            * speed_bonus
            * timing
            * mult
            * armour_factor(arm, kind)
            * self.rng.range(0.9, 1.1);
        self.soldiers.at_mut(i).hands.action = Action::Recover {
            t: 0.0,
            dur: stats.recover,
            dir,
            bounced: false,
        };
        self.damage(
            j,
            Some(i),
            damage,
            part,
            kind,
            point,
            to_v,
            false,
            stats.name,
        );
    }

    /// Whether `j` stops a blow from `from` (shield or matching parry); `Some(true)` with the
    /// shield.
    fn blocks(&self, j: usize, from: Vec3, dir: Option<AttackDir>) -> Option<bool> {
        let v = self.soldiers.fighter(j);
        let Action::Block { dir: bdir, t } = v.hands.action else {
            return None;
        };
        if t < GUARD_START {
            return None;
        }
        let to = (from - v.motion.pos).normalize_or_zero();
        let facing = v
            .motion
            .forward()
            .dot(Vec3::new(to.x, 0.0, to.z).normalize_or_zero());
        if v.has_shield() {
            (facing > 0.2).then_some(true)
        } else if facing > 0.45 && dir.is_none_or(|d| d.mirrored() == bdir) {
            Some(false)
        } else {
            None
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn damage(
        &mut self,
        j: usize,
        by: Option<usize>,
        damage: f32,
        part: BodyPart,
        kind: DamageType,
        at: Vec3,
        dir: Vec3,
        ranged: bool,
        weapon: &'static str,
    ) {
        if part == BodyPart::Horse {
            let mut fell = false;
            if let Some(m) = &mut self.soldiers.at_mut(j).saddle.mount {
                m.health -= damage;
                fell = m.health <= 0.0;
            }
            if let Some(a) = by {
                self.events.push(Event::Hit {
                    attacker: a,
                    victim: j,
                    pos: at,
                    damage,
                    part,
                    kind,
                    ranged,
                });
            }
            if fell {
                self.dismount(j, dir);
            }
            return;
        }
        let mut v = self.soldiers.at_mut(j);
        v.vitals.health -= damage;
        v.vitals.hurt_t = 0.0;
        v.motion.vel += Vec3::new(dir.x, 0.0, dir.z) * (damage * 0.03).min(2.0);
        let interrupt =
            damage > 14.0 && !matches!(v.hands.action, Action::Swing { t, .. } if t > 0.15);
        if interrupt {
            v.hands.action = Action::Stagger {
                t: 0.0,
                dur: 0.22 + (damage / 160.0).min(0.35),
            };
        }
        let dead = v.vitals.health <= 0.0;
        if let Some(a) = by {
            self.events.push(Event::Hit {
                attacker: a,
                victim: j,
                pos: at,
                damage,
                part,
                kind,
                ranged,
            });
        }
        if dead {
            self.kill(j, by, dir, part, weapon);
        }
    }

    fn kill(
        &mut self,
        j: usize,
        by: Option<usize>,
        dir: Vec3,
        part: BodyPart,
        weapon: &'static str,
    ) {
        let mut v = self.soldiers.at_mut(j);
        if !v.vitals.alive {
            return;
        }
        v.vitals.alive = false;
        v.vitals.health = 0.0;
        v.vitals.respawn_at = self.time + 5.0;
        v.record.deaths += 1;
        v.hands.action = Action::Idle;
        v.brain.order = None;
        let role = *v.role;
        let team = role.team;
        let ti = team_index(team);
        let pos = v.motion.pos;
        self.physics.remove_soldier(role.id);
        let corpse = Corpse {
            team,
            class: role.class,
            look: v.persona.look,
            pos,
            yaw: v.motion.yaw,
            fall: Vec3::new(dir.x, 0.0, dir.z).normalize_or(Vec3::X),
            died_at: self.time,
            horse: false,
        };
        if let Some(m) = v.saddle.mount.take() {
            self.corpses.push(Corpse {
                yaw: m.heading,
                fall: Vec3::X,
                horse: true,
                ..corpse
            });
        }
        self.corpses.push(corpse);
        let victim = (v.persona.name.clone(), team);
        // Missiles in the body fall with it.
        self.stuck.retain(|m| m.on.is_none_or(|(s, _, _)| s != j));
        if role.is_player {
            self.dismiss(j);
        }
        self.tickets[ti] -= 1;
        self.stats[ti].deaths += 1;
        let killer = by.map(|k| {
            let mut k = self.soldiers.at_mut(k);
            k.record.kills += 1;
            self.stats[team_index(k.role.team)].kills += 1;
            (k.persona.name.clone(), k.role.team)
        });
        self.events.push(Event::Death {
            victim: j,
            killer: by,
            pos,
        });
        self.kill_feed.push(KillEntry {
            killer,
            victim,
            weapon,
            headshot: part == BodyPart::Head,
            time: self.time,
            by_player: by == Some(self.player),
            of_player: j == self.player,
        });
        if self.kill_feed.len() > 30 {
            self.kill_feed.remove(0);
        }
    }

    /// A rider whose horse falls: thrown down, afoot from now on.
    fn dismount(&mut self, j: usize, dir: Vec3) {
        let mut s = self.soldiers.at_mut(j);
        let Some(m) = s.saddle.mount.take() else {
            return;
        };
        let pos = s.motion.pos;
        self.corpses.push(Corpse {
            team: s.role.team,
            class: s.role.class,
            look: s.persona.look,
            pos,
            yaw: m.heading,
            fall: Vec3::X,
            died_at: self.time,
            horse: true,
        });
        s.hands.action = Action::Stagger { t: 0.0, dur: 1.3 };
        s.motion.vel = Vec3::new(dir.x, 0.0, dir.z) * 2.0;
        s.vitals.health -= 12.0;
        s.vitals.hurt_t = 0.0;
        let dead = s.vitals.health <= 0.0;
        // A lance is no weapon afoot: the rider draws a sword.
        let id = s.role.id;
        self.physics
            .set_soldier_radius(id, crate::physics::SOLDIER_RADIUS);
        self.physics.place_soldier(id, pos);
        self.events.push(Event::Dismounted { soldier: j, pos });
        if dead {
            self.kill(j, None, dir, BodyPart::Body, "a fall");
        }
    }

    /// A couched lance: its point swept from its last place, striking with the horse's speed.
    fn resolve_lance(&mut self, i: usize, prev: (Vec3, Vec3), now: (Vec3, Vec3)) {
        let a = self.soldiers.at(i);
        let team = a.role.team;
        let from = a.motion.pos;
        let (_, p0) = prev;
        let (h1, p1) = now;
        let mut best: Option<(usize, BodyPart, Vec3, f32)> = None;
        let soldiers = &self.soldiers;
        self.grid.near(from, 5.0, |o| {
            if o.role.team == team {
                return;
            }
            let j = o.id();
            let v = soldiers.fighter(j);
            if !v.vitals.alive {
                return;
            }
            for (part, q0, q1, r) in all_volumes(v.motion, v.saddle) {
                // The point's path this tick, and the last metre of the shaft.
                for (s0, s1) in [(p0, p1), (h1.lerp(p1, 0.7), p1)] {
                    let (d, along) = segment_distance(s0, s1, q0, q1);
                    if d < r {
                        let dist = (v.motion.pos - from).length();
                        if best.is_none_or(|(_, _, _, bd)| dist < bd) {
                            best = Some((j, part, s0.lerp(s1, along), dist));
                        }
                    }
                }
            }
        });
        let Some((j, part, point, _)) = best else {
            return;
        };
        let a = self.soldiers.at(i);
        let v = self.soldiers.at(j);
        let to = (v.motion.pos - a.motion.pos).normalize_or_zero();
        let closing = (a.motion.vel - v.motion.vel).dot(to).max(0.0);
        let damage_base = 16.0 + closing * 8.5;
        let armour = v.info().armour;
        self.soldiers.at_mut(i).hands.action = Action::Recover {
            t: 0.0,
            dur: 0.9,
            dir: AttackDir::Thrust,
            bounced: false,
        };
        if part != BodyPart::Horse && self.blocks(j, from, None).is_some() {
            // A shield takes the lance, and its bearer is thrown back.
            let mut v = self.soldiers.at_mut(j);
            v.hands.action = Action::Stagger { t: 0.0, dur: 0.8 };
            v.motion.vel += to * 3.0;
            v.vitals.health -= damage_base * 0.15;
            self.wear_shield(j, damage_base * 0.8, point);
            self.events.push(Event::Blocked {
                attacker: i,
                defender: j,
                pos: point,
                shield: true,
                parry: false,
            });
            return;
        }
        let (mult, arm) = match part {
            BodyPart::Head => (1.4, armour.head),
            BodyPart::Body => (1.0, armour.body),
            BodyPart::Legs => (0.7, armour.legs),
            BodyPart::Horse => (1.0, 0.2),
        };
        let damage =
            damage_base * mult * armour_factor(arm, DamageType::Pierce) * self.rng.range(0.9, 1.1);
        self.damage(
            j,
            Some(i),
            damage,
            part,
            DamageType::Pierce,
            point,
            to,
            false,
            "a couched lance",
        );
    }

    /// Riders at speed run down the enemy's men afoot.
    fn trample(&mut self) {
        for i in 0..self.soldiers.len() {
            let a = self.soldiers.fighter(i);
            let Some(m) = a.saddle.mount else { continue };
            if !a.vitals.alive || m.speed < 3.0 || m.trample_t < 0.5 {
                continue;
            }
            let fwd = Vec3::new(-m.heading.sine(), 0.0, -m.heading.cosine());
            let (pos, team, speed) = (a.motion.pos, a.role.team, m.speed);
            let mut victim = None;
            self.grid.near(pos, 2.0, |o| {
                let d = o.pos - pos;
                if o.role.team == team
                    || Vec2::new(d.x, d.z).length() >= 1.5
                    || d.y.abs() >= 1.5
                    || fwd.dot(d.normalize_or_zero()) <= 0.4
                {
                    return;
                }
                let v = self.soldiers.fighter(o.id());
                if v.vitals.alive && v.saddle.mount.is_none() {
                    victim = Some(o.id());
                }
            });
            if let Some(j) = victim {
                let defender = self.soldiers.fighter(j);
                if defender.braced() && defender.motion.forward().dot(-fwd) > 0.7 {
                    if let Some(m) = &mut self.soldiers.at_mut(i).saddle.mount {
                        m.speed = 0.;
                        m.trample_t = 0.;
                    }
                    self.damage(
                        i,
                        Some(j),
                        speed * 12.,
                        BodyPart::Horse,
                        DamageType::Pierce,
                        pos + Vec3::Y,
                        -fwd,
                        false,
                        "braced spear",
                    );
                    continue;
                }
                if let Some(m) = &mut self.soldiers.at_mut(i).saddle.mount {
                    m.trample_t = 0.0;
                    m.speed *= 0.7;
                }
                let mut v = self.soldiers.at_mut(j);
                v.hands.action = Action::Stagger { t: 0.0, dur: 1.0 };
                v.motion.vel += fwd * (speed * 0.6) + Vec3::Y * 1.5;
                let damage = 6.0 + speed * 4.0;
                let at = v.motion.pos + Vec3::Y * 1.0;
                self.damage(
                    j,
                    Some(i),
                    damage,
                    BodyPart::Body,
                    DamageType::Blunt,
                    at,
                    fwd,
                    false,
                    "the hooves",
                );
            }
        }
    }

    fn fly_missiles(&mut self, dt: f32) {
        let mut k = 0;
        while k < self.projectiles.len() {
            let mut m = self.projectiles[k];
            m.age += dt;
            let from = m.pos;
            m.vel.y -= MISSILE_GRAVITY * dt;
            m.vel *= 1.0 - 0.012 * dt;
            let along = m.vel * dt;
            let to = from + along;
            let world = self.physics.ray(from, along);
            let world_t = world.map(|w| w.fraction).unwrap_or(2.0);
            // Soldiers along the path.
            let mut best: Option<(usize, BodyPart, f32, Vec3)> = None;
            let soldiers = &self.soldiers;
            let mid = from.lerp(to, 0.5);
            self.grid.near(mid, along.length() * 0.5 + 2.0, |o| {
                if o.role.team == m.team {
                    return;
                }
                let j = o.id();
                let v = soldiers.fighter(j);
                if !v.vitals.alive {
                    return;
                }
                for (part, q0, q1, r) in all_volumes(v.motion, v.saddle) {
                    let (d, s) = segment_distance(from, to, q0, q1);
                    if d < r && s < world_t && best.is_none_or(|(_, _, bs, _)| s < bs) {
                        best = Some((j, part, s, from.lerp(to, s)));
                    }
                }
            });
            if let Some((j, part, _, at)) = best {
                let dir = m.vel.normalize_or_zero();
                let v = self.soldiers.at(j);
                let from_front = v
                    .motion
                    .forward()
                    .dot(-Vec3::new(dir.x, 0.0, dir.z).normalize_or_zero())
                    > 0.35;
                let raise = v.info().shield.is_some()
                    && v.vitals.shield_hp > 0.0
                    && v.hands.wield == Wield::Melee
                    && from_front
                    && (matches!(v.hands.action, Action::Block { .. })
                        || (!v.role.is_player
                            && matches!(v.hands.action, Action::Idle)
                            && self.rng.chance(0.3 + 0.3 * v.brain.skill)));
                let armour = v.info().armour;
                // It sticks where it struck, in the soldier's own frame.
                let inv = v.motion.rotation().inverse();
                let on = Some((j, inv * (at - v.motion.pos), inv * dir));
                self.push_stuck(StuckMissile {
                    pos: at,
                    dir,
                    bolt: m.bolt,
                    on,
                    age: 0.0,
                });
                if raise {
                    self.events.push(Event::MissileStuck {
                        pos: at,
                        on_shield: true,
                        soldier: Some(j),
                    });
                    self.events.push(Event::Blocked {
                        attacker: m.owner,
                        defender: j,
                        pos: at,
                        shield: true,
                        parry: false,
                    });
                    self.wear_shield(j, if m.bolt { 28.0 } else { 14.0 }, at);
                } else {
                    let speed = m.vel.length() / m.launch_speed.max(1.0);
                    let (mult, arm) = match part {
                        BodyPart::Head => (1.6, armour.head),
                        BodyPart::Body => (1.0, armour.body),
                        BodyPart::Legs => (0.75, armour.legs),
                        BodyPart::Horse => (1.0, 0.2),
                    };
                    let dmg = m.damage
                        * (0.5 + 0.5 * speed.min(1.0))
                        * mult
                        * armour_factor(arm, DamageType::Pierce)
                        * self.rng.range(0.9, 1.1);
                    let weapon = if m.bolt {
                        "a crossbow bolt"
                    } else {
                        "an arrow"
                    };
                    self.damage(
                        j,
                        Some(m.owner),
                        dmg,
                        part,
                        DamageType::Pierce,
                        at,
                        dir,
                        true,
                        weapon,
                    );
                }
                self.projectiles.swap_remove(k);
                continue;
            }
            if let Some(w) = world {
                self.push_stuck(StuckMissile {
                    pos: w.point,
                    dir: m.vel.normalize_or_zero(),
                    bolt: m.bolt,
                    on: None,
                    age: 0.0,
                });
                self.events.push(Event::MissileStuck {
                    pos: w.point,
                    on_shield: false,
                    soldier: None,
                });
                self.projectiles.swap_remove(k);
                continue;
            }
            m.pos = to;
            if m.age > 8.0 || to.y < -20.0 {
                self.projectiles.swap_remove(k);
                continue;
            }
            self.projectiles[k] = m;
            k += 1;
        }
        // Missiles in living soldiers follow them.
        for m in &mut self.stuck {
            if let Some((j, lp, ld)) = m.on {
                let s = self.soldiers.fighter(j).motion;
                let r = s.rotation();
                m.pos = s.pos + r * lp;
                m.dir = r * ld;
            }
        }
    }

    fn push_stuck(&mut self, m: StuckMissile) {
        self.stuck.push(m);
        if self.stuck.len() > MAX_STUCK {
            self.stuck.remove(0);
        }
    }

    fn capture(&mut self, dt: f32) {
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

    fn reinforce(&mut self) {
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

    fn age_debris(&mut self, dt: f32) {
        for m in &mut self.stuck {
            m.age += dt;
        }
        self.stuck.retain(|m| m.age < 90.0);
        // The oldest go first; a rider leaves two, and a horse may die alone.
        let over = self.corpses.len().saturating_sub(MAX_CORPSES);
        self.corpses.drain(..over);
    }

    /// The seconds until the next reinforcement wave of `team`.
    pub fn wave_in(&self, team: Team) -> f32 {
        (self.next_wave[team_index(team)] - self.time).max(0.0)
    }

    pub fn alive_count(&self, team: Team) -> usize {
        self.soldiers
            .iter()
            .filter(|s| s.vitals.alive && s.role.team == team)
            .count()
    }
}

fn valid_dir(stats: MeleeStats, want: AttackDir) -> AttackDir {
    if stats.damage[want.index()] > 0.0 {
        return want;
    }
    // Weapons that cannot strike so fall back to their best blow.
    if stats.damage[AttackDir::Thrust.index()] > 0.0
        && matches!(want, AttackDir::Left | AttackDir::Right)
    {
        AttackDir::Thrust
    } else {
        AttackDir::Overhead
    }
}

fn soldier_name(rng: &mut Rng, team: Team) -> String {
    match team {
        Team::Crusaders => format!("{} {}", rng.pick(CRUSADER_NAMES), rng.pick(CRUSADER_PLACES)),
        Team::Saracens => format!("{} {}", rng.pick(SARACEN_NAMES), rng.pick(SARACEN_PLACES)),
    }
}

impl Battle {
    fn dismiss(&mut self, leader: usize) {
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

impl Battle {
    /// A shield takes a blow's wear; at nothing left it splinters and its bearer fights without.
    fn wear_shield(&mut self, j: usize, wear: f32, at: Vec3) {
        let mut s = self.soldiers.at_mut(j);
        if s.vitals.shield_hp <= 0.0 {
            return;
        }
        s.vitals.shield_hp -= wear;
        if s.vitals.shield_hp <= 0.0 {
            s.vitals.shield_hp = 0.0;
            if matches!(s.hands.action, Action::Block { .. }) {
                s.hands.action = Action::Stagger { t: 0.0, dur: 0.5 };
            }
            // Missiles stuck in it fall with it.
            self.stuck.retain(|m| m.on.is_none_or(|(o, _, _)| o != j));
            self.events.push(Event::ShieldBroken {
                soldier: j,
                pos: at,
            });
        }
    }
}

impl Battle {
    /// Gives a person soldier `i` of `team`: the bot who held it leaves the field (no ticket is
    /// spent, nobody is credited) and the person deploys when they choose. Returns the soldier,
    /// or `None` when every soldier of `team` is already someone's.
    pub fn claim_human(&mut self, team: Team) -> Option<usize> {
        // Prefer a bot waiting to deploy, then one on the field farthest from any fight.
        let (i, _) = self
            .soldiers
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                s.role.team == team
                    && !s.seat.human
                    && !s.role.dummy
                    && !(*i == self.player && !self.autopilot)
            })
            .min_by_key(|(_, s)| (s.vitals.alive, s.record.kills))?;
        let mut s = self.soldiers.at_mut(i);
        if s.vitals.alive {
            self.physics.remove_soldier(s.role.id);
            s.vitals.alive = false;
            s.saddle.mount = None;
            s.hands.action = Action::Idle;
            // What stuck in the bot leaves with him.
            self.stuck.retain(|m| m.on.is_none_or(|(o, _, _)| o != i));
        }
        s.brain.reset();
        *s.seat = Seat {
            human: true,
            controls: Controls::default(),
        };
        s.role.is_player = true;
        *s.record = Record::default();
        s.vitals.respawn_at = self.time;
        Some(i)
    }

    /// Hands soldier `i` back to its brain, under a name of its own: it deploys with the next
    /// wave.
    pub fn release_human(&mut self, i: usize) {
        if !self.soldiers.get(i).is_some_and(|s| s.seat.human) {
            return;
        }
        self.dismiss(i);
        let mut s = self.soldiers.at_mut(i);
        *s.seat = Seat::default();
        s.role.is_player = false;
        s.persona.name = soldier_name(&mut self.rng, s.role.team);
        // A bot needs a death to be sent in with a wave.
        s.record.deaths = s.record.deaths.max(1);
        s.vitals.respawn_at = s.vitals.respawn_at.min(self.time);
        s.brain.reset();
    }
}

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
fn planted_spears_stop_a_frontal_charge_but_leave_the_flank_open() {
    let mut b = Battle::new(BattleConfig::default());
    let rider = 7;
    let foot = b.config.army_size + 1;
    for mut s in &mut b.soldiers {
        s.vitals.alive = false;
    }
    let mut lancer = b.soldiers.at_mut(rider);
    lancer.vitals.alive = true;
    lancer.motion.pos = Vec3::ZERO;
    let mut defender = b.soldiers.at_mut(foot);
    defender.vitals.alive = true;
    defender.motion.grounded = true;
    defender.motion.pos = Vec3::NEG_Z;
    defender.motion.vel = Vec3::ZERO;
    defender.motion.yaw = std::f32::consts::PI;
    defender.hands.action = Action::Block {
        t: 0.6,
        dir: AttackDir::Thrust,
    };
    let health = defender.vitals.health;
    b.grid.rebuild(&b.soldiers);
    for front in [true, false] {
        let mut lancer = b.soldiers.at_mut(rider);
        let mount = lancer.saddle.mount.as_mut().unwrap();
        mount.heading = 0.;
        mount.speed = 8.;
        mount.trample_t = 1.;
        b.trample();
        let left = b.soldiers.at(foot).vitals.health;
        if front {
            assert_eq!(left, health);
            let mount = b.soldiers.at(rider).saddle.mount.unwrap();
            assert_eq!(mount.speed, 0.);
            assert!(mount.health < HORSE_HEALTH);
            b.soldiers.at_mut(foot).motion.yaw = 0.;
        } else {
            assert!(left < health);
        }
    }
}

#[test]
fn operating_an_engine_requires_a_nearby_crew_and_respects_the_reload() {
    let mut b = Battle::new(BattleConfig {
        map: MapId::Acre,
        ..Default::default()
    });
    let operator = 1;
    for kind in [layout::PropKind::Trebuchet, layout::PropKind::Mangonel] {
        let engine = b.layout.props.iter().find(|p| p.kind == kind).unwrap().pos;
        let target = b.points[1].pos;
        let offset = engine - target;
        let yaw = offset.x.angle(offset.z);
        b.soldiers.at_mut(operator).motion.pos = engine + Vec3::X * 12.;
        assert!(b.siege_aim(operator, yaw).is_none());
        b.soldiers.at_mut(operator).motion.pos = engine + Vec3::X * 2.;
        b.fire_engine(operator, yaw);
        let stone = b.stone.take().expect("within reach and aimed at breach");
        assert_eq!(stone.heavy, kind == layout::PropKind::Trebuchet);
        assert_eq!(stone.target, target);
        b.fire_engine(operator, yaw);
        assert!(b.stone.is_none());
        b.time += 20.;
    }
}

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

#[test]
fn the_fallen_stay_within_their_number_however_many_ride() {
    let mut b = Battle::new(BattleConfig::default());
    let riders: Vec<usize> = (0..b.soldiers.len())
        .filter(|&i| b.soldiers.at(i).role.class.mounted())
        .collect();
    for _ in 0..40 {
        for &i in &riders {
            let at = b.points[0].pos;
            b.spawn(i, at);
            b.dismount(i, Vec3::X);
            b.kill(i, None, Vec3::X, BodyPart::Body, "test");
        }
        b.tick();
    }
    assert_eq!(b.corpses.len(), MAX_CORPSES);
    assert!(b.corpses.is_sorted_by_key(|c| c.died_at));
}

#[test]
fn a_person_taking_over_a_bot_is_not_stuck_with_its_arrows() {
    let mut b = Battle::new(BattleConfig::default());
    b.autopilot = true;
    for i in 0..b.soldiers.len() {
        b.push_stuck(StuckMissile {
            pos: Vec3::ZERO,
            dir: Vec3::X,
            bolt: false,
            on: Some((i, Vec3::ZERO, Vec3::X)),
            age: 0.0,
        });
    }
    b.soldiers.at_mut(b.player).vitals.alive = true;
    let i = b.claim_human(Team::Crusaders).unwrap();
    assert!(b.stuck.iter().all(|m| m.on.is_none_or(|(o, _, _)| o != i)));
}
