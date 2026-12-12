# Alloy

Alloy is a Phoenix/LiveView administration product for capturing and
refining **engineering intent** — the capabilities a team must preserve
as software changes. It sits above the Rust "Foundry" execution engine
and beside Epilogue Tracker, integrating with Foundry through versioned
artifacts.

The authoritative product specification lives in [`docs/`](docs/index.md)
and is published at <https://vetzal.com/alloy/>. For how to develop in
this repo — stack, commands, the quality gate, and conventions — see
[`AGENTS.md`](AGENTS.md).

## Layout

This is a monorepo with four apps, two Rust libraries behind them and a docs
site:

- [`apps/web/`](apps/web/) — the Phoenix/LiveView app and PostgreSQL data
  layer ([`apps/web/AGENTS.md`](apps/web/AGENTS.md)).
- [`apps/cli/`](apps/cli/) — the `alloy` thin-client Rust CLI
  ([`apps/cli/AGENTS.md`](apps/cli/AGENTS.md)).
- [`apps/assay/`](apps/assay/README.md): the `assay` CLI. It checks whether a
  codebase's code holds its intents, and keeps the records in its `.intent/`
  folder ([`apps/assay/AGENTS.md`](apps/assay/AGENTS.md)).
- [`apps/smelt/`](apps/smelt/README.md): the `smelt` CLI. It turns what a
  codebase decided about its intents into guidance for its coding agents
  ([`apps/smelt/AGENTS.md`](apps/smelt/AGENTS.md)).
- [`crates/alloy-graph/`](crates/alloy-graph/): the intent graph, and the rules
  for how an intent stands in a codebase
  ([`crates/alloy-graph/AGENTS.md`](crates/alloy-graph/AGENTS.md)).
  The web app calls it through `apps/web/native/alloy_graph_nif`.
- [`crates/alloy-workbench/`](crates/alloy-workbench/): what the command lines
  that work beside the code share, such as reading the catalogue at a commit
  ([`crates/alloy-workbench/AGENTS.md`](crates/alloy-workbench/AGENTS.md)).
- [`docs/`](docs/index.md) — the product spec and the VitePress site.

## Quick start

You need Elixir, PostgreSQL and a Rust toolchain.

```bash
cd apps/web
mix setup          # deps + database + assets
mix phx.server     # http://localhost:4000
```

Database credentials default to the local OS user (trust-auth Postgres)
and are overridable via `DB_USER`, `DB_PASSWORD`, `DB_HOST`, `DB_NAME`. The
tests default to the user `postgres` with the password `postgres`.

To see how a codebase on your machine stands against the shared intents, set
`ALLOY_CATALOGUE_DIR` and `ALLOY_LOCAL_CODEBASES` before you start the server.
This works in development only. See
[the codebase page](apps/web/AGENTS.md#the-codebase-page).

## Quality gate

```bash
cd apps/web
mix quality        # format, compile (warnings as errors), credo, sobelow, test
mix dialyzer       # type analysis
mix deps.audit     # dependency vulnerability scan
```

The Rust crates are one cargo workspace. Run its gate at the repo root:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
```

See [`AGENTS.md`](AGENTS.md) for the full gates and engineering philosophy.

## Learn more

- Phoenix: https://hexdocs.pm/phoenix/overview.html
- Phoenix LiveView: https://hexdocs.pm/phoenix_live_view
- Ecto: https://hexdocs.pm/ecto

## License

Proprietary — © 2026 Mojility Inc. All rights reserved. See [`LICENSE`](LICENSE).
The source is public for visibility; it is not open source. Licensing
inquiries: licensing@mojility.ca
