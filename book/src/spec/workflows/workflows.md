# Workflows

Alloy turns engineering intent into action. This section describes the journeys a developer travels: capturing or extracting intent, implementing work against that intent through Foundry, and keeping the codebase honest as intent and code drift apart.

Two complementary views are documented here. The **five product workflows (A–E)** describe what a user does in Alloy. The **four runtime end-to-end flows** describe how those journeys execute against Foundry through requests and results.

## Product workflows (A–E)

These are the primary product workflows a developer engages with directly in Alloy:

- [A — Capture intent from conversation](workflow-capture-from-conversation.md): interview a developer to draft and accept intent records, then export a repo-local projection.
- [B — Extract intent from codebase](workflow-extract-from-codebase.md): inspect an existing codebase, generate hypotheses, and promote accepted ones into intent records.
- [C — Implement an Epilogue interaction](workflow-implement-epilogue-interaction.md): take an Epilogue interaction, compile a formation brief, and run it through Foundry against engineering intent.
- [D — Detect and resolve intent drift](workflow-detect-resolve-drift.md): surface code that contradicts active intent and decide how to reconcile it.
- [E — Create a new Foundry formation](workflow-create-foundry-formation.md): turn a new engineering situation into a formation brief assembled from Foundry blocks.

## Runtime end-to-end flows

The [four runtime end-to-end flows](end-to-end-flows.md) show how these journeys execute against Foundry: validation-only, implement Epilogue interaction, intent drift repair, and strategic improvement.

*Source: Product Brief §22 (Primary Product Workflows); Integration Architecture §21 (End-to-End Flow Examples).*
