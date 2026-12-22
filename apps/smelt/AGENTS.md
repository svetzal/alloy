# AGENTS.md: `apps/smelt/`

`smelt` is the command line that writes what a codebase decided about its intents
as guidance for coding agents. `README.md` is its reference: commands, what it
writes, exit codes and JSON. Keep it true when you change any of them.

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
| `src/cli.rs` | Commands, options and help |
| `src/plan.rs` | What the files should hold beside what they hold, for both commands, and the JSON |
| `src/section.rs` | Finding, adding, changing and taking out the marked section |
| `src/words.rs` | The text of the section and of the details file |
| `src/files.rs` | Which paths are allowed, and reading and writing them |
| `src/diff.rs` | The lines that a plan shows |
| `src/commands/` | One module for each command |
| `tests/cli.rs` | What the program does, run as a person runs it |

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
  codebase.
- **Plan by default.** `write` writes only with `--apply`.
- **Standard output carries the answer, standard error carries notices.**
- **An error says what to do next.**
- **Other tools rely on these:** the JSON (`VERSION` in `src/plan.rs`) and the
  exit codes. Add to them. When one must break, raise the version.
- What smelt writes uses plain words, sentence case headings and no em dashes.
  Text from the catalogue is written as it is.
- Tests in `src/` do not touch the file system, the clock or other processes.
  What needs one of those is in `tests/cli.rs`.

## Quality gate

The gate is that of the whole workspace, in `crates/alloy-graph/AGENTS.md`. The
version is in the root `Cargo.toml`, shared with `assay`.
