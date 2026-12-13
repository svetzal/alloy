# `alloy-desktop`

The desktop app of Alloy. It shows a catalogue of engineering intents with the
reasons for them, and how those intents stand in a codebase. It records what the
codebase decides about them.

It works beside the code. It needs git and a checkout of the catalogue. It uses no
server, no login and no network.

## Start

```bash
cargo install --locked --path apps/desktop
export ALLOY_CATALOGUE_DIR=~/guidelines   # a git checkout of the catalogue

cd your-project
alloy-desktop
```

The releases of Alloy have the command-line tools `assay` and `smelt` only. Install
the desktop app from a checkout, as above.

## Options

| Option | Meaning |
| --- | --- |
| `--repo DIR` | The codebase. Without it, the git repository of the current folder, when that has records in `.intent/` |
| `--catalogue DIR` | The checkout of the catalogue. `ALLOY_CATALOGUE_DIR` sets it too |
| `--no-repo` | Opens no codebase, and shows the catalogue alone |

A codebase named with `--repo` can be one without records. The first change that you
save makes them.

`assay` and `smelt` read the catalogue at a commit. The app reads its files as they
are on disk, and says in the status line when they have changes that are not
committed.

## What it shows

| Page | What is there |
| --- | --- |
| Overview | How much the catalogue holds, and what needs a look |
| This codebase | The intents by how they stand here. It is there only when a codebase is open |
| Intents | One intent: what we do, what it gives us, why, what it costs, how we know it is held, and what this codebase decided and found |
| Knowledge | The claims that intents rest on, and which intents depend on each |

## What you can change

For the codebase that is open, you can:

- record an intent as adopted, decline it, or put it off for later
- say how the codebase does it, what it expects, where it applies and what it costs
- record what you found when you looked
- change the name and the description of the codebase.

Changes wait in a bar at the bottom of the window. **Review and save** shows them and
writes them to the codebase's `.intent/` folder. Commit that folder afterwards. A
decision is recorded with the name that git has for you there.

The app does not change the catalogue. Edit its files in its own repository.

## When files change under it

The app shows what it read. **Read again** reads the catalogue and the records again.
Do this after a pull, or after `assay` wrote something. It is off while you have
unsaved changes, because reading again would lose them. Save or discard them first.

The app never writes over a record file that changed on disk since it was read. It
writes nothing then, and says which file changed. Discard your changes, read again,
and make them again.

Closing the window drops changes that are not saved.

## On Linux

The build needs no development packages. The window needs a graphical session with
Wayland or X11, and OpenGL.

## Screens

The tests can render the window to PNG files, in light and in dark:

```bash
cargo test -p alloy-desktop --test screens -- --ignored
```

The files go to `target/screens/`. `AGENTS.md` says how to render a real catalogue.
