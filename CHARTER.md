# Alloy — Product Charter

> The same five-field structure as an Epilogue Tracker charter (`mission`,
> `target_audience`, `problem_space`, `differentiators`, `out_of_scope`). This
> file is Alloy's charter. Edit it here.

## Mission

Make a team's engineering judgement explicit enough that agents can act on it.
Alloy captures the capabilities a codebase must preserve as it changes — the
threats that erode them, the expectations that make them matter, the strategies
that protect them, the evidence that proves them, and the tradeoffs they carry —
and compiles that judgement into runtime guidance for autonomous engineering
work. It then shows, for each codebase, which of those intents it has adopted
and whether its code holds them.

## Target Audience

Teams using agents to build and evolve software. Primary user is the **senior
developer / technical lead** who knows why the code is shaped the way it is but
holds most of it tacitly. Secondary users: **engineering managers / directors**
wanting consistency and visibility into what teams are protecting without
imposing one architecture; **agent / workflow designers** building reusable
Foundry formations without hard-coding domain judgement; and **product owners
using Epilogue Tracker** who want product work implemented sustainably without
engineering concerns polluting the backlog. (These roles become the actors of
the intent model.)

## Problem Space

Autonomous delivery needs more than product requirements and an execution
engine. Foundry runs engineering work as event-driven formations, but
accumulates hidden engineering judgement inside task blocks, prompt strings, and
workflow-specific code — which blocks run, what "good" means, when an agent
stops, which gates and principles matter. Its `strategic_prompt` escape hatch
forces users to encode intent by hand at runtime and is too thin to carry a
team-wide, codebase-specific, versioned model. The underlying problem is not
"how do we document architecture better?" but **how do we help developers
express, validate, evolve, and operationalize the engineering intent that should
guide autonomous work** — most of which is tacit and easier to recognize than to
write cold.

## Differentiators

Alloy owns **engineering intent** specifically — distinct from Epilogue
Tracker's product intent, a design system's experience intent, and Foundry's
execution. It models intent as structured six-field records (capability, threat,
expectation, strategy, evidence, tradeoff) that are actionable rather than
slogans like "keep code simple." It elicits tacit judgement through
assistant-led interviews and codebase archaeology instead of demanding
blank-form entry, generating hypotheses a human confirms or rejects. It compiles
relevant intent into immutable **formation briefs** plus prompt and evidence
packs that Foundry executes — *Alloy owns meaning, Foundry owns execution,
formation briefs are the boundary* — and closes the loop by feeding Foundry
traces back into the intent model. Principles always carry tradeoffs; inferences
always require human validation.

Alloy keeps intent as a graph. Reasons are shared between intents, a codebase's
own intent specializes a shared one, and a narrow threat can be a case of a
broader one, so a person can start from a trouble and find everything that
guards against it.

## What Alloy Is Made Of

Alloy is the one home for engineering intent. It has these parts:

- **The catalogue:** the shared intents, with their reasons and the checks that
  go with them. Its files, in the guidelines repository, are the master copy. They
  are edited by hand or with the desktop app; both are the same files.
- **The `assay` command line:** works beside the code. It checks whether the
  code holds its intents, and keeps the records in the repository.
- **The `smelt` command line:** works beside the code too. It turns what a
  codebase decided about its intents into guidance for its coding agents.
- **The desktop app:** works beside the code too. It shows the catalogue and how
  its intents stand in a codebase. It edits the catalogue's files, and records what
  the codebase decides. A person commits what it wrote.
- **The records in each repository:** the `.intent/` folder holds, in Turtle,
  what the codebase has decided about each intent and what was last found.
  Alloy's tools write it. Developers commit it and do not edit it by hand.

The command lines and the desktop app are front ends to one library layer, which
has the graph, its rules, and how the catalogue and the records are opened and
saved. So an intent stands the same way wherever it is looked at. The graph is built
in memory from the catalogue and the records. Alloy has no server and no database:
git keeps the files, their history and who changed them.

## Out of Scope

Alloy is **not** a replacement for Foundry (the engineering workflow runtime),
Epilogue Tracker (the product intent system), or a design intent system. It is
not a general-purpose project-management or ticketing tool — not "Jira with
engineering-sounding nouns" — and not a static ADR repository where records are
written once and forgotten. It does not treat principles as commandments without
tradeoffs, does not auto-accept codebase inferences without human validation, and
does not force every team into the same architecture. It is not a hosted service.

Alloy does not install or update agents and skills in coding assistants. That is
Context Mixer's work. It does not hold actors, goals or interactions, and it
never puts engineering concerns into Epilogue Tracker's work items.
