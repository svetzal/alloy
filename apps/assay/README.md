# `assay`

`assay` checks whether a codebase's code holds its engineering intents, and
keeps what it finds in the repository's `.intent/` folder.

It works beside the code. It needs git and a checkout of the catalogue of
intents. It uses no server, no login, no model and no network. A check that the
catalogue holds can need more, such as Python or a compiler.

## Start

```bash
export ALLOY_CATALOGUE_DIR=~/guidelines   # a git checkout of the catalogue

assay check                               # see what the checks find
assay init --name "Rate card" \
           --description "Works out what a shipment costs." --apply
assay check --apply                       # record what they find
assay adopt --held --apply                # adopt what is held already
git add .intent && git commit
```

[`smelt`](../smelt/README.md) turns what you decided into guidance for coding
agents.

A command that writes shows its plan and stops, until you add `--apply`.
Commit the `.intent/` folder, and do not edit it by hand.

## Commands

| Command | What it does | Writes with `--apply` |
| --- | --- | --- |
| `assay check [INTENT...]` | Runs the checks and shows what they found | Yes |
| `assay status [--all]` | Shows how each intent stands, from the records alone. `--all` also lists the intents that nothing is recorded about | No |
| `assay show INTENT` | Shows why an intent matters, how it stands here, and what checks it with which settings | No |
| `assay adopt INTENT... [--reason TEXT]` | Records that this codebase adopts intents | Yes |
| `assay adopt --held` | Adopts every intent that a recorded check found held, with no decision yet | Yes |
| `assay decline INTENT... --reason TEXT` | Records a decision against intents | Yes |
| `assay defer INTENT... --reason TEXT` | Puts intents off for later | Yes |
| `assay specialize INTENT` | Records this codebase's own terms, with `--expectation TEXT`, `--path PATH` (as often as needed) or `--no-paths` | Yes |
| `assay init [--name TEXT] [--description TEXT]` | Describes the codebase and starts its records | Yes |
| `assay resolve` | Settles checks that were made before their commit existed | Yes |
| `assay completions SHELL` | Prints a completion script | No |

Name an intent by its full key, such as
`craftsperson/rust/prefer-fakes-at-boundaries`, or by the end of it when no
other intent ends the same way.

A reason you give is recorded as something this codebase expects. Decisions are
recorded with the name in `git config user.name`.

These options work with every command:

| Option | Meaning |
| --- | --- |
| `--repo DIR` | The codebase. Without it, the git repository of the current folder |
| `--catalogue DIR` | The checkout of the catalogue. `ALLOY_CATALOGUE_DIR` sets it too |
| `--catalogue-revision REV` | The commit of the catalogue to read. Without it, `HEAD` |
| `--working-files` | Reads the catalogue's files as they are on disk |
| `--json` | Prints JSON |

## What `check` runs

The catalogue's `ecosystems.toml` says how to recognize each ecosystem. `check`
runs every check for the ecosystems of the codebase. It leaves out the intents
that the codebase declined or put off, and those that a person said do not
apply. An intent you name is always checked.

The report starts with what matters most: what was adopted and is not held, then
what was adopted and could not be told, then what was adopted and has no check
for this codebase. Nobody looked at those last ones, and the report says so.

Checks run side by side. One that takes longer than `--timeout` seconds (120
when you do not say) is stopped with everything it started.

"Could not tell" has two meanings, and `check` shows which it is:

- The check did its work, found nothing wrong, and cannot show that the code
  holds the intent. The note is what it saw. Its measures are kept.
- The check gave no verdict: it failed, ran out of time, needs a setting, or
  printed something that is not an answer. The report says "No verdict" and the
  reason. Only this one changes the exit code.

The records keep both in the same way, so `assay status` shows both under "Needs
attention".

Full paths on your computer are taken out of what a check says before it is
shown or recorded.

`check --apply` records what was found in place of what was found before. It
records nothing when the code or the catalogue changed while the checks ran.

### What nothing checks

Most intents have no check. `check` and `status` end with how many intents for
this codebase have no check and no decision, so that a short report does not
look like a complete one. `assay status --all` lists them by category. When there
are intents with a check and no recorded result, both commands say so too, and
`--all` lists them apart.

The intents for a codebase are the general ones and those of its ecosystems. A
general intent is left out when an intent for one of the ecosystems specializes
it, because that one stands for it. An intent in a nested ecosystem, such as
`craftsperson/elixir/phoenix/`, needs both ecosystems.

### Exit codes

| Code | Meaning |
| --- | --- |
| 0 | No adopted intent was found not held, and each check of one gave a verdict |
| 1 | An adopted intent is not held |
| 2 | The check of an adopted intent gave no verdict, or the command failed |

A check that found nothing wrong, and cannot show that the intent is held, gave
a verdict, so the code is 0. Read the report to see which intents are held.

When one adopted intent is not held and the check of another gave no verdict,
the code is 1. An intent that the codebase has not adopted never changes the
code. Every other command ends with 0, or with 2 when it fails.

## Settings

Some checks need facts that only a person can state. Write them in `assay.toml`
at the root of the codebase. The file is optional, and `assay` never changes it.

```toml
# Replaces what the catalogue recognizes.
ecosystems = ["rust"]

# Given to the check of this intent, as it is written here.
[check."craftsperson/rust/isolate-functional-core-from-effects"]
business_rule_pattern = "rate|surcharge"
business_rule_minimum_matches = 3
```

A name that no intent or ecosystem has is an error. `assay show INTENT` shows
what its check is given.

## The catalogue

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

## In continuous integration

Check out the catalogue beside the code, and let the exit code decide:

```yaml
- uses: actions/checkout@v5
- uses: actions/checkout@v5
  with:
    repository: your-organization/guidelines
    path: .catalogue
- run: assay check --catalogue .catalogue
```

To use the same catalogue each time, give the second checkout a `ref`.

## JSON

Every report has `report` (the command), `version` (of this format, now 1) and
`assay` (the version of the tool). New fields can appear in version 1. A change
that breaks a reader raises the version.

`check` adds:

| Field | Holds |
| --- | --- |
| `codebase` | `name`, `description`, `has_records` and `revision` |
| `catalogue` | `revision` and `working_files` |
| `ecosystems` | The ecosystems whose checks ran |
| `intents` | Each intent that was checked, with how it stands now |
| `not_checked` | Each adopted intent that nothing here checks, with `why` |
| `left_out` | `key`, `title` and `why`: `declined`, `deferred` or `does_not_apply` |
| `no_record` | Each intent for this codebase with no decision and nothing found, with `key`, `title`, `category` (or `null`) and `why`: `no_check` or `no_result` |
| `applied`, `files` | Whether it wrote, and the record files it wrote or would write |
| `exit_code` | The exit code |

A revision is `{"at": COMMIT}`, or `{"next_after": COMMIT}` when there were
changes not yet committed, or `null` with no history.

Each intent has:

| Field | Holds |
| --- | --- |
| `key`, `title` | Its name |
| `group` | `adopted_not_held`, `adopted_could_not_tell`, `adopted_not_checked`, `undecided_not_held`, `undecided_could_not_tell`, `undecided_held`, `adopted_held`, `does_not_apply` or `set_aside` |
| `standing`, `sentence` | How it stands, in a word and in a sentence |
| `needs_recheck` | True when it rests on older check code |
| `decision` | `choice`, `by` and `on`, or `null` |
| `expectations`, `paths` | This codebase's own terms |
| `observation` | `found`, `by`, `at`, `revision`, `catalogue_revision`, `required`, `note`, `measures`, `findings`, `doubts` and `pointer_notes`, or `null` |
| `gave_verdict` | In `check` only. False when the check failed, ran out of time, needs a setting or gave no valid answer |
| `replaces` | In `check` only. The earlier observation in a sentence, or `null` |

`standing` is `held`, `held_undecided`, `not_held`, `drifted`, `could_not_tell`,
`not_checked`, `intent_changed`, `deferred`, `declined`, `does_not_apply` or
`no_record`. `found` is `held`, `not_held`, `could_not_tell` or
`does_not_apply`.

`status` gives `codebase`, `catalogue`, `intents` and `no_record`. There, `group`
is `needs_attention`, `held`, `not_checked`, `set_aside` or `does_not_apply`.
`no_record` is the whole list with or without `--all`, and `null` when it is not
known what the codebase is written in.
`show` gives one `intent` with its reasons, its `evidence` and the `settings` of
its check. The commands that write give what changed, with `applied` and
`files`.

Errors are text on standard error in every case.

## Install

`assay` comes with `alloy` and [`smelt`](../smelt/README.md), in the same release and with the same version:

```bash
brew install svetzal/tap/alloy
```

From a checkout of this repository:

```bash
cargo install --locked --path apps/assay
```

Windows is built and not tested. The checks in a catalogue are programs that
start with `#!`, which Windows does not run by itself.
