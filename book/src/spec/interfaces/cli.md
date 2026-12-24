# CLI

Alloy has two command-line tools. Both work in a repository, beside the code:

- `assay` runs the checks of the catalogue of intents against the code, and
  keeps the repository's `.intent/` records: what the codebase decided about
  each intent, and what was last found. It finds the projects of a repository
  in any folder, such as an app in `apps/web`, and checks each for what it is
  written in.
  For people who edit the catalogue, it also says whether the catalogue itself
  can be used.
- `smelt` turns what the codebase decided into guidance for its coding agents: a
  short section in `AGENTS.md`, and the reasons in `.intent/guidance.md`.

```bash
assay check            # show which intents the code holds
assay check --apply    # record what was found in .intent/
assay status           # show how each intent stands, from the records
assay validate         # show what is wrong in the catalogue itself
smelt write            # show the guidance that would be written
smelt write --apply    # write it
smelt status           # show whether it still matches the decisions
```

## Not built yet

These are candidate commands for workflows that Alloy has no tool for. Their
names and their tool are not decided.

### Discover intent from codebase

```bash
alloy discover my-project --path .
```

Runs [Codebase Archaeology](../intent-capture/codebase-archaeology.md) and produces hypotheses.

### Review hypotheses

```bash
alloy review hypotheses my-project
```

Presents accept/edit/reject choices over the generated hypotheses. See
[Hypothesis Format](../intent-capture/hypothesis-format.md) for the structure of a hypothesis.

### Ask an elicitation question

```bash
alloy ask my-project --mode scars
```

Starts an assistant-led interview.

### Create a formation brief

```bash
alloy brief create my-project \
  --epilogue-interaction et.interaction.checkout.submit-payment \
  --intent alloy.intent.gateway.payment-provider \
  --intent alloy.intent.functional-core.checkout-policy
```

Assembles a [Formation Brief](../runtime-artifacts/formation-brief.md) from the named interaction and intent records.

### Run through Foundry

```bash
alloy foundry run alloy.brief.checkout-payment.2026-06-06 \
  --dry-run-first
```

This could compile local artifacts and emit the appropriate Foundry event.

### Import Foundry trace feedback

```bash
alloy trace ingest my-project <event-id>
```

Looks up the Foundry trace and updates run feedback. See [Trace Feedback](../feedback/trace-feedback.md) for
how ingested traces flow back into Alloy.

Up: [Interfaces](interfaces.md) · Related: [Runtime Topology](../integration/runtime-topology.md)

*Source: Product Brief §21 (API and CLI Seed).*
