# AGENTS.md: `apps/assay/`

`assay` is the command line that checks code against the catalogue's intents and
keeps a repository's `.intent/` records. `book/src/reference/assay.md` is its
reference: commands, settings, exit codes and JSON. The pages of `book/src/guide/` say how
people use it. Keep both true when you change any of them.

**Suggested subagent:** `rust-craftsperson`.

## What belongs here

- **How an intent stands is not decided here.** `crates/alloy-graph/` decides it.
  `assay` asks the library and prints the answer. `Group` in
  `src/commands/check/entry.rs` only puts what was found beside what was decided, to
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
- Which intents `adopt --all` takes is `DomainModel::undecided`, and which `--held` takes
  is `DomainModel::held_undecided`. The command only shows them and records the decision.
- Which intents `check` leaves out when none is named is `DomainModel::left_out`.
- Through which intents a part of one without a check was looked at is
  `DomainModel::looked_at_through`. Never say that the one is held because of them.
- What makes a catalogue sound is for `alloy_graph::catalogue` to say. `validate`
  prints. It and `calibrate` read the files on disk when no commit is named, unlike every
  other command, because an editor asks before the commit.
- **`calibrate` proves what a real run does.** It runs a check and reads its answer through
  `Bench` in `src/checks/program.rs`, as `check` does. Do not read a verdict in another way
  there. What it asks beyond a real run, such as the same answer twice, is in
  `src/calibration/arm.rs`. The format of `expected.json` is the catalogue's, and its
  `checks/README.md` describes it.
- **A check is a program of the catalogue, or rules of a linter.** The library says
  which. `src/lint.rs` answers the second kind from the settings of the codebase. It
  never runs a linter and never builds the code.
- **The exit code is decided here**, in `src/commands/check/entry.rs`, from the verdicts
  of the run and from what the library says was held before (`Standing::broken_since` and
  `Standing::held_before`). Only a change for the worse fails a build. The rule and its
  limit are in `book/src/design/standings.md`. A check that found no fault gave a verdict. One that failed did not. The records hold both
  as "could not tell", so only the run itself can tell them apart.

## Layout

| Path | What it holds |
| --- | --- |
| `src/main.rs` | The program: it passes this computer and its processes to the library |
| `src/lib.rs` | What the library shows: `Cli`, `run` and `programs`, so that a test can run a command in memory |
| `src/cli.rs` | Commands, options and help |
| `src/checks.rs` | Which checks run, side by side, and what was found about each intent |
| `src/checks/program.rs` | One program that is a check: what it is given, and what its answer means |
| `src/calibration.rs` | Which checks are tried on which fixtures, and which checks those do not prove |
| `src/calibration/packs.rs` | The checks and the fixtures of the language packs, from the files of a catalogue |
| `src/calibration/arm.rs` | One check on one arm: whether it answers what the fixture says, twice |
| `src/programs.rs` | The gateway for the programs that are checks (`Programs`): what one is given, and how it ended |
| `src/programs/memory.rs` | Programs that a test describes (`MemoryPrograms`) |
| `src/lint.rs` | Reads the files with the settings of a linter, and hands their texts on |
| `src/lint/biome.rs` | What the settings of Biome and the scripts of a `package.json` say about a rule, from texts alone |
| `src/lint/cargo.rs` | The same for the levels of lints in `Cargo.toml`, for Clippy and rustc |
| `src/lint/clippy.rs` | What is different about Clippy there |
| `src/lint/credo.rs` | The same for Credo, whose settings are Elixir code that is parsed and never run |
| `src/lint/ruff.rs` | What to say about a rule of Ruff, and which lines and hooks run it |
| `src/lint/ruff/settings.rs` | What the settings of Ruff do with a rule: files, prefixes, preview mode |
| `src/lint/ruff/known.rs` | The rules of one version of Ruff: codes, names, categories, defaults and old names |
| `src/lint/rustc.rs`, `src/lint/rustc/known.rs` | What is different about rustc, and the defaults and groups of its lints |
| `src/process.rs` | The real gateway (`Processes`): one process, its file with settings, its time limit and its output, and the progress on a terminal |
| `src/commands/` | One module for each command, or for a few of one kind |
| `src/commands/editing.rs` | The catalogue that a person is editing, for `validate` and `calibrate` |
| `src/commands/check/text.rs` | What `assay check` says to a person, from plain data |
| `src/json.rs`, `src/words.rs` | What every command prints |
| `tests/cli.rs` | What each command does, run in memory |
| `tests/validate.rs` | What `assay validate` finds, in catalogues in memory |
| `tests/calibrate.rs` | What `assay calibrate` finds, in language packs in memory |
| `tests/program.rs` | The program itself, with real scripts, git and a disk. It runs only on purpose |
| `tests/common/` | A person at a computer in memory (`Desk`), the small catalogue and what its scripts do |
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
- **A rule counts as on only when a file names it, but not for rustc and Ruff.** Which rules a group of Clippy
  holds, and which checks Credo has on by default, change with their versions. A group
  is not read, so a rule that only a group sets is a fault. A check that is left to the
  defaults of Credo, or to a preset or a group of Biome, is not a fault, and a person is
  asked to name it. Many lints of rustc are on in every project, so `src/lint/rustc/known.rs`
  has the defaults and the groups of one version. When `rust-version` goes up, run
  `cargo test -p assay --lib -- --ignored`, which compares them with the installed compiler,
  and change the version in `book/src/guide/linters.md` too.
- **`unsafe_code = "forbid"` settles a rule that only judges unsafe code.** `about_unsafe` of a
  `Linter` in `src/lint/cargo.rs` names those rules. Add one only after you try with the compiler
  that `forbid` refuses all that the rule is about, in every edition.
- **A prefix is how Ruff selects rules, so it is read.** `src/lint/ruff/known.rs` has every rule
  of one version. The same command compares it, and what `settings.rs` makes of settings, with
  that version of Ruff, through `uvx`. Move to a newer Ruff by changing the version in those two
  tests, the table and the guide together. A rule that only the defaults of Ruff switch on is not
  a fault, and a person is asked to name it, because those changed a lot between versions.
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
- **A check runs only through `Programs`.** The gateway says how a program ended. What
  that means, and the words for it, are in `src/checks/program.rs`, so that they are the same for
  a real program and for one in memory. Files, git, the time, the home folder and the name
  of a person come from the `Computer`.
- **No test that runs by default does I/O.** Run a command with `Desk` in
  `tests/common/`. It fails when a command without `--apply`, or a refused one, changes a
  file, and when a check runs that no test described. A new script in
  `tests/fixtures/catalogue/` needs a line in `FIXTURE` and an arm in `act`.
- **What only a real process, git or disk can show is in `tests/program.rs`.** Each test
  there is marked `#[ignore = "integration: <what it needs>"]`, and what it decides is also
  tested in memory. The gates do not run them. Run them after a change to
  `src/process.rs`, `src/main.rs` or the scripts of the fixtures, and before a release:

  ```bash
  cargo test -p assay --test program -- --ignored
  ```

- Tests that run by default do not depend on how long something takes.

## Quality gate

Run the gates in [the root `AGENTS.md`](../../AGENTS.md#ci). All must be green before you
push.

The version is in the root `Cargo.toml`, shared with
`smelt`.
