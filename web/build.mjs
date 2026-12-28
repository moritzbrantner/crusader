import { build } from "esbuild";
// Builds the game and the combat greybox beside it: npm run build
import { cpSync, mkdirSync, rmSync } from "node:fs";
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
for (const name of ["index.html", "game.css", "couch.html", "couch.css"])
  copy(name);
copy(
  "node_modules/@moritzbrantner/phone-controller/web/split-screen.css",
  "split-screen.css",
);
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
await build({
  entryPoints: {
    game: "main.js",
    couch: "couch.js",
    "couch-battle": "couch-battle.js",
    greybox: "greybox/main.js",
    "texture-worker": "texture-worker.js",
  },
  bundle: true,
  format: "esm",
  outdir: dest,
  external: ["./wasm/crusader_web.js", "./couch-battle.js"],
  minify: true,
  legalComments: "linked",
});
