// One engine in a thread of its own, so that the page stays quick while it works.
"use strict";

// The engine is built for a system with files and a clock. A page needs neither: every
// request is refused but those for a clock, random numbers and an empty environment.
function system(memory) {
  const view = () => new DataView(memory().buffer);
  const bytes = (at, length) => new Uint8Array(memory().buffer, at, length);
  const known = {
    environ_sizes_get(count, size) {
      view().setUint32(count, 0, true);
      view().setUint32(size, 0, true);
      return 0;
    },
    environ_get: () => 0,
    clock_time_get(_clock, _precision, at) {
      view().setBigUint64(at, BigInt(Math.round(performance.now() * 1e6)), true);
      return 0;
    },
    random_get(at, length) {
      // Shared memory is refused there, so fill a copy.
      const some = crypto.getRandomValues(new Uint8Array(length));
      bytes(at, length).set(some);
      return 0;
    },
    fd_write(_file, parts, count, written) {
      let text = "", total = 0;
      for (let i = 0; i < count; i++) {
        const at = view().getUint32(parts + 8 * i, true);
        const length = view().getUint32(parts + 8 * i + 4, true);
        text += new TextDecoder().decode(bytes(at, length).slice());
        total += length;
      }
      view().setUint32(written, total, true);
      console.warn(text);
      return 0;
    },
    sched_yield: () => 0,
    proc_exit(code) { throw new Error(`the engine stopped (${code})`); },
  };
  return new Proxy(known, { get: (all, name) => all[name] ?? (() => 8), has: () => true });
}

class Engine {
  constructor(exports) {
    this.c = exports;
    this.c._initialize?.();
  }
  /** The build for threads shares its memory between this thread and helpers that wait for it. */
  static async start(module, threads, [least, most]) {
    let memory;
    const imports = { wasi_snapshot_preview1: system(() => memory) };
    if (!WebAssembly.Module.imports(module).some((i) => i.kind === "memory")) {
      const { exports } = await WebAssembly.instantiate(module, imports);
      ({ memory } = exports);
      return new Engine(exports);
    }
    // Enough from the start: a browser can tell helpers late that the memory grew, and a copy
    // into the new part then ends them. What stays untouched costs nothing.
    memory = new WebAssembly.Memory({ initial: least, maximum: most, shared: true });
    const helpers = [];
    let count = 0;
    imports.env = { memory };
    imports.wasi = {
      "thread-spawn"(start) {
        const helper = helpers.shift();
        // A refused thread only costs speed.
        if (!helper) return -1;
        helper.postMessage({ thread: ++count, start });
        return count;
      },
    };
    // Whoever comes first owns the memory of the main thread, so helpers come later.
    const { exports } = await WebAssembly.instantiate(module, imports);
    const engine = new Engine({ ...exports, memory });
    helpers.push(...await Promise.all(Array.from({ length: threads - 1 }, () => new Promise((ready, failed) => {
      const helper = new Worker(self.location.href);
      helper.onmessage = () => ready(helper);
      helper.onerror = failed;
      helper.postMessage({ help: module, memory });
    }))));
    engine.c.threads(threads);
    return engine;
  }
  write(text) {
    const data = new TextEncoder().encode(text);
    const at = this.c.room(data.length);
    new Uint8Array(this.c.memory.buffer, at, data.length).set(data);
  }
  read(failed) {
    const answer = new Uint8Array(this.c.memory.buffer, this.c.answer(), this.c.length()).slice();
    if (failed) throw new Error(new TextDecoder().decode(answer));
    return answer;
  }
  open(source, megabytes) {
    this.c.keep(megabytes);
    this.write(source);
    return new TextDecoder().decode(this.read(this.c.load()));
  }
  set(edits) {
    this.write(edits);
    this.read(this.c.set());
  }
  picture({ view, size, width, yaw, pitch, zoom }) {
    return this.read(this.c.picture(view, size, width, yaw, pitch, zoom));
  }
  samples(map, size) {
    this.write(map);
    return this.read(this.c.samples(size));
  }
}

// ---- As a helper of another worker: one thread of its engine.
let thread;
function help(job) {
  if (job.help) {
    const { memory } = job;
    const imports = {
      env: { memory }, wasi_snapshot_preview1: system(() => memory), wasi: { "thread-spawn": () => -1 },
    };
    thread = new WebAssembly.Instance(job.help, imports).exports;
    postMessage("ready");
  } else {
    thread.wasi_thread_start(job.thread, job.start);
  }
}

// ---- For the page: one job after another.
let engine, opened, set;
self.onmessage = async ({ data: job }) => {
  if (job.help || job.thread) { help(job); return; }
  try {
    engine ??= await Engine.start(job.module, job.threads, job.pages);
    const start = performance.now();
    let parameters;
    if (opened !== job.source) {
      opened = set = undefined;
      parameters = engine.open(job.source, job.keep);
      opened = job.source;
    }
    if (job.edits !== undefined && set !== job.edits) {
      engine.set(job.edits);
      set = job.edits;
    }
    const pixels = job.width ? engine.picture(job) : undefined;
    postMessage({
      id: job.id, pixels, width: job.width, size: job.size, parameters,
      took: performance.now() - start, memory: engine.c.memory.buffer.byteLength,
    }, pixels ? [pixels.buffer] : []);
  } catch (error) {
    // After a message from the engine it goes on. Anything else, such as no memory left, ends it.
    const dead = !engine || error instanceof WebAssembly.RuntimeError || /engine stopped/.test(error?.message);
    postMessage({ id: job.id, error: String(error?.message ?? error), dead });
  }
};
