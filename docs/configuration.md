# Configuration

What a player chooses is in the game's options and kept in `options.json`. Everything else is
set by the environment variables below; none is needed to play.

## Dedicated server

Read by `crusader_server::settings`. A value that cannot be used stops the server with a
message that names the variable.

| Variable | Default | |
| --- | --- | --- |
| `CRUSADER_NAME` | `Crusader server` | the name in server lists |
| `CRUSADER_PORT` | `4433` | UDP port of the game, 1 to 65534; queries are answered on the next port |
| `CRUSADER_BIND` | every IPv4 address | the one IP address to listen on, for the game and the queries; the search on a local network, a broadcast, does not reach a server bound to one |
| `CRUSADER_MAPS` | every field | the rotation, comma-separated: `hattin,arsuf,acre,montgisard,kerak,jerusalem,jaffa,beirut` |
| `CRUSADER_HOUR` | `cycle` | `own`, `dawn`, `noon`, `dusk`, `night` or `cycle` |
| `CRUSADER_ARMY` | `40` | soldiers per army in the field, 2 to 200 |
| `CRUSADER_DIFFICULTY` | `0.4` | how well the bots fight, 0 to 1 |
| `CRUSADER_CERT_PEM`, `CRUSADER_KEY_PEM` | unset | the files of a CA-signed certificate and its key, both or neither; without them the server makes a self-signed certificate whose hash clients pin from the query |
| `CRUSADER_STATE_DIR` | `crusader-server` in the working directory | where a self-signed certificate is written |

## Desktop game

| Variable | Default | |
| --- | --- | --- |
| `CRUSADER_HOME` | `$XDG_CONFIG_HOME/crusader`, else `~/.config/crusader` | options, campaign, crash log and the certificate of hosted games |
| `CRUSADER_ASSETS` | the client crate's `assets` | the folder with the `kits` in it that `scripts/fetch-kits.sh` fetches |
| `CRUSADER_FPS` | unset | set: prints the frame rate |
| `CRUSADER_SERVERS` | the saved list | comma-separated addresses for `--view menu --page online` screenshots |
| `CRUSADER_EV` | `0` | exposure steps added to every field's lighting |
| `CRUSADER_TONEMAP` | Tony McMapface | `agx` or `aces` |
| `CRUSADER_NOFOG` | unset | set: draws without the haze |

## Fetching and building assets

| Variable | Default | |
| --- | --- | --- |
| `KIT_DEST` | `crates/crusader-client/assets/kits` | where `scripts/fetch-kits.sh` puts the kits |
| `WORLDGEN_KITS` | `../worldgen/apps/web-three/public/kits` | a worldgen checkout's kits, copied instead of downloaded when they are there |
| `WITH_MOUNTS` | `0` | `1`: also fetches the horse's kit, which `art/figures` builds from |
| `CRUSADER_WEB_ONLY` | `0` | `1`: fetches nothing; the browser game needs no kits |
| `CRUSADER_ART_CACHE` | `$XDG_CACHE_HOME/crusader-art`, else `~/.cache/crusader-art` | downloads and intermediate files of `art/figures`, `art/motion` and `art/scenery` |
| `CRUSADER_AUDIO_CACHE` | `$XDG_CACHE_HOME/crusader-audio`, else `~/.cache/crusader-audio` | the recordings `art/audio` builds from |
| `CRUSADER_KIT_RAW` | `kit.raw.glb` in the art cache | the scenery kit between `kit.py` and `pack.sh` |
| `GLTF_TRANSFORM` | `npx --yes @gltf-transform/cli@4.5.1` | the command `art/scenery/pack.sh` compresses with |
| `NEDO` | `$XDG_CACHE_HOME/nedo`, else `~/.cache/nedo` | the cloth solver `art/figures/drape.sh` runs |
| `CRUSADER_GPU_LOCK` | unset | a command `drape.sh` runs the solver under, to have the graphics card alone |

`art/scenery/viewer/shots.mjs` takes `PLAYWRIGHT` (path of the `playwright` package), `CHROMIUM`
(a browser to use instead of Playwright's), `W` and `H` (picture size, 1280 × 800) and `QUERY`
(added to the viewer's address).
