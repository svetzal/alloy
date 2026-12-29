# AGENTS.md — Working in the Alloy repository

Alloy is a product for capturing and refining **engineering intent**. It
sits above the Rust "Foundry" execution engine and integrates with it
through versioned artifacts. This is a **monorepo** with two command-line tools,
a desktop app, the two Rust libraries behind them and a book. There
is no server, no database and no web app: Stacey Vetzal retired them on
2026-12-12.

> **The product spec lives in `book/src/spec/`.** It is the authoritative source
> of truth for the domain. Start at `index.md` there, then
> `delivery/mvp.md`, `data-model/core-entities.md`, and
> `integration/architectural-decision.md`. **Do not modify the spec**
> as part of implementation work. The user guide and the reference beside it are
> different: they change with the behavior (see [The book](#the-book)).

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
`crates/alloy-graph/`, by the rules in `book/src/design/files.md`.

## Repo layout

```text
alloy/
├── apps/
│   ├── assay/              # Rust CLI (`assay` command): checks code, keeps .intent/
│   │   ├── src/            # checks, commands, output
│   │   ├── tests/          # each command run in memory, and the program every night
│   │   └── AGENTS.md       # rules of the tool
│   ├── smelt/              # Rust CLI (`smelt` command): guidance for coding agents
│   │   ├── src/            # the section, the words, the files
│   │   ├── tests/          # each command run in memory, and the program every night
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
├── book/                   # mdBook, published to GitHub Pages
│   └── src/                # user guide, reference, design/, and spec/: PRODUCT SPEC (read-only)
├── .github/workflows/      # ci.yml (Rust gate + book check), integration.yml, docs.yml, release.yml
├── Cargo.toml              # cargo workspace: members, version of the apps, lints, profiles
├── deny.toml               # policy for the dependencies: licenses, advisories, versions
├── Cargo.lock              # one lock file for every Rust crate
├── lychee.toml             # how the links of the built book are checked
└── AGENTS.md               # this file (shared concerns + routing table)
```

## The book

`book/` is an **mdBook**, published to **GitHub Pages** at `https://vetzal.ca/alloy/`. It
is the only documentation for users, and it holds the design rules and the product spec.

| Folder in `book/src/` | What it holds | When it changes |
| --- | --- | --- |
| `getting-started/`, `guide/` | How to do a thing, and why, for a person who uses Alloy | With the behavior it describes, in the same commit |
| `reference/` | Commands, options, exit codes, settings and JSON | The same |
| `design/` | The rules that Alloy keeps: what its files mean, how an intent stands, what was decided | The same |
| `spec/` | The product spec | Only when the task is to change the spec |

```bash
brew install mdbook lychee   # one time
mdbook serve book            # local preview
mdbook build book && lychee --config lychee.toml 'book/book/**/*.html'   # the gate
```

- What the product does belongs in the book, and how to work on the code in an `AGENTS.md`.
  Point from one to the other, and do not write a rule in both.
- `SUMMARY.md` lists every page. A page that it does not name is not built, and one that it
  names and that is not there stops the build.
- Link to a page by its relative path, such as `[MVP](../delivery/mvp.md)`. mdBook does not
  look at links, so `lychee` does, with the headings that they point to.
- Pages have no frontmatter. mdBook would show it.

`docs.yml` builds and deploys the book on push to `main`, and `ci.yml` checks it.

## CI

The gates are listed in `.hone-gates.json` at the root. The nightly maintenance run uses
that file. Run all of them, at the root, before you push:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
cargo audit
cargo deny check
cargo llvm-cov --workspace --fail-under-lines 90
mdbook build book && lychee --config lychee.toml 'book/book/**/*.html'
cargo run --quiet -p assay -- check
```

- `brew install cargo-audit cargo-deny cargo-llvm-cov mdbook lychee` installs what they need.
- `cargo deny check` reads `deny.toml`: the licenses that a dependency can have, the
  advisories that are let through, and where two versions of one crate are allowed. Give
  the reason beside each exception.
- The 90% is a floor that shows when a change comes without tests. It is not a goal.
- The last one runs this repository's own `assay` on its code, and fails when an adopted
  intent that was held is broken now. It needs `ALLOY_CATALOGUE_DIR` (see
  `book/src/getting-started/installation.md`).

`.github/workflows/ci.yml` runs all but the last on every push and PR to `main`. It also
runs the tests on the oldest Rust that Alloy builds with, which is `rust-version` in the
root `Cargo.toml`. That is the current stable Rust: raise it when a new one comes out.

`.github/workflows/integration.yml` runs the tests marked `#[ignore = "integration: .."]`
every night and before a release. They need a real process, git, disk or network, so the
gates leave them out. Correct a failure there before other work. It leaves out the screens
of the desktop app, which need a GPU and a person to look at them. To start it by hand:
`gh workflow run integration.yml`.

`.github/workflows/docs.yml` deploys the book to GitHub Pages.
`.github/workflows/release.yml` is tag-triggered (`v*`): it verifies the
tag matches the workspace version in the root `Cargo.toml`, runs the integration tests, cross-compiles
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
- Commit a change to the user guide or the reference together with the behavior it
  describes. Commit a change to the spec on its own, and don't rewrite
  spec content as a side effect of implementation work.

<!-- smelt:start Generated by smelt. Do not edit this section. To write it again, run: smelt write --apply -->
## Engineering intents

This codebase has adopted these intents. Keep to them in every change. The list has only their names. What each one asks is in `.intent/guidance.md`.

### Architecture

- Change established contracts deliberately
- Enforce security controls at trust boundaries
- Isolate the functional core from effects
- Keep gateways free of business logic
- Put gateway traits at effect boundaries
- Validate untrusted input at boundaries

### Collaboration

- Clarify ambiguous intent before implementation
- Escalate high-impact invariant changes
- Make review feedback actionable
- Review with psychological safety

### Delivery

- Assemble guidance from authoritative sources
- Build on the current stable Rust
- Cache Rust CI dependencies and build artifacts
- Deliver in vertical slices
- Deliver small independent increments
- Inspect project invariants before substantive change
- Keep product intent out of agent instructions
- Keep unfinished work behind a release toggle
- Load task-specific guidance on demand
- Make build configuration explicit
- Match context binding to change rate
- Move to a new Rust edition deliberately
- Work directly on the main line
- Write descriptive commit messages

### Dependencies

- Audit dependency vulnerabilities and policy
- Centralize dependency versions across workspaces
- Minimize dependency surface
- Use dependency resolution appropriate to the artifact

### Design

- Answer an unknown with an experiment you throw away
- Apply simple design priorities in order
- Avoid introducing async-std
- Avoid speculative capability
- Delay abstraction until evidence justifies it
- Encapsulate unsafe code behind safe APIs
- Exhaust safe alternatives before using unsafe
- Follow Rust 2024 unsafe syntax rules
- Instrument meaningful operation boundaries
- Keep code units cohesive
- Make invalid states explicit
- Place code where readers will look for it
- Prefer composition over inheritance
- Prefer immutable values
- Prefer simple ownership flows
- Single-source each decision

### Documentation

- Compile public documentation as a quality gate
- Document every unsafe contract at the call site
- Document FFI memory and concurrency assumptions
- Keep mdBook documentation aligned with implementation
- Let names and types carry the contract

### Performance

- Benchmark performance-sensitive code

### Quality

- Centralize a curated lint policy
- Detect memory and race faults with sanitizers
- Detect undefined behavior with Miri
- Enforce zero curated warnings in CI
- Keep the main line green
- Match specialized validation to high-risk code
- Prevent formatting-edition churn
- Run a complete default Rust quality gate
- Run doctests alongside cargo nextest
- Treat compiler diagnostics as design feedback
- Verify before declaring completion

### Refactoring

- Preserve feature-flag and default-feature semantics
- Preserve public API and SemVer promises

### Reliability

- Aggregate errors only at application boundaries
- Bound concurrent work and apply backpressure
- Keep blocking work out of async tasks
- Manage resource lifetimes explicitly
- Move data to the task that owns it
- Preserve the project's async runtime
- Protect persistent data integrity
- Use Result for recoverable failures
- Use structured tracing for observability

### Testing

- Do not unit-test logicless gateways
- Fuzz adversarial input surfaces
- Make tests readable behavioral specifications
- Prefer fakes and mock only boundaries
- Prioritize coverage of critical business paths
- Test observable behavior, not implementation
- Use purpose-specific Rust test layers
- Use tarpaulin only when project or environment requires it
- Verify shared boundary contracts on both sides

Decided against, so do not bring in: Record dependency audit provenance for high assurance.

A name does not say enough to act on. Before you design, make or review a change, pick the intents above that it touches, find each one in `.intent/guidance.md` by its name, and read that part. Some apply to every change, whatever it touches, such as those about checks to run and about finishing the work. Read those parts too. Each part has what to do, the reasons, the costs and how the intent is judged.

Before you look for something to improve, run `assay status`. It lists the adopted intents that the code does not hold, and where. Those come first, before anything that you find yourself. When you have corrected one, run `assay check` with its key and `--apply`, and commit the records that it writes together with your change.
<!-- smelt:end -->
