# Matdesk in a browser

Two pages that show materials to people who have not installed anything. They run the real engine, built for WebAssembly, on the visitor's own device. There is no server behind them.

- **live**: one material, now the [zellige](materials/zellige.matdesk). A visitor changes the parameters that its graph declares.
- **try**: the same with a choice of [ready materials](materials.json).

They are viewers, not an editor: a slider is there because the header of a graph has that line. Agents keep using the program, which is faster and writes the maps.

```sh
rustup target add wasm32-wasip1 wasm32-wasip1-threads
sh scripts/web.sh /tmp/site
```

That makes `/tmp/site/live` and `/tmp/site/try`, each complete by itself: put the folder on any host for plain files. The script then compares every map and picture of the ready materials with the program, sample by sample. To look at them here: `python3 -m http.server --directory /tmp/site`.

## On GitHub Pages

`sh scripts/pages.sh` builds the same and puts it on a local branch `pages`: `try/`, `live/` and a first page that leads to `try/`. It pushes nothing. After `git push origin pages`, choose that branch and `/ (root)` under Settings, Pages, "Deploy from a branch". No workflow file is needed. A public repository gets this for free; the addresses are then `https://OWNER.github.io/matdesk/try/` and `/live/`.

## Parts

- `engine/` wraps the library in a few functions. It is a package of its own, so the program does not know of it, and nothing in `src/` was changed for it.
- `page/worker.js` runs that engine beside the page. `page/app.js` makes the controls. No libraries, nothing loaded from elsewhere.
- `materials.json` lists the materials. A graph that imports files does not work here. `limits` gives a range and words to parameters that a graph leaves without them.
- `posters/` holds the picture that shows while the engine loads: `matdesk FILE --view sphere 720 OUT.png`, as a JPEG.

## Three builds

| File | For |
|---|---|
| `matdesk-threads.wasm` | Several threads. Needs the two headers in `_headers`. |
| `matdesk.wasm` | One thread. |
| `matdesk-plain.wasm` | One thread, for browsers from before 2023. |

A visitor gets one of them, 0.9 MB compressed. Browsers only share memory between threads on pages with two extra headers. Netlify and Cloudflare Pages read them from `_headers`. GitHub Pages cannot send them, so there `sw.js` adds them on the visitor's side, and where even that is refused, one thread does it all.

## Times

Zellige in Chrome 153 on a shared cloud machine with 4 threads, with the picture of the ball 720 pixels wide:

| | 1 thread | 4 threads |
|---|---|---|
| First picture, maps of 256 px | 1.6 s | 0.9 s |
| First picture, maps of 512 px | 2.5 s | 1.0 s |
| First picture, maps of 1024 px | 8.3 s | 3.4 s |
| Another wear or color, 512 px | 1.1 to 1.5 s | 0.4 s |
| Memory for 512 px / 1024 px | 134 / 322 MB | 157 / 345 MB |

The page shows small maps first and sharpens them, and draws smaller pictures while something moves. Not tried yet: Safari, Firefox and a real phone.
