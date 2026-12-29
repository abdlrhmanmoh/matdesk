# Artist generators

Editable graphs, not new Rust kernels. These sources ship in the binary; use them from any directory, file, stdin or `Session::apply` without imports:

```text
graph Surface(seed=47)
cloth = @Fabric(repeats=19)
dirt = @Dirt(seed=$seed,amount=.43)
spill = @Stains(amount=.32)
out height = cloth*.42 + dirt*.055
out weathering = max(dirt,spill)
```

Single-output instances work like ordinary fields. To use an edited copy immediately, add e.g. `import "../library/dirt.matdesk"` in a file under `examples/`. Direct imports win by exact graph name in that file only, including subsequent session patches. Duplicate imports of a name, imports matching the current header and self-calls are errors. No fallback on invalid overrides. Paths resolve relative to the importing file, not the working directory. Use trusted files only (symlinks and `..` allowed); stdin and in-memory source cannot import files. No directory scans. `--inspect Dirt` describes the compiled version; use `FILE --interface` for a local copy.

| Graph | Output | Artist controls |
|---|---|---|
| [Dirt](dirt.matdesk) | `mask` | Patchy deposits. Raise `amount` for coverage, `grit` for breakup. |
| [Stains](stains.matdesk) | `mask` | Liquid pools. Raise `amount` for coverage, `rim` for the dried edge. |
| [Fabric](fabric.matdesk) | `height` | Alternating plain weave. `repeats` is the number of two-thread repeats on each axis (integer 1–64); `fuzz` adds grain. |

All outputs are Gray in [0,1]. White means more coverage or higher relief. Use integer seeds. For Dirt and Stains, `scale` is a positive integer cycle count (higher = smaller patches). Start with 0–1 for amount, grit, rim and fuzz. These are suggested ranges, not UI constraints. At small resolutions use fewer repeats to avoid aliasing. Fabric is a height pattern, not a complete cloth shader.

## Adding a bundled generator

Write a self-contained `.matdesk` file here with a short first-line `# ` summary including units, a [`matdesk N` version header](../docs/subgraphs.md#file-version), a unique PascalCase header, numeric defaults and one explicit output. No imports, graph calls or required sockets in bundled sources. Register its lowercase `generator/category` and `include_str!` in `src/bundled.rs` and rebuild. Discovery reads defaults and output types from the graph; `seed`, `scale` and `repeats` denote unsigned integers here, other controls are numbers. Update `src/discovery.rs` if introducing other integer controls. Types are hints; consuming operations validate literals. Update the table, counts and source parity tests in `tests/discovery.rs`. Keep names unique ignoring ASCII case across the full index.

From the repository root:

```sh
cargo build --release
target/release/matdesk library/dirt.matdesk --interface
target/release/matdesk library/stains.matdesk mask 512 512 target/spills.png
target/release/matdesk library/fabric.matdesk height 512 512 target/weave.png
target/release/matdesk examples/worn_canvas.matdesk --pbr 512 512 target/canvas
```

[Worn canvas](../examples/worn_canvas.matdesk) combines the three generators. It uses separate wear masks for color and roughness, so spilled liquid doesn't emboss the weave.

![Worn canvas, flat CPU preview](../docs/worn-canvas.png)
