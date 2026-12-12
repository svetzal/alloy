---
title: Data Model
summary: An intent graph rebuilt from PostgreSQL, with structured tables and JSONB for product-graph and runtime entities.
layer: section
parent: index
tags: [data-model, postgresql, schema]
---

# Data Model

Alloy is backed by a likely PostgreSQL data model that pairs structured tables
with JSONB columns for flexible extension. Relational links remain
authoritative for execution, while vector search may help with semantic
matching of intent.

The model divides into two groups:

- **Product-graph entities** capture the durable intent graph — what is being
  built, why, what protects it, and what evidence backs it. See
  [[core-entities]].
- **Runtime entities** capture the integration and execution layer — compiled
  briefs, run requests, results, and imported traces. See
  [[runtime-entities]].

## The graph and the database

Engineering intent is kept as an RDF graph, held by a Rust library inside the
web app (see [[architectural-decision]]). PostgreSQL stores accounts, projects
and the history of edits to intent, and the graph is rebuilt from them. The
entity lists below describe what Alloy must be able to hold. They do not say
that each entity has a table.

A codebase's own records live with its code, as Turtle files in its `.intent/`
folder.

## Retrieving intent

Beyond storage, Alloy must retrieve intent along many dimensions — project,
code path, capability, threat, evidence status, and more. See
[[search-and-retrieval]] for the full set of retrieval requirements and how
relational links and optional vector search fit together.

*Source: Product Brief §20 (Data Model Seed). The graph section was added on Stacey Vetzal's direction, 2026-12-12.*
