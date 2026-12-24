# Integration Architecture

Alloy is a catalogue of engineering intents, the records each codebase keeps about them, and the tools that work beside the code: two command lines and a desktop app. It is a living model that people inspect, refine and keep current in git.

Foundry is different. Foundry is a Rust-based system-level execution engine for engineering automation. It runs as `foundryd`, is controlled by the `foundry` CLI over gRPC, and is built around immutable events, composable task blocks, throttle, gate execution, and traces.

The split is healthy. Alloy should own meaning. Foundry should own execution.

## The challenge

The integration challenge is to connect a fast-evolving semantic product to a strongly typed automation runtime without collapsing them into one system. Alloy must not become a second workflow orchestrator. Foundry must not be forced to understand Alloy's full engineering-intent ontology.

## The stable seam

The stable seam is a small family of compiled [Runtime Artifact Family](../runtime-artifacts/runtime-artifacts.md):

- **Formation Briefs**: immutable intent packages for a specific run or reusable class of runs.
- **Prompt Packs**: phase-specific agent instructions compiled from product, design, and engineering intent.
- **Gate Overlays**: proposed or generated gate definitions that express required evidence.
- **Evidence Plans**: explicit statements of what would prove that the relevant capabilities were preserved.
- **Foundry Execution Requests**: narrow, versioned requests that tell Foundry which entry event, payload, throttle, project, and artifact references to use.
- **Foundry Run Results**: versioned summaries, trace references, gate outcomes, evidence observations, and feedback for Alloy.

Alloy's job is to compile intent into these artifacts. Foundry's job is to execute events and task blocks using those artifacts where appropriate, then report traces and evidence back. The feedback loop lets Alloy update intent satisfaction, detect drift, expose contradictions, and ask better questions next time.

## The guiding principle

> Alloy owns meaning. Foundry owns execution. Formation Briefs are the boundary.

This is a decision about responsibility boundaries, not about hosting. Alloy runs wherever the code is, and has no server. Foundry may run locally beside repositories, on a workstation, in a controlled runner environment, or in a project automation host. See [The Ownership Boundary](../ecosystem/ownership-boundary.md) for how this seam is policed in practice.

## In this section

- [Architectural Decision](architectural-decision.md) — Alloy as tools beside the code, Foundry as a separate engine, joined by a versioned artifact-and-request boundary.
- [Boundary Principles](boundary-principles.md) — Alloy owns meaning, Foundry owns execution, and the rules against semantic and orchestration leakage.
- [System Roles](system-roles.md) — what Alloy, Foundry, Epilogue Tracker, the design intent system, and the runner each own.
- [Runtime Topology](runtime-topology.md) — where Alloy's tools and Foundry run.
- [Integration Modes](integration-modes.md) — the phased path from manual file projection to native Foundry integration.
- [Idempotency and Correlation](idempotency-and-correlation.md) — how runs stay safely repeatable and traceable.
- [Security and Authority](security-and-authority.md) — where authority and credentials live.
- [Failure Handling](failure-handling.md) — how failures are bounded and surfaced.
- [Observability and Audit](observability-and-audit.md) — traces, evidence, and audit across the seam.
- [Versioning and Compatibility](versioning-and-compatibility.md) — how artifacts and requests evolve without breaking.

## Related

- [The Ownership Boundary](../ecosystem/ownership-boundary.md) — the discipline that keeps the two systems from collapsing.
- [End-to-End Flows](../workflows/end-to-end-flows.md) — how the artifacts move through a complete run.
- [Phased Integration Plan](../delivery/phased-integration-plan.md) — the rollout sequence that maps onto the integration modes.

*Source: Integration Architecture §1 (Executive Summary) and §3.3 (Non-decision).*
