# Elicitation Assistants

Alloy needs assistant features because developers may struggle to express
intent records directly. The assistant should feel like a thoughtful senior
engineer interviewing the developer, not like a form generator.

Each mode approaches the same goal from a different angle, and each produces or
sharpens an [engineering intent record](../intent-model/engineering-intent-record.md).

## The six modes

- [The "Why is this here?" Assistant](assistant-why-is-this-here.md) — inspects code structures and asks targeted
  questions about why a boundary exists.
- [The "What Would Make You Angry?" Assistant](assistant-what-makes-you-angry.md) — surfaces intent by asking which changes
  the developer would reject outright.
- [The "Scar Tissue" Assistant](assistant-scar-tissue.md) — asks about past failures the developer is trying
  not to repeat.
- [The Technology-Choice Assistant](assistant-technology-choice.md) — starts from a stated technology choice and
  extracts the deeper capability it protects.
- [The Principle-Expansion Assistant](assistant-principle-expansion.md) — starts from a known principle and asks
  for its local meaning in this codebase.
- [The Intent Contradiction Assistant](assistant-contradiction.md) — notices when accepted intent conflicts with
  code, gates, or other intent.

Return to [Intent Capture](intent-capture.md) for the broader picture, including
[Codebase Archaeology](codebase-archaeology.md).

*Source: Product Brief §11 (Intent Elicitation Features).*
