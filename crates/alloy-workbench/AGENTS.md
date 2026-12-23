# AGENTS.md: what the front ends share (`crates/alloy-workbench/`)

A library for the front ends that work beside the code: they read a checkout of the
catalogue, and mostly a codebase, on one computer, and talk to no server. The
command lines `assay` and `smelt` use it, and so does the desktop app.

**Suggested subagent:** `rust-craftsperson`.

## Layout

| Path | What it holds |
| --- | --- |
| `src/common.rs` | The options that name the codebase and the catalogue (`Places`), the folders that they lead to (`Folders`), and those of the command lines with `--json` (`Common`) |
| `src/computer.rs` | What a front end takes from the computer it runs on, behind one gateway (`Computer`): files, the current folder, git, the copy of a commit, the clock |
| `src/computer/this.rs` | The real one (`ThisComputer`), with `cache.rs` for the copies on disk and `listing.rs` for what git printed about a commit |
| `src/computer/memory.rs` | One in memory (`MemoryComputer`), for tests and examples |
| `src/catalogue.rs` | Which catalogue is read, and whether changes to it were left out |
| `src/session.rs` | A catalogue read with a codebase or alone, where a reading looked (`Reading`), and edits to the files of both |
| `src/author.rs` | Who is deciding |
| `src/settings.rs` | The check tables of `assay.toml` |
| `src/answer.rs` | How an answer, its notices and its exit code leave the program (`Printed` is what they come to, and `finish` prints it) |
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
  its git through `Computer`. `ThisComputer` uses `alloy_graph::git::read`, which takes
  no locks and ignores what a git hook sets.
- **Whoever opens a session says which computer it means.** `main` makes the
  `ThisComputer` and passes it on. There is no default that a caller does not see.
  `Session` gives the files, the revisions and the clock of its computer to
  `alloy-graph`. A front end that calls a function of that library itself passes
  `Computer::files`.
- **A computer decides nothing.** Its methods answer one question each. Which error to
  give, and what an answer means, is in `catalogue.rs`, `common.rs` and `session.rs`, so
  that it is the same on both computers. What is read from the output of git is a pure
  function in `computer/listing.rs`.
- Three things do not go through the gateway yet, because only `assay` and the desktop app
  use them: the name in `author`, the home folder in `Folder`, and the empty catalogue in
  a temporary folder that `records_alone` makes.
- The options, `assay.toml` and the folder in the cache are relied on by people
  and by `apps/assay/README.md` and `apps/smelt/README.md`, which describe them. Add to them, and do not
  rename them.
- **An error says what to do next.**
- What this library does is tested through a front end
  (`apps/assay/tests/cli.rs`, `apps/smelt/tests/cli.rs`,
  `apps/desktop/tests/window.rs`), apart from `Computer` (`tests/computer.rs`) and
  opening a catalogue (`tests/catalogue.rs`).
- **No test that runs by default does I/O.** Use `MemoryComputer`: put files in it, commit
  a folder, go to a folder. When `Computer` gets a new method or behaviour, add a case to
  `tests/computer.rs`. Each case there runs in memory in every build, and with git and a
  disk when somebody asks for it.
- A test that needs git, a process or the disk is marked
  `#[ignore = "integration: <what it needs>"]`, and what it decides is also tested without
  I/O. The gates do not run these. Run them after a change to `src/computer/`, or to
  `files/` or `git.rs` in `crates/alloy-graph/`:

  ```bash
  cargo test -p alloy-workbench --tests -- --ignored
  ```

## Quality gate

The gate is that of the whole workspace, in `crates/alloy-graph/AGENTS.md`.
