# Crusader for the browser

[Play on GitHub Pages](https://moritzbrantner.github.io/crusader/). A desktop browser with WebGL 2, WebAssembly and a mouse is recommended. The download includes the renderer, character kits, clips, scenery and sounds. There is no game server or login.

## The combat sandbox

The menu stands before the game is downloaded and says what each battle, field and fighter is about (`guide.js`; `npm test` checks its names against the simulation). **Play now** starts the battle described below the button. On a phone or with the browser's data saver the 25 MB are fetched only then.

Pick **Duel**, **Shield clash**, **Cavalry** or **Practice**. Change either fighter, add up to seven allies and eight opponents, and set the opening distance, stance, skill, map and light. The preview stages your matchup. Everyone on a side uses its selected kit. Rounds have no waves or time limit and end when one side falls.

Use **Copy link to this battle** to share a matchup. The link opens the same settings so the recipient can play either way.

Try [**Cavalry**](https://moritzbrantner.github.io/crusader/?preset=cavalry) **→ Watch a battle**, then press **T** as the lances come down. Use **C** for the overhead or trailing camera, **H** for an unobstructed view and **V** to take over your soldier. **R** resets the sandbox with the same seed. Pause to change the setup.

**Conquest** runs on all eight maps with 24 fighters per side, banner capture, reinforcements, automatic camp respawns and the 30-minute clock. The browser has its own lighter renderer, HUD and controls. Campaign, multiplayer, the full scenery set and playable camels remain desktop features.

| Input                       | Action                                                        |
| --------------------------- | ------------------------------------------------------------- |
| WASD, Shift, Space          | Move, sprint, jump                                            |
| Mouse or arrows             | Look; while striking or guarding, pull the weapon to any side |
| Hold and release left mouse | Wind up and slash, or draw and shoot; a click stabs           |
| Right mouse                 | Guard or time a parry                                         |
| F, Q, G                     | Kick, change weapon, operate a siege engine                   |
| 1, 2, 3                     | Follow, hold, charge                                          |
| V, C, T, H                  | Watch or take over, camera, quarter speed, hide HUD           |
| P or Escape, M, K           | Pause, mute, show the controls                                |

Click the field to recapture the mouse. Touch devices get a movement stick, drag to aim and buttons for running, strike, guard, kick, weapon swap and orders. **Settings** has the volume, the turning speed of the view and the graphics quality; `prefs.js` keeps them in the browser.

## Combat greybox

`dist/greybox.html` is a small battle of the game with everything open to view and change: the same rules, bots, soldiers and movements, drawn as soldiers in the lists, in a bare yard, or as stick figures (`?look=2`, `1`, `0`; `&map=` 0 to 7, `&light=` 0 low sun, 1 noon, 2 night, `&seed=` another battle). Click to stab, hold to charge a slash, let go and lead it on with the mouse, hold right to guard. Fight duels, in which the fallen stand up again, or army against army with up to sixty a side, or watch the bots.

**Look at slashes from every side** (`?study`, with `&angle=` clockwise from above, `&speed=`, `&views=four|front|right|back|left|above`, `&kit=`, `&round`, `&stab`) shows one man's blows from four sides at once; its dial has a slice for each of the seven strokes in `strokes.rs`.

Every number in `crates/crusader-sim/src/rules.rs` has a slider in the page; **Copy settings** exports the changed ones. To keep one, change its default there: the battles then fight by it too. Compare how whole battles go with `cargo run --release -p crusader-sim --example outcomes`.

## Build and verify

From the repository root with stable Rust, Node 24 and npm installed, run

```sh
rustup target add wasm32-unknown-unknown
cargo install --locked wasm-bindgen-cli --version 0.2.130
cd web
npm ci
npm run build
npm test
```

Serve the contents of `web/dist` over HTTP with the WebAssembly MIME type. All URLs are relative to the project path. The Pages workflow builds on main and publishes only this directory. The smoke test runs the compiled WebAssembly and checks a practice hit and conquest movement.

The scenery's texture layers are decoded and packed in workers (`texture-worker.js`; the page does it where workers cannot). `npm test` checks the packing and the fallback. To see where a start goes, build `main.js` (as `game.js`), `start.js` and `texture-worker.js` with esbuild unminified over a copy of `dist` and record it with render-engine's `scripts/time-tree/run.mjs` and its `scenarios/crusader.mjs`.

`start.js` is the menu, the settings and what is shown when something fails; it loads the battle, `main.js`, when it is wanted. Add a matchup to `MODES` in `guide.js`. All setups use `Round::start` in `crusader-sim/src/sandbox.rs` to validate sides, level the ring and deploy actors before the first tick. Keep new rules in the shared simulation. The adapter in `crusader-web` exposes the roster, controls, terrain and render state. New classes are dressed in `art/figures/outfits.py`; a garment that is cut anew has to fall on its wearer once (`art/figures/drape.sh`, needs an NVIDIA GPU), everything else builds without. Recordings are chosen in `art/motion/clips.json` and built by `art/motion/build.py`; `crusader-melee` blends them (`motion.rs`, `body.rs`), moves trunk and arms within the range of their joints (`upper.rs`), hangs the cloth (`cloth.rs`) and poses the figures around the simulation's blade and `crates/crusader-web/src/figures.rs` says who does what. `fighters.js` only hands the matrices to the GPU.

The browser uses Three.js and its bundled Meshopt decoder. Soldiers and horse (`art/figures`), scenery (`art/scenery`) and sounds (`art/audio`) are built by scripts in this repository and committed with their credits, so nothing is fetched. The distribution includes the Three.js license and the project's font and texture credits.
