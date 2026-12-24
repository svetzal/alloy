# Workflow D: Detect and resolve intent drift

This workflow keeps code and intent aligned over time. [Drift detection](../feedback/drift-detection.md) periodically surfaces contradictions, and a human decides whether each is genuine drift, an allowed exception, or obsolete intent.

1. Alloy periodically inspects codebase and traces.
2. Alloy detects code that contradicts active intent.
3. Alloy asks whether this is drift, exception, or obsolete intent.
4. Human decides.
5. Alloy either updates the intent, creates an exception, or produces a Foundry
   remediation brief.

See also the other [Workflows](workflows.md) and the runtime repair path in [End-to-End Flows](end-to-end-flows.md).

*Source: Product Brief §22 (Primary Product Workflows), Workflow D.*
