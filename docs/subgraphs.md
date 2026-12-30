# Phase 1G.2 — reusable graphs and typed sockets

A graph without required inputs is directly runnable. Give it one name, numeric defaults and explicit outputs to make it importable. For example, save as `grain.matdesk`:

```text
graph Grain(seed=17, amount=.2)
raw = noise($seed, 6, 9)
out height = raw * $amount
out color = raw | gradient_map(rgb(.1,.05,.01), rgb(.4,.3,.2))
```

In a sibling file:

```text
graph Surface(seed=47)
import "grain.matdesk"
a = @Grain()
b = @Grain(amount=.4, seed=$seed)
out height = a.height + b.height
out base_color = blend(a.color,b.color,b.height)
```

- One statement per line or separate with semicolons; `#` starts a comment. Graph names, parameters, bindings and ports use the existing ASCII identifier syntax. `out` marks an ordinary binding as public; forward references work. Export a port again with `out name = child.port`. A single-output instance is also a field; multi-output instances require `.port` in expressions.
- Use `$name` where a literal would go, including integer arguments and scalar field constants. Numeric defaults are mandatory; numeric overrides are named, unordered numeric literals or forwarded parameters. No numeric parameter expressions or implicit seed changes. The [declaration](#declared-parameters) and then the consuming operation check type and range; integer seeds parse directly from the literal, not via a float. An omitted override means the graph default, not the previous override.
- Direct imports take precedence over [embedded generators](../library/README.md) of the same name, only in the importing definition. No transitive visibility. Self-calls still fail, even for a graph named like a bundled one. Paths are relative to the importing file's canonical directory, not the process directory. Imports require a relative `.matdesk` path and a named graph with at least one output. Inside double quotes `#`, parentheses and semicolons are literal path characters. No quote escapes or multiline paths. Headers and calls follow the [multiline rules](incremental.md). Use trusted files: relative paths can include `..` and follow symlinks. stdin and in-memory source do not resolve files.
- Imports are read once per canonical file per load. Import cycles, duplicate names, self-instantiation, missing bindings/ports and dependency cycles are errors. Limit: 32 files along an import path, 65,536 expanded statements per compilation/patch. File headers/imports are checked on load; operation bodies are checked when expanded (run a library file standalone to validate its defaults). No runtime library scans or filesystem watching.

## Declared parameters

A parameter can state its type, inclusive limits and meaning:

```text
graph Wall(
  seed: int = 47 "Pattern variation",
  rows: int 1..64 = 7 "Courses per tile",
  joint: number 0..1 = .2 "Joint width in course heights",
  lift: number 0.. = .1
)
out height = noise($seed,$rows)*$joint + $lift*.01
```

- `int` is an unsigned whole number, exact up to u64. `number` is any finite number. Limits are optional and may be open on one side (`0..`, `..1`). The default is mandatory and must fit. The quoted description is optional, stays on one line and may contain commas.
- Limits are enforced, not hints. Defaults, `--set`, `Session::load_with_parameters`, call overrides and values forwarded with `$name` are all checked before rendering. The error names the parameter, the value and what fits: `line 9, wall (@Wall): rows=900: expected integer 1..=64`.
- `name=value` still declares an untyped parameter that takes any finite number. A declaration never changes pixels, so typing an existing header is safe as long as its callers stay inside the limits.
- `FILE --interface` lists declared parameters under the signature. `--interface --json` and `--inspect NAME --json` print one JSON object with `type`, `min`, `max`, `default` and `description` for every parameter. Defaults are strings holding the literal as written, since a seed can exceed what a float holds; undeclared types and limits are `null`.

## Tile size

`surface(width=1.2,height=.8,depth=.01)` states the [real-world size](pbr.md#real-world-size) of one tile and gives the graph `$surface.scale` and `$surface.aspect`.

### Materials inside a material

A called material that states its surface brings its depth and size along:

```text
surface(width=3,height=3,depth=.03)
wall = @OldBrick()
render = @Render()
brick = tile(wall.relief,$wall.surface.across,$wall.surface.down)
```

- `wall.relief` is `wall.height` in the depth of the calling graph. Height 1 of a wall 14 mm deep becomes .47 in a material 30 mm deep. Reliefs of several materials can then be compared and stacked as they are: `max(brick,plaster*left+.4)`.
- `$wall.surface.across` and `$wall.surface.down` say how many tiles of it fit into this one, as whole numbers from 1. Pass them to `tile` for each map that you use, and choose sizes that divide.
- `$wall.surface.depth`, `width`, `height`, `scale` and `aspect` are its own values, with the settings of this call.
- Derive `normal` and `ao` anew from the combined height with `$surface.scale`.

They count for the statements after the call, and only when the call stands alone on its line, as `wall = @OldBrick()`. An output that is itself called `relief` stays what it is. [Broken plaster](../examples/broken_plaster.matdesk) lays plaster over old bricks this way.

## File version

A file may start with `matdesk 1`, the version of the language it was written for:

```text
matdesk 1
graph Grain(seed=17)
out height = noise($seed,6)
```

The version pins defaults and algorithms, so a later release can change either without silently altering saved graphs. Version 1 is the only one so far. A missing header means version 1 forever, not "latest"; an unsupported version is an error with its line. The header must be the first statement (comments may precede it).

- **Imports** each follow their own header. A file never passes its version to the graphs it imports, nor inherits theirs.
- **Bundled graphs** declare their own version too, so a caller's version does not change them. Once published they [keep their look](../library/README.md#published-graphs-stay-put): a better version arrives under a new name.
- **Inline sources and stdin** follow the same rule as files.
- **Patches** use the version of the open document. They may repeat it but not declare another. The first patch into an empty session may choose the version.

Nodes built with the Rust API are already lowered and have no version.

## Colors and optional maps

A header parameter can be a color, or a gray map with a value to fall back on:

```text
graph PaintedPlate(
  paint: color = srgb(150,40,30) "Paint",
  dirt: gray = 0 "Where dirt gathers",
  wear: number 0..1 = .3 "Chipped paint"
)
out base_color = blend(paint,srgb(60,52,44),dirt)
```

- Write the default as in any expression: `srgb(150,40,30)` takes the 0..255 values of a color picker, `rgb(.45,.14,.07)` takes linear numbers. Both name the same colors, and fields are linear in either case. A gray default is one number. They take no range.
- Inside the graph use the bare name, `paint`, since it is a field. `$paint` is an error.
- A caller can give another constant, `@PaintedPlate(paint=srgb(20,60,120))`, or a whole field, `paint=other.base_color` or `dirt=fractal(7,5)`. Pass an own parameter on with `paint=paint`. Left out, the default holds.
- From outside use `--set "paint=srgb(20,60,120)"` or `set: {"paint": "srgb(20,60,120)"}` in the MCP tools. `--bitmap` can replace either kind with a picture.
- A pipe goes to the required input. When all are optional, name all but one.
- `--interface` lists them with the parameters, and `material.json` stores the values used.

## Required fields

For root gray and color inputs, [bind bitmap snapshots](raster.md) with `--bitmap` or `Session::bind_bitmap`. A graph file itself does not read raster paths.

[EdgeDamage](../examples/leaves/edge_damage.matdesk) is an ordinary graph, not a native operation:

```text
graph EdgeDamage(mask:gray, noise:gray, amount=.5)
rim = mask | blur(.012) | invert()
out damaged = mask - rim * noise * $amount | clamp(0,1)
```

[Damage](../examples/leaves/damage.matdesk) imports it alongside Leaf:

```text
leaf = @Leaf()
grain = noise(17,48,52)
disc = circle(.5,.5,.31) | levels(-.003,.003,1) | invert()
out shape = @EdgeDamage(mask=disc, noise=grain)
out chipped = leaf.mask | @EdgeDamage(noise=grain,amount=.7) | blur(.002)
```

- Declare required inputs as `name:gray`, `name:color`, `name:normal`, `name:region` (a [flood fill result](cobblestone.md#region-identity)) or `name:path` (a [path value](path.md), not a field; it can also be piped, aliased and exported). Reference them by bare name, not `$`. Give a gray or color input a default to make it [optional](#colors-and-optional-maps). Fields and numeric settings cannot share a key. No automatic color, normal or grayscale conversion. The one exception: a region bound to a `gray` input is read as its preview shade and stops being a region.
- Bind fields by name to any field expression, including `noise=noise(17,48,52)`, `mask=child.mask` or a forwarded input. The expression resolves in the caller, not the imported graph. Numbers in field expressions make Gray constants.
- A pipe fills the first unbound field input after named arguments. Since all field inputs are required, leave exactly one open; zero or multiple openings are errors. The type must match. Numeric parameters never consume a pipe.
- Use `shape` or `shape.damaged` interchangeably. Inside expressions, `@Leaf().mask` selects a port without naming the instance. To retain all ports assign the call directly to a binding.
- `--interface` checks a definition with symbolic inputs, without synthesizing pixels. Render through a caller: evaluating an unbound input fails.

```sh
cargo run --release -- examples/leaves/edge_damage.matdesk --interface
# EdgeDamage(mask:Gray, noise:Gray, amount=.5) -> damaged:Gray
target/release/matdesk examples/leaves/damage.matdesk shape 384 256 target/shape.png
target/release/matdesk examples/leaves/damage.matdesk chipped 384 256 target/chipped.png
```

## Inspect and render

[Veins](../examples/leaves/veins.matdesk) feeds [Leaf](../examples/leaves/leaf.matdesk); [Pair](../examples/leaves/pair.matdesk) makes spring and autumn variants. The four aligned fields share a UV domain. Pair exposes spring for the PBR viewer; the second variant stays separately addressable, not scattered.

```sh
cargo run --release -- examples/leaves/leaf.matdesk --interface
# Leaf(bend=1.6, green=.4, seed=23) -> mask:Gray, height:Gray, base_color:Color, roughness:Gray
target/release/matdesk examples/leaves/veins.matdesk veins 320 320 target/veins.png
target/release/matdesk examples/leaves/leaf.matdesk height 320 320 target/leaf.png
target/release/matdesk examples/leaves/pair.matdesk autumn.base_color 320 320 target/autumn.base_color.png
target/release/matdesk examples/leaves/pair.matdesk --view quad 256 target/leaves.png
```

## Sessions and cache scope

```rust
let mut s = matdesk::Session::default();
s.load("examples/leaves/pair.matdesk")?;
println!("{}", s.interface()); // declared interface; no pixels
s.evaluate(&["spring.height", "autumn.base_color"], 512, 320)?;
s.apply("spring = @Leaf(green=.2)")?; // uses the loaded imports
let run = s.evaluate(&["spring.height", "autumn.base_color"], 512, 320)?;
assert_eq!(run.evaluated_count(), 0);
```

`Session::load` replaces the document, rereading dependencies. `apply` with a graph header replaces it with a standalone in-memory definition; plain bindings patch the existing root. Edit an entire instance, never one of its ports. Use a full replacement to change the interface. Invalid edits leave the previous graph, imports, interface and cache intact. As before, evaluation is separate from edit validation.

Expansion lowers each instance to isolated names (e.g. debug stage `spring#v#veins`, also used in [error locations](incremental.md#errors)) and typed port aliases sharing field allocations. The DSL cannot capture caller bindings or refer to private instance stages. Evaluation visits only requested ancestors. Cached results are keyed by [content](incremental.md#cache), so two instances with equal inputs and parameters share them. Changing `green` need not recompute height; changing a forwarded seed recomputes its consumers, not an unrelated sibling. No persistent cache or whole-file digest.

## Phase 1H — Splatter

[Splatter](splatter.md) reuses a seeded layout across ordinary field expressions, including nested graph outputs. See the [forest floor](../examples/forest_floor.matdesk) for an aligned multi-variant material.
