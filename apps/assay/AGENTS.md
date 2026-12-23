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
- Running checks, the commands, and what they print stay here. What another
  front end needs too is in `crates/alloy-workbench/`: the
  common options, the catalogue and its cache, `assay.toml`, finding an intent
  by name, and how an answer leaves the program.
- Which projects and ecosystems a codebase has, and which intents are for it, is for
  `crates/alloy-graph/` to say, because `smelt` needs the same answer.
- Which intents `adopt --all` takes is `DomainModel::undecided`. The command only shows
  them and records the decision.
- What makes a catalogue sound is for `alloy_graph::catalogue` to say. `validate`
  finds the catalogue and prints. It reads the files on disk when no commit is
  named, unlike every other command, because an editor asks before the commit.
- **A check is a program of the catalogue, or rules of a linter.** The library says
  which. `src/lint.rs` answers the second kind from the settings of the codebase. It
  never runs a linter and never builds the code.
- **The exit code is decided here**, from the verdicts of the run. A check that
  found no fault gave a verdict. One that failed did not. The records hold both
  as "could not tell", so only the run itself can tell them apart.

## Layout

| Path | What it holds |
| --- | --- |
| `src/cli.rs` | Commands, options and help |
| `src/checks.rs` | Which checks run, and what their answers mean |
| `src/lint.rs` | Reads the files with the settings of a linter, and hands their texts on |
| `src/lint/biome.rs` | What the settings of Biome and the scripts of a `package.json` say about a rule, from texts alone |
| `src/lint/clippy.rs` | The same for the settings of Clippy |
| `src/lint/credo.rs` | The same for Credo, whose settings are Elixir code that is parsed and never run |
| `src/process.rs` | One program, its time limit and its output |
| `src/commands/` | One module for each command, or for a few of one kind |
| `src/commands/check/text.rs` | What `assay check` says to a person, from plain data |
| `src/json.rs`, `src/words.rs` | What every command prints |
| `tests/cli.rs` | What the program does, run as a person runs it |
| `tests/validate.rs` | What `assay validate` finds, in temporary catalogues |
| `tests/fixtures/catalogue/` | A catalogue whose checks are shell scripts |

## Rules

- **Plan by default.** A command that writes shows its plan and the files, and
  writes only with `--apply`.
- **Standard output carries the answer, standard error carries notices.**
- **An error says what to do next.**
- **Never say "held" when a check only found no fault.** Say that nothing was found
  wrong, and keep a check that gave no verdict apart from both.
- **Settings never show that the code holds an intent.** A lint check finds a fault
  or no fault. It never says "held".
- **A rule counts as on only when a file names it.** Which rules a group of Clippy
  holds, and which checks Credo has on by default, change with their versions. A group
  is not read, so a rule that only a group sets is a fault. A check that is left to the
  defaults of Credo, or to a preset or a group of Biome, is not a fault, and a person is
  asked to name it.
- **What would need code to run gives no verdict.** `.credo.exs` is Elixir. Read only
  what is written out in full, with the parser, and say which line cannot be read.
- **Another linter is one module in `src/lint/` and one arm in `Linters::look`.** The
  module decides on texts. Which files there are comes from
  `alloy_graph::ecosystems::files_named`, and never from a walk of its own.
- **What a check leaves for a person to judge is shown and not recorded.** It stays in
  `Found` in `src/checks.rs`, beside the report that the library records. Recording it
  needs new vocabulary, which Stacey Vetzal has to approve.
- **Other tools rely on these:** the JSON (`VERSION` in `src/json.rs`), the exit
  codes, `assay.toml`, and the protocol for running a check, which the
  catalogue's `checks/README.md` describes. Add to them. When one must break,
  raise the version or keep the old form working.
- **No command writes to the catalogue today.** One that does has to save an edit
  with `Session::save`, as the desktop app does, and hold no rule of its own. Read the
  catalogue's git through the `Computer` that `main` passes on. It takes no locks and
  ignores what a git hook sets.
- **Never stop a program through the `kill` command.** Use the process group in
  `src/process.rs`. Some versions of that command read a negative number as an
  option, and one such mistake ended every process of a user.
- **Give every place from the root of the codebase.** A check names places from the
  folder it was given, which can be below the root. Change only what the protocol
  says is a place, and never text inside a sentence.
- **Record nothing that names a person's computer.** What a check says goes
  through `without_places`.
- Tests do not depend on how long something takes.

## Quality gate

Run it at the root of the repository:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
cargo audit
```

The version is in the root `Cargo.toml`, shared with
`smelt`.
