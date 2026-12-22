// Builds the combat greybox into one HTML file that opens anywhere: node greybox/build.mjs
import { build } from "esbuild";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

process.chdir(fileURLToPath(new URL("..", import.meta.url)));
const run = (bin, args) => execFileSync(bin, args, { stdio: "inherit" });
const wasm = "../target/wasm32-unknown-unknown/release/crusader_greybox.wasm",
  out = "../target/greybox";
run("cargo", [
  "build",
  "--release",
  "-p",
  "crusader-greybox",
  "--target",
  "wasm32-unknown-unknown",
]);
run("wasm-bindgen", ["--target", "web", "--out-dir", out, wasm]);
const heard = "../crates/crusader-client/assets/sounds/",
  manifest = JSON.parse(readFileSync(heard + "manifest.json")),
  cues =
    "swing swing-heavy effort hit-mail hit-head hit-heavy pain block-shield block-steel parry shield-break kick death bow-loose crossbow-loose arrow-flesh arrow-shield arrow-ground draw-weapon hoof horse";
manifest.cues = Object.fromEntries(
  cues.split(" ").map((k) => [k, manifest.cues[k]]),
);
const sounds = { "manifest.json": btoa(JSON.stringify(manifest)) };
for (const { clips } of Object.values(manifest.cues))
  for (const file of clips)
    sounds[file] = readFileSync(heard + file).toString("base64");
const bundle = await build({
  entryPoints: ["greybox/main.js"],
  bundle: true,
  format: "esm",
  minify: true,
  write: false,
  alias: { wasm: "../target/greybox/crusader_greybox.js" },
  define: {
    WASM: JSON.stringify(
      readFileSync(out + "/crusader_greybox_bg.wasm").toString("base64"),
    ),
    SOUNDS: JSON.stringify(sounds),
    "import.meta.url": '""',
  },
});
const code = bundle.outputFiles[0].text.replaceAll("</script", "<\\/script");
mkdirSync("dist-greybox", { recursive: true });
const html = readFileSync("greybox/index.html", "utf8").replace(
  "/*GAME*/",
  () => code,
);
writeFileSync("dist-greybox/index.html", html);
// Beside the game's assets it can also dress the fighters.
if (existsSync("dist/figures")) writeFileSync("dist/greybox.html", html);
console.log("web/dist-greybox/index.html");
