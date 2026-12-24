# Edit a catalogue

A catalogue is a git repository of files that people write: one for each intent, and the
checks that go with them. Edit them by hand or in [the desktop app](desktop-app.md), let
`assay validate` look at them, and commit. When you write a check, `assay calibrate`
[proves it](#prove-the-checks).

## See whether it can be used

`assay validate` says whether a catalogue can be used: whether every record, every
language pack and `ecosystems.toml` can be read, and whether everything they name
exists. Run it
before you commit a change to a catalogue. It needs no codebase and no `.intent/`
folder, runs no check and writes nothing to the catalogue.

```bash
cd ~/guidelines
assay validate
```

**It reads the files on disk, committed or not.** The other commands read a
commit. Here the files you have open are what you want to know about. To look at a
commit, name it, such as `--catalogue-revision HEAD`. The first line of the report
says which was read.

The catalogue is the one you name with `--catalogue` or `ALLOY_CATALOGUE_DIR`.
When you name none and the current folder is inside a catalogue, it is that one.
The variable wins over the current folder, so give `--catalogue .` when you have
more than one checkout.

It reports every problem it can see, with the file, the field and what to do:

```text
Read the files on disk in /work/guidelines, with changes that are not committed.

intents/team/elixir/lists.toml
intents/team/general.toml
  status: 'done' is not a status.
    Use one of these: hypothesized, proposed, accepted, active, deprecated, contradicted, superseded.

intents/team/rust/checked.toml
  evidence[2].run: The catalogue has no file checks/gone.sh.
    Name a file of the catalogue by its path from the root, such as packs/rust/checks/name.sh.

Found 3 problems in 3 files. Looked at 4 records, 1 check and 3 ecosystems.
```

Files with the same problems share one list. In a field, the first entry of a
list is 1. These are problems:

| Where | Problem |
| --- | --- |
| A record | It is not TOML, or a field has the wrong kind of value |
| | It has no `id`, `title`, `category`, `status`, `capability`, `threat`, `expectation`, `strategy`, `evidence` or `tradeoff`, or an entry of `evidence` has no `type` or `description` |
| | The path of the file, the `category`, a tag or the name of an example has a character other than a letter, a digit, `_` or `-` |
| | It is in a folder `claims`, `packs` or `local` right under `intents/`. Those names are kept for claim files, for language packs and for a codebase's own intents |
| | Another record in the same folder has its `id`. An `id` can recur in another folder |
| | The `status` is not one of the seven |
| | `threat`, `expectation` or `tradeoff` is a table with anything else in it than `claim`, or names a claim file that is not there, cannot be used or is of another kind |
| | `threat_case_of` names something that is not a claim file with a threat, or the record has no threat in its own words |
| `claims/` | A claim file has no `kind` or `text`, or its `kind` is not `threat`, `expectation` or `tradeoff`. Or it is not in a folder under `claims/` |
| | `case_of` is in a claim that is not a threat, names something that is not a claim file with a threat, or goes in a circle |
| | An entry of `reworded` has no `intent`, `was` or `as`, or is for an intent that is not there or does not use this claim |
| `relations` | The type is not `specializes`, `supersedes`, `serves` or `related-to`, or there is no such target |
| | An intent specializes itself, directly or through others |
| `evidence` | An entry has a `language` and no check, or a check and no `language`. A check is `run`, or `tool` with `rules` |
| | An entry has `tool` without `rules`, `rules` without `tool`, a rule with no name, or both `run` and `tool` |
| | `run` is not an executable file inside the catalogue |
| | A general intent has an entry with a `language`. Its place is the [pack](#language-packs) of that language. `assay` still runs the check |
| `packs/` | A `pack.toml` is not TOML, or an entry has the wrong shape or a field that a pack does not have |
| | The folder is not an ecosystem that `ecosystems.toml` declares |
| | A record in the pack is not of that pack: its key has no folder with the name of the pack |
| | A record is still under `intents/` at the root, and the pack of its ecosystem has an `intents/` folder |
| | Two files have one key. `assay` uses the one at the root, or else the first, and leaves the other out |
| | An entry has no `intent`, or names one that is not there or is in the folder of an ecosystem |
| | An entry has a `language`, names no check, or has no `type` or `description` |
| | What is a problem for the check of a record: `run`, `tool` and `rules` follow the same rules |
| `ecosystems.toml` | It is not TOML, or an ecosystem or a signature has the wrong shape. That covers a signature inside `all` too |
| | An ecosystem implies one that is not declared, or implies itself, directly or through others |
| | An ecosystem is the name of no folder, of no pack and of no check's `language` |
| | The folder of an ecosystem is inside another's, and it does not imply that one |
| Both | `ecosystems.toml` does not declare the folder a record is in, the `language` of a check, or the name of an `[examples.NAME]` table |

A claim file that nothing uses is not a problem.

A `category` and the `type` of evidence can be any word. A field that `assay`
does not know is not reported in a record or a claim file. In a pack it is. When `ecosystems.toml` is missing or is not TOML,
that is reported, and what depends on it is not.

### Exit codes of `validate`

| Code | Meaning |
| --- | --- |
| 0 | The catalogue can be used |
| 1 | It has problems |
| 2 | It could not be looked at: there is no catalogue, it has no records, or a folder cannot be read |

## Prove the checks

A check that cannot fail measures nothing. So each check of a language pack comes with code
that it accepts and code that it refutes. `assay calibrate` runs every check on that code and
says which checks do not find what they have to:

```bash
cd ~/guidelines
assay calibrate                                 # every check
assay calibrate --language rust                 # those of one pack
assay calibrate rust/test-observable-behavior   # one check, while you write it
```

It reads the files on disk and finds the catalogue as `validate` does. It writes nothing to
the catalogue. The checks run side by side, as they do in `assay check`, and need only what
they need there: the toolchain of their own language.

```text
Read the files on disk in /work/guidelines, with changes that are not committed.

rust/test-observable-behavior
  small/fail
    followed: expected false, and it printed null.

To try one check again, name it, such as: assay calibrate rust/test-observable-behavior
To see every row, with what was expected and found, add --json.

Something is wrong in 1 of 57 rows. Tried 11 checks of 1 language pack.
```

### Write a fixture set

A check is an executable file directly in `packs/<language>/checks/`. A fixture set is a
folder in `packs/<language>/fixtures/` with an `expected.json`. Each arm of the set is a
folder beside that file, with a small codebase in it:

```text
packs/rust/checks/test-observable-behavior.sh
packs/rust/fixtures/small/expected.json
packs/rust/fixtures/small/pass/src/lib.rs
packs/rust/fixtures/small/fail/src/lib.rs
```

`expected.json` names each check by its file name without the extension, and says what it
has to answer for each arm:

```json
{
  "check_config": { "package": "rates" },
  "validators": {
    "test-observable-behavior": {
      "pass": { "applicable": true, "followed": null },
      "fail": { "applicable": true, "followed": false },
      "undecided": { "unchecked": "This check needs to know the package: set package." }
    }
  }
}
```

- `check_config` is optional. Every check of the set gets it as its settings, in place of a
  table in `assay.toml`.
- Only the fields that an arm names are compared, and each has to be equal. A field that the
  check leaves out is not `null`.
- `unchecked` is for an arm that the check has to refuse. The check then ends with an exit code
  other than 0, this text is exactly the first line on standard error, and nothing is on
  standard output.

### What is wrong

- The check does not answer what the arm says, or gives no verdict where one is expected.
- It does not print the same when it runs a second time on the same arm.
- It answers `"followed": null` without `"locations": []` or without `evidence`, or with an item
  in `to_judge` that has no text or no location. Or it has `to_judge` in another verdict.
- A check has no fixtures, or no arm that it accepts (`true` or `null`), or no arm that it
  refutes (`false`).
- `expected.json` names a check that the pack does not have or an arm that has no folder, or
  it cannot be read. Whether the checks of that pack have the arms that they need is then
  not looked at until you correct the file.

A check runs here as in `assay check`: in the root of the catalogue, with the same time limit,
and its answer is read by the same rules.

### Exit codes of `calibrate`

| Code | Meaning |
| --- | --- |
| 0 | Every check finds what its fixtures say |
| 1 | Something is wrong |
| 2 | The checks could not be tried: there is no catalogue, a folder cannot be read, or nothing has a name that you gave |

## Claims that stand on their own

A record gives its threat, expectation and tradeoff in its own words, or names a
claim file. A claim file holds one claim that several intents can use, or a broad
threat that others are cases of. It is a TOML file in a folder under `claims/`,
beside `intents/`, and its name is its path there without `.toml`:

```toml
# claims/comprehension/purpose.toml
kind = "threat"
text = "A reader cannot tell what the code is for."
case_of = ["comprehension/understanding"]

[[reworded]]
intent = "team/rust/say-why"
was = "Nobody knows why the code is as it is."
as = "A reader cannot tell what the code is for."
```

```toml
# intents/team/rust/say-why.toml
threat = { claim = "comprehension/purpose" }
```

`case_of` names broader threats. A record whose threat is in its own words can
name them too, as `threat_case_of = ["comprehension/purpose"]`. Neither changes how
an intent stands.

`reworded` keeps the words an intent had before it used the claim. It says that
the two texts mean the same, so a check of the intent on its old words still counts.
When the text of the claim changes after that, every intent that uses it has changed
since it was checked. `assay` shows the text of a reason in the same way, wherever it
is written.

## Language packs

A general intent says what to do in every language. How one language is checked for it is
in the pack of that language, so you add a language without a change to the intent. A pack
is `packs/<ecosystem>/pack.toml`, beside `intents/`. Its folder is the name of an
ecosystem in `ecosystems.toml`:

```toml
# packs/rust/pack.toml
[[checks]]
intent = "craftsperson/say-why"
type = "static-check"
run = "packs/rust/checks/say-why.sh"
description = "Each public item says why."
required = true

[[checks]]
intent = "craftsperson/say-why"
type = "lint"
tool = "clippy"
rules = ["missing_errors_doc"]
description = "Clippy asks for the errors of a function."
```

An entry has the fields of an entry of `evidence`, with the key of the `intent`, and
without `language`. Several entries can be for one intent. They are put together like any
checks of one intent. An intent in the folder of an ecosystem keeps its checks in its own
record.

The folder of a pack can also hold the records of its language, their checks and the
[fixtures](#prove-the-checks) that the checks are tried on:

```text
packs/rust/pack.toml
packs/rust/intents/craftsperson/rust/no-panic.toml   # the intent craftsperson/rust/no-panic
packs/rust/checks/no-panic.sh                        # run = "packs/rust/checks/no-panic.sh"
packs/rust/fixtures/
```

Each of these is optional. The key of an intent is the path under the `intents/` it is in, so
you can move a record from the `intents/` at the root to a pack: the intent keeps its key, its
decisions and its observations. Records of other languages can stay at the root. When a pack
has an `intents/` folder, `validate` asks you to move the records of its language there. A
nested ecosystem goes with the one around it: `craftsperson/elixir/phoenix/x` is in the Elixir
pack. The folder `intents/` at the root has to be there in any case.

A `pack.toml` does not change what an intent asks, so an intent never stands as changed
because of one. It is a part of the check code, like the other files of a pack: after a
change to them, earlier checks are out of date, as after a change under `checks/`. That
does not hold for the records, the `.md` files and `fixtures` in a pack.

A pack or an entry that cannot be used is left out, and the commands say which on standard
error. Everything else still runs. A catalogue needs no packs.

## How `assay` reads a catalogue

`assay` reads a commit of the catalogue, not the files you have open in it. It
writes the files of that commit to a folder in your cache
(`$XDG_CACHE_HOME/assay/catalogues/`, or `~/.cache/assay/catalogues/`), runs the
checks from there, and records the commit. It compares the folder with the
commit at each run, and it only reads the checkout. You can delete the cache at
any time.

When you write a check, add `--working-files` to run it as it is on disk. The
observations then say that the catalogue was not yet committed. After you
commit it, `assay resolve --apply` records the commit. A catalogue that is not a
git checkout works only with `--working-files`.
