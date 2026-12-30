# Levant mounts

A one-humped riding camel with the tack of a mounted archer, for games set in the Levant ([#1208](https://github.com/moritzbrantner/asset-tooling/issues/1208)). Crusader's camel archers ride it. The animal animation kit has a camel for zoos, with two humps, seen from a path: this one is looked at from its own saddle.

Built to the [kit standard](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/kit-standard.md).


## Build

```sh
ASSET_TOOLING_BLENDER=<blender> bun kits/levant-mounts.ts
```

It takes about a minute and a half and needs KTX-Software's `ktx`. All of it is original work.

| Recipe | Makes |
| --- | --- |
| [`levant_dromedary.py`](recipes/levant_dromedary.py) | the animal: one surface through measured rings, the legs grown from openings in the flanks, its weights, coat and movements |
| [`levant_tack.py`](recipes/levant_tack.py) | the tack, laid on that surface |

The rig, the gait tables, the behaviours and the bakes are the [animal animation kit](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/animal-animations.md)'s own modules, declared as inputs.

## `levant-mounts.dromedary`

| | |
| --- | --- |
| Size | 1.88 m to the hump, 3 m from muzzle to tail, 430 kg |
| `dromedary` | the animal, 1,974 triangles, one material |
| `tack` | blanket, saddle with pommel and cantle, girths, breast strap, crupper, stirrups, bags, halter and rein, 3,414 triangles, one material |
| Skeleton | `hoofed-quadruped`, 29 joints, shared by both nodes: draw either or both |
| Textures | for each node a colour, a normal and an occlusion-roughness-metal map of 1024 px as KTX2 |

Metres, +Y up, looking along +Z, the origin on the ground at the middle of the standing animal. No LODs are packed: a consumer simplifies the nodes for its own distances.

### Clips

A camel paces: `Trot` moves both legs of a side together, which rolls the rider from side to side, and `Walk` is an amble. Feet hold the ground within 3 mm when the consumer moves the root at the clip's speed.

| Gait | Speed |
| --- | --- |
| `Walk` | 1.53 m/s |
| `Trot` | 3.52 m/s |
| `Canter` | 5.22 m/s |
| `Gallop` | 8.29 m/s |

`phaseSeconds` in the catalogue lines the gaits up for a blend. At other speeds play a gait at `speed / metresPerSecond`.

Also `Idle`, `LookAround`, `Eat`, `Call`, `LieDown`, `Rest`, `GetUp`, `WalkStart`, `WalkStop`, `WalkBack`, `WalkLeft`, `WalkRight`, `TurnLeft`, `TurnRight`, `Startle`, `Flee`, `HitLeft`, `HitRight`, `Death`, `EarFlick` and `TailSwish`. The attached `animation-catalogue` has lengths, loops and contacts.

### Rider

The descriptor (`levant-mounts-descriptor`) names a joint and a place at rest for each socket. In a clip the socket is the joint's matrix times its inverse at rest times that place.

| Socket | Joint | At rest |
| --- | --- | --- |
| `seat` | `Chest` | 0, 1.50, 0.30: the underside of the rider's hips, in front of the hump |
| `stirrupLeft`, `stirrupRight` | `Chest` | ±0.35, 0.83, 0.43 |
| `rein` | `Chest` | 0, 1.55, 0.53: where the rein ends, over the pommel |
| `muzzle` | `Head` | 0, 1.55, 1.67 |
| `back` | `Spine` | 0, 1.29, −0.20 |

The head is carried low, so an archer in the saddle shoots over it.
