---
title: Runtime Topology
summary: Alloy's tools, the catalogue, the code and Foundry all run or live on the same computer, with no server between them.
layer: leaf
parent: integration-architecture
tags: [topology, runner, deployment]
---

# Runtime Topology

```text
The catalogue
  A git checkout of shared intents and their checks

        read by all, and edited by a person, by hand or in the desktop app

assay and smelt
  Command-line tools, run by a person, an agent, a gate or a CI job

The desktop app
  A window, used by a person

        read and write

The codebase
  Source code, .intent/ records, AGENTS.md guidance

        run by

Foundry
  Rust daemon
  Owns events, task blocks, throttle, gates, traces, side effects
```

Everything is on one computer: a developer's, a build host or a CI runner. Nothing listens on a port for Alloy, and Alloy holds no credentials.

Today Foundry meets Alloy at its gates. A project lists `assay check` as a gate, and the run fails when an adopted intent is not held.

## Why not a server

A server that started work in repositories would put too much authority a long way from the code. With tools beside the code:

- Repository credentials stay near the repository.
- Package managers and local toolchains stay local.
- Code, findings and intent records do not leave the computer, except through git.

See [[security-and-authority]] for how authority and credentials are scoped across the seam.

## Related

- [[integration-architecture]] — section overview.
- [[system-roles]] — what each system is responsible for.
- [[security-and-authority]] — authority localization.
- [[integration-modes]] — how the topology is reached in phases.

*Source: Integration Architecture §6 (Runtime Topology). Rewritten when the web app was retired, 2026-12-12.*
