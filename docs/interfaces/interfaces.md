---
title: Interfaces
summary: People, agents and gates use Alloy through its command-line tools, its desktop app and the files in git.
layer: section
parent: index
tags: [interfaces, cli, desktop]
---

# Interfaces

Alloy has three surfaces:

- The **[[cli|command-line tools]]**, `assay` and `smelt`. Each can print JSON,
  and its exit code says what it found, so agents, gates and CI jobs can use it.
- The **[[desktop-app|desktop app]]**, a window for people who want to read and edit
  intents and their reasons, and to decide about them in a codebase.
- The **files in git**: the catalogue, the `.intent/` records of each codebase,
  and the guidance in its `AGENTS.md`.

The command-line tools and the desktop app are front ends to the same library, so
they give the same answers and write the same records.

There is no HTTP API.

Up: [[index]]

*Source: Product Brief §21 (API and CLI Seed). Rewritten when the web app was retired, 2026-12-12.*
