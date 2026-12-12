# AGENTS.md: `apps/assay/`

`assay` is the command line that checks code against the catalogue's intents and
keeps a repository's `.intent/` records. `README.md` is its reference: commands,
settings, exit codes and JSON. Keep it true when you change any of them.

**Suggested subagent:** `rust-craftsperson`.

## What belongs here

- **How an intent stands is not decided here.** `crates/alloy-graph/` decides it.
  `assay` asks the library and prints the answer. `Group` in
  `src/commands/check.rs` only puts what was found beside what was decided, to
  order a report.
- **Records are written only through the library.** What checks found goes
  through `domain::check::draft`, decisions through `domain::commands`, and every
  write through `GraphStore::commit`.
- Running programs, the cache, settings and arguments stay here, out of the
  library.
- Recognizing ecosystems is here (`src/ecosystems.rs`) because only `assay`
  needs it, and because it reads the code that is checked, which the library
  never does. Move it to a library when a second tool needs it.

## Layout

| Path | What it holds |
| --- | --- |
| `src/cli.rs` | Commands, options and help |
| `src/catalogue.rs` | Which catalogue is read, and the copy of its commit in the cache |
| `src/session.rs` | A codebase and a catalogue read together, and edits to the records |
| `src/checks.rs` | Which checks run, and what their answers mean |
| `src/process.rs` | One program, its time limit and its output |
| `src/ecosystems.rs`, `src/settings.rs`, `src/names.rs` | `ecosystems.toml`, `assay.toml` and finding an intent by name |
| `src/commands/` | One module for each command, or for a few of one kind |
| `src/json.rs`, `src/words.rs` | What every command prints |
| `tests/cli.rs` | What the program does, run as a person runs it |
| `tests/fixtures/catalogue/` | A catalogue whose checks are shell scripts |

## Rules

- **Plan by default.** A command that writes shows its plan and the files, and
  writes only with `--apply`.
- **Standard output carries the answer, standard error carries notices.**
- **An error says what to do next.**
- **Other tools rely on these:** the JSON (`VERSION` in `src/json.rs`), the exit
  codes, `assay.toml`, and the protocol for running a check, which the
  catalogue's `checks/README.md` describes. Add to them. When one must break,
  raise the version or keep the old form working.
- **Never write to the catalogue.** Read it with `alloy_graph::git::read`, which
  takes no locks and ignores what a git hook sets.
- **Never stop a program through the `kill` command.** Use the process group in
  `src/process.rs`. Some versions of that command read a negative number as an
  option, and one such mistake ended every process of a user.
- **Record nothing that names a person's computer.** What a check says goes
  through `without_places`.
- Tests do not depend on how long something takes.

## Quality gate

Run it at the root of the repository:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo audit
```

The version is in the root `Cargo.toml`, shared with `alloy`.
