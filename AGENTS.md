# AGENTS.md — Working in the Alloy repository

Alloy is a product for capturing and refining **engineering intent**. It
sits above the Rust "Foundry" execution engine and integrates with it
through versioned artifacts. This is a **monorepo** with two command-line tools,
a desktop app, the two Rust libraries behind them and a documentation site. There
is no server, no database and no web app: Stacey Vetzal retired them on
2026-12-12.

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
| `apps/assay/` | `apps/assay/AGENTS.md` | `rust-craftsperson`            |
| `apps/smelt/` | `apps/smelt/AGENTS.md` | `rust-craftsperson`            |
| `apps/desktop/` | `apps/desktop/AGENTS.md` | `rust-craftsperson`        |
| `crates/alloy-graph/` | `crates/alloy-graph/AGENTS.md` | `rust-craftsperson` |
| `crates/alloy-workbench/` | `crates/alloy-workbench/AGENTS.md` | `rust-craftsperson` |

- **`apps/assay/`** is the `assay` Rust CLI. It runs the catalogue's checks
  against a codebase and keeps the repository's `.intent/` records. It talks to
  no server.
- **`apps/smelt/`** is the `smelt` Rust CLI. It writes what a codebase decided
  about its intents as guidance for coding agents, in `AGENTS.md` and
  `.intent/guidance.md`. It talks to no server.
- **`apps/desktop/`** is the `alloy-desktop` window. It shows the catalogue and how
  its intents stand in a codebase. It edits the catalogue's files, and records what
  the codebase decides. It talks to no server.
- **`crates/alloy-graph/`** is the intent graph: the vocabularies, the store
  built from the catalogue and a repository's `.intent/` records, and the read
  model. It also says which projects a codebase has and which intents are for
  it, and reads the catalogue's language packs, which say how each language checks the
  general intents.
- **`crates/alloy-workbench/`** is what the front ends that work beside the code
  share: the options that name a catalogue and a codebase, opening both, saving
  edits to the files of both, who is deciding, the settings file and finding an intent
  by name. It also has the gateway to the computer that they run on, with one in memory
  for tests. `assay`, `smelt` and `alloy-desktop` use it.

**The command lines and the desktop app are front ends to the same library
layer.** No front end holds a rule, opens the catalogue, reads git or records
something in a way of its own when another needs it too. Stacey Vetzal decided
this on 2026-12-12.

**`crates/alloy-graph/` is the one place for rules about how an intent
stands.** Whether an intent is held, has drifted, has changed since it was
checked, or rests on a check that can no longer be trusted is worked out there
and nowhere else. `assay`, `smelt` and the desktop app show what it says. Do not
work a standing out again in a command or on a page.

**Edits go to files in git, and a person commits them.** An edit to a shared intent
changes its TOML file in the catalogue. A decision of a codebase goes to its
`.intent/` records. Those files are the master copies and git is their history: Alloy
keeps no journal of its own, and no program here runs a git command that writes.
Stacey Vetzal decided this on 2026-12-12. Edits to both are written in
`crates/alloy-graph/`, and its `AGENTS.md` has the rules.

## Repo layout

```text
alloy/
├── apps/
│   ├── assay/              # Rust CLI (`assay` command): checks code, keeps .intent/
│   │   ├── src/            # checks, commands, output
│   │   ├── tests/          # each command run in memory, and the program on purpose
│   │   └── AGENTS.md       # rules of the tool
│   ├── smelt/              # Rust CLI (`smelt` command): guidance for coding agents
│   │   ├── src/            # the section, the words, the files
│   │   ├── tests/          # each command run in memory, and the program on purpose
│   │   └── AGENTS.md       # rules of the tool
│   └── desktop/            # desktop app (`alloy-desktop`), in egui
│       ├── assets/         # the typeface and its licence
│       ├── src/            # the app, its pages, the worker that reads and saves
│       ├── tests/          # the window used as a person uses it, and its screens
│       └── AGENTS.md       # rules of the app
├── crates/
│   ├── alloy-graph/        # the intent graph library (Rust), used by every app
│   │   ├── ontology/       # knowledge, intent and observation vocabularies
│   │   ├── shapes/         # SHACL proposal; nothing loads it yet
│   │   ├── tests/fixtures/ # a small catalogue and a repository with records
│   │   └── AGENTS.md       # rules of the graph
│   └── alloy-workbench/    # what the front ends that work beside the code share
│       ├── src/            # options, computer, catalogue, session, author, settings, names
│       ├── tests/          # both computers, and opening a catalogue
│       └── AGENTS.md       # what belongs there
├── docs/                   # PRODUCT SPEC (read-only) + VitePress site source
│   └── .vitepress/         # VitePress config: wikilink plugin + generated sidebar
├── .github/workflows/      # ci.yml (Rust gate + docs check), docs.yml, release.yml
├── Cargo.toml              # cargo workspace: members, version of the apps, lints, profiles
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
also builds the site on PRs as a link-check.

## CI

`.github/workflows/ci.yml` runs two independent jobs on every push and
PR to `main`:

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
`assay` and `smelt` for macOS (arm64/x64), Linux x64, and Windows x64, attaches
them (both in one archive for each Unix platform) plus a `SHA256SUMS.txt` to a GitHub Release, mirrors them to
`s3://alloy-releases/`, and updates `Formula/alloy.rb` in the shared
`svetzal/homebrew-tap` (needs `HOMEBREW_TAP_TOKEN` and `AWS_ACCESS_KEY_ID` /
`AWS_SECRET_ACCESS_KEY` secrets; the tap update is skipped for pre-release
tags). It does not ship the desktop app, which people install from a checkout.

## How we build (engineering philosophy)

The apps share the same spine:

- **Functional core, imperative shell.** Pure business logic has no side
  effects; I/O — the filesystem, git, processes, the eventual Foundry boundary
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

<!-- smelt:start Generated by smelt. Do not edit this section. To write it again, run: smelt write --apply -->
## Engineering intents

This codebase has adopted these intents. Keep to them in every change.

- Put gateway traits at effect boundaries. Wrap third-party effects in gateway traits and keep concrete gateway structs thin.
- Keep product intent out of agent instructions. Use AGENTS.md for instructions about how to work in the repository—workflow, quality gates, safety constraints, conventions, and navigation—not for what the product does or should become. Keep product behavior, contracts, roadmap, and architecture in product-owned documents and executable specifications, with pointers from agent guidance when discovery help is needed.
- Load task-specific guidance on demand. Put reusable task-triggered procedures in skills, keep tool contracts with their tool descriptions, place supporting detail in skill references, and let AGENTS.md contain only durable repository-wide rules plus concise routing cues.
- Match context binding to change rate. Bind stable, broadly applicable constraints most strongly; activate reusable task-specific procedures only when relevant; keep evolving product material in authoritative referenced artifacts; and supply ephemeral intent in the current task. The faster material changes, the more loosely and selectively it should be bound to agent context.
- Preserve the minimum supported Rust version. Detect package.rust-version, preserve it during ordinary work, recommend declaring it when absent, and require authorization before raising it.
- Audit dependency vulnerabilities and policy. Run cargo audit and cargo deny check as the minimum dependency-security and policy baseline.
- Centralize dependency versions across workspaces. Declare versions in workspace.dependencies and have members opt in with dep.workspace = true.
- Keep code units cohesive. Give each code unit one cohesive responsibility and split it when its reasons to change diverge. Take a function much past twenty lines, or a boolean parameter that switches behavior, as a prompt to look for a split.
- Compile public documentation as a quality gate. Run cargo doc --no-deps as an independent documentation build gate.
- Centralize a curated lint policy. Declare lint policy in Cargo.toml through lints and workspace.lints and curate groups instead of enabling clippy::restriction wholesale.
- Run a complete default Rust quality gate. Default to cargo fmt --check, Clippy with denied warnings, cargo test, cargo doc, cargo llvm-cov, cargo audit, and cargo deny check.
- Aggregate errors only at application boundaries. Preserve context through core layers and aggregate errors only at an application or process boundary.
- Use Result for recoverable library failures. Return Result<T, E> for recoverable failures and do not stop the process for them outside tests. Where the code cannot fail, write expect or unreachable with a message that states why, such as "non-empty, checked above".
- Cover edge cases and failure paths. Identify meaningful boundaries and failure modes and specify their observable outcomes with focused tests. Where behavior depends on state, cover the transitions between states too.
- Prefer fakes and mock only boundaries. Prefer in-memory fakes; when mocking is necessary, mock only gateway traits after wrapping third-party crates.
- Prioritize coverage of critical business paths. Use LLVM-based coverage, target high coverage of business logic, and justify uncovered critical paths.
- Test observable behavior, not implementation. Drive the system through public or domain boundaries and assert outcomes visible to its consumers.
- Use purpose-specific Rust test layers. Use inline unit tests for pure logic, tests/*.rs for wiring and cross-module behavior, and a doctest on every public function of a library to show how to call it. Mark an example no_run where it would do I/O. No test that cargo test runs by default does I/O, in src or in tests/. A test that needs a real tool, process or file system is in tests/*.rs, carries #[ignore = "integration: <what it needs>"], and runs on purpose with cargo test -- --ignored, never in the gates.

Decided against, so do not bring in: Use structured tracing for observability.

Before you design or review a change that one of these touches, read `.intent/guidance.md`. It has the reasons, the costs and how each intent is judged.
<!-- smelt:end -->
