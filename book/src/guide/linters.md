# Use the rules of a linter

An intent does not need a check of its own when a linter has a rule for it. The catalogue
names the rule, and `assay` looks at whether your projects switch it on and run the linter.

## Rules of a linter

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
[`biome`](#biome), [`clippy`](#clippy), [`credo`](#credo), [`ruff`](#ruff) and
[`rustc`](#rustc). Any other `tool` gives no verdict, and the report says which tools it can
read.

With the settings of a linter, `assay` never says "held". They do not show whether the
code passes, or where the code switches a rule off. The best answer is that nothing was
found wrong.

Rules that are on do little when nothing runs the linter. So `assay` looks for a line
that runs it in `.github/workflows/` and `.hone-gates.json`, at the root of the
codebase. It reads one line at a time, so it does not see a flag on the line after, and
it does not count a comment. When it finds no such line, it asks a person whether
something runs the linter. That is never a fault, because the gate can be somewhere that
`assay` does not look.

### Biome

```toml
evidence = [
  { type = "lint", language = "typescript", tool = "biome", rules = ["suspicious/noExplicitAny"], description = "No type is any.", required = true },
]
```

A rule is `group/rule`, as in the settings of Biome. A name in another form gives no
verdict, and the reason says so.

For `biome`, `assay` looks at the settings nearest to the folder of the project, in it or
above it, and at those in every folder below it, but not in the folders that are
[not looked in](checking-code.md#projects). It puts them together as Biome 2.5 does:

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

### Clippy

For `clippy`, it looks at every `Cargo.toml` with a `[package]`, in the folder of the
project and below it, but not in the folders that are [not looked in](checking-code.md#projects). The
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
| A package [forbids unsafe code](#when-a-package-forbids-unsafe-code), and the rule is only about that | Nothing was found wrong there. The note says why |
| Every package has every rule on | Nothing was found wrong |
| There is no package | Does not apply |
| A `Cargo.toml` cannot be read | No verdict. The reason names the file |

A line that runs Clippy has `cargo clippy` in it. When a rule is only at `warn`, and no
such line has `-D warnings`, `-Dwarnings` or `--deny warnings`, `assay` asks whether a
warning stops a change.

#### When a package forbids unsafe code

Some rules only judge unsafe code: `undocumented_unsafe_blocks` of Clippy, and
`unsafe_attr_outside_unsafe` and `unsafe_op_in_unsafe_fn` of [rustc](#rustc). A package
that has none can say so, and does not have to set them:

```toml
[lints.rust]
unsafe_code = "forbid"
```

The compiler then refuses unsafe code, so these rules have nothing to judge there, even
when one is set to `allow`. The setting counts in `[workspace.lints.rust]` too, for the
packages that take their lints from the workspace. `deny` does not count, because an
`#[allow]` in the source can undo it. Nothing in the source can undo `forbid`.

When this settles every rule that an intent asks for, in every package, `assay` does not
ask whether Clippy runs. It looks for a line that [runs rustc](#rustc), because anything
that compiles the code refuses the unsafe code in it.

### Credo

```toml
evidence = [
  { type = "lint", language = "elixir", tool = "credo", rules = ["Credo.Check.Readability.PredicateFunctionNames"], description = "Names of predicates end in a question mark.", required = true },
]
```

A rule is the full name of a check of Credo, written just as in `.credo.exs`.

For `credo`, `assay` looks at every folder with a `mix.exs`, in the folder of the project
and below it, but not in the folders that are [not looked in](checking-code.md#projects). For each, it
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

### Ruff

```toml
evidence = [
  { type = "lint", language = "python", tool = "ruff", rules = ["B006", "ANN401"], description = "No default value is shared between calls, and no type is Any.", required = true },
]
```

A rule is the full code of a rule of Ruff. Its name, such as `mutable-parameter-default`,
is good too, and a few new rules have no code. The report uses the code. The start of a
code, such as `B`, is no rule here, and gives no verdict.

For `ruff`, `assay` looks at the settings nearest to the folder of the project, in it or
above it, and at those in every folder below it, but not in the folders that are
[not looked in](checking-code.md#projects). It works out what they do as Ruff 0.17 does:

- The settings are in `.ruff.toml`, `ruff.toml`, or `pyproject.toml` under `[tool.ruff]`.
  When a folder has more than one, the first of these counts. A `pyproject.toml` without
  `[tool.ruff]` does not count.
- The nearest settings are not put together with those further out, unless they name them
  with `extend`. Then the file itself goes over the one that it extends, and that one can
  extend another. A `select` puts aside all that the other file selects and ignores.
- `select` and `extend-select` switch rules on, and `ignore` and `extend-ignore` switch
  them off. Each takes a code, the start of one, or `ALL`. The longest one that is about a
  rule decides, and `ignore` wins when two are as long. So `select = ["B006"]` goes over
  `ignore = ["B"]`.
- These settings can be under `lint`, or in the older place outside it. A list under `lint`
  takes the place of the list with the same name outside it, so move the older one there
  before you add to it.
- With no `select`, the rules count that Ruff has on by itself.
- A rule in preview needs `preview = true`. With that, settings can also use the names of
  rules and of categories, such as `suspicious`, and other rules are on by themselves.
- A `convention` for docstrings switches off some rules that `D` takes in, unless the
  settings name them in full. Of `D203` and `D211`, and of `D213` and `D212`, Ruff leaves
  out the first when both are on.

Which rules there are, and which are on by themselves, are those of Ruff 0.17. `assay` does
not look at which version a project uses. This matters more than for other linters: Ruff had
59 rules on by itself before version 0.16, and has had about 400 since. So when only that
switches a rule on, `assay` asks a person to name it. Name a rule in the settings, and its
verdict does not depend on the version.

| What it sees | What it says |
| --- | --- |
| `ignore` or `extend-ignore` switches a rule off | Not held. The note names the file and what ignores the rule, and the finding has the line |
| Nothing selects a rule, and Ruff has it off by itself | Not held. The note says what to add, and where |
| A rule needs preview mode, or a convention or another rule switches it off | Not held. The note says which |
| There are no settings, and nothing in the codebase has Ruff | Not held. The note says which `pyproject.toml` to add it to |
| No setting is about a rule, and Ruff has it on by itself | Nothing was found wrong. It asks a person to name the rule |
| Every rule is switched on | Nothing was found wrong |
| `per-file-ignores` or `extend-per-file-ignores` leave a rule out for some files | Nothing was found wrong. It asks a person whether that is right, and names the patterns |
| There are settings in some folders only, and Ruff has a rule off by itself | Nothing was found wrong. It asks a person whether there is Python code in the other folders |
| Settings extend a file that is outside the codebase, is not there, or has `~` or `$` in its name | No verdict. The reason names both |
| A file has a mistake in it, or uses the name of a rule without `preview = true` | No verdict. The reason names the file |

A rule that is off for tests only is common, and often right. `assay` asks about it as it
does about an override of [Biome](#biome), and it is never a fault. It does not guess which
patterns are tests.

When there are no settings, a project has Ruff when a `pyproject.toml` in it or around it
lists `ruff` among its dependencies, for any tool, or when `requirements.txt`,
`requirements-dev.txt` or `dev-requirements.txt` does. A line that runs Ruff, or a hook of
pre-commit, is enough too.

These are not read: which files `include`, `exclude` and `extend-exclude` leave out, options
on a command line such as `--extend-select` and `--config`, settings above the codebase or
in the home folder, `required-version`, and comments in the source that switch a rule off. A
code or a name in the settings that Ruff 0.17 does not know is passed over.

A line that runs Ruff has `ruff check` in it, also after `uv run`, `uvx`, `poetry run` or
`python -m`, and with a version, as in `uvx ruff@0.17.8 check`. `ruff format` does not count,
nor does the name of a step. A line with `--select` or `--isolated` does not count either,
because it does not go by the settings. `assay` also follows `pre-commit run`, `prek run` and
the action `pre-commit/action` into `.pre-commit-config.yaml` at the root of the codebase, to
a hook with the id `ruff-check` or `ruff`, or one that runs `ruff check`. It does not follow
`make`, `just`, `tox`, `nox` or `hatch`, and it does not see an action such as
`astral-sh/ruff-action`.

When every line that runs Ruff has `--exit-zero`, `-e`, `--fix-only` or `--diff`, `assay`
asks whether a finding stops a change.

### rustc

```toml
evidence = [
  { type = "lint", language = "rust", tool = "rustc", rules = ["unsafe_op_in_unsafe_fn"], description = "Each unsafe operation is in an unsafe block.", required = true },
]
```

A rule is the name of a lint of the compiler. For `rustc`, `assay` looks at the same
packages as for [`clippy`](#clippy), and finds their levels in the same way. The tables are
`[lints.rust]` and `[workspace.lints.rust]`.

Many lints of rustc are on when nothing sets them, so a rule does not have to be named. It
is on when what Cargo passes to rustc leaves it at `warn`, `deny` or `forbid`:

- With no setting, the default of rustc counts, for the edition of the package.
  `unsafe_op_in_unsafe_fn` is off in edition 2021, and at `warn` from edition 2024 on.
- From edition 2024 on, code that `missing_unsafe_on_extern` or
  `unsafe_attr_outside_unsafe` is about does not compile. No setting changes that, so
  these two are always on there.
- Before edition 2024, a package that
  [forbids unsafe code](#when-a-package-forbids-unsafe-code) still has to set
  `missing_unsafe_on_extern`. A plain `extern "C" { fn f(); }` compiles there all the same.
- A group, such as `unused` or `rust_2024_compatibility`, sets every rule in it.
- When more than one setting is about a rule, the one with the highest `priority` counts.
  With the same priority, the name that is first in the alphabet counts. So
  `unused = "allow"` goes over `unused_must_use = "deny"`, until the group has
  `priority = -1`. Nothing goes over `forbid`.
- `warnings` gives its level to every rule that ends at `warn`, whatever its priority.

The defaults and the groups are those of rustc 1.101, and `assay` does not look at which
version a project uses. Name a rule in the settings, and its verdict does not depend on
the version.

These are not read:

- attributes in the source, such as `#![deny(unsafe_op_in_unsafe_fn)]` and `#[allow(...)]`,
  as for Clippy. A rule that only an attribute switches on is a fault
- flags on a command line, `RUSTFLAGS` in the settings of a workflow, and `.cargo/config.toml`

| What it sees | What it says |
| --- | --- |
| A rule or its group is at `allow`, or `warnings` is and the rule is at `warn` | Not held. The note says which setting in which `Cargo.toml` |
| No setting is about a rule, and rustc has it off | Not held. The note says what to add |
| Every package has every rule on, by a setting or by itself | Nothing was found wrong. The note says which rules can be on without a setting |
| A package [forbids unsafe code](#when-a-package-forbids-unsafe-code), and the rule is only about that | Nothing was found wrong there. The note says why |
| There is no package | Does not apply |
| A `Cargo.toml` cannot be read | No verdict. The reason names the file |

A line that runs rustc has `cargo bench`, `cargo build`, `cargo check`, `cargo clippy`,
`cargo llvm-cov`, `cargo nextest`, `cargo run`, `cargo rustc` or `cargo test` in it. When a
rule is only at `warn`, and no such line has `-D warnings`, `-Dwarnings` or
`--deny warnings`, `assay` asks whether a warning stops a change.
`cargo clippy -- -D warnings` stops at the warnings of rustc too.

### Together with a program

An intent can have both kinds of check. They are put together like any two checks of
one intent, so with rules of a linter the best answer is that nothing was found wrong.
What [`assay.toml`](../reference/assay.md#settings) gives the check of an intent goes to its programs only.
