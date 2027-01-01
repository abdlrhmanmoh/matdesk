// The engine of the pages and the program have to agree on every sample of every map, and on
// the picture itself. Called by scripts/web.sh with the folder of the finished pages.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import vm from "node:vm";
import zlib from "node:zlib";

const [root, out] = process.argv.slice(2);
const SIZE = 192, WIDTH = 160;
const MAPS = ["base_color", "normal", "ao", "roughness", "metallic", "height"];
const program = path.join(root, "target/release/matdesk");
const site = path.join(out, "try");
const work = fs.mkdtempSync(path.join(os.tmpdir(), "matdesk-web-"));

/** Samples of a PNG without interlacing. */
function decode(file) {
  const png = fs.readFileSync(file);
  const width = png.readUInt32BE(16), height = png.readUInt32BE(20);
  const channels = { 0: 1, 2: 3, 4: 2, 6: 4 }[png[25]];
  const step = channels * (png[24] / 8), row = width * step, parts = [];
  for (let at = 8; at < png.length;) {
    const length = png.readUInt32BE(at);
    if (png.toString("latin1", at + 4, at + 8) === "IDAT") parts.push(png.subarray(at + 8, at + 8 + length));
    at += length + 12;
  }
  const raw = zlib.inflateSync(Buffer.concat(parts)), pixels = Buffer.alloc(row * height);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (row + 1)];
    for (let x = 0; x < row; x++) {
      const at = y * row + x;
      const a = x >= step ? pixels[at - step] : 0, b = y ? pixels[at - row] : 0;
      const c = x >= step && y ? pixels[at - row - step] : 0;
      const p = a + b - c, near = [a, b, c].map((v) => Math.abs(p - v));
      const paeth = near[0] <= near[1] && near[0] <= near[2] ? a : near[1] <= near[2] ? b : c;
      pixels[at] = raw[y * (row + 1) + 1 + x] + [0, a, b, (a + b) >> 1, paeth][filter];
    }
  }
  return pixels;
}

// The same worker as on the page, without a page.
const context = vm.createContext({
  self: {}, WebAssembly, TextDecoder, TextEncoder, crypto, performance, console, Uint8Array, DataView, Proxy, Error,
});
vm.runInContext(`${fs.readFileSync(path.join(site, "worker.js"), "utf8")}\nself.Engine = Engine;`, context);
const { Engine } = context.self;
let wrong = 0;
for (const name of ["matdesk", "matdesk-plain"]) {
  const module = await WebAssembly.compile(fs.readFileSync(path.join(site, `${name}.wasm`)));
  for (const { file } of JSON.parse(fs.readFileSync(path.join(site, "materials.json"), "utf8"))) {
    const graph = path.join(site, "materials", `${file}.matdesk`), folder = path.join(work, file);
    const run = (...args) => execFileSync(program, [graph, ...args], { stdio: ["ignore", "ignore", "pipe"] });
    if (!fs.existsSync(folder)) {
      run("--pbr", SIZE, SIZE, folder, "--bits", "16");
      run("--view", "sphere", WIDTH, `${folder}.png`, "0", "0", "1");
    }
    const engine = await Engine.start(module, 1, []);
    engine.open(fs.readFileSync(graph, "utf8"), 64);
    const differ = MAPS.filter((map) => !decode(path.join(folder, `${map}.png`)).equals(engine.samples(map, SIZE)));
    // The program shows a view from maps of the picture's size.
    const seen = engine.picture({ view: 0, size: WIDTH, width: WIDTH, yaw: 0, pitch: 0, zoom: 1 });
    if (!decode(`${folder}.png`).equals(seen.filter((_, i) => i % 4 !== 3))) differ.push("picture");
    if (differ.length) console.log(`${name}, ${file}: ${differ.join(", ")} differ`);
    wrong += differ.length;
  }
}
fs.rmSync(work, { recursive: true });
if (wrong) process.exit(1);
console.log("Same maps and pictures as the program.");
