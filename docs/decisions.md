# Decisions and contracts

This file records decisions that are not already fixed by the research snapshots or the current API. The files under [research](research/README.md) are pinned reference material and proposals; they describe recommendations and prior art, not shipped behavior. Keep them intact, and add later decisions or clarifications here or in the relevant reference page.

## Purpose

- Matdesk is a tool for agents, driven by text files, the command line and MCP. It gets no graphical interface, node editor or viewer. Pictures are files that it writes.
- The [web pages](../web/README.md) are the one exception: viewers for people who meet a finished material, with controls only for the parameters that its graph declares. They use the same engine and stay outside the program.

## Research snapshots and MCP

- `docs/research/` is read-only reference material: inventory data, prior-art comparisons and proposed contracts. Illustrative syntax and `eval`/`inspect`/`tx`/`export` or MCP-style protocol tables in [design.md](research/design.md) are research directions, not a parser, server or compatibility promise.
- `matdesk --mcp [FOLDER]` is the shipped [agent server](mcp.md). It follows its own small design, not those tables: four tools, graph files as the only state, one folder, stdio only. There is no network listener, daemon or revision store.
- Every call reads all its files again, so edits by hand count at once. The results of steps stay in one session of at most 512 MiB between calls (`src/mcp/kept.rs`). A fresh session for every call was the first choice, because a tile takes a fraction of a second; a model takes 20, also when only the camera turned. Results are found by the content of a step, its files and its inputs, never by a name or a path, and what a step showed is kept with it, so that answers and warnings are those of a fresh session. `tests/mcp.rs` compares the two after a change of each kind of file.
- Exports run beside that session and keep nothing. Large maps would push out what the next look needs.
- The size of a preview follows from the time that its steps took when they were made, not from the time of this call, and stays when it changes little. Otherwise a second look would ask for other maps than the first.
- A model without zoom is shown with the maps of its four sides, so that turning it makes nothing new. It gets finer ones only where they are quick to make.
- A client that sends a progress token hears every five seconds that a call goes on. An export that ends after the client gave up is named in the next answer.
- JSON is read and written by `src/mcp/json.rs` to keep the single dependency. Numbers stay as written, since seeds exceed what a float holds.
- `Session::load_within` confines a graph and its imports to a directory. Missing and forbidden files give the same error.
- Exports from agents use 16-bit normals. The command line keeps 8 bits by default.

## Cache scope

- The engine cache belongs to one `Session` and lives in memory. It holds content-keyed evaluated fields and has a default budget of 512 MiB (`Session::set_cache_budget`, with zero disabling storage). Eviction is GreedyDual-Size with deterministic tie handling; see [sessions and cache](incremental.md#cache).
- There is no disk cache, serialized cache, cross-process cache or whole-file digest. Dropping a session drops its cache. `Graph::evaluate` and `Graph::evaluate_outputs` called directly do not cache; the CLI starts a fresh `Session` on every invocation. Without `--watch` its budget is zero: no later run could reuse the fields, so each is released after its last reader. Pixels do not depend on the budget. Repeated expressions under different names are then evaluated once per name.
- The budget covers cached entry buffers and bookkeeping, not live runs, temporary allocations or the previous cache held during a failed/pending run.

## Authoring additions

Version 1 gains additive syntax and operations. Division and unary field negation lower to existing math. Local graphs use typed sockets and explicit outputs, not lexical captures. Root overrides retain numeric spelling and compile together before bitmap binding. Only explicit `--watch` keeps a CLI session alive; poll the root file, transitive imports, bitmap bindings and reference image, retain cached fields across reloads, and publish single PNGs by rename only after success. Stdin, discovery and multi-file exports stay one-shot. Comparisons are display-only.

Placement uses an editable multi-output generator and ordinary gray coordinates. Random keys are pairs of floored signed 32-bit indices (wrap before hashing). Absolute sampling shares transform filters. Gradient noise is separate from value noise. Normal aspect means physical width / height, with scale relative to height; default 1 preserves existing results. AO and curvature accept the same optional physical aspect. AO uses physical distances for both tap selection and elevation slopes; curvature scales the X second derivative by inverse aspect squared.

## Errors and CLI

- Rust callers keep the structured `Error` enum and `Error::root()`. `Error::kind()` returns a stable snake_case name for the innermost cause. `Error::report()` returns an owned `ErrorReport` with the same view the CLI can print as JSON.
- `--error-format text|json` controls stderr diagnostics. Text remains the default and preserves the existing `matdesk: ...` wording. JSON writes exactly one object followed by a newline to stderr, leaves stdout untouched and exits with a failure status. Global options (`--threads`, `--error-format`) may appear before or after the command; `--` ends option parsing.
- The JSON object has this fixed field order:

  ```json
  {"kind":"invalid_parameter","message":"blur sigma in 0..=0.25","text":"line 2, b (blur): blur sigma in 0..=0.25","node":"b","call":"blur","graph":null,"line":2,"file":null}
  ```

  - `kind`: stable snake_case cause name. Current engine values are `invalid_extent`, `wrong_length`, `non_finite`, `invalid_period`, `invalid_clamp`, `invalid_parameter`, `composite`, `empty_name`, `duplicate`, `unknown`, `no_targets`, `cycle`, `syntax`, `unsupported_version` and `worker_panic`. Failures raised outside the engine (usage errors, I/O, argument parsing) use `cli`. Adding a new kind is additive.
  - `message`: human-readable text of the innermost cause without location prefixes.
  - `text`: the full location-aware message, identical to the default text diagnostic after `matdesk: `.
  - `node`, `call`, `graph`, `line`: location fields carried by the error, when known. `line` is one-based and counts in `graph` when present; failures set through the Rust API can omit it.
  - `file`: deepest file path named by an `Error::File` wrapper, when loading from disk.
  - Unknown optional values are JSON `null`. Strings are JSON-escaped; the serializer is hand-written in `src/error.rs` so the crate keeps its single dependency.
- **Batch processing:** there is no batch or multi-file CLI mode and no continue-on-error semantics. One-shot invocations stop on the first error. After a successful first render, `--watch` instead reports one diagnostic per failed reload and waits for the next watched change. Callers that need many files use a shell loop, separate invocations or one Rust `Session`. If batch mode is added later, its partial-output and exit-status contract must be documented as a new decision rather than inferred.

## Threads and worker panics

- Expensive kernels and inspection rows use pure-Rust CPU workers (`src/parallel.rs`). They wait for the next kernel in one pool (`src/parallel/pool.rs`) instead of being made for each: a render has hundreds of kernels, and making 16 threads took 0.7 ms every time. A kernel that finds the pool busy goes on alone, so work inside work cannot wait for itself. The default worker limit, including the calling thread, is available parallelism capped at `DEFAULT_MAX_THREADS = 32`. On 16 cores with 32 hardware threads all 32 took a quarter to 40 percent less time than the former 8, even while threads were still made for every kernel; more workers than cores cost nothing measurable now. `--threads N` leaves cores to other programs. Results never depend on the worker count.
- Rust callers set a thread-local limit with `EngineConfig::new(n).run(|| ...)`; zero behaves like one, nested calls restore the previous limit, and helper threads inherit it. The CLI exposes `--threads N` for `N` in `1..=256` (larger requests are rejected to bound thread spawning). The effective count is also bounded by the amount of work.
- A panic inside a worker chunk is caught and returned as `Error::WorkerPanic` (`kind: "worker_panic"`). The CLI reports it through the normal error path instead of aborting the process. Failure to spawn an optional helper only reduces parallelism.

## Export

- `matdesk::export` turns a finished `Run` into quantized samples (`Image`: dimensions, `Gray8`, `Gray16` or `Rgb8`, tightly packed bytes). It owns the display transfer, normal mapping, clamping, the six-map check, file stems and the flat preview, so every front end produces the same files. PNG encoding, paths and directories stay with the caller, and the library encodes no images. It decodes the PNG files that a graph names, with the `png` crate that the program already used.
- `export::Material::new` checks the maps before a caller writes anything. `images()` quantizes one map at a time to bound memory.

- `opacity`, `emissive` and `subsurface` join the six required maps only as declared outputs, so an internal binding with one of these names is never exported by surprise.
- Files keep 8 bits, and 16 for height, unless `--bits` or the graph asks otherwise, so existing exports stay byte for byte the same.
- [Bit depth](pbr.md#bit-depth) is one node, `Precision` (`src/precision.rs`), that the parser puts behind any call with `bits=`. No kernel knows about it, so a new operation has the option at once. Integer depths cut to 0..1 and round exactly as the export does. Colors round as sRGB so that a step and the file saved from it agree.
- A choice made when saving wins over the graph, because the person who saves knows what the file is for.
- What an engine reads is a `Layout` (`src/export/layout.rs`): a list of files with roles, made before rendering. Graphs never know about it. The default layout writes the same bytes as before layouts existed.
- `--pbr` also writes `material.json` (`"format":1`). New fields may be added; existing ones keep their meaning.

## Tile size

- `surface(width=,height=,depth=)` is a statement in meters, not a node: it has no pixels, and `$surface.scale` and `$surface.aspect` are literals computed from it. Existing calls with a hand-written scale keep working. The names carry a dot, so they cannot collide with a header parameter, even one called `surface`.
- It is scoped to its graph. A tile size inherited by imported graphs would change shared graphs from the outside.

## Pointwise evaluation

- `src/block.rs` holds the arithmetic of all nodes that need one texel of each input. A new per-texel operation gets its formula there and nowhere else.
- When only outputs are asked for and the tile has at least 256² texels, per-texel steps wait and are worked off together, 1024 texels at a time, until another kernel or an output needs one of them. Large tiles spent more time moving whole planes through memory than computing them. Only results that something outside the group reads are stored. The planes kept for waiting steps are limited to twelve grayscale maps, so memory stays bounded.
- `evaluate`, which keeps every step for inspection, and small tiles go one step at a time through the same code. `tests/grouping.rs` compares the two bit by bit.
- If a value in a group is not finite, the group runs again step by step, so the error names the step that caused it. Warnings keep the order of the graph.
- Results are independent of worker count.

## Wide instructions

- The program is built for every x86-64 processor. Per-texel arithmetic, fractal noise and voronoi noise are compiled a second time with AVX2 and that copy is chosen when the processor has it (`parallel::wide`). It does the same `f64` operations in the same order, without fused multiply-add, so both copies give the same bits.
- These calls are the only `unsafe` code: a function that requires AVX2 is called right after checking for it. Building the whole program for newer processors would have shut out older ones.
- Noise walks a row at a time and reuses the lattice values that neighboring texels share, instead of hashing them for each texel.

## Saving

- `--pbr` prepares and compresses up to four pictures side by side. The files are the same as before, and at most four are in memory at once.

## Parameter metadata and validation

- Numeric bounds shared by validation and discovery live in `src/constraints.rs` as `NumberRange` values. `ArgInfo.range` and `NodeInfo::rules()` carry per-argument ranges and cross-argument rules; `discovery::Entry` exposes `ranges()`, `rules` and `documentation()`.
- `matdesk --inspect NAME` keeps the existing signature, summary and example lines and adds `Ranges:` and `Rules:` lines when present. The signature text itself is unchanged. `validate_material` and graph insertion use the same shared constants, so changing a numeric bound updates the checker and `--inspect` together. Cross-argument rules (for example `min <= max`, nonzero scale factors, count budgets and `path` length) are enforced by validation and listed as rules in discovery.
- Documentation prose and examples describe the current accepted ranges; the executable metadata and validator are the authority. `tests/constraints.rs` checks metadata exposure and boundary acceptance/rejection, and `tests/discovery.rs` checks inventory counts, example runnability and catalog parity.

- Graph headers declare parameters as `name: int|number [limits] = default ["description"]`. This is additive version 1 syntax: older headers failed to parse with a typed default, and `name=value` keeps accepting any finite number. Limits are enforced rather than advisory, because a caller that cannot see the result needs a refusal, not a clamp. Values keep their DSL spelling end to end.
- Limits are inclusive and use `NumberRange`, like native arguments. Integer is unsigned because every integer socket is. There is no separate advisory range; put useful values in the description. Enum, color and Boolean parameters remain deferred.
- A violation is `Error::Argument` (`kind: "invalid_parameter"`), located at the call that passed the value rather than inside the called graph.
- JSON for `--interface` and `--inspect` has a fixed field order and shares one parameter shape. New fields may be added; existing ones keep their meaning. Discovery reads types from declarations and no longer guesses them from names.

## Sampling

- `resample=` has one name, one set of values and one default wherever a step reads between texels. A test holds every operation of the transform, warp and sampling categories to it, so new ones cannot forget it. Steps with nothing to resample refuse it instead of ignoring it.
- Stamps first had the same choice as `filter=bilinear|area`. That spelling stays valid and means the same.
- The fields that steer a warp are always read smoothly: nearest would only add steps to the motion.

## Seam check

- Figures beside the check never decide it. They exist because readers of the maps measure the border anyway and take a joint for a cut.

- A seam is found by evaluating the graph for the neighboring tile, not by judging pixels. That needs no threshold for "a strong edge" and cannot mistake a joint for a cut. Steps that read their own place get `Run::origin`; every other step is shared with the tile itself, so graphs without ramps and turns cost nothing.
- It is a warning. Pixels, exit codes and version 1 results do not change.

## Stamps

- `resample=area` is opt-in: version 1 graphs keep bilinear stamps bit for bit. Making it the default is a candidate for language version 2, together with any other default worth changing.
- Area reads box-averaged copies at power-of-two reductions per axis, made on demand, with up to 2x2 bilinear taps for the remainder. Copies hold the pattern multiplied by its mask.
- Settings on calls with a repeated tail are name-only options (`NodeInfo::options`, `Entry::options`). They always have a default and never take a position, so adding one cannot change an existing call.
- Stamps carry their candidate index. `stamp_regions` returns it as a region identity instead of adding a new field type, so every region tool works on stamps. Identities use a value range of their own, apart from the draws a layout makes with the same seed.

- Placement is refined by [separate steps](splatter.md#change-a-layout) that take a layout and return one, not by more arguments on `grid_layout`. One step works on every kind of layout, each has its own seed and map, and saved calls keep their signature.

## Colors as parameters

- A color parameter is an optional field input whose default is a constant, not a third kind of number. A caller can therefore replace it with a color or with a picture, nested graphs pass it on like any field, and nothing new reaches the kernels.
- The default is written with the existing `srgb()` and `rgb()`, so there is one spelling of a color everywhere and never a doubt about its encoding.

## The same result everywhere

- The same graph gives the same maps on any computer and any system, bit for bit. What an agent makes on one machine, another one can make again.
- Sine, powers and roots other than the square root come from `src/mathlib.rs` on every system, not from its C library. C libraries round the last bit in their own way, and running water or a pile grows one bit into another picture. The formulas are those of musl, which the released Linux programs had from the start, so published maps keep their pixels.
- The wide (AVX2) copies of kernels do the same arithmetic in the same order, and nothing is fused. `MATDESK_PLAIN=1` in the environment leaves them out, to check that.
- `tests/frozen/exact.txt` holds all bits of every operation and shared graph, with usual and with other settings, as one number each. `tests/frozen.rs` checks them, once more with one worker and without wide instructions. `tests/same_everywhere.rs` reads the source and refuses calls of the system's math.
- Checked on x86-64 with glibc and with musl. The Windows program has the same source and imports no such function; other processors were not tried.
- The size of a preview is not covered: a slow computer may get a smaller picture in time. Maps never depend on speed.

## Published graphs

- One exception, on 31 December 2026: piles and running water. Their ground was made anew for every size, its last bits differed, and since each piece decides where the next ones lie, `bark_mulch`, `crushed_stone`, `woodland_floor` and the streaks of `weathered_concrete` were arranged differently at each size. An agent approved one picture and exported another. No arrangement could match all of the published ones. They now have that of 2048 pixels, the usual export, everywhere: maps of that size stay the same byte for byte, others change. The rows of `ForestLitter`, `StonePile`, `WoodChips`, `WaterPaths` and `runoff` in `tests/frozen/results.txt` were made again for this, no others.
- A bundled or shared graph keeps its pixels, control types and defaults once it is on `main`. Improvements get a new name. Saved materials call these graphs by name and hold no copy, so an edit would change them without a trace.
- `tests/frozen/results.txt` stores the mean and 48 samples per channel of a 96x72 render in thousandths, with a slack of 2. `exact.txt` beside it holds every bit. It complements the exact [visual baseline](visual-regression.md), which needs the reference platform. The rows were checked against `c639cc8`, before any of the agent-facing work.

## Review of steps

- Warnings are hints, never errors: a control at zero may switch a layer off on purpose. They go to stderr, so stdout and exit codes stay as they were.
- Constants and what follows from them alone are stored as one value. A full plane that holds one value everywhere therefore came from inputs that vary, which is exactly the mistake worth reporting, at no extra cost.
- Steps of called graphs are judged by their ports only. A shared graph may switch off parts of itself.
- Captions use a small built-in bitmap font. They need no font file.

- Previews reflect a computed studio instead of two lights. With lights alone wet and metallic areas came out black, which invites correcting maps that are right. The lobe of each roughness is blurred in closed form: no samples, no noise, no image file. It changes previews only.

- The sphere of the preview is displaced per pixel instead of by a mesh, so a control for its density trades time for precision and never shows edges. Depth comes from `surface`, not from a preview setting; exaggeration is a view option and leaves the files alone.
- `transmission` is a map like `opacity`, `ior` and `thickness` are numbers of the whole material and stand with its size in `surface`. The tint is `base_color`, as renderers have it, not another map.

## Finished picture

- `--final` is a second renderer beside the views, not in place of them. Views answer in a second and saved pictures of them keep their pixels; the finished one takes minutes and shows how a material sits in light.
- It traces the triangles of the model with the tree that the bake already had. A tile becomes a mesh too: one tile, which rays meet again at every repeat, so a ground has no end and no more triangles.
- Lamps are measured by what they do, 1 for white, not in watts: an agent can move or resize one without finding its strength again.
- Maps are packed to what files hold, 8 bits and 16 for the normal, one set after another. Eight sets at 4096 pixels take 1.6 GB in place of 5.4.
- Samples depend on the pixel and their number alone, sums are made in their order, and no time limit cuts them: a picture has to be the same everywhere. A picture that would take an agent's client too long is refused with a word on `export_maps`.
- Clear glass is met by chance, not looked for from lamps. Light through glass is noisier so, and the renderer stays small.
- The noise that is left is cleaned by a plain statistical filter, not a trained one: it invents nothing and needs no file.

## Materials inside materials

- The depth ratio of a called material is applied where `.relief` is written, not to its `height`, so that graphs which mix heights by eye keep their look. Tiles are repeated by an explicit `tile`, since only the author knows which maps are used.

## Drawings and words

- Files are resolved while a graph loads, by the loader that also resolves imports: one place decides what may be read, and `--watch` sees every file. A file name is always a literal. A shared graph that takes a picture declares a gray or color input instead, so that its caller's folder counts.
- No system fonts. A graph must give the same picture on every machine, so two small fonts are part of the program and others lie next to the graph.
- Fonts, SVG and text layout are read by code of our own to keep the single dependency. It covers TrueType outlines, joined Arabic, ligatures, contextual rules, joined strokes, marks and kerning, and the parts of SVG that drawing programs write for flat art; the rest is named in a warning, never dropped silently. PostScript outlines, the weights of variable fonts, clipping and gradients would be the next steps.
- Two faults in the first Arabic lines were corrected in place rather than kept for old graphs: a kerned letter moved away from its neighbor instead of toward it, which could open a gap inside a word such as في, and a vowel typed before a doubling sign ended up below it. Latin text did not change.
- Curves become lines once, fine enough for 8K tiles, and are filled exactly along each of 16 lines per texel. Everything is painted on a torus, so no word can be cut at the border.
- Settings of `curve_layout` that `stamp_*` steps could not give are part of it: they need the direction or the length of the path. A loop closes evenly rather than keeping the exact step, since a visible joint is worse than a spacing that is off by a fraction.
- Words are a parameter type of their own rather than a string for everything: only `text` reads it.

## Regions as a whole

- Region tools that place something work on whole pieces, joined across edges and gaps, in one pass (`src/region/place.rs`). The two older ones keep their per-part frames without a setting, because saved materials rely on them.
- A setting for each piece is a gray input that counts by its mean there, not a map with a range of its own: `region_random` and any other region tool then feed any setting.
- Name-only settings may be fields. Left out, they allocate nothing.

## Operation table

- `src/operation.rs` holds one exhaustive match from `Node` to the kernel module that computes it, when uniform inputs give a uniform result, and its eviction cost. `Node::kind` and `Node::parameters` are exhaustive too. There are no catch-all defaults: treating a position-dependent kernel as uniform by default would render a flat picture without any error.
- `Node` is `#[non_exhaustive]`, so adding an operation does not break Rust callers that match on it. Removing or changing a variant still does.
- `tests/operations.rs` derives its cases from descriptors: uniform inputs against planes of the same value, both sides of every documented range, and one worker against four.

## Models

- A graph that opens a [model](models.md) renders its UV layout in place of a tile, with the same steps, cache and exports. A model is a kind of its own, not a hidden setting, so one graph can still use tiles for its materials and lay them on.
- Tiles go on by projection in space at a stated size in meters, not through the UVs, because seams and uneven texel density are the two faults that show first on a model.
- Every texel outside the layout stands for the nearest place on the surface. Padding then needs no step of its own, and no step has to know where the layout ends.
- Slots that share a layout make one set of maps and slots that lie over each other one each, found by drawing them. Overlap between slots with textures of their own is normal and gets no warning; overlap within a slot does.
- What the sets of a model have in common is made once. While they are made, `Session::each_set` holds the maps where the graph turns from tiles to the model, and nothing else, outside the cache budget. A budget large enough for everything took 1.5 GB for the drum at 1024².
- The preview in an export shows the exported maps themselves while those of all sets stay under 256 MB, and maps made for it at 1280² otherwise.
- glTF and OBJ are read by code of this project, without new dependencies. FBX is closed and undocumented. Unwrapping stays with the 3D program.
- A high poly is an option of `model`, not a model beside it. Every step that reads the shape then follows it without a change to the graph, and without the option not a bit differs.
- One graph serves many models through one setting, `model`, that every root graph takes, and not through a second way of loading or a tool of its own (`src/choice.rs`). It replaces the whole `model` call of a text, because its other settings speak of the old file. The choice is written as one word, `drum.glb,Metal=Caps`, which is the same on the command line, in `set` and in `material.json`, and becomes an ordinary `model` call.
- Parts with other names are told by whoever chooses the model. Guessing from similar names would give a wrong material without a word; a part that is missing stops the graph before it renders, with the names that there are.
- Sizes of ready wear stay relative to the model by default, since saved graphs rely on it; `size` in meters is the option for sets of props.
- Rays towards a high poly leave along the plain normal of the face and turn to the shading normal within a band beside folds, whose width comes from the gap between the two models there. Rays along the shading normal everywhere, the usual way, lean every bolt on a flat face with soft edges.
- A ray that misses takes the nearest place and is counted, since a hole in a map is worse than a slightly wrong place. The count comes with every check as `high_poly`.
- With a high poly the 3D view takes its shadows from it. Those of the coarse faces would cut the soft shading that the normal map restores.
- Tangents are computed in the engine after the published MikkTSpace method and checked against those of Blender.

## Sprites

- A [sprite](sprites.md) is a graph that declares `base_color` and `opacity` but not all maps of a material. There is no keyword for it, and a complete material can be saved as one too.
- Straight alpha is the default, because PNG means it that way. `premultiplied` multiplies the values that the file holds, after the sRGB curve, as sprite tools do.
- Views lay it over the ground with the values on screen, not in linear light, as most 2D programs blend.
- Warnings about borders that do not meet and about small marks are left out, since one picture does not repeat.
- Materials stay the subject of Matdesk. Time is a parameter of the graph, and frames are separate renders.

## Discovery and verification

- Bitmap inputs are supplied by the CLI or Rust caller as [explicit snapshots](raster.md). Files that a graph names itself are read by [`image`, `svg` and `text`](drawing.md). Resampling and decoded sample values are part of node identity. Binding paths are not. Linear RGB8 data packing is opt-in; ordinary Color PNG output retains the sRGB transfer.
- Discovery is compiled from descriptors: built-in DSL calls, catalog calls and editable bundled graphs. Numbers of them stand in the README only, where a test compares them with the program. `src/bundled.rs` registers bundled graphs; file-local imports override them at load time and are intentionally not indexed.
- The standard checks are `cargo fmt --check`, `cargo test --all-targets` and `cargo clippy --all-targets -- -D warnings`, run locally. `scripts/check.sh` runs all of it and more, and the release scripts refuse a commit that it has not passed. Its tests are built with the `checked` profile: optimized, but a number that leaves its range stops the program. There is no hosted CI.
- [Releases](releasing.md) are made by one local script, for the same reason: it builds a static Linux program from `main`, tries the unpacked zip, and publishes only after the uploaded file came back unchanged. The file name has no version, so one link always leads to the latest.
