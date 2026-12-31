// Gathers the files of the two sites. Called by scripts/web.sh.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const [root, out, built] = process.argv.slice(2);
const web = path.join(root, "web");
const materials = JSON.parse(fs.readFileSync(path.join(web, "materials.json"), "utf8"));
const sites = { live: materials.filter((m) => m.file === "zellige"), try: materials };
const program = path.join(root, "target/release/matdesk");

const ENGINES = {
  "matdesk-threads": "wide/wasm32-wasip1-threads", "matdesk": "wide/wasm32-wasip1", "matdesk-plain": "plain/wasm32-wasip1",
};

for (const [site, list] of Object.entries(sites)) {
  const to = (...parts) => path.join(out, site, ...parts);
  fs.mkdirSync(to("materials"), { recursive: true });
  fs.mkdirSync(to("posters"), { recursive: true });
  fs.copyFileSync(path.join(web, "page", `${site}.html`), to("index.html"));
  for (const file of ["app.js", "worker.js", "style.css", "sw.js", "_headers"]) fs.copyFileSync(path.join(web, "page", file), to(file));
  for (const [name, from] of Object.entries(ENGINES)) {
    fs.copyFileSync(path.join(built, from, "release/matdesk_web.wasm"), to(`${name}.wasm`));
  }
  for (const m of list) {
    fs.copyFileSync(path.join(root, m.from), to("materials", `${m.file}.matdesk`));
    fs.copyFileSync(path.join(web, "posters", `${m.file}.jpg`), to("posters", `${m.file}.jpg`));
  }
  fs.writeFileSync(to("materials.json"), JSON.stringify(list.map(({ from, ...m }) => m)));
  console.log(to());
}
