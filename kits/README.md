# The models

What Crusader shows from Blender is made here, and only Crusader uses it.

| Kit | What it is | Built by |
| --- | --- | --- |
| [`levant-mounts`](levant-mounts.md) | a riding dromedary with an archer's tack, its walk, pace and gallop | `levant-mounts.ts` |

The recipes are in `recipes/`, the finished models in `../assets/kits/<name>`. Nobody needs Blender to build or play the game.

## Changing a model

[asset-tooling](https://github.com/moritzbrantner/asset-tooling) is the tool: a checkout beside this repository, with `bun install` done, Blender (`mise run setup:blender` there) and KTX-Software's `ktx`.

```sh
ASSET_TOOLING_BLENDER=<blender> bun kits/levant-mounts.ts
```

That builds in `target/kits/levant-mounts`, checks what the kit may cost, and writes `assets/kits/levant-mounts`. Commit the recipe and the models together. Files there are named by their contents, so a changed piece adds only itself. Do not commit pictures of the models.

`ASSET_TOOLING_BLENDER=<blender> bun test --timeout 120000 kits/test/<name>.test.ts` builds a kit and checks it. CI does not run it.

The animal's rig, gaits and bakes come from the animal animation kit's modules in asset-tooling, which are not copied here. `scripts/fetch-kits.sh` puts the kit where the desktop game reads it.

Soldiers, horses, scenery and sounds are made in `art/`. Trees, bushes, rocks and houses are not here: other games use them too, so they are releases.
