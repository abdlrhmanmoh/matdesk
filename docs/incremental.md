# Incremental sessions

Run `cargo run --example incremental` for a cold evaluation, warm repeat and gain edit. Keep one `Session::default()` alive and submit short patches with `session.apply(source)?`. Example first patch:

```text
grain=noise(seed=47,x=8,y=5); gain=.6
mask=grain*gain+.2 |> clamp(0,1) # clip after addition
rough=mask | invert()
```

Then submit just `gain=.8`. Evaluate any names with `session.evaluate(&["mask","rough"],320,200)?`. A run borrows the session: finish inspecting it before editing again. For a fresh reference use `session.graph().evaluate(...)`.

## Syntax

- Newline or semicolon separates assignments. ASCII identifiers start with a letter or underscore and continue with letters, digits or underscores. Case matters. `#` comments end at newline. Parenthesized expressions can span lines. A line starting with `|` or `|>` continues the previous expression, even across blank or comment lines. A semicolon ends the statement; it cannot continue a call. No trailing commas or general newline continuation after operators.
- Reference a binding by name. Aliases like `copy=grain` share pixels. Finite signed decimal f32 literals (including exponents) broadcast to the full domain. Parentheses group expressions; unary `-` binds tightest, then left-associative `*` and `/`, then left-associative `+` and `-`. Division follows `divide`, returning zero on an exact zero denominator.
- Native calls bind positional arguments in signature order, including any pipe in slot one. Labels can appear in any order and skip defaults. After the first out-of-order label, name all remaining arguments: `noise(seed=1,4)` works but `noise(x=4,1)` is ambiguous. Unknown, duplicate (including piped), missing and ambiguous bindings fail the whole edit. Repeated pairs (points, stops, stamp variants) retain group order; finish each pair before repeating a label. Fields lower in signature order, so reordering labels alone preserves cached nodes.
- `noise(seed,x,y)` uses a u64 seed and positive u32 lattice periods; omit y to reuse x. `gradient()` is the horizontal texel-center coordinate, a ramp with an intentional reset at the tile boundary. Catalog-driven operations in [math/adjustments](adjust.md), [2D transforms](transform.md) and [paths](path.md) use the same parser; `matdesk --nodes [FILTER]` prints signatures and categories; `matdesk --inspect NAME` adds types, summary, enforced ranges/rules and example.
- `add(a,b)`, `subtract(a,b)`, `multiply(a,b)`, `invert(input)` (one minus input), `clamp(input,min,max)`. Bounds and noise parameters must be literals. Only clamp clips values. Lowest precedence `|` or `|>` supplies the first argument: `g | subtract(b=.2) | invert()` means `invert(subtract(g,.2))`.
- Expression nesting is bounded (64 recursive levels). See [errors](#errors) for diagnostics. This is a small independent grammar, not a Sculta importer.

## Errors

```text
line 2, b (blur): blur sigma in 0..=0.25
@Veins line 9, spring#v#veins (levels): NonFinite
```

Syntax, type, parameter and evaluation errors name the binding, the operation inside it and the line that wrote it. Anonymous stages such as `b#0` report as their binding `b`. Inside an instance the path joins instance and binding names with `#` (an inline call adds its graph name, e.g. `b#Leaf@0#mask`), and the line counts in the named graph's own file. Without a graph name it counts in the text that last set the binding, which may be an earlier patch or the loaded file. Nodes set through the Rust API have no line.

From Rust match `error.root()` for the cause, or `Error::Node(e)` for `e.node`, `e.call`, `e.graph` and `e.line`; `load` wraps both in `Error::File`. `Graph::insert` returns the bare cause for the node being inserted. Locations are not part of node identity: moving or reformatting lines keeps cached results.

For machine-readable diagnostics, `Error::report()` returns an `ErrorReport` (also available from `ErrorReport::from(&error)`) with the stable snake_case `kind`, a location-free `message`, the full `text`, and optional `node`, `call`, `graph`, `line` and `file` fields. The CLI exposes the same object with `--error-format json` (printed as one line on stderr); the default text form is unchanged. See [errors and CLI](decisions.md#errors-and-cli) for the field contract and [threads](decisions.md#threads-and-worker-panics) for `EngineConfig` and `--threads`.

## Editing and reuse

Rust callers can also use `session.edit([Edit::Set("gain".into(), Node::Constant(0.8))])?` and `Edit::Remove(name)` in any combination. The session reserves # for generated stages. Both patch APIs upsert names, retain omitted bindings and validate the whole candidate DAG before publication. Forward references and coordinated deletes are allowed; duplicate edits, unknown names, dangling inputs, invalid parameters and cycles reject the entire batch without disturbing cached results. Evaluation is separate: arithmetic overflow fails the run without publishing partial cache entries, **not** rolling back a previously committed patch.

Edits share unchanged node definitions and rebuild graph metadata, not pixels. Validation deliberately revisits the whole graph: see the leaf edit timing in the benchmark.

## Cache

The cache is in memory and scoped to one `Session`; nothing is written to disk or shared between sessions or processes. Results are keyed by content: the operation, its exact parameter bits (`0` and `-0` differ), the content of its inputs and the resolution. Names, line numbers and edit history are not part of the key. So undoing an edit, returning to an earlier resolution, renaming a binding or repeating an expression under another name (including in another graph instance) all reuse earlier results. A [path](path.md) has no resolution and serves every size. Keys are compared exactly, not just by hash, so a collision cannot return wrong pixels.

- `evaluate` visits every requested ancestor and keeps it inspectable, recomputing those no longer cached. `evaluate_outputs` keeps only targets and does not look behind a cached value, so repeating it costs nothing while the targets fit. Prefer it at large sizes.
- `hits()` counts visited names whose value was cached before the run and `evaluated()` lists the others in execution order. Names for the same value (aliases, repeated expressions) are listed separately but computed once, budget permitting. `get(name)` includes hits. Inline expressions lower to ordinary nodes (including constants); generated names such as `mask#0` count too and are unstable across rewrites.
- The budget defaults to 512 MiB. `set_cache_budget(bytes)` trims immediately; zero disables storage. When full, the entry with the lowest recompute cost per byte leaves first; age eventually removes unused expensive entries, and equal costs fall back to least recently used. `evaluate_outputs` favors its targets. Edits and resolution changes evict nothing by themselves, so a long session can grow to its budget. `clear_cache()` releases everything.
- `cache_bytes()` counts held buffers (including regions and geometry) plus a few hundred bytes of bookkeeping per entry. Aliases share one entry. This is not a process memory limit: live runs, temporary buffers and the old cache during a pending run are separate.
- What a step showed (blank, cut off) and how long it took stays when its value leaves, so warnings are the same from a full and an empty cache. `cost(w,h)` adds up those times. `aside(|s| ...)` runs large work without keeping it.
- `each_set` runs work for every set of maps of a [model](models.md). For that time it also holds the values that all sets read, whatever the budget is; `cache_bytes()` does not count them.
- A failed run changes nothing in the cache, including eviction order.

Without a session, `Graph::evaluate` and `Graph::evaluate_outputs` never cache; the latter releases each field after its last consumer. A one-shot CLI render works the same way: its session has a zero budget because nothing runs after it. Only `--watch` keeps the default budget. Allow four bytes per gray pixel, twelve for RGB or normals, four for regions. Constants and values derived only from constants store one texel at any size.

At 2048², repeating an unchanged evaluation of the six maps of [cobblestone](../examples/cobblestone.matdesk) (85 nodes, default budget) recomputes 0 with `evaluate_outputs`, and about 30 cheap ones in 0.2 s with `evaluate`, against 1.8 s cold on the i5-11400H below.

## Release microbenchmark

`cargo run --release --example bench` runs the fixed two-noise graph in [bench.rs](../examples/bench.rs) at 1024×640, one discarded trial followed by 20 measured triplets. Each trial resets gain and clears the cache outside timing. Cold means empty-cache evaluation, not process startup; warm repeats identical targets; selective timing includes parsing and committing the gain change plus evaluation. Counts are asserted; the program reports median and nearest-rank p95. A chain of about 250 nodes then times one leaf edit without evaluation. The last suite times individual stages at 320×200 with cached inputs (wide blur, cells, mask, bevel, slope and relief), then a 192² cube preview. Each line reports cache bytes, not peak memory; the gain edit keeps the previous version for undo. This is not the proposed cobblestone benchmark.

Example measurement (i5-11400H, rustc 1.100.0, default release profile):

| Case | Median | p95 | Hits | Evaluated |
|---|---:|---:|---:|---:|
| Cold | 11.455 ms | 12.104 ms | 0 | 7 |
| Warm | 8.19 µs | 9.252 µs | 7 | 0 |
| Gain edit | 2.772 ms | 3.468 ms | 3 | 4 |
| Leaf edit, commit only | 130 µs | 140 µs | – | – |

The gain edit reuses both noise planes and roughness. Timing depends on hardware and system load.
