# Delivery Plan

Alloy's delivery strategy is incremental and evidence-first. The aim is to prove
that engineering intent can improve Foundry runs *before* taking on the cost of
deep runtime integration.

## The shape of the plan

1. **Prove value with a projection-only MVP.** The [MVP Proposal](mvp.md) generates context
   that Foundry consumes through existing prompt mechanisms — no Foundry code
   changes required. If a run guided by Alloy context beats a generic prompt,
   the core thesis holds.

2. **Grow through a product roadmap.** Once value is shown, the [Later Roadmap](roadmap.md)
   expands capability across Phases 1–6, from intent capture and codebase
   archaeology to native Foundry integration, trace-to-intent learning, and
   multi-intent orchestration.

3. **Phase the integration in parallel.** A separate
   [Phased Integration Plan](phased-integration-plan.md) (Phases 0–5) governs how tightly Alloy couples to
   the Foundry runtime, moving from product-local projection toward a full
   learning loop.

4. **Track the work.** A [Specification Backlog](specification-backlog.md) identifies the documents that
   must be written next, and a short list of [Immediate Next Steps](immediate-next-steps.md) names the
   concrete first moves.

## Where to go next

- [MVP Proposal](mvp.md) — the smallest thing that proves the thesis.
- [Later Roadmap](roadmap.md) — the later product roadmap, Phases 1–6.
- [Phased Integration Plan](phased-integration-plan.md) — Foundry integration phasing, Phases 0–5.
- [Specification Backlog](specification-backlog.md) — the specs that come next.
- [Immediate Next Steps](immediate-next-steps.md) — the concrete first actions.

*Source: Product Brief §§23–24, §29, §32; Integration Architecture §§22–23, §28.*
