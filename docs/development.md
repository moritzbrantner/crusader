# Development

Build with `cargo build --release --locked --workspace`. The commands below draw on the graphics
card: on a shared workstation run them one at a time.

## Looking at the game

```sh
crusader=target/release/crusader
$crusader --demo --map acre                                         # watch: your soldier fights by its own brain
$crusader --screenshot out.png --map hattin --seconds 30 --view shoulder
$crusader --screenshot out.png --class templar --view first          # from the saddle
$crusader --screenshot out.png --view lineup --pose ready            # every class, posed; one close up with --class
$crusader --screenshot out.png --view duel --shots 12 --seconds 3    # two fighters, a strip of frames
$crusader --screenshot out.png --view scripted --seconds 60          # play through the real input path
$crusader --screenshot out.png --map kerak --view near --of well,tower:2:20  # stand before things on the field
$crusader --screenshot /dev/null --map acre --size 48 --seconds 32 --bench 90
$crusader --sound-check                                              # play every cue, report decoding problems
```

| Option | Values |
| --- | --- |
| `--view` | `first`, `shoulder`, `front`, `map`, `vista`, `sea`, `fire` (a burning house in a besieged city), `lineup`, `duel`, `duel-first`, `scripted`, `training` (the tutorial, played by the soldier's own brain), `loading`, `lobby`, `lan` (hosts a game, joins it over the network and deploys), `near`, `menu` |
| `--of` | for `--view near`: props and blocks by name (`trebuchet`, `tent`, `wall`, …, or `arrow`), a picture of each, as `name:nth:metres away:metres up:degrees round from its front`; all but the name may be left out |
| `--page` | for `--view menu`: `main`, `battle`, `campaign`, `options`, `controls`, `lan`, `online` (its list: `CRUSADER_SERVERS=a,b`) |
| `--campaign N` | a campaign at battle N, for `--view menu` |
| `--map` | `hattin`, `arsuf`, `acre`, `montgisard`, `kerak`, `jerusalem`, `jaffa`, `beirut` |
| `--team` | `crusaders`, `saracens` |
| `--class` | `templar`, `horsearcher`, `camel`, … any class |
| `--pose` | for `--view lineup`: `idle`, `ready`, `swing`, `block`, `aim`, `ride`, `dead`; `--view near --pose throw --shots 12` lets a siege engine throw, in a strip of frames |
| `--hour` | `own`, `dawn`, `noon`, `dusk`, `night`, `cycle`; `--cycle-at 14` samples the cycle at that minute without advancing the battle |
| `--size`, `--seconds` | soldiers per army, seconds of fighting before the picture |
| `--quality` | `low`, `medium`, `high`; captures start with default options, medium |
| `--width`, `--height`, `--shots` | the picture's size, and how many |

The window and captures share the graphics presets in `display::configure`. Captures step GPU
particles every simulated frame.

## Measuring

`--bench N` reports CPU frame building and synchronous rendering plus readback separately. On
timestamp-capable GPUs it also reports median and p95 GPU pass times for the final fixed view with
particles running. These timings do not measure windowed FPS. Repeat with `--map hattin --size 96`
for a larger open battle. In the window, turn on the frame counter in the options. A window that
is hidden, minimised or on a locked or blanked screen is throttled by the compositor (GNOME gives
it about one frame a second); the game pauses with it.

For the CPU alone, `cargo test --release --locked -p crusader-sim --test battle
every_map_builds_and_runs -- --nocapture` prints tick costs and combat totals for all maps.

## Comparing battles between builds

`cargo run --release -p crusader-sim --example tick_time -- all 200` times the tick and prints a
fingerprint of the battle: two builds with the same fingerprint fought it alike to the bit. A last
argument sets the threads. Servers and browsers must agree as well: build the example for
`wasm32-wasip1` and run it with `node scripts/run-wasi.mjs <tick_time.wasm> all 200`.

Soldiers far from every person move in strides: one physics sweep for four ticks of walking. The
radii, the stride and what ends it are the constants at the top of
`crates/crusader-sim/src/stride.rs`. After changing them, compare how battles go with
`cargo run --release -p crusader-sim --example outcomes -- 24 31 12`: every map, twelve seeds.

For pacing, `cargo run --release -p crusader-sim --example full_battle -- acre 48` fights a whole
battle, minute by minute. With seed 21, `acre 24`, `hattin 48`, `arsuf 80` and `jerusalem 24` lasted
26.2, 28.3, 28.4 and 28.9 minutes. These are bot matches: check how often human teams can end a
battle early by holding a majority before tuning the reserves again.

## Looking for soldiers who hang in the air

`cargo run --release -p crusader-sim --example airborne -- seeds=3 minutes=5 threads=2` fights every
map with a few soldiers a side driven by a script that runs at walls, props, slopes, other soldiers
and the field's edge, and jumps there. It lists everybody who was off the ground for more than
1.5 s without falling, with what stands at the spot. The `all` row of its totals sums up: the
seconds anybody hung, the seconds anybody stood on something the physics calls no ground (a
crate's edge, another man), and the seconds anybody was faster than 25 m/s, which no horse is.
`people=0` leaves the bots alone, `script=seek tough=1 people=8` presses harder, `trace=ID
from=TICK to=TICK` prints one soldier tick by tick; the file's head has the rest.

## How the field is drawn

Distant ridges grow from the terrain boundary in `atmosphere.rs`; they use the same boundary
samples and coastline without extending the collision mesh. The daylight cloud layer is a textured
cap above the camera, and the engine's physical sky lights the scene. To tune the daylight cycle,
change the timed presets in `daylight::lighting_for` and compare the same view with
`--cycle-at 14`, `15` and `16`.

Tents, palisades, goods, palms and siege engines are pieces of `assets/scenery/kit.glb`, which
`art/scenery` builds for the desktop and the browser. `kit.rs` reads them, `furnish.rs` stands them
where the layout says, and `kit::Stands` keeps each at the level of detail its distance asks for.
Trees, bushes and rocks come from kit-nature's kits, at the builds `assets/kits/*.pin.json` name; the scenery kit's stand in when those are
not fetched. The engines' moving parts are placed by `crusader_cues::engines`, for both clients,
from the time since the simulation launched a stone. The simulation lays out camps without a
look at the engines; `crusader_cues::camp` says how a tent that stands partly in one is drawn.

What is ridden is in `figures/mounts.rs`: the warhorse of `art/figures`, and the dromedary of the
`levant-mounts` kit, whose descriptor names its gaits' speeds and the joint and place of its
saddle. A gait's clip runs as fast as the animal goes, so its feet hold the ground; the saddle's
joint lifts, shifts and rolls the rider. Without the kit camel archers ride the horse.

City walls, towers and keeps are laid in `masonry.rs` round the simulation's own boxes: one strip a
course, cut at the joints of the scenery kit's photographed walls (`ASHLAR_BEDS` and its kin; find
them again when `art/scenery/textures.py` changes those pictures), so no pattern repeats. Corner
stones, ledges and arches are the kit's cut stones merged into the same meshes; merlons, loops,
corbels and hoardings are `Stands`. Gates, hoardings and brattices are drawn only: nothing of them
blocks, so they stay above a rider's lance.

The camera follows a mounted soldier from farther back to keep the rider and the road visible. In
third person, allies fade when they pass between the camera and your soldier.

Every class is one model from `art/figures` with its arms and shield, on one skeleton; unused arms
are scaled away. `crusader-cues` turns each soldier into a `puppet::Cue`, for the desktop and the
browser alike, `crusader-melee` answers with one matrix a joint, and all parts of the figure share
them. The models and their textures are compiled into the program. Parts are named by material,
and `figures::wardrobe` in the client says what each material is. Detail falls at 9 and 26 m
(further on larger screens); beyond that, poses are refreshed every second to fifth frame. In
first person the head is left out and the arms are carried higher (`Puppet::raised`); the blows
stay where they strike. Bodies keep the pose they come to rest in. Check new gear with
`--view lineup`, close up with `--class`, and in a moving battle.

## Adding a field

Append its ID to `MapId::ALL`, provide a seeded recipe, register its command-line name in
`MapId::named` and add a campaign briefing. Keep it on the formula for tickets in `Battle::new` and
adjust the map's ticket weights for asymmetric starting positions. Supply a 1280 × 720 JPEG in
`assets/vistas` and register it in `lobby::loading`; refresh the image with the headless
`--view vista` camera after building. Place a battery near a friendly camp banner using the layout
builder; its engines share targeting, damage and network replication. Run the all-map navigation
and layout tests to check both camps and the battery placement.

## Adding a control

Add an action with a stable ID and default inputs to its group in
`crates/crusader-client/src/bindings.rs`. Read it with `pressed` for a single command or `held` for
continuous input. The editor uses the same registry. In HUD and training text, pass placeholders
such as `{guard}` to `Bindings::hints` to show the current primary binding. Keep slot order stable
so saved profiles still refer to the same controls. Inspect `--view first`, `--view map` and
`--view menu --page controls`.
