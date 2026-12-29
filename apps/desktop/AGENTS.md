# AGENTS.md: `apps/desktop/`

`alloy-desktop` is the window on the catalogue and on the records of a codebase, in
egui. `book/src/guide/desktop-app.md` says what it does for its user. Keep it true when
you change that.

**Suggested subagent:** `rust-craftsperson`.

## What belongs here

- **This is a front end.** How an intent stands, what a change means and the
  sentences that describe it come from `crates/alloy-graph/`. Finding the catalogue
  and the codebase, opening them, saving and who is deciding come from
  `crates/alloy-workbench/`. When the window needs more of that, add it there, so
  that the command lines have it too.
- What is drawn, what is selected, and the changes that wait to be saved are here.

## Layout

| Path | What it holds |
| --- | --- |
| `src/main.rs` | Starts the app on `ThisComputer`. Nothing else names it |
| `src/cli.rs` | The options and the help (`Cli`) |
| `src/lib.rs` | What opens the catalogue and the codebase (`opener`), which refuses to start without a catalogue, and the window (`run`) |
| `src/app.rs` | The state of the window, and what each action does to it |
| `src/worker.rs` | The thread that reads and saves, and the messages to and from it |
| `src/foundations.rs`, `atoms.rs`, `molecules.rs`, `organisms.rs`, `templates.rs`, `layouts.rs` | The parts of the screen, from colours up to the frame of a page |
| `src/pages/` | The pages, the dialogs and the bar of unsaved changes. A check on the overview is a function in `overview.rs` that returns a `Check`, listed in `checks` |
| `tests/window.rs` | What the window does, used as a person uses it |
| `tests/start.rs` | What it opens for the folder it is started in and for its options, and how it refuses to start |
| `tests/program.rs` | The program itself, and the window on a real disk with git. It runs every night, and not in the gates |
| `tests/screens.rs` | The window as PNG files. It runs only when somebody starts it, because it needs a GPU |
| `tests/common/` | A catalogue and a codebase on a computer in memory (`World`), and the window on them (`Window`) |

## Rules

- **Never show how things are stored.** No address, no prefixed name such as
  `i:restsOn`, and no word such as triple, statement or graph. Say "catalogue",
  never "atlas". The tests in `words` look at every page and dialog. Add a new
  dialog to their lists.
- **Never offer what cannot be saved.** A file of the catalogue has no place for some
  things that the model understands: `book/src/design/files.md` lists them. They
  are shown where they are recorded, and no control makes one. A section for them is
  drawn only when it has something in it. A check of a language pack is shown with the
  name of its pack, and with no control, because people write `pack.toml` by hand.
- **Say what a shared claim means before it is used.** When an intent takes a claim in
  place of its own words, a person declares that the two texts mean the same. The
  dialog says so, and what it does to earlier checks. The editor of a claim that
  several intents use says how many that is.
- **Say which files a save writes before it writes them.** The worker works that out
  with `Session::save` and `apply` off after each change, so a change that cannot be
  saved is known before the person asks to save. Name the catalogue and the codebase apart, and
  say that both still need a commit. The app runs no git command that writes.
- **Reading and saving go through the worker.** Drawing never touches a file or git.
- **Files, git, the current folder and the time come from the `Computer`** that `main`
  passes to `run`. There is no default that a caller does not see.
- **Never drop unsaved changes without being told to.** Closing asks first, and so do
  the keys that quit. The page is disabled while
  the worker is busy, because its answer takes the place of what is shown. "Read
  again" is off while there is a change or an open editor, and says why.
- Keep what was read on screen when it cannot be read again, and say what went wrong.
- A page reads the model and returns an `Act`. `app.rs` carries it out.
- Every control has a name that a screen reader can say. The tests find things by
  those names.
- Plain words, sentence case headings, no em dashes.

## Tests

- The tests play the worker in their own thread, with `Worker::catch_up`. They use the
  window by what is written on it, and look for the outcome on screen and in the
  files of the catalogue and the codebase. Do not reach into the state of the app.
- **No test that runs by default does I/O.** Use `World` in `tests/common/`: put files
  in it, commit the catalogue, go to a folder. To show that something was refused or only
  planned, compare `World::everything` before and after.
- Let the window come to rest with `Window::settle`, not with `Harness::run`, which looks
  on disk for the settings of `egui_kittest`. For the same reason the feature `snapshot` of
  that crate stays off.
- This library is only for its own program, so its public functions need no doctest.
  `assay check` lists those without one as a question for a person, and this is the answer.
- They need no GPU and no display, and no package on Linux. Keep it so: check a new
  feature of `eframe` against that.
- The fixtures are those of `crates/alloy-graph/`, from the list in its
  `tests/common/fixtures.rs`. A new fixture file goes in that list. An ignored test in
  `tests/files.rs` there compares the list with the folder.
- **What only the program, git or a disk can show is in `tests/program.rs`.** Each test
  there is marked `#[ignore = "integration: <what it needs>"]`, and what it decides is also
  tested in memory. The gates do not run them. Run them after a change to `src/main.rs`,
  `src/cli.rs` or `src/lib.rs`, or to `ThisComputer` in `crates/alloy-workbench/`:

  ```bash
  cargo test -p alloy-desktop --test program -- --ignored
  ```

Look at the screens after a change to what is drawn. This needs a GPU:

```bash
cargo test -p alloy-desktop --test screens -- --ignored
```

It renders the fixtures to `target/screens/`, in light and in dark. To render a real
catalogue and codebase too, name them. Nothing is saved to either:

```bash
ALLOY_SCREENS_CATALOGUE=~/guidelines ALLOY_SCREENS_REPO=~/your-project \
  cargo test -p alloy-desktop --test screens -- --ignored
```

The typeface is Barlow, under the SIL Open Font License (`assets/OFL.txt`).

## Quality gate

Run the gates in [the root `AGENTS.md`](../../AGENTS.md#ci).
