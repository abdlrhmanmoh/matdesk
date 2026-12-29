# Headless material engine — source research

**Build an independent Rust document and evaluator.** Use Textura for the agent interaction model and small periodic CPU kernels, MaterialCraft for cook/cache and programmable graph design, and Material Maker as a catalog of authoring semantics. The highest-value first milestone is a repeatable cobblestone graph that survives edits without recomputing unrelated maps. A large node menu is a poor first target: libraries, native operations and runtime machinery are three different counts.

## Deliverables

* [Searchable Material Maker inventory](nodes.jsonl) · [schema, extraction limits and jq queries](inventory.md) — 399 unique definitions, 340 shaders, seven material/export templates and 52 composites; 626 direct wires. All direct edge endpoint names checked against child names. “Primitive” describes storage, not a promised kernel.
* [MaterialCraft and Textura audit](rust-audit.md) — crate boundaries, graph/program models, scheduling, memory, caches, processors, preview and export. MaterialCraft's 583 tracked library packages are **not** 583 native operations. Textura's history is **not** persistent incremental evaluation.
* [Algorithm comparisons](algorithms.md) — periodic distance, labels, cell edges, sampling, slope, relief and AO, with reference tests and differences that matter to artists.
* [Proposed language, protocol and benchmark](design.md) — versioned typed graph, eval/inspect/tx/export, bounded pixel and pattern domains, cache behavior and acceptance gates.

## Evidence base

Inspected shallow Git checkouts; branch tips compared with upstream refs. Links in the reports point to these immutable snapshots:

|Repository / branch|Commit and entry point|
|---|---|
|RodZill4/material-maker master|[bc8ed144edba4229d50913ad485664b7bc40b6af](https://github.com/RodZill4/material-maker/blob/bc8ed144edba4229d50913ad485664b7bc40b6af/addons/material_maker/engine/loader.gd)|
|storytold/materialcraft main|[38804af5d60272ca0d2aadcf6310e3c1e481cd3c](https://github.com/storytold/materialcraft/blob/38804af5d60272ca0d2aadcf6310e3c1e481cd3c/Cargo.toml)|
|fabian-becker/textura main|[040bc0f02df2508b4371dd0ad3ec81f1e8477d83](https://github.com/fabian-becker/textura/blob/040bc0f02df2508b4371dd0ad3ec81f1e8477d83/Cargo.toml)|

Evidence = source, manifests, notices, static JSON extraction and selected ZIP/XML inspection. Algorithm proposals, cost implications and the matrix below are engineering judgments. No proprietary source, no engine implementation or imported runtime code.

## Reuse and attribution matrix

|Component|Recommendation|Conditions / blockers|
|---|---|---|
|Textura wrapped line envelope, row filtering, sampling, cell tests|Reuse small reviewed functions where signatures fit; adapt scalar fields to physical units and feature IDs.|[MIT](https://github.com/fabian-becker/textura/blob/040bc0f02df2508b4371dd0ad3ec81f1e8477d83/LICENSE-MIT) or [Apache-2.0](https://github.com/fabian-becker/textura/blob/040bc0f02df2508b4371dd0ad3ec81f1e8477d83/LICENSE-APACHE), © 2026 fabian-becker. Preserve notices and credit exact files. Do not assume PNG/MCP dependencies or docs/icon assets inherit this selection.|
|Textura MCP and renderer|Adapt source-first interaction and budget rehearsal; reimplement revision store, graph types, incremental cache and inspection.|Session stores text; baked maps and fixed ops constrain generality. Avoid coupling core to Tokio/rmcp.|
|MaterialCraft document, eval and processors|Adapt graph snapshots, cache accounting, property/stamp split; reimplement core contracts. Consider isolated CPU code only after dependency review.|[MIT](https://github.com/storytold/materialcraft/blob/38804af5d60272ca0d2aadcf6310e3c1e481cd3c/LICENSE-MIT) or [Apache-2.0](https://github.com/storytold/materialcraft/blob/38804af5d60272ca0d2aadcf6310e3c1e481cd3c/LICENSE-APACHE), © 2026 ArtCraft Team and MaterialCraft contributors. [NOTICE](https://github.com/storytold/materialcraft/blob/38804af5d60272ca0d2aadcf6310e3c1e481cd3c/NOTICE) details third parties; craft-libs, GPU and editor integration are separate review surfaces.|
|MaterialCraft .mcraft library|Use as composition references; defer import. Credit authors for any translated graph.|[Attribution](https://github.com/storytold/materialcraft/blob/38804af5d60272ca0d2aadcf6310e3c1e481cd3c/ATTRIBUTION.md) explicitly claims original dual-licensed graph packages, separate starter/component rows. This is upstream provenance, not independent chain-of-title verification. Follow linked resources recursively. Christoph Peters blue noise CC0; Hosek/Wilkie sampling lookup BSD-3-Clause. Exclude ArtCraft trademarks, vendor icons and unrelated installer material.|
|Material Maker definitions and Godot runtime|Use inventory and adapt reviewed math; reimplement runtime, typed ports and buffering.|[MIT](https://github.com/RodZill4/material-maker/blob/bc8ed144edba4229d50913ad485664b7bc40b6af/LICENSE.md), © 2018-present Rodolphe Suescun and contributors; [notice included](MaterialMaker-MIT.md). Godot/GDScript/shader templates are not Rust kernels. Fonts, GodotSteam and GUT have separate notices; do not bundle them.|
|Embedded shader contributions|Review individually before translation; avoid ambiguous or share-alike snippets in permissive core.|[Voronoi](https://github.com/RodZill4/material-maker/blob/bc8ed144edba4229d50913ad485664b7bc40b6af/addons/material_maker/nodes/voronoi.mmg) credits Inigo Quilez MIT; [Kuwahara](https://github.com/RodZill4/material-maker/blob/bc8ed144edba4229d50913ad485664b7bc40b6af/addons/material_maker/nodes/classic_kuwahara.mmg#L198) Garrett Gunnell MIT; [denoiser](https://github.com/RodZill4/material-maker/blob/bc8ed144edba4229d50913ad485664b7bc40b6af/addons/material_maker/nodes/denoiser_shader.mmg#L28) Michele Morrone BSD-2-Clause. [Skewed bricks](https://github.com/RodZill4/material-maker/blob/bc8ed144edba4229d50913ad485664b7bc40b6af/addons/material_maker/nodes/skewed_bricks.mmg#L41) explicitly cites CC BY-SA 3.0; [shard FBM](https://github.com/RodZill4/material-maker/blob/bc8ed144edba4229d50913ad485664b7bc40b6af/addons/material_maker/nodes/shard_fbm.mmg#L20) links a third-party shader, not sufficient permission on its own.|
|Periodic components, typed region tables, exact nearest-site provenance, transactional persistence|Reimplement from specified contracts and published methods.|No claim that any single upstream implements this combination. Keep mesh rays, cages, tangent conventions and UV dilation for a separate phase.|

For future reuse keep a per-file ledger: upstream URL + commit, original path, authors, applicable license text, modifications, linked assets and downstream location. Prefer a documented MIT election where offered; retain copyright and permission notices in source and distributed acknowledgements. Preserve applicable BSD notices/disclaimers; if electing Apache retain license and relevant NOTICE, mark modified files. Verify transitive Cargo features, native build dependencies and resource provenance before calling any build pure Rust. No blanket legal clearance implied.

## Explicit gaps

No compilation, benchmarks, renders, visual parity tests, serialization round trips or proof of CPU/GPU equivalence. Static inventory does not instantiate Godot, expand generics or infer every shader dependency. Rust audit samples representative paths, not every native definition, archive, dependency or error branch. Literature links support method selection, not validated numerical reproduction. Region-label design is proposed rather than measured. No proprietary compatibility claims, final project name, mesh-baker audit or final distribution license decision.
