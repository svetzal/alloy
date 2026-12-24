# Alloy Documentation

**Alloy** is a proposed engineering-intent management layer that sits *above*
[Foundry](ecosystem/alloy-and-foundry.md) and *beside* [Epilogue Tracker](ecosystem/alloy-and-epilogue-tracker.md).
Epilogue Tracker captures **product intent** (who the system helps, what goals
they have). Foundry executes **engineering work** as event-driven formations.
Alloy fills the missing layer between them: the explicit, structured expression
of **engineering intent** — the capabilities a team must preserve as the
software changes.

> Product intent says what people need the software to make possible.
> Engineering intent says what capabilities the codebase and team must retain
> as the software changes.

The guiding architectural principle across this wiki:

> **Alloy owns meaning. Foundry owns execution. [Formation Briefs](runtime-artifacts/formation-brief.md) are the boundary.**

This documentation is split from two source documents — the **Alloy Product
Brief (Draft v0.2)** and the **Alloy / Foundry Runtime Integration Architecture
(Draft v0.1)** — and reorganized into a layered wiki. Each page below is an
overview that links down into detailed leaf pages.

**What exists today:** the catalogue, the `.intent/` records beside the code, and
the command-line tools `assay` and `smelt`, and a desktop app. There is no server,
database or web app (see [Architectural Decision](integration/architectural-decision.md)). Formation briefs, prompt packs, run
requests, interviews and codebase archaeology are designs that are not built.

---

## Map of the territory

### 1. [Vision & Positioning](vision/vision.md)
Why Alloy exists, who it is for, and what it is *not*. The product thesis,
problem statement, positioning, users, goals, and narrative.

→ [Executive Summary](vision/executive-summary.md) ·
[Product Thesis](vision/product-thesis.md) ·
[Product Positioning](vision/product-positioning.md) ·
[Problem Statement](vision/problem-statement.md) ·
[Target Users & Jobs](vision/target-users-and-jobs.md) ·
[Product Goals](vision/product-goals.md) ·
[Non-Goals](vision/non-goals.md) ·
[Product Narrative](vision/product-narrative.md)

### 2. [Engineering Intent Model](intent-model/engineering-intent.md)
The core object: the [Engineering Intent Record](intent-model/engineering-intent-record.md)
and its six fields, its lifecycle, and worked examples.

→ [Engineering Intent Record](intent-model/engineering-intent-record.md) ·
[Why Tradeoffs Matter](intent-model/why-tradeoffs-matter.md) ·
[Record Lifecycle](intent-model/record-lifecycle.md) ·
[Example Intent Records](intent-model/example-intent-records.md)

### 3. [Intent Capture](intent-capture/intent-capture.md)
How Alloy elicits tacit engineering judgement instead of demanding blank-form
entry: assistant-led interviews and codebase archaeology.

→ [Elicitation Assistants](intent-capture/elicitation-assistants.md) ·
[Codebase Archaeology](intent-capture/codebase-archaeology.md) ·
[Archaeology Signals](intent-capture/archaeology-signals.md) ·
[Hypothesis Format](intent-capture/hypothesis-format.md)

### 4. [Ecosystem & Boundaries](ecosystem/ecosystem.md)
How Alloy relates to the systems around it and what each owns.

→ [Ownership Boundary](ecosystem/ownership-boundary.md) ·
[Alloy & Epilogue Tracker](ecosystem/alloy-and-epilogue-tracker.md) ·
[Alloy & Foundry](ecosystem/alloy-and-foundry.md) ·
[Design Intent System](ecosystem/design-intent-system.md)

### 5. [Runtime Artifacts](runtime-artifacts/runtime-artifacts.md)
The compiled artifacts that form the stable seam between Alloy and Foundry.

→ [Formation Brief](runtime-artifacts/formation-brief.md) ·
[Formation Brief Sections](runtime-artifacts/formation-brief-sections.md) ·
[Formation Brief Lifecycle](runtime-artifacts/formation-brief-lifecycle.md) ·
[Prompt Pack](runtime-artifacts/prompt-pack.md) ·
[Prompt Pack Compilation](runtime-artifacts/prompt-pack-compilation.md) ·
[Gate Overlay](runtime-artifacts/gate-overlay.md) ·
[Evidence Plan](runtime-artifacts/evidence-plan.md) ·
[Evidence & Gates](runtime-artifacts/evidence-and-gates.md) ·
[Foundry Execution Request](runtime-artifacts/foundry-execution-request.md) ·
[Foundry Run Result](runtime-artifacts/foundry-run-result.md) ·
[Capability Manifest](runtime-artifacts/foundry-capability-manifest.md)

### 6. [Agent Formations](agent-formations/agent-formations.md)
Choosing the social shape of agent work from the intent at stake.

→ [Formation Patterns](agent-formations/formation-patterns.md)

### 7. [Integration Architecture](integration/integration-architecture.md)
The boundary between Alloy and Foundry in depth.

→ [Architectural Decision](integration/architectural-decision.md) ·
[Boundary Principles](integration/boundary-principles.md) ·
[System Roles](integration/system-roles.md) ·
[Runtime Topology](integration/runtime-topology.md) ·
[Integration Modes](integration/integration-modes.md) ·
[Idempotency & Correlation](integration/idempotency-and-correlation.md) ·
[Security & Authority](integration/security-and-authority.md) ·
[Failure Handling](integration/failure-handling.md) ·
[Observability & Audit](integration/observability-and-audit.md) ·
[Versioning & Compatibility](integration/versioning-and-compatibility.md)

### 8. [Trace Feedback & Learning](feedback/trace-feedback.md)
Turning Foundry traces back into intent updates.

→ [Learning Loop](feedback/learning-loop.md) ·
[Drift Detection](feedback/drift-detection.md) ·
[Contradiction Detection](feedback/contradiction-detection.md)

### 9. [Data Model](data-model/data-model.md)
The entities behind the intent graph and the runtime.

→ [Core Entities](data-model/core-entities.md) ·
[Runtime Entities](data-model/runtime-entities.md) ·
[Search & Retrieval](data-model/search-and-retrieval.md)

### 10. [Interfaces](interfaces/interfaces.md)
How humans and machines drive Alloy.

→ [CLI](interfaces/cli.md) ·
[Desktop App](interfaces/desktop-app.md)

### 11. [Workflows](workflows/workflows.md)
The end-to-end journeys Alloy supports.

→ [Capture from Conversation](workflows/workflow-capture-from-conversation.md) ·
[Extract from Codebase](workflows/workflow-extract-from-codebase.md) ·
[Implement Epilogue Interaction](workflows/workflow-implement-epilogue-interaction.md) ·
[Detect & Resolve Drift](workflows/workflow-detect-resolve-drift.md) ·
[Create Foundry Formation](workflows/workflow-create-foundry-formation.md) ·
[End-to-End Flows](workflows/end-to-end-flows.md)

### 12. [Delivery Plan](delivery/delivery.md)
From MVP through the later roadmap and phased integration.

→ [MVP](delivery/mvp.md) ·
[Roadmap](delivery/roadmap.md) ·
[Phased Integration Plan](delivery/phased-integration-plan.md) ·
[Specification Backlog](delivery/specification-backlog.md) ·
[Immediate Next Steps](delivery/immediate-next-steps.md)

### 13. [Reference](reference/reference.md)
Requirements, risks, open questions, sources, and a glossary.

→ [Functional Requirements](reference/functional-requirements.md) ·
[Non-Functional Requirements](reference/non-functional-requirements.md) ·
[Risks & Countermeasures](reference/risks.md) ·
[Open Questions](reference/open-questions.md) ·
[Source Grounding](reference/source-grounding.md) ·
[Glossary](reference/glossary.md)

---

## How to read this wiki

- **Home → Section → Leaf.** This page is the top layer. Each numbered link is a
  *section overview*. Each section overview summarizes and links to *leaf pages*
  that hold the detail.
- **Links.** Pages link to each other. Follow the links laterally to related ideas.
- **Provenance.** Each leaf page notes which source document and section it was
  split from, so the original briefs remain traceable.

---

*Source documents: Alloy Product Brief (Draft v0.2) and Alloy / Foundry Runtime
Integration Architecture (Draft v0.1), Mojility / Stacey Vetzal, 2026-06-06.*
