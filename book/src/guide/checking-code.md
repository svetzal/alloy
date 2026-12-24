# Check your code

`assay check` answers one question: does the code hold the intents that this codebase
adopted? Run it before you push, and [let it decide in continuous
integration](continuous-integration.md). [The reference](../reference/assay.md) has every
command.

## What `check` runs

The catalogue's `ecosystems.toml` says how to recognize each ecosystem. `check`
runs every check for the ecosystems of the codebase, on each
[project](#projects) that has them. It leaves out the intents that the codebase
declined or put off, and those that a person said do not apply. It also leaves out an
intent that is retired: its status is `deprecated`, `contradicted` or `superseded`, and
the codebase has not adopted it. An intent you name is always checked.

The report starts with what matters most, each with its details:

1. What was adopted and is broken now: it is not held, and it was held before or the last
   recorded check could not tell. This fails a build.
2. What was adopted and is not held yet. No record says that it was ever held, so it does not
   fail a build.
3. What was adopted and whose check gave no verdict. This fails a build only when the
   intent was held before, and the report lists those first.
4. What was adopted and has no check for this codebase. The report has first those that
   nobody looked at, and then those of which [a part was looked at](#intents-without-a-check)
   through other intents.
5. What is not decided and is not held, and then what is not decided and whose check
   gave no verdict.

The other intents are only counted. Then come the places that a person has to judge:

```text
Nothing was found wrong in 8 adopted intents. 3 are held. For the other 5, a check can look for faults but cannot show that they are held.
Nothing was found wrong in 14 undecided intents, and 4 of them are held. To see which, run `assay check --json`.
2 intents do not apply here.
Not checked: 1 declined, 1 put off, 2 retired.

For a person to judge (1)
  Bound every input
    team/rust/bound-every-input
    Does something limit the size of this input?
      src/read.rs:14
      src/read.rs:52
```

A check names such a place when it is no fault in itself, and the code does not show
whether it is all right. The number is how many intents have any. The list shows up to
five places for each question. Name the intent to see all of them.

When you name intents, the report tells everything about each: what the check saw, what
it counted, every place to judge and the earlier observation that this one replaces.

Checks run side by side. One that takes longer than `--timeout` seconds (120
when you do not say) is stopped with everything it started.

"Could not tell" in the records and the JSON has two meanings, and `check` shows
which it is:

- The check did its work, found nothing wrong, and cannot show that the code
  holds the intent. The report says that nothing was found wrong. The note is what
  the check saw. Its measures are kept.
- The check gave no verdict: it failed, ran out of time, needs a setting, or
  printed something that is not an answer. The report says "No verdict" and the
  reason. Only this one can change the exit code, and only when the intent was held before.

The records keep both in the same way, so `assay status` shows both under "Needs
attention". The places to judge are not recorded. They belong to the run, and the note
says the same in words.

Full paths on your computer are taken out of what a check says before it is
shown or recorded.

`check --apply` records what was found in place of what was found before. It keeps one thing
of the earlier record: that the intent was held, as it is asked now. So an intent that was held
stays broken in the next run, also when you record that it is not held. It
records nothing when the code or the catalogue changed while the checks ran.

## Intents without a check

Many general intents have no check, but an intent for one language that specializes one of
them has. What that one covers is only a part of the general intent. So the report names it,
with how it stands, and does not say that the general intent is held:

```text
Adopted, with no check of its own: a part was looked at through others (2)
The others cover only a part. This does not show that any of these is held.
  team/audit-dependencies: team/rust/audit-dependencies (not held), team/rust/pin-versions (held)
  team/say-why: team/rust/document-unsafe-code (nothing found wrong)
```

Each line is one intent, with the faults first. An intent that specializes it through another
one is named too. An intent is not named when it is for a language that this codebase does
not have, when the codebase declined it or put it off, or when it does not apply here.

`assay status` and `assay show INTENT` say the same from the records, and so does the page of
an intent in [the desktop app](desktop-app.md). A fault in one of the others does not
fail a build because of the general intent. It can fail one when the codebase adopted that
other intent.

## Checks for each language

An intent for one ecosystem, such as `craftsperson/rust/no-panic`, names its checks in its
own `evidence`. A general intent, such as `craftsperson/say-why`, does not. The
[language packs](editing-a-catalogue.md#language-packs) of the catalogue say how each language is checked for
it. `assay show INTENT` lists every check of an intent, and says which pack it is from:

```text
  Each public item says why.
    Required. Checked by packs/rust/checks/say-why.sh, for rust, from the rust pack. It runs here.
```

## Projects

A codebase has one or more projects. A project is a folder and what it is written
in. `assay` looks for them in the root and in every folder below it, so it finds an
app in `apps/web`. When there is more than one, or the only one is not at the root,
the report lists them:

```text
Shop
Checked 14 intents, at revision 3cbddeb.
The catalogue was at revision 2dbcfbb.
Looked in:
  The root: rust
  apps/web: elixir, phoenix
```

The outermost folder with an ecosystem stands for that ecosystem in everything
below it, because a check reads the whole folder it is given. So the crates of a
Cargo workspace are no projects of their own. With Elixir at the root and Phoenix in
`web`, the checks for Elixir run once, on the root, and those for Phoenix run on
`web`.

These are not looked in:

- what the `.gitignore` files of the codebase leave out. What you told your own git
  to ignore makes no difference, so that everyone gets the same answer
- hidden folders
- a repository inside the codebase, such as a submodule
- folders called `node_modules`, `vendor`, `third_party`, `deps`, `target`,
  `_build`, `fixtures` or `testdata`
- the folders that [`leave_out`](../reference/assay.md#settings) names

Beside each other, two projects of one ecosystem are both checked. An intent is
then held only when every project that it applies to holds it. What is said about a
project below the root starts with its folder, such as "In apps/web: there are no
tests.", and places are always given from the root of the codebase. Counts of one
name are added up. A yes in one project and a no in another are left out.

## What nothing checks

Most intents have no check. `check` and `status` end with how many intents for
this codebase have no check and no decision, so that a short report does not
look like a complete one. `assay status --all` lists them by category. When there
are intents with a check and no recorded result, both commands say so too, and
`--all` lists them apart.

The intents for a codebase are those for any of its projects. For one project, they
are the general intents and those of its ecosystems. A general intent is left out
when an intent for one of those ecosystems specializes it, because that one stands
for it. With a project in Rust and another in Elixir, a general intent that only an
intent for Rust specializes is still listed, for the one in Elixir.

An intent stands for a general one only while you have adopted it or have yet to decide
about it. When you decline it or put it off, or a person says that it does not apply here,
the general one is listed again. You can then decide about that one too.

An intent in a nested ecosystem, such as `craftsperson/elixir/phoenix/`, needs both
ecosystems in one project. An intent with the status `deprecated`, `contradicted` or
`superseded` is for no codebase, stands for nothing and is not in these lists. `check`
runs a check of one only when the codebase has adopted it, or when you name it.
