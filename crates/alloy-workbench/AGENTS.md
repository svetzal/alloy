# AGENTS.md: what the command lines share (`crates/alloy-workbench/`)

A library for the command lines that work beside the code: they read a codebase
and a checkout of the catalogue on one computer, and talk to no server. `assay`
and `smelt` use it. The `alloy` command line talks to the web app, so it does not.

**Suggested subagent:** `rust-craftsperson`.

## Layout

| Path | What it holds |
| --- | --- |
| `src/common.rs` | The options that name the codebase and the catalogue, and `--json` |
| `src/catalogue.rs` | Which catalogue is read, and the copy of its commit in the cache |
| `src/session.rs` | A codebase and a catalogue read together, and edits to the records |
| `src/settings.rs` | The check tables of `assay.toml` |
| `src/answer.rs` | How an answer, its notices and its exit code leave the program |
| `src/names.rs` | Finding an intent by what a person typed |

## Rules

- **Put a thing here when a second command line needs it.** What one command
  does, and the words it prints, stay with that command line. So do running checks
  and the shape of its JSON.
- **Decide nothing about intents here.** How an intent stands, which ecosystems
  a codebase has and which intents are for it are rules of
  `crates/alloy-graph/`, because the web app needs the same answers.
- **Never write to the catalogue.** Read it with `alloy_graph::git::read`, which
  takes no locks and ignores what a git hook sets.
- The options, `assay.toml` and the folder in the cache are relied on by people
  and by `apps/assay/README.md` and `apps/smelt/README.md`, which describe them. Add to them, and do not
  rename them.
- **An error says what to do next.**
- What this library does is tested by running a command line
  (`apps/assay/tests/cli.rs`, `apps/smelt/tests/cli.rs`). Unit tests in `src/` do not touch the file
  system or the clock.

## Quality gate

The gate is that of the whole workspace, in `crates/alloy-graph/AGENTS.md`.
