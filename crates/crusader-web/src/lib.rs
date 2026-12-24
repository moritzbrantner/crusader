//! Browser boundary. The native simulation owns combat, orders, collisions and scoring.
use crusader_sim::{
    Battle, BattleConfig, Team,
    ai::Order,
    battle::{Event, MATCH_SECONDS, TICK, team_index},
    layout::{self, Layout},
    maps::{self, MapId, MapSpec},
    sandbox::Round,
    soldier::*,
    terrain::Terrain,
};
use glam::{Vec2, Vec3};
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

mod figures;

#[wasm_bindgen]
pub struct Game {
    battle: Battle,
    arena: bool,
    events: Vec<Value>,
    figures: figures::Figures,
    dial: Dial,
}

/// Whether the mouse leads a weapon: striking or guarding with one in hand.
fn steers(b: &Battle, flags: u32) -> bool {
    flags & 3 != 0 && b.player().hands.wield == Wield::Melee
}

fn roster() -> impl Iterator<Item = Class> {
    [Team::Crusaders, Team::Saracens]
        .into_iter()
        .flat_map(classes)
        .copied()
        .filter(|c| *c != Class::CamelArcher)
}

#[wasm_bindgen]
pub fn options() -> String {
    let fighters = roster()
        .map(|c| {
            let i = class_info(c);
            json!({"name":i.name,"team":team_index(i.team),"role":i.role})
        })
        .collect::<Vec<_>>();
    json!({"fighters":fighters,"maps":MapId::ALL.map(|id|crusader_sim::maps::spec(id).name)})
        .to_string()
}

fn kinds(t: &Terrain) -> Vec<u8> {
    t.ground.iter().map(|g| *g as u8).collect()
}
/// What stands where, for the page to build a scene from.
fn place(spec: &MapSpec, t: &Terrain, layout: &Layout) -> Value {
    let blocks = layout
        .blocks
        .iter()
        .map(|v| {
            json!([
                v.center.to_array(),
                v.half.to_array(),
                v.yaw,
                format!("{:?}", v.kind),
                format!("{:?}", v.stone)
            ])
        })
        .collect::<Vec<_>>();
    let props = layout
        .props
        .iter()
        .map(|p| json!([p.pos.to_array(), p.scale, format!("{:?}", p.kind), p.yaw]))
        .collect::<Vec<_>>();
    let roads = spec
        .roads
        .iter()
        .map(|r| r.iter().map(|p| p.to_array()).collect::<Vec<_>>())
        .collect::<Vec<_>>();
    let light = &spec.lighting;
    json!({"biome":format!("{:?}", t.biome),"azimuth":light.sun_azimuth,"roads":roads,"playHalf":spec.play_half,"n":t.n,"cell":t.cell,"origin":t.origin.to_array(),"sea":t.has_sea,"blocks":blocks,"props":props,"arena":true,"name":spec.name,"date":spec.date})
}

/// Lists of any size on one of the battlefields, for the combat greybox to fight in. The level
/// ground is at height nought.
#[wasm_bindgen]
pub struct Lists {
    spec: MapSpec,
    terrain: Terrain,
    layout: Layout,
    half: f32,
}
#[wasm_bindgen]
impl Lists {
    #[wasm_bindgen(constructor)]
    pub fn new(map: usize, half: f32) -> Result<Lists, String> {
        let spec = maps::spec(*MapId::ALL.get(map).ok_or("Unknown map")?);
        let mut terrain = Terrain::generate(&spec);
        let mut layout = layout::build(&spec, &terrain);
        crusader_sim::sandbox::prepare_ring(&mut terrain, &mut layout, half);
        let level = terrain.height(0., 0.);
        terrain.heights.iter_mut().for_each(|h| *h -= level);
        layout.blocks.iter_mut().for_each(|b| b.center.y -= level);
        layout.props.iter_mut().for_each(|p| p.pos.y -= level);
        Ok(Self {
            spec,
            terrain,
            layout,
            half,
        })
    }
    pub fn joints(&self) -> usize {
        crusader_melee::rig::rig().names.len()
    }
    pub fn heights(&self) -> Vec<f32> {
        self.terrain.heights.clone()
    }
    pub fn ground(&self) -> Vec<u8> {
        kinds(&self.terrain)
    }
    pub fn field(&self) -> String {
        let mut place = place(&self.spec, &self.terrain, &self.layout);
        place["lists"] = json!(self.half);
        place.to_string()
    }
}

#[wasm_bindgen]
impl Game {
    #[wasm_bindgen(constructor)]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        map: usize,
        fighter: usize,
        opponent: usize,
        allies: usize,
        enemies: usize,
        distance: f32,
        passive: bool,
        skill: f32,
        arena: bool,
        seed: u32,
    ) -> Result<Game, String> {
        let fighter = roster().nth(fighter).ok_or("Unknown fighter")?;
        let config = BattleConfig {
            map: *MapId::ALL.get(map).ok_or("Unknown map")?,
            player_team: class_info(fighter).team,
            army_size: 24,
            seed: seed as u64,
            difficulty: skill.clamp(0., 1.),
        };
        let battle = if arena {
            Round {
                fighter,
                opponent: roster().nth(opponent).ok_or("Unknown opponent")?,
                allies,
                enemies,
                distance,
                passive,
            }
            .start(config)?
        } else {
            let mut b = Battle::new(config);
            b.spawn_player(fighter, b.points.len());
            b
        };
        Ok(Self {
            battle,
            arena,
            events: vec![],
            figures: figures::Figures::default(),
            dial: Dial::default(),
        })
    }

    /// Every soldier near (x, y, z), `dt` seconds on: for each [shown, x, y, z, steps, neck] and a
    /// 4x4 matrix a joint.
    pub fn pose(&mut self, dt: f32, x: f32, y: f32, z: f32, far: f32) -> Vec<f32> {
        self.figures.pose(&self.battle, dt, Vec3::new(x, y, z), far)
    }
    /// The skeleton's joint count.
    pub fn joints(&self) -> usize {
        crusader_melee::rig::rig().names.len()
    }
    pub fn heights(&self) -> Vec<f32> {
        self.battle.terrain.heights.clone()
    }
    /// The kind of ground at each height sample (`Ground` as its discriminant): 0 sand, 1 dry
    /// grass, 2 grass, 3 dirt, 4 rock, 5 beach, 6 scree, 7 field.
    pub fn ground(&self) -> Vec<u8> {
        kinds(&self.battle.terrain)
    }
    pub fn field(&self) -> String {
        let b = &self.battle;
        let mut place = place(&b.spec, &b.terrain, &b.layout);
        place["arena"] = json!(self.arena);
        place.to_string()
    }
    pub fn camera(&self, x: f32, y: f32, z: f32, dx: f32, dy: f32, dz: f32) -> f32 {
        self.battle
            .physics
            .ray(Vec3::new(x, y, z), Vec3::new(dx, dy, dz))
            .map_or(1., |hit| (hit.fraction - 0.05).max(0.))
    }
    pub fn command(&mut self, code: u8) {
        let b = &mut self.battle;
        match code {
            1 => {
                b.order(Order::FollowMe);
            }
            2 => {
                b.order(Order::Hold(Vec2::ZERO));
            }
            3 => {
                b.order(Order::Charge);
            }
            4 => b.fire_engine(b.player, b.player().motion.yaw),
            _ => {}
        }
    }

    /// How much of the mouse's movement turns the view just now; the rest leads the weapon.
    pub fn view_share(&self, flags: u32) -> f32 {
        if steers(&self.battle, flags) {
            Dial::VIEW
        } else {
            1.0
        }
    }

    /// One tick with the player's will: `mouse` is its movement since the last one in pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        yaw: f32,
        pitch: f32,
        x: f32,
        y: f32,
        flags: u32,
        mouse_x: f32,
        mouse_y: f32,
    ) {
        let b = &mut self.battle;
        let busy = steers(b, flags);
        self.dial.lead(Vec2::new(mouse_x, mouse_y), busy, TICK);
        b.autopilot = flags & 64 != 0;
        b.player_controls = Controls {
            yaw,
            pitch,
            movement: Vec2::new(x, y).clamp_length_max(1.),
            attack_dir: Some(AttackDir::Slash(self.dial.side)),
            block_dir: Some(self.dial.side),
            attack: flags & 1 != 0,
            block: flags & 2 != 0,
            kick: flags & 4 != 0,
            switch_weapon: flags & 8 != 0,
            sprint: flags & 16 != 0,
            jump: flags & 32 != 0,
        };
        let you = b.player().vitals;
        if !self.arena && !you.alive && b.time >= you.respawn_at && b.winner.is_none() {
            b.spawn_player(b.player_class, b.points.len());
        }
        b.tick();
        let soldiers = &b.soldiers;
        let between = |from: usize, to: usize| {
            (soldiers.at(to).motion.pos - soldiers.at(from).motion.pos).normalize_or_zero()
        };
        for e in b.events.drain(..) {
            match e {
                Event::Hit {
                    attacker,
                    victim,
                    damage,
                    part,
                    ..
                } if part != BodyPart::Horse => {
                    let way = between(attacker, victim);
                    self.figures.jolt(victim, way * (damage * 0.045).min(2.2));
                }
                Event::Blocked {
                    attacker, defender, ..
                } => {
                    let way = between(attacker, defender);
                    self.figures.jolt(defender, way * 0.8);
                    self.figures.jolt(attacker, way * -0.7);
                }
                Event::Kick {
                    attacker, victim, ..
                } => {
                    let way = between(attacker, victim);
                    self.figures.jolt(victim, way * 1.6);
                }
                _ => {}
            }
            let item = match e {
                Event::Hit {
                    attacker,
                    victim,
                    damage,
                    pos,
                    part,
                    ranged,
                    ..
                } => json!([
                    "hit",
                    pos.to_array(),
                    attacker,
                    victim,
                    damage.round(),
                    format!("{part:?}"),
                    ranged
                ]),
                Event::Blocked {
                    attacker,
                    defender,
                    parry,
                    pos,
                    shield,
                } => json!([
                    if parry { "parry" } else { "block" },
                    pos.to_array(),
                    attacker,
                    defender,
                    shield
                ]),
                Event::Death {
                    victim,
                    killer,
                    pos,
                } => json!(["death", pos.to_array(), killer, victim]),
                Event::Swing {
                    pos,
                    soldier,
                    heavy,
                } => json!(["swing", pos.to_array(), soldier, null, heavy]),
                Event::Shot { pos, soldier, bolt } => {
                    json!(["shot", pos.to_array(), soldier, null, bolt])
                }
                Event::StoneImpact { pos } => json!(["impact", pos.to_array()]),
                Event::Kick {
                    attacker,
                    victim,
                    pos,
                } => json!(["kick", pos.to_array(), attacker, victim]),
                Event::Clang { soldier, pos } => json!(["clang", pos.to_array(), soldier]),
                Event::ShieldBroken { soldier, pos } => {
                    json!(["shieldbreak", pos.to_array(), null, soldier])
                }
                Event::MissileStuck {
                    pos,
                    on_shield,
                    soldier,
                } => json!(["stuck", pos.to_array(), null, soldier, on_shield]),
                Event::Dismounted { soldier, pos } => {
                    json!(["thrown", pos.to_array(), null, soldier])
                }
                Event::Captured { team, .. } => json!(["captured", null, team.map(team_index)]),
                Event::Wave { team } => json!(["wave", null, team_index(team)]),
                _ => continue,
            };
            self.events.push(item);
        }
    }

    pub fn frame(&mut self) -> String {
        let b = &self.battle;
        // Degrees clockwise from above as he sees it; a stab comes from no side.
        let from = |dir: AttackDir| dir.slash().map(Side::degrees);
        let actors=b.soldiers.iter().map(|s| {
            let (info,m,v)=(s.info(),s.motion,s.vitals);
            if !v.alive {return Value::Null;}
            let stats=s.melee();
            let (action,dir,phase)=match s.hands.action {
                Action::Ready{dir,t}=>("wind",from(dir),t/stats.windup),
                Action::Swing{dir,t,..}=>("strike",from(dir),t/stats.swing),
                Action::Recover{dir,t,dur,..}=>("recover",from(dir),t/dur),
                Action::Block{dir,t}=>("guard",Some(dir.degrees()),t),
                Action::Kick{t,..}=>("kick",None,t/0.55),
                Action::Stagger{t,dur}=>("hit",None,t/dur),
                Action::Aim{t}=>("aim",None,t),
                Action::Reload{t,dur}=>("reload",None,t/dur),
                _=>("idle",None,0.)
            };
            json!({"p":m.pos.to_array(),"yaw":m.yaw,"pitch":m.pitch,"team":team_index(s.role.team),"class":info.name,
                "weapon":format!("{:?}",info.melee),"hp":v.health,"max":info.health,"shield":v.shield_hp,"ranged":s.hands.wield==Wield::Ranged,"ammo":s.quiver.ammo,
                "speed":m.vel.length(),"mount":s.saddle.mount.map(|m|m.heading),"tip":s.fighter().lance_world().map(|(_,t)|t.to_array()),
                "guard":s.hands.action.attacking().map(|d|d.guard().degrees()),
                "action":action,"phase":phase.min(1.),"dir":dir,"commanded":s.brain.order.is_some() && s.brain.leader==b.player})
        }).collect::<Vec<_>>();
        let points = b
            .points
            .iter()
            .filter(|_| !self.arena)
            .map(|p| {
                json!([
                    p.pos.to_array(),
                    p.name,
                    p.owner.map(team_index),
                    p.progress
                ])
            })
            .collect::<Vec<_>>();
        let arrows = b
            .projectiles
            .iter()
            .map(|p| json!([p.pos.to_array(), p.vel.to_array()]))
            .collect::<Vec<_>>();
        let events = std::mem::take(&mut self.events);
        let threat = b
            .threat(b.player)
            .map(|(dir, near)| json!([dir.guard().degrees(), near, dir.slash().is_none()]));
        json!({"threat":threat,"covers":Side::COVERS,"parry":[GUARD_START,PARRY_WINDOW],"time":b.time,"remaining":MATCH_SECONDS-b.time,"me":b.player,"team":team_index(b.player().role.team),
            "kills":b.player().record.kills,"rank":b.player().command().title,"command":b.following().map_or(0,|(_,n)|n),
            "tickets":b.tickets,"alive":[b.alive_count(Team::Crusaders),b.alive_count(Team::Saracens)],
            "winner":b.winner.map(team_index),"actors":actors,"points":points,"arrows":arrows,"stone":b.stone.map(|s|s.position(b.time).to_array()),"events":events}).to_string()
    }
}
