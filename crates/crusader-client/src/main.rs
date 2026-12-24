//! Crusader: first-person battles of the crusades, on the owner's physics-engine,
//! render-engine, asset-tooling surfaces and sounds, and rust-kernels' procedural noise.
//!
//! `crusader` opens the game. `crusader --screenshot out.png [--map acre] [--seconds 40]
//! [--team saracens] [--size 48] [--view first|shoulder|overview]` renders a battle headless
//! after that many seconds of fighting, the player's soldier fighting by its own brain.

#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

// The engine's own wgpu: one version, whatever it moves to.
use render_engine::wgpu;

mod atmosphere;
mod bindings;
mod camel;
mod campaign;
mod content;
mod display;
mod figures;
mod fx;
mod game;
mod heraldry;
mod houses;
mod hud;
mod lobby;
mod menu;
mod mesh;
mod net;
mod packed;
mod props;
mod rigged;
mod scenery;
mod settings;
mod sound;
mod textile;
mod textures;
mod training;
mod ui;
mod vegetation;

use std::sync::Arc;

use glam::Vec2;
use render_engine::world::World;
use winit::application::ApplicationHandler;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{CursorGrabMode, Window, WindowId};

use crusader_sim::maps::MapId;
use crusader_sim::{BattleConfig, Team};

use game::{CameraMode, Game, Input, Screen};

struct Args {
    screenshot: Option<String>,
    map: MapId,
    seconds: f32,
    team: Team,
    size: usize,
    view: String,
    width: u32,
    height: u32,
    shots: usize,
    demo: bool,
    bench: usize,
    quality: settings::Quality,
    pose: String,
    class: Option<crusader_sim::soldier::Class>,
    hour: usize,
    cycle_at: Option<f32>,
    /// The menu page a `--view menu` capture shows.
    page: menu::Page,
    controls: bool,
    /// A campaign in progress for captures: the next battle's index.
    campaign: Option<usize>,
}

fn parse() -> Args {
    let mut a = Args {
        screenshot: None,
        map: MapId::Hattin,
        seconds: 30.0,
        team: Team::Crusaders,
        size: 48,
        view: "first".into(),
        width: 1600,
        height: 900,
        shots: 1,
        demo: false,
        bench: 0,
        quality: settings::Quality::Medium,
        pose: "idle".into(),
        class: None,
        hour: 0,
        cycle_at: None,
        page: menu::Page::Main,
        controls: false,
        campaign: None,
    };
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        let next = args.get(i + 1).cloned().unwrap_or_default();
        match args[i].as_str() {
            "--screenshot" => a.screenshot = Some(next),
            "--map" => a.map = MapId::named(&next).unwrap_or(MapId::Hattin),
            "--seconds" => a.seconds = next.parse().unwrap_or(30.0),
            "--team" => {
                a.team = if next == "saracens" {
                    Team::Saracens
                } else {
                    Team::Crusaders
                }
            }
            "--size" => a.size = next.parse().unwrap_or(48),
            "--view" => a.view = next,
            "--width" => a.width = next.parse().unwrap_or(1600),
            "--height" => a.height = next.parse().unwrap_or(900),
            "--shots" => a.shots = next.parse().unwrap_or(1),
            "--quality" => {
                a.quality = match next.as_str() {
                    "low" => settings::Quality::Low,
                    "high" => settings::Quality::High,
                    _ => settings::Quality::Medium,
                }
            }
            "--bench" => a.bench = next.parse().unwrap_or(0),
            "--pose" => a.pose = next,
            "--campaign" => a.campaign = next.parse().ok(),
            "--page" => {
                a.controls = next == "controls";
                a.page = match next.as_str() {
                    "battle" => menu::Page::Battle,
                    "campaign" => menu::Page::Campaign,
                    "options" | "controls" => menu::Page::Options,
                    "lan" => menu::Page::Lan,
                    "online" => menu::Page::Online,
                    _ => menu::Page::Main,
                }
            }
            "--cycle-at" => {
                a.cycle_at = next
                    .parse::<f32>()
                    .ok()
                    .filter(|v| v.is_finite() && *v >= 0.)
            }
            "--hour" => {
                a.hour = crusader_sim::maps::Hour::named(&next)
                    .unwrap_or(crusader_sim::maps::Hour::Own) as usize
            }
            "--class" => {
                use crusader_sim::soldier::Class::*;
                a.class = match next.as_str() {
                    "knight" => Some(Knight),
                    "sergeant" => Some(Sergeant),
                    "crossbowman" => Some(Crossbowman),
                    "hospitaller" => Some(Hospitaller),
                    "templar" => Some(Templar),
                    "mamluk" => Some(Mamluk),
                    "spearman" => Some(Spearman),
                    "archer" => Some(Archer),
                    "ghulam" => Some(Ghulam),
                    "horsearcher" => Some(HorseArcher),
                    "camel" => Some(CamelArcher),
                    _ => None,
                }
            }
            "--demo" => {
                a.demo = true;
                i += 1;
                continue;
            }
            _ => {
                i += 1;
                continue;
            }
        }
        i += 2;
    }
    a
}

fn main() {
    install_crash_log();
    let args = parse();
    if std::env::args().any(|a| a == "--sound-check") {
        let errors = sound::Sound::new().check();
        println!("sound check: {} problems", errors.len());
        for e in errors {
            println!("  {e}");
        }
        return;
    }
    if let Some(path) = &args.screenshot {
        headless(&args, path);
        return;
    }
    let event_loop = EventLoop::new().expect("an event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let demo = args.demo.then_some(BattleConfig {
        map: args.map,
        army_size: args.size,
        player_team: args.team,
        difficulty: 0.5,
        seed: 5,
    });
    let mut app = App {
        state: None,
        input: Input::default(),
        last: web_time::Instant::now(),
        captured: false,
        demo,
        frames: 0,
        fps_t: 0.0,
        last_raw: web_time::Instant::now(),
    };
    event_loop.run_app(&mut app).expect("the event loop runs");
}

/// Renders a battle offscreen: the player's soldier fights by its own brain.
fn headless(args: &Args, path: &str) {
    let gpu = render_engine::headless::Headless::new().expect("a GPU for headless rendering");
    let mut world = World::new(gpu.renderer());
    let mut viewport =
        render_engine::renderer::Viewport::new(gpu.renderer(), args.width, args.height);
    viewport.set_wind(Some(render_engine::wind::Wind::default()));
    display::configure(&mut viewport, gpu.renderer(), args.quality);
    let t0 = std::time::Instant::now();
    // Captures use the default options, not the player's.
    let mut game = Game::with_settings(&mut world, settings::Settings::open(None));
    game.options.quality = args.quality;
    eprintln!("assets loaded in {:.2}s", t0.elapsed().as_secs_f32());
    let size = Vec2::new(args.width as f32, args.height as f32);
    if let Some(next) = args.campaign {
        game.settings.set_campaign(settings::Campaign {
            team: Some(args.team),
            next,
            kills: 37,
            deaths: 4,
        });
    }
    if args.view == "lan" {
        // Host a battle on this machine, join it through the network like any player, deploy.
        game.menu.map = MapId::ALL.iter().position(|m| *m == args.map).unwrap_or(0);
        game.menu.size = 0;
        game.host_lan();
        let input = Input::default();
        let mut frame = game.frame(&mut world, &input, 1.0 / 30.0, size);
        for _ in 0..(args.seconds * 30.0) as usize {
            frame = game.frame(&mut world, &input, 1.0 / 30.0, size);
            step_fx(&gpu, &mut world, 1.0 / 30.0);
            let _ = game.take_cues();
            if let Screen::Battle(s) = &mut game.screen {
                s.mode = CameraMode::Shoulder;
                if !s.battle.player().vitals.alive {
                    let (class, choice) = (s.class_choice, s.spawn_choice);
                    game::request_spawn(s, class, choice);
                }
            }
            // Pace the frames like a window would, so the host's ticks keep up.
            std::thread::sleep(std::time::Duration::from_millis(33));
        }
        match &game.screen {
            Screen::Battle(s) => eprintln!(
                "lan: joined as soldier {} ({}), alive {}, {} people",
                s.battle.player,
                s.battle.player().persona.name,
                s.battle.player().vitals.alive,
                s.battle
                    .soldiers
                    .iter()
                    .filter(|o| o.role.is_player)
                    .count()
            ),
            _ => eprintln!("lan: not in a battle: {:?}", game.net_error),
        }
        viewport.set_cloud_shadows(frame.clouds);
        let image = gpu
            .render(&mut viewport, &world, &frame.scene, &frame.instances)
            .expect("render");
        save(path, image.width, image.height, &image.rgba);
        return;
    }
    if args.view == "training" {
        // The training ground with the player's own brain at the controls.
        game.menu.team = args.team;
        game.start_training(&mut world);
        if let Screen::Battle(s) = &mut game.screen {
            s.mode = CameraMode::Shoulder;
            s.autopilot = true;
            s.battle.autopilot = true;
        }
        let input = Input::default();
        let mut frame = game.frame(&mut world, &input, 1.0 / 30.0, size);
        for _ in 0..(args.seconds * 30.0) as usize {
            frame = game.frame(&mut world, &input, 1.0 / 30.0, size);
            step_fx(&gpu, &mut world, 1.0 / 30.0);
        }
        if let Screen::Battle(s) = &game.screen
            && let Some(d) = &s.drill
        {
            eprintln!(
                "training: {:?}, struck {:?}, blocks {}",
                d.lesson, d.struck, d.blocks
            );
        }
        viewport.set_cloud_shadows(frame.clouds);
        let image = gpu
            .render(&mut viewport, &world, &frame.scene, &frame.instances)
            .expect("render");
        save(path, image.width, image.height, &image.rgba);
        return;
    }
    if matches!(args.view.as_str(), "loading" | "lobby" | "menu") {
        game.menu.map = MapId::ALL
            .iter()
            .position(|m| *m == args.map)
            .unwrap_or_default();
    }
    if matches!(args.view.as_str(), "loading" | "lobby") {
        use winit::keyboard::KeyCode;
        game.backdrop_enabled = false;
        game.menu.team = args.team;
        game.menu.page = menu::Page::Battle;
        let mut input = Input::default();
        input.pressed.push(KeyCode::Enter);
        let mut frame = game.frame(&mut world, &input, 1. / 60., size);
        assert!(matches!(game.screen, Screen::Loading(_)));
        if args.view == "lobby" {
            input.end_frame();
            if let Some(class) = args.class {
                let roster = crusader_sim::soldier::classes(args.team);
                if let Some(index) = roster.iter().position(|c| *c == class) {
                    input.pressed.push(hud::CLASS_KEYS[index]);
                }
            }
            frame = game.frame(&mut world, &input, 1. / 60., size);
            let Screen::Battle(session) = &game.screen else {
                panic!("lobby did not open")
            };
            assert_eq!(session.battle.time, 0.);
        }
        let image = gpu
            .render(&mut viewport, &world, &frame.scene, &frame.instances)
            .expect("render");
        save(path, image.width, image.height, &image.rgba);
        return;
    }
    if args.view == "menu" {
        game.menu.page = args.page;
        game.assets.bindings.editing = args.controls;
        if let Ok(servers) = std::env::var("CRUSADER_SERVERS") {
            let list: Vec<String> = servers.split(',').map(str::to_string).collect();
            game.settings.set_servers(&list);
        }
        let input = Input::default();
        let mut frame = game.frame(&mut world, &input, 1.0 / 30.0, size);
        for _ in 0..(args.seconds * 30.0) as usize {
            frame = game.frame(&mut world, &input, 1.0 / 30.0, size);
            // The network pages wait on real answers.
            if matches!(args.page, menu::Page::Lan | menu::Page::Online) {
                std::thread::sleep(std::time::Duration::from_millis(33));
            }
        }
        viewport.set_cloud_shadows(frame.clouds);
        let image = gpu
            .render(&mut viewport, &world, &frame.scene, &frame.instances)
            .expect("render");
        save(path, image.width, image.height, &image.rgba);
        return;
    }
    let t1 = std::time::Instant::now();
    game.start_class = args.class;
    game.menu.hour = args.hour;
    game.start_battle(
        &mut world,
        BattleConfig {
            map: args.map,
            army_size: args.size,
            player_team: args.team,
            difficulty: 0.5,
            seed: 11,
        },
        args.view != "scripted",
    );
    eprintln!("battle built in {:.2}s", t1.elapsed().as_secs_f32());
    if let Screen::Battle(s) = &mut game.screen {
        // Inspect lighting at a chosen minute without fast-forwarding combat.
        if let Some(minute) = args.cycle_at {
            use crusader_sim::maps::Hour;
            s.battle.spec.lighting =
                game::lighting_for(s.battle.spec.lighting, Hour::Cycle, minute * 60.);
            s.battle.hour = Hour::Own;
        }
        s.mode = match args.view.as_str() {
            "shoulder" => CameraMode::Shoulder,
            "front" => CameraMode::Front,
            _ => CameraMode::FirstPerson,
        };
        if args.view == "scripted" {
            let _ = s;
            scripted(&mut game, &mut world, &gpu, &mut viewport, size, args, path);
            return;
        }
        if args.view == "duel" || args.view == "duel-first" {
            duel(s);
            if args.view == "duel-first" {
                s.battle.player = 1;
                s.fixed_camera = None;
                s.mode = CameraMode::FirstPerson;
            }
            let shots = args.shots.max(1);
            for k in 0..(args.seconds * 60.0) as usize {
                let frame = game.frame(&mut world, &Input::default(), 1.0 / 60.0, size);
                step_fx(&gpu, &mut world, 1.0 / 60.0);
                let every = ((args.seconds * 60.0) as usize / shots).max(1);
                if (k + 1) % every == 0 {
                    let image = gpu
                        .render(&mut viewport, &world, &frame.scene, &frame.instances)
                        .expect("render");
                    save(
                        &path.replace(".png", &format!("-{}.png", (k + 1) / every)),
                        image.width,
                        image.height,
                        &image.rgba,
                    );
                }
            }
            return;
        }
        if args.view == "vista" {
            let field = &s.battle.spec;
            let at = field.settlement_at;
            let offset = match field.settlement {
                crusader_sim::maps::Settlement::Castle => glam::Vec3::new(-56., 23., 83.),
                crusader_sim::maps::Settlement::WalledCity => glam::Vec3::new(95., 28., 79.),
                _ => glam::Vec3::new(41., 14., 36.),
            };
            let focus = glam::Vec3::new(at.x, s.battle.terrain.height(at.x, at.y) + 3., at.y);
            let mut eye = focus + offset;
            eye.y = eye.y.max(s.battle.terrain.height(eye.x, eye.z) + 12.);
            s.fixed_camera = Some((eye, focus - glam::Vec3::Y * offset.length() * 0.13));
            s.hide_hud = true;
        }
        if args.view == "sea" {
            let at = s.battle.points[1].pos;
            s.fixed_camera = Some((
                at + glam::Vec3::new(-30.0, 4.0, 0.0),
                at + glam::Vec3::new(-140.0, -2.0, 20.0),
            ));
            s.hide_hud = true;
        }
        if args.view == "fire" {
            // A burning house of a besieged city, seen from the street.
            if let Some(b) = s
                .battle
                .layout
                .blocks
                .iter()
                .enumerate()
                .filter(|(k, b)| b.kind == crusader_sim::layout::BlockKind::House && k % 12 == 4)
                .map(|(_, b)| b)
                .nth(1)
            {
                let at = glam::Vec3::new(b.center.x, b.top(), b.center.z);
                let from = at + glam::Vec3::new(36.0, 0.0, 30.0);
                let ground = s.battle.terrain.height(from.x, from.z);
                s.fixed_camera = Some((
                    glam::Vec3::new(from.x, ground.max(at.y) + 10.0, from.z),
                    at + glam::Vec3::Y * 4.0,
                ));
                s.hide_hud = true;
            }
        }
        if args.view == "lineup" {
            lineup(s, &args.pose, args.class);
            let mut frame = game.frame(&mut world, &Input::default(), 1.0 / 60.0, size);
            for _ in 0..90 {
                frame = game.frame(&mut world, &Input::default(), 1.0 / 60.0, size);
            }
            viewport.set_cloud_shadows(frame.clouds);
            let image = gpu
                .render(&mut viewport, &world, &frame.scene, &frame.instances)
                .expect("render");
            save(path, image.width, image.height, &image.rgba);
            return;
        }
    }
    let mut input = Input::default();
    let dt = 1.0 / 30.0;
    let frames = (args.seconds / dt) as usize;
    let shot_every = (frames / args.shots.max(1)).max(1);
    if args.bench > 0 {
        bench(
            &gpu,
            &mut viewport,
            &mut world,
            &mut game,
            args,
            size,
            frames,
        );
        return;
    }
    let t2 = std::time::Instant::now();
    for f in 1..=frames {
        if args.view == "map"
            && f == frames
            && let Screen::Battle(s) = &mut game.screen
        {
            s.autopilot = false;
            s.battle.autopilot = false;
            input
                .edges
                .push((bindings::key(winit::keyboard::KeyCode::KeyM), true));
        }
        let frame = game.frame(&mut world, &input, dt, size);
        step_fx(&gpu, &mut world, dt);
        let _ = game.take_cues();
        if f % shot_every == 0 || f == frames {
            viewport.set_cloud_shadows(frame.clouds);
            let image = gpu
                .render(&mut viewport, &world, &frame.scene, &frame.instances)
                .expect("render");
            let out = if args.shots > 1 {
                path.replace(".png", &format!("-{}.png", f / shot_every))
            } else {
                path.to_string()
            };
            save(&out, image.width, image.height, &image.rgba);
            eprintln!(
                "{out} at {:.1}s ({} instances)",
                f as f32 * dt,
                frame.instances.len()
            );
            if args.shots <= 1 {
                break;
            }
        }
    }
    eprintln!("simulated in {:.2}s", t2.elapsed().as_secs_f32());
}

/// Advances the world's GPU particles by `dt`, as the windowed renderer does every frame, so
/// offscreen captures show the smoke, dust and blood that built up over the simulated seconds.
fn step_fx(gpu: &render_engine::headless::Headless, world: &mut World, dt: f32) {
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    world.step_particles(&mut encoder, dt, None);
    gpu.queue.submit([encoder.finish()]);
}

fn save(path: &str, w: u32, h: u32, rgba: &[u8]) {
    let file = std::fs::File::create(path).expect("create screenshot");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .expect("png header")
        .write_image_data(rgba)
        .expect("png data");
}

struct Running {
    display: display::Display,
    world: World,
    game: Game,
    sound: sound::Sound,
}

struct App {
    state: Option<Running>,
    input: Input,
    last: web_time::Instant,
    captured: bool,
    demo: Option<BattleConfig>,
    frames: u32,
    fps_t: f32,
    last_raw: web_time::Instant,
}

impl App {
    fn set_capture(&mut self, on: bool) {
        let Some(st) = &self.state else { return };
        if on == self.captured {
            return;
        }
        let w = &st.display.window;
        if on {
            let ok = w
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| w.set_cursor_grab(CursorGrabMode::Confined));
            if ok.is_ok() {
                w.set_cursor_visible(false);
                self.captured = true;
            }
        } else {
            let _ = w.set_cursor_grab(CursorGrabMode::None);
            w.set_cursor_visible(true);
            self.captured = false;
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Crusader — Battles of Outremer")
            .with_inner_size(winit::dpi::LogicalSize::new(1600.0, 900.0))
            .with_maximized(true);
        let window = Arc::new(event_loop.create_window(attrs).expect("a window"));
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let display = display::Display::new(&instance, window);
        let mut world = World::new(&display.renderer);
        let mut game = Game::new(&mut world);
        if let Some(config) = self.demo.take() {
            game.start_battle(&mut world, config, true);
        }
        self.state = Some(Running {
            display,
            world,
            game,
            sound: sound::Sound::new(),
        });
        self.last = web_time::Instant::now();
    }

    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event
            && self.captured
        {
            self.input.mouse_delta += Vec2::new(delta.0 as f32, delta.1 as f32);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(st) = &mut self.state {
                    st.display.resize(size.width, size.height);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    match event.state {
                        ElementState::Pressed => {
                            if !event.repeat {
                                self.input.pressed.push(code);
                            }
                            if let Some(text) = &event.text {
                                self.input
                                    .typed
                                    .extend(text.chars().filter(|c| !c.is_control()));
                            }
                            if event.repeat && code == winit::keyboard::KeyCode::Backspace {
                                self.input.pressed.push(code);
                            }
                            if !event.repeat {
                                self.input.edges.push((bindings::key(code), true));
                            }
                        }
                        ElementState::Released => {
                            self.input.edges.push((bindings::key(code), false));
                        }
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let down = state == ElementState::Pressed;
                let id = match button {
                    MouseButton::Left => 0,
                    MouseButton::Middle => 1,
                    MouseButton::Right => 2,
                    MouseButton::Back => 3,
                    MouseButton::Forward => 4,
                    _ => return,
                };
                self.input.lmb_pressed |= down && id == 0;
                self.input.edges.push((bindings::mouse(id), down));
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.input.mouse_pos = Vec2::new(position.x as f32, position.y as f32);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let amount = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                if amount != 0. {
                    let stroke = bindings::wheel(amount > 0.);
                    self.input
                        .edges
                        .extend([(stroke.clone(), true), (stroke, false)]);
                }
            }
            WindowEvent::Focused(false) => {
                self.input = Input {
                    focus_lost: true,
                    ..Default::default()
                };
                self.set_capture(false);
            }
            WindowEvent::RedrawRequested => {
                let now = web_time::Instant::now();
                let dt = (now - self.last).as_secs_f32().min(0.1);
                self.frames += 1;
                self.fps_t += (now - self.last_raw).as_secs_f32();
                self.last_raw = now;
                if self.fps_t >= 5.0 {
                    if std::env::var_os("CRUSADER_FPS").is_some() {
                        eprintln!("crusader: {:.0} fps", self.frames as f32 / self.fps_t);
                    }
                    self.frames = 0;
                    self.fps_t = 0.0;
                }
                self.last = now;
                let want_capture;
                {
                    let Some(st) = &mut self.state else { return };
                    let (w, h) = st.display.size();
                    let size = Vec2::new(w as f32, h as f32);
                    let frame = st.game.frame(&mut st.world, &self.input, dt, size);
                    st.display.set_quality(st.game.options.quality);
                    st.display.render(
                        &mut st.world,
                        &frame.scene,
                        &frame.instances,
                        dt,
                        frame.clouds,
                    );
                    let options = st.game.options;

                    st.sound
                        .set_volume(options.master_volume, options.effects_volume);
                    let cues = st.game.take_cues();
                    st.sound.update(dt, st.game.listener(), &cues);
                    if st.game.quit {
                        event_loop.exit();
                    }
                    want_capture = st.game.capture_mouse;
                }
                self.set_capture(want_capture);
                self.input.end_frame();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(st) = &self.state {
            st.display.window.request_redraw();
        }
    }
}

/// Simulates `warm` frames, then renders `args.bench` frames back to back and reports where the
/// time goes (the game's frame building against render-engine's prepare, encode and the GPU).
fn bench(
    gpu: &render_engine::headless::Headless,
    viewport: &mut render_engine::renderer::Viewport,
    world: &mut World,
    game: &mut Game,
    args: &Args,
    size: Vec2,
    warm: usize,
) {
    let input = Input::default();
    let dt = 1.0 / 60.0;
    for _ in 0..warm {
        let _ = game.frame(world, &input, 1.0 / 30.0, size);
    }
    let (mut build, mut render) = (0.0f64, 0.0f64);
    let mut instances = 0;
    let mut last = None;
    for _ in 0..args.bench {
        let t = std::time::Instant::now();
        let frame = game.frame(world, &input, dt, size);
        let t1 = std::time::Instant::now();
        let _ = gpu
            .render(viewport, world, &frame.scene, &frame.instances)
            .expect("render");
        let t2 = std::time::Instant::now();
        build += (t1 - t).as_secs_f64();
        render += (t2 - t1).as_secs_f64();
        instances = frame.instances.len();
        last = Some(frame);
    }
    let n = args.bench as f64;
    eprintln!(
        "bench: {} frames, {} listed instances: game {:.2} ms, render+readback {:.2} ms per frame",
        args.bench,
        instances,
        build * 1000.0 / n,
        render * 1000.0 / n
    );
    // Separate actual GPU work on the final scene from synchronous image readback.
    if let Some(frame) = last {
        viewport.set_cloud_shadows(frame.clouds);
        match gpu.gpu_frame_times(
            viewport,
            world,
            &frame.scene,
            &frame.instances,
            args.bench,
            Some(dt),
        ) {
            Ok(mut times) => {
                times.total.sort_unstable_by(f64::total_cmp);
                let percentile = |p: usize| times.total[(times.total.len() * p).div_ceil(100) - 1];
                eprintln!(
                    "GPU passes (fixed view, particles on): median {:.2} ms, p95 {:.2} ms",
                    percentile(50),
                    percentile(95)
                );
            }
            Err(render_engine::headless::Error::NoTimestamps) => {
                eprintln!("GPU timestamps unavailable")
            }
            Err(e) => panic!("GPU timing failed: {e:?}"),
        }
    }
}

/// Stands one soldier of every class in a row before a still camera, frozen in `pose`
/// (idle, ready, swing, block, aim, ride, dead), for inspecting the figures; `close` before one of
/// them.
fn lineup(s: &mut game::Session, pose: &str, close: Option<crusader_sim::soldier::Class>) {
    use crusader_sim::soldier::{Action, AttackDir, Class, Side, Wield, class_info};
    let b = &mut s.battle;
    let at = b.points[1].pos;
    let classes = [
        Class::Knight,
        Class::Sergeant,
        Class::Crossbowman,
        Class::Hospitaller,
        Class::Mamluk,
        Class::Spearman,
        Class::Archer,
        Class::Ghulam,
        Class::Templar,
        Class::HorseArcher,
        Class::CamelArcher,
    ];
    for mut s in &mut b.soldiers {
        s.vitals.alive = false;
    }
    b.corpses.clear();
    for (k, class) in classes.into_iter().enumerate() {
        let i = if k < 4 || k == 8 {
            k + 1
        } else {
            b.config.army_size + k - 3
        };
        let x = (k as f32 - 5.0) * 2.0;
        let p = glam::Vec3::new(at.x + x, b.terrain.height(at.x + x, at.z) + 0.02, at.z);
        let mut sol = b.soldiers.at_mut(i);
        sol.vitals.alive = true;
        sol.role.class = class;
        *sol.motion = crusader_sim::army::Motion {
            pos: p,
            prev_pos: p,
            vel: glam::Vec3::ZERO,
            yaw: 0.0,
            prev_yaw: 0.0,
            pitch: 0.0,
            grounded: true,
            ..*sol.motion
        };
        sol.saddle.mount = class.mounted().then_some(crusader_sim::soldier::Mount {
            health: 100.0,
            heading: 0.0,
            speed: if pose == "ride" { 7.5 } else { 0.0 },
            trample_t: 1.0,
            gait: 0.0,
        });
        let info = class_info(class);
        sol.hands.wield = if info.ranged.is_some() && pose == "aim" {
            Wield::Ranged
        } else {
            Wield::Melee
        };
        let dirs = [
            AttackDir::Slash(Side::RIGHT),
            AttackDir::Slash(Side::LEFT),
            AttackDir::Slash(Side::from_degrees(135.0)),
            AttackDir::Stab { high: k % 8 > 3 },
        ];
        sol.hands.action = match pose {
            "ready" => Action::Ready {
                dir: dirs[k % 4],
                t: 1.0,
            },
            "swing" => Action::Swing {
                dir: dirs[k % 4],
                t: 0.17,
                hit: false,
            },
            "block" => Action::Block {
                dir: dirs[k % 4].guard(),
                t: 1.0,
            },
            "aim" => Action::Aim { t: 1.0 },
            _ => Action::Idle,
        };
    }
    if pose == "dead" {
        for mut sol in &mut b.soldiers {
            if !std::mem::take(&mut sol.vitals.alive) {
                continue;
            }
            let body = crusader_sim::battle::Corpse {
                team: sol.role.team,
                class: sol.role.class,
                look: sol.persona.look,
                pos: sol.motion.pos,
                yaw: sol.motion.yaw,
                fall: glam::Vec3::new(0.4, 0.0, -0.9),
                died_at: b.time - 9.0,
                horse: false,
            };
            b.corpses.push(body);
            if sol.saddle.mount.is_some() {
                b.corpses.push(crusader_sim::battle::Corpse {
                    horse: true,
                    ..body
                });
            }
        }
    }
    b.player = b.config.army_size + 7;
    s.paused = true;
    s.hide_hud = true;
    s.fixed_camera = Some((
        at + glam::Vec3::new(0.0, 1.9, -9.5),
        at + glam::Vec3::new(0.0, 1.1, 0.0),
    ));
    if let Some(k) = close.and_then(|c| classes.iter().position(|x| *x == c)) {
        let x = at.x + (k as f32 - 5.0) * 2.0;
        let feet = glam::Vec3::new(x, b.terrain.height(x, at.z), at.z);
        let (from, up) = if classes[k].mounted() {
            (glam::Vec3::new(1.6, 1.9, -3.4), 1.35)
        } else {
            (glam::Vec3::new(0.7, 1.5, -1.9), 1.0)
        };
        s.fixed_camera = Some((feet + from, feet + glam::Vec3::Y * up));
    }
}

/// Plays a battle through the real input path: deploy with Space, turn with mouse motion toward
/// the nearest enemy, advance with W, wind blows with a flick of the mouse and the left button.
fn scripted(
    game: &mut Game,
    world: &mut World,
    gpu: &render_engine::headless::Headless,
    viewport: &mut render_engine::renderer::Viewport,
    size: Vec2,
    args: &Args,
    path: &str,
) {
    use winit::keyboard::KeyCode;
    let dt = 1.0 / 30.0;
    let frames = (args.seconds / dt) as usize;
    let mut input = Input::default();
    let mut hits = 0;
    let mut swings = 0;
    let mut phase = 0usize;
    let mut previous = [false; 3];
    for f in 0..frames {
        input.end_frame();
        let mut held = [false; 3];
        let Screen::Battle(s) = &mut game.screen else {
            break;
        };
        let b = &s.battle;
        let me = b.player();
        let here = me.motion.pos;
        if !me.vitals.alive {
            input.pressed.push(KeyCode::Space);
        } else {
            // The nearest enemy.
            let target = b
                .soldiers
                .iter()
                .filter(|o| o.vitals.alive && o.role.team != me.role.team)
                .min_by(|a, c| {
                    let away = |o: &crusader_sim::army::Soldier| (o.motion.pos - here).length();
                    away(a).total_cmp(&away(c))
                });
            if let Some(t) = target {
                let to = t.motion.pos - here;
                // Follow the field's routes out of camp until a foe is within sight.
                let dist = to.length();
                let (eye, theirs) = (me.fighter().eye(), t.fighter().eye());
                let close = dist < 35.0 && b.physics.line_of_sight(eye, theirs);
                let field = b.base_fields[crusader_sim::battle::team_index(t.role.team)];
                let direction = if close {
                    None
                } else {
                    b.nav.direction(field, Vec2::new(here.x, here.z))
                }
                .unwrap_or(Vec2::new(to.x, to.z));
                let want = (-direction.x).atan2(-direction.y);
                let mut d = want - s.yaw;
                while d > std::f32::consts::PI {
                    d -= std::f32::consts::TAU;
                }
                while d < -std::f32::consts::PI {
                    d += std::f32::consts::TAU;
                }
                // Mouse motion turns the view: yaw -= dx * sensitivity.
                input.mouse_delta.x = (-d / game.options.sensitivity).clamp(-60.0, 60.0);
                if !close || dist > 7.0 {
                    held[0] = true;
                }
                if !close || dist > 1.6 {
                    held[1] = true;
                }
                if close && dist < 3.0 {
                    // A blow every 0.9 s: flick right, hold, release.
                    phase = (phase + 1) % 27;
                    if phase < 2 {
                        input.mouse_delta.x += 30.0;
                    }
                    if phase == 2 {
                        swings += 1;
                    }
                    held[2] = (2..14).contains(&phase);
                }
            }
        }
        for (i, key) in [
            bindings::key(KeyCode::ShiftLeft),
            bindings::key(KeyCode::KeyW),
            bindings::mouse(0),
        ]
        .into_iter()
        .enumerate()
        {
            if previous[i] != held[i] {
                input.edges.push((key, held[i]));
            }
        }
        previous = held;
        let frame = game.frame(world, &input, dt, size);
        if let Screen::Battle(s) = &game.screen {
            hits = s.battle.player().record.kills;
        }
        if f + 1 == frames {
            viewport.set_cloud_shadows(frame.clouds);
            let image = gpu
                .render(viewport, world, &frame.scene, &frame.instances)
                .expect("render");
            save(path, image.width, image.height, &image.rgba);
        }
    }
    if let Screen::Battle(s) = &game.screen {
        let me = s.battle.player();
        println!(
            "scripted: {swings} blows wound, {hits} kills, {} deaths, alive {}, class {:?}",
            me.record.deaths, me.vitals.alive, me.role.class
        );
    }
}

/// Two fighters face off alone, watched from the side: for judging blows and their animation.
fn duel(s: &mut game::Session) {
    use crusader_sim::soldier::{Action, Class, Wield};
    let b = &mut s.battle;
    let at = b.points[1].pos;
    for mut sol in &mut b.soldiers {
        if sol.vitals.alive {
            b.physics.remove_soldier(sol.role.id);
        }
        sol.vitals.alive = false;
        sol.vitals.respawn_at = f32::MAX;
        sol.record.deaths = 1;
    }
    b.corpses.clear();
    b.tickets = [10_000, 10_000];
    for (k, (i, class)) in [
        (1usize, Class::Knight),
        (b.config.army_size + 1, Class::Mamluk),
    ]
    .into_iter()
    .enumerate()
    {
        let z = at.z + if k == 0 { 1.0 } else { -1.0 };
        let p = glam::Vec3::new(at.x, b.terrain.height(at.x, z) + 0.02, z);
        let yaw = if k == 0 { 0.0 } else { std::f32::consts::PI };
        let mut sol = b.soldiers.at_mut(i);
        sol.vitals.alive = true;
        sol.vitals.health = 300.0;
        sol.role.class = class;
        sol.motion.pos = p;
        sol.motion.prev_pos = p;
        sol.motion.yaw = yaw;
        sol.motion.prev_yaw = yaw;
        sol.hands.action = Action::Idle;
        sol.hands.wield = Wield::Melee;
        sol.saddle.mount = None;
        sol.brain.reset();
        b.physics
            .set_soldier_radius(sol.role.id, crusader_sim::physics::SOLDIER_RADIUS);
        b.physics.add_soldier(sol.role.id, p);
    }
    b.player = b.config.army_size + 7;
    s.hide_hud = true;
    s.fixed_camera = Some((
        at + glam::Vec3::new(4.2, 1.6, 0.0),
        at + glam::Vec3::new(0.0, 1.1, 0.0),
    ));
}

/// On a panic, also writes what happened to `crash.log` beside the settings, and says where.
fn install_crash_log() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        default(info);
        let Some(dir) = settings::home() else { return };
        let path = dir.join("crash.log");
        let when = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let report = format!(
            "crusader {} crashed (unix time {when})\n{info}\n\n{}\n",
            env!("CARGO_PKG_VERSION"),
            std::backtrace::Backtrace::force_capture()
        );
        if std::fs::create_dir_all(&dir).is_ok() && std::fs::write(&path, report).is_ok() {
            eprintln!(
                "\ncrusader: sorry, the game crashed. The details are in {}",
                path.display()
            );
        }
    }));
}
