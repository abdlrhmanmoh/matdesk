# Phase 1G.2 — reusable graphs and typed sockets

A graph without required inputs is directly runnable. Give it one name, numeric defaults and explicit outputs to make it importable. For example, save as `grain.strata`:

```text
graph Grain(seed=17, amount=.2)
raw = noise($seed, 6, 9)
out height = raw * $amount
out color = raw | gradient_map(rgb(.1,.05,.01), rgb(.4,.3,.2))
```

In a sibling file:

```text
graph Surface(seed=47)
import "grain.strata"
a = @Grain()
b = @Grain(amount=.4, seed=$seed)
out height = a.height + b.height
out base_color = blend(a.color,b.color,b.height)
```

- One statement per line or separate with semicolons; `#` starts a comment. Graph names, parameters, bindings and ports use the existing ASCII identifier syntax. `out` marks an ordinary binding as public; forward references work. Export a port again with `out name = child.port`. A single-output instance is also a field; multi-output instances require `.port` in expressions.
- Use `$name` where a literal would go, including integer arguments and scalar field constants. Numeric defaults are mandatory; numeric overrides are named, unordered numeric literals or forwarded parameters. No numeric parameter expressions or implicit seed changes. The consuming operation checks type and range; integer seeds parse directly from the literal, not via a float. An omitted override means the graph default, not the previous override.
- Direct imports take precedence over [embedded generators](../library/README.md) of the same name, only in the importing definition. No transitive visibility. Self-calls still fail, even for a graph named like a bundled one. Paths are relative to the importing file's canonical directory, not the process directory. Imports require a relative `.strata` path and a named graph with at least one output. Inside double quotes `#`, parentheses and semicolons are literal path characters. No quote escapes or multiline paths. Headers and calls follow the [multiline rules](incremental.md). Use trusted files: relative paths can include `..` and follow symlinks. stdin and in-memory source do not resolve files.
- Imports are read once per canonical file per load. Import cycles, duplicate names, self-instantiation, missing bindings/ports and dependency cycles are errors. Limit: 32 files along an import path, 65,536 expanded statements per compilation/patch. File headers/imports are checked on load; operation bodies are checked when expanded (run a library file standalone to validate its defaults). No runtime library scans or filesystem watching.

## File version

A file may start with `strata 1`, the version of the language it was written for:

```text
strata 1
graph Grain(seed=17)
out height = noise($seed,6)
```

The version pins defaults and algorithms, so a later release can change either without silently altering saved graphs. Version 1 is the only one so far. A missing header means version 1 forever, not "latest"; an unsupported version is an error with its line. The header must be the first statement (comments may precede it).

- **Imports** each follow their own header. A file never passes its version to the graphs it imports, nor inherits theirs.
- **Bundled graphs** declare their own version too, so a caller's version does not change them. They can still be edited between releases; import a copy to pin one.
- **Inline sources and stdin** follow the same rule as files.
- **Patches** use the version of the open document. They may repeat it but not declare another. The first patch into an empty session may choose the version.

Nodes built with the Rust API are already lowered and have no version.

## Required fields

[EdgeDamage](../examples/leaves/edge_damage.strata) is an ordinary graph, not a native operation:

```text
graph EdgeDamage(mask:gray, noise:gray, amount=.5)
rim = mask | blur(.012) | invert()
out damaged = mask - rim * noise * $amount | clamp(0,1)
```

[Damage](../examples/leaves/damage.strata) imports it alongside Leaf:

```text
leaf = @Leaf()
grain = noise(17,48,52)
disc = circle(.5,.5,.31) | levels(-.003,.003,1) | invert()
out shape = @EdgeDamage(mask=disc, noise=grain)
out chipped = leaf.mask | @EdgeDamage(noise=grain,amount=.7) | blur(.002)
```

- Declare required inputs as `name:gray`, `name:color`, `name:normal` or `name:path` (a [path value](path.md), not a field; it can also be piped, aliased and exported). Reference them by bare name, not `$`. Fields and numeric settings cannot share a key. No automatic color, normal or grayscale conversion. Flood-fill labels remain metadata on Gray aliases, not a separate socket kind.
- Bind fields by name to any field expression, including `noise=noise(17,48,52)`, `mask=child.mask` or a forwarded input. The expression resolves in the caller, not the imported graph. Numbers in field expressions make Gray constants.
- A pipe fills the first unbound field input after named arguments. Since all field inputs are required, leave exactly one open; zero or multiple openings are errors. The type must match. Numeric parameters never consume a pipe.
- Use `shape` or `shape.damaged` interchangeably. Inside expressions, `@Leaf().mask` selects a port without naming the instance. To retain all ports assign the call directly to a binding.
- `--interface` checks a definition with symbolic inputs, without synthesizing pixels. Render through a caller: evaluating an unbound input fails.

```sh
cargo run --release -- examples/leaves/edge_damage.strata --interface
# EdgeDamage(mask:Gray, noise:Gray, amount=.5) -> damaged:Gray
target/release/strata examples/leaves/damage.strata shape 384 256 target/shape.png
target/release/strata examples/leaves/damage.strata chipped 384 256 target/chipped.png
```

## Inspect and render

[Veins](../examples/leaves/veins.strata) feeds [Leaf](../examples/leaves/leaf.strata); [Pair](../examples/leaves/pair.strata) makes spring and autumn variants. The four aligned fields share a UV domain. Pair exposes spring for the PBR viewer; the second variant stays separately addressable, not scattered.

```sh
cargo run --release -- examples/leaves/leaf.strata --interface
# Leaf(bend=1.6, green=.4, seed=23) -> mask:Gray, height:Gray, base_color:Color, roughness:Gray
target/release/strata examples/leaves/veins.strata veins 320 320 target/veins.png
target/release/strata examples/leaves/leaf.strata height 320 320 target/leaf.png
target/release/strata examples/leaves/pair.strata autumn.base_color 320 320 target/autumn.base_color.png
target/release/strata examples/leaves/pair.strata --view quad 256 target/leaves.png
```

## Sessions and cache scope

```rust
let mut s = strata::Session::default();
s.load("examples/leaves/pair.strata")?;
println!("{}", s.interface()); // declared interface; no pixels
s.evaluate(&["spring.height", "autumn.base_color"], 512, 320)?;
s.apply("spring = @Leaf(green=.2)")?; // uses the loaded imports
let run = s.evaluate(&["spring.height", "autumn.base_color"], 512, 320)?;
assert_eq!(run.evaluated_count(), 0);
```

`Session::load` replaces the document, rereading dependencies. `apply` with a graph header replaces it with a standalone in-memory definition; plain bindings patch the existing root. Edit an entire instance, never one of its ports. Use a full replacement to change the interface. Invalid edits leave the previous graph, imports, interface and cache intact. As before, evaluation is separate from edit validation.

Expansion lowers each instance to isolated names (e.g. debug stage `spring#v#veins`, also used in [error locations](incremental.md#errors)) and typed port aliases sharing field allocations. The DSL cannot capture caller bindings or refer to private instance stages. Evaluation visits only requested ancestors. No cross-instance deduplication: two instances have independent cache entries even with equal seeds. On recompile, identical named nodes retain their last successful field; changed operations, parameters (including signed zero) or input names invalidate that node and its downstream closure. Removed names are dropped. Changing green need not invalidate height; changing a forwarded seed invalidates consumers, not an unrelated sibling. Renaming an instance or renumbering anonymous expression stages can cost reuse. One resolution per cached node, no persistent cache or whole-file digest. See [incremental sessions](incremental.md).

## Phase 1H — Splatter

[Splatter](splatter.md) reuses a seeded layout across ordinary field expressions, including nested graph outputs. See the [forest floor](../examples/forest_floor.strata) for an aligned multi-variant material.
