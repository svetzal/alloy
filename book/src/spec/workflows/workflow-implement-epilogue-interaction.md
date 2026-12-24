# Workflow C: Implement Epilogue interaction with engineering intent

This workflow connects product-level interactions to engineering work. It begins with an interaction from the [Epilogue Tracker](../ecosystem/alloy-and-epilogue-tracker.md), compiles a [formation brief](../runtime-artifacts/formation-brief.md) and [prompt packs](../runtime-artifacts/prompt-pack.md), runs through Foundry, and ingests the result as [trace feedback](../feedback/trace-feedback.md).

1. User selects an Epilogue interaction.
2. Alloy retrieves related engineering intent.
3. Alloy asks for clarification if needed.
4. Alloy creates a formation brief.
5. Alloy compiles prompt packs and evidence plan.
6. Foundry runs dry-run first, then full if permitted.
7. Foundry executes the selected formation.
8. Alloy ingests the trace.
9. Alloy updates evidence and reports intent satisfaction.

See also the other [Workflows](workflows.md) and the runtime view in [End-to-End Flows](end-to-end-flows.md).

*Source: Product Brief §22 (Primary Product Workflows), Workflow C.*
