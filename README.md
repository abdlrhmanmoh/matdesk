# Strata

A headless procedural material authoring engine in Rust. Artists and agents will wire typed nodes in code, inspect intermediate results and bake reproducible PBR maps. No editor or display server required.

**Status:** research and first CPU primitives. No CLI or MCP server yet.

- [Research index and reuse decisions](docs/research/README.md)
- [Proposed graph, agent protocol and cobblestone benchmark](docs/research/design.md)
- [Contributor and agent instructions](AGENTS.md)

Run `cargo test` with stable Rust. The first benchmark is a seamless cobblestone surface, including regions crossing tile boundaries.
