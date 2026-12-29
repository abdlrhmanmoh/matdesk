# Credits and provenance

The research draws on Material Maker (Rodolphe Suescun and contributors), MaterialCraft (ArtCraft Team and contributors), Textura (fabian-becker), and the Sculta tool interface. See [the source and licensing matrix](docs/research/README.md) for pinned references and exceptions.

The Material Maker definition inventory in docs/research/nodes.jsonl is derived from the snapshot listed there. [Material Maker MIT notice](docs/research/MaterialMaker-MIT.md).

## Phase 1C

The CLI (src/main.rs) uses the image-rs Developers' [png 0.18.1](https://crates.io/crates/png/0.18.1) unmodified. No upstream kernels or example assets were copied. See [MIT notices and package links](docs/png-notices.md) for all active third-party packages; retain them with distributions.

Checked Cargo.lock, cargo metadata, packaged licenses and cargo tree -e features. The default build uses flate2's Rust backend with miniz_oxide, not native zlib. All active dependencies offer MIT; simd-adler32 is MIT only, the others also offer Apache-2.0 (adler2 additionally 0BSD, miniz_oxide additionally Zlib). Optional lock entries zlib-rs (Zlib), sirocco and adler32furious (MIT OR Apache-2.0) are not in the active tree.
