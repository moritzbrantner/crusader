//! Crusader: first-person battles of the crusades, on the owner's physics-engine,
//! render-engine, asset-tooling surfaces and sounds, and rust-kernels' procedural noise.
//!
//! `crusader` opens the game. `crusader --screenshot out.png [--map acre] [--seconds 40]
//! [--team saracens] [--size 48] [--view first|shoulder|map|…]` renders a battle headless
//! after that many seconds of fighting, the player's soldier fighting by its own brain.

#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

// The engine's own wgpu: one version, whatever it moves to.
use render_engine::wgpu;

mod args;
mod assets;
mod atmosphere;
mod bindings;
mod camel;
mod campaign;
mod capture;
mod content;
mod crash;
mod daylight;
mod display;
mod environment;
mod figures;
mod furnish;
mod fx;
mod game;
mod heraldry;
mod houses;
mod hud;
mod input;
mod kit;
mod lobby;
mod masonry;
mod menu;
mod mesh;
mod net;
mod packed;
mod props;
mod rigged;
mod scenery;
mod session;
mod settings;
mod sound;
mod textile;
mod textures;
mod training;
mod ui;
mod vegetation;
mod view;
mod window;

use crusader_sim::BattleConfig;

fn main() {
    // A variable that cannot be used is told at once, before a window opens.
    std::sync::LazyLock::force(&environment::ENVIRONMENT);
    crash::install_crash_log();
    let args = args::parse();
    if std::env::args().any(|a| a == "--sound-check") {
        let errors = sound::Sound::new().check();
        println!("sound check: {} problems", errors.len());
        for e in errors {
            println!("  {e}");
        }
        return;
    }
    if let Some(path) = &args.screenshot {
        capture::headless(&args, path);
        return;
    }
    window::run(args.demo.then_some(BattleConfig {
        map: args.map,
        army_size: args.size,
        player_team: args.team,
        difficulty: 0.5,
        seed: 5,
    }));
}
