---
title: Data Model
summary: An intent graph built from files in git, and the entities it and the runtime must be able to hold.
layer: section
parent: index
tags: [data-model, graph, schema]
---

# Data Model

Engineering intent is kept as an RDF graph. A Rust library builds it in memory
from files in git (see [[architectural-decision]]):

- the catalogue's records of shared intents, in `intents/`
- the catalogue's claims that stand on their own, in `claims/`: reasons that
  several intents share, and the broad threats that others are cases of
- each codebase's own records, as Turtle files in its `.intent/` folder

A claim that only one intent has stays in the record of that intent. When an intent
takes a shared claim in place of its own words, the claim's file keeps the old words,
because what was checked against them still counts.

There is no database. The entity lists below describe what Alloy must be able to
hold, not how it is stored.

- **Product-graph entities** capture the durable intent graph: what is being
  built, why, what protects it, and what evidence backs it. See
  [[core-entities]].
- **Runtime entities** capture the integration and execution layer: compiled
  briefs, run requests, results, and imported traces. See
  [[runtime-entities]].

## Retrieving intent

Alloy must retrieve intent along many dimensions — project,
code path, capability, threat, evidence status, and more. See
[[search-and-retrieval]] for the full set of retrieval requirements and how
links and optional vector search fit together.

*Source: Product Brief §20 (Data Model Seed). Rewritten when the web app was retired, 2026-12-12.*
