//! The game around a battle: input to the player's controls, the fixed-step simulation, the
//! camera (first person, or over the shoulder), the frame's instances and lights, impact
//! effects and sounds from the battle's events, and the screens (main menu, deployment,
//! battle, results).

use glam::{Mat4, Vec2, Vec3, Vec4};
use render_engine::scene::*;
use render_engine::world::{Appearance, Instance, MeshId, ShadowCasting, World};
use winit::keyboard::KeyCode;

use crusader_sim::battle::{Event, TICK, team_index};
use crusader_sim::maps::{self, Hour, Lighting, MapId};
use crusader_sim::soldier::*;
use crusader_sim::{Battle, BattleConfig, Team};

use crate::content::Materials;
use crate::figures::{self, Detail, PoseInput};
use crate::fx::Effects;
use crate::scenery::Scenery;
use crate::sound::Cue;
use crate::textures::Library;
use crate::ui::{Fonts, Ui};

#[derive(Default)]
pub struct Input {
    pub edges: Vec<(input_bindings_core::InputStroke, bool)>,
    pub focus_lost: bool,
    pub pressed: Vec<KeyCode>,
    pub mouse_delta: Vec2,
    pub mouse_pos: Vec2,
    pub lmb_pressed: bool,
    /// Characters typed this frame, for text fields.
    pub typed: String,
}

impl Input {
    pub fn hit(&self, k: KeyCode) -> bool {
        self.pressed.contains(&k)
    }
    /// Clears what lasts one frame.
    pub fn end_frame(&mut self) {
        self.pressed.clear();
        self.mouse_delta = Vec2::ZERO;
        self.lmb_pressed = false;
        self.edges.clear();
        self.focus_lost = false;
        self.typed.clear();
    }
}

pub struct Assets {
    sky: crate::atmosphere::CloudBank,
    pub bindings: crate::bindings::Bindings,
    /// The surfaces' handles, kept with the world's textures.
    #[allow(dead_code)]
    pub lib: Library,
    pub mats: Materials,
    pub figures: figures::Meshes,
    pub fonts: Fonts,
    pub fx: Effects,
    pub flags: [crate::props::Flag; 3],
    pub vignette: render_engine::world::TextureId,
    pub pole: MeshId,
    pub camel: crate::camel::Camel,
    pub stone: MeshId,
    pub pool: MeshId,
    pub troops: Option<crate::troops::Troops>,
    pub vegetation: Option<crate::vegetation::Vegetation>,
    pub houses: Option<crate::houses::HouseKit>,
}

impl Assets {
    pub fn new(world: &mut World, profile: &str) -> Self {
        let lib = Library::load(world);
        let mats = Materials::new(world, &lib);
        let figures = figures::Meshes::new(world);
        let fonts = Fonts::new(world);
        let fx = Effects::new(world, lib.puff);
        let flags = std::array::from_fn(|i| crate::props::Flag::new(world, i as f32 * 2.1));
        let pole = world.add_mesh(&crate::mesh::limb(0.05, 0.04, 6.5, 6, Vec4::ONE).build());
        let pool = world.add_mesh(&blood_pool());
        let troops = crate::troops::Troops::load(world, lib.weave);
        let vegetation = crate::vegetation::Vegetation::load(world);
        let houses = crate::houses::HouseKit::load(world);
        Self {
            sky: crate::atmosphere::CloudBank::new(world),
            bindings: crate::bindings::Bindings::load(profile),
            lib,
            mats,
            figures,
            fonts,
            fx,
            flags,
            vignette: crate::hud::vignette(world),
            pole,
            camel: crate::camel::Camel::new(world),
            stone: world.add_mesh(&crate::mesh::rock(0.37, 91, Vec4::ONE).build()),
            pool,
            troops,
            vegetation,
            houses,
        }
    }
}

pub struct Frame {
    /// Cloud shade drifting over the field, for the viewport.
    pub clouds: Option<render_engine::cloud_shadows::CloudShadows>,
    pub scene: Scene,
    pub instances: Vec<Instance>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CameraMode {
    FirstPerson,
    Shoulder,
    /// Looking at the player from in front (captures and inspection).
    Front,
}

pub struct Message {
    pub text: String,
    pub color: Vec4,
    pub t: f32,
}

/// Local frames can be shorter than a simulation tick.
#[derive(Default)]
struct Presses {
    jump: bool,
    attack: bool,
    block: bool,
    kick: bool,
    switch: bool,
}

impl Presses {
    fn record(&mut self, input: Controls) {
        self.jump |= input.jump;
        self.attack |= input.attack;
        self.block |= input.block;
        self.kick |= input.kick;
        self.switch |= input.switch_weapon;
    }

    fn consume(&mut self, mut held: Controls) -> Controls {
        held.jump = std::mem::take(&mut self.jump);
        held.attack |= std::mem::take(&mut self.attack);
        held.block |= std::mem::take(&mut self.block);
        held.kick = std::mem::take(&mut self.kick);
        held.switch_weapon = std::mem::take(&mut self.switch);
        held
    }
}

/// One battle being played.
pub struct Session {
    pub battle: Battle,
    pub scenery: Scenery,
    pub acc: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub mode: CameraMode,
    /// Recent mouse motion, for the direction of blows and blocks.
    pub swing_hint: Vec2,
    pub last_dir: AttackDir,
    pub messages: Vec<Message>,
    pub hit_marker: f32,
    pub hit_kill: bool,
    pub hurt_flash: f32,
    pub hit_from: Vec3,
    pub guard_feedback: Option<(&'static str, f32)>,
    pending: Presses,
    pub paused: bool,
    pub show_scores: bool,
    pub spawn_choice: usize,
    pub class_choice: Class,
    pub death_t: f32,
    pub map_texture: render_engine::world::TextureId,
    pub cues: Vec<Cue>,
    pub autopilot: bool,
    pub ended_t: f32,
    pub incoming: Option<(AttackDir, f32)>,
    pub last_cam: (Vec3, Vec3),
    pub leave_requested: bool,
    /// The last frame's length, for animation.
    pub frame_dt: f32,
    /// A camera held still (inspection captures).
    pub fixed_camera: Option<(Vec3, Vec3)>,
    pub hide_hud: bool,
    /// The player's options (mouse, field of view, ...), changed from the pause screen too.
    pub options: crate::settings::Options,
    /// The training ground's lessons, when this is training.
    pub drill: Option<crate::training::Drill>,
    /// The campaign battle (index into [`crate::campaign::BATTLES`]) this is, if any.
    pub campaign: Option<usize>,
    /// Whether the pause screen shows the options.
    pub options_open: bool,
    /// Smoothed frames per second, for the counter.
    pub fps: f32,
    /// Whether this battle's outcome has been written to the campaign.
    pub recorded: bool,
    /// The link to the host, when the battle is fought over the network.
    pub remote: Option<crate::net::Remote>,
}

/// Draw the briefing before the synchronous terrain and scenery build starts.
pub enum Load {
    Skirmish(BattleConfig),
    Campaign,
    Training,
    Host,
    Remote(Box<crate::net::Remote>, Vec<u8>),
}

pub enum Screen {
    Loading(Load),
    Menu,
    /// Connecting to a battle over the network.
    Joining(Box<crate::net::Joining>),
    Battle(Box<Session>),
}

#[derive(Clone)]
pub struct MenuState {
    pub map: usize,
    pub team: Team,
    pub size: usize,
    pub difficulty: usize,
    /// The hour of the battle (see [`HOURS`]).
    pub hour: usize,
    /// Which of the menu's pages is shown.
    pub page: crate::menu::Page,
    /// The text field being typed in, and what is typed.
    pub focus: Option<crate::lobby::Field>,
    pub name_entry: Option<String>,
    pub server_entry: String,
}

impl MenuState {
    fn choices(&self) -> [usize; 5] {
        [
            self.map,
            team_index(self.team),
            self.size,
            self.difficulty,
            self.hour,
        ]
    }
}

pub const HOURS: [Hour; 6] = Hour::ALL;

/// Use simulation time so pauses, late joins and spectators see the same sky.
pub fn lighting_for(own: Lighting, hour: Hour, seconds: f32) -> Lighting {
    match hour {
        Hour::Dawn => Lighting {
            sun_elevation: 7.0,
            sun_azimuth: 95.0,
            ev100: 12.0,
            ..own
        },
        Hour::Noon => Lighting {
            sun_elevation: 66.0,
            sun_azimuth: 170.0,
            ev100: 14.6,
            ..own
        },
        Hour::Dusk => Lighting {
            sun_elevation: 5.0,
            sun_azimuth: 268.0,
            ev100: 11.6,
            ..own
        },
        Hour::Night => Lighting {
            sun_elevation: -30.0,
            sun_azimuth: 290.0,
            ev100: 1.2,
            haze: own.haze * 0.6,
        },
        Hour::Own => own,
        Hour::Cycle => {
            let keys = [
                (0., Hour::Dawn),
                (7., Hour::Noon),
                (14., Hour::Dusk),
                (16., Hour::Night),
                (20., Hour::Night),
                (22., Hour::Dawn),
            ];
            let minute = (seconds / 60.).rem_euclid(22.);
            let i = keys
                .partition_point(|(at, _)| *at <= minute)
                .clamp(1, keys.len() - 1);
            let (start, from) = keys[i - 1];
            let (end, to) = keys[i];
            let a = lighting_for(own, from, 0.);
            let b = lighting_for(own, to, 0.);
            let t = (minute - start) / (end - start);
            let mix = |x: f32, y: f32| x + (y - x) * t;
            let turn = (b.sun_azimuth - a.sun_azimuth).rem_euclid(360.);
            Lighting {
                sun_elevation: mix(a.sun_elevation, b.sun_elevation),
                sun_azimuth: a.sun_azimuth + turn * t,
                ev100: mix(a.ev100, b.ev100),
                haze: mix(a.haze, b.haze),
            }
        }
    }
}

pub struct Game {
    pub assets: Assets,
    pub screen: Screen,
    briefing_picture: Option<render_engine::world::TextureId>,
    pub menu: MenuState,
    pub time: f32,
    pub quit: bool,
    /// The options and the campaign, kept on disk.
    pub settings: crate::settings::Settings,
    pub options: crate::settings::Options,
    /// Whether the app should capture the mouse.
    pub capture_mouse: bool,
    /// The class an autopilot battle starts the player as.
    pub start_class: Option<Class>,
    /// The battle behind the main menu, and whether to fight one.
    backdrop: Option<Box<Session>>,
    pub backdrop_enabled: bool,
    /// Each battlefield's map, made when first chosen.
    previews: std::collections::HashMap<MapId, render_engine::world::TextureId>,
    /// Games found on the local network, and the online servers' answers.
    lan: crate::net::Browser,
    online: crate::net::Browser,
    /// Why the last networked game ended or failed, shown on the menu.
    pub net_error: Option<String>,
}

pub const ARMY_SIZES: [(usize, &str); 4] = [
    (24, "Skirmish"),
    (48, "Battle"),
    (80, "Great battle"),
    (120, "Host"),
];
pub const DIFFICULTIES: [(f32, &str); 3] =
    [(0.25, "Levies"), (0.55, "Men-at-arms"), (0.85, "Veterans")];

impl Game {
    pub fn new(world: &mut World) -> Self {
        Self::with_settings(world, crate::settings::Settings::load())
    }

    pub fn with_settings(world: &mut World, settings: crate::settings::Settings) -> Self {
        let [map, team, size, difficulty, hour] = settings.menu();
        let options = settings.options();
        Self {
            assets: Assets::new(world, settings.bindings()),
            screen: Screen::Menu,
            briefing_picture: None,
            menu: MenuState {
                map: map.min(MapId::ALL.len() - 1),
                team: if team == 1 {
                    Team::Saracens
                } else {
                    Team::Crusaders
                },
                size: size.min(ARMY_SIZES.len() - 1),
                difficulty: difficulty.min(DIFFICULTIES.len() - 1),
                hour: hour.min(HOURS.len() - 1),
                page: crate::menu::Page::Main,
                focus: None,
                name_entry: None,
                server_entry: String::new(),
            },
            time: 0.0,
            quit: false,
            settings,
            options,
            capture_mouse: false,
            start_class: None,
            backdrop: None,
            backdrop_enabled: true,
            previews: std::collections::HashMap::new(),
            lan: crate::net::Browser::default(),
            online: crate::net::Browser::default(),
            net_error: None,
        }
    }

    pub fn start_battle(&mut self, world: &mut World, config: BattleConfig, autopilot: bool) {
        if let Screen::Battle(old) = std::mem::replace(&mut self.screen, Screen::Menu) {
            old.scenery.remove(world);
            world.remove_texture(old.map_texture);
        }
        let mut session = make_session(world, &self.assets, config, autopilot, self.start_class);
        session.battle.hour = HOURS[self.menu.hour];
        let spec = &session.battle.spec;
        let opening = format!("{}, {}: take and hold the banners", spec.name, spec.date);
        session.messages.push(Message {
            text: opening,
            color: Vec4::new(0.95, 0.88, 0.7, 1.0),
            t: 0.0,
        });
        session.options = self.options;
        session.cues.push(Cue::Horn);
        self.screen = Screen::Battle(Box::new(session));
    }

    /// The next battle of the campaign, at its own hour.
    pub fn start_campaign_battle(&mut self, world: &mut World) {
        let c = self.settings.campaign();
        let (Some(team), Some(battle)) = (c.team, crate::campaign::BATTLES.get(c.next)) else {
            return;
        };
        let hour = std::mem::replace(&mut self.menu.hour, battle.hour);
        self.start_battle(
            world,
            battle.config(team, (self.time * 1000.0) as u64),
            false,
        );
        self.menu.hour = hour;
        if let Screen::Battle(s) = &mut self.screen {
            s.campaign = Some(c.next);
        }
    }

    /// Hosts a battle on the local network (the skirmish page's field, armies and enemy, then
    /// the other fields in turn) and joins it.
    pub fn host_lan(&mut self) {
        use crusader_server::serve::{Identity, LocalServer, ServerConfig};
        let first = MapId::ALL[self.menu.map];
        let mut maps = vec![first];
        maps.extend(MapId::ALL.iter().copied().filter(|m| *m != first));
        let dir = crate::settings::home()
            .unwrap_or_else(std::env::temp_dir)
            .join("lan-host");
        let name = self.settings.name();
        let mut last_error = String::new();
        // The usual port, else a few others (another game may hold it).
        for port in [4433u16, 4443, 4453, 4463] {
            let config = ServerConfig {
                name: format!("{name}'s battle"),
                port,
                bind_ip: None,
                rules: crusader_server::host::Rules {
                    maps: maps.clone(),
                    hour: HOURS[self.menu.hour],
                    army_size: ARMY_SIZES[self.menu.size].0,
                    difficulty: DIFFICULTIES[self.menu.difficulty].0,
                    seed: (self.time * 1000.0) as u64 ^ 0x5eed,
                },
                identity: Identity::SelfSigned { dir: dir.clone() },
            };
            match LocalServer::start(config) {
                Ok(server) => {
                    let url = server.local_url();
                    let trust = match server.ready.certificate_hash {
                        Some(hash) => crusader_server::client::Trust::Pinned(hash),
                        None => crusader_server::client::Trust::System,
                    };
                    self.screen = Screen::Joining(Box::new(crate::net::Joining::start(
                        url,
                        trust,
                        Some(server),
                        "your own battle".into(),
                    )));
                    return;
                }
                Err(e) => last_error = e,
            }
        }
        self.net_error = Some(format!("Could not host: {last_error}"));
    }

    /// A networked session from its link and the host's first snapshot.
    fn start_remote(
        &mut self,
        world: &mut World,
        mut remote: crate::net::Remote,
        snapshot: &[u8],
    ) -> Result<(), String> {
        let (_, info) = crusader_sim::wire::peek(snapshot).map_err(|e| e.to_string())?;
        let mut session = make_session(world, &self.assets, info.config(), false, None);
        crusader_sim::wire::apply_snapshot(&mut session.battle, snapshot, remote.me)
            .map_err(|e| format!("the host sent something unreadable: {e}"))?;
        // The mirror's own deployment is the host's to make.
        session.battle.events.clear();
        remote.since = 0.0;
        remote.next_battle = None;
        session.options = self.options;
        let me = session.battle.player();
        session.class_choice = crusader_sim::soldier::classes(me.team)[0];
        session.spawn_choice = session.battle.points.len();
        let spec = &session.battle.spec;
        session.messages.push(Message {
            text: format!(
                "{}, {}: {} for the {}",
                spec.name,
                spec.date,
                remote.address,
                me.team.name()
            ),
            color: Vec4::new(0.95, 0.88, 0.7, 1.0),
            t: 0.0,
        });
        session.cues.push(Cue::Horn);
        session.remote = Some(remote);
        self.screen = Screen::Battle(Box::new(session));
        Ok(())
    }

    /// The training ground, in the chosen side's camp at Montgisard.
    pub fn start_training(&mut self, world: &mut World) {
        let team = self.menu.team;
        let config = BattleConfig {
            map: MapId::Montgisard,
            army_size: 8,
            player_team: team,
            difficulty: 0.3,
            seed: 9,
        };
        let hour = std::mem::replace(&mut self.menu.hour, 0);
        self.start_battle(world, config, false);
        self.menu.hour = hour;
        if let Screen::Battle(s) = &mut self.screen {
            let class = crusader_sim::soldier::classes(team)[0];
            let ground = crusader_sim::training::prepare(&mut s.battle, class);
            s.class_choice = class;
            s.yaw = s.battle.player().yaw;
            s.pitch = -0.08;
            s.messages.clear();
            s.drill = Some(crate::training::Drill::new(ground, team));
        }
    }

    // (A finished battle's results are kept by [`record`] the moment it ends.)

    /// One frame: input, simulation, and what to draw.
    pub fn frame(&mut self, world: &mut World, input: &Input, dt: f32, size: Vec2) -> Frame {
        self.time += dt;
        if let Some(texture) = self.briefing_picture.take() {
            world.remove_texture(texture);
        }
        if matches!(self.screen, Screen::Loading(_)) {
            let Screen::Loading(load) = std::mem::replace(&mut self.screen, Screen::Menu) else {
                unreachable!()
            };
            match load {
                Load::Skirmish(config) => self.start_battle(world, config, false),
                Load::Campaign => self.start_campaign_battle(world),
                Load::Training => self.start_training(world),
                Load::Host => self.host_lan(),
                Load::Remote(remote, bytes) => {
                    if let Err(why) = self.start_remote(world, *remote, &bytes) {
                        self.net_error = Some(why);
                    }
                }
            }
        }
        let raw = input;
        let muted = Input::default();
        let input = if self.assets.bindings.editing {
            &muted
        } else {
            raw
        };
        let mut ui = Ui::new(size, input.mouse_pos, input.lmb_pressed);
        let frame = match &mut self.screen {
            Screen::Loading(_) => unreachable!(),
            Screen::Menu => {
                self.capture_mouse = false;
                // A battle fought behind the menu, watched from a slow circling camera.
                if self.backdrop.is_none() && self.backdrop_enabled {
                    let config = BattleConfig {
                        map: MapId::Acre,
                        army_size: 36,
                        player_team: Team::Crusaders,
                        difficulty: 0.5,
                        seed: 77,
                    };
                    let mut s = make_session(world, &self.assets, config, true, None);
                    s.hide_hud = true;
                    self.backdrop = Some(Box::new(s));
                }
                let mut backdrop_frame = None;
                if let Some(s) = self.backdrop.as_mut() {
                    let center = s.battle.points[1].pos;
                    let a = self.time * 0.025 + 0.6;
                    let eye = center + Vec3::new(a.cos() * 38.0, 16.0, a.sin() * 38.0);
                    let eye = Vec3::new(
                        eye.x,
                        eye.y.max(s.battle.terrain.height(eye.x, eye.z) + 6.0),
                        eye.z,
                    );
                    s.fixed_camera = Some((eye, center + Vec3::Y * 2.0));
                    let mut quiet = Ui::new(size, Vec2::ZERO, false);
                    battle_frame(
                        s,
                        &mut self.assets,
                        world,
                        &Input::default(),
                        dt,
                        &mut quiet,
                        self.time,
                    );
                    s.cues.clear();
                    let f = build_frame(s, &mut self.assets, world, size, self.time, &mut quiet);
                    // A fresh battle when this one is won.
                    if s.ended_t > 8.0
                        && let Some(old) = self.backdrop.take()
                    {
                        old.scenery.remove(world);
                        world.remove_texture(old.map_texture);
                    }
                    backdrop_frame = Some(f);
                }
                let id = MapId::ALL[self.menu.map];
                self.previews.entry(id).or_insert_with(|| {
                    let spec = crusader_sim::maps::spec(id);
                    let terrain = crusader_sim::terrain::Terrain::generate(&spec);
                    let layout = crusader_sim::layout::build(&spec, &terrain);

                    crate::hud::map_texture_of(world, &spec, &terrain, &layout)
                });
                let preview = self.previews.get(&id).copied();
                let before = self.menu.choices();
                let mut options = self.options;
                // Ask the network for games while their page is open.
                let servers = self.settings.servers();
                let searching = match self.menu.page {
                    crate::menu::Page::Lan => {
                        self.lan
                            .refresh(crusader_server::query::lan_targets(), 3.0, dt);
                        self.lan.searching()
                    }
                    crate::menu::Page::Online => {
                        let targets = servers
                            .iter()
                            .filter_map(|s| crusader_server::query::target_of(s))
                            .collect();
                        self.online.refresh(targets, 5.0, dt);
                        self.online.searching()
                    }
                    _ => false,
                };
                let ctx = crate::menu::Context {
                    campaign: self.settings.campaign(),
                    trained: self.settings.trained(),
                    full_assets: self.assets.troops.is_some(),
                    name: self.settings.name(),
                    servers,
                    lan: self.lan.found.clone(),
                    online: self.online.found.clone(),
                    searching,
                    error: self.net_error.clone(),
                };
                let action = crate::menu::draw(
                    &mut ui,
                    world,
                    &mut self.assets.fonts,
                    &mut self.menu,
                    &mut options,
                    &ctx,
                    input,
                    preview,
                );
                if options != self.options {
                    self.options = options;
                    self.settings.set_options(options);
                }
                if self.menu.choices() != before {
                    self.settings.set_menu(self.menu.choices());
                }
                let (scene, instances, clouds) = match backdrop_frame {
                    Some(f) => (f.scene, f.instances, f.clouds),
                    None => (crate::menu::scene(self.time, size), Vec::new(), None),
                };
                use crate::menu::Action;
                let leaves = matches!(
                    action,
                    Some(
                        Action::Start
                            | Action::Campaign
                            | Action::Training
                            | Action::HostLan
                            | Action::Join(_)
                    )
                );
                if leaves {
                    self.net_error = None;
                }
                if leaves && let Some(old) = self.backdrop.take() {
                    old.scenery.remove(world);
                    world.remove_texture(old.map_texture);
                }
                match action {
                    Some(Action::Start) => {
                        let config = BattleConfig {
                            map: MapId::ALL[self.menu.map],
                            army_size: ARMY_SIZES[self.menu.size].0,
                            player_team: self.menu.team,
                            difficulty: DIFFICULTIES[self.menu.difficulty].0,
                            seed: (self.time * 1000.0) as u64,
                        };
                        self.screen = Screen::Loading(Load::Skirmish(config));
                    }
                    Some(Action::Campaign) => self.screen = Screen::Loading(Load::Campaign),
                    Some(Action::NewCampaign(team)) => {
                        self.settings.set_campaign(crate::settings::Campaign {
                            team: Some(team),
                            next: 0,
                            kills: 0,
                            deaths: 0,
                        });
                    }
                    Some(Action::AbandonCampaign) => {
                        self.settings.set_campaign(crate::settings::Campaign {
                            team: None,
                            next: 0,
                            kills: 0,
                            deaths: 0,
                        });
                    }
                    Some(Action::Training) => self.screen = Screen::Loading(Load::Training),
                    Some(Action::HostLan) => self.screen = Screen::Loading(Load::Host),
                    Some(Action::Join(found)) => {
                        let trust = crate::net::trust_of(&found);
                        let address = format!("{} ({})", found.info.name, found.addr.ip());
                        self.screen = Screen::Joining(Box::new(crate::net::Joining::start(
                            found.url(),
                            trust,
                            None,
                            address,
                        )));
                    }
                    Some(Action::AddServer(address)) => {
                        let mut servers = self.settings.servers();
                        if crusader_server::query::target_of(&address).is_none() {
                            self.net_error = Some(format!("{address} is not an address"));
                        } else if !servers.contains(&address) {
                            servers.push(address);
                            self.settings.set_servers(&servers);
                            self.online.age = f32::INFINITY;
                            self.net_error = None;
                        }
                    }
                    Some(Action::RemoveServer(address)) => {
                        let servers: Vec<String> = self
                            .settings
                            .servers()
                            .into_iter()
                            .filter(|s| *s != address)
                            .collect();
                        self.settings.set_servers(&servers);
                    }
                    Some(Action::SetName(name)) => {
                        self.settings.set_name(&name);
                        self.menu.name_entry = None;
                    }
                    Some(Action::Quit) => self.quit = true,
                    None => {}
                }
                Frame {
                    scene,
                    instances,
                    clouds,
                }
            }
            Screen::Joining(joining) => {
                self.capture_mouse = false;
                let name = self.settings.name();
                let step = joining.step(dt, &name);
                let cancel = crate::lobby::joining(
                    &mut ui,
                    world,
                    &mut self.assets.fonts,
                    &joining.address,
                    joining.t,
                );
                match step {
                    _ if cancel => {
                        self.screen = Screen::Menu;
                    }
                    crate::net::JoinStep::Waiting => {}
                    crate::net::JoinStep::Failed(why) => {
                        let address = joining.address.clone();
                        self.net_error = Some(format!("Could not join {address}: {why}"));
                        self.screen = Screen::Menu;
                    }
                    crate::net::JoinStep::Ready(bytes) => {
                        let Screen::Joining(joining) =
                            std::mem::replace(&mut self.screen, Screen::Menu)
                        else {
                            unreachable!()
                        };
                        let remote = joining.into_remote(&name);
                        self.screen = Screen::Loading(Load::Remote(Box::new(remote), bytes));
                    }
                }
                Frame {
                    scene: crate::menu::scene(self.time, size),
                    instances: Vec::new(),
                    clouds: None,
                }
            }
            Screen::Battle(session) => {
                let s = session.as_mut();
                let leave = battle_frame(s, &mut self.assets, world, input, dt, &mut ui, self.time);
                if s.options != self.options {
                    self.options = s.options;
                    self.settings.set_options(s.options);
                }
                if !s.recorded
                    && (s.battle.winner.is_some() || s.drill.as_ref().is_some_and(|d| d.done()))
                {
                    s.recorded = true;
                    record(&mut self.settings, s);
                }
                if dt > 0.0 {
                    s.fps += (1.0 / dt - s.fps) * (dt * 2.0).min(1.0);
                }
                self.capture_mouse = s.battle.player().alive
                    && !s.paused
                    && s.battle.winner.is_none()
                    && !s.autopilot
                    && !s.drill.as_ref().is_some_and(|d| d.done());
                let frame = build_frame(s, &mut self.assets, world, size, self.time, &mut ui);
                // The link is gone for good: back to the menu, saying why.
                let lost = s.remote.as_ref().and_then(|r| r.closed.clone());
                let next = s.remote.as_mut().and_then(|r| r.next_battle.take());
                if (leave || lost.is_some())
                    && let Screen::Battle(old) = std::mem::replace(&mut self.screen, Screen::Menu)
                {
                    // Back to the page the battle was started from.
                    self.menu.page = if old.campaign.is_some() {
                        crate::menu::Page::Campaign
                    } else if old.drill.is_some() {
                        crate::menu::Page::Main
                    } else if old.remote.as_ref().is_some_and(|r| r.host.is_some()) {
                        crate::menu::Page::Lan
                    } else if old.remote.is_some() {
                        crate::menu::Page::Online
                    } else {
                        crate::menu::Page::Battle
                    };
                    if !leave && let Some(why) = lost {
                        self.net_error = Some(format!("The battle ended: {why}"));
                    }
                    old.scenery.remove(world);
                    world.remove_texture(old.map_texture);
                } else if let Some(bytes) = next
                    && let Screen::Battle(old) = std::mem::replace(&mut self.screen, Screen::Menu)
                {
                    // The host moved on to the next field: build it and carry on.
                    let mut old = old;
                    let remote = old.remote.take().expect("a networked session");
                    old.scenery.remove(world);
                    world.remove_texture(old.map_texture);
                    self.screen = Screen::Loading(Load::Remote(Box::new(remote), bytes));
                }
                frame
            }
        };
        let mut frame = frame;
        if let Screen::Loading(load) = &self.screen {
            let id = match load {
                Load::Skirmish(config) => Some(config.map),
                Load::Training => Some(MapId::Montgisard),
                Load::Campaign => crate::campaign::BATTLES
                    .get(self.settings.campaign().next)
                    .map(|b| b.map),
                Load::Host => Some(MapId::ALL[self.menu.map]),
                Load::Remote(_, bytes) => crusader_sim::wire::peek(bytes)
                    .ok()
                    .map(|(_, info)| info.map),
            };
            ui.quads.clear();
            frame.instances.clear();
            frame.clouds = None;
            frame.scene = crate::menu::scene(self.time, size);
            if let Some(id) = id {
                self.briefing_picture = Some(crate::lobby::loading(
                    &mut ui,
                    world,
                    &mut self.assets.fonts,
                    id,
                ));
            }
        }
        if self.assets.bindings.editing {
            let mut editor = Ui::new(size, raw.mouse_pos, raw.lmb_pressed);
            if let Some(profile) =
                self.assets
                    .bindings
                    .editor(&mut editor, world, &mut self.assets.fonts, raw)
            {
                self.settings.set_bindings(profile);
            }
            ui = editor;
        } else if ui.open_controls {
            self.assets.bindings.editing = true;
        }
        frame.scene.overlay = ui.quads;
        frame
    }

    pub fn take_cues(&mut self) -> Vec<Cue> {
        match &mut self.screen {
            Screen::Battle(s) => std::mem::take(&mut s.cues),
            Screen::Menu | Screen::Joining(_) | Screen::Loading(_) => Vec::new(),
        }
    }

    pub fn listener(&self) -> Option<(Vec3, Vec3)> {
        match &self.screen {
            Screen::Battle(s) => Some(s.last_cam),
            Screen::Menu | Screen::Joining(_) | Screen::Loading(_) => None,
        }
    }
}

fn dir_from(hint: Vec2, last: AttackDir) -> AttackDir {
    if hint.length() < 3.0 {
        return last;
    }
    if hint.y.abs() > hint.x.abs() * 0.8 {
        if hint.y < 0.0 {
            AttackDir::Overhead
        } else {
            AttackDir::Thrust
        }
    } else if hint.x > 0.0 {
        AttackDir::Right
    } else {
        AttackDir::Left
    }
}

/// Input and simulation for a battle frame; true when the player leaves the battle.
#[allow(clippy::too_many_arguments)]
fn battle_frame(
    s: &mut Session,
    assets: &mut Assets,
    world: &mut World,
    input: &Input,
    dt: f32,
    ui: &mut Ui,
    now: f32,
) -> bool {
    let sensitivity = s.options.sensitivity
        * if matches!(s.battle.player().action, Action::Aim { .. }) {
            s.options.aim_scale as f32 / 100.
        } else {
            1.
        };
    let invert = if s.options.invert_y { -1.0 } else { 1.0 };
    let _ = ui;
    s.frame_dt = dt.min(0.1);
    if input.focus_lost {
        s.paused = true;
        s.swing_hint = Vec2::ZERO;
    }
    if input.hit(KeyCode::Escape) {
        if s.options_open {
            s.options_open = false;
        } else {
            s.paused = !s.paused;
        }
    }
    use crate::bindings::Context;
    let alive = s.battle.player().alive;
    let context = if s.paused || s.autopilot || s.battle.winner.is_some() {
        Context::Inactive
    } else if alive {
        Context::Combat
    } else {
        Context::Deployment
    };
    let keys = &mut assets.bindings;
    keys.tick(input, context, now);
    s.show_scores = keys.held("scores");
    if keys.pressed("skip")
        && let Some(d) = &mut s.drill
    {
        d.skip();
    }
    if context == Context::Combat && keys.pressed("view") {
        s.mode = match s.mode {
            CameraMode::FirstPerson => CameraMode::Shoulder,
            CameraMode::Shoulder | CameraMode::Front => CameraMode::FirstPerson,
        };
    }
    if context == Context::Combat {
        s.yaw -= input.mouse_delta.x * sensitivity;
        s.pitch = (s.pitch - input.mouse_delta.y * sensitivity * invert).clamp(-1.4, 1.4);
    }
    // Direction of blows: recent mouse motion, faded over a tenth of a second.
    s.swing_hint = s.swing_hint * (-dt / 0.12).exp() + input.mouse_delta;
    let mut c = Controls {
        yaw: s.yaw,
        pitch: s.pitch,
        ..Controls::default()
    };
    if context == Context::Combat {
        c.movement = keys.movement();
        c.sprint = keys.held("sprint");
        c.jump = keys.pressed("jump");
        c.attack = keys.held("attack") || keys.pressed("attack");
        c.block = keys.held("guard") || keys.pressed("guard");
        if keys.pressed("attack")
            || keys.pressed("guard")
            || (c.block && s.swing_hint.length() > 6.)
        {
            s.last_dir = dir_from(s.swing_hint, s.last_dir);
        }
        c.attack_dir = Some(s.last_dir);
        c.block_dir = Some(s.last_dir);
        c.kick = keys.pressed("kick");
        // Orders to the men around (Mount & Blade's F1 to F3).
        use crusader_sim::ai::Order;
        for (key, order, shout) in [
            ("follow", Order::FollowMe, "Follow me!"),
            ("hold", Order::Hold(Vec2::ZERO), "Hold this ground!"),
            ("charge", Order::Charge, "Charge!"),
        ] {
            if keys.pressed(key) {
                if let Some(r) = &mut s.remote {
                    r.order(order);
                    s.messages.push(Message {
                        text: shout.to_string(),
                        color: Vec4::new(0.95, 0.9, 0.7, 1.0),
                        t: 0.0,
                    });
                    continue;
                }
                let heard = s.battle.order(order);
                let text = if heard == 0 {
                    format!("{shout}  (no one hears you)")
                } else {
                    format!("{shout}  {heard} men obey")
                };
                s.messages.push(Message {
                    text,
                    color: Vec4::new(0.95, 0.9, 0.7, 1.0),
                    t: 0.0,
                });
                if order == Order::Charge {
                    s.cues.push(Cue::Horn);
                }
            }
        }
        if keys.pressed("engine") {
            if let Some(remote) = &mut s.remote {
                remote.command(crusader_sim::wire::OrderKind::FireEngine);
            } else {
                s.battle.fire_engine(s.battle.player, s.yaw);
            }
        }
        c.switch_weapon = keys.pressed("switch");
    }
    // Keep a soldier's input across the ticks of this frame, but presses only once.
    if s.remote.is_none() && alive && !s.paused && !s.autopilot {
        s.pending.record(c);
    } else {
        s.pending = Presses::default();
    }
    let previous_capacity = s.battle.player().command().capacity;
    // A solo battle waits for the first deployment. Network hosts keep ticking.
    if s.remote.is_none()
        && !alive
        && s.battle.player().deaths == 0
        && !s.autopilot
        && s.drill.is_none()
    {
        s.acc = 0.;
        return !s.paused && crate::hud::input(s, assets, world, input);
    }
    s.acc += dt.min(0.1);
    let mut steps = 0;
    if let Some(r) = &mut s.remote {
        // Over the network: the host ticks the battle; this frame's controls go to it.
        let controls = if s.paused {
            Controls {
                yaw: s.yaw,
                pitch: s.pitch,
                ..Controls::default()
            }
        } else {
            c
        };
        let events = r.frame(&mut s.battle, controls, dt);
        s.battle.events.extend(events);
        handle_events(s, assets, world);
        s.acc = 0.0;
    }
    while s.remote.is_none() && s.acc >= TICK && !s.paused {
        s.acc -= TICK;
        s.battle.player_controls = s.pending.consume(c);
        s.battle.tick();
        steps += 1;
        handle_events(s, assets, world);
        if let Some(d) = &mut s.drill {
            d.update(&mut s.battle, TICK);
            if std::mem::take(&mut d.advanced) {
                s.cues.push(Cue::Captured(true));
            }
        }
        if steps > 6 {
            s.acc = 0.0;
            break;
        }
    }
    if let Some((_, remaining)) = &mut s.guard_feedback {
        *remaining -= dt;
        if *remaining <= 0.0 {
            s.guard_feedback = None;
        }
    }
    if s.paused {
        s.acc = 0.0;
    }
    // Keep the camera's yaw on the body when a brain drives it.
    if s.autopilot && s.battle.player().alive {
        s.yaw = s.battle.player().yaw;
        s.pitch = s.battle.player().pitch;
    }
    s.hit_marker = (s.hit_marker - dt).max(0.0);
    s.hurt_flash = (s.hurt_flash - dt * 1.5).max(0.0);
    for m in &mut s.messages {
        m.t += dt;
    }
    s.messages.retain(|m| m.t < 5.0);
    if !s.battle.player().alive {
        s.death_t += dt;
        // A soldier fighting by his own brain goes back in by himself.
        if s.autopilot && s.death_t > 4.0 && s.battle.winner.is_none() {
            let class = s.class_choice;
            if s.battle.spawn_player(class, s.spawn_choice) {
                s.yaw = s.battle.player().yaw;
                s.pitch = 0.0;
            }
        }
    } else {
        s.death_t = 0.0;
    }
    let command = s.battle.player().command();
    if command.capacity > previous_capacity && s.drill.is_none() && !s.autopilot {
        s.messages.push(Message {
            text: format!(
                "Promoted to {}   ·   Command {} troops within {:.0} m",
                command.title, command.capacity, command.range
            ),
            color: Vec4::new(1., 0.86, 0.55, 1.),
            t: 0.,
        });
    }
    if s.battle.winner.is_some() {
        s.ended_t += dt;
    }
    // The blow coming at the player, for the HUD's warning.
    s.incoming = None;
    let me = s.battle.player();
    if me.alive {
        for o in &s.battle.soldiers {
            if !o.alive || o.team == me.team {
                continue;
            }
            if let Some(dir) = o.action.attacking() {
                let d = me.pos - o.pos;
                if d.length() < o.melee().reach + 1.0
                    && o.forward().dot(d.normalize_or_zero()) > 0.6
                {
                    let k = match o.action {
                        Action::Ready { t, .. } => (t / o.melee().windup).min(1.0) * 0.6,
                        _ => 1.0,
                    };
                    if s.incoming.is_none_or(|(_, strength)| k > strength) {
                        s.incoming = Some((dir, k));
                    }
                }
            }
        }
    }
    let _ = now;
    crate::hud::input(s, assets, world, input)
}

fn handle_events(s: &mut Session, assets: &mut Assets, world: &mut World) {
    let player = s.battle.player;
    let events: Vec<Event> = std::mem::take(&mut s.battle.events);
    for e in events {
        if let Some(d) = &mut s.drill {
            d.observe(&s.battle, &e);
        }
        match e {
            Event::Hit {
                attacker,
                victim,
                pos,
                damage,
                ranged,
                ..
            } => {
                Effects::burst(world, assets.fx.blood, (damage * 0.6) as u32 + 6, pos);
                if attacker == player {
                    s.hit_marker = 0.25;
                    s.hit_kill = !s.battle.soldiers[victim].alive;
                }
                if victim == player {
                    s.hit_from = s.battle.soldiers[attacker].pos - s.battle.player().pos;
                    s.hurt_flash = (s.hurt_flash + damage / 60.0).min(1.0);
                }
                s.cues.push(if ranged {
                    Cue::ArrowFlesh(pos)
                } else {
                    Cue::Flesh(pos, damage)
                });
            }
            Event::Blocked {
                pos,
                shield,
                attacker,
                defender,
                parry,
            } => {
                if defender == player && parry {
                    s.guard_feedback = Some(("Parry · Counter now", 0.85));
                } else if attacker == player {
                    s.guard_feedback = Some((if parry { "Parried" } else { "Blocked" }, 0.55));
                }
                Effects::burst(world, assets.fx.sparks, if shield { 6 } else { 16 }, pos);
                s.cues.push(if shield {
                    Cue::ShieldBlock(pos)
                } else {
                    Cue::SteelBlock(pos)
                });
            }
            Event::Clang { pos, .. } => {
                Effects::burst(world, assets.fx.sparks, 10, pos);
                Effects::burst(world, assets.fx.dust, 3, pos);
                s.cues.push(Cue::Clang(pos));
            }
            Event::Kick { pos, .. } => s.cues.push(Cue::Kick(pos)),
            Event::Shot { pos, bolt, .. } => s.cues.push(if bolt {
                Cue::Crossbow(pos)
            } else {
                Cue::Bow(pos)
            }),
            Event::Swing { pos, heavy, .. } => s.cues.push(Cue::Swing(pos, heavy)),
            Event::MissileStuck {
                pos,
                on_shield,
                soldier,
            } => {
                if soldier.is_none() {
                    Effects::burst(world, assets.fx.dust, 2, pos);
                    s.cues.push(Cue::ArrowGround(pos));
                } else if on_shield {
                    s.cues.push(Cue::ArrowShield(pos));
                }
            }
            Event::Death {
                victim,
                killer,
                pos,
            } => {
                Effects::burst(world, assets.fx.dust, 5, pos + Vec3::Y * 0.2);
                s.cues.push(Cue::Death(pos));
                if victim == player {
                    s.death_t = 0.0;
                    let by = killer
                        .map(|k| s.battle.soldiers[k].name.clone())
                        .unwrap_or_else(|| "the battle".into());
                    s.messages.push(Message {
                        text: format!("Slain by {by}"),
                        color: Vec4::new(0.9, 0.3, 0.25, 1.0),
                        t: 0.0,
                    });
                    s.spawn_choice = s.battle.points.len();
                }
                if killer == Some(player) {
                    let name = s.battle.soldiers[victim].name.clone();
                    s.messages.push(Message {
                        text: format!("You slew {name}"),
                        color: Vec4::new(0.95, 0.85, 0.6, 1.0),
                        t: 0.0,
                    });
                }
            }
            Event::Captured { point, team } => {
                let name = s.battle.points[point].name;
                let me = s.battle.player().team;
                let (text, color) = match team {
                    Some(t) if t == me => (format!("{name} taken"), Vec4::new(0.6, 0.9, 0.55, 1.0)),
                    Some(_) => (
                        format!("{name} lost to the enemy"),
                        Vec4::new(0.95, 0.4, 0.3, 1.0),
                    ),
                    None => (
                        format!("{name} neutralised"),
                        Vec4::new(0.9, 0.85, 0.7, 1.0),
                    ),
                };
                s.messages.push(Message {
                    text,
                    color,
                    t: 0.0,
                });
                s.cues.push(Cue::Captured(team == Some(me)));
            }
            Event::Wave { team } => {
                if team == s.battle.player().team {
                    s.cues.push(Cue::Horn);
                }
            }
            Event::Victory { team } => {
                s.cues.push(Cue::Victory(team == s.battle.player().team));
            }
            Event::ShieldBroken { soldier, pos } => {
                Effects::burst(world, assets.fx.dust, 10, pos);
                Effects::burst(world, assets.fx.sparks, 6, pos);
                s.cues.push(Cue::ShieldBlock(pos));
                s.cues.push(Cue::Clang(pos));
                if soldier == player {
                    s.messages.push(Message {
                        text: "Your shield splinters".into(),
                        color: Vec4::new(0.95, 0.5, 0.3, 1.0),
                        t: 0.0,
                    });
                }
            }
            Event::StoneImpact { pos } => {
                Effects::burst(world, assets.fx.dust, 65, pos + Vec3::Y * 0.4);
                s.cues.push(Cue::ShieldBlock(pos));
            }
            Event::Dismounted { soldier, pos } => {
                Effects::burst(world, assets.fx.dust, 8, pos + Vec3::Y * 0.3);
                s.cues.push(Cue::Death(pos));
                if soldier == player {
                    s.messages.push(Message {
                        text: "Your mount is down".into(),
                        color: Vec4::new(0.95, 0.5, 0.3, 1.0),
                        t: 0.0,
                    });
                }
            }
            Event::Spawn { soldier } if soldier == player => {
                // Look where the soldier faces as he takes the field.
                s.yaw = s.battle.soldiers[soldier].yaw;
                s.pitch = 0.0;
            }
            Event::Jump { .. } | Event::Spawn { .. } => {}
        }
    }
}

/// The camera for this frame: eye and target.
fn camera(s: &mut Session, alpha: f32, now: f32) -> (Vec3, Vec3) {
    if let Some(fixed) = s.fixed_camera {
        return fixed;
    }
    let b = &s.battle;
    let me = b.player();
    if me.alive {
        let input = PoseInput::of(me, alpha);
        let look = Vec3::new(
            -s.yaw.sin() * s.pitch.cos(),
            s.pitch.sin(),
            -s.yaw.cos() * s.pitch.cos(),
        );
        let speed = Vec2::new(me.vel.x, me.vel.z).length();
        let bob = (me.gait * std::f32::consts::TAU * 2.0).sin() * 0.025 * (speed / 4.0).min(1.0);
        let eye = input.pos + Vec3::Y * (EYE_HEIGHT + me.rise() + bob);
        match s.mode {
            CameraMode::FirstPerson => {
                // A blow taken jolts the view.
                let jolt = s.hurt_flash * s.hurt_flash * 0.06;
                let shake = Vec3::new((now * 61.0).sin(), (now * 47.0).cos() * 0.5, 0.0) * jolt;
                let eye = eye + look * 0.08 + shake;
                (eye, eye + look)
            }
            CameraMode::Front => {
                let f = Vec3::new(-s.yaw.sin(), 0.0, -s.yaw.cos());
                let r = Vec3::new(s.yaw.cos(), 0.0, -s.yaw.sin());
                if me.mount.is_some() {
                    let cam = input.pos + f * 3.65 + r * 2.7 + Vec3::Y * 1.95;
                    return (cam, input.pos + Vec3::Y * 1.42);
                }
                let cam = input.pos + f * 3.0 + r * 1.3 + Vec3::Y * 1.75;
                (cam, input.pos + Vec3::Y * 1.1)
            }
            CameraMode::Shoulder => {
                let right = Vec3::new(s.yaw.cos(), 0.0, -s.yaw.sin());
                let (distance, lift) = if me.mount.is_some() {
                    (4.5, 0.72)
                } else {
                    (3.1, 0.38)
                };
                let mut cam = eye - look * distance + right * 0.66 + Vec3::Y * lift;
                let ground = b.terrain.height(cam.x, cam.z) + 0.4;
                cam.y = cam.y.max(ground);
                if let Some(hit) = b.physics.ray(eye, cam - eye) {
                    cam = eye + (cam - eye) * (hit.fraction - 0.05).max(0.1);
                }
                (cam, cam + look)
            }
        }
    } else {
        // Dead: a slow overview turning above the chosen spawn.
        let options = b.spawn_options(me.team);
        let at = options
            .iter()
            .find(|o| o.0 == s.spawn_choice)
            .map(|o| o.1)
            .unwrap_or(options[0].1);
        if s.death_t < 2.5
            && let Some(c) = b
                .corpses
                .iter()
                .rev()
                .find(|c| c.team == me.team && (c.pos - me.pos).length() < 0.5)
        {
            let a = now * 0.3;
            let eye = c.pos + Vec3::new(a.cos() * 3.5, 2.4 + s.death_t * 0.8, a.sin() * 3.5);
            return (eye, c.pos);
        }
        let a = now * 0.05;
        let eye = at + Vec3::new(a.cos() * 45.0, 32.0, a.sin() * 45.0);
        (eye, at + Vec3::Y * 2.0)
    }
}

pub(crate) fn inst(
    mesh: MeshId,
    material: render_engine::world::MaterialId,
    m: Mat4,
    tint: Vec3,
    shadow: bool,
) -> Instance {
    Instance {
        mesh,
        material,
        world_from_local: m,
        skin: None,
        shadow: if shadow {
            ShadowCasting::ALL
        } else {
            ShadowCasting::NONE
        },
        appearance: Appearance { tint, fade: 1.0 },
        previous_world_from_local: None,
    }
}

/// Distance to the sightline between the camera and the player's torso.
/// Dither friendly obstructions only, leaving opponents fully visible.
fn ally_visibility(eye: Vec3, focus: Vec3, feet: Vec3, mounted: bool) -> f32 {
    let line = focus - eye;
    let horizontal = Vec2::new(line.x, line.z);
    let offset = feet - eye;
    let t = (Vec2::new(offset.x, offset.z).dot(horizontal) / horizontal.length_squared().max(0.01))
        .clamp(0., 1.);
    let at = eye + t * line;
    let height = if mounted { 2.6 } else { 1.95 };
    let nearest = feet + Vec3::Y * (at.y - feet.y).clamp(0., height);
    let radius = if mounted { 0.87 } else { 0.53 };
    let clear = ((at.distance(nearest) - radius) / 0.42).clamp(0., 1.);
    clear.max(((t - 0.78) / 0.22).clamp(0., 1.))
}

#[test]
fn camera_clears_the_path_to_the_player() {
    let eye = Vec3::new(0., 2.2, 3.);
    let focus = Vec3::Y * 1.45;
    let between = Vec3::Z * 1.5;
    assert_eq!(ally_visibility(eye, focus, between, false), 0.);
    assert_eq!(
        ally_visibility(eye, focus, between + Vec3::X * 2., true),
        1.
    );
    assert_eq!(ally_visibility(eye, focus, -Vec3::Z, true), 1.);
}

fn build_frame(
    s: &mut Session,
    assets: &mut Assets,
    world: &mut World,
    size: Vec2,
    now: f32,
    ui: &mut Ui,
) -> Frame {
    let alpha = match &s.remote {
        Some(r) => r.alpha(),
        None => (s.acc / TICK).clamp(0.0, 1.0),
    };
    let (eye, target) = camera(s, alpha, now);
    s.last_cam = (eye, (target - eye).normalize_or(Vec3::NEG_Z));
    let b = &s.battle;
    let mut instances = Vec::with_capacity(4096);
    if let Some(stone) = b.stone {
        let scale = if stone.heavy { 1.25 } else { 0.85 };
        instances.push(inst(
            assets.stone,
            assets.mats.rock,
            Mat4::from_scale_rotation_translation(
                Vec3::splat(scale),
                glam::Quat::from_rotation_x(b.time * 4.),
                stone.position(b.time),
            ),
            Vec3::splat(0.55),
            true,
        ));
    }
    let view_dir = (target - eye).normalize_or(Vec3::NEG_Z);
    let frame_dt = s.frame_dt;
    // Keep full detail when a standing soldier spans more than 40 screen pixels.
    let fov_y = (if s.mode == CameraMode::FirstPerson {
        s.options.fov
    } else {
        s.options.fov - 7.0
    })
    .to_radians()
        + b.player()
            .mount
            .map_or(0.0, |m| (m.speed - 5.0).max(0.0) * 0.012);
    let player = b.player();
    let focus = player.prev_pos.lerp(player.pos, alpha) + Vec3::Y * (1.4 + player.rise());
    let fade_ally = |parts: &mut [Instance], i: usize, sol: &Soldier| {
        if i == b.player
            || sol.team != player.team
            || !player.alive
            || s.fixed_camera.is_some()
            || s.mode == CameraMode::FirstPerson
            || sol.pos.distance_squared(eye) > 49.
        {
            return;
        }
        let fade = ally_visibility(
            eye,
            focus,
            sol.prev_pos.lerp(sol.pos, alpha),
            sol.mount.is_some(),
        );
        for part in parts {
            part.appearance.fade *= fade;
        }
    };
    for (i, sol) in b.soldiers.iter().enumerate() {
        if sol.alive
            && sol.class == Class::CamelArcher
            && let Some(m) = sol.mount
        {
            let pos = sol.prev_pos.lerp(sol.pos, alpha);
            if pos.distance_squared(eye) < 220. * 220. {
                let root = Mat4::from_translation(pos)
                    * Mat4::from_rotation_y(m.heading + std::f32::consts::PI);
                let first_part = instances.len();
                assets.camel.draw(
                    &mut instances,
                    assets.mats.cloth,
                    root,
                    m.gait,
                    m.speed,
                    pos.distance_squared(eye) < 1600.,
                );
                fade_ally(&mut instances[first_part..], i, sol);
            }
        }
    }
    for c in b
        .corpses
        .iter()
        .filter(|c| c.horse && c.class == Class::CamelArcher)
    {
        let root = Mat4::from_translation(c.pos + Vec3::Y * 0.43)
            * Mat4::from_rotation_y(c.yaw)
            * Mat4::from_rotation_z(1.56)
            * Mat4::from_translation(-Vec3::Y * 1.3);
        assets
            .camel
            .draw(&mut instances, assets.mats.cloth, root, 0., 0., false);
    }
    let detail_distance = (1.85 * size.y / (80.0 * (fov_y * 0.5).tan())).max(24.0);
    if let Some(troops) = assets.troops.as_mut() {
        // The humanoid soldiers.
        troops.begin_frame();
        for (i, sol) in b.soldiers.iter().enumerate() {
            if !sol.alive {
                continue;
            }
            let first_person = i == b.player && s.mode == CameraMode::FirstPerson;
            let d = sol.pos - eye;
            let dist = d.length();
            if !first_person && ((dist > 8.0 && d.dot(view_dir) < -0.2 * dist) || dist > 220.0) {
                continue;
            }
            let p = PoseInput::of(sol, alpha);
            let (yaw, pitch) = if i == b.player {
                (s.yaw, s.pitch)
            } else {
                (p.yaw, sol.pitch)
            };
            let draw = crate::troops::DrawSoldier {
                distant: dist > detail_distance,
                pos: p.pos,
                yaw,
                pitch,
                vel: sol.vel,
                action: sol.action,
                class: sol.class,
                team: sol.team,
                look: sol.look,
                wield: sol.wield,
                grounded: sol.grounded,
                dead_for: None,
                mount: sol.mount,
                lance_tip: sol.lance_world().map(|(_, tip)| tip + (p.pos - sol.pos)),
                shield: sol.shield_hp > 0.0,
            };
            let first_part = instances.len();
            troops.draw(
                world,
                &mut instances,
                &assets.mats,
                i as u64,
                &draw,
                frame_dt,
                first_person,
                dist < 100.0,
            );
            fade_ally(&mut instances[first_part..], i, sol);
        }
        for c in &b.corpses {
            let dist = (c.pos - eye).length();
            if dist > 90.0 {
                continue;
            }
            let draw = crate::troops::DrawSoldier {
                distant: dist > detail_distance,
                pos: c.pos,
                yaw: c.yaw,
                pitch: 0.0,
                vel: Vec3::ZERO,
                action: Action::Idle,
                class: c.class,
                team: c.team,
                look: c.look,
                wield: Wield::Melee,
                grounded: true,
                dead_for: Some((b.time - c.died_at, c.fall)),
                mount: None,
                lance_tip: None,
                shield: true,
            };
            let key = (1u64 << 40)
                | ((c.died_at * 1000.0) as u64) << 8
                | (c.look as u64 & 0xff)
                | (c.horse as u64) << 39;
            if c.horse {
                if c.class == Class::CamelArcher {
                    continue;
                }
                troops.draw_dead_horse(
                    world,
                    &mut instances,
                    key,
                    c.pos,
                    c.yaw,
                    c.team,
                    b.time - c.died_at,
                    draw.distant,
                );
            } else {
                troops.draw(
                    world,
                    &mut instances,
                    &assets.mats,
                    key,
                    &draw,
                    frame_dt,
                    false,
                    dist < 40.0,
                );
            }
        }
        troops.end_frame();
    }
    let m = &assets.mats;
    for (i, sol) in b.soldiers.iter().enumerate() {
        if assets.troops.is_some() {
            break;
        }
        if !sol.alive {
            continue;
        }
        let first_person = i == b.player && s.mode == CameraMode::FirstPerson;
        let d = sol.pos - eye;
        let dist = d.length();
        // Cheap culling behind the camera (the engine culls too, this saves posing).
        if !first_person && dist > 8.0 && d.dot(view_dir) < -0.2 * dist {
            continue;
        }
        let mut input = PoseInput::of(sol, alpha);
        if sol.class == Class::CamelArcher && sol.mount.is_some() {
            input.pos.y += SEAT_RISE;
        }
        if i == b.player {
            input.yaw = s.yaw;
            input.pitch = s.pitch;
        }
        let pose = figures::pose(&input);
        let detail = if first_person {
            Detail::FirstPerson
        } else if dist > 60.0 {
            Detail::Far
        } else {
            Detail::Full
        };
        let first_part = instances.len();
        figures::emit(
            &mut instances,
            &assets.figures,
            m,
            &pose,
            sol.class,
            sol.team,
            sol.look,
            sol.wield,
            detail,
            dist < 90.0,
        );
        fade_ally(&mut instances[first_part..], i, sol);
    }
    // Blood spreading beneath the fallen.
    for c in b.corpses.iter().filter(|c| !c.horse) {
        if (c.pos - eye).length() > 60.0 {
            continue;
        }
        let spread = ((b.time - c.died_at) / 6.0).clamp(0.05, 1.0).sqrt()
            * (0.55 + (c.look % 5) as f32 * 0.06);
        let n = b.terrain.normal(c.pos.x, c.pos.z);
        let at = c.pos + c.fall * 0.7 + Vec3::Y * 0.03;
        let at = Vec3::new(at.x, b.terrain.height(at.x, at.z) + 0.03, at.z);
        let m = Mat4::from_scale_rotation_translation(
            Vec3::new(spread, 1.0, spread),
            glam::Quat::from_rotation_arc(Vec3::Y, n) * glam::Quat::from_rotation_y(c.look as f32),
            at,
        );
        instances.push(inst(assets.pool, assets.mats.blood, m, Vec3::ONE, false));
    }
    // The fallen.
    for c in b.corpses.iter().filter(|_| assets.troops.is_none()) {
        let d = c.pos - eye;
        if d.length() > 160.0 {
            continue;
        }
        let pose = figures::pose(&PoseInput::corpse(c, b.time));
        figures::emit(
            &mut instances,
            &assets.figures,
            m,
            &pose,
            c.class,
            c.team,
            c.look,
            Wield::Melee,
            if d.length() > 60.0 {
                Detail::Far
            } else {
                Detail::Full
            },
            d.length() < 60.0,
        );
    }
    if let Some(v) = &assets.vegetation {
        v.draw(&b.layout.props, b.spec.biome, eye, view_dir, &mut instances);
    }
    // Missiles in flight and stuck.
    for p in &b.projectiles {
        let dir = p.vel.normalize_or(Vec3::NEG_Z);
        figures::arrow(
            &mut instances,
            &assets.figures,
            m,
            p.pos - dir * 0.8 + p.vel * TICK * alpha,
            dir,
        );
    }
    for st in &b.stuck {
        if (st.pos - eye).length() < 70.0 {
            figures::arrow(
                &mut instances,
                &assets.figures,
                m,
                st.pos - st.dir * 0.62,
                st.dir,
            );
        }
    }
    // Banners of the capture points, painted for who holds them.
    // Three cloth phases shared across the field. The breeze veers without spinning the poles.
    for flag in &mut assets.flags {
        flag.update(world, now);
    }
    for (i, p) in b.points.iter().enumerate() {
        let base = Mat4::from_translation(p.pos);
        instances.push(inst(assets.pole, m.shaft, base, Vec3::ONE, true));
        // The flag hangs lower while it is being taken.
        let height = 5.0 + p.progress.abs() * 1.2;
        let fm = Mat4::from_translation(p.pos + Vec3::new(0.05, height, 0.0))
            * Mat4::from_rotation_y(0.45 + 0.16 * (now * 0.55 + p.pos.x * 0.018).sin());
        // Painted cloth: the cross, the Sultan's green and gold, or plain linen while neutral.
        instances.push(inst(
            assets.flags[i % assets.flags.len()].mesh,
            m.arms.flag_of(p.owner),
            fm,
            Vec3::ONE,
            true,
        ));
    }
    // Besieged cities burn: flames lick over a few roofs and black smoke climbs over the walls.
    let mut fires: Vec<Vec3> = Vec::new();
    if b.spec.settlement == crusader_sim::maps::Settlement::WalledCity {
        for (k, blk) in b.layout.blocks.iter().enumerate() {
            if blk.kind != crusader_sim::layout::BlockKind::House || k % 12 != 4 {
                continue;
            }
            let top = Vec3::new(blk.center.x, blk.top(), blk.center.z);
            fires.push(top);
            let d = (top - eye).length();
            if d < 220.0 {
                // A tongue of flame somewhere over the roof, several a frame.
                let n = (90.0 * frame_dt).ceil() as u32;
                for j in 0..n {
                    let t = now * 7.3 + k as f32 * 1.7 + j as f32 * 2.39;
                    let off = Vec3::new(
                        t.sin() * blk.half.x * 0.6,
                        0.4,
                        (t * 1.37).cos() * blk.half.z * 0.6,
                    );
                    Effects::burst(world, assets.fx.fire, 2, top + off);
                }
            }
            if d < 700.0 && ((now * 3.0 + k as f32 * 0.31) % 1.0) < frame_dt * 3.0 {
                Effects::burst(world, assets.fx.plume, 3, top + Vec3::Y * 1.5);
            }
        }
    }
    // Dust thrown up by galloping horses.
    for (i, sol) in b.soldiers.iter().enumerate() {
        if let (true, Some(m)) = (sol.alive, sol.mount)
            && m.speed > 4.0
            && (sol.pos - eye).length() < 80.0
            && ((now * 5.0 + i as f32 * 0.37) % 1.0) < frame_dt * 5.0
        {
            Effects::burst(world, assets.fx.dust, 2, sol.pos + Vec3::Y * 0.15);
            if (sol.pos - eye).length() < 30.0 {
                s.cues.push(Cue::Hoof(sol.pos));
            }
        }
    }
    // Light: the map's sun and sky; braziers burn in the camps.
    let spec = &b.spec;
    let lighting = lighting_for(spec.lighting, b.hour, b.time);
    // Keep twilight light at the horizon while the eye adapts. Exposure is
    // logarithmic, so a linear fade in lux would wash out the last minute.
    let dusk = ((11.6 - lighting.ev100) / (11.6 - 1.2)).clamp(0., 1.);
    let night = dusk >= 1.;
    let sunlight = (1. - dusk) * (-10.4 * dusk).exp2();
    let sun_dir = maps::sun_direction(&Lighting {
        sun_elevation: lighting.sun_elevation.max(2.),
        ..lighting
    });
    if !night {
        let mut clouds = assets.sky.instance(eye, lighting.sun_elevation, now);
        clouds.appearance.fade = 1. - dusk;
        instances.push(clouds);
    }
    let mut point_lights = Vec::new();
    if dusk > 0. {
        // By night the banners are lit by braziers.
        for p in &b.points {
            if (p.pos - eye).length() < 90.0 {
                let flicker = 1.0 + 0.12 * (now * 11.0 + p.pos.x).sin();
                point_lights.push(PointLight {
                    position: p.pos + Vec3::new(1.5, 2.2, 1.5),
                    color: Vec3::new(1.0, 0.55, 0.22),
                    intensity: 22000.0 * flicker * dusk,
                    range: 24.0,
                    radius: 0.3,
                    shadows: None,
                });
            }
        }
    }
    for f in &fires {
        if (*f - eye).length() < 90.0 && point_lights.len() < 6 {
            let flicker = 1.0 + 0.25 * (now * 9.0 + f.x).sin() * (now * 5.1 + f.z).sin();
            point_lights.push(PointLight {
                position: *f + Vec3::Y * 1.2,
                color: Vec3::new(1.0, 0.45, 0.12),
                intensity: 60000.0 * flicker,
                range: 22.0,
                radius: 0.5,
                shadows: None,
            });
        }
    }
    for prop in b
        .layout
        .props
        .iter()
        .filter(|p| p.kind == crusader_sim::layout::PropKind::Brazier)
    {
        if (prop.pos - eye).length() < 60.0 && point_lights.len() < 8 {
            let flicker =
                1.0 + 0.15 * (now * 13.0 + prop.pos.x).sin() * (now * 7.3 + prop.pos.z).sin();
            point_lights.push(PointLight {
                position: prop.pos + Vec3::Y * 1.5,
                color: Vec3::new(1.0, 0.55, 0.2),
                intensity: 9000.0 * flicker,
                range: 14.0,
                radius: 0.2,
                shadows: None,
            });
        }
        // Smoke from the coals, a puff now and then.
        if (prop.pos - eye).length() < 120.0
            && ((now * 3.0 + prop.pos.x * 0.37) % 1.0) < frame_dt * 3.0
        {
            Effects::burst(world, assets.fx.smoke, 1, prop.pos + Vec3::Y * 1.4);
        }
    }
    let haze = lighting.haze;
    let fog_color = fog_color_for(spec.biome, lighting.sun_elevation);
    let scene = Scene {
        camera: Camera {
            eye,
            target,
            fov_y,
            near: 0.05,
            ev100: lighting.ev100
                + std::env::var("CRUSADER_EV")
                    .ok()
                    .and_then(|v| v.parse::<f32>().ok())
                    .unwrap_or(0.0),
            shadow_filter: ShadowFilter::Gaussian,
            tonemapping: match std::env::var("CRUSADER_TONEMAP").as_deref() {
                Ok("agx") => Tonemapping::AgX,
                Ok("aces") => Tonemapping::AcesFitted,
                _ => Tonemapping::TonyMcMapface,
            },
        },
        clear_color: fog_color.truncate(),
        sun: (!night).then_some(Sun {
            direction: -sun_dir,
            color: Vec3::new(1.0, 0.69, 0.39).lerp(
                Vec3::new(1., 0.96, 0.90),
                (lighting.sun_elevation / 35.0).clamp(0.0, 1.0),
            ),
            illuminance: RAW_SUNLIGHT * sunlight,
            shadows: Some(SunShadows {
                max_distance: s.options.quality.shadow_distance(),
                first_cascade_far_bound: 12.0,
                ..SunShadows::DEFAULT
            }),
        }),
        moon: (dusk > 0.).then(|| Moon {
            direction: -Vec3::new(-0.4, 0.75, 0.5).normalize(),
            color: Vec3::new(0.75, 0.8, 1.0),
            // Leave enough fill to read a guard beyond the banner fires.
            illuminance: 1.6 * dusk,
        }),
        sky: Some(Sky {
            ground_albedo: Vec3::new(0.23, 0.19, 0.14),
            environment_intensity: Some(if night { 1. } else { 1.09 }),
            ..Default::default()
        }),
        point_lights,
        spot_lights: Vec::new(),
        shadow_maps: ShadowMapSizes::default(),
        ambient: Ambient {
            color: Vec3::ONE,
            brightness: 0.0,
        },
        environment: None,
        fog: std::env::var_os("CRUSADER_NOFOG").is_none().then_some(Fog {
            color: fog_color,
            directional_light_color: Vec4::new(1.0, 0.85, 0.6, 0.6) * (1. - dusk),
            directional_light_exponent: 12.0,
            falloff: FogFalloff::from_visibility(haze * 1.65),
        }),
        overlay: Vec::new(),
        time: now,
    };
    if !s.hide_hud {
        crate::hud::draw(s, assets, world, ui, size, &scene.camera);
    }
    let clouds = match s.battle.spec.biome {
        crusader_sim::maps::Biome::Green => Some(0.5),
        crusader_sim::maps::Biome::Coastal => Some(0.35),
        crusader_sim::maps::Biome::Arid => Some(0.2),
        crusader_sim::maps::Biome::Desert => None,
    }
    .map(|coverage| render_engine::cloud_shadows::CloudShadows {
        coverage,
        ..Default::default()
    });
    Frame {
        scene,
        instances,
        clouds,
    }
}

/// A battle ready to play: the simulation, its scenery in the world and its map.
fn make_session(
    world: &mut World,
    assets: &Assets,
    config: BattleConfig,
    autopilot: bool,
    class: Option<Class>,
) -> Session {
    let mut battle = Battle::new(config);
    battle.autopilot = autopilot;
    let veg = &assets.vegetation;
    let skip = |k| veg.as_ref().is_some_and(|v| v.draws(k));
    let scenery = Scenery::build(
        world,
        &assets.mats,
        &battle.terrain,
        &battle.layout,
        &skip,
        assets.houses.as_ref(),
    );
    let map_texture = crate::hud::map_texture(world, &battle);
    let player_class = battle.player_class;
    let yaw = {
        let b = battle.spec.bases[team_index(config.player_team)];
        (b.x).atan2(b.y)
    };
    let mut session = Session {
        battle,
        scenery,
        acc: 0.0,
        yaw,
        pitch: 0.0,
        mode: CameraMode::FirstPerson,
        swing_hint: Vec2::ZERO,
        last_dir: AttackDir::Right,
        messages: Vec::new(),
        hit_marker: 0.0,
        hit_kill: false,
        hurt_flash: 0.0,
        hit_from: Vec3::ZERO,
        guard_feedback: None,
        pending: Presses::default(),
        paused: false,
        show_scores: false,
        spawn_choice: 0,
        class_choice: player_class,
        death_t: 10.0,
        map_texture,
        cues: Vec::new(),
        autopilot,
        ended_t: 0.0,
        incoming: None,
        last_cam: (Vec3::ZERO, Vec3::NEG_Z),
        leave_requested: false,
        frame_dt: 1.0 / 60.0,
        fixed_camera: None,
        hide_hud: false,
        options: crate::settings::Settings::open(None).options(),
        drill: None,
        campaign: None,
        options_open: false,
        fps: 60.0,
        recorded: false,
        remote: None,
    };
    session.spawn_choice = session.battle.points.len();
    if autopilot {
        let class = class.unwrap_or(session.class_choice);
        session.battle.spawn_player(class, session.spawn_choice);
    }
    session
}

/// A pool of blood: an irregular disc lying flat, its alpha fading toward the rim.
fn blood_pool() -> render_engine::mesh::MeshData {
    let mut b = crate::mesh::Builder::new();
    let center = b.vertex(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::Y,
        Vec2::splat(0.5),
        Vec4::new(1.0, 1.0, 1.0, 0.92),
    );
    let n = 18;
    let first = b.positions.len() as u32;
    for k in 0..n {
        let a = k as f32 / n as f32 * std::f32::consts::TAU;
        let r = 1.0 + 0.25 * (a * 3.0).sin() + 0.15 * (a * 7.0 + 1.3).sin();
        b.vertex(
            Vec3::new(a.cos() * r, 0.0, a.sin() * r),
            Vec3::Y,
            Vec2::ZERO,
            Vec4::new(1.0, 1.0, 1.0, 0.0),
        );
    }
    for k in 0..n as u32 {
        b.tri(center, first + (k + 1) % n as u32, first + k);
    }
    b.build()
}

/// The haze's colour over `biome` with the sun at `sun_elevation` degrees. Fog is blended in
/// after exposure, so it must darken with the light itself: by day it is the biome's dust or
/// sea air, at sunrise and sunset it warms and dims, and by night it is a dark moonlit blue.
pub fn fog_color_for(biome: crusader_sim::maps::Biome, sun_elevation: f32) -> Vec4 {
    let day = match biome {
        crusader_sim::maps::Biome::Green => Vec3::new(0.37, 0.48, 0.61),
        crusader_sim::maps::Biome::Coastal => Vec3::new(0.42, 0.54, 0.67),
        _ => Vec3::new(0.55, 0.53, 0.52),
    };
    let golden = Vec3::new(0.62, 0.44, 0.3);
    let night = Vec3::new(0.012, 0.017, 0.032);
    let c = if sun_elevation >= 15.0 {
        day
    } else if sun_elevation >= 2.0 {
        golden.lerp(day, (sun_elevation - 2.0) / 13.0)
    } else if sun_elevation >= -8.0 {
        night.lerp(golden * 0.6, (sun_elevation + 8.0) / 10.0)
    } else {
        night
    };
    c.extend(1.0)
}

/// What a finished battle leaves behind: the campaign's progress, the training done.
fn record(settings: &mut crate::settings::Settings, s: &Session) {
    if let Some(d) = &s.drill
        && d.done()
    {
        settings.set_trained();
    }
    if let (Some(index), Some(winner)) = (s.campaign, s.battle.winner) {
        let c = settings.campaign();
        if c.next == index {
            let me = s.battle.player();
            let won = winner == me.team;
            settings.set_campaign(crate::campaign::after_battle(c, won, me.kills, me.deaths));
        }
    }
}

/// Deploys the player as `class` at spawn option `choice`: at once in a local battle, by asking
/// the host over the network.
pub fn request_spawn(s: &mut Session, class: Class, choice: usize) {
    if let Some(r) = &mut s.remote {
        r.request_spawn(class, choice);
        s.cues.push(Cue::Click);
        return;
    }
    if s.battle.spawn_player(class, choice) {
        s.yaw = s.battle.player().yaw;
        s.pitch = 0.0;
        s.cues.push(Cue::Click);
    }
}

#[test]
fn short_frames_keep_presses_until_one_tick_consumes_them() {
    let mut pending = Presses::default();
    pending.record(Controls {
        jump: true,
        attack: true,
        block: true,
        kick: true,
        ..Controls::default()
    });
    pending.record(Controls {
        switch_weapon: true,
        ..Controls::default()
    });
    let held = Controls {
        sprint: true,
        ..Controls::default()
    };
    let first = pending.consume(held);
    assert!(first.jump && first.attack && first.block);
    assert!(first.kick && first.switch_weapon && first.sprint);
    let next = pending.consume(held);
    assert!(!next.jump && !next.attack && !next.block);
    assert!(!next.kick && !next.switch_weapon && next.sprint);
}

#[test]
fn cycle_repeats_and_fixed_hours_ignore_elapsed_time() {
    for map in [MapId::Hattin, MapId::Acre] {
        let own = maps::spec(map).lighting;
        for (minute, preset) in [
            (0., Hour::Dawn),
            (7., Hour::Noon),
            (14., Hour::Dusk),
            (18., Hour::Night),
            (22., Hour::Dawn),
        ] {
            let at = lighting_for(own, Hour::Cycle, minute * 60.);
            let fixed = lighting_for(own, preset, 0.);
            assert!((at.sun_elevation - fixed.sun_elevation).abs() < 0.001);
            assert!((at.ev100 - fixed.ev100).abs() < 0.001);
            assert_eq!(fixed.ev100, lighting_for(own, preset, 999.).ev100);
        }
        let morning = lighting_for(own, Hour::Cycle, 180.);
        assert!((7.0..66.0).contains(&morning.sun_elevation));
    }
}
