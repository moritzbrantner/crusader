//! Browser boundary. The native simulation owns combat, orders, collisions and scoring.
use crusader_cues::coach::{Coach, Foe, Tone};
use crusader_cues::engines::{Engines, PIECES};
use crusader_cues::figures::{Figures, stand};
use crusader_sim::{
    Battle, BattleConfig, Team,
    ai::Order,
    battle::{Event, MATCH_SECONDS, TICK, team_index},
    layout::Layout,
    maps::{MapId, MapSpec},
    sandbox::{HALF, Round},
    soldier::*,
    terrain::Terrain,
};
use glam::{Vec2, Vec3};
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

mod figures;
mod greybox;

#[wasm_bindgen]
pub struct Game {
    battle: Battle,
    arena: bool,
    events: Vec<Value>,
    engines: Engines,
    figures: Figures,
    coach: Coach,
    /// How far the picture is behind the battle's last tick, seconds.
    late: f32,
    dial: Dial,
    partner: Option<(usize, Dial)>,
}

/// Whether the mouse leads a weapon rather than the view.
fn steers(b: &Battle, flags: u32) -> bool {
    b.player().fighter().steers(flags & 3 != 0)
}

#[allow(clippy::too_many_arguments)]
fn controls(
    dial: &mut Dial,
    busy: bool,
    yaw: f32,
    pitch: f32,
    x: f32,
    y: f32,
    flags: u32,
    mouse: Vec2,
) -> Controls {
    dial.lead(mouse, busy, TICK);
    Controls {
        yaw,
        pitch,
        movement: Vec2::new(x, y).clamp_length_max(1.),
        attack_dir: Some(AttackDir::Slash(dial.side)),
        block_dir: Some(dial.side),
        attack: flags & 1 != 0,
        block: flags & 2 != 0,
        kick: flags & 4 != 0,
        switch_weapon: flags & 8 != 0,
        sprint: flags & 16 != 0,
        jump: flags & 32 != 0,
    }
}

/// A foe the player should heed: who, what he does, whether he is in reach, on which side as the
/// player sees it, whether a blow is about to be let go, and how far round he guards.
fn mark(m: &crusader_cues::coach::Mark) -> Value {
    let (what, side, now) = match m.foe {
        Foe::Charges => ("charges", None, false),
        Foe::Strikes { guard, stab, now } => {
            (if stab { "stabs" } else { "strikes" }, Some(guard), now)
        }
        Foe::Aims => ("aims", None, false),
        Foe::Open => ("open", None, false),
        Foe::Guards { at, .. } => ("guards", Some(at), false),
        Foe::Stands => ("stands", None, false),
    };
    let covers = match m.foe {
        Foe::Guards { covers, .. } => covers,
        _ => 0.0,
    };
    json!([m.id, what, m.reach, side.map(Side::degrees), now, covers])
}

fn playable(class: Class) -> bool {
    class != Class::CamelArcher
}

fn roster() -> impl Iterator<Item = Class> {
    [Team::Crusaders, Team::Saracens]
        .into_iter()
        .flat_map(classes)
        .copied()
        .filter(|c| playable(*c))
}

#[wasm_bindgen]
pub fn options() -> String {
    let fighters = roster()
        .map(|c| {
            let i = class_info(c);
            json!({"name":i.name,"team":team_index(i.team),"role":i.role})
        })
        .collect::<Vec<_>>();
    let maps = MapId::ALL.map(|id| {
        let field = crusader_sim::maps::spec(id);
        json!({"name":field.name,"date":field.date,"vista":format!("{id:?}").to_lowercase(),
            "banners":field.points.iter().map(|p|p.name).collect::<Vec<_>>()})
    });
    json!({"fighters":fighters,"maps":maps}).to_string()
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
        let opponent = roster().nth(opponent).ok_or("Unknown opponent")?;
        let config = BattleConfig {
            map: *MapId::ALL.get(map).ok_or("Unknown map")?,
            player_team: class_info(fighter).team,
            army_size: 24,
            seed: seed as u64,
            difficulty: skill.clamp(0., 1.),
        };
        let mut battle = if arena {
            Round {
                ours: vec![fighter; allies + 1],
                theirs: vec![opponent; enemies],
                distance,
                passive,
                half: HALF,
                again: false,
            }
            .start(config)?
        } else {
            let mut b = Battle::new(config);
            b.spawn_player(fighter, b.points.len());
            b
        };
        // The starting fighter keeps his identity even if we later switch sides.
        battle.soldiers.at_mut(battle.player).persona.name = "Captain".into();
        Ok(Self {
            engines: Engines::new(&battle.layout, &battle.terrain),
            battle,
            arena,
            events: vec![],
            figures: Figures::default(),
            coach: Coach::default(),
            late: 0.0,
            dial: Dial::default(),
            partner: None,
        })
    }

    /// Every soldier near (x, y, z), `dt` seconds on: for each [shown, x, y, z, steps, neck] and a
    /// 4x4 matrix a joint.
    pub fn pose(&mut self, dt: f32, x: f32, y: f32, z: f32, far: f32) -> Vec<f32> {
        let eye = Vec3::new(x, y, z);
        figures::pose(&mut self.figures, &self.battle, dt, self.late, eye, far)
    }
    /// The siege engines at work and what they throw: for each part its piece, as an index into
    /// `engine_pieces`, and the 4x4 matrix it stands at.
    pub fn engines(&mut self) -> Vec<f32> {
        let parts = self.engines.at_work(self.battle.stone, self.battle.time);
        let row = |(name, at): (&str, glam::Mat4)| {
            let piece = PIECES.iter().position(|p| *p == name).unwrap_or_default();
            std::iter::once(piece as f32).chain(at.to_cols_array())
        };
        parts.into_iter().flat_map(row).collect()
    }
    /// The scenery kit's pieces the engines are made of.
    pub fn engine_pieces() -> Vec<String> {
        PIECES.map(String::from).to_vec()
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
        let drawn = crusader_cues::camp::drawn(&b.layout, &b.terrain);
        let mut place = place(&b.spec, &b.terrain, &drawn);
        place["arena"] = json!(self.arena);
        place.to_string()
    }
    pub fn camera(&self, x: f32, y: f32, z: f32, dx: f32, dy: f32, dz: f32) -> f32 {
        self.battle
            .physics
            .ray(Vec3::new(x, y, z), Vec3::new(dx, dy, dz))
            .map_or(1., |hit| (hit.fraction - 0.05).max(0.))
    }
    /// Collected only when the spectator opens the roster, never on the frame path.
    pub fn candidates(&self) -> String {
        let b = &self.battle;
        let mut places = Vec::new();
        if self.arena {
            places.extend([
                ("Centre", Vec2::ZERO),
                ("West flank", Vec2::new(-4., 0.)),
                ("East flank", Vec2::new(4., 0.)),
                ("North end", Vec2::new(0., -4.)),
                ("South end", Vec2::new(0., 4.)),
            ]);
        } else {
            places.extend([
                ("Crusader camp", b.spec.bases[0]),
                ("Saracen camp", b.spec.bases[1]),
            ]);
            places.extend(b.spec.points.iter().map(|p| (p.name, p.at)));
        }
        b.soldiers
            .iter()
            .enumerate()
            .filter(|(i, s)| b.can_take_over(*i) && playable(s.role.class))
            .map(|(id, s)| {
                let pos = Vec2::new(s.motion.pos.x, s.motion.pos.z);
                let (place, distance) = places
                    .iter()
                    .map(|(name, at)| (*name, pos.distance(*at)))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .expect("ring or camps");
                json!({"id":id,"name":s.persona.name,"place":place,"distance":distance.round()})
            })
            .collect::<Value>()
            .to_string()
    }

    pub fn take_over(&mut self, id: usize) -> bool {
        if self.partner.is_some() {
            return false;
        }
        if self
            .battle
            .soldiers
            .get(id)
            .is_some_and(|s| !playable(s.role.class))
            || !self.battle.take_over(id)
        {
            return false;
        }
        self.dial = Dial::default();
        true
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

    /// Reserve a second fighter already deployed in this single-life round.
    /// No replacement spawn, ticket or AI tick occurs when the second player joins.
    pub fn second_player(&mut self, together: bool) -> Option<usize> {
        let b = &mut self.battle;
        if !self.arena || self.partner.is_some() || b.time > 0. {
            return None;
        }
        let team = b.player().role.team;
        let id = b.soldiers.iter().enumerate().position(|(index, s)| {
            index != b.player
                && s.vitals.alive
                && !s.role.dummy
                && !s.seat.human
                && playable(s.role.class)
                && (s.role.team == team) == together
        })?;
        let mut s = b.soldiers.at_mut(id);
        s.seat.human = true;
        s.role.is_player = true;
        s.seat.controls.yaw = s.motion.yaw;
        self.partner = Some((id, Dial::default()));
        Some(id)
    }

    /// Stage the partner's input before the shared tick advances both fighters.
    #[allow(clippy::too_many_arguments)]
    pub fn second_input(
        &mut self,
        yaw: f32,
        pitch: f32,
        x: f32,
        y: f32,
        flags: u32,
        dx: f32,
        dy: f32,
    ) {
        if let Some((id, dial)) = &mut self.partner {
            let busy = self
                .battle
                .soldiers
                .at(*id)
                .fighter()
                .steers(flags & 3 != 0);
            self.battle.soldiers.at_mut(*id).seat.controls =
                controls(dial, busy, yaw, pitch, x, y, flags, Vec2::new(dx, dy));
        }
    }

    pub fn second_view_share(&self, flags: u32) -> f32 {
        if self.partner.as_ref().is_some_and(|(id, _)| {
            self.battle
                .soldiers
                .at(*id)
                .fighter()
                .steers(flags & 3 != 0)
        }) {
            Dial::VIEW
        } else {
            1.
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
        b.autopilot = flags & 64 != 0;
        b.player_controls = controls(
            &mut self.dial,
            busy,
            yaw,
            pitch,
            x,
            y,
            flags,
            Vec2::new(mouse_x, mouse_y),
        );
        let you = b.player().vitals;
        if !self.arena && !you.alive && b.time >= you.respawn_at && b.winner.is_none() {
            b.spawn_player(b.player_class, b.points.len());
        }
        b.tick();
        for e in std::mem::take(&mut b.events) {
            self.figures.feel(b, &e);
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
                    broken,
                } => json!([
                    if parry {
                        "parry"
                    } else if broken {
                        "broken"
                    } else {
                        "block"
                    },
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

    /// Everything but the bodies, as it is `since` seconds after the last tick. The picture runs a
    /// tick behind, so that it can go smoothly from one to the next.
    pub fn frame(&mut self, since: f32) -> String {
        self.late = (TICK - since).clamp(0.0, TICK);
        let b = &self.battle;
        self.coach.watch(b, b.player);
        let charging = b.rules.charging;
        // Degrees clockwise from above as he sees it; a stab comes from no side.
        let from = |dir: AttackDir| dir.slash().map(Side::degrees);
        let actors=b.soldiers.iter().map(|s| {
            let (info,m,v)=(s.info(),s.motion,s.vitals);
            if !v.alive {return Value::Null;}
            let stats=s.melee();
            let (action,dir,phase)=match s.hands.action {
                Action::Ready{dir,t}=>("wind",from(dir),t/stats.windup),
                Action::Down{t}=>("down",None,t/(LIES+RISES)),
                Action::Swing{dir,t,..}=>("strike",from(dir),t/stats.swing),
                Action::Recover{dir,t,dur,..}=>("recover",from(dir),t/dur),
                Action::Block{dir,t}=>("guard",Some(dir.degrees()),t),
                Action::Kick{t,..}=>("kick",None,t/0.55),
                Action::Stagger{t,dur}=>("hit",None,t/dur),
                Action::Aim{t}=>("aim",None,t),
                Action::Reload{t,dur}=>("reload",None,t/dur),
                _=>("idle",None,0.)
            };
            // How far beyond ready his blow is charged.
            let charge=match s.hands.action {
                Action::Ready{t,..}=>((t-stats.windup)/charging).clamp(0.,1.),
                Action::Swing{charge,..}=>charge,
                _=>0.
            };
            let at=stand(m,self.late);
            json!({"p":at.pos.to_array(),"yaw":at.yaw,"pitch":m.pitch,"breath":s.hands.breath,"riposte":s.hands.riposte>0.,"charge":charge,"team":team_index(s.role.team),"class":info.name,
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
        let marks = self.coach.marks.iter().map(mark).collect::<Vec<_>>();
        let advice = self.coach.advice.map(|a| {
            let tone = match a.tone() {
                Tone::Danger => "danger",
                Tone::Chance => "chance",
                Tone::Calm => "calm",
            };
            json!([a.text(), tone, a.pull().map(Side::degrees)])
        });
        json!({"marks":marks,"advice":advice,"threat":threat,"covers":b.rules.reaches(b.player().fighter().has_shield()),"parry":[GUARD_START,b.rules.parry],"time":b.time,"remaining":MATCH_SECONDS-b.time,"me":b.player,"team":team_index(b.player().role.team),
            "kills":b.player().record.kills,"rank":b.player().command().title,"command":b.following().map_or(0,|(_,n)|n),
            "tickets":b.tickets,"alive":[b.alive_count(Team::Crusaders),b.alive_count(Team::Saracens)],
            "winner":b.winner.map(team_index),"actors":actors,"points":points,"arrows":arrows,"events":events}).to_string()
    }
}
