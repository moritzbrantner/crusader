# Scenery art

The environment art of the browser and the desktop game, from source to
`crates/crusader-client/assets/scenery`. The desktop draws the kit's goods, tents, palisades, siege
engines, palms, cut stones and wall surfaces; its houses and ground are its own.

```sh
python3 fetch.py       # CC0 sources into ~/.cache/crusader-art (91 MB; CRUSADER_ART_CACHE moves it)
python3 textures.py    # graded texture layers and manifest.json
python3 foliage.py     # the leaf atlas
blender -b --factory-startup --python kit.py   # the kit, uncompressed, in the cache
./pack.sh              # quantised and meshopt-compressed kit.glb (glTF-Transform 4.5)
```

The Python scripts need numpy, scipy and Pillow. Blender 5.3 runs headless; `kit.py` renders
nothing. Everything is seeded, so the same sources give the same assets.

- `sources.json` names each texture layer, its Poly Haven source, its size in metres and its
  mean colour. The order is the layer order in the client's texture arrays. `meshlib.LAYERS`
  must list the surfaces in the same order.
- `kit.py` holds one function per piece. A piece named `well` with two levels of detail
  exports the nodes `well.0` and `well.1`. Pieces are in metres, y up, front toward +z.
- The siege engines' moving parts are pieces of their own, about their axles.
  `crates/crusader-cues/src/engines.rs` holds the same measures and moves them.
- `meshlib.py` builds meshes, bakes occlusion into vertex colours and writes the glTF.

## Vertex format

Solid parts keep their uv in metres as `uv / 64 + 0.5`. Colour is tint times occlusion,
divided by 1.25. Alpha is the surface layer, plus 64 where cloth takes the instance's dye.
Leaf cards map to the 4 × 4 cells of `foliage.webp`, and alpha is how far the wind moves them.
The kit is made for `web/surfaces.js` and the desktop's `kit.rs`; other viewers show its shapes but not its surfaces.

## Looking at it

`viewer/shots.mjs` stages any map, light and camera on the real GPU and writes JPEGs or frame
times. Build `web/dist` first.

```sh
echo '[{"name":"acre","map":2,"light":1,"empty":true,"eye":[-52,1.7,-48],"look":[-70,2.5,-66]}]' > /tmp/s.json
PLAYWRIGHT=/path/to/node_modules/playwright node viewer/shots.mjs /tmp/out /tmp/s.json
```

Heights in `eye` and `look` are above the ground. `emit` throws effects, `bench` measures.
