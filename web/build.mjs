import { build } from "esbuild";
// Builds the game and the combat greybox beside it: npm run build
import {
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  rmSync,
  statSync,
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
for (const name of ["index.html", "game.css", "icon.svg", "preview.jpg"])
  copy(name);
copy("greybox/index.html", "greybox.html");
copy("node_modules/three/LICENSE", "THREE-LICENSE.txt");
for (const name of [
  "figures",
  "scenery",
  "sounds",
  "vistas",
  "fonts/NotoSerifDisplay-Bold.ttf",
  "fonts/LICENSE.md",
])
  copy(source + "/" + name, name);
// What the battle waits for, for the loading bar: the address it is asked for by, and its bytes.
const sizes = {};
for (const folder of ["figures", "scenery", "wasm"])
  for (const file of readdirSync(`${dest}/${folder}`)) {
    if (!/\.(glb|webp|wasm)$/.test(file)) continue;
    // A surface is a colour and a detail image, asked for together (texture-layers.js).
    const surface = file.replace(/(_d)?\.webp$/, "");
    const pair = existsSync(`${dest}/${folder}/${surface}_d.webp`);
    const name = `${folder}/${pair ? surface : file}`;
    sizes[name] =
      (sizes[name] ?? 0) + statSync(`${dest}/${folder}/${file}`).size;
  }
await build({
  entryPoints: {
    start: "start.js",
    game: "main.js",
    greybox: "greybox/main.js",
    "texture-worker": "texture-worker.js",
  },
  bundle: true,
  format: "esm",
  outdir: dest,
  external: ["./wasm/crusader_web.js", "./game.js"],
  define: { SIZES: JSON.stringify(sizes) },
  minify: true,
  legalComments: "linked",
});
