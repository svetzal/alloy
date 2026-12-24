# Which intents are for a codebase

Which intents a codebase has to do with, and which of its decisions become guidance.

## Projects and their intents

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
- `DomainModel::intents_for` is the one rule for "for this codebase": the intents for any
  of its projects. For a project, they are the general intents and those of its
  ecosystems. A general intent is left out when one for the project specializes it,
  because that one stands for it. It does so only while the codebase adopted it or has yet
  to decide about it. One that the codebase declined or put off, or that a person said
  does not apply, stands for nothing, so the general one is listed again. The specific one
  is still for the codebase. `DomainModel::left_out` says which ones are set aside in this
  way. An intent in a nested ecosystem needs each ecosystem it is nested in, in one
  project (`DomainModel::is_for`). An intent whose status says that it should no longer
  guide work (`Status::guides_work`) is for no codebase, and stands for nothing.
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

## What is guidance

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
