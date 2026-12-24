# Alloy

Software changes faster than the reasons for it are written down. A person who has been on
the project for years knows why the code is shaped the way it is. A new colleague does not,
and neither does a coding agent. So a change that looks harmless takes away something the
team relied on.

Alloy keeps those reasons as **engineering intents**. An intent says what the code must keep
being able to do, what goes wrong otherwise, how we protect it and what that costs. For each
codebase, Alloy helps you to:

- **decide** which of the team's intents this codebase adopts, and why it declines others
- **check** whether the code holds them, before you push and in continuous integration
- **guide** the coding agents that work on it, so that new code follows them too.

## What there is

| Part | What it is for |
| --- | --- |
| A catalogue | A git repository with the intents that your team shares, and their checks |
| `.intent/` | A folder in each codebase with what it decided and what was last found |
| [`assay`](reference/assay.md) | The command line that runs the checks and records the decisions |
| [`smelt`](reference/smelt.md) | The command line that writes the guidance for coding agents |
| [`alloy-desktop`](guide/desktop-app.md) | A window on the catalogue and on how its intents stand in a codebase |

Everything works beside the code, on files in git. There is no server and no login.

## Where to go

- To try it, [install Alloy](getting-started/installation.md) and walk through
  [your first codebase](getting-started/first-codebase.md).
- For one task, see the guide, such as [checking your code](guide/checking-code.md).
- For every option, exit code and field, see the reference.
- For what Alloy is meant to become, see [the product specification](spec/index.md). It
  describes much that is not built yet, and says so.
