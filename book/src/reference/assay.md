# `assay`

`assay` checks whether a codebase's code holds its engineering intents, and
keeps what it finds in the repository's `.intent/` folder.

It works beside the code. It needs git and a checkout of the catalogue of
intents. It uses no server, no login, no model and no network. A check that the
catalogue holds can need more, such as Python or a compiler. A check that names
[rules of a linter](../guide/linters.md#rules-of-a-linter) needs nothing more.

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
| `assay adopt --all` | Adopts every intent for this codebase that has no decision, with a check or without | Yes |
| `assay decline INTENT... --reason TEXT` | Records a decision against intents | Yes |
| `assay defer INTENT... --reason TEXT` | Puts intents off for later | Yes |
| `assay specialize INTENT` | Records this codebase's own terms, with `--expectation TEXT`, `--path PATH` (as often as needed) or `--no-paths` | Yes |
| `assay init [--name TEXT] [--description TEXT]` | Describes the codebase and starts its records | Yes |
| `assay resolve` | Settles checks that were made before their commit existed | Yes |
| `assay validate` | Says whether a catalogue can be used, for people who edit one | No |
| `assay calibrate [CHECK...]` | Says whether the checks of a catalogue find what their fixtures say, for people who write them. `--language LANGUAGE` tries one language pack | No |
| `assay completions SHELL` | Prints a completion script | No |

Name an intent by its full key, such as
`craftsperson/rust/prefer-fakes-at-boundaries`, or by the end of it when no
other intent ends the same way.

A reason you give is recorded as something this codebase expects. Decisions are
recorded with the name in `git config user.name`.

When you change a decision, such as adopting an intent that was declined, everything
this codebase expected under the earlier decision is taken out, because it can argue
against the new one. That includes what you added with `specialize --expectation`. The
plan names each one, as "No longer expected here", before you write it with `--apply`.
Paths, costs and a strategy of this codebase's own stay, and git keeps the history. The
same decision with another reason adds that reason to the ones there.

These options work with every command:

| Option | Meaning |
| --- | --- |
| `--repo DIR` | The codebase. Without it, the git repository of the current folder |
| `--catalogue DIR` | The checkout of the catalogue. `ALLOY_CATALOGUE_DIR` sets it too |
| `--catalogue-revision REV` | The commit of the catalogue to read. Without it, `HEAD`, and for `validate` and `calibrate` the files on disk |
| `--working-files` | Reads the catalogue's files as they are on disk. `validate` and `calibrate` do so anyway |
| `--json` | Prints JSON |

`check` and `calibrate` take `--timeout SECONDS`, which is how long one run of a check may take
before it is stopped. Without it, that is 120.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Nothing that the codebase adopted got worse |
| 1 | An adopted intent is broken: it is not held, and it was held before or the last recorded check could not tell |
| 2 | The check of an adopted intent that was held before gave no verdict, or the command failed |

What was held before, and what the last check found, is read from the records in `.intent/`,
of the intent as it is asked now. These do not change the code, and the report names them:

- An adopted intent that is not held, when no record says that it ever was.
- An adopted intent whose check gave no verdict, when no record says that it was held.
- An adopted intent that asks something else than when it was last checked.

So a new project can adopt every intent and still have a build that passes. An intent
starts to count when `assay check --apply` records that it is held, or that its check could
not tell, and the records are committed.

An intent that was held stays broken until a check finds it held again or finds no fault.
Recording that it is not held does not end that. It is different for a check that only
looks for faults, which never says "held". A fault that it newly finds gives 1 until somebody
records it with `--apply`. After that the code is 0, because no record says that the intent was
ever held.

A check that found nothing wrong, and cannot show that the intent is held, gave
a verdict, so the code is 0. The report says how many intents are held, and the JSON
says which.

When one adopted intent gives 1 and another gives 2, the code is 1. An intent that the codebase has not adopted never changes the
code. [`validate`](../guide/editing-a-catalogue.md#exit-codes-of-validate) and
[`calibrate`](../guide/editing-a-catalogue.md#exit-codes-of-calibrate) have their own codes. Every other command
ends with 0, or with 2 when it fails.

## Settings

Some checks need facts that only a person can state. Write them in `assay.toml`
at the root of the codebase. The file is optional, and `assay` never changes it.

```toml
# No projects are looked for in these folders.
leave_out = ["prototypes"]

# Given to the check of this intent, as it is written here.
[check."craftsperson/rust/isolate-functional-core-from-effects"]
business_rule_pattern = "rate|surcharge"
business_rule_minimum_matches = 3
```

A name that no intent has is an error. `assay show INTENT` shows what its check is
given. A check gets the same settings for every project.

`leave_out` names folders by their path from the root. It is an error when one does
not exist, is not inside the codebase, or is the root. It stops `assay` from
finding projects there and nothing more: a check that runs on a project around the
folder still reads the files in it. That covers a check of the rules of a linter.

When the catalogue does not recognize what a codebase is written in, or is wrong
about it, say so yourself:

```toml
ecosystems = ["rust"]
```

The whole codebase is then one project at its root, and nothing is looked for. A
name that the catalogue does not have is an error. So is `leave_out` in the same
file, because there is nothing left for it to do.

An empty list, `ecosystems = []`, says that no ecosystem of the catalogue fits. Only
the general intents are then for the codebase. `check` runs no checks, because each
check is for an ecosystem, and `check` and `status` count the general intents with no
record as intents with no check.

## JSON

Every report has `report` (the command), `version` (of this format, now 1) and
`assay` (the version of the tool). New fields can appear in version 1. A change
that breaks a reader raises the version.

`check` adds:

| Field | Holds |
| --- | --- |
| `codebase` | `name`, `description`, `has_records` and `revision` |
| `catalogue` | `revision` and `working_files` |
| `ecosystems` | The ecosystems whose checks ran, of all projects together |
| `projects` | Each project, with its `folder` (`.` for the root) and its `ecosystems`. Those that a project around it has are listed too, and their checks ran there |
| `intents` | Each intent that was checked, with how it stands now |
| `not_checked` | Each adopted intent that nothing here checks, with `why` and `looked_at_through` |
| `left_out` | `key`, `title` and `why`: `declined`, `deferred`, `does_not_apply` or `retired`. Only intents with a check for this codebase are here |
| `no_record` | Each intent for this codebase with no decision and nothing found, with `key`, `title`, `category` (or `null`) and `why`: `no_check` or `no_result` |
| `applied`, `files` | Whether it wrote, and the record files it wrote or would write |
| `exit_code` | The exit code |

A revision is `{"at": COMMIT}`, or `{"next_after": COMMIT}` when there were
changes not yet committed, or `null` with no history.

Each intent has:

| Field | Holds |
| --- | --- |
| `key`, `title` | Its name |
| `group` | `adopted_not_held` (broken or not held yet), `adopted_could_not_tell`, `adopted_not_checked`, `undecided_not_held`, `undecided_could_not_tell`, `undecided_held`, `adopted_held`, `does_not_apply` or `set_aside` |
| `standing`, `sentence` | How it stands, in a word and in a sentence |
| `needs_recheck` | True when it rests on older check code. Never true when a person said what was found, or when the intent is retired |
| `decision` | `choice`, `by` and `on`, or `null` |
| `expectations`, `paths` | This codebase's own terms |
| `observation` | `found`, `by`, `at`, `revision`, `catalogue_revision`, `required`, `note`, `measures`, `findings`, `doubts` and `pointer_notes`, or `null` |
| `gave_verdict` | In `check` only. False when the check failed, ran out of time, needs a setting or gave no valid answer |
| `to_judge` | In `check` only. What a person has to judge: each with `text` and `locations`, which have a `path` from the root of the codebase and a `line` or `null`. It is the whole list, and empty when there is nothing to judge |
| `replaces` | In `check` only. The earlier observation in a sentence, or `null` |
| `looked_at_through` | In `not_checked` of `check`, and in `status` and `show`. The intents that specialize this one and were checked here, when it has no check of its own here: each with `key` and `standing`, faults first. Empty when there are none, and `null` when it is not known what the codebase is written in |

`standing` is `held`, `held_undecided`, `not_held`, `drifted`, `could_not_tell`,
`not_checked`, `intent_changed`, `deferred`, `declined`, `does_not_apply` or
`no_record`. `found` is `held`, `not_held`, `could_not_tell` or
`does_not_apply`.

What `looked_at_through` names covers only a part of the intent. It does not change its
`standing`, its `group` or the exit code. An intent is never held because of it.
[Check your code](../guide/checking-code.md#intents-without-a-check) says more.

`status` gives `codebase`, `catalogue`, `intents` and `no_record`. There, `group`
is `needs_attention`, `held`, `not_checked`, `set_aside` or `does_not_apply`. What a
tool found held or not to apply with older check code is in `needs_attention`. What a
person found stays where it is, whatever the check code is now. An intent that is
[retired](../guide/checking-code.md) and not adopted is in `set_aside`, or in
`does_not_apply`, whatever was found of it.
`no_record` is the whole list with or without `--all`, and `null` when it is not
known what the codebase is written in.
`show` gives one `intent` with its reasons, its `evidence` and the `settings` of
its check. A piece of `evidence` has `description`, `kind`, `required`, `language`,
`run`, `tool`, `rules`, `pack` and `runs_here`. `pack` is the language pack that the check
is from, and `null` when it is from the record of the intent. `rules` is empty when there are none, and the
other fields are `null` when the record does not have them. `validate` and `calibrate` are described below. The commands that write give what changed, with `applied` and
`files`.

`adopt`, `decline` and `defer` give each intent they change in `changed`. It has the
fields of an intent, as it stands after the decision, and:

| Field | Holds |
| --- | --- |
| `before` | How it stood before the decision, in a sentence |
| `no_longer_expected` | What this codebase expected under the earlier decision and does not any more. Empty when nothing was taken out |

`validate` gives:

| Field | Holds |
| --- | --- |
| `catalogue` | `folder`, `revision` and `working_files` |
| `examined` | How many `records`, `checks` and `ecosystems` were looked at, how many `claims` when there are claim files, and how many `packs` when there are language packs |
| `valid` | True when there are no problems |
| `problems` | Each with `file` (from the root of the catalogue), `field` (`null` when it is about the whole file), `problem` and `fix`. They are sorted by file |
| `exit_code` | The exit code |

`calibrate` gives:

| Field | Holds |
| --- | --- |
| `catalogue` | `folder`, `revision` and `working_files` |
| `tried` | How many `checks` were looked at, in how many language `packs` |
| `calibrated` | True when every row is `ok` |
| `rows` | Every row, right or wrong. The order is the same each time |
| `exit_code` | The exit code |

A row is about a check on one arm of a fixture set, about a check as a whole, or about an
`expected.json` that cannot be read. Each has:

| Field | Holds |
| --- | --- |
| `language` | The language pack |
| `check`, `run` | The name of the check, and its path in the catalogue. `run` is `null` when there is no such file, and both are `null` when the row is about an `expected.json` |
| `fixture`, `arm` | The fixture set and the arm. Both are `null` when the row is about the check as a whole |
| `expected`, `found` | `held`, `not_held`, `no_fault`, `does_not_apply` or `no_verdict`. `expected` is `null` when the fixture does not say enough to tell. Both are `null` when nothing was to be run |
| `identical` | True when both runs printed the same, and `null` when there were not two |
| `ok` | True when there are no problems |
| `problems` | What is wrong, each in a sentence |

Errors are text on standard error in every case.
