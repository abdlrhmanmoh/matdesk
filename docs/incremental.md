# Phase 1B: incremental sessions

Run `cargo run --example incremental` for a cold evaluation, warm repeat and gain edit. Keep one `Session::default()` alive and submit short patches with `session.apply(source)?`. Example first patch:

```text
grain=noise(seed=47,x=8,y=5); gain=.6
mask=grain*gain+.2 |> clamp(0,1) # clip after addition
rough=mask | invert()
```

Then submit just `gain=.8`. Evaluate any names with `session.evaluate(&["mask","rough"],320,200)?`. A run borrows the session: finish inspecting it before editing again. For a fresh reference use `session.graph().evaluate(...)`.

## Syntax

- Newline or semicolon separates assignments. ASCII identifiers start with a letter or underscore and continue with letters, digits or underscores. Case matters. `#` comments end at newline. Parenthesized expressions can span lines. A line starting with `|` or `|>` continues the previous expression, even across blank or comment lines. A semicolon ends the statement; it cannot continue a call. No trailing commas or general newline continuation after operators.
- Reference a binding by name. Aliases like `copy=grain` share pixels. Finite signed decimal f32 literals (including exponents) broadcast to the full domain. Parentheses group expressions; `*` binds tighter than left-associative `+` and `-`. No division or unary minus on fields.
- Native calls bind positional arguments in signature order, including any pipe in slot one. Labels can appear in any order and skip defaults. After the first out-of-order label, name all remaining arguments: `noise(seed=1,4)` works but `noise(x=4,1)` is ambiguous. Unknown, duplicate (including piped), missing and ambiguous bindings fail the whole edit. Repeated pairs (points, stops, stamp variants) retain group order; finish each pair before repeating a label. Fields lower in signature order, so reordering labels alone preserves cached nodes.
- `noise(seed,x,y)` uses a u64 seed and positive u32 lattice periods; omit y to reuse x. `gradient()` is the horizontal texel-center coordinate, a ramp with an intentional reset at the tile boundary. Catalog-driven operations in [math/adjustments](adjust.md), [2D transforms](transform.md) and [paths](path.md) use the same parser; `strata --nodes [FILTER]` prints signatures and categories; `strata --inspect NAME` adds types, summary and example.
- `add(a,b)`, `subtract(a,b)`, `multiply(a,b)`, `invert(input)` (one minus input), `clamp(input,min,max)`. Bounds and noise parameters must be literals. Only clamp clips values. Lowest precedence `|` or `|>` supplies the first argument: `g | subtract(b=.2) | invert()` means `invert(subtract(g,.2))`.
- Expression nesting is bounded (64 recursive levels). See [errors](#errors) for diagnostics. This is a small independent grammar, not a Sculta importer.

## Errors

```text
line 2, b (blur): blur sigma in 0..=0.25
@Veins line 9, spring#v#veins (levels): NonFinite
```

Syntax, type, parameter and evaluation errors name the binding, the operation inside it and the line that wrote it. Anonymous stages such as `b#0` report as their binding `b`. Inside an instance the path joins instance and binding names with `#` (an inline call adds its graph name, e.g. `b#Leaf@0#mask`), and the line counts in the named graph's own file. Without a graph name it counts in the text that last set the binding, which may be an earlier patch or the loaded file. Nodes set through the Rust API have no line.

From Rust match `error.root()` for the cause, or `Error::Node(e)` for `e.node`, `e.call`, `e.graph` and `e.line`; `load` wraps both in `Error::File`. `Graph::insert` returns the bare cause for the node being inserted. Locations are not part of node identity: moving or reformatting lines keeps cached results.

## Editing and reuse

Rust callers can also use `session.edit([Edit::Set("gain".into(), Node::Constant(0.8))])?` and `Edit::Remove(name)` in any combination. The session reserves # for generated stages. Both patch APIs upsert names, retain omitted bindings and validate the whole candidate DAG before publication. Forward references and coordinated deletes are allowed; duplicate edits, unknown names, dangling inputs, invalid parameters and cycles reject the entire batch without disturbing cached results. Evaluation is separate: arithmetic overflow fails the run without publishing partial cache entries, **not** rolling back a previously committed patch.

Edits share unchanged node definitions and rebuild graph metadata, not pixels. Compare each definition and its inputs in dependency order, evicting changes and descendants. Validation deliberately revisits the whole graph: see the leaf edit timing in the benchmark. At most one immutable field per node survives in the cache, reused only at matching width **and** height. The exception is a [path](path.md): its geometry has no resolution, so one cached value serves every size. Strokes and layouts made from it remain per-resolution. A successful different-size render drops all incompatible entries, even outside its closure. `clear_cache()` releases all session entries. Each run visits unique requested ancestors including targets: `hits()` counts reused fields, `evaluated_count()` counts misses, `evaluated()` lists misses in execution order, and `get(name)` includes hits. Inline expressions lower to ordinary nodes (including constants); generated names such as `mask#0` count too and are unstable across rewrites. Name expensive reusable stages explicitly.

The session cache defaults to 512 MiB. `set_cache_budget(bytes)` trims least recently used entries immediately; zero disables storage. Successful runs refresh recency in evaluation order. `cache_bytes()` counts buffer capacities (including labels and geometry), charging aliases separately. This is not a process memory limit: live runs, temporary buffers, metadata and the old cache during a pending run are separate.

`Graph::evaluate` and `Session::evaluate` keep ancestors inspectable. Use `evaluate_outputs` on either to release non-target references after their last consumer; session cache references still apply. The CLI uses the uncached outputs-only path. Allow four bytes per gray pixel, twelve for RGB or normals, plus four for flood labels. Constants and values derived only from constants store one texel at any size.

## Release microbenchmark

`cargo run --release --example bench` runs the fixed two-noise graph in [bench.rs](../examples/bench.rs) at 1024×640, one discarded trial followed by 20 measured triplets. Each trial resets gain and clears the cache outside timing. Cold means empty-cache evaluation, not process startup; warm repeats identical targets; selective timing includes parsing and committing the gain change plus evaluation. Counts are asserted; the program reports median and nearest-rank p95. A chain of about 250 nodes then times one leaf edit without evaluation. The last suite times individual stages at 320×200 with cached inputs (wide blur, cells, mask, bevel, slope and relief), then a 192² cube preview. Each line reports cumulative cache bytes, not peak memory. This is not the proposed cobblestone benchmark.

Example measurement (i5-11400H, rustc 1.100.0, default release profile):

| Case | Median | p95 | Hits | Evaluated |
|---|---:|---:|---:|---:|
| Cold | 14.628 ms | 15.397 ms | 0 | 7 |
| Warm | 10.915 µs | 15.523 µs | 7 | 0 |
| Gain edit | 3.931 ms | 4.064 ms | 3 | 4 |
| Leaf edit, commit only | 130 µs | 138 µs | – | – |

The gain edit reuses both noise planes and roughness. Timing depends on hardware and system load.
