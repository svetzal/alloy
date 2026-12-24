# The desktop app

`alloy-desktop` shows a catalogue of engineering intents with the
reasons for them, and how those intents stand in a codebase. It edits the catalogue,
and records what the codebase decides. Use it to read why an intent is there, and to work
on the catalogue without knowing the layout of its files.

It works beside the code. It needs git and a checkout of the catalogue. It uses no
server, no login and no network.

```bash
cd your-project
alloy-desktop
```

It is not in the releases. [Install it](../getting-started/installation.md) from a checkout.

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

The line at the bottom of the window names the folders that the app reads:

- **Intents from** is the folder of the catalogue, from `--catalogue` or
  `ALLOY_CATALOGUE_DIR`. If that path is a link, the line shows the folder that the
  link leads to.
- **Codebase** is the root folder of the codebase. If no codebase is open, the line
  says "No codebase is open".

Your home folder shows as `~`. A path that is too long loses its first folders and
keeps the last ones. Point to a path to see all of it. If the app cannot read the
catalogue or the codebase, the line shows the folders that it tried.

## What it shows

| Page | What is there |
| --- | --- |
| Overview | How much the catalogue holds, and what needs a look |
| This codebase | The intents by how they stand here. It is there only when a codebase is open |
| Intents | One intent: what we do, what it gives us, why, what it costs, how we know it is held, and what this codebase decided and found |
| Knowledge | The claims that intents rest on, which intents depend on each, and the broader threats that gather them |

The Ecosystem filter of the Intents page lists an ecosystem inside another one right under
it, with both names, such as "elixir / phoenix". When you choose the outer one, the list has the
intents of everything inside it too. When you choose the inner one, it has only those.

When an intent has no check of its own for the codebase, its page names the intents that
specialize it and were checked there, with how each stands. They cover
[only a part of it](checking-code.md#intents-without-a-check), so they do not show that it is
held.

## What you can change

Changes wait in a bar at the bottom of the window until you save them.

For the codebase that is open, you can:

- record an intent as adopted, decline it, or put it off for later
- say how the codebase does it, what it expects, where it applies and what it costs
- record what you found when you looked
- change the name and the description of the codebase.

These go to the codebase's `.intent/` folder. A decision is recorded with the name that
git has for you there.

When you change a decision, what the codebase expected under the earlier one is taken out.
"Review and save" lists each reason that goes, before anything is written.

In the catalogue, you can:

- create an intent, general or for an ecosystem. For one inside another, such as
  "elixir / phoenix", the file goes in the folder of the inner one
- change its title, what we do, what it gives us, what goes wrong otherwise, what we
  expect to be true, and what it costs
- add, change and remove evidence
- say what it specializes, what it is related to, and what it replaces
- set its status and its confidence
- create a claim that stands on its own, and remove one that nothing uses
- say that a threat is a case of a broader one
- share the words of an intent, and have another intent use them.

An edit changes the intent's own file, in the catalogue's `intents/` folder or in that of a
language pack, or a claim's own file in `claims/`, and only the lines it is about. Comments and layout stay. It is the same file that you edit by
hand.

**Review and save** names each file that will be written, those of the catalogue and
those of the codebase apart. It writes none of them when one cannot be saved, and says
why. The app never commits. Commit the catalogue and the codebase yourself, each in its
own repository. `git diff` shows what the app wrote, and git can take it back.

Some things have no place in a file of the catalogue, so the app does not offer them: a
second threat or cost for one intent, and support for a claim. It shows the ones that
are recorded. It also shows the checks of language packs, and says which pack each is
from. To change one, edit the `pack.toml` of that language in the catalogue's `packs/`
folder. To rename the file of an intent or a claim, use git.

### Reasons that intents share

An intent says what goes wrong, what we expect and what it costs in words of its own.
Two intents can also have the same reason. Then the reason is a claim that stands on
its own, with a file of its own, and both intents use it.

- **Share these words** makes such a claim from the words of an intent. It lists the
  other intents that say the same thing. Choose the ones that use the claim too.
- **Use a shared claim** puts a claim in place of the intent's own words. Do this only
  when the two mean the same. A codebase that checked the intent on its own words then
  stays checked, because the claim's file keeps both texts.
- **Use our own words** takes the intent back. Its earlier words are filled in. A
  codebase that checked it on the shared claim has to check it again.

When you change the words of a shared claim, they change for every intent that uses it.
The app says how many that is while you edit. A codebase that checked one of those
intents has to check it again.

A threat can be a case of a broader one. **Choose a broader threat** on the page of a
threat says so, and **Add a case** on the page of the broader threat does the same from
the other side. The broader threat is always a claim that stands on its own, and you
can make a new one while you choose. Its page counts the intents that guard against it
through all of its cases. Such a link changes nothing about what an intent asks, so
nothing has to be checked again.

Intents that you create say their reasons in words of their own. Use a shared claim on
the page of the intent afterwards.

### Evidence that an earlier check answered

A codebase's record of a check can name the piece of evidence that it answered, by its
place in the list. When you remove a piece of evidence, those after it move up one. An
earlier record then names the wrong piece, or none. The same happens when you delete the
lines by hand. The intent shows as changed since it was checked, so check it again.

## When files change under it

The app shows what it read. **Read again** reads the catalogue and the records again.
Do this after a pull, or after `assay` wrote something. It is off while you have
unsaved changes, because reading again would lose them. Save or discard them first.

If the app cannot read them again, it keeps what it read before on the screen. The
line at the bottom then names the folders of what is on the screen. If the app tried
other folders, the message names them.

The app never writes over a file that changed on disk since it was read, in the
catalogue or in the codebase. It writes nothing then, and says which file changed.
Discard your changes, read again, and make them again.

When you close the window with changes that are not saved, it asks: keep editing, drop
them, or save them and close. Command+Q and Control+Q ask too. On macOS, **Quit** in the
menu of the Dock icon ends the app at once and does not ask.

## On Linux

The build needs no development packages. The window needs a graphical session with
Wayland or X11, and OpenGL.
