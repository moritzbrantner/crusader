# Crusader — Battles of Outremer

A first-person battle game of the crusades. You fight as one soldier in a battle of a hundred
or more: Battlefront's conquest (banners to take and hold, reinforcement tickets to bleed) with
Mount & Blade's directional melee (choose the side of every blow with the mouse, block it on
the right side, kick through a shield wall), crossbows and composite bows, on six generated
battlefields of the Levant.

![Melee before the walls of Acre](docs/screenshots/melee.jpg)

| | |
| --- | --- |
| ![A Templar couches his lance](docs/screenshots/cav.jpg) | ![A Turkoman horse archer draws at the canter](docs/screenshots/ha.jpg) |
| ![Every class with its arms raised to block: painted kite and round shields](docs/screenshots/lineup.jpg) | ![The main menu over a live battle](docs/screenshots/menu.jpg) |
| ![Acre burning: terraced houses, domes, the market and the Sultan's banner](docs/screenshots/city.jpg) | |

Built on the owner's stack:

| Layer | From | Used for |
| --- | --- | --- |
| Physics | [physics-engine](https://github.com/moritzbrantner/physics-engine) | the terrain heightfield, walls and trunks; every soldier a character capsule moved in one `move_characters` batch per tick; scenery rays for missiles and glancing blows |
| Rendering | [render-engine](https://github.com/moritzbrantner/render-engine) | PBR with cascaded sun shadows, the physical sky, distance fog, drifting cloud shadows, the layered (splat-mapped, hex-tiled) ground material, GPU-generated grass, the sea's water material, foliage wind and translucency, GPU skinning, GPU particles (blood, sparks, dust, smoke), the HUD overlay |
| Kits | render-engine-kits | asset-tooling kits read into the engine: KTX2 (Basis) textures, LOD chains, foliage presets |
| Assets | [asset-tooling](https://github.com/moritzbrantner/asset-tooling) | the humanoid figure (rig, knight/soldier/monk outfits, 200 clips incl. riding), humanoid-equipment arms and shields, the greyhaven warhorse with its gaits and tack, greyhaven oaks, woodland bushes and limestone rocks (through render-engine-kits, with LOD chains and the foliage treatment), the sandstone kit's wall, window, door and corner modules for the houses, Poly Haven ground and masonry surfaces, Kenney/OpenGameArt combat sounds |
| Procedural | [rust-kernels](https://github.com/moritzbrantner/rust-kernels) | `noise-kernels` simplex fields and `hash-kernels` keys shaping each battlefield |
| Audio | [game-audio](https://github.com/moritzbrantner/game-audio) | the spatial sound director on kira, its volume buses for the options |
| Settings | [settings](https://github.com/moritzbrantner/settings) | `settings-core`: the options, your name, your servers and the campaign declared, validated, versioned and saved atomically |
| Networking | [game-server](https://github.com/moritzbrantner/game-server) | server-authoritative matches over WebTransport (HTTP/3, QUIC datagrams): admission, command sequencing, snapshot fragmentation, reconnects within a grace window, graceful drain |

**Status: alpha (0.3).** A tutorial, a campaign and skirmishes alone, and battles with others on
the local network or on servers. Balance, content and polish are still moving; see
[CHANGELOG.md](CHANGELOG.md).

## Play

```sh
scripts/fetch-humanoid.sh      # once: soldiers, arms, horse, trees and rocks (about 45 MB of asset-tooling releases)
cargo run --release
```

Without them the game still runs, with simpler procedural soldiers and plants and riders afoot;
the main menu says so.

The main menu offers:

- **Tutorial**: ten short lessons on the training ground at Montgisard: running and jumping,
  closing with a straw man, striking from every side, kicking, blocking a sparring partner's
  blows, a bout, the crossbow (or bow) at range, riding at the gallop, the couched lance (or
  arrows from the saddle), and orders to your men. A panel says what to do and counts your
  progress; N skips a lesson. Start here.
- **Campaign**: the six battles of the wars of Outremer in historical order, from Montgisard
  (1177) to Arsuf (1191), for the Cross or for the Sultan. Each opens with a briefing for your
  side. Win to march on; the hosts grow larger and the enemy more seasoned. Progress is saved
  the moment a battle is decided.
- **Skirmish**: one battle against the bots on any field, either side, any army size, the
  enemy's mettle and the hour (the field's own light, dawn, noon, dusk, or night by moon and
  brazier light).
- **Local network**: host a battle from the game (the skirmish page's field first, then the
  others in turn) and join it, or join one hosted elsewhere on the network: games are found by
  themselves.
- **Online**: keep a list of servers by address; each is asked what it is playing (field,
  people, ping) every few seconds, and Join takes you in.
- **Options**: master and effects volume, mouse sensitivity and inversion, field of view,
  graphics quality (grass and shadow reach) and a frame counter. Also in the pause menu.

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

It serves WebTransport on UDP 4433 (`CRUSADER_PORT`) and answers queries on the next port; see
the top of `crates/crusader-server/src/bin/crusader-server.rs` for every setting. Without
`CRUSADER_CERT_PEM`/`CRUSADER_KEY_PEM` it makes a self-signed certificate whose hash the query
publishes and clients pin. A game hosted from the client does the same; to play it across the
internet, forward UDP 4433 and 4434 to the host. The query (`crusader_server::query`) is one
padded datagram each way, so it cannot amplify traffic.

In battle, take and hold the banners to bleed the enemy's reinforcements. When you fall, choose
a class and a place to deploy (your camp or any banner you hold that no enemy stands on) and go
again while your side has reinforcements. In the besieged cities of Acre and Jerusalem houses
burn, and their smoke rises over the walls.

Options, your name and servers, the last menu choices and the campaign are kept in
`~/.config/crusader/`
(`$XDG_CONFIG_HOME/crusader`, or `$CRUSADER_HOME`) as `options.json` and `campaign.json`. A file
that cannot be read is moved aside as `*.unreadable` rather than overwritten. If the game
crashes it writes `crash.log` there.

### Controls

| | |
| --- | --- |
| Mouse | look |
| W A S D | move; Shift runs; Space jumps |
| Left button | **strike**: move the mouse toward a side (left, right, up for overhead, down for a thrust), then hold to wind the blow and release to strike. A fully wound blow lands harder; running into it adds weight |
| Right button | **block**: a shield stops any blow from the front until it splinters (axes, maces and great swords hew shields apart; the thin bar over your health); without one, block toward the side the blow comes from (the red marker by the crosshair) |
| F (or E) | kick: breaks a blocking enemy's guard |
| F1 / F2 / F3 | order the men of your side within earshot: follow me, hold this ground, charge |
| X / 1 / 2 / wheel | change between missile weapon and sidearm |
| Hold left button (bow/crossbow) | draw and aim; release to loose. Bows tire if held too long; crossbows reload on their own |
| V | first person / over the shoulder |
| Tab | the roll of the fallen |
| Esc | pause |

### Classes

| Crusaders | Saracens |
| --- | --- |
| **Knight** — arming sword, kite shield, mail and great helm | **Mamluk** — sabre, round shield, lamellar, spangenhelm |
| **Sergeant** — spear and shield, long reach | **Spearman** — spear and round shield |
| **Crossbowman** — crossbow and falchion | **Archer** — composite bow and dagger, quick |
| **Hospitaller** — great sword, heavy mail | **Ghulam** — bearded axe, mail |
| **Templar** (mounted) — warhorse, lance and kite shield | **Horse archer** (mounted) — Turkoman horse, composite bow, sabre |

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
                        the LAN and online pages and networked sessions, options (settings-core), scenery and props, the humanoid troops
                        (glTF loader, clips, sockets), procedural fallback figures, effects and
                        sound
scripts/                fetch-humanoid.sh (asset-tooling releases), import-textures.py (Poly Haven
                        sets from asset-tooling's canonical sources)
```

## Development

```sh
cargo test --release --workspace              # battles on every map, controls, cavalry, orders, tutorial, campaign, options, the wire, hosted matches, a game over loopback WebTransport
cargo clippy --workspace --all-targets
cargo run --release -p crusader-sim --example full_battle -- acre 48   # a whole battle, minute by minute
cargo run --release -- --demo --map acre      # watch: your soldier fights by its own brain
cargo run --release -- --screenshot out.png --map hattin --seconds 30 --view shoulder
cargo run --release -- --screenshot out.png --view lineup --pose ready   # every class, posed (idle, ready, swing, block, aim, ride)
cargo run --release -- --screenshot out.png --class templar --view first  # from the saddle
cargo run --release -- --screenshot /dev/null --seconds 30 --bench 120   # frame cost
cargo run --release -- --screenshot out.png --view scripted --seconds 60   # play through the real input path
cargo run --release -- --screenshot out.png --view duel --shots 12 --seconds 3   # two fighters, a strip of frames
cargo run --release -- --sound-check                  # play every cue, report decoding problems
```

`--view` is `first`, `shoulder`, `front`, `lineup`, `duel`, `duel-first`, `scripted`, `fire` (a
burning house in a besieged city), `training` (the tutorial, played by the soldier's own brain),
`lan` (hosts a game, joins it over the network and deploys) or `menu` (with `--page
main|battle|campaign|options|lan|online`, `--campaign N` for a campaign at battle N, and
`CRUSADER_SERVERS=a,b` for the online list); `--map` is `hattin`, `arsuf`, `acre`, `montgisard`, `kerak` or `jerusalem`; `--team
saracens`; `--class templar` (any class); `--hour dawn|noon|dusk|night`; `--size` soldiers per
army. Captures use the default options, not yours, and step the GPU particles every simulated
frame. `CRUSADER_FPS=1` prints the frame rate; `CRUSADER_ASSETS` points at another humanoid
folder.

A window that is hidden, minimised or on a locked or blanked screen is throttled by the
compositor (GNOME gives it about one frame a second); the game pauses with it. Measure frame
cost with `--bench`, or turn on the frame counter in the options while playing.

## Credits

Ground, masonry and rock surfaces: Poly Haven (CC0). Combat sounds: Kenney's Impact Sounds,
OpenGameArt's RPG Sound Pack and Battle Sound Effects, StumpyStrust's horn (all CC0). Fonts:
Noto Serif (OFL). Figures, outfits, clips and arms: asset-tooling's humanoid releases.
