# Strata

A headless procedural material authoring engine in Rust. Artists and agents will wire typed nodes in code, inspect intermediate results and bake reproducible PBR maps. No editor or display server required.

**Status:** Phase 1 CPU foundation. Standard-library Rust, single-threaded and grayscale only. No GUI, server, parser or persistent cache.

## Try it

With stable Rust, run:

```sh
cargo test
cargo run --example preview
```

The [example](examples/preview.rs) writes or replaces `preview.pgm` in the working directory: a seamless 320×200 grayscale tile. It combines two seeded noise fields with a scalar weight, multiply, add and clamp.

Use `Graph::insert` in dependency order, then `Graph::evaluate` with target names, width and height. Inspect computed fields with `Run::get` and execution order with `Run::evaluated`. Only requested nodes and their ancestors run, once each per call.

- [CPU foundation decisions and sampling conventions](docs/cpu-foundation.md)

- [Research index and reuse decisions](docs/research/README.md)
- [Proposed graph, agent protocol and cobblestone benchmark](docs/research/design.md)
- [Contributor and agent instructions](AGENTS.md)

The seamless cobblestone benchmark is proposed, not implemented or measured.
