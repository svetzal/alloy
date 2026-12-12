# AGENTS.md: the intent graph library (`crates/alloy-graph/`)

The graph of engineering intent, and the rules that work out how an intent
stands in a codebase. It is an RDF graph in an embedded Oxigraph store, in
memory. The web app calls it as `Alloy.Graph.Native`, through
`apps/web/native/alloy_graph_nif/`. The `assay` and `smelt` command lines in
`apps/` call it directly and through `crates/alloy-workbench/`. "Held", "out of
date" and "changed since it was checked" must mean the same thing in all of them,
so the rules stay here.

**Suggested subagent:** `rust-craftsperson`.

The code calls the shared catalogue "the atlas". They are the same thing.

## Rules

### The store and its homes

- The store is a derived view. It is built from the ontology files, the
  projection of the catalogue, the open repository's Turtle records and the
  journal, in that order. Do not add state that a rebuild cannot reproduce.
- Edits have two homes. Statements about the codebase, its local intents, its
  observations with their measures and findings, and its agents are written to
  the open repository's `.intent/codebase.ttl`, `.intent/intents.ttl` and
  `.intent/observations.ttl`. Everything else goes to the journal. The library
  writes nowhere else, never outside `<repo>/.intent/`, and never over a record
  file it could not read. With no journal open, an edit that needs one is
  refused.
- `.intent/` is an internal folder that developers commit and do not edit by
  hand. Its name is one constant, `repository::FOLDER`. There is no fallback to
  another name. Only its `.ttl` files are records. `smelt` keeps `guidance.md`
  there, and this library neither reads it nor writes it.
- The Turtle writer is deterministic and keeps a file's leading comment lines.
  Writing the same data twice must leave the file byte for byte the same.
- Replay and live commits go through the same function (`GraphStore::apply`).
  Keep it that way, or a rebuild stops matching the live state.
- The journal is append-only.
- The projection is deterministic: stable IRIs, no blank nodes, no clock.

### Names

- Each provisional namespace is one constant in `vocab.rs`. Do not spell a
  namespace IRI anywhere else in code or in the ontology files.
- Every minted identifier is a valid Turtle prefixed name: one namespace per
  kind (`vocab::Kind`), parts joined with dots. Mint with `vocab::mint` (strict,
  for keys that come from outside) or `vocab::instance` (for free text). Never
  build an identifier with `format!`. `GraphStore::check_export` proves that the
  whole store still round trips with nothing in angle brackets.

### Revisions and checks

- A revision pointer is `Revision::At` (the tree was that commit) or
  `Revision::NextAfter` (the tree was the pending next commit after it), stated
  with one of a pair of properties. Do not add a dirty flag, a boolean or a note
  for the same thing to the records. Say "next after", never plain "after".
- An observation written with a "next after" pointer keeps a fingerprint of the
  tree, taken at that moment. Never work one out afterwards for a run that is
  over. `GraphStore::resolve_draft` turns a pointer into "at" only when exactly
  one later commit has the same fingerprint, and otherwise leaves it. A
  codebase's fingerprint leaves out its `.intent` folder. The catalogue's covers
  only the check code: what is in `checks`, without its documentation (`.md`) and
  its `fixtures`, which cannot change a verdict. Each scope is one constant in `store.rs`.
- Git is read, never written. The gateway in `git.rs` runs git with
  `--no-optional-locks`, uses `hash-object` without `-w`, and never stashes,
  writes a tree or uses a temporary index. This holds for the open repository
  and for the catalogue.

### How an intent stands

- How an intent stands in a codebase is worked out from its stance and its
  observation. Do not store it.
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
  description, required flag, language and run. `covered` in `domain/asked.rs`
  lists the properties that count. Keep it a list of what counts, never of what
  is left out, and do not add to it without asking.
- She decided that a pure rewording does not count as "Intent changed", because
  the code has no new target to meet. That is all she decided. The library reads
  it this way: a merge of two claims of the same kind is a rewording, for their
  texts as they stood at the merge, and an edit of a claim's text is a change.
  Recorded fingerprints are never rewritten and `intent_fingerprint` does not
  hide a merge. The comparison is in `domain/asked.rs`, and the standing and
  `o:heldBefore` both use it. Do not compare two intent fingerprints anywhere
  else.
- A merged claim keeps `k:wordingAtMerge` and `k:rewordedAs`, and has no kind
  and no `k:statement`. Do not give it back its `k:statement`: one that is there
  means that its catalogue record changed after the merge.
- An edit to one intent changes how that intent stands and no other. An
  observation is stale only when the check code changed (`checks/`), never
  because an intent record did. Do not put intent records back into a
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
- `Standing::left_out` says which intents a run of every check leaves out. What
  a tool found is never a reason to leave an intent out.
- A check that finds nothing wrong and cannot show that the intent is held
  (`Verdict::FoundNoFault`) is recorded as "could not tell", with its measures
  and its note, like a check that gave no verdict (`Verdict::NoVerdict`). The
  records do not say which of the two it was, so a standing cannot either. Do
  not guess it from the measures or from the words of a note.
- This library runs no checks and knows nothing of processes, caches or command
  lines. That is the work of `apps/assay/` and `crates/alloy-workbench/`.

### Which intents are for a codebase

- `ecosystems::of_codebase` says which projects a codebase has: folders, each with
  what it is written in. It reads the catalogue's `ecosystems.toml`, the folders of
  the codebase, and the `ecosystems` and `leave_out` of its `assay.toml`, which a
  person wrote. With `ecosystems` there, the codebase is one project at its root. It
  is here so that the web app and the command lines give one answer. It only reads.
- The outermost folder with an ecosystem stands for it in everything below it. An
  inner folder is a project only when it adds an ecosystem, and `Project::checked`
  has only those it adds.
- Which folders are entered is decided in `ecosystems/files.rs` and nowhere else.
  The answer depends on the files of the codebase alone: never on git being there or
  on what a person set for themselves.
- `DomainModel::intents_for` is the one rule for "for this codebase": the intents for
  any of its projects. For a project, they are the general intents and those of its
  ecosystems. A general intent is left out when one for the project specializes it,
  because that one stands for it. An intent in a nested ecosystem needs each
  ecosystem it is nested in, in one project (`DomainModel::is_for`).
- `DomainModel::without_record` lists the intents that have neither a decision
  nor an observation: those that nothing checks, and those with a check and no
  recorded result. An intent with a check for the codebase is listed even when
  another stands for it, because a run of every check runs it. The list is
  worked out when it is asked for. Do not store it.

### Whether a catalogue can be used

- `catalogue::examine` finds every problem of a catalogue. It reads records with
  `projection::Record`, projects them with `projection::project`, and reads
  `ecosystems.toml` with the types of `ecosystems`. Do not write a second parser:
  what is found sound there must be what can be used. A new reason to refuse or
  leave out a part of a record is a `Fault` of `projection::project`, so both
  report it.
- Only what is closed in code is checked against a list: the statuses and the
  relation types. A category and a type of evidence are open.
- An `id` can recur in another folder, because the key is what names an intent.
- It looks at what a check is, and runs none.

### What is guidance

- `DomainModel::guidance` says which of a codebase's decisions are guidance for
  whoever changes its code, and what there is to say about each: what it adopted
  and what it decided against. What was put off and what nobody decided about are
  left out. So is everything a check found: the types have no place for it.
- An adopted intent that another adopted one specializes is left out, because
  that one stands for it, but only where that one applies too: on the same paths,
  and in each project that the one left out is for. What the codebase itself said
  of the one left out moves to the one that stands for it. One that the codebase
  gave its own strategy stays.
- Guidance is worked out when it is asked for. Do not store it.

### The intent model

- The model is the Engineering Intent Record in `docs/intent-model/`:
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

- `unsafe_code` is denied. A fault in this library can stop the web app.
- Time, identifiers, git and the author's name come in through
  `env::Environment`. Tests pass fixed ones.
- Tests never write to `tests/fixtures/`. They copy what they change to a
  temporary folder.
- This is a public repository. Keep personal paths, host names and e-mail
  addresses out of the fixtures.

## Layout

- `ontology/` holds the three ontology files. They are compiled into the
  library.
- `shapes/intent.ttl` is a proposal in SHACL. Nothing loads it. Keep it in step
  with the ontology.
- `src/` has `vocab` (namespaces and terms), `projection` (TOML to RDF),
  `journal`, `edit` (the pending change set), `store` (build, apply, query,
  views), `repository` (reading and writing a repository's Turtle records),
  `revision` (the two-form pointer and the tree fingerprint), `git` (the gateway
  that reads them), `env` (injected effects), `ecosystems` (the projects of a
  codebase and what each is written in), `catalogue` (what is wrong in a catalogue), `domain` and `report` (one codebase as plain data for a page; it
  copies from the read model and decides nothing).
- `src/domain/` is the read model, with `commands`, `describe`, `codebase` for
  standings, `asked` for what an intent asks and whether a check of it still
  counts, `cases` for broader threats, `arrange` for sorting threats from a
  file, `check` for recording what checks found, `resolve` for settling "next
  after" pointers, `without_record` for the intents that are for a codebase and
  that nothing is recorded about, and `guidance` for what was decided, as guidance
  for whoever changes the code.
- `tests/fixtures/atlas/` is a small catalogue with one broken record.
  `tests/fixtures/repo/` is a repository with an intent that changed after it
  was checked, a drifted intent that is scoped to one path, one held and not
  recorded, one declined with the codebase's own expectation, and one adopted
  and unchecked. Its observations were made by `cmv`, the tool before `assay`, and
  must stay readable.

## Quality gate

Run these at the repository root. All must be green before you push:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
cargo audit
```

Read the crate sources in `~/.cargo/registry` before you write against the
Oxigraph API. It changed in recent releases.
