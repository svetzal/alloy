# Engineering Intent Records

The core Alloy object is the **Engineering Intent Record**. A record expresses a
future-facing engineering judgement:

> We need to preserve this capability because this threat matters under this
> expectation, so we prefer this strategy, require this evidence, and accept
> this tradeoff.

Rather than capturing a rule in the abstract, a record holds an engineering
decision together with its reasoning and its costs, so the decision stays
contextual and can be evaluated, enforced, and revisited over time.

## In this section

- [The Engineering Intent Record](engineering-intent-record.md) — the record object and its six fields, with
  examples and a minimal JSON shape.
- [Why Tradeoffs Matter](why-tradeoffs-matter.md) — why the tradeoff field is what keeps records from
  decaying into truisms.
- [Record Lifecycle](record-lifecycle.md) — the states a record moves through, from Hypothesized to
  Superseded, and the principles that govern transitions.
- [Example Intent Records](example-intent-records.md) — four worked examples drawn from real projects.

## Related

- [Intent Capture](../intent-capture/intent-capture.md) — how records are elicited from conversations, codebases,
  and traces.
- [Formation Brief](../runtime-artifacts/formation-brief.md) — where accepted records are compiled into work guidance.
- [Data Model](../data-model/data-model.md) — how records and their relationships are represented.

*Source: Product Brief §9 (Core Concept: Engineering Intent Records).*
