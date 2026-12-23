# `assay`

`assay` checks whether a codebase's code holds its engineering intents, and
keeps what it finds in the repository's `.intent/` folder.

It works beside the code. It needs git and a checkout of the catalogue of
intents. It uses no server, no login, no model and no network. A check that the
catalogue holds can need more, such as Python or a compiler. A check that names
[rules of a linter](#rules-of-a-linter) needs nothing more.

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

To start a project on every intent of the team, see
[Start a new project](#start-a-new-project).

[`smelt`](../smelt/README.md) turns what you decided into guidance for coding
agents.

A command that writes shows its plan and stops, until you add `--apply`.
Commit the `.intent/` folder, and do not edit it by hand.

### Start a new project

```bash
assay init --name "Rate card" --apply
assay adopt --all                         # see every intent for this codebase
assay adopt --all --apply                 # adopt them
assay decline KEY --reason "Why it does not fit" --apply
smelt write --apply                       # guidance for coding agents
```

`--all` takes every intent that is [for this codebase](#what-nothing-checks) and has
no decision, whether it has a check or not. The plan lists them by category.

- An intent with the status `deprecated`, `contradicted` or `superseded` is not taken,
  and `--held` does not take one either. You can still adopt it by name.
- What you adopted, declined or put off stays as it is. So does an intent that a
  person said does not apply. A check that found that an intent does not apply
  decided nothing, so that intent is adopted: a new project has no tests yet.
- You can decline an intent before you adopt the rest, or after.
- When the catalogue has grown, run it again. It shows and adopts only what is new.
- Add the first file of your language, such as `Cargo.toml` or `mix.exs`, before you
  run it. Without one, `assay` cannot tell the language, says so, and takes only the
  general intents. Run it again when the file is there.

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
| `--catalogue-revision REV` | The commit of the catalogue to read. Without it, `HEAD`, and for `validate` the files on disk |
| `--working-files` | Reads the catalogue's files as they are on disk. `validate` does so anyway |
| `--json` | Prints JSON |

## What `check` runs

The catalogue's `ecosystems.toml` says how to recognize each ecosystem. `check`
runs every check for the ecosystems of the codebase, on each
[project](#projects) that has them. It leaves out the intents that the codebase
declined or put off, and those that a person said do not apply. It also leaves out an
intent that is retired: its status is `deprecated`, `contradicted` or `superseded`, and
the codebase has not adopted it. An intent you name is always checked.

The report starts with what matters most, each with its details:

1. What was adopted and is not held.
2. What was adopted and whose check gave no verdict.
3. What was adopted and has no check for this codebase. Nobody looked at those, and
   the report says so.
4. What is not decided and is not held, and then what is not decided and whose check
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
  reason. Only this one changes the exit code.

The records keep both in the same way, so `assay status` shows both under "Needs
attention". The places to judge are not recorded. They belong to the run, and the note
says the same in words.

Full paths on your computer are taken out of what a check says before it is
shown or recorded.

`check --apply` records what was found in place of what was found before. It
records nothing when the code or the catalogue changed while the checks ran.

### Checks for each language

An intent for one ecosystem, such as `craftsperson/rust/no-panic`, names its checks in its
own `evidence`. A general intent, such as `craftsperson/say-why`, does not. The
[language packs](#language-packs) of the catalogue say how each language is checked for
it. `assay show INTENT` lists every check of an intent, and says which pack it is from:

```text
  Each public item says why.
    Required. Checked by packs/rust/checks/say-why.sh, for rust, from the rust pack. It runs here.
```

### Rules of a linter

The evidence of an intent can name a program of the catalogue, with `run`. It can also
name rules of a standard linter. So can an entry of a language pack:

```toml
evidence = [
  { type = "lint", language = "rust", tool = "clippy", rules = ["unwrap_used", "panic"], description = "No unwrap and no panic outside tests.", required = true },
]
```

An entry is such a check when it has `tool` and `rules`. Its `type` can be any word.

`assay` reads the settings of the codebase to see whether they switch the rules on. It
never runs the linter and never builds the code. It can read the settings of
[`biome`](#biome), [`clippy`](#clippy) and [`credo`](#credo). Any other `tool` gives no
verdict, and the report says which tools it can read.

With the settings of a linter, `assay` never says "held". They do not show whether the
code passes, or where the code switches a rule off. The best answer is that nothing was
found wrong.

Rules that are on do little when nothing runs the linter. So `assay` looks for a line
that runs it in `.github/workflows/` and `.hone-gates.json`, at the root of the
codebase. It reads one line at a time, so it does not see a flag on the line after, and
it does not count a comment. When it finds no such line, it asks a person whether
something runs the linter. That is never a fault, because the gate can be somewhere that
`assay` does not look.

#### Biome

```toml
evidence = [
  { type = "lint", language = "typescript", tool = "biome", rules = ["suspicious/noExplicitAny"], description = "No type is any.", required = true },
]
```

A rule is `group/rule`, as in the settings of Biome. A name in another form gives no
verdict, and the reason says so.

For `biome`, `assay` looks at the settings nearest to the folder of the project, in it or
above it, and at those in every folder below it, but not in the folders that are
[not looked in](#projects). It puts them together as Biome 2.5 does:

- The settings are in `biome.json`, `biome.jsonc`, `.biome.json` or `.biome.jsonc`. When
  a folder has more than one, the first of these counts.
- Settings in a folder below others start from the defaults of Biome. With
  `"extends": "//"` they start from the nearest settings above them.
- `extends` with a list puts those files first, in order, and the file itself last. What
  such a file extends itself does not count.
- One word for a group, such as `"suspicious": "off"`, takes the place of all that an
  earlier file said in that group.

A rule is on when settings name it with a level other than `off`, as `"warn"` or as
`{ "level": "warn" }`. A preset, `recommended`, a group or a domain can switch it on too.
Which rules those hold changes with the version of Biome, so `assay` asks a person to
name the rule.

| What it sees | What it says |
| --- | --- |
| The linter, the rule or its group is off, or `recommended` is `false` or `preset` is `"none"` and nothing switches the rule on | Not held. The note names the file, and what to add |
| There are no settings, and no `package.json` in the project or around it lists `@biomejs/biome` | Not held. The note says which `package.json` |
| No settings name a rule, and nothing switches it off | Nothing was found wrong. Biome decides, so it asks a person to name the rule |
| Every rule is named and on | Nothing was found wrong |
| An override switches a rule off, or is the only place that switches it on | Nothing was found wrong. It asks a person about the files of the override, which it names |
| Settings extend a package, or a file that is not in the codebase | No verdict. The reason names both |
| A file has a mistake in it, or a level that Biome does not have | No verdict. The reason names the file |
| A file that ends in `.json` has a comment | No verdict. Biome 2.5 can ignore the whole file and say nothing. Take the comment out, or call the file `biome.jsonc` |
| A file has `root: false`, and nothing above it is the root | No verdict. Biome ignores the file when it runs in that folder |

These are not read: which files `files.includes` and `linter.includes` leave out, options
on a command line such as `--only`, `--skip` and `--config-path`, settings above the
codebase, and comments in the source that switch a rule off.

A line that runs Biome has `biome check`, `biome ci` or `biome lint` in it.
`biome format` does not count, nor does the name of a step. `assay` also follows a script,
such as `bun run lint`, `npm test` or `yarn lint`, into the `scripts` of the
`package.json` in the folder of the project and in the folders above it, and on into the
scripts that those call. It does not know in which folder a line runs, and it does not
see what a runner of many packages, such as Turborepo, starts. `bun test` is no script.

`assay` also asks a person:

- whether a warning stops a change, when a rule is at `warn` or `on` and no line that runs
  Biome has `--error-on-warnings`. Biome passes in spite of a warning. The level that `on`
  gives is for Biome to say, and it is a warning for many rules
- whether a finding stops a change, when a rule is at `info`. Biome passes in spite of it,
  also with `--error-on-warnings`
- whether a rule is in a domain that is set to `none`, because that switches off a rule
  that is named too
- whether a rule is for another language, when `javascript.linter` is off

#### Clippy

For `clippy`, it looks at every `Cargo.toml` with a `[package]`, in the folder of the
project and below it, but not in the folders that are [not looked in](#projects). The
levels of a package are those in its own `[lints.clippy]`. With `workspace = true`
under `[lints]`, they are those in `[workspace.lints.clippy]` of the nearest workspace
around it.

A rule is on when that table sets it, by its name, to `warn`, `deny` or `forbid`. A
name can have `-` or `_`. These are not read:

- a group of rules, such as `all` or `restriction`, because which rules a group holds
  changes with the version of Clippy. Name each rule that carries an intent
- attributes in the source, such as `#![deny(clippy::panic)]` and `#[allow(...)]`
- flags on a command line, and `clippy.toml`

| What it sees | What it says |
| --- | --- |
| A package sets a rule to `allow`, or does not set it | Not held. The note says which rule in which `Cargo.toml`, and what to add |
| Every package has every rule on | Nothing was found wrong |
| There is no package | Does not apply |
| A `Cargo.toml` cannot be read | No verdict. The reason names the file |

A line that runs Clippy has `cargo clippy` in it. When a rule is only at `warn`, and no
such line has `-D warnings`, `-Dwarnings` or `--deny warnings`, `assay` asks whether a
warning stops a change.

#### Credo

```toml
evidence = [
  { type = "lint", language = "elixir", tool = "credo", rules = ["Credo.Check.Readability.PredicateFunctionNames"], description = "Names of predicates end in a question mark.", required = true },
]
```

A rule is the full name of a check of Credo, written just as in `.credo.exs`.

For `credo`, `assay` looks at every folder with a `mix.exs`, in the folder of the project
and below it, but not in the folders that are [not looked in](#projects). For each, it
puts together the `.credo.exs` and `config/.credo.exs` of every folder from the root of
the codebase down to that one, as Credo 1.7 does. A later file goes over an earlier one.
Only the configuration with the name `default` counts. The apps of an umbrella that have
the same files are told about once.

- `checks:` with a list, or `extra:` in a map, adds to what was there.
- `enabled:` takes the place of everything before it, the defaults of Credo too. Credo
  does not look at `extra:` beside it.
- `disabled:`, or `{Check, false}`, switches a check off.

These files are Elixir code, and `assay` does not run it. It reads what is written out in
full. Code in `files:`, `requires:` or the params of a check does not matter. Code that
works out the checks themselves gives no verdict, and neither does an `alias`, because
it changes what a name stands for.

| What it sees | What it says |
| --- | --- |
| A file switches a rule off, or `enabled:` does not have it | Not held. The note names the file, and the entry to add |
| There is no `.credo.exs`, and no `mix.exs` of the project or around it lists `credo` | Not held. The note says which `mix.exs` |
| No file names a rule, and none has `enabled:` | Nothing was found wrong. The defaults of Credo decide, and those change with its version, so it asks a person to name the rule |
| Every rule is named and on | Nothing was found wrong |
| There is no `mix.exs` | Does not apply |
| A file has a syntax error, or code where a value is needed | No verdict. The reason names the file and the line of the code |

These are not read: what a plugin of Credo sets, a `.credo.exs` above the codebase, flags
such as `--checks` or `--config-name`, and comments in the source that switch a check off.

A line that runs Credo has `credo` right after `mix`, or after a program with a name that
ends in `mix`, such as `scripts/recovery-mix`. `mix do` counts too. The name of a step
does not, nor does a command that checks nothing, such as `mix credo gen.config`. An
alias of Mix that runs Credo is not seen. `assay` also asks a person:

- whether findings of low priority are reported, when no such line has `--strict`,
  `--all-priorities` or `-A`, and the settings do not have `strict: true`
- whether a finding stops a change, when the entry of a rule has `exit_status: 0`

#### Together with a program

An intent can have both kinds of check. They are put together like any two checks of
one intent, so with rules of a linter the best answer is that nothing was found wrong.
What [`assay.toml`](#settings) gives the check of an intent goes to its programs only.

### Projects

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
- the folders that [`leave_out`](#settings) names

Beside each other, two projects of one ecosystem are both checked. An intent is
then held only when every project that it applies to holds it. What is said about a
project below the root starts with its folder, such as "In apps/web: there are no
tests.", and places are always given from the root of the codebase. Counts of one
name are added up. A yes in one project and a no in another are left out.

### What nothing checks

Most intents have no check. `check` and `status` end with how many intents for
this codebase have no check and no decision, so that a short report does not
look like a complete one. `assay status --all` lists them by category. When there
are intents with a check and no recorded result, both commands say so too, and
`--all` lists them apart.

The intents for a codebase are those for any of its projects. For one project, they
are the general intents and those of its ecosystems. A general intent is left out
when an intent for one of those ecosystems specializes it, because that one stands
for it. With a project in Rust and another in Elixir, a general intent that only an
intent for Rust specializes is still listed, for the one in Elixir. An intent in a
nested ecosystem, such as `craftsperson/elixir/phoenix/`, needs both ecosystems in
one project. An intent with the status `deprecated`, `contradicted` or `superseded`
is for no codebase, stands for nothing and is not in these lists. `check` runs a check of
one only when the codebase has adopted it, or when you name it.

### Exit codes

| Code | Meaning |
| --- | --- |
| 0 | No adopted intent was found not held, and each check of one gave a verdict |
| 1 | An adopted intent is not held |
| 2 | The check of an adopted intent gave no verdict, or the command failed |

A check that found nothing wrong, and cannot show that the intent is held, gave
a verdict, so the code is 0. The report says how many intents are held, and the JSON
says which.

When one adopted intent is not held and the check of another gave no verdict,
the code is 1. An intent that the codebase has not adopted never changes the
code. `validate` has [its own codes](#exit-codes-of-validate). Every other command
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

## Editing a catalogue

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

### Claims that stand on their own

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

### Language packs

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

The folder of a pack can also hold the records of its language, their checks and the samples
that the checks are tried on:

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

### Exit codes of `validate`

| Code | Meaning |
| --- | --- |
| 0 | The catalogue can be used |
| 1 | It has problems |
| 2 | It could not be looked at: there is no catalogue, it has no records, or a folder cannot be read |

### In the catalogue's continuous integration

```yaml
- uses: actions/checkout@v5
- run: assay validate --catalogue .
```

Install `assay` before this step, as [below](#install).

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
| `ecosystems` | The ecosystems whose checks ran, of all projects together |
| `projects` | Each project, with its `folder` (`.` for the root) and its `ecosystems`. Those that a project around it has are listed too, and their checks ran there |
| `intents` | Each intent that was checked, with how it stands now |
| `not_checked` | Each adopted intent that nothing here checks, with `why` |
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
| `group` | `adopted_not_held`, `adopted_could_not_tell`, `adopted_not_checked`, `undecided_not_held`, `undecided_could_not_tell`, `undecided_held`, `adopted_held`, `does_not_apply` or `set_aside` |
| `standing`, `sentence` | How it stands, in a word and in a sentence |
| `needs_recheck` | True when it rests on older check code. Never true when a person said that the intent does not apply |
| `decision` | `choice`, `by` and `on`, or `null` |
| `expectations`, `paths` | This codebase's own terms |
| `observation` | `found`, `by`, `at`, `revision`, `catalogue_revision`, `required`, `note`, `measures`, `findings`, `doubts` and `pointer_notes`, or `null` |
| `gave_verdict` | In `check` only. False when the check failed, ran out of time, needs a setting or gave no valid answer |
| `to_judge` | In `check` only. What a person has to judge: each with `text` and `locations`, which have a `path` from the root of the codebase and a `line` or `null`. It is the whole list, and empty when there is nothing to judge |
| `replaces` | In `check` only. The earlier observation in a sentence, or `null` |

`standing` is `held`, `held_undecided`, `not_held`, `drifted`, `could_not_tell`,
`not_checked`, `intent_changed`, `deferred`, `declined`, `does_not_apply` or
`no_record`. `found` is `held`, `not_held`, `could_not_tell` or
`does_not_apply`.

`status` gives `codebase`, `catalogue`, `intents` and `no_record`. There, `group`
is `needs_attention`, `held`, `not_checked`, `set_aside` or `does_not_apply`. What a
tool found held or not to apply with older check code is in `needs_attention`. What a
person said does not apply stays in `does_not_apply`.
`no_record` is the whole list with or without `--all`, and `null` when it is not
known what the codebase is written in.
`show` gives one `intent` with its reasons, its `evidence` and the `settings` of
its check. A piece of `evidence` has `description`, `kind`, `required`, `language`,
`run`, `tool`, `rules`, `pack` and `runs_here`. `pack` is the language pack that the check
is from, and `null` when it is from the record of the intent. `rules` is empty when there are none, and the
other fields are `null` when the record does not have them. `validate` is described below. The commands that write give what changed, with `applied` and
`files`.

`validate` gives:

| Field | Holds |
| --- | --- |
| `catalogue` | `folder`, `revision` and `working_files` |
| `examined` | How many `records`, `checks` and `ecosystems` were looked at, how many `claims` when there are claim files, and how many `packs` when there are language packs |
| `valid` | True when there are no problems |
| `problems` | Each with `file` (from the root of the catalogue), `field` (`null` when it is about the whole file), `problem` and `fix`. They are sorted by file |
| `exit_code` | The exit code |

Errors are text on standard error in every case.

## Install

`assay` comes with [`smelt`](../smelt/README.md), in the same release and with the same version:

```bash
brew install svetzal/tap/alloy
```

From a checkout of this repository:

```bash
cargo install --locked --path apps/assay
```

Windows is built and not tested. The checks in a catalogue are programs that
start with `#!`, which Windows does not run by itself.
