# Crusader — Battles of Outremer

[**Play Crusader in your browser**](https://moritzbrantner.github.io/crusader/) · [Try the new sword fighting](https://moritzbrantner.github.io/crusader/greybox.html) · [Browser controls and build](web/README.md)

A first-person battle game of the crusades. You fight as one soldier in a battle of a hundred
or more: Battlefront's conquest (banners to take and hold, reinforcement tickets to bleed) with
Mount & Blade's directional melee (choose the side of every blow with the mouse, block it on
the right side, kick through a shield wall), crossbows and composite bows, on eight generated
battlefields of the Levant.

![Crusader foot advancing at Acre](docs/screenshots/acre-battle.jpg)

| | |
| --- | --- |
| ![Sergeants and spearmen meet shield to shield, in the browser](docs/screenshots/melee.jpg) | ![Templars charge horse archers, in the browser](docs/screenshots/browser-cavalry.jpg) |
| ![A horse archer and a Templar before the line](docs/screenshots/cav.jpg) | ![Every class in line](docs/screenshots/lineup.jpg) |
| ![The walled harbour city of Acre at sunset](docs/screenshots/city.jpg) | ![The main menu over a live battle](docs/screenshots/menu.jpg) |
| ![Jaffa loading briefing](docs/screenshots/loading.jpg) | |

Built on the owner's stack:

| Layer | From | Used for |
| --- | --- | --- |
| Physics | [physics-engine](https://github.com/moritzbrantner/physics-engine) | the terrain heightfield, walls and trunks; every soldier a character capsule moved in one `move_characters_parallel` batch per tick, on up to four threads (one in the browser) with the same result; scenery rays for missiles and glancing blows |
| Soldiers | [bevy_ecs](https://crates.io/crates/bevy_ecs), used alone | every soldier an entity with a stable id, its state split into components by what reads it together |
| Rendering | [render-engine](https://github.com/moritzbrantner/render-engine) | PBR with cascaded sun shadows, the physical sky, distance fog, drifting cloud shadows, softly blended ground textures, GPU-generated grass with irregular patches, the sea's water material, foliage wind and translucency, GPU skinning, GPU particles (blood, sparks, dust, smoke), the HUD overlay |
| Kits | render-engine-kits | asset-tooling kits read into the engine: KTX2 (Basis) textures, LOD chains, foliage presets |
| Assets | [asset-tooling](https://github.com/moritzbrantner/asset-tooling) | the warhorse's rig, gaits and tack (greyhaven-mounts), greyhaven oaks, woodland bushes and limestone rocks (through render-engine-kits, with LOD chains and the foliage treatment), the sandstone kit's wall, window, door and corner modules for the houses, Poly Haven ground and masonry surfaces |
| Made here | `art/` | soldiers, armour, arms and horse in Blender (`art/figures`, on MakeHuman's CC0 body, their clothes draped by the NeDO cloth solver), what they move by, cut from recordings (`art/motion`), the browser's scenery (`art/scenery`) and the sounds, mixed from CC0 recordings (`art/audio`) |
| Figures | [art/figures](art/figures) | the game's own soldiers, arms, armour and skeleton, one model a class at three levels of detail, and the warhorse's body; posed by `crusader-melee` around the blade the simulation strikes with |
| Procedural | [rust-kernels](https://github.com/moritzbrantner/rust-kernels) | `noise-kernels` simplex fields and `hash-kernels` keys shaping each battlefield |
| Audio | [game-audio](https://github.com/moritzbrantner/game-audio) | the spatial sound director on kira, its volume buses for the options |
| Settings | [settings](https://github.com/moritzbrantner/settings) | `settings-core`: the options, your name, your servers and the campaign declared, validated, versioned and saved atomically |
| Controls | [input-bindings](https://github.com/moritzbrantner/input-bindings) | `input-bindings-core` resolves keyboard and mouse actions, checks conflicts and stores changes from defaults in a profile |
| Networking | [game-server](https://github.com/moritzbrantner/game-server) | server-authoritative matches over WebTransport (HTTP/3, QUIC datagrams): admission, command sequencing, snapshot fragmentation, reconnects within a grace window, graceful drain |

**0.4.0-beta.2** includes solo training, a campaign, skirmishes and networked battles.
Use the same beta on client and server. Wire version 4 synchronizes the host’s daylight setting, personal captures and troop orders.
Earlier clients and servers cannot join these battles. See the [changelog](CHANGELOG.md) for gameplay changes.

## Play

```sh
scripts/fetch-kits.sh      # once: trees, bushes, rocks and houses (about 30 MB of asset-tooling releases)
cargo run --release
```

Without them the game still runs, with simpler procedural plants, rocks and houses; the main menu
says so. Soldiers and horses are part of the program.

The main menu offers:

- **Tutorial**: ten short lessons on the training ground at Montgisard: running and jumping,
  closing with a straw man, striking from every side, kicking, blocking a sparring partner's
  blows, a bout, the crossbow (or bow) at range, riding at the gallop, the couched lance (or
  arrows from the saddle), and orders to your men. A panel says what to do and counts your
  progress; N skips a lesson. Start here.
- **Campaign**: the eight battles of the wars of Outremer in historical order, from Montgisard
  (1177) to Beirut (1197), for the Cross or for the Sultan. Each opens with a briefing for your
  side. Win to march on; the hosts grow larger and the enemy more seasoned. Progress is saved
  the moment a battle is decided.
- **Skirmish**: one battle against the bots on any field, either side, any army size, the
  enemy's mettle and daylight. **Cycle** starts at dawn, reaches noon at 7 minutes,
  dusk at 14 and night at 16, then returns to dawn at 22. Select **Own** for the
  field’s original lighting or choose a fixed Dawn, Noon, Dusk or Night.
  Campaign battles keep their historical lighting and training stays untimed.
- **Local network**: host a battle from the game (the skirmish page's field first, then the
  others in turn) and join it, or join one hosted elsewhere on the network: games are found by
  themselves.
- **Online**: keep a list of servers by address; each is asked what it is playing (field,
  people, ping) every few seconds, and Join takes you in.
- **Options**: master and effects volume, mouse sensitivity and inversion, field of view,
  graphics quality and a frame counter. Also in the pause menu. Low keeps the sky, distant
  terrain and colour grading. Medium and High add ambient occlusion on supported devices
  and a soft glow around highlights. High increases grass coverage, shadow distance,
  occlusion samples and bloom resolution.

### Preparing for battle

The loading screen lists the banners in map order. In the battle lobby, select a class
with the mouse or number keys, choose a spawn and press Space. A solo battle waits for
your first deployment. Multiplayer continues while you choose, and the roster shows who
is still deploying. Riders always leave from the rear camp.

### With others

Everyone joins one battle; the soldiers nobody plays are bots, so a battle is full from the
first player. A person takes a soldier from a bot, chooses their class and where to deploy, and
may change sides while waiting to deploy. When a battle is decided, the next field follows after
fifteen seconds and everyone keeps their side.

The host runs the battle; players send their input twenty times a second and receive the
battle's state as often, drawn between snapshots. Turning is immediate; movement answers after a
round trip (there is no client-side prediction yet), so close servers play best. A lost
connection is resumed within thirty seconds with the same soldier.

A dedicated server:

```sh
CRUSADER_NAME="Outremer" CRUSADER_MAPS=acre,jerusalem CRUSADER_ARMY=60 cargo run --release -p crusader-server
```

It serves WebTransport on UDP 4433 (`CRUSADER_PORT`) and answers queries on the next port;
[docs/configuration.md](docs/configuration.md) lists every setting. Without
`CRUSADER_CERT_PEM`/`CRUSADER_KEY_PEM` it makes a self-signed certificate whose hash the query
publishes and clients pin. A game hosted from the client does the same; to play it across the
internet, forward UDP 4433 and 4434 to the host. The query (`crusader_server::query`) is one
padded datagram each way, so it cannot amplify traffic.

In battle, take and hold the banners to bleed the enemy's reinforcements. When you fall, choose
a class and a place to deploy (your camp or any banner you hold that no enemy stands on) and go
again while your side has reinforcements. In the besieged cities of Acre, Jerusalem and Beirut houses
burn, and their smoke rises over the walls.

Options, your name and servers, the last menu choices and the campaign are kept in
`~/.config/crusader/`
(`$XDG_CONFIG_HOME/crusader`, or `$CRUSADER_HOME`) as `options.json` and `campaign.json`. A file
that cannot be read is moved aside as `*.unreadable` rather than overwritten. If the game
crashes it writes `crash.log` there.

### Match clock and leadership

Skirmishes and hosted battles aim for 20–30 minutes. Losing soldiers costs tickets.
Holding a majority drains one extra enemy ticket every four seconds. The side that
runs out loses immediately. After 30 minutes the side with the larger **percentage**
of its starting tickets wins, accounting for unequal siege reserves. Ties go to the
side with more banners, then more kills. A complete tie goes to overtime until a lead opens.

Use **F1** to gather allies, **F2** to hold your position or **F3** to charge.
Each order keeps the troops in earshot and fills vacancies with nearby unassigned allies.
Your troops appear in green on the map. Falling releases them, but you keep your rank
when you deploy again on the same side. Each kill earns one point. Being alive in
the zone when your side captures a banner earns three.

| Rank | Points | Troops | Range |
| --- | ---: | ---: | ---: |
| Corporal | 0 | 6 | 45 m |
| Sergeant | 3 | 12 | 55 m |
| Captain | 9 | 20 | 65 m |

LAN hosts use the skirmish daylight selection. Dedicated servers accept
`CRUSADER_HOUR=cycle` (default), `own`, `dawn`, `noon`, `dusk` or `night`.
All clients sample the host’s battle clock. To tune the cycle, change the timed presets
in `lighting_for` and compare the same view with `--cycle-at 14`, `15` and `16`.
The capture option samples a minute of lighting without advancing the battle.

### Fighting and holding ground

- Watch the red attack marker. Move the mouse toward it and raise your guard just before
  impact. Gold marks the parry window, 50 to 250 ms after raising the guard. A matching
  parry saves your shield and gives you 0.95 seconds to answer. Holding an ordinary block
  still works. Kicks and couched lances cannot be parried this way.
- The red arc points toward the source of a hit. For ranged weapons, the crosshair closes
  as you aim and widens with movement or a tiring bow. Gold means full draw. The bar below
  the crosshair shows reload progress. Switch to melee to interrupt aiming or reloading.
- Inside a banner zone the panel shows local strength and progress toward your side on
  the right. Equal numbers stall capture. At an uncontested friendly banner, each four-second
  supply pulse restores one missing arrow or bolt, even with your sidearm out.

- On siege fields, trebuchets and mangonels automatically fire at concentrations of enemies
  around banners. Walk within six metres of an engine on the besieging side, face a neutral
  or enemy banner, then press **G** when its name appears. The battery reloads together.
  Contest the siege camp to stop launches. Stones already in flight still
  land. Watch the orange map marker and leave the impact area when the countdown appears.
  A direct hit can kill either side.
- As a Sergeant or Spearman, stand still and hold the right mouse button for 0.45 seconds
  to brace. Face an oncoming mount to stop its trample and wound it. Flanking riders and
  couched lances are still dangerous.

### Controls

Open **Options → Edit controls** in the main menu or while paused. Select a binding,
then press a physical key or mouse button. If another action uses that input, choose
**Swap** to exchange them or **Cancel** to keep both. Esc cancels recording.
Changes save immediately to `options.json`. **Restore defaults** resets battle controls.
Menu navigation, deployment shortcuts, Esc to pause and wheel weapon switching stay fixed.

**Aim sensitivity** adjusts look speed while drawing a ranged weapon. Set **HUD scale**
from 85% to 120% or turn off **Combat hints** without hiding health or ammunition.

| [Dawn at Acre](docs/screenshots/hud.jpg) | [Moonlight at Acre](docs/screenshots/night.jpg) |
| --- | --- |
| ![Battle HUD at dawn](docs/screenshots/hud.jpg) | ![Battle HUD by moonlight](docs/screenshots/night.jpg) |

Hold **M** to see a north-up map with banner ownership, distance and incoming stones.
Gold marks your position and facing. Green dots mark your detachment and blue dots mark other allies. Only nearby enemies appear.
The battle continues while the map is open.

| Tactical map | Battle controls |
| --- | --- |
| ![Map of Acre](docs/screenshots/tactical-map.jpg) | ![Keyboard and mouse bindings](docs/screenshots/controls.jpg) |

Default controls

| | |
| --- | --- |
| Mouse | look |
| W A S D | move; Shift runs; Space jumps |
| Left button | **strike**: hold and pull the mouse to any side round the circle to wind up a slash from there, release to strike; a quick click stabs. While you hold, the mouse leads the weapon and turns the view only a little. Running into a blow adds weight; spears always stab |
| Right button | **block**: a shield stops any blow from the front until it splinters (axes, maces and great swords hew shields apart; the blue shield gauge); without one, pull the guard to the side the blow comes from (the red arc by the crosshair; it covers an eighth of the circle to each side), and low against a stab |
| G | fire a nearby siege engine at the indicated banner |
| F (or E) | kick: breaks a blocking enemy's guard |
| F1 / F2 / F3 | order the men of your side within earshot: follow me, hold this ground, charge |
| X / 1 / 2 / wheel | change between missile weapon and sidearm |
| Hold left button (bow/crossbow) | draw and aim; release to loose. Bows tire if held too long; crossbows reload on their own |
| V | first person / over the shoulder |
| M | hold for the tactical map |
| Tab | hold for the scoreboard |
| N | skip the current training lesson |
| Esc | pause |

### Classes

| Crusaders | Saracens |
| --- | --- |
| **Knight** — arming sword, kite shield, mail and great helm | **Mamluk** — sabre, round shield, lamellar, spangenhelm |
| **Sergeant** — spear and shield, long reach | **Spearman** — spear and round shield |
| **Crossbowman** — crossbow and falchion | **Archer** — composite bow and dagger, quick |
| **Hospitaller** — great sword, heavy mail | **Ghulam** — bearded axe, mail |
| **Templar** (mounted) — warhorse, lance and kite shield | **Horse archer** (mounted) — Turkoman horse, composite bow, sabre |

The Saracens can also field a **Camel archer** (key 6 or `--team saracens --class camel`).
The dromedary has 210 health and gallops at 7.2 m/s. A horse has 160 health and reaches 9 m/s.

On horseback W and S set the pace, A and D rein the horse, Shift gallops and the mouse looks
freely. A Templar holds the left button at the gallop to couch his lance: it strikes whatever
its point meets, as hard as the horse is fast. Horses run down men afoot; kill the horse and
the rider is thrown.

### Battlefields

- **Horns of Hattin** (1187): a dry basalt plateau below the twin peaks, the springs of Kafr Hattin.
- **Arsuf** (1191): the coast road, the beach and the forest of Arsuf.
- **Siege of Acre** (1191): curtain walls and towers, the breach under the Accursed Tower, the market, the siege camp and its trebuchets.
- **Montgisard** (1177): green hills, olive groves, a chapel on the hill and the ford.
- **Wadi of Kerak** (1183): a basalt castle above a desert wadi, scree and a dry well.
- **Siege of Jerusalem** (1187): the Holy City on its hills, the breach by the Damascus Gate, the Tower of David, the Temple Mount; the Saracens attack from their camp below the Mount of Olives.
- **Jaffa** (1192) pits a beach landing against defenders on the Ramla road.
- **Beirut** (1197) links a hillside pass, a siege camp and a harbour district.

These are playable interpretations of historical locations. The layouts and fighting
are fictionalised. Historical context comes from the [account of the recapture of Jaffa](https://theses.gla.ac.uk/5727/1/2014charlandphd.pdf#page=63)
and the [campaign north to Beirut](https://en.wikipedia.org/wiki/Crusade_of_1197). Existing saves through Arsuf continue at Jaffa. To add a field,
append its ID to `MapId::ALL`, provide a seeded recipe, register its command-line name
and add a campaign briefing. Supply a 1280 × 720 JPEG in `assets/vistas` and register it in
`lobby::loading`. Refresh the image with the headless `--view vista` camera after building.
Place a battery near a friendly camp banner using the
layout builder. Its engines share targeting, damage and network replication. Run the
all-map navigation and layout tests to check both camps and the battery placement.


## Layout

```
crates/crusader-sim     the battle, independent of drawing: maps and terrain generation, layout
                        (walls, houses, tents, vegetation), physics adapter, soldiers and combat,
                        navigation flow fields, the soldiers' minds, banners, tickets and waves,
                        the training ground, and the wire format of inputs and snapshots
crates/crusader-server  the battle hosted on game-server (people take soldiers from bots, a field
                        rotation), serving it (dedicated or from the game), the server query
                        (LAN discovery, server list), and the client's connection
crates/crusader-client  the game: window and input, menus and HUD, the campaign, the tutorial,
                        the LAN and online pages and networked sessions, options (settings-core), scenery and props, the soldiers and
                        horses (glTF reader, materials, levels of detail), effects and sound
crates/crusader-melee   the strokes a weapon is swung in, the skeleton and the puppets: where every
                        joint of a soldier is for what he is doing, in the browser and on the desktop
art/figures             builds the soldiers' and horse's models, textures and skeleton
art/motion              cuts recorded motion into what the figures play (motion.bin)
scripts/                fetch-kits.sh (asset-tooling releases), import-textures.py (Poly Haven
                        sets from asset-tooling's canonical sources)
```

## Development

```sh
cargo test --release --workspace              # battles on every map, controls, cavalry, orders, tutorial, campaign, options, the wire, hosted matches, a game over loopback WebTransport
cargo clippy --workspace --all-targets
cargo run --release -p crusader-sim --example full_battle -- acre 48   # a whole battle, minute by minute
cargo build --release --locked --workspace
heavy --gpu target/release/crusader --demo --map acre      # watch: your soldier fights by its own brain
heavy --gpu target/release/crusader --screenshot out.png --map hattin --seconds 30 --view shoulder
heavy --gpu target/release/crusader --screenshot out.png --view lineup --pose ready   # every class, posed (idle, ready, swing, block, aim, ride, dead); one close up with --class
heavy --gpu target/release/crusader --screenshot out.png --class templar --view first  # from the saddle
heavy --gpu target/release/crusader --screenshot /dev/null --map acre --size 48 --seconds 32 --bench 90
heavy --gpu target/release/crusader --screenshot out.png --view scripted --seconds 60   # play through the real input path
heavy --gpu target/release/crusader --screenshot out.png --view duel --shots 12 --seconds 3   # two fighters, a strip of frames
cargo run --release -- --sound-check                  # play every cue, report decoding problems
```

`--view` is `map`, `vista`, `loading`, `lobby`, `first`, `shoulder`, `front`, `lineup`, `duel`, `duel-first`, `scripted`, `fire` (a
burning house in a besieged city), `training` (the tutorial, played by the soldier's own brain),
`lan` (hosts a game, joins it over the network and deploys) or `menu` (with `--page
main|battle|campaign|options|controls|lan|online`, `--campaign N` for a campaign at battle N, and
`CRUSADER_SERVERS=a,b` for the online list); `--map` is `hattin`, `arsuf`, `acre`, `montgisard`, `kerak`, `jerusalem`, `jaffa` or `beirut`; `--team
saracens`; `--class templar` (any class); `--hour own|dawn|noon|dusk|night|cycle`; `--size` soldiers per
army. Captures start with default options and step GPU particles every simulated frame.
Use `--quality low|medium|high` for screenshots and benchmarks. Medium is the default. `CRUSADER_FPS=1` prints the frame rate; `CRUSADER_ASSETS` names another
folder with the `kits` in it.

For pacing checks, run the `full_battle` example with a field and soldiers per side.
With seed 21, `acre 24`, `hattin 48`, `arsuf 80` and `jerusalem 24` lasted 26.2, 28.3,
28.4 and 28.9 minutes respectively. These are bot matches. Check how often human
teams can end a battle early by holding a majority before tuning the reserves again.
Keep new fields on the same formula in `Battle::new` and adjust the map’s ticket
weights for asymmetric starting positions.

For performance checks, build first and run GPU commands one at a time under
`heavy --gpu` on a shared workstation. The benchmark reports CPU frame building and
synchronous rendering plus readback separately. On timestamp-capable GPUs it also reports
median and p95 GPU pass times for the final fixed view with particles running. These timings
do not measure windowed FPS. Repeat with `--map hattin --size 96` for a larger open battle.
Soldiers far from every person move in strides: one physics sweep for four ticks of walking.
The radii, the stride and what ends it are the constants at the top of
`crates/crusader-sim/src/stride.rs`. After changing them, compare how battles go with
`cargo run --release -p crusader-sim --example outcomes -- 24 31 12`: every map, twelve seeds.

For CPU-only comparisons, `cargo test --release --locked -p crusader-sim --test battle
every_map_builds_and_runs -- --nocapture` prints tick costs and combat totals for all eight maps,
and `cargo run --release -p crusader-sim --example tick_time -- all 200` times the tick and prints
a fingerprint of the battle: two builds with the same fingerprint fought it alike to the bit.
A last argument sets the threads. Servers and browsers must agree as well: build the example for
`wasm32-wasip1` and run it with `node scripts/run-wasi.mjs <tick_time.wasm> all 200`.

The window and captures share the graphics presets in `display::configure`.
The camera follows a mounted soldier from farther back to keep the rider and the road visible.
In third person, allies fade when they pass between the camera and your soldier.
Distant ridges grow from the terrain boundary in `atmosphere.rs`. New maps use the same
boundary samples and coastline without extending the collision mesh. The daylight cloud
layer is a textured cap above the camera. The engine's physical sky lights the scene.

Every class is one model from `art/figures` with its arms and shield, on one skeleton; unused arms
are scaled away. `cue.rs` in the simulation tells what each soldier does as a `puppet::Cue`,
`crusader-melee` answers with one matrix a joint, and all parts of the figure share them. The
models and their textures are compiled into the program. Parts are named by material, and
`figures::wardrobe` says what each material is. Detail falls at 9 and 26 m (further on larger
screens); beyond that, poses are refreshed every second to fifth frame. In first person the head
is left out and the arms are carried higher (`Puppet::raised`); the blows stay where they strike.
Bodies keep the pose they come to rest in. Check new gear with `--view lineup`, close up with
`--class`, and in a moving battle.

A window that is hidden, minimised or on a locked or blanked screen is throttled by the
compositor (GNOME gives it about one frame a second); the game pauses with it. Measure frame
cost with `--bench`, or turn on the frame counter in the options while playing.

## Credits

Ground, masonry and rock surfaces: Poly Haven (CC0). Combat sounds: Kenney's Impact Sounds,
OpenGameArt's RPG Sound Pack and Battle Sound Effects, StumpyStrust's horn (all CC0). Fonts:
Noto Serif (OFL). Figures: made in this repository on MakeHuman's base mesh and skin texture (CC0), moved by recordings of the CMU motion capture database (mocap.cs.cmu.edu, created with funding from NSF EIA-0196217) and Quaternius' Universal Animation Libraries (CC0);
the horse's rig, gaits and tack: asset-tooling's greyhaven-mounts (CC0).

### Extending battle controls

Add an action with a stable ID and default inputs to its group in
`crates/crusader-client/src/bindings.rs`. Read it with `pressed` for a single command or
`held` for continuous input. The editor uses the same registry. In HUD and training
text, pass placeholders such as `{guard}` to `Bindings::hints` to show the current primary
binding. Keep slot order stable so saved profiles still refer to the same controls.

Use `--view first`, `--view map` or `--view menu --page controls` with `--screenshot`
to inspect the three views.
