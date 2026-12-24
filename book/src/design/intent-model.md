# The intent model in the graph

How the [Engineering Intent Record](../spec/intent-model/engineering-intent-record.md) of the
specification is kept in the graph.

## Claims, statuses and cases

- The model is the Engineering Intent Record in `book/src/spec/intent-model/`:
  capability, threat, expectation, strategy, evidence and tradeoff, with scope,
  status, sources and confidence. A claim is a threat, an expectation or a cost
  and nothing else. When an intent applies is said by its expectation and its
  scope, never by a condition on a claim. The statuses are the seven of
  `domain::Status`, and nothing changes a status but a person. Do not add a
  field, a kind or a status without asking.
- `k:caseOf` (a threat is a case of a broader threat) is an addition of that
  sort in the knowledge layer. Stacey Vetzal agreed that it is part of the
  model. It does not license another field. It is stated on the narrower threat,
  only between threats, and never in a circle. It stays out of
  `intent_fingerprint`.
- Walk `k:caseOf` links only with the functions in `domain/cases.rs`. They visit
  a threat once, because a damaged file can hold a circle. The intents behind a
  threat and their standings are worked out there. Do not store them.
- Knowledge never points at intent. The intents that depend on a claim are a
  worked-out list, never an editable property of the claim.
- Implications (no reasons, contested, replaced, unused, shared, same wording)
  are worked out from the model. Do not store them.
- Text for people never names a resource by its IRI, a prefixed name or a
  storage word such as triple or named graph.
- Plain words, sentence case headings, no em dashes.
