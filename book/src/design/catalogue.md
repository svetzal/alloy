# What a catalogue holds

A catalogue has records of intents, claims that stand on their own, and language packs. This
page has the rules for what each means and where it is. The guide says
[how to write them](../guide/editing-a-catalogue.md).

## Claims that stand on their own

Stacey Vetzal was asked whether a threat can be a case of a broader one and two intents
can share a reason. The answer, on 2026-12-12, was: "Yes, let the catalogue files link
reasons". That licenses the fields below and no others.

A claim that stands on its own has a file, `claims/<folder>/<slug>.toml`, beside
`intents/`. Its key is the path under `claims/` without `.toml`.

```toml
kind = "threat" # or expectation, or tradeoff
text = "A reader cannot tell what the code is for."
case_of = ["comprehension/understanding"] # only on a threat: broader threats, by key

[[reworded]] # an intent whose own words this claim took the place of
intent = "team/rust/say-why"
was = "Nobody knows why the code is as it is." # the words it had
as = "A reader cannot tell what the code is for." # the words of this claim at that moment
```

A record gives each reason in its own words, or names a claim file of that kind:

```toml
threat = "Nobody knows why the code is as it is."
threat_case_of = ["comprehension/purpose"] # its own threat is a case of these

threat = { claim = "comprehension/purpose" } # or it rests on this claim file
```

- A catalogue needs no `claims/`. Without it, every record means what it meant.
- `threat_case_of` goes with a threat in the record's own words. A claim file says
  itself what it is a case of. Only a claim file has cases.
- The name of a claim file in the graph starts with `claims`:
  `claims/comprehension/purpose.toml` is `claim:claims.comprehension.purpose`. An
  intent's own claim is `claim:<intent key>.<field>`. To keep the two apart, no intent
  can have `claims` as its first folder. `vocab::shared_claim` makes the name and
  `vocab::shared_claim_key` reads it. A claim file has to be in a folder.
- **Using a claim file says that the old words and the words of the claim mean the same.**
  The `[[reworded]]` entry keeps both, also when the two texts are equal, because the
  name of a claim is a part of what an intent asks. A check made on the old words then
  still counts, for as long as the claim says what `as` says. Edit the text of the claim
  and every intent that uses it reads as changed. Entries are projected to what a merge
  states, so there is one rule, in `domain/asked.rs`.
- An entry covers the intent's own words only. A check that was made while the intent
  used one claim does not carry over to another claim, or to words of its own.
- An entry is for an intent that uses the claim now. One for an intent that has words of
  its own again, or uses another claim, is a problem in `catalogue::examine`: it says
  nothing that is so, and it would count again unseen if the intent came back. The
  library takes the entry out when it gives an intent its own words.
- A claim file that nothing uses is not a problem. A person can write the broad threats
  first. It can be removed when no intent uses it and no threat is a case of it.
- A record that names a claim file that is not there or cannot be read is reported. It is
  read without that reason, and everything else still loads.

## Language packs

Stacey Vetzal decided on 2026-12-22 that a language pack declares which general intents
it checks, so that adding a language never means an edit of a shared intent. That
licenses the file below and no other field. The decision of the same
day is that a pack also holds the intent records of its language.

```text
packs/rust/pack.toml                     # which general intents it checks, and how
packs/rust/intents/team/rust/x.toml      # the record of team/rust/x
packs/rust/checks/x.sh                   # named as run = "packs/rust/checks/x.sh"
packs/rust/fixtures/                     # what the checks are tried on
```

The folder under `packs/` is an ecosystem. Each part is optional: a pack can have records
and no `pack.toml`. This is a `pack.toml`:

```toml
[[checks]]
intent = "team/say-why" # a general intent, by key
type = "static-check"
run = "packs/rust/checks/say-why.sh" # or tool and rules
description = "Each public item says why."
required = true
```

- **The intent says what, and the pack says how.** An entry has the fields of an entry of
  `evidence`, with `intent` and without `language`: the folder names the language, and it
  is an ecosystem of `ecosystems.toml`. A pack can have several checks of one intent.
- **A check of a pack is no part of what the intent asks.** It never counts in
  `intent_fingerprint`. A pack says how one language is looked at. When it changes, the
  code has no new target to meet, so no intent may stand as "Intent changed" for it in
  any codebase. What the record of the intent itself says counts as it always did.
- **A pack is check code.** It decides what runs, so a change to a `pack.toml` makes
  earlier checks out of date, as a change under `checks/` does.
- `DomainModel::evidence` is the one place that puts the evidence of an intent and the
  checks of the packs together. Do not join them in a front end. `EvidenceView::pack`
  says which pack a piece is from, and `EvidenceView::from_pack` says it in words.
- In the graph, a pack is apart from what intents ask. Each has a graph of its own, and
  its checks point at the intent with `i:evidenceOf`. Nothing states
  `i:requiresEvidence` for them.
- A check is named by the pack, the intent and its place among the checks that the pack
  has of that intent: `evidence:packs.rust.team.say-why.1`. An entry for another intent
  gives it no new name. To keep these names apart from the evidence of a record, no
  intent can have `packs` as its first folder. `local` is kept in the same way, for what
  belongs to one codebase. `vocab::kept_for` has all three.
- **People write `pack.toml` by hand.** An edit, a removal or a renumbering of a check of a pack
  is refused, and the message names the file. Offer no control for one. The records in a
  pack are edited like any other.
- A pack checks general intents only. The check of an intent in the folder of an
  ecosystem goes in the evidence of its own record.
- A general record can still name a `language` in its own evidence. It is read and used,
  because older commits of catalogues have it. `catalogue::examine` reports it when
  `ecosystems.toml` declares the language, and says which pack to move it to.
- Entries are read one by one. One at fault is left out with a warning in
  `BuildReport::pack_warnings`, which people are shown, and everything else loads. A
  pack for a folder that `ecosystems.toml` does not declare is left out whole.
- A catalogue needs no `packs/`. The graph is built from `pack.toml` and the records in
  `intents/`, and from nothing else in the folder of a pack. `assay calibrate` reads its checks
  and its `fixtures`.

## Where a record is

Records are under the `intents/` at the root, which has to be there, and under
`packs/<ecosystem>/intents/`. `record_homes.rs` is the one place that says which file a
record is in and where one belongs. Do not build the path of a record from its key
anywhere else. `DomainModel::record_path` gives it to a front end.

- **The key is the path under the `intents/` that the record is in**, whichever that is. So a
  record that moves keeps its key, its identifier, what it asks and how it stands. Only
  the path that is kept as its source changes.
- An edit is written to the file where the record is.
- A record belongs in the pack of the outermost ecosystem in its key that has a pack with an
  `intents/` folder, or else in the `intents/` at the root. A new record goes there. With
  a pack for `elixir` and none for `phoenix`, `team/elixir/phoenix/x` is in the Elixir pack.
- `catalogue::examine` reports a record at the root that belongs in a pack, and a record in
  a pack whose key has no folder with the name of that pack. Both are still read and used,
  because older commits of catalogues have records at the root.
- Two files with one key are two records of one intent. The one at the root is used, or
  else the one in the first pack by name. The other is never loaded, and is reported.
- The folder of a pack is no catalogue, although it has an `intents/`. `catalogue::is_root`
  tells them apart.

## Whether a catalogue can be used

- `catalogue::examine` finds every problem of a catalogue. It reads records with
  `projection::Record`, projects them with `projection::project`, reads and projects
  packs with `pack_files`, and reads
  `ecosystems.toml` with the types of `ecosystems`. Do not write a second parser:
  what is found sound there must be what can be used. A new reason to refuse or
  leave out a part of a record is a `Fault` of `projection::project`, and of a pack one
  of `pack_files`, so both report it.
- Only what is closed in code is checked against a list: the statuses and the
  relation types. A category and a type of evidence are open.
- An `id` can recur in another folder, because the key is what names an intent.
- It looks at what a check is, and runs none. `assay calibrate` runs them, through the code
  that runs and reads a check in `assay check`, so that what it proves is what a real run does. It does not know which linters `assay`
  can read, or which rules a linter has.
