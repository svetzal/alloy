# AGENTS.md — Working in the Alloy repository

Alloy is a product for capturing and refining **engineering intent**. It
sits above the Rust "Foundry" execution engine and integrates with it
through versioned artifacts. This is a **monorepo** with four apps, two Rust
libraries behind them and a documentation site.

> **The product spec lives in `docs/`.** It is the authoritative source
> of truth for the domain. Start at `docs/index.md`, then
> `docs/delivery/mvp.md`, `docs/data-model/core-entities.md`, and
> `docs/integration/architectural-decision.md`. **Do not modify `docs/`**
> as part of implementation work — treat it as read-only spec. `docs/` is
> also the source for the published documentation site (see
> [Documentation site](#documentation-site)).

The Foundry integration itself is **out of scope** for current work
unless a task says otherwise.

## Per-app agent guidance

Each app has its own AGENTS.md with technology-specific guidance and its
own quality gate. **Load the relevant file based on your working
context:**

| Working in   | Agent file            | Suggested subagent             |
|--------------|-----------------------|--------------------------------|
| `apps/web/`  | `apps/web/AGENTS.md`  | `elixir-phoenix-craftsperson`  |
| `apps/cli/`  | `apps/cli/AGENTS.md`  | `rust-craftsperson`            |
| `apps/assay/` | `apps/assay/AGENTS.md` | `rust-craftsperson`            |
| `apps/smelt/` | `apps/smelt/AGENTS.md` | `rust-craftsperson`            |
| `crates/alloy-graph/` | `crates/alloy-graph/AGENTS.md` | `rust-craftsperson` |
| `crates/alloy-workbench/` | `crates/alloy-workbench/AGENTS.md` | `rust-craftsperson` |
| `apps/web/native/` | `crates/alloy-graph/AGENTS.md` | `rust-craftsperson` |

- **`apps/web/`** — the Phoenix 1.8 / LiveView 1.1 application and its
  PostgreSQL data layer. This is where the domain model and UI live.
- **`apps/cli/`** — the `alloy` thin-client Rust CLI. It ships in
  releases and via Homebrew, and talks to the web app's `/api/v1` JSON
  API. It holds no local data.
- **`apps/assay/`** is the `assay` Rust CLI. It runs the catalogue's checks
  against a codebase and keeps the repository's `.intent/` records. It talks to
  no server.
- **`apps/smelt/`** is the `smelt` Rust CLI. It writes what a codebase decided
  about its intents as guidance for coding agents, in `AGENTS.md` and
  `.intent/guidance.md`. It talks to no server.
- **`crates/alloy-graph/`** is the intent graph: the vocabularies, the store
  built from the catalogue and a repository's `.intent/` records, and the read
  model. It also says which projects a codebase has and which intents are for
  it.
- **`crates/alloy-workbench/`** is what the command lines that work beside the
  code share: the common options, the catalogue at a commit, the settings file
  and finding an intent by name. `assay` and `smelt` use it.
- **`apps/web/native/alloy_graph_nif/`** lets the web app call that library as
  `Alloy.Graph.Native`. It copies fields and decides nothing.

**`crates/alloy-graph/` is the one place for rules about how an intent
stands.** Whether an intent is held, has drifted, has changed since it was
checked, or rests on a check that can no longer be trusted is worked out there
and nowhere else. The web app, `assay` and `smelt` show what it says. Do not
work a standing out again in Elixir, in SQL or in a command.

## Repo layout

```text
alloy/
├── apps/
│   ├── web/                # Phoenix/LiveView app (mix.exs here)
│   │   ├── lib/alloy/      # functional core: contexts, schemas, gateways
│   │   ├── lib/alloy_web/  # web shell: LiveViews, controllers, components
│   │   ├── priv/repo/      # migrations + seeds
│   │   ├── native/         # alloy_graph_nif: alloy-graph as Alloy.Graph.Native
│   │   ├── test/           # ExUnit; test/support has DataCase / ConnCase
│   │   ├── config/         # Elixir/Phoenix config
│   │   ├── assets/         # Tailwind + esbuild sources
│   │   ├── usage-rules.md  # Phoenix/Elixir framework guidance
│   │   └── AGENTS.md       # Elixir/Phoenix gate + guidance
│   ├── assay/              # Rust CLI (`assay` command): checks code, keeps .intent/
│   │   ├── src/            # checks, commands, output
│   │   ├── tests/          # the program run against a small catalogue
│   │   └── AGENTS.md       # rules of the tool
│   ├── cli/                # Rust CLI (`alloy` command)
│   │   ├── src/            # command logic (Api gateway trait) + HttpApi
│   │   ├── skills/         # embedded agent-skill files (include_str!'d)
│   │   └── AGENTS.md       # Rust gate + guidance
│   └── smelt/              # Rust CLI (`smelt` command): guidance for coding agents
│       ├── src/            # the section, the words, the files
│       ├── tests/          # the program run in temporary repositories
│       └── AGENTS.md       # rules of the tool
├── crates/
│   ├── alloy-graph/        # the intent graph library (Rust), used by the web app, assay and smelt
│   │   ├── ontology/       # knowledge, intent and observation vocabularies
│   │   ├── shapes/         # SHACL proposal; nothing loads it yet
│   │   ├── tests/fixtures/ # a small catalogue and a repository with records
│   │   └── AGENTS.md       # rules of the graph
│   └── alloy-workbench/    # what command lines that work beside the code share
│       ├── src/            # options, catalogue, session, settings, names
│       └── AGENTS.md       # what belongs there
├── docs/                   # PRODUCT SPEC (read-only) + VitePress site source
│   └── .vitepress/         # VitePress config: wikilink plugin + generated sidebar
├── .github/workflows/      # ci.yml (per-app gates + docs check), docs.yml, release.yml
├── Cargo.toml              # cargo workspace: members, version of the CLIs, lints, profiles
├── Cargo.lock              # one lock file for every Rust crate
├── package.json            # Bun-managed VitePress toolchain (docs only)
└── AGENTS.md               # this file (shared concerns + routing table)
```

## Documentation site

The `docs/` wiki is published as a **VitePress** site to **GitHub Pages**
at `https://svetzal.github.io/alloy/`. The Bun toolchain at the repo root
manages it (mirroring the epilogue-tracker docs setup).

```bash
bun install          # one-time: install VitePress + mermaid
bun run docs:dev     # local preview at http://localhost:5173/alloy/
bun run docs:build   # production build (also the CI link-check)
bun run docs:preview # serve the built site
```

Conventions for `docs/` content:

- **Wikilinks.** Pages link with `[[slug]]` or `[[slug|Display text]]`,
  where `slug` is a **globally-unique filename** (no extension, no path).
  A custom markdown-it plugin in `docs/.vitepress/config.ts` resolves
  these at build time; un-piped links render the target's frontmatter
  `title`. Wikilinks inside backticks stay literal.
- **Frontmatter.** Each page has `title`, `summary`, `layer`
  (`home` | `section` | `leaf`), `parent`, and `tags`. The **sidebar is
  generated** from the folder structure and the one `layer: section`
  overview per folder — no hand-maintained nav lists.
- **Dead links fail the build** (`ignoreDeadLinks: false`), so a broken
  `[[wikilink]]` breaks CI. Adding a page is enough for it to appear.

`docs.yml` builds and deploys on push to `main` (paths `docs/**`); `ci.yml`
also builds the site on PRs as a link-check. ExDoc (`mix docs` in
`apps/web/`) remains the generator for **code/API** reference — separate
concern from this prose site.

## CI

`.github/workflows/ci.yml` runs three independent jobs on every push and
PR to `main`:

- **Elixir quality gate** (`working-directory: apps/web`) — the full
  `mix quality` gate against a Postgres service, with cached deps/PLT and a
  Rust toolchain to compile `native/`,
  plus `deps.audit`, `hex.audit`, and `dialyzer`.
- **Rust quality gate** (the whole cargo workspace, at the repo root):
  `cargo fmt --all --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`,
  and `cargo doc --workspace --no-deps` with warnings as errors.
- **Docs build (link check)** — `bun run docs:build` at the repo root.

`.hone-gates.json` at the root lists the same gates, with `cargo audit` and
`intents`. Run all of them before you push. The nightly maintenance run uses that
file. `intents` runs this repository's own `assay` on its code, and fails when an
adopted intent is not held. It needs `ALLOY_CATALOGUE_DIR` (see
`apps/assay/README.md`).

`.github/workflows/docs.yml` deploys the docs site to GitHub Pages.
`.github/workflows/release.yml` is tag-triggered (`v*`): it verifies the
tag matches the workspace version in the root `Cargo.toml`, cross-compiles
`alloy`, `assay` and `smelt` for macOS (arm64/x64), Linux x64, and Windows x64, attaches
them (all in one archive for each Unix platform) plus a `SHA256SUMS.txt` to a GitHub Release, mirrors them to
`s3://alloy-releases/`, and updates `Formula/alloy.rb` in the shared
`svetzal/homebrew-tap` (needs `HOMEBREW_TAP_TOKEN` and `AWS_ACCESS_KEY_ID` /
`AWS_SECRET_ACCESS_KEY` secrets; the tap update is skipped for pre-release
tags).

## How we build (engineering philosophy)

The apps share the same spine:

- **Functional core, imperative shell.** Pure business logic has no side
  effects; I/O — DB, HTTP, the filesystem, the eventual Foundry boundary
  — is pushed to thin **gateway** modules behind behaviours/traits.
- **Gateways, not mocked internals.** Only mock gateway boundaries; never
  mock library internals. Don't write tests for thin gateways with no
  logic — move any logic into the core and test it there.
- **Tests are the spec.** Prefer writing the failing test first. Test
  behaviour, not implementation.

Per-language specifics (commands, quality gates, conventions) live in each
app's `AGENTS.md`.

## Version control (trunk-based)

- Work happens on **`main`**. No long-lived feature branches, no PRs as
  gates. Integration is the commit.
- Commit scoped, working changes at logical stopping points. Stage
  **specific paths** (`git add <files>`) — never `git add -A`/`git add .`.
- `docs/` **is** versioned (it is the spec and the published site); just
  don't bundle unrelated changes into a docs commit, and don't rewrite
  spec content as a side effect of implementation work.
- End every commit message with:

  ```text
  Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
  ```

<!-- smelt:start Generated by smelt. Do not edit this section. To write it again, run: smelt write --apply -->
## Engineering intents

This codebase has adopted these intents. Keep to them in every change.

- Keep Ecto queries in contexts. Place all Ecto queries in the appropriate application context and call contexts from LiveViews.
- Prevent unbounded atom creation. Never call String.to_atom/1 on user input; keep values as strings or map against an allowlist of existing atoms.
- Prevent untrusted code evaluation. Never pass untrusted input to Code.eval_string, EEx.eval_string, or equivalent evaluation APIs.
- Protect system-owned fields from casting. Exclude programmatically assigned fields from cast and set them explicitly from trusted structs or scope.
- Put gateway traits at effect boundaries. Wrap third-party effects in gateway traits and keep concrete gateway structs thin.
- Compile public documentation as a quality gate. Run cargo doc --no-deps as an independent documentation build gate.
- Centralize a curated lint policy. Declare lint policy in Cargo.toml through lints and workspace.lints and curate groups instead of enabling clippy::restriction wholesale.
- Use Result for recoverable library failures. Return Result<T, E> for recoverable failures and do not stop the process for them outside tests. Where the code cannot fail, write expect or unreachable with a message that states why, such as "non-empty, checked above".
- Cover edge cases and failure paths. Identify meaningful boundaries and failure modes and specify their observable outcomes with focused tests. Where behavior depends on state, cover the transitions between states too.
- Prefer fakes and mock only boundaries. Prefer in-memory fakes; when mocking is necessary, mock only gateway traits after wrapping third-party crates.
- Synchronize process tests with observable signals. Use monitors and DOWN assertions for termination and :sys.get_state/1 as a message-processing synchronization barrier.
- Test observable behavior, not implementation. Drive the system through public or domain boundaries and assert outcomes visible to its consumers.
- Use purpose-specific Rust test layers. Use inline unit tests for pure logic, tests/*.rs for wiring and cross-module behavior, and doctests for compilable examples.

Decided against, so do not bring in: Use structured tracing for observability.

Before you design or review a change that one of these touches, read `.intent/guidance.md`. It has the reasons, the costs and how each intent is judged.
<!-- smelt:end -->
