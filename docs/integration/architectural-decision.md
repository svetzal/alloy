---
title: Architectural Decision
summary: Alloy is a catalogue, records beside the code and Rust tools, which are two command lines and a desktop app. Foundry is a separate Rust engine, and the two integrate through versioned artifacts.
layer: leaf
parent: integration-architecture
tags: [decision, boundary, integration]
---

# Architectural Decision

Alloy is made of a catalogue of shared intents, records that live with each codebase, and tools that work beside the code: two command lines and a desktop app. It has no server, no database and no web app.

Foundry remains a separate Rust execution engine. The two integrate through versioned artifacts and requests, never through shared internals.

## Decision statement

- **The catalogue** holds the intents a team shares, with their reasons and checks, in a git repository.
- **The `.intent/` folder** of each codebase holds what it decided about those intents and what was last found, as Turtle files.
- **`assay`** checks whether the code holds its intents and keeps those records.
- **`smelt`** turns the decisions into guidance for coding agents.
- **The desktop app** shows both, edits the catalogue and records decisions.

The files are the master copies and git is their history. A tool changes a file, and a person commits it.

Foundry executes engineering automation through events, task blocks, gates, throttle and traces. Alloy feeds it artifacts and checks. See [[alloy-and-foundry]] for the relationship in detail.

## The intent graph is a Rust library

Alloy keeps engineering intent as an RDF graph. The graph, and the rules that work out how an intent stands in a codebase, are one Rust library that `assay`, `smelt` and the desktop app use.

The reason is agreement. "Held", "out of date" and "changed since it was checked" must mean the same thing in every tool, so the rules are written once.

The graph is built in memory for each run, from the catalogue and the codebase's records. It is a derived view, never the only copy of anything. The files in git are.

## Why there is no web app

Alloy began as a Phoenix and PostgreSQL application. Stacey Vetzal retired it on 2026-12-12. By then the catalogue, the records beside the code and the command-line tools did the work, and the application was a second place to keep the same kind of record, with a database and a web framework to maintain.

If people who do not use a terminal need to read about intent, the [[desktop-app|desktop app]] shows it, for those who have the catalogue and the codebase on their computer. For others, a read-only site can be generated from the catalogue and the records. Neither needs a server.

## Related

- [[integration-architecture]] — section overview.
- [[boundary-principles]] — the rules that keep the boundary clean.
- [[alloy-and-foundry]] — the two-system relationship.

*Source: Integration Architecture §3 (Architectural Decision). Rewritten when the web app was retired, 2026-12-12.*
