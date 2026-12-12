---
title: Interfaces
summary: People, agents and gates use Alloy through its command-line tools and the files in git.
layer: section
parent: index
tags: [interfaces, cli]
---

# Interfaces

Alloy has two surfaces:

- The **[[cli|command-line tools]]**, `assay` and `smelt`. Each can print JSON,
  and its exit code says what it found, so agents, gates and CI jobs can use it.
- The **files in git**: the catalogue, the `.intent/` records of each codebase,
  and the guidance in its `AGENTS.md`.

There is no HTTP API.

Up: [[index]]

*Source: Product Brief §21 (API and CLI Seed). Rewritten when the web app was retired, 2026-12-12.*
