# AGENTS.md: `apps/smelt/`

`smelt` is the command line that writes what a codebase decided about its intents
as guidance for coding agents. `book/src/reference/smelt.md` is its reference:
commands, exit codes and JSON. `book/src/guide/agent-guidance.md` says what it writes. Keep
both true when you change any of them.

**Suggested subagent:** `rust-craftsperson`.

## What belongs here

- **Which intents are guidance is not decided here.**
  `DomainModel::guidance` in `crates/alloy-graph/` decides it, and which intent
  stands for another. `smelt` asks the library and puts the answer into words.
- **Never use what a check found.** It changes with every run. Point to
  `assay status`.
- The words, the section and its markers, and the files stay here. What another
  front end needs too is in `crates/alloy-workbench/`.

## Layout

| Path | What it holds |
| --- | --- |
| `src/main.rs` | Reads the command line, runs it on this computer and prints the answer. Nothing else |
| `src/lib.rs` | What `main.rs` and the tests use: the command line (`Cli`) and `run` |
| `src/cli.rs` | Commands, options and help |
| `src/plan.rs` | What the files should hold beside what they hold, for both commands, and the JSON |
| `src/section.rs` | Finding, adding, changing and taking out the marked section |
| `src/words.rs` | The text of the section and of the details file |
| `src/files.rs` | Which paths are allowed, and reading and writing them |
| `src/diff.rs` | The lines that a plan shows |
| `src/commands/` | One module for each command |
| `tests/cli.rs` | What each command does and prints, on a computer in memory |
| `tests/program.rs` | The program itself, with git and a disk. Ignored by default |

## Rules

- **Every line of the section costs context in every agent session.** One line
  for each intent, and only its title when there are more than `MOST_IN_FULL` in
  `src/words.rs`. What is only needed sometimes goes in the details file. The rules
  of a linter that an intent names go there too.
- **Name the details file as a plain path in the section**, never as an `@`
  import, which loads it every time.
- **A title in the short form is spelled as its heading in the details**, so that an
  agent can find it. What a title cannot say stays beside it: the codebase's own
  strategy, and its paths.
- **The same input gives the same bytes.** No date, version, revision or clock in
  what is written. A change to the words makes the guidance of every codebase out
  of date, so make one only for a reason.
- **Text outside the markers is not smelt's.** Keep it byte for byte, and refuse
  a file whose markers do not make one section. The markers are relied on by
  files in other repositories: do not change them.
- **Write nothing until everything is known to be good**, and never outside the
  codebase. The details file is written and removed whole, so it never goes through a
  link that leads out of `.intent` or to a record. `place_for_details` in
  `src/files.rs` refuses such a link, for the dry run and `status` too. When the details
  are removed, a link with their name goes with the file that it leads to, and the plan
  names both.
- **The section never goes in the folder of the records**, whatever that folder is called:
  `.intent` can be a link. `place_for_section` compares the paths with links followed.
- **Plan by default.** `write` writes only with `--apply`.
- **Standard output carries the answer, standard error carries notices.**
- **An error says what to do next.**
- **Other tools rely on these:** the JSON (`VERSION` in `src/plan.rs`) and the
  exit codes. Add to them. When one must break, raise the version.
- What smelt writes uses plain words, sentence case headings and no em dashes.
  Text from the catalogue is written as it is.
- **Files are read and written only through the `FileGateway` of the `Computer`** that
  `run` is given.
- **No test that runs by default does I/O.** A new behaviour gets a test in
  `tests/cli.rs`, which runs a command in memory. There, a command that has no
  `--apply` and one that is refused may not change any file, and the helpers check it.
- `tests/program.rs` is for what only the real program, git and a disk can show. Keep it
  small. Its tests are marked `#[ignore = "integration: <what it needs>"]`, and the gates
  do not run them. Run them before a release, and after a change to `src/main.rs`,
  `src/files.rs`, `src/computer/` in `crates/alloy-workbench/`, or `files/` or `git.rs`
  in `crates/alloy-graph/`:

  ```bash
  cargo test -p smelt --test program -- --ignored
  ```

## Quality gate

The gate is that of the whole workspace, in `crates/alloy-graph/AGENTS.md`. The
version is in the root `Cargo.toml`, shared with `assay`.
