# Crusader for the browser

[Play on GitHub Pages](https://moritzbrantner.github.io/crusader/). A desktop browser with WebGL 2, WebAssembly and a mouse is recommended. The download includes the renderer, character kits, clips, scenery and sounds. There is no game server or login.

## The combat sandbox

Pick **Duel**, **Shield clash**, **Cavalry** or **Practice**. Change either fighter, add up to seven allies and eight opponents, and set the opening distance, stance, skill, map and light. The preview stages your matchup. Everyone on a side uses its selected kit. Rounds have no waves or time limit and end when one side falls.

Use **Copy setup link** to share a matchup. The link opens the same settings so the recipient can play either way.

Try [**Cavalry**](https://moritzbrantner.github.io/crusader/?preset=cavalry) **→ Watch AI**, then press **T** as the lances come down. Use **C** for the overhead or trailing camera, **H** for an unobstructed view and **V** to take over your soldier. **R** resets the sandbox with the same seed. Pause to change the setup.

**Conquest** runs on all eight maps with 24 fighters per side, banner capture, reinforcements, automatic camp respawns and the 30-minute clock. The browser has its own lighter renderer, HUD and controls. Campaign, multiplayer, the full scenery set and playable camels remain desktop features.

| Input | Action |
| --- | --- |
| WASD, Shift, Space | Move, sprint, jump |
| Mouse or arrows | Look and choose an attack or guard direction |
| Hold and release left mouse | Wind up and swing or draw and shoot |
| Right mouse | Guard or time a parry |
| F, Q, G | Kick, change weapon, operate a siege engine |
| 1, 2, 3 | Follow, hold, charge |
| V, C, T, H | Watch or take over, camera, quarter speed, hide HUD |
| P or Escape, M | Pause, mute |

Click the field to recapture the mouse. Touch devices get a movement stick, drag to aim and buttons for strike, guard, kick and weapon swap. Keyboard shortcuts offer additional options.

## Build and verify

From the repository root with stable Rust, Node 24 and npm installed, run

```sh
rustup target add wasm32-unknown-unknown
cargo install --locked wasm-bindgen-cli --version 0.2.130
CRUSADER_WEB_ONLY=1 scripts/fetch-humanoid.sh
cd web
npm ci
npm run build
npm test
```

Serve the contents of `web/dist` over HTTP with the WebAssembly MIME type. All URLs are relative to the project path. The Pages workflow builds on main and publishes only this directory. The smoke test runs the compiled WebAssembly and checks a practice hit and conquest movement. Build outside the GPU lock. For browser tests on a shared workstation use `heavy --gpu` around the short browser process.

Add a matchup in `preset` in `main.js`. All setups use `Round::start` in `crusader-sim/src/sandbox.rs` to validate sides, level the ring and deploy actors before the first tick. Keep new weapon rules in the shared simulation. The adapter in `crusader-web` exposes the roster, controls, terrain and render state. Add matching socket attachments and animation mappings in `fighters.js` and include the resources in `build.mjs`.

The browser uses Three.js and its bundled Meshopt and Basis decoders. Character, horse and tree assets come from the same asset-tooling releases as the desktop game. The distribution includes the Three.js license and the project's font and texture credits.
