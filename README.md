# Alloy

Alloy keeps a team's **engineering intent**: the capabilities a codebase must
preserve as it changes, with the reasons for them. It says which of those intents
each codebase has adopted, checks whether the code holds them, and guides the
coding agents that work on it.

It is two command-line tools and a desktop app that work beside the code. There is
no server.

The documentation is a book, published at <https://vetzal.ca/alloy/> and kept in
[`book/`](book/src/SUMMARY.md): a user guide, a reference and the product
specification. For how to develop in
this repo — stack, commands, the quality gate, and conventions — see
[`AGENTS.md`](AGENTS.md).

## Layout

This is a monorepo with two command-line tools, a desktop app, the two Rust
libraries behind them and a book:

- [`apps/assay/`](apps/assay/README.md): the `assay` CLI. It checks whether a
  codebase's code holds its intents, and keeps the records in its `.intent/`
  folder ([`apps/assay/AGENTS.md`](apps/assay/AGENTS.md)).
- [`apps/smelt/`](apps/smelt/README.md): the `smelt` CLI. It turns what a
  codebase decided about its intents into guidance for its coding agents
  ([`apps/smelt/AGENTS.md`](apps/smelt/AGENTS.md)).
- [`apps/desktop/`](apps/desktop/README.md): the desktop app. It shows the
  catalogue and how its intents stand in a codebase, edits the catalogue, and
  records what the codebase decides ([`apps/desktop/AGENTS.md`](apps/desktop/AGENTS.md)).
- [`crates/alloy-graph/`](crates/alloy-graph/): the intent graph, and the rules
  for how an intent stands in a codebase
  ([`crates/alloy-graph/AGENTS.md`](crates/alloy-graph/AGENTS.md)).
- [`crates/alloy-workbench/`](crates/alloy-workbench/): what the apps share,
  such as opening the catalogue and the codebase and saving to the files of both
  ([`crates/alloy-workbench/AGENTS.md`](crates/alloy-workbench/AGENTS.md)).
- [`book/`](book/src/SUMMARY.md): the user guide, the reference and the product
  specification, built with mdBook.

## Quick start

You need a Rust toolchain, a C compiler, and a git checkout of a catalogue of intents.

```bash
cargo install --locked --path apps/assay
cargo install --locked --path apps/smelt
cargo install --locked --path apps/desktop
export ALLOY_CATALOGUE_DIR=~/guidelines   # the checkout of the catalogue

cd your-project
assay check        # which intents the code holds; writes nothing
alloy-desktop      # the same intents in a window, with the reasons for them
```

## Quality gate

The Rust crates are one cargo workspace. Run its gate at the repo root:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
mdbook build book
```

See [`AGENTS.md`](AGENTS.md) for the full gates and engineering philosophy.

## License

Proprietary — © 2026 Mojility Inc. All rights reserved. See [`LICENSE`](LICENSE).
The source is public for visibility; it is not open source. Licensing
inquiries: licensing@mojility.ca
