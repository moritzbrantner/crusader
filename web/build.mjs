import { build } from "esbuild";
import {
  cpSync,
  mkdirSync,
  rmSync,
  readFileSync,
  writeFileSync,
} from "node:fs";
import { execFileSync } from "node:child_process";

const dest = "dist",
  source = "../crates/crusader-client/assets";
const run = (bin, args) => execFileSync(bin, args, { stdio: "inherit" });
run("cargo", [
  "build",
  "--locked",
  "--release",
  "-p",
  "crusader-web",
  "--target",
  "wasm32-unknown-unknown",
]);
rmSync(dest, { recursive: true, force: true });
mkdirSync(dest);
run("wasm-bindgen", [
  "--target",
  "web",
  "--out-dir",
  "dist/wasm",
  "../target/wasm32-unknown-unknown/release/crusader_web.wasm",
]);
const copy = (from, to = from) =>
  cpSync(from, dest + "/" + to, { recursive: true });
for (const name of ["index.html", "game.css"]) copy(name);
copy("node_modules/three/examples/jsm/libs/basis", "basis");
copy("node_modules/three/LICENSE", "THREE-LICENSE.txt");
for (const name of [
  "sounds",
  "vistas",
  "kits/greyhaven-mounts",
  "humanoid/equipment",
  "fonts/NotoSerifDisplay-Bold.ttf",
  "fonts/LICENSE.md",
  "textures/LICENSE.md",
  "textures/sand.jpg",
  "textures/sand_n.jpg",
  "textures/planks.jpg",
  "textures/ashlar.jpg",
  "textures/drygrass.jpg",
])
  copy(source + "/" + name, name);
// Include only the selected tree LOD and its resource closure.
const tree = "kits/greyhaven-trees/scenes/greyhaven-trees.kit.oak-young/";
copy(source + "/" + tree + "lod1.gltf", tree + "lod1.gltf");
const oak = JSON.parse(readFileSync(source + "/" + tree + "lod1.gltf"));
for (const item of [...oak.buffers, ...oak.images])
  if (item.uri) copy(source + "/" + tree + item.uri, tree + item.uri);
const fig = source + "/humanoid/figure/",
  prefix = "humanoid.ranger.male.";
for (const name of [
  "base",
  "sword",
  "strike",
  "defend",
  "ready",
  "crossbow",
  "bow-upper",
  "ride",
  "hit",
])
  copy(fig + prefix + "clips." + name + ".glb", name + ".glb");
copy(fig + prefix + "default.humanoid-sockets.json", "sockets.json");
for (const name of [
  prefix + "outfit.knight",
  prefix + "outfit.soldier",
  "armor.knight.default",
  "armor.soldier.default",
]) {
  const doc = JSON.parse(readFileSync(fig + name + ".gltf"));
  // The native loader includes every skinned part. Some exports leave the merged body outside the scene.
  const children = new Set(doc.nodes.flatMap((n) => n.children ?? []));
  const roots = doc.scenes[0].nodes;
  doc.nodes.forEach((n, i) => {
    if (n.mesh !== undefined && !children.has(i) && !roots.includes(i))
      roots.push(i);
  });
  for (const item of [...doc.buffers, ...(doc.images ?? [])])
    if (item.uri) copy(fig + item.uri, item.uri);
  writeFileSync(dest + "/" + name + ".gltf", JSON.stringify(doc));
}
await build({
  entryPoints: ["main.js"],
  bundle: true,
  format: "esm",
  outfile: "dist/game.js",
  external: ["./wasm/crusader_web.js"],
  minify: true,
  legalComments: "linked",
});
