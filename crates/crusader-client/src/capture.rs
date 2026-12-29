//! Battles, menus and staged scenes drawn without a window, into pictures or a benchmark.

mod stages;

use glam::Vec2;
use render_engine::world::World;

use crusader_sim::BattleConfig;
use crusader_sim::maps::MapId;

use crate::args::Args;
use crate::environment::ENVIRONMENT;
use crate::game::{Game, Screen};
use crate::input::Input;
use crate::session::{self, CameraMode};
use crate::{bindings, daylight, display, hud, menu, settings, wgpu};
use stages::{before, duel, lineup, scripted, throw};

/// Renders a battle offscreen: the player's soldier fights by its own brain.
pub fn headless(args: &Args, path: &str) {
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
                    session::request_spawn(s, class, choice);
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
        if let Some(servers) = &ENVIRONMENT.servers {
            game.settings.set_servers(servers);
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
                daylight::lighting_for(s.battle.spec.lighting, Hour::Cycle, minute * 60.);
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
        if args.view == "near" {
            for _ in 0..(args.seconds * 30.0) as usize {
                game.frame(&mut world, &Input::default(), 1.0 / 30.0, size);
                step_fx(&gpu, &mut world, 1.0 / 30.0);
            }
            for (k, near) in args.near.iter().enumerate() {
                let Screen::Battle(s) = &mut game.screen else {
                    return;
                };
                let Some(camera) = before(s, near) else {
                    eprintln!("nothing called {} on this field", near.name);
                    continue;
                };
                eprintln!("{}: from {:.1} to {:.1}", near.name, camera.0, camera.1);
                s.fixed_camera = Some(camera);
                s.hide_hud = true;
                if args.pose == "throw" {
                    throw(s, near);
                }
                // One picture of each, or a strip of them a quarter of a second apart.
                for shot in 0..args.shots.max(1) {
                    let mut frame = game.frame(&mut world, &Input::default(), 1.0 / 60.0, size);
                    for _ in 0..if shot > 0 { 14 } else { 0 } {
                        frame = game.frame(&mut world, &Input::default(), 1.0 / 60.0, size);
                        step_fx(&gpu, &mut world, 1.0 / 60.0);
                    }
                    viewport.set_cloud_shadows(frame.clouds);
                    let image = gpu
                        .render(&mut viewport, &world, &frame.scene, &frame.instances)
                        .expect("render");
                    let out = if args.near.len() * args.shots.max(1) > 1 {
                        let n = k * args.shots.max(1) + shot + 1;
                        path.replace(".png", &format!("-{n}.png"))
                    } else {
                        path.to_string()
                    };
                    save(&out, image.width, image.height, &image.rgba);
                }
            }
            return;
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
