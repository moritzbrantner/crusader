// Runs a wasm32-wasip1 binary under Node: node scripts/run-wasi.mjs <file.wasm> [arguments].
import { readFileSync } from "node:fs";
import { WASI } from "node:wasi";

const [, , file, ...args] = process.argv;
const wasi = new WASI({ version: "preview1", args: [file, ...args] });
const { instance } = await WebAssembly.instantiate(
  readFileSync(file),
  wasi.getImportObject(),
);
wasi.start(instance);
