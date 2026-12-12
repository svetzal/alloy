# AGENTS.md — Alloy web app (`apps/web/`)

This is the Phoenix/LiveView application and its PostgreSQL data layer —
the administration product for capturing and refining **engineering
intent**. Run every `mix` command from this directory (`apps/web/`).

> **The product spec lives in the repo-root `docs/`.** It is the
> authoritative source of truth for the domain. Start at `docs/index.md`,
> then `docs/delivery/mvp.md`, `docs/data-model/core-entities.md`, and
> `docs/integration/architectural-decision.md`. **Do not modify `docs/`**
> as part of implementation work — treat it as read-only spec.

The Foundry integration itself is **out of scope** for current work
unless a task says otherwise.

**Suggested subagent:** `elixir-phoenix-craftsperson`.

## Tech stack

- **Elixir** ~> 1.15 (developed on 1.19.5) / **Erlang/OTP 28**.
- **Phoenix 1.8** + **LiveView 1.1**, **Bandit** server.
- **Ecto 3 + PostgreSQL** (`postgrex`). Primary keys are **`binary_id`
  (UUID)** — the data model uses UUID-ish ids throughout.
- **Tailwind** + **daisyUI** + **esbuild** for assets.
- **Rustler** 0.38 for the intent graph. Compiling the app needs a Rust
  toolchain, and running it needs `git`.
- **Req** for HTTP (never `:httpoison`/`:tesla`/`:httpc`).

## Common commands

All commands run from `apps/web/`:

```bash
mix setup            # deps, db create+migrate+seed, assets
mix phx.server       # run the app at http://localhost:4000
iex -S mix phx.server

mix test             # run the suite (auto creates/migrates test db)
mix test path/to/test.exs:42
mix test --cover     # coverage (threshold ratchets up over time)

mix quality          # FULL GATE: format check, compile (warnings as
                     # errors), credo --strict, sobelow, test
mix dialyzer         # type analysis (slow; PLT cached in priv/plts)
mix deps.audit       # dependency vulnerability scan
mix hex.audit        # retired-package check
mix docs             # generate ex_doc
```

### The codebase page

`/projects/:project_key/codebase` shows how a project's code stands against the
engineering intents, and lists the intents for it that have neither a check nor
a decision. It changes nothing.
It reads folders on this machine, so it works in development only. Set two
variables before you start the server:

- `ALLOY_CATALOGUE_DIR`: the checkout that holds the shared catalogue.
- `ALLOY_LOCAL_CODEBASES`: `project-key=/absolute/path` pairs, with commas
  between them. A path cannot contain a comma. Each repository must have its
  records in `.intent/`.

```bash
ALLOY_CATALOGUE_DIR=/path/to/catalogue \
ALLOY_LOCAL_CODEBASES="ledger=/path/to/ledger" \
mix phx.server
```

The server does not start if a pair is malformed or a path is relative. Without
both variables, or for a project that is not listed, the project page has no
"Codebase" link and the address is not found. `config/runtime.exs` reads the
variables only in development. A path never comes from a request: the project key
selects an entry.

### Database

Dev/test DB credentials are environment-overridable and default to the
local OS user for trust-auth Postgres:

- `DB_USER` (default: `$USER`, else `postgres`. In tests: `postgres`)
- `DB_PASSWORD` (default: empty. In tests: `postgres`)
- `DB_HOST` (default: `localhost`)
- `DB_NAME` (default: `alloy_dev`)

Production is driven entirely by `config/runtime.exs` (`DATABASE_URL`).

If the database has not been created yet:

```bash
mix ecto.create && mix ecto.migrate
```

## Quality gate (the standard for "done")

Work is not done until **all** of these are green:

| Gate | Command | Notes |
|------|---------|-------|
| Format | `mix format --check-formatted` | |
| Compile | `mix compile --warnings-as-errors` | warnings are errors |
| Lint | `mix credo --strict` | **zero** issues |
| Security (code) | `mix sobelow --config` | fails on any low+ finding |
| Security (deps) | `mix deps.audit` | known-vuln scan |
| Tests | `mix test` | all pass |
| Coverage | `mix test --cover` | above configured threshold |
| Types | `mix dialyzer` | zero errors |

`mix quality` runs the fast subset (everything except `dialyzer` and
`deps.audit`, which are run separately because they are slow or
network-dependent). Run `dialyzer` and `deps.audit` before pushing.

### Acknowledged scaffold-level exceptions

- **Sobelow `Config.CSP` / `Config.HTTPS`** are ignored in
  `.sobelow-conf`. `Config.HTTPS`: Alloy runs behind a reverse proxy
  that terminates TLS, so the app serves plain HTTP and does not manage
  certs/HSTS — a settled decision, not a follow-up. `Config.CSP`: a
  Content-Security-Policy is authored once the UI's script needs are
  known (revisit during UI hardening).
- **Coverage threshold** is low at bootstrap (mostly generated
  boilerplate). RAISE it as domain code lands; the functional core
  should sit well above 90%.

## How we build (engineering philosophy)

- **Functional core, imperative shell.** Pure business logic lives in
  `lib/alloy/` contexts with no side effects. I/O — DB, HTTP, the
  filesystem, the eventual Foundry boundary — is pushed to thin
  **gateway** modules behind behaviours. Web (`lib/alloy_web/`) depends
  on core, never the reverse.
- **Gateways, not mocked internals.** Only mock gateway behaviours (via
  **Mox**); never mock library internals. If you need to fake a
  third-party library, wrap it in a gateway first. Don't write tests for
  thin gateways with no logic — move any logic into the core and test it
  there.
- **Tests are the spec.** Prefer writing the failing test first. Test
  behaviour, not implementation. Use `start_supervised!/1`; avoid
  `Process.sleep/1`.
- **Contexts own queries.** Never put Ecto queries in LiveViews; always
  use changesets for writes; always preload associations used in
  templates.
- **Phoenix conventions.** Follow `usage-rules.md` (in this directory —
  the Phoenix/Elixir framework guidance shipped with the installer) for
  LiveView, HEEx, forms, streams, auth scopes, and UI/dark-mode rules.

## The intent graph

`Alloy.Graph.Native.read_codebase/2` reads a catalogue folder and a
repository's `.intent/` records, and returns how each intent stands in that
codebase. The rules are in `crates/alloy-graph/`. Show what it returns, and do
not work a standing out again in Elixir.

- `native/alloy_graph_nif/` copies the library's report into Elixir terms and
  holds no rules. Put anything more than a field copy in `crates/alloy-graph/`,
  with tests. Its types and the types in `lib/alloy/graph/native.ex` change
  together.
- `mix compile` builds it in release mode into the repo-root `target/` and
  copies the result to `priv/native/`, which git ignores.
- The library runs `git`. The Erlang VM ignores `SIGCHLD`, so
  `read_codebase/2` sets that signal to its default first. A native function
  that starts a program hangs or loses its result without that.
- The web app calls it through `Alloy.Codebases`, behind the `Alloy.Graph`
  behaviour. Tests use `Alloy.GraphMock` (Mox) and the return values in
  `test/support/fixtures/codebases_fixtures.ex`. When the types in
  `native.ex` change, change those fixtures too.
- `AlloyWeb.CodebaseLive.Overview` sorts intents into the parts of the page by
  the `standing` field, and counts them. A doubt that every check shares is said
  once for the page.
- `without_record` has the intents for the codebase that nothing is recorded
  about, or the reason that they cannot be worked out. The page always shows
  the count or the reason, so that the other counts are not read as everything.
- The call runs on a dirty IO scheduler and keeps nothing between calls.

## App layout

```text
apps/web/
├── lib/alloy/          # functional core: contexts, schemas, gateways (no web deps)
├── lib/alloy_web/      # web shell: LiveViews, controllers, components, router
├── native/             # alloy_graph_nif (Rust), compiled by mix
├── priv/repo/          # migrations + seeds
├── test/               # ExUnit; test/support has DataCase / ConnCase
├── config/             # Elixir/Phoenix config (dev/test/prod/runtime)
├── assets/             # Tailwind + esbuild sources
└── usage-rules.md      # Phoenix/Elixir framework guidance
```

See the repo-root `AGENTS.md` for cross-cutting concerns (docs site,
version control, the CLI), and `docs/` for the product spec.
