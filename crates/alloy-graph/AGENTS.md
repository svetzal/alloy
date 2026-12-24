# AGENTS.md: the intent graph library (`crates/alloy-graph/`)

The graph of engineering intent, and the rules that work out how an intent
stands in a codebase. It is an RDF graph in an embedded Oxigraph store, in
memory. The `assay` and `smelt` command lines and the desktop app, all in
`apps/`, call it directly and through `crates/alloy-workbench/`. "Held", "out of
date" and "changed since it was checked" must mean the same thing in all of them,
so the rules stay here.

**Suggested subagent:** `rust-craftsperson`.

The code calls the shared catalogue "the atlas". They are the same thing.

## Rules

### The store and its homes

- The store is a derived view. It is built from the ontology files, the
  projection of the catalogue and the open repository's Turtle records, in that
  order. Do not add state that a rebuild cannot reproduce. After a save the model is
  what reading the files again gives.
- Edits have two homes, and both are files in git. Statements about the codebase,
  its local intents, its observations with their measures and findings, and its
  agents are written to the open repository's `.intent/codebase.ttl`,
  `.intent/intents.ttl` and `.intent/observations.ttl`. Statements about a shared
  intent are written to its record in the catalogue, [wherever that is](#where-a-record-is),
  and those about a claim that stands on its own to its file, `claims/<key>.toml`. An edit
  that neither has a place for is refused, and so is one of the `pack.toml` of a
  [language pack](#language-packs), which people write by hand. There is no third home. Git is the history
  of both: do not add a journal, a list of saved edits or an undo of a saved edit.
- `GraphStore::commit` is the one way to save. It works out every file first, and
  writes nothing when any part is refused. It never writes over a file that it could
  not read, or that changed on disk since it was read, and never over a file that
  came where a new one was to go. The catalogue is written first. When a write fails
  part way, the error names the files that were written and those that were not.
- `.intent/` is an internal folder that developers commit and do not edit by
  hand. Its name is one constant, `repository::FOLDER`. There is no fallback to
  another name. Only its `.ttl` files are records. `smelt` keeps `guidance.md`
  there, and this library neither reads it nor writes it. A save never goes through a
  link that leads out of the folder.
- The Turtle writer is deterministic and keeps a file's leading comment lines.
  Writing the same data twice must leave the file byte for byte the same.
- The projection is deterministic: stable IRIs, no blank nodes, no clock.

### Edits to the catalogue's files

- Stacey Vetzal decided on 2026-12-12 that the catalogue's TOML files are the master
  copy, that an edit in an app writes them, and that a person commits. The rules below
  serve that.
- Change the lines of the field that the edit is about and nothing else. People write
  these files: comments, the order of keys, quotes, inline tables, `[[relations]]` and
  line endings stay. `record_text.rs` does this on text alone. An entry of a list that
  is removed takes the comment lines directly above it along.
- **Never write a text that does not say what was shown.** The new text goes through
  `projection::project_record`, and has to make exactly the statements that the model
  has for the record, with evidence named by its new place. If not, the save is
  refused. This is also what refuses everything a file has no place for, so do not
  drop the comparison for an edit that seems safe.
- **Never leave a record with a problem that it did not have.** The rules are those of
  `catalogue::examine`. Do not write a second set. A problem that was there before does
  not stop an edit of something else.
- The records of a codebase can be read and edited with no catalogue open (`Inputs::atlas`
  is `None`). An edit to the catalogue is refused then.
- Only a catalogue that was opened as working files can be changed (`Inputs::editable`).
  Only `.toml` files below the catalogue's `intents/`, the `intents/` of its packs and
  `claims/` are written or
  removed, and never through a link that leads out of them. A claim file is the one
  kind of file that can be removed.
- An intent has one threat, one expectation and one tradeoff: its own, or one that
  stands on its own. The files have no place for a second one of a kind, for a claim
  that no intent holds and that has no file, for another kind for a claim, for a link to
  the claim of another intent, or for support or a contest. Do not add a field for one
  of these without asking.
- **Evidence is named by its place in the file.** When one is removed, those after it
  get the next lower number, as they do when a person deletes the lines. An
  observation that is there already keeps the number it was written with, so it can
  then point at another piece of evidence, or at none. The intent counts as changed
  since that check, so the check is not relied on. What is recorded in the same save
  gets the new numbers.
- The key of a new intent is the name that the projection gives its file, so a decision
  about it can be in the same save. Renaming a record is not supported.

### Claims that stand on their own

Stacey Vetzal was asked whether a threat can be a case of a broader one and two intents
can share a reason. She answered on 2026-12-12: "Yes, let the catalogue files link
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

### Language packs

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
- A catalogue needs no `packs/`. Only `pack.toml` and the records in `intents/` are read in
  the folder of a pack.

### Where a record is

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

### Names

- Each provisional namespace is one constant in `vocab.rs`. Do not spell a
  namespace IRI anywhere else in code or in the ontology files.
- Every minted identifier is a valid Turtle prefixed name: one namespace per
  kind (`vocab::Kind`), parts joined with dots. Mint with `vocab::mint` (strict,
  for keys that come from outside) or `vocab::instance` (for free text). Never
  build an identifier with `format!`. A test in `tests/repository.rs` writes the whole
  store out and reads it back, with nothing in angle brackets.

### Revisions and checks

- A revision pointer is `Revision::At` (the tree was that commit) or
  `Revision::NextAfter` (the tree was the pending next commit after it), stated
  with one of a pair of properties. Do not add a dirty flag, a boolean or a note
  for the same thing to the records. Say "next after", never plain "after".
- An observation written with a "next after" pointer keeps a fingerprint of the
  tree, taken at that moment. Never work one out afterwards for a run that is
  over. `GraphStore::resolve_draft` turns a pointer into "at" only when exactly
  one later commit has the same fingerprint, and otherwise leaves it. When the named
  commit was amended or rebased, `RevisionGateway::children` looks for what follows
  from the commit that has its author and author time. A
  codebase's fingerprint leaves out its `.intent` folder. The catalogue's covers
  only the check code: what is in `checks` and `packs`, without the records in
  `packs/*/intents`, and without documentation (`.md`) and `fixtures`, which cannot
  change a verdict. A folder called `intents` deeper in the code of a check is code. Each scope is one constant in `store.rs`.
- Git is read, never written. The gateway in `git.rs` runs git with
  `--no-optional-locks`, uses `hash-object` without `-w`, and never stashes,
  writes a tree or uses a temporary index. This holds for the open repository
  and for the catalogue.

### How an intent stands

- How an intent stands in a codebase is worked out from its stance and its
  observation. Do not store it.
- Stacey Vetzal decided on 2026-12-23 that when a codebase changes its decision, every
  expectation of its own intent goes, whether it was the reason or was added later. The
  records do not tell the two apart. The same decision with another reason adds to them.
- Intent leads and code follows. An observation keeps `o:intentFingerprint`:
  what the intent asked of the codebase when it was recorded. It is worked out
  by `DomainModel::intent_fingerprint`, from the read model and never from file
  bytes. Record it only when what is loaded stands for what was checked. When it
  differs from the fingerprint now, the intent stands as
  `StandingKind::IntentChanged`, whatever the observation found. The one
  exception is a rewording, below. An observation without one makes no claim.
- Stacey Vetzal decided on 2026-12-11 that another parent (`i:specializes`) does
  not make an intent stand as "Intent changed", because the code has no new
  target. She agreed to the general rule: only the six fields (capability,
  threat, expectation, strategy, evidence, tradeoff) and the scope count, on the
  shared intent and on the codebase's own. The library reads it this way: of a
  claim the kind and the text count, and of an evidence requirement its type,
  description, required flag, language, run, tool and rules. The last two came with
  those fields, which she approved, because they are what the intent asks. `covered` in `domain/asked.rs`
  lists the properties that count. Keep it a list of what counts, never of what
  is left out, and do not add to it without asking.
- She decided that a pure rewording does not count as "Intent changed", because
  the code has no new target to meet. That is all she decided. The library reads
  it this way: an intent that uses a claim file in place of its own words is
  reworded, for the two texts as they stood at that moment, and an edit of a claim's
  text is a change. The same holds for a merge of two claims of the same kind that a
  codebase's records have.
  Recorded fingerprints are never rewritten and `intent_fingerprint` does not
  hide a merge. The comparison is in `domain/asked.rs`, and the standing and
  `o:heldBefore` both use it. Do not compare two intent fingerprints anywhere
  else.
- A claim whose place another took keeps `k:wordingAtMerge` and `k:rewordedAs`, and has
  no kind and no `k:statement`. Do not give it back its `k:statement`: one that is
  there means that its record got words of its own after that.
- The search for an earlier form of an intent leaves out the old words of other
  intents. A claim that a hundred intents use has a hundred of them, and they say
  nothing about this one.
- `edited` on a row says that a draft adds, rewords or takes out something of the
  intent, its capability, its evidence or a claim in its own words. An edit of a claim
  that stands on its own marks that claim and no intent. An edit that is taken back
  leaves no mark.
- An edit to one intent changes how that intent stands and no other. An
  observation is stale only when the check code changed (`checks/`, or `packs/` without
  its records), never because an intent record did. Do not put intent records back into a
  fingerprint of the whole catalogue.
- `o:heldBefore` carries over only from an observation of the intent as it is
  asked now (`DomainModel::held_as_asked`). A check that fails after the intent
  changed is "not held", not "drifted".
- The reasons not to rely on a check are the variants of `domain::Doubt`. A
  check read from a catalogue with uncommitted changes is in doubt until one
  later commit is known to be what was read.
- A codebase keeps one observation of each intent: the latest. Git is the
  history of `.intent/observations.ttl`. Record what checks found with
  `check::draft`, from a model of the codebase and the catalogue as they were
  when the checks ran. Record every observation through `commands::Recorder`,
  which removes the one it replaces with its measures and findings and keeps
  `prov:wasDerivedFrom` links good. Name an observation with
  `commands::observation_name`, for its codebase and intent only. Do not add a
  list of earlier observations to the read model.
- An intent can have several reports of one run, one for each check and project.
  `Report::joined` makes one of them, and has the rules for it. Give it all of them in
  one step. Never join them two at a time: what two signals come to does not say that
  they differed, or that a number was a map.
- `DomainModel::left_out` says which intents a run of every check leaves out, and why:
  what was declined or put off, what a person said does not apply, and what its status
  says should no longer guide work (`LeftOut::Retired`), unless the codebase adopted it.
  What a tool found is never a reason. `Standing::left_out` knows only what was
  recorded here and not the status, so do not choose what to run with it.
- What a tool found with older check code needs attention (`Standing::group`), whether it
  found the intent held or found that it does not apply. The word of a person that an
  intent does not apply stays with what does not apply, whatever the check code is now.
  No check code stands behind it, so `ObservationView::stale` is never true for it.
- A check that finds nothing wrong and cannot show that the intent is held
  (`Verdict::FoundNoFault`) is recorded as "could not tell", with its measures
  and its note, like a check that gave no verdict (`Verdict::NoVerdict`). The
  records do not say which of the two it was, so a standing cannot either. Do
  not guess it from the measures or from the words of a note.
- A piece of evidence is a check when it names a program (`run`), or a linter and
  its rules (`tool` and `rules`). `EvidenceView::check` says so, and
  `domain/named_check.rs` is the one place that decides it. Never decide it from the
  type of the evidence, because a type can be any word, or from `run` alone.
- The rules of a linter have no order in the graph. Compare and show them sorted.
- This library runs no checks and knows nothing of processes, caches, command
  lines or the settings of a linter. That is the work of `apps/assay/` and `crates/alloy-workbench/`.

### Which intents are for a codebase

- `ecosystems::of_codebase` says which projects a codebase has: folders, each with
  what it is written in. It reads the catalogue's `ecosystems.toml`, the folders of
  the codebase, and the `ecosystems` and `leave_out` of its `assay.toml`, which a
  person wrote. With `ecosystems` there, the codebase is one project at its root. An
  empty list, `ecosystems = []`, is an answer and not a mistake: that project has no
  ecosystems, so only the general intents are for the codebase. It
  is here so that every front end gives one answer. It only reads.
- The outermost folder with an ecosystem stands for it in everything below it. An
  inner folder is a project only when it adds an ecosystem, and `Project::checked`
  has only those it adds.
- Which folders are entered is decided in `ecosystems/files.rs` and nowhere else. The walk
  itself is `FileGateway::walk`, which also leaves out what the codebase's `.gitignore`
  files name. A check that reads files of the codebase itself gets them from
  `ecosystems::files_named`. Do not write another walk.
  The answer depends on the files of the codebase alone: never on git being there or
  on what a person set for themselves.
- `DomainModel::intents_for` is the one rule for "for this codebase": the intents for
  any of its projects. For a project, they are the general intents and those of its
  ecosystems. A general intent is left out when one for the project specializes it,
  because that one stands for it. An intent in a nested ecosystem needs each
  ecosystem it is nested in, in one project (`DomainModel::is_for`). An intent whose
  status says that it should no longer guide work (`Status::guides_work`) is for no
  codebase, and stands for nothing.
- `DomainModel::without_record` lists the intents that have neither a decision
  nor an observation: those that nothing checks, and those with a check and no
  recorded result. An intent with a check for the codebase is listed even when
  another stands for it, because a run of every check runs it. One whose status says
  that it should no longer guide work is not listed, because a run of every check leaves
  it out. The list is worked out when it is asked for. Do not store it.
- `DomainModel::undecided` lists the intents for a codebase that nobody decided
  about, whatever a check found. It leaves out one that a person said does not apply,
  and one whose status says that it should no longer guide work.
  `assay adopt --all` adopts these. `DomainModel::held_undecided` lists those that a
  check found held, by the same rule, and `assay adopt --held` adopts them. A front end
  that offers to adopt many at once takes them from one of these two. A person who names
  an intent can adopt it whatever its status is. A general intent that another stands for is
  among them when it has a check for the codebase, because that check runs.

### Whether a catalogue can be used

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
- It looks at what a check is, and runs none. It does not know which linters `assay`
  can read, or which rules a linter has.

### What is guidance

- `DomainModel::guidance` says which of a codebase's decisions are guidance for
  whoever changes its code, and what there is to say about each: what it adopted
  and what it decided against. What was put off and what nobody decided about are
  left out. So is everything a check found: the types have no place for it. The rules
  of a linter that an intent names are guidance, for the ecosystems of the codebase.
- An adopted intent that another adopted one specializes is left out, because
  that one stands for it, but only where that one applies too: on the same paths,
  and in each project that the one left out is for. What the codebase itself said
  of the one left out moves to the one that stands for it. One that the codebase
  gave its own strategy stays.
- Guidance is worked out when it is asked for. Do not store it.

### The intent model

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

### Code

- `unsafe_code` is denied.
- `time.rs` is the one place that writes a time or a date to a record and reads it back.
  It is stricter than the date library: a time is RFC 3339, in UTC when it is written.
  Never use `parse` of `jiff` for a record. It takes forms that other readers refuse.
- Files, time and git come in through `env::Environment`, and identifiers through
  `env::IdSource`. Tests pass fixed ones. A public function that reads files without a
  store takes the `files::FileGateway` as its first parameter.
- **Every read and every write goes through `files::FileGateway`.** `std::fs`, and the
  methods of `Path` that look at the disk, are used in `files/disk.rs` and `git.rs` and
  nowhere else in `src/`. Do not add a way around it, or a default that a caller does not see.
  Neither gateway holds a rule: what an answer means is decided by what asks.
- `files::MemoryFiles` is for tests and examples, also those of the front ends, which
  have it in a `MemoryComputer`. `MemoryFiles::contents` shows that no file changed. When a
  gateway gets a new method or behaviour, add a case to `tests/files.rs`. Each case there
  runs on files in memory in every build, and on disk when somebody asks for it.
- No test that runs by default does I/O. `common::environment_on` gives the effects on
  files in memory, and `common::fixtures_in_memory` the fixtures. `tests/undecided.rs`
  shows how. A test that needs the disk or git is marked
  `#[ignore = "integration: <what it needs>"]`, and what it decides is also tested without
  I/O. `MemoryFiles` does not read `.gitignore` files, so a test about them needs the disk.
- The gates do not run the ignored tests. Run them after a change to `files/disk.rs`,
  `files/memory.rs`, `git.rs` or the crates that those use:

  ```bash
  cargo test -p alloy-graph --test files --test git --test projects -- --ignored
  ```
- Tests never write to `tests/fixtures/`. The fixtures in memory are a test's own to
  change. A test on disk copies what it changes to a temporary folder. A new fixture file
  also goes in the list `FIXTURES` in `tests/common/fixtures.rs`, which the tests of
  `apps/desktop/` use too.
- After a change to how records are written, try every edit on every record of a real
  catalogue. The test makes its own copy and changes nothing in the folder you name:

  ```bash
  ALLOY_EDIT_TRIAL=~/guidelines cargo test --release -p alloy-graph \
    --test catalogue_edits -- --ignored --nocapture
  ```
- This is a public repository. Keep personal paths, host names and e-mail
  addresses out of the fixtures.

## Layout

- `ontology/` holds the three ontology files. They are compiled into the
  library.
- `shapes/intent.ttl` is a proposal in SHACL. Nothing loads it. Keep it in step
  with the ontology.
- `src/` has `vocab` (namespaces and terms), `projection` (TOML to RDF),
  `edit` (the edits that are not saved yet), `store` (building and saving, and
  `query` and `export`, which only tests use), `repository` (a repository's Turtle
  records), `catalogue_files` (what an edit makes of the catalogue's records),
  `claim_files` (what a claim file says, and TOML to RDF for it),
  `pack_files` (the same for a language pack),
  `record_homes` (which file each record is in, and where one belongs),
  `record_text` (changing a field of a file and nothing else), `files` (the gateway
  to files: `files/disk.rs` is the file system, `files/memory.rs` holds them in memory),
  `revision` (the two-form pointer and the tree fingerprint), `git` (the gateway
  that reads them), `env` (injected effects), `ecosystems` (the projects of a
  codebase and what each is written in), `catalogue` (what is wrong in a
  catalogue) and `domain`.
- `src/domain/` is the read model, with `commands`, `describe`, `codebase` for
  standings, `asked` for what an intent asks and whether a check of it still
  counts, `cases` for broader threats, `shared` for the claims that stand on their own,
  `new_intent` for the name and the fields of a
  new record, `check` for recording what checks found, `resolve` for settling "next
  after" pointers, `without_record` for the intents that are for a codebase and
  that nothing is recorded about, and `guidance` for what was decided, as guidance
  for whoever changes the code, and `named_check` for what makes a piece of evidence a
  check.
- `tests/common/example.rs` is what the examples in the documentation of the store start
  from.
- `tests/fixtures/atlas/` is a small catalogue with one broken record.
  `tests/fixtures/repo/` is a repository with an intent that changed after it
  was checked, a drifted intent that is scoped to one path, one held and not
  recorded, one declined with the codebase's own expectation, and one adopted
  and unchecked. Its observations were made by `cmv`, the tool before `assay`, and
  must stay readable.

## Quality gate

Run the gates in [the root `AGENTS.md`](../../AGENTS.md#ci). All must be green before you
push.

### Fuzzing

`fuzz/` has a target for each text that this library takes apart itself. No gate runs
them. Run one for a minute or more after a change to the code it is about:

| Target | Run it after a change to | What it asserts |
| --- | --- | --- |
| `time` | `time.rs` | It reads what a second reader in the target reads. What is read can be written, and then reads as the same second and day. |
| `record_edit` | `record_text.rs`, `catalogue_files.rs`, or how a command changes a text | An edit is saved as it was shown, or refused with the file as it was. Nothing outside the field changes, and Windows line ends stay. |

```bash
cargo install cargo-fuzz --locked   # one time; a nightly toolchain has to be there too
cd crates/alloy-graph
mkdir -p fuzz/corpus/time
cargo +nightly fuzz run -s none time fuzz/corpus/time fuzz/seeds/time -- -max_total_time=60
```

- `-s none` leaves the address sanitizer out. This code has no `unsafe`, and it runs
  about twice as fast without.
- The targets use the public interface only. Do not make something public for them.
- When a target finds a fault, write an ordinary test that fails on it, fix the fault, and
  add the input to `fuzz/seeds/`. Do not weaken what the target asserts.
- `fuzz/` is a workspace of its own with its own lock file, so the gates need no nightly
  compiler and do not look at its dependencies.

### Benchmarks

`benches/reading.rs` measures how long it takes to read a catalogue of 600 records, which
it makes in memory. No gate runs it. Run it before and after a change to `projection`,
to how the store is built or to `GraphStore::domain`:

```bash
cargo bench -p alloy-graph --bench reading -- --save-baseline before
cargo bench -p alloy-graph --bench reading -- --baseline before
```

Do not run it while something else keeps the computer busy. It does not measure git, which
takes most of the time of a command such as `assay status`.

Read the crate sources in `~/.cargo/registry` before you write against the
Oxigraph API. It changed in recent releases.
