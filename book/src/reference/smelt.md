# `smelt`

`smelt` turns what a codebase decided about its engineering intents into
guidance that coding agents read. [Guide your coding agents](../guide/agent-guidance.md)
says what it writes.

It works beside the code. It needs git and a checkout of the catalogue of
intents. It uses no server, no login, no model and no network.

## Commands

| Command | What it does | Writes with `--apply` |
| --- | --- | --- |
| `smelt write [--file PATH]` | Shows the lines that would change, or writes them | Yes |
| `smelt status [--file PATH]` | Says whether the guidance still matches the decisions and the catalogue | No |
| `smelt completions SHELL` | Prints a completion script | No |

`--file` names the file that your agents read, by its path from the root of the
codebase. Without it, that is `AGENTS.md`. The file must be inside the codebase, and
not in `.intent/` or `.git/`, or in the folder that one of them is a link to.
Give `status` the same `--file` as `write`.

These options work with every command, as they do in `assay`:

| Option | Meaning |
| --- | --- |
| `--repo DIR` | The codebase. Without it, the git repository of the current folder |
| `--catalogue DIR` | The checkout of the catalogue. `ALLOY_CATALOGUE_DIR` sets it too |
| `--catalogue-revision REV` | The commit of the catalogue to read. Without it, `HEAD` |
| `--working-files` | Reads the catalogue's files as they are on disk |
| `--json` | Prints JSON |

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Done. For `status`, the guidance is up to date, or there is none and none is needed |
| 1 | `status` found guidance that is out of date or missing |
| 2 | The command failed. For `status`, it could not tell |

In continuous integration, run `smelt status` with a checkout of the catalogue
beside the code. Give that checkout a `ref`, or a change in the catalogue stops
your build.

## JSON

Every report has `report` (the command), `version` (of this format, now 1) and
`smelt` (the version of the tool). New fields can appear in version 1. A change
that breaks a reader raises the version.

| Field | Holds |
| --- | --- |
| `codebase` | `name` |
| `catalogue` | `revision` and `working_files`, as in `assay` |
| `adopted`, `declined` | Each intent in the guidance: `key`, `title`, `category` (or `null`), `paths`, and `stands_for` with the titles of the adopted intents it stands for |
| `not_in_catalogue` | The keys of the intents that were left out because the catalogue does not have them |
| `files` | `path` and `state` of both files: `up_to_date`, `missing`, `out_of_date` or `not_needed`. For `write`, as they were before it |
| `applied` | In `write` only. Whether it wrote |
| `also_removed` | In `write` only. The files that it removed or would remove beside those in `files`: the one that `guidance.md` led to when it was a link. Mostly empty |
| `exit_code` | In `status` only. The exit code |

Errors are text on standard error in every case.
