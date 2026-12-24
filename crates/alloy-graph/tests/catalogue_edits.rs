//! Edits to the shared catalogue: what each of them does to the file of the
//! record, what is refused, and that the files then say what was shown before
//! the save. Every catalogue here is in memory, except in the trial on a real one.
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_graph::{
    DomainModel, Draft, Environment, Error, GraphStore, Inputs, Statement, Written,
    domain::{
        ClaimKind, Decision, IntentView, Outcome, StandingKind, Status,
        commands::{Command, IntentField, stage},
    },
    files::{DiskFiles, FileGateway, FileKind, MemoryFiles},
    model::{Literal, NamedNode, Term},
    vocab::{self, Kind},
};
use common::{CountingIds, environment_on, evidence, new_intent};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

const GENERAL: &str = "craftsperson/isolate-functional-core";
const RUST: &str = "craftsperson/rust/isolate-functional-core";
const SPARSE: &str = "craftsperson/rust/sparse";
const DOCUMENTED: &str = "craftsperson/document-public-items";
const COMMENTED: &str = "craftsperson/say-why";

/// A record that a person laid out in their own way.
const COMMENTED_TEXT: &str = r#"# Say why, not what.
id = 'fixture.intent.say-why'   # the old id was shorter
title = "Say why"

# Agreed in the spring.
category = "architecture"
status   = "accepted"
confidence = 0.75 # two projects
capability = """
A reader learns why the code is as it is."""
threat = "A reader undoes a decision they do not know of."
expectation = "People will change code they did not write."
strategy = """
Write down why.

Leave out what the code says itself.
"""
tradeoff = "Comments have to be kept up to date." # they are not always

# What shows it.
[[evidence]]
type = "review"
description = "Each odd line says why." # not each line
required = true

[[evidence]]
type = "gate"
description = "The linter finds no empty comment."
required = false

[[evidence]]
description = "A new colleague can tell why."

# Where it comes from.
[[relations]]
type = "related-to" # loosely
target = "craftsperson/document-public-items"

[[relations]]
type = "serves"
target = "craftsperson/isolate-functional-core"

[examples.rust]
good = '''
// Retries, because the first call after a deploy fails.
'''
"#;

fn intent(key: &str) -> NamedNode {
    vocab::instance(Kind::Intent, &[key])
}

fn claim(key: &str, slot: &str) -> NamedNode {
    vocab::instance(Kind::Claim, &[key, slot])
}

/// The claims that stand on their own, one of each kind, that the edits use.
const SHARED: [(&str, &str); 3] = [
    ("trial/threat", "threat"),
    ("trial/expectation", "expectation"),
    ("trial/tradeoff", "tradeoff"),
];

fn shared(slot: &str) -> NamedNode {
    vocab::shared_claim(&format!("trial/{slot}")).unwrap()
}

/// Write one claim of each kind that stands on its own.
fn write_claims(files: &dyn FileGateway, atlas: &Path) {
    for (key, kind) in SHARED {
        let text = format!("kind = \"{kind}\"\ntext = \"A {kind} that many intents can use.\"\n");
        files.replace(&atlas.join(format!("claims/{key}.toml")), &text).unwrap();
    }
}

fn piece(key: &str, number: usize) -> NamedNode {
    vocab::instance(Kind::Evidence, &[key, &number.to_string()])
}

fn say(text: &str) -> Term {
    Literal::new_simple_literal(text).into()
}

fn title(key: &str, text: &str) -> Command {
    Command::SetIntentText {
        intent: intent(key),
        field: IntentField::Title,
        text: text.into(),
    }
}

fn reword(key: &str, slot: &str, text: &str) -> Command {
    Command::SetClaimText {
        claim: claim(key, slot),
        text: text.into(),
    }
}

fn adopt(key: &str) -> Command {
    Command::TakeStance {
        intent: intent(key),
        stance: Decision::Adopted,
        reason: None,
        by: "Stacey Vetzal".into(),
        at: "2026-12-04T12:00:00Z".parse().unwrap(),
    }
}

fn looked(key: &str) -> Command {
    Command::RecordObservation {
        intent: intent(key),
        outcome: Outcome::BorneOut,
        note: None,
        measures: vec![],
        findings: vec![],
        by: "Stacey Vetzal".into(),
        at: "2026-12-04T12:00:00Z".parse().unwrap(),
    }
}

/// A catalogue and a codebase that are open. A test holds the files too, and
/// changes them as a person with an editor would.
struct Desk<F = MemoryFiles> {
    files: F,
    inputs: Inputs,
    store: GraphStore,
    ids: CountingIds,
}

impl Desk {
    /// The fixture catalogue with one more record, and a codebase with no
    /// records.
    fn new() -> Self {
        let (files, atlas) = (common::fixtures_in_memory(), common::atlas());
        files.put(atlas.join(format!("intents/{COMMENTED}.toml")), COMMENTED_TEXT);
        files.put_folder("/world/sample/.intent");
        Self::open(
            files,
            Inputs {
                atlas: Some(atlas),
                editable: true,
                repository: Some("/world/sample".into()),
            },
        )
    }

    /// Change a record by hand, and read everything again.
    fn write(&mut self, key: &str, text: &str) {
        self.files.put(self.path(key), text);
        self.reopen();
    }

    /// Everything there is, by path: where it leads, and its text when it is
    /// a file.
    fn everything(&self) -> BTreeMap<PathBuf, (Option<PathBuf>, Option<String>)> {
        self.files
            .walk(Path::new("/"), Box::new(|_, _| false))
            .into_iter()
            .map(|entry| {
                let leads_to = self.files.resolve(&entry.path).ok();
                let text = self.files.read(&entry.path).ok();
                (entry.path, (leads_to, text))
            })
            .collect()
    }

    /// The refusal of edits. A plan refuses them too, and nothing is written.
    #[track_caller]
    fn refusal(&mut self, draft: &Draft) -> String {
        let before = self.everything();
        let planned = self.store.would_write(draft).unwrap_err().to_string();
        let error = self.store.commit(draft).unwrap_err();
        assert!(matches!(error, Error::Command(_)), "{error:?}");
        assert_eq!(error.to_string(), planned);
        assert_eq!(self.everything(), before, "a refused save wrote something");
        for word in ["http", "k:", "i:", "atlas", "statement", "graph"] {
            assert!(!planned.contains(word), "{planned}");
        }
        planned
    }

    fn refuses(&mut self, commands: &[Command]) -> String {
        let draft = self.stage(commands);
        self.refusal(&draft)
    }
}

impl<F: FileGateway + Clone + 'static> Desk<F> {
    fn open(files: F, inputs: Inputs) -> Self {
        let store = Self::build(&files, &inputs);
        Self {
            files,
            inputs,
            store,
            ids: common::ids(9),
        }
    }

    fn build(files: &F, inputs: &Inputs) -> GraphStore {
        let env = Environment {
            files: Box::new(files.clone()),
            ..environment_on(&MemoryFiles::default())
        };
        GraphStore::build(inputs, env).unwrap()
    }

    /// The root of the catalogue that is open.
    fn atlas(&self) -> &Path {
        self.inputs.atlas.as_deref().unwrap()
    }

    fn path(&self, key: &str) -> PathBuf {
        let root = self.atlas();
        let record = format!("intents/{key}.toml");
        let packs = self.files.list(&root.join("packs")).unwrap_or_default();
        packs
            .iter()
            .map(|pack| pack.join(&record))
            .find(|path| self.files.kind(path) == Some(FileKind::File))
            .unwrap_or_else(|| root.join(&record))
    }

    fn text(&self, key: &str) -> String {
        self.files.read(&self.path(key)).unwrap()
    }

    fn reopen(&mut self) {
        self.store = Self::build(&self.files, &self.inputs);
    }

    fn model(&self) -> DomainModel {
        self.store.domain().unwrap()
    }

    fn view(&self, key: &str) -> IntentView {
        self.model().intent(&intent(key)).unwrap()
    }

    fn records(&self) -> String {
        let folder = self.inputs.repository.as_ref().unwrap().join(".intent");
        ["codebase.ttl", "intents.ttl", "observations.ttl"]
            .map(|name| self.files.read(&folder.join(name)).unwrap_or_default())
            .concat()
    }

    fn stage(&self, commands: &[Command]) -> Draft {
        let mut draft = Draft::default();
        for command in commands {
            let model = self.model().with_draft(&draft);
            stage(command, &model, &self.ids, &mut draft).unwrap();
        }
        draft
    }

    /// Save, and check that the files say what was shown before it: at once,
    /// and when they are read by another start of the program.
    #[track_caller]
    fn keep(&mut self, draft: &Draft) -> Written {
        let shown = facts(&self.model().with_draft(draft));
        let planned = self.store.would_write(draft).unwrap();
        let written = self.store.commit(draft).unwrap();
        assert_eq!(written, planned);
        let saved = facts(&self.model());
        assert_eq!(saved, shown);
        self.reopen();
        assert_eq!(facts(&self.model()), shown);
        written
    }

    #[track_caller]
    fn save(&mut self, commands: &[Command]) -> Written {
        self.keep(&self.stage(commands))
    }

    /// Save, and give the lines of the record that went and that came.
    #[track_caller]
    fn lines(&mut self, key: &str, commands: &[Command]) -> Vec<String> {
        let before = self.text(key);
        let written = self.save(commands);
        assert_eq!(written.catalogue, [format!("intents/{key}.toml")]);
        assert!(written.codebase.is_empty());
        changed(&before, &self.text(key))
    }
}

/// What the model says of every intent and claim, without the names of the
/// pieces of evidence, which follow from their places in the file, and without
/// where each value came from.
fn facts(model: &DomainModel) -> String {
    let mut said = vec![];
    for row in model.intent_rows() {
        let view = model.intent(&row.iri).unwrap();
        let text = |text: &Option<alloy_graph::domain::Text>| {
            text.as_ref().map(|text| text.value.clone()).unwrap_or_default()
        };
        let names = |refs: &[alloy_graph::domain::IntentRef]| {
            refs.iter().map(|other| other.iri.to_string()).collect::<Vec<_>>()
        };
        let cards = |cards: &[alloy_graph::domain::ReasonCard]| {
            cards
                .iter()
                .map(|card| format!("{} {:?} {}", card.claim, card.kind, card.text.value))
                .collect::<Vec<_>>()
        };
        let evidence: Vec<_> = view
            .evidence
            .iter()
            .map(|piece| {
                let description = text(&piece.description);
                (
                    description,
                    piece.recorded_kind.clone(),
                    piece.required,
                    (piece.language.clone(), piece.pack.clone()),
                    piece.run.clone(),
                    (piece.tool.clone(), piece.rules.clone()),
                )
            })
            .collect();
        said.push(format!(
            "{} {:?}",
            row.iri,
            (
                &view.title.value,
                text(&view.status),
                view.confidence.as_ref().map(|(number, _)| *number),
                text(&view.strategy),
                text(&view.capability),
                (cards(&view.reasons), cards(&view.costs)),
                (names(&view.specializes), names(&view.related), names(&view.supersedes)),
                (&view.category, &view.tags),
                evidence,
                model.standing(&row.iri).map(|standing| standing.kind),
            )
        ));
    }
    said.sort();
    said.join("\n")
}

/// The lines that went, each after a `-`, and that came, each after a `+`.
fn changed(before: &str, after: &str) -> Vec<String> {
    let (old, new): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    // The length of the longest common part of what is left from each pair.
    let mut common = vec![vec![0; new.len() + 1]; old.len() + 1];
    for (i, one) in old.iter().enumerate().rev() {
        for (j, other) in new.iter().enumerate().rev() {
            common[i][j] = if one == other {
                common[i + 1][j + 1] + 1
            } else {
                common[i + 1][j].max(common[i][j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, vec![]);
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            (i, j) = (i + 1, j + 1);
        } else if i < old.len() && (j == new.len() || common[i + 1][j] >= common[i][j + 1]) {
            out.push(format!("-{}", old[i]));
            i += 1;
        } else {
            out.push(format!("+{}", new[j]));
            j += 1;
        }
    }
    out
}

// What each edit does to the file.

#[test]
fn a_changed_text_changes_its_own_line_and_nothing_else() {
    let mut desk = Desk::new();
    let field = |field, text: &str| Command::SetIntentText {
        intent: intent(GENERAL),
        field,
        text: text.into(),
    };
    for (command, lines) in [
        (
            title(GENERAL, "Keep the core \"pure\""),
            [
                "-title = \"Isolate the functional core\"",
                "+title = \"Keep the core \\\"pure\\\"\"",
            ],
        ),
        (
            field(IntentField::Strategy, "Keep decisions pure."),
            [
                "-strategy = \"Keep decisions in pure functions and push effects to the edges.\"",
                "+strategy = \"Keep decisions pure.\"",
            ],
        ),
        (
            field(IntentField::Capability, "Rules run alone."),
            [
                "-capability = \"Business rules can be tested without real input or output.\"",
                "+capability = \"Rules run alone.\"",
            ],
        ),
        (
            reword(GENERAL, "threat", "Tangled logic is slow."),
            [
                "-threat = \"Logic tangled with effects is slow and fragile to test.\"",
                "+threat = \"Tangled logic is slow.\"",
            ],
        ),
        (
            reword(GENERAL, "expectation", "Rules change weekly."),
            [
                "-expectation = \"Rules will change more often than the systems around them.\"",
                "+expectation = \"Rules change weekly.\"",
            ],
        ),
        (
            reword(GENERAL, "tradeoff", "More arguments."),
            [
                "-tradeoff = \"Data must be passed in and out of the core explicitly.\"",
                "+tradeoff = \"More arguments.\"",
            ],
        ),
    ] {
        assert_eq!(desk.lines(GENERAL, std::slice::from_ref(&command)), lines, "{command:?}");
    }
}

#[test]
fn what_a_person_wrote_around_a_value_stays() {
    let mut desk = Desk::new();
    let mut lines = |command: Command| desk.lines(COMMENTED, &[command]);
    assert_eq!(
        lines(reword(COMMENTED, "tradeoff", "Comments grow old.")),
        [
            "-tradeoff = \"Comments have to be kept up to date.\" # they are not always",
            "+tradeoff = \"Comments grow old.\" # they are not always",
        ]
    );
    assert_eq!(
        lines(Command::SetStatus {
            intent: intent(COMMENTED),
            status: Some(Status::Deprecated),
            confidence: Some(0.5),
        }),
        [
            "-status   = \"accepted\"",
            "-confidence = 0.75 # two projects",
            "+status   = \"deprecated\"",
            "+confidence = 0.5 # two projects",
        ]
    );
    assert_eq!(
        lines(Command::SetIntentText {
            intent: intent(COMMENTED),
            field: IntentField::Strategy,
            text: "Write down why.\n\nLeave out the rest.".into(),
        }),
        [
            "-Leave out what the code says itself.",
            "+Leave out the rest."
        ]
    );
    assert_eq!(
        lines(Command::EditEvidence {
            evidence: piece(COMMENTED, 1),
            input: evidence("review", "Each odd line says why, in words.", true),
        }),
        [
            "-description = \"Each odd line says why.\" # not each line",
            "+description = \"Each odd line says why, in words.\" # not each line",
        ]
    );
}

#[test]
fn evidence_is_added_changed_and_removed_where_the_record_has_it() {
    let mut desk = Desk::new();
    let add = |key: &str| Command::AddEvidence {
        intent: intent(key),
        input: evidence("test", "A test fails.", false),
    };
    let was = "evidence = [{ type = \"code_review\", description = \"Core modules import no I/O libraries.\", required = true }]";
    assert_eq!(
        desk.lines(GENERAL, &[add(GENERAL)]),
        [
            format!("-{was}"),
            format!(
                "+{}, {{ type = \"test\", description = \"A test fails.\", required = false }}]",
                was.strip_suffix(']').unwrap()
            ),
        ]
    );
    assert_eq!(
        desk.lines(COMMENTED, &[add(COMMENTED)]),
        [
            "+[[evidence]]",
            "+type = \"test\"",
            "+description = \"A test fails.\"",
            "+required = false",
            "+",
        ]
    );
    // What the check says of itself stays with the entry.
    assert_eq!(
        desk.lines(
            RUST,
            &[Command::EditEvidence {
                evidence: piece(RUST, 1),
                input: evidence("test", "Core crates name no I/O crate.", false),
            }]
        ),
        [
            "-evidence = [{ type = \"static-check\", description = \"Core crates do not depend on I/O crates.\", required = true, language = \"rust\", run = \"checks/rust/core-has-no-io.py\" }]",
            "+evidence = [{ type = \"test\", description = \"Core crates name no I/O crate.\", required = false, language = \"rust\", run = \"checks/rust/core-has-no-io.py\" }]",
        ]
    );
    assert_eq!(
        desk.lines(
            COMMENTED,
            &[Command::RemoveEvidence {
                intent: intent(COMMENTED),
                evidence: piece(COMMENTED, 2),
            }]
        ),
        [
            "-type = \"gate\"",
            "-description = \"The linter finds no empty comment.\"",
            "-required = false",
            "-",
            "-[[evidence]]",
        ]
    );
}

#[test]
fn an_edit_keeps_the_linter_and_the_rules_of_an_entry_as_they_are_written() {
    let lint = "tool = \"clippy\", rules = [\"unwrap_used\", \"panic\"] }";
    let line = |description: &str| {
        format!(
            "{{ type = \"lint\", description = \"{description}\", language = \"rust\", {lint}, # both"
        )
    };
    let mut desk = Desk::new();
    let review = "  { type = \"review\", description = \"A person agrees.\" },";
    desk.write(
        SPARSE,
        &format!("title = \"Sparse\"\nevidence = [\n{review}\n  {}\n]\n", line("Nothing panics.")),
    );
    let mut input = evidence("lint", "Nothing stops the process.", false);
    input.required = None;
    let edit = Command::EditEvidence {
        evidence: piece(SPARSE, 2),
        input,
    };
    let (was, is) = (line("Nothing panics."), line("Nothing stops the process."));
    assert_eq!(desk.lines(SPARSE, &[edit]), [format!("-  {was}"), format!("+  {is}")]);
    // The entry before it goes, so this one gets another number.
    let remove = Command::RemoveEvidence {
        intent: intent(SPARSE),
        evidence: piece(SPARSE, 1),
    };
    assert_eq!(desk.lines(SPARSE, &[remove]), [format!("-{review}")]);
    let kept = &desk.view(SPARSE).evidence[0];
    assert_eq!(kept.tool.as_deref(), Some("clippy"));
    assert_eq!(kept.rules, ["panic", "unwrap_used"]);
}

#[test]
fn an_entry_that_leaves_something_unsaid_can_go_on_doing_so() {
    let mut desk = Desk::new();
    let mut input = evidence("", "A new colleague can say why.", false);
    input.required = None;
    assert_eq!(
        desk.lines(
            COMMENTED,
            &[Command::EditEvidence {
                evidence: piece(COMMENTED, 3),
                input,
            }]
        ),
        [
            "-description = \"A new colleague can tell why.\"",
            "+description = \"A new colleague can say why.\"",
        ]
    );
}

#[test]
fn relations_are_added_changed_and_taken_out_one_at_a_time() {
    let mut desk = Desk::new();
    let specializes = |key: &str, parent: Option<&str>| Command::SetSpecializes {
        intent: intent(key),
        parent: parent.map(intent),
    };
    let general = "{ type = \"specializes\", target = \"craftsperson/isolate-functional-core\" }";
    let documented = "{ type = \"specializes\", target = \"craftsperson/document-public-items\" }";
    assert_eq!(
        desk.lines(RUST, &[specializes(RUST, Some(DOCUMENTED))]),
        [format!("-  {general},"), format!("+  {documented},")]
    );
    assert_eq!(desk.lines(RUST, &[specializes(RUST, None)]), [format!("-  {documented},")]);
    // The first relation of a record gets the layout the others have.
    assert_eq!(
        desk.lines(GENERAL, &[specializes(GENERAL, Some(DOCUMENTED))]),
        [
            "+relations = [".to_owned(),
            format!("+  {documented},"),
            "+]".to_owned()
        ]
    );
    assert_eq!(
        desk.lines(GENERAL, &[specializes(GENERAL, None)]),
        [
            "-relations = [".to_owned(),
            format!("-  {documented},"),
            "-]".to_owned()
        ]
    );
    assert_eq!(
        desk.lines(COMMENTED, &[specializes(COMMENTED, Some(GENERAL))]),
        [
            "+[[relations]]",
            "+type = \"specializes\"",
            "+target = \"craftsperson/isolate-functional-core\"",
            "+",
        ]
    );
    // Either side of the two can be asked. The one that says it changes.
    assert_eq!(
        desk.lines(
            COMMENTED,
            &[Command::UnmarkRelated {
                intent: intent(DOCUMENTED),
                other: intent(COMMENTED),
            }]
        ),
        [
            "-# Where it comes from.",
            "-type = \"related-to\" # loosely",
            "-target = \"craftsperson/document-public-items\"",
            "-",
            "-[[relations]]",
        ]
    );
    let replaced = |undo: bool| {
        let (old, new) = (intent(GENERAL), intent(DOCUMENTED));
        if undo {
            Command::UndoReplacement { old, new }
        } else {
            Command::ReplaceIntent { old, new }
        }
    };
    let before = desk.text(DOCUMENTED);
    let lines = desk.lines(DOCUMENTED, &[replaced(false)]);
    assert!(lines[1].contains("type = \"supersedes\""), "{lines:?}");
    assert_eq!(desk.view(GENERAL).superseded_by.len(), 1);
    desk.lines(DOCUMENTED, &[replaced(true)]);
    assert_eq!(desk.text(DOCUMENTED), before);
}

#[test]
fn a_new_intent_is_a_new_file_that_the_catalogue_takes_as_sound() {
    let mut desk = Desk::new();
    let key = "craftsperson/rust/keep-modules-small";
    let draft = desk.stage(&[
        Command::CreateIntent(Box::new(new_intent(key, "Keep modules small"))),
        Command::SetSpecializes {
            intent: intent(key),
            parent: Some(intent(GENERAL)),
        },
        // Something decided about it in the same save.
        adopt(key),
    ]);
    let written = desk.keep(&draft);
    assert_eq!(written.catalogue, [format!("intents/{key}.toml")]);
    assert_eq!(written.codebase, [".intent/codebase.ttl", ".intent/intents.ttl"]);
    assert_eq!(
        desk.text(key),
        r#"id = "fixture.intent.keep-modules-small"
title = "Keep modules small"
category = "architecture"
relations = [
  { type = "specializes", target = "craftsperson/isolate-functional-core" },
]
status = "proposed"
capability = "Anyone can find their way around."
threat = "A large module hides its mistakes."
expectation = "Modules are read more than written."
strategy = "Split a module when it has two reasons to change."
evidence = [{ type = "review", description = "A reviewer names the one reason.", required = true }]
tradeoff = "There are more files."
"#
    );
    let standing = desk.model().standing(&intent(key)).unwrap();
    assert_eq!(standing.kind, StandingKind::NotObserved);
    let examined = alloy_graph::catalogue::examine(&desk.files, desk.atlas()).unwrap();
    let about = examined
        .problems
        .iter()
        .filter(|problem| problem.file.contains("modules-small"));
    assert_eq!(about.count(), 0);
}

#[test]
fn a_category_that_is_new_is_shown_and_read_the_same() {
    let mut desk = Desk::new();
    let mut new = new_intent("craftsperson/keep-modules-small", "Keep modules small");
    new.category = "error_handling".into();
    new.confidence = Some(0.5);
    desk.save(&[Command::CreateIntent(Box::new(new))]);
    assert_eq!(desk.model().categories(), ["architecture", "error_handling"]);
    assert!(desk.text("craftsperson/keep-modules-small").contains("confidence = 0.5\n"));
}

#[test]
fn several_edits_to_several_files_are_one_save() {
    let mut desk = Desk::new();
    let written = desk.save(&[
        title(GENERAL, "Keep the core pure"),
        title(RUST, "Keep the Rust core pure"),
        reword(RUST, "threat", "I/O leaks."),
        adopt(RUST),
    ]);
    assert_eq!(
        written.catalogue,
        [
            format!("intents/{GENERAL}.toml"),
            format!("intents/{RUST}.toml")
        ]
    );
    assert_eq!(written.codebase, [".intent/codebase.ttl", ".intent/intents.ttl"]);
}

#[test]
fn an_edit_that_a_file_makes_already_writes_nothing() {
    let mut desk = Desk::new();
    let mut draft = Draft::default();
    let named = Statement::new(intent(COMMENTED), vocab::dcterms("title"), say("Say why"));
    draft.stage_add(named.unwrap());
    let before = desk.everything();
    assert_eq!(desk.keep(&draft), Written::default());
    assert_eq!(desk.everything(), before);
}

#[test]
fn a_field_with_nothing_but_space_in_it_takes_the_new_text_alone() {
    let mut desk = Desk::new();
    desk.write(
        COMMENTED,
        &COMMENTED_TEXT.replace("\"Comments have to be kept up to date.\"", "\"  \""),
    );
    assert_eq!(
        desk.lines(COMMENTED, &[reword(COMMENTED, "tradeoff", "Comments grow old.")]),
        [
            "-tradeoff = \"  \" # they are not always",
            "+tradeoff = \"Comments grow old.\" # they are not always",
        ]
    );
}

#[test]
fn windows_line_ends_stay() {
    let mut desk = Desk::new();
    let windows = COMMENTED_TEXT.replace('\n', "\r\n");
    desk.write(COMMENTED, &windows);
    desk.save(&[title(COMMENTED, "Tell why")]);
    assert_eq!(
        desk.text(COMMENTED),
        windows.replace("title = \"Say why\"", "title = \"Tell why\"")
    );
}

#[test]
fn a_text_over_several_lines_is_edited_in_a_file_with_windows_line_ends() {
    let windows = |text: &str| text.replace('\n', "\r\n");
    let mut desk = Desk::new();
    desk.write(COMMENTED, &windows(COMMENTED_TEXT));
    let strategy = |text: &str| Command::SetIntentText {
        intent: intent(COMMENTED),
        field: IntentField::Strategy,
        text: text.into(),
    };
    let old = "Write down why.\n\nLeave out what the code says itself.\n";
    for new in ["Say why.\nSay it once.", "Say why.\r\nSay it.", "Say why."] {
        desk.save(&[strategy(new)]);
        let expected = COMMENTED_TEXT.replace(old, &format!("{}\n", new.replace('\r', "")));
        assert_eq!(desk.text(COMMENTED), windows(&expected), "{new:?}");
    }
    // This one had no line end in it to say what a line end is.
    let capability = Command::SetIntentText {
        intent: intent(COMMENTED),
        field: IntentField::Capability,
        text: "One\ntwo".into(),
    };
    desk.save(&[capability]);
    assert!(desk.text(COMMENTED).contains("capability = \"One\\ntwo\"\r\n"));
}

/// An edit that another takes back: what it is called, the edit, and the one that
/// takes it back.
type Undoable = (&'static str, Command, Command);

/// A text that no record has.
const NEW_TEXT: &str = "Something else, \"quoted\" and with a \\ in it.";

/// Every edit that can be taken back by another, for one intent.
fn edits(model: &DomainModel, key: &str, other: &str) -> Vec<Undoable> {
    let view = model.intent(&intent(key)).unwrap();
    [
        text_edits(&view),
        claim_edits(&view, key),
        status_edits(&view),
        relation_edits(&view, other),
        evidence_edits(&view, key),
    ]
    .concat()
}

/// The edits of the title, the strategy and the capability of an intent.
fn text_edits(view: &IntentView) -> Vec<Undoable> {
    let mut out = vec![];
    let field = |field, text: &str| Command::SetIntentText {
        intent: view.iri.clone(),
        field,
        text: text.into(),
    };
    out.push((
        "title",
        field(IntentField::Title, NEW_TEXT),
        field(IntentField::Title, &view.title.value),
    ));
    for (name, which, value) in [
        ("strategy", IntentField::Strategy, &view.strategy),
        ("capability", IntentField::Capability, &view.capability),
    ] {
        if let Some(value) = value {
            out.push((name, field(which, NEW_TEXT), field(which, &value.value)));
        }
    }
    out
}

/// The edits of what an intent rests on and costs.
fn claim_edits(view: &IntentView, key: &str) -> Vec<Undoable> {
    let mut out = vec![];
    for card in view.reasons.iter().chain(&view.costs) {
        let name = match card.kind {
            ClaimKind::Threat => "threat",
            ClaimKind::Expectation => "expectation",
            ClaimKind::Cost => "tradeoff",
        };
        let use_claim = |claim: NamedNode| Command::UseClaim {
            intent: view.iri.clone(),
            claim,
        };
        let own_words = |text: &str| Command::UseOwnWords {
            intent: view.iri.clone(),
            kind: card.kind,
            text: text.into(),
        };
        if card.stands_alone {
            out.push((name, own_words(NEW_TEXT), use_claim(card.claim.clone())));
            continue;
        }
        out.push((name, reword(key, name, NEW_TEXT), reword(key, name, &card.text.value)));
        out.push((name, use_claim(shared(name)), own_words(&card.text.value)));
        if card.kind == ClaimKind::Threat {
            let (threat, broader) = (card.claim.clone(), shared(name));
            out.push((
                "threat_case_of",
                Command::MarkCaseOf {
                    threat: threat.clone(),
                    broader: broader.clone(),
                },
                Command::UnmarkCaseOf { threat, broader },
            ));
        }
    }
    out
}

/// The edits of the status and the confidence of an intent.
fn status_edits(view: &IntentView) -> Vec<Undoable> {
    let mut out = vec![];
    if let Some(status) = view.status.as_ref().and_then(|status| Status::from_word(&status.value)) {
        let confidence = view.confidence.as_ref().map(|(number, _)| *number);
        let set = |status, confidence| Command::SetStatus {
            intent: view.iri.clone(),
            status: Some(status),
            confidence,
        };
        let next = if status == Status::Accepted {
            Status::Proposed
        } else {
            Status::Accepted
        };
        out.push(("status", set(next, confidence), set(status, confidence)));
        out.push(("confidence", set(status, Some(0.123)), set(status, confidence)));
    }
    out
}

/// The edits of the links between an intent and another.
fn relation_edits(view: &IntentView, other: &str) -> Vec<Undoable> {
    let mut out = vec![];
    let parent = view.specializes.first().map(|parent| parent.iri.clone());
    let specializes = |parent: Option<NamedNode>| Command::SetSpecializes {
        intent: view.iri.clone(),
        parent,
    };
    if parent.as_ref() != Some(&intent(other)) {
        out.push(("relations", specializes(Some(intent(other))), specializes(parent)));
    }
    out.push((
        "relations",
        Command::MarkRelated {
            intent: view.iri.clone(),
            other: intent(other),
        },
        Command::UnmarkRelated {
            intent: view.iri.clone(),
            other: intent(other),
        },
    ));
    out.push((
        "relations",
        Command::ReplaceIntent {
            old: intent(other),
            new: view.iri.clone(),
        },
        Command::UndoReplacement {
            old: intent(other),
            new: view.iri.clone(),
        },
    ));
    out
}

/// The edits of the evidence of an intent.
fn evidence_edits(view: &IntentView, key: &str) -> Vec<Undoable> {
    let mut out = vec![];
    // The checks of language packs are not edited.
    let own: Vec<_> = view.evidence.iter().filter(|piece| piece.pack.is_none()).collect();
    for piece in &own {
        let was = alloy_graph::domain::new_intent::EvidenceInput {
            kind: piece.recorded_kind.clone().unwrap_or_default(),
            description: piece.description.as_ref().unwrap().value.clone(),
            required: piece.required,
        };
        let edit = |input| Command::EditEvidence {
            evidence: piece.iri.clone(),
            input,
        };
        out.push((
            "evidence",
            edit(evidence(
                piece.recorded_kind.as_ref().map_or("", |_| "another"),
                NEW_TEXT,
                piece.required != Some(true),
            )),
            edit(was),
        ));
    }
    if own.is_empty() {
        return out; // The first one could not be taken out again.
    }
    out.push((
        "evidence",
        Command::AddEvidence {
            intent: view.iri.clone(),
            input: evidence("review", NEW_TEXT, true),
        },
        Command::RemoveEvidence {
            intent: view.iri.clone(),
            evidence: piece(key, own.len() + 1),
        },
    ));
    out
}

/// The parts of a record: the text from each field at the top to the next.
fn parts(text: &str) -> BTreeMap<String, String> {
    let mut parts: BTreeMap<String, String> = BTreeMap::new();
    let mut name = String::new();
    for line in text.split_inclusive('\n') {
        let word: String =
            line.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        let rest = line[word.len()..].trim_start();
        if !word.is_empty() && rest.starts_with('=') && !name.starts_with('[') {
            name = word;
        } else if line.starts_with('[') {
            name = line.trim().to_owned();
        }
        parts.entry(name.clone()).or_default().push_str(line);
    }
    parts
}

/// Fails when anything but one field is different. Where a threat comes from
/// a claim file or goes to one, what it is a case of goes with it.
#[track_caller]
fn only_this_field(field: &str, before: &str, after: &str) {
    let of_field = |name: &str| {
        name == field
            || name == format!("[[{field}]]")
            || (field == "threat" && name == "threat_case_of")
    };
    let others = |text: &str| -> BTreeMap<String, String> {
        let trimmed = |(name, part): (String, String)| (name, part.trim_end().to_owned());
        parts(text)
            .into_iter()
            .filter(|(name, _)| !of_field(name))
            .map(trimmed)
            .collect()
    };
    assert_eq!(others(before), others(after));
    let comments = |text: &str| {
        text.lines()
            .filter(|line| line.starts_with("# ") || line.contains(" # "))
            .count()
    };
    assert_eq!(
        comments(before),
        comments(after),
        "a comment went: {:#?}",
        changed(before, after)
    );
}

/// The text that a record has when a change of its confidence was taken back.
/// A number that was whole has a fraction then, and that is all.
fn with_a_fraction(text: &str) -> String {
    text.replace("\nconfidence = 1\n", "\nconfidence = 1.0\n")
}

#[test]
fn a_change_and_the_change_back_leave_the_file_as_it_was() {
    let mut desk = Desk::new();
    write_claims(&desk.files, desk.atlas());
    desk.reopen();
    let (files, atlas) = (desk.files.clone(), desk.atlas().to_owned());
    let claims =
        || SHARED.map(|(key, _)| files.read(&atlas.join(format!("claims/{key}.toml"))).unwrap());
    let claims_before = claims();
    for key in [GENERAL, RUST, SPARSE, DOCUMENTED, COMMENTED] {
        let other = if key == DOCUMENTED {
            SPARSE
        } else {
            DOCUMENTED
        };
        for (name, change, back) in edits(&desk.model(), key, other) {
            if key == COMMENTED && matches!(change, Command::MarkRelated { .. }) {
                continue; // It is related to that one already.
            }
            let before = desk.text(key);
            desk.save(std::slice::from_ref(&change));
            let after = desk.text(key);
            assert_ne!(before, after, "{change:?}");
            only_this_field(name, &before, &after);
            desk.save(std::slice::from_ref(&back));
            let back = desk.text(key);
            if name == "confidence" {
                assert_eq!(back, with_a_fraction(&before));
            } else {
                assert_eq!(back, before, "{change:?}");
            }
        }
    }
    assert_eq!(claims(), claims_before);
}

// Names.

#[test]
fn evidence_is_numbered_by_its_place_once_it_is_saved() {
    let mut desk = Desk::new();
    let remove = |number| Command::RemoveEvidence {
        intent: intent(COMMENTED),
        evidence: piece(COMMENTED, number),
    };
    // While nothing is saved, each keeps the name it was read with.
    let draft = desk.stage(&[remove(1)]);
    let shown = desk.model().with_draft(&draft).intent(&intent(COMMENTED)).unwrap();
    let names: Vec<_> = shown.evidence.iter().map(|piece| piece.iri.clone()).collect();
    assert_eq!(names, [piece(COMMENTED, 2), piece(COMMENTED, 3)]);
    desk.keep(&draft);
    let names: Vec<_> =
        desk.view(COMMENTED).evidence.iter().map(|piece| piece.iri.clone()).collect();
    assert_eq!(names, [piece(COMMENTED, 1), piece(COMMENTED, 2)]);

    // One that is added in the same change as one that goes is the last.
    let mut draft = desk.stage(&[remove(1)]);
    let model = desk.model().with_draft(&draft);
    let add = Command::AddEvidence {
        intent: intent(COMMENTED),
        input: evidence("test", "A test fails.", true),
    };
    let added = stage(&add, &model, &desk.ids, &mut draft).unwrap().unwrap();
    assert_eq!(added, piece(COMMENTED, 3));
    desk.keep(&draft);
    let last = desk.view(COMMENTED).evidence.pop().unwrap();
    assert_eq!((last.iri, last.recorded_kind.as_deref()), (piece(COMMENTED, 2), Some("test")));
}

#[test]
fn what_is_recorded_in_the_same_save_names_the_evidence_that_the_file_has() {
    let mut desk = Desk::new();
    let mut draft = desk.stage(&[
        Command::RemoveEvidence {
            intent: intent(COMMENTED),
            evidence: piece(COMMENTED, 1),
        },
        looked(COMMENTED),
    ]);
    let observation = draft
        .adds()
        .iter()
        .find(|statement| statement.predicate == vocab::o("of"))
        .map(|statement| statement.subject.clone())
        .unwrap();
    draft.stage_add(Statement::new(observation, vocab::o("answers"), piece(COMMENTED, 2)).unwrap());
    desk.keep(&draft);
    // It was made of what the intent asks now, whatever its parts are called.
    let standing = desk.model().standing(&intent(COMMENTED)).unwrap();
    assert_eq!(standing.kind, StandingKind::HeldUnrecorded);
    assert!(desk.records().contains("o:answers evidence:craftsperson.say-why.1 ;"));
}

/// A record names its evidence by position. An observation that was recorded
/// before an entry went keeps the number it wrote, and that is then the number
/// of another entry. It is the same when a person takes the entry out by hand.
/// The intent reads as changed, so nobody takes the check for a fresh one.
#[test]
fn an_earlier_observation_keeps_the_number_of_its_evidence_and_reads_as_changed() {
    for by_hand in [false, true] {
        let mut desk = Desk::new();
        let mut draft = desk.stage(&[looked(COMMENTED)]);
        let observation = draft
            .adds()
            .iter()
            .find(|statement| statement.predicate == vocab::o("of"))
            .map(|statement| statement.subject.clone())
            .unwrap();
        let answers = Statement::new(observation, vocab::o("answers"), piece(COMMENTED, 2));
        draft.stage_add(answers.unwrap());
        desk.keep(&draft);
        if by_hand {
            let start = COMMENTED_TEXT.find("[[evidence]]").unwrap();
            let next = start + 1 + COMMENTED_TEXT[start + 1..].find("[[evidence]]").unwrap();
            let text = [&COMMENTED_TEXT[..start], &COMMENTED_TEXT[next..]].concat();
            desk.write(COMMENTED, &text);
        } else {
            desk.save(&[Command::RemoveEvidence {
                intent: intent(COMMENTED),
                evidence: piece(COMMENTED, 1),
            }]);
        }
        assert!(desk.records().contains("o:answers evidence:craftsperson.say-why.2 ;"));
        assert!(
            desk.view(COMMENTED).evidence[1]
                .description
                .as_ref()
                .unwrap()
                .value
                .contains("colleague")
        );
        let standing = desk.model().standing(&intent(COMMENTED)).unwrap();
        assert!(matches!(standing.kind, StandingKind::IntentChanged { .. }));
    }
}

#[test]
fn an_edit_of_what_an_intent_asks_makes_it_changed_at_once() {
    let mut desk = Desk::new();
    desk.save(&[adopt(GENERAL), looked(GENERAL)]);
    let held = |model: &DomainModel| model.standing(&intent(GENERAL)).unwrap().kind;
    assert_eq!(held(&desk.model()), StandingKind::Held);
    desk.save(&[title(GENERAL, "Keep the core pure")]);
    assert_eq!(held(&desk.model()), StandingKind::Held);
    let draft = desk.stage(&[reword(GENERAL, "threat", "Tangled logic is slow.")]);
    let shown = held(&desk.model().with_draft(&draft));
    assert!(matches!(shown, StandingKind::IntentChanged { .. }));
    desk.keep(&draft);
    assert_eq!(held(&desk.model()), shown);
}

// What is refused.

#[test]
fn what_a_file_has_no_place_for_is_refused_in_plain_words() {
    let mut desk = Desk::new();
    let threat = claim(GENERAL, "threat");
    let lone = vocab::instance(Kind::Claim, &["another"]);
    let a = |term: &str| Term::from(vocab::k(term));
    let claims = |kind: &str, link: Option<(&str, &str)>| {
        let mut statements = vec![
            (lone.clone(), vocab::rdf("type"), a(kind)),
            (lone.clone(), vocab::k("statement"), say("Something.")),
        ];
        if let Some((key, link)) = link {
            statements.push((intent(key), vocab::i(link), lone.clone().into()));
        }
        statements
    };
    let cases = [
        (
            vec![(intent(RUST), vocab::i("restsOn"), threat.clone().into())],
            "a claim that two intents share and that has no file of its own",
        ),
        (
            claims("Threat", Some((GENERAL, "restsOn"))),
            "a second threat, expectation or cost in one intent",
        ),
        (
            claims("Tradeoff", Some((GENERAL, "accepts"))),
            "a second threat, expectation or cost in one intent",
        ),
        (claims("Threat", None), "a claim that no intent holds"),
        (
            vec![(threat.clone(), vocab::k("caseOf"), claim(RUST, "threat").into())],
            "a case of a threat that has no file of its own",
        ),
        (
            vec![(threat.clone(), vocab::k("supportedBy"), say("A note."))],
            "what supports or contests a claim",
        ),
        (
            vec![(threat.clone(), vocab::k("contestedBy"), say("A note."))],
            "what supports or contests a claim",
        ),
        (
            vec![(threat.clone(), vocab::dcterms("replaces"), claim(RUST, "threat").into())],
            "a merge of two claims",
        ),
        (
            vec![(intent(GENERAL), vocab::rdfs("comment"), say("A note."))],
            "a part of this change",
        ),
        (
            vec![(intent(GENERAL), vocab::i("strategy"), say("A second strategy."))],
            "a part of this change",
        ),
    ];
    for (statements, what) in cases {
        let mut draft = desk.stage(&[title(RUST, "Another title"), adopt(DOCUMENTED)]);
        for (subject, predicate, object) in statements {
            draft.stage_add(Statement::new(subject, predicate, object).unwrap());
        }
        assert_eq!(
            desk.refusal(&draft),
            format!(
                "The files of the catalogue have no place for {what}, so nothing was saved. Leave that change out."
            )
        );
    }

    let mut draft = Draft::default();
    let kind = |kind| Statement::new(threat.clone(), vocab::rdf("type"), vocab::k(kind)).unwrap();
    draft.stage_remove(kind("Threat"));
    draft.stage_add(kind("Expectation"));
    assert!(desk.refusal(&draft).contains("no place for another kind for a claim"));

    // A claim that is let go of is a claim that no intent holds.
    let mut draft = Draft::default();
    draft.stage_remove(
        Statement::new(intent(GENERAL), vocab::i("restsOn"), threat.clone()).unwrap(),
    );
    assert!(desk.refusal(&draft).contains("no place for a claim that no intent holds"));
}

#[test]
fn what_would_be_left_out_of_a_file_is_refused_and_not_dropped() {
    let mut desk = Desk::new();
    write_claims(&desk.files, desk.atlas());
    desk.reopen();
    let own_threat = claim(GENERAL, "threat");
    let category = vocab::instance(Kind::Concept, &["category/unused"]);
    let text = || say("Words where a name has to be.");
    let part = "a part of this change";
    let second = "a second threat, expectation or cost in one intent";
    let cases = [
        // Words in the place of a link, and a link in the place of words.
        (own_threat, vocab::k("caseOf"), text(), part),
        (intent(GENERAL), vocab::i("restsOn"), text(), part),
        (intent(GENERAL), vocab::i("category"), text(), part),
        (intent(GENERAL), vocab::i("requiresEvidence"), text(), part),
        (intent(SPARSE), vocab::i("strategy"), intent(GENERAL).into(), part),
        (shared("threat"), vocab::rdf("type"), text(), part),
        (shared("threat"), vocab::k("caseOf"), text(), part),
        (shared("threat"), vocab::dcterms("replaces"), text(), part),
        // Things that are sound, and that no field of the record can say.
        (
            intent(RUST),
            vocab::i("requiresEvidence"),
            piece(GENERAL, 1).into(),
            "evidence that two intents share",
        ),
        (intent(GENERAL), vocab::i("restsOn"), shared("threat").into(), second),
        (intent(GENERAL), vocab::i("accepts"), shared("tradeoff").into(), second),
        (
            category,
            vocab::rdf("type"),
            NamedNode::new("http://www.w3.org/2004/02/skos/core#Concept").unwrap().into(),
            "a category that no intent is in",
        ),
    ];
    for (subject, predicate, object, what) in cases {
        // A sound edit in the same save is not written either.
        let mut draft = desk.stage(&[title(COMMENTED, "Another title"), adopt(DOCUMENTED)]);
        draft.stage_add(Statement::new(subject, predicate, object).unwrap());
        assert_eq!(
            desk.refusal(&draft),
            format!(
                "The files of the catalogue have no place for {what}, so nothing was saved. Leave that change out."
            )
        );
    }
}

#[test]
fn a_claim_file_is_not_left_without_its_text() {
    let mut desk = Desk::new();
    write_claims(&desk.files, desk.atlas());
    desk.reopen();
    let mut draft = Draft::default();
    let words = say("A threat that many intents can use.");
    draft.stage_remove(Statement::new(shared("threat"), vocab::k("statement"), words).unwrap());
    assert_eq!(
        desk.refusal(&draft),
        "Nothing was saved, because claims/trial/threat.toml would have no text, and a claim needs that. Say it, or leave that change out."
    );
}

#[test]
fn a_file_whose_layout_cannot_be_kept_is_left_for_a_person_to_edit() {
    let mut desk = Desk::new();
    // A mark at its start that some editors write, and line ends of two sorts.
    let marked = format!("\u{feff}{COMMENTED_TEXT}");
    let mixed = COMMENTED_TEXT.replacen('\n', "\r\n", 3);
    for text in [marked, mixed] {
        desk.write(COMMENTED, &text);
        assert_eq!(
            desk.refuses(&[title(COMMENTED, "Another title"), adopt(DOCUMENTED)]),
            "intents/craftsperson/say-why.toml was not changed: its layout cannot be kept. Edit it by hand."
        );
    }
}

#[test]
fn a_second_claim_of_a_kind_is_refused_before_it_is_staged() {
    let desk = Desk::new();
    let refused = |command: Command| {
        let mut draft = Draft::default();
        stage(&command, &desk.model(), &desk.ids, &mut draft).unwrap_err().to_string()
    };
    assert_eq!(
        refused(Command::AddReason {
            intent: intent(GENERAL),
            text: "Another.".into(),
            kind: ClaimKind::Threat,
        }),
        "'Isolate the functional core' has a threat already, and a record of the catalogue holds one. Change the text of that one."
    );
    assert!(
        refused(Command::RecordCost {
            intent: intent(GENERAL),
            text: "Another.".into(),
        })
        .contains("has a cost already")
    );
}

#[test]
fn a_record_is_not_left_with_a_problem_it_did_not_have() {
    let mut desk = Desk::new();
    let cases = [
        (
            Command::SetIntentText {
                intent: intent(GENERAL),
                field: IntentField::Strategy,
                text: String::new(),
            },
            "Nothing was saved, because intents/craftsperson/isolate-functional-core.toml would have no strategy, and a record needs that. Say it, or leave that change out.",
        ),
        (
            Command::SetStatus {
                intent: intent(GENERAL),
                status: None,
                confidence: None,
            },
            "Nothing was saved, because intents/craftsperson/isolate-functional-core.toml would have no status, and a record needs that. Say it, or leave that change out.",
        ),
        (
            Command::RemoveEvidence {
                intent: intent(GENERAL),
                evidence: piece(GENERAL, 1),
            },
            "Nothing was saved, because intents/craftsperson/isolate-functional-core.toml would have no evidence, and a record needs that. Say it, or leave that change out.",
        ),
    ];
    for (command, refusal) in cases {
        assert_eq!(desk.refuses(&[command]), refusal);
    }
    let mut taken = new_intent("craftsperson/another", "Another");
    taken.id = "fixture.intent.say-why".into();
    let refusal = desk.refuses(&[Command::CreateIntent(Box::new(taken))]);
    assert!(refusal.contains("'fixture.intent.say-why' is also the id of"), "{refusal}");

    // A record that has problems already can still be edited. This one has no
    // category, no status and no cost.
    desk.save(&[title(DOCUMENTED, "Say what each public item is for")]);
    // And each edit may take one away.
    desk.save(&[Command::RecordCost {
        intent: intent(DOCUMENTED),
        text: "Comments take time.".into(),
    }]);
    assert!(desk.text(DOCUMENTED).ends_with("tradeoff = \"Comments take time.\"\n"));
}

#[test]
fn a_catalogue_read_at_a_commit_is_only_read() {
    let mut desk = Desk::new();
    desk.inputs.editable = false;
    desk.reopen();
    assert_eq!(
        desk.refuses(&[title(GENERAL, "Keep the core pure"), adopt(GENERAL)]),
        "The catalogue was read from a commit, which cannot be changed. Open its working files to edit it."
    );
    // What is about the codebase can be saved.
    let written = desk.save(&[adopt(GENERAL)]);
    assert!(written.catalogue.is_empty());
}

#[test]
fn saving_no_changes_is_refused() {
    let mut desk = Desk::new();
    let error = desk.store.commit(&Draft::default()).unwrap_err();
    assert_eq!(error.to_string(), "There is nothing to save.");
}

#[test]
fn a_file_that_changed_since_it_was_read_is_not_overwritten() {
    let mut desk = Desk::new();
    let theirs = desk.text(GENERAL).replace("0.9", "0.8");
    desk.files.put(desk.path(GENERAL), theirs.as_str());
    let edits = [
        title(GENERAL, "Keep the core pure"),
        title(RUST, "Keep the Rust core pure"),
        adopt(RUST),
    ];
    let refused = "intents/craftsperson/isolate-functional-core.toml changed on disk since it was read, so nothing was written. Read it again, then make the change again.";
    assert_eq!(desk.refuses(&edits), refused);
    desk.files.take_out(desk.path(GENERAL));
    assert_eq!(desk.refuses(&edits), refused);
    // A change to a file that the edit leaves alone does not stop it.
    let others = desk.stage(&edits[1..]);
    desk.store.commit(&others).unwrap();

    desk.write(GENERAL, &theirs);
    desk.save(&edits[..1]);
    assert_eq!(
        desk.text(GENERAL),
        theirs.replace("Isolate the functional core", "Keep the core pure")
    );
}

#[test]
fn a_new_intent_does_not_replace_a_file_that_came_since() {
    let mut desk = Desk::new();
    let key = "craftsperson/keep-modules-small";
    let create = [Command::CreateIntent(Box::new(new_intent(
        key,
        "Keep modules small",
    )))];
    desk.files.put(desk.path(key), "title = \"Theirs\"\n");
    assert_eq!(
        desk.refuses(&create),
        "intents/craftsperson/keep-modules-small.toml is there already, so nothing was written. Read the catalogue again, or choose another name for the file."
    );
    // Nor one that was there and could not be read.
    let broken = [Command::CreateIntent(Box::new(new_intent(
        "craftsperson/broken",
        "Broken",
    )))];
    let refusal = desk.refuses(&broken);
    assert!(
        refusal.starts_with(
            "intents/craftsperson/broken.toml cannot be read, so it will not be overwritten:"
        ),
        "{refusal}"
    );
}

#[test]
fn nothing_is_written_through_a_link_that_leads_out() {
    let mut desk = Desk::new();
    let outside = Path::new("/world/outside");
    let mine = outside.join("mine.toml");
    desk.files.put(&mine, desk.text(GENERAL));
    let refused = |key: &str| {
        format!(
            "intents/{key}.toml is not a file in the catalogue's intents folder, so nothing was saved."
        )
    };

    // A record that is a link to a file somewhere else.
    desk.files.put_link(desk.path(GENERAL), &mine);
    desk.reopen();
    assert_eq!(desk.refuses(&[title(GENERAL, "Other")]), refused(GENERAL));

    // A folder that is.
    desk.files.put_link(desk.atlas().join("intents/craftsperson/python"), outside);
    let key = "craftsperson/python/keep-modules-small";
    let create = Command::CreateIntent(Box::new(new_intent(key, "Keep modules small")));
    assert_eq!(desk.refuses(&[create]), refused(key));

    // A pack whose folder of records is.
    desk.files.put_link(desk.atlas().join("packs/rust/intents"), outside);
    desk.reopen();
    let key = "craftsperson/rust/keep-modules-small";
    let create = Command::CreateIntent(Box::new(new_intent(key, "Keep modules small")));
    assert_eq!(
        desk.refuses(&[create]),
        format!(
            "packs/rust/intents/{key}.toml is not a file in the catalogue's packs/rust/intents folder, so nothing was saved."
        )
    );

    // A link to nothing is not a place for a new file.
    let key = "craftsperson/nowhere";
    desk.files.put_link(desk.path(key), outside.join("new.toml"));
    let create = Command::CreateIntent(Box::new(new_intent(key, "Nowhere")));
    assert_eq!(desk.refuses(&[create]), refused(key));

    // One that stays inside is followed, and stays a link.
    let inside = "craftsperson/rust/another-name";
    desk.files.put_link(desk.path(inside), desk.path(DOCUMENTED));
    desk.reopen();
    let draft = desk.stage(&[title(inside, "Say what it is for")]);
    desk.store.commit(&draft).unwrap();
    assert_eq!(desk.files.resolve(&desk.path(inside)).unwrap(), desk.path(DOCUMENTED));
    assert!(desk.text(DOCUMENTED).contains("title = \"Say what it is for\""));
}

#[test]
fn when_the_first_file_cannot_be_written_nothing_is_saved() {
    let mut desk = Desk::new();
    let draft = desk.stage(&[title(GENERAL, "Keep the core pure"), adopt(DOCUMENTED)]);
    desk.files.set_writable(desk.path(GENERAL), false);
    let before = desk.everything();
    let error = desk.store.commit(&draft).unwrap_err().to_string();
    let start = format!(
        "intents/{GENERAL}.toml in the catalogue could not be written, so nothing was saved: "
    );
    assert!(error.starts_with(&start), "{error}");
    assert_eq!(desk.everything(), before);

    // The same edit goes in once the file can be written.
    desk.files.set_writable(desk.path(GENERAL), true);
    desk.keep(&draft);
}

#[test]
fn when_a_file_cannot_be_written_the_error_says_which_were() {
    let mut desk = Desk::new();
    let edits = [
        title(GENERAL, "Keep the core pure"),
        title(RUST, "Keep the Rust core pure"),
        adopt(DOCUMENTED),
    ];
    let draft = desk.stage(&edits);
    // The second file may not be written.
    desk.files.set_writable(desk.path(RUST), false);
    let (first, second) = (desk.text(GENERAL), desk.text(RUST));
    let error = desk.store.commit(&draft).unwrap_err().to_string();
    assert!(
        error.starts_with(&format!("intents/{RUST}.toml in the catalogue could not be written: ")),
        "{error}"
    );
    assert!(
        error.ends_with(&format!(
            ". Written: intents/{GENERAL}.toml in the catalogue. Not written: intents/{RUST}.toml in the catalogue, .intent/codebase.ttl in the codebase, .intent/intents.ttl in the codebase. Read both again before you change anything else."
        )),
        "{error}"
    );
    assert_ne!(desk.text(GENERAL), first);
    assert_eq!(desk.text(RUST), second);
    assert!(desk.records().is_empty());
    // What was read is now out of date, so the next save says to read again.
    assert!(desk.refusal(&draft).contains("changed on disk since it was read"));

    // Once it is read again the rest can go in.
    desk.files.set_writable(desk.path(RUST), true);
    desk.reopen();
    desk.save(&edits[1..]);
}

#[test]
fn a_claim_that_a_record_of_the_codebase_speaks_of_is_still_edited_in_the_catalogue() {
    let mut desk = Desk::new();
    let record = desk.inputs.repository.as_ref().unwrap().join(".intent/threats.ttl");
    let turtle = "@prefix k: <https://vetzal.com/ns/knowledge#> .
@prefix claim: <https://vetzal.com/id/claim/> .

claim:craftsperson.isolate-functional-core.threat k:caseOf claim:craftsperson.say-why.threat .
";
    desk.files.put(&record, turtle);
    desk.reopen();
    let written = desk.save(&[reword(GENERAL, "threat", "Tangled logic is slow.")]);
    assert_eq!(written.catalogue.len(), 1);
    assert!(written.codebase.is_empty());
    // The link is in the codebase's record, so that is where it is undone.
    let draft = desk.stage(&[Command::UnmarkCaseOf {
        threat: claim(GENERAL, "threat"),
        broader: claim(COMMENTED, "threat"),
    }]);
    let written = desk.store.commit(&draft).unwrap();
    assert!(written.catalogue.is_empty());
    assert!(!desk.files.read(&record).unwrap().contains("caseOf"));
}

// A real catalogue.

/// Make each edit in every record of a catalogue at once, look at each file,
/// and take the edits back. It works on a copy: set `ALLOY_EDIT_TRIAL` to the
/// root of the catalogue, and run it with `--ignored --nocapture`.
#[test]
#[ignore = "integration: a catalogue on disk, named by ALLOY_EDIT_TRIAL"]
fn every_record_of_a_catalogue_can_be_edited_and_put_back() {
    let source = PathBuf::from(std::env::var("ALLOY_EDIT_TRIAL").unwrap());
    let dir = tempfile::tempdir().unwrap();
    let atlas = dir.path().join("catalogue");
    for name in ["intents", "claims", "checks", "packs", "ecosystems.toml"] {
        if source.join(name).exists() {
            copy(&source.join(name), &atlas.join(name));
        }
    }
    write_claims(&DiskFiles, &atlas);
    let inputs = Inputs {
        atlas: Some(atlas),
        editable: true,
        repository: None,
    };
    let mut desk = Desk::open(DiskFiles, inputs);
    let model = desk.model();
    let keys: Vec<String> = model
        .intent_rows()
        .iter()
        .map(|row| vocab::key(&row.iri, Kind::Intent).unwrap())
        .collect();
    let originals: BTreeMap<&String, String> =
        keys.iter().map(|key| (key, desk.text(key))).collect();

    let rounds = rounds(&model, &keys, &desk.ids);
    let claim_files = files_of(&desk.atlas().join("claims"));
    let (mut fractions, mut still_cases) = (0, 0);
    let (mut made, mut lines) = (BTreeMap::new(), BTreeMap::new());
    for round in &rounds {
        let mut waiting: Vec<_> = round.iter().collect();
        while !waiting.is_empty() {
            let mut draft = Draft::default();
            let mut later = vec![];
            let mut held: Vec<(&String, &Undoable)> = vec![];
            for (key, edit) in waiting {
                // Two intents that would specialize each other go apart.
                let is_relation = edit.0 == "relations";
                let other_in = is_relation && held.iter().any(|(held, _)| edit_names(edit, held));
                if other_in {
                    later.push((key, edit));
                    continue;
                }
                stage(&edit.1, &model, &desk.ids, &mut draft).unwrap();
                held.push((*key, edit));
            }
            let written = desk.store.commit(&draft).unwrap();
            let records = written.catalogue.iter().filter(|path| !path.starts_with("claims/"));
            assert_eq!(records.count(), held.len());
            let shown = model.with_draft(&draft);
            assert_eq!(facts(&desk.model()), facts(&shown));
            for (key, (name, ..)) in &held {
                let after = desk.text(key);
                only_this_field(name, &originals[key], &after);
                *made.entry(*name).or_insert(0) += 1;
                *lines.entry(changed(&originals[key], &after).len()).or_insert(0) += 1;
            }
            let now = desk.model();
            let mut back = Draft::default();
            for (_, edit) in &held {
                stage(&edit.2, &now, &desk.ids, &mut back).unwrap();
            }
            desk.store.commit(&back).unwrap();
            for (key, edit) in &held {
                let (text, original) = (desk.text(key), &originals[key]);
                if text == *original {
                    continue;
                }
                std::fs::write(desk.path(key), original).unwrap();
                if edit.0 == "threat" && without_cases(&text) == without_cases(original) {
                    // All of them used one claim for a while, so it was a case of
                    // everything that each of their threats is a case of. Each
                    // threat stays a case of what the claim was a case of.
                    still_cases += 1;
                } else {
                    assert_eq!((edit.0, &text), ("confidence", &with_a_fraction(original)));
                    fractions += 1;
                }
            }
            for (path, text) in &claim_files {
                std::fs::write(path, text).unwrap();
            }
            waiting = later;
            desk.reopen();
        }
    }
    println!("{} records. Edits, each then put back: {made:?}", keys.len());
    println!("Byte for byte, except {fractions} whole numbers that now have a fraction.");
    println!("{still_cases} threats that stay a case of what the claim they used was a case of.");
    println!("Lines that went or came, and in how many edits: {lines:?}");
}

/// One edit of each kind from every record, so that a save holds many.
fn rounds<'a>(
    model: &DomainModel,
    keys: &'a [String],
    ids: &CountingIds,
) -> Vec<BTreeMap<&'a String, Undoable>> {
    let mut rounds: Vec<BTreeMap<&String, Undoable>> = vec![];
    for (index, key) in keys.iter().enumerate() {
        // Another intent, that this one can specialize without a circle.
        let free = |other: &&String| {
            let mut draft = Draft::default();
            let specialize = Command::SetSpecializes {
                intent: intent(key),
                parent: Some(intent(other)),
            };
            let relate = Command::MarkRelated {
                intent: intent(key),
                other: intent(other),
            };
            let replace = Command::ReplaceIntent {
                old: intent(other),
                new: intent(key),
            };
            let top = model.intent(&intent(other)).unwrap().specializes.is_empty();
            top && [specialize, relate, replace]
                .iter()
                .all(|command| stage(command, model, ids, &mut draft).is_ok())
        };
        let other = keys.iter().cycle().skip(index + 1).take(keys.len() - 1).find(free).unwrap();
        for (round, edit) in edits(model, key, other).into_iter().enumerate() {
            if rounds.len() == round {
                rounds.push(BTreeMap::new());
            }
            rounds[round].insert(key, edit);
        }
    }
    rounds
}

/// Copy a file, or a folder with everything in it.
fn copy(from: &Path, to: &Path) {
    if !from.is_dir() {
        std::fs::copy(from, to).unwrap();
        return;
    }
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        copy(&entry.path(), &to.join(entry.file_name()));
    }
}

/// The files in the folders of a folder, with their text.
fn files_of(folder: &Path) -> Vec<(PathBuf, String)> {
    let entries = |folder: &Path| std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path());
    let files = entries(folder).flat_map(|folder| entries(&folder).collect::<Vec<_>>());
    files
        .map(|file| (file.clone(), std::fs::read_to_string(file).unwrap()))
        .collect()
}

/// The text of a record without the line that names broader threats.
fn without_cases(text: &str) -> String {
    let lines = text.lines().filter(|line| !line.starts_with("threat_case_of"));
    lines.collect::<Vec<_>>().join("\n")
}

/// True when an edit is about this intent too.
fn edit_names(edit: &(&str, Command, Command), key: &str) -> bool {
    let name = intent(key);
    match &edit.1 {
        Command::SetSpecializes {
            parent: Some(parent),
            ..
        } => *parent == name,
        Command::MarkRelated { other, .. } => *other == name,
        Command::ReplaceIntent { old, .. } => *old == name,
        _ => false,
    }
}
