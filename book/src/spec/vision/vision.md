# Vision

Alloy is a proposed engineering intent management layer that sits above
[Foundry](../ecosystem/alloy-and-foundry.md) and beside [Epilogue Tracker](../ecosystem/alloy-and-epilogue-tracker.md).
Epilogue Tracker captures product intent (who the system helps and what goals
those actors have); Foundry executes engineering work as event-driven
formations of task blocks, gates, agents, and traces. Alloy fills the missing
layer between them: the explicit, structured expression of [Engineering Intent Records](../intent-model/engineering-intent.md).

The central thesis is that product intent says what people need the software to
make possible, while engineering intent says what capabilities the codebase and
team must retain as the software changes. Alloy models that intent as records of
capabilities, threats, expectations, strategies, evidence, and tradeoffs —
turning tacit developer judgement into a form that agents, formations, gates,
prompt packs, and humans can all use.

Positioned as an engineering intent management system and runtime control plane,
Alloy borrows from requirements tools, ADRs, prompt libraries, and workflow
engines but has a more specific job: it captures engineering intent from
developers and codebases, compiles it into [Foundry](../ecosystem/alloy-and-foundry.md)
formation briefs, and carries the resulting guidance into autonomous execution.
It does not replace [Foundry](../ecosystem/alloy-and-foundry.md), [Epilogue Tracker](../ecosystem/alloy-and-epilogue-tracker.md),
or the [design intent system](../ecosystem/design-intent-system.md) — it complements all three
through a clear [ownership boundary](../ecosystem/ecosystem.md).

## In this section

- [Executive Summary](executive-summary.md) — what Alloy is and the three artifacts it first produces.
- [Product Thesis](product-thesis.md) — why autonomous delivery needs explicit engineering intent.
- [Product Positioning](product-positioning.md) — category, relationships, and the one-line promise.
- [Problem Statement](problem-statement.md) — the abstraction gap Alloy closes.
- [Target Users and Jobs](target-users-and-jobs.md) — who uses Alloy and the jobs they need done.
- [Product Goals](product-goals.md) — what Alloy should accomplish.
- [Non-Goals](non-goals.md) — what Alloy deliberately will not be.
- [Product Narrative](product-narrative.md) — the short, plain-language story of Alloy.

*Source: Product Brief §1, §3, §4 (Executive Summary, Product Thesis, Product Positioning).*
