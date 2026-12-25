# AGENTS.md: the intent graph library (`crates/alloy-graph/`)

The graph of engineering intent, and the rules that work out how an intent
stands in a codebase. It is an RDF graph in an embedded Oxigraph store, in
memory. The `assay` and `smelt` command lines and the desktop app, all in
`apps/`, call it directly and through `crates/alloy-workbench/`. "Held", "out of
date" and "changed since it was checked" must mean the same thing in all of them,
so the rules stay here.

**Suggested subagent:** `rust-craftsperson`.

The code calls the shared catalogue "the atlas". They are the same thing.

## Before you change a rule

What the library has to do is in the book, under "Design". Read the page before you change
the code it is about, and change it in the same commit as the behavior. Those rules name what
Stacey Vetzal decided. Ask before you go against one or add a field, a kind or a status.

| When you change | Read |
| --- | --- |
| How the store is built, a save, an edit of a file, an identifier | [`files.md`](../../book/src/design/files.md) |
| Records, claim files, language packs, `catalogue::examine` | [`catalogue.md`](../../book/src/design/catalogue.md) |
| Standings, decisions, observations, fingerprints, revisions, what counts as a check | [`standings.md`](../../book/src/design/standings.md) |
| Projects, ecosystems, which intents are for a codebase, guidance | [`scope.md`](../../book/src/design/scope.md) |
| Claims, statuses, `k:caseOf`, the ontology | [`intent-model.md`](../../book/src/design/intent-model.md) |

Many of these rules have one place in the code, which the page names. Do not write a second
one, here or in a front end.

## Code

- `unsafe_code` is forbidden.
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
- `src/` has `vocab` (namespaces and terms), `projection` (TOML to RDF,
  with a step for each part of a record in `projection/record.rs`),
  `edit` (the edits that are not saved yet), `store` (building it, and
  `query` and `export`, which only tests use; `store/homes.rs` says which file each edit
  belongs in, and `store/saving.rs` works out the files of a save and writes them), `repository` (a repository's Turtle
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
- `src/domain/` is the read model, with `commands` (`run` sends each one on),
  `relations` for the links between intents, `decisions` for what a codebase says of
  itself and decides, `describe`, `codebase` for standings, `asked` for what an intent asks and whether a check of it still
  counts, `cases` for broader threats, `shared` for the claims that stand on their own,
  `new_intent` for the name and the fields of a
  new record, `check` for recording what checks found, `resolve` for settling "next
  after" pointers, `without_record` for the intents that are for a codebase and
  that nothing is recorded about, `looked_at` for the intents through which a part of a
  general one was looked at, and `guidance` for what was decided, as guidance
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
