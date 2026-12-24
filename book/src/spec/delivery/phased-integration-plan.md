# Phased Integration Plan

This plan governs how tightly Alloy couples to the Foundry runtime. It moves from
the loosest coupling — product-local projection, the same mode used by the
[MVP Proposal](mvp.md) — toward a full learning loop, and parallels the product [Later Roadmap](roadmap.md). For
the coupling levels themselves, see [Integration Modes](../integration/integration-modes.md).

## Phase 0: Product-local projection

Goal: prove that Alloy-generated context improves Foundry runs without requiring
Foundry changes.

Build:

- [Formation Brief](../runtime-artifacts/formation-brief.md) generation.
- [Prompt Pack](../runtime-artifacts/prompt-pack.md) generation.
- Repo-local `.alloy/` projection.
- Manual Foundry invocation instructions.
- Manual trace import.

## Phase 1: CLI bridge

Goal: let Alloy create Foundry requests through a local bridge.

Build:

- Local bridge command.
- Runner registration.
- Project mapping.
- CLI invocation of Foundry.
- Run result posting.
- Basic idempotency.

## Phase 2: Native brief references

Goal: let Foundry blocks resolve Alloy artifacts intentionally.

Build:

- Foundry payload convention for `alloy.brief_id` and digest.
- Local artifact provider.
- Prompt Pack resolver.
- Gate Overlay resolver.
- Run result exporter.

## Phase 3: Trace streaming and evidence observations

Goal: show intent and evidence while Foundry runs.

Build:

- Runner heartbeat.
- Run event stream.
- Trace summary upload.
- Evidence observation ingestion.
- Intent satisfaction dashboard.

## Phase 4: Configurable formation composition

Goal: align Alloy with Foundry's extracted composition layer.

Build:

- Foundry capability manifest.
- Formation composition schema.
- Alloy formation designer.
- Compatibility checker.
- Contract tests.

## Phase 5: Learning loop

Goal: make traces improve the intent model. See [Trace Feedback](../feedback/trace-feedback.md).

Build:

- Drift detection.
- Contradiction detection.
- Strategy effectiveness observations.
- Tradeoff observations.
- Assistant-generated follow-up questions.
- Intent record lifecycle automation.

Up: [Delivery Plan](delivery.md)

*Source: Integration Architecture §22 (Phased Implementation Plan).*
