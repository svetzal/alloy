# Observability and Audit

## Audit questions

The integration should answer:

```text
Who approved this run?
What intent snapshot shaped the run?
Which prompt pack was used?
Which Foundry version executed it?
Which runner executed it?
Which repository revision was targeted?
Which gates were required?
Which gates passed or failed?
Which mutators executed versus simulated?
Which files changed?
Which commits were created?
Which capabilities were satisfied?
Which threats were observed?
Which evidence remains missing?
```

Many of these answers are carried on the [Foundry Run Result](../runtime-artifacts/foundry-run-result.md).

## Event and trace correlation

Alloy and Foundry should preserve correlation across systems.

At minimum:

```text
Alloy run_request_id -> Foundry root trace_id -> block spans -> gate results -> run result -> Alloy evidence observations
```

This chain depends on the identifiers required by [Idempotency and Correlation](idempotency-and-correlation.md); without them the links cannot be reconstructed.

## User-facing trace view

Alloy should not merely show raw Foundry traces. It should interpret traces through the brief.

The user-facing view should answer:

```text
What did Foundry do?
Why did it do that?
Which intent was it serving?
What evidence did it collect?
What needs human attention?
```

This interpreted view is what feeds [Trace Feedback](../feedback/trace-feedback.md) back into Alloy's understanding of intent.

*Source: Integration Architecture §19 (Observability and Audit).*
