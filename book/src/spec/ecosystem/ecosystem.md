# The Alloy Ecosystem

Alloy does not stand alone. It occupies one layer in a stack of products,
each of which owns a different kind of intent or execution. The guiding
idea is that every concern lives where the tools that need it can use it,
and no product duplicates what a neighbour already owns.

## Who owns what

- **[Epilogue Tracker](alloy-and-epilogue-tracker.md)** owns *product
  intent*: actors, goals, interactions, outcomes, and work connected to
  human value.
- **[A future design intent system](design-intent-system.md)** should own
  *experience intent*: interaction behaviour, flows, affordances, tone,
  visual language, accessibility, and user experience constraints.
- **Alloy** owns *engineering intent*: capabilities to preserve, threats
  to avoid, expectations about change, preferred strategies, required
  evidence, and known tradeoffs.
- **[Foundry](alloy-and-foundry.md)** owns *execution*: events, task blocks,
  throttle, gate execution, agents, retry, traceability, commit/push,
  maintenance, and other engineering workflow runtime behaviour.

Alloy sits beside Epilogue Tracker and beside the design intent system as
peers in the intent space, and above Foundry, which executes against the
intent Alloy compiles.

## The boundary principle

The relationships across this stack rest on a single principle, detailed
in [The Ownership Boundary](ownership-boundary.md):

> Alloy owns meaning. Foundry owns execution. Formation Briefs are the
> boundary.

Alloy references the intent its neighbours own rather than copying it, and
combines those references when it compiles a [Formation Brief](../runtime-artifacts/formation-brief.md) for a run.

## Explore the relationships

- [The Ownership Boundary](ownership-boundary.md) — the central meaning-versus-execution split and
  why Alloy's ontology must evolve without recompiling Foundry.
- [Alloy and Epilogue Tracker](alloy-and-epilogue-tracker.md) — how Alloy consumes product intent
  without duplicating it.
- [Alloy and Foundry](alloy-and-foundry.md) — what Foundry owns, what Alloy owns, and the
  Formation Brief as the integration artifact between them.
- [Alloy and a Design Intent System](design-intent-system.md) — how Alloy will reference and combine
  experience intent once a design intent system exists.

*Source: Product Brief §4 (Relationship to existing products), §14; Integration Architecture §5.*
