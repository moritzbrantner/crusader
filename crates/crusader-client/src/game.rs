//! The game around its battles: which screen is up (the menu over a live battle, loading, joining,
//! a battle), what the menu's choices start, and what is kept when a battle ends.

use glam::{Vec2, Vec3, Vec4};
use render_engine::world::World;

use crusader_sim::battle::team_index;
use crusader_sim::maps::MapId;
use crusader_sim::soldier::Class;
use crusader_sim::{BattleConfig, Team};

use crate::assets::Assets;
use crate::daylight::HOURS;
use crate::environment::ENVIRONMENT;
use crate::input::Input;
use crate::session::{Message, Session, battle_frame, make_session, record};
use crate::sound::Cue;
use crate::ui::Ui;
use crate::view::{Frame, build_frame};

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
        use crusader_server::query::GAME_PORT;
        use crusader_server::serve::{Identity, LocalServer, ServerConfig};
        let first = MapId::ALL[self.menu.map];
        let mut maps = vec![first];
        maps.extend(MapId::ALL.iter().copied().filter(|m| *m != first));
        let dir = ENVIRONMENT
            .home
            .clone()
            .unwrap_or_else(std::env::temp_dir)
            .join("lan-host");
        let name = self.settings.name();
        let mut last_error = String::new();
        // The usual port, else a few others (another game may hold it).
        for port in [0, 10, 20, 30].map(|n| GAME_PORT + n) {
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
        session.class_choice = crusader_sim::soldier::classes(me.role.team)[0];
        session.spawn_choice = session.battle.points.len();
        let spec = &session.battle.spec;
        session.messages.push(Message {
            text: format!(
                "{}, {}: {} for the {}",
                spec.name,
                spec.date,
                remote.address,
                me.role.team.name()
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
            s.yaw = s.battle.player().motion.yaw;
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
                    full_assets: self.assets.vegetation.is_some() && self.assets.houses.is_some(),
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
                self.capture_mouse = s.battle.player().vitals.alive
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
