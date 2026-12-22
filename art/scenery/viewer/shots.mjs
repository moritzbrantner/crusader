// Takes pictures of the scenery in headless Chromium on the real GPU.
//
//   node shots.mjs OUT_DIR shots.json     (PLAYWRIGHT=path/to/node_modules/playwright)
//
// shots.json: [{ "name", "map", "arena", "light", "eye", "look", ... }] as viewer.js reads
// them; "bench": true measures frame time instead. Build web/dist first. Wrap in heavy --gpu.
import { createServer } from "node:http";
import { readFileSync, writeFileSync, mkdirSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url)),
  web = resolve(here, "../../../web");
const require = createRequire(web + "/");
const { build } = require("esbuild");
const { chromium } = createRequire(import.meta.url)(
  process.env.PLAYWRIGHT ?? "playwright",
);
const [out, list] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const shots = JSON.parse(readFileSync(list));
const bundle = await build({
  entryPoints: [here + "/viewer.js"],
  bundle: true,
  format: "esm",
  write: false,
  external: ["./wasm/crusader_web.js"],
  nodePaths: [web + "/node_modules"],
});
const page_ = `<!doctype html><style>*{margin:0}canvas{width:100vw;height:100vh;display:block}</style><canvas></canvas><script type="module" src="viewer.js"></script>`;
const types = {
  ".js": "text/javascript",
  ".wasm": "application/wasm",
  ".json": "application/json",
  ".html": "text/html",
};
const assets = resolve(web, "../crates/crusader-client/assets/scenery");
const server = createServer((q, r) => {
  const path = decodeURIComponent(q.url.split("?")[0]);
  try {
    if (path === "/viewer.js")
      return r
        .setHeader("content-type", types[".js"])
        .end(bundle.outputFiles[0].contents);
    if (path === "/viewer.html")
      return r.setHeader("content-type", types[".html"]).end(page_);
    // The scenery comes straight from the assets, so art can change without a build.
    const file = path.startsWith("/scenery/")
      ? join(assets, path.slice(9))
      : join(web, "dist", path);
    statSync(file);
    r.setHeader(
      "content-type",
      types[extname(file)] ?? "application/octet-stream",
    ).end(readFileSync(file));
  } catch {
    r.writeHead(404).end();
  }
}).listen(0);
await new Promise((ok) => server.once("listening", ok));
const browser = await chromium.launch({
  executablePath: process.env.CHROMIUM || undefined,
  args: [
    "--use-angle=vulkan",
    "--enable-gpu",
    "--ignore-gpu-blocklist",
    "--enable-features=Vulkan",
    "--disable-vulkan-surface",
  ],
});
const page = await browser.newPage({
  viewport: {
    width: +(process.env.W ?? 1280),
    height: +(process.env.H ?? 800),
  },
});
const seen = new Set();
page.on("console", (m) => {
  const t = m.text();
  if (["error", "warning"].includes(m.type()) && !seen.has(t)) {
    seen.add(t);
    console.log(m.type(), t.slice(0, 3000));
  }
});
page.on("pageerror", (e) => console.log("page error", e.stack?.slice(0, 1500)));
try {
  await page.goto(
    `http://localhost:${server.address().port}/viewer.html${process.env.QUERY ?? ""}`,
  );
  await page.waitForFunction("window.booted");
  const t = Date.now();
  await page.evaluate("setup()");
  console.log("loaded in", Date.now() - t, "ms");
  for (const s of shots) {
    if (s.bench) {
      console.log(
        s.name,
        JSON.stringify(await page.evaluate((o) => window.bench(o), s)),
      );
      continue;
    }
    const info = await page.evaluate((o) => window.shot(o), s);
    // Read the canvas in the frame it was drawn.
    const url = await page.evaluate((o) => {
      window.shot({ ...o, play: 0, emit: [], steps: 1, dt: 0 });
      return document.querySelector("canvas").toDataURL("image/jpeg", 0.92);
    }, s);
    writeFileSync(
      join(out, s.name + ".jpg"),
      Buffer.from(url.split(",")[1], "base64"),
    );
    console.log(
      s.name,
      info.calls,
      "calls",
      (info.triangles / 1e6).toFixed(2) + "M tris",
      info.programs,
      "programs",
      info.memory.geometries,
      "geometries",
      info.memory.textures,
      "textures",
    );
  }
} finally {
  await browser.close();
  server.close();
}
