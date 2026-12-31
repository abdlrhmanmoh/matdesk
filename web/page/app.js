// Shows a material and the parameters that its graph declares. It makes no controls of its
// own: a slider is there because the header of the graph has that line.
"use strict";
{
  const $ = (id) => document.getElementById(id);
  const canvas = $("picture"), note = $("note"), controls = $("controls"), stage = $("stage");
  const VIEWS = { ball: [0, 0, 0, 1], cube: [1, 32, 24, 0.67], flat: [2, 0, 0, 1.05] };

  const state = { material: null, parameters: [], values: {}, view: "ball", yaw: 0, pitch: 0 };

  // ---- Two engines: one answers at once with small maps, one makes the sharp picture.
  let module, version = 0, last = 0;
  // Memory between threads is only there with two headers: see sw.js.
  let threads = self.crossOriginIsolated ? Math.max(1, Math.min(8, (navigator.hardwareConcurrency || 2) - 1)) : 1;
  function helper(keep) {
    let worker, watch, busy = null, waiting = null, fresh = true, id = 0;
    const start = () => {
      worker = new Worker("worker.js");
      fresh = true;
      worker.onmessage = ({ data }) => {
        clearTimeout(watch);
        const { done } = busy;
        busy = null;
        if (data.dead) { worker.terminate(); start(); }
        if (data.id === id) done(data);
        if (waiting) { const next = waiting; waiting = null; send(next); }
      };
      worker.onerror = (event) => {
        clearTimeout(watch);
        worker.terminate();
        const { done } = busy ?? {};
        busy = null;
        start();
        done?.({ error: event.message || "The worker stopped." });
      };
    };
    const send = (job) => {
      // Only the newest wish waits; the ones in between are never made.
      if (busy) { waiting = job; return; }
      busy = job;
      id = job.message.id = ++last;
      worker.postMessage({ ...job.message, keep, threads, pages: phone ? [3072, 8192] : [6144, 16384], module: fresh ? module : undefined });
      fresh = false;
      // Should a thread get lost, the others would wait for it forever. Go on without them.
      if (threads > 1) {
        watch = setTimeout(() => {
          threads = 1;
          worker.terminate();
          busy = null;
          start();
          send(waiting ?? job);
          waiting = null;
        }, 30000);
      }
    };
    start();
    return {
      ask: (message, done) => send({ message, done }),
      drop() { waiting = null; },
    };
  }
  const phone = matchMedia("(pointer: coarse)").matches;
  let quick, sharp;

  // ---- Pictures
  const width = () => {
    const wanted = canvas.clientWidth * Math.min(devicePixelRatio || 1, 2);
    return Math.max(256, Math.min(phone ? 720 : 1024, Math.round(wanted)));
  };
  const edits = () => state.parameters
    .filter((p) => state.values[p.name] !== p.default)
    .map((p) => `${p.name}=${p.kind === "color" ? srgb(state.values[p.name]) : state.values[p.name]}`)
    .join("\n");
  const srgb = (hex) => `srgb(${[1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)).join(",")})`;
  const wish = (size, wide) => {
    const [view, yaw, pitch, zoom] = VIEWS[state.view];
    return {
      source: state.material.source, edits: resets(), size, width: wide, view,
      yaw: yaw + state.yaw, pitch: pitch + state.pitch, zoom,
    };
  };
  // Changes add up in the engine, so parameters that went back are named too.
  const touched = new Set();
  const resets = () => {
    const back = state.parameters.filter((p) => touched.has(p.name) && state.values[p.name] === p.default);
    return [edits(), ...back.map((p) => `${p.name}=${p.kind === "color" ? srgb(p.default) : p.default}`)]
      .filter(Boolean).join("\n");
  };
  let shown = 0, sharpness = 0, settle;
  // Milliseconds for a pixel of a ball: while something moves, pictures are as wide as this
  // device makes them in about a tenth of a second.
  let pace = 0.002;
  const swift = () => Math.max(192, Math.min(width(), 720, Math.round(Math.sqrt(110 / pace) / 16) * 16));
  function draw({ pixels, width: side }) {
    canvas.width = canvas.height = side;
    canvas.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(pixels.buffer), side, side), 0, 0);
    stage.classList.add("live");
  }
  const seconds = (ms) => (ms < 950 ? `${Math.max(0.1, ms / 1000).toFixed(1)} s` : `${(ms / 1000).toFixed(1)} s`);
  function answer(mine, size, next) {
    return (data) => {
      if (mine.material !== state.material) return;
      if (data.error) { say(data.error); return; }
      // A late picture of older settings bridges the wait, but never covers a newer one.
      if (mine.version > shown || (mine.version === shown && size >= sharpness)) {
        draw(data);
        shown = mine.version;
        sharpness = size;
      }
      if (mine.version === version) {
        say(`${size} px maps, ${seconds(data.took)} on this device`);
        document.body.dataset.done = size;
        turnable = Math.min(size, 512);
        next?.(data);
      }
    };
  }
  const say = (text) => { note.textContent = text; };
  /** Make the picture again: small while something moves, then sharper in steps. */
  function change(moving = false) {
    const mine = { version: ++version, material: state.material };
    delete document.body.dataset.done;
    clearTimeout(settle);
    sharp.drop();
    quick.ask(wish(256, moving ? swift() : Math.min(width(), 512)), answer(mine, 256));
    settle = setTimeout(() => {
      quick.ask(wish(512, width()), answer(mine, 512, (data) => {
        // Four times the texels take about five times as long. Don't make a slow phone hot.
        if (data.took * 5 > (phone ? 9000 : 25000)) return;
        settle = setTimeout(() => sharp.ask(wish(1024, width()), answer(mine, 1024)), 350);
      }));
    }, moving ? 260 : 0);
  }
  /** Turn it: the maps are there already. */
  let turning = false, turnable = 256;
  function turn() {
    if (turning) return;
    turning = true;
    requestAnimationFrame(() => {
      turning = false;
      const mine = { version: ++version, material: state.material };
      clearTimeout(settle);
      sharp.drop();
      const wide = swift();
      quick.ask(wish(turnable, wide), answer(mine, turnable, ({ took }) => {
        pace = (pace + took / wide ** 2) / 2;
      }));
      settle = setTimeout(() => {
        quick.ask(wish(512, width()), answer(mine, 512));
        sharp.ask(wish(1024, width()), answer(mine, 1024));
      }, 300);
    });
  }

  // ---- Controls
  const nice = (name) => (name[0].toUpperCase() + name.slice(1)).replaceAll("_", " ");
  const element = (tag, set = {}, ...inside) => {
    const it = Object.assign(document.createElement(tag), set);
    it.append(...inside);
    return it;
  };
  function read(text) {
    const extra = state.material.limits ?? {};
    return text.split("\n").filter(Boolean).map((line) => {
      const [name, kind, low, high, start, about] = line.split("\t");
      const known = extra[name] ?? {};
      const min = known.min ?? (low === "" ? null : +low), max = known.max ?? (high === "" ? null : +high);
      return { name, kind, min, max, step: known.step, about: known.about ?? about,
        default: kind === "color" ? start : +start };
    });
  }
  function set(p, value, moving) {
    state.values[p.name] = value;
    touched.add(p.name);
    change(moving);
  }
  function slider(p) {
    const step = p.step ?? (p.kind === "int" ? 1 : (p.max - p.min) / 100);
    const digits = p.kind === "int" ? 0 : Math.max(0, Math.min(4, Math.ceil(-Math.log10(step))));
    const out = element("output", { textContent: (+state.values[p.name]).toFixed(digits) });
    const input = element("input", { type: "range", id: `p-${p.name}`, min: p.min, max: p.max, step });
    input.value = state.values[p.name];
    const fill = () => input.style.setProperty("--at", `${(100 * (input.value - p.min)) / (p.max - p.min)}%`);
    fill();
    input.oninput = () => {
      out.textContent = (+input.value).toFixed(digits);
      fill();
      set(p, +(+input.value).toFixed(6), true);
    };
    const label = element("label", { htmlFor: input.id }, element("b", { textContent: nice(p.name) }), out);
    return element("div", { className: "slider" }, label, input,
      element("small", { textContent: p.about }));
  }
  function swatch(p) {
    const input = element("input", { type: "color", id: `p-${p.name}`, value: state.values[p.name] });
    input.oninput = () => set(p, input.value, true);
    return element("label", { className: "swatch", title: p.about || nice(p.name) }, input,
      element("span", { textContent: nice(p.name.replace(/_color$/, "")) }));
  }
  function seed(p) {
    const button = element("button", { type: "button", id: "seed", textContent: "New seed" });
    const out = element("output", { textContent: state.values[p.name] });
    button.onclick = () => {
      const value = 1 + Math.floor(Math.random() * 999);
      out.textContent = value;
      set(p, value);
    };
    return element("div", { className: "seed" },
      element("div", {}, element("b", { textContent: "Seed " }), out, element("small", { textContent: p.about })), button);
  }
  function build() {
    const of = (test) => state.parameters.filter(test);
    const number = (p) => (p.kind === "int" || p.kind === "number") && p.name !== "seed" && p.max !== null && p.min !== null;
    const seeds = of((p) => p.name === "seed"), numbers = of(number), colors = of((p) => p.kind === "color");
    const back = element("button", { type: "button", id: "reset", className: "quiet", textContent: "Back to the start" });
    back.onclick = () => {
      for (const p of state.parameters) state.values[p.name] = p.default;
      build();
      change();
    };
    controls.replaceChildren(...seeds.map(seed), ...numbers.map(slider));
    if (colors.length) controls.append(element("div", { className: "swatches" }, ...colors.map(swatch)));
    controls.append(back);
  }

  // ---- Materials
  async function open(material) {
    state.material = material;
    version++;
    turnable = 256;
    delete document.body.dataset.done;
    clearTimeout(settle);
    for (const button of document.querySelectorAll("[data-material]")) {
      button.setAttribute("aria-pressed", button.dataset.material === material.file);
    }
    $("name").textContent = material.name;
    if ($("poster").getAttribute("src") !== `posters/${material.file}.jpg`) {
      stage.classList.remove("live");
      $("poster").src = `posters/${material.file}.jpg`;
    }
    $("poster").alt = `${material.name} on a ball`;
    material.source ??= await (await fetch(`materials/${material.file}.matdesk`)).text();
    if (state.material !== material) return;
    if ($("graph")) $("graph").textContent = material.source;
    touched.clear();
    state.parameters = [];
    state.values = {};
    say("Making it…");
    quick.ask({ source: material.source }, (data) => {
      if (state.material !== material) return;
      if (data.error) { say(data.error); return; }
      state.parameters = read(data.parameters ?? material.header);
      material.header = data.parameters ?? material.header;
      state.values = Object.fromEntries(state.parameters.map((p) => [p.name, p.default]));
      build();
      change();
    });
  }

  // ---- Turning by hand. A finger that moves up or down still scrolls the page.
  let grip;
  canvas.onpointerdown = (e) => {
    if (!state.parameters.length) return;
    grip = [e.clientX, e.clientY, state.yaw, state.pitch];
    canvas.setPointerCapture(e.pointerId);
  };
  canvas.onpointermove = (e) => {
    if (!grip) return;
    const by = 160 / canvas.clientWidth;
    state.yaw = grip[2] + (e.clientX - grip[0]) * by;
    state.pitch = Math.max(-80, Math.min(80, grip[3] + (e.clientY - grip[1]) * by));
    turn();
  };
  canvas.onpointerup = canvas.onpointercancel = () => { grip = null; };
  canvas.onkeydown = (e) => {
    const [x, y] = { ArrowLeft: [-10, 0], ArrowRight: [10, 0], ArrowUp: [0, -10], ArrowDown: [0, 10] }[e.key] ?? [];
    if (x === undefined || !state.parameters.length) return;
    e.preventDefault();
    state.yaw += x;
    state.pitch = Math.max(-80, Math.min(80, state.pitch + y));
    turn();
  };
  for (const button of document.querySelectorAll("[data-view]")) {
    button.onclick = () => {
      state.view = button.dataset.view;
      state.yaw = state.pitch = 0;
      for (const b of document.querySelectorAll("[data-view]")) b.setAttribute("aria-pressed", b === button);
      if (state.parameters.length) turn();
    };
  }

  // ---- Start
  // Phones from before 2023 lack the wide instructions, so they get the plain build.
  const WIDE = new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, 1, 5, 1, 96, 0, 1, 123, 3, 2, 1, 0, 10, 10, 1, 8, 0,
    65, 0, 253, 15, 253, 98, 11]);
  async function load() {
    const file = !WebAssembly.validate(WIDE) ? "matdesk-plain.wasm" : threads > 1 ? "matdesk-threads.wasm" : "matdesk.wasm";
    const answer = await fetch(file);
    if (!answer.ok) throw new Error(`${file}: ${answer.status}`);
    const parts = [], reader = answer.body.getReader();
    for (let sum = 0; ;) {
      const { done, value } = await reader.read();
      if (done) break;
      parts.push(value);
      sum += value.length;
      say(`Getting the engine, ${(sum / 1e6).toFixed(1)} MB…`);
    }
    return WebAssembly.compile(await new Blob(parts).arrayBuffer());
  }
  /** Ask once for the headers that threads need, on a host that does not send them. */
  async function isolate() {
    try {
      if (self.crossOriginIsolated || !isSecureContext || !navigator.serviceWorker || sessionStorage.asked) return false;
      sessionStorage.asked = 1;
      await navigator.serviceWorker.register("sw.js");
      await Promise.race([
        navigator.serviceWorker.ready,
        new Promise((_, late) => { setTimeout(late, 3000); }),
      ]);
      location.reload();
      return true;
    } catch { return false; }
  }
  (async () => {
    if (await isolate()) return;
    try {
      const materials = await (await fetch("materials.json")).json();
      const strip = $("materials");
      if (strip) {
        strip.append(...materials.map((m) => {
          const button = element("button", { type: "button" },
            element("img", { src: `posters/${m.file}.jpg`, alt: "", loading: "lazy" }),
            element("span", { textContent: m.name }));
          button.dataset.material = m.file;
          button.onclick = () => module && open(m);
          return button;
        }));
      }
      module = await load();
      quick = helper(phone ? 96 : 192);
      sharp = helper(0);
      await open(materials[0]);
    } catch (error) {
      say(`This browser could not start it: ${error.message}`);
    }
  })();
}
