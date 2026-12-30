# Crusader

A first-person battle game of the crusades for desktop and browser. The README has the layout, `docs/development.md` the commands and the camera views for screenshots, `docs/configuration.md` the environment variables.

## Boundaries

- `crusader-sim` owns the battle: maps, soldiers, every rule of the fight (`rules.rs`), orders, capture, tickets and the wire format. It draws nothing and reads no input.
- `crusader-melee` owns the strokes, the skeleton and the puppets, and decides no fight. The blade the simulation strikes with is the blade that is drawn.
- There is one combat. The greybox (`web/greybox`, `crates/crusader-web/src/greybox.rs`) is a small battle of `crusader-sim` with sliders on its rules; it never gets rules of its own.
- `crusader-cues` turns a soldier of the simulation into the cue a puppet is posed by. Desktop and browser both use it.
- `crusader-server` hosts a battle on `game-server`. `crusader-client`, `crusader-web` and `web/` present it and pass input. They decide no fight.
- The simulation is deterministic, also with several threads. `crates/crusader-sim/tests/determinism.rs` checks it. Use `maths::Exact`; `clippy.toml` refuses the standard library's trigonometry and `Quat` rotation in this crate.
- A change to `crusader_sim::wire` raises the wire version. Client and server of different versions cannot play together.
- Reusable physics, rendering, audio, settings, input and hosting belong in their own repositories. `Cargo.lock` pins the commits they are used at.
- The blows of the battles are played from `crates/crusader-cues/src/drills.bin`. `docs/attacks.md` has their limits and how to work them out again after a change to strokes, bodies, shields or weapons.
- `kits/` builds the camels, `kits/README.md` says how; the result is in `assets/kits/`.
- `art/` builds figures, motion, scenery and sound from sources. Change the source and rebuild, not the result. Every recording and model needs its licence recorded.

## Checks

- `cargo test --release --workspace` and `cargo clippy --workspace --all-targets`. Whole battles run in these tests, so use `--release`.
- Browser: `npm ci`, `npm run build` and `npm test` in `web/`.
- Movement of figures: `cargo run --release -p crusader-cues --example clear -- [Sword]` lists what of a man goes through what else of him, and when. It must end with 0 things wrong; CI runs the same as a test.
- Look at visual changes with `crusader --screenshot`; tests do not see them.
