# Credits and provenance

The research draws on Material Maker (Rodolphe Suescun and contributors), MaterialCraft (ArtCraft Team and contributors), Textura (fabian-becker), and the Sculta tool interface. See [the source and licensing matrix](docs/research/README.md) for pinned references and exceptions.

The Material Maker definition inventory in docs/research/nodes.jsonl is derived from the snapshot listed there. [Material Maker MIT notice](docs/research/MaterialMaker-MIT.md).

## Fonts

Two fonts are compiled into the program: Cairo Bold (The Cairo Project Authors) and Saira Stencil One (The Saira Stencil Project Authors), both reduced to the letters needed and under the SIL Open Font License 1.1. [Sources, changes and license texts](fonts/README.md); retain them with distributions.

## Lettering in an example

The words in [arabic_sign.matdesk](examples/agent/arabic_sign.matdesk) are outlines made with Noto Naskh Arabic Bold, with changed spacing, strokes and dots. Copyright 2022 The Noto Project Authors (https://github.com/notofonts/arabic), SIL Open Font License 1.1. The font itself is not part of this repository or of the program.

## Phase 1C

The CLI (src/main.rs) and `image` (src/picture.rs) use the image-rs Developers' [png 0.18.1](https://crates.io/crates/png/0.18.1) unmodified. No upstream kernels or example assets were copied. See [MIT notices and package links](docs/png-notices.md) for all active third-party packages; retain them with distributions.

Checked Cargo.lock, cargo metadata, packaged licenses and cargo tree -e features. The default build uses flate2's Rust backend with miniz_oxide, not native zlib. All active dependencies offer MIT; simd-adler32 is MIT only, the others also offer Apache-2.0 (adler2 additionally 0BSD, miniz_oxide additionally Zlib). Optional lock entries zlib-rs (Zlib), sirocco and adler32furious (MIT OR Apache-2.0) are not in the active tree.

## Math

Every program contains this, so that a graph gives the same maps on every system. It uses [libm 0.2.16](https://crates.io/crates/libm/0.2.16) (The Rust Project Developers and the authors of musl, MIT) unmodified, and `src/mathlib.rs` ports ten functions and their tables from [musl 1.2.4](https://git.musl-libc.org/cgit/musl/tree/src/math?h=v1.2.4) (Arm Limited, MIT) and the cube root (Sun Microsystems, by way of FreeBSD and musl). Changes: translated to Rust, without exception flags, other rounding modes and fused operations. [Notices](docs/libm-notices.md); retain them with distributions.
