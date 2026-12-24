# How an intent stands

Whether an intent is held, has drifted, has changed since it was checked, or rests on a
check that can no longer be trusted. The rules are the same in every front end, because
`crates/alloy-graph/` works them out for all of them.

## Decisions, checks and standings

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
  target. The same decision has the general rule: only the six fields (capability,
  threat, expectation, strategy, evidence, tradeoff) and the scope count, on the
  shared intent and on the codebase's own. The library reads it this way: of a
  claim the kind and the text count, and of an evidence requirement its type,
  description, required flag, language, run, tool and rules. The last two came with
  those fields, which Stacey approved, because they are what the intent asks. `covered` in `domain/asked.rs`
  lists the properties that count. Keep it a list of what counts, never of what
  is left out, and do not add to it without asking.
- Stacey also decided that a pure rewording does not count as "Intent changed", because
  the code has no new target to meet. That is all that was decided. The library reads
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
- Stacey Vetzal decided on 2026-12-24 that `assay check` fails only on what got worse, so
  that a new project that adopts everything does not start with a red build. An adopted
  intent that is not held fails it when it is broken (`Standing::broken_since`): it was held
  before, as it is asked now, or the observation recorded before this run was "could not
  tell" for the intent as it is asked now. A check that gave no verdict fails it only when the
  intent was held before (`Standing::held_before`). Everything else that is wrong is reported
  and does not fail it. The exit codes are in [the reference](../reference/assay.md#exit-codes).
- "Could not tell" counts there because a check that only looks for faults never records
  "held", so a fault that it newly finds is a break. This has a known limit. When somebody
  records the fault with `--apply`, the observation says "not held" and nothing says that it was
  ever better, so the next run does not fail. An intent that was recorded as held has no such
  limit: `o:heldBefore` carries over from each observation to the next, also through "could not
  tell".
- Stacey Vetzal decided on 2026-12-24 that a general intent without a check of its own here
  names the intents that specialize it and were checked here, with how each stands. It is
  never called held because of them, and how it stands and its group do not change, because
  what they cover is only a part of it. `DomainModel::looked_at_through` is the one place
  that says which these are. It follows `i:specializes` through every level, and gives
  the faults first. It leaves out an intent for other ecosystems, one that nobody looked at,
  what `left_out` leaves out, and what was found not to apply. It is empty when the
  intent has a check of its own that runs here. Nothing about it is stored, and it never
  changes the exit code of `assay check`.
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
  What a tool found is never a reason.
- An intent whose status says that it should no longer guide work, and that the codebase
  did not adopt, is retired (`Standing::retired`). It never needs attention and nobody is
  asked to adopt it, whatever was found of it earlier. It is set aside, or stays with what
  does not apply. A person can still adopt it by name. The status is read each time, and
  nothing about it goes in the records.
- What a tool found with older check code needs attention (`Standing::group`), whether it
  found the intent held or found that it does not apply. No check code stands behind the
  word of a person, so `ObservationView::stale` is never true for it, whatever they found.
  An observation that does not say how it was made counts as the work of a tool. Every
  one that Alloy writes says so.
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

## Revisions and checks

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
- Known limits of how a "next after" pointer is settled when its commit was rewritten:
  - After a rebase onto other work, the rewritten commit has the files of that work too.
    Its fingerprint is not the one that was kept, so the pointer is said not to be
    resolved, although the change that was looked at can still be to come.
  - When git no longer has the named commit, nothing says who wrote it or when, so no
    commit is found to follow it. The pointer reads as still waiting for the next commit.
    To say more would need another verdict, and there is none on purpose.
  - A rewritten commit is recognized by its author and author time. Two commits of one
    author in the same second cannot be told apart.
- Git is read, never written. The gateway in `git.rs` runs git with
  `--no-optional-locks`, uses `hash-object` without `-w`, and never stashes,
  writes a tree or uses a temporary index. This holds for the open repository
  and for the catalogue.
