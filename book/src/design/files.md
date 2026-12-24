# Files and edits

Alloy has two homes for what it knows, and both are files in git: the catalogue, and the
`.intent/` folder of a codebase. This page says what may be written to them and how. How a
person edits a catalogue is in [the guide](../guide/editing-a-catalogue.md).

## The store and its homes

- The store is a derived view. It is built from the ontology files, the
  projection of the catalogue and the open repository's Turtle records, in that
  order. Do not add state that a rebuild cannot reproduce. After a save the model is
  what reading the files again gives.
- Edits have two homes, and both are files in git. Statements about the codebase,
  its local intents, its observations with their measures and findings, and its
  agents are written to the open repository's `.intent/codebase.ttl`,
  `.intent/intents.ttl` and `.intent/observations.ttl`. Statements about a shared
  intent are written to its record in the catalogue, [wherever that is](catalogue.md#where-a-record-is),
  and those about a claim that stands on its own to its file, `claims/<key>.toml`. An edit
  that neither has a place for is refused, and so is one of the `pack.toml` of a
  [language pack](catalogue.md#language-packs), which people write by hand. There is no third home. Git is the history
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

## Edits to the catalogue's files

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

## Names

- Each provisional namespace is one constant in `vocab.rs`. Do not spell a
  namespace IRI anywhere else in code or in the ontology files.
- Every minted identifier is a valid Turtle prefixed name: one namespace per
  kind (`vocab::Kind`), parts joined with dots. Mint with `vocab::mint` (strict,
  for keys that come from outside) or `vocab::instance` (for free text). Never
  build an identifier with `format!`. A test in `tests/repository.rs` writes the whole
  store out and reads it back, with nothing in angle brackets.
