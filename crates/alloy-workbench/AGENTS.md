# AGENTS.md: what the front ends share (`crates/alloy-workbench/`)

A library for the front ends that work beside the code: they read a checkout of the
catalogue, and mostly a codebase, on one computer, and talk to no server. The
command lines `assay` and `smelt` use it, and so does the desktop app.

**Suggested subagent:** `rust-craftsperson`.

## Layout

| Path | What it holds |
| --- | --- |
| `src/common.rs` | The options that name the codebase and the catalogue (`Places`), the folders that they lead to (`Folders`), and those of the command lines with `--json` (`Common`) |
| `src/catalogue.rs` | Which catalogue is read, and the copy of its commit in the cache |
| `src/session.rs` | A catalogue read with a codebase or alone, where a reading looked (`Reading`), and edits to the files of both |
| `src/author.rs` | Who is deciding |
| `src/settings.rs` | The check tables of `assay.toml` |
| `src/answer.rs` | How an answer, its notices and its exit code leave the program |
| `src/names.rs` | Finding an intent by what a person typed |

## Rules

- **Put a thing here when a second front end needs it.** What one command or page
  does, and the words it shows, stay with that front end. So do running checks and
  the shape of the JSON.
- **Keep one path for opening and one for saving.** `Session::read` reads, and
  `Session::save` saves. A codebase is optional, because the desktop app shows a
  catalogue alone. `Session::root` is the one way to the codebase, and refuses when
  there is none.
- **Decide nothing about intents here.** How an intent stands, which projects
  a codebase has and which intents are for it are rules of
  `crates/alloy-graph/`, so that every tool gives the same answers.
- **Write to the catalogue only by saving an edit, and only to its working files.**
  `Session::save` is the one way. It hands the edit to `GraphStore::commit`, which
  writes records of intents, at the root or in a pack, and files below `claims/`, and nothing else. A catalogue read at a commit is a
  copy in the cache, and a save that would change it is refused: whether a catalogue
  is its working files is `Catalogue::is_working_files`. Never write its
  `ecosystems.toml`, a `pack.toml` or its checks, and never run a git command that writes there. Read
  its git with `alloy_graph::git::read`, which takes no locks and ignores what a git
  hook sets.
- **A front end gives `alloy-graph` the files on disk**, `alloy_graph::files::DiskFiles`.
  `Session` does it for a store. A front end that calls a function of the library itself
  passes it there.
- The options, `assay.toml` and the folder in the cache are relied on by people
  and by `apps/assay/README.md` and `apps/smelt/README.md`, which describe them. Add to them, and do not
  rename them.
- **An error says what to do next.**
- What this library does is tested through a front end
  (`apps/assay/tests/cli.rs`, `apps/smelt/tests/cli.rs`,
  `apps/desktop/tests/window.rs`). Unit tests in `src/` do not touch the file
  system or the clock.

## Quality gate

The gate is that of the whole workspace, in `crates/alloy-graph/AGENTS.md`.
