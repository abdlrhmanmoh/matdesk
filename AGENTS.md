# Working on Strata

Read [the research index](docs/research/README.md) and [design proposal](docs/research/design.md) before changing the engine. These are pinned research notes, not claims of implemented behavior. Check the current source and tests first.

- Start with [current capabilities and next milestones](docs/roadmap.md). Keep new artist presets as editable [library graphs](library/README.md) when possible. Use `--nodes` then `--inspect NAME` or `strata::discovery` for the full inventory. Keep parser dispatch and metadata together (`src/builtin.rs`, `src/catalog.rs`); follow library instructions for `src/bundled.rs`. Update examples and `tests/discovery.rs` with any additions. Keep CLI output terse and the renderer CPU-only.
- For node work, see [inventory instructions](docs/research/inventory.md), [399 node definitions](docs/research/nodes.jsonl) and [algorithm notes](docs/research/algorithms.md).
- For runtime work, see [the Rust audit](docs/research/rust-audit.md).
- Keep the engine independent, pure Rust, headless, local and CPU-first. Prioritize seamless 2D materials, typed graphs, deterministic seeds and inspectable intermediate results. Keep reusable artistic graphs separate from native kernels. Mesh workflows come later.
- Preserve the research snapshots. Record new decisions separately in docs/. Credit upstream developers. Before adapting code, verify file-level terms and record upstream permalink, authors, license, notices, changes and local path in THIRD_PARTY.md. Do not assume a repository license covers every embedded shader or asset.
- Run cargo fmt --check, cargo test --all-targets and cargo clippy --all-targets -- -D warnings. Test periodic boundaries and non-square domains. Distinguish proposed benchmarks from measured results.
