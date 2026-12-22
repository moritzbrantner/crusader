import { build } from "esbuild";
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
for (const name of ["index.html", "game.css"]) copy(name);
copy("node_modules/three/LICENSE", "THREE-LICENSE.txt");
for (const name of [
  "figures",
  "scenery",
  "sounds",
  "vistas/hattin.jpg",
  "fonts/NotoSerifDisplay-Bold.ttf",
  "fonts/LICENSE.md",
])
  copy(source + "/" + name, name);
await build({
  entryPoints: { game: "main.js", "texture-worker": "texture-worker.js" },
  bundle: true,
  format: "esm",
  outdir: dest,
  external: ["./wasm/crusader_web.js"],
  minify: true,
  legalComments: "linked",
});
// The combat greybox, beside the assets it dresses its fighters from.
await import("./greybox/build.mjs");
